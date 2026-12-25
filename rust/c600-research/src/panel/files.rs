//! The research host's file grant (PS3.17, LB5.18): the files the session's user granted to the host, by name. A row
//! reads a granted file's bytes as the grant captured them and writes only a file granted for writing; a name the
//! grant does not hold is refused with `LG3:capability.not_granted`. The grant is the host's own: nothing here opens a
//! file dialog or reaches a path the grant does not name.

use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

use crate::Cancel;

fn denied() -> io::Error {
    io::Error::new(io::ErrorKind::PermissionDenied, "file is in session storage, linked or changed since the grant")
}

/// Whether `dir` is a session's folder: it holds a journal, or a lock beside its objects.
fn session_storage(dir: &Path) -> io::Result<bool> {
    Ok(dir.join("journal").try_exists()?
        || (dir.join(c600_session::disk::LOCK).try_exists()? && dir.join("objects").try_exists()?))
}

/// The session folders that `folder` lies in, itself left out. Its path is resolved first; what does not exist yet
/// stands below its nearest existing ancestor.
pub fn enclosing_sessions(folder: &Path) -> io::Result<Vec<PathBuf>> {
    let mut missing = Vec::new();
    let mut at = folder;
    let mut resolved = loop {
        match at.canonicalize() {
            Ok(found) => break found,
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                missing.push(at.file_name().ok_or_else(denied)?);
                at = at.parent().ok_or(e)?;
            }
            Err(e) => return Err(e),
        }
    };
    resolved.extend(missing.iter().rev());
    let mut found = Vec::new();
    for dir in resolved.ancestors().skip(1) {
        match session_storage(dir) {
            Ok(true) => found.push(dir.to_owned()),
            Ok(false) => {}
            // A folder above that this user may not look into holds no session of this user.
            Err(e) if e.kind() == io::ErrorKind::PermissionDenied => {}
            Err(e) => return Err(e),
        }
    }
    Ok(found)
}

type Watch = Box<dyn FnMut(&Path) -> io::Result<()>>;
thread_local! {
    static WATCH: std::cell::RefCell<Option<Watch>> = const { std::cell::RefCell::new(None) };
}

/// Test hook: on this thread, `watch` sees every folder just before the names in it are made durable, and can fail it.
#[doc(hidden)]
pub fn watch_barrier(watch: Option<Watch>) {
    WATCH.set(watch);
}

/// Makes the names in `folder` durable, with the session store's own barrier.
fn barrier(folder: &Path) -> io::Result<()> {
    WATCH.with_borrow_mut(|watch| watch.as_mut().map_or(Ok(()), |watch| watch(folder)))?;
    c600_session::sync_directory(folder)
}

/// What one attempt put on disk: a new session's opening, or a job's publication. Unless it is kept, dropping it takes
/// back exactly that, newest first: what the attempt made is removed, and what it replaced is put back.
#[derive(Debug, Default)]
pub struct Made(Vec<(PathBuf, Option<PathBuf>)>);

impl Made {
    /// Makes `dir` and the missing folders above it, each with a durable name. A folder that is there, or that another
    /// attempt makes meanwhile, is not this one's.
    pub fn folder(&mut self, dir: &Path) -> io::Result<()> {
        let missing: Vec<&Path> =
            dir.ancestors().take_while(|dir| !dir.as_os_str().is_empty() && !dir.exists()).collect();
        for dir in missing.into_iter().rev() {
            match fs::create_dir(dir) {
                Ok(()) => self.0.push((dir.to_owned(), None)),
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(e),
            }
            barrier(dir.parent().filter(|parent| !parent.as_os_str().is_empty()).unwrap_or(Path::new(".")))?;
        }
        Ok(())
    }

    /// Makes the file `at`, which must not be there.
    pub fn file(&mut self, at: &Path) -> io::Result<File> {
        let file = File::create_new(at)?;
        self.0.push((at.to_owned(), None));
        Ok(file)
    }

    /// Gives `from`, a file of this attempt, the name `to`. A file that has the name stays beside it until the end.
    fn name(&mut self, from: &Path, to: &Path) -> io::Result<()> {
        let mut replaced = None;
        if to.try_exists()? {
            let token = c600_command::token::fresh_epoch(&Default::default());
            let old = to.with_file_name(format!(".{token:x}.replaced"));
            let mut copy = self.file(&old)?;
            io::copy(&mut File::open(to)?, &mut copy)?;
            copy.sync_all()?;
            replaced = Some(old);
        }
        fs::rename(from, to)?;
        self.0.push((to.to_owned(), replaced));
        Ok(())
    }

    /// The attempt succeeded.
    pub fn keep(&mut self) {
        for old in std::mem::take(&mut self.0).into_iter().filter_map(|(_, old)| old) {
            let _ = fs::remove_file(old);
        }
    }
}

impl Drop for Made {
    fn drop(&mut self) {
        while let Some((at, replaced)) = self.0.pop() {
            let _ = match replaced {
                Some(old) => fs::rename(old, at),
                None => fs::remove_file(&at).or_else(|_| fs::remove_dir(&at)),
            };
        }
    }
}

/// Resolve the enclosing directory once. Never follow a final link or allow an alternate stream.
fn destination(path: &Path) -> io::Result<PathBuf> {
    let leaf = path.file_name().and_then(|s| s.to_str()).ok_or_else(denied)?;
    if leaf.contains(':') || leaf.ends_with([' ', '.']) {
        return Err(denied());
    }
    let parent = path.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new(".")).canonicalize()?;
    for dir in parent.ancestors() {
        if session_storage(dir)? {
            return Err(denied());
        }
    }
    let target = parent.join(leaf);
    match target.symlink_metadata() {
        Ok(m) if !m.is_file() || target.canonicalize()? != target => return Err(denied()),
        Ok(_) => (),
        Err(e) if e.kind() == io::ErrorKind::NotFound => (),
        Err(e) => return Err(e),
    }
    Ok(target)
}

/// The native bridge supplies its handle check here. A read checks the handle it consumes.
pub type CheckFile = fn(&File) -> io::Result<()>;
fn regular(file: &File) -> io::Result<()> {
    let meta = file.metadata()?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if meta.nlink() != 1 {
            return Err(denied());
        }
    }
    if meta.is_file() {
        Ok(())
    } else {
        Err(denied())
    }
}

#[derive(Clone, Debug)]
struct Destination {
    target: PathBuf,
    created: Option<std::time::SystemTime>,
    check: CheckFile,
    // A native directory handle can prevent the directory moving during the grant.
    _guard: Option<Arc<File>>,
}

impl Destination {
    fn validate(&self) -> io::Result<()> {
        let parent = self.target.parent().ok_or_else(denied)?;
        if destination(&self.target)? != self.target || parent.metadata()?.created().ok() != self.created {
            return Err(denied());
        }
        if self.target.try_exists()? {
            let file = File::open(&self.target)?;
            regular(&file)?;
            (self.check)(&file)?;
        }
        Ok(())
    }
}

pub(super) struct Staged {
    temp: PathBuf,
    destination: Destination,
}

impl Staged {
    pub(super) fn publish(self, made: &mut Made) -> Result<(), Error> {
        self.destination
            .validate()
            .and_then(|()| made.name(&self.temp, &self.destination.target))
            .map_err(|e| Error::new(code::NOT_GRANTED, format!("the granted file was not replaced: {e}")))
    }
}

pub(super) fn checkpoint(cancel: &Cancel) -> Result<(), Error> {
    if cancel.is_cancelled() {
        Err(Error::new(code::BY_USER, "research job stopped"))
    } else {
        Ok(())
    }
}

fn capture(mut file: File, cancel: &Cancel) -> io::Result<Held> {
    let mut bytes = Vec::new();
    let mut hash = c600_digest::Sha256::new();
    let mut buf = vec![0; 64 * 1024];
    loop {
        if cancel.is_cancelled() {
            return Err(io::ErrorKind::Interrupted.into());
        }
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        bytes.extend_from_slice(&buf[..n]);
        hash.update(&buf[..n]);
    }
    Ok(Held { sha256: c600_digest::hex(&hash.finish()), bytes })
}

static GENERATION: AtomicU64 = AtomicU64::new(1);

use c600_command::{code, Error};
use c600_session::persist::codec::Json;

/// A file granted for reading: its bytes as the grant captured them, with their SHA-256.
#[derive(Clone, Debug)]
struct Held {
    sha256: String,
    bytes: Vec<u8>,
}

/// The files granted to the research host. A name is the file's name in the archive it belongs to, as the corpus
/// manifest and the claim bindings name it (a repository-relative path for the restoration corpus); the grant maps it
/// to a file on disk.
#[derive(Clone, Debug, Default)]
pub struct Grant {
    reads: BTreeMap<String, Held>,
    writes: BTreeMap<String, Destination>,
    generation: u64,
}

impl Grant {
    pub fn new() -> Grant {
        Grant::default()
    }

    /// Grants the file at `path` for reading under `name`. Its bytes are read once, here: a later change on disk is
    /// not seen until the file is granted again.
    pub fn read(self, name: &str, path: &Path) -> std::io::Result<Grant> {
        self.read_checked(name, path, &Cancel::new(), regular)
    }
    pub(super) fn generation(&self) -> u64 {
        self.generation
    }

    pub fn read_checked(mut self, name: &str, path: &Path, cancel: &Cancel, check: CheckFile) -> io::Result<Grant> {
        let path = destination(path)?;
        let file = File::open(&path)?;
        regular(&file)?;
        check(&file)?;
        if destination(&path)? != path {
            return Err(denied());
        }
        self.reads.insert(name.to_owned(), capture(file, cancel)?);
        self.generation = GENERATION.fetch_add(1, Ordering::Relaxed);
        Ok(self)
    }

    /// Grants only an admissible destination. A failed replacement revokes the old name.
    pub fn write(mut self, name: &str, path: &Path) -> Grant {
        self.writes.remove(name);
        self.generation = GENERATION.fetch_add(1, Ordering::Relaxed);
        if let Ok(grant) = Grant::new().write_checked(name, path, regular, |_| Ok(None)) {
            self.add(grant);
        }
        self
    }

    pub fn write_checked(
        mut self,
        name: &str,
        path: &Path,
        check: CheckFile,
        guard: fn(&Path) -> io::Result<Option<File>>,
    ) -> io::Result<Grant> {
        let target = destination(path)?;
        let parent = target.parent().ok_or_else(denied)?;
        let hold = guard(parent)?.map(Arc::new);
        let created = parent.metadata()?.created().ok();
        let dest = Destination { target, created, check, _guard: hold };
        dest.validate()?;
        self.writes.insert(name.to_owned(), dest);
        self.generation = GENERATION.fetch_add(1, Ordering::Relaxed);
        Ok(self)
    }

    /// Adds the files of `granted` to the grant of a host that is open ([`Host::grant_mut`](super::Host::grant_mut)); a
    /// file granted again under its name replaces the earlier one.
    pub fn add(&mut self, granted: Grant) {
        self.reads.extend(granted.reads);
        self.writes.extend(granted.writes);
        self.generation = GENERATION.fetch_add(1, Ordering::Relaxed);
    }

    /// The bytes of the file granted for reading under `name`.
    pub fn bytes(&self, name: &str) -> Result<&[u8], Error> {
        self.reads.get(name).map(|held| held.bytes.as_slice()).ok_or_else(|| {
            Error::new(code::NOT_GRANTED, format!("`{name}` is not a file granted to the research host for reading"))
        })
    }

    /// The SHA-256 of the file granted for reading under `name`.
    pub fn digest(&self, name: &str) -> Option<&str> {
        self.reads.get(name).map(|held| held.sha256.as_str())
    }

    /// The bytes of a granted file with this SHA-256, if the grant holds one.
    pub fn by_digest(&self, sha256: &str) -> Option<&[u8]> {
        self.reads.values().find(|held| held.sha256 == sha256).map(|held| held.bytes.as_slice())
    }

    /// Whether `name` is granted for writing.
    pub fn writable(&self, name: &str) -> Result<(), Error> {
        if self.writes.get(name).is_some_and(|d| d.validate().is_ok()) {
            Ok(())
        } else {
            Err(Error::new(
                code::NOT_GRANTED,
                format!("`{name}` is not a file granted to the research host for writing"),
            ))
        }
    }

    /// Staging is reversible. Only finish may publish the sibling by an in-place rename.
    pub(super) fn stage(&self, name: &str, bytes: &[u8], cancel: &Cancel, made: &mut Made) -> Result<Staged, Error> {
        self.writable(name)?;
        let destination = self.writes[name].clone();
        let temp = destination
            .target
            .with_file_name(format!(".m6-export-{:x}.partial", c600_command::token::fresh_epoch(&Default::default())));
        let failure = |e: io::Error| Error::new(code::NOT_GRANTED, format!("the granted file was not staged: {e}"));
        let mut file = made.file(&temp).map_err(failure)?;
        for block in bytes.chunks(64 * 1024) {
            checkpoint(cancel)?;
            file.write_all(block).map_err(failure)?;
        }
        file.sync_all().map_err(failure)?;
        Ok(Staged { temp, destination })
    }

    /// The grant as research data: each read's name and digest, and each write's name (never a path).
    pub fn json(&self) -> Json {
        let reads = self.reads.iter().map(|(name, held)| (name.clone(), Json::text(&held.sha256))).collect();
        let writes = self.writes.keys().map(|name| Json::text(name)).collect();
        Json::object([
            ("reads", Json::Object(reads)),
            ("writes", Json::List(writes)),
            ("generation", Json::Int(self.generation as i64)),
        ])
    }
}

/// What a research session keeps in its own folder beside its journal, so that a reopen finds its evidence again: the
/// bytes of every published import and of every check's certificate and inputs, by SHA-256, and the list of the
/// imports. Every byte read back is checked against its digest; bytes that are gone or changed are never used. A saved
/// file that is there but damaged, or that does not read, is never replaced: a job that needs its place is refused.
///
/// | File | What it holds |
/// | --- | --- |
/// | `files/<sha256>` | The bytes with that SHA-256, whole. |
/// | `imports.json` | FP.5 JSON: `{format, imports}`, each import `{manifest, members}` with a name and a SHA-256 per file, in the order they were published. |
/// | `published.json` | Independent published list. A mismatch disables replacement until recovery. |
/// | `occurrences/<sha256>` | Ordered occurrences of a run, selected by its journal wrapper. |
///
/// Each file is written and synced under a temporary name and named only when its job is published; its name is durable
/// before an index or the journal refers to it. The empty indexes come before the first saved file, so saved files
/// without an index always mean a loss. A crash between index renames leaves both copies for recovery. A job that does
/// not succeed takes every name back ([`Made`]).
pub(super) mod saved {
    use super::{barrier, capture, checkpoint, Cancel, File, Made};
    use std::collections::BTreeSet;
    use std::io::{self, ErrorKind, Write};
    use std::path::{Path, PathBuf};

    use c600_archive::import::{GrantedFile, GrantedFiles};
    use c600_command::{code, Error};
    use c600_session::persist::codec::{canonical, read_canonical, Json};

    use super::super::wire::{list, object};

    /// The format of `imports.json` (draft).
    const FORMAT: &str = "c600-research-imports-draft-1";
    const IMPORTS: &str = "imports.json";

    /// A research session's saved files.
    pub(crate) struct Saved {
        folder: PathBuf,
        writable: bool,
        cancel: Cancel,
        /// The listed imports, those that did not restore among them: their bytes may come back.
        imports: Vec<Json>,
    }

    /// The files of one job: what it made so far, and the temporary files that wait for their names.
    #[derive(Default)]
    pub(crate) struct Parts {
        pub(crate) made: Made,
        waiting: Vec<(PathBuf, PathBuf)>,
    }

    fn unsaved(e: io::Error) -> Error {
        Error::new(c600_session::code::DISK_FULL, format!("research data was not saved: {e}"))
    }

    /// Why a listed import was not restored: the names whose bytes are gone or changed, or the code of its refusal.
    pub(crate) struct Lost {
        pub(crate) code: &'static str,
        pub(crate) missing: Vec<String>,
    }

    /// A list entry of the granted files of an import.
    pub(crate) fn entry(files: &GrantedFiles, cancel: &Cancel) -> Result<Json, Error> {
        let file = |file: &GrantedFile| {
            checkpoint(cancel)?;
            let mut hash = c600_digest::Sha256::new();
            for block in file.bytes.chunks(65536) {
                checkpoint(cancel)?;
                hash.update(block);
            }
            Ok(object(vec![
                ("name", Json::text(&file.name)),
                ("sha256", Json::text(&c600_digest::hex(&hash.finish()))),
            ]))
        };
        let manifest = file(&files.manifest)?;
        let members = files.members.iter().map(file).collect::<Result<Vec<_>, Error>>()?;
        Ok(object(vec![("manifest", manifest), ("members", list(members))]))
    }

    const PUBLISHED: &str = "published.json";

    fn unread() -> Error {
        Error::new(code::PERSISTENCE_FORMAT, "the research import indexes are missing, damaged or inconsistent")
    }

    fn index(imports: &[Json]) -> Vec<u8> {
        canonical(&object(vec![("format", Json::text(FORMAT)), ("imports", list(imports.iter().cloned()))]))
    }

    fn checked(value: &Json) -> bool {
        let file = |v: &Json| {
            matches!(v,Json::Object(m) if m.len()==2)
                && v.get("name").and_then(Json::as_text).is_some()
                && v.get("sha256").and_then(Json::as_text).is_some_and(valid_hash)
        };
        matches!(value,Json::Object(m) if m.len()==2)
            && value.get("manifest").is_some_and(file)
            && matches!(value.get("members"),Some(Json::List(items)) if items.iter().all(file))
    }

    fn valid_hash(sha: &str) -> bool {
        sha.len() == 64 && sha.bytes().all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
    }

    impl Saved {
        /// The two index copies as they are, `None` for one that is not there.
        fn copies(&self) -> Result<[Option<Vec<u8>>; 2], Error> {
            let copy = |name: &str| {
                let path = self.folder.join(name);
                match path.symlink_metadata() {
                    Ok(m) if m.is_file() => std::fs::read(path).map(Some).map_err(|_| unread()),
                    Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
                    _ => Err(unread()),
                }
            };
            Ok([copy(IMPORTS)?, copy(PUBLISHED)?])
        }

        /// Whether a saved file is there, whole or not.
        fn holds_files(&self) -> Result<bool, Error> {
            for name in ["files", "occurrences"] {
                match std::fs::read_dir(self.folder.join(name)) {
                    Ok(mut entries) => {
                        if entries.next().is_some() {
                            return Ok(true);
                        }
                    }
                    Err(e) if e.kind() == ErrorKind::NotFound => {}
                    Err(_) => return Err(unread()),
                }
            }
            Ok(false)
        }

        // Keep two independent copies. A crash between renames leaves both generations
        // available for recovery. Never repair either copy by guessing which won.
        fn load(&self) -> Result<Vec<Json>, Error> {
            let (a, b) = match self.copies()? {
                [Some(a), Some(b)] => (a, b),
                // Nothing was saved yet, or the first save ended before its first file.
                copies if copies.iter().flatten().all(|copy| *copy == index(&[])) && !self.holds_files()? => {
                    return Ok(Vec::new());
                }
                _ => return Err(unread()),
            };
            if a != b {
                return Err(unread());
            }
            let value = read_canonical(&a).map_err(|_| unread())?;
            let Some(Json::List(imports)) = value.get("imports") else { return Err(unread()) };
            if index(imports) != a || !imports.iter().all(checked) {
                return Err(unread());
            }
            Ok(imports.clone())
        }

        pub(crate) fn open(folder: &Path, cancel: &Cancel) -> (Saved, Option<Error>) {
            let mut saved =
                Saved { folder: folder.to_owned(), imports: Vec::new(), writable: false, cancel: cancel.clone() };
            match saved.load() {
                Ok(imports) => {
                    saved.imports = imports;
                    saved.writable = true;
                    (saved, None)
                }
                Err(error) => (saved, Some(error)),
            }
        }

        pub(crate) fn set_stopper(&mut self, cancel: &Cancel) {
            self.cancel = cancel.clone();
        }

        pub(crate) fn imports(&self) -> &[Json] {
            &self.imports
        }

        /// Writes and syncs `bytes` under a temporary name for `target`.
        fn write(&self, parts: &mut Parts, target: PathBuf, bytes: &[u8]) -> Result<(), Error> {
            parts.made.folder(&self.folder).map_err(unsaved)?;
            let at = self.folder.join(format!(".{:x}.partial", c600_command::token::fresh_epoch(&Default::default())));
            let mut out = parts.made.file(&at).map_err(unsaved)?;
            for block in bytes.chunks(65536) {
                checkpoint(&self.cancel)?;
                out.write_all(block).map_err(unsaved)?;
            }
            out.sync_all().map_err(unsaved)?;
            parts.waiting.push((at, target));
            Ok(())
        }

        /// Gives the waiting files their names and makes those durable.
        fn place(&self, parts: &mut Parts) -> Result<(), Error> {
            let mut folders = BTreeSet::new();
            for (at, target) in std::mem::take(&mut parts.waiting) {
                let folder = target.parent().unwrap_or(&self.folder);
                parts.made.folder(folder).and_then(|()| parts.made.name(&at, &target)).map_err(unsaved)?;
                folders.insert(folder.to_owned());
            }
            folders.iter().try_for_each(|folder| barrier(folder)).map_err(unsaved)
        }

        /// Adds `bytes` to `parts` as `folder`'s file of their SHA-256, unless that file is there already, whole. One
        /// that is there and not whole stays as it is: the job is refused.
        fn stage(&self, parts: &mut Parts, folder: &str, bytes: &[u8]) -> Result<String, Error> {
            let mut hash = c600_digest::Sha256::new();
            for block in bytes.chunks(65536) {
                checkpoint(&self.cancel)?;
                hash.update(block);
            }
            let sha256 = c600_digest::hex(&hash.finish());
            let target = self.folder.join(folder).join(&sha256);
            if parts.waiting.iter().all(|(_, waiting)| *waiting != target) {
                match self.whole(folder, &sha256) {
                    Ok(Some(_)) => {}
                    Ok(None) => self.write(parts, target, bytes)?,
                    Err(e) => {
                        checkpoint(&self.cancel)?;
                        let what = format!("the saved file `{folder}/{sha256}` is damaged or does not read ({e})");
                        let rest = "it stays as it is and nothing was saved; move it away to save it anew";
                        return Err(Error::new(code::PERSISTENCE_FORMAT, format!("{what}; {rest}")));
                    }
                }
            }
            Ok(sha256)
        }

        /// Prepares `bytes`, an input to keep.
        pub(crate) fn input(&self, parts: &mut Parts, bytes: &[u8]) -> Result<(), Error> {
            self.stage(parts, "files", bytes).map(drop)
        }

        /// Gives the prepared files their names, and lists `import`, whose bytes are among them, as the newest one. The
        /// caller says with [`Saved::keep`] that the job succeeded; until then dropping `parts` takes all of it back.
        pub(crate) fn publish(&self, parts: &mut Parts, import: Option<&Json>) -> Result<(), Error> {
            let files = std::mem::take(&mut parts.waiting);
            if self.writable && !files.is_empty() && self.copies()?.contains(&None) {
                self.load()?;
                self.list(parts, &[])?;
            }
            if import.is_some() && (!self.writable || self.load()? != self.imports) {
                return Err(unread());
            }
            parts.waiting = files;
            self.place(parts)?;
            import.map_or(Ok(()), |entry| self.list(parts, &self.with(entry)))
        }

        pub(crate) fn keep(&mut self, parts: &mut Parts, import: Option<&Json>) {
            parts.made.keep();
            if let Some(entry) = import {
                self.imports = self.with(entry);
            }
        }

        /// The listed imports with `entry` as the newest one, which replaces an earlier one that is the same.
        fn with(&self, entry: &Json) -> Vec<Json> {
            self.imports.iter().filter(|listed| *listed != entry).chain([entry]).cloned().collect()
        }

        /// Replaces both index copies.
        fn list(&self, parts: &mut Parts, imports: &[Json]) -> Result<(), Error> {
            for name in [IMPORTS, PUBLISHED] {
                self.write(parts, self.folder.join(name), &index(imports))?;
            }
            self.place(parts)
        }

        /// The bytes of a saved file, none when it is not there. One whose bytes are not the ones its name states is an
        /// error, as one that does not read.
        fn whole(&self, folder: &str, sha256: &str) -> io::Result<Option<Vec<u8>>> {
            if !valid_hash(sha256) {
                return Err(ErrorKind::InvalidInput.into());
            }
            let file = match File::open(self.folder.join(folder).join(sha256)) {
                Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
                file => file?,
            };
            let held = capture(file, &self.cancel)?;
            if held.sha256 != sha256 {
                return Err(io::Error::new(ErrorKind::InvalidData, "its bytes changed"));
            }
            Ok(Some(held.bytes))
        }

        /// The bytes of a kept input, whole and unchanged.
        pub(crate) fn bytes(&self, sha256: &str) -> Option<Vec<u8>> {
            self.whole("files", sha256).ok()?
        }

        /// Prepares a run's list of occurrences. Only a journal wrapper that names it publishes it.
        pub(crate) fn occurrences(&self, parts: &mut Parts, entries: &Json) -> Result<String, Error> {
            self.stage(parts, "occurrences", &canonical(entries))
        }

        pub(crate) fn history(&self, sha: &str) -> Option<Vec<Json>> {
            let Json::List(entries) = read_canonical(&self.whole("occurrences", sha).ok()??).ok()? else { return None };
            Some(entries)
        }

        /// The files of the listed import `entry`, whole and unchanged.
        pub(crate) fn files(&self, entry: &Json) -> Result<GrantedFiles, Lost> {
            let malformed = || Lost { code: code::PERSISTENCE_FORMAT, missing: Vec::new() };
            let mut missing = Vec::new();
            let mut file = |value: &Json| {
                if self.cancel.is_cancelled() {
                    return Err(Lost { code: code::BY_USER, missing: Vec::new() });
                }
                let text = |key: &str| value.get(key).and_then(Json::as_text).map(str::to_owned);
                let (Some(name), Some(sha256)) = (text("name"), text("sha256")) else { return Err(malformed()) };
                let bytes = self.bytes(&sha256).unwrap_or_else(|| {
                    missing.push(name.clone());
                    Vec::new()
                });
                Ok(GrantedFile { name, bytes })
            };
            let manifest = file(entry.get("manifest").ok_or_else(malformed)?)?;
            let Some(Json::List(members)) = entry.get("members") else { return Err(malformed()) };
            let members = members.iter().map(&mut file).collect::<Result<Vec<_>, _>>()?;
            if missing.is_empty() {
                Ok(GrantedFiles { manifest, members })
            } else {
                Err(Lost { code: c600_session::persist::run::codes::INPUT_MISSING, missing })
            }
        }
    }
}
