//! The lessons of the Jumble path in their practice copies (W9, `docs/progress/1.0/wiring-2/W9.md`): what must never happen.
//!
//! 1. A level is passed by a wrong value, by a part of the answers, by the values of another state or by words alone.
//! 2. A right answer is not seen, or the levels that begin at one state do not go on in one copy.
//! 3. A check says what would be right, changes the copy, or holds the window while it reads a jumbled state.
//! 4. LJ3: a turn that was checked, taken back or let go at another cap counts as one that was not checked, or what was let
//!    go at an earlier state counts.
//! 5. LJ4: a word that is no row of a list, or a part of one, counts as a repair, or a list with rows as one without.
//! 6. LJ5: an empty set counts, or a set that was checked in another state.
//!
//! What a start holds and shows is in `tests/lessons/mod.rs`. The values here come from the kernel's own readings of the
//! walk, made before these checks were written.

#[path = "../../tests/common/mod.rs"]
mod common;
#[allow(dead_code)]
#[path = "stage3/stand.rs"]
mod stand;
/// What the stand asks for a row of a research session. A lesson's own test asks it directly.
#[allow(dead_code)]
mod research {
    use super::{Broken, Stand, Value};

    pub fn is_research(_row: &str) -> bool {
        false
    }

    impl Stand {
        pub fn research_send(&self, row: &str, _args: &Value) -> Result<(Value, u64), Broken> {
            unreachable!("{row} is no row of a solve")
        }

        pub fn research_ended(&self, _row: &str, _answer: &Value) -> Option<Value> {
            None
        }
    }
}

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, OnceLock};
use std::time::Duration;

use c600_kernel::json::{self, Value};
use c600_kernel::{Derivation, Kernel, ProtectedSet, Snapshot};
use c600_shell_host::jumble::m6h_jumble_observe;
use c600_shell_host::lessons::m6h_lesson;
use c600_shell_host::lessons::table::lessons;
use c600_shell_host::m6h_slice_check;
use c600_shell_host::overlay::m6h_overlay_open;
use c600_shell_host::reads::{m6h_slice_release, m6h_slice_withdraw, ReadStep};
use stand::{at, checkout, path, text, word, Broken, Stand};

#[allow(dead_code)]
#[path = "lessons/copies.rs"]
mod copies;
use copies::*;

/// The open copy of `level`, in which later levels go on.
fn go_on(run: &mut Try, level: &'static str) {
    run.level = level;
}

fn open_levels(run: &Try) -> Vec<String> {
    at(&run.list(), "open").as_array().unwrap().iter().map(|level| level.as_str().unwrap().to_owned()).collect()
}

/// One turn of the jumbled puzzle, as a seat key commits it.
fn turn(run: &Try, cap: i64, item: i64) {
    let revision = at(&run.stand.status(), "revision");
    let args = [("cap", Value::Int(cap)), ("letter", Value::Int(item)), ("revision", revision)];
    run.done("jumble.twist.menu", json::object(args));
}

/// What a check says while `answer` is wrong, which never holds one of `right`.
fn says_nothing_of(run: &Try, answer: Value, right: &[&str]) {
    let asked = json::object([("check", text(run.level)), ("answer", answer)]);
    let told = loop {
        let told = run.ask(&asked).unwrap();
        if told.get("pending").is_none() {
            break told;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    };
    assert_eq!(at(&told, "passed"), Value::Bool(false));
    for point in at(&told, "points").as_array().unwrap() {
        let says = word(point, "says");
        assert!(!right.iter().any(|right| says.contains(right)), "{says}");
    }
}

fn members(fields: Vec<(&'static str, Value)>) -> Value {
    Value::Object(fields.into_iter().map(|(name, value)| (name.to_owned(), value)).collect())
}

/// An empty answer, the right one, and the right one with each part wrong or left out in turn.
fn only_all_of(run: &Try, right: &[(&'static str, Value)], wrong: impl Fn(&Value) -> Value) {
    let names: Vec<_> = right.iter().map(|(name, _)| *name).collect();
    assert_eq!(run.undone(), names);
    for (name, _) in right {
        let without = right.iter().filter(|(other, _)| other != name).cloned().collect();
        assert_eq!(run.missing(members(without)), [*name]);
        let changed =
            right.iter().map(|(other, value)| (*other, if other == name { wrong(value) } else { value.clone() }));
        assert_eq!(run.missing(members(changed.collect())), [*name]);
    }
    assert!(!run.marked(run.level));
}

/// The levels that go on in one copy of the walk's state.
const SHARED: [&str; 4] = ["LJ1", "LJ2", "LJ3", "LJ4"];

#[test]
fn lj1_and_lj2_read_one_jumbled_state() {
    let mut run = Try::new("LJ1");
    assert_eq!(open_levels(&run), SHARED);
    let numbers = |count, floor| [("count", Value::Int(count)), ("floor", Value::Int(floor))];
    // The window goes on while the state is read.
    let first = json::object([("check", text("LJ1")), ("answer", json::object(numbers(957, 81)))]);
    assert_eq!(at(&run.ask(&first).unwrap(), "pending"), Value::Bool(true));
    let other = |value: &Value| Value::Int(value.as_i64().unwrap() + 1);
    only_all_of(&run, &numbers(957, 81), other);
    says_nothing_of(&run, json::object([]), &["957", "81"]);
    assert_eq!(run.missing(json::object(numbers(957, 81))), NOTHING);

    go_on(&mut run, "LJ2");
    let says = |blocking, answers: [&str; 3]| {
        let [one, two, three] = answers.map(text);
        [("blocking", Value::Int(blocking)), ("covers_150", one), ("covers_91", two), ("covered_by_91", three)]
    };
    let right = says(27, ["yes", "no", "not defined"]);
    let other = |value: &Value| match value.as_str() {
        None => Value::Int(3),
        Some("yes") => text("no"),
        Some(_) => text("yes"),
    };
    only_all_of(&run, &right, other);
    says_nothing_of(&run, json::object([]), &["27", "yes", "Yes", "not defined"]);
    let swapped = says(27, ["yes", "not defined", "no"]);
    assert_eq!(run.missing(json::object(swapped)), ["covers_91", "covered_by_91"]);
    assert_eq!(run.missing(json::object(right)), NOTHING);

    // The numbers are those of the state now, not of the start.
    go_on(&mut run, "LJ1");
    turn(&run, 91, 3);
    assert_eq!(open_levels(&run), SHARED);
    assert_eq!(run.missing(json::object(numbers(957, 81))), ["count"]);
    run.undo();
    assert_eq!(run.missing(json::object(numbers(957, 81))), NOTHING);
}

/// An observation of the open solve, as the window asks for it until it is there.
fn observe(run: &Try, request: &[(&'static str, Value)]) -> Value {
    let request = members(request.to_vec()).canonical();
    loop {
        // SAFETY: a live handle and readable bytes.
        run.stand.must(unsafe { m6h_jumble_observe(run.stand.host, request.as_ptr(), request.len()) });
        let told = run.stand.answer();
        match word(&told, "state").as_str() {
            "pending" => std::thread::sleep(Duration::from_millis(2)),
            "complete" => return told,
            _ => panic!("{}", told.canonical()),
        }
    }
}

/// Holds the thread of the release checks before it reads anything, while it is shut.
#[derive(Clone, Default)]
struct Gate(Arc<(Mutex<bool>, Condvar)>);

impl Gate {
    fn on(run: &Try) -> Gate {
        let gate = Gate::default();
        let held = gate.clone();
        let watch = move |step: ReadStep| match step {
            ReadStep::Check(0) => {
                let (shut, turned) = &*held.0;
                let waits = Duration::from_secs(120);
                let (_held, late) = turned.wait_timeout_while(shut.lock().unwrap(), waits, |shut| *shut).unwrap();
                assert!(!late.timed_out(), "nobody opened the gate");
            }
            ReadStep::Ends => held.shut(false),
            _ => {}
        };
        // SAFETY: a live handle between two calls.
        unsafe { &mut *run.stand.host }.watch_reads(Arc::new(watch));
        gate
    }

    fn shut(&self, shut: bool) {
        *self.0 .0.lock().unwrap() = shut;
        self.0 .1.notify_all();
    }
}

/// The slices of a copy, as the window lets them go at the revision that it shows.
struct Slices<'a> {
    run: &'a Try,
    at: u64,
}

impl Slices<'_> {
    fn of(run: &Try) -> Slices<'_> {
        let nu = observe(run, &[("kind", text("nu"))]);
        Slices { run, at: at(&nu, "revision").as_i64().unwrap() as u64 }
    }

    fn let_go(&self, cap: u32, item: u64) {
        // SAFETY: a live handle.
        self.run.stand.must(unsafe { m6h_slice_release(self.run.stand.host, self.at, cap, item) });
    }

    fn take_back(&self) {
        // SAFETY: a live handle.
        self.run.stand.must(unsafe { m6h_slice_withdraw(self.run.stand.host) });
    }

    /// The check of the slice, if it is known.
    fn asked(&self, cap: u32, item: u64) -> Option<Value> {
        // SAFETY: a live handle.
        self.run.stand.must(unsafe { m6h_slice_check(self.run.stand.host, self.at, cap, item) });
        Some(self.run.stand.answer()).filter(|answer| at(answer, "status") != text("pending"))
    }

    fn checked(&self, cap: u32, item: u64) -> Value {
        loop {
            if let Some(check) = self.asked(cap, item) {
                return check;
            }
            std::thread::sleep(Duration::from_millis(2));
        }
    }
}

const NEXT_CAME: &str = "the next turn was let go before the check ended";

#[test]
fn lj3_counts_the_turns_that_the_kept_list_folds() {
    let run = Try::new("LJ3");
    assert_eq!(open_levels(&run), SHARED);
    let (gate, slices) = (Gate::on(&run), Slices::of(&run));
    let says = |count| [("unchecked", Value::Int(count)), ("why", text(NEXT_CAME))];
    let missing = |count| run.missing(json::object(says(count)));
    let options = at(&run.list(), "branches/0/levels/2/asks/1/options");
    assert!(options.as_array().unwrap().contains(&text(NEXT_CAME)), "{}", options.canonical());
    assert_eq!(run.undone(), ["deed", "unchecked", "why"]);
    // Items 12, 24 and 20 are of the first seat, 33 of the second.
    let cap = 91;

    // One whose check was read, and then one of which nothing is known yet: none was left behind.
    slices.let_go(cap, 12);
    assert_eq!(at(&slices.checked(cap, 12), "status"), text("ok"));
    gate.shut(true);
    slices.let_go(cap, 24);
    assert_eq!(missing(0), ["deed", "unchecked"]);
    assert_eq!(missing(1), ["deed", "unchecked"]);

    // Two that were passed by, and then one of another seat, which folds the third with them.
    slices.let_go(cap, 20);
    slices.let_go(cap, 20);
    slices.let_go(cap, 33);
    assert_eq!(missing(3), ["deed"], "the last two are of two seats");
    // One that is taken back leaves the row as it was and ends it.
    slices.take_back();
    slices.take_back();
    assert_eq!(missing(3), ["deed"]);
    slices.let_go(cap, 12);
    // At another cap nothing of this seat is passed by.
    slices.let_go(150, 24);
    assert_eq!(missing(1), ["deed"]);
    slices.let_go(150, 12);
    let right = says(1);
    for (name, value) in &right {
        let without = right.iter().filter(|(other, _)| other != name).cloned().collect();
        assert_eq!(run.missing(members(without)), [*name]);
        let wrong = value.as_i64().map_or(text("the turns are blocked"), |n| Value::Int(n + 1));
        let changed = right.iter().map(|(other, value)| (*other, if other == name { &wrong } else { value }.clone()));
        assert_eq!(run.missing(members(changed.collect())), [*name]);
    }
    assert!(!run.marked("LJ3"));
    says_nothing_of(&run, json::object([]), &["1", "before the check ended"]);

    // The last one is checked as ever.
    gate.shut(false);
    assert_eq!(at(&slices.checked(150, 12), "letter_cap"), Value::Int(150));
    slices.take_back();
    // One that is only asked about, as the check of a whole seat does for each of its turns, was not let go.
    gate.shut(true);
    assert_eq!(slices.asked(150, 24), None);
    assert_eq!(slices.asked(150, 20), None);
    assert_eq!(missing(1), NOTHING);
    slices.let_go(150, 24);
    assert_eq!(slices.asked(150, 20), None);
    slices.let_go(150, 12);
    assert_eq!(missing(1), NOTHING, "the turn before it was let go, the one between was asked about");
    slices.let_go(150, 20);
    assert_eq!(missing(2), NOTHING);
    // A turn that is taken back stops its own check, and no row is made of it.
    slices.take_back();
    assert_eq!(slices.asked(150, 24), None);
    slices.take_back();
    assert_eq!(missing(2), NOTHING);
    gate.shut(false);
    assert_eq!(at(&slices.checked(150, 24), "letter_cap"), Value::Int(150));

    // At another state there is no such row any more.
    turn(&run, 91, 3);
    assert_eq!(missing(2), ["deed", "unchecked"]);
    run.undo();
    assert_eq!(missing(2), ["deed", "unchecked"]);
    let slices = Slices::of(&run);
    gate.shut(true);
    slices.let_go(cap, 12);
    slices.let_go(cap, 24);
    slices.let_go(cap, 20);
    assert_eq!(missing(2), NOTHING);
    gate.shut(false);
}

/// The repair list at `cap`, as it is complete.
fn repairs(run: &Try, cap: i64) -> Value {
    let revision = at(&run.stand.status(), "revision");
    let args = [("snapshot", revision), ("cap", Value::Int(cap)), ("max_chunk", Value::Int(8))];
    let list = at(&run.done("jumble.repair.list", json::object(args)), "value");
    assert_eq!(at(&list, "status"), text("completed"));
    list
}

/// Previews and commits a word of items at caps, as the window does.
fn commit(run: &Try, word: &[(i64, i64)]) {
    let letter = |&(cap, item): &(i64, i64)| {
        json::object([("cap", Value::Int(cap)), ("letter", at(&of_cap(cap, item as u32), "rotation"))])
    };
    let letters = Value::Array(word.iter().map(letter).collect());
    run.done("operation.preview", json::object([("draft", json::object([("letters", letters)]))]));
    run.stand.present();
    let id = at(&run.stand.preview_state(), "preview").as_i64().unwrap() as u64;
    // SAFETY: a live handle.
    run.stand.must(unsafe { c600_shell_host::preview::m6h_preview_result(run.stand.host, id) });
    let args = at(&run.stand.answer(), "value/commit_args");
    std::thread::sleep(Duration::from_millis(260));
    run.done("jumble.word.commit", args);
}

#[test]
fn lj4_takes_a_row_of_a_list_whole() {
    let run = Try::new("LJ4");
    let says = |n, pairs| json::object([("n", Value::Int(n)), ("pairs", Value::Int(pairs))]);
    assert_eq!(run.undone(), ["deed", "n", "pairs"]);
    assert_eq!(run.missing(says(98048, 59)), ["deed", "pairs"]);
    // A list with rows tells nothing of one without.
    let list = repairs(&run, 91);
    let rows = at(&list, "rows").as_array().unwrap().to_vec();
    assert_eq!((rows.len(), at(&list, "coverage/pairs_tried")), (54, Value::Int(118)));
    assert_eq!(run.missing(says(98048, 118)), ["deed", "pairs"]);
    let empty = repairs(&run, 194);
    assert_eq!(at(&empty, "rows"), Value::Array(vec![]));
    assert_eq!(run.missing(says(98048, 118)), ["deed", "pairs"]);
    assert_eq!(run.missing(says(98048, 59)), ["deed"]);

    // A row with three turns: two of them are no repair, and neither is the whole in another order.
    let numbers = |row: &Value| -> Vec<i64> { row.as_array().unwrap().iter().filter_map(Value::as_i64).collect() };
    let row = rows.iter().map(numbers).find(|row| row[3] != 0).unwrap();
    let (x, d, y, z) = (row[0], row[1], row[2], row[3]);
    repairs(&run, 91);
    commit(&run, &[(91, x), (d, y)]);
    assert!(run.missing(says(98048, 59)).contains(&"deed".to_owned()));
    run.undo();
    repairs(&run, 91);
    commit(&run, &[(91, x), (d, y), (91, z)]);
    let n = 98048 + row[4];
    assert_eq!(run.missing(says(98048, 59)), ["n"]);
    says_nothing_of(&run, json::object([]), &[&n.to_string(), "59"]);
    assert_eq!(run.missing(says(n, 58)), ["pairs"]);
    assert_eq!(run.missing(says(n, 59)), NOTHING);
    // An undo takes no deed back, and N is that of the state now.
    run.undo();
    assert_eq!(run.missing(says(n, 59)), ["n"]);
    assert_eq!(run.missing(says(98048, 59)), NOTHING);
}

#[test]
fn lj5_reads_what_a_checked_set_would_do() {
    let run = Try::new("LJ5");
    assert_eq!(open_levels(&run), ["LJ5"]);
    let says = |before, after| [("before", Value::Int(before)), ("after", Value::Int(after))];
    let missing = |before, after| run.missing(json::object(says(before, after)));
    let check = |set: &[[i64; 2]]| {
        let set = Value::Array(set.iter().map(|pair| ints(pair)).collect());
        observe(&run, &[("kind", text("nu")), ("corrections", set)])
    };
    let count = |told: &Value, of: &str| at(told, &format!("result/{of}/nonzero")).as_array().unwrap().len() as i64;
    assert_eq!(run.undone(), ["deed"]);
    let now = observe(&run, &[("kind", text("nu"))]);
    assert_eq!(count(&now, "nu"), 2);
    assert_eq!(missing(2, 2), ["deed"]);
    check(&[[0, 0]]);
    assert_eq!(missing(2, 2), ["deed"], "a set of nothing");

    // Each set answers for itself, the newest one counts, and none of them has to be a good one.
    let other = check(&[[7, 3]]);
    let after = count(&other, "check");
    assert!(after > 0);
    assert_eq!(missing(2, after), NOTHING);
    check(&[[0, -1]]);
    assert_eq!(missing(2, after), ["after"]);
    says_nothing_of(&run, json::object([]), &["2", "zero"]);
    assert_eq!(missing(0, 2), ["before", "after"]);
    assert_eq!(missing(2, 0), NOTHING);

    // A set that is checked once more is the newest one again, though its numbers are known already.
    assert_eq!(count(&check(&[[7, 3]]), "check"), after);
    assert_eq!(missing(2, 0), ["after"]);
    assert_eq!(missing(2, after), NOTHING);
    check(&[[0, -1]]);

    // What was checked in another state is none of this one's, and this state's counts again when it is checked again.
    turn(&run, 91, 3);
    assert_eq!(missing(2, 0), ["deed"]);
    run.undo();
    observe(&run, &[("kind", text("nu"))]);
    check(&[[7, 3]]);
    assert_eq!(missing(2, after), NOTHING);
}
