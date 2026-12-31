//! K2, the scramble of a new solve (draft): `session.scramble` stages a word and nothing else. Each test is one case
//! that must never happen.

use std::collections::BTreeSet;
use std::path::Path;
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use c600_command::layer::solving;
use c600_command::{
    code, Caller, CommandLayer, Direction, Error, HeadlessFrames, MemoryRecorder, MemoryStore, MomentKind, Provenance,
    Receipt, Secret, Shell, Status, Table, TransactionKind, JUMBLE_ON_ROW, MACRO_ADD_ROW, MACRO_SAVE_ROW,
    PARTIAL_UNDO_ROW, RECORDING_CONVERT_ROW, RECORDING_START_ROW, RECORDING_STOP_ROW, RECORD_ROW,
};
use c600_digest::sha256_hex;
use c600_jumble::twist::Menu;
use c600_jumble::Context;
use c600_kernel::completion::moments::SolveStart;
use c600_kernel::json::{self, Value};
use c600_kernel::request::{menu_request, Binding, MenuPin, Operation};
use c600_kernel::{Derivation, Kernel, ProtectedSet};

const SCRAMBLE: &str = "session.scramble";
const EDIT: &str = "operation.phase.edit";
const APPEND: &str = "operation.phase.append_twist";
const PHASES: [&str; 3] = ["Prepare", "Core", "Cleanup"];

/// The menu that the fixture pins, and its order.
const SET: &str = "fddc8532b9184bd1b413c1032b5a7a305dd9fd1f10385d87ba6ec4fd06eb958c";
const ORDER: &str = "5a0429d2946fbf58b495d8f300e24a3fa164b1d9518ce4a5c3f4ef0a40625c3c";

/// The kernel, the engine's context and the record of the pinned menu.
fn model() -> &'static (Arc<Kernel>, Arc<Context>, Value) {
    static MODEL: OnceLock<(Arc<Kernel>, Arc<Context>, Value)> = OnceLock::new();
    MODEL.get_or_init(|| {
        let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let context = Arc::new(Context::load(&repo.join("assets")).unwrap());
        let bytes = std::fs::read(repo.join("research/jumbling/fixtures/wj-I_a.json")).unwrap();
        let menu = json::parse(&bytes).unwrap().get("menu").unwrap().clone();
        (Arc::new(Kernel::load(&repo.join("assets")).unwrap()), context, menu)
    })
}

fn secret() -> Secret {
    Secret::fixed([9; 32])
}

fn text(s: &str) -> Value {
    Value::String(s.to_owned())
}

fn moves(letters: &[i64]) -> Value {
    json::object([("kind", text("word")), ("moves", Value::Array(letters.iter().copied().map(Value::Int).collect()))])
}

fn recipe(letters: &[i64]) -> Value {
    json::object([("recipe", Value::Array(vec![moves(letters)]))])
}

fn scramble(seed: Value, length: Value, phase: &str) -> Value {
    json::object([("seed", seed), ("length", length), ("phase", text(phase))])
}

fn edit(phase: &str, word: Value) -> Value {
    json::object([("phase", text(phase)), ("word", word)])
}

fn clear(phase: &str) -> Value {
    edit(phase, json::object([("recipe", Value::Array(Vec::new()))]))
}

/// A turn of `phase` from the pinned menu, as the picture gives it.
fn turn_of(phase: &str) -> Value {
    let pin = MenuPin { set: SET.into(), order: ORDER.into() };
    let request = menu_request(SET, ORDER, 2);
    let binding = Binding { request, cap: 17, operation: Operation::MenuDirect, menu: Some(pin) };
    let Value::Object(mut rotation) = binding.to_json() else { panic!("an object") };
    let cap = rotation.remove("cap").unwrap();
    json::object([("cap", cap), ("rotation", Value::Object(rotation)), ("phase", text(phase))])
}

/// A reader that accepts every block. A block that it assembles is `{"parts": [...], "producer": "manual"}`.
struct Reader;

impl Provenance for Reader {
    fn check(&self, _: &[u8]) -> Result<(), Error> {
        Ok(())
    }

    fn admit(&self, _: &[u8]) -> Result<(), Error> {
        Ok(())
    }

    fn parts(&self, block: &[u8]) -> Vec<String> {
        let read = json::parse(block).ok();
        let parts = read.as_ref().and_then(|read| read.get("parts")?.as_array()).unwrap_or_default();
        parts.iter().filter_map(|part| part.as_str().map(str::to_owned)).collect()
    }

    fn assemble(&self, _: &str, _: Option<&str>, parts: &[String]) -> Result<String, Error> {
        let parts = Value::Array(parts.iter().map(|part| text(part)).collect());
        Ok(json::object([("parts", parts), ("producer", text("manual"))]).canonical() + "\n")
    }
}

struct Fixture {
    layer: CommandLayer,
    shell: Shell,
    frames: HeadlessFrames,
}

fn equip(mut layer: CommandLayer) -> Fixture {
    layer.set_provenance(Box::new(Reader));
    layer.set_settle(Duration::ZERO);
    Fixture { layer, shell: Shell::new(secret(), "shell"), frames: HeadlessFrames::new() }
}

fn fixture() -> Fixture {
    let (kernel, context, menu) = model();
    let (start, protected) = (kernel.solved(), kernel.protected_set(&[]).unwrap());
    let table = Table::h08().with_drafts();
    let store = MemoryStore::default();
    let mut layer = CommandLayer::new(kernel.clone(), table, secret(), store, "solve", start, protected);
    layer.pin_menu(context.clone(), Menu::from_record(context, menu).unwrap()).unwrap();
    let mut f = equip(layer);
    f.session("session.new");
    f
}

fn reopen(store: MemoryStore) -> CommandLayer {
    let (kernel, context, menu) = model();
    let table = Table::h08().with_drafts();
    let menu = Menu::from_record(context, menu).unwrap();
    CommandLayer::open_with_menu(kernel.clone(), table, secret(), store, context.clone(), menu).unwrap()
}

impl Fixture {
    fn call(&mut self, row: &str, args: Value) -> Receipt {
        self.shell.invoke(&mut self.layer, row, args).unwrap()
    }

    #[track_caller]
    fn done(&mut self, row: &str, args: Value) -> u64 {
        let status = self.call(row, args).status;
        assert!(matches!(status, Status::Committed(_) | Status::Completed(_)), "{row}: {status:?}");
        self.layer.position().order
    }

    /// Presses `row`, which must be refused with `code`, must say every one of `words`, and must write nothing.
    #[track_caller]
    fn refused(&mut self, row: &str, args: Value, code: &str, words: &[&str]) {
        let (actions, records) = (self.layer.store().log.len(), self.layer.records().clone());
        let Status::Refused(error) = self.call(row, args.clone()).status else { panic!("{row} is not refused") };
        assert_eq!(error.code, code, "{row}: {error:?}");
        let said = format!("{error:?}");
        assert!(words.iter().all(|word| said.contains(word)), "{row}: {said}");
        assert_eq!((self.layer.store().log.len(), self.layer.records()), (actions, &records));
        assert_eq!(self.layer.availability_for(row, &args).unwrap_err().code, code, "{row} looks available");
    }

    fn session(&mut self, row: &str) -> u64 {
        self.done(row, json::object([("session", text("solve")), ("confirm", Value::Bool(true))]))
    }

    /// Stages a scramble and gives its letters.
    #[track_caller]
    fn stage(&mut self, seed: i64, length: i64, phase: &str) -> Vec<i64> {
        self.done(SCRAMBLE, scramble(Value::Int(seed), Value::Int(length), phase));
        self.letters(phase)
    }

    fn letters(&self, phase: &str) -> Vec<i64> {
        self.layer.draft_phases().into_iter().find(|held| held.phase == phase).unwrap().word.unwrap()
    }

    #[track_caller]
    fn preview(&mut self, draft: Value) -> u64 {
        let status = self.call("operation.preview", json::object([("draft", draft)])).status;
        let Status::Running(id) = status else { panic!("{status:?}") };
        self.layer.run_jobs();
        self.frames.present(&mut self.shell, &mut self.layer, id).unwrap();
        id
    }

    #[track_caller]
    fn execute(&mut self, preview: u64) -> u64 {
        self.done("operation.execute", json::object([("preview", Value::Int(preview as i64))]))
    }

    fn commit(&mut self, letters: &[i64]) -> u64 {
        let preview = self.preview(recipe(letters));
        self.execute(preview)
    }

    /// A step over the last change of the draft.
    fn draft_back(&mut self) {
        let hint = self.layer.desk_hint(Direction::Undo).expect("a target");
        self.done("desk.undo", json::object([("hint", hint.to_json())]));
    }

    fn step(&mut self, direction: Direction) -> u64 {
        let hint = self.layer.undo_hint(direction).expect("a target");
        let row = if direction == Direction::Undo { "session.undo" } else { "session.redo" };
        self.done(row, json::object([("hint", hint.to_json())]))
    }

    fn solve(&self) -> (u64, SolveStart) {
        let reading = self.layer.completion();
        (reading.solve, reading.start)
    }

    /// Requires the scramble `order` of `length` turns, where the head is, to be undone as a whole or not at all: a
    /// press that keeps some of its turns, or none, is refused and changes nothing, and no reading offers one.
    #[track_caller]
    fn undone_only_whole(&mut self, order: u64, length: i64, tag: &str) {
        let stands = |f: &Fixture| (f.layer.snapshot().digest().to_owned(), f.layer.revision().clone(), f.solve());
        let before = stands(self);
        for keep in [1, length - 1, 0] {
            self.refused(PARTIAL_UNDO_ROW, part_of(order, keep), code::ARGUMENT_FORM, &["only as a whole"]);
            assert_eq!(stands(self), before, "{tag}, keeps {keep}");
        }
        let why = Some(text(code::ARGUMENT_FORM));
        assert_eq!(self.layer.availability(PARTIAL_UNDO_ROW).map_err(|error| error.code), Err(code::ARGUMENT_FORM));
        let page = history(&self.layer);
        let action = entry_of(&page, order).get("actions").unwrap().get("partial").unwrap().clone();
        assert_eq!(action.get("unavailable"), why.as_ref(), "{tag}: {action:?}");
        for keep in [None, Some(1), Some(length - 1)] {
            let mut asked = std::collections::BTreeMap::from([
                ("history".to_owned(), text("moves")),
                ("at".to_owned(), page.get("reading").unwrap().clone()),
                ("entry".to_owned(), Value::Int(order as i64)),
                ("action".to_owned(), text("partial")),
            ]);
            asked.extend(keep.map(|keep| ("move".to_owned(), Value::Int(keep))));
            let answer = self.layer.history_action(&Value::Object(asked)).unwrap();
            assert_eq!(answer.get("unavailable"), why.as_ref(), "{tag}, asked for {keep:?}: {answer:?}");
        }
    }
}

/// The arguments of the partial undo that keeps the first `keep` turns of the entry `order`.
fn part_of(order: u64, keep: i64) -> Value {
    json::object([("entry", Value::Int(order as i64)), ("move", Value::Int(keep))])
}

fn history(layer: &CommandLayer) -> Value {
    let request =
        [("history", text("moves")), ("limit", Value::Int(200)), ("before", Value::Null), ("at", Value::Null)];
    layer.history_page(&json::object(request)).unwrap()
}

fn entry_of(page: &Value, order: u64) -> &Value {
    let entries = page.get("entries").and_then(Value::as_array).unwrap();
    entries.iter().find(|entry| entry.get("entry") == Some(&Value::Int(order as i64))).unwrap()
}

/// What the history says of the action `order`: its row, who made it, and where its word came from.
fn told(layer: &CommandLayer, order: u64) -> (String, String, Value) {
    let page = history(layer);
    let entry = entry_of(&page, order);
    let field = |name: &str| entry.get(name).unwrap().clone();
    (field("row").as_str().unwrap().to_owned(), field("caller").canonical(), field("origin"))
}

fn origin(seed: i64, length: i64) -> Value {
    json::object([
        ("kind", text("scramble")),
        ("generator", text("c600-scramble-1")),
        ("seed", Value::Int(seed)),
        ("length", Value::Int(length)),
    ])
}

fn sha(letters: &[i64]) -> String {
    let letters = Value::Array(letters.iter().copied().map(Value::Int).collect());
    sha256_hex(letters.canonical().as_bytes())
}

/// 1. The row stages a word: no piece moves, and only the solver's execute of its preview commits it, whole, as one step
/// that one undo takes back.
#[test]
fn the_row_moves_no_piece_and_commits_nothing() {
    let mut f = fixture();
    let solved = model().0.solved().digest().to_owned();
    let word = f.stage(7, 300, "Prepare");
    assert_eq!((word.len(), f.layer.revision().digest.as_str()), (300, &*solved));
    let written = f.layer.store().log.last().unwrap();
    assert_eq!((&*written.row, written.kind, &written.literal), (SCRAMBLE, TransactionKind::Record, &String::new()));
    assert!(f.layer.preview().is_none() && f.layer.pending_preview().is_none(), "the row previews nothing by itself");
    let preview = f.preview(solving::draft_ref());
    assert_eq!(f.layer.snapshot().digest(), solved, "a preview moves nothing");
    f.execute(preview);
    let kernel = &model().0;
    let derived = kernel.derive(&kernel.solved(), &kernel.word(&word).unwrap(), &ProtectedSet::none()).unwrap();
    let Derivation::Derived(expected) = derived else { panic!("refused") };
    assert_eq!(f.layer.snapshot().digest(), expected.state.digest());
    f.step(Direction::Undo);
    assert_eq!(f.layer.snapshot().digest(), solved, "one step back");

    // No run scrambles.
    let call = f.shell.prepare(&f.layer, SCRAMBLE, scramble(Value::Null, Value::Null, "Core")).unwrap();
    let receipt = f.layer.invoke(&Caller::Runtime { run: "run".into() }, call);
    assert_eq!(receipt.status.code(), Some(code::NOT_GRANTED));
}

/// 2. A scramble takes the place of no turn and joins none: with a phase that holds something it is refused and names
/// each such phase, and as long as it stands nothing joins it.
#[test]
fn a_scramble_and_the_solver_s_turns_never_share_a_draft() {
    let mut f = fixture();
    for full in PHASES {
        f.done(EDIT, edit(full, recipe(&[5, 6])));
        for phase in PHASES {
            f.refused(SCRAMBLE, scramble(Value::Int(1), Value::Int(10), phase), code::NAMED_OBJECT_INVALID, &[full]);
        }
        f.done(EDIT, clear(full));
    }
    f.done(APPEND, turn_of("Prepare"));
    let saved = |record: &str| {
        let word = json::object([("record", text(record))]);
        json::object([("name", text("mine")), ("confirm", Value::Bool(true)), ("word", word)])
    };
    f.done(MACRO_SAVE_ROW, saved("solving/draft/prepare"));
    f.done(EDIT, clear("Prepare"));
    let pin = json::object([("record", text("macro/mine")), ("version", Value::Int(1))]);
    f.done(MACRO_ADD_ROW, json::object([("macro", pin.clone()), ("phase", text("Cleanup"))]));
    f.done(EDIT, edit("Core", recipe(&[9])));
    let args = scramble(Value::Int(1), Value::Int(10), "Prepare");
    f.refused(SCRAMBLE, args, code::NAMED_OBJECT_INVALID, &["Core and Cleanup"]);
    f.done(EDIT, clear("Core"));
    f.done(EDIT, clear("Cleanup"));

    // Now one stands. Nothing joins it, in its phase or another, and no part of it becomes a macro or a commit.
    let word = f.stage(3, 40, "Core");
    for phase in PHASES {
        let again = scramble(Value::Int(4), Value::Int(10), phase);
        f.refused(SCRAMBLE, again, code::NAMED_OBJECT_INVALID, &["Core", "scramble"]);
        f.refused(APPEND, turn_of(phase), code::NAMED_OBJECT_INVALID, &["Core", "scramble"]);
        let add = json::object([("macro", pin.clone()), ("phase", text(phase))]);
        f.refused(MACRO_ADD_ROW, add, code::NAMED_OBJECT_INVALID, &["Core", "scramble"]);
        f.refused(EDIT, edit(phase, recipe(&[5])), code::NAMED_OBJECT_INVALID, &["Core", "scramble"]);
    }
    let refused = f.call(MACRO_SAVE_ROW, saved("solving/draft/core")).status;
    assert_eq!(refused.code(), Some(code::NAMED_OBJECT_INVALID), "{refused:?}");
    let preview = f.preview(solving::draft_ref());
    let part = json::object([("preview", Value::Int(preview as i64)), ("first", Value::Int(20))]);
    let part = json::object([("draft", json::object([("part", part)]))]);
    assert_eq!(f.call("operation.preview", part).status.code(), Some(code::ARGUMENT_FORM), "a part of a scramble");
    assert_eq!(f.letters("Core"), word);

    // The solver may take it away, and an empty edit elsewhere changes nothing.
    f.done(EDIT, clear("Prepare"));
    f.done(EDIT, clear("Core"));
    f.done(EDIT, edit("Core", recipe(&[5])));
    assert_eq!(f.letters("Core"), [5]);
}

/// A practice copy is made beside the work, so its making is no step of a running recording: a playback makes no copy.
#[test]
fn a_recording_leaves_the_making_of_a_practice_copy_out() {
    let mut f = fixture();
    f.layer.set_recorder(Box::new(MemoryRecorder::new())).unwrap();
    f.done(RECORDING_START_ROW, json::object([("name", text("r"))]));
    let copy = json::object([("session", text("copy")), ("fixture", text("start")), ("confirm", Value::Bool(true))]);
    f.call("session.practice", copy);
    f.done(RECORDING_STOP_ROW, json::object([("recording", text("r"))]));
    let recording = f.layer.recording("r").unwrap();
    assert!(recording.steps.is_empty(), "{:?}", recording.steps);
}

/// 2. A running recording keeps the solver's own work and leaves the scramble out, as 0.4 left it out of a macro.
#[test]
fn a_recording_leaves_the_scramble_out() {
    let mut f = fixture();
    f.layer.set_recorder(Box::new(MemoryRecorder::new())).unwrap();
    f.done(RECORDING_START_ROW, json::object([("name", text("r"))]));
    f.stage(3, 40, "Core");
    let preview = f.preview(solving::draft_ref());
    f.execute(preview);
    f.done(EDIT, clear("Core"));
    f.commit(&[8, -10]);
    f.done(RECORDING_STOP_ROW, json::object([("recording", text("r"))]));
    let recording = f.layer.recording("r").unwrap();
    let rows: Vec<&str> = recording.steps.iter().map(|step| &*step.row).collect();
    assert!(!rows.contains(&SCRAMBLE), "{rows:?}");
    let count = |of: &str| rows.iter().filter(|row| **row == of).count();
    assert_eq!((count("operation.preview"), count("operation.execute")), (1, 1), "{rows:?}");
    f.done(RECORDING_CONVERT_ROW, json::object([("recording", text("r")), ("target", text("draft"))]));
    let draft = f.layer.record("draft/recording/r").and_then(|value| value.operation());
    assert_eq!(draft, Some(vec![8, -10]));
}

/// 3. Every letter is a legal turn and there are as many as were asked for, the same ones from the same seed on every
/// machine; the digests are of the words that another implementation of the written rule gives.
#[test]
fn the_letters_are_legal_and_the_same_everywhere() {
    let known = [
        (0, "131fe177b868b783767a962fc193dfdf26d5d8ac056863f09de5636b1fa75250"),
        (47, "bea5602f9d73c1f891b219d5c616bab984394e0463653e343d3c282a994bb64b"),
        (i64::MAX, "1f47aebea0dfee86fe23cdba8cd3b6be29a204811813f2c19a717d70bd3cc8fe"),
    ];
    let mut f = fixture();
    let mut met = BTreeSet::new();
    for (seed, digest) in known {
        let word = f.stage(seed, 10_000, "Core");
        assert_eq!((word.len(), sha(&word)), (10_000, digest.to_owned()), "seed {seed}");
        assert!(word.iter().all(|m| (1..=1200).contains(&m.abs()) && (m.abs() % 2 == 0 || *m > 0)), "a legal turn");
        assert!(word.windows(2).all(|two| two[0].abs() != two[1].abs()), "a turn that only undoes or repeats");
        met.extend(word.iter().map(|m| m.abs()));
        f.done(EDIT, clear("Core"));
        // A shorter word is the beginning of the longer one.
        assert_eq!(f.stage(seed, 1, "Core"), word[..1]);
        f.done(EDIT, clear("Core"));
    }
    assert_eq!(met.len(), 1200, "every generator turns up");
}

/// 3. What is not a length or a seed is refused in words; nothing is cut, rounded or read as another number.
#[test]
fn a_length_or_a_seed_is_never_bent() {
    let mut f = fixture();
    let ten = || Value::Int(10);
    for length in [Value::Int(0), Value::Int(-1), Value::Int(10_001), text("10"), Value::Number("10.5".into())] {
        let args = scramble(Value::Int(1), length, "Core");
        f.refused(SCRAMBLE, args, code::ARGUMENT_FORM, &["1 to 10,000 turns"]);
    }
    for seed in [Value::Int(-1), text("7"), Value::Number("9223372036854775808".into()), Value::Bool(true)] {
        f.refused(SCRAMBLE, scramble(seed, ten(), "Core"), code::ARGUMENT_FORM, &["seed", "9223372036854775807"]);
    }
    f.refused(SCRAMBLE, scramble(Value::Int(1), ten(), "core"), code::ARGUMENT_FORM, &["Prepare, Core or Cleanup"]);

    // None given: 1,000 turns from a seed of 32 bits that the record says.
    let mut seeds = BTreeSet::new();
    for _ in 0..3 {
        f.done(SCRAMBLE, scramble(Value::Null, Value::Null, "Core"));
        let parts = f.layer.draft_phases()[1].parts.clone();
        let made = parts[0].get("scramble").unwrap();
        let seed = made.get("seed").and_then(Value::as_i64).unwrap();
        assert!((0..1 << 32).contains(&seed), "{seed}");
        assert_eq!(made.get("length"), Some(&Value::Int(1_000)));
        let word = f.letters("Core");
        f.done(EDIT, clear("Core"));
        assert_eq!(f.stage(seed, 1_000, "Core"), word, "the seed that it says gives the same word");
        f.done(EDIT, clear("Core"));
        seeds.insert(seed);
    }
    assert_eq!(seeds.len(), 3, "a seed of its own each time");
}

/// 4. The commit says that it is a scramble, who made it, and the seed and the length; after a restart too, and also when
/// the notes beside the journal are lost.
#[test]
fn a_scramble_is_never_told_as_the_solver_s_turns() {
    let mut f = fixture();
    f.stage(7, 25, "Core");
    let preview = f.preview(solving::draft_ref());
    let said = f.layer.preview().unwrap().effect_json();
    assert_eq!(said.get("origin"), Some(&origin(7, 25)), "the preview");
    let order = f.execute(preview);
    let expected = ("operation.execute".to_owned(), Caller::Shell.to_json().canonical(), origin(7, 25));
    assert_eq!(told(&f.layer, order), expected);
    let committed = f.layer.store().log.last().unwrap();
    assert!(committed.block.is_none(), "no block says that the solver wrote it");
    f.done(EDIT, clear("Core"));
    let mine = f.commit(&[8, -10]);
    assert_eq!(told(&f.layer, mine).2.get("kind"), Some(&text("typed")));

    let mut bare = f.layer.store().clone();
    assert_eq!(told(&reopen(bare.clone()), order), expected, "after a restart");
    bare.notes.clear();
    let bare = reopen(bare);
    assert_eq!(bare.recovery(), None);
    assert_eq!(told(&bare, order), expected, "without the notes");
    assert_eq!(told(&bare, mine).2, Value::Null, "of the solver's own word nothing is guessed");
}

/// 4. A journal whose scramble is not one that the row writes is not opened as if it were.
#[test]
fn a_damaged_scramble_is_not_replayed() {
    let mut f = fixture();
    f.done(EDIT, edit("Prepare", recipe(&[5])));
    f.done(EDIT, clear("Prepare"));
    f.stage(7, 3, "Core");
    let store = f.layer.store().clone();
    assert_eq!(reopen(store.clone()).recovery(), None);
    let part = |length: i64, seed: i64, letters: &[i64]| {
        let letters = Value::Array(letters.iter().copied().map(Value::Int).collect());
        let made = [("generator", text("g")), ("length", Value::Int(length)), ("seed", Value::Int(seed))];
        json::object([("letters", letters), ("scramble", json::object(made))])
    };
    let written = |parts: Vec<Value>, row: &str| {
        let payload = json::object([("parts", Value::Array(parts))]);
        let digest = sha256_hex(payload.canonical().as_bytes());
        (payload, format!("{row}/solving/draft/core/{digest}"))
    };
    let opens = |parts: Vec<Value>, row: &str, draft_empty: bool| {
        let mut other = store.clone();
        if !draft_empty {
            // The phase of the earlier edit stays full: its clearing is one more of the same letters.
            let value = other.log[1].record.clone();
            other.log[2].record = value;
        }
        let tx = other.log.last_mut().unwrap();
        let value = tx.record.as_mut().unwrap().value.as_mut().unwrap();
        (value.payload, value.provenance) = written(parts, row);
        tx.row = row.to_owned();
        reopen(other).recovery().is_none()
    };
    assert!(opens(vec![part(2, 0, &[5, 8])], SCRAMBLE, true), "a generator of a later version is only named");
    assert!(!opens(vec![part(2, 0, &[5, 8])], SCRAMBLE, false), "the draft held turns");
    assert!(!opens(vec![part(3, 0, &[5, 8])], SCRAMBLE, true), "shorter than it says");
    assert!(!opens(vec![part(2, -1, &[5, 8])], SCRAMBLE, true), "no seed");
    assert!(!opens(vec![part(2, 0, &[5, 1201])], SCRAMBLE, true), "no turn");
    assert!(!opens(vec![part(0, 0, &[])], SCRAMBLE, true), "no letter");
    assert!(!opens(vec![], SCRAMBLE, true), "no scramble");
    assert!(!opens(vec![part(1, 0, &[5]), part(1, 0, &[8])], SCRAMBLE, true), "two of them");
    assert!(!opens(vec![json::object([("letters", Value::Array(vec![Value::Int(5)]))])], SCRAMBLE, true), "typed");
    assert!(!opens(vec![part(2, 0, &[5, 8])], EDIT, true), "a scramble that another row wrote");
}

/// 5. The commit begins a mixed solve and its undo goes back to the solve before it; a later scramble on a mixed puzzle
/// leaves an earlier finished solve as it was.
#[test]
fn the_undo_of_a_scramble_and_a_second_one_lose_no_solve() {
    let mut f = fixture();
    let new = f.solve();
    assert_eq!(new.1, SolveStart::AtHome);
    let word = f.stage(7, 12, "Core");
    assert_eq!(f.solve(), new, "staged only");
    let preview = f.preview(solving::draft_ref());
    let begun = f.execute(preview);
    assert_eq!(f.solve(), (begun, SolveStart::Mixed));
    f.step(Direction::Undo);
    assert_eq!(f.solve(), new, "undone");
    f.step(Direction::Redo);
    assert_eq!(f.solve(), (begun, SolveStart::Mixed));

    let back: Vec<i64> = word.iter().rev().map(|&m| if m % 2 == 0 { -m } else { m }).collect();
    let end = f.commit(&back);
    let earned = f.layer.position().moments;
    assert_eq!(earned.last().map(|moment| moment.kind), Some(MomentKind::Complete));
    assert!(earned.iter().all(|moment| moment.entry == end), "{earned:?}");

    f.done(EDIT, clear("Core"));
    f.commit(&[5, 9]);
    f.stage(8, 12, "Cleanup");
    let preview = f.preview(solving::draft_ref());
    let second = f.execute(preview);
    assert_eq!(f.solve(), (second, SolveStart::Mixed));
    assert_eq!(f.layer.position().moments, earned, "the finished solve");
    let again = reopen(f.layer.store().clone());
    assert_eq!((again.completion().solve, again.position().moments), (second, earned.clone()));
    f.step(Direction::Undo);
    assert_eq!((f.solve().0, f.layer.position().moments), (begun, earned));
}

/// 5. A scramble is undone only as a whole, as it is committed: with a part of it left, its solve would be an easier one
/// that nobody scrambled. This holds after an undo and a redo, after a restart, and without the notes.
#[test]
fn a_part_of_a_scramble_is_never_undone() {
    let mut f = fixture();
    let new = f.solve();
    f.stage(7, 12, "Core");
    let preview = f.preview(solving::draft_ref());
    let order = f.execute(preview);
    f.undone_only_whole(order, 12, "committed");
    f.step(Direction::Undo);
    assert_eq!(f.solve(), new);
    f.step(Direction::Redo);
    f.undone_only_whole(order, 12, "redone");
    f.done(EDIT, clear("Core"));
    f.undone_only_whole(order, 12, "its phase cleared");

    let mut bare = f.layer.store().clone();
    bare.notes.clear();
    for (store, tag) in [(f.layer.store().clone(), "opened again"), (bare, "without the notes")] {
        let mut again = equip(reopen(store));
        assert_eq!(again.layer.recovery(), None, "{tag}");
        again.undone_only_whole(order, 12, tag);
        // The solver's own word is still taken back turn by turn, and behind it the scramble stands as before.
        let mine = again.commit(&[8, -10]);
        again.done(PARTIAL_UNDO_ROW, part_of(mine, 1));
        (0..2).for_each(|_| _ = again.step(Direction::Undo)); // the partial undo and the word
        again.undone_only_whole(order, 12, tag);
        again.draft_back(); // the clearing
        again.undone_only_whole(order, 12, tag);
        again.step(Direction::Undo);
        assert_eq!(again.solve(), new, "{tag}: undone whole");
    }
}

/// 5. No program has written a journal in which a part of a scramble is undone, so such a journal is damaged.
#[test]
fn a_journal_that_undoes_a_part_of_a_scramble_is_not_replayed() {
    // The last action takes back the last turn of the word before it, first as a word of its own.
    let opens = |scrambled: bool| {
        let mut f = fixture();
        let word = f.stage(7, 3, "Core");
        if scrambled {
            let preview = f.preview(solving::draft_ref());
            f.execute(preview);
        } else {
            f.done(EDIT, clear("Core"));
            f.commit(&word);
        }
        f.commit(&[-word[2]]);
        let mut store = f.layer.store().clone();
        assert_eq!(reopen(store.clone()).recovery(), None, "as it was written");
        let last = store.log.last_mut().unwrap();
        (last.row, last.block, last.blocks) = (PARTIAL_UNDO_ROW.to_owned(), None, Vec::new());
        store.notes.clear();
        let again = reopen(store);
        (again.recovery().map(|error| error.code), again.position().order)
    };
    let (typed, scrambled) = (opens(false), opens(true));
    assert_eq!(typed.0, None, "a word of the solver's own");
    assert_eq!(scrambled.0, Some(code::UNADMITTED_JOURNAL_ACTION), "the scramble");
    assert_eq!(scrambled.1, 3, "the scramble itself stands");
}

/// 6. A scramble that would move a locked orbit is refused as any word is, and nothing moves.
#[test]
fn a_scramble_never_moves_a_locked_orbit() {
    let mut f = fixture();
    f.done("protection.orbit.set", json::object([("orbits", Value::Array(vec![Value::Int(0)]))]));
    let word = f.stage(7, 200, "Core");
    let status = f.call("operation.preview", json::object([("draft", solving::draft_ref())])).status;
    let Status::Running(id) = status else { panic!("{status:?}") };
    f.layer.run_jobs();
    let _ = f.frames.present(&mut f.shell, &mut f.layer, id);
    let status = f.call("operation.execute", json::object([("preview", Value::Int(id as i64))])).status;
    assert_eq!(status.code(), Some("KN2:protection.orbit_would_move"), "{status:?}");
    assert_eq!(f.layer.snapshot().digest(), model().0.solved().digest());
    assert_eq!(f.letters("Core"), word, "the word stays for the solver");
}

/// With Jumble on the row is refused in words of its own.
#[test]
fn with_jumble_on_there_is_no_retained_scramble() {
    let mut f = fixture();
    let revision = f.layer.revision().to_json();
    f.done(JUMBLE_ON_ROW, json::object([("revision", revision)]));
    let args = scramble(Value::Int(1), Value::Int(10), "Core");
    f.refused(SCRAMBLE, args, code::RETAINED_TOOL_NEEDS_JUMBLE_OFF, &["scramble", "Jumble off"]);
    let write = [("payload", moves(&[1])), ("provenance", text("block")), ("record", text("solving/draft/core"))];
    assert!(matches!(f.call(RECORD_ROW, json::object(write)).status, Status::Refused(_)));
}

/// K2, the draft route. Never: the draft route stays on when the solve is another. The commit of a scramble begins a solve,
/// and its undo goes back to the one before: turns go to the puzzle from the same command on, until the solver chooses the
/// draft again.
#[test]
fn another_solve_takes_the_route_back_to_the_puzzle() {
    use c600_command::keys::Destination::{Draft, Live};
    let mut f = fixture();
    let to_draft = |f: &mut Fixture| {
        let args = json::object([("destination", text("draft")), ("phase", text("Core"))]);
        assert!(matches!(f.call("input.destination.set", args).status, Status::Accepted));
        assert_eq!((f.shell.route().destination, f.shell.route().phase), (Draft, "Core"));
    };
    to_draft(&mut f);
    f.stage(7, 20, "Prepare");
    let before = f.solve().0;
    let preview = f.preview(solving::draft_ref());
    assert_eq!(f.shell.route().destination, Draft, "a preview is no other solve");
    f.execute(preview);
    assert_ne!(f.solve().0, before);
    assert_eq!((f.shell.route().destination, f.shell.route().phase), (Live, "Core"));
    f.done(EDIT, clear("Prepare"));
    to_draft(&mut f);
    f.done(APPEND, turn_of("Core"));
    assert_eq!(f.shell.route().destination, Draft, "nor is a turn of the draft");
    for _ in 0..2 {
        f.draft_back();
        assert_eq!(f.shell.route().destination, Draft);
    }
    f.step(Direction::Undo);
    assert_eq!(f.shell.route().destination, Live);
    assert_eq!(f.solve().0, before);
}

/// What `action` gives for the entry `order`, or for the entries `from` to `order`.
fn action_of(f: &mut Fixture, action: &str, order: u64, from: Option<u64>) -> Value {
    let page = history(&f.layer);
    let at = page.get("reading").unwrap().clone();
    let asked = [("history", text("moves")), ("at", at), ("entry", Value::Int(order as i64)), ("action", text(action))];
    let Value::Object(mut asked) = json::object(asked) else { unreachable!() };
    asked.extend(from.map(|from| ("from".to_owned(), Value::Int(from as i64))));
    f.layer.history_action(&Value::Object(asked)).unwrap()
}

/// Never: a scramble's turns, or a part of them, become a macro. Not from the history, alone or among the solver's
/// turns, not as a copy of its word, not as a part of it forwards or undone, and not by way of a phase, also in the next
/// opening. The solver's own turns do.
#[test]
fn no_turns_of_a_scramble_become_a_macro() {
    let mut f = fixture();
    let own = f.commit(&[5, 6, 7]);
    let word = f.stage(11, 60, "Core");
    let preview = f.preview(solving::draft_ref());
    let mixed = f.execute(preview);
    f.done(EDIT, clear("Core"));
    let after = f.commit(&[8, 9, 10, 12]);
    let opening = after + 1;

    let save =
        |name: &str, word: Value| json::object([("name", text(name)), ("confirm", Value::Bool(true)), ("word", word)]);
    let entries = |first: u64, last: u64| {
        let bounds = [("first", Value::Int(first as i64)), ("last", Value::Int(last as i64))];
        json::object([("history", json::object(bounds))])
    };
    let hint = |f: &Fixture, order: u64| {
        let page = history(&f.layer);
        entry_of(&page, order).get("actions").unwrap().get("save").unwrap().clone()
    };
    let undone: Vec<i64> = word.iter().rev().map(|letter| -letter).collect();
    let among = [&[5, 6][..], &word[20..30], &[7]].concat();
    let every_way = |f: &mut Fixture| {
        assert!(hint(f, mixed).get("unavailable").is_some(), "the scramble's entry offers it");
        assert!(hint(f, after).get("unavailable").is_none(), "the solver's own entry does not");
        for (last, from) in [(mixed, None), (after, Some(mixed)), (after, Some(own)), (mixed, Some(own))] {
            let said = action_of(f, "save", last, from);
            assert!(said.get("unavailable").is_some(), "{from:?} to {last}: {said:?}");
            let press = f.call(MACRO_SAVE_ROW, save("x", entries(from.unwrap_or(last), last))).status;
            assert_eq!(press.code(), Some(code::NAMED_OBJECT_INVALID), "{from:?} to {last}: {press:?}");
        }
        let copy = action_of(f, "copy", mixed, None);
        for (what, word) in [
            ("a copy", copy),
            ("its beginning", recipe(&word[..20])),
            ("its middle", recipe(&word[17..22])),
            ("three of its turns", recipe(&word[40..43])),
            ("it, undone", recipe(&undone)),
            ("a part, undone", recipe(&undone[3..9])),
            ("a part among other turns", recipe(&among)),
        ] {
            let press = f.call(MACRO_SAVE_ROW, save("x", word.clone())).status;
            assert_eq!(press.code(), Some(code::NAMED_OBJECT_INVALID), "{what}: {press:?}");
            f.done(EDIT, edit("Core", word));
            let phase = json::object([("record", text("solving/draft/core"))]);
            let press = f.call(MACRO_SAVE_ROW, save("x", phase)).status;
            assert_eq!(press.code(), Some(code::NAMED_OBJECT_INVALID), "{what}, by a phase: {press:?}");
            f.done(EDIT, clear("Core"));
        }
        assert!(f.layer.record("macro/x").is_none());
    };
    every_way(&mut f);
    f.done(MACRO_SAVE_ROW, save("own", entries(after, after)));
    f.done(MACRO_SAVE_ROW, save("typed", recipe(&[5, 6, 7])));
    let mut again = equip(reopen(f.layer.store().clone()));
    assert!(again.layer.recovery().is_none());
    every_way(&mut again);
    // Undone, and with another one staged and taken away, it is still a scramble.
    f.step(Direction::Undo);
    let staged = f.stage(12, 30, "Prepare");
    f.done(EDIT, clear("Prepare"));
    let press = f.call(MACRO_SAVE_ROW, save("x", recipe(&staged[4..12]))).status;
    assert_eq!(press.code(), Some(code::NAMED_OBJECT_INVALID), "one that was never committed: {press:?}");
    assert!(opening > after);
}

/// Never: the start of a solve, a reset or an import is saved as the solver's macro, alone or in a row of entries.
#[test]
fn no_start_and_no_reset_is_saved_as_a_macro() {
    let mut f = fixture();
    let opening = f.layer.position().order;
    let first = f.commit(&[5, 6, 7]);
    let reset = f.session("session.reset");
    let last = f.commit(&[8]);
    for (from, to) in [(opening, opening), (opening, first), (reset, reset), (first, last), (reset, last)] {
        let bounds = [("first", Value::Int(from as i64)), ("last", Value::Int(to as i64))];
        let word = json::object([("history", json::object(bounds))]);
        let args = json::object([("name", text("x")), ("confirm", Value::Bool(true)), ("word", word)]);
        let press = f.call(MACRO_SAVE_ROW, args).status;
        assert_eq!(press.code(), Some(code::NAMED_OBJECT_INVALID), "{from} to {to}: {press:?}");
        let said = action_of(&mut f, "save", to, (from < to).then_some(from));
        assert!(said.get("unavailable").is_some(), "{from} to {to}: {said:?}");
    }
}
