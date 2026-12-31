//! Paired errors from evaluate. The unit of replication is the recording.
//! Reject incomplete panels, inconsistent dry data and repeated track/case keys.
use air_training::{CASES, CSV_HEADER, tracks};
use std::{
    collections::{BTreeMap, BTreeSet},
    env, fs,
    path::Path,
};

// Near-empty reference bands make relative magnitude error unstable.
// Keep these clips for the separate weak-treble edit check.
const TREBLE_DB: f64 = -55.;

#[derive(Debug)]
struct Case<'a> {
    id: &'a str,
    condition: &'a str,
    // Match time origins, clean energy and decoded errors across reports.
    alignment: [f64; 3],
    ref8: f64,
    ref12: f64,
    dry: [f64; 2],
    wet: [f64; 2],
    delta_db: f64,
    overflows: usize,
}
fn number(s: &str) -> f64 {
    let v = s.parse::<f64>().unwrap();
    assert!(v.is_finite());
    v
}

fn read<'a>(data: &'a str, split: &str, tracks: &BTreeSet<String>) -> Vec<Case<'a>> {
    let mut lines = data.lines();
    assert_eq!(lines.next(), Some(CSV_HEADER));
    let mut keys = BTreeSet::new();
    let rows: Vec<_> = lines
        .map(|line| {
            let cols: Vec<_> = line.split(',').collect();
            assert_eq!(cols.len(), 18);
            assert_eq!(cols[0], split);
            let (id, condition) = (cols[1], cols[2]);
            assert!(tracks.contains(id) && CASES.contains(&condition));
            assert!(keys.insert((id, condition)), "duplicate {id} {condition}");
            Case {
                id,
                condition,
                alignment: [number(cols[3]), number(cols[4]), number(cols[5])],
                ref8: number(cols[12]),
                ref12: number(cols[15]),
                dry: [number(cols[13]), number(cols[16])],
                wet: [number(cols[14]), number(cols[17])],
                delta_db: number(cols[8]),
                overflows: cols[10].parse().unwrap(),
            }
        })
        .collect();
    assert!(!tracks.is_empty());
    assert_eq!(rows.len(), tracks.len() * CASES.len(), "incomplete panel");
    rows
}

fn median(mut x: Vec<f64>) -> f64 {
    x.sort_by(f64::total_cmp);
    (x[x.len() / 2] + x[(x.len() - 1) / 2]) * 0.5
}

fn report(rows: &[Case], condition: &str, band: usize) {
    // Use the same reference screen for both bands so the populations match.
    let selected = rows.iter().filter(|r| {
        r.ref12 >= TREBLE_DB
            && match condition {
                "all" => r.condition != "clean",
                "encoded" => r.condition != "clean" && !r.condition.starts_with("lp"),
                _ => r.condition == condition,
            }
    });
    let mut dry = Vec::new();
    let mut wet = Vec::new();
    let mut delta = Vec::new();
    let mut by_id = BTreeMap::new();
    for r in selected {
        let change = r.dry[band] - r.wet[band];
        dry.push(r.dry[band]);
        wet.push(r.wet[band]);
        delta.push(change);
        let entry = by_id.entry(r.id).or_insert((0., 0usize));
        entry.0 += change;
        entry.1 += 1;
    }
    let n = delta.len();
    if n == 0 {
        return;
    }
    let better = delta.iter().filter(|&&d| d >= 1.).count();
    let worse = delta.iter().filter(|&&d| d <= -1.).count();
    let mean = delta.iter().sum::<f64>() / n as f64;
    let least = delta.iter().copied().fold(f64::INFINITY, f64::min);
    println!(
        "{condition:<12} {:>2} {n:>4}  {:>6.2}  {:>6.2}  {:>6.2}  {mean:>6.2} {least:>7.2}   {better}/{}/{}",
        8 + 4 * band,
        median(dry),
        median(wet),
        median(delta),
        n - better - worse,
        worse
    );
    if matches!(condition, "all" | "encoded") && by_id.len() > 1 {
        let mut range = (f64::INFINITY, f64::NEG_INFINITY);
        for &(sum, count) in by_id.values() {
            let other = (mean * n as f64 - sum) / (n - count) as f64;
            range = (range.0.min(other), range.1.max(other));
        }
        println!(
            "  {} recordings, {} improved on average, leave-one-recording-out mean range {:.2} to {:.2} pp",
            by_id.len(),
            by_id.values().filter(|&&(v, _)| v > 0.).count(),
            range.0,
            range.1
        );
        let means: Vec<_> = by_id
            .values()
            .map(|(sum, count)| sum / *count as f64)
            .collect();
        let (lo, hi) = interval(&means);
        println!(
            "  vs dry, mean of recording gains {:+.3} pp, recording bootstrap 2.5–97.5% [{lo:+.3}, {hi:+.3}]",
            means.iter().sum::<f64>() / means.len() as f64
        );
    }
}

/// Resample whole recordings. Codecs made from the same excerpt are
/// correlated. A sensitivity interval does not test audibility or preference.
fn interval(means: &[f64]) -> (f64, f64) {
    assert!(!means.is_empty());
    let mut seed = 0xcc052f1780f37177_u64;
    let mut draws: Vec<f64> = (0..10_000)
        .map(|_| {
            let mut s = 0.;
            for _ in means {
                seed ^= seed << 13;
                seed ^= seed >> 7;
                seed ^= seed << 17;
                let i = (u128::from(seed) * means.len() as u128) >> 64;
                s += means[i as usize];
            }
            s / means.len() as f64
        })
        .collect();
    draws.sort_by(f64::total_cmp);
    (draws[249], draws[9749])
}

type DryScores = BTreeMap<(String, String), ([f64; 3], f64, f64, [f64; 2])>;
fn dry_scores(rows: &[Case]) -> DryScores {
    rows.iter()
        .map(|r| {
            (
                (r.id.to_owned(), r.condition.to_owned()),
                (r.alignment, r.ref8, r.ref12, r.dry),
            )
        })
        .collect()
}

type Scores = BTreeMap<(String, String), [f64; 2]>;

fn compare(rows: &[Case], first: &Scores) {
    for b in [1, 0] {
        let mut by_id = BTreeMap::<&str, (f64, usize)>::new();
        for r in rows
            .iter()
            .filter(|r| r.condition != "clean" && r.ref12 >= TREBLE_DB)
        {
            let right = first[&(r.id.to_owned(), r.condition.to_owned())][b];
            let sum = by_id.entry(r.id).or_default();
            sum.0 += right - r.wet[b];
            sum.1 += 1;
        }
        if by_id.len() < 2 {
            continue;
        }
        let means: Vec<_> = by_id.values().map(|&(s, n)| s / n as f64).collect();
        let (lo, hi) = interval(&means);
        println!(
            "  vs first file, {}–20 kHz: {:+.3} pp, {}/{} recordings positive, recording bootstrap 2.5–97.5% [{:+.3}, {:+.3}]",
            8 + b * 4,
            means.iter().sum::<f64>() / means.len() as f64,
            means.iter().filter(|&&m| m > 0.).count(),
            means.len(),
            lo,
            hi
        );
    }
}

fn main() {
    let args: Vec<_> = env::args().collect();
    assert!(
        args.len() >= 4,
        "summarize MANIFEST SPLIT SCORES.csv [MORE.csv ...]"
    );
    let split = &args[2];
    let ids = tracks(Path::new(&args[1]))
        .into_iter()
        .filter(|t| t.split == *split)
        .map(|t| t.id)
        .collect::<BTreeSet<_>>();
    let mut expected = None;
    let mut first = None;
    for file in &args[3..] {
        let data = fs::read_to_string(file).unwrap();
        let rows = read(&data, split, &ids);
        let dry = dry_scores(&rows);
        if let Some(previous) = &expected {
            assert_eq!(&dry, previous, "dry data differs between files")
        } else {
            expected = Some(dry)
        }
        let clean: Vec<_> = rows.iter().filter(|r| r.condition == "clean").collect();
        let untouched = clean.iter().filter(|r| r.delta_db <= -240.).count();
        let altered = clean.iter().filter(|r| r.delta_db > -60.).count();
        let largest = clean
            .iter()
            .map(|r| r.delta_db)
            .fold(f64::NEG_INFINITY, f64::max);
        let weak = rows
            .iter()
            .filter(|r| r.ref12 < TREBLE_DB && r.condition != "clean")
            .map(|r| r.delta_db)
            .reduce(f64::max);
        let overflows = rows.iter().map(|r| r.overflows).sum::<usize>();
        println!("{file}  {} rows, {overflows} new sample overs", rows.len());
        println!(
            "  Clean {untouched}/{} at numerical floor, {altered} above -60 dB, largest edit {largest:.2} dB",
            clean.len()
        );
        if let Some(db) = weak {
            println!("  Largest edit on weak-treble variants {db:.2} dB");
        }
        let flagged: Vec<_> = rows
            .iter()
            .filter(|r| r.alignment[1].abs() > 2. || r.alignment[2] < 0.30)
            .collect();
        for row in flagged {
            println!(
                "  Check time origin for {} {} (lag {}, correlation {}). Retained.",
                row.id, row.condition, row.alignment[1], row.alignment[2]
            );
        }
        println!(
            "case         kHz    n     dry     wet  paired    mean   worst   better/small/worse"
        );
        for case in &CASES[1..] {
            report(&rows, case, 1);
        }
        for b in [1, 0] {
            report(&rows, "encoded", b);
            report(&rows, "all", b);
        }
        if let Some(first) = &first {
            compare(&rows, first);
        } else {
            first = Some(
                rows.iter()
                    .map(|r| ((r.id.to_owned(), r.condition.to_owned()), r.wet))
                    .collect::<Scores>(),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn order_statistics() {
        assert_eq!(median(vec![6., 2., 3., 4.]), 3.5);
        assert_eq!(median(vec![-8., 1., 0.]), 0.);
    }
    #[test]
    fn resampling_keeps_recordings_together() {
        assert_eq!(interval(&[0.; 18]), (0., 0.));
        assert_eq!(interval(&[-1., 1.]), (-1., 1.));
        let clips = [1., 1., 1., 1., 0., -0.5, 2.];
        let (lo, hi) = interval(&clips);
        assert!(lo < 0.75 && hi > 0.75);
        assert_eq!((lo, hi), interval(&clips));
    }
    #[test]
    fn later_panels_match_the_frozen_comparisons() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        for (panel, count, models) in [
            (
                "challenge",
                38,
                &[("revised", 167, 10), ("calibrated", 179, 4)][..],
            ),
            (
                "supplementary",
                44,
                &[("current", 213, 30), ("candidate", 208, 34)][..],
            ),
            (
                "independent",
                87,
                &[
                    ("original", 381, 26),
                    ("revised", 392, 21),
                    ("classic", 14, 0),
                ][..],
            ),
        ] {
            let manifest = root.join(format!("model/adaptive/{panel}.txt"));
            let ids = tracks(&manifest).into_iter().map(|t| t.id).collect();
            let mut dry = None;
            for &(model, wins, losses) in models {
                let path = root.join(format!("docs/results/adaptive/{model}-{panel}.csv"));
                let data = fs::read_to_string(path).unwrap();
                let rows = read(&data, "audit", &ids);
                assert_eq!(rows.len(), count * CASES.len());
                let baseline = dry_scores(&rows);
                if let Some(expected) = &dry {
                    assert_eq!(expected, &baseline);
                }
                dry = Some(baseline);
                let changes: Vec<_> = rows
                    .iter()
                    .filter(|r| r.condition != "clean" && r.ref12 >= TREBLE_DB)
                    .map(|r| r.dry[1] - r.wet[1])
                    .collect();
                assert_eq!(changes.iter().filter(|&&x| x >= 1.).count(), wins);
                assert_eq!(changes.iter().filter(|&&x| x <= -1.).count(), losses);
                assert_eq!(
                    rows.iter().map(|r| r.overflows).sum::<usize>(),
                    if model == "classic" { 67 } else { 0 }
                );
            }
        }
    }

    #[test]
    fn frozen_panels_are_complete() {
        let manifest = Path::new(env!("CARGO_MANIFEST_DIR")).join("../model/adaptive/sources.txt");
        let ids = tracks(&manifest)
            .into_iter()
            .filter(|t| t.split == "test")
            .map(|t| t.id)
            .collect::<BTreeSet<_>>();
        for name in ["adaptive", "classic", "linear"] {
            let path = manifest
                .parent()
                .unwrap()
                .join(format!("../../docs/results/adaptive/{name}.csv"));
            let data = fs::read_to_string(path).unwrap();
            let rows = read(&data, "test", &ids);
            assert_eq!(rows.len(), 26 * 16);
            let strong: Vec<_> = rows
                .iter()
                .filter(|r| r.condition != "clean" && r.ref12 >= TREBLE_DB)
                .collect();
            assert_eq!(strong.len(), 18 * 15);
            if name == "adaptive" {
                assert_eq!(
                    strong.iter().filter(|r| r.dry[1] - r.wet[1] >= 1.).count(),
                    146
                );
                assert_eq!(
                    strong.iter().filter(|r| r.dry[1] - r.wet[1] <= -1.).count(),
                    2
                );
                assert_eq!(rows.iter().map(|r| r.overflows).sum::<usize>(), 0);
            }
        }
    }
}
