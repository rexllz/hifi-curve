use crate::{Result, wait_for};
use serde_json::Value;
use std::{
    env,
    ffi::OsStr,
    fs,
    os::unix::{fs::PermissionsExt, process::CommandExt},
    path::PathBuf,
    process::{Child, Command, Stdio},
    time::Duration,
};

pub struct Task(pub Child);

impl Task {
    pub fn stop(&mut self) -> Result<()> {
        if self.0.try_wait()?.is_none() {
            // SAFETY: a positive pid belongs to this still-unreaped child.
            unsafe {
                libc::kill(self.0.id() as libc::pid_t, libc::SIGTERM);
            }
            wait_for("client shutdown", || Ok(self.0.try_wait()?.is_some()))?;
        }
        Ok(())
    }
}

impl Drop for Task {
    fn drop(&mut self) {
        if self.0.try_wait().is_ok_and(|v| v.is_none()) {
            // SAFETY: every child is the leader of a new, private process group.
            unsafe {
                libc::kill(-(self.0.id() as libc::pid_t), libc::SIGKILL);
            }
        }
        let _ = self.0.wait();
    }
}

pub struct Rig {
    pub adaptive: bool,
    pub film: bool,
    children: Vec<Task>,
    policy: Option<Task>,
    pub home: tempfile::TempDir,
    pub bin: PathBuf,
}

impl Rig {
    pub fn new() -> Result<Self> {
        let home = tempfile::Builder::new()
            .prefix("hifi-test-")
            .permissions(fs::Permissions::from_mode(0o700))
            .tempdir()?;
        let bin = env::current_exe()?
            .parent()
            .ok_or("missing example path")?
            .parent()
            .ok_or("missing target directory")?
            .join("hifi-curve");
        if !bin.is_file() {
            return Err("build the application and library before the session test".into());
        }
        let mut rig = Self {
            adaptive: env::args().any(|s| matches!(s.as_str(), "--adaptive" | "--film")),
            film: env::args().any(|s| s == "--film"),
            home,
            bin,
            children: vec![],
            policy: None,
        };
        let path = rig.home.path().to_owned();
        let bus = format!("unix:path={}/bus", path.display());
        fs::write(
            path.join("test.conf"),
            include_str!("../../tests/private.conf"),
        )?;
        fs::write(
            path.join("bus.conf"),
            include_str!("../../tests/session-bus.conf"),
        )?;
        let dbus = rig
            .cmd("dbus-daemon")
            .arg("--config-file")
            .arg(path.join("bus.conf"))
            .args(["--nofork", "--address", &bus])
            .spawn()?;
        rig.children.push(Task(dbus));
        let server = rig
            .cmd("pipewire")
            .arg("-c")
            .arg(path.join("test.conf"))
            .spawn()?;
        rig.children.push(Task(server));
        wait_for("private bus and server", || {
            Ok(path.join("pipewire-0").exists() && path.join("bus").exists())
        })?;
        rig.start_policy()?;
        let pulse = rig.cmd("pipewire-pulse").spawn()?;
        rig.children.push(Task(pulse));
        wait_for("private Pulse socket", || {
            Ok(path.join("pulse/native").exists())
        })?;
        rig.add_sink("fixture.main", 1200, "FL FR")?;
        wait_for("default output", || {
            Ok(rig.default().is_ok_and(|v| v == "fixture.main"))
        })?;
        wait_for("policy default", || {
            Ok(rig
                .output("wpctl", &["inspect", "@DEFAULT_AUDIO_SINK@"])
                .is_ok_and(|v| v.contains("fixture.main")))
        })?;
        rig.ports("fixture.main:playback_FR")?;
        Ok(rig)
    }

    pub fn start_policy(&mut self) -> Result<()> {
        if self.policy.is_some() {
            return Err("policy manager is already running".into());
        }
        let wp = self.cmd("wireplumber").args(["-p", "policy"]).spawn()?;
        self.policy = Some(Task(wp));
        Ok(())
    }

    pub fn stop_policy(&mut self) -> Result<()> {
        self.policy.take().ok_or("policy manager is absent")?.stop()
    }

    pub fn cmd(&self, name: impl AsRef<OsStr>) -> Command {
        let path = self.home.path();
        let mut cmd = Command::new(name);
        cmd.env_clear()
            .current_dir(path)
            .env(
                "PATH",
                env::var_os("PATH").unwrap_or_else(|| "/usr/bin:/bin".into()),
            )
            .env("LANG", "C.UTF-8")
            .env("HOME", path)
            .env("XDG_CONFIG_HOME", path.join("config"))
            .env("XDG_CACHE_HOME", path.join("cache"))
            .env("XDG_STATE_HOME", path.join("state"))
            .env("XDG_RUNTIME_DIR", path)
            .env("PIPEWIRE_RUNTIME_DIR", path)
            .env("PIPEWIRE_REMOTE", "pipewire-0")
            .env(
                "DBUS_SESSION_BUS_ADDRESS",
                format!("unix:path={}/bus", path.display()),
            )
            .env(
                "PULSE_SERVER",
                format!("unix:{}/pulse/native", path.display()),
            )
            .env("HIFI_CURVE_PRIVATE_TEST", "1")
            .process_group(0)
            .stdin(Stdio::null());
        // Each test helper is a new group leader. Task handles normal exit.
        // If the test process is interrupted, its private audio server and
        // clients must not outlive it. Check for an exit during fork too.
        let parent = std::process::id() as libc::pid_t;
        // SAFETY: only Linux system calls and raw errors between fork and exec.
        unsafe {
            cmd.pre_exec(move || {
                if libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGKILL, 0, 0, 0) < 0 {
                    return Err(std::io::Error::last_os_error());
                }
                if libc::getppid() != parent {
                    return Err(std::io::Error::from_raw_os_error(libc::ESRCH));
                }
                Ok(())
            });
        }
        cmd
    }

    pub fn output(&self, name: &str, args: &[&str]) -> Result<String> {
        let out = self.cmd(name).args(args).output()?;
        if !out.status.success() {
            return Err(format!(
                "{name} {args:?} failed: {}",
                String::from_utf8_lossy(&out.stderr)
            )
            .into());
        }
        Ok(String::from_utf8(out.stdout)?.trim().to_owned())
    }

    pub fn add_sink(&self, name: &str, priority: u32, layout: &str) -> Result<()> {
        self.add_output(name, priority, layout, "device.api=test")
    }

    pub fn add_output(&self, name: &str, priority: u32, layout: &str, backend: &str) -> Result<()> {
        let channels = layout.split_ascii_whitespace().count();
        let props = format!(
            "{{ factory.name=support.null-audio-sink node.name={name} node.description={name} media.class=Audio/Sink object.linger=true node.virtual=false node.driver=true {backend} priority.session={priority} audio.position=[ {layout} ] audio.channels={channels} }}"
        );
        self.output("pw-cli", &["create-node", "adapter", &props])?;
        Ok(())
    }

    /// PipeWire before 1.5.81 does not pass a filter's delay on, so nothing can confirm it.
    pub fn reports_delay(&self) -> Result<bool> {
        let text = self.output("pw-cli", &["--version"])?;
        let version = text
            .split_ascii_whitespace()
            .next_back()
            .ok_or("no version")?;
        let mut parts = version.split('.').map(|n| n.parse().unwrap_or(0));
        Ok((parts.next(), parts.next()) >= (Some(1), Some(5)))
    }

    pub fn default(&self) -> Result<String> {
        self.output("pactl", &["get-default-sink"])
    }

    pub fn status(&self) -> Result<Vec<Value>> {
        let out = self.cmd(&self.bin).args(["status", "--json"]).output()?;
        if !out.status.success() {
            return Err(String::from_utf8_lossy(&out.stderr).into_owned().into());
        }
        let value: Value = serde_json::from_slice(&out.stdout)?;
        Ok(value["outputs"]
            .as_array()
            .ok_or("missing output list")?
            .clone())
    }

    pub fn run(&self, profile: &str, high: bool) -> Result<Task> {
        self.run_with_eq(profile, high, None)
    }

    pub fn run_with_eq(&self, profile: &str, high: bool, curve: Option<&str>) -> Result<Task> {
        let mut cmd = self.cmd(&self.bin);
        let adaptive = self.adaptive && matches!(profile, "air-only" | "eq-air");
        let live = env::args().any(|s| s == "--retune");
        let auto = adaptive && !self.film && high && profile == "eq-air" && !live;
        cmd.args(["run", if auto { "auto" } else { profile }]);
        if adaptive && !auto {
            cmd.arg(if self.film { "--film" } else { "--adaptive" });
        }
        if live {
            use hifi_curve::live_eq::{ARG, Session};
            cmd.arg(format!("{ARG}{}", Session::fresh().name()));
        }
        if let Some(eq) = curve {
            cmd.arg(format!("--eq={eq}"));
        }
        if high && !auto {
            cmd.arg("--high-rate");
        }
        let mut task = Task(cmd.spawn()?);
        wait_for("smart filter", || {
            if let Some(code) = task.0.try_wait()? {
                return Err(format!("controller exited: {code}").into());
            }
            Ok(self.status()?.iter().any(|v| {
                v["profile"] == profile
                    && v["adaptive"] == adaptive
                    && v["film"] == (adaptive && self.film)
            }))
        })?;
        Ok(task)
    }

    pub fn ports(&self, postfix: &str) -> Result<()> {
        // WirePlumber can replace an adapter's provisional ports as it
        // negotiates the layout. IDs can be immediately reused in a different
        // order. A link to a provisional input may land on a different channel.
        let mut previous = String::new();
        let mut matches = 0;
        wait_for(postfix, || {
            let current = self.output("pw-link", &["-ioI"])?;
            if current.contains(postfix) && current == previous {
                matches += 1;
            } else {
                matches = 0;
            }
            previous = current;
            Ok(matches >= 3)
        })
    }

    pub fn link(&self, from: &str, to: &str) -> Result<()> {
        self.output("pw-link", &[from, to])?;
        Ok(())
    }

    pub fn metadata(&self, key: &str, value: u32) -> Result<()> {
        self.output(
            "pw-metadata",
            &["-n", "settings", "0", key, &value.to_string()],
        )?;
        std::thread::sleep(Duration::from_millis(100));
        Ok(())
    }

    pub fn web(&self) -> Result<Task> {
        self.web_page(include_str!("../../tests/browser.html"))
    }

    pub fn web_page(&self, html: &str) -> Result<Task> {
        let profile = self.home.path().join("browser");
        fs::create_dir(&profile)?;
        fs::write(
            profile.join("user.js"),
            include_str!("../../tests/browser-prefs.js"),
        )?;
        let file = self.home.path().join("probe.html");
        fs::write(&file, html)?;
        Ok(Task(
            self.cmd("firefox")
                .env("MOZ_HEADLESS", "1")
                .args(["--no-remote", "-headless", "-profile"])
                .arg(profile)
                .arg(format!("file://{}", file.display()))
                .spawn()?,
        ))
    }

    pub fn game(&self, driver: &str) -> Result<Task> {
        Ok(Task(
            self.cmd(env::current_exe()?)
                .arg("--game-worker")
                .env("SDL_AUDIODRIVER", driver)
                .env("SDL_AUDIO_DRIVER", driver)
                .env("PIPEWIRE_PROPS", "{media.role=Game}")
                .env("PULSE_PROP", "media.role=game")
                .spawn()?,
        ))
    }
}

impl Drop for Rig {
    fn drop(&mut self) {
        drop(self.policy.take());
        while let Some(task) = self.children.pop() {
            drop(task);
        }
    }
}
