//! Build the standalone product guide, including actual matched audio and
//! static example paths computed by the desktop's routing and display code.
#[path = "../src/audition.rs"]
mod audition;
#[path = "../src/autoeq.rs"]
mod autoeq;
#[path = "../control/src/playback.rs"]
mod playback;
#[path = "../control/src/presets.rs"]
mod presets;

use base64::{Engine as _, engine::general_purpose::STANDARD};
use ebur128::{EbuR128, Mode};
use hifi_curve::{
    Engine, Profile, Stereo,
    adaptive::Network,
    eq,
    live::{Guard, Route, State},
};
use playback::Renderer;
use realfft::RealFftPlanner;
use serde_json::{Value, json};
use std::{env, f32::consts::TAU, fs, path::Path, process::Command};
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

const RATE: u32 = 48000;
const FRAMES: usize = 5 * RATE as usize;
// 100 Hz bins give the overview plot 201 samples up to 20 kHz.
const N: usize = RATE as usize / 100;
const POINTS: usize = 201;
const DEMO: &[u8] = include_bytes!("../control/assets/minifunk.pcm");

fn source() -> Route {
    Route {
        device_hz: Some(RATE),
        source_hz: Some(RATE),
        streams: 1,
        ..Route::default()
    }
}

fn loudness(y: &[Stereo]) -> (f64, f64) {
    let mut meter = EbuR128::new(2, RATE, Mode::I | Mode::TRUE_PEAK).unwrap();
    meter.add_frames_f32(y.as_flattened()).unwrap();
    let peak = meter.true_peak(0).unwrap().max(meter.true_peak(1).unwrap());
    (meter.loudness_global().unwrap(), 20. * peak.log10())
}

fn samples(bytes: &[u8]) -> Vec<Stereo> {
    assert!(bytes.len().is_multiple_of(4));
    bytes
        .as_chunks::<4>()
        .0
        .iter()
        .map(|p| {
            std::array::from_fn(|c| {
                f32::from(i16::from_le_bytes([p[c * 2], p[c * 2 + 1]])) / 32768.
            })
        })
        .collect()
}

fn encode_decode(codec: &str, bitrate: &str, extension: &str) -> Result<Vec<Stereo>> {
    let tmp = tempfile::tempdir()?;
    let source = tmp.path().join("source.pcm");
    let file = tmp.path().join(format!("example.{extension}"));
    let decoded = tmp.path().join("decoded.pcm");
    fs::write(&source, DEMO)?;
    let tool = || {
        let mut cmd = Command::new("ffmpeg");
        cmd.args([
            "-nostdin",
            "-loglevel",
            "error",
            "-protocol_whitelist",
            "file",
            "-threads",
            "1",
        ]);
        cmd
    };
    let raw = ["-f", "s16le", "-ar", "48000", "-ac", "2"];
    let encode = tool()
        .args(raw)
        .arg("-i")
        .arg(&source)
        .args([
            "-map_metadata",
            "-1",
            "-threads",
            "1",
            "-c:a",
            codec,
            "-b:a",
            bitrate,
        ])
        .arg(&file)
        .status()?;
    if !encode.success()
        || !tool()
            .arg("-i")
            .arg(&file)
            .args(raw)
            .arg(&decoded)
            .status()?
            .success()
    {
        return Err(format!("FFmpeg must support {codec} to package the demo").into());
    }
    let clip = samples(&fs::read(decoded)?);
    if clip.len() < FRAMES + hifi_curve::neural::N {
        return Err("truncated demonstration audio".into());
    }
    Ok(clip)
}

fn render(cut: &[Stereo]) -> (Vec<Stereo>, f64) {
    let mut fx = Engine::new(RATE, Profile::AirOnly).with_adaptive(Network::bundled());
    fx.set_route(source());
    let delay = fx.latency();
    let mut active = 0;
    let mut air = Vec::with_capacity(FRAMES);
    for (i, &frame) in cut.iter().take(FRAMES + delay).enumerate() {
        let out = fx.process(frame);
        if i >= delay {
            air.push(out);
        }
        if i < FRAMES
            && (i + 1).is_multiple_of(hifi_curve::neural::HOP)
            && fx.report().is_some_and(|r| r.state == State::Extending)
        {
            active += hifi_curve::neural::HOP;
        }
    }
    assert_eq!(air.len(), FRAMES);
    (air, 100. * active as f64 / FRAMES as f64)
}

fn match_levels(audio: &mut [Vec<Stereo>]) {
    for clip in audio.iter_mut() {
        for (i, v) in clip.iter_mut().rev().take(N).enumerate() {
            for s in v {
                *s *= i as f32 / N as f32;
            }
        }
    }
    let measures: Vec<_> = audio.iter().map(|a| loudness(a)).collect();
    let target = measures
        .iter()
        .map(|(l, pk)| l + (-1. - pk).min(0.))
        .fold(f64::INFINITY, f64::min);
    for (clip, (level, _)) in audio.iter_mut().zip(measures) {
        let gain = 10f64.powf((target - level) / 20.) as f32;
        assert!((0.0..=1.0).contains(&gain));
        for v in clip.as_flattened_mut() {
            *v = (*v * gain * 32768.).round() / 32768.;
        }
        let (l, pk) = loudness(clip);
        assert!((l - target).abs() < 0.05 && pk < -0.99);
    }
}

fn spectrum(input: &[Stereo]) -> [f64; POINTS] {
    let fft = RealFftPlanner::<f32>::new().plan_fft_forward(N);
    let window: [f32; N] = std::array::from_fn(|i| 0.5 - 0.5 * (TAU * i as f32 / N as f32).cos());
    let mut scratch = fft.make_scratch_vec();
    let mut buf = fft.make_input_vec();
    let mut bins = fft.make_output_vec();
    let mut power = [0.; POINTS];
    for span in input.windows(N).step_by(N / 2) {
        for c in [0, 1] {
            for (i, s) in buf.iter_mut().enumerate() {
                *s = span[i][c] * window[i];
            }
            fft.process_with_scratch(&mut buf, &mut bins, &mut scratch)
                .unwrap();
            for (sum, x) in power.iter_mut().zip(&bins) {
                *sum += f64::from(x.norm_sqr());
            }
        }
    }
    power
}

// The guide embeds the desktop response to a quiet impulse, not nine
// copies of the audio. 2048 samples cover the decay of the 130 Hz pole
// at this rate. Verify the discarded tail for every preset below.
const RESPONSE: usize = 2048;
type Curve = (&'static str, [f64; 5]);
fn curves() -> Vec<Curve> {
    (0..presets::PRESETS.len())
        .map(|i| {
            // Walk in the same order as the next-preset button on the desktop.
            let p = presets::step(i.checked_sub(1), true);
            let manual = (p != "default").then_some(p);
            let values = manual.map_or(eq::BASE_DB, |s| eq::parse(s).unwrap());
            (presets::PRESETS[i].0, values)
        })
        .collect()
}

// Leave ample space for positive settings while measuring linear gain.
// The final level match also accounts for inter-sample peaks.
fn equalized(source: &[Stereo], values: [f64; 5]) -> Vec<Stereo> {
    let mut fx = Engine::new(RATE, Profile::Eq).with_eq(values);
    source
        .iter()
        .map(|&x| fx.process(x.map(|s| s * 0.125)).map(|s| s * 8.))
        .collect()
}

fn response(values: [f64; 5]) -> Vec<f32> {
    let mut impulse = vec![[0.; 2]; 2 * RESPONSE];
    impulse[0] = [1.; 2];
    let rendered = equalized(&impulse, values);
    assert!(rendered[RESPONSE..].iter().all(|x| x[0].abs() < 1e-10));
    rendered[..RESPONSE].iter().map(|x| x[0]).collect()
}

fn examples_for_eq(dry: &[Stereo], curves: &[Curve]) -> Value {
    let original = loudness(dry);
    let measures: Vec<_> = curves
        .iter()
        .map(|(_, values)| loudness(&equalized(dry, *values)))
        .collect();
    let target = measures
        .iter()
        .chain([&original])
        .map(|(l, pk)| l + (-1. - pk).min(0.))
        .fold(f64::INFINITY, f64::min);
    let gain = |level: f64| 10f64.powf((target - level) / 20.);
    let filters: Vec<_> = curves
        .iter()
        .zip(measures)
        .map(|((_, values), (level, _))| {
            let kernel = (*values != [0.; 5]).then(|| {
                STANDARD.encode(
                    response(*values)
                        .into_iter()
                        .flat_map(f32::to_le_bytes)
                        .collect::<Vec<_>>(),
                )
            });
            json!({"gain":gain(level),"kernel":kernel})
        })
        .collect();
    json!({"gain":gain(original.0),"filters":filters})
}

fn demo(curves: &[Curve]) -> Result<Value> {
    let original = samples(DEMO);
    let mut audio = vec![original[..FRAMES].to_vec()];
    let mut cases = Vec::new();
    for (name, cut) in [
        ("mp3", encode_decode("libmp3lame", "64k", "mp3")?),
        ("aac", encode_decode("aac", "96k", "m4a")?),
        ("opus", encode_decode("libopus", "96k", "opus")?),
        ("cut", audition::limit_10k(&original)),
    ] {
        let (air, active) = render(&cut);
        let first = audio.len();
        let same = cut[..FRAMES] == air;
        println!("{name}: {active:.1}% of analysis hops active, identical output {same}");
        cases.push(
            json!({"id":name,"versions":[first,first+1,0],"activity":active,"identical":same}),
        );
        audio.push(cut[..FRAMES].to_vec());
        audio.push(air);
    }
    match_levels(&mut audio);
    let spectra: Vec<_> = audio.iter().map(|a| spectrum(a)).collect();
    let peak = spectra.as_flattened().iter().copied().fold(0., f64::max);
    let plots: Vec<_> = spectra
        .iter()
        .map(|s| {
            s.iter()
                .map(|v| (10. * (v / peak).max(1e-10).log10()).round() as i32)
                .collect::<Vec<_>>()
        })
        .collect();

    // Preserve each channel exactly, sharing identical channels or renders.
    let mut pcm: Vec<String> = Vec::new();
    let channels: Vec<_> = audio
        .iter()
        .map(|clip| {
            [0, 1].map(|c| {
                let encoded = STANDARD.encode(
                    clip.iter()
                        .flat_map(|v| ((v[c] * 32768.) as i16).to_le_bytes())
                        .collect::<Vec<_>>(),
                );
                pcm.iter().position(|s| s == &encoded).unwrap_or_else(|| {
                    pcm.push(encoded);
                    pcm.len() - 1
                })
            })
        })
        .collect();
    Ok(
        json!({"eq":examples_for_eq(&audio[0],curves),"rate":RATE,"cases":cases,"plots":plots,"pcm":pcm,"channels":channels,"frames":FRAMES}),
    )
}

// These are illustrative input scenarios. Route::hold, Profile::plan_for and
// playback::describe determine the path, delay and badge for each selection.
const SCENES: [&str; 14] = [
    "video", "game", "music", "dac", "wireless", "mixed", "speech", "relay", "unknown", "call",
    "surround", "odd", "peak", "idle",
];
const MODES: [Option<Renderer>; 4] = [
    None,
    Some(Renderer::Classic),
    Some(Renderer::Adaptive),
    Some(Renderer::Film),
];

fn example(scene: &str, mode: Option<Renderer>, eq: bool, high: bool) -> Value {
    let air = mode.is_some();
    let adaptive = mode.is_some_and(Renderer::adaptive);
    let film = mode == Some(Renderer::Film);
    let mut route = source();
    let mut expected = State::Extending;
    match scene {
        "game" | "peak" => expected = State::NoGap,
        "music" => {
            route.device_hz = Some(44100);
            route.source_hz = Some(44100);
            expected = State::Uncertain;
        }
        "dac" if high && (eq || air) => route.device_hz = Some(192000),
        "wireless" => {
            route.wireless = true;
            route.source_hz = Some(44100);
        }
        "mixed" => {
            route.streams = 2;
            route.source_hz = None;
        }
        "speech" => route.guard = Guard::Speech,
        "relay" => route.guard = Guard::Indirect,
        "unknown" => {
            route.guard = Guard::Incomplete;
            route.source_hz = None;
        }
        "call" => {
            route.wireless = true;
            route.device_hz = Some(16000);
            route.source_hz = Some(16000);
        }
        "odd" => route.device_hz = Some(64000),
        "idle" => route.streams = 0,
        "video" | "dac" | "surround" => (),
        _ => panic!("unknown scene"),
    }
    let clock = route.device_hz.unwrap();
    let eligible = !matches!(scene, "call" | "surround");
    let linked = eligible && (eq || air) && route.streams != 0;
    let profile = match (eq, air) {
        (true, true) => Profile::EqAir,
        (true, false) => Profile::Eq,
        (false, true) => Profile::AirOnly,
        _ => Profile::Bypass,
    };
    let (effective, delay) = profile.plan_for(clock, high || adaptive, film);
    let mut rates: Vec<_> = route.source_hz.into_iter().collect();
    if route.streams > 1 {
        rates = vec![44100, 48000];
    }
    let node = json!({
        "id":1,"eligible":eligible,"call":scene=="call","running":route.streams>0,
        "streams_into_filter":if linked {route.streams}else{0},
        "direct_streams":if linked{0}else{route.streams},"active_filter_channels":if linked{2}else{0},
        "filtered_game":linked && matches!(scene,"game"|"mixed"),
        "peak_guard_recent":linked && eq && scene=="peak",
        "filter_linked":linked, "adaptive":eligible&&adaptive, "film":eligible&&film,
        "classic_meter":eligible && mode == Some(Renderer::Classic),
        "profile":(eligible&&(eq||air)).then(||profile.name()),
        "effective_profile":effective.name(),"filter_rate_hz":clock,"rate_hz":clock,"stream_rates_hz":rates,
        "algorithmic_delay_frames":delay,"reported_delay_frames":delay,"air_model_rate_hz":effective.uses_air().then_some(RATE),
        "air_hold":if air {route.hold().map(State::name)} else {None},
        "air_status":{"state":expected.name(),"tracked_streams":route.streams,"mixed":route.streams>1,
         "source_hz":route.source_hz,"device_hz":clock},
    });
    let list = [node];
    let sink = playback::selected(&list, Some(1), None, mode.unwrap_or_default()).0;
    let view = playback::describe(sink);
    let badge = playback::bar(&view, &[]);
    json!({"badge":badge["text"],"state":view["state"],"chain":view["chain"],"delay":view["delay_ms"],
        "latencyNote":view["latency_note"].is_string(),"peak":view["peak_warning"].is_string(),
        "input":if view["live"]==true {view["source_rates"].as_str()} else {None},
        "out":if view["live"]==true {view["output_rate"].as_str()} else {None},
        "ceiling":(view["verified"]==true).then(||route.ceiling_hz()/1000)})
}

/// Names as Bluetooth headphones and a USB DAC report them.
const DEVICES: [&str; 4] = [
    "WH-1000XM5",
    "Bose QuietComfort 45",
    "Soundcore Liberty Air 2 Pro",
    "USB Audio DAC",
];

/// What the desktop applies to each of these outputs while no manual curve is set.
fn devices() -> Value {
    DEVICES
        .map(|name| {
            let found = autoeq::lookup(name);
            let weights = found.map_or(eq::BASE_DB, |m| eq::parse(m.weights).unwrap());
            json!({"name":name,"match":found.map(|m| m.name),"weights":weights})
        })
        .into()
}

fn data() -> Result<Value> {
    let paths: serde_json::Map<_, _> = SCENES
        .into_iter()
        .map(|scene| {
            let mut paths = serde_json::Map::new();
            for mode in MODES {
                let name = mode.map_or("off", |renderer| renderer.label(false));
                // The two remaining independent switches are EQ and High rates.
                let states = (0..4).map(|i| example(scene, mode, i & 1 != 0, i & 2 != 0));
                paths.insert(name.to_owned(), Value::Array(states.collect()));
            }
            (scene.to_owned(), Value::Object(paths))
        })
        .collect();
    let curves = curves();
    Ok(
        json!({"audio":demo(&curves)?,"routes":paths,"curves":curves,"bands":eq::CENTERS,"devices":devices()}),
    )
}

fn main() -> Result<()> {
    let mut args = env::args_os().skip(1);
    let target = args.next().ok_or("usage: guide OUTPUT.html")?;
    if args.next().is_some()
        || Path::new(&target)
            .canonicalize()
            .is_ok_and(|p| p.starts_with(fs::canonicalize("site").unwrap()))
    {
        return Err("use one generated output path outside site/".into());
    }
    let encoded = data()?.to_string().replace('<', "\\u003c");
    let image = STANDARD.encode(fs::read("docs/control.png")?);
    let panel = STANDARD.encode(fs::read("docs/panel.png")?);
    let logo = STANDARD.encode(fs::read("site/logo.svg")?);
    let mut html = fs::read_to_string("site/index.html")?;
    for (marker, content) in [
        (
            "<link rel=\"stylesheet\" href=\"style.css\">",
            format!("<style>{}</style>", fs::read_to_string("site/style.css")?),
        ),
        (
            "<script src=\"app.js\"></script>",
            format!("<script>{}</script>", fs::read_to_string("site/app.js")?),
        ),
        (
            "<script id=\"guide-data\" type=\"application/json\">{}</script>",
            format!("<script id=\"guide-data\" type=\"application/json\">{encoded}</script>"),
        ),
        (
            "../docs/control.png",
            format!("data:image/png;base64,{image}"),
        ),
        (
            "../docs/panel.png",
            format!("data:image/png;base64,{panel}"),
        ),
        (
            "href=\"logo.svg\"",
            format!("href=\"data:image/svg+xml;base64,{logo}\""),
        ),
    ] {
        assert_eq!(
            html.matches(marker).count(),
            1,
            "guide placeholder {marker}"
        );
        html = html.replace(marker, &content);
    }
    fs::write(target, html)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn example_devices_show_matches_and_one_miss() {
        let shown = devices();
        let found: Vec<_> = (0..DEVICES.len())
            .map(|i| shown[i]["match"].as_str())
            .collect();
        assert!(found[..3].iter().all(Option::is_some), "{found:?}");
        assert_eq!(found[3], None);
        assert_eq!(shown[3]["weights"], json!(eq::BASE_DB));
    }
    #[test]
    fn impulse_responses_replay_the_desktop_presets_with_matched_levels() {
        let curves = curves();
        let mut demo = [samples(DEMO)[..FRAMES].to_vec()];
        match_levels(&mut demo);
        let dry = &demo[0];
        let eq = examples_for_eq(dry, &curves);
        let reference = loudness(dry).0 + 20. * eq["gain"].as_f64().unwrap().log10();
        let test: Vec<_> = (0..RESPONSE * 3)
            .map(|i| {
                let v = i as f32 * 0.84101;
                [0.2 * v.sin(), 0.27 * (v * 1.234).cos()]
            })
            .collect();
        for (i, &(name, values)) in curves.iter().enumerate() {
            let item = &eq["filters"][i];
            let gain = item["gain"].as_f64().unwrap() as f32;
            let mut fx = Engine::new(RATE, Profile::Eq).with_eq(values);
            let rendered: Vec<_> = dry
                .iter()
                .map(|&x| fx.process(x.map(|s| s * gain)))
                .collect();
            let (level, peak) = loudness(&rendered);
            assert!((level - reference).abs() < 0.05 && peak < -0.99, "{name}");
            let direct = equalized(&test, values);
            if values == [0.; 5] {
                assert_eq!(test, direct);
                assert!(item["kernel"].is_null());
                assert_eq!(item["gain"], eq["gain"]);
                continue;
            }
            let data = STANDARD.decode(item["kernel"].as_str().unwrap()).unwrap();
            assert_eq!(data.len(), RESPONSE * 4);
            let kernel: Vec<_> = data
                .as_chunks::<4>()
                .0
                .iter()
                .map(|b| f32::from_le_bytes(*b))
                .collect();
            for n in (0..test.len()).step_by(71) {
                for c in 0..2 {
                    let y = kernel
                        .iter()
                        .zip(test[..=n].iter().rev())
                        .map(|(&h, x)| f64::from(h) * f64::from(x[c]))
                        .sum::<f64>();
                    assert!(
                        (y - f64::from(direct[n][c])).abs() < 1e-6,
                        "{name} at frame {n}"
                    );
                }
            }
        }
    }

    #[test]
    fn hold_keeps_selected_eq_and_delay_while_both_off_stays_direct() {
        for scene in SCENES {
            if scene != "idle" {
                assert_eq!(example(scene, None, false, false)["badge"], "Direct");
            }
        }
        for mode in MODES.into_iter().flatten() {
            let delay = if mode == Renderer::Film {
                4336. / 48.
            } else {
                5.
            };
            for scene in ["speech", "relay", "mixed", "unknown", "game"] {
                let wet = example(scene, Some(mode), true, false);
                assert_eq!(wet["badge"], "EQ");
                assert_eq!(example(scene, Some(mode), false, false)["badge"], "Dry");
                assert_eq!(wet["delay"], delay);
            }
            for scene in ["call", "surround"] {
                let path = example(scene, Some(mode), true, true);
                assert_eq!(path["badge"], "Direct");
                assert!(path["delay"].is_null());
            }
        }
    }

    #[test]
    fn renderer_selection_respects_the_clock_and_the_high_rate_preference() {
        let classic = Some(Renderer::Classic);
        let plus = Some(Renderer::Adaptive);
        assert_eq!(example("video", classic, true, false)["badge"], "EQ+A1");
        assert_eq!(example("video", plus, true, false)["badge"], "EQ+A2");
        assert_eq!(
            example("music", classic, true, false)["state"],
            "unsupported"
        );
        assert_eq!(example("music", classic, true, false)["delay"], 0.);
        assert_eq!(example("music", classic, true, true)["state"], "uncertain");
        assert_eq!(example("music", plus, true, false)["state"], "uncertain");
        assert_eq!(example("music", plus, true, false)["out"], "44.1 kHz");
        for mode in [classic, plus, Some(Renderer::Film)] {
            assert_eq!(example("wireless", mode, true, false)["ceiling"], 18);
            assert_eq!(example("dac", mode, true, true)["out"], "192 kHz");
            assert_eq!(example("dac", mode, true, false)["out"], "48 kHz");
            assert_eq!(example("odd", mode, true, false)["badge"], "EQ");
            assert_eq!(example("odd", mode, true, false)["delay"], 0.);
        }
    }

    #[test]
    fn film_only_changes_a_supported_air_path_and_keeps_its_delay_while_held() {
        let film = Some(Renderer::Film);
        for scene in SCENES {
            for eq in [false, true] {
                for high in [false, true] {
                    let normal = example(scene, Some(Renderer::Adaptive), eq, high);
                    let longer = example(scene, film, eq, high);
                    if matches!(scene, "call" | "surround" | "odd" | "idle") {
                        assert_eq!(normal, longer, "{scene}");
                    } else {
                        assert_eq!(normal["state"], longer["state"]);
                        assert_eq!(normal["input"], longer["input"]);
                        assert_eq!(normal["out"], longer["out"]);
                        assert!((90.0..94.0).contains(&longer["delay"].as_f64().unwrap()));
                        if normal["state"] != "extending" {
                            assert_eq!(normal["badge"], longer["badge"]);
                        }
                    }
                }
            }
        }
        assert_eq!(example("video", film, true, false)["badge"], "EQ+Film");
        assert_eq!(example("video", film, false, false)["badge"], "Film");
        assert_eq!(example("dac", film, true, true)["delay"], 92.);
    }

    #[test]
    fn notices_follow_the_rendered_path_during_each_example() {
        for scene in SCENES {
            for mode in MODES {
                for eq in [false, true] {
                    for high in [false, true] {
                        let path = example(scene, mode, eq, high);
                        let game =
                            matches!(scene, "game" | "mixed") && mode == Some(Renderer::Film);
                        let boosted = scene == "peak" && eq;
                        assert_eq!(path["latencyNote"], game, "{scene} {mode:?}");
                        assert_eq!(path["peak"], boosted, "{scene} {mode:?}");
                        assert_eq!(path["badge"].as_str().unwrap().ends_with('!'), boosted);
                    }
                }
            }
        }
        assert_eq!(
            example("peak", Some(Renderer::Film), true, false)["badge"],
            "EQ!"
        );
        assert_eq!(
            example("peak", Some(Renderer::Film), false, false)["badge"],
            "Dry"
        );
    }

    #[test]
    fn matched_comparison_keeps_the_actual_treble_correction() {
        let clean = samples(DEMO);
        let cut = audition::limit_10k(&clean);
        let (air, active) = render(&cut);
        assert!(active > 0. && active <= 100.);
        let mut audio = [cut[..FRAMES].to_vec(), air, clean[..FRAMES].to_vec()];
        match_levels(&mut audio);
        assert!(audio.iter().all(|a| a.len() == FRAMES));
        let [cut, air, original] = audio.each_ref().map(|a| spectrum(a));
        let high = |s: &[f64]| s[120..190].iter().sum::<f64>();
        assert!(high(&air) > 2. * high(&cut));
        assert!(high(&original) > high(&air));
        assert!(audio.iter().all(|a| a.last() == Some(&[0., 0.])));
    }
}
