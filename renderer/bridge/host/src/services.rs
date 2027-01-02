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
//! documents that a session's last exit kept are open again when the session is, each with its file where that is there
//! still (`saves/places.json` has the folders, for this machine alone). An export has its file
//! from the moment that its row is admitted, so one whose file is another's is refused at once, and no job begins.
//!
//! While a session is the host's, what its exit would keep of its documents is also written as they change, on a thread of
//! its own ([`c600_session::documents::keeper`]): so a crash takes the last seconds of them and no more. No row does that, no
//! receipt tells it, and it changes no document. A program's run and [`m6h_keep_texts`] ask for it at once.
//!
//! ## A document in an answer
//!
//! Every answer names a document by the same object, `{"document", "number", "kind", "file", "sha256", "edit", "dirty",
//! "readable"}`: its id; the number of this opening of it, which no other opening in the session has; `script`, `log` or
//! `notebook`; its file as `file.document.open` takes it, or null while it is untitled; the SHA-256 and the number of its
//! text (`edit`, new with every change of the text); whether no file holds that text for certain, which is so while a save
//! of it is under way; and whether the text is UTF-8. What is not known is null.
//! [`m6h_documents`] lists one for each open document, [`m6h_document`] adds the text, and [`m6h_edit_document_on`] answers the
//! new one.
//!
//! The receipt of `file.document.new`, `.open`, `.save`, `.save_as` and `.close` and of `app.exit` has it as `document`
//! ([`crate::results`]), and so has [`crate::m6h_invoke`]'s answer, with `made`: whether the row made the document, and not
//! found it open. A save tells the text that it wrote (`sha256`, `edit`), and `dirty` whether the document has another one
//! by now. `new` adds `untitled`, `close` adds `discarded`, and an exit adds `documents`, how many were open, and
//! `unwritten`, null or the log that was not written and why (`{"file", "code", "message"}`). A save or an exit of a
//! session of which no log can be made has null as `file`, `sha256` and `dirty`, and as `no_log` why (`{"file", "code",
//! "message"}`, `file` null or the one that the solver chose for it): a log larger than any reader takes, more layers of
//! locks than it has room for. Every open document is kept with the solve, for its next opening, and the solve itself is
//! whole in its journal. An exit that cannot keep the documents is refused. A lock that this version cannot read costs no
//! log: it is in there as closed, without what it holds, and a save, an exit and an export as a log say how many there are as
//! `unread_locks`. For the live session,
//! `document` is `session`, and `number`, `edit` and `readable` are null: it has no text of its own here. A row that was
//! refused tells the document and the file that it named, with `made` false; the receipt's `code` and `message` say why.
//! Where the folder could not confirm that a file which was written and read back outlasts a power cut, as a network folder
//! cannot, the answer of the save, of the exit and of the export (its result) has the words for that as `unconfirmed`.
//!
//! ## A scramble in an answer
//!
//! The answer to `session.scramble` that staged one has it as `"scramble": {"generator", "length", "phase", "seed"}`: the
//! rule that drew the turns, how many there are, the phase of the draft that holds them, and the seed that gives them
//! again. They are the program's choice where the row had `null`.
//!
//! ## An expectation
//!
//! A window sends a row with what it shows ([`m6h_invoke_on`]), and the row runs only while that is so: `{"opening"}` for most
//! rows; `{"opening", "document": {"document", "number", "edit", "sha256", "file"}}` for a row of one document; and
//! `{"opening", "unsaved": [{"document", "number", "edit"}, ...]}`, every unsaved document by its id, for `app.exit`. When it
//! is not so, nothing runs and the answer is `{"code": "KN5:stale.revision_changed", "opening", "current"}`: the opening now,
//! and in `current` what the expectation would say now, the `document` object (null when it is not open), the `unsaved` list
//! (empty when nothing is), or null for a row that names neither.
//!
//! A Save As and an export that a window sends write over no file by themselves. When the file is there and is not the
//! document's own, nothing is written, and the answer is the refused receipt with `KN5:input.confirmation_required` in
//! `status` and `"exists": true` beside it. The window asks the solver, and sends the row again with `"replace": true` in the
//! expectation, which only the rows that write a file know. The record of a solve as a file (`file.solve.record.export`) is
//! such an export, and so are a set of macros, the keys and the certificate of a macro (`file.certificate.export`), which ask
//! also when nobody sends an expectation. A file that another document or operation has is refused in every case, with
//! another code and without `exists`. A row without an expectation, a key and a program write over the file, as the row says.
//!
//! The result of an export in a form that has no locks (`c600`, `mpult`) has the number of the solve's closed layers of locks
//! as `closed_locks`, if there are any: they stayed behind. A window that asks the solver about that first says
//! `"without_locks": false` in the expectation. Then such an export is refused in the same way, with `closed_locks` beside
//! `status` and without `exists`, and the window sends the row again with `"without_locks": true` once the solver agreed.
//! Each of the two questions needs its own yes, and they are asked one after the other.
//!
//! ## Two texts of one document
//!
//! A document whose own file has another text than the one that it read or saved there has `changed` as the `state` of its
//! `place`. No save of it writes over that file, a Save As onto it with `replace` included: it is refused with
//! `KN5:input.confirmation_required` and without `exists`. [`m6h_document_file`] gives the document with the file's text, the
//! window shows both, and [`m6h_choose_document_on`] sends which of the two the solver goes on with. That writes no file: the
//! next save does, and only while the file has the text that was shown.
//!
//! `filter.save` writes over no saved filter by itself either. Where one has the name, the refused receipt
//! (`KN5:input.saved_set_exists`) has it as `"existing": {"name", "version", "digest"}`, and the row is sent again with that very
//! object as `"replace"`: another filter that has the name by then is not replaced, and the answer has that one.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::{Arc, LazyLock, Mutex, MutexGuard, PoisonError};

use c600_command::code::{COMMIT_FATE, ENGINE_LOST};
use c600_command::documents::{
    DocumentKind, Documents, Opened, CERTIFICATE_ROW, DOCUMENT_CLOSE_ROW, DOCUMENT_COMPILE_ROW, DOCUMENT_NEW_ROW,
    DOCUMENT_OPEN_ROW, DOCUMENT_SAVE_AS_ROW, DOCUMENT_SAVE_ROW, EXIT_ROW, KEYMAP_CHECK_ROW, KEYMAP_EXPORT_ROW,
    LOG_EXPORT_ROW, LOG_IMPORT_ROW, MACRO_EXPORT_ROW, RECORD_FILE_ROW, SESSION_DOCUMENT,
};
use c600_command::filter::{FilterRef, SavedFilterRef, FILTER_SAVE_ROW};
use c600_command::layer::kept::{Boxed, Shelf};
use c600_command::{CommandLayer, Error, JobEnd, JobOutput, ModuleVersions, Receipt, Status, Table, SCRAMBLE_ROW};
use c600_jumble::Context as Exact;
use c600_kernel::json::{self, Value};
use c600_kernel::Kernel;
use c600_session::code::DISK_FULL;
use c600_session::documents::keeper::{Bell, Keeper, Pace};
use c600_session::documents::{
    Agreed, DocumentStore, DocumentWorker, Folders, FsFiles, Modules, Places, SharedDocuments, Version,
};
use c600_session::JournalStore;
use c600_tools::workspace::{self, Reader};

use crate::filters;
use crate::further_views::SessionViews;
use crate::results::Refusal;
use crate::turns::{Puzzle, Turns};
use crate::{
    own_stage, utf8, with_host, Failure, ShellHost, LOCAL, M6H_E_HOST, M6H_E_INVALID_ARGUMENT, M6H_E_SESSION, VIEW,
};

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
pub(crate) static PLACES: LazyLock<Places> = LazyLock::new(Places::default);

/// The active version of each user module, by its closure digest in hex: that of a program which the host installed
/// ([`crate::programs::m6h_set_program`]), and what the shell says of a module whose rows it runs itself
/// ([`m6h_active_module`]).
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

    /// A shipped module is there by its name. A version of the solver's own, `cycles@3`, is in the library of own modules,
    /// which this program does not read yet, so nobody can say.
    fn there(&self, name: &str) -> Option<bool> {
        (!name.contains('@')).then(|| c600_module::fork::catalogue().contains_key(name))
    }
}

/// What a session's services keep. The session holds it and may move to the key worker with it, so it is `Send`. The
/// documents read the session's journal, so a session that closes gives this up with its layer.
#[derive(Default)]
pub struct Services {
    pub(super) opening: String,
    key_target: Option<Value>,
    reader: Option<Reader>,
    versions: Versions,
    documents: Option<(Folders, SharedDocuments)>,
    /// Writes the documents while the session is the host's ([`Services::keep_texts`]).
    keeper: Option<Keeper>,
    pub(crate) views: Option<SessionViews>,
    pub(crate) backup: crate::backup::Desk,
    pub(crate) setups: crate::setups::Setups,
    pub(crate) effects: crate::readings::effects::Effects,
    pub(crate) laying: crate::readings::places::Laying,
    pub(crate) fourth: crate::readings::fourth::Fourth,
    pub(crate) names: crate::find::Names,
    pub(crate) pieces: crate::readings::piece::Pieces,
    pub(crate) moved: crate::readings::moved::Moved,
    /// Why a service is absent, by its name in [`NAMES`].
    absent: BTreeMap<&'static str, Error>,
}

/// An open script of the session.
pub(crate) struct Script {
    pub id: String,
    /// The digest of its text ([`text_digest`]).
    pub digest: String,
    /// Whether no file holds the text for certain.
    pub unsaved: bool,
}

/// The digest of a script's text with plain line ends, as the editor's field has it: the ends that its file has say nothing
/// of whose text it is (BND.19).
pub(crate) fn text_digest(contents: &str) -> String {
    c600_digest::sha256_hex(contents.replace("\r\n", "\n").as_bytes())
}

/// The open script that holds the text with the SHA-256 `digest`, by its id: the active one, or the only one.
pub(crate) fn script_with(documents: &SharedDocuments, digest: &str) -> Option<String> {
    documents.with(|store| {
        let holds = |id: &str| script_of(store, id).filter(|script| script.digest == digest).map(|script| script.id);
        if let Some(active) = store.active().and_then(holds) {
            return Some(active);
        }
        let mut held = store.open_documents().into_iter().filter_map(holds);
        held.next().filter(|_| held.next().is_none())
    })
}

/// The open script `id`, when it holds the text with the SHA-256 `digest`.
pub(crate) fn script_named(documents: &SharedDocuments, id: &str, digest: &str) -> Option<String> {
    let script = documents.with(|store| script_of(store, id));
    script.filter(|script| script.digest == digest).map(|script| script.id)
}

/// Whether the file of the open script `id` has another text by now, for a thread beside the frame: it reads the file.
pub(crate) fn file_changed(documents: &mut DocumentWorker, id: &str) -> Result<bool, String> {
    let unread = |_| "its file cannot be looked at now, and may have another text; try again".to_owned();
    documents.changed(id).map_err(unread)
}

fn script_of(store: &DocumentStore, id: &str) -> Option<Script> {
    let told = store.document(id).ok()?;
    let kind = told.get("kind").and_then(Value::as_str);
    let contents = told.get("contents").and_then(Value::as_str);
    let digest = text_digest(contents.filter(|_| kind == Some(DocumentKind::Script.name()))?);
    Some(Script { id: id.to_owned(), digest, unsaved: told.get("dirty") == Some(&Value::Bool(true)) })
}

impl Services {
    /// Called only for an admitted job, still inside the host call that submitted it.
    pub(super) fn admit(&self, row: &str, args: &Value) {
        let Some((_, documents)) = &self.documents else { return };
        if row == DOCUMENT_COMPILE_ROW {
            if let Some(id) = args.get("document").and_then(Value::as_str) {
                documents.admit(id);
            }
        }
    }

    /// The reader that admits previews by their provenance, or `None` when the session is closed. A host that ran a program
    /// hands it the run's blocks and pick records (`Reader::keep_run`).
    pub fn reader(&self) -> Option<&Reader> {
        self.reader.as_ref()
    }

    /// How many documents are open.
    pub(crate) fn open(&self) -> usize {
        self.documents.as_ref().map_or(0, |(_, documents)| documents.with(|store| store.open_documents().len()))
    }

    /// How many open documents have changes that no file holds for certain. They go with these services.
    pub fn unsaved(&self) -> usize {
        self.documents.as_ref().map_or(0, |(_, documents)| documents.with(|store| store.unsaved()))
    }

    /// The same without those that the solver agreed to lose, each as it is now, by an expectation ([`gives_up`]) of the
    /// session `opening`.
    pub(crate) fn unsaved_but(&self, opening: &str, agreed: &Value) -> usize {
        let Some((_, documents)) = self.documents.as_ref() else { return 0 };
        let now = documents.with(|store| store.unsaved_marks());
        now.as_array().unwrap_or_default().iter().filter(|mark| !names(agreed, opening, mark)).count()
    }

    /// Closes in memory the documents whose unsaved changes the solver agreed to lose by this expectation of the session
    /// `opening`, which ends now. Another one can be there since it was compared, for the keeper reads on its own thread
    /// what did not read at the opening. Nobody was asked about that one: it stays, and the folder keeps what it has.
    pub(crate) fn give_up(&self, opening: &str, agreed: &Value) {
        let Some((_, documents)) = self.documents.as_ref() else { return };
        documents.with(|store| {
            let marks = store.unsaved_marks();
            let given = marks.as_array().unwrap_or_default().iter().filter(|mark| names(agreed, opening, mark));
            for id in given.filter_map(|mark| mark.get("document")?.as_str()) {
                let _ = store.close(id, true);
            }
        });
    }

    /// What became of the unsaved documents that the session's last exit kept in its log: `{"back", "kept", "unread"}`, the
    /// ids of those that are open again, the files in [`SAVES`] that keep what does not read, and null or why the log has
    /// not been read (`{"code", "message"}`): at the opening ([`accept`]) or after a save that did not know what it left
    /// ([`Services::concerned`]). Null when the session has no documents.
    pub fn drafts(&self) -> Value {
        self.documents.as_ref().map_or(Value::Null, |(_, documents)| documents.with(|store| store.drafts()))
    }

    /// The session is the host's, and its documents came back: from now on they are written as they change, until its end.
    pub(crate) fn keep_texts(&mut self, pace: Pace) {
        let digest = |text: &[u8]| std::str::from_utf8(text).ok().map(text_digest);
        self.keeper = self.documents.as_ref().map(|(_, docs)| Keeper::start(docs, pace, digest));
    }

    /// What asks for the documents to be written now, and tells what became of it; it holds nothing of the session.
    pub(crate) fn texts(&self) -> Option<Bell> {
        self.keeper.as_ref().map(Keeper::bell)
    }

    /// The unsaved scripts that were written with a new text since the last call, each with its digest ([`text_digest`]).
    pub(crate) fn written(&self) -> BTreeMap<String, String> {
        self.keeper.as_ref().map(Keeper::take_kept).unwrap_or_default()
    }

    /// The session ends, and nothing in it is unsaved. What its log still keeps of its last exit was saved or discarded
    /// since, so it goes; where that is not written, it comes back once more, and no text is lost. Nothing is written after
    /// this.
    pub(crate) fn end(&mut self) {
        if let Some(keeper) = &mut self.keeper {
            keeper.stop();
        }
        if let Some((_, documents)) = &self.documents {
            let _ = documents.forget();
        }
    }

    /// The document that a command was about, for its receipt (see the module's documentation): the answer of a row that
    /// runs at once, or the document and the file that a refused one named. `None` for every other row, and while there are
    /// no documents.
    ///
    /// Every save of the session and every exit comes by here, so here the host learns that one does not know whether its
    /// selection of the session's texts lasts. The store then takes no other save before it has read the selection again,
    /// which is done at once. That changes no open text; what does not read is in [`Services::drafts`], and each later save
    /// reads again first and is refused with that reason.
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
        if uncertain(&documents.with(|store| store.drafts())) {
            // A failure is kept in the store's drafts.
            let _ = documents.restore();
        }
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

    /// The open script `id`; `None` for a log and for a text that is not UTF-8.
    pub(crate) fn script(&self, id: &str) -> Option<Script> {
        let (_, documents) = self.documents.as_ref()?;
        documents.with(|store| script_of(store, id))
    }

    /// The text of the open script `id` with plain line ends, as the editor's field has it.
    pub(crate) fn script_text(&self, id: &str) -> Option<String> {
        let (_, documents) = self.documents.as_ref()?;
        let told = documents.with(|store| store.document(id)).ok()?;
        Some(told.get("contents")?.as_str()?.replace("\r\n", "\n"))
    }

    /// Whether another text was seen in the file of the open document `id` and the solver has not chosen one of the two yet.
    pub(crate) fn has_two_texts(&self, id: &str) -> bool {
        let of = |(_, documents): &(Folders, SharedDocuments)| documents.with(|store| store.listed(id).ok());
        let place = self.documents.as_ref().and_then(of).and_then(|told| told.get("place").cloned());
        place.is_some_and(|place| place.get("state").and_then(Value::as_str) == Some("changed"))
    }

    /// The documents for a thread beside the frame, which does not keep them open.
    pub(crate) fn beside(&self) -> Option<DocumentWorker> {
        self.documents.as_ref().map(|(_, documents)| documents.worker(Arc::default()))
    }

    /// The compile of a script finds what its imports name by `modules` from now on.
    pub(crate) fn use_modules(&self, modules: Modules) {
        if let Some((_, documents)) = &self.documents {
            documents.with(|store| store.set_modules(modules));
        }
    }

    /// Every open script.
    pub(crate) fn scripts(&self) -> Vec<Script> {
        self.documents.as_ref().map_or_else(Vec::new, |(_, documents)| {
            documents.with(|store| store.open_documents().into_iter().filter_map(|id| script_of(store, id)).collect())
        })
    }

    /// The name of the open document `id`: the last part of its file, never its path. `None` while it is untitled.
    pub(crate) fn document_name(&self, id: &str) -> Option<String> {
        let (_, documents) = self.documents.as_ref()?;
        let told = documents.with(|store| store.told(Some(id), None));
        let file = told.get("file").and_then(Value::as_str)?;
        file.rsplit(['/', '\\']).next().filter(|name| !name.is_empty()).map(str::to_owned)
    }

    pub(crate) fn documents(&self) -> Result<&(Folders, SharedDocuments), Failure> {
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
    /// Whether the session may still be refused. It then holds nothing in its folder and has no documents until
    /// [`keep_documents`] gives them to it.
    pub pending: bool,
}

/// Installs every service in `layer` but the recorder ([`accept`]). Its store gives the history reader. Nothing is
/// written: the replay of a session that may still be refused passes here.
pub fn install(layer: &mut CommandLayer<JournalStore>, place: &SessionPlace<'_>) -> Result<Services, Refusal> {
    let mut services = Services { reader: Some(workspace::install(layer)), ..Services::default() };
    filters::install(layer)?;
    layer.set_module_versions(Box::new(services.versions.clone()));
    if !place.pending {
        keep_documents(&mut services, layer, place.kernel, place.folder, false);
    }
    let opened = SessionViews::install(layer);
    let absent = |why| {
        let reason = Error::new(ENGINE_LOST, format!("the views do not open: {why}"));
        c600_tools::views::refuse(layer, reason.clone());
        services.absent.insert("views", reason);
    };
    services.views = opened.map_err(absent).ok();
    Ok(services)
}

/// Whether the store, by its `drafts`, does not know if its last selection of the session's texts lasts.
fn uncertain(drafts: &Value) -> bool {
    drafts.get("unread").and_then(|why| why.get("code")).and_then(Value::as_str) == Some(COMMIT_FATE)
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
        // The store keeps a failure in its drafts, which the answer of the opening and [`m6h_documents`] have.
        let _ = documents.restore();
    }
}

/// Gives `layer` the document service of the session that is in `folder`, once in its life. A practice copy has files of its
/// own there (`copy`).
pub(crate) fn keep_documents(
    services: &mut Services,
    layer: &mut CommandLayer<JournalStore>,
    kernel: &Arc<Kernel>,
    folder: &Path,
    copy: bool,
) {
    match documents(layer, kernel, folder, copy) {
        Ok((folders, documents)) => {
            let end = Arc::new(JobEnd::default());
            let (service, worker) = crate::backup::keep(&services.backup, layer.store(), &documents, &end);
            layer.set_documents(service);
            layer.set_document_worker(worker, end);
            services.documents = Some((folders, documents));
        }
        Err(reason) => {
            layer.refuse_documents(reason.clone());
            services.absent.insert("documents", reason);
        }
    }
}

/// The document store of the session in `folder`, with no folder open yet but those that a practice copy has of its own. Nothing is written: the first save makes
/// [`SAVES`], which is a plain folder in the session's own.
fn documents(
    layer: &CommandLayer<JournalStore>,
    kernel: &Arc<Kernel>,
    folder: &Path,
    copy: bool,
) -> Result<(Folders, SharedDocuments), Error> {
    let failed = |error: std::io::Error| Error::new(DISK_FULL, format!("the session's saves do not open: {error}"));
    let saves = FsFiles::inside(folder, SAVES).map_err(failed)?;
    let folders = if copy { Folders::of_copy(folder) } else { Folders::new(folder) }.map_err(failed)?;
    let history = layer.store().history_reader();
    let files = Box::new(folders.clone());
    let mut store = DocumentStore::new(kernel.clone(), Table::h08(), history, files, SESSION_LOG);
    store.set_session_files(Box::new(saves));
    store.set_places(PLACES.clone());
    store.set_jumble_engine(layer.jumble_engine());
    store.exit_by_journal();
    store.set_stage_limits(own_stage::limits().expect("own_stage_limits.json"));
    Ok((folders, SharedDocuments::new(store)))
}

/// A program job that the package ran, by its ID, and its output or the error that ended it.
pub type Finished = (u64, Result<JobOutput, Error>);

/// Brings the views to the session's revision, and ends the jobs of the rows that the host serves itself
/// ([`filters::run_jobs`]). The documents' jobs are the layer's own, on their own thread. It runs on the frame thread or the
/// key worker. A change of solve retires the further views.
pub fn run_jobs(services: &mut Services, layer: &mut CommandLayer<JournalStore>) -> Result<Vec<Finished>, Refusal> {
    if let Some(views) = &mut services.views {
        services.absent.remove("views");
        if let Err(why) = views.follow(layer) {
            let reason = Error::new(ENGINE_LOST, format!("the views do not follow: {why}"));
            services.absent.insert("views", reason);
        }
    }
    Ok(filters::run_jobs(layer))
}

fn failed(error: Error) -> Failure {
    (M6H_E_HOST, format!("{}: {}", error.code, error.detail))
}

/// The documents of the open session for a call that waits for nothing, or why there are none.
pub(crate) fn shared_documents(turns: Option<&mut Turns>) -> Result<SharedDocuments, Error> {
    let services = turns.map(Turns::services).filter(|services| services.reader.is_some());
    let services = services.ok_or_else(|| Error::new(c600_command::code::REVISION_CHANGED, "no solve is open now"))?;
    match (&services.documents, services.absent.get("documents")) {
        (Some((_, documents)), _) => Ok(documents.clone()),
        (None, Some(why)) => Err(why.clone()),
        (None, None) => Err(Error::new(ENGINE_LOST, "the solve has no documents")),
    }
}

/// The open session's services; a closed session has none.
fn open(shell: &mut ShellHost) -> Result<&mut Services, Failure> {
    let services = shell.turns()?.services();
    if services.reader.is_none() {
        return Err((M6H_E_SESSION, "the session is closed".to_owned()));
    }
    Ok(services)
}

pub(crate) fn text(value: &str) -> Value {
    Value::String(value.to_owned())
}

pub(crate) fn why(error: &Error) -> Value {
    json::object([("code", text(error.code)), ("message", text(&error.detail))])
}

/// The session's recordings, for [`m6h_documents`].
fn recordings(layer: &CommandLayer<JournalStore>) -> Value {
    let row = |(name, steps): (String, u64)| {
        let playable = layer.playable(&name);
        json::object([
            ("name", text(&name)),
            ("steps", Value::Int(steps as i64)),
            ("playable", Value::Bool(playable.is_ok())),
            ("why", playable.err().as_ref().map_or(Value::Null, why)),
        ])
    };
    Value::Array(layer.recordings().into_iter().map(row).collect())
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
/// session starts with those of the documents that came back. A folder that is, holds or lies in a session's folder answers [`M6H_E_HOST`].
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

/// The document `told` with its place in the box (ADR-D01.79): `shelf`, one of `notes`, `tools`, `results`, `trials` and
/// `pictures`, and `pinned`, whether it stays as a tab. They are those of the record that its file has in `places`, and
/// without one the shelf of its kind and no pin. A document that came back without its file has the place of that one.
fn shelved(mut told: Value, open: &[Opened], places: &BTreeMap<String, Boxed>) -> Value {
    let id = told.get("document").and_then(Value::as_str);
    let of = open.iter().find(|of| Some(of.document.as_str()) == id);
    let place = of.and_then(|of| places.get(of.file.as_ref()?)).cloned().unwrap_or_default();
    let shelf = place.shelf.map(Shelf::name).or_else(|| of.map(|of| of.kind.shelf()));
    if let Value::Object(fields) = &mut told {
        fields.insert("shelf".to_owned(), shelf.map_or(Value::Null, text));
        fields.insert("pinned".to_owned(), Value::Bool(place.pinned == Some(true)));
    }
    told
}

/// The files that have a place in the box of `layer`'s solve.
fn places(layer: &CommandLayer<JournalStore>) -> BTreeMap<String, Boxed> {
    layer.in_the_box().map(|(file, place)| (file.to_owned(), place)).collect()
}

/// The session's documents: `{"version", "session", "epoch", "folders", "session_file", "active", "documents", "box",
/// "looking", "drafts", "keeping", "moved", "recordings", "opening"}`. `session` and `epoch` name the opening of the session that the
/// answer is of, as a receipt's revisions do; `folders` are the names of the open folders; `session_file` is where the live session's log is saved, a document's name
/// only after a save as; `active` is the document that the last `file.document.new` or `.open` gave, or null when it is
/// closed; each document is the module's object, with `shelf` and `pinned` ([`shelved`]), and with `detached` and `place`
/// while it has no file, or none that has its text, for a reason that lies outside the program (`DocumentStore::listed`):
/// the path in `place` is for the window alone; `box` lists the files that have a place in the box, open or closed, each as
/// `{"file", "kind", "shelf", "pinned", "document", "there"}` and a notebook with `pictures` (`DocumentStore::in_the_box`),
/// where `there` and `pictures` are of the last [`m6h_look_at_box`], and `looking` says whether one is under way; a document
/// without a file of its own is in `documents` alone; `drafts` is [`Services::drafts`]; `keeping` is null, or why the documents are
/// not written while the session is open (`{"code", "message"}`), which is tried again meanwhile. `moved` lists the files that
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
            let of_layer = |layer: &mut CommandLayer<JournalStore>| (Some(recordings(layer)), places(layer));
            let (recordings, places) = turns.layer().map(of_layer).unwrap_or_default();
            let services = open(shell)?;
            let recordings = recordings.filter(|_| !services.absent.contains_key("recording"));
            let trouble = services.texts().and_then(|texts| texts.trouble());
            let (folders, documents) = services.documents()?;
            let names = folders.names().iter().map(|name| text(name)).collect();
            let looking = documents.looking();
            let fields = documents.with(|store| {
                let open = store.opened();
                let told = store.open_documents().into_iter().filter_map(|id| store.listed(id).ok());
                let rows = told.map(|told| shelved(told, &open, &places)).collect();
                let boxed = store.in_the_box(places.iter().map(|(file, place)| (file.as_str(), place.clone())));
                json::object([
                    ("session", text(&revision.session)),
                    ("epoch", Value::Int(revision.epoch as i64)),
                    ("folders", Value::Array(names)),
                    ("session_file", text(store.session_file())),
                    ("active", store.active().map_or(Value::Null, text)),
                    ("documents", Value::Array(rows)),
                    ("box", boxed),
                    ("looking", Value::Bool(looking)),
                    ("drafts", store.drafts()),
                    ("keeping", trouble.as_ref().map_or(Value::Null, why)),
                    ("moved", store.moved()),
                    ("recordings", recordings.unwrap_or(Value::Null)),
                ])
            });
            shell.answer = versioned(stamped(fields, &shell.opening));
            Ok(())
        })
    }
}

/// Begins a look at the disk for the files in the box: whether each one is there, and which pictures its notebooks have.
/// The answer, `{"version", "looking"}`, waits for no disk. The look is taken beside the frame, and [`m6h_documents`] has
/// what it found once its `looking` is false. A call while one is under way has the box of that call looked at after it.
///
/// # Safety
///
/// `handle` is a live handle that no other thread is using.
#[no_mangle]
pub unsafe extern "C" fn m6h_look_at_box(handle: *mut ShellHost) -> i32 {
    // SAFETY: the contract.
    unsafe {
        with_host(handle, |shell| {
            let files = shell.turns()?.layer().map(|layer| places(layer).into_keys().collect());
            let documents = &open(shell)?.documents()?.1;
            documents.look_at(files.unwrap_or_default());
            shell.answer = versioned(json::object([("looking", Value::Bool(documents.looking()))]));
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
            shell.answer = versioned(stamped(fields, &shell.opening));
            Ok(())
        })
    }
}

/// The open document `document` (UTF-8, `document_len` bytes) as [`m6h_document`] gives it, and as `disk` what its file has,
/// which is read now: `{"contents", "sha256"}`, with `contents` null when the bytes are not UTF-8, or null when there is no
/// file. The `place` in the answer is of this look. A file that is there and does not read answers [`M6H_E_HOST`], and
/// what was known of it stands.
///
/// # Safety
///
/// `handle` is a live handle that no other thread is using; `document` points to its readable bytes.
#[no_mangle]
pub unsafe extern "C" fn m6h_document_file(handle: *mut ShellHost, document: *const u8, document_len: usize) -> i32 {
    // SAFETY: the contract.
    unsafe {
        with_host(handle, |shell| {
            let document = utf8(document, document_len, "document")?;
            let fields = open(shell)?.documents()?.1.on_disk(document).map_err(failed)?;
            shell.answer = versioned(stamped(fields, &shell.opening));
            Ok(())
        })
    }
}

/// The solver was shown the document of `expect` ([`m6h_invoke_on`]'s expectation for a row of one document) and its file
/// with the digest `sha256`, and goes on with one of the two texts: `version` is `text` for the document's own, or `file`.
/// No file is written. The answer is [`m6h_document`]'s for the document as it is now, or what is current when the picture
/// is stale: the document or its file is not the one that was shown, and nothing was chosen.
///
/// # Safety
///
/// `handle` is a live handle that no other thread is using, but for an edit that attempts admission meanwhile; each
/// pointer points to its readable bytes.
#[no_mangle]
pub unsafe extern "C" fn m6h_choose_document_on(
    handle: *mut ShellHost,
    expect: *const u8,
    expect_len: usize,
    sha256: *const u8,
    sha256_len: usize,
    version: *const u8,
    version_len: usize,
) -> i32 {
    if handle.is_null() {
        return M6H_E_INVALID_ARGUMENT;
    }
    // SAFETY: the contract.
    unsafe {
        let Ok(admission) = Admission::enter(handle) else { return M6H_E_SESSION };
        with_host(handle, |shell| {
            let expect = expectation(utf8(expect, expect_len, "expect")?, Needs::Document, "")?;
            let mark = expect.get("document").ok_or_else(invalid)?;
            let id = name(mark, "document")?;
            let sha256 = utf8(sha256, sha256_len, "sha256")?;
            let version = match utf8(version, version_len, "version")? {
                "text" => Version::Text,
                "file" => Version::File,
                _ => return Err((M6H_E_INVALID_ARGUMENT, "a version is `text` or `file`".to_owned())),
            };
            shell.drain_keys()?;
            admission.after_drain(&shell.opening);
            let services = shell.turns.as_mut().map(|turns| turns.services());
            if let Some(stale) = difference(&shell.opening, services.as_deref(), &expect) {
                shell.answer = stale.canonical();
                return Ok(());
            }
            let services = services.ok_or_else(invalid)?;
            // Whichever text the solver takes, a consent for the script ended with the other one.
            shell.bench.see_files(services);
            let docs = services.documents()?.1.clone();
            match docs.choose(mark, sha256, version) {
                Err(error) if error.code == c600_command::code::REVISION_CHANGED => {
                    let current = docs.with(|store| store.mark(id));
                    shell.answer = stale(&shell.opening, current).canonical();
                    return Ok(());
                }
                chosen => chosen.map_err(failed)?,
            }
            let fields = docs.with(|store| store.document(id)).map_err(failed)?;
            if version == Version::File {
                // The script has the text of a file now, as one that was opened has, and no run of its older text counts.
                shell.bench.kept(DOCUMENT_OPEN_ROW, &fields, services);
                shell.bench.look(id, services);
            }
            shell.answer = versioned(stamped(fields, &shell.opening));
            Ok(())
        })
    }
}

/// Explicit coverage of H-08. A new row has no implicit permission. New/open have no existing
/// document target. A user module's registered tool rows are outside H-08.
const OPENING_ROWS: &str = "
session.new session.resume session.timer.start session.timer.stop session.scramble session.reset session.undo
session.redo session.checkpoint.save session.checkpoint.restore session.report file.log.export file.log.check
file.log.import file.keymap.export file.keymap.check file.keymap.apply solve.open operation.phase.select
operation.phase.edit operation.cleanup.from_prepare operation.check operation.preview operation.execute
operation.preview.cancel job.stop operation.new operation.reuse view.forecast.select view.cycle.mode
view.effect.scope view.local view.global target.next.activate target.next.set object.inspect object.actions
object.inspect.clear view.entry_slots buffer.assign buffer.analyse block.add_current block.add_home intent.set
view.residuals view.findings orbit.switch view.recommendations view.names macro.base.open macro.select macro.add
worksheet.save worksheet.load macro.compare endgame.configure macro.save macro.variant.create
protection.policy.set protection.position.protect protection.position.release protection.orbit.unlock
keyboard.toggle grip.select twist.apply twist.inverse.toggle input.destination.set grip.anchor.set grip.rebind
keymap.edit command.find camera.rotate filter.open filter.preview filter.apply display.frame.toggle
display.adaptive.toggle display.adjust view.reset structure.find structure.compare structure.layer view.cell_views
camera.center set.save operation.phase.append_twist workspace.reset session.branch.select session.history
session.completion session.practice file.session.backup file.proof.export file.certificate.export
file.macro.export file.macro.check file.macro.import app.reconnect help.open work.surface.show work.surface.close
work.layout.set work.layout.reset work.fullscreen.toggle transient.close list.move list.row.copy camera.zoom
view.preview.scrub view.local.configure display.references.set display.mode.set object.copy object.locate
target.current.set target.next.clear target.frame.set block.reference.set block.remove protection.orbit.set
grip.behavior.set grip.frames grip.rotations grip.members keymap.defaults keymap.save keymap.name
keyboard.disclosure.set filter.edit filter.preset filter.save filter.load structure.select structure.adjacency
structure.vertex structure.filter.compose macro.replace macro.metadata.set macro.filter macro.library.check
macro.compose macro.operand.set macro.reference.check endgame.choices endgame.check reference.set
worksheet.compare view.cycle.select view.cycle.page view.reason view.journal.delta jumble.on jumble.off
jumble.twist.menu jumble.twist.append jumble.survey jumble.observe jumble.straddlers jumble.certificate.inspect
jumble.release.check jumble.covers jumble.repair.list jumble.nu jumble.corrections.check jumble.correction.lookup
jumble.checkpoint.check jumble.scramble view.open view.close recording.start recording.stop recording.play
recording.convert workspace.set theme.select theme.tune token.override.set token.override.reset density.preset.set
type.scale.set motion.preset.set motion.reduced.set panel.mount panel.unmount radial.edit palette.pin
palette.alias explore.set view.preview.open view.pin view.compare.wipe history.dock.mode layout.undo layout.redo
session.undo.partial operation.preview.commit session.rollback research.archive.inventory research.claims
research.check.report evidence.word research.runs research.obligations research.archive.import research.check.run
research.run.reproduce research.bundle.export research.obligation.export file.document.new file.document.open
jumble.word.commit setup.search setup.row.use sound.set reward.set
solve.record.note file.solve.record.export
session.branch.open session.branch.name session.branch.take session.branch.drop solve.goal.begin solve.goal.name
solve.goal.end recording.stretch.set protection.layer.save protection.layer.switch protection.layer.remove
solve.plan.set solve.plan.take macro.socket.set file.box.set file.log.summary research.claim.make research.claim.edit
desk.undo desk.redo";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Needs {
    Opening,
    Document,
    Unsaved,
}

pub fn needs(row: &str) -> Option<Needs> {
    match row {
        DOCUMENT_SAVE_ROW | DOCUMENT_SAVE_AS_ROW | DOCUMENT_COMPILE_ROW | DOCUMENT_CLOSE_ROW => Some(Needs::Document),
        EXIT_ROW => Some(Needs::Unsaved),
        _ if row.starts_with("tool.") || OPENING_ROWS.split_ascii_whitespace().any(|name| name == row) => {
            Some(Needs::Opening)
        }
        _ => None,
    }
}

pub(super) fn fresh_opening() -> String {
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(1);
    let id = NEXT.try_update(Ordering::Relaxed, Ordering::Relaxed, |n| n.checked_add(1)).expect("opening exhausted");
    format!("o{id}")
}

pub(super) fn stamped(mut value: Value, opening: &str) -> Value {
    if let Value::Object(fields) = &mut value {
        fields.insert("opening".to_owned(), text(opening));
    }
    value
}

fn invalid() -> Failure {
    (M6H_E_INVALID_ARGUMENT, "invalid or incomplete expectation for this command".to_owned())
}

fn exact(value: &Value, names: &[&str]) -> bool {
    value.as_object().is_some_and(|o| o.len() == names.len() && names.iter().all(|n| o.contains_key(*n)))
}

fn name<'a>(value: &'a Value, key: &str) -> Result<&'a str, Failure> {
    value.get(key).and_then(Value::as_str).filter(|s| !s.is_empty()).ok_or_else(invalid)
}

fn numbered(d: &Value) -> bool {
    ["number", "edit"].iter().all(|key| d.get(key).and_then(Value::as_i64).is_some_and(|n| n > 0))
}

/// Whether `row` writes to a file that it names, so that its expectation may say `replace` (the module's words).
fn replaces(row: &str) -> bool {
    matches!(row, DOCUMENT_SAVE_AS_ROW | LOG_EXPORT_ROW | RECORD_FILE_ROW) || shares(row)
}

/// Whether `row` writes the solver's own things for another solve, another machine or somebody else: it asks before it writes
/// over a file, also in a call that sends no expectation.
fn shares(row: &str) -> bool {
    matches!(row, MACRO_EXPORT_ROW | CERTIFICATE_ROW | KEYMAP_EXPORT_ROW)
}

/// Whether the expectation of `row` may say `replace` with `given`.
fn may_replace(row: &str, given: &Value) -> bool {
    match row {
        FILTER_SAVE_ROW => SavedFilterRef::from_json(given).is_some(),
        _ => replaces(row) && *given == Value::Bool(true),
    }
}

/// Whether the expectation of `row` may say `without_locks` with `given`: whether the solver agreed that an export leaves
/// closed locks behind.
fn may_leave_locks(row: &str, given: &Value) -> bool {
    row == LOG_EXPORT_ROW && matches!(given, Value::Bool(_))
}

/// The expectation in `bytes` for `row`, or for a call that sends none (an empty one).
fn expectation(bytes: &str, need: Needs, row: &str) -> Result<Value, Failure> {
    let v = json::parse(bytes.as_bytes()).map_err(|_| invalid())?;
    name(&v, "opening")?;
    let whole = |mut names: Vec<&str>| {
        names.extend(v.get("replace").is_some_and(|given| may_replace(row, given)).then_some("replace"));
        names
            .extend(v.get("without_locks").is_some_and(|given| may_leave_locks(row, given)).then_some("without_locks"));
        exact(&v, &names)
    };
    let valid = match need {
        Needs::Opening => whole(vec!["opening"]),
        Needs::Document => {
            let d = v.get("document").ok_or_else(invalid)?;
            let live = name(d, "document")? == SESSION_DOCUMENT;
            let file = name(d, "file").is_ok();
            let identity = if live {
                file && ["number", "edit", "sha256"].iter().all(|key| d.get(key) == Some(&Value::Null))
            } else {
                numbered(d)
                    && (file || d.get("file") == Some(&Value::Null))
                    && name(d, "sha256")?.len() == 64
                    && name(d, "sha256")?.bytes().all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
            };
            whole(vec!["opening", "document"])
                && exact(d, &["document", "number", "edit", "sha256", "file"])
                && identity
        }
        Needs::Unsaved => {
            let list = v.get("unsaved").and_then(Value::as_array).ok_or_else(invalid)?;
            let mut previous = "";
            for d in list {
                let id = name(d, "document")?;
                if !exact(d, &["document", "number", "edit"])
                    || !numbered(d)
                    || id <= previous
                    || id == SESSION_DOCUMENT
                {
                    return Err(invalid());
                }
                previous = id;
            }
            whole(vec!["opening", "unsaved"])
        }
    };
    valid.then_some(v).ok_or_else(invalid)
}

/// Whether the expectation `agreed` is of the session `opening` and names the document of `mark` as it is now.
fn names(agreed: &Value, opening: &str, mark: &Value) -> bool {
    agreed.get("opening").and_then(Value::as_str) == Some(opening)
        && agreed.get("unsaved").and_then(Value::as_array).is_some_and(|named| named.contains(mark))
}

/// What a window says that the solver gives up with a switch of the solve: the form of an exit's expectation.
pub(crate) fn gives_up(given: &Value) -> Result<Value, Failure> {
    expectation(&given.canonical(), Needs::Unsaved, "")
}

/// The only comparison: what the expectation says of the documents, one or all that are unsaved, with the same said now.
/// The host owns the admission from the last drain through the effect.
/// Workers read inputs, publish results and release places. None can edit or rebind a document.
fn compare(opening: &str, store: Option<&DocumentStore>, expect: &Value) -> Option<Value> {
    let (document, unsaved) = (expect.get("document"), expect.get("unsaved"));
    let current = match unsaved {
        Some(_) => Some(store.map_or_else(|| Value::Array(Vec::new()), DocumentStore::unsaved_marks)),
        None => document.and_then(|d| d.get("document")?.as_str()).and_then(|id| store?.mark(id)),
    };
    let matches =
        expect.get("opening").and_then(Value::as_str) == Some(opening) && unsaved.or(document) == current.as_ref();
    (!matches).then(|| stale(opening, current))
}

/// The answer to a picture that is not so any more, with what is `current`.
fn stale(opening: &str, current: Option<Value>) -> Value {
    json::object([
        ("code", text(c600_command::code::REVISION_CHANGED)),
        ("opening", text(opening)),
        ("current", current.unwrap_or(Value::Null)),
    ])
}

fn difference(opening: &str, services: Option<&Services>, expect: &Value) -> Option<Value> {
    match services.and_then(|s| s.documents.as_ref()) {
        Some((_, docs)) => docs.with(|store| compare(opening, Some(store), expect)),
        None => compare(opening, None, expect),
    }
}

// Only these new calls can overlap: an edit while invoke_on is in progress must never borrow
// that call's &mut ShellHost or wait for its disk. The registry holds no handles or documents.
// No entry lock spans a host call. Ordinary FFI calls keep their exclusive-handle contract.
static ACTIVE: LazyLock<Mutex<BTreeMap<usize, String>>> = LazyLock::new(Mutex::default);
pub(crate) struct Admission(usize);

impl Admission {
    /// SAFETY: a non-null live handle. All concurrent users must enter here first.
    pub(crate) unsafe fn enter(handle: *mut ShellHost) -> Result<Self, String> {
        let key = handle as usize;
        let mut active = ACTIVE.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(opening) = active.get(&key) {
            return Err(opening.clone());
        }
        // SAFETY: the registry excludes all competing borrows before the first dereference.
        active.insert(key, unsafe { (*handle).opening.clone() });
        Ok(Self(key))
    }

    pub(crate) fn after_drain(&self, opening: &str) {
        ACTIVE.lock().unwrap_or_else(PoisonError::into_inner).insert(self.0, opening.to_owned());
    }
}

impl Drop for Admission {
    fn drop(&mut self) {
        ACTIVE.lock().unwrap_or_else(PoisonError::into_inner).remove(&self.0);
    }
}

/// Replace one readable text. A null or short buffer only sizes the answer, including its NUL.
/// A stale or busy answer is JSON in this buffer. A busy answer leaves the typed text with the field.
/// # Safety
/// Live handle, exclusive except that an edit may attempt admission during invoke_on. Inputs
/// readable (null contents of length zero means empty), outputs disjoint and writable.
#[no_mangle]
pub unsafe extern "C" fn m6h_edit_document_on(
    handle: *mut ShellHost,
    expect: *const u8,
    expect_len: usize,
    contents: *const u8,
    contents_len: usize,
    buffer: *mut u8,
    capacity: u32,
    out_size: *mut u32,
) -> i32 {
    if handle.is_null() || out_size.is_null() {
        return M6H_E_INVALID_ARGUMENT;
    }
    // SAFETY: the caller supplies the input slices and the output buffer.
    unsafe {
        out_size.write(0);
        let copy = |answer: &str| crate::copy_text(answer, buffer, capacity, out_size);
        let busy = |opening: &str| {
            copy(&json::object([("code", text(c600_command::code::LANE_FULL)), ("opening", text(opening))]).canonical())
        };
        let _admission = match Admission::enter(handle) {
            Ok(guard) => guard,
            Err(opening) => return busy(&opening),
        };
        let mut copied = crate::M6H_OK;
        let code = with_host(handle, |shell| {
            let expect = expectation(utf8(expect, expect_len, "expect")?, Needs::Document, "")?;
            let id = name(expect.get("document").ok_or_else(invalid)?, "document")?;
            let contents = match (contents.is_null(), contents_len) {
                (true, 0) => "",
                _ => utf8(contents, contents_len, "contents")?,
            };
            // An earlier key may itself be doing disk work or may switch solves. Never overtake it.
            if shell.keys.busy() {
                copied = busy(&shell.opening);
                return Ok(());
            }
            let opening = &shell.opening;
            let docs = shell.turns.as_mut().and_then(|t| t.services().documents.as_ref());
            let Some((_, docs)) = docs else {
                if let Some(stale) = compare(opening, None, &expect) {
                    shell.answer = stale.canonical();
                    copied = copy(&shell.answer);
                    return Ok(());
                }
                return Err(invalid());
            };
            docs.with(|store| {
                if let Some(stale) = compare(opening, Some(store), &expect) {
                    shell.answer = stale.canonical();
                    copied = copy(&shell.answer);
                    return Ok(());
                }
                if store.told(Some(id), None).get("readable") != Some(&Value::Bool(true)) {
                    return Err(invalid());
                }
                store
                    .edit_if(id, contents.as_bytes(), |answer| {
                        let answer = versioned(stamped(answer, opening));
                        copied = copy(&answer);
                        if copied != crate::M6H_OK {
                            return false;
                        }
                        shell.answer = answer;
                        true
                    })
                    .map_err(failed)
            })?;
            if copied == crate::M6H_OK {
                shell.bench.typed(id, contents);
            }
            Ok(())
        });
        if code == crate::M6H_OK {
            copied
        } else {
            code
        }
    }
}

/// The documents that are written while the session is open. `now` other than 0 has it done at once, for a window that loses
/// the front. `out_news` gets another number each time that [`m6h_documents`] has something new to tell of it, in `keeping`
/// or in `drafts`; 0 before the first session. It waits for nothing, also while the session is with its worker, and it changes no
/// answer of another call, so a window may ask in every frame.
///
/// # Safety
///
/// `handle` is a live handle that no other thread is using; `out_news` is writable.
#[no_mangle]
pub unsafe extern "C" fn m6h_keep_texts(handle: *mut ShellHost, now: u32, out_news: *mut u64) -> i32 {
    if out_news.is_null() {
        return M6H_E_INVALID_ARGUMENT;
    }
    // SAFETY: the contract.
    unsafe {
        with_host(handle, |shell| {
            if let Some(texts) = shell.texts.as_ref().filter(|_| now != 0) {
                texts.ask();
            }
            out_news.write(shell.texts.as_ref().map_or(0, Bell::news));
            Ok(())
        })
    }
}

/// Invoke a row against the window's picture. The answer is read through m6h_answer: the row's receipt, or what is current
/// when the picture is stale (for `app.exit` the list of what is unsaved now), or the refused receipt with `"exists": true`
/// for a Save As or an export onto a file that is there and not the document's own, or with `"closed_locks"` for an export
/// that would leave them behind. The module says each form, under "An expectation".
/// # Safety
/// Same as m6h_invoke, with readable expectation bytes. Concurrent edit attempts return busy.
#[no_mangle]
pub unsafe extern "C" fn m6h_invoke_on(
    handle: *mut ShellHost,
    expect: *const u8,
    expect_len: usize,
    row: *const u8,
    row_len: usize,
    args: *const u8,
    args_len: usize,
    out_job: *mut u64,
) -> i32 {
    // SAFETY: the contract above.
    unsafe { invoke(handle, Some((expect, expect_len)), row, row_len, args, args_len, out_job) }
}

pub(super) unsafe fn invoke(
    handle: *mut ShellHost,
    expect: Option<(*const u8, usize)>,
    row: *const u8,
    row_len: usize,
    args: *const u8,
    args_len: usize,
    out_job: *mut u64,
) -> i32 {
    if handle.is_null() || out_job.is_null() {
        return M6H_E_INVALID_ARGUMENT;
    }
    // SAFETY: both callers require a live handle, readable inputs and writable job output.
    unsafe {
        out_job.write(0);
        let Ok(admission) = Admission::enter(handle) else { return M6H_E_SESSION };
        with_host(handle, |shell| {
            let row = utf8(row, row_len, "row")?;
            let args = match (args.is_null(), args_len) {
                (true, 0) => json::object([]),
                _ => json::parse(utf8(args, args_len, "arguments")?.as_bytes())
                    .ok()
                    .filter(|v| v.as_object().is_some())
                    .ok_or_else(|| (M6H_E_INVALID_ARGUMENT, "the arguments are no JSON object".to_owned()))?,
            };
            let need = needs(row);
            let expected = match expect {
                Some((ptr, len)) => {
                    let expected = expectation(utf8(ptr, len, "expect")?, need.ok_or_else(invalid)?, row)?;
                    if let Some(d) = expected.get("document") {
                        if args.get("document") != d.get("document") {
                            return Err(invalid());
                        }
                    }
                    Some(expected)
                }
                None => None,
            };
            let replace = expected.as_ref().and_then(|e| e.get("replace")).cloned();
            let asks = replaces(row) && expected.is_some() || shares(row);
            let without_locks = expected.as_ref().and_then(|e| e.get("without_locks")) != Some(&Value::Bool(false));
            let agreed = Agreed { replace: replace.is_some(), without_locks };
            shell.drain_keys()?;
            admission.after_drain(&shell.opening);
            let services = shell.turns.as_mut().map(|turns| turns.services());
            if let Some(expected) = expected {
                if let Some(stale) = difference(&shell.opening, services.as_deref(), &expected) {
                    shell.answer = stale.canonical();
                    return Ok(());
                }
            } else if matches!(need, Some(Needs::Document | Needs::Unsaved))
                && services.is_some_and(|s| s.documents.is_some())
            {
                return Err(invalid());
            }
            if crate::lifecycle::routed(shell, row, &args) {
                return crate::lifecycle::route(shell, row, &args);
            }
            if matches!(row, KEYMAP_EXPORT_ROW | KEYMAP_CHECK_ROW) {
                crate::overlay::keys_now(shell);
            }
            let turns = shell.turns()?;
            let name = args.get("name").and_then(Value::as_str).filter(|_| row == FILTER_SAVE_ROW).map(str::to_owned);
            if let (Some(_), Some(existing)) = (&name, replace.as_ref().and_then(SavedFilterRef::from_json)) {
                let predicate = args.get("predicate").and_then(FilterRef::from_json).ok_or_else(invalid)?;
                // Where the solver agreed to replace another filter than the one that is there, the row says so itself.
                let _ =
                    turns.layer().map_err(|e| (M6H_E_SESSION, e))?.approve_filter_save_replace(&predicate, &existing);
            }
            let onto = (row == DOCUMENT_SAVE_AS_ROW)
                .then(|| (args.get("document").cloned(), args.get("destination").cloned()));
            let hand = crate::further_views::for_hand(turns, row, &args);
            let asking = turns.services().documents.as_ref().filter(|_| asks).map(|(_, docs)| docs.clone());
            let receipt = match &asking {
                Some(docs) => docs.agreed(agreed, || turns.invoke(row, args)),
                None => crate::setups::invoke(turns, row, &args).unwrap_or_else(|| turns.invoke(row, args)),
            };
            drop(hand);
            shell.reconcile();
            let receipt = receipt.map_err(|e| (M6H_E_HOST, e))?;
            if let Status::Running(job) = receipt.status {
                out_job.write(job);
            }
            let mut answer = stamped(receipt.to_json(), &shell.opening);
            if let (Value::Object(fields), Status::Completed(done)) = (&mut answer, &receipt.status) {
                match row {
                    "session.report" => {
                        let layer = shell.turns()?.layer().map_err(|e| (M6H_E_SESSION, e))?;
                        fields.insert("report".into(), layer.session_report());
                    }
                    "session.timer.start" | "session.timer.stop" => {
                        fields.insert("changed".into(), Value::Bool(done.result.is_some()));
                        if row == "session.timer.start" && done.result.is_none() {
                            fields.insert("message".into(), text("The timer is already running."));
                        }
                    }
                    _ => {}
                }
            }
            if let (Value::Object(fields), Some(document)) = (&mut answer, shell.results.document(&receipt.command)) {
                fields.insert("document".to_owned(), document.clone());
            }
            if let (Value::Object(fields), Some(tool)) = (&mut answer, shell.results.taken_tool(&receipt.command)) {
                fields.insert("tool".to_owned(), tool.clone());
            }
            if row == SCRAMBLE_ROW && matches!(receipt.status, Status::Completed(_)) {
                let staged = shell.turns.as_mut().and_then(|turns| turns.layer().ok()?.staged_scramble());
                if let (Value::Object(fields), Some((phase, made))) = (&mut answer, staged) {
                    let Value::Object(mut made) = made.to_json() else { unreachable!("a scramble is an object") };
                    made.insert("phase".to_owned(), Value::String(phase.to_owned()));
                    fields.insert("scramble".to_owned(), Value::Object(made));
                }
            }
            // The solver is told where the solve from before the import is kept, what stays in the file, and which notebooks
            // came out of it.
            if row == LOG_IMPORT_ROW && matches!(receipt.status, Status::Committed(_)) {
                let layer = shell.turns.as_mut().and_then(|turns| turns.layer().ok());
                let kept = layer.map(|layer| (layer.import_checkpoint().map(text), layer.import_told()));
                if let (Value::Object(fields), Some((kept, Value::Object(told)))) = (&mut answer, kept) {
                    fields.extend(kept.map(|kept| ("checkpoint".to_owned(), kept)).into_iter().chain(told));
                }
            }
            // The document's own file is no question of a yes: its text is shown first ([`m6h_document_file`]).
            let own = onto.is_some_and(|(document, file)| {
                let docs = shell.turns.as_mut().and_then(|turns| turns.services().documents.as_ref());
                let id = document.as_ref().and_then(Value::as_str);
                docs.is_some_and(|(_, docs)| docs.with(|store| store.told(id, None)).get("file") == file.as_ref())
            });
            let closed = asking.map_or(0, |docs| docs.with(|store| store.closed_locks()));
            let asked = |e: &Error| asks && !own && e.code == c600_command::code::CONFIRMATION_REQUIRED;
            if let (Value::Object(fields), Status::Refused(error)) = (&mut answer, &receipt.status) {
                let what = match closed {
                    0 => (!agreed.replace).then_some(("exists", Value::Bool(true))),
                    closed => Some(("closed_locks", Value::Int(closed as i64))),
                };
                fields.extend(what.filter(|_| asked(error)).map(|(name, value)| (name.to_owned(), value)));
                if let Some(name) = name.filter(|_| error.code == c600_command::code::SAVED_SET_EXISTS) {
                    let existing =
                        shell.turns.as_mut().and_then(|turns| turns.layer().ok()?.saved_filter_destination(&name).ok());
                    let existing = existing.flatten().map_or(Value::Null, |existing| existing.to_json());
                    fields.insert("existing".to_owned(), existing);
                }
            }
            shell.answer = answer.canonical();
            let _ = shell.sync_preview();
            Ok(())
        })
    }
}

/// Bind a document mark for subsequently posted keys. Drain before changing the binding, so no
/// older key can inherit it. The mark expires on a session switch. No mark authorizes app.exit.
/// The router takes a key first: only one that would send a document's row is compared with the mark.
/// # Safety
/// The handle is exclusive and live, and expect points to readable bytes.
#[no_mangle]
pub unsafe extern "C" fn m6h_bind_document_on(handle: *mut ShellHost, expect: *const u8, expect_len: usize) -> i32 {
    // SAFETY: the contract above.
    unsafe {
        with_host(handle, |shell| {
            let expect = expectation(utf8(expect, expect_len, "expect")?, Needs::Document, "")?;
            shell.drain_keys()?;
            let services = shell.turns.as_mut().map(|t| t.services());
            if let Some(stale) = difference(&shell.opening, services.as_deref(), &expect) {
                shell.answer = stale.canonical();
                return Ok(());
            }
            shell.answer = expect.canonical();
            services.ok_or_else(invalid)?.key_target = Some(expect);
            Ok(())
        })
    }
}

impl Services {
    /// The host activated the closure `closure` of the user module `module`.
    pub(crate) fn activated(&self, module: &str, closure: &str) {
        self.versions.held().insert(module.to_owned(), closure.to_owned());
    }

    /// Whether the binding that a key is about to send may be sent: a document's row only on the document that the window
    /// bound, while it is as the window showed it. The error is the answer of the key's call.
    pub(super) fn key(&self, row: &str, args: &[(String, c600_input::Arg)]) -> Result<(), String> {
        if self.reader.is_none() || !matches!(needs(row), Some(Needs::Document | Needs::Unsaved)) {
            return Ok(());
        }
        let Some(expect) = self.key_target.as_ref().filter(|_| row != EXIT_ROW) else {
            return Err(invalid().1);
        };
        let target = args.iter().find(|(key, _)| key == "document").map(|(_, arg)| arg);
        if !matches!(target, Some(c600_input::Arg::Fixed(id)) if Some(id) == expect.get("document").and_then(|d| d.get("document")))
        {
            return Err(invalid().1);
        }
        match difference(&self.opening, Some(self), expect) {
            Some(stale) => Err(stale.canonical()),
            None => Ok(()),
        }
    }
}

/// Says that the active version of the user module `module` (UTF-8, `module_len` bytes) is the closure `digest` (64
/// lowercase hexadecimal digits, `digest_len` 64), as the editor library's activation answers it, or none (`digest_len`
/// 0). A recording names the version with each step of the module, and a playback checks it. The versions are the open
/// session's: another session starts with none. [`crate::programs::m6h_set_program`] says it of the programs that it
/// installs, so this call is for a module whose rows the shell runs itself.
///
/// [`m6h_answer`](crate::m6h_answer) gives `{"version", "module", "closure"}`: the closure that is active now, null for
/// none.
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
            let closure = held.get(module).map_or(Value::Null, |closure| text(closure));
            drop(held);
            shell.answer = versioned(json::object([("module", text(module)), ("closure", closure)]));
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
            let (live, ..) = shell.classify_panes();
            let global = live.iter().any(|pane| pane.view == VIEW) || shell.panes.iter().all(Option::is_none);
            let local = live.iter().any(|pane| pane.view == LOCAL);
            let services = open(shell)?;
            let views = services.views.as_ref().map(|views| views.json(global, local));
            let views = views.ok_or_else(|| services.failure("views"))?;
            shell.answer = versioned(json::object([("views", views)]));
            Ok(())
        })
    }
}
