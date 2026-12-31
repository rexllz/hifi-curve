//! Optional second stage for a long-buffer listening trial. This is the
//! streaming implementation described in model/adaptive/README.md.
//! The original signal has its own delay line. Only the first model's
//! addition ever enters the synthesis transform.
use crate::{
    Stereo,
    adaptive::{Features, Network, TARGETS, mix, probability},
    live::{Report, Route, State},
    neural,
};
use realfft::{ComplexToReal, RealFftPlanner, RealToComplex, num_complex::Complex32 as C};
use std::{
    f32::consts::TAU,
    sync::{Arc, OnceLock},
};

const RATE: usize = 48_000;
const N: usize = 2048;
const H: usize = N / 4;
const K: usize = N / 2 + 1;
const B: usize = 20;
const START: usize = B - TARGETS;
type Power = [f32; B];
type Gains = [f32; TARGETS];
type Frame = [Vec<C>; 2];
fn band(i: usize) -> usize {
    i * RATE / (N * 1000)
}
fn log_power(s: f32) -> f32 {
    (s.max(1e-10).log10() * 10.).clamp(-100., 3.)
}
fn level(s: f32) -> f32 {
    ((log_power(s) + 44.) / 30.).clamp(-1.7, 1.5)
}
fn alpha(ms: f32) -> f32 {
    1. - (-1000. * H as f32 / (RATE as f32 * ms)).exp()
}

#[derive(Default)]
struct History {
    fast: Power,
    slow: Power,
    generated: Power,
    level: f32,
    quiet: u32,
    motion: f32,
}
impl History {
    fn observe(&mut self, x: &Frame, r: &Frame) -> Option<Features> {
        let mut dry = [0.; B];
        let mut added = [0.; B];
        let mut peak = [0f32; B];
        let mut sum = [0.; B];
        let mut side = [0.; B];
        let mut count = [0.; B];
        let mut hi = [0.; B];
        for i in 1..K {
            let b = band(i);
            if b >= B {
                break;
            }
            let p = x[0][i].norm_sqr() + x[1][i].norm_sqr();
            let q = r[0][i].norm_sqr() + r[1][i].norm_sqr();
            dry[b] += p;
            added[b] += q;
            peak[b] = peak[b].max(p);
            sum[b] += p.sqrt();
            side[b] += (x[0][i] - x[1][i]).norm_sqr();
            count[b] += 1.;
            if i * RATE % (N * 1000) >= N * 500 {
                hi[b] += p
            }
        }
        let total = dry.iter().sum::<f32>().max(1e-19);
        if total < 1e-7 {
            self.quiet += 1;
            if self.quiet > 8 {
                *self = Self::default()
            };
            return None;
        }
        self.quiet = 0;
        let initial = self.level == 0.;
        let mut f = [0.; 256];
        let quick = if initial { 1. } else { alpha(65.) };
        let slow = if initial { 1. } else { alpha(490.) };
        neural::smooth(&mut self.level, total, quick);
        for b in 0..B {
            neural::smooth(&mut self.fast[b], dry[b], quick);
            neural::smooth(&mut self.slow[b], dry[b], slow);
            neural::smooth(&mut self.generated[b], added[b], quick);
        }
        let history = self.fast.iter().sum::<f32>().max(1e-19);
        let background = self.slow.iter().sum::<f32>().max(1e-19);
        for b in 0..B {
            let p = dry[b].max(total * 1e-10);
            f[b] = level(dry[b] / total);
            f[B + b] = level(self.fast[b] / history);
            f[2 * B + b] = level(self.slow[b] / background);
            f[3 * B + b] = 2. * peak[b] / p - 1.;
            f[4 * B + b] = 2. * sum[b] * sum[b] / (count[b] * p) - 1.;
            f[5 * B + b] = (side[b] / p - 1.).clamp(-1., 1.);
            f[6 * B + b] = 2. * hi[b] / p - 1.;
            f[7 * B + b] = level(added[b] / total);
            f[8 * B + b] = level(self.generated[b] / history);
            f[9 * B + b] = ((log_power(dry[b] / total) - log_power(self.fast[b] / history)) / 16.)
                .clamp(-2., 2.);
        }
        for (i, s) in [0..4, 4..8, 8..12, 12..16, 16..20].into_iter().enumerate() {
            f[240 + i] = level(dry[s.clone()].iter().sum::<f32>() / total);
            f[245 + i] = level(self.fast[s.clone()].iter().sum::<f32>() / history);
            f[250 + i] = level(added[s].iter().sum::<f32>() / total);
        }
        f[255] = ((total / self.level).log10()).clamp(-2., 2.);
        neural::smooth(&mut self.motion, f[255].abs().min(0.6), alpha(220.));
        if added[START..].iter().sum::<f32>() > total * 1e-10 {
            Some(f)
        } else {
            None
        }
    }
}

// A prediction inspects four more overlapping frames. Once those frames
// arrive, the oldest hop of the centered window is ready for playback.
const SIDE: usize = 4;
pub(crate) const EXTRA: usize = N + SIDE * H;
const QUEUED: usize = SIDE + 1;
const CAP: f32 = 1.5;
const MAX_POWER_FRACTION: f32 = 0.001;
#[derive(Clone)]
struct Evidence {
    local: Features,
    motion: f32,
}

fn supported_features(mut features: Features, signal: &[Option<Evidence>]) -> Features {
    // Reuse the last two history fields. The separate smoothed histories
    // remain available. Pad a missing future edit with the current input and
    // the power floor, including at the very end of a recording.
    for b in 0..B {
        let mut future = 0.;
        let mut addition = 0.;
        let mut total = 0.;
        for offset in 1..=SIDE {
            let w = (SIDE + 1 - offset) as f32;
            if let Some(Some(row)) = signal.get(offset) {
                future += w * row.local[b];
                addition += w * row.local[7 * B + b];
            } else {
                future += w * features[b];
                addition += w * level(0.);
            }
            total += w;
        }
        features[10 * B + b] = (2. * (future / total - features[b])).clamp(-1.5, 1.5);
        features[11 * B + b] = addition / total;
    }
    features
}

struct Window {
    edit: Frame,
    power: f32,
}

impl Window {
    fn shape(&mut self, network: &Network, features: &Features, motion: f32, ceiling: u32) -> bool {
        let predictions = network.predict(features);
        // The frozen study permits amplification only for changing, diffuse
        // donor bands. The model can also remove the whole proposed edit.
        let flat = features[4 * B + 4..4 * B + 8].iter().sum::<f32>() * 0.125 + 0.5;
        let support =
            ((flat - 0.32) / 0.36).clamp(0., 1.) * ((motion - 0.095) / 0.21).clamp(0., 1.);
        let allowed = 1. + (CAP - 1.) * support;
        let gains = std::array::from_fn(|i| {
            let gain = (1. + predictions[i]).clamp(0., allowed);
            let p = probability(predictions[i + TARGETS]);
            // Preserve the confidence penalty's rounding in the offline tool.
            gain * (1. - (1. - p)).max(0.)
        });
        self.apply(gains, ceiling)
    }

    fn apply(&mut self, mut gains: Gains, ceiling: u32) -> bool {
        // The short first-stage window and its sample mix can leave
        // sidebands. A rejected proposal must contribute no samples.
        const FIRST: usize = (START * 1000 * N).div_ceil(RATE);
        let bands = (ceiling as usize / 1000).min(B);
        if bands <= START || gains[..bands - START].iter().all(|&g| g == 0.) {
            return false;
        }
        let end = (bands * 1000 * N).div_ceil(RATE);
        let mut energy = 0.;
        for k in FIRST..end {
            energy += (self.edit[0][k].norm_sqr() + self.edit[1][k].norm_sqr())
                * gains[band(k) - START].powi(2);
        }
        let room = self.power * MAX_POWER_FRACTION;
        if !energy.is_normal() || !room.is_normal() || room <= 0. {
            return false;
        }
        if energy > room {
            let scale = (room / energy).sqrt();
            for gain in &mut gains {
                *gain *= scale;
            }
        }
        for spectrum in &mut self.edit {
            // Clear both real-FFT endpoints and all non-target bins,
            // including bands above a lower device or wireless ceiling.
            spectrum[..FIRST].fill(C::default());
            spectrum[end..].fill(C::default());
            for k in FIRST..end {
                spectrum[k] *= gains[band(k) - START];
            }
        }
        true
    }
}

fn checkpoint() -> Arc<Network> {
    static WEIGHTS: OnceLock<Arc<Network>> = OnceLock::new();
    WEIGHTS
        .get_or_init(|| {
            let bytes = include_bytes!("../model/adaptive/film.f32le");
            Arc::new(Network::decode(bytes).expect("embedded film correction model"))
        })
        .clone()
}

// All spectrum buffers, plans and scratch space are allocated at creation.
// The two rings retain aligned dry samples and the proposed correction.
// A held route skips the transforms and keeps the same dry delay.
pub(crate) struct Film {
    model: Arc<Network>,
    dry: Vec<Stereo>,
    proposal: Vec<Stereo>,
    synthesis: Vec<Stereo>,
    reports: Vec<Report>,
    clock: usize,
    valid: usize,
    skip: usize,
    hold: Option<State>,
    ceiling_hz: u32,
    history: History,
    evidence: Vec<Option<Evidence>>,
    frames: Vec<Window>,
    input: Frame,
    forward: Arc<dyn RealToComplex<f32>>,
    inverse: Arc<dyn ComplexToReal<f32>>,
    window: Vec<f32>,
    scratch: Vec<C>,
    tmp: [Vec<f32>; 2],
    pub(crate) report: Report,
    activity: f32,
    active: bool,
    samples: usize,
    // At the known end of a file, pad both analysis inputs with zeros.
    // An unbounded desktop stream has no end marker.
    length: Option<usize>,
    remaining: Option<usize>,
}

impl Film {
    pub(crate) fn new(frames: Option<usize>) -> Self {
        let mut planner = RealFftPlanner::new();
        let forward = planner.plan_fft_forward(N);
        let inverse = planner.plan_fft_inverse(N);
        let size = forward.get_scratch_len().max(inverse.get_scratch_len());
        let buffer = || std::array::from_fn(|_| forward.make_output_vec());
        Self {
            model: checkpoint(),
            dry: vec![[0.; 2]; EXTRA],
            proposal: vec![[0.; 2]; EXTRA],
            synthesis: vec![[0.; 2]; EXTRA],
            reports: vec![Report::default(); EXTRA],
            clock: 0,
            valid: 0,
            skip: 0,
            hold: Some(State::NoRoute),
            ceiling_hz: 0,
            history: History::default(),
            evidence: vec![None; QUEUED],
            frames: (0..QUEUED)
                .map(|_| Window {
                    edit: buffer(),
                    power: 0.,
                })
                .collect(),
            input: buffer(),
            forward,
            inverse,
            window: (0..N)
                .map(|j| 0.5 - 0.5 * (TAU * j as f32 / N as f32).cos())
                .collect(),
            scratch: vec![C::default(); size],
            tmp: std::array::from_fn(|_| vec![0.; N]),
            report: Report::default(),
            activity: 0.,
            active: false,
            samples: 0,
            length: frames,
            remaining: frames,
        }
    }

    pub(crate) fn reset(&mut self, route: Route) {
        self.remaining = self.length;
        self.clock = 0;
        self.dry.fill([0.; 2]);
        self.change_route(route, false);
    }

    pub(crate) fn change_route(&mut self, route: Route, started: bool) {
        self.synthesis.fill([0.; 2]);
        self.history = History::default();
        self.evidence.fill(None);
        self.valid = 0;
        self.hold = route.hold();
        self.ceiling_hz = route.ceiling_hz();
        self.activity = 0.;
        self.active = false;
        self.samples = 0;
        self.report = Report {
            state: self.hold.unwrap_or(State::Uncertain),
            edge_hz: None,
            ceiling_hz: self.ceiling_hz,
            activity_percent: 0,
        };
        self.reports.fill(self.report);
        // Clear only the edit. Preserve the dry queue, but keep earlier
        // audio in the first stage out of the next prediction.
        self.skip = if started { neural::N } else { 0 };
    }

    fn analyze(&mut self) {
        self.frames.rotate_left(1);
        self.evidence.rotate_left(1);
        let newest = &mut self.frames[SIDE];
        self.evidence[SIDE] = None;
        for (audio, frame) in [
            (&self.dry, &mut self.input),
            (&self.proposal, &mut newest.edit),
        ] {
            for (ch, out) in frame.iter_mut().enumerate() {
                let tmp = &mut self.tmp[ch];
                let left = N.saturating_sub(self.valid);
                tmp[..left].fill(0.);
                for (j, sample) in tmp.iter_mut().enumerate().skip(left) {
                    let i = (self.clock + EXTRA - N + j) % EXTRA;
                    *sample = audio[i][ch] * self.window[j];
                }
                if self
                    .forward
                    .process_with_scratch(tmp, out, &mut self.scratch)
                    .is_err()
                {
                    return;
                }
            }
        }
        self.evidence[SIDE] = self
            .history
            .observe(&self.input, &newest.edit)
            .map(|local| {
                newest.power = 0.;
                for k in 1..K {
                    if band(k) >= B {
                        break;
                    }
                    newest.power += self.input[0][k].norm_sqr() + self.input[1][k].norm_sqr();
                }
                Evidence {
                    local,
                    motion: self.history.motion,
                }
            });
        let Some(center) = &self.evidence[0] else {
            return;
        };
        let features = supported_features(center.local, &self.evidence);
        let oldest = &mut self.frames[0];
        if !oldest.shape(&self.model, &features, center.motion, self.ceiling_hz) {
            return;
        }
        // Commit both sides together. A failed transform leaves all prior
        // overlap and the independently delayed original intact.
        for (spec, tmp) in oldest.edit.iter_mut().zip(&mut self.tmp) {
            if self
                .inverse
                .process_with_scratch(spec, tmp, &mut self.scratch)
                .is_err()
            {
                return;
            }
        }
        // The first valid position can be part way through a window
        // following a start or graph change. Never add pre-roll to it.
        let left = EXTRA - self.valid;
        for j in left..N {
            let output = &mut self.synthesis[(self.clock + j) % EXTRA];
            for (sample, tmp) in output.iter_mut().zip(&self.tmp) {
                *sample += tmp[j] * self.window[j] / (1.5 * N as f32);
            }
        }
    }

    // Report what arrived at the output after the extra delay. A prediction
    // from the first stage alone is never evidence that the edit survived.
    fn observe_output(&mut self, mut delayed: Report, changed: bool) {
        self.active |= changed;
        self.samples += 1;
        if self.samples == neural::HOP {
            self.samples = 0;
            if self.active {
                delayed.state = State::Extending;
            } else if delayed.state == State::Extending {
                delayed.state = State::Uncertain;
            }
            delayed.activity_percent = neural::activity_percent(&mut self.activity, self.active);
            self.report = delayed;
            self.active = false;
        }
    }

    #[cfg(target_os = "linux")]
    pub(crate) fn next_dry(&self) -> Stereo {
        self.dry[self.clock]
    }

    #[inline]
    pub(crate) fn push(
        &mut self,
        mut dry: Stereo,
        mut edit: Stereo,
        input_report: Report,
        residual_only: bool,
    ) -> Stereo {
        if let Some(left) = &mut self.remaining {
            if *left == 0 {
                dry = [0.; 2];
                edit = [0.; 2];
            } else {
                *left -= 1;
            }
        }
        let i = self.clock;
        let delayed = std::mem::replace(&mut self.dry[i], dry);
        let delta = std::mem::take(&mut self.synthesis[i]);
        self.clock = (i + 1) % EXTRA;
        if self.hold.is_some() || self.skip > 0 {
            self.skip = self.skip.saturating_sub(1);
            return if residual_only { [0.; 2] } else { delayed };
        }
        let report = std::mem::replace(&mut self.reports[i], input_report);
        let y = mix(delayed, delta);
        if self.valid == EXTRA {
            self.observe_output(report, y != delayed);
        }
        self.proposal[i] = edit;
        self.valid = (self.valid + 1).min(EXTRA);
        if self.clock.is_multiple_of(H) {
            self.analyze();
        }
        if residual_only {
            [y[0] - delayed[0], y[1] - delayed[1]]
        } else {
            y
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::adaptive::{INPUT, OUTPUT};

    #[test]
    fn only_complete_allowed_bands_reach_the_inverse_transform() {
        for ceiling in [8000, 14000, 18000, 20000, 96000] {
            let mut frame = Window {
                edit: std::array::from_fn(|_| vec![C::new(1., 1.); K]),
                power: 1e9,
            };
            let mut gains = [1.; TARGETS];
            gains[1] = 0.;
            assert_eq!(frame.apply(gains, ceiling), ceiling > 8000);
            if ceiling <= 8000 {
                continue;
            }
            for spectrum in frame.edit {
                for (i, v) in spectrum.iter().enumerate() {
                    let b = band(i);
                    let allowed = (START..B).contains(&b)
                        && b != START + 1
                        && (b + 1) * 1000 <= ceiling as usize;
                    assert_eq!(v.norm_sqr() > 0., allowed, "ceiling {ceiling}, bin {i}");
                }
            }
        }
    }

    #[test]
    fn rejected_edits_are_exactly_dry_even_with_out_of_band_energy() {
        // An otherwise valid network with every gain output biased to -1
        // rejects every proposed window, whatever its spectral features.
        let mut params = vec![0f32; (INPUT + 1) * OUTPUT];
        params[INPUT * OUTPUT..][..TARGETS].fill(-1.);
        let bytes = params
            .into_iter()
            .flat_map(f32::to_le_bytes)
            .collect::<Vec<_>>();
        let mut film = Film::new(None);
        film.model = Arc::new(Network::decode_linear(&bytes).unwrap());
        film.reset(Route {
            source_hz: Some(48000),
            device_hz: Some(48000),
            streams: 1,
            ..Route::default()
        });
        let input = Report {
            state: State::Extending,
            ceiling_hz: 20000,
            activity_percent: 100,
            ..Report::default()
        };
        let mut saw_evidence = false;
        let dry = [0.07, -0.05];
        for i in 0..EXTRA * 3 {
            let proposal = 0.005 * ((TAU * 0.25 * i as f32).sin() + 0.5);
            let output = film.push(dry, [proposal, -proposal], input, false);
            saw_evidence |= film.evidence[0].is_some();
            assert_eq!(output, if i < EXTRA { [0.; 2] } else { dry });
            assert_ne!(film.report.state, State::Extending);
            assert_eq!(film.report.activity_percent, 0);
        }
        assert!(saw_evidence);
    }
}
