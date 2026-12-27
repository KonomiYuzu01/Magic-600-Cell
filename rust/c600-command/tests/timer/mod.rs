//! No doubled stretches or lost pauses, no implicit starts, no disturbance of
//! play, no time across solves, no time in completion or its record.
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
    let mut f = Solve::new();
    f.layer.set_clock(Box::new(Watch));
    f.layer.set_wall_clock(|| SystemTime::UNIX_EPOCH + Duration::from_secs(86400 * DAY.get()));
    f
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
    f.undo();
    let preview = f.preview(draft_args(&word(&star(33))));
    let here = |f: &Solve| {
        let next = |d| f.layer.undo_hint(d).unwrap().target;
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
