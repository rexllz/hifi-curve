//! Optional ALSA or Windows XAudio2 game clients in the hardware-free test.
use crate::{Result, Rig, Task, check_mix_at, ensure, wait_for};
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

fn alsa32(rig: &Rig) -> Result<Task> {
    let player = rig.bin.with_file_name("alsa32");
    ensure(player.is_file(), "build tests/linux/alsa32.rs first")?;
    Ok(Task(
        rig.cmd(player)
            .env("ALSA_CONFIG_PATH", rig.home.path().join("alsa.conf"))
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

pub enum Client<'a> {
    Native,
    I686,
    Wine(&'a str),
}

pub fn run(rig: &Rig, web: bool, api: Client, high: bool) -> Result<()> {
    let i686 = matches!(api, Client::I686);
    let mut rate = 0;
    ensure(
        !high || rig.adaptive,
        "select --adaptive or --film with --high-rate",
    )?;
    if high {
        rig.metadata("clock.force-rate", 192000)?;
    }
    fs::write(
        rig.home.path().join("alsa.conf"),
        "pcm.!default { type pipewire server \"pipewire-0\" }\n",
    )?;
    let _firefox = if web { Some(rig.web()?) } else { None };
    let mut game = match api {
        Client::Wine(path) => windows(rig, path)?,
        Client::I686 => alsa32(rig)?,
        Client::Native => alsa(rig)?,
    };
    let count = if web { 2 } else { 1 };
    let direct = || -> Result<bool> {
        Ok(rig.status()?.iter().any(|n| {
            n["profile"].is_null() && n["direct_streams"] == count && n["running"] == true
        }))
    };
    wait_for("direct playback before inserting filter", || {
        if let Some(exit) = game.0.try_wait()? {
            return Err(format!("test player exited early: {exit}").into());
        }
        direct()
    })?;
    let profile = if rig.adaptive { "eq-air" } else { "game" };
    let mut engine = rig.run(profile, high)?;
    // A lone 44.1 kHz stream can drive the graph at its own rate.
    // Attach a monitor at the rate actually chosen for that run.
    wait_for("all test streams through the filter", || {
        Ok(rig.status()?.iter().any(|n| {
            rate = n["rate_hz"].as_u64().unwrap_or(0);
            n["profile"] == profile
                && n["filter_linked"] == true
                && (if high {
                    rate == 192000
                } else {
                    matches!(rate, 44100 | 48000)
                })
                && (!i686
                    || n["stream_pcm"].as_array().is_some_and(|items| {
                        items.iter().any(|p| {
                            p["channels"] == 2
                                && p["rate_hz"] == 44100
                                && p["sample_format"] == "S16LE"
                                && p["filtered"] == true
                        })
                    }))
                && (!rig.adaptive
                    || (n["adaptive"] == true
                        && n["film"] == rig.film
                        && n["reported_delay_frames"] == n["algorithmic_delay_frames"]
                        && n["air_status"]["tracked_streams"] == count
                        && n["air_status"]["mixed"] == web
                        && (if web {
                            n["air_hold"] == "mixed"
                        } else {
                            n["air_hold"].is_null()
                        })))
                && n["active_filter_channels"] == 2
                && n["streams_into_filter"] == count
                && n["direct_streams"] == 0
        }))
    })?;
    check_mix_at(rig, web, rate as usize)?;
    engine.stop()?;
    wait_for("direct playback after removing filter", direct)?;
    ensure(rig.default()? == "fixture.main", "default changed")?;
    if let Client::Wine(wine) = api {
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
    if i686 {
        fs::write(rig.home.path().join("stop.alsa32"), [])?;
        wait_for("32-bit ALSA client exit", || {
            Ok(game.0.try_wait()?.is_some())
        })?;
        ensure(game.0.wait()?.success(), "32-bit ALSA client failed")?;
    }
    let api = if matches!(api, Client::Wine(_)) {
        "XAudio2 2.8"
    } else if i686 {
        "32-bit ALSA PipeWire PCM"
    } else {
        "ALSA PipeWire PCM"
    };
    println!(
        "PASS  {api}, {count} active client(s), stereo {profile} at {rate} Hz and direct restoration"
    );
    Ok(())
}
