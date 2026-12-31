//! Verify pinned recordings before generating seekable, gapless codec pairs.
use air_training::{CASES, SECONDS, Track, pcm, tracks};
use rayon::prelude::*;
use sha2::{Digest, Sha256};
use std::{env, fs, path::Path, process::Command};
const ROOT: &str = "https://raw.githubusercontent.com/SoundSafari/CC0-1.0-Music/655388f987eacf6d08d73080fcc3e727f267bfde";
fn transcode(src: &Path, raw: bool, options: &[&str], out: &Path) {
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
        &SECONDS.to_string(),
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
fn prepare(root: &Path, track: &Track, download: bool, recipe: &str) {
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
    let base = pcm(root, id, "clean");
    let dir = base.parent().unwrap();
    fs::create_dir_all(dir).unwrap();
    let marker = dir.join("complete");
    let stamp = format!("{} {recipe}", track.sha);
    if fs::read_to_string(&marker).ok().as_deref() == Some(&stamp)
        && CASES.iter().all(|case| {
            fs::metadata(pcm(root, id, case))
                .is_ok_and(|m| m.len() >= 48000 * 8 && m.len().is_multiple_of(8))
        })
    {
        return;
    }
    if marker.exists() {
        fs::remove_file(&marker).unwrap();
    }
    let decode = ["-ar", "48000", "-ac", "2", "-f", "f32le"];
    transcode(&raw, false, &decode, &base);
    let count = fs::metadata(&base).unwrap().len() / 8;
    assert!(count >= 48000 * 4, "unexpectedly short source {id}");
    for &name in &CASES[1..] {
        let (codec, format, rate, input) = match name {
            "aac96opus64" => ("libopus", "opus", "64", "aac96"),
            "mp364aac128" => ("aac", "m4a", "128", "mp364"),
            "vorbis" => ("libvorbis", "ogg", "80", "clean"),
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
        );
        transcode(&enc, false, &decode, &target);
        fs::remove_file(enc).unwrap();
        let frames = fs::metadata(&target).unwrap().len() / 8;
        assert!(
            frames.abs_diff(count) <= 4096,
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
        matches!(args.len(), 3 | 4),
        "prepare MANIFEST WORKDIR [--download]"
    );
    let root = Path::new(&args[2]);
    fs::create_dir_all(root.join("raw")).unwrap();
    let tracks = tracks(Path::new(&args[1]));
    let download = args.get(3).is_some_and(|s| s == "--download");
    assert!(args.len() == 3 || download);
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
    let recipe = format!("{:x}", key.finalize());
    tracks
        .par_iter()
        .for_each(|track| prepare(root, track, download, &recipe));
}
