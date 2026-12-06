//! A regular local file pinned to the identity of the bytes the caller verified.
use rustix::fs::{Mode, OFlags};
use serde::Serialize;
use std::{
    fs::{self, File, Metadata},
    io,
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
};

/// Reopens the same regular file for each reader without retaining a descriptor per cached clip.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(transparent)]
pub struct MediaFile {
    pub path: PathBuf,
    #[serde(skip)]
    stamp: Stamp,
}

// ctime also changes on same-size writes and when a writer restores the old modification time.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Stamp {
    device: u64,
    inode: u64,
    length: u64,
    modified: (i64, i64),
    changed: (i64, i64),
}

impl MediaFile {
    /// Resolve the containing directory and capture the direct file, rejecting a final symlink.
    pub fn inspect(path: &Path) -> io::Result<Self> {
        let path = canonical_entry(path)?;
        let stamp = stamp(&fs::symlink_metadata(&path)?)?;
        Ok(Self { path, stamp })
    }

    /// Open an independent reader only if the verified bytes are still present at this path.
    pub fn open(&self) -> io::Result<File> {
        // Refuse links even if an entry was replaced since inspection. A substituted FIFO must
        // not block the worker before it can compare the opened file's identity.
        let flags = OFlags::RDONLY | OFlags::CLOEXEC | OFlags::NOFOLLOW | OFlags::NONBLOCK;
        let file = rustix::fs::open(&self.path, flags, Mode::empty())?.into();
        self.check_reader(&file)?;
        Ok(file)
    }

    /// Check again after reading to detect replacement or edits during a range request or hash.
    pub fn check_reader(&self, reader: &File) -> io::Result<()> {
        if stamp(&reader.metadata()?)? != self.stamp {
            return Err(changed());
        }
        self.check_path()
    }

    pub fn check_path(&self) -> io::Result<()> {
        if stamp(&fs::symlink_metadata(&self.path)?)? != self.stamp {
            return Err(changed());
        }
        Ok(())
    }

    pub fn byte_length(&self) -> u64 {
        self.stamp.length
    }

    /// Hash the opened reader and retain its initial identity for subsequent use.
    pub fn sha256(&self) -> io::Result<String> {
        self.sha256_while(|| Ok(()))
    }

    /// Abort a large verification as soon as the owner requests interruption.
    pub fn sha256_while(&self, check: impl FnMut() -> io::Result<()>) -> io::Result<String> {
        let mut file = self.open()?;
        let digest = super::hash::reader_hash_while(&mut file, check)?;
        self.check_reader(&file)?;
        Ok(digest)
    }
}

/// Canonicalize the parent while preserving the final entry so callers can reject a link there.
pub fn canonical_entry(path: &Path) -> io::Result<PathBuf> {
    let name = path.file_name().ok_or(io::ErrorKind::InvalidInput)?;
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    Ok(parent.canonicalize()?.join(name))
}

impl AsRef<Path> for MediaFile {
    fn as_ref(&self) -> &Path {
        &self.path
    }
}

fn changed() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, "Media file changed")
}

fn stamp(meta: &Metadata) -> io::Result<Stamp> {
    if !meta.is_file() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "Expected a regular media file",
        ));
    }
    Ok(Stamp {
        device: meta.dev(),
        inode: meta.ino(),
        length: meta.len(),
        modified: (meta.mtime(), meta.mtime_nsec()),
        changed: (meta.ctime(), meta.ctime_nsec()),
    })
}
