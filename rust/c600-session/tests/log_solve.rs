//! What the log of a session says of its solves beside the moves (ADR-D01.80): goals, hidden lines, marked stretches, plans
//! and the layers of locks, without a word of the solver's.

mod common;

use c600_command::kept::{
    Block, BlockMember, BlockMode, Branch, Holds, Kept, Lock, OrbitPlan, Plan, PlanTool, Stretch,
};
use c600_command::sets::SavedSet;
use c600_command::{
    draft_args, CommandLayer, Direction, HeadlessFrames, History, RecordValue, RecordWrite, Secret, Shell, Stands,
    Status, Table, Transaction, TransactionKind,
};
use c600_kernel::json::{object, Value};
use c600_kernel::ProtectedSet;
use c600_log::solve::{self, Group, Parts, Tool};
use c600_log::Log;
use c600_session::disk::MemDisk;
use c600_session::documents::session_log;
use c600_session::JournalStore;

/// What the solver wrote, in every place where a text may stand.
const OWN: &str = "the solver's own words";

fn text(s: &str) -> Value {
    Value::String(s.to_owned())
}

fn own() -> Option<String> {
    Some(OWN.to_owned())
}

struct Solve {
    layer: CommandLayer<JournalStore>,
    shell: Shell,
    frames: HeadlessFrames,
}

impl Solve {
    fn new() -> Solve {
        let (k, secret) = (common::kernel(), || Secret::fixed([7; 32]));
        let store = JournalStore::create(Box::new(MemDisk::new())).unwrap();
        let layer = CommandLayer::new(k.clone(), Table::h08(), secret(), store, "s", k.solved(), ProtectedSet::none());
        Solve { layer, shell: Shell::new(secret(), "solver"), frames: HeadlessFrames::new() }
    }

    fn done(&mut self, row: &str, args: Value) -> u64 {
        let receipt = self.shell.invoke(&mut self.layer, row, args).unwrap();
        assert!(matches!(receipt.status, Status::Committed(_) | Status::Completed(_)), "{row}: {:?}", receipt.status);
        self.layer.position().order
    }

    fn turn(&mut self, letters: &[i64]) -> u64 {
        let moves = Value::Array(letters.iter().copied().map(Value::Int).collect());
        let word = Value::Array(vec![object([("kind", text("word")), ("moves", moves)])]);
        let status = self.shell.invoke(&mut self.layer, "operation.preview", draft_args(&word)).unwrap().status;
        let Status::Running(id) = status else { panic!("{status:?}") };
        self.layer.run_jobs();
        self.frames.present(&mut self.shell, &mut self.layer, id).unwrap();
        self.done("operation.execute", object([("preview", Value::Int(id as i64))]))
    }

    fn back(&mut self) -> u64 {
        let hint = self.layer.undo_hint(Direction::Undo).unwrap();
        self.done("session.undo", object([("hint", hint.to_json())]))
    }

    fn history(&self) -> History {
        self.layer.store().history_reader().history().unwrap()
    }
}

/// Lets `row` write the record `name` as the next action, or take it away, as the rows do that other packages build.
fn write(history: &mut History, row: &str, name: &str, payload: Option<Value>) {
    let value = payload.map(|payload| RecordValue { payload, provenance: "own".into() });
    let records = vec![RecordWrite { name: name.to_owned(), value }];
    let last = history.transactions.last().unwrap().clone();
    let (order, pre) = (last.order + 1, last.post.clone());
    history.transactions.push(Transaction {
        order,
        kind: TransactionKind::Workspace,
        row: row.to_owned(),
        history: Some(Stands::Nowhere),
        target: None,
        result: None,
        records,
        pre,
        ..last
    });
}

fn keep<K: Kept>(history: &mut History, row: &str, number: u64, kept: &K) {
    write(history, row, &format!("{}{number}", K::PREFIX), Some(kept.to_payload()));
}

/// The log of `history` after it was written and read, with how many texts and records it says that it left out.
fn log(history: &History) -> (Log, i64) {
    let log = session_log(&common::kernel(), &Table::h08(), history).unwrap();
    let bytes = c600_log::write(&log).unwrap();
    assert!(!String::from_utf8(bytes.clone()).unwrap().contains(OWN));
    let read = c600_log::read(&bytes).unwrap();
    assert_eq!(read.solve, log.solve);
    let left = read.workspace.get("left_out").map_or(0, |left| left.as_i64().unwrap());
    (read, left)
}

fn goal(from: u64, to: Option<u64>) -> solve::Goal {
    solve::Goal { name: None, done: None, from, to }
}

/// The rows of goals in a session: each goal says from which entry to which it went, also over an undo and over the
/// actions that have no entry. A solve with no goal has none of these extensions.
#[test]
fn a_log_says_when_each_goal_was_open() {
    let mut f = Solve::new();
    let begin = || object([("name", text(OWN)), ("done", text(OWN))]);
    f.turn(&[1]);
    assert_eq!(log(&f.history()).0.solve, Parts::default());
    f.done("solve.goal.begin", begin());
    f.turn(&[2]);
    f.back();
    f.done("solve.goal.begin", begin());
    f.turn(&[3]);
    let (log, left) = log(&f.history());
    let [one, two] = &log.solve.goals[..] else { panic!("{:?}", log.solve) };
    let entry = |kind: &str| log.moves.iter().filter(|entry| format!("{:?}", entry.action).starts_with(kind)).count();
    assert_eq!((entry("Commit"), entry("Cursor"), left), (3, 1, 4));
    let at = |letter: i64| {
        let of = |entry: &c600_log::MoveEntry| format!("{:?}", entry.action).contains(&format!("Int({letter})"));
        log.moves.iter().position(of).unwrap() as u64
    };
    assert_eq!((one, two), (&goal(one.from, Some(two.from)), &goal(two.from, None)));
    // The first one began after the first turn and before the second, the second one before the third.
    assert!((1..=at(2)).contains(&one.from) && (at(2) + 1..=at(3)).contains(&two.from), "{one:?} {two:?}");
}

/// A session of two lines, `[1]` before both, with what the rows of other packages keep of a solve.
fn lines() -> (Solve, [u64; 4]) {
    let mut f = Solve::new();
    let (one, two) = (f.turn(&[1]), f.turn(&[2]));
    f.back();
    let (three, four) = (f.turn(&[3]), f.turn(&[4]));
    (f, [one, two, three, four])
}

/// Hidden lines, stretches and plans stand in the log by the ids of its entries. What the solver took away is not there,
/// and no more is a stretch whose way is gone.
#[test]
fn a_log_has_the_hidden_lines_the_stretches_and_the_plan() {
    let (f, [one, two, three, four]) = lines();
    let mut history = f.history();
    let ids: Vec<String> = {
        let (log, _) = log(&history);
        let commits = log.moves.iter().filter(|entry| matches!(entry.action, c600_log::MoveAction::Commit(_)));
        commits.map(|entry| entry.id.clone()).collect()
    };
    let line = |dropped| Branch { name: own(), dropped };
    // The first line has no action that opened it: the number 0, and null in the log.
    keep(&mut history, "session.branch.drop", 0, &line(true));
    keep(&mut history, "session.branch.name", three, &line(false));
    let stretch = |line, first, last| Stretch { name: own(), line, first, last };
    keep(&mut history, "recording.stretch.set", 1, &stretch(three, Some(one), Some(four)));
    keep(&mut history, "recording.stretch.set", 2, &stretch(three, Some(two), Some(four)));
    keep(&mut history, "recording.stretch.set", 3, &stretch(0, Some(one), Some(one)));
    keep(&mut history, "recording.stretch.set", 3, &stretch(0, None, None));
    let of = |tool, buffers, aside| OrbitPlan { note: own(), tool, buffers, aside };
    let plan = Plan {
        order: vec![7, 3],
        orbits: [
            (3, of(Some(PlanTool::Macro { record: "macro/ring".into(), version: 2 }), Some([Some(5), Some(9)]), false)),
            (7, of(Some(PlanTool::Module { module: "cycles@3".into() }), Some([Some(5), None]), true)),
            (8, of(None, None, false)),
        ]
        .into(),
        tomorrow: own(),
        told: Some(true),
    };
    keep(&mut history, "solve.plan.set", 0, &plan);
    let (log, left) = log(&history);
    let id = |order| ids[[one, two, three, four].iter().position(|of| *of == order).unwrap()].clone();
    assert_eq!(log.solve.lines, [solve::Line { line: None, name: None, dropped: true, opened: None }]);
    let expected = solve::Stretch { name: None, line: Some(id(three)), first: id(one), last: id(four) };
    assert_eq!(log.solve.stretches, [expected]);
    let of = |tool, buffers, aside| solve::OrbitPlan { note: None, tool: Some(tool), buffers: Some(buffers), aside };
    let orbits = [
        (3, of(Tool::Macro { record: "macro/ring".into(), version: 2 }, [Some(5), Some(9)], false)),
        (7, of(Tool::Module("cycles@3".into()), [Some(5), None], true)),
    ];
    let plan = solve::Plan { solve: None, order: vec![7, 3], orbits: orbits.into(), tomorrow: None, told: Some(true) };
    assert_eq!(log.solve.plans, [plan]);
    // Two lines, three stretches, one of which was taken away with its name kept, three notes and the plan's last text.
    assert_eq!(left, 2 + 3 + 4);
}

fn closed(groups: &[&str]) -> Lock {
    let groups = groups.iter().map(|group| (*group).to_owned()).collect();
    Lock { name: OWN.into(), on: true, holds: Holds { places: vec![9, 4], pieces: vec![3], groups, orbits: vec![6] } }
}

/// Never: a log of a solve with a closed layer that a reader could open unlocked, whatever the layer's groups are.
#[test]
fn a_closed_layer_stands_in_the_log_with_what_it_holds() {
    let (f, _) = lines();
    let mut history = f.history();
    let set = |kind, members| {
        SavedSet { name: "ring".into(), kind, members }.payload(&f.layer.revision().identity, f.layer.revision())
    };
    write(&mut history, "set.save", "set/ring", Some(set("position", vec![2, 8])));
    write(&mut history, "set.save", "set/own", Some(set("identity", vec![1])));
    let member = BlockMember { place: 4, piece: 3, mode: BlockMode::Exact, slots: Some(vec![9, 7]) };
    write(&mut history, "block.add_current", "block/home", Some(Block { members: vec![member] }.to_payload()));
    keep(&mut history, "protection.layer.save", 1, &closed(&["set/ring", "set/lost", "block/home"]));
    keep(&mut history, "protection.layer.save", 2, &Lock { on: false, ..closed(&["set/own"]) });
    keep(&mut history, "protection.layer.save", 3, &closed(&[]));
    // A layer that is taken away leaves its record with nothing in it.
    write(&mut history, "protection.layer.remove", "lock/3", Some(Value::Null));
    // A set that another row wrote since is none that can be judged.
    write(&mut history, "workspace.set", "set/own", Some(text(OWN)));
    let parsed = session_log(&common::kernel(), &Table::h08(), &history).unwrap();
    let bytes = String::from_utf8(c600_log::write(&parsed).unwrap()).unwrap();
    assert!(bytes.contains("solve.locks.closed") && bytes.contains("solve.locks.open"));
    let (log, left) = log(&history);
    let holds = |groups: &[&str]| solve::Holds {
        places: [4, 9].into(),
        pieces: [3].into(),
        groups: groups.iter().map(|group| (*group).to_owned()).collect(),
        orbits: [6].into(),
    };
    let layer = |on, groups: &[&str]| solve::Layer { name: None, on, holds: holds(groups) };
    let layers = [(1, layer(true, &["set/ring", "set/lost", "block/home"])), (2, layer(false, &["set/own"]))];
    assert_eq!(log.solve.layers, layers.into());
    let member = solve::BlockMember { place: 4, piece: 3, exact: true, slots: Some(vec![9, 7]) };
    let groups = [
        ("block/home", Group::Block(vec![member])),
        ("set/lost", Group::Missing),
        ("set/own", Group::Missing),
        ("set/ring", Group::Places([2, 8].into())),
    ];
    assert_eq!(log.solve.groups, groups.map(|(name, group)| (name.to_owned(), group)).into());
    // The names of the two layers, and the free record.
    assert_eq!(left, 3);
}

/// The rows of the locks and the blocks: after each of them the session has a log that reads back, which says of every layer
/// whether it is closed and names the places that it holds.
#[test]
fn each_row_of_the_locks_leaves_a_solve_that_has_a_log() {
    let (mut f, _) = lines();
    let list = |numbers: &[i64]| Value::Array(numbers.iter().copied().map(Value::Int).collect());
    let yes = || ("confirm", Value::Bool(true));
    let layer = |version| ("layer", object([("record", text("lock/1")), ("version", Value::Int(version))]));
    let ring = [("kind", text("position")), ("members", list(&[5])), ("name", text("ring"))];
    let groups = Value::Array(vec![text("set/ring"), text("block/home")]);
    let holds = [("groups", groups), ("orbits", list(&[])), ("pieces", list(&[])), ("places", list(&[7]))];
    let home = [("mode", text("exact")), ("positions", list(&[2, 3]))];
    let taken = object([("block", text("home")), ("position", Value::Int(3))]);
    let single = |place| ("position", Value::Int(place));
    let rows = [
        ("set.save", object(ring)),
        ("block.add_home", object(home)),
        ("protection.layer.save", object([("holds", object(holds)), ("name", text(OWN)), ("on", Value::Bool(true))])),
        ("protection.position.protect", object([("mode", text("exact")), single(9)])),
        ("protection.layer.switch", object([yes(), layer(1), ("on", Value::Bool(false))])),
        ("block.remove", object([("requirement", taken)])),
        ("protection.position.release", object([yes(), ("mode", text("both")), single(9)])),
        ("protection.layer.remove", object([yes(), layer(2)])),
    ];
    let mut seen = Vec::new();
    for (row, args) in rows {
        f.done(row, args);
        let parts = log(&f.history()).0.solve;
        let of = |(id, layer): (&u64, &solve::Layer)| (*id, layer.on, layer.holds.places.iter().copied().collect());
        let layers: Vec<(u64, bool, Vec<u64>)> = parts.layers.iter().map(of).collect();
        let Some(Group::Block(home)) = parts.groups.get("block/home") else {
            assert!(!parts.layers.contains_key(&1), "{row}");
            seen.push((layers, 0));
            continue;
        };
        assert_eq!(parts.groups["set/ring"], Group::Places([5].into()), "{row}");
        seen.push((layers, home.len()));
    }
    let (on, off) = ((1, true, vec![7]), (1, false, vec![7]));
    let (held, let_go) = ((2, true, vec![9]), (2, true, vec![]));
    let expected = [
        (vec![], 0),
        (vec![], 0),
        (vec![on.clone()], 2),
        (vec![on, held.clone()], 2),
        (vec![off.clone(), held.clone()], 2),
        (vec![off.clone(), held], 1),
        (vec![off, let_go.clone()], 1),
        (vec![let_go], 0),
    ];
    assert_eq!(seen, expected);
}

/// Never: a layer that may be closed and that nobody can read is left out in silence. The log has it as closed, without
/// what it holds, and counts it. What another row wrote under the name of one, as an earlier build let it, is none.
#[test]
fn a_layer_that_does_not_read_is_closed_in_the_log() {
    let (f, _) = lines();
    let mut history = f.history();
    write(&mut history, "workspace.set", "lock/1", Some(closed(&[]).to_payload()));
    assert_eq!(log(&history).0.solve, Parts::default());
    write(&mut history, "protection.layer.save", "lock/2", Some(object([("on", Value::Bool(false))])));
    let log = log(&history).0;
    let layers = [(2, solve::Layer { name: None, on: true, holds: solve::Holds::default() })];
    assert_eq!(log.solve, Parts { layers: layers.into(), ..Parts::default() });
    assert_eq!(log.workspace.get("unread_locks"), Some(&Value::Int(1)));
}

/// A plan says to which solve it belongs: the one that a reset began has the entry of the reset.
#[test]
fn each_solve_of_a_session_has_its_own_plan() {
    let (mut f, _) = lines();
    let reset = f.done("session.reset", object([("confirm", Value::Bool(true)), ("session", text("s"))]));
    let mut history = f.history();
    let plan = |orbit| Plan { order: vec![orbit], ..Plan::default() };
    keep(&mut history, "solve.plan.set", reset, &plan(2));
    keep(&mut history, "solve.plan.set", 0, &plan(1));
    let (log, left) = log(&history);
    let plans: Vec<_> = log.solve.plans.iter().map(|plan| (plan.solve.clone(), plan.order.clone())).collect();
    let [(None, one), (Some(began), two)] = &plans[..] else { panic!("{plans:?}") };
    assert_eq!((one, two, left), (&vec![1], &vec![2], 0));
    let entry = log.moves.iter().find(|entry| entry.id == *began).unwrap();
    assert!(format!("{:?}", entry.action).contains("session.reset"), "{entry:?}");
}
