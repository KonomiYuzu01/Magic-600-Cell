//! The solver's own plan of the 35 orbits, the time spent on each, the page of a day, and Next (ADR-D01.63, .64, .78 and
//! .88, revision 7; P4-H). What must never happen, each with its test here:
//!
//! - An order, a next orbit, a note, a tool or a buffer stands there that the solver did not write.
//! - An edit is made in part, or a refused one leaves something.
//! - An edit takes a redo away, moves the puzzle or makes a preview stale, or an undo takes an edit back.
//! - The plan of one solve is shown in another one.
//! - A tool that is gone is named as another one.
//! - What was written is lost at a stop, or a journal with a plan that no press makes opens as if nothing was.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use c600_command::layer::kept::{Kept, Plan};
use c600_command::layer::plan;
use c600_command::{
    code, draft_args, solving, Caller, CommandLayer, Direction, Error, Fate, HeadlessFrames, Invocation, MemoryStore,
    ModuleVersions, Provenance, Receipt, RecordValue, Secret, Shell, Status, Table, Transaction, MACRO_SAVE_ROW,
    RECORD_ROW, SCRAMBLE_ROW,
};
use c600_jumble::{twist::Menu, Context};
use c600_kernel::json::{self, Value};
use c600_kernel::{Kernel, ProtectedSet, PIECES};

const SET: &str = "solve.plan.set";
const SWITCH: &str = "orbit.switch";

// ----- the model and what a test asks for -----

fn repository() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn kernel() -> Arc<Kernel> {
    static KERNEL: OnceLock<Arc<Kernel>> = OnceLock::new();
    KERNEL.get_or_init(|| Arc::new(Kernel::load(&repository().join("assets")).unwrap())).clone()
}

fn context() -> Arc<Context> {
    static CONTEXT: OnceLock<Arc<Context>> = OnceLock::new();
    CONTEXT.get_or_init(|| Arc::new(Context::load(&repository().join("assets")).unwrap())).clone()
}

fn menu() -> Menu {
    let fixture = std::fs::read(repository().join("research/jumbling/fixtures/wj-I_a.json")).unwrap();
    Menu::from_record(&context(), json::parse(&fixture).unwrap().get("menu").unwrap()).unwrap()
}

/// The places of `orbit`, by their numbers.
fn places(orbit: i64) -> Vec<i64> {
    let context = context();
    let of = &context.model.orbit_id;
    (0..PIECES).filter(|&place| i64::from(of[place]) == orbit).map(|place| place as i64).collect()
}

fn secret() -> Secret {
    Secret::fixed([7; 32])
}

fn text(s: &str) -> Value {
    Value::String(s.to_owned())
}

fn number(n: i64) -> Value {
    Value::Int(n)
}

fn numbers(list: &[i64]) -> Value {
    Value::Array(list.iter().copied().map(Value::Int).collect())
}

fn read(text: &str) -> Value {
    json::parse(text.as_bytes()).unwrap()
}

fn word(letters: &[i64]) -> Value {
    Value::Array(vec![json::object([("kind", text("word")), ("moves", numbers(letters))])])
}

fn back(letters: &[i64]) -> Vec<i64> {
    letters.iter().rev().map(|&letter| -letter).collect()
}

/// The letters of a star of `orbit`, which carries three of its pieces round and leaves every other piece at home.
fn star(orbit: i64) -> Vec<i64> {
    let fields = [("kind", text("star")), ("node", number(1)), ("orbit", number(orbit)), ("sign", number(1))];
    let k = kernel();
    let recipe = k.recipe(&Value::Array(vec![json::object(fields)])).unwrap();
    k.letters(&recipe).unwrap().into_iter().map(i64::from).collect()
}

/// An edit of the plan, of an orbit or of the whole.
fn edit(set: &str, orbit: Option<i64>, to: Value) -> Value {
    let mut edit = json::object([("set", text(set)), ("to", to)]);
    if let (Value::Object(fields), Some(orbit)) = (&mut edit, orbit) {
        fields.insert("orbit".into(), number(orbit));
    }
    edit
}

fn order(orbits: &[i64]) -> Value {
    edit("order", None, numbers(orbits))
}

fn macro_tool(name: &str, version: i64) -> Value {
    json::object([("record", text(&format!("macro/{name}"))), ("version", number(version))])
}

struct Reader;

impl Provenance for Reader {
    fn check(&self, _: &[u8]) -> Result<(), Error> {
        Ok(())
    }
    fn admit(&self, _: &[u8]) -> Result<(), Error> {
        Ok(())
    }
    fn assemble(&self, _: &str, _: Option<&str>, _: &[String]) -> Result<String, Error> {
        Ok("{}".to_owned())
    }
}

/// A host that has the shipped module `words` and the solver's `cycles@3`, and can say nothing of `far`.
struct Library;

impl ModuleVersions for Library {
    fn active(&self, _: &str) -> Option<String> {
        None
    }
    fn there(&self, name: &str) -> Option<bool> {
        (name != "far").then_some(["words", "cycles@3"].contains(&name))
    }
}

/// Numbers that are the same at every run.
struct Dice(u64);

impl Dice {
    fn next(&mut self, of: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % of as u64) as usize
    }
}

// ----- a solve -----

struct Solve {
    layer: CommandLayer,
    shell: Shell,
    frames: HeadlessFrames,
}

fn landed(receipt: &Receipt) -> bool {
    matches!(receipt.status, Status::Committed(_) | Status::Completed(_))
}

fn refusal(receipt: &Receipt) -> &Error {
    match &receipt.status {
        Status::Refused(error) => error,
        other => panic!("not refused: {other:?}"),
    }
}

/// The solve opened again from what its journal says as text, as one on a disk is read.
fn open(store: MemoryStore) -> CommandLayer {
    for transaction in &store.log {
        let written = json::parse(transaction.to_json().canonical().as_bytes()).unwrap();
        assert_eq!(Transaction::from_json(&written).as_ref(), Some(transaction), "the journal does not read back");
    }
    open_as_it_is(store)
}

fn open_as_it_is(store: MemoryStore) -> CommandLayer {
    CommandLayer::open_with_menu(kernel(), Table::h08(), secret(), store, context(), menu()).unwrap()
}

impl Solve {
    fn new() -> Solve {
        let (k, start) = (kernel(), kernel().solved());
        let store = MemoryStore::default();
        let mut layer = CommandLayer::new(k, Table::h08(), secret(), store, "solve", start, ProtectedSet::none());
        layer.pin_menu(context(), menu()).unwrap();
        Solve::over(layer)
    }

    fn over(mut layer: CommandLayer) -> Solve {
        layer.set_settle(Duration::ZERO);
        layer.set_provenance(Box::new(Reader));
        layer.set_module_versions(Box::new(Library));
        Solve { layer, shell: Shell::new(secret(), "shell"), frames: HeadlessFrames::new() }
    }

    #[track_caller]
    fn reopened(&self) -> Solve {
        let layer = open(self.layer.store().clone());
        assert_eq!(layer.recovery(), None);
        Solve::over(layer)
    }

    fn press(&mut self, row: &str, args: Value) -> Receipt {
        self.shell.invoke(&mut self.layer, row, args).unwrap()
    }

    /// Presses `row`, which must become one action, and gives its number.
    #[track_caller]
    fn done(&mut self, row: &str, args: Value) -> u64 {
        let actions = self.log().len();
        let receipt = self.press(row, args);
        assert!(landed(&receipt), "{row}: {:?}", receipt.status);
        assert_eq!(self.log().len(), actions + 1, "{row} is one action");
        self.layer.position().order
    }

    #[track_caller]
    fn plan(&mut self, edits: &[Value]) -> u64 {
        self.done(SET, json::object([("plan", Value::Array(edits.to_vec()))]))
    }

    fn switch(&mut self, orbit: i64) -> u64 {
        self.done(SWITCH, json::object([("orbit", number(orbit))]))
    }

    fn preview(&mut self, args: Value) -> Value {
        let Status::Running(id) = self.press("operation.preview", args).status else { panic!("no preview") };
        self.layer.run_jobs();
        self.frames.present(&mut self.shell, &mut self.layer, id).unwrap();
        json::object([("preview", number(id as i64))])
    }

    fn turn(&mut self, letters: &[i64]) -> u64 {
        let args = self.preview(draft_args(&word(letters)));
        self.done("operation.execute", args)
    }

    /// Mixes the puzzle, which begins another solve.
    fn scramble(&mut self) -> u64 {
        let args = [("seed", number(7)), ("length", number(3)), ("phase", text("Core"))];
        self.done(SCRAMBLE_ROW, json::object(args));
        let args = self.preview(json::object([("draft", solving::draft_ref())]));
        self.done("operation.execute", args)
    }

    #[track_caller]
    fn step(&mut self, row: &str, hint: Option<c600_command::ActionHint>) -> u64 {
        let hint = hint.expect("a target").to_json();
        self.done(row, json::object([("confirm", Value::Bool(true)), ("hint", hint)]))
    }

    fn undo(&mut self) -> u64 {
        self.step("session.undo", self.layer.undo_hint(Direction::Undo))
    }

    fn redo(&mut self) -> u64 {
        self.step("session.redo", self.layer.undo_hint(Direction::Redo))
    }

    fn desk_undo(&mut self) -> u64 {
        self.step("desk.undo", self.layer.desk_hint(Direction::Undo))
    }

    fn desk_redo(&mut self) -> u64 {
        self.step("desk.redo", self.layer.desk_hint(Direction::Redo))
    }

    /// Saves the macro `name` again, which gives its record another version.
    fn save(&mut self, name: &str, letters: &[i64]) -> u64 {
        let word = json::object([("recipe", word(letters))]);
        let save = [("confirm", Value::Bool(true)), ("name", text(name)), ("word", word)];
        self.done(MACRO_SAVE_ROW, json::object(save))
    }

    fn log(&self) -> Vec<Transaction> {
        self.layer.store().log.clone()
    }

    fn read(&self) -> Value {
        self.layer.solve_plan(&json::object([])).unwrap()
    }

    fn told(&self, name: &str) -> Value {
        self.read().get(name).unwrap_or_else(|| panic!("no `{name}`")).clone()
    }

    fn tile(&self, orbit: usize, name: &str) -> Value {
        let tiles = self.told("tiles");
        let tile = &tiles.as_array().unwrap()[orbit];
        assert_eq!(tile.get("orbit"), Some(&number(orbit as i64)));
        tile.get(name).unwrap_or_else(|| panic!("no `{name}`")).clone()
    }

    /// The orbit that is next.
    fn next(&self) -> Option<i64> {
        match self.told("next") {
            Value::Null => None,
            next => Some(next.get("orbit").and_then(Value::as_i64).unwrap()),
        }
    }

    /// The version of the plan's record.
    fn version(&self) -> i64 {
        self.told("plan").get("version").and_then(Value::as_i64).unwrap()
    }

    /// What no refused press may change.
    fn stands(&self) -> (String, usize, Vec<Option<u64>>, Value, String) {
        let hints = [Direction::Undo, Direction::Redo]
            .into_iter()
            .flat_map(|way| [self.layer.undo_hint(way), self.layer.desk_hint(way)])
            .map(|hint| hint.map(|hint| hint.target));
        let revision = format!("{:?}", self.layer.revision());
        let roles = format!("{:?} {:?}", self.layer.roles().unwrap(), self.layer.protected().orbits());
        (revision, self.log().len(), hints.collect(), self.read(), roles)
    }

    #[track_caller]
    fn refuses(&mut self, row: &str, args: Value, code: &str) -> String {
        let before = self.stands();
        let receipt = self.press(row, args.clone());
        assert_eq!(refusal(&receipt).code, code, "{row} {}: {:?}", args.canonical(), receipt.status);
        assert_eq!(self.stands(), before, "{row} {}", args.canonical());
        refusal(&receipt).detail.clone()
    }

    #[track_caller]
    fn refuses_plan(&mut self, edits: &[Value], code: &str) -> String {
        self.refuses(SET, json::object([("plan", Value::Array(edits.to_vec()))]), code)
    }
}

/// How many pieces of each orbit are not at home, counted from the labels alone.
fn left(layer: &CommandLayer) -> Vec<i64> {
    let (labels, context) = (layer.snapshot().labels(), context());
    let mut away: Vec<BTreeSet<u32>> = vec![BTreeSet::new(); 35];
    for (slot, &place) in context.model.slot_piece.iter().enumerate() {
        let orbit = context.model.orbit_id[place as usize];
        if labels[slot] != slot as i32 && orbit >= 0 {
            away[orbit as usize].insert(place);
        }
    }
    away.into_iter().map(|places| places.len() as i64).collect()
}

/// What the reading answers when the solver planned nothing.
#[track_caller]
fn unplanned(f: &Solve) {
    let read = f.read();
    for name in ["next", "tomorrow", "told"] {
        assert_eq!(read.get(name), Some(&Value::Null), "{name}");
    }
    assert_eq!(read.get("order"), Some(&numbers(&[])));
    let (tiles, left) = (read.get("tiles").and_then(Value::as_array).unwrap(), left(&f.layer));
    assert_eq!(tiles.len(), 35);
    for (orbit, tile) in tiles.iter().enumerate() {
        let of = |name: &str| tile.get(name).unwrap_or_else(|| panic!("no `{name}`")).clone();
        assert_eq!(of("orbit"), number(orbit as i64));
        assert_eq!([of("note"), of("tool"), of("buffers")], [Value::Null, Value::Null, Value::Null], "{orbit}");
        assert_eq!((of("aside"), of("lock")), (Value::Bool(false), text("none")), "{orbit}");
        assert_eq!((of("left"), of("pieces")), (number(left[orbit]), number(places(orbit as i64).len() as i64)));
    }
}

// ----- 1: nobody but the solver fills the plan -----

/// Never: the program orders, names a next orbit, or writes a note, a tool or a buffer, also not after a scramble, after a
/// finished orbit or in the solve that follows.
#[test]
fn a_plan_that_nobody_wrote_is_empty() {
    let mut f = Solve::new();
    unplanned(&f);
    assert_eq!(f.told("plan"), read(r#"{"record": "plan/0", "version": 0}"#));
    let turn = star(33);
    f.turn(&turn);
    f.turn(&star(20));
    unplanned(&f);
    f.turn(&back(&turn));
    unplanned(&f);
    let mixed = f.scramble();
    unplanned(&f);
    assert_eq!(f.told("plan").get("record"), Some(&text(&format!("plan/{mixed}"))));
    unplanned(&f.reopened());
    let asked = f.layer.solve_plan(&json::object([("limit", number(1))]));
    assert_eq!(asked.unwrap_err().code, code::ARGUMENT_FORM);
}

/// Never: a line of the plan makes the program fill in another one: a note orders nothing, an order has no note.
#[test]
fn one_line_of_the_plan_fills_no_other() {
    let mut f = Solve::new();
    f.turn(&star(4));
    f.plan(&[edit("note", Some(4), text("with the long cycle"))]);
    assert_eq!((f.next(), f.told("order")), (None, numbers(&[])));
    f.plan(&[order(&[4])]);
    f.plan(&[edit("note", Some(4), Value::Null)]);
    assert_eq!(f.told("next"), read(r#"{"orbit": 4, "note": null, "tool": null, "buffers": null}"#));
    f.plan(&[order(&[])]);
    unplanned(&f);
}

/// The reading as the window builds against it.
#[test]
fn the_answer_has_the_form_that_the_window_reads() {
    let mut f = Solve::new();
    f.turn(&star(4));
    f.save("ring", &star(4));
    let own = places(4);
    let pair = numbers(&[own[7], own[2]]);
    f.plan(&[
        order(&[4, 1, 7]),
        edit("note", Some(4), text("with the long cycle")),
        edit("tool", Some(4), macro_tool("ring", 1)),
        edit("buffers", Some(4), pair.clone()),
        edit("tomorrow", None, text("finish the third ring")),
        edit("told", None, Value::Bool(true)),
    ]);
    let tool = r#"{"record": "macro/ring", "version": 1, "name": "ring", "missing": false}"#;
    let said = format!(r#""note": "with the long cycle", "tool": {tool}, "buffers": {}"#, pair.canonical());
    let tile = format!(r#"{{"orbit": 4, "left": 3, "pieces": {}, "lock": "none", {said}, "aside": false}}"#, own.len());
    assert_eq!(f.told("tiles").as_array().unwrap()[4], read(&tile));
    assert_eq!(f.told("next"), read(&format!(r#"{{"orbit": 4, {said}}}"#)));
    assert_eq!(f.told("plan"), read(r#"{"record": "plan/0", "version": 1}"#));
    assert_eq!(f.told("order"), numbers(&[4, 1, 7]));
    assert_eq!((f.told("tomorrow"), f.told("told")), (text("finish the third ring"), Value::Bool(true)));
    assert_eq!(f.reopened().read(), f.read());
    // A locked orbit says so in its tile.
    let lock = json::object([("confirm", Value::Bool(true)), ("orbits", numbers(&[7]))]);
    f.done("protection.orbit.set", lock);
    assert_eq!([4, 7].map(|orbit| f.tile(orbit, "lock")), [text("none"), text("whole")]);
}

// ----- 2: the edits -----

/// The plan as a plain list and plain tables, which the test keeps beside the program's.
#[derive(Clone, Debug, Default, PartialEq)]
struct Plain {
    order: Vec<i64>,
    note: BTreeMap<i64, String>,
    tool: BTreeMap<i64, Value>,
    buffers: BTreeMap<i64, [Option<i64>; 2]>,
    aside: BTreeSet<i64>,
    tomorrow: Option<String>,
    told: Option<bool>,
}

impl Plain {
    #[track_caller]
    fn is(&self, f: &Solve) {
        let read = f.read();
        assert_eq!(read.get("order"), Some(&numbers(&self.order)));
        assert_eq!(read.get("tomorrow"), Some(&self.tomorrow.as_deref().map_or(Value::Null, text)));
        assert_eq!(read.get("told"), Some(&self.told.map_or(Value::Null, Value::Bool)));
        for orbit in 0..35 {
            let tile = &read.get("tiles").and_then(Value::as_array).unwrap()[orbit as usize];
            let side = |side: Option<i64>| side.map_or(Value::Null, Value::Int);
            let buffers = self.buffers.get(&orbit).map(|pair| Value::Array(pair.map(side).into()));
            assert_eq!(tile.get("note"), Some(&self.note.get(&orbit).map_or(Value::Null, |note| text(note))));
            assert_eq!(tile.get("buffers"), Some(&buffers.unwrap_or(Value::Null)));
            assert_eq!(tile.get("aside"), Some(&Value::Bool(self.aside.contains(&orbit))));
            let tool = tile.get("tool").unwrap();
            for (name, value) in self.tool.get(&orbit).map_or(&BTreeMap::new(), |tool| tool.as_object().unwrap()) {
                assert_eq!(tool.get(name), Some(value));
            }
            assert_eq!(self.tool.contains_key(&orbit), *tool != Value::Null);
        }
    }
}

/// Never: the program's order is another than the solver's edits make it, or a refused edit leaves something. 500 presses
/// against a plain list, a fifth of them with an orbit twice, 35, -1 or something that is no orbit.
#[test]
fn the_order_is_the_list_that_the_solver_made() {
    let mut f = Solve::new();
    let (mut dice, mut plain) = (Dice(0x9E37_79B9_7F4A_7C15), Plain::default());
    let mut made = 0;
    for _ in 0..500 {
        let mut to = plain.order.clone();
        match dice.next(5) {
            0 if !to.is_empty() => drop(to.remove(dice.next(to.len()))),
            1 if to.len() > 1 => {
                let moved = to.remove(dice.next(to.len()));
                to.insert(dice.next(to.len() + 1), moved);
            }
            2 if dice.next(20) == 0 => to.clear(),
            4 => {
                let wrong = [number(35), number(-1), to.first().map_or(number(99), |&orbit| number(orbit)), text("4")];
                let mut list: Vec<Value> = to.iter().copied().map(Value::Int).collect();
                list.push(wrong[dice.next(4)].clone());
                // The edit before the wrong one is not kept either.
                let edits = [edit("tomorrow", None, text("lost")), edit("order", None, Value::Array(list))];
                let before = f.stands();
                assert!(!landed(&f.press(SET, json::object([("plan", Value::Array(edits.into()))]))));
                assert_eq!(f.stands(), before);
                continue;
            }
            _ => {
                let free: Vec<i64> = (0..35).filter(|orbit| !to.contains(orbit)).collect();
                if !free.is_empty() {
                    to.insert(dice.next(to.len() + 1), free[dice.next(free.len())]);
                }
            }
        }
        if to == plain.order {
            f.refuses_plan(&[order(&to)], code::NAMED_OBJECT_INVALID);
            continue;
        }
        plain.order = to;
        f.plan(&[order(&plain.order)]);
        plain.is(&f);
        made += 1;
    }
    assert!(made > 300, "{made}");
    plain.is(&f.reopened());
}

/// Each edit changes its own line and no other, whatever stands beside it, and the last of one press is the one that counts.
#[test]
fn an_edit_changes_what_it_names_and_nothing_else() {
    let mut f = Solve::new();
    let (mut dice, mut plain) = (Dice(0x2545_F491_4F6C_DD1D), Plain::default());
    let places: Vec<Vec<i64>> = (0..35).map(places).collect();
    for n in 0..200 {
        let before = plain.clone();
        let edits: Vec<Value> = (0..1 + dice.next(6))
            .map(|_| {
                let (orbit, away) = (dice.next(35) as i64, dice.next(4) == 0);
                let said = format!("{n} \u{7b2c}\u{4e00}\n");
                match dice.next(6) {
                    0 if away => (plain.note.remove(&orbit), edit("note", Some(orbit), Value::Null)).1,
                    0 => (plain.note.insert(orbit, said.clone()), edit("note", Some(orbit), text(&said))).1,
                    1 if away => (plain.tool.remove(&orbit), edit("tool", Some(orbit), Value::Null)).1,
                    1 => {
                        let module = |name: &str| json::object([("module", text(name))]);
                        let tool = [macro_tool("ring", 2), module("cycles@3"), module("words")][dice.next(3)].clone();
                        (plain.tool.insert(orbit, tool.clone()), edit("tool", Some(orbit), tool)).1
                    }
                    2 if away => (plain.buffers.remove(&orbit), edit("buffers", Some(orbit), Value::Null)).1,
                    2 => {
                        let of = &places[orbit as usize];
                        let first = dice.next(of.len());
                        let second = (first + 1 + dice.next(of.len() - 1)) % of.len();
                        let sides = [[true, true], [true, false], [false, true]][dice.next(3)];
                        let pair = [sides[0].then(|| of[first]), sides[1].then(|| of[second])];
                        plain.buffers.insert(orbit, pair);
                        let to = pair.map(|side| side.map_or(Value::Null, Value::Int));
                        edit("buffers", Some(orbit), Value::Array(to.into()))
                    }
                    3 if away => (plain.aside.remove(&orbit), edit("aside", Some(orbit), Value::Null)).1,
                    3 => {
                        let on = dice.next(2) == 0;
                        if on {
                            plain.aside.insert(orbit);
                        } else {
                            plain.aside.remove(&orbit);
                        }
                        edit("aside", Some(orbit), Value::Bool(on))
                    }
                    4 => {
                        plain.tomorrow = (!away).then(|| said.clone());
                        edit("tomorrow", None, plain.tomorrow.as_deref().map_or(Value::Null, text))
                    }
                    _ => {
                        plain.told = (!away).then(|| dice.next(2) == 0);
                        edit("told", None, plain.told.map_or(Value::Null, Value::Bool))
                    }
                }
            })
            .collect();
        if plain == before {
            f.refuses_plan(&edits, code::NAMED_OBJECT_INVALID);
        } else {
            f.plan(&edits);
        }
        plain.is(&f);
    }
    plain.is(&f.reopened());
}

/// Never: a press with one wrong edit keeps another one of it, or something passes that is no plan.
#[test]
fn a_wrong_edit_is_refused_with_all_that_came_with_it() {
    let mut f = Solve::new();
    f.turn(&star(4));
    f.plan(&[order(&[4, 1]), edit("note", Some(4), text("n")), edit("aside", Some(1), Value::Bool(true))]);
    let (own, other) = (places(4), places(5));
    let long = "\u{e9}".repeat(501);
    let extra = |mut edit: Value| {
        let Value::Object(fields) = &mut edit else { unreachable!() };
        fields.insert("why".into(), text("x"));
        edit
    };
    let form = [
        text("order"),
        json::object([]),
        json::object([("set", text("order"))]),
        json::object([("to", number(1))]),
        json::object([("set", text("note")), ("to", text("no orbit"))]),
        edit("rank", Some(4), number(1)),
        edit("order", Some(4), numbers(&[4])),
        edit("tomorrow", Some(4), text("x")),
        edit("told", Some(4), Value::Bool(true)),
        extra(edit("note", Some(4), text("x"))),
        extra(order(&[7])),
        edit("order", None, number(4)),
        edit("order", None, Value::Array(vec![text("4")])),
        edit("note", Some(4), number(4)),
        edit("note", Some(4), text(&long)),
        edit("tomorrow", None, text(&long)),
        edit("told", None, text("yes")),
        edit("aside", Some(4), number(1)),
        edit("tool", Some(4), text("ring")),
        edit("tool", Some(4), macro_tool("", 1)),
        edit("tool", Some(4), macro_tool("ring", 0)),
        edit("tool", Some(4), json::object([("module", text("cycles@0"))])),
        edit("tool", Some(4), json::object([("module", text(&long))])),
        edit("buffers", Some(4), number(own[0])),
        edit("buffers", Some(4), numbers(&own[..1])),
        edit("buffers", Some(4), numbers(&own[..3])),
        edit("buffers", Some(4), numbers(&[own[0], own[0]])),
        edit("buffers", Some(4), numbers(&[own[0], -1])),
        json::object([("orbit", text("4")), ("set", text("note")), ("to", text("x"))]),
    ];
    let named = [
        order(&[4, 4]),
        order(&[35]),
        order(&[-1]),
        edit("note", Some(35), text("x")),
        edit("note", Some(-1), text("x")),
        edit("buffers", Some(4), numbers(&[own[0], other[0]])),
        edit("buffers", Some(4), Value::Array(vec![number(other[0]), Value::Null])),
        edit("buffers", Some(4), numbers(&[own[0], PIECES as i64])),
    ];
    let good = edit("tomorrow", None, text("kept?"));
    for (wrong, code) in
        form.iter().map(|e| (e, code::ARGUMENT_FORM)).chain(named.iter().map(|e| (e, code::NAMED_OBJECT_INVALID)))
    {
        f.refuses_plan(&[good.clone(), wrong.clone()], code);
        f.refuses_plan(&[wrong.clone(), good.clone()], code);
    }
    // Nothing that would be the same afterwards is an action.
    f.refuses_plan(&[], code::NAMED_OBJECT_INVALID);
    f.refuses_plan(&[good.clone(), edit("tomorrow", None, Value::Null)], code::NAMED_OBJECT_INVALID);
    f.refuses_plan(&vec![good.clone(); 65], code::ARGUMENT_FORM);
    for args in [json::object([]), json::object([("plan", text("x"))]), json::object([("plan", Value::Null)])] {
        f.refuses(SET, args, code::ARGUMENT_FORM);
    }
    let confirm = json::object([("confirm", Value::Bool(true)), ("plan", Value::Array(vec![good.clone()]))]);
    f.refuses(SET, confirm, code::ARGUMENT_FORM);
    f.plan(&vec![good; 64]);
    // The longest note, and what takes a line away: null, an empty text, a pair without a side.
    f.plan(&[edit("note", Some(4), text(&"\u{e9}".repeat(500))), edit("buffers", Some(4), numbers(&own[..2]))]);
    let empty = Value::Array(vec![Value::Null, Value::Null]);
    f.plan(&[edit("note", Some(4), text("")), edit("buffers", Some(4), empty)]);
    assert_eq!((f.tile(4, "note"), f.tile(4, "buffers")), (Value::Null, Value::Null));
    // No program edits the plan.
    let before = f.stands();
    let args = json::object([("plan", Value::Array(vec![order(&[7])]))]);
    let epoch = f.layer.revision().epoch;
    let invocation = Invocation { command: "r".into(), row: SET.into(), args, token: None, epoch, budget: None };
    let receipt = f.layer.invoke(&Caller::Runtime { run: "job-1".into() }, invocation);
    assert_eq!(refusal(&receipt).code, code::NOT_GRANTED);
    assert_eq!(f.stands(), before);
}

/// The palette's question answers as the press does, and asks nothing of the plan that is not there.
#[test]
fn the_row_says_beforehand_what_it_would_refuse() {
    let f = Solve::new();
    assert!(f.layer.availability(SET).is_ok());
    let answer = |edits: Vec<Value>| f.layer.availability_for(SET, &json::object([("plan", Value::Array(edits))]));
    assert!(answer(vec![order(&[4])]).is_ok());
    assert_eq!(answer(vec![order(&[35])]).unwrap_err().code, code::NAMED_OBJECT_INVALID);
    assert_eq!(answer(vec![]).unwrap_err().code, code::NAMED_OBJECT_INVALID);
}

/// Never: an edit takes away the redo of the turns or of the desk, moves the puzzle or makes a preview stale, or a step of a
/// history takes an edit back.
#[test]
fn an_edit_is_no_step_and_takes_nothing_from_the_histories() {
    let mut f = Solve::new();
    f.turn(&star(20));
    let undone = f.turn(&star(33));
    f.switch(4);
    let switched = f.switch(7);
    f.undo();
    f.desk_undo();
    let preview = f.preview(draft_args(&word(&star(5))));
    let shown = f.layer.preview().map(|preview| preview.id);
    let hints = |f: &Solve| {
        let of = |way| [f.layer.undo_hint(way), f.layer.desk_hint(way)].map(|hint| hint.map(|hint| hint.target));
        (of(Direction::Undo), of(Direction::Redo), f.layer.layout_hint(Direction::Undo).is_some())
    };
    let of_state = |f: &Solve| {
        let now = f.layer.revision();
        (now.head.clone(), now.state, now.digest.clone(), now.protection, now.epoch)
    };
    let (before, state) = (hints(&f), of_state(&f));
    f.plan(&[order(&[4, 7]), edit("tomorrow", None, text("the third ring"))]);
    f.plan(&[order(&[7, 4])]);
    assert_eq!((hints(&f), of_state(&f)), (before, state));
    assert_eq!(f.layer.preview().map(|preview| preview.id), shown);
    f.redo();
    f.desk_redo();
    assert_eq!((undone, switched), (2, 4));
    assert_eq!(f.told("order"), numbers(&[7, 4]));
    f.undo();
    // The preview of before the edits was of this head, and it commits still.
    let mut g = Solve::new();
    let again = g.preview(draft_args(&word(&star(5))));
    g.plan(&[order(&[4])]);
    g.done("operation.execute", again);
    drop(preview);
    while f.layer.undo_hint(Direction::Undo).is_some() {
        f.undo();
    }
    while f.layer.desk_hint(Direction::Undo).is_some() {
        f.desk_undo();
    }
    assert_eq!((f.told("order"), f.told("tomorrow")), (numbers(&[7, 4]), text("the third ring")));
    assert_eq!(f.reopened().read(), f.read());
}

/// Never: a solve shows the plan of another one. A new solve begins without one, and the way back into the solve before
/// gives that one's plan again.
#[test]
fn each_solve_has_its_own_plan() {
    let mut f = Solve::new();
    f.turn(&star(4));
    f.plan(&[order(&[4]), edit("tomorrow", None, text("first"))]);
    let first = f.read();
    let mixed = f.scramble();
    unplanned(&f);
    f.plan(&[order(&[9]), edit("tomorrow", None, text("second"))]);
    let second = f.read();
    assert_eq!(second.get("plan"), Some(&read(&format!(r#"{{"record": "plan/{mixed}", "version": 1}}"#))));
    f.undo();
    assert_eq!((f.told("plan"), f.told("order")), (first.get("plan").unwrap().clone(), numbers(&[4])));
    assert_eq!(f.reopened().read(), f.read());
    f.redo();
    assert_eq!(f.read(), second);
    assert_eq!(f.reopened().read(), second);
}

// ----- 5: what is next, and a tool that is gone -----

/// Never: an orbit is next that is finished, put aside or not in the solver's order.
#[test]
fn the_next_orbit_is_the_first_of_the_solvers_order_that_is_open() {
    let mut f = Solve::new();
    let done = star(9);
    for orbit in [4, 7, 12] {
        f.turn(&star(orbit));
    }
    f.turn(&done);
    f.plan(&[order(&[9])]);
    assert_eq!(f.next(), Some(9));
    // The only one of the order is finished, and three others are not.
    f.turn(&back(&done));
    assert_eq!(f.next(), None);
    f.plan(&[order(&[9, 12, 4])]);
    assert_eq!(f.next(), Some(12));
    f.plan(&[edit("aside", Some(12), Value::Bool(true))]);
    assert_eq!(f.next(), Some(4));
    f.plan(&[edit("aside", Some(4), Value::Bool(true))]);
    assert_eq!(f.next(), None, "all are finished or put aside, and orbit 7 is in no order");
    f.plan(&[edit("aside", Some(12), Value::Null)]);
    assert_eq!((f.next(), f.reopened().next()), (Some(12), Some(12)));
    for orbit in [12, 7, 4] {
        f.turn(&back(&star(orbit)));
    }
    f.plan(&[order(&(0..35).collect::<Vec<_>>())]);
    assert_eq!(f.next(), None, "every orbit is finished");
}

/// With Jumble on nobody knows what is left, so nothing is next, and the plan goes on.
#[test]
fn with_jumble_on_nothing_is_next_and_the_plan_goes_on() {
    let mut f = Solve::new();
    f.turn(&star(4));
    f.plan(&[order(&[4])]);
    let revision = f.layer.revision().to_json();
    let status = f.press("jumble.on", json::object([("revision", revision)])).status;
    if let Status::Running(_) = status {
        f.layer.run_jobs();
    }
    assert_ne!(f.layer.revision().mode, "600-cell-Full", "Jumble is on");
    assert_eq!((f.next(), f.tile(4, "left"), f.tile(4, "pieces")), (None, Value::Null, number(places(4).len() as i64)));
    f.plan(&[edit("note", Some(4), text("later"))]);
    assert_eq!((f.told("order"), f.tile(4, "note")), (numbers(&[4]), text("later")));
}

/// Never: a tool that is gone, or that stands at another version, is shown as if it was there, or another one in its place.
#[test]
fn a_tool_that_is_gone_is_missing_by_its_own_name() {
    let mut f = Solve::new();
    f.turn(&star(4));
    f.plan(&[order(&[4]), edit("tool", Some(4), macro_tool("ring", 1))]);
    let tool = |missing: &str, version: i64| {
        read(&format!(r#"{{"record": "macro/ring", "version": {version}, "name": "ring", "missing": {missing}}}"#))
    };
    assert_eq!(f.tile(4, "tool"), tool("true", 1), "no such macro yet");
    f.save("ring", &star(4));
    assert_eq!((f.tile(4, "tool"), f.told("next").get("tool")), (tool("false", 1), Some(&tool("false", 1))));
    f.save("ring", &star(7));
    assert_eq!(f.tile(4, "tool"), tool("true", 1), "the macro is at version 2");
    f.plan(&[edit("tool", Some(4), macro_tool("ring", 2))]);
    assert_eq!(f.tile(4, "tool"), tool("false", 2));
    f.desk_undo();
    f.desk_undo();
    assert_eq!(f.tile(4, "tool"), tool("true", 2), "the macro is gone");
    for (module, name, missing) in [
        ("words", "words", Value::Bool(false)),
        ("cycles@3", "cycles", Value::Bool(false)),
        ("cycles@2", "cycles", Value::Bool(true)),
        ("far", "far", Value::Null),
    ] {
        f.plan(&[edit("tool", Some(4), json::object([("module", text(module))]))]);
        let told = [("missing", missing), ("module", text(module)), ("name", text(name))];
        assert_eq!(f.tile(4, "tool"), json::object(told));
    }
}

// ----- 6: a stop, and a journal -----

/// Never: a line that the solver wrote is lost at a stop, or half of a press stands there. Wherever the journal ends, the
/// solve opens with the plan of the last whole action.
#[test]
fn a_stop_at_any_record_leaves_the_plan_of_the_last_whole_press() {
    let mut f = Solve::new();
    f.turn(&star(4));
    let mut stood = vec![f.read()];
    let (own, pair) = (places(4), places(4)[..2].to_vec());
    for edits in [
        vec![order(&[4, 7]), edit("tomorrow", None, text("one"))],
        vec![edit("buffers", Some(4), numbers(&pair)), edit("note", Some(4), text("n"))],
        vec![edit("tomorrow", None, text("two")), edit("order", None, Value::Null)],
    ] {
        f.plan(&edits);
        stood.push(f.read());
    }
    assert!(own.len() > 2);
    for (kept, expected) in stood.iter().enumerate() {
        let mut store = f.layer.store().clone();
        store.log.truncate(1 + kept);
        let layer = open(store);
        assert_eq!(layer.recovery(), None);
        assert_eq!(layer.solve_plan(&json::object([])).unwrap(), *expected);
    }
    // A write that the disk refused is no edit; one whose answer was lost is one, and the same press again is not a second.
    let before = f.stands();
    let refused = Error::new(code::READ_ONLY_RECOVERY, "the disk is full");
    f.layer.store_mut().inject.push_back(Fate::RolledBack(refused));
    let args = json::object([("plan", Value::Array(vec![edit("tomorrow", None, text("three"))]))]);
    assert!(!landed(&f.press(SET, args.clone())));
    assert_eq!((f.stands().1, f.told("tomorrow")), (before.1, text("two")));
    let press = f.shell.prepare(&f.layer, SET, args).unwrap();
    f.layer.store_mut().inject.push_back(Fate::Unknown);
    f.layer.store_mut().unknown_writes = true;
    assert_eq!(f.shell.send(&mut f.layer, press.clone()).status, Status::UnknownOutcome);
    let mut f = f.reopened();
    assert_eq!(f.told("tomorrow"), text("three"));
    let log = f.log().len();
    assert!(landed(&f.shell.send(&mut f.layer, press)));
    assert_eq!(f.log().len(), log);
}

/// Two presses that were made at one revision both stand: an edit names what it changes, and the rest stays.
#[test]
fn two_edits_at_one_revision_both_stand() {
    let mut f = Solve::new();
    let press = |f: &mut Solve, edits: Vec<Value>| {
        f.shell.prepare(&f.layer, SET, json::object([("plan", Value::Array(edits))])).unwrap()
    };
    let one = press(&mut f, vec![edit("note", Some(4), text("one"))]);
    let two = press(&mut f, vec![edit("note", Some(7), text("two"))]);
    for press in [one, two] {
        assert!(landed(&f.shell.send(&mut f.layer, press)));
    }
    assert_eq!((f.tile(4, "note"), f.tile(7, "note"), f.version()), (text("one"), text("two"), 2));
}

/// Never: a journal with a plan that no press of the solver makes opens as if nothing was.
#[test]
fn a_plan_that_no_press_makes_stops_the_opening() {
    let mut f = Solve::new();
    f.turn(&star(4));
    f.plan(&[order(&[4, 7]), edit("note", Some(4), text("n"))]);
    f.plan(&[order(&[7, 4])]);
    f.scramble();
    f.plan(&[order(&[9])]);
    let log = f.log();
    let (first, second, last) = (1, 2, log.len() - 1);
    assert!([first, second, last].iter().all(|&at| log[at].row == SET));
    let opens = |change: &dyn Fn(&mut Vec<Transaction>)| {
        let mut store = f.layer.store().clone();
        change(&mut store.log);
        open_as_it_is(store).recovery().is_none()
    };
    assert!(opens(&|_| {}));
    let payload = |log: &mut Vec<Transaction>, at: usize, to: &str| {
        let value = log[at].records[0].value.as_mut().unwrap();
        *value = RecordValue { payload: read(to), provenance: value.provenance.clone() };
    };
    let of = |order: &str, orbits: &str| {
        format!(r#"{{"order": {order}, "orbits": {orbits}, "tomorrow": null, "told": null}}"#)
    };
    assert!(opens(&|log| payload(log, second, &of("[7]", "{}"))), "another plan that a press could write");
    let own = |note: &str, buffers: &str| {
        format!(r#"{{"4": {{"note": {note}, "tool": null, "buffers": {buffers}, "aside": false}}}}"#)
    };
    let (own_place, other_place) = (places(4)[0], places(5)[0]);
    for wrong in [
        of("[7, 7]", "{}"),
        of("[35]", "{}"),
        of("[7]", &own("null", "null")),
        of("[7]", &own(r#""""#, "null")),
        of("[7]", &own("null", &format!("[{own_place}, {other_place}]"))),
        of("[7]", &own("null", "[]")),
        of("[7]", &own(&format!("\"{}\"", "x".repeat(501)), "null")),
        // The plan that stood there already.
        of("[4, 7]", &own(r#""n""#, "null")),
        "{}".to_owned(),
    ] {
        assert!(!opens(&|log| payload(log, second, &wrong)), "{wrong}");
    }
    assert!(!opens(&|log| log[second].records[0].name = "plan/9".into()), "a plan of another solve");
    assert!(!opens(&|log| log[last].records[0].name = "plan/0".into()), "the plan of the solve before");
    assert!(!opens(&|log| log[second].records[0].value = None));
    assert!(!opens(&|log| log[second].confirm = true));
    assert!(!opens(&|log| log[second].result = Some("0".repeat(64))));
    assert!(!opens(&|log| log[second].caller = Caller::Runtime { run: "job-1".into() }));
    assert!(!opens(&|log| log[second].row = "solve.goal.name".into()));
    let another = log[first].records[0].clone();
    assert!(!opens(&|log| log[second].records.push(another.clone())));
}

/// A solve that has no plan opens as it did, and a record of such a name that an earlier build let another row write is no
/// plan.
#[test]
fn a_record_that_another_row_wrote_is_no_plan() {
    let mut f = Solve::new();
    let payload = read(r#"{"order": [4], "orbits": {}, "tomorrow": null, "told": null}"#);
    let mine = [("payload", payload), ("provenance", text("{}")), ("record", text("plan-0"))];
    f.done(RECORD_ROW, json::object(mine));
    let mut store = f.layer.store().clone();
    store.log[0].record.as_mut().unwrap().name = "plan/0".into();
    store.log[0].history = None;
    let layer = open(store);
    assert_eq!(layer.recovery(), None);
    let mut f = Solve::over(layer);
    unplanned(&f);
    f.plan(&[order(&[7])]);
    assert_eq!((f.told("order"), f.version()), (numbers(&[7]), 2));
    assert_eq!(f.reopened().read(), f.read());
    assert!(Plan::read("plan/0", f.layer.record("plan/0").map(|held| &held.payload).unwrap()).is_ok());
    assert_eq!(plan::edits_of(&Plan::default()), Vec::<Value>::new());
}

// ----- 8: the words -----

/// Never: a sentence or the name of a member says what the solver ought to do.
#[test]
fn nothing_here_says_what_is_good_for_the_solver() {
    let source = std::fs::read_to_string(repository().join("rust/c600-command/src/layer/plan.rs")).unwrap();
    let source = source.to_lowercase();
    for word in ["recommended", "best", "should", "suggest"] {
        assert!(!source.contains(word), "{word}");
    }
}
