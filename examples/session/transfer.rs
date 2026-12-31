//! Record the hardware-free sink and the same dry stream in a single buffer.
//! The manual taps make the timing test independent of policy and monitor routing.
use crate::{Result, Rig, Task, ensure, wait_for};
use hifi_curve::{Engine, Profile, Stereo};
use std::fs;

#[path = "../../tests/fixtures/air.rs"]
pub(super) mod probe;

// The impulse/noise transfer test exercises a closed gate. Follow it with
// a separate sustained probe so a silent or missing neural branch fails too.
fn append_probe(src: &mut Vec<Stereo>, rate: usize) {
    src.extend((0..rate * 5 / 4).map(|i| {
        let x = 0.03 * probe::carriers(i, rate);
        let angle = std::f64::consts::TAU * 39000. * i as f64 / rate as f64;
        let pilot = 0.06 * angle.sin() as f32;
        [x + pilot, x - pilot]
    }));
    src.extend(std::iter::repeat_n([0.; 2], rate / 4));
}

fn check_probe(data: &[[f32; 4]], dry: usize, wet: usize, rate: usize) -> Result<()> {
    // Taps start at the first impulse (0.5 s). Use 3.0–3.2 s for integer
    // cycles after the gate settles. Independent clients can start on a
    // different analysis hop, so measure magnitudes here.
    let begin = 5 * rate / 2;
    let len = rate / 5;
    ensure(
        data.len() >= wet.max(dry) + begin + len,
        "truncated Air probe",
    )?;
    let amplitude = |start: usize, ch: usize, hz: f64| {
        let mut a = 0.;
        let mut b = 0.;
        for i in 0..len {
            let x = f64::from(data[start + begin + i][ch]);
            let (s, c) = (std::f64::consts::TAU * hz * i as f64 / rate as f64).sin_cos();
            a += x * s;
            b += x * c;
        }
        2. * a.hypot(b) / len as f64
    };
    let added = |start, ch| {
        (0..6)
            .map(|i| amplitude(start, ch, 14500. + f64::from(i) * 1000.))
            .fold(0., f64::max)
    };
    for c in 0..2 {
        let high = added(wet, c);
        let pilot = amplitude(wet, c, 39000.);
        ensure(
            added(dry, c + 2) < 1e-6 && high > 1e-5,
            "missing Air correction",
        )?;
        ensure((pilot - 0.06).abs() < 1e-5, "lost native 39 kHz pilot")?;
        eprintln!(
            "PASS  channel {} Air peak {high:.7}, native 39 kHz pilot {pilot:.7}",
            c + 1
        );
    }
    Ok(())
}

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

pub(super) fn capture(
    rig: &Rig,
    profile: Profile,
    rate: u32,
    quantum: u32,
    multi: bool,
    src: &[Stereo],
    during: impl FnOnce() -> Result<()>,
) -> Result<Vec<[f32; 4]>> {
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
        let expected = profile.plan_for(rate, multi, rig.film).1;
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
                    && (n["air_model_rate_hz"] != 48000 || n["air_status"]["tracked_streams"] == 1)
                    && (!multi
                        || (n["air_model_rate_hz"] == 48000
                            && n["effective_profile"] == profile.name()))
                    && n["algorithmic_delay_frames"] == expected
                    && n["reported_delay_frames"] == expected
            }))
        })?;
    }
    if profile == Profile::AirOnly && multi && rate == 192000 {
        wait_for("live meter on the limited probe", || {
            let outputs = rig.status()?;
            if play.0.try_wait()?.is_some() {
                return Err(format!("no correction observed {outputs:?}").into());
            }
            Ok(outputs.iter().any(|n| {
                n["air_status"]["activity_percent"]
                    .as_u64()
                    .is_some_and(|p| p > 10)
                    && (if rig.adaptive {
                        n["air_status"]["edge_hz"]
                            .as_u64()
                            .is_some_and(|edge| (12000..=16000).contains(&edge))
                    } else {
                        n["classic_meter"] == true && n["air_status"]["edge_hz"].is_null()
                    })
            }))
        })?;
    }
    during()?;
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
    Ok(data)
}

fn measure(
    rig: &Rig,
    profile: Profile,
    rate: u32,
    quantum: u32,
    eq: Option<&str>,
    multi: bool,
) -> Result<i64> {
    let frames = rate as usize;
    let mut src = stimulus(frames);
    let probe = multi && profile == Profile::AirOnly && rate == 192000;
    if probe {
        append_probe(&mut src, frames);
    }
    let data = capture(rig, profile, rate, quantum, multi, &src, || Ok(()))?;
    let first = |ch: usize| data.iter().position(|f| f[ch].abs() > 0.05);
    let dry = first(2).ok_or("missing dry tap")?;
    let wet = first(0).ok_or("missing output tap")?;
    let mut fx = Engine::for_graph(rate, profile, multi);
    #[cfg(feature = "neural")]
    if rig.adaptive {
        fx = if rig.film {
            fx.with_film()
        } else {
            fx.with_adaptive(hifi_curve::adaptive::Network::bundled())
        };
        fx.set_route(hifi_curve::live::Route {
            source_hz: Some(rate),
            device_hz: Some(rate),
            streams: 1,
            ..Default::default()
        });
    }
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
    if probe {
        check_probe(&data, dry, wet, frames)?;
    }
    Ok(lag)
}

pub fn tests(rig: &Rig, full: bool, multi: bool) -> Result<()> {
    let mut cases = vec![(48000u32, 256u32)];
    if full {
        cases.extend([
            (48000, 128),
            (48000, 512),
            (44100, 256),
            (96000, 512),
            (192000, 1024),
        ]);
        if multi {
            cases.extend([(88200, 512), (176400, 1024)]);
        }
    } else if multi {
        cases.push((192000, 1024));
    }
    println!("profile,rate_hz,quantum,lag_samples,lag_ms,dsp_samples,dry_error_db,output_error_db");
    for (rate, q) in cases {
        // This is a private server in a temporary runtime directory. No user
        // session, desktop metadata or hardware devices are accessible here.
        rig.metadata("clock.force-rate", rate)?;
        rig.metadata("clock.force-quantum", q)?;
        let direct = measure(rig, Profile::Bypass, rate, q, None, false)?;
        for profile in [
            Profile::Eq,
            Profile::AirOnly,
            Profile::EqAir,
            Profile::Game,
            Profile::Balanced,
            Profile::Reference,
            Profile::Air,
        ] {
            if !profile.available()
                || (multi && !matches!(profile, Profile::AirOnly | Profile::EqAir))
            {
                continue;
            }
            let mut controller = rig.run(profile.name(), multi)?;
            let lag = measure(rig, profile, rate, q, None, multi)?;
            controller.stop()?;
            wait_for("filter teardown", || {
                Ok(rig.status()?.iter().all(|n| n["profile"].is_null()))
            })?;
            let dsp = profile.plan_for(rate, multi, rig.film).1 as i64;
            let extra = lag - direct - dsp;
            ensure(
                (0..=i64::from(q)).contains(&extra),
                "graph exceeded one extra quantum",
            )?;
        }
        if !multi && rate == 48000 && q == 256 {
            let weights = Some("1.25,-1,2,0.25,-0.75");
            let mut controller = rig.run_with_eq("game", false, weights)?;
            let lag = measure(rig, Profile::Game, rate, q, weights, false)?;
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

// Unlike the transfer probe, each source exits immediately after its last
// sample. The monitor is on the virtual output only. Never connect a capture
// port to a microphone. A final 77 ms sound is shorter than Film's delay.
pub fn tails(rig: &Rig) -> Result<()> {
    use std::{io::Write, process::Stdio, thread::sleep, time::Duration};

    rig.metadata("clock.force-rate", 48_000)?;
    rig.metadata("clock.force-quantum", 256)?;
    let _filter = rig
        .adaptive
        .then(|| rig.run("air-only", false))
        .transpose()?;
    let path = rig.home.path().join("tails.f32");
    let mut tap = Task(
        rig.cmd("pw-cat")
            .args([
                "-a",
                "-r",
                "--target",
                "0",
                "--rate",
                "48000",
                "--channels",
                "2",
                "--format",
                "f32",
                "-P",
                "{node.name=test.boundary adapter.auto-port-config={mode=dsp position=preserve}}",
                "-n",
                "192000",
                "-",
            ])
            .stdout(fs::File::create(&path)?)
            .spawn()?,
    );
    rig.ports("test.boundary:input_FR")?;
    for ch in ["FL", "FR"] {
        rig.link(
            &format!("fixture.main:monitor_{ch}"),
            &format!("test.boundary:input_{ch}"),
        )?;
    }
    let lengths = [24_000_usize, 27_381, 3_690];
    for (index, len) in lengths.into_iter().enumerate() {
        sleep(Duration::from_millis(350));
        let samples: Vec<_> = (0..len)
            .flat_map(|t| {
                let mut sample = [0f32; 2];
                sample[index % 2] = if t % 48 < 24 { 0.04 } else { -0.04 };
                sample.into_iter().flat_map(f32::to_le_bytes)
            })
            .collect();
        let mut player = Task(
            rig.cmd("pw-play")
                .args(["--raw", "--rate=48000", "--channels=2", "--format=f32", "-"])
                .stdin(Stdio::piped())
                .spawn()?,
        );
        player
            .0
            .stdin
            .take()
            .ok_or("missing input")?
            .write_all(&samples)?;
        wait_for("client drain", || Ok(player.0.try_wait()?.is_some()))?;
        ensure(player.0.wait()?.success(), "client failed to drain")?;
    }
    wait_for("tail capture", || Ok(tap.0.try_wait()?.is_some()))?;
    let status = tap.0.wait()?;
    let samples = fs::read(path)?;
    // pw-cat can exit 1 on reaching its own -n limit. Require a normal
    // exit, every requested frame and the exact sequence on both channels.
    ensure(matches!(status.code(), Some(0 | 1)), "tail capture aborted")?;
    ensure(samples.len() == 192_000 * 8, "truncated recording")?;
    let mut observed = Vec::new();
    let mut last = None;
    for sample in samples.as_chunks::<4>().0.as_chunks::<2>().0 {
        let pair = [0, 1].map(|i| f32::from_le_bytes(sample[i]).abs() > 0.02);
        let channel = match pair {
            [false, false] => None,
            [true, false] => Some(0),
            [false, true] => Some(1),
            _ => return Err("overlapping streams on isolated output".into()),
        };
        if let Some(c) = channel {
            if last != channel {
                observed.push((c, 0usize));
            }
            observed.last_mut().unwrap().1 += 1;
        }
        last = channel;
    }
    println!("Separated channel runs {observed:?}");
    ensure(
        observed == [(0, lengths[0]), (1, lengths[1]), (0, lengths[2])],
        "an old tail, missing frames or a channel swap crossed a stream boundary",
    )
}
