//! Compare the released predictor with a linear control. Only training examples
//! determine the control. See docs/method.md for the two different objectives.
mod paired;
use hifi_curve::neural::*;
use paired::{Example, examples, pcm, tracks};
use std::array::from_fn;

const D: usize = INPUT + 1; // Include a free intercept.
const WIDTH_AUG: usize = D + OUT;

struct Linear([[f64; OUT]; D]);
impl Linear {
    fn fit(data: &[Example]) -> Self {
        // Ridge regression. Standardized features match those of the MLP.
        // Accumulate the lower triangle of X'X and the eight columns of X'Y.
        let mut system = [[0f64; WIDTH_AUG]; D];
        for ex in data {
            let mut row = [1f64; D];
            row[..INPUT].copy_from_slice(&ex.x.map(f64::from));
            for (i, r) in system.iter_mut().enumerate() {
                for (v, x) in r[..=i].iter_mut().zip(row.iter()) {
                    *v += row[i] * x;
                }
                for (v, y) in r[D..].iter_mut().zip(ex.y) {
                    *v += row[i] * f64::from(y);
                }
            }
        }
        for i in 0..INPUT {
            system[i][i] += 1e-5 * data.len() as f64;
            for j in i + 1..D {
                system[i][j] = system[j][i];
            }
        }
        // The ridge penalty makes this system positive definite for any
        // nonempty set. Solve all eight RHS together with the same pivots.
        for i in 0..D {
            let diag = system[i][i];
            assert!(diag.is_finite() && diag > 1e-12);
            for v in &mut system[i][i..] {
                *v /= diag;
            }
            let pivot = system[i];
            for (j, r) in system.iter_mut().enumerate() {
                if i == j {
                    continue;
                }
                let scale = r[i];
                for (v, p) in r[i..].iter_mut().zip(&pivot[i..]) {
                    *v -= scale * p;
                }
            }
        }
        Self(from_fn(|i| system[i][D..].try_into().unwrap()))
    }
}
impl Predictor for Linear {
    fn predict(&self, x: &Features) -> Output {
        let mut y = self.0[INPUT];
        for (row, f) in self.0.iter().zip(x) {
            for (v, weight) in y.iter_mut().zip(row) {
                *v += weight * f64::from(*f);
            }
        }
        y.map(|v| v as f32)
    }
}

fn render(signal: &[Stereo], model: &impl Predictor) -> Vec<Stereo> {
    // Same zero padding, overlap and residual mix as Stream, through the last
    // real sample. The predicted correction is the only change between arms.
    let mut input = signal.to_vec();
    input.resize(signal.len() + N, [0.; 2]);
    let mut out = input.clone();
    let mut proc = Processor::new(model);
    for i in (0..signal.len()).step_by(HOP) {
        proc.process(&input[i..i + N], &mut out[i..i + N]);
    }
    out.truncate(signal.len());
    for (v, x) in out.iter_mut().flatten().zip(signal.iter().flatten()) {
        *v = x + MIX * (*v - x);
    }
    out
}

fn compare(
    id: &str,
    split: &str,
    kind: &str,
    clean: &[Stereo],
    signal: &[Stereo],
    linear: &Linear,
    net: &Model,
) {
    let x = &signal[..signal.len().min(clean.len())];
    let a = render(x, linear);
    let b = render(x, net);
    let mut fft = Stft::default();
    let mut prev = None;
    let (mut before, mut after) = ([0f64; 3], [0f64; 3]);
    let (mut targets, mut spectra) = (0usize, 0usize);
    for i in (0..=x.len() - N).step_by(HOP) {
        let z = fft.analyze(&x[i..i + N]);
        let energy = band_energy(&z);
        let features = features(&z, &energy, &mut prev);
        let original = band_energy(&fft.analyze(&clean[i..i + N]));
        if total(&original) < FLOOR {
            continue;
        }
        if total(&energy) > FLOOR {
            let expected = target(&original, &energy);
            for (error, pred) in before.iter_mut().zip([
                [0.; OUT],
                linear.predict(&features),
                net.predict(&features),
            ]) {
                *error += pred
                    .into_iter()
                    .zip(expected)
                    .map(|(u, v)| 40. * f64::from((u - v).abs()))
                    .sum::<f64>();
            }
            targets += OUT;
        }
        let reference = relative(&original);
        for (error, p) in after.iter_mut().zip([
            energy,
            band_energy(&fft.analyze(&a[i..i + N])),
            band_energy(&fft.analyze(&b[i..i + N])),
        ]) {
            let db = relative(&p);
            *error += (LO..LO + OUT)
                .map(|k| f64::from((reference[k] - db[k]).abs()))
                .sum::<f64>();
        }
        spectra += OUT;
    }
    assert!(targets > 0 && spectra > 0);
    let [zero, affine, mlp] = before.map(|e| e / targets as f64);
    let [dry, control, air] = after.map(|e| e / spectra as f64);
    println!(
        "{split},{id},{kind},{targets},{zero:.7},{affine:.7},{mlp:.7},{spectra},{dry:.7},{control:.7},{air:.7}"
    );
}

fn mix(a: &[Stereo], b: &[Stereo]) -> Vec<Stereo> {
    a.iter()
        .zip(b)
        .map(|(x, y)| from_fn(|c| 0.5 * (x[c] + y[c])))
        .collect()
}

fn main() {
    let model = Model::load();
    let linear = Linear::fit(&examples("train"));
    println!(
        "split,id,input,target_values,zero_mae,linear_mae,model_mae,spectral_values,dry_error,linear_error,air_error"
    );
    let panels: &[&str] = if std::env::args().any(|s| s == "--holdout") {
        &["holdout"]
    } else {
        &["train", "dev", "test", "audit"]
    };
    for &split in panels {
        let ids: Vec<_> = tracks(split).collect();
        for (k, id) in ids.iter().enumerate() {
            let clean = pcm(id, "clean");
            let run =
                |codec: &str| compare(id, split, codec, &clean, &pcm(id, codec), &linear, &model);
            for codec in ["clean", "aac64", "aac96", "aac160"] {
                run(codec);
            }
            if matches!(split, "audit" | "holdout") {
                for codec in ["mp396", "opus64", "opus96", "opus160", "aac96_opus96"] {
                    run(codec);
                }
                let other = pcm(ids[(k + 1) % ids.len()], "clean");
                compare(
                    id,
                    split,
                    "mix",
                    &mix(&clean, &other),
                    &mix(&pcm(id, "aac96"), &other),
                    &linear,
                    &model,
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn intercept_and_linear_signal_are_recovered() {
        let data: Vec<_> = (-20..=20)
            .map(|i| {
                let mut x = [0.; INPUT];
                x[0] = i as f32 / 20.;
                Example {
                    x,
                    y: [0.3 - 0.9 * x[0]; OUT],
                }
            })
            .collect();
        let fit = Linear::fit(&data);
        for ex in &data {
            for (pred, truth) in fit.predict(&ex.x).into_iter().zip(ex.y) {
                assert!((pred - truth).abs() < 5e-5);
            }
        }
    }

    #[test]
    fn offline_renderer_matches_stream_with_partial_final_hop() {
        let x: Vec<_> = (0..N * 30 + 27)
            .map(|i| {
                let t = std::f32::consts::TAU * i as f32 / 48000.;
                // A comb with a sharp low-pass edge exercises the active renderer.
                let l = (30..=74)
                    .step_by(2)
                    .map(|k| 0.01 * ((k as f32 + 0.5) * 200. * t).sin())
                    .sum::<f32>();
                [l, -0.25 * l]
            })
            .collect();
        let mut stream = Stream::default();
        let y: Vec<_> = x
            .iter()
            .copied()
            .chain(std::iter::repeat_n([0.; 2], N))
            .map(|x| stream.push(x))
            .skip(N)
            .collect();
        assert_ne!(x, y);
        assert_eq!(y, render(&x, &Model::load()));
    }
}
