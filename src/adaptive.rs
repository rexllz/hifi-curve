//! Causal, stereo-linked bandwidth estimation for the optional Air path.
//! The offline fitter uses the very same analysis code as live playback.
use crate::neural::{BANDS, Energy, Frame, band_energy, total};
use std::{array::from_fn, sync::Arc};

mod render;
pub(crate) use render::Processor;

pub const INPUT: usize = 256;
pub const WIDTH: usize = 320;
/// Larger offline comparison with the same feature and prediction interface.
pub const WIDE: usize = 512;
pub const START: usize = 8;
pub const TARGETS: usize = 12;
pub const OUTPUT: usize = TARGETS * 2;
pub const fn parameter_count(width: usize) -> usize {
    (INPUT + 1) * width + 2 * (width + 1) * width + (width + 1) * OUTPUT
}
pub const PARAMS: usize = parameter_count(WIDTH);
pub const BINS: usize = 110; // 0 to 22 kHz, 200 Hz per bin
pub const PER_BAND: usize = 5;
pub type Features = [f32; INPUT];
pub type Predictions = [f32; OUTPUT];

/// An offline comparison and an optional prediction window use the same
/// eight future 2.5 ms hops. Storage is allocated once at construction.
pub struct Context {
    frames: Vec<Frame>,
    oldest: usize,
}

impl Default for Context {
    fn default() -> Self {
        Self {
            frames: vec![[[Default::default(); crate::neural::BINS]; 2]; Self::HOPS],
            oldest: 0,
        }
    }
}
impl Context {
    pub const HOPS: usize = 8;
    pub const DELAY: usize = Self::HOPS * crate::neural::HOP;

    /// Exchange the next observation for the one now due for synthesis.
    pub fn rotate(&mut self, frame: &mut Frame) -> usize {
        let pos = self.oldest;
        std::mem::swap(&mut self.frames[pos], frame);
        self.oldest = (pos + 1) % Self::HOPS;
        pos
    }
    pub fn apply(&self, features: &mut Features) {
        // Retain the instantaneous bins, historical band contrasts and
        // stereo cues. Blend past and upcoming normalized log power.
        let mut power = [0.; BINS];
        for frame in self.frames[self.oldest..]
            .iter()
            .chain(&self.frames[..self.oldest])
        {
            for (i, bin) in power.iter_mut().enumerate() {
                *bin += frame[0][i].norm_sqr() + frame[1][i].norm_sqr();
            }
        }
        let total = power.iter().sum::<f32>().max(1e-14);
        for (old, new) in features[BINS..2 * BINS].iter_mut().zip(power) {
            *old = 0.25 * *old + 0.75 * bin_feature(new / total);
        }
    }
}

fn bin_feature(p: f32) -> f32 {
    ((p.max(1e-9).log10() + 5.) / 3.).clamp(-1.5, 1.5)
}

/// Spend only available sample headroom on the new signal. The shared
/// scalar leaves the dry stereo frame alone, including a pre-existing peak.
#[inline]
pub(crate) fn mix(dry: crate::Stereo, extra: crate::Stereo) -> crate::Stereo {
    let mut scale = 1f32;
    for (&x, &d) in dry.iter().zip(&extra) {
        if (x + d).abs() > 1. && d != 0. {
            scale = scale.min(((d.signum() - x) / d).max(0.));
        }
    }
    [dry[0] + scale * extra[0], dry[1] + scale * extra[1]]
}

pub fn decibels(power: &Energy) -> Energy {
    let sum = total(power);
    power.map(|p| 10. * (p / sum).max(1e-9).log10())
}

pub struct Observation {
    pub input: Features,
    pub power: Energy,
    pub db: Energy,
    pub smooth_db: Energy,
    pub level: f32,
}

pub struct History {
    pub bins: [f32; BINS],
    fresh: bool,
}
impl Default for History {
    fn default() -> Self {
        Self {
            bins: [0.; BINS],
            fresh: true,
        }
    }
}
impl History {
    pub fn observe(&mut self, z: &Frame) -> Observation {
        let power = band_energy(z);
        let level = total(&power);
        let db = decibels(&power);
        let mut input = [0.; INPUT];
        let mut smooth = [0.; BANDS];
        let mut side = 0.;
        // 60 ms of trailing evidence, updated every 120 samples at 48 kHz.
        let alpha = if self.fresh { 1. } else { 0.040_810_544 };
        self.fresh = false;
        for (i, v) in self.bins.iter_mut().enumerate() {
            let now = z[0][i].norm_sqr() + z[1][i].norm_sqr();
            side += (z[0][i] - z[1][i]).norm_sqr();
            crate::neural::smooth(v, now, alpha);
            smooth[i / PER_BAND] += *v;
            input[i] = bin_feature(now / level);
        }
        let past = total(&smooth);
        for i in 0..BINS {
            input[BINS + i] = bin_feature(self.bins[i] / past);
        }
        let smooth_db = decibels(&smooth);
        for i in 0..BANDS {
            input[BINS * 2 + i] = ((db[i] - smooth_db[i]) / 24.).clamp(-1.5, 1.5);
        }
        for i in 0..TARGETS {
            let b = i + START;
            let bins = &self.bins[b * PER_BAND..(b + 1) * PER_BAND];
            let max = bins.iter().copied().fold(0., f32::max);
            input[2 * BINS + BANDS + i] = 2. * max / smooth[b].max(1e-20) - 1.;
        }
        input[INPUT - 2] = (side / level - 1.).clamp(-1., 1.);
        input[INPUT - 1] = ((level / past).max(1e-6).log10() / 2.).clamp(-1.5, 1.5);
        Observation {
            input,
            power,
            db,
            smooth_db,
            level,
        }
    }
}

// The two heads estimate the clean envelope and the evidence of loss.
// Convert units at the model boundary so training and evaluation agree.
pub fn envelope(raw: f32) -> f32 {
    (raw * 24. - 42.).clamp(-85., -8.)
}
pub fn probability(logit: f32) -> f32 {
    1. / (1. + (-logit.clamp(-24., 24.)).exp())
}

pub struct Network(Box<[f32]>);
impl Network {
    pub fn bundled() -> Arc<Self> {
        static WEIGHTS: std::sync::OnceLock<Arc<Network>> = std::sync::OnceLock::new();
        WEIGHTS
            .get_or_init(|| {
                let checkpoint = include_bytes!("../model/adaptive/large.f32le");
                Arc::new(Self::decode(checkpoint).expect("embedded adaptive Air model"))
            })
            .clone()
    }
    pub fn decode(bytes: &[u8]) -> Result<Self, &'static str> {
        Self::decode_size(bytes, PARAMS)
    }
    /// The wider research checkpoint cannot be mistaken for the bundled model.
    pub fn decode_wide(bytes: &[u8]) -> Result<Self, &'static str> {
        Self::decode_size(bytes, parameter_count(WIDE))
    }
    /// The smaller model is an offline control for the same renderer.
    pub fn decode_linear(bytes: &[u8]) -> Result<Self, &'static str> {
        Self::decode_size(bytes, (INPUT + 1) * OUTPUT)
    }
    fn decode_size(bytes: &[u8], count: usize) -> Result<Self, &'static str> {
        if bytes.len() != count * 4 {
            return Err("Incorrect Air checkpoint size");
        }
        let data: Box<[_]> = bytes
            .as_chunks::<4>()
            .0
            .iter()
            .map(|b| f32::from_le_bytes(*b))
            .collect();
        if data.iter().any(|v| !v.is_finite() || v.abs() > 100.) {
            return Err("Invalid Air coefficient");
        }
        Ok(Self(data))
    }
    pub fn predict(&self, x: &Features) -> Predictions {
        let mut w = &self.0[..];
        if w.len() == PARAMS {
            self.hidden::<WIDTH>(x)
        } else if w.len() == parameter_count(WIDE) {
            self.hidden::<WIDE>(x)
        } else {
            layer(x, &mut w, false)
        }
    }
    fn hidden<const W: usize>(&self, x: &Features) -> Predictions {
        let mut w = &self.0[..];
        let a: [f32; W] = layer(x, &mut w, true);
        let b: [f32; W] = layer(&a, &mut w, true);
        let c: [f32; W] = layer(&b, &mut w, true);
        let y = layer(&c, &mut w, false);
        debug_assert!(w.is_empty());
        y
    }
}

#[inline]
fn layer<const I: usize, const O: usize>(
    input: &[f32; I],
    weights: &mut &[f32],
    hidden: bool,
) -> [f32; O] {
    let (params, next) = weights.split_at((I + 1) * O);
    *weights = next;
    let rows = params.as_chunks::<O>().0;
    let mut y = rows[I];
    for (&x, row) in input.iter().zip(rows) {
        for i in 0..O {
            y[i] += row[i] * x;
        }
    }
    if hidden {
        from_fn(|i| y[i].max(0.05 * y[i]))
    } else {
        y
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::neural::{N, Stft};
    #[test]
    fn only_the_new_signal_spends_headroom() {
        assert_eq!(mix([1., 0.4], [0.2, -0.3]), [1., 0.4]);
        assert_eq!(mix([0.875, -0.125], [0.25, 0.25]), [1., 0.]);
        assert_eq!(mix([-0.875, 0.125], [-0.25, -0.25]), [-1., 0.]);
        assert_eq!(mix([0.75, 0.5], [0.125, -0.125]), [0.875, 0.375]);
    }
    #[test]
    fn invalid_checkpoints_are_rejected() {
        assert!(Network::decode(&[0; 4]).is_err());
        let mut b = vec![0u8; 4 * PARAMS];
        assert_eq!(
            Network::decode(&b).unwrap().predict(&[1.; INPUT]),
            [0.; OUTPUT]
        );
        b[..4].copy_from_slice(&f32::NAN.to_le_bytes());
        assert!(Network::decode(&b).is_err());
    }
    #[test]
    fn finite_features_and_channel_symmetry() {
        let mut fft = Stft::default();
        let mut h = History::default();
        let mut g = History::default();
        let signal: [_; N] =
            from_fn(|i| [(i as f32 * 0.937).sin(), (i as f32 * 1.355).cos() * 0.2]);
        for x in [[[0.; 2]; N], signal, [[0.; 2]; N]] {
            let f = h.observe(&fft.analyze(&x));
            let s = g.observe(&fft.analyze(&x.map(|[a, b]| [b, a])));
            assert_eq!(f.input, s.input);
            assert!(f.input.iter().all(|v| v.is_finite() && v.abs() < 2.));
        }
    }
}
