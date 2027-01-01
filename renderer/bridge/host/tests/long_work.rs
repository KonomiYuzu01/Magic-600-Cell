//! K2: an act of the solver's that takes long runs beside the frame (over the C interface, with the fake core).
//!
//! What must never happen, each with its test here:
//!
//! 1. A second act is taken while the first one runs: by a row, by a key, by another solve that is opened, taken over or
//!    made. Each is refused with one sentence, and nothing of it is done later.
//! 2. A call of the window waits for the act. The worker is held by a gate here, so that such a call would never return.
//! 3. A half of the act shows: a receipt, a revision, a history or a journal between the state before and the state after.
//! 4. The act is lost, or done twice, when the solve is closed, when the window goes, or when the program dies before,
//!    during or after its write. A return over many entries that is cut there stands at a whole entry.
//! 5. Its answer reaches another solve.
//! 6. A stop leaves half of something: of the act, which goes on, or of the job that was to stop.
//! 7. An act that is short today takes another way than it had.
//! 8. The worker dies with the act, and the window says for ever that it runs, or cannot be closed; or the act is done again.
//!    Or the solve that the solver is told to open again does not open, since the lost act holds it; or another solve that
//!    stands beside it is gone, or has no receipt.
//! 9. What the window asks or reads meanwhile takes something from it: a receipt that names no solve or another one, a
//!    drawing that goes although its call is refused, a script that the editor has open and the host no longer knows, or a
//!    text that is judged for another puzzle than the open one.
//!
//! That an act belongs to the press that began it is held in `evidence`, whose tests read the private record.
#[path = "../../tests/common/mod.rs"]
mod common;

use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};
use std::{fs, ptr};

use c600_kernel::json::{self, Value};
use c600_kernel::request::{menu_request, Binding, MenuPin, Operation};
use c600_render::FakeCore;
use c600_shell_host::acts::{m6h_act, m6h_act_state, ActStep};
use c600_shell_host::lifecycle::{m6h_lifecycle, m6h_lifecycle_start, m6h_lifecycle_take};
use c600_shell_host::own_views::m6h_own_view_leave;
use c600_shell_host::pictures::{m6h_picture_add, m6h_picture_free, m6h_picture_new, m6h_picture_take};
use c600_shell_host::preview::{
    m6h_preview_bind, m6h_preview_build, m6h_preview_report, m6h_preview_result, m6h_preview_state,
};
use c600_shell_host::programs::m6h_program_text;
use c600_shell_host::readings::m6h_solve_read;
use c600_shell_host::results::{m6h_job_cancel, m6h_jobs, m6h_receipts, M6H_JOB_OPENING, M6H_JOB_SESSION};
use c600_shell_host::services::m6h_invoke_on;
use c600_shell_host::*;
use common::{functions, previews, support::SIZE, Shim};

/// So many single turns are a long way back, by the estimate, and are gone back in moments.
const TURNS: i64 = 14;
/// And so many of them the return to entry 3 of the history takes back, which leaves so many entries.
const STEPS: i64 = TURNS - 1;
const LEFT: i64 = 3;
/// So many turns of one word with Jumble on are a long commit and a long undo.
const WORD: usize = 130;
const BUSY: &str = "KN7:busy.lane_full: the session is still busy with a long ";

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..")
}

fn text(s: &str) -> Value {
    Value::String(s.into())
}

fn at<'a>(value: &'a Value, keys: &str) -> &'a Value {
    keys.split('/').fold(value, |value, key| value.get(key).unwrap_or_else(|| panic!("no {key} in {value:?}")))
}

fn number(value: &Value, keys: &str) -> i64 {
    at(value, keys).as_i64().unwrap_or_else(|| panic!("{keys} is no number in {value:?}"))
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
        let root = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("long-{name}-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        Temp(root)
    }

    fn at(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }
}

impl Drop for Temp {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}

/// What a program that died now would leave: the folder `from` as it is on the disk. The lock is not the copy's.
fn copy(from: &Path, to: &Path) {
    fs::create_dir(to).unwrap();
    for entry in fs::read_dir(from).unwrap().map(Result::unwrap) {
        let (from, to) = (entry.path(), to.join(entry.file_name()));
        match entry.file_type().unwrap().is_dir() {
            true => copy(&from, &to),
            false => {
                _ = fs::copy(from, to)
                    .or_else(|error| if entry.file_name() == "lock" { Ok(0) } else { Err(error) })
                    .unwrap()
            }
        }
    }
}

/// Holds the worker at one step of a long act until the test lets it go.
struct Gate(Arc<(Mutex<(bool, bool)>, Condvar)>);

impl Gate {
    fn at(run: &Run, step: ActStep) -> Gate {
        let gate = Arc::new((Mutex::new((false, false)), Condvar::new()));
        let held = gate.clone();
        let watch = move |now| {
            if now != step {
                return;
            }
            let (state, told) = &*held;
            let mut state = state.lock().unwrap();
            state.0 = true;
            told.notify_all();
            let (state, late) = told.wait_timeout_while(state, Duration::from_secs(300), |state| !state.1).unwrap();
            drop(state);
            assert!(!late.timed_out(), "a call of the window waits for the act");
        };
        // SAFETY: a live handle.
        unsafe { (*run.host).watch_acts(Arc::new(watch)) };
        Gate(gate)
    }

    /// The worker stands at the step.
    fn reached(self) -> Gate {
        let (state, told) = &*self.0;
        let (state, late) =
            told.wait_timeout_while(state.lock().unwrap(), Duration::from_secs(300), |state| !state.0).unwrap();
        drop(state);
        assert!(!late.timed_out(), "the act did not come to its step");
        self
    }

    fn open(&self) {
        self.0 .0.lock().unwrap().1 = true;
        self.0 .1.notify_all();
    }
}

/// A test that fails lets it go as well, since the end of its host waits for the act.
impl Drop for Gate {
    fn drop(&mut self) {
        self.open();
    }
}

struct Run {
    host: *mut ShellHost,
    shim: *mut Shim,
}

impl Drop for Run {
    fn drop(&mut self) {
        // SAFETY: the host and the shim that `new` made, each ended once.
        unsafe {
            m6h_destroy(self.host);
            drop(Box::from_raw(self.shim));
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
            let run = Run { host, shim };
            run.ok(m6h_set_viewport(host, SIZE.0, SIZE.1));
            let camera = [0., 1., 0., 0., -1., 0., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1.];
            run.ok(m6h_set_camera(host, camera.as_ptr()));
            run.ok(m6h_preview_bind(host, Some(previews::poses), Some(previews::transform)));
            run
        }
    }

    fn error(&self) -> String {
        // SAFETY: a live handle and a buffer of the length that is given.
        read(|b, n, s| unsafe { m6h_last_error(self.host, b, n, s) })
    }

    #[track_caller]
    fn ok(&self, code: i32) {
        assert_eq!(code, M6H_OK, "{}", self.error());
    }

    /// The call was refused since a long `what` has the session.
    #[track_caller]
    fn busy(&self, code: i32, what: &str) {
        assert_eq!((code, self.error()), (M6H_E_SESSION, format!("{BUSY}{what}")));
    }

    fn answer(&self) -> Value {
        // SAFETY: as in `error`.
        json::parse(read(|b, n, s| unsafe { m6h_answer(self.host, b, n, s) }).as_bytes()).unwrap()
    }

    fn lifecycle(&self, row: &str, folder: &Path) -> i32 {
        let request = request(row, folder);
        // SAFETY: a live handle and readable bytes.
        unsafe { m6h_lifecycle(self.host, request.as_ptr(), request.len()) }
    }

    /// Opens the solve in `folder`, or makes it there; the number of the opening.
    fn open(&self, row: &str, folder: &Path) -> String {
        self.ok(self.lifecycle(row, folder));
        // SAFETY: a live handle.
        self.ok(unsafe { m6h_set_pane(self.host, 0, VIEW.0, 0, 0, SIZE.0, SIZE.1, 0) });
        self.frame();
        self.opening()
    }

    fn opening(&self) -> String {
        at(&self.status(), "opening").as_str().unwrap().to_owned()
    }

    /// One frame, shown.
    fn frame(&self) {
        let (mut rows, mut count) = (vec![M6hPresented::default(); 16], 0);
        // SAFETY: a live handle, writable rows of the count that is given, and the shim, which the host uses only inside
        // its calls.
        unsafe {
            for _ in 0..2 {
                (*self.shim).fake.complete();
                self.ok(m6h_pump(self.host));
            }
            self.ok(m6h_frame(self.host, &mut M6hFrame::default()));
            let fake = &mut (*self.shim).fake;
            fake.complete();
            let last = fake.submitted.len() as u64;
            assert!(fake.show(last));
            self.ok(m6h_read_presented(self.host, rows.as_mut_ptr(), 16, &mut count));
        }
    }

    fn status(&self) -> Value {
        // SAFETY: a live handle and readable bytes.
        self.ok(unsafe { m6h_lifecycle(self.host, b"{}".as_ptr(), 2) });
        self.answer()
    }

    /// Where the open solve stands: the head and its state, and how many entries can be undone and redone.
    fn stands(&self) -> (String, i64, i64) {
        let page = self.read(r#"{"at":null,"before":null,"history":"moves","limit":100,"read":"history.page"}"#);
        let entries = at(&page, "entries").as_array().unwrap().to_vec();
        let count = |state: &str| entries.iter().filter(|entry| at(entry, "state") == &text(state)).count() as i64;
        let status = self.status();
        let state = ["revision/head", "revision/digest"].map(|key| at(&status, key).as_str().unwrap());
        (state.join(" "), count("applied"), count("undone"))
    }

    fn read(&self, request: &str) -> Value {
        // SAFETY: a live handle and readable bytes.
        self.ok(unsafe { m6h_solve_read(self.host, request.as_ptr(), request.len()) });
        at(&self.answer(), "value").clone()
    }

    fn invoke(&self, row: &str, args: &Value) -> i32 {
        let (args, mut job) = (args.canonical(), 0);
        // SAFETY: a live handle, readable bytes and a writable job.
        unsafe { m6h_invoke(self.host, row.as_ptr(), row.len(), args.as_ptr(), args.len(), &mut job) }
    }

    fn done(&self, row: &str, args: &Value) -> Value {
        self.ok(self.invoke(row, args));
        self.answer()
    }

    fn invoke_on(&self, opening: &str, row: &str, args: &Value) -> i32 {
        let (expect, args, mut job) = (expect(opening), args.canonical(), 0);
        let (expect, args) = (expect.as_bytes(), args.as_bytes());
        // SAFETY: as in `invoke`.
        unsafe {
            m6h_invoke_on(
                self.host,
                expect.as_ptr(),
                expect.len(),
                row.as_ptr(),
                row.len(),
                args.as_ptr(),
                args.len(),
                &mut job,
            )
        }
    }

    /// The window's call of an act: its code, and the number of one that runs on.
    fn act(&self, opening: &str, row: &str, args: &Value) -> (i32, u64) {
        let (expect, args, mut job, mut ticket) = (expect(opening), args.canonical(), 9, 9);
        let (expect, args) = (expect.as_bytes(), args.as_bytes());
        // SAFETY: as in `invoke`.
        let code = unsafe {
            m6h_act(
                self.host,
                expect.as_ptr(),
                expect.len(),
                row.as_ptr(),
                row.len(),
                args.as_ptr(),
                args.len(),
                &mut job,
                &mut ticket,
            )
        };
        assert_eq!(job, 0);
        (code, ticket)
    }

    fn acts(&self, row: &str, args: &Value) -> u64 {
        let (code, ticket) = self.act(&self.opening(), row, args);
        self.ok(code);
        assert_ne!(ticket, 0, "it runs on");
        ticket
    }

    /// The act that runs: its ticket, its row, and its turns, done and in all.
    fn runs(&self) -> Option<(u64, String, i64, i64)> {
        // SAFETY: a live handle.
        self.ok(unsafe { m6h_act_state(self.host) });
        let act = self.answer();
        let row = act.get("row")?.as_str().unwrap().to_owned();
        Some((number(&act, "ticket") as u64, row, number(&act, "done"), number(&act, "total")))
    }

    fn poll(&self) -> M6hKeyAnswer {
        let mut answer = M6hKeyAnswer::default();
        // SAFETY: a live handle and a writable answer.
        self.ok(unsafe { m6h_key_poll(self.host, &mut answer) });
        answer
    }

    /// Waits for the answer of `ticket`, as a window does that goes on with its frames.
    fn ends(&self, ticket: u64) -> M6hKeyAnswer {
        let until = Instant::now() + Duration::from_secs(300);
        loop {
            let answer = self.poll();
            if answer.ticket == ticket {
                return answer;
            }
            assert!(Instant::now() < until, "the act did not end");
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    fn post(&self, chord: &str) -> (i32, u64) {
        let mut ticket = 0;
        // SAFETY: a live handle, readable bytes and a writable ticket.
        let code = unsafe { m6h_key_post(self.host, chord.as_ptr(), chord.len(), 0, 0, 0, 0, &mut ticket) };
        (code, ticket)
    }

    /// The receipts after `after`, and the number of the newest.
    fn told(&self, after: u64) -> (Vec<Value>, u64) {
        let mut latest = 0;
        // SAFETY: a live handle and a writable number.
        self.ok(unsafe { m6h_receipts(self.host, after, &mut latest) });
        (at(&self.answer(), "receipts").as_array().unwrap().to_vec(), latest)
    }

    /// The same, as `(row, status)`.
    fn receipts(&self, after: u64) -> (Vec<(String, String)>, u64) {
        let (told, latest) = self.told(after);
        let said = |receipt: &Value| {
            let word = |keys: &str| at(receipt, keys).as_str().unwrap_or("-").to_owned();
            (word("row"), word("outcome"))
        };
        (told.iter().map(said).collect(), latest)
    }

    /// The preview that the newest frame drew, or 0.
    fn drawn(&self) -> i64 {
        self.frame();
        // SAFETY: a live handle.
        self.ok(unsafe { m6h_preview_report(self.host) });
        number(&self.answer(), "drawn/preview_id")
    }

    /// The editor tells of a text by `route`, of a change alone without `digest`. The puzzle and the class that the text is
    /// judged for then, and the open script that the host takes it for.
    fn tells(&self, digest: Option<&str>, route: &str) -> (Value, Value, Value, Option<String>) {
        let digest = digest.unwrap_or("");
        // SAFETY: a live handle and readable bytes.
        self.ok(unsafe {
            let (text, by) = (digest.as_ptr(), route.as_ptr());
            m6h_program_text(self.host, text, digest.len(), by, route.len(), ptr::null(), 0)
        });
        let answer = self.answer();
        let said = |key: &str| at(&answer, key).clone();
        // SAFETY: a live handle.
        (said("identity"), said("profile"), said("author"), unsafe { (*self.host).script_shown() })
    }

    fn close(&self) {
        let mut pass = 0;
        // SAFETY: a live handle and a writable answer.
        self.ok(unsafe { m6h_close_session(self.host, 0, &mut pass) });
        assert_eq!(pass, 1);
    }

    /// A solve with Jumble on in `folder`, and `TURNS` turns of it.
    fn turned(&self, folder: &Path) {
        self.open("session.new", folder);
        for turn in 0..TURNS {
            let revision = at(&self.status(), "revision").clone();
            let args =
                json::object([("cap", Value::Int(turn % 2 * 5)), ("letter", Value::Int(1)), ("revision", revision)]);
            let done = self.done("jumble.twist.menu", &args);
            assert_eq!(at(&done, "status/name"), &text("committed"), "{done:?}");
        }
        self.frame();
    }

    /// The arguments of the return to the state after the entry `target`.
    fn back_to(&self, target: i64) -> Value {
        let order = number(&self.status(), "mechanical/undo/order");
        json::object([("hint", json::object([("order", Value::Int(order)), ("target", Value::Int(target))]))])
    }

    fn undo(&self) -> Value {
        json::object([("hint", at(&self.status(), "mechanical/undo").clone())])
    }

    /// Previews a word of `WORD` turns and shows it; the arguments of its commit.
    fn word(&self) -> Value {
        let receipt = self.done("operation.preview", &draft());
        assert_eq!(at(&receipt, "status/name"), &text("running"), "{receipt:?}");
        loop {
            // SAFETY: a live handle.
            self.ok(unsafe { m6h_preview_state(self.host) });
            if at(&self.answer(), "computing") == &Value::Null {
                break;
            }
            std::thread::sleep(Duration::from_millis(2));
            self.frame();
        }
        self.frame();
        // SAFETY: a live handle.
        self.ok(unsafe { m6h_set_pane_flags(self.host, 0, 2) });
        self.frame();
        std::thread::sleep(Duration::from_millis(260));
        // SAFETY: a live handle.
        self.ok(unsafe { m6h_preview_result(self.host, number(&receipt, "job") as u64) });
        at(&self.answer(), "value/commit_args").clone()
    }

    fn jobs(&self) -> i32 {
        // SAFETY: a live handle.
        unsafe { m6h_jobs(self.host) }
    }

    /// Begins to open the solve in `folder` beside the frame, and waits until it stands; its number.
    fn begins(&self, folder: &Path) -> u64 {
        let (request, mut job) = (request("session.resume", folder), 0);
        // SAFETY: a live handle, readable bytes and a writable number.
        self.ok(unsafe { m6h_lifecycle_start(self.host, request.as_ptr(), request.len(), &mut job) });
        loop {
            self.ok(self.jobs());
            let jobs = self.answer();
            let jobs = at(&jobs, "jobs").as_array().unwrap();
            if jobs.iter().any(|one| number(one, "job") as u64 == job && at(one, "state") == &text("waiting")) {
                return job;
            }
            std::thread::sleep(Duration::from_millis(2));
        }
    }
}

fn request(row: &str, folder: &Path) -> String {
    let menu = repo().join("research/jumbling/fixtures/wj-I_a.json");
    let mut args = vec![("session", text(folder.to_str().unwrap())), ("menu", text(menu.to_str().unwrap()))];
    args.push(("puzzle", text("jumble-on")));
    args.extend((row == "session.new").then_some(("confirm", Value::Bool(true))));
    let args = Value::Object(args.into_iter().map(|(name, value)| (name.to_owned(), value)).collect());
    json::object([("row", text(row)), ("args", args)]).canonical()
}

fn expect(opening: &str) -> String {
    json::object([("opening", text(opening))]).canonical()
}

/// A word of `WORD` turns of one cap: each is legal after the last, and all are off the lattice, so each is made by itself.
fn draft() -> Value {
    let word = vec![menu_letter(57, 17); WORD];
    json::object([("draft", json::object([("letters", Value::Array(word))]))])
}

/// Item `item` at cap `cap` under the pinned I_a menu.
fn menu_letter(cap: u32, item: u64) -> Value {
    let set = "fddc8532b9184bd1b413c1032b5a7a305dd9fd1f10385d87ba6ec4fd06eb958c".to_owned();
    let order = "5a0429d2946fbf58b495d8f300e24a3fa164b1d9518ce4a5c3f4ef0a40625c3c".to_owned();
    let request = menu_request(&set, &order, item);
    let binding = Binding { request, cap, operation: Operation::MenuDirect, menu: Some(MenuPin { set, order }) };
    let Value::Object(mut fields) = binding.to_json() else { panic!("binding is an object") };
    let cap = fields.remove("cap").unwrap();
    json::object([("cap", cap), ("letter", Value::Object(fields))])
}

/// Where the solve in `folder` stands, opened anew.
fn reopened(folder: &Path) -> (String, i64, i64) {
    let run = Run::new();
    run.open("session.resume", folder);
    run.stands()
}

/// 1, 2, 3 and 6. The act is held before its first turn. Every other act is refused at once with one sentence, the frames
/// and the receipts go on as they were, and after it nothing but the act itself has happened.
#[test]
fn no_other_act_is_taken_while_one_runs_and_no_call_waits_for_it() {
    let (folder, run) = (Temp::new("alone"), Run::new());
    run.turned(&folder.at("a"));
    let (opening, before) = (run.opening(), run.stands());
    let (_, latest) = run.receipts(0);
    let (back, undo) = (run.back_to(3), run.undo());
    let turn = json::object([
        ("cap", Value::Int(3)),
        ("letter", Value::Int(1)),
        ("revision", at(&run.status(), "revision").clone()),
    ]);
    let gate = Gate::at(&run, ActStep::Turned(0));
    let ticket = run.acts("session.rollback", &back);
    let gate = gate.reached();

    for _ in 0..2 {
        assert_eq!(run.runs(), Some((ticket, "session.rollback".to_owned(), 0, STEPS)));
        run.frame();
        let long = "return";
        run.busy(run.act(&opening, "session.undo", &undo).0, long);
        run.busy(run.act(&opening, "session.rollback", &back).0, long);
        run.busy(run.invoke_on(&opening, "session.undo", &undo), long);
        run.busy(run.invoke("session.undo", &undo), long);
        run.busy(run.invoke("jumble.twist.menu", &turn), long);
        run.busy(run.post("KeyJ").0, long);
        run.busy(run.post("Ctrl+KeyZ").0, long);
        for row in ["session.new", "session.resume", "session.reset"] {
            run.busy(run.lifecycle(row, &folder.at("b")), long);
        }
        let (request, mut job) = (request("session.resume", &folder.at("a")), 0);
        // SAFETY: a live handle, readable bytes and a writable number.
        run.busy(unsafe { m6h_lifecycle_start(run.host, request.as_ptr(), request.len(), &mut job) }, long);
        // SAFETY: a live handle.
        run.busy(unsafe { m6h_key_drain(run.host) }, long);
        // A script that waits for a click goes on to wait.
        // SAFETY: a live handle.
        run.busy(unsafe { m6h_own_view_leave(run.host, 0, 0) }, long);
        run.busy(run.jobs(), long);
        assert_eq!(run.poll().ticket, 0);
        // The window's focus and the end of a held key are kept for the session.
        // SAFETY: a live handle and readable bytes.
        unsafe {
            run.ok(m6h_set_focus(run.host, M6H_FOCUS_TEXT));
            run.ok(m6h_key_up(run.host, b"KeyJ".as_ptr(), 4));
            run.ok(m6h_set_focus(run.host, M6H_FOCUS_PUZZLE));
        }
        assert_eq!(run.receipts(latest).0, []);
    }

    gate.open();
    let ended = run.ends(ticket);
    assert_eq!((ended.code, ended.press), (M6H_OK, M6H_PRESS_OTHER));
    assert_eq!(run.runs(), None);
    let (said, _) = run.receipts(latest);
    assert_eq!(said, vec![("session.rollback".to_owned(), "committed".to_owned()); said.len()]);
    let after = run.stands();
    assert_eq!((before.1, after.1, after.2), (LEFT + STEPS, LEFT, STEPS));
    run.frame();
    assert_eq!(run.stands(), after, "nothing that was refused is done later");
    // The next act is taken as ever: the session has the window's place, so a turning key turns.
    let (code, ticket) = run.post("KeyJ");
    run.ok(code);
    assert_eq!(run.ends(ticket).press, M6H_PRESS_COMMITTED);
    run.close();
}

/// 1 and 3, by the solver's own keys: the undo of a long word by Ctrl+Z, and two keys that were pressed right behind it.
#[test]
fn a_key_that_takes_long_refuses_the_keys_behind_it() {
    let (folder, run) = (Temp::new("keys"), Run::new());
    run.open("session.new", &folder.at("a"));
    let args = run.word();
    let ticket = run.acts("jumble.word.commit", &args);
    assert_eq!(run.ends(ticket).code, M6H_OK);
    let word = run.stands();
    let (_, latest) = run.receipts(0);
    let gate = Gate::at(&run, ActStep::Turned(0));
    // The three are posted before the worker has said anything of the first one, or after it: both are refused.
    let (code, undo) = run.post("Ctrl+KeyZ");
    run.ok(code);
    let behind = ["KeyJ", "Ctrl+KeyZ"].map(|chord| run.post(chord));
    let gate = gate.reached();
    assert_eq!(run.runs(), Some((undo, "session.undo".to_owned(), 0, WORD as i64)));
    for (code, ticket) in behind {
        if code == M6H_OK {
            let answer = run.ends(ticket);
            assert_eq!((answer.code, answer.press), (M6H_E_SESSION, M6H_PRESS_NONE));
        }
        assert_eq!(run.error(), format!("{BUSY}undo"));
    }
    assert_eq!(run.receipts(latest).0, []);
    gate.open();
    assert_eq!((run.ends(undo).code, run.poll().ticket), (M6H_OK, 0));
    assert_eq!(run.receipts(latest).0, [("session.undo".to_owned(), "committed".to_owned())]);
    let after = run.stands();
    assert_eq!((after.1, after.2), (word.1 - 1, word.2 + 1));
    assert_ne!(after.0, word.0);
    run.close();
}

/// 4. The program dies at a step of the act: what is on the disk then is the solve before it, or after it.
#[test]
fn a_program_that_dies_leaves_the_state_before_or_the_state_after() {
    let (folder, run) = (Temp::new("dies"), Run::new());
    let solve = folder.at("a");
    run.open("session.new", &solve);
    let args = run.word();
    let before = run.stands();
    for (n, step) in [ActStep::Turned(0), ActStep::Turned(WORD as u64 / 2), ActStep::Written].into_iter().enumerate() {
        let gate = Gate::at(&run, step);
        let (row, args) = if n == 0 { ("jumble.word.commit", args.clone()) } else { ("session.undo", run.undo()) };
        let here = run.stands();
        let ticket = run.acts(row, &args);
        let gate = gate.reached();
        let died = folder.at(&format!("died-{n}"));
        copy(&solve, &died);
        gate.open();
        assert_eq!(run.ends(ticket).code, M6H_OK);
        let after = run.stands();
        assert_ne!(after, here);
        assert_eq!(reopened(&died), if step == ActStep::Written { after.clone() } else { here });
        if n == 1 {
            assert_eq!(after.0, before.0);
            let redo = json::object([("hint", at(&run.status(), "mechanical/redo").clone())]);
            let ticket = run.acts("session.redo", &redo);
            assert_eq!(run.ends(ticket).code, M6H_OK);
        }
    }
    run.close();
}

/// 4. A return that is cut stands at a whole entry, and what it did not come to is still there.
#[test]
fn a_return_that_is_cut_stands_at_a_whole_entry() {
    let (folder, run) = (Temp::new("cut"), Run::new());
    let solve = folder.at("a");
    run.turned(&solve);
    let before = run.stands();
    let gate = Gate::at(&run, ActStep::Turned(4));
    let ticket = run.acts("session.rollback", &run.back_to(3));
    let gate = gate.reached();
    copy(&solve, &folder.at("died"));
    let (_, _, done, total) = run.runs().unwrap();
    assert_eq!((done, total), (4, STEPS));
    gate.open();
    assert_eq!(run.ends(ticket).code, M6H_OK);
    let cut = reopened(&folder.at("died"));
    assert_eq!((cut.1, cut.2), (before.1 - 4, 4));
    run.close();
}

/// 4. The solve is closed, or the window goes without a word, while the act runs: the act is there once.
#[test]
fn an_end_of_the_session_waits_for_the_act_and_keeps_it_once() {
    let folder = Temp::new("ends");
    for closes in [true, false] {
        let (run, solve) = (Run::new(), folder.at(if closes { "closed" } else { "gone" }));
        run.turned(&solve);
        let gate = Gate::at(&run, ActStep::Turned(0));
        run.acts("session.rollback", &run.back_to(3));
        let gate = gate.reached();
        let opens = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(300));
            gate.open();
        });
        if closes {
            run.close();
        }
        drop(run);
        opens.join().unwrap();
        let after = reopened(&solve);
        assert_eq!((after.1, after.2), (LEFT, STEPS), "the return is whole, and there is one");
    }
}

/// 5, 6 and 9. Another solve stands and waits: it is not taken over while the act runs, its stop is carried out at once, with
/// a receipt that names the open solve as it stands, and the act's answer is of its own solve.
#[test]
fn another_solve_that_waits_is_not_taken_over_and_can_be_stopped() {
    let (folder, run) = (Temp::new("other"), Run::new());
    run.turned(&folder.at("b"));
    run.turned(&folder.at("a"));
    let (opening, before) = (run.opening(), run.stands());
    let job = run.begins(&folder.at("b"));
    let (told, latest) = run.told(0);
    let place = at(told.last().unwrap(), "after").clone();
    let gate = Gate::at(&run, ActStep::Written);
    let ticket = run.acts("session.rollback", &run.back_to(3));
    let gate = gate.reached();
    // SAFETY: a live handle.
    run.busy(unsafe { m6h_lifecycle_take(run.host, job) }, "return");
    let mut stopped = 0;
    // SAFETY: a live handle and a writable answer.
    run.ok(unsafe { m6h_job_cancel(run.host, M6H_JOB_OPENING, job, &mut stopped) });
    assert_eq!(at(&run.answer(), "code"), &Value::Null);
    let (told, _) = run.told(latest);
    assert_eq!(told.len(), 1, "{told:?}");
    let said = |keys: &str| at(&told[0], keys).clone();
    assert_eq!((said("job"), said("outcome")), (Value::Int(job as i64), text("cancelled")));
    assert_eq!((said("opening"), said("before"), said("after")), (text(&opening), place.clone(), place));
    assert_eq!(said("history/mechanical/after/cursor"), Value::Int(before.1));
    gate.open();
    assert_eq!(run.ends(ticket).code, M6H_OK);
    let after = run.stands();
    assert_eq!((run.opening(), after.1), (opening, LEFT));
    run.close();
    assert_eq!(reopened(&folder.at("a")), after);
    assert_eq!(reopened(&folder.at("b")), before);
}

/// 6. A job of the session is stopped while the act has the session: the stop is kept, and carried out after the act. An
/// act that changed the state has ended the job by itself, and its receipt says so; the stop is about nothing then. After
/// an act that was refused the job is there still, and ends by the stop.
#[test]
fn the_stop_of_a_job_meanwhile_is_carried_out_after_the_act() {
    for (refused, why) in [(false, "KN7:cancelled.revision_replaced"), (true, "KN7:cancelled.by_user")] {
        let (folder, run) = (Temp::new(&format!("stop-{refused}")), Run::new());
        run.turned(&folder.at("a"));
        let before = run.stands();
        let staged =
            run.done("jumble.scramble", &json::object([("seed", Value::Int(7)), ("length", Value::Int(1000))]));
        let job = number(&staged, "job") as u64;
        let gate = Gate::at(&run, if refused { ActStep::Written } else { ActStep::Turned(0) });
        // A return from a state that is not the present one is refused when it has the session.
        let order = number(&run.status(), "mechanical/undo/order") - i64::from(refused);
        let hint = json::object([("order", Value::Int(order)), ("target", Value::Int(LEFT))]);
        let ticket = run.acts("session.rollback", &json::object([("hint", hint)]));
        let gate = gate.reached();
        let (_, latest) = run.receipts(0);
        let mut stopped = 9;
        // SAFETY: a live handle and a writable answer.
        run.ok(unsafe { m6h_job_cancel(run.host, M6H_JOB_SESSION, job, &mut stopped) });
        assert_eq!((stopped, at(&run.answer(), "code")), (0, &Value::Null), "asked, and not ended yet");
        gate.open();
        assert_eq!(run.ends(ticket).code, M6H_OK);
        let act = ("session.rollback".to_owned(), if refused { "refused" } else { "committed" }.to_owned());
        assert!(run.receipts(latest).0.contains(&act), "{:?}", run.receipts(latest).0);
        let until = Instant::now() + Duration::from_secs(60);
        let ended = loop {
            let of = |one: &Value| at(one, "row").as_str() == Some("jumble.scramble");
            if let Some(ended) = run.told(latest).0.into_iter().find(of) {
                break ended;
            }
            assert!(Instant::now() < until, "the stop was lost");
            run.poll();
        };
        assert_eq!((number(&ended, "job") as u64, at(&ended, "code").as_str()), (job, Some(why)));
        run.poll();
        let stops: Vec<_> = run.receipts(latest).0.into_iter().filter(|(row, _)| row == "job.stop").collect();
        assert_eq!(stops, if refused { vec![("job.stop".to_owned(), "no_effect".to_owned())] } else { vec![] });
        run.ok(run.jobs());
        assert_eq!(at(&run.answer(), "jobs").as_array().unwrap().len(), 0);
        let after = run.stands();
        assert_eq!((after.1, after.2), if refused { (before.1, before.2) } else { (LEFT, STEPS) });
        run.close();
    }
}

/// 8. The worker dies before the act's first turn, or after its write: the window hears once that nobody knows what became
/// of the act, nothing runs any more, the close ends, and the solve stands before the act or after it.
#[test]
fn a_worker_that_dies_leaves_nothing_that_runs() {
    for (name, step) in [("first", ActStep::Turned(0)), ("written", ActStep::Written)] {
        let (folder, run) = (Temp::new(&format!("worker-{name}")), Run::new());
        run.turned(&folder.at("a"));
        let before = run.stands();
        let watch = move |now| assert!(now != step, "a test ends the worker here");
        // SAFETY: a live handle.
        unsafe { (*run.host).watch_acts(Arc::new(watch)) };
        let ticket = run.acts("session.rollback", &run.back_to(3));
        let (until, mut answer) = (Instant::now() + Duration::from_secs(60), M6hKeyAnswer::default());
        while answer.ticket == 0 {
            assert!(Instant::now() < until, "the act runs for ever");
            // SAFETY: a live handle and a writable answer.
            unsafe { m6h_key_poll(run.host, &mut answer) };
        }
        assert_eq!((answer.ticket, answer.code), (ticket, M6H_E_SESSION));
        assert!(run.error().contains("nobody knows"), "{}", run.error());
        assert_eq!((run.runs(), run.poll().ticket), (None, 0));
        // SAFETY: a live handle and a writable answer.
        assert_ne!(unsafe { m6h_close_session(run.host, 0, &mut 0) }, M6H_OK, "there is no session to close");
        drop(run);
        let after = reopened(&folder.at("a"));
        assert_eq!((after.1, after.2), if name == "first" { (before.1, 0) } else { (LEFT, STEPS) });
    }
}

/// 8. The worker dies with or without another solve that stands beside the open one. The solve opens again in the same
/// window, the other one is taken over or stopped with one receipt, and the close ends.
#[test]
fn a_worker_that_dies_leaves_every_solve_to_be_opened() {
    for way in ["again", "stop", "take", "close"] {
        let (folder, run) = (Temp::new(&format!("lost-{way}")), Run::new());
        run.turned(&folder.at("b"));
        run.turned(&folder.at("a"));
        let before = run.stands();
        let job = (way != "again").then(|| run.begins(&folder.at("b")));
        // SAFETY: a live handle.
        unsafe { (*run.host).watch_acts(Arc::new(|now| assert!(now != ActStep::Turned(0), "a test ends the worker"))) };
        let ticket = run.acts("session.rollback", &run.back_to(3));
        let (until, mut answer) = (Instant::now() + Duration::from_secs(60), M6hKeyAnswer::default());
        while answer.ticket == 0 {
            assert!(Instant::now() < until, "the act runs for ever");
            // SAFETY: a live handle and a writable answer.
            unsafe { m6h_key_poll(run.host, &mut answer) };
        }
        assert_eq!((answer.ticket, answer.code), (ticket, M6H_E_SESSION));
        assert!(run.error().contains("Open the solve again"), "{}", run.error());
        // SAFETY: a live handle.
        unsafe { (*run.host).watch_acts(Arc::new(|_| ())) };
        let (_, latest) = run.told(0);
        let ends = |job: Option<u64>, outcome: &str| {
            let (told, _) = run.told(latest);
            let mine: Vec<_> = told.iter().filter(|one| at(one, "job") == &Value::Int(job.unwrap() as i64)).collect();
            assert_eq!(mine.len(), 1, "{way}: {told:?}");
            assert_eq!(at(mine[0], "outcome"), &text(outcome), "{way}");
        };
        match way {
            "take" => {
                // SAFETY: a live handle.
                run.ok(unsafe { m6h_lifecycle_take(run.host, job.unwrap()) });
                ends(job, "committed");
                assert_eq!(run.stands().1, before.1);
                run.close();
            }
            "stop" => {
                // SAFETY: a live handle and a writable answer.
                run.ok(unsafe { m6h_job_cancel(run.host, M6H_JOB_OPENING, job.unwrap(), &mut 0) });
                ends(job, "cancelled");
            }
            // SAFETY: a live handle and a writable answer.
            "close" => _ = unsafe { m6h_close_session(run.host, 0, &mut 0) },
            _ => {}
        }
        if way == "again" || way == "stop" {
            run.open("session.resume", &folder.at("a"));
            assert_eq!(run.stands().1, before.1, "{way}");
            run.close();
        }
        drop(run);
        assert_eq!(reopened(&folder.at("a")), before, "{way}");
        assert_eq!(reopened(&folder.at("b")).1, before.1, "{way}");
    }
}

/// 9. A repair that is asked for while a preview is committed is refused, and the preview stays on the screen.
#[test]
fn a_preview_that_is_refused_leaves_the_drawing() {
    let (folder, run) = (Temp::new("drawing"), Run::new());
    run.open("session.new", &folder.at("a"));
    let args = run.word();
    let drawn = run.drawn();
    assert_ne!(drawn, 0);
    let gate = Gate::at(&run, ActStep::Turned(0));
    let ticket = run.acts("jumble.word.commit", &args);
    let gate = gate.reached();
    // SAFETY: a live handle and two readable letters.
    run.busy(unsafe { m6h_preview_build(run.host, [[3, 1], [5, 1]].as_ptr(), 2) }, "commit");
    assert_eq!(run.drawn(), drawn);
    gate.open();
    assert_eq!(run.ends(ticket).code, M6H_OK);
}

/// 9. The editor goes on while the act runs: the script that it shows stays the one that the host knows, one that comes into
/// view is known too, and each text is judged for the open puzzle.
#[test]
fn a_text_is_judged_for_the_open_solve_meanwhile() {
    let (folder, run) = (Temp::new("texts"), Run::new());
    run.turned(&folder.at("a"));
    let script = |n: i64| {
        let made = run.done("file.document.new", &json::object([("kind", text("script"))]));
        assert_eq!(at(&made, "status/name"), &text("completed"), "{made:?} {n}");
        // SAFETY: a live handle.
        run.ok(unsafe { services::m6h_documents(run.host) });
        at(&run.answer(), "active").as_str().unwrap().to_owned()
    };
    let digest = c600_digest::sha256_hex(b"");
    let shown = script(1);
    let before = run.tells(Some(&digest), "opened");
    assert_eq!((at(&before.0, "puzzle"), before.3.as_ref()), (&text("jumbling"), Some(&shown)));
    let gate = Gate::at(&run, ActStep::Turned(0));
    let ticket = run.acts("session.rollback", &run.back_to(3));
    let gate = gate.reached();
    assert_eq!(run.tells(Some(&digest), "opened"), before);
    assert_eq!(run.tells(None, "typed"), before);
    assert_eq!(run.tells(Some(&digest), "typed"), before);
    gate.open();
    assert_eq!(run.ends(ticket).code, M6H_OK);
    assert_eq!(run.tells(Some(&digest), "opened"), before);
}

/// 2. A picture for a notebook is asked for while the act has the session, and no call waits for that. It comes in after it.
#[test]
fn a_picture_comes_in_after_the_act() {
    let (folder, run) = (Temp::new("picture"), Run::new());
    run.turned(&folder.at("a"));
    run.done("file.document.new", &json::object([("kind", text("notebook"))]));
    // SAFETY: a live handle.
    run.ok(unsafe { services::m6h_documents(run.host) });
    let told = run.answer();
    let opened = at(&told, "documents").as_array().unwrap().iter().find_map(|one| at(one, "number").as_i64());
    let request = json::object([
        ("after", Value::Null),
        ("caption", text("")),
        ("document", at(&told, "active").clone()),
        ("name", text("ring.png")),
        ("number", Value::Int(opened.unwrap())),
        ("opening", at(&told, "opening").clone()),
    ]);
    let take = || {
        // SAFETY: a live handle and a writable output.
        run.ok(unsafe { m6h_picture_take(run.host, &mut ptr::null_mut()) });
        run.answer()
    };
    let gate = Gate::at(&run, ActStep::Turned(0));
    let act = run.acts("session.rollback", &run.back_to(3));
    let gate = gate.reached();
    let (request, mut picture, mut ticket) = (request.canonical(), ptr::null_mut(), 0);
    // SAFETY: a live handle, readable bytes, writable outputs, and an object that is freed once.
    unsafe {
        let bytes = b"\x89PNG\r\n\x1a\n and more";
        assert_eq!(m6h_picture_new(bytes.as_ptr(), bytes.len(), &mut picture), M6H_OK);
        run.ok(m6h_picture_add(run.host, request.as_ptr(), request.len(), picture, &mut ticket));
        m6h_picture_free(picture);
    }
    for _ in 0..3 {
        let told = take();
        assert_eq!((at(&told, "ticket"), at(&told, "waits")), (&Value::Null, &Value::Bool(true)));
    }
    gate.open();
    assert_eq!(run.ends(act).code, M6H_OK);
    let end = Instant::now() + Duration::from_secs(60);
    let told = loop {
        let told = take();
        if at(&told, "ticket") != &Value::Null {
            break told;
        }
        assert!(Instant::now() < end, "the picture does not come");
        std::thread::sleep(Duration::from_millis(1));
    };
    assert_eq!((number(&told, "ticket"), at(&told, "code")), (ticket as i64, &Value::Null), "{told:?}");
    assert_eq!(at(&told, "cell/name"), &text("ring.png"));
}

/// 7. What is short is answered in the call, as `m6h_invoke_on` does, and so is what the call has to refuse.
#[test]
fn a_short_act_is_answered_in_its_call() {
    let (folder, run) = (Temp::new("short"), Run::new());
    run.turned(&folder.at("a"));
    let (opening, before) = (run.opening(), run.stands());
    let undo = run.undo();
    let (code, ticket) = run.act(&opening, "session.undo", &undo);
    run.ok(code);
    let receipt = run.answer();
    assert_eq!((ticket, at(&receipt, "status/name")), (0, &text("committed")));
    assert_eq!(run.stands().1, before.1 - 1);
    // A hint that is out of date, and an opening that the window has left.
    let (code, ticket) = run.act(&opening, "session.undo", &undo);
    run.ok(code);
    assert_eq!((ticket, at(&run.answer(), "status/name")), (0, &text("refused")));
    let back = run.back_to(3);
    let (code, ticket) = run.act("another", "session.rollback", &back);
    run.ok(code);
    assert_eq!((ticket, run.stands().1), (0, before.1 - 1));
    run.close();
}

/// The preview of a long word says how many of its letters are turned.
#[test]
fn a_preview_says_how_far_it_is() {
    let (folder, run) = (Temp::new("far"), Run::new());
    run.open("session.new", &folder.at("a"));
    let held = Arc::new((Mutex::new(false), Condvar::new()));
    let gate = held.clone();
    let watch = move |step| {
        if matches!(step, computing::PreviewStep::Letter(_, letter) if letter == WORD - 1) {
            let state = gate.0.lock().unwrap();
            drop(gate.1.wait_while(state, |open| !*open).unwrap());
        }
    };
    // SAFETY: a live handle.
    unsafe { (*run.host).watch_previews(Arc::new(watch)) };
    run.done("operation.preview", &draft());
    let until = Instant::now() + Duration::from_secs(300);
    loop {
        // SAFETY: a live handle.
        run.ok(unsafe { m6h_preview_state(run.host) });
        let answer = run.answer();
        let computing = at(&answer, "computing");
        assert_eq!(number(computing, "letters"), WORD as i64);
        if number(computing, "done") == WORD as i64 - 1 {
            break;
        }
        assert!(Instant::now() < until, "the preview does not say it");
        std::thread::sleep(Duration::from_millis(2));
    }
    *held.0.lock().unwrap() = true;
    held.1.notify_all();
}
