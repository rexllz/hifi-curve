//! Session controls for the installed Otofex. Never change login policy.
#[path = "../../src/bluetooth.rs"]
mod bluetooth;
mod demo;
#[path = "../../src/eq.rs"]
mod eq;
#[path = "../../src/live_eq.rs"]
pub mod live_eq;
mod playback;
mod presets;
#[path = "../../src/runtime.rs"]
mod runtime;
mod web;
use playback::{Renderer, effects};
use serde_json::{Value, json};
use std::{env, fs::File, path::PathBuf, process::Command, thread::sleep, time::Duration};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error + Send + Sync>>;
const PREVIEW: &str = "hifi-curve-preview.service";
const SERVICE: &str = "hifi-curve.service";
const SINK: &str = "@DEFAULT_AUDIO_SINK@";

fn run(program: &str, args: &[&str]) -> Result<String> {
    let output = Command::new(program)
        .args(args)
        .env("LC_ALL", "C")
        .output()?;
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
    // Run the controller and engine from the same build when available.
    let sibling = env::current_exe()?.with_file_name("hifi-curve");
    if sibling.is_file() {
        return Ok(sibling);
    }
    let file = PathBuf::from(env::var_os("HOME").ok_or("Missing home directory")?)
        .join(".local/bin/hifi-curve");
    if !file.is_file() {
        return Err("Install Otofex with ./install.sh first.".into());
    }
    Ok(file)
}

fn active(unit: &str) -> bool {
    run("systemctl", &["--user", "is-active", unit]).is_ok()
}

// During RestartSec an installed service may have no MainPID. Cancel pending
// starts before replacing a session, including while rolling back a preview.
fn stopping_target(unit: &str) -> bool {
    active(unit)
        || run(
            "systemctl",
            &["--user", "show", "-p", "ActiveState", "--value", unit],
        )
        .is_ok_and(|s| {
            matches!(
                s.as_str(),
                "active" | "activating" | "reloading" | "refreshing" | "deactivating"
            )
        })
}

fn managed_units() -> Vec<&'static str> {
    [PREVIEW, SERVICE]
        .into_iter()
        .filter(|u| stopping_target(u))
        .collect()
}

impl Renderer {
    // Both interfaces send one explicit command per click. A refresh or
    // a repeated request for the same renderer cannot toggle it back off.
    const OPTIONS: [(&'static str, &'static str, Self); 3] = [
        ("classic", "air-classic", Self::Classic),
        ("adaptive", "air-plus", Self::Adaptive),
        ("film", "air-film", Self::Film),
    ];

    fn choices(self, enabled: bool) -> [Value; 3] {
        Self::OPTIONS.map(|(id, command, renderer)| {
            let selected = enabled && renderer == self;
            json!({"id":id, "label":renderer.label(false), "selected":selected,
                "command":if selected { "air-off" } else { command }})
        })
    }

    fn from_flags<'a>(args: impl Iterator<Item = &'a str>) -> Self {
        let mut result = Self::Classic;
        for arg in args {
            match arg {
                "--film" => return Self::Film,
                "auto" | "--adaptive" => result = Self::Adaptive,
                _ => (),
            }
        }
        result
    }
}

#[derive(Default)]
struct SessionArgs {
    profile: Option<String>,
    high: bool,
    curve: Option<String>,
    renderer: Renderer,
    live: Option<live_eq::Session>,
    unreadable: bool,
}
fn session_args() -> SessionArgs {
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
            let args = args
                .split(|b| *b == 0)
                .filter_map(|s| std::str::from_utf8(s).ok());
            let profile = args.clone().find(|s| {
                matches!(
                    *s,
                    "air"
                        | "eq"
                        | "eq-air"
                        | "air-only"
                        | "game"
                        | "reference"
                        | "balanced"
                        | "auto"
                )
            });
            let mut curve = args
                .clone()
                .find_map(|arg| arg.strip_prefix(eq::ARG))
                .map(str::to_owned);
            let auto = profile == Some("auto");
            let live = (unit == PREVIEW
                && args.clone().nth(1) == Some("run")
                && matches!(profile, Some("eq" | "eq-air"))
                && binary().is_ok_and(|p| p.to_str() == args.clone().next()))
            .then(|| {
                args.clone().find_map(|s| {
                    s.strip_prefix(live_eq::ARG)
                        .and_then(live_eq::Session::parse)
                })
            })
            .flatten();
            let mut unreadable = false;
            if let Some(id) = live {
                match runtime::runtime().and_then(|dir| id.read(&dir)) {
                    Ok(selection) => curve = selection.text(),
                    Err(_) => {
                        unreadable = true;
                        curve = saved_curve();
                    }
                }
            }
            return SessionArgs {
                profile: if auto {
                    Some("eq-air".to_owned())
                } else {
                    profile.map(str::to_owned)
                },
                high: auto || args.clone().any(|a| a == "--high-rate"),
                curve,
                renderer: Renderer::from_flags(args),
                live,
                unreadable,
            };
        }
    }
    SessionArgs::default()
}

fn route() -> Result<Value> {
    Ok(serde_json::from_str(&run(
        binary()?.to_str().ok_or("Invalid path")?,
        &["status", "--json"],
    )?)?)
}

// PipeWire reuses small node IDs. Pair the ID with the per-session
// object.serial so a stale slider cannot follow a changed default device.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Output {
    id: u32,
    serial: u64,
}
fn property<'a>(text: &'a str, field: &str) -> Option<&'a str> {
    text.lines().find_map(|line| {
        let (key, value) = line.split_once(" = ")?;
        (key.trim().trim_start_matches('*').trim() == field).then(|| value.trim().trim_matches('"'))
    })
}
impl Output {
    fn parse(text: &str) -> Option<Self> {
        let id = text.strip_prefix("id ")?.split(',').next()?.parse().ok()?;
        let serial = property(text, "object.serial")?.parse().ok()?;
        Some(Self { id, serial })
    }
    fn reference(&self) -> String {
        format!("{}.{}", self.id, self.serial)
    }
    fn matches(self, node: &Value) -> bool {
        node["id"] == self.id && node["object_serial"] == self.serial
    }
}
fn volume_target(seen: Option<&str>) -> Result<String> {
    let Some(seen) = seen else {
        return Ok(SINK.to_owned());
    };
    let now = run("wpctl", &["inspect", SINK])?;
    let output = Output::parse(&now)
        .filter(|current| current.reference() == seen)
        .ok_or("Output changed. Check the device before adjusting volume.")?;
    Ok(output.id.to_string())
}

fn status() -> Result<Value> {
    snapshot(false)
}

fn snapshot(bar: bool) -> Result<Value> {
    let graph = route()?;
    let inspect = run("wpctl", &["inspect", SINK]).unwrap_or_default();
    snapshot_from(&graph, &inspect, bar)
}

// Show each secondary device separately, even when the default is idle.
fn other_output(o: &Value) -> Option<Value> {
    let view = playback::describe(o);
    if view["live"] != true {
        return None;
    }
    let title = format!("Output {}", o["id"]);
    let detail = view["detail"].as_str().unwrap_or("Checking");
    let mut summary = match playback::pcm_line(o, true) {
        Some(info) => format!("{detail} · {info}"),
        None => detail.to_owned(),
    };
    if let Some(transport) = view["transport"].as_str() {
        summary.push_str(" · ");
        summary.push_str(transport);
    }
    if let Some(level) = view["addition"].as_str() {
        summary.push_str(" · ");
        summary.push_str(level);
    }
    if let Some(note) = view["latency_note"].as_str() {
        summary.push_str(" · ");
        summary.push_str(note);
    }
    if view["peak_warning"].is_string() {
        summary.insert_str(0, "Peak guard · ");
    }
    let line = format!("{title} · {summary}");
    Some(json!({"id":o["id"],"title":title,"line":line,"summary":summary,"playback":view}))
}

fn rate_note(sink: &Value, available: bool) -> String {
    if !available {
        "Enable EQ or Air first".into()
    } else if sink["wireless"] == true {
        "Wired devices only".into()
    } else if let Some(hz) = sink["best_high_rate_hz"].as_u64().filter(|&hz| hz > 0) {
        format!("Wired · up to {} kHz", hz as f64 / 1000.)
    } else if sink.is_null() {
        "No matching output".into()
    } else {
        "No higher rate advertised".into()
    }
}

fn snapshot_from(graph: &Value, inspect: &str, bar: bool) -> Result<Value> {
    let outputs = graph["outputs"].as_array().ok_or("Missing outputs")?;
    let output = Output::parse(inspect);
    let id = output
        .filter(|current| outputs.iter().any(|o| current.matches(o)))
        .map(|current| u64::from(current.id));
    let name = property(inspect, "node.description").unwrap_or("Default output");
    let SessionArgs {
        profile: configured,
        mut high,
        mut curve,
        renderer: mut configured_renderer,
        unreadable,
        ..
    } = if bar {
        SessionArgs::default()
    } else {
        session_args()
    };
    let attached = outputs.iter().find(|o| o["profile"].is_string());
    let foreground = configured.is_none() && attached.is_some();
    let mut selected = configured.as_deref();
    if foreground
        && let Some(source) = outputs
            .iter()
            .find(|o| o["id"].as_u64() == id && o["profile"].is_string())
            .or(attached)
    {
        selected = source["profile"].as_str();
        high = source["high_preference"] == true;
        curve = source["manual_eq"].as_str().map(str::to_owned);
        configured_renderer = Renderer::from_status(source);
    }
    let (sink, profile, renderer) = playback::selected(outputs, id, selected, configured_renderer);
    let adaptive = renderer.adaptive();
    // Older engines only exposed this field through wpctl. Keep those
    // working, and never mix properties from two serials after a replug.
    let codec = match sink.get("bluetooth_codec") {
        Some(value) => value.as_str().and_then(bluetooth::codec),
        None if id.is_some() => property(inspect, "api.bluez5.codec").and_then(bluetooth::codec),
        _ => None,
    };
    let mut current = playback::describe(sink);
    if sink.get("bluetooth_codec").is_none()
        && let Some(c) = &codec
    {
        current["transport"] = json!(format!("Bluetooth · {c}"));
    }
    let others: Vec<_> = outputs
        .iter()
        .filter(|o| o["id"].as_u64() != id && o["running"] == true)
        .filter_map(other_output)
        .collect();
    if bar {
        return Ok(playback::bar(&current, &others));
    }
    let volume = output
        .and_then(|n| run("wpctl", &["get-volume", &n.id.to_string()]).ok())
        .unwrap_or_default();
    let level = volume
        .split_whitespace()
        .nth(1)
        .and_then(|v| v.parse::<f64>().ok())
        .map(|v| (100. * v).round() as u32);
    let legacy = matches!(profile, "reference" | "game" | "balanced" | "air");
    let (eq_on, air_on) = effects(profile);
    let saved = if eq_on { curve.clone() } else { saved_curve() };
    let unreadable = unreadable || sink["eq_readable"] == false;
    let (preset, eq_detail) = if unreadable {
        ("Unknown", playback::EQ_UNAVAILABLE.to_owned())
    } else {
        presets::describe(sink["autoeq"].as_str(), saved.as_deref())
    };
    Ok(json!({"control_version":env!("CARGO_PKG_VERSION"),
        "codec":codec,"output_ref":output.map(|n|n.reference()),
        "eq_model":{"centers_hz":eq::CENTERS,"q":eq::Q,"default_db":eq::BASE_DB},
        "eq_detail":eq_detail,"foreground":foreground,
        "air_choices":renderer.choices(air_on && !legacy),
        "rate_note":rate_note(sink, profile != "off" && !legacy),
        "can_retry":configured.is_some() && (unreadable || (sink["eligible"]==true && sink["profile"].is_null())),
        "eq_readable":!unreadable,
        "demo":demo::playing(),"preset":preset,"presets":&presets::PRESETS[1..],"legacy":legacy,"eq_on":eq_on,"air_on":air_on,"saved_eq":saved,"name":name,"volume":level,"muted":volume.contains("MUTED"),
        "sink":sink,"profile":profile,"high":high,"adaptive":adaptive,"film":renderer==Renderer::Film,"eq":curve,
        "preferred_adaptive": if air_on {adaptive} else {prefer_adaptive()},
        "playback":current,"other_outputs":others,"attached":attached.is_some()}))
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

fn session_path(name: &str) -> Option<PathBuf> {
    let dir = PathBuf::from(env::var_os("XDG_RUNTIME_DIR")?);
    dir.is_absolute().then(|| dir.join(name))
}

const CURVE: &str = "hifi-control.eq";
const RENDERER: &str = "hifi-control.air";

fn save(name: &str, text: &str) -> Result<()> {
    use std::io::Write;
    let path = session_path(name).ok_or("Missing session directory")?;
    let mut file = tempfile::NamedTempFile::new_in(path.parent().ok_or("Invalid directory")?)?;
    file.write_all(text.as_bytes())?;
    file.persist(path)?;
    Ok(())
}

// Default to the route-aware renderer on the first Air switch. The
// explicitly named Classic profiles stay available for comparisons.
fn prefer_adaptive() -> bool {
    session_path(RENDERER)
        .and_then(|path| std::fs::read_to_string(path).ok())
        .as_deref()
        != Some("classic")
}

fn saved_curve() -> Option<String> {
    let value = std::fs::read_to_string(session_path(CURVE)?).ok()?;
    eq::parse(&value).ok()?;
    Some(value)
}

fn parse_mode(mode: &str) -> Result<(&str, bool)> {
    match mode {
        "eq" | "eq-air" | "air-only" | "balanced" | "reference" | "game" | "air" | "off" => {
            Ok((mode, false))
        }
        "eq-high" => Ok(("eq", true)),
        "air-only-high" => Ok(("air-only", true)),
        "eq-air-high" => Ok(("eq-air", true)),
        "balanced-high" => Ok(("balanced", true)),
        "reference-high" => Ok(("reference", true)),
        _ => Err("Unknown profile or incompatible rate request".into()),
    }
}

// Toggle one control at a time. Preset changes and custom curves should not
// discard the negotiated-rate preference. An explicit mode still replaces it.
fn selection<'a>(
    prior: &'a str,
    old_high: bool,
    mode: &'a str,
    curve: bool,
) -> Result<(&'a str, bool)> {
    if matches!(mode, "high-on" | "high-off") {
        if curve || !matches!(prior, "eq" | "eq-air" | "air-only") {
            return Err("Enable EQ or Air before changing the rate preference.".into());
        }
        return Ok((prior, mode == "high-on"));
    }
    if let Some(next) = toggle(prior, mode) {
        return Ok((next, old_high && next != "off"));
    }
    let (profile, high) = parse_mode(mode)?;
    Ok((
        profile,
        high || (old_high && curve && matches!(profile, "eq" | "eq-air")),
    ))
}

// Changing the curve or rate preference keeps the chosen Air renderer.
fn effects_selection<'a>(
    prior: &'a str,
    high: bool,
    renderer: Renderer,
    mode: &'a str,
    curve: bool,
) -> Result<(&'a str, bool, Renderer)> {
    if let Some((_, _, next)) = Renderer::OPTIONS
        .into_iter()
        .find(|(_, cmd, _)| mode == *cmd)
    {
        if curve || !matches!(prior, "off" | "eq" | "air-only" | "eq-air") {
            return Err("Choose a renderer separately from legacy modes and EQ presets.".into());
        }
        let (profile, high) = selection(prior, high, "air-on", false)?;
        return Ok((profile, high, next));
    }
    match mode {
        "auto" => Ok(("eq-air", true, Renderer::Adaptive)),
        "adaptive-on" | "adaptive-off" | "film-on" | "film-off" => {
            if curve || !matches!(prior, "air-only" | "eq-air") {
                return Err("Enable Air before choosing a renderer.".into());
            }
            let next = match mode {
                "film-on" => Renderer::Film,
                "film-off" if renderer != Renderer::Film => renderer,
                "adaptive-off" => Renderer::Classic,
                _ => Renderer::Adaptive,
            };
            Ok((prior, high, next))
        }
        _ => {
            let (profile, high) = selection(prior, high, mode, curve)?;
            let keep =
                curve || toggle(prior, mode).is_some() || matches!(mode, "high-on" | "high-off");
            Ok((
                profile,
                high,
                if keep && matches!(profile, "eq-air" | "air-only") {
                    renderer
                } else {
                    Renderer::Classic
                },
            ))
        }
    }
}

// The engine attaches one worker per eligible device. A fast second device
// cannot acknowledge a start or retry while the default is still missing.
// A call, virtual default or unplugged device can leave only secondary paths.
fn preview_ready(
    outputs: &[Value],
    default: Option<Output>,
    profile: &str,
    renderer: Renderer,
    live: Option<(live_eq::Curve, bool)>,
) -> bool {
    let matches = |o: &Value| {
        o["eligible"] == true
            && o["profile"] == profile
            && Renderer::from_status(o) == renderer
            && live.is_none_or(|(curve, high)| {
                o["live_eq"] == true
                    && o["eq_readable"] == true
                    && o["high_preference"] == high
                    && live_eq::Curve::parse(o["manual_eq"].as_str()) == Some(curve)
            })
    };
    if let Some(device) = default
        && let Some(current) = outputs.iter().find(|o| o["id"] == device.id)
    {
        if !device.matches(current) {
            return false;
        }
        if current["eligible"] == true {
            return matches(current);
        }
    }
    !outputs.iter().any(|o| o["eligible"] == true) || outputs.iter().any(matches)
}

fn preview(profile: &str, high: bool, curve: Option<&str>, renderer: Renderer) -> Result<()> {
    let file = binary()?;
    let unit = format!("--unit={PREVIEW}");
    let mut args = vec![
        "--user",
        "--quiet",
        "--collect",
        "--service-type=exec",
        "--property=KillMode=mixed",
        &unit,
        file.to_str().ok_or("Invalid installation path")?,
        "run",
        profile,
    ];
    if high {
        args.push("--high-rate");
    }
    match renderer {
        Renderer::Film => args.push("--film"),
        Renderer::Adaptive => args.push("--adaptive"),
        Renderer::Classic => (),
    }
    let arg = curve.map(|v| format!("{}{v}", eq::ARG));
    if let Some(s) = &arg {
        args.push(s);
    }
    // Older engines and unusually fine manual gains retain the original
    // startup path. The ID is private to this transient service launch.
    let proposed = live_eq::Curve::parse(curve);
    let live_arg = if matches!(profile, "eq" | "eq-air")
        && proposed.is_some()
        && run(file.to_str().ok_or("Invalid path")?, &["--version"])?.contains(live_eq::CAPABILITY)
    {
        Some(format!(
            "{}{}",
            live_eq::ARG,
            live_eq::Session::fresh().name()
        ))
    } else {
        None
    };
    if let Some(arg) = &live_arg {
        args.push(arg);
    }
    let expected = live_arg.as_ref().and(proposed).map(|c| (c, high));
    run("systemd-run", &args)?;
    for _ in 0..12 {
        sleep(Duration::from_millis(120));
        if !active(PREVIEW) {
            break;
        }
        let state = route()?;
        let default = run("wpctl", &["inspect", SINK])
            .ok()
            .and_then(|s| Output::parse(&s));
        if state["outputs"]
            .as_array()
            .is_some_and(|a| preview_ready(a, default, profile, renderer, expected))
        {
            return Ok(());
        }
    }
    Err("Filter did not attach. Check hifi-curve status.".into())
}

// Use only a launch ID from our active transient unit. A name in a
// PipeWire node or a web request can never select a file for writing.
fn retune(
    profile: &str,
    high: bool,
    renderer: Renderer,
    old: Option<&str>,
    next: Option<&str>,
) -> Result<bool> {
    let Some(next) = live_eq::Curve::parse(next) else {
        return Ok(false);
    };
    let current = session_args();
    let Some(id) = current.live else {
        return Ok(false);
    };
    if current.unreadable
        || current.profile.as_deref() != Some(profile)
        || current.high != high
        || current.renderer != renderer
        || current.curve.as_deref() != old
    {
        return Err("Playback changed. Check the current session.".into());
    }
    let before = live_eq::Curve::parse(old).ok_or("Invalid previous EQ")?;
    let control = id.connect(&runtime::runtime()?)?;
    control.update(before, next)?;
    if let Err(error) = save(CURVE, next.text().as_deref().unwrap_or_default()) {
        control.update(next, before)?;
        return Err(error);
    }
    Ok(true)
}

fn switch(command: &str) -> Result<()> {
    let (mode, requested) = command
        .split_once('/')
        .map_or((command, None), |(m, v)| (m, Some(v)));
    let lock = File::options()
        .write(true)
        .create(true)
        .truncate(false)
        .open(
            PathBuf::from(env::var_os("XDG_RUNTIME_DIR").ok_or("No session")?)
                .join("hifi-control.lock"),
        )?;
    lock.try_lock()
        .map_err(|_| "Another change is in progress")?;
    let before = match status() {
        // The user can still turn a managed session off while the sound
        // server is unavailable. Never infer a route or start a replacement.
        Err(error) if command == "off" => {
            let units = managed_units();
            if units.is_empty() {
                return Err(error);
            }
            for unit in units {
                run("systemctl", &["--user", "stop", unit])?;
            }
            return Ok(());
        }
        result => result?,
    };
    let prior = before["profile"].as_str().unwrap_or("off");
    let retry = mode == "retry" && requested.is_none();
    let reload = command == "reload";
    if retry && before["can_retry"] != true {
        return Err("No missing session filter to restart.".into());
    }
    let old_high = before["high"] == true;
    let old_renderer = Renderer::from_status(&before);
    let previous_eq = before["eq"].as_str();
    let (mode, requested) = match mode {
        "preset-next" | "preset-prev" if requested.is_none() => {
            let current = presets::index(before["saved_eq"].as_str());
            ("eq-on", Some(presets::step(current, mode == "preset-next")))
        }
        _ => (mode, requested),
    };
    let (profile, high, renderer) = if retry || reload {
        (prior, old_high, old_renderer)
    } else {
        effects_selection(
            prior,
            old_high,
            if mode == "air-on" && !effects(prior).1 {
                if before["preferred_adaptive"] == true {
                    Renderer::Adaptive
                } else {
                    Renderer::Classic
                }
            } else {
                old_renderer
            },
            mode,
            requested.is_some(),
        )?
    };
    if let Some(values) = requested {
        if matches!(profile, "air-only" | "reference" | "off") {
            return Err("This profile has no EQ".into());
        }
        if values != "default" {
            eq::parse(values)?;
        }
    }
    if effects(profile).1 {
        let version = run(binary()?.to_str().ok_or("Invalid path")?, &["--version"])?;
        if !version.contains("neural: true") {
            return Err("Air requires the neural build.".into());
        }
        if high && !version.contains("multirate: true") {
            return Err("Update the engine to use Air with high rates.".into());
        }
        if renderer == Renderer::Film && !version.contains("film: true") {
            return Err("Update the neural engine to use Film.".into());
        }
        if renderer.adaptive() && !version.contains("adaptive: true") {
            return Err("Update the neural engine to use Adaptive Air.".into());
        }
    }
    let curve = match requested {
        Some("default") => None,
        None if profile == prior => previous_eq,
        None if matches!(profile, "eq" | "eq-air") => before["saved_eq"].as_str(),
        values => values,
    };
    let units = managed_units();
    let old = units.first().copied();
    if reload
        && (old != Some(PREVIEW)
            || !active(PREVIEW)
            || prior == "off"
            || before["foreground"] == true)
    {
        return Err("Reload requires a running dashboard preview.".into());
    }
    if old.is_none() && (prior != "off" || before["attached"] == true) {
        return Err("Stop the foreground hifi-curve process first.".into());
    }
    if !reload
        && units.len() <= 1
        && curve == previous_eq
        && profile == prior
        && high == old_high
        && renderer == old_renderer
        && (profile != "off" || old.is_none())
        && before["can_retry"] != true
    {
        return Ok(());
    }
    if !reload
        && !retry
        && before["can_retry"] != true
        && old == Some(PREVIEW)
        && units.len() == 1
        && matches!(profile, "eq" | "eq-air")
        && profile == prior
        && high == old_high
        && renderer == old_renderer
        && curve != previous_eq
        && retune(profile, high, renderer, previous_eq, curve)?
    {
        return Ok(());
    }
    for unit in units {
        run("systemctl", &["--user", "stop", unit])?;
    }
    if profile != "off"
        && let Err(error) = preview(profile, high, curve, renderer)
    {
        if stopping_target(PREVIEW) {
            run("systemctl", &["--user", "stop", PREVIEW])?;
        }
        match old {
            Some(SERVICE) => {
                run("systemctl", &["--user", "start", SERVICE])?;
            }
            Some(PREVIEW) if prior != "off" => preview(prior, old_high, previous_eq, old_renderer)?,
            _ => (),
        }
        return Err(error);
    }
    // Save only after successful attachment. Keep independent choices
    // across bypass and EQ-only or Air-only playback for this login.
    if effects(profile).0 {
        save(CURVE, curve.unwrap_or_default())?;
    } else if effects(prior).0 {
        save(CURVE, previous_eq.unwrap_or_default())?;
    }
    if effects(profile).1 || effects(prior).1 {
        // Never recall the long buffer implicitly. It lasts only as long
        // as the current Air session, including curve and clock changes.
        let active = if effects(profile).1 {
            renderer.adaptive()
        } else {
            old_renderer.adaptive()
        };
        save(RENDERER, if active { "adaptive" } else { "classic" })?;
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
        "demo-play" => demo::set(demo::Action::Original)?,
        "demo-limited" => demo::set(demo::Action::Limited)?,
        "demo-stop" => demo::set(demo::Action::Stop)?,
        "mute" => {
            run("wpctl", &["set-mute", SINK, "toggle"])?;
        }
        s if s.starts_with("mute/") => {
            let target = volume_target(Some(&s[5..]))?;
            run("wpctl", &["set-mute", &target, "toggle"])?;
        }
        s if s.starts_with("volume/") => {
            let (value, seen) = s[7..]
                .split_once('/')
                .map_or((&s[7..], None), |(v, r)| (v, Some(r)));
            let percent = level(value)?;
            let target = volume_target(seen)?;
            run("wpctl", &["set-volume", &target, &format!("{percent}%")])?;
        }
        mode => switch(mode)?,
    }
    match status() {
        Err(_) if cmd == "off" => snapshot_from(&json!({"outputs":[]}), "", false),
        result => result,
    }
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
        "bar" => println!(
            "{}",
            snapshot(true)
                .unwrap_or_else(|_| playback::bar(&playback::describe(&Value::Null), &[]))
        ),
        "demo-worker" => demo::worker(false)?,
        "demo-limited-worker" => demo::worker(true)?,
        "help" | "--help" | "-h" => println!(
            "hifi-control web | status | bar | auto | retry | reload | demo-play | demo-limited | demo-stop | preset-prev | preset-next | eq-on | eq-off | air-on | air-off | air-classic | air-plus | air-film | adaptive-on | adaptive-off | film-on | film-off | high-on | high-off | off | mute | volume/0..100\nSelect Air (air-classic), Air+ (air-plus) or Film (air-film) in one step. air-off leaves EQ unchanged. Use auto for EQ, Air+ and wired high rates. air-on recalls your session choice, initially Air+. With Air enabled, film-on selects the 90–94 ms trial until Air stops. film-off returns to Air 2. Select eq, air-only or eq-air directly for classic processing. Append -high for high rates. Append /dB,dB,dB,dB,dB or /default to an EQ mode."
        ),
        cmd => println!("{}", action(cmd)?),
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn output_follows_a_session_object_instead_of_a_reused_number() {
        let sample = "id 564, type PipeWire:Interface:Node/3\n  * object.serial = \"95577\"\n";
        let now = Output::parse(sample).unwrap();
        assert_eq!(now.reference(), "564.95577");
        assert!(now.matches(&json!({"id":564,"object_serial":95577})));
        assert!(!now.matches(&json!({"id":564,"object_serial":95578})));
        assert!(!now.matches(&json!({"id":8,"object_serial":95577})));
        assert!(Output::parse("id 564, no current serial").is_none());
        assert!(Output::parse("id 564,\nother.object.serial = 145").is_none());
        assert!(Output::parse("id 13,\n  object.serial = 84602").is_some());
    }

    #[test]
    fn codecs_stay_with_the_negotiated_bluetooth_output() {
        let mut graph = json!({"outputs":[
            {"id":7,"object_serial":123,"wireless":true,"bluetooth_codec":"LC3","running":true,"direct_streams":1},
            {"id":14,"object_serial":333,"running":true,"wireless":true,"bluetooth_codec":"AAC","direct_streams":1}
        ]});
        let inspect = "id 7, type PipeWire:Interface:Node/3\n * object.serial = \"123\"\n  api.bluez5.codec = \"msbc\"";
        let view = |g: &Value| {
            snapshot_from(g, inspect, true).unwrap()["tooltip"]
                .as_str()
                .unwrap()
                .to_owned()
        };
        let s = view(&graph);
        assert!(s.contains("Transport  Bluetooth · LC3"));
        assert!(
            s.lines()
                .any(|l| l.starts_with("Output 14 ") && l.contains("Bluetooth · AAC"))
        );
        assert!(!s.contains("MSBC"));
        // Older engines can use inspect when both identifiers still match.
        graph["outputs"][0]
            .as_object_mut()
            .unwrap()
            .remove("bluetooth_codec");
        assert!(view(&graph).contains("Transport  Bluetooth · MSBC"));
        graph["outputs"][0]["object_serial"] = json!(124);
        assert!(!view(&graph).contains("MSBC"));
        assert_eq!(
            property(
                "  device.note = api.bluez5.codec = \"aac\"",
                "api.bluez5.codec"
            ),
            None
        );
    }

    #[test]
    fn another_sink_cannot_confirm_a_retry_for_the_default() {
        let mut outputs = [
            json!({"id":1007,"object_serial":8811,"eligible":true}),
            json!({"id":22,"object_serial":621,"eligible":true,"profile":"eq-air","adaptive":true,"film":true}),
        ];
        let selected = Output {
            id: 1007,
            serial: 8811,
        };
        let ready =
            |nodes: &[Value], device| preview_ready(nodes, device, "eq-air", Renderer::Film, None);
        assert!(!ready(&outputs, Some(selected)));
        outputs[0]["profile"] = json!("eq-air");
        outputs[0]["adaptive"] = json!(true);
        assert!(!ready(&outputs, Some(selected)));
        outputs[0]["film"] = json!(true);
        assert!(ready(&outputs, Some(selected)));
        outputs[0]["object_serial"] = json!(10001);
        assert!(!ready(&outputs, Some(selected)));
        outputs[0] = json!({"id":1007,"object_serial":8811,"eligible":false,"call":true});
        assert!(ready(&outputs, Some(selected)));
        assert!(ready(&outputs[1..], Some(selected)));
        assert!(ready(&[], None));
        outputs[1]["profile"] = Value::Null;
        assert!(!ready(&outputs, Some(selected)));
        assert!(!ready(&outputs, None));
    }

    #[test]
    fn live_session_acknowledges_the_curve_and_rate_request() {
        let curve = live_eq::Curve::parse(Some("1.25,-1.75,0,0,0")).unwrap();
        let ready = |node: Value| {
            preview_ready(&[node], None, "eq", Renderer::Classic, Some((curve, true)))
        };
        let mut node = json!({"eligible":true,"profile":"eq","live_eq":true,"eq_readable":true,"high_preference":true,"manual_eq":curve.text()});
        assert!(ready(node.clone()));
        for name in ["live_eq", "eq_readable", "high_preference"] {
            node[name] = json!(false);
            assert!(!ready(node.clone()));
            node[name] = json!(true);
        }
        node["manual_eq"] = json!("1.25,-1.5,0,0,0");
        assert!(!ready(node.clone()));
        node["manual_eq"] = Value::Null;
        assert!(!ready(node));
    }
    #[test]
    fn a_peak_on_a_secondary_eq_output_is_not_attributed_to_the_default() {
        let mut sink = json!({
            "id":347, "profile":"eq", "running":true, "eligible":true,
            "active_filter_channels":2, "streams_into_filter":1,
            "filter_rate_hz":48000, "effective_profile":"eq", "peak_guard_recent":true
        });
        let other = other_output(&sink).unwrap();
        assert!(
            other["line"]
                .as_str()
                .unwrap()
                .starts_with("Output 347 · Peak guard · ")
        );
        let bar = playback::bar(&playback::describe(&Value::Null), &[other]);
        assert!(bar["text"].as_str().unwrap().ends_with("⁺!"));
        assert!(
            bar["tooltip"]
                .as_str()
                .unwrap()
                .contains("Output 347  Peak guard")
        );
        sink["filter_linked"] = json!(false);
        assert!(
            !other_output(&sink).unwrap()["summary"]
                .as_str()
                .unwrap()
                .contains("Peak guard")
        );
        sink["running"] = json!(false);
        assert!(other_output(&sink).is_none());
    }

    #[test]
    fn an_idle_default_keeps_the_other_live_path_separate_on_every_display() {
        let graph = json!({"outputs":[
            {"id":5,"object_serial":41,"eligible":true,"running":false},
            {"id":305,"object_serial":999,"running":true,"eligible":false,"call":true,"direct_streams":1,"rate_hz":16000},
            {"id":421,"object_serial":1061,"running":true,"eligible":false,"direct_streams":0,"rate_hz":96000}
        ]});
        let inspect = "id 5, type PipeWire:Interface:Node/3\n  * object.serial = \"41\"\n";
        let bar = snapshot_from(&graph, inspect, true).unwrap();
        assert_eq!(bar["class"], "idle");
        assert_eq!(bar["text"], "Idle⁺");
        let tooltip = bar["tooltip"].as_str().unwrap();
        assert!(tooltip.contains("Output 305") && tooltip.contains("Direct · Out 16 kHz"));
        assert!(!tooltip.contains("421"));
    }

    #[test]
    fn renderer_buttons_preserve_eq_and_rate_and_allow_no_selection() {
        use Renderer::*;
        for prior in ["off", "eq", "air-only", "eq-air"] {
            let (eq, air) = effects(prior);
            for current in [Classic, Adaptive, Film] {
                let choices = current.choices(air);
                assert_eq!(
                    choices.iter().filter(|c| c["selected"] == true).count(),
                    usize::from(air)
                );
                for (choice, (_, cmd, target)) in choices.iter().zip(Renderer::OPTIONS) {
                    let deselect = air && target == current;
                    assert_eq!(choice["label"], target.label(false));
                    let action = choice["command"].as_str().unwrap();
                    assert_eq!(action, if deselect { "air-off" } else { cmd });
                    for high in [false, true] {
                        let result =
                            effects_selection(prior, high, current, action, false).unwrap();
                        assert_eq!(effects(result.0), (eq, !deselect));
                        assert_eq!(result.1, high && result.0 != "off");
                        assert_eq!(result.2, if deselect { Classic } else { target });
                        assert_eq!(
                            effects_selection(result.0, result.1, result.2, action, false).unwrap(),
                            result
                        );
                    }
                    assert!(effects_selection(prior, false, current, cmd, true).is_err());
                    assert!(effects_selection("balanced", false, current, cmd, false).is_err());
                }
            }
        }
    }

    #[test]
    fn rate_notes_distinguish_wired_limits_from_wireless_transport() {
        let mut sink = json!({"wireless":false});
        assert_eq!(rate_note(&sink, true), "No higher rate advertised");
        sink["best_high_rate_hz"] = json!(176400);
        assert_eq!(rate_note(&sink, true), "Wired · up to 176.4 kHz");
        sink["wireless"] = true.into();
        assert_eq!(rate_note(&sink, true), "Wired devices only");
        assert_eq!(rate_note(&sink, false), "Enable EQ or Air first");
    }

    #[test]
    fn adaptive_follows_air_and_survives_eq_and_rate_changes() {
        use Renderer::*;
        for renderer in [Adaptive, Film] {
            let change = |command, curve| {
                effects_selection("eq-air", true, renderer, command, curve).unwrap()
            };
            assert_eq!(change("high-off", false), ("eq-air", false, renderer));
            assert_eq!(change("eq-off", false), ("air-only", true, renderer));
            assert_eq!(change("air-off", false), ("eq", true, Classic));
            assert_eq!(change("eq-air", true), ("eq-air", true, renderer));
            assert_eq!(change("eq-air", false), ("eq-air", false, Classic));
            assert_eq!(change("adaptive-off", false), ("eq-air", true, Classic));
            assert_eq!(change("adaptive-on", false), ("eq-air", true, Adaptive));
            assert_eq!(change("film-on", false), ("eq-air", true, Film));
            assert_eq!(change("film-off", false), ("eq-air", true, Adaptive));
            assert_eq!(change("auto", false), ("eq-air", true, Adaptive));
        }
        assert_eq!(
            effects_selection("off", false, Classic, "auto", false).unwrap(),
            ("eq-air", true, Adaptive)
        );
        assert_eq!(
            effects_selection("air-only", false, Classic, "film-off", false).unwrap(),
            ("air-only", false, Classic)
        );
        assert_eq!(
            effects_selection("air-only", false, Classic, "film-on", false).unwrap(),
            ("air-only", false, Film)
        );
        assert!(effects_selection("eq", false, Classic, "adaptive-on", false).is_err());
        assert!(effects_selection("eq", false, Adaptive, "film-on", false).is_err());
        assert!(effects_selection("eq-air", false, Adaptive, "film-on", true).is_err());
        for (flags, expected) in [
            ("run eq-air --film --high-rate", Film),
            ("run --adaptive air-only", Adaptive),
            ("run auto", Adaptive),
            ("run air-only", Classic),
        ] {
            assert_eq!(Renderer::from_flags(flags.split_whitespace()), expected);
        }
    }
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
    fn high_rate_is_an_independent_preference() {
        for mode in ["eq", "air-only", "eq-air"] {
            assert_eq!(
                selection(mode, false, "high-on", false).unwrap(),
                (mode, true)
            );
            assert_eq!(
                selection(mode, true, "high-off", false).unwrap(),
                (mode, false)
            );
            assert_eq!(parse_mode(&format!("{mode}-high")).unwrap(), (mode, true));
        }
        for mode in ["off", "game", "balanced", "reference", "air"] {
            assert!(selection(mode, false, "high-on", false).is_err());
        }
        assert_eq!(
            selection("eq", true, "air-on", false).unwrap(),
            ("eq-air", true)
        );
        assert_eq!(
            selection("eq-air", true, "eq-off", false).unwrap(),
            ("air-only", true)
        );
        assert_eq!(
            selection("eq-air", true, "eq-air", true).unwrap(),
            ("eq-air", true)
        );
        assert_eq!(
            selection("eq", true, "eq-off", false).unwrap(),
            ("off", false)
        );
        assert_eq!(
            selection("eq-air", true, "eq", false).unwrap(),
            ("eq", false)
        );
    }

    #[test]
    fn validate_before_touching_playback() {
        for invalid in [
            "air-high",
            "game-high",
            "off-high",
            "unknown",
            "reload",
            "reload-high",
            "air; off",
        ] {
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
