//! Two anonymous words in a private, per-worker runtime file. The first is
//! written by the graph observer and the second by the audio callback. No
//! samples, application names, device IDs or history are stored here.
use crate::live::{Report, Route};
use std::{
    env,
    fs::{File, OpenOptions},
    io,
    os::unix::{
        fs::{FileExt, MetadataExt, OpenOptionsExt},
        io::AsRawFd,
    },
    path::{Path, PathBuf},
    ptr::NonNull,
    sync::atomic::{AtomicU64, Ordering},
};
use tempfile::NamedTempFile;

pub const ENV: &str = "HIFI_CURVE_AIR_METER";
const PREFIX: &str = "air2-";
// One renderer per private meter. An old worker rejects this prefix rather
// than silently running the five-millisecond model under a long-delay label.
const FILM_PREFIX: &str = "film-";
const CLASSIC_PREFIX: &str = "air1-";
const EQ_PREFIX: &str = "eq-";
// These two bits in the existing report word were zero on earlier workers.
// The low 32 bits keep their Air meaning, including the absent-report value.
const GUARD_AVAILABLE: u64 = 1 << 32;
const GUARD_RECENT: u64 = 1 << 33;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Reading {
    pub route: Route,
    pub air: Option<Report>,
    pub peak_guard_recent: Option<bool>,
}
const RANDOM: usize = 14;
const REV: u32 = 54;
const DATA: u64 = (1 << REV) - 1;
#[repr(C)]
struct Words {
    route: AtomicU64,
    report: AtomicU64,
}
const SIZE: usize = size_of::<Words>();

/// The callback must tag its result with the graph it actually processed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ticket(u64);

impl Ticket {
    pub fn route(self) -> Route {
        Route::decode(self.0)
    }
}

pub fn runtime() -> io::Result<PathBuf> {
    env::var_os("PIPEWIRE_RUNTIME_DIR")
        .or_else(|| env::var_os("XDG_RUNTIME_DIR"))
        .map(PathBuf::from)
        .filter(|p| p.is_absolute() && p.is_dir())
        .map(|p| p.join("hifi-curve"))
        .ok_or_else(|| {
            io::Error::other("a PipeWire session with an absolute runtime directory is required")
        })
}

fn valid(name: &str, prefix: &str) -> bool {
    name.strip_prefix(prefix)
        .is_some_and(|s| s.len() == RANDOM && s.bytes().all(|b| b.is_ascii_alphanumeric()))
}

pub fn is_film(name: &str) -> bool {
    valid(name, FILM_PREFIX)
}

pub fn is_classic(name: &str) -> bool {
    valid(name, CLASSIC_PREFIX)
}

pub fn is_eq(name: &str) -> bool {
    valid(name, EQ_PREFIX)
}

fn open(dir: &Path, name: &str, write: bool) -> io::Result<File> {
    if !valid(name, PREFIX) && !is_film(name) && !is_classic(name) && !is_eq(name) {
        return Err(io::Error::other("invalid meter name"));
    }
    let file = OpenOptions::new()
        .read(true)
        .write(write)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(dir.join(name))?;
    let meta = file.metadata()?;
    // SAFETY: geteuid takes no arguments and returns the effective user ID.
    let user = unsafe { libc::geteuid() };
    if !meta.is_file()
        || meta.len() != SIZE as u64
        || meta.uid() != user
        || meta.mode() & 0o077 != 0
        || meta.nlink() != 1
    {
        return Err(io::Error::other("invalid private meter file"));
    }
    Ok(file)
}

pub struct Meter(NonNull<Words>);
// SAFETY: the mapping is independent of the calling thread. The host and
// worker access shared fields only through aligned, lock-free atomics.
unsafe impl Send for Meter {}

impl Meter {
    fn map(file: &File) -> io::Result<Self> {
        // SAFETY: both paths open a private file of exactly SIZE bytes.
        // mmap owns the view until munmap. Dropping a file only unlinks it.
        let addr = unsafe {
            libc::mmap(
                std::ptr::null_mut(),
                SIZE,
                libc::PROT_READ | libc::PROT_WRITE,
                libc::MAP_SHARED,
                file.as_raw_fd(),
                0,
            )
        };
        if addr == libc::MAP_FAILED {
            return Err(io::Error::last_os_error());
        }
        Ok(Self(NonNull::new(addr.cast()).expect("null meter address")))
    }
    fn words(&self) -> &Words {
        // SAFETY: mmap returns page-aligned memory. Every integer bit pattern
        // is valid and the file is never truncated during the mapping.
        unsafe { self.0.as_ref() }
    }
    pub fn create(dir: &Path, route: Route) -> io::Result<(NamedTempFile, Self)> {
        Self::create_for(dir, route, false)
    }
    pub fn create_for(dir: &Path, route: Route, film: bool) -> io::Result<(NamedTempFile, Self)> {
        Self::create_named(dir, route, if film { FILM_PREFIX } else { PREFIX })
    }
    pub fn create_classic(dir: &Path, route: Route) -> io::Result<(NamedTempFile, Self)> {
        Self::create_named(dir, route, CLASSIC_PREFIX)
    }
    pub fn create_eq(dir: &Path, route: Route) -> io::Result<(NamedTempFile, Self)> {
        Self::create_named(dir, route, EQ_PREFIX)
    }
    fn create_named(dir: &Path, route: Route, prefix: &str) -> io::Result<(NamedTempFile, Self)> {
        let file = tempfile::Builder::new()
            .prefix(prefix)
            .rand_bytes(RANDOM)
            .tempfile_in(dir)?;
        file.as_file().set_len(SIZE as u64)?;
        let meter = Self::map(file.as_file())?;
        meter.set_route(route, true);
        meter.publish(meter.ticket(), None);
        Ok((file, meter))
    }
    pub fn connect(name: &str) -> io::Result<Self> {
        let meter = Self::map(&open(&runtime()?, name, true)?)?;
        // Touch the page at setup, before the audio callback.
        meter.ticket();
        Ok(meter)
    }
    pub fn ticket(&self) -> Ticket {
        Ticket(self.words().route.load(Ordering::Acquire))
    }
    pub fn set_route(&self, route: Route, new_stream: bool) {
        let old = self.ticket().0;
        let data = route.encode();
        if new_stream || old & DATA != data {
            let rev = old.wrapping_add(1 << REV) & !DATA;
            self.words().route.store(rev | data, Ordering::Release);
        }
    }
    pub fn publish(&self, ticket: Ticket, report: Option<Report>) {
        self.publish_reading(ticket, report, None)
    }
    pub(crate) fn publish_reading(
        &self,
        ticket: Ticket,
        report: Option<Report>,
        peak: Option<bool>,
    ) {
        let flag = match peak {
            None => 0,
            Some(false) => GUARD_AVAILABLE,
            Some(true) => GUARD_AVAILABLE | GUARD_RECENT,
        };
        let data = u64::from(report.map_or(u32::MAX, Report::encode)) | flag;
        self.words()
            .report
            .store(ticket.0 & !DATA | data, Ordering::Release);
    }
    pub fn snapshot(dir: &Path, name: &str) -> io::Result<(Route, Option<Report>)> {
        let reading = Self::reading(dir, name)?;
        Ok((reading.route, reading.air))
    }
    pub fn reading(dir: &Path, name: &str) -> io::Result<Reading> {
        // Never map a path obtained from a remote graph property. A status
        // read is outside real time. Reject a late result after a route
        // change, even when both sources have the same nominal sample rate.
        let mut bytes = [0; SIZE];
        let file = open(dir, name, false)?;
        file.read_exact_at(&mut bytes, 0)?;
        let (a, tail) = bytes.split_first_chunk::<8>().unwrap();
        let route = u64::from_ne_bytes(*a);
        let report = u64::from_ne_bytes(tail.try_into().unwrap());
        let mut check = [0; 8];
        file.read_exact_at(&mut check, 0)?;
        let current = *a == check && (route ^ report) & !DATA == 0;
        Ok(Reading {
            route: Route::decode(route),
            air: current.then(|| Report::decode(report as u32)).flatten(),
            peak_guard_recent: (current && report & GUARD_AVAILABLE != 0)
                .then_some(report & GUARD_RECENT != 0),
        })
    }
}

impl Drop for Meter {
    fn drop(&mut self) {
        // SAFETY: this object uniquely owns its mapping and never exposes it.
        unsafe {
            libc::munmap(self.0.as_ptr().cast(), SIZE);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn guard_flag_is_separate_from_air_and_expires_across_streams() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        for (file, meter) in [
            Meter::create_eq(dir, Route::default()).unwrap(),
            Meter::create(dir, Route::default()).unwrap(),
        ] {
            assert_eq!(file.as_file().metadata().unwrap().len(), 16);
            let name = file.path().file_name().unwrap().to_str().unwrap();
            let air = (!is_eq(name)).then(Report::default);
            let ticket = meter.ticket();
            meter.publish(ticket, air);
            assert_eq!(Meter::reading(dir, name).unwrap().peak_guard_recent, None);
            for flag in [false, true] {
                meter.publish_reading(ticket, air, Some(flag));
                let r = Meter::reading(dir, name).unwrap();
                assert_eq!(r.peak_guard_recent, Some(flag));
                assert_eq!(r.air, air);
            }
            meter.set_route(Route::default(), true);
            meter.publish_reading(ticket, air, Some(true));
            let r = Meter::reading(dir, name).unwrap();
            assert!(r.air.is_none() && r.peak_guard_recent.is_none());
        }
    }

    #[test]
    fn classic_meter_never_implies_an_adaptive_renderer() {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path();
        let (file, meter) = Meter::create_classic(dir, Route::default()).unwrap();
        let name = file.path().file_name().unwrap().to_str().unwrap();
        assert!(is_classic(name));
        assert!(!is_film(name) && !valid(name, PREFIX));
        for bad in [
            format!("../{name}"),
            format!("{name}x"),
            "air1-aaaaaaaaaaaaa/".into(),
        ] {
            assert!(!is_classic(&bad));
            assert!(Meter::snapshot(dir, &bad).is_err());
        }
        assert_eq!(
            Meter::snapshot(dir, name).unwrap(),
            (meter.ticket().route(), None)
        );
    }
    #[test]
    fn film_uses_a_distinct_strictly_validated_meter() {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path();
        let (file, meter) = Meter::create_for(dir, Route::default(), true).unwrap();
        let name = file.path().file_name().unwrap().to_str().unwrap();
        assert!(is_film(name));
        assert!(!valid(name, PREFIX));
        assert!(!is_film("film-aaaaaaaaaaaaa/"));
        assert!(!is_film(&format!("{name}x")));
        assert!(!is_film(&format!("../{name}")));
        assert_eq!(
            Meter::snapshot(dir, name).unwrap(),
            (meter.ticket().route(), None)
        );
    }

    #[test]
    fn two_way_snapshot_is_private_and_transient() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        let (file, host) = Meter::create(dir, Route::default()).unwrap();
        let name = file
            .path()
            .file_name()
            .unwrap()
            .to_str()
            .unwrap()
            .to_owned();
        let audio = Meter::map(&open(dir, &name, true).unwrap()).unwrap();
        assert_eq!(Meter::snapshot(dir, &name).unwrap().1, None);
        let route = Route {
            streams: 2,
            device_hz: Some(44100),
            ..Route::default()
        };
        host.set_route(route, false);
        let ticket = audio.ticket();
        assert_eq!(ticket.route(), route);
        let report = Report {
            activity_percent: 75,
            ..Report::default()
        };
        audio.publish(ticket, Some(report));
        host.set_route(route, false);
        assert_eq!(Meter::snapshot(dir, &name).unwrap(), (route, Some(report)));
        host.set_route(route, true);
        audio.publish(ticket, Some(report));
        assert_eq!(Meter::snapshot(dir, &name).unwrap(), (route, None));
        audio.publish(audio.ticket(), None);
        assert_eq!(Meter::snapshot(dir, &name).unwrap(), (route, None));
        assert!(Meter::snapshot(dir, "../test").is_err());
        let alias = "air2-aaaaaaaaaaaaaa";
        std::os::unix::fs::symlink(file.path(), dir.join(alias)).unwrap();
        assert!(Meter::snapshot(dir, alias).is_err());
        drop(file);
        assert!(Meter::snapshot(dir, &name).is_err());
        assert_eq!(audio.ticket().route(), route);
    }
}
