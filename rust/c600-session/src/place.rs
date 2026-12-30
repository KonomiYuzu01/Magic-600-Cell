//! Shared external document and backup places.
use c600_platform::legacy::{entry_metadata, EntryMetadata};
use std::{
    fs::{self, File},
    hash::{BuildHasher, RandomState},
    io,
    path::{Path, PathBuf},
};
pub(crate) trait Input: io::Read + io::Seek {}
impl Input for fs::File {}
impl<T: AsRef<[u8]>> Input for io::Cursor<T> {}

pub(crate) type Single = fn(&File) -> io::Result<()>;
pub(crate) const UNCONFIRMED_BARRIER: &str = "written and read back, but this place can not confirm that it is durable";
type SyncHook = Box<dyn Fn(&Path) -> Option<io::Result<()>>>;
type StepHook = Box<dyn Fn(&str, &Path)>;
thread_local! { static HOOKS: std::cell::RefCell<(Option<SyncHook>, Option<StepHook>)> = const { std::cell::RefCell::new((None, None)) }; }
#[doc(hidden)]
pub fn on_sync_directory(h: Option<SyncHook>) {
    HOOKS.with_borrow_mut(|s| s.0 = h);
}
#[doc(hidden)]
pub fn on_durable_step(h: Option<StepHook>) {
    HOOKS.with_borrow_mut(|s| s.1 = h);
}
pub(crate) fn durable_step(tag: &str, at: &Path) {
    if let Some(h) = HOOKS.with_borrow_mut(|s| s.1.take()) {
        (h(tag, at), HOOKS.with_borrow_mut(|s| s.1 = Some(h)));
    }
}
pub(crate) fn sync_dir(path: &Path, allow_share: bool) -> io::Result<bool> {
    let res = HOOKS
        .with_borrow(|s| s.0.as_ref().and_then(|f| f(path)))
        .unwrap_or_else(|| c600_platform::sync_directory(path));
    durable_step("sync_dir", path);
    res.map(|()| true).or_else(|e| (allow_share && c600_platform::no_directory_barrier(&e)).then_some(false).ok_or(e))
}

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
    for (i, dir) in path.ancestors().filter(|p| p.has_root()).enumerate() {
        let holds = crate::admission::holds_session(dir)
            .or_else(|e| (i > 0 && e.kind() == io::ErrorKind::PermissionDenied).then_some(false).ok_or(e))?;
        if holds {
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

/// Writes `bytes` to a new file in `folder`, syncs it, and lets `publish` give it its name. So what had that name stands
/// until the new content is whole. The new file goes again when it gets no name; a stop leaves it ([`temporary_name`]).
pub(crate) fn whole(folder: &Path, bytes: &[u8], publish: impl FnOnce(&Path) -> io::Result<()>) -> io::Result<()> {
    struct Guard(PathBuf, EntryMetadata);
    impl Drop for Guard {
        fn drop(&mut self) {
            if entry_metadata(&self.0).is_ok_and(|now| same_temp(&self.1, None, &now)) {
                let _ = remove_file(&self.0);
            }
        }
    }
    let (new, mut out) = temporary(folder, |path| fs::OpenOptions::new().write(true).create_new(true).open(path))?;
    let _guard = Guard(new.clone(), entry_metadata(&new)?);
    let written = io::Write::write_all(&mut out, bytes).and_then(|()| out.sync_all());
    drop(out);
    written?;
    durable_step("temp_sync", &new);
    publish(&new)
}

pub(crate) fn same_temp(c: &EntryMetadata, v: Option<&EntryMetadata>, n: &EntryMetadata) -> bool {
    let base = n.regular && !n.link && (n.id, n.created) == (c.id, c.created);
    base && v.is_none_or(|v| (n.size, n.written, n.links) == (v.size, v.written, v.links))
}
pub(crate) fn remove_file(path: &Path) -> io::Result<()> {
    fs::remove_file(path).or_else(|e| {
        let m = (e.kind() == io::ErrorKind::PermissionDenied).then(|| fs::symlink_metadata(path).ok()).flatten();
        let Some(m) = m.filter(|m| !m.file_type().is_symlink() && m.permissions().readonly()) else { return Err(e) };
        let mut p = m.permissions();
        (p.set_readonly(false), _ = fs::set_permissions(path, p));
        fs::remove_file(path)
    })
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
