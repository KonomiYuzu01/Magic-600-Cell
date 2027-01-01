//! No doubled stretches or lost pauses, no implicit starts, no disturbance of
//! play, no time across solves, no time in completion or its record.
//!
//! What must never happen where a step leaves the solve (K2):
//!
//! - The time stands still in a solve that a refused step did not leave: a reset that a locked orbit refuses, or a way
//!   back that ends at a lock which goes only with the solver's word.
//! - A refused step leaves anything else behind it: a journal entry, a turn, another place in the history, another lock.
//! - A step that goes through leaves the time running, or gives one solve the other's seconds.
use super::*;

const START: &str = "session.timer.start";
const PAUSE: &str = "session.timer.stop";
const REPORT: &str = "session.report";

thread_local! {
    static SECONDS: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
    static DAY: std::cell::Cell<u64> = const { std::cell::Cell::new(1) };
}

struct Watch;
impl c600_command::Clock for Watch {
    fn now(&self) -> Duration {
        Duration::from_secs(SECONDS.get())
    }
}

fn timed() -> Solve {
    watched(Solve::new())
}

fn watched(mut f: Solve) -> Solve {
    f.layer.set_clock(Box::new(Watch));
    f.layer.set_wall_clock(|| SystemTime::UNIX_EPOCH + Duration::from_secs(86400 * DAY.get()));
    f
}

/// The solve as an earlier build kept it, where locks stand among the turns.
fn older(f: &Solve) -> Solve {
    let mut store = f.layer.store().clone();
    store.log.iter_mut().for_each(|action| action.history = None);
    let layer = open(store);
    assert_eq!(layer.recovery(), None);
    watched(Solve::over(layer))
}

fn check(f: &Solve, seconds: Option<u64>, running: bool, interrupted: bool) {
    let time = f.layer.solve_time();
    assert_eq!(time.get("seconds"), Some(&seconds.map_or(Value::Null, number)));
    assert_eq!(time.get("running"), Some(&Value::Bool(running)));
    assert_eq!(time.get("interrupted"), Some(&Value::Bool(interrupted)));
    assert_eq!(time.get("since").and_then(Value::as_str).is_some(), running);
    let report = f.layer.session_report();
    assert_eq!(report.get("time"), Some(&time));
    assert_eq!(report.get("entries"), Some(&number(f.layer.position().order)));
    assert_eq!(report.get("solve"), Some(&number(f.layer.completion().solve)));
    assert_eq!(report.get("puzzle"), Some(&text("jumble-off")));
    assert_eq!(report.as_object().unwrap().len(), 4);
}

#[test]
fn one_pause_even_when_the_answer_was_lost() {
    let mut f = timed();
    f.done(START, json::object([]));
    SECONDS.set(7);
    assert_eq!(f.done(START, json::object([])), 1);
    check(&f, Some(7), true, false);
    let pause = f.shell.prepare(&f.layer, PAUSE, json::object([])).unwrap();
    f.layer.store_mut().inject.push_back(Fate::Unknown);
    f.layer.store_mut().unknown_writes = true;
    assert_eq!(f.shell.send(&mut f.layer, pause.clone()).status, Status::UnknownOutcome);
    let mut f = f.reopened();
    assert!(landed(&f.shell.send(&mut f.layer, pause)));
    assert_eq!(f.done(PAUSE, json::object([])), 2);
    check(&f, Some(7), false, false);
}

#[test]
fn confirmed_seconds_survive_either_clock_change() {
    let mut f = timed();
    for (second, day) in [(12, 300), (33, 2)] {
        f.done(START, json::object([]));
        DAY.set(day);
        SECONDS.set(second);
        check(&f, Some(second), true, false);
        f.done(PAUSE, json::object([]));
        check(&f.reopened(), Some(second), false, false);
    }
    assert_eq!(f.reopened().layer.position().order, 4);
}

#[test]
fn no_start_at_open_turn_undo_or_wake() {
    let mut f = timed();
    assert_eq!(f.done(REPORT, json::object([])), 0);
    check(&f, None, false, false);
    f.turn(&[1]);
    check(&f, None, false, false);
    f.undo();
    check(&f, None, false, false);
    f.done(START, json::object([]));
    SECONDS.set(60);
    check(&f, Some(60), true, false);
    SECONDS.set(61);
    f.done(REPORT, json::object([]));
    check(&f, Some(0), false, true);
    f.done(PAUSE, json::object([]));
    assert!(f.layer.take_interruption());
    assert!(!f.layer.take_interruption());
    check(&f.reopened(), Some(0), false, false);
}

#[test]
fn timer_keeps_labels_history_preview_and_target() {
    let mut f = timed();
    f.done("orbit.switch", json::object([("orbit", number(33))]));
    f.done("target.current.set", json::object([("piece", number(364)), ("destination", number(431))]));
    f.save("here");
    f.done("orbit.switch", json::object([("orbit", number(30))]));
    f.desk_undo();
    let preview = f.preview(draft_args(&word(&star(33))));
    let here = |f: &Solve| {
        let next = |d| [f.layer.undo_hint(d), f.layer.desk_hint(d)].map(|hint| hint.map(|hint| hint.target));
        (f.digest(), next(Direction::Undo), next(Direction::Redo), f.layer.current_target().unwrap().current)
    };
    let before = here(&f);
    assert!(before.3);
    for row in [START, PAUSE] {
        f.done(row, json::object([]));
        assert_eq!(here(&f), before);
    }
    f.done("operation.execute", preview);
}

#[test]
fn a_mixing_and_its_undo_keep_two_totals() {
    let mut f = timed();
    f.done(START, json::object([]));
    SECONDS.set(8);
    let (mixed, _) = f.scramble(58);
    assert_eq!(f.layer.completion().solve, mixed);
    check(&f, Some(0), false, false);
    f.done(START, json::object([]));
    SECONDS.set(13);
    f.undo();
    check(&f, Some(8), false, false);
    f.step(Direction::Redo);
    check(&f.reopened(), Some(5), false, false);
    f.undo();
    check(&f.reopened(), Some(8), false, false);
}

#[test]
fn missing_is_unknown_and_the_record_never_reports_time() {
    let mut f = timed();
    let solve = f.layer.completion().solve;
    let before = f.layer.solve_record(solve).unwrap();
    let facts = f.layer.completion().facts;
    f.done(REPORT, json::object([]));
    check(&f.reopened(), None, false, false);
    f.done(START, json::object([]));
    f.done(PAUSE, json::object([]));
    assert_eq!(f.layer.solve_record(solve).unwrap(), before);
    assert_eq!(f.layer.completion().facts, facts);
    check(&f, Some(0), false, false);
}

/// Everything that a refused step must leave alone, with the time as it is read.
fn whole(f: &Solve) -> (String, Vec<Option<u64>>, Vec<usize>, u64, usize, Value) {
    let steps = [Direction::Undo, Direction::Redo].map(|way| f.layer.undo_hint(way).map(|hint| hint.target));
    let locks = f.layer.protected().orbits().to_vec();
    (f.digest(), steps.to_vec(), locks, f.layer.completion().solve, f.layer.store().log.len(), f.layer.solve_time())
}

fn way_back(f: &mut Solve, target: u64, confirm: bool) -> Receipt {
    let hint = f.layer.rollback_hint(target).expect("a place to go back to");
    f.press("session.rollback", json::object([("confirm", Value::Bool(confirm)), ("hint", hint.to_json())]))
}

fn reset(f: &mut Solve) -> Receipt {
    f.press("session.reset", json::object([("confirm", Value::Bool(true)), ("session", text("solve"))]))
}

/// The rows of the journal from the action `from` on.
fn rows(f: &Solve, from: usize) -> Vec<&str> {
    f.layer.store().log[from..].iter().map(|t| &*t.row).collect()
}

#[test]
fn a_refused_reset_stops_no_time() {
    let mut f = timed();
    let first = f.layer.completion().solve;
    f.turn(&star(20));
    f.done(START, json::object([]));
    SECONDS.set(9);
    f.lock(&[20]);
    let before = whole(&f);
    assert_eq!(refusal(&reset(&mut f)).code, "KN2:protection.orbit_would_move");
    assert_eq!(whole(&f), before);
    check(&f, Some(9), true, false);
    // The same reset goes through once nothing is locked, and stops the time of the solve that it ends.
    f.lock(&[]);
    SECONDS.set(11);
    let from = f.layer.store().log.len();
    assert!(landed(&reset(&mut f)));
    assert_eq!(rows(&f, from), [PAUSE, "session.reset"]);
    check(&f, Some(0), false, false);
    f.undo();
    assert_eq!(f.layer.completion().solve, first);
    check(&f.reopened(), Some(11), false, false);
}

/// The lock is a step of no history, so the way back does not let it go: it ends there, with the solver's word too, and
/// takes no time from the solve. Once the solver has let the lock go it leaves the solve.
#[test]
fn a_way_back_that_ends_at_a_lock_stops_no_time() {
    let mut f = timed();
    f.done(START, json::object([]));
    SECONDS.set(8);
    let (mixed, _) = f.scramble(58);
    let begun = f.digest();
    f.done(START, json::object([]));
    SECONDS.set(13);
    f.lock(&[20]);
    for confirm in [false, true] {
        let before = whole(&f);
        assert_eq!(refusal(&way_back(&mut f, 0, confirm)).code, "KN2:protection.orbit_would_move");
        assert_eq!(whole(&f), before);
        // A turn that lands before the refused step is a turn of this solve still.
        f.turn(&star(33));
        let from = f.layer.store().log.len();
        assert!(landed(&way_back(&mut f, 0, confirm)));
        assert_eq!(f.layer.rollback().map(|gesture| gesture.landed), Some(1));
        assert_eq!(rows(&f, from), ["session.rollback"]);
        assert_eq!((f.digest(), f.layer.completion().solve), (begun.clone(), mixed));
        assert_eq!(f.layer.protected().orbits(), [20]);
        check(&f, Some(5), true, false);
    }
    f.lock(&[]);
    let (from, of) = (f.layer.store().log.len(), f.layer.position().moves.undo as usize);
    SECONDS.set(15);
    assert!(landed(&way_back(&mut f, 0, false)));
    assert_eq!(rows(&f, from), [vec![PAUSE], vec!["session.rollback"; of]].concat());
    check(&f.reopened(), Some(8), false, false);
}

/// In an older journal the lock stands among the turns, and the way back lets it go with the solver's word alone.
#[test]
fn a_way_back_that_ends_before_the_solve_does_stops_no_time() {
    let mut f = timed();
    f.done(START, json::object([]));
    SECONDS.set(8);
    let (mixed, _) = f.scramble(58);
    let begun = f.digest();
    f.lock(&[20]);
    let mut f = older(&f);
    f.done(START, json::object([]));
    SECONDS.set(13);
    let before = whole(&f);
    // The first step lets the lock go, and nobody confirmed that.
    assert_eq!(refusal(&way_back(&mut f, 0, false)).code, code::CONFIRMATION_REQUIRED);
    assert_eq!(whole(&f), before);
    // A turn that lands before the refused step is a turn of this solve still.
    f.turn(&star(33));
    let from = f.layer.store().log.len();
    assert!(landed(&way_back(&mut f, 0, false)));
    assert_eq!(f.layer.rollback().map(|gesture| gesture.landed), Some(1));
    assert_eq!(rows(&f, from), ["session.rollback"]);
    assert_eq!((f.digest(), f.layer.completion().solve), (begun, mixed));
    check(&f, Some(5), true, false);
    // With the solver's word the way back leaves the solve: one stop, in front of the whole gesture, and two totals.
    let (from, of) = (f.layer.store().log.len(), f.layer.position().moves.undo as usize);
    SECONDS.set(15);
    assert!(landed(&way_back(&mut f, 0, true)));
    assert_eq!(rows(&f, from), [vec![PAUSE], vec!["session.rollback"; of]].concat());
    check(&f, Some(8), false, false);
    let forward = f.layer.store().log.iter().filter(|t| t.kind == TransactionKind::Commit).map(|t| t.order).next();
    assert_eq!(forward, Some(mixed));
    assert!(landed(&way_back(&mut f, mixed, true)));
    check(&f.reopened(), Some(7), false, false);
}
