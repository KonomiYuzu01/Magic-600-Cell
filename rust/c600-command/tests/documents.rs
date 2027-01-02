//! LP4-14's document rows and redesigned log rows on the command layer (ADR-D01.79 to .84 as revision 6 amends them;
//! draft), with a fake document service in place of `c600_session::documents::DocumentStore`, whose own tests read and
//! write real logs. These tests pin the layer's half: without a service every row is `KN5:input.row_not_built`;
//! opening, saving, compiling and checking change no live state; `file.log.import` takes its confirmation and its file
//! check before its token, writes the recovery checkpoint, stops every playback state and commits one undoable entry
//! that a reopen replays; and an import that would move a protected orbit, or that names another model, another start
//! or another state, is refused and changes nothing.

use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};
use std::time::{Duration, Instant};

use c600_command::documents::LOG_SUMMARY_ROW;
use c600_command::{
    code, draft_args, ActionEntry, Caller, CancelReason, CheckedFile, CommandLayer, CompletionKind, Direction,
    DocumentKind, Documents, Error, Fate, HeadlessFrames, ImportPlan, JobEnd, LogFormat, MemoryRecorder, MemoryStore,
    PlayStatus, PlaybackState, Receipt, Recorded, Recorder, Recording, Reserved, Secret, Shell, Status, Stop, Table,
    TransactionKind, BACKUP_ROW, BOX_ROW, CERTIFICATE_ROW, DOCUMENT_CLOSE_ROW, DOCUMENT_COMPILE_ROW, DOCUMENT_NEW_ROW,
    DOCUMENT_OPEN_ROW, DOCUMENT_ROWS, DOCUMENT_SAVE_AS_ROW, DOCUMENT_SAVE_ROW, EXIT_ROW, KEYMAP_CHECK_ROW,
    KEYMAP_EXPORT_ROW, LOG_CHECK_ROW, LOG_EXPORT_ROW, LOG_IMPORT_ROW, MACRO_CHECK_ROW, MACRO_EXPORT_ROW,
    MACRO_IMPORT_ROW, RECORD_FILE_ROW, SESSION_DOCUMENT, WHOLE_SESSION,
};
use c600_kernel::json::{self, Value};
use c600_kernel::{Derivation, Kernel, ORBITS};

const SECRET: [u8; 32] = [7; 32];
/// The SHA-256 the fake's check names (any 64 lowercase hexadecimal digits).
const SHA: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
/// PS1.2's code for bytes that are no longer the checked ones.
const DIGEST_MISMATCH: &str = "PS1:input.digest_mismatch";
/// The code the fake's import plan answers when the log names another model.
const IDENTITY_MISMATCH: &str = c600_kernel::codes::IDENTITY_MISMATCH;
/// The code the layer answers when no proved path joins the head and the log's state.
const BRANCH_PATH_UNPROVED: &str = "KN4:input.branch_path_unproved";

fn kernel() -> Arc<Kernel> {
    static KERNEL: OnceLock<Arc<Kernel>> = OnceLock::new();
    KERNEL
        .get_or_init(|| {
            let assets = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..").join("assets");
            match Kernel::load(&assets) {
                Ok(kernel) => Arc::new(kernel),
                Err(error) => panic!("the model in assets/ does not load: {error}"),
            }
        })
        .clone()
}

fn text(value: &str) -> Value {
    Value::String(value.to_owned())
}

fn word(letters: &[i64]) -> Value {
    json::parse(format!(r#"[{{"kind": "word", "moves": {letters:?}}}]"#).as_bytes()).unwrap()
}

/// The full-state hash of the solved state after `letters`.
fn reached(letters: &[i64]) -> String {
    let k = kernel();
    let recipe = k.recipe(&word(letters)).unwrap();
    match k.derive(&k.solved(), &recipe, &k.protected_set(&[]).unwrap()).unwrap() {
        Derivation::Derived(derived) => derived.state.digest().to_owned(),
        Derivation::Refused(refused) => panic!("{refused:?}"),
    }
}

fn code_of(receipt: &Receipt) -> &'static str {
    receipt.status.code().unwrap_or_else(|| panic!("not refused or failed: {:?}", receipt.status))
}

/// What the fake service was asked, in order, and what it answers.
#[derive(Default)]
struct Calls {
    asked: Vec<String>,
    /// The plan of the one passed check it holds.
    plan: Option<ImportPlan>,
    /// Whether the checked file's bytes changed since its check.
    changed: bool,
    checkpoint_fails: bool,
    /// How many destinations its exports have, and whether another one has the next.
    owned: usize,
    occupied: bool,
}

/// The destination that an export of the fake service has.
struct Owned(Fake, LogFormat, String);

fn admission(reserved: &Reserved) -> Result<(LogFormat, String), Error> {
    reserved.inspect(|o: &Owned| (o.1, o.2.clone())).ok_or_else(|| Error::new(code::BY_USER, "cancelled"))
}

impl Drop for Owned {
    fn drop(&mut self) {
        self.0.calls().owned -= 1;
    }
}

/// A document service that keeps no documents: it answers each row with a small record of what it was asked.
#[derive(Clone, Default)]
struct Fake(Arc<Mutex<Calls>>);

impl Fake {
    fn calls(&self) -> MutexGuard<'_, Calls> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn asked(&self) -> Vec<String> {
        self.calls().asked.clone()
    }

    fn answer(&self, what: &str, fields: Vec<(&str, Value)>) -> Result<Value, Error> {
        self.calls().asked.push(what.to_owned());
        let mut fields: Vec<(String, Value)> = fields.into_iter().map(|(k, v)| (k.to_owned(), v)).collect();
        fields.push(("asked".to_owned(), text(what)));
        Ok(Value::Object(fields.into_iter().collect()))
    }
}

impl Documents for Fake {
    fn create(&mut self, kind: DocumentKind) -> Result<Value, Error> {
        self.answer("create", vec![("document", text("untitled-1")), ("kind", text(kind.name()))])
    }

    fn open(&mut self, file: &str) -> Result<Value, Error> {
        self.answer("open", vec![("document", text(file))])
    }

    fn save(&mut self, document: &str) -> Result<Value, Error> {
        self.answer("save", vec![("document", text(document))])
    }

    fn save_as(&mut self, document: &str, destination: &str) -> Result<Value, Error> {
        self.answer("save_as", vec![("document", text(document)), ("file", text(destination))])
    }

    fn compile(&mut self, document: &str) -> Result<Value, Error> {
        self.answer("compile", vec![("document", text(document)), ("passed", Value::Bool(true))])
    }

    fn close(&mut self, document: &str, discard: bool) -> Result<Value, Error> {
        if document == SESSION_DOCUMENT {
            return Err(Error::new(code::ARGUMENT_FORM, "the live session does not close"));
        }
        self.answer("close", vec![("document", text(document)), ("discarded", Value::Bool(discard))])
    }

    fn check(&mut self, file: &str) -> Result<Value, Error> {
        self.answer("check", vec![("file", text(file)), ("sha256", text(SHA)), ("passed", Value::Bool(true))])
    }

    fn summary(&mut self, file: &str) -> Result<Value, Error> {
        self.answer("summary", vec![("file", text(file)), ("steps", Value::Null)])
    }

    fn export(&mut self, format: LogFormat, destination: &str) -> Result<Value, Error> {
        self.answer("export", vec![("format", text(format.name())), ("file", text(destination))])
    }

    fn reserve(&mut self, format: LogFormat, destination: &str) -> Result<Reserved, Error> {
        if self.calls().occupied {
            return Err(Error::new(code::ARGUMENT_FORM, "the destination is another's"));
        }
        self.calls().owned += 1;
        Ok(Reserved::new(Owned(self.clone(), format, destination.to_owned())))
    }

    fn export_reserved(&mut self, reserved: &Reserved) -> Result<Value, Error> {
        let (format, destination) = admission(reserved)?;
        self.export(format, &destination)
    }

    fn import_plan(&mut self, checked: &CheckedFile) -> Result<ImportPlan, Error> {
        let mut calls = self.calls();
        calls.asked.push("import_plan".to_owned());
        if calls.changed {
            return Err(Error::new(DIGEST_MISMATCH, "the file's bytes changed since its check"));
        }
        match &calls.plan {
            Some(plan) if &plan.checked == checked => Ok(plan.clone()),
            _ => Err(Error::new(code::RESULT_GONE, "no passed check of this file and digest")),
        }
    }

    fn checkpoint(&mut self) -> Result<String, Error> {
        let mut calls = self.calls();
        calls.asked.push("checkpoint".to_owned());
        if calls.checkpoint_fails {
            return Err(Error::new(code::COMMIT_FATE, "the checkpoint's write failed"));
        }
        Ok("checkpoint-1".to_owned())
    }

    fn exit(&mut self) -> Result<Value, Error> {
        self.answer("exit", vec![("document", text(SESSION_DOCUMENT))])
    }
}

struct Fixture {
    layer: CommandLayer,
    shell: Shell,
    frames: HeadlessFrames,
    fake: Fake,
}

/// A session at the solved state that protects `orbits`, with the fake service installed when `service` holds.
fn fixture(orbits: &[i64], service: bool) -> Fixture {
    let k = kernel();
    let (start, protected) = (k.solved(), k.protected_set(orbits).unwrap());
    let mut layer =
        CommandLayer::new(k, Table::h08(), Secret::fixed(SECRET), MemoryStore::default(), "s1", start, protected);
    let fake = Fake::default();
    if service {
        layer.set_documents(Box::new(fake.clone()));
    }
    Fixture { layer, shell: Shell::new(Secret::fixed(SECRET), "shell"), frames: HeadlessFrames::new(), fake }
}

fn checked() -> CheckedFile {
    CheckedFile { file: "logs/a.c600log".to_owned(), sha256: SHA.to_owned() }
}

/// A passed check's plan of a log that starts at the solved state and saves its cursor after `letters`.
fn plan(letters: &[i64]) -> ImportPlan {
    let k = kernel();
    ImportPlan {
        checked: checked(),
        model: k.identity().model_id,
        start: k.solved().digest().to_owned(),
        line: word(letters),
        state: reached(letters),
        preferences: Some(r#"{"theme":"log's"}"#.to_owned()),
        left_out: Default::default(),
    }
}

fn import_args(confirm: bool) -> Value {
    let mut args = vec![("checked".to_owned(), checked().to_json())];
    if confirm {
        args.push(("confirm".to_owned(), Value::Bool(true)));
    }
    Value::Object(args.into_iter().collect())
}

/// Every document row with arguments of its forms.
fn args_of(row: &str) -> Value {
    let document = || ("document", text("untitled-1"));
    match row {
        DOCUMENT_NEW_ROW => json::object([("kind", text("log"))]),
        DOCUMENT_OPEN_ROW => json::object([("file", text("logs/a.c600log"))]),
        DOCUMENT_SAVE_ROW | DOCUMENT_COMPILE_ROW => json::object([document()]),
        DOCUMENT_SAVE_AS_ROW => json::object([document(), ("destination", text("logs/b.c600log"))]),
        DOCUMENT_CLOSE_ROW => json::object([document(), ("discard", Value::Bool(true))]),
        LOG_EXPORT_ROW => json::object([
            ("destination", text("logs/out.c600log")),
            ("format", text(LogFormat::Log.name())),
            ("history", text(WHOLE_SESSION)),
        ]),
        LOG_CHECK_ROW | LOG_SUMMARY_ROW => json::object([("file", text("logs/a.c600log"))]),
        LOG_IMPORT_ROW => import_args(true),
        EXIT_ROW => json::object([]),
        BOX_ROW => json::object([document(), ("shelf", text("trials"))]),
        BACKUP_ROW => json::object([("session", text("cmd-documents")), ("destination", text("logs/a.zip"))]),
        RECORD_FILE_ROW => json::object([
            ("destination", text("logs/solve.json")),
            ("record", json::object([("entry", Value::Null), ("solve", Value::Int(0))])),
            ("words", Value::Bool(false)),
        ]),
        MACRO_EXPORT_ROW => json::object([
            ("destination", text("logs/set.c600macros")),
            ("macros", Value::Array(vec![json::object([("record", text("macro/a")), ("version", Value::Int(1))])])),
        ]),
        CERTIFICATE_ROW => json::object([
            ("destination", text("logs/a.json")),
            ("macro", json::object([("record", text("macro/a")), ("version", Value::Int(1))])),
        ]),
        MACRO_CHECK_ROW => json::object([("file", text("logs/set.c600macros"))]),
        KEYMAP_CHECK_ROW => json::object([("file", text("keys/mine.json"))]),
        KEYMAP_EXPORT_ROW => {
            let keymap = json::object([("digest", text(SHA)), ("revision", Value::Int(0))]);
            json::object([("destination", text("keys/mine.json")), ("keymap", keymap)])
        }
        MACRO_IMPORT_ROW => json::object([
            (
                "checked",
                json::object([("check", Value::Int(1)), ("file", text("logs/set.c600macros")), ("sha256", text(SHA))]),
            ),
            ("confirm", Value::Bool(true)),
        ]),
        other => panic!("not a document row: {other}"),
    }
}

impl Fixture {
    fn press(&mut self, row: &str, args: Value) -> Receipt {
        self.shell.invoke(&mut self.layer, row, args).unwrap()
    }

    /// Previews, presents and commits `letters`.
    fn commit(&mut self, letters: &[i64]) {
        let receipt = self.press("operation.preview", draft_args(&word(letters)));
        let Status::Running(id) = receipt.status else { panic!("preview not admitted: {:?}", receipt.status) };
        assert_eq!(self.layer.run_jobs(), 1);
        self.frames.present(&mut self.shell, &mut self.layer, id).unwrap();
        let receipt = self.press("operation.execute", json::object([("preview", Value::Int(id as i64))]));
        assert!(matches!(receipt.status, Status::Committed(_)), "{:?}", receipt.status);
    }

    /// The live state: the labels' digest, the revision and the journal's length.
    fn live(&self) -> (String, c600_command::Revision, usize) {
        (self.layer.snapshot().digest().to_owned(), self.layer.revision().clone(), self.layer.store().log.len())
    }

    /// The service's answer a completed receipt's result names, with the completion's kind.
    fn answer(&self, receipt: &Receipt) -> (CompletionKind, Value) {
        let Status::Completed(completion) = &receipt.status else { panic!("not completed: {:?}", receipt.status) };
        let result = completion.result.as_ref().expect("a result");
        (completion.kind, self.layer.document_result(&result.digest).expect("the answer is kept").clone())
    }
}

/// Without the host's document service, each row that it answers is `KN5:input.row_not_built` and writes nothing, as before
/// LP4-14.
#[test]
fn without_a_document_service_every_document_row_is_not_built() {
    let mut f = fixture(&[], false);
    let before = f.live();
    for row in DOCUMENT_ROWS {
        assert_eq!(f.layer.availability(row).unwrap_err().code, code::ROW_NOT_BUILT, "{row}");
        let receipt = f.press(row, args_of(row));
        assert_eq!(code_of(&receipt), code::ROW_NOT_BUILT, "{row}");
    }
    assert_eq!(f.live(), before);
}

/// Never: an export takes along what nobody ticked, or a service that writes a log alone is asked for more and does not say
/// so. A tick that is no tick is refused (K2 W12.7).
#[test]
fn an_export_asks_only_for_what_was_ticked() {
    for tick in ["notebooks", "plan_notes"] {
        let mut f = fixture(&[], true);
        let with = |value: Value| {
            let Value::Object(mut args) = args_of(LOG_EXPORT_ROW) else { unreachable!() };
            args.insert(tick.to_owned(), value);
            Value::Object(args)
        };
        assert_eq!(code_of(&f.press(LOG_EXPORT_ROW, with(text("yes")))), code::ARGUMENT_FORM, "{tick}");
        assert_eq!(code_of(&f.press(LOG_EXPORT_ROW, with(Value::Bool(true)))), code::ROW_NOT_BUILT, "{tick}");
        assert_eq!(f.fake.calls().owned, 0, "{tick}");
        let receipt = f.press(LOG_EXPORT_ROW, with(Value::Bool(false)));
        assert!(matches!(receipt.status, Status::Running(_)), "{tick}: {receipt:?}");
    }
}

/// ADR-D01.79 to .81: a new document, an open, a save, a save as, a close and the exit's save are answered at once from
/// the service; a compile, a check and an export run as jobs on the exclusive lane. None takes an action number or
/// changes the labels, the revision or the journal: opening or compiling a log binds no live state. (This service names
/// no kind and file of what it opened. Where one does, the file's place in the box is an action: `tests/shelves.rs`.)
#[test]
fn opening_saving_and_compiling_documents_change_no_live_state() {
    let mut f = fixture(&[], true);
    f.commit(&[3]);
    let before = f.live();
    for (row, kind, asked) in [
        (DOCUMENT_NEW_ROW, CompletionKind::App, "create"),
        (DOCUMENT_OPEN_ROW, CompletionKind::File, "open"),
        (DOCUMENT_SAVE_ROW, CompletionKind::File, "save"),
        (DOCUMENT_SAVE_AS_ROW, CompletionKind::File, "save_as"),
        (DOCUMENT_CLOSE_ROW, CompletionKind::App, "close"),
        (EXIT_ROW, CompletionKind::App, "exit"),
    ] {
        let receipt = f.press(row, args_of(row));
        assert_eq!(receipt.job, None, "{row}");
        let (completed, answer) = f.answer(&receipt);
        assert_eq!(completed, kind, "{row}");
        assert_eq!(answer.get("asked"), Some(&text(asked)), "{row}");
        assert_eq!(f.live(), before, "{row}");
    }
    for (row, kind, asked) in [
        (DOCUMENT_COMPILE_ROW, CompletionKind::Query, "compile"),
        (LOG_CHECK_ROW, CompletionKind::Query, "check"),
        (LOG_SUMMARY_ROW, CompletionKind::Query, "summary"),
        (LOG_EXPORT_ROW, CompletionKind::File, "export"),
    ] {
        let started = f.press(row, args_of(row));
        let Status::Running(job) = started.status else { panic!("{row}: {:?}", started.status) };
        assert_eq!(f.layer.run_jobs(), 1, "{row}");
        let receipt = f.layer.kernel_outcome(&Caller::Shell, &started.command, &started.request);
        let (completed, answer) = f.answer(&receipt);
        assert_eq!(completed, kind, "{row}");
        assert_eq!(answer.get("asked"), Some(&text(asked)), "{row}: job {job}");
        assert_eq!(f.live(), before, "{row}");
    }
    // An unknown format, a malformed checked file and the live session's close are refused, and change nothing.
    let bad = json::object([
        ("destination", text("logs/out.c600log")),
        ("format", text("pdf")),
        ("history", text(WHOLE_SESSION)),
    ]);
    assert_eq!(code_of(&f.press(LOG_EXPORT_ROW, bad)), code::ARGUMENT_FORM);
    let bad = json::object([("checked", json::object([("file", text("a")), ("sha256", text("00"))]))]);
    assert_eq!(code_of(&f.press(LOG_IMPORT_ROW, bad)), code::ARGUMENT_FORM);
    let session = json::object([("document", text(SESSION_DOCUMENT))]);
    assert_eq!(code_of(&f.press(DOCUMENT_CLOSE_ROW, session)), code::ARGUMENT_FORM);
    assert_eq!(f.live(), before);
}

/// ADR-D01.82: `file.log.import` is refused, writing nothing, without the solver's confirmation, without a passed check
/// of the same file digest, and when the file's bytes changed since their check. Both gates come before the token's
/// authentication, which spends it: a press whose token another secret minted is refused by each gate first, and with
/// `KN5:auth.token_invalid` only once both hold. The shell's press then commits.
#[test]
fn an_import_needs_its_confirmation_and_its_file_check_before_its_token() {
    let mut f = fixture(&[], true);
    let before = f.live();
    let mut forger = Shell::new(Secret::fixed([9; 32]), "forger");
    let mut forged = |f: &mut Fixture, confirm: bool| {
        let forged = forger.prepare(&f.layer, LOG_IMPORT_ROW, import_args(confirm)).unwrap();
        f.layer.invoke(&Caller::Shell, forged)
    };
    assert_eq!(code_of(&forged(&mut f, false)), code::CONFIRMATION_REQUIRED);
    assert_eq!(code_of(&f.press(LOG_IMPORT_ROW, import_args(false))), code::CONFIRMATION_REQUIRED);
    assert!(f.fake.asked().is_empty(), "no file check is read without the confirmation");

    assert_eq!(code_of(&forged(&mut f, true)), code::RESULT_GONE, "no passed check of this file");
    assert_eq!(code_of(&f.press(LOG_IMPORT_ROW, import_args(true))), code::RESULT_GONE);
    f.fake.calls().plan = Some(plan(&[1, 2]));
    f.fake.calls().changed = true;
    assert_eq!(code_of(&forged(&mut f, true)), DIGEST_MISMATCH, "the bytes changed since their check");
    assert_eq!(code_of(&f.press(LOG_IMPORT_ROW, import_args(true))), DIGEST_MISMATCH);
    f.fake.calls().changed = false;
    assert_eq!(code_of(&forged(&mut f, true)), code::TOKEN_INVALID, "the token, once both gates hold");
    assert_eq!(f.live(), before);
    assert!(!f.fake.asked().contains(&"checkpoint".to_owned()), "no checkpoint before a refusal");

    let receipt = f.press(LOG_IMPORT_ROW, import_args(true));
    assert!(matches!(receipt.status, Status::Committed(_)), "{:?}", receipt.status);
}

/// ADR-D01.82 and LP4-14: an import from a head that is not the start writes the recovery checkpoint, then commits one
/// journal entry, a retained move under `file.log.import` whose word goes from the head back to the start and along
/// the log's line, and lands on the log's saved state. `session.undo` returns to the state before the import, and a
/// reopen replays the import to the same state. The log's preferences are not applied: the layer holds none.
#[test]
fn an_import_commits_one_undoable_entry_after_its_recovery_checkpoint() {
    let mut f = fixture(&[], true);
    f.commit(&[5]);
    let (before, _, log) = f.live();
    f.fake.calls().plan = Some(plan(&[1, 2]));
    let receipt = f.press(LOG_IMPORT_ROW, import_args(true));
    assert!(matches!(receipt.status, Status::Committed(_)), "{:?}", receipt.status);
    assert_eq!(f.fake.asked(), ["import_plan", "checkpoint"]);
    assert_eq!(f.layer.import_checkpoint(), Some("checkpoint-1"));
    assert_eq!(f.layer.snapshot().digest(), reached(&[1, 2]));
    assert_eq!(f.layer.store().log.len(), log + 1, "one journal entry");
    let entry = f.layer.store().log.last().unwrap();
    assert_eq!((entry.kind, entry.row.as_str()), (TransactionKind::Commit, LOG_IMPORT_ROW));
    assert_eq!((entry.pre.as_str(), entry.post.as_str()), (before.as_str(), reached(&[1, 2]).as_str()));
    assert_eq!(f.layer.store().notes[&entry.order].origin, Some(c600_command::Origin::Import));

    let reopened = CommandLayer::open(kernel(), Table::h08(), Secret::fixed(SECRET), f.layer.store().clone()).unwrap();
    assert_eq!(reopened.snapshot().digest(), reached(&[1, 2]), "a reopen replays the import");

    let hint = f.layer.undo_hint(Direction::Undo).expect("the import is on top");
    let undo = f.press("session.undo", json::object([("hint", hint.to_json())]));
    assert!(matches!(undo.status, Status::Committed(_)), "{:?}", undo.status);
    assert_eq!(f.layer.snapshot().digest(), before, "the undo returns to the state before the import");
}

/// KN2: an import is a commit under the protected set and the policy in force, so a log whose line would move a
/// protected orbit is refused with the protection code; a log of another model, of another start or whose line does
/// not reach its saved state is refused too. None writes the checkpoint or the journal.
#[test]
fn an_import_keeps_every_protected_orbit_and_refuses_another_model_start_or_state() {
    let every: Vec<i64> = (0..ORBITS as i64).collect();
    let mut f = fixture(&every, true);
    let before = f.live();
    f.fake.calls().plan = Some(plan(&[1]));
    assert_eq!(code_of(&f.press(LOG_IMPORT_ROW, import_args(true))), code::ORBIT_WOULD_MOVE);

    let mut f2 = fixture(&[], true);
    let before2 = f2.live();
    let cases = [
        (ImportPlan { model: "another-model".into(), ..plan(&[1]) }, IDENTITY_MISMATCH),
        (ImportPlan { start: reached(&[4]), ..plan(&[1]) }, BRANCH_PATH_UNPROVED),
        (ImportPlan { state: reached(&[2]), ..plan(&[1]) }, code::STATE_HASH_MISMATCH),
    ];
    for (bad, expected) in cases {
        f2.fake.calls().plan = Some(bad);
        assert_eq!(code_of(&f2.press(LOG_IMPORT_ROW, import_args(true))), expected);
    }
    assert!(!f.fake.asked().contains(&"checkpoint".to_owned()));
    assert!(!f2.fake.asked().contains(&"checkpoint".to_owned()));
    assert_eq!((f.live(), f2.live()), (before, before2));
}

/// An import is judged by the closed layers as any commit is (ADR-D01.65): what one of them holds is not moved, and a
/// layer that nobody can judge stops the import. The refusal writes no checkpoint and names the layer and the turn.
#[test]
fn an_import_moves_nothing_that_a_closed_layer_holds() {
    let piece = {
        let k = kernel();
        let (from, to) = k.letter_pairs(1).unwrap();
        let at = |slot: i32| k.slot_positions()[slot as usize];
        let moved = from.iter().zip(to).find(|(from, to)| at(**from) != at(**to)).expect("a turn moves pieces");
        i64::from(at(*moved.0))
    };
    let orbit = i64::from(kernel().position_orbits()[piece as usize]);
    let one = |n: i64| Value::Array(vec![Value::Int(n)]);
    let holds = |of: &str, members: Value| {
        let mut holds: std::collections::BTreeMap<String, Value> =
            ["places", "pieces", "groups", "orbits"].map(|name| (name.to_owned(), Value::Array(Vec::new()))).into();
        holds.insert(of.to_owned(), members);
        Value::Object(holds)
    };
    let layer = |held: Value| {
        let mut f = fixture(&[], true);
        let strict = json::object([("policy", text("strict")), ("confirm", Value::Bool(true))]);
        assert!(matches!(f.press("protection.policy.set", strict).status, Status::Completed(_)));
        let args = json::object([("name", text("Cross")), ("holds", held), ("on", Value::Bool(true))]);
        let kept = f.press("protection.layer.save", args);
        assert!(matches!(kept.status, Status::Completed(_)), "{:?}", kept.status);
        f
    };
    let refused = |f: &mut Fixture| {
        let before = f.live();
        f.fake.calls().plan = Some(plan(&[4, 1]));
        let Status::Refused(error) = f.press(LOG_IMPORT_ROW, import_args(true)).status else {
            panic!("the import moves what a closed layer holds")
        };
        assert_eq!((f.live(), f.fake.asked().contains(&"checkpoint".to_owned())), (before, false));
        assert!(error.detail.contains("Cross"), "{error:?}");
        let rows = error.to_json().get("touched").and_then(Value::as_array).map(<[Value]>::to_vec).expect("the layer");
        assert_eq!((error.code, rows.len()), ("KN2:protection.piece_would_move", 1));
        rows[0].clone()
    };
    for (of, members) in [("places", one(piece)), ("pieces", one(piece)), ("orbits", one(orbit))] {
        let mut f = layer(holds(of, members));
        let row = refused(&mut f);
        assert!(row.get("step").and_then(Value::as_i64).is_some(), "{of}: {row:?}");
        let layer =
            f.layer.record("lock/1").map(|_| json::object([("record", text("lock/1")), ("version", Value::Int(1))]));
        assert_eq!(row.get("layer"), layer.as_ref());
        let open =
            json::object([("layer", layer.unwrap()), ("on", Value::Bool(false)), ("confirm", Value::Bool(true))]);
        assert!(matches!(f.press("protection.layer.switch", open).status, Status::Completed(_)));
        let receipt = f.press(LOG_IMPORT_ROW, import_args(true));
        assert!(matches!(receipt.status, Status::Committed(_)), "{of}: {:?}", receipt.status);
    }

    // A journal from elsewhere, whose closed layer holds a set that is not there.
    let mut store = layer(holds("pieces", one(piece))).layer.store().clone();
    let payload = &mut store.log.last_mut().unwrap().records[0].value.as_mut().unwrap().payload;
    let Value::Object(fields) = payload else { unreachable!("an object") };
    fields.insert("holds".to_owned(), holds("groups", Value::Array(vec![text("set/gone")])));
    let mut f = fixture(&[], true);
    f.layer = CommandLayer::open(kernel(), Table::h08(), Secret::fixed(SECRET), store).unwrap();
    f.layer.set_documents(Box::new(f.fake.clone()));
    assert!(refused(&mut f).get("unjudged").is_some());
}

/// LP4-14's reading for playback states (EV4.18, EV4.22): an import replaces the action numbers a playback's map names,
/// so every playback state is stopped with `KN7:cancelled.revision_replaced` and its map emptied, durably, before the
/// import commits (a finished one keeps its status and only its map is emptied); a later play starts from its recorded step against the imported session. A checkpoint that fails
/// answers `failed` and stops nothing.
#[test]
fn an_import_stops_every_playback_and_empties_its_action_map() {
    let mut f = fixture(&[], true);
    let recorder = MemoryRecorder::new();
    let mut waiting = PlaybackState::new("p", "digest-of-p", 2);
    waiting.actions = vec![ActionEntry { recorded: 1, played: 1 }];
    waiting.status = PlayStatus::Waiting(2);
    let mut finished = PlaybackState::new("f", "digest-of-f", 3);
    finished.actions = vec![ActionEntry { recorded: 2, played: 2 }];
    finished.status = PlayStatus::Finished;
    let mut held = Recorded::default();
    held.playbacks.insert("p".to_owned(), waiting.clone());
    held.playbacks.insert("f".to_owned(), finished.clone());
    recorder.put(held);
    f.layer.set_recorder(Box::new(recorder.clone())).unwrap();
    f.fake.calls().plan = Some(plan(&[1, 2]));

    f.fake.calls().checkpoint_fails = true;
    let (before, writes) = (f.live(), recorder.writes());
    let failed = f.press(LOG_IMPORT_ROW, import_args(true));
    assert!(matches!(failed.status, Status::Failed(_)), "{:?}", failed.status);
    assert_eq!((f.live(), recorder.writes()), (before, writes), "a failed checkpoint stops nothing");
    assert_eq!(f.layer.playback("p"), Some(&waiting));

    f.fake.calls().checkpoint_fails = false;
    let receipt = f.press(LOG_IMPORT_ROW, import_args(true));
    assert!(matches!(receipt.status, Status::Committed(_)), "{:?}", receipt.status);
    let stopped = PlaybackState {
        actions: Vec::new(),
        status: PlayStatus::Stopped(Stop::Code(code::REVISION_REPLACED.to_owned())),
        ..waiting
    };
    assert_eq!(f.layer.playback("p"), Some(&stopped));
    assert_eq!(recorder.held().playbacks.get("p"), Some(&stopped), "durably");
    // A finished playback stays finished; only its map, which names pre-import actions, is emptied.
    let emptied = PlaybackState { actions: Vec::new(), ..finished };
    assert_eq!(recorder.held().playbacks.get("f"), Some(&emptied));
}

/// The worker's handle of the fake service: an export waits for the test's word, then writes unless its job was stopped.
/// With `writes`, it says there that it is about to write and waits for a second word. When it `tells`, it tells its answer
/// once it wrote, says so there too, and waits for another word before it ends.
struct Slow {
    fake: Fake,
    go: Receiver<()>,
    writes: Option<Sender<()>>,
    end: Arc<JobEnd>,
    tells: bool,
}

impl Documents for Slow {
    fn create(&mut self, kind: DocumentKind) -> Result<Value, Error> {
        self.fake.create(kind)
    }

    fn open(&mut self, file: &str) -> Result<Value, Error> {
        self.fake.open(file)
    }

    fn save(&mut self, document: &str) -> Result<Value, Error> {
        self.fake.save(document)
    }

    fn save_as(&mut self, document: &str, destination: &str) -> Result<Value, Error> {
        self.fake.save_as(document, destination)
    }

    fn compile(&mut self, _document: &str) -> Result<Value, Error> {
        panic!("the service broke")
    }

    fn close(&mut self, document: &str, discard: bool) -> Result<Value, Error> {
        self.fake.close(document, discard)
    }

    fn check(&mut self, file: &str) -> Result<Value, Error> {
        self.fake.check(file)
    }

    fn reserve(&mut self, format: LogFormat, destination: &str) -> Result<Reserved, Error> {
        self.fake.reserve(format, destination)
    }

    fn export_reserved(&mut self, reserved: &Reserved) -> Result<Value, Error> {
        self.go.recv().expect("the test's word");
        if !self.end.decide() {
            self.fake.calls().asked.push("cancelled".to_owned());
            return Err(Error::new(code::BY_USER, "the job was cancelled"));
        }
        if let Some(writes) = &self.writes {
            writes.send(()).expect("the test listens");
            self.go.recv().expect("the test's word");
        }
        let answer = self.fake.export_reserved(reserved)?;
        drop(reserved.take());
        if self.tells {
            self.end.tell(answer.clone());
            if let Some(writes) = &self.writes {
                writes.send(()).expect("the test listens");
            }
            self.go.recv().expect("the test's word");
        }
        Ok(answer)
    }

    fn import_plan(&mut self, checked: &CheckedFile) -> Result<ImportPlan, Error> {
        self.fake.import_plan(checked)
    }

    fn checkpoint(&mut self) -> Result<String, Error> {
        self.fake.checkpoint()
    }

    fn exit(&mut self) -> Result<Value, Error> {
        self.fake.exit()
    }
}

/// How long a wait lasts that only a broken job needs whole.
const GUARD: Duration = Duration::from_secs(300);

/// `call` comes back while the worker waits for `word`. Without it the worker goes on after a minute, and that is the failure:
/// how fast the computer is does not count.
#[track_caller]
fn beside_the_worker(word: &Sender<()>, what: &str, call: impl FnOnce()) {
    let ((back, waits), word) = (channel(), word.clone());
    let guard = std::thread::spawn(move || {
        let late = waits.recv_timeout(Duration::from_secs(60)).is_err();
        if late {
            let _ = (word.send(()), word.send(()));
        }
        late
    });
    call();
    let _ = back.send(());
    assert!(!guard.join().unwrap(), "{what}");
}

/// The outcome of `started`, once the layer's `run_jobs`, called again and again as a host's frames do, settled it.
fn settled(f: &mut Fixture, started: &Receipt) -> Receipt {
    let end = Instant::now() + GUARD;
    loop {
        f.layer.run_jobs();
        let receipt = f.layer.kernel_outcome(&Caller::Shell, &started.command, &started.request);
        if !matches!(receipt.status, Status::Running(_)) {
            return receipt;
        }
        assert!(Instant::now() < end, "the job does not end");
        std::thread::sleep(Duration::from_millis(1));
    }
}

/// K2 P3: with a second handle of the service a document job leaves the caller's thread. `run_jobs` comes back while the
/// job works; the job is live and holds the exclusive lane; the other document rows answer meanwhile; a stop ends it at
/// once and what it was making is not written; the next job waits for the thread and gets its own answer; and a service
/// that breaks fails its job alone. An export has its destination from its admission until it ends or is stopped (R3-01).
#[test]
fn a_document_job_works_off_the_callers_thread_and_a_stop_ends_it() {
    let mut f = fixture(&[], true);
    let (word, go) = channel();
    let end = Arc::new(JobEnd::default());
    let slow = Slow { fake: f.fake.clone(), go, writes: None, end: end.clone(), tells: false };
    f.layer.set_document_worker(Box::new(slow), end);
    let before = f.live();
    let exports = |f: &Fixture| f.fake.asked().iter().filter(|asked| *asked == "export").count();

    let first = f.press(LOG_EXPORT_ROW, args_of(LOG_EXPORT_ROW));
    let Status::Running(job) = first.status else { panic!("{:?}", first.status) };
    for _ in 0..3 {
        f.layer.run_jobs();
        let live: Vec<(u64, String)> = f.layer.live_jobs().into_iter().map(|live| (live.id, live.row)).collect();
        assert_eq!(live, [(job, LOG_EXPORT_ROW.to_owned())]);
    }
    assert_eq!(f.layer.availability(LOG_CHECK_ROW).unwrap_err().code, code::LANE_FULL);
    let created = f.press(DOCUMENT_NEW_ROW, args_of(DOCUMENT_NEW_ROW));
    assert_eq!(f.answer(&created).1.get("asked"), Some(&text("create")));

    assert_eq!(f.fake.calls().owned, 1);
    let stop = f.press("job.stop", json::object([("job", Value::Int(job as i64))]));
    assert!(matches!(stop.status, Status::Completed(_)), "{:?}", stop.status);
    let ended = f.layer.kernel_outcome(&Caller::Shell, &first.command, &first.request);
    assert_eq!(ended.status, Status::Cancelled(CancelReason::ByUser));
    assert!(f.layer.live_jobs().is_empty());
    assert_eq!(f.fake.calls().owned, 0, "its destination is free, though its thread still works");

    // An export whose destination is another's is refused at once, and no job begins.
    f.fake.calls().occupied = true;
    let refused = f.press(LOG_EXPORT_ROW, args_of(LOG_EXPORT_ROW));
    assert!(matches!(&refused.status, Status::Refused(e) if e.code == code::ARGUMENT_FORM), "{:?}", refused.status);
    assert!(f.layer.live_jobs().is_empty());
    f.fake.calls().occupied = false;

    // The lane is free at once; the next export starts when the stopped one's thread is back.
    let second = f.press(LOG_EXPORT_ROW, args_of(LOG_EXPORT_ROW));
    assert_eq!(f.fake.calls().owned, 1, "it has its destination before it starts");
    f.layer.run_jobs();
    word.send(()).unwrap();
    word.send(()).unwrap();
    let receipt = settled(&mut f, &second);
    let (kind, answer) = f.answer(&receipt);
    assert_eq!((kind, answer.get("asked")), (CompletionKind::File, Some(&text("export"))));
    assert_eq!(exports(&f), 1, "the stopped export wrote nothing");
    assert_eq!(f.fake.calls().owned, 0);
    let ended = f.layer.kernel_outcome(&Caller::Shell, &first.command, &first.request);
    assert_eq!(ended.status, Status::Cancelled(CancelReason::ByUser), "its receipt stays");

    let broken = f.press(DOCUMENT_COMPILE_ROW, args_of(DOCUMENT_COMPILE_ROW));
    let receipt = settled(&mut f, &broken);
    assert_eq!(code_of(&receipt), code::ENGINE_LOST);
    let checked = f.press(LOG_CHECK_ROW, args_of(LOG_CHECK_ROW));
    assert!(matches!(settled(&mut f, &checked).status, Status::Completed(_)));
    assert_eq!(f.live(), before, "no document job changes the live state");

    // A layer that goes while a job works ends the job first.
    let last = f.press(LOG_EXPORT_ROW, args_of(LOG_EXPORT_ROW));
    assert!(matches!(last.status, Status::Running(_)));
    f.layer.run_jobs();
    word.send(()).unwrap();
    let fake = f.fake.clone();
    drop(f);
    assert!(fake.asked().iter().filter(|asked| *asked == "export").count() <= 2);
}

/// K2 P3: a job is stopped or it writes, never both. A stop that comes once the job began to write is refused as one of a
/// job that ended, and the job completes with what it wrote.
#[test]
fn a_stop_that_comes_after_a_document_job_began_to_write_does_not_cancel_it() {
    let mut f = fixture(&[], true);
    let ((word, go), (writes, begun)) = (channel(), channel());
    let end = Arc::new(JobEnd::default());
    let slow = Slow { fake: f.fake.clone(), go, writes: Some(writes), end: end.clone(), tells: false };
    f.layer.set_document_worker(Box::new(slow), end);
    let export = f.press(LOG_EXPORT_ROW, args_of(LOG_EXPORT_ROW));
    let Status::Running(job) = export.status else { panic!("{:?}", export.status) };
    f.layer.run_jobs();
    word.send(()).unwrap();
    begun.recv_timeout(GUARD).unwrap();
    for _ in 0..2 {
        let stop = f.press("job.stop", json::object([("job", Value::Int(job as i64))]));
        word.send(()).unwrap();
        assert_eq!(code_of(&stop), code::JOB_NOT_LIVE);
    }
    let receipt = settled(&mut f, &export);
    let (kind, answer) = f.answer(&receipt);
    assert_eq!((kind, answer.get("asked")), (CompletionKind::File, Some(&text("export"))));
}

/// K2 P3, R2-09: a document job completes when its worker tells its answer, though the worker's thread is still at work, and
/// the next job waits for the thread.
#[test]
fn a_document_job_completes_when_its_worker_tells_its_answer() {
    let mut f = fixture(&[], true);
    let (word, go) = channel();
    let end = Arc::new(JobEnd::default());
    let slow = Slow { fake: f.fake.clone(), go, writes: None, end: end.clone(), tells: true };
    f.layer.set_document_worker(Box::new(slow), end);
    let first = f.press(LOG_EXPORT_ROW, args_of(LOG_EXPORT_ROW));
    f.layer.run_jobs();
    word.send(()).unwrap();
    let done = settled(&mut f, &first);
    let (kind, answer) = f.answer(&done);
    assert_eq!((kind, answer.get("asked")), (CompletionKind::File, Some(&text("export"))));
    assert!(f.layer.live_jobs().is_empty());

    let second = f.press(LOG_EXPORT_ROW, args_of(LOG_EXPORT_ROW));
    word.send(()).unwrap();
    // This word ended the first thread or, were there a second one already, began its export.
    for _ in 0..50 {
        f.layer.run_jobs();
        std::thread::sleep(Duration::from_millis(1));
    }
    assert_eq!(f.fake.asked().iter().filter(|asked| *asked == "export").count(), 1, "one thread runs the jobs");
    let _ = (word.send(()), word.send(()));
    let done = settled(&mut f, &second);
    assert_eq!(f.answer(&done).0, CompletionKind::File);
}

/// K2 P3, P3-05, P3-06 and R2-09: a session or an epoch that ends takes the worker's own word for its document job. An
/// export that has not begun to write is cancelled at once and writes nothing; one that wrote is answered as completed
/// though no `run_jobs` saw its end, also when it told its answer and its thread is still at work; and one that still
/// writes has an unknown outcome.
#[test]
fn an_ended_epoch_takes_the_workers_word_for_its_document_job() {
    for restart in [true, false] {
        for writing in 0..4 {
            let mut f = fixture(&[], true);
            let ((word, go), (writes, begun)) = (channel(), channel());
            let end = Arc::new(JobEnd::default());
            let slow = Slow { fake: f.fake.clone(), go, writes: Some(writes), end: end.clone(), tells: writing == 3 };
            f.layer.set_document_worker(Box::new(slow), end.clone());
            let idle = Arc::strong_count(&end);
            let export = f.press(LOG_EXPORT_ROW, args_of(LOG_EXPORT_ROW));
            assert!(matches!(export.status, Status::Running(_)), "{:?}", export.status);
            f.layer.run_jobs();
            let did = |f: &Fixture, what: &str| f.fake.asked().iter().any(|asked| asked == what);
            let until = |f: &Fixture, what: &[&str]| {
                let end = Instant::now() + GUARD;
                while !what.iter().any(|what| did(f, what)) {
                    assert!(Instant::now() < end, "the job does not end");
                    std::thread::sleep(Duration::from_millis(1));
                }
            };
            if writing > 0 {
                word.send(()).unwrap();
                begun.recv_timeout(GUARD).unwrap();
            }
            if writing % 2 == 1 {
                word.send(()).unwrap();
                until(&f, &["export"]);
                if writing == 3 {
                    begun.recv_timeout(GUARD).unwrap();
                }
                // A run's thread holds the end until its answer is told.
                let limit = Instant::now() + GUARD;
                while writing == 1 && Arc::strong_count(&end) > idle {
                    assert!(Instant::now() < limit, "the thread does not end");
                    std::thread::sleep(Duration::from_millis(1));
                }
            }
            beside_the_worker(&word, "the end waited for the thread", || match restart {
                true => f.layer.restart(Secret::fixed([7; 32])),
                false => f.layer.end_document_jobs(),
            });
            assert!(f.layer.live_jobs().is_empty());
            let ended = f.layer.kernel_outcome(&Caller::Shell, &export.command, &export.request);
            match writing {
                0 => {
                    word.send(()).unwrap();
                    let _ = word.send(());
                    until(&f, &["export", "cancelled"]);
                    assert!(!did(&f, "export"), "an ended epoch's export wrote (restart: {restart})");
                    assert_eq!(ended.status, Status::Cancelled(CancelReason::ByUser), "restart: {restart}");
                }
                1 | 3 => {
                    let (kind, answer) = f.answer(&ended);
                    assert_eq!((kind, answer.get("asked")), (CompletionKind::File, Some(&text("export"))));
                    let _ = word.send(());
                }
                _ => {
                    assert_eq!(ended.status, Status::UnknownOutcome);
                    word.send(()).unwrap();
                    until(&f, &["export"]);
                    let end = Instant::now() + GUARD;
                    loop {
                        let late = f.layer.kernel_outcome(&Caller::Shell, &export.command, &export.request);
                        if matches!(late.status, Status::Completed(_)) {
                            assert_eq!(f.answer(&late).0, CompletionKind::File);
                            break;
                        }
                        assert!(Instant::now() < end);
                        std::thread::yield_now();
                    }
                }
            }
        }
    }
}

/// The rulings on the read of 6f44c51f, 1 and 3: a job whose thread breaks while it has its destination gives it back before
/// its failure is told, also when its epoch ended before.
#[test]
fn a_document_job_that_breaks_frees_its_destination_before_it_is_told() {
    for ended in [false, true] {
        let mut f = fixture(&[], true);
        let ((word, go), (writes, begun)) = (channel(), channel());
        let end = Arc::new(JobEnd::default());
        let slow = Slow { fake: f.fake.clone(), go, writes: Some(writes), end: end.clone(), tells: false };
        f.layer.set_document_worker(Box::new(slow), end);
        let export = f.press(LOG_EXPORT_ROW, args_of(LOG_EXPORT_ROW));
        f.layer.run_jobs();
        word.send(()).unwrap();
        begun.recv_timeout(GUARD).unwrap();
        if ended {
            f.layer.restart(Secret::fixed([7; 32]));
            f.layer.restart(Secret::fixed([7; 32]));
        }
        assert_eq!(f.fake.calls().owned, 1);
        drop(word);
        let limit = Instant::now() + GUARD;
        let failed = loop {
            f.layer.run_jobs();
            let receipt = f.layer.kernel_outcome(&Caller::Shell, &export.command, &export.request);
            if !matches!(receipt.status, Status::Running(_) | Status::UnknownOutcome) {
                break receipt;
            }
            assert!(Instant::now() < limit, "the job does not end (ended: {ended})");
            std::thread::sleep(Duration::from_millis(1));
        };
        assert_eq!(f.fake.calls().owned, 0, "ended: {ended}");
        assert_eq!(code_of(&failed), code::ENGINE_LOST, "ended: {ended}");
    }
}
/// K2 P3, P3-07: a layer that goes does not wait for a document job's thread.
#[test]
fn a_layer_goes_without_waiting_for_its_document_job() {
    for writing in [false, true] {
        let mut f = fixture(&[], true);
        let ((word, go), (writes, begun)) = (channel(), channel());
        let end = Arc::new(JobEnd::default());
        let slow = Slow { fake: f.fake.clone(), go, writes: Some(writes), end: end.clone(), tells: false };
        f.layer.set_document_worker(Box::new(slow), end);
        f.press(LOG_EXPORT_ROW, args_of(LOG_EXPORT_ROW));
        f.layer.run_jobs();
        if writing {
            word.send(()).unwrap();
            begun.recv_timeout(GUARD).unwrap();
        }
        beside_the_worker(&word, &format!("the layer waited for the thread (writing: {writing})"), || drop(f));
        let _ = (word.send(()), word.send(()));
    }
}

/// A recorder whose recordings do not read.
struct Unread;

impl Recorder for Unread {
    fn save_recording(&mut self, _recording: &Recording) -> Fate {
        unreachable!("it is not installed")
    }

    fn save_playback(&mut self, _name: &str, _state: &PlaybackState) -> Fate {
        unreachable!("it is not installed")
    }

    fn load(&mut self) -> Result<Recorded, Error> {
        Err(Error::new(code::COMMIT_FATE, "the recordings do not read"))
    }
}

/// K2 P3: a service that the host could not open refuses with the host's own reason, not as a row that is not built.
#[test]
fn a_service_that_did_not_open_refuses_with_its_own_reason() {
    let mut f = fixture(&[], false);
    let before = f.live();
    f.layer.refuse_documents(Error::new(code::PERSISTENCE_FORMAT, "the session's files do not open"));
    assert_eq!(f.layer.set_recorder(Box::new(Unread)).unwrap_err().code, code::COMMIT_FATE);
    for row in DOCUMENT_ROWS {
        assert_eq!(f.layer.availability(row).unwrap_err().code, code::PERSISTENCE_FORMAT, "{row}");
        let Status::Refused(error) = f.press(row, args_of(row)).status else { panic!("{row} is not refused") };
        assert_eq!((error.code, error.detail.as_str()), (code::PERSISTENCE_FORMAT, "the session's files do not open"));
    }
    let play = json::object([("recording", text("r"))]);
    assert_eq!(f.layer.availability("recording.play").unwrap_err().code, code::COMMIT_FATE);
    assert_eq!(code_of(&f.press("recording.play", play.clone())), code::COMMIT_FATE);
    // A stretch stands in the solve itself, so the mark of its start needs no such service.
    let start = json::object([("name", text("r"))]);
    assert!(matches!(f.press("recording.start", start).status, Status::Completed(_)));
    assert_eq!(f.live(), before);

    // The service that opens later takes the reason away.
    f.layer.set_documents(Box::new(f.fake.clone()));
    f.layer.set_recorder(Box::new(MemoryRecorder::new())).unwrap();
    assert_eq!(f.layer.availability(DOCUMENT_NEW_ROW), Ok(()));
    assert_eq!(code_of(&f.press("recording.play", play)), code::NAMED_OBJECT_INVALID, "no recording named `r`");
}
