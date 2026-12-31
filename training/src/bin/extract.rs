//! Cache current or lookahead features for train and dev only. No test or reserve audio
//! enters the fitter, the training loss, or checkpoint selection.
use air_training::{ROW, Track, alignment, feature_path, pair_key, read, tracks, variants};
use hifi_curve::{
    adaptive::{Context, History, Observation, Predictions, START, TARGETS},
    neural::{FLOOR, HOP, N, Stft},
};
use rayon::prelude::*;
use std::{
    env,
    fs::{self, File},
    io::{BufWriter, Write},
    path::Path,
};

fn label(clean: &Observation, damaged: &Observation) -> Predictions {
    let ramp = |v: f32| v.clamp(0., 1.);
    let mut y = [0.; TARGETS * 2];
    for i in 0..TARGETS {
        let b = START + i;
        let now = clean.db[b] - damaged.db[b];
        let sustained = clean.smooth_db[b] - damaged.smooth_db[b];
        y[i] = (clean.db[b] + 42.) / 24.;
        // Evidence for a significant deficit with an audible-level target.
        // Sustained evidence reduces false triggers from isolated transients.
        y[i + TARGETS] = ramp((now - 4.) / 10.)
            * ramp((sustained - 3.) / 9.)
            * ramp((clean.smooth_db[b] + 68.) / 14.);
    }
    y
}
fn process(root: &Path, track: &Track, ahead: bool) {
    let id = &track.id;
    let dst = feature_path(root, track, ahead);
    if fs::metadata(&dst).is_ok_and(|m| m.len() > 0 && m.len().is_multiple_of((4 * ROW) as u64)) {
        return;
    }
    let tmp = dst.with_extension("part");
    let mut file = BufWriter::with_capacity(1024 * 1024, File::create(&tmp).unwrap());
    let clean = read(root, id, "clean");
    let mut fft = Stft::default();
    let mut history = History::default();
    let reference: Vec<_> = clean
        .windows(N)
        .step_by(HOP)
        .map(|frame| history.observe(&fft.analyze(frame)))
        .collect();
    let mut count = 0;
    let stride = if track.split == "dev" { 16 } else { 10 };
    let varied = pair_key(root, track).ends_with(" varied");
    for (index, case) in variants(varied).enumerate() {
        let x = read(root, id, case);
        let (lag, score) = alignment(&clean, &x);
        // A one or two sample phase shift can result from codec filtering.
        // Omit weak/offset pairs without trying to slide them toward the reference.
        if lag.abs() > 2 || score < 0.30 {
            eprintln!("excluded {id} {case} lag {lag} score {score:.3}");
            continue;
        }
        let mut h = History::default();
        let mut context = ahead.then(Context::default);
        let skip = if ahead { Context::HOPS } else { 0 };
        for (step, frame) in x.windows(N).step_by(HOP).enumerate() {
            let mut spectrum = fft.analyze(frame);
            if let Some(ctx) = &mut context {
                ctx.rotate(&mut spectrum);
            }
            let Some(j) = step.checked_sub(skip) else {
                continue;
            };
            let Some(target) = reference.get(j) else {
                break;
            };
            let mut z = h.observe(&spectrum);
            if (j + 3 * index) % stride != 0 || target.level < FLOOR || z.level < FLOOR {
                continue;
            }
            if let Some(ctx) = &context {
                ctx.apply(&mut z.input);
            }
            let label = label(target, &z);
            let mut bytes = [0u8; 4 * ROW];
            for (dst, v) in bytes
                .as_chunks_mut::<4>()
                .0
                .iter_mut()
                .zip(z.input.iter().chain(&label))
            {
                *dst = v.to_le_bytes();
            }
            file.write_all(&bytes).unwrap();
            count += 1;
        }
    }
    file.flush().unwrap();
    assert!(count > 0);
    fs::rename(tmp, dst).unwrap();
    println!("{} {id} {count}", track.split);
}
fn main() {
    let args: Vec<_> = env::args().collect();
    let ahead = args.get(3).is_some_and(|s| s == "--ahead");
    assert!(
        args.len() == 3 || (ahead && args.len() == 4),
        "extract MANIFEST WORKDIR [--ahead]"
    );
    let root = Path::new(&args[2]);
    fs::create_dir_all(root.join("features")).unwrap();
    tracks(Path::new(&args[1]))
        .par_iter()
        .filter(|t| matches!(t.split.as_str(), "train" | "dev"))
        .for_each(|track| process(root, track, ahead));
}
