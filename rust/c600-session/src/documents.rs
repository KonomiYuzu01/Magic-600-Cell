//! The host's document service over the session store (LP4-14; ADR-D01.79 to .84 as revision 6's R-2 and R-3 amend
//! them; draft): [`DocumentStore`] answers the command layer's document and log rows ([`c600_command::Documents`]).
//!
//! - The live session is the first document, [`SESSION_DOCUMENT`]: always open, never closed, and saved as a log at
//!   `app.exit` without a prompt, with every open document's contents (ADR-D01.79).
//! - [`session_log`] converts the session's move history into a [`Log`] through `c600-log` (whose manifest keeps no
//!   path to `c600-run`): each commit with its legal witness, each undo and redo as a cursor move, each record,
//!   protection, policy and workspace completion as a workspace node, each layout-history step as a layout step.
//! - Opening, saving, compiling and checking change no live state: the service holds documents and files, never the
//!   layer's state. A compile result is bound to the SHA-256 of the bytes it compiled, and a log binds a state only
//!   when its compile passed (revision 6, R-2).
//! - `file.log.check` records its result by the file and the SHA-256 of the bytes it read; `file.log.import`'s plan
//!   comes only from a passed check of the file's current bytes (ADR-D01.82). The service keeps the current
//!   preferences: an import records the log's preferences and never applies them (ADR-D01.80).
//! - One store serves the layer, its job thread and the host's editor ([`SharedDocuments`]). It reaches the documents only
//!   in the folders the solver opened ([`Folders`]); the live session's log and the recovery checkpoints lie in the
//!   session's own files, outside every such folder ([`DocumentStore::set_session_files`]; K2 P3).
//! - A place, which is a folder and a name in it as the file system compares names, has one owner in the whole program
//!   ([`Places`]; K2 P3). A document has its file as long as it is open. A save, a Save As and an export have their
//!   destination from their first step, for an export the admission of its row ([`Documents::reserve`]), until their outcome
//!   was told: what they write is read and converted in between, never before. A second one is refused, or, when it opens a
//!   file that is open, gets the document that has it. The session's own log is written by the session's own save and exit
//!   alone. So no operation of this program overwrites a file that a document, a save, an export or a session's log has, and
//!   no text is lost by a close, a resume or a late thread. Another program can swap a folder while a file is written in
//!   it, where the system lets it: the folder is held and looked at before and after, and a write that went into a folder
//!   that was moved is reported as that and never as saved.
//! - Every opening of a document has a number that no other one gets, and so has every text of it. Saves of one document
//!   run one after the other, and what came of a save is recorded only for the opening that it began with. A document is
//!   clean when its file is known to hold its text: never while a save of it is under way, and after one that failed only
//!   when the file still holds what it was known to hold before.
//! - An exit writes the session's own log, with the unsaved documents, beside the log that the solver chose. The next
//!   opening of the session brings these drafts back as unsaved documents ([`SharedDocuments::restore`]). Nothing is written
//!   over that log before, and a log or a draft that does not read is kept in a file beside it.
//! - The unsaved documents do not wait for an exit: where the solve has its own folder, [`keeper`] writes what an exit keeps of
//!   them while the program runs, by the same one rename ([`generation`]). The log itself is still the exit's.
//! - What is told as saved has its name in a folder that was synced after that, and its place is free by then
//!   ([`Files::write_at`]). An export is told as done at that moment ([`JobEnd`]), and not when its thread has ended. That
//!   its folder was moved meanwhile is a second statement, which can come later ([`DocumentStore::moved`]).
//! - A Save As and an export write over a file that is there, as their rows say. A caller that asks the solver first has them
//!   refused instead ([`SharedDocuments::agreed`]), and with them an export that leaves the solve's closed locks behind.
//! - A solve that no log can say is whole in its journal all the same. Where that is kept, a save and an exit go on
//!   without a log and say why there is none ([`NoLog`]).
//! - Files get their names one after the other in one folder, whatever name leads to it, and independently in others. No
//!   operation waits for a folder or document without a limit. File operations run outside the document lock.
//!
//! Not built: a partial undo and a rollback step convert as what the journal holds, a commit of the retained word and cursor
//! moves, not as the log's `partial_undo` form; MPUlt check and export need the host's native profile
//! ([`DocumentStore::set_native_profile`]), and the check of a log that has steps with Jumble on the session's pinned menu
//! ([`DocumentStore::set_jumble_engine`]). No import takes over a way that leads through Jumble.

pub mod backup;
pub(crate) mod generation;
mod jumble;
pub mod keeper;
mod lines;
mod links;
mod parts;
mod passing;
mod pictures;
mod scripts;
mod shelves;
mod summary;
mod travel;

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::io::{self, Read};
use std::path::{Component, Path, PathBuf, Prefix};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, OnceLock, PoisonError, Weak};
use std::time::{Duration, Instant};

use c600_command::assistance::Import;
use c600_command::customisation::{KeysInForce, OVERLAY_PREFIX};
use c600_command::documents::{
    joined, Along, CheckedFile, DocumentKind, Documents, ImportPlan, JobEnd, LeftOut, LogFormat, MacroExport,
    MacroImportPlan, MacroSnap, Made, Opened, Reserved, BRANCH_PATH_UNPROVED, SCRIPT_SUFFIX, SESSION_DOCUMENT,
};
use c600_command::layer::branches::OPEN as LINE_OPEN_ROW;
use c600_command::layer::kept::Boxed;
use c600_command::layer::marks::SAVE_ROW as MARK_ROW;
use c600_command::layer::plan;
use c600_command::layer::solve_record::SOLVE_NOTE_ROW;
use c600_command::{
    class_before, code as layer_code, Certificate, Error, History, JumbleEngine, Note, Origin, RecordWrite,
    StepHistory, Table, Transaction, TransactionKind, UndoClass, DESK_REDO_ROW, DESK_UNDO_ROW, PARTIAL_UNDO_ROW,
};
use c600_digest::{hex, sha256_hex, Sha256};
use c600_editor::notebook;
use c600_kernel::json::{self, Value};
use c600_kernel::{Kernel, Snapshot, Step};
use c600_log::c600::{self, Compression};
use c600_log::mpult::{self, NativeProfile};
use c600_log::{
    compile_with, recipe_value, Commit, Compiled, Cursor, CursorAction, DocumentIdentity, Interchange, LayoutAction,
    LayoutEntry, LayoutStep, Log, MoveAction, MoveEntry, OpenDocument, Problem, Saved, Start, WorkspaceStep,
};

use self::passing::Passing;
pub use self::scripts::Modules;
use crate::admission::holds_session;
use crate::command_store::HistoryReader;
use crate::place;
use crate::types::code;

#[doc(hidden)]
pub use crate::place::{on_durable_step, on_hard_link, on_sync_directory};
pub use c600_editor::notebook::MAX_PICTURE_BYTES;
pub use links::Version;
pub use pictures::{NewPicture, PictureCell, PictureState};

/// The log file's extension with its dot (`c600_log::EXTENSION`).
const LOG_SUFFIX: &str = ".c600log";
/// 0.4's proof log, raw or in a gzip member (`c600_log::c600::EXTENSION`).
const C600_SUFFIXES: [&str; 2] = [".c600.json.gz", ".c600.json"];
/// An MPUlt log (`c600_log::mpult::EXTENSION`).
const MPULT_SUFFIX: &str = ".log";
/// A commit's origin in the log: made by the import row, by a script, or by the solver's hand otherwise (draft).
const IMPORT_ORIGIN: &str = "import";
const SCRIPT_ORIGIN: &str = "script";
const HAND_ORIGIN: &str = "hand";

fn text(value: &str) -> Value {
    Value::String(value.to_owned())
}

fn from_problem(problem: Problem) -> Error {
    Error::new(problem.code, format!("{}: {}", problem.at, problem.message))
}

fn problems_json(problems: &[Problem]) -> Value {
    Value::Array(
        problems
            .iter()
            .map(|p| {
                json::object([
                    ("code", text(p.code)),
                    ("gate", text(p.gate.name())),
                    ("at", text(&p.at)),
                    ("message", text(&p.message)),
                ])
            })
            .collect(),
    )
}

// ----- the points of an operation, for tests -----

/// A point that an operation on a file passes, where a test can stop it and let another one go on (K2 P3).
#[doc(hidden)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Point {
    /// Another operation has the turn that it needs.
    Waits,
    /// It has the place of its file.
    Placed,
    /// It has what it writes, or what it read.
    Taken,
    /// One more picture of the notebook that it saves has its name.
    Pictured,
    /// It is about to give its file the name, as the only one that names a file in that folder.
    Names,
    /// Its file has the name, and it is about to sync the folder. The answer `false` makes that fail.
    Syncs,
    /// Its file has the name, its place is free, and the publisher has been notified.
    Named,
    /// Its job's outcome was told.
    Told,
    /// It is about to look at the folder once more.
    Checks,
}

#[cfg(any(debug_assertions, feature = "test-hooks"))]
type Passes = Box<dyn Fn(Point) -> bool>;

#[cfg(any(debug_assertions, feature = "test-hooks"))]
thread_local! {
    static PASSES: std::cell::RefCell<Option<Passes>> = const { std::cell::RefCell::new(None) };
}

/// Test hook: every operation that runs on this thread calls `passes` at each of its points. At [`Point::Waits`] nothing is
/// waited for: the answer says whether to look again, or that the time is over.
#[cfg(any(debug_assertions, feature = "test-hooks"))]
#[doc(hidden)]
pub fn on_points(passes: Option<Passes>) {
    PASSES.set(passes);
}

/// Passes `point`; `None` where no test looks.
fn pass(point: Point) -> Option<bool> {
    #[cfg(any(debug_assertions, feature = "test-hooks"))]
    return PASSES.with_borrow(|passes| passes.as_ref().map(|passes| passes(point)));
    #[cfg(not(any(debug_assertions, feature = "test-hooks")))]
    {
        let _ = point;
        None
    }
}

// ----- one at a time -----

/// How long an operation waits for another one that has what it needs. Nothing waits without a limit, an exit least of all;
/// whoever waited so long is refused as busy and changes nothing. Only a thread of its own that the window asks for a
/// picture's cell looks again ([`after_saves`]).
const PATIENCE: Duration = c600_command::documents::TURN_LIMIT;

/// Things that are had by one operation at a time: documents, while they are saved, or folders, while a file in them gets
/// its name. Nothing is locked meanwhile: the queue only says what is taken.
struct Queue<T> {
    taken: Mutex<(u64, Vec<(u64, T)>)>,
    left: Condvar,
    /// How many wait now.
    awaited: AtomicUsize,
}

/// The turn that an operation has in a [`Queue`], until it is dropped.
struct Turn<'a, T> {
    queue: &'a Queue<T>,
    number: u64,
}

impl<T> Queue<T> {
    const fn new() -> Queue<T> {
        Queue { taken: Mutex::new((0, Vec::new())), left: Condvar::new(), awaited: AtomicUsize::new(0) }
    }

    /// Whether an operation waits here. Work that can be done later gives its turn up then ([`keeper`]).
    fn is_awaited(&self) -> bool {
        self.awaited.load(Ordering::SeqCst) > 0
    }

    fn taken(&self) -> MutexGuard<'_, (u64, Vec<(u64, T)>)> {
        self.taken.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Takes `item` once nothing is taken that is, or may be, the `same`; `None` when that lasts longer than `patience`.
    fn enter(&self, item: T, same: impl Fn(&T, &T) -> bool, patience: Duration) -> Option<Turn<'_, T>> {
        struct Waits<'a>(&'a AtomicUsize);
        impl Drop for Waits<'_> {
            fn drop(&mut self) {
                self.0.fetch_sub(1, Ordering::SeqCst);
            }
        }
        let mut waits = None;
        let end = Instant::now() + patience;
        let mut taken = self.taken();
        while taken.1.iter().any(|(_, one)| same(one, &item)) {
            drop(taken);
            if patience.is_zero() {
                return None;
            }
            waits.get_or_insert_with(|| {
                self.awaited.fetch_add(1, Ordering::SeqCst);
                Waits(&self.awaited)
            });
            let test = pass(Point::Waits);
            let again = match test {
                Some(again) => again,
                None => {
                    let left = end.saturating_duration_since(Instant::now());
                    let busy = |now: &mut (u64, Vec<(u64, T)>)| now.1.iter().any(|(_, one)| same(one, &item));
                    let waited = self.left.wait_timeout_while(self.taken(), left, busy);
                    !waited.unwrap_or_else(PoisonError::into_inner).1.timed_out()
                }
            };
            if !again {
                return None;
            }
            taken = self.taken();
        }
        taken.0 += 1;
        let number = taken.0;
        taken.1.push((number, item));
        Some(Turn { queue: self, number })
    }
}

impl<T> Default for Queue<T> {
    fn default() -> Queue<T> {
        Queue::new()
    }
}

impl<T> Drop for Turn<'_, T> {
    fn drop(&mut self) {
        self.queue.taken().1.retain(|(number, _)| *number != self.number);
        self.queue.left.notify_all();
    }
}

/// The folders in which a file gets its name now, in the whole program.
static NAMING: Queue<Root> = Queue::new();

// ----- the files -----

/// Where documents are read and written: a write is whole or absent. A call may take long, so none is made while the
/// documents are held ([`SharedDocuments`]).
pub trait Files: Send + Sync {
    fn read(&self, file: &str) -> Result<Vec<u8>, Error>;
    /// Creates a whole file only if the held name is unused, or has a beginning of these very bytes, as a stop leaves one on
    /// a drive without hard links ([`place::take_name`]): that one is ended. An unreadable entry is an error.
    fn create(&self, place: &Place, bytes: &[u8]) -> Result<bool, Error> {
        self.reached(&place.name)?;
        place.folder()?.create(place, bytes).map_err(|e| unwritten(&place.name, e))
    }

    /// A missing parent is the only reason to return None. A failed lookup is an error.
    fn existing(&self, file: &str) -> Result<Option<FilePlace>, Error> {
        self.place(file, false).map(Some)
    }

    /// Whether something has the name `file`, by the same rule.
    fn exists(&self, file: &str) -> Result<bool, Error>;

    /// `file` as the file system has it: with the letters' case of what exists of it, where names are compared without it
    /// ([`c600_platform::compared_name`]). A file answers to that name alone. Whatever is not there, and a name that leads
    /// elsewhere, is given back as it is.
    fn spelled(&self, file: &str) -> String {
        file.to_owned()
    }

    /// Takes the file at `place` away that [`Files::create`] made for an operation that failed since, while it has the bytes
    /// with the digest `sha256`, and so is no other one.
    fn discard(&self, place: &Place, sha256: &str) -> Result<(), Error> {
        self.reached(&place.name)?;
        place.folder()?.discard(place, sha256).map_err(|e| unwritten(&place.name, e))
    }

    /// The place `file` names, the same for every name that leads there. Its folder is held until the place is dropped, and
    /// `make`, for a write, makes the folders on the way there.
    fn place(&self, file: &str, _make: bool) -> Result<FilePlace, Error> {
        Ok(FilePlace { folder: None, name: file.to_owned() })
    }

    /// Whether `file` can be reached still, asked before each access to a place that was given earlier.
    fn reached(&self, _file: &str) -> Result<(), Error> {
        Ok(())
    }

    /// The whole path of `file` on this machine, for files that can be reached again by it ([`Files::reopen`]). The file
    /// system is not asked.
    fn whole_path(&self, _file: &str) -> Option<String> {
        None
    }

    /// Opens the folder of the file at `path`, which [`Files::whole_path`] gave, and answers the file's name in it.
    fn reopen(&self, path: &str) -> Result<String, Error> {
        Err(Error::new(layer_code::NOT_GRANTED, format!("the folder of `{path}` is not open")))
    }

    /// The folders that the files' names begin with, each with its whole path, the open ones first: for files whose folders
    /// keep their names over a restart ([`Files::know`]). The file system is not asked.
    fn folders(&self) -> Vec<(String, String)> {
        Vec::new()
    }

    /// Takes the names that [`Files::folders`] gave at an earlier opening of the session. No folder is opened for that.
    fn know(&self, _folders: &BTreeMap<String, String>) {}

    /// Reads `file` when it has at most `max` bytes.
    fn read_most(&self, file: &str, max: usize) -> Result<Vec<u8>, Error> {
        let place = self.place(file, false)?;
        if let Some(folder) = place.folder {
            return folder.read_bounded(file, &place.name, max);
        }
        let bytes = self.read(file)?;
        (bytes.len() <= max).then_some(bytes).ok_or_else(|| too_large(file, max))
    }

    /// Reads the file at `place`, which [`Files::place`] gave for `file`, when it is no larger than one of its kind can be
    /// ([`most`]).
    fn read_at(&self, file: &str, place: &FilePlace) -> Result<Vec<u8>, Error> {
        self.reached(file)?;
        match &place.folder {
            Some(folder) => folder.read_bounded(file, &place.name, most(file)),
            None => self.read(file),
        }
    }

    /// The digest of the file at `place`, which is read piece by piece and can have any size.
    fn digest_at(&self, file: &str, place: &FilePlace) -> Result<String, Error> {
        self.reached(file)?;
        match &place.folder {
            Some(folder) => folder.digest(&place.name).map_err(|e| unread(file, e)),
            None => self.read(file).map(|bytes| sha256_hex(&bytes)),
        }
    }

    /// Writes the file whole, in this order: it gets its name, its folder is synced, its place is given back, and
    /// `published` is called. So the name of what is told as saved is there to stay, and its file is free. Only the look at
    /// the folder after that can fail still.
    fn write_at(&self, place: Place, bytes: &[u8], published: &mut dyn FnMut()) -> Result<(), Error> {
        self.reached(&place.name)?;
        let folder = place.folder()?.clone();
        let name = place.name.clone();
        let mut named = false;
        let written = folder.whole(&place, bytes, |new, path| {
            std::fs::rename(new, path)?;
            named = true;
            place::durable_step("rename", path);
            folder.sync_readback(&place, bytes)
        });
        written.map_err(|e| match named {
            true => Error::new(
                code::DISK_FULL,
                format!(
                    "`{name}` is there with its new contents, but its folder was not synced, so it may not last: {e}"
                ),
            ),
            false => unwritten(&name, e),
        })?;
        drop(place);
        published();
        pass(Point::Named);
        pass(Point::Checks);
        folder.check().map_err(|e| {
            Error::new(code::DISK_FULL, format!("`{name}` was written to a folder that has been moved: {e}"))
        })
    }
}

/// Files in memory. Clones share them, so a test keeps a handle after the service took one.
#[derive(Clone, Debug, Default)]
pub struct MemFiles(Arc<Mutex<BTreeMap<String, Vec<u8>>>>);

impl MemFiles {
    pub fn new() -> MemFiles {
        MemFiles::default()
    }

    fn files(&self) -> MutexGuard<'_, BTreeMap<String, Vec<u8>>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The bytes of `file`, if it exists.
    pub fn get(&self, file: &str) -> Option<Vec<u8>> {
        self.files().get(file).cloned()
    }

    /// Puts `bytes` at `file`, as a file another program wrote.
    pub fn put(&self, file: &str, bytes: &[u8]) {
        self.files().insert(file.to_owned(), bytes.to_vec());
    }
}

impl Files for MemFiles {
    fn read(&self, file: &str) -> Result<Vec<u8>, Error> {
        self.get(file).ok_or_else(|| Error::new(layer_code::ARGUMENT_FORM, format!("no file `{file}`")))
    }

    fn write_at(&self, place: Place, bytes: &[u8], published: &mut dyn FnMut()) -> Result<(), Error> {
        pass(Point::Names);
        self.put(&place.name, bytes);
        drop(place);
        published();
        pass(Point::Named);
        Ok(())
    }

    fn create(&self, place: &Place, bytes: &[u8]) -> Result<bool, Error> {
        let mut files = self.files();
        let free = files.get(&place.name).is_none_or(|had| begins(had, bytes));
        if free {
            files.insert(place.name.clone(), bytes.to_vec());
        }
        Ok(free)
    }

    fn exists(&self, file: &str) -> Result<bool, Error> {
        Ok(self.get(file).is_some())
    }

    fn discard(&self, place: &Place, sha256: &str) -> Result<(), Error> {
        let mut files = self.files();
        if files.get(&place.name).is_some_and(|bytes| sha256_hex(bytes) == sha256) {
            files.remove(&place.name);
        }
        Ok(())
    }
}

/// Whether a file with the bytes `had` is a beginning of one with `bytes`, and not all of it.
fn begins(had: &[u8], bytes: &[u8]) -> bool {
    had.len() < bytes.len() && bytes.starts_with(had)
}

fn unread(file: &str, error: io::Error) -> Error {
    Error::new(layer_code::ARGUMENT_FORM, format!("`{file}` does not read: {error}"))
}

fn too_large(file: &str, max: usize) -> Error {
    let size = match max {
        _ if max % (1 << 20) == 0 => format!("{} MB", max >> 20),
        _ if max % (1 << 10) == 0 => format!("{} KB", max >> 10),
        _ => format!("{max} bytes"),
    };
    let why = format!("`{file}` is too large: such a file can have up to {size}");
    Error::new(crate::persist::codes::SIZE, why)
}

fn unwritten(file: &str, error: io::Error) -> Error {
    let code = if error.kind() == io::ErrorKind::WouldBlock { layer_code::LANE_FULL } else { code::DISK_FULL };
    Error::new(code, format!("`{file}` was not written: {error}"))
}

/// What tells a folder from another one at its path: the file system's identity of it where the platform layer gives one,
/// and the time it was made elsewhere.
type Mark = (Option<(u64, u64)>, Option<i128>);

/// A folder that was opened, held open: its real path and its mark. On Windows it keeps its name while it is held;
/// elsewhere another folder can take the name, and [`Root::check`] refuses that one
/// ([`c600_platform::hold_directory`]).
#[derive(Clone)]
struct Root {
    path: PathBuf,
    mark: Mark,
    _held: Arc<std::fs::File>,
}

impl Root {
    /// The folder at `path`, a real path. A link or a file there is refused.
    fn at(path: PathBuf) -> io::Result<Root> {
        let mark = Root::mark(&path)?;
        let root = Root { _held: Arc::new(c600_platform::hold_directory(&path)?), path, mark };
        // The folder may have changed before it was held.
        root.check()?;
        Ok(root)
    }

    fn mark(path: &Path) -> io::Result<Mark> {
        let plain = std::fs::canonicalize(path)? == path;
        let entry = c600_platform::legacy::entry_metadata(path)?;
        if !plain || !entry.directory {
            return Err(io::Error::new(io::ErrorKind::NotADirectory, "it is no plain folder"));
        }
        Ok((entry.id, entry.created))
    }

    fn check(&self) -> io::Result<()> {
        match Root::mark(&self.path) {
            Ok(mark) if mark == self.mark => Ok(()),
            Err(e) if e.kind() != io::ErrorKind::NotADirectory => Err(e),
            _ => Err(io::Error::other("its folder is not the one that was opened")),
        }
    }

    /// Whether the two are one folder; `None` when that cannot be told.
    ///
    /// Its limits: std gives a folder no lasting number on Windows, so that a folder there is its real path, which it keeps
    /// while it is held, with the time it was made. A folder on a local disk has one real path. A folder on a network has one
    /// for each name of its server and its share, so that two of them with one time may be one folder. Whoever cannot tell
    /// refuses, and gives no one the other's document.
    fn same(&self, other: &Root) -> Option<bool> {
        let local = |root: &Root| match root.path.components().next() {
            Some(Component::Prefix(prefix)) => matches!(prefix.kind(), Prefix::VerbatimDisk(_)),
            _ => false,
        };
        if self.mark != other.mark {
            Some(false)
        } else if self.path == other.path || self.mark.0.is_some() {
            Some(true)
        } else {
            (local(self) && local(other)).then_some(false)
        }
    }

    /// The path of `name` in the folder, once the folder is seen to be there still and what has the name, if anything, to be
    /// an entry of that name and no link.
    fn file(&self, name: &str) -> io::Result<PathBuf> {
        self.check()?;
        let path = self.path.join(name);
        match std::fs::symlink_metadata(&path) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(path),
            Err(e) => Err(e),
            Ok(_) if std::fs::canonicalize(&path)? == path => Ok(path),
            Ok(_) => Err(io::Error::other("its name leads to another file")),
        }
    }

    fn read(&self, name: &str) -> io::Result<Vec<u8>> {
        let bytes = std::fs::read(self.file(name)?)?;
        // The folder may have changed while the file was read.
        self.file(name)?;
        Ok(bytes)
    }

    /// Reads the file `name`, which the documents call `file`, when it has at most `max` bytes. A larger one is refused before
    /// any of it is read.
    fn read_bounded(&self, file: &str, name: &str, max: usize) -> Result<Vec<u8>, Error> {
        let (u, big) = (|e| unread(file, e), || too_large(file, max));
        let f = std::fs::File::open(self.file(name).map_err(u)?).map_err(u)?;
        (f.metadata().map_err(u)?.len() <= max as u64).then_some(()).ok_or_else(big)?;
        let mut b = Vec::new();
        f.take((max + 1) as u64).read_to_end(&mut b).map_err(u)?;
        self.file(name).map_err(u)?;
        (b.len() <= max).then_some(b).ok_or_else(big)
    }

    fn digest(&self, name: &str) -> io::Result<String> {
        let mut file = std::fs::File::open(self.file(name)?)?;
        let (mut hash, mut piece) = (Sha256::new(), vec![0; 64 << 10]);
        loop {
            match file.read(&mut piece) {
                Ok(0) => break,
                Ok(n) => hash.update(&piece[..n]),
                Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                Err(e) => return Err(e),
            }
        }
        // The folder may have changed while the file was read.
        self.file(name)?;
        Ok(hex(&hash.finish()))
    }

    /// Sync a fresh temporary file, then publish it under the folder's bounded naming turn.
    fn whole(
        &self,
        place: &Place,
        bytes: &[u8],
        publish: impl FnOnce(&Path, &Path) -> io::Result<()>,
    ) -> io::Result<()> {
        let name = &place.at.name;
        self.file(name)?;
        place::whole(&self.path, bytes, |new| place.naming(|| publish(new, &self.file(name)?)))
    }

    /// Makes the names in the folder last, where the file system can be asked for it. A network share cannot: the file
    /// itself is synced there, and that is all that a save has to go by.
    fn sync(&self) -> io::Result<()> {
        self.sync_confirmed().map(drop)
    }
    fn sync_confirmed(&self) -> io::Result<bool> {
        (pass(Point::Syncs) != Some(false))
            .then(|| place::sync_dir(&self.path, true))
            .unwrap_or_else(|| Err(io::Error::other("a test's folder does not sync")))
    }
    /// Syncs the folder after `place`, a file in it, got its name. Where the folder cannot confirm that, the file is read
    /// back whole, and the call that holds the place says so ([`Notice`]).
    fn sync_readback(&self, place: &Place, bytes: &[u8]) -> io::Result<()> {
        if !self.sync_confirmed()? {
            (self.read(&place.at.name)? == bytes).then_some(()).ok_or_else(|| io::Error::other("readback mismatch"))?;
            place.notice.set();
        }
        Ok(())
    }

    /// Writes `bytes` at `name` when nothing has it, and syncs the folder's entry then ([`Files::create`]).
    fn create(&self, place: &Place, bytes: &[u8]) -> io::Result<bool> {
        let path = self.file(&place.at.name)?;
        // Something that does not read, such as a folder, is no beginning of the file and no earlier checkpoint.
        let begun = |path: &Path| {
            let mut had = Vec::new();
            std::fs::File::open(path)?.take(bytes.len() as u64).read_to_end(&mut had).map(|_| begins(&had, bytes))
        };
        let there = match std::fs::symlink_metadata(&path) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => false,
            Err(e) => return Err(e),
            Ok(_) if begun(&path)? => true,
            Ok(_) => return Ok(false),
        };
        let written = self.whole(place, bytes, |new, path| {
            if there {
                begun(path)?.then_some(()).ok_or(io::ErrorKind::AlreadyExists)?;
                std::fs::rename(new, path)?;
                place::durable_step("create", path);
                return self.sync_readback(place, bytes).and_then(|()| self.check());
            }
            place::take_name(new, path, bytes)?;
            place::durable_step("create", path);
            self.sync_readback(place, bytes).and_then(|()| self.check()).inspect_err(|_| {
                // In another folder the name is another file's.
                if self.check().is_ok() {
                    let _ = std::fs::remove_file(path);
                }
            })
        });
        match written {
            // A file came to be there meanwhile.
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => Ok(false),
            written => written.map(|()| true),
        }
    }

    /// Removes the file at `place` while it has the bytes with the digest `sha256` ([`Files::discard`]).
    fn discard(&self, place: &Place, sha256: &str) -> io::Result<()> {
        place.naming(|| {
            let path = self.file(&place.at.name)?;
            if sha256_hex(&self.read(&place.at.name)?) == sha256 {
                place::remove_file(&path)?;
                place::durable_step("discard", &path);
            }
            Ok(())
        })?;
        self.sync()
    }
}

/// Where a file is, whatever name led there: its folder, held open, and its name in it (K2 P3).
#[derive(Clone)]
pub struct FilePlace {
    /// `None` for files that lie in no folder, as those in memory: their name is the place.
    folder: Option<Root>,
    name: String,
}

impl FilePlace {
    /// Whether the two are one file; `None` when that cannot be told.
    fn same(&self, other: &FilePlace) -> Option<bool> {
        let (Some(folder), Some(others)) = (&self.folder, &other.folder) else {
            return Some(self.folder.is_none() && other.folder.is_none() && self.name == other.name);
        };
        if c600_platform::compared_name(&self.name) != c600_platform::compared_name(&other.name) {
            return Some(false);
        }
        match folder.same(others)? {
            true => (self.name == other.name).then_some(true),
            false => Some(false),
        }
    }
}

/// The places that documents, their opens and saves, exports and sessions' logs have, in one table of the whole program
/// (K2 P3): no two have one place. Whoever takes a place holds its entry, and the entry goes with its last holder: with a
/// document that is closed or gets another file, and with an operation that has told its outcome. The end of a session does
/// not take it from a thread that may still write; a stop does, since the export that it stops writes nothing any more.
/// Clones are one table.
#[derive(Clone, Default)]
pub struct Places(Arc<Mutex<Vec<Weak<FilePlace>>>>);

/// Whether a folder that one call wrote in could not confirm it. The call makes it, hands it to its writes and tells it in
/// its answer, so that no other call takes it or clears it.
#[derive(Clone, Default)]
struct Notice(Arc<AtomicBool>);

impl Notice {
    fn set(&self) {
        self.0.store(true, Ordering::Release);
    }

    fn told(&self) -> Option<(&'static str, Value)> {
        self.0.load(Ordering::Acquire).then(|| ("unconfirmed", text(place::UNCONFIRMED_BARRIER)))
    }
}

impl Places {
    /// Reserve a new file, skipping a candidate only when its place is already held.
    pub fn acquire(&self, files: &dyn Files, name: &str) -> Result<Option<Place>, Error> {
        Ok(self.take(files.place(name, true)?).map(|at| Place { name: name.to_owned(), at, notice: Notice::default() }))
    }

    /// Takes `place`, unless something has it or may have it.
    fn take(&self, place: FilePlace) -> Option<Arc<FilePlace>> {
        let mut inner = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        inner.retain(|held| held.strong_count() > 0);
        let free = |held: &Weak<FilePlace>| held.upgrade().is_none_or(|held| held.same(&place) == Some(false));
        if !inner.iter().all(free) {
            return None;
        }
        let place = Arc::new(place);
        inner.push(Arc::downgrade(&place));
        Some(place)
    }
}

/// Files under a root folder of the file system. A name is the parts of a relative path with one `/` between two of them,
/// none of them `.` or `..`, spelled as the file system spells it, so that a file has one name; a name whose folder or file
/// is a link is refused, so that no name leaves the root. The root is the folder that was opened: when another one has its name, nothing is read or written. The folder that
/// a file is in is held while the file is read or written, and is looked at before and after. What is written goes to a new
/// file beside the target first, is synced, and only then takes the target's name.
pub struct FsFiles {
    /// The folder that the root is made in at the first write, with the root's path there.
    inside: Option<(Root, PathBuf)>,
    root: OnceLock<Root>,
}

impl FsFiles {
    /// The files of the folder `root`.
    pub fn new(root: &Path) -> io::Result<FsFiles> {
        Ok(FsFiles::of(Root::at(std::fs::canonicalize(root)?)?))
    }

    fn of(root: Root) -> FsFiles {
        FsFiles { inside: None, root: OnceLock::from(root) }
    }

    /// The files of the plain folder `name` in `folder`, which the first write makes when it is not there. A link or a
    /// file of that name is refused.
    pub fn inside(folder: &Path, name: &str) -> io::Result<FsFiles> {
        let folder = Root::at(std::fs::canonicalize(folder)?)?;
        let path = folder.path.join(name);
        let files = FsFiles { inside: Some((folder, path)), root: OnceLock::new() };
        files.root(false)?;
        Ok(files)
    }

    /// The root, checked; `None` while it is not there, and `make` makes it.
    fn root(&self, make: bool) -> io::Result<Option<Root>> {
        if let (None, Some((folder, path))) = (self.root.get(), &self.inside) {
            folder.check()?;
            if make {
                match std::fs::create_dir(path) {
                    Err(e) if e.kind() != io::ErrorKind::AlreadyExists => return Err(e),
                    _ => {}
                }
            }
            match Root::at(path.clone()) {
                Err(e) if e.kind() == io::ErrorKind::NotFound && !make => return Ok(None),
                root => _ = self.root.set(root?),
            }
        }
        let root = self.root.get().cloned();
        root.iter().try_for_each(Root::check)?;
        Ok(root)
    }

    /// The root and the path of `file` in it.
    fn path(&self, file: &str, make: bool) -> Result<(Root, PathBuf), Error> {
        let relative = Path::new(file);
        // `Path` leaves out an empty part, a `.` and a separator at the end, so the text itself is looked at.
        let plain = !file.contains('\\') && file.split('/').all(|part| !matches!(part, "" | "." | ".."));
        if !plain || !relative.components().all(|c| matches!(c, Component::Normal(_))) {
            return Err(Error::new(layer_code::ARGUMENT_FORM, format!("`{file}` is not a relative file name")));
        }
        let failed = |e| if make { unwritten(file, e) } else { unread(file, e) };
        let Some(root) = self.root(make).map_err(failed)? else {
            return Err(unread(file, io::ErrorKind::NotFound.into()));
        };
        let path = root.path.join(relative);
        // What exists of the path, from the file up to the root, must be where the name says.
        for held in path.ancestors().take_while(|held| *held != root.path) {
            match std::fs::symlink_metadata(held) {
                Err(e) if e.kind() == io::ErrorKind::NotFound => {}
                Err(e) => return Err(unread(file, e)),
                Ok(_) => {
                    let real = std::fs::canonicalize(held).map_err(|e| unread(file, e))?;
                    if real == held {
                        break;
                    }
                    let detail = match real.strip_prefix(&root.path).ok().and_then(Path::to_str) {
                        Some(name) => format!("`{file}` is named `{}`", name.replace('\\', "/")),
                        None => format!("`{file}` leads out of its folder"),
                    };
                    return Err(Error::new(layer_code::ARGUMENT_FORM, detail));
                }
            }
        }
        // A folder that is still being made, or that a stopped making left, holds no documents.
        crate::fresh::refuse_unfinished(&path)
            .map_err(|e| Error::new(layer_code::ARGUMENT_FORM, format!("`{file}`: {e}")))?;
        Ok((root, path))
    }

    /// The folder that `file` is in, held, and the file's name in it. `make` makes the folders on the way there.
    fn folder(&self, file: &str, make: bool) -> Result<(Root, String), Error> {
        let (root, path) = self.path(file, make)?;
        let held = || match path.parent() {
            Some(folder) if folder != root.path => {
                if make {
                    make_folders(&root.path, folder)?;
                }
                let folder = Root::at(folder.to_owned())?;
                // It is in the root if the root was there when it was held.
                root.check()?;
                folder.check()?;
                Ok(folder)
            }
            _ => Ok(root.clone()),
        };
        let folder = held().map_err(|e| if make { unwritten(file, e) } else { unread(file, e) })?;
        Ok((folder, path.file_name().and_then(|name| name.to_str()).unwrap_or(file).to_owned()))
    }
}

/// Makes the folders from `root` down to `folder` that are not there, each to last before anything is written in it.
fn make_folders(root: &Path, folder: &Path) -> io::Result<()> {
    let missing = |at: &&Path| *at != root && std::fs::symlink_metadata(at).is_err();
    let missing: Vec<&Path> = folder.ancestors().take_while(missing).collect();
    for at in missing.into_iter().rev() {
        match std::fs::create_dir(at) {
            Err(e) if e.kind() != io::ErrorKind::AlreadyExists => return Err(e),
            _ => {}
        }
        if let Some(parent) = at.parent() {
            place::sync_dir(parent, true)?;
        }
        place::durable_step("folder", at);
    }
    Ok(())
}

impl Files for FsFiles {
    fn read(&self, file: &str) -> Result<Vec<u8>, Error> {
        self.read_at(file, &self.place(file, false)?)
    }

    fn existing(&self, file: &str) -> Result<Option<FilePlace>, Error> {
        if self.root(false).map_err(|e| unread(file, e))?.is_none() {
            return Ok(None);
        }
        let (_, path) = self.path(file, false)?;
        if !path.parent().unwrap().try_exists().map_err(|e| unread(file, e))? {
            return Ok(None);
        }
        self.place(file, false).map(Some)
    }

    fn exists(&self, file: &str) -> Result<bool, Error> {
        if self.root(false).map_err(|e| unread(file, e))?.is_none() {
            return Ok(false);
        }
        match std::fs::symlink_metadata(self.path(file, false)?.1) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
            found => found.map(|_| true).map_err(|e| unread(file, e)),
        }
    }

    fn spelled(&self, file: &str) -> String {
        let root = self.root(false).ok().flatten();
        let real = root.and_then(|root| {
            // What is there of the name, the file or the nearest folder on the way to it.
            let there = |n| std::fs::canonicalize(root.path.join(file.rsplitn(n, '/').last()?)).ok();
            let real = (1..=file.split('/').count()).find_map(there)?;
            let real = real.strip_prefix(&root.path).ok()?.to_str()?.replace('\\', "/");
            respelled(file, &real, c600_platform::compared_name)
        });
        real.unwrap_or_else(|| file.to_owned())
    }

    fn place(&self, file: &str, make: bool) -> Result<FilePlace, Error> {
        let (folder, name) = self.folder(file, make)?;
        Ok(FilePlace { folder: Some(folder), name })
    }
}

/// `file` with the names in `real` in place of the first ones of its own, when `form` makes no difference between them.
fn respelled(file: &str, real: &str, form: impl Fn(&str) -> String) -> Option<String> {
    let (own, real): (Vec<_>, Vec<_>) = (file.split('/').collect(), real.split('/').collect());
    let same = real.len() <= own.len() && real.iter().zip(&own).all(|(real, own)| form(real) == form(own));
    same.then(|| [&real[..], &own[real.len()..]].concat().join("/"))
}

/// The folders the solver opened to a session's documents (K2 P3). A document's name is the folder's name and the file's
/// path in it, `<folder>/<path>`, so that no name holds where the folder is. Any other name is refused, and so is one in a
/// session's folder: a session's journal, log and checkpoints are no documents. Clones share the folders, so the host
/// keeps one and the store takes another.
///
/// A folder keeps its name as long as the solve knows it, also over a restart ([`Files::know`]), so that a name means the
/// same file at every sitting. One that is known and not open is opened when a document takes a place in it; a look at a
/// file there holds it only meanwhile. It is opened only where it was, at its real path, and by the rules of a new one.
///
/// A practice copy has the scripts of its solve in a folder of its own ([`Folders::of_copy`]). They are the one exception
/// to the rule that no session's folder holds documents, and they are none for any other session.
#[derive(Clone)]
pub struct Folders {
    /// The session's own folder.
    session: PathBuf,
    /// In a practice copy, its [`COPIED`].
    copied: Option<PathBuf>,
    named: Arc<Mutex<Named>>,
}

/// The folder in a practice copy with the scripts that it took from its solve, as `<a folder's name>/<path>`: the same name
/// that the document has in the solve.
pub const COPIED: &str = "files";

#[derive(Default)]
struct Named {
    open: BTreeMap<String, Root>,
    /// The folders of earlier sittings that are not open, each with its whole path.
    known: BTreeMap<String, PathBuf>,
}

impl Folders {
    /// No folder yet, for the session whose folder is `session`.
    pub fn new(session: &Path) -> io::Result<Folders> {
        Ok(Folders { session: std::fs::canonicalize(session)?, copied: None, named: Arc::default() })
    }

    /// The same for the practice copy in `session`. The folders in its [`COPIED`] are known from the start, each by its own
    /// name, so a name that the copy took from its solve is the copy's file, wherever the copy lies now, and never the
    /// solve's.
    pub fn of_copy(session: &Path) -> io::Result<Folders> {
        let mut folders = Folders::new(session)?;
        let copied = folders.session.join(COPIED);
        // A link leads out of the copy, so it is none, here and below.
        match std::fs::symlink_metadata(&copied) {
            Ok(there) if there.is_dir() => {}
            Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
            _ => return Ok(folders),
        }
        let mut known = BTreeMap::new();
        for entry in std::fs::read_dir(&copied)? {
            let entry = entry?;
            if let (true, Ok(name)) = (entry.file_type()?.is_dir(), entry.file_name().into_string()) {
                known.insert(name, entry.path());
            }
        }
        (folders.copied, folders.all().known) = (Some(copied), known);
        Ok(folders)
    }

    fn all(&self) -> MutexGuard<'_, Named> {
        self.named.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Opens `folder`, which the solver picked, and answers the name its documents begin with: the one that it had in the
    /// solve before, or else the folder's own name, with a number when another folder of the solve has it. A folder that is,
    /// holds or lies in this session's folder, or lies in another session's, is refused. A folder that took the place of an
    /// open one is another folder.
    pub fn grant(&self, folder: &Path) -> Result<String, Error> {
        let refused = |detail: &str| Err(Error::new(layer_code::ARGUMENT_FORM, detail.to_owned()));
        let folder = match place::folder(folder).and_then(Root::at) {
            Ok(folder) => folder,
            Err(e) if e.kind() == io::ErrorKind::NotADirectory => return refused("documents are kept in a folder"),
            Err(e) => return refused(&format!("the folder does not open: {e}")),
        };
        if self.holds_a_session(&folder.path) {
            return refused("a session's folder holds no documents");
        }
        let mut all = self.all();
        let same = |held: &Root| held.path == folder.path && held.mark == folder.mark;
        if let Some((name, _)) = all.open.iter().find(|(_, held)| same(held)) {
            return Ok(name.clone());
        }
        let earlier = all.known.iter().find(|(_, path)| **path == folder.path).map(|(name, _)| name.clone());
        if let Some(name) = earlier {
            all.known.remove(&name);
            all.open.insert(name.clone(), folder);
            return Ok(name);
        }
        let own = match folder.path.file_name().map(|name| name.to_str()) {
            Some(Some(name)) => name.to_owned(),
            Some(None) => return refused("the folder's name is not Unicode text"),
            None => "root".to_owned(),
        };
        let numbered = (2u64..).map(|n| format!("{own}-{n}"));
        let free = |name: &String| !all.open.contains_key(name) && !all.known.contains_key(name);
        let name = std::iter::once(own.clone()).chain(numbered).find(free).unwrap_or(own);
        all.open.insert(name.clone(), folder);
        Ok(name)
    }

    /// Whether documents may not be kept in the folder `path`: it is, holds or lies in this session's, or lies in another's.
    fn holds_a_session(&self, path: &Path) -> bool {
        self.session.starts_with(path) || self.of_session(path)
    }

    /// The folder `name`, open already or opened now where an earlier sitting had it. That one stays open when a document
    /// takes a place in it (`stays`).
    fn folder(&self, name: &str, stays: bool) -> Option<Root> {
        let path = {
            let all = self.all();
            if let Some(root) = all.open.get(name) {
                return Some(root.clone());
            }
            all.known.get(name)?.clone()
        };
        // The root takes a real path alone, so none that a link or a `..` leads on from.
        let root = Root::at(path).ok().filter(|root| !self.holds_a_session(&root.path))?;
        if !stays {
            return Some(root);
        }
        let mut all = self.all();
        all.known.remove(name);
        Some(all.open.entry(name.to_owned()).or_insert(root).clone())
    }

    /// The names of the open folders.
    pub fn names(&self) -> Vec<String> {
        self.all().open.keys().cloned().collect()
    }

    /// Whether `path` is in this session's folder or in any other session's: a folder that holds a journal is one, with
    /// a lock or, as a copy or a fixture that is only read, without. The [`COPIED`] scripts of this practice copy are in
    /// none, unless another session's folder was put among them.
    fn of_session(&self, path: &Path) -> bool {
        match self.copied.as_deref().filter(|copied| path != *copied && path.starts_with(copied)) {
            Some(copied) => path.ancestors().take_while(|at| *at != copied).any(|at| holds_session(at).unwrap_or(true)),
            None => place::outside(path, Some(&self.session)).is_err(),
        }
    }

    /// The files of the folder that `file` names, and the file's name in it. [`Folders::folder`] says what `stays` is.
    fn named<'a>(&self, file: &'a str, stays: bool) -> Result<(FsFiles, &'a str), Error> {
        let named = file.split_once('/').filter(|(_, rest)| !rest.is_empty() && !file.contains('\\'));
        let Some((folder, rest)) = named else {
            return Err(Error::new(layer_code::ARGUMENT_FORM, format!("`{file}` is not a file of an open folder")));
        };
        let Some(root) = self.folder(folder, stays) else {
            return Err(Error::new(layer_code::NOT_GRANTED, format!("the folder of `{file}` is not open")));
        };
        let files = FsFiles::of(root);
        let (_, path) = files.path(rest, false)?;
        if self.of_session(path.parent().unwrap_or(&path)) {
            return Err(Error::new(layer_code::NOT_GRANTED, format!("`{file}` is in a session's folder")));
        }
        Ok((files, rest))
    }
}

impl Files for Folders {
    fn read(&self, file: &str) -> Result<Vec<u8>, Error> {
        let (files, rest) = self.named(file, false)?;
        files.read(rest)
    }

    fn read_most(&self, file: &str, max: usize) -> Result<Vec<u8>, Error> {
        let (files, rest) = self.named(file, false)?;
        let place = files.place(rest, false)?;
        place.folder.as_ref().expect("a place on the disk has one").read_bounded(file, &place.name, max)
    }

    fn existing(&self, file: &str) -> Result<Option<FilePlace>, Error> {
        let (files, rest) = self.named(file, false)?;
        files.existing(rest)
    }

    fn exists(&self, file: &str) -> Result<bool, Error> {
        let (files, rest) = self.named(file, false)?;
        files.exists(rest)
    }

    fn spelled(&self, file: &str) -> String {
        let named = file.split_once('/').and_then(|(name, rest)| Some((name, rest, self.folder(name, false)?)));
        named
            .map_or_else(|| file.to_owned(), |(name, rest, root)| format!("{name}/{}", FsFiles::of(root).spelled(rest)))
    }

    fn place(&self, file: &str, make: bool) -> Result<FilePlace, Error> {
        let (files, rest) = self.named(file, true)?;
        files.place(rest, make)
    }

    fn reached(&self, file: &str) -> Result<(), Error> {
        self.named(file, false).map(|_| ())
    }

    fn whole_path(&self, file: &str) -> Option<String> {
        let (folder, rest) = file.split_once('/')?;
        let mut path = {
            let all = self.all();
            all.open.get(folder).map(|root| &root.path).or_else(|| all.known.get(folder))?.clone()
        };
        path.extend(rest.split('/'));
        path.to_str().map(str::to_owned)
    }

    fn reopen(&self, path: &str) -> Result<String, Error> {
        let path = Path::new(path);
        let name = path.file_name().and_then(|name| name.to_str()).filter(|_| path.is_absolute());
        let (Some(folder), Some(name)) = (path.parent(), name) else {
            return Err(Error::new(layer_code::ARGUMENT_FORM, "not the whole path of a file"));
        };
        Ok(format!("{}/{name}", self.grant(folder)?))
    }

    fn folders(&self) -> Vec<(String, String)> {
        let all = self.all();
        let open = all.open.iter().map(|(name, root)| (name, &root.path));
        open.chain(&all.known).filter_map(|(name, path)| Some((name.clone(), path.to_str()?.to_owned()))).collect()
    }

    fn know(&self, folders: &BTreeMap<String, String>) {
        let mut all = self.all();
        for (name, path) in folders {
            let plain = !name.is_empty() && !name.contains(['/', '\\']);
            if plain && !all.open.contains_key(name) && !all.known.contains_key(name) {
                all.known.insert(name.clone(), PathBuf::from(path));
            }
        }
    }
}

// ----- the conversion -----

/// The origin, the assistance and the note of a commit.
type Maker = (&'static str, String, String);

/// What the log says of who made the commit `t`: its origin, its assistance and its note (draft). They follow the
/// provenance block that the journal keeps with a word's commit (BND.35), read through the part blocks `kept`, and never
/// say more than it does: the word of a commit without a block, an import's among them, is `unknown` (BND.21), and
/// only a word that the solver alone made, and a press that commits no word of a draft, is `manual`. Another word names
/// its producer and every author class in it. A program's word is a script's, and its note has the digest of the source.
/// The document's name is not in the log: it stands in the session's notes only. A partial undo has no block of its own and
/// leaves a part of the word that it steps back in, so [`session_log`] gives it what that word's commit says. No block
/// says that a word has ways of the program's table in it, so the note of the commit adds them ([`noted_log`]). Nor does one
/// say that a word is a scramble's, which the note adds as well: the log has no step of the draft that it stood in.
fn made_by(t: &Transaction, kept: &BTreeMap<String, String>, noted: Option<&Note>) -> Maker {
    let (origin, assistance, note) = block_says(t, kept);
    let Some(Origin::Way { ways, .. }) = noted.and_then(|noted| noted.origin.as_ref()) else {
        return (origin, assistance, note);
    };
    let ways = ways.iter().map(|way| {
        let (orbit, position, node) = (way.orbit, way.position, way.node);
        format!("way from the program's table: orbit {orbit}, position {position}, node {node}")
    });
    (origin, assistance, with_ways(note, &ways.collect::<Vec<_>>()))
}

/// The most characters of an operation's note that a log's import reads (`c600-log/src/c600.rs`).
const NOTE_MAX: usize = 500;

/// A note with as many of these ways as a log's note holds, and the number of the others.
fn with_ways(note: String, ways: &[String]) -> String {
    let mut said: Vec<String> = Some(note).filter(|note| !note.is_empty()).into_iter().collect();
    for (at, way) in ways.iter().enumerate() {
        let more = format!("and {} more from the program's table", ways.len() - at);
        let held: usize = said.iter().map(|one| one.chars().count() + 2).sum();
        let rest = if at + 1 == ways.len() { 0 } else { 2 + more.chars().count() };
        if held + way.chars().count() + rest > NOTE_MAX {
            said.push(more);
            break;
        }
        said.push(way.clone());
    }
    said.join("; ")
}

fn block_says(t: &Transaction, kept: &BTreeMap<String, String>) -> Maker {
    let imported = t.row == c600_command::LOG_IMPORT_ROW;
    let Some(block) = t.block.as_deref() else {
        let origin = if imported { IMPORT_ORIGIN } else { HAND_ORIGIN };
        let assistance = if t.commits_word() { "unknown" } else { "manual" };
        return (origin, assistance.to_owned(), String::new());
    };
    let import = Import::of(&[block], true, kept);
    let parts = import == Some(Import::Parts);
    let origin = if imported || import == Some(Import::Whole) { IMPORT_ORIGIN } else { HAND_ORIGIN };
    let label = json::parse(c600_command::assistance::label(block.as_bytes(), kept).as_bytes()).unwrap_or(Value::Null);
    let field = |key: &str| label.get(key).and_then(Value::as_str).unwrap_or("unknown");
    let classes = label.get("classes").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str);
    let classes = classes.collect::<Vec<_>>().join(", ");
    let picked = json::parse(block.as_bytes()).is_ok_and(|b| b.get("pick").is_some_and(|pick| *pick != Value::Null));
    let assistance = match (field("producer"), &*classes) {
        ("manual", "own") if !picked && !parts => "manual".to_owned(),
        ("unknown", "unknown") => "unknown".to_owned(),
        (producer, classes) if picked && parts => format!("{producer} pick with imported parts ({classes})"),
        (producer, classes) if picked => format!("{producer} pick ({classes})"),
        (producer, classes) if parts => format!("{producer} with imported parts ({classes})"),
        (producer, classes) => format!("{producer} ({classes})"),
    };
    match label.get("program").and_then(|program| program.get("module")).and_then(Value::as_str) {
        Some(module) => (SCRIPT_ORIGIN, assistance, format!("script source sha256 {module}")),
        None => (origin, assistance, String::new()),
    }
}

/// Converts a session's history into a log (LP4-14): the session's start and identity, each commit with its legal
/// witness (its normalized recipe, from its pre to its post state), each undo and redo of the move history as a cursor
/// move to the node it returns to or repeats, each record write, protection change, policy change and workspace
/// completion of the move history as a workspace node, and each layout-history step and its undo and redo in the
/// layout history. Both cursors are saved where the session stands. A history that broke and a session of another
/// model are refused.
///
/// A crossing, a turn or a word with Jumble on and an exit are nodes too, in their places, and the log's extension for them
/// says what each did ([`jumble`]; [`c600_log::jumble`]).
///
/// Of the desk's history a log holds the results and not the steps (ADR-D01.80): what stands at the end of all that its
/// steps, undos and redos wrote, in the same forms, as the last nodes of the moves ([`Desk`]). An arrangement of the
/// window that no undo reaches is none of the solve's, and the log leaves it out ([`of_the_window`]).
///
/// What may pass of the solve's records is a closed list ([`passing`]): the solver's own words, and whatever nobody decided,
/// stay at home. The log's `workspace` says how many texts and records it left out, `{"left_out": n}`, and how many layers of
/// locks it has as closed without what they hold, because their records do not read, `{"unread_locks": n}`, or stays null.
pub fn session_log(kernel: &Kernel, table: &Table, history: &History) -> Result<Log, Error> {
    noted_log(kernel, table, history, &BTreeMap::new()).map(|(log, _)| log)
}

/// `value` as the log's `c600-json-1` holds it (FP.5, FP.6). A record of the session may have a number that is no integer, as
/// the share of a pane in a layout or the size of a theme's text: the log has it as the display value `{"f64": …}`, bit for
/// bit. An integer beyond 53 bits is `{"int": …}`.
fn in_log(value: Value) -> Value {
    let exact = |digits: String| json::object([("int", Value::String(digits))]);
    match value {
        Value::Int(n) if n.unsigned_abs() > (1 << 53) - 1 => exact(n.to_string()),
        Value::Number(lexeme) => match lexeme.parse::<f64>().ok().filter(|number| number.is_finite()) {
            _ if lexeme.bytes().all(|b| b.is_ascii_digit() || b == b'-') => exact(lexeme),
            // Either zero is the positive one.
            Some(number) => json::object([("f64", Value::String(format!("{:016x}", (number + 0.0).to_bits())))]),
            None => Value::String(lexeme),
        },
        Value::Array(items) => Value::Array(items.into_iter().map(in_log).collect()),
        Value::Object(fields) => Value::Object(fields.into_iter().map(|(name, value)| (name, in_log(value))).collect()),
        other => other,
    }
}

/// Whether an action kept nothing but the window's arrangement, or completed a row of the window and kept nothing. Where no
/// undo of the session reaches it, it belongs to the room and not to the solve, and a log leaves it out.
fn of_the_window(t: &Transaction, table: &Table) -> bool {
    let layout = |row: &str| table.row(row).map(|row| row.undo) == Some(UndoClass::Layout);
    t.kind == TransactionKind::Workspace
        && match t.records.is_empty() {
            true => class_before(&t.row) == Some(UndoClass::Layout) || layout(&t.row),
            false => t.records.iter().all(|write| write.name.starts_with(OVERLAY_PREFIX)),
        }
}

/// Refuses a history that broke and one of another model.
fn sound(kernel: &Kernel, history: &History) -> Result<(), Error> {
    if let Some(damaged) = &history.damaged {
        return Err(damaged.clone());
    }
    if history.genesis.identity != kernel.identity() {
        return Err(Error::new(c600_kernel::codes::IDENTITY_MISMATCH, "the session belongs to another model"));
    }
    Ok(())
}

/// [`session_log`] with the notes that stand beside the journal, by the order of their actions, and what it leaves out of the
/// solver's plans.
fn noted_log(
    kernel: &Kernel,
    table: &Table,
    history: &History,
    notes: &BTreeMap<u64, Note>,
) -> Result<(Log, parts::Notes), Error> {
    sound(kernel, history)?;
    let genesis = &history.genesis;
    let mut log = Log::new(genesis.identity.clone(), &genesis.digest);
    if genesis.digest != kernel.solved().digest() {
        log.start = Start::Labels(genesis.labels.clone());
    }
    let mut c = Conversion::default();
    let passes = Passing::of(history);
    let blocks = history.transactions.iter().flat_map(|t| {
        let recs = t.record.iter().chain(&t.records).filter_map(|w| Some(&w.value.as_ref()?.provenance));
        t.blocks.iter().chain(&t.block).chain(recs)
    });
    let kept = blocks.map(|block| (c600_digest::sha256_hex(block.as_bytes()), block.clone())).collect();
    let mut desk = Desk::default();
    let mut lines = lines::Lines::default();
    let mut steps = jumble::Steps::default();
    let mut told = Vec::new();
    for t in &history.transactions {
        // An action without an entry of its own says as much as the one before it.
        told.push((t.order, log.moves.len()));
        let stands = t.stands_in(table);
        let jumbled = matches!(t.kind, TransactionKind::JumbleMove | TransactionKind::JumbleWord);
        let turned = jumbled || t.kind == TransactionKind::Commit;
        if !turned {
            lines.follow(t, stands, 0, false);
        }
        if (stands.is_none() && of_the_window(t, table)) || desk.took(t) {
            continue;
        }
        let workspace = |what: &str, value: Value| (what.to_owned(), value);
        let step = match t.kind {
            TransactionKind::Commit => {
                let recipe = kernel.recipe(&t.recipe)?;
                let stars = recipe.steps().iter().filter(|step| matches!(step, Step::Star(_))).count() as u64;
                let scramble = kernel.letters(&recipe).ok().and_then(|word| summary::scrambled(&desk.stands, t, &word));
                lines.follow(t, stands, recipe.primitive_count() as u64, scramble.is_some());
                let stepped = if t.row == PARTIAL_UNDO_ROW { c.maker() } else { None };
                let maker = stepped.unwrap_or_else(|| {
                    let mut made = made_by(t, &kept, notes.get(&t.order));
                    if let Some(says) = scramble {
                        made.2 = with_ways(made.2, &[says]);
                    }
                    made
                });
                let (origin, assistance, note) = maker.clone();
                let commit = Commit {
                    parent: c.head.clone(),
                    origin: origin.to_owned(),
                    name: t.row.clone(),
                    note,
                    assistance,
                    recipe: recipe_value(&recipe),
                    primitive_count: recipe.primitive_count() as u64,
                    stars,
                    pre: t.pre.clone(),
                    post: t.post.clone(),
                    interchange: Interchange::None,
                };
                c.node(&mut log, t.order, MoveAction::Commit(commit), t.post.clone());
                c.makers.extend(c.head.clone().map(|node| (node, maker)));
                continue;
            }
            TransactionKind::Undo | TransactionKind::Redo => {
                let undo = t.kind == TransactionKind::Undo;
                c.cursor(&mut log, t.target, undo)?;
                continue;
            }
            TransactionKind::Branch => {
                c.go(&mut log, t)?;
                if t.row == LINE_OPEN_ROW {
                    // The line is no entry of the history, and has an id of its own.
                    let id = c.id();
                    c.opened.insert(t.order, (id, log.moves.len() as u64));
                }
                continue;
            }
            TransactionKind::Workspace if stands == Some(StepHistory::Layout) => {
                let records = Value::Array(t.records.iter().filter_map(|write| passes.part(write)).collect());
                c.layout(&mut log, t.order, &t.row, json::object([("records", records)]));
                continue;
            }
            TransactionKind::Workspace => {
                let records = t.records.iter().filter_map(|write| passes.part(write)).collect();
                // No undo or redo names the row that writes them alone.
                if [SOLVE_NOTE_ROW, MARK_ROW, "session.timer.start", "session.timer.stop"].contains(&&*t.row) {
                    continue;
                }
                let records = Value::Array(records);
                let result = t.result.clone().map_or(Value::Null, Value::String);
                workspace("workspace", json::object([("row", text(&t.row)), ("records", records), ("result", result)]))
            }
            TransactionKind::Record => {
                let record = t.record.as_ref().and_then(|write| passes.part(write)).unwrap_or(Value::Null);
                workspace("record", json::object([("row", text(&t.row)), ("record", record)]))
            }
            TransactionKind::Protection => {
                let orbits = Value::Array(t.orbits.iter().map(|&o| Value::Int(o as i64)).collect());
                workspace("protection", json::object([("orbits", orbits)]))
            }
            TransactionKind::Policy => {
                let policy = t.policy.map_or(Value::Null, |p| text(c600_command::policy_name(p)));
                workspace("policy", json::object([("policy", policy)]))
            }
            TransactionKind::Crossing
            | TransactionKind::JumbleMove
            | TransactionKind::JumbleWord
            | TransactionKind::Exit => {
                let scramble = jumble::scrambled(&desk.stands, t);
                if turned {
                    lines.follow(t, stands, jumble::Steps::rotations(t).len() as u64, scramble.is_some());
                }
                let (what, state) = match t.kind {
                    TransactionKind::Crossing => (c600_log::jumble::ON, c.state(&genesis.digest)),
                    TransactionKind::Exit => (c600_log::jumble::OFF, t.post.clone()),
                    // The labels stay those from before the crossing, as the session keeps them.
                    _ => (c600_log::jumble::TURN, c.state(&genesis.digest)),
                };
                let value = json::object([("row", text(&t.row))]);
                let node = WorkspaceStep { parent: c.head.clone(), what: what.to_owned(), value };
                c.node(&mut log, t.order, MoveAction::Workspace(node), state);
                let entry = c.nodes[&t.order].clone();
                steps.take(t, entry, &c, (made_by(t, &kept, notes.get(&t.order)), scramble))?;
                continue;
            }
        };
        let state = c.state(&genesis.digest);
        let (what, value) = step;
        let node = WorkspaceStep { parent: c.head.clone(), what, value: in_log(value) };
        c.node(&mut log, t.order, MoveAction::Workspace(node), state);
    }
    told.push((u64::MAX, log.moves.len()));
    let model = &genesis.identity.model_id;
    let entries = parts::Entries { c: &c, moves: &log.moves, told: &told, tree: &lines.tree, model };
    let formed = Passing::formed(history);
    let (mut solve, unread) = parts::parts(&formed, &entries);
    let plan_notes = parts::Notes::of(&formed, &entries, Passing::words_of(history, plan::PREFIX));
    solve.jumble = steps.done(&c);
    log.solve = solve;
    let state = c.state(&genesis.digest);
    for (what, value) in desk.results(&passes) {
        let node = WorkspaceStep { parent: c.head.clone(), what: what.to_owned(), value: in_log(value) };
        c.node(&mut log, 0, MoveAction::Workspace(node), state.clone());
    }
    log.saved = Saved { moves: c.head.clone(), layout: c.layout_head.clone(), state };
    let says = [("left_out", passes.left_out(history)), (UNREAD_LOCKS, unread)].into_iter().filter(|(_, n)| *n > 0);
    let says: BTreeMap<_, _> = says.map(|(what, n)| (what.to_owned(), Value::Int(n as i64))).collect();
    if !says.is_empty() {
        log.workspace = Value::Object(says);
    }
    Ok((log, plan_notes))
}

/// What the steps of the desk's history come to.
#[derive(Default)]
struct Desk<'h> {
    /// Every record that an action of any history wrote, with its last write.
    stands: BTreeMap<&'h str, &'h RecordWrite>,
    /// The records that a step of the desk wrote, and those that a node of the log says something of.
    wrote: BTreeSet<&'h str>,
    said: BTreeSet<&'h str>,
    /// The protected set after the last action, and the policy that the last change of it left.
    orbits: &'h [usize],
    policy: Option<c600_kernel::ProtectionMode>,
    /// Whether a step of the desk changed the set, and the policy.
    changed: (bool, bool),
}

impl<'h> Desk<'h> {
    /// Reads the next action: whether it is a step of the desk, an undo or a redo there.
    fn took(&mut self, t: &'h Transaction) -> bool {
        // A new lock or a word on the solve stands in no history, and a log says what it comes to as it does of the desk.
        let here = t.history.is_some() || matches!(t.row.as_str(), DESK_UNDO_ROW | DESK_REDO_ROW);
        let names = if here { &mut self.wrote } else { &mut self.said };
        for write in t.record.iter().chain(&t.records) {
            names.insert(&write.name);
            self.stands.insert(&write.name, write);
        }
        self.changed.0 |= here && *t.orbits != *self.orbits;
        self.changed.1 |= here && t.policy.is_some();
        self.orbits = &t.orbits;
        self.policy = t.policy.or(self.policy);
        here
    }

    /// The nodes that say what stands: the records in one, those that a step took away only where the log has them.
    fn results(&self, passes: &Passing) -> Vec<(&'static str, Value)> {
        let records = self.wrote.iter().filter_map(|name| self.stands.get(name).copied());
        let records = records.filter(|w| w.value.is_some() || self.said.contains(w.name.as_str()));
        let records: Vec<_> = records.filter_map(|write| passes.part(write)).collect();
        let mut nodes = Vec::new();
        if !records.is_empty() {
            let records = Value::Array(records);
            nodes.push((
                "workspace",
                json::object([("row", Value::Null), ("records", records), ("result", Value::Null)]),
            ));
        }
        if self.changed.0 {
            let orbits = Value::Array(self.orbits.iter().map(|&o| Value::Int(o as i64)).collect());
            nodes.push(("protection", json::object([("orbits", orbits)])));
        }
        if let (true, Some(policy)) = (self.changed.1, self.policy) {
            nodes.push(("policy", json::object([("policy", text(c600_command::policy_name(policy)))])));
        }
        nodes
    }
}

/// The conversion's place in both histories.
#[derive(Default)]
struct Conversion {
    next: u64,
    head: Option<String>,
    layout_head: Option<String>,
    /// Each action order's node in the move history, with the node's parent and state.
    nodes: BTreeMap<u64, String>,
    parents: BTreeMap<String, Option<String>>,
    states: BTreeMap<String, String>,
    /// Each commit's node with what the log says of who made it.
    makers: BTreeMap<String, Maker>,
    /// Each action order's step in the layout history, with the step's parent.
    layouts: BTreeMap<u64, String>,
    layout_parents: BTreeMap<String, Option<String>>,
    /// The id of each line that the solver opened by itself, and how many entries of the history stood then.
    opened: BTreeMap<u64, (String, u64)>,
    /// Where each move to another step came from and went to, by the order of its action.
    ways: BTreeMap<u64, [Option<String>; 2]>,
}

impl Conversion {
    fn id(&mut self) -> String {
        self.next += 1;
        self.next.to_string()
    }

    fn state(&self, start: &str) -> String {
        self.head.as_ref().and_then(|head| self.states.get(head)).cloned().unwrap_or_else(|| start.to_owned())
    }

    /// What the log says of the last commit on the cursor's line, the one that a partial undo steps back in. It says the
    /// same of a partial undo there, which leaves a part of the same word.
    fn maker(&self) -> Option<Maker> {
        let mut node = self.head.as_ref();
        while let Some(id) = node {
            if let Some(maker) = self.makers.get(id) {
                return Some(maker.clone());
            }
            node = self.parents.get(id)?.as_ref();
        }
        None
    }

    fn node(&mut self, log: &mut Log, order: u64, action: MoveAction, state: String) {
        let id = self.id();
        self.parents.insert(id.clone(), self.head.clone());
        self.states.insert(id.clone(), state);
        self.nodes.insert(order, id.clone());
        log.moves.push(MoveEntry { id: id.clone(), time: None, action });
        self.head = Some(id);
    }

    fn layout(&mut self, log: &mut Log, order: u64, row: &str, value: Value) {
        let id = self.id();
        let step = LayoutStep {
            parent: self.layout_head.clone(),
            what: row.to_owned(),
            origin: HAND_ORIGIN.to_owned(),
            value: in_log(value),
        };
        self.layout_parents.insert(id.clone(), self.layout_head.clone());
        self.layouts.insert(order, id.clone());
        log.layout_history.push(LayoutEntry { id: id.clone(), time: None, action: LayoutAction::Step(step) });
        self.layout_head = Some(id);
    }

    /// A move of the solver to another step goes to the node of the action that the head names then.
    fn go(&mut self, log: &mut Log, t: &Transaction) -> Result<(), Error> {
        let unknown = || Error::new(code::PERSISTENCE_FORMAT, "a move to a step that the history does not hold");
        let head = t.revision.head.strip_prefix('e').and_then(|n| n.parse::<u64>().ok()).ok_or_else(unknown)?;
        let to = if head == 0 { None } else { Some(self.nodes.get(&head).cloned().ok_or_else(unknown)?) };
        self.ways.insert(t.order, [self.head.clone(), to.clone()]);
        self.select(log, to);
        Ok(())
    }

    /// Puts the cursor of the moves on a node of any line, or on the start; where it stands already, that records nothing.
    fn select(&mut self, log: &mut Log, to: Option<String>) {
        if to != self.head {
            let cursor = Cursor { action: CursorAction::Select, to: to.clone() };
            log.moves.push(MoveEntry { id: self.id(), time: None, action: MoveAction::Cursor(cursor) });
            self.head = to;
        }
    }

    /// An undo returns to the parent of the node of the action it inverts; a redo goes to that node. When the cursor
    /// does not stand on that node's line, as after a node that left the session's undo and redo stacks alone (a
    /// workspace completion of undo class `none`), the move is a `select`, which may go anywhere; a move to where the
    /// cursor stands records nothing.
    fn cursor(&mut self, log: &mut Log, target: Option<u64>, undo: bool) -> Result<(), Error> {
        let unknown = || Error::new(code::PERSISTENCE_FORMAT, "an undo or redo of an action the history does not hold");
        let target = target.ok_or_else(unknown)?;
        if let Some([from, to]) = self.ways.get(&target) {
            let to = if undo { from } else { to }.clone();
            self.select(log, to);
            return Ok(());
        }
        let (moves, node) = match (self.nodes.get(&target), self.layouts.get(&target)) {
            (Some(node), _) => (true, node.clone()),
            (None, Some(step)) => (false, step.clone()),
            (None, None) => return Err(unknown()),
        };
        let parents = if moves { &self.parents } else { &self.layout_parents };
        let to = if undo { parents.get(&node).cloned().flatten() } else { Some(node) };
        let head = if moves { self.head.clone() } else { self.layout_head.clone() };
        if to == head {
            return Ok(());
        }
        let fits = if undo {
            before(parents, to.as_deref(), head.as_deref())
        } else {
            before(parents, head.as_deref(), to.as_deref())
        };
        let action = match (fits, undo) {
            (false, _) => CursorAction::Select,
            (true, true) => CursorAction::Undo,
            (true, false) => CursorAction::Redo,
        };
        let id = self.id();
        let cursor = Cursor { action, to: to.clone() };
        if moves {
            log.moves.push(MoveEntry { id, time: None, action: MoveAction::Cursor(cursor) });
            self.head = to;
        } else {
            log.layout_history.push(LayoutEntry { id, time: None, action: LayoutAction::Cursor(cursor) });
            self.layout_head = to;
        }
        Ok(())
    }
}

/// Whether `ancestor` is on the line from the start to `node`, `node` excluded (c600-log's own reading of a cursor
/// move).
fn before(parents: &BTreeMap<String, Option<String>>, ancestor: Option<&str>, node: Option<&str>) -> bool {
    let mut node = node.map(str::to_owned);
    while let Some(id) = node {
        node = parents.get(&id).cloned().flatten();
        if node.as_deref() == ancestor {
            return true;
        }
    }
    false
}

// ----- the service -----

/// One open document other than the live session.
#[derive(Clone)]
struct Doc {
    /// The number that this opening has, and no other document or opening of the store's life.
    number: u64,
    kind: DocumentKind,
    /// Its file; `None` while untitled.
    file: Option<Place>,
    /// An inert name from recovery, independent of the new opening's id.
    detached: Option<String>,
    /// The id that it had among the saved texts, when it came back from there.
    tab: Option<String>,
    /// The whole path of the file that it had when the session was last kept, while it has none ([`links`]).
    link: Option<String>,
    /// That file's name among the session's files, while it has none.
    was: Option<String>,
    /// Why it has no file, or none that has its text, when that is not the solver's own doing ([`links`]).
    note: Option<&'static str>,
    contents: Arc<Vec<u8>>,
    digest: String,
    /// The number of the contents, new with every edit; of what was opened or made, the opening's.
    edit: u64,
    /// The SHA-256 of the bytes last saved or read; `None` while untitled.
    saved: Option<String>,
    /// Whether its file has those bytes for certain: not while a save of the document is under way, and not after one that
    /// left a file that does not read.
    sure: bool,
}

impl Doc {
    /// Whether no file has its text for certain. A document whose save is under way has no such file, whatever its text is:
    /// the save may take away the bytes that the text is equal to.
    fn dirty(&self) -> bool {
        self.lacks(&self.digest)
    }

    /// Whether no file has the text of the SHA-256 `digest` for certain. A document without a file has none, though its
    /// text was in one once.
    fn lacks(&self, digest: &str) -> bool {
        self.file.is_none() || !self.sure || self.saved.as_deref() != Some(digest)
    }

    /// The name of its file, or of the one that it had when it came back without it.
    fn named(&self) -> Option<&str> {
        self.file.as_ref().map(|file| file.name.as_str()).or(self.was.as_deref())
    }
}

/// A file that a document, a save, an export or the session's log has: the name the solver gave it, and its entry in the
/// table of places.
#[derive(Clone)]
pub struct Place {
    name: String,
    at: Arc<FilePlace>,
    notice: Notice,
}

impl Place {
    pub fn name(&self) -> &str {
        &self.name
    }

    /// What is to be said of a file that was written here in a folder that could not confirm that it lasts.
    pub fn unconfirmed(&self) -> Option<&'static str> {
        self.notice.0.load(Ordering::Acquire).then_some(place::UNCONFIRMED_BARRIER)
    }

    pub(crate) fn naming<T>(&self, publish: impl FnOnce() -> io::Result<T>) -> io::Result<T> {
        let root = self.folder().map_err(|e| io::Error::other(e.detail))?;
        let _one = NAMING
            .enter(root.clone(), |one, other| one.same(other) != Some(false), PATIENCE)
            .ok_or_else(|| io::Error::new(io::ErrorKind::WouldBlock, "another file in its folder is being written"))?;
        root.check()?;
        pass(Point::Names);
        publish()
    }

    fn folder(&self) -> Result<&Root, Error> {
        self.at.folder.as_ref().ok_or_else(|| Error::new(layer_code::ARGUMENT_FORM, "no folder for this place"))
    }
}

/// A recorded `file.log.check`.
struct Check {
    passed: bool,
    /// Its first problem, when it did not pass.
    problem: Option<(&'static str, String)>,
    /// How many problems it found.
    problems: usize,
    /// Of a check that passed: the import's plan, or why no import can take the log over.
    plan: Option<Result<ImportPlan, Error>>,
}

/// What became of the drafts that the last exit left in the session's own log.
#[derive(Clone, Default)]
struct Drafts {
    opening: generation::Opening,
    /// The SHA-256 of the session's log in its solve folder, as this opening read, kept or wrote it last.
    seen: Option<String>,
    menu: Option<c600_kernel::IdentityBlock>,
    selected_tabs: Option<(String, Vec<crate::persist::backup::Tab>)>,
    written_logs: BTreeMap<String, bool>,
    written_heads: Vec<generation::Head>,
    good: Vec<String>,
    unreadable: Vec<(String, Error)>,
    swept: bool,
    /// Why the last look at that log failed.
    unseen: Option<Error>,
    /// Inventory represented by the last complete restore, save or selection.
    saved_inventory: u64,
    /// The documents that came back.
    back: Vec<String>,
    /// The files beside the log that keep what could not come back.
    kept: Vec<String>,
    /// Whether the log on disk holds drafts.
    held: bool,
}

/// What a log is converted and compiled with. Clones share it, so that a long answer runs apart from the store.
#[derive(Clone)]
struct Model {
    kernel: Arc<Kernel>,
    table: Table,
    profile: Option<NativeProfile>,
    /// [`DocumentStore::set_stage_limits`].
    stages: Option<c600_editor::StageLimits>,
    /// [`DocumentStore::set_modules`].
    modules: Option<Modules>,
    /// The engine of the steps with Jumble on, under the session's pinned menu.
    jumble: Option<JumbleEngine>,
}

impl Model {
    /// What stands for the names of imports now: without a host only the shipped modules.
    fn stands(&self) -> Arc<c600_module::fork::Stands> {
        self.modules.as_ref().map_or_else(Arc::default, |modules| modules())
    }
}

/// What the file that the solver saves the solve as has beside it: it is the solve's own file, and no export of it. The notes
/// of the plan stay in the solve.
const SAVED: Along = Along { notebooks: true, plan_notes: false };

/// What a log's `workspace` counts, each only where there is any ([`session_log`]).
const LEAVES: [&str; 2] = [LEFT_OUT, UNREAD_LOCKS];
const LEFT_OUT: &str = "left_out";
const UNREAD_LOCKS: &str = "unread_locks";

/// The live session's log, as its own file and its checkpoints have it. What goes to a file of the solver's is
/// [`travel::pack`]ed.
struct Written {
    /// Its bytes with every open document, or why no reader would take them: more open texts than a log has room for. The
    /// texts are kept beside it then ([`generation`]).
    bytes: Result<Vec<u8>, Error>,
    /// The same log without the open notebooks, which go to a file of the solver's in a place of their own and only as far
    /// as there is room ([`travel::pack`]).
    log: Log,
    /// The plans with the notes that it leaves out, for an export that the solver wants them in.
    notes: parts::Notes,
    /// What its `workspace` says: how many of the solver's texts it leaves out, and how many locks do not read, if any.
    says: Vec<(&'static str, Value)>,
    /// How many of its layers of locks are closed.
    closed: usize,
    /// The notebooks of the solve, which it has only as far as they are open.
    books: Vec<travel::Book>,
}

/// Why there is no log of the live session.
enum NoLog {
    /// No log can say this solve, which is whole in its journal: one that crossed to Jumble on
    /// under two twist menus, or one with more than the form has room for.
    Unsaid(Error),
    /// The session does not read, or it is no session of this model.
    Unread(Error),
}

impl From<NoLog> for Error {
    fn from(why: NoLog) -> Error {
        let (NoLog::Unsaid(error) | NoLog::Unread(error)) = why;
        error
    }
}

/// What an operation may do without a question first ([`SharedDocuments::agreed`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Agreed {
    /// The file that is there goes.
    pub replace: bool,
    /// The file has none of the solve's closed locks.
    pub without_locks: bool,
}

/// What the live session's log is made of, as the store held it when an answer began.
struct Live {
    model: Model,
    history: Arc<HistoryReader>,
    preferences: Option<String>,
    documents: Vec<OpenDocument>,
    /// The notebooks among them.
    books: Vec<travel::Book>,
}

/// The document service of one session (LP4-14; draft).
pub struct DocumentStore {
    model: Model,
    history: Arc<HistoryReader>,
    files: Arc<dyn Files>,
    /// The session's own files, for its log and its checkpoints; with the documents when the host set none.
    own: Option<Arc<dyn Files>>,
    /// Locked solve directory, absent on standalone native Files adapters.
    private: Option<PathBuf>,
    /// The name of the live session's log and the stem of its checkpoints' names.
    session_file: String,
    /// The session's own log, from the first operation that finds its folder on.
    log: Option<Place>,
    /// The document the live session was last saved as, where it is saved from then on, with the SHA-256 it has there; `None`
    /// while it is written, and after a write that failed.
    saved_as: Option<(Place, Option<String>)>,
    /// [`DocumentStore::exit_by_journal`].
    by_journal: bool,
    /// [`SharedDocuments::agreed`], while such a call runs.
    agreed: Option<Agreed>,
    /// [`DocumentStore::closed_locks`].
    closed: usize,
    preferences: Option<String>,
    documents: BTreeMap<String, Doc>,
    /// The document that the last `new` or `open` gave.
    active: Option<String>,
    drafts: Drafts,
    /// The files whose folder was moved while an export wrote them ([`DocumentStore::moved`]).
    moved: BTreeMap<String, Error>,
    /// [`DocumentStore::set_places`].
    places: Places,
    /// The last number given to an opening or to an edit.
    numbers: u64,
    untitled: u64,
    /// The openings whose saves are under way, by their numbers, and 0 for the live session: one save of each at a time.
    turns: Arc<Queue<u64>>,
    /// One exclusive document job can be live. Only the host pins its input at admission.
    admitted: Option<(String, Result<Source, Error>)>,
    checks: BTreeMap<(String, String), Check>,
    macro_checks: VecDeque<(String, CheckedFile, Result<MacroImportPlan, Error>)>,
    /// The digests of the pictures that were kept since the session opened ([`pictures`]).
    pictures: BTreeSet<String>,
    /// What `saves/places.json` says, as the last one that read or wrote it found it. `None` before that, and while nobody
    /// knows ([`links`]).
    placed: Option<links::Kept>,
    /// Held while that file is changed ([`links`]).
    placing: Arc<Mutex<()>>,
    /// Whose the ids of the saved texts are ([`links::Owners`]).
    owners: std::cell::RefCell<links::Owners>,
    /// What the last look at the files in the box found ([`shelves`]).
    looks: Arc<shelves::Looks>,
    /// How often the open documents changed.
    inventory: u64,
}

impl DocumentStore {
    /// The service of the session whose history `history` reads, saving the live session's log at `session_file`.
    /// `table` is the layer's, which names each row's undo class. The checkpoints are named after `session_file`.
    pub fn new(
        kernel: Arc<Kernel>,
        table: Table,
        history: HistoryReader,
        files: Box<dyn Files>,
        session_file: &str,
    ) -> DocumentStore {
        let _ = place::started();
        DocumentStore {
            model: Model { kernel, table, profile: None, stages: None, modules: None, jumble: None },
            history: Arc::new(history),
            files: Arc::from(files),
            own: None,
            private: None,
            session_file: session_file.to_owned(),
            log: None,
            saved_as: None,
            by_journal: false,
            agreed: None,
            closed: 0,
            preferences: None,
            documents: BTreeMap::new(),
            active: None,
            drafts: Drafts::default(),
            moved: BTreeMap::new(),
            places: Places::default(),
            numbers: 0,
            untitled: 0,
            turns: Arc::default(),
            admitted: None,
            checks: BTreeMap::new(),
            macro_checks: VecDeque::new(),
            pictures: BTreeSet::new(),
            placed: None,
            placing: Arc::default(),
            owners: Default::default(),
            looks: Arc::default(),
            inventory: 0,
        }
    }

    /// The current preferences as canonical JSON text, which every saved log of the session records.
    pub fn set_preferences(&mut self, preferences: Option<String>) {
        if self.preferences != preferences {
            self.inventory += 1;
        }
        self.preferences = preferences;
    }

    pub fn preferences(&self) -> Option<&str> {
        self.preferences.as_deref()
    }

    /// The native profile that MPUlt check and export need.
    pub fn set_native_profile(&mut self, profile: NativeProfile) {
        self.model.profile = Some(profile);
    }

    /// The limits of a stage in the host's own view, which the compile of an open script keeps as the host's editor does
    /// (RPI.70, RPI.71). Without them a stage is checked as a module is.
    pub fn set_stage_limits(&mut self, limits: c600_editor::StageLimits) {
        self.model.stages = Some(limits);
    }

    /// Where the compile of a script or a cell finds what its imports name besides the shipped modules: the solver's copies and
    /// their library, as the host has them at that moment. Without it an import of one is a problem.
    pub fn set_modules(&mut self, modules: Modules) {
        self.model.modules = Some(modules);
    }

    /// The engine of the pinned twist menu, with which a log that has steps with Jumble on is checked. Without it such a log
    /// binds no state.
    pub fn set_jumble_engine(&mut self, engine: Option<JumbleEngine>) {
        self.model.jumble = engine;
    }

    /// Keeps the live session's log and its recovery checkpoints in `own`, apart from the documents, so that no document
    /// names them. Only `file.document.save_as` of the live session puts its log among the documents.
    pub fn set_session_files(&mut self, own: Box<dyn Files>) {
        self.private = self.history.source().ok().and_then(|s| s.root().map(Path::to_owned));
        self.own = Some(Arc::from(own));
    }

    /// Takes every place from `places`, the host's one table, so that a file has one owner among all its sessions, the
    /// work of an ended one included. Without it the store has a table of its own.
    pub fn set_places(&mut self, places: Places) {
        self.places = places;
    }

    /// Lets a session of which no log can be made, as one that would be larger than any reader takes, exit with its journal
    /// alone (K2 P3; W13): for a host whose session keeps its journal in a lasting folder. The answer says why as `no_log`,
    /// `{"file", "code", "message"}`, with the file that the solver chose for the log, or null. When the solve has its own
    /// folder (`set_session_files`), unsaved documents are kept in `saves/` as texts generations; otherwise unsaved documents
    /// stop the exit.
    pub fn exit_by_journal(&mut self) {
        self.by_journal = true;
    }

    /// How many closed layers of locks the export that [`SharedDocuments::agreed`] ran last would have left behind, where it
    /// was refused for them, and 0 otherwise.
    pub fn closed_locks(&self) -> usize {
        self.closed
    }

    /// Whether the caller asks the solver about what `yes` says and has no yes yet.
    fn asks(&self, yes: fn(&Agreed) -> bool) -> bool {
        self.agreed.as_ref().is_some_and(|agreed| !yes(agreed))
    }

    /// Where the live session's log is saved.
    pub fn session_file(&self) -> &str {
        self.saved_as.as_ref().map_or(&self.session_file, |(place, _)| &place.name)
    }

    /// The open documents other than the live session, by id.
    pub fn open_documents(&self) -> Vec<&str> {
        self.documents.keys().map(String::as_str).collect()
    }

    /// The document that the last `file.document.new` or `.open` gave, while it is open.
    pub fn active(&self) -> Option<&str> {
        self.active.as_deref()
    }

    /// How many open documents have changes that no file holds, or that no file may hold, while a save of them is under way.
    pub fn unsaved(&self) -> usize {
        self.documents.values().filter(|doc| doc.dirty()).count()
    }

    /// An open document as the host's tabs and its editor have it ([`DocumentStore::listed`]) and its contents: `contents`
    /// is null when the bytes are not UTF-8, and `readable` is false then.
    pub fn document(&self, document: &str) -> Result<Value, Error> {
        let doc = self.documents.get(document).ok_or_else(|| no_document(document))?;
        let contents = std::str::from_utf8(&doc.contents).ok();
        Ok(filled(self.listed(document)?, [("contents", contents.map_or(Value::Null, text))]))
    }

    /// An open document as every answer tells it ([`DocumentStore::told`]) and what only the host's window is told: a document
    /// that came back without its file has that one's name as `detached`, and `place` says why a document has no file, or
    /// none that has its text. `state` is `folder`, `file`, `changed`, `held` or `unknown` ([`links`]), and `path` the whole
    /// path of a file that it does not have now, or null. Such a path goes into no receipt, log or backup.
    pub fn listed(&self, document: &str) -> Result<Value, Error> {
        let doc = self.documents.get(document).ok_or_else(|| no_document(document))?;
        let mut answer = self.told(Some(document), None);
        if let Some(name) = &doc.detached {
            answer = filled(answer, [("detached", text(name))]);
        }
        if let Some(state) = doc.note.or(doc.detached.as_ref().map(|_| links::UNKNOWN)) {
            let path = doc.link.as_deref().map_or(Value::Null, text);
            answer = filled(answer, [("place", json::object([("state", text(state)), ("path", path)]))]);
        }
        Ok(answer)
    }

    /// The identity that an editor can act on. The live session has a file but no numbered text.
    pub fn mark(&self, document: &str) -> Option<Value> {
        if document != SESSION_DOCUMENT && !self.documents.contains_key(document) {
            return None;
        }
        let mut mark = self.told(Some(document), None);
        if let Value::Object(fields) = &mut mark {
            fields.retain(|key, _| matches!(key.as_str(), "document" | "number" | "edit" | "sha256" | "file"));
        }
        Some(mark)
    }

    /// The open scripts with a text that no file has for certain: whether it has a file, and that one's name or its own.
    pub fn unsaved_scripts(&self) -> Vec<(bool, String)> {
        let unsaved = self.documents.iter().filter(|(_, doc)| doc.kind == DocumentKind::Script && doc.dirty());
        let name = |(id, doc): (&String, &Doc)| match &doc.file {
            Some(file) => (true, file.name.clone()),
            None => (false, id.clone()),
        };
        unsaved.map(name).collect()
    }

    /// In document-id order, so the comparison also detects a replacement at the same count.
    pub fn unsaved_marks(&self) -> Value {
        Value::Array(
            self.documents
                .iter()
                .filter(|(_, d)| d.dirty())
                .map(|(id, d)| {
                    json::object([
                        ("document", text(id)),
                        ("number", Value::Int(d.number as i64)),
                        ("edit", Value::Int(d.edit as i64)),
                    ])
                })
                .collect(),
        )
    }

    /// A sized edit must not take effect if the caller cannot receive the answer. Compute the exact
    /// proposed answer under the same store lock, including a return to the saved bytes.
    pub fn edit_if(
        &mut self,
        document: &str,
        contents: &[u8],
        accept: impl FnOnce(Value) -> bool,
    ) -> Result<(), Error> {
        let doc = self.documents.get(document).ok_or_else(|| no_document(document))?;
        let digest = sha256_hex(contents);
        let dirty = doc.lacks(&digest);
        let answer = filled(
            self.told(Some(document), None),
            [
                ("sha256", text(&digest)),
                ("dirty", Value::Bool(dirty)),
                ("edit", Value::Int((self.numbers + 1) as i64)),
                ("readable", Value::Bool(std::str::from_utf8(contents).is_ok())),
            ],
        );
        if accept(answer) {
            self.edit(document, contents)?;
        }
        Ok(())
    }

    /// The host editor's change of a document's contents: it becomes dirty until it is saved.
    pub fn edit(&mut self, document: &str, contents: &[u8]) -> Result<(), Error> {
        let number = self.number();
        let doc = self.documents.get_mut(document).ok_or_else(|| no_document(document))?;
        (doc.contents, doc.digest, doc.edit) = (Arc::new(contents.to_vec()), sha256_hex(contents), number);
        Ok(())
    }

    /// What an answer says about the document `document` (K2 P3): its id, the `number` of this opening of it, its kind, its
    /// file (null while it is untitled), its text's digest and number (`edit`), and whether that text is `dirty` and UTF-8
    /// (`readable`). `file` stands for its own file when an operation named another one, and what is not known is null. The
    /// live session is always open and has no text of its own, so it has no number and no edit.
    pub fn told(&self, document: Option<&str>, file: Option<&str>) -> Value {
        let session = document == Some(SESSION_DOCUMENT);
        let doc = document.and_then(|id| self.documents.get(id)).filter(|_| !session);
        let own = match session {
            true => Some(self.session_file()),
            false => doc.and_then(|doc| doc.file.as_ref()).map(|file| file.name.as_str()),
        };
        let kind = match session {
            true => Some(DocumentKind::Log),
            false => doc.map(|doc| doc.kind).or_else(|| file.and_then(kind_of)),
        };
        let sha256 = doc.map(|doc| doc.digest.clone());
        let or_null = |value: Option<Value>| value.unwrap_or(Value::Null);
        json::object([
            ("document", or_null(document.map(text))),
            ("number", or_null(doc.map(|doc| Value::Int(doc.number as i64)))),
            ("kind", or_null(kind.map(|kind| text(kind.name())))),
            ("file", or_null(file.or(own).map(text))),
            ("dirty", or_null(doc.map(|doc| Value::Bool(doc.dirty())))),
            ("sha256", or_null(sha256.as_deref().map(text))),
            ("edit", or_null(doc.map(|doc| Value::Int(doc.edit as i64)))),
            ("readable", or_null(doc.map(|doc| Value::Bool(std::str::from_utf8(&doc.contents).is_ok())))),
        ])
    }

    /// The answer of `file.document.new` or `.open`, which makes `document` the active one: `made` says whether the row made
    /// it or found it open.
    fn gave(&mut self, document: &str, made: bool) -> Value {
        if self.active.as_deref() != Some(document) {
            self.inventory += 1;
        }
        self.active = Some(document.to_owned());
        filled(self.told(Some(document), None), [("made", Value::Bool(made))])
    }

    /// The drafts of the last exit (K2 P3): `back` names the documents that came back, `kept` the files beside the
    /// session's log that keep what could not, and `unread` is null or why the log has not been read so far. After a failed
    /// opening `good` names the files in `saves/` to choose from, and `unreadable`, which is there only when it names one,
    /// those that do not read, `{"file", "code", "message"}` each.
    pub fn drafts(&self) -> Value {
        let names = |names: &[String]| Value::Array(names.iter().map(|name| text(name)).collect());
        let out = json::object([
            ("back", names(&self.drafts.back)),
            ("kept", names(&self.drafts.kept)),
            ("good", names(&self.drafts.good)),
            ("unread", self.drafts.opening.error().or(self.drafts.unseen.as_ref()).map_or(Value::Null, error_json)),
        ]);
        if self.drafts.unreadable.is_empty() {
            out
        } else {
            let unreadable =
                self.drafts.unreadable.iter().map(|(file, e)| filled(error_json(e), [("file", text(file))])).collect();
            filled(out, [("unreadable", Value::Array(unreadable))])
        }
    }

    /// The files that an export wrote to a folder that was moved meanwhile, `{"file", "code", "message"}` each. The export is
    /// done all the same, as its answer said when the file had its name; this can come later, and says that the file is
    /// where the folder went and not where its name leads now.
    pub fn moved(&self) -> Value {
        Value::Array(self.moved.iter().map(|(file, e)| filled(error_json(e), [("file", text(file))])).collect())
    }

    fn number(&mut self) -> u64 {
        self.inventory += 1;
        self.numbers += 1;
        self.numbers
    }

    /// Opens a document under the id `name`, or one made from it while another document has that.
    fn insert(
        &mut self,
        name: &str,
        kind: DocumentKind,
        file: Option<Place>,
        contents: Vec<u8>,
        saved: Option<String>,
    ) -> String {
        let number = self.number();
        let id = self.unused_id(name);
        let digest = sha256_hex(&contents);
        let doc = Doc {
            number,
            kind,
            file,
            detached: None,
            tab: None,
            link: None,
            was: None,
            note: None,
            contents: Arc::new(contents),
            digest,
            edit: number,
            saved,
            sure: true,
        };
        self.documents.insert(id.clone(), doc);
        id
    }

    /// `name`, or one made from it while another document has that.
    fn unused_id(&self, name: &str) -> String {
        let numbered = (2u64..).map(|n| format!("{name}-{n}"));
        let mut names = std::iter::once(name.to_owned()).chain(numbered);
        let free = |id: &String| !id.is_empty() && id != SESSION_DOCUMENT && !self.documents.contains_key(id);
        names.find(free).unwrap_or_default()
    }

    /// The document `document` while it is the opening `number` still.
    fn current(&mut self, document: &str, number: u64) -> Result<&mut Doc, Error> {
        self.documents.get_mut(document).filter(|doc| doc.number == number).ok_or_else(|| no_document(document))
    }

    /// The number of the opening that has the id `document` now, and 0 for the live session.
    fn opening(&self, document: &str) -> Result<u64, Error> {
        if document == SESSION_DOCUMENT {
            return Ok(0);
        }
        self.documents.get(document).map(|doc| doc.number).ok_or_else(|| no_document(document))
    }

    pub fn inventory(&self) -> u64 {
        self.inventory
    }

    fn save_input(&self) -> Result<(Live, Option<generation::Input>), Error> {
        Ok((self.live(), generation::Input::take(self)?))
    }

    fn live(&self) -> Live {
        let documents = self
            .documents
            .iter()
            .map(|(id, doc)| OpenDocument {
                identity: match &doc.file {
                    Some(file) => DocumentIdentity::Path(file.name.clone()),
                    None if doc.saved.is_some() => {
                        DocumentIdentity::Path(doc.detached.clone().unwrap_or_else(|| id.clone()))
                    }
                    None => DocumentIdentity::Untitled(id.clone()),
                },
                kind: doc.kind.name().to_owned(),
                saved: doc.saved.clone(),
                dirty: doc.dirty(),
                contents: (*doc.contents).clone(),
            })
            .collect();
        let (model, history) = (self.model.clone(), self.history.clone());
        Live { model, history, preferences: self.preferences.clone(), documents, books: travel::open(self) }
    }

    /// The session's own files: beside the documents only when the host set none.
    fn own(&self) -> Arc<dyn Files> {
        self.own.as_ref().unwrap_or(&self.files).clone()
    }

    /// The document whose file lies at `at`, the live session or another open one, and that file.
    fn holder(&self, at: &FilePlace) -> Option<(&str, &Place)> {
        let session = self.log.iter().chain(self.saved_as.iter().map(|(place, _)| place));
        let others = self.documents.iter().filter_map(|(id, doc)| Some((id.as_str(), doc.file.as_ref()?)));
        session.map(|place| (SESSION_DOCUMENT, place)).chain(others).find(|(_, place)| place.at.same(at) == Some(true))
    }

    /// Takes the place `at`, which `name` leads to, for `document`, or for an open or an export (`None`). A document that has
    /// it already keeps it; no one else gets it. The session's own log is written by the session's save and exit alone,
    /// which bring back what it holds first ([`restore`]), so no Save As takes it, the live session's included.
    fn take(&self, document: Option<&str>, name: &str, at: FilePlace) -> Result<Place, Error> {
        let refused = |why: &str| Error::new(layer_code::ARGUMENT_FORM, format!("`{name}` is {why}"));
        if self.log.as_ref().is_some_and(|log| log.at.same(&at) == Some(true)) {
            return Err(refused("the session's own log"));
        }
        let at = match self.holder(&at) {
            Some((holder, held)) if document == Some(holder) => held.at.clone(),
            Some(_) => return Err(refused("the file of another open document")),
            None => {
                let taken = self.places.take(at);
                taken.ok_or_else(|| refused("in use by another document, a save or an export"))?
            }
        };
        Ok(Place { name: name.to_owned(), at, notice: Notice::default() })
    }
}

/// `value`, an object, with `fields` in place of its own of these names.
fn filled(mut value: Value, fields: impl IntoIterator<Item = (&'static str, Value)>) -> Value {
    if let Value::Object(held) = &mut value {
        held.extend(fields.into_iter().map(|(name, value)| (name.to_owned(), value)));
    }
    value
}

fn error_json(error: &Error) -> Value {
    json::object([("code", text(error.code)), ("message", text(&error.detail))])
}

fn no_profile() -> Error {
    Error::new(layer_code::ROW_NOT_BUILT, "an MPUlt export needs the host's native profile")
}

fn no_document(document: &str) -> Error {
    Error::new(layer_code::ARGUMENT_FORM, format!("no open document `{document}`"))
}

/// A compiled log's answer: bound to its bytes' SHA-256, and bound to its saved state only when it passed.
fn compiled_json(document: &str, compiled: &Compiled) -> Value {
    let bound = compiled.passed();
    let state = compiled.state().filter(|_| bound).map_or(Value::Null, |s| text(s.digest()));
    let answer = json::object([
        ("document", text(document)),
        ("kind", text(DocumentKind::Log.name())),
        ("sha256", text(compiled.bytes_sha256())),
        ("passed", Value::Bool(bound)),
        ("bound", Value::Bool(bound)),
        ("state", state),
        ("problems", problems_json(compiled.problems())),
    ]);
    // A solve that was saved with Jumble on stands at poses and at no state.
    filled(answer, compiled.poses().filter(|_| bound).map(|poses| ("poses", text(poses))))
}

/// A problem of a script as an answer has it.
fn of_script(found: &scripts::Found) -> [(&'static str, Value); 3] {
    let line = found.line.map_or(Value::Null, |line| Value::Int(line as i64));
    [("code", text(found.code)), ("line", line), ("message", text(&found.message))]
}

/// A script's answer: the editor services diagnose it, a stage under `stages`, and never run it; it binds no state.
/// `sha256` is of the file's bytes; the services read the text with plain line ends, as the editor's field gives it to them
/// (LG1.3). A problem names its `line` in the text, null where it has none there ([`scripts`]).
fn script_json(document: &str, contents: Vec<u8>, model: &Model) -> Value {
    let sha256 = sha256_hex(&contents);
    let (passed, problems) = scripts::diagnosed(contents, model.stages.as_ref(), &model.stands());
    let problems = problems.iter().map(|one| json::object(of_script(one))).collect();
    json::object([
        ("document", text(document)),
        ("kind", text(DocumentKind::Script.name())),
        ("sha256", text(&sha256)),
        ("passed", Value::Bool(passed)),
        ("bound", Value::Bool(false)),
        ("state", Value::Null),
        ("problems", Value::Array(problems)),
    ])
}

/// A notebook's answer: its text is read as one, and each script cell is diagnosed as a script is ([`script_json`]). Nothing
/// runs, and no state is bound. A problem names its `cell` and its `line`, each null where there is none: the line in the
/// cell's script, or in the file where the text is no notebook, which is then the only problem.
fn notebook_json(document: &str, contents: Vec<u8>, model: &Model) -> Value {
    let (sha256, stands) = (sha256_hex(&contents), model.stands());
    let problems = match notebook::read(&contents) {
        Err(problem) => vec![pictures::problem_json(&problem)],
        Ok(notebook) => {
            let mut problems = Vec::new();
            for (at, cell) in notebook.cells().iter().enumerate() {
                let notebook::Body::Script { text: source, .. } = &cell.body else { continue };
                let (_, found) = scripts::diagnosed(source.clone().into_bytes(), model.stages.as_ref(), &stands);
                let at = json::object([("cell", Value::Int(at as i64 + 1))]);
                problems.extend(found.iter().map(|one| filled(at.clone(), of_script(one))));
            }
            problems
        }
    };
    json::object([
        ("document", text(document)),
        ("kind", text(DocumentKind::Notebook.name())),
        ("sha256", text(&sha256)),
        ("passed", Value::Bool(problems.is_empty())),
        ("bound", Value::Bool(false)),
        ("state", Value::Null),
        ("problems", Value::Array(problems)),
    ])
}

impl Live {
    /// How many of the documents that it holds are unsaved. What is written and this are of one moment.
    fn unsaved(&self) -> usize {
        self.documents.iter().filter(|doc| doc.dirty).count()
    }

    fn log(self) -> Result<Log, NoLog> {
        self.log_and_more().map(|(log, ..)| log)
    }

    /// The log, the notebooks of the solve ([`travel`]), and the notes of its plans.
    fn log_and_more(self) -> Result<(Log, Vec<travel::Book>, parts::Notes), NoLog> {
        let (history, notes) = (self.history.history(), self.history.notes());
        // A reader keeps the journal open and its session locked, so it goes as soon as it has read.
        drop(self.history);
        let (kernel, table) = (&self.model.kernel, &self.model.table);
        let history = history.and_then(|history| sound(kernel, &history).map(|()| history)).map_err(NoLog::Unread)?;
        let (mut log, plan_notes) = noted_log(kernel, table, &history, &notes).map_err(NoLog::Unsaid)?;
        log.preferences = self.preferences;
        log.documents = self.documents;
        Ok((log, travel::all(self.books, travel::boxed(&history.transactions)), plan_notes))
    }

    fn written(self) -> Result<Written, NoLog> {
        let (mut log, books, notes) = self.log_and_more()?;
        let bytes = c600_log::write(&log).map_err(from_problem);
        log.documents.retain(|one| DocumentKind::named(&one.kind) != Some(DocumentKind::Notebook));
        Ok(Written {
            bytes,
            says: LEAVES.iter().filter_map(|what| Some((*what, log.workspace.get(what)?.clone()))).collect(),
            closed: log.solve.layers.values().filter(|layer| layer.on).count(),
            books,
            notes,
            log,
        })
    }

    fn bytes(self) -> Result<Vec<u8>, NoLog> {
        self.written()?.bytes.map_err(NoLog::Unsaid)
    }
}

impl Model {
    /// Compiles the bytes of a log, its steps with Jumble on under the pinned menu.
    fn compile(&self, bytes: &[u8]) -> Compiled {
        compile_with(&self.kernel, self.jumble.as_ref().map(jumble::Engine).as_ref(), bytes)
    }

    /// The live session's log `bytes` in `format`.
    fn export(&self, bytes: Vec<u8>, format: LogFormat, zipped: bool) -> Result<Vec<u8>, Error> {
        match format {
            LogFormat::Log => Ok(bytes),
            LogFormat::C600 => {
                if let Ok(log) = c600_log::read(&bytes) {
                    if log.start != Start::Solved {
                        return Err(Error::new(
                            c600_log::code::PERSISTENCE_FORMAT,
                            "payload.log.start: a 0.4 proof log starts at the solved state",
                        ));
                    }
                    let (mut events, mut total) = (0usize, 0u64);
                    for entry in log.line(log.saved.moves.as_deref()) {
                        match &entry.action {
                            MoveAction::Commit(c) => {
                                events += 1;
                                total = total.saturating_add(c.primitive_count);
                            }
                            MoveAction::PartialUndo(u) if u.keep > 0 => {
                                events += 1;
                                total = total.saturating_add(u.keep);
                            }
                            _ => continue,
                        }
                        if events > c600::MAX_TRANSACTIONS {
                            return Err(Error::new(
                                c600_log::code::PERSISTENCE_SIZE,
                                "events: Interactive import is capped at 10,000 transactions; this history cannot be written as an importable C600 log. Make a session backup instead.",
                            ));
                        }
                        if total > c600::MAX_PRIMITIVES {
                            return Err(Error::new(
                                c600_log::code::PERSISTENCE_SIZE,
                                "events: Interactive import exceeds 2,000,000 primitive moves; this history cannot be written as an importable C600 log. Make a session backup instead.",
                            ));
                        }
                    }
                }
                let compression = if zipped { Compression::Gzip } else { Compression::None };
                c600::export(&self.kernel, &self.compile(&bytes), compression).map_err(from_problem)
            }
            LogFormat::Mpult => {
                let profile = self.profile.as_ref().ok_or_else(no_profile)?;
                mpult::export(&self.kernel, profile, &self.compile(&bytes), None).map_err(from_problem)
            }
        }
    }

    /// The check of `file`, whose bytes are `bytes`, and its answer.
    fn check(&self, file: &str, bytes: &[u8]) -> Result<(CheckedFile, Check, Value), Error> {
        let sha256 = sha256_hex(bytes);
        let checked = CheckedFile { file: file.to_owned(), sha256: sha256.clone() };
        // The notebooks that an import would bring. Where there is no import, none of them comes.
        let mut books = Vec::new();
        let (format, problems, state, poses, plan) = match self.compile_file(file, bytes) {
            Ok((format, compiled)) => {
                let plan = match compiled.log().filter(|_| compiled.passed()) {
                    // An import is one commit of the standard puzzle's turns, and no such word is known for this way.
                    Some(log) if leads_through_jumble(log) => {
                        let why =
                            "the way to the saved step leads through Jumble, which an import cannot take over; a \
                                   backup of the session brings such a solve back";
                        Some(Err(Error::new(BRANCH_PATH_UNPROVED, why)))
                    }
                    Some(log) => {
                        let plan = compiled.state().map(|state| self.plan(checked.clone(), log, state)).transpose()?;
                        books = plan.as_ref().map(|_| travel::carried(log)).unwrap_or_default();
                        plan.map(Ok)
                    }
                    None => None,
                };
                let state = compiled.state().filter(|_| plan.is_some()).map(|state| state.digest().to_owned());
                let poses = compiled.poses().filter(|_| plan.is_some()).map(str::to_owned);
                (Some(format), compiled.problems().to_vec(), state, poses, plan)
            }
            Err(problem) => (format_of(file), vec![problem], None, None, None),
        };
        let passed = plan.is_some();
        let problem = problems.first().map(|p| (p.code, format!("{}: {}", p.at, p.message)));
        let problem = match (passed, problem) {
            (false, None) => Some((code::PERSISTENCE_FORMAT, "the check did not pass".to_owned())),
            (_, problem) => problem,
        };
        let answer = json::object([
            ("file", text(file)),
            ("sha256", text(&sha256)),
            ("format", format.map_or(Value::Null, |f| text(f.name()))),
            ("passed", Value::Bool(passed)),
            ("state", state.map_or(Value::Null, Value::String)),
            ("problems", problems_json(&problems)),
        ]);
        let answer = filled(answer, poses.as_deref().map(|poses| ("poses", text(poses))));
        let answer = match &plan {
            Some(Ok(plan)) => joined(filled(answer, plan.left_out.told()), books),
            Some(Err(why)) => filled(answer, [("no_import", error_json(why))]),
            None => answer,
        };
        let problems = problems.len().max(usize::from(!passed));
        Ok((checked, Check { passed, problem, problems, plan }, answer))
    }
    /// A log in any format this service reads, as `c600-log` compiles it.
    fn compile_file(&self, file: &str, bytes: &[u8]) -> Result<(LogFormat, Compiled), Problem> {
        let format = format_of(file).ok_or_else(|| {
            Problem::new(code::PERSISTENCE_FORMAT, c600_log::Gate::Format, file, "not a log, 0.4 or MPUlt file name")
        })?;
        let log = match format {
            LogFormat::Log => {
                let compiled = self.compile(bytes);
                // An import takes the turns over and leaves the locks in the file, so the solver would lose a closed one
                // without noticing.
                if compiled.log().is_some_and(|log| log.solve.layers.values().any(|layer| layer.on)) {
                    let why = "the solve has a closed lock, which this version cannot take over";
                    let version = c600_log::code::PERSISTENCE_VERSION;
                    return Err(Problem::new(version, c600_log::Gate::Format, "extensions", why));
                }
                return Ok((format, compiled));
            }
            LogFormat::C600 => c600::import(&self.kernel, bytes)?,
            LogFormat::Mpult => match &self.profile {
                Some(profile) => mpult::import(&self.kernel, profile, bytes)?,
                None => {
                    return Err(Problem::new(
                        layer_code::ROW_NOT_BUILT,
                        c600_log::Gate::Interchange,
                        file,
                        "an MPUlt log needs the host's native profile",
                    ))
                }
            },
        };
        Ok((format, self.compile(&c600_log::write(&log)?)))
    }

    /// The import's plan from a passed compile: the line from the log's start to its saved cursor in the kernel's
    /// steps, a partial undo as the kept letters of its entry.
    fn plan(&self, checked: CheckedFile, log: &Log, state: &Snapshot) -> Result<ImportPlan, Error> {
        let start = match &log.start {
            Start::Solved => self.kernel.solved(),
            Start::Labels(labels) => self.kernel.state_from_labels(labels.clone()).ok_or_else(|| {
                Error::new(code::PERSISTENCE_FORMAT, "the log's start labels are not a state of the model")
            })?,
        };
        let mut line = Vec::new();
        for entry in log.line(log.saved.moves.as_deref()) {
            match &entry.action {
                MoveAction::Commit(commit) => line.extend(commit.recipe.as_array().into_iter().flatten().cloned()),
                MoveAction::PartialUndo(undo) => {
                    let Some(MoveAction::Commit(commit)) = log.node(&undo.entry).map(|e| &e.action) else {
                        return Err(Error::new(code::PERSISTENCE_FORMAT, "a partial undo names no commit"));
                    };
                    let letters = self.kernel.letters(&self.kernel.recipe(&commit.recipe)?)?;
                    let kept = letters.iter().take(undo.keep as usize).map(|&m| Value::Int(i64::from(m))).collect();
                    line.push(json::object([("kind", text("word")), ("moves", Value::Array(kept))]));
                }
                _ => {}
            }
        }
        Ok(ImportPlan {
            checked,
            model: log.identity.model_id.clone(),
            start: start.digest().to_owned(),
            line: Value::Array(line),
            state: state.digest().to_owned(),
            preferences: log.preferences.clone(),
            left_out: left_out(log),
        })
    }
}

/// Whether a step with Jumble on, a crossing or an exit is on the line to the saved step.
fn leads_through_jumble(log: &Log) -> bool {
    c600_log::jumble::stands_in(log.line(log.saved.moves.as_deref()))
}

/// What an import leaves in `log`.
fn left_out(log: &Log) -> LeftOut {
    let (parts, records) = (&log.solve, summary::records(log));
    // A recording has its work sheet under one prefix and its script under another.
    let of = |kinds: &[&str]| {
        let names = records.iter().filter_map(|name| kinds.iter().find_map(|kind| name.strip_prefix(kind)));
        names.collect::<BTreeSet<_>>().len()
    };
    let lines = parts.lines.iter().map(|line| &line.line).chain(parts.stands.iter().map(|stands| &stands.line));
    LeftOut {
        goals: parts.goals.len(),
        lines: lines.collect::<BTreeSet<_>>().len(),
        stretches: parts.stretches.len(),
        plans: parts.plans.len(),
        layers: parts.layers.values().filter(|layer| !layer.on).count(),
        macros: of(&["macro/"]),
        sets: of(&["set/"]),
        blocks: of(&["block/"]),
        filters: of(&["filter/saved/"]),
        recordings: of(&["draft/recording/", "source/recording/"]),
    }
}

fn kind_of(file: &str) -> Option<DocumentKind> {
    if file.ends_with(LOG_SUFFIX) {
        Some(DocumentKind::Log)
    } else if file.ends_with(SCRIPT_SUFFIX) {
        Some(DocumentKind::Script)
    } else {
        let name = file.rsplit('/').next().unwrap_or(file);
        let notebook = name.ends_with(notebook::SUFFIX) && notebook::pictures_folder(name).is_some();
        notebook.then_some(DocumentKind::Notebook)
    }
}

/// How many bytes a file of this name can have to be read: what its kind takes, and a log's for every other name.
fn most(file: &str) -> usize {
    match (format_of(file), kind_of(file)) {
        (Some(LogFormat::C600), _) => c600::MAX_LOG_BYTES,
        (Some(LogFormat::Mpult), _) => mpult::MAX_LOG_BYTES,
        (_, Some(DocumentKind::Script)) => crate::persist::codec::bounds("source_bytes").1 as usize,
        (_, Some(DocumentKind::Notebook)) => notebook::MAX_BYTES,
        _ => c600_log::wire::RECORD_STORED,
    }
}

fn format_of(file: &str) -> Option<LogFormat> {
    if file.ends_with(LOG_SUFFIX) {
        Some(LogFormat::Log)
    } else if C600_SUFFIXES.iter().any(|suffix| file.ends_with(suffix)) {
        Some(LogFormat::C600)
    } else if file.ends_with(MPULT_SUFFIX) {
        Some(LogFormat::Mpult)
    } else {
        None
    }
}

// ----- the operations -----

/// How an operation reaches the store: only while it takes what it needs and records what came of it, and never while it
/// reads or writes a file, so that no one who shares the store waits for a file (K2 P3).
trait Held {
    fn with<T>(&mut self, f: impl FnOnce(&mut DocumentStore) -> Result<T, Error>) -> Result<T, Error>;

    fn input(&mut self, document: &str) -> Result<Source, Error>
    where
        Self: Sized,
    {
        source(self, document)
    }

    /// Called once by a long answer, before it writes a file or keeps a check: an error when its job was stopped, and
    /// otherwise the job can be stopped no more.
    fn decide(&mut self) -> Result<(), Error> {
        Ok(())
    }

    /// Called by a long answer as soon as the file that it writes has its name, with what it will answer.
    fn tell(&mut self, _answer: &Value) {}

    /// What [`Documents::opened`] answers.
    fn opened(&self) -> Vec<Opened>;
}

impl Held for DocumentStore {
    fn opened(&self) -> Vec<Opened> {
        shelves::opened(self)
    }

    fn with<T>(&mut self, f: impl FnOnce(&mut DocumentStore) -> Result<T, Error>) -> Result<T, Error> {
        f(self)
    }
}

fn busy(detail: &str) -> Error {
    Error::new(layer_code::LANE_FULL, detail)
}

/// Runs `work` in the turn of the opening `number`, or of the live session (0), after the save of it that is under way:
/// saves of one document run one after the other. It is refused as busy when that takes too long ([`PATIENCE`]).
fn in_turn<H: Held, T>(held: &mut H, number: u64, work: impl FnOnce(&mut H) -> Result<T, Error>) -> Result<T, Error> {
    let turns = held.with(|store| Ok(store.turns.clone()))?;
    let turn = turns.enter(number, |one, other| one == other, PATIENCE);
    let _turn = turn.ok_or_else(|| busy("a save of this document is under way"))?;
    work(held)
}

/// [`in_turn`] for a thread that nobody waits for: it looks again for as long as the save goes on and the session is open.
fn after_saves<H: Held, T>(
    held: &mut H,
    number: u64,
    work: impl FnOnce(&mut H) -> Result<T, Error>,
) -> Result<T, Error> {
    loop {
        let turns = held.with(|store| Ok(store.turns.clone()))?;
        let turn = turns.enter(number, |one, other| one == other, PATIENCE);
        if turn.is_some() {
            return work(held);
        }
    }
}

/// Resolve the private name independently of any document. An absent folder grants no ownership.
fn claim(held: &mut impl Held, make: bool) -> Result<Option<Place>, Error> {
    let (files, name, log) = held.with(|s| Ok((s.own(), s.session_file.clone(), s.log.clone())))?;
    if log.is_some() {
        return Ok(log);
    }
    let at = if make { files.place(&name, true).map(Some) } else { files.existing(&name) };
    held.with(|s| {
        if s.log.is_some() {
            return Ok(s.log.clone());
        }
        let claim = at.and_then(|at| {
            at.map(|at| {
                let at = s
                    .places
                    .take(at)
                    .ok_or_else(|| Error::new(layer_code::ARGUMENT_FORM, format!("`{name}` is in use")))?;
                Ok(Place { name, at, notice: Notice::default() })
            })
            .transpose()
        });
        s.log = claim?;
        Ok(s.log.clone())
    })
}

/// Resolve both names before admission. Ownership and the first attempt to take the
/// opening's turn are made together under the store lock.
fn destination(held: &mut impl Held, files: &dyn Files, name: &str) -> Result<FilePlace, Error> {
    let at = files.place(name, true)?;
    claim(held, false)?;
    held.with(|s| match name == s.session_file {
        true => Err(Error::new(layer_code::ARGUMENT_FORM, format!("`{name}` is the session's own log"))),
        false => Ok(at),
    })
}

/// Refuses the place `name`, which its new owner has by now, when it is to be `new` and a file is there
/// ([`SharedDocuments::asking`]).
fn unused(files: &dyn Files, name: &str, new: bool) -> Result<(), Error> {
    if new && files.exists(name)? {
        let detail = format!("`{name}` is there already, and nobody said that it is to be replaced");
        return Err(Error::new(layer_code::CONFIRMATION_REQUIRED, detail));
    }
    Ok(())
}

fn create(held: &mut impl Held, kind: DocumentKind) -> Result<Value, Error> {
    held.with(|store| {
        let contents = match kind {
            DocumentKind::Log => {
                let kernel = &store.model.kernel;
                let empty = Log::new(kernel.identity(), kernel.solved().digest());
                c600_log::write(&empty).map_err(from_problem)?
            }
            DocumentKind::Script => Vec::new(),
            DocumentKind::Notebook => {
                let empty = notebook::Notebook::new("");
                notebook::write(&empty.map_err(|e| Error::new(code::PERSISTENCE_FORMAT, e.to_string()))?)
            }
        };
        let name = loop {
            store.untitled += 1;
            let name = format!("untitled-{}", store.untitled);
            // A draft that came back may have the name.
            if !store.documents.contains_key(&name) {
                break name;
            }
        };
        let id = store.insert(&name, kind, None, contents, None);
        Ok(filled(store.gave(&id, true), [("untitled", Value::Bool(true))]))
    })
}

/// Opens `file`, or gives the open document whose file it is. The live session is one, once it was saved as a document.
/// `work`, after which a document has `file`: the name of its folder is kept before the box can say it ([`links::remember`]).
fn in_its_folder<H: Held>(
    held: &mut H,
    file: &str,
    work: impl FnOnce(&mut H) -> Result<Value, Error>,
) -> Result<Value, Error> {
    let answer = work(held)?;
    links::remember(held, file);
    Ok(answer)
}

fn open(held: &mut impl Held, file: &str) -> Result<Value, Error> {
    let Some(kind) = kind_of(file) else {
        return Err(Error::new(layer_code::ARGUMENT_FORM, format!("`{file}` is not a log, a script or a notebook")));
    };
    let files = held.with(|store| Ok(store.files.clone()))?;
    let at = files.place(file, false)?;
    claim(held, false)?;
    // One look at the store gives the file's document, or gives this open the place.
    // A document that had this file when the session was last kept has it again.
    let path = files.whole_path(file);
    let back = |store: &DocumentStore| {
        let mut docs = store.documents.iter();
        docs.find(|(_, doc)| doc.link.is_some() && doc.link == path).map(|(id, doc)| (id.clone(), doc.number))
    };
    let place = held.with(|store| match store.holder(&at).map(|(document, _)| document.to_owned()) {
        None => store.take(None, file, at).map(|place| Ok((place, back(store)))),
        Some(document) if document == SESSION_DOCUMENT => {
            let saved = store.saved_as.as_ref().and_then(|(_, sha256)| sha256.clone());
            Ok(Err((Value::Null, Some((store.live(), saved)))))
        }
        Some(document) => Ok(Err((store.gave(&document, false), None))),
    })?;
    let place = match place {
        Ok((place, Some((document, number)))) => {
            links::attach(held, files.as_ref(), &document, number, place)?;
            return held.with(|store| Ok(store.gave(&document, false)));
        }
        Ok((place, None)) => place,
        Err((answer, None)) => return Ok(answer),
        Err((_, Some((live, saved)))) => {
            let own = held.with(|store| Ok(store.own()))?;
            let (bytes, _) = travel::pack(files.as_ref(), own.as_ref(), &live.written()?, SAVED)?;
            let sha256 = sha256_hex(&bytes);
            let dirty = saved.as_ref() != Some(&sha256);
            return held.with(|store| {
                let fields = [("sha256", text(&sha256)), ("dirty", Value::Bool(dirty))];
                Ok(filled(store.gave(SESSION_DOCUMENT, false), fields))
            });
        }
    };
    pass(Point::Placed);
    let contents = files.read_at(file, &place.at)?;
    pass(Point::Taken);
    held.with(|store| {
        let saved = Some(sha256_hex(&contents));
        let id = store.insert(file, kind, Some(place), contents, saved);
        Ok(store.gave(&id, true))
    })
}

/// Its document has the file since it was opened or saved there, and the live session has its own log from here on.
fn save(held: &mut impl Held, document: &str) -> Result<Value, Error> {
    let number = held.with(|store| store.opening(document))?;
    in_turn(held, number, |held| {
        if document == SESSION_DOCUMENT {
            return save_session(held, None);
        }
        let (files, place) = held.with(|store| {
            let Some(place) = store.current(document, number)?.file.clone() else {
                return Err(Error::new(layer_code::ARGUMENT_FORM, "an untitled document is saved with `save_as`"));
            };
            Ok((store.files.clone(), place))
        })?;
        write_document(held, files.as_ref(), document, number, place, (true, false))
    })
}

/// Reserve the destination and join the opening's queue before taking the snapshot.
fn save_as(held: &mut impl Held, document: &str, destination: &str) -> Result<Value, Error> {
    let session = document == SESSION_DOCUMENT;
    let (files, number, kind) = held.with(|store| {
        let number = store.opening(document)?;
        let kind = if session { DocumentKind::Log } else { store.current(document, number)?.kind };
        Ok((store.files.clone(), number, kind))
    })?;
    if kind_of(destination) != Some(kind) {
        let detail = match session {
            true => "the live session is saved as a `.c600log`",
            false => "the destination names another kind of document",
        };
        return Err(Error::new(layer_code::ARGUMENT_FORM, detail));
    }
    let at = self::destination(held, files.as_ref(), destination)?;
    let turns = held.with(|s| Ok(s.turns.clone()))?;
    // The document that came back without this file has it again, as with an open.
    let path = files.whole_path(destination);
    let (place, turn, own, back, new) = held.with(|s| {
        let back = s.documents.get(document).is_some_and(|doc| doc.link.is_some() && doc.link == path);
        let own = back || s.holder(&at).is_some();
        let place = s.take(Some(document), destination, at)?;
        Ok((place, turns.enter(number, PartialEq::eq, Duration::ZERO), own, back, s.asks(|yes| yes.replace) && !own))
    })?;
    let _turn = turn
        .or_else(|| turns.enter(number, PartialEq::eq, PATIENCE))
        .ok_or_else(|| busy("a save of this document is under way"))?;
    pass(Point::Placed);
    if back {
        links::attach(held, files.as_ref(), document, number, place.clone())?;
    }
    unused(files.as_ref(), destination, new)?;
    if !session {
        return write_document(held, files.as_ref(), document, number, place, (own, new));
    }
    save_session(held, Some(place))
}

/// Keep a save dirty until its bytes are known. A later opening with the same id is independent. The document's own file
/// (`looks`) is written over only while it has what the document read or saved there, or the same text, whatever the caller
/// says: another text in it goes only after the solver was shown it ([`SharedDocuments::choose`]). Another file (`new`) must
/// not be there. A notebook's pictures are in their folder before its text is written ([`pictures`]), and what the file has
/// is looked at again after that, since their copy takes its time.
fn write_document(
    held: &mut impl Held,
    files: &dyn Files,
    document: &str,
    number: u64,
    place: Place,
    (looks, new): (bool, bool),
) -> Result<Value, Error> {
    let notice = Notice::default();
    let place = Place { notice: notice.clone(), ..place };
    let (bytes, edit, saved, sure, from, kind) = held.with(|store| {
        let doc = store.current(document, number)?;
        let from = doc.file.as_ref().map(|file| file.name.clone());
        let snapshot = (doc.contents.clone(), doc.edit, doc.saved.clone(), doc.sure, from, doc.kind);
        doc.sure = false;
        store.inventory += 1;
        Ok(snapshot)
    })?;
    let sha256 = sha256_hex(&bytes);
    pass(Point::Taken);
    let clear = |held: &mut _| {
        let known = [Some(&*sha256), saved.as_deref()];
        let changed = if looks { links::changed(files, &place, known) } else { Ok(false) };
        if changed == Ok(false) {
            return Ok(());
        }
        Held::with(held, |store| {
            store.inventory += 1;
            let doc = store.current(document, number)?;
            doc.sure = sure && changed.is_err();
            changed?;
            doc.note = Some(links::CHANGED);
            let detail = format!("`{}` changed on disk since this document read or saved it", place.name);
            Err(Error::new(layer_code::CONFIRMATION_REQUIRED, detail))
        })
    };
    clear(held)?;
    let put = match kind {
        DocumentKind::Notebook => {
            let put = pictures::put(held, files, &bytes, from.as_deref(), &place, looks);
            let put = put.and_then(|put| match unused(files, &place.name, new) {
                Err(error) => (put.take_back(files, &place), Err(error)).1,
                Ok(()) => Ok(put),
            });
            let put = put.or_else(|error| {
                held.with(|store| {
                    store.inventory += 1;
                    store.current(document, number)?.sure = sure;
                    Err(error)
                })
            })?;
            if let Err(error) = clear(held) {
                put.take_back(files, &place);
                return Err(error);
            }
            Some(put)
        }
        _ => None,
    };
    let before = saved.filter(|_| sure);
    if let Err(error) = files.write_at(place.clone(), &bytes, &mut || ()) {
        // Its text may be there all the same, and names the pictures then.
        if let Some(put) = put {
            put.take_back(files, &place);
        }
        // Only what the file was known to hold before is certain still. A new text in it may not last: its folder was not
        // synced, or was moved. The document stays unsaved then.
        let file = held.with(|store| Ok(store.current(document, number)?.file.clone())).ok().flatten();
        let found = file.and_then(|file| files.digest_at(&file.name, &file.at).ok());
        let _ = held.with(|store| {
            let doc = store.current(document, number)?;
            if found.is_some() && found == before {
                doc.sure = true;
                store.inventory += 1;
            } else if found.as_ref() == Some(&sha256) {
                // These are its own bytes: the next save finds no other program's there.
                doc.saved = found;
            }
            Ok(())
        });
        return Err(error);
    }
    held.with(|store| {
        let file = place.name.clone();
        let written = [("made", Value::Bool(false)), ("sha256", text(&sha256)), ("edit", Value::Int(edit as i64))];
        store.inventory += 1;
        let current = store.current(document, number).map(|doc| {
            (doc.detached, doc.link, doc.was, doc.note) = (None, None, None, None);
            (doc.file, doc.saved, doc.sure) = (Some(place), Some(sha256), true);
        });
        let told = filled(store.told(current.ok().map(|()| document), Some(&file)), written);
        Ok(filled(filled(told, put.iter().flat_map(pictures::Put::told)), notice.told()))
    })
}

/// [`logged`] for a session that has no log, with the reason as `no_log`, and with the file that the solver chose for it and
/// that does not have it.
fn kept_without(held: &mut impl Held, why: &Error, chosen: Option<&str>, notice: &Notice) -> Result<Value, Error> {
    let why = filled(error_json(why), [("file", chosen.map_or(Value::Null, text))]);
    Ok(filled(logged(held, None, notice)?, [("no_log", why)]))
}

/// What an answer says about the live session's log, which was written with these bytes at this file, or nowhere.
fn logged(held: &mut impl Held, written: Option<(&str, &[u8])>, notice: &Notice) -> Result<Value, Error> {
    let written = written.map(|(file, bytes)| (text(file), text(&sha256_hex(bytes)), Value::Bool(false)));
    let (file, sha256, dirty) = written.unwrap_or((Value::Null, Value::Null, Value::Null));
    held.with(|store| {
        let fields = [("made", Value::Bool(false)), ("file", file), ("sha256", sha256), ("dirty", dirty)];
        Ok(filled(filled(store.told(Some(SESSION_DOCUMENT), None), fields), notice.told()))
    })
}

/// A private log records whether it holds drafts. A chosen log becomes the live session's Save destination.
/// Record publication even when the subsequent check finds that the folder moved.
fn write_log(
    held: &mut impl Held,
    place: Place,
    bytes: &[u8],
    drafts: Option<bool>,
    (written, notice): (&mut Vec<Value>, &Notice),
) -> Result<(), Error> {
    let place = Place { notice: notice.clone(), ..place };
    let hash = sha256_hex(bytes);
    let files = held.with(|s| {
        if let Some(dirty) = drafts {
            s.drafts.written_logs.insert(hash.clone(), dirty);
            return Ok(s.own());
        }
        if let Some((_, hash)) = s.saved_as.as_mut().filter(|(p, _)| Arc::ptr_eq(&p.at, &place.at)) {
            *hash = None;
        }
        Ok(s.files.clone())
    })?;
    let done = files.write_at(place.clone(), bytes, &mut || {
        written.push(json::object([("file", text(&place.name)), ("sha256", text(&hash))]));
    });
    // Also after a failure the log can be there, with its drafts.
    let there = done.is_ok() || files.digest_at(&place.name, &place.at).is_ok_and(|found| found == hash);
    held.with(|s| {
        match drafts {
            Some(dirty) if there => (s.drafts.held, s.drafts.seen) = (dirty, Some(hash)),
            None if done.is_ok() => s.saved_as = Some((place, Some(hash))),
            _ => {}
        }
        Ok(())
    })?;
    done
}

/// A session save always commits the very same turn to the document store,
/// including when the log itself goes to a chosen external destination.
fn save_log(
    held: &mut impl Held,
    place: Place,
    bytes: &[u8],
    drafts: Option<bool>,
    snapshot: Option<generation::Input>,
    (written, notice): (&mut Vec<Value>, &Notice),
) -> Result<(), Error> {
    let pending = snapshot.map(|input| input.prepare(drafts.map(|_| bytes))).transpose()?;
    write_log(held, place, bytes, drafts, (written, notice))?;
    if let Some(pending) = pending {
        pending.commit(held, Some(notice))?;
    }
    Ok(())
}

/// `written` as the file that the solver saves the live session as has it, and what the answer says of that.
fn packed(held: &mut impl Held, written: &Written) -> Result<(Vec<u8>, Vec<(&'static str, Value)>), Error> {
    let (files, own) = held.with(|s| Ok((s.files.clone(), s.own())))?;
    travel::pack(files.as_ref(), own.as_ref(), written, SAVED)
}

fn save_session(held: &mut impl Held, destination: Option<Place>) -> Result<Value, Error> {
    let notice = Notice::default();
    let (chosen, journal) =
        held.with(|s| Ok((destination.or_else(|| s.saved_as.as_ref().map(|p| p.0.clone())), s.by_journal)))?;
    generation::require(held, chosen.is_none())?;
    let (live, snapshot) = held.with(|s| s.save_input())?;
    let unsaved = live.unsaved();
    let written = live.written();
    let (place, drafts, (bytes, says)) = match chosen {
        Some(place) => (place, None, packed(held, &written?)?),
        None => match written.and_then(|written| Ok((written.bytes.map_err(NoLog::Unsaid)?, written.says))) {
            Ok(own) => (claim(held, true)?.unwrap(), Some(unsaved > 0), own),
            Err(NoLog::Unsaid(error)) if journal => {
                let Some(input) = snapshot else { return Err(error) };
                pass(Point::Taken);
                input.prepare(None)?.commit(held, Some(&notice))?;
                return kept_without(held, &error, None, &notice);
            }
            Err(why) => return Err(why.into()),
        },
    };
    pass(Point::Taken);
    save_log(held, place.clone(), &bytes, drafts, snapshot, (&mut Vec::new(), &notice))?;
    let answer = logged(held, Some((&place.name, &bytes)), &notice)?;
    Ok(filled(answer, says))
}

/// A draft's name, kind and contents.
type Draft = (String, DocumentKind, Vec<u8>);

/// The bytes of the session's own log, if it is there, for a look or before `writing` over it.
fn own_log(held: &mut impl Held, place: &Place, writing: bool) -> Result<Option<Vec<u8>>, Error> {
    let files = held.with(|s| Ok(s.own()))?;
    let name = &place.name;
    if !files.exists(name)? {
        return Ok(None);
    }
    let bytes = files.read_at(name, &place.at).map_err(|error| {
        // Windows reports access denied when the destination is a directory.
        if writing && place.at.folder.as_ref().is_some_and(|f| f.file(&place.at.name).is_ok_and(|p| p.is_dir())) {
            return unwritten(name, io::ErrorKind::IsADirectory.into());
        }
        error
    })?;
    Ok(Some(bytes))
}

/// Even a nominally clean document must come back if no file has its contents.
fn drafts(held: &mut impl Held, place: &Place, writing: bool) -> Result<(Vec<Draft>, Option<String>), Error> {
    let Some(bytes) = own_log(held, place, writing)? else { return Ok((Vec::new(), None)) };
    let drafts = read_drafts(&bytes);
    let whole = drafts.as_ref().is_some_and(|drafts| drafts.iter().all(Option::is_some));
    let kept = if whole { None } else { Some(keep(held, "unread", &bytes)?) };
    Ok((drafts.into_iter().flatten().flatten().collect(), kept))
}

pub(crate) fn needs_draft(d: &OpenDocument) -> bool {
    d.dirty || d.saved.as_deref() != Some(sha256_hex(&d.contents).as_str())
}

fn read_drafts(bytes: &[u8]) -> Option<Vec<Option<Draft>>> {
    let read = |document: OpenDocument| {
        let (DocumentIdentity::Path(name) | DocumentIdentity::Untitled(name)) = document.identity;
        Some((name, DocumentKind::named(&document.kind)?, document.contents))
    };
    c600_log::read(bytes).ok().map(|log| log.documents.into_iter().filter(needs_draft).map(read).collect())
}

/// A recovery file is created or verified while its place is held. Skip occupied names.
fn keep(held: &mut impl Held, kind: &str, bytes: &[u8]) -> Result<String, Error> {
    let name = held.with(|s| Ok(s.session_file.clone()))?;
    let pfx = format!("{}.{kind}", name.strip_suffix(LOG_SUFFIX).unwrap_or(&name));
    keep_named(held, &pfx, LOG_SUFFIX, kind == "unread", bytes)
}
fn keep_named(held: &mut impl Held, prefix: &str, suffix: &str, dedup: bool, bytes: &[u8]) -> Result<String, Error> {
    let (files, places) = held.with(|s| Ok((s.own(), s.places.clone())))?;
    for number in 1u64.. {
        let name = format!("{prefix}-{number}{suffix}");
        let Some(place) = places.acquire(files.as_ref(), &name)? else { continue };
        if files.create(&place, bytes)? || (dedup && files.digest_at(&name, &place.at)? == sha256_hex(bytes)) {
            return Ok(name);
        }
    }
    unreachable!()
}

/// Takes the drafts out of the session's own log when nothing is unsaved: each was saved or discarded since, and none is to
/// come back. In the session's turn. Without a `notice` to tell it, a folder that confirms nothing is an error.
fn forget(held: &mut impl Held, written: &mut Vec<Value>, notice: Option<&Notice>) -> Result<(), Error> {
    if held.with(|s| Ok(s.private.is_some()))? {
        generation::require(held, false)?;
        let take = |s: &mut DocumentStore| {
            (s.unsaved() == 0 && s.drafts.saved_inventory != s.inventory)
                .then(|| generation::Input::take(s))
                .transpose()
        };
        if let Some(input) = held.with(take)?.flatten() {
            input.prepare(None)?.commit(held, notice)?;
        }
        return Ok(());
    }
    let (files, log) = held.with(|store| {
        let over = store.drafts.held && store.unsaved() == 0;
        Ok((store.own(), store.log.clone().filter(|_| over)))
    })?;
    let Some(place) = log else { return Ok(()) };
    let mut log = c600_log::read(&files.read_at(&place.name, &place.at)?).map_err(from_problem)?;
    log.documents.clear();
    let bytes = c600_log::write(&log).map_err(from_problem)?;
    write_log(held, place, &bytes, Some(false), (written, notice.unwrap_or(&Notice::default())))
}

/// Immutable input of a compile. A live log includes history as of admission,
/// not a reader that can observe later commits. Take the journal outside the documents lock.
#[derive(Clone)]
struct Source {
    kind: DocumentKind,
    bytes: Vec<u8>,
    edit: Value,
}

fn source(held: &mut impl Held, document: &str) -> Result<Source, Error> {
    if document == SESSION_DOCUMENT {
        // What compiles is the solve alone: open texts that are too large for a log do not count here.
        let written = held.with(|store| Ok(store.live()))?.written()?;
        let bytes = written.bytes.or_else(|_| c600_log::write(&written.log).map_err(from_problem))?;
        return Ok(Source { kind: DocumentKind::Log, bytes, edit: Value::Null });
    }
    held.with(|store| {
        let doc = store.documents.get(document).ok_or_else(|| no_document(document))?;
        Ok(Source { kind: doc.kind, bytes: (*doc.contents).clone(), edit: Value::Int(doc.edit as i64) })
    })
}

fn compile_document(held: &mut impl Held, document: &str) -> Result<Value, Error> {
    let model = held.with(|store| Ok(store.model.clone()))?;
    let input = held.input(document)?;
    let answer = match input.kind {
        DocumentKind::Log => compiled_json(document, &model.compile(&input.bytes)),
        DocumentKind::Script => script_json(document, input.bytes, &model),
        DocumentKind::Notebook => notebook_json(document, input.bytes, &model),
    };
    Ok(filled(answer, [("edit", input.edit)]))
}

fn close(held: &mut impl Held, document: &str, discard: bool) -> Result<Value, Error> {
    if document == SESSION_DOCUMENT {
        return Err(Error::new(layer_code::ARGUMENT_FORM, "the live session does not close"));
    }
    held.with(|store| {
        let dirty = store.documents.get(document).ok_or_else(|| no_document(document))?.dirty();
        if dirty && !discard {
            return Err(Error::new(
                layer_code::CONFIRMATION_REQUIRED,
                "a document with unsaved changes closes only with `discard`",
            ));
        }
        let told = store.told(Some(document), None);
        store.inventory += 1;
        store.documents.remove(document);
        store.active.take_if(|active| active == document);
        Ok(filled(told, [("made", Value::Bool(false)), ("discarded", Value::Bool(dirty))]))
    })
}

fn check(held: &mut impl Held, file: &str) -> Result<Value, Error> {
    let (files, model) = held.with(|store| Ok((store.files.clone(), store.model.clone())))?;
    let (checked, check, answer) = model.check(file, &files.read_most(file, most(file))?)?;
    held.decide()?;
    held.with(|store| {
        store.checks.insert((checked.file, checked.sha256), check);
        Ok(answer)
    })
}

/// What an export writes, of the moment of its admission.
#[derive(Clone)]
enum Input {
    /// The live session's log, the form that it is to have, and what goes with it.
    Log(LogFormat, Result<Arc<Written>, Error>, Along),
    /// A file that the layer made (K2 SM-11).
    Made(Arc<Made>),
    /// The certificate of a macro, whose turns are played here (K2 P6.25).
    Certificate(Arc<Certificate>),
    /// A canonical `c600-macro-set` file (K2).
    MacroSet(Arc<Vec<u8>>, usize),
}

/// The issuing store, the agreed conversion and the only name publication can use.
struct Export {
    issuer: Weak<Queue<u64>>,
    place: Place,
    /// Whether no file may be there ([`unused`]), asked at the admission and again before the write.
    new: bool,
    input: Input,
}

fn reserve(held: &mut impl Held, format: LogFormat, destination: &str, along: Along) -> Result<Reserved, Error> {
    held.with(|store| match format {
        LogFormat::Mpult if store.model.profile.is_none() => Err(no_profile()),
        _ => Ok(()),
    })?;
    reserve_for(held, destination, |held| {
        let written = held.with(|s| Ok(s.live()))?.written();
        if let Some(closed) = written.as_ref().ok().map(|log| log.closed).filter(|n| *n > 0 && format != LogFormat::Log)
        {
            held.with(|store| {
                if !store.asks(|yes| yes.without_locks) {
                    return Ok(());
                }
                store.closed = closed;
                let locks = if closed == 1 { "a closed lock" } else { "closed locks" };
                let detail = format!("the solve has {locks}, which only a log ({LOG_SUFFIX}) keeps");
                Err(Error::new(layer_code::CONFIRMATION_REQUIRED, detail))
            })?;
        }
        Ok(Input::Log(format, written.map(Arc::new).map_err(Error::from), along))
    })
}

/// Takes the place first, and then reads what goes there.
fn reserve_for<H: Held>(
    held: &mut H,
    destination: &str,
    input: impl FnOnce(&mut H) -> Result<Input, Error>,
) -> Result<Reserved, Error> {
    let (files, issuer) = held.with(|store| Ok((store.files.clone(), Arc::downgrade(&store.turns))))?;
    let at = self::destination(held, files.as_ref(), destination)?;
    let (place, new) = held.with(|s| Ok((s.take(None, destination, at)?, s.asks(|yes| yes.replace))))?;
    pass(Point::Placed);
    unused(files.as_ref(), destination, new)?;
    let input = input(held)?;
    pass(Point::Taken);
    Ok(Reserved::new(Export { issuer, place, new, input }))
}

fn export(held: &mut impl Held, reserved: &Reserved) -> Result<Value, Error> {
    let (files, own, model, issuer) =
        held.with(|s| Ok((s.files.clone(), s.own(), s.model.clone(), Arc::downgrade(&s.turns))))?;
    let (destination, new, input) = reserved
        .inspect(|e: &Export| e.issuer.ptr_eq(&issuer).then(|| (e.place.name.clone(), e.new, e.input.clone())))
        .flatten()
        .ok_or_else(cancelled)?;
    let (format, bytes, texts) = match input {
        Input::Log(LogFormat::Log, log, with) => {
            let log = log?;
            let (bytes, says) = travel::pack(files.as_ref(), own.as_ref(), &log, with)?;
            (LogFormat::Log.name(), bytes, travel::said(says, travel::notes_told(&log, with.plan_notes)))
        }
        Input::Log(format, log, _) => {
            let log = log?;
            // These forms have no place for a document, so those that are too large for a log do not count here.
            let bytes = log.bytes.clone().or_else(|_| c600_log::write(&log.log).map_err(from_problem))?;
            let bytes = model.export(bytes, format, destination.ends_with(".gz"))?;
            let locks = (log.closed > 0).then(|| ("closed_locks", Value::Int(log.closed as i64)));
            let says = log.says.iter().cloned().chain(locks).chain(travel::no_place(&log));
            (format.name(), bytes, travel::said(says.collect(), travel::notes_told(&log, false)))
        }
        Input::Made(made) => (made.format, made.bytes.clone(), vec![(made.holds.0, Value::Int(made.holds.1 as i64))]),
        Input::Certificate(of) => {
            (c600_command::layer::certificate::FORMAT, of.bytes()?, vec![("turns", Value::Int(of.turns() as i64))])
        }
        Input::MacroSet(bytes, count) => {
            (crate::persist::macro_set::FORMAT_SET, (*bytes).clone(), vec![("macros", Value::Int(count as i64))])
        }
    };
    let fields = [("format", text(format)), ("file", text(&destination)), ("sha256", text(&sha256_hex(&bytes)))];
    let fields = fields.into_iter().chain(texts);
    let mut answer = Value::Object(fields.map(|(key, value)| (key.to_owned(), value)).collect());
    unused(files.as_ref(), &destination, new)?;
    held.decide()?;
    let export = reserved.take().and_then(|e| e.downcast::<Export>().ok()).ok_or_else(cancelled)?;
    let notice = export.place.notice.clone();
    let mut named = false;
    let written = files.write_at(export.place, &bytes, &mut || {
        answer = filled(answer.clone(), notice.told());
        held.tell(&answer);
        named = true;
        pass(Point::Told);
    });
    if !named {
        written?;
    } else {
        let _ = held.with(|store| {
            store.moved.remove(&destination);
            store.moved.extend(written.err().map(|error| (destination, error)));
            Ok(())
        });
    }
    Ok(answer)
}

fn import_plan(held: &mut impl Held, checked: &CheckedFile) -> Result<ImportPlan, Error> {
    let (files, plan) = held.with(|store| {
        let Some(check) = store.checks.get(&(checked.file.clone(), checked.sha256.clone())) else {
            return Err(Error::new(layer_code::RESULT_GONE, "no check of this file and digest"));
        };
        if !check.passed {
            let (code, message) = check.problem.clone().unwrap_or((code::PERSISTENCE_FORMAT, String::new()));
            return Err(Error::new(code, format!("the file's check did not pass: {message}")));
        }
        Ok((store.files.clone(), check.plan.clone().expect("a passed check has its plan, or why there is none")?))
    })?;
    if sha256_hex(&files.read_most(&checked.file, most(&checked.file))?) != checked.sha256 {
        return Err(Error::new(code::DIGEST_MISMATCH, "the file's bytes changed since its check"));
    }
    Ok(plan)
}

fn check_macros(held: &mut impl Held, file: &str, snap: &MacroSnap) -> Result<Value, Error> {
    let (files, model) = held.with(|s| Ok((s.files.clone(), s.model.clone())))?;
    let bytes = files.read_most(file, crate::persist::macro_set::MAX_BYTES)?;
    let (answer, plan) = crate::persist::macro_set::check(file, &bytes, &model.kernel, snap);
    held.decide()?;
    held.with(|s| {
        let checked = CheckedFile { file: file.to_owned(), sha256: sha256_hex(&bytes) };
        s.macro_checks.push_back((snap.check.clone(), checked, plan));
        if s.macro_checks.len() > c600_command::documents::MACRO_CHECKS {
            s.macro_checks.pop_front();
        }
        Ok(answer)
    })
}

/// `file.keymap.check` (ADR-D01.74): the bytes are read once, and the host keeps those when the job completes, not
/// before.
fn check_keys(held: &mut impl Held, file: &str, keys: &dyn KeysInForce) -> Result<Value, Error> {
    let files = held.with(|s| Ok(s.files.clone()))?;
    let bytes = files.read_most(file, keys.limit())?;
    let checked = CheckedFile { file: file.to_owned(), sha256: sha256_hex(&bytes) };
    let answer = filled(keys.check(&bytes)?, [("file", text(file)), ("sha256", text(&checked.sha256))]);
    held.decide()?;
    keys.keep(&checked, &bytes);
    Ok(answer)
}

fn macro_import_plan(held: &mut impl Held, ch: &CheckedFile, check: &str) -> Result<MacroImportPlan, Error> {
    let (files, plan) = held.with(|s| {
        let r = s.macro_checks.iter().find(|(id, file, _)| id == check && file == ch).map(|(_, _, plan)| plan);
        Ok((s.files.clone(), r.ok_or_else(|| Error::new(layer_code::RESULT_GONE, "no check"))?.clone()?))
    })?;
    let b = files.read_most(&ch.file, crate::persist::macro_set::MAX_BYTES)?;
    (sha256_hex(&b) == ch.sha256).then_some(plan).ok_or_else(|| Error::new(code::DIGEST_MISMATCH, "changed"))
}

fn checkpoint(held: &mut impl Held) -> Result<String, Error> {
    in_turn(held, 0, |held| generation::require(held, false))?;
    let bytes = held.with(|s| Ok(s.live()))?.bytes()?;
    keep(held, "checkpoint", &bytes)
}

/// Log the complete inventory. Changes during either write require a fresh snapshot.
fn exit(held: &mut impl Held) -> Result<Value, Error> {
    in_turn(held, 0, |held| {
        generation::require(held, true)?;
        let mut written = Vec::new();
        for _ in 0..3 {
            let notice = Notice::default();
            let ((live, snapshot), generation, journal) =
                held.with(|s| Ok((s.save_input()?, s.inventory, s.by_journal)))?;
            let (open, unsaved) = (live.documents.len(), live.unsaved());
            let log = live.written();
            pass(Point::Taken);
            let report = |error: Error, written: &[Value]| {
                if written.is_empty() {
                    return error;
                }
                Error::new(
                    error.code,
                    format!("{}; written {}", error.detail, Value::Array(written.to_vec()).canonical()),
                )
            };
            let log = match log {
                Ok(log) => Ok(log),
                Err(NoLog::Unsaid(error)) => Err(error),
                Err(why) => return Err(report(why.into(), &written)),
            };
            let mut unwritten = Value::Null;
            // First what is open is kept, in the session's own log or without one.
            let own = match log.as_ref().and_then(|log| log.bytes.as_ref()).map_err(Clone::clone) {
                Ok(bytes) => {
                    let place = claim(held, true)?.unwrap();
                    let file = place.name.clone();
                    save_log(held, place, bytes, Some(unsaved > 0), snapshot, (&mut written, &notice))
                        .map_err(|e| report(e, &written))?;
                    Ok((file, bytes))
                }
                Err(error) if journal => {
                    if let Some(input) = snapshot {
                        if unsaved > 0 || held.with(|s| Ok(s.drafts.saved_inventory != s.inventory))? {
                            input
                                .prepare(None)
                                .and_then(|pending| pending.commit(held, Some(&notice)))
                                .map_err(|e| report(e, &written))?;
                        }
                    } else {
                        if unsaved > 0 {
                            let detail = format!(
                                "this session has no log to keep unsaved documents ({unsaved}): save or close them first"
                            );
                            return Err(report(Error::new(layer_code::CONFIRMATION_REQUIRED, detail), &written));
                        }
                        forget(held, &mut written, Some(&notice)).map_err(|e| report(e, &written))?;
                    }
                    Err(error)
                }
                Err(error) => return Err(report(error, &written)),
            };
            // Then the file that the solver chose. It has the solve also where the open notebooks are too large for a log.
            let chosen = held.with(|s| Ok(s.saved_as.as_ref().map(|p| p.0.clone())))?;
            let mut own = own;
            let name = chosen.as_ref().map(|place| place.name.clone());
            let mut there = None;
            if let (Some(place), Ok(log)) = (chosen, &log) {
                let name = place.name.clone();
                let bytes = packed(held, log);
                // A file that no log can be written for is told as that.
                if own.is_ok() || bytes.is_ok() {
                    let done = bytes.and_then(|(bytes, says)| {
                        write_log(held, place, &bytes, None, (&mut written, &notice))?;
                        Ok((name.clone(), bytes, says))
                    });
                    match done {
                        Ok(done) => there = Some(done),
                        Err(mut e) => {
                            let more = unsaved > 0 || held.with(|s| Ok(s.inventory != generation))?;
                            if more && own.is_ok() {
                                e.detail = format!("could not save `{name}`: {}", e.detail);
                                return Err(report(e, &written));
                            }
                            // An exit tells of one log that is not written: without its own, of the chosen one.
                            match &mut own {
                                Ok(_) => unwritten = filled(error_json(&e), [("file", text(&name))]),
                                Err(why) => *why = e,
                            }
                        }
                    }
                }
            }
            let answer = match (there, own) {
                (None, Err(error)) => kept_without(held, &error, name.as_deref(), &notice)?,
                (there, own) => {
                    let own = own.ok().zip(log.as_ref().ok());
                    let own = own.map(|((file, bytes), log)| (file, bytes.clone(), log.says.clone()));
                    let (file, bytes, says) = there.or(own).expect("one of the two is written");
                    // What a log leaves at home it leaves there every time, and the solve keeps it. A lock that does not
                    // read is news, and so is what came of the notebooks.
                    let news = says.into_iter().filter(|(what, _)| *what != LEFT_OUT);
                    filled(logged(held, Some((&file, &bytes)), &notice)?, news)
                }
            };
            if held.with(|s| Ok(s.inventory == generation))? {
                let answer = filled(answer, [("documents", Value::Int(open as i64)), ("unwritten", unwritten)]);
                return Ok(if written.len() > 1 || (answer.get("file") == Some(&Value::Null) && !written.is_empty()) {
                    filled(answer, [("written", Value::Array(written))])
                } else {
                    answer
                });
            }
        }
        let detail = format!("the documents changed during exit; written {}", Value::Array(written).canonical());
        Err(busy(&detail))
    })
}

// The same implementation for direct calls, the command layer and its worker.
macro_rules! documents {
    ($($holder:ty),*) => {$(
        impl Documents for $holder {
            fn create(&mut self, kind: DocumentKind) -> Result<Value, Error> { create(self, kind) }
            fn open(&mut self, file: &str) -> Result<Value, Error> { in_its_folder(self, file, |held| open(held, file)) }
            fn save(&mut self, id: &str) -> Result<Value, Error> { save(self, id) }
            fn save_as(&mut self, id: &str, name: &str) -> Result<Value, Error> {
                in_its_folder(self, name, |held| save_as(held, id, name))
            }
            fn compile(&mut self, id: &str) -> Result<Value, Error> { compile_document(self, id) }
            fn close(&mut self, id: &str, discard: bool) -> Result<Value, Error> { close(self, id, discard) }
            fn check(&mut self, file: &str) -> Result<Value, Error> { check(self, file) }
            fn summary(&mut self, file: &str) -> Result<Value, Error> { summary::summary(self, file) }
            fn reserve(&mut self, format: LogFormat, name: &str) -> Result<Reserved, Error> {
                reserve(self, format, name, Along::default())
            }
            fn reserve_along(&mut self, format: LogFormat, name: &str, along: Along) -> Result<Reserved, Error> {
                reserve(self, format, name, along)
            }
            fn reserve_made(&mut self, made: Made, name: &str) -> Result<Reserved, Error> {
                reserve_for(self, name, |_| Ok(Input::Made(Arc::new(made))))
            }
            fn reserve_certificate(&mut self, certificate: Certificate, name: &str) -> Result<Reserved, Error> {
                reserve_for(self, name, |_| Ok(Input::Certificate(Arc::new(certificate))))
            }
            fn reserve_macro_export(&mut self, export: MacroExport, name: &str) -> Result<Reserved, Error> {
                let (n, b) = (export.1.len(), crate::persist::macro_set::write(&export.0, &export.1, &export.2)?);
                reserve_for(self, name, |_| Ok(Input::MacroSet(Arc::new(b), n)))
            }
            fn check_macros(&mut self, file: &str, snap: &MacroSnap) -> Result<Value, Error> { check_macros(self, file, snap) }
            fn check_keys(&mut self, file: &str, keys: &dyn KeysInForce) -> Result<Value, Error> {
                check_keys(self, file, keys)
            }
            fn macro_import_plan(&mut self, checked: &CheckedFile, check: &str) -> Result<MacroImportPlan, Error> { macro_import_plan(self, checked, check) }
            fn export_reserved(&mut self, reserved: &Reserved) -> Result<Value, Error> { export(self, reserved) }
            fn import_plan(&mut self, checked: &CheckedFile) -> Result<ImportPlan, Error> { import_plan(self, checked) }
            fn take_notebooks(&mut self, checked: &CheckedFile) -> Value { travel::take_in(self, checked) }
            fn checkpoint(&mut self) -> Result<String, Error> { checkpoint(self) }
            fn exit(&mut self) -> Result<Value, Error> { exit(self) }
            fn opened(&self) -> Vec<Opened> { Held::opened(self) }
        }
    )*};
}

documents!(DocumentStore, SharedDocuments, DocumentWorker);

// ----- one store for the layer, its job thread and the editor -----

/// The command layer, worker and editor share short, memory-only access to a store.
#[derive(Clone)]
pub struct SharedDocuments(Arc<Mutex<DocumentStore>>);

/// Read-only document state plus the editor's in-memory mutations. No mutable store escapes.
pub struct Editor<'a>(&'a mut DocumentStore);

impl std::ops::Deref for Editor<'_> {
    type Target = DocumentStore;
    fn deref(&self) -> &DocumentStore {
        self.0
    }
}

impl Editor<'_> {
    pub fn edit(&mut self, id: &str, contents: &[u8]) -> Result<(), Error> {
        self.0.edit(id, contents)
    }

    /// [`DocumentStore::set_modules`], once the host has the session.
    pub fn set_modules(&mut self, modules: Modules) {
        self.0.set_modules(modules);
    }

    pub fn edit_if(&mut self, id: &str, contents: &[u8], accept: impl FnOnce(Value) -> bool) -> Result<(), Error> {
        self.0.edit_if(id, contents, accept)
    }

    pub fn close(&mut self, id: &str, discard: bool) -> Result<Value, Error> {
        close(self.0, id, discard)
    }

    /// Puts `cell` into its notebook's text: the document as it is then, or `None`, with the text as it was, when the text or
    /// the notebook's file is another than the cell was made for ([`DocumentWorker::picture_cell`] makes it anew). Refused when
    /// the notebook is closed, or its file is known to have another text by now.
    pub fn put_picture_cell(&mut self, cell: &PictureCell) -> Result<Option<Value>, Error> {
        pictures::put_cell(self.0, cell)
    }
}

impl SharedDocuments {
    pub fn new(store: DocumentStore) -> SharedDocuments {
        SharedDocuments(Arc::new(Mutex::new(store)))
    }

    /// A job holds the store weakly and consults `end` before keeping a check or publishing.
    pub fn worker(&self, end: Arc<JobEnd>) -> DocumentWorker {
        DocumentWorker { store: Arc::downgrade(&self.0), end }
    }

    /// Pin compile input at admission. An export carries its input in its reservation.
    pub fn admit(&self, document: &str) {
        let input = source(&mut self.clone(), document);
        self.0.lock().unwrap_or_else(PoisonError::into_inner).admitted = Some((document.to_owned(), input));
    }

    pub fn with<T>(&self, f: impl FnOnce(&mut Editor<'_>) -> T) -> T {
        f(&mut Editor(&mut self.0.lock().unwrap_or_else(PoisonError::into_inner)))
    }

    /// The open document `document` with its text ([`DocumentStore::document`]), and as `disk` what its file has now:
    /// `{"contents", "sha256"}`, `contents` null when the bytes are not UTF-8, or null when there is no file. The document's
    /// `place` is of this look at it. For a document whose file changed, before the solver chooses ([`Self::choose`]).
    pub fn on_disk(&self, document: &str) -> Result<Value, Error> {
        links::look(&mut self.clone(), document)
    }

    /// The solver was shown a document that is `mark` ([`DocumentStore::mark`]) and its file with the digest `sha256`, which
    /// has another text ([`Self::on_disk`]), and goes on with one `version` of the two. No file is written. When the document
    /// or its file is not the one that was shown, nothing is chosen: `KN5:stale.revision_changed`.
    pub fn choose(&self, mark: &Value, sha256: &str, version: Version) -> Result<(), Error> {
        links::choose(&mut self.clone(), mark, sha256, version)
    }

    /// Keeps `bytes` as a picture of the notebook `document` in the session's own files, synced, until a save puts it beside
    /// the notebook. The answer is what the picture's cell has, `{"name", "sha256", "bytes"}`: `name`, or one made from it
    /// (`ring-2.png`) while a cell or a file beside the notebook has that. The text stays as it is; the window puts the cell in
    /// it. Refused, with nothing kept: a document that is no notebook or whose text does not read, a name that is no picture's
    /// ([`c600_editor::notebook::picture_name`]), and a picture of no byte or of more than 16 MiB.
    ///
    /// For a worker, on a clone: up to 16 MiB are hashed, written, synced and read back here. Meanwhile the store is held
    /// for moments only, so that the frame can go on with the documents.
    pub fn add_picture(&self, document: &str, name: &str, bytes: &[u8]) -> Result<Value, Error> {
        pictures::add(&mut self.clone(), document, name, bytes)
    }

    /// The picture that a cell of the notebook `document` has under `name`: its state, and its bytes where it reads. It is read
    /// from the folder beside the notebook or from the session's own files, and a name that no cell has is refused. For a
    /// worker as well, as [`Self::add_picture`].
    pub fn picture(&self, document: &str, name: &str) -> Result<(PictureState, Vec<u8>), Error> {
        pictures::picture(&mut self.clone(), (document, None), name, None)
    }

    /// Looks which of `files`, those in the box, are on the disk now, and which pictures the notebooks among them have, on a
    /// thread of its own ([`DocumentStore::in_the_box`] tells it). One look runs at a time; the newest list that is asked for
    /// meanwhile is looked at after it.
    pub fn look_at(&self, files: Vec<String>) {
        let (through, looks) = self.with(|s| (s.files.clone(), s.looks.clone()));
        shelves::look_at(through, &looks, files);
    }

    /// Whether a look at the files in the box is under way.
    pub fn looking(&self) -> bool {
        self.with(|s| s.looks.clone()).running()
    }

    /// Runs `work`, in which a Save As and an export do not write over a file that is there and that their document does not
    /// have: they are refused with `KN5:input.confirmation_required` and write nothing. For a caller that asks the solver
    /// first. A file that comes to be there before an admitted export writes ends its job with the same code. A document's own
    /// file is not asked about here: while another program's text is in it, every save of the document is refused with that
    /// code ([`Self::choose`]).
    pub fn asking<T>(&self, work: impl FnOnce() -> T) -> T {
        self.agreed(Agreed { replace: false, without_locks: true }, work)
    }

    /// [`Self::asking`] with what the solver said yes to already. Without a yes to it, an export in a form that has no locks is
    /// refused in the same way while a layer of them is closed ([`DocumentStore::closed_locks`]).
    pub fn agreed<T>(&self, agreed: Agreed, work: impl FnOnce() -> T) -> T {
        struct Asks<'a>(&'a SharedDocuments);
        impl Drop for Asks<'_> {
            fn drop(&mut self) {
                self.0.with(|s| s.0.agreed = None);
            }
        }
        self.with(|s| (s.0.agreed, s.0.closed) = (Some(agreed), 0));
        let _asks = Asks(self);
        work()
    }

    pub fn session(&self) -> Result<Log, Error> {
        self.with(|s| s.live()).log().map_err(Error::from)
    }

    /// Brings back the texts of the session's last save ([`DocumentStore::drafts`]) and looks at its log, before anything is
    /// written. When either does not read now, the next save or exit tries again, and writes nothing before. After a stop
    /// or an uncertain selection only another call goes on.
    pub fn restore(&self) -> Result<(), Error> {
        self.restore_with_menu(None)
    }

    pub fn recover(&self) -> Result<(), Error> {
        self.recover_with_menu(None)
    }

    /// For the end of the session: takes the drafts that its log still holds out of it, once nothing is unsaved.
    pub fn forget(&self) -> Result<(), Error> {
        in_turn(&mut self.clone(), 0, |s| forget(s, &mut Vec::new(), None))
    }
}

impl Held for SharedDocuments {
    fn opened(&self) -> Vec<Opened> {
        shelves::opened(&self.0.lock().unwrap_or_else(PoisonError::into_inner))
    }

    fn with<T>(&mut self, f: impl FnOnce(&mut DocumentStore) -> Result<T, Error>) -> Result<T, Error> {
        f(&mut self.0.lock().unwrap_or_else(PoisonError::into_inner))
    }
}

/// The job thread's handle ([`SharedDocuments::worker`]).
pub struct DocumentWorker {
    store: Weak<Mutex<DocumentStore>>,
    /// Who ends the thread's job, and what it answers.
    end: Arc<JobEnd>,
}

impl DocumentWorker {
    /// Whether the file of the open document `document` has another text now than the one that the document was opened with or
    /// saved last, as [`SharedDocuments::on_disk`] looks at it. A document that is not open any more has none.
    pub fn changed(&mut self, document: &str) -> Result<bool, Error> {
        links::other_text(self, document)
    }
}

/// The pictures of a notebook for a thread beside the window's (package P7-H3). The document is named with the number of its
/// opening, so that no other one that has its id later is taken for it.
impl DocumentWorker {
    /// The picture that a cell of the notebook has under `name` with the digest `sha256` ([`SharedDocuments::picture`]).
    pub fn picture(
        &mut self,
        (document, number): (&str, u64),
        name: &str,
        sha256: &str,
    ) -> Result<(PictureState, Vec<u8>), Error> {
        pictures::picture(self, (document, Some(number)), name, Some(sha256))
    }

    /// Looks at the notebook's file, keeps `new` in the session's files ([`SharedDocuments::add_picture`]) and makes the
    /// notebook's text with a cell for it. [`Editor::put_picture_cell`] puts that into the document. Refused, with the text as it
    /// was: what `add_picture` refuses, a cell that has no room in the notebook, a notebook that is closed, and one whose file
    /// has another text than it read or saved there.
    pub fn picture_cell(
        &mut self,
        (document, number): (&str, u64),
        new: &NewPicture<'_>,
    ) -> Result<PictureCell, Error> {
        pictures::cell(self, (document, number), new)
    }
}

fn cancelled() -> Error {
    Error::new(layer_code::BY_USER, "the job was cancelled")
}

impl Held for DocumentWorker {
    fn opened(&self) -> Vec<Opened> {
        self.store.upgrade().map_or_else(Vec::new, |store| Held::opened(&SharedDocuments(store)))
    }

    fn input(&mut self, document: &str) -> Result<Source, Error> {
        match self.with(|store| Ok(store.admitted.clone()))? {
            Some((id, input)) if id == document => input,
            Some(_) => Err(cancelled()),
            None => source(self, document),
        }
    }

    fn with<T>(&mut self, f: impl FnOnce(&mut DocumentStore) -> Result<T, Error>) -> Result<T, Error> {
        Held::with(&mut SharedDocuments(self.store.upgrade().ok_or_else(cancelled)?), f)
    }

    fn decide(&mut self) -> Result<(), Error> {
        self.end.decide().then_some(()).ok_or_else(cancelled)
    }

    fn tell(&mut self, answer: &Value) {
        self.end.tell(answer.clone());
    }
}

#[cfg(test)]
mod tests {
    use super::{respelled, with_ways, NOTE_MAX};

    /// On a file system that compares names without their case, a name means what is there with another case, and nothing
    /// else. No such file system is at hand on every machine, so its comparison is given here.
    #[test]
    fn a_name_is_spelled_as_the_file_system_has_it() {
        let caseless = |name: &str| name.to_lowercase();
        for (file, real, spelled) in [
            ("Ring.files/red.png", "ring.files/Red.PNG", Some("ring.files/Red.PNG")),
            ("Ring.files/new.png", "ring.files", Some("ring.files/new.png")),
            ("deep/Ring.files/new.png", "Deep/ring.files", Some("Deep/ring.files/new.png")),
            ("ring.files/red.png", "ring.files/red.png", Some("ring.files/red.png")),
            // A link leads to another name.
            ("ring.files/red.png", "other/red.png", None),
            ("ring.files/red.png", "ring.files/deep/red.png", None),
        ] {
            assert_eq!(respelled(file, real, caseless).as_deref(), spelled, "{file}");
        }
        assert_eq!(respelled("Ring.files/a.png", "ring.files", str::to_owned), None, "where the case counts");
    }

    #[test]
    fn a_note_with_many_ways_stays_as_long_as_an_import_reads() {
        let way = |n: usize| format!("way from the program's table: orbit 33, position {}, node {}", 7_000 + n, 90 + n);
        let source = format!("script source sha256 {}", "a".repeat(64));
        for before in [String::new(), source] {
            for count in [0, 1, 2, 5, 6, 7, 8, 9, 40, 1_000] {
                let ways: Vec<String> = (0..count).map(way).collect();
                let note = with_ways(before.clone(), &ways);
                assert!(note.chars().count() <= NOTE_MAX, "{count}: {note}");
                assert!(note.starts_with(&before));
                // Each way is said, or counted among the others.
                let said = ways.iter().filter(|way| note.contains(way.as_str())).count();
                let more =
                    note.rsplit("and ").next().and_then(|end| end.strip_suffix(" more from the program's table"));
                assert_eq!(said + more.map_or(0, |n| n.parse::<usize>().unwrap()), count, "{note}");
            }
        }
    }
}
