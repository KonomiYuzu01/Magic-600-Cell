//! The folder of a new session while it is built: one way for a solve, a practice copy, a research session and the copy
//! of a solve beside it.
//!
//! 1. [`Fresh::start`] makes the folder `.<name>.<process id>-<counter>.new` beside the place of the session. Everything
//!    of the session is made in it, each file and folder with "create new", and nobody opens a folder with such a name
//!    ([`refuse_unfinished`]).
//! 2. [`Fresh::publish`] compares the folder with the list of what was made, and gives it its own name in one rename. The
//!    place is missing or an empty folder then: a folder with anything in it, a file or a link is refused. Before the
//!    rename a failure or a cancel takes back what the attempt made, if the folder holds exactly that; otherwise it
//!    removes nothing and names the folder. After the rename nothing is taken back by anyone.
//! 3. [`Built::open`] opens the session as every other one is opened, if it is still the one that was built.
//!
//! Whether the place may be a session ([`crate::admission`]) is asked before the first folder is made, again when the
//! folder beside the place is there, again before the rename, and by the opening, before the lock and under it. So of two
//! creations in one place, or in a place and one below it, at least one sees the other. A sync program or a person may
//! put files into any of these folders at any time: nothing that the attempt did not make is ever removed, cut or
//! replaced. What is not promised is in `rust/README.md`.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsStr;
use std::fmt;
use std::fs::{self, File, OpenOptions};
use std::io::{self, ErrorKind, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};
use std::time::{Duration, Instant};

use c600_command::Error;
use c600_digest::{hex, sha256_hex, Sha256};
use c600_platform::fault::{kind, may_pass, PATIENCE};
use c600_platform::legacy::{entry_metadata, handle_metadata, EntryMetadata};

use crate::command_store::SessionDisk;
use crate::disk::{Disk, LOCK};
use crate::store::JOURNAL;
use crate::types::code::DISK_FULL;

/// The files with which earlier versions marked a folder in which a creation had begun and not ended.
const OLD_MARKS: [&str; 2] = ["unfinished", "creating"];

// Moves with the folder. Only the builder that synced the parent may retire it.
const RESTORING: &str = "restore.pending";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RestoreState {
    Unfinished,
    Refused,
    Uncertain,
    Published,
}

/// Inspect a restore name after interruption without opening, removing or
/// attributing it to a particular window. Replay and locking are still required.
pub fn restore_state(dir: &Path) -> io::Result<RestoreState> {
    if !entry(dir)?.is_some_and(|entry| entry.directory && !entry.link) {
        return Ok(RestoreState::Refused);
    }
    if is_unfinished(dir)? {
        return Ok(RestoreState::Unfinished);
    }
    if there(&dir.join(RESTORING))? {
        return Ok(RestoreState::Uncertain);
    }
    if !there(&dir.join(JOURNAL))? {
        return Ok(RestoreState::Refused);
    }
    Ok(if SessionDisk::read_only(dir).is_ok() && entry(&dir.join(LOCK))?.is_some_and(|e| e.regular) {
        RestoreState::Published
    } else {
        RestoreState::Uncertain
    })
}

/// One change to the file system, or one look at it that decides, for [`watch`].
#[doc(hidden)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Folder,
    File,
    Write,
    Sync,
    Barrier,
    Link,
    Replace,
    Check,
    Publish,
    /// Another try of a rename that was held up. How often it comes depends on the other program.
    Retry,
    Open,
    Undo,
}

type Watch = Box<dyn FnMut(Step, &Path) -> io::Result<()>>;
thread_local! {
    static WATCH: RefCell<Option<Watch>> = const { RefCell::new(None) };
}

/// Test hook: on this thread, `watch` sees every step just before it is taken, and can fail it.
#[doc(hidden)]
pub fn watch(watch: Option<Watch>) {
    WATCH.set(watch);
}

#[doc(hidden)]
pub fn step(step: Step, at: &Path) -> io::Result<()> {
    // The hook is away while it runs, so that it may use the file system itself.
    let Some(mut watch) = WATCH.take() else { return Ok(()) };
    let answer = watch(step, at);
    WATCH.set(Some(watch));
    answer
}

/// What `e` says; under the store's own code when the disk is full, which has to stay one in every sentence made of it. An
/// error that says it already is not given the code again.
pub fn said(e: &io::Error) -> String {
    let words = e.to_string();
    match e.kind() {
        ErrorKind::StorageFull | ErrorKind::QuotaExceeded if !words.contains(DISK_FULL) => {
            format!("{DISK_FULL}: {words}")
        }
        _ => words,
    }
}

/// The sentence that `tell` makes of `why`, with the code that `why` begins with in front of all of it: the window takes a
/// code off the front of a sentence, and one in the middle is read as it stands.
fn told(why: &str, tell: impl FnOnce(&str) -> String) -> String {
    let is_code = |code: &str| {
        let name = code.split_once(':').map_or("", |(_, name)| name);
        name.contains('.') && name.bytes().all(|b| b.is_ascii_lowercase() || b == b'_' || b == b'.')
    };
    match why.split_once(": ").filter(|(code, _)| is_code(code)) {
        Some((code, words)) => format!("{code}: {}", tell(words)),
        None => tell(why),
    }
}

/// Makes the names in `folder` durable.
pub fn barrier(folder: &Path) -> io::Result<()> {
    step(Step::Barrier, folder)?;
    crate::place::sync_dir(folder, false).map(drop)
}

/// What has the name `at`, not following a link. One that cannot be looked at is an error.
fn entry(at: &Path) -> io::Result<Option<EntryMetadata>> {
    match entry_metadata(at) {
        Ok(entry) => Ok(Some(entry)),
        Err(e) if matches!(e.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory) => Ok(None),
        Err(e) => Err(io::Error::new(e.kind(), format!("`{}` does not read: {e}", at.display()))),
    }
}

/// Whether something has the name `at`. One that cannot be looked at is an error.
pub fn there(at: &Path) -> io::Result<bool> {
    Ok(entry(at)?.is_some())
}

/// `folder` with its links resolved. What does not exist yet stands below its nearest existing ancestor.
pub fn resolved(folder: &Path) -> io::Result<PathBuf> {
    let folder = std::path::absolute(folder)?;
    let mut missing = Vec::new();
    let mut at = folder.as_path();
    let mut found = loop {
        match at.canonicalize() {
            Ok(found) => break found,
            Err(e) if e.kind() == ErrorKind::NotFound => {
                missing.push(at.file_name().ok_or(ErrorKind::InvalidInput)?);
                at = at.parent().ok_or(e)?;
            }
            Err(e) => return Err(e),
        }
    };
    found.extend(missing.iter().rev());
    Ok(found)
}

/// Whether `name` is the name of a folder that is being built: `.<name>.<process id>-<counter>.new`.
fn building(name: &OsStr) -> bool {
    let number = |text: &[u8]| !text.is_empty() && text.iter().all(u8::is_ascii_digit);
    let inner = name.as_encoded_bytes().strip_prefix(b".").and_then(|name| name.strip_suffix(b".new"));
    inner.is_some_and(|inner| match inner.iter().rposition(|byte| *byte == b'.') {
        Some(dot) if dot > 0 => inner[dot + 1..].split(|byte| *byte == b'-').map(number).eq([true, true]),
        _ => false,
    })
}

/// Refuses `folder` when it is, or lies in, a folder in which a creation was not finished: one that is being built, or
/// was left behind so, and one with a mark of an earlier version. Every creation, opening, look and grant of a folder asks
/// this. Nothing removes such a folder by itself.
pub fn refuse_unfinished(folder: &Path) -> io::Result<()> {
    let folder = resolved(folder)?;
    for (i, dir) in folder.ancestors().enumerate() {
        let unfinished = match is_unfinished(dir) {
            Err(e) if i > 0 && e.kind() == ErrorKind::PermissionDenied => dir.file_name().is_some_and(building),
            other => other?,
        };
        if unfinished {
            let why = format!("unfinished session creation: a creation in `{}` was not finished", dir.display());
            return Err(io::Error::other(why));
        }
    }
    Ok(())
}

/// Whether a creation in `dir` itself was not finished, by its name or by a mark of an earlier version in it.
pub fn is_unfinished(dir: &Path) -> io::Result<bool> {
    let mut unfinished = dir.file_name().is_some_and(building);
    for mark in OLD_MARKS {
        // A folder with that name is no mark. A link is one, wherever it leads.
        unfinished |= entry(&dir.join(mark))?.is_some_and(|mark| mark.link || !mark.directory);
    }
    Ok(unfinished)
}

/// Refuses a file with more than one name, where the platform's std tells the number of names (not on Windows: a host
/// there brings its own check).
pub fn one_name(file: &File) -> io::Result<()> {
    match handle_metadata(file)?.links {
        Some(1) | None => Ok(()),
        Some(_) => Err(io::Error::new(ErrorKind::PermissionDenied, "the file has more than one name")),
    }
}

/// What a host asks of the place of a session, new or not, and of the files in it.
#[derive(Clone, Copy)]
pub struct Rules {
    /// Whether a session may be in a folder ([`crate::admission`]).
    pub admit: fn(&Path) -> Result<(), Error>,
    /// Whether an open file has one name only.
    pub single: fn(&File) -> io::Result<()>,
}
/// What one attempt made, oldest first. Unless it is kept, dropping it takes back exactly that.
#[derive(Debug, Default)]
pub struct Own {
    /// Each name, and whether it is a folder.
    made: Vec<(PathBuf, bool)>,
    /// What could not be taken back.
    stays: Vec<String>,
}

impl Own {
    /// Makes the folder `at`, which must not be there.
    pub fn folder(&mut self, at: &Path) -> io::Result<()> {
        step(Step::Folder, at)?;
        fs::create_dir(at)?;
        self.made.push((at.to_owned(), true));
        Ok(())
    }

    /// Makes `dir` and the missing folders above it, each with a durable name. One that is there, or that another
    /// attempt makes meanwhile, is not this one's.
    pub fn folders(&mut self, dir: &Path) -> io::Result<()> {
        let missing: Vec<&Path> =
            dir.ancestors().take_while(|dir| !dir.as_os_str().is_empty() && !dir.exists()).collect();
        for dir in missing.into_iter().rev() {
            match self.folder(dir) {
                Err(e) if e.kind() == ErrorKind::AlreadyExists => continue,
                made => made?,
            }
            barrier(dir.parent().filter(|parent| !parent.as_os_str().is_empty()).unwrap_or(Path::new(".")))?;
        }
        Ok(())
    }

    /// Makes the file `at`, which must not be there, for its bytes to be appended.
    pub fn create(&mut self, at: &Path) -> io::Result<File> {
        step(Step::File, at)?;
        let file = OpenOptions::new().append(true).create_new(true).open(at)?;
        self.took(at);
        Ok(file)
    }

    /// Makes the file `at`, which must not be there, with `bytes`, and syncs it.
    pub fn file(&mut self, at: &Path, bytes: &[u8]) -> io::Result<()> {
        let mut file = self.create(at)?;
        step(Step::Write, at)?;
        file.write_all(bytes)?;
        step(Step::Sync, at)?;
        file.sync_all()
    }

    /// The file `at` is this attempt's from now on.
    pub fn took(&mut self, at: &Path) {
        self.made.push((at.to_owned(), false));
    }

    /// `at` is not this attempt's any more: it is gone, or it was handed over.
    pub fn forget(&mut self, at: &Path) {
        self.made.retain(|(made, _)| made != at);
    }

    /// Removes the file `at`, of which the attempt has no more need. One that does not go stays on its list.
    pub fn retire(&mut self, at: &Path) {
        match step(Step::Undo, at).and_then(|()| fs::remove_file(at)) {
            Err(e) if e.kind() != ErrorKind::NotFound => {}
            _ => self.forget(at),
        }
    }

    /// The attempt succeeded.
    pub fn keep(&mut self) {
        self.made.clear();
    }

    /// Takes everything back, and says what stays: a folder that holds something else, or what does not go.
    pub fn undo(&mut self) -> Option<String> {
        self.undo_if(&|_| Ok(()))
    }

    /// [`Own::undo`] as long as `same` says of each file, right before it goes, that it is the one that was made. The
    /// first one that is not ends it.
    fn undo_if(&mut self, same: &dyn Fn(&Path) -> io::Result<()>) -> Option<String> {
        self.back(same);
        let stays = std::mem::take(&mut self.stays);
        (!stays.is_empty()).then(|| format!("not taken back: {}", stays.join(", ")))
    }

    /// Takes everything back: `why`, and what stays.
    pub fn fail(&mut self, why: impl fmt::Display) -> String {
        self.undo().map_or_else(|| why.to_string(), |stays| format!("{why}; {stays}"))
    }

    fn back(&mut self, same: &dyn Fn(&Path) -> io::Result<()>) {
        while let Some((at, folder)) = self.made.pop() {
            let undo = step(Step::Undo, &at);
            if let Err(e) = if folder { Ok(()) } else { same(&at) } {
                self.stays.push(format!("`{}` ({e})", at.display()));
                self.made.clear();
                return;
            }
            // Windows would remove a link that somebody put there as if it were the folder.
            let link = |()| Ok(folder && entry(&at)?.is_some_and(|entry| entry.link));
            let gone = undo.and_then(link).and_then(|link| match folder {
                _ if link => Err(io::Error::other("it is a link now")),
                true => fs::remove_dir(&at),
                false => fs::remove_file(&at),
            });
            match gone {
                Err(e) if e.kind() != ErrorKind::NotFound => self.stays.push(format!("`{}` ({e})", at.display())),
                _ => {}
            }
        }
    }
}
impl Drop for Own {
    fn drop(&mut self) {
        self.undo();
    }
}

/// Why a creation gave no open session, by what stands now.
#[derive(Debug)]
pub enum NotOpen {
    /// Nothing was published, and what the attempt made is taken back.
    Refused(String),
    /// The rename failed and the folder that was built is gone: nothing was removed, and both names are in the text.
    Uncertain(String),
    /// The session stands at its place, and nothing takes it back.
    Published(String),
}

impl fmt::Display for NotOpen {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let (NotOpen::Refused(why) | NotOpen::Uncertain(why) | NotOpen::Published(why)) = self;
        f.write_str(why)
    }
}

/// What stood in the way of the first file or folder of a new session that failed, for whoever has to tell it: the store
/// passes only words on, and a full disk, a denied access and a held file ask for different things.
#[derive(Clone, Debug, Default)]
pub struct Fault(Arc<OnceLock<ErrorKind>>);

impl Fault {
    /// The error's kind as [`kind`] gives it, or none while nothing failed.
    pub fn kind(&self) -> Option<ErrorKind> {
        self.0.get().copied()
    }

    fn note<T>(&self, done: io::Result<T>) -> io::Result<T> {
        done.inspect_err(|error| {
            // The first one stays.
            let _ = self.0.set(kind(error));
        })
    }
}

/// A new session, from the first name of its folder to the rename that publishes it. Dropping it takes it back.
pub struct Fresh {
    state: Arc<Mutex<State>>,
    beside: Vec<PathBuf>,
}

struct State {
    rules: Rules,
    /// Where the session will be, and the folder beside it in which it is built.
    place: PathBuf,
    folder: PathBuf,
    journal: Option<File>,
    /// Only the two multi-member restore files stay open. Never accumulate their bytes.
    streams: BTreeMap<String, (File, Sha256)>,
    restoring: bool,
    /// What the attempt made; none once it ended.
    own: Option<Own>,
    /// The bytes of each file that was made, by its name in the folder: the journal's, and the digest of the others'.
    log: Vec<u8>,
    files: BTreeMap<String, String>,
    /// The file whose write failed and all the bytes that it was to have: it may hold any beginning of them.
    part: Option<(String, Vec<u8>)>,
    /// The write that failed. Every later one gets its reason too, and so does the word of a caller that does not have it.
    cause: Option<(ErrorKind, String)>,
    fault: Fault,
}

fn lock(state: &Mutex<State>) -> MutexGuard<'_, State> {
    state.lock().unwrap_or_else(PoisonError::into_inner)
}

fn taken() -> io::Error {
    io::Error::new(ErrorKind::AlreadyExists, "the session folder is not empty")
}

/// A place that a session may take: missing, or a plain folder. The rename itself refuses one that is not empty, but it
/// would replace a file.
fn plain(place: &Path) -> io::Result<bool> {
    match entry(place)? {
        Some(entry) if entry.link || !entry.directory => {
            Err(io::Error::new(ErrorKind::AlreadyExists, format!("`{}` is not a plain folder", place.display())))
        }
        entry => Ok(entry.is_some()),
    }
}

fn admitted(place: &Path, rules: Rules) -> io::Result<()> {
    (rules.admit)(place).map_err(|e| io::Error::other(format!("{}: {}", e.code, e.detail)))
}

fn changed(at: &Path) -> io::Error {
    io::Error::other(format!("another program changed `{}`", at.display()))
}

fn at(folder: &Path, name: &str) -> PathBuf {
    name.split('/').fold(folder.to_owned(), |path, part| path.join(part))
}

fn file_digest(file: &mut File) -> io::Result<String> {
    let mut hash = Sha256::new();
    let mut buf = [0; 64 * 1024];
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            return Ok(hex(&hash.finish()));
        }
        hash.update(&buf[..n]);
    }
}

impl State {
    fn own(&mut self) -> io::Result<&mut Own> {
        self.own.as_mut().ok_or_else(|| io::Error::new(ErrorKind::NotConnected, "the session is not being made"))
    }

    fn file(&mut self, name: &str, bytes: &[u8]) -> io::Result<()> {
        let at = at(&self.folder, name);
        self.own()?.file(&at, bytes).inspect_err(|_| self.part = Some((name.to_owned(), bytes.to_vec())))?;
        self.files.insert(name.to_owned(), sha256_hex(bytes));
        Ok(())
    }

    /// Takes the attempt back: `why`, and what stays. The folder of the session goes only when it holds what was made,
    /// all of it and nothing else; otherwise nothing is removed, and the text names it.
    fn fail(&mut self, why: impl fmt::Display) -> String {
        let mut why = why.to_string();
        if let Some((kind, cause)) = self.cause.take().filter(|(_, cause)| !why.contains(cause)) {
            why = said(&io::Error::new(kind, format!("{why}: {cause}")));
        }
        drop(self.close());
        if self.own.is_none() {
            return why;
        }
        let stays = match step(Step::Undo, &self.folder).and_then(|()| self.compare()) {
            Ok(()) => self.own.take().and_then(|mut own| own.undo_if(&|at| self.same(at))),
            Err(e) => {
                self.keep();
                Some(if self.restoring {
                    format!("The unfinished restore was kept ({e})")
                } else {
                    format!("not taken back: `{}` ({e})", self.folder.display())
                })
            }
        };
        stays.map_or(why.clone(), |stays| format!("{why}; {stays}"))
    }

    /// Ends the writing of the journal, which is one of the files from now on.
    fn close(&mut self) -> Option<File> {
        for (name, (_, hash)) in std::mem::take(&mut self.streams) {
            self.files.insert(name, hex(&hash.finish()));
        }
        let journal = self.journal.take()?;
        self.files.insert(JOURNAL.to_owned(), sha256_hex(&self.log));
        Some(journal)
    }

    /// The last sync of everything, from the files outward.
    fn sync(&mut self) -> io::Result<()> {
        if let Some((kind, cause)) = self.cause.take() {
            return Err(io::Error::new(kind, cause));
        }
        if let Some((name, _)) = &self.part {
            return Err(io::Error::other(format!("`{name}` was not written")));
        }
        if let Some(journal) = self.close() {
            step(Step::Sync, &self.folder.join(JOURNAL))?;
            journal.sync_all()?;
        }
        let mut folders = self.made()?;
        folders.retain(|_, folder| *folder);
        folders.keys().rev().try_for_each(|dir| barrier(dir))
    }

    /// What was made of the session's folder, itself included, and whether it is a folder.
    fn made(&mut self) -> io::Result<BTreeMap<PathBuf, bool>> {
        let folder = self.folder.clone();
        Ok(self.own()?.made.iter().filter(|(at, _)| at.starts_with(&folder)).cloned().collect())
    }

    fn entry_name<'a>(&self, path: &'a Path) -> &'a Path {
        if self.restoring {
            path.strip_prefix(&self.folder).unwrap_or(path)
        } else {
            path
        }
    }

    /// Refuses the folder unless it holds what was made, all of it and nothing else.
    fn compare(&mut self) -> io::Result<()> {
        if self.restoring {
            crate::place::no_link(&self.folder)?;
        }
        let mut made = self.made()?;
        made.remove(&self.folder);
        let mut open = vec![self.folder.clone()];
        while let Some(dir) = open.pop() {
            for found in fs::read_dir(&dir)? {
                let at = found?.path();
                if !made.remove(&at).ok_or_else(|| changed(self.entry_name(&at)))? {
                    self.same(&at)?;
                    continue;
                }
                let entry = entry_metadata(&at)?;
                if entry.link || !entry.directory {
                    return Err(changed(self.entry_name(&at)));
                }
                open.push(at);
            }
        }
        made.keys().next().map_or(Ok(()), |gone| Err(changed(self.entry_name(gone))))
    }

    /// Refuses the file `at` unless it is the one that was made.
    fn same(&self, at: &Path) -> io::Result<()> {
        let shown = self.entry_name(at);
        if !entry(at)?.is_some_and(|entry| entry.regular) {
            return Err(changed(shown));
        }
        let mut file = File::open(at)?;
        (self.rules.single)(&file).map_err(|e| io::Error::new(e.kind(), format!("`{}`: {e}", shown.display())))?;
        let name = name_in(&self.folder, at);
        if let Some((_, whole)) = self.part.as_ref().filter(|(part, _)| *part == name) {
            let mut bytes = Vec::new();
            file.take(whole.len() as u64 + 1).read_to_end(&mut bytes)?;
            return if whole.starts_with(&bytes) { Ok(()) } else { Err(changed(shown)) };
        }
        if self.files.get(&name) == Some(&file_digest(&mut file)?) {
            return Ok(());
        }
        Err(changed(shown))
    }

    /// The one rename that publishes the folder.
    fn rename(&mut self) -> io::Result<()> {
        step(Step::Publish, &self.place)?;
        let until = Instant::now() + PATIENCE;
        loop {
            plain(&self.place)?;
            if self.restoring {
                crate::place::outside(&resolved(&self.place)?, None)?;
            }
            let Err(e) = fs::rename(&self.folder, &self.place) else { return Ok(()) };
            if matches!(e.kind(), ErrorKind::DirectoryNotEmpty | ErrorKind::AlreadyExists) {
                return Err(taken());
            }
            if !may_pass(&e) || Instant::now() >= until {
                return Err(e);
            }
            step(Step::Retry, &self.place)?;
            std::thread::sleep(Duration::from_millis(50));
            admitted(&self.place, self.rules)?;
        }
    }

    fn publish(&mut self, decide: impl FnOnce() -> io::Result<()>) -> Result<(), NotOpen> {
        let place = self.place.clone();
        let renamed = self
            .sync()
            .and_then(|()| step(Step::Check, &place))
            .and_then(|()| admitted(&place, self.rules))
            .and_then(|()| match self.own()?.folder(&place) {
                Err(e) if e.kind() == ErrorKind::AlreadyExists => plain(&place).map(drop),
                made => made,
            })
            .and_then(|()| step(Step::Check, &self.folder))
            .and_then(|()| self.compare())
            .and_then(|()| decide())
            .and_then(|()| self.rename());
        if let Err(e) = self.fault.note(renamed) {
            if there(&self.folder).unwrap_or(false) {
                return Err(NotOpen::Refused(self.fail(said(&e))));
            }
            self.keep();
            if self.restoring {
                // Without the system's words, which name folders. The code of a full disk stays in front.
                return Err(NotOpen::Uncertain(told(&said(&e), |_| {
                    "Restore publication is uncertain. Check the destination before retrying.".into()
                })));
            }
            return Err(NotOpen::Uncertain(told(&said(&e), |why| {
                let (place, folder) = (place.display(), self.folder.display());
                format!(
                    "it is not certain that the session in `{place}` was made: {why}; look there and in `{folder}`, \
                     nothing was removed"
                )
            })));
        }
        // From here on nothing takes the session back.
        self.keep();
        barrier(place.parent().unwrap_or(&place)).map_err(|e| {
            if self.restoring {
                NotOpen::Published(told(&said(&e), |_| {
                    "The restore was published but folder durability is uncertain.".into()
                }))
            } else {
                made_but(&place, told(&said(&e), |why| format!("its durability is not certain: {why}")))
            }
        })
    }

    fn keep(&mut self) {
        if let Some(mut own) = self.own.take() {
            own.keep();
        }
    }
}

fn made_but(place: &Path, why: impl fmt::Display) -> NotOpen {
    NotOpen::Published(told(&why.to_string(), |why| {
        format!("the session in `{}` was made, but it is not open: {why}", place.display())
    }))
}

/// The name of `at` in `folder`, with `/`.
fn name_in(folder: &Path, at: &Path) -> String {
    let inner = at.strip_prefix(folder).unwrap_or(at);
    inner.iter().map(OsStr::to_string_lossy).collect::<Vec<_>>().join("/")
}

impl Fresh {
    /// Begins a new session for `place`, which must be missing or an empty folder, and which `rules` admits.
    pub fn start(place: &Path, rules: Rules) -> io::Result<Fresh> {
        static COUNTER: AtomicU64 = AtomicU64::new(1);
        let place = std::path::absolute(place)?;
        let (Some(name), Some(parent)) = (place.file_name(), place.parent()) else {
            return Err(io::Error::new(ErrorKind::InvalidInput, "a session needs a folder with a name"));
        };
        if building(name) {
            let why = format!("`{}` is a name of a folder that is being built", name.display());
            return Err(io::Error::new(ErrorKind::InvalidInput, why));
        }
        step(Step::Check, &place)?;
        admitted(&place, rules)?;
        if plain(&place)? && fs::read_dir(&place)?.next().is_some() {
            return Err(taken());
        }
        let mut own = Own::default();
        let mut begin = || {
            own.folders(parent)?;
            let folder = loop {
                let mut new = OsStr::new(".").to_owned();
                new.push(name);
                new.push(format!(".{}-{}.new", std::process::id(), COUNTER.fetch_add(1, Ordering::Relaxed)));
                let folder = parent.join(new);
                match own.folder(&folder) {
                    Err(e) if e.kind() == ErrorKind::AlreadyExists => continue,
                    made => made?,
                }
                break folder;
            };
            // What began above or below meanwhile sees this folder, or is seen here.
            step(Step::Check, &place)?;
            admitted(&place, rules)?;

            let mut beside = Vec::new();
            for entry in fs::read_dir(parent)? {
                let entry = entry?;
                if building(&entry.file_name()) && entry.path() != folder {
                    beside.push(entry.path());
                }
            }
            Ok((folder, beside))
        };
        let begun: io::Result<_> = begin();
        let (folder, beside) = match begun {
            Ok(begun) => begun,
            Err(e) => return Err(io::Error::new(kind(&e), own.fail(e))),
        };
        let state = State {
            rules,
            place,
            folder,
            journal: None,
            streams: BTreeMap::new(),
            restoring: false,
            own: Some(own),
            log: Vec::new(),
            files: BTreeMap::new(),
            part: None,
            cause: None,
            fault: Fault::default(),
        };
        let fresh = Fresh { state: Arc::new(Mutex::new(state)), beside };
        match fresh.file(LOCK, &[]) {
            Ok(()) => Ok(fresh),
            Err(e) => Err(io::Error::new(kind(&e), fresh.fail(e))),
        }
    }

    /// Other folders beside the place in which a creation has begun and not ended. It may still run, or it was left
    /// behind; nothing removes them.
    pub fn beside(&self) -> &[PathBuf] {
        &self.beside
    }

    /// The disk of the session while it is built: it writes only what it makes itself, and nobody else opens it.
    pub fn disk(&self) -> Box<dyn Disk> {
        Box::new(FreshDisk(self.state.clone()))
    }

    /// What stood in the way of the first change that failed, also after [`Fresh::publish`].
    pub fn fault(&self) -> Fault {
        lock(&self.state).fault.clone()
    }

    /// The folder in which the session is built, for its builder alone.
    pub fn path(&self) -> PathBuf {
        lock(&self.state).folder.clone()
    }

    /// Only a pristine builder can become a restore. Its ordinary writing
    /// capabilities are consumed by Backup::stage for the rest of its life.
    pub(crate) fn begin_restore(&self) -> io::Result<()> {
        use std::hash::{BuildHasher, RandomState};
        let mut state = lock(&self.state);
        if Arc::strong_count(&self.state) != 1
            || state.files.len() != 1
            || state.journal.is_some()
            || state.made()?.len() != 2
        {
            return Err(taken());
        }
        state.restoring = true;
        crate::place::outside(&resolved(&state.place)?, None)?;
        state.compare()?;
        state.file(RESTORING, &RandomState::new().hash_one(()).to_le_bytes())
    }

    pub(crate) fn piece(&self, name: &str, mut bytes: &[u8]) -> io::Result<()> {
        let mut state = lock(&self.state);
        let path = state.folder.join(name);
        if !state.streams.contains_key(name) {
            let file = state.own()?.create(&path)?;
            state.streams.insert(name.into(), (file, Sha256::new()));
        }
        let (file, hash) = state.streams.get_mut(name).unwrap();
        step(Step::Write, &path)?;
        while !bytes.is_empty() {
            let n = file.write(bytes)?;
            if n == 0 {
                return Err(ErrorKind::WriteZero.into());
            }
            hash.update(&bytes[..n]);
            bytes = &bytes[n..];
        }
        Ok(())
    }

    pub(crate) fn finish_restore(&self) -> io::Result<()> {
        let mut state = lock(&self.state);
        for (name, (file, _)) in &state.streams {
            step(Step::Sync, &state.folder.join(name))?;
            file.sync_all()?;
        }
        drop(state.close());
        state.compare()
    }

    /// Reads the session, or the copy in its folder `name`, while it is built: only its builder can.
    pub fn view(&self, name: &str) -> SessionDisk {
        SessionDisk::view(
            name.split('/').filter(|part| !part.is_empty()).fold(self.path(), |path, part| path.join(part)),
        )
    }

    /// Makes the session's journal and the folder of its objects, for [`crate::JournalStore::fresh`].
    pub(crate) fn journal(&self) -> io::Result<()> {
        self.folder("objects")?;
        let mut state = lock(&self.state);
        let at = state.folder.join(JOURNAL);
        let made = state.own()?.create(&at);
        state.journal = Some(state.fault.note(made)?);
        Ok(())
    }

    /// Makes the folder `name` in the session's.
    pub fn folder(&self, name: &str) -> io::Result<()> {
        let mut state = lock(&self.state);
        let at = at(&state.folder, name);
        let made = state.own()?.folder(&at);
        state.fault.note(made)
    }

    /// Makes the file `name` in the session's folder.
    pub fn file(&self, name: &str, bytes: &[u8]) -> io::Result<()> {
        let mut state = lock(&self.state);
        let made = state.file(name, bytes);
        state.fault.note(made)
    }

    /// Publishes the session: from here on it exists, unless this fails with [`NotOpen::Refused`]. Nothing may use the
    /// session's disk any more. `decide` has the last word right before the rename.
    pub fn publish(self, decide: impl FnOnce() -> io::Result<()>) -> Result<Built, NotOpen> {
        let mut state = lock(&self.state);
        if Arc::strong_count(&self.state) > 1 {
            return Err(NotOpen::Refused(state.fail("the new session is still in use")));
        }
        state.publish(decide)?;
        let (place, files) = (state.place.clone(), std::mem::take(&mut state.files));
        Ok(Built { place, files, rules: state.rules })
    }

    /// Takes the attempt back: `why`, and what stays.
    pub fn fail(self, why: impl fmt::Display) -> String {
        lock(&self.state).fail(why)
    }
}

impl Drop for Fresh {
    fn drop(&mut self) {
        lock(&self.state).fail("");
    }
}

/// A session that was published, by its place and the digest of each of its files as they were built.
pub struct Built {
    place: PathBuf,
    files: BTreeMap<String, String>,
    rules: Rules,
}

impl Built {
    /// The parent barrier inside publish succeeded. Never remove a marker
    /// replaced by a different builder or take back a published folder.
    pub(crate) fn finish_restore(mut self) -> Result<Self, NotOpen> {
        let path = self.place.join(RESTORING);
        let finish = || {
            let mut marker = crate::place::open(&path, self.rules.single)?;
            if self.files.get(RESTORING) != Some(&file_digest(&mut marker)?) {
                return Err(changed(&path));
            }
            drop(marker);
            fs::remove_file(&path)?;
            barrier(&self.place)
        };
        finish().map_err(|e| {
            NotOpen::Published(told(&said(&e), |_| {
                "The restore was published but its completion could not be confirmed.".into()
            }))
        })?;
        self.files.remove(RESTORING);
        Ok(self)
    }
    /// Opens the session as every other one, and refuses it when it is not what was built: another program may have
    /// opened it first, or put something into one of its folders. A new name beside the session's own files is no
    /// change of it. Nothing in it is changed.
    pub fn open(&self) -> Result<SessionDisk, NotOpen> {
        let not = |e: Error| self.not_open(format!("{}: {}", e.code, e.detail));
        let disk = SessionDisk::existing_with(&self.place, self.rules).map_err(not)?;
        self.compare().map_err(|e| self.not_open(e))?;
        Ok(disk)
    }

    fn compare(&self) -> io::Result<()> {
        for (name, digest) in self.files.iter().filter(|(name, _)| *name != LOCK) {
            let at = at(&self.place, name);
            if !entry(&at)?.is_some_and(|entry| entry.regular) || file_digest(&mut File::open(&at)?)? != *digest {
                return Err(io::Error::other(format!("another program changed `{name}`")));
            }
        }
        // What came into the folders of the session between the comparison and the rename moved with them.
        for folder in self.files.keys().filter_map(|name| Some(name.rsplit_once('/')?.0)).collect::<BTreeSet<_>>() {
            for found in fs::read_dir(at(&self.place, folder))? {
                let name = name_in(&self.place, &found?.path());
                let inner = format!("{name}/");
                if !self.files.contains_key(&name) && !self.files.keys().any(|made| made.starts_with(&inner)) {
                    return Err(io::Error::other(format!("another program made `{name}`")));
                }
            }
        }
        Ok(())
    }

    /// The session stands, and `why` it is not open.
    pub fn not_open(&self, why: impl fmt::Display) -> NotOpen {
        made_but(&self.place, why)
    }
}

struct FreshDisk(Arc<Mutex<State>>);

impl FreshDisk {
    fn write(&self, write: impl FnOnce(&mut State) -> io::Result<()>) -> io::Result<()> {
        let mut state = lock(&self.0);
        // After a write that failed the attempt only goes back.
        if let Some((kind, cause)) = &state.cause {
            return Err(io::Error::new(*kind, cause.clone()));
        }
        let written = write(&mut state);
        let written = state.fault.note(written);
        if let Err(e) = &written {
            state.cause = Some((e.kind(), e.to_string()));
        }
        written
    }
}

impl Disk for FreshDisk {
    fn read(&mut self, name: &str) -> io::Result<Option<Vec<u8>>> {
        let mut state = lock(&self.0);
        let at = at(&state.folder, name);
        if state.own()?.made.iter().any(|(made, _)| *made == at) {
            return fs::read(&at).map(Some);
        }
        match there(&at)? {
            true => Err(io::Error::new(ErrorKind::AlreadyExists, format!("another program made `{name}`"))),
            false => Ok(None),
        }
    }

    fn append(&mut self, name: &str, bytes: &[u8]) -> io::Result<()> {
        self.write(|state| {
            let at = at(&state.folder, name);
            let journal = state.journal.as_mut().filter(|_| name == JOURNAL).ok_or(ErrorKind::Unsupported)?;
            let written = step(Step::Write, &at).and_then(|()| journal.write_all(bytes));
            if written.is_err() {
                state.part = Some((name.to_owned(), [&state.log, bytes].concat()));
            } else {
                state.log.extend_from_slice(bytes);
            }
            written
        })
    }

    fn create(&mut self, name: &str, bytes: &[u8]) -> io::Result<()> {
        self.write(|state| state.file(name, bytes))
    }

    fn truncate(&mut self, _: &str, _: u64) -> io::Result<()> {
        self.write(|_| Err(io::Error::new(ErrorKind::PermissionDenied, "a new session's journal is never cut")))
    }

    /// Every other file was synced when it was made, and the folders are synced before the session is published.
    fn sync(&mut self, name: &str) -> io::Result<()> {
        self.write(|state| match &state.journal {
            Some(journal) if name == JOURNAL => {
                step(Step::Sync, &state.folder.join(JOURNAL))?;
                journal.sync_all()
            }
            _ => Ok(()),
        })
    }

    fn lock(&mut self) -> io::Result<()> {
        Ok(())
    }
}
