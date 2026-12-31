//! Require a sustained local edge and a viable donor before adding audio.
use super::{BINS, History, Network, PER_BAND, START, TARGETS, envelope, probability};
use crate::{
    live::{Report, Route, State},
    neural::{FLOOR, Frame},
};
use std::sync::Arc;

fn ramp(x: f32) -> f32 {
    x.clamp(0., 1.)
}

// Compare adjacent slices at 200 Hz spacing. Omit two centre bins to
// tolerate codec transitions and the short FFT's main lobe.
fn edge(bins: &[f32; BINS]) -> (usize, f32) {
    let total = bins.iter().sum::<f32>().max(1e-14);
    let mut best = (0, 0.);
    for k in 35..=98 {
        let before = &bins[k - 9..k - 1];
        let low = before.iter().sum::<f32>();
        let high = bins[k + 1..k + 9].iter().sum::<f32>();
        if low < total * 1e-6 || high > low * 0.06 {
            continue;
        }
        let peak = before.iter().copied().fold(0., f32::max);
        let support = ramp((low / peak - 1.8) / 2.4);
        let drop = ramp(((low / high.max(total * 1e-11)).log10() - 1.25) / 1.45);
        let tail = bins[k + 2..].iter().copied().fold(0., f32::max);
        let strength = support
            * drop
            * ramp((1. - tail * 32. / low) * 1.4)
            * ramp(((low / total).log10() + 6.) / 1.8);
        if strength > best.1 {
            best = (k, strength);
        }
    }
    best
}

pub(crate) struct Processor {
    network: Arc<Network>,
    history: History,
    gains: [f32; TARGETS],
    pub route: Route,
    pub report: Report,
    activity: f32,
    motion: f32,
    quiet: u8,
}
impl Processor {
    pub fn new(network: Arc<Network>) -> Self {
        Self {
            network,
            history: History::default(),
            gains: [0.; TARGETS],
            route: Route::default(),
            report: Report::default(),
            activity: 0.,
            motion: 0.,
            quiet: 0,
        }
    }
    fn clear_evidence(&mut self) {
        self.history = History::default();
        self.gains.fill(0.);
        self.motion = 0.;
    }
    pub fn reset(&mut self) {
        self.clear_evidence();
        self.report = Report::default();
        self.activity = 0.;
        self.quiet = 0;
    }
    pub fn change_route(&mut self, route: Route) {
        self.reset();
        self.route = route;
        self.finish(route.hold().unwrap_or(State::Uncertain), None);
    }
    pub fn held(&mut self) -> bool {
        if let Some(state) = self.route.hold() {
            self.finish(state, None);
            return true;
        }
        false
    }
    fn finish(&mut self, state: State, edge_hz: Option<u32>) -> bool {
        let extended = state == State::Extending;
        // 200 ms duty cycle, independent of synthesis gain and desktop volume.
        let activity_percent = crate::neural::activity_percent(&mut self.activity, extended);
        self.report = Report {
            state,
            edge_hz,
            ceiling_hz: self.route.ceiling_hz(),
            activity_percent,
        };
        extended
    }
    pub fn residual(
        &mut self,
        z: &Frame,
        out: &mut Frame,
        future: Option<&super::Context>,
    ) -> bool {
        // Stay reset across a long pause. Only measure the energy until
        // there is enough signal to initialize a fresh history.
        const SILENT_HOPS: u8 = 24;
        if self.quiet == SILENT_HOPS && super::total(&super::band_energy(z)) < FLOOR {
            return self.finish(State::Quiet, None);
        }
        let mut obs = self.history.observe(z);
        if obs.level < FLOOR {
            // Forget donor history after 60 ms, while the same 200 ms
            // activity reading as the other renderers continues to decay.
            self.quiet += 1;
            if self.quiet == SILENT_HOPS {
                self.clear_evidence();
            }
            return self.finish(State::Quiet, None);
        }
        self.quiet = 0;
        // Stationary noise and sustained tones provide weaker evidence than
        // fluctuating, broadband events. Track level contrast for 100 ms.
        let contrast = obs.input[super::INPUT - 1].abs().min(0.4);
        crate::neural::smooth(&mut self.motion, contrast, 0.024_69);
        let (bin, evidence) = edge(&self.history.bins);
        // An already wide spectrum gets priority over adding a faint final
        // octave. Taper toward bypass from 15 to 16 kHz.
        let evidence = evidence * ramp((80. - bin as f32) / 5.);
        if evidence < 0.07 {
            self.gains.fill(0.);
            return self.finish(State::NoGap, None);
        }
        let hz = bin as u32 * 200;
        let cap = self.route.ceiling_hz();
        if hz >= cap || cap <= 8000 {
            self.gains.fill(0.);
            return self.finish(State::DeviceLimit, Some(hz));
        }
        if let Some(future) = future {
            future.apply(&mut obs.input);
        }
        let prediction = self.network.predict(&obs.input);
        // A low-rate stream can corroborate an edge. Many damaged sources
        // already arrive at 48 kHz, so the spectrum still drives detection.
        let supported = self.route.streams == 1
            && self
                .route
                .source_hz
                .is_some_and(|r| r < 44_100 && (r / 2).abs_diff(hz) <= 1600);
        let transport = if self.route.wireless { 0.72 } else { 1. };
        // Keep very little synthetic level on stationary material. A new
        // attack can contribute before the 100 ms estimate catches up.
        let sustained = 0.05 + 0.95 * ramp((self.motion - 0.045) / 0.095);
        let dynamics = sustained + (1. - sustained) * 0.25 * ramp((contrast - 0.05) / 0.16);
        let mut added_power = 0.;
        for (i, gain) in self.gains.iter_mut().enumerate() {
            let b = START + i;
            if (b + 1) * 1000 > cap as usize || (b + 1) * PER_BAND <= bin {
                *gain = 0.;
                continue;
            }
            // Shift by an even number of FFT bins. Link L/R to retain the
            // donor's stereo phase, including for anti-phase signals.
            let donor = if bin >= 60 && b >= 12 {
                6 + i % 6
            } else {
                4 + i % 4
            };
            let prob = probability(prediction[TARGETS + i]);
            let confidence = ramp((prob - if supported { 0.22 } else { 0.40 }) / 0.45);
            // Follow donor attacks within ±2.5 dB and gently taper the top
            // octave. Both the absolute and donor-relative ceilings remain.
            let rise = ramp((obs.db[donor] - obs.smooth_db[donor] + 3.) / 9.);
            let tilt = -2. * ((b as f32 - 13.) / 6.);
            let target = (envelope(prediction[i]) + 5. * (rise - 0.5) + tilt)
                .min(-30.)
                .min(obs.db[donor]);
            let missing = ramp((target - obs.db[b] - 3.) / 9.);
            let desired = evidence * confidence * missing * transport * dynamics;
            // At 2.5 ms per hop the time constants are about 4.2 ms and
            // 15.4 ms. These change the residual, never the dry signal.
            let weight = if desired > *gain { 0.45 } else { 0.15 };
            crate::neural::smooth(gain, desired, weight);
            if *gain < 0.025 || missing <= 0. || obs.db[donor] < -62. || obs.db[b] > -38. {
                continue;
            }
            let power = (obs.level * 10f32.powf(target * 0.1) - obs.power[b]).max(0.);
            let scale = (power / obs.power[donor].max(1e-20)).sqrt().min(1.) * *gain;
            let average = obs.power[donor] / PER_BAND as f32;
            for j in 0..PER_BAND {
                let k = b * PER_BAND + j;
                if k < bin {
                    continue;
                }
                // Reduce copies of sharp donor peaks. Move partway toward
                // uniform magnitude while retaining phase and stereo balance.
                let src = donor * PER_BAND + j;
                let local = z[0][src].norm_sqr() + z[1][src].norm_sqr();
                let uniform = (average / local.max(1e-20)).sqrt().min(2.);
                let shape = 1. + 0.60 * (uniform - 1.);
                for c in 0..2 {
                    out[c][k] = z[c][src] * scale * shape;
                    added_power += out[c][k].norm_sqr();
                }
            }
        }
        // Keep the synthetic part modest even if a bright tone is mistaken
        // for broadband material. The original spectrum is never scaled.
        let budget = obs.level * 0.001 * dynamics * dynamics * transport * transport;
        if added_power > budget {
            let gain = (budget / added_power).sqrt();
            for channel in out {
                for v in &mut channel[START * PER_BAND..(START + TARGETS) * PER_BAND] {
                    *v *= gain;
                }
            }
        }
        self.finish(
            if added_power > 0. {
                State::Extending
            } else {
                State::Uncertain
            },
            Some(hz),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn silence_expires_the_detector_without_resetting_recent_activity() {
        let mut p = Processor::new(Network::bundled());
        let empty = [[Default::default(); crate::neural::BINS]; 2];
        let mut edit = [[Default::default(); crate::neural::BINS]; 2];
        p.activity = 1.;
        p.gains.fill(0.5);
        let mut expected = 1.;
        for _ in 0..80 {
            assert!(!p.residual(&empty, &mut edit, None));
            assert_eq!(
                p.report.activity_percent,
                crate::neural::activity_percent(&mut expected, false)
            );
        }
        assert_eq!(p.report.state, State::Quiet);
        assert_eq!(p.gains, [0.; TARGETS]);
        assert_eq!(p.quiet, 24);
        assert!(p.history.fresh);
        let mut resumed = empty;
        resumed[0][20].re = 1.;
        p.residual(&resumed, &mut edit, None);
        assert_eq!(p.quiet, 0);
        assert_eq!(p.history.bins[20], 1.);
        p.change_route(Route::default());
        assert_eq!(p.report.activity_percent, 0);
    }
}
