//! One atomic curve for all workers in a transient preview. The host owns
//! the file. Only a controller that has checked the preview's arguments
//! writes to it. A status query never maps a name supplied by the graph.
use crate::{
    eq,
    runtime::{Words, open_private},
};
use std::{
    hash::{BuildHasher, RandomState},
    io::{self, Write},
    os::unix::fs::FileExt,
    path::{Path, PathBuf},
    sync::atomic::Ordering,
};
use tempfile::{NamedTempFile, TempPath};

pub const ARG: &str = "--live-eq=";
pub const CAPABILITY: &str = "live-eq: true";

// Five 12-bit slots plus a tag. A step of 1/400 dB exactly covers the
// slider, presets and hundredths. Finer settings take the normal launch
// path instead of being rounded to a different curve.
const SCALE: f64 = 400.;
const ZERO: u64 = 1600;
const AUTO: u64 = 0xa << 60;
const MANUAL: u64 = 0xb << 60;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Curve(u64);
impl Curve {
    pub fn parse(input: Option<&str>) -> Option<Self> {
        let Some(input) = input else {
            return Some(Self(AUTO));
        };
        let mut word = MANUAL;
        for (i, db) in eq::parse(input).ok()?.into_iter().enumerate() {
            let value = (db * SCALE).round();
            if value / SCALE != db {
                return None;
            }
            word |= ((value as i64 + ZERO as i64) as u64) << (12 * i);
        }
        Self::decode(word)
    }
    fn decode(word: u64) -> Option<Self> {
        (word == AUTO
            || (word >> 60 == MANUAL >> 60
                && (0..5).all(|i| (word >> (12 * i)) & 0xfff <= ZERO * 2)))
        .then_some(Self(word))
    }
    pub fn manual(self) -> Option<[f64; 5]> {
        (self.0 != AUTO).then(|| {
            std::array::from_fn(|i| (((self.0 >> (12 * i)) & 0xfff) as f64 - ZERO as f64) / SCALE)
        })
    }
    pub fn text(self) -> Option<String> {
        self.manual().map(|v| v.map(|g| g.to_string()).join(","))
    }
}

/// A unique file name for this launch, never an authorization mechanism.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Session(u64);

impl Session {
    pub fn fresh() -> Self {
        Self(RandomState::new().hash_one(std::process::id()))
    }
    pub fn parse(text: &str) -> Option<Self> {
        (text.len() == 16
            && text
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)))
        .then(|| Self(u64::from_str_radix(text, 16).unwrap()))
    }
    pub fn name(self) -> String {
        format!("{:016x}", self.0)
    }
    fn path(self, dir: &Path) -> PathBuf {
        dir.join(format!("curve-{}", self.name()))
    }
    // Publish a fully initialized word. Never truncate another mapping,
    // even if the previous host was terminated abnormally.
    pub fn create(self, dir: &Path, curve: Curve) -> io::Result<TempPath> {
        let mut file = NamedTempFile::new_in(dir)?;
        file.write_all(&curve.0.to_ne_bytes())?;
        let path = self.path(dir);
        file.persist_noclobber(&path)?;
        TempPath::try_from_path(path)
    }
    pub fn read(self, dir: &Path) -> io::Result<Curve> {
        let mut bytes = [0; Words::<1>::SIZE];
        open_private(&self.path(dir), bytes.len(), false)?.read_exact_at(&mut bytes, 0)?;
        Curve::decode(u64::from_ne_bytes(bytes)).ok_or_else(invalid)
    }
    pub fn connect(self, dir: &Path) -> io::Result<Control> {
        let file = open_private(&self.path(dir), Words::<1>::SIZE, true)?;
        let control = Control(Words::map(&file)?);
        control.current().ok_or_else(invalid)?;
        Ok(control)
    }
}
fn invalid() -> io::Error {
    io::Error::other("Invalid EQ session")
}

pub struct Control(Words<1>);
impl Control {
    pub fn current(&self) -> Option<Curve> {
        Curve::decode(self.0.get()[0].load(Ordering::Acquire))
    }
    pub fn update(&self, old: Curve, next: Curve) -> io::Result<()> {
        self.0.get()[0]
            .compare_exchange(old.0, next.0, Ordering::AcqRel, Ordering::Acquire)
            .map(|_| ())
            .map_err(|_| io::Error::other("EQ changed. Refresh the controls."))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn precise_curves_never_round_for_the_fast_path() {
        for text in [
            "-4,-1.375,0,2.5,4",
            "-0.01,0.0025,0.3,0.9,-3.985",
            "0,0,0,0,0",
        ] {
            let item = Curve::parse(Some(text)).unwrap();
            assert_eq!(item.manual().unwrap(), eq::parse(text).unwrap());
            assert_eq!(item.text().as_deref(), Some(text));
        }
        assert!(Curve::parse(None).unwrap().manual().is_none());
        for bad in [
            "0.0001,0,0,0,0",
            "0.3333333,0,0,0,0",
            "0,0,0,0,4.1",
            "NaN,0,0,0,0",
        ] {
            assert!(Curve::parse(Some(bad)).is_none());
        }
        for bad in [0, AUTO | 1, MANUAL | 3201, MANUAL | (4095 << 48), u64::MAX] {
            assert!(Curve::decode(bad).is_none());
        }
    }
    #[test]
    fn one_atomic_change_reaches_existing_and_later_outputs() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        let id = Session::fresh();
        let auto = Curve::parse(None).unwrap();
        let next = Curve::parse(Some("2,0,-1,0.5,1")).unwrap();
        let owner = id.create(dir, auto).unwrap();
        assert_eq!(Session::parse(&id.name()), Some(id));
        assert!(id.create(dir, next).is_err());
        let first = id.connect(dir).unwrap();
        let writer = id.connect(dir).unwrap();
        assert_eq!(first.current(), Some(auto));
        writer.update(auto, next).unwrap();
        assert_eq!(first.current(), Some(next));
        assert_eq!(id.read(dir).unwrap(), next);
        let later = id.connect(dir).unwrap();
        assert_eq!(later.current(), Some(next));
        assert!(writer.update(auto, next).is_err());
        writer.update(next, auto).unwrap();
        assert_eq!(later.current(), Some(auto));
        drop(owner);
        assert!(id.connect(dir).is_err());
        assert_eq!(first.current(), Some(auto));
    }
    #[test]
    fn reject_aliases_and_unsafe_files() {
        use std::{
            fs,
            os::unix::fs::{PermissionsExt, symlink},
        };
        for text in [
            "1234",
            "0123456789abcdef0",
            "../234567890abcd",
            "+123456789abcdef",
            "AAAAAAAAAAAAAAAA",
        ] {
            assert!(Session::parse(text).is_none());
        }
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        let id = Session::fresh();
        let other = Session::fresh();
        let file = id.create(dir, Curve::parse(None).unwrap()).unwrap();
        symlink(&file, other.path(dir)).unwrap();
        assert!(other.connect(dir).is_err());
        assert!(other.read(dir).is_err());
        fs::set_permissions(&file, fs::Permissions::from_mode(0o640)).unwrap();
        assert!(id.connect(dir).is_err());
        assert!(id.read(dir).is_err());
        fs::set_permissions(&file, fs::Permissions::from_mode(0o600)).unwrap();
        fs::hard_link(&file, dir.join("duplicate")).unwrap();
        assert!(id.connect(dir).is_err());
    }
}
