//! Aligned pairs used only in the offline training workspace.
use hifi_curve::Stereo;
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeSet,
    fs,
    path::{Path, PathBuf},
};

pub mod metric;

pub const RATE: usize = 48000;
pub const SECONDS: usize = 20;
pub const EXTENDED_SECONDS: usize = 60;
pub const ROW: usize = hifi_curve::adaptive::INPUT + hifi_curve::adaptive::OUTPUT;
pub const CSV_HEADER: &str = "split,id,case,frames,lag,correlation,edge_hz,active_pct,delta_db,delta_peak,new_overflows,low_delta_db,ref8_db,dry8_error_pct,wet8_error_pct,ref12_db,dry12_error_pct,wet12_error_pct";

// A seekable container and decoder should preserve the time origin. Check
// the low band on a sparse grid so the fit never learns a decoder offset.
pub fn alignment(reference: &[Stereo], input: &[Stereo]) -> (isize, f64) {
    let end = reference.len().min(input.len()) - 512;
    let score = |lag: isize| {
        let mut xy = 0.;
        let mut xx = 0.;
        let mut yy = 0.;
        let step = (end / 2048).max(1);
        for t in (512..end).step_by(step) {
            let u = t.checked_add_signed(lag).unwrap();
            for c in 0..2 {
                let x = f64::from(reference[t][c] + reference[t + 1][c] + reference[t + 2][c]);
                let y = f64::from(input[u][c] + input[u + 1][c] + input[u + 2][c]);
                xx += x * x;
                yy += y * y;
                xy += x * y;
            }
        }
        xy / (xx * yy).sqrt().max(1e-20)
    };
    let zero = score(0);
    if zero > 0.95 {
        return (0, zero);
    }
    let mut best = (0, zero);
    for lag in [-256, -128, -64, -32, -2, -1, 1, 2, 32, 64, 128, 256] {
        let s = score(lag);
        if s > best.1 + 0.02 {
            best = (lag, s);
        }
    }
    best
}
pub const CASES: &[&str] = &[
    "clean",
    "mp348",
    "mp364",
    "mp396",
    "mp3128",
    "aac64",
    "aac96",
    "aac160",
    "opus48",
    "opus96",
    "vorbis",
    "aac96opus64",
    "mp364aac128",
    "lp8",
    "lp11",
    "lp16",
];

// Additional training conditions deliberately outside the fixed test panel.
pub const EXTRA: &[&str] = &["mp380", "aac80", "opus32", "lp_lo", "lp_hi", "lp_aac"];

pub fn variants(varied: bool) -> impl Iterator<Item = &'static str> {
    CASES
        .iter()
        .chain(if varied { EXTRA } else { &[] })
        .copied()
}

#[derive(Clone)]
pub struct Track {
    pub split: String,
    pub id: String,
    pub sha: String,
    pub path: String,
}
const SAMPLE_ROOT: &str = "https://theremin.music.uiowa.edu";
const ARCHIVE_ROOT: &str = "https://raw.githubusercontent.com/SoundSafari/CC0-1.0-Music/655388f987eacf6d08d73080fcc3e727f267bfde";

fn instrument_path(path: &str, page: &str) -> bool {
    let Some(suffix) = page
        .strip_prefix(SAMPLE_ROOT)
        .and_then(|p| p.strip_prefix('/'))
        .and_then(|p| p.strip_suffix(".html"))
    else {
        return false;
    };
    // Some campus media paths include spaces or an ampersand. Limit
    // escaping to those two characters and keep every path relative.
    let plain = path.replace("%20", " ").replace("%26", "&");
    suffix.to_ascii_lowercase().starts_with("mis")
        && suffix.bytes().all(|c| c.is_ascii_alphanumeric())
        && plain.starts_with("sound files/MIS/")
        && (plain.ends_with(".aif") || plain.ends_with(".aiff"))
        && !plain.contains("..")
        && plain
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"-_./ &".contains(&c))
}

impl Track {
    pub fn url(&self) -> String {
        let root = if self.id.starts_with("mis-") {
            SAMPLE_ROOT
        } else {
            ARCHIVE_ROOT
        };
        format!("{root}/{}", self.path)
    }
}

pub fn tracks(manifest: &Path) -> Vec<Track> {
    parse_tracks(&fs::read_to_string(manifest).expect("read manifest"))
}
fn parse_tracks(contents: &str) -> Vec<Track> {
    let mut ids = BTreeSet::new();
    let mut hashes = BTreeSet::new();
    let mut handles = BTreeSet::new();
    let mut canonical = BTreeSet::new();
    contents
        .lines()
        .filter(|s| !s.is_empty() && !s.starts_with('#'))
        .map(|s| {
            let f: Vec<_> = s.split_ascii_whitespace().collect();
            let [split, id, sha, path, page, ..] = f.as_slice() else {
                panic!("invalid manifest entry")
            };
            assert!(matches!(
                *split,
                "train" | "dev" | "test" | "reserve" | "audit"
            ));
            assert!(ids.insert(id.to_string()), "repeated recording");
            assert!(
                sha.len() == 64
                    && sha.bytes().all(|b| b.is_ascii_hexdigit())
                    && hashes.insert(sha.to_string())
            );
            if id.starts_with("mis-") {
                // Only the instrument audit may contain multiple takes by
                // one player. Its identifiers and media root are separate.
                assert_eq!(*split, "audit");
                assert_eq!(*id, format!("mis-{}", &sha[..16]));
                assert!(instrument_path(path, page), "unexpected sample path");
            } else {
                assert!(!id.is_empty() && id.bytes().all(|b| b.is_ascii_digit()));
                assert!(
                    path.starts_with(&format!("freesound.org/{id}__"))
                        && path
                            .bytes()
                            .all(|b| b.is_ascii_alphanumeric() || b"-_./".contains(&b))
                        && !path.contains("..")
                );
                assert!(
                    handles.insert(path.split("__").nth(1).unwrap().to_ascii_lowercase()),
                    "repeated uploader {id}"
                );
                assert!(
                    page.starts_with("https://freesound.org/people/")
                        && page.ends_with(&format!("/sounds/{id}/"))
                );
                assert!(
                    canonical.insert(page.split('/').nth(4).unwrap().to_ascii_lowercase()),
                    "repeated creator {id}"
                );
            }
            Track {
                split: split.to_string(),
                id: id.to_string(),
                sha: sha.to_string(),
                path: path.to_string(),
            }
        })
        .collect()
}
pub fn pcm(root: &Path, id: &str, name: &str) -> PathBuf {
    root.join("pairs").join(id).join(format!("{name}.pcm"))
}
// The marker binds each cached recording to the pinned source and to
// the decoder and recipe used by prepare. Publish it last.
pub fn pair_key(root: &Path, t: &Track) -> String {
    let marker = root.join("pairs").join(&t.id).join("complete");
    let stamp = fs::read_to_string(marker).expect("run prepare first");
    let (source, recipe) = stamp
        .split_once(' ')
        .expect("run prepare to update PCM cache");
    assert_eq!(source, t.sha, "cached recording changed, rerun prepare");
    let code = recipe.strip_suffix(" varied").unwrap_or(recipe);
    assert!(code == recipe || t.split == "train");
    assert_eq!(code.len(), 64);
    stamp
}

pub fn feature_path(root: &Path, t: &Track, ahead: bool) -> PathBuf {
    assert!(matches!(t.split.as_str(), "train" | "dev"));
    let mut key = Sha256::new();
    key.update(pair_key(root, t));
    key.update(include_bytes!("bin/extract.rs"));
    // Bump the schema for changes to the shared DSP feature definitions.
    key.update(b"air-features-v1");
    if ahead {
        key.update(b"ahead-8-v1");
    }
    root.join("features")
        .join(format!("{}-{}-{:x}", t.split, t.id, key.finalize()))
}

pub fn read(root: &Path, id: &str, name: &str) -> Vec<Stereo> {
    let bytes = fs::read(pcm(root, id, name)).unwrap_or_else(|e| panic!("{id} {name}: {e}"));
    assert!(bytes.len().is_multiple_of(8));
    let x: Vec<_> = bytes
        .as_chunks::<8>()
        .0
        .iter()
        .map(|b| {
            [
                f32::from_le_bytes(b[..4].try_into().unwrap()),
                f32::from_le_bytes(b[4..].try_into().unwrap()),
            ]
        })
        .collect();
    assert!(
        x.len() >= RATE
            && x.len() <= RATE * (EXTENDED_SECONDS + 2)
            && x.as_flattened().iter().all(|s| s.is_finite())
    );
    x
}

#[cfg(test)]
mod recipe_tests {
    use super::*;
    #[test]
    fn audit_panels_are_disjoint_and_recreate_the_hash_split() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../model/adaptive");
        let read = |name: &str| fs::read_to_string(dir.join(name)).unwrap();
        let base = read("sources.txt");
        let first = read("supplementary.txt");
        let last = read("independent.txt");
        // Reject repeated file hashes, IDs and handles (both archive and
        // source page) across the original partitions and all later panels.
        let challenge = read("challenge.txt");
        let context = read("context.txt");
        let treble = read("treble.txt");
        let narrow = read("narrow.txt");
        let all = parse_tracks(
            &[
                &base[..],
                &first,
                &last,
                &challenge,
                &context,
                &treble,
                &narrow,
            ]
            .join("\n"),
        );
        assert_eq!(all.len(), 286 + 44 + 87 + 38 + 40 + 37 + 48);
        let declared = parse_tracks(&narrow);
        assert_eq!(declared.len(), 48);
        assert!(declared.iter().all(|t| t.split == "audit"));
        assert!(declared.windows(2).all(|pair| pair[0].sha < pair[1].sha));
        assert_eq!(
            format!("{:x}", Sha256::digest(narrow.as_bytes())),
            "26a993587d5be99e617d168078c2144e6cdeb1819604692e827a7a08b569dffc"
        );
        let external = parse_tracks(&treble);
        assert_eq!(external.len(), 37);
        assert!(external.iter().all(|t| t.split == "audit"));
        assert!(external.windows(2).all(|pair| pair[0].sha < pair[1].sha));
        assert_eq!(
            format!("{:x}", Sha256::digest(treble.as_bytes())),
            "3d79e736d52c707417aeacc13ee9ef87262d18406ab6dae8076b7eeb50314852"
        );
        let fresh = parse_tracks(&context);
        assert_eq!(fresh.len(), 40);
        assert!(fresh.iter().all(|t| t.split == "audit"));
        assert!(fresh.windows(2).all(|pair| pair[0].sha < pair[1].sha));
        assert_eq!(
            format!("{:x}", Sha256::digest(context.as_bytes())),
            "b115bb2b2175dfd3fa346e4dea0243d63784d460cb8f1e4704a9b85bb9427873"
        );
        assert!(parse_tracks(&challenge).iter().all(|t| t.split == "audit"));
        assert_eq!(
            format!("{:x}", Sha256::digest(challenge.as_bytes())),
            "52527687600b1517255e038d15634bf9ac5fd6a4e0b318e45a1a4a823c536d4e"
        );
        let mut audit = parse_tracks(&first);
        assert_eq!(audit.len(), 44);
        let first_hashes: BTreeSet<_> = audit.iter().map(|t| t.sha.clone()).collect();
        audit.extend(parse_tracks(&last));
        assert_eq!(audit.len(), 131);
        audit.sort_by(|a, b| a.sha.cmp(&b.sha));
        for (i, track) in audit.iter().enumerate() {
            assert_eq!(track.split, "audit");
            assert_eq!(first_hashes.contains(&track.sha), i % 3 == 0);
        }
    }

    #[test]
    fn independent_instrument_audit() {
        let data = include_str!("../../model/adaptive/instruments.txt");
        assert_eq!(
            format!("{:x}", Sha256::digest(data.as_bytes())),
            "3ec89b7873dd424188188e1929f016b3a421d81d0b86a7ee99a2559662d9e9e6"
        );
        let samples = parse_tracks(data);
        assert_eq!(samples.len(), 69);
        assert!(
            samples
                .iter()
                .all(|s| s.split == "audit" && s.url().starts_with(SAMPLE_ROOT))
        );
    }

    #[test]
    fn instrument_samples_are_pinned_and_excluded_from_fit_partitions() {
        let digest = "b".repeat(64);
        let path = "sound%20files/MIS/Percussion/gongs%20%26%20tamtams/test-01.aif";
        let page = format!("{SAMPLE_ROOT}/MISexample.html");
        let row = format!("audit mis-{} {digest} {path} {page}", &digest[..16]);
        let tracks = parse_tracks(&row);
        assert_eq!(tracks[0].url(), format!("{SAMPLE_ROOT}/{path}"));
        for invalid in [
            row.replace("audit", "train"),
            row.replace("audit", "dev"),
            row.replace("mis-b", "mis-0"),
            row.replace("%26", "%2f"),
            row.replace("gongs", ".."),
            row.replace("aif", "wav"),
            row.replace("uiowa.edu", "uiowa.edu.invalid"),
        ] {
            assert!(std::panic::catch_unwind(|| parse_tracks(&invalid)).is_err());
        }
    }

    #[test]
    fn extra_training_variants_do_not_affect_the_evaluation_panel() {
        assert!(variants(false).eq(CASES.iter().copied()));
        assert_eq!(variants(true).count(), CASES.len() + EXTRA.len());
        assert_eq!(
            variants(true).collect::<BTreeSet<_>>().len(),
            variants(true).count()
        );
    }
}
