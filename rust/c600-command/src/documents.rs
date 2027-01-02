//! The document rows and the redesigned log rows (ADR-D01.79 to .84 as revision 6's R-2 and R-3 amend them; LP4-14;
//! draft): `file.document.new`, `.open`, `.save`, `.save_as`, `.compile` and `.close`, `file.log.export`, `.check` and
//! `.import`, and `app.exit`, which saves the live session. `file.session.backup` (K2 P9) is one of them too.
//!
//! The command layer depends on no language crate (CT-LI-07), so it never reads, compiles or writes a document: the
//! host's document service ([`Documents`]) does, over the log format and its compiler (`c600-log`) and the editor
//! services; `c600_session::documents::DocumentStore` is one. The layer admits the rows, runs the compile, check and
//! export jobs on the exclusive lane, and commits an import itself: its two gates, its recovery checkpoint, the
//! playback states it stops and its one undoable journal entry ([`crate::CommandLayer`]). Without a service every one of
//! these rows is `KN5:input.row_not_built`, as before.
//!
//! - A document is named by the service's id ([`DOCUMENT_REF`]), a nonempty text. The live session is the first
//!   document, [`SESSION_DOCUMENT`]; it is always open and does not close.
//! - Opening, saving and compiling change no live state: none takes a token, a gate, a preview or an undo entry, and the
//!   layer's state, revision and journal stay as they were.
//! - A compile result is bound to the SHA-256 of the bytes it compiled (revision 6, R-2). Only a log whose compile
//!   passed is bound to its saved state.
//! - `file.log.check`'s result names the file and the SHA-256 of the bytes it checked ([`CheckedFile`]), which
//!   `file.log.import` names as its `checked` argument (the `file_check` gate: the same checked file digest).
//! - A backup holds the one moment of its admission, the solve's half read by the layer ([`SolveMoment`]) and the other by
//!   the service ([`TextsMoment`]). Its destination is taken once, by the admission ([`Documents::reserve_backup`]) or, where
//!   a look at it can take long, by the writer ([`Documents::backup_reserved`]), which publishes only when the job's one
//!   decision ([`JobEnd::decide`]) is its own. It says how it ended ([`BackupEnd`]), also when nobody can know.

use std::any::Any;
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

use c600_jumble::twist::Menu;
use c600_jumble::Context;
use c600_kernel::json::{self, Value};
use c600_kernel::{IdentityBlock, ProtectionMode};

use crate::customisation::KeysInForce;
use crate::layer::certificate::Certificate;
use crate::layer::macro_notes::MacroNote;
use crate::layer::HistoryPosition;
use crate::macros::{Alphabet, Macro};
use crate::receipt::{code, Error, Revision};

/// No proved path joins the session's head and the log's saved state (chapter 13: a target branch lacks a proved
/// journal navigation path): the log does not start at this session's start, or the line from the head back to the start
/// crosses a node that holds no retained word, or the way to the log's saved step
/// leads through Jumble.
pub const BRANCH_PATH_UNPROVED: &str = "KN4:input.branch_path_unproved";

/// `file.document.new {kind}`: a new untitled document, a log, a script or a notebook.
pub const DOCUMENT_NEW_ROW: &str = "file.document.new";
/// `file.document.open {file}`: a file read into a tab.
pub const DOCUMENT_OPEN_ROW: &str = "file.document.open";
/// `file.document.save {document}`.
pub const DOCUMENT_SAVE_ROW: &str = "file.document.save";
/// `file.document.save_as {document, destination}`.
pub const DOCUMENT_SAVE_AS_ROW: &str = "file.document.save_as";
/// `file.document.compile {document}`: a query job on the exclusive lane.
pub const DOCUMENT_COMPILE_ROW: &str = "file.document.compile";
/// `file.document.close {document, discard?}`.
pub const DOCUMENT_CLOSE_ROW: &str = "file.document.close";
/// `file.log.export {history, format, destination}`: a file job on the exclusive lane.
pub const LOG_EXPORT_ROW: &str = "file.log.export";
/// `file.log.check {file}`: a query job on the exclusive lane, the import's file check.
pub const LOG_CHECK_ROW: &str = "file.log.check";
/// `file.log.import {checked, token}`: the explicit import commit (ADR-D01.82).
pub const LOG_IMPORT_ROW: &str = "file.log.import";
/// `app.exit`: saves the live session without a prompt (ADR-D01.79).
pub const EXIT_ROW: &str = "app.exit";
/// `file.session.backup {session, destination}`: a file job on the exclusive lane, on the document worker alone (K2 P9).
pub const BACKUP_ROW: &str = "file.session.backup";
/// `file.solve.record.export {record, destination, words}`: a file job on the exclusive lane (K2 SM-11).
pub const RECORD_FILE_ROW: &str = "file.solve.record.export";
/// `file.macro.export`, `.check` and `.import` (K2), and the `.c600macros` extension.
pub const MACRO_EXPORT_ROW: &str = "file.macro.export";
pub const MACRO_CHECK_ROW: &str = "file.macro.check";
pub const MACRO_IMPORT_ROW: &str = "file.macro.import";
/// `file.certificate.export {macro, destination}`: which word a macro is and what it does, a file job on the exclusive lane
/// (K2 P6.25).
pub const CERTIFICATE_ROW: &str = "file.certificate.export";
pub const MACRO_SET_SUFFIX: &str = ".c600macros";
/// `file.keymap.export {keymap, destination}`: the solver's own keys as a file, a file job on the exclusive lane
/// (ADR-D01.74).
pub const KEYMAP_EXPORT_ROW: &str = "file.keymap.export";
/// `file.keymap.check {file}`: what reading a set of keys in would do, a query job on the exclusive lane. It changes
/// nothing; `file.keymap.apply` is a prepared change of the customisations ([`crate::customisation`]).
pub const KEYMAP_CHECK_ROW: &str = "file.keymap.check";
/// The extension of a script.
pub const SCRIPT_SUFFIX: &str = ".6cs";
/// H-08's row that keeps on which shelf a document stands and whether it is pinned (the round of the ADR changes).
pub const BOX_ROW: &str = "file.box.set";
/// The prefix of the records that say where a file of the solve lies in its box: `box/<the file's name as the list of the
/// documents gives it>` ([`crate::layer::kept::Boxed`]).
pub const BOX_PREFIX: &str = "box/";
/// H-08's query that sums up a log file, a job as [`LOG_CHECK_ROW`] is (the round of the ADR changes).
pub const LOG_SUMMARY_ROW: &str = "file.log.summary";
/// The live session's document id: the first document, always open (ADR-D01.79).
pub const SESSION_DOCUMENT: &str = "session";
/// The one journal range `file.log.export` takes (`JournalRangeRef`; draft): the live session's whole journal, at its
/// cursors. A range inside it is not built.
pub const WHOLE_SESSION: &str = "session";
/// H-08's type of a document argument.
pub const DOCUMENT_REF: &str = "DocumentRef";

/// The rows this module's service answers, `app.exit` included.
pub const DOCUMENT_ROWS: [&str; 20] = [
    DOCUMENT_NEW_ROW,
    DOCUMENT_OPEN_ROW,
    DOCUMENT_SAVE_ROW,
    DOCUMENT_SAVE_AS_ROW,
    DOCUMENT_COMPILE_ROW,
    DOCUMENT_CLOSE_ROW,
    LOG_EXPORT_ROW,
    LOG_CHECK_ROW,
    LOG_SUMMARY_ROW,
    LOG_IMPORT_ROW,
    EXIT_ROW,
    BACKUP_ROW,
    RECORD_FILE_ROW,
    CERTIFICATE_ROW,
    MACRO_EXPORT_ROW,
    MACRO_CHECK_ROW,
    MACRO_IMPORT_ROW,
    BOX_ROW,
    KEYMAP_EXPORT_ROW,
    KEYMAP_CHECK_ROW,
];

/// Whether `row` is one of [`DOCUMENT_ROWS`]: no run invokes one (the documents are the solver's).
pub fn document_row(row: &str) -> bool {
    DOCUMENT_ROWS.contains(&row)
}

/// The three kinds of document (ADR-D01.79).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum DocumentKind {
    Log,
    /// A `.6cs` script.
    Script,
    /// A `.6nb` notebook (ADR-D01.59).
    Notebook,
}

impl DocumentKind {
    pub fn name(self) -> &'static str {
        match self {
            DocumentKind::Log => "log",
            DocumentKind::Script => "script",
            DocumentKind::Notebook => "notebook",
        }
    }

    pub fn named(name: &str) -> Option<DocumentKind> {
        use DocumentKind::{Log, Notebook, Script};
        [Log, Script, Notebook].into_iter().find(|kind| kind.name() == name)
    }

    /// The shelf of the box on which a document of this kind stands until the solver moves it (ADR-D01.79).
    pub fn shelf(self) -> &'static str {
        match self {
            DocumentKind::Log => "results",
            DocumentKind::Script => "tools",
            DocumentKind::Notebook => "notes",
        }
    }
}

/// H-08's `LogFormat`: the 1.0 log, or 0.4's C600 proof log or an MPUlt v1 log as interchange (ADR-D01.84; draft).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum LogFormat {
    /// The 1.0 log (`.c600log`).
    Log,
    /// 0.4's `C600-STUDIO-SESSION-v1`.
    C600,
    /// MPUltimate v1 of 600-cell-Full.
    Mpult,
}

impl LogFormat {
    pub const ALL: [LogFormat; 3] = [LogFormat::Log, LogFormat::C600, LogFormat::Mpult];

    pub fn name(self) -> &'static str {
        match self {
            LogFormat::Log => "c600log",
            LogFormat::C600 => "c600",
            LogFormat::Mpult => "mpult",
        }
    }

    pub fn named(name: &str) -> Option<LogFormat> {
        LogFormat::ALL.into_iter().find(|format| format.name() == name)
    }
}

/// What an exported log takes along of the solver's own, each only on their tick for this one file (owner, 1 January 2027,
/// answer 11; K2 W12.7). Without one it stays at home, and the answer says so.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Along {
    /// The notebooks of the solve, with their pictures.
    pub notebooks: bool,
    /// The notes at the orbits of the plan, and its line for tomorrow.
    pub plan_notes: bool,
}

/// H-08's `CheckedFileRef` (draft): `{"file": FileRef, "sha256": 64 hexadecimal digits}`, the file a passed
/// `file.log.check` read and the SHA-256 of the bytes it checked.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct CheckedFile {
    pub file: String,
    pub sha256: String,
}

impl CheckedFile {
    pub fn from_json(value: &Value) -> Option<CheckedFile> {
        let fields = value.as_object().filter(|fields| fields.len() == 2)?;
        let file = fields.get("file")?.as_str().filter(|file| !file.is_empty())?;
        let sha256 = fields.get("sha256")?.as_str().filter(|digest| hex64(digest))?;
        Some(CheckedFile { file: file.to_owned(), sha256: sha256.to_owned() })
    }

    pub fn from_macro_json(value: &Value) -> Option<(CheckedFile, &str)> {
        let fields = value.as_object().filter(|fields| fields.len() == 3)?;
        let file = fields.get("file")?.as_str().filter(|file| !file.is_empty())?;
        let sha256 = fields.get("sha256")?.as_str().filter(|digest| hex64(digest))?;
        let check = fields.get("check")?.as_str()?;
        let (epoch, job) = check.split_once(':')?;
        epoch.parse::<u64>().ok()?;
        job.parse::<u64>().ok().filter(|&n| n > 0)?;
        Some((CheckedFile { file: file.to_owned(), sha256: sha256.to_owned() }, check))
    }

    pub fn to_json(&self) -> Value {
        json::object([("file", Value::String(self.file.clone())), ("sha256", Value::String(self.sha256.clone()))])
    }
}

fn hex64(text: &str) -> bool {
    text.len() == 64 && text.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// What a passed check lets `file.log.import` commit (ADR-D01.82): the log's line from its start to its saved cursor,
/// which is the legal witness of its saved state, and what the layer checks before it commits. The service builds it
/// from a check of the file's current bytes only.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ImportPlan {
    pub checked: CheckedFile,
    /// The KN0.1 `model_id` the log was written under.
    pub model: String,
    /// The label digest of the log's start state.
    pub start: String,
    /// The log's line from its start to its saved cursor, in the kernel's JSON steps.
    pub line: Value,
    /// The full-state hash at the log's saved cursor.
    pub state: String,
    /// The log's preferences as canonical JSON text, recorded and never applied (ADR-D01.80).
    pub preferences: Option<String>,
    /// What the log has beside the moves, which stays in it.
    pub left_out: LeftOut,
}

/// How much a log has of a solve beside its moves (ADR-D01.65 and .78), and of what the solver made at the desk. An import
/// is one commit (ADR-D01.82), so it takes the turns over and leaves all of this in the file; the whole of a solve comes
/// back from a backup.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LeftOut {
    pub goals: usize,
    /// The lines of which the log says something, their names and that one stands among it.
    pub lines: usize,
    pub stretches: usize,
    pub plans: usize,
    /// The open layers of locks: an import refuses a log with a closed one.
    pub layers: usize,
    pub macros: usize,
    pub sets: usize,
    pub blocks: usize,
    pub filters: usize,
    pub recordings: usize,
}

impl LeftOut {
    fn counts(&self) -> [(&'static str, usize, [&'static str; 2]); 10] {
        [
            ("goals", self.goals, ["goal", "goals"]),
            ("lines", self.lines, ["line", "lines"]),
            ("stretches", self.stretches, ["stretch", "stretches"]),
            ("plans", self.plans, ["plan", "plans"]),
            ("layers", self.layers, ["open lock", "open locks"]),
            ("macros", self.macros, ["macro", "macros"]),
            ("sets", self.sets, ["set", "sets"]),
            ("blocks", self.blocks, ["block", "blocks"]),
            ("filters", self.filters, ["saved filter", "saved filters"]),
            ("recordings", self.recordings, ["recording", "recordings"]),
        ]
    }

    /// The members that an answer says it with, or none where nothing stays: `left_out`, each count by its name, and
    /// `message`, the sentence for the solver.
    pub fn told(&self) -> Vec<(&'static str, Value)> {
        let there: Vec<_> = self.counts().into_iter().filter(|(_, n, _)| *n > 0).collect();
        let mut said: Vec<String> =
            there.iter().map(|(_, n, [one, more])| format!("{n} {}", if *n == 1 { one } else { more })).collect();
        let Some(last) = said.pop() else { return Vec::new() };
        let all = if said.is_empty() { last } else { format!("{} and {last}", said.join(", ")) };
        let stay = if there.iter().map(|(_, n, _)| n).sum::<usize>() == 1 { "stays" } else { "stay" };
        let left = json::object(self.counts().map(|(name, n, _)| (name, Value::Int(n as i64))));
        vec![("left_out", left), ("message", Value::String(format!("{all} {stay} in the file.")))]
    }
}

/// `answer` with the members of `more`. Each may have a sentence for the solver in `message`, and then both are in it.
pub fn joined(answer: Value, more: impl IntoIterator<Item = (String, Value)>) -> Value {
    let Value::Object(mut fields) = answer else { return answer };
    for (name, value) in more {
        let value = match (fields.get(&name).and_then(Value::as_str), value.as_str()) {
            (Some(first), Some(second)) if name == "message" => Value::String(format!("{first} {second}")),
            _ => value,
        };
        fields.insert(name, value);
    }
    Value::Object(fields)
}

/// The solve at the moment when a backup of it was admitted (K2 P9). Every action takes a new `order`, an undo too, so a
/// solve that came back to an earlier state is not at the earlier moment.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SolveMoment {
    /// The session, its opening (the epoch), the mode, the head with its state, and the revisions.
    pub revision: Revision,
    /// The last action of the history that the backup holds.
    pub order: u64,
    pub moves: HistoryPosition,
    pub layout: HistoryPosition,
    pub desk: HistoryPosition,
    pub protected: Vec<usize>,
    pub policy: ProtectionMode,
    /// The identity and the order of the pinned twist menu.
    pub menu: Option<(String, String)>,
}

/// What stands beside the solve at that moment, as the document service pinned it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TextsMoment {
    /// The service's own name of the journal's settled bytes and the evidence beside them. No two moments of an opening
    /// that differ in either share one.
    pub journal: String,
    /// The SHA-256 of the workspace, if there is one.
    pub workspace: Option<String>,
    /// The generation of the open documents.
    pub documents: u64,
}

/// The one moment that a backup holds, as its result names it.
pub(crate) fn basis(solve: &SolveMoment, texts: &TextsMoment) -> Value {
    let number = |n: u64| Value::Int(n as i64);
    let text = |s: &str| Value::String(s.to_owned());
    let step = |target: Option<u64>| target.map_or(Value::Null, number);
    let cursor = |at: &HistoryPosition| {
        json::object([
            ("undo", number(at.undo)),
            ("redo", number(at.redo)),
            ("undo_target", step(at.undo_target)),
            ("redo_target", step(at.redo_target)),
        ])
    };
    let menu = |(set, order): &(String, String)| json::object([("set", text(set)), ("order", text(order))]);
    json::object([
        ("revision", solve.revision.to_json()),
        ("order", number(solve.order)),
        ("moves", cursor(&solve.moves)),
        ("layout", cursor(&solve.layout)),
        ("desk", cursor(&solve.desk)),
        ("protected", Value::Array(solve.protected.iter().map(|&orbit| number(orbit as u64)).collect())),
        ("policy", text(crate::store::policy_name(solve.policy))),
        ("menu", solve.menu.as_ref().map_or(Value::Null, menu)),
        ("journal", text(&texts.journal)),
        ("workspace", texts.workspace.as_deref().map_or(Value::Null, text)),
        ("documents", number(texts.documents)),
    ])
}

/// How a backup ended, as the one that wrote it knows.
#[derive(Debug)]
pub enum BackupEnd {
    /// Its destination holds what it held before.
    NotPublished(Error),
    /// It is there and was read back. The value is what the service says of it.
    Published(Value),
    /// It was read back and got its name, and may not be whole there or not outlast a loss of power, for this reason.
    Uncertain(Value, Error),
    /// Nobody can say whether it is there.
    Unknown(Error),
}

/// Whether `file` can name a file in a folder that the solver opened, `<folder>/<path>`. A path of the computer never can,
/// whichever system it is of.
pub(crate) fn in_a_folder(file: &str) -> bool {
    let named = |part: &str| !matches!(part, "" | "." | "..");
    file.contains('/') && !file.contains(['\\', ':', '\0']) && file.split('/').all(named)
}

/// A file that the layer made whole when its row was admitted, and that the service only writes (K2 SM-11).
pub struct Made {
    /// The answer's word for its form.
    pub format: &'static str,
    pub bytes: Vec<u8>,
    /// What the answer counts in it, and how many it has: the solver's own `texts`, or the `bindings` of a set of keys.
    pub holds: (&'static str, usize),
}

/// Pinned menu handle carried into a macro-set check job so menu words use the preview's resolver.
#[derive(Clone)]
pub struct MenuCheck(pub(crate) Arc<Context>, pub(crate) Arc<Menu>);

impl MenuCheck {
    pub fn identity(&self) -> IdentityBlock {
        self.0.identity(Some(&*self.1))
    }

    pub fn check_word(&self, codes: &[i64]) -> Result<(), Error> {
        crate::layer::preview::check_menu_word(&self.0, &self.1, codes)
    }
}

/// Number of finished macro checks whose answers and plans stay available.
pub const MACRO_CHECKS: usize = 4;

/// Snapshot captured at `file.macro.check` admission.
#[derive(Clone, Default)]
pub struct MacroSnap {
    pub check: String,
    pub solve: u64,
    pub menu: Option<MenuCheck>,
    pub library: String,
    pub existing: BTreeMap<String, Option<(Alphabet, IdentityBlock, String)>>,
}

/// Macro export/check/import payload aliases (K2).
pub type MacroEntry = (Macro, MacroNote, String);
pub type MacroParts = BTreeMap<String, Arc<str>>;
pub type MacroExport = (IdentityBlock, Vec<MacroEntry>, BTreeMap<String, String>);
pub type MacroEntries = Vec<(MacroEntry, Vec<String>)>;
pub type MacroImportPlan =
    (CheckedFile, String, u64, String, IdentityBlock, Option<IdentityBlock>, MacroEntries, MacroParts);

fn no_backup<T>() -> Result<T, Error> {
    Err(Error::new(code::ROW_NOT_BUILT, "this document service makes no backup"))
}

/// An open document by its id ([`Documents::opened`]). Its file is the name that every answer gives it, and that of the file
/// that it had for one which came back without it; it is none where the solver chose none yet.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Opened {
    pub document: String,
    pub kind: DocumentKind,
    pub file: Option<String>,
}

/// The host's document service (ADR-D01.79 to .84; draft). Every method answers the value the layer digests into its
/// receipt's result ([`crate::CommandLayer::document_result`]), or an error that the layer answers as a refusal
/// (`Refused`) for a row that runs no job and as a failure (`Failed`) for a job. A refusal changes nothing; a write is
/// whole or absent.
pub trait Documents: Send {
    /// `file.document.new`: a new untitled document, never saved, of `kind`.
    fn create(&mut self, kind: DocumentKind) -> Result<Value, Error>;
    /// `file.document.open`: reads `file` into a tab. It runs no script and binds a log to no state.
    fn open(&mut self, file: &str) -> Result<Value, Error>;
    /// The open documents, the live session among them, for their places in the box ([`BOX_ROW`]). It reads no file.
    fn opened(&self) -> Vec<Opened> {
        Vec::new()
    }
    /// `file.document.save`: writes the document's bytes to its file; the live session writes the session's log. A notebook's
    /// save also copies the pictures that are not beside it yet, and a Save As all of them: up to 64 of 16 MiB, on the thread
    /// that delivers the row. A caller with a frame to draw delivers these two rows for a notebook on another thread.
    fn save(&mut self, document: &str) -> Result<Value, Error>;
    /// `file.document.save_as`: writes the document's bytes to `destination`, which becomes its file.
    fn save_as(&mut self, document: &str, destination: &str) -> Result<Value, Error>;
    /// `file.document.compile`'s job: the compile result, bound to the SHA-256 of the bytes it compiled.
    fn compile(&mut self, document: &str) -> Result<Value, Error>;
    /// `file.document.close`. The live session does not close; a dirty document closes only with `discard`.
    fn close(&mut self, document: &str, discard: bool) -> Result<Value, Error>;
    /// `file.log.check`'s job: checks `file`'s current bytes, records the result for the import's gate, and answers
    /// it with the file and the SHA-256 it checked ([`CheckedFile`]) and whether it passed.
    fn check(&mut self, file: &str) -> Result<Value, Error>;
    /// `file.log.summary`'s job: what `file` says of its solve, without a replay, and whether a check of its current bytes
    /// passed. What is not known is null. It opens no document, runs no script and records nothing.
    fn summary(&mut self, _file: &str) -> Result<Value, Error> {
        Err(Error::new(code::ROW_NOT_BUILT, "this document service sums up no log"))
    }
    /// A direct export uses exactly the admission and execution of a queued one.
    fn export(&mut self, format: LogFormat, destination: &str) -> Result<Value, Error> {
        let reserved = self.reserve(format, destination)?;
        self.export_reserved(&reserved)
    }
    /// Admission owns the destination until publication or cancellation. The log has nothing of [`Along`].
    fn reserve(&mut self, format: LogFormat, destination: &str) -> Result<Reserved, Error>;
    /// The same for a log with what the solver ticked. A service that cannot take it along refuses it, so that nobody takes
    /// the file for one that has it.
    fn reserve_along(&mut self, format: LogFormat, destination: &str, along: Along) -> Result<Reserved, Error> {
        match along == Along::default() {
            true => self.reserve(format, destination),
            false => Err(Error::new(code::ROW_NOT_BUILT, "this document service writes a log alone")),
        }
    }
    /// The same for a file that the layer made: nothing of it is read later.
    fn reserve_made(&mut self, _made: Made, _destination: &str) -> Result<Reserved, Error> {
        Err(Error::new(code::ROW_NOT_BUILT, "this document service writes no file of the layer's"))
    }
    /// The same for the certificate of a macro, whose turns the writer plays ([`Certificate::bytes`]).
    fn reserve_certificate(&mut self, _certificate: Certificate, _destination: &str) -> Result<Reserved, Error> {
        Err(Error::new(code::ROW_NOT_BUILT, "this document service writes no certificate"))
    }
    /// `file.keymap.check`'s job: what reading `file`'s current bytes in would do to `keys`, with the file and the
    /// SHA-256 of the bytes. Once the job's end is decided, and not before, the host keeps what was checked
    /// ([`KeysInForce::keep`]).
    fn check_keys(&mut self, _file: &str, _keys: &dyn KeysInForce) -> Result<Value, Error> {
        Err(Error::new(code::ROW_NOT_BUILT, "this document service reads no set of keys"))
    }
    fn reserve_macro_export(&mut self, _export: MacroExport, _dest: &str) -> Result<Reserved, Error> {
        Err(Error::new(code::ROW_NOT_BUILT, "no macro sets"))
    }
    fn check_macros(&mut self, _file: &str, _snap: &MacroSnap) -> Result<Value, Error> {
        Err(Error::new(code::ROW_NOT_BUILT, "no macro sets"))
    }
    fn macro_import_plan(&mut self, _checked: &CheckedFile, _check: &str) -> Result<MacroImportPlan, Error> {
        Err(Error::new(code::ROW_NOT_BUILT, "no macro sets"))
    }
    /// Only the issuing service can redeem this admission.
    fn export_reserved(&mut self, reserved: &Reserved) -> Result<Value, Error>;
    /// Whether the service can make a backup now, and why not. It is asked for the row's availability, so it reads no file.
    fn backup_ready(&self) -> Result<(), Error> {
        no_backup()
    }
    /// What stands beside the solve now, for the question whether a backup still holds the present
    /// ([`crate::CommandLayer::backup_is_current`]).
    fn backup_moment(&self) -> Result<TextsMoment, Error> {
        no_backup()
    }
    /// The admission of `file.session.backup` (K2 P9): resolves `destination` among the folders that the solver opened,
    /// takes it once in the table that every save and export uses, and pins the texts, the workspace and the journal as they
    /// stand at `solve`, which is now. The reservation holds all of it for [`Documents::backup_reserved`]. A refusal keeps
    /// nothing, and no file is read or written. A service whose destination may lie on a slow drive leaves it to the writer to
    /// look at the folder and to take the destination.
    fn reserve_backup(&mut self, _solve: &SolveMoment, _destination: &str) -> Result<(TextsMoment, Reserved), Error> {
        no_backup()
    }
    /// Writes the backup that `reserved` admits, on the worker's thread, and takes no destination twice. It looks at `stop`
    /// as it works. Right before the file gets its name it asks `decide`, once, and goes on only at a yes; from then on a
    /// stop comes too late. The destination is free when it returns, and it does not try again by itself. A panic after the
    /// yes is told as [`BackupEnd::Unknown`].
    fn backup_reserved(
        &mut self,
        _reserved: &Reserved,
        _stop: &AtomicBool,
        _decide: &mut dyn FnMut() -> bool,
    ) -> BackupEnd {
        no_backup().map_or_else(BackupEnd::NotPublished, BackupEnd::Published)
    }
    /// `file.log.import`'s file check: the plan of a passed check of `checked`, refused when there is none for that
    /// file and digest, when it did not pass (with its first problem's code), or when the file's bytes are no longer
    /// the checked ones (`PS1:input.digest_mismatch`). Reading it changes nothing.
    fn import_plan(&mut self, checked: &CheckedFile) -> Result<ImportPlan, Error>;
    /// Once the import of `checked` is committed: opens the notebooks of that log as new documents, and answers what came of
    /// it as members of the import's answer, its sentence in `message` among them, or null where there is nothing to say.
    /// The commit stands whatever this does, so it says in the sentence what went wrong.
    fn take_notebooks(&mut self, _checked: &CheckedFile) -> Value {
        Value::Null
    }
    /// Writes the recovery checkpoint of the live session before an import commits, with the current preferences;
    /// answers its name.
    fn checkpoint(&mut self) -> Result<String, Error>;
    /// `app.exit`: saves the live session, with every open document's contents, without a prompt.
    fn exit(&mut self) -> Result<Value, Error>;
}

/// What an export or a backup owns from its admission on ([`Documents::reserve`], [`Documents::reserve_backup`]; K2 P3).
/// Clones are one. Whoever decides how the job ends ([`JobEnd::decide`]) takes it: the service to write there, or the
/// layer to give it back at once. Otherwise it is given back with the last clone.
#[derive(Clone, Default)]
pub struct Reserved(Arc<Mutex<Option<Box<dyn Any + Send>>>>);

impl Reserved {
    pub fn new(owned: impl Any + Send) -> Reserved {
        Reserved(Arc::new(Mutex::new(Some(Box::new(owned)))))
    }

    /// Read admission metadata without taking ownership away from cancellation.
    pub fn inspect<T: Any, R>(&self, read: impl FnOnce(&T) -> R) -> Option<R> {
        let owned = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        owned.as_ref()?.downcast_ref().map(read)
    }

    /// What was reserved, for the first who asks.
    pub fn take(&self) -> Option<Box<dyn Any + Send>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner).take()
    }
}

/// How long an operation on a document waits for its turn, and a document job for the thread of an earlier one. The job that
/// is at work has no limit.
pub const TURN_LIMIT: std::time::Duration = std::time::Duration::from_secs(2);

pub(crate) type Publication = Arc<OnceLock<Result<Value, Error>>>;

/// How the job on a document worker ends ([`crate::CommandLayer::set_document_worker`]; K2 P3). The layer and the worker's
/// handle of the service share it.
#[derive(Debug, Default)]
pub struct JobEnd {
    decided: AtomicBool,
    stopped: AtomicBool,
    told: Mutex<Publication>,
}

impl JobEnd {
    /// Whether the caller decides how the job ends, as only the first who asks does: the layer, whose job was stopped, or
    /// the handle, which asks before it writes a file or keeps a check. Who comes second does neither.
    pub fn decide(&self) -> bool {
        !self.decided.swap(true, Ordering::SeqCst)
    }

    /// Ends the job for its caller, if nobody decided before. From then on its handle writes nothing.
    pub(crate) fn stop(&self) -> bool {
        let first = self.decide();
        if first {
            self.stopped.store(true, Ordering::SeqCst);
        }
        first
    }

    /// Whether the job was stopped, for a handle that works long.
    pub(crate) fn stopped(&self) -> &AtomicBool {
        &self.stopped
    }

    /// The handle tells the job's answer once what it made has its name and is free, though its thread still works.
    pub fn tell(&self, answer: Value) {
        let _ = self.told.lock().unwrap_or_else(PoisonError::into_inner).set(Ok(answer));
    }

    /// Each job keeps its own result, even across retirement and reuse of the worker.
    pub(crate) fn begin(&self) -> Publication {
        let answer = Publication::default();
        *self.told.lock().unwrap_or_else(PoisonError::into_inner) = answer.clone();
        self.stopped.store(false, Ordering::SeqCst);
        self.decided.store(false, Ordering::SeqCst);
        answer
    }
}
