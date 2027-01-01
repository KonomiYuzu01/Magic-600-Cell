//! The second mark of a level, the shares and the review page (W9, `docs/progress/1.0/wiring-2/W9.md` section 8): what must
//! never happen.
//!
//! - M13: a mark or a share comes from a practice copy, a measured run, another person's log or solve, a recording that is
//!   played, or from what a solve held before this program opened it.
//! - M14: a mark is lost over a restart, or an action is counted twice.
//! - M15: a solve that is opened only to read changes anything.
//! - M16: a mark or a share lies in a solve, or says how good something was.
//! - M17: the review page shows turns or what the learner did not make, or loses what they made with the copy.
//! - M18: a fault in keeping this refuses or changes a command.

#[path = "../../tests/common/mod.rs"]
mod common;
#[allow(dead_code)]
#[path = "stage3/stand.rs"]
mod stand;
/// What the stand asks for a row of a research session, once it is joined with the stage 3 player's. No level has one.
#[allow(dead_code)]
mod research {
    use super::{Broken, Stand, Value};

    pub fn is_research(_row: &str) -> bool {
        false
    }

    impl Stand {
        pub fn research_send(&self, row: &str, _args: &Value) -> Result<(Value, u64), Broken> {
            unreachable!("{row} is no row of a level")
        }

        pub fn research_ended(&self, _row: &str, _answer: &Value) -> Option<Value> {
            None
        }
    }
}

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use c600_kernel::json::{self, Value};
use c600_kernel::{Derivation, Kernel, ProtectedSet, Snapshot};
use c600_shell_host::acts::{m6h_act, ActStep};
use c600_shell_host::lessons::m6h_lesson;
use c600_shell_host::lessons::table::lessons;
use c600_shell_host::lessons::used::{COUNTED, MARKED};
use c600_shell_host::overlay::m6h_overlay_open;
use c600_shell_host::{m6h_key_poll, m6h_open_session, M6hKeyAnswer, M6H_E_SESSION, M6H_PUZZLE_JUMBLE_OFF};
use stand::{at, checkout, path, text, word, Broken, Stand};

#[allow(dead_code)]
#[path = "lessons/copies.rs"]
mod copies;
use copies::*;

/// A macro's word.
const WORD: [i64; 4] = [1, 2, -1, -2];
const LATER: Duration = Duration::from_millis(3100);

/// A program with the settings in `user`, and no solve yet. `home` holds them both.
fn program(home: &Path) -> Try {
    Try::settings("LV7", home.to_owned())
}

/// A program with a new solve of the solver's own.
fn begun(name: &str) -> Try {
    let run = program(&folder(name));
    run.stand.create(&run.home.join("solve"), false);
    run
}

fn level(run: &Try, name: &str) -> Value {
    let list = run.list();
    assert_eq!(at(&list, "marks/fault"), Value::Null);
    let parts = ["parts", "branches"].into_iter().flat_map(|key| at(&list, key).as_array().unwrap().to_vec());
    let mut levels = parts.flat_map(|part| at(&part, "levels").as_array().unwrap().to_vec());
    levels.find(|row| word(row, "level") == name).unwrap()
}

/// The levels that have the second mark.
fn used(run: &Try) -> Vec<&'static str> {
    MARKED.into_iter().filter(|name| at(&level(run, name), "used") == Value::Bool(true)).collect()
}

fn share(run: &Try, name: &str) -> (i64, i64) {
    let share = at(&level(run, name), "share");
    (at(&share, "times").as_i64().unwrap(), at(&share, "of").as_i64().unwrap())
}

fn untouched(run: &Try) -> bool {
    used(run).is_empty() && COUNTED.iter().all(|name| share(run, name) == (0, 0))
}

fn kept(run: &Try) -> Vec<u8> {
    std::fs::read(run.home.join("user/lesson-uses.json")).unwrap()
}

/// Mixes the open solve with one drawn turn and gives the turn back that led there.
fn mixed(run: &Try) -> i64 {
    let args = [("seed", Value::Int(7)), ("length", Value::Int(1)), ("phase", text("Core"))];
    run.done("session.scramble", json::object(args));
    run.commit();
    run.phase("Core", &[]);
    let (head, solved) = (run.head(), kernel().solved());
    let made = |turn: &i64| turned(&solved, &[*turn]).digest() == head;
    (1..=600).flat_map(|turn| [turn, -turn]).find(made).expect("one turn")
}

/// Every piece before and after `word` in a mixed solve that one turn `mix` made.
fn both(mix: i64, word: &[i64]) -> Vec<(c600_kernel::PiecePosition, c600_kernel::PiecePosition)> {
    let before = turned(&kernel().solved(), &[mix]);
    let after = turned(&before, word);
    let all: Vec<i64> = (0..c600_kernel::PIECES as i64).collect();
    let (before, after) = (kernel().positions(&before, &all).unwrap(), kernel().positions(&after, &all).unwrap());
    before.into_iter().zip(after).collect()
}

/// A piece that is home after `word` and was not before it.
fn comes_home(mix: i64, word: &[i64]) -> i64 {
    let both = both(mix, word);
    both.iter().find(|(before, after)| !before.position_correct() && after.solved()).unwrap().0.piece as i64
}

/// Whether a piece of the orbit of `piece` was home before `word` and is not after it.
fn loses_another(mix: i64, word: &[i64], piece: i64) -> bool {
    let orbits = kernel().position_orbits();
    let mut orbit = both(mix, word).into_iter().filter(|(before, _)| orbits[before.piece] == orbits[piece as usize]);
    orbit.any(|(before, after)| before.position_correct() && !after.position_correct())
}

/// Another place of its orbit.
fn a_neighbour(piece: i64) -> i64 {
    let orbits = kernel().position_orbits();
    let same = |place: &i64| *place != piece && orbits[*place as usize] == orbits[piece as usize];
    (0..orbits.len() as i64).find(same).unwrap()
}

fn orbits_of(word: &[i64]) -> Vec<i64> {
    let effect = kernel().effect(&kernel().word(word).unwrap()).unwrap();
    effect.support.iter().map(|row| i64::from(row.orbit)).filter(|orbit| *orbit >= 0).collect()
}

/// An orbit that `word` leaves alone.
fn left_alone(word: &[i64]) -> i64 {
    let moved = orbits_of(word);
    (0..35).find(|orbit| !moved.contains(orbit)).unwrap()
}

fn twist(run: &Try) {
    run.done("twist.apply", rotation(3));
}

/// A word that a program of the solver's made and that they saved as a macro.
fn a_programs_macro(run: &Try) {
    use c600_run::provenance::{canonical, program, Author, Producer, Profile};
    let producer = Producer {
        contract: c600_tools::tool::contract(),
        checker: None,
        author: Author::Own,
        module: c600_digest::sha256(b"a module"),
        entry: "run".into(),
        profile: Profile::Solving,
    };
    let block = String::from_utf8(canonical(&program(&producer, false, &[]))).unwrap();
    let kept = [("record", text("made")), ("payload", ints(&WORD)), ("provenance", text(&block))];
    run.done("workspace.set", json::object(kept));
    let word = json::object([("record", text("made"))]);
    run.done("macro.save", json::object([("name", text("made")), ("word", word), ("confirm", Value::Bool(true))]));
}

fn redo(run: &Try) {
    let hint = at(&run.stand.status(), "mechanical/redo");
    run.done("session.redo", json::object([("hint", hint), ("confirm", Value::Bool(true))]));
}

/// The same program started again, with the same settings and the solve of its home.
fn again(home: &Path) -> Try {
    let run = program(home);
    run.stand.resume(&home.join("solve")).unwrap_or_else(|why| panic!("{why:?}"));
    run
}

fn mine() -> Value {
    json::object([("record", text("macro/mine")), ("version", Value::Int(1))])
}

/// A block of the one piece `piece` at its home.
fn block(run: &Try, piece: i64) {
    run.done("block.add_home", json::object([("positions", ints(&[piece])), ("mode", text("exact"))]));
}

/// Each first time sets the mark of its level and no other, an undo takes none back, and none of them passes a level.
#[test]
fn a_first_time_in_an_own_solve_is_marked_and_lasts() {
    let run = begun("first");
    assert!(untouched(&run));
    let mix = mixed(&run);
    assert!(untouched(&run), "a drawn scramble is no work of the solver's");

    let word = [vec![-mix], few()].concat();
    run.macro_of("idle", &[1, -1]);
    assert_eq!(used(&run), NOTHING, "the macro turns nothing");
    a_programs_macro(&run);
    assert_eq!(used(&run), NOTHING, "the macro is a program's");
    let theirs = run.imported("theirs", &word);
    assert_eq!(used(&run), ["LV7"]);

    // The same commit, first with a macro that came from a file, and then with the solver's own for another Target.
    let piece = comes_home(mix, &word);
    run.target(piece);
    run.core(&theirs);
    run.commit();
    assert_eq!(used(&run), ["LV7", "LV14"], "the macro is not the solver's own");
    run.undo();
    run.target(piece + 1);
    run.core(&mine());
    run.commit();
    let other = used(&run);
    run.undo();
    let elsewhere = json::object([("piece", Value::Int(piece)), ("destination", Value::Int(a_neighbour(piece)))]);
    run.target(piece);
    run.done("target.current.set", elsewhere);
    run.commit();
    assert_eq!(used(&run), ["LV7", "LV14"], "the Target was another place, {other:?}");
    run.undo();
    // This one brings its piece home too, and another piece of the orbit away from home.
    let costly = [-mix, 5];
    let piece_of_it = comes_home(mix, &costly);
    assert!(loses_another(mix, &costly, piece_of_it));
    run.target(piece_of_it);
    run.core(&run.macro_of("costly", &costly));
    run.commit();
    assert_eq!(used(&run), ["LV7", "LV14"]);
    run.undo();
    run.target(piece);
    run.core(&mine());
    run.commit();
    assert_eq!(used(&run), ["LV7", "LV8", "LV14"]);
    run.undo();
    block(&run, piece);
    run.commit();
    assert_eq!(used(&run), ["LV7", "LV8", "LV10", "LV14"]);
    run.turn(&back(&few()));
    assert_eq!(used(&run), ["LV7", "LV8", "LV10", "LV14", "LV15"]);
    run.undo();

    let home = run.home.clone();
    run.stand.close().unwrap();
    drop(run);
    let run = program(&home);
    assert_eq!(used(&run), ["LV7", "LV8", "LV10", "LV14", "LV15"], "no solve is open");
    let list = run.list();
    assert!(!list.canonical().contains(r#""passed":true"#));
    for name in ["LV0", "LV1", "LV2", "LV3", "LV9", "LV13", "S1", "LJ1", "LJ6"] {
        assert_eq!(at(&level(&run, name), "used"), Value::Null, "{name}");
    }
}

/// One key commits a kept word at once: nobody looked at its preview, and a word is no macro.
#[test]
fn a_word_that_one_key_commits_was_not_looked_at() {
    let run = begun("one-key");
    let mix = mixed(&run);
    let block = text(&String::from_utf8(c600_tools::tool::named_word_block()).unwrap());
    let kept = [("record", text("word")), ("payload", ints(&[-mix])), ("provenance", block)];
    run.done("workspace.set", json::object(kept));
    run.target(comes_home(mix, &[-mix]));
    let draft = json::object([("record", text("word"))]);
    run.done("operation.preview.commit", json::object([("draft", draft)]));
    assert_eq!(used(&run), ["LV14", "LV15"]);
    assert_eq!(share(&run, "LV6"), (0, 1));
}

#[test]
fn jumble_off_counts_behind_turns_that_changed_the_puzzle() {
    let run = begun("off");
    let off = || {
        let revision = at(&run.stand.status(), "revision");
        run.stand.done("jumble.off", json::object([("revision", revision)]))
    };
    run.done("jumble.on", on(&run));
    off().unwrap();
    assert_eq!(used(&run), NOTHING);
    run.done("jumble.on", on(&run));
    let turn = |item: i64| {
        let revision = at(&run.stand.status(), "revision");
        let args = [("cap", Value::Int(0)), ("letter", Value::Int(item)), ("revision", revision)];
        run.done("jumble.twist.menu", json::object(args));
    };
    turn(3);
    run.undo();
    off().unwrap();
    assert_eq!(used(&run), NOTHING, "the turn was taken back");
    run.undo();
    // A turn of the menu that leaves every piece on the lattice, and not where it was.
    let legal = (1..200).find(|&item| {
        turn(item);
        off().is_ok() || {
            run.undo();
            false
        }
    });
    assert_eq!(used(&run), ["LJ5"], "{legal:?}");
    assert_eq!(share(&run, "LV2").1, legal.unwrap() + 1);
}

fn on(run: &Try) -> Value {
    json::object([("revision", at(&run.stand.status(), "revision"))])
}

/// Each share counts what it says it counts, and an undo that came late, or a second one of the same turn, is none of LV2's.
#[test]
fn a_share_counts_the_turns_and_commits_of_the_solver() {
    let run = begun("shares");
    twist(&run);
    run.undo();
    redo(&run);
    run.undo();
    assert_eq!(share(&run, "LV2"), (1, 1), "a turn counts once");
    twist(&run);
    assert_eq!(share(&run, "LV2"), (1, 2));
    std::thread::sleep(LATER);
    run.undo();
    assert_eq!(share(&run, "LV2"), (1, 2));
    redo(&run);
    run.undo();
    assert_eq!((share(&run, "LV2"), share(&run, "LV6"), share(&run, "LV4")), ((1, 2), (0, 0), (0, 0)));

    run.turn(&few());
    assert_eq!((share(&run, "LV6"), share(&run, "LV4")), ((1, 1), (0, 1)));
    let held = left_alone(&few());
    run.lock(&[held]);
    run.turn(&few());
    assert_eq!((share(&run, "LV6"), share(&run, "LV4")), ((2, 2), (1, 2)));
    run.lock(&[]);
    let none = || Value::Array(Vec::new());
    let holds = [("places", none()), ("pieces", none()), ("groups", none()), ("orbits", ints(&[held]))];
    let open = [("name", text("open")), ("holds", json::object(holds)), ("on", Value::Bool(false))];
    run.done("protection.layer.save", json::object(open));
    run.turn(&few());
    assert_eq!((share(&run, "LV6"), share(&run, "LV4")), ((3, 3), (1, 3)), "the layer is open");
    run.layer("mine", &[held], &[]);
    run.turn(&few());
    assert_eq!((share(&run, "LV6"), share(&run, "LV4")), ((4, 4), (2, 4)));
    run.undo();
    assert_eq!((share(&run, "LV2"), share(&run, "LV6"), share(&run, "LV4")), ((1, 2), (4, 4), (2, 4)));
}

/// A lock on an orbit that is not finished keeps nothing solved.
#[test]
fn a_lock_on_an_open_orbit_is_no_lock_on_a_solved_one() {
    let run = begun("open-orbit");
    mixed(&run);
    run.lock(&[left_alone(&few())]);
    run.turn(&few());
    assert_eq!(share(&run, "LV4"), (0, 1));
}

/// The number of LV13: pieces at home but turned, in the orbits whose pieces are all at home, and in no other ones.
#[test]
fn the_turned_pieces_of_the_open_solve_are_counted() {
    let turned_pieces = |letters: &[i64]| {
        let all: Vec<i64> = (0..c600_kernel::PIECES as i64).collect();
        let pieces = kernel().positions(&turned(&kernel().solved(), letters), &all).unwrap();
        let orbits = kernel().position_orbits();
        let open: BTreeSet<i32> = pieces.iter().filter(|p| !p.position_correct()).map(|p| orbits[p.piece]).collect();
        let held: Vec<_> = pieces.iter().filter(|p| p.position_correct() && !p.solved()).collect();
        (held.iter().filter(|p| !open.contains(&orbits[p.piece])).count() as i64, held.len() as i64)
    };
    let run = begun("turned");
    let count = || at(&level(&run, "LV13"), "share/count").as_i64().unwrap();
    assert_eq!(count(), 0);
    // Two pieces of one orbit are turned where they stand.
    let word = [4, 5, -4, -5];
    run.turn(&word);
    let (counted, all) = turned_pieces(&word);
    assert!(counted > 0);
    assert_eq!(count(), counted);
    let more = (1..=1200).map(|turn| [&word[..], &[turn]].concat());
    let more =
        more.take(50).find(|word| turned_pieces(word).0 < turned_pieces(word).1).expect("a piece in an open orbit");
    run.turn(&more[word.len()..]);
    assert_eq!(count(), turned_pieces(&more).0, "{counted} of {all}");
}

/// M13: nothing of a practice copy counts, whatever is done there.
#[test]
fn a_practice_copy_marks_nothing() {
    let run = begun("copy");
    run.open("LV14");
    run.macro_of("mine", &WORD);
    twist(&run);
    run.undo();
    run.turn(&back(&few()));
    assert!(untouched(&run));
    assert_eq!(at(&level(&run, "LV13"), "share"), Value::Null, "no solve of the solver's own is open");
    run.stand.close().unwrap();
    run.stand.resume(&run.home.join("LV14")).unwrap();
    twist(&run);
    run.undo();
    assert!(untouched(&run));
}

/// M13 and M16: a measured run has no such marks. Who judges it reads its own record.
#[test]
fn a_measured_run_marks_nothing() {
    let home = begun("measured").home.clone();
    let run = program(&home);
    let before = kept(&run);
    let folder = run.home.join("run");
    std::fs::create_dir(&folder).unwrap();
    let (to, menu) = (folder.to_str().unwrap(), stand::menu());
    let menu = menu.to_str().unwrap();
    // SAFETY: the texts live through the call.
    let code = unsafe {
        let ((to, len), (menu, menu_len)) = ((to.as_ptr(), to.len()), (menu.as_ptr(), menu.len()));
        let none = std::ptr::null_mut();
        m6h_open_session(run.stand.host, M6H_PUZZLE_JUMBLE_OFF, to, len, menu, menu_len, std::ptr::null(), 0, none)
    };
    run.stand.must(code);
    run.macro_of("mine", &WORD);
    twist(&run);
    assert!(untouched(&run));
    assert_eq!(at(&level(&run, "LV13"), "share"), Value::Null);
    run.stand.close().unwrap();
    assert_eq!(kept(&run), before);
}

/// Turns that move pieces of some orbits only: those that make the start of LV14.
fn few() -> Vec<i64> {
    turns_of("LV14")
}

fn turns_of(level: &str) -> Vec<i64> {
    let source = include_str!("../src/bin/c600-k2-lessons/turns.rs");
    let at = source.find(&format!("\"{level}\"")).expect("the maker's turns");
    let list = source[at..].split_once('[').unwrap().1.split_once(']').unwrap().0;
    list.split(',').map(|turn| turn.trim().parse().unwrap()).collect()
}

/// M13 and M15: what somebody else did in a solve is theirs, also when it is opened here, and only what is done from then on
/// is this solver's. Opening and closing it writes nothing anew.
#[test]
fn another_persons_solve_marks_nothing_and_is_read_without_a_trace() {
    let theirs = begun("theirs");
    let mix = mixed(&theirs);
    theirs.macro_of("mine", &[-mix]);
    twist(&theirs);
    theirs.undo();
    theirs.turn(&[-mix]);
    assert_eq!(used(&theirs), ["LV7", "LV14", "LV15"]);

    let here = begun("here");
    twist(&here);
    here.stand.close().unwrap();
    let before = kept(&here);
    twist(&theirs);
    theirs.stand.close().unwrap();
    here.stand.resume(&theirs.home.join("solve")).unwrap();
    here.undo();
    assert!(
        used(&here).is_empty() && share(&here, "LV2") == (0, 1),
        "their turn was taken back, and it was none of ours"
    );
    here.stand.close().unwrap();
    here.stand.resume(&theirs.home.join("solve")).unwrap();
    here.stand.close().unwrap();
    assert_eq!(kept(&here), before);
    here.stand.resume(&theirs.home.join("solve")).unwrap();
    here.undo();
    assert!(used(&here).is_empty(), "an undo of what was there before is no use of anything");
    here.macro_of("other", &WORD);
    assert_eq!(used(&here), ["LV7"]);
}

/// M13: a solve that began with an imported log stays another person's, also when its last turns are made here.
#[test]
fn a_solve_from_an_imported_log_marks_nothing() {
    let run = begun("log");
    let docs = run.home.join("docs");
    std::fs::create_dir_all(&docs).unwrap();
    run.stand.open_folder(&docs).unwrap();
    let file = format!("{}/it.c600log", word(&run.stand.answer(), "folder"));
    let mix = mixed(&run);
    let args = [("history", text("session")), ("format", text("c600log")), ("destination", text(&file))];
    run.done("file.log.export", json::object(args));
    let check = at(&run.done("file.log.check", json::object([("file", text(&file))])), "value");
    let checked = json::object([("file", text(&file)), ("sha256", at(&check, "sha256"))]);
    run.turn(&[4, 5, -4, -5]);
    let count = || at(&level(&run, "LV13"), "share");
    assert_ne!(count(), Value::Null, "the solve is the solver's own");
    let shares = || COUNTED.map(|name| share(&run, name));
    let before = shares();
    run.done("file.log.import", json::object([("checked", checked), ("confirm", Value::Bool(true))]));
    assert_eq!(count(), Value::Null, "what stands there is another person's");
    run.turn(&[-mix]);
    twist(&run);
    run.undo();
    assert_eq!((used(&run), shares()), (NOTHING.to_vec(), before));
    assert_eq!(count(), Value::Null);
    run.stand.done("session.new", json::object([])).unwrap_err();
}

/// M13: a recording that is played turns nothing and saves no macro by itself. It waits for the solver's hand there.
#[test]
fn a_played_recording_marks_nothing() {
    let run = begun("played");
    run.done("recording.start", json::object([("name", text("r"))]));
    twist(&run);
    run.done("recording.stop", json::object([("recording", text("r"))]));
    let (head, after) = (run.head(), run.stand.latest());
    let (answer, _) = run.stand.send("recording.play", &json::object([("recording", text("r"))])).unwrap();
    let ended = run.stand.ended(&word(&answer, "command"), after, Duration::from_millis(500));
    assert_eq!(ended.map(|receipt| word(&receipt, "status")).as_deref(), Some("completed"));
    let recordings = at(&run.stand.documents().unwrap(), "recordings");
    assert_eq!(at(&recordings.as_array().unwrap()[0], "steps"), Value::Int(1), "the turn is in it");
    assert_eq!((share(&run, "LV2"), run.head()), ((0, 1), head));
}

/// M14: a program that was killed has written the marks at once, and what it had only counted is read again, once, when the
/// solve is opened by this solver, and never by another one.
#[test]
fn a_killed_program_loses_nothing_and_counts_nothing_twice() {
    let run = begun("killed");
    let home = run.home.clone();
    twist(&run);
    run.macro_of("mine", &WORD);
    twist(&run);
    run.undo();
    run.turn(&WORD);
    let text = String::from_utf8(kept(&run)).unwrap();
    drop(run);
    assert!(text.contains(r#""LV2":{"of":1,"times":0}"#) && text.contains(r#""used":["LV7"]"#), "{text}");
    let other = program(&folder("other"));
    other.stand.resume(&home.join("solve")).unwrap();
    assert!(untouched(&other));
    twist(&other);
    other.undo();
    other.turn(&WORD);
    other.stand.close().unwrap();
    for _ in 0..2 {
        let run = again(&home);
        assert_eq!((used(&run), share(&run, "LV2"), share(&run, "LV6")), (vec!["LV7"], (1, 2), (1, 1)));
        run.stand.close().unwrap();
    }
}

/// M14: the keys' worker dies with the solve. What it still did is read when the solve is opened again, whatever is opened
/// before, and nothing is counted twice.
#[test]
fn a_solve_that_went_with_the_worker_loses_nothing() {
    // Another solve, longer than this one will be, whose clock a killed program left running: its opening acts by itself.
    let other = begun("longer");
    (0..40).for_each(|_| twist(&other));
    other.done("session.timer.start", json::object([]));
    let longer = other.home.join("solve");
    drop(other);
    let run = begun("worker");
    run.done("jumble.on", on(&run));
    // So many turns are a long way back, which the worker goes.
    const TURNS: i64 = 14;
    for turn in 0..TURNS {
        let revision = at(&run.stand.status(), "revision");
        let args = [("cap", Value::Int(turn % 2 * 5)), ("letter", Value::Int(1)), ("revision", revision)];
        run.done("jumble.twist.menu", json::object(args));
    }
    // SAFETY: a live handle, here and below.
    unsafe { (*run.stand.host).watch_acts(Arc::new(|now| assert!(now != ActStep::Written, "a test ends the worker"))) };
    let status = run.stand.status();
    let expect = json::object([("opening", at(&status, "opening"))]).canonical();
    let hint = [("order", at(&status, "mechanical/undo/order")), ("target", Value::Int(3))];
    let args = json::object([("hint", json::object(hint))]).canonical();
    let (row, mut ticket) = ("session.rollback", 0);
    let ((at_row, row), (at_args, args), (at_expect, expect)) =
        ((row.as_ptr(), row.len()), (args.as_ptr(), args.len()), (expect.as_ptr(), expect.len()));
    // SAFETY: readable bytes and writable answers.
    run.stand
        .must(unsafe { m6h_act(run.stand.host, at_expect, expect, at_row, row, at_args, args, &mut 0, &mut ticket) });
    assert_ne!(ticket, 0, "the worker has it");
    let mut answer = M6hKeyAnswer::default();
    while answer.ticket == 0 {
        // SAFETY: a live handle and a writable answer.
        unsafe { m6h_key_poll(run.stand.host, &mut answer) };
    }
    assert_eq!(answer.code, M6H_E_SESSION);
    unsafe { (*run.stand.host).watch_acts(Arc::new(|_| ())) };
    let open = || {
        let file = json::parse(&kept(&run)).unwrap();
        at(&file, "open").as_array().unwrap().iter().map(|open| at(open, "read").as_i64().unwrap()).collect::<Vec<_>>()
    };
    let read = open();
    assert_eq!(read.len(), 1);
    run.stand.resume(&longer).unwrap();
    run.stand.close().unwrap();
    assert_eq!(open(), read, "nobody has read the rest");
    run.stand.resume(&run.home.join("solve")).unwrap();
    // The way back stands in the history, and the last turns were made just before it.
    let (undone, of) = share(&run, "LV2");
    assert!(undone > 0 && of == TURNS, "{undone} of {of}");
    run.stand.close().unwrap();
    assert_eq!(open(), Vec::<i64>::new());
}

/// M14: what was counted and never asked for is there after a usual end.
#[test]
fn a_closed_solve_has_written_its_shares() {
    let run = begun("closed");
    twist(&run);
    run.undo();
    run.stand.close().unwrap();
    let home = run.home.clone();
    drop(run);
    let run = program(&home);
    assert_eq!(share(&run, "LV2"), (1, 1));
    assert!(String::from_utf8(kept(&run)).unwrap().contains(r#""open":[]"#));
}

/// M16: the marks and shares lie with the settings alone, and a solve is the same with them and without.
#[test]
fn nothing_of_it_lies_in_a_solve() {
    let run = begun("apart");
    run.macro_of("mine", &WORD);
    let status = run.stand.status();
    run.list();
    assert_eq!(run.stand.status(), status);
    run.stand.close().unwrap();
    let mut open = vec![run.home.join("solve")];
    while let Some(folder) = open.pop() {
        for entry in std::fs::read_dir(folder).unwrap() {
            let at = entry.unwrap().path();
            assert!(!at.file_name().unwrap().to_str().unwrap().contains("lesson"));
            if at.is_dir() {
                open.push(at);
            } else {
                let bytes = std::fs::read(&at).unwrap();
                assert!(!bytes.windows(3).any(|three| three == b"LV7"), "{at:?}");
            }
        }
    }
}

/// M18: with a file that this version cannot write, every command does what it always does, and the list says why nothing
/// lasts.
#[test]
fn a_file_that_cannot_be_written_stops_no_command() {
    let home = folder("fault");
    std::fs::create_dir_all(home.join("user")).unwrap();
    let later = br#"{"format":"magic600-lesson-uses","version":2}"#;
    std::fs::write(home.join("user/lesson-uses.json"), later).unwrap();
    let run = program(&home);
    run.stand.create(&home.join("solve"), false);
    run.macro_of("mine", &WORD);
    twist(&run);
    run.undo();
    let list = run.list();
    assert!(word(&list, "marks/fault").contains("later version"), "{}", at(&list, "marks").canonical());
    assert!(list.canonical().contains(r#""used":true"#), "it is known while the program runs");
    run.stand.close().unwrap();
    assert_eq!(kept(&run), later);
}

/// M14: a damaged file is kept aside, what this program knows is written anew, and the list says it once.
#[test]
fn a_damaged_file_is_told_once_and_loses_nothing() {
    let run = begun("damaged");
    run.macro_of("mine", &WORD);
    assert_eq!(used(&run), ["LV7"]);
    std::fs::write(run.home.join("user/lesson-uses.json"), b"{").unwrap();
    let list = run.list();
    assert!(word(&list, "marks/line").contains("lesson-uses.set-aside-1.json"));
    assert_eq!(at(&run.list(), "marks/line"), Value::Null);
    assert_eq!(used(&run), ["LV7"]);
}

fn review(run: &Try, part: &str) -> Value {
    run.ask(&json::object([("review", text(part))])).unwrap()
}

/// M17: a macro that came from a file, or that a program made, is none that the learner built.
#[test]
fn the_review_page_has_no_macro_of_another_maker() {
    let run = Try::new("LV7");
    a_programs_macro(&run);
    // A word of their own: the program's stays the program's when it is typed again.
    let word = [3, 4, -3, -4];
    run.imported("theirs", &word);
    let star = json::object([("record", text("macro/mine")), ("version", Value::Int(1))]);
    let orbits = ints(&orbits_of(&word));
    let answer = json::object([("macro", star), ("orbits", orbits), ("three_cycle", Value::Bool(false))]);
    assert_eq!(run.missing(answer), NOTHING);
    assert_eq!(run.made("LV7"), [("macro".to_owned(), "mine".to_owned())]);
}

/// M17: the page shows what the learner made in the copy until they passed the level, and keeps it when the copy is gone.
#[test]
fn the_review_page_keeps_what_was_made_in_a_copy() {
    let run = Try::new("LV7");
    run.macro_of("star", &WORD);
    assert!(!run.undone().is_empty());
    assert_eq!(run.made("LV7"), [], "the level is not passed");
    let orbits = orbits_of(&WORD);
    let star = json::object([("record", text("macro/star")), ("version", Value::Int(1))]);
    let answer = json::object([("macro", star), ("orbits", ints(&orbits)), ("three_cycle", Value::Bool(false))]);
    assert_eq!(run.missing(answer), NOTHING);
    run.macro_of("later", &WORD);
    let star = vec![("macro".to_owned(), "star".to_owned())];
    assert_eq!(run.made("LV7"), star);
    assert!(untouched(&run), "a copy is no use of the skill");
    let home = run.home.clone();
    run.stand.close().unwrap();
    drop(run);
    std::fs::remove_dir_all(home.join("LV7")).unwrap();
    let run = program(&home);
    assert_eq!(run.made("LV7"), star);
    let page = review(&run, "L3");
    assert_eq!(at(&page, "passed"), Value::Bool(false));
    assert_eq!((word(&page, "name"), word(&page, "next/part")), ("Buffers and stars".to_owned(), "L4".to_owned()));
    assert!(word(&page, "next/says").starts_with("The next part adds "));
    // No turn stands on the page or in what it is read from.
    let all = [page.canonical(), String::from_utf8(kept(&run)).unwrap()].concat();
    assert!(!all.contains("1,2,-1,-2") && !all.contains("letters") && !all.contains("word"), "{all}");
}

/// M17: the things of the start are not the learner's: the lock and the layer that they closed are.
#[test]
fn the_review_page_has_each_kind_of_thing_and_none_of_the_start() {
    let run = Try::new("LV4");
    run.lock(&[12]);
    run.refused("twist.apply", rotation(3), "orbit_would_move");
    run.layer("solved", &[12], &[]);
    assert_eq!(run.undone(), NOTHING);
    let pair = |kind: &str, name: &str| (kind.to_owned(), name.to_owned());
    assert_eq!(run.made("LV4"), [pair("lock", "solved"), pair("locked_orbit", "12")]);
    assert_eq!(run.made("LV3"), []);

    let run = Try::new("LV14");
    run.turn(&back(&few()));
    assert_eq!(run.undone(), NOTHING);
    let orbits = orbits_of(&few()).into_iter().map(|orbit| pair("finished_orbit", &orbit.to_string()));
    assert_eq!(run.made("LV14"), orbits.collect::<Vec<_>>(), "the others were finished at the start");
}

#[test]
fn every_part_and_branch_has_its_page_and_nothing_else_has() {
    let run = program(&folder("pages"));
    for (part, next) in [("L1", "L2"), ("L2", "L3"), ("L3", "L4"), ("L4", "L5"), ("L5", "L6")] {
        let page = review(&run, part);
        assert_eq!((word(&page, "part"), word(&page, "next/part")), (part.to_owned(), next.to_owned()));
    }
    for last in ["L6", "jumble", "language"] {
        assert_eq!(at(&review(&run, last), "next"), Value::Null);
    }
    for odd in [r#"{"review":"L7"}"#, r#"{"review":1}"#, r#"{"review":"L1","read":"list"}"#] {
        let broken = run.ask(&json::parse(odd.as_bytes()).unwrap()).unwrap_err();
        assert_eq!(broken.0, c600_shell_host::M6H_E_INVALID_ARGUMENT);
    }
    assert!(!run.home.join("user/lesson-uses.json").exists(), "a look writes nothing");
}
