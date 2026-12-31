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
    sync::atomic::{AtomicU32, AtomicU64, Ordering},
};
use tempfile::NamedTempFile;

pub const ENV: &str = "HIFI_CURVE_AIR_METER";
const PREFIX: &str = "air-";
const RANDOM: usize = 14;
#[repr(C)]
struct Words {
    route: AtomicU64,
    report: AtomicU32,
}
const SIZE: usize = size_of::<Words>();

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

fn open(dir: &Path, name: &str, write: bool) -> io::Result<File> {
    if !name
        .strip_prefix(PREFIX)
        .is_some_and(|s| s.len() == RANDOM && s.bytes().all(|b| b.is_ascii_alphanumeric()))
    {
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
        let file = tempfile::Builder::new()
            .prefix(PREFIX)
            .rand_bytes(RANDOM)
            .tempfile_in(dir)?;
        file.as_file().set_len(SIZE as u64)?;
        let meter = Self::map(file.as_file())?;
        meter.set_route(route);
        meter.publish(None);
        Ok((file, meter))
    }
    pub fn connect(name: &str) -> io::Result<Self> {
        let meter = Self::map(&open(&runtime()?, name, true)?)?;
        // Touch the page at setup, before the audio callback.
        meter.route();
        Ok(meter)
    }
    pub fn route(&self) -> Route {
        Route::decode(self.words().route.load(Ordering::Relaxed))
    }
    pub fn set_route(&self, route: Route) {
        self.words().route.store(route.encode(), Ordering::Relaxed);
    }
    pub fn publish(&self, report: Option<Report>) {
        self.words()
            .report
            .store(report.map_or(u32::MAX, Report::encode), Ordering::Relaxed);
    }
    pub fn snapshot(dir: &Path, name: &str) -> io::Result<(Route, Option<Report>)> {
        // Never map a path obtained from a remote graph property. A status
        // read is outside real time and the two words are independent.
        let mut bytes = [0; SIZE];
        open(dir, name, false)?.read_exact_at(&mut bytes, 0)?;
        let (a, tail) = bytes.split_first_chunk::<8>().unwrap();
        let b = tail.first_chunk::<4>().unwrap();
        Ok((
            Route::decode(u64::from_ne_bytes(*a)),
            Report::decode(u32::from_ne_bytes(*b)),
        ))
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
        host.set_route(route);
        assert_eq!(audio.route(), route);
        let report = Report {
            activity_percent: 75,
            ..Report::default()
        };
        audio.publish(Some(report));
        assert_eq!(Meter::snapshot(dir, &name).unwrap(), (route, Some(report)));
        audio.publish(None);
        assert_eq!(Meter::snapshot(dir, &name).unwrap(), (route, None));
        assert!(Meter::snapshot(dir, "../test").is_err());
        let alias = "air-aaaaaaaaaaaaaa";
        std::os::unix::fs::symlink(file.path(), dir.join(alias)).unwrap();
        assert!(Meter::snapshot(dir, alias).is_err());
        drop(file);
        assert!(Meter::snapshot(dir, &name).is_err());
        assert_eq!(audio.route(), route);
    }
}
