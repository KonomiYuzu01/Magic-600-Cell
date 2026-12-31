//! K2: into Jumble and out again through the host's C interface, over the bridge's C shim and the fake core.
//! Walks on, turn off the lattice, refused exit, undo, exit, undo of the exit, redo, and stale revision through the
//! same calls as the window. Every picture is the fake core's: no GPU run and no input evidence.

#[path = "../../tests/common/mod.rs"]
mod common;

use std::path::{Path, PathBuf};
use std::ptr;

use c600_kernel::json::{self, Value};
use c600_kernel::request::{menu_request, Binding, MenuPin, Operation};
use c600_render::FakeCore;
use c600_shell_host::filters::m6h_filters;
use c600_shell_host::lifecycle::m6h_lifecycle;
use c600_shell_host::observation::m6h_observation;
use c600_shell_host::readings::m6h_solve_read;
use c600_shell_host::results::m6h_receipts;
use c600_shell_host::*;
use common::support::SIZE;
use common::{functions, Shim};

const CAMERA: [f32; 16] = [0.0, 1.0, 0.0, 0.0, -1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0];

fn checkout() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..")
}

fn text_path(path: PathBuf) -> String {
    path.to_str().expect("UTF-8 path").to_owned()
}

fn fresh(name: &str) -> String {
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("k2-crossing-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    text_path(folder)
}

fn menu_path() -> String {
    text_path(checkout().join("research/jumbling/fixtures/wj-I_a.json"))
}

fn string(value: &str) -> Value {
    Value::String(value.to_owned())
}

fn at<'a>(value: &'a Value, path: &str) -> &'a Value {
    path.split('/').fold(value, |value, key| {
        value.get(key).unwrap_or_else(|| panic!("no `{key}` of `{path}` in {}", value.canonical()))
    })
}

fn read(call: impl Fn(*mut u8, u32, &mut u32) -> i32) -> String {
    let mut size = 0u32;
    assert_eq!(call(ptr::null_mut(), 0, &mut size), M6H_E_INVALID_ARGUMENT);
    let mut buffer = vec![0u8; size as usize];
    assert_eq!(call(buffer.as_mut_ptr(), size, &mut size), M6H_OK);
    assert_eq!(buffer.pop(), Some(0));
    String::from_utf8(buffer).expect("UTF-8")
}

/// Item `item` at cap `cap` under the pinned I_a menu (`research/jumbling/fixtures/wj-I_a.json`).
fn menu_letter(cap: u32, item: u64) -> Value {
    let set = "fddc8532b9184bd1b413c1032b5a7a305dd9fd1f10385d87ba6ec4fd06eb958c".to_owned();
    let order = "5a0429d2946fbf58b495d8f300e24a3fa164b1d9518ce4a5c3f4ef0a40625c3c".to_owned();
    let binding = Binding {
        request: menu_request(&set, &order, item),
        cap,
        operation: Operation::MenuDirect,
        menu: Some(MenuPin { set, order }),
    };
    let Value::Object(mut fields) = binding.to_json() else { panic!("binding is an object") };
    let cap = fields.remove("cap").unwrap();
    json::object([("cap", cap), ("letter", Value::Object(fields))])
}

struct Run {
    shim: *mut Shim,
    host: *mut ShellHost,
    folder: String,
}

impl Run {
    fn open(name: &str) -> Run {
        let shim = Box::into_raw(Box::new(Shim { fake: FakeCore::on_surface(SIZE), pad: 0 }));
        let assets = text_path(checkout().join("assets"));
        let mut host = ptr::null_mut();
        // SAFETY: the table is the shim's, the context a live shim, and the path's bytes are readable.
        assert_eq!(unsafe { m6h_create(&functions(), shim.cast(), assets.as_ptr(), assets.len(), &mut host) }, M6H_OK);
        let run = Run { shim, host, folder: fresh(name) };
        let menu = menu_path();
        let args = json::object([
            ("session", string(&run.folder)),
            ("menu", string(&menu)),
            ("confirm", Value::Bool(true)),
        ]);
        let request = json::object([("row", string("session.new")), ("args", args)]).canonical();
        // SAFETY: live handle and readable bytes.
        unsafe {
            run.ok(m6h_set_viewport(host, SIZE.0, SIZE.1));
            run.ok(m6h_set_camera(host, CAMERA.as_ptr()));
            run.ok(m6h_lifecycle(run.host, request.as_ptr(), request.len()));
        }
        run.settle();
        run
    }

    fn error(&self) -> String {
        read(|buffer, size, out| unsafe { m6h_last_error(self.host, buffer, size, out) })
    }

    #[track_caller]
    fn ok(&self, code: i32) {
        assert_eq!(code, M6H_OK, "{}", self.error());
    }

    fn answer(&self) -> Value {
        let text = read(|buffer, size, out| unsafe { m6h_answer(self.host, buffer, size, out) });
        json::parse(text.as_bytes()).expect("JSON answer")
    }

    #[allow(clippy::mut_from_ref)]
    fn fake(&self) -> &mut FakeCore {
        // SAFETY: host uses shim only inside host calls.
        unsafe { &mut (*self.shim).fake }
    }

    fn settle(&self) {
        for _ in 0..2 {
            self.fake().complete();
            // SAFETY: live handle.
            self.ok(unsafe { m6h_pump(self.host) });
        }
    }

    fn invoke(&self, row: &str, args: Value) -> Value {
        let args = args.canonical();
        let mut job = 0u64;
        // SAFETY: live handle, readable bytes, writable job.
        self.ok(unsafe { m6h_invoke(self.host, row.as_ptr(), row.len(), args.as_ptr(), args.len(), &mut job) });
        assert_eq!(job, 0, "`{row}` unexpectedly started a job");
        self.answer()
    }

    fn receipts(&self, after: u64) -> Vec<Value> {
        let mut latest = 0u64;
        // SAFETY: live handle and writable latest.
        self.ok(unsafe { m6h_receipts(self.host, after, &mut latest) });
        at(&self.answer(), "receipts").as_array().expect("receipt list").to_vec()
    }

    fn latest_receipt(&self) -> Value {
        self.receipts(0).pop().expect("at least one receipt")
    }

    fn revision(&self) -> Value {
        at(&self.latest_receipt(), "after").clone()
    }

    fn state_digest(&self) -> Value {
        // SAFETY: live handle.
        self.ok(unsafe { m6h_state_digest(self.host) });
        self.answer()
    }

    fn observation(&self) -> Value {
        let mut counter = 0u64;
        // SAFETY: live handle and writable counter.
        self.ok(unsafe { m6h_observation(self.host, M6H_NONE, 0, &mut counter) });
        self.answer()
    }

    fn filters(&self) -> Value {
        // SAFETY: live handle.
        self.ok(unsafe { m6h_filters(self.host) });
        self.answer()
    }

    fn solve_read(&self, request: &str) -> Value {
        // SAFETY: live handle and readable bytes.
        self.ok(unsafe { m6h_solve_read(self.host, request.as_ptr(), request.len()) });
        self.answer()
    }

    fn lifecycle_status(&self) -> Value {
        // SAFETY: live handle and readable bytes.
        self.ok(unsafe { m6h_lifecycle(self.host, b"{}".as_ptr(), 2) });
        self.answer()
    }

    fn undo(&self, from_receipt: &Value) -> Value {
        let hint = at(from_receipt, "history/mechanical/undo").clone();
        self.invoke("session.undo", json::object([("hint", hint), ("confirm", Value::Bool(true))]))
    }

    fn redo(&self, from_receipt: &Value) -> Value {
        let hint = at(from_receipt, "history/mechanical/redo").clone();
        self.invoke("session.redo", json::object([("hint", hint), ("confirm", Value::Bool(true))]))
    }

    fn show(&self) -> M6hPresented {
        let mut frame = M6hFrame::default();
        // SAFETY: live handle and writable row.
        self.ok(unsafe { m6h_frame(self.host, &mut frame) });
        assert_eq!(frame.held, 0);
        self.fake().complete();
        let newest = self.fake().submitted.len() as u64;
        assert!(self.fake().show(newest), "frame confirmed");
        let mut rows = [M6hPresented::default(); 8];
        let mut count = 0u32;
        // SAFETY: live handle, writable rows, writable count.
        self.ok(unsafe { m6h_read_presented(self.host, rows.as_mut_ptr(), 8, &mut count) });
        rows[..count as usize].last().copied().expect("a confirmed frame")
    }

    fn close(&self, shown: u64) {
        let mut pass = 0u32;
        // SAFETY: live handle and writable flag.
        self.ok(unsafe { m6h_close_session(self.host, shown, &mut pass) });
        let check = read(|buffer, size, out| unsafe { m6h_check(self.host, buffer, size, out) });
        assert_eq!(pass, 1, "closing check failed: {check}");
    }
}

impl Drop for Run {
    fn drop(&mut self) {
        // SAFETY: handle not used again; shim outlives it.
        unsafe {
            m6h_destroy(self.host);
            drop(Box::from_raw(self.shim));
        }
        let _ = std::fs::remove_dir_all(&self.folder);
    }
}

/// Walks on -> jumbling turn off the lattice -> refused exit -> undo -> exit -> undo of exit -> redo -> stale crossing,
/// checking digests, observation, filter mode, receipts, history and draft preservation at every step.
#[test]
fn crossing_walk_on_turn_refused_exit_undo_exit_undo_redo_and_stale() {
    let run = Run::open("walk");
    let opening_rev = run.revision();
    assert_eq!(at(&opening_rev, "mode"), &string("jumble_off"));
    assert_eq!(at(&run.state_digest(), "pose_ids_sha256"), &Value::Null);
    assert_eq!(at(&run.observation(), "state"), &string("off"));

    // Write a standard-mode draft into Core so we can verify it stays intact across crossing and undo/redo.
    let word = json::object([("text", string("word[3,-4]"))]);
    let edit = run.invoke("operation.phase.edit", json::object([("phase", string("Core")), ("word", word)]));
    assert_eq!(at(&edit, "status/name"), &string("completed"), "{}", edit.canonical());
    let draft_before = run.solve_read(r#"{"read":"draft.phases"}"#);
    assert_eq!(at(&draft_before, "refused"), &Value::Null);
    let core_before = at(&draft_before, "value/phases").as_array().expect("phases")[1].clone();
    assert_eq!(at(&core_before, "phase"), &string("Core"));
    assert_eq!(at(&core_before, "letters"), &Value::Array(vec![Value::Int(3), Value::Int(-4)]));

    // 1. Cross into Jumble inside the same opening.
    let on_answer = run.invoke("jumble.on", json::object([("revision", run.revision())]));
    assert_eq!(at(&on_answer, "status/name"), &string("committed"), "{}", on_answer.canonical());
    run.settle();
    let on_receipt = run.latest_receipt();
    assert_eq!(at(&on_receipt, "row"), &string("jumble.on"));
    assert_eq!(at(&on_receipt, "outcome"), &string("committed"));
    assert_eq!(at(&on_receipt, "after/mode"), &string("jumble_on"));
    let on_digest = run.state_digest();
    assert!(at(&on_digest, "pose_ids_sha256").as_str().is_some(), "expected pose digest after jumble.on");
    assert_eq!(at(&on_digest, "off_lattice"), &Value::Int(0));
    assert_ne!(at(&run.observation(), "state"), &string("off"));
    assert_eq!(at(&run.filters(), "revision/mode"), &string("jumble_on"));

    // 2. One jumbling turn that takes pieces off the lattice (B7's cap 57, item 17 under pinned I_a menu).
    let Value::Object(mut turn_args) = menu_letter(57, 17) else { panic!("object") };
    turn_args.insert("revision".to_owned(), run.revision());
    let turn_answer = run.invoke("jumble.twist.menu", Value::Object(turn_args));
    assert_eq!(at(&turn_answer, "status/name"), &string("committed"), "{}", turn_answer.canonical());
    run.settle();
    let off_digest = run.state_digest();
    let off_count = at(&off_digest, "off_lattice").as_i64().expect("off_lattice count");
    assert!(off_count > 0, "expected pieces off the lattice after jumbling turn, got {off_count}");

    // 3. Refused exit while pieces are off the lattice: lock a non-empty orbit set and verify the refusal
    // reaches the host's receipts and changes nothing (draft phases, locked orbits, revision, three histories, digest).
    let lock = run.invoke("protection.orbit.set", json::object([("orbits", Value::Array(vec![Value::Int(0)]))]));
    assert_eq!(at(&lock, "status/name"), &string("completed"), "{}", lock.canonical());
    let lock_receipt = run.latest_receipt();
    let before_refusal_rev = run.revision();
    let before_refusal_mech = at(&lock_receipt, "history/mechanical/after").clone();
    let before_refusal_ws = at(&lock_receipt, "history/workspace/after").clone();
    let before_refusal_desk = at(&lock_receipt, "history/desk/after").clone();
    let before_refusal_draft = run.solve_read(r#"{"read":"draft.phases"}"#);
    let before_refusal_core = &at(&before_refusal_draft, "value/phases").as_array().expect("phases")[1];
    assert_eq!(at(before_refusal_core, "phase"), &string("Core"));
    assert_eq!(
        at(&at(before_refusal_core, "parts").as_array().expect("parts")[0], "letters"),
        &Value::Array(vec![Value::Int(3), Value::Int(-4)])
    );
    let before_refusal_locks = at(&run.lifecycle_status(), "protection").clone();
    assert_eq!(before_refusal_locks, Value::Array(vec![Value::Int(0)]), "expected orbit 0 locked");
    let refused_answer = run.invoke("jumble.off", json::object([("revision", before_refusal_rev.clone())]));
    assert_eq!(at(&refused_answer, "status/name"), &string("refused"), "{}", refused_answer.canonical());
    assert_eq!(at(&refused_answer, "status/error/code"), &string("KN5:input.jumble_off_pieces_off_lattice"));
    run.settle();
    let refused_receipt = run.latest_receipt();
    assert_eq!(at(&refused_receipt, "row"), &string("jumble.off"));
    assert_eq!(at(&refused_receipt, "outcome"), &string("refused"));
    assert_eq!(at(&refused_receipt, "code"), &string("KN5:input.jumble_off_pieces_off_lattice"));
    assert!(
        at(&refused_receipt, "message").as_str().unwrap_or("").contains(&off_count.to_string()),
        "refusal message should name off-lattice count {off_count}: {}",
        refused_receipt.canonical()
    );
    assert_eq!(at(&refused_receipt, "history/changed"), &string("none"));
    assert_eq!(at(&refused_receipt, "after"), &before_refusal_rev);
    assert_eq!(at(&refused_receipt, "history/mechanical/after"), &before_refusal_mech);
    assert_eq!(at(&refused_receipt, "history/workspace/after"), &before_refusal_ws);
    assert_eq!(at(&refused_receipt, "history/desk/after"), &before_refusal_desk);
    assert_eq!(run.state_digest(), off_digest);
    assert_eq!(run.solve_read(r#"{"read":"draft.phases"}"#), before_refusal_draft, "refused exit altered draft phases");
    assert_eq!(at(&run.lifecycle_status(), "protection"), &before_refusal_locks, "refused exit altered locked orbits");

    // 4. The undo of the turn is judged against the lock, which stands in no history (ADR-D01.14). Once the solver opens
    // it, the undo takes the turn back: pieces return to the lattice, mode stays jumble_on.
    let kept = run.undo(&refused_receipt);
    assert_eq!(at(&kept, "status/name"), &string("refused"), "{}", kept.canonical());
    assert_eq!(at(&kept, "status/error/code"), &string("KN2:protection.piece_would_move"));
    run.settle();
    assert_eq!(run.state_digest(), off_digest);
    let open = json::object([("confirm", Value::Bool(true)), ("orbit", Value::Int(0))]);
    let open = run.invoke("protection.orbit.unlock", open);
    assert_eq!(at(&open, "status/name"), &string("completed"), "{}", open.canonical());
    run.settle();
    let undo_turn = run.undo(&run.latest_receipt());
    assert_eq!(at(&undo_turn, "status/name"), &string("committed"), "{}", undo_turn.canonical());
    run.settle();
    let undo_turn_receipt = run.latest_receipt();
    assert_eq!(at(&undo_turn_receipt, "after/mode"), &string("jumble_on"));
    assert_eq!(at(&run.state_digest(), "off_lattice"), &Value::Int(0));

    // 5. Exit Jumble: commits, mode becomes jumble_off, observation turns off, Core draft still stands.
    let exit_answer = run.invoke("jumble.off", json::object([("revision", run.revision())]));
    assert_eq!(at(&exit_answer, "status/name"), &string("committed"), "{}", exit_answer.canonical());
    run.settle();
    let exit_receipt = run.latest_receipt();
    assert_eq!(at(&exit_receipt, "row"), &string("jumble.off"));
    assert_eq!(at(&exit_receipt, "outcome"), &string("committed"));
    assert_eq!(at(&exit_receipt, "after/mode"), &string("jumble_off"));
    assert_eq!(at(&run.state_digest(), "pose_ids_sha256"), &Value::Null);
    assert_eq!(at(&run.observation(), "state"), &string("off"));
    assert_eq!(at(&run.filters(), "revision/mode"), &string("jumble_off"));
    let draft_after_exit = run.solve_read(r#"{"read":"draft.phases"}"#);
    assert_eq!(at(&draft_after_exit, "value/phases").as_array().expect("phases")[1], core_before);

    // 6. Undo of the exit: back to jumble_on with poses restored.
    let undo_exit = run.undo(&exit_receipt);
    assert_eq!(at(&undo_exit, "status/name"), &string("committed"), "{}", undo_exit.canonical());
    run.settle();
    let undo_exit_receipt = run.latest_receipt();
    assert_eq!(at(&undo_exit_receipt, "after/mode"), &string("jumble_on"));
    assert!(at(&run.state_digest(), "pose_ids_sha256").as_str().is_some());
    assert_eq!(at(&run.state_digest(), "off_lattice"), &Value::Int(0));
    assert_ne!(at(&run.observation(), "state"), &string("off"));

    // 7. Redo of the exit: back to jumble_off with Core draft still intact.
    let redo_exit = run.redo(&undo_exit_receipt);
    assert_eq!(at(&redo_exit, "status/name"), &string("committed"), "{}", redo_exit.canonical());
    run.settle();
    let redo_exit_receipt = run.latest_receipt();
    assert_eq!(at(&redo_exit_receipt, "after/mode"), &string("jumble_off"));
    assert_eq!(at(&run.state_digest(), "pose_ids_sha256"), &Value::Null);
    assert_eq!(at(&run.observation(), "state"), &string("off"));
    let draft_after_redo = run.solve_read(r#"{"read":"draft.phases"}"#);
    assert_eq!(at(&draft_after_redo, "value/phases").as_array().expect("phases")[1], core_before);

    // 8. Crossing sent with an old revision is refused with KN5:stale.revision_changed and changes nothing.
    let rev_before_stale = run.revision();
    let stale_answer = run.invoke("jumble.on", json::object([("revision", opening_rev)]));
    assert_eq!(at(&stale_answer, "status/name"), &string("refused"), "{}", stale_answer.canonical());
    assert_eq!(at(&stale_answer, "status/error/code"), &string("KN5:stale.revision_changed"));
    run.settle();
    let stale_receipt = run.latest_receipt();
    assert_eq!(at(&stale_receipt, "outcome"), &string("refused"));
    assert_eq!(at(&stale_receipt, "code"), &string("KN5:stale.revision_changed"));
    assert_eq!(at(&stale_receipt, "after"), &rev_before_stale);

    let presented = run.show();
    run.close(presented.engine_revision);
}
