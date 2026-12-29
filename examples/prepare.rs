//! Prepare aligned reference and codec pairs for an entirely offline experiment.
//! Acquisition is opt-in. The program never reads a microphone or sound server.
use std::{fs, path::Path, process::Command};
const ROOT: &str = "https://raw.githubusercontent.com/SoundSafari/CC0-1.0-Music/655388f987eacf6d08d73080fcc3e727f267bfde";
fn execute(name: &str, args: &[&str]) {
    let s = Command::new(name)
        .args(args)
        .status()
        .expect("cannot execute program");
    assert!(s.success(), "{name} failed, arguments: {args:?}");
}
fn transcode(source: &str, raw: bool, spec: &[&str], outfile: &str) {
    let mut args = vec!["-nostdin", "-loglevel", "error", "-y"];
    if raw {
        args.extend(["-f", "f32le", "-ar", "48000", "-ac", "2"]);
    }
    args.extend(["-i", source, "-map", "0:a:0", "-map_metadata", "-1", "-vn"]);
    args.extend(spec);
    args.push(outfile);
    execute("ffmpeg", &args);
}
fn main() {
    let download = std::env::args().skip(1).any(|s| s == "--download");
    fs::create_dir_all("cc0").unwrap();
    fs::create_dir_all("pairs").unwrap();
    let new_panel = std::env::args().any(|s| s == "--holdout");
    let audit = new_panel || std::env::args().any(|s| s == "--audit");
    let extend = std::env::args().skip(1).any(|s| s == "--extended");
    assert!(!extend || audit, "--extended requires --audit");
    let manifest = if new_panel {
        include_str!("../model/holdout.txt")
    } else if audit {
        include_str!("../model/unseen.txt")
    } else {
        include_str!("../model/sources.txt")
    };
    for row in manifest.lines() {
        let fields: Vec<_> = row.split_whitespace().collect();
        let [part, id, hash, path] = fields[..] else {
            panic!("bad manifest")
        };
        let raw = format!("cc0/{id}.raw");
        if !Path::new(&raw).exists() && download {
            let partial = format!("{raw}.partial");
            execute(
                "curl",
                &[
                    "-q",
                    "--proto",
                    "=https",
                    "--fail",
                    "--silent",
                    "--show-error",
                    "--location",
                    "--retry",
                    "2",
                    "-o",
                    &partial,
                    &format!("{ROOT}/{path}"),
                ],
            );
            let digest = Command::new("sha256sum").arg(&partial).output().unwrap();
            assert!(
                digest.status.success() && digest.stdout.starts_with(hash.as_bytes()),
                "checksum mismatch for {id}"
            );
            fs::rename(partial, &raw).unwrap();
        }
        let check = Command::new("sha256sum").arg(&raw).output().unwrap();
        assert!(
            check.status.success() && check.stdout.starts_with(hash.as_bytes()),
            "missing or modified {raw}. Use --download for missing sources."
        );
        let reference = format!("pairs/{id}-clean.pcm");
        // A fixed prefix per title prevents long clips from dominating a tiny dataset.
        transcode(
            &raw,
            false,
            &["-t", "25", "-ar", "48000", "-ac", "2", "-f", "f32le"],
            &reference,
        );
        println!(
            "{part} {id} {:.3}s",
            fs::metadata(&reference).unwrap().len() as f64 / 384000.
        );
        for (codec, encoder, ext, rate) in [
            ("aac64", "aac", "m4a", "64k"),
            ("aac96", "aac", "m4a", "96k"),
            ("aac160", "aac", "m4a", "160k"),
            ("mp396", "libmp3lame", "mp3", "96k"),
            ("opus96", "libopus", "opus", "96k"),
            ("opus64", "libopus", "opus", "64k"),
            ("opus160", "libopus", "opus", "160k"),
            ("aac96_opus96", "libopus", "opus", "96k"),
        ] {
            if !extend
                && ((audit && !matches!(codec, "aac96" | "opus96"))
                    || matches!(codec, "opus64" | "opus160" | "aac96_opus96"))
            {
                continue;
            }
            if part == "train" && encoder != "aac" {
                continue;
            }
            let file = format!("pairs/{id}-{codec}.{ext}");
            let pcm = format!("pairs/{id}-{codec}.pcm");
            let source = if codec == "aac96_opus96" {
                format!("pairs/{id}-aac96.pcm")
            } else {
                reference.clone()
            };
            transcode(&source, true, &["-c:a", encoder, "-b:a", rate], &file);
            transcode(
                &file,
                false,
                &["-ar", "48000", "-ac", "2", "-f", "f32le"],
                &pcm,
            );
        }
    }
}
