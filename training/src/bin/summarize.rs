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
    let header = lines.next().expect("missing report header");
    let shapes = header == CSV_HEADER.replace("edge_hz,active_pct", "gate,qualified_pct");
    assert!(header == CSV_HEADER || shapes, "unknown report");
    let mut gate = None;
    let mut keys = BTreeSet::new();
    let rows: Vec<_> = lines
        .map(|line| {
            let cols: Vec<_> = line.split(',').collect();
            assert_eq!(cols.len(), 18);
            assert_eq!(cols[0], split);
            if shapes {
                assert!(matches!(cols[6], "open" | "soft" | "strong" | "strict"));
                assert_eq!(
                    *gate.get_or_insert(cols[6]),
                    cols[6],
                    "mixed confidence gates"
                );
            }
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

fn report(rows: &[Case], condition: &str, band: usize, detailed: bool) {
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
    if (detailed || matches!(condition, "all" | "encoded")) && by_id.len() > 1 {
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
        "summarize MANIFEST SPLIT [--cases] SCORES.csv [MORE.csv ...]"
    );
    let split = &args[2];
    let ids = tracks(Path::new(&args[1]))
        .into_iter()
        .filter(|t| t.split == *split)
        .map(|t| t.id)
        .collect::<BTreeSet<_>>();
    let mut expected = None;
    let mut first = None;
    let detailed = args[3] == "--cases";
    let files = &args[3 + usize::from(detailed)..];
    assert!(!files.is_empty(), "missing score file");
    for file in files {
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
            report(&rows, case, 1, detailed);
            if detailed {
                report(&rows, case, 0, true);
            }
        }
        for b in [1, 0] {
            report(&rows, "encoded", b, true);
            report(&rows, "all", b, true);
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
    fn a_shape_report_has_one_gate_for_the_whole_panel() {
        let mut report = CSV_HEADER.replace("edge_hz,active_pct", "gate,qualified_pct");
        for condition in CASES {
            report.push_str(&format!(
                "\naudit,124,{condition},900000,0,1,strong,0,-240,0,0,-240,-20,0,0,-32,0,0"
            ));
        }
        let ids = BTreeSet::from(["124".to_owned()]);
        assert_eq!(read(&report, "audit", &ids).len(), CASES.len());
        let mixed = report.replacen(",strong,", ",soft,", 1);
        assert!(std::panic::catch_unwind(|| read(&mixed, "audit", &ids)).is_err());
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
    fn recheck_covers_each_earlier_audit_recording() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let ids = ["supplementary", "independent", "challenge", "context"]
            .into_iter()
            .flat_map(|name| tracks(&root.join(format!("model/adaptive/{name}.txt"))))
            .map(|t| t.id)
            .collect();
        let result =
            fs::read_to_string(root.join("docs/results/adaptive/severity-regression.csv")).unwrap();
        let rows = read(&result, "audit", &ids);
        assert_eq!(rows.len(), 209 * CASES.len());
        for (b, failures) in [5, 8].into_iter().enumerate() {
            assert_eq!(
                rows.iter()
                    .filter(|r| r.condition != "clean"
                        && r.ref12 >= TREBLE_DB
                        && r.wet[b] - r.dry[b] >= 1.)
                    .count(),
                failures
            );
        }
    }

    #[test]
    fn projection_check_retains_both_impulsive_failures() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let panel = |name: &str| tracks(&root.join(format!("model/adaptive/{name}.txt")));
        let mut recheck: Vec<_> = panel("sources")
            .into_iter()
            .filter(|t| matches!(t.split.as_str(), "test" | "reserve"))
            .collect();
        for p in ["supplementary", "independent", "challenge", "context"] {
            recheck.extend(panel(p));
        }
        let mut seen = BTreeSet::new();
        for (name, list, count, above, failures) in [
            ("recheck", recheck, 264, 2, [0, 1]),
            ("treble", panel("treble"), 37, 0, [0, 0]),
            ("instruments", panel("instruments"), 69, 0, [1, 1]),
        ] {
            let ids = list.into_iter().map(|t| t.id).collect::<BTreeSet<_>>();
            assert_eq!(ids.len(), count);
            assert!(ids.iter().all(|id| seen.insert(id.clone())));
            let path = root.join(format!("docs/results/adaptive/distribution-{name}.csv"));
            let data = fs::read_to_string(path).unwrap();
            let rows = read(&data, "audit", &ids);
            assert!(rows.iter().all(|r| r.overflows == 0));
            assert_eq!(
                rows.iter()
                    .filter(|r| r.condition == "clean" && r.delta_db > -60.)
                    .count(),
                above
            );
            for (b, n) in failures.into_iter().enumerate() {
                let mut worse = 0;
                for r in rows
                    .iter()
                    .filter(|r| r.condition != "clean" && r.ref12 >= TREBLE_DB)
                {
                    if r.wet[b] - r.dry[b] >= 1. {
                        assert_eq!(r.condition, "opus96");
                        assert_eq!(r.alignment[1], 0.);
                        worse += 1;
                    }
                }
                assert_eq!(worse, n);
            }
        }
    }

    #[test]
    fn later_panels_match_the_frozen_comparisons() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        for (panel, count, models) in [
            ("treble", 37, &[("severity", 31, 0)][..]),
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
