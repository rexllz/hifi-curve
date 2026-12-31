//! Evaluate two fixed renderers on complete, independently sourced film mixes.
//! All inputs are local. See training/studies/soundtracks.md for provenance.
use air_training::{CSV_HEADER, RATE, SECONDS, alignment, metric::measure};
use hifi_curve::{Stereo, adaptive::Network, live::Route, neural::Stream};
use rayon::prelude::*;
use sha2::{Digest, Sha256};
use std::{env, fs, ops::Range, path::Path, process::Command};

struct Mix {
    id: &'static str,
    file: &'static str,
    sha: &'static str,
    frames: usize,
}

const MIXES: &[Mix] = &[
    Mix {
        id: "ed",
        file: "ED-CM-St-16bit.flac",
        sha: "fc25f3658365529c599097954fa5342c3e20333cf55648e4cbbcaea95b360f18",
        frames: 31_599_360,
    },
    Mix {
        id: "bbb",
        file: "BigBuckBunny-stereo.flac",
        sha: "3561fc1b32d0b26b0903b0a2ee17ed4cb8c44681b1047a97cb907b1a3474a3c2",
        frames: 28_630_000,
    },
    Mix {
        id: "sintel",
        file: "sintel_trailer-audio.flac",
        sha: "171d95acdb59882b4b8fb39cc1463920a859a78d3772bca532059c9ee02d48a6",
        frames: 2_496_000,
    },
];

// Keep a lossless control and a range of bitrates common in streamed media.
const ENCODINGS: &[(&str, &str, &str, &str)] = &[
    ("mp364", "libmp3lame", "64k", "mp3"),
    ("aac64", "aac", "64k", "m4a"),
    ("aac96", "aac", "96k", "m4a"),
    ("aac160", "aac", "160k", "m4a"),
    ("opus48", "libopus", "48k", "opus"),
    ("opus64", "libopus", "64k", "opus"),
    ("opus96", "libopus", "96k", "opus"),
    ("opus128", "libopus", "128k", "opus"),
];

fn ffmpeg(input: &Path) -> Command {
    let mut cmd = Command::new("ffmpeg");
    cmd.args([
        "-nostdin",
        "-v",
        "error",
        "-xerror",
        "-n",
        "-protocol_whitelist",
        "file",
        "-threads",
        "1",
        "-i",
    ])
    .arg(input)
    .args([
        "-map",
        "0:a:0",
        "-map_metadata",
        "-1",
        "-vn",
        "-ac",
        "2",
        "-ar",
        "48000",
        "-filter_threads",
        "1",
        "-threads",
        "1",
    ]);
    cmd
}

fn decode(file: &Path, frames: usize) -> Vec<Stereo> {
    let output = ffmpeg(file)
        .args(["-f", "f32le", "pipe:1"])
        .output()
        .unwrap();
    assert!(output.status.success(), "decoder failed for {file:?}");
    let (pairs, tail) = output.stdout.as_chunks::<8>();
    assert!(tail.is_empty() && pairs.len().abs_diff(frames) <= 4096);
    let x: Vec<_> = pairs
        .iter()
        .map(|pair| {
            let (l, r) = pair.split_at(4);
            [
                f32::from_le_bytes(l.try_into().unwrap()),
                f32::from_le_bytes(r.try_into().unwrap()),
            ]
        })
        .collect();
    assert!(x.as_flattened().iter().all(|s| s.is_finite()));
    x
}

// Preserve the model's state at every window boundary. Use the streaming
// endpoint, including its initial warm-up and one zero-padded drain.
fn render(input: &[Stereo], film: bool) -> Vec<Stereo> {
    let mut stream = if film {
        Stream::film(None)
    } else {
        Stream::adaptive(Network::bundled())
    };
    let delay = stream.latency();
    stream.set_route(Route {
        streams: 1,
        device_hz: Some(RATE as u32),
        source_hz: Some(RATE as u32),
        ..Route::default()
    });
    input
        .iter()
        .copied()
        .chain(std::iter::repeat_n([0.; 2], delay))
        .map(|x| stream.push(x))
        .skip(delay)
        .collect()
}

// Use non-overlapping windows. Merge sub-second tails into the last one.
fn segments(n: usize) -> impl Iterator<Item = Range<usize>> {
    let width = SECONDS * RATE;
    (0..n)
        .step_by(width)
        .take_while(move |i| n - i >= RATE)
        .map(move |i| i..if n - i < width + RATE { n } else { i + width })
}

fn compare(id: &str, name: &str, reference: &[Stereo], input: &[Stereo]) -> Vec<String> {
    let n = reference.len().min(input.len());
    let (clean, dry) = (&reference[..n], &input[..n]);
    let mut rows = Vec::new();
    for (engine, film) in [("air2", false), ("film", true)] {
        let wet = render(dry, film);
        assert_eq!(wet.len(), n);
        let spans = std::iter::once(("full", 0..n)).chain(segments(n).map(|s| ("part", s)));
        for (unit, range) in spans {
            let (lag, corr) = alignment(&clean[range.clone()], &dry[range.clone()]);
            let row = measure(
                &clean[range.clone()],
                &dry[range.clone()],
                &wet[range.clone()],
            );
            rows.push(format!(
                "{id},{name},{engine},{unit},{},{},{lag},{corr:.4},{row}",
                range.start,
                range.len()
            ));
        }
    }
    rows
}

fn main() {
    let args: Vec<_> = env::args_os().collect();
    assert_eq!(
        args.len(),
        3,
        "soundtracks LOCAL_FLAC_DIRECTORY NEW_SCRATCH_DIRECTORY"
    );
    let source = fs::canonicalize(&args[1]).unwrap();
    for mix in MIXES {
        let raw = source.join(mix.file);
        assert_eq!(
            format!("{:x}", Sha256::digest(fs::read(raw).unwrap())),
            mix.sha,
            "different reference for {}",
            mix.id
        );
    }
    fs::create_dir(&args[2]).expect("provide a new temporary directory");
    let temp = fs::canonicalize(&args[2]).unwrap();
    let metrics = CSV_HEADER.split_once("active_pct,").unwrap().1;
    println!("mix,case,model,unit,start,frames,lag,correlation,{metrics}");
    for mix in MIXES {
        let raw = source.join(mix.file);
        let clean = decode(&raw, mix.frames);
        assert_eq!(clean.len(), mix.frames);
        let id = mix.id;
        for row in compare(id, "clean", &clean, &clean) {
            println!("{row}");
        }
        let rows: Vec<_> = ENCODINGS
            .par_iter()
            .map(|&(name, codec, rate, container)| {
                let file = temp.join(format!("{id}-{name}.{container}"));
                let status = ffmpeg(&raw)
                    .args(["-c:a", codec, "-b:a", rate])
                    .arg(&file)
                    .status()
                    .unwrap();
                assert!(status.success(), "encoding failed for {file:?}");
                let input = decode(&file, mix.frames);
                fs::remove_file(file).unwrap();
                let rows = compare(id, name, &clean, &input);
                eprintln!("Measured {id} {name}");
                rows
            })
            .collect();
        for row in rows.into_iter().flatten() {
            println!("{row}");
        }
    }
    fs::remove_dir(temp).unwrap();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reported_pairs_use_the_same_inputs_and_cover_every_frame() {
        let csv = include_str!("../../../docs/results/adaptive/soundtracks.csv");
        let mut rows = csv
            .lines()
            .skip(1)
            .map(|line| line.split(',').collect::<Vec<_>>());
        for mix in MIXES {
            let n = mix.frames;
            for case in std::iter::once("clean").chain(ENCODINGS.iter().map(|item| item.0)) {
                let mut controls = Vec::new();
                for model in ["air2", "film"] {
                    let spans =
                        std::iter::once(("full", 0..n)).chain(segments(n).map(|s| ("part", s)));
                    for (i, (kind, span)) in spans.enumerate() {
                        let r = rows.next().unwrap();
                        assert_eq!(r.len(), 18);
                        assert_eq!(&r[..4], &[mix.id, case, model, kind]);
                        assert_eq!(r[4], span.start.to_string());
                        assert_eq!(r[5], span.len().to_string());
                        assert_eq!(r[6], "0");
                        assert!(r[7..].iter().all(|s| s.parse::<f64>().unwrap().is_finite()));
                        let input = [r[7], r[12], r[13], r[15], r[16]];
                        if model == "air2" {
                            controls.push(input)
                        } else {
                            assert_eq!(input, controls[i]);
                        }
                    }
                }
            }
        }
        assert!(rows.next().is_none());
    }

    #[test]
    fn consecutive_segments_include_the_last_frame_once() {
        let w = RATE * SECONDS;
        for n in [
            RATE,
            w - 9,
            w,
            w + 7,
            w + RATE,
            4 * w + RATE - 1,
            7 * w + RATE + 123,
        ] {
            let mut seen = 0;
            for a in segments(n) {
                assert_eq!(a.start, seen);
                assert!((RATE..w + RATE).contains(&a.len()));
                seen = a.end;
            }
            assert_eq!(seen, n);
        }
    }
    #[test]
    fn delay_and_tail_cancel_for_a_short_clean_low_tone() {
        let n = RATE + 813;
        let raw: Vec<Stereo> = (0..n)
            .map(|i| {
                [
                    0.12 * (i as f32 * 0.037).sin(),
                    0.09 * (i as f32 * 0.062).sin(),
                ]
            })
            .collect();
        for film in [false, true] {
            let out = render(&raw, film);
            assert_eq!(out.len(), n);
            assert_eq!(out, raw);
        }
    }
}
