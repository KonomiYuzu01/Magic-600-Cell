//! P6-H, part 2: the rows that make something of saved macros. `macro.socket.set` keeps the places where a macro is joined
//! to others, `macro.compose` makes the draft of several words, and `macro.variant.create` saves a macro that is another
//! one undone, turned or brought to a reference. Each case that must never happen is a test of its own.
//!
//! Source fixtures, the full kernel, the exact model and the pinned I_a menu; no Windows evidence.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::{Arc, Mutex, OnceLock};

use c600_command::layer::compose::{COMPOSE, OPERANDS};
use c600_command::layer::sockets::{Socket, SET};
use c600_command::layer::variants::CREATE;
use c600_command::macros::{literal_digest, macro_record, Alphabet, Macro};
use c600_command::{
    code, solving, Budget, Caller, CommandLayer, Completion, CompletionKind, Direction, Error, HeadlessFrames,
    Invocation, MemoryStore, Provenance, Receipt, RecordRead, RecordValue, Secret, Shell, Status, Table, Transaction,
    TransactionKind, MACRO_SAVE_ROW, RECORD_ROW,
};
use c600_digest::sha256;
use c600_jumble::twist::Menu;
use c600_jumble::{levels, rigid, Context};
use c600_kernel::json::{self, Value};
use c600_kernel::request::{menu_request, Binding, MenuPin, Operation};
use c600_kernel::Kernel;
use c600_run::boundary::{admit_preview, Pins, Store as Kept};
use c600_run::provenance::{self, Author, Json, Pin, Producer, Profile};

const ADD: &str = "macro.add";
const EDIT: &str = "operation.phase.edit";
const PHASES: [&str; 3] = ["solving/draft/cleanup", "solving/draft/core", "solving/draft/prepare"];
const MENU_SET: &str = "fddc8532b9184bd1b413c1032b5a7a305dd9fd1f10385d87ba6ec4fd06eb958c";
const MENU_ORDER: &str = "5a0429d2946fbf58b495d8f300e24a3fa164b1d9518ce4a5c3f4ef0a40625c3c";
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

/// The block of a word that a program of `author` made.
fn program(author: Author) -> String {
    let producer = Producer {
        contract: contract(),
        checker: None,
        author,
        module: sha256(b"a module"),
        entry: "run".into(),
        profile: Profile::Solving,
    };
    block_text(&provenance::program(&producer, false, &[]))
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

fn typed(moves: &[i64]) -> Value {
    let turns: Vec<String> = moves.iter().map(|turn| format!("{turn:+}")).collect();
    json::object([("text", text(&format!("word[{}]", turns.join(", "))))])
}

fn stored(record: &str) -> Value {
    json::object([("record", text(record))])
}

/// A turn of the puzzle by the solver's hand, for the Core.
fn turn(index: u64) -> Value {
    let item = Binding {
        request: menu_request(MENU_SET, MENU_ORDER, index),
        cap: 17,
        operation: Operation::MenuDirect,
        menu: Some(MenuPin { set: MENU_SET.into(), order: MENU_ORDER.into() }),
    };
    let Value::Object(mut rotation) = item.to_json() else { unreachable!() };
    let cap = rotation.remove("cap").unwrap();
    json::object([("cap", cap), ("phase", text("Core")), ("rotation", Value::Object(rotation))])
}

/// A `MacroRevisionRef`.
fn revision(name: &str, version: i64) -> Value {
    json::object([("record", text(&macro_record(name))), ("version", Value::Int(version))])
}

fn save(name: &str, word: Value) -> Value {
    json::object([("confirm", Value::Bool(true)), ("name", text(name)), ("word", word)])
}

fn compose(how: &str, operands: impl IntoIterator<Item = Value>) -> Value {
    json::object([("composition", text(how)), ("operands", list(operands))])
}

fn variant(of: Value, transform: Value) -> Value {
    json::object([("macro", of), ("transform", transform)])
}

fn rotation(n: i64) -> Value {
    json::object([("rotation", Value::Int(n))])
}

fn reference(word: Value) -> Value {
    json::object([("reference", word)])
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

    /// Previews the draft and commits it; its letters.
    fn executed(&mut self) -> Vec<i64> {
        let draft = json::object([("draft", solving::draft_ref())]);
        let Status::Running(id) = self.call("operation.preview", draft).status else { panic!("no preview") };
        self.layer.run_jobs();
        let word = self.layer.preview().unwrap().resolved.as_ref().unwrap().letters.clone();
        HeadlessFrames::new().present(&mut self.shell, &mut self.layer, id).unwrap();
        let done = self.call("operation.execute", json::object([("preview", Value::Int(id as i64))]));
        assert!(matches!(done.status, Status::Committed(_)), "{:?}", done.status);
        word
    }

    /// The letters of Prepare, Core and Cleanup.
    fn draft(&self) -> [Vec<i64>; 3] {
        self.layer.current_draft().unwrap()
    }

    fn saved(&self, name: &str) -> Macro {
        let value = self.layer.record(&macro_record(name)).unwrap_or_else(|| panic!("no macro {name}"));
        Macro::from_payload(&value.payload).unwrap()
    }

    fn block(&self, name: &str) -> &str {
        &self.layer.record(name).unwrap().provenance
    }

    fn pin(&self, name: &str) -> RecordRead {
        RecordRead::of(name, self.layer.records().get(name))
    }

    fn origin(&self, name: &str) -> Value {
        self.layer.macro_library().into_iter().find(|entry| entry.name == name).unwrap().origin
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

/// The payload of a macro with other turns: everything in it fits together.
fn with_turns(value: &RecordValue, turns: &[i64]) -> RecordValue {
    changed(value, |fields| {
        fields.insert("letters".into(), letters(turns));
        fields.insert("length".into(), Value::Int(turns.len() as i64));
        fields.insert("literal".into(), text(&literal_digest(Alphabet::Full, turns)));
    })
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
    type Change<'a> = (&'a str, &'a dyn Fn(&mut Transaction));
    let changes: [Change; 5] = [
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

// ----- the draft of several words -----

/// U1-058, U4-051 and the journey J-017: A then B, A B A⁻¹, A B A⁻¹ B⁻¹ and what undoes a word. The draft holds the
/// composition and nothing else, in one step of the desk's history, and is there after a reopen.
#[test]
fn a_composition_is_the_whole_draft_in_one_step() {
    let mut f = fixture();
    f.write(EDIT, json::object([("phase", text("Prepare")), ("word", typed(&[9, 11]))]));
    f.write(EDIT, json::object([("phase", text("Cleanup")), ("word", typed(&[-11]))]));
    let before = f.draft();
    for (how, operands, core) in [
        ("concat", vec![recipe(&[1]), recipe(&[3])], vec![1, 3]),
        ("conjugate", vec![recipe(&[1]), recipe(&[3])], vec![1, 3, -1]),
        ("commutator", vec![recipe(&[1]), recipe(&[3])], vec![1, 3, -1, -3]),
        ("commutator", vec![typed(&[1, 5]), recipe(&[3, -7])], vec![1, 5, 3, -7, -5, -1, 7, -3]),
        ("inverse", vec![recipe(&[1, 3])], vec![-3, -1]),
        ("inverse", vec![recipe(&[1, 2]), recipe(&[3])], vec![-3, -2, -1]),
        ("concat", vec![recipe(&[1]), typed(&[1]), recipe(&[-1])], vec![1, 1, -1]),
    ] {
        f.write(COMPOSE, compose(how, operands));
        assert_eq!(f.draft(), [vec![], core.clone(), vec![]], "{how}");
        assert_eq!(f.reopens().current_draft().unwrap()[1], core, "{how}");
        f.step(Direction::Undo);
        assert_eq!(f.draft(), before, "one step brings the earlier draft back");
        f.step(Direction::Redo);
        assert_eq!(f.draft(), [vec![], core, vec![]]);
        f.step(Direction::Undo);
    }
}

/// A star without a sign is the one with the sign +1, in every composition.
#[test]
fn a_star_without_a_sign_is_the_positive_one() {
    let mut f = fixture();
    let star = |sign: Option<i64>| {
        let sign = sign.map(|sign| ("sign", Value::Int(sign)));
        let fields = [("kind", text("star")), ("node", Value::Int(40)), ("orbit", Value::Int(5))];
        json::object([(
            "recipe",
            list([Value::Object(fields.into_iter().chain(sign).map(|(key, value)| (key.to_owned(), value)).collect())]),
        )])
    };
    let made = |f: &mut Fixture, how: &str, sign: Option<i64>| {
        let operands = if how == "inverse" { vec![star(sign)] } else { vec![star(sign), recipe(&[3])] };
        f.write(COMPOSE, compose(how, operands));
        f.draft()[1].clone()
    };
    for how in ["inverse", "concat", "conjugate", "commutator"] {
        let word = made(&mut f, how, None);
        assert!(word.len() > 2);
        assert_eq!(word, made(&mut f, how, Some(1)), "{how}");
        assert_ne!(word, made(&mut f, how, Some(-1)), "{how}");
    }
}

/// A macro stays named by its version, also undone, so the draft follows what it is made of and never holds a copy of old
/// turns: a macro that changed stops the preview. The row previews nothing, and a preview and a commit work as ever.
#[test]
fn a_composed_macro_stays_named() {
    let mut f = fixture();
    f.write(MACRO_SAVE_ROW, save("a", recipe(&[1, 5])));
    f.write(MACRO_SAVE_ROW, save("b", recipe(&[3])));
    f.write(COMPOSE, compose("commutator", [revision("a", 1), revision("b", 1)]));
    let [a, b] = ["macro/a", "macro/b"].map(|name| f.pin(name).to_json());
    let undone = |pin: &Value| {
        let Value::Object(mut fields) = pin.clone() else { unreachable!() };
        fields.insert("inverse".into(), Value::Bool(true));
        Value::Object(fields)
    };
    let parts = f.layer.record(PHASES[1]).unwrap().payload.get("parts").unwrap().clone();
    assert_eq!(parts, list([a.clone(), b.clone(), undone(&a), undone(&b)]));
    f.reopens();
    // The solver goes on with it as with any phase, and the solve opens after each step.
    let core = |field: &str, word: Value| json::object([(field, word), ("phase", text("Core"))]);
    for (row, args) in [
        (EDIT, core("word", typed(&[2]))),
        ("macro.replace", core("macro", revision("a", 1))),
        ("operation.phase.append_twist", turn(2)),
    ] {
        f.write(row, args);
        f.reopens();
        f.step(Direction::Undo);
        f.reopens();
    }
    f.write(ADD, core("macro", typed(&[7])));
    f.write(MACRO_SAVE_ROW, save("whole", stored(PHASES[1])));
    f.reopens();
    assert_eq!(f.saved("whole").letters, [1, 5, 3, -5, -1, -3, 7]);
    f.write(MACRO_SAVE_ROW, save("b", recipe(&[9])));
    let draft = json::object([("draft", solving::draft_ref())]);
    assert_eq!(f.call("operation.preview", draft).status.code(), Some(code::REVISION_CHANGED));
    f.refused(COMPOSE, compose("concat", [revision("a", 1), revision("b", 1)]), code::REVISION_CHANGED);
    f.write(COMPOSE, compose("conjugate", [revision("a", 1), revision("b", 2)]));
    assert_eq!(f.executed(), [1, 5, 9, -5, -1]);
    assert_eq!(f.draft(), [vec![], vec![], vec![]], "the commit empties the draft");
    f.reopens();
}

/// Never: words that do not fit change the draft, in part or whole.
#[test]
fn a_composition_that_does_not_fit_writes_nothing() {
    let mut f = fixture();
    f.write(EDIT, json::object([("phase", text("Prepare")), ("word", typed(&[9, 11]))]));
    let one = || recipe(&[1]);
    let form = code::ARGUMENT_FORM;
    for (args, expected) in [
        (compose("concat", []), form),
        (compose("concat", [one()]), form),
        (compose("conjugate", [one()]), form),
        (compose("commutator", [one(), one(), one()]), form),
        (compose("mirror", [one(), one()]), form),
        (compose("concat", [one(), text("macro/a")]), form),
        (compose("concat", [one(), stored("macro/a")]), form),
        (compose("concat", vec![one(); OPERANDS + 1]), form),
        (compose("concat", [one(), revision("a", 1)]), code::NAMED_OBJECT_INVALID),
        (compose("concat", [one(), stored("nothing")]), code::NAMED_OBJECT_INVALID),
        (compose("concat", [one(), stored(PHASES[2])]), code::NAMED_OBJECT_INVALID),
        (compose("concat", [one(), typed(&[])]), c600_kernel::codes::RECIPE_SHAPE),
        (compose("concat", [one(), recipe(&[1201])]), c600_kernel::codes::RECIPE_SHAPE),
    ] {
        f.refused(COMPOSE, args, expected);
        assert_eq!(f.draft(), [vec![9, 11], vec![], vec![]]);
    }
    f.write(COMPOSE, compose("concat", vec![one(); OPERANDS]));
}

/// Never: a scramble gets the solver's turns beside it, or its turns into a composition.
#[test]
fn a_composition_stays_apart_from_a_scramble() {
    let mut f = fixture();
    let args = [("length", Value::Int(12)), ("phase", text("Core")), ("seed", Value::Int(5))];
    f.write("session.scramble", json::object(args));
    f.refused(COMPOSE, compose("concat", [recipe(&[1]), recipe(&[3])]), code::NAMED_OBJECT_INVALID);
    f.refused(COMPOSE, compose("inverse", [stored(PHASES[1])]), code::NAMED_OBJECT_INVALID);
}

/// Never: letters that a run handed out are told as the solver's own because they stand undone in a composition, now or
/// after a reopen.
#[test]
fn what_undoes_a_handed_out_word_is_not_the_solvers_own() {
    let word = [7, 8, -21];
    let classes = |f: &mut Fixture| {
        let draft = json::object([("draft", solving::draft_ref())]);
        assert!(matches!(f.call("operation.preview", draft).status, Status::Running(_)));
        f.layer.run_jobs();
        let source = f.layer.preview().unwrap().source.clone();
        source.unwrap_or_else(|| panic!("no label names the program")).get("classes").unwrap().clone()
    };
    // Also when the solver enters it in pieces.
    for operands in
        [vec![typed(&word)], vec![typed(&word[..2]), typed(&word[2..])], word.map(|turn| typed(&[turn])).into()]
    {
        let mut f = fixture();
        f.layer.run_handed_out(vec![literal_digest(Alphabet::Full, &word)], &program(Author::BuiltIn), None);
        f.write(COMPOSE, compose("inverse", operands));
        assert_eq!(f.draft()[1], [21, -8, -7]);
        assert_eq!(classes(&mut f), list([text("built_in")]));
        let mut f = Fixture { layer: f.reopens(), shell: Shell::new(Secret::fixed(SECRET), "again") };
        f.layer.set_provenance(Box::new(Reader::default()));
        assert_eq!(classes(&mut f), list([text("built_in")]));
    }
}

/// Never: an operand brings in a word that the solve does not take, or a tool's word becomes the solver's own in a
/// composition.
#[test]
fn a_composition_of_somebody_elses_macro_says_whose_it_is() {
    let mut f = fixture();
    f.write(MACRO_SAVE_ROW, save("m", recipe(&[1, 3])));
    for (name, author) in [("tool", Author::BuiltIn), ("theirs", Author::Imported)] {
        let args = [("payload", letters(&[7, 8])), ("provenance", text(&program(author))), ("record", text(name))];
        f.write(RECORD_ROW, json::object(args));
        f.write(MACRO_SAVE_ROW, save(name, stored(name)));
    }
    for how in ["concat", "conjugate", "commutator"] {
        for operands in [["theirs", "m"], ["m", "theirs"], ["tool", "theirs"]] {
            f.refused(COMPOSE, compose(how, operands.map(|name| revision(name, 1))), code::NOT_GRANTED);
        }
    }
    f.refused(COMPOSE, compose("inverse", [revision("theirs", 1)]), code::NOT_GRANTED);
    for how in ["concat", "conjugate", "commutator"] {
        f.write(COMPOSE, compose(how, [revision("tool", 1), revision("m", 1)]));
        let saved = format!("{how} of a tool");
        f.write(MACRO_SAVE_ROW, save(&saved, stored(PHASES[1])));
        let classes = f.origin(&saved).get("label").unwrap().get("classes").unwrap().clone();
        assert!(classes.as_array().unwrap().contains(&text("built_in")), "{how}: {classes:?}");
    }
    f.reopens();
}

/// Never: a composition goes past a lock. Its preview shows what it does, and the commit is refused as any word's is.
#[test]
fn a_composition_against_a_closed_lock_is_not_committed() {
    let stands = |f: &Fixture| (f.layer.revision().state, f.layer.revision().digest.clone());
    for how in ["concat", "conjugate", "commutator"] {
        let mut f = fixture();
        f.call("protection.orbit.set", json::object([("confirm", Value::Bool(true)), ("orbits", letters(&[1]))]));
        let before = stands(&f);
        f.write(COMPOSE, compose(how, [recipe(&[1]), recipe(&[3])]));
        let draft = json::object([("draft", solving::draft_ref())]);
        let Status::Running(id) = f.call("operation.preview", draft).status else { panic!("{how}: no preview") };
        f.layer.run_jobs();
        HeadlessFrames::new().present(&mut f.shell, &mut f.layer, id).unwrap();
        let answer = f.call("operation.execute", json::object([("preview", Value::Int(id as i64))]));
        assert_eq!(answer.status.code(), Some(code::ORBIT_WOULD_MOVE), "{how}");
        assert_eq!(stands(&f), before, "{how}");
        f.reopens();
    }
}

/// Never: a journal gives the draft phases that no composition makes.
#[test]
fn a_forged_composition_is_not_admitted() {
    let mut f = fixture();
    f.write(MACRO_SAVE_ROW, save("a", recipe(&[1, 5])));
    f.write(COMPOSE, compose("conjugate", [revision("a", 1), recipe(&[3])]));
    let phase = |t: &mut Transaction, at: usize, change: &dyn Fn(&mut Vec<Value>)| {
        // Everything else fits: the provenance text and the digest of the result.
        let value = t.records[at].value.as_mut().unwrap();
        *value = changed(value, |fields| {
            let Some(Value::Array(parts)) = fields.get_mut("parts") else { unreachable!() };
            change(parts);
        });
        let digest = |value: &Value| c600_digest::sha256_hex(value.canonical().as_bytes());
        value.provenance = format!("{COMPOSE}/{}/{}", PHASES[at], digest(&value.payload));
        let payloads = t.records.iter().map(|write| write.value.as_ref().unwrap().payload.clone());
        t.result = Some(digest(&list(payloads)));
    };
    let single = |t: &mut Transaction| {
        t.kind = TransactionKind::Record;
        t.record = Some(t.records.remove(1));
        t.records.clear();
        (t.job, t.result) = (None, None);
    };
    f.forged(|t| phase(t, 1, &|parts| _ = parts.remove(1)));
    f.forged(|t| phase(t, 1, &|parts| parts.swap(0, 1)));
    f.forged(|t| phase(t, 1, &|parts| parts.clear()));
    f.forged(|t| phase(t, 1, &|parts| parts.truncate(1)));
    let turns = json::object([("letters", letters(&[7]))]);
    f.forged(|t| phase(t, 0, &|parts| parts.push(turns.clone())));
    f.forged(|t| phase(t, 2, &|parts| parts.push(turns.clone())));
    f.forged(|t| t.records.truncate(2));
    f.forged(|t| t.records[0].value = t.records[1].value.clone());
    f.forged(|t| t.confirm = true);
    f.forged(|t| t.budget = Some(Budget::CEILING));
    f.forged(|t| t.row = "setup.row.use".into());
    f.forged(single);
    f.forged(|t| {
        single(t);
        t.record.as_mut().unwrap().name = "another".into();
    });
    let mut same = f.layer.store().clone();
    phase(same.log.last_mut().unwrap(), 1, &|_| ());
    assert_eq!(same.log, f.layer.store().log, "the forgery changes only what each case says");
}

// ----- a changed copy of a macro -----

/// The turns of `word` as the kernel applies them.
fn effect(word: &[i64]) -> c600_kernel::Effect {
    let kernel = &model().0;
    kernel.effect(&kernel.word(word).unwrap()).unwrap()
}

/// J-017: the inverse is a new record that names the macro, its version and the transform. The macro stays as it is, nothing
/// is selected, put into the draft or run, one step of the desk takes it back, and a reopen computes the same.
#[test]
fn an_inverse_is_a_new_macro_that_names_the_first() {
    let mut f = fixture();
    f.write(MACRO_SAVE_ROW, save("comm-ab", recipe(&[1, 3, -1, -3])));
    let (first, draft) = (f.pin("macro/comm-ab"), f.draft());
    f.write(CREATE, variant(revision("comm-ab", 1), text("inverse")));
    let made = f.saved("comm-ab inverse");
    assert_eq!(made.letters, [3, 1, -3, -1]);
    let source = json::object([
        ("digest", text(&first.digest)),
        ("record", text("macro/comm-ab")),
        ("transform", text("inverse")),
        ("version", Value::Int(1)),
    ]);
    assert_eq!(made.source, source);
    assert_eq!((f.pin("macro/comm-ab"), f.draft()), (first, draft));
    f.reopens();
    f.step(Direction::Undo);
    assert!(f.layer.record("macro/comm-ab inverse").is_none());
    f.step(Direction::Redo);
    f.write(ADD, json::object([("macro", revision("comm-ab inverse", 3)), ("phase", text("Core"))]));
    assert_eq!(f.executed(), [3, 1, -3, -1]);
    f.reopens();
}

/// Never: a copy whose effect is not the image of the macro's effect, or a letter outside the 1,200 legal turns. The kernel
/// applies the whole word and the whole copy, for rotations of every kind.
#[test]
fn a_turned_copy_does_what_the_macro_does_elsewhere() {
    let mut f = fixture();
    let word = [1, 114, -7, 1200, 3, -88, 1, 114];
    f.write(MACRO_SAVE_ROW, save("m", recipe(&word)));
    let (exact, original) = (&model().1, effect(&word));
    let tables = levels::tables(exact).unwrap();
    for by in [1, 59, 512, 3_600, 4_097, 7_199] {
        f.write(CREATE, variant(revision("m", 1), rotation(by)));
        let made = f.saved(&format!("m rotation {by}"));
        assert!(made.letters.iter().all(|turn| (1..=1200).contains(&turn.abs())), "{by}");
        assert_eq!(made.letters, rigid::copy_word(exact, &word, by as u16).unwrap());
        assert!(rigid::is_copy(exact, &tables, &original, &effect(&made.letters), by as u16).unwrap(), "{by}");
        assert_eq!(made.source.get("transform"), Some(&rotation(by)));
    }
    f.reopens();
}

/// Never: a later program writes the same copy in other letters, or under another name. A journal that has the copy would
/// not open with it, since a reopening computes both again ([`CommandLayer::replay_variant`]). When this test fails, the
/// earlier way stays and a new one gets a transform of its own.
#[test]
fn the_letters_and_the_name_of_a_copy_stay() {
    let mut f = fixture();
    f.write(MACRO_SAVE_ROW, save("m", recipe(&[1, 114, -7, 1200])));
    for (transform, name, turns) in [
        (rotation(512), "m rotation 512", &[163, 43, 44, 43, 447, 1012][..]),
        (rotation(7_199), "m rotation 7199", &[1193, 1103, 1104, 1103, 1196, 1195, -1196, 27, 28]),
        (text("inverse"), "m inverse", &[-1200, 7, -114, -1]),
        (reference(typed(&[5, -8])), "m reference", &[8, -5, 1, 114, -7, 1200, 5, -8]),
        (rotation(512), "m rotation 512 2", &[163, 43, 44, 43, 447, 1012]),
    ] {
        f.write(CREATE, variant(revision("m", 1), transform));
        assert_eq!(f.saved(name).letters, turns, "{name}");
    }
}

/// R⁻¹ M R in the order of the turns, with R a macro at its version, typed turns or none. The identities are valid: the empty
/// reference and the rotation 0 give a new macro of the same turns, with the macro's own block.
#[test]
fn a_reference_goes_around_the_macro() {
    let mut f = fixture();
    f.write(MACRO_SAVE_ROW, save("m", recipe(&[1, 3])));
    f.write(MACRO_SAVE_ROW, save("r", recipe(&[5, -8])));
    f.write(CREATE, variant(revision("m", 1), reference(revision("r", 1))));
    assert_eq!(f.saved("m reference").letters, [8, -5, 1, 3, 5, -8]);
    let kept = json::object([("reference", list([f.pin("macro/r").to_json()]))]);
    assert_eq!(f.saved("m reference").source.get("transform"), Some(&kept));
    f.write(CREATE, variant(revision("m", 1), reference(typed(&[7]))));
    assert_eq!(f.saved("m reference 2").letters, [-7, 1, 3, 7]);
    f.write(CREATE, variant(revision("m", 1), reference(recipe(&[7]))));
    assert_eq!(f.saved("m reference 3").source, f.saved("m reference 2").source);
    f.write(CREATE, variant(revision("m", 1), reference(typed(&[]))));
    f.write(CREATE, variant(revision("m", 1), rotation(0)));
    for name in ["m reference 4", "m rotation 0"] {
        assert_eq!(f.saved(name).letters, [1, 3], "{name}");
        assert_eq!(f.block(&macro_record(name)), f.block("macro/m"), "{name}");
    }
    f.reopens();
}

/// Never: a macro that stands is written over. A name that is taken gets a number, whoever made the macro that has it.
#[test]
fn a_variant_takes_no_macros_name() {
    let mut f = fixture();
    f.write(MACRO_SAVE_ROW, save("m", recipe(&[1, 3])));
    f.write(MACRO_SAVE_ROW, save("m inverse", recipe(&[9])));
    for _ in 0..2 {
        f.write(CREATE, variant(revision("m", 1), text("inverse")));
    }
    f.write(CREATE, variant(revision("m inverse", 1), text("inverse")));
    let names: Vec<String> = f.layer.macro_library().into_iter().map(|entry| entry.name).collect();
    assert_eq!(names, ["m", "m inverse", "m inverse 2", "m inverse 3", "m inverse inverse"]);
    assert_eq!((f.saved("m inverse").letters, f.saved("m inverse 3").letters), (vec![9], vec![-3, -1]));
    // The macro changes and goes on, and what was made from it stays.
    f.write(MACRO_SAVE_ROW, save("m", recipe(&[11])));
    f.refused(CREATE, variant(revision("m", 1), text("inverse")), code::REVISION_CHANGED);
    f.write(CREATE, variant(revision("m", 2), text("inverse")));
    assert_eq!(f.saved("m inverse 4").letters, [-11]);
    assert_eq!(f.saved("m inverse 2").letters, [-3, -1]);
    f.reopens();
}

/// Never: a member that ranks, scores or proposes anything. The library's row says what the variant was made from, and its
/// members are these and no other.
#[test]
fn the_library_names_the_macro_and_the_transform_and_no_score() {
    let mut f = fixture();
    f.write(MACRO_SAVE_ROW, save("m", recipe(&[1, 3])));
    f.write(CREATE, variant(revision("m", 1), rotation(512)));
    let variant = [("record", text("macro/m")), ("transform", rotation(512)), ("version", Value::Int(1))];
    let told = json::object([
        ("entries", Value::Null),
        ("kind", text("variant")),
        ("label", Value::Null),
        ("phase", Value::Null),
        ("variant", json::object(variant)),
    ]);
    assert_eq!(f.origin("m rotation 512"), told);
    let typed = f.origin("m");
    let members: Vec<&String> = typed.as_object().unwrap().keys().collect();
    assert_eq!(members, ["entries", "kind", "label", "phase"], "another macro's origin is as it was");
}

/// Never: a program's word is told as the solver's own once it is undone, turned or brought to a reference, or a word that
/// the solve does not take goes in this way.
#[test]
fn a_variant_of_a_programs_word_stays_the_programs() {
    let mut f = fixture();
    let keep = |f: &mut Fixture, name: &str, author| {
        let args = [("payload", letters(&[7, 8])), ("provenance", text(&program(author))), ("record", text(name))];
        f.write(RECORD_ROW, json::object(args));
        f.write(MACRO_SAVE_ROW, save(name, stored(name)));
    };
    keep(&mut f, "tool", Author::BuiltIn);
    keep(&mut f, "theirs", Author::Imported);
    f.write(MACRO_SAVE_ROW, save("m", recipe(&[1, 3])));
    let around = |of: &str, by: &str| variant(revision(of, 1), reference(revision(by, 1)));
    for (args, name) in [
        (variant(revision("tool", 1), text("inverse")), "tool inverse"),
        (variant(revision("tool", 1), rotation(9)), "tool rotation 9"),
        (variant(revision("tool", 1), rotation(0)), "tool rotation 0"),
        (around("m", "tool"), "m reference"),
        (around("tool", "m"), "tool reference"),
    ] {
        f.write(CREATE, args);
        let origin = f.origin(name);
        let classes = origin.get("label").unwrap().get("classes").unwrap_or_else(|| panic!("{name}: {origin:?}"));
        assert!(classes.as_array().unwrap().contains(&text("built_in")), "{name}: {origin:?}");
        assert!(origin.get("variant").is_some(), "{name}: {origin:?}");
    }
    f.reopens();
    for args in [variant(revision("theirs", 1), rotation(9)), around("m", "theirs"), around("theirs", "m")] {
        f.refused(CREATE, args, code::NOT_GRANTED);
    }
}

#[test]
fn a_transform_that_is_none_is_refused() {
    let mut f = fixture();
    f.write(MACRO_SAVE_ROW, save("m", recipe(&[1, 3])));
    let mirror = json::object([("mirror", Value::Int(1))]);
    let both = json::object([("rotation", Value::Int(1)), ("reference", typed(&[1]))]);
    for wrong in [
        text("mirror"),
        text(""),
        mirror,
        both,
        rotation(-1),
        rotation(7_200),
        json::object([("rotation", text("1"))]),
        reference(text("macro/m")),
        reference(stored("macro/m")),
        Value::Null,
        list([]),
    ] {
        f.refused(CREATE, variant(revision("m", 1), wrong), code::ARGUMENT_FORM);
    }
    f.refused(CREATE, variant(revision("n", 1), text("inverse")), code::NAMED_OBJECT_INVALID);
    f.refused(CREATE, variant(revision("m", 1), reference(revision("m", 2))), code::REVISION_CHANGED);
    let menu = json::object([("menu", list([letters(&[17, 12])]))]);
    f.write(MACRO_SAVE_ROW, save("menu", menu));
    let menu = variant(revision("menu", 1), text("inverse"));
    f.refused(CREATE, menu, c600_jumble::codes::MENU_WORD_NEEDS_JUMBLE_ON);
}

/// Never: a journal gives a macro turns, a name, a source or a block that the row does not give it.
#[test]
fn a_forged_variant_is_not_admitted() {
    let mut f = fixture();
    f.write(MACRO_SAVE_ROW, save("m", recipe(&[1, 3])));
    f.write(MACRO_SAVE_ROW, save("m", recipe(&[1, 3, 5])));
    f.write(CREATE, variant(revision("m", 2), rotation(512)));
    let copy = f.saved("m rotation 512").letters;
    let value = |t: &mut Transaction, change: &dyn Fn(&RecordValue) -> RecordValue| {
        let value = only_record(t);
        *value = change(value);
    };
    let source = |key: &'static str, to: Value| {
        move |value: &RecordValue| {
            changed(value, |fields| {
                let Some(Value::Object(source)) = fields.get_mut("source") else { unreachable!() };
                source.insert(key.into(), to.clone());
            })
        }
    };
    let named = |t: &mut Transaction, name: &str| {
        t.record.as_mut().unwrap().name = macro_record(name);
        value(t, &|value| changed(value, |fields| _ = fields.insert("name".into(), text(name))));
    };
    f.forged(|t| value(t, &|value| with_turns(value, &[1, 3, 5])));
    f.forged(|t| value(t, &|value| with_turns(value, &copy[1..])));
    f.forged(|t| value(t, &source("transform", rotation(513))));
    f.forged(|t| value(t, &source("transform", text("inverse"))));
    f.forged(|t| value(t, &source("version", Value::Int(1))));
    f.forged(|t| value(t, &source("digest", text(&"0".repeat(64)))));
    f.forged(|t| value(t, &source("score", Value::Int(3))));
    f.forged(|t| named(t, "m"));
    f.forged(|t| named(t, "best"));
    f.forged(|t| only_record(t).provenance = manual(&["another block"]));
    f.forged(|t| t.confirm = true);
    f.forged(|t| (t.row, t.confirm) = (MACRO_SAVE_ROW.into(), true));
    f.forged(|t| t.row = RECORD_ROW.into());
    f.reopens();
}

// ----- all three -----

/// Never: a program makes a macro, a draft or sockets, or a press at the other puzzle's state does.
#[test]
fn only_the_solver_makes_and_only_with_jumble_off() {
    let mut f = fixture();
    f.write(MACRO_SAVE_ROW, save("m", recipe(&[1, 3])));
    let rows = || {
        [
            (COMPOSE, compose("inverse", [revision("m", 1)])),
            (CREATE, variant(revision("m", 1), text("inverse"))),
            (SET, sockets(revision("m", 1), SOCKETS)),
        ]
    };
    let overlay = c600_command::Overlay { module: "tools/m".into(), entry: "run".into() };
    f.layer.register_overlay("tool.m.run", c600_command::Kind::Query, &[], overlay).unwrap();
    f.call("tool.m.run", json::object([]));
    let run = Caller::Runtime { run: f.layer.take_program_job().expect("the job").run() };
    for (row, args) in rows() {
        let epoch = f.layer.revision().epoch;
        let press = Invocation { command: row.into(), row: row.into(), args, token: None, epoch, budget: None };
        assert_eq!(f.layer.invoke(&run, press).status.code(), Some(code::NOT_GRANTED), "{row}");
    }
    let revision_now = f.layer.revision().to_json();
    let on = f.call(c600_command::JUMBLE_ON_ROW, json::object([("revision", revision_now)]));
    assert!(matches!(on.status, Status::Committed(_)), "{:?}", on.status);
    let [compose, create, set] = rows();
    for (row, args) in [compose, create] {
        f.refused(row, args, code::RETAINED_TOOL_NEEDS_JUMBLE_OFF);
    }
    f.write(set.0, set.1);
}

/// The times of the press of `macro.variant.create` with a rotation, by the length of the macro and the number of its
/// different turns: `cargo test --release -p c600-command --test making -- --ignored --nocapture measured`.
#[test]
#[ignore = "a measurement, for a release build"]
fn measured() {
    let mut f = fixture();
    let mut pressed = |name: &str, word: &[i64]| {
        f.write(MACRO_SAVE_ROW, save(name, recipe(word)));
        let args = variant(revision(name, 1), rotation(512));
        let start = std::time::Instant::now();
        let answer = f.call(CREATE, args);
        let time = start.elapsed();
        assert!(matches!(answer.status, Status::Completed(_)), "{:?}", answer.status);
        println!("{} turns of {name}: {time:?}", word.len());
    };
    pressed("one, the first press", &[1]);
    pressed("one", &[1]);
    for (name, letters) in [("ten different ones", 10i64), ("2,400 different ones", 2_400)] {
        for length in [10, 100, 2_400, 100_000] {
            let turn = |n: i64| if n % letters < 1_200 { 1 + n % letters } else { 1_199 - n % letters };
            pressed(&format!("{name} {length}"), &(0..length).map(turn).collect::<Vec<_>>());
        }
    }
}
