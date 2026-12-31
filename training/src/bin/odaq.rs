//! Compare the existing desktop renderers with the ODAQ listening stimuli.
//! Published listener scores always refer to the input. No training, no network.
//! See training/studies/odaq.md for licenses and reproduction instructions.
#[path = "odaq/quality.rs"]
mod quality;
use air_training::{
    RATE, alignment,
    metric::{measure, render},
};
use hifi_curve::Stereo;
use rayon::prelude::*;
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    env, fs,
    io::{self, Write},
    path::Path,
    process::{Command, Stdio},
    thread,
};

const SIZE: u64 = 1_048_071_792;
const SHA: &str = "ef9004e2bce5876c6c8b1f44e211d9d9f9400fb736b17ddc7a649b40a50cd025";
const BASE: &str = "ODAQ/ODAQ_listening_test";
// Fixed by ODAQ v1's detailed license sheet. Omit every NC source.
const PANELS: &[&str] = &[
    "DE_CosmosLandromat_remix1_LD6",
    "DE_CosmosLandromat_remix3_LD3",
    "DE_ElephantsDream_LD0",
    "DE_Meridian_remix1_LD3",
    "DE_Meridian_remix2_LD6",
    "DE_SitaSings_remix1_LD0",
    "DE_SitaSings_remix2_LD6",
    "LP_11_guitar",
    "LP_23_jazz",
    "PE_27_castanets",
    "PE_39_clapping",
    "SH_04_choral",
    "SH_13_glockenspiel",
    "TM_01b_trumpet",
    "TM_02_violin",
    "UN_20c_accordion",
    "UN_21_violin",
];
const CONDITIONS: [&str; 8] = ["Ref", "LP3.5", "LP7", "Q1", "Q2", "Q3", "Q4", "Q5"];
const SCORES: usize = 26;
const HEADER: &str = "panel,condition,process,input_mean,renderer,frames,lag,correlation,log_dry_db,log_wet_db,delta_db,delta_peak,new_overflows,low_delta_db,ref8_db,dry8_error_pct,wet8_error_pct,ref12_db,dry12_error_pct,wet12_error_pct";

fn verified(path: &Path) -> bool {
    let Ok(mut file) = fs::File::open(path) else {
        return false;
    };
    if !file
        .metadata()
        .is_ok_and(|m| m.is_file() && m.len() == SIZE)
    {
        return false;
    }
    let mut hash = Sha256::new();
    io::copy(&mut file, &mut hash).is_ok_and(|n| n == SIZE)
        && format!("{:x}", hash.finalize()) == SHA
}
fn member(zip: &Path, name: &str) -> Vec<u8> {
    let result = Command::new("unzip")
        .env_remove("UNZIP")
        .env_remove("UNZIPOPT")
        .arg("-p")
        .arg(zip)
        .arg(format!("{BASE}/{name}"))
        .output()
        .expect("unzip is required");
    assert!(
        result.status.success() && !result.stdout.is_empty(),
        "missing ODAQ member {name}"
    );
    result.stdout
}
fn decode(bytes: &[u8]) -> Vec<Stereo> {
    let mut job = Command::new("ffmpeg")
        .args([
            "-nostdin",
            "-v",
            "error",
            "-xerror",
            "-protocol_whitelist",
            "pipe",
            "-threads",
            "1",
            "-f",
            "wav",
            "-i",
            "pipe:0",
            "-map",
            "0:a:0",
            "-map_metadata",
            "-1",
            "-vn",
            "-ac",
            "2",
            "-ar",
            "48000",
            "-filter_threads",
            "1",
            "-threads",
            "1",
            "-f",
            "f32le",
            "pipe:1",
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("FFmpeg is required");
    let mut input = job.stdin.take().unwrap();
    let output = thread::scope(|scope| {
        scope.spawn(move || input.write_all(bytes).expect("send WAV to FFmpeg"));
        job.wait_with_output().unwrap()
    });
    assert!(output.status.success(), "could not decode ODAQ stimulus");
    let (frames, tail) = output.stdout.as_chunks::<8>();
    assert!(tail.is_empty() && (RATE..=RATE * 60).contains(&frames.len()));
    let result: Vec<_> = frames
        .iter()
        .map(|p| {
            [
                f32::from_le_bytes(p[..4].try_into().unwrap()),
                f32::from_le_bytes(p[4..].try_into().unwrap()),
            ]
        })
        .collect();
    assert!(result.as_flattened().iter().all(|x| x.is_finite()));
    result
}

type Ratings<'a> = BTreeMap<(&'a str, &'a str), (&'a str, f64)>;

// ODAQ v1 has no quoted or free-form fields in this table. Do not
// export individual ratings or any listener identifiers.
fn ratings(csv: &str) -> Ratings<'_> {
    let mut it = csv.lines();
    assert_eq!(
        it.next(),
        Some("score,method,condition,process,item,subject")
    );
    let mut groups = BTreeMap::new();
    for line in it {
        let fields: Vec<_> = line.split(',').collect();
        let [score, method, condition, process, item, _] = fields.as_slice() else {
            panic!("bad score row")
        };
        if !PANELS.contains(item) {
            continue;
        }
        assert_eq!(item.split_once('_').unwrap().0, *method);
        assert!(CONDITIONS.contains(condition));
        assert!(
            process
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"_.".contains(&b))
        );
        let score = score.parse::<f64>().unwrap();
        assert!((0.0..=100.0).contains(&score));
        let g = groups
            .entry((*item, *condition))
            .or_insert((*process, 0., 0usize));
        assert_eq!(g.0, *process);
        g.1 += score;
        g.2 += 1;
    }
    assert_eq!(groups.len(), PANELS.len() * CONDITIONS.len());
    groups
        .into_iter()
        .map(|(k, (name, sum, n))| {
            assert_eq!(n, SCORES);
            (k, (name, sum / n as f64))
        })
        .collect()
}

fn panel(zip: &Path, item: &str, scores: &Ratings<'_>) -> Vec<String> {
    let audio = |name: &str| decode(&member(zip, &format!("{item}/{name}.wav")));
    let original = audio("reference");
    let mut results = Vec::new();
    for condition in CONDITIONS {
        let (process, mean) = scores[&(item, condition)];
        let damaged;
        let input = if condition == "Ref" {
            assert_eq!(process, "reference");
            &original
        } else {
            damaged = audio(process);
            &damaged
        };
        let len = original.len().min(input.len());
        assert!(original.len().abs_diff(input.len()) <= RATE / 10);
        let (clean, dry) = (&original[..len], &input[..len]);
        let (lag, corr) = alignment(clean, dry);
        for model in ["air2", "film"] {
            let wet = render(dry, model == "film");
            let [before, after] = quality::band_distance(clean, dry, &wet);
            let fields = measure(clean, dry, &wet);
            results.push(format!("{item},{condition},{process},{mean:.6},{model},{len},{lag},{corr:.4},{before:.6},{after:.6},{fields}"));
        }
    }
    results
}
#[derive(Clone, Debug, PartialEq)]
struct Row {
    rating: f64,
    dry: [f64; 3],
    wet: [f64; 3],
    edit: f64,
    overs: usize,
    lag: isize,
    correlation: f64,
    reference: f64,
}
impl Row {
    fn uncertain_alignment(&self) -> bool {
        self.lag.abs() > 2 || self.correlation < 0.30
    }
}
type Table<'a> = BTreeMap<(&'a str, &'a str, &'a str), Row>;
fn parse(csv: &str) -> Table<'_> {
    let mut lines = csv.lines();
    assert_eq!(lines.next(), Some(HEADER));
    let mut rows = BTreeMap::new();
    let mut inputs = BTreeMap::new();
    for line in lines {
        let f: Vec<_> = line.split(',').collect();
        assert_eq!(f.len(), 20);
        let (item, case, model) = (f[0], f[1], f[4]);
        assert!(
            PANELS.contains(&item)
                && CONDITIONS.contains(&case)
                && matches!(model, "air2" | "film")
        );
        let common = [2, 3, 5, 6, 7, 8, 14, 15, 17, 18].map(|k| f[k]);
        assert_eq!(*inputs.entry((item, case)).or_insert(common), common);
        let num = |i: usize| {
            let v = f[i].parse::<f64>().unwrap();
            assert!(v.is_finite());
            v
        };
        let row = Row {
            rating: num(3),
            dry: [num(18), num(15), num(8)],
            wet: [num(19), num(16), num(9)],
            edit: num(10),
            overs: f[12].parse().unwrap(),
            lag: f[6].parse().unwrap(),
            correlation: num(7),
            reference: num(17),
        };
        assert!((0.0..=100.0).contains(&row.rating));
        if case == "Ref" {
            assert_eq!(row.dry, [0.; 3]);
        }
        assert!(rows.insert((item, case, model), row).is_none());
    }
    assert_eq!(rows.len(), 2 * PANELS.len() * CONDITIONS.len());
    rows
}

fn report(rows: &Table<'_>) {
    let mean = |v: &[f64]| v.iter().sum::<f64>() / v.len() as f64;
    println!("Input associations only. No listener rated either renderer.");
    for cases in [&CONDITIONS[..], &CONDITIONS[3..]] {
        for (i, measure) in ["12-20 kHz", "8-20 kHz", "40 Hz-20 kHz log bands"]
            .iter()
            .enumerate()
        {
            let mut correlations = Vec::new();
            let mut aligned = Vec::new();
            for &item in PANELS {
                let subset = cases.iter().map(|&case| &rows[&(item, case, "air2")]);
                let flagged = subset.clone().any(Row::uncertain_alignment);
                let rating: Vec<_> = subset.clone().map(|row| row.rating).collect();
                let estimate: Vec<_> = subset.map(|row| -row.dry[i]).collect();
                if let Some(r) = quality::spearman(&rating, &estimate) {
                    correlations.push(r);
                    if !flagged {
                        aligned.push(r);
                    }
                }
            }
            if !correlations.is_empty() {
                println!(
                    "{:>2} stimuli, {measure}, {} panels, mean within-panel rank correlation {:+.4}",
                    cases.len(),
                    correlations.len(),
                    mean(&correlations)
                );
                if !aligned.is_empty() && aligned.len() < correlations.len() {
                    println!(
                        "  {} complete unflagged panels {:+.4}",
                        aligned.len(),
                        mean(&aligned)
                    );
                }
            }
        }
    }
    for model in ["air2", "film"] {
        let select = |cases: &[&str]| {
            rows.iter()
                .filter(|((_, c, m), _)| *m == model && cases.contains(c))
                .map(|(_, row)| row)
                .collect::<Vec<_>>()
        };
        let original = select(&CONDITIONS[..1]);
        println!(
            "{model} clean controls at the numerical floor {}/{}, {} edits above -60 dB",
            original.iter().filter(|r| r.edit <= -240.).count(),
            original.len(),
            original.iter().filter(|r| r.edit > -60.).count()
        );
        let all = select(&CONDITIONS);
        println!(
            "{} sample overs, {} alignment flags, {} weak-treble cases retained",
            all.iter().map(|r| r.overs).sum::<usize>(),
            all.iter().filter(|r| r.uncertain_alignment()).count(),
            all.iter().filter(|r| r.reference < -55.).count()
        );
        for (title, cases) in [
            ("anchors", &CONDITIONS[1..3]),
            ("processed", &CONDITIONS[3..]),
        ] {
            let batch = select(cases);
            let edited = batch.iter().filter(|r| r.edit > -240.).count();
            for (b, metric) in ["12-20 pp", "8-20 pp", "log bands dB"].iter().enumerate() {
                let values: Vec<_> = batch.iter().map(|r| r.dry[b] - r.wet[b]).collect();
                let extra = if b < 2 {
                    let better = values.iter().filter(|&&v| v >= 1.).count();
                    let worse = values.iter().filter(|&&v| v <= -1.).count();
                    format!(" • >=1 pp better {better} worse {worse}")
                } else {
                    String::new()
                };
                println!(
                    "{model} {title} {edited}/{} edited. {metric} mean {:+.5}{extra}",
                    values.len(),
                    mean(&values)
                );
            }
        }
    }
}

fn main() {
    let args: Vec<_> = env::args_os().collect();
    assert_eq!(
        args.len(),
        3,
        "odaq score ODAQ.zip | odaq report results.csv"
    );
    let path = Path::new(&args[2]);
    if args[1] == "report" {
        report(&parse(&fs::read_to_string(path).unwrap()));
        return;
    }
    assert_eq!(args[1], "score");
    let zip = path.canonicalize().expect("local ODAQ v1 archive");
    assert!(verified(&zip), "ODAQ v1 ZIP size or SHA-256 mismatch");
    let data = member(&zip, "ODAQ_results.csv");
    let scores = ratings(std::str::from_utf8(&data).unwrap());
    let results: Vec<_> = PANELS
        .par_iter()
        .map(|item| panel(&zip, item, &scores))
        .collect();
    println!("{HEADER}");
    for row in results.into_iter().flatten() {
        println!("{row}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;
    #[test]
    fn published_inputs_pair_exactly_across_models_including_failed_cases() {
        let csv = include_str!("../../../docs/results/adaptive/odaq.csv");
        let rows = parse(csv);
        assert_eq!(rows.len(), 272);
        for model in ["air2", "film"] {
            let cases: Vec<_> = rows.iter().filter(|((_, _, m), _)| *m == model).collect();
            assert_eq!(
                cases
                    .iter()
                    .filter(|(_, r)| r.uncertain_alignment())
                    .count(),
                7
            );
            assert!(
                cases
                    .iter()
                    .all(|(_, r)| r.overs == 0 && r.reference >= -55.)
            );
            assert_eq!(
                cases
                    .iter()
                    .filter(|((_, c, _), r)| *c == "Ref" && r.edit > -60.)
                    .count(),
                1
            );
            let jazz = &rows[&("LP_23_jazz", "Q4", model)];
            assert!(jazz.dry[0] - jazz.wet[0] < -70. && !jazz.uncertain_alignment());
            let guitar = &rows[&("LP_11_guitar", "Q4", model)];
            assert!(guitar.wet[2] > guitar.dry[2]);
        }
        let broken = csv.replacen("LP_11_guitar", "LP_23_jazz", 1);
        assert!(std::panic::catch_unwind(|| parse(&broken)).is_err());
    }

    #[test]
    fn reject_incomplete_inputs() {
        assert!(!verified(
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("Cargo.toml")
                .as_path()
        ));
        assert!(std::panic::catch_unwind(|| parse(HEADER)).is_err());
        assert!(
            std::panic::catch_unwind(|| ratings("score,method,condition,process,item,subject"))
                .is_err()
        );
        assert_eq!(PANELS.iter().collect::<BTreeSet<_>>().len(), PANELS.len());
    }
}
