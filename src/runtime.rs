//! Fixed-size words in the private PipeWire runtime directory. Status reads
//! only copy bytes. Only our own host, worker and session controller map files.
use std::{
    env,
    fs::{File, OpenOptions},
    io,
    os::unix::{
        fs::{MetadataExt, OpenOptionsExt},
        io::AsRawFd,
    },
    path::{Path, PathBuf},
    ptr::NonNull,
    sync::atomic::AtomicU64,
};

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

pub(crate) fn open_private(path: &Path, size: usize, write: bool) -> io::Result<File> {
    let file = OpenOptions::new()
        .read(true)
        .write(write)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(path)?;
    let meta = file.metadata()?;
    // SAFETY: geteuid takes no arguments and returns the effective user ID.
    let user = unsafe { libc::geteuid() };
    if !meta.is_file()
        || meta.len() != size as u64
        || meta.uid() != user
        || meta.mode() & 0o077 != 0
        || meta.nlink() != 1
    {
        return Err(io::Error::other("invalid private runtime file"));
    }
    Ok(file)
}

pub(crate) struct Words<const N: usize>(NonNull<[AtomicU64; N]>);
// SAFETY: the mapping has no thread affinity. Only aligned atomic words
// are exposed, and all mappings stay alive until the last use of each word.
unsafe impl<const N: usize> Send for Words<N> {}

impl<const N: usize> Words<N> {
    pub(crate) const SIZE: usize = size_of::<[AtomicU64; N]>();

    pub(crate) fn map(file: &File) -> io::Result<Self> {
        if file.metadata()?.len() != Self::SIZE as u64 {
            return Err(io::Error::other("invalid shared word count"));
        }
        // SAFETY: a private file with exactly SIZE bytes. It is never
        // truncated during the mapping. A normal exit only unlinks it.
        let addr = unsafe {
            libc::mmap(
                std::ptr::null_mut(),
                Self::SIZE,
                libc::PROT_READ | libc::PROT_WRITE,
                libc::MAP_SHARED,
                file.as_raw_fd(),
                0,
            )
        };
        if addr == libc::MAP_FAILED {
            return Err(io::Error::last_os_error());
        }
        Ok(Self(
            NonNull::new(addr.cast()).expect("null runtime mapping"),
        ))
    }

    pub(crate) fn get(&self) -> &[AtomicU64; N] {
        // SAFETY: mmap returns page-aligned memory. All integer bit
        // patterns are valid. The borrow cannot outlive this mapping.
        unsafe { self.0.as_ref() }
    }
}

impl<const N: usize> Drop for Words<N> {
    fn drop(&mut self) {
        // SAFETY: this object uniquely owns its view of the mapping.
        unsafe {
            libc::munmap(self.0.as_ptr().cast(), Self::SIZE);
        }
    }
}
