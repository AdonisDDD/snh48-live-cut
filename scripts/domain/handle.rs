//! Unix adapter. Hold the open descriptor through the last path observation.
use crate::domain::files;
use std::{
    fs,
    io::{self, Read},
    os::unix::fs::{MetadataExt, OpenOptionsExt},
    path::Path,
};

pub fn metadata(m: &fs::Metadata) -> files::Metadata {
    files::Metadata {
        regular: m.is_file(),
        links: m.nlink(),
        device: m.dev(),
        inode: m.ino(),
        bytes: m.len(),
        modified: (m.mtime(), m.mtime_nsec()),
        changed: (m.ctime(), m.ctime_nsec()),
    }
}

pub fn read(path: &Path, limit: u64) -> io::Result<Vec<u8>> {
    let invalid = || {
        io::Error::new(
            io::ErrorKind::InvalidData,
            "文件非独立普通文件、过大或读取时已变化",
        )
    };
    let path_before = metadata(&path.symlink_metadata()?);
    if !files::independent(path_before) || path_before.bytes > limit {
        return Err(invalid());
    }
    let file = fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(path)?;
    let fd = metadata(&file.metadata()?);
    if !files::opened(path_before, fd) {
        return Err(invalid());
    }
    let mut bytes = Vec::new();
    (&file)
        .take(fd.bytes.saturating_add(1))
        .read_to_end(&mut bytes)?;
    if !files::pinned(
        path_before,
        fd,
        metadata(&file.metadata()?),
        metadata(&path.symlink_metadata()?),
        bytes.len(),
    ) {
        return Err(invalid());
    }
    Ok(bytes)
}
