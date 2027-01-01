//! The solver's own plan of the 35 orbits, the time spent on each, the page of a day, and Next (ADR-D01.63, .64, .78 and
//! .88, revision 7; P4-H). What must never happen, each with its test here:
//!
//! - An order, a next orbit, a note, a tool or a buffer stands there that the solver did not write.
//! - An edit is made in part, or a refused one leaves something.
//! - An edit takes a redo away, moves the puzzle or makes a preview stale, or an undo takes an edit back.
//! - The plan of one solve is shown in another one.
//! - A tool that is gone is named as another one.
//! - Seconds that count a pause, a gap or a closed program, that stand twice, or that stand on no tile.
//! - A number that is not known is shown as 0.
//! - What was written is lost at a stop, or a journal with a plan that no press makes opens as if nothing was.

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet};
use std::ops::{Deref, DerefMut};
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock, Weak};
use std::time::{Duration, SystemTime};

use c600_command::layer::kept::{Kept, Plan};
use c600_command::layer::solve_record;
use c600_command::layer::timer::Pulse;
use c600_command::{
    code, draft_args, solving, Caller, Clock, CommandLayer, Direction, Error, Fate, Genesis, HeadlessFrames, History,
    Invocation, MemoryStore, ModuleVersions, Note, Provenance, Receipt, RecordValue, Reopen, Secret, Shell, Status,
    Store, Table, Transaction, JUMBLE_ON_ROW, MACRO_SAVE_ROW, RECORD_ROW, SCRAMBLE_ROW,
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

// ----- the clocks and the store -----

/// 31 December 2026, noon.
const NOON: u64 = 1_798_675_200 + 43_200;

thread_local! {
    /// The clock that runs on, and the time of day.
    static CLOCK: Cell<u64> = const { Cell::new(0) };
    static WALL: Cell<u64> = const { Cell::new(NOON) };
}

struct Watch;

impl Clock for Watch {
    fn now(&self) -> Duration {
        Duration::from_secs(CLOCK.get())
    }
}

/// A time of day of the two days that the tests use, `NOON` being 0.
fn utc(at: u64) -> String {
    let (day, rest) = ((at - (NOON - 43_200)) / 86_400, (at - (NOON - 43_200)) % 86_400);
    let day = ["2026-12-31", "2027-01-01", "2027-01-02", "2027-01-03"][day as usize];
    format!("{day}T{:02}:{:02}:{:02}Z", rest / 3_600, rest / 60 % 60, rest % 60)
}

/// The store in memory with the small file beside the journal, in which a worker writes the running seconds every half a
/// minute, as the store on a disk does.
#[derive(Clone, Default)]
struct Disk {
    memory: MemoryStore,
    pulse: RefCell<Weak<Pulse>>,
    file: RefCell<Option<(String, u64)>>,
}

impl Disk {
    fn tick(&self) {
        if let Some(pulse) = self.pulse.borrow().upgrade() {
            let (seconds, gap) = pulse.sample(true);
            if !gap {
                *self.file.borrow_mut() = Some((pulse.key.clone(), seconds));
            }
        }
    }
}

impl Deref for Disk {
    type Target = MemoryStore;
    fn deref(&self) -> &MemoryStore {
        &self.memory
    }
}

impl DerefMut for Disk {
    fn deref_mut(&mut self) -> &mut MemoryStore {
        &mut self.memory
    }
}

impl Store for Disk {
    fn watch_timer(&self, pulse: Weak<Pulse>) {
        *self.pulse.borrow_mut() = pulse;
    }
    fn timer_seconds(&self, key: &str) -> u64 {
        self.file.borrow().as_ref().filter(|(of, _)| of == key).map_or(0, |(_, seconds)| *seconds)
    }
    fn transact(&mut self, transaction: &Transaction) -> Fate {
        self.memory.transact(transaction)
    }
    fn durable(&self, event: &str) -> Option<bool> {
        self.memory.durable(event)
    }
    fn begin(&mut self, genesis: &Genesis) -> Fate {
        self.memory.begin(genesis)
    }
    fn begin_epoch(&mut self, epoch: u64) -> Fate {
        self.memory.begin_epoch(epoch)
    }
    fn note(&mut self, note: &Note) -> bool {
        self.memory.note(note)
    }
    fn notes(&mut self) -> BTreeMap<u64, Note> {
        self.memory.notes()
    }
}

impl Reopen for Disk {
    fn history(&mut self) -> Result<History, Error> {
        self.memory.history()
    }
}

// ----- a solve -----

struct Solve {
    layer: CommandLayer<Disk>,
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
fn open(store: Disk) -> CommandLayer<Disk> {
    for transaction in &store.log {
        let written = json::parse(transaction.to_json().canonical().as_bytes()).unwrap();
        assert_eq!(Transaction::from_json(&written).as_ref(), Some(transaction), "the journal does not read back");
    }
    open_as_it_is(store)
}

fn open_as_it_is(store: Disk) -> CommandLayer<Disk> {
    CommandLayer::open_with_menu(kernel(), Table::h08(), secret(), store, context(), menu()).unwrap()
}

impl Solve {
    fn new() -> Solve {
        let (k, start) = (kernel(), kernel().solved());
        let store = Disk::default();
        let mut layer = CommandLayer::new(k, Table::h08(), secret(), store, "solve", start, ProtectedSet::none());
        layer.pin_menu(context(), menu()).unwrap();
        Solve::over(layer)
    }

    fn over(mut layer: CommandLayer<Disk>) -> Solve {
        layer.set_settle(Duration::ZERO);
        layer.set_provenance(Box::new(Reader));
        layer.set_module_versions(Box::new(Library));
        layer.set_clock(Box::new(Watch));
        layer.set_wall_clock(|| SystemTime::UNIX_EPOCH + Duration::from_secs(WALL.get()));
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

    /// Lets the time go on by `seconds`, in which the worker beside the store writes every half a minute.
    fn wait(&self, seconds: u64) {
        for _ in 0..seconds {
            CLOCK.set(CLOCK.get() + 1);
            WALL.set(WALL.get() + 1);
            if CLOCK.get() % 30 == 0 {
                self.layer.store().tick();
            }
        }
    }

    /// The computer sleeps, and nothing writes.
    fn sleep(&self, seconds: u64) {
        CLOCK.set(CLOCK.get() + seconds);
        WALL.set(WALL.get() + seconds);
    }

    fn start(&mut self) -> u64 {
        self.done("session.timer.start", json::object([]))
    }

    fn pause(&mut self) -> u64 {
        self.done("session.timer.stop", json::object([]))
    }

    /// The seconds of each orbit, and those without a working orbit last, which must be the seconds of the solve.
    #[track_caller]
    fn seconds(&self) -> Option<Vec<i64>> {
        let read = self.read();
        let tiles = read.get("tiles").and_then(Value::as_array).unwrap().iter().map(|tile| tile.get("seconds"));
        let on: Vec<Option<i64>> = tiles
            .chain([read.get("seconds_elsewhere")])
            .map(|seconds| seconds.expect("the seconds").as_i64())
            .collect();
        let whole = self.layer.solve_time().get("seconds").unwrap().as_i64();
        let Some(whole) = whole else {
            assert!(on.iter().all(Option::is_none), "a time that is not known is no 0");
            return None;
        };
        let on: Vec<i64> = on.into_iter().map(|seconds| seconds.expect("known")).collect();
        assert!(on.iter().all(|&seconds| seconds >= 0));
        assert_eq!(on.iter().sum::<i64>(), whole);
        Some(on)
    }

    /// The seconds on `orbit`.
    #[track_caller]
    fn on(&self, orbit: usize) -> i64 {
        self.seconds().expect("a time")[orbit]
    }

    fn day(&self, since: u64) -> Value {
        self.layer.solve_day(&json::object([("since", text(&utc(since)))])).unwrap()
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
        // A time that runs is paused first.
        assert!(landed(&self.press("operation.execute", args)));
        self.layer.position().order
    }

    fn jumble(&mut self) {
        let revision = self.layer.revision().to_json();
        self.done(JUMBLE_ON_ROW, json::object([("revision", revision)]));
        assert_eq!(self.layer.revision().mode, "jumble_on");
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
fn left(layer: &CommandLayer<Disk>) -> Vec<i64> {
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
    let tile = format!(
        r#"{{"orbit": 4, "left": 3, "pieces": {}, "lock": "none", {said}, "aside": false, "seconds": null}}"#,
        own.len()
    );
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
    // So does one that a closed layer holds, whole or in part, until the layer is open.
    let holds = json::object([
        ("groups", Value::Array(Vec::new())),
        ("orbits", numbers(&[9])),
        ("pieces", numbers(&[places(5)[0]])),
        ("places", numbers(&[places(4)[0]])),
    ]);
    f.done(
        "protection.layer.save",
        json::object([("holds", holds), ("name", text("Cross")), ("on", Value::Bool(true))]),
    );
    let locks = |f: &Solve| [4, 5, 6, 7, 9].map(|orbit| f.tile(orbit, "lock"));
    assert_eq!(locks(&f), ["partial", "partial", "none", "whole", "whole"].map(text));
    let layer = json::object([("record", text("lock/1")), ("version", number(1))]);
    let open = [("confirm", Value::Bool(true)), ("layer", layer), ("on", Value::Bool(false))];
    f.done("protection.layer.switch", json::object(open));
    assert_eq!(locks(&f), ["none", "none", "none", "whole", "none"].map(text));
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

// ----- 3: the time on each orbit -----

/// The place of the seconds without a working orbit.
const ELSEWHERE: usize = 35;

/// Never: a pause, a gap or a closed program is counted, or the time of one orbit stands on another one.
#[test]
fn the_time_of_an_orbit_is_the_running_time_between_two_switches() {
    let mut f = Solve::new();
    assert_eq!(f.seconds(), None, "no time was ever taken");
    f.start();
    f.wait(5);
    f.switch(4);
    f.wait(100);
    f.pause();
    f.wait(1_000);
    f.switch(7);
    f.start();
    f.wait(20);
    let of = |f: &Solve| [4, 7, 9, ELSEWHERE].map(|place| f.on(place));
    assert_eq!(of(&f), [100, 20, 0, 5], "while the time runs");
    // The second history takes the switch back, and the time goes to the orbit that stands then.
    f.desk_undo();
    f.wait(40);
    f.switch(9);
    f.wait(9);
    f.turn(&star(4));
    f.wait(1);
    assert_eq!(of(&f), [140, 20, 10, 5]);
    // The computer sleeps for an hour: nothing after the last mark of the worker counts, also not for a later orbit.
    let marked = f.layer.store().file.borrow().as_ref().unwrap().1 as i64;
    f.sleep(3_600);
    f.switch(12);
    f.wait(50);
    assert_eq!(f.seconds().unwrap().iter().sum::<i64>(), 105 + marked);
    assert_eq!((f.on(7), f.on(12)), (20, 0));
    f.pause();
    let stood = f.seconds();
    assert_eq!(f.reopened().seconds(), stood);
}

/// The interval of the running time that the test keeps for itself, in the seconds of its own clock.
#[derive(Clone, Copy, Debug)]
struct Span {
    solve: u64,
    place: usize,
    from: u64,
    to: u64,
}

/// Never: a second is lost, counted twice or on another orbit, over any order of starts, pauses, switches, steps back, new
/// solves, sleeps, ends of the program and openings. 300 runs against the test's own list, with the page of the day from a
/// time that is chosen at random.
#[test]
fn every_second_of_300_runs_stands_on_its_orbit() {
    let mut dice = Dice(0xD1B5_4A32_D192_ED03);
    let (mut slept, mut killed, mut solves, mut cut) = (0, 0, 0, 0);
    for run in 0..300 {
        WALL.set(NOON + dice.next(100_000) as u64);
        let began = WALL.get();
        let mut f = Solve::new();
        let place = |f: &Solve| (f.layer.completion().solve, f.layer.working_orbit().unwrap_or(ELSEWHERE));
        // What runs: where it began, and what it has of whole seconds behind it.
        let (mut spans, mut running): (Vec<Span>, Option<(u64, Vec<Span>)>) = (Vec::new(), None);
        // Ends what runs with the seconds that count.
        let end = |running: &mut Option<(u64, Vec<Span>)>, spans: &mut Vec<Span>, counted: u64| {
            let (start, own) = running.take().unwrap();
            spans.extend(
                own.into_iter().map(|span| Span { to: span.to.min(start + counted), ..span }).filter(|s| s.from < s.to),
            );
        };
        let frozen = |f: &Solve| f.layer.timer_interrupted();
        let on_disk = |f: &Solve| f.layer.store().file.borrow().as_ref().map_or(0, |(_, seconds)| *seconds);
        for _ in 0..6 + dice.next(14) {
            let (before, solve_place) = (WALL.get(), place(&f));
            match dice.next(12) {
                0..=4 => f.wait(dice.next(130) as u64),
                5 => {
                    slept += 1;
                    f.sleep(61 + dice.next(20_000) as u64)
                }
                6 | 7 if running.is_none() => {
                    f.start();
                    *f.layer.store().file.borrow_mut() = None;
                    running = Some((WALL.get(), Vec::new()));
                }
                6 | 7 => {
                    let counted = if frozen(&f) { on_disk(&f) } else { WALL.get() - running.as_ref().unwrap().0 };
                    f.pause();
                    end(&mut running, &mut spans, counted);
                }
                8 | 9 => {
                    let orbit = dice.next(35) as i64;
                    if f.layer.working_orbit() != Some(orbit as usize) {
                        f.switch(orbit);
                    } else if f.layer.desk_hint(Direction::Undo).is_some() {
                        f.desk_undo();
                    }
                }
                10 if dice.next(4) == 0 => {
                    let counted =
                        running.as_ref().map(|(start, _)| if frozen(&f) { on_disk(&f) } else { WALL.get() - start });
                    f.scramble();
                    counted.into_iter().for_each(|counted| end(&mut running, &mut spans, counted));
                    solves += 1;
                }
                10 => f.wait(1),
                _ => {
                    // The program ends without a word, and is opened later.
                    if running.is_some() {
                        killed += 1;
                        let counted = on_disk(&f);
                        end(&mut running, &mut spans, counted);
                    }
                    let store = f.layer.store().clone();
                    WALL.set(WALL.get() + dice.next(5_000) as u64);
                    f = Solve::over(open(store));
                    assert_eq!(f.layer.recovery(), None);
                }
            }
            if let Some((_, own)) = running.as_mut().filter(|_| WALL.get() > before) {
                let (solve, place) = solve_place;
                own.push(Span { solve, place, from: before, to: WALL.get() });
            }
            let counted = running.as_ref().map(|(start, _)| if frozen(&f) { on_disk(&f) } else { WALL.get() - start });
            let mut now = spans.clone();
            counted.into_iter().for_each(|counted| end(&mut running.clone(), &mut now, counted));
            let present = f.layer.completion().solve;
            let mut expected = [0i64; ELSEWHERE + 1];
            for span in now.iter().filter(|span| span.solve == present) {
                expected[span.place] += (span.to - span.from) as i64;
            }
            if let Some(seconds) = f.seconds() {
                assert_eq!(seconds, expected, "run {run}");
            } else {
                assert!(now.iter().all(|span| span.solve != present));
            }
            let since = began + dice.next((WALL.get() - began + 2) as usize) as u64;
            let after: u64 = now.iter().map(|span| span.to.saturating_sub(span.from.max(since))).sum();
            cut += usize::from(now.iter().any(|span| span.from < since && since < span.to));
            let told = f.day(since).get("seconds").unwrap().clone();
            assert!(
                told == number(after as i64) || (told == Value::Null && now.is_empty()),
                "run {run}: {}",
                told.canonical()
            );
        }
    }
    assert!(slept > 100 && killed > 50 && solves > 20 && cut > 100, "{slept} {killed} {solves} {cut}");
}

/// Never: a stretch over midnight stands on one day. And a clock that somebody sets, or an action without a time, moves
/// seconds from one orbit to another at the most: all of them stay the time of the solve.
#[test]
fn a_stretch_is_cut_at_midnight_and_stays_whole_under_a_clock_that_is_set() {
    let mut f = Solve::new();
    WALL.set(NOON + 43_200 - 100);
    f.switch(4);
    f.start();
    f.wait(250);
    let midnight = NOON + 43_200;
    let seconds = |f: &Solve, since: u64| f.day(since).get("seconds").unwrap().as_i64();
    assert_eq!(
        [midnight, midnight - 86_400, midnight + 86_400].map(|at| seconds(&f, at)),
        [Some(150), Some(250), Some(0)]
    );
    f.pause();
    assert_eq!([midnight, midnight - 86_400].map(|at| seconds(&f.reopened(), at)), [Some(150), Some(250)]);
    assert_eq!(f.on(4), 250);
    for set in [WALL.get() - 40_000, WALL.get() + 40_000] {
        f.start();
        f.wait(10);
        WALL.set(set);
        f.switch(7);
        f.wait(10);
        f.switch(4);
        f.pause();
    }
    assert_eq!(f.seconds().unwrap().iter().sum::<i64>(), 290);
    f.layer.store_mut().refuse_notes = true;
    f.start();
    f.wait(10);
    f.switch(9);
    f.wait(10);
    f.pause();
    assert_eq!(f.seconds().unwrap().iter().sum::<i64>(), 310);
    assert_eq!(f.reopened().seconds(), f.seconds());
}

// ----- the page of a day -----

/// The page as the window builds against it, and what was done before midnight on no page of the day after.
#[test]
fn the_day_has_what_was_done_since() {
    let mut f = Solve::new();
    let name = |name: &str| json::object([("done", text("")), ("name", text(name))]);
    let mark = |f: &mut Solve, name: &str, again: bool| {
        let revision = ("revision", f.layer.revision().to_json());
        let args = json::object([("name", text(name)), revision]);
        let Value::Object(mut args) = args else { unreachable!() };
        args.extend(again.then(|| ("confirm".to_owned(), Value::Bool(true))));
        f.done("session.checkpoint.save", Value::Object(args));
    };
    let midnight = NOON + 43_200;
    let page = |read: &str| {
        let read = read.replace("SINCE", &utc(midnight));
        json::parse(read.as_bytes()).unwrap()
    };
    let nothing = r#"{"since": "SINCE", "commits": 0, "turns": 0, "seconds": SECONDS, "finished": [], "goals": [],
        "macros": [], "macros_omitted": 0, "marks": 0, "tomorrow": null}"#;
    assert_eq!(f.day(midnight), page(&nothing.replace("SECONDS", "null")));
    f.save("ring", &star(4));
    f.start();
    f.wait(10);
    f.done("solve.goal.begin", name("the day before"));
    f.turn(&star(4));
    f.turn(&star(7));
    f.turn(&back(&star(4)));
    mark(&mut f, "one", false);
    f.done("solve.goal.begin", name("first ring"));
    f.pause();
    assert_eq!(f.day(midnight), page(&nothing.replace("SECONDS", "0")));
    let before = f.day(NOON);
    let of = |page: &Value, name: &str| page.get(name).unwrap_or_else(|| panic!("no `{name}`")).clone();
    let turns = (2 * star(4).len() + star(7).len()) as i64;
    assert_eq!((of(&before, "commits"), of(&before, "turns")), (number(3), number(turns)));
    assert_eq!((of(&before, "finished"), of(&before, "marks")), (numbers(&[4]), number(1)));
    assert_eq!(of(&before, "goals"), Value::Array(vec![text("the day before")]));

    WALL.set(midnight + 3_600);
    f.start();
    f.turn(&back(&star(7)));
    f.wait(20);
    let macro_word = json::object([("draft", json::object([("macro", macro_tool("ring", 1))]))]);
    for _ in 0..2 {
        let shown = f.preview(macro_word.clone());
        f.done("operation.execute", shown);
    }
    f.turn(&star(9));
    f.undo();
    f.done("solve.goal.end", json::object([("goal", read(r#"{"record": "goal/2", "version": 1}"#))]));
    f.done("solve.goal.begin", name("open"));
    mark(&mut f, "one", true);
    mark(&mut f, "two", false);
    f.plan(&[edit("tomorrow", None, text("finish the third ring"))]);
    let turns = star(7).len() + 2 * star(4).len();
    let now = format!(
        r#"{{"since": "SINCE", "commits": 3, "turns": {turns}, "seconds": 20, "finished": [7], "goals": ["first ring"],
        "macros": [{{"name": "ring", "times": 2}}], "macros_omitted": 0, "marks": 2,
        "tomorrow": "finish the third ring"}}"#
    );
    assert_eq!(f.day(midnight), page(&now));
    f.pause();
    assert_eq!(f.reopened().day(midnight), page(&now));
    // Another solve on the same day: what was done in the one before it stays done.
    f.scramble();
    let after = f.day(midnight);
    assert_eq!(["commits", "finished"].map(|name| of(&after, name)), [number(3), numbers(&[7])]);
    assert_eq!(of(&after, "tomorrow"), Value::Null, "the line belongs to the plan of the solve before");
    f.turn(&star(9));
    assert_eq!(of(&f.day(midnight), "commits"), number(4));
}

/// Never: what is done in the first second of a day stands on the day before.
#[test]
fn a_day_begins_with_its_first_second() {
    let mut f = Solve::new();
    let midnight = NOON + 43_200;
    WALL.set(midnight - 1);
    f.done("solve.goal.begin", json::object([("done", text("")), ("name", text("the last one"))]));
    f.turn(&star(4));
    WALL.set(midnight);
    f.done("solve.goal.end", json::object([("goal", read(r#"{"record": "goal/1", "version": 1}"#))]));
    f.turn(&back(&star(4)));
    let of = |since: u64| ["commits", "finished", "goals"].map(|name| f.day(since).get(name).unwrap().clone());
    let goals = Value::Array(vec![text("the last one")]);
    assert_eq!(of(midnight), [number(1), numbers(&[4]), goals.clone()]);
    assert_eq!(of(midnight - 1), [number(2), numbers(&[4]), goals]);
    assert_eq!(of(midnight + 1), [number(0), numbers(&[]), Value::Array(vec![])]);
}

/// Never: the page of a day reads the whole line of the session again for each of its solves.
#[test]
fn the_day_reads_the_line_once() {
    let mut f = Solve::new();
    for _ in 0..4 {
        f.turn(&star(4));
        f.turn(&star(7));
        f.scramble();
    }
    f.turn(&star(9));
    let before = solve_record::probe::lines();
    assert_eq!(f.day(NOON - 100).get("commits"), Some(&number(9)));
    assert_eq!(solve_record::probe::lines() - before, 1);
}

/// Never: a number that nobody knows is 0, or an action without a time stands on a day.
#[test]
fn what_is_not_known_of_a_day_is_null() {
    let mut f = Solve::new();
    f.turn(&star(4));
    let of = |f: &Solve, name: &str| f.day(NOON - 100).get(name).unwrap().clone();
    assert_eq!((of(&f, "commits"), of(&f, "seconds")), (number(1), Value::Null));
    f.layer.store_mut().refuse_notes = true;
    f.turn(&back(&star(4)));
    assert_eq!((of(&f, "commits"), of(&f, "finished")), (number(1), numbers(&[])), "it has no time");
    f.layer.store_mut().refuse_notes = false;
    f.turn(&star(7));
    f.turn(&back(&star(7)));
    f.jumble();
    assert_eq!((of(&f, "commits"), of(&f, "finished")), (number(3), numbers(&[7])), "the turns before Jumble stand");
    let asked = [
        json::object([]),
        json::object([("since", number(1))]),
        json::object([("since", text("2026-12-31"))]),
        json::object([("since", text("2026-02-30T00:00:00Z"))]),
        json::object([("since", text("2026-12-31T00:00:00+01:00"))]),
        json::object([("since", text("2026-12-31T00:00:00Z")), ("solve", number(0))]),
    ];
    for asked in asked {
        assert_eq!(f.layer.solve_day(&asked).unwrap_err().code, code::ARGUMENT_FORM, "{}", asked.canonical());
    }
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
    f.jumble();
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

/// Never: a macro that a step back and the step again brought back is said to be missing. It stands at a later version, as
/// every record does (KN0.8), and is the macro that the plan names: the plan says at which version, and takes it over.
/// Another macro in its place is another one, whatever its version.
#[test]
fn a_tool_that_came_back_is_the_tool_of_the_plan() {
    let mut f = Solve::new();
    f.turn(&star(4));
    f.save("ring", &star(4));
    f.plan(&[order(&[4]), edit("tool", Some(4), macro_tool("ring", 1))]);
    let tool = |missing: bool, version: i64| {
        let Value::Object(mut tool) = macro_tool("ring", version) else { unreachable!() };
        tool.extend([("name".to_owned(), text("ring")), ("missing".to_owned(), Value::Bool(missing))]);
        Value::Object(tool)
    };
    let told = |f: &Solve, tool: Value| {
        for f in [f, &f.reopened()] {
            assert_eq!((f.tile(4, "tool"), f.told("next").get("tool")), (tool.clone(), Some(&tool)));
        }
    };
    f.desk_undo();
    told(&f, tool(true, 1));
    f.refuses(TAKE, f.taking(4, true, false), code::NAMED_OBJECT_INVALID);
    f.desk_redo();
    told(&f, tool(false, 3));
    f.save("ring", &star(7));
    told(&f, tool(true, 1));
    f.refuses(TAKE, f.taking(4, true, false), code::NAMED_OBJECT_INVALID);
    f.desk_undo();
    told(&f, tool(false, 5));
    f.switch(4);
    let receipt = f.press(TAKE, f.taking(4, true, false));
    let Status::Completed(done) = &receipt.status else { panic!("{:?}", receipt.status) };
    let taken = f.layer.plan_taken(&done.result.as_ref().unwrap().digest).unwrap();
    assert_eq!(taken.get("tool"), Some(&macro_tool("ring", 5)));
    // At a version that never stood there is nothing, also where the macro itself stands.
    f.plan(&[edit("tool", Some(4), macro_tool("ring", 6))]);
    told(&f, tool(true, 6));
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
    assert_eq!(f.reopened().layer.plan_edits(), [order(&[7])]);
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

// ----- 4: taking the plan over -----

/// What the solver works with: the orbit, the Target as a pair and the two buffers.
type Hands = (Option<i64>, Option<(i64, i64)>, [Option<i64>; 2]);

impl Solve {
    fn hands(&self) -> Hands {
        let roles = self.layer.roles().unwrap();
        let target = roles.target.map(|target| (target.wanted, target.place.position));
        (roles.orbit, target, roles.buffers.map(|buffer| buffer.map(|buffer| buffer.position)))
    }

    /// The arguments that take the plan over as it stands now.
    fn taking(&self, orbit: i64, tool: bool, buffers: bool) -> Value {
        let ticks = [("tool", Value::Bool(tool)), ("buffers", Value::Bool(buffers))];
        let [tool, buffers] = ticks;
        json::object([("orbit", number(orbit)), ("plan", self.told("plan")), tool, buffers])
    }

    fn target(&mut self, piece: i64, destination: i64) -> u64 {
        let args = [("destination", number(destination)), ("piece", number(piece))];
        self.done("target.current.set", json::object(args))
    }

    fn buffer(&mut self, role: &str, position: i64) -> u64 {
        self.done("buffer.assign", json::object([("position", number(position)), ("role", text(role))]))
    }

    /// The orbit 7 with a Target and both buffers.
    fn busy(&mut self) {
        let own = places(7);
        self.switch(7);
        self.target(own[10], own[11]);
        self.buffer("A", own[12]);
        self.buffer("B", own[13]);
    }

    /// Everything that a take-over leaves as it is.
    fn still(&self) -> (Option<u64>, String, String, Vec<usize>, u64, Value) {
        let now = self.layer.revision();
        let state = format!("{} {} {} {} {}", now.head, now.state, now.digest, now.protection, now.epoch);
        let locks = format!("{:?}", self.layer.policy());
        let preview = self.layer.preview().map(|preview| preview.id);
        let undo = self.layer.undo_hint(Direction::Undo).map_or(0, |hint| hint.target);
        (preview, state, locks, self.layer.protected().orbits().to_vec(), undo, self.told("order"))
    }
}

fn sure(args: Value) -> Value {
    let Value::Object(mut args) = args else { unreachable!() };
    args.insert("confirm".into(), Value::Bool(true));
    Value::Object(args)
}

const TAKE: &str = "solve.plan.take";
const NEXT: [&str; 3] = ["target.next.set", "target.next.clear", "target.next.activate"];

/// Never: a take-over changes something that the solver did not tick, prepares, runs or locks something, or cannot be taken
/// back in one step. Each of the four ticks, with and without old roles, live and after an opening.
#[test]
fn one_press_takes_the_ticked_lines_over_and_one_step_brings_all_back() {
    let own = places(4);
    let mut base = Solve::new();
    base.turn(&star(4));
    base.save("ring", &star(4));
    base.done("protection.orbit.set", json::object([("confirm", Value::Bool(true)), ("orbits", numbers(&[9]))]));
    base.plan(&[
        order(&[4]),
        edit("tool", Some(4), macro_tool("ring", 1)),
        edit("buffers", Some(4), numbers(&[own[3], own[5]])),
    ]);
    let mut busy = base.reopened();
    busy.busy();
    for (from, old) in [(&base, false), (&busy, true)] {
        for (tool, buffers) in [(false, false), (false, true), (true, false), (true, true)] {
            let mut f = from.reopened();
            let (before, still) = (f.hands(), f.still());
            let args = f.taking(4, tool, buffers);
            if old {
                let detail = f.refuses(TAKE, args.clone(), code::CONFIRMATION_REQUIRED);
                for named in ["Target", "buffer A", "buffer B"] {
                    assert!(detail.contains(named), "{detail}");
                }
                f.done(TAKE, sure(args));
            } else {
                f.done(TAKE, args);
            }
            let pair = if buffers { [Some(own[3]), Some(own[5])] } else { [None, None] };
            assert_eq!(f.hands(), (Some(4), None, pair), "{old} {tool} {buffers}");
            assert_eq!(f.still(), still);
            let mut g = f.reopened();
            assert_eq!(g.hands(), f.hands());
            for f in [&mut f, &mut g] {
                f.desk_undo();
                assert_eq!(f.hands(), before);
                f.desk_redo();
                assert_eq!(f.hands(), (Some(4), None, pair));
                f.desk_undo();
                assert_eq!(f.reopened().hands(), before);
            }
        }
    }
    // Anybody may press it without the question where nothing is let go, and with it all the same.
    let mut f = base.reopened();
    f.done(TAKE, sure(f.taking(4, false, false)));
    assert_eq!(f.reopened().hands(), (Some(4), None, [None, None]));
}

/// Never: something is taken over that the plan does not have, another tool stands in for one that is gone, or a refused
/// press leaves something. What holds first is said first.
#[test]
fn a_take_over_is_refused_by_name_and_leaves_everything() {
    let own = places(4);
    let mut f = Solve::new();
    f.turn(&star(4));
    f.turn(&star(7));
    f.turn(&star(12));
    f.busy();
    // An empty plan has no orbit that is next, also where the solver works on one.
    let of = |version: i64| json::object([("record", text("plan/0")), ("version", number(version))]);
    f.refuses(TAKE, f.taking(7, false, false), code::ARGUMENT_FORM);
    f.refuses(TAKE, args_with(f.taking(7, false, false), "plan", of(1)), code::REVISION_GONE);
    f.plan(&[order(&[4, 12])]);
    let older = f.taking(4, false, false);
    f.plan(&[edit("note", Some(4), text("n"))]);
    f.refuses(TAKE, older.clone(), code::REVISION_GONE);
    f.refuses(TAKE, sure(older), code::REVISION_GONE);
    for orbit in [12, 7, 0] {
        f.refuses(TAKE, f.taking(orbit, true, true), code::REVISION_GONE);
    }
    for orbit in [35, -1] {
        f.refuses(TAKE, f.taking(orbit, false, false), code::NAMED_OBJECT_INVALID);
    }
    // The plan has neither a tool nor buffers.
    let named = |f: &mut Solve, tool: bool, buffers: bool, word: &str| {
        // It is refused before the question.
        let detail = f.refuses(TAKE, f.taking(4, tool, buffers), code::NAMED_OBJECT_INVALID);
        assert!(detail.contains(word), "{detail}");
        assert_eq!(f.layer.availability_for(TAKE, &f.taking(4, tool, buffers)).unwrap_err().detail, detail);
    };
    named(&mut f, true, false, "tool");
    named(&mut f, false, true, "buffer A and buffer B");
    f.plan(&[edit("buffers", Some(4), Value::Array(vec![number(own[0]), Value::Null]))]);
    named(&mut f, false, true, "buffer B");
    f.plan(&[edit("buffers", Some(4), Value::Array(vec![Value::Null, number(own[0])]))]);
    named(&mut f, false, true, "buffer A");
    f.plan(&[edit("buffers", Some(4), numbers(&own[..2]))]);
    // A tool that is not there: no such macro, an older and a later version of one, a module that is gone and one of which
    // nobody can say it.
    f.plan(&[edit("tool", Some(4), macro_tool("ring", 1))]);
    named(&mut f, true, true, "ring");
    f.save("ring", &star(4));
    f.save("ring", &star(7));
    named(&mut f, true, true, "ring");
    f.plan(&[edit("tool", Some(4), macro_tool("ring", 3))]);
    named(&mut f, true, true, "ring");
    for module in ["cycles@2", "far"] {
        f.plan(&[edit("tool", Some(4), json::object([("module", text(module))]))]);
        named(&mut f, true, true, module);
    }
    let args = |change: &dyn Fn(&mut BTreeMap<String, Value>)| {
        let Value::Object(mut args) = f.taking(4, false, true) else { unreachable!() };
        change(&mut args);
        Value::Object(args)
    };
    let wrong = [
        args(&|args| drop(args.remove("tool"))),
        args(&|args| drop(args.insert("tool".into(), Value::Null))),
        args(&|args| drop(args.insert("buffers".into(), number(1)))),
        args(&|args| drop(args.insert("orbit".into(), text("4")))),
        args(&|args| drop(args.insert("confirm".into(), Value::Null))),
        args(&|args| drop(args.insert("plan".into(), text("plan/0")))),
        args(&|args| drop(args.insert("note".into(), Value::Bool(true)))),
        args(&|args| drop(args.insert("plan".into(), macro_tool("ring", 1)))),
    ];
    for wrong in wrong {
        f.refuses(TAKE, wrong, code::ARGUMENT_FORM);
    }
    let stolen =
        json::object([("record", text("plan/9")), ("version", f.told("plan").get("version").unwrap().clone())]);
    f.refuses(TAKE, args_with(f.taking(4, false, true), "plan", stolen), code::REVISION_GONE);
    // A module that is there, by its name and by its version.
    for module in ["words", "cycles@3"] {
        f.plan(&[edit("tool", Some(4), json::object([("module", text(module))]))]);
        f.done(TAKE, sure(f.taking(4, true, true)));
        assert_eq!(f.reopened().hands(), (Some(4), None, [Some(own[0]), Some(own[1])]));
        f.desk_undo();
    }
    // A write that the disk refuses takes nothing over.
    let before = f.stands();
    f.layer.store_mut().inject.push_back(Fate::RolledBack(Error::new(code::READ_ONLY_RECOVERY, "the disk is full")));
    assert!(!landed(&f.press(TAKE, sure(f.taking(4, true, true)))));
    assert_eq!(f.stands(), before);
    // The plan of another solve.
    let other = f.taking(4, false, false);
    f.scramble();
    f.refuses(TAKE, other, code::REVISION_GONE);
    // Turned back, the orbit is finished and is not next any more.
    f.undo();
    let stale = f.taking(4, false, false);
    f.turn(&back(&star(4)));
    f.refuses(TAKE, stale, code::REVISION_GONE);
    f.undo();
    f.jumble();
    f.refuses(TAKE, f.taking(4, false, false), code::RETAINED_TOOL_NEEDS_JUMBLE_OFF);
    // No program takes a plan over.
    let args = f.taking(4, false, false);
    f.not_for_programs(TAKE, args);
}

fn args_with(args: Value, name: &str, to: Value) -> Value {
    let Value::Object(mut args) = args else { unreachable!() };
    args.insert(name.into(), to);
    Value::Object(args)
}

impl Solve {
    #[track_caller]
    fn not_for_programs(&mut self, row: &str, args: Value) {
        let (before, epoch) = (self.stands(), self.layer.revision().epoch);
        let invocation = Invocation { command: "r".into(), row: row.into(), args, token: None, epoch, budget: None };
        let receipt = self.layer.invoke(&Caller::Runtime { run: "job-1".into() }, invocation);
        assert_eq!(refusal(&receipt).code, code::NOT_GRANTED, "{row}");
        assert_eq!(self.stands(), before);
    }
}

/// Where the solver works on the orbit already, only the buffers that change are let go and asked for.
#[test]
fn on_the_orbit_that_is_worked_on_only_the_buffers_change() {
    let own = places(4);
    let mut f = Solve::new();
    f.turn(&star(4));
    f.plan(&[order(&[4]), edit("buffers", Some(4), numbers(&own[..2]))]);
    f.switch(4);
    f.target(own[5], own[6]);
    // Nothing would change.
    f.refuses(TAKE, f.taking(4, false, false), code::NAMED_OBJECT_INVALID);
    // No buffer is set, so nothing is let go.
    f.done(TAKE, f.taking(4, false, true));
    assert_eq!(f.hands(), (Some(4), Some((own[5], own[6])), [Some(own[0]), Some(own[1])]));
    f.refuses(TAKE, f.taking(4, false, true), code::NAMED_OBJECT_INVALID);
    f.plan(&[edit("buffers", Some(4), numbers(&[own[0], own[2]]))]);
    let detail = f.refuses(TAKE, f.taking(4, false, true), code::CONFIRMATION_REQUIRED);
    assert!(detail.contains("buffer B") && !detail.contains("buffer A") && !detail.contains("Target"), "{detail}");
    let before = f.hands();
    f.done(TAKE, sure(f.taking(4, false, true)));
    let after = (Some(4), Some((own[5], own[6])), [Some(own[0]), Some(own[2])]);
    assert_eq!((f.hands(), f.reopened().hands()), (after, after));
    f.desk_undo();
    assert_eq!(f.hands(), before);
    // The two buffers change places: both are let go.
    f.plan(&[edit("buffers", Some(4), numbers(&[own[1], own[0]]))]);
    f.done(TAKE, sure(f.taking(4, false, true)));
    assert_eq!(f.hands().2, [Some(own[1]), Some(own[0])]);
    // The Target stays, so no buffer goes to its position.
    f.plan(&[edit("buffers", Some(4), numbers(&[own[1], own[6]]))]);
    let detail = f.refuses(TAKE, sure(f.taking(4, false, true)), code::NAMED_OBJECT_INVALID);
    assert!(detail.contains("Target"), "{detail}");
}

/// Never: the tool of the sheet cannot be taken because the solver is on the orbit already, or a press that changes no role
/// costs the solver a step back, a redo or a question.
#[test]
fn on_the_orbit_that_is_worked_on_the_tool_alone_can_be_taken() {
    let own = places(4);
    let mut f = Solve::new();
    f.turn(&star(4));
    f.save("ring", &star(4));
    let tool = macro_tool("ring", 1);
    f.plan(&[order(&[4]), edit("tool", Some(4), tool.clone()), edit("buffers", Some(4), numbers(&own[..2]))]);
    f.switch(4);
    f.target(own[5], own[6]);
    f.buffer("A", own[0]);
    f.buffer("B", own[1]);
    f.buffer("B", own[2]);
    f.desk_undo();
    let redo = f.layer.desk_hint(Direction::Redo);
    assert!(redo.is_some());
    // The tool without the buffers, and the tool with the buffers as they stand.
    for buffers in [false, true] {
        let before = f.stands();
        let receipt = f.press(TAKE, f.taking(4, true, buffers));
        let Status::Completed(done) = &receipt.status else { panic!("{:?}", receipt.status) };
        let taken = f.layer.plan_taken(&done.result.as_ref().unwrap().digest).unwrap();
        assert_eq!((taken.get("tool"), taken.get("orbit")), (Some(&tool), Some(&number(4))));
        assert_eq!(taken.get("plan"), Some(&f.told("plan")));
        assert_eq!(f.stands(), before, "nothing of the roles changed, so it is no step of a history");
        assert_eq!(f.layer.desk_hint(Direction::Redo), redo);
    }
    assert_eq!(f.reopened().hands(), f.hands());
    // Without the tool there is nothing to take, and a tool that is gone is refused here as elsewhere.
    for buffers in [false, true] {
        f.refuses(TAKE, f.taking(4, false, buffers), code::NAMED_OBJECT_INVALID);
    }
    f.plan(&[edit("tool", Some(4), macro_tool("ring", 2))]);
    f.refuses(TAKE, f.taking(4, true, false), code::NAMED_OBJECT_INVALID);
    f.plan(&[edit("tool", Some(4), Value::Null)]);
    f.refuses(TAKE, f.taking(4, true, false), code::NAMED_OBJECT_INVALID);
    // A buffer that the tool is taken with still changes as one step, after the question.
    f.plan(&[edit("tool", Some(4), tool), edit("buffers", Some(4), numbers(&[own[0], own[3]]))]);
    f.refuses(TAKE, f.taking(4, true, true), code::CONFIRMATION_REQUIRED);
    f.done(TAKE, sure(f.taking(4, true, true)));
    assert_eq!(f.hands().2, [Some(own[0]), Some(own[3])]);
    // No journal has an action for the tool alone.
    let mut store = f.layer.store().clone();
    let last = store.log.last_mut().unwrap();
    last.records.clear();
    last.confirm = false;
    assert!(open_as_it_is(store).recovery().is_some());
}

/// Never: a journal with a take-over, or a Next, that no press of the solver makes opens as if nothing was.
#[test]
fn a_take_over_that_no_press_makes_stops_the_opening() {
    let own = places(4);
    let mut f = Solve::new();
    f.turn(&star(4));
    f.save("ring", &star(4));
    let tool = edit("tool", Some(4), macro_tool("ring", 1));
    f.plan(&[order(&[4]), tool, edit("buffers", Some(4), numbers(&own[..2]))]);
    f.busy();
    f.next_at(4, 5, 6);
    let kept = f.log().len() - 1;
    f.done(TAKE, sure(f.taking(4, true, true)));
    let taken = f.log().len() - 1;
    f.activate();
    let activated = f.log().len() - 1;
    f.next_at(7, 1, 2);
    f.clear();
    let cleared = f.log().len() - 1;
    let opens = |change: &dyn Fn(&mut Vec<Transaction>)| {
        let mut store = f.layer.store().clone();
        change(&mut store.log);
        open_as_it_is(store).recovery().is_none()
    };
    assert!(opens(&|_| {}));
    let payload = |log: &mut Vec<Transaction>, at: usize, name: &str, to: Value| {
        let write = log[at].records.iter_mut().find(|write| write.name == name).unwrap();
        let value = write.value.as_mut().unwrap();
        *value = RecordValue { payload: to, provenance: value.provenance.clone() };
    };
    let position = |position: i64| json::object([("position", number(position))]);
    assert!(!opens(&|log| payload(log, taken, "solving/buffer/a", position(own[2]))), "a buffer that nobody planned");
    assert!(!opens(&|log| payload(log, taken, "solving/buffer/a", Value::Null)), "one buffer alone");
    assert!(!opens(&|log| payload(log, taken, "solving/orbit", json::object([("orbit", number(5))]))));
    assert!(!opens(&|log| payload(log, taken, "solving/target", read(r#"{"piece": 1, "destination": 1}"#))));
    assert!(!opens(&|log| log[taken].confirm = false), "it let go of roles without the question");
    let pair =
        |piece: i64, destination: i64| json::object([("destination", number(destination)), ("piece", number(piece))]);
    assert!(opens(&|log| {
        log.truncate(kept + 1);
        payload(log, kept, "solving/next", pair(own[7], own[6]))
    }));
    assert!(!opens(&|log| payload(log, kept, "solving/next", pair(own[5], places(5)[0]))));
    assert!(!opens(&|log| payload(log, activated, "solving/next", pair(own[5], own[6]))), "it stays Next");
    assert!(!opens(&|log| payload(log, activated, "solving/target", pair(own[5], own[7]))));
    for at in [kept, taken, activated, cleared] {
        assert!(!opens(&|log| log[at].result = Some("0".repeat(64))), "{at}");
        assert!(!opens(&|log| log[at].caller = Caller::Runtime { run: "job-1".into() }), "{at}");
        assert!(!opens(&|log| log[at].confirm = !log[at].confirm), "{at}");
        assert!(!opens(&|log| drop(log[at].records.pop())), "{at}");
        assert!(!opens(&|log| log[at].row = SWITCH.into()), "{at}");
    }
}

// ----- 7: Next, the piece kept for afterwards -----

impl Solve {
    fn kept(&self) -> Value {
        self.layer.next_piece().unwrap().unwrap_or(Value::Null)
    }

    /// Keeps the piece and the position of `orbit` at these two indexes.
    #[track_caller]
    fn next_at(&mut self, orbit: i64, piece: usize, destination: usize) -> u64 {
        let own = places(orbit);
        let args = [("destination", number(own[destination])), ("piece", number(own[piece]))];
        self.done(NEXT[0], json::object(args))
    }

    fn bookmark(&self) -> Value {
        let version = self.kept().get("version").expect("a Next").clone();
        json::object([("bookmark", json::object([("record", text("solving/next")), ("version", version)]))])
    }

    #[track_caller]
    fn clear(&mut self) -> u64 {
        self.done(NEXT[1], self.bookmark())
    }

    #[track_caller]
    fn activate(&mut self) -> u64 {
        self.done(NEXT[2], self.bookmark())
    }
}

/// Never: a record under the name of Next that another row wrote while the name was free counts as the solver's Next.
#[test]
fn a_record_that_another_row_wrote_is_no_next() {
    let mut f = Solve::new();
    let own = places(4);
    let payload = json::object([("destination", number(own[6])), ("piece", number(own[5]))]);
    f.done(RECORD_ROW, json::object([("payload", payload), ("provenance", text("{}")), ("record", text("next"))]));
    let mut store = f.layer.store().clone();
    store.log[0].record.as_mut().unwrap().name = "solving/next".into();
    store.log[0].history = None;
    let layer = open(store);
    assert_eq!(layer.recovery(), None);
    let mut f = Solve::over(layer);
    assert!(f.layer.record("solving/next").is_some());
    assert_eq!(f.kept(), Value::Null);
    f.next_at(4, 1, 2);
    assert_eq!((f.kept().get("piece"), f.kept().get("version")), (Some(&number(own[1])), Some(&number(2))));
    assert_eq!(f.reopened().kept(), f.kept());
}

/// Never: Next stands there that the solver did not set, or a step loses it.
#[test]
fn next_is_what_the_solver_kept_until_it_is_activated() {
    let mut f = Solve::new();
    assert_eq!(f.kept(), Value::Null);
    let turn = star(4);
    f.turn(&turn);
    assert_eq!(f.kept(), Value::Null);
    let own = places(4);
    // A piece that the star carried away stands elsewhere than at its number.
    let labels = f.layer.snapshot().labels().to_vec();
    let slots = &context().model.slot_piece;
    let moved = own.iter().copied().find(|&place| {
        let slot = slots.iter().position(|&of| i64::from(of) == place).unwrap();
        labels[slot] != slot as i32
    });
    let moved = moved.expect("a piece that the star moved");
    let at = slots.iter().enumerate().find(|(slot, _)| i64::from(slots[labels[*slot] as usize]) == moved).unwrap().1;
    f.done(NEXT[0], json::object([("destination", number(moved)), ("piece", number(moved))]));
    let kept = |piece: i64, destination: i64, at: i64, orbit: i64, version: i64| {
        let fields =
            [("piece", piece), ("destination", destination), ("at", at), ("orbit", orbit), ("version", version)];
        json::object(fields.map(|(name, n)| (name, number(n))))
    };
    assert_eq!(f.kept(), kept(moved, moved, i64::from(*at), 4, 1));
    assert_ne!(i64::from(*at), moved);
    // A commit, a switch, an undo of either and an opening leave it; the piece is then where the turns have carried it.
    f.turn(&back(&turn));
    assert_eq!(f.kept(), kept(moved, moved, moved, 4, 1));
    f.busy();
    f.undo();
    f.plan(&[order(&[4])]);
    f.done(TAKE, sure(f.taking(4, false, false)));
    assert_eq!(f.kept(), kept(moved, moved, i64::from(*at), 4, 1));
    assert_eq!(f.reopened().kept(), f.kept());
    // Another one takes its place, and one step brings the first one back.
    let first = f.kept();
    f.next_at(7, 1, 2);
    let seven = places(7);
    assert_eq!(f.kept(), kept(seven[1], seven[2], seven[1], 7, 2));
    f.desk_undo();
    assert_eq!(args_with(f.kept(), "version", number(1)), first);
    f.desk_redo();
    f.clear();
    assert_eq!((f.kept(), f.reopened().kept()), (Value::Null, Value::Null));
    f.desk_undo();
    assert_eq!(f.kept().get("piece"), Some(&number(seven[1])));
    // A new solve begins without one, and the way back gives it again.
    f.scramble();
    assert_eq!((f.kept(), f.reopened().kept()), (Value::Null, Value::Null));
    f.undo();
    assert_eq!(f.kept().get("piece"), Some(&number(seven[1])));
}

/// Never: activating leaves half of it done, asks, prepares or runs something, or cannot be taken back in one step.
#[test]
fn activating_is_one_act_and_one_step_back() {
    let own = places(4);
    // From another orbit with its roles, from none, and in the same orbit with and without buffers.
    let starts: [&dyn Fn(&mut Solve); 4] = [
        &|f| f.busy(),
        &|_| {},
        &|f| {
            f.switch(4);
            f.target(own[1], own[2]);
            f.buffer("A", own[3]);
            f.buffer("B", own[4]);
        },
        &|f| assert!(f.switch(4) > 0),
    ];
    for (at, start) in starts.iter().enumerate() {
        let mut f = Solve::new();
        f.turn(&star(4));
        start(&mut f);
        f.next_at(4, 5, 6);
        let shown = f.preview(draft_args(&word(&star(5))));
        let (before, kept, still) = (f.hands(), f.kept(), f.still());
        f.activate();
        let buffers = if at == 2 { [Some(own[3]), Some(own[4])] } else { [None, None] };
        let after = (Some(4), Some((own[5], own[6])), buffers);
        assert_eq!((f.hands(), f.kept(), f.still()), (after, Value::Null, still.clone()), "{at}");
        assert!(f.layer.current_target().unwrap().current, "it is the Target of this state");
        let mut g = f.reopened();
        assert_eq!((g.hands(), g.kept()), (after, Value::Null));
        for f in [&mut f, &mut g] {
            f.desk_undo();
            assert_eq!(f.hands(), before);
            assert_eq!(args_with(f.kept(), "version", number(0)), args_with(kept.clone(), "version", number(0)));
            f.desk_redo();
            assert_eq!((f.hands(), f.kept()), (after, Value::Null));
        }
        // The Target is the one that the row of the Target makes.
        let made = f.layer.record("solving/target").cloned();
        f.target(own[5], own[6]);
        assert_eq!(f.layer.record("solving/target").cloned(), made);
        assert!(landed(&f.press("operation.execute", shown)));
    }
}

/// Never: a pair is kept that could not become the Target, an older reading decides, or a program reaches the rows.
#[test]
fn next_is_refused_as_the_target_is_and_by_its_version() {
    let (own, other) = (places(4), places(5));
    let mut f = Solve::new();
    f.turn(&star(4));
    let pair =
        |piece: i64, destination: i64| json::object([("destination", number(destination)), ("piece", number(piece))]);
    let centre = places(-1)[0];
    for (piece, destination) in [(own[0], other[0]), (-1, own[0]), (centre, places(-1)[1])] {
        let args = pair(piece, destination);
        let target = refusal(&f.press("target.current.set", args.clone())).code;
        f.refuses(NEXT[0], args, target);
    }
    // A number beyond the places names none: the Target's row says so of the pair, and this one of the argument.
    f.refuses("target.current.set", pair(own[0], PIECES as i64), code::NAMED_OBJECT_INVALID);
    f.refuses(NEXT[0], pair(own[0], PIECES as i64), code::ARGUMENT_FORM);
    f.refuses(NEXT[0], pair(centre, centre), code::NAMED_OBJECT_INVALID);
    f.refuses(NEXT[0], json::object([("piece", number(own[0]))]), code::ARGUMENT_FORM);
    f.refuses(NEXT[0], args_with(pair(own[0], own[1]), "piece", text("0")), code::ARGUMENT_FORM);
    f.refuses(NEXT[0], sure(pair(own[0], own[1])), code::ARGUMENT_FORM);
    let named = |version: i64| {
        json::object([("bookmark", json::object([("record", text("solving/next")), ("version", number(version))]))])
    };
    for row in &NEXT[1..] {
        f.refuses(row, named(1), code::REVISION_GONE);
    }
    f.next_at(4, 0, 1);
    let first = f.bookmark();
    f.refuses(NEXT[0], pair(own[0], own[1]), code::NAMED_OBJECT_INVALID);
    f.next_at(4, 2, 3);
    for row in &NEXT[1..] {
        f.refuses(row, first.clone(), code::REVISION_GONE);
        f.refuses(row, named(3), code::REVISION_GONE);
        for wrong in [
            json::object([]),
            json::object([("bookmark", text("solving/next"))]),
            json::object([("bookmark", macro_tool("ring", 2))]),
            sure(f.bookmark()),
        ] {
            f.refuses(row, wrong, code::ARGUMENT_FORM);
        }
        assert!(f.layer.availability_for(row, &f.bookmark()).is_ok());
        assert_eq!(f.layer.availability_for(row, &first).unwrap_err().code, code::REVISION_GONE);
    }
    // A buffer that stays stands at the destination.
    f.switch(4);
    f.buffer("B", own[3]);
    let detail = f.refuses(NEXT[2], f.bookmark(), code::NAMED_OBJECT_INVALID);
    assert!(detail.contains("buffer B"), "{detail}");
    // From another orbit the same buffer would be let go.
    f.switch(7);
    f.activate();
    f.desk_undo();
    // Neither a write by another row nor a program reaches it, and a playback waits for the solver's own press.
    let value = [("payload", Value::Null), ("provenance", text("{}")), ("record", text("solving/next"))];
    f.refuses(RECORD_ROW, json::object(value), code::ARGUMENT_FORM);
    let bookmark = f.bookmark();
    for (row, args) in NEXT.into_iter().zip([pair(own[0], own[1]), bookmark.clone(), bookmark.clone()]) {
        f.not_for_programs(row, args.clone());
        let row = f.layer.table().row(row).unwrap();
        assert!(matches!(c600_command::eligibility(row), c600_command::Eligibility::User(_)), "{}", row.id);
    }
    let write = f.stands();
    f.layer.store_mut().inject.push_back(Fate::RolledBack(Error::new(code::READ_ONLY_RECOVERY, "the disk is full")));
    assert!(!landed(&f.press(NEXT[2], bookmark.clone())));
    assert_eq!(f.stands(), write);
    f.jumble();
    for (row, args) in NEXT.into_iter().zip([pair(own[0], own[1]), bookmark.clone(), bookmark]) {
        f.refuses(row, args, code::RETAINED_TOOL_NEEDS_JUMBLE_OFF);
    }
    assert_eq!((f.kept().get("at"), f.kept().get("piece")), (Some(&Value::Null), Some(&number(own[2]))));
}
