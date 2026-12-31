//! Read-only index. Only the routing process links this table.
use std::cmp::Ordering;
include!("model_key.rs");

const DATA: &str = include_str!("../data/autoeq.tsv");
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Match {
    pub key: &'static str,
    pub name: &'static str,
    pub weights: &'static str,
}

pub fn lookup(label: &str) -> Option<Match> {
    if label.is_empty() || label.len() > 256 {
        return None;
    }
    let query = key(label);
    let mut rest = DATA;
    while !rest.is_empty() {
        // Search at line boundaries without allocating or scanning the entire table.
        let start = rest.as_bytes()[..rest.len() / 2]
            .iter()
            .rposition(|&b| b == b'\n')
            .map_or(0, |i| i + 1);
        let (line, after) = rest[start..].split_once('\n')?;
        let (k, values) = line.split_once('\t')?;
        match query.as_str().cmp(k) {
            Ordering::Less => rest = &rest[..start],
            Ordering::Greater => rest = after,
            Ordering::Equal => {
                let (name, weights) = values.split_once('\t')?;
                return Some(Match {
                    key: k,
                    name,
                    weights,
                });
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn every_entry_is_sorted_searchable_and_bounded() {
        let mut last = "";
        for line in DATA.lines() {
            let k = line.split_once('\t').unwrap().0;
            assert!(last < k);
            let m = lookup(k).unwrap();
            assert_eq!(m.key, k);
            assert!(
                hifi_curve::eq::parse(m.weights)
                    .unwrap()
                    .iter()
                    .all(|v| v.abs() <= 2.)
            );
            last = k;
        }
    }
    #[test]
    fn never_match_part_of_a_label() {
        assert_eq!(
            lookup("wh 1000-XM4").unwrap().name,
            lookup("Sony WH-1000XM4").unwrap().name
        );
        assert!(lookup("Sony WH-1000XM4").is_some());
        for s in [
            "WH-1000XM4 Plus",
            "Audio Output",
            "Unknown DAC 77777",
            "X",
            "",
        ] {
            assert_eq!(lookup(s), None);
        }
    }
}
