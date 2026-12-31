//! Paired errors from evaluate. The unit of replication is the recording.
//! Reject incomplete panels, inconsistent dry data and repeated track/case keys.
use air_training::{CASES, CSV_HEADER, tracks};
use std::{
    collections::{BTreeMap, BTreeSet},
    env, fs,
    path::Path,
};

#[derive(Debug)]
struct Case<'a> {
    id: &'a str,
    condition: &'a str,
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
        r.ref12 >= -55.
            && if condition == "all" {
                r.condition != "clean"
            } else {
                r.condition == condition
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
    if condition == "all" && by_id.len() > 1 {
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
    for file in &args[3..] {
        let data = fs::read_to_string(file).unwrap();
        let rows = read(&data, split, &ids);
        let dry: BTreeMap<_, _> = rows
            .iter()
            .map(|r| ((r.id.to_owned(), r.condition.to_owned()), (r.ref12, r.dry)))
            .collect();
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
            .filter(|r| r.ref12 < -55. && r.condition != "clean")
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
        println!(
            "case         kHz    n     dry     wet  paired    mean   worst   better/small/worse"
        );
        for case in &CASES[1..] {
            report(&rows, case, 1);
        }
        for b in [1, 0] {
            report(&rows, "all", b);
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
                .filter(|r| r.condition != "clean" && r.ref12 >= -55.)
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
