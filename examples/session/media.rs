//! Check a real media player. On physical removal the browser owns the
//! decision to pause. A settings change alone must never make it pause.
use crate::{Result, Rig, ensure, wait_for};
use serde_json::Value;
use std::{fs, thread::sleep, time::Duration};

pub fn run() -> Result<()> {
    for (codec, clip) in [("aac", "clip.mp4"), ("libopus", "clip.webm")] {
        let direct = play(codec, clip, false)?;
        let filtered = play(codec, clip, true)?;
        ensure(
            direct == filtered,
            "unplug behavior differs from the direct path",
        )?;
        println!(
            "PASS  HTML media ({codec}) kept playing across three switches, three stops and three reattachments. After unplug, both paths {}",
            if direct { "continued" } else { "paused" }
        );
    }
    Ok(())
}

fn play(codec: &str, clip: &str, enabled: bool) -> Result<bool> {
    let rig = Rig::new()?;
    fs::write(
        rig.home.path().join("clip.pcm"),
        include_bytes!("../../control/assets/minifunk.pcm"),
    )?;
    rig.output(
        "ffmpeg",
        &[
            "-nostdin", "-v", "error", "-f", "s16le", "-ar", "48000", "-ac", "2", "-i", "clip.pcm",
            "-c:a", codec, "-b:a", "96k", clip,
        ],
    )?;
    let mut engine = if enabled {
        Some(rig.run("eq-air", false)?)
    } else {
        None
    };
    let _browser = rig.web_page(&format!(
        r#"<!doctype html><meta charset="utf-8"><video autoplay loop src="{clip}"></video>"#
    ))?;
    let active = |n: &Value, filtered: bool| {
        n["running"] == true
            && if filtered {
                n["filter_linked"] == true
                    && n["streams_into_filter"] == 1
                    && n["direct_streams"] == 0
            } else {
                n["profile"].is_null() && n["direct_streams"] == 1
            }
    };
    wait_for("HTML media on the original output", || {
        Ok(rig.status()?.iter().any(|n| active(n, enabled)))
    })?;
    let current = rig
        .status()?
        .iter()
        .find(|n| active(n, enabled))
        .and_then(|n| n["id"].as_u64())
        .ok_or("no initial HTML output")?;
    rig.add_sink("fixture.movie", 800, "FL FR")?;
    let mut other = None;
    wait_for("new movie output", || {
        other = rig
            .status()?
            .iter()
            .find(|n| n["id"] != current && (!enabled || n["profile"] == "eq-air"))
            .and_then(|n| n["id"].as_u64());
        Ok(other.is_some())
    })?;
    let other = other.ok_or("missing second HTML output")?;
    let playing_on = |id: u64, filtered: bool| -> Result<bool> {
        Ok(rig
            .status()?
            .iter()
            .any(|n| n["id"] == id && active(n, filtered)))
    };
    for id in [other, current, other] {
        rig.output("wpctl", &["set-default", &id.to_string()])?;
        wait_for("HTML playback after changing devices", || {
            playing_on(id, enabled)
        })?;
    }
    if let Some(ref mut engine) = engine {
        for next in ["eq", "air-only", "eq-air"] {
            wait_for("HTML media in filter", || playing_on(other, true))?;
            sleep(Duration::from_millis(350));
            engine.stop()?;
            wait_for("HTML media on direct output", || playing_on(other, false))?;
            sleep(Duration::from_millis(430));
            ensure(
                playing_on(other, false)?,
                "browser paused after filter removal",
            )?;
            *engine = rig.run(next, false)?;
        }
        wait_for("HTML media after reattachment", || playing_on(other, true))?;
    }
    sleep(Duration::from_millis(350));
    ensure(playing_on(other, enabled)?, "browser paused before unplug")?;
    rig.output("pw-cli", &["destroy", &other.to_string()])?;
    wait_for("original output after unplug", || {
        Ok(rig.default()? == "fixture.main")
    })?;
    sleep(Duration::from_millis(1200));
    let continued = playing_on(current, enabled)?;
    let _fresh = rig.game("pipewire")?;
    wait_for("next playback after unplug", || {
        Ok(rig.status()?.iter().any(|n| {
            n["id"] == current
                && n["running"] == true
                && if enabled {
                    n["filter_linked"] == true
                } else {
                    n["direct_streams"].as_u64().unwrap_or(0) > 0
                }
        }))
    })?;
    if let Some(ref mut engine) = engine {
        engine.stop()?;
    }
    Ok(continued)
}
