//! K2's wiring package P1 through the host's C interface, over the bridge's C shim and the fake core: one
//! reconciliation after every command, a durable commit whose picture fails, the receipts, the jobs and the checker's
//! record. Every result is a synthetic fixture outcome, not a GPU run and not input evidence.

#[path = "../../tests/common/mod.rs"]
mod common;
mod observation;

use std::path::{Path, PathBuf};
use std::ptr;
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use std::{io, thread};

use c600_command::digest;
use c600_kernel::json::{self, Value};
use c600_render::abi::SLOTS;
use c600_render::{CoreAbi, EngineImage, FakeCore};
use c600_session::disk::{Disk, FsDisk};
use c600_shell_host::preload::load_exact;
use c600_shell_host::results::*;
use c600_shell_host::services::m6h_invoke_on;
use c600_shell_host::turns::{Opening, Puzzle, Turns};
use c600_shell_host::*;
use common::support::SIZE;
use common::{functions, Shim};

const CAMERA: [f32; 16] = [0.0, 1.0, 0.0, 0.0, -1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0];

fn checkout() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..")
}

fn path(path: PathBuf) -> String {
    path.to_str().expect("a UTF-8 path").to_owned()
}

/// A session folder that does not exist yet, under the build's own temporary folder (never %TEMP%).
fn fresh(name: &str) -> String {
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("p1-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    path(folder)
}

fn menu() -> String {
    path(checkout().join("research/jumbling/fixtures/wj-I_a.json"))
}

fn int(value: i64) -> Value {
    Value::Int(value)
}

fn string(value: &str) -> Value {
    Value::String(value.to_owned())
}

/// The value at `at`, field names separated by `/`.
fn field(value: &Value, at: &str) -> Value {
    at.split('/').fold(value.clone(), |value, key| {
        value.get(key).cloned().unwrap_or_else(|| panic!("no `{key}` of `{at}` in {}", value.canonical()))
    })
}

/// A JSON text a call sizes and writes as [`m6h_answer`] does.
fn read(call: impl Fn(*mut u8, u32, &mut u32) -> i32) -> String {
    let mut size = 0u32;
    assert_eq!(call(ptr::null_mut(), 0, &mut size), M6H_E_INVALID_ARGUMENT);
    let mut buffer = vec![0u8; size as usize];
    assert_eq!(call(buffer.as_mut_ptr(), size, &mut size), M6H_OK);
    assert_eq!(buffer.pop(), Some(0));
    String::from_utf8(buffer).expect("UTF-8")
}

struct Run {
    shim: *mut Shim,
    host: *mut ShellHost,
    folder: String,
}

impl Run {
    /// A host on the fake core without a session, and the name of a fresh folder for one.
    fn empty(name: &str) -> Run {
        let shim = Box::into_raw(Box::new(Shim { fake: FakeCore::on_surface(SIZE), pad: 0 }));
        let assets = path(checkout().join("assets"));
        let mut host = ptr::null_mut();
        // SAFETY: the table is the shim's, the context a live shim, and the path's bytes are readable.
        let code = unsafe { m6h_create(&functions(), shim.cast(), assets.as_ptr(), assets.len(), &mut host) };
        assert_eq!(code, M6H_OK);
        let run = Run { shim, host, folder: fresh(name) };
        // SAFETY: a live handle and 16 readable floats.
        unsafe {
            run.ok(m6h_set_viewport(host, SIZE.0, SIZE.1));
            run.ok(m6h_set_camera(host, CAMERA.as_ptr()));
        }
        run
    }

    /// A host on the fake core with its first publication installed and `puzzle`'s session open in a fresh folder.
    fn open(name: &str, puzzle: u32) -> Run {
        let run = Run::empty(name);
        let menu = menu();
        // SAFETY: a live handle and readable bytes.
        unsafe {
            run.ok(m6h_open_session(
                run.host,
                puzzle,
                run.folder.as_ptr(),
                run.folder.len(),
                menu.as_ptr(),
                menu.len(),
                ptr::null(),
                0,
                ptr::null_mut(),
            ));
        }
        run.settle();
        run
    }

    fn error(&self) -> String {
        // SAFETY: a live handle; `read` gives the buffer its size.
        read(|buffer, size, out| unsafe { m6h_last_error(self.host, buffer, size, out) })
    }

    fn answer(&self) -> Value {
        // SAFETY: a live handle; `read` gives the buffer its size.
        let text = read(|buffer, size, out| unsafe { m6h_answer(self.host, buffer, size, out) });
        json::parse(text.as_bytes()).expect("the answer is JSON")
    }

    fn ok(&self, code: i32) {
        assert_eq!(code, M6H_OK, "{}", self.error());
    }

    #[allow(clippy::mut_from_ref)]
    fn fake(&self) -> &mut FakeCore {
        // SAFETY: the host uses the shim only inside its calls, never at the same time as the test.
        unsafe { &mut (*self.shim).fake }
    }

    fn pump(&self) -> i32 {
        // SAFETY: a live handle.
        unsafe { m6h_pump(self.host) }
    }

    fn recover(&self) -> i32 {
        // SAFETY: a live handle.
        unsafe { m6h_recover(self.host) }
    }

    /// Adopts the pending head, then ends the fake device's uploads and installs what is ready.
    fn settle(&self) {
        for _ in 0..2 {
            self.fake().complete();
            self.ok(self.pump());
        }
    }

    /// A key-down and its key-up: the press it was and the engine revision after it.
    fn press(&self, chord: &str) -> (u32, u64) {
        let mut key = M6hKey::default();
        // SAFETY: a live handle, readable bytes and a writable row.
        unsafe {
            self.ok(m6h_key_down(self.host, chord.as_ptr(), chord.len(), 0, &mut key));
            self.ok(m6h_key_up(self.host, chord.as_ptr(), chord.len()));
        }
        (key.press, key.engine_revision)
    }

    /// Sends `row` through [`m6h_invoke`]: the layer's receipt and the job it started, or 0.
    fn invoke(&self, row: &str, args: Value) -> (Value, u64) {
        let args = args.canonical();
        let mut job = 0;
        // SAFETY: a live handle, readable bytes and a writable job.
        self.ok(unsafe { m6h_invoke(self.host, row.as_ptr(), row.len(), args.as_ptr(), args.len(), &mut job) });
        (self.answer(), job)
    }

    /// The engine revisions the core adopted.
    fn adopted(&self) -> Vec<u64> {
        self.fake().adoptions.iter().map(|adoption| adoption.0).collect()
    }

    /// The receipts after number `after`.
    fn receipts(&self, after: u64) -> Vec<Value> {
        let mut latest = 0;
        // SAFETY: a live handle and a writable number.
        self.ok(unsafe { m6h_receipts(self.host, after, &mut latest) });
        let answer = self.answer();
        assert_eq!((field(&answer, "version"), field(&answer, "latest")), (int(1), int(latest as i64)));
        field(&answer, "receipts").as_array().expect("a list").to_vec()
    }

    /// The newest receipt.
    fn receipt(&self) -> Value {
        self.receipts(0).pop().expect("a receipt")
    }

    /// Registers `tool.m.go`, whose program job the test runs itself.
    fn tool(&self) {
        let [module, entry, label] = ["m", "go", "Go"];
        // SAFETY: a live handle and readable bytes.
        self.ok(unsafe {
            m6h_register_row(
                self.host,
                module.as_ptr(),
                module.len(),
                entry.as_ptr(),
                entry.len(),
                label.as_ptr(),
                label.len(),
                ptr::null(),
                0,
            )
        });
    }

    /// Starts `tool.m.go` and takes its job.
    fn start(&self) -> u64 {
        let (receipt, job) = self.invoke("tool.m.go", json::object([]));
        assert_ne!(job, 0, "{}", receipt.canonical());
        let mut taken = 0;
        // SAFETY: a live handle and a writable job.
        self.ok(unsafe { m6h_take_job(self.host, &mut taken) });
        assert_eq!(taken, job);
        job
    }

    /// Reports the job with `value`: the layer's receipt, or null when it no longer holds the job.
    fn finish(&self, job: u64, value: &str) -> Value {
        // SAFETY: a live handle and readable bytes.
        self.ok(unsafe { m6h_finish_job(self.host, job, value.as_ptr(), value.len(), ptr::null(), 0, ptr::null(), 0) });
        self.answer()
    }

    fn jobs(&self) -> Value {
        // SAFETY: a live handle.
        self.ok(unsafe { m6h_jobs(self.host) });
        self.answer()
    }

    fn cancel(&self, owner: u32, job: u64) -> (u32, Value) {
        let mut cancelled = u32::MAX;
        // SAFETY: a live handle and a writable flag.
        self.ok(unsafe { m6h_job_cancel(self.host, owner, job, &mut cancelled) });
        (cancelled, self.answer())
    }

    /// The typed result of `receipt`'s command, read by its three names.
    fn result(&self, receipt: &Value) -> Value {
        let [command, request, digest] = ["command", "request", "result/digest"]
            .map(|name| field(receipt, name).as_str().unwrap_or_else(|| panic!("no {name}")).to_owned());
        // SAFETY: a live handle and readable bytes.
        self.ok(unsafe {
            m6h_job_result(
                self.host,
                command.as_ptr(),
                command.len(),
                request.as_ptr(),
                request.len(),
                digest.as_ptr(),
                digest.len(),
            )
        });
        self.answer()
    }

    fn record(&self, on: u32) -> i32 {
        // SAFETY: a live handle.
        unsafe { m6h_record(self.host, on) }
    }

    fn lines(&self) -> Vec<Value> {
        let mut count = 0;
        // SAFETY: a live handle and a writable count.
        self.ok(unsafe { m6h_record_lines(self.host, &mut count) });
        let lines = self.answer().as_array().expect("a list").to_vec();
        assert_eq!(lines.len(), count as usize);
        lines
    }

    /// Submits a frame, confirms it and reads its row.
    fn show(&self) -> M6hPresented {
        let (code, frame) = self.frame();
        self.ok(code);
        assert_eq!(frame.held, 0);
        self.fake().complete();
        let newest = self.fake().submitted.len() as u64;
        assert!(self.fake().show(newest), "the frame is confirmed");
        let mut rows = [M6hPresented::default(); 8];
        let mut count = 0;
        // SAFETY: a live handle, eight writable rows and a writable count.
        self.ok(unsafe { m6h_read_presented(self.host, rows.as_mut_ptr(), 8, &mut count) });
        rows[..count as usize].last().copied().expect("a confirmed frame")
    }

    fn frame(&self) -> (i32, M6hFrame) {
        let mut frame = M6hFrame::default();
        // SAFETY: a live handle and a writable row.
        (unsafe { m6h_frame(self.host, &mut frame) }, frame)
    }

    /// Has the core adopt `revision` behind the host's back, so that it refuses the host's next adoption at it: the
    /// picture of a commit that is durable already fails.
    fn occupy(&self, revision: u64) {
        let labels: Vec<u32> = (0..SLOTS as u32).collect();
        let image = EngineImage { revision, labels: &labels, pose: None, digest: [0; 32] };
        assert_eq!(self.fake().engine_adopt(&image), Ok(revision));
    }

    /// Closes the session on the frame that showed `shown`: whether the control passed, and its record.
    fn close(&self, shown: u64) -> (bool, Value) {
        let mut pass = u32::MAX;
        // SAFETY: a live handle and a writable flag.
        self.ok(unsafe { m6h_close_session(self.host, shown, &mut pass) });
        // SAFETY: a live handle; `read` gives the buffer its size.
        let text = read(|buffer, size, out| unsafe { m6h_check(self.host, buffer, size, out) });
        (pass == 1, json::parse(text.as_bytes()).expect("the record is JSON"))
    }
}

impl Drop for Run {
    fn drop(&mut self) {
        // SAFETY: the handle is not used again; the shim outlives it.
        unsafe {
            m6h_destroy(self.host);
            drop(Box::from_raw(self.shim));
        }
        let _ = std::fs::remove_dir_all(&self.folder);
    }
}

/// A receipt's display state and the engine revision that shows it.
fn shown(receipt: &Value) -> (String, i64) {
    let state = field(receipt, "display/state").as_str().expect("a state").to_owned();
    (state, field(receipt, "display/engine_revision").as_i64().expect("a revision"))
}

/// What a receipt says a command did: its row, its outcome, which history changed and how, and the cursor and length of
/// the mechanical history after it.
fn did(receipt: &Value) -> [String; 6] {
    let text = |at: &str| match field(receipt, at) {
        Value::Null => "-".to_owned(),
        Value::String(text) => text,
        other => other.canonical(),
    };
    [
        text("row"),
        text("outcome"),
        text("history/changed"),
        text("history/how"),
        text("history/mechanical/after/cursor"),
        text("history/mechanical/after/length"),
    ]
}

/// The arguments of the next undo or redo, from the newest receipt alone.
fn step_back(receipt: &Value, way: &str) -> Value {
    step_of(receipt, "mechanical", way)
}

/// The arguments of the next step `way` of the history `side`, as the receipt gives them.
fn step_of(receipt: &Value, side: &str, way: &str) -> Value {
    json::object([("hint", field(receipt, &format!("history/{side}/{way}"))), ("confirm", Value::Bool(true))])
}

/// `args` with the field at `at` replaced.
fn with(args: &Value, at: &[&str], value: Value) -> Value {
    let Some((name, rest)) = at.split_first() else { return value };
    let mut fields = args.as_object().expect("an object").clone();
    let inner = with(&fields[*name], rest, value);
    fields.insert((*name).to_owned(), inner);
    Value::Object(fields)
}

/// The one element of the list `name` of `answer`.
fn only(answer: &Value, name: &str) -> Value {
    let list = field(answer, name);
    let list = list.as_array().expect("a list");
    assert_eq!(list.len(), 1, "`{name}` of {}", answer.canonical());
    list[0].clone()
}

fn hint(order: i64, target: i64) -> Value {
    json::object([("hint", json::object([("order", int(order)), ("target", int(target))]))])
}

/// `grip.rebind` of a session that has no slot map yet: a workspace record, which moves no piece.
fn rebind() -> Value {
    let slot = json::object([("cap", int(3)), ("frame", string("f0"))]);
    json::object([
        ("anchor", int(17)),
        ("expected_map", string(&digest(&Value::Null))),
        ("map", Value::Array(vec![slot])),
    ])
}

/// Item 1: what goes to the adoption worker follows from the mechanical state, not from the row's name or its route.
#[test]
fn an_undo_sent_by_invoke_reaches_the_adoption_worker_and_a_protection_change_does_not() {
    let run = Run::open("invoke-undo", M6H_PUZZLE_JUMBLE_OFF);
    assert_eq!(run.press("KeyJ"), (M6H_PRESS_COMMITTED, 2));
    run.settle();
    for (row, order, adopted) in [("session.undo", 1, 3), ("session.redo", 2, 4)] {
        let (receipt, _) = run.invoke(row, hint(order, 1));
        assert_eq!(field(&receipt, "status/name"), string("committed"), "{}", receipt.canonical());
        run.settle();
        assert_eq!(run.adopted().last(), Some(&adopted), "`{row}` is drawn");
    }

    let orbits = json::object([("orbits", Value::Array(vec![int(0)]))]);
    for (row, args) in [("protection.orbit.set", orbits), ("grip.rebind", rebind())] {
        let (receipt, _) = run.invoke(row, args);
        assert_eq!(field(&receipt, "status/name"), string("completed"), "{}", receipt.canonical());
        run.settle();
        assert_eq!(run.adopted(), [1, 2, 3, 4], "`{row}` moves no piece, so nothing is drawn again");
    }
}

/// Item 2: the core refuses the picture of a commit that is durable already. The commit stays, the calls that draw
/// answer that the display awaits recovery, and the recovery completes the picture without sending the command again.
#[test]
fn a_picture_that_fails_waits_for_the_recovery_and_the_commit_stays() {
    let run = Run::open("picture", M6H_PUZZLE_JUMBLE_OFF);
    run.occupy(2);
    assert_eq!(run.press("KeyJ"), (M6H_PRESS_COMMITTED, 2), "the commit does not wait for its picture");
    assert_eq!(shown(&run.receipt()), ("pending".to_owned(), 2));
    for _ in 0..2 {
        assert_eq!(run.pump(), M6H_E_UNAVAILABLE, "{}", run.error());
        assert!(run.error().contains("display awaiting recovery"), "{}", run.error());
    }
    let submitted = run.fake().submitted.len();
    assert_eq!(run.frame().0, M6H_E_UNAVAILABLE, "{}", run.error());
    assert_eq!(run.fake().submitted.len(), submitted, "no frame shows the older state as the current one");
    let receipt = run.receipt();
    assert_eq!(field(&receipt, "outcome"), string("committed"));
    assert_eq!(shown(&receipt), ("awaiting_recovery".to_owned(), 2));

    run.ok(run.recover());
    run.settle();
    assert_eq!(run.adopted(), [1, 2, 3], "the recovery adopts the session's head at the next revision");
    let (code, frame) = run.frame();
    assert_eq!((code, frame.engine_revision, frame.publication_revision), (M6H_OK, 3, 3));
    let receipts = run.receipts(1);
    assert_eq!(receipts.len(), 1, "the recovery is no command");
    assert_eq!(shown(&receipts[0]), ("current".to_owned(), 2));
    let (pass, record) = run.close(3);
    assert!(pass, "{}", record.canonical());
    assert_eq!(field(&record, "committed"), int(1), "the twist was sent once");
}

/// A picture that failed before the session closed needs none any more: the recovery ends the wait.
#[test]
fn a_recovery_after_the_close_ends_the_wait_for_a_picture() {
    let run = Run::open("closed", M6H_PUZZLE_JUMBLE_OFF);
    run.occupy(2);
    assert_eq!(run.press("KeyJ"), (M6H_PRESS_COMMITTED, 2));
    assert_eq!(run.pump(), M6H_E_UNAVAILABLE, "{}", run.error());
    run.close(1);
    assert_eq!(run.pump(), M6H_E_UNAVAILABLE, "{}", run.error());
    run.ok(run.recover());
    run.ok(run.pump());
    assert_eq!(run.adopted(), [1, 2], "no session, no new picture");
}

/// Item 8: a session with an undo closes on its journal.
#[test]
fn the_closing_check_passes_after_an_undo() {
    let run = Run::open("close-undo", M6H_PUZZLE_JUMBLE_OFF);
    assert_eq!(run.press("KeyJ"), (M6H_PRESS_COMMITTED, 2));
    assert_eq!(run.press("Ctrl+KeyZ"), (M6H_PRESS_OTHER, 3));
    run.settle();
    let (pass, record) = run.close(3);
    assert!(pass, "{}", record.canonical());
    assert_eq!(field(&record, "reopened"), field(&record, "live"));
}

/// The Console's Again (owner, 31 December 2026): a key's turn of the full puzzle is made once more with the arguments of its own
/// receipt, for the opening that the receipt names and for no other one.
#[test]
fn a_keyed_turn_is_made_once_more_by_the_arguments_of_its_receipt() {
    let run = Run::open("again", M6H_PUZZLE_JUMBLE_OFF);
    assert_eq!(run.press("KeyJ"), (M6H_PRESS_COMMITTED, 2));
    let first = run.receipt();
    let again = |opening: Value| {
        let (expect, args) = (json::object([("opening", opening)]).canonical(), field(&first, "args").canonical());
        let (row, mut job) = ("twist.apply", 0);
        // SAFETY: a live handle, readable bytes and a writable job.
        run.ok(unsafe {
            m6h_invoke_on(
                run.host,
                expect.as_ptr(),
                expect.len(),
                row.as_ptr(),
                row.len(),
                args.as_ptr(),
                args.len(),
                &mut job,
            )
        });
    };
    again(string("another opening"));
    assert_eq!(field(&run.receipt(), "sequence"), field(&first, "sequence"), "it turns in another solve");
    again(field(&first, "opening"));
    let second = run.receipt();
    assert_eq!(did(&second), ["twist.apply", "committed", "mechanical", "step", "2", "2"]);
    for part in ["args", "letters"] {
        assert_eq!(field(&second, part), field(&first, part), "another turn");
    }
    run.settle();
}

/// Item 3 and item 1 together: a mixed session with Jumble on. Each receipt alone says what the command did to the
/// histories and which state shows it, the shell takes the next undo's arguments from it, and only a changed state
/// reaches the adoption worker.
#[test]
fn a_mixed_sequence_gives_each_command_its_receipt_and_only_new_states_a_picture() {
    let run = Run::open("mixed", M6H_PUZZLE_JUMBLE_ON);
    let opening = run.receipts(0);
    assert_eq!(opening.len(), 1);
    assert_eq!((field(&opening[0], "source"), field(&opening[0], "before")), (string("session"), Value::Null));
    let next = |expected: [&str; 6], revision: u64| {
        let receipts = run.receipts(1);
        let receipt = receipts.last().expect("a receipt").clone();
        assert_eq!(field(&receipt, "sequence"), int(receipts.len() as i64 + 1), "one receipt a command");
        assert_eq!(did(&receipt), expected, "{}", receipt.canonical());
        run.settle();
        assert_eq!(shown(&run.receipt()), ("current".to_owned(), revision as i64));
        assert_eq!(run.adopted(), (1..=revision).collect::<Vec<_>>(), "after `{}`", expected[0]);
        receipt
    };
    let twist_row = "jumble.twist.menu";

    assert_eq!(run.press("KeyJ").0, M6H_PRESS_COMMITTED);
    let twist = next([twist_row, "committed", "mechanical", "step", "2", "2"], 3);
    assert_eq!((field(&twist, "source"), field(&twist, "ticket")), (string("key"), Value::Null));
    assert_eq!(field(&twist, "letters").canonical(), r#"[{"cap":0,"item":1}]"#);
    let args = field(&twist, "args");
    let turned = field(&twist, "after/digest");
    assert_ne!(turned, field(&twist, "before/digest"));

    run.invoke("session.undo", step_back(&twist, "undo"));
    let undo = next(["session.undo", "committed", "mechanical", "undo", "1", "2"], 4);
    assert_eq!(field(&undo, "after/digest"), field(&twist, "before/digest"));
    run.invoke("session.redo", step_back(&undo, "redo"));
    let redo = next(["session.redo", "committed", "mechanical", "redo", "2", "2"], 5);
    assert_eq!(field(&redo, "after/digest"), turned);

    // The opening's `jumble.on` is the first step of the moves. Protection is a step of no history and moves no piece.
    run.invoke("protection.orbit.set", json::object([("orbits", Value::Array(vec![int(0)]))]));
    let protect = next(["protection.orbit.set", "committed", "none", "-", "2", "2"], 5);
    assert_eq!(field(&protect, "history/desk/after").canonical(), r#"{"cursor":0,"length":0}"#);
    assert_eq!(field(&protect, "after/digest"), turned);
    assert_eq!(run.press("KeyJ").0, M6H_PRESS_REFUSED);
    let refused = next([twist_row, "refused", "none", "-", "2", "2"], 5);
    assert_eq!(field(&refused, "code"), string("KN2:protection.piece_would_move"));
    assert_eq!(field(&refused, "before"), field(&refused, "after"));
    // The undo takes the turn beneath the lock, and the lock keeps it.
    run.invoke("session.undo", step_back(&refused, "undo"));
    let kept = next(["session.undo", "refused", "none", "-", "2", "2"], 5);
    assert_eq!(field(&kept, "code"), string("KN2:protection.piece_would_move"));
    run.invoke("protection.orbit.unlock", json::object([("confirm", Value::Bool(true)), ("orbit", int(0))]));
    let unlocked = next(["protection.orbit.unlock", "committed", "none", "-", "2", "2"], 5);
    run.invoke("session.undo", step_back(&unlocked, "undo"));
    let free = next(["session.undo", "committed", "mechanical", "undo", "1", "2"], 6);

    // A refused twist and a twist by the menu's identity leave the redo that is there.
    run.invoke(twist_row, args.clone());
    let stale = next([twist_row, "refused", "none", "-", "1", "2"], 6);
    let request = field(&args, "letter/request").as_str().expect("a request").to_owned();
    let request = format!("{}|0\n", request.trim_end().rsplit_once('|').expect("an item").0);
    let identity = with(&args, &["letter", "request"], string(&request));
    run.invoke(twist_row, with(&identity, &["revision"], field(&free, "after")));
    let nothing = next([twist_row, "no_effect", "none", "-", "1", "2"], 6);
    assert_eq!(field(&nothing, "code"), string("KN2:input.recipe_shape"));
    for receipt in [&stale, &nothing] {
        let sides = ["mechanical", "workspace", "desk"];
        let histories = |at| sides.map(|side| field(receipt, &format!("history/{side}/{at}")));
        assert_eq!(histories("before"), histories("after"));
        assert_ne!(field(receipt, "history/mechanical/redo"), Value::Null);
        assert_eq!(field(receipt, "history/mechanical/redo"), field(&free, "history/mechanical/redo"));
    }

    // A record is a step of the desk, and leaves the turn its redo.
    run.invoke("grip.rebind", rebind());
    let record = next(["grip.rebind", "committed", "desk", "step", "1", "2"], 6);
    assert_eq!(field(&record, "history/desk/after").canonical(), r#"{"cursor":1,"length":1}"#);
    assert_eq!(field(&record, "history/desk/redo"), Value::Null);
    run.invoke("desk.undo", step_of(&record, "desk", "undo"));
    let undone = next(["desk.undo", "committed", "desk", "undo", "1", "2"], 6);
    run.invoke("desk.redo", step_of(&undone, "desk", "redo"));
    let again = next(["desk.redo", "committed", "desk", "redo", "1", "2"], 6);
    run.invoke("session.redo", step_back(&again, "redo"));
    let turned_again = next(["session.redo", "committed", "mechanical", "redo", "2", "2"], 7);
    assert_eq!(field(&turned_again, "after/digest"), turned);
    assert_eq!(field(&turned_again, "history/desk/after"), field(&record, "history/desk/after"));

    // A whole word commits only after a frame showed its preview: `preview_commit.rs` reads its receipt.
    assert_eq!(run.frame().0, M6H_OK);
    let (pass, control) = run.close(7);
    assert!(pass, "{}", control.canonical());
    assert_eq!(field(&control, "form"), string("journal"));
}

/// A second twist overtakes the picture of the first: the display never goes back, and a picture that failed for the
/// first needs no recovery once the second is installed.
#[test]
fn a_late_picture_overtaken_by_a_second_one_needs_no_recovery() {
    let run = Run::open("overtaken", M6H_PUZZLE_JUMBLE_OFF);
    assert_eq!(run.press("KeyJ"), (M6H_PRESS_COMMITTED, 2));
    assert_eq!(run.press("KeyK"), (M6H_PRESS_COMMITTED, 3));
    let receipts = run.receipts(1);
    assert_eq!(receipts.iter().map(shown).collect::<Vec<_>>(), [("pending".to_owned(), 2), ("pending".to_owned(), 3)]);
    run.settle();
    let adopted = run.adopted();
    assert!(adopted.is_sorted() && adopted.last() == Some(&3), "{adopted:?}");
    assert!(run.receipts(1).iter().all(|receipt| shown(receipt).0 == "current"));

    // The picture of revision 4 fails, and the next twist's is installed.
    run.occupy(4);
    assert_eq!(run.press("KeyJ"), (M6H_PRESS_COMMITTED, 4));
    assert_eq!(run.pump(), M6H_E_UNAVAILABLE);
    assert_eq!(shown(&run.receipt()).0, "awaiting_recovery");
    assert_eq!(run.press("KeyJ"), (M6H_PRESS_COMMITTED, 5));
    run.settle();
    assert!(run.receipts(1).iter().all(|receipt| shown(receipt).0 == "current"));
    let (pass, control) = run.close(5);
    assert!(pass, "{}", control.canonical());
}

/// Item 4: one owner and one ID a job, a typed result by command, request and digest, a cancel that leaves the earlier
/// result, and a result that a changed state makes stale.
#[test]
fn a_cancelled_job_leaves_the_earlier_result_and_a_changed_state_marks_it_stale() {
    let run = Run::open("jobs", M6H_PUZZLE_JUMBLE_OFF);
    run.tool();
    let job = run.start();
    let jobs = run.jobs();
    assert_eq!(field(&jobs, "results").canonical(), "[]");
    let live = only(&jobs, "jobs");
    for (name, value) in [("owner", string("session")), ("job", int(job as i64)), ("state", string("running"))] {
        assert_eq!(field(&live, name), value, "{}", live.canonical());
    }
    let before = run.receipts(0).len();
    run.finish(job, "42");
    let done = run.receipt();
    assert_eq!(run.receipts(0).len(), before + 1, "the command that started the job gets one receipt, at its end");
    for name in ["command", "request", "row"] {
        assert_eq!(field(&done, name), field(&live, name));
    }
    assert_eq!((field(&done, "source"), field(&done, "outcome")), (string("job"), string("no_effect")));
    assert_eq!((field(&done, "job"), field(&done, "result/type")), (int(job as i64), string("program_value")));
    let result = run.result(&done);
    assert_eq!((field(&result, "value"), field(&result, "stale")), (string("42"), Value::Bool(false)));

    let second = run.start();
    let command = field(&field(&run.jobs(), "jobs").as_array().expect("a list")[0], "command");
    let (cancelled, answer) = run.cancel(M6H_JOB_SESSION, second);
    assert_eq!((cancelled, field(&answer, "code")), (1, Value::Null), "{}", answer.canonical());
    let ended = run.receipts(0).into_iter().find(|receipt| field(receipt, "command") == command).expect("its receipt");
    assert_eq!(field(&ended, "outcome"), string("cancelled"));
    assert_eq!((field(&ended, "code"), field(&ended, "result")), (string("KN7:cancelled.by_user"), Value::Null));
    assert_eq!(run.finish(second, "43"), Value::Null, "a late report of a cancelled job publishes nothing");
    let (cancelled, answer) = run.cancel(M6H_JOB_SESSION, second);
    assert_eq!((cancelled, field(&answer, "code")), (0, string("m6h:job.not_live")));

    let jobs = run.jobs();
    assert_eq!(field(&jobs, "jobs").canonical(), "[]");
    assert_eq!(field(&jobs, "results").as_array().map(<[Value]>::len), Some(1));
    assert_eq!(field(&run.result(&done), "value"), string("42"), "the earlier result stays");
    assert_eq!(run.press("KeyJ").0, M6H_PRESS_COMMITTED);
    let result = run.result(&done);
    assert_eq!((field(&result, "value"), field(&result, "stale")), (string("42"), Value::Bool(true)));
}

/// Item 4 for the view's runs, which the view module owns: listed and cancelled by the same calls.
#[test]
fn a_view_run_is_listed_and_cancelled_as_every_job_is() {
    let run = Run::open("view-job", M6H_PUZZLE_JUMBLE_OFF);
    let program = env!("CARGO_BIN_EXE_c600-shell-runtime");
    let source = "edition \"6cs-1\";\nmodule m requires [];\n\nfn spin(n: Nat, top: Nat) -> Nat effects [] {\n    \
                  return match exact_less(n, top) {\n        true => exact_add(spin(exact_add(n, 1), top), \
                  spin(exact_add(n, 1), top));\n        _ => 0;\n    };\n}\n\nexport fn forever() -> Nat effects [] \
                  {\n    return spin(0, 64);\n}\n";
    let one = "edition \"6cs-1\";\nmodule m requires [];\n\nexport fn one() -> Nat effects [] {\n    return 1;\n}\n";
    let schedule = |source: &str, entry: &str| {
        let mut ticket = 0;
        // SAFETY: a live handle, readable bytes and a writable ticket.
        run.ok(unsafe {
            m6h_run_view(run.host, source.as_ptr(), source.len(), entry.as_ptr(), entry.len(), &mut ticket)
        });
        ticket
    };
    // SAFETY: a live handle and readable bytes.
    run.ok(unsafe { m6h_load_runtime(run.host, program.as_ptr(), program.len()) });
    let first = schedule(one, "one");
    let end = Instant::now() + Duration::from_secs(30);
    while field(&run.jobs(), "results").canonical() == "[]" {
        assert!(Instant::now() < end, "the run does not end");
        run.settle();
        thread::sleep(Duration::from_millis(5));
    }
    let ticket = schedule(source, "forever");
    let jobs = run.jobs();
    let live = only(&jobs, "jobs");
    assert_eq!((field(&live, "owner"), field(&live, "job")), (string("view"), int(ticket as i64)));
    assert_eq!(run.cancel(M6H_JOB_VIEW, ticket).0, 1);
    let jobs = run.jobs();
    assert_eq!(field(&jobs, "jobs").canonical(), "[]");
    let kept = only(&jobs, "results");
    assert_eq!((field(&kept, "job"), field(&kept, "stale")), (int(first as i64), Value::Bool(false)));
}

/// Item 7: off by default; switched on, one line a command with the input behind it, the adopted revision and the first
/// confirmed frame that showed it, and nothing that names a text or a path.
#[test]
fn the_checkers_record_is_off_by_default_and_names_the_frame_that_showed_each_command() {
    let run = Run::open("record", M6H_PUZZLE_JUMBLE_OFF);
    assert_eq!(run.press("KeyJ").0, M6H_PRESS_COMMITTED);
    run.settle();
    run.show();
    assert_eq!(run.lines(), [], "nothing is recorded until the switch is on");
    assert_eq!(run.record(2), M6H_E_INVALID_ARGUMENT);
    run.ok(run.record(1));

    let mut ticket = 0;
    // SAFETY: a live handle, readable bytes and a writable ticket.
    run.ok(unsafe { m6h_key_post(run.host, "KeyK".as_ptr(), 4, 0, 0, 0, 0, &mut ticket) });
    // SAFETY: a live handle.
    run.ok(unsafe { m6h_key_drain(run.host) });
    run.invoke("protection.orbit.set", json::object([("orbits", Value::Array(vec![int(0)]))]));
    run.settle();
    assert_eq!(run.lines(), [], "no frame has shown them yet");
    let frame = run.show();
    let lines = run.lines();
    assert_eq!(lines.len(), 2, "one line a command");
    for (line, row) in lines.iter().zip(["twist.apply", "protection.orbit.set"]) {
        assert_eq!(field(line, "receipt/row"), string(row));
        assert_eq!((field(line, "receipt/display/engine_revision"), field(line, "adopted_revision")), (int(3), int(3)));
        assert_eq!(field(line, "presented/sequence"), int(frame.sequence as i64));
        for name in ["message", "args"] {
            assert_eq!(field(line, "receipt").get(name), None, "`{name}` stays out of the event log");
        }
        assert!(!line.canonical().contains(run.folder.as_str()));
    }
    assert_eq!(field(&lines[0], "input/chord"), string("KeyK"));
    assert_eq!(field(&lines[0], "input/ticket"), int(ticket as i64));
    assert_eq!(field(&lines[0], "receipt/ticket"), int(ticket as i64));
    assert_eq!(field(&lines[1], "input"), Value::Null);

    // The solver's own words are in no line.
    let of = json::object([("solve", int(0)), ("entry", Value::Null)]);
    let words = json::object([("record", of), ("text", string("my own words"))]);
    assert_eq!(field(&run.invoke("solve.record.note", words).0, "status/name"), string("completed"));
    run.settle();
    run.show();
    let lines = run.lines();
    assert_eq!((lines.len(), field(&lines[0], "receipt/row")), (1, string("solve.record.note")));
    assert!(!lines[0].canonical().contains("my own"));

    // A command that no frame showed before the close still gets its line.
    assert_eq!(run.press("KeyJ").0, M6H_PRESS_REFUSED);
    run.close(3);
    let last = run.lines();
    assert_eq!(last.len(), 1);
    assert_eq!((field(&last[0], "receipt/outcome"), field(&last[0], "presented")), (string("refused"), Value::Null));
}

/// A disk whose appends fail once `left` of them were made.
struct Flaky {
    inner: FsDisk,
    left: Arc<AtomicI64>,
}

impl Disk for Flaky {
    fn read(&mut self, name: &str) -> io::Result<Option<Vec<u8>>> {
        self.inner.read(name)
    }

    fn append(&mut self, name: &str, bytes: &[u8]) -> io::Result<()> {
        if self.left.fetch_sub(1, Ordering::SeqCst) <= 0 {
            return Err(io::Error::other("the disk is full"));
        }
        self.inner.append(name, bytes)
    }

    fn create(&mut self, name: &str, bytes: &[u8]) -> io::Result<()> {
        self.inner.create(name, bytes)
    }

    fn truncate(&mut self, name: &str, len: u64) -> io::Result<()> {
        self.inner.truncate(name, len)
    }

    fn sync(&mut self, name: &str) -> io::Result<()> {
        self.inner.sync(name)
    }

    fn lock(&mut self) -> io::Result<()> {
        self.inner.lock()
    }
}

/// The seam of P2: a session replaces the open one. The old one's live job gets its receipt, the new head is adopted at
/// the next engine revision, and the close checks the new session. Item 2: a rollback that the disk stops part of the
/// way is reconciled to the state it reached.
#[test]
fn a_session_replaces_another_and_a_rollback_stopped_part_of_the_way_shows_where_it_got() {
    let run = Run::open("replaced", M6H_PUZZLE_JUMBLE_OFF);
    assert_eq!(run.press("KeyJ"), (M6H_PRESS_COMMITTED, 2));
    run.settle();
    run.tool();
    run.start();
    let (folder, menu, left) = (fresh("flaky"), menu(), Arc::new(AtomicI64::new(i64::MAX)));
    let assets = checkout().join("assets");
    // SAFETY: a live handle, used on this thread only and between calls.
    let host = unsafe { &mut *run.host };
    host.retire_session().expect("the session ends");
    let ended = run.receipt();
    assert_eq!((field(&ended, "outcome"), field(&ended, "row")), (string("cancelled"), string("tool.m.go")));
    let gate = host.gate().expect("the kernel check");
    let opening = Opening {
        kernel: Arc::new(c600_kernel::Kernel::load(&assets).expect("the model")),
        exact: Box::new(|| load_exact(&assets)),
        folder: Path::new(&folder),
        menu_file: Path::new(&menu),
        overlay: None,
        gate: &gate,
        disk: Some(Box::new(Flaky { inner: FsDisk::new(Path::new(&folder)).expect("the folder"), left: left.clone() })),
    };
    let turns = Turns::create(opening, Puzzle::JumbleOff).expect("the new session");
    assert_eq!(host.start_session(turns, Path::new(&folder)), Ok(3));
    let opened = run.receipt();
    assert_eq!((field(&opened, "source"), field(&opened, "before")), (string("session"), field(&ended, "after")));
    assert_ne!(field(&opened, "after/digest"), field(&opened, "before/digest"), "the solved state again");
    run.settle();

    for revision in 4..=6 {
        assert_eq!(run.press("KeyJ"), (M6H_PRESS_COMMITTED, revision));
    }
    run.settle();
    let states: Vec<Value> = run.receipts(0).iter().map(|receipt| field(receipt, "after/digest")).collect();
    left.store(1, Ordering::SeqCst);
    run.invoke("session.rollback", hint(3, 0));
    left.store(i64::MAX, Ordering::SeqCst);
    let rollback = run.receipt();
    assert_eq!(did(&rollback), ["session.rollback", "committed", "mechanical", "undo", "2", "3"], "{rollback:?}");
    assert_eq!((field(&rollback, "rollback/of"), field(&rollback, "rollback/landed")), (int(3), int(1)));
    let why = string("the record was not written: the disk is full");
    assert_eq!(field(&rollback, "rollback/stop/message"), why, "{rollback:?}");
    assert_eq!(field(&rollback, "after/digest"), states[states.len() - 2], "the state after the second twist");
    run.settle();
    assert_eq!((shown(&run.receipt()), run.adopted().last()), (("current".to_owned(), 7), Some(&7)));
    // W14: a turn that finds no room says so.
    left.store(0, Ordering::SeqCst);
    run.press("KeyJ");
    left.store(i64::MAX, Ordering::SeqCst);
    let turn = run.receipt();
    assert_eq!(field(&turn, "code"), string("KN4:resource_limit.disk_full"));
    assert_eq!(field(&turn, "message"), why);
    let (pass, control) = run.close(7);
    assert!(pass, "{}", control.canonical());
    let _ = std::fs::remove_dir_all(&folder);
}

/// The strict form still holds for a session of a replaced handle and after a recovery: the replay counts only the
/// session's own changes.
#[test]
fn only_twists_after_a_replaced_session_and_a_recovery_still_close_in_the_strict_form() {
    let run = Run::open("strict", M6H_PUZZLE_JUMBLE_OFF);
    assert_eq!(run.press("KeyJ"), (M6H_PRESS_COMMITTED, 2));
    run.settle();
    let (folder, menu) = (fresh("strict-next"), menu());
    let assets = checkout().join("assets");
    // SAFETY: a live handle, used on this thread only and between calls.
    let host = unsafe { &mut *run.host };
    host.retire_session().expect("the session ends");
    let gate = host.gate().expect("the kernel check");
    let opening = Opening {
        kernel: Arc::new(c600_kernel::Kernel::load(&assets).expect("the model")),
        exact: Box::new(|| load_exact(&assets)),
        folder: Path::new(&folder),
        menu_file: Path::new(&menu),
        overlay: None,
        gate: &gate,
        disk: None,
    };
    let turns = Turns::create(opening, Puzzle::JumbleOff).expect("the new session");
    assert_eq!(host.start_session(turns, Path::new(&folder)), Ok(3));
    run.settle();
    run.occupy(4);
    assert_eq!(run.press("KeyK"), (M6H_PRESS_COMMITTED, 4));
    assert_eq!(run.pump(), M6H_E_UNAVAILABLE);
    run.ok(run.recover());
    assert_eq!(run.press("KeyK"), (M6H_PRESS_COMMITTED, 6));
    run.settle();
    let (pass, control) = run.close(6);
    assert!(pass, "{}", control.canonical());
    assert_eq!((field(&control, "form"), field(&control, "committed")), (string("strict"), int(2)));
    let _ = std::fs::remove_dir_all(&folder);
}

/// Item 5: the later packages not yet installed answer so in one plain sentence, while the installed lifecycle
/// package succeeds, and the host goes on without the missing ones.
#[test]
fn a_package_that_is_not_built_in_answers_so_and_the_host_goes_on() {
    let run = Run::open("packages", M6H_PUZZLE_JUMBLE_OFF);
    let (cancelled, answer) = run.cancel(M6H_JOB_RESEARCH, 1);
    // The research session is installed; without an open one no job of it is live.
    assert_eq!((cancelled, field(&answer, "code")), (0, string("m6h:job.not_live")));
    assert!(lifecycle::secret(Path::new(&run.folder)).is_ok());
    assert!(lifecycle::opened(&mut Default::default(), Path::new(&run.folder), Puzzle::JumbleOff).is_ok());
    assert!(lifecycle::closing(&mut Default::default()).is_ok());
    // The overlay and the research session are installed, so the services package is the one still missing: this
    // session opened without it, and its absence is told apart from a fault.
    assert_eq!(Refusal::not_installed("the services package").code, NOT_INSTALLED);
    assert_eq!(run.press("KeyJ"), (M6H_PRESS_COMMITTED, 2));
    run.settle();
}
