//! Evaluate fixed DSP on independent material. See docs/method.md for limitations.
use hifi_curve::{
    Engine, Profile, Stereo,
    neural::{self, HOP, N, Stft, Stream},
    tone::{CENTERS, REFERENCE},
};
use std::{array, f64::consts::TAU, fs};

const RATE: u32 = 48000;
type Bands = [f64; 5];

fn read(id: &str, codec: &str) -> Vec<Stereo> {
    let bytes =
        fs::read(format!("pairs/{id}-{codec}.pcm")).expect("run the prepare example with --audit");
    assert!(bytes.len().is_multiple_of(8));
    let signal: Vec<_> = bytes
        .as_chunks::<8>()
        .0
        .iter()
        .map(|b| {
            [
                f32::from_le_bytes(b[..4].try_into().unwrap()),
                f32::from_le_bytes(b[4..].try_into().unwrap()),
            ]
        })
        .collect();
    assert!(signal.iter().flatten().all(|x| x.is_finite()));
    signal
}

// Independent direct-form filter for the evaluation instrument.
fn filter(x: &[Stereo], hz: f64, db: Option<f64>) -> Vec<Stereo> {
    let w = TAU * hz / RATE as f64;
    let alpha = w.sin() / (2. * if db.is_some() { 1.15 } else { 1.4 });
    let g = 10f64.powf(db.unwrap_or(0.) / 40.);
    let a0 = 1. + alpha / g;
    let a1 = -2. * w.cos();
    let a2 = 1. - alpha / g;
    let b = if db.is_some() {
        [1. + alpha * g, a1, 1. - alpha * g]
    } else {
        [alpha, 0., -alpha]
    };
    let mut s = [[0.; 4]; 2];
    x.iter()
        .map(|frame| {
            array::from_fn(|c| {
                let u = f64::from(frame[c]);
                let [u1, u2, v1, v2] = s[c];
                let v = (b[0] * u + b[1] * u1 + b[2] * u2 - a1 * v1 - a2 * v2) / a0;
                s[c] = [u, u1, v, v1];
                v as f32
            })
        })
        .collect()
}

fn fingerprint(x: &[Stereo]) -> Bands {
    let p = CENTERS.map(|hz| {
        let filtered = filter(x, hz, None);
        filtered
            .iter()
            .flatten()
            .map(|v| f64::from(*v).powi(2))
            .sum::<f64>()
    });
    let sum = p.iter().sum::<f64>().max(1e-20);
    let db = p.map(|v| 10. * (v / sum).max(1e-6).log10());
    let mean = db.iter().sum::<f64>() / 5.;
    db.map(|v| v - mean)
}

fn distance(a: Bands, b: Bands) -> f64 {
    (a.into_iter()
        .zip(b)
        .map(|(x, y)| (x - y).powi(2))
        .sum::<f64>()
        / 5.)
        .sqrt()
}

fn render(x: &[Stereo], p: Profile) -> Vec<Stereo> {
    let mut fx = Engine::new(RATE, p);
    let lag = fx.latency();
    x.iter()
        .copied()
        .chain(std::iter::repeat_n([0.; 2], lag))
        .map(|frame| fx.process(frame))
        .skip(lag)
        .collect()
}

// Keep the historical fixed-voicing baseline independent of Game's defaults.
fn fixed(signal: &[Stereo]) -> Vec<Stereo> {
    let mut tone = Engine::new(RATE, Profile::Game).with_eq(hifi_curve::tone::BASE_DB);
    signal
        .iter()
        .map(|&x| tone.process(x).map(|s| s * 0.56234133))
        .collect()
}

fn tone(id: &str, signal: &[Stereo]) {
    let peak = signal
        .iter()
        .flatten()
        .copied()
        .map(f32::abs)
        .fold(0., f32::max);
    let gain = (0.25 / peak).min(1.);
    let x: Vec<_> = signal.iter().map(|p| p.map(|v| v * gain)).collect();
    let original = fingerprint(&fixed(&x));
    for (label, cut) in [("clean", 0.), ("cut", -3.), ("boost", 3.)] {
        let source = if cut == 0. {
            x.clone()
        } else {
            filter(&x, 2300., Some(cut))
        };
        let baseline = if cut == 0. {
            original
        } else {
            fingerprint(&fixed(&source))
        };
        let adaptive = fingerprint(&render(&source, Profile::Balanced));
        println!(
            "{id},tone,{label},{:.7},{:.7},{:.7},{:.7},,,",
            distance(baseline, REFERENCE),
            distance(adaptive, REFERENCE),
            distance(baseline, original),
            distance(adaptive, original)
        );
    }
}

fn synth(x: &[Stereo], mut fx: Stream) -> (Vec<Stereo>, f64) {
    let y: Vec<_> = x
        .iter()
        .copied()
        .chain(std::iter::repeat_n([0.; 2], N))
        .map(|v| fx.push(v))
        .skip(N)
        .collect();
    let mut residual = 0.;
    let mut input = 0.;
    for (a, b) in x.iter().flatten().zip(y.iter().flatten()) {
        residual += f64::from(*b - *a).powi(2);
        input += f64::from(*a).powi(2);
    }
    (y, 10. * (residual / input.max(1e-20)).max(1e-15).log10())
}

fn air(id: &str, label: &str, source: &[Stereo], clean: &[Stereo]) {
    let x = &source[..source.len().min(clean.len())];
    let (fixed, df) = synth(x, Stream::ungated());
    let (gated, dg) = synth(x, Stream::default());
    let mut fft = Stft::default();
    let mut error = [0.; 3];
    let mut n = 0;
    for i in (0..=x.len() - N).step_by(HOP) {
        let p = neural::band_energy(&fft.analyze(&clean[i..i + N]));
        if neural::total(&p) < neural::FLOOR {
            continue;
        }
        let orig = neural::relative(&p);
        n += neural::OUT;
        for (j, buf) in [x, &fixed[..], &gated[..]].into_iter().enumerate() {
            let db = neural::relative(&neural::band_energy(&fft.analyze(&buf[i..i + N])));
            for k in neural::LO..neural::LO + neural::OUT {
                error[j] += f64::from((db[k] - orig[k]).abs());
            }
        }
    }
    assert!(n > 0, "no active reference windows for {id}");
    let [dry, old, new] = error.map(|v| v / n as f64);
    println!("{id},air,{label},,,{old:.7},{new:.7},{dry:.7},{df:.7},{dg:.7}");
}

fn main() {
    println!(
        "id,layer,input,preference_fixed,preference_adaptive,error_fixed,error_adaptive,error_dry,residual_fixed_db,residual_adaptive_db"
    );
    for line in include_str!("../model/unseen.txt").lines() {
        let id = line.split_whitespace().nth(1).unwrap();
        let clean = read(id, "clean");
        tone(id, &clean);
        air(id, "clean", &clean, &clean);
        for codec in ["aac96", "opus96"] {
            air(id, codec, &read(id, codec), &clean);
        }
    }
}
