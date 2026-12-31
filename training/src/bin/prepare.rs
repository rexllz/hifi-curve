//! Verify pinned recordings before generating seekable, gapless codec pairs.
use air_training::{CASES, EXTENDED_SECONDS, EXTRA, RATE, SECONDS, Track, pcm, tracks, variants};
use rayon::prelude::*;
use sha2::{Digest, Sha256};
use std::{env, fs, path::Path, process::Command};
const ROOT: &str = "https://raw.githubusercontent.com/SoundSafari/CC0-1.0-Music/655388f987eacf6d08d73080fcc3e727f267bfde";

// A WAV suffix alone cannot rule out a lossy codec. Keep the reference
// formats narrow, including on a rerun with a populated pair cache.
fn reference_format(fields: &str) -> bool {
    let field = |name: &str| {
        fields.lines().find_map(|line| {
            let (key, value) = line.split_once('=')?;
            (key == name).then_some(value)
        })
    };
    let codec = field("codec_name").unwrap_or_default();
    let linear_pcm = codec
        .strip_prefix("pcm_")
        .and_then(|v| v.strip_suffix("le").or_else(|| v.strip_suffix("be")))
        .is_some_and(|v| matches!(v, "s16" | "s24" | "s32" | "s64" | "f32" | "f64"));
    (codec == "flac" || linear_pcm)
        && matches!(field("channels"), Some("1" | "2"))
        && field("sample_rate")
            .and_then(|v| v.parse::<u32>().ok())
            .is_some_and(|v| v >= 44100)
}

fn check_reference(raw: &Path, id: &str) {
    let probe = Command::new("ffprobe")
        .args([
            "-v",
            "error",
            "-protocol_whitelist",
            "file",
            "-select_streams",
            "a:0",
            "-show_entries",
            "stream=codec_name,sample_rate,channels",
            "-of",
            "default=noprint_wrappers=1",
            "-i",
        ])
        .arg(raw)
        .output()
        .expect("ffprobe required");
    assert!(
        probe.status.success() && reference_format(&String::from_utf8_lossy(&probe.stdout)),
        "reference {id} needs mono or stereo linear PCM or FLAC at 44.1 kHz or more"
    );
}

// Container padding can change the final packet length.
const MAX_FRAME_DIFFERENCE: u64 = 4096;

// Short percussion and effects belong only in the external audit set.
fn minimum_frames(split: &str) -> u64 {
    RATE as u64 * if split == "audit" { 2 } else { 4 }
}

fn transcode(src: &Path, raw: bool, options: &[&str], out: &Path, seconds: usize) {
    let mut cmd = Command::new("ffmpeg");
    cmd.args([
        "-hide_banner",
        "-nostdin",
        "-v",
        "error",
        "-threads",
        "1",
        "-filter_threads",
        "1",
        "-y",
        "-protocol_whitelist",
        "file",
    ]);
    if raw {
        cmd.args(["-f", "f32le", "-ac", "2", "-ar", "48000"]);
    }
    cmd.arg("-i").arg(src).args([
        "-t",
        &seconds.to_string(),
        "-map",
        "0:a:0",
        "-map_metadata",
        "-1",
        "-vn",
        "-threads",
        "1",
    ]);
    cmd.args(options).arg(out);
    assert!(
        cmd.status().expect("FFmpeg required").success(),
        "codec failure at {out:?}"
    );
}
fn prepare(root: &Path, track: &Track, download: bool, recipe: &str, seconds: usize, varied: bool) {
    let id = &track.id;
    let raw = root.join("raw").join(id);
    let digest = |p: &Path| format!("{:x}", Sha256::digest(fs::read(p).unwrap()));
    if !raw.is_file() && download {
        let part = raw.with_extension("part");
        let ok = Command::new("curl")
            .args([
                "-q",
                "-fsSL",
                "--proto",
                "=https",
                "--max-filesize",
                "26000000",
                "--max-time",
                "120",
                "--retry",
                "2",
                "-o",
            ])
            .arg(&part)
            .arg(format!("{ROOT}/{}", track.path))
            .status()
            .unwrap();
        assert!(
            ok.success() && digest(&part) == track.sha,
            "download or checksum failed for {id}"
        );
        fs::rename(part, &raw).unwrap();
    }
    assert_eq!(digest(&raw), track.sha, "missing or changed recording {id}");
    check_reference(&raw, id);
    let base = pcm(root, id, "clean");
    let dir = base.parent().unwrap();
    fs::create_dir_all(dir).unwrap();
    let marker = dir.join("complete");
    let mut stamp = format!(
        "{} {:x}",
        track.sha,
        Sha256::digest(format!("{recipe}/{seconds}"))
    );
    if varied {
        stamp.push_str(" varied");
    }
    let minimum = minimum_frames(&track.split);
    let frames = fs::metadata(&base).map_or(0, |m| m.len() / 8);
    if frames >= minimum
        && frames <= seconds as u64 * RATE as u64
        && fs::read_to_string(&marker).ok().as_deref() == Some(&stamp)
        && variants(varied).all(|case| {
            fs::metadata(pcm(root, id, case)).is_ok_and(|m| {
                m.len().is_multiple_of(8) && (m.len() / 8).abs_diff(frames) <= MAX_FRAME_DIFFERENCE
            })
        })
    {
        return;
    }
    if marker.exists() {
        fs::remove_file(&marker).unwrap();
    }
    let decode = ["-ar", "48000", "-ac", "2", "-f", "f32le"];
    transcode(&raw, false, &decode, &base, seconds);
    let count = fs::metadata(&base).unwrap().len() / 8;
    assert!(count >= minimum, "unexpectedly short source {id}");
    // Source hashes spread the training cutoffs reproducibly across two
    // ranges. Leave the original dev, test and reserve conditions untouched.
    let rate = |s: &str, start: u32| {
        (start + 100 * (u32::from_str_radix(s, 16).unwrap() % 70)).to_string()
    };
    let low = rate(&track.sha[..4], 15000);
    let high = rate(&track.sha[4..8], 22000);
    for name in variants(varied).skip(1) {
        let (codec, format, rate, input) = match name {
            "aac96opus64" => ("libopus", "opus", "64", "aac96"),
            "mp364aac128" => ("aac", "m4a", "128", "mp364"),
            "vorbis" => ("libvorbis", "ogg", "80", "clean"),
            "lp_lo" => ("pcm_f32le", "wav", low.as_str(), "clean"),
            "lp_hi" => ("pcm_f32le", "wav", high.as_str(), "clean"),
            "lp_aac" => ("aac", "m4a", "112", "lp_hi"),
            "lp8" => ("pcm_f32le", "wav", "16000", "clean"),
            "lp11" => ("pcm_f32le", "wav", "22050", "clean"),
            "lp16" => ("pcm_f32le", "wav", "32000", "clean"),
            _ if name.starts_with("mp3") => ("libmp3lame", "mp3", &name[3..], "clean"),
            _ if name.starts_with("aac") => ("aac", "m4a", &name[3..], "clean"),
            _ if name.starts_with("opus") => ("libopus", "opus", &name[4..], "clean"),
            _ => unreachable!(),
        };
        let enc = dir.join(format!("codec.{format}"));
        let target = pcm(root, id, name);
        let bitrate = format!("{rate}k");
        let rate_args = if format == "wav" {
            ["-ar", rate]
        } else {
            ["-b:a", bitrate.as_str()]
        };
        transcode(
            &pcm(root, id, input),
            true,
            &["-c:a", codec, rate_args[0], rate_args[1]],
            &enc,
            seconds,
        );
        transcode(&enc, false, &decode, &target, seconds);
        fs::remove_file(enc).unwrap();
        let frames = fs::metadata(&target).unwrap().len() / 8;
        assert!(
            frames.abs_diff(count) <= MAX_FRAME_DIFFERENCE,
            "length mismatch {id} {name}: {frames} vs {count}"
        );
    }
    fs::write(dir.join("complete.part"), stamp).unwrap();
    fs::rename(dir.join("complete.part"), marker).unwrap();
    println!("{} {id} {count}", track.split);
}
fn main() {
    let args: Vec<_> = env::args().collect();
    assert!(
        args.len() >= 3
            && args[3..]
                .iter()
                .all(|s| matches!(s.as_str(), "--download" | "--extended" | "--varied")),
        "prepare MANIFEST WORKDIR [--download] [--extended] [--varied]"
    );
    let root = Path::new(&args[2]);
    fs::create_dir_all(root.join("raw")).unwrap();
    let tracks = tracks(Path::new(&args[1]));
    let download = args[3..].iter().any(|s| s == "--download");
    let extended = args[3..].iter().any(|s| s == "--extended");
    let varied = args[3..].iter().any(|s| s == "--varied");
    let version = Command::new("ffmpeg")
        .arg("-version")
        .output()
        .expect("FFmpeg required");
    assert!(version.status.success());
    let mut key = Sha256::new();
    key.update(version.stdout);
    key.update(include_bytes!("prepare.rs"));
    key.update(SECONDS.to_string());
    key.update(CASES.join(","));
    key.update(EXTRA.join(","));
    let recipe = format!("{:x}", key.finalize());
    tracks.par_iter().for_each(|track| {
        // Never enlarge the development or evaluation excerpts.
        let seconds = if extended && track.split == "train" {
            EXTENDED_SECONDS
        } else {
            SECONDS
        };
        prepare(
            root,
            track,
            download,
            &recipe,
            seconds,
            varied && track.split == "train",
        )
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn checks_stream_properties_before_decoding() {
        for good in ["pcm_s24be", "pcm_s16le", "pcm_f64be", "flac"] {
            assert!(reference_format(&format!(
                "channels=1\nsample_rate=88200\ncodec_name={good}\n"
            )));
        }
        for bad in ["aac", "opus", "pcm_mulaw", "pcm_alaw", "pcm_badbe", ""] {
            assert!(!reference_format(&format!(
                "codec_name={bad}\nchannels=2\nsample_rate=48000"
            )));
        }
        assert!(!reference_format(
            "codec_name=flac\nsample_rate=44099\nchannels=2"
        ));
        assert!(!reference_format(
            "codec_name=flac\nsample_rate=96000\nchannels=6"
        ));
        assert!(!reference_format("codec_name=flac\nchannels=2"));
    }

    #[test]
    fn short_clips_cannot_enter_train_or_dev() {
        assert_eq!(minimum_frames("audit"), 96000);
        for split in ["train", "dev", "test", "reserve", "unknown"] {
            assert_eq!(minimum_frames(split), 192000);
        }
    }
}
