//! Session controls for the installed Hi-Fi Curve. Never change login policy.
mod demo;
#[path = "../../src/eq.rs"]
mod eq;
mod presets;
mod web;
use serde_json::{Value, json};
use std::{env, fs::File, path::PathBuf, process::Command, thread::sleep, time::Duration};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error + Send + Sync>>;
const PREVIEW: &str = "hifi-curve-preview.service";
const SERVICE: &str = "hifi-curve.service";
const SINK: &str = "@DEFAULT_AUDIO_SINK@";

fn run(program: &str, args: &[&str]) -> Result<String> {
    let output = Command::new(program).args(args).output()?;
    if !output.status.success() {
        return Err(format!(
            "{program}: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        )
        .into());
    }
    Ok(String::from_utf8(output.stdout)?.trim().to_owned())
}

fn binary() -> Result<PathBuf> {
    let file = PathBuf::from(env::var_os("HOME").ok_or("Missing home directory")?)
        .join(".local/bin/hifi-curve");
    if !file.is_file() {
        return Err("Install Hi-Fi Curve with ./install.sh first.".into());
    }
    Ok(file)
}

fn active(unit: &str) -> bool {
    run("systemctl", &["--user", "is-active", unit]).is_ok()
}

fn session_args() -> (Option<String>, bool, Option<String>) {
    // The transient unit carries the actual arguments. The installed unit
    // expands its options from an environment file, so read only its argv.
    for unit in [PREVIEW, SERVICE] {
        if let Ok(pid) = run(
            "systemctl",
            &["--user", "show", "-p", "MainPID", "--value", unit],
        ) && let Ok(pid) = pid.parse::<u32>()
            && pid != 0
            && let Ok(args) = std::fs::read(format!("/proc/{pid}/cmdline"))
        {
            let mut args = args
                .split(|b| *b == 0)
                .filter_map(|s| std::str::from_utf8(s).ok());
            let profile = args.clone().find(|s| {
                matches!(
                    *s,
                    "air" | "eq" | "eq-air" | "air-only" | "game" | "reference" | "balanced"
                )
            });
            let curve = args
                .clone()
                .find_map(|arg| arg.strip_prefix(eq::ARG))
                .map(str::to_owned);
            return (
                profile.map(str::to_owned),
                args.any(|a| a == "--high-rate"),
                curve,
            );
        }
    }
    (None, false, None)
}

fn route() -> Result<Value> {
    Ok(serde_json::from_str(&run(
        binary()?.to_str().ok_or("Invalid path")?,
        &["status", "--json"],
    )?)?)
}

fn status() -> Result<Value> {
    let graph = route()?;
    let outputs = graph["outputs"].as_array().ok_or("Missing outputs")?;
    let inspect = run("wpctl", &["inspect", SINK]).unwrap_or_default();
    let id = inspect
        .strip_prefix("id ")
        .and_then(|s| s.split(',').next()?.parse::<u64>().ok());
    let name = inspect
        .lines()
        .find_map(|s| s.split_once("node.description = "))
        .map(|(_, s)| s.trim_matches('"'))
        .unwrap_or("Default output");
    let codec = inspect
        .lines()
        .find_map(|s| s.split_once("api.bluez5.codec = "))
        .map(|(_, s)| s.trim_matches('"').to_ascii_uppercase());
    let volume = run("wpctl", &["get-volume", SINK]).unwrap_or_default();
    let level = volume
        .split_whitespace()
        .nth(1)
        .and_then(|v| v.parse::<f64>().ok())
        .map(|v| (100. * v).round() as u32);
    let sink = outputs
        .iter()
        .find(|o| id.is_some() && o["id"].as_u64() == id);
    let (configured, high, curve) = session_args();
    let profile = outputs
        .iter()
        .find_map(|o| o["profile"].as_str())
        .or(configured.as_deref())
        .unwrap_or("off");
    let legacy = matches!(profile, "reference" | "game" | "balanced" | "air");
    let (eq_on, air_on) = effects(profile);
    let saved = if eq_on { curve.clone() } else { saved_curve() };
    let preset = if sink.is_some_and(|o| o["autoeq"].is_string()) {
        "AutoEQ"
    } else {
        presets::index(saved.as_deref()).map_or("Custom", |i| presets::PRESETS[i].0)
    };
    Ok(
        json!({"codec":codec,"demo":demo::playing(),"preset":preset,"presets":&presets::PRESETS[1..],"legacy":legacy,"eq_on":eq_on,"air_on":air_on,"saved_eq":saved,"name":name,"volume":level,"muted":volume.contains("MUTED"),
        "sink":sink,"profile":profile,"high":high,"eq":curve}),
    )
}

fn effects(mode: &str) -> (bool, bool) {
    (
        matches!(mode, "eq" | "eq-air" | "balanced" | "game" | "air"),
        matches!(mode, "air-only" | "eq-air" | "air"),
    )
}

fn toggle(prior: &str, command: &str) -> Option<&'static str> {
    let (mut eq, mut air) = effects(prior);
    match command {
        "eq-on" => eq = true,
        "eq-off" => eq = false,
        "air-on" => air = true,
        "air-off" => air = false,
        _ => return None,
    }
    Some(match (eq, air) {
        (true, true) => "eq-air",
        (true, false) => "eq",
        (false, true) => "air-only",
        (false, false) => "off",
    })
}

fn curve_path() -> Option<PathBuf> {
    Some(PathBuf::from(env::var_os("XDG_RUNTIME_DIR")?).join("hifi-control.eq"))
}

fn saved_curve() -> Option<String> {
    let value = std::fs::read_to_string(curve_path()?).ok()?;
    eq::parse(&value).ok()?;
    Some(value)
}

fn parse_mode(mode: &str) -> Result<(&str, bool)> {
    match mode {
        "eq" | "eq-air" | "air-only" | "balanced" | "reference" | "game" | "air" | "off" => {
            Ok((mode, false))
        }
        "eq-high" => Ok(("eq", true)),
        "balanced-high" => Ok(("balanced", true)),
        "reference-high" => Ok(("reference", true)),
        _ => Err("Unknown profile or incompatible rate request".into()),
    }
}

fn preview(profile: &str, high: bool, curve: Option<&str>) -> Result<()> {
    let file = binary()?;
    let unit = format!("--unit={PREVIEW}");
    let mut args = vec![
        "--user",
        "--quiet",
        "--collect",
        "--service-type=exec",
        &unit,
        file.to_str().ok_or("Invalid installation path")?,
        "run",
        profile,
    ];
    if high {
        args.push("--high-rate");
    }
    let arg = curve.map(|v| format!("{}{v}", eq::ARG));
    if let Some(s) = &arg {
        args.push(s);
    }
    run("systemd-run", &args)?;
    for _ in 0..12 {
        sleep(Duration::from_millis(120));
        if !active(PREVIEW) {
            break;
        }
        let state = route()?;
        if state["outputs"].as_array().is_some_and(|a| {
            a.iter()
                .filter(|o| o["eligible"] == true)
                .all(|o| o["profile"] == profile)
        }) {
            return Ok(());
        }
    }
    Err("Filter did not attach. Check hifi-curve status.".into())
}

fn switch(command: &str) -> Result<()> {
    let (mode, requested) = command
        .split_once('/')
        .map_or((command, None), |(m, v)| (m, Some(v)));
    let lock = File::create(
        PathBuf::from(env::var_os("XDG_RUNTIME_DIR").ok_or("No session")?)
            .join("hifi-control.lock"),
    )?;
    lock.try_lock()
        .map_err(|_| "Another change is in progress")?;
    let before = status()?;
    let prior = before["profile"].as_str().unwrap_or("off");
    let old_high = before["high"] == true;
    let previous_eq = before["eq"].as_str();
    let (mode, requested) = match mode {
        "preset-next" | "preset-prev" if requested.is_none() => {
            let current = presets::index(before["saved_eq"].as_str());
            ("eq-on", Some(presets::step(current, mode == "preset-next")))
        }
        _ => (mode, requested),
    };
    let (profile, high) = parse_mode(toggle(prior, mode).unwrap_or(mode))?;
    if let Some(values) = requested {
        if matches!(profile, "air-only" | "reference" | "off") {
            return Err("This profile has no EQ".into());
        }
        if values != "default" {
            eq::parse(values)?;
        }
    }
    if effects(profile).1
        && !run(binary()?.to_str().ok_or("Invalid path")?, &["--version"])?.contains("neural: true")
    {
        return Err("Air requires the neural build.".into());
    }
    let curve = match requested {
        Some("default") => None,
        None if profile == prior => previous_eq,
        None if matches!(profile, "eq" | "eq-air") => before["saved_eq"].as_str(),
        values => values,
    };
    let old = [PREVIEW, SERVICE].into_iter().find(|u| active(u));
    if old.is_none() && prior != "off" {
        return Err("Stop the foreground hifi-curve process first.".into());
    }
    if curve == previous_eq
        && profile == prior
        && high == old_high
        && (profile != "off" || old.is_none())
    {
        return Ok(());
    }
    if let Some(unit) = old {
        run("systemctl", &["--user", "stop", unit])?;
    }
    if profile != "off"
        && let Err(error) = preview(profile, high, curve)
    {
        if active(PREVIEW) {
            run("systemctl", &["--user", "stop", PREVIEW])?;
        }
        match old {
            Some(SERVICE) => {
                run("systemctl", &["--user", "start", SERVICE])?;
            }
            Some(PREVIEW) if prior != "off" => preview(prior, old_high, previous_eq)?,
            _ => (),
        }
        return Err(error);
    }
    // Keep the last applied curve across bypass and Air-only in this login.
    if let Some(path) = curve_path() {
        if effects(profile).0 {
            let _ = std::fs::write(path, curve.unwrap_or_default());
        } else if effects(prior).0 {
            let _ = std::fs::write(path, previous_eq.unwrap_or_default());
        }
    }
    Ok(())
}

fn level(value: &str) -> Result<u8> {
    Ok(value
        .parse::<u8>()
        .ok()
        .filter(|n| *n <= 100)
        .ok_or("Expected 0–100%")?)
}
fn action(cmd: &str) -> Result<Value> {
    match cmd {
        "status" => (),
        "demo-play" => demo::set(true)?,
        "demo-stop" => demo::set(false)?,
        "mute" => {
            run("wpctl", &["set-mute", SINK, "toggle"])?;
        }
        s if s.starts_with("volume/") => {
            let percent = level(&s[7..])?;
            run("wpctl", &["set-volume", SINK, &format!("{percent}%")])?;
        }
        mode => switch(mode)?,
    }
    status()
}

fn main() -> Result<()> {
    let mut args = env::args().skip(1);
    let cmd = args.next();
    if args.next().is_some() {
        return Err("Unexpected argument. See hifi-control --help.".into());
    }
    match cmd.as_deref().unwrap_or("status") {
        "--version" => println!("hifi-control {}", env!("CARGO_PKG_VERSION")),
        "web" => {
            run(
                "systemd-run",
                &[
                    "--user",
                    "--quiet",
                    "--collect",
                    env::current_exe()?.to_str().ok_or("Invalid path")?,
                    "serve",
                ],
            )?;
        }
        "serve" => web::serve()?,
        "demo-worker" => demo::worker()?,
        "help" | "--help" | "-h" => println!(
            "hifi-control web | status | demo-play | demo-stop | preset-prev | preset-next | eq-on | eq-off | air-on | air-off | off | mute | volume/0..100\nSelect eq, air-only or eq-air directly. Append /dB,dB,dB,dB,dB or /default to eq or eq-air."
        ),
        cmd => println!("{}", action(cmd)?),
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn toggles_keep_the_other_effect() {
        for p in ["off", "eq", "air-only", "eq-air"] {
            let (eq, air) = effects(p);
            for (cmd, expected) in [
                ("eq-on", (true, air)),
                ("eq-off", (false, air)),
                ("air-on", (eq, true)),
                ("air-off", (eq, false)),
            ] {
                assert_eq!(effects(toggle(p, cmd).unwrap()), expected);
            }
        }
    }

    #[test]
    fn validate_before_touching_playback() {
        for invalid in ["air-high", "game-high", "off-high", "unknown", "air; off"] {
            assert!(parse_mode(invalid).is_err());
        }
        assert_eq!(parse_mode("reference-high").unwrap(), ("reference", true));
        for invalid in ["101", "-1", "20%", "999", ""] {
            assert!(level(invalid).is_err());
        }
        assert_eq!(level("0").unwrap(), 0);
        assert_eq!(level("100").unwrap(), 100);
    }
}
