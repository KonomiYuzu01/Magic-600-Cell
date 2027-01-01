use super::super::*;

fn text(s: &str) -> Value {
    Value::String(s.into())
}

fn open(view: &str, source: &str) -> Value {
    json::object([("view", text(view)), ("source", json::object([("built_in", text(source))]))])
}

fn close(view: &str) -> Value {
    json::object([("view", text(view))])
}

impl Run {
    fn record(&self, source: &str) {
        assert_eq!(self.told("view.open", &open("past", source)), Ok(("accepted".into(), None)));
    }

    fn mix(&self) {
        self.mix_turns(7);
    }

    fn mix_turns(&self, length: i64) {
        let args = json::object([("phase", text("Core")), ("length", Value::Int(length)), ("seed", Value::Int(42))]);
        self.invoke("session.scramble", &args).unwrap();
        let id = self.preview(c600_command::solving::draft_ref());
        self.pane(AFTER);
        self.shown();
        self.wait();
        committed(self.execute(id));
        self.install();
    }
}

use c600_shell_host::films::*;
use std::time::{Duration, Instant};

const ID: &str = "past";
type Call = unsafe extern "C" fn(*mut ShellHost, *const u8, usize) -> i32;

fn files(folder: &Path) -> std::collections::BTreeMap<PathBuf, Vec<u8>> {
    let mut image = std::collections::BTreeMap::new();
    for child in std::fs::read_dir(folder).unwrap() {
        let path = child.unwrap().path();
        if path.is_dir() {
            image.extend(files(&path));
            image.insert(path, vec![]);
        } else {
            // The session lock can be inspected but cannot be opened for reading.
            let bytes = if path.metadata().unwrap().len() == 0 { vec![] } else { std::fs::read(&path).unwrap() };
            image.insert(path, bytes);
        }
    }
    image
}

impl Run {
    fn call(&self, f: Call) -> i32 {
        // SAFETY: the fixture holds the live handle exclusively, ID is static.
        unsafe { f(self.host, ID.as_ptr(), ID.len()) }
    }
    fn ask(&self, f: Call) -> Value {
        self.ok(self.call(f));
        self.answer()
    }
    fn step(&self, n: u32) -> Value {
        self.ok(unsafe { m6h_film_at(self.host, ID.as_ptr(), ID.len(), n) });
        self.answer()
    }
    fn finish_film(&self) -> Value {
        let until = Instant::now() + Duration::from_secs(240);
        loop {
            let state = self.ask(m6h_film_state);
            if state.get("status") != Some(&text("pending")) {
                return state;
            }
            assert!(Instant::now() < until);
            std::thread::sleep(Duration::from_millis(2));
        }
    }
    fn play(&self) -> Value {
        self.ask(m6h_film_open);
        let state = self.finish_film();
        assert_eq!(state.get("why"), Some(&Value::Null), "{}", state.canonical());
        state
    }
    fn at(&self) -> Option<Picture> {
        unsafe { (*self.host).at(ID) }
    }
    fn labels(&self) -> Vec<i32> {
        unsafe { (*self.host).turns_for_test().state().unwrap().labels().to_vec() }
    }
    fn same(&self, labels: &[i32]) {
        let Some(Picture::Labels(actual)) = self.at() else { panic!("missing labels") };
        assert!(actual.as_ref() == labels);
    }
    fn held_film(&self) -> (std::sync::Weak<AtomicBool>, Arc<AtomicBool>) {
        let release = Arc::new(AtomicBool::new(false));
        let held = release.clone();
        let (sent, started) = channel();
        let here = std::thread::current().id();
        let owners = unsafe {
            (*self.host).watch_film(Some(Arc::new(move |stop| {
                sent.send(std::thread::current().id()).unwrap();
                let end = Instant::now() + Duration::from_secs(30);
                while !held.load(Ordering::Acquire) && !stop.load(Ordering::Acquire) {
                    assert!(Instant::now() < end);
                    std::thread::yield_now();
                }
            })))
        };
        self.ask(m6h_film_open);
        assert_ne!(started.recv_timeout(Duration::from_secs(15)).unwrap(), here);
        assert_eq!(owners.strong_count(), 2);
        (owners, release)
    }
}

#[test]
fn folder_and_live_controls_stay_put() {
    let run = Run::new(M6H_PUZZLE_JUMBLE_OFF);
    let start = run.labels();
    assert_eq!(run.press("KeyJ"), M6H_PRESS_COMMITTED);
    run.install();
    run.invoke("orbit.switch", &json::object([("orbit", Value::Int(33))])).unwrap();
    let target = json::object([("piece", Value::Int(364)), ("destination", Value::Int(431))]);
    run.invoke("target.current.set", &target).unwrap();
    let preview = run.first(false);
    let before = files(&run.folder);
    let read = |query: &str| {
        run.ok(unsafe { c600_shell_host::readings::m6h_solve_read(run.host, query.as_ptr(), query.len()) });
        let response = run.answer();
        assert_eq!(response.get("refused"), Some(&Value::Null));
        member(&response, &["value"]).clone()
    };
    let controls = || {
        let roles = read(r#"{"read":"solve.roles"}"#);
        assert_ne!(roles.get("target"), Some(&Value::Null));
        let history = read(r#"{"read":"history.page","history":"moves","limit":10,"before":null,"at":null}"#);
        (roles, history, read(r#"{"read":"macro.selected"}"#), read(r#"{"read":"draft.phases"}"#))
    };
    let initial = controls();
    let changes = || unsafe {
        let turns = (*run.host).turns_for_test();
        (turns.revision_ref().unwrap(), turns.pending(), turns.presses(), turns.state_digests().unwrap())
    };
    let current = changes();
    let last = run.labels();
    run.record("record/0");
    assert_eq!(number(&run.play(), &["calculated"]), 2);
    for i in [0, 1, 0] {
        let state = run.step(i);
        assert_eq!(number(&state, &["position"]), i as i64);
        assert_eq!(number(&state, &["entry"]), i as i64);
        run.same(if i == 0 { &start } else { &last });
    }
    let Some(Picture::Labels(picture)) = run.at() else { panic!() };
    let held = Arc::downgrade(&picture);
    drop(picture);
    run.ask(m6h_film_close);
    assert_eq!(held.strong_count(), 0);
    assert_eq!(changes(), current);
    assert_eq!(controls(), initial);
    assert!(run.labels() == last);
    assert!(files(&run.folder) == before);
    run.wait();
    committed(run.execute(preview));
}

#[test]
fn gestures_never_reach_the_puzzle() {
    let run = Run::new(M6H_PUZZLE_JUMBLE_OFF);
    let start = run.labels();
    run.press("KeyJ");
    run.install();
    run.record("record/0");
    let last = run.labels();
    run.press("KeyJ");
    run.install();
    let live = run.labels();
    assert!(live != last);
    assert_eq!(number(&run.play(), &["calculated"]), 2);
    run.step(1);
    run.same(&last);
    assert!(run.labels() == live);
    assert_eq!(unsafe { m6h_set_pane(run.host, 2, 3, 0, 0, 10, 10, 0) }, M6H_E_INVALID_ARGUMENT);
    let state = run.step(0);
    run.same(&start);
    for key in ["labels", "poses", "digest", "preview", "pick", "recipe", "macro", "letters", "revision", "token"] {
        assert!(state.get(key).is_none());
    }
    let basis = unsafe { (*run.host).turns_for_test().state().unwrap() };
    let word = kernel().word(&Numbers(0x600C_10D6).word(1)).unwrap();
    let Derivation::Derived(end) = kernel().derive(&basis, &word, &c600_kernel::ProtectedSet::none()).unwrap() else {
        panic!()
    };
    let n = run.first(false);
    run.wait();
    committed(run.execute(n));
    run.same(&start);
    assert!(run.labels() == end.state.labels());
}

#[test]
fn only_the_hand_and_only_after_mixing() {
    let run = Run::new(M6H_PUZZLE_JUMBLE_OFF);
    run.mix();
    let mixed = run.labels();
    assert_eq!(run.call(m6h_film_open), M6H_E_INVALID_ARGUMENT);
    run.record("record/2");
    let done = run.play();
    assert_eq!(number(&done, &["entry"]), 2);
    assert_eq!(number(&done, &["calculated"]), 1);
    run.same(&mixed);
    run.ask(m6h_film_close);
    run.record("record/0");
    assert_eq!(number(&run.play(), &["calculated"]), 1);
    run.same(kernel().solved().labels());
    for row in ["film.open", "film.state", "film.at", "film.close"] {
        assert!(run.invoke(row, &close(ID)).is_err());
    }
}

#[test]
fn record_continues_after_an_undone_reset() {
    let run = Run::new(M6H_PUZZLE_JUMBLE_OFF);
    assert_eq!(run.press("KeyJ"), M6H_PRESS_COMMITTED);
    run.install();
    let first = run.labels();
    let revision = unsafe { (*run.host).turns_for_test().revision_ref().unwrap() };
    let args = json::object([("session", member(&revision, &["session"]).clone()), ("confirm", Value::Bool(true))]);
    // This fixture opens a journal directly, without the window's folder inventory.
    let reset = unsafe { (*run.host).turns_for_test().invoke("session.reset", args).unwrap() };
    assert!(matches!(reset.status, c600_command::Status::Committed(_)));
    run.install();
    assert_eq!(run.press("Ctrl+KeyZ"), M6H_PRESS_OTHER);
    run.install();
    assert!(run.labels() == first);
    assert_eq!(run.press("KeyJ"), M6H_PRESS_COMMITTED);
    run.install();
    run.record("record/0");
    assert_eq!(number(&run.play(), &["calculated"]), 3);
    run.step(1);
    run.same(&first);
    assert_eq!(number(&run.step(2), &["entry"]), 4);
    run.same(&run.labels());
}

#[test]
fn record_continues_after_redoing_the_mix_without_showing_it() {
    let run = Run::new(M6H_PUZZLE_JUMBLE_OFF);
    run.mix();
    let mixed = run.labels();
    for key in ["Ctrl+KeyZ", "Ctrl+KeyY"] {
        assert_eq!(run.press(key), M6H_PRESS_OTHER);
        run.install();
    }
    assert!(run.labels() == mixed);
    assert_eq!(run.press("KeyJ"), M6H_PRESS_COMMITTED);
    run.install();
    run.record("record/2");
    assert_eq!(number(&run.play(), &["calculated"]), 2);
    run.same(&mixed);
    assert_eq!(number(&run.step(1), &["entry"]), 5);
    run.same(&run.labels());
}

#[test]
fn record_counts_positions_from_after_the_mix() {
    let run = Run::new(M6H_PUZZLE_JUMBLE_OFF);
    run.mix_turns(1800);
    let mixed = run.labels();
    let id = run.preview(letters(&[1, 2, 3]));
    run.pane(AFTER);
    run.shown();
    run.wait();
    committed(run.execute(id));
    run.install();
    run.record("record/2");
    let done = run.play();
    assert_eq!(number(&done, &["calculated"]), 4);
    assert_eq!(done.get("whole_steps"), Some(&Value::Bool(false)));
    run.same(&mixed);
    run.step(3);
    run.same(&run.labels());
}

#[test]
fn record_reports_omitted_turns_and_keeps_the_finish() {
    let run = Run::new(M6H_PUZZLE_JUMBLE_OFF);
    let moves: Vec<_> = (0..900).flat_map(|_| [1, -1]).collect();
    for part in [&moves[..1], &moves[1..]] {
        let id = run.preview(letters(part));
        run.pane(AFTER);
        run.shown();
        run.wait();
        committed(run.execute(id));
        run.install();
    }
    run.record("record/0");
    let done = run.play();
    assert_eq!(done.get("whole_steps"), Some(&Value::Bool(true)));
    assert_eq!(number(&done, &["calculated"]), 3);
    assert_eq!(number(&run.step(1), &["entry"]), 1);
    assert_eq!(number(&run.step(2), &["entry"]), 2);
    run.same(kernel().solved().labels());
}

#[test]
fn every_exit_releases_the_worker_and_storage() {
    for exit in ["view", "film", "device", "session", "solve"] {
        let run = Run::new(M6H_PUZZLE_JUMBLE_OFF);
        run.record("record/0");
        let (owners, _release) = run.held_film();
        match exit {
            "view" => assert_eq!(run.told("view.close", &close(ID)), Ok(("accepted".into(), None))),
            "film" => {
                run.ask(m6h_film_close);
            }
            "device" => {
                run.fake().remove_device();
                assert_eq!(unsafe { m6h_frame(run.host, ptr::null_mut()) }, M6H_E_UNAVAILABLE);
            }
            "session" => unsafe { (*run.host).retire_session().unwrap() },
            "solve" => run.mix(),
            _ => unreachable!(),
        }
        assert_eq!(owners.strong_count(), 0, "{exit}");
        assert!(run.at().is_none());
        assert_ne!(run.call(m6h_film_state), M6H_OK);
    }
}

#[test]
fn steps_never_wait_or_take_a_fifth_pane() {
    let run = Run::new(M6H_PUZZLE_JUMBLE_OFF);
    run.record("record/0");
    let (_, release) = run.held_film();
    assert_eq!(run.step(0).get("position"), Some(&Value::Null));
    assert_eq!(run.ask(m6h_film_state).get("status"), Some(&text("pending")));
    assert!(run.at().is_none());
    assert_eq!(unsafe { m6h_set_pane(run.host, 4, VIEW.0, 0, 0, 10, 10, 0) }, M6H_E_INVALID_ARGUMENT);
    assert!(!run.error().is_empty());
    run.frame();
    release.store(true, Ordering::Release);
    assert_eq!(number(&run.finish_film(), &["calculated"]), 1);
    assert_eq!(unsafe { m6h_film_at(run.host, ID.as_ptr(), ID.len(), 1) }, M6H_E_INVALID_ARGUMENT);
}

// Never: a record shows a step that was made after it was asked for, or a turn waits for a record.
#[test]
fn a_record_is_of_the_moment_that_it_was_asked_for() {
    let run = Run::new(M6H_PUZZLE_JUMBLE_OFF);
    let turn = || {
        assert_eq!(run.press("KeyJ"), M6H_PRESS_COMMITTED);
        run.install();
    };
    turn();
    turn();
    let then = run.labels();
    run.record("record/0");
    // One step before the film's thread starts, and two while it stands still.
    turn();
    let (_, release) = run.held_film();
    (0..2).for_each(|_| turn());
    assert_eq!(run.ask(m6h_film_state).get("status"), Some(&text("pending")));
    release.store(true, Ordering::Release);
    let done = run.finish_film();
    assert_eq!((done.get("why"), number(&done, &["calculated"])), (Some(&Value::Null), 3));
    assert_eq!(number(&run.step(2), &["entry"]), 2);
    run.same(&then);
    assert!(run.labels() != then);
    // Asked again, it has them all.
    assert_eq!(run.told("view.close", &close(ID)), Ok(("accepted".into(), None)));
    run.record("record/0");
    assert_eq!(number(&run.play(), &["calculated"]), 6);
    run.step(5);
    run.same(&run.labels());
}

// Never: what the solver does while a record is read changes it, or waits for it. They take steps back, go back to an
// earlier step, or turn Jumble on, each before the thread has looked at the journal and behind its back.
#[test]
fn a_record_stays_as_it_was_whatever_the_solve_does_meanwhile() {
    for way in ["takes back", "rolls back", "switches"] {
        let run = Run::new(M6H_PUZZLE_JUMBLE_OFF);
        let revision = || unsafe { (*run.host).turns_for_test().revision_ref().unwrap() };
        for _ in 0..3 {
            assert_eq!(run.press("KeyJ"), M6H_PRESS_COMMITTED);
            run.install();
        }
        let (then, before) = (run.labels(), revision());
        run.record("record/0");
        let (_, release) = run.held_film();
        match way {
            "takes back" => (0..2).for_each(|_| {
                assert_eq!(run.press("Ctrl+KeyZ"), M6H_PRESS_OTHER);
                run.install();
            }),
            "rolls back" => {
                let back = [("order", Value::Int(3)), ("target", Value::Int(1))];
                committed(run.told("session.rollback", &json::object([("hint", json::object(back))])));
                run.install();
            }
            _ => {
                committed(run.told("jumble.on", &json::object([("revision", revision())])));
                run.install();
            }
        }
        assert!(revision() != before, "{way}: nothing was done meanwhile");
        assert_eq!(run.ask(m6h_film_state).get("status"), Some(&text("pending")), "{way}");
        release.store(true, Ordering::Release);
        let done = run.finish_film();
        assert_eq!((done.get("why"), number(&done, &["calculated"])), (Some(&Value::Null), 4), "{way}");
        assert_eq!(number(&run.step(3), &["entry"]), 3, "{way}");
        run.same(&then);
    }
}

// Never: a record of steps that the solve's folder does not hold.
#[test]
fn a_record_of_steps_that_the_folder_lost_says_so() {
    for lost in ["one step", "the journal"] {
        let run = Run::new(M6H_PUZZLE_JUMBLE_OFF);
        let journal = run.folder.join("journal");
        assert_eq!(run.press("KeyJ"), M6H_PRESS_COMMITTED);
        run.install();
        let one = std::fs::read(&journal).unwrap();
        assert_eq!(run.press("KeyJ"), M6H_PRESS_COMMITTED);
        run.install();
        run.record("record/0");
        match lost {
            "one step" => std::fs::write(&journal, one).unwrap(),
            _ => std::fs::remove_file(&journal).unwrap(),
        }
        run.ask(m6h_film_open);
        let done = run.finish_film();
        assert_eq!(done.get("status"), Some(&text("stopped")), "{lost}");
        assert_eq!(done.get("why"), Some(&text("The record could not be read.")), "{lost}");
        assert!(run.at().is_none(), "{lost}");
    }
}

#[test]
fn jumble_keeps_exact_poses() {
    let run = Run::new(M6H_PUZZLE_JUMBLE_ON);
    let live = || unsafe { (*run.host).turns_for_test().head().unwrap() };
    let start = live();
    assert_eq!(run.press("KeyJ"), M6H_PRESS_COMMITTED);
    run.install();
    let end = live();
    run.record("record/0");
    let state = run.play();
    assert_eq!(number(&state, &["calculated"]), 3);
    for (n, want) in [(1, &start), (2, &end), (1, &start)] {
        run.step(n);
        let Head::Jumbled(_, expected) = want else { panic!("Jumble off") };
        let Some(Picture::Poses(ids, poses)) = run.at() else { panic!("no poses") };
        assert_eq!(ids.len(), expected.pose_ids().len());
        for (piece, &id) in ids.iter().enumerate() {
            assert_eq!(&poses[id as usize], expected.pose_of(piece));
        }
    }
    run.step(0);
    run.same(kernel().solved().labels());
}

#[test]
fn sources_and_limits() {
    let run = Run::new(M6H_PUZZLE_JUMBLE_OFF);
    for bad in [
        "other/0",
        "record/",
        "orbits/0/0-1",
        "record/-1",
        "record/0/1-0",
        "record/0/1-2/3",
        "record/0/+1-2",
        "record/1",
    ] {
        assert_eq!(run.told("view.open", &open("bad", bad)).unwrap().0, "refused", "{bad}");
    }
    for id in ["global", "local", "Global", "Local"] {
        assert_eq!(run.told("view.open", &open(id, "record/0")).unwrap().0, "refused");
        assert_eq!(run.told("view.close", &close(id)).unwrap().0, "refused");
    }
    assert_eq!(run.told("view.open", &open("map", "orbits/0")), Ok(("accepted".into(), None)));
    assert_eq!(run.told("view.open", &open("map", "record/0")).unwrap().0, "refused");
    assert_eq!(run.told("view.open", &open("another", "orbits/0")).unwrap().0, "refused");
    run.record("record/0/0-0");
    assert_eq!(run.told("view.open", &open("another", "record/0")).unwrap().0, "refused");
    run.ok(unsafe { c600_shell_host::services::m6h_views(run.host) });
    let listed = run.answer();
    let views = listed.get("views").unwrap().as_array().unwrap();
    assert_eq!(views.len(), 4);
    assert_eq!(views[2].get("source"), Some(&text("orbits/0")));
    let req = br#"{"read":"solve.record","solve":0}"#;
    run.ok(unsafe { c600_shell_host::readings::m6h_solve_read(run.host, req.as_ptr(), req.len()) });
    assert_eq!(number(&run.answer(), &["value", "solve"]), 0);
    assert_eq!(number(&run.play(), &["calculated"]), 1);
}

// Even a nested run, with a forged shell command id, gets no opening or closing authority. Where nothing is open, there is
// nothing to close (`further_views.rs` has the test of a record that is).
#[test]
fn inside_a_solver_command_a_program_still_has_no_hand() {
    use c600_command::{Caller, CommandLayer, Invocation, Kind, Overlay, Secret, Shell, Table};
    use c600_session::{disk::FsDisk, JournalStore};
    use c600_shell_host::services::{install, SessionPlace};

    let path = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("runtime-view-{}", std::process::id()));
    let store = JournalStore::create(Box::new(FsDisk::new(&path).unwrap())).unwrap();
    let k = kernel();
    let secret = Secret::fixed([7; 32]);
    let mut layer = CommandLayer::new(
        k.clone(),
        Table::h08(),
        secret.clone(),
        store,
        "probe",
        k.solved(),
        c600_kernel::ProtectedSet::none(),
    );
    let place = SessionPlace {
        kernel: &k,
        exact: &exact(),
        folder: &path,
        puzzle: Puzzle::JumbleOff,
        reopened: false,
        pending: false,
    };
    let _services = install(&mut layer, &place).unwrap();
    let job = Overlay { module: "test".into(), entry: "probe".into() };
    layer.register_overlay("tool.probe", Kind::Query, &[], job).unwrap();
    Shell::new(secret, "shell").invoke(&mut layer, "tool.probe", json::object([])).unwrap();
    let run = layer.take_program_job().unwrap().run();
    for (i, (row, args, told)) in [
        ("view.open", open(ID, "record/0"), code::NOT_GRANTED),
        ("view.open", open("map", "orbits/0"), code::NOT_GRANTED),
        ("view.close", close(ID), "EV3:input.view_not_closable"),
    ]
    .into_iter()
    .enumerate()
    {
        let invocation = Invocation {
            command: format!("shell/{}", i + 2),
            row: row.into(),
            args,
            token: None,
            epoch: layer.revision().epoch,
            budget: None,
        };
        assert_eq!(layer.invoke(&Caller::Runtime { run: run.clone() }, invocation).status.code(), Some(told));
    }
}

#[test]
fn range_is_inclusive_and_backwards_crosses_a_checkpoint() {
    let run = Run::new(M6H_PUZZLE_JUMBLE_OFF);
    let moves = Numbers(723).word(35);
    let id = run.preview(letters(&moves));
    run.pane(AFTER);
    run.shown();
    run.wait();
    committed(run.execute(id));
    run.install();
    run.record("record/0/2-34");
    assert_eq!(number(&run.play(), &["calculated"]), 33);
    for n in [30, 29, 30, 31, 0, 32, 29] {
        run.step(n);
        let word = kernel().word(&moves[..n as usize + 2]).unwrap();
        let Derivation::Derived(end) =
            kernel().derive(&kernel().solved(), &word, &c600_kernel::ProtectedSet::none()).unwrap()
        else {
            panic!()
        };
        run.same(end.state.labels());
    }
}

#[test]
fn reader_failure_has_a_public_reason_and_no_picture() {
    let run = Run::new(M6H_PUZZLE_JUMBLE_OFF);
    run.record("record/0/6-7");
    run.ask(m6h_film_open);
    let ended = run.finish_film();
    assert_eq!(ended.get("status"), Some(&text("stopped")));
    assert!(ended.get("why").and_then(Value::as_str).is_some());
    assert!(run.at().is_none());
}

#[test]
#[ignore = "long solve measurement"]
fn long_film() {
    let run = Run::new(M6H_PUZZLE_JUMBLE_OFF);
    let turns = std::env::var("FILM_TURNS").unwrap_or_else(|_| "1799".into()).parse().unwrap();
    let moves = Numbers(723).word(turns);
    let id = run.preview(letters(&moves));
    run.pane(AFTER);
    run.shown();
    run.wait();
    committed(run.execute(id));
    run.install();
    eprintln!("film begin {}", std::process::id());
    let started = Instant::now();
    run.record("record/0");
    let state = run.play();
    let elapsed = started.elapsed();
    let total = number(&state, &["calculated"]) as u32;
    let bytes = number(&state, &["bytes"]);
    eprintln!("{turns} turns, {total} pictures, {bytes} bytes, {elapsed:?}");
    assert!(bytes < 200_000_000);
    run.step(total - 1);
    run.same(&run.labels());
    if turns == 1799 {
        assert_eq!(total, 1800);
    }
    if turns >= 1800 {
        assert_eq!(total, 2);
    }
    let owners = unsafe { (*run.host).watch_film(None) };
    run.ask(m6h_film_close);
    assert_eq!(owners.strong_count(), 0);
}
