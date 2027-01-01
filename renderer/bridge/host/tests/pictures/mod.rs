//! Pictures of a solve as files, over the fake core (W8). It rasterises nothing: every pixel of a picture is the first four
//! bytes of the SHA-256 of the state that it drew, so the colour of a file tells which state that was.
use super::*;
use c600_kernel::archive::inflate;
use c600_shell_host::solve_pictures::{m6h_pictures_cancel, m6h_pictures_start, m6h_pictures_state, PictureStep};
use c600_shell_host::services::m6h_open_folder;
use clock::{wait_until, Gate};
use std::collections::BTreeMap;

const SIDES: (u32, u32) = (20, 12);

/// The folder that the solver chose, outside the session's.
struct Chosen {
    path: PathBuf,
    name: String,
}

impl Drop for Chosen {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

impl Chosen {
    fn new(run: &Run) -> Chosen {
        let path = fresh_folder("pictures");
        std::fs::create_dir_all(&path).unwrap();
        let text = path.to_str().unwrap();
        run.ok(unsafe { m6h_open_folder(run.host, text.as_ptr(), text.len()) });
        let name = at(&run.answer(), &["folder"]).as_str().unwrap().to_owned();
        Chosen { path, name }
    }

    /// Everything in it, a folder with no bytes.
    fn files(&self) -> BTreeMap<String, Vec<u8>> {
        let all = std::fs::read_dir(&self.path).unwrap().map(|entry| entry.unwrap());
        all.map(|e| (e.file_name().into_string().unwrap(), std::fs::read(e.path()).unwrap_or_default())).collect()
    }

    fn request(&self, of: Value, file: &str, replace: &[&str]) -> Value {
        let whole = |file: &str| text_val(&format!("{}/{file}", self.name));
        json::object([
            ("solve", Value::Int(0)),
            ("of", of),
            ("file", whole(file)),
            ("width", Value::Int(i64::from(SIDES.0))),
            ("height", Value::Int(i64::from(SIDES.1))),
            ("replace", Value::Array(replace.iter().map(|file| whole(file)).collect())),
        ])
    }
}

fn step(entry: i64) -> Value {
    json::object([("step", Value::Int(entry))])
}

fn stretch(entry: i64) -> Value {
    json::object([("stretch", Value::Int(entry))])
}

fn solve() -> Value {
    text_val("solve")
}

impl Run {
    fn ask_pictures(&self, request: &Value) -> i32 {
        let s = request.canonical();
        unsafe { m6h_pictures_start(self.host, s.as_ptr(), s.len(), CAMERA.as_ptr()) }
    }

    #[track_caller]
    fn start_pictures(&self, request: &Value) -> Value {
        self.ok(self.ask_pictures(request));
        self.answer()
    }

    fn pictures(&self) -> Value {
        self.ok(unsafe { m6h_pictures_state(self.host) });
        self.answer()
    }

    fn cancel_pictures(&self) -> Value {
        self.ok(unsafe { m6h_pictures_cancel(self.host) });
        self.answer()
    }

    /// Goes on as the window does, a frame and what the card finished in turn, until the job is over.
    fn end_pictures(&self) -> Value {
        wait_until("the end of the pictures", || {
            self.frame();
            self.confirm();
            let state = self.pictures();
            if at(&state, &["status"]) != &text_val("running") { Ok(state) } else { Err(state.canonical()) }
        })
    }

    /// Waits until no thread of an ended job is left.
    fn no_thread(&self) {
        wait_until("the end of the job's thread", || {
            self.pictures();
            match unsafe { (*self.host).pictures_leaving() } {
                0 => Ok(()),
                left => Err(left),
            }
        });
    }

    /// Holds the job's thread at `step`.
    fn hold(&self, step: PictureStep) -> Gate {
        let (gate, pass) = Gate::new();
        let watch = Arc::new(move |now| if now == step { pass.block() });
        unsafe { (*self.host).watch_solve_pictures(Some(watch)) };
        gate
    }

    /// Turns until every sticker is at home again, and answers the states on the way, the first one among them.
    fn solved(&self) -> Vec<Then> {
        let home = self.live_digest();
        let mut states = vec![Then::now(self)];
        loop {
            self.press("KeyJ");
            states.push(Then::now(self));
            if self.live_digest() == home {
                return states;
            }
            assert!(states.len() < 20, "the turn has an order");
        }
    }
}

/// The colour that the fake core gives a picture of this state.
fn colour(then: &Then) -> [u8; 3] {
    let Head::Retained(state) = &then.0 else { panic!("a state with Jumble off") };
    let bytes: Vec<u8> = state.labels().iter().flat_map(|label| (*label as u32).to_le_bytes()).collect();
    c600_digest::sha256(&bytes)[..3].try_into().unwrap()
}

/// The one colour of a whole PNG of the asked size.
#[track_caller]
fn read(png: &[u8]) -> [u8; 3] {
    let (width, height) = (SIDES.0 as usize, SIDES.1 as usize);
    assert_eq!(png[..8], *b"\x89PNG\r\n\x1a\n");
    assert_eq!(png[16..24], [SIDES.0.to_be_bytes(), SIDES.1.to_be_bytes()].concat());
    let length = u32::from_be_bytes(png[33..37].try_into().unwrap()) as usize;
    assert_eq!((&png[12..16], &png[37..41], &png[png.len() - 8..png.len() - 4]), (&b"IHDR"[..], &b"IDAT"[..], &b"IEND"[..]));
    // The signature, the three chunks with their lengths and sums, and nothing between or behind them.
    assert_eq!(png.len(), 8 + 25 + (12 + length) + 12);
    let (rows, _) = inflate(&png[43..41 + length], (width * 3 + 1) * height).unwrap();
    assert_eq!(rows.len(), (width * 3 + 1) * height);
    // Its first pixel, and nothing that differs from it in its row or in the rows below.
    for (n, row) in rows.chunks_exact(width * 3 + 1).enumerate() {
        assert_eq!(row[0], if n == 0 { 1 } else { 2 });
        assert!(row[if n == 0 { 4 } else { 1 }..].iter().all(|byte| *byte == 0), "one colour");
    }
    rows[1..4].try_into().unwrap()
}

fn rows(state: &Value, field: &str) -> Vec<Value> {
    at(state, &["files"]).as_array().unwrap().iter().map(|file| at(file, &[field]).clone()).collect()
}

fn all(value: bool, count: usize) -> Vec<Value> {
    vec![Value::Bool(value); count]
}

#[track_caller]
fn stands(state: &Value, status: &str) {
    assert_eq!(at(state, &["status"]), &text_val(status), "{}", state.canonical());
}

#[test]
fn a_finished_solve_gives_its_beginning_its_middle_and_its_end() {
    let run = Run::open("pictures-solve", M6H_PUZZLE_JUMBLE_OFF, true);
    let chosen = Chosen::new(&run);
    let states = run.solved();
    let last = states.len() as i64 - 1;
    assert!(last >= 2);
    let begun = run.start_pictures(&chosen.request(solve(), "first.png", &[]));
    stands(&begun, "running");
    let done = run.end_pictures();
    stands(&done, "done");
    let entries = [0, last / 2, last];
    assert_eq!(rows(&done, "entry"), entries.map(Value::Int), "{}", done.canonical());
    assert_eq!((rows(&done, "written"), rows(&done, "there")), (all(true, 3), all(false, 3)));
    assert_eq!(at(&done, &["drawn"]), &Value::Int(3));
    let files = chosen.files();
    let names: Vec<_> = files.keys().map(String::as_str).collect();
    assert_eq!(names, ["first-1.png", "first-2.png", "first-3.png"]);
    for (png, entry) in files.values().zip(entries) {
        assert_eq!(read(png), colour(&states[entry as usize]), "step {entry}");
    }
    // A solve that turns finish again is the stretch to its last step too.
    run.start_pictures(&chosen.request(stretch(last), "stretch.png", &[]));
    let done = run.end_pictures();
    assert_eq!(rows(&done, "entry"), entries.map(Value::Int), "{}", done.canonical());
    assert_eq!(chosen.files()["stretch-2.png"], files["first-2.png"]);
    assert!(run.shim_mut().live_slots.is_empty(), "no place on the card is kept");
}

/// Never: a picture shows the present state, or that of another step than the answer names.
#[test]
fn a_step_shows_its_own_state_and_never_the_present_one() {
    let run = Run::open("pictures-step", M6H_PUZZLE_JUMBLE_OFF, true);
    let chosen = Chosen::new(&run);
    let mut states = vec![Then::now(&run)];
    for chord in ["KeyJ", "KeyK", "KeyJ"] {
        run.press(chord);
        states.push(Then::now(&run));
    }
    for entry in [1, 0, 2] {
        run.start_pictures(&chosen.request(step(entry), &format!("step {entry}.png"), &[]));
        let done = run.end_pictures();
        stands(&done, "done");
        assert_eq!(rows(&done, "entry"), [Value::Int(entry)]);
    }
    let files = chosen.files();
    assert_eq!(files.len(), 3);
    for entry in 0..3 {
        assert_eq!(read(&files[&format!("step {entry}.png")]), colour(&states[entry]), "step {entry}");
    }
    // A turn that comes while the job reads changes nothing of it.
    let gate = run.hold(PictureStep::Reads);
    run.start_pictures(&chosen.request(step(3), "late.png", &[]));
    gate.wait_arrived("the reading");
    run.press("KeyK");
    gate.release("the picture's thread");
    stands(&run.end_pictures(), "done");
    assert_eq!(read(&chosen.files()["late.png"]), colour(&states[3]));
    // A step that the solve does not have.
    unsafe { (*run.host).watch_solve_pictures(None) };
    run.start_pictures(&chosen.request(step(9), "nine.png", &[]));
    let failed = run.end_pictures();
    stands(&failed, "failed");
    assert_eq!(at(&failed, &["why"]), &text_val("That step is not one of this solve."));
    assert_eq!(chosen.files().len(), 4);
}

/// Never: a cancel leaves a file, or is told although the files are written; and never: the frame thread waits for the
/// thread of the job, which stands still here at each of its steps while frames, states and the cancel go on.
#[test]
fn a_cancel_leaves_no_file_or_comes_too_late_and_says_so() {
    let run = Run::open("pictures-cancel", M6H_PUZZLE_JUMBLE_OFF, true);
    let chosen = Chosen::new(&run);
    run.solved();
    use PictureStep::*;
    for held in [Looks, Reads, Draws(0), Packs(0), Draws(2), Packs(2), Writes] {
        let gate = run.hold(held);
        run.start_pictures(&chosen.request(solve(), "no.png", &[]));
        // The steps before this one need the card.
        wait_until("the held step", || {
            run.frame();
            run.confirm();
            if gate.arrived() > 0 { Ok(()) } else { Err(run.pictures().canonical()) }
        });
        stands(&run.pictures(), "running");
        stands(&run.cancel_pictures(), "cancelled");
        assert!(run.shim_mut().live_slots.is_empty(), "{held:?}");
        gate.release("the picture's thread");
        run.no_thread();
        stands(&run.pictures(), "cancelled");
        assert_eq!(chosen.files(), BTreeMap::new(), "{held:?}");
    }
    // While the card draws.
    unsafe { (*run.host).watch_solve_pictures(None) };
    run.start_pictures(&chosen.request(step(1), "no.png", &[]));
    wait_until("a picture on the card", || {
        run.frame();
        if run.shim_mut().live_slots.is_empty() { Err(run.pictures().canonical()) } else { Ok(()) }
    });
    run.frame();
    stands(&run.cancel_pictures(), "cancelled");
    assert!(run.shim_mut().live_slots.is_empty());
    run.no_thread();
    assert_eq!(chosen.files(), BTreeMap::new());

    // From the first name on it is too late, and every file comes.
    let gate = run.hold(Wrote(0));
    run.start_pictures(&chosen.request(solve(), "yes.png", &[]));
    wait_until("the first file", || {
        run.frame();
        run.confirm();
        if gate.arrived() > 0 { Ok(()) } else { Err(run.pictures().canonical()) }
    });
    assert_eq!(chosen.files().len(), 1);
    let late = run.cancel_pictures();
    stands(&late, "running");
    assert_eq!(at(&late, &["step"]), &text_val("writes"));
    gate.release("the picture's thread");
    let done = run.end_pictures();
    stands(&done, "done");
    assert_eq!((rows(&done, "written"), chosen.files().len()), (all(true, 3), 3));
}

/// Never: a file that was there is written over without a yes to its very name, also when it came after the question; and
/// then none of the others stays either.
#[test]
fn a_file_that_is_there_is_replaced_only_after_a_yes_to_its_name() {
    let run = Run::open("pictures-there", M6H_PUZZLE_JUMBLE_OFF, true);
    let chosen = Chosen::new(&run);
    let states = run.solved();
    let own = |n: u32| (format!("mine-{n}.png"), format!("the solver's own {n}").into_bytes());
    std::fs::write(chosen.path.join(own(2).0), own(2).1).unwrap();
    run.start_pictures(&chosen.request(solve(), "mine.png", &[]));
    let asks = run.end_pictures();
    stands(&asks, "asks");
    assert_eq!(rows(&asks, "there"), [false, true, false].map(Value::Bool));
    assert_eq!((rows(&asks, "written"), at(&asks, &["drawn"])), (all(false, 3), &Value::Int(0)));
    assert_eq!(chosen.files(), BTreeMap::from([own(2)]));

    // The yes is for the second. The third comes to be there while the job works.
    let (path, late) = (chosen.path.join(own(3).0), own(3).1);
    let put = Arc::new(move |now| if now == PictureStep::Writes { std::fs::write(&path, &late).unwrap() });
    unsafe { (*run.host).watch_solve_pictures(Some(put)) };
    run.start_pictures(&chosen.request(solve(), "mine.png", &["mine-2.png"]));
    let asks = run.end_pictures();
    stands(&asks, "asks");
    assert_eq!(rows(&asks, "there"), [false, false, true].map(Value::Bool), "{}", asks.canonical());
    assert_eq!(rows(&asks, "written"), all(false, 3));
    assert_eq!(chosen.files(), BTreeMap::from([own(2), own(3)]));

    unsafe { (*run.host).watch_solve_pictures(None) };
    run.start_pictures(&chosen.request(solve(), "mine.png", &["mine-2.png", "mine-3.png"]));
    stands(&run.end_pictures(), "done");
    let files = chosen.files();
    assert_eq!((files.len(), read(&files["mine-3.png"])), (3, colour(states.last().unwrap())));
}

/// Never: one of several files fails, and the others stay or are told as written.
#[test]
fn a_file_that_fails_takes_the_others_with_it() {
    let run = Run::open("pictures-fails", M6H_PUZZLE_JUMBLE_OFF, true);
    let chosen = Chosen::new(&run);
    run.solved();
    // No yes makes a picture of a folder.
    std::fs::create_dir(chosen.path.join("x-3.png")).unwrap();
    run.start_pictures(&chosen.request(solve(), "x.png", &["x-3.png"]));
    let failed = run.end_pictures();
    stands(&failed, "failed");
    assert!(at(&failed, &["why"]).as_str().unwrap().contains("x-3.png"), "{}", failed.canonical());
    assert_eq!(rows(&failed, "written"), all(false, 3));
    assert_eq!(chosen.files(), BTreeMap::from([("x-3.png".to_owned(), vec![])]));

    // A folder that is not open any more is no place for a file.
    run.start_pictures(&json::object([
        ("solve", Value::Int(0)),
        ("of", step(1)),
        ("file", text_val("elsewhere/x.png")),
        ("width", Value::Int(4)),
        ("height", Value::Int(4)),
        ("replace", Value::Array(vec![])),
    ]));
    let failed = run.end_pictures();
    stands(&failed, "failed");
    assert!(at(&failed, &["why"]).as_str().unwrap().contains("not open"), "{}", failed.canonical());
}

/// Never: a lost display leaves a half file, or a job that waits for ever.
#[test]
fn a_lost_display_ends_the_picture_and_the_next_one_works() {
    let run = Run::open("pictures-lost", M6H_PUZZLE_JUMBLE_OFF, true);
    let chosen = Chosen::new(&run);
    run.solved();
    let gate = run.hold(PictureStep::Draws(1));
    run.start_pictures(&chosen.request(solve(), "lost.png", &[]));
    wait_until("the second picture", || {
        run.frame();
        run.confirm();
        if gate.arrived() > 0 { Ok(()) } else { Err(run.pictures().canonical()) }
    });
    gate.release("the picture's thread");
    wait_until("a picture on the card", || {
        run.frame();
        if run.shim_mut().live_slots.is_empty() { Err(run.pictures().canonical()) } else { Ok(()) }
    });
    run.fake().remove_device();
    run.shim_mut().live_slots.clear();
    let mut frame = M6hFrame::default();
    assert_ne!(unsafe { m6h_frame(run.host, &mut frame) }, M6H_OK);
    let lost = run.pictures();
    stands(&lost, "failed");
    assert!(at(&lost, &["why"]).as_str().unwrap().starts_with("The display was lost"));
    run.no_thread();
    assert_eq!(chosen.files(), BTreeMap::new());

    run.ok(unsafe { m6h_recover(run.host) });
    run.install();
    unsafe { (*run.host).watch_solve_pictures(None) };
    run.start_pictures(&chosen.request(solve(), "lost.png", &[]));
    stands(&run.end_pictures(), "done");
    assert_eq!(chosen.files().len(), 3);
}

/// Never: a job of a closed solve writes a file, keeps its session's files open, or holds the close up. One that writes
/// already ends its files.
#[test]
fn the_end_of_the_solve_ends_the_picture_before_its_first_file() {
    for (held, left) in [(PictureStep::Reads, 0), (PictureStep::Packs(1), 0), (PictureStep::Wrote(0), 3)] {
        let run = Run::open("pictures-close", M6H_PUZZLE_JUMBLE_OFF, true);
        let chosen = Chosen::new(&run);
        run.solved();
        let gate = run.hold(held);
        run.start_pictures(&chosen.request(solve(), "closed.png", &[]));
        wait_until("the held step", || {
            run.frame();
            run.confirm();
            if gate.arrived() > 0 { Ok(()) } else { Err(run.pictures().canonical()) }
        });
        let (shown, mut pass) = (run.frame().engine_revision, 0);
        run.ok(unsafe { m6h_close_session(run.host, shown, &mut pass) });
        // Another program can open the solve while the thread stands still.
        let disk = Box::new(c600_session::disk::FsDisk::new(&run.folder).unwrap());
        let locked = c600_session::command_store::SessionDisk::lock_disk(disk);
        assert!(locked.is_ok(), "{held:?}: {:?}", locked.err());
        let state = run.pictures();
        stands(&state, if left == 0 { "cancelled" } else { "running" });
        drop(locked);
        gate.release("the picture's thread");
        let state = if left == 0 { run.pictures() } else { run.end_pictures() };
        run.no_thread();
        assert_eq!(chosen.files().len(), left, "{held:?}: {}", state.canonical());
        assert_eq!(rows(&state, "written"), all(left > 0, 3), "{held:?}");
        assert!(run.shim_mut().live_slots.is_empty());
    }
}

/// Never: a picture takes the film or the pane of an open record, or its place on the card.
#[test]
fn a_picture_takes_nothing_from_an_open_record() {
    let run = Run::open("pictures-beside", M6H_PUZZLE_JUMBLE_OFF, true);
    let chosen = Chosen::new(&run);
    let states = run.solved();
    run.set_two_panes();
    run.open_record(ID, "record/0");
    run.bind_pane(1, ID);
    run.film_at(ID, 1);
    let before = run.wait_drawn(ID, 1);
    let held = run.shim_mut().live_slots.clone();
    run.start_pictures(&chosen.request(step(2), "beside.png", &[]));
    stands(&run.end_pictures(), "done");
    assert_eq!(read(&chosen.files()["beside.png"]), colour(&states[2]));
    assert_eq!(run.film_state(ID), before);
    assert_eq!(run.shim_mut().live_slots, held);
    run.frame();
    assert_eq!(run.shim_mut().raw_ref_frames.last().unwrap()[1].0, *held.iter().next().unwrap(), "its pane still shows it");
}

/// Never: a job waits for ever for room on the card.
#[test]
fn a_picture_waits_for_room_on_the_card_and_then_says_so() {
    let run = Run::open("pictures-room", M6H_PUZZLE_JUMBLE_OFF, true);
    let chosen = Chosen::new(&run);
    run.press("KeyJ");
    let mut taken = Vec::new();
    while let Ok(slot) = run.fake().reference_create(0) {
        taken.push(slot);
    }
    // There is no room, then there is.
    run.start_pictures(&chosen.request(step(1), "room.png", &[]));
    wait_until("the state at the card", || {
        run.frame();
        match run.fake().last_error() {
            error if error.contains("BUDGET") && at(&run.pictures(), &["step"]) == &text_val("draws") => Ok(()),
            error => Err(error),
        }
    });
    for _ in 0..20 {
        run.frame();
    }
    stands(&run.pictures(), "running");
    run.fake().reference_retire(taken.pop().unwrap()).unwrap();
    stands(&run.end_pictures(), "done");
    taken.push(run.fake().reference_create(0).unwrap());
    unsafe { (*run.host).pictures_wait(Duration::ZERO) };
    run.start_pictures(&chosen.request(step(1), "none.png", &[]));
    let failed = run.end_pictures();
    stands(&failed, "failed");
    assert!(at(&failed, &["why"]).as_str().unwrap().contains("no room"), "{}", failed.canonical());
    run.no_thread();
    assert_eq!(chosen.files().len(), 1);
}

/// Never: the file tells more than the picture. Two files of one state are the same bytes, whatever they are called and
/// whenever they are made.
#[test]
fn a_file_holds_the_picture_and_nothing_else() {
    let run = Run::open("pictures-private", M6H_PUZZLE_JUMBLE_OFF, true);
    let (one, other) = (Chosen::new(&run), Chosen::new(&run));
    run.press("KeyJ");
    for (chosen, file) in [(&one, "a name of the solver.png"), (&other, "B.PNG")] {
        run.start_pictures(&chosen.request(step(1), file, &[]));
        stands(&run.end_pictures(), "done");
        run.press("KeyK");
    }
    let (a, b) = (one.files(), other.files());
    assert_eq!(a["a name of the solver.png"], b["B.PNG"]);
    // The signature and three chunks are all there is ([`read`]).
    read(&b["B.PNG"]);
}

#[test]
fn a_request_that_does_not_fit_is_refused_before_anything_begins() {
    let unbound = Run::open("pictures-unbound", M6H_PUZZLE_JUMBLE_OFF, false);
    let folder = Chosen::new(&unbound);
    assert_eq!(unbound.ask_pictures(&folder.request(step(0), "a.png", &[])), M6H_E_UNAVAILABLE);
    assert_eq!(unbound.error(), "This build cannot draw an earlier state.");

    let run = Run::open("pictures-form", M6H_PUZZLE_JUMBLE_OFF, true);
    let chosen = Chosen::new(&run);
    run.press("KeyJ");
    let good = chosen.request(step(1), "a.png", &[]);
    let with = |changes: &[(&str, Value)]| {
        let Value::Object(mut fields) = good.clone() else { unreachable!() };
        fields.extend(changes.iter().map(|(name, value)| (name.to_string(), value.clone())));
        Value::Object(fields)
    };
    let wrong = [
        with(&[("width", Value::Int(0))]),
        with(&[("height", Value::Int(4097))]),
        with(&[("width", Value::Int(-1))]),
        with(&[("more", Value::Null)]),
        with(&[("solve", Value::Int(7))]),
        with(&[("of", text_val("all"))]),
        with(&[("of", json::object([("step", Value::Null)]))]),
        // Neither this solve nor an orbit of it is finished.
        with(&[("of", solve())]),
        with(&[("of", stretch(1))]),
        with(&[("of", stretch(0))]),
        with(&[("file", text_val("a.png"))]),
        with(&[("file", text_val(&format!("{}/.png", chosen.name)))]),
        with(&[("file", text_val(&format!("{}/a.jpg", chosen.name)))]),
        with(&[("replace", Value::Array(vec![text_val(&format!("{}/b.png", chosen.name))]))]),
    ];
    for request in &wrong {
        assert_eq!(run.ask_pictures(request), M6H_E_INVALID_ARGUMENT, "{}", request.canonical());
        assert_eq!(at(&run.pictures(), &["status"]), &text_val("none"), "{}", request.canonical());
    }
    let s = good.canonical();
    let mut camera = CAMERA;
    camera[3] = f32::NAN;
    for camera in [ptr::null(), camera.as_ptr()] {
        assert_eq!(unsafe { m6h_pictures_start(run.host, s.as_ptr(), s.len(), camera) }, M6H_E_INVALID_ARGUMENT);
    }
    // One job at a time.
    let gate = run.hold(PictureStep::Looks);
    let first = run.start_pictures(&good);
    assert_eq!(run.ask_pictures(&good), M6H_E_UNAVAILABLE);
    assert_eq!(at(&run.pictures(), &["job"]), at(&first, &["job"]));
    gate.release("the picture's thread");
    stands(&run.end_pictures(), "done");
}

/// A state with Jumble on goes the same way: the state that the card got is the one that the record shows for that step.
#[test]
fn a_step_with_jumble_on_shows_that_state() {
    let run = Run::open("pictures-jumbled", M6H_PUZZLE_JUMBLE_ON, true);
    let chosen = Chosen::new(&run);
    for (cap, item) in [(57, 17), (3, 1)] {
        let revision = unsafe { (*run.host).turns_for_test().revision_ref().unwrap() };
        let Value::Object(mut twist) = menu_letter(cap, item) else { panic!("an object") };
        twist.insert("revision".to_owned(), revision);
        let turned = run.invoke("jumble.twist.menu", &Value::Object(twist));
        assert_eq!(at(&turned, &["status", "name"]), &text_val("committed"), "{}", turned.canonical());
        run.install();
    }
    run.open_record(ID, "record/0");
    run.set_two_panes();
    run.bind_pane(1, ID);
    for position in [2, 1] {
        run.film_at(ID, position);
        let shown = run.wait_drawn(ID, i64::from(position));
        let entry = at(&shown, &["drawn", "entry"]).as_i64().unwrap();
        run.start_pictures(&chosen.request(step(entry), &format!("{position}.png"), &[]));
        let done = run.end_pictures();
        stands(&done, "done");
        let digest: String = run.shim_mut().prepared.last().unwrap().iter().map(|b| format!("{b:02x}")).collect();
        assert_eq!(at(&shown, &["drawn", "digest"]), &text_val(&digest), "{}", done.canonical());
    }
    let files = chosen.files();
    assert_ne!(files["1.png"], files["2.png"]);
}
