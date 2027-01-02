//! A solve that had Jumble on in its log (W13; ADR-D01.80): the log has each crossing, each turn with its exact rotation,
//! each word, each scramble and each exit as the journal has them, and its check, which turns all of it again under the
//! pinned menu, ends in the state or in the poses in which the solve stands.

mod common;
#[path = "../../c600-command/tests/game/mod.rs"]
mod game;

use std::collections::BTreeMap;

use c600_command::{
    CheckedFile, CommandLayer, Direction, Documents, Error, LogFormat, MemoryStore, Reopen, Shell, Status, Table,
    Transaction, TransactionKind, JUMBLE_OFF_ROW, JUMBLE_ON_ROW, JUMBLE_SCRAMBLE_ROW, JUMBLE_WORD_ROW,
    SESSION_DOCUMENT,
};
use c600_editor::notebook::{self, Notebook};
use c600_jumble::twist::Menu;
use c600_kernel::json::{self, Value};
use c600_kernel::ProtectedSet;
use c600_log::jumble::{JumbleAct, JumbleStep, Scrambled};
use c600_log::solve::{Line, Stands};
use c600_log::{notebooks, Log, MoveAction};
use c600_session::disk::MemDisk;
use c600_session::documents::{session_log, DocumentStore, MemFiles};
use c600_session::JournalStore;
use game::{get, number, text, Game, OPEN};

const FILE: &str = "logs/solve.c600log";
const TAKE: &str = "session.branch.take";
const DROP: &str = "session.branch.drop";

/// The host's service with the engine of `layer`, over an empty session of its own.
struct Service {
    files: MemFiles,
    store: DocumentStore,
    /// How many logs held, and of how many the summary knew the turns.
    held: u32,
    counted: u32,
}

fn service(layer: Option<&CommandLayer>) -> Service {
    let files = MemFiles::new();
    let reader = JournalStore::create(Box::new(MemDisk::new())).expect("an empty disk").history_reader();
    let live = "sessions/live.c600log";
    let mut store = DocumentStore::new(game::kernel(), Table::h08(), reader, Box::new(files.clone()), live);
    store.set_jumble_engine(layer.and_then(CommandLayer::jumble_engine));
    Service { files, store, held: 0, counted: 0 }
}

impl Service {
    fn check(&mut self, bytes: &[u8]) -> Value {
        self.files.put(FILE, bytes);
        self.store.check(FILE).unwrap()
    }

    /// The code and the place of the first problem of a file that must not pass.
    fn refused(&mut self, bytes: &[u8]) -> (String, String) {
        let answer = self.check(bytes);
        assert_eq!(get(&answer, "passed"), &Value::Bool(false), "{}", answer.canonical());
        assert_eq!(get(&answer, "state"), &Value::Null);
        assert!(answer.get("poses").is_none());
        let said = |name: &str| get(&answer, &format!("problems.0.{name}")).as_str().unwrap().to_owned();
        (said("code"), said("at"))
    }
}

fn jumble_kind(t: &Transaction) -> bool {
    use TransactionKind::{Crossing, Exit, JumbleMove, JumbleWord};
    matches!(t.kind, Crossing | Exit | JumbleMove | JumbleWord)
}

/// The log of the solve, written, and what a reader has of it.
fn log(f: &Game) -> (Vec<u8>, Log) {
    let history = f.layer.store().clone().history().unwrap();
    let log = session_log(&game::kernel(), &Table::h08().with_drafts(), &history).unwrap();
    let bytes = c600_log::write(&log).unwrap();
    let read = c600_log::read(&bytes).unwrap();
    assert!(read == log, "a reader has the log as it was written");
    (bytes, read)
}

/// The log's id of each action that has an entry of its own in it: each commit, each step with Jumble on and each reset that
/// turned nothing.
fn ids(f: &Game, log: &Log) -> BTreeMap<u64, Option<String>> {
    let reset = |action: &MoveAction| match action {
        MoveAction::Workspace(step) => step.value.get("row").and_then(Value::as_str) == Some("session.reset"),
        _ => false,
    };
    let steps = log.solve.jumble.iter().flat_map(|jumble| &jumble.steps).map(|step| step.entry.as_str());
    let steps: std::collections::BTreeSet<&str> = steps.collect();
    let has = |entry: &&c600_log::MoveEntry| {
        matches!(entry.action, MoveAction::Commit(_)) || steps.contains(&*entry.id) || reset(&entry.action)
    };
    let mut entries = log.moves.iter().filter(has);
    let actions = f.log().into_iter().filter(|t| {
        let plain = matches!(t.kind, TransactionKind::Workspace | TransactionKind::Record) && t.row == "session.reset";
        t.kind == TransactionKind::Commit || jumble_kind(t) || plain
    });
    let mut ids = BTreeMap::from([(0, None)]);
    ids.extend(actions.map(|t| (t.order, Some(entries.next().expect("an entry of the log").id.clone()))));
    assert!(entries.next().is_none());
    ids
}

/// Requires that the log of `f` has its steps with Jumble on as the journal has them, and that its check ends where `f`
/// stands.
fn holds(f: &Game, service: &mut Service) -> Log {
    let (bytes, log) = log(f);
    let ids = ids(f, &log);
    let event = |record: &Value, key: &str| {
        let event = get(record, key).as_str().unwrap();
        ids[&event.strip_prefix('e').unwrap().parse::<u64>().unwrap()].clone()
    };
    let jumbled: Vec<Transaction> = f.log().into_iter().filter(jumble_kind).collect();
    let steps = log.solve.jumble.as_ref().map_or(&[][..], |jumble| &jumble.steps);
    assert_eq!(steps.len(), jumbled.len(), "no step is lost");
    for (t, step) in jumbled.iter().zip(steps) {
        assert_eq!(Some(step.entry.clone()), ids[&t.order]);
        let record = t.crossing.clone().unwrap_or(Value::Null);
        let n = |path: &str| get(&record, path).as_i64().unwrap() as u64;
        let said = |path: &str| get(&record, path).as_str().unwrap().to_owned();
        match &step.act {
            JumbleAct::On(on) => {
                assert_eq!(t.kind, TransactionKind::Crossing);
                assert_eq!((&on.pre, &on.post), (&t.pre, &t.post));
                assert_eq!((on.letters, &on.word), (n("letters"), &said("word")));
                assert_eq!(on.from, record.get("crossing").and_then(|_| event(&record, "crossing")));
            }
            JumbleAct::Turn(turn) => {
                let rotations = &log.solve.jumble.as_ref().unwrap().rotations;
                let all: Vec<Value> = turn.rotations.iter().map(|&at| rotations[at as usize].clone()).collect();
                let journal: Vec<Value> = t.rotation.iter().chain(&t.rotations).cloned().collect();
                assert!(all == journal && !all.is_empty(), "the exact rotations of action {}", t.order);
                assert_eq!((&turn.pre, &turn.post, &turn.literal), (&t.pre, &t.post, &t.literal));
                // A word whose maker the journal does not say is of an unknown one, as a word of the standard puzzle is.
                let unknown = t.commits_word() && t.block.is_none();
                let maker = (turn.origin.as_str(), turn.assistance == "unknown");
                assert_eq!(maker, ("hand", unknown), "{}", turn.assistance);
            }
            JumbleAct::Off(off) => {
                assert_eq!(t.kind, TransactionKind::Exit);
                assert_eq!((&off.pre, &off.post), (&t.pre, &t.post));
                assert_eq!((off.letters, &off.word), (n("journal.letters"), &said("journal.word")));
                assert_eq!(Some(off.on.clone()), event(&record, "episode"));
                assert_eq!(&off.certificate, get(&record, "certificate"));
            }
        }
    }
    let answer = service.check(&bytes);
    assert_eq!(get(&answer, "passed"), &Value::Bool(true), "{}", answer.canonical());
    let on = f.layer.revision().mode == "jumble_on";
    let (state, poses) = (get(&answer, "state").clone(), answer.get("poses").cloned());
    match on {
        true => assert_eq!((state, poses), (Value::Null, Some(text(&f.digest())))),
        false => assert_eq!((state, poses), (text(&f.digest()), None)),
    }
    // The summary, which turns nothing, counts as the record of the solve does, or says that it does not know.
    let (says, record) =
        (service.store.summary(FILE).unwrap(), f.layer.solve_record(f.layer.completion().solve).unwrap());
    let told = |name: &str| get(&says, name).clone();
    assert_eq!(told("unread"), Value::Array(Vec::new()));
    // The record is of the line that stands, and the log of the step at which the solver is.
    let (line, _, stands) = f.place();
    if line != stands {
        return log;
    }
    if told("puzzle") != Value::Null {
        assert_eq!(told("puzzle"), *get(&record, "puzzle"));
    }
    if told("steps") != Value::Null {
        let counted = (get(&record, "commits").clone(), get(&record, "turns").clone());
        assert_eq!((told("steps"), told("turns")), counted, "{}", record.canonical());
        service.counted += 1;
    }
    service.held += 1;
    log
}

/// A crossing, turns, a word, an exit, turns of the standard puzzle behind it and a second crossing, which begins at the exit,
/// with undos and redos over both edges.
#[test]
fn a_log_has_each_step_with_jumble_on_and_opens_where_the_solve_stands() {
    let mut f = Game::new();
    let mut service = service(Some(&f.layer));
    f.turn(&[1, 2]);
    holds(&f, &mut service);
    f.jumble(true);
    holds(&f, &mut service);
    f.twist(1);
    f.twist(12);
    holds(&f, &mut service);
    f.undo();
    f.menu_word(&[2, 3, 2]);
    holds(&f, &mut service);
    f.jumble(false);
    let log = holds(&f, &mut service);
    assert_eq!(log.solve.jumble.as_ref().unwrap().saved, None);
    f.turn(&[5, 6]);
    f.jumble(true);
    f.twist(40);
    let log = holds(&f, &mut service);
    let jumble = log.solve.jumble.as_ref().unwrap();
    let from: Vec<bool> = jumble
        .steps
        .iter()
        .filter_map(|step| match &step.act {
            JumbleAct::On(on) => Some(on.from.is_some()),
            _ => None,
        })
        .collect();
    assert_eq!(from, [false, true], "the second crossing goes on from the exit");
    assert_eq!(jumble.rotations.len(), 5, "a rotation that is turned twice stands once");
    for _ in 0..5 {
        f.undo();
        holds(&f, &mut service);
    }
    for _ in 0..3 {
        f.redo();
        holds(&f, &mut service);
    }
}

/// The summary of a log knows the turns of a solve that went back to a mark which stands at an exit: what stands behind the
/// mark counts with what came after the return.
#[test]
fn a_summary_counts_over_a_return_to_an_exit() {
    let mut f = Game::new();
    let mut service = service(Some(&f.layer));
    f.jumble(true);
    f.twist(1);
    f.jumble(false);
    let revision = f.layer.revision().to_json();
    f.done("session.checkpoint.save", json::object([("name", text("behind")), ("revision", revision)]));
    f.turn(&[5, 6]);
    let mark = json::object([("record", text("checkpoint/behind")), ("version", Value::Int(1))]);
    f.done("session.checkpoint.restore", json::object([("checkpoint", mark), ("confirm", Value::Bool(true))]));
    f.turn(&[7]);
    holds(&f, &mut service);
    assert_eq!(service.counted, 1, "the summary knows them");
    let says = service.store.summary(FILE).unwrap();
    assert_eq!((get(&says, "steps"), get(&says, "turns")), (&Value::Int(2), &Value::Int(2)));
}

fn whole() -> Value {
    json::object([("session", text("solve")), ("confirm", Value::Bool(true))])
}

struct Dice(u64);

impl Dice {
    fn below(&mut self, n: u64) -> u64 {
        self.0 = self.0.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 33) % n
    }

    fn of(&mut self, items: &[u64]) -> u64 {
        items[self.below(items.len() as u64) as usize]
    }
}

/// Requires that the log says of each line of the solve that stands what the program shows: which ones are hidden or were
/// opened by the solver alone.
fn same_lines(f: &Game, log: &Log) {
    let (page, ids) = (f.page(), ids(f, log));
    assert_eq!(get(&page, "next"), &Value::Null, "one page has them all");
    let n = |value: &Value, name: &str| get(value, name).as_i64().unwrap() as u64;
    let opened: Vec<u64> = f.log().iter().filter(|t| t.row == OPEN).map(|t| t.order).collect();
    let mut at = 0;
    for line in get(&page, "lines").as_array().unwrap() {
        let (number, dropped) = (n(line, "line"), get(line, "dropped") == &Value::Bool(true));
        if opened.contains(&number) {
            continue;
        }
        let said: Vec<&Line> = log.solve.lines.iter().filter(|line| line.line == ids[&number]).collect();
        assert_eq!(said.iter().any(|line| line.dropped), dropped, "line {number}: {:?}", log.solve.lines);
        at += 1;
    }
    assert!(at > 0);
    let (solve, stands) = (n(&get(&page, "lines").as_array().unwrap()[0], "line"), n(&page, "stands"));
    let said = log.solve.stands.iter().find(|said| said.solve == ids.get(&solve).cloned().flatten());
    if let (Some(Stands { line, .. }), false) = (said, opened.contains(&stands)) {
        assert_eq!(line, &ids[&stands], "the line that stands");
    }
}

/// Any act in any order: after every few of them the log opens where the solve stands, and it has the lines that the program
/// shows.
#[test]
fn after_any_acts_the_log_opens_where_the_solve_stands() {
    let mut met = BTreeMap::<&str, u32>::new();
    let (mut held, mut counted) = (0, 0);
    for seed in 1..=6 {
        let (mut dice, mut f) = (Dice(seed), Game::new());
        let mut service = service(Some(&f.layer));
        for act in 0..90 {
            let on = f.layer.revision().mode == "jumble_on";
            let (clock, place) = (f.layer.position().order, f.place());
            let step = dice.below(clock + 1);
            let lines = f.page();
            let lines: Vec<u64> = get(&lines, "lines")
                .as_array()
                .unwrap()
                .iter()
                .map(|line| get(line, "line").as_i64().unwrap() as u64)
                .collect();
            let line = dice.of(&lines);
            let done = |receipt: c600_command::Receipt| game::landed(&receipt);
            let revision = json::object([("revision", f.layer.revision().to_json())]);
            let (name, landed) = match dice.below(100) {
                0..=27 if on => match dice.below(3) {
                    // The items 1 to 11 are turns that the standard puzzle has too, so that an exit is near.
                    0 => (["word", "turn with Jumble on"][0], {
                        f.menu_word(&[1 + dice.below(11), 1 + dice.below(11)]);
                        true
                    }),
                    1 => ("jumbling turn", {
                        f.twist(12 + dice.below(40));
                        true
                    }),
                    _ => ("turn with Jumble on", {
                        f.twist(1 + dice.below(11));
                        true
                    }),
                },
                0..=27 => ("turn", {
                    f.turn(&[1 + dice.below(600) as i64, 1 + dice.below(600) as i64]);
                    true
                }),
                28..=49 => ("undo", f.layer.undo_hint(Direction::Undo).is_some() && done(f.step(Direction::Undo))),
                50..=57 => ("redo", f.layer.undo_hint(Direction::Redo).is_some() && done(f.step(Direction::Redo))),
                58..=61 => {
                    let args = json::object([("entry", number(place.1)), ("move", number(dice.below(3)))]);
                    ("part", done(f.press(c600_command::PARTIAL_UNDO_ROW, args)))
                }
                62..=65 => ("open", done(f.press(OPEN, json::object([("at", number(step))])))),
                66..=71 => ("go", done(f.press(game::SELECT, game::to(step)))),
                72..=74 => ("take", done(f.press(TAKE, json::object([("line", number(line))])))),
                75..=80 => {
                    ("drop", done(f.press(DROP, json::object([("line", number(line)), ("on", Value::Bool(true))]))))
                }
                81..=95 if on => ("off", done(f.press(c600_command::JUMBLE_OFF_ROW, revision))),
                81..=95 => ("on", done(f.press(c600_command::JUMBLE_ON_ROW, revision))),
                96..=97 => ("reset", done(f.press("session.reset", whole()))),
                _ => (
                    "scramble",
                    !on && {
                        f.press(
                            "session.scramble",
                            json::object([
                                ("seed", Value::Int(act)),
                                ("length", Value::Int(3)),
                                ("phase", text("Core")),
                            ]),
                        );
                        true
                    },
                ),
            };
            *met.entry(name).or_default() += u32::from(landed);
            if act % 9 == 8 {
                let log = holds(&f, &mut service);
                same_lines(&f, &log);
            }
        }
        (held, counted) = (held + service.held, counted + service.counted);
    }
    assert!(counted > 10 && 2 * counted > held, "the summary knew the turns of {counted} of {held} logs");
    let all = [
        "word",
        "jumbling turn",
        "turn with Jumble on",
        "turn",
        "undo",
        "redo",
        "part",
        "open",
        "go",
        "take",
        "drop",
        "off",
        "on",
        "reset",
    ];
    for name in all {
        assert!(met.get(name).is_some_and(|times| *times >= 3), "{name}: {met:?}");
    }
}

/// A stretch may begin and end at a crossing, a turn with Jumble on and an exit, as at any other step of the solver's.
#[test]
fn a_stretch_over_turns_with_jumble_on_stands_in_the_log() {
    let mut f = Game::new();
    let mut service = service(Some(&f.layer));
    let first = f.turn(&[1, 2]);
    let on = f.jumble(true);
    let (one, two) = (f.twist(1), f.menu_word(&[2, 3]));
    f.undo();
    f.undo();
    let off = f.jumble(false);
    let mark = |f: &mut Game, (name, line, first, last): (&str, u64, u64, u64)| {
        let args = [("line", number(line)), ("name", text(name)), ("first", number(first)), ("last", number(last))];
        f.press("recording.stretch.set", json::object(args))
    };
    // The exit stands on a line of its own, beside the turns.
    let all = [
        ("over the crossing", 0, first, two),
        ("the turns", 0, one, two),
        ("one turn", 0, one, one),
        ("from the crossing", 0, on, two),
        ("from the crossing to the exit", off, on, off),
        ("the exit", off, off, off),
    ];
    for stretch in all {
        assert!(game::landed(&mark(&mut f, stretch)), "{}", stretch.0);
    }
    let log = holds(&f, &mut service);
    let ids = ids(&f, &log);
    let of = |order: u64| ids[&order].clone().unwrap();
    let stand: Vec<_> = log.solve.stretches.iter().map(|one| (one.first.clone(), one.last.clone())).collect();
    assert_eq!(stand, all.map(|(_, _, first, last)| (of(first), of(last))));
}

fn steps(log: &Log) -> &[JumbleStep] {
    &log.solve.jumble.as_ref().unwrap().steps
}

/// A solve with the scramble of the jumbled puzzle: 10,000 turns of the standard puzzle and so many of the menu.
fn scrambled(seed: i64, length: i64) -> Game {
    let (kernel, table, start) = (game::kernel(), Table::h08().with_drafts(), game::kernel().solved());
    let (store, none) = (MemoryStore::default(), ProtectedSet::none());
    let mut layer = CommandLayer::new(kernel, table, game::secret(), store, "solve", start, none);
    layer.pin_menu(game::ctx(), game::menu()).unwrap();
    let mut f = Game::over(layer);
    f.jumble(true);
    stage(&mut f, seed, length);
    f
}

fn stage(f: &mut Game, seed: i64, length: i64) {
    let args = json::object([("seed", Value::Int(seed)), ("length", Value::Int(length))]);
    let staged = f.press(JUMBLE_SCRAMBLE_ROW, args);
    assert!(matches!(staged.status, Status::Running(_)), "{:?}", staged.status);
    f.layer.run_jobs();
    let ended = f.layer.outcome(&staged.command, &staged.request).unwrap();
    assert!(game::landed(&ended), "{:?}", ended.status);
}

/// Commits the scramble that stands in its record.
fn commit_scramble(f: &mut Game) -> u64 {
    f.preview(json::object([("draft", c600_command::jumble_scramble_draft())]));
    let args = f.layer.word_preview().expect("a word's preview").commit_args();
    f.done(JUMBLE_WORD_ROW, args)
}

/// The scramble of a jumbled solve stands in the log with its rule, its seed and every exact turn, begins a solve there as it
/// does in the program, and a scramble that was never committed is no turn of anybody.
#[test]
fn a_jumbled_scramble_has_its_rule_its_seed_and_its_turns() {
    let mut f = scrambled(11, 5);
    let mut service = service(Some(&f.layer));
    assert!(steps(&holds(&f, &mut service)).iter().all(|step| matches!(step.act, JumbleAct::On(_))));
    let scramble = commit_scramble(&mut f);
    f.twist(12);
    let other = f.twist(1);
    f.undo();
    let log = holds(&f, &mut service);
    let JumbleAct::Turn(turn) = &steps(&log)[1].act else { panic!("no turn") };
    let made =
        Scrambled { generator: "c600-jumble-scramble-10000-1".into(), lattice_length: 10_000, length: 5, seed: 11 };
    assert_eq!((turn.scramble.as_ref(), turn.rotations.len()), (Some(&made), 10_005));
    assert!(steps(&log)[2..].iter().all(|step| matches!(&step.act, JumbleAct::Turn(turn) if turn.scramble.is_none())));
    // The solve begins at the scramble: what the solver says of its lines is said in that solve.
    let line = f.twist(13);
    f.done(TAKE, json::object([("line", number(scramble))]));
    f.go(other);
    f.done(DROP, json::object([("line", number(line)), ("on", Value::Bool(true))]));
    let log = holds(&f, &mut service);
    let id = |order| ids(&f, &log)[&order].clone();
    assert_eq!(log.solve.lines, [Line { line: id(line), name: None, dropped: true, opened: None }]);
    assert_eq!(log.solve.stands, [Stands { solve: id(scramble), line: id(scramble) }]);
}

/// Every value of a record that a file could have changed: each text, number and truth value, with another one in its place.
fn changes(value: &Value) -> Vec<(String, Value)> {
    fn at(value: &Value, path: &str, put: &dyn Fn(Value) -> Value, all: &mut Vec<(String, Value)>) {
        match value {
            Value::Array(items) => {
                for (i, item) in items.iter().enumerate() {
                    let put = |new| {
                        let mut items = items.clone();
                        items[i] = new;
                        put(Value::Array(items))
                    };
                    at(item, &format!("{path}[{i}]"), &put, all);
                }
            }
            Value::Object(fields) => {
                for (name, field) in fields {
                    let put = |new| {
                        let mut fields = fields.clone();
                        fields.insert(name.clone(), new);
                        put(Value::Object(fields))
                    };
                    at(field, &format!("{path}.{name}"), &put, all);
                }
            }
            Value::Int(n) => all.extend(
                [n + 1, n - 1, -n].iter().filter(|new| *new != n).map(|new| (path.to_owned(), put(Value::Int(*new)))),
            ),
            Value::String(old) => all.push((path.to_owned(), put(text(&format!("{old}0"))))),
            Value::Bool(old) => all.push((path.to_owned(), put(Value::Bool(!old)))),
            Value::Null => all.push((path.to_owned(), put(Value::Int(0)))),
            Value::Number(_) => panic!("{path} is no exact number"),
        }
    }
    let mut all = Vec::new();
    at(value, "", &|new| new, &mut all);
    all
}

/// A rotation record of which anything at all was changed is no turn of the pinned menu: the log does not open, and no other
/// turn is taken for it.
#[test]
fn a_changed_rotation_opens_no_log() {
    let mut f = Game::new();
    let mut service = service(Some(&f.layer));
    f.jumble(true);
    f.twist(12);
    f.menu_word(&[20, 3]);
    let log = holds(&f, &mut service);
    let mut codes = BTreeMap::<String, u32>::new();
    for record in 0..3 {
        let rotation = &log.solve.jumble.as_ref().unwrap().rotations[record];
        for (path, changed) in changes(rotation) {
            let mut log = log.clone();
            log.solve.jumble.as_mut().unwrap().rotations[record] = changed;
            let code = match c600_log::write(&log) {
                Err(problem) => problem.code.to_owned(),
                Ok(bytes) => {
                    let (code, at) = service.refused(&bytes);
                    assert_eq!(at, format!("extensions.solve.jumble.rotations[{record}]"), "{path}");
                    code
                }
            };
            *codes.entry(code).or_default() += 1;
        }
    }
    println!("{codes:?}");
    // One turn of the menu in place of another, each exact and whole.
    let mut other = log.clone();
    let jumble = other.solve.jumble.as_mut().unwrap();
    jumble.rotations.swap(0, 1);
    let (code, at) = service.refused(&c600_log::write(&other).unwrap());
    assert_eq!((&*code, &*at), ("PS3:input.checkpoint_replay", "extensions.solve.jumble.steps[1].literal"));
}

/// The log of a solve that stands with Jumble on, and of one that left it.
fn two_logs() -> (Game, [Vec<u8>; 2]) {
    let mut f = Game::new();
    f.turn(&[1, 2]);
    f.jumble(true);
    f.twist(1);
    let on = log(&f).0;
    f.jumble(false);
    f.turn(&[3]);
    let off = log(&f).0;
    (f, [on, off])
}

/// The menu is pinned by its digests, as the journal pins it: under another menu, or under none, no such log opens.
#[test]
fn a_log_opens_under_its_own_menu_alone() {
    let (f, logs) = two_logs();
    let fixture = std::fs::read(game::repository().join("research/jumbling/fixtures/wj-I_b.json")).unwrap();
    let record = json::parse(&fixture).unwrap().get("menu").unwrap().clone();
    let (kernel, start) = (game::kernel(), game::kernel().solved());
    let store = MemoryStore::default();
    let mut other =
        CommandLayer::new(kernel, Table::h08(), game::secret(), store, "other", start, ProtectedSet::none());
    other.pin_menu(game::ctx(), Menu::from_record(&game::ctx(), &record).unwrap()).unwrap();
    for bytes in &logs {
        assert_eq!(get(&service(Some(&f.layer)).check(bytes), "passed"), &Value::Bool(true));
        let (code, _) = service(Some(&other)).refused(bytes);
        assert_eq!(code, c600_kernel::codes::IDENTITY_MISMATCH);
        let (code, _) = service(None).refused(bytes);
        assert_eq!(code, c600_command::code::ROW_NOT_BUILT);
    }
}

/// An import is one commit of the standard puzzle's turns, so it cannot take over a way through Jumble: the check says so
/// beside what it found, and the import is refused with the same words. So it promises nothing of the notebooks that the
/// log carries. A way of the same log that does not lead there is taken over, and they with it.
#[test]
fn an_import_takes_over_no_way_through_jumble() {
    let (mut f, logs) = two_logs();
    let mut service = service(Some(&f.layer));
    let mut plan = |bytes: &[u8]| {
        let answer = service.check(bytes);
        assert_eq!(get(&answer, "passed"), &Value::Bool(true), "{}", answer.canonical());
        let checked = CheckedFile { file: FILE.into(), sha256: c600_digest::sha256_hex(bytes) };
        (answer, service.store.import_plan(&checked))
    };
    let with_a_notebook = |bytes: &[u8]| {
        let mut log = c600_log::read(bytes).unwrap();
        let book = notebook::write(&Notebook::new("Rings").unwrap());
        let put = notebooks::put(&mut log, &[("a.6nb", &book)], &mut |_, _| unreachable!("it has no picture"));
        assert_eq!(put.unwrap().notebooks, 1);
        c600_log::write(&log).unwrap()
    };
    for bytes in &logs.map(|bytes| with_a_notebook(&bytes)) {
        let (answer, refused) = plan(bytes);
        assert_eq!((answer.get("notebooks"), answer.get("message")), (None, None));
        let refused: Error = refused.unwrap_err();
        assert_eq!(refused.code, "KN4:input.branch_path_unproved");
        assert!(refused.detail.contains("leads through Jumble") && refused.detail.contains("backup"));
        assert_eq!(get(&answer, "no_import.code"), &text(refused.code));
        assert_eq!(get(&answer, "no_import.message"), &text(&refused.detail));
    }
    for _ in 0..4 {
        f.undo();
    }
    let (answer, taken) = plan(&with_a_notebook(&log(&f).0));
    assert!(answer.get("no_import").is_none());
    assert_eq!(get(&answer, "notebooks"), &number(1));
    assert_eq!(taken.unwrap().state, f.digest());
}

/// The solve itself is saved, exported and checked as any other, with Jumble on and after it. No form of another program has a
/// word for Jumble, and none leaves such a step out without saying so: the export is refused, and no file is written.
#[test]
fn a_session_that_had_jumble_on_is_saved_as_any_other() {
    const LIVE: &str = "sessions/live.c600log";
    let store = JournalStore::create(Box::new(MemDisk::new())).expect("an empty disk");
    let (files, reader) = (MemFiles::new(), store.history_reader());
    let (kernel, secret) = (game::kernel(), game::secret());
    let (start, none) = (kernel.solved(), ProtectedSet::none());
    let mut layer = CommandLayer::new(kernel.clone(), Table::h08(), secret.clone(), store, "solve", start, none);
    layer.pin_menu(game::ctx(), game::menu()).unwrap();
    let mut shell = Shell::new(secret, "shell");
    let mut docs = DocumentStore::new(kernel, Table::h08(), reader, Box::new(files.clone()), LIVE);
    docs.set_jumble_engine(layer.jumble_engine());
    for row in [JUMBLE_ON_ROW, JUMBLE_OFF_ROW] {
        let revision = json::object([("revision", layer.revision().to_json())]);
        assert!(game::landed(&shell.invoke(&mut layer, row, revision).unwrap()), "{row}");
        let stands = match row {
            JUMBLE_ON_ROW => ("poses", "state"),
            _ => ("state", "poses"),
        };
        let here = text(&layer.revision().digest);
        let answer = docs.compile(SESSION_DOCUMENT).unwrap();
        assert_eq!(get(&answer, "bound"), &Value::Bool(true), "{}", answer.canonical());
        assert_eq!(get(&answer, stands.0), &here);
        assert!(matches!(answer.get(stands.1), None | Some(Value::Null)));
        let saved = docs.save(SESSION_DOCUMENT).unwrap();
        assert_eq!((get(&saved, "file"), get(&saved, "dirty")), (&text(LIVE), &Value::Bool(false)));
        let exited = docs.exit().unwrap();
        assert_eq!((get(&exited, "file"), get(&exited, "unwritten")), (&text(LIVE), &Value::Null));
        assert!(exited.get("no_log").is_none());
        docs.export(LogFormat::Log, FILE).unwrap();
        for file in [FILE, LIVE] {
            assert_eq!(get(&docs.check(file).unwrap(), stands.0), &here, "{file} after {row}");
        }
        let other = "logs/solve.c600.json";
        let refused = docs.export(LogFormat::C600, other).unwrap_err();
        assert_eq!(refused.code, c600_log::code::PERSISTENCE_FORMAT);
        assert!(refused.detail.contains("Jumble"), "{}", refused.detail);
        assert!(files.get(other).is_none());
    }
}

/// A log that no reader would take keeps nobody in the program: the journal keeps the solve, and the exit says that there is
/// no log and why. A host whose sessions have no lasting journal refuses the exit as before.
#[test]
fn a_log_that_is_too_large_keeps_nobody_from_leaving() {
    for lasting in [false, true] {
        let store = JournalStore::create(Box::new(MemDisk::new())).expect("an empty disk");
        let (files, reader) = (MemFiles::new(), store.history_reader());
        let (kernel, live, none) = (game::kernel(), "sessions/live.c600log", ProtectedSet::none());
        let (start, table) = (kernel.solved(), Table::h08());
        let _layer = CommandLayer::new(kernel.clone(), table, game::secret(), store, "solve", start, none);
        let mut docs = DocumentStore::new(kernel, Table::h08(), reader, Box::new(files.clone()), live);
        if lasting {
            docs.exit_by_journal();
        }
        docs.set_preferences(Some(text(&"x".repeat(c600_log::wire::RECORD_DECODED)).canonical()));
        let exited = docs.exit();
        assert!(files.get(live).is_none());
        if !lasting {
            assert_eq!(exited.unwrap_err().code, c600_log::code::PERSISTENCE_SIZE);
            continue;
        }
        let exited = exited.unwrap();
        assert_eq!((get(&exited, "file"), get(&exited, "unwritten")), (&Value::Null, &Value::Null));
        assert_eq!(get(&exited, "no_log.code"), &text(c600_log::code::PERSISTENCE_SIZE));
        assert_eq!(get(&exited, "no_log.file"), &Value::Null);
    }
}

/// The size and the time of a log with a whole scramble of the jumbled puzzle, of the usual length and of the longest.
#[test]
#[ignore = "a measurement, for a release build"]
fn measure_a_log_with_a_whole_scramble() {
    for length in [1_000, 2_000, 4_000, 10_000] {
        let begun = std::time::Instant::now();
        let mut f = scrambled(7, length);
        let (staged, begun) = (begun.elapsed(), std::time::Instant::now());
        commit_scramble(&mut f);
        let (pressed, begun) = (begun.elapsed(), std::time::Instant::now());
        let mut service = service(Some(&f.layer));
        let (bytes, _) = log(&f);
        let (written, begun) = (begun.elapsed(), std::time::Instant::now());
        println!(
            "{length}: {} bytes, drawn in {staged:?}, pressed in {pressed:?}, written in {written:?}",
            bytes.len()
        );
        let answer = service.check(&bytes);
        println!("{length}: checked in {:?}", begun.elapsed());
        assert_eq!(get(&answer, "passed"), &Value::Bool(true));
    }
}
