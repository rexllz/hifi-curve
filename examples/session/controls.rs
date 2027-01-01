//! Use the installed command interface against an isolated graph. No settings
//! or services in the desktop session participate in this test.
use super::{Result, Rig, Task, ensure, wait_for};
use serde_json::Value;
use std::fs::File;
use std::io::{Seek, Write};

// Classic checks edges above 12 kHz. Use the 14 kHz test signal instead
// of the 10 kHz Air 2 demo, and route it through a normal player.
fn stimulus(rig: &Rig) -> Result<Task> {
    if rig.adaptive {
        return Ok(Task(
            rig.cmd(rig.bin.with_file_name("hifi-control"))
                .arg("demo-limited-worker")
                .spawn()?,
        ));
    }
    let period: Vec<_> = (0..480)
        .flat_map(|i| {
            let level = 0.03 * super::transfer::probe::carriers(i, 48000);
            [level, -level].into_iter().flat_map(f32::to_le_bytes)
        })
        .collect();
    let mut file = tempfile::tempfile_in(rig.home.path())?;
    for _ in 0..2000 {
        file.write_all(&period)?;
    }
    file.rewind()?;
    Ok(Task(
        rig.cmd("pw-play")
            .args([
                "--raw",
                "--rate=48000",
                "--channels=2",
                "--format=f32",
                "--media-role=Music",
                "-",
            ])
            .stdin(file)
            .spawn()?,
    ))
}

// Keep two live, distinct ports on each side, but connect each to
// the other channel. Count-only checks would incorrectly approve this.
fn cross_pair(rig: &Rig, inlet: bool) -> Result<()> {
    let outputs = rig.output("pw-link", &["-o"])?;
    let inputs = rig.output("pw-link", &["-i"])?;
    let source = outputs
        .lines()
        .map(str::trim)
        .find(|p| p.ends_with(":output_FL") && p.starts_with("hifi-curve.out.") != inlet)
        .ok_or("missing left source")?;
    let sink = inputs
        .lines()
        .map(str::trim)
        .find(|p| p.ends_with(":playback_FL") && p.starts_with("hifi-curve.in.") == inlet)
        .ok_or("missing left destination")?;
    let right = source.replace(":output_FL", ":output_FR");
    let destination = sink.replace(":playback_FL", ":playback_FR");
    rig.output("pw-link", &["-d", source, sink])?;
    rig.output("pw-link", &["-d", &right, &destination])?;
    rig.link(source, &destination)?;
    rig.link(&right, sink)
}

pub fn run(rig: &Rig) -> Result<()> {
    let control = rig.bin.with_file_name("hifi-control");
    let (active_badge, selected) = if rig.film {
        ("EQ+Film", "EQ + Film")
    } else if rig.adaptive {
        ("EQ+A2", "EQ + Air+")
    } else {
        ("EQ+A1", "EQ + Air")
    };
    let read = |command: &str| -> Result<Value> {
        let output = rig.cmd(&control).arg(command).output()?;
        ensure(
            output.status.success(),
            &format!(
                "hifi-control {command} failed on the test graph: {}",
                String::from_utf8_lossy(&output.stderr)
            ),
        )?;
        Ok(serde_json::from_slice(&output.stdout)?)
    };
    let expect = |state: &str, text: &str| -> Result<()> {
        let mut last = None;
        wait_for(state, || {
            let view = read("status")?;
            let bar = read("bar")?;
            let matched =
                view["playback"]["state"] == state && bar["class"] == state && bar["text"] == text;
            if !matched {
                last = Some((
                    view["playback"].clone(),
                    bar["text"].clone(),
                    view["sink"]["air_hold"].clone(),
                ));
            }
            Ok(matched)
        })
        .inspect_err(|_| {
            eprintln!("expected {state} / {text}, last playback, badge and hold {last:?}")
        })
    };
    let mut filter = rig.run("eq-air", false)?;
    expect("idle", "Idle")?;
    for cmd in ["reload", "reload/default"] {
        ensure(
            !rig.cmd(&control).arg(cmd).output()?.status.success()
                && filter.0.try_wait()?.is_none(),
            "preview reload must leave a foreground controller alone",
        )?;
    }
    wait_for("idle filter settings on the top bar", || {
        let bar = read("bar")?;
        Ok(bar["text"] == "Idle"
            && bar["tooltip"]
                .as_str()
                .is_some_and(|s| s.contains(selected) && !s.contains("% active")))
    })?;
    let mut demo = stimulus(rig)?;
    expect("extending", active_badge)?;
    let reports = rig.reports_delay()?;
    wait_for("renderer and confirmed delay", || {
        let view = read("status")?;
        let expected = if rig.film { 4336 } else { 240 };
        Ok(view["film"] == rig.film
            && view["sink"]["classic_meter"] == !rig.adaptive
            && view["playback"]["classic_meter"] == !rig.adaptive
            && view["playback"]["film"] == rig.film
            && (!reports || view["sink"]["reported_delay_frames"] == expected)
            && view["playback"]["delay_confirmed"] == reports)
    })?;
    wait_for("measured addition on the top bar", || {
        Ok(read("bar")?["tooltip"]
            .as_str()
            .is_some_and(|s| s.contains("% active") && s.contains("dB below input RMS")))
    })?;
    wait_for("measured addition in the dashboard", || {
        let view = read("status")?;
        Ok(view["playback"]["addition"]
            .as_str()
            .is_some_and(|s| s.contains("dB below input RMS"))
            && view["sink"]["air_status"]["addition_db"]
                .as_f64()
                .is_some_and(|p| (-120.0..0.0).contains(&p)))
    })?;
    let pcm = |sample: &str, channels: u32| -> Result<()> {
        let view = read("status")?;
        let sink = &view["sink"];
        let input = &sink["stream_pcm"][0];
        let line = view["playback"]["pcm"]
            .as_str()
            .ok_or("missing playback PCM")?;
        ensure(
            input["sample_format"] == sample
                && input["channels"] == channels
                && input["filtered"] == true
                && sink["channels"] == 2
                && sink["sample_format"].is_string()
                && line.contains(sample)
                && read("bar")?["tooltip"]
                    .as_str()
                    .is_some_and(|s| s.contains(line)),
            "the bar and dashboard must agree on negotiated PCM",
        )
    };
    let float = if cfg!(target_endian = "little") {
        "F32LE"
    } else {
        "F32BE"
    };
    let int = if cfg!(target_endian = "little") {
        "S16LE"
    } else {
        "S16BE"
    };
    pcm(if rig.adaptive { int } else { float }, 2)?;
    let talk = Task(
        rig.cmd("pw-play")
            .args([
                "--raw",
                "--rate=48000",
                "--channels=2",
                "--format=s16",
                "--media-role=Communication",
                "-",
            ])
            .stdin(File::open("/dev/zero")?)
            .spawn()?,
    );
    expect("mixed", "EQ")?;
    ensure(
        read("status")?["playback"]["addition"].is_null(),
        "stale added signal on a mixed route",
    )?;
    ensure(
        read("status")?["sink"]["stream_pcm"]
            .as_array()
            .is_some_and(|s| s.len() == 2),
        "same-clock formats were merged",
    )?;
    ensure(
        !read("bar")?["tooltip"]
            .as_str()
            .unwrap_or_default()
            .contains("% active"),
        "previous activity remained visible during mixed playback",
    )?;
    demo.stop()?;
    expect("communication", "EQ")?;
    pcm(int, 2)?;
    drop(talk);
    expect("idle", "Idle")?;
    ensure(
        read("status")?["playback"]["pcm"].is_null(),
        "PCM outlived the last player",
    )?;
    // Only a tagged game that enters this filter pays the Film delay.
    // Use a stereo client with no name known to the controller.
    let game = Task(
        rig.cmd("pw-play")
            .args([
                "--raw",
                "--rate=48000",
                "--channels=2",
                "--format=s16",
                "--media-role=gAmE",
                "-",
            ])
            .stdin(File::open("/dev/zero")?)
            .spawn()?,
    );
    wait_for("filtered game and actual buffering", || {
        let view = read("status")?;
        let note = view["playback"]["latency_note"].is_string();
        let tip = read("bar")?["tooltip"]
            .as_str()
            .unwrap_or_default()
            .contains("Game audio");
        Ok(view["sink"]["filtered_game"] == true
            && view["playback"]["linked"] == true
            && view["playback"]["delay_confirmed"] == reports
            && note == rig.film
            && tip == rig.film)
    })?;
    drop(game);
    expect("idle", "Idle")?;
    ensure(
        read("status")?["playback"]["latency_note"].is_null(),
        "a closed game left a latency warning",
    )?;
    if !rig.adaptive {
        // The independent Classic switch without a rate bridge deliberately
        // falls back to EQ at 44.1 kHz. Verify this separately from a hold.
        rig.metadata("clock.force-rate", 44_100)?;
        let player = Task(
            rig.cmd("pw-play")
                .args(["--raw", "--rate=44100", "--channels=2", "--format=s16", "-"])
                .stdin(File::open("/dev/zero")?)
                .spawn()?,
        );
        expect("unsupported", "EQ")?;
        let view = read("status")?;
        ensure(
            view["playback"]["delay_ms"] == 0.0 && view["playback"]["analysis"].is_null(),
            "Classic clock fallback retained latency or activity",
        )?;
        drop(player);
        expect("idle", "Idle")?;
        rig.metadata("clock.force-rate", 48_000)?;
    }
    for (channels, role) in [("1", "Music"), ("2", "Production")] {
        let ambiguous = Task(
            rig.cmd("pw-play")
                .args([
                    "--raw",
                    "--rate=44100",
                    "--channels",
                    channels,
                    "--format=s16",
                    "--media-role",
                    role,
                    "-",
                ])
                .stdin(File::open("/dev/zero")?)
                .spawn()?,
        );
        expect("route-unknown", "EQ")?;
        pcm(int, channels.parse()?)?;
        if channels == "1" {
            ensure(
                read("status")?["playback"]["reason"]
                    .as_str()
                    .is_some_and(|s| s.contains("Mono")),
                "mono routing lacks a reason",
            )?;
        }
        drop(ambiguous);
        expect("idle", "Idle")?;
    }
    // One visible stereo client can itself be a processor with an
    // unknown number of upstream sources. Never inspect those sources.
    for props in [
        "{ node.link-group = \"new-emulated-processor\" }",
        "{ node.virtual = true }",
    ] {
        let relay = Task(
            rig.cmd("pw-play")
                .args([
                    "--raw",
                    "--rate=48000",
                    "--channels=2",
                    "--format=s16",
                    "--media-role=Music",
                    "--properties",
                    props,
                    "-",
                ])
                .stdin(File::open("/dev/zero")?)
                .spawn()?,
        );
        expect("indirect", "EQ")?;
        ensure(
            read("status")?["playback"]["analysis"].is_null(),
            "a processing node was treated as an individual player",
        )?;
        drop(relay);
        expect("idle", "Idle")?;
    }
    let mut replay = stimulus(rig)?;
    expect("extending", active_badge)?;
    // Interrupt one side of the return on the isolated server.
    let ports = rig.output("pw-link", &["-o"])?;
    let port = ports
        .lines()
        .map(str::trim)
        .find(|p| p.starts_with("hifi-curve.out.") && p.ends_with(":output_FR"))
        .ok_or("missing right return")?;
    rig.output("pw-link", &["-d", port, "fixture.main:playback_FR"])?;
    wait_for("stereo recovery or direct playback", || {
        let p = read("status")?;
        Ok(p["playback"]["state"] == "direct" || p["playback"]["linked"] == true)
    })?;
    ensure(
        filter.0.try_wait()?.is_none(),
        "controller exited on a broken return",
    )?;
    filter.stop()?;
    expect("direct", "Direct")?;
    let mut second = rig.run("eq-air", false)?;
    expect("extending", active_badge)?;
    // This time remove one input link from a confirmed stereo player.
    let sources = rig.output("pw-link", &["-o"])?;
    let source = sources
        .lines()
        .map(str::trim)
        .find(|p| !p.starts_with("hifi-curve.") && p.ends_with(":output_FL"))
        .ok_or("missing stereo source")?;
    let inputs = rig.output("pw-link", &["-i"])?;
    let destination = inputs
        .lines()
        .map(str::trim)
        .find(|p| p.starts_with("hifi-curve.in.") && p.ends_with(":playback_FL"))
        .ok_or("missing filter input")?;
    rig.output("pw-link", &["-d", source, destination])?;
    wait_for("stereo input recovery or direct playback", || {
        let p = read("status")?;
        Ok(p["playback"]["state"] == "direct" || p["playback"]["state"] == "extending")
    })?;
    ensure(
        second.0.try_wait()?.is_none(),
        "controller exited on a broken input",
    )?;
    second.stop()?;
    expect("direct", "Direct")?;
    for inlet in [false, true] {
        let mut crossed = rig.run("eq-air", false)?;
        expect("extending", active_badge)?;
        cross_pair(rig, inlet)?;
        let route = read("status")?;
        ensure(
            route["playback"]["linked"] == false && route["playback"]["adding"] != true,
            "a crossed stereo pair was reported as healthy",
        )?;
        expect("direct", "Direct")?;
        ensure(
            crossed.0.try_wait()?.is_none(),
            "crossed links stopped the controller",
        )?;
        crossed.stop()?;
        expect("direct", "Direct")?;
    }
    // A patch bay can leave the same player on both paths. A dry copy
    // delayed by Film would create an echo even with synthesis held.
    let mut duplicate = rig.run("eq-air", false)?;
    expect("extending", active_badge)?;
    for side in ["FL", "FR"] {
        rig.link(
            &source.replace(":output_FL", &format!(":output_{side}")),
            &format!("fixture.main:playback_{side}"),
        )?;
    }
    // pw-link can return before the second link becomes active.
    wait_for("withdraw duplicate direct and filtered playback", || {
        let view = read("status")?;
        Ok(view["playback"]["linked"] == false && view["playback"]["adding"] != true)
    })?;
    expect("direct", "Direct")?;
    ensure(
        duplicate.0.try_wait()?.is_none(),
        "duplicate playback stopped the controller",
    )?;
    wait_for(
        "one direct link to each side after duplicate withdrawal",
        || {
            let links = rig.output("pw-link", &["-l"])?;
            Ok(["FL", "FR"].into_iter().all(|side| {
                let from = source.replace(":output_FL", &format!(":output_{side}"));
                let to = format!("|-> fixture.main:playback_{side}");
                let lines = links.lines().map(str::trim).collect::<Vec<_>>();
                lines.iter().filter(|&&s| s == to).count() == 1
                    && lines.windows(2).any(|p| p[0] == from && p[1] == to)
            }))
        },
    )?;
    duplicate.stop()?;
    replay.stop()?;
    expect("idle", "Idle")?;
    let mut mono_filter = rig.run("eq-air", false)?;
    let mono = Task(
        rig.cmd("pw-play")
            .args(["--raw", "--rate=44100", "--channels=1", "--format=s16", "-"])
            .stdin(File::open("/dev/zero")?)
            .spawn()?,
    );
    expect("route-unknown", "EQ")?;
    let inputs = rig.output("pw-link", &["-i"])?;
    let dest = inputs
        .lines()
        .map(str::trim)
        .find(|p| p.starts_with("hifi-curve.in.") && p.ends_with(":playback_FR"))
        .ok_or("missing right input for mono playback")?;
    let links = rig.output("pw-link", &["-l"])?;
    let port = links
        .lines()
        .map(str::trim)
        .skip_while(|p| *p != dest)
        .nth(1)
        .and_then(|s| s.strip_prefix("|<- "))
        .ok_or("unlinked mono playback")?;
    rig.output("pw-link", &["-d", port, dest])?;
    wait_for("restore both mono legs or fall back to direct", || {
        let p = read("status")?;
        Ok(p["playback"]["state"] == "direct"
            || (p["playback"]["state"] == "route-unknown"
                && rig
                    .output("pw-link", &["-l"])?
                    .lines()
                    .map(str::trim)
                    .any(|l| l == format!("|-> {dest}"))))
    })?;
    drop(mono);
    mono_filter.stop()?;
    expect("idle", "Idle")?;
    let mut replay = stimulus(rig)?;
    expect("direct", "Direct")?;
    let mut eq = rig.run_with_eq("eq", true, Some("1.5,0.75,0,-0.5,-0.5"))?;
    expect("eq", "EQ")?;
    let current = read("status")?;
    ensure(
        current["foreground"] == true
            && current["preset"] == "Warm"
            && current["high"] == true
            && current["sink"]["manual_eq"] == "1.5,0.75,0,-0.5,-0.5"
            && current["eq_model"]["centers_hz"] == serde_json::json!(hifi_curve::tone::CENTERS)
            && read("bar")?["tooltip"]
                .as_str()
                .is_some_and(|v| v.contains("Warm")),
        "foreground EQ, rate request or bar details did not follow the worker",
    )?;
    rig.add_output(
        "fixture.voice",
        90,
        "FL FR",
        "device.api=bluez5 device.profile.name=HFP_HF api.bluez5.codec=msbc",
    )?;
    wait_for("voice output", || {
        Ok(rig.status()?.iter().any(|v| v["call"] == true))
    })?;
    let list = rig.status()?;
    let id = list
        .iter()
        .find(|v| v["call"] == true)
        .ok_or("missing voice output")?["id"]
        .to_string();
    let main = list
        .iter()
        .find(|n| n["eligible"] == true)
        .ok_or("missing main output")?["id"]
        .to_string();
    // Closing a link between registry enumeration and binding may return
    // ENOENT for its proxy. It must not tear down the entire host or reader.
    std::thread::scope(|scope| -> Result<()> {
        let switches = scope.spawn(|| {
            for _ in 0..18 {
                for dev in [&id, &main] {
                    if rig.output("wpctl", &["set-default", dev]).is_err() {
                        return false;
                    }
                    std::thread::sleep(std::time::Duration::from_millis(12));
                }
            }
            true
        });
        for _ in 0..90 {
            rig.status()?;
        }
        ensure(switches.join().unwrap_or(false), "output switching failed")
    })?;
    expect("eq", "EQ")?;
    let selected = read("status")?;
    let seen = selected["output_ref"]
        .as_str()
        .ok_or("no output reference")?;
    let same = read(&format!("volume/39/{seen}"))?;
    ensure(same["volume"] == 39, "volume change missed current output")?;
    rig.output("wpctl", &["set-default", &id])?;
    expect("call", "Direct")?;
    let voice = read("status")?;
    ensure(
        voice["codec"] == "MSBC"
            && voice["playback"]["transport"] == "Bluetooth · MSBC"
            && voice["sink"]["bluetooth_codec"] == "MSBC"
            && voice["sink"]["profile"].is_null()
            && read("bar")?["tooltip"]
                .as_str()
                .is_some_and(|v| v.contains("Bluetooth · MSBC")),
        "Bluetooth call transport is missing from the bypassed path",
    )?;
    for action in [format!("volume/43/{seen}"), format!("mute/{seen}")] {
        let stale = rig.cmd(&control).arg(action).output()?;
        ensure(
            !stale.status.success()
                && String::from_utf8_lossy(&stale.stderr).contains("Output changed"),
            "accepted stale output",
        )?;
    }
    let view = read("status")?;
    ensure(
        view["preset"] == "Warm" && view["high"] == true && view["foreground"] == true,
        "eligible secondary output lost the session settings",
    )?;
    ensure(
        view["playback"]["eq"] == false && view["playback"]["adding"] == false,
        "another output supplied a stale effect",
    )?;
    ensure(
        view["volume"] == voice["volume"] && view["muted"] == voice["muted"],
        "stale change reached different output",
    )?;
    // Pin a client to the hardware that is no longer the default. A live
    // secondary path needs its own details in the tooltip and both panels.
    let mut pinned = Task(
        rig.cmd("pw-play")
            .args([
                "--raw",
                "--rate=44100",
                "--channels=2",
                "--format=s16",
                "--target",
                "fixture.main",
                "-",
            ])
            .stdin(File::open("/dev/zero")?)
            .spawn()?,
    );
    let secondary = |badge: &str| -> Result<bool> {
        let view = read("status")?;
        let bar = read("bar")?;
        let other = &view["other_outputs"][0];
        let p = &other["playback"];
        let title = format!("Output {main}");
        let detail = p["detail"].as_str().unwrap_or_default();
        let summary = other["summary"].as_str().unwrap_or_default();
        let tooltip = bar["tooltip"].as_str().unwrap_or_default();
        Ok(bar["text"] == badge
            && view["playback"]["eq"] == false
            && other["title"] == title
            && p["live"] == true
            && p["source_rates"] == "44.1 kHz"
            && !detail.is_empty()
            && summary.starts_with(detail)
            && summary.contains(&format!("In 44.1 kHz {int} · 2 ch"))
            && other["line"] == format!("{title} · {summary}")
            && tooltip.contains(&format!("{title}  {summary}")))
    };
    wait_for("simultaneous playback on two devices", || {
        secondary("Direct⁺")
    })?;
    replay.stop()?;
    wait_for("an idle default with a playing second device", || {
        secondary("Idle⁺")
    })?;
    pinned.stop()?;
    expect("call", "Idle")?;
    ensure(
        read("status")?["other_outputs"] == serde_json::json!([]),
        "the secondary device kept a stale line after playback",
    )?;
    println!("PASS  pinned output details follow concurrent playback and an idle default");
    eq.stop()?;
    println!(
        "PASS  bar and dashboard agree on idle, synthesis, mixed, speech, mono, production, duplicate paths, broken and crossed input and return links, direct, EQ and voice routes across 36 switches"
    );
    Ok(())
}

pub fn policy_restart(rig: &mut Rig) -> Result<()> {
    if !rig.adaptive {
        rig.metadata("clock.force-rate", 48_000)?;
    }
    let mut filter = rig.run("eq-air", false)?;
    let _player = Task(
        rig.cmd("pw-play")
            .args(["--raw", "--rate=32000", "--channels=2", "--format=s16", "-"])
            .stdin(File::open("/dev/zero")?)
            .spawn()?,
    );
    let active = |rig: &Rig| -> Result<bool> {
        let nodes = rig.status()?;
        Ok(nodes.len() == 1
            && nodes[0]["filter_linked"] == true
            && nodes[0]["streams_into_filter"] == 1
            && nodes[0]["direct_streams"] == 0
            && nodes[0]["air_status"]["tracked_streams"] == 1
            && nodes[0]["air_status"]["source_hz"] == 32000
            && nodes[0]["air_status"]["state"] == "quiet")
    };
    wait_for("initial filter before policy restart", || active(rig))?;
    for _ in 0..3 {
        rig.stop_policy()?;
        wait_for("withdraw filters when the policy manager leaves", || {
            let nodes = rig.status()?;
            Ok(nodes.len() == 1
                && nodes[0]["profile"].is_null()
                && nodes[0]["air_status"].is_null())
        })?;
        ensure(
            filter.0.try_wait()?.is_none(),
            "controller exited during policy restart",
        )?;
        rig.start_policy()?;
        wait_for("recover active playback after policy restart", || {
            active(rig)
        })?;
    }
    filter.stop()?;
    wait_for("direct playback after recovery", || {
        Ok(rig
            .status()?
            .iter()
            .any(|n| n["profile"].is_null() && n["direct_streams"] == 1))
    })?;
    println!("PASS  three policy restarts with the same 32 kHz client and controller");
    Ok(())
}

// A deliberately hot, boosted tone goes only to this fixture's null sink.
// Each low segment outlasts the four-second warning and both UI refreshes.
pub fn headroom(rig: &Rig, eq_only: bool) -> Result<()> {
    let profile = if eq_only { "eq" } else { "eq-air" };
    let mut worker = rig.run_with_eq(profile, false, Some("0,0,4,0,0"))?;
    let ctl = rig.bin.with_file_name("hifi-control");
    let read = |cmd: &str| -> Result<Value> {
        let r = rig.cmd(&ctl).arg(cmd).output()?;
        ensure(r.status.success(), "control snapshot failed")?;
        Ok(serde_json::from_slice(&r.stdout)?)
    };
    let expect = |peak: bool| -> Result<bool> {
        let view = read("status")?;
        let p = &view["playback"];
        let sink = &view["sink"];
        let bar = read("bar")?;
        Ok(p["eq"] == true
            && p["linked"] == true
            && sink["peak_guard_recent"] == peak
            && p["peak_warning"].is_string() == peak
            && bar["text"]
                .as_str()
                .is_some_and(|s| s.ends_with('!') == peak)
            && bar["tooltip"]
                .as_str()
                .is_some_and(|s| s.contains("Peak guard") == peak)
            && (!eq_only
                || (sink["adaptive"] == false
                    && sink["classic_meter"] == false
                    && sink["air_status"].is_null())))
    };
    let client = |hot: bool| -> Result<Task> {
        let mut file = tempfile::tempfile_in(rig.home.path())?;
        for i in 0..12 {
            let amplitude: f32 = if hot && (i == 0 || i >= 7) {
                0.92
            } else {
                0.05
            };
            let audio: Vec<_> = (0..48000)
                .flat_map(|t| {
                    let v = amplitude
                        * (std::f32::consts::TAU * hifi_curve::eq::CENTERS[2] as f32 * t as f32
                            / 48000.)
                            .sin();
                    [v, -v * 0.5].into_iter().flat_map(f32::to_le_bytes)
                })
                .collect();
            file.write_all(&audio)?;
        }
        file.rewind()?;
        Ok(Task(
            rig.cmd("pw-play")
                .args(["--raw", "--format=f32", "--rate=48000", "--channels=2", "-"])
                .stdin(file)
                .spawn()?,
        ))
    };
    let mut peaks = client(true)?;
    wait_for("boosted frame reaches both surfaces", || expect(true))?;
    wait_for("quiet segment clears the notice", || expect(false))?;
    wait_for("second boosted segment", || expect(true))?;
    peaks.stop()?;
    wait_for("idle has no peak reading", || {
        let v = read("status")?;
        Ok(v["playback"]["live"] == false
            && v["sink"]["peak_guard_recent"].is_null()
            && v["playback"]["peak_warning"].is_null())
    })?;
    let mut quiet = client(false)?;
    wait_for(
        "new player on the same clock clears the old warning",
        || expect(false),
    )?;
    worker.stop()?;
    wait_for("direct has no previous EQ warning", || {
        let v = read("status")?;
        Ok(v["playback"]["state"] == "direct"
            && v["sink"]["peak_guard_recent"].is_null()
            && v["playback"]["peak_warning"].is_null())
    })?;
    quiet.stop()?;
    println!("PASS  {profile} guard warning, expiry and replacement");
    Ok(())
}
