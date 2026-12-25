//! The session's services (K2's package P3): the documents, the provenance reader, the recorder, the module versions and
//! the views that the command layer asks its host for.
//!
//! The host calls [`install`] once for every layer it opens, new or reopened, before any command reaches it, [`accept`]
//! once the session is the host's, and [`run_jobs`] wherever it runs the layer's jobs: there is no second way in. A
//! service that does not open leaves its rows refused with its own reason, and the session opens without it;
//! [`m6h_services`] names it. The exports of this package live here, and their C# declarations in
//! `HostLibrary.Services.cs`; each writes its answer for [`crate::m6h_answer`].
//!
//! The documents lie in the folders the solver opened ([`m6h_open_folder`]) and nowhere else. The live session's log and
//! its recovery checkpoints lie in [`SAVES`] in the session's own folder, which no document names. All sessions of the
//! program share one table of the files that a document, a save, an export or a session's log has ([`Places`]), and the
//! unsaved documents that a session's last exit kept in its log are open again when the session is. An export has its file
//! from the moment that its row is admitted, so one whose file is another's is refused at once, and no job begins.
//!
//! ## A document in an answer
//!
//! Every answer names a document by the same object, `{"document", "number", "kind", "file", "sha256", "edit", "dirty",
//! "readable"}`: its id; the number of this opening of it, which no other opening in the session has; `script` or `log`; its
//! file as `file.document.open` takes it, or null while it is untitled; the SHA-256 and the number of its text (`edit`, new
//! with every change of the text); whether no file holds that text for certain, which is so while a save of it is under
//! way; and whether the text is UTF-8. What is not known is null.
//! [`m6h_documents`] lists one for each open document, [`m6h_document`] adds the text, and [`m6h_edit_document`] answers the
//! new one.
//!
//! The receipt of `file.document.new`, `.open`, `.save`, `.save_as` and `.close` and of `app.exit` has it as `document`
//! ([`crate::results`]), and so has [`crate::m6h_invoke`]'s answer, with `made`: whether the row made the document, and not
//! found it open. A save tells the text that it wrote (`sha256`, `edit`), and `dirty` whether the document has another one
//! by now. `new` adds `untitled`, `close` adds `discarded`, and an exit adds `documents`, how many were open, and
//! `unwritten`, null or the log that was not written and why (`{"file", "code", "message"}`). For the live session,
//! `document` is `session`, and `number`, `edit` and `readable` are null: it has no text of its own here. A row that was
//! refused tells the document and the file that it named, with `made` false; the receipt's `code` and `message` say why.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::{Arc, LazyLock, Mutex, MutexGuard, PoisonError};

use c600_command::code::ENGINE_LOST;
use c600_command::documents::{
    DOCUMENT_CLOSE_ROW, DOCUMENT_NEW_ROW, DOCUMENT_OPEN_ROW, DOCUMENT_SAVE_AS_ROW, DOCUMENT_SAVE_ROW, EXIT_ROW,
    SESSION_DOCUMENT,
};
use c600_command::{CommandLayer, Error, JobEnd, JobOutput, ModuleVersions, Receipt, Recording, Status, Table};
use c600_jumble::Context as Exact;
use c600_kernel::json::{self, Value};
use c600_kernel::Kernel;
use c600_session::code::DISK_FULL;
use c600_session::documents::{DocumentStore, Folders, FsFiles, Places, SharedDocuments};
use c600_session::JournalStore;
use c600_tools::views::{self, SessionViews};
use c600_tools::workspace::{self, Reader};

use crate::results::Refusal;
use crate::turns::Puzzle;
use crate::{utf8, with_host, Failure, ShellHost, LOCAL, M6H_E_HOST, M6H_E_INVALID_ARGUMENT, M6H_E_SESSION, VIEW};

/// The version of this module's answers.
pub const SERVICES_VERSION: i64 = 1;
/// The folder in a session's folder that holds the live session's log and its recovery checkpoints.
pub const SAVES: &str = "saves";
/// The name of the live session's log in [`SAVES`]; the checkpoints are named after it.
const SESSION_LOG: &str = "session.c600log";
/// The services, by the names [`m6h_services`] gives them.
const NAMES: [&str; 5] = ["documents", "modules", "provenance", "recording", "views"];

/// The files that a document, a save, an export or a session's log of this program has. One table for every session of
/// every host: the thread of an ended session keeps the file that it writes from the next session, until it has ended.
static PLACES: LazyLock<Places> = LazyLock::new(Places::default);

/// The active version of each user module, by its closure digest in hex: the editor library activates the modules, and the
/// shell says here what is active ([`m6h_active_module`]).
#[derive(Clone, Default)]
struct Versions(Arc<Mutex<BTreeMap<String, String>>>);

impl Versions {
    fn held(&self) -> MutexGuard<'_, BTreeMap<String, String>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl ModuleVersions for Versions {
    fn active(&self, module: &str) -> Option<String> {
        self.held().get(module).cloned()
    }
}

/// What a session's services keep. The session holds it and may move to the key worker with it, so it is `Send`. The
/// documents read the session's journal, so a session that closes gives this up with its layer.
#[derive(Default)]
pub struct Services {
    reader: Option<Reader>,
    versions: Versions,
    documents: Option<(Folders, SharedDocuments)>,
    views: Option<SessionViews>,
    /// Why a service is absent, by its name in [`NAMES`].
    absent: BTreeMap<&'static str, Error>,
}

impl Services {
    /// The reader that admits previews by their provenance, or `None` when the session is closed. A host that ran a program
    /// hands it the run's blocks and pick records (`Reader::keep_run`).
    pub fn reader(&self) -> Option<&Reader> {
        self.reader.as_ref()
    }

    /// How many open documents have changes that no file holds for certain. They go with these services.
    pub fn unsaved(&self) -> usize {
        self.documents.as_ref().map_or(0, |(_, documents)| documents.with(|store| store.unsaved()))
    }

    /// What became of the unsaved documents that the session's last exit kept in its log: `{"back", "kept", "unread"}`, the
    /// ids of those that are open again, the files in [`SAVES`] that keep what does not read, and null or why the log has
    /// not been read (`{"code", "message"}`). Null when the session has no documents.
    pub fn drafts(&self) -> Value {
        self.documents.as_ref().map_or(Value::Null, |(_, documents)| documents.with(|store| store.drafts()))
    }

    /// The session ends, and nothing in it is unsaved. What its log still keeps of its last exit was saved or discarded
    /// since, so it goes; where that is not written, it comes back once more, and no text is lost.
    pub(crate) fn end(&self) {
        if let Some((_, documents)) = &self.documents {
            let _ = documents.forget();
        }
    }

    /// The document that a command was about, for its receipt (see the module's documentation): the answer of a row that
    /// runs at once, or the document and the file that a refused one named. `None` for every other row, and while there are
    /// no documents.
    pub(crate) fn concerned(
        &self,
        layer: &CommandLayer<JournalStore>,
        row: &str,
        args: &Value,
        answer: &Result<Receipt, Error>,
    ) -> Option<Value> {
        let document = match row {
            EXIT_ROW => Some(SESSION_DOCUMENT),
            DOCUMENT_NEW_ROW | DOCUMENT_OPEN_ROW | DOCUMENT_SAVE_ROW | DOCUMENT_SAVE_AS_ROW | DOCUMENT_CLOSE_ROW => {
                args.get("document").and_then(Value::as_str)
            }
            _ => return None,
        };
        let (_, documents) = self.documents.as_ref()?;
        if let Ok(Receipt { status: Status::Completed(completion), .. }) = answer {
            return completion.result.as_ref().and_then(|result| layer.document_result(&result.digest)).cloned();
        }
        let file = args.get("file").or_else(|| args.get("destination")).and_then(Value::as_str);
        let mut told = documents.with(|store| store.told(document, file));
        if let Value::Object(fields) = &mut told {
            fields.insert("made".to_owned(), Value::Bool(false));
        }
        Some(told)
    }

    fn documents(&self) -> Result<&(Folders, SharedDocuments), Failure> {
        self.documents.as_ref().ok_or_else(|| self.failure("documents"))
    }

    /// Why the service `name` answers nothing.
    fn failure(&self, name: &str) -> Failure {
        self.absent.get(name).cloned().map_or_else(|| (M6H_E_HOST, format!("no {name}")), failed)
    }
}

/// Where a session is and what it is on.
pub struct SessionPlace<'a> {
    pub kernel: &'a Arc<Kernel>,
    /// The exact model, whose `model` the twist menu is pinned against.
    pub exact: &'a Arc<Exact>,
    pub folder: &'a Path,
    pub puzzle: Puzzle,
    /// Whether the session existed before; otherwise its journal starts here.
    pub reopened: bool,
}

/// Installs every service in `layer` but the recorder ([`accept`]). Its store gives the history reader. Nothing is
/// written: the replay of a session that may still be refused passes here.
pub fn install(layer: &mut CommandLayer<JournalStore>, place: &SessionPlace<'_>) -> Result<Services, Refusal> {
    let mut services = Services { reader: Some(workspace::install(layer)), ..Services::default() };
    layer.set_module_versions(Box::new(services.versions.clone()));
    match documents(layer, place) {
        Ok((folders, documents)) => {
            let end = Arc::new(JobEnd::default());
            layer.set_documents(Box::new(documents.clone()));
            layer.set_document_worker(Box::new(documents.worker(end.clone())), end);
            services.documents = Some((folders, documents));
        }
        Err(reason) => {
            layer.refuse_documents(reason.clone());
            services.absent.insert("documents", reason);
        }
    }
    match SessionViews::install(layer) {
        Ok(views) => services.views = Some(views),
        Err(why) => {
            let reason = Error::new(ENGINE_LOST, format!("the views do not open: {why}"));
            views::refuse(layer, reason.clone());
            services.absent.insert("views", reason);
        }
    }
    Ok(services)
}

/// Installs the recorder of `layer`, whose session is now the host's: its journal has the epoch, so the recorder can
/// write the end of a playback that a lost engine left running. If that is not written, recording is absent. The unsaved
/// documents of the session's last exit are open again; while its log does not read, nothing is written over it, and
/// [`Services::drafts`] says why.
pub fn accept(services: &mut Services, layer: &mut CommandLayer<JournalStore>) {
    let recorder = layer.store().recorder();
    if let Err(reason) = layer.set_recorder(Box::new(recorder)) {
        services.absent.insert("recording", reason);
    }
    if let Some((_, documents)) = &services.documents {
        let _ = documents.restore();
    }
}

/// The document store of the session at `place`, with no folder open yet. Nothing is written: the first save makes
/// [`SAVES`], which is a plain folder in the session's own.
fn documents(
    layer: &CommandLayer<JournalStore>,
    place: &SessionPlace<'_>,
) -> Result<(Folders, SharedDocuments), Error> {
    let failed = |error: std::io::Error| Error::new(DISK_FULL, format!("the session's saves do not open: {error}"));
    let saves = FsFiles::inside(place.folder, SAVES).map_err(failed)?;
    let folders = Folders::new(place.folder).map_err(failed)?;
    let history = layer.store().history_reader();
    let files = Box::new(folders.clone());
    let mut store = DocumentStore::new(place.kernel.clone(), Table::h08(), history, files, SESSION_LOG);
    store.set_session_files(Box::new(saves));
    store.set_places(PLACES.clone());
    store.exit_by_journal();
    Ok((folders, SharedDocuments::new(store)))
}

/// A program job that the package ran, by its ID, and its output or the error that ended it.
pub type Finished = (u64, Result<JobOutput, Error>);

/// Brings the views to the session's revision. None of the layer's program jobs is this package's, and the documents'
/// jobs are the layer's own, on their own thread. It runs on the frame thread or the key worker. Views that cannot follow
/// keep what they show, and [`m6h_services`] says why.
pub fn run_jobs(services: &mut Services, layer: &mut CommandLayer<JournalStore>) -> Result<Vec<Finished>, Refusal> {
    if let Some(views) = &mut services.views {
        match views.follow(layer) {
            Ok(()) => drop(services.absent.remove("views")),
            Err(why) => {
                let reason = Error::new(ENGINE_LOST, format!("the views do not follow: {why}"));
                services.absent.insert("views", reason);
            }
        }
    }
    Ok(Vec::new())
}

fn failed(error: Error) -> Failure {
    (M6H_E_HOST, format!("{}: {}", error.code, error.detail))
}

/// The open session's services; a closed session has none.
fn open(shell: &mut ShellHost) -> Result<&mut Services, Failure> {
    let services = shell.turns()?.services();
    if services.reader.is_none() {
        return Err((M6H_E_SESSION, "the session is closed".to_owned()));
    }
    Ok(services)
}

fn text(value: &str) -> Value {
    Value::String(value.to_owned())
}

fn why(error: &Error) -> Value {
    json::object([("code", text(error.code)), ("message", text(&error.detail))])
}

/// The session's recordings, for [`m6h_documents`].
fn recordings(layer: &CommandLayer<JournalStore>) -> Value {
    let row = |(name, recording): (&String, &Recording)| {
        let playable = layer.playable(name);
        json::object([
            ("name", text(name)),
            ("steps", Value::Int(recording.steps.len() as i64)),
            ("playable", Value::Bool(playable.is_ok())),
            ("why", playable.err().as_ref().map_or(Value::Null, why)),
        ])
    };
    Value::Array(layer.recordings().iter().map(row).collect())
}

/// `fields` with this module's version, as an answer.
fn versioned(fields: Value) -> String {
    let mut fields = fields.as_object().cloned().unwrap_or_default();
    fields.insert("version".to_owned(), Value::Int(SERVICES_VERSION));
    Value::Object(fields).canonical()
}

/// The open session's services: `{"version", "services": {name: null | {"code", "message"}}}`, null for a service that is
/// installed, else why it is not. The names are `documents`, `modules`, `provenance`, `recording` and `views`.
///
/// # Safety
///
/// `handle` is a live handle that no other thread is using.
#[no_mangle]
pub unsafe extern "C" fn m6h_services(handle: *mut ShellHost) -> i32 {
    // SAFETY: the contract.
    unsafe {
        with_host(handle, |shell| {
            let services = open(shell)?;
            let rows = json::object(NAMES.map(|name| (name, services.absent.get(name).map_or(Value::Null, why))));
            shell.answer = versioned(json::object([("services", rows)]));
            Ok(())
        })
    }
}

/// Opens the folder at `folder` (an absolute path, UTF-8, `folder_len` bytes) to the session's documents: the solver
/// picked it, or a file in it. `{"version", "folder"}` gives the name its documents begin with: a file in it is
/// `<folder>/<path in it>`, with `/` and spelled as the file system spells it. The folders are the open session's: another
/// session starts with none. A folder that is, holds or lies in a session's folder answers [`M6H_E_HOST`].
///
/// # Safety
///
/// `handle` is a live handle that no other thread is using; `folder` points to its readable bytes.
#[no_mangle]
pub unsafe extern "C" fn m6h_open_folder(handle: *mut ShellHost, folder: *const u8, folder_len: usize) -> i32 {
    // SAFETY: the contract.
    unsafe {
        with_host(handle, |shell| {
            let folder = Path::new(utf8(folder, folder_len, "folder")?);
            if !folder.is_absolute() {
                return Err((M6H_E_INVALID_ARGUMENT, "a folder is an absolute path".to_owned()));
            }
            let name = open(shell)?.documents()?.0.grant(folder).map_err(failed)?;
            shell.answer = versioned(json::object([("folder", text(&name))]));
            Ok(())
        })
    }
}

/// The session's documents: `{"version", "session", "epoch", "folders", "session_file", "active", "documents", "drafts",
/// "moved", "recordings"}`. `session` and `epoch` name the opening of the session that the answer is of, as a receipt's revisions do;
/// `folders` are the names of the open folders; `session_file` is where the live session's log is saved, a document's name
/// only after a save as; `active` is the document that the last `file.document.new` or `.open` gave, or null when it is
/// closed; each document is the module's object; `drafts` is [`Services::drafts`]. `moved` lists the files that
/// an export wrote and whose folder was found moved after that (`{"file", "code", "message"}`); the export is completed all
/// the same, and this can come after its receipt. `recordings` are the session's, by name:
/// `{"name", "steps", "playable", "why"}`, with the number of steps, whether `recording.play` plays it now, and null or why
/// not (`{"code", "message"}`); null while recording is absent, which [`m6h_services`] explains.
///
/// # Safety
///
/// `handle` is a live handle that no other thread is using.
#[no_mangle]
pub unsafe extern "C" fn m6h_documents(handle: *mut ShellHost) -> i32 {
    // SAFETY: the contract.
    unsafe {
        with_host(handle, |shell| {
            let turns = shell.turns()?;
            let revision = turns.position().revision.clone();
            let recordings = turns.layer().map(|layer| recordings(layer));
            let services = open(shell)?;
            let recordings = recordings.ok().filter(|_| !services.absent.contains_key("recording"));
            let (folders, documents) = services.documents()?;
            let names = folders.names().iter().map(|name| text(name)).collect();
            let fields = documents.with(|store| {
                let rows = store.open_documents().into_iter().map(|id| store.told(Some(id), None)).collect();
                json::object([
                    ("session", text(&revision.session)),
                    ("epoch", Value::Int(revision.epoch as i64)),
                    ("folders", Value::Array(names)),
                    ("session_file", text(store.session_file())),
                    ("active", store.active().map_or(Value::Null, text)),
                    ("documents", Value::Array(rows)),
                    ("drafts", store.drafts()),
                    ("moved", store.moved()),
                    ("recordings", recordings.unwrap_or(Value::Null)),
                ])
            });
            shell.answer = versioned(fields);
            Ok(())
        })
    }
}

/// The open document `document` (UTF-8, `document_len` bytes): the module's object with `version` and `contents`, its text.
/// `contents` is null, and `readable` false, when the bytes are not UTF-8: such a text is no empty one. The editor and the
/// document rows read and write these same contents.
///
/// # Safety
///
/// `handle` is a live handle that no other thread is using; `document` points to its readable bytes.
#[no_mangle]
pub unsafe extern "C" fn m6h_document(handle: *mut ShellHost, document: *const u8, document_len: usize) -> i32 {
    // SAFETY: the contract.
    unsafe {
        with_host(handle, |shell| {
            let document = utf8(document, document_len, "document")?;
            let fields = open(shell)?.documents()?.1.with(|store| store.document(document)).map_err(failed)?;
            shell.answer = versioned(fields);
            Ok(())
        })
    }
}

/// Makes `contents` (UTF-8, `contents_len` bytes, null with 0 for none) the contents of the open document `document`
/// (UTF-8, `document_len` bytes): it is dirty until `file.document.save`. Nothing is written to a file. The answer is the
/// module's object of the document as it is now, with `version`.
///
/// # Safety
///
/// `handle` is a live handle that no other thread is using; `document` points to its readable bytes, and `contents` is null
/// with length 0 or points to its own.
#[no_mangle]
pub unsafe extern "C" fn m6h_edit_document(
    handle: *mut ShellHost,
    document: *const u8,
    document_len: usize,
    contents: *const u8,
    contents_len: usize,
) -> i32 {
    // SAFETY: the contract.
    unsafe {
        with_host(handle, |shell| {
            let document = utf8(document, document_len, "document")?;
            let contents = match (contents.is_null(), contents_len) {
                (true, 0) => "",
                _ => utf8(contents, contents_len, "contents")?,
            };
            let edited = open(shell)?.documents()?.1.with(|store| {
                store.edit(document, contents.as_bytes())?;
                Ok(store.told(Some(document), None))
            });
            shell.answer = versioned(edited.map_err(failed)?);
            Ok(())
        })
    }
}

/// Says that the active version of the user module `module` (UTF-8, `module_len` bytes) is the closure `digest` (64
/// lowercase hexadecimal digits, `digest_len` 64), as the editor library's activation answers it, or none (`digest_len`
/// 0). A recording names the version with each step of the module, and a playback checks it. The versions are the open
/// session's: another session starts with none.
///
/// # Safety
///
/// `handle` is a live handle that no other thread is using; `module` points to its readable bytes, and `digest` is null
/// with length 0 or points to its own.
#[no_mangle]
pub unsafe extern "C" fn m6h_active_module(
    handle: *mut ShellHost,
    module: *const u8,
    module_len: usize,
    digest: *const u8,
    digest_len: usize,
) -> i32 {
    // SAFETY: the contract.
    unsafe {
        with_host(handle, |shell| {
            let module = utf8(module, module_len, "module name")?;
            let digest = if digest_len == 0 { "" } else { utf8(digest, digest_len, "digest")? };
            let hex = digest.bytes().all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte));
            if module.is_empty() || !(digest.is_empty() || (digest.len() == 64 && hex)) {
                return Err((M6H_E_INVALID_ARGUMENT, "a module's version is 64 lowercase hex digits".to_owned()));
            }
            let mut held = open(shell)?.versions.held();
            match digest {
                "" => held.remove(module),
                _ => held.insert(module.to_owned(), digest.to_owned()),
            };
            Ok(())
        })
    }
}

/// The session's views: `{"version", "views": [{"view", "source", "drawn", "status"}]}`, Global and Local first, then the
/// further views the solver opened with `view.open`. `drawn` is whether a frame draws the view now, as the pane table and
/// Local's visibility say; the renderer has no surface for a further view yet. `status` is `current`, `empty`,
/// `loading`, `error`, `stale` or `busy`.
///
/// # Safety
///
/// `handle` is a live handle that no other thread is using.
#[no_mangle]
pub unsafe extern "C" fn m6h_views(handle: *mut ShellHost) -> i32 {
    // SAFETY: the contract.
    unsafe {
        with_host(handle, |shell| {
            let paned = |view| shell.panes.iter().flatten().any(|pane| pane.view == view);
            let global = paned(VIEW) || shell.panes.iter().all(Option::is_none);
            let local = shell.local_open && shell.local_visible && paned(LOCAL);
            let services = open(shell)?;
            let views = services.views.as_ref().map(|views| views.json(global, local));
            let views = views.ok_or_else(|| services.failure("views"))?;
            shell.answer = versioned(json::object([("views", views)]));
            Ok(())
        })
    }
}
