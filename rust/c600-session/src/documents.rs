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
//!   ([`Places`]; K2 P3). A document, a save, an export and a session's log take their place before they touch its file. A
//!   second one is refused, or, when it opens a file that is open, gets the document that has it. So no operation of this
//!   program overwrites a file that a document, a save, an export or a session's log has, and no text is lost by a close, a
//!   resume or a late thread. Another program can swap a folder while a file is written in it, where the system lets it:
//!   the folder is held and looked at before and after, and a write that went into a folder that was moved is reported as
//!   that and never as saved.
//! - Every opening of a document has a number that no other one gets, and so has every text of it. Saves of one document
//!   run one after the other, and what came of a save is recorded only for the opening that it began with.
//! - An exit writes the session's own log, with the unsaved documents, beside the log that the solver chose. The next
//!   opening of the session brings these drafts back as unsaved documents ([`SharedDocuments::restore`]). Nothing is written
//!   over that log before, and a log or a draft that does not read is kept in a file beside it.
//! - An export is told as done when its file has its name ([`JobEnd`]), and not when its thread has ended.
//!
//! Not built: a session with Jumble on (a crossing, a jumble move or an exit) converts to no log
//! (`KN5:input.row_not_built`); a partial undo and a rollback step convert as what the journal holds, a commit of the
//! retained word and cursor moves, not as the log's `partial_undo` form; MPUlt check and export need the host's native
//! profile ([`DocumentStore::set_native_profile`]).

use std::collections::BTreeMap;
use std::hash::{BuildHasher, RandomState};
use std::io::{self, Read, Write};
use std::path::{Component, Path, PathBuf, Prefix};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError, Weak};

use c600_command::documents::{CheckedFile, DocumentKind, Documents, ImportPlan, JobEnd, LogFormat, SESSION_DOCUMENT};
use c600_command::{code as layer_code, Error, History, Table, TransactionKind, UndoClass};
use c600_digest::sha256_hex;
use c600_kernel::json::{self, Value};
use c600_kernel::{Kernel, Snapshot, Step};
use c600_log::c600::{self, Compression};
use c600_log::mpult::{self, NativeProfile};
use c600_log::{
    compile, recipe_value, Commit, Compiled, Cursor, CursorAction, DocumentIdentity, Interchange, LayoutAction,
    LayoutEntry, LayoutStep, Log, MoveAction, MoveEntry, OpenDocument, Problem, Saved, Start, WorkspaceStep,
};

use crate::command_store::HistoryReader;
use crate::store::JOURNAL;
use crate::types::code;

/// The log file's extension with its dot (`c600_log::EXTENSION`).
const LOG_SUFFIX: &str = ".c600log";
/// A `.6cs` script.
const SCRIPT_SUFFIX: &str = ".6cs";
/// 0.4's proof log, raw or in a gzip member (`c600_log::c600::EXTENSION`).
const C600_SUFFIXES: [&str; 2] = [".c600.json.gz", ".c600.json"];
/// An MPUlt log (`c600_log::mpult::EXTENSION`).
const MPULT_SUFFIX: &str = ".log";
/// A commit's origin in the log: made by the import row, or by the solver's hand otherwise (draft).
const IMPORT_ORIGIN: &str = "import";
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

// ----- the files -----

/// Where documents are read and written: a write is whole or absent. A call may take long, so none is made while the
/// documents are held ([`SharedDocuments`]).
pub trait Files: Send + Sync {
    fn read(&self, file: &str) -> Result<Vec<u8>, Error>;
    fn write(&self, file: &str, bytes: &[u8]) -> Result<(), Error>;

    /// Writes `bytes` at `file` when nothing has that name, and answers whether it did. Only "not found" says that a name
    /// is free: a file that is there and does not read, or any other error, refuses, and nothing that exists is written
    /// over.
    fn create(&self, file: &str, bytes: &[u8]) -> Result<bool, Error>;

    /// Whether something has the name `file`, by the same rule.
    fn exists(&self, file: &str) -> Result<bool, Error>;

    /// The place `file` names, the same for every name that leads there. Its folder is held until the place is dropped, and
    /// `make`, for a write, makes the folders on the way there.
    fn place(&self, file: &str, _make: bool) -> Result<FilePlace, Error> {
        Ok(FilePlace { folder: None, name: file.to_owned() })
    }

    /// Whether `file` can be reached still, asked before each access to a place that was given earlier.
    fn reached(&self, _file: &str) -> Result<(), Error> {
        Ok(())
    }

    /// Reads the file at `place`, which [`Files::place`] gave for `file`.
    fn read_at(&self, file: &str, place: &FilePlace) -> Result<Vec<u8>, Error> {
        self.reached(file)?;
        match &place.folder {
            Some(folder) => folder.read(&place.name).map_err(|e| unread(file, e)),
            None => self.read(file),
        }
    }

    /// Writes the file at `place`, which [`Files::place`] gave for `file`, and calls `published` once it has its name and
    /// its folder is seen to be the one that is held.
    fn write_at(&self, file: &str, place: &FilePlace, bytes: &[u8], published: &mut dyn FnMut()) -> Result<(), Error> {
        self.reached(file)?;
        match &place.folder {
            Some(folder) => {
                folder.write(&place.name, bytes).map_err(|e| unwritten(file, e))?;
                folder.check().map_err(|e| {
                    Error::new(code::DISK_FULL, format!("`{file}` was written to a folder that has been moved: {e}"))
                })?;
            }
            None => self.write(file, bytes)?,
        }
        published();
        Ok(())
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

    fn write(&self, file: &str, bytes: &[u8]) -> Result<(), Error> {
        self.put(file, bytes);
        Ok(())
    }

    fn create(&self, file: &str, bytes: &[u8]) -> Result<bool, Error> {
        let free = self.get(file).is_none();
        if free {
            self.put(file, bytes);
        }
        Ok(free)
    }

    fn exists(&self, file: &str) -> Result<bool, Error> {
        Ok(self.get(file).is_some())
    }
}

fn unread(file: &str, error: io::Error) -> Error {
    Error::new(layer_code::ARGUMENT_FORM, format!("`{file}` does not read: {error}"))
}

fn unwritten(file: &str, error: io::Error) -> Error {
    Error::new(code::DISK_FULL, format!("`{file}` was not written: {error}"))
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

    fn write(&self, name: &str, bytes: &[u8]) -> io::Result<()> {
        self.whole(name, bytes, |new, path| std::fs::rename(new, path))
    }

    /// Writes `bytes` to a new file in the folder, whose name nothing had, syncs it, and gives it to `publish`, which gives
    /// it `name`. The program's files take their names one at a time, so that no file gets a name, a short one of its file
    /// system included, between the look at it and the write. Nothing of its own stays when it fails; a hard exit leaves
    /// the new file, and what has `name` untouched.
    fn whole(&self, name: &str, bytes: &[u8], publish: impl FnOnce(&Path, &Path) -> io::Result<()>) -> io::Result<()> {
        static NAMING: Mutex<()> = Mutex::new(());
        self.file(name)?;
        let (new, mut out) = loop {
            // std seeds a `RandomState` from the system's random source.
            let new = self.path.join(format!("c600-{:016x}.tmp", RandomState::new().hash_one(bytes.len())));
            match std::fs::OpenOptions::new().write(true).create_new(true).open(&new) {
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
                out => break (new, out?),
            }
        };
        let written = out.write_all(bytes).and_then(|()| out.sync_all());
        drop(out);
        let done = written.and_then(|()| {
            let _one = NAMING.lock().unwrap_or_else(PoisonError::into_inner);
            publish(&new, &self.file(name)?)
        });
        if done.is_err() {
            let _ = std::fs::remove_file(&new);
        }
        done
    }

    /// Writes `bytes` at `name` when nothing has it, and syncs the folder's entry then ([`Files::create`]).
    fn create(&self, name: &str, bytes: &[u8]) -> io::Result<bool> {
        let path = self.file(name)?;
        match std::fs::symlink_metadata(&path) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => return Err(e),
            // Something that does not read, such as a folder, is no earlier checkpoint.
            Ok(_) => return std::fs::File::open(&path)?.read(&mut [0; 1]).map(|_| false),
        }
        // A second name for the new file, unlike a rename, never takes the place of a file that came to be there.
        self.whole(name, bytes, |new, path| {
            std::fs::hard_link(new, path)?;
            std::fs::remove_file(new)?;
            c600_platform::sync_directory(&self.path).and_then(|()| self.check()).inspect_err(|_| {
                // In another folder the name is another file's.
                if self.check().is_ok() {
                    let _ = std::fs::remove_file(path);
                }
            })
        })?;
        Ok(true)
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
/// document that is closed or gets another file, and with the end of a thread's work, not with the stop of its job or the
/// end of its session. Clones are one table.
#[derive(Clone, Default)]
pub struct Places(Arc<Mutex<Vec<Weak<FilePlace>>>>);

impl Places {
    /// Takes `place`, unless something has it or may have it.
    fn take(&self, place: FilePlace) -> Option<Arc<FilePlace>> {
        let mut places = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        places.retain(|held| held.strong_count() > 0);
        let free = |held: &Weak<FilePlace>| held.upgrade().is_none_or(|held| held.same(&place) == Some(false));
        if !places.iter().all(free) {
            return None;
        }
        let place = Arc::new(place);
        places.push(Arc::downgrade(&place));
        Some(place)
    }
}

/// Files under a root folder of the file system. A name is a relative path without `..`, spelled as the file system
/// spells it, so that a file has one name; a name whose folder or file is a link is refused, so that no name leaves the
/// root. The root is the folder that was opened: when another one has its name, nothing is read or written. The folder that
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
        let plain = relative.components().all(|c| matches!(c, Component::Normal(_)));
        if file.is_empty() || !plain {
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
        Ok((root, path))
    }

    /// The folder that `file` is in, held, and the file's name in it. `make` makes the folders on the way there.
    fn folder(&self, file: &str, make: bool) -> Result<(Root, String), Error> {
        let (root, path) = self.path(file, make)?;
        let held = || match path.parent() {
            Some(folder) if folder != root.path => {
                if make {
                    std::fs::create_dir_all(folder)?;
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

impl Files for FsFiles {
    fn read(&self, file: &str) -> Result<Vec<u8>, Error> {
        self.read_at(file, &self.place(file, false)?)
    }

    fn write(&self, file: &str, bytes: &[u8]) -> Result<(), Error> {
        self.write_at(file, &self.place(file, true)?, bytes, &mut || ())
    }

    fn create(&self, file: &str, bytes: &[u8]) -> Result<bool, Error> {
        let (folder, name) = self.folder(file, true)?;
        folder.create(&name, bytes).map_err(|e| unwritten(file, e))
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

    fn place(&self, file: &str, make: bool) -> Result<FilePlace, Error> {
        let (folder, name) = self.folder(file, make)?;
        Ok(FilePlace { folder: Some(folder), name })
    }
}

/// The folders the solver opened to a session's documents (K2 P3). A document's name is the folder's name and the file's
/// path in it, `<folder>/<path>`, so that no name holds where the folder is. Any other name is refused, and so is one in a
/// session's folder: a session's journal, log and checkpoints are no documents. Clones share the folders, so the host
/// keeps one and the store takes another.
#[derive(Clone)]
pub struct Folders {
    /// The session's own folder.
    session: PathBuf,
    open: Arc<Mutex<BTreeMap<String, Root>>>,
}

impl Folders {
    /// No folder yet, for the session whose folder is `session`.
    pub fn new(session: &Path) -> io::Result<Folders> {
        Ok(Folders { session: std::fs::canonicalize(session)?, open: Arc::default() })
    }

    fn open(&self) -> MutexGuard<'_, BTreeMap<String, Root>> {
        self.open.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Opens `folder`, which the solver picked, and answers the name its documents begin with: the folder's own name, with
    /// a number when another open folder has it. A folder that is, holds or lies in this session's folder, or lies in
    /// another session's, is refused. A folder that took the place of an open one is another folder.
    pub fn grant(&self, folder: &Path) -> Result<String, Error> {
        let refused = |detail: &str| Err(Error::new(layer_code::ARGUMENT_FORM, detail.to_owned()));
        let folder = match std::fs::canonicalize(folder).and_then(Root::at) {
            Ok(folder) => folder,
            Err(e) if e.kind() == io::ErrorKind::NotADirectory => return refused("documents are kept in a folder"),
            Err(e) => return refused(&format!("the folder does not open: {e}")),
        };
        if self.session.starts_with(&folder.path) || self.of_session(&folder.path) {
            return refused("a session's folder holds no documents");
        }
        let mut open = self.open();
        let same = |held: &Root| held.path == folder.path && held.mark == folder.mark;
        if let Some((name, _)) = open.iter().find(|(_, held)| same(held)) {
            return Ok(name.clone());
        }
        let own = match folder.path.file_name().map(|name| name.to_str()) {
            Some(Some(name)) => name.to_owned(),
            Some(None) => return refused("the folder's name is not Unicode text"),
            None => "root".to_owned(),
        };
        let numbered = (2u64..).map(|n| format!("{own}-{n}"));
        let name = std::iter::once(own.clone()).chain(numbered).find(|name| !open.contains_key(name)).unwrap_or(own);
        open.insert(name.clone(), folder);
        Ok(name)
    }

    /// The names of the open folders.
    pub fn names(&self) -> Vec<String> {
        self.open().keys().cloned().collect()
    }

    /// Whether `path` is in this session's folder or in any other session's: a folder that holds a journal is one, with
    /// a lock or, as a copy or a fixture that is only read, without.
    fn of_session(&self, path: &Path) -> bool {
        path.starts_with(&self.session) || path.ancestors().any(|folder| folder.join(JOURNAL).is_file())
    }

    /// The files of the open folder that `file` names, and the file's name in it.
    fn named<'a>(&self, file: &'a str) -> Result<(FsFiles, &'a str), Error> {
        let named = file.split_once('/').filter(|(_, rest)| !rest.is_empty() && !file.contains('\\'));
        let Some((folder, rest)) = named else {
            return Err(Error::new(layer_code::ARGUMENT_FORM, format!("`{file}` is not a file of an open folder")));
        };
        let Some(root) = self.open().get(folder).cloned() else {
            return Err(Error::new(layer_code::NOT_GRANTED, format!("the folder of `{file}` is not open")));
        };
        let files = FsFiles::of(root);
        if self.of_session(&files.path(rest, false)?.1) {
            return Err(Error::new(layer_code::NOT_GRANTED, format!("`{file}` is in a session's folder")));
        }
        Ok((files, rest))
    }
}

impl Files for Folders {
    fn read(&self, file: &str) -> Result<Vec<u8>, Error> {
        let (files, rest) = self.named(file)?;
        files.read(rest)
    }

    fn write(&self, file: &str, bytes: &[u8]) -> Result<(), Error> {
        let (files, rest) = self.named(file)?;
        files.write(rest, bytes)
    }

    fn create(&self, file: &str, bytes: &[u8]) -> Result<bool, Error> {
        let (files, rest) = self.named(file)?;
        files.create(rest, bytes)
    }

    fn exists(&self, file: &str) -> Result<bool, Error> {
        let (files, rest) = self.named(file)?;
        files.exists(rest)
    }

    fn place(&self, file: &str, make: bool) -> Result<FilePlace, Error> {
        let (files, rest) = self.named(file)?;
        files.place(rest, make)
    }

    fn reached(&self, file: &str) -> Result<(), Error> {
        self.named(file).map(|_| ())
    }
}

// ----- the conversion -----

/// Converts a session's history into a log (LP4-14): the session's start and identity, each commit with its legal
/// witness (its normalized recipe, from its pre to its post state), each undo and redo of the move history as a cursor
/// move to the node it returns to or repeats, each record write, protection change, policy change and workspace
/// completion of the move history as a workspace node, and each layout-history step and its undo and redo in the
/// layout history. Both cursors are saved where the session stands. A history that broke, a session of another
/// model and a session with Jumble on are refused.
pub fn session_log(kernel: &Kernel, table: &Table, history: &History) -> Result<Log, Error> {
    if let Some(damaged) = &history.damaged {
        return Err(damaged.clone());
    }
    let genesis = &history.genesis;
    if genesis.identity != kernel.identity() {
        return Err(Error::new(c600_kernel::codes::IDENTITY_MISMATCH, "the session belongs to another model"));
    }
    let mut log = Log::new(genesis.identity.clone(), &genesis.digest);
    if genesis.digest != kernel.solved().digest() {
        log.start = Start::Labels(genesis.labels.clone());
    }
    let mut c = Conversion::default();
    for t in &history.transactions {
        let workspace = |what: &str, value: Value| (what.to_owned(), value);
        let step = match t.kind {
            TransactionKind::Commit => {
                let recipe = kernel.recipe(&t.recipe)?;
                let stars = recipe.steps().iter().filter(|step| matches!(step, Step::Star(_))).count() as u64;
                let origin = if t.row == c600_command::LOG_IMPORT_ROW { IMPORT_ORIGIN } else { HAND_ORIGIN };
                let commit = Commit {
                    parent: c.head.clone(),
                    origin: origin.to_owned(),
                    name: t.row.clone(),
                    note: String::new(),
                    assistance: "manual".to_owned(),
                    recipe: recipe_value(&recipe),
                    primitive_count: recipe.primitive_count() as u64,
                    stars,
                    pre: t.pre.clone(),
                    post: t.post.clone(),
                    interchange: Interchange::None,
                };
                c.node(&mut log, t.order, MoveAction::Commit(commit), t.post.clone());
                continue;
            }
            TransactionKind::Undo | TransactionKind::Redo => {
                let undo = t.kind == TransactionKind::Undo;
                c.cursor(&mut log, t.target, undo)?;
                continue;
            }
            TransactionKind::Workspace if table.row(&t.row).is_some_and(|row| row.undo == UndoClass::Layout) => {
                let records = Value::Array(t.records.iter().map(|r| r.to_json()).collect());
                c.layout(&mut log, t.order, &t.row, json::object([("records", records)]));
                continue;
            }
            TransactionKind::Workspace => {
                let records = Value::Array(t.records.iter().map(|r| r.to_json()).collect());
                let result = t.result.clone().map_or(Value::Null, Value::String);
                workspace("workspace", json::object([("row", text(&t.row)), ("records", records), ("result", result)]))
            }
            TransactionKind::Record => {
                let record = t.record.as_ref().map_or(Value::Null, |r| r.to_json());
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
                return Err(Error::new(
                    layer_code::ROW_NOT_BUILT,
                    "a session with Jumble on converts to no log (LP4-14: not built)",
                ));
            }
        };
        let state = c.state(&genesis.digest);
        let (what, value) = step;
        let node = WorkspaceStep { parent: c.head.clone(), what, value };
        c.node(&mut log, t.order, MoveAction::Workspace(node), state);
    }
    let state = c.state(&genesis.digest);
    log.saved = Saved { moves: c.head.clone(), layout: c.layout_head.clone(), state };
    Ok(log)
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
    /// Each action order's step in the layout history, with the step's parent.
    layouts: BTreeMap<u64, String>,
    layout_parents: BTreeMap<String, Option<String>>,
}

impl Conversion {
    fn id(&mut self) -> String {
        self.next += 1;
        self.next.to_string()
    }

    fn state(&self, start: &str) -> String {
        self.head.as_ref().and_then(|head| self.states.get(head)).cloned().unwrap_or_else(|| start.to_owned())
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
            value,
        };
        self.layout_parents.insert(id.clone(), self.layout_head.clone());
        self.layouts.insert(order, id.clone());
        log.layout_history.push(LayoutEntry { id: id.clone(), time: None, action: LayoutAction::Step(step) });
        self.layout_head = Some(id);
    }

    /// An undo returns to the parent of the node of the action it inverts; a redo goes to that node. When the cursor
    /// does not stand on that node's line, as after a node that left the session's undo and redo stacks alone (a
    /// workspace completion of undo class `none`), the move is a `select`, which may go anywhere; a move to where the
    /// cursor stands records nothing.
    fn cursor(&mut self, log: &mut Log, target: Option<u64>, undo: bool) -> Result<(), Error> {
        let unknown = || Error::new(code::PERSISTENCE_FORMAT, "an undo or redo of an action the history does not hold");
        let target = target.ok_or_else(unknown)?;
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
struct Doc {
    /// The number that this opening has, and no other document or opening of the store's life.
    number: u64,
    kind: DocumentKind,
    /// Its file; `None` while untitled.
    file: Option<Place>,
    contents: Vec<u8>,
    /// The number of the contents, new with every edit; of what was opened or made, the opening's.
    edit: u64,
    /// The SHA-256 of the bytes last saved or read; `None` while untitled.
    saved: Option<String>,
    /// Held while a save of it is under way: one at a time.
    turn: Arc<Mutex<()>>,
}

impl Doc {
    fn dirty(&self) -> bool {
        self.saved.as_deref() != Some(sha256_hex(&self.contents).as_str())
    }
}

/// A file that a document, a save, an export or the session's log has: the name the solver gave it, and its entry in the
/// table of places.
#[derive(Clone)]
struct Place {
    name: String,
    at: Arc<FilePlace>,
}

/// A recorded `file.log.check`.
struct Check {
    passed: bool,
    /// Its first problem, when it did not pass.
    problem: Option<(&'static str, String)>,
    plan: Option<ImportPlan>,
}

/// What became of the drafts that the last exit left in the session's own log.
#[derive(Default)]
struct Drafts {
    /// The log was read, or there is none: it may be replaced.
    read: bool,
    /// Why it was not read, at the last try.
    unread: Option<Error>,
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
}

/// What the live session's log is made of, as the store held it when an answer began.
struct Live {
    model: Model,
    history: Arc<HistoryReader>,
    preferences: Option<String>,
    documents: Vec<OpenDocument>,
}

/// The document service of one session (LP4-14; draft).
pub struct DocumentStore {
    model: Model,
    history: Arc<HistoryReader>,
    files: Arc<dyn Files>,
    /// The session's own files, for its log and its checkpoints; with the documents when the host set none.
    own: Option<Arc<dyn Files>>,
    /// The name of the live session's log and the stem of its checkpoints' names.
    session_file: String,
    /// The session's own log, once it was read or written.
    log: Option<Place>,
    /// The document the live session was last saved as, where it is saved from then on, with the SHA-256 it has there.
    saved_as: Option<(Place, String)>,
    /// [`DocumentStore::exit_by_journal`].
    by_journal: bool,
    preferences: Option<String>,
    documents: BTreeMap<String, Doc>,
    /// The document that the last `new` or `open` gave.
    active: Option<String>,
    drafts: Drafts,
    /// [`DocumentStore::set_places`].
    places: Places,
    /// The last number given to an opening or to an edit.
    numbers: u64,
    untitled: u64,
    /// The live session's turn, as [`Doc::turn`].
    turn: Arc<Mutex<()>>,
    checks: BTreeMap<(String, String), Check>,
    checkpoints: u64,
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
        DocumentStore {
            model: Model { kernel, table, profile: None },
            history: Arc::new(history),
            files: Arc::from(files),
            own: None,
            session_file: session_file.to_owned(),
            log: None,
            saved_as: None,
            by_journal: false,
            preferences: None,
            documents: BTreeMap::new(),
            active: None,
            drafts: Drafts::default(),
            places: Places::default(),
            numbers: 0,
            untitled: 0,
            turn: Arc::default(),
            checks: BTreeMap::new(),
            checkpoints: 0,
        }
    }

    /// The current preferences as canonical JSON text, which every saved log of the session records.
    pub fn set_preferences(&mut self, preferences: Option<String>) {
        self.preferences = preferences;
    }

    pub fn preferences(&self) -> Option<&str> {
        self.preferences.as_deref()
    }

    /// The native profile that MPUlt check and export need.
    pub fn set_native_profile(&mut self, profile: NativeProfile) {
        self.model.profile = Some(profile);
    }

    /// Keeps the live session's log and its recovery checkpoints in `own`, apart from the documents, so that no document
    /// names them. Only `file.document.save_as` of the live session puts its log among the documents.
    pub fn set_session_files(&mut self, own: Box<dyn Files>) {
        self.own = Some(Arc::from(own));
    }

    /// Takes every place from `places`, the host's one table, so that a file has one owner among all its sessions, the
    /// work of an ended one included. Without it the store has a table of its own.
    pub fn set_places(&mut self, places: Places) {
        self.places = places;
    }

    /// Lets a session that converts to no log, one with Jumble on, exit with its journal alone (K2 P3): for a host whose
    /// session keeps its journal in a lasting folder. No log keeps the open documents then, so unsaved ones stop the exit.
    pub fn exit_by_journal(&mut self) {
        self.by_journal = true;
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

    /// How many open documents have changes that no file holds.
    pub fn unsaved(&self) -> usize {
        self.documents.values().filter(|doc| doc.dirty()).count()
    }

    /// An open document as every answer tells it ([`DocumentStore::told`]) and its contents, for the host's editor and its
    /// tabs: `contents` is null when the bytes are not UTF-8, and `readable` is false then.
    pub fn document(&self, document: &str) -> Result<Value, Error> {
        let doc = self.documents.get(document).ok_or_else(|| no_document(document))?;
        let contents = std::str::from_utf8(&doc.contents).ok();
        Ok(filled(self.told(Some(document), None), [("contents", contents.map_or(Value::Null, text))]))
    }

    /// The host editor's change of a document's contents: it becomes dirty until it is saved.
    pub fn edit(&mut self, document: &str, contents: &[u8]) -> Result<(), Error> {
        let number = self.number();
        let doc = self.documents.get_mut(document).ok_or_else(|| no_document(document))?;
        (doc.contents, doc.edit) = (contents.to_vec(), number);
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
        let sha256 = doc.map(|doc| sha256_hex(&doc.contents));
        let or_null = |value: Option<Value>| value.unwrap_or(Value::Null);
        json::object([
            ("document", or_null(document.map(text))),
            ("number", or_null(doc.map(|doc| Value::Int(doc.number as i64)))),
            ("kind", or_null(kind.map(|kind| text(kind.name())))),
            ("file", or_null(file.or(own).map(text))),
            ("dirty", or_null(doc.map(|doc| Value::Bool(doc.saved != sha256)))),
            ("sha256", or_null(sha256.as_deref().map(text))),
            ("edit", or_null(doc.map(|doc| Value::Int(doc.edit as i64)))),
            ("readable", or_null(doc.map(|doc| Value::Bool(std::str::from_utf8(&doc.contents).is_ok())))),
        ])
    }

    /// The answer of `file.document.new` or `.open`, which makes `document` the active one: `made` says whether the row made
    /// it or found it open.
    fn gave(&mut self, document: &str, made: bool) -> Value {
        self.active = Some(document.to_owned());
        filled(self.told(Some(document), None), [("made", Value::Bool(made))])
    }

    /// The drafts of the last exit (K2 P3): `back` names the documents that came back, `kept` the files beside the
    /// session's log that keep what could not, and `unread` is null or why the log has not been read so far.
    pub fn drafts(&self) -> Value {
        let names = |names: &[String]| Value::Array(names.iter().map(|name| text(name)).collect());
        json::object([
            ("back", names(&self.drafts.back)),
            ("kept", names(&self.drafts.kept)),
            ("unread", self.drafts.unread.as_ref().map_or(Value::Null, error_json)),
        ])
    }

    fn number(&mut self) -> u64 {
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
        let numbered = (2u64..).map(|n| format!("{name}-{n}"));
        let mut names = std::iter::once(name.to_owned()).chain(numbered);
        let free = |id: &String| !id.is_empty() && id != SESSION_DOCUMENT && !self.documents.contains_key(id);
        let id = names.find(free).unwrap_or_default();
        let doc = Doc { number, kind, file, contents, edit: number, saved, turn: Arc::default() };
        self.documents.insert(id.clone(), doc);
        id
    }

    /// The document `document` while it is the opening `number` still.
    fn current(&mut self, document: &str, number: u64) -> Result<&mut Doc, Error> {
        self.documents.get_mut(document).filter(|doc| doc.number == number).ok_or_else(|| no_document(document))
    }

    /// The turn of the document that has the id `document` now, and the number of its opening.
    fn turn(&self, document: &str) -> Result<(Arc<Mutex<()>>, u64), Error> {
        if document == SESSION_DOCUMENT {
            return Ok((self.turn.clone(), 0));
        }
        let doc = self.documents.get(document).ok_or_else(|| no_document(document))?;
        Ok((doc.turn.clone(), doc.number))
    }

    /// The live session's log as the service saves it: the history's conversion, the current preferences and every
    /// open document.
    pub fn session(&self) -> Result<Log, Error> {
        self.live().log()
    }

    fn live(&self) -> Live {
        let documents = self
            .documents
            .iter()
            .map(|(id, doc)| OpenDocument {
                identity: match &doc.file {
                    Some(file) => DocumentIdentity::Path(file.name.clone()),
                    None => DocumentIdentity::Untitled(id.clone()),
                },
                kind: doc.kind.name().to_owned(),
                saved: doc.saved.clone(),
                dirty: doc.dirty(),
                contents: doc.contents.clone(),
            })
            .collect();
        let (model, history) = (self.model.clone(), self.history.clone());
        Live { model, history, preferences: self.preferences.clone(), documents }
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
    /// it already keeps it; no one else gets it.
    fn take(&self, document: Option<&str>, name: &str, at: FilePlace) -> Result<Place, Error> {
        let refused = |why: &str| Error::new(layer_code::ARGUMENT_FORM, format!("`{name}` is {why}"));
        let at = match self.holder(&at) {
            Some((holder, held)) if document == Some(holder) => held.at.clone(),
            Some(_) => return Err(refused("the file of another open document")),
            None => {
                let taken = self.places.take(at);
                taken.ok_or_else(|| refused("in use by another document, a save or an export"))?
            }
        };
        Ok(Place { name: name.to_owned(), at })
    }
}

/// `value`, an object, with `fields` in place of its own of these names.
fn filled<const N: usize>(mut value: Value, fields: [(&str, Value); N]) -> Value {
    if let Value::Object(held) = &mut value {
        held.extend(fields.map(|(name, value)| (name.to_owned(), value)));
    }
    value
}

fn error_json(error: &Error) -> Value {
    json::object([("code", text(error.code)), ("message", text(&error.detail))])
}

fn no_document(document: &str) -> Error {
    Error::new(layer_code::ARGUMENT_FORM, format!("no open document `{document}`"))
}

/// A compiled log's answer: bound to its bytes' SHA-256, and bound to its saved state only when it passed.
fn compiled_json(document: &str, compiled: &Compiled) -> Value {
    let bound = compiled.passed();
    let state = compiled.state().filter(|_| bound).map_or(Value::Null, |s| text(s.digest()));
    json::object([
        ("document", text(document)),
        ("kind", text(DocumentKind::Log.name())),
        ("sha256", text(compiled.bytes_sha256())),
        ("passed", Value::Bool(bound)),
        ("bound", Value::Bool(bound)),
        ("state", state),
        ("problems", problems_json(compiled.problems())),
    ])
}

/// A script's answer: the editor services diagnose it and never run it; it binds no state.
fn script_json(document: &str, contents: Vec<u8>) -> Value {
    let sha256 = sha256_hex(&contents);
    let source = c600_editor::Document::open(contents, c600_editor::Units::Utf8);
    let context = c600_editor::ModuleContext::new();
    let (passed, problems) = match c600_editor::diagnose(&source, source.digest(), &context) {
        Ok(diagnosis) => {
            let passed =
                diagnosis.diagnostics.is_empty() && matches!(diagnosis.verdict, c600_editor::Verdict::Checked(_));
            let problems = diagnosis.diagnostics.iter().map(|e| (e.code, e.summary.clone())).collect::<Vec<_>>();
            (passed, problems)
        }
        Err(envelope) => (false, vec![(envelope.code, envelope.summary)]),
    };
    let problems = problems.iter().map(|(c, m)| json::object([("code", text(c)), ("message", text(m))])).collect();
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

impl Live {
    fn log(self) -> Result<Log, Error> {
        let history = self.history.history();
        // A reader keeps the journal open and its session locked, so it goes as soon as it has read.
        drop(self.history);
        let mut log = session_log(&self.model.kernel, &self.model.table, &history?)?;
        log.preferences = self.preferences;
        log.documents = self.documents;
        Ok(log)
    }

    fn bytes(self) -> Result<Vec<u8>, Error> {
        c600_log::write(&self.log()?).map_err(from_problem)
    }
}

impl Model {
    /// The live session's log `bytes` in `format`.
    fn export(&self, bytes: Vec<u8>, format: LogFormat, zipped: bool) -> Result<Vec<u8>, Error> {
        match format {
            LogFormat::Log => Ok(bytes),
            LogFormat::C600 => {
                let compression = if zipped { Compression::Gzip } else { Compression::None };
                c600::export(&self.kernel, &compile(&self.kernel, &bytes), compression).map_err(from_problem)
            }
            LogFormat::Mpult => {
                let Some(profile) = &self.profile else {
                    return Err(Error::new(
                        layer_code::ROW_NOT_BUILT,
                        "an MPUlt export needs the host's native profile",
                    ));
                };
                mpult::export(&self.kernel, profile, &compile(&self.kernel, &bytes), None).map_err(from_problem)
            }
        }
    }

    /// The check of `file`, whose bytes are `bytes`, and its answer.
    fn check(&self, file: &str, bytes: &[u8]) -> Result<(CheckedFile, Check, Value), Error> {
        let sha256 = sha256_hex(bytes);
        let checked = CheckedFile { file: file.to_owned(), sha256: sha256.clone() };
        let (format, passed, problems, state, plan) = match self.compile_file(file, bytes) {
            Ok((format, compiled)) => {
                let passed = compiled.passed();
                let plan = match (passed, compiled.log(), compiled.state()) {
                    (true, Some(log), Some(state)) => Some(self.plan(checked.clone(), log, state)?),
                    _ => None,
                };
                let state = plan.as_ref().map(|plan| plan.state.clone());
                (Some(format), passed && plan.is_some(), compiled.problems().to_vec(), state, plan)
            }
            Err(problem) => (format_of(file), false, vec![problem], None, None),
        };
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
        Ok((checked, Check { passed, problem, plan }, answer))
    }
    /// A log in any format this service reads, as `c600-log` compiles it.
    fn compile_file(&self, file: &str, bytes: &[u8]) -> Result<(LogFormat, Compiled), Problem> {
        let format = format_of(file).ok_or_else(|| {
            Problem::new(code::PERSISTENCE_FORMAT, c600_log::Gate::Format, file, "not a log, 0.4 or MPUlt file name")
        })?;
        let log = match format {
            LogFormat::Log => return Ok((format, compile(&self.kernel, bytes))),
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
        Ok((format, compile(&self.kernel, &c600_log::write(&log)?)))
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
        })
    }
}

fn kind_of(file: &str) -> Option<DocumentKind> {
    if file.ends_with(LOG_SUFFIX) {
        Some(DocumentKind::Log)
    } else if file.ends_with(SCRIPT_SUFFIX) {
        Some(DocumentKind::Script)
    } else {
        None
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

    /// Called once by a long answer, before it writes a file or keeps a check: an error when its job was stopped, and
    /// otherwise the job can be stopped no more.
    fn decide(&mut self) -> Result<(), Error> {
        Ok(())
    }

    /// Called by a long answer as soon as the file that it writes has its name, with what it will answer.
    fn tell(&mut self, _answer: &Value) {}
}

impl Held for DocumentStore {
    fn with<T>(&mut self, f: impl FnOnce(&mut DocumentStore) -> Result<T, Error>) -> Result<T, Error> {
        f(self)
    }
}

/// Runs `work` in the turn of `document`, after the saves of it that are under way, with the number of its opening: saves
/// of one document run one after the other. A turn is waited for while the store is free, never while it is held.
fn in_turn<H: Held, T>(
    held: &mut H,
    document: &str,
    work: impl FnOnce(&mut H, u64) -> Result<T, Error>,
) -> Result<T, Error> {
    let (turn, number) = held.with(|store| store.turn(document))?;
    let _one = turn.lock().unwrap_or_else(PoisonError::into_inner);
    work(held, number)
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
fn open(held: &mut impl Held, file: &str) -> Result<Value, Error> {
    let Some(kind) = kind_of(file) else {
        return Err(Error::new(layer_code::ARGUMENT_FORM, format!("`{file}` is not a log or a script")));
    };
    let files = held.with(|store| Ok(store.files.clone()))?;
    let at = files.place(file, false)?;
    // One look at the store gives the file's document, or gives this open the place.
    let place = held.with(|store| match store.holder(&at).map(|(document, _)| document.to_owned()) {
        None => store.take(None, file, at).map(Ok),
        Some(document) if document == SESSION_DOCUMENT => {
            let saved = store.saved_as.as_ref().map(|(_, sha256)| sha256.clone());
            Ok(Err((Value::Null, Some((store.live(), saved)))))
        }
        Some(document) => Ok(Err((store.gave(&document, false), None))),
    })?;
    let place = match place {
        Ok(place) => place,
        Err((answer, None)) => return Ok(answer),
        Err((_, Some((live, saved)))) => {
            let sha256 = sha256_hex(&live.bytes()?);
            let dirty = saved.as_ref() != Some(&sha256);
            return held.with(|store| {
                let fields = [("sha256", text(&sha256)), ("dirty", Value::Bool(dirty))];
                Ok(filled(store.gave(SESSION_DOCUMENT, false), fields))
            });
        }
    };
    let contents = files.read_at(file, &place.at)?;
    held.with(|store| {
        let saved = Some(sha256_hex(&contents));
        let id = store.insert(file, kind, Some(place), contents, saved);
        Ok(store.gave(&id, true))
    })
}

fn save(held: &mut impl Held, document: &str) -> Result<Value, Error> {
    in_turn(held, document, |held, number| {
        if document == SESSION_DOCUMENT {
            return save_session(held);
        }
        let (files, place) = held.with(|store| {
            let Some(place) = store.current(document, number)?.file.clone() else {
                return Err(Error::new(layer_code::ARGUMENT_FORM, "an untitled document is saved with `save_as`"));
            };
            Ok((store.files.clone(), place))
        })?;
        write_document(held, files.as_ref(), document, number, place)
    })
}

fn save_as(held: &mut impl Held, document: &str, destination: &str) -> Result<Value, Error> {
    in_turn(held, document, |held, number| {
        let session = document == SESSION_DOCUMENT;
        let (files, kind) = held.with(|store| {
            let kind = if session { DocumentKind::Log } else { store.current(document, number)?.kind };
            Ok((store.files.clone(), kind))
        })?;
        if kind_of(destination) != Some(kind) {
            let detail = match session {
                true => "the live session is saved as a `.c600log`",
                false => "the destination names another kind of document",
            };
            return Err(Error::new(layer_code::ARGUMENT_FORM, detail));
        }
        // A session that converts to no log is refused before anything is made for it.
        let log = if session { Some(held.with(|store| Ok(store.live()))?.bytes()?) } else { None };
        let at = files.place(destination, true)?;
        let place = held.with(|store| store.take(Some(document), destination, at))?;
        match log {
            Some(bytes) => {
                write_chosen(held, files.as_ref(), place, &bytes)?;
                logged(held, Some((destination, &bytes)))
            }
            None => write_document(held, files.as_ref(), document, number, place),
        }
    })
}

/// Writes the contents of the opening `number` of `document` at `place`, which is its file from then on. What was typed
/// since stays unsaved. When that opening was closed meanwhile only the file is written, and the answer names no document:
/// another opening that has the id by now stays as it is.
fn write_document(
    held: &mut impl Held,
    files: &dyn Files,
    document: &str,
    number: u64,
    place: Place,
) -> Result<Value, Error> {
    let (bytes, edit) =
        held.with(|store| store.current(document, number).map(|doc| (doc.contents.clone(), doc.edit)))?;
    files.write_at(&place.name, &place.at, &bytes, &mut || ())?;
    let sha256 = sha256_hex(&bytes);
    held.with(|store| {
        let file = place.name.clone();
        let written = [("made", Value::Bool(false)), ("sha256", text(&sha256)), ("edit", Value::Int(edit as i64))];
        let current = store.current(document, number).map(|doc| {
            (doc.file, doc.saved) = (Some(place), Some(sha256));
        });
        Ok(filled(store.told(current.ok().map(|()| document), Some(&file)), written))
    })
}

/// What an answer says about the live session's log, which was written with these bytes at this file, or nowhere.
fn logged(held: &mut impl Held, written: Option<(&str, &[u8])>) -> Result<Value, Error> {
    let written = written.map(|(file, bytes)| (text(file), text(&sha256_hex(bytes)), Value::Bool(false)));
    let (file, sha256, dirty) = written.unwrap_or((Value::Null, Value::Null, Value::Null));
    held.with(|store| {
        let told = store.told(Some(SESSION_DOCUMENT), None);
        Ok(filled(told, [("made", Value::Bool(false)), ("file", file), ("sha256", sha256), ("dirty", dirty)]))
    })
}

/// Writes the live session's log at `place` among the documents, where it is saved from then on. In the session's turn.
fn write_chosen(held: &mut impl Held, files: &dyn Files, place: Place, bytes: &[u8]) -> Result<(), Error> {
    files.write_at(&place.name, &place.at, bytes, &mut || ())?;
    held.with(|store| {
        store.saved_as = Some((place, sha256_hex(bytes)));
        Ok(())
    })
}

/// The place of the session's own log, which the session has from the first look at it on. In the session's turn.
fn own_place(held: &mut impl Held, files: &dyn Files, make: bool) -> Result<Place, Error> {
    let (name, log) = held.with(|store| Ok((store.session_file.clone(), store.log.clone())))?;
    if let Some(log) = log {
        return Ok(log);
    }
    let at = files.place(&name, make)?;
    held.with(|store| {
        let place = store.take(Some(SESSION_DOCUMENT), &name, at)?;
        Ok(store.log.insert(place).clone())
    })
}

/// Writes the session's own log. `bytes` were made after the drafts that it held came back ([`restore`]), and hold unsaved
/// documents when `drafts` says so. In the session's turn.
fn write_own(held: &mut impl Held, bytes: &[u8], drafts: bool) -> Result<(), Error> {
    let files = held.with(|store| Ok(store.own()))?;
    let place = own_place(held, files.as_ref(), true)?;
    files.write_at(&place.name, &place.at, bytes, &mut || ())?;
    held.with(|store| {
        store.drafts.held = drafts;
        Ok(())
    })
}

/// Saves the live session's log where it was saved last among the documents, or in the session's own files. In the
/// session's turn.
fn save_session(held: &mut impl Held) -> Result<Value, Error> {
    let (files, chosen) =
        held.with(|store| Ok((store.files.clone(), store.saved_as.as_ref().map(|(place, _)| place.clone()))))?;
    if chosen.is_none() {
        restore(held)?;
    }
    let (live, drafts, own) = held.with(|store| Ok((store.live(), store.unsaved() > 0, store.session_file.clone())))?;
    let bytes = live.bytes()?;
    let file = chosen.as_ref().map_or(own, |place| place.name.clone());
    match chosen {
        Some(place) => write_chosen(held, files.as_ref(), place, &bytes)?,
        None => write_own(held, &bytes, drafts)?,
    }
    logged(held, Some((&file, &bytes)))
}

/// Brings back, once, the drafts that the last exit left in the session's own log: as unsaved documents under their old
/// names, without a file, since a name gives no right to a folder. A draft that does not come back is kept in a copy of the
/// log beside it. Until all of that is done nothing is written over the log. In the session's turn.
fn restore(held: &mut impl Held) -> Result<(), Error> {
    if held.with(|store| Ok(store.drafts.read))? {
        return Ok(());
    }
    let drafts = drafts(held);
    held.with(|store| {
        let (drafts, kept) = drafts.inspect_err(|error| store.drafts.unread = Some(error.clone()))?;
        store.drafts.held = !drafts.is_empty();
        for (name, kind, contents) in drafts {
            let id = store.insert(&name, kind, None, contents, None);
            store.drafts.back.push(id);
        }
        store.drafts.kept.extend(kept);
        (store.drafts.read, store.drafts.unread) = (true, None);
        Ok(())
    })
}

/// A draft's name, kind and contents.
type Draft = (String, DocumentKind, Vec<u8>);

/// The drafts in the session's own log, and the file that keeps the log when it, or one of them, does not read.
fn drafts(held: &mut impl Held) -> Result<(Vec<Draft>, Option<String>), Error> {
    let (files, name) = held.with(|store| Ok((store.own(), store.session_file.clone())))?;
    if !files.exists(&name)? {
        return Ok((Vec::new(), None));
    }
    let place = own_place(held, files.as_ref(), false)?;
    let bytes = files.read_at(&name, &place.at)?;
    let read = |document: OpenDocument| {
        let (DocumentIdentity::Path(name) | DocumentIdentity::Untitled(name)) = document.identity;
        Some((name, DocumentKind::named(&document.kind)?, document.contents))
    };
    let drafts: Option<Vec<Option<Draft>>> =
        c600_log::read(&bytes).ok().map(|log| log.documents.into_iter().filter(|d| d.dirty).map(read).collect());
    let whole = drafts.as_ref().is_some_and(|drafts| drafts.iter().all(Option::is_some));
    let kept = if whole { None } else { Some(keep(files.as_ref(), &name, &bytes)?) };
    Ok((drafts.into_iter().flatten().flatten().collect(), kept))
}

/// Keeps `bytes`, which the log `name` holds, in a file beside it, and answers that file's name: the first that nothing had,
/// or one that keeps them already.
fn keep(files: &dyn Files, name: &str, bytes: &[u8]) -> Result<String, Error> {
    let stem = name.strip_suffix(LOG_SUFFIX).unwrap_or(name);
    let mut number = 1u64;
    loop {
        let kept = format!("{stem}.unread-{number}{LOG_SUFFIX}");
        if files.create(&kept, bytes)? || files.read(&kept)? == bytes {
            return Ok(kept);
        }
        number += 1;
    }
}

/// Takes the drafts out of the session's own log when nothing is unsaved: each was saved or discarded since, and none is to
/// come back. In the session's turn.
fn forget(held: &mut impl Held) -> Result<(), Error> {
    let (files, log) = held.with(|store| {
        let over = store.drafts.held && store.unsaved() == 0;
        Ok((store.own(), store.log.clone().filter(|_| over)))
    })?;
    let Some(place) = log else { return Ok(()) };
    let mut log = c600_log::read(&files.read_at(&place.name, &place.at)?).map_err(from_problem)?;
    log.documents.clear();
    write_own(held, &c600_log::write(&log).map_err(from_problem)?, false)
}

fn compile_document(held: &mut impl Held, document: &str) -> Result<Value, Error> {
    let model = held.with(|store| Ok(store.model.clone()))?;
    if document == SESSION_DOCUMENT {
        let bytes = held.with(|store| Ok(store.live()))?.bytes()?;
        return Ok(compiled_json(document, &compile(&model.kernel, &bytes)));
    }
    let (kind, contents) = held.with(|store| {
        let doc = store.documents.get(document).ok_or_else(|| no_document(document))?;
        Ok((doc.kind, doc.contents.clone()))
    })?;
    match kind {
        DocumentKind::Log => Ok(compiled_json(document, &compile(&model.kernel, &contents))),
        DocumentKind::Script => Ok(script_json(document, contents)),
    }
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
        store.documents.remove(document);
        store.active.take_if(|active| active == document);
        Ok(filled(told, [("made", Value::Bool(false)), ("discarded", Value::Bool(dirty))]))
    })
}

fn check(held: &mut impl Held, file: &str) -> Result<Value, Error> {
    let (files, model) = held.with(|store| Ok((store.files.clone(), store.model.clone())))?;
    let (checked, check, answer) = model.check(file, &files.read(file)?)?;
    held.decide()?;
    held.with(|store| {
        store.checks.insert((checked.file, checked.sha256), check);
        Ok(answer)
    })
}

/// The bytes and the answer are ready before the place is taken, so that nothing is made for an export that is refused, and
/// the outcome is told when the file has its name. The place is this thread's until it ends.
fn export(held: &mut impl Held, format: LogFormat, destination: &str) -> Result<Value, Error> {
    let (files, model, live) = held.with(|store| Ok((store.files.clone(), store.model.clone(), store.live())))?;
    let bytes = model.export(live.bytes()?, format, destination.ends_with(".gz"))?;
    let answer = json::object([
        ("format", text(format.name())),
        ("file", text(destination)),
        ("sha256", text(&sha256_hex(&bytes))),
    ]);
    held.decide()?;
    let at = files.place(destination, true)?;
    let place = held.with(|store| store.take(None, destination, at))?;
    files.write_at(destination, &place.at, &bytes, &mut || held.tell(&answer))?;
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
        Ok((store.files.clone(), check.plan.clone().expect("a passed check has its plan")))
    })?;
    if sha256_hex(&files.read(&checked.file)?) != checked.sha256 {
        return Err(Error::new(code::DIGEST_MISMATCH, "the file's bytes changed since its check"));
    }
    Ok(plan)
}

fn checkpoint(held: &mut impl Held) -> Result<String, Error> {
    let (files, live, stem, last) = held.with(|store| {
        let stem = store.session_file.strip_suffix(LOG_SUFFIX).unwrap_or(&store.session_file).to_owned();
        Ok((store.own(), store.live(), stem, store.checkpoints))
    })?;
    let bytes = live.bytes()?;
    // The first number whose name is free, so a service started again overwrites no earlier checkpoint. A name that
    // cannot be looked up is not free: the checkpoint is refused, and so is the import that asked for it.
    let mut number = last + 1;
    let name = |number: u64| format!("{stem}.checkpoint-{number}{LOG_SUFFIX}");
    while !files.create(&name(number), &bytes)? {
        number += 1;
    }
    held.with(|store| {
        store.checkpoints = number;
        Ok(name(number))
    })
}

/// The session's own log gets the session with every open document, so that the next opening of the session brings the
/// unsaved ones back, and so does the log that the solver chose. While nothing is unsaved one of the two is enough, and the
/// answer says which was not written and why (`unwritten`).
fn exit(held: &mut impl Held) -> Result<Value, Error> {
    in_turn(held, SESSION_DOCUMENT, |held, _| {
        let restored = restore(held);
        let (live, by_journal, unsaved, open) =
            held.with(|store| Ok((store.live(), store.by_journal, store.unsaved(), store.documents.len())))?;
        let more = |unwritten| [("documents", Value::Int(open as i64)), ("unwritten", unwritten)];
        let bytes = match live.bytes() {
            Err(error) if by_journal && error.code == layer_code::ROW_NOT_BUILT => {
                if unsaved > 0 {
                    return Err(Error::new(
                        layer_code::CONFIRMATION_REQUIRED,
                        format!(
                            "this session has no log to keep unsaved documents ({unsaved}): save or close them first"
                        ),
                    ));
                }
                // A draft of its earlier log that comes back once more is no text lost, so this stops no exit.
                let _ = forget(held);
                return Ok(filled(logged(held, None)?, more(Value::Null)));
            }
            bytes => bytes?,
        };
        let own = restored.and_then(|()| write_own(held, &bytes, unsaved > 0));
        let (files, name, chosen) = held.with(|store| {
            let chosen = store.saved_as.as_ref().map(|(place, _)| place.clone());
            Ok((store.files.clone(), store.session_file.clone(), chosen))
        })?;
        let chosen = chosen.map(|place| (place.name.clone(), write_chosen(held, files.as_ref(), place, &bytes)));
        let (file, failed) = match (chosen, own) {
            (None, own) => (own.map(|()| name)?, None),
            (Some((chosen, Ok(()))), Ok(())) => (chosen, None),
            (Some((chosen, Ok(()))), Err(error)) if unsaved == 0 => (chosen, Some((name, error))),
            (Some((chosen, Err(error))), Ok(())) if unsaved == 0 => (name, Some((chosen, error))),
            (Some((_, Err(error))), _) | (Some(_), Err(error)) => return Err(error),
        };
        let unwritten = failed.map(|(file, error)| filled(error_json(&error), [("file", text(&file))]));
        Ok(filled(logged(held, Some((&file, &bytes)))?, more(unwritten.unwrap_or(Value::Null))))
    })
}

/// The service over a store that is reached in one of the ways above.
macro_rules! documents {
    ($($holder:ty),*) => {$(
        impl Documents for $holder {
            fn create(&mut self, kind: DocumentKind) -> Result<Value, Error> {
                create(self, kind)
            }

            fn open(&mut self, file: &str) -> Result<Value, Error> {
                open(self, file)
            }

            fn save(&mut self, document: &str) -> Result<Value, Error> {
                save(self, document)
            }

            fn save_as(&mut self, document: &str, destination: &str) -> Result<Value, Error> {
                save_as(self, document, destination)
            }

            fn compile(&mut self, document: &str) -> Result<Value, Error> {
                compile_document(self, document)
            }

            fn close(&mut self, document: &str, discard: bool) -> Result<Value, Error> {
                close(self, document, discard)
            }

            fn check(&mut self, file: &str) -> Result<Value, Error> {
                check(self, file)
            }

            fn export(&mut self, format: LogFormat, destination: &str) -> Result<Value, Error> {
                export(self, format, destination)
            }

            fn import_plan(&mut self, checked: &CheckedFile) -> Result<ImportPlan, Error> {
                import_plan(self, checked)
            }

            fn checkpoint(&mut self) -> Result<String, Error> {
                checkpoint(self)
            }

            fn exit(&mut self) -> Result<Value, Error> {
                exit(self)
            }
        }
    )*};
}

documents!(DocumentStore, SharedDocuments, DocumentWorker);

// ----- one store for the layer, its job thread and the editor -----

/// One [`DocumentStore`] behind the layer's document rows, the layer's job thread and the host's editor, so that all of
/// them see the same documents (K2 P3). No one holds the store while it reads or writes a file, compiles or converts, so
/// it serves other calls in between: an answer is for the documents it began with, by their digests.
#[derive(Clone)]
pub struct SharedDocuments(Arc<Mutex<DocumentStore>>);

impl SharedDocuments {
    pub fn new(store: DocumentStore) -> SharedDocuments {
        SharedDocuments(Arc::new(Mutex::new(store)))
    }

    /// The handle of the same store for the thread that runs the layer's document jobs
    /// (`CommandLayer::set_document_worker`): a long answer asks `end` before it keeps a check or writes a file, and does
    /// neither when its job was stopped. It does not keep the store, so a thread that is still at work when the session goes
    /// holds nothing of it but the place that it writes.
    pub fn worker(&self, end: Arc<JobEnd>) -> DocumentWorker {
        DocumentWorker { store: Arc::downgrade(&self.0), end }
    }

    /// Calls `f` with the store.
    pub fn with<T>(&self, f: impl FnOnce(&mut DocumentStore) -> T) -> T {
        f(&mut self.0.lock().unwrap_or_else(PoisonError::into_inner))
    }

    /// Brings back the drafts that the session's last exit left in its log ([`DocumentStore::drafts`]). When the log does not
    /// read now, the next save or exit tries again, and does not write over it before.
    pub fn restore(&self) -> Result<(), Error> {
        in_turn(&mut self.clone(), SESSION_DOCUMENT, |held, _| restore(held))
    }

    /// For the end of the session: takes the drafts that its log still holds out of it, once nothing is unsaved.
    pub fn forget(&self) -> Result<(), Error> {
        in_turn(&mut self.clone(), SESSION_DOCUMENT, |held, _| forget(held))
    }
}

impl Held for SharedDocuments {
    fn with<T>(&mut self, f: impl FnOnce(&mut DocumentStore) -> Result<T, Error>) -> Result<T, Error> {
        SharedDocuments::with(self, f)
    }
}

/// The job thread's handle ([`SharedDocuments::worker`]).
pub struct DocumentWorker {
    store: Weak<Mutex<DocumentStore>>,
    /// Who ends the thread's job, and what it answers.
    end: Arc<JobEnd>,
}

fn cancelled() -> Error {
    Error::new(layer_code::BY_USER, "the job was cancelled")
}

impl Held for DocumentWorker {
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
