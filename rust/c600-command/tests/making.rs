//! P6-H, part 2: `macro.socket.set` keeps the places where a macro is joined to others. Each case that must never happen is
//! a test of its own.
//!
//! Source fixtures, the full kernel, the exact model and the pinned I_a menu; no Windows evidence.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::{Arc, Mutex, OnceLock};

use c600_command::layer::sockets::{Socket, SET};
use c600_command::macros::macro_record;
use c600_command::{
    code, Caller, CommandLayer, Completion, CompletionKind, Direction, Error, Invocation, MemoryStore, Provenance,
    Receipt, RecordRead, RecordValue, Secret, Shell, Status, Table, Transaction, TransactionKind, MACRO_SAVE_ROW,
    RECORD_ROW,
};
use c600_digest::sha256;
use c600_jumble::twist::Menu;
use c600_jumble::Context;
use c600_kernel::json::{self, Value};
use c600_kernel::Kernel;
use c600_run::boundary::{admit_preview, Pins, Store as Kept};
use c600_run::provenance::{self, Json, Pin};

const ADD: &str = "macro.add";
const SECRET: [u8; 32] = [7; 32];

fn model() -> &'static (Arc<Kernel>, Arc<Context>, Value) {
    static MODEL: OnceLock<(Arc<Kernel>, Arc<Context>, Value)> = OnceLock::new();
    MODEL.get_or_init(|| {
        let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let assets = repo.join("assets");
        let bytes = std::fs::read(repo.join("research/jumbling/fixtures/wj-I_a.json")).unwrap();
        let menu = json::parse(&bytes).unwrap().get("menu").unwrap().clone();
        (Arc::new(Kernel::load(&assets).unwrap()), Arc::new(Context::load(&assets).unwrap()), menu)
    })
}

fn menu() -> Menu {
    Menu::from_record(&model().1, &model().2).unwrap()
}

// ----- the host's adapter -----

fn contract() -> Pin {
    Pin::of("fixture-1", b"p6-h fixture capability contract 1\n")
}

fn block_text(block: &Json) -> String {
    String::from_utf8(provenance::canonical(block)).unwrap()
}

/// The host's block of a word the solver composed of the words whose blocks are `parts`.
fn manual(parts: &[&str]) -> String {
    let mut block = provenance::manual(&contract());
    if let Json::Object(fields) = &mut block {
        let refs = parts.iter().map(|part| provenance::digest_ref("content", &sha256(part.as_bytes()))).collect();
        fields.insert("parts".into(), Json::List(refs));
    }
    block_text(&block)
}

#[derive(Clone, Default)]
struct Reader(Arc<Mutex<Kept>>);

impl Provenance for Reader {
    fn check(&self, block: &[u8]) -> Result<(), Error> {
        provenance::read(block).map(|_| ()).map_err(|code| Error::new(code, "the block does not read"))
    }

    fn admit(&self, block: &[u8]) -> Result<(), Error> {
        self.admit_kept(block, &BTreeMap::new())
    }

    fn admit_kept(&self, block: &[u8], kept: &BTreeMap<String, String>) -> Result<(), Error> {
        let mut store = Kept::default();
        store.blocks.clone_from(&self.0.lock().unwrap().blocks);
        for part in kept.values() {
            store.keep(part.as_bytes());
        }
        admit_preview(block, &store, &Pins { contracts: vec![contract()], checkers: Vec::new() })
            .map_err(|refusal| Error::new(refusal.code, refusal.detail))
    }

    fn parts(&self, block: &[u8]) -> Vec<String> {
        let kept = self.0.lock().unwrap();
        let digests = provenance::read(block).map(|read| provenance::field::parts(&read)).unwrap_or_default();
        digests.iter().filter_map(|d| String::from_utf8(kept.blocks.get(d)?.clone()).ok()).collect()
    }

    fn assemble(&self, target: &str, source: Option<&str>, parts: &[String]) -> Result<String, Error> {
        assert_eq!((target, source), ("draft", None));
        let mut kept = self.0.lock().unwrap();
        for part in parts {
            kept.keep(part.as_bytes());
        }
        Ok(manual(&parts.iter().map(String::as_str).collect::<Vec<_>>()))
    }
}

// ----- arguments -----

fn text(s: &str) -> Value {
    Value::String(s.into())
}

fn list(values: impl IntoIterator<Item = Value>) -> Value {
    Value::Array(values.into_iter().collect())
}

fn letters(moves: &[i64]) -> Value {
    list(moves.iter().copied().map(Value::Int))
}

fn recipe(moves: &[i64]) -> Value {
    json::object([("recipe", list([json::object([("kind", text("word")), ("moves", letters(moves))])]))])
}

/// A `MacroRevisionRef`.
fn revision(name: &str, version: i64) -> Value {
    json::object([("record", text(&macro_record(name))), ("version", Value::Int(version))])
}

fn save(name: &str, word: Value) -> Value {
    json::object([("confirm", Value::Bool(true)), ("name", text(name)), ("word", word)])
}

fn sockets(of: Value, sockets: &str) -> Value {
    json::object([("macro", of), ("sockets", json::parse(sockets.as_bytes()).unwrap())])
}

// ----- the session -----

struct Fixture {
    layer: CommandLayer,
    shell: Shell,
}

fn fixture() -> Fixture {
    let kernel = model().0.clone();
    let (start, protected) = (kernel.solved(), kernel.protected_set(&[]).unwrap());
    let (table, store) = (Table::h08().with_drafts(), MemoryStore::default());
    let mut layer = CommandLayer::new(kernel, table, Secret::fixed(SECRET), store, "solve", start, protected);
    layer.pin_menu(model().1.clone(), menu()).unwrap();
    layer.set_provenance(Box::new(Reader::default()));
    Fixture { layer, shell: Shell::new(Secret::fixed(SECRET), "shell") }
}

fn open(store: MemoryStore) -> CommandLayer {
    let (table, secret) = (Table::h08().with_drafts(), Secret::fixed(SECRET));
    CommandLayer::open_with_menu(model().0.clone(), table, secret, store, model().1.clone(), menu()).unwrap()
}

impl Fixture {
    fn call(&mut self, row: &str, args: Value) -> Receipt {
        self.shell.invoke(&mut self.layer, row, args).unwrap()
    }

    /// One durable action of the workspace, and neither a turn, a preview nor a selection: the revision names the state.
    fn write(&mut self, row: &str, args: Value) {
        let mut expected = self.layer.revision().clone();
        expected.workspace += 1;
        let log = self.layer.store().log.len();
        let answer = self.call(row, args);
        assert!(
            matches!(answer.status, Status::Completed(Completion { kind: CompletionKind::Workspace, .. })),
            "{row}: {:?}",
            answer.status
        );
        assert_eq!((self.layer.revision(), self.layer.store().log.len()), (&expected, log + 1));
        assert!(self.layer.preview().is_none() && self.layer.selected_macro().is_none());
    }

    /// Refused beforehand and at the press with the same code, and nothing is written.
    fn refused(&mut self, row: &str, args: Value, expected: &str) -> Error {
        assert_eq!(self.layer.availability_for(row, &args).unwrap_err().code, expected, "{row} {args:?}");
        self.refused_at_the_press(row, args, expected)
    }

    fn refused_at_the_press(&mut self, row: &str, args: Value, expected: &str) -> Error {
        let before = (self.layer.revision().clone(), self.layer.records().clone(), self.layer.store().log.len());
        let answer = self.call(row, args);
        assert_eq!(answer.status.code(), Some(expected), "{row}: {:?}", answer.status);
        assert_eq!((self.layer.revision(), self.layer.records()), (&before.0, &before.1));
        assert_eq!(self.layer.store().log.len(), before.2);
        let (Status::Refused(error) | Status::Failed(error)) = answer.status else { unreachable!() };
        error
    }

    fn step(&mut self, direction: Direction) {
        let hint = self.layer.desk_hint(direction).unwrap();
        let row = if direction == Direction::Undo { "desk.undo" } else { "desk.redo" };
        let answer = self.call(row, json::object([("hint", hint.to_json())]));
        assert_eq!(answer.status.code(), None, "{row}: {:?}", answer.status);
    }

    /// The letters of Prepare, Core and Cleanup.
    fn draft(&self) -> [Vec<i64>; 3] {
        self.layer.current_draft().unwrap()
    }

    fn pin(&self, name: &str) -> RecordRead {
        RecordRead::of(name, self.layer.records().get(name))
    }

    /// The session as the next start of the host finds it: everything is recomputed from the journal.
    fn reopens(&self) -> CommandLayer {
        let layer = open(self.layer.store().clone());
        assert_eq!(layer.recovery(), None);
        assert_eq!(layer.records(), self.layer.records());
        layer
    }

    /// Opens the journal with its last action changed by `change`, which no session wrote. It must stop there.
    fn forged(&self, change: impl FnOnce(&mut Transaction)) -> Error {
        let mut store = self.layer.store().clone();
        change(store.log.last_mut().unwrap());
        open(store).recovery().expect("a forged action is not admitted").clone()
    }
}

/// `value` with `change` made to the fields of its payload.
fn changed(value: &RecordValue, change: impl FnOnce(&mut BTreeMap<String, Value>)) -> RecordValue {
    let Value::Object(mut fields) = value.payload.clone() else { unreachable!() };
    change(&mut fields);
    RecordValue { payload: Value::Object(fields), provenance: value.provenance.clone() }
}

fn only_record(t: &mut Transaction) -> &mut RecordValue {
    t.record.as_mut().and_then(|write| write.value.as_mut()).expect("one record")
}

// ----- the sockets of a macro -----

const SOCKETS: &str = r#"[
    {"slot": "target"}, {"slot": "value", "name": "times", "type": "Nat"}, {"slot": "buffer_b"}, {"slot": "buffer_a"},
    {"slot": "target_frame"}, {"slot": "value", "name": "Lead_in2", "type": "Word"}
]"#;

/// The sockets stand beside the macro, in the solver's order: neither its version nor its content changes, so nothing that
/// holds the macro is stale. They are one step of the desk's history, stay with the name when the macro is saved again, and
/// are there after a reopen. An empty list takes them away.
#[test]
fn the_sockets_stand_beside_the_macro() {
    let mut f = fixture();
    f.write(MACRO_SAVE_ROW, save("m", recipe(&[1, 3])));
    f.write(ADD, json::object([("macro", revision("m", 1)), ("phase", text("Core"))]));
    let (pin, draft) = (f.pin("macro/m"), f.draft());
    assert_eq!(f.layer.macro_sockets("macro/m"), []);
    f.write(SET, sockets(revision("m", 1), SOCKETS));
    let value = |name: &str, ty| Socket::Value { name: name.into(), ty };
    let set = [
        Socket::Role("target"),
        value("times", "Nat"),
        Socket::Role("buffer_b"),
        Socket::Role("buffer_a"),
        Socket::Role("target_frame"),
        value("Lead_in2", "Word"),
    ];
    assert_eq!(f.layer.macro_sockets("macro/m"), set);
    assert_eq!((f.pin("macro/m"), f.draft()), (pin, draft), "the macro and the draft are as they were");
    assert_eq!(f.reopens().macro_sockets("macro/m"), set);

    f.step(Direction::Undo);
    assert_eq!(f.layer.macro_sockets("macro/m"), []);
    f.step(Direction::Redo);
    assert_eq!(f.layer.macro_sockets("macro/m"), set);
    f.write(MACRO_SAVE_ROW, save("m", recipe(&[5])));
    assert_eq!(f.layer.macro_sockets("macro/m"), set);
    f.write(SET, sockets(revision("m", 2), "[]"));
    assert_eq!(f.layer.macro_sockets("macro/m"), []);
    f.reopens();
}

/// Never: what the solver plugged in, or a check of it, stands in the list and passes for an earlier check later. A socket
/// has its slot, and a value its name and its type, and nothing else. A name stands for one socket.
#[test]
fn a_socket_says_where_and_never_what() {
    let mut f = fixture();
    f.write(MACRO_SAVE_ROW, save("m", recipe(&[1, 3])));
    let word = |name: &str, ty: &str| format!(r#"[{{"slot": "value", "name": "{name}", "type": "{ty}"}}]"#);
    let long = "n".repeat(65);
    let many: Vec<String> = (0..17).map(|n| format!(r#"{{"slot": "value", "name": "n{n}", "type": "Nat"}}"#)).collect();
    for wrong in [
        "{}".into(),
        r#"["target"]"#.into(),
        r#"[{"slot": "elsewhere"}]"#.into(),
        r#"[{"slot": "target", "piece": 7}]"#.into(),
        r#"[{"slot": "target", "checked": true}]"#.into(),
        r#"[{"slot": "value", "name": "n", "type": "Nat", "value": 3}]"#.into(),
        r#"[{"slot": "value", "name": "n"}]"#.into(),
        r#"[{"slot": "target"}, {"slot": "target"}]"#.into(),
        r#"[{"slot": "value", "name": "n", "type": "Nat"}, {"slot": "value", "name": "n", "type": "Int"}]"#.into(),
        word("target", "Nat"),
        word("", "Nat"),
        word("2n", "Nat"),
        word("a b", "Nat"),
        word("n", "Preview"),
        word(&long, "Nat"),
        format!("[{}]", many.join(", ")),
    ] {
        f.refused(SET, sockets(revision("m", 1), &wrong), code::ARGUMENT_FORM);
    }
    f.write(SET, sockets(revision("m", 1), &word(&long[..64], "Nat")));
    f.write(SET, sockets(revision("m", 1), &format!("[{}]", many[..16].join(", "))));
    f.refused(SET, sockets(revision("m", 2), "[]"), code::REVISION_CHANGED);
    f.refused(SET, sockets(revision("n", 1), "[]"), code::NAMED_OBJECT_INVALID);
    let args = [("payload", letters(&[1])), ("provenance", text("own")), ("record", text("macro-socket/m"))];
    f.refused_at_the_press(RECORD_ROW, json::object(args), code::ARGUMENT_FORM);
}

/// Never: a journal gives a macro sockets that the solver did not set. What another row wrote under the name before this one
/// was built is kept, and is no list of sockets.
#[test]
fn a_forged_list_of_sockets_is_not_admitted() {
    let mut f = fixture();
    f.write(MACRO_SAVE_ROW, save("m", recipe(&[1, 3])));
    f.write(SET, sockets(revision("m", 1), SOCKETS));
    let other = |t: &mut Transaction| t.record.as_mut().unwrap().name = "macro-socket/n".into();
    let row = |t: &mut Transaction| t.row = RECORD_ROW.into();
    let kind = |t: &mut Transaction| {
        t.kind = TransactionKind::Workspace;
        t.records = t.record.take().into_iter().collect();
        (t.job, t.result) = (Some(9), Some("0".repeat(64)));
    };
    let content = |t: &mut Transaction| {
        let value = only_record(t);
        *value = changed(value, |fields| _ = fields.insert("sockets".into(), list([])));
    };
    let changes: [(&str, &dyn Fn(&mut Transaction)); 5] = [
        ("of a macro that is not there", &other),
        ("by another row", &row),
        ("by a job", &kind),
        ("of another content", &content),
        ("confirmed", &|t| t.confirm = true),
    ];
    for (what, change) in changes {
        assert!(f.forged(|t| change(t)).detail.contains("macro"), "{what}");
    }
    let mut store = f.layer.store().clone();
    let last = store.log.last_mut().unwrap();
    last.row = RECORD_ROW.into();
    only_record(last).provenance = "from before".into();
    let old = open(store);
    assert_eq!(old.recovery(), None);
    assert!(old.record("macro-socket/m").is_some() && old.macro_sockets("macro/m").is_empty());
}

/// Never: a program sets the sockets of a macro. The solver may, in either mode of the puzzle.
#[test]
fn only_the_solver_sets_sockets() {
    let mut f = fixture();
    f.write(MACRO_SAVE_ROW, save("m", recipe(&[1, 3])));
    let args = sockets(revision("m", 1), SOCKETS);
    let overlay = c600_command::Overlay { module: "tools/m".into(), entry: "run".into() };
    f.layer.register_overlay("tool.m.run", c600_command::Kind::Query, &[], overlay).unwrap();
    f.call("tool.m.run", json::object([]));
    let run = Caller::Runtime { run: f.layer.take_program_job().expect("the job").run() };
    let epoch = f.layer.revision().epoch;
    let press =
        Invocation { command: "run".into(), row: SET.into(), args: args.clone(), token: None, epoch, budget: None };
    assert_eq!(f.layer.invoke(&run, press).status.code(), Some(code::NOT_GRANTED));
    let revision_now = f.layer.revision().to_json();
    let on = f.call(c600_command::JUMBLE_ON_ROW, json::object([("revision", revision_now)]));
    assert!(matches!(on.status, Status::Committed(_)), "{:?}", on.status);
    f.write(SET, args);
}
