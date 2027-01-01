//! The replay for a bar in the record pane, over the fake core (W8). The time is the test's own, so nothing here depends on
//! how fast the machine is. What needs no pane stands in `src/films/tests.rs`.
use super::*;
use c600_shell_host::films::{m6h_film_play, m6h_film_seek, m6h_film_stop};

/// A solve of six steps with eight positions: `KeyL` has two turns. A replay of seven seconds has one second for each way.
struct Bar {
    run: Run,
    start: Instant,
    /// The digest after each step.
    digests: Vec<String>,
}

const WAY: u32 = 7_000;
/// The step of each position.
const STEPS: [i64; 8] = [0, 1, 2, 3, 3, 4, 5, 6];

impl Bar {
    fn new(tag: &str, pane: bool) -> Bar {
        let run = Run::open(tag, M6H_PUZZLE_JUMBLE_OFF, pane);
        let mut digests = vec![run.live_digest()];
        for chord in ["KeyJ", "KeyK", "KeyL", "Shift+KeyJ", "KeyJ", "KeyK"] {
            run.press(chord);
            digests.push(run.live_digest());
        }
        let bar = Bar { run, start: Instant::now(), digests };
        bar.time(0);
        bar.run.set_two_panes();
        bar.run.open_record(ID, "record/0");
        if pane {
            bar.run.bind_pane(1, ID);
            bar.run.wait_drawn(ID, 0);
        }
        bar
    }

    fn time(&self, ms: u64) {
        unsafe { (*self.run.host).film_time(Some(self.start + Duration::from_millis(ms))) };
    }

    fn told(&self, code: i32) -> Value {
        self.run.ok(code);
        self.run.answer()
    }

    fn play(&self, millis: u32) -> Value {
        self.told(unsafe { m6h_film_play(self.run.host, ID.as_ptr(), ID.len(), millis) })
    }

    fn stop(&self) -> Value {
        self.told(unsafe { m6h_film_stop(self.run.host, ID.as_ptr(), ID.len()) })
    }

    fn seek(&self, what: u32, number: u64) -> i32 {
        unsafe { m6h_film_seek(self.run.host, ID.as_ptr(), ID.len(), what, number) }
    }

    /// The film's position, and whether a replay goes on.
    fn stands(&self) -> (i64, bool) {
        let state = self.run.film_state(ID);
        (number(&state, "position"), at(&state, &["playing"]) == &Value::Bool(true))
    }

    /// Some frames, all of them confirmed.
    fn frames(&self) {
        for _ in 0..5 {
            self.run.frame();
            self.run.confirm();
        }
    }
}

fn number(answer: &Value, key: &str) -> i64 {
    at(answer, &[key]).as_i64().unwrap_or_else(|| panic!("no number `{key}` in {}", answer.canonical()))
}

/// Rule 4, and the pace: each position has its time, and the replay ends on the last picture when a frame had it.
#[test]
fn a_replay_is_seen_from_its_first_picture_to_its_last() {
    let bar = Bar::new("replay-whole", true);
    let state = bar.play(WAY);
    assert_eq!(["positions", "steps", "step", "millis"].map(|key| number(&state, key)), [8, 6, 0, i64::from(WAY)]);
    for position in 0..8_i64 {
        bar.time(position as u64 * 1_000 + 500);
        let drawn = bar.run.wait_drawn(ID, position);
        let step = STEPS[position as usize];
        assert_eq!((number(&drawn, "step"), number(at(&drawn, &["drawn"]), "entry")), (step, step));
        // The first of the two turns of step 3 has a state of its own.
        let whole = at(&drawn, &["drawn", "digest"]) == &text_val(&bar.digests[step as usize]);
        assert_eq!(whole, position != 3, "position {position}");
    }
    assert_eq!(bar.stands(), (7, false));
    // It begins anew from its end, and a minute is its time when none is given.
    bar.time(20_000);
    assert_eq!(number(&bar.play(0), "millis"), 60_000);
    bar.run.wait_drawn(ID, 0);
    assert_eq!(bar.stands(), (0, true));
    bar.time(20_000 + 60_000 * 3 / 7 + 10);
    bar.run.wait_drawn(ID, 3);
}

/// Rule 2 in the pane: what a seek says is what the confirmed frame shows.
#[test]
fn a_seek_shows_the_step_that_it_says() {
    let bar = Bar::new("replay-seek", true);
    for (what, step) in [(0, 6), (0, 1), (1, 5), (0, 3), (1, 0), (1, 3), (0, 0), (0, 4)] {
        bar.run.ok(bar.seek(what, step));
        let state = bar.run.answer();
        assert_eq!((number(&state, "step"), at(&state, &["asked"])), (step as i64, &Value::Null));
        let drawn = bar.run.wait_drawn(ID, number(&state, "position"));
        assert_eq!(number(at(&drawn, &["drawn"]), "entry"), step as i64);
        assert_eq!(at(&drawn, &["drawn", "digest"]), &text_val(&bar.digests[step as usize]), "step {step}");
    }
    for (what, number) in [(0, 7), (1, 7), (2, 0), (0, u64::MAX)] {
        assert_eq!(bar.seek(what, number), M6H_E_INVALID_ARGUMENT, "{what}, {number}");
    }
    assert_eq!(bar.stands(), (5, false));
    for millis in [999, 3_600_001] {
        let code = unsafe { m6h_film_play(bar.run.host, ID.as_ptr(), ID.len(), millis) };
        assert_eq!((code, bar.stands().1), (M6H_E_INVALID_ARGUMENT, false));
    }
}

/// Rules 5 and 6: while the worker still makes a picture, frames go on and the replay stands at it. Then it passes over those
/// whose time is gone, and shows the next one.
#[test]
fn a_replay_waits_for_its_picture_and_no_frame_waits() {
    let bar = Bar::new("replay-slow", true);
    let (gate, pass) = clock::Gate::new();
    let first = AtomicBool::new(true);
    let held = move || {
        if first.swap(false, Ordering::AcqRel) {
            pass.block();
        }
    };
    unsafe { (*bar.run.host).watch_past(Some(Arc::new(held))) };
    let before = unsafe { (*bar.run.host).past_stats() }.builds;
    bar.play(WAY);
    bar.time(1_100);
    bar.run.frame();
    gate.wait_arrived("the picture of position 1 is being made");
    for ms in [2_000, 3_000, 5_900] {
        bar.time(ms);
        let frame = gate.check_call("a frame waited for a picture of the replay", || bar.run.frame());
        assert_eq!((frame.held, frame.panes), (0, 2));
        bar.run.confirm();
        assert_eq!(bar.stands(), (1, true), "it went on from a picture that nobody saw");
    }
    gate.release("a frame waited for a picture of the replay");
    bar.run.wait_drawn(ID, 5);
    bar.time(7_100);
    bar.run.wait_drawn(ID, 7);
    assert_eq!(bar.stands(), (7, false));
    let builds = unsafe { (*bar.run.host).past_stats() }.builds - before;
    assert_eq!(builds, 3, "positions 1, 5 and 7, each once");
}

/// Rule 3: after each way out of it nothing moves the picture any more, however long it takes.
#[test]
fn nothing_goes_on_after_the_end_of_a_replay() {
    for way in ["stop", "close", "view", "device", "session", "solve"] {
        let bar = Bar::new("replay-ends", true);
        bar.play(WAY);
        bar.time(2_100);
        bar.run.wait_drawn(ID, 2);
        assert_eq!(bar.stands(), (2, true));
        let host = bar.run.host;
        match way {
            "stop" => assert_eq!(at(&bar.stop(), &["playing"]), &Value::Bool(false)),
            "close" => bar.run.film_close(ID),
            "view" => drop(bar.run.invoke("view.close", &json::object([("view", text_val(ID))]))),
            "device" => {
                bar.run.fake().remove_device();
                assert_eq!(unsafe { m6h_frame(host, ptr::null_mut()) }, M6H_E_UNAVAILABLE);
                bar.run.ok(unsafe { m6h_recover(host) });
                bar.run.install();
            }
            "session" => unsafe { (*host).retire_session().unwrap() },
            _ => {
                let revision = unsafe { (*host).turns_for_test().revision_ref().unwrap() };
                let session = at(&revision, &["session"]).clone();
                let args = json::object([("session", session), ("confirm", Value::Bool(true))]);
                let reset = unsafe { (*host).turns_for_test().invoke("session.reset", args).unwrap() };
                assert!(matches!(reset.status, c600_command::Status::Committed(_)));
                bar.run.install();
            }
        }
        bar.time(3_600_000);
        if way == "session" {
            assert_ne!(unsafe { m6h_film_state(host, ID.as_ptr(), ID.len()) }, M6H_OK);
            continue;
        }
        bar.frames();
        if way == "stop" {
            assert_eq!(bar.stands(), (2, false));
            assert_eq!(number(at(&bar.run.film_state(ID), &["drawn"]), "position"), 2);
            continue;
        }
        assert_ne!(unsafe { m6h_film_state(host, ID.as_ptr(), ID.len()) }, M6H_OK, "{way}");
        assert_eq!((bar.run.frame().panes, bar.run.shim_mut().live_slots.len()), (1, 0), "{way}");
        // A record that is opened anew does not go on where the other one was.
        let source = if way == "solve" { "record/7" } else { "record/0" };
        bar.run.open_record(ID, source);
        bar.frames();
        assert_eq!(bar.stands(), (0, false), "{way}");
    }
}

/// Rules 1 and 6: while the record is read, its length is not told, and what needs it is refused at once.
#[test]
fn a_record_that_is_still_read_has_no_length() {
    let bar = Bar::new("replay-reads", true);
    bar.run.film_close(ID);
    let open = json::object([("view", text_val(ID)), ("source", json::object([("built_in", text_val("record/0"))]))]);
    bar.run.invoke("view.open", &open);
    let (gate, pass) = clock::Gate::new();
    unsafe { (*bar.run.host).watch_film(Some(Arc::new(move |_| pass.block()))) };
    bar.run.ok(unsafe { m6h_film_open(bar.run.host, ID.as_ptr(), ID.len()) });
    gate.wait_arrived("the record is being read");
    gate.check_call("a call waited for the record", || {
        let state = bar.run.film_state(ID);
        for key in ["position", "step", "positions", "steps"] {
            assert_eq!(at(&state, &[key]), &Value::Null, "{key}");
        }
        assert_eq!(bar.seek(0, 2), M6H_E_UNAVAILABLE);
        assert_eq!(bar.run.error(), "The record is still being read.");
        assert_eq!(unsafe { m6h_film_play(bar.run.host, ID.as_ptr(), ID.len(), 0) }, M6H_E_UNAVAILABLE);
        bar.run.frame();
    });
    gate.release("a call waited for the record");
    let until = Instant::now() + Duration::from_secs(60);
    while at(&bar.run.film_state(ID), &["status"]) != &text_val("ready") {
        assert!(Instant::now() < until);
        std::thread::sleep(Duration::from_millis(2));
    }
    assert_eq!(number(&bar.run.film_state(ID), "positions"), 8);
}

/// Without a pane that shows it, a replay goes by the clock, which the window asks with the state.
#[test]
fn a_replay_without_a_pane_goes_by_the_clock() {
    let bar = Bar::new("replay-blind", false);
    bar.play(WAY);
    for (ms, stands) in [(500, (0, true)), (3_200, (3, true)), (6_999, (6, true)), (7_000, (7, false))] {
        bar.time(ms);
        assert_eq!(bar.stands(), stands, "{ms}");
    }
}
