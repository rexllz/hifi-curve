//! Per-block DSP costs on hot, intersample-peak-prone stereo. Wall time includes
//! preemption. This is an in-process CPU budget test, not a device latency test.
use ebur128::{EbuR128, Mode};
use hifi_curve::{Engine, Profile};
use std::{f32::consts::TAU, hint::black_box, time::Instant};

fn exercise(rate: u32, block: usize, mode: Profile) {
    let mut fx = Engine::new(rate, mode);
    let mut seed = 3726183u32;
    let mut noise = || {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        (seed as i32 as f32) * 0.000000000025
    };
    let signal: Vec<_> = (0..rate as usize)
        .map(|i| {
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
    let mut source = 0;
    for _ in 0..count {
        let start = Instant::now();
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
        mode.name(),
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
