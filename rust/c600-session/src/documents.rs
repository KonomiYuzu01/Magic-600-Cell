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
//! - A place has one document, whatever names lead to it: opening a file that is open gives its open document, and no
//!   document or export is written over the file of another open one (K2 P3).
//!
//! Not built: a session with Jumble on (a crossing, a jumble move or an exit) converts to no log
//! (`KN5:input.row_not_built`); a partial undo and a rollback step convert as what the journal holds, a commit of the
//! retained word and cursor moves, not as the log's `partial_undo` form; MPUlt check and export need the host's native
//! profile ([`DocumentStore::set_native_profile`]).

use std::collections::BTreeMap;
use std::hash::{BuildHasher, RandomState};
use std::io::{self, Read, Write};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError, Weak};

use c600_command::documents::{CheckedFile, DocumentKind, Documents, ImportPlan, LogFormat, SESSION_DOCUMENT};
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

    /// The place `file` names, the same for every name that leads there: a place has one document.
    fn place(&self, file: &str) -> Result<PathBuf, Error> {
        Ok(PathBuf::from(file))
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
}

/// Files under a root folder of the file system. A name is a relative path without `..`, spelled as the file system
/// spells it, so that a file has one name; a name whose folder or file is a link is refused, so that no name leaves the
/// root. The root is the folder that was opened: when another one has its name, nothing is read or written. What is
/// written goes to a new file beside the target first, is synced, and only then takes the target's name.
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

    fn path(&self, file: &str, make: bool) -> Result<PathBuf, Error> {
        let relative = Path::new(file);
        let plain = relative.components().all(|c| matches!(c, Component::Normal(_)));
        if file.is_empty() || !plain {
            return Err(Error::new(layer_code::ARGUMENT_FORM, format!("`{file}` is not a relative file name")));
        }
        let failed = |e| if make { unwritten(file, e) } else { unread(file, e) };
        let Some(Root { path: root, .. }) = self.root(make).map_err(failed)? else {
            return Err(unread(file, io::ErrorKind::NotFound.into()));
        };
        let path = root.join(relative);
        // What exists of the path, from the file up to the root, must be where the name says.
        for held in path.ancestors().take_while(|held| *held != root) {
            match std::fs::symlink_metadata(held) {
                Err(e) if e.kind() == io::ErrorKind::NotFound => {}
                Err(e) => return Err(unread(file, e)),
                Ok(_) => {
                    let real = std::fs::canonicalize(held).map_err(|e| unread(file, e))?;
                    if real == held {
                        break;
                    }
                    let detail = match real.strip_prefix(&root).ok().and_then(Path::to_str) {
                        Some(name) => format!("`{file}` is named `{}`", name.replace('\\', "/")),
                        None => format!("`{file}` leads out of its folder"),
                    };
                    return Err(Error::new(layer_code::ARGUMENT_FORM, detail));
                }
            }
        }
        Ok(path)
    }

    /// Writes `bytes` to a new file beside `path`, whose name nothing had, syncs it, and gives it to `publish`, which puts
    /// it at `path`. Nothing of its own stays when it fails; a hard exit leaves the new file and an untouched `path`.
    fn whole(&self, path: &Path, bytes: &[u8], publish: impl FnOnce(&Path) -> io::Result<()>) -> io::Result<()> {
        let folder = path.parent().unwrap_or(path);
        std::fs::create_dir_all(folder)?;
        let (new, mut out) = loop {
            // std seeds a `RandomState` from the system's random source.
            let new = folder.join(format!("c600-{:016x}.tmp", RandomState::new().hash_one(bytes.len())));
            match std::fs::OpenOptions::new().write(true).create_new(true).open(&new) {
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
                out => break (new, out?),
            }
        };
        let written = out.write_all(bytes).and_then(|()| out.sync_all());
        drop(out);
        let done = written.and_then(|()| self.root(false)).and_then(|_| publish(&new));
        if done.is_err() {
            let _ = std::fs::remove_file(&new);
        }
        done
    }
}

impl Files for FsFiles {
    fn read(&self, file: &str) -> Result<Vec<u8>, Error> {
        std::fs::read(self.path(file, false)?).map_err(|e| unread(file, e))
    }

    fn write(&self, file: &str, bytes: &[u8]) -> Result<(), Error> {
        let path = self.path(file, true)?;
        self.whole(&path, bytes, |new| std::fs::rename(new, &path)).map_err(|e| unwritten(file, e))
    }

    /// The new file takes its name only when nothing has it, and its folder's entry is synced then.
    fn create(&self, file: &str, bytes: &[u8]) -> Result<bool, Error> {
        let path = self.path(file, true)?;
        match std::fs::symlink_metadata(&path) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => return Err(unwritten(file, e)),
            // Something that does not read, such as a folder, is no earlier checkpoint.
            Ok(_) => {
                return std::fs::File::open(&path)
                    .and_then(|mut held| held.read(&mut [0; 1]))
                    .map_or_else(|e| Err(unwritten(file, e)), |_| Ok(false))
            }
        }
        // A second name for the new file, unlike a rename, never takes the place of a file that came to be there.
        let publish = |new: &Path| {
            std::fs::hard_link(new, &path)?;
            std::fs::remove_file(new)?;
            c600_platform::sync_directory(path.parent().unwrap_or(&path)).inspect_err(|_| {
                let _ = std::fs::remove_file(&path);
            })
        };
        self.whole(&path, bytes, publish).map_err(|e| unwritten(file, e))?;
        Ok(true)
    }

    fn place(&self, file: &str) -> Result<PathBuf, Error> {
        self.path(file, false)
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
        if self.of_session(&files.place(rest)?) {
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

    fn place(&self, file: &str) -> Result<PathBuf, Error> {
        let (files, rest) = self.named(file)?;
        files.place(rest)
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
    kind: DocumentKind,
    /// Its file; `None` while untitled.
    file: Option<Place>,
    contents: Vec<u8>,
    /// The SHA-256 of the bytes last saved or read; `None` while untitled.
    saved: Option<String>,
}

impl Doc {
    fn dirty(&self) -> bool {
        self.saved.as_deref() != Some(sha256_hex(&self.contents).as_str())
    }
}

/// A document's file: the name the solver gave it and the place the name leads to ([`Files::place`]).
#[derive(Clone, PartialEq, Eq)]
struct Place {
    name: String,
    at: PathBuf,
}

/// A recorded `file.log.check`.
struct Check {
    passed: bool,
    /// Its first problem, when it did not pass.
    problem: Option<(&'static str, String)>,
    plan: Option<ImportPlan>,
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
    /// The document the live session was last saved as, where it is saved from then on, with the SHA-256 it has there.
    saved_as: Option<(Place, String)>,
    /// [`DocumentStore::exit_by_journal`].
    by_journal: bool,
    preferences: Option<String>,
    documents: BTreeMap<String, Doc>,
    untitled: u64,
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
            saved_as: None,
            by_journal: false,
            preferences: None,
            documents: BTreeMap::new(),
            untitled: 0,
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

    /// How many open documents have changes that no file holds.
    pub fn unsaved(&self) -> usize {
        self.documents.values().filter(|doc| doc.dirty()).count()
    }

    /// An open document's kind, file, contents and digest, for the host's editor and its tabs: `file` is null while it is
    /// untitled, and `contents` is null when the bytes are not UTF-8.
    pub fn document(&self, document: &str) -> Result<Value, Error> {
        let doc = self.documents.get(document).ok_or_else(|| no_document(document))?;
        let contents = std::str::from_utf8(&doc.contents).ok();
        Ok(json::object([
            ("document", text(document)),
            ("kind", text(doc.kind.name())),
            ("file", doc.file.as_ref().map_or(Value::Null, |file| text(&file.name))),
            ("sha256", text(&sha256_hex(&doc.contents))),
            ("dirty", Value::Bool(doc.dirty())),
            ("contents", contents.map_or(Value::Null, text)),
        ]))
    }

    /// The host editor's change of a document's contents: it becomes dirty until it is saved.
    pub fn edit(&mut self, document: &str, contents: &[u8]) -> Result<(), Error> {
        self.doc(document)?.contents = contents.to_vec();
        Ok(())
    }

    fn doc(&mut self, document: &str) -> Result<&mut Doc, Error> {
        self.documents.get_mut(document).ok_or_else(|| no_document(document))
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

    /// The document whose file lies at `at`: the live session, or another open one.
    fn holder(&self, at: &Path) -> Option<&str> {
        if self.saved_as.as_ref().is_some_and(|(place, _)| place.at == at) {
            return Some(SESSION_DOCUMENT);
        }
        let held = |doc: &Doc| doc.file.as_ref().is_some_and(|file| file.at == at);
        self.documents.iter().find(|(_, doc)| held(doc)).map(|(id, _)| id.as_str())
    }

    /// Refuses to write `document`, or an export (`None`), over the file of another open document.
    fn free(&self, document: Option<&str>, place: &Place) -> Result<(), Error> {
        match self.holder(&place.at) {
            Some(holder) if document != Some(holder) => Err(Error::new(
                layer_code::ARGUMENT_FORM,
                format!("`{}` is the file of another open document", place.name),
            )),
            _ => Ok(()),
        }
    }

    /// `file.document.open`'s answer for the open document `document`.
    fn opened(&self, document: &str) -> Value {
        let doc = &self.documents[document];
        opened_json(document, doc.kind, doc.file.as_ref(), &sha256_hex(&doc.contents), doc.dirty())
    }
}

fn opened_json(document: &str, kind: DocumentKind, file: Option<&Place>, sha256: &str, dirty: bool) -> Value {
    json::object([
        ("document", text(document)),
        ("kind", text(kind.name())),
        ("file", file.map_or(Value::Null, |file| text(&file.name))),
        ("sha256", text(sha256)),
        ("dirty", Value::Bool(dirty)),
    ])
}

fn saved_json(document: &str, file: &str, sha256: &str) -> Value {
    json::object([("document", text(document)), ("file", text(file)), ("sha256", text(sha256))])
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
}

impl Held for DocumentStore {
    fn with<T>(&mut self, f: impl FnOnce(&mut DocumentStore) -> Result<T, Error>) -> Result<T, Error> {
        f(self)
    }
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
        store.untitled += 1;
        let id = format!("untitled-{}", store.untitled);
        store.documents.insert(id.clone(), Doc { kind, file: None, contents, saved: None });
        Ok(json::object([("document", text(&id)), ("kind", text(kind.name())), ("untitled", Value::Bool(true))]))
    })
}

/// Opens `file`, or gives the open document whose file it is. The live session is one, once it was saved as a document.
fn open(held: &mut impl Held, file: &str) -> Result<Value, Error> {
    let Some(kind) = kind_of(file) else {
        return Err(Error::new(layer_code::ARGUMENT_FORM, format!("`{file}` is not a log or a script")));
    };
    let files = held.with(|store| Ok(store.files.clone()))?;
    let place = Place { name: file.to_owned(), at: files.place(file)? };
    match held.with(|store| Ok(store.holder(&place.at).map(str::to_owned)))? {
        Some(session) if session == SESSION_DOCUMENT => {
            let (live, saved) = held.with(|store| Ok((store.live(), store.saved_as.clone())))?;
            let sha256 = sha256_hex(&live.bytes()?);
            let dirty = saved.as_ref().is_none_or(|(_, saved)| *saved != sha256);
            return Ok(opened_json(SESSION_DOCUMENT, kind, saved.as_ref().map(|(place, _)| place), &sha256, dirty));
        }
        Some(document) => return held.with(|store| Ok(store.opened(&document))),
        None => {}
    }
    let contents = files.read(file)?;
    held.with(|store| {
        // Its first name may be the id of a document that has another file by now.
        let numbered = (2u64..).map(|n| format!("{file}-{n}"));
        let mut names = std::iter::once(file.to_owned()).chain(numbered);
        let id = names.find(|id| !store.documents.contains_key(id)).unwrap_or_default();
        let saved = Some(sha256_hex(&contents));
        store.documents.insert(id.clone(), Doc { kind, file: Some(place), contents, saved });
        Ok(store.opened(&id))
    })
}

fn save(held: &mut impl Held, document: &str) -> Result<Value, Error> {
    if document == SESSION_DOCUMENT {
        return save_session(held);
    }
    let (files, place, bytes) = held.with(|store| {
        let files = store.files.clone();
        let doc = store.doc(document)?;
        let Some(place) = doc.file.clone() else {
            return Err(Error::new(layer_code::ARGUMENT_FORM, "an untitled document is saved with `save_as`"));
        };
        Ok((files, place, doc.contents.clone()))
    })?;
    write_document(held, files.as_ref(), document, place, &bytes)
}

fn save_as(held: &mut impl Held, document: &str, destination: &str) -> Result<Value, Error> {
    let session = document == SESSION_DOCUMENT;
    let (files, kind) = held.with(|store| {
        let kind = if session { DocumentKind::Log } else { store.doc(document)?.kind };
        Ok((store.files.clone(), kind))
    })?;
    if kind_of(destination) != Some(kind) {
        let detail = match session {
            true => "the live session is saved as a `.c600log`",
            false => "the destination names another kind of document",
        };
        return Err(Error::new(layer_code::ARGUMENT_FORM, detail));
    }
    let place = Place { name: destination.to_owned(), at: files.place(destination)? };
    held.with(|store| store.free(Some(document), &place))?;
    if session {
        let bytes = held.with(|store| Ok(store.live()))?.bytes()?;
        files.write(destination, &bytes)?;
        let sha256 = sha256_hex(&bytes);
        return held.with(|store| {
            store.saved_as = Some((place, sha256.clone()));
            Ok(saved_json(document, destination, &sha256))
        });
    }
    let bytes = held.with(|store| Ok(store.doc(document)?.contents.clone()))?;
    write_document(held, files.as_ref(), document, place, &bytes)
}

/// Writes an open document's `bytes` at `place`, which is its file from then on. What was typed since stays unsaved.
fn write_document(
    held: &mut impl Held,
    files: &dyn Files,
    document: &str,
    place: Place,
    bytes: &[u8],
) -> Result<Value, Error> {
    files.write(&place.name, bytes)?;
    let sha256 = sha256_hex(bytes);
    let answer = saved_json(document, &place.name, &sha256);
    held.with(|store| {
        if let Some(doc) = store.documents.get_mut(document) {
            (doc.file, doc.saved) = (Some(place), Some(sha256));
        }
        Ok(answer)
    })
}

/// Saves the live session's log where it was saved last among the documents, or in the session's own files.
fn save_session(held: &mut impl Held) -> Result<Value, Error> {
    let (live, saved_as, files, name) = held.with(|store| {
        let saved_as = store.saved_as.as_ref().map(|(place, _)| place.clone());
        let files = if saved_as.is_some() { store.files.clone() } else { store.own() };
        Ok((store.live(), saved_as, files, store.session_file().to_owned()))
    })?;
    let bytes = live.bytes()?;
    files.write(&name, &bytes)?;
    let sha256 = sha256_hex(&bytes);
    held.with(|store| {
        if let Some((place, saved)) = &mut store.saved_as {
            if Some(&*place) == saved_as.as_ref() {
                saved.clone_from(&sha256);
            }
        }
        Ok(saved_json(SESSION_DOCUMENT, &name, &sha256))
    })
}

fn compile_document(held: &mut impl Held, document: &str) -> Result<Value, Error> {
    let model = held.with(|store| Ok(store.model.clone()))?;
    if document == SESSION_DOCUMENT {
        let bytes = held.with(|store| Ok(store.live()))?.bytes()?;
        return Ok(compiled_json(document, &compile(&model.kernel, &bytes)));
    }
    let (kind, contents) = held.with(|store| store.doc(document).map(|doc| (doc.kind, doc.contents.clone())))?;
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
        let dirty = store.doc(document)?.dirty();
        if dirty && !discard {
            return Err(Error::new(
                layer_code::CONFIRMATION_REQUIRED,
                "a document with unsaved changes closes only with `discard`",
            ));
        }
        store.documents.remove(document);
        Ok(json::object([("document", text(document)), ("discarded", Value::Bool(dirty))]))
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

fn export(held: &mut impl Held, format: LogFormat, destination: &str) -> Result<Value, Error> {
    let files = held.with(|store| Ok(store.files.clone()))?;
    let place = Place { name: destination.to_owned(), at: files.place(destination)? };
    let (model, live) = held.with(|store| {
        store.free(None, &place)?;
        Ok((store.model.clone(), store.live()))
    })?;
    let written = model.export(live.bytes()?, format, destination.ends_with(".gz"))?;
    held.decide()?;
    files.write(destination, &written)?;
    Ok(json::object([
        ("format", text(format.name())),
        ("file", text(destination)),
        ("sha256", text(&sha256_hex(&written))),
    ]))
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

fn exit(held: &mut impl Held) -> Result<Value, Error> {
    let (by_journal, unsaved, open) =
        held.with(|store| Ok((store.by_journal, store.unsaved(), store.documents.len())))?;
    let mut answer = match save_session(held) {
        Err(error) if by_journal && error.code == layer_code::ROW_NOT_BUILT => {
            if unsaved > 0 {
                return Err(Error::new(
                    layer_code::CONFIRMATION_REQUIRED,
                    format!("this session has no log to keep unsaved documents ({unsaved}): save or close them first"),
                ));
            }
            json::object([("document", text(SESSION_DOCUMENT)), ("file", Value::Null), ("sha256", Value::Null)])
        }
        written => written?,
    };
    if let Value::Object(fields) = &mut answer {
        fields.insert("documents".to_owned(), Value::Int(open as i64));
    }
    Ok(answer)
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
    /// (`CommandLayer::set_document_worker`): a long answer sets `ending` before it keeps a check or writes a file, and does
    /// neither when it finds it set. It does not keep the store, so a thread that is still at work when the session goes
    /// holds nothing of it.
    pub fn worker(&self, ending: Arc<AtomicBool>) -> DocumentWorker {
        DocumentWorker { store: Arc::downgrade(&self.0), ending }
    }

    /// Calls `f` with the store.
    pub fn with<T>(&self, f: impl FnOnce(&mut DocumentStore) -> T) -> T {
        f(&mut self.0.lock().unwrap_or_else(PoisonError::into_inner))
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
    /// Set by whoever ends the thread's job first.
    ending: Arc<AtomicBool>,
}

fn cancelled() -> Error {
    Error::new(layer_code::BY_USER, "the job was cancelled")
}

impl Held for DocumentWorker {
    fn with<T>(&mut self, f: impl FnOnce(&mut DocumentStore) -> Result<T, Error>) -> Result<T, Error> {
        Held::with(&mut SharedDocuments(self.store.upgrade().ok_or_else(cancelled)?), f)
    }

    fn decide(&mut self) -> Result<(), Error> {
        match self.ending.swap(true, Ordering::SeqCst) {
            true => Err(cancelled()),
            false => Ok(()),
        }
    }
}