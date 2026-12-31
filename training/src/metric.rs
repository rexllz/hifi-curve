//! Spectral magnitude error and edit measurements used by the offline evaluators.
use crate::RATE;
use hifi_curve::{Stereo, adaptive::Network, live::Route, neural::Stream};
use realfft::RealFftPlanner;
use std::f64::consts::TAU;

const LEN: usize = 2048;

// Preserve the model's state at every window boundary. Use the streaming
// endpoint, including its initial warm-up and one zero-padded drain.
pub fn render(input: &[Stereo], film: bool) -> Vec<Stereo> {
    let mut stream = if film {
        Stream::film(None)
    } else {
        Stream::adaptive(Network::bundled())
    };
    let delay = stream.latency();
    stream.set_route(Route {
        streams: 1,
        device_hz: Some(RATE as u32),
        source_hz: Some(RATE as u32),
        ..Route::default()
    });
    input
        .iter()
        .copied()
        .chain(std::iter::repeat_n([0.; 2], delay))
        .map(|x| stream.push(x))
        .skip(delay)
        .collect()
}

fn db(part: f64, total: f64) -> f64 {
    10. * (part / total.max(1e-20)).max(1e-24).log10()
}

pub fn measure(reference: &[Stereo], dry: &[Stereo], wet: &[Stereo]) -> String {
    assert!(wet.len() >= LEN && dry.len() == wet.len() && reference.len() == wet.len());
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
