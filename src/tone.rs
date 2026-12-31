//! A parallel bank with fixed poles and slowly moving, shared stereo gains.
//! Only energy estimates leave the analysis path. Silence clears listening history.
use crate::Stereo;
use std::{array, f64::consts::TAU};

use crate::eq::Q;
pub use crate::eq::{BASE_DB, CENTERS};
// Centered median band energy from seven reference excerpts, measured at Q=1.4.
// A voicing preference. There is no microphone or device calibration here.
pub const REFERENCE: [f64; 5] = [5.497982, 4.984227, -1.438500, -5.149391, -3.894318];
// Each bandpass has unit peak magnitude. The triangle inequality bounds the
// additive adaptive component at every frequency, including between centers.
const MAX_SUM: f64 = 0.070;
const CHUNK_SECONDS: f64 = 0.020;

#[derive(Clone, Copy, Default)]
struct Band {
    b0: f64,
    a1: f64,
    a2: f64,
    s: [[f64; 2]; 2],
}

impl Band {
    fn new(hz: f64, q: f64, rate: u32) -> Self {
        let w = TAU * hz / f64::from(rate);
        let a = w.sin() / (2.0 * q);
        Self {
            b0: a / (1.0 + a),
            a1: -2. * w.cos() / (1.0 + a),
            a2: (1.0 - a) / (1.0 + a),
            ..Self::default()
        }
    }

    #[inline(always)]
    fn run(&mut self, x: [f64; 2]) -> [f64; 2] {
        let mut y = [0.; 2];
        for (k, [s1, s2]) in self.s.iter_mut().enumerate() {
            let b = self.b0 * x[k];
            y[k] = b + *s1;
            *s1 = *s2 - self.a1 * y[k];
            *s2 = -b - self.a2 * y[k];
        }
        y
    }

    fn flush(&mut self) {
        for v in self.s.iter_mut().flatten() {
            if v.abs() < 1e-25 {
                *v = 0.;
            }
        }
    }
}

#[cfg(target_os = "linux")]
struct Transition {
    target: [f64; 5],
    step: [f64; 5],
    left: u32,
}

pub(crate) struct Tone {
    filters: [Band; 5],
    analysis: [Band; 5],
    fixed: [f64; 5],
    #[cfg(target_os = "linux")]
    transition: Option<Transition>,
    adaptive: bool,
    frame: [f64; 5],
    history: [f64; 5],
    active: u32,
    quiet: u32,
    period: u32,
    left: u32,
    gain: [f64; 5],
    slope: [f64; 5],
}

impl Tone {
    pub fn new(rate: u32, adaptive: bool) -> Self {
        let period = (rate as f64 * CHUNK_SECONDS).round() as u32;
        Self {
            filters: array::from_fn(|i| Band::new(CENTERS[i], Q[i], rate)),
            analysis: CENTERS.map(|f| Band::new(f, 1.4, rate)),
            fixed: BASE_DB.map(|db| 10f64.powf(db / 20.) - 1.),
            #[cfg(target_os = "linux")]
            transition: None,
            adaptive,
            frame: [0.; 5],
            history: [0.; 5],
            active: 0,
            quiet: 0,
            period,
            left: period,
            gain: [0.; 5],
            slope: [0.; 5],
        }
    }

    pub(crate) fn set_fixed(&mut self, gains: [f64; 5]) {
        self.fixed = gains.map(|db| 10f64.powf(db / 20.) - 1.);
        #[cfg(target_os = "linux")]
        {
            self.transition = None;
        }
    }

    // Parallel bands have identical filter state for every setting. Moving
    // only the five multipliers is exactly a stereo crossfade between two
    // warm EQs, with a single filter bank and no extra delay.
    #[cfg(target_os = "linux")]
    pub(crate) fn retune(&mut self, gains: [f64; 5]) {
        let target = gains.map(|db| 10f64.powf(db / 20.) - 1.);
        let left = self.period.max(1);
        self.transition = Some(Transition {
            target,
            step: array::from_fn(|i| (target[i] - self.fixed[i]) / f64::from(left)),
            left,
        });
    }

    pub fn reset(&mut self) {
        #[cfg(target_os = "linux")]
        if let Some(change) = self.transition.take() {
            self.fixed = change.target;
        }
        for band in self.filters.iter_mut().chain(&mut self.analysis) {
            band.s = [[0.; 2]; 2];
        }
        self.history.fill(0.);
        self.frame.fill(0.);
        self.active = 0;
        self.quiet = 0;
        self.left = self.period;
        self.gain.fill(0.);
        self.slope.fill(0.);
    }

    #[cfg(target_os = "linux")]
    pub fn set_adaptive(&mut self, value: bool) {
        self.adaptive = value;
    }

    pub fn adjustment(&self) -> [f64; 5] {
        self.gain
    }

    #[inline]
    pub fn process(&mut self, input: Stereo) -> Stereo {
        #[cfg(target_os = "linux")]
        if let Some(change) = &mut self.transition {
            change.left -= 1;
            if change.left == 0 {
                self.fixed = change.target;
                self.transition = None;
            } else {
                for i in 0..5 {
                    self.fixed[i] += change.step[i];
                }
            }
        }
        let x = input.map(f64::from);
        let mut y = x;
        for i in 0..5 {
            let b = self.filters[i].run(x);
            let coeff = self.fixed[i] + self.gain[i];
            y[0] += b[0] * coeff;
            y[1] += b[1] * coeff;
            if self.adaptive {
                let [l, r] = self.analysis[i].run(x);
                self.frame[i] += l * l + r * r;
                self.gain[i] += self.slope[i];
            }
        }
        self.left -= 1;
        if self.left == 0 {
            self.update();
        }
        y.map(|s| s as f32)
    }

    fn update(&mut self) {
        self.left = self.period;
        for band in self.filters.iter_mut().chain(&mut self.analysis) {
            band.flush();
        }
        if !self.adaptive {
            return;
        }
        let energy = std::mem::take(&mut self.frame);
        let sum = energy.iter().sum::<f64>();
        if sum < 2e-9 * f64::from(self.period) {
            self.quiet = self.quiet.saturating_add(1);
            self.slope.fill(0.);
            if self.quiet >= 50 {
                self.history.fill(0.);
                self.active = 0;
                // Ramp home over one analysis period after a sustained pause.
                self.slope = self.gain.map(|g| -g / f64::from(self.period));
            }
            return;
        }
        self.quiet = 0;
        self.active = (self.active + 1).min(100);
        // Normalize before smoothing so a transient cannot set the next scene's EQ.
        let alpha = 1. / f64::from(self.active);
        for (hist, p) in self.history.iter_mut().zip(energy) {
            *hist += alpha * (p / sum - *hist);
        }
        let wanted = if self.active >= 15 {
            target(self.history)
        } else {
            [0.; 5]
        };
        // Interpolate the controls between analysis ticks with a ~1 s time constant.
        for (i, v) in wanted.iter().enumerate() {
            self.slope[i] = (v - self.gain[i]) * CHUNK_SECONDS / f64::from(self.period);
        }
    }
}

fn target(energy: [f64; 5]) -> [f64; 5] {
    let db = energy.map(|v| 10. * v.max(1e-8).log10());
    let top = db.into_iter().fold(f64::NEG_INFINITY, f64::max);
    let weights = db.map(|v| ((v - top + 34.) / 14.).clamp(0., 1.));
    let total = weights.iter().sum::<f64>();
    if total < 2. {
        return [0.; 5];
    }
    let diff: [f64; 5] = array::from_fn(|i| REFERENCE[i] - db[i]);
    let offset = diff.iter().zip(weights).map(|(d, w)| d * w).sum::<f64>() / total;
    let mut gains = array::from_fn(|i| {
        let err = diff[i] - offset;
        // Dead band near the preference, then soft saturation.
        weights[i] * err.signum() * ((err.abs() - 0.5).max(0.) / 6.).tanh() * 0.052
    });
    let norm = gains.iter().map(|v| v.abs()).sum::<f64>();
    if norm > MAX_SUM {
        for g in &mut gains {
            *g *= MAX_SUM / norm;
        }
    }
    gains
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reference_and_narrow_inputs_do_not_drive_the_controls() {
        assert_eq!(target(REFERENCE.map(|v| 10f64.powf(v / 10.))), [0.; 5]);
        assert_eq!(target([1., 0., 0., 0., 0.]), [0.; 5]);
    }

    #[test]
    fn total_correction_is_bounded_and_level_independent() {
        let p = [0.3, 0.001, 0.2, 0.01, 0.3];
        let a = target(p);
        let b = target(p.map(|x| x * 0.1));
        assert!(a.iter().map(|v| v.abs()).sum::<f64>() <= MAX_SUM + 1e-12);
        for (x, y) in a.into_iter().zip(b) {
            assert!((x - y).abs() < 1e-10);
        }
    }
}
