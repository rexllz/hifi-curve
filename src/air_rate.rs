//! A parallel 48 kHz path for Air. Keep every original graph sample intact
//! until the delayed dry signal meets the learned correction, before EQ.
//! Fixed rational clocks allow exact phase counts and bounded sample-at-a-time
//! operation. All filter design and storage allocation happen at construction.
use crate::Stereo;
#[cfg(test)]
use crate::neural;
use std::f64::consts::PI;

const MODEL: usize = 48_000;
// Leave 40 model frames on each side of a sample for a 20–24 kHz
// transition. Double the window for the narrower 20–22.05 kHz transition.
fn radius(rate: usize) -> usize {
    if rate < MODEL { 80 } else { 40 }
}

pub(crate) fn delay(rate: u32, model_delay: usize) -> usize {
    let rate = rate as usize;
    ((model_delay + 2 * radius(rate)) * rate).div_ceil(MODEL)
}

fn gcd(mut a: usize, mut b: usize) -> usize {
    while b != 0 {
        (a, b) = (b, a % b);
    }
    a
}

// Kaiser window, beta 10. I0(x) is evaluated only for 0 <= x <= 10.
// The constant denominator cancels when normalizing each phase at DC.
fn window(offset: f64) -> f64 {
    let z = 25. * (1. - offset * offset);
    if z < 0. {
        return 0.;
    }
    let mut term = 1.;
    let mut sum = 1.;
    for i in 1..=24 {
        term *= z / f64::from(i * i);
        sum += term;
    }
    sum
}

struct Fir {
    phases: Vec<Vec<f32>>,
    // Mirrored ring. The most recent sample is first in each contiguous view.
    samples: Vec<Stereo>,
    head: usize,
}

impl Fir {
    fn new(delay: f64, phases: usize, direction: f64, cutoff: f64, len: usize) -> Self {
        let radius = delay.ceil() as usize;
        assert!(len > 2 * radius);
        let phases = (0..phases)
            .map(|phase| {
                let center = delay + direction * phase as f64 / phases as f64;
                let mut row: Vec<_> = (0..=2 * radius)
                    .map(|i| {
                        let d = i as f64 - center;
                        let x = PI * cutoff * d;
                        let sinc = if x == 0. { 1. } else { x.sin() / x };
                        (sinc * window(d / radius as f64)) as f32
                    })
                    .collect();
                let dc = row.iter().map(|&v| f64::from(v)).sum::<f64>();
                for tap in &mut row {
                    *tap = (f64::from(*tap) / dc) as f32;
                }
                row
            })
            .collect();
        Self {
            phases,
            samples: vec![[0.; 2]; 2 * len],
            head: 0,
        }
    }

    fn reset(&mut self) {
        self.samples.fill([0.; 2]);
        self.head = 0;
    }

    #[inline]
    fn push(&mut self, x: Stereo) {
        let len = self.samples.len() / 2;
        if self.head == 0 {
            self.head = len;
        }
        self.head -= 1;
        self.samples[self.head] = x;
        self.samples[self.head + len] = x;
    }

    #[inline]
    fn sample(&self, phase: usize) -> Stereo {
        // Short independent accumulators allow SIMD on supporting CPUs
        // without target-specific intrinsics or requiring an ISA extension.
        let taps = &self.phases[phase];
        let (blocks, rest) = self.samples[self.head..self.head + taps.len()].as_chunks::<4>();
        let (weights, tail) = taps.as_chunks::<4>();
        let mut acc = [[0.; 2]; 4];
        for (x, w) in blocks.iter().zip(weights) {
            for i in 0..4 {
                acc[i][0] += x[i][0] * w[i];
                acc[i][1] += x[i][1] * w[i];
            }
        }
        let mut y = [0.; 2];
        for s in acc {
            y[0] += s[0];
            y[1] += s[1];
        }
        for (s, w) in rest.iter().zip(tail) {
            y[0] += s[0] * w;
            y[1] += s[1] * w;
        }
        y
    }
}

pub(crate) struct Bridge {
    pub(crate) adaptive: bool,
    analysis: Fir,
    synthesis: Fir,
    dry_delay: usize,
    graph: i32,
    model: i32,
    phase: i32,
    tail: usize,
    preroll: usize,
}

impl Bridge {
    pub(crate) fn new(rate: u32, model_delay: usize) -> Self {
        let dry_delay = delay(rate, model_delay);
        let rate = rate as usize;
        let common = gcd(rate, MODEL);
        let graph = rate / common;
        let model = MODEL / common;
        let half = radius(rate);
        // Put any fractional graph-frame delay in the analysis kernel.
        // For example, its centre at 88.2 kHz is 73.5 frames.
        let input_delay = (dry_delay * MODEL - (model_delay + half) * rate) as f64 / MODEL as f64;
        // Midpoint between the model's 20 kHz upper band edge and the
        // lower Nyquist limit. Kernel cutoffs are normalized to Nyquist.
        let twice_cutoff = 20_000. + rate.min(MODEL) as f64 / 2.;
        Self {
            adaptive: false,
            analysis: Fir::new(
                input_delay,
                model,
                1.,
                twice_cutoff / rate as f64,
                dry_delay + 1,
            ),
            synthesis: Fir::new(
                half as f64,
                graph,
                -1.,
                twice_cutoff / MODEL as f64,
                2 * half + 1,
            ),
            dry_delay,
            graph: graph as i32,
            model: model as i32,
            phase: 0,
            tail: 0,
            preroll: half,
        }
    }

    pub(crate) fn reset(&mut self) {
        self.analysis.reset();
        self.synthesis.reset();
        self.phase = 0;
        self.tail = 0;
        self.preroll = (self.synthesis.phases[0].len() - 1) / 2;
    }

    pub(crate) fn clear_residual(&mut self) {
        // Preserve the dry delay and both clock positions on graph changes.
        self.synthesis.reset();
        self.tail = 0;
    }

    #[inline]
    pub(crate) fn current_dry(&self) -> Stereo {
        self.analysis.samples[self.analysis.head + self.dry_delay]
    }

    #[inline]
    pub(crate) fn push(&mut self, x: Stereo, mut residual: impl FnMut(Stereo) -> Stereo) -> Stereo {
        self.analysis.push(x);
        // At graph frame n, consume model frames k through floor(n*model/graph).
        // phase = n*model - k*graph. Only the bounded remainder is stored.
        while self.phase >= 0 {
            // Negative-time filter samples must not shift the network's
            // 120-sample hop grid or seed its history with pre-ringing.
            let d = if self.preroll > 0 {
                self.preroll -= 1;
                [0.; 2]
            } else {
                residual(self.analysis.sample(self.phase as usize))
            };
            self.synthesis.push(d);
            self.tail = if d == [0.; 2] {
                self.tail.saturating_sub(1)
            } else {
                self.synthesis.phases[0].len()
            };
            self.phase -= self.graph;
        }
        let index = (self.phase + self.graph) as usize;
        self.phase += self.model;
        let dry = self.current_dry();
        if self.tail == 0 {
            return dry;
        }
        let d = self.synthesis.sample(index);
        if self.adaptive {
            crate::adaptive::mix(dry, d)
        } else {
            [dry[0] + d[0], dry[1] + d[1]]
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::TAU;

    #[test]
    fn residual_clocks_align_and_cancel_known_tones() {
        // Replace the network with an inverted, model-delayed copy. The dry
        // and processed waves must null even on a fractional clock boundary.
        for latency in [neural::N, neural::N + crate::film::EXTRA] {
            for rate in [44100, 88200, 96000, 176400, 192000] {
                let mut b = Bridge::new(rate, latency);
                let mut history = vec![[0.; 2]; latency];
                let mut k = 0;
                let mut peak = 0f32;
                for i in 0..rate / 7 {
                    let t = TAU * f64::from(i) / f64::from(rate);
                    let x = [1000., 20000.].map(|f| (f * t).sin() as f32);
                    let y = b.push(x, |v| {
                        let out = std::mem::replace(&mut history[k % latency], v);
                        k += 1;
                        out.map(|s| -s)
                    });
                    let count = i as usize * MODEL / rate as usize + 1;
                    assert_eq!(k, count.saturating_sub(radius(rate as usize)));
                    if i > rate / 9 {
                        peak = peak.max(y[0].abs()).max(y[1].abs());
                    }
                }
                assert!(peak < 0.0001, "{rate} delay {latency} residual {peak}");
            }
        }
    }

    #[test]
    fn ultrasonic_tones_do_not_fold_into_air() {
        for rate in crate::HIGH_RATES {
            let mut b = Bridge::new(rate, neural::N);
            let mut peak = 0f32;
            for i in 0..rate / 50 {
                let t = TAU * f64::from(i) / f64::from(rate);
                let x = [24100., 39000.].map(|f| (f * t).sin() as f32);
                let y = b.push(x, |v| {
                    if i > rate / 100 {
                        peak = peak.max(v[0].abs()).max(v[1].abs());
                    }
                    [0.; 2]
                });
                if i as usize >= delay(rate, neural::N) {
                    let time = TAU * (i as usize - delay(rate, neural::N)) as f64 / f64::from(rate);
                    assert_eq!(y, [24100., 39000.].map(|f| (f * time).sin() as f32));
                }
            }
            assert!(peak < 0.0001, "{rate} alias {peak}");
        }
    }
}
