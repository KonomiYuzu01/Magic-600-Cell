//! The lines of a solve in its log (ADR-D01.80): a hidden line, a line that the solver opened by itself and the line that
//! they chose to stand are there as the running program has them, whatever the solver did before. A dropped line is never
//! missing from a log, and no log shows one as hidden that the program shows.

mod common;
#[path = "../../c600-command/tests/game/mod.rs"]
mod game;

use std::collections::BTreeMap;

use c600_command::{Direction, Reopen, Table, TransactionKind};
use c600_kernel::json::{self, Value};
use c600_log::solve::{Line, Stands, Stretch};
use c600_log::{Log, MoveAction};
use c600_session::documents::session_log;
use game::{get, number, text, Game, OPEN};

const TAKE: &str = "session.branch.take";
const DROP: &str = "session.branch.drop";

fn whole() -> Value {
    json::object([("session", text("solve")), ("confirm", Value::Bool(true))])
}

fn of(line: u64) -> Value {
    json::object([("line", number(line))])
}

fn on(line: u64, on: bool) -> Value {
    json::object([("line", number(line)), ("on", Value::Bool(on))])
}

fn log(f: &Game) -> Log {
    let history = f.layer.store().clone().history().unwrap();
    let log = session_log(&game::kernel(), &Table::h08(), &history).unwrap();
    let read = c600_log::read(&c600_log::write(&log).unwrap()).unwrap();
    assert_eq!(read.solve, log.solve);
    assert_eq!(log.saved.state, f.digest());
    read
}

/// The log's id of each commit, by its action, and of each record that began a solve without a turn.
fn ids(f: &Game, log: &Log) -> BTreeMap<u64, Option<String>> {
    let mut commits = log.moves.iter().filter(|entry| matches!(entry.action, MoveAction::Commit(_)));
    let mut others = log.moves.iter().filter(|entry| match &entry.action {
        MoveAction::Workspace(step) => step.value.get("row").and_then(Value::as_str) == Some("session.reset"),
        _ => false,
    });
    let mut ids = BTreeMap::from([(0, None)]);
    for t in f.log() {
        let entry = match t.kind {
            TransactionKind::Commit => commits.next(),
            TransactionKind::Workspace | TransactionKind::Record if t.row == "session.reset" => others.next(),
            _ => continue,
        };
        ids.insert(t.order, Some(entry.expect("an entry of the log").id.clone()));
    }
    assert!(commits.next().is_none() && others.next().is_none());
    ids
}

/// What the program shows of the solve that stands: each line with whether it is hidden, and the one that stands.
#[derive(Clone, Debug, PartialEq)]
struct Shown {
    lines: BTreeMap<u64, bool>,
    stands: u64,
}

fn shown(f: &Game) -> (u64, Shown) {
    let page = f.page();
    assert_eq!(get(&page, "next"), &Value::Null, "one page has them all");
    let n = |value: &Value, name: &str| get(value, name).as_i64().unwrap() as u64;
    let lines = get(&page, "lines").as_array().unwrap();
    let of = |line: &Value| (n(line, "line"), get(line, "dropped") == &Value::Bool(true));
    let lines: BTreeMap<u64, bool> = lines.iter().map(of).collect();
    // A solve has the number of its first line.
    (*lines.keys().next().unwrap(), Shown { lines, stands: n(&page, "stands") })
}

/// The state at the cursor after the first `entries` entries of the log.
fn state(log: &Log, entries: u64) -> String {
    let mut states = BTreeMap::from([(None, game::kernel().solved().digest().to_owned())]);
    let mut cursor = None;
    for entry in &log.moves[..entries as usize] {
        cursor = match &entry.action {
            MoveAction::Cursor(cursor) => cursor.to.as_deref(),
            action => {
                let above = states[&action.parent().unwrap()].clone();
                let state = if let MoveAction::Commit(commit) = action { commit.post.clone() } else { above };
                states.insert(Some(&*entry.id), state);
                Some(&*entry.id)
            }
        };
    }
    states[&cursor].clone()
}

/// Requires that the log of `f` has just what `solves` say of each solve. `turned` has the line that would stand in each
/// solve if the solver had taken none.
fn compare(f: &Game, solves: &BTreeMap<u64, Shown>, turned: &BTreeMap<u64, u64>) {
    let (log, opened) = (log(f), opened(f));
    let ids = ids(f, &log);
    let mut own = BTreeMap::new();
    let mut expected = Vec::new();
    let mut lines = log.solve.lines.iter();
    // An undo leads back to an older solve, so its lines can have higher numbers than those of a newer one.
    let every: BTreeMap<&u64, &bool> = solves.values().flat_map(|shown| &shown.lines).collect();
    for (number, dropped) in every.into_iter().filter(|(number, dropped)| **dropped || opened.contains_key(number)) {
        let line = lines.next().unwrap_or_else(|| panic!("line {number} is missing: {:?}", log.solve.lines));
        let (id, entries) = match opened.get(number) {
            // A line of its own has an id of its own, and begins where the cursor was then.
            Some(begins) => {
                assert!(line.line.is_some() && log.moves.iter().all(|entry| Some(&entry.id) != line.line.as_ref()));
                let entries = line.opened.expect("how many entries stood when it was opened");
                assert_eq!(state(&log, entries), *begins, "the state in which line {number} begins");
                (line.line.clone(), Some(entries))
            }
            None => (ids[number].clone(), None),
        };
        own.insert(*number, id.clone());
        expected.push(Line { line: id, name: None, dropped: *dropped, opened: entries });
    }
    assert_eq!(log.solve.lines, expected);
    let id = |line: &u64| own.get(line).or_else(|| ids.get(line)).unwrap_or_else(|| panic!("line {line}")).clone();
    let taken = solves.iter().filter(|(solve, shown)| turned[solve] != shown.stands);
    let stands: Vec<_> = taken.map(|(solve, shown)| Stands { solve: id(solve), line: id(&shown.stands) }).collect();
    assert_eq!(log.solve.stands, stands);
}

/// The lines that the solver opened by themselves, with the state in which each begins.
fn opened(f: &Game) -> BTreeMap<u64, String> {
    f.log().into_iter().filter(|t| t.row == OPEN).map(|t| (t.order, t.post)).collect()
}

fn save(f: &mut Game, name: &str) {
    let revision = f.layer.revision().to_json();
    f.done("session.checkpoint.save", json::object([("name", text(name)), ("revision", revision)]));
}

fn mark(name: &str) -> Value {
    let record = text(&format!("checkpoint/{name}"));
    let mark = json::object([("record", record), ("version", number(1))]);
    json::object([("checkpoint", mark), ("confirm", Value::Bool(true))])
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

/// Every act that can change a line, in any order, over several solves. After each ten the log has the lines of all the
/// solves as the program showed them when it stood in each.
#[test]
fn a_log_has_the_lines_as_the_program_shows_them() {
    let mut met = BTreeMap::<&str, u32>::new();
    for seed in 1..=6 {
        let (mut dice, mut f) = (Dice(seed), Game::new());
        let (mut solves, mut turned) = (BTreeMap::new(), BTreeMap::from([(0, 0)]));
        // The line on which each act was pressed, and the entry that a partial undo went back in.
        let (mut pressed, mut parts) = (BTreeMap::new(), BTreeMap::new());
        let mut before = shown(&f);
        solves.insert(before.0, before.1.clone());
        for act in 0..140 {
            let clock = f.layer.position().order;
            let (solve, now) = before.clone();
            let place = f.place();
            let mut line_before = place.0;
            let lines: Vec<u64> = now.lines.keys().copied().collect();
            let (line, step) = (dice.of(&lines), dice.below(clock + 1));
            let done = |receipt: c600_command::Receipt| game::landed(&receipt);
            let (name, landed) = match dice.below(100) {
                0..=29 => {
                    f.turn(&[1 + dice.below(600) as i64, 1 + dice.below(600) as i64]);
                    ("turn", true)
                }
                30..=49 => ("undo", f.layer.undo_hint(Direction::Undo).is_some() && done(f.step(Direction::Undo))),
                50..=57 => ("redo", f.layer.undo_hint(Direction::Redo).is_some() && done(f.step(Direction::Redo))),
                58..=63 => {
                    let args = json::object([("entry", number(place.1)), ("move", number(dice.below(3)))]);
                    let landed = done(f.press(c600_command::PARTIAL_UNDO_ROW, args));
                    if landed {
                        let of = *parts.get(&place.1).unwrap_or(&place.1);
                        parts.insert(f.layer.position().order, of);
                        // One that takes a scramble back leads to where that solve began.
                        line_before = if shown(&f).0 == solve { place.0 } else { pressed[&of] };
                    }
                    ("part", landed)
                }
                64..=70 => ("open", done(f.press(OPEN, json::object([("at", number(step))])))),
                71..=77 => ("go", done(f.press(game::SELECT, game::to(step)))),
                78..=82 => ("take", done(f.press(TAKE, of(line)))),
                83..=92 => ("drop", done(f.press(DROP, on(line, !now.lines[&line])))),
                93..=94 => {
                    // The one before it stands in the draft until the solver takes it out.
                    let none = json::object([("recipe", Value::Array(Vec::new()))]);
                    f.press("operation.phase.edit", json::object([("phase", text("Core")), ("word", none)]));
                    f.scramble();
                    ("scramble", true)
                }
                95..=97 => ("reset", done(f.press("session.reset", whole()))),
                _ => {
                    let name = format!("mark {act}");
                    save(&mut f, &name);
                    f.turn(&[7]);
                    ("return", done(f.press("session.checkpoint.restore", mark(&name))))
                }
            };
            *met.entry(name).or_default() += u32::from(landed);
            pressed.insert(f.layer.position().order, line_before);
            // What the program shows now, and the line that the turns alone would have made stand.
            before = shown(&f);
            let (now_in, shown) = &before;
            let newest = *shown.lines.keys().next_back().unwrap();
            if newest > clock && !opened(&f).contains_key(&newest) {
                let of = turned.entry(*now_in).or_insert(newest);
                if *of == line_before {
                    *of = newest;
                }
            }
            solves.insert(*now_in, shown.clone());
            if act % 10 == 9 {
                compare(&f, &solves, &turned);
            }
        }
    }
    for name in ["turn", "undo", "redo", "part", "open", "go", "take", "drop", "scramble", "reset", "return"] {
        assert!(met.get(name).is_some_and(|times| *times >= 3), "{name}: {met:?}");
    }
}

/// A stretch stands in the log from the first step that it plays: where the solver took part of that step back, from the
/// partial undo that stands for it. One on a line that the solver opened by itself names that line, and a reader takes all
/// of them as they were written.
#[test]
fn a_stretch_begins_in_the_log_at_the_first_step_that_it_plays() {
    let mut f = Game::new();
    let one = f.turn(&[1, 2, 3]);
    let two = f.turn(&[4, 5, 6]);
    let part = f.part(two, 1);
    let three = f.turn(&[7]);
    let line = f.open_at(one);
    let four = f.turn(&[8]);
    let set = |line: u64, name: &str, first: u64, last: u64| {
        json::object([("line", number(line)), ("name", text(name)), ("first", number(first)), ("last", number(last))])
    };
    let stretches = [(0, two, three, part), (0, one, three, one), (line, one, four, one), (line, four, four, four)];
    for (n, (line, first, last, _)) in stretches.iter().enumerate() {
        f.done("recording.stretch.set", set(*line, &format!("stretch {n}"), *first, *last));
    }
    let log = log(&f);
    let ids = ids(&f, &log);
    let [opened] = &log.solve.lines[..] else { panic!("{:?}", log.solve.lines) };
    let of = |order: &u64| ids[order].clone().unwrap();
    let expected = stretches.map(|(on, _, last, first)| Stretch {
        name: None,
        line: if on == line { opened.line.clone() } else { None },
        first: of(&first),
        last: of(&last),
    });
    assert_eq!(log.solve.stretches, expected);
}

/// A redo brings back the solve that a scramble began, and what the solver says of a line there is said in that solve.
#[test]
fn a_solve_that_a_redo_brings_back_has_its_own_line_that_stands() {
    let mut f = Game::new();
    f.turn(&[1]);
    let scramble = f.scramble();
    f.turn(&[2]);
    f.undo();
    let other = f.turn(&[3]);
    f.undo();
    f.undo();
    f.redo();
    let third = f.turn(&[4]);
    // The redo led back to the line that stood, so the turn went on from it.
    assert_eq!(shown(&f).1.stands, third);
    f.done(TAKE, of(other));
    let lines = [scramble, other, third].map(|line| (line, false)).into();
    assert_eq!(shown(&f), (scramble, Shown { lines, stands: other }));
    let log = log(&f);
    let id = |order| ids(&f, &log)[&order].clone();
    assert_eq!(log.solve.stands, [Stands { solve: id(scramble), line: id(other) }]);
}

/// Two solves can have a mark in one state. A return goes to the one of its own solve.
#[test]
fn a_return_goes_to_the_mark_of_its_own_solve() {
    let mut f = Game::new();
    save(&mut f, "first");
    f.done("session.reset", whole());
    save(&mut f, "second");
    f.undo();
    f.turn(&[1]);
    f.done("session.checkpoint.restore", mark("first"));
    let other = f.turn(&[2]);
    f.done(TAKE, of(0));
    assert_eq!(shown(&f), (0, Shown { lines: [(0, false), (other, false)].into(), stands: 0 }));
    assert_eq!(log(&f).solve.stands, [Stands { solve: None, line: None }]);
}
