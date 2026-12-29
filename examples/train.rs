//! Deterministic CPU training. Select a checkpoint on held-out creators.
//! Each example is a stereo-linked spectral correction, not a target waveform.
use hifi_curve::neural::*;
use std::fs;
use std::{array::from_fn, time::Instant};
mod paired;
use paired::{Example, examples};
struct Rng(u64);
impl Rng {
    fn int(&mut self) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 16) as usize
    }
    fn unit(&mut self) -> f32 {
        (self.int() & 0xffff) as f32 / 65535.
    }
}
fn validation(net: &Model, set: &[Example]) -> f32 {
    let mut mae = 0f64;
    for ex in set {
        let y = net.forward(&ex.x).1;
        for (&a, &b) in y.iter().zip(&ex.y) {
            mae += (a - b).abs() as f64;
        }
    }
    (40. * mae / (OUT * set.len()) as f64) as f32
}
fn accumulate(net: &Model, ex: &Example, grad: &mut [f32; PARAMS]) {
    let (h, y) = net.forward(&ex.x);
    let mut dh = [0.; WIDTH];
    for i in 0..OUT {
        // Huber derivative, 8 dB threshold, in units of 40 dB.
        let err = (y[i] - ex.y[i]).clamp(-0.2, 0.2);
        let idx = Model::SECOND + i * (WIDTH + 1);
        for j in 0..WIDTH {
            grad[idx + j] += err * h[j];
            dh[j] += err * net.0[idx + j];
        }
        grad[idx + WIDTH] += err;
    }
    for j in 0..WIDTH {
        let delta = if h[j] < 0. { dh[j] * 0.05 } else { dh[j] };
        let idx = j * (INPUT + 1);
        for i in 0..INPUT {
            grad[idx + i] += delta * ex.x[i];
        }
        grad[idx + INPUT] += delta;
    }
}
fn main() {
    const BATCH: usize = 128;
    const EPOCHS: usize = 20;
    let begin = Instant::now();
    let mut data = examples("train");
    let val = examples("dev");
    println!(
        "training={} dev={} features={} width={} output={} parameters={} bytes={} prep {:.3}s",
        data.len(),
        val.len(),
        INPUT,
        WIDTH,
        OUT,
        PARAMS,
        PARAMS * 4,
        begin.elapsed().as_secs_f32()
    );
    let mut rng = Rng(812314557);
    let mut net = Model(from_fn(|i| {
        let (n, k) = if i < Model::SECOND {
            (INPUT, i)
        } else {
            (WIDTH, i - Model::SECOND)
        };
        if k % (n + 1) == n {
            0.
        } else {
            (rng.unit() - 0.5) * (6. / n as f32).sqrt()
        }
    }));
    let (mut m, mut v) = ([0f32; PARAMS], [0f32; PARAMS]);
    let mut best = f32::INFINITY;
    let mut step = 0i32;
    let mut chosen = 0;
    println!(
        "zero predictor dev MAE {:.3} dB",
        validation(&Model([0.; PARAMS]), &val)
    );
    let start = Instant::now();
    for epoch in 1..=EPOCHS {
        for i in (1..data.len()).rev() {
            let j = rng.int() % (i + 1);
            data.swap(i, j)
        }
        for batch in data.chunks(BATCH) {
            let mut grad = [0f32; PARAMS];
            for ex in batch {
                accumulate(&net, ex, &mut grad)
            }
            step += 1;
            let lr = 0.002 * (1.0 - 0.9 * (epoch - 1) as f32 / EPOCHS as f32);
            let rate = lr * (1. - 0.999f32.powi(step)).sqrt() / (1. - 0.9f32.powi(step));
            for i in 0..PARAMS {
                let g = grad[i] / batch.len() as f32;
                m[i] = 0.9 * m[i] + 0.1 * g;
                v[i] = 0.999 * v[i] + 0.001 * g * g;
                net.0[i] -= rate * m[i] / (v[i].sqrt() + 1e-8);
            }
        }
        let error = validation(&net, &val);
        assert!(error.is_finite());
        if error < best {
            best = error;
            chosen = epoch;
            fs::write(
                "trained.f32le",
                net.0
                    .into_iter()
                    .flat_map(f32::to_le_bytes)
                    .collect::<Vec<_>>(),
            )
            .unwrap();
        }
        println!(
            "epoch {epoch} dev envelope MAE {error:.3} dB, elapsed {:.2}s",
            start.elapsed().as_secs_f32()
        );
    }
    println!(
        "chosen epoch {chosen} with {best:.3} dB dev MAE. Train {:.3}s total {:.3}s",
        start.elapsed().as_secs_f32(),
        begin.elapsed().as_secs_f32()
    );
}
