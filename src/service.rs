//! The persistent login service is separate from the dashboard preview.
//! Keep its old environment file readable by older installations.
use crate::{Result, options};
use std::{
    env,
    fs::{self, File},
    io::{ErrorKind, Write},
    path::{Path, PathBuf},
    process::Command,
};

const UNIT: &str = "hifi-curve.service";
const PREVIEW: &str = "hifi-curve-preview.service";
const SAVED: &str = "service-v4.conf";

fn systemctl(args: &[&str]) -> Result<()> {
    let status = Command::new("systemctl")
        .arg("--user")
        .args(args)
        .status()?;
    if !status.success() {
        return Err(format!("user service {} failed", args[0]).into());
    }
    Ok(())
}

fn active(unit: &str) -> Result<bool> {
    let status = Command::new("systemctl")
        .args(["--user", "is-active", "--quiet", unit])
        .status()?;
    match status.code() {
        Some(0) => Ok(true),
        Some(3 | 4) => Ok(false),
        _ => Err("cannot query the systemd user manager".into()),
    }
}

fn write(dir: &Path, content: &[u8]) -> Result<()> {
    let mut temp = tempfile::NamedTempFile::new_in(dir)?;
    temp.write_all(content)?;
    temp.as_file().sync_all()?;
    temp.persist(dir.join(SAVED))?;
    Ok(())
}

fn activate(
    dir: &Path,
    settings: Option<&str>,
    was_active: bool,
    mut invoke: impl FnMut(&[&str]) -> Result<()>,
) -> Result<()> {
    let saved = dir.join(SAVED);
    let previous = if let Some(values) = settings {
        let old = match saved.symlink_metadata() {
            Ok(meta) if meta.is_file() => Some(fs::read(&saved)?),
            Ok(_) => return Err("the saved profile must be a regular file".into()),
            Err(e) if e.kind() == ErrorKind::NotFound => None,
            Err(e) => return Err(e.into()),
        };
        write(dir, values.as_bytes())?;
        old
    } else {
        None
    };
    // Do not enable a service whose restart failed. If enable itself
    // fails, unwind this session too, even on a first install.
    let result = invoke(&["restart", UNIT])
        .and_then(|_| invoke(&["is-active", "--quiet", UNIT]))
        .and_then(|_| invoke(&["enable", UNIT]));
    if let Err(e) = result {
        if let Some(bytes) = previous {
            write(dir, &bytes)?;
        } else if settings.is_some() {
            fs::remove_file(&saved)?;
        }
        if let Err(rollback) = invoke(&[if was_active { "restart" } else { "stop" }, UNIT]) {
            return Err(format!("{e}. Could not restore service state ({rollback})").into());
        }
        return Err(e);
    }
    Ok(())
}

pub fn start(args: &[String]) -> Result<()> {
    let (profile, high, adaptive) = options(args)?;
    let settings = (!args.is_empty()).then(|| {
        format!(
            "HIFI_CURVE_OPTIONS={}{}{}\n",
            profile.name(),
            if high { " --high-rate" } else { "" },
            if adaptive { " --adaptive" } else { "" }
        )
    });
    let dir = env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| env::var_os("HOME").map(|p| PathBuf::from(p).join(".config")))
        .ok_or("no user configuration directory")?
        .join("hifi-curve");
    fs::create_dir_all(&dir)?;
    let lock = File::open(&dir)?;
    lock.try_lock()
        .map_err(|_| "another service change is in progress")?;
    if active(PREVIEW)? {
        return Err(
            "Stop the session preview with hifi-control off before enabling startup.".into(),
        );
    }
    activate(&dir, settings.as_deref(), active(UNIT)?, systemctl)
}

pub fn stop() -> Result<()> {
    systemctl(&["disable", "--now", UNIT])
}

#[cfg(test)]
mod tests {
    use super::*;

    const OLD: &str = "HIFI_CURVE_OPTIONS=balanced\n";
    const NEW: &str = "HIFI_CURVE_OPTIONS=eq-air --high-rate --adaptive\n";

    #[test]
    fn new_options_leave_legacy_installations_usable() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        let old = dir.join("service.conf");
        fs::write(&old, OLD).unwrap();
        let mut steps = Vec::new();
        activate(dir, Some(NEW), false, |v| {
            steps.push(v[0].to_owned());
            Ok(())
        })
        .unwrap();
        assert_eq!(steps, ["restart", "is-active", "enable"]);
        activate(dir, None, true, |_| Ok(())).unwrap();
        assert_eq!(fs::read_to_string(old).unwrap(), OLD);
        assert_eq!(fs::read_to_string(dir.join(SAVED)).unwrap(), NEW);
        let unit = include_str!("../hifi-curve.service");
        assert!(unit.find("service.conf").unwrap() < unit.find(SAVED).unwrap());
    }

    #[test]
    fn restore_existing_or_absent_profile_on_any_failed_operation() {
        for failed in ["restart", "is-active", "enable"] {
            for active in [false, true] {
                let tmp = tempfile::tempdir().unwrap();
                let dir = tmp.path();
                let file = dir.join(SAVED);
                if active {
                    write(dir, OLD.as_bytes()).unwrap();
                }
                let mut rollback = false;
                let mut restored = false;
                let outcome = activate(dir, Some(NEW), active, |v| {
                    if rollback {
                        assert_eq!(v[0], if active { "restart" } else { "stop" });
                        assert_eq!(
                            fs::read_to_string(&file).ok().as_deref(),
                            active.then_some(OLD)
                        );
                        restored = true;
                    } else if v[0] == failed {
                        assert_eq!(fs::read_to_string(&file).unwrap(), NEW);
                        rollback = true;
                        return Err("injected failure".into());
                    }
                    Ok(())
                });
                assert!(outcome.is_err() && restored);
                assert_eq!(dir.read_dir().unwrap().count(), usize::from(active));
            }
        }
    }
}
