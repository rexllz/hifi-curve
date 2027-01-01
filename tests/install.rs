//! Install the bundle layout into a throwaway home and take it out again.
#![cfg(target_os = "linux")]
use std::{
    fs,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    process::Command,
};

fn files(dir: &Path, found: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(dir).unwrap().map(Result::unwrap) {
        if entry.file_type().unwrap().is_dir() {
            files(&entry.path(), found);
        } else {
            found.push(entry.path());
        }
    }
}

#[test]
fn uninstall_removes_what_the_installer_added_and_keeps_settings() {
    let temp = tempfile::tempdir().unwrap();
    let (bundle, home) = (temp.path().join("bundle"), temp.path().join("home"));
    for file in [
        "install.sh",
        "hifi-curve.service",
        "noctalia/volume.toml",
        "noctalia/hifi-curve/plugin.toml",
        "noctalia/hifi-curve/panel.luau",
        "noctalia/hifi-curve/translations/en.json",
    ] {
        let to = bundle.join(file);
        fs::create_dir_all(to.parent().unwrap()).unwrap();
        fs::copy(file, to).unwrap();
    }
    fs::create_dir(bundle.join("bin")).unwrap();
    for program in ["hifi-curve", "hifi-control", "libhifi_curve.so"] {
        let path = bundle.join("bin").join(program);
        fs::write(&path, "#!/bin/sh\n").unwrap();
        fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
    }
    let settings = home.join(".config/hifi-curve/service.conf");
    let other = home.join(".local/bin/other");
    for file in [&settings, &other] {
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, "mine").unwrap();
    }
    // DESTDIR keeps the script away from the running session.
    let run = |args: &[&str]| {
        Command::new("bash")
            .arg(bundle.join("install.sh"))
            .args(args)
            .env("HOME", "")
            .env("DESTDIR", &home)
            .env("XDG_CONFIG_HOME", "/.config")
            .env("XDG_DATA_HOME", "/.local/share")
            .env_remove("NOCTALIA_DATA_HOME")
            .env_remove("NOCTALIA_CONFIG_HOME")
            .output()
            .unwrap()
    };
    // Packages are built on old systems too, so skip the run-time check there.
    let out = run(&["--prebuilt", "--noctalia-files"]);
    if String::from_utf8_lossy(&out.stderr).contains("glibc") {
        return;
    }
    assert!(out.status.success(), "{out:?}");
    let mut installed = vec![];
    files(&home, &mut installed);
    assert_eq!(installed.len(), 2 + 4 + 3, "{installed:?}");
    assert!(!run(&["--uninstall", "--prebuilt"]).status.success());
    let out = run(&["--uninstall"]);
    assert!(out.status.success(), "{out:?}");
    let mut left = vec![];
    files(&home, &mut left);
    left.sort();
    assert_eq!(left, [settings, other]);
    assert!(!home.join(".local/lib/hifi-curve").exists());
}
