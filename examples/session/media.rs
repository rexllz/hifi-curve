//! A real HTML media element can pause when its playing sink disappears.
//! Web Audio alone does not cover this user-visible failure.
use crate::{Result, Rig, ensure, wait_for};
use std::{fs, thread::sleep, time::Duration};

pub fn run() -> Result<()> {
    for (codec, clip) in [("aac", "clip.mp4"), ("libopus", "clip.webm")] {
        let rig = Rig::new()?;
        fs::write(
            rig.home.path().join("clip.pcm"),
            include_bytes!("../../control/assets/minifunk.pcm"),
        )?;
        rig.output(
            "ffmpeg",
            &[
                "-nostdin", "-v", "error", "-f", "s16le", "-ar", "48000", "-ac", "2", "-i",
                "clip.pcm", "-c:a", codec, "-b:a", "96k", clip,
            ],
        )?;
        let mut engine = rig.run("eq-air", false)?;
        let _browser = rig.web_page(&format!(
            r#"<!doctype html><meta charset="utf-8"><video autoplay loop src="{clip}"></video>"#
        ))?;
        let linked = |enabled: bool| -> Result<bool> {
            Ok(rig.status()?.iter().any(|n| {
                n["running"] == true
                    && if enabled {
                        n["filter_linked"] == true && n["streams_into_filter"] == 1
                    } else {
                        n["profile"].is_null() && n["direct_streams"] == 1
                    }
            }))
        };
        for next in [Some("eq"), Some("air-only"), None] {
            wait_for("HTML media in filter", || linked(true))?;
            sleep(Duration::from_millis(350));
            engine.stop()?;
            wait_for("HTML media on direct output", || linked(false))?;
            sleep(Duration::from_millis(430));
            ensure(linked(false)?, "browser paused after filter removal")?;
            if let Some(next) = next {
                engine = rig.run(next, false)?;
            }
        }
        println!(
            "PASS  HTML media ({codec}) kept playing across three stops and two reattachments"
        );
    }
    Ok(())
}
