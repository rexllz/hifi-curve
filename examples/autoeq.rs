//! Offline compiler for an extracted AutoEq HeSuVi results directory.
//! No archive parser, network client or fitting code ships in the playback process.
#[path = "autoeq/refresh.rs"]
mod refresh;
use hifi_curve::{Engine, Profile};
use std::{
    collections::BTreeMap,
    env, fs,
    io::{self, Write},
    path::Path,
};
type Row = ([f64; 5], f64);

fn fit(text: &str, bank: &[[f64; 5]]) -> [i8; 5] {
    let rows: Vec<Row> = text
        .trim()
        .strip_prefix("GraphicEQ:")
        .unwrap()
        .split(';')
        .filter_map(|pair| {
            let (hz, db) = pair.trim().split_once(' ')?;
            let hz = hz.parse::<usize>().ok()?;
            let db = db.parse::<f64>().ok()?;
            assert!(db.is_finite());
            // Avoid extrapolating sub-bass and sharp high treble features.
            (60..=10500).contains(&hz).then(|| (bank[hz], db))
        })
        .collect();
    assert!(rows.len() > 60);
    let avg = rows.iter().map(|r| r.1).sum::<f64>() / rows.len() as f64;
    let mut gains = [0.; 5];
    // Regularized coordinate descent on the small-signal magnitude response.
    for _ in 0..12 {
        for j in 0..5 {
            let mut sum = 0.;
            let mut norm = 2.;
            for &(b, y) in &rows {
                let other = (0..5)
                    .filter(|&k| k != j)
                    .map(|k| b[k] * gains[k])
                    .sum::<f64>();
                sum += b[j] * (0.5 * (y - avg) - other);
                norm += b[j] * b[j];
            }
            gains[j] = (sum / norm).clamp(-2., 2.);
        }
    }
    gains.map(|v| (v * 4.).round() as i8)
}

fn bank() -> Vec<[f64; 5]> {
    // Sample the actual DSP at 48 kHz, so changes to Q are reflected on rebuild.
    let mut bank = vec![[0.; 5]; 10501];
    for j in 0..5 {
        let mut gains = [0.; 5];
        gains[j] = 0.1;
        let mut fx = Engine::new(48000, Profile::Eq).with_eq(gains);
        let h: Vec<_> = (0..2048)
            .map(|i| 2. * fx.process([if i == 0 { 0.5 } else { 0. }, 0.])[0] as f64)
            .collect();
        for (hz, band) in bank.iter_mut().enumerate() {
            let (s, c) = (std::f64::consts::TAU * hz as f64 / 48000.).sin_cos();
            let (mut re, mut im) = (0., 0.);
            for x in h.iter().rev() {
                (re, im) = (x + re * c - im * s, im * c + re * s);
            }
            band[j] = 200. * re.hypot(im).log10();
        }
    }
    bank
}

fn main() -> io::Result<()> {
    let arg = env::args()
        .nth(1)
        .expect("use --check, --refresh or an extracted eq directory");
    match arg.as_str() {
        "--refresh" | "--check" => refresh::run(arg == "--check"),
        _ => compile(Path::new(&arg), io::BufWriter::new(io::stdout().lock())),
    }
}

fn compile(root: &Path, mut out: impl Write) -> io::Result<()> {
    let valid = |path: &Path, is_dir: bool| -> io::Result<()> {
        let meta = path.symlink_metadata()?;
        let label = path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or_default();
        if label.is_empty()
            || label.chars().any(char::is_control)
            || (if is_dir {
                !meta.is_dir()
            } else {
                !meta.is_file() || meta.len() > 65536 || !label.ends_with(".txt")
            })
        {
            return Err(io::Error::other("unexpected archive entry"));
        }
        Ok(())
    };
    valid(root, true)?;
    let bank = bank();
    let mut index = BTreeMap::new();
    for dir in fs::read_dir(root)? {
        let dir = dir?;
        valid(&dir.path(), true)?;
        for file in fs::read_dir(dir.path())? {
            let file = file?.path();
            valid(&file, false)?;
            let brand = dir.file_name();
            let model = file.file_stem().unwrap().to_str().unwrap();
            let name = format!("{} {model}", brand.to_str().unwrap());
            let g = fit(&fs::read_to_string(&file)?, &bank);
            for label in [name.as_str(), model] {
                let key = key(label);
                if label == model
                    && (key.len() < 6
                        || !key.contains(|c: char| c.is_ascii_digit())
                        || !key.contains(|c: char| c.is_ascii_alphabetic()))
                {
                    continue;
                }
                let row = Some((name.clone(), g));
                let old = index.entry(key).or_insert_with(|| row.clone());
                if *old != row {
                    *old = None;
                }
            }
        }
    }
    for (key, row) in index {
        if let Some((name, g)) = row {
            writeln!(
                out,
                "{key}\t{name}\t{}",
                g.map(|x| (x as f32 / 4.).to_string()).join(",")
            )?;
        }
    }
    out.flush()
}
include!("../src/model_key.rs");
