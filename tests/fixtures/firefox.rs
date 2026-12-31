//! Isolated headless Firefox for the dashboard and packaged listening room.
use std::{
    fs, io,
    path::{Path, PathBuf},
    process::{Child, Command},
    time::Duration,
};

pub struct Firefox {
    child: Child,
    events: PathBuf,
}

impl Firefox {
    pub fn start(home: &Path, page: &Path) -> io::Result<Self> {
        fs::create_dir(home.join("profile"))?;
        fs::write(
            home.join("profile/user.js"),
            concat!(
                include_str!("../browser-prefs.js"),
                "\nuser_pref(\"browser.dom.window.dump.enabled\", true);\n"
            ),
        )?;
        let events = home.join("events");
        let child = Command::new("firefox")
            .env_clear()
            .env("PATH", std::env::var_os("PATH").unwrap_or_default())
            .env("HOME", home)
            .env("TMPDIR", home)
            .env("XDG_RUNTIME_DIR", home)
            .env(
                "DBUS_SESSION_BUS_ADDRESS",
                format!("unix:path={}/bus", home.display()),
            )
            .env(
                "PULSE_SERVER",
                format!("unix:{}/pulse/native", home.display()),
            )
            .env("MOZ_HEADLESS", "1")
            .args(["--no-remote", "-headless", "-profile"])
            .arg(home.join("profile"))
            .arg(page)
            .stdout(fs::File::create(&events)?)
            .spawn()?;
        Ok(Self { child, events })
    }

    pub fn message(&mut self, prefix: &str) -> io::Result<Option<String>> {
        let log = fs::read_to_string(&self.events)?;
        if let Some(msg) = log.lines().find_map(|s| s.strip_prefix(prefix)) {
            return Ok(Some(msg.to_owned()));
        }
        if self.child.try_wait()?.is_some() {
            return Err(io::Error::other("test browser closed early"));
        }
        Ok(None)
    }
}

impl Drop for Firefox {
    fn drop(&mut self) {
        // Give the browser time to stop and reap its content processes.
        if matches!(self.child.try_wait(), Ok(None)) {
            let _ = Command::new("kill")
                .arg("-TERM")
                .arg(self.child.id().to_string())
                .status();
            for _ in 0..40 {
                if matches!(self.child.try_wait(), Ok(Some(_))) {
                    return;
                }
                std::thread::sleep(Duration::from_millis(50));
            }
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
