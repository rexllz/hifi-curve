//! Keep one stream and both taps alive while changing EQ with the real
//! controller. Service stubs run only in the private test environment.
use super::{Result, Rig, ensure, transfer};
use hifi_curve::Profile;
use serde_json::Value;
use std::{
    env, fs,
    os::unix::fs::symlink,
    path::Path,
    thread::sleep,
    time::{Duration, Instant},
};

const PID: &str = "HIFI_CURVE_TEST_HOST";
const RESTART: &str = "HIFI_CURVE_TEST_RESTART";

// Simulate an installed service waiting in RestartSec, then a transient
// preview that also stays in activation. No systemd call leaves the fixture.
fn restart_manager(role: &str, args: &[String]) -> Result<()> {
    let phase = fs::read_to_string("restart.phase")?;
    let installed = "hifi-curve.service";
    let preview = "hifi-curve-preview.service";
    let unit = args.last().map(String::as_str).unwrap_or_default();
    match (role, args.get(1).map(String::as_str)) {
        ("systemd-run", _)
            if phase == "stopped"
                && args
                    .iter()
                    .any(|s| s == "--unit=hifi-curve-preview.service") =>
        {
            fs::write("restart.phase", "preview")?
        }
        ("systemctl", Some("show")) if args.iter().any(|s| s == "MainPID") => println!("0"),
        ("systemctl", Some("show")) if args.iter().any(|s| s == "ActiveState") => {
            let pending = (phase == "restart" && unit == installed)
                || (phase == "preview" && unit == preview);
            println!("{}", if pending { "activating" } else { "inactive" });
        }
        ("systemctl", Some("stop")) if unit == installed && phase == "restart" => {
            fs::write("restart.phase", "stopped")?
        }
        ("systemctl", Some("stop")) if unit == preview && phase == "preview" => {
            fs::write("restart.phase", "cancelled")?
        }
        ("systemctl", Some("start")) if unit == installed && phase == "cancelled" => {
            fs::write("restart.phase", "restored")?
        }
        _ => return Err("no active test service".into()),
    }
    Ok(())
}

pub(super) fn test_manager(args: &[String]) -> Option<Result<()>> {
    let arg = env::args().next()?;
    let role = Path::new(&arg).file_name()?.to_str()?;
    if !matches!(role, "systemctl" | "systemd-run") {
        return None;
    }
    Some((|| {
        ensure(
            env::var("HIFI_CURVE_PRIVATE_TEST").as_deref() == Ok("1")
                && env::current_dir()?.join("test.conf").is_file(),
            "private test only",
        )?;
        if env::var_os(RESTART).is_some() {
            return restart_manager(role, args);
        }
        let host = env::var(PID)?.parse::<u32>()?;
        ensure(
            role == "systemctl"
                && args
                    .last()
                    .is_some_and(|s| s == "hifi-curve-preview.service"),
            "preview only",
        )?;
        match args.get(1).map(String::as_str) {
            Some("show") => println!("{host}"),
            Some("is-active") => (),
            _ => return Err("changing the service would interrupt playback".into()),
        }
        Ok(())
    })())
}

pub fn run(rig: &Rig, eq_only: bool, high: bool) -> Result<()> {
    let profile = if eq_only { Profile::Eq } else { Profile::EqAir };
    let (rate, quantum) = if high { (192000, 1024) } else { (48000, 256) };
    rig.metadata("clock.force-rate", rate)?;
    rig.metadata("clock.force-quantum", quantum)?;
    let dir = rig.home.path();
    let bin = dir.join("bin");
    fs::create_dir(&bin)?;
    for name in ["systemctl", "systemd-run"] {
        symlink(env::current_exe()?, bin.join(name))?;
    }
    let path = env::join_paths(
        std::iter::once(bin).chain(env::split_paths(&env::var_os("PATH").unwrap_or_default())),
    )?;
    let phase = dir.join("restart.phase");
    fs::write(&phase, "restart")?;
    for (command, expected) in [("reload", "restart"), ("eq-on", "restored")] {
        let out = rig
            .cmd(rig.bin.with_file_name("hifi-control"))
            .arg(command)
            .env("PATH", &path)
            .env(RESTART, "1")
            .output()?;
        ensure(
            !out.status.success() && fs::read_to_string(&phase)? == expected,
            "restarting service was not preserved across a failed preview",
        )?;
    }
    let flat = "0,0,0,0,0";
    let mut host = rig.run_with_eq(profile.name(), high, Some(flat))?;
    let pid = host.0.id().to_string();
    let action = |cmd: &str| -> Result<Value> {
        let out = rig
            .cmd(rig.bin.with_file_name("hifi-control"))
            .arg(cmd)
            .env("PATH", &path)
            .env(PID, &pid)
            .output()?;
        ensure(
            out.status.success(),
            &format!("control {cmd}: {}", String::from_utf8_lossy(&out.stderr)),
        )?;
        Ok(serde_json::from_slice(&out.stdout)?)
    };
    let check = |cmd: &str, expected: &str| -> Result<Value> {
        let view = action(cmd)?;
        let bar = action("bar")?;
        ensure(
            view["preset"] == expected
                && view["foreground"] == false
                && view["eq_readable"] == true
                && bar["tooltip"]
                    .as_str()
                    .is_some_and(|s| s.contains(expected)),
            &format!("unexpected selection for {cmd}: {view} {bar}"),
        )?;
        Ok(view)
    };
    check("status", "Flat")?;
    let mut x = vec![[0., 0.]; rate as usize * 4];
    // Quadrature at the center of the only moving band. Its response has
    // zero phase. A missing, repeated or shifted sample breaks this check.
    for (i, sample) in x
        .iter_mut()
        .skip(rate as usize / 2)
        .take(rate as usize * 3)
        .enumerate()
    {
        let (l, r) = (std::f64::consts::TAU * 2300. * i as f64 / f64::from(rate)).sin_cos();
        *sample = [0.125 * l as f32, 0.125 * r as f32];
    }
    let mut changes = Vec::new();
    let data = transfer::capture(
        rig,
        profile,
        rate,
        quantum,
        !eq_only && (high || rig.adaptive),
        &x,
        || {
            sleep(Duration::from_millis(750));
            for db in [4, -4, 0, -4, 4, 0] {
                let t = Instant::now();
                let curve = format!("0,0,{db},0,0");
                let view = check(
                    &format!("eq-on/{curve}"),
                    if db == 0 { "Flat" } else { "Custom" },
                )?;
                ensure(
                    view["eq"] == curve
                        && view["sink"]["manual_eq"] == curve
                        && view["playback"]["linked"] == true
                        && view["playback"]["direct_streams"] == 0
                        && view["playback"]["delay_confirmed"] == true,
                    "lost or stale tuning",
                )?;
                changes.push(t.elapsed().as_millis());
                sleep(Duration::from_millis(145));
            }
            Ok(())
        },
    )?;
    let start = |k: usize| {
        data.iter()
            .position(|s| s[k].abs() > 0.05)
            .ok_or("missing stereo tone")
    };
    let (a, b) = (start(3)?, start(1)?);
    let steps = verify(&data, a, b, rate)?;
    ensure(host.0.try_wait()?.is_none(), "host exited")?;
    check("eq-on/default", "Default")?;
    check("preset-next", "Flat")?;
    check("preset-next", "Warm")?;
    check("preset-prev", "Flat")?;
    // A newly attached output must see the current manual setting. An
    // automatic selection then restores each output's own coefficients.
    rig.add_sink("WH-1000XM4", 900, "FL FR")?;
    let manual = || -> Result<bool> {
        let outputs = rig.status()?;
        Ok(outputs.len() == 2
            && outputs
                .iter()
                .all(|s| s["manual_eq"] == flat && s["autoeq"].is_null() && s["live_eq"] == true))
    };
    super::wait_for("hotplug while manual EQ is active", manual)?;
    check("eq-on/default", "Default")?;
    let outputs = rig.status()?;
    ensure(
        outputs.len() == 2
            && outputs.iter().all(|s| s["manual_eq"].is_null())
            && outputs
                .iter()
                .filter(|s| s["autoeq"] == "Sony WH-1000XM4" && s["autoeq_weights"].is_string())
                .count()
                == 1,
        "auto did not restore independent device curves",
    )?;
    check("preset-next", "Flat")?;
    ensure(manual()?, "second output did not follow the new curve")?;
    let live = fs::read_dir(dir.join("hifi-curve"))?
        .filter_map(|e| e.ok())
        .find(|e| e.file_name().to_string_lossy().starts_with("curve-"))
        .ok_or("no EQ file")?
        .path();
    let moved = dir.join("held-curve");
    fs::rename(&live, &moved)?;
    let degraded = action("status")?;
    ensure(
        degraded["can_retry"] == true
            && degraded["eq_readable"] == false
            && degraded["preset"] == "Unknown"
            && action("bar")?["tooltip"]
                .as_str()
                .is_some_and(|tip| tip.contains("EQ reading unavailable")),
        "missing EQ control was reported as Default",
    )?;
    fs::rename(moved, live)?;
    check("status", "Flat")?;
    host.stop()?;
    for entry in fs::read_dir(dir.join("hifi-curve"))? {
        ensure(
            !entry?.file_name().to_string_lossy().starts_with("curve-"),
            "live EQ file survived teardown",
        )?;
    }
    println!(
        "PASS  {} {rate} Hz six changes, {steps} moving samples, lag {} frames, command plus bar ms {changes:?}",
        profile.name(),
        b - a
    );
    Ok(())
}

fn verify(data: &[[f32; 4]], a: usize, b: usize, rate: u32) -> Result<usize> {
    let n = rate as usize * 3;
    ensure(
        data.len() >= a.max(b) + n && b >= a,
        "truncated or negative-lag recording",
    )?;
    let (low, high) = (10f32.powf(-4. / 20.), 10f32.powf(4. / 20.));
    let slope = (high - low) / (0.020 * rate as f32);
    let mut previous = 1.;
    let mut steps = 0usize;
    let mut targets = vec![0];
    for i in 0..n {
        let [_, _, l, r] = data[a + i];
        let [x, y, _, _] = data[b + i];
        let gain = (x * l + y * r) * 64.;
        let phase = (x * r - y * l) * 64.;
        let delta = (gain - previous).abs();
        if !(phase.abs() < 1e-5
            && gain >= low - 1e-5
            && gain <= high + 1e-5
            && delta < slope + 1e-5)
        {
            return Err(format!(
                "stereo discontinuity at {i}: gain {gain}, phase {phase}, step {delta}"
            )
            .into());
        }
        if delta > 1e-5 {
            steps += 1;
        }
        previous = gain;
        for (target, level) in [(4, high), (-4, low), (0, 1.)] {
            if (gain - level).abs() < 1e-5 && targets.last() != Some(&target) {
                targets.push(target);
            }
        }
    }
    ensure(
        targets == [0, 4, -4, 0, -4, 4, 0],
        &format!("missed a goal: {targets:?}"),
    )?;
    ensure(
        steps == 6 * (rate as usize / 50),
        &format!("unexpected ramp length {steps}"),
    )?;
    Ok(steps)
}
