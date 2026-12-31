//! Offline, deterministic-order fitting. Playback needs neither GEMM nor Rayon.
use air_training::{ROW, Track, feature_path, tracks};
#[cfg(feature = "wide")]
use hifi_curve::adaptive::WIDE as WIDTH;
#[cfg(not(feature = "wide"))]
use hifi_curve::adaptive::WIDTH;
use hifi_curve::adaptive::{INPUT, OUTPUT, TARGETS, probability};
use rayon::prelude::*;
use sha2::{Digest, Sha256};
use std::{env, fs, path::Path, time::Instant};
#[cfg(feature = "gpu")]
#[path = "fit/gpu.rs"]
mod gpu;
#[path = "fit/modifiers.rs"]
mod modifiers;
use modifiers::Modifiers;

const BATCH: usize = 2048;
const EPOCHS: usize = 16;
const SEED: u64 = 20127348991;
fn learning_rate(lr: f32, step: usize) -> f32 {
    lr * (1. - 0.999f32.powi(step as i32)).sqrt() / (1. - 0.9f32.powi(step as i32))
}

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn symmetric(&mut self) -> f32 {
        (self.next() >> 40) as f32 / 8388608. - 1.
    }
}

#[derive(Default, Clone, Copy)]
struct Dataset {
    ahead: bool,
    balanced: bool,
    guarded: bool,
}

fn load(
    root: &Path,
    manifest: &[Track],
    split: &str,
    recipe: Dataset,
    key: &mut Sha256,
) -> Vec<[f32; ROW]> {
    assert!(matches!(split, "train" | "dev"));
    let mut data = Vec::new();
    for track in manifest.iter().filter(|t| t.split == split) {
        let bytes = fs::read(feature_path(root, track, recipe.ahead)).expect("run extract first");
        key.update((bytes.len() as u64).to_le_bytes());
        key.update(&bytes);
        assert!(bytes.len().is_multiple_of(ROW * 4) && !bytes.is_empty());
        let rows = bytes.as_chunks::<{ 4 * ROW }>().0;
        // Keep a long recording from dominating the shuffled batches. Pick
        // an evenly spaced subset across conditions, never repeat short clips.
        let count = if split == "train" && recipe.balanced {
            rows.len().min(BATCH * 8)
        } else {
            rows.len()
        };
        for index in 0..count {
            let row = &rows[index * rows.len() / count];
            let mut values = [0.; ROW];
            for (v, b) in values.iter_mut().zip(row.as_chunks::<4>().0) {
                *v = f32::from_le_bytes(*b);
            }
            assert!(values.iter().all(|v| v.is_finite()));
            if split == "train" && recipe.guarded {
                // Penalize guessing a deficit where the clean target itself
                // is extremely quiet. Leave the dev scoring targets unchanged.
                for i in 0..TARGETS {
                    let db = 24. * values[INPUT + i] - 42.;
                    values[INPUT + TARGETS + i] *= ((db + 64.) / 18.).clamp(0., 1.);
                }
            }
            data.push(values);
        }
    }
    assert!(!data.is_empty());
    data
}

fn multiply([m, n, k]: [usize; 3], a: &[f32], at: bool, b: &[f32], bt: bool, out: &mut [f32]) {
    assert_eq!(a.len(), m * k);
    assert_eq!(b.len(), k * n);
    assert_eq!(out.len(), m * n);
    let (ac, ar) = if at { (m, 1) } else { (1, k) };
    let (bc, br) = if bt { (k, 1) } else { (1, n) };
    // SAFETY: all three lengths are checked above for contiguous row-major
    // storage. Transposing swaps strides, the output slice is exclusive.
    unsafe {
        gemm::gemm(
            m,
            n,
            k,
            out.as_mut_ptr(),
            1,
            n as isize,
            false,
            a.as_ptr(),
            ac as isize,
            ar as isize,
            b.as_ptr(),
            bc as isize,
            br as isize,
            0.,
            1.,
            false,
            false,
            false,
            gemm::Parallelism::Rayon(0),
        );
    }
}

struct Layer {
    cols: usize,
    outputs: usize,
    w: Vec<f32>,
    grad: Vec<f32>,
    m: Vec<f32>,
    v: Vec<f32>,
}
impl Layer {
    fn init(cols: usize, outputs: usize, rng: &mut Rng) -> Self {
        let len = (cols + 1) * outputs;
        let mut w = vec![0.; len];
        let limit = (if outputs == OUTPUT { 1. } else { 6. } / cols as f32).sqrt();
        for a in &mut w[..cols * outputs] {
            *a = limit * rng.symmetric();
        }
        if outputs == OUTPUT {
            w[cols * outputs + TARGETS..].fill(-2.);
        }
        Self {
            cols,
            outputs,
            w,
            grad: vec![0.; len],
            m: vec![0.; len],
            v: vec![0.; len],
        }
    }
    fn apply(&self, x: &[f32], y: &mut [f32]) {
        let (c, d) = (self.cols, self.outputs);
        let (weights, bias) = self.w.split_at(c * d);
        multiply([x.len() / c, d, c], x, false, weights, false, y);
        y.par_chunks_mut(d * 128).for_each(|block| {
            for row in block.chunks_exact_mut(d) {
                for (v, b) in row.iter_mut().zip(bias) {
                    *v += b;
                }
                if d != OUTPUT {
                    for v in row {
                        *v = v.max(*v * 0.05);
                    }
                }
            }
        });
    }
    fn back(&mut self, x: &[f32], dy: &[f32], dx: Option<&mut [f32]>) {
        let (c, d) = (self.cols, self.outputs);
        let n = x.len() / c;
        let (grad, bias) = self.grad.split_at_mut(c * d);
        multiply([c, d, n], x, true, dy, false, grad);
        bias.fill(0.);
        for row in dy.chunks_exact(d) {
            for (a, g) in bias.iter_mut().zip(row) {
                *a += *g;
            }
        }
        if let Some(dx) = dx {
            multiply([n, c, d], dy, false, &self.w[..c * d], true, dx);
            dx.par_chunks_mut(32768)
                .zip(x.par_chunks(32768))
                .for_each(|(g, y)| {
                    for (v, h) in g.iter_mut().zip(y) {
                        if *h < 0. {
                            *v *= 0.05;
                        }
                    }
                });
        }
    }
    fn update(&mut self, scale: f32, eta: f32, decay: f32) {
        // AdamW, including the small bias vectors. Use identical parameter
        // order in the fitter, the portable matrix-vector kernel and export.
        self.w
            .par_chunks_mut(8192)
            .zip(self.grad.par_chunks(8192))
            .zip(self.m.par_chunks_mut(8192))
            .zip(self.v.par_chunks_mut(8192))
            .for_each(|(((w, g), m), v)| {
                for j in 0..w.len() {
                    let z = (scale * g[j]).clamp(-1., 1.);
                    m[j] = m[j] * 0.9 + z * 0.1;
                    v[j] = v[j] * 0.999 + z * z * 0.001;
                    w[j] = w[j] * (1. - decay) - eta * m[j] / (v[j].sqrt() + 1e-8);
                }
            });
    }
}
struct Fit {
    layers: Vec<Layer>,
    states: Vec<Vec<f32>>,
    deltas: Vec<Vec<f32>>,
    expected: Vec<f32>,
}
impl Fit {
    fn new(linear: bool) -> Self {
        let mut rng = Rng(SEED);
        let sizes: &[usize] = if linear {
            &[INPUT, OUTPUT]
        } else {
            &[INPUT, WIDTH, WIDTH, WIDTH, OUTPUT]
        };
        let layers = sizes
            .windows(2)
            .map(|w| Layer::init(w[0], w[1], &mut rng))
            .collect();
        let buffers = || sizes.iter().map(|&n| vec![0.; n * BATCH]).collect();
        Self {
            layers,
            states: buffers(),
            deltas: buffers(),
            expected: vec![0.; OUTPUT * BATCH],
        }
    }
    fn forward(&mut self, n: usize, dropout_step: Option<usize>) {
        for (i, l) in self.layers.iter().enumerate() {
            let (left, right) = self.states.split_at_mut(i + 1);
            let values = &mut right[0][..n * l.outputs];
            l.apply(&left[i][..n * l.cols], values);
            if l.outputs != OUTPUT
                && let Some(step) = dropout_step
            {
                modifiers::mask(values, i, step);
            }
        }
    }
    fn step(
        &mut self,
        data: &[[f32; ROW]],
        indices: &[usize],
        step: usize,
        lr: f32,
        options: Modifiers,
    ) {
        let n = indices.len();
        for (j, &i) in indices.iter().enumerate() {
            self.states[0][j * INPUT..][..INPUT].copy_from_slice(&data[i][..INPUT]);
            self.expected[j * OUTPUT..][..OUTPUT].copy_from_slice(&data[i][INPUT..]);
        }
        if options.augment {
            modifiers::augment(
                &mut self.states[0][..n * INPUT],
                &mut self.expected[..n * OUTPUT],
                step,
            );
        }
        self.forward(n, options.dropout.then_some(step));
        let pred = self.states.last().unwrap();
        let grad = self.deltas.last_mut().unwrap();
        for j in 0..n {
            for i in 0..TARGETS {
                let a = j * OUTPUT + i;
                let b = a + TARGETS;
                let need = self.expected[b];
                grad[a] = (pred[a] - self.expected[a]).clamp(-0.25, 0.25) * (1. + 1.5 * need);
                if options.weighted {
                    // Give larger deficits in energetic bands more influence.
                    // Limit the weight to keep quiet missing bands in the loss.
                    grad[a] *= 1. + 0.75 * need * self.expected[a].clamp(-1., 1.);
                }
                grad[b] = 0.18 * (probability(pred[b]) - need);
            }
        }
        let eta = learning_rate(lr, step);
        for (i, l) in self.layers.iter_mut().enumerate().rev() {
            let (left, right) = self.deltas.split_at_mut(i + 1);
            l.back(
                &self.states[i][..n * l.cols],
                &right[0][..n * l.outputs],
                (i != 0).then(|| &mut left[i][..n * l.cols]),
            );
            if options.dropout && i != 0 {
                modifiers::mask(&mut left[i][..n * l.cols], i - 1, step);
            }
            l.update(1. / n as f32, eta, lr * 0.01);
        }
    }
    fn eval(&mut self, data: &[[f32; ROW]]) -> [f64; 4] {
        let (mut mae, mut damaged, mut weight, mut brier) = (0., 0., 0., 0.);
        for chunk in data.chunks(BATCH) {
            for (x, row) in self.states[0]
                .as_chunks_mut::<INPUT>()
                .0
                .iter_mut()
                .zip(chunk)
            {
                x.copy_from_slice(&row[..INPUT]);
            }
            self.forward(chunk.len(), None);
            for (y, example) in self
                .states
                .last()
                .unwrap()
                .as_chunks::<OUTPUT>()
                .0
                .iter()
                .zip(chunk)
            {
                for i in 0..TARGETS {
                    let d = f64::from((y[i] - example[INPUT + i]).abs()) * 24.;
                    let p = f64::from(example[INPUT + TARGETS + i]);
                    mae += d;
                    damaged += d * p;
                    weight += p;
                    brier += (f64::from(probability(y[i + TARGETS])) - p).powi(2);
                }
            }
        }
        let count = (data.len() * TARGETS) as f64;
        let a = mae / count;
        let b = damaged / weight.max(1.);
        let c = brier / count;
        [a, b, c, 0.3 * a + 0.7 * b + 12. * c]
    }
    fn bytes(&self) -> Vec<u8> {
        self.layers
            .iter()
            .flat_map(|l| l.w.iter().flat_map(|v| v.to_le_bytes()))
            .collect()
    }
    fn checkpoint(&self, dir: &Path, history: &History, key: &[u8]) {
        let mut bytes = Vec::new();
        bytes.extend_from_slice(key);
        bytes.extend_from_slice(&(history.epoch as u64).to_le_bytes());
        bytes.extend_from_slice(&history.best.to_le_bytes());
        for l in &self.layers {
            for v in [&l.w, &l.m, &l.v] {
                bytes.extend(v.iter().flat_map(|x| x.to_le_bytes()));
            }
        }
        bytes.extend_from_slice(&history.checkpoint);
        bytes.extend_from_slice(history.metrics.as_bytes());
        fs::write(dir.join("state.tmp"), bytes).unwrap();
        fs::rename(dir.join("state.tmp"), dir.join("state.bin")).unwrap();
        history.publish(dir);
    }
    fn restore(&mut self, dir: &Path, key: &[u8]) -> History {
        let bytes = fs::read(dir.join("state.bin")).unwrap();
        assert_eq!(&bytes[..key.len()], key, "state and data mismatch");
        let mut rest = &bytes[key.len()..];
        let epoch = u64::from_le_bytes(rest[..8].try_into().unwrap()) as usize;
        let best = f64::from_le_bytes(rest[8..16].try_into().unwrap());
        rest = &rest[16..];
        for l in &mut self.layers {
            for v in [&mut l.w, &mut l.m, &mut l.v] {
                let len = v.len() * 4;
                for (a, b) in v.iter_mut().zip(rest[..len].as_chunks::<4>().0) {
                    *a = f32::from_le_bytes(*b);
                }
                rest = &rest[len..];
            }
        }
        let (checkpoint, metrics) = rest.split_at(self.layers.iter().map(|l| l.w.len() * 4).sum());
        let history = History {
            epoch,
            best,
            checkpoint: checkpoint.to_vec(),
            metrics: String::from_utf8(metrics.to_vec()).unwrap(),
        };
        assert!(best.is_finite() && history.metrics.lines().count() == epoch + 1);
        history.publish(dir);
        history
    }
}

// One authoritative state per completed epoch. A resume also repairs the
// two convenience exports if interrupted between the file renames.
struct History {
    epoch: usize,
    best: f64,
    checkpoint: Vec<u8>,
    metrics: String,
}
impl History {
    fn publish(&self, dir: &Path) {
        for (name, data) in [
            ("best.f32le", self.checkpoint.as_slice()),
            ("metrics.csv", self.metrics.as_bytes()),
        ] {
            fs::write(dir.join("export.tmp"), data).unwrap();
            fs::rename(dir.join("export.tmp"), dir.join(name)).unwrap();
        }
    }
}

fn main() {
    let args: Vec<_> = env::args().collect();
    assert!(
        args.len() >= 4
            && args[4..].iter().all(|s| matches!(
                s.as_str(),
                "--linear"
                    | "--pilot"
                    | "--resume"
                    | "--gpu"
                    | "--cpu"
                    | "--auto"
                    | "--dropout"
                    | "--augment"
                    | "--ahead"
                    | "--balanced"
                    | "--guarded"
                    | "--weighted"
            )),
        "fit MANIFEST WORKDIR RUN_DIR [--linear] [--pilot] [--resume] [--auto|--cpu|--gpu] [--dropout] [--augment] [--ahead] [--balanced] [--guarded] [--weighted]"
    );
    let linear = args.iter().any(|s| s == "--linear");
    let pilot = args.iter().any(|s| s == "--pilot");
    let resume = args.iter().any(|s| s == "--resume");
    let mut backends = args[4..]
        .iter()
        .map(String::as_str)
        .filter(|s| matches!(*s, "--gpu" | "--cpu" | "--auto"));
    let backend = backends.next().unwrap_or("--auto");
    assert!(backends.next().is_none(), "select one training backend");
    let dropout = args.iter().any(|s| s == "--dropout");
    let augment = args.iter().any(|s| s == "--augment");
    let weighted = args[4..].iter().any(|s| s == "--weighted");
    let options = Modifiers {
        dropout,
        augment,
        weighted,
    };
    assert!(!dropout || !linear, "dropout requires hidden layers");
    assert!(
        backend != "--gpu" || cfg!(feature = "gpu"),
        "build fit with --features gpu"
    );
    let epochs = if pilot { 1 } else { EPOCHS };
    let root = Path::new(&args[2]);
    let out = Path::new(&args[3]);
    let mut manifest = tracks(Path::new(&args[1]));
    if pilot {
        manifest.truncate(12);
    }
    fs::create_dir_all(out).unwrap();
    let lock = fs::File::options()
        .create(true)
        .write(true)
        .truncate(false)
        .open(out.join("fit.lock"))
        .unwrap();
    lock.try_lock()
        .expect("a fitter already owns this run directory");
    assert!(
        resume
            || !["state.bin", "metrics.csv", "best.f32le"]
                .iter()
                .any(|file| out.join(file).exists()),
        "Use an empty directory or --resume"
    );
    let mut key = Sha256::new();
    key.update(b"air-fit-v2");
    key.update(fs::read(&args[1]).unwrap());
    key.update([linear as u8, pilot as u8]);
    if !linear && cfg!(feature = "wide") {
        key.update(b"wide-512");
    }
    if weighted {
        key.update(b"weighted");
    }
    if dropout {
        key.update(b"dropout");
    }
    if augment {
        key.update(b"augment");
    }
    let ahead = args[4..].iter().any(|s| s == "--ahead");
    if ahead {
        key.update(b"ahead");
    }
    let balanced = args[4..].iter().any(|s| s == "--balanced");
    let guarded = args[4..].iter().any(|s| s == "--guarded");
    if balanced {
        key.update(b"balanced-v1");
    }
    if guarded {
        key.update(b"guarded-v1");
    }
    let data = Dataset {
        ahead,
        balanced,
        guarded,
    };
    let train = load(root, &manifest, "train", data, &mut key);
    let dev = load(root, &manifest, "dev", data, &mut key);
    let key = key.finalize();
    let mut model = Fit::new(linear);
    let mut history = if resume {
        model.restore(out, &key)
    } else {
        History {
            epoch: 0,
            best: f64::INFINITY,
            checkpoint: Vec::new(),
            metrics: "epoch,mae_db,missing_mae_db,probability_mse,score,elapsed_s\n".into(),
        }
    };
    if history.epoch == epochs {
        println!("All {epochs} epochs complete. Restored best checkpoint and metrics.");
        return;
    }
    #[cfg(feature = "gpu")]
    let use_gpu =
        backend == "--gpu" || (backend == "--auto" && gpu::faster(&train, linear, options));
    #[cfg(not(feature = "gpu"))]
    let use_gpu = false;
    #[cfg(feature = "gpu")]
    let mut accelerator =
        use_gpu.then(|| gpu::Trainer::new(&model, options).expect("GPU initialization failed"));
    println!("Training on {}", if use_gpu { "Vulkan GPU" } else { "CPU" });
    let batches = train.len().div_ceil(BATCH);
    println!(
        "train={} dev={} params={} workers={} steps/epoch={batches}",
        train.len(),
        dev.len(),
        model.bytes().len() / 4,
        rayon::current_num_threads()
    );
    for epoch in history.epoch..epochs {
        let t = Instant::now();
        let mut rng = Rng(SEED + epoch as u64);
        let mut ids: Vec<_> = (0..train.len()).collect();
        for i in (1..ids.len()).rev() {
            ids.swap(i, (rng.next() % (i + 1) as u64) as usize);
        }
        for (i, batch) in ids.chunks(BATCH).enumerate() {
            let step = epoch * batches + i + 1;
            let phase = step as f32 / (epochs * batches) as f32;
            let peak = if linear { 0.0025 } else { 0.0008 };
            let lr = peak
                * (step as f32 / 120.).min(1.)
                * (0.55 + 0.45 * (std::f32::consts::PI * phase).cos());
            if use_gpu {
                #[cfg(feature = "gpu")]
                accelerator.as_mut().unwrap().step(&train, batch, step, lr);
            } else {
                model.step(&train, batch, step, lr, options);
            }
            if i == 31 || (i + 1) % 400 == 0 {
                println!(
                    "epoch {} step {}/{} {:.1}s",
                    epoch + 1,
                    i + 1,
                    batches,
                    t.elapsed().as_secs_f32()
                );
            }
        }
        #[cfg(feature = "gpu")]
        if let Some(gpu) = &accelerator {
            gpu.download(&mut model);
        }
        let [mae, missing, brier, score] = model.eval(&dev);
        assert!(score.is_finite());
        let row = format!(
            "{},{mae:.5},{missing:.5},{brier:.6},{score:.5},{:.2}",
            epoch + 1,
            t.elapsed().as_secs_f32()
        );
        if score < history.best {
            history.best = score;
            history.checkpoint = model.bytes();
        }
        history.metrics.push_str(&row);
        history.metrics.push('\n');
        history.epoch = epoch + 1;
        model.checkpoint(out, &history, &key);
        println!("{row} best {:.5}", history.best);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use hifi_curve::adaptive::{Network, parameter_count};
    #[test]
    fn training_matches_playback_layout() {
        let mut fit = Fit::new(false);
        let x = std::array::from_fn(|i| (i as f32 * 0.2).cos());
        fit.states[0][..INPUT].copy_from_slice(&x);
        fit.forward(1, None);
        let bytes = fit.bytes();
        assert_eq!(bytes.len(), parameter_count(WIDTH) * 4);
        let y = if cfg!(feature = "wide") {
            Network::decode_wide(&bytes)
        } else {
            Network::decode(&bytes)
        }
        .unwrap()
        .predict(&x);
        for (a, b) in fit.states.last().unwrap().iter().zip(y) {
            assert!((a - b).abs() < 1e-4);
        }
    }
    #[test]
    fn backward_transposes_and_sums() {
        let mut layer = Layer::init(2, 3, &mut Rng(1));
        layer.w[..6].copy_from_slice(&[1., 2., 3., 4., 5., 6.]);
        let mut dx = [0.; 4];
        layer.back(&[1., 2., 3., -4.], &[2., 0., 1., 1., 0., 1.], Some(&mut dx));
        assert_eq!(layer.grad, [5., 0., 4., 0., 0., -2., 3., 0., 2.]);
        assert_eq!(dx, [5., 14., 4., 0.5]);
    }
}
