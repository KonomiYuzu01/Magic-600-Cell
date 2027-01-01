//! K2 gap 25 (draft): a marked place in a solve, and the return to one. What must never happen, each with its test here;
//! `c600-session`'s `checkpoints.rs` has a kill at each write boundary, a damaged state and a backup.
//!
//! - Half a return: before its entry is durable the solve is where it was, and afterwards at the mark. While nobody can say
//!   which, the session is read-only and nothing returns a second time by itself.
//! - The place that the solver returned from is lost.
//! - A return gets around a lock, brings back locks, roles, settings or records of then, or takes away a macro.
//! - A return earns a moment, begins a solve or changes its dates and counts.
//! - A script saves, replaces or returns, or a recording has it.
//! - A return leads out of the present solve, into a scramble, or through a change of the puzzle's mode.
//! - An entry of the journal that no press made takes the head to a mark.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant, SystemTime};

use c600_command::{
    code, draft_args, solving, Caller, CommandLayer, Direction, Error, Fate, HeadlessFrames, Invocation,
    MemoryRecorder, MemoryStore, Overlay, Provenance, Receipt, Secret, Shell, Status, Table, Transaction,
    TransactionKind, JUMBLE_OFF_ROW, JUMBLE_ON_ROW, JUMBLE_TWIST_ROW, MACRO_SAVE_ROW, PARTIAL_UNDO_ROW, POLICY_ROW,
    RECORDING_START_ROW, RECORDING_STOP_ROW, RECORD_ROW, SCRAMBLE_ROW,
};
use c600_jumble::{twist::Menu, Context};
use c600_kernel::json::{self, Value};
use c600_kernel::request::{menu_request, Binding, MenuPin, Operation};
use c600_kernel::{Kernel, ProtectedSet};

const SAVE: &str = "session.checkpoint.save";
const RESTORE: &str = "session.checkpoint.restore";

mod timer;

fn repository() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn kernel() -> Arc<Kernel> {
    static KERNEL: OnceLock<Arc<Kernel>> = OnceLock::new();
    KERNEL.get_or_init(|| Arc::new(Kernel::load(&repository().join("assets")).unwrap())).clone()
}

fn ctx() -> Arc<Context> {
    static CTX: OnceLock<Arc<Context>> = OnceLock::new();
    CTX.get_or_init(|| Arc::new(Context::load(&repository().join("assets")).unwrap())).clone()
}

fn menu() -> Menu {
    let fixture = std::fs::read(repository().join("research/jumbling/fixtures/wj-I_a.json")).unwrap();
    Menu::from_record(&ctx(), json::parse(&fixture).unwrap().get("menu").unwrap()).unwrap()
}

fn secret() -> Secret {
    Secret::fixed([7; 32])
}

fn text(s: &str) -> Value {
    Value::String(s.to_owned())
}

fn number(n: u64) -> Value {
    Value::Int(n as i64)
}

fn numbers(list: &[i64]) -> Value {
    Value::Array(list.iter().copied().map(Value::Int).collect())
}

fn word(letters: &[i64]) -> Value {
    Value::Array(vec![json::object([("kind", text("word")), ("moves", numbers(letters))])])
}

fn back(letters: &[i64]) -> Vec<i64> {
    letters.iter().rev().map(|&letter| -letter).collect()
}

/// The letters of a star of `orbit`, which carries three of its pieces round and leaves every other piece at home.
fn star(orbit: i64) -> Vec<i64> {
    let fields =
        [("kind", text("star")), ("node", Value::Int(1)), ("orbit", Value::Int(orbit)), ("sign", Value::Int(1))];
    let k = kernel();
    let recipe = k.recipe(&Value::Array(vec![json::object(fields)])).unwrap();
    k.letters(&recipe).unwrap().into_iter().map(i64::from).collect()
}

static CLOCK: AtomicU64 = AtomicU64::new(0);

fn clock() -> SystemTime {
    // 26 December 2026, 08:00 UTC.
    SystemTime::UNIX_EPOCH + Duration::from_secs(1_798_272_000 + CLOCK.fetch_add(1, Ordering::SeqCst))
}

/// A provenance reader that accepts every block.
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

fn open(store: MemoryStore) -> CommandLayer {
    CommandLayer::open_with_menu(kernel(), Table::h08(), secret(), store, ctx(), menu()).unwrap()
}

/// The reference to version `version` of the mark `name`.
fn at(name: &str, version: u64) -> Value {
    json::object([("record", text(&format!("checkpoint/{name}"))), ("version", number(version))])
}

fn integers(value: Option<&Value>) -> Vec<i64> {
    value.and_then(Value::as_array).unwrap().iter().map(|n| n.as_i64().unwrap()).collect()
}

fn count(value: Option<&Value>) -> u64 {
    value.and_then(Value::as_i64).unwrap() as u64
}

impl Solve {
    fn new() -> Solve {
        let (k, start) = (kernel(), kernel().solved());
        let store = MemoryStore::default();
        let mut layer = CommandLayer::new(k, Table::h08(), secret(), store, "solve", start, ProtectedSet::none());
        layer.pin_menu(ctx(), menu()).unwrap();
        Solve::over(layer)
    }

    fn over(mut layer: CommandLayer) -> Solve {
        layer.set_settle(Duration::ZERO);
        layer.set_provenance(Box::new(Reader));
        layer.set_wall_clock(clock);
        Solve { layer, shell: Shell::new(secret(), "shell"), frames: HeadlessFrames::new() }
    }

    fn reopened(&self) -> Solve {
        let layer = open(self.layer.store().clone());
        assert_eq!(layer.recovery(), None);
        Solve::over(layer)
    }

    fn press(&mut self, row: &str, args: Value) -> Receipt {
        self.shell.invoke(&mut self.layer, row, args).unwrap()
    }

    fn done(&mut self, row: &str, args: Value) -> u64 {
        let receipt = self.press(row, args);
        assert!(landed(&receipt), "{row}: {:?}", receipt.status);
        self.layer.position().order
    }

    fn preview(&mut self, args: Value) -> Value {
        let Status::Running(id) = self.press("operation.preview", args).status else { panic!("no preview") };
        self.layer.run_jobs();
        self.frames.present(&mut self.shell, &mut self.layer, id).unwrap();
        json::object([("preview", number(id))])
    }

    fn turn(&mut self, letters: &[i64]) -> u64 {
        let args = self.preview(draft_args(&word(letters)));
        self.done("operation.execute", args)
    }

    /// Stages the scramble of three turns from `seed`, commits it and gives its order and its letters.
    fn scramble(&mut self, seed: i64) -> (u64, Vec<i64>) {
        let args = [("seed", Value::Int(seed)), ("length", Value::Int(3)), ("phase", text("Core"))];
        self.done(SCRAMBLE_ROW, json::object(args));
        let letters = self.layer.current_draft().unwrap().concat();
        let args = self.preview(json::object([("draft", solving::draft_ref())]));
        (self.done("operation.execute", args), letters)
    }

    fn step(&mut self, direction: Direction) {
        let hint = self.layer.undo_hint(direction).expect("a target");
        let row = if direction == Direction::Undo { "session.undo" } else { "session.redo" };
        self.done(row, json::object([("confirm", Value::Bool(true)), ("hint", hint.to_json())]));
    }

    fn undo(&mut self) {
        self.step(Direction::Undo);
    }

    /// Takes back the last change of a lock, a role or a record.
    fn desk_undo(&mut self) {
        let hint = self.layer.desk_hint(Direction::Undo).expect("a target");
        self.done("desk.undo", json::object([("confirm", Value::Bool(true)), ("hint", hint.to_json())]));
    }

    fn lock(&mut self, orbits: &[i64]) {
        let args = json::object([("confirm", Value::Bool(true)), ("orbits", numbers(orbits))]);
        self.done("protection.orbit.set", args);
    }

    fn policy(&mut self, policy: &str) {
        self.done(POLICY_ROW, json::object([("confirm", Value::Bool(true)), ("policy", text(policy))]));
    }

    fn jumble(&mut self, on: bool) {
        let revision = self.layer.revision().to_json();
        self.done(if on { JUMBLE_ON_ROW } else { JUMBLE_OFF_ROW }, json::object([("revision", revision)]));
    }

    fn twist(&mut self, cap: u32, item: u64) -> u64 {
        let menu = menu();
        let pin = MenuPin { set: menu.identity.clone(), order: menu.order.clone() };
        let request = menu_request(&menu.identity, &menu.order, item);
        let binding = Binding { request, cap, operation: Operation::MenuDirect, menu: Some(pin) };
        let Value::Object(mut fields) = binding.to_json() else { panic!("an object") };
        let (cap, revision) = (fields.remove("cap").unwrap(), self.layer.revision().to_json());
        let args = json::object([("cap", cap), ("letter", Value::Object(fields)), ("revision", revision)]);
        self.done(JUMBLE_TWIST_ROW, args)
    }

    fn save_args(&self, name: &str) -> Value {
        json::object([("name", text(name)), ("revision", self.layer.revision().to_json())])
    }

    fn save(&mut self, name: &str) -> u64 {
        let args = self.save_args(name);
        self.done(SAVE, args)
    }

    /// Presses the return to `mark`, with the confirmation.
    fn go(&mut self, mark: Value) -> Receipt {
        self.press(RESTORE, json::object([("checkpoint", mark), ("confirm", Value::Bool(true))]))
    }

    fn back_to(&mut self, name: &str) -> u64 {
        let receipt = self.go(at(name, 1));
        assert!(matches!(receipt.status, Status::Committed(_)), "{:?}", receipt.status);
        self.layer.position().order
    }

    fn digest(&self) -> String {
        self.layer.revision().digest.clone()
    }

    /// The marks, the newest first.
    fn marks(&self) -> Vec<Value> {
        let page = self.layer.checkpoints(None, 50).unwrap();
        page.get("marks").and_then(Value::as_array).unwrap().to_vec()
    }

    /// What the list says of the return to version `version` of `name`.
    fn way(&self, name: &str, version: u64) -> Value {
        let marks = self.marks();
        let mark = marks.iter().find(|mark| mark.get("checkpoint") == Some(&at(name, version)));
        mark.expect("the mark").get("return").unwrap().clone()
    }

    fn turns(&self, name: &str) -> u64 {
        count(self.way(name, 1).get("turns"))
    }

    /// What no refused press may change.
    fn stands(&self) -> (String, usize, Option<u64>, Vec<Value>) {
        let undo = self.layer.undo_hint(Direction::Undo).map(|hint| hint.target);
        (self.digest(), self.layer.store().log.len(), undo, self.marks())
    }

    /// Requires that the return to version 1 of `name` is refused with `code` in words that have `said`, that the list says
    /// so too, and that nothing changed.
    fn refuses(&mut self, name: &str, code: &str, said: &str) {
        let before = self.stands();
        let way = self.way(name, 1);
        let why = way.get("unavailable").and_then(Value::as_str).unwrap_or_else(|| panic!("{way:?}")).to_owned();
        assert!(why.contains(said), "the list says: {why}");
        let receipt = self.go(at(name, 1));
        let error = refusal(&receipt);
        assert_eq!((error.code, error.detail.contains(said)), (code, true), "{error:?}");
        assert_eq!(self.stands(), before);
    }
}

/// A place is kept with what stood then, moves nothing, and takes no step of a history.
#[test]
fn a_save_keeps_the_place_and_moves_nothing() {
    let mut f = Solve::new();
    let entry = f.turn(&star(20));
    f.lock(&[3, 5]);
    f.done("orbit.switch", json::object([("orbit", Value::Int(33))]));
    let (revision, undo) = (f.layer.revision().clone(), f.layer.undo_hint(Direction::Undo).unwrap().target);
    // A preview that stands is as good after the save as before.
    let shown = f.preview(draft_args(&word(&star(33))));
    f.save("before the last orbit");
    let after = f.layer.revision().clone();
    assert_eq!((after.state, &after.digest, &after.head), (revision.state, &revision.digest, &revision.head));
    assert_eq!(after.workspace, revision.workspace + 1);
    assert_eq!(f.layer.undo_hint(Direction::Undo).unwrap().target, undo);
    assert_eq!(f.layer.layout_hint(Direction::Undo), None);

    let marks = f.marks();
    let [mark] = &marks[..] else { panic!("{marks:?}") };
    assert_eq!(mark.get("checkpoint"), Some(&at("before the last orbit", 1)));
    assert_eq!((mark.get("name"), mark.get("entry")), (Some(&text("before the last orbit")), Some(&number(entry))));
    assert_eq!((mark.get("finished"), mark.get("puzzle")), (Some(&number(34)), Some(&text("jumble-off"))));
    assert!(mark.get("utc").and_then(Value::as_str).is_some_and(|utc| utc.starts_with("2026-12-26T")), "{mark:?}");
    let then = mark.get("then").unwrap();
    assert_eq!((then.get("locked"), then.get("orbit")), (Some(&numbers(&[3, 5])), Some(&Value::Int(33))));
    // At the place itself there is nothing to go back over.
    assert!(mark.get("return").unwrap().get("unavailable").is_some());
    assert_eq!(f.reopened().marks(), marks);
    f.done("operation.execute", shown);
}

/// Never: a place is taken from its name without a word, or is gone when another one took the name.
#[test]
fn a_taken_name_is_replaced_only_by_an_explicit_act_and_the_older_place_stays() {
    let mut f = Solve::new();
    f.turn(&star(20));
    f.save("here");
    let first = f.digest();
    f.turn(&star(33));
    let before = f.stands();
    let args = f.save_args("here");
    assert_eq!(refusal(&f.press(SAVE, args.clone())).code, code::CONFIRMATION_REQUIRED);
    assert_eq!(f.stands(), before);
    let Value::Object(mut args) = args else { panic!() };
    args.insert("confirm".into(), Value::Bool(true));
    let sure = Value::Object(args);
    // A press that was made on an older reading does not replace what that reading did not have.
    f.save("there");
    let before = f.stands();
    assert_eq!(refusal(&f.press(SAVE, sure)).code, code::REVISION_CHANGED);
    assert_eq!(f.stands(), before);
    let Value::Object(mut args) = f.save_args("here") else { panic!() };
    args.insert("confirm".into(), Value::Bool(true));
    f.done(SAVE, Value::Object(args));
    let second = f.digest();
    f.turn(&star(5));
    let current: Vec<_> = f.marks().iter().map(|m| (m.get("checkpoint").cloned(), m.get("current").cloned())).collect();
    let row = |name, version, current| (Some(at(name, version)), Some(Value::Bool(current)));
    assert_eq!(current, [row("here", 2, true), row("there", 1, true), row("here", 1, false)]);
    assert!(landed(&f.go(at("here", 1))));
    assert_eq!(f.digest(), first);
    assert!(landed(&f.go(at("here", 2))));
    assert_eq!(f.digest(), second);
    assert_eq!(refusal(&f.go(at("here", 3))).code, code::REVISION_GONE);
    assert_eq!(refusal(&f.go(at("nowhere", 1))).code, code::REVISION_GONE);
    for name in ["", " ", " a", "a\nb", &"x".repeat(81)] {
        let args = f.save_args(name);
        assert_eq!(refusal(&f.press(SAVE, args)).code, code::ARGUMENT_FORM, "{name:?}");
    }
    assert_eq!(f.reopened().marks(), f.marks());
}

/// Never: the place that the solver returned from is lost. The mark stands on a branch that new turns have replaced.
#[test]
fn a_return_is_one_new_step_and_one_undo_leads_back() {
    let mut f = Solve::new();
    f.turn(&star(20));
    let marked = f.turn(&star(33));
    f.save("there");
    let there = f.digest();
    f.undo();
    f.turn(&star(5));
    let from = f.turn(&star(7));
    let (here, log) = (f.digest(), f.layer.store().log.len());

    let way = f.way("there", 1);
    let turns = star(5).len() + star(7).len() + star(33).len();
    assert_eq!(count(way.get("turns")), turns as u64);
    assert_eq!((integers(way.get("better")), integers(way.get("worse"))), (vec![5, 7], vec![33]));
    // Without the confirmation nothing moves.
    let bare = f.press(RESTORE, json::object([("checkpoint", at("there", 1))]));
    assert_eq!((refusal(&bare).code, f.digest()), (code::CONFIRMATION_REQUIRED, here.clone()));

    let order = f.back_to("there");
    assert_eq!((f.digest(), f.layer.store().log.len()), (there.clone(), log + 1));
    let made = f.layer.store().log.last().unwrap().clone();
    assert_eq!((made.kind, &*made.row, made.confirm), (TransactionKind::Commit, RESTORE, true));
    assert_eq!(f.layer.undo_hint(Direction::Undo).unwrap().target, order);
    let page = [("history", text("moves")), ("limit", Value::Int(200)), ("before", Value::Null), ("at", Value::Null)];
    let page = f.layer.history_page(&json::object(page)).unwrap();
    let entries = page.get("entries").and_then(Value::as_array).unwrap();
    let class = |order: u64| {
        let entry = entries.iter().find(|entry| entry.get("entry") == Some(&number(order))).expect("the entry");
        entry.get("class").cloned()
    };
    assert_eq!(
        (class(order), class(from), class(marked)),
        (Some(text("return")), Some(text("word")), Some(text("word")))
    );
    assert_eq!(f.reopened().digest(), there);

    f.undo();
    assert_eq!(f.digest(), here);
    assert_eq!(f.reopened().digest(), here);
    f.step(Direction::Redo);
    assert_eq!(f.digest(), there);
    // Another turn replaces the redo, and the undo of the return still leads to the place before it.
    f.turn(&[1]);
    f.undo();
    f.undo();
    assert_eq!(f.digest(), here);
}

/// Never: a return gets around a lock, whether it would leave the locked orbit changed or only turns it on the way.
#[test]
fn a_locked_orbit_that_would_change_refuses_the_return() {
    let mut f = Solve::new();
    f.turn(&star(20));
    f.save("early");
    f.turn(&star(33));
    f.turn(&star(5));
    f.lock(&[3, 5, 33]);
    f.refuses("early", c600_kernel::codes::ORBIT_WOULD_MOVE, "locked orbits: 5, 33");
    // A lock on what the way leaves as it is does not stand in it, and it is still there afterwards.
    f.lock(&[3]);
    let here = f.digest();
    f.back_to("early");
    assert_eq!(f.layer.protected().orbits(), [3]);
    f.undo();
    assert_eq!(f.digest(), here);
    // Under the strict rule no turn of the way may touch it, as with every other word.
    f.policy("strict");
    f.refuses("early", c600_kernel::codes::ORBIT_WOULD_MOVE, "locked orbits: 3");
}

/// Never: a return brings back what the solver has changed since, or takes away what they have made since.
#[test]
fn a_return_leaves_everything_but_the_puzzle_as_it_is() {
    let mut f = Solve::new();
    let kept =
        |said: &str| json::object([("payload", text(said)), ("provenance", text("{}")), ("record", text("mine"))]);
    f.turn(&star(20));
    f.lock(&[3]);
    f.done("orbit.switch", json::object([("orbit", Value::Int(33))]));
    f.done(RECORD_ROW, kept("then"));
    f.save("then");
    f.lock(&[7]);
    f.done("orbit.switch", json::object([("orbit", Value::Int(20))]));
    f.done(RECORD_ROW, kept("now"));
    let args =
        [("confirm", Value::Bool(true)), ("name", text("since")), ("word", json::object([("recipe", word(&[1, 2]))]))];
    f.done(MACRO_SAVE_ROW, json::object(args));
    f.turn(&star(5));
    let now = |f: &Solve| {
        let records =
            ["mine", "solving/orbit", "macro/since", "checkpoint/then"].map(|name| f.layer.record(name).cloned());
        assert!(records.iter().all(Option::is_some), "{records:?}");
        (f.layer.protected().orbits().to_vec(), f.layer.policy(), records, f.layer.revision().workspace)
    };
    let before = now(&f);
    f.back_to("then");
    assert_eq!(now(&f), before);
    f.undo();
    assert_eq!(now(&f), before);
}

/// Never: a return earns a moment, begins a solve, or changes the dates and the counts of the record.
#[test]
fn a_return_earns_nothing_and_changes_no_record() {
    let mut f = Solve::new();
    let (begun, letters) = f.scramble(4);
    f.save("mixed");
    let done = f.turn(&back(&letters));
    f.save("solved");
    let told = |f: &Solve| f.layer.completion().moments.iter().map(|m| (m.kind.name(), m.entry)).collect::<Vec<_>>();
    let moments = |f: &Solve| told(f).into_iter().filter(|(name, _)| *name == "complete").collect::<Vec<_>>();
    assert_eq!(moments(&f), [("complete", done)]);
    let earned = told(&f);
    assert!(earned.iter().all(|(_, entry)| *entry == done));
    // Turns after the end change what the record says of the start, whatever is taken back afterwards.
    f.turn(&[7, 9]);
    f.undo();
    // All but what was tried beside it: turns that a return leaves behind stay tried.
    let record = |f: &Solve| {
        let mut read = f.layer.solve_record(begun).unwrap().as_object().unwrap().clone();
        let beside = ["line", "tried"].map(|name| read.remove(name).unwrap().as_i64().unwrap());
        (Value::Object(read), beside[1])
    };
    let ((solved, none), facts) = (record(&f), f.layer.completion().facts);
    f.turn(&[7, 9]);
    let other = record(&f);
    assert_eq!((none, other.1), (0, 2));

    f.back_to("solved");
    assert_eq!((moments(&f), f.layer.completion().solve), (vec![("complete", done)], begun));
    // The record is again what it was at the mark: the same steps, turns, commits and dates.
    assert_eq!(record(&f), (solved.clone(), 2));
    assert_eq!(f.layer.completion().facts, facts);
    assert_eq!(record(&f.reopened()), (solved.clone(), 2));
    f.undo();
    assert_eq!(record(&f), other);
    f.step(Direction::Redo);
    assert_eq!(record(&f), (solved.clone(), 2));
    // Back in the mixed puzzle and to the solved mark: neither is a step that finishes.
    f.back_to("mixed");
    f.back_to("solved");
    assert_eq!(told(&f), earned);
    assert_eq!(record(&f), (solved.clone(), 2));
    // The solver's own turns after a return count on from the mark.
    let last = f.turn(&[1]);
    let read = f.layer.solve_record(begun).unwrap();
    assert_eq!((read.get("commits"), read.get("turns")), (Some(&number(2)), Some(&number(letters.len() as u64 + 1))));
    assert!(last > done);
    assert_eq!(f.reopened().layer.solve_record(begun).unwrap(), read);

    // Stepping back into an entry to the solved puzzle earned nothing, and the return to that place earns nothing too.
    let mut f = Solve::new();
    let (_, letters) = f.scramble(4);
    let entry = f.turn(&[back(&letters), vec![7]].concat());
    let part = json::object([("entry", number(entry)), ("move", number(letters.len() as u64))]);
    f.done(PARTIAL_UNDO_ROW, part);
    assert_eq!(f.digest(), kernel().solved().digest());
    f.save("solved");
    // Left by an undo: after a turn that starts at the solved puzzle nothing is earned any more.
    f.undo();
    f.back_to("solved");
    assert_eq!((f.digest(), moments(&f)), (kernel().solved().digest().to_owned(), vec![]));
    assert!(told(&f).iter().all(|(_, of)| *of == entry), "only the turn that brought pieces home");
    assert_eq!(told(&f.reopened()), told(&f));
}

/// Never: a script saves a place, replaces one or returns, or a recording has it.
#[test]
fn no_script_marks_a_place_or_returns() {
    let mut f = Solve::new();
    f.layer.set_recorder(Box::new(MemoryRecorder::new())).unwrap();
    f.press(RECORDING_START_ROW, json::object([("name", text("tape"))]));
    f.save("mine");
    f.turn(&star(20));
    f.back_to("mine");
    f.press(RECORDING_STOP_ROW, json::object([("recording", text("tape"))]));
    assert_eq!(f.layer.recording("tape"), None, "the return went back before the start");
    f.press(RECORDING_START_ROW, json::object([("name", text("tape"))]));
    f.turn(&star(33));
    f.save("later");
    f.press(RECORDING_STOP_ROW, json::object([("recording", text("tape"))]));
    let tape = format!("{:?}", f.layer.recording("tape").unwrap());
    assert!(tape.contains("operation.execute") && !tape.contains("checkpoint"), "{tape}");

    let (before, run) = (f.stands(), Caller::Runtime { run: "tool".into() });
    let sure = |args: Value| {
        let Value::Object(mut args) = args else { panic!() };
        args.insert("confirm".into(), Value::Bool(true));
        Value::Object(args)
    };
    let returns = json::object([("checkpoint", at("mine", 1))]);
    for (n, row, args) in
        [(1, SAVE, f.save_args("its")), (2, SAVE, sure(f.save_args("mine"))), (3, RESTORE, sure(returns))]
    {
        // A token that the solver's own press made does not help it.
        let token = f.shell.prepare(&f.layer, row, args.clone()).unwrap().token;
        assert!(token.is_some(), "{row}");
        let (command, epoch) = (format!("r{n}"), f.layer.revision().epoch);
        let invocation = Invocation { command, epoch, row: row.into(), args, token, budget: None };
        assert_eq!(refusal(&f.layer.invoke(&run, invocation)).code, code::COMMIT_ROW_REFUSED, "{row}");
        let overlay = Overlay { module: "tools/mine".into(), entry: "run".into() };
        assert_eq!(f.layer.serve_row(row, overlay).unwrap_err().code, code::OVERLAY_ROW_CONFLICT, "{row}");
    }
    // Nor does the solver's own general row write a mark.
    let args = [("payload", text("x")), ("provenance", text("{}")), ("record", text("checkpoint/mine"))];
    assert_eq!(refusal(&f.press(RECORD_ROW, json::object(args))).code, code::ARGUMENT_FORM);
    assert_eq!(f.stands(), before);
}

/// Never: a return leads out of the present solve or into the turns of a scramble, or a part of it is undone.
#[test]
fn a_return_stays_in_its_solve() {
    let mut f = Solve::new();
    f.turn(&star(20));
    f.save("the old solve");
    let (begun, _) = f.scramble(9);
    f.save("the start");
    let start = f.digest();
    f.turn(&star(33));
    f.refuses("the old solve", code::REVISION_GONE, "another solve");
    // The first place of a solve is the mixed puzzle, and nothing before it can be reached.
    let made = f.back_to("the start");
    assert_eq!(f.digest(), start);
    let part = json::object([("entry", number(made)), ("move", Value::Int(1))]);
    assert_eq!(refusal(&f.press(PARTIAL_UNDO_ROW, part)).code, code::ARGUMENT_FORM);
    let part = json::object([("entry", number(begun)), ("move", Value::Int(1))]);
    assert_eq!(refusal(&f.press(PARTIAL_UNDO_ROW, part)).code, code::UNDO_SUPERSEDED);
    // With the scramble undone the solve before is the present one again.
    (0..3).for_each(|_| f.undo());
    f.refuses("the start", code::REVISION_GONE, "another solve");
    f.turn(&star(5));
    f.back_to("the old solve");
}

/// Never: half a return, or a second one that nobody pressed.
#[test]
fn an_uncertain_return_leaves_the_solve_read_only_until_the_store_answers() {
    for (fate, written) in [(Fate::Unknown, true), (Fate::Unknown, false)] {
        let mut f = Solve::new();
        f.turn(&star(20));
        f.save("there");
        let there = f.digest();
        f.turn(&star(33));
        let (here, log) = (f.digest(), f.layer.store().log.len());
        f.layer.store_mut().unknown_writes = written;
        f.layer.store_mut().inject.push_back(fate);
        assert_eq!(f.go(at("there", 1)).status, Status::UnknownOutcome);
        assert_eq!((f.digest(), f.layer.recovery().map(|error| error.code)), (here.clone(), Some(code::COMMIT_FATE)));
        // Nothing goes on from an unknown place, the same press again included.
        assert_eq!(refusal(&f.go(at("there", 1))).code, code::READ_ONLY_RECOVERY);
        assert!(f.way("there", 1).get("unavailable").is_some());
        f.layer.restart(secret());
        assert_eq!(f.layer.recovery(), None);
        assert_eq!(
            (f.digest(), f.layer.store().log.len()),
            match written {
                true => (there, log + 1),
                false => (here, log),
            }
        );
        assert_eq!(f.reopened().digest(), f.digest());
    }
    // A write that surely failed leaves the solve as it was, and the next press may return.
    let mut f = Solve::new();
    f.save("there");
    f.turn(&star(33));
    let before = f.stands();
    let full = Error::new(code::COMMIT_FATE, "no room");
    f.layer.store_mut().inject.push_back(Fate::RolledBack(full.clone()));
    assert_eq!(f.go(at("there", 1)).status, Status::Failed(full));
    assert_eq!(f.stands(), before);
    f.back_to("there");
}

/// Never: an entry that no press of the solver made keeps a mark or takes the head to one.
#[test]
fn a_journal_has_only_marks_and_returns_that_the_solver_made() {
    let mut f = Solve::new();
    f.turn(&star(20));
    f.save("there");
    f.turn(&star(33));
    let saved = f.layer.store().clone();
    f.back_to("there");
    let returned = f.layer.store().clone();
    let run = || Caller::Runtime { run: "r".into() };
    let forged = |store: &MemoryStore, at: usize, change: &dyn Fn(&mut Transaction)| {
        let mut bad = store.clone();
        change(&mut bad.log[at]);
        open(bad).recovery().map(|error| error.code)
    };
    let refused = Some(code::UNADMITTED_JOURNAL_ACTION);
    let last = returned.log.len() - 1;
    assert_eq!(forged(&returned, last, &|_| ()), None);
    assert_eq!(forged(&returned, last, &|tx| tx.confirm = false), refused, "a return that nobody confirmed");
    assert_eq!(forged(&returned, last, &|tx| tx.caller = run()), refused, "a script's return");
    // Turns that end elsewhere are no return: the last turn of the solver's, under the row.
    let turned = saved.log.len() - 1;
    let claims = |tx: &mut Transaction| (tx.row, tx.confirm) = (RESTORE.into(), true);
    assert_eq!(forged(&saved, turned, &claims), refused, "a return to no mark");
    let mark = saved.log.iter().position(|tx| tx.row == SAVE).unwrap();
    assert_eq!(forged(&saved, mark, &|tx| tx.caller = run()), refused, "a script's mark");
    assert_eq!(forged(&saved, mark, &|tx| tx.row = "setup.row.use".into()), refused, "a mark by another row");
    assert_eq!(forged(&saved, mark, &|tx| tx.records[0].name = "checkpoint/other".into()), refused, "another name");
    let field = |name: &'static str, value: Value| {
        move |tx: &mut Transaction| {
            let Value::Object(payload) = &mut tx.records[0].value.as_mut().unwrap().payload else { panic!() };
            payload.insert(name.to_owned(), value.clone());
        }
    };
    assert_eq!(forged(&saved, mark, &field("entry", number(0))), refused, "a mark at another entry");
    assert_eq!(forged(&saved, mark, &field("state", text(&"0".repeat(64)))), refused, "a mark of another state");
}

/// Never: each return makes the next one longer. The way is always the solver's own turns.
#[test]
fn returns_do_not_add_up() {
    let mut f = Solve::new();
    f.turn(&star(20));
    f.save("a");
    f.turn(&star(33));
    f.save("b");
    let one = star(33).len() as u64;
    for _ in 0..8 {
        assert_eq!(f.turns("a"), one);
        f.back_to("a");
        assert_eq!(f.turns("b"), one);
        f.back_to("b");
    }
    // From a new branch that starts at a return, the way goes over the marked entry, too.
    f.back_to("a");
    f.turn(&star(5));
    assert_eq!(f.turns("b"), one + star(5).len() as u64);
    f.back_to("b");
    // An earlier entry's state is read along the same ways.
    let request = json::object([
        ("session", text("solve")),
        ("epoch", number(f.layer.revision().epoch)),
        ("entry", number(f.layer.position().order)),
    ]);
    assert_eq!(f.layer.history_state(&request).unwrap().digest(), f.digest());
}

/// With Jumble on the return goes over the turns of this time with Jumble on, and never through a change of the mode.
#[test]
fn a_return_with_jumble_on_stays_in_its_mode() {
    let mut f = Solve::new();
    f.turn(&star(20));
    f.save("off");
    f.jumble(true);
    f.twist(3, 1);
    f.save("on");
    let there = f.digest();
    f.twist(40, 2);
    f.twist(90, 4);
    let here = f.digest();
    assert_eq!(f.turns("on"), 2);
    f.refuses("off", code::REVISION_GONE, "Jumble");
    f.back_to("on");
    assert_eq!(f.digest(), there);
    let made = f.layer.store().log.last().unwrap();
    assert_eq!((made.kind, &*made.row, made.rotations.len()), (TransactionKind::JumbleWord, RESTORE, 2));
    assert_eq!(f.reopened().digest(), there);
    f.undo();
    assert_eq!(f.digest(), here);
    // Forward again to a place that an undo has left, and the lock of an orbit holds here, too.
    f.save("far");
    f.undo();
    f.undo();
    f.back_to("far");
    assert_eq!(f.digest(), here);
    f.lock(&[33]);
    f.refuses("on", c600_jumble::codes::PIECE_WOULD_MOVE, "locked orbits: 33");
    f.lock(&[]);
    f.back_to("on");
    while f.layer.revision().mode == "jumble_on" {
        f.undo();
    }
    f.refuses("on", code::REVISION_GONE, "Jumble");
    f.turn(&star(5));
    f.back_to("off");
}

/// The longest return: 3,000,000 turns, and one turn more is refused. It says how long each took.
#[test]
#[ignore = "a measurement of minutes; run it alone"]
fn the_longest_return() {
    let mut f = Solve::new();
    f.save("start");
    // Star after star, so that the state goes on changing.
    let stars: Vec<i64> = [20, 33, 5, 7].iter().flat_map(|&orbit| star(orbit)).collect();
    let letters: Vec<i64> = stars.iter().copied().cycle().take(100_000).collect();
    for _ in 0..30 {
        f.turn(&letters);
    }
    assert_eq!(f.turns("start"), 3_000_000);
    let begun = Instant::now();
    f.marks();
    println!("the list: {:?}", begun.elapsed());
    let begun = Instant::now();
    f.back_to("start");
    println!("the return of 3,000,000 turns: {:?}", begun.elapsed());
    let begun = Instant::now();
    f.undo();
    println!("its undo: {:?}", begun.elapsed());
    f.turn(&[1]);
    f.refuses("start", c600_kernel::codes::PRIMITIVE_CEILING, "3,000,000");
}
