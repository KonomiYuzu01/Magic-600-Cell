//! Shared external document and backup places. Never follow a reparse point to decide admission.
use c600_platform::legacy::EntryMetadata;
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

#[cfg(test)]
thread_local! {static REDIRECT:std::cell::RefCell<Option<PathBuf>>=const{std::cell::RefCell::new(None)};}
fn entry_metadata(path: &Path) -> io::Result<EntryMetadata> {
    let entry = c600_platform::legacy::entry_metadata(path)?;
    #[cfg(test)]
    if REDIRECT.with_borrow(|p| p.as_deref() == Some(path)) {
        return Ok(EntryMetadata { link: true, ..entry });
    }
    Ok(entry)
}
pub(crate) type Single = fn(&File) -> io::Result<()>;

fn plain(entry: &EntryMetadata, directory: bool) -> io::Result<()> {
    if entry.link {
        return Err(io::Error::other("link or junction refused"));
    }
    if directory && !entry.directory {
        return Err(io::Error::other("expected a plain folder"));
    }
    if !directory && !entry.regular {
        return Err(io::Error::other("expected a plain file"));
    }
    if !directory && entry.links.is_some_and(|n| n != 1) {
        return Err(io::Error::other("file has a second link"));
    }
    Ok(())
}

pub(crate) fn folder(path: &Path) -> io::Result<PathBuf> {
    let absolute = std::path::absolute(path)?;
    for part in absolute.ancestors().filter(|p| p.has_root()) {
        plain(&entry_metadata(part)?, true)?;
    }
    fs::canonicalize(path)
}

/// A journal also protects a closed solve or a read-only copy with no lock.
pub(crate) fn outside(path: &Path, session: Option<&Path>) -> io::Result<()> {
    let refused = || io::Error::other("a session's folder holds no documents or backup destinations");
    if session.is_some_and(|s| path.starts_with(s)) {
        return Err(refused());
    }
    for dir in path.ancestors().filter(|p| p.has_root()) {
        if crate::admission::session_storage(dir)? {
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
    match entry_metadata(path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e),
        Ok(entry) => {
            plain(&entry, false)?;
            if let Some(name) = path.file_name().and_then(|s| s.to_str()).filter(|s| temporary_name(s)) {
                return Err(io::Error::other(format!("possible interrupted temporary file {name}")));
            }
            checked_file(path, single).map(drop)
        }
    }
}

pub(crate) fn open(path: &Path, single: Single) -> io::Result<File> {
    plain(&entry_metadata(path)?, false)?;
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
    fn links_and_junctions_at_destination_and_stage() {
        use crate::persist::backup::{BackupDisk, Fs};
        let disk = Fs::default();
        let root = std::env::current_exe().unwrap().parent().unwrap().join(format!("place-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        let root = fs::canonicalize(root).unwrap();
        let stage = root.join("stage");
        fs::create_dir(&stage).unwrap();
        let dest = root.join("dest");
        fs::write(&dest, b"old").unwrap();
        let check = |p: &Path| {
            REDIRECT.set(Some(p.to_owned()));
            if p == stage || p == root {
                assert!(disk.hold(&stage, true).err().unwrap().to_string().contains("link or junction"));
            }
            if p != stage {
                assert!(disk.reserve(&dest).err().unwrap().detail.contains("link or junction"));
            }
            REDIRECT.set(None);
        };
        for path in [&dest, &stage, &root] {
            check(path);
        }
        assert_eq!(fs::read(&dest).unwrap(), b"old");
        assert_eq!(fs::read_dir(&stage).unwrap().count(), 0);
        fs::remove_file(dest).unwrap();
        fs::remove_dir(stage).unwrap();
        fs::remove_dir(root).unwrap();
    }

    #[test]
    fn links_and_junctions_are_never_plain() {
        for directory in [false, true] {
            let mut e = EntryMetadata { directory, regular: !directory, ..Default::default() };
            plain(&e, directory).unwrap();
            e.link = true;
            assert!(plain(&e, directory).unwrap_err().to_string().contains("link or junction"));
        }
    }
}
