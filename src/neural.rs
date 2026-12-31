//! Stereo envelope prediction and residual synthesis at 48 kHz.
//! This is synthesis, never a reconstruction guarantee.
use crate::live::{Report, Route, State};
use realfft::{ComplexToReal, RealFftPlanner, RealToComplex, num_complex::Complex32 as C};
use std::{array::from_fn, f32::consts::PI, sync::Arc};

pub const N: usize = 240;
pub const FLOOR: f32 = 0.02 / 16.;
const BAND: usize = N / 48;
pub const HOP: usize = N / 2;

// Stop decaying history well below the feature floors, before recurrent
// multiplications reach subnormal values. Never apply this to the dry path.
#[inline]
pub(crate) fn smooth(value: &mut f32, target: f32, weight: f32) {
    *value += (target - *value) * weight;
    if value.abs() < 1e-30 {
        *value = 0.;
    }
}

/// Approximately 200 ms of recent activity, updated once per model hop.
pub(crate) fn activity_percent(activity: &mut f32, active: bool) -> u8 {
    smooth(activity, u8::from(active) as f32, 0.012_422_2);
    (*activity * 100.).round() as u8
}
pub const BINS: usize = HOP + 1;
pub const BANDS: usize = 22;
pub const LO: usize = 12;
pub const OUT: usize = 8;
pub const INPUT: usize = BANDS * 2 + 2;
pub const WIDTH: usize = 32;
pub const PARAMS: usize = WIDTH * (INPUT + 1) + OUT * (WIDTH + 1);
pub type Stereo = [f32; 2];
pub type Frame = [[C; BINS]; 2];
pub type Energy = [f32; BANDS];
pub type Features = [f32; INPUT];
pub type Output = [f32; OUT];

pub struct Stft {
    win: [f32; N],
    tmp: [[f32; N]; 2],
    scratch: Vec<C>,
    f: Arc<dyn RealToComplex<f32>>,
    i: Arc<dyn ComplexToReal<f32>>,
}
impl Default for Stft {
    fn default() -> Self {
        let mut plan = RealFftPlanner::<f32>::new();
        let (f, i) = (plan.plan_fft_forward(N), plan.plan_fft_inverse(N));
        let scratch = vec![C::default(); f.get_scratch_len().max(i.get_scratch_len())];
        Self {
            win: from_fn(|i| (PI * (i as f32 + 0.5) / N as f32).sin()),
            tmp: [[0.; N]; 2],
            scratch,
            f,
            i,
        }
    }
}
impl Stft {
    pub fn analyze(&mut self, x: &[Stereo]) -> Frame {
        const EMPTY: Frame = [[C::new(0., 0.); BINS]; 2];
        if x.len() != N {
            return EMPTY;
        }
        let mut out = EMPTY;
        for (ch, row) in out.iter_mut().enumerate() {
            for ((t, s), w) in self.tmp[ch].iter_mut().zip(x).zip(&self.win) {
                *t = s[ch] * w;
            }
            if self
                .f
                .process_with_scratch(&mut self.tmp[ch], row, &mut self.scratch)
                .is_err()
            {
                return EMPTY;
            }
        }
        out
    }
    fn add_frame(&mut self, frame: &mut Frame, y: &mut [Stereo]) -> bool {
        for (row, tmp) in frame.iter_mut().zip(&mut self.tmp) {
            row[0].im = 0.;
            row[BINS - 1].im = 0.;
            if self
                .i
                .process_with_scratch(row, tmp, &mut self.scratch)
                .is_err()
            {
                return false;
            }
        }
        for (ch, tmp) in self.tmp.iter().enumerate() {
            for ((out, t), w) in y.iter_mut().zip(tmp).zip(&self.win) {
                out[ch] += *t * w / N as f32;
            }
        }
        true
    }
}
pub fn band_energy(z: &Frame) -> Energy {
    from_fn(|b| {
        (b * BAND..b * BAND + BAND)
            .map(|j| z[0][j].norm_sqr() + z[1][j].norm_sqr())
            .sum()
    })
}
pub fn total(p: &Energy) -> f32 {
    p.iter().sum::<f32>().max(1e-14)
}
pub fn relative(p: &Energy) -> Energy {
    let s = total(p);
    p.map(|v| 10. * (v / s).max(1e-8).log10())
}
pub fn features(z: &Frame, p: &Energy, prev: &mut Option<Energy>) -> Features {
    let level = total(p);
    let db = relative(p);
    let old = prev.unwrap_or(db);
    *prev = Some(db);
    let mut x = [0.; INPUT];
    for i in 0..BANDS {
        x[i] = (db[i] + 40.) / 30.;
        x[i + BANDS] = ((db[i] - old[i]) / 24.).clamp(-1., 1.);
    }
    x[INPUT - 2] = (level.log10() / 4.).clamp(-1.5, 1.5);
    let side: f32 = (0..BANDS * BAND)
        .map(|i| (z[0][i] - z[1][i]).norm_sqr())
        .sum();
    x[INPUT - 1] = side / level - 1.;
    x
}
#[derive(Clone)]
pub struct Model(pub [f32; PARAMS]);
impl Model {
    pub const SECOND: usize = WIDTH * (INPUT + 1);
    pub fn forward(&self, x: &Features) -> ([f32; WIDTH], Output) {
        let mut hidden = [0.; WIDTH];
        for (h, row) in hidden
            .iter_mut()
            .zip(self.0.as_chunks::<{ INPUT + 1 }>().0.iter())
        {
            let s = row[..INPUT]
                .iter()
                .zip(x)
                .fold(row[INPUT], |a, (b, c)| a + b * c);
            *h = s.max(0.05 * s);
        }
        let out = from_fn(|i| {
            let row = &self.0[Self::SECOND + i * (WIDTH + 1)..];
            row[..WIDTH]
                .iter()
                .zip(hidden.iter())
                .fold(row[WIDTH], |a, (b, c)| a + b * c)
        });
        (hidden, out)
    }
    pub const fn load() -> Self {
        const BYTES: &[u8; 4 * PARAMS] = include_bytes!("../model/fast.f32le");
        let words = BYTES.as_chunks::<4>().0;
        let mut weights = [0.; PARAMS];
        let mut i = 0;
        while i < PARAMS {
            weights[i] = f32::from_le_bytes(words[i]);
            assert!(weights[i].is_finite(), "invalid Classic coefficient");
            i += 1;
        }
        Self(weights)
    }
}
/// Predict eight envelope corrections from the same stereo features. The
/// offline evaluation can substitute a linear baseline without changing the
/// gate, donor selection or residual rendering in the production engine.
pub trait Predictor {
    fn predict(&self, features: &Features) -> Output;
}

impl Predictor for Model {
    fn predict(&self, features: &Features) -> Output {
        self.forward(features).1
    }
}

pub struct Processor<'a, P = Model> {
    stft: Stft,
    model: &'a P,
    prev: Option<Energy>,
    smoothed: Energy,
    bins: [f32; BINS],
    envelope: f32,
    gated: bool,
}

// Check the local shape at 200 Hz resolution. A gradual taper can look
// like a brick wall when comparing bands several kHz apart.
fn cutoff(bins: &[f32; BINS], level: f32) -> f32 {
    let max = |v: &[f32]| v.iter().copied().fold(0., f32::max);
    let mut score = 0f32;
    for k in LO * BAND..=(LO + OUT) * BAND {
        let last = bins[k - 1];
        if last < level * 1e-6 || last < 10. * bins[k] {
            continue;
        }
        let before = &bins[k - BAND..k - 1];
        let support = before.iter().copied().fold(last, f32::min);
        let flat = support / max(&bins[k - BAND..k]);
        let tail = max(&bins[k + 1..k + BAND]);
        let drop = (1. - 100. * tail / last).clamp(0., 1.);
        score = score.max(((flat - 0.2) / 0.3).clamp(0., 1.) * drop);
    }
    score
}

// Require a steep edge with evidence across multiple donor bands. Continuous
// slopes from a natural roll-off and isolated narrow tones are poor evidence.
fn confidence(p: &Energy) -> f32 {
    let db = relative(p);
    let max = |v: &[f32]| v.iter().copied().fold(-80f32, f32::max);
    let ramp = |v: f32| v.clamp(0., 1.);
    let low = &p[6..12];
    let strongest = low.iter().copied().fold(0., f32::max);
    let spread = ramp((1. - strongest / low.iter().sum::<f32>().max(1e-20) - 0.08) / 0.35);
    let edge = (LO..LO + OUT)
        .map(|b| {
            let lo = max(&db[b - 3..b]);
            let hi = max(&db[b..b + 3]);
            ramp((lo - hi - 13.) / 14.) * ramp((lo + 53.) / 15.) * ramp((-45. - hi) / 15.)
        })
        .fold(0., f32::max);
    edge * spread
}

impl<'a, P: Predictor> Processor<'a, P> {
    pub fn new(model: &'a P) -> Self {
        Self {
            stft: Stft::default(),
            model,
            prev: None,
            smoothed: [0.; BANDS],
            bins: [0.; BINS],
            envelope: 0.,
            gated: true,
        }
    }
    // The caller starts with a dry copy and overlaps consecutive residual frames.
    // No allocation or blocking I/O in this function.
    pub fn process(&mut self, input: &[Stereo], output: &mut [Stereo]) -> bool {
        self.process_up_to(input, output, (LO + OUT) as u32 * 1000) == State::Extending
    }
    fn process_up_to(&mut self, input: &[Stereo], output: &mut [Stereo], ceiling_hz: u32) -> State {
        let z = self.stft.analyze(input);
        let p = band_energy(&z);
        let s = total(&p);
        let initial = self.prev.is_none();
        let x = features(&z, &p, &mut self.prev);
        if self.gated {
            // At a 2.5 ms hop the time constants are 80 ms for evidence,
            // 15 ms on attack and 80 ms on release. Reuse the analysis FFT.
            const SLOW: f32 = 0.030766765;
            const FAST: f32 = 0.15351827;
            for (a, v) in self.smoothed.iter_mut().zip(p) {
                smooth(a, v, if initial { 1. } else { SLOW });
            }
            for (i, a) in self
                .bins
                .iter_mut()
                .enumerate()
                .take(BANDS * BAND)
                .skip((LO - 1) * BAND)
            {
                let v = z[0][i].norm_sqr() + z[1][i].norm_sqr();
                smooth(a, v, if initial { 1. } else { SLOW });
            }
            let goal = if s < FLOOR {
                0.
            } else {
                confidence(&self.smoothed) * cutoff(&self.bins, total(&self.smoothed))
            };
            self.envelope +=
                (goal - self.envelope) * if goal > self.envelope { FAST } else { SLOW };
            if self.envelope < 0.0001 {
                self.envelope = 0.;
            }
        } else {
            self.envelope = 1.;
        }
        if s < FLOOR {
            return State::Quiet;
        }
        if self.envelope == 0. {
            return State::NoGap;
        }
        let db = relative(&p);
        let pred = self.model.predict(&x);
        let mut r = [[C::default(); BINS]; 2];
        let mut changed = false;
        // Shift by a multiple of two FFT bins to keep the shift coherent at 50% overlap.
        // A single gain for both channels keeps the donor's interchannel phase.
        for (i, prediction) in pred.iter().enumerate() {
            let b = i + LO;
            if (b + 1) as u32 * 1000 > ceiling_hz {
                break;
            }
            let donor = 6 + i % 6;
            let gap = prediction * 40.;
            if gap < 10. || db[b] > -41. || db[donor] < -64. {
                continue;
            }
            let aim = (db[b] + gap - 4.).min(db[donor]).min(-26.);
            if aim <= db[b] + 2. {
                continue;
            }
            let gain = ((10f32.powf(aim / 10.) * s - p[b]).max(0.) / p[donor].max(1e-25))
                .sqrt()
                .min(1.);
            for ch in 0..2 {
                for k in 0..BAND {
                    r[ch][BAND * b + k] = z[ch][BAND * donor + k] * (gain * self.envelope);
                }
            }
            changed = true;
        }
        if changed && self.stft.add_frame(&mut r, output) {
            State::Extending
        } else {
            State::Uncertain
        }
    }
}
pub fn target(clean: &Energy, damaged: &Energy) -> Output {
    let (a, b) = (relative(clean), relative(damaged));
    from_fn(|i| ((a[LO + i] - b[LO + i]) / 40.).clamp(-0.5, 1.5))
}

// A low, fixed residual mix allows deterministic comparisons to balanced.
// The confidence rules inside Processor are evaluated per spectral band.
pub const MIX: f32 = 0.22;
static WEIGHTS: Model = Model::load();

use crate::adaptive::Context;

struct Lookahead {
    context: Context,
    dry: Vec<[Stereo; HOP]>,
}

// Standalone Classic remains usable without a graph. The desktop always
// opts into routing and starts held until a complete signal path is known.
struct ClassicRoute {
    route: Route,
    report: Report,
    activity: f32,
}

impl ClassicRoute {
    fn new(route: Route) -> Self {
        Self {
            route,
            report: Report {
                state: Self::hold(route).unwrap_or(State::Uncertain),
                ceiling_hz: route.ceiling_hz(),
                ..Report::default()
            },
            activity: 0.,
        }
    }
    fn hold(route: Route) -> Option<State> {
        route
            .hold()
            .or_else(|| (route.ceiling_hz() <= LO as u32 * 1000).then_some(State::DeviceLimit))
    }
}

pub struct Stream {
    fx: Processor<'static>,
    classic: Option<ClassicRoute>,
    adaptive: Option<crate::adaptive::Processor>,
    ahead: Option<Lookahead>,
    film: Option<Box<crate::film::Film>>,
    frame: [Stereo; N],
    render: [Stereo; N],
    out: [Stereo; HOP],
    dry: [Stereo; HOP],
    skip: u8,
    index: usize,
    ready: bool,
}

impl Default for Stream {
    fn default() -> Self {
        Self {
            fx: Processor::new(&WEIGHTS),
            classic: None,
            adaptive: None,
            ahead: None,
            film: None,
            frame: [[0.; 2]; N],
            render: [[0.; 2]; N],
            out: [[0.; 2]; HOP],
            dry: [[0.; 2]; HOP],
            skip: 0,
            index: 0,
            ready: false,
        }
    }
}
impl Stream {
    pub(crate) fn managed_classic() -> Self {
        Self {
            classic: Some(ClassicRoute::new(Route::default())),
            ..Self::default()
        }
    }
    /// Select the learned, content-aware renderer before the first sample.
    pub fn adaptive(network: Arc<crate::adaptive::Network>) -> Self {
        Self {
            adaptive: Some(crate::adaptive::Processor::new(network)),
            ..Self::default()
        }
    }
    /// Experimental two-stage renderer. Use a frame count to zero-pad
    /// the end of a finite 48 kHz audition, or None for a continuous stream.
    pub fn film(frames: Option<usize>) -> Self {
        Self {
            film: Some(Box::new(crate::film::Film::new(frames))),
            ..Self::adaptive(crate::adaptive::Network::bundled())
        }
    }
    pub fn lookahead(network: Arc<crate::adaptive::Network>) -> Self {
        Self {
            ahead: Some(Lookahead {
                context: Context::default(),
                dry: vec![[[0.; 2]; HOP]; Context::HOPS],
            }),
            skip: Context::HOPS as u8,
            ..Self::adaptive(network)
        }
    }
    pub(crate) fn is_adaptive(&self) -> bool {
        self.adaptive.is_some()
    }
    pub(crate) fn is_film(&self) -> bool {
        self.film.is_some()
    }
    pub fn latency(&self) -> usize {
        if self.is_film() {
            N + crate::film::EXTRA
        } else if self.ahead.is_some() {
            N + Context::DELAY
        } else {
            N
        }
    }
    pub fn set_route(&mut self, route: crate::live::Route) {
        if self.route() != Some(route) {
            self.change_route(route);
        }
    }
    pub(crate) fn route(&self) -> Option<crate::live::Route> {
        self.adaptive
            .as_ref()
            .map(|p| p.route)
            .or_else(|| self.classic.as_ref().map(|p| p.route))
    }
    pub(crate) fn change_route(&mut self, route: crate::live::Route) {
        if let Some(p) = &mut self.adaptive {
            p.change_route(route);
            if let Some(film) = &mut self.film {
                film.change_route(route, self.ready || self.index != 0);
            }
            // Drop synthesized overlap immediately, never a queued dry frame.
            self.render.fill([0.; 2]);
        } else if self.classic.is_some() {
            self.classic = Some(ClassicRoute::new(route));
            self.clear_predictor();
            // The Classic overlap includes a copy of the input.
            self.render.copy_from_slice(&self.frame);
        } else {
            return;
        }
        self.out.fill([0.; 2]);
        // A route can change between any two samples, even mid-window.
        self.skip = if self.index == 0 { 0 } else { 2 };
        if self.ahead.is_some() {
            self.skip += Context::HOPS as u8;
        }
    }
    pub fn report(&self) -> Option<crate::live::Report> {
        if !self.ready {
            return None;
        }
        self.adaptive
            .as_ref()
            .map(|p| self.film.as_ref().map_or(p.report, |film| film.report))
            .or_else(|| self.classic.as_ref().map(|p| p.report))
    }
    /// Identical synthesis with the source-level gate disabled, for ablation.
    pub fn ungated() -> Self {
        let mut state = Self::default();
        state.fx.gated = false;
        state
    }
    pub fn reset(&mut self) {
        self.index = 0;
        self.ready = false;
        self.skip = 0;
        if let Some(ahead) = &mut self.ahead {
            ahead.dry.fill([[0.; 2]; HOP]);
            // All queued spectra get replaced during priming.
            self.skip = Context::HOPS as u8;
        }
        self.clear_predictor();
        if let Some(p) = &mut self.classic {
            *p = ClassicRoute::new(p.route);
        }
        if let Some(p) = &mut self.adaptive {
            p.reset();
            if let Some(film) = &mut self.film {
                film.reset(p.route);
            }
        }
    }
    fn clear_predictor(&mut self) {
        self.fx.prev = None;
        self.fx.smoothed.fill(0.);
        self.fx.bins.fill(0.);
        self.fx.envelope = 0.;
    }
    #[inline]
    pub fn push(&mut self, input: Stereo) -> Stereo {
        self.advance(input, false)
    }
    // The next output's aligned reference, before push advances either clock.
    #[cfg(target_os = "linux")]
    pub(crate) fn next_dry(&self) -> Stereo {
        if !self.ready {
            [0.; 2]
        } else if let Some(film) = &self.film {
            film.next_dry()
        } else {
            self.dry[self.index - HOP]
        }
    }
    #[inline]
    pub(crate) fn push_residual(&mut self, input: Stereo) -> Stereo {
        self.advance(input, true)
    }
    #[inline]
    fn advance(&mut self, input: Stereo, residual_only: bool) -> Stereo {
        let y = if self.ready {
            let i = self.index - HOP;
            if let (Some(film), Some(processor)) = (&mut self.film, &self.adaptive) {
                let dry = self.dry[i];
                let y = crate::adaptive::mix(dry, self.out[i]);
                film.push(
                    dry,
                    [y[0] - dry[0], y[1] - dry[1]],
                    processor.report,
                    residual_only,
                )
            } else if self.adaptive.is_some() && !residual_only {
                crate::adaptive::mix(self.dry[i], self.out[i])
            } else if !residual_only {
                from_fn(|c| self.dry[i][c] + self.out[i][c])
            } else {
                self.out[i]
            }
        } else {
            [0.; 2]
        };
        self.frame[self.index] = input;
        self.render[self.index] = if self.adaptive.is_some() {
            [0.; 2]
        } else {
            input
        };
        self.index += 1;
        if self.index == N {
            self.dry.copy_from_slice(&self.frame[..HOP]);
            if let Some(p) = &mut self.adaptive {
                let held = p.held();
                let mut spectrum = if held {
                    [[C::default(); BINS]; 2]
                } else {
                    self.fx.stft.analyze(&self.frame)
                };
                if let Some(ahead) = &mut self.ahead {
                    let slot = ahead.context.rotate(&mut spectrum);
                    std::mem::swap(&mut self.dry, &mut ahead.dry[slot]);
                }
                if self.skip > 0 {
                    self.skip -= 1;
                } else if !held {
                    let mut r = [[C::default(); BINS]; 2];
                    if p.residual(&spectrum, &mut r, self.ahead.as_ref().map(|a| &a.context))
                        && !self.fx.stft.add_frame(&mut r, &mut self.render)
                    {
                        p.change_route(p.route);
                    }
                }
                self.out.copy_from_slice(&self.render[..HOP]);
            } else {
                if let Some(p) = &mut self.classic {
                    if self.skip > 0 {
                        self.skip -= 1;
                    } else if ClassicRoute::hold(p.route).is_none() {
                        p.report.state = self.fx.process_up_to(
                            &self.frame,
                            &mut self.render,
                            p.report.ceiling_hz,
                        );
                        p.report.activity_percent =
                            activity_percent(&mut p.activity, p.report.state == State::Extending);
                    }
                } else {
                    self.fx.process(&self.frame, &mut self.render);
                }
                for i in 0..HOP {
                    self.out[i] = from_fn(|c| MIX * (self.render[i][c] - self.dry[i][c]));
                }
            }
            self.frame.copy_within(HOP.., 0);
            self.render.copy_within(HOP.., 0);
            self.ready = true;
            self.index = HOP;
        }
        y
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fading_history_stops_before_entering_the_subnormal_range() {
        let mut value = 1.;
        for _ in 0..6000 {
            activity_percent(&mut value, false);
            assert!(value == 0. || value.is_normal());
        }
        assert_eq!(value, 0.);
        assert!(activity_percent(&mut value, true) > 0);
    }

    #[test]
    fn invalid_fft_dimensions_leave_both_channels_untouched() {
        let mut stft = Stft::default();
        let empty = [[C::default(); BINS]; 2];
        assert_eq!(stft.analyze(&[[1., 1.]; N - 1]), empty);
        let mut signal = [[0.5, -0.5]; N];
        let mut frame = stft.analyze(&signal);
        let mut plan = RealFftPlanner::new();
        stft.i = plan.plan_fft_inverse(2 * N);
        assert!(!stft.add_frame(&mut frame, &mut signal));
        assert_eq!(signal, [[0.5, -0.5]; N]);
        stft.f = plan.plan_fft_forward(2 * N);
        assert_eq!(stft.analyze(&signal), empty);
    }

    #[test]
    fn require_a_supported_cutoff_and_clear_history_on_reset() {
        let mut bins = [0.; BINS];
        assert_eq!(cutoff(&bins, 1.), 0.);
        bins[74] = 1.;
        assert_eq!(cutoff(&bins, 1.), 0.);
        bins[..75].fill(1.);
        assert_eq!(cutoff(&bins, 75.), 1.);
        for (i, x) in bins.iter_mut().skip(68).enumerate() {
            *x = 0.4f32.powi(i as i32);
        }
        assert_eq!(cutoff(&bins, 70.), 0.);
        let mut stream = Stream::default();
        stream.fx.bins = bins;
        stream.reset();
        assert_eq!(stream.fx.bins, [0.; BINS]);
    }

    #[test]
    fn streamed_residual_matches_offline_overlap_add() {
        let mut stream = Stream::ungated();
        let x: Vec<_> = (0..N * 30)
            .map(|i| {
                let a = 0.1 * (2. * PI * 7600. * i as f32 / 48000.).sin();
                [a, -0.5 * a]
            })
            .collect();
        let mut rendered = x.clone();
        let model = Model::load();
        let mut fx = Processor::new(&model);
        fx.gated = false;
        for i in (0..=x.len() - N).step_by(HOP) {
            fx.process(&x[i..i + N], &mut rendered[i..i + N]);
        }
        let y: Vec<_> = x.iter().copied().map(|a| stream.push(a)).collect();
        assert!(
            rendered
                .iter()
                .zip(&x)
                .any(|(a, b)| (a[0] - b[0]).abs() > 1e-6)
        );
        for (i, a) in y[N..].iter().enumerate() {
            for c in 0..2 {
                assert!((a[c] - (x[i][c] + MIX * (rendered[i][c] - x[i][c]))).abs() < 1e-6);
            }
        }
        stream.reset();
        for _ in 0..N * 4 {
            assert_eq!(stream.push([0.; 2]), [0.; 2]);
        }
    }
}
