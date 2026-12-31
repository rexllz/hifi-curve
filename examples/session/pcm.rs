//! Declared sample rates on a real resampling link. Each replacement
//! starts before its predecessor stops so the host must hold the model.
use super::{Result, Rig, Task, ensure, wait_for};
use serde_json::Value;
use std::{
    io::{Seek, Write},
    time::{Duration, Instant},
};

fn play(rig: &Rig, rate: u32) -> Result<Task> {
    // One second of broadband bursts at this exact input rate. The
    // conversion and its transition band belong to the isolated server.
    let mut state = 8779_u32;
    let pulse: Vec<_> = (0..rate)
        .flat_map(|i| {
            state ^= state << 13;
            state ^= state >> 17;
            state ^= state << 5;
            let envelope = (-6. * (8. * i as f32 / rate as f32).fract()).exp();
            let sample = (state as i32 as f32 * (5000. / i32::MAX as f32) * envelope) as i16;
            [sample, -sample / 2].into_iter().flat_map(i16::to_ne_bytes)
        })
        .collect();
    let mut file = tempfile::tempfile_in(rig.home.path())?;
    for _ in 0..24 {
        file.write_all(&pulse)?;
    }
    file.rewind()?;
    Ok(Task(
        rig.cmd("pw-play")
            .args([
                "--raw",
                "--rate",
                &rate.to_string(),
                "--channels=2",
                "--format=s16",
                "--media-role=Music",
                "-",
            ])
            .stdin(file)
            .spawn()?,
    ))
}

pub fn run(rig: &Rig, high: bool) -> Result<()> {
    ensure(rig.adaptive, "use --pcm-inputs with --adaptive or --film")?;
    let (clock, quantum) = if high { (192000, 1024) } else { (48000, 256) };
    rig.metadata("clock.force-rate", clock)?;
    rig.metadata("clock.force-quantum", quantum)?;
    let mut filter = rig.run("eq-air", high)?;
    let action = |cmd: &str| -> Result<Value> {
        let output = rig
            .cmd(rig.bin.with_file_name("hifi-control"))
            .arg(cmd)
            .output()?;
        ensure(output.status.success(), "PCM status read failed")?;
        Ok(serde_json::from_slice(&output.stdout)?)
    };
    let mut prior: Option<Task> = None;
    let mut holds = 0;
    let mut additions = 0;
    for hz in [
        8000, 16000, 22050, 24000, 27013, 32000, 44100, 48000, 96000, 16000,
    ] {
        let next = play(rig, hz)?;
        if let Some(mut old) = prior.take() {
            wait_for("paired sources hold Air but retain EQ", || {
                let status = action("status")?;
                let p = &status["playback"];
                let bar = action("bar")?;
                Ok(p["state"] == "mixed"
                    && p["direct_streams"] == 0
                    && p["input_streams"] == 2
                    && p["chain"] == "EQ"
                    && p["adding"] == false
                    && p["addition"].is_null()
                    && bar["class"] == "mixed"
                    && bar["text"] == "EQ"
                    && status["sink"]["stream_pcm"]
                        .as_array()
                        .is_some_and(|a| a.len() == 2))
            })?;
            holds += 1;
            old.stop()?;
        }
        let expected = format!("{} kHz", f64::from(hz) / 1000.);
        let start = Instant::now();
        let mut last = None;
        wait_for("one confirmed resampled stream", || {
            let view = action("status")?;
            let sink = &view["sink"];
            let p = &view["playback"];
            let bar = action("bar")?;
            let tooltip = bar["tooltip"].as_str().unwrap_or_default();
            let pcm = p["pcm"].as_str().unwrap_or_default();
            let ok = sink["air_status"]["source_hz"] == hz
                && sink["rate_hz"] == clock
                && sink["air_status"]["device_hz"] == clock
                && p["input_streams"] == 1
                && p["direct_streams"] == 0
                && p["verified"] == true
                && p["eq"] == true
                && p["delay_confirmed"] == true
                && p["source_rates"] == expected
                && pcm.contains("S16")
                && pcm.contains("2 ch")
                && tooltip.contains(&expected)
                && tooltip.contains(pcm)
                && bar["class"] == p["state"]
                && bar["text"] == p["badge"];
            last = Some((p.clone(), bar["text"].clone()));
            Ok(ok && start.elapsed() >= Duration::from_millis(550))
        })
        .inspect_err(|_| eprintln!("expected {hz} → {clock}, last reading {last:?}"))?;
        let (p, badge) = last.unwrap();
        additions += usize::from(p["addition"].is_string());
        println!(
            "input {hz} Hz, graph {clock} Hz, {badge}, {}, {}",
            p["state"], p["addition"]
        );
        prior = Some(next);
    }
    prior.unwrap().stop()?;
    wait_for("clear PCM and residual after playback", || {
        let view = action("status")?;
        let p = &view["playback"];
        Ok(p["state"] == "idle"
            && p["source_rates"] == ""
            && p["pcm"].is_null()
            && p["addition"].is_null()
            && action("bar")?["text"] == "Idle")
    })?;
    ensure(
        filter.0.try_wait()?.is_none() && additions > 0,
        "no live synthesis observed",
    )?;
    filter.stop()?;
    println!("PASS  real rate conversions, {holds} overlapping stream holds at {clock} Hz");
    Ok(())
}
