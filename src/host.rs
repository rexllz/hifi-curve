//! Keep DSP in separate PipeWire client processes. Removing a client removes
//! its two nodes, allowing WirePlumber to link the original device again.
use crate::Result;
use hifi_curve::Profile;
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
    pub eq: Option<String>,
    library: PathBuf,
    runtime: PathBuf,
    _lock: File,
}

pub struct Worker {
    child: Child,
    _config: NamedTempFile,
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

fn config(
    library: &Path,
    target: u64,
    profile: Profile,
    hint: Option<u32>,
    auto: Option<crate::autoeq::Match>,
) -> Result<String> {
    let lib = library.to_str().ok_or("library path must be UTF-8")?;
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
        .replace("@TARGET@", &target.to_string())
        .replace("@MODE@", profile.name())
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
    pub fn acquire(profile: Profile, high: bool) -> Result<Self> {
        let runtime = env::var_os("PIPEWIRE_RUNTIME_DIR")
            .or_else(|| env::var_os("XDG_RUNTIME_DIR"))
            .map(PathBuf::from)
            .filter(|p| p.is_absolute() && p.is_dir())
            .ok_or("a PipeWire session with an absolute runtime directory is required")?
            .join("hifi-curve");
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
            eq: None,
            library: library()?,
            runtime,
            _lock: lock,
        })
    }

    pub fn launch(
        &self,
        target: u64,
        hint: Option<u32>,
        auto: Option<crate::autoeq::Match>,
    ) -> Result<Worker> {
        let mut file = tempfile::Builder::new()
            .prefix("playback-")
            .suffix(".conf")
            .tempfile_in(&self.runtime)?;
        let text = config(&self.library, target, self.profile, hint, auto)?;
        file.write_all(text.as_bytes())?;
        file.flush()?;
        let parent = std::process::id() as libc::pid_t;
        let mut cmd = Command::new("pipewire");
        cmd.arg("-c")
            .arg(file.path())
            .env(hifi_curve::START_PROFILE, self.profile.name())
            .stdin(Stdio::null())
            .env_remove("PIPEWIRE_CONFIG_DIR")
            .env_remove("PIPEWIRE_CONFIG_NAME")
            .env_remove("PIPEWIRE_CONFIG_PREFIX");
        cmd.env_remove(hifi_curve::EQ_ENV);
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
            target,
            hint,
            auto,
        })
    }
}

impl Worker {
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
            None,
            None,
        )
        .unwrap();
        assert!(cfg.contains(r#"plugin = "/an @RATE@ \"odd\" file.so""#));
        assert!(cfg.contains("node.latency = 128/48000"));
        assert!(cfg.contains("object.serial"));
        assert!(!cfg.contains("force-rate"));
        assert!(!cfg.contains("node.rate ="));
    }
}
