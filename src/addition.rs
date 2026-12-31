//! Measure only Air's actual addition, after reconstruction at the graph
//! clock and before EQ or the final sample guard. No audio history here.
use crate::Stereo;

const WINDOWS: usize = 10;
const WINDOW_MS: u32 = 200;
const UPDATES_PER_SEC: u32 = 1000 * WINDOWS as u32 / WINDOW_MS;
// Ratios are misleading at the noise floor. Omit dry RMS below -90 dBFS
// and differences smaller than -120 dB relative to that signal.
const MIN_POWER: f64 = 1e-9;
const MIN_RATIO: f64 = 1e-12;

#[derive(Clone, Copy, Default)]
struct Energy {
    dry: f64,
    change: f64,
}

pub(crate) struct Window {
    skip: usize,
    period: u32,
    frames: u32,
    bucket: Energy,
    bins: [Energy; WINDOWS],
    cursor: usize,
    full: bool,
    pub(crate) ratio: Option<f32>,
}

impl Window {
    pub(crate) fn new(rate: u32, latency: usize) -> Self {
        Self {
            // A route change can leave old dry samples in the alignment
            // buffers. Never include those in the new stream's reading.
            skip: latency,
            period: rate / UPDATES_PER_SEC,
            frames: 0,
            bucket: Energy::default(),
            bins: [Energy::default(); WINDOWS],
            cursor: 0,
            full: false,
            ratio: None,
        }
    }

    #[inline]
    pub(crate) fn observe(&mut self, dry: Stereo, output: Stereo) {
        if self.skip != 0 {
            self.skip -= 1;
            return;
        }
        for (x, y) in dry.into_iter().zip(output) {
            let x = f64::from(x);
            let diff = f64::from(y) - x;
            self.bucket.dry += x * x;
            self.bucket.change += diff * diff;
        }
        self.frames += 1;
        if self.frames == self.period {
            self.finish();
        }
    }

    fn finish(&mut self) {
        self.frames = 0;
        self.bins[self.cursor] = std::mem::take(&mut self.bucket);
        self.cursor = (self.cursor + 1) % WINDOWS;
        self.full |= self.cursor == 0;
        if !self.full {
            return;
        }
        // Sum only the current bins. Subtracting a retiring loud bin
        // from a rolling total can leave a false reading during silence.
        let mut total = Energy::default();
        for e in self.bins {
            total.dry += e.dry;
            total.change += e.change;
        }
        let floor = MIN_POWER * f64::from(self.period) * WINDOWS as f64 * 2.;
        self.ratio = if total.dry >= floor && total.change >= MIN_RATIO * total.dry {
            Some((total.change / total.dry) as f32)
        } else {
            None
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::probe;
    use crate::{Engine, Profile, adaptive::Network, live::Route};

    #[test]
    fn profile_changes_only_measure_the_current_air_delay() {
        let mut fx = Engine::for_graph(48000, Profile::EqAir, true).with_film();
        let route = Route {
            device_hz: Some(48000),
            source_hz: Some(44100),
            streams: 1,
            ..Route::default()
        };
        fx.set_route(route);
        assert_eq!(fx.addition.as_ref().unwrap().skip, fx.latency());
        fx.set_profile(Profile::Eq);
        assert!(fx.addition.is_none());
        fx.set_profile(Profile::AirOnly);
        assert_eq!(fx.addition.as_ref().unwrap().skip, 4336);
        fx.set_route(Route::default());
        fx.set_profile(Profile::Bypass);
        fx.set_profile(Profile::EqAir);
        assert!(fx.addition.is_none());
    }

    #[test]
    fn added_power_matches_the_actual_stereo_edit_before_eq_on_every_clock() {
        for rate in [44100u32, 48000, 88200, 96000, 176400, 192000] {
            let route = Route {
                source_hz: Some(48000),
                device_hz: Some(rate),
                streams: 1,
                ..Route::default()
            };
            let window = (rate * WINDOW_MS / 1000) as usize;
            let period = window / WINDOWS;
            let input: Vec<_> = (0..period)
                .map(|i| {
                    let x = 0.026 * probe::carriers(i, rate as usize);
                    let y = 0.017 * probe::carriers((i + 3) % period, rate as usize);
                    [x, -y]
                })
                .collect();
            for renderer in 0..3 {
                let make = |profile| {
                    let e = Engine::for_graph(rate, profile, true);
                    match renderer {
                        0 => e.with_routed_classic(),
                        1 => e.with_adaptive(Network::bundled()),
                        _ => e.with_film(),
                    }
                };
                let mut plain = make(Profile::AirOnly);
                let mut colored = make(Profile::EqAir).with_eq([2., 0., -3., 4., 3.5]);
                plain.set_route(route);
                colored.set_route(route);
                let delay = plain.latency();
                let mut changed = 0.;
                let mut dry = 0.;
                let mut heard_eq = false;
                // Compare the second full window against an independent
                // subtraction of the exact, latency-compensated output.
                for i in 0..(2 * window + delay) {
                    let x = input[i % period];
                    let y = plain.process(x);
                    heard_eq |= y != colored.process(x);
                    if i >= window + delay {
                        for (a, b) in input[(i - delay) % period].into_iter().zip(y) {
                            changed += (f64::from(a) - f64::from(b)).powi(2);
                            dry += f64::from(a).powi(2);
                        }
                    } else if i + 1 < window + delay {
                        assert!(plain.addition.as_ref().unwrap().ratio.is_none());
                    }
                }
                assert!(heard_eq && changed > 0., "{renderer} {rate} {changed}");
                let ratio = plain.addition.as_ref().unwrap().ratio;
                assert_eq!(ratio, Some((changed / dry) as f32), "{renderer} {rate}");
                assert_eq!(ratio, colored.addition.as_ref().unwrap().ratio);
                plain.reset();
                assert!(plain.addition.as_ref().unwrap().ratio.is_none());
                colored.change_route(route);
                assert!(colored.addition.as_ref().unwrap().ratio.is_none());
                colored.change_route(Route {
                    streams: 2,
                    ..route
                });
                assert!(colored.addition.is_none());
            }
        }
    }
    #[test]
    fn skips_an_old_tail_measures_both_sides_and_forgets_after_one_window() {
        for rate in [44100, 48000, 88200, 96000, 176400, 192000] {
            let n = rate * WINDOW_MS / 1000;
            let mut w = Window::new(rate, 107);
            for _ in 0..107 {
                w.observe([0.9; 2], [0.; 2]);
            }
            for _ in 0..n - 1 {
                w.observe([0.5, -0.25], [0.5, -0.125]);
            }
            assert!(w.ratio.is_none());
            w.observe([0.5, -0.25], [0.5, -0.125]);
            assert_eq!(w.ratio, Some(0.05));
            for _ in 0..n {
                w.observe([-0.3, 0.5], [-0.3, 0.5]);
            }
            assert!(w.ratio.is_none());
            for _ in 0..n {
                w.observe([0.000001; 2], [0.0001; 2]);
            }
            assert!(w.ratio.is_none());
        }
    }
}
