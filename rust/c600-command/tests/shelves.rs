//! The box of a solve's files (ADR-D01.79; `docs/progress/1.0/adr-round/P7-H1.md`): what an opening, a Save As and
//! `file.box.set` keep of a file's shelf and its pin. The document service is a small one that knows which documents are
//! open and which files they have; the files themselves are the session's matter (`c600-session/tests/documents.rs`).

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};

use c600_command::documents::{Opened, BOX_ROW};
use c600_command::kept::{Boxed, Shelf};
use c600_command::{
    code, Caller, CheckedFile, CommandLayer, Direction, DocumentKind, Documents, Error, Fate, ImportPlan, LogFormat,
    MemoryStore, Receipt, Reserved, Secret, Shell, Status, Table, TransactionKind, DOCUMENT_CLOSE_ROW,
    DOCUMENT_NEW_ROW, DOCUMENT_OPEN_ROW, DOCUMENT_SAVE_AS_ROW, DOCUMENT_SAVE_ROW, SESSION_DOCUMENT,
};
use c600_kernel::json::{self, Value};
use c600_kernel::Kernel;

const SECRET: [u8; 32] = [7; 32];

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

/// The open documents by their ids, each with its kind and its file.
#[derive(Clone, Default)]
struct Desk(Arc<Mutex<BTreeMap<String, Opened>>>);

impl Desk {
    fn held(&self) -> MutexGuard<'_, BTreeMap<String, Opened>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn has(&self, id: &str, kind: DocumentKind, file: Option<&str>) {
        let of = Opened { document: id.to_owned(), kind, file: file.map(str::to_owned) };
        self.held().insert(id.to_owned(), of);
    }

    fn told(&self, id: &str) -> Result<Value, Error> {
        let open = self.held();
        let of = open.get(id).ok_or_else(|| Error::new(code::ARGUMENT_FORM, format!("no open document `{id}`")))?;
        let file = of.file.as_deref().map_or(Value::Null, text);
        Ok(json::object([("document", text(id)), ("kind", text(of.kind.name())), ("file", file)]))
    }
}

fn kind_of(file: &str) -> DocumentKind {
    match file.rsplit('.').next() {
        Some("6cs") => DocumentKind::Script,
        Some("6nb") => DocumentKind::Notebook,
        _ => DocumentKind::Log,
    }
}

fn absent<T>() -> Result<T, Error> {
    Err(Error::new(code::ROW_NOT_BUILT, "not of these tests"))
}

impl Documents for Desk {
    fn create(&mut self, kind: DocumentKind) -> Result<Value, Error> {
        let id = format!("untitled-{}", self.held().len() + 1);
        self.has(&id, kind, None);
        self.told(&id)
    }

    fn open(&mut self, file: &str) -> Result<Value, Error> {
        if file.contains("gone") {
            return Err(Error::new("PS1:input.file_absent", "it is not there"));
        }
        let held = self.held().iter().find(|(_, of)| of.file.as_deref() == Some(file)).map(|(id, _)| id.clone());
        let id = held.unwrap_or_else(|| {
            let taken = self.held().contains_key(file);
            let id = if taken { format!("{file} (2)") } else { file.to_owned() };
            self.has(&id, kind_of(file), Some(file));
            id
        });
        self.told(&id)
    }

    fn opened(&self) -> Vec<Opened> {
        self.held().values().cloned().collect()
    }

    fn save(&mut self, document: &str) -> Result<Value, Error> {
        self.told(document)
    }

    fn save_as(&mut self, document: &str, destination: &str) -> Result<Value, Error> {
        if destination.contains("full") {
            return Err(Error::new("PS1:io.write_failed", "no space is left"));
        }
        self.told(document)?;
        self.held().get_mut(document).expect("it was told").file = Some(destination.to_owned());
        self.told(document)
    }

    fn compile(&mut self, _document: &str) -> Result<Value, Error> {
        absent()
    }

    fn close(&mut self, document: &str, _discard: bool) -> Result<Value, Error> {
        let answer = self.told(document)?;
        self.held().remove(document);
        Ok(answer)
    }

    fn check(&mut self, _file: &str) -> Result<Value, Error> {
        absent()
    }

    fn reserve(&mut self, _format: LogFormat, _destination: &str) -> Result<Reserved, Error> {
        absent()
    }

    fn export_reserved(&mut self, _reserved: &Reserved) -> Result<Value, Error> {
        absent()
    }

    fn import_plan(&mut self, _checked: &CheckedFile) -> Result<ImportPlan, Error> {
        absent()
    }

    fn checkpoint(&mut self) -> Result<String, Error> {
        absent()
    }

    fn exit(&mut self) -> Result<Value, Error> {
        absent()
    }
}

struct Fixture {
    layer: CommandLayer,
    shell: Shell,
    desk: Desk,
}

impl Fixture {
    fn new() -> Fixture {
        let k = kernel();
        let (start, protected) = (k.solved(), k.protected_set(&[]).unwrap());
        let store = MemoryStore::default();
        let layer = CommandLayer::new(k, Table::h08(), Secret::fixed(SECRET), store, "s1", start, protected);
        Fixture::of(layer, Desk::default())
    }

    fn of(mut layer: CommandLayer, desk: Desk) -> Fixture {
        layer.set_documents(Box::new(desk.clone()));
        Fixture { layer, shell: Shell::new(Secret::fixed(SECRET), "shell"), desk }
    }

    /// The solve in another sitting, with no document open: `change` is what became of its journal meanwhile.
    fn again(&self, change: impl FnOnce(&mut MemoryStore)) -> Fixture {
        let mut store = self.layer.store().clone();
        change(&mut store);
        let mut f = Fixture::of(reopened(store), Desk::default());
        f.shell = Shell::new(Secret::fixed(SECRET), "later");
        f
    }

    fn press(&mut self, row: &str, args: Value) -> Receipt {
        self.shell.invoke(&mut self.layer, row, args).unwrap()
    }

    /// Presses `row`, which is carried out, and gives the document's answer.
    fn done(&mut self, row: &str, args: &[(&str, &str)]) -> Value {
        let args = args.iter().map(|(name, value)| ((*name).to_owned(), text(value))).collect();
        let receipt = self.press(row, Value::Object(args));
        let Status::Completed(completion) = &receipt.status else { panic!("{row}: {:?}", receipt.status) };
        let result = completion.result.as_ref().expect("a result");
        self.layer.document_result(&result.digest).cloned().unwrap_or(Value::Null)
    }

    fn open(&mut self, file: &str) -> Value {
        self.done(DOCUMENT_OPEN_ROW, &[("file", file)])
    }

    fn save_as(&mut self, document: &str, file: &str) -> Value {
        self.done(DOCUMENT_SAVE_AS_ROW, &[("document", document), ("destination", file)])
    }

    fn set(&mut self, document: &str, members: &str) -> Receipt {
        let Value::Object(mut args) = json::parse(members.as_bytes()).unwrap() else { panic!("{members}") };
        args.insert("document".to_owned(), text(document));
        self.press(BOX_ROW, Value::Object(args))
    }

    /// Sets what lies where, which is carried out as one action.
    fn sets(&mut self, document: &str, members: &str) {
        let before = self.actions();
        let receipt = self.set(document, members);
        assert!(matches!(receipt.status, Status::Completed(_)), "{document} {members}: {:?}", receipt.status);
        assert_eq!(self.actions(), before + 1, "{document} {members}");
    }

    /// Refuses `members` for `document` with `why` in its reason, and changes nothing.
    fn refuses(&mut self, document: &str, members: &str, code: &str, why: &str) {
        let before = (self.actions(), self.layer.revision().clone(), self.all());
        let receipt = self.set(document, members);
        let Status::Refused(error) = &receipt.status else { panic!("{document} {members}: {:?}", receipt.status) };
        assert!(error.code == code && error.detail.contains(why), "{document} {members}: {error:?}");
        assert_eq!((self.actions(), self.layer.revision().clone(), self.all()), before, "{document} {members}");
    }

    fn actions(&self) -> usize {
        self.layer.store().log.len()
    }

    /// Every file in the box, with its shelf and its pin.
    fn all(&self) -> Vec<(String, &'static str, bool)> {
        let word = |of: Boxed| (of.shelf.map_or("-", Shelf::name), of.pinned.unwrap_or_default());
        let all = self.layer.in_the_box().map(|(file, of)| (file.to_owned(), word(of)));
        all.map(|(file, (shelf, pinned))| (file, shelf, pinned)).collect()
    }

    fn has(&self, expected: &[(&str, &'static str, bool)]) {
        let expected: Vec<_> = expected.iter().map(|(file, shelf, pin)| ((*file).to_owned(), *shelf, *pin)).collect();
        assert_eq!(self.all(), expected);
    }
}

fn reopened(store: MemoryStore) -> CommandLayer {
    CommandLayer::open(kernel(), Table::h08(), Secret::fixed(SECRET), store).unwrap()
}

/// The act that opens a file of the solve, or that gives a document its file, puts the file into the box, on the shelf of
/// its kind. A document without a file has no place, and neither a second opening, a save nor a close is told to the solve.
#[test]
fn a_file_that_is_opened_or_saved_under_a_name_lies_in_the_box() {
    let mut f = Fixture::new();
    f.open("docs/a.6cs");
    f.open("docs/b.6nb");
    f.open("docs/c.c600log");
    let four = [("docs/a.6cs", "tools", false), ("docs/b.6nb", "notes", false), ("docs/c.c600log", "results", false)];
    f.has(&four);
    assert_eq!(f.actions(), 3);

    let id = f.done(DOCUMENT_NEW_ROW, &[("kind", "script")]);
    let id = id.get("document").and_then(Value::as_str).unwrap().to_owned();
    f.open("docs/a.6cs");
    f.done(DOCUMENT_SAVE_ROW, &[("document", "docs/a.6cs")]);
    f.done(DOCUMENT_CLOSE_ROW, &[("document", "docs/b.6nb")]);
    assert_eq!(f.actions(), 3, "nothing of this is a change of the box");
    f.has(&four);

    f.save_as(&id, "docs/d.6cs");
    let all = [four[0], four[1], four[2], ("docs/d.6cs", "tools", false)];
    f.has(&all);
    f.save_as(&id, "docs/d.6cs");
    assert_eq!(f.actions(), 4);

    // What cannot be opened or saved is not in the box.
    let gone = f.press(DOCUMENT_OPEN_ROW, json::object([("file", text("docs/gone.6cs"))]));
    let full = json::object([("document", text(&id)), ("destination", text("docs/full.6cs"))]);
    let full = f.press(DOCUMENT_SAVE_AS_ROW, full);
    assert!(matches!((gone.status, full.status), (Status::Refused(_), Status::Refused(_))));
    f.has(&all);

    // Each is an action of the solver's own, under the row of the box and in no history.
    for t in &f.layer.store().log {
        assert_eq!((t.kind, &*t.row, &t.caller), (TransactionKind::Workspace, BOX_ROW, &Caller::Shell), "{t:?}");
        assert!(t.command.ends_with("#box"), "{}", t.command);
    }
    for way in [Direction::Undo, Direction::Redo] {
        assert_eq!((f.layer.undo_hint(way), f.layer.desk_hint(way)), (None, None));
    }
    let later = f.again(|_| {});
    assert_eq!(later.layer.recovery(), None);
    assert_eq!(later.all(), f.all(), "a closed file is still in the box in the next sitting");
}

/// The live session has a file like any other once it was saved as a document.
#[test]
fn the_live_session_has_a_place_once_it_has_a_file() {
    let mut f = Fixture::new();
    f.desk.has(SESSION_DOCUMENT, DocumentKind::Log, None);
    f.refuses(SESSION_DOCUMENT, r#"{"pinned": true}"#, code::ARGUMENT_FORM, "Save it first");
    f.save_as(SESSION_DOCUMENT, "docs/solve.c600log");
    f.sets(SESSION_DOCUMENT, r#"{"shelf": "trials"}"#);
    f.has(&[("docs/solve.c600log", "trials", false)]);
}

/// The solver moves a file to another shelf and pins it, by the file's name whether it is open or closed, or by the
/// document's id. What is left out stays as it is.
#[test]
fn a_shelf_and_a_pin_are_set_one_by_one() {
    let mut f = Fixture::new();
    f.open("docs/a.6cs");
    f.sets("docs/a.6cs", r#"{"shelf": "trials"}"#);
    f.has(&[("docs/a.6cs", "trials", false)]);
    f.sets("docs/a.6cs", r#"{"pinned": true}"#);
    f.has(&[("docs/a.6cs", "trials", true)]);
    f.done(DOCUMENT_CLOSE_ROW, &[("document", "docs/a.6cs")]);
    for (shelf, _) in [("notes", 0), ("tools", 0), ("results", 0), ("trials", 0), ("pictures", 0)] {
        f.sets("docs/a.6cs", &format!(r#"{{"shelf": "{shelf}"}}"#));
        f.has(&[("docs/a.6cs", shelf, true)]);
    }
    f.sets("docs/a.6cs", r#"{"shelf": "notes", "pinned": false}"#);
    f.has(&[("docs/a.6cs", "notes", false)]);

    // A document that is open without a record, as after a sitting in which none could be written.
    let mut later = f.again(|store| store.log.clear());
    later.has(&[]);
    later.desk.has("one", DocumentKind::Notebook, Some("docs/n.6nb"));
    later.sets("one", r#"{"pinned": true}"#);
    later.has(&[("docs/n.6nb", "notes", true)]);
}

/// A document's id is the name that its file had when it was opened. After a Save As that name is the other file's, which
/// lies closed in the box: a name means the file that has it, and an id only what no file is called.
#[test]
fn a_name_means_the_file_that_has_it() {
    let mut f = Fixture::new();
    f.open("docs/a.6cs");
    f.save_as("docs/a.6cs", "docs/b.6cs");
    f.sets("docs/a.6cs", r#"{"shelf": "trials"}"#);
    f.has(&[("docs/a.6cs", "trials", false), ("docs/b.6cs", "tools", false)]);
    f.sets("docs/a.6cs", r#"{"shelf": ""}"#);
    f.sets("docs/a.6cs", r#"{"shelf": "results"}"#);
    f.has(&[("docs/b.6cs", "results", false)]);
}

/// Refused, with nothing changed: a shelf that is none, a member of another kind or null, a call that changes nothing, a pin
/// for what leaves the box, a document without a file, and a name that is neither open nor in the box.
#[test]
fn what_cannot_be_set_is_refused_and_changes_nothing() {
    let mut f = Fixture::new();
    f.open("docs/a.6cs");
    for (members, why) in [
        (r#"{"shelf": "rings"}"#, "`shelf`"),
        (r#"{"shelf": "Tools"}"#, "`shelf`"),
        (r#"{"shelf": null}"#, "shelf"),
        (r#"{"shelf": 1}"#, "shelf"),
        (r#"{"pinned": null}"#, "pinned"),
        (r#"{"pinned": "yes"}"#, "pinned"),
        ("{}", "`shelf`"),
        (r#"{"pinned": true, "shelf": ""}"#, "pin"),
    ] {
        f.refuses("docs/a.6cs", members, code::ARGUMENT_FORM, why);
    }
    let id = f.done(DOCUMENT_NEW_ROW, &[("kind", "notebook")]);
    let id = id.get("document").and_then(Value::as_str).unwrap().to_owned();
    for members in [r#"{"shelf": "notes"}"#, r#"{"shelf": ""}"#, r#"{"pinned": true}"#] {
        f.refuses(&id, members, code::ARGUMENT_FORM, "Save it first");
        f.refuses("docs/none.6cs", members, code::ARGUMENT_FORM, "`docs/none.6cs`");
    }
    let without = json::object([("shelf", text("notes"))]);
    assert_eq!(f.press(BOX_ROW, without).status.code(), Some(code::ARGUMENT_FORM));
    f.has(&[("docs/a.6cs", "tools", false)]);
}

/// An empty shelf takes the file out of the box, open or closed. Only the solver's next opening of it brings it back, and it
/// comes back as a file that was never there.
#[test]
fn an_empty_shelf_takes_a_file_out() {
    let mut f = Fixture::new();
    f.open("docs/a.6cs");
    f.sets("docs/a.6cs", r#"{"shelf": "trials", "pinned": true}"#);
    f.sets("docs/a.6cs", r#"{"shelf": ""}"#);
    f.has(&[]);
    f.refuses("docs/a.6cs", r#"{"shelf": ""}"#, code::ARGUMENT_FORM, "not in the box");
    f.done(DOCUMENT_SAVE_ROW, &[("document", "docs/a.6cs")]);
    f.has(&[]);
    assert_eq!(f.again(|_| {}).all(), []);
    f.open("docs/a.6cs");
    f.has(&[("docs/a.6cs", "tools", false)]);
    f.done(DOCUMENT_CLOSE_ROW, &[("document", "docs/a.6cs")]);
    f.sets("docs/a.6cs", r#"{"pinned": false, "shelf": ""}"#);
    f.has(&[]);
    f.refuses("docs/a.6cs", r#"{"shelf": ""}"#, code::ARGUMENT_FORM, "`docs/a.6cs`");
    let later = f.again(|_| {});
    assert_eq!((later.layer.recovery(), later.all()), (None, vec![]));
}

/// Save As takes shelf and pin along to the new name, in one action. The old file stays in the box where it was, and is a tab
/// no longer, since its document has gone on.
#[test]
fn save_as_takes_shelf_and_pin_along() {
    let mut f = Fixture::new();
    f.open("docs/a.6nb");
    f.sets("docs/a.6nb", r#"{"shelf": "trials", "pinned": true}"#);
    let before = f.actions();
    f.save_as("docs/a.6nb", "docs/b.6nb");
    f.has(&[("docs/a.6nb", "trials", false), ("docs/b.6nb", "trials", true)]);
    assert_eq!(f.actions(), before + 1);

    // Over a file that has its own place, the document's own goes first.
    f.sets("docs/a.6nb", r#"{"shelf": "results"}"#);
    f.save_as("docs/a.6nb", "docs/a.6nb");
    f.has(&[("docs/a.6nb", "trials", true), ("docs/b.6nb", "trials", false)]);

    // A document that was taken out of the box has no place to take along.
    f.sets("docs/a.6nb", r#"{"shelf": ""}"#);
    f.save_as("docs/a.6nb", "docs/b.6nb");
    f.has(&[("docs/b.6nb", "trials", false)]);
    f.sets("docs/b.6nb", r#"{"shelf": ""}"#);
    f.save_as("docs/a.6nb", "docs/c.6nb");
    f.has(&[("docs/c.6nb", "notes", false)]);

    // A Save As that did not come about changes nothing.
    let (all, before) = (f.all(), f.actions());
    let full = json::object([("document", text("docs/a.6nb")), ("destination", text("docs/full.6nb"))]);
    assert!(matches!(f.press(DOCUMENT_SAVE_AS_ROW, full).status, Status::Refused(_)));
    assert_eq!((f.all(), f.actions()), (all, before));
    let later = f.again(|_| {});
    assert_eq!((later.layer.recovery(), later.all()), (None, f.all()));
}

/// In read-only recovery nothing of the solve is written: the box stays as it is, and the row says why. A file is opened
/// there and saved under another name all the same.
#[test]
fn in_recovery_a_file_is_saved_and_the_box_is_not_written() {
    let mut f = Fixture::new();
    f.open("docs/a.6cs");
    f.open("docs/b.6cs");
    let mut f = f.again(|store| store.log[1].order = 7);
    assert!(f.layer.recovery().is_some());
    let (all, before) = (f.all(), f.actions());
    let answer = f.open("docs/c.6cs");
    assert_eq!(answer.get("box"), None, "a sitting in recovery says so itself");
    f.save_as("docs/c.6cs", "docs/d.6cs");
    assert!(f.desk.opened().iter().any(|of| of.file.as_deref() == Some("docs/d.6cs")));
    for members in [r#"{"shelf": "notes"}"#, r#"{"shelf": ""}"#, r#"{"pinned": true}"#] {
        f.refuses("docs/a.6cs", members, code::READ_ONLY_RECOVERY, "");
    }
    assert_eq!((f.all(), f.actions()), (all, before));
}

/// A record that cannot be written costs the file its place in the box and nothing else: the file is open, or saved, and the
/// answer says what is missing.
#[test]
fn a_file_is_saved_also_when_the_box_cannot_be_written() {
    let mut f = Fixture::new();
    f.layer.store_mut().inject.push_back(Fate::RolledBack(Error::new(code::COMMIT_FATE, "no space is left")));
    let answer = f.open("docs/a.6cs");
    let why = answer.get("box").expect("the answer says so");
    assert_eq!(why.get("code"), Some(&text(code::COMMIT_FATE)));
    assert_eq!(why.get("message"), Some(&text("no space is left")));
    assert_eq!((f.layer.recovery(), f.all()), (None, vec![]));
    let answer = f.open("docs/a.6cs");
    assert_eq!(answer.get("box"), None);
    f.has(&[("docs/a.6cs", "tools", false)]);

    // Whether it was written is not known: from here on the sitting only reads, and the file is saved.
    f.layer.store_mut().inject.push_back(Fate::Unknown);
    let answer = f.save_as("docs/a.6cs", "docs/b.6cs");
    assert_eq!(answer.get("box").and_then(|why| why.get("code")), Some(&text(code::COMMIT_FATE)));
    assert_eq!(answer.get("file"), Some(&text("docs/b.6cs")));
    assert!(f.layer.recovery().is_some());
}

/// The box is no step of the solve: the shelves stay when a turn is taken back, and a turn can be taken back when a file was
/// opened after it.
#[test]
fn no_step_of_a_history_touches_the_box() {
    let mut f = Fixture::new();
    let keep = json::object([("payload", text("p")), ("provenance", text("block")), ("record", text("one"))]);
    struct Reader;
    impl c600_command::Provenance for Reader {
        fn check(&self, _block: &[u8]) -> Result<(), Error> {
            Ok(())
        }
        fn admit(&self, _block: &[u8]) -> Result<(), Error> {
            Ok(())
        }
    }
    f.layer.set_provenance(Box::new(Reader));
    assert!(matches!(f.press("workspace.set", keep).status, Status::Completed(_)));
    let target = f.layer.desk_hint(Direction::Undo).expect("a step of the desk").target;
    f.open("docs/a.6cs");
    f.sets("docs/a.6cs", r#"{"pinned": true}"#);
    let hint = f.layer.desk_hint(Direction::Undo).expect("it is still there");
    assert_eq!(hint.target, target);
    for (row, way) in [("desk.undo", Direction::Undo), ("desk.redo", Direction::Redo)] {
        let hint = f.layer.desk_hint(way).unwrap();
        let receipt = f.press(row, json::object([("hint", hint.to_json())]));
        assert!(matches!(receipt.status, Status::Committed(_)), "{row}: {:?}", receipt.status);
        f.has(&[("docs/a.6cs", "tools", true)]);
    }
    assert_eq!(f.again(|_| {}).layer.recovery(), None);
}

/// A journal with a write of the box that no press of the solver makes is not replayed.
#[test]
fn a_forged_write_of_the_box_is_not_replayed() {
    let mut f = Fixture::new();
    f.open("docs/a.6cs");
    f.sets("docs/a.6cs", r#"{"pinned": true}"#);
    f.save_as("docs/a.6cs", "docs/b.6cs");
    f.sets("docs/a.6cs", r#"{"shelf": ""}"#);
    assert_eq!(f.again(|_| {}).layer.recovery(), None);
    type Change = fn(&mut MemoryStore);
    let forged: [(&str, Change); 10] = [
        ("a run's", |s| s.log[1].caller = Caller::Runtime { run: "r".into() }),
        ("another payload", |s| s.log[1].records[0].value.as_mut().unwrap().payload = text("tools")),
        ("another shelf than its text says", |s| {
            let value = s.log[1].records[0].value.as_mut().unwrap();
            value.payload = json::parse(br#"{"pinned": true, "shelf": "notes"}"#).unwrap();
        }),
        ("another text", |s| s.log[1].records[0].value.as_mut().unwrap().provenance = "block".into()),
        ("another record", |s| s.log[1].records[0].name = "goal/1".into()),
        ("no file", |s| s.log[1].records[0].name = "box/".into()),
        ("another result", |s| s.log[1].result = Some("0".repeat(64))),
        ("nothing written", |s| s.log[1].records.clear()),
        ("a file twice", |s| {
            let first = s.log[2].records[0].clone();
            s.log[2].records[1] = first;
        }),
        ("what is not there taken away", |s| s.log[3].records[0].name = "box/docs/z.6cs".into()),
    ];
    for (what, change) in forged {
        assert!(f.again(change).layer.recovery().is_some(), "{what}");
    }
}
