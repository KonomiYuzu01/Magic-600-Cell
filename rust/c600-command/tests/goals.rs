//! The solver's own goals (ADR-D01.15, revision 7; P3-H). What must never happen, each with its test here:
//!
//! - Two goals are open, or a step belongs to two.
//! - A goal is named, ended or begun by anything but the solver's press, or a press that is refused writes something.
//! - A goal's undo takes back a step that is none of its own, or stops at a lock without saying where.
//! - A goal takes a redo away, or an undo of a turn takes a goal away.
//! - A journal in which a goal was changed afterwards opens as if nothing was.

use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use c600_command::{
    code, draft_args, solving, Caller, CommandLayer, Direction, Error, HeadlessFrames, Invocation, MemoryStore,
    Provenance, Receipt, RecordValue, RecordWrite, Secret, Shell, Status, Table, Transaction, ROLLBACK_ROW,
    SCRAMBLE_ROW,
};
use c600_kernel::json::{self, Value};
use c600_kernel::{Kernel, ProtectedSet};

const BEGIN: &str = "solve.goal.begin";
const NAME: &str = "solve.goal.name";
const END: &str = "solve.goal.end";

fn repository() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn kernel() -> Arc<Kernel> {
    static KERNEL: OnceLock<Arc<Kernel>> = OnceLock::new();
    KERNEL.get_or_init(|| Arc::new(Kernel::load(&repository().join("assets")).unwrap())).clone()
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

fn read(text: &str) -> Value {
    json::parse(text.as_bytes()).unwrap()
}

fn word(letters: &[i64]) -> Value {
    let moves = Value::Array(letters.iter().copied().map(Value::Int).collect());
    Value::Array(vec![json::object([("kind", text("word")), ("moves", moves)])])
}

/// The letters of a star of `orbit`, which carries three of its pieces round and leaves every other piece at home.
fn star(orbit: i64) -> Vec<i64> {
    let fields =
        [("kind", text("star")), ("node", Value::Int(1)), ("orbit", Value::Int(orbit)), ("sign", Value::Int(1))];
    let k = kernel();
    let recipe = k.recipe(&Value::Array(vec![json::object(fields)])).unwrap();
    k.letters(&recipe).unwrap().into_iter().map(i64::from).collect()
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
    CommandLayer::open(kernel(), Table::h08(), secret(), store).unwrap()
}

/// The reference to version `version` of the goal `n`.
fn at(n: u64, version: u64) -> Value {
    json::object([("record", text(&format!("goal/{n}"))), ("version", number(version))])
}

fn of(n: u64, version: u64) -> Value {
    json::object([("goal", at(n, version))])
}

fn renamed(n: u64, version: u64, name: &str) -> Value {
    json::object([("goal", at(n, version)), ("name", text(name))])
}

fn begun(name: &str) -> Value {
    json::object([("name", text(name))])
}

impl Solve {
    fn new() -> Solve {
        let (k, start) = (kernel(), kernel().solved());
        let store = MemoryStore::default();
        Solve::over(CommandLayer::new(k, Table::h08(), secret(), store, "solve", start, ProtectedSet::none()))
    }

    fn over(mut layer: CommandLayer) -> Solve {
        layer.set_settle(Duration::ZERO);
        layer.set_provenance(Box::new(Reader));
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

    fn begin(&mut self, name: &str) -> u64 {
        self.done(BEGIN, begun(name))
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

    fn scramble(&mut self) -> u64 {
        let args = [("seed", Value::Int(7)), ("length", Value::Int(3)), ("phase", text("Core"))];
        self.done(SCRAMBLE_ROW, json::object(args));
        let args = self.preview(json::object([("draft", solving::draft_ref())]));
        self.done("operation.execute", args)
    }

    fn step(&mut self, direction: Direction) -> u64 {
        let hint = self.layer.undo_hint(direction).expect("a target");
        let row = if direction == Direction::Undo { "session.undo" } else { "session.redo" };
        self.done(row, json::object([("confirm", Value::Bool(true)), ("hint", hint.to_json())]))
    }

    fn lock(&mut self, orbits: &[i64]) {
        let orbits = Value::Array(orbits.iter().copied().map(Value::Int).collect());
        self.done("protection.orbit.set", json::object([("confirm", Value::Bool(true)), ("orbits", orbits)]));
    }

    /// Takes the goal back as a whole, as its row says.
    fn take_back(&mut self, target: u64) -> Receipt {
        let hint = self.layer.rollback_hint(target).expect("a target");
        self.press(ROLLBACK_ROW, json::object([("hint", hint.to_json())]))
    }

    fn digest(&self) -> String {
        self.layer.revision().digest.clone()
    }

    fn goals(&self) -> Vec<Value> {
        let told = self.layer.solve_goals(&json::object([])).unwrap();
        assert_eq!(told.as_object().unwrap().len(), 1);
        told.get("goals").and_then(Value::as_array).unwrap().to_vec()
    }

    /// The members `names` of the goal in the row `row`.
    fn told(&self, row: usize, names: &[&str]) -> Vec<Value> {
        let goals = self.goals();
        names.iter().map(|name| goals[row].get(name).unwrap().clone()).collect()
    }

    fn log(&self) -> Vec<Transaction> {
        self.layer.store().log.clone()
    }

    /// What no refused press may change.
    fn stands(&self) -> (String, usize, Vec<Option<u64>>, Vec<Value>) {
        let ways = [Direction::Undo, Direction::Redo];
        let hints = ways.map(|way| self.layer.undo_hint(way).map(|hint| hint.target));
        (self.digest(), self.log().len(), hints.to_vec(), self.goals())
    }

    fn refuses(&mut self, row: &str, args: Value, code: &str) {
        let before = self.stands();
        let receipt = self.press(row, args.clone());
        assert_eq!(refusal(&receipt).code, code, "{row} {}: {:?}", args.canonical(), receipt.status);
        assert_eq!(self.stands(), before, "{row} {}", args.canonical());
    }
}

/// Every step belongs to the goal that was open when it was made. One goal is open at a time: the next one ends it, in the
/// same action.
#[test]
fn a_goal_has_the_steps_that_were_made_while_it_was_open() {
    let mut f = Solve::new();
    let before = f.turn(&star(20));
    let args = json::object([("name", text("first ring")), ("done", text("when it is closed"))]);
    let first = f.done(BEGIN, args);
    let (one, two) = (f.turn(&star(33)), f.turn(&star(5)));
    let second = f.begin("second ring");
    let three = f.turn(&star(7));
    let end = f.done(END, of(2, 1));
    let after = f.turn(&star(9));

    let turns = |orbits: &[i64]| orbits.iter().map(|&orbit| star(orbit).len()).sum::<usize>();
    let told = format!(
        r#"[{{"goal":{{"record":"goal/1","version":2}},"name":"first ring","done":"when it is closed","from":{before},
            "to":{two},"undo":null,"later":{three},"why":null,
            "on":[{{"line":0,"first":{one},"last":{two},"steps":2,"turns":{}}}]}},
          {{"goal":{{"record":"goal/2","version":2}},"name":"second ring","done":null,"from":{},
            "to":{three},"undo":null,"later":{after},"why":null,
            "on":[{{"line":0,"first":{three},"last":{three},"steps":1,"turns":{}}}]}}]"#,
        turns(&[33, 5]),
        second - 1,
        turns(&[7]),
    );
    assert_eq!(Value::Array(f.goals()), read(&told));
    let made = |order: u64| f.log()[order as usize - 1].clone();
    let names = |order: u64| made(order).records.iter().map(|write| write.name.clone()).collect::<Vec<_>>();
    assert_eq!(
        (names(first), names(second), names(end)),
        (vec!["goal/1".into()], vec!["goal/1".into(), "goal/2".into()], vec!["goal/2".into()])
    );
    assert_eq!(f.reopened().goals(), f.goals());
}

/// The solver begins, names and ends a goal, and what they write is no step of a history: it takes no redo away, no undo
/// takes it away, and nothing of the puzzle moves.
#[test]
fn a_goal_is_no_step_and_takes_no_redo_away() {
    let mut f = Solve::new();
    f.turn(&star(20));
    let undone = f.turn(&star(33));
    f.step(Direction::Undo);
    let state = (f.digest(), f.layer.undo_hint(Direction::Undo).unwrap().target);
    f.begin("a");
    f.done(NAME, renamed(1, 1, "b"));
    f.done(END, of(1, 2));
    assert_eq!((f.digest(), f.layer.undo_hint(Direction::Undo).unwrap().target), state);
    assert_eq!(f.layer.undo_hint(Direction::Redo).unwrap().target, undone);
    for history in [f.layer.desk_hint(Direction::Undo), f.layer.layout_hint(Direction::Undo)] {
        assert_eq!(history, None);
    }
    f.step(Direction::Undo);
    let expected = [at(1, 3), text("b"), number(3), number(5), read("[]")];
    assert_eq!(f.told(0, &["goal", "name", "from", "to", "on"]), expected);
    assert_eq!(f.reopened().goals(), f.goals());
}

/// A goal may have steps on several lines, and each line has its own count.
#[test]
fn the_counts_of_a_goal_stand_for_each_line() {
    let mut f = Solve::new();
    f.turn(&star(20));
    f.begin("ring");
    let (first, _) = (f.turn(&star(33)), f.turn(&star(5)));
    f.step(Direction::Undo);
    let other = f.turn(&star(7));
    let lines = f.told(0, &["on"]).remove(0);
    let line = |n: usize, name: &str| lines.as_array().unwrap()[n].get(name).and_then(Value::as_i64).unwrap() as u64;
    assert_eq!(lines.as_array().unwrap().len(), 2);
    assert_eq!((line(0, "line"), line(0, "first"), line(0, "steps")), (0, first, 2));
    assert_eq!((line(1, "line"), line(1, "first"), line(1, "steps")), (other, other, 1));
    // The way to here has one step of the older line and the one of the new line: an undo takes both back.
    assert_eq!(f.told(0, &["undo", "later"]), [number(1), Value::Null]);
    f.take_back(1);
    assert_eq!(f.told(0, &["undo", "later"]), [Value::Null, Value::Null]);
    assert_eq!(f.told(0, &["on"]).remove(0), lines, "the steps stay on their lines");
}

/// Never: the undo of a goal takes back a step that is none of its own, or leaves one of them.
#[test]
fn a_goal_is_taken_back_as_a_whole_while_its_steps_are_the_last() {
    let mut f = Solve::new();
    f.turn(&star(20));
    let start = f.digest();
    f.begin("ring");
    f.turn(&star(33));
    f.turn(&star(5));
    f.done(END, of(1, 1));
    let end = f.digest();
    let [undo, later] = &f.told(0, &["undo", "later"])[..] else { panic!() };
    assert_eq!((undo, later), (&number(1), &Value::Null));
    assert!(landed(&f.take_back(1)));
    let report = f.layer.rollback().unwrap();
    assert_eq!((report.landed, report.of, report.stop.clone()), (2, 2, None));
    assert_eq!(f.digest(), start);
    // The goal stays with its steps, and they can come again.
    assert_eq!(f.told(0, &["goal", "undo"]), [at(1, 2), Value::Null]);
    f.step(Direction::Redo);
    f.step(Direction::Redo);
    assert_eq!((f.digest(), f.told(0, &["undo"])), (end, vec![number(1)]));
    let later = f.turn(&star(7));
    assert_eq!(f.told(0, &["undo", "later"]), [Value::Null, number(later)]);
}

/// Never: the undo of a goal stops in the middle without saying where, or a lock lets a part of it through unseen.
#[test]
fn a_goals_undo_that_a_lock_stops_says_where_it_stands() {
    let mut f = Solve::new();
    f.turn(&star(20));
    f.begin("ring");
    let held = f.turn(&star(33));
    let middle = f.digest();
    f.turn(&star(5));
    f.lock(&[33]);
    let receipt = f.take_back(1);
    let report = f.layer.rollback().expect("a report").clone();
    assert_eq!((report.landed, report.of), (1, 2), "{:?}", receipt.status);
    assert_eq!(report.stop.as_ref().and_then(Status::code), Some(code::ORBIT_WOULD_MOVE), "{report:?}");
    assert_eq!(f.digest(), middle, "the state after the step that the lock holds");
    // The goal still says what is left of it on the way, and how to take that back.
    assert_eq!(f.told(0, &["undo", "later"]), [number(1), Value::Null]);
    assert_eq!(f.layer.undo_hint(Direction::Undo).unwrap().target, held);
    f.lock(&[]);
    assert!(landed(&f.take_back(1)));
    assert_eq!(f.layer.rollback().unwrap().stop, None);
}

/// Never: a refused press writes something. Nobody but the solver has a goal, and a reference to an older version of a
/// goal changes nothing.
#[test]
fn a_press_that_is_refused_writes_nothing() {
    let mut f = Solve::new();
    f.turn(&star(20));
    f.begin("ring");
    f.done(NAME, renamed(1, 1, "outer ring"));
    let long = "x".repeat(81);
    for name in ["", " ", " a", "a ", "a\nb", &long] {
        f.refuses(BEGIN, begun(name), code::ARGUMENT_FORM);
        f.refuses(NAME, renamed(1, 2, name), code::ARGUMENT_FORM);
    }
    let done = |done: Value| json::object([("name", text("a")), ("done", done)]);
    f.refuses(BEGIN, done(Value::Null), code::ARGUMENT_FORM);
    f.refuses(BEGIN, done(text(&"x".repeat(2_001))), code::ARGUMENT_FORM);
    f.refuses(BEGIN, json::object([]), code::ARGUMENT_FORM);
    f.refuses(BEGIN, json::object([("name", text("a")), ("confirm", Value::Bool(true))]), code::ARGUMENT_FORM);
    f.refuses(NAME, json::object([("goal", at(1, 2))]), code::ARGUMENT_FORM);
    // An older version, one that is not there yet, another record and a goal that never was.
    for (n, version) in [(1, 1), (1, 3), (2, 1)] {
        f.refuses(NAME, renamed(n, version, "a"), code::REVISION_GONE);
        f.refuses(END, of(n, version), code::REVISION_GONE);
    }
    let other = json::object([("record", text("goal/01")), ("version", number(2))]);
    f.refuses(END, json::object([("goal", other)]), code::REVISION_GONE);
    f.refuses(NAME, renamed(1, 2, "outer ring"), code::NAMED_OBJECT_INVALID);
    f.done(END, of(1, 2));
    f.refuses(END, of(1, 3), code::NAMED_OBJECT_INVALID);
    // A program's run has no goal.
    for (n, (row, args)) in [(BEGIN, begun("a")), (NAME, renamed(1, 3, "a")), (END, of(1, 3))].into_iter().enumerate() {
        let before = f.stands();
        let epoch = f.layer.revision().epoch;
        let command = format!("r{n}");
        let invocation = Invocation { command, row: row.into(), args, token: None, epoch, budget: None };
        let receipt = f.layer.invoke(&Caller::Runtime { run: "job-1".into() }, invocation);
        assert!(matches!(receipt.status, Status::Refused(_)), "{row}: {:?}", receipt.status);
        assert_eq!(f.stands(), before);
    }
    let asked = f.layer.solve_goals(&json::object([("limit", number(1))]));
    assert_eq!(asked.unwrap_err().code, code::ARGUMENT_FORM);
}

/// An empty text for when the goal is done is none, and the text may have more lines.
#[test]
fn the_words_for_when_a_goal_is_done_are_the_solvers() {
    let mut f = Solve::new();
    for (said, kept) in [("", Value::Null), ("two\nlines", text("two\nlines"))] {
        f.done(BEGIN, json::object([("name", text("a")), ("done", text(said))]));
        assert_eq!(f.goals().last().unwrap().get("done"), Some(&kept));
    }
}

/// The palette says why a goal cannot be ended or named, before it is pressed.
#[test]
fn the_rows_say_when_there_is_nothing_to_name_or_to_end() {
    let mut f = Solve::new();
    let ready = |f: &Solve| [BEGIN, NAME, END].map(|row| f.layer.availability(row).is_ok());
    assert_eq!(ready(&f), [true, false, false]);
    f.begin("ring");
    assert_eq!(ready(&f), [true, true, true]);
    f.done(END, of(1, 1));
    assert_eq!(ready(&f), [true, true, false]);
}

/// A new solve in the session does not end a goal: only the solver does. So the open goal is shown there too, before it
/// has a step.
#[test]
fn an_open_goal_is_shown_in_the_solve_that_follows() {
    let mut f = Solve::new();
    f.turn(&star(20));
    f.begin("closed");
    f.begin("open");
    f.scramble();
    let names = |f: &Solve| f.goals().iter().map(|goal| goal.get("name").unwrap().clone()).collect::<Vec<_>>();
    assert_eq!(names(&f), [text("open")]);
    assert_eq!(f.told(0, &["on"]), [read("[]")]);
    let first = f.turn(&star(5));
    let on = f.told(0, &["on"]).remove(0);
    assert_eq!(on.as_array().unwrap()[0].get("first"), Some(&number(first)));
    assert_eq!(f.reopened().goals(), f.goals());
}

/// Never: a journal in which a goal was changed afterwards opens as if nothing was. Each fault stands in the last action,
/// and the one before it is the newest that replays.
#[test]
fn a_goal_that_no_press_made_does_not_replay() {
    let mut f = Solve::new();
    f.turn(&star(20));
    f.begin("ring");
    f.turn(&star(33));
    let began = f.layer.store().clone();
    let mut other = f.reopened();
    other.begin("next");
    let begin = other.layer.store().clone();
    let mut other = f.reopened();
    other.done(NAME, renamed(1, 1, "outer"));
    let name = other.layer.store().clone();
    f.done(END, of(1, 1));
    let end = f.layer.store().clone();

    type Fault = Box<dyn Fn(&mut Transaction)>;
    let member = |record: usize, name: &'static str, value: Value| -> Fault {
        Box::new(move |t| {
            let held = t.records[record].value.as_mut().unwrap();
            let Value::Object(fields) = &mut held.payload else { panic!() };
            fields.insert(name.to_owned(), value.clone());
        })
    };
    let faults: Vec<(&MemoryStore, &str, Fault)> = vec![
        (&begin, "another beginning", member(1, "from", number(1))),
        (&begin, "a goal that begins ended", member(1, "to", number(4))),
        (&begin, "a name that no press takes", member(1, "name", text(" a"))),
        (&begin, "the older goal ends elsewhere", member(0, "to", number(1))),
        (&begin, "the older goal has another name", member(0, "name", text("a"))),
        (&begin, "the older goal stays open", Box::new(|t| drop(t.records.remove(0)))),
        (&begin, "a goal with a gap before it", Box::new(|t| t.records[1].name = "goal/3".into())),
        (&begin, "a goal under another row", Box::new(|t| t.row = END.into())),
        (&begin, "a goal of a tool", Box::new(|t| t.row = "worksheet.save".into())),
        (&begin, "a goal of a run", Box::new(|t| t.caller = Caller::Runtime { run: "job-1".into() })),
        (&begin, "a confirmation", Box::new(|t| t.confirm = true)),
        (&begin, "another result", Box::new(|t| t.result = Some("0".repeat(64)))),
        (&name, "a rename moves the beginning", member(0, "from", number(0))),
        (&name, "a rename ends it", member(0, "to", number(3))),
        (&name, "the name that it has", member(0, "name", text("ring"))),
        (&end, "an end elsewhere", member(0, "to", number(2))),
        (&end, "an end that is none", member(0, "to", Value::Null)),
        (&end, "an end with another name", member(0, "name", text("a"))),
        (&end, "an end of another goal", Box::new(|t| t.records[0].name = "goal/2".into())),
    ];
    for store in [&began, &begin, &name, &end] {
        assert_eq!(open((*store).clone()).recovery(), None);
    }
    for (store, what, fault) in faults {
        let mut store = store.clone();
        fault(store.log.last_mut().unwrap());
        let reopened = open(store);
        assert!(reopened.recovery().is_some(), "{what}");
        assert_eq!(reopened.position().order, 3, "{what}");
    }
}

/// A record that an earlier build let another row write under a goal's name is no goal, and a new goal takes a number
/// beside it.
#[test]
fn a_record_from_before_the_rows_is_no_goal() {
    let mut f = Solve::new();
    let value =
        |payload: Value| json::object([("payload", payload), ("provenance", text("{}")), ("record", text("x"))]);
    let payload = read(r#"{"name": "mine", "done": null, "from": 0, "to": null}"#);
    f.done("workspace.set", value(payload.clone()));
    f.done("workspace.set", value(payload.clone()));
    let mut store = f.layer.store().clone();
    for (n, name) in ["goal/4", "goal/09"].into_iter().enumerate() {
        store.log[n].record.as_mut().unwrap().name = name.into();
        // Without the record that its first write left under this name, the second is another one.
        store.log[n].history = None;
    }
    let mut f = Solve::over(open(store));
    assert_eq!((f.layer.recovery(), f.goals()), (None, vec![]));
    f.begin("ring");
    assert_eq!(f.told(0, &["goal"]), [at(5, 1)]);
    let held = RecordWrite { name: "goal/4".into(), value: Some(RecordValue { payload, provenance: "{}".into() }) };
    assert_eq!(f.layer.record("goal/4"), held.value.as_ref());
    assert_eq!(f.reopened().goals(), f.goals());
}
