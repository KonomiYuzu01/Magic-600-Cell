//! Shared external document and backup places.
use c600_platform::legacy::{entry_metadata, EntryMetadata};
use std::{
    fs::{self, File},
    hash::{BuildHasher, RandomState},
    io,
    path::{Path, PathBuf},
};
pub(crate) trait Input: io::Read + io::Seek {
    /// Only an advisory space estimate may reuse sidecar sizes. Capture always
    /// checks the bytes through the pinned handle.
    fn stamp(&self) -> io::Result<Option<EntryMetadata>> {
        Ok(None)
    }
}
impl Input for fs::File {
    fn stamp(&self) -> io::Result<Option<EntryMetadata>> {
        c600_platform::legacy::handle_metadata(self).map(Some)
    }
}
impl Input for io::Cursor<&[u8]> {
    fn stamp(&self) -> io::Result<Option<EntryMetadata>> {
        // A given slice is immutable for the lifetime of the meter.
        Ok(Some(EntryMetadata { size: self.get_ref().len() as u64, ..Default::default() }))
    }
}

pub(crate) type Single = fn(&File) -> io::Result<()>;

fn plain(entry: &EntryMetadata) -> io::Result<()> {
    if entry.link {
        return Err(io::Error::other("link or junction refused"));
    }
    if !entry.regular {
        return Err(io::Error::other("expected a plain file"));
    }
    if entry.links.is_some_and(|n| n != 1) {
        return Err(io::Error::other("file has a second link"));
    }
    Ok(())
}

/// What stands at `path` itself. Windows marks the files of a synchronised place as reparse points too; only a link or a
/// junction leads elsewhere.
fn entry(path: &Path) -> io::Result<EntryMetadata> {
    let own = fs::symlink_metadata(path)?;
    Ok(EntryMetadata { link: own.is_symlink(), regular: own.is_file(), ..entry_metadata(path)? })
}

/// Refuses a folder that is itself a link or a junction.
pub(crate) fn no_link(path: &Path) -> io::Result<()> {
    match entry(path)?.link {
        true => Err(io::Error::other("link or junction refused")),
        false => Ok(()),
    }
}

/// The folder where `path` leads. A person's own folders may lie behind a junction or in a synchronised place, so the
/// way there refuses nothing: what stands at its end is what [`outside`] judges.
pub(crate) fn folder(path: &Path) -> io::Result<PathBuf> {
    let folder = fs::canonicalize(path)?;
    if !fs::metadata(&folder)?.is_dir() {
        return Err(io::Error::new(io::ErrorKind::NotADirectory, "expected a plain folder"));
    }
    Ok(folder)
}

/// A journal also protects a closed solve or a read-only copy with no lock.
pub(crate) fn outside(path: &Path, session: Option<&Path>) -> io::Result<()> {
    let refused = || io::Error::other("a session's folder holds no documents or backup destinations");
    if session.is_some_and(|s| path.starts_with(s)) {
        return Err(refused());
    }
    for dir in path.ancestors().filter(|p| p.has_root()) {
        if crate::admission::holds_session(dir)? {
            return Err(refused());
        }
    }
    crate::fresh::refuse_unfinished(path).map_err(|e| io::Error::other(e.to_string()))
}

pub(crate) fn temporary_name(name: &str) -> bool {
    name.strip_prefix("c600-")
        .and_then(|s| s.strip_suffix(".tmp"))
        .is_some_and(|s| s.len() == 16 && s.bytes().all(|b| b.is_ascii_hexdigit()))
        || name
            .strip_prefix(".workspace-")
            .and_then(|s| s.split_once('-'))
            .is_some_and(|(pid, n)| [pid, n].iter().all(|s| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit())))
}

pub(crate) fn external_file(path: &Path, single: Single) -> io::Result<()> {
    match entry(path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e),
        Ok(entry) => {
            plain(&entry)?;
            if let Some(name) = path.file_name().and_then(|s| s.to_str()).filter(|s| temporary_name(s)) {
                return Err(io::Error::other(format!("possible interrupted temporary file {name}")));
            }
            checked_file(path, single).map(drop)
        }
    }
}

pub(crate) fn open(path: &Path, single: Single) -> io::Result<File> {
    plain(&entry(path)?)?;
    checked_file(path, single)
}
fn checked_file(path: &Path, single: Single) -> io::Result<File> {
    let file = File::open(path)?;
    single(&file)
        .map_err(|e| io::Error::new(e.kind(), format!("file must have a single name (no second link): {e}")))?;
    Ok(file)
}

/// Exclusive creation is the only evidence of ownership. Never clear a stale sibling.
pub(crate) fn temporary<T>(parent: &Path, mut create: impl FnMut(&Path) -> io::Result<T>) -> io::Result<(PathBuf, T)> {
    loop {
        let path = parent.join(format!("c600-{:016x}.tmp", RandomState::new().hash_one(())));
        match create(&path) {
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            result => return Ok((path, result?)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_link_or_a_second_name_is_no_plain_file() {
        let file = EntryMetadata { regular: true, links: Some(1), ..Default::default() };
        assert!(plain(&file).is_ok());
        for other in [
            EntryMetadata { link: true, ..file },
            EntryMetadata { regular: false, directory: true, ..file },
            EntryMetadata { links: Some(2), ..file },
        ] {
            assert!(plain(&other).is_err(), "{other:?}");
        }
    }
}
