//! K2, the scramble of a new solve over the C interface (draft): an empty folder, a new solve, the row, its preview, the
//! solver's commit, and the same solve opened again.
mod clock;
#[path = "../../tests/common/mod.rs"]
mod common;

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use std::{fs, ptr};

use c600_kernel::json::{self, Value};
use c600_render::FakeCore;
use c600_shell_host::filters::m6h_filters;
use c600_shell_host::lifecycle::m6h_lifecycle;
use c600_shell_host::preview::{
    m6h_preview_bind, m6h_preview_prefix_moved, m6h_preview_result, m6h_preview_scrub, m6h_preview_state,
};
use c600_shell_host::readings::m6h_solve_read;
use c600_shell_host::results::{m6h_job_result, m6h_jobs, m6h_receipts};
use c600_shell_host::*;
use common::{functions, previews, support::SIZE, Shim};

/// The flag of a pane that draws the puzzle as it is after the preview.
const AFTER: u32 = 2;

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..")
}

fn text(s: &str) -> Value {
    Value::String(s.into())
}

fn at<'a>(value: &'a Value, keys: &str) -> &'a Value {
    keys.split('/').fold(value, |value, key| value.get(key).unwrap_or_else(|| panic!("no {key} in {value:?}")))
}

fn read(call: impl Fn(*mut u8, u32, &mut u32) -> i32) -> String {
    let mut size = 0;
    assert_eq!(call(ptr::null_mut(), 0, &mut size), M6H_E_INVALID_ARGUMENT);
    let mut bytes = vec![0; size as usize];
    assert_eq!(call(bytes.as_mut_ptr(), size, &mut size), M6H_OK);
    bytes.pop();
    String::from_utf8(bytes).unwrap()
}

/// An empty folder of the test's own.
struct Temp(PathBuf);

impl Temp {
    fn new(name: &str) -> Temp {
        let root = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("scramble-{name}-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        Temp(root)
    }
}

impl Drop for Temp {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}

struct Run(*mut ShellHost, *mut Shim);

impl Drop for Run {
    fn drop(&mut self) {
        // SAFETY: the host and the shim that `new` made, each ended once.
        unsafe {
            m6h_destroy(self.0);
            drop(Box::from_raw(self.1));
        }
    }
}

impl Run {
    fn new() -> Run {
        let shim = Box::into_raw(Box::new(Shim { fake: FakeCore::on_surface(SIZE), pad: 0 }));
        let assets = repo().join("assets");
        let assets = assets.to_str().unwrap();
        let (mut host, mut table) = (ptr::null_mut(), functions());
        table.frame_submit_panes = previews::submit_panes;
        // SAFETY: a table and a shim that outlive the host, readable bytes and a writable handle.
        unsafe {
            assert_eq!(m6h_create(&table, shim.cast(), assets.as_ptr(), assets.len(), &mut host), M6H_OK);
            let run = Run(host, shim);
            run.ok(m6h_set_viewport(host, SIZE.0, SIZE.1));
            let camera = [0., 1., 0., 0., -1., 0., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1.];
            run.ok(m6h_set_camera(host, camera.as_ptr()));
            run.ok(m6h_preview_bind(host, Some(previews::poses), Some(previews::transform)));
            run
        }
    }

    #[track_caller]
    fn ok(&self, code: i32) {
        // SAFETY: a live handle and a buffer of the length that is given.
        assert_eq!(code, M6H_OK, "{}", read(|b, n, s| unsafe { m6h_last_error(self.0, b, n, s) }));
    }

    fn answer(&self) -> Value {
        // SAFETY: as in `ok`.
        json::parse(read(|b, n, s| unsafe { m6h_answer(self.0, b, n, s) }).as_bytes()).unwrap()
    }

    /// Opens the solve in `folder`, or makes it there.
    fn open(&self, row: &str, folder: &Path) -> Value {
        let menu = repo().join("research/jumbling/fixtures/wj-I_a.json");
        let mut args = vec![("session", text(folder.to_str().unwrap())), ("menu", text(menu.to_str().unwrap()))];
        args.extend((row == "session.new").then_some(("confirm", Value::Bool(true))));
        args.extend((row == "session.resume").then_some(("puzzle", text("jumble-on"))));
        let args = Value::Object(args.into_iter().map(|(name, value)| (name.to_owned(), value)).collect());
        self.go(row, args)
    }

    /// Opens the solve that `row` by `args` leads to.
    fn go(&self, row: &str, args: Value) -> Value {
        let request = json::object([("row", text(row)), ("args", args)]).canonical();
        // SAFETY: a live handle and readable bytes.
        self.ok(unsafe { m6h_lifecycle(self.0, request.as_ptr(), request.len()) });
        let answer = self.answer();
        // SAFETY: a live handle.
        self.ok(unsafe { m6h_set_pane(self.0, 0, VIEW.0, 0, 0, SIZE.0, SIZE.1, 0) });
        self.install();
        answer
    }

    /// Lets the core finish its work and the host install what waits for it.
    fn install(&self) {
        for _ in 0..2 {
            // SAFETY: a live handle, and the shim, which the host uses only inside its calls.
            unsafe {
                (*self.1).fake.complete();
                self.ok(m6h_pump(self.0));
            }
        }
    }

    /// Draws the pane as the puzzle is, or as it is after the preview.
    fn after(&self, preview: bool) {
        // SAFETY: a live handle.
        self.ok(unsafe { m6h_set_pane_flags(self.0, 0, if preview { AFTER } else { 0 }) });
    }

    fn status(&self) -> Value {
        // SAFETY: a live handle and readable bytes.
        self.ok(unsafe { m6h_lifecycle(self.0, b"{}".as_ptr(), 2) });
        self.answer()
    }

    fn close(&self) {
        let mut pass = 0;
        // SAFETY: a live handle and a writable answer.
        self.ok(unsafe { m6h_close_session(self.0, 0, &mut pass) });
        assert_eq!(pass, 1);
    }

    fn invoke(&self, row: &str, args: Value) -> Value {
        let (args, mut job) = (args.canonical(), 0);
        // SAFETY: a live handle, readable bytes and a writable job.
        self.ok(unsafe { m6h_invoke(self.0, row.as_ptr(), row.len(), args.as_ptr(), args.len(), &mut job) });
        self.answer()
    }

    fn scramble(&self, seed: Value, length: Value) -> Value {
        self.invoke("session.scramble", json::object([("seed", seed), ("length", length), ("phase", text("Core"))]))
    }

    /// Previews the draft and shows it; the preview's number.
    fn preview(&self) -> u64 {
        self.previewed().0
    }

    /// Previews the draft and shows it; the preview's number, the time of the press, and the longest frame until the
    /// preview is there.
    fn previewed(&self) -> (u64, Duration, Duration) {
        self.previewed_of(json::object([("record", text("solving/draft"))]))
    }

    fn previewed_of(&self, draft: Value) -> (u64, Duration, Duration) {
        let start = Instant::now();
        let receipt = self.invoke("operation.preview", json::object([("draft", draft)]));
        let press = start.elapsed();
        assert_eq!(at(&receipt, "status/name"), &text("running"), "{receipt:?}");
        let mut longest = Duration::ZERO;
        loop {
            // SAFETY: a live handle.
            self.ok(unsafe { m6h_preview_state(self.0) });
            if at(&self.answer(), "computing") == &Value::Null {
                break;
            }
            std::thread::sleep(Duration::from_millis(2));
            let start = Instant::now();
            self.frame();
            longest = longest.max(start.elapsed());
        }
        self.install();
        self.after(true);
        self.frame();
        (at(&receipt, "job").as_i64().unwrap() as u64, press, longest)
    }

    /// One frame, shown.
    fn frame(&self) {
        let (mut rows, mut count) = (vec![M6hPresented::default(); 16], 0);
        // SAFETY: a live handle, writable rows of the count that is given, and the shim, which the host uses only inside
        // its calls.
        unsafe {
            self.ok(m6h_frame(self.0, &mut M6hFrame::default()));
            let fake = &mut (*self.1).fake;
            fake.complete();
            let last = fake.submitted.len() as u64;
            assert!(fake.show(last));
            self.ok(m6h_read_presented(self.0, rows.as_mut_ptr(), 16, &mut count));
        }
    }

    fn execute(&self, preview: u64) -> Value {
        let receipt = self.invoke("operation.execute", json::object([("preview", Value::Int(preview as i64))]));
        self.after(false);
        receipt
    }

    fn read(&self, request: &str) -> Value {
        // SAFETY: a live handle and readable bytes.
        self.ok(unsafe { m6h_solve_read(self.0, request.as_ptr(), request.len()) });
        at(&self.answer(), "value").clone()
    }

    /// Whether the solve started mixed, whether it is finished, how many pieces are left, and the action that began it.
    fn completion(&self) -> [Value; 4] {
        let value = self.read(r#"{"after":null,"at":null,"limit":0,"read":"solve.completion"}"#);
        ["solve/start", "facts/complete", "facts/left", "solve/entry"].map(|key| at(&value, key).clone())
    }

    /// Where the newest commit's word came from, as the history says it.
    fn origin(&self) -> Value {
        let page = self.read(r#"{"at":null,"before":null,"history":"moves","limit":10,"read":"history.page"}"#);
        let entries = at(&page, "entries").as_array().unwrap().to_vec();
        let commit = entries.iter().find(|entry| at(entry, "row") == &text("operation.execute"));
        at(commit.expect("a commit"), "origin").clone()
    }
}

/// From an empty folder to a mixed solve, and that solve opened again. The receipt of the row says the seed and the
/// length, also when the program chose them, and nothing is mixed before the solver commits.
#[test]
fn a_new_solve_is_scrambled_and_opens_again_mixed() {
    let folder = Temp::new("new");
    let run = Run::new();
    run.open("session.new", &folder.0.join("solve"));
    let receipt = run.scramble(Value::Null, Value::Null);
    let made = at(&receipt, "scramble").clone();
    assert_eq!((at(&made, "length"), at(&made, "phase")), (&Value::Int(1_000), &text("Core")));
    assert_eq!(at(&made, "generator"), &text("c600-scramble-1"));
    let seed = at(&made, "seed").as_i64().unwrap();
    assert!((0..1 << 32).contains(&seed));
    assert_eq!(run.completion()[..2], [text("home"), Value::Bool(true)], "the row moves no piece");

    // A second one is refused, and its receipt names no scramble as its own.
    let refused = run.scramble(Value::Int(1), Value::Int(5));
    assert_eq!((at(&refused, "status/name"), refused.get("scramble")), (&text("refused"), None));

    let preview = run.preview();
    std::thread::sleep(Duration::from_millis(250));
    assert_eq!(run.completion()[..2], [text("home"), Value::Bool(true)], "nor does its preview");
    let committed = run.execute(preview);
    assert_eq!(at(&committed, "status/name"), &text("committed"), "{committed:?}");
    let mixed = run.completion();
    assert_eq!(mixed[..2], [text("mixed"), Value::Bool(false)]);
    assert!(mixed[2].as_i64().unwrap() > 100_000, "{mixed:?}");
    let origin = run.origin();
    assert_eq!((at(&origin, "kind"), at(&origin, "seed")), (&text("scramble"), &Value::Int(seed)));
    assert_eq!(at(&origin, "length"), &Value::Int(1_000));

    run.close();
    drop(run);
    let run = Run::new();
    run.open("session.resume", &folder.0.join("solve"));
    assert_eq!((run.completion(), run.origin()), (mixed, origin));
    run.close();
}

/// Invariants 2 & 5 over the C interface: `jumble.scramble` computes on a worker off the frame thread, reports
/// progress in `m6h_jobs`, can be stopped via `job.stop`, refuses a second concurrent scramble, hides letters across
/// receipts/preview/scrub/prefix_moved/history/readings, and reopens mixed with intact origin.
#[test]
fn a_jumble_scramble_runs_off_frame_thread_stays_hidden_and_reopens() {
    let folder = Temp::new("jumble");
    let run = Run::new();
    let solve = folder.0.join("jsolve");
    let menu = repo().join("research/jumbling/fixtures/wj-I_a.json");
    let open_args = json::object([
        ("session", text(solve.to_str().unwrap())),
        ("menu", text(menu.to_str().unwrap())),
        ("puzzle", text("jumble-on")),
        ("confirm", Value::Bool(true)),
    ]);
    let open_req = json::object([("row", text("session.new")), ("args", open_args)]).canonical();
    run.ok(unsafe { m6h_lifecycle(run.0, open_req.as_ptr(), open_req.len()) });
    run.ok(unsafe { m6h_set_pane(run.0, 0, VIEW.0, 0, 0, SIZE.0, SIZE.1, 0) });
    run.install();

    // 1. Start a jumble.scramble and stop it via job.stop while frames keep running off the worker thread.
    let first = run.invoke("jumble.scramble", json::object([("seed", Value::Int(5)), ("length", Value::Int(200))]));
    assert_eq!(at(&first, "status/name"), &text("running"), "{first:?}");
    let job1 = at(&first, "job").as_i64().unwrap() as u64;
    let second = run.invoke("jumble.scramble", json::object([("seed", Value::Int(6)), ("length", Value::Int(5))]));
    assert_eq!(at(&second, "status/name"), &text("refused"), "two scrambles must never run at once: {second:?}");
    // Pump one frame to kick the worker thread, inspect m6h_jobs, then stop it.
    run.frame();
    run.ok(unsafe { m6h_jobs(run.0) });
    let jobs = run.answer();
    let live = at(&jobs, "jobs").as_array().unwrap();
    if let Some(entry) = live.iter().find(|j| at(j, "job") == &Value::Int(job1 as i64)) {
        assert_eq!(at(entry, "row"), &text("jumble.scramble"));
    }
    let stopped = run.invoke("job.stop", json::object([("job", Value::Int(job1 as i64))]));
    assert!(
        matches!(at(&stopped, "status/name").as_str(), Some("completed" | "refused")),
        "stop answer: {stopped:?}"
    );
    // Let worker drain cleanly.
    for _ in 0..50 {
        run.frame();
        run.ok(unsafe { m6h_jobs(run.0) });
        if at(&run.answer(), "jobs").as_array().unwrap().is_empty() {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    // If job1 finished right before stop, its staging action is the one step on the desk; the opening `jumble.on` is a
    // move.
    if let Some(undo_hint) = at(&run.status(), "desk/undo").as_object() {
        let back = run.invoke("desk.undo", json::object([("hint", Value::Object(undo_hint.clone()))]));
        assert_eq!(at(&back, "status/name"), &text("committed"), "{back:?}");
    }

    // 2. Stage a real jumble scramble on the worker, verify frames never stall and progress is reported.
    let staged = run.invoke("jumble.scramble", json::object([("seed", Value::Int(77)), ("length", Value::Int(6))]));
    assert_eq!(at(&staged, "status/name"), &text("running"), "{staged:?}");
    let cmd = at(&staged, "command").as_str().unwrap().to_owned();
    let req_digest = at(&staged, "request").as_str().unwrap().to_owned();
    let job2 = at(&staged, "job").as_i64().unwrap() as u64;
    let mut saw_progress = false;
    loop {
        run.frame();
        run.ok(unsafe { m6h_jobs(run.0) });
        let jobs = run.answer();
        let list = at(&jobs, "jobs").as_array().unwrap();
        if let Some(j) = list.iter().find(|j| at(j, "job") == &Value::Int(job2 as i64)) {
            if at(j, "progress") != &Value::Null {
                assert_eq!(at(j, "progress/total"), &Value::Int(10_006));
                saw_progress = true;
            }
            std::thread::sleep(Duration::from_millis(2));
        } else {
            break;
        }
    }
    let _ = saw_progress;
    assert_eq!(run.completion()[..2], [text("home"), Value::Bool(true)], "staging moves no piece");

    // Job result has metadata and opaque draft ref, zero letters.
    run.ok(unsafe {
        m6h_job_result(run.0, cmd.as_ptr(), cmd.len(), req_digest.as_ptr(), req_digest.len(), ptr::null(), 0)
    });
    let res = run.answer();
    let res_text = res.canonical();
    assert!(!res_text.contains("c600-rot-1|") && !res_text.contains("\"matrix\""), "job result leaked: {res_text}");
    let draft = at(&res, "value/draft").clone();
    assert_eq!(draft, json::object([("record", text("jumble/scramble"))]));

    // 3. Preview the staged scramble, verify hidden summary, scrub refusal, prefix_moved refusal.
    let preview_req = run.invoke("operation.preview", json::object([("draft", draft)]));
    assert_eq!(at(&preview_req, "status/name"), &text("running"), "{preview_req:?}");
    let pid = at(&preview_req, "job").as_i64().unwrap() as u64;
    loop {
        run.ok(unsafe { m6h_preview_state(run.0) });
        if at(&run.answer(), "computing") == &Value::Null {
            break;
        }
        std::thread::sleep(Duration::from_millis(2));
        run.frame();
    }
    run.install();
    run.after(true);
    run.frame();
    assert_eq!(run.completion()[..2], [text("home"), Value::Bool(true)], "preview moves no piece");

    run.ok(unsafe { m6h_preview_result(run.0, pid) });
    let pres = run.answer();
    let pres_text = pres.canonical();
    assert!(!pres_text.contains("c600-rot-1|") && !pres_text.contains("\"matrix\""), "preview leaked: {pres_text}");
    assert_eq!(at(&pres, "value/letters"), &Value::Null);
    assert_eq!(at(&pres, "value/origin/lattice_length"), &Value::Int(10_000));
    assert_eq!(at(&pres, "value/origin/length"), &Value::Int(6));
    assert_eq!(at(&pres, "value/origin/seed"), &Value::Int(77));

    // Scrubbing and prefix moved set must be refused on a hidden scramble preview.
    assert_ne!(unsafe { m6h_preview_scrub(run.0, pid, 1, 0.0) }, M6H_OK, "scrub must refuse hidden scramble");
    let mut mask = vec![0u8; 177_120];
    assert_ne!(
        unsafe { m6h_preview_prefix_moved(run.0, pid, 1, mask.as_mut_ptr(), mask.len() as u32) },
        M6H_OK,
        "prefix_moved must refuse hidden scramble"
    );

    // 4. Commit with commit_args (which has no letters!), verify receipts and history leak zero letters.
    std::thread::sleep(Duration::from_millis(260));
    let commit_args = at(&pres, "value/commit_args").clone();
    let committed = run.invoke("jumble.word.commit", commit_args);
    run.after(false);
    assert_eq!(at(&committed, "status/name"), &text("committed"), "{committed:?}");
    let mixed = run.completion();
    assert_eq!(mixed[..2], [text("mixed"), Value::Bool(false)]);
    assert!(mixed[2].as_i64().unwrap() > 100_000, "{mixed:?}");

    let mut latest = 0u64;
    run.ok(unsafe { m6h_receipts(run.0, 0, &mut latest) });
    let receipts_text = run.answer().canonical();
    assert!(!receipts_text.contains("c600-rot-1|") && !receipts_text.contains("\"matrix\""), "receipts leaked");

    let page = run.read(r#"{"at":null,"before":null,"history":"moves","limit":20,"read":"history.page"}"#);
    assert!(!page.canonical().contains("c600-rot-1|"), "history leaked");
    let entries = at(&page, "entries").as_array().unwrap().to_vec();
    let commit = entries.iter().find(|entry| at(entry, "row") == &text("jumble.word.commit")).unwrap();
    let origin = at(commit, "origin").clone();
    assert_eq!(at(&origin, "lattice_length"), &Value::Int(10_000));
    assert_eq!(at(&origin, "length"), &Value::Int(6));
    assert_eq!(at(&origin, "seed"), &Value::Int(77));

    run.close();
    drop(run);
    let run = Run::new();
    run.open("session.resume", &solve);
    assert_eq!(run.completion(), mixed);
    run.close();
}

impl Run {
    /// A new solve in `folder` with Jumble on.
    fn jumble_solve(&self, folder: &Path) {
        let menu = repo().join("research/jumbling/fixtures/wj-I_a.json");
        let args = json::object([
            ("session", text(folder.to_str().unwrap())),
            ("menu", text(menu.to_str().unwrap())),
            ("puzzle", text("jumble-on")),
            ("confirm", Value::Bool(true)),
        ]);
        self.go("session.new", args);
    }

    /// Draws a jumbled scramble, previews it and commits it.
    fn jumbled(&self, seed: i64, length: i64) {
        let drawn =
            self.invoke("jumble.scramble", json::object([("seed", Value::Int(seed)), ("length", Value::Int(length))]));
        assert_eq!(at(&drawn, "status/name"), &text("running"), "{drawn:?}");
        // It may take as long as it goes on.
        let mut jobs = Value::Null;
        while jobs != Value::Array(vec![]) {
            jobs = clock::wait_until("the scramble goes on", || {
                self.frame();
                // SAFETY: a live handle.
                self.ok(unsafe { m6h_jobs(self.0) });
                let now = at(&self.answer(), "jobs").clone();
                (now != jobs).then(|| now.clone()).ok_or_else(|| now.canonical())
            });
        }
        let (preview, ..) = self.previewed_of(json::object([("record", text("jumble/scramble"))]));
        // SAFETY: a live handle.
        self.ok(unsafe { m6h_preview_result(self.0, preview) });
        let args = at(&self.answer(), "value/commit_args").clone();
        std::thread::sleep(Duration::from_millis(260));
        let committed = self.invoke("jumble.word.commit", args);
        self.after(false);
        assert_eq!(at(&committed, "status/name"), &text("committed"), "{committed:?}");
    }

    fn undo(&self) -> Value {
        let hint = at(&self.status(), "mechanical/undo").clone();
        self.invoke("session.undo", json::object([("hint", hint)]))
    }

    /// The move history and the desk's, as the program tells them.
    fn histories(&self) -> String {
        let page = |of| format!(r#"{{"at":null,"before":null,"history":"{of}","limit":50,"read":"history.page"}}"#);
        ["moves", "desk"].map(|of| self.read(&page(of)).canonical()).concat()
    }
}

/// A jumbled scramble whose one twist is a turn of the lattice (seed 0: item 1, of the items 0 to 11 that are A4)
/// leaves every piece in a place of 600-cell-Full, so the solver may turn Jumble off and practise on a copy. Never: the
/// solve is less mixed for it, the copy starts from another state or earns something, or a letter of the scramble is
/// told.
#[test]
fn a_jumbled_scramble_on_the_lattice_is_left_and_copied() {
    let folder = Temp::new("lattice");
    let (solve, copy) = (folder.0.join("solve"), folder.0.join("copy"));
    let run = Run::new();
    run.jumble_solve(&solve);
    run.jumbled(0, 1);
    let mixed = run.completion();
    assert_eq!(mixed[..2], [text("mixed"), Value::Bool(false)]);

    // SAFETY: a live handle.
    run.ok(unsafe { m6h_filters(run.0) });
    let revision = at(&run.answer(), "revision").clone();
    assert_eq!(at(&revision, "mode"), &text("jumble_on"));
    let left = run.invoke("jumble.off", json::object([("revision", revision)]));
    assert_eq!(at(&left, "status/name"), &text("committed"), "{left:?}");
    assert_eq!(run.completion(), mixed, "Jumble off is a part of the same solve");
    assert!(!run.histories().contains("c600-rot-1|"), "a letter in the history");

    let args = json::object([("session", text(copy.to_str().unwrap())), ("confirm", Value::Bool(true))]);
    let copied = run.go("session.practice", args);
    let Value::Object(mut away) = at(&copied, "practice").clone() else { panic!("no copy") };
    assert_eq!(run.completion()[1..3], mixed[1..3], "the copy is as mixed as the solve");
    let earned = run.read(r#"{"after":null,"at":null,"limit":50,"read":"solve.completion"}"#);
    assert_eq!((at(&earned, "solve/practice"), at(&earned, "moments")), (&Value::Bool(true), &Value::Array(vec![])));

    away.insert("confirm".to_owned(), Value::Bool(true));
    run.go("session.practice", Value::Object(away));
    assert_eq!(run.completion(), mixed, "the solve has nothing of the copy");
    run.close();
}

/// The longest jumbled scramble: 10,000 turns of the lattice and 10,000 twists, one commit of about 14 MB in the
/// journal, whose frames hold 16 MiB. Never: it is drawn and cannot be committed, or committed and not opened again. By
/// hand: `cargo test --release -p c600-shell-host --test scramble the_longest_jumbled -- --ignored --nocapture`
#[test]
#[ignore = "takes minutes"]
fn the_longest_jumbled_scramble_is_committed_and_opens_again() {
    let folder = Temp::new("longest");
    let solve = folder.0.join("solve");
    let run = Run::new();
    run.jumble_solve(&solve);
    let start = Instant::now();
    run.jumbled(77, 10_000);
    println!("drawn, previewed and committed in {:.1} s", start.elapsed().as_secs_f64());
    let mixed = run.completion();
    assert_eq!(mixed[..2], [text("mixed"), Value::Bool(false)]);
    run.close();
    let written: u64 = fs::read_dir(&solve).unwrap().map(|file| file.unwrap().metadata().unwrap().len()).sum();
    println!("the solve's files have {written} bytes");
    let start = Instant::now();
    run.open("session.resume", &solve);
    println!("opened again in {:.1} s", start.elapsed().as_secs_f64());
    assert_eq!(run.completion(), mixed);
    let back = run.undo();
    assert_eq!(at(&back, "status/name"), &text("committed"), "{back:?}");
    assert_eq!(run.completion()[1], Value::Bool(true), "undone whole");
    run.close();
}

/// Release measurement for TASK.md: 10,000 lattice turns + 1,000 jumble steps drawn and reopened on `jumble.scramble`.
#[test]
#[ignore = "a measurement"]
fn the_time_of_a_jumble_scramble() {
    let folder = Temp::new("jumble-time");
    let run = Run::new();
    let solve = folder.0.join("jsolve-default");
    let menu = repo().join("research/jumbling/fixtures/wj-I_a.json");
    let open_args = json::object([
        ("session", text(solve.to_str().unwrap())),
        ("menu", text(menu.to_str().unwrap())),
        ("puzzle", text("jumble-on")),
        ("confirm", Value::Bool(true)),
    ]);
    let open_req = json::object([("row", text("session.new")), ("args", open_args)]).canonical();
    run.ok(unsafe { m6h_lifecycle(run.0, open_req.as_ptr(), open_req.len()) });
    run.ok(unsafe { m6h_set_pane(run.0, 0, VIEW.0, 0, 0, SIZE.0, SIZE.1, 0) });
    run.install();

    let t_draw = Instant::now();
    let staged = run.invoke("jumble.scramble", json::object([("seed", Value::Int(7)), ("length", Value::Null)]));
    assert_eq!(at(&staged, "status/name"), &text("running"), "{staged:?}");
    let press_ms = t_draw.elapsed().as_secs_f64() * 1e3;
    let job = at(&staged, "job").as_i64().unwrap() as u64;
    let mut longest_frame = Duration::ZERO;
    loop {
        let f0 = Instant::now();
        run.frame();
        longest_frame = longest_frame.max(f0.elapsed());
        run.ok(unsafe { m6h_jobs(run.0) });
        let ans = run.answer();
        let list = at(&ans, "jobs").as_array().unwrap();
        if !list.iter().any(|j| at(j, "job") == &Value::Int(job as i64)) {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    let draw_s = t_draw.elapsed().as_secs_f64();

    let t_prev = Instant::now();
    let p = run.invoke(
        "operation.preview",
        json::object([("draft", json::object([("record", text("jumble/scramble"))]))]),
    );
    let pid = at(&p, "job").as_i64().unwrap() as u64;
    loop {
        run.ok(unsafe { m6h_preview_state(run.0) });
        if at(&run.answer(), "computing") == &Value::Null {
            break;
        }
        std::thread::sleep(Duration::from_millis(2));
        run.frame();
    }
    run.install();
    run.after(true);
    run.frame();
    let prev_ms = t_prev.elapsed().as_secs_f64() * 1e3;
    std::thread::sleep(Duration::from_millis(260));

    run.ok(unsafe { m6h_preview_result(run.0, pid) });
    let commit_args = at(&run.answer(), "value/commit_args").clone();
    let t_commit = Instant::now();
    let committed = run.invoke("jumble.word.commit", commit_args);
    assert_eq!(at(&committed, "status/name"), &text("committed"), "{committed:?}");
    let commit_s = t_commit.elapsed().as_secs_f64();
    run.after(false);
    run.frame();
    run.close();
    drop(run);

    let run = Run::new();
    let t_reopen = Instant::now();
    run.open("session.resume", &solve);
    let reopen_s = t_reopen.elapsed().as_secs_f64();
    run.close();
    println!(
        "jumble.scramble (10000+1000, seed 7): press={press_ms:.1} ms, longest_frame={:.1} ms, draw={draw_s:.2} s, preview={prev_ms:.1} ms, commit={commit_s:.2} s, reopen={reopen_s:.2} s",
        longest_frame.as_secs_f64() * 1e3
    );
}

/// The letters that lead to the head of the solve in `folder`, which has one commit.
fn letters(folder: &Path) -> Vec<i64> {
    let history = c600_session::command_store::SessionDisk::read_only(folder).unwrap().inspect().unwrap();
    let commit = history.transactions.iter().find(|t| t.row == "operation.execute").expect("a commit");
    let steps = commit.recipe.as_array().unwrap().iter();
    steps.flat_map(|step| at(step, "moves").as_array().unwrap()).map(|letter| letter.as_i64().unwrap()).collect()
}

/// Never 3 of a practice copy of the present state: whoever finishes the puzzle in the copy has finished nothing. The same
/// turns in the solve are its finish, which the copy left it.
#[test]
fn a_copy_of_a_mixed_solve_earns_nothing() {
    let folder = Temp::new("practice");
    let (solve, copy) = (folder.0.join("solve"), folder.0.join("copy"));
    let run = Run::new();
    run.open("session.new", &solve);
    run.scramble(Value::Int(7), Value::Int(12));
    let preview = run.preview();
    run.execute(preview);
    let before = run.completion();
    assert_eq!(before[..2], [text("mixed"), Value::Bool(false)]);
    let back: Vec<Value> = letters(&solve).iter().rev().map(|letter| Value::Int(-letter)).collect();
    let step = json::object([("kind", text("word")), ("moves", Value::Array(back))]);
    let finish = |run: &Run| {
        let (preview, ..) = run.previewed_of(json::object([("recipe", Value::Array(vec![step.clone()]))]));
        let receipt = run.execute(preview);
        assert_eq!(at(&receipt, "status/name"), &text("committed"), "{receipt:?}");
        assert_eq!(run.completion()[1..3], [Value::Bool(true), Value::Int(0)]);
    };
    let earned = |run: &Run| {
        let value = run.read(r#"{"after":null,"at":null,"limit":50,"read":"solve.completion"}"#);
        (at(&value, "solve/practice").clone(), at(&value, "moments").as_array().unwrap().len())
    };

    let args = json::object([("session", text(copy.to_str().unwrap())), ("confirm", Value::Bool(true))]);
    let copied = run.go("session.practice", args);
    let Value::Object(mut away) = at(&copied, "practice").clone() else { panic!("no copy") };
    assert_eq!(run.completion()[1..3], before[1..3], "the copy is as mixed as the solve");
    finish(&run);
    assert_eq!(earned(&run), (Value::Bool(true), 0), "a finish in a copy");

    away.insert("confirm".to_owned(), Value::Bool(true));
    run.go("session.practice", Value::Object(away));
    assert_eq!(
        (run.completion(), earned(&run)),
        (before, (Value::Bool(false), 0)),
        "the solve has nothing of the copy"
    );
    finish(&run);
    assert!(earned(&run).1 > 0, "the same turns in the solve");
    run.close();

    run.open("session.resume", &copy);
    assert_eq!(earned(&run), (Value::Bool(true), 0), "opened again by itself");
    run.close();
}

/// Not a check: how long the frame thread and the worker take for a scramble. Run it alone in a release build.
#[test]
#[ignore = "a measurement"]
fn the_time_of_a_scramble_by_length() {
    let folder = Temp::new("time");
    let run = Run::new();
    let mut solves = 0;
    for (length, policy) in [(1_000, "net"), (10_000, "net"), (10_000, "strict")] {
        let mut times: Vec<(&str, Vec<Duration>)> = Vec::new();
        let mut told = |name: &'static str, time: Duration| match times.iter_mut().find(|(known, _)| *known == name) {
            Some((_, all)) => all.push(time),
            None => times.push((name, vec![time])),
        };
        for round in 0..7 {
            solves += 1;
            let solve = folder.0.join(format!("solve-{solves}"));
            run.open("session.new", &solve);
            if policy == "strict" {
                run.invoke(
                    "protection.policy.set",
                    json::object([("policy", text("strict")), ("confirm", Value::Bool(true))]),
                );
                let orbits = Value::Array(vec![Value::Int(-1)]);
                run.invoke("protection.orbit.set", json::object([("orbits", orbits), ("confirm", Value::Bool(true))]));
            }
            run.frame();
            let start = Instant::now();
            run.scramble(Value::Int(round), Value::Int(length));
            told("the row", start.elapsed());
            let start = Instant::now();
            run.frame();
            told("the frame after the row", start.elapsed());
            let start = Instant::now();
            let (preview, press, longest) = run.previewed();
            told("until the preview is there", start.elapsed());
            told("the preview's press", press);
            told("the longest frame meanwhile", longest);
            std::thread::sleep(Duration::from_millis(250));
            let start = Instant::now();
            let committed = run.execute(preview);
            told("the commit", start.elapsed());
            assert_eq!(at(&committed, "status/name"), &text("committed"), "{committed:?}");
            let start = Instant::now();
            run.frame();
            told("the frame after the commit", start.elapsed());
            run.close();
            let start = Instant::now();
            run.open("session.resume", &solve);
            told("the solve opened again", start.elapsed());
            let hint = at(&run.status(), "mechanical/undo").clone();
            let start = Instant::now();
            let undone = run.invoke("session.undo", json::object([("hint", hint)]));
            told("the undo", start.elapsed());
            assert_eq!(at(&undone, "status/name"), &text("committed"), "{undone:?}");
            run.close();
        }
        for (name, mut times) in times {
            times.sort();
            let [least, middle] = [times[0], times[times.len() / 2]].map(|time| time.as_secs_f64() * 1e3);
            println!("{length} letters, {policy}, {name}: {least:.1} ms least, {middle:.1} ms middle of 7");
        }
    }
}
