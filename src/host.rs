//! Keep DSP in separate PipeWire client processes. Removing a client removes
//! its two nodes, allowing WirePlumber to link the original device again.
use crate::Result;
use hifi_curve::{
    Profile,
    live::Route,
    live_eq::{Curve, Session},
    meter::{self, Meter},
};
use std::{
    env,
    fs::{self, File},
    io::{self, Write},
    os::unix::{fs::DirBuilderExt, process::CommandExt},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
};
use tempfile::NamedTempFile;

const LIBRARY: &str = "libhifi_curve.so";

pub struct Host {
    pub profile: Profile,
    pub high: bool,
    pub adaptive: bool,
    film: bool,
    pub eq: Option<String>,
    live_eq: Option<(Session, tempfile::TempPath)>,
    library: PathBuf,
    runtime: PathBuf,
    _lock: File,
}

pub struct Worker {
    child: Child,
    _config: NamedTempFile,
    meter: Option<(NamedTempFile, Meter)>,
    source: Option<u32>,
    pub instance: String,
    pub target: u64,
    pub hint: Option<u32>,
    pub auto: Option<crate::autoeq::Match>,
}

fn library() -> Result<PathBuf> {
    let executable = env::current_exe()?;
    let dir = executable
        .parent()
        .ok_or("cannot locate executable directory")?;
    // A cargo build and an installation both work without LD_LIBRARY_PATH.
    for file in [
        dir.join(LIBRARY),
        dir.join("../lib/hifi-curve").join(LIBRARY),
    ] {
        if file.is_file() {
            return Ok(file.canonicalize()?);
        }
    }
    Err("missing DSP library. Build both targets with cargo build --release --locked".into())
}

#[derive(Default)]
struct Settings<'a> {
    multirate: bool,
    high: bool,
    manual: Option<&'a str>,
}

fn config(
    library: &Path,
    target: u64,
    profile: Profile,
    settings: Settings<'_>,
    hint: Option<u32>,
    auto: Option<crate::autoeq::Match>,
    identity: (Option<&str>, &str),
) -> Result<String> {
    let (meter, instance) = identity;
    let lib = library.to_str().ok_or("library path must be UTF-8")?;
    let manual = settings
        .manual
        .map(hifi_curve::eq::parse)
        .transpose()?
        .map(|gains| gains.map(|db| db.to_string()).join(","));
    let rate = hint
        .map(|r| format!("node.rate = 1/{r}"))
        .unwrap_or_default();
    // Substitute the escaped path last. No names supplied by a device or a
    // remote client are interpolated into the PipeWire configuration.
    Ok(include_str!("chain.conf")
        .replace(
            "@AUTOEQ@",
            &auto
                .map(|m| format!(r#"hifi-curve.autoeq = "{}""#, m.key))
                .unwrap_or_default(),
        )
        .replace("@INSTANCE@", instance)
        .replace(
            "@MANUAL@",
            &manual
                .map(|s| format!(r#"hifi-curve.manual-eq = "{s}""#))
                .unwrap_or_default(),
        )
        .replace("@HIGH@", if settings.high { "true" } else { "false" })
        .replace("@TARGET@", &target.to_string())
        .replace(
            "@METER@",
            &meter
                .map(|s| format!(r#"hifi-curve.meter = "{s}""#))
                .unwrap_or_default(),
        )
        .replace("@MODE@", profile.name())
        .replace(
            "@BRIDGE@",
            if settings.multirate { "true" } else { "false" },
        )
        .replace("@PROFILE@", &(profile as u8).to_string())
        .replace(
            "@QUANTUM@",
            if profile == Profile::Game {
                "128"
            } else {
                "256"
            },
        )
        .replace("@RATE@", &rate)
        .replace("@LIBRARY@", &serde_json::to_string(lib)?))
}

impl Host {
    pub fn acquire(profile: Profile, high: bool, adaptive: bool, film: bool) -> Result<Self> {
        let runtime = meter::runtime()?;
        fs::DirBuilder::new()
            .mode(0o700)
            .recursive(true)
            .create(&runtime)?;
        let lock = File::options()
            .create(true)
            .truncate(false)
            .write(true)
            .open(runtime.join("session.lock"))?;
        lock.try_lock()
            .map_err(|_| "another Hi-Fi Curve session is active")?;
        Ok(Self {
            profile,
            high,
            adaptive,
            film,
            eq: None,
            live_eq: None,
            library: library()?,
            runtime,
            _lock: lock,
        })
    }

    pub fn enable_live_eq(&mut self, session: Session, initial: Option<&str>) -> Result<()> {
        if !matches!(self.profile, Profile::Eq | Profile::EqAir) {
            return Err("Live tuning requires EQ".into());
        }
        let curve = Curve::parse(initial).ok_or("Invalid live EQ curve")?;
        self.live_eq = Some((session, session.create(&self.runtime, curve)?));
        // Each worker must retain its own automatic curve when a manual
        // selection is cleared, including workers attached after a switch.
        self.eq = None;
        Ok(())
    }

    pub fn launch(
        &self,
        target: u64,
        hint: Option<u32>,
        auto: Option<crate::autoeq::Match>,
        route: Route,
    ) -> Result<Worker> {
        let mut file = tempfile::Builder::new()
            .prefix("playback-")
            .suffix(".conf")
            .tempfile_in(&self.runtime)?;
        let multirate = (self.high || self.adaptive)
            && matches!(self.profile, Profile::AirOnly | Profile::EqAir);
        let meter = if let Some((session, _)) = self.live_eq.as_ref() {
            Some(Meter::create_live(
                &self.runtime,
                route,
                *session,
                self.profile.uses_air(),
                self.adaptive,
                self.film,
            )?)
        } else if self.adaptive {
            Some(Meter::create_for(&self.runtime, route, self.film)?)
        } else if self.profile.uses_air() {
            Some(Meter::create_classic(&self.runtime, route)?)
        } else if self.profile == Profile::Eq {
            Some(Meter::create_eq(&self.runtime, route)?)
        } else {
            None
        };
        let name = meter
            .as_ref()
            .map(|(file, _)| file.path().file_name().unwrap().to_str().unwrap());
        // A random per-client tag distinguishes our own filters from
        // unrelated nodes that happen to use a similar node name.
        let instance = file
            .path()
            .file_stem()
            .unwrap()
            .to_str()
            .unwrap()
            .trim_start_matches("playback-")
            .to_owned();
        let text = config(
            &self.library,
            target,
            self.profile,
            Settings {
                multirate,
                high: self.high,
                manual: self.eq.as_deref(),
            },
            hint,
            auto,
            (name, &instance),
        )?;
        file.write_all(text.as_bytes())?;
        file.flush()?;
        let parent = std::process::id() as libc::pid_t;
        let mut cmd = Command::new("pipewire");
        cmd.arg("-c")
            .arg(file.path())
            .env(hifi_curve::START_PROFILE, self.profile.name())
            .env(
                hifi_curve::AIR_BRIDGE_ENV,
                if multirate { "1" } else { "0" },
            )
            .stdin(Stdio::null())
            .env_remove("PIPEWIRE_CONFIG_DIR")
            .env_remove("PIPEWIRE_CONFIG_NAME")
            .env_remove("PIPEWIRE_CONFIG_PREFIX");
        cmd.env_remove(hifi_curve::EQ_ENV);
        cmd.env_remove(meter::ENV);
        if let Some(name) = name {
            cmd.env(meter::ENV, name);
        }
        if let Some(weights) = self.eq.as_deref().or_else(|| auto.map(|m| m.weights)) {
            cmd.env(hifi_curve::EQ_ENV, weights);
        }
        // SAFETY: Only async-signal-safe Linux system calls and raw OS errors
        // run here after fork. Check the parent again to close the fork race.
        unsafe {
            cmd.pre_exec(move || {
                if libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGKILL, 0, 0, 0) < 0 {
                    return Err(io::Error::last_os_error());
                }
                if libc::getppid() != parent {
                    return Err(io::Error::from_raw_os_error(libc::ESRCH));
                }
                Ok(())
            });
        }
        let child = cmd.spawn()?;
        eprintln!(
            "Attached {} to playback object {target} (rate hint: {}).",
            self.profile.name(),
            hint.map(|r| r.to_string()).as_deref().unwrap_or("auto")
        );
        Ok(Worker {
            child,
            _config: file,
            meter,
            source: None,
            instance,
            target,
            hint,
            auto,
        })
    }
}

impl Worker {
    pub fn forget_source(&mut self, id: u32) {
        // An object id can be reused before the next graph round trip.
        if self.source == Some(id) {
            self.set_route(Route::default(), None);
        }
    }

    pub fn set_route(&mut self, route: Route, source: Option<u32>) {
        if let Some((_, meter)) = &self.meter {
            meter.set_route(route, self.source != source);
            self.source = source;
        }
    }
    pub fn exited(&mut self) -> bool {
        !matches!(self.child.try_wait(), Ok(None))
    }
}
impl Drop for Worker {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escaped_path_cannot_inject_extra_configuration() {
        let cfg = config(
            Path::new("/an @RATE@ \"odd\" file.so"),
            52,
            Profile::Game,
            Settings::default(),
            None,
            None,
            (None, "test"),
        )
        .unwrap();
        assert!(cfg.contains(r#"plugin = "/an @RATE@ \"odd\" file.so""#));
        assert!(cfg.contains("node.latency = 128/48000"));
        assert!(cfg.contains("object.serial"));
        assert!(!cfg.contains("force-rate"));
        assert!(!cfg.contains("node.rate ="));
        assert!(cfg.contains("hifi-curve.high-rate = false"));
        assert!(!cfg.contains("hifi-curve.manual-eq"));
    }

    #[test]
    fn only_normalized_eq_values_can_be_published() {
        let make = |manual| {
            config(
                Path::new("/test.so"),
                42,
                Profile::Eq,
                Settings {
                    manual: Some(manual),
                    high: true,
                    ..Default::default()
                },
                None,
                None,
                (None, "test"),
            )
        };
        let cfg = make("0,1.00,-0.5,0,3e-1").unwrap();
        assert!(cfg.contains(r#"hifi-curve.manual-eq = "0,1,-0.5,0,0.3""#));
        assert!(cfg.contains("hifi-curve.high-rate = true"));
        assert!(make("0,1,0,0,1\" test").is_err());
    }
}
