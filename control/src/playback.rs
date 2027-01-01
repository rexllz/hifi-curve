//! One interpretation of the current graph for the bar, panel and Web UI.
//! Requested settings belong to the switches. Activity requires a live path.
use serde_json::{Value, json};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Renderer {
    #[default]
    Classic,
    Adaptive,
    Film,
}

impl Renderer {
    pub fn from_status(node: &Value) -> Self {
        match (node["adaptive"] == true, node["film"] == true) {
            (true, true) => Self::Film,
            (true, false) => Self::Adaptive,
            _ => Self::Classic,
        }
    }

    pub fn label(self, eq: bool) -> &'static str {
        match (self, eq) {
            (Self::Classic, false) => "Air",
            (Self::Classic, true) => "EQ + Air",
            (Self::Adaptive, false) => "Air+",
            (Self::Adaptive, true) => "EQ + Air+",
            (Self::Film, false) => "Film",
            (Self::Film, true) => "EQ + Film",
        }
    }

    pub fn adaptive(self) -> bool {
        self != Self::Classic
    }
}

pub fn effects(mode: &str) -> (bool, bool) {
    (
        matches!(mode, "eq" | "eq-air" | "balanced" | "game" | "air"),
        matches!(mode, "air-only" | "eq-air" | "air"),
    )
}

pub const EQ_UNAVAILABLE: &str = "EQ reading unavailable";
fn count(node: &Value, key: &str) -> u64 {
    node[key].as_u64().unwrap_or(0)
}

fn rate(value: &Value) -> Option<String> {
    let hz = value.as_u64().filter(|&hz| hz != 0)?;
    Some(format!("{} kHz", hz as f64 / 1000.))
}

fn pcm_part(node: &Value) -> Option<String> {
    let encoding = node["sample_format"].as_str();
    let channels = node["channels"].as_u64().filter(|&n| n > 0);
    match (encoding, channels) {
        (Some(s), Some(c)) => Some(format!("{s} · {c} ch")),
        (Some(s), _) => Some(s.to_owned()),
        (_, Some(c)) => Some(format!("{c} ch")),
        _ => None,
    }
}

// Keep rates and sample formats paired when several players are active.
// The default output has separate clocks, a secondary path gets one line.
pub fn pcm_line(node: &Value, include_rate: bool) -> Option<String> {
    let mut lines = Vec::new();
    if let Some(streams) = node["stream_pcm"].as_array() {
        if streams.len() == 1 {
            let hz = include_rate.then(|| rate(&streams[0]["rate_hz"])).flatten();
            let info = [hz, pcm_part(&streams[0])]
                .into_iter()
                .flatten()
                .collect::<Vec<_>>()
                .join(" ");
            if !info.is_empty() {
                lines.push(format!("In {info}"));
            }
        } else if !streams.is_empty()
            && (include_rate || streams.iter().any(|s| pcm_part(s).is_some()))
        {
            let split = count(node, "direct_streams") > 0 && count(node, "streams_into_filter") > 0;
            let formats: std::collections::BTreeSet<_> = streams
                .iter()
                .map(|s| {
                    let prefix = if !split {
                        ""
                    } else if s["filtered"] == true {
                        "Filter "
                    } else {
                        "Direct "
                    };
                    let data = [rate(&s["rate_hz"]), pcm_part(s)]
                        .into_iter()
                        .flatten()
                        .collect::<Vec<_>>()
                        .join(" ");
                    format!("{prefix}{}", if data.is_empty() { "?" } else { &data })
                })
                .collect();
            let mut text = formats
                .iter()
                .take(3)
                .map(String::as_str)
                .collect::<Vec<_>>()
                .join(" / ");
            if formats.len() > 3 {
                text.push_str(&format!(" +{}", formats.len() - 3));
            }
            lines.push(format!("In {text}"));
        }
    }
    if let Some(info) = pcm_part(node) {
        lines.push(format!("Out {info}"));
    }
    (!lines.is_empty()).then(|| lines.join(" → "))
}

// Describe the filter attached to this output even while idle. Keep it
// separate from the actual path and from settings on a different device.
fn selection(node: &Value) -> Option<String> {
    let renderer = Renderer::from_status(node);
    let mode = match node["profile"].as_str()? {
        "eq" => "EQ",
        "air-only" => renderer.label(false),
        "eq-air" => renderer.label(true),
        "reference" | "balanced" | "game" | "air" => "Legacy",
        _ => return None,
    };
    Some(if node["high_preference"] == true {
        format!("{mode} · prefer high wired rates")
    } else {
        mode.to_owned()
    })
}

fn analysis(report: &Value) -> Option<String> {
    let pct = report["activity_percent"].as_u64().filter(|&p| p <= 100)?;
    let mut parts = Vec::new();
    if let Some(edge) = rate(&report["edge_hz"]) {
        parts.push(format!("Cutoff ≈ {edge}"));
    }
    if let Some(ceiling) = rate(&report["ceiling_hz"]) {
        parts.push(format!("Up to {ceiling}"));
    }
    parts.push(format!("{pct}% active over ~200 ms"));
    Some(parts.join(" · "))
}

// This describes a separate signal before EQ. A bare negative number
// can easily be mistaken for a reduction in the user's volume.
fn addition(report: &Value) -> Option<String> {
    let db = report["addition_db"].as_f64()?.round() as i32;
    Some(match db {
        0 => "Added signal near input RMS".to_owned(),
        ..0 => format!("Added signal {} dB below input RMS", db.unsigned_abs()),
        _ => format!("Added signal {db} dB above input RMS"),
    })
}

pub fn selected<'a>(
    outputs: &'a [Value],
    id: Option<u64>,
    requested: Option<&'a str>,
    renderer: Renderer,
) -> (&'a Value, &'a str, Renderer) {
    let sink = outputs
        .iter()
        .find(|o| id.is_some() && o["id"].as_u64() == id)
        .unwrap_or(&Value::Null);
    let profile = requested
        .or_else(|| sink["profile"].as_str())
        .unwrap_or("off");
    let renderer = if requested.is_some() {
        renderer
    } else {
        Renderer::from_status(sink)
    };
    (sink, profile, renderer)
}

pub fn describe(node: &Value) -> Value {
    let running = node["running"] == true;
    let incoming = count(node, "streams_into_filter");
    let direct = count(node, "direct_streams");
    let eligible = node["eligible"] == true;
    let linked = eligible
        && running
        && incoming > 0
        && count(node, "active_filter_channels") == 2
        && node["filter_linked"] != false
        && node["link_fault"].is_null();
    let live = running && (incoming + direct > 0);
    let profile = node["profile"].as_str().unwrap_or("off");
    let effective = node["effective_profile"].as_str();
    let hz = rate(&node["filter_rate_hz"]);
    let output = rate(&node["rate_hz"]);
    let transport = (node["wireless"] == true).then(|| {
        node["bluetooth_codec"]
            .as_str()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map_or_else(
                || "Bluetooth".to_owned(),
                |name| format!("Bluetooth · {name}"),
            )
    });
    let report = &node["air_status"];
    let renderer = Renderer::from_status(node);
    let adaptive = renderer.adaptive();
    let film = renderer == Renderer::Film;
    let classic_meter = node["classic_meter"] == true;
    let known = linked && hz.is_some() && effective.is_some();
    let eq = known && effects(effective.unwrap()).0;
    let air = known && effects(effective.unwrap()).1;
    let model = node["air_model_rate_hz"] == 48000;
    let mixed = incoming > 1 || (incoming != 0 && direct != 0);
    let hold = node["air_hold"].as_str();
    // Explicit contradictory timing is evidence of a different graph or
    // an old worker. Never promote its readings to current activity.
    let mismatch = node["reported_delay_frames"]
        .as_u64()
        .zip(node["algorithmic_delay_frames"].as_u64())
        .is_some_and(|(reported, planned)| reported != planned);
    let verified = !mismatch
        && hold.is_none()
        && air
        && model
        && (adaptive != classic_meter)
        && !mixed
        && report["tracked_streams"] == 1
        && report["mixed"] == false
        && report["device_hz"]
            .as_u64()
            .is_some_and(|hz| hz > 0 && node["rate_hz"] == hz)
        && report["source_hz"].as_u64().is_some_and(|hz| {
            hz > 0
                && node["stream_rates_hz"]
                    .as_array()
                    .is_some_and(|rates| rates.len() == 1 && rates[0] == hz)
        });
    // A 2.5 ms gap in synthesis is normal. The badge and the level
    // describe the same short window. Require both a measured edit and
    // recent activity, and never carry them across a route decision.
    let recent = verified
        && report["addition_db"].is_number()
        && matches!(report["activity_percent"].as_u64(), Some(1..=100));
    let state = if node.is_null() {
        "unavailable"
    } else if node["call"] == true {
        "call"
    } else if !eligible {
        "excluded"
    } else if !live {
        "idle"
    } else if incoming > 0 && !linked {
        "incomplete"
    } else if !linked {
        "direct"
    } else if !known {
        "checking"
    } else if effects(profile).1 && (!air || !model) {
        "unsupported"
    } else if !air {
        if eq { "eq" } else { "bypass" }
    } else if mismatch {
        "timing"
    } else if !adaptive && !classic_meter {
        "classic"
    } else if mixed {
        "mixed"
    } else if let Some(reason) = hold {
        reason
    } else if verified {
        match report["state"].as_str().unwrap_or("checking") {
            "uncertain" | "quiet" | "no-gap" if recent => "extending",
            state => state,
        }
    } else {
        "checking"
    };
    let adding = state == "extending" && verified && hold.is_none();
    let chain = match state {
        "unavailable" | "incomplete" | "checking" | "classic" if !eq => "Checking",
        "idle" => "Idle",
        "call" | "excluded" | "direct" => "Direct",
        _ if matches!(effective, Some("reference" | "balanced" | "game" | "air")) => "Legacy",
        _ if adding => renderer.label(eq),
        _ if eq => "EQ",
        _ => "Dry",
    };
    let explanation = match state {
        "unavailable" => "No matching hardware output. Check the default device.",
        "call" => "Call profile. Effects are off. For music, switch back to stereo after the call.",
        "excluded" => "This output is outside the stereo playback path.",
        "idle" => "Start playback to check the active route.",
        "incomplete" if node["link_fault"] == "duplicate" => {
            "The same stream reaches this output twice. Checking links."
        }
        "incomplete" if node["link_fault"] == "feedback" => {
            "The output feeds its own filter. Withdrawing this filter."
        }
        "incomplete" => "Check for missing or crossed stereo links.",
        "direct" => "Playback goes directly to this output.",
        "checking" => "Waiting for a verified playback reading.",
        "timing" => "Reported and expected delays disagree. Check the installed filter.",
        "unsupported" => "Air is unavailable at this processing rate.",
        "eq" => "The equalizer is processing playback.",
        "bypass" => "The filter is passing audio through.",
        "classic" => "Older Classic session. Restart the filter to check activity.",
        "mixed" => "Multiple streams. Air is waiting for a single source.",
        "communication" => "Communication or notification audio. Air is on hold.",
        "indirect" => "Another audio processor may combine sources. Air is on hold.",
        "route-unknown"
            if node["stream_pcm"]
                .as_array()
                .is_some_and(|s| s.len() == 1 && s[0]["channels"] == 1) =>
        {
            "Mono input. Air waits for stereo playback."
        }
        "route-unknown"
            if node["stream_pcm"].as_array().is_some_and(|s| {
                s.len() == 1 && (s[0]["channels"] != 2 || !s[0]["sample_format"].is_string())
            }) =>
        {
            "Waiting for a confirmed stereo PCM input. Air is on hold."
        }
        "route-unknown"
            if node.get("sample_format").is_some()
                && (node["channels"] != 2 || !node["sample_format"].is_string()) =>
        {
            "Waiting for a confirmed stereo PCM output. Air is on hold."
        }
        "route-unknown" => "Unconfirmed source or output. Air is on hold.",
        "device-limit" => "The missing band is outside the output range.",
        "quiet" => "Quiet passage. No added treble.",
        "no-gap" => "No clear cutoff. No added treble.",
        "uncertain" => "Low confidence. No added treble.",
        "extending" if adding && report["state"] != "extending" => {
            "Air added high frequencies in the past 200 ms."
        }
        "extending" if adding && film => "Film is adding high frequencies.",
        "extending" if adding && classic_meter => "Air is adding high frequencies.",
        "extending" if adding => "Air+ is adding high frequencies.",
        _ => "No verified Air activity.",
    };
    let delay_ms = if linked {
        node["algorithmic_delay_frames"]
            .as_f64()
            .zip(node["filter_rate_hz"].as_f64())
            .filter(|(_, r)| *r > 0.)
            .map(|(n, r)| n * 1000. / r)
    } else {
        None
    };
    let delay_confirmed =
        delay_ms.is_some() && node["reported_delay_frames"] == node["algorithmic_delay_frames"];
    let label = if state == "unavailable" {
        "Unavailable"
    } else if state == "incomplete" {
        "Check route"
    } else if !live {
        "Idle"
    } else if direct != 0 && linked {
        "Split playback"
    } else if !linked {
        "Direct playback"
    } else if adding || eq {
        "Processing"
    } else {
        "Playing"
    };
    let sources = node["stream_rates_hz"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(rate)
        .collect::<Vec<_>>()
        .join(" / ");
    let mut detail = chain.to_string();
    if linked && let Some(rate) = &hz {
        detail.push_str(&format!(" · DSP {rate}"));
    }
    if let Some(output) = output.as_deref().filter(|_| live) {
        if linked {
            detail.push_str(" → ");
        } else {
            detail.push_str(" · ");
        }
        detail.push_str("Out ");
        detail.push_str(output);
    }
    if let Some(delay) = delay_ms.filter(|&d| d > 0.) {
        let estimate = if delay_confirmed { "" } else { "≈" };
        detail.push_str(&format!(" · {estimate}{delay:.2} ms"));
    }
    let badge = match (chain, live) {
        ("Checking", _) => "?",
        (_, false) => "Idle",
        ("EQ + Film", _) => "EQ+Film",
        ("EQ + Air+", _) => "EQ+A2",
        ("Air+", _) => "A2",
        ("EQ + Air", _) => "EQ+A1",
        ("Air", _) => "A1",
        ("Direct", _) => "Direct",
        (s, _) => s,
    };
    // A game shares the Film buffer even while a mixed route holds
    // synthesis. A direct player on the same device does not.
    let latency_note = (air
        && film
        && node["filtered_game"] == true
        && delay_ms.is_some_and(|d| d > 0.))
    .then_some("Game audio is using Film buffering. Select Air or Air+ for a shorter delay.");
    let warning = (known
        && node["peak_guard_recent"] == true
        && matches!(effective, Some("eq" | "eq-air" | "air-only")))
    .then_some("Peak guard acted recently. Try less EQ boost or a lower player level.");
    let eq_setting =
        (matches!(profile, "eq" | "eq-air") && node.get("manual_eq").is_some()).then(|| {
            if node["eq_readable"] == false {
                EQ_UNAVAILABLE.to_owned()
            } else {
                super::presets::describe(node["autoeq"].as_str(), node["manual_eq"].as_str()).1
            }
        });
    let eq_detail = eq_setting.as_ref().filter(|_| eq);
    let eq_note = (node["live_eq"] == true
        && node["eq_readable"] == true
        && matches!(profile, "eq" | "eq-air"))
    .then_some("Presets blend without reconnecting.");
    let analysis = verified.then(|| analysis(report)).flatten();
    let addition = (adding && recent).then(|| addition(report)).flatten();
    json!({"state":state,"film":film,"classic_meter":classic_meter,"live":live,"linked":linked,"eq":eq,"eq_detail":eq_detail,"adding":adding,"verified":verified,
      "addition":addition,"transport":transport,
      "peak_warning":warning,"latency_note":latency_note,"selection":selection(node),"eq_setting":eq_setting,"eq_note":eq_note,"analysis":analysis,
      "pcm":live.then(||pcm_line(node,false)).flatten(),
      "chain":chain,"label":label,"detail":detail,"reason":explanation,"badge":badge,
      "source_rates":sources,"delay_ms":delay_ms,"delay_confirmed":delay_confirmed,"input_streams":incoming,
      "direct_streams":direct,"output_rate":output,"filter_rate":hz})
}

pub fn bar(play: &Value, others: &[Value]) -> Value {
    let mut tips = vec![
        json!(["Otofex", play["detail"]]),
        json!(["Playback", play["reason"]]),
    ];
    if let Some(label) = play["transport"].as_str() {
        tips.push(json!(["Transport", label]));
    }
    if play["live"] == true && play["source_rates"].as_str().is_some_and(|s| !s.is_empty()) {
        tips.push(json!(["Input PCM", play["source_rates"]]));
    }
    if let Some(note) = play["latency_note"].as_str() {
        tips.push(json!(["Delay", note]));
    }
    if let Some(warning) = play["peak_warning"].as_str() {
        tips.push(json!(["Level", warning]));
    }
    if let Some(info) = play["pcm"].as_str() {
        tips.push(json!(["Format", info]));
    }
    if let Some(selected) = play["selection"].as_str() {
        tips.push(json!(["Selected", selected]));
    }
    if let Some(eq) = play["eq_setting"].as_str() {
        tips.push(json!(["EQ setting", eq]));
    }
    if let Some(note) = play["eq_note"].as_str() {
        tips.push(json!(["EQ changes", note]));
    }
    if let Some(summary) = play["analysis"].as_str() {
        tips.push(json!([
            if play["film"] == true {
                "Film"
            } else if play["classic_meter"] == true {
                "Air"
            } else {
                "Air+"
            },
            summary
        ]));
    }
    if let Some(level) = play["addition"].as_str() {
        tips.push(json!(["Air level", level]));
    }
    for output in others {
        if let Some(title) = output["title"].as_str()
            && let Some(info) = output["summary"]
                .as_str()
                .or_else(|| output["playback"]["detail"].as_str())
        {
            tips.push(json!([title, info]));
        }
    }
    let mut text = play["badge"].as_str().unwrap_or("?").to_owned();
    if !others.is_empty() || (play["linked"] == true && play["direct_streams"] != 0) {
        text.push('⁺');
    }
    let peak = play["peak_warning"].is_string()
        || others
            .iter()
            .any(|o| o["playback"]["peak_warning"].is_string());
    if peak {
        text.push('!');
    }
    let tooltip = tips
        .iter()
        .filter_map(|t| Some(format!("{}  {}", t[0].as_str()?, t[1].as_str()?)))
        .collect::<Vec<_>>()
        .join("\n");
    json!({"text":text,"class":play["state"],"textColor":if peak {"error"} else if play["adding"]==true {"primary"} else {"on_surface_variant"},"tips":tips,"tooltip":tooltip})
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> Value {
        json!({"id":29,"eligible":true,"running":true,"profile":"eq-air","effective_profile":"eq-air",
        "rate_hz":192000,"filter_rate_hz":48000,"air_model_rate_hz":48000,"reported_delay_frames":240,
        "algorithmic_delay_frames":240,"streams_into_filter":1,"direct_streams":0,"active_filter_channels":2,
        "adaptive":true,"filter_linked":true,"stream_rates_hz":[44100],
        "air_status":{"tracked_streams":1,"mixed":false,"state":"extending","device_hz":192000,"source_hz":44100}})
    }
    #[test]
    fn output_rate_follows_the_open_device() {
        let mut n = fixture();
        assert_eq!(describe(&n)["output_rate"], "192 kHz");
        n["running"] = json!(false);
        n["rate_hz"] = Value::Null;
        let view = describe(&n);
        assert_eq!(view["state"], "idle");
        assert!(view["output_rate"].is_null());
    }
    #[test]
    fn current_renderer_and_recent_additions_are_distinct() {
        let mut n = fixture();
        n["wireless"] = json!(true);
        n["bluetooth_codec"] = json!(" ");
        n["air_status"]["activity_percent"] = json!(72);
        n["air_status"]["addition_db"] = json!(-39.);
        for (name, classic, film) in [
            ("Air", true, false),
            ("Air+", false, false),
            ("Film", false, true),
        ] {
            n["classic_meter"] = json!(classic);
            n["adaptive"] = json!(!classic);
            n["film"] = json!(film);
            n["air_status"]["state"] = json!("extending");
            let view = describe(&n);
            assert_eq!(view["transport"], "Bluetooth");
            assert_eq!(
                view["reason"],
                format!("{name} is adding high frequencies.")
            );
            n["air_status"]["state"] = json!("quiet");
            assert!(describe(&n)["reason"].as_str().unwrap().contains("200 ms"));
        }
    }

    #[test]
    fn a_short_lull_does_not_contradict_the_measured_window_or_hide_a_hold() {
        let mut n = fixture();
        n["film"] = json!(true);
        n["reported_delay_frames"] = json!(4336);
        n["algorithmic_delay_frames"] = json!(4336);
        n["air_status"]["activity_percent"] = json!(88);
        for state in ["uncertain", "no-gap", "quiet"] {
            n["air_status"]["state"] = json!(state);
            n["air_status"]["addition_db"] = Value::Null;
            assert_eq!(bar(&describe(&n), &[])["text"], "EQ");
            n["air_status"]["addition_db"] = json!(-59.7);
            let view = describe(&n);
            assert_eq!(view["state"], "extending");
            assert_eq!(bar(&view, &[])["text"], "EQ+Film");
            assert_eq!(view["addition"], "Added signal 60 dB below input RMS");
            assert!(view["reason"].as_str().unwrap().contains("200 ms"));
        }
        for (key, value) in [
            ("air_hold", json!("communication")),
            ("direct_streams", json!(1)),
            ("reported_delay_frames", json!(240)),
            ("running", json!(false)),
            ("link_fault", json!("stereo")),
            ("stream_rates_hz", json!([48000])),
        ] {
            let mut blocked = n.clone();
            blocked[key] = value;
            let view = describe(&blocked);
            assert_eq!(view["adding"], false);
            assert!(view["addition"].is_null());
        }
        n["air_status"]["state"] = json!("device-limit");
        assert_eq!(describe(&n)["adding"], false);
        assert!(describe(&n)["addition"].is_null());
        n["air_status"]["state"] = json!("quiet");
        n["air_status"]["activity_percent"] = json!(0);
        assert_eq!(describe(&n)["adding"], false);
        assert!(describe(&n)["addition"].is_null());
    }
    #[test]
    fn tuning_hint_tracks_the_current_session_including_initial_silence() {
        let mut node = json!({"profile":"eq-air","eligible":true,"live_eq":true,"eq_readable":true,"manual_eq":null});
        let idle = describe(&node);
        assert_eq!(idle["badge"], "Idle");
        assert!(
            bar(&idle, &[])["tooltip"]
                .as_str()
                .unwrap()
                .contains("without reconnecting")
        );
        node["eq_readable"] = json!(false);
        assert!(describe(&node)["eq_note"].is_null());
        assert_eq!(describe(&node)["eq_setting"], EQ_UNAVAILABLE);
        node["eq_readable"] = json!(true);
        node["live_eq"] = json!(false);
        assert!(describe(&node)["eq_note"].is_null());
    }

    #[test]
    fn game_advice_follows_the_film_buffer_even_while_air_is_held() {
        let mut n = fixture();
        n["filtered_game"] = json!(true);
        assert!(describe(&n)["latency_note"].is_null());
        n["film"] = json!(true);
        n["reported_delay_frames"] = json!(4336);
        n["algorithmic_delay_frames"] = json!(4336);
        let p = describe(&n);
        let note = p["latency_note"].as_str().unwrap();
        assert!(bar(&p, &[])["tooltip"].as_str().unwrap().contains(note));
        n["streams_into_filter"] = json!(2);
        let held = describe(&n);
        assert_eq!(held["badge"], "EQ");
        assert_eq!(held["latency_note"], note);
        n["filter_linked"] = json!(false);
        assert!(describe(&n)["latency_note"].is_null());
        n["filter_linked"] = json!(true);
        n["filtered_game"] = json!(false);
        assert!(describe(&n)["latency_note"].is_null());
    }

    #[test]
    fn live_formats_keep_rates_paired_and_disappear_at_idle() {
        let mut n = fixture();
        assert!(describe(&n)["pcm"].is_null());
        n["sample_format"] = json!("S24_32BE");
        n["channels"] = json!(2);
        n["stream_pcm"] =
            json!([{"rate_hz":44100,"channels":2,"sample_format":"F32LE","filtered":true}]);
        let p = describe(&n);
        let line = "In F32LE · 2 ch → Out S24_32BE · 2 ch";
        assert_eq!(p["pcm"], line);
        assert!(bar(&p, &[])["tooltip"].as_str().unwrap().contains(line));
        n["direct_streams"] = json!(1);
        n["stream_pcm"]
            .as_array_mut()
            .unwrap()
            .push(json!({"rate_hz":37800,"sample_format":"S16BE","channels":1,"filtered":false}));
        let mix = describe(&n);
        assert_eq!(mix["state"], "mixed");
        assert_eq!(
            mix["pcm"],
            "In Direct 37.8 kHz S16BE · 1 ch / Filter 44.1 kHz F32LE · 2 ch → Out S24_32BE · 2 ch"
        );
        n["running"] = json!(false);
        assert!(describe(&n)["pcm"].is_null());
        assert!(
            !bar(&describe(&n), &[])["tooltip"]
                .as_str()
                .unwrap()
                .contains("S24_32BE")
        );
    }
    #[test]
    fn missing_sample_type_does_not_invent_precision_or_reverse_a_hold() {
        let mut n = fixture();
        n["stream_pcm"] = json!([{"rate_hz":44100,"channels":1,"sample_format":null}]);
        n["air_hold"] = json!("route-unknown");
        let p = describe(&n);
        assert_eq!(p["pcm"], "In 1 ch");
        assert!(p["reason"].as_str().unwrap().contains("Mono"));
        assert_eq!(p["adding"], false);
        n["stream_pcm"][0]["channels"] = json!(2);
        for side in ["input", "output"] {
            if side == "output" {
                n["stream_pcm"][0]["sample_format"] = json!("U20LE");
                n["sample_format"] = Value::Null;
            }
            let p = describe(&n);
            let widget = bar(&p, &[]);
            assert_eq!(p["verified"], false);
            assert_eq!(widget["text"], "EQ");
            assert!(
                widget["tooltip"]
                    .as_str()
                    .unwrap()
                    .contains(&format!("PCM {side}."))
            );
        }
    }
    #[test]
    fn classic_needs_a_current_meter_and_the_same_verified_route() {
        let mut n = fixture();
        n["adaptive"] = json!(false);
        n["air_status"]["activity_percent"] = json!(52);
        assert_eq!(describe(&n)["badge"], "EQ");
        n["classic_meter"] = json!(true);
        let active = describe(&n);
        assert_eq!(active["chain"], "EQ + Air");
        assert_eq!(active["adding"], true);
        let tip = bar(&active, &[]);
        assert_eq!(tip["text"], "EQ+A1");
        assert!(tip["tooltip"].as_str().unwrap().contains("Air  52%"));
        n["air_hold"] = json!("indirect");
        assert_eq!(describe(&n)["badge"], "EQ");
        assert!(describe(&n)["analysis"].is_null());
        n["air_hold"] = Value::Null;
        n["effective_profile"] = json!("air-only");
        n["profile"] = json!("air-only");
        assert_eq!(describe(&n)["badge"], "A1");
        n["air_status"]["state"] = json!("no-gap");
        assert_eq!(describe(&n)["badge"], "Dry");
        n["air_status"]["state"] = json!("extending");
        n["streams_into_filter"] = json!(2);
        assert_eq!(describe(&n)["badge"], "Dry");
        n["streams_into_filter"] = json!(1);
        n["rate_hz"] = json!(176400);
        assert_eq!(describe(&n)["adding"], false);
        n["rate_hz"] = json!(192000);
        n["adaptive"] = json!(true);
        assert_eq!(describe(&n)["verified"], false);
    }

    #[test]
    fn film_selection_and_actual_activity_remain_distinct() {
        let mut n = fixture();
        n["film"] = json!(true);
        n["algorithmic_delay_frames"] = json!(4336);
        let timing = describe(&n);
        assert_eq!(timing["state"], "timing");
        assert_eq!(timing["adding"], false);
        assert_eq!(timing["selection"], "EQ + Film");
        n["reported_delay_frames"] = json!(4336);
        let active = describe(&n);
        assert_eq!(active["chain"], "EQ + Film");
        assert_eq!(bar(&active, &[])["text"], "EQ+Film");
        assert!(active["detail"].as_str().unwrap().ends_with("90.33 ms"));
        n["air_hold"] = json!("communication");
        let held = describe(&n);
        assert_eq!(held["chain"], "EQ");
        assert!(held["analysis"].is_null());
        assert_eq!(held["delay_ms"], active["delay_ms"]);
        assert_eq!(bar(&held, &[])["text"], "EQ");
        n["profile"] = json!("air-only");
        n["effective_profile"] = json!("air-only");
        n["air_hold"] = Value::Null;
        assert_eq!(bar(&describe(&n), &[])["text"], "Film");
        n["streams_into_filter"] = json!(3);
        assert_eq!(bar(&describe(&n), &[])["text"], "Dry");
    }

    #[test]
    fn no_activity_from_another_sink_or_an_old_reading() {
        let outputs = [
            fixture(),
            json!({"id":17,"running":true,"eligible":false,"call":true,"direct_streams":1,"rate_hz":16000}),
        ];
        let (node, profile, renderer) = selected(&outputs, Some(17), None, Renderer::Classic);
        assert_eq!((profile, renderer), ("off", Renderer::Classic));
        assert_eq!(describe(node)["state"], "call");
        assert_eq!(describe(node)["adding"], false);
        assert_eq!(selected(&outputs, None, None, Renderer::Classic).1, "off");
        assert_eq!(describe(&Value::Null)["badge"], "?");
        let mut node = fixture();
        assert_eq!(bar(&describe(&node), &[])["text"], "EQ+A2");
        assert_eq!(describe(&node)["delay_ms"], 5.);
        assert_eq!(bar(&describe(&node), &[])["tips"][2][1], "44.1 kHz");
        node["stream_rates_hz"] = json!([48000]);
        assert_eq!(describe(&node)["verified"], false);
        node["stream_rates_hz"] = json!([44100]);
        node["rate_hz"] = json!(44100);
        assert_eq!(describe(&node)["adding"], false);
        assert_eq!(describe(&node)["chain"], "EQ");
    }

    #[test]
    fn idle_settings_and_recent_activity_have_distinct_lifetimes() {
        let mut n = fixture();
        n["high_preference"] = json!(true);
        n["manual_eq"] = json!("0,0,0,0,0");
        n["air_status"]["edge_hz"] = json!(11600);
        n["air_status"]["ceiling_hz"] = json!(20000);
        n["air_status"]["activity_percent"] = json!(65);
        assert!(describe(&n)["addition"].is_null());
        n["air_status"]["addition_db"] = json!(-30.7);
        let active = describe(&n);
        assert_eq!(active["addition"], "Added signal 31 dB below input RMS");
        assert!(
            bar(&active, &[])["tooltip"]
                .as_str()
                .unwrap()
                .contains("31 dB below")
        );
        assert_eq!(
            active["analysis"],
            "Cutoff ≈ 11.6 kHz · Up to 20 kHz · 65% active over ~200 ms"
        );
        assert!(
            bar(&active, &[])["tooltip"]
                .as_str()
                .unwrap()
                .contains("65%")
        );
        n["air_hold"] = json!("communication");
        assert!(describe(&n)["analysis"].is_null());
        assert!(describe(&n)["addition"].is_null());
        n["running"] = json!(false);
        let idle = describe(&n);
        assert_eq!(idle["selection"], "EQ + Air+ · prefer high wired rates");
        assert!(idle["eq_detail"].is_null() && idle["analysis"].is_null());
        let badge = bar(&idle, &[]);
        assert_eq!(badge["text"], "Idle");
        assert!(badge["tooltip"].as_str().unwrap().contains("Flat"));
        assert!(!badge["tooltip"].as_str().unwrap().contains("65%"));
        n["profile"] = Value::Null;
        assert!(describe(&n)["selection"].is_null());
        assert!(describe(&n)["eq_setting"].is_null());
    }

    #[test]
    fn recent_guard_event_is_live_and_separate_from_air_activity() {
        let mut n = fixture();
        n["peak_guard_recent"] = json!(true);
        let p = describe(&n);
        assert!(p["peak_warning"].is_string());
        let badge = bar(&p, &[]);
        assert!(badge["text"].as_str().unwrap().ends_with('!'));
        assert!(badge["tooltip"].as_str().unwrap().contains("Peak guard"));
        n["filter_linked"] = json!(false);
        let off = describe(&n);
        assert!(off["peak_warning"].is_null());
        n["filter_linked"] = json!(true);
        n["running"] = json!(false);
        let idle = describe(&n);
        assert!(idle["peak_warning"].is_null());
        let another = json!({"title":"Output 2","summary":"EQ · Peak guard","playback":p});
        assert_eq!(bar(&idle, &[another])["text"], "Idle⁺!");
    }

    #[test]
    fn duplicate_or_looped_paths_cannot_report_an_effect() {
        for (fault, reason) in [("duplicate", "twice"), ("feedback", "own filter")] {
            let mut node = fixture();
            node["link_fault"] = json!(fault);
            let p = describe(&node);
            assert_eq!(p["state"], "incomplete");
            assert_eq!(p["adding"], false);
            assert_eq!(p["eq"], false);
            assert!(bar(&p, &[])["tooltip"].as_str().unwrap().contains(reason));
        }
    }

    #[test]
    fn requests_do_not_turn_into_processing_claims() {
        for (key, value, state, chain) in [
            ("running", json!(false), "idle", "Idle"),
            ("streams_into_filter", json!(2), "mixed", "EQ"),
            ("direct_streams", json!(1), "mixed", "EQ"),
            ("active_filter_channels", json!(1), "incomplete", "Checking"),
            ("filter_linked", json!(false), "incomplete", "Checking"),
            ("air_hold", json!("communication"), "communication", "EQ"),
            ("air_hold", json!("indirect"), "indirect", "EQ"),
            ("air_status", Value::Null, "checking", "EQ"),
            ("effective_profile", json!("eq"), "unsupported", "EQ"),
            ("filter_rate_hz", Value::Null, "checking", "Checking"),
        ] {
            let mut node = fixture();
            node[key] = value;
            let state_now = describe(&node);
            assert_eq!(state_now["state"], state);
            assert_eq!(state_now["chain"], chain);
            assert_eq!(state_now["adding"], false);
        }
        let mut node = fixture();
        node["profile"] = json!("air-only");
        node["effective_profile"] = json!("air-only");
        node["air_status"]["state"] = json!("no-gap");
        assert_eq!(describe(&node)["chain"], "Dry");
        let degraded = bar(
            &describe(&node),
            &[
                json!({"title":"Output 2","playback":{"detail":"EQ"}}),
                Value::Null,
            ],
        );
        assert!(
            degraded["tooltip"]
                .as_str()
                .unwrap()
                .contains("Output 2  EQ")
        );
        assert_eq!(
            bar(
                &describe(&node),
                &[json!({"title":"Output 2","playback":{"detail":"EQ"}})]
            )["text"],
            "Dry⁺"
        );
    }
}
