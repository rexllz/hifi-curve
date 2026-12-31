//! Secondary measurements for an offline listening-test comparison.
//! A log-band distance is a diagnostic and has no trained quality mapping.
use air_training::RATE;
use hifi_curve::Stereo;
use realfft::RealFftPlanner;
use std::f64::consts::TAU;

const N: usize = 2048;
const GROUPS: usize = 18; // half octaves from 40 Hz with the last cut at 20 kHz
type Power = [f64; GROUPS];

pub fn band_distance(reference: &[Stereo], dry: &[Stereo], wet: &[Stereo]) -> [f64; 2] {
    let len = reference.len();
    assert!(len >= N && len == dry.len() && len == wet.len());
    let fft = RealFftPlanner::<f32>::new().plan_fft_forward(N);
    let win: [_; N] =
        std::array::from_fn(|i| (0.5 - 0.5 * (TAU * i as f64 / (N - 1) as f64).cos()) as f32);
    let bins: Vec<_> = (1..=N / 2)
        .filter_map(|k| {
            let freq = (k * RATE) as f64 / N as f64;
            (40.0..20_000.0)
                .contains(&freq)
                .then(|| (k, (2.0 * (freq / 40.).log2()).floor() as usize))
        })
        .collect();
    let mut buf = fft.make_input_vec();
    let mut scratch = fft.make_scratch_vec();
    let mut spectrum = fft.make_output_vec();
    let mut frames: Vec<[Power; 3]> = Vec::new();
    let mut peak = 0f64;
    for t in (0..=len - N).step_by(N / 4) {
        for c in 0..2 {
            let energies = [reference, dry, wet].map(|x| {
                for i in 0..N {
                    buf[i] = x[t + i][c] * win[i];
                }
                fft.process_with_scratch(&mut buf, &mut spectrum, &mut scratch)
                    .unwrap();
                let mut power = [0.; GROUPS];
                for &(k, g) in &bins {
                    power[g] += f64::from(spectrum[k].norm_sqr());
                }
                power
            });
            peak = peak.max(energies[0].iter().sum::<f64>());
            frames.push(energies);
        }
    }
    let floor = (1e-7 * peak).max(1e-20);
    let mut sums = [0.; 2];
    for [original, before, after] in &frames {
        for (spectrum, sum) in [before, after].into_iter().zip(&mut sums) {
            for (r, p) in original.iter().zip(spectrum) {
                *sum += (10. * ((p + floor) / (r + floor)).log10()).powi(2);
            }
        }
    }
    sums.map(|v| (v / (frames.len() * GROUPS) as f64).sqrt())
}

// Midranks are centered on zero, including ties. A flat measure
// expresses no ranking and cannot be assigned a correlation.
fn midranks(values: &[f64]) -> Vec<f64> {
    assert!(values.iter().all(|v| v.is_finite()));
    values
        .iter()
        .map(|x| {
            values
                .iter()
                .map(|y| {
                    if x > y {
                        0.5
                    } else if x < y {
                        -0.5
                    } else {
                        0.
                    }
                })
                .sum()
        })
        .collect()
}
pub fn spearman(a: &[f64], b: &[f64]) -> Option<f64> {
    assert_eq!(a.len(), b.len());
    let (a, b) = (midranks(a), midranks(b));
    let dot = |x: &[f64], y: &[f64]| x.iter().zip(y).map(|(l, r)| l * r).sum::<f64>();
    let norm = (dot(&a, &a) * dot(&b, &b)).sqrt();
    (norm > 0.).then(|| dot(&a, &b) / norm)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ties_use_midranks_and_flat_lists_are_excluded() {
        let a = [1., 3., 4., 1.];
        assert_eq!(midranks(&a), vec![-1., 0.5, 1.5, -1.]);
        assert_eq!(spearman(&a, &[7., 3., 2., 7.]), Some(-1.));
        assert_eq!(spearman(&a, &[1.; 4]), None);
        assert_eq!(spearman(&[0., 1., 2.], &[0., 2., 1.]), Some(0.5));
    }
    #[test]
    fn silence_channels_and_gain() {
        let x = [[0.; 2]; N];
        assert_eq!(band_distance(&x, &x, &x), [0., 0.]);
        let y: [_; N] = std::array::from_fn(|i| [(i as f32 * 0.301).sin(), 0.]);
        let [a, b] = band_distance(&y, &y, &y.map(|[l, r]| [l * 0.1, r]));
        assert_eq!(a, 0.);
        assert!(b > 1. && b < 20.);
        let flip = y.map(|[l, r]| [r, l]);
        assert_eq!(band_distance(&y, &x, &x), band_distance(&flip, &x, &x));
    }
}
