//! End-to-end test on a new, hardware-free server. No desktop configuration.
mod client;
mod compat;
mod game;
mod server;
mod soak;
mod tones;
mod transfer;
use server::{Rig, Task};
use std::{
    env, fs,
    thread::sleep,
    time::{Duration, Instant},
};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

fn wait_for(label: &str, mut condition: impl FnMut() -> Result<bool>) -> Result<()> {
    let start = Instant::now();
    loop {
        if condition()? {
            return Ok(());
        }
        if start.elapsed() > Duration::from_secs(8) {
            return Err(format!("timeout: {label}").into());
        }
        sleep(Duration::from_millis(40));
    }
}

fn ensure(ok: bool, why: &str) -> Result<()> {
    if ok {
        Ok(())
    } else {
        Err(why.to_owned().into())
    }
}

fn check_mix(rig: &Rig, web: bool) -> Result<()> {
    check_mix_at(rig, web, 48000)
}

fn check_mix_at(rig: &Rig, web: bool, rate: usize) -> Result<()> {
    let count = rate + rate / 4;
    // A named monitor target can be re-routed to the input of the smart filter.
    // Patch the actual null device ports explicitly to observe the return path.
    let output = rig.home.path().join("mix.pcm");
    let mut capture = Task(
        rig.cmd("pw-cat")
            .args([
                "-a",
                "-r",
                "--target",
                "0",
                "--rate",
                &rate.to_string(),
                "--channels",
                "6",
                "--channel-map",
                "FL,FR,RL,RR,SL,SR",
                "--format",
                "f32",
                "-P",
                "{node.name=test.monitor adapter.auto-port-config={mode=dsp position=preserve}}",
                "-n",
                &count.to_string(),
                "-",
            ])
            .stdout(fs::File::create(&output)?)
            .spawn()?,
    );
    rig.ports("test.monitor:input_FR")?;
    for ch in ["FL", "FR"] {
        rig.link(
            &format!("fixture.main:monitor_{ch}"),
            &format!("test.monitor:input_{ch}"),
        )?;
    }
    let ports = rig.output("pw-link", &["-o"])?;
    let out = ports
        .lines()
        .find_map(|p| {
            p.trim()
                .strip_suffix(":output_FL")
                .filter(|s| s.starts_with("hifi-curve.out."))
        })
        .unwrap();
    let input = ports
        .lines()
        .find_map(|p| {
            p.trim()
                .strip_suffix(":monitor_FL")
                .filter(|s| s.starts_with("hifi-curve.in."))
        })
        .unwrap();
    for (suffix, rear, side) in [("FL", "RL", "SL"), ("FR", "RR", "SR")] {
        rig.link(
            &format!("{out}:output_{suffix}"),
            &format!("test.monitor:input_{rear}"),
        )?;
        rig.link(
            &format!("{input}:monitor_{suffix}"),
            &format!("test.monitor:input_{side}"),
        )?;
    }
    sleep(Duration::from_millis(200));
    let snapshot = rig.output("pw-link", &["-l"])?;
    wait_for("mix monitor", || Ok(capture.0.try_wait()?.is_some()))?;
    let raw = fs::read(output)?;
    ensure(raw.len() == 24 * count, "incomplete monitor buffer")?;
    let mut bad = false;
    for ch in 0..3 {
        let signal: Vec<_> = raw.as_chunks::<24>().0[rate / 4..]
            .iter()
            .flat_map(|f| &f[ch * 8..ch * 8 + 8])
            .copied()
            .collect();
        println!("{} tap", ["Output", "Filter", "Input"][ch]);
        if let Err(error) = tones::check(&signal, web, rate) {
            eprintln!("{error}");
            bad = true;
        }
    }
    if bad {
        return Err(format!("Unexpected channel routing\n{snapshot}").into());
    }
    Ok(())
}

fn routes(rig: &Rig, web: bool) -> Result<()> {
    let first = rig
        .status()?
        .into_iter()
        .find(|n| n["eligible"] == true)
        .ok_or("missing main sink")?;
    let id = first["id"].clone();
    let _firefox = if web { Some(rig.web()?) } else { None };
    let game = rig.game("pipewire")?;
    let clients = if web { 2 } else { 1 };
    let connected = |filtered: bool| -> Result<bool> {
        Ok(rig.status()?.iter().any(|n| {
            n["id"] == id
                && n["running"] == true
                && if filtered {
                    n["active_filter_channels"] == 2
                        && n["streams_into_filter"] == clients
                        && n["direct_streams"] == 0
                } else {
                    n["profile"].is_null() && n["direct_streams"] == clients
                }
        }))
    };
    wait_for("initial direct playback", || connected(false))?;
    let mut engine = rig.run("balanced", false)?;
    wait_for("insert during playback", || connected(true))?;
    let mut duplicate = Task(rig.cmd(&rig.bin).args(["run", "game"]).spawn()?);
    wait_for("duplicate instance refused", || {
        Ok(duplicate.0.try_wait()?.is_some())
    })?;
    ensure(
        !duplicate.0.wait()?.success() && connected(true)?,
        "duplicate affected playback",
    )?;
    ensure(
        rig.default()? == "fixture.main",
        "changed default on insertion",
    )?;
    println!("Active playback paths: {clients}, through filter: {clients}");
    for _ in 0..if env::args().any(|s| s == "--stress") {
        16
    } else {
        1
    } {
        check_mix(rig, web)?;
    }
    drop(game);
    let _pulse = rig.game("pulseaudio")?;
    wait_for("SDL Pulse playback", || connected(true))?;
    check_mix(rig, web)?;
    rig.add_sink("fixture.mono", 100, "MONO")?;
    rig.add_sink("fixture.surround", 110, "FL FR FC LFE RL RR")?;
    rig.add_sink("fixture.second", 800, "FL FR")?;
    let mut other = None;
    wait_for("second sink and exclusions", || {
        let nodes = rig.status()?;
        other = nodes
            .iter()
            .find(|n| n["id"] != id && n["profile"] == "balanced")
            .and_then(|n| n["id"].as_u64());
        Ok(nodes.len() == 4
            && other.is_some()
            && nodes
                .iter()
                .filter(|n| n["eligible"] == false && n["profile"].is_null())
                .count()
                == 2)
    })?;
    let other = other.ok_or("no second filter")?;
    rig.output("wpctl", &["set-default", &other.to_string()])?;
    wait_for("move to second device", || {
        Ok(rig.status()?.iter().any(|n| {
            n["id"] == other
                && n["active_filter_channels"] == 2
                && n["streams_into_filter"]
                    .as_u64()
                    .is_some_and(|count| count > 0)
        }))
    })?;
    rig.output("pw-cli", &["destroy", &other.to_string()])?;
    wait_for("recover after unplug", || connected(true))?;
    engine.stop()?;
    wait_for("graceful direct playback", || connected(false))?;
    let mut engine = rig.run("game", false)?;
    wait_for("game profile", || connected(true))?;
    engine.0.kill()?;
    engine.0.wait()?;
    wait_for("direct playback after controller crash", || {
        connected(false)
    })?;
    ensure(
        rig.default()? == "fixture.main",
        "changed default after crash",
    )?;
    let mut engine = rig.run("balanced", false)?;
    wait_for("controller recovery", || connected(true))?;
    // Only signal the child of our own test controller.
    let pid = engine.0.id();
    let child: i32 = fs::read_to_string(format!("/proc/{pid}/task/{pid}/children"))?
        .split_whitespace()
        .next()
        .ok_or("missing test filter client")?
        .parse()?;
    ensure(child > 1, "invalid test pid")?;
    // SAFETY: the child is a private worker identified through the test controller.
    unsafe {
        libc::kill(child, libc::SIGKILL);
    }
    wait_for("worker exit", || Ok(engine.0.try_wait()?.is_some()))?;
    wait_for("direct playback after worker crash", || connected(false))?;
    println!("PASS  insertion, switching, unplug, exclusions, stop and both failure paths");
    Ok(())
}

fn high(rig: &Rig, web: bool) -> Result<()> {
    let _engine = rig.run("balanced", true)?;
    let _game = rig.game("pulseaudio")?;
    let _firefox = if web { Some(rig.web()?) } else { None };
    let clients = if web { 2 } else { 1 };
    wait_for("48 kHz client on 192 kHz output", || {
        Ok(rig.status()?.iter().any(|n| {
            n["rate_hz"] == 192000
                && n["active_filter_channels"] == 2
                && n["streams_into_filter"] == clients
                && n["direct_streams"] == 0
                && n["stream_rates_hz"] == serde_json::json!([48000])
        }))
    })?;
    check_mix_at(rig, web, 192000)?;
    println!("PASS  {clients} client(s) at 48 kHz to 192 kHz virtual output");
    // Both simulated outputs advertise raw high rates and two channels.
    // The Bluetooth policy must come from the backend and profile.
    rig.add_output(
        "fixture.stereo",
        100,
        "FL FR",
        "device.api=bluez5 api.bluez5.profile=a2dp-sink",
    )?;
    rig.add_output(
        "fixture.call",
        90,
        "FL FR",
        "device.api=bluez5 api.bluez5.profile=headset-head-unit",
    )?;
    wait_for("Bluetooth stereo and call exclusions", || {
        let nodes = rig.status()?;
        Ok(nodes.len() == 3
            && nodes.iter().any(|n| {
                n["wireless"] == true
                    && n["profile"] == "balanced"
                    && n["best_high_rate_hz"].is_null()
            })
            && nodes
                .iter()
                .any(|n| n["wireless"] == true && n["eligible"] == false && n["profile"].is_null()))
    })?;
    let graph: serde_json::Value = serde_json::from_str(&rig.output("pw-dump", &[])?)?;
    let returns: Vec<_> = graph
        .as_array()
        .ok_or("invalid PipeWire dump")?
        .iter()
        .map(|o| &o["info"]["props"])
        .filter(|p| {
            p["node.name"]
                .as_str()
                .is_some_and(|s| s.starts_with("hifi-curve.out."))
        })
        .collect();
    ensure(
        returns.len() == 2
            && returns
                .iter()
                .filter(|p| p["node.rate"] == "1/192000")
                .count()
                == 1
            && returns.iter().filter(|p| p["node.rate"].is_null()).count() == 1,
        "unexpected wireless rate request",
    )?;
    println!("PASS  simulated Bluetooth stereo without rate request and skipped call profile");
    Ok(())
}

fn autoeq(rig: &Rig) -> Result<()> {
    let mut engine = rig.run("eq", false)?;
    rig.add_sink("WH-1000XM4", 900, "FL FR")?;
    wait_for("plugged model matched independently", || {
        let sinks = rig.status()?;
        Ok(sinks.len() == 2
            && sinks.iter().all(|s| s["profile"] == "eq")
            && sinks
                .iter()
                .filter(|s| s["autoeq"] == "Sony WH-1000XM4" && s["autoeq_weights"].is_string())
                .count()
                == 1)
    })?;
    engine.stop()?;
    wait_for("detach", || {
        Ok(rig.status()?.iter().all(|s| s["profile"].is_null()))
    })?;
    let _manual = rig.run_with_eq("eq", false, Some("0,0,0,0,0"))?;
    wait_for("manual curve wins", || {
        Ok(rig
            .status()?
            .iter()
            .all(|s| s["profile"] == "eq" && s["autoeq"].is_null()))
    })?;
    println!("PASS  AutoEq hotplug, unknown output and manual override");
    Ok(())
}

fn demo(rig: &Rig) -> Result<()> {
    let mut playback = Task(
        rig.cmd(rig.bin.with_file_name("hifi-control"))
            .arg("demo-worker")
            .spawn()?,
    );
    let started = Instant::now();
    for mode in ["eq", "eq-air", "air-only"] {
        if mode != "eq" && !hifi_curve::Profile::AirOnly.available() {
            continue;
        }
        let mut filter = rig.run(mode, false)?;
        wait_for("demo routed", || {
            Ok(rig.status()?.iter().any(|o| {
                o["profile"] == mode
                    && o["streams_into_filter"] == 1
                    && o["active_filter_channels"] == 2
            }))
        })?;
        let path = rig.home.path().join("demo.f32");
        let mut capture = Task(
            rig.cmd("pw-cat")
                .args([
                    "-a",
                    "-r",
                    "--target",
                    "0",
                    "--rate",
                    "48000",
                    "--channels",
                    "2",
                    "--format",
                    "f32",
                    "-P",
                    "{node.name=test.demo adapter.auto-port-config={mode=dsp position=preserve}}",
                    "-n",
                    "48000",
                    "-",
                ])
                .stdout(fs::File::create(&path)?)
                .spawn()?,
        );
        rig.ports("test.demo:input_FR")?;
        for ch in ["FL", "FR"] {
            rig.link(
                &format!("fixture.main:monitor_{ch}"),
                &format!("test.demo:input_{ch}"),
            )?;
        }
        wait_for("demo capture", || Ok(capture.0.try_wait()?.is_some()))?;
        let bytes = fs::read(path)?;
        ensure(bytes.len() == 48000 * 8, "incomplete demo")?;
        for ch in 0..2 {
            ensure(
                bytes
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .skip(ch)
                    .step_by(2)
                    .any(|s| f32::from_le_bytes(*s).abs() > 0.01),
                "silent demo",
            )?;
        }
        filter.stop()?;
        wait_for("demo teardown", || {
            Ok(rig.status()?.iter().all(|o| o["profile"].is_null()))
        })?;
        println!("PASS  demo stereo playback through {mode}");
    }
    while playback.0.try_wait()?.is_none() {
        ensure(started.elapsed().as_secs() < 45, "demo did not stop")?;
        sleep(Duration::from_millis(100));
    }
    ensure(
        playback.0.wait()?.success() && started.elapsed().as_secs() >= 36,
        "demo ended early",
    )?;
    println!("PASS  demo finished automatically");
    Ok(())
}

fn main() -> Result<()> {
    let opts: Vec<String> = env::args().skip(1).collect();
    if let [side, rate, q] = opts.as_slice()
        && matches!(side.as_str(), "play" | "capture")
    {
        let (rate, q) = (rate.parse()?, q.parse()?);
        ensure(
            (44100..=192000).contains(&rate) && (128..=1024).contains(&q),
            "invalid test format",
        )?;
        return client::worker(side == "play", rate, q);
    }
    let has = |arg: &str| opts.iter().any(|s| s == arg);
    if has("--autoeq") {
        return autoeq(&Rig::new()?);
    }
    if has("--demo") {
        return demo(&Rig::new()?);
    }
    if has("--game-worker") {
        return Ok(game::play()?);
    }
    if let Some(i) = opts.iter().position(|s| s == "--wine") {
        let wine = opts
            .get(i + 1)
            .ok_or("provide an absolute Wine loader path")?;
        return compat::run(&Rig::new()?, has("--browser"), Some(wine));
    }
    if has("--alsa") {
        return compat::run(&Rig::new()?, has("--browser"), None);
    }
    if let Some(i) = opts.iter().position(|s| s == "--soak") {
        let seconds: u32 = opts.get(i + 1).ok_or("provide soak duration")?.parse()?;
        let mode = opts.get(i + 2).ok_or("provide soak profile")?;
        return soak::run(&Rig::new()?, seconds, mode, has("--browser"));
    }
    if !has("--timing-only") {
        routes(&Rig::new()?, has("--browser"))?;
        high(&Rig::new()?, has("--browser"))?;
    }
    if !has("--routes-only") {
        transfer::tests(&Rig::new()?, has("--matrix"))?;
    }
    Ok(())
}
