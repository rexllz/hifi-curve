//! Per-block DSP costs on hot, intersample-peak-prone stereo. Wall time includes
//! preemption. This is an in-process CPU budget test, not a device latency test.
use ebur128::{EbuR128, Mode};
use hifi_curve::{Engine, Profile};
use std::{f32::consts::TAU, hint::black_box, time::Instant};

#[path = "../tests/fixtures/air.rs"]
mod probe;

fn exercise(rate: u32, block: usize, mode: Profile) {
    let multi = mode == Profile::EqAir;
    let mut fx = Engine::for_graph(rate, mode, multi);
    let film = std::env::args().any(|s| s == "--film");
    let adaptive = film || std::env::args().any(|s| s == "--adaptive");
    #[cfg(feature = "neural")]
    if adaptive {
        fx = if film {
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
    let mut seed = 3726183u32;
    let mut noise = || {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        (seed as i32 as f32) * 0.000000000025
    };
    let signal: Vec<_> = (0..rate as usize)
        .map(|i| {
            if multi {
                let x = probe::carriers(i, rate as usize);
                return [0.04 * x, -0.03 * x];
            }
            let t = i as f32 / rate as f32;
            let x = (TAU * 8217. * t).sin() * 0.21
                + (TAU * 10600. * t).sin() * 0.18
                + (TAU * 11403. * t).sin() * 0.15
                + (TAU * 541. * t).sin() * 0.30;
            let l = if i % 4096 < 512 {
                if i % 4 < 2 { 1.05 } else { -1.05 }
            } else {
                x
            };
            [l + noise(), -0.72 * l + noise()]
        })
        .collect();
    let mut meter = EbuR128::new(2, rate, Mode::TRUE_PEAK).unwrap();
    let out: Vec<_> = signal.iter().map(|v| fx.process(*v)).collect();
    if multi {
        // Keep the probe honest if the gate changes. Compare the end of
        // the warm-up with a delay-aligned EQ-only reference outside timing.
        let mut eq = Engine::new(rate, Profile::Eq);
        let mut diff = 0f32;
        for (i, (y, x)) in out[fx.latency()..].iter().zip(&signal).enumerate() {
            let direct = eq.process(*x);
            if i >= signal.len() / 2 {
                diff = diff.max((y[0] - direct[0]).abs());
            }
        }
        assert!(diff > 1e-5, "Air did not trigger at {rate} Hz");
    }
    meter.add_frames_f32(out.as_flattened()).unwrap();
    let dbtp = 20.
        * meter
            .true_peak(0)
            .unwrap()
            .max(meter.true_peak(1).unwrap())
            .log10();
    let count = rate as usize * 60 / block;
    let deadline = 1e9 * block as f64 / rate as f64;
    let mut times = Vec::with_capacity(count);
    // Stress the heaviest EQ control path on every callback. Write from
    // the controller side outside the clock. Time the worker's atomic read,
    // five gain conversions and interrupted ramp along with normal DSP.
    let retune = multi && std::env::args().any(|s| s == "--retune");
    let tuning = retune.then(|| {
        use hifi_curve::live_eq::{Curve, Session};
        let directory = tempfile::tempdir().unwrap();
        let id = Session::fresh();
        let a = Curve::parse(None).unwrap();
        let b = Curve::parse(Some("1.5,-2,2.75,0.25,-1")).unwrap();
        let file = id.create(directory.path(), a).unwrap();
        let writer = id.connect(directory.path()).unwrap();
        let reader = id.connect(directory.path()).unwrap();
        (file, directory, writer, reader, a, b)
    });
    let mut source = 0;
    for j in 0..count {
        if let Some((_, _, writer, _, a, b)) = &tuning {
            let (before, next) = if j % 2 == 0 { (*a, *b) } else { (*b, *a) };
            writer.update(before, next).unwrap();
        }
        let start = Instant::now();
        if let Some((_, _, _, reader, _, _)) = &tuning {
            let gains = reader
                .current()
                .unwrap()
                .manual()
                .unwrap_or(hifi_curve::eq::BASE_DB);
            assert!(fx.retune(gains));
        }
        for _ in 0..block {
            let x = black_box(signal[source]);
            black_box(fx.process(x));
            source += 1;
            if source == signal.len() {
                source = 0;
            }
        }
        times.push(start.elapsed().as_nanos() as u64);
    }
    times.sort_unstable();
    let p99 = times[count * 99 / 100] as f64;
    let p999 = times[count * 999 / 1000] as f64;
    let average = times.iter().sum::<u64>() as f64 / count as f64;
    let missed = times.iter().filter(|t| **t as f64 >= deadline).count();
    println!(
        "{},{rate},{block},{count},{:.3},{:.3},{:.3},{:.3},{:.3},{:.4},{missed},{dbtp:.3}",
        if film && retune {
            "film-retune"
        } else if adaptive && retune {
            "adaptive-retune"
        } else if retune {
            "classic-retune"
        } else if film {
            "film-eq-air"
        } else if adaptive {
            "adaptive-eq-air"
        } else {
            mode.name()
        },
        deadline / 1000.,
        average / 1000.,
        p99 / 1000.,
        p999 / 1000.,
        times[count - 1] as f64 / 1000.,
        100. * average / deadline
    );
}

fn main() {
    println!(
        "profile,rate_hz,block,blocks,budget_us,mean_us,p99_us,p999_us,max_us,mean_budget_pct,late,estimated_output_dbtp"
    );
    if std::env::args().any(|s| matches!(s.as_str(), "--multirate" | "--adaptive" | "--film")) {
        assert!(Profile::EqAir.available(), "Build with --features neural");
        for (rate, block) in [
            (44100, 128),
            (48000, 128),
            (88200, 256),
            (96000, 256),
            (176400, 512),
            (192000, 512),
        ] {
            exercise(rate, block, Profile::EqAir);
        }
        return;
    }
    for profile in [
        Profile::Game,
        Profile::Balanced,
        Profile::Air,
        Profile::Reference,
    ] {
        if profile.available() {
            exercise(48000, 128, profile);
        }
    }
    exercise(44100, 256, Profile::Balanced);
    exercise(96000, 512, Profile::Balanced);
    exercise(192000, 1024, Profile::Balanced);
}
