//! Record the hardware-free sink and the same dry stream in a single buffer.
//! The manual taps make the timing test independent of policy and monitor routing.
use crate::{Result, Rig, Task, ensure, wait_for};
use hifi_curve::{Engine, Profile, Stereo};
use std::fs;

fn stimulus(rate: usize) -> Vec<Stereo> {
    let mut x = vec![[0.; 2]; rate * 2];
    let mut seed = 781182419u32;
    for (i, frame) in x[rate / 2..rate * 3 / 2].iter_mut().enumerate() {
        let level = if i % 2371 < 45 { 1.08 } else { 0.14 };
        for value in frame {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            *value = (seed as i32 as f64 / 2147483648. * level) as f32;
        }
    }
    x[rate / 2] = [0.25, -0.125];
    x
}

fn measure(rig: &Rig, profile: Profile, rate: u32, quantum: u32, eq: Option<&str>) -> Result<i64> {
    let frames = rate as usize;
    let src = stimulus(frames);
    let wave = rig.home.path().join("stimulus.pcm");
    let output = rig.home.path().join("stereo-taps.pcm");
    fs::write(
        &wave,
        src.iter()
            .flatten()
            .flat_map(|x| x.to_le_bytes())
            .collect::<Vec<_>>(),
    )?;
    let done = rig.home.path().join("finish-capture");
    if done.exists() {
        fs::remove_file(&done)?;
    }
    let client = |kind: &str| -> Result<Task> {
        Ok(Task(
            rig.cmd(std::env::current_exe()?)
                .args([kind, &rate.to_string(), &quantum.to_string()])
                .spawn()?,
        ))
    };
    let mut rec = client("capture")?;
    let mut play = client("play")?;
    rig.ports("test.taps:input_RR")?;
    rig.ports("test.input:output_FR")?;
    let inputs = rig.output("pw-link", &["-i"])?;
    let sink = if profile == Profile::Bypass {
        "fixture.main"
    } else {
        inputs
            .lines()
            .find_map(|p| {
                p.trim()
                    .strip_suffix(":playback_FL")
                    .filter(|name| name.starts_with("hifi-curve.in."))
            })
            .ok_or("missing filter ports")?
    };
    for ch in ["FL", "FR"] {
        rig.link(
            &format!("fixture.main:monitor_{ch}"),
            &format!("test.taps:input_{ch}"),
        )?;
    }
    for (ch, rear) in [("FL", "RL"), ("FR", "RR")] {
        rig.link(
            &format!("test.input:output_{ch}"),
            &format!("{sink}:playback_{ch}"),
        )?;
        rig.link(
            &format!("test.input:output_{ch}"),
            &format!("test.taps:input_{rear}"),
        )?;
    }
    if profile != Profile::Bypass {
        let expected = profile.delay_frames(rate);
        wait_for("reported delay and graph sampling rate", || {
            let outputs = rig.status()?;
            if play.0.try_wait()?.is_some() {
                return Err(
                    format!("missing {expected} frame delay at {rate} Hz: {outputs:?}").into(),
                );
            }
            Ok(outputs.iter().any(|n| {
                n["running"] == true
                    && n["profile"] == profile.name()
                    && n["filter_rate_hz"] == rate
                    && n["algorithmic_delay_frames"] == expected
                    && n["reported_delay_frames"] == expected
            }))
        })?;
    }
    wait_for("timing stimulus", || Ok(play.0.try_wait()?.is_some()))?;
    ensure(play.0.wait()?.success(), "test source failed")?;
    fs::write(done, [])?;
    wait_for("capture exit", || Ok(rec.0.try_wait()?.is_some()))?;
    ensure(rec.0.wait()?.success(), "recording failed")?;
    let raw = fs::read(output)?;
    let data: Vec<[f32; 4]> = raw
        .as_chunks::<16>()
        .0
        .iter()
        .map(|r| {
            std::array::from_fn(|k| {
                let offset = 4 * k;
                f32::from_le_bytes(r[offset..offset + 4].try_into().unwrap())
            })
        })
        .collect();
    let first = |ch: usize| data.iter().position(|f| f[ch].abs() > 0.05);
    let dry = first(2).ok_or("missing dry tap")?;
    let wet = first(0).ok_or("missing output tap")?;
    let mut fx = Engine::new(rate, profile);
    if let Some(weights) = eq {
        fx = fx.with_eq(hifi_curve::eq::parse(weights)?);
    }
    let expected: Vec<_> = src.iter().map(|x| fx.process(*x)).collect();
    let lag = wet as i64 - dry as i64;
    ensure(data.len() >= dry.max(wet) + frames, "truncated taps")?;
    let mut err = [0.; 2];
    let mut energy = [0.; 2];
    for i in 0..frames {
        for c in 0..2 {
            let v = [
                src[frames / 2 + i][c],
                expected[frames / 2 + i + fx.latency()][c],
            ];
            let captured = [data[dry + i][c + 2], data[wet + i][c]];
            for k in 0..2 {
                err[k] += (f64::from(v[k]) - f64::from(captured[k])).powi(2);
                energy[k] += f64::from(v[k]).powi(2);
            }
        }
    }
    let db = |k: usize| 10. * (err[k] / energy[k]).max(1e-15).log10();
    println!(
        "{},{rate},{quantum},{lag},{:.4},{},{:.2},{:.2}",
        profile.name(),
        lag as f64 * 1000. / rate as f64,
        fx.latency(),
        db(0),
        db(1)
    );
    ensure(
        db(0) < -95. && db(1) < -65.,
        "waveform does not match Rust reference",
    )?;
    Ok(lag)
}

pub fn tests(rig: &Rig, full: bool) -> Result<()> {
    let mut cases = vec![(48000u32, 256u32)];
    if full {
        cases.extend([
            (48000, 128),
            (48000, 512),
            (44100, 256),
            (96000, 512),
            (192000, 1024),
        ]);
    }
    println!("profile,rate_hz,quantum,lag_samples,lag_ms,dsp_samples,dry_error_db,output_error_db");
    for (rate, q) in cases {
        // This is a private server in a temporary runtime directory. No user
        // session, desktop metadata or hardware devices are accessible here.
        rig.metadata("clock.force-rate", rate)?;
        rig.metadata("clock.force-quantum", q)?;
        let direct = measure(rig, Profile::Bypass, rate, q, None)?;
        for profile in [
            Profile::Eq,
            Profile::AirOnly,
            Profile::EqAir,
            Profile::Game,
            Profile::Balanced,
            Profile::Reference,
            Profile::Air,
        ] {
            if !profile.available() {
                continue;
            }
            let mut controller = rig.run(profile.name(), false)?;
            let lag = measure(rig, profile, rate, q, None)?;
            controller.stop()?;
            wait_for("filter teardown", || {
                Ok(rig.status()?.iter().all(|n| n["profile"].is_null()))
            })?;
            let dsp = Engine::new(rate, profile).latency() as i64;
            let extra = lag - direct - dsp;
            ensure(
                (0..=i64::from(q)).contains(&extra),
                "graph exceeded one extra quantum",
            )?;
        }
        if rate == 48000 && q == 256 {
            let weights = Some("1.25,-1,2,0.25,-0.75");
            let mut controller = rig.run_with_eq("game", false, weights)?;
            let lag = measure(rig, Profile::Game, rate, q, weights)?;
            controller.stop()?;
            wait_for("EQ teardown", || {
                Ok(rig.status()?.iter().all(|n| n["profile"].is_null()))
            })?;
            ensure(
                (0..=i64::from(q)).contains(&(lag - direct)),
                "custom EQ exceeded the buffer budget",
            )?;
            eprintln!("PASS  custom Game EQ matched the standalone engine");
        }
    }
    Ok(())
}
