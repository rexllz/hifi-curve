//! Look ahead only on the peak detector. Integer-time audio stays untouched
//! unless the reconstructed peak requires attenuation. No transport rate change.
use crate::Stereo;
use std::{array, f64::consts::PI};

const TAPS: usize = 64;
const RING: usize = 256;
const MAX_ATTACK: usize = 96;
// Leave a little margin for reconstruction, mixing and the final device SRC.
const CEILING: f32 = 0.8912509; // -1 dBFS

fn phase(fraction: f64) -> [f32; TAPS] {
    let mut h = array::from_fn(|i| {
        let d = i as f64 - (TAPS / 2 - 1) as f64 - fraction;
        let a = PI * d;
        let w = a / (TAPS / 2) as f64;
        (a.sin() / a * (0.42 + 0.50 * w.cos() + 0.08 * (2. * w).cos())) as f32
    });
    let scale = h.iter().sum::<f32>();
    for v in &mut h {
        *v /= scale;
    }
    h
}

pub fn factor(rate: u32) -> usize {
    match rate {
        ..=48000 => 4,
        48001..=96000 => 2,
        _ => 1,
    }
}

fn attack_frames(rate: u32) -> usize {
    ((rate as usize) / 2000).clamp(8, MAX_ATTACK)
}

fn lookback_frames(multiple: usize) -> usize {
    if multiple == 1 { 0 } else { TAPS / 2 }
}

pub(crate) fn delay_frames(rate: u32) -> usize {
    attack_frames(rate) + lookback_frames(factor(rate))
}

pub(crate) struct Peak {
    ring: [Stereo; RING * 2],
    at: usize,
    quarter: [f32; TAPS],
    half: [f32; TAPS],
    multiple: usize,
    safe: f32,
    recent: f32,
    previous: f32,
    // The moving minimum is a monotone queue of pending peaks. Each item
    // enters and leaves once. Fixed storage covers one attack and two edges.
    queue: [(u64, f32); MAX_ATTACK + 4],
    first: usize,
    last: usize,
    tick: u64,
    attack: usize,
    current: f32,
    release: f32,
    window: [f32; MAX_ATTACK + 1],
    sum: f64,
    pos: usize,
}

impl Peak {
    pub fn new(rate: u32) -> Self {
        let quarter = phase(0.25);
        let half = phase(0.5);
        let l1 = |h: &[f32; TAPS]| h.iter().map(|x| x.abs()).sum::<f32>();
        let attack = attack_frames(rate);
        Self {
            ring: [[0.; 2]; RING * 2],
            at: 0,
            quarter,
            half,
            multiple: factor(rate),
            safe: CEILING / (l1(&quarter).max(l1(&half)) + 0.0001),
            recent: 0.,
            previous: 0.,
            queue: [(0, 0.); MAX_ATTACK + 4],
            first: 0,
            last: 0,
            tick: 0,
            attack,
            current: 1.,
            release: 1. - (-1. / (0.20 * rate as f32)).exp(),
            window: [1.; MAX_ATTACK + 1],
            sum: (attack + 1) as f64,
            pos: 0,
        }
    }

    pub fn reset(&mut self) {
        self.ring.fill([0.; 2]);
        self.at = 0;
        self.recent = 0.;
        self.previous = 0.;
        self.first = 0;
        self.last = 0;
        self.tick = 0;
        self.current = 1.;
        self.window.fill(1.);
        self.sum = (self.attack + 1) as f64;
        self.pos = 0;
    }

    fn lookback(&self) -> usize {
        lookback_frames(self.multiple)
    }

    pub fn delay(&self) -> usize {
        self.lookback() + self.attack
    }

    #[inline]
    fn reconstructed(&self, end: usize) -> f32 {
        let x = &self.ring[end + 1 - TAPS..=end];
        let mut max = 0.0f32;
        for c in 0..2 {
            let (mut a, mut b, mut d) = (0., 0., 0.);
            for i in 0..TAPS / 2 {
                let k = TAPS - 1 - i;
                let l = x[i][c];
                let r = x[k][c];
                b += self.half[i] * (l + r);
                if self.multiple == 4 {
                    a += self.quarter[i] * l + self.quarter[k] * r;
                    d += self.quarter[i] * r + self.quarter[k] * l;
                }
            }
            max = max.max(a.abs()).max(b.abs()).max(d.abs());
        }
        max
    }

    #[inline]
    fn gain(&mut self, p: f32) -> f32 {
        let cap = self.queue.len();
        if self.first != self.last && self.queue[self.first].0 < self.tick {
            self.first = (self.first + 1) % cap;
        }
        if p > CEILING {
            while self.last != self.first {
                let prev = (self.last + cap - 1) % cap;
                if self.queue[prev].1 > p {
                    break;
                }
                self.last = prev;
            }
            self.queue[self.last] = (self.tick + self.attack as u64 + 1, p);
            self.last = (self.last + 1) % cap;
        }
        self.tick += 1;
        let target = if self.first == self.last {
            1.
        } else {
            CEILING / self.queue[self.first].1
        };
        let release = self.current + (1. - self.current) * self.release;
        self.current = if release > 0.9995 && target == 1. {
            1.
        } else {
            release.min(target)
        };
        self.sum += f64::from(self.current) - f64::from(self.window[self.pos]);
        self.window[self.pos] = self.current;
        self.pos = if self.pos == self.attack {
            0
        } else {
            self.pos + 1
        };
        (self.sum / (self.attack + 1) as f64) as f32
    }

    #[inline]
    pub fn process(&mut self, x: Stereo) -> Stereo {
        let i = self.at + RING;
        self.ring[i] = x;
        self.ring[self.at] = x;
        if self.at.is_multiple_of(TAPS) {
            self.previous = std::mem::take(&mut self.recent);
        }
        self.recent = self.recent.max(x[0].abs()).max(x[1].abs());
        self.at = (self.at + 1) % RING;
        let [l, r] = self.ring[i - self.lookback()];
        let mut p = l.abs().max(r.abs());
        // The absolute sum of a phase kernel times the maximum input is an
        // upper bound on its output. Skip the FIR only when it cannot act.
        if self.multiple > 1 && self.recent.max(self.previous) >= self.safe {
            p = p.max(self.reconstructed(i));
        }
        let gain = self.gain(p);
        self.ring[i - self.delay()].map(|v| v * gain)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn attacks_between_samples_and_preserves_stereo_ratio() {
        let mut fx = Peak::new(48000);
        // At Fs/4 these four samples have a reconstructed peak sqrt(2) higher.
        let mut high = 0.0f32;
        for i in 0..48000 {
            let a = if i % 4 < 2 { 0.80 } else { -0.80 };
            let [l, r] = fx.process([a, -0.5 * a]);
            assert_eq!(l, -2. * r);
            if i > 24000 {
                high = high.max(l.abs());
            }
        }
        assert!((0.60..0.64).contains(&high), "peak {high}");
    }

    #[test]
    fn quiet_audio_is_exactly_equal_after_delay() {
        for rate in [44100, 48000, 88200, 96000, 176400, 192000] {
            let mut fx = Peak::new(rate);
            let mut src = vec![[0.; 2]; fx.delay()];
            for i in 0..10000 {
                let x = [(i as f32 * 0.03).sin() * 0.24, 0.];
                src.push(x);
                assert_eq!(fx.process(x), src[i]);
            }
        }
    }
}
