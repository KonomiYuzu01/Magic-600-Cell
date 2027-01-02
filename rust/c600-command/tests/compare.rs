//! K2 P6.22 to P6.24: what the engine says of the solver's own macros (`macro.compare`, `macro.library.check`,
//! `macro.reference.check`), and the word that they keep as their reference (`reference.set`). Each case that must never
//! happen is a test of its own. The certificate (P6.25) is in `c600-session/tests/certificate.rs`, where a file is written.
//!
//! Source fixtures, the full kernel, the exact model and the pinned I_a menu; no Windows evidence.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::{Arc, Mutex, OnceLock};

use c600_command::layer::compare::{COMPARE, LIBRARY, MACROS, VARIANT};
use c600_command::layer::reference::{RECORD, SET, TURNS};
use c600_command::macros::{Alphabet, literal_digest, macro_record};
use c600_command::{
    Caller, CancelReason, CommandLayer, Completion, CompletionKind, Direction, Error, HeadlessFrames, Invocation,
    MACRO_SAVE_ROW, MemoryStore, Overlay, Provenance, RECORD_ROW, Receipt, RecordValue, Secret, Shell, Status, Table,
    Transaction, code,
};
use c600_digest::sha256;
use c600_jumble::Context;
use c600_jumble::twist::Menu;
use c600_kernel::json::{self, Value};
use c600_kernel::{Effect, Kernel};
use c600_run::boundary::{Pins, Store as Kept, admit_preview};
use c600_run::provenance::{self, Author, Json, Pin, Producer, Profile};

const SECRET: [u8; 32] = [7; 32];
const CREATE: &str = "macro.variant.create";
const SOCKETS: &str = "macro.socket.set";
/// An orbit with short stars.
const O6: i64 = 6;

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
    Pin::of("fixture-1", b"p6-g fixture capability contract 1\n")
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

/// A `MacroRevisionRef`.
fn revision(name: &str, version: i64) -> Value {
    json::object([("record", text(&macro_record(name))), ("version", Value::Int(version))])
}

fn macros(named: impl IntoIterator<Item = Value>) -> Value {
    json::object([("macros", list(named))])
}

/// The first versions of the macros `names`.
fn first(names: &[&str]) -> Value {
    macros(names.iter().map(|name| revision(name, 1)))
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

fn word(word: Value) -> Value {
    json::object([("word", word)])
}

fn history(first: i64, last: i64) -> Value {
    json::object([("history", json::object([("first", Value::Int(first)), ("last", Value::Int(last))]))])
}

fn at<'a>(value: &'a Value, path: &str) -> &'a Value {
    path.split('.').fold(value, |at, key| {
        let found = match at {
            Value::Array(items) => key.parse::<usize>().ok().and_then(|n| items.get(n)),
            _ => at.get(key),
        };
        found.unwrap_or_else(|| panic!("no `{path}` in {}", value.canonical()))
    })
}

fn items(value: &Value) -> &[Value] {
    value.as_array().unwrap()
}

fn members(value: &Value) -> Vec<&str> {
    value.as_object().unwrap().keys().map(String::as_str).collect()
}

fn truth(value: &Value) -> bool {
    match value {
        Value::Bool(truth) => *truth,
        other => panic!("no truth: {}", other.canonical()),
    }
}

/// What the kernel finds by playing `turns` one after the other, apart from the way that the rows take.
fn replayed(turns: &[i64]) -> Effect {
    let kernel = &model().0;
    kernel.effect_by_replay(&kernel.recipe(at(&recipe(turns), "recipe")).unwrap()).unwrap()
}

/// The letters of a star of orbit 6, which moves other orbits too.
fn star() -> Vec<i64> {
    let kernel = &model().0;
    let star = [("kind", text("star")), ("node", Value::Int(3)), ("orbit", Value::Int(O6)), ("sign", Value::Int(1))];
    kernel.letters(&kernel.recipe(&list([json::object(star)])).unwrap()).unwrap().into_iter().map(i64::from).collect()
}

// ----- the session -----

struct Fixture {
    layer: CommandLayer,
    shell: Shell,
    frames: HeadlessFrames,
}

fn fixture() -> Fixture {
    let kernel = model().0.clone();
    let (start, protected) = (kernel.solved(), kernel.protected_set(&[]).unwrap());
    let (table, store) = (Table::h08().with_drafts(), MemoryStore::default());
    let mut layer = CommandLayer::new(kernel, table, Secret::fixed(SECRET), store, "solve", start, protected);
    layer.pin_menu(model().1.clone(), menu()).unwrap();
    layer.set_provenance(Box::new(Reader::default()));
    Fixture { layer, shell: Shell::new(Secret::fixed(SECRET), "shell"), frames: HeadlessFrames::new() }
}

fn open(store: MemoryStore) -> CommandLayer {
    let (table, secret) = (Table::h08().with_drafts(), Secret::fixed(SECRET));
    CommandLayer::open_with_menu(model().0.clone(), table, secret, store, model().1.clone(), menu()).unwrap()
}

impl Fixture {
    fn call(&mut self, row: &str, args: Value) -> Receipt {
        self.shell.invoke(&mut self.layer, row, args).unwrap()
    }

    fn done(&mut self, row: &str, args: Value) {
        let answer = self.call(row, args);
        assert!(matches!(answer.status, Status::Completed(_) | Status::Committed(_)), "{row}: {:?}", answer.status);
    }

    fn save(&mut self, name: &str, word: Value) {
        let args = [("confirm", Value::Bool(true)), ("name", text(name)), ("word", word)];
        self.done(MACRO_SAVE_ROW, json::object(args));
    }

    fn saved(&mut self, name: &str, turns: &[i64]) {
        self.save(name, recipe(turns));
    }

    fn sockets(&mut self, of: Value, sockets: &str) {
        let sockets = json::parse(sockets.as_bytes()).unwrap();
        self.done(SOCKETS, json::object([("macro", of), ("sockets", sockets)]));
    }

    /// Keeps `turns` as a record of a program of `author`, and that as a macro.
    fn program(&mut self, name: &str, turns: &[i64], author: Author) {
        let args = [("payload", letters(turns)), ("provenance", text(&program(author))), ("record", text(name))];
        self.done(RECORD_ROW, json::object(args));
        self.save(name, json::object([("record", text(name))]));
    }

    fn settled(&self, press: &Receipt) -> Status {
        self.layer.outcome(&press.command, &press.request).unwrap().status
    }

    fn running(&mut self, row: &str, args: Value) -> (Receipt, u64) {
        let press = self.call(row, args);
        let Status::Running(job) = press.status else { panic!("{row}: {:?}", press.status) };
        (press, job)
    }

    /// Presses `row` and lets its job run: the answer, which the receipt names.
    fn asked(&mut self, row: &str, args: Value) -> Value {
        let (press, job) = self.running(row, args);
        self.layer.run_jobs();
        let (of, answer) = self.layer.macro_checked(job).unwrap_or_else(|| panic!("{row}: {:?}", self.settled(&press)));
        assert_eq!(of, row);
        let answer = answer.clone();
        let Status::Completed(Completion { kind: CompletionKind::Query, result: Some(result), .. }) =
            self.settled(&press)
        else {
            panic!("{row}: {:?}", self.settled(&press))
        };
        assert_eq!((result.job, result.digest), (Some(job), c600_command::digest(&answer)));
        answer
    }

    /// What may not change by a question: the revision, the records and the journal.
    fn stands(&self) -> (String, usize, usize) {
        (self.layer.revision().to_json().canonical(), self.layer.records().len(), self.layer.store().log.len())
    }

    /// Refused beforehand and at the press with the same code, and nothing is written and no job waits.
    fn refused(&mut self, row: &str, args: Value, expected: &str) {
        let before = self.stands();
        let beforehand = self.layer.availability_for(row, &args).map_err(|error| error.code);
        assert_eq!(beforehand, Err(expected), "{row} {}", args.canonical());
        let answer = self.call(row, args);
        assert_eq!(answer.status.code(), Some(expected), "{row}: {:?}", answer.status);
        assert_eq!((self.stands(), self.layer.live_jobs().len()), (before, 0));
    }

    /// Admitted, and then failed by what the macro itself says.
    fn failed(&mut self, row: &str, args: Value, expected: &str) {
        let (press, job) = self.running(row, args);
        self.layer.run_jobs();
        assert_eq!(self.settled(&press).code(), Some(expected), "{row}: {:?}", self.settled(&press));
        assert!(self.layer.macro_checked(job).is_none());
    }

    fn step(&mut self, direction: Direction) {
        let hint = self.layer.desk_hint(direction).unwrap();
        let row = if direction == Direction::Undo { "desk.undo" } else { "desk.redo" };
        self.done(row, json::object([("hint", hint.to_json())]));
    }

    fn previewed(&mut self, turns: &[i64]) -> u64 {
        let (_, id) = self.running("operation.preview", json::object([("draft", recipe(turns))]));
        self.layer.run_jobs();
        id
    }

    /// Previews and commits `turns`; the number of the step.
    fn executed(&mut self, turns: &[i64]) -> i64 {
        let id = self.previewed(turns);
        self.frames.present(&mut self.shell, &mut self.layer, id).unwrap();
        let done = self.call("operation.execute", json::object([("preview", Value::Int(id as i64))]));
        let Status::Committed(_) = done.status else { panic!("{:?}", done.status) };
        self.layer.store().log.last().unwrap().order as i64
    }

    /// Writes the record of the macro `name` as `change` makes it, which no journal that opens gives.
    fn damaged(&mut self, name: &str, change: impl FnOnce(&mut BTreeMap<String, Value>)) -> Value {
        let value = self.layer.record(&macro_record(name)).unwrap();
        let Value::Object(mut fields) = value.payload.clone() else { unreachable!() };
        change(&mut fields);
        let value = RecordValue { payload: Value::Object(fields), provenance: value.provenance.clone() };
        self.layer.fault_replace_record(&macro_record(name), value);
        revision(name, self.layer.records()[&macro_record(name)].version as i64)
    }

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

    fn kept(&self) -> Value {
        at(&self.layer.reference_word(), "reference").clone()
    }
}

/// The fields of a macro with the turns `turns`: everything in them fits together.
fn with_turns(fields: &mut BTreeMap<String, Value>, turns: &[i64]) {
    fields.insert("letters".into(), letters(turns));
    fields.insert("length".into(), Value::Int(turns.len() as i64));
    fields.insert("literal".into(), text(&literal_digest(Alphabet::Full, turns)));
}

// ----- two macros side by side -----

/// Never: two macros are said to have the same effect when one sticker goes another way. Turns that differ may have it, and
/// equal orbits, counts and numbers of turns do not. What the rows say is what a replay of the two words finds, in the whole
/// and in each orbit.
#[test]
fn the_same_effect_is_only_said_where_every_sticker_agrees() {
    let mut f = fixture();
    let star = star();
    let words: [(&str, Vec<i64>); 7] = [
        ("turn", vec![6]),
        ("back", vec![-6]),
        ("around", vec![6, 7, -7]),
        ("elsewhere", vec![6, 300]),
        ("star", star.clone()),
        ("star and turn", [&star[..], &[6]].concat()),
        ("half", vec![5]),
    ];
    words.iter().for_each(|(name, turns)| f.saved(name, turns));
    // An odd turn is a half turn, and its own inverse. An even one is a third.
    f.saved("other half", &[-5]);
    let words: Vec<(&str, Vec<i64>)> = words.into_iter().chain([("other half", vec![-5])]).collect();
    let (places, orbits) = (model().0.slot_positions(), model().0.position_orbits());
    let (mut said, mut partly) = (Vec::new(), 0);
    for (one, first) in &words {
        for (other, second) in words.iter().filter(|(other, _)| other != one) {
            let answer = f.asked(COMPARE, macros([revision(one, 1), revision(other, 1)]));
            let what = format!("{one} and {other}");
            let played = [replayed(first), replayed(second)];
            let pairs = |of: usize, orbit: Option<i64>| -> Vec<(i32, i32)> {
                let all = played[of].source().iter().copied().zip(played[of].destination().iter().copied());
                let inside = |slot: i32| i64::from(orbits[places[slot as usize] as usize]);
                all.filter(|(from, _)| orbit.is_none_or(|orbit| inside(*from) == orbit)).collect()
            };
            let back = |orbit| {
                let mut back: Vec<_> = pairs(1, orbit).into_iter().map(|(from, to)| (to, from)).collect();
                back.sort_unstable();
                back == pairs(0, orbit)
            };
            let same = pairs(0, None) == pairs(1, None);
            assert_eq!(truth(at(&answer, "same_effect")), same, "{what}");
            assert_eq!(truth(at(&answer, "undoes")), back(None), "{what}");
            assert_eq!(truth(at(&answer, "same_turns")), first == second, "{what}");
            for (at_, (name, turns)) in [(one, first), (other, second)].into_iter().enumerate() {
                let row = at(&answer, &format!("macros.{at_}"));
                assert_eq!(at(row, "macro"), &revision(name, 1), "{what}");
                assert_eq!(at(row, "turns").as_i64(), Some(turns.len() as i64), "{what}");
                assert_eq!(at(row, "literal").as_str(), Some(&*played[at_].expansion_sha256), "{what}");
                assert_eq!(at(row, "net_sha256").as_str(), Some(&*played[at_].net_sha256), "{what}");
                let told: Vec<[i64; 3]> = items(at(row, "support"))
                    .iter()
                    .map(|row| ["orbit", "pieces", "stickers"].map(|name| at(row, name).as_i64().unwrap()))
                    .collect();
                let found: Vec<[i64; 3]> = played[at_]
                    .support
                    .iter()
                    .map(|row| [row.orbit as i64, row.pieces as i64, row.stickers as i64])
                    .collect();
                assert_eq!(told, found, "{what}");
            }
            let mut moved: Vec<i64> = played.iter().flat_map(|one| &one.support).map(|row| row.orbit.into()).collect();
            moved.sort_unstable();
            moved.dedup();
            let by_orbit = items(at(&answer, "orbits"));
            assert_eq!(by_orbit.iter().map(|row| at(row, "orbit").as_i64().unwrap()).collect::<Vec<_>>(), moved);
            for row in by_orbit {
                let orbit = at(row, "orbit").as_i64();
                let agrees = pairs(0, orbit) == pairs(1, orbit);
                assert_eq!(truth(at(row, "same")), agrees, "{what}, {orbit:?}");
                assert_eq!(truth(at(row, "undoes")), back(orbit), "{what}, {orbit:?}");
                partly += usize::from(agrees && !same);
            }
            if same {
                said.push(what);
            }
        }
    }
    let expected = ["turn and around", "around and turn", "half and other half", "other half and half"];
    assert_eq!(said, expected);
    assert!(partly > 0, "two macros that agree in one orbit and not in the whole are among them");
}

/// Never: a member that ranks, scores, chooses or recommends, or an order of the two but the solver's. Each macro has its
/// sockets beside it in the solver's order, and one without them an empty list.
#[test]
fn a_comparison_has_two_columns_and_no_winner() {
    let mut f = fixture();
    f.saved("long", &[1, 3, 5, 7]);
    f.saved("short", &[1]);
    let sockets = r#"[{"slot": "target"}, {"name": "times", "slot": "value", "type": "Nat"}, {"slot": "buffer_a"}]"#;
    f.sockets(revision("long", 1), sockets);
    for names in [["long", "short"], ["short", "long"]] {
        let answer = f.asked(COMPARE, first(&names));
        assert_eq!(members(&answer), ["macros", "orbits", "same_effect", "same_turns", "undoes"]);
        assert_eq!(members(at(&answer, "orbits.0")), ["orbit", "same", "undoes"]);
        for (place, name) in names.into_iter().enumerate() {
            let row = at(&answer, &format!("macros.{place}"));
            assert_eq!(
                members(row),
                [
                    "literal",
                    "macro",
                    "moved_pieces",
                    "moved_stickers",
                    "name",
                    "net_sha256",
                    "sockets",
                    "support",
                    "turns"
                ]
            );
            assert_eq!(at(row, "name").as_str(), Some(name));
            let own = if name == "long" { json::parse(sockets.as_bytes()).unwrap() } else { list([]) };
            assert_eq!(at(row, "sockets"), &own);
        }
    }
}

/// Never: another macro, another version or another number of macros is compared than the solver named, or a word that this
/// kernel does not play is compared by something else.
#[test]
fn only_two_macros_that_stand_are_compared() {
    let mut f = fixture();
    f.saved("m", &[1, 3]);
    f.saved("m", &[1, 3, 5]);
    f.saved("n", &[7]);
    f.saved("o", &[9]);
    let m = || revision("m", 2);
    for wrong in [
        macros([]),
        macros([m()]),
        macros([m(), m()]),
        macros([m(), revision("n", 1), revision("o", 1)]),
        macros([m(), text("macro/n")]),
        macros([m(), json::object([("record", text("macro/n"))])]),
        macros([m(), json::object([("record", text("n")), ("version", Value::Int(1))])]),
        json::object([("macros", m())]),
    ] {
        f.refused(COMPARE, wrong, code::ARGUMENT_FORM);
    }
    f.refused(COMPARE, macros([revision("m", 1), revision("n", 1)]), code::REVISION_CHANGED);
    f.refused(COMPARE, macros([revision("m", 3), revision("n", 1)]), code::REVISION_CHANGED);
    f.refused(COMPARE, macros([m(), revision("none", 1)]), code::NAMED_OBJECT_INVALID);
    f.save("menu", json::object([("menu", list([letters(&[17, 12])]))]));
    f.failed(COMPARE, macros([m(), revision("menu", 1)]), c600_jumble::codes::MENU_WORD_NEEDS_JUMBLE_ON);
    let damaged = f.damaged("n", |fields| _ = fields.insert("letters".into(), letters(&[11])));
    f.failed(COMPARE, macros([m(), damaged]), code::NAMED_OBJECT_INVALID);
}

/// Never: the answer for an older version stands for the macro, or older sockets beside the newer ones. A change of
/// something else leaves the answer.
#[test]
fn an_answer_ends_with_what_it_was_made_from() {
    let mut f = fixture();
    for name in ["m", "n", "o"] {
        f.saved(name, &[1, 3]);
    }
    let both = |f: &mut Fixture| {
        let (_, compare) = f.running(COMPARE, first(&["m", "n"]));
        let (_, shelf) = f.running(LIBRARY, first(&["m", "n"]));
        f.layer.run_jobs();
        [compare, shelf]
    };
    let stand = |f: &Fixture, jobs: [u64; 2]| jobs.map(|job| f.layer.macro_checked(job).is_some());
    let jobs = both(&mut f);
    f.saved("o", &[5]);
    f.sockets(revision("o", 2), r#"[{"slot": "target"}]"#);
    f.executed(&[5]);
    assert_eq!(stand(&f, jobs), [true, true], "nothing that they rest on changed");
    f.sockets(revision("n", 1), r#"[{"slot": "target"}]"#);
    assert_eq!(stand(&f, jobs), [false, true], "only the comparison shows sockets");
    f.step(Direction::Undo);
    assert_eq!(stand(&f, jobs), [false, true], "and no undo brings the answer back");
    let jobs = both(&mut f);
    f.saved("n", &[1, 3]);
    assert_eq!(stand(&f, jobs), [false, false], "a new version with the same turns is another version");

    // The macro changes while the answer is worked out.
    let (press, job) = f.running(COMPARE, macros([revision("m", 1), revision("n", 2)]));
    let taken = f.layer.take_macro_check().unwrap();
    f.saved("m", &[11]);
    f.layer.finish_macro_check(taken.run()).unwrap();
    assert!(matches!(f.settled(&press), Status::Completed(_)) && f.layer.macro_checked(job).is_none());
}

// ----- whether the macros still are what their records say -----

/// The rows of the answer to a check of `named`, and its counts of `passed`, `failed` and `unchecked`.
fn shelf(f: &mut Fixture, named: Vec<Value>) -> (Vec<Value>, [i64; 3]) {
    let answer = f.asked(LIBRARY, macros(named.iter().cloned()));
    assert_eq!(members(&answer), ["failed", "macros", "passed", "unchecked"], "and no word for all of them together");
    let rows = items(at(&answer, "macros")).to_vec();
    assert!(rows.iter().map(|row| at(row, "macro")).eq(&named), "each macro once, as it was named");
    (rows, ["passed", "failed", "unchecked"].map(|count| at(&answer, count).as_i64().unwrap()))
}

/// Never: a macro that is damaged passes, or one that nobody could check passes or fails. Each has its own of three answers
/// with the reason, and none is left out or hidden behind the others.
#[test]
fn a_check_passes_fails_or_says_that_it_could_not_check() {
    let mut f = fixture();
    let well = [1, 3, -88, 1200];
    f.saved("well", &well);
    f.save("menu", json::object([("menu", list([letters(&[17, 12])]))]));
    let mut damaged = |name: &str, change: &dyn Fn(&mut BTreeMap<String, Value>)| {
        f.saved(name, &well);
        f.damaged(name, |fields| change(fields))
    };
    let set = |key: &'static str, value: Value| {
        move |fields: &mut BTreeMap<String, Value>| _ = fields.insert(key.into(), value.clone())
    };
    let inside = |of: &'static str, key: &'static str, value: &'static str| {
        move |fields: &mut BTreeMap<String, Value>| {
            let Some(Value::Object(inside)) = fields.get_mut(of) else { unreachable!() };
            assert!(inside.insert(key.into(), text(value)).is_some());
        }
    };
    let cases = [
        ("other turns", damaged("other turns", &set("letters", letters(&[1, 3, -88, 1199]))), "failed"),
        ("other digest", damaged("other digest", &set("literal", text(&"0".repeat(64)))), "failed"),
        ("other length", damaged("other length", &set("length", Value::Int(3))), "failed"),
        ("other name", damaged("other name", &set("name", text("well"))), "failed"),
        ("no turn", damaged("no turn", &|fields| with_turns(fields, &[1, 1201])), "failed"),
        ("no macro", damaged("no macro", &|fields| _ = fields.remove("keys")), "failed"),
        ("other model", damaged("other model", &inside("identity", "model_id", "another")), "unchecked"),
        ("other contract", damaged("other contract", &inside("keys", "word", "word-key/2")), "unchecked"),
        ("menu", revision("menu", 1), "unchecked"),
        ("well", revision("well", 1), "passed"),
    ];
    let (rows, counts) = shelf(&mut f, cases.iter().map(|(_, reference, _)| reference.clone()).collect());
    for ((name, _, expected), row) in cases.iter().zip(&rows) {
        let what = row.canonical();
        assert_eq!(
            members(row),
            ["code", "literal", "macro", "name", "net_sha256", "reason", "status", "support", "turns"],
            "{what}"
        );
        assert_eq!(at(row, "status").as_str(), Some(*expected), "{what}");
        assert_eq!(at(row, "name").as_str(), Some(*name), "{what}");
        let why = [at(row, "code"), at(row, "reason")].map(|why| why.as_str().is_some_and(|why| !why.is_empty()));
        assert_eq!(why, [*expected != "passed"; 2], "{what}");
        assert_eq!(at(row, "net_sha256") == &Value::Null, *expected != "passed", "{what}");
    }
    assert_eq!(counts, [1, 6, 3]);
    let found = replayed(&well);
    assert_eq!(at(&rows[9], "net_sha256").as_str(), Some(&*found.net_sha256));
    assert_eq!(items(at(&rows[9], "support")).len(), found.support.len());
}

/// Never: a shelf that is longer than one check is checked in part without a word.
#[test]
fn a_check_takes_each_macro_once_and_no_more_than_it_says() {
    let mut f = fixture();
    f.saved("m", &[1]);
    f.refused(LIBRARY, macros([]), code::ARGUMENT_FORM);
    f.refused(LIBRARY, macros([revision("m", 1), revision("m", 1)]), code::ARGUMENT_FORM);
    f.refused(LIBRARY, macros([revision("m", 1), revision("n", 1)]), code::NAMED_OBJECT_INVALID);
    f.refused(LIBRARY, macros([revision("m", 2)]), code::REVISION_CHANGED);
    let many = |n: usize| macros((0..n).map(|n| revision(&format!("x{n}"), 1)));
    f.refused(LIBRARY, many(MACROS + 1), code::ARGUMENT_FORM);
    f.refused(LIBRARY, many(MACROS), code::NAMED_OBJECT_INVALID);
}

// ----- whether a variant still is one -----

/// What a check of `name` under `transform` says: its status, whether the source names the transform, and whether the turns
/// and the effect are the same.
fn told(f: &mut Fixture, of: Value, transform: Value) -> (String, bool, Value, Value, Value) {
    let answer = f.asked(VARIANT, variant(of, transform));
    let of = |name: &str| at(&answer, name).clone();
    (
        of("status").as_str().unwrap().to_owned(),
        truth(&of("named")),
        of("same_turns"),
        of("same_effect"),
        answer.clone(),
    )
}

/// Each variant that `macro.variant.create` saves passes as what it was saved as, also by the transform that the library
/// tells, and says what it was made from.
#[test]
fn a_variant_that_stands_passes() {
    let mut f = fixture();
    f.saved("m", &[1, 114, -7, 1200]);
    f.saved("r", &[5, -8]);
    for (name, transform) in [
        ("m inverse", text("inverse")),
        ("m rotation 512", rotation(512)),
        ("m rotation 0", rotation(0)),
        ("m reference", reference(revision("r", 1))),
        ("m reference 2", reference(recipe(&[7]))),
        ("m reference 3", reference(json::object([("recipe", list([]))]))),
    ] {
        f.done(CREATE, variant(revision("m", 1), transform.clone()));
        let origin = f.layer.macro_library().into_iter().find(|entry| entry.name == name).unwrap().origin;
        let as_told = at(&origin, "variant.transform").clone();
        for transform in [transform, as_told.clone()] {
            let (status, named, turns, effect, answer) = told(&mut f, revision(name, 1), transform);
            let what = answer.canonical();
            assert_eq!((status.as_str(), named), ("passed", true), "{what}");
            assert_eq!([turns, effect], [Value::Bool(true), Value::Bool(true)], "{what}");
            assert_eq!(at(&answer, "of"), &revision("m", 1), "{what}");
            assert_eq!(at(&answer, "transform"), &as_told, "{what}");
            assert_eq!(at(&answer, "expected_turns"), at(&answer, "turns"), "{what}");
            assert_eq!(
                members(&answer),
                [
                    "code",
                    "expected_turns",
                    "literal",
                    "macro",
                    "name",
                    "named",
                    "net_sha256",
                    "of",
                    "reason",
                    "same_effect",
                    "same_turns",
                    "status",
                    "support",
                    "transform",
                    "turns"
                ]
            );
        }
    }
}

/// Never: a macro passes as something that it is not. One with other turns fails, and where they do the same the answer says
/// so without letting it pass.
#[test]
fn a_variant_with_other_turns_fails() {
    let mut f = fixture();
    f.saved("m", &[5]);
    f.done(CREATE, variant(revision("m", 1), text("inverse")));
    let other = |f: &mut Fixture, transform| {
        let (status, named, turns, effect, _) = told(f, revision("m inverse", 1), transform);
        (status, named, turns, effect)
    };
    let [yes, no] = [true, false].map(Value::Bool);
    assert_eq!(other(&mut f, text("inverse")), ("passed".into(), true, yes.clone(), yes.clone()));
    // A half turn is its own inverse, so the macro itself does the same with another turn.
    assert_eq!(other(&mut f, rotation(0)), ("failed".into(), false, no.clone(), yes.clone()));
    assert_eq!(other(&mut f, rotation(512)), ("failed".into(), false, no.clone(), no.clone()));
    assert_eq!(other(&mut f, reference(recipe(&[9]))), ("failed".into(), false, no.clone(), no.clone()));

    // The record of a copy with other turns, which fit together.
    f.done(CREATE, variant(revision("m", 1), rotation(512)));
    let forged = f.damaged("m rotation 512", |fields| with_turns(fields, &[9]));
    let (status, named, turns, effect, answer) = told(&mut f, forged, rotation(512));
    assert_eq!((status.as_str(), named, turns, effect), ("failed", true, no.clone(), no), "{}", answer.canonical());
    // One that is damaged itself fails for that, and nothing is said of its source.
    let broken = f.damaged("m inverse", |fields| _ = fields.insert("length".into(), Value::Int(2)));
    let (status, _, turns, effect, _) = told(&mut f, broken, text("inverse"));
    assert_eq!((status.as_str(), turns, effect), ("failed", Value::Null, Value::Null));
}

/// Never: a variant passes or fails by another version of its source, or of its reference, than the one that it was made
/// from: nobody can say then, and the answer says why.
#[test]
fn a_variant_whose_source_changed_is_unchecked() {
    let mut f = fixture();
    f.saved("m", &[1, 3]);
    f.saved("r", &[5]);
    f.done(CREATE, variant(revision("m", 1), text("inverse")));
    f.done(CREATE, variant(revision("m", 1), reference(revision("r", 1))));
    let as_told = |f: &Fixture, name: &str| {
        let library = f.layer.macro_library();
        at(&library.iter().find(|entry| entry.name == name).unwrap().origin, "variant.transform").clone()
    };
    let unchecked = |f: &mut Fixture, name: &str| {
        let transform = as_told(f, name);
        let (status, named, turns, effect, answer) = told(f, revision(name, 1), transform);
        let what = answer.canonical();
        assert_eq!((status.as_str(), named), ("unchecked", true), "{what}");
        assert_eq!([&turns, &effect, at(&answer, "expected_turns")], [&Value::Null; 3], "{what}");
        assert_eq!(at(&answer, "code").as_str(), Some(code::REVISION_CHANGED), "{what}");
        assert_eq!(at(&answer, "of"), &revision("m", 1), "{what}");
    };
    f.saved("r", &[5, 7]);
    unchecked(&mut f, "m reference");
    // The newer reference is another one: the macro is not what it gives.
    let (status, named, ..) = told(&mut f, revision("m reference", 1), reference(revision("r", 2)));
    assert_eq!((status.as_str(), named), ("failed", false));
    f.refused(VARIANT, variant(revision("m reference", 1), reference(revision("r", 1))), code::REVISION_CHANGED);
    let (_, job) = f.running(VARIANT, variant(revision("m inverse", 1), text("inverse")));
    f.layer.run_jobs();
    assert!(f.layer.macro_checked(job).is_some());
    f.saved("m", &[3, 1]);
    assert!(f.layer.macro_checked(job).is_none(), "the answer rests on the source too");
    unchecked(&mut f, "m inverse");
    // A later version with the same record is the same word, as it is for the draft, and the variant is asked about anew.
    f.saved("m", &[1, 3]);
    assert!(f.layer.macro_checked(job).is_none());
    assert_eq!(told(&mut f, revision("m inverse", 1), text("inverse")).0, "passed");
    f.refused(VARIANT, variant(revision("m", 3), text("inverse")), code::NAMED_OBJECT_INVALID);
    f.refused(VARIANT, variant(revision("m inverse", 1), text("mirror")), code::ARGUMENT_FORM);
    f.refused(VARIANT, variant(revision("m inverse", 2), text("inverse")), code::REVISION_CHANGED);
    // The list of a source is no word of the solver's for another one.
    let others = as_told(&f, "m reference");
    f.refused(VARIANT, variant(revision("m inverse", 1), others.clone()), code::ARGUMENT_FORM);
    f.refused(CREATE, variant(revision("m", 3), others), code::ARGUMENT_FORM);
}

// ----- all three questions -----

/// Never: an answer depends on the puzzle as it stands, on a target or on a lock, and so says something of what would fit. The
/// same question has the same answer, byte for byte.
#[test]
fn no_answer_reads_the_state() {
    let mut f = fixture();
    f.saved("m", &[1, 3]);
    f.saved("n", &star());
    f.done(CREATE, variant(revision("m", 1), rotation(512)));
    let asks = |f: &mut Fixture| {
        [
            f.asked(COMPARE, first(&["m", "n"])).canonical(),
            f.asked(LIBRARY, first(&["m", "n"])).canonical(),
            f.asked(VARIANT, variant(revision("m rotation 512", 1), rotation(512))).canonical(),
        ]
    };
    let solved = asks(&mut f);
    f.executed(&star());
    assert!(asks(&mut f) == solved, "after turns");
    f.done("target.current.set", json::object([("destination", Value::Int(4242)), ("piece", Value::Int(4242))]));
    assert!(asks(&mut f) == solved, "with a target");
    f.done("protection.orbit.set", json::object([("orbits", list([Value::Int(O6)]))]));
    assert!(asks(&mut f) == solved, "with a lock");
}

/// Never: a question previews, turns, selects or writes something, or ends the preview that stands.
#[test]
fn a_question_only_answers() {
    let mut f = fixture();
    f.saved("m", &[1, 3]);
    f.saved("n", &[5]);
    f.done(CREATE, variant(revision("m", 1), text("inverse")));
    let id = f.previewed(&[9]);
    let (before, state) = (f.stands(), f.layer.snapshot().digest().to_owned());
    f.asked(COMPARE, first(&["m", "n"]));
    f.asked(LIBRARY, first(&["m", "n"]));
    f.asked(VARIANT, variant(revision("m inverse", 1), text("inverse")));
    assert_eq!((f.stands(), f.layer.snapshot().digest()), (before, &*state));
    assert!(f.layer.selected_macro().is_none());
    assert_eq!(f.layer.preview().map(|preview| preview.id), Some(id), "the preview stands");
}

/// Never: the answer of an older question of a row stands for a newer one, a question of one row ends that of another, two
/// are computed at once, or a result that nobody waits for is taken in. A turn of the solver's leaves the questions.
#[test]
fn each_row_has_its_newest_question() {
    let mut f = fixture();
    for name in ["m", "n", "o"] {
        f.saved(name, &[1, 3]);
    }
    let (old, _) = f.running(COMPARE, first(&["m", "n"]));
    let late = f.layer.take_macro_check().expect("the job");
    let (shelf, shelf_job) = f.running(LIBRARY, first(&["m", "n"]));
    assert!(f.layer.take_macro_check().is_none(), "one at a time");
    let (new, job) = f.running(COMPARE, first(&["n", "o"]));
    assert!(matches!(f.settled(&old), Status::Cancelled(CancelReason::Superseded(by)) if by == new.command));
    assert!(matches!(f.settled(&shelf), Status::Running(_)), "the other row goes on");
    assert!(f.layer.finish_macro_check(late.run()).is_none());
    f.executed(&[5]);
    assert!(matches!((f.settled(&shelf), f.settled(&new)), (Status::Completed(_), Status::Completed(_))));
    assert_eq!(f.layer.macro_checked(shelf_job).unwrap().0, LIBRARY);
    assert_eq!(at(f.layer.macro_checked(job).unwrap().1, "macros.1.name").as_str(), Some("o"));

    // A turn between the question and its answer.
    let (stays, stays_job) = f.running(COMPARE, first(&["m", "o"]));
    let taken = f.layer.take_macro_check().unwrap();
    assert!(f.layer.live_jobs().iter().any(|job| job.id == stays_job && job.running && job.row == COMPARE));
    f.executed(&[7]);
    assert!(matches!(f.settled(&stays), Status::Running(_)), "{:?}", f.settled(&stays));
    f.layer.finish_macro_check(taken.run()).unwrap();
    assert!(f.layer.macro_checked(stays_job).is_some() && f.layer.macro_checked(job).is_none());

    // A thread that is lost fails its question, and the answer before it stays what it was.
    let (third, _) = f.running(COMPARE, first(&["m", "n"]));
    let lost = f.layer.take_macro_check().unwrap().lost("the thread ended");
    assert_eq!(f.layer.finish_macro_check(lost).unwrap().status.code(), Some(code::ENGINE_LOST));
    assert_eq!(f.settled(&third).code(), Some(code::ENGINE_LOST));
    assert!(f.layer.macro_checked(stays_job).is_some());

    // One that the solver stopped gives nothing either.
    let (fourth, stopped) = f.running(COMPARE, first(&["m", "n"]));
    let held = f.layer.take_macro_check().unwrap();
    f.call("job.stop", json::object([("job", Value::Int(stopped as i64))]));
    assert!(matches!(f.settled(&fourth), Status::Cancelled(CancelReason::ByUser)));
    assert!(f.layer.finish_macro_check(held.run()).is_none() && f.layer.macro_checked(stopped).is_none());
}

/// Never: a program compares, checks or keeps a reference, or takes the place of one of the rows; or one of them runs with
/// Jumble on, where the turns are another puzzle's.
#[test]
fn only_the_solver_asks_and_only_with_jumble_off() {
    let mut f = fixture();
    f.saved("m", &[1, 3]);
    f.saved("n", &[5]);
    f.done(CREATE, variant(revision("m", 1), text("inverse")));
    let rows = || {
        [
            (COMPARE, first(&["m", "n"])),
            (LIBRARY, first(&["m"])),
            (VARIANT, variant(revision("m inverse", 1), text("inverse"))),
            (SET, word(revision("n", 1))),
        ]
    };
    let overlay = || Overlay { module: "tools/m".into(), entry: "run".into() };
    f.layer.register_overlay("tool.m.run", c600_command::Kind::Query, &[], overlay()).unwrap();
    f.call("tool.m.run", json::object([]));
    let run = Caller::Runtime { run: f.layer.take_program_job().expect("the job").run() };
    for (row, args) in rows() {
        let epoch = f.layer.revision().epoch;
        let press = Invocation { command: row.into(), row: row.into(), args, token: None, epoch, budget: None };
        assert_eq!(f.layer.invoke(&run, press).status.code(), Some(code::NOT_GRANTED), "{row}");
        let mut table = Table::h08().with_drafts();
        assert_eq!(table.serve_row(row, overlay()).unwrap_err().code, code::OVERLAY_ROW_CONFLICT, "{row}");
    }
    let revision_now = f.layer.revision().to_json();
    f.done(c600_command::JUMBLE_ON_ROW, json::object([("revision", revision_now)]));
    for (row, args) in rows() {
        f.refused(row, args, code::RETAINED_TOOL_NEEDS_JUMBLE_OFF);
    }
    assert_eq!(f.kept(), Value::Null);
}

// ----- the reference -----

/// The kept word is one step of the desk's history each time, a reopen has it, and a transform takes it as it is read. The
/// empty word is a reference too, and something else than none.
#[test]
fn a_reference_is_kept_as_one_step_and_used_as_it_is_read() {
    let mut f = fixture();
    f.saved("m", &[1, 3]);
    f.saved("r", &[5, -8]);
    assert_eq!(f.kept(), Value::Null);
    let as_read = |word: Value, turns: i64| {
        json::object([("refusal", Value::Null), ("turns", Value::Int(turns)), ("word", word)])
    };
    let none = json::object([("recipe", list([]))]);
    let typed = json::object([("text", text("word[+7, -9]"))]);
    let steps = [
        (revision("r", 1), as_read(revision("r", 1), 2), vec![8, -5, 1, 3, 5, -8]),
        (recipe(&[7, 9]), as_read(recipe(&[7, 9]), 2), vec![-9, -7, 1, 3, 7, 9]),
        (typed, as_read(recipe(&[7, -9]), 2), vec![9, -7, 1, 3, 7, -9]),
        (none.clone(), as_read(none, 0), vec![1, 3]),
    ];
    let records = f.layer.records().len();
    for (given, read, _) in &steps {
        let (log, workspace) = (f.layer.store().log.len(), f.layer.revision().workspace);
        f.done(SET, word(given.clone()));
        assert_eq!((f.layer.store().log.len(), f.layer.revision().workspace), (log + 1, workspace + 1));
        assert_eq!(&f.kept(), read);
    }
    assert!(f.layer.preview().is_none() && f.layer.selected_macro().is_none() && f.layer.live_jobs().is_empty());
    assert_eq!(f.layer.records().len(), records + 1, "one record");
    assert_eq!(f.reopens().reference_word(), f.layer.reference_word());
    for (_, read, _) in steps.iter().rev() {
        assert_eq!(&f.kept(), read);
        f.step(Direction::Undo);
    }
    assert_eq!(f.kept(), Value::Null);
    for (_, read, _) in &steps {
        f.step(Direction::Redo);
        assert_eq!(&f.kept(), read);
    }
    for ((given, _, turns), name) in
        steps.iter().zip(["m reference", "m reference 2", "m reference 3", "m reference 4"])
    {
        f.done(SET, word(given.clone()));
        let transform = reference(at(&f.kept(), "word").clone());
        f.done(CREATE, variant(revision("m", 1), transform.clone()));
        let made = f.layer.record(&macro_record(name)).unwrap();
        assert_eq!(at(&made.payload, "letters"), &letters(turns), "{name}");
        let (status, named, ..) = told(&mut f, revision(name, 1), transform);
        assert_eq!((status.as_str(), named), ("passed", true), "{name}");
    }
}

/// Never: a macro that changed since is replaced by its newer version, or a reference that no row takes is offered without
/// saying so.
#[test]
fn a_kept_macro_is_the_version_that_was_named() {
    let mut f = fixture();
    f.saved("r", &[5]);
    f.done(SET, word(revision("r", 1)));
    f.saved("r", &[7]);
    let kept = f.kept();
    assert_eq!(at(&kept, "word"), &revision("r", 1));
    assert_eq!(at(&kept, "turns"), &Value::Null);
    assert_eq!(at(&kept, "refusal.code").as_str(), Some(code::REVISION_CHANGED));
    assert_eq!(f.reopens().reference_word(), f.layer.reference_word());
    f.refused(SET, word(revision("r", 1)), code::REVISION_CHANGED);
    f.done(SET, word(revision("r", 2)));
    assert_eq!(at(&f.kept(), "refusal"), &Value::Null);
}

/// Never: the reference, a variant or its check is at odds with itself since undo and redo gave the same macro another
/// version: what is told is a word that the rows take.
#[test]
fn the_same_macro_at_another_version_is_the_same_reference() {
    let mut f = fixture();
    f.saved("m", &[1, 3]);
    f.saved("r", &[5, -8]);
    f.done(SET, word(revision("r", 1)));
    f.done(CREATE, variant(revision("m", 1), reference(revision("r", 1))));
    for direction in [Direction::Undo, Direction::Redo] {
        (0..3).for_each(|_| f.step(direction));
    }
    let stands = f.layer.records()[&macro_record("r")].version as i64;
    assert!(stands > 1);
    let kept = f.kept();
    assert_eq!((at(&kept, "word"), at(&kept, "refusal")), (&revision("r", stands), &Value::Null));
    f.done(SET, word(at(&kept, "word").clone()));
    assert_eq!(f.kept(), kept);
    let made = f.layer.records()[&macro_record("m reference")].version as i64;
    let (status, named, ..) = told(&mut f, revision("m reference", made), reference(at(&kept, "word").clone()));
    assert_eq!((status.as_str(), named), ("passed", true));
    // Another word that gives other turns is another reference still.
    f.saved("r2", &[5, 8]);
    let (status, named, ..) = told(&mut f, revision("m reference", made), reference(revision("r2", 1)));
    assert_eq!((status.as_str(), named), ("failed", false));
}

/// Never: turns that somebody else made are kept as the solver's own, whichever way they come.
#[test]
fn turns_of_somebody_else_are_kept_as_their_macro_alone() {
    let mut f = fixture();
    f.program("tool", &[9, 11, -14], Author::BuiltIn);
    f.layer.run_handed_out(vec![literal_digest(Alphabet::Full, &[9, 11, -14])], &program(Author::BuiltIn), None);
    let typed = json::object([("text", text("word[+9, +11, -14]"))]);
    for theirs in [recipe(&[9, 11, -14]), typed] {
        f.refused(SET, word(theirs), code::NAMED_OBJECT_INVALID);
    }
    f.done(SET, word(revision("tool", 1)));
    f.done(SET, word(recipe(&[9, 11])));
}

/// The turns of a stretch of the history, in their order, stand in the record. What somebody else had a part in comes as a
/// macro instead.
#[test]
fn a_stretch_of_the_history_is_a_reference() {
    let mut f = fixture();
    let first = f.executed(&[5, -8]);
    let second = f.executed(&[7]);
    f.done(SET, word(history(first, second)));
    assert_eq!(at(&f.kept(), "word"), &recipe(&[5, -8, 7]));
    f.done(SET, word(history(second, second)));
    assert_eq!(at(&f.kept(), "word"), &recipe(&[7]));
    f.reopens();
    f.refused(SET, word(history(second, first)), code::NAMED_OBJECT_INVALID);
    let other = json::object([("history", Value::Int(first))]);
    f.refused(SET, word(other), code::ARGUMENT_FORM);

    f.program("tool", &[9, 11], Author::BuiltIn);
    let draft = json::object([("draft", json::object([("macro", revision("tool", 1))]))]);
    let (_, id) = f.running("operation.preview", draft);
    f.layer.run_jobs();
    f.frames.present(&mut f.shell, &mut f.layer, id).unwrap();
    f.done("operation.execute", json::object([("preview", Value::Int(id as i64))]));
    let theirs = f.layer.store().log.last().unwrap().order as i64;
    f.refused(SET, word(history(theirs, theirs)), code::NAMED_OBJECT_INVALID);
    f.refused(SET, word(history(second, theirs)), code::NAMED_OBJECT_INVALID);
    f.done(SET, word(revision("tool", 1)));
}

/// Never: a word is kept that no macro can be brought to: one of the twist menu, a scramble, a word that the solve does not
/// take from whoever made it, or turns that the puzzle does not have.
#[test]
fn only_a_legal_word_is_a_reference() {
    let mut f = fixture();
    f.saved("m", &[1, 3]);
    f.done(RECORD_ROW, {
        let args =
            [("payload", letters(&[1])), ("provenance", text(&program(Author::BuiltIn))), ("record", text("kept"))];
        json::object(args)
    });
    let menu = json::object([("menu", list([letters(&[17, 12])]))]);
    f.save("menu", menu.clone());
    f.program("theirs", &[7, 8], Author::Imported);
    for (wrong, expected) in [
        (text("macro/m"), code::ARGUMENT_FORM),
        (Value::Null, code::ARGUMENT_FORM),
        (json::object([]), code::ARGUMENT_FORM),
        (menu, code::ARGUMENT_FORM),
        (json::object([("record", text("kept"))]), code::ARGUMENT_FORM),
        (json::object([("record", text("macro/m"))]), code::ARGUMENT_FORM),
        (json::object([("correction", Value::Int(0))]), c600_jumble::codes::MENU_WORD_NEEDS_JUMBLE_ON),
        (recipe(&[1201]), c600_kernel::codes::RECIPE_SHAPE),
        (revision("none", 1), code::NAMED_OBJECT_INVALID),
        (revision("menu", 1), c600_jumble::codes::MENU_WORD_NEEDS_JUMBLE_ON),
        (revision("theirs", 1), code::NOT_GRANTED),
        (recipe(&vec![1; TURNS + 1]), code::NAMED_OBJECT_INVALID),
    ] {
        f.refused(SET, word(wrong), expected);
    }
    f.done(SET, word(recipe(&vec![1; TURNS])));
    f.saved("long", &vec![1; TURNS + 1]);
    f.done(SET, word(revision("long", 1)));
    assert_eq!(at(&f.kept(), "turns").as_i64(), Some(TURNS as i64 + 1));

    f.done(
        "session.scramble",
        json::object([("length", Value::Int(12)), ("phase", text("Core")), ("seed", Value::Int(5))]),
    );
    let scrambled = f.layer.current_draft().unwrap()[1].clone();
    f.refused(SET, word(recipe(&scrambled)), code::NAMED_OBJECT_INVALID);
}

/// Never: a journal holds a reference that the solver did not keep, or one that names nothing, and no other row writes one.
#[test]
fn a_forged_reference_is_not_admitted() {
    let mut f = fixture();
    let args = [("payload", Value::Int(1)), ("provenance", text(&program(Author::BuiltIn))), ("record", text(RECORD))];
    let before = f.stands();
    assert_eq!(f.call(RECORD_ROW, json::object(args)).status.code(), Some(code::ARGUMENT_FORM));
    assert_eq!(f.stands(), before);
    f.saved("r", &[5]);
    f.done(SET, word(revision("r", 1)));
    fn value(t: &mut Transaction) -> &mut RecordValue {
        t.record.as_mut().and_then(|write| write.value.as_mut()).unwrap()
    }
    /// The word `parts` with the provenance that the row would give it.
    fn as_written(t: &mut Transaction, parts: Value) {
        let payload = json::object([("word", parts)]);
        value(t).provenance = format!("{SET}/{RECORD}/{}", c600_command::digest(&payload));
        value(t).payload = payload;
    }
    let pin = items(at(&f.layer.record(RECORD).unwrap().payload, "word"))[0].clone();
    let other = |key: &str, to: Value| {
        let Value::Object(mut fields) = pin.clone() else { unreachable!() };
        fields.insert(key.into(), to);
        list([Value::Object(fields)])
    };
    let turns = |turns: &[i64]| list([json::object([("letters", letters(turns))])]);
    let words = [
        other("version", Value::Int(2)),
        other("digest", text(&"0".repeat(64))),
        other("record", text("macro/none")),
        other("record", text("kept")),
        other("inverse", Value::Bool(true)),
        list([pin.clone(), pin.clone()]),
        turns(&[1201]),
        turns(&[]),
        list([text("macro/r")]),
        Value::Null,
    ];
    for parts in words {
        f.forged(|t| as_written(t, parts));
    }
    f.forged(|t| t.row = RECORD_ROW.into());
    f.forged(|t| t.confirm = true);
    f.forged(|t| value(t).provenance = "own".into());
    f.forged(|t| t.record.as_mut().unwrap().name = "reference/other".into());
    // The same change with a word that the row would write opens.
    let mut store = f.layer.store().clone();
    as_written(store.log.last_mut().unwrap(), turns(&[7]));
    let opened = open(store);
    assert_eq!((opened.recovery(), at(&opened.reference_word(), "reference.word").clone()), (None, recipe(&[7])));
}

/// Not a check: how long the three questions take, by the number of turns: `cargo test --release -p c600-command --test
/// compare -- --ignored --nocapture measured`.
#[test]
#[ignore = "a measurement, for a release build"]
fn measured() {
    let mut f = fixture();
    for (name, length) in [("one", 1), ("thousand", 1_000), ("long", 100_000)] {
        let turns: Vec<i64> = (0..length).map(|n: i64| 1 + n * 7 % 1_200).collect();
        f.saved(name, &turns);
        f.done(CREATE, variant(revision(name, 1), rotation(512)));
    }
    let shelf =
        (0..500).map(|n: i64| (format!("shelf {n}"), (0..200).map(|turn| 1 + (n + turn * 7) % 1_200).collect()));
    let shelf: Vec<(String, Vec<i64>)> = shelf.collect();
    shelf.iter().for_each(|(name, turns)| f.saved(name, turns));
    let mut time = |what: &str, row: &str, args: Value| {
        let start = std::time::Instant::now();
        f.running(row, args);
        let pressed = start.elapsed();
        let job = f.layer.take_macro_check().unwrap();
        let start = std::time::Instant::now();
        let built = job.run();
        println!("{what}: the press {pressed:?}, the worker {:?}", start.elapsed());
        f.layer.finish_macro_check(built).unwrap();
    };
    time("one and a thousand", COMPARE, first(&["one", "thousand"]));
    time("a thousand and 100,000", COMPARE, first(&["thousand", "long"]));
    for name in ["one", "thousand", "long"] {
        let args = variant(revision(&format!("{name} rotation 512"), 1), rotation(512));
        time(&format!("the copy of {name}"), VARIANT, args);
    }
    let names: Vec<&str> = shelf.iter().map(|(name, _)| name.as_str()).collect();
    time("a shelf of 500 with 200 turns each", LIBRARY, first(&names));
}
