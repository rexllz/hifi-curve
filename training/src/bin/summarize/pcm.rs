//! Audit the three reported low sampling rates on the frozen regression panels.
use super::{CSV_HEADER, Case, TREBLE_DB, dry_scores, interval, median, parse, tracks};
use std::{
    collections::{BTreeMap, BTreeSet},
    fmt::Write,
    fs,
    path::Path,
};

const RATES: [&str; 3] = ["lp8", "lp11", "lp16"];
const MODES: [&str; 2] = ["bundled", "film"];
const SETTINGS: [&str; 3] = ["original", "control", "specialist"];

// Each file contains the same score format with two extra grouping keys.
fn separate(data: &str) -> BTreeMap<(&str, &str), String> {
    let mut lines = data.lines();
    assert_eq!(
        lines.next().unwrap(),
        format!("renderer,setting,{CSV_HEADER}")
    );
    let mut reports = BTreeMap::new();
    for line in lines {
        let (mode, row) = line.split_once(',').unwrap();
        let (option, row) = row.split_once(',').unwrap();
        assert!(MODES.contains(&mode) && SETTINGS.contains(&option));
        let report = reports
            .entry((mode, option))
            .or_insert_with(|| format!("{CSV_HEADER}\n"));
        writeln!(report, "{row}").unwrap();
    }
    assert_eq!(
        reports.len(),
        MODES.len() * SETTINGS.len(),
        "missing setting"
    );
    reports
}

fn limits(rows: &[Case]) -> (usize, f64) {
    let overs = rows.iter().map(|r| r.overflows).sum();
    let weak = rows
        .iter()
        .filter(|r| r.ref12 < TREBLE_DB)
        .map(|r| r.delta_db)
        .reduce(f64::max)
        .expect("missing weak controls");
    (overs, weak)
}

fn compare(out: &mut String, panel: &str, mode: &str, option: &str, a: &[Case], z: &[Case]) {
    let (old_overs, old_weak) = limits(a);
    let (new_overs, new_weak) = limits(z);
    let index = a
        .iter()
        .map(|r| ((r.id, r.condition), r))
        .collect::<BTreeMap<_, _>>();
    let kept = z.iter().filter(|r| r.ref12 >= TREBLE_DB).count();
    let weak = z.len() - kept;
    for band in [1, 0] {
        let mut changes = BTreeMap::<&str, [Option<f64>; 3]>::new();
        let mut losses = [0usize; 2];
        let mut worst = [f64::INFINITY; 2];
        for r in z.iter().filter(|r| r.ref12 >= TREBLE_DB) {
            let old = index[&(r.id, r.condition)];
            let i = RATES.iter().position(|&c| c == r.condition).unwrap();
            changes.entry(r.id).or_default()[i] = Some(old.wet[band] - r.wet[band]);
            for (j, item) in [old, r].iter().enumerate() {
                let gain = item.dry[band] - item.wet[band];
                worst[j] = worst[j].min(gain);
                losses[j] += usize::from(gain <= -1.);
            }
        }
        let n = changes.len();
        assert!(n >= 2);
        assert_eq!(
            n * RATES.len(),
            kept,
            "inconsistent reference within recording"
        );
        let means = changes
            .values()
            .map(|x| x.iter().flatten().sum::<f64>() / RATES.len() as f64)
            .collect::<Vec<_>>();
        let mean = means.iter().sum::<f64>() / n as f64;
        let (lo, hi) = interval(&means);
        let [lp8, lp11, lp16] = [0, 1, 2]
            .map(|i: usize| changes.values().map(|row| row[i].unwrap()).sum::<f64>() / n as f64);
        let gains = changes
            .into_values()
            .flatten()
            .flatten()
            .collect::<Vec<_>>();
        let min = gains.iter().copied().reduce(f64::min).unwrap();
        let mid = median(gains);
        let [old_loss, new_loss] = losses;
        let [old_worst, new_worst] = worst;
        let mean_ok = if panel == "recheck" {
            lo > 0.
        } else {
            mean >= 0.
        };
        let pass = mean_ok
            && new_loss <= old_loss
            && new_worst >= old_worst - 1.
            && min >= -1.5
            && new_overs <= old_overs
            && new_weak <= old_weak + 1.;
        let khz = 8 + band * 4;
        writeln!(out, "{panel},{mode},{option},{khz},{n},{kept},{weak},{mean:.6},{lo:.6},{hi:.6},{mid:.6},{lp8:.6},{lp11:.6},{lp16:.6},{old_loss},{new_loss},{old_worst:.6},{new_worst:.6},{min:.6},{old_overs},{new_overs},{old_weak:.4},{new_weak:.4},{pass}").unwrap();
    }
}

pub(super) fn summary(manifests: &Path, results: &Path) -> String {
    let panel = |name: &str| tracks(&manifests.join(format!("{name}.txt")));
    let mut prior: Vec<_> = panel("sources")
        .into_iter()
        .filter(|t| matches!(t.split.as_str(), "test" | "reserve"))
        .collect();
    for p in ["supplementary", "independent", "challenge", "context"] {
        prior.extend(panel(p));
    }
    let mut seen = BTreeSet::new();
    let mut out = String::from(
        "group,renderer,setting,band_khz,recordings,eligible_cases,weak_cases,mean_pp,lo_pp,hi_pp,median_pp,lp8_pp,lp11_pp,lp16_pp,old_losses,new_losses,old_worst_pp,new_worst_pp,paired_min_pp,old_overs,new_overs,old_weak_db,new_weak_db,pass\n",
    );
    for (name, list, count) in [
        ("recheck", prior, 264),
        ("treble", panel("treble"), 37),
        ("instruments", panel("instruments"), 69),
    ] {
        assert_eq!(list.len(), count);
        let ids = list.into_iter().map(|t| t.id).collect::<BTreeSet<_>>();
        assert_eq!(ids.len(), count);
        assert!(ids.iter().all(|id| seen.insert(id.clone())));
        let data = fs::read_to_string(results.join(format!("pcm-{name}.csv"))).unwrap();
        let reports = separate(&data);
        let read = |m, s| parse(&reports[&(m, s)], "audit", &ids, &RATES);
        let expected = dry_scores(&read(MODES[0], SETTINGS[0]));
        for mode in MODES {
            let original = read(mode, SETTINGS[0]);
            assert_eq!(dry_scores(&original), expected, "inconsistent modes");
            for &option in &SETTINGS[1..] {
                let rows = read(mode, option);
                assert_eq!(dry_scores(&rows), expected, "inconsistent dry data");
                compare(&mut out, name, mode, option, &original, &rows);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn declared_pcm_results_match_frozen_rows() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let results = root.join("docs/results/adaptive");
        let rendered = summary(&root.join("model/adaptive"), &results);
        let saved = fs::read_to_string(results.join("pcm-audit.csv")).unwrap();
        assert_eq!(rendered, saved);
    }
}
