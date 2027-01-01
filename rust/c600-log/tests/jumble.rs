//! The steps with Jumble on in a log (W13): what goes out comes in, and what must never happen. A small engine stands in for
//! the jumbled puzzle here: its poses are the digest of all that led to them, so that no two ways come to the same. The real
//! one, under the pinned menu, turns whole solves in `c600-session/tests/log_jumble.rs`.

mod common;

use std::cell::Cell;

use c600_kernel::json::{self, Value};
use c600_kernel::{IdentityBlock, Kernel, Puzzle, Refusal, Snapshot};
use c600_log::jumble::{Jumble, JumbleAct, JumbleStep, Jumbling, Left, Off, On, Scrambled, Turn, NAME, OFF, ON, TURN};
use c600_log::solve::{Goal, Stretch};
use c600_log::{
    code, compile, compile_with, read, record, wire, write, Compiled, Gate, GateResult, Log, MoveAction, Recorder,
};

use common::{kernel, sha256};

const NOT_IN_MENU: &str = "TEST:input.twist_not_in_menu";
const NO_CHECKPOINT: &str = "TEST:input.no_checkpoint";

fn text(s: &str) -> Value {
    Value::String(s.to_owned())
}

fn digest(of: &[&str]) -> String {
    sha256(of.join("/").as_bytes())
}

fn identity() -> IdentityBlock {
    IdentityBlock {
        puzzle: Puzzle::Jumbling,
        model_id: kernel().identity().model_id,
        menu_id: Some(digest(&["menu"])),
        menu_order: Some(digest(&["menu order"])),
        contract_rev: Some("a revision".to_owned()),
    }
}

/// An engine whose turns are numbers: a word that sums to nothing ends at a label checkpoint.
struct Toy {
    identity: IdentityBlock,
    /// How often it was asked to turn.
    asked: Cell<usize>,
}

struct Poses {
    labels: String,
    digest: String,
    sum: i64,
    letters: u64,
}

impl Toy {
    fn new() -> Toy {
        Toy { identity: identity(), asked: Cell::new(0) }
    }
}

fn refusal(code: &'static str) -> Refusal {
    Refusal { code, message: "the engine refuses".to_owned(), fact: None }
}

fn literal(word: &[i64]) -> String {
    digest(&["word", &format!("{word:?}")])
}

fn certificate(letters: u64) -> Value {
    json::object([
        ("nu", Value::Int(0)),
        ("nu_source", text("retained_witness")),
        ("turns", text(&letters.to_string())),
    ])
}

impl Jumbling for Toy {
    type Twist = i64;
    type Poses = Poses;

    fn identity(&self) -> IdentityBlock {
        self.identity.clone()
    }

    /// The item is the first number of the matrix. It must be one of the menu, and the record the one that it has.
    fn twist(&self, record: &Value) -> Result<i64, Refusal> {
        let number = record.get("matrix").and_then(|m| m.as_array()?[0].as_array()?[0].as_array()?[0].as_i64());
        let item = number.filter(|n| (-9..=9).contains(n) && *n != 0 && *record == rotation(*n));
        item.ok_or_else(|| refusal(NOT_IN_MENU))
    }

    fn enter(&self, from: Option<&Poses>, letters: &[i32], labels: &str) -> Result<Poses, Refusal> {
        let root = from.map_or("solved", |poses| &poses.digest);
        let digest = digest(&["entry", root, &format!("{letters:?}"), labels]);
        let before = from.map_or(0, |poses| poses.letters) + letters.len() as u64;
        Ok(Poses { labels: labels.to_owned(), digest, sum: 0, letters: before })
    }

    fn turn(&self, poses: &Poses, word: &[i64]) -> Result<(Poses, String), Refusal> {
        self.asked.set(self.asked.get() + 1);
        let literal = literal(word);
        let digest = digest(&["turn", &poses.digest, &literal]);
        let (sum, letters) = (poses.sum + word.iter().sum::<i64>(), poses.letters + word.len() as u64);
        Ok((Poses { labels: poses.labels.clone(), digest, sum, letters }, literal))
    }

    fn digest<'p>(&self, poses: &'p Poses) -> &'p str {
        &poses.digest
    }

    /// It leaves at the solved labels.
    fn leave(&self, kernel: &Kernel, poses: &Poses) -> Result<Left, Refusal> {
        if poses.sum != 0 {
            return Err(refusal(NO_CHECKPOINT));
        }
        let word = digest(&["journal", &poses.letters.to_string()]);
        let certificate = certificate(poses.letters);
        Ok(Left { state: kernel.solved(), letters: poses.letters, word, certificate })
    }
}

/// A rotation record as the journal has it, with a number too big for 64 bits and one that is no integer.
fn rotation(item: i64) -> Value {
    let number = |a: i64| Value::Array(vec![Value::Int(a), Value::Int(0), Value::Int(1)]);
    let big = Value::Number("-170141183460469231731687303715884105728".to_owned());
    let row = |first| {
        Value::Array(vec![first, number(0), number(1), Value::Array(vec![big.clone(), Value::Int(5), Value::Int(4)])])
    };
    let matrix = Value::Array(vec![row(number(item)), row(number(0)), row(number(0)), row(number(0))]);
    let choice = if item > 0 {
        json::object([("kind", text("menu_direct")), ("index", Value::Int(item))])
    } else {
        let distance = Value::Array(vec![Value::Int(7), Value::Int(-3), Value::Int(8)]);
        json::object([("kind", text("menu_drag")), ("index", Value::Int(-item)), ("distance2", distance)])
    };
    json::object([("cap", Value::Int(3)), ("choice", choice), ("matrix", matrix)])
}

/// Writes a solve with its steps with Jumble on, as a session has them.
struct Play {
    recorder: Recorder<'static>,
    jumble: Jumble,
    /// The poses at each node with Jumble on, and where the cursor is among them.
    poses: Option<Poses>,
    from: Option<(String, Poses)>,
    on: String,
    way: Vec<i32>,
}

const TOY_ROW: &str = "jumble.word.commit";

impl Play {
    fn new() -> Play {
        let jumble = Jumble { identity: identity(), rotations: Vec::new(), steps: Vec::new(), saved: None };
        Play { recorder: Recorder::new(kernel()), jumble, poses: None, from: None, on: String::new(), way: Vec::new() }
    }

    fn node(&mut self, what: &str, act: JumbleAct) -> String {
        let entry = self.recorder.workspace(what, json::object([("row", text(TOY_ROW))]), None);
        self.jumble.steps.push(JumbleStep { entry: entry.clone(), act });
        entry
    }

    fn commit(&mut self, letters: &[i32]) -> String {
        let moves = Value::Array(letters.iter().map(|&m| Value::Int(i64::from(m))).collect());
        let word = Value::Array(vec![json::object([("kind", text("word")), ("moves", moves)])]);
        self.way.extend(letters);
        self.recorder.commit(&word, "hand", "turn", None).unwrap()
    }

    fn on(&mut self) -> String {
        let labels = self.recorder.state().digest().to_owned();
        let root = self.from.as_ref().map(|(_, poses)| poses);
        let poses = Toy::new().enter(root, &self.way, &labels).unwrap();
        let bytes: Vec<u8> = self.way.iter().flat_map(|letter| letter.to_le_bytes()).collect();
        let on = On {
            from: self.from.as_ref().map(|(exit, _)| exit.clone()),
            letters: self.way.len() as u64,
            word: sha256(&bytes),
            pre: labels,
            post: poses.digest.clone(),
        };
        self.poses = Some(poses);
        self.on = self.node(ON, JumbleAct::On(on));
        self.on.clone()
    }

    fn turn(&mut self, word: &[i64], scramble: Option<Scrambled>) -> String {
        let poses = self.poses.take().unwrap();
        let pre = poses.digest.clone();
        let (poses, literal) = Toy::new().turn(&poses, word).unwrap();
        let place = |record: Value| {
            let at = self.jumble.rotations.iter().position(|kept| kept == &record);
            at.unwrap_or_else(|| {
                self.jumble.rotations.push(record);
                self.jumble.rotations.len() - 1
            }) as u64
        };
        let rotations = word.iter().map(|&item| rotation(item)).map(place).collect();
        let post = poses.digest.clone();
        self.poses = Some(poses);
        let said = |s: &str| s.to_owned();
        let (origin, note, assistance) = (said("hand"), said("a turn"), said("manual"));
        self.node(TURN, JumbleAct::Turn(Turn { rotations, literal, origin, note, assistance, scramble, pre, post }))
    }

    /// The exit. The toy leaves at the solved labels, and so does the recorder, whose cursor did not see the turns: the word
    /// before the crossing has to be taken back first, or the log's next commit has another state before it.
    fn off(&mut self) -> String {
        let poses = self.poses.take().unwrap();
        let left = Toy::new().leave(kernel(), &poses).unwrap();
        let off = Off {
            on: self.on.clone(),
            letters: left.letters,
            word: left.word,
            certificate: left.certificate,
            pre: poses.digest.clone(),
            post: left.state.digest().to_owned(),
        };
        let exit = self.node(OFF, JumbleAct::Off(off));
        self.from = Some((exit.clone(), poses));
        self.way.clear();
        exit
    }

    fn finish(mut self) -> Log {
        self.jumble.saved = self.poses.map(|poses| poses.digest);
        let mut log = self.recorder.finish();
        log.solve.jumble = Some(self.jumble);
        log
    }
}

/// 1 and 2 are turns that take each other back, 3 a crossing, 4 a scramble, 5 and 6 turns, 7 the exit, 8 and 9 turns again,
/// 10 the second crossing, from the exit, and 11 a turn.
fn play(out: bool) -> Log {
    let mut play = Play::new();
    play.commit(&[2, 4]);
    play.commit(&[-4, -2]);
    play.on();
    let made = Scrambled { generator: "toy-1".to_owned(), lattice_length: 2, length: 1, seed: u64::MAX };
    play.turn(&[1, 2, 1], Some(made));
    play.turn(&[-3], None);
    play.turn(&[2, -3], None);
    play.off_at(out)
}

impl Play {
    fn off_at(mut self, out: bool) -> Log {
        self.turn(&[1, -1], None);
        self.turn(&[1, -1], None);
        // The sum is 4 - 3 - 1 = 0.
        self.off();
        self.commit(&[6]);
        self.commit(&[-6]);
        self.on();
        self.turn(&[5, 1], None);
        if out {
            self.turn(&[-3, -3], None);
            self.off();
            self.commit(&[8]);
        }
        self.finish()
    }
}

fn bytes(log: &Log) -> Vec<u8> {
    write(log).unwrap_or_else(|problem| panic!("{problem}"))
}

fn compiled(log: &Log) -> Compiled {
    compile_with(kernel(), Some(&Toy::new()), &bytes(log))
}

fn passed(compiled: &Compiled) {
    assert!(compiled.passed(), "{:?}", compiled.problems());
}

/// The log's own text with `edit` made in its record, sealed anew.
fn edited(log: &Log, edit: impl FnOnce(&mut Value)) -> Vec<u8> {
    let mut record = record(log).unwrap();
    let Value::Object(payload) = at(&mut record, "payload") else { panic!("no payload") };
    payload.remove("seal");
    edit(&mut record);
    let seal = sha256(&wire::json_bytes(&record).unwrap());
    let Value::Object(payload) = at(&mut record, "payload") else { panic!("no payload") };
    payload.insert("seal".to_owned(), wire::digest_ref("content", &seal));
    wire::encode(&record).unwrap()
}

fn at<'v>(value: &'v mut Value, path: &str) -> &'v mut Value {
    path.split('/').fold(value, |value, step| match value {
        Value::Object(fields) => fields.get_mut(step).unwrap_or_else(|| panic!("no `{step}` in `{path}`")),
        Value::Array(items) => &mut items[step.parse::<usize>().unwrap()],
        _ => panic!("nothing at `{step}` of `{path}`"),
    })
}

fn extension(record: &mut Value) -> &mut Value {
    let Value::Array(extensions) = at(record, "extensions") else { panic!("no extensions") };
    extensions.iter_mut().find(|e| e.get("name").and_then(Value::as_str) == Some(NAME)).unwrap()
}

// ----- what goes out comes in -----

#[test]
fn a_solve_with_jumble_on_comes_back_as_it_was() {
    for out in [true, false] {
        let log = play(out);
        let bytes = bytes(&log);
        assert_eq!(read(&bytes).unwrap(), log);
        assert_eq!(write(&read(&bytes).unwrap()).unwrap(), bytes);
        let compiled = compile_with(kernel(), Some(&Toy::new()), &bytes);
        passed(&compiled);
        assert!(!compiled.read_only());
        let jumble = log.solve.jumble.as_ref().unwrap();
        // With Jumble on at the saved step the solve stands at poses and at no state.
        assert_eq!(compiled.poses(), jumble.saved.as_deref());
        assert_eq!(compiled.state().map(Snapshot::digest), out.then_some(&log.saved.state[..]));
        assert_eq!(out, jumble.saved.is_none());
    }
}

#[test]
fn a_solve_that_never_had_jumble_on_keeps_its_bytes() {
    let mut play = Play::new();
    play.commit(&[2, 4]);
    let log = play.recorder.finish();
    assert!(!String::from_utf8(bytes(&log)).unwrap().contains(NAME));
    passed(&compile(kernel(), &bytes(&log)));
}

/// A goal, a name and a stretch stand on a crossing, a turn with Jumble on and an exit as on any other step.
#[test]
fn a_stretch_goes_over_turns_with_jumble_on() {
    let mut log = play(true);
    let stretch = |first: &str, last: &str| Stretch { name: None, line: None, first: first.into(), last: last.into() };
    log.solve.goals = vec![Goal { name: Some("Mixed".into()), done: None, from: 0, to: Some(5) }];
    log.solve.stretches = vec![stretch("1", "5"), stretch("4", "11"), stretch("3", "9")];
    assert_eq!(read(&bytes(&log)).unwrap(), log);
    passed(&compiled(&log));
    // But not on a step that the way to the last one does not lead over, nor on one that is none.
    for (first, last) in [("5", "3"), ("3", "none")] {
        log.solve.stretches = vec![stretch(first, last)];
        assert_eq!(write(&log).unwrap_err().code, code::PERSISTENCE_FORMAT, "{first} to {last}");
    }
}

// ----- 1: another state or another pose -----

/// Each thing that a step says of itself is compared with what its turns come to, and so are both saved standings.
#[test]
fn a_step_that_differs_from_its_turns_binds_no_state() {
    let log = play(false);
    let other = digest(&["another"]);
    let count = log.solve.jumble.as_ref().unwrap().steps.len();
    let mut seen = 0;
    for i in 0..count {
        let fields = match log.solve.jumble.as_ref().unwrap().steps[i].act {
            JumbleAct::On(_) => &["pre", "post", "word", "letters"][..],
            JumbleAct::Turn(_) => &["pre", "post", "literal"],
            JumbleAct::Off(_) => &["pre", "post", "word", "letters", "certificate"],
        };
        for field in fields {
            let mut changed = log.clone();
            let act = &mut changed.solve.jumble.as_mut().unwrap().steps[i].act;
            match (act, *field) {
                (JumbleAct::On(on), "pre") => on.pre = other.clone(),
                (JumbleAct::On(on), "post") => on.post = other.clone(),
                (JumbleAct::On(on), "word") => on.word = other.clone(),
                (JumbleAct::On(on), _) => on.letters += 1,
                (JumbleAct::Turn(turn), "pre") => turn.pre = other.clone(),
                (JumbleAct::Turn(turn), "post") => turn.post = other.clone(),
                (JumbleAct::Turn(turn), _) => turn.literal = other.clone(),
                (JumbleAct::Off(off), "pre") => off.pre = other.clone(),
                (JumbleAct::Off(off), "post") => off.post = other.clone(),
                (JumbleAct::Off(off), "word") => off.word = other.clone(),
                (JumbleAct::Off(off), "letters") => off.letters += 1,
                (JumbleAct::Off(off), _) => off.certificate = certificate(99),
            }
            refused(&changed, Gate::Moves, code::CHECKPOINT_REPLAY, &format!("steps[{i}].{field}"));
            seen += 1;
        }
    }
    assert_eq!(seen, 2 * 4 + 6 * 3 + 5);

    let mut changed = log.clone();
    changed.solve.jumble.as_mut().unwrap().saved = Some(other.clone());
    refused(&changed, Gate::FinalHash, code::CHECKPOINT_REPLAY, "solve.jumble.saved");
    let mut changed = log.clone();
    changed.saved.state = other;
    refused(&changed, Gate::FinalHash, code::CHECKPOINT_REPLAY, "payload.log.saved.state");
}

fn refused(log: &Log, gate: Gate, code: &str, place: &str) {
    let compiled = compiled(log);
    assert_eq!((compiled.gate(gate), compiled.read_only()), (GateResult::Failed, true), "{place}");
    assert_eq!((compiled.state().is_none(), compiled.poses()), (true, None), "{place}");
    let problem = &compiled.problems()[0];
    assert!(problem.code == code && problem.at.ends_with(place), "{place}: {problem}");
}

/// An exit's certificate can show ν in another way when it is made again. That is no other exit, but an unknown way is.
#[test]
fn how_an_exit_shows_that_it_may_be_is_not_compared() {
    for (source, same) in [("supplied", true), ("identity_labels", true), ("a guess", false)] {
        let mut log = play(true);
        for step in &mut log.solve.jumble.as_mut().unwrap().steps {
            if let JumbleAct::Off(off) = &mut step.act {
                *at(&mut off.certificate, "nu_source") = text(source);
            }
        }
        assert_eq!(compiled(&log).passed(), same, "{source}");
    }
}

/// The places of a value that hold no others, and the lists and objects with something in them.
fn places(value: &Value, path: &str, out: &mut Vec<String>) {
    out.push(path.to_owned());
    let mut below = |step: &str, value: &Value| places(value, &format!("{path}/{step}"), out);
    match value {
        Value::Object(fields) => fields.iter().for_each(|(name, value)| below(name, value)),
        Value::Array(items) => items.iter().enumerate().for_each(|(i, value)| below(&i.to_string(), value)),
        _ => {}
    }
}

/// Another value of the same kind, where there is one, or else of another kind.
fn others(value: &Value) -> Vec<Value> {
    match value {
        Value::Object(fields) => {
            let (mut less, mut more) = (fields.clone(), fields.clone());
            less.pop_last();
            more.insert("zz".to_owned(), Value::Null);
            vec![Value::Object(less), Value::Object(more), Value::Null]
        }
        Value::Array(items) => {
            let less = items[..items.len() - 1].to_vec();
            let more = [items.clone(), items[items.len() - 1..].to_vec()].concat();
            vec![Value::Array(less), Value::Array(more), Value::Null]
        }
        Value::Int(n) => vec![Value::Int(n + 1), Value::Int(-1 - n), text(&n.to_string()), Value::Null],
        Value::String(s) if s.len() == 64 => vec![text(&digest(&["another"])), text(&s.to_uppercase()), text("")],
        Value::String(s) => match s.parse::<u64>() {
            Ok(n) => vec![text(&n.wrapping_add(1).to_string()), Value::Int(1), text(&format!("0{s}")), Value::Null],
            Err(_) => vec![text(&format!("{s}x")), Value::Int(1), Value::Null],
        },
        Value::Null => vec![text("1"), Value::Int(0)],
        _ => vec![Value::Null],
    }
}

/// No place of the extension changes without the check seeing it, but for what a turn only says: who made it, its note, and
/// that it is a scramble and how it was drawn.
#[test]
fn a_change_in_any_place_is_seen() {
    let log = play(false);
    let mut all = Vec::new();
    edited(&log, |record| places(at(extension(record), "value"), "value", &mut all));
    let said = ["origin", "note", "assistance", "generator", "seed", "scramble"];
    let (mut free, mut seen) = (0, 0);
    for path in all {
        let mut values = Vec::new();
        edited(&log, |record| values = others(at(extension(record), &path)));
        for value in values {
            let bytes = edited(&log, |record| *at(extension(record), &path) = value.clone());
            let compiled = compile_with(kernel(), Some(&Toy::new()), &bytes);
            if said.iter().any(|name| path.ends_with(name)) && compiled.log().is_some() {
                free += 1;
                continue;
            }
            assert!(!compiled.passed() && compiled.read_only(), "{path}: {}", value.canonical());
            seen += 1;
        }
    }
    // Each of the three words of the six turns, the generator and the seed of the one scramble, and that it is one.
    assert_eq!(free, 6 * 3 + 2 + 1);
    assert!(seen > 500, "{seen}");
}

// ----- 2: a twist that is not in the menu -----

#[test]
fn a_rotation_that_is_no_item_of_the_menu_binds_no_state() {
    let mut log = play(true);
    log.solve.jumble.as_mut().unwrap().rotations[1] = rotation(10);
    refused(&log, Gate::Moves, NOT_IN_MENU, "solve.jumble.rotations[1]");
}

/// Another item of the same menu is another turn.
#[test]
fn two_rotations_that_change_places_are_another_word() {
    let mut log = play(true);
    log.solve.jumble.as_mut().unwrap().rotations.swap(0, 1);
    refused(&log, Gate::Moves, code::CHECKPOINT_REPLAY, "steps[1].literal");
}

#[test]
fn a_log_of_another_menu_binds_no_state_and_turns_nothing() {
    let log = play(true);
    for change in [0, 1, 2] {
        let mut engine = Toy::new();
        let pinned = match change {
            0 => &mut engine.identity.menu_id,
            1 => &mut engine.identity.menu_order,
            _ => &mut engine.identity.contract_rev,
        };
        *pinned = Some(digest(&["another menu"]));
        let compiled = compile_with(kernel(), Some(&engine), &bytes(&log));
        assert_eq!(compiled.problems()[0].code, code::IDENTITY_MISMATCH);
        assert_eq!(
            (compiled.gate(Gate::ModelMatch), compiled.gate(Gate::Moves)),
            (GateResult::Failed, GateResult::NotRun)
        );
        assert!(compiled.read_only() && engine.asked.get() == 0);
    }
}

// ----- 3: one puzzle for the other -----

#[test]
fn without_the_menu_such_a_log_binds_no_state() {
    for out in [true, false] {
        let compiled = compile(kernel(), &bytes(&play(out)));
        assert_eq!(compiled.problems()[0].code, code::ROW_NOT_BUILT);
        assert_eq!(compiled.gate(Gate::ModelMatch), GateResult::Failed);
        assert!(compiled.read_only() && compiled.log().is_some());
    }
}

/// An exit ends where Jumble is off again, but what led there has no form in 0.4 or in MPUltimate.
#[test]
fn a_line_with_jumble_on_goes_out_to_no_older_program() {
    let compiled = compiled(&play(true));
    passed(&compiled);
    let problem = c600_log::c600::export(kernel(), &compiled, c600_log::c600::Compression::None).unwrap_err();
    assert_eq!((problem.code, problem.gate), (code::PERSISTENCE_FORMAT, Gate::Interchange), "{problem}");
    // At the step before the crossing nothing is in the way.
    let mut play = Play::new();
    let before = play.commit(&[2, 4]);
    play.on();
    play.turn(&[1], None);
    assert!(play.recorder.select(Some(&before), None));
    play.poses = None;
    let compiled = self::compiled(&play.finish());
    passed(&compiled);
    let out = c600_log::c600::export(kernel(), &compiled, c600_log::c600::Compression::None).unwrap();
    assert!(!String::from_utf8(out).unwrap().contains("jumble"));
}

/// The steps are of the same model as the log, and a log's own identity is the standard puzzle's.
#[test]
fn the_two_identities_fit() {
    let mut log = play(true);
    log.solve.jumble.as_mut().unwrap().identity.model_id = digest(&["another model"]);
    assert_eq!(write(&log).unwrap_err().code, code::IDENTITY_MISMATCH);
    let mut log = play(true);
    log.solve.jumble.as_mut().unwrap().identity = kernel().identity();
    assert_eq!(write(&log).unwrap_err().code, code::PERSISTENCE_FORMAT);
    let mut log = play(true);
    log.identity = identity();
    assert_eq!(write(&log).unwrap_err().code, code::IDENTITY_MISMATCH);
}

// ----- 4: a step lost without a word -----

#[test]
fn a_node_and_its_step_do_not_go_apart() {
    let log = play(true);
    let wrong = |what: &str, change: &dyn Fn(&mut Log)| {
        let mut log = log.clone();
        change(&mut log);
        assert_eq!(write(&log).unwrap_err().code, code::PERSISTENCE_FORMAT, "{what}");
    };
    wrong("no extension", &|log| log.solve.jumble = None);
    let count = log.solve.jumble.as_ref().unwrap().steps.len();
    for i in 0..count {
        wrong("a step is missing", &|log| drop(log.solve.jumble.as_mut().unwrap().steps.remove(i)));
        wrong("a node is a word about the solve", &|log| {
            let entry = log.solve.jumble.as_ref().unwrap().steps[i].entry.clone();
            let node = log.moves.iter_mut().find(|node| node.id == entry).unwrap();
            let MoveAction::Workspace(step) = &mut node.action else { panic!("no workspace step") };
            step.what = "workspace".to_owned();
        });
        wrong("a step is of another node", &|log| log.solve.jumble.as_mut().unwrap().steps[i].entry = "2".to_owned());
    }
    wrong("two steps change places", &|log| log.solve.jumble.as_mut().unwrap().steps.swap(1, 2));
    wrong("a rotation that nobody names", &|log| log.solve.jumble.as_mut().unwrap().rotations.push(rotation(7)));
    wrong("a turn names no rotation", &|log| {
        let JumbleAct::Turn(turn) = &mut log.solve.jumble.as_mut().unwrap().steps[1].act else { panic!("no turn") };
        turn.rotations.clear();
    });
    wrong("a turn names a rotation that is not there", &|log| {
        let JumbleAct::Turn(turn) = &mut log.solve.jumble.as_mut().unwrap().steps[1].act else { panic!("no turn") };
        turn.rotations[0] = 99;
    });
    wrong("a scramble has fewer turns than it says", &|log| {
        let JumbleAct::Turn(turn) = &mut log.solve.jumble.as_mut().unwrap().steps[1].act else { panic!("no turn") };
        turn.scramble.as_mut().unwrap().length = 2;
    });
    wrong("the saved step has Jumble off, and the log says poses", &|log| {
        log.solve.jumble.as_mut().unwrap().saved = Some(digest(&["poses"]));
    });

    let mut log = play(false);
    write(&log).unwrap();
    log.solve.jumble.as_mut().unwrap().saved = None;
    let refused = write(&log).unwrap_err();
    assert_eq!((refused.code, &*refused.at), (code::PERSISTENCE_FORMAT, "extensions[0].value.saved"));
}

/// No turn of the standard puzzle while Jumble is on, and none of the jumbled one while it is off; a crossing begins at the
/// last exit on its way, and an exit ends its own crossing.
#[test]
fn each_step_stands_in_its_mode() {
    let mut play = Play::new();
    play.on();
    play.commit(&[2]);
    assert_eq!(write(&play.finish()).unwrap_err().code, code::PERSISTENCE_FORMAT);
    let mut play = Play::new();
    play.on();
    play.on();
    assert_eq!(write(&play.finish()).unwrap_err().code, code::PERSISTENCE_FORMAT);

    let other = |change: &dyn Fn(&mut JumbleAct)| {
        let mut log = self::play(true);
        log.solve.jumble.as_mut().unwrap().steps.iter_mut().for_each(|step| change(&mut step.act));
        assert_eq!(write(&log).unwrap_err().code, code::PERSISTENCE_FORMAT);
    };
    other(&|act| {
        if let JumbleAct::On(on) = act {
            on.from = None
        }
    });
    other(&|act| {
        if let JumbleAct::On(on) = act {
            on.from = Some("1".to_owned())
        }
    });
    other(&|act| {
        if let JumbleAct::Off(off) = act {
            off.on = "3".to_owned()
        }
    });
}

/// Two lines go on from one exit, and the second crossing of each has its poses.
#[test]
fn two_lines_cross_from_one_exit() {
    let mut play = Play::new();
    play.on();
    play.turn(&[1, -1], None);
    let exit = play.off();
    play.commit(&[2]);
    play.on();
    play.turn(&[4], None);
    assert!(play.recorder.select(Some(&exit), None));
    let root = Toy::new().enter(None, &[], kernel().solved().digest()).unwrap();
    let (root, _) = Toy::new().turn(&root, &[1, -1]).unwrap();
    (play.from, play.way) = (Some((exit, root)), Vec::new());
    play.commit(&[6, 8]);
    play.on();
    let log = play.finish();
    let compiled = compiled(&log);
    passed(&compiled);
    assert_eq!(compiled.poses(), log.solve.jumble.as_ref().unwrap().saved.as_deref());
}

/// A part of a turn that was taken back leaves the kept letters in the next crossing's witness.
#[test]
fn a_partial_undo_is_a_part_of_the_way() {
    let mut play = Play::new();
    play.commit(&[2, 4, 6]);
    play.recorder.partial_undo(1, None).unwrap();
    play.way.truncate(1);
    play.on();
    passed(&compiled(&play.finish()));
}

// ----- 5: an older program -----

/// What a build does that does not know the extension. This one knows it, so the name is another.
#[test]
fn an_older_program_refuses_the_whole_log() {
    let log = play(true);
    let bytes = edited(&log, |record| *at(extension(record), "name") = text("solve.later"));
    let problem = read(&bytes).unwrap_err();
    assert_eq!((problem.code, problem.gate), (code::PERSISTENCE_VERSION, Gate::Format), "{problem}");
    let compiled = compile(kernel(), &bytes);
    assert!(compiled.log().is_none() && compiled.read_only());
    // Nobody can make it optional, and so let an older program read the half.
    let bytes = edited(&log, |record| *at(extension(record), "required") = Value::Bool(false));
    assert_eq!(read(&bytes).unwrap_err().code, code::PERSISTENCE_FORMAT);
}

// ----- 6: exact numbers -----

#[test]
fn exact_numbers_stand_as_texts_in_their_wrapper() {
    let log = play(true);
    let mut text = None;
    edited(&log, |record| text = Some(at(extension(record), "value/rotations").canonical()));
    let text = text.unwrap();
    assert!(text.contains(r#"{"q5":["-170141183460469231731687303715884105728","5","4"]}"#), "{text}");
    assert!(text.contains(r#""distance2":{"q5":["7","-3","8"]}"#), "{text}");

    let number = "value/rotations/0/matrix/0/0";
    let q5 = |a: Value, b: &str, d: &str| json::object([("q5", Value::Array(vec![a, self::text(b), self::text(d)]))]);
    let said = |s: &str| self::text(s);
    for wrong in [
        json::object([("f64", said("3ff0000000000000"))]),
        json::object([("q5", Value::Array(vec![said("1"), said("0")]))]),
        Value::Array(vec![Value::Int(1), Value::Int(0), Value::Int(1)]),
        q5(Value::Int(1), "0", "1"),
        q5(said("1.0"), "0", "1"),
        q5(said("1e0"), "0", "1"),
        q5(said("01"), "0", "1"),
        q5(said("-0"), "0", "1"),
        q5(said("+1"), "0", "1"),
        q5(said(""), "0", "1"),
        q5(said("-"), "0", "1"),
        q5(said("1"), "0", "0"),
        q5(said("1"), "0", "-1"),
    ] {
        let bytes = edited(&log, |record| *at(extension(record), number) = wrong.clone());
        let problem = read(&bytes).unwrap_err();
        assert_eq!(problem.code, code::PERSISTENCE_FORMAT, "{}", wrong.canonical());
        assert!(problem.at.ends_with(".rotations[0].matrix[0][0]"), "{problem}");
    }
}

/// A record whose numbers are no integers has no form, so nobody writes it.
#[test]
fn a_float_in_a_rotation_is_not_written() {
    let mut log = play(true);
    let record = &mut log.solve.jumble.as_mut().unwrap().rotations[0];
    *at(record, "matrix/0/0/0") = Value::Number("0.5".to_owned());
    assert_eq!(write(&log).unwrap_err().code, code::PERSISTENCE_FORMAT);
}

/// The largest seed there is: numbers beyond 2^53 stand as texts.
#[test]
fn a_large_seed_stays_exact() {
    let log = read(&bytes(&play(true))).unwrap();
    let steps = log.solve.jumble.unwrap().steps;
    let seeds = steps.iter().filter_map(|step| match &step.act {
        JumbleAct::Turn(turn) => turn.scramble.as_ref().map(|made| made.seed),
        _ => None,
    });
    assert_eq!(seeds.collect::<Vec<_>>(), [u64::MAX]);
}
