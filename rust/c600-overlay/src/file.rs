//! The overlay file on the disk: observed at each request, and written behind a preview.
//!
//! Every file lives in one folder of the user zone:
//! - [`FILE`] (`overlay.json`) is the current version. It carries a file-level `previous` field (the SHA-256 digest of
//!   the version before it, or `null`).
//! - `versions/<digest>.json` holds each version's exact bytes, written once exclusively under a unique temporary name
//!   and renamed in place. An existing file with the right digest is reused; one with the wrong digest is refused.
//! - Writes are serialized per folder by [`LOCK`] (`overlay.lock`). Replacing [`FILE`] by one rename is the single
//!   point of publication: before it nothing has changed, after it everything has. There is no commit record and no
//!   recovery step.
//! - Opening only reads: it takes no lock, writes nothing, and recovers nothing. Only setting a damaged file aside
//!   writes, under a non-blocking folder lock, after reading the file again; if the lock is busy, the damaged file
//!   stays where it is and the program still starts on the built-in values with the notice.
//! - An undo takes the exact bytes of `versions/<previous>.json`, verifies their digest, and publishes them as they
//!   are without re-serializing.
//! - An interrupted write removes only the version files it created.
//! - No file is written that binds a key twice in one context ([`crate::one_each`]), or that newly names an own module
//!   that is not whole on the disk ([`crate::own`]).
//! - Versions stay. Only when there are more than [`KEPT`] files of our own `<64-hex>.json` form are the oldest removed,
//!   after a publication whose directory sync succeeded: never the current version or the [`UNDO_KEPT`] before it on
//!   the chain of `previous` links, and never in a run that found the file damaged or changed. A failure there is not
//!   an error.

use std::fmt;
use std::fs::{self, File, OpenOptions};
use std::io::{self, ErrorKind, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, PoisonError};
use std::time::{Instant, SystemTime};

use c600_digest::sha256_hex;
use c600_platform::{open_lock_file, sync_directory};

use crate::entry::twice;
use crate::form::{is_sha256_hex, Overlay};
use crate::lay::Dropped;
use crate::own::{self, Archive};
use crate::read::{Fault, Reason};

/// The overlay in force.
pub const FILE: &str = "overlay.json";
/// The subfolder holding content-addressed version snapshots (`versions/<digest>.json`).
pub const VERSIONS: &str = "versions";
/// The per-folder writer and set-aside lock.
pub const LOCK: &str = "overlay.lock";
/// The largest file that is read or written, in bytes.
pub const MAX_BYTES: u64 = 1 << 20;
/// Version files are removed only above this number of them, and then down to it.
const KEPT: usize = 64;
/// How many versions before the current one are never removed.
const UNDO_KEPT: usize = 16;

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
    /// The overlay is not used. `name` is its new name, or none when the system refused to rename it or the lock was
    /// not free.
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

/// Every single write or durability barrier in [`Store::commit_with_hook`], in execution order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WriteStep {
    CreateDir,
    LockFolder,
    /// Only for a write that newly names an own module: its file is there, and is made to survive a power cut first.
    SyncModules,
    WritePrevVersionTemp,
    RenamePrevVersion,
    SyncPrevVersionDir,
    WriteNewVersionTemp,
    RenameNewVersion,
    SyncNewVersionDir,
    WriteOverlayTemp,
    /// The single publication point: once this rename succeeds, the new `overlay.json` is live.
    PublishOverlay,
    SyncOverlayDir,
    PruneOldVersions,
}

impl WriteStep {
    /// Every write step of a normal save, in order.
    pub const SAVE: [WriteStep; 12] = [
        WriteStep::CreateDir,
        WriteStep::LockFolder,
        WriteStep::WritePrevVersionTemp,
        WriteStep::RenamePrevVersion,
        WriteStep::SyncPrevVersionDir,
        WriteStep::WriteNewVersionTemp,
        WriteStep::RenameNewVersion,
        WriteStep::SyncNewVersionDir,
        WriteStep::WriteOverlayTemp,
        WriteStep::PublishOverlay,
        WriteStep::SyncOverlayDir,
        WriteStep::PruneOldVersions,
    ];

    /// Every write step of an undo publication, in order.
    pub const UNDO: [WriteStep; 6] = [
        WriteStep::CreateDir,
        WriteStep::LockFolder,
        WriteStep::WriteOverlayTemp,
        WriteStep::PublishOverlay,
        WriteStep::SyncOverlayDir,
        WriteStep::PruneOldVersions,
    ];
}

/// Every single write or durability barrier when setting a damaged [`FILE`] aside during [`Store::open_with_hook`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SetAsideStep {
    TryLock,
    LinkAside,
    SyncAfterLink,
    RemoveOriginal,
    SyncAfterRemove,
}

impl SetAsideStep {
    /// Every step of setting aside a damaged file, in order.
    pub const ALL: [SetAsideStep; 5] = [
        SetAsideStep::TryLock,
        SetAsideStep::LinkAside,
        SetAsideStep::SyncAfterLink,
        SetAsideStep::RemoveOriginal,
        SetAsideStep::SyncAfterRemove,
    ];
}

/// Why a commit returned an error, and whether the new overlay was already published on disk.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CommitError {
    /// True when the commit reached or passed [`WriteStep::PublishOverlay`] (so the new overlay is live on disk even
    /// though the final directory sync failed).
    pub published: bool,
    /// True when [`FILE`] is no longer the one that the write was prepared over, so that it never can be published.
    pub changed: bool,
    pub message: String,
}

impl CommitError {
    fn not_written(message: String) -> CommitError {
        CommitError { published: false, changed: false, message }
    }

    /// The refusal of a write that was prepared over another [`FILE`].
    fn changed() -> CommitError {
        CommitError { changed: true, ..CommitError::not_written(format!("{FILE} changed after this preview was made")) }
    }
}

impl fmt::Display for CommitError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

/// A write that waits for the solver's word, carrying the exact checked bytes that would be published.
#[derive(Clone, Debug, PartialEq)]
pub struct Prepared {
    overlay: Overlay,
    /// Empty for a base check alone. Otherwise the exact bytes to publish as [`FILE`], validated against [`MAX_BYTES`] before the preview was issued.
    bytes: Vec<u8>,
    /// The digest of [`FILE`] that the preview was made over; none when no [`FILE`] existed.
    base: Option<String>,
    /// The `previous` digest carried inside `bytes`, if any.
    previous: Option<String>,
    /// For a preview that came from [`Store::undo`], the digest of the version that it goes back to, whose exact bytes
    /// it publishes.
    source: Option<String>,
    without: Vec<Dropped>,
}

impl Prepared {
    pub fn overlay(&self) -> &Overlay {
        &self.overlay
    }

    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }

    /// The own modules that the version of an undo names and that cannot be used any more, each with the reason: the undo
    /// goes through without them, and the solver is told before the confirmation.
    pub fn without(&self) -> &[Dropped] {
        &self.without
    }

    /// The way back with `overlay` in the place of the version's own settings, for a version that binds a key twice
    /// ([`crate::one_each`]). It keeps the version's link, so the next way back is the same.
    pub fn with(self, overlay: Overlay) -> Prepared {
        match overlay == self.overlay {
            true => self,
            false => {
                let bytes = overlay.text_with_previous(self.previous.as_deref()).into_bytes();
                Prepared { overlay, bytes, ..self }
            }
        }
    }
}

/// The overlay of one run of the program. A clone looks at the file for itself.
#[derive(Clone, Debug)]
pub struct Store {
    folder: PathBuf,
    /// The folder of the account's overlay, when this one is that of a practice copy ([`Store::of_copy`]).
    account: Option<PathBuf>,
    found: Found,
    overlay: Overlay,
    /// The digest of [`FILE`]'s bytes as this run last read or published them.
    base: Option<String>,
    /// The `previous` digest recorded in the current [`FILE`], if any.
    previous: Option<String>,
    /// Set once this run has found [`FILE`] damaged, or not as it left it: no version is removed any more.
    keep_all: bool,
    /// The startup damage notice, delivered at most once by [`Store::take_notice`].
    notice: Option<String>,
}

impl Store {
    /// Reads the overlay in `folder`. This never fails: whatever is wrong with the file, the program starts. In safe
    /// mode nothing is read, and nothing can be written.
    pub fn open(folder: &Path, safe_mode: bool) -> Store {
        Store::open_with_hooks(folder, safe_mode, &mut |_| {}, &mut |_| Ok(()))
    }

    /// As [`Store::open`], for the overlay in `folder` of a practice copy. The solver's account, whose overlay is in
    /// `account`, is never written from here, but for the name of an archive that has none yet: it tells at the next
    /// opening that the modules of the copy are the solver's ([`Archive`]).
    pub fn of_copy(folder: &Path, account: &Path, safe_mode: bool) -> Store {
        Store { account: Some(account.to_owned()), ..Store::open(folder, safe_mode) }
    }

    /// Goes on in `folder`, where the files of this overlay are now.
    pub fn goes_on_in(&mut self, folder: &Path) {
        self.folder = folder.to_owned();
    }

    /// The folder of this overlay.
    pub fn folder(&self) -> &Path {
        &self.folder
    }

    /// As [`Store::open`], calling `on_io` before any filesystem access so tests can verify safe mode touches nothing
    /// and healthy opens only read.
    pub fn open_with_io(folder: &Path, safe_mode: bool, on_io: &mut dyn FnMut(&str)) -> Store {
        Store::open_with_hooks(folder, safe_mode, on_io, &mut |_| Ok(()))
    }

    /// As [`Store::open`], invoking `hook` before each [`SetAsideStep`] when setting a damaged file aside.
    pub fn open_with_hook(
        folder: &Path,
        safe_mode: bool,
        hook: &mut dyn FnMut(SetAsideStep) -> io::Result<()>,
    ) -> Store {
        Store::open_with_hooks(folder, safe_mode, &mut |_| {}, hook)
    }

    fn open_with_hooks(
        folder: &Path,
        safe_mode: bool,
        on_io: &mut dyn FnMut(&str),
        hook: &mut dyn FnMut(SetAsideStep) -> io::Result<()>,
    ) -> Store {
        let make = |found: Found, overlay, base, previous| {
            let notice = found.line();
            let keep_all = matches!(found, Found::SetAside { .. });
            Store { folder: folder.to_owned(), account: None, found, overlay, base, previous, keep_all, notice }
        };
        if safe_mode {
            return make(Found::SafeMode, Overlay::default(), None, None);
        }
        let path = folder.join(FILE);
        on_io("read");
        let read_result = match read(&path) {
            Ok(None) => return make(Found::None, Overlay::default(), None, None),
            Ok(Some(bytes)) => {
                Overlay::parse_file(&bytes).map(|(overlay, previous)| (overlay, sha256_hex(&bytes), previous))
            }
            Err(fault) => Err(fault),
        };
        match read_result {
            Ok((overlay, digest, previous)) => make(Found::Used, overlay, Some(digest), previous),
            Err(fault) => {
                // Whatever another window made of the damaged file since, this run saw it damaged and prunes nothing.
                let seen = |store: Store| Store { keep_all: true, ..store };
                // Only setting a damaged file aside takes the lock, non-blocking, and re-reads under the lock.
                on_io("try-lock");
                let guard = hook(SetAsideStep::TryLock).and_then(|()| FolderLock::try_acquire(folder, LOCK)).ok();
                let Some(guard) = guard else {
                    return make(Found::SetAside { fault, name: None }, Overlay::default(), None, None);
                };
                on_io("reread");
                let reread = match read(&path) {
                    Ok(None) => return seen(make(Found::None, Overlay::default(), None, None)),
                    Ok(Some(bytes)) => {
                        Overlay::parse_file(&bytes).map(|(overlay, previous)| (overlay, sha256_hex(&bytes), previous))
                    }
                    Err(reread_fault) => Err(reread_fault),
                };
                match reread {
                    Ok((overlay, digest, previous)) => seen(make(Found::Used, overlay, Some(digest), previous)),
                    Err(final_fault) => {
                        on_io("set-aside");
                        let name = set_aside_locked(folder, FILE, "overlay", hook);
                        drop(guard);
                        make(Found::SetAside { fault: final_fault, name }, Overlay::default(), None, None)
                    }
                }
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

    /// The SHA-256 digest of the current [`FILE`] bytes, or none when no file is in force.
    pub fn digest(&self) -> Option<&str> {
        self.base.as_deref()
    }

    /// The `previous` digest recorded in the current [`FILE`], or none.
    pub fn previous(&self) -> Option<&str> {
        self.previous.as_deref()
    }

    /// The solver's own modules in this folder. Safe mode reads none of them.
    pub fn archive(&self) -> Result<Archive, String> {
        match self.found {
            Found::SafeMode => Err("safe mode does not read your own modules".to_owned()),
            _ => Ok(self.modules()),
        }
    }

    fn modules(&self) -> Archive {
        let account = self.account.as_deref();
        account.map_or_else(|| Archive::of(&self.folder), |account| Archive::of_copy(&self.folder, account))
    }

    /// Refuses whatever would lead to a write, in safe mode.
    fn writable(&self) -> Result<(), String> {
        match self.found {
            Found::SafeMode => Err("safe mode does not change your customisations".to_owned()),
            _ => Ok(()),
        }
    }

    /// Prepares a write of `overlay`, enforcing [`MAX_BYTES`] on the exact bytes (including `previous`) that would be
    /// written before any preview is given. Nothing is written before [`Store::commit`].
    pub fn prepare(&self, overlay: Overlay) -> Result<Prepared, String> {
        self.writable()?;
        if let Some(twice) = twice(&overlay) {
            return Err(twice);
        }
        if overlay == self.overlay {
            return self.unchanged();
        }
        let previous = self.version();
        let bytes = overlay.text_with_previous(Some(&previous)).into_bytes();
        if bytes.len() as u64 > MAX_BYTES {
            return Err(format!("your customisations are larger than {MAX_BYTES} bytes once written"));
        }
        Ok(Prepared {
            overlay,
            bytes,
            base: self.base.clone(),
            previous: Some(previous),
            source: None,
            without: Vec::new(),
        })
    }

    /// The digest of the version in force; without a file, of the one that an undo of the first write goes back to.
    fn version(&self) -> String {
        self.base.clone().unwrap_or_else(|| sha256_hex(Overlay::default().text_with_previous(None).as_bytes()))
    }

    /// Prepares the way back to the version named by `previous`: reads the exact bytes from `versions/<previous>.json`,
    /// verifies their SHA-256 digest, and never writes them out anew. Takes no lock and writes nothing.
    ///
    /// The bytes carry their own `previous`, so each undo walks back one step (C, then B, then A). The version left
    /// behind stays in `versions/`; there is no redo. An own module of that version that is gone or damaged by now does not
    /// close the way to the settings before it: the version is written anew without that entry ([`Prepared::without`]).
    pub fn undo(&self) -> Result<Prepared, String> {
        self.writable()?;
        let Some(prev_digest) = self.previous.as_deref() else {
            return Err("there is no earlier version of your customisations".to_owned());
        };
        let bytes = read_checked_version(&self.folder, prev_digest)?;
        let (overlay, prev_prev) = Overlay::parse_file(&bytes)
            .map_err(|fault| format!("the earlier version of your customisations cannot be used: {fault}"))?;
        let source = Some(prev_digest.to_owned());
        let (usable, without) = own::usable(&self.modules(), &self.overlay, &overlay);
        let prepared = Prepared { overlay, bytes, base: self.base.clone(), previous: prev_prev, source, without };
        Ok(prepared.with(usable))
    }

    /// Refresh the snapshot without repairing, renaming or publishing anything.
    pub fn refresh(&mut self) -> Result<(), String> {
        if self.found == Found::SafeMode {
            return Ok(());
        }
        let bytes = read(&self.folder.join(FILE)).map_err(|fault| format!("{FILE} cannot be read: {fault}"))?;
        let digest = bytes.as_deref().map(sha256_hex);
        // A damaged file that could not be renamed was in place, and may be gone by now.
        if digest != self.base || matches!(self.found, Found::SetAside { name: None, .. }) {
            self.keep_all = true;
            let (overlay, previous) = match bytes {
                Some(bytes) => Overlay::parse_file(&bytes).map_err(|fault| fault.to_string())?,
                None => (Overlay::default(), None),
            };
            self.found = if digest.is_some() { Found::Used } else { Found::None };
            (self.overlay, self.previous, self.base) = (overlay, previous, digest);
        }
        Ok(())
    }

    /// A preview that only checks its base. Keep the raw file, including
    /// duplicate entries and the exact previous link, even at the size limit.
    pub fn unchanged(&self) -> Result<Prepared, String> {
        self.writable()?;
        Ok(Prepared {
            overlay: self.overlay.clone(),
            bytes: Vec::new(),
            base: self.base.clone(),
            previous: self.previous.clone(),
            source: None,
            without: Vec::new(),
        })
    }

    /// Checks that [`FILE`] still is what `prepared` was made over. It takes no lock and writes nothing: a caller that
    /// records the change elsewhere first asks before it does, and [`Store::commit`] checks again under the lock.
    pub fn check(&self, prepared: &Prepared) -> Result<(), CommitError> {
        self.writable().map_err(CommitError::not_written)?;
        let now = read(&self.folder.join(FILE))
            .map_err(|fault| CommitError::not_written(format!("{FILE} cannot be read: {fault}")))?;
        match now.as_deref().map(sha256_hex) == prepared.base && prepared.base == self.base {
            true => Ok(()),
            false => Err(CommitError::changed()),
        }
    }

    /// Publishes `prepared` once the solver has confirmed it.
    pub fn commit(&mut self, prepared: Prepared) -> Result<(), String> {
        self.commit_checked(prepared).map_err(|error| error.message)
    }

    /// Like [`Store::commit`], returning [`CommitError`] so callers can tell whether the write is already live on disk
    /// when the final directory sync fails.
    pub fn commit_checked(&mut self, prepared: Prepared) -> Result<(), CommitError> {
        self.commit_with_hook(prepared, &mut |_| Ok(()))
    }

    /// Like [`Store::commit_checked`], invoking `hook` before each [`WriteStep`] for crash-table and lock testing.
    pub fn commit_with_hook(
        &mut self,
        prepared: Prepared,
        hook: &mut dyn FnMut(WriteStep) -> io::Result<()>,
    ) -> Result<(), CommitError> {
        let not_written = CommitError::not_written;
        self.writable().map_err(not_written)?;
        if prepared.bytes.len() as u64 > MAX_BYTES {
            return Err(not_written(format!("your customisations are larger than {MAX_BYTES} bytes once written")));
        }

        let failed = |error: io::Error| not_written(format!("your customisations were not saved: {}", error.kind()));

        let versions_dir = self.folder.join(VERSIONS);
        hook(WriteStep::CreateDir).map_err(failed)?;
        fs::create_dir_all(&self.folder).map_err(failed)?;

        hook(WriteStep::LockFolder).map_err(failed)?;
        let _guard = FolderLock::acquire(&self.folder).map_err(failed)?;

        // Declared after the lock, so that its removals happen while the lock is still held.
        let mut unpublished = Unpublished::default();

        let now = read(&self.folder.join(FILE)).map_err(|fault| {
            self.keep_all = true;
            not_written(format!("{FILE} cannot be read: {fault}"))
        })?;
        if now.as_deref().map(sha256_hex) != prepared.base || prepared.base != self.base {
            self.keep_all = true;
            return Err(CommitError::changed());
        }

        if prepared.bytes.is_empty() {
            return Ok(());
        }
        if let Some(twice) = twice(&prepared.overlay) {
            return Err(not_written(twice));
        }
        own::there(&self.modules(), &self.overlay, &prepared.overlay, &mut || hook(WriteStep::SyncModules))
            .map_err(not_written)?;
        fs::create_dir_all(&versions_dir).map_err(failed)?;
        let new_digest = sha256_hex(&prepared.bytes);
        let prior_bytes = now.unwrap_or_else(|| Overlay::default().text_with_previous(None).into_bytes());
        let prior_digest = sha256_hex(&prior_bytes);
        if let Some(source) = &prepared.source {
            // Re-verify that the target version file in `versions/` is still present and intact under the lock.
            read_checked_version(&self.folder, source).map_err(not_written)?;
        } else if prepared.previous.as_deref() != Some(prior_digest.as_str()) {
            return Err(CommitError::changed());
        }
        // The version that is left behind, which an undo may find only in `overlay.json`.
        ensure_version(
            &versions_dir,
            &prior_digest,
            &prior_bytes,
            WriteStep::WritePrevVersionTemp,
            WriteStep::RenamePrevVersion,
            WriteStep::SyncPrevVersionDir,
            &mut unpublished,
            hook,
        )
        .map_err(not_written)?;
        // An undo publishes a version that is there already.
        ensure_version(
            &versions_dir,
            &new_digest,
            &prepared.bytes,
            WriteStep::WriteNewVersionTemp,
            WriteStep::RenameNewVersion,
            WriteStep::SyncNewVersionDir,
            &mut unpublished,
            hook,
        )
        .map_err(not_written)?;

        // Stage `overlay.json` under its own exclusive temporary name, sync it, then publish by one rename.
        let mut overlay_temp = create_temp(&self.folder, "overlay").map_err(failed)?;
        hook(WriteStep::WriteOverlayTemp).map_err(failed)?;
        write_and_sync(&mut overlay_temp, &prepared.bytes).map_err(failed)?;

        hook(WriteStep::PublishOverlay).map_err(failed)?;
        overlay_temp.persist_as(&self.folder.join(FILE)).map_err(failed)?;

        // Single publication point passed: the new version is now live on disk.
        unpublished.versions.clear();
        self.base = Some(new_digest.clone());
        self.previous = prepared.previous;
        self.overlay = prepared.overlay;
        self.found = Found::Used;

        let sync_result = hook(WriteStep::SyncOverlayDir).and_then(|()| sync_directory(&self.folder));

        // Old versions go only after a publication that is durable; a failure here is not an error.
        if sync_result.is_ok() && !self.keep_all && hook(WriteStep::PruneOldVersions).is_ok() {
            prune_old_versions(&self.folder, &new_digest, self.previous.as_deref());
        }

        match sync_result {
            Ok(()) => Ok(()),
            Err(error) => Err(CommitError {
                published: true,
                changed: false,
                message: format!(
                    "your customisations were saved and are in use, but may not survive a power cut: {}",
                    error.kind()
                ),
            }),
        }
    }
}

/// Reads `versions/<digest>.json`, verifying it exists, fits [`MAX_BYTES`], and matches `digest`.
fn read_checked_version(folder: &Path, digest: &str) -> Result<Vec<u8>, String> {
    if !is_sha256_hex(digest) {
        return Err("the earlier version of your customisations does not match its digest".to_owned());
    }
    let path = folder.join(VERSIONS).join(format!("{digest}.json"));
    match read(&path) {
        Ok(None) => Err("the earlier version of your customisations is missing".to_owned()),
        Err(fault) => Err(format!("the earlier version of your customisations cannot be used: {fault}")),
        Ok(Some(bytes)) if sha256_hex(&bytes) == digest => Ok(bytes),
        Ok(Some(_)) => Err("the earlier version of your customisations does not match its digest".to_owned()),
    }
}

/// Ensures `versions/<digest>.json` holds `bytes`. If a file already exists there with the right digest it is reused;
/// with a wrong digest (or unreadable/directory) it is refused. Otherwise it is written once under an exclusive
/// temporary name, synced, renamed in place (and noted in `unpublished`), and the `versions/` directory is synced.
#[allow(clippy::too_many_arguments)]
fn ensure_version(
    versions_dir: &Path,
    digest: &str,
    bytes: &[u8],
    write_step: WriteStep,
    rename_step: WriteStep,
    sync_step: WriteStep,
    unpublished: &mut Unpublished,
    hook: &mut dyn FnMut(WriteStep) -> io::Result<()>,
) -> Result<(), String> {
    let dest = versions_dir.join(format!("{digest}.json"));
    match fs::symlink_metadata(&dest) {
        Ok(_) => match read(&dest) {
            Ok(Some(existing)) if sha256_hex(&existing) == digest => return Ok(()),
            _ => return Err(format!("{VERSIONS}/{digest}.json does not match its digest")),
        },
        Err(error) if error.kind() == ErrorKind::NotFound => {}
        Err(error) => return Err(format!("your customisations were not saved: {}", error.kind())),
    }

    let failed = |error: io::Error| format!("your customisations were not saved: {}", error.kind());
    let mut temp = create_temp(versions_dir, "ver").map_err(failed)?;
    hook(write_step).map_err(failed)?;
    write_and_sync(&mut temp, bytes).map_err(failed)?;
    hook(rename_step).map_err(failed)?;
    temp.persist_as(&dest).map_err(failed)?;
    unpublished.versions.push(dest);
    hook(sync_step).map_err(failed)?;
    sync_directory(versions_dir).map_err(failed)?;
    Ok(())
}

/// The version files made by a write that has not published yet.
#[derive(Default)]
struct Unpublished {
    versions: Vec<PathBuf>,
}

impl Drop for Unpublished {
    fn drop(&mut self) {
        for path in &self.versions {
            let _ = fs::remove_file(path);
        }
    }
}

/// Above [`KEPT`] version files of our own `<64-hex>.json` form, removes the oldest by modification time down to it,
/// never `current` or the [`UNDO_KEPT`] versions before it. Nothing is removed when that chain cannot be read, and
/// failures are ignored.
fn prune_old_versions(folder: &Path, current: &str, previous: Option<&str>) -> Option<()> {
    let versions_dir = folder.join(VERSIONS);
    let mut files: Vec<(SystemTime, String, PathBuf)> = fs::read_dir(&versions_dir)
        .ok()?
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name().into_string().ok()?;
            let stem = name.strip_suffix(".json").filter(|stem| is_sha256_hex(stem))?.to_owned();
            // The entry's own metadata: a link is not followed.
            let meta = entry.metadata().ok().filter(|meta| meta.is_file())?;
            Some((meta.modified().ok()?, stem, entry.path()))
        })
        .collect();
    let excess = files.len().checked_sub(KEPT).filter(|&excess| excess > 0)?;

    let mut kept = vec![current.to_owned()];
    let mut link = previous.map(str::to_owned);
    for _ in 0..UNDO_KEPT {
        let Some(digest) = link else { break };
        link = Overlay::parse_file(&read_checked_version(folder, &digest).ok()?).ok()?.1;
        kept.push(digest);
    }
    files.retain(|(_, stem, _)| !kept.contains(stem));
    files.sort();
    for (_, _, path) in files.into_iter().take(excess) {
        let _ = fs::remove_file(path);
    }
    let _ = sync_directory(&versions_dir);
    Some(())
}

/// Exclusive per-folder lock held for the duration of a write or set-aside.
pub(crate) struct FolderLock {
    file: File,
}

/// Unlocked before it closes, so that a copy of the handle in a child process that is just starting holds nothing.
impl Drop for FolderLock {
    fn drop(&mut self) {
        let _ = self.file.unlock();
    }
}

impl FolderLock {
    pub(crate) fn acquire(folder: &Path) -> io::Result<FolderLock> {
        let file = open_lock_file(&folder.join(LOCK), true)?;
        file.lock()?;
        Ok(FolderLock { file })
    }

    /// The lock `name` of `folder`, or [`ErrorKind::WouldBlock`] at once while another holder has it.
    pub(crate) fn try_acquire(folder: &Path, name: &str) -> io::Result<FolderLock> {
        let file = open_lock_file(&folder.join(name), true)?;
        file.try_lock().map_err(|error| io::Error::new(ErrorKind::WouldBlock, error.to_string()))?;
        Ok(FolderLock { file })
    }
}

/// The folders of which a test holds a lock ([`watch_patience`]).
static HELD: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());

/// Test hook: while `held`, no wait for a lock of `folder` is given up for its length. A call that waits is then seen to
/// wait, and does not come back because the patience was over.
#[doc(hidden)]
pub fn watch_patience(folder: &Path, held: bool) {
    let mut folders = HELD.lock().unwrap_or_else(PoisonError::into_inner);
    folders.retain(|other| other != folder);
    folders.extend(held.then(|| folder.to_owned()));
}

/// Whether a wait for a lock of `folder` that was to end at `deadline` is over.
pub(crate) fn over(folder: &Path, deadline: Instant) -> bool {
    Instant::now() >= deadline && !HELD.lock().unwrap_or_else(PoisonError::into_inner).iter().any(|held| held == folder)
}

/// A unique temporary file created exclusively in `folder`; removes only itself on drop if not persisted.
pub(crate) struct TempFile {
    path: PathBuf,
    file: Option<File>,
    owned: bool,
}

impl TempFile {
    pub(crate) fn persist_as(mut self, destination: &Path) -> io::Result<()> {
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

pub(crate) fn create_temp(folder: &Path, kind: &str) -> io::Result<TempFile> {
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

pub(crate) fn write_and_sync(temp: &mut TempFile, bytes: &[u8]) -> io::Result<()> {
    let file = temp.file.as_mut().expect("open temp file");
    file.write_all(bytes)?;
    file.sync_all()
}

/// The bytes of `path`; none when there is no such file.
pub(crate) fn read(path: &Path) -> Result<Option<Vec<u8>>, Fault> {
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

/// Moves `name` in `folder` to the first unused `<stem>.set-aside-<n>.json` without overwriting any existing entry;
/// called while holding the file's [`FolderLock`].
pub(crate) fn set_aside_locked(
    folder: &Path,
    name: &str,
    stem: &str,
    hook: &mut dyn FnMut(SetAsideStep) -> io::Result<()>,
) -> Option<String> {
    let src = folder.join(name);
    for n in 1u32.. {
        let candidate = format!("{stem}.set-aside-{n}.json");
        let dst = folder.join(&candidate);
        if fs::symlink_metadata(&dst).is_ok() {
            continue;
        }
        hook(SetAsideStep::LinkAside).ok()?;
        match fs::hard_link(&src, &dst) {
            Ok(()) => {
                if hook(SetAsideStep::SyncAfterLink).and_then(|()| sync_directory(folder)).is_err() {
                    let _ = fs::remove_file(&dst);
                    return None;
                }
                if hook(SetAsideStep::RemoveOriginal).and_then(|()| fs::remove_file(&src)).is_err() {
                    let _ = fs::remove_file(&dst);
                    return None;
                }
                // Original is already removed and set-aside file is live; a sync failure here does not undo it.
                let _ = hook(SetAsideStep::SyncAfterRemove).and_then(|()| sync_directory(folder));
                return Some(candidate);
            }
            Err(error) if error.kind() == ErrorKind::AlreadyExists => continue,
            Err(_) => {
                if fs::symlink_metadata(&dst).is_ok() {
                    continue;
                }
                fs::rename(&src, &dst).ok()?;
                let _ = hook(SetAsideStep::SyncAfterRemove).and_then(|()| sync_directory(folder));
                return Some(candidate);
            }
        }
    }
    None
}

/// The sole local selection receipt, outside the journal and every export.
/// The session already holds its folder lock. Scope the step digest to that
/// folder so even copying the receipt with a journal cannot confirm a copy.
pub struct Selection {
    path: PathBuf,
    value: String,
}

impl Selection {
    pub fn new(folder: &Path, order: u64, step: &str) -> io::Result<Self> {
        let folder = folder.canonicalize()?;
        let scope = sha256_hex(folder.as_os_str().as_encoded_bytes());
        let digest = sha256_hex(format!("{scope}:{step}").as_bytes());
        Ok(Self { path: folder.join("layout.shown"), value: format!("{order} {digest}\n") })
    }

    pub fn confirmed(&self) -> io::Result<bool> {
        let mut bytes = Vec::new();
        match File::open(&self.path) {
            Ok(file) => file.take(96).read_to_end(&mut bytes)?,
            Err(e) if e.kind() == ErrorKind::NotFound => return Ok(false),
            Err(e) => return Err(e),
        };
        Ok(bytes == self.value.as_bytes())
    }

    pub fn confirm(&self) -> io::Result<()> {
        let folder = self.path.parent().expect("session folder");
        let mut temp = create_temp(folder, "shown")?;
        write_and_sync(&mut temp, self.value.as_bytes())?;
        temp.persist_as(&self.path)?;
        sync_directory(folder)
    }
}
