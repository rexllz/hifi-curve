//! Compare a browser's video presentation estimates with markers on a null sink.
//! Use repeated differences vs direct playback, never as physical AV latency.
use crate::{Result, Rig, Task, ensure, wait_for};
use std::{
    fs,
    io::{BufWriter, Read, Write},
    process::{ChildStdout, Stdio},
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

const SECONDS: usize = 12;
const RATE: usize = 48_000;
const FPS: usize = 24;
const MARKERS: usize = SECONDS * 2 - 1;
const BLOCK: usize = 256;

// A white frame and a low-level 1 kHz pulse start every half-second.
// A much quieter bed prevents an idle sink between consecutive pulses.
fn pulse(i: usize, late: bool) -> f32 {
    // Known bad alignment as a positive control for the measurement.
    let skew = if late { RATE / 10 } else { 0 };
    let t = i.saturating_sub(skew) % (RATE / 2);
    if i >= RATE / 2 + skew && t < RATE / 100 {
        0.20 * (std::f32::consts::TAU * t as f32 * 1000. / RATE as f32).sin()
    } else {
        0.
    }
}

fn make_clip(rig: &Rig, codec: &str, late: bool) -> Result<&'static str> {
    let (video, audio, file) = match codec {
        "aac" => ("libx264", "aac", "pulse.mp4"),
        "opus" => ("libvpx-vp9", "libopus", "pulse.webm"),
        _ => return Err("expected aac or opus".into()),
    };
    let home = rig.home.path();
    let mut images = BufWriter::new(fs::File::create(home.join("video.gray"))?);
    for i in 0..FPS * SECONDS {
        let flash = i > 0 && i % (FPS / 2) == 0;
        images.write_all(&[if flash { 224 } else { 24 }; 160 * 90])?;
    }
    images.flush()?;
    let mut pcm = BufWriter::new(fs::File::create(home.join("stereo.f32"))?);
    let bed = include_bytes!("../../control/assets/minifunk.pcm")
        .as_chunks::<4>()
        .0;
    for i in 0..RATE * SECONDS {
        let marker = pulse(i, late);
        let [l, r] = bed[i % bed.len()].as_chunks::<2>().0 else {
            unreachable!()
        };
        for ch in [*l, *r] {
            let value = marker + 0.018 * f32::from(i16::from_le_bytes(ch)) / 32768.;
            pcm.write_all(&value.to_le_bytes())?;
        }
    }
    pcm.flush()?;
    rig.output(
        "ffmpeg",
        &[
            "-nostdin",
            "-v",
            "error",
            "-f",
            "rawvideo",
            "-pixel_format",
            "gray",
            "-video_size",
            "160x90",
            "-framerate",
            &FPS.to_string(),
            "-i",
            "video.gray",
            "-f",
            "f32le",
            "-ar",
            &RATE.to_string(),
            "-ac",
            "2",
            "-i",
            "stereo.f32",
            "-c:v",
            video,
            "-pix_fmt",
            "yuv420p",
            "-threads",
            "2",
            "-c:a",
            audio,
            "-b:a",
            "128k",
            file,
        ],
    )?;
    Ok(file)
}

fn ms() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs_f64()
        * 1000.
}

// Timestamp whole blocks on a pipe reader outside the playback process.
// A blocking reader can only measure arrival at this tap. The same tap,
// format and clock must be used on the reference path.
fn clicks(mut source: ChildStdout) -> Vec<(usize, f64)> {
    let mut block = [0u8; BLOCK * 8];
    let mut markers = Vec::with_capacity(MARKERS);
    let mut start = 0usize;
    while source.read_exact(&mut block).is_ok() {
        let end = ms();
        for (i, frame) in block.as_chunks::<8>().0.iter().enumerate() {
            let left = f32::from_le_bytes(frame[..4].try_into().unwrap());
            if left.abs() > 0.065
                && markers
                    .last()
                    .is_none_or(|&(p, _)| start + i - p > RATE / 4)
            {
                let time = end - (BLOCK - i) as f64 * 1000. / RATE as f64;
                markers.push((start + i, time));
            }
        }
        start += BLOCK;
    }
    markers
}

fn browser(rig: &Rig, clip: &str) -> Result<Task> {
    let home = rig.home.path();
    let profile = home.join("browser");
    fs::create_dir(&profile)?;
    // Send only frame timings to the fixture's stdout file. No network
    // server, browser automation, access to other profiles or desktop.
    fs::write(
        profile.join("user.js"),
        concat!(
            include_str!("../../tests/browser-prefs.js"),
            "\nuser_pref(\"browser.dom.window.dump.enabled\", true);\n"
        ),
    )?;
    let page = home.join("pulses.html");
    fs::write(
        &page,
        format!(
            r#"<!doctype html><meta charset="utf-8">
<video id="v" preload="auto" autoplay src="{clip}"></video><script>
const video=document.getElementById("v");
function stamp(now,meta){{
  const epoch=Date.now()-performance.now();
  window.dump("FRAME "+meta.mediaTime+" "+(epoch+meta.expectedDisplayTime)+" "+(now-meta.expectedDisplayTime)+"\n");
  video.requestVideoFrameCallback(stamp);
}}
video.requestVideoFrameCallback(stamp);
video.addEventListener("error",()=>window.dump("MEDIA_ERROR\n"));
video.addEventListener("ended",()=>window.dump("FINISHED\n"));
</script>"#
        ),
    )?;
    Ok(Task(
        rig.cmd("firefox")
            .env("MOZ_HEADLESS", "1")
            .args(["--no-remote", "-headless", "-profile"])
            .arg(profile)
            .arg(format!("file://{}", page.display()))
            .stdout(fs::File::create(home.join("events"))?)
            .spawn()?,
    ))
}

fn frame(line: &str) -> Option<(f64, f64, f64)> {
    let mut parts = line.strip_prefix("FRAME ")?.split_ascii_whitespace();
    let mut n = || parts.next()?.parse::<f64>().ok().filter(|n| n.is_finite());
    Some((n()?, n()?, n()?))
}

pub fn run(codec: &str, high: bool, late: bool) -> Result<()> {
    let rig = Rig::new()?;
    let clip = make_clip(&rig, codec, late)?;
    let shift = if late { 100 } else { 0 };
    let filter = rig.adaptive;
    let label = if rig.film {
        "film"
    } else if filter {
        "air2"
    } else {
        "direct"
    };
    let rate = if high { 192000 } else { RATE as u32 };
    rig.metadata("clock.force-rate", rate)?;
    rig.metadata("clock.force-quantum", BLOCK as u32 * (rate / RATE as u32))?;
    let mut effect = filter.then(|| rig.run("air-only", high)).transpose()?;
    let mut tap = Task(
        rig.cmd("pw-cat")
            .args([
                "-a",
                "-r",
                "--target",
                "0",
                "--rate",
                &RATE.to_string(),
                "--channels",
                "2",
                "--format",
                "f32",
                "-P",
                "{node.name=test.sync adapter.auto-port-config={mode=dsp position=preserve}}",
                "-",
            ])
            .stdout(Stdio::piped())
            .spawn()?,
    );
    let pipe = tap.0.stdout.take().ok_or("no tap")?;
    let reader = thread::spawn(move || clicks(pipe));
    rig.ports("test.sync:input_FR")?;
    for ch in ["FL", "FR"] {
        rig.link(
            &format!("fixture.main:monitor_{ch}"),
            &format!("test.sync:input_{ch}"),
        )?;
    }
    let clock = Instant::now();
    let wall = ms();
    let player = browser(&rig, clip)?;
    let mut delay = 0;
    wait_for("single video stream", || {
        let snapshot = rig.status()?;
        let Some(v) = snapshot.first() else {
            return Ok(false);
        };
        if v["running"] != true || v["rate_hz"] != rate {
            return Ok(false);
        }
        if !filter {
            return Ok(v["direct_streams"] == 1 && v["profile"].is_null());
        }
        delay = v["reported_delay_frames"].as_u64().unwrap_or(0);
        Ok(v["filter_linked"] == true
            && v["streams_into_filter"] == 1
            && v["direct_streams"] == 0
            && v["adaptive"] == true
            && v["film"] == rig.film
            && delay > 0
            && v["algorithmic_delay_frames"] == delay)
    })?;
    let file = rig.home.path().join("events");
    let events = loop {
        let text = fs::read_to_string(&file)?;
        ensure(!text.contains("MEDIA_ERROR"), "video decode failed")?;
        if text.contains("FINISHED") {
            break text;
        }
        if clock.elapsed() > Duration::from_secs(SECONDS as u64 + 8) {
            return Err(format!(
                "timed out after {} frame callbacks",
                text.lines().filter_map(frame).count()
            )
            .into());
        }
        thread::sleep(Duration::from_millis(150));
    };
    ensure(
        (ms() - wall - clock.elapsed().as_secs_f64() * 1000.).abs() < 2.,
        "wall clock discontinuity",
    )?;
    drop(player);
    tap.stop()?;
    let markers = reader.join().map_err(|_| "tap reader failed")?;
    if let Some(f) = effect.as_mut() {
        f.stop()?;
    }
    let frames = events.lines().filter_map(frame).collect::<Vec<_>>();
    ensure(
        frames.len() > FPS * SECONDS / 2,
        "too few video presentation estimates",
    )?;
    if markers.len() != MARKERS {
        return Err(format!(
            "{} audio markers for {} frames",
            markers.len(),
            frames.len()
        )
        .into());
    }
    let mut matched = 0;
    println!(
        "codec,rate_hz,path,input_shift_ms,reported_frames,marker,video_pts_ms,callback_minus_display_ms,tap_minus_display_ms"
    );
    for (i, &(index, arrival)) in markers.iter().enumerate() {
        let t = (i + 1) as f64 * 0.5;
        ensure(
            (index - markers[0].0).abs_diff(i * RATE / 2) < RATE / 30,
            "missing or discontinuous pulse train",
        )?;
        if let Some(&(pts, display, late)) = frames
            .iter()
            .find(|(pts, ..)| (*pts - t).abs() < 0.5 / FPS as f64)
        {
            println!(
                "{codec},{rate},{label},{shift},{delay},{},{:.3},{late:.3},{:.3}",
                i + 1,
                pts * 1000.,
                arrival - display
            );
            matched += 1;
        }
    }
    ensure(
        matched * 3 >= MARKERS * 2,
        "not enough matched audio and video markers",
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shift_moves_every_pulse_and_leaves_the_first_half_second_quiet() {
        let markers = |late| {
            let mut points = Vec::new();
            for i in 0..RATE * SECONDS {
                if pulse(i, late).abs() > 0.065
                    && points.last().is_none_or(|&prev| i - prev > RATE / 4)
                {
                    points.push(i);
                }
            }
            points
        };
        let a = markers(false);
        assert_eq!(a.len(), MARKERS);
        assert_eq!(a[0], RATE / 2 + 3);
        assert_eq!(
            markers(true),
            a.iter().map(|x| x + RATE / 10).collect::<Vec<_>>()
        );
    }

    #[test]
    fn published_timing_probes_include_the_direct_and_shifted_controls() {
        use std::collections::BTreeMap;
        let data = fs::read_to_string(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("docs/results/adaptive/av-sync.csv"),
        )
        .unwrap();
        let mut runs = BTreeMap::new();
        for line in data.lines().skip(1) {
            let fields = line.split(',').collect::<Vec<_>>();
            let [repeat, codec, rate, path, shift, delay, index, pts, _, time] = fields[..] else {
                panic!("bad AV report")
            };
            assert!(matches!(repeat, "1" | "2" | "3" | "4") && matches!(codec, "aac" | "opus"));
            let n = match (rate, path) {
                ("48000" | "192000", "direct") => 0,
                ("48000", "air2") => 240,
                ("192000", "air2") => 1280,
                ("48000", "film") => 4336,
                ("192000", "film") => 17664,
                _ => panic!("unrecognized path"),
            };
            assert_eq!(delay.parse::<usize>().unwrap(), n);
            assert!(shift == "0" || (path == "direct" && shift == "100"));
            let i = index.parse::<usize>().unwrap();
            assert!((1..=MARKERS).contains(&i));
            assert!((pts.parse::<f64>().unwrap() - 500. * i as f64).abs() < 500. / FPS as f64);
            let time = time.parse::<f64>().unwrap();
            assert!(time.is_finite());
            let row = runs
                .entry((repeat, codec, rate, path, shift))
                .or_insert_with(BTreeMap::new);
            assert!(row.insert(i, time).is_none());
        }
        assert_eq!(runs.len(), 64);
        for (&(repeat, codec, rate, _, shift), values) in &runs {
            assert_eq!(values.len(), MARKERS);
            if shift == "100" {
                let direct = &runs[&(repeat, codec, rate, "direct", "0")];
                let median = |mut v: Vec<f64>| {
                    v.sort_by(f64::total_cmp);
                    v[v.len() / 2]
                };
                let moved = median(values.values().copied().collect())
                    - median(direct.values().copied().collect());
                assert!((90.0..110.0).contains(&moved));
            }
        }
    }
    #[test]
    fn read_only_complete_finite_video_stamps() {
        assert_eq!(frame("FRAME 2 1234.6 -16.66"), Some((2., 1234.6, -16.66)));
        for x in ["warning", "FRAME NaN 1 2", "FRAME 1 2", "FRAME 1 2 inf"] {
            assert_eq!(frame(x), None);
        }
    }
}
