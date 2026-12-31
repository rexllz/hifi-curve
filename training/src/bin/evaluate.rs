//! Render whole tracks with exactly the live overlap, delay and stereo policy.
//! Compare the learned residual *before* EQ and the common overflow guard.
use air_training::{CASES, RATE, Track, alignment, read, tracks};
use hifi_curve::{
    Stereo,
    adaptive::{Network, WIDE, parameter_count},
    live::{Route, State},
    neural::{HOP, N, Stream},
};
use rayon::prelude::*;
use realfft::RealFftPlanner;
use std::{env, f64::consts::TAU, fs, path::Path, sync::Arc};

const LEN: usize = 2048;

fn db(part: f64, total: f64) -> f64 {
    10. * (part / total.max(1e-20)).max(1e-24).log10()
}

fn measure(reference: &[Stereo], dry: &[Stereo], wet: &[Stereo]) -> String {
    let mut before = 0.;
    let mut after = 0.;
    let mut new_overflows = 0;
    let mut peak = 0f32;
    for (&x, &y) in dry.as_flattened().iter().zip(wet.as_flattened()) {
        before += f64::from(x).powi(2);
        after += f64::from(x - y).powi(2);
        new_overflows += usize::from(x.abs() <= 1. && y.abs() > 1.);
        peak = peak.max((x - y).abs());
        assert!(y.is_finite());
    }
    let fft = RealFftPlanner::<f32>::new().plan_fft_forward(LEN);
    let win: [f32; LEN] =
        std::array::from_fn(|i| (0.5 - 0.5 * (TAU * i as f64 / (LEN - 1) as f64).cos()) as f32);
    let mut scratch = fft.make_scratch_vec();
    let mut buf = fft.make_input_vec();
    let mut target = fft.make_output_vec();
    let mut original = fft.make_output_vec();
    let mut rendered = fft.make_output_vec();
    let mut low = [0.; 2];
    let mut high = [[0.; 3]; 2];
    let mut total = 0.;
    for start in (0..=wet.len() - LEN).step_by(LEN / 4) {
        for channel in 0..2 {
            for (audio, spectrum) in [
                (reference, &mut target),
                (dry, &mut original),
                (wet, &mut rendered),
            ] {
                for j in 0..LEN {
                    buf[j] = audio[start + j][channel] * win[j];
                }
                fft.process_with_scratch(&mut buf, spectrum, &mut scratch)
                    .unwrap();
            }
            for k in 1..target.len() {
                let hz = k * RATE / LEN;
                let p = f64::from(target[k].norm_sqr());
                total += p;
                if hz < 8000 {
                    low[0] += f64::from(original[k].norm_sqr());
                    low[1] += f64::from((original[k] - rendered[k]).norm_sqr());
                } else if hz < 20000 {
                    let h = &mut high[usize::from(hz >= 12000)];
                    h[0] += p;
                    h[1] += f64::from(target[k].norm() - original[k].norm()).powi(2);
                    h[2] += f64::from(target[k].norm() - rendered[k].norm()).powi(2);
                }
            }
        }
    }
    let energy = |i: usize| high[0][i] + high[1][i];
    let pct = |err: f64, ref_power: f64| 100. * (err / ref_power.max(1e-20)).sqrt();
    format!(
        "{:.4},{peak:.8},{new_overflows},{:.4},{:.4},{:.5},{:.5},{:.4},{:.5},{:.5}",
        db(after, before),
        db(low[1], low[0]),
        db(energy(0), total),
        pct(energy(1), energy(0)),
        pct(energy(2), energy(0)),
        db(high[1][0], total),
        pct(high[1][1], high[1][0]),
        pct(high[1][2], high[1][0])
    )
}

fn evaluate(
    root: &Path,
    t: &Track,
    model: Option<&Arc<Network>>,
    ahead: bool,
    film: bool,
) -> Vec<String> {
    air_training::pair_key(root, t);
    let clean = read(root, &t.id, "clean");
    let mut rows = Vec::new();
    for &case in CASES {
        let damaged = read(root, &t.id, case);
        let (lag, corr) = alignment(&clean, &damaged);
        let size = damaged.len().min(clean.len());
        let mut stream = model.map_or_else(Stream::default, |m| {
            if film {
                Stream::film(Some(size))
            } else if ahead {
                Stream::lookahead(m.clone())
            } else {
                Stream::adaptive(m.clone())
            }
        });
        let delay = stream.latency();
        stream.set_route(Route {
            source_hz: Some(48000),
            streams: 1,
            wireless: false,
            device_hz: Some(48000),
            ..Route::default()
        });
        let mut wet = Vec::with_capacity(size);
        let mut active = 0;
        let mut edges = Vec::new();
        // A file's decoded tail may outlast the reference. Keep it for
        // first-stage analysis, then pad the second stage at the common end.
        let input = if film { &damaged[..] } else { &damaged[..size] };
        for (i, x) in input
            .iter()
            .copied()
            .chain(std::iter::repeat_n([0.; 2], delay))
            .take(size + delay)
            .enumerate()
        {
            let v = stream.push(x);
            if i >= delay {
                wet.push(v);
            }
            // Film counts complete output hops. Other renderers report
            // activity while calculating the next output.
            let start = if film { delay } else { delay - N };
            if (start..size + start).contains(&i)
                && (i + 1 - start).is_multiple_of(HOP)
                && let Some(report) = stream.report()
            {
                active += usize::from(report.state == State::Extending);
                if let Some(edge) = report.edge_hz {
                    edges.push(edge);
                }
            }
        }
        edges.sort_unstable();
        let activity = model.map_or(String::new(), |_| {
            format!("{:.2}", 100. * (active * HOP) as f64 / size as f64)
        });
        let edge = edges.get(edges.len() / 2).copied().unwrap_or(0);
        let result = measure(&clean[..size], &damaged[..size], &wet);
        rows.push(format!(
            "{},{},{case},{size},{lag},{corr:.4},{edge},{activity},{result}",
            t.split, t.id
        ));
    }
    rows
}

fn main() {
    let args: Vec<_> = env::args().collect();
    assert!(
        (args.len() == 5
            || (args.len() == 6
                && matches!(args[5].as_str(), "--linear" | "--ahead")
                && !matches!(args[4].as_str(), "bundled" | "classic" | "film")))
            && matches!(args[3].as_str(), "dev" | "test" | "reserve" | "audit"),
        "evaluate MANIFEST WORKDIR SPLIT bundled|classic|film|CHECKPOINT [--linear|--ahead]"
    );
    let manifest = tracks(Path::new(&args[1]));
    let root = Path::new(&args[2]);
    let model = match args[4].as_str() {
        "classic" => None,
        "bundled" | "film" => Some(Network::bundled()),
        file => {
            let bytes = fs::read(file).unwrap();
            let weights = if args.get(5).is_some_and(|s| s == "--linear") {
                Network::decode_linear(&bytes)
            } else if bytes.len() == 4 * parameter_count(WIDE) {
                Network::decode_wide(&bytes)
            } else {
                Network::decode(&bytes)
            };
            Some(Arc::new(weights.unwrap()))
        }
    };
    let ahead = args.get(5).is_some_and(|s| s == "--ahead");
    let items: Vec<_> = manifest.iter().filter(|t| t.split == args[3]).collect();
    assert!(!items.is_empty());
    println!("{}", air_training::CSV_HEADER);
    let rows: Vec<_> = items
        .par_iter()
        .map(|t| evaluate(root, t, model.as_ref(), ahead, args[4] == "film"))
        .collect();
    for row in rows.into_iter().flatten() {
        println!("{row}");
    }
}
