//! P3-H, item 3: a recording is a marked stretch of the move history (ADR-D01.2, .14, .15; OV-6). That a stretch and a
//! recording of the same turns convert alike, and what the recordings of earlier builds do, is in `tests/recording.rs`.
//! What must never happen, each with its test here:
//!
//! - A stretch has another step than the solver's commits between its ends, or the word of a scramble.
//! - A name, a moved end or a mark's going away changes a step, or an undo reaches one of them.
//! - A playback goes on in steps that the solver did not ask for.
//! - A mark is lost at a write that failed, or its number names another stretch later.
//! - A journal in which such an action was changed afterwards opens as if nothing was.

use std::collections::BTreeMap;
use std::time::Instant;

use c600_command::tree::{Act, SolveTree};
use c600_command::{
    code, digest, Caller, CancelReason, CommandLayer, Direction, Error, Fate, MemoryRecorder, PlayStatus, Receipt,
    Recorded, RecordedStep, Recording, Status, Transaction, JUMBLE_OFF_ROW, JUMBLE_ON_ROW, JUMBLE_TWIST_ROW,
    JUMBLE_WORD_ROW, RECORDING_PLAY_ROW, RECORDING_START_ROW, RECORDING_STOP_ROW,
};
use c600_kernel::json::{self, Value};

mod game;

use game::*;

const SET: &str = "recording.stretch.set";

fn start(name: &str) -> Value {
    json::object([("name", text(name))])
}

fn stop(name: &str) -> Value {
    json::object([("recording", text(name))])
}

fn stretch(n: u64, version: u64) -> (&'static str, Value) {
    ("stretch", json::object([("record", text(&format!("stretch/{n}"))), ("version", number(version))]))
}

/// The arguments of `recording.stretch.set` for the steps from `first` to `last` of `line`.
fn set(line: u64, name: &str, first: u64, last: u64) -> Vec<(&'static str, Value)> {
    vec![("line", number(line)), ("name", text(name)), ("first", number(first)), ("last", number(last))]
}

fn given(args: Vec<(&'static str, Value)>) -> Value {
    Value::Object(args.into_iter().map(|(name, value)| (name.to_owned(), value)).collect())
}

/// The arguments with the version of a stretch that they change.
fn of_stretch(n: u64, version: u64, mut args: Vec<(&'static str, Value)>) -> Value {
    args.push(stretch(n, version));
    given(args)
}

/// The arguments that take the mark of a stretch away.
fn away(n: u64, version: u64) -> Value {
    of_stretch(n, version, vec![("line", number(0)), ("name", text(""))])
}

/// The steps of the recording or the stretch `name` by their action numbers.
fn steps(f: &Game, name: &str) -> Vec<u64> {
    let recording = f.layer.recording(name).unwrap_or_else(|| panic!("no recording named `{name}`"));
    recording.steps.iter().map(|step| step.action.expect("a commit")).collect()
}

/// The stretches in the reading of the tree: number, version, name, line and ends.
fn marked(f: &Game) -> Vec<(String, i64, Option<String>, [i64; 3])> {
    let told = f.told("stretches");
    let row = |row: &Value| {
        let n = |name| get(row, name).as_i64().unwrap();
        let name = get(row, "name").as_str().map(str::to_owned);
        let record = get(row, "stretch.record").as_str().unwrap().to_owned();
        (record, n("stretch.version"), name, ["line", "first", "last"].map(n))
    };
    told.as_array().unwrap().iter().map(row).collect()
}

/// Presses a row that is answered and writes nothing.
fn transient(f: &mut Game, row: &str, args: Value) {
    let before = f.stands();
    let receipt = f.press(row, args);
    assert!(matches!(receipt.status, Status::Completed(_)), "{row}: {:?}", receipt.status);
    assert_eq!(f.stands(), before, "{row} writes nothing");
}

fn recorder(f: &mut Game) -> MemoryRecorder {
    let recorder = MemoryRecorder::new();
    f.layer.set_recorder(Box::new(recorder.clone())).unwrap();
    recorder
}

/// A stretch is the commits between the start and the stop, as one action of no history: what was undone is not in it, and
/// each step has its word and its block as the history has them.
#[test]
fn a_recording_marks_what_the_solver_committed_since_its_start() {
    let mut f = Game::new();
    let base = f.turn(&star(20));
    transient(&mut f, RECORDING_START_ROW, start("cycle a"));
    f.refuses(RECORDING_START_ROW, start("b"), code::RECORDING_STATE, "`cycle a` is being recorded");
    f.refuses(RECORDING_STOP_ROW, stop("b"), code::RECORDING_STATE, "no recording named `b`");
    assert_eq!((f.layer.capturing(), f.layer.captured()), (Some("cycle a"), 0));
    f.turn(&star(33));
    f.undo();
    let first = f.turn(&star(5));
    f.policy("strict");
    let last = f.turn(&star(7));
    assert_eq!((f.layer.capturing(), f.layer.captured()), (Some("cycle a"), 2), "commits, and no other step");
    let (before, undo) = (f.stands(), f.layer.undo_hint(Direction::Undo).unwrap().target);
    let order = f.done(RECORDING_STOP_ROW, stop("cycle a"));
    assert_eq!((f.layer.capturing(), f.layer.captured()), (None, 0));

    // One action that moves nothing and that no undo reaches.
    let made = f.log().pop().unwrap();
    assert_eq!((made.order, &*made.row, made.records.len()), (order, RECORDING_STOP_ROW, 1));
    let record = r#"{"first":N,"last":M,"line":N,"name":"cycle a"}"#.replace('N', &first.to_string());
    let value = made.records[0].value.as_ref().unwrap();
    assert_eq!(
        (&*made.records[0].name, value.payload.canonical()),
        ("stretch/1", record.replace('M', &last.to_string()))
    );
    assert_eq!((f.digest(), f.layer.undo_hint(Direction::Undo).unwrap().target), (before.0, undo));
    assert!(f.layer.desk_hint(Direction::Undo).is_none_or(|hint| hint.target != order), "nor the desk's");

    let ends = [first as i64, first as i64, last as i64];
    assert_eq!(marked(&f), [("stretch/1".to_owned(), 1, Some("cycle a".to_owned()), ends)]);
    assert_eq!(f.told("stretches.0.turns"), number((star(5).len() + star(7).len()) as u64));
    let told = f.layer.recording("cycle a").unwrap();
    for (step, (action, letters)) in told.steps.iter().zip([(first, star(5)), (last, star(7))]) {
        assert_eq!((&*step.row, step.action, step.status()), ("operation.execute", Some(action), Some("committed")));
        assert_eq!((step.letters(), step.block()), (Some(letters), None));
    }
    assert_eq!(told.steps.len(), 2);
    assert_eq!(f.layer.recordings().into_iter().collect::<Vec<_>>(), [("cycle a".to_owned(), 2)]);
    assert_eq!(told.started, told.steps[0].depends[0], "the state that it began in");
    assert_eq!(get(&told.started, "head"), &text(&format!("e{base}")));
    assert_eq!(Recording::from_json(&told.to_json()).as_ref(), Some(&told));
    f.reopened();
    f.refuses(RECORDING_STOP_ROW, stop("cycle a"), code::RECORDING_STATE, "no recording named `cycle a`");

    // Without a name it is a stretch as well, and a recording of nothing marks nothing.
    transient(&mut f, RECORDING_START_ROW, start(""));
    assert_eq!(f.layer.capturing(), Some("stretch/2"));
    transient(&mut f, RECORDING_STOP_ROW, stop("stretch/2"));
    transient(&mut f, RECORDING_START_ROW, start(""));
    let only = f.turn(&star(9));
    f.done(RECORDING_STOP_ROW, stop("stretch/2"));
    assert_eq!(steps(&f, "stretch/2"), [only]);
    let n = only as i64;
    assert_eq!(marked(&f)[1], ("stretch/2".to_owned(), 1, None, [first as i64, n, n]));
    assert_eq!(f.layer.recordings().into_keys().collect::<Vec<_>>(), ["cycle a", "stretch/2"]);
    for name in [" a", "a\nb", &"a".repeat(81)] {
        f.refuses(RECORDING_START_ROW, start(name), code::ARGUMENT_FORM, "at most 80 characters on one line");
    }
    f.reopened();
}

/// Never: a stretch has a step that the solver made before the start, one that is not on the way to here, or a scramble.
#[test]
fn a_stop_marks_only_what_stands_since_the_start() {
    type Play = fn(&mut Game) -> Vec<u64>;
    let cases: [(&str, Play); 10] = [
        ("steps back before the start", |f| {
            f.undo();
            vec![f.turn(&star(5))]
        }),
        ("a step back and no other", |f| {
            f.undo();
            vec![]
        }),
        ("what was undone and made again", |f| {
            f.turn(&star(5));
            f.undo();
            f.redo();
            vec![f.turn(&star(7)) - 3, f.layer.position().order]
        }),
        ("a part of a word since the start", |f| {
            let entry = f.turn(&star(5));
            let part = f.part(entry, 4);
            vec![part, f.turn(&star(7))]
        }),
        ("a part of a word from before the start", |f| {
            f.part(2, 4);
            vec![]
        }),
        ("turns after a part of a word from before the start", |f| {
            f.part(2, 4);
            vec![f.turn(&star(7))]
        }),
        ("a line that the solver opened", |f| {
            let first = f.turn(&star(5));
            f.open_at(first);
            vec![first, f.turn(&star(7))]
        }),
        ("another line than the one of the start", |f| {
            f.turn(&star(5));
            f.go(1);
            let first = f.turn(&star(9));
            vec![first, f.turn(&star(7))]
        }),
        ("Jumble on, with a turn and a word", |f| {
            let on = f.jumble(true);
            let twist = f.twist(12);
            let word = f.menu_word(&[12, 40]);
            vec![on, twist, word]
        }),
        ("a scramble, which begins another solve", |f| {
            f.turn(&star(5));
            f.scramble();
            vec![f.turn(&star(7))]
        }),
    ];
    for (name, play) in cases {
        let mut f = Game::new();
        f.turn(&star(20));
        f.turn(&star(33));
        transient(&mut f, RECORDING_START_ROW, start("s"));
        let expected = play(&mut f);
        assert_eq!(f.layer.captured(), expected.len() as u64, "{name}");
        if expected.is_empty() {
            transient(&mut f, RECORDING_STOP_ROW, stop("s"));
            assert!(f.layer.recording("s").is_none() && marked(&f).is_empty(), "{name}");
            continue;
        }
        f.done(RECORDING_STOP_ROW, stop("s"));
        assert_eq!(steps(&f, "s"), expected, "{name}");
        let f = f.reopened();
        assert_eq!(steps(&f, "s"), expected, "{name}, opened again");
    }
}

/// From the history the solver marks a stretch without a recording, names it and moves each end, also before the start and
/// past the end, on a line that does not stand too. Each is a new version and one action of no history. Without its ends the
/// mark goes away, no step does, and its number is not given again.
#[test]
fn a_stretch_is_marked_named_moved_and_taken_away_in_the_history() {
    let mut f = Game::new();
    let old: Vec<u64> = [20, 33, 5, 7].map(|orbit| f.turn(&star(orbit))).to_vec();
    f.undo();
    f.undo();
    let new = f.turn(&star(9));
    let history = |f: &Game| (f.digest(), f.layer.undo_hint(Direction::Undo), f.told("lines"));
    let stood = history(&f);
    let acts = |f: &mut Game, args: Value, name: Option<&str>, version: i64, expected: &[u64]| {
        f.done(SET, args);
        let (record, now, called, _) = marked(f).pop().expect("the stretch");
        assert_eq!((&*record, now, called.as_deref()), ("stretch/1", version, name));
        assert_eq!(steps(f, name.unwrap_or("stretch/1")), expected);
        f.reopened();
    };
    acts(&mut f, given(set(0, "", old[1], old[2])), None, 1, &old[1..3]);
    acts(&mut f, of_stretch(1, 1, set(0, "ring", old[1], old[2])), Some("ring"), 2, &old[1..3]);
    let older = of_stretch(1, 1, set(0, "ring", old[0], old[3]));
    f.refuses(SET, older, code::REVISION_GONE, "has changed since");
    acts(&mut f, of_stretch(1, 2, set(0, "ring", old[0], old[3])), Some("ring"), 3, &old);
    acts(&mut f, of_stretch(1, 3, set(new, "ring", old[1], new)), Some("ring"), 4, &[old[1], new]);
    acts(&mut f, of_stretch(1, 4, set(new, "", new, new)), None, 5, &[new]);
    let after = history(&f);
    assert_eq!((&after.0, after.1.map(|hint| hint.target)), (&stood.0, stood.1.map(|hint| hint.target)));
    assert_eq!(after.2, stood.2);

    f.done(SET, away(1, 5));
    assert!(marked(&f).is_empty() && f.layer.recordings().is_empty() && f.layer.recording("stretch/1").is_none());
    assert_eq!(history(&f).2, stood.2, "no step goes");
    f.refuses(SET, away(1, 6), code::REVISION_GONE, "no such stretch");
    f.refuses(SET, of_stretch(1, 6, set(0, "", old[1], old[2])), code::REVISION_GONE, "no such stretch");
    f.done(SET, given(set(0, "ring", old[1], old[1])));
    assert_eq!(marked(&f)[0].0, "stretch/2", "the number is not given again");

    // While a recording runs, its number is taken too.
    transient(&mut f, RECORDING_START_ROW, start("run"));
    f.done(SET, given(set(0, "", old[2], old[2])));
    let turned = f.turn(&star(5));
    f.done(RECORDING_STOP_ROW, stop("run"));
    let numbers: Vec<_> = marked(&f).into_iter().map(|(record, _, name, _)| (record, name)).collect();
    let named = |n: u64, name: Option<&str>| (format!("stretch/{n}"), name.map(str::to_owned));
    assert_eq!(numbers, [named(2, Some("ring")), named(4, None), named(3, Some("run"))], "by their first steps");
    assert_eq!(steps(&f, "run"), [turned]);
    f.reopened();
}

/// Never: a stretch is marked with an end that is no step of the solver's on its line, or another version of it changes.
#[test]
fn what_is_no_stretch_is_refused_and_writes_nothing() {
    let mut f = Game::new();
    let before = f.turn(&star(20));
    let begun = f.scramble();
    let old = [f.turn(&star(33)), f.turn(&star(5))];
    f.undo();
    let new = f.turn(&star(9));
    f.go(old[0]);
    let open = f.open_at(old[0]);
    let tried = f.turn(&star(7));
    f.done(SET, given(set(begun, "ring", old[0], old[1])));
    let (gone, invalid, form) = (code::REVISION_GONE, code::NAMED_OBJECT_INVALID, code::ARGUMENT_FORM);
    let cases = [
        (set(begun, "", old[0], new), invalid, "does not have the last step"),
        (set(new, "", old[0], old[1]), invalid, "does not have the last step"),
        (set(new, "", old[1], new), invalid, "does not lead over the first one"),
        (set(begun, "", old[1], old[0]), invalid, "does not lead over the first one"),
        (set(begun, "", begun, old[0]), invalid, "a step that the solver made"),
        (set(open, "", old[0], open), invalid, "a step that the solver made"),
        (set(begun, "", old[0], 99), invalid, "a step that the solver made"),
        (set(begun, "", before, old[0]), invalid, "does not lead over the first one"),
        (set(0, "", before, before), gone, "another solve"),
        (set(99, "", old[0], old[0]), gone, "no such line"),
        (set(begun, " x", old[0], old[0]), form, "at most 80 characters"),
        (set(begun, "", old[0], old[0])[..3].to_vec(), form, "both ends"),
        (set(begun, "", old[0], old[0])[..2].to_vec(), form, "a first and a last step"),
    ];
    for (args, code, said) in cases {
        f.refuses(SET, given(args), code, said);
    }
    let ring = || set(begun, "ring", old[0], old[1]);
    f.refuses(SET, of_stretch(1, 1, ring()), invalid, "marked so already");
    f.refuses(SET, of_stretch(1, 2, ring()), gone, "has changed since");
    f.refuses(SET, of_stretch(2, 1, ring()), gone, "no such stretch");
    let mut null = ring();
    null[2].1 = Value::Null;
    f.refuses(SET, given(null), form, "first");
    // The place at which a line opens is between two steps and is none.
    f.done(SET, given(set(open, "", old[0], tried)));
    assert_eq!(steps(&f, "stretch/2"), [old[0], tried]);
    assert_eq!(f.layer.recordings()["stretch/2"], 2);

    // No script marks one.
    for (row, args) in [(SET, given(ring())), (RECORDING_START_ROW, start("x"))] {
        let prepared = f.shell.prepare(&f.layer, row, args).unwrap();
        let stood = f.stands();
        let receipt = f.layer.invoke(&Caller::Runtime { run: "job-1".into() }, prepared);
        assert!(matches!(receipt.status, Status::Refused(_)), "{row}: {:?}", receipt.status);
        assert_eq!((f.stands(), f.layer.capturing()), (stood, None));
    }

    // In another solve it can still be named and go away, and its steps are what they were.
    f.scramble();
    f.done(SET, of_stretch(1, 1, set(begun, "the first ring", old[0], old[1])));
    assert_eq!((steps(&f, "the first ring"), marked(&f)), (old.to_vec(), vec![]), "the tree shows the present solve");
    f.refuses(SET, of_stretch(1, 2, set(begun, "the first ring", old[0], old[0])), gone, "another solve");
    f.done(SET, away(1, 2));
    f.reopened();
}

/// Never: a journal opens in which the action of a stretch was changed afterwards, or one that no press writes stands.
#[test]
fn a_journal_has_only_the_stretches_that_the_solver_pressed() {
    let mut f = Game::new();
    let old = [f.turn(&star(20)), f.turn(&star(33))];
    transient(&mut f, RECORDING_START_ROW, start("a"));
    let (first, last) = (f.turn(&star(5)), f.turn(&star(7)));
    let stopped = f.done(RECORDING_STOP_ROW, stop("a"));
    let made = f.done(SET, given(set(0, "b", old[0], old[1])));
    let changed = f.done(SET, of_stretch(1, 1, set(0, "a", first, first)));
    let away = f.done(SET, away(2, 1));
    f.reopened();
    fn say(t: &mut Transaction, name: &str, value: Value) {
        let Value::Object(fields) = &mut t.records[0].value.as_mut().unwrap().payload else { panic!("a record") };
        *fields.get_mut(name).unwrap() = value;
    }
    /// Gives the one record of `t` another name, with the result that a first write under it has.
    fn rename(t: &mut Transaction, name: &str) {
        let before = json::object([("record", text(name)), ("version", number(0))]);
        t.result = Some(digest(&before));
        t.records[0].name = name.to_owned();
    }
    type Fault = Box<dyn Fn(&mut Transaction)>;
    let faults: Vec<(&str, u64, Fault)> = vec![
        ("a stop by a script", stopped, Box::new(|t| t.caller = Caller::Runtime { run: "job-1".into() })),
        ("a stop under another row", stopped, Box::new(|t| t.row = "workspace.set".to_owned())),
        ("a stop that ends before the newest step", stopped, Box::new(move |t| say(t, "last", number(first)))),
        ("a stop that ends at no step", stopped, Box::new(move |t| say(t, "last", number(last + 1)))),
        ("a stop on another line", stopped, Box::new(|t| say(t, "line", number(1)))),
        ("a stop with a name that no press gives", stopped, Box::new(|t| say(t, "name", text(" a")))),
        ("a stop that writes nothing", stopped, Box::new(|t| t.records.clear())),
        (
            "a stop that takes a mark away",
            stopped,
            Box::new(|t| {
                say(t, "first", Value::Null);
                say(t, "last", Value::Null);
            }),
        ),
        ("a new stretch by a stop", made, Box::new(|t| t.row = RECORDING_STOP_ROW.to_owned())),
        ("a stretch without an end", made, Box::new(|t| say(t, "last", Value::Null))),
        (
            "a stretch whose ends are turned round",
            made,
            Box::new(move |t| {
                say(t, "first", number(old[1]));
                say(t, "last", number(old[0]));
            }),
        ),
        ("a stretch under a goal's record", made, Box::new(|t| rename(t, "goal/2"))),
        ("a stretch with a number that is not its turn", made, Box::new(|t| rename(t, "stretch/4"))),
        ("a moved end in the record of another", changed, Box::new(|t| t.records[0].name = "stretch/3".to_owned())),
        ("a stop over a stretch", changed, Box::new(|t| t.row = RECORDING_STOP_ROW.to_owned())),
        ("a mark that goes away with a name", away, Box::new(|t| say(t, "name", text("b")))),
        ("a mark that goes away on another line", away, Box::new(|t| say(t, "line", number(1)))),
        (
            "a stretch that another press wrote",
            away,
            Box::new(|t| t.records[0].value.as_mut().unwrap().provenance.clear()),
        ),
    ];
    for (name, order, fault) in faults {
        let mut log = f.log();
        fault(&mut log[order as usize - 1]);
        let layer = Game::opened(log, f.layer.store());
        assert!(layer.recovery().is_some(), "{name}");
        assert!(layer.position().order < order, "{name}");
    }
}

/// Plays the recording or the stretch `name` from its first step to its end, each commit with the solver's own press.
fn play(f: &mut Game, name: &str) {
    let count = f.layer.recordings()[name];
    let receipt = f.press(RECORDING_PLAY_ROW, stop(name));
    assert!(matches!(receipt.status, Status::Running(_)), "{name}: {:?}", receipt.status);
    f.layer.run_jobs();
    for at in 0..count {
        assert_eq!(f.layer.playback(name).unwrap().status, PlayStatus::Waiting(at), "{name}");
        played(f, name);
    }
    assert_eq!(f.layer.playback(name).unwrap().status, PlayStatus::Finished, "{name}");
}

/// The solver's press for the step at which the playback of `name` waits.
fn played(f: &mut Game, name: &str) {
    let before = f.log().len();
    let (row, _) = f.layer.step_arguments(name).unwrap();
    if ["operation.execute", JUMBLE_WORD_ROW].contains(&&*row) {
        let Status::Running(id) = f.shell.step_preview(&mut f.layer, name).unwrap().status else { panic!("{row}") };
        f.layer.run_jobs();
        f.frames.present(&mut f.shell, &mut f.layer, id).unwrap();
    }
    let receipt = f.shell.step(&mut f.layer, name, false).unwrap();
    assert!(matches!(receipt.status, Status::Committed(_)), "{name}, {row}: {:?}", receipt.status);
    assert_eq!(f.log().len(), before + 1, "{name}, {row}: one press, one commit");
    f.layer.run_jobs();
}

/// Never: a played stretch does something else than its steps did. Played where it began it ends where they ended, whatever
/// each of them was: a word, a part of one, Jumble on and off, a turn and a word with Jumble on, and a live turn.
#[test]
fn a_played_stretch_makes_its_steps_again() {
    let mut f = Game::new();
    recorder(&mut f);
    let base = f.turn(&star(20));
    transient(&mut f, RECORDING_START_ROW, start("all"));
    let word = f.turn(&star(33));
    f.part(word, 5);
    f.jumble(true);
    f.twist(3);
    f.twist(12);
    f.menu_word(&[12, 40, 7]);
    let there = f.digest();
    f.done(RECORDING_STOP_ROW, stop("all"));
    let rows = |f: &Game, name: &str| -> Vec<String> {
        f.layer.recording(name).unwrap().steps.iter().map(|step| step.row.clone()).collect()
    };
    let expected = ["operation.execute", JUMBLE_ON_ROW, JUMBLE_TWIST_ROW, JUMBLE_TWIST_ROW, JUMBLE_WORD_ROW];
    assert_eq!(rows(&f, "all"), expected);
    f.go(base);
    play(&mut f, "all");
    assert_eq!(f.digest(), there);

    // With Jumble off a turn of the menu is a word of the puzzle, and it is played as one.
    f.go(base);
    transient(&mut f, RECORDING_START_ROW, start("off"));
    f.twist(3);
    f.jumble(true);
    f.jumble(false);
    f.turn(&star(5));
    let there = f.digest();
    f.done(RECORDING_STOP_ROW, stop("off"));
    assert_eq!(rows(&f, "off"), ["operation.execute", JUMBLE_ON_ROW, JUMBLE_OFF_ROW, "operation.execute"]);
    f.go(base);
    play(&mut f, "off");
    assert_eq!(f.digest(), there);

    // Elsewhere too: a word with Jumble on names what it turns, and its preview says where that leads.
    f.go(base);
    f.jumble(true);
    let before = f.twist(40);
    transient(&mut f, RECORDING_START_ROW, start("word"));
    f.menu_word(&[12, 40]);
    f.done(RECORDING_STOP_ROW, stop("word"));
    f.go(before);
    f.twist(7);
    let there = f.digest();
    play(&mut f, "word");
    let played = f.digest();
    f.go(before);
    f.twist(7);
    assert_eq!(f.digest(), there);
    f.menu_word(&[12, 40]);
    assert_eq!(f.digest(), played);
    f.reopened();
}

/// Never: a playback stops for good at a step that is none. A turn that the solver took back whole leaves no turns, so it is
/// no step of a recording, alone as well as between others.
#[test]
fn a_turn_that_was_taken_back_whole_is_no_step_of_a_recording() {
    let mut f = Game::new();
    recorder(&mut f);
    let base = f.turn(&star(20));
    transient(&mut f, RECORDING_START_ROW, start("one less"));
    let first = f.turn(&star(33));
    let second = f.turn(&star(5));
    f.part(second, 0);
    assert_eq!(f.layer.captured(), 1);
    let third = f.turn(&star(7));
    let there = f.digest();
    f.done(RECORDING_STOP_ROW, stop("one less"));
    assert_eq!(steps(&f, "one less"), [first, third]);
    f.go(base);
    play(&mut f, "one less");
    assert_eq!(f.digest(), there);

    // Alone it is nothing to mark.
    transient(&mut f, RECORDING_START_ROW, start("nothing"));
    let only = f.turn(&star(5));
    f.part(only, 0);
    assert_eq!(f.layer.captured(), 0);
    transient(&mut f, RECORDING_STOP_ROW, stop("nothing"));
    assert!(!f.layer.recordings().contains_key("nothing"));
    f.reopened();
}

/// Never: a playback stops for good at a long step. The kernel reads a word of at most 100,000 turns, and one commit may be
/// thirty times as long.
#[test]
fn a_step_that_is_longer_than_a_word_is_played() {
    let mut f = Game::new();
    recorder(&mut f);
    let base = f.turn(&star(20));
    let word = |turns: usize| {
        let moves = (0..turns).map(|at| Value::Int([1, 200][at % 2])).collect();
        json::object([("kind", text("word")), ("moves", Value::Array(moves))])
    };
    transient(&mut f, RECORDING_START_ROW, start("long"));
    let id = f.preview(c600_command::draft_args(&Value::Array(vec![word(100_000), word(3)])));
    f.done("operation.execute", json::object([("preview", number(id))]));
    let there = f.digest();
    f.done(RECORDING_STOP_ROW, stop("long"));
    f.go(base);
    play(&mut f, "long");
    assert_eq!(f.digest(), there);
}

/// Never: a playback goes on in other steps than those that it was asked to play. Another name leaves it, moved ends and a
/// mark that goes away end it, and the cursor of the old ends is none of the new ones.
#[test]
fn a_name_leaves_a_playback_and_moved_ends_end_it() {
    let mut f = Game::new();
    let recorder = recorder(&mut f);
    let old = [20, 33, 5].map(|orbit| f.turn(&star(orbit)));
    f.done(SET, given(set(0, "a", old[0], old[1])));
    f.press(RECORDING_PLAY_ROW, stop("a"));
    f.layer.run_jobs();
    played(&mut f, "a");
    f.done(SET, of_stretch(1, 1, set(0, "b", old[0], old[1])));
    for name in ["b", "stretch/1"] {
        assert_eq!(f.layer.playback(name).unwrap().status, PlayStatus::Waiting(1), "{name}");
    }
    assert!(f.layer.playable("a").is_err() && f.layer.playable("b").is_ok());
    f.done(SET, of_stretch(1, 2, set(0, "b", old[1], old[2])));
    let refused = f.shell.step(&mut f.layer, "b", false).unwrap_err();
    assert_eq!(refused.code, code::NAMED_OBJECT_INVALID, "{refused:?}");
    play(&mut f, "b");

    // The playback stands with the recorder, under the record's name and bound to the ends.
    assert_eq!(recorder.held().playbacks.keys().collect::<Vec<_>>(), ["stretch/1"]);
    let mut g = f.reopened();
    g.layer.set_recorder(Box::new(recorder.clone())).unwrap();
    assert_eq!(g.layer.playback("b").unwrap().status, PlayStatus::Finished);
    g.done(SET, away(1, 3));
    assert_eq!(g.press(RECORDING_PLAY_ROW, stop("b")).status.code(), Some(code::NAMED_OBJECT_INVALID));

    // A play that has not come to its first step.
    let job = f.press(RECORDING_PLAY_ROW, json::object([("from", number(0)), ("recording", text("b"))]));
    assert!(matches!(job.status, Status::Running(_)), "{:?}", job.status);
    f.done(SET, of_stretch(1, 3, set(0, "b", old[0], old[2])));
    let told = f.layer.kernel_outcome(&Caller::Shell, &job.command, &job.request);
    assert_eq!(told.status, Status::Cancelled(CancelReason::ReplacedRevision));

    // Another last step alone ends one as well.
    f.press(RECORDING_PLAY_ROW, stop("b"));
    f.layer.run_jobs();
    assert_eq!(f.layer.playback("b").unwrap().status, PlayStatus::Waiting(0));
    f.done(SET, of_stretch(1, 4, set(0, "b", old[0], old[1])));
    assert_eq!(f.shell.step(&mut f.layer, "b", false).unwrap_err().code, code::NAMED_OBJECT_INVALID);
}

fn older(name: &str, f: &Game) -> Recording {
    let status = json::object([("name", text("committed"))]);
    let recipe = json::object([("provenance", Value::Null), ("recipe", word(&[1])), ("source", Value::Null)]);
    let step = RecordedStep {
        row: "operation.execute".to_owned(),
        arguments: json::object([]),
        word: Some(recipe),
        depends: Vec::new(),
        module: None,
        action: Some(1),
        command: "shell/0".to_owned(),
        request: "r".to_owned(),
        outcome: Some(json::object([("status", status)])),
    };
    let identity = c600_command::identity_json(&f.layer.kernel().identity());
    Recording { name: name.to_owned(), session: "solve".to_owned(), identity, started: Value::Null, steps: vec![step] }
}

/// Each recording and each stretch has one name that leads to it, whatever the solver called the others: an older recording
/// keeps its own, the newest stretch of a name has it, and the others go by their record.
#[test]
fn each_name_leads_to_one_recording() {
    let mut f = Game::new();
    let recorder = recorder(&mut f);
    let earlier = older("a", &f);
    recorder.put(Recorded { recordings: [("a".to_owned(), earlier.clone())].into(), playbacks: Default::default() });
    f.layer.set_recorder(Box::new(recorder)).unwrap();
    let turns = [20, 33, 5, 7].map(|orbit| f.turn(&star(orbit)));
    for (name, step) in ["a", "b", "b", "stretch/2"].into_iter().zip(turns) {
        f.done(SET, given(set(0, name, step, step)));
    }
    let named: Vec<_> = f.layer.recordings().into_iter().collect();
    let expected = ["a", "b", "stretch/1", "stretch/2", "stretch/4"].map(|name| (name.to_owned(), 1));
    assert_eq!(named, expected);
    assert_eq!(f.layer.recording("a"), Some(earlier));
    for (name, step) in [("b", turns[2]), ("stretch/1", turns[0]), ("stretch/2", turns[1]), ("stretch/4", turns[3])] {
        assert_eq!(steps(&f, name), [step], "{name}");
        assert_eq!(f.layer.recording(name).unwrap().name, name);
    }
    assert_eq!(steps(&f, "stretch/3"), [turns[2]], "its record leads to it too");
}

/// Never: a write that failed takes the mark with it. Where nobody can say whether it landed, the next opening can.
#[test]
fn a_stop_that_was_not_written_leaves_the_mark() {
    for landed in [None, Some(false), Some(true)] {
        let mut f = Game::new();
        transient(&mut f, RECORDING_START_ROW, start("a"));
        let turned = f.turn(&star(20));
        let fate = match landed {
            None => Fate::RolledBack(Error::new(code::PERSISTENCE_FORMAT, "the disk is full")),
            Some(_) => Fate::Unknown,
        };
        f.layer.store_mut().inject.push_back(fate);
        f.layer.store_mut().unknown_writes = landed == Some(true);
        let receipt: Receipt = f.press(RECORDING_STOP_ROW, stop("a"));
        assert_eq!((f.layer.capturing(), f.layer.recording("a")), (Some("a"), None), "{:?}", receipt.status);
        if landed.is_none() {
            assert!(matches!(receipt.status, Status::Failed(_)), "{:?}", receipt.status);
            f.done(RECORDING_STOP_ROW, stop("a"));
            assert_eq!(steps(&f, "a"), [turned]);
            continue;
        }
        assert_eq!(receipt.status, Status::UnknownOutcome);
        let open = Game::over(Game::opened(f.log(), f.layer.store()));
        assert_eq!((open.layer.recovery(), open.layer.capturing()), (None, None));
        assert_eq!(open.layer.recording("a").is_some(), landed == Some(true));
    }
}

/// The ends that [`SolveTree::since`] gives are those of the commits that a plain walk finds, whatever the acts were.
#[test]
fn the_steps_since_a_mark_are_those_of_a_plain_walk() {
    for seed in 1..=400u64 {
        let mut state = seed.wrapping_mul(0x9e37_79b9_7f4a_7c15);
        let mut dice = |n: u64| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            state % n
        };
        let (mut tree, mut undo, mut redo) = (SolveTree::default(), Vec::new(), Vec::new());
        let (mut mark, mut own) = ((0, 0), BTreeMap::from([(0, None)]));
        for order in 1..=40u64 {
            let at = tree.current().step;
            let act = match dice(12) {
                0..=4 => Act::Turns(1 + dice(5)),
                5 if undo.last().is_some_and(|&last| last == at && own[&last] == Some(last)) => {
                    Act::Kept { of: at, turns: dice(2) }
                }
                6 if order > 2 => match tree.going(1 + dice(order - 1)) {
                    Ok(place) if place.step != at => Act::Go { to: place.step },
                    _ => continue,
                },
                7 => Act::Open { at },
                8 | 9 => {
                    let Some(last) = undo.pop() else { continue };
                    tree.undone(order, last);
                    redo.push(last);
                    continue;
                }
                10 => {
                    let Some(next) = redo.pop() else { continue };
                    tree.redone(order, next);
                    undo.push(next);
                    continue;
                }
                11 if dice(6) == 0 => Act::Given(3),
                _ => {
                    mark = (at, order - 1);
                    continue;
                }
            };
            // The commit that a step is, or none. What was taken back whole is none.
            own.insert(
                order,
                match act {
                    Act::Turns(_) => Some(order),
                    Act::Kept { turns: 0, .. } => None,
                    Act::Kept { of, .. } => Some(of),
                    _ => None,
                },
            );
            tree.make(order, if matches!(act, Act::Given(_)) { order } else { tree.solve() }, act);
            undo.push(order);
            redo.clear();

            let here = tree.current().step;
            let mut way = vec![here];
            while let Some(before) = tree.before(*way.last().unwrap()).filter(|before| before != way.last().unwrap()) {
                way.push(before);
            }
            let after = way.iter().position(|&step| step == mark.0);
            let mut since: Vec<u64> = Vec::new();
            for (n, step) in way.iter().enumerate() {
                let made = match tree.act(*step) {
                    Some(Act::Kept { of, .. }) => of,
                    _ => *step,
                };
                let new = made > mark.1;
                if after.map_or(!new, |after| n >= after) || matches!(tree.act(*step), None | Some(Act::Given(_))) {
                    break;
                }
                since.extend(own[step].map(|_| *step));
            }
            let ends = since.last().copied().zip(since.first().copied());
            assert_eq!(tree.since(mark.0, mark.1), ends, "seed {seed}, action {order}: {way:?} since {mark:?}");
            if let Some((first, last)) = ends {
                since.reverse();
                assert_eq!(tree.commits_of(first, last), Some(since.clone()), "seed {seed}, action {order}");
                assert_eq!(tree.commits(first, last), Some(since.len() as u64));
                assert_eq!(tree.no_stretch(tree.current().line, first, last), None);
            }
        }
    }
}

/// What the readings and a step of a playback take on a stretch of 20,000 commits, with 200 others beside it.
#[test]
#[ignore = "a measurement: cargo test --release --test stretches -- --ignored --nocapture"]
fn measure_a_long_stretch() {
    let mut f = Game::new();
    recorder(&mut f);
    let turns: Vec<u64> = (0..20_000).map(|n| f.turn(&[1 + n % 120])).collect();
    for n in 0..200 {
        f.done(SET, given(set(0, &format!("s{n}"), turns[n], *turns.last().unwrap())));
    }
    let layer: &CommandLayer = &f.layer;
    let time = |name: &str, run: &dyn Fn()| {
        let mut taken: Vec<_> = (0..9).map(|_| (Instant::now(), run()).0.elapsed()).collect();
        taken.sort();
        println!("{name}: {:?} middle, {:?} longest", taken[4], taken[8]);
    };
    time("the names and counts", &|| assert_eq!(layer.recordings().len(), 200));
    time("a page of the tree", &|| assert_eq!(f.told("stretches").as_array().unwrap().len(), 200));
    time("one stretch whole", &|| assert_eq!(layer.recording("s0").unwrap().steps.len(), 20_000));
    f.press(RECORDING_PLAY_ROW, stop("s0"));
    f.layer.run_jobs();
    let (begun, _) = (Instant::now(), played(&mut f, "s0"));
    println!("one step of a playback: {:?}", begun.elapsed());
}
