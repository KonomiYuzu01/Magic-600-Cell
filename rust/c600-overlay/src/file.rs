//! The overlay file on the disk: read once at the start, and written behind a preview.
//!
//! Every file is in one folder of the user zone. [`FILE`] is the overlay in force and [`LAST`] the one before the last
//! write, for [`Store::undo`]. A file that cannot be used is set aside to `overlay.set-aside-<n>.json`, byte for byte,
//! without overwriting an existing file, and the program starts without it.
//!
//! Writes are serialized per user folder by [`LOCK`] (`c600_platform::open_lock_file` + exclusive OS lock). Each
//! temporary file has a unique name created exclusively (`create_new(true)`), and only the file created by that
//! operation is removed on error. The pair `(FILE, LAST)` has a single publication point: renaming a synced commit
//! record to [`COMMIT`]. A crash before that rename leaves the old pair; a crash at or after that rename is recovered
//! on the next open, undo, or commit into the exact new pair, never a mixture.

use std::fmt;
use std::fs::{self, File, OpenOptions};
use std::io::{self, ErrorKind, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use c600_digest::sha256_hex;
use c600_kernel::json::{self, Value};
use c600_platform::{open_lock_file, sync_directory};

use crate::form::Overlay;
use crate::read::{Fault, Reason};

/// The overlay in force.
pub const FILE: &str = "overlay.json";
/// The overlay before the last write.
pub const LAST: &str = "overlay.last.json";
/// The per-folder writer and recovery lock.
pub const LOCK: &str = "overlay.lock";
/// The single-publication-point commit record for the `(FILE, LAST)` pair.
pub const COMMIT: &str = "overlay.commit.json";
/// The largest file that is read or written, in bytes.
pub const MAX_BYTES: u64 = 1 << 20;

const COMMIT_FORMAT: &str = "magic600-overlay-commit";

static TEMP_SEQ: AtomicU64 = AtomicU64::new(1);

/// What the start found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Found {
    /// Safe mode: the file was not looked for.
    SafeMode,
    /// There is no overlay.
    None,
    /// The overlay is in force.
    Used,
    /// The overlay is not used. `name` is its new name, or none when the system refused to rename it.
    SetAside { fault: Fault, name: Option<String> },
}

impl Found {
    /// The line that the program says once, or none when there is nothing to say. It names the file and no folder.
    pub fn line(&self) -> Option<String> {
        let Found::SetAside { fault, name } = self else { return None };
        let kept = match name {
            Some(name) => format!("It was kept as {name}."),
            None => format!("It could not be renamed and is still {FILE}."),
        };
        Some(format!("Your customisations are not in use: {FILE} is {} ({fault}). {kept}", fault.reason.name()))
    }
}

/// Every single write or durability barrier in [`Store::commit_checked`], in order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WriteStep {
    CreateDir,
    LockFolder,
    WriteCommitTemp,
    /// The single publication point: once this rename succeeds, the new `(FILE, LAST)` pair is published.
    PublishCommit,
    SyncCommitDir,
    SetAsideUnrelatedLast,
    WriteLastTemp,
    RenameLast,
    SyncLastDir,
    WriteFileTemp,
    RenameFile,
    SyncFileDir,
    RemoveCommit,
    SyncFinalDir,
}

impl WriteStep {
    /// Every step in execution order.
    pub const ALL: [WriteStep; 14] = [
        WriteStep::CreateDir,
        WriteStep::LockFolder,
        WriteStep::WriteCommitTemp,
        WriteStep::PublishCommit,
        WriteStep::SyncCommitDir,
        WriteStep::SetAsideUnrelatedLast,
        WriteStep::WriteLastTemp,
        WriteStep::RenameLast,
        WriteStep::SyncLastDir,
        WriteStep::WriteFileTemp,
        WriteStep::RenameFile,
        WriteStep::SyncFileDir,
        WriteStep::RemoveCommit,
        WriteStep::SyncFinalDir,
    ];
}

/// Why a commit returned an error, and whether the new overlay was already published on disk.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CommitError {
    /// True when the commit reached or passed [`WriteStep::PublishCommit`] (so the new overlay is active on disk even
    /// though a later materialization or sync step failed).
    pub published: bool,
    pub message: String,
}

impl fmt::Display for CommitError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

/// A write that waits for the solver's word, carrying the exact checked bytes that would be written.
#[derive(Clone, Debug, PartialEq)]
pub struct Prepared {
    overlay: Overlay,
    /// The exact serialized bytes validated against [`MAX_BYTES`] before the preview was issued.
    bytes: Vec<u8>,
    /// The digest of the file that the preview was made over; none for no file.
    base: Option<String>,
}

impl Prepared {
    pub fn overlay(&self) -> &Overlay {
        &self.overlay
    }

    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }
}

/// The overlay of one run of the program.
#[derive(Debug)]
pub struct Store {
    folder: PathBuf,
    found: Found,
    overlay: Overlay,
    /// The digest of [`FILE`]'s bytes as this run last read or wrote them.
    base: Option<String>,
    /// The startup damage notice, delivered at most once by [`Store::take_notice`].
    notice: Option<String>,
}

impl Store {
    /// Reads the overlay in `folder`. This never fails: whatever is wrong with the file, the program starts. In safe
    /// mode nothing is read, and nothing can be written.
    pub fn open(folder: &Path, safe_mode: bool) -> Store {
        Store::open_with_io(folder, safe_mode, &mut |_| {})
    }

    /// As [`Store::open`], calling `on_io` before any filesystem access so tests can verify safe mode touches nothing.
    pub fn open_with_io(folder: &Path, safe_mode: bool, on_io: &mut dyn FnMut(&str)) -> Store {
        let make = |found: Found, overlay, base| {
            let notice = found.line();
            Store { folder: folder.to_owned(), found, overlay, base, notice }
        };
        if safe_mode {
            return make(Found::SafeMode, Overlay::default(), None);
        }
        on_io("check-state");
        let commit_path = folder.join(COMMIT);
        let lock_path = folder.join(LOCK);
        let mut guard = if commit_path.exists() || lock_path.exists() {
            on_io("lock");
            FolderLock::acquire(folder).ok()
        } else {
            None
        };
        if commit_path.exists() {
            on_io("recover");
            let _ = recover_locked(folder);
        }
        let path = folder.join(FILE);
        on_io("read");
        let read_result = match read(&path) {
            Ok(None) => return make(Found::None, Overlay::default(), None),
            Ok(Some(bytes)) => Overlay::parse(&bytes).map(|overlay| (overlay, sha256_hex(&bytes))),
            Err(fault) => Err(fault),
        };
        match read_result {
            Ok((overlay, digest)) => make(Found::Used, overlay, Some(digest)),
            Err(fault) => {
                // Serialize quarantine with any concurrent writer and re-check under the lock.
                if guard.is_none() {
                    on_io("lock-quarantine");
                    guard = FolderLock::acquire(folder).ok();
                }
                if commit_path.exists() {
                    on_io("recover");
                    let _ = recover_locked(folder);
                }
                if let Ok(Some(bytes)) = read(&path) {
                    if let Ok(overlay) = Overlay::parse(&bytes) {
                        return make(Found::Used, overlay, Some(sha256_hex(&bytes)));
                    }
                }
                on_io("set-aside");
                let name = set_aside_locked(folder, FILE);
                drop(guard);
                make(Found::SetAside { fault, name }, Overlay::default(), None)
            }
        }
    }

    pub fn found(&self) -> &Found {
        &self.found
    }

    /// Delivers the startup damage notice once, returning `None` on every subsequent call.
    pub fn take_notice(&mut self) -> Option<String> {
        self.notice.take()
    }

    /// The overlay in force: the empty one when there is none.
    pub fn overlay(&self) -> &Overlay {
        &self.overlay
    }

    /// Prepares a write of `overlay`, enforcing [`MAX_BYTES`] on the exact bytes that would be written before any
    /// preview is given. Nothing is written before [`Store::commit`].
    pub fn prepare(&self, overlay: Overlay) -> Result<Prepared, String> {
        if self.found == Found::SafeMode {
            return Err("safe mode does not change your customisations".to_owned());
        }
        let bytes = overlay.text().into_bytes();
        if bytes.len() as u64 > MAX_BYTES {
            return Err(format!("your customisations are larger than {MAX_BYTES} bytes once written"));
        }
        Ok(Prepared { overlay, bytes, base: self.base.clone() })
    }

    /// Prepares the way back to the overlay before the last write. Undoing twice is a redo.
    pub fn undo(&self) -> Result<Prepared, String> {
        if self.found == Found::SafeMode {
            return Err("safe mode does not change your customisations".to_owned());
        }
        let _guard = if self.folder.join(COMMIT).exists() || self.folder.join(LOCK).exists() {
            FolderLock::acquire(&self.folder).ok()
        } else {
            None
        };
        if self.folder.join(COMMIT).exists() {
            let _ = recover_locked(&self.folder);
        }
        match read(&self.folder.join(LAST)).and_then(|bytes| bytes.map(|bytes| Overlay::parse(&bytes)).transpose()) {
            Ok(Some(overlay)) => self.prepare(overlay),
            Ok(None) => Err("there is no earlier version of your customisations".to_owned()),
            Err(fault) => Err(format!("{LAST} cannot be used: {fault}")),
        }
    }

    /// Writes `prepared` once the solver has confirmed it, and keeps the overlay before it as [`LAST`].
    pub fn commit(&mut self, prepared: Prepared) -> Result<(), String> {
        self.commit_checked(prepared).map_err(|error| error.message)
    }

    /// Like [`Store::commit`], returning [`CommitError`] so callers can tell whether the write was already published
    /// when a later sync or cleanup step failed.
    pub fn commit_checked(&mut self, prepared: Prepared) -> Result<(), CommitError> {
        self.commit_with_hook(prepared, &mut |_| Ok(()))
    }

    /// Like [`Store::commit_checked`], invoking `hook` before each [`WriteStep`] for crash-table and lock testing.
    pub fn commit_with_hook(
        &mut self,
        prepared: Prepared,
        hook: &mut dyn FnMut(WriteStep) -> io::Result<()>,
    ) -> Result<(), CommitError> {
        let not_written = |message: String| CommitError { published: false, message };
        if self.found == Found::SafeMode {
            return Err(not_written("safe mode does not change your customisations".to_owned()));
        }
        if prepared.bytes.len() as u64 > MAX_BYTES {
            return Err(not_written(format!("your customisations are larger than {MAX_BYTES} bytes once written")));
        }
        let failed = |error: io::Error| not_written(format!("your customisations were not saved: {}", error.kind()));

        hook(WriteStep::CreateDir).map_err(failed)?;
        fs::create_dir_all(&self.folder).map_err(failed)?;

        hook(WriteStep::LockFolder).map_err(failed)?;
        let _guard = FolderLock::acquire(&self.folder).map_err(failed)?;

        // Complete any crashed prior commit before checking the base on disk.
        if self.folder.join(COMMIT).exists() {
            recover_locked(&self.folder).map_err(failed)?;
        }

        let now = read(&self.folder.join(FILE))
            .map_err(|fault| not_written(format!("{FILE} cannot be read: {fault}")))?;
        if now.as_deref().map(sha256_hex) != prepared.base || prepared.base != self.base {
            return Err(not_written(format!("{FILE} changed after this preview was made")));
        }

        let (last_bytes, set_aside_last) = match now {
            Some(bytes) => (bytes, None),
            None => {
                let existing_last = match read(&self.folder.join(LAST)) {
                    Ok(Some(bytes)) => Some(sha256_hex(&bytes)),
                    Ok(None) => None,
                    Err(_) => Some(String::new()),
                };
                (Overlay::default().text().into_bytes(), existing_last)
            }
        };

        let record = CommitRecord {
            current: prepared.bytes.clone(),
            current_sha256: sha256_hex(&prepared.bytes),
            last: last_bytes,
            last_sha256: String::new(),
            set_aside_last,
        };
        let record = CommitRecord { last_sha256: sha256_hex(&record.last), ..record };
        let record_bytes = record.encode().map_err(failed)?;

        // Stage the commit record to a unique exclusive temp file, sync it, then publish it atomically.
        let mut commit_temp = create_temp(&self.folder, "commit").map_err(failed)?;
        hook(WriteStep::WriteCommitTemp).map_err(failed)?;
        write_and_sync(&mut commit_temp, &record_bytes).map_err(failed)?;

        hook(WriteStep::PublishCommit).map_err(failed)?;
        commit_temp.persist_as(&self.folder.join(COMMIT)).map_err(failed)?;

        // From this point on, the new pair `(FILE, LAST)` is published via COMMIT.
        let finish = (|| -> io::Result<()> {
            hook(WriteStep::SyncCommitDir)?;
            sync_directory(&self.folder)?;
            materialize_locked(&self.folder, &record, hook)
        })();

        self.base = Some(record.current_sha256);
        self.overlay = prepared.overlay;
        self.found = Found::Used;

        match finish {
            Ok(()) => Ok(()),
            Err(error) => Err(CommitError {
                published: true,
                message: format!(
                    "your customisations were saved and are in use, but syncing the folder failed: {}",
                    error.kind()
                ),
            }),
        }
    }
}

/// Exclusive per-folder lock held for the duration of a write, recovery, or quarantine.
struct FolderLock {
    _file: File,
}

impl FolderLock {
    fn acquire(folder: &Path) -> io::Result<FolderLock> {
        let file = open_lock_file(&folder.join(LOCK), true)?;
        file.lock()?;
        Ok(FolderLock { _file: file })
    }
}

/// A unique temporary file created exclusively in `folder`; removes only itself on drop if not persisted.
struct TempFile {
    path: PathBuf,
    file: Option<File>,
    owned: bool,
}

impl TempFile {
    fn persist_as(mut self, destination: &Path) -> io::Result<()> {
        drop(self.file.take());
        fs::rename(&self.path, destination)?;
        self.owned = false;
        Ok(())
    }
}

impl Drop for TempFile {
    fn drop(&mut self) {
        drop(self.file.take());
        if self.owned {
            let _ = fs::remove_file(&self.path);
        }
    }
}

fn create_temp(folder: &Path, kind: &str) -> io::Result<TempFile> {
    let pid = std::process::id();
    for _ in 0..1024 {
        let seq = TEMP_SEQ.fetch_add(1, Ordering::Relaxed);
        let path = folder.join(format!("overlay.{kind}-{pid}-{seq}.tmp"));
        match OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(file) => return Ok(TempFile { path, file: Some(file), owned: true }),
            Err(error) if error.kind() == ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error),
        }
    }
    Err(io::Error::new(ErrorKind::AlreadyExists, "could not allocate a unique temporary file"))
}

fn write_and_sync(temp: &mut TempFile, bytes: &[u8]) -> io::Result<()> {
    let file = temp.file.as_mut().expect("open temp file");
    file.write_all(bytes)?;
    file.sync_all()
}

struct CommitRecord {
    current: Vec<u8>,
    current_sha256: String,
    last: Vec<u8>,
    last_sha256: String,
    set_aside_last: Option<String>,
}

impl CommitRecord {
    fn encode(&self) -> io::Result<Vec<u8>> {
        let current = std::str::from_utf8(&self.current)
            .map_err(|_| io::Error::new(ErrorKind::InvalidData, "overlay is not UTF-8"))?;
        let last = std::str::from_utf8(&self.last)
            .map_err(|_| io::Error::new(ErrorKind::InvalidData, "last overlay is not UTF-8"))?;
        let set_aside = match &self.set_aside_last {
            Some(sha) => Value::String(sha.clone()),
            None => Value::Null,
        };
        let value = json::object([
            ("format", Value::String(COMMIT_FORMAT.to_owned())),
            ("version", Value::Int(1)),
            ("current", Value::String(current.to_owned())),
            ("current_sha256", Value::String(self.current_sha256.clone())),
            ("last", Value::String(last.to_owned())),
            ("last_sha256", Value::String(self.last_sha256.clone())),
            ("set_aside_last", set_aside),
        ]);
        Ok(value.canonical().into_bytes())
    }

    fn decode(bytes: &[u8]) -> Option<CommitRecord> {
        let value = json::parse(bytes).ok()?;
        if value.get("format").and_then(Value::as_str) != Some(COMMIT_FORMAT)
            || value.get("version").and_then(Value::as_i64) != Some(1)
        {
            return None;
        }
        let current = value.get("current").and_then(Value::as_str)?.as_bytes().to_vec();
        let current_sha256 = value.get("current_sha256").and_then(Value::as_str)?.to_owned();
        let last = value.get("last").and_then(Value::as_str)?.as_bytes().to_vec();
        let last_sha256 = value.get("last_sha256").and_then(Value::as_str)?.to_owned();
        if sha256_hex(&current) != current_sha256 || sha256_hex(&last) != last_sha256 {
            return None;
        }
        let set_aside_last = match value.get("set_aside_last") {
            Some(Value::String(sha)) => Some(sha.clone()),
            Some(Value::Null) | None => None,
            _ => return None,
        };
        Some(CommitRecord { current, current_sha256, last, last_sha256, set_aside_last })
    }
}

/// Completes a published [`COMMIT`] record already on disk while holding [`FolderLock`].
fn recover_locked(folder: &Path) -> io::Result<()> {
    let commit_path = folder.join(COMMIT);
    let bytes = match fs::read(&commit_path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(error),
    };
    let Some(record) = CommitRecord::decode(&bytes) else {
        // Ignore a malformed leftover commit file rather than corrupting FILE/LAST.
        let _ = fs::remove_file(&commit_path);
        return Ok(());
    };
    materialize_locked(folder, &record, &mut |_| Ok(()))
}

fn file_matches(path: &Path, expected_sha256: &str) -> bool {
    fs::read(path).ok().is_some_and(|bytes| sha256_hex(&bytes) == expected_sha256)
}

/// Applies `record` idempotently to `LAST` and `FILE` and removes `COMMIT`.
fn materialize_locked(
    folder: &Path,
    record: &CommitRecord,
    hook: &mut dyn FnMut(WriteStep) -> io::Result<()>,
) -> io::Result<()> {
    if let Some(expected_old) = &record.set_aside_last {
        let last_path = folder.join(LAST);
        let should_move = if expected_old.is_empty() {
            fs::symlink_metadata(&last_path).is_ok() && !file_matches(&last_path, &record.last_sha256)
        } else {
            file_matches(&last_path, expected_old)
        };
        if should_move {
            hook(WriteStep::SetAsideUnrelatedLast)?;
            if set_aside_locked(folder, LAST).is_none() {
                return Err(io::Error::new(ErrorKind::Other, format!("{LAST} could not be renamed")));
            }
        }
    }

    if !file_matches(&folder.join(LAST), &record.last_sha256) {
        let mut temp = create_temp(folder, "last")?;
        hook(WriteStep::WriteLastTemp)?;
        write_and_sync(&mut temp, &record.last)?;
        hook(WriteStep::RenameLast)?;
        temp.persist_as(&folder.join(LAST))?;
        hook(WriteStep::SyncLastDir)?;
        sync_directory(folder)?;
    }

    if !file_matches(&folder.join(FILE), &record.current_sha256) {
        let mut temp = create_temp(folder, "file")?;
        hook(WriteStep::WriteFileTemp)?;
        write_and_sync(&mut temp, &record.current)?;
        hook(WriteStep::RenameFile)?;
        temp.persist_as(&folder.join(FILE))?;
        hook(WriteStep::SyncFileDir)?;
        sync_directory(folder)?;
    }

    hook(WriteStep::RemoveCommit)?;
    match fs::remove_file(folder.join(COMMIT)) {
        Ok(()) => {}
        Err(error) if error.kind() == ErrorKind::NotFound => {}
        Err(error) => return Err(error),
    }
    hook(WriteStep::SyncFinalDir)?;
    sync_directory(folder)
}

/// The bytes of `path`; none when there is no such file.
fn read(path: &Path) -> Result<Option<Vec<u8>>, Fault> {
    let mut bytes = Vec::new();
    let read = File::open(path).and_then(|file| file.take(MAX_BYTES + 1).read_to_end(&mut bytes));
    match read {
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
        Err(error) => Err(Fault::unreadable(error.kind())),
        Ok(_) if bytes.len() as u64 > MAX_BYTES => Err(Fault {
            reason: Reason::Damaged,
            path: String::new(),
            line: 0,
            column: 0,
            message: format!("larger than {MAX_BYTES} bytes"),
        }),
        Ok(_) => Ok(Some(bytes)),
    }
}

/// Moves `name` in `folder` to the first unused `overlay.set-aside-<n>.json` without overwriting any existing entry;
/// called while holding [`FolderLock`].
fn set_aside_locked(folder: &Path, name: &str) -> Option<String> {
    let src = folder.join(name);
    for n in 1u32.. {
        let candidate = format!("overlay.set-aside-{n}.json");
        let dst = folder.join(&candidate);
        match fs::hard_link(&src, &dst) {
            Ok(()) => {
                let _ = sync_directory(folder);
                if fs::remove_file(&src).is_ok() {
                    let _ = sync_directory(folder);
                    return Some(candidate);
                }
                let _ = fs::remove_file(&dst);
                return None;
            }
            Err(error) if error.kind() == ErrorKind::AlreadyExists => continue,
            Err(_) => {
                if fs::symlink_metadata(&dst).is_ok() {
                    continue;
                }
                fs::rename(&src, &dst).ok()?;
                let _ = sync_directory(folder);
                return Some(candidate);
            }
        }
    }
    None
}
