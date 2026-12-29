//! Optional ALSA or Windows XAudio2 game clients in the hardware-free test.
use crate::{Result, Rig, Task, check_mix, ensure, wait_for};
use std::{f32::consts::TAU, fs, path::Path, process::Command};

fn alsa(rig: &Rig) -> Result<Task> {
    let mut pcm = Vec::with_capacity(48000 * 8);
    for t in 0..48000 {
        let phase = TAU * t as f32 / 48000.;
        for hz in [1511., 2357.] {
            pcm.extend_from_slice(&(0.025 * (hz * phase).sin()).to_le_bytes());
        }
    }
    fs::write(rig.home.path().join("alsa.pcm"), pcm.repeat(20))?;
    Ok(Task(
        rig.cmd("aplay")
            .env("ALSA_CONFIG_PATH", rig.home.path().join("alsa.conf"))
            .args([
                "-q", "-D", "default", "-t", "raw", "-f", "FLOAT_LE", "-c", "2", "-r", "48000",
                "alsa.pcm",
            ])
            .spawn()?,
    ))
}

fn wine_cmd(rig: &Rig, path: &Path) -> Command {
    let mut cmd = rig.cmd(path);
    cmd.env("WINEPREFIX", rig.home.path().join("wine"))
        .env("WINEDLLOVERRIDES", "mscoree,mshtml,winemenubuilder.exe=d")
        .env("WINEDEBUG", "-all")
        .env("ALSA_CONFIG_PATH", rig.home.path().join("alsa.conf"));
    if let Some(root) = path.parent().and_then(Path::parent) {
        cmd.env("LD_LIBRARY_PATH", root.join("lib"));
    }
    cmd
}

fn windows(rig: &Rig, wine: &str) -> Result<Task> {
    let path = Path::new(wine);
    ensure(
        path.is_absolute() && path.is_file(),
        "need an absolute Wine loader path",
    )?;
    let exe = rig.bin.with_file_name("xaudio.exe");
    ensure(exe.is_file(), "build tests/windows/xaudio.rs first")?;
    fs::copy(exe, rig.home.path().join("xaudio.exe"))?;
    // The prefix and all user-facing sockets belong to this test. Never run
    // the Steam launcher, load a user game or reuse its compatibility data.
    Ok(Task(wine_cmd(rig, path).arg("xaudio.exe").spawn()?))
}

pub fn run(rig: &Rig, web: bool, wine: Option<&str>) -> Result<()> {
    fs::write(
        rig.home.path().join("alsa.conf"),
        "pcm.!default { type pipewire server \"pipewire-0\" }\n",
    )?;
    let _firefox = if web { Some(rig.web()?) } else { None };
    let mut game = match wine {
        Some(path) => windows(rig, path)?,
        None => alsa(rig)?,
    };
    let count = if web { 2 } else { 1 };
    let direct = || -> Result<bool> {
        Ok(rig.status()?.iter().any(|n| {
            n["profile"].is_null() && n["direct_streams"] == count && n["running"] == true
        }))
    };
    wait_for("direct playback before inserting game profile", || {
        if let Some(exit) = game.0.try_wait()? {
            return Err(format!("test player exited early: {exit}").into());
        }
        direct()
    })?;
    let mut engine = rig.run("game", false)?;
    wait_for("all test streams through game profile", || {
        Ok(rig.status()?.iter().any(|n| {
            n["profile"] == "game"
                && n["active_filter_channels"] == 2
                && n["streams_into_filter"] == count
                && n["direct_streams"] == 0
        }))
    })?;
    check_mix(rig, web)?;
    engine.stop()?;
    wait_for("direct playback after removing game profile", direct)?;
    ensure(rig.default()? == "fixture.main", "default changed")?;
    if let Some(wine) = wine {
        fs::write(rig.home.path().join("stop.xaudio"), [])?;
        wait_for("Windows client exit", || Ok(game.0.try_wait()?.is_some()))?;
        ensure(game.0.wait()?.success(), "XAudio2 test returned an error")?;
        let server = Path::new(wine).with_file_name("wineserver");
        if server.is_file() {
            let mut task = Task(wine_cmd(rig, &server).arg("-w").spawn()?);
            wait_for("test wineserver exit", || Ok(task.0.try_wait()?.is_some()))?;
            ensure(
                task.0.wait()?.success(),
                "test wineserver returned an error",
            )?;
        }
    }
    let api = if wine.is_some() {
        "XAudio2 2.8"
    } else {
        "ALSA PipeWire PCM"
    };
    println!("PASS  {api}, {count} active client(s), stereo game profile and direct restoration");
    Ok(())
}
