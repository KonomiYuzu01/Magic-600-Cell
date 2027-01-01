//! The source stage of path B (PS3.1, PS3.2; piece I1 of the LP6 plan).

use std::collections::{BTreeMap, BTreeSet};
use std::ffi::{OsStr, OsString};
use std::fs::{self, File, TryLockError};
use std::io::{self, Read, Seek, Write};
use std::path::{Path, PathBuf};

use c600_digest::{hex, sha256, Sha256};
use c600_platform::fault::patiently;
use c600_platform::legacy::{
    self, is_sharing_violation, open_guarded, open_legacy_lock, DirectoryWatch, EntryMetadata, WatchReport,
};

const DATABASE: &str = "session.sqlite3";
const WAL: &str = "session.sqlite3-wal";
/// SQLite's shared-memory sidecar. FP.27 and the owner's locked-copy decision forbid any source `-shm` access: the
/// stage never opens it, never reads or digests it and never copies it (LP6-06). It stays in both snapshots as a
/// directory entry (its name and its metadata, read from the directory listing), so a change
/// to it, like any other, refuses through the snapshot difference or the watch. Its metadata comes from the directory
/// enumeration (`listed_metadata`), never from a handle on the file, not even a zero-access one. Residual: on Windows
/// the directory's record of an open file's size and times can lag; the session lock and the watch bound it, since no
/// 0.4 engine runs while the importer holds the lock.
const SHM: &str = "session.sqlite3-shm";
const LOCK: &str = "engine.lock";
const MAX_ENTRIES: usize = 4_096;
const MAX_DEPTH: usize = 16;
const SOURCE_UNVERIFIED: &str = "PS3:input.source_preservation_unverified";

pub struct SourceRequest {
    pub folder: PathBuf,
    pub staging: PathBuf,
    pub logs: Vec<PathBuf>,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Refusal {
    pub code: &'static str,
    pub reason: String,
}

impl Refusal {
    fn unverified(reason: impl Into<String>) -> Self {
        Self { code: SOURCE_UNVERIFIED, reason: reason.into() }
    }

    fn locked(reason: &str) -> Self {
        Self { code: "PS3:busy.legacy_session_locked", reason: reason.into() }
    }
}

#[derive(Debug)]
pub struct Staged {
    pub staging: PathBuf,
    pub database: PathBuf,
    pub wal: Option<PathBuf>,
    /// The bytes of the copy, as they were compared with the source: nobody reads the files again.
    pub database_bytes: Vec<u8>,
    pub wal_bytes: Option<Vec<u8>>,
    pub source_files: Vec<SourceFile>,
    pub logs: Vec<StagedLog>,
}

#[derive(Debug)]
pub struct SourceFile {
    /// The source-relative name with slash separators.
    pub name: OsString,
    pub size: u64,
    pub sha256: String,
}

#[derive(Debug)]
pub struct StagedLog {
    pub name: OsString,
    pub path: PathBuf,
    pub sha256: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Barrier {
    AfterFirstSnapshot,
    AfterLock,
    AfterCopy,
    AfterFinalLockDigest,
    BeforeRelease,
}

/// Observes the named stage boundaries, and each source file the stage opens, in fixtures.
pub trait Hooks {
    fn at(&mut self, _barrier: Barrier) {}
    /// Called with a source file's folder-relative name just before the stage opens it.
    fn opening(&mut self, _name: &OsStr) {}
    /// Called with the error when the staging folder cannot be made or written, or the copy in it not read back, before the
    /// stage refuses: a full disk or a held copy is no fault of the source, and the refusal's code does not tell them apart.
    fn unstaged(&mut self, _error: &io::Error) {}
}

impl Hooks for () {}

type Snapshot = BTreeMap<OsString, EntryMetadata>;
type Guards = BTreeMap<OsString, File>;
type Digests = BTreeMap<OsString, [u8; 32]>;

struct Observation {
    snapshot: Snapshot,
    digests: Digests,
}

/// Stages and verifies a legacy source with a caller-supplied recursive watch.
/// If the platform has no watch, the caller must refuse with `PS3:input.source_preservation_unverified`
/// ("This system has no directory watch for the import yet.") before calling this function.
pub fn stage(
    request: &SourceRequest,
    watch: &mut dyn DirectoryWatch,
    hooks: &mut dyn Hooks,
    model_check: &mut dyn FnMut(&[u8], Option<&[u8]>) -> Result<(), Refusal>,
) -> Result<Staged, Refusal> {
    let (folder, staging) = discover(request, hooks)?;
    fs::create_dir(&staging).map_err(|error| {
        hooks.unstaged(&error);
        Refusal::unverified("A new staging folder could not be created.")
    })?;

    let result = watch.arm(&folder).map_err(|_| Refusal::unverified("watch-error, watch-not-armed")).and_then(|()| {
        let collected = collect(request, &folder, &staging, hooks, model_check);
        let report = watch.stop_and_drain();
        let (staged, before, after) = collected?;
        decide(&report, &before, &after)?;
        Ok(staged)
    });

    result.map_err(|mut refusal| {
        if remove_staging(&staging).is_err() {
            refusal.reason.push_str(" Staging cleanup failed.");
        }
        refusal
    })
}

/// Removes the staging folder, for which it waits a while when another program holds a file in it. One that is gone already
/// is no error.
pub fn remove_staging(staging: &Path) -> io::Result<()> {
    patiently(|| match fs::remove_dir_all(staging) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        // Windows keeps the name of a file that was removed until its last holder lets go.
        Err(error) if error.kind() == io::ErrorKind::DirectoryNotEmpty => {
            Err(io::Error::new(io::ErrorKind::ResourceBusy, error))
        }
        done => done,
    })
}

fn discover(request: &SourceRequest, hooks: &mut dyn Hooks) -> Result<(PathBuf, PathBuf), Refusal> {
    let missing_database = || Refusal {
        code: "PS1:input.persistence_format",
        reason: "The folder must contain a regular session.sqlite3 file.".into(),
    };
    let folder = fs::canonicalize(&request.folder).map_err(|error| match error.kind() {
        io::ErrorKind::NotFound | io::ErrorKind::NotADirectory => missing_database(),
        _ => Refusal::unverified("The source folder could not be opened."),
    })?;
    match entry_metadata(&folder.join(DATABASE)) {
        Ok(metadata) if metadata.regular => {}
        Err(error) if !matches!(error.kind(), io::ErrorKind::NotFound | io::ErrorKind::NotADirectory) => {
            return Err(Refusal::unverified("The legacy database metadata could not be read."));
        }
        _ => return Err(missing_database()),
    }
    if !entry_metadata(&folder.join(LOCK)).is_ok_and(|metadata| metadata.regular) {
        return Err(Refusal::locked("An existing, regular engine.lock file is required."));
    }

    let name = request.staging.file_name().ok_or_else(|| Refusal::unverified("A staging folder name is required."))?;
    let parent = request.staging.parent().filter(|path| !path.as_os_str().is_empty()).unwrap_or(Path::new("."));
    let parent = fs::canonicalize(parent).map_err(|error| {
        hooks.unstaged(&error);
        Refusal::unverified("The staging parent could not be opened.")
    })?;
    let staging = parent.join(name);
    if parent.starts_with(&folder) || staging.parent() != Some(parent.as_path()) {
        return Err(Refusal::unverified("The staging folder must be outside the source folder."));
    }
    Ok((folder, staging))
}

fn snapshot(folder: &Path) -> Result<Snapshot, Refusal> {
    let root = inspect(folder)?;
    if !root.directory || root.link {
        return Err(Refusal::unverified("The source folder could not be verified."));
    }
    let mut entries = BTreeMap::from([(OsString::from("."), root)]);
    snapshot_children(folder, OsStr::new(""), 0, &mut entries)?;
    Ok(entries)
}

fn snapshot_children(folder: &Path, relative: &OsStr, depth: usize, entries: &mut Snapshot) -> Result<(), Refusal> {
    let list_error = |_| Refusal::unverified("The source directory could not be listed.");
    for child in fs::read_dir(folder).map_err(list_error)? {
        if entries.len() == MAX_ENTRIES || depth == MAX_DEPTH {
            return Err(Refusal::unverified("The source snapshot exceeds its entry or depth limit."));
        }
        let child = child.map_err(list_error)?;
        let child_name = child.file_name();
        let child_name =
            child_name.to_str().ok_or_else(|| Refusal::unverified("A source entry name is not valid UTF-8."))?;
        let mut name = relative.to_os_string();
        if !name.is_empty() {
            name.push("/");
        }
        name.push(child_name);
        let path = child.path();
        let metadata = if is_shm(&name) {
            listed_metadata(&child).map_err(|_| Refusal::unverified("Source entry metadata could not be read."))?
        } else {
            inspect(&path)?
        };
        let descend = metadata.directory && !metadata.link;
        entries.insert(name.clone(), metadata);
        if descend {
            snapshot_children(&path, &name, depth + 1, entries)?;
        }
    }
    Ok(())
}

/// Whether a folder-relative name is the root `-shm` sidecar. Windows names are case-insensitive, so there any case of
/// it is the sidecar and is never opened.
fn is_shm(name: &OsStr) -> bool {
    if cfg!(unix) {
        name == SHM
    } else {
        name.to_str().is_some_and(|name| name.eq_ignore_ascii_case(SHM))
    }
}

/// The source stage judges every reparse point as it judges a link, also a file that a synchronising program keeps: only to
/// read one can make that program change it, and the source stays as it is.
fn untouched(mut entry: EntryMetadata) -> EntryMetadata {
    entry.link |= entry.reparse_point();
    entry.regular &= !entry.link;
    entry
}

fn entry_metadata(path: &Path) -> io::Result<EntryMetadata> {
    legacy::entry_metadata(path).map(untouched)
}

fn handle_metadata(file: &File) -> io::Result<EntryMetadata> {
    legacy::handle_metadata(file).map(untouched)
}

fn listed_metadata(entry: &fs::DirEntry) -> io::Result<EntryMetadata> {
    legacy::listed_metadata(entry).map(untouched)
}

fn inspect(path: &Path) -> Result<EntryMetadata, Refusal> {
    entry_metadata(path).map_err(|_| Refusal::unverified("Source entry metadata could not be read."))
}

fn verify_opened_file(path: &Path, file: &File, expected: &EntryMetadata) -> Result<(), Refusal> {
    let mismatch = || Refusal::unverified("An opened source file does not match the first snapshot.");
    let entry = handle_metadata(file).map_err(|_| mismatch())?;
    if !entry.regular
        || entry.link
        || entry.size != expected.size
        || entry.written != expected.written
        || entry.id != expected.id
    {
        return Err(mismatch());
    }
    if cfg!(unix) {
        // A Unix open can follow a symlink, so also verify the directory entry.
        let named = entry_metadata(path).map_err(|_| mismatch())?;
        if !named.regular || named.link || named.id != entry.id {
            return Err(mismatch());
        }
    } else if entry.attributes != expected.attributes || entry.created != expected.created {
        return Err(mismatch());
    }
    Ok(())
}

fn guard(folder: &Path, entries: &Snapshot, hooks: &mut dyn Hooks) -> Result<Guards, Refusal> {
    if !entries.get(OsStr::new(LOCK)).is_some_and(|metadata| metadata.regular) {
        return Err(Refusal::locked("An existing, regular engine.lock file is required."));
    }
    if !entries.get(OsStr::new(DATABASE)).is_some_and(|metadata| metadata.regular)
        || entries.get(OsStr::new(WAL)).is_some_and(|metadata| !metadata.regular)
    {
        return Err(Refusal::unverified("The database or WAL could not be verified as a regular file."));
    }
    let mut files = BTreeMap::new();
    for (name, metadata) in entries {
        if metadata.link || (!metadata.directory && !metadata.regular) {
            return Err(Refusal::unverified("The source contains a link or a special file."));
        }
        if metadata.directory || name == LOCK || is_shm(name) {
            continue;
        }
        let path = folder.join(name);
        hooks.opening(name);
        let handle = open_guarded(&path).map_err(|error| {
            if is_sharing_violation(&error) {
                Refusal::locked("A source file is in use. Close Magic 600 Cell 0.4 first.")
            } else {
                Refusal::unverified("A read-only source guard could not be opened.")
            }
        })?;
        verify_opened_file(&path, &handle, metadata)?;
        files.insert(name.clone(), handle);
    }
    Ok(files)
}

fn acquire_lock(folder: &Path, expected: &EntryMetadata, hooks: &mut dyn Hooks) -> Result<File, Refusal> {
    let path = folder.join(LOCK);
    hooks.opening(OsStr::new(LOCK));
    let lock = open_legacy_lock(&path).map_err(|error| {
        if error.kind() == io::ErrorKind::NotFound {
            Refusal::locked("The required engine.lock file is missing.")
        } else {
            Refusal::locked("The existing engine.lock file could not be opened read-only.")
        }
    })?;
    verify_opened_file(&path, &lock, expected)?;
    lock.try_lock().map_err(|error| match error {
        TryLockError::WouldBlock => Refusal::locked("Close Magic 600 Cell 0.4 first."),
        TryLockError::Error(_) => Refusal::locked("The existing engine.lock could not be locked."),
    })?;
    Ok(lock)
}

fn collect(
    request: &SourceRequest,
    folder: &Path,
    staging: &Path,
    hooks: &mut dyn Hooks,
    model_check: &mut dyn FnMut(&[u8], Option<&[u8]>) -> Result<(), Refusal>,
) -> Result<(Staged, Observation, Observation), Refusal> {
    let first = snapshot(folder)?;
    hooks.at(Barrier::AfterFirstSnapshot);
    let mut guards = guard(folder, &first, hooks)?;
    let mut lock = acquire_lock(folder, &first[OsStr::new(LOCK)], hooks)?;
    hooks.at(Barrier::AfterLock);

    let collected: Result<_, Refusal> = (|| {
        let lock_digests = digests(&mut lock, &mut guards, || {})?;
        let database = staging.join("copy.sqlite3");
        let db = guards.get_mut(OsStr::new(DATABASE)).expect("the database is guarded");
        copy_bytes(db, &database, hooks)?;
        let wal = if let Some(file) = guards.get_mut(OsStr::new(WAL)) {
            let path = staging.join("copy.sqlite3-wal");
            copy_bytes(file, &path, hooks)?;
            Some(path)
        } else {
            None
        };
        let logs = copy_logs(staging, &request.logs)?;
        hooks.at(Barrier::AfterCopy);

        let database_bytes = read_verified(&database, &lock_digests[OsStr::new(DATABASE)], hooks)?;
        let wal_bytes =
            wal.as_ref().map(|path| read_verified(path, &lock_digests[OsStr::new(WAL)], hooks)).transpose()?;
        model_check(&database_bytes, wal_bytes.as_deref())?;
        let final_digests = digests(&mut lock, &mut guards, || hooks.at(Barrier::AfterFinalLockDigest))?;
        let last = snapshot(folder)?;

        let source_files = lock_digests
            .iter()
            .map(|(name, digest)| SourceFile { name: name.clone(), size: first[name].size, sha256: hex(digest) })
            .collect();
        let staged =
            Staged { staging: staging.to_path_buf(), database, wal, database_bytes, wal_bytes, source_files, logs };
        Ok((
            staged,
            Observation { snapshot: first, digests: lock_digests },
            Observation { snapshot: last, digests: final_digests },
        ))
    })();

    hooks.at(Barrier::BeforeRelease);
    let unlocked = lock.unlock();
    drop(lock);
    drop(guards);
    let collected = collected?;
    unlocked.map_err(|_| Refusal::unverified("The legacy session lock could not be released."))?;
    Ok(collected)
}

fn digests(lock: &mut File, guards: &mut Guards, after_lock_digest: impl FnOnce()) -> Result<Digests, Refusal> {
    let hash = |file: &mut File| {
        file.rewind()
            .and_then(|()| stream_digest(file, &mut io::sink()))
            .map_err(|_| Refusal::unverified("A source digest could not be read."))
    };
    let lock_digest = hash(lock)?;
    after_lock_digest();
    let mut digests = BTreeMap::from([(OsString::from(LOCK), lock_digest)]);
    for (name, file) in guards {
        digests.insert(name.clone(), hash(file)?);
    }
    Ok(digests)
}

fn stream_digest(input: &mut File, output: &mut impl Write) -> io::Result<[u8; 32]> {
    let mut hash = Sha256::new();
    let mut buffer = [0u8; 64 * 1024];
    loop {
        let count = match input.read(&mut buffer) {
            Ok(0) => return Ok(hash.finish()),
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            result => result?,
        };
        let bytes = &buffer[..count];
        output.write_all(bytes)?;
        hash.update(bytes);
    }
}

fn copy_bytes(input: &mut File, staged: &Path, hooks: &mut dyn Hooks) -> Result<(), Refusal> {
    let mut output = File::create_new(staged).map_err(|error| {
        hooks.unstaged(&error);
        Refusal::unverified("A staged copy could not be created.")
    })?;
    input.rewind().and_then(|()| io::copy(input, &mut output)).map_err(|error| {
        hooks.unstaged(&error);
        Refusal::unverified("The database or WAL could not be copied.")
    })?;
    Ok(())
}

fn read_verified(path: &Path, expected: &[u8; 32], hooks: &mut dyn Hooks) -> Result<Vec<u8>, Refusal> {
    let bytes = patiently(|| fs::read(path)).map_err(|error| {
        hooks.unstaged(&error);
        Refusal::unverified("A staged copy could not be read.")
    })?;
    if sha256(&bytes) != *expected {
        return Err(Refusal::unverified("A staged copy digest differs from the locked source digest."));
    }
    Ok(bytes)
}

fn copy_logs(staging: &Path, selected: &[PathBuf]) -> Result<Vec<StagedLog>, Refusal> {
    if selected.is_empty() {
        return Ok(Vec::new());
    }
    let folder = staging.join("logs");
    fs::create_dir(&folder).map_err(|_| Refusal::unverified("The staged log folder could not be created."))?;
    let mut logs = Vec::new();
    for log in selected {
        let name = log.file_name().ok_or_else(|| Refusal::unverified("A selected log has no file name."))?;
        if name.to_str().is_none() {
            return Err(Refusal::unverified("A selected log basename is not valid UTF-8."));
        }
        let path = folder.join(name);
        if path.parent() != Some(folder.as_path()) || !fs::metadata(log).is_ok_and(|metadata| metadata.is_file()) {
            return Err(Refusal::unverified("A selected log is not a regular file with a usable name."));
        }
        let mut output = File::create_new(&path).map_err(|error| match error.kind() {
            io::ErrorKind::AlreadyExists => Refusal::unverified("Selected logs have duplicate file names."),
            _ => Refusal::unverified("A staged log could not be created."),
        })?;
        let mut input = File::open(log).map_err(|_| Refusal::unverified("A selected log could not be opened."))?;
        let digest = stream_digest(&mut input, &mut output)
            .map_err(|_| Refusal::unverified("A selected log could not be copied."))?;
        logs.push(StagedLog { name: name.to_os_string(), path, sha256: hex(&digest) });
    }
    Ok(logs)
}

fn decide(watch: &WatchReport, before: &Observation, after: &Observation) -> Result<(), Refusal> {
    let mut reasons = Vec::new();
    if !watch.events.is_empty() {
        reasons.push("event".to_string());
    }
    if watch.overflows != 0 {
        reasons.push("overflow".to_string());
    }
    if !watch.errors.is_empty() {
        reasons.push("watch-error".to_string());
    }
    if !watch.armed {
        reasons.push("watch-not-armed".to_string());
    }
    let snapshot_changes = diff_snapshots(&before.snapshot, &after.snapshot);
    if !snapshot_changes.is_empty() {
        reasons.push(format!("snapshot-diff [{}]", snapshot_changes.join(", ")));
    }
    let digest_changes: Vec<_> = before
        .digests
        .keys()
        .chain(after.digests.keys())
        .collect::<BTreeSet<_>>()
        .into_iter()
        .filter(|&name| before.digests.get(name) != after.digests.get(name))
        .map(|name| display_name(name))
        .collect();
    if !digest_changes.is_empty() {
        reasons.push(format!("digest-diff [{}]", digest_changes.join(", ")));
    }
    if reasons.is_empty() {
        Ok(())
    } else {
        Err(Refusal::unverified(reasons.join(", ")))
    }
}

fn diff_snapshots(before: &Snapshot, after: &Snapshot) -> Vec<String> {
    let mut changes = Vec::new();
    for name in before.keys().chain(after.keys()).collect::<BTreeSet<_>>() {
        match (before.get(name), after.get(name)) {
            (Some(_), None) => changes.push(format!("{}:removed", display_name(name))),
            (None, Some(_)) => changes.push(format!("{}:added", display_name(name))),
            (Some(a), Some(b)) if a != b => {
                let name = display_name(name);
                for (field, differs) in [
                    ("attributes", a.attributes != b.attributes),
                    ("changed", a.changed != b.changed),
                    ("created", a.created != b.created),
                    ("directory", a.directory != b.directory),
                    ("id", a.id != b.id),
                    ("link", a.link != b.link),
                    ("links", a.links != b.links),
                    ("regular", a.regular != b.regular),
                    ("size", a.size != b.size),
                    ("written", a.written != b.written),
                ] {
                    if differs {
                        changes.push(format!("{name}:{field}"));
                    }
                }
            }
            _ => {}
        }
    }
    changes
}

fn display_name(name: &OsStr) -> String {
    name.to_str().expect("snapshot names are valid UTF-8").escape_debug().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// LP6-06: the root sidecar in any case is never opened where names are case-insensitive.
    #[test]
    fn the_shm_name_matches_any_case_off_unix() {
        assert!(is_shm(OsStr::new(SHM)));
        assert_eq!(is_shm(OsStr::new("SESSION.SQLITE3-SHM")), !cfg!(unix));
        assert!(!is_shm(OsStr::new("sub/session.sqlite3-shm")));
        assert!(!is_shm(OsStr::new(WAL)));
    }
}
