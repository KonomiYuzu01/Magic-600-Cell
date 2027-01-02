//! K2's wiring package P8 through the host's C interface, over the bridge's C shim and the fake core:
//! a separate in-process research session (`Profile::Research`), complete isolation from the solving session,
//! all thirteen rows live, revision + research-data digest staleness, off-frame-thread execution with
//! cancellation keeping earlier valid results, reopen restoration with reproducible checks, and negative tests
//! for profile and provenance.

#[path = "../../tests/common/mod.rs"]
mod common;

use std::path::{Path, PathBuf};
use std::ptr;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use c600_command::{CommandLayer, Secret, Shell, Status};
use c600_kernel::json::{self, Value};
use c600_render::FakeCore;
use c600_research::panel;
use c600_session::disk::FsDisk;
use c600_session::JournalStore;
use c600_shell_host::lessons::m6h_lesson;
use c600_shell_host::research::*;
use c600_shell_host::results::*;
use c600_shell_host::*;
use common::support::SIZE;
use common::{functions, Shim};

/// When a wait for a job counts as a hang. No statement on speed: a busy machine takes minutes for one exact check.
const HANG: Duration = Duration::from_secs(300);

const CAMERA: [f32; 16] = [0.0, 1.0, 0.0, 0.0, -1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0];

const MANIFEST: &str = "work/experiments/language-lx/envelope-facts/MANIFEST.json";
const R01: &str = "research/jumbling/restoration/15-lowering-machine/results/certificates/R01.json";
const R01_CHECK: &str = "research/jumbling/restoration/15-lowering-machine/results/certificates/R01-check.json";
const STOP: &str = "research/jumbling/restoration/15-lowering-machine/results/runs/s7305-pstar.json";
const JAMS: &str = "research/jumbling/restoration/16-six-jams/jams.json";
const TABLE: &str =
    "research/jumbling/restoration/13-tutorial-runner/runs/dev/d2-s7302/component-checkpoint/tables/00021.json";
const R01_TABLE_DIGEST: &str = "2430f4cc99ea121a6d3476ec21b66fc401e277d13809ad5e1c979e6e0abe1472";
const R01_GROUP: &str = "15/macro:research/jumbling/restoration/15-lowering-machine/results/certificates/R01.json#";
const Q11: &str = "19/q11:research/jumbling/restoration/19-height-depth-framework/records/\
                   type-lex-trimmed-independent-results.json#/q11_depth_certificate";
const GLOBAL_OPEN: &str =
    "19/global_open:research/jumbling/restoration/19-height-depth-framework/README.md#Remaining obligations (prose)";
const MENU: &str = "fixtures/wj-I_a.menu.json";
const SUPPORTED: &str = "obligations/supported-statement.json";
const BUNDLE_OUT: &str = "out/bundle.zip";
const LEAN_OUT: &str = "out/obligation.lean";

fn checkout() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..")
}

fn path_str(path: PathBuf) -> String {
    path.to_str().expect("a UTF-8 path").to_owned()
}

fn fresh(tag: &str) -> PathBuf {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join("p8-research").join(format!(
        "{tag}-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::SeqCst)
    ));
    let _ = std::fs::remove_dir_all(&folder);
    folder
}

fn menu_file() -> String {
    path_str(checkout().join("research/jumbling/fixtures/wj-I_a.json"))
}

fn string(value: &str) -> Value {
    Value::String(value.to_owned())
}

fn int(value: i64) -> Value {
    Value::Int(value)
}

fn field(value: &Value, at: &str) -> Value {
    at.split('/').fold(value.clone(), |value, key| {
        value.get(key).cloned().unwrap_or_else(|| panic!("no `{key}` of `{at}` in {}", value.canonical()))
    })
}

fn array(value: &Value, at: &str) -> Vec<Value> {
    field(value, at).as_array().unwrap_or_else(|| panic!("`{at}` is not an array")).to_vec()
}

fn read_text(call: impl Fn(*mut u8, u32, &mut u32) -> i32) -> String {
    let mut size = 0u32;
    assert_eq!(call(ptr::null_mut(), 0, &mut size), M6H_E_INVALID_ARGUMENT);
    let mut buffer = vec![0u8; size as usize];
    assert_eq!(call(buffer.as_mut_ptr(), size, &mut size), M6H_OK);
    assert_eq!(buffer.pop(), Some(0));
    String::from_utf8(buffer).expect("UTF-8")
}

/// Extracts the supported obligation vector's canonical body, statement ID, Lean source and SHA-256.
fn supported_vector() -> (Vec<u8>, String, String, String) {
    let bytes = std::fs::read(checkout().join("docs/architecture/1.0/language/format-packet/vectors.json"))
        .expect("vectors.json");
    let vectors = json::parse(&bytes).expect("JSON");
    let list = vectors.get("obligations").and_then(Value::as_array).expect("obligations");
    let vector = list
        .iter()
        .find(|v| v.get("id").and_then(Value::as_str) == Some("supported-statement"))
        .expect("supported-statement");
    let given = vector.get("given").expect("given");
    let body = format!("{}\n", given.get("body").expect("body").canonical()).into_bytes();
    let id = field(given, "statement/id/content/sha256").as_str().expect("sha256").to_owned();
    assert_eq!(c600_digest::sha256_hex(&body), id, "canonical body digest matches vector statement id");
    let expected = vector.get("expected").expect("expected");
    let source = field(expected, "source").as_str().expect("source").to_owned();
    let sha = field(expected, "sha256").as_str().expect("sha256").to_owned();
    (body, id, source, sha)
}

fn write_menu_and_supported(dir: &Path) -> (PathBuf, PathBuf) {
    std::fs::create_dir_all(dir).expect("scratch dir");
    let fixture = std::fs::read(checkout().join("research/jumbling/fixtures/wj-I_a.json")).expect("wj-I_a.json");
    let doc = json::parse(&fixture).expect("JSON");
    let menu_bytes = doc.get("menu").expect("menu").canonical().into_bytes();
    let menu_path = dir.join("menu.json");
    std::fs::write(&menu_path, menu_bytes).expect("menu written");
    let supported_path = dir.join("supported.json");
    std::fs::write(&supported_path, supported_vector().0).expect("supported written");
    (menu_path, supported_path)
}

fn r01_check_args() -> Value {
    json::object([
        ("checker", string("s15.macro")),
        ("certificate", string(R01)),
        ("inputs", json::object([("table", string(TABLE)), ("menu", string(MENU)), ("jams", string(JAMS))])),
        ("level", string("poses")),
        ("digest", string(R01_TABLE_DIGEST)),
        ("puzzle", string("jumbling")),
    ])
}

fn four_members_args() -> Value {
    json::object([
        ("manifest", string(MANIFEST)),
        ("members", Value::Array(vec![string(R01), string(R01_CHECK), string(STOP), string(JAMS)])),
    ])
}

struct Run {
    shim: *mut Shim,
    host: *mut ShellHost,
    temp_dirs: Vec<PathBuf>,
}

impl Run {
    fn new() -> Run {
        let shim = Box::into_raw(Box::new(Shim { fake: FakeCore::on_surface(SIZE), pad: 0 }));
        let assets = path_str(checkout().join("assets"));
        let mut host = ptr::null_mut();
        // SAFETY: the table is the shim's, context is a live shim, assets is readable UTF-8.
        let code = unsafe { m6h_create(&functions(), shim.cast(), assets.as_ptr(), assets.len(), &mut host) };
        assert_eq!(code, M6H_OK);
        let run = Run { shim, host, temp_dirs: Vec::new() };
        // SAFETY: live handle, valid viewport and 16 floats.
        unsafe {
            run.ok(m6h_set_viewport(host, SIZE.0, SIZE.1));
            run.ok(m6h_set_camera(host, CAMERA.as_ptr()));
        }
        run
    }

    fn open_solving(&mut self, tag: &str, puzzle: u32) -> PathBuf {
        let folder = fresh(tag);
        let folder_s = path_str(folder.clone());
        let menu = menu_file();
        // SAFETY: live handle and readable paths.
        unsafe {
            self.ok(m6h_open_session(
                self.host,
                puzzle,
                folder_s.as_ptr(),
                folder_s.len(),
                menu.as_ptr(),
                menu.len(),
                ptr::null(),
                0,
                ptr::null_mut(),
            ));
        }
        self.settle();
        self.temp_dirs.push(folder.clone());
        folder
    }

    fn error(&self) -> String {
        read_text(|buffer, size, out| unsafe { m6h_last_error(self.host, buffer, size, out) })
    }

    fn answer(&self) -> Value {
        let text = read_text(|buffer, size, out| unsafe { m6h_answer(self.host, buffer, size, out) });
        json::parse(text.as_bytes()).expect("the answer is JSON")
    }

    fn ok(&self, code: i32) {
        assert_eq!(code, M6H_OK, "{}", self.error());
    }

    #[allow(clippy::mut_from_ref)]
    fn fake(&self) -> &mut FakeCore {
        // SAFETY: single-threaded test access between host calls.
        unsafe { &mut (*self.shim).fake }
    }

    fn pump(&self) -> i32 {
        // SAFETY: live handle.
        unsafe { m6h_pump(self.host) }
    }

    fn settle(&self) {
        for _ in 0..2 {
            self.fake().complete();
            self.ok(self.pump());
        }
    }

    fn press(&self, chord: &str) -> (u32, u64) {
        let mut key = M6hKey::default();
        // SAFETY: live handle and readable chord.
        unsafe {
            self.ok(m6h_key_down(self.host, chord.as_ptr(), chord.len(), 0, &mut key));
            self.ok(m6h_key_up(self.host, chord.as_ptr(), chord.len()));
        }
        (key.press, key.engine_revision)
    }

    fn invoke_solving(&self, row: &str, args: Value) -> (i32, Value, u64) {
        let args = args.canonical();
        let mut job = 0;
        // SAFETY: live handle and readable strings.
        let code = unsafe { m6h_invoke(self.host, row.as_ptr(), row.len(), args.as_ptr(), args.len(), &mut job) };
        let ans = if code == M6H_OK { self.answer() } else { Value::Null };
        (code, ans, job)
    }

    fn receipts(&self, after: u64) -> Vec<Value> {
        let mut latest = 0;
        // SAFETY: live handle.
        self.ok(unsafe { m6h_receipts(self.host, after, &mut latest) });
        field(&self.answer(), "receipts").as_array().expect("receipts").to_vec()
    }

    fn jobs(&self) -> Value {
        // SAFETY: live handle.
        self.ok(unsafe { m6h_jobs(self.host) });
        self.answer()
    }

    fn cancel(&self, owner: u32, job: u64) -> (u32, Value) {
        let mut cancelled = u32::MAX;
        // SAFETY: live handle.
        self.ok(unsafe { m6h_job_cancel(self.host, owner, job, &mut cancelled) });
        (cancelled, self.answer())
    }

    fn research_open_raw(&self, folder: &Path, reopen: u32) -> i32 {
        let folder_s = path_str(folder.to_path_buf());
        // SAFETY: live handle and readable UTF-8 folder path.
        unsafe { m6h_research_open(self.host, folder_s.as_ptr(), folder_s.len(), reopen) }
    }

    fn research_open(&mut self, folder: &Path, reopen: bool) -> Value {
        self.ok(self.research_open_raw(folder, u32::from(reopen)));
        if !reopen {
            self.temp_dirs.push(folder.to_path_buf());
        }
        assert_eq!(field(&self.answer(), "state"), string("loading"));
        let status = self.await_open();
        assert_eq!(field(&status, "state"), string("open"), "{}", status.canonical());
        status
    }

    fn await_open(&self) -> Value {
        let deadline = Instant::now() + HANG;
        loop {
            let status = self.research_status();
            if field(&status, "state") != string("loading") {
                return status;
            }
            assert!(Instant::now() < deadline);
            thread::sleep(Duration::from_millis(5));
        }
    }

    fn research_close(&self) {
        // SAFETY: live handle.
        self.ok(unsafe { m6h_research_close(self.host) });
    }

    fn research_grant_read(&self, name: &str, file: &Path) -> Value {
        let file_s = path_str(file.to_path_buf());
        // SAFETY: live handle and readable UTF-8 strings.
        self.ok(unsafe {
            m6h_research_grant_read(self.host, name.as_ptr(), name.len(), file_s.as_ptr(), file_s.len())
        });
        let accepted = self.answer();
        assert_eq!(field(&accepted, "state"), string("loading"));
        self.await_grant(name, &accepted)
    }

    fn await_grant(&self, name: &str, accepted: &Value) -> Value {
        let deadline = Instant::now() + HANG;
        loop {
            let status = self.research_status();
            let result = status.get("grants").unwrap().get(name).unwrap();
            assert_eq!(field(result, "job"), field(accepted, "job"));
            if field(result, "state") != string("loading") {
                return result.clone();
            }
            assert!(Instant::now() < deadline);
            thread::sleep(Duration::from_millis(5));
        }
    }

    fn research_grant_write(&self, name: &str, file: &Path) -> Value {
        let file_s = path_str(file.to_path_buf());
        // SAFETY: live handle and readable UTF-8 strings.
        self.ok(unsafe {
            m6h_research_grant_write(self.host, name.as_ptr(), name.len(), file_s.as_ptr(), file_s.len())
        });
        self.answer()
    }

    fn grant_exported_files(&mut self, tag: &str) -> PathBuf {
        let scratch = fresh(tag);
        let (menu_path, supported_path) = write_menu_and_supported(&scratch);
        for name in [MANIFEST, R01, R01_CHECK, STOP, JAMS, TABLE] {
            assert_eq!(field(&self.research_grant_read(name, &checkout().join(name)), "state"), string("ready"));
        }
        self.research_grant_read(MENU, &menu_path);
        self.research_grant_read(SUPPORTED, &supported_path);
        self.research_grant_write(BUNDLE_OUT, &scratch.join("bundle.zip"));
        self.research_grant_write(LEAN_OUT, &scratch.join("obligation.lean"));
        self.temp_dirs.push(scratch.clone());
        scratch
    }

    fn research_invoke_raw(&self, row: &str, args: Value) -> (i32, u64) {
        let args_s = args.canonical();
        let mut job = 0;
        // SAFETY: live handle and readable strings.
        let code =
            unsafe { m6h_research_invoke(self.host, row.as_ptr(), row.len(), args_s.as_ptr(), args_s.len(), &mut job) };
        (code, job)
    }

    fn research_invoke(&self, row: &str, args: Value) -> (Value, u64) {
        let (code, job) = self.research_invoke_raw(row, args);
        self.ok(code);
        (self.answer(), job)
    }

    fn research_read_raw(&self, command: &str, request: &str) -> i32 {
        // SAFETY: live handle and readable strings.
        unsafe { m6h_research_read(self.host, command.as_ptr(), command.len(), request.as_ptr(), request.len()) }
    }

    fn research_read(&self, receipt: &Value) -> Value {
        let command = field(receipt, "command").as_str().expect("command").to_owned();
        let request = field(receipt, "request").as_str().expect("request").to_owned();
        self.ok(self.research_read_raw(&command, &request));
        self.answer()
    }

    fn research_status(&self) -> Value {
        // SAFETY: live handle.
        self.ok(unsafe { m6h_research_status(self.host) });
        self.answer()
    }

    /// What the check of LJ6 says; `None` without a research session.
    fn reached(&self) -> Option<bool> {
        let request = json::object([("check", string("LJ6")), ("answer", json::object([]))]).canonical();
        // SAFETY: a live handle and readable bytes.
        match unsafe { m6h_lesson(self.host, request.as_ptr(), request.len()) } {
            M6H_E_SESSION => None,
            code => {
                self.ok(code);
                Some(field(&self.answer(), "passed") == Value::Bool(true))
            }
        }
    }

    fn research_palette(&self) -> Value {
        // SAFETY: live handle.
        self.ok(unsafe { m6h_research_palette(self.host) });
        self.answer()
    }

    /// Invokes a research row and pumps until its D2 state leaves `"loading"`.
    fn research_run(&self, row: &str, args: Value) -> (Value, Value) {
        let (receipt, _job) = self.research_invoke(row, args);
        let deadline = Instant::now() + HANG;
        loop {
            self.ok(self.pump());
            let read = self.research_read(&receipt);
            if field(&read, "state").as_str() != Some("loading") {
                return (receipt, read);
            }
            assert!(Instant::now() < deadline, "research row `{row}` did not finish");
            thread::sleep(Duration::from_millis(5));
        }
    }

    fn close_solving(&self, shown: u64) -> (bool, Value) {
        let mut pass = u32::MAX;
        // SAFETY: live handle.
        self.ok(unsafe { m6h_close_session(self.host, shown, &mut pass) });
        let text = read_text(|buffer, size, out| unsafe { m6h_check(self.host, buffer, size, out) });
        (pass == 1, json::parse(text.as_bytes()).expect("JSON"))
    }
}

impl Drop for Run {
    fn drop(&mut self) {
        // SAFETY: handle not used after destroy; shim outlives it.
        unsafe {
            m6h_destroy(self.host);
            drop(Box::from_raw(self.shim));
        }
        for dir in &self.temp_dirs {
            let _ = std::fs::remove_dir_all(dir);
        }
    }
}

/// Item 1: separate research session in the same process; solving session is untouched while research runs,
/// and every crossing (grant, token, word, preview slot, job, answer) is refused in both directions.
#[test]
fn solving_and_research_sessions_are_isolated_and_every_crossing_is_refused() {
    let mut run = Run::new();
    let solving_folder = run.open_solving("iso-solving", M6H_PUZZLE_JUMBLE_OFF);
    let research_folder = fresh("iso-research");

    // Set up solving state: one twist, a draft word, a pending preview, and a registered tool job.
    assert_eq!(run.press("KeyJ"), (M6H_PRESS_COMMITTED, 2));
    run.settle();
    let word = [1i32];
    // SAFETY: live handle and a readable i32.
    run.ok(unsafe { m6h_set_draft_word(run.host, word.as_ptr(), word.len()) });
    let preview_args = json::object([(
        "draft",
        json::object([(
            "recipe",
            Value::Array(vec![json::object([("kind", string("word")), ("moves", Value::Array(vec![int(1)]))])]),
        )]),
    )]);
    let (code, preview_receipt, preview_id) = run.invoke_solving("operation.preview", preview_args.clone());
    assert_eq!(code, M6H_OK);
    assert_ne!(preview_id, 0);
    let preview_cmd = field(&preview_receipt, "command").as_str().expect("cmd").to_owned();
    let preview_req = field(&preview_receipt, "request").as_str().expect("req").to_owned();
    run.settle();

    let preview = run.shared(&preview_receipt);
    assert_eq!(field(&preview, "type"), string("preview"));
    assert_eq!(field(&preview, "value/id"), int(preview_id as i64));
    let preview_live = |run: &Run| {
        // SAFETY: the live test handle is idle.
        run.ok(unsafe { m6h_palette(run.host) });
        let palette = run.answer();
        let cancel = array(&palette, "entries")
            .into_iter()
            .find(|v| field(v, "row") == string("operation.preview.cancel"))
            .unwrap();
        assert_eq!(field(&cancel, "unavailable"), Value::Null);
        assert_eq!(run.shared(&preview_receipt), preview);
    };
    preview_live(&run);
    // Register a solving tool row and start a live solving job.
    let [module, entry, label] = ["m", "go", "Go"];
    // SAFETY: live handle and readable strings.
    run.ok(unsafe {
        m6h_register_row(
            run.host,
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
    let (code, _, solving_job) = run.invoke_solving("tool.m.go", json::object([]));
    assert_eq!(code, M6H_OK);
    assert_ne!(solving_job, 0);

    // Record solving state before opening and running research.
    // SAFETY: live handle.
    run.ok(unsafe { m6h_state_digest(run.host) });
    let solving_digest_before = run.answer();
    let solving_receipts_before = run.receipts(0).len();

    // Open research session in its own folder and grant files.
    let opened = run.research_open(&research_folder, false);
    assert!(field(&opened, "research").as_str().is_some());
    let _scratch = run.grant_exported_files("iso-files");

    // 1. Grant crossing: solving cannot run any of the 11 research rows; research refuses ungranted files.
    for row in &panel::ROWS {
        let args = match row.id {
            panel::rows::IMPORT => four_members_args(),
            panel::rows::CHECK => r01_check_args(),
            panel::rows::CLAIMS | panel::rows::WORD => json::object([("group", string(R01_GROUP))]),
            panel::rows::BUNDLE => {
                json::object([("records", Value::Array(vec![string(R01)])), ("destination", string(BUNDLE_OUT))])
            }
            panel::rows::OBLIGATION => {
                json::object([("statement", string(&supported_vector().1)), ("destination", string(LEAN_OUT))])
            }
            panel::rows::REPORT => json::object([("run", string(&"0".repeat(64))), ("check", int(0))]),
            panel::rows::REPRODUCE => json::object([("run", string(&"0".repeat(64)))]),
            _ => json::object([]),
        };
        let (code, ans, job) = run.invoke_solving(row.id, args);
        preview_live(&run);
        assert_eq!(job, 0, "solving must not queue research row `{}`", row.id);
        if code == M6H_OK {
            let status = field(&ans, "status/name").as_str().unwrap_or_default().to_owned();
            assert_eq!(status, "refused", "solving must refuse `{}`: {}", row.id, ans.canonical());
        }
    }
    let solving_receipts_after_negative = run.receipts(0).len();
    assert_eq!(solving_receipts_after_negative, solving_receipts_before + panel::ROWS.len());
    // 2. Token / solving-row / Jumble crossing: research refuses commit, preview, token and Jumble rows.
    for solving_row in [
        "twist.apply",
        "operation.preview",
        "operation.execute",
        "operation.preview.cancel",
        "jumble.on",
        "jumble.off",
        "jumble.twist.menu",
        "jumble.word.commit",
        "jumble.repair.list",
        "session.undo",
    ] {
        let args = match solving_row {
            "operation.preview" => preview_args.clone(),
            "operation.execute" | "operation.preview.cancel" => json::object([("preview", int(preview_id as i64))]),
            _ => json::object([]),
        };
        let (code, job) = run.research_invoke_raw(solving_row, args);
        preview_live(&run);
        assert_eq!((code, job), (M6H_E_HOST, 0), "research must refuse `{solving_row}`");
        assert!(run.error().contains("LG3:capability.grant_mismatch"), "{}", run.error());
    }

    // 3 & 4. Word & preview slot crossing + Job crossing:
    // Run a research import and a check; verify research job never enters solving's m6h_take_job,
    // cannot be cancelled via M6H_JOB_SESSION, and solving job cannot be cancelled via M6H_JOB_RESEARCH.
    let (_, imported) = run.research_run(panel::rows::IMPORT, four_members_args());
    assert_eq!(field(&imported, "state"), string("current"));
    let (check_receipt, check_job) = run.research_invoke(panel::rows::CHECK, r01_check_args());
    assert_ne!(check_job, 0);

    // Solving's m6h_take_job only ever yields the solving job, never the research job.
    let mut taken = 0u64;
    // SAFETY: live handle.
    run.ok(unsafe { m6h_take_job(run.host, &mut taken) });
    assert_eq!(taken, solving_job);
    let mut taken_again = 0u64;
    // SAFETY: live handle.
    run.ok(unsafe { m6h_take_job(run.host, &mut taken_again) });
    assert_eq!(taken_again, 0, "research jobs must never enter solving's editor job consumer");

    // Cross-owner cancel attempts using the ACTUAL live job IDs are refused and leave the other owner's job intact.
    let both_live = || {
        let jobs = array(&run.jobs(), "jobs");
        for (owner, id) in [("session", solving_job), ("research", check_job)] {
            assert!(jobs.iter().any(|j| field(j, "owner") == string(owner) && field(j, "job") == int(id as i64)));
        }
    };
    both_live();
    // SAFETY: a live handle, the real research job ID and one valid result byte.
    run.ok(unsafe { m6h_finish_job(run.host, check_job, b"1".as_ptr(), 1, ptr::null(), 0, ptr::null(), 0) });
    assert_eq!(run.answer(), Value::Null);
    both_live();
    let (cancelled, ans) = run.cancel(M6H_JOB_RESEARCH, solving_job);
    assert_eq!((cancelled, field(&ans, "code")), (0, string("m6h:job.not_live")));
    both_live();
    let (cancelled, ans) = run.cancel(M6H_JOB_SESSION, check_job);
    assert_eq!((cancelled, field(&ans, "code")), (0, string("m6h:job.not_live")));

    both_live();
    // Wait for research check to finish.
    let deadline = Instant::now() + HANG;
    loop {
        run.ok(run.pump());
        let read = run.research_read(&check_receipt);
        if field(&read, "state").as_str() != Some("loading") {
            assert_eq!(field(&read, "state"), string("current"), "{}", read.canonical());
            break;
        }
        assert!(Instant::now() < deadline);
        thread::sleep(Duration::from_millis(5));
    }

    // 5. Answer crossing:
    // - Solving's receipts did not receive any research receipts while research ran.
    assert_eq!(run.receipts(0).len(), solving_receipts_after_negative);
    // - Solving's state digest did not change.
    // SAFETY: live handle.
    run.ok(unsafe { m6h_state_digest(run.host) });
    assert_eq!(run.answer(), solving_digest_before);
    // - Passing a solving (command, request) to m6h_research_read is refused.
    assert_eq!(run.research_read_raw(&preview_cmd, &preview_req), M6H_E_HOST);
    assert!(run.error().contains("KN5:stale.result_gone"), "{}", run.error());
    let shared = run.shared(&check_receipt);
    assert_eq!(field(&shared, "owner"), string("research"));
    assert!(!run.receipts(0).iter().any(|r| r.get("command") == check_receipt.get("command")));
    for (left, right) in [(&preview_receipt, &check_receipt), (&check_receipt, &preview_receipt)] {
        let mixed = json::object([("command", field(left, "command")), ("request", field(right, "request"))]);
        assert_eq!(run.shared(&mixed), Value::Null);
    }
    preview_live(&run);
    assert_eq!(run.shared(&check_receipt), shared);
    // The solve's pinned menu file was never granted here under its solving name.
    let (_, ungranted) = run.research_run(
        panel::rows::IMPORT,
        json::object([("manifest", string(MANIFEST)), ("members", Value::Array(vec![string(&menu_file())]))]),
    );
    assert_eq!(field(&ungranted, "state"), string("error"));
    assert_eq!(field(&ungranted, "code"), string("LG3:capability.not_granted"));

    // Solving job is still live and finishes normally; solving session closes cleanly while research is open!
    let jobs = run.jobs();
    let live = array(&jobs, "jobs");
    assert_eq!(live.len(), 1);
    assert_eq!((field(&live[0], "owner"), field(&live[0], "job")), (string("session"), int(solving_job as i64)));
    // SAFETY: live handle.
    run.ok(unsafe { m6h_finish_job(run.host, solving_job, "99".as_ptr(), 2, ptr::null(), 0, ptr::null(), 0) });
    let (_, cancelled, _) =
        run.invoke_solving("operation.preview.cancel", json::object([("preview", int(preview_id as i64))]));
    assert_eq!(field(&cancelled, "status/name"), string("completed"));
    // The draft's preview key is the editor's.
    // SAFETY: a live handle.
    run.ok(unsafe { m6h_set_focus(run.host, M6H_FOCUS_EDITOR) });
    run.press("Ctrl+Enter");
    // SAFETY: a live handle.
    run.ok(unsafe { m6h_set_focus(run.host, M6H_FOCUS_PUZZLE) });
    run.settle();
    let receipts = run.receipts(0);
    let replay = receipts.last().unwrap();
    assert_eq!(field(replay, "row"), string("operation.preview"));
    assert_eq!(field(replay, "args"), preview_args);
    let (pass, control) = run.close_solving(2);
    assert!(pass, "{}", control.canonical());
    run.research_close();

    // P8-01. A refused reopen cannot even settle a torn tail.
    let journal = solving_folder.join("journal");
    let mut bytes = std::fs::read(&journal).unwrap();
    for tail in [&[][..], &[42, 0][..]] {
        bytes.extend_from_slice(tail);
        std::fs::write(&journal, &bytes).unwrap();
        run.ok(run.research_open_raw(&solving_folder, 1));
        let refused = run.await_open();
        assert_eq!(field(&refused, "state"), string("error"));
        assert_eq!(field(&refused, "code"), string("LG3:capability.grant_mismatch"));
        assert_eq!(field(&refused, "open"), Value::Bool(false));
        assert!(std::fs::read(&journal).unwrap() == bytes);
        assert!(!solving_folder.join("research").exists());
        run.research_close();
    }
}

/// Item 2: the eleven rows of the output panel run through the live C interface; unbuilt rows explain themselves in plain
/// words. The two rows of a claim run in the next test.
#[test]
fn all_eleven_built_rows_run_live_and_unbuilt_rows_say_so_plainly() {
    let mut run = Run::new();
    let folder = fresh("eleven-rows");
    run.research_open(&folder, false);
    let scratch = run.grant_exported_files("eleven-files");

    // Palette lists all 13 rows available, and session.branch.select as not built.
    let palette = run.research_palette();
    let entries = array(&palette, "entries");
    for row in &panel::ROWS {
        let e = entries.iter().find(|e| field(e, "row") == string(row.id)).expect("the panel's row");
        assert_eq!(field(e, "available"), Value::Bool(true), "{}", row.id);
    }
    let branch = entries.iter().find(|e| field(e, "row") == string("session.branch.select")).expect("branch");
    assert_eq!(
        (field(branch, "available"), field(branch, "code")),
        (Value::Bool(false), string("KN5:input.row_not_built"))
    );

    // Unbuilt rows say so in plain words.
    for unbuilt in ["session.branch.select", "research.unbuilt.row", "evidence.unbuilt", "research.claim.delete"] {
        let (code, job) = run.research_invoke_raw(unbuilt, json::object([]));
        assert_eq!((code, job), (M6H_E_HOST, 0));
        assert!(run.error().contains("KN5:input.row_not_built"), "{}", run.error());
        assert!(run.error().contains("is not built"), "{}", run.error());
    }

    // 1. research.archive.inventory (empty before import)
    let (_, inv0) = run.research_run(panel::rows::INVENTORY, json::object([]));
    assert_eq!(field(&inv0, "state"), string("empty"));

    // 2. research.archive.import
    let (_, imported) = run.research_run(panel::rows::IMPORT, four_members_args());
    assert_eq!(field(&imported, "state"), string("current"));
    assert_eq!(field(&imported, "answer/answer/manifest/name"), string(MANIFEST));

    // 1 (again). research.archive.inventory (populated, stage 15)
    let (_, inv15) = run.research_run(panel::rows::INVENTORY, json::object([("stage", int(15))]));
    assert_eq!(field(&inv15, "state"), string("current"));
    let inv_rows = array(&inv15, "answer/answer/rows");
    let r01 = inv_rows.iter().find(|r| field(r, "name") == string(R01)).expect("R01");
    assert_eq!((field(r01, "present"), field(r01, "integrity")), (Value::Bool(true), string("pass")));

    // 3. research.claims
    let (_, claims) = run.research_run(panel::rows::CLAIMS, json::object([("group", string(Q11))]));
    assert_eq!(field(&claims, "state"), string("current"));
    let q11_row = &array(&claims, "answer/answer/rows")[0];
    assert_eq!(field(q11_row, "label"), string("PASS_SHORTENED_THREE_BLOCK_WITNESS_AND_Q11_DEPTH3"));

    // 4. research.check.run
    let (_, check_read) = run.research_run(panel::rows::CHECK, r01_check_args());
    assert_eq!(field(&check_read, "state"), string("current"));
    let sha = field(&check_read, "answer/answer/run").as_str().expect("run sha").to_owned();
    assert_eq!(field(&check_read, "answer/answer/outcome"), string("completed"));
    let checks = array(&check_read, "answer/answer/checks");
    assert_eq!(field(&checks[0], "verdict/kind"), string("pass"));

    // 5. research.check.report
    let (_, report) = run.research_run(panel::rows::REPORT, json::object([("run", string(&sha)), ("check", int(0))]));
    assert_eq!(field(&report, "state"), string("current"));
    assert_eq!(field(&report, "answer/answer/report/verdict/kind"), string("pass"));
    assert!(!array(&report, "answer/answer/report/trace").is_empty());

    // 6. evidence.word
    let (_, word) = run.research_run(panel::rows::WORD, json::object([("group", string(R01_GROUP))]));
    assert_eq!(field(&word, "state"), string("current"));
    let word_rows = array(&word, "answer/answer/rows");
    assert_eq!(field(&word_rows[0], "word/word"), string("open"));

    // 7. research.runs
    let (_, runs) = run.research_run(panel::rows::RUNS, json::object([]));
    assert_eq!(field(&runs, "state"), string("current"));
    assert_eq!(field(&array(&runs, "answer/answer/rows")[0], "run"), string(&sha));
    let archived = array(&runs, "answer/answer/archived");
    assert!(archived.iter().any(|r| field(r, "member") == string(STOP) && field(r, "stop") == Value::Bool(true)));

    // 8. research.run.reproduce
    let (_, repro) = run.research_run(panel::rows::REPRODUCE, json::object([("run", string(&sha))]));
    assert_eq!(field(&repro, "state"), string("current"));
    assert_eq!(field(&repro, "answer/answer/answer/kind"), string("same"));

    // 9. research.bundle.export
    let (_, bundle) = run.research_run(
        panel::rows::BUNDLE,
        json::object([("records", Value::Array(vec![string(R01)])), ("destination", string(BUNDLE_OUT))]),
    );
    assert_eq!(field(&bundle, "state"), string("current"));
    let zip = std::fs::read(scratch.join("bundle.zip")).expect("bundle.zip");
    assert!(zip.starts_with(b"PK"));
    assert_eq!(field(&bundle, "answer/answer/sha256"), string(&c600_digest::sha256_hex(&zip)));

    // 10. research.obligation.export (built as-is, not extended)
    let (_, stmt_id, expected_src, expected_sha) = supported_vector();
    let (_, obl) = run.research_run(
        panel::rows::OBLIGATION,
        json::object([("statement", string(&stmt_id)), ("destination", string(LEAN_OUT))]),
    );
    assert_eq!(field(&obl, "state"), string("current"));
    assert_eq!(field(&obl, "answer/answer/sha256"), string(&expected_sha));
    assert_eq!(std::fs::read(scratch.join("obligation.lean")).expect("lean"), expected_src.as_bytes());

    // 11. research.obligations
    let (_, obligations) = run.research_run(panel::rows::OBLIGATIONS, json::object([]));
    assert_eq!(field(&obligations, "state"), string("current"));
    let anchors = array(&obligations, "answer/answer/rows");
    assert!(anchors.iter().any(|r| field(r, "group") == string(GLOBAL_OPEN)));
    assert_eq!(array(&obligations, "answer/answer/exports").len(), 1);
}

/// A claim of the solver's own through the C interface (ADR-D02.44, package P9-H): made with a picture that the window
/// grants, edited, listed and read, and all of it again after a reopen. No function and no row of its own reads it, no
/// path is in an answer, and the solving session beside it knows neither row.
#[test]
fn a_claim_with_a_picture_is_made_edited_and_read_through_the_c_interface() {
    // One grey point; its check bytes are the format's own.
    const PNG: &[u8] = b"\x89PNG\r\n\x1a\n\x00\x00\x00\x0dIHDR\x00\x00\x00\x01\x00\x00\x00\x01\x08\x00\x00\x00\x00\x3a\x7e\x9b\x55\
        \x00\x00\x00\x0aIDAT\x78\xda\x63\x68\x00\x00\x00\x82\x00\x81\xda\x45\x08\x3b\x00\x00\x00\x00IEND\xae\x42\x60\x82";
    let mut run = Run::new();
    let solving = run.open_solving("claim-solving", M6H_PUZZLE_JUMBLE_OFF);
    let folder = fresh("claim");
    run.research_open(&folder, false);
    let scratch = fresh("claim-files");
    std::fs::create_dir_all(&scratch).unwrap();
    run.temp_dirs.push(scratch.clone());
    let chosen = scratch.join("chosen.png");
    std::fs::write(&chosen, PNG).unwrap();
    let digest = c600_digest::sha256_hex(PNG);
    let picture = json::object([("digest", string(&digest)), ("caption", string("what the window showed"))]);
    let make = json::object([(
        "claim",
        json::object([("sentence", string("N falls by one")), ("pictures", Value::Array(vec![picture]))]),
    )]);
    let own = |run: &Run| run.research_run(panel::rows::CLAIMS, json::object([("stage", int(99))]));
    let page = |run: &Run| run.research_run(panel::rows::CLAIMS, json::object([("group", string("claim/c1"))])).1;
    let edit = |version: i64, sentence: &str| {
        let claim = json::object([("record", string("claim/c1")), ("version", int(version))]);
        json::object([("claim", claim), ("edit", json::object([("sentence", string(sentence))]))])
    };

    let (listed, read) = own(&run);
    assert_eq!((field(&read, "state"), array(&read, "answer/answer/own")), (string("empty"), Vec::new()));
    let (_, refused) = run.research_run(panel::rows::CLAIM_MAKE, make.clone());
    assert_eq!(
        (field(&refused, "status"), field(&refused, "code")),
        (string("failed"), string("LG3:capability.not_granted"))
    );
    assert_eq!(field(&run.research_read(&listed), "state"), string("empty"), "a refusal moves nothing");

    assert_eq!(field(&run.research_grant_read(&format!("picture/{digest}"), &chosen), "state"), string("ready"));
    std::fs::remove_file(&chosen).unwrap();
    let (_, made) = run.research_run(panel::rows::CLAIM_MAKE, make);
    assert_eq!(field(&made, "state"), string("current"), "{}", made.canonical());
    let reference = json::object([("record", string("claim/c1")), ("version", int(1))]);
    assert_eq!(field(&made, "answer/answer/claim"), reference);
    assert_eq!(field(&run.research_read(&listed), "state"), string("stale"));
    assert_eq!(std::fs::read(folder.join(format!("research/pictures/{digest}.png"))).unwrap(), PNG);

    // Nothing in the claim's lists but the picture, and nothing at all in the next one's: both pages say something.
    let read = page(&run);
    assert_eq!(
        (field(&read, "state"), field(&read, "answer/answer/pictures")),
        (string("current"), Value::Array(vec![string("there")]))
    );
    assert_eq!(field(&read, "answer/answer/verdict/kind"), string("not_checked"));
    let bare = json::object([("claim", json::object([("sentence", string("nothing else"))]))]);
    run.research_run(panel::rows::CLAIM_MAKE, bare);
    let (_, read) = run.research_run(panel::rows::CLAIMS, json::object([("group", string("claim/c2"))]));
    assert_eq!(field(&read, "state"), string("current"));

    let (_, edited) = run.research_run(panel::rows::CLAIM_EDIT, edit(1, "N falls by one at every repair"));
    assert_eq!(field(&edited, "answer/answer/claim/version"), int(2));
    let (_, late) = run.research_run(panel::rows::CLAIM_EDIT, edit(1, "the second edit"));
    assert_eq!(field(&late, "code"), string("KN5:stale.revision_changed"));
    assert_eq!(field(&late, "detail"), string("c1 is at revision 2; this edit was made at revision 1"));

    // The solving session beside it refuses both as it refuses every research row, and has nothing of the claim.
    let (_, receipt, _) = run.invoke_solving(panel::rows::RUNS, json::object([]));
    let refused = field(&receipt, "status/error/code");
    let bare = json::object([("claim", json::object([("sentence", string("x"))]))]);
    for (row, args) in [(panel::rows::CLAIM_MAKE, bare), (panel::rows::CLAIM_EDIT, edit(2, "x"))] {
        let (code, receipt, job) = run.invoke_solving(row, args);
        assert_eq!((code, job), (M6H_OK, 0), "{row}");
        assert_eq!(field(&receipt, "status/error/code"), refused, "{row}");
    }
    assert!(!solving.join("research").exists());

    let before = page(&run);
    run.research_close();
    run.research_open(&folder, true);
    let after = page(&run);
    assert_eq!(field(&after, "answer/answer"), field(&before, "answer/answer"));
    let private = path_str(scratch);
    assert!(!after.canonical().contains(&private) && !run.research_status().canonical().contains(&private));
    std::fs::remove_file(folder.join(format!("research/pictures/{digest}.png"))).unwrap();
    assert_eq!(field(&page(&run), "answer/answer/pictures"), Value::Array(vec![string("missing")]));
    let (_, read) = own(&run);
    assert_eq!(field(&read, "state"), string("current"), "an own claim is something to list");
    assert_eq!(array(&read, "answer/answer/own").len(), 2);
}

/// `args` for R01's check, started from the solver's own claim `id`.
fn check_from_claim(id: &str) -> Value {
    let Value::Object(mut args) = r01_check_args() else { panic!("no object") };
    args.insert("group".into(), string(&format!("claim/{id}")));
    Value::Object(args)
}

fn edit_of(id: &str, version: i64, edit: Value) -> Value {
    let claim = json::object([("record", string(&format!("claim/{id}"))), ("version", int(version))]);
    json::object([("claim", claim), ("edit", edit)])
}

/// The edit that makes the run of a check's answer the check of the text that it was started for.
fn attach(answer: &Value) -> Value {
    let check = json::object([
        ("kind", string("run")),
        ("run", field(answer, "record")),
        ("claims", field(answer, "claim/claims")),
    ]);
    json::object([("check", check)])
}

/// A check that is started from a claim says for which text it was started, and is the check of that text alone, also
/// after a reopen: the window attaches what the check's own answer names.
#[test]
fn a_run_that_is_started_from_a_claim_is_the_check_of_that_text_alone() {
    let mut run = Run::new();
    let folder = fresh("claim-check");
    run.research_open(&folder, false);
    run.grant_exported_files("claim-check-files");
    let page = |run: &Run| {
        let read = run.research_run(panel::rows::CLAIMS, json::object([("group", string("claim/c1"))])).1;
        assert_eq!(field(&read, "state"), string("current"), "{}", read.canonical());
        field(&read, "answer/answer")
    };
    let edit = |run: &Run, version: i64, edit: Value| {
        run.research_run(panel::rows::CLAIM_EDIT, edit_of("c1", version, edit)).1
    };
    let claim = json::object([("claim", json::object([("sentence", string("text A"))]))]);
    run.research_run(panel::rows::CLAIM_MAKE, claim);
    let (_, checked) = run.research_run(panel::rows::CHECK, check_from_claim("c1"));
    let checked = field(&checked, "answer/answer");
    let text = json::object([
        ("record", string("claim/c1")),
        ("claims", field(&page(&run), "claims")),
        ("started_by", string("solver")),
    ]);
    assert_eq!((field(&checked, "claim"), field(&checked, "group")), (text.clone(), Value::Null));

    let sentence = |text: &str| json::object([("sentence", string(text))]);
    edit(&run, 1, sentence("text B"));
    let mut of_b = attach(&checked);
    let Value::Object(members) = &mut of_b else { unreachable!() };
    let Some(Value::Object(check)) = members.get_mut("check") else { unreachable!() };
    check.insert("claims".into(), field(&page(&run), "claims"));
    let refused = edit(&run, 2, of_b.clone());
    assert_eq!(field(&refused, "code"), string("KN5:input.argument_form"));
    let detail = "check: this run was started for another text of c1; start it again for the present one";
    assert_eq!(field(&refused, "detail"), string(detail));

    edit(&run, 2, sentence("text A"));
    assert_eq!(field(&edit(&run, 3, attach(&checked)), "answer/answer/claim/version"), int(4));
    assert_eq!(field(&page(&run), "verdict/kind"), string("pass"));
    assert_eq!(field(&page(&run), "started_by"), string("solver"));
    run.research_close();

    run.research_open(&folder, true);
    let (_, runs) = run.research_run(panel::rows::RUNS, json::object([]));
    assert_eq!(field(&array(&runs, "answer/answer/rows")[0], "claim"), text);
    run.research_run(panel::rows::REPRODUCE, json::object([("run", field(&checked, "run"))]));
    assert_eq!(field(&page(&run), "verdict/kind"), string("pass"));
    assert_eq!(field(&page(&run), "checked/started_by"), string("solver"));
    edit(&run, 4, sentence("text B"));
    assert_eq!(field(&edit(&run, 5, of_b), "detail"), string(detail));
}

/// Release cost measurement (run explicitly with `--release -- --ignored --nocapture`): 200 claims, each with a run of its
/// own text as its check, and one claim with 17 pictures of 16 MiB. For the list, for that claim's page and for its making
/// it prints how long the job took on the worker and the longest single call on the frame's thread meanwhile.
#[test]
#[ignore]
fn measure_two_hundred_claims_and_a_page_with_all_its_pictures() {
    const PICTURE: usize = 16 << 20;
    let mut run = Run::new();
    let folder = fresh("claim-cost");
    run.research_open(&folder, false);
    let scratch = run.grant_exported_files("claim-cost-files");
    // A row's job, with the longest call of the frame's thread from the press to the answer.
    let timed = |run: &Run, row: &str, args: Value| {
        let (mut longest, begun) = (("", Duration::ZERO), Instant::now());
        let mut call = |name: &'static str, one: &mut dyn FnMut() -> Value| {
            let at = Instant::now();
            let value = one();
            longest = if at.elapsed() > longest.1 { (name, at.elapsed()) } else { longest };
            value
        };
        let receipt = call("invoke", &mut || run.research_invoke(row, args.clone()).0);
        loop {
            call("pump", &mut || {
                run.ok(run.pump());
                Value::Null
            });
            let read = call("read", &mut || run.research_read(&receipt));
            if field(&read, "state") != string("loading") {
                let (took, text) = (begun.elapsed(), read.canonical().len());
                call("status", &mut || run.research_status());
                call("palette", &mut || run.research_palette());
                return (read, took, longest, text);
            }
            thread::sleep(Duration::from_millis(1));
        }
    };
    let print = |what: &str, (_, took, longest, text): &(Value, Duration, (&str, Duration), usize)| {
        println!(
            "{what}: job {took:?}; longest call of the frame's thread {} {:?}; {text} bytes read",
            longest.0, longest.1
        );
    };
    for n in 1..=200 {
        let id = format!("c{n}");
        let sentence = format!("{n}: {}", "N falls by one at every repair of this kind. ".repeat(4));
        let claim = json::object([("claim", json::object([("sentence", string(sentence.trim()))]))]);
        run.research_run(panel::rows::CLAIM_MAKE, claim);
        let (_, checked) = run.research_run(panel::rows::CHECK, check_from_claim(&id));
        let done =
            run.research_run(panel::rows::CLAIM_EDIT, edit_of(&id, 1, attach(&field(&checked, "answer/answer")))).1;
        assert_eq!(field(&done, "state"), string("current"), "{}", done.canonical());
    }
    for _ in 0..3 {
        let list = timed(&run, panel::rows::CLAIMS, json::object([("stage", int(99))]));
        let own = array(&list.0, "answer/answer/own");
        assert!(own.len() == 200 && own.iter().all(|row| field(row, "verdict/kind") == string("pass")));
        print("list of 200 claims", &list);
    }

    let names: Vec<String> = (0..17u8)
        .map(|n| {
            // One grey point, and a chunk that holds the rest.
            let mut png = b"\x89PNG\r\n\x1a\n".to_vec();
            let mut chunk = |kind: &[u8; 4], data: &[u8]| {
                let mut crc = u32::MAX;
                for byte in kind.iter().chain(data) {
                    crc ^= u32::from(*byte);
                    (0..8).for_each(|_| crc = (crc >> 1) ^ (0xEDB8_8320 & (crc & 1).wrapping_neg()));
                }
                png.extend(u32::try_from(data.len()).unwrap().to_be_bytes());
                png.extend(kind);
                png.extend(data);
                png.extend((!crc).to_be_bytes());
            };
            chunk(b"IHDR", &[0, 0, 0, 1, 0, 0, 0, 1, 8, 0, 0, 0, 0]);
            chunk(b"ruNd", &vec![n; PICTURE - 82]);
            chunk(b"IDAT", &[0x78, 0x01, 0x01, 0x02, 0x00, 0xfd, 0xff, 0x00, 0x80, 0x00, 0x82, 0x00, 0x81]);
            chunk(b"IEND", &[]);
            assert_eq!(png.len(), PICTURE);
            let (digest, file) = (c600_digest::sha256_hex(&png), scratch.join("chosen.png"));
            std::fs::write(&file, png).unwrap();
            assert_eq!(field(&run.research_grant_read(&format!("picture/{digest}"), &file), "state"), string("ready"));
            digest
        })
        .collect();
    let shown = |digest: &String| json::object([("digest", string(digest)), ("caption", string("a picture"))]);
    let origin = json::object([
        ("from", string("solve")),
        ("value", string("N = 14")),
        ("state", string(&"0".repeat(64))),
        ("turns", int(1)),
        ("step", int(1)),
        ("jumble", Value::Bool(true)),
        ("picture", string(&names[16])),
        ("taken", int(1)),
    ]);
    let pictures = Value::Array(names[..16].iter().map(shown).collect());
    let claim = |text: &str| json::object([("sentence", string(text)), ("pictures", pictures.clone())]);
    let make = json::object([("claim", claim("all of them")), ("origin", origin)]);
    let made = timed(&run, panel::rows::CLAIM_MAKE, make);
    assert_eq!(field(&made.0, "state"), string("current"), "{}", made.0.canonical());
    print("a claim made with 17 pictures of 16 MiB", &made);
    for _ in 0..3 {
        let page = timed(&run, panel::rows::CLAIMS, json::object([("group", string("claim/c201"))]));
        assert!(array(&page.0, "answer/answer/pictures").iter().all(|state| *state == string("there")));
        print("its page", &page);
    }
    let again = timed(&run, panel::rows::CLAIM_MAKE, json::object([("claim", claim("the same pictures again"))]));
    print("another claim with 16 of them", &again);
    print("list of 202 claims", &timed(&run, panel::rows::CLAIMS, json::object([("stage", int(99))])));
}

/// Item 3: every answer is bound to both command revision and research-data digest; changed data marks it stale.
#[test]
fn answers_bind_revision_and_research_digest_and_stale_when_data_changes() {
    let mut run = Run::new();
    let folder = fresh("stale");
    run.research_open(&folder, false);
    let _scratch = run.grant_exported_files("stale-files");

    // Read inventory before import: empty, bound to initial revision and research digest.
    let (early_receipt, early_read) = run.research_run(panel::rows::INVENTORY, json::object([]));
    assert_eq!(field(&early_read, "state"), string("empty"));
    let rev0 = field(&early_read, "answer/revision");
    let data0 = field(&early_read, "answer/research");
    assert_eq!(rev0, field(&early_read, "current_revision"));
    assert_eq!(data0, field(&early_read, "current_research"));

    // Import moves research data (file row: revision stays, research digest changes).
    let (_, imp_read) = run.research_run(panel::rows::IMPORT, four_members_args());
    assert_eq!(field(&imp_read, "state"), string("current"));
    let stale_after_import = run.research_read(&early_receipt);
    assert_eq!(field(&stale_after_import, "state"), string("stale"));
    assert_eq!(field(&stale_after_import, "research_moved"), Value::Bool(true));
    assert_eq!(field(&stale_after_import, "at"), rev0);
    assert_ne!(field(&stale_after_import, "current_research"), data0);

    // Refresh claims at head: current.
    let (claims_receipt, claims_read) =
        run.research_run(panel::rows::CLAIMS, json::object([("group", string(R01_GROUP))]));
    assert_eq!(field(&claims_read, "state"), string("current"));
    let rev1 = field(&claims_read, "answer/revision");

    // Check run advances workspace revision AND moves research digest: earlier claims receipt is stale, never current!
    let (_, check_read) = run.research_run(panel::rows::CHECK, r01_check_args());
    assert_eq!(field(&check_read, "state"), string("current"));
    let stale_claims = run.research_read(&claims_receipt);
    assert_eq!(field(&stale_claims, "state"), string("stale"));
    assert_eq!(field(&stale_claims, "at"), rev1);
    assert_eq!(field(&stale_claims, "research_moved"), Value::Bool(true));
    assert_ne!(field(&stale_claims, "current_revision"), rev1);
    assert_ne!(field(&stale_claims, "answer"), Value::Null, "stale answer stays visible, marked stale");

    // Adding a grant alone also marks the current check receipt stale.
    let (check_receipt, _) = run.research_run(panel::rows::RUNS, json::object([]));
    assert_eq!(field(&run.research_read(&check_receipt), "state"), string("current"));
    run.research_grant_write("out/extra.zip", &_scratch.join("extra.zip"));
    let stale_runs = run.research_read(&check_receipt);
    assert_eq!(field(&stale_runs, "state"), string("stale"));
    assert_eq!(field(&stale_runs, "research_moved"), Value::Bool(true));
}

/// Item 4: loading and checks run off the frame thread as jobs with cancel; earlier valid result stays.
#[test]
fn jobs_run_off_frame_thread_with_cancel_and_earlier_result_stays() {
    let mut run = Run::new();
    let folder = fresh("cancel");
    run.research_open(&folder, false);
    let _scratch = run.grant_exported_files("cancel-files");
    run.research_run(panel::rows::IMPORT, four_members_args());

    // First valid check completes.
    let (first_receipt, first_read) = run.research_run(panel::rows::CHECK, r01_check_args());
    assert_eq!(field(&first_read, "state"), string("current"));
    let first_sha = field(&first_read, "answer/answer/run").as_str().expect("sha").to_owned();
    let research_after_first = field(&first_read, "current_research");

    // Start a second check: returns immediately off the frame thread, and cancel stops it before completion.
    let (second_receipt, second_job) = run.research_invoke(panel::rows::CHECK, r01_check_args());
    assert_ne!(second_job, 0);
    // Earlier valid result is still readable immediately without waiting for the second check!
    let still_valid = run.research_read(&first_receipt);
    assert_eq!(field(&still_valid, "state"), string("current"));
    assert_eq!(field(&still_valid, "answer/answer/run"), string(&first_sha));

    // Cancel the live research job through the unified m6h_job_cancel C API.
    let (cancelled, cancel_ans) = run.cancel(M6H_JOB_RESEARCH, second_job);
    assert_eq!((cancelled, field(&cancel_ans, "code")), (1, Value::Null), "{}", cancel_ans.canonical());
    // Wait briefly and pump so the worker returns Host and rolls back any partial work.
    for _ in 0..40 {
        run.ok(run.pump());
        thread::sleep(Duration::from_millis(10));
    }

    let second_read = run.research_read(&second_receipt);
    assert_eq!(field(&second_read, "state"), string("error"));
    assert_eq!(field(&second_read, "code"), string("KN7:cancelled.by_user"));
    assert_eq!(field(&second_read, "answer"), Value::Null);

    // Earlier valid result stayed untouched, and research data did not move.
    let first_after_cancel = run.research_read(&first_receipt);
    assert_eq!(field(&first_after_cancel, "state"), string("current"));
    assert_eq!(field(&first_after_cancel, "current_research"), research_after_first);
    let status = run.research_status();
    assert_eq!(field(&status, "last_valid/research.check.run/command"), field(&first_receipt, "command"));
    assert_eq!(field(&status, "last_valid/research.check.run/stale"), Value::Bool(false));

    // A failed check also leaves the earlier valid result intact.
    let bad_args = json::object([
        ("checker", string("no.such.checker")),
        ("certificate", string(R01)),
        ("inputs", json::object([])),
        ("level", string("poses")),
        ("digest", string(R01_TABLE_DIGEST)),
        ("puzzle", string("jumbling")),
    ]);
    let (_, failed_read) = run.research_run(panel::rows::CHECK, bad_args);
    assert_eq!(field(&failed_read, "state"), string("error"));
    assert_eq!(field(&run.research_read(&first_receipt), "state"), string("current"));
    assert_eq!(
        field(&run.research_status(), "last_valid/research.check.run/command"),
        field(&first_receipt, "command")
    );
}

/// Item 5: reopening restores validated imports and recorded runs, reproduces equally (`check.run` then
/// `run.reproduce`), marks tampered evidence as `not_available`, and rejects forged provenance.
#[test]
fn reopen_restores_imports_and_runs_reproduces_equally_and_rejects_bad_evidence_or_provenance() {
    let mut run = Run::new();
    let folder = fresh("reopen-c");
    // LJ6 is reached by a run that came out the same again, and by nothing before it.
    assert_eq!(run.reached(), None, "no research is open");
    run.research_open(&folder, false);
    assert_eq!(run.reached(), Some(false));
    let _scratch = run.grant_exported_files("reopen-files");

    run.research_run(panel::rows::IMPORT, four_members_args());
    let (_, check1) = run.research_run(panel::rows::CHECK, r01_check_args());
    let run1 = field(&check1, "answer/answer");
    let sha = field(&run1, "run").as_str().expect("sha").to_owned();
    assert_eq!(run.reached(), Some(false), "a run alone reaches nothing");
    let (_, repro1) = run.research_run(panel::rows::REPRODUCE, json::object([("run", string(&sha))]));
    assert_eq!(field(&repro1, "answer/answer/answer/kind"), string("same"));
    assert_eq!(run.reached(), Some(true));
    let payload_sha_1 = field(&repro1, "answer/answer/answer/payload");
    run.research_close();

    // Reopen with zero grants: validated import restores, recorded run has open reading until reproduced.
    let reopened = run.research_open(&folder, true);
    let (_, no_grant) = run.research_run(panel::rows::IMPORT, four_members_args());
    assert_eq!(field(&no_grant, "code"), string(c600_command::code::NOT_GRANTED));
    let restored_imports = array(&reopened, "restored/imports");
    assert_eq!(field(&restored_imports[0], "state"), string("restored"));
    let (_, inv) = run.research_run(panel::rows::INVENTORY, json::object([("stage", int(15))]));
    let r01 = array(&inv, "answer/answer/rows").into_iter().find(|r| field(r, "name") == string(R01)).expect("R01");
    assert_eq!((field(&r01, "present"), field(&r01, "integrity")), (Value::Bool(true), string("pass")));

    let (_, runs_before) = run.research_run(panel::rows::RUNS, json::object([]));
    let rec = &array(&runs_before, "answer/answer/rows")[0];
    assert_eq!(field(rec, "reading/kind"), string("open"));
    assert_eq!(field(rec, "reading/code"), string("KN5:stale.result_gone"));
    let (_, rep_before) =
        run.research_run(panel::rows::REPORT, json::object([("run", string(&sha)), ("check", int(0))]));
    assert_eq!(
        (field(&rep_before, "state"), field(&rep_before, "code")),
        (string("error"), string("KN5:stale.result_gone"))
    );

    // Reproduce from kept bytes (no file granted in this launch): equal payload digest and live report restored!
    let (_, repro2) = run.research_run(panel::rows::REPRODUCE, json::object([("run", string(&sha))]));
    assert_eq!(field(&repro2, "answer/answer/answer/kind"), string("same"));
    assert_eq!(field(&repro2, "answer/answer/answer/payload"), payload_sha_1, "reproduced payload equals first run");
    let (_, runs_after) = run.research_run(panel::rows::RUNS, json::object([]));
    let live = &array(&runs_after, "answer/answer/rows")[0];
    for key in ["run", "record", "branch", "key", "outcome", "outputs", "reading", "checks"] {
        assert_eq!(field(live, key), field(&run1, key), "{key}");
    }
    let (_, rep_after) =
        run.research_run(panel::rows::REPORT, json::object([("run", string(&sha)), ("check", int(0))]));
    assert_eq!(field(&rep_after, "answer/answer/report/verdict/kind"), string("pass"));
    run.research_close();

    // Tamper with kept bytes on disk: reopen marks the import not_available and run repro_input_missing.
    let r01_bytes = std::fs::read(checkout().join(R01)).expect("R01");
    let kept_path = folder.join("research/files").join(c600_digest::sha256_hex(&r01_bytes));
    let mut tampered = std::fs::read(&kept_path).expect("kept R01");
    tampered[0] ^= 1;
    std::fs::write(&kept_path, tampered).expect("tampered");

    let reopened_bad = run.research_open(&folder, true);
    let bad_imp = &array(&reopened_bad, "restored/imports")[0];
    assert_eq!(field(bad_imp, "state"), string("not_available"));
    assert_eq!(field(bad_imp, "missing"), Value::Array(vec![string(R01)]));
    let (_, inv_empty) = run.research_run(panel::rows::INVENTORY, json::object([]));
    assert_eq!(field(&inv_empty, "state"), string("empty"));
    let (_, runs_missing) = run.research_run(panel::rows::RUNS, json::object([]));
    let missing_row = &array(&runs_missing, "answer/answer/rows")[0];
    assert_eq!(field(missing_row, "reading/code"), string("LG4:input.repro_input_missing"));
    let (_, repro_missing) = run.research_run(panel::rows::REPRODUCE, json::object([("run", string(&sha))]));
    assert_eq!(field(&repro_missing, "answer/answer/answer/kind"), string("not_run"));
    assert_eq!(run.reached(), Some(false), "it did not run again");
    run.research_close();

    // Negative provenance test: tamper provenance & digest of the stored workspace record in the journal.
    {
        let disk = Box::new(FsDisk::new(&folder).expect("disk"));
        let store = JournalStore::open(disk).expect("open store");
        let kernel = std::sync::Arc::new(c600_kernel::Kernel::load(&checkout().join("assets")).expect("kernel"));
        let secret = Secret::launch();
        let mut layer = CommandLayer::open(kernel, panel::table(), secret.clone(), store).expect("open layer");
        c600_tools::workspace::install(&mut layer);
        let rec = layer.record(&format!("research.run/{sha}")).expect("record").clone();
        let forged_prov = rec.provenance.replace("\"author\":\"built_in\"", "\"author\":\"own\"");
        assert_ne!(forged_prov, rec.provenance);
        let mut shell = Shell::new(secret, "tamper");
        let wrong_sha = "0".repeat(64);
        for (name, prov) in
            [(format!("research.run/{sha}"), forged_prov), (format!("research.run/{wrong_sha}"), rec.provenance)]
        {
            let args = json::object([
                ("record", string(&name)),
                ("payload", rec.payload.clone()),
                ("provenance", string(&prov)),
            ]);
            let r = shell.invoke(&mut layer, "workspace.set", args).expect("set");
            assert!(matches!(r.status, Status::Completed(_) | Status::Committed(_)), "{r:?}");
        }
    }

    let reopened_forged = run.research_open(&folder, true);
    let restored_runs = array(&reopened_forged, "restored/runs");
    assert!(restored_runs.iter().all(|r| field(r, "state") == string("not_available")));
    let mut codes: Vec<(String, String)> = restored_runs
        .iter()
        .map(|r| (field(r, "run").as_str().unwrap().to_owned(), field(r, "code").as_str().unwrap().to_owned()))
        .collect();
    codes.sort();
    let mut expected = vec![
        ("0".repeat(64), "PS1:input.digest_mismatch".to_owned()),
        (sha.clone(), c600_command::code::PROVENANCE_INCOMPATIBLE.to_owned()),
    ];
    expected.sort();
    assert_eq!(codes, expected);
    let (_, runs_none) = run.research_run(panel::rows::RUNS, json::object([]));
    assert!(field(&runs_none, "answer/answer/rows").as_array().expect("rows").is_empty());
    let (_, repro_none) = run.research_run(panel::rows::REPRODUCE, json::object([("run", string(&sha))]));
    assert_eq!(field(&repro_none, "state"), string("error"));
    assert_eq!(field(&repro_none, "code"), string(c600_command::code::NAMED_OBJECT_INVALID));
}

impl Run {
    fn settled_row(&self, receipt: &Value) -> Value {
        let deadline = Instant::now() + HANG;
        loop {
            let read = self.research_read(receipt);
            if field(&read, "state") != string("loading") {
                return read;
            }
            assert!(Instant::now() < deadline);
            thread::sleep(Duration::from_millis(5));
        }
    }

    fn shared(&self, receipt: &Value) -> Value {
        let cmd = field(receipt, "command");
        let cmd = cmd.as_str().unwrap();
        let req = field(receipt, "request");
        let req = req.as_str().unwrap();
        // SAFETY: live handle, readable command and request, no digest filter.
        self.ok(unsafe { m6h_job_result(self.host, cmd.as_ptr(), cmd.len(), req.as_ptr(), req.len(), ptr::null(), 0) });
        self.answer()
    }
}

#[test]
fn p8_05_and_14_shared_results_use_revision_and_pin_each_last_valid_row() {
    let mut run = Run::new();
    run.research_open(&fresh("revision"), false);
    run.grant_exported_files("revision-files");
    let (check, _) = run.research_invoke(panel::rows::CHECK, r01_check_args());
    let (claims, _) = run.research_invoke(panel::rows::CLAIMS, json::object([("group", string(R01_GROUP))]));
    assert_eq!(field(&run.settled_row(&check), "state"), string("current"));
    let stale = run.settled_row(&claims);
    assert_eq!(field(&stale, "state"), string("stale"));
    assert_eq!(field(&stale, "research_moved"), Value::Bool(false));
    let listed =
        array(&run.jobs(), "results").into_iter().find(|r| field(r, "command") == field(&claims, "command")).unwrap();
    assert_eq!(field(&listed, "stale"), Value::Bool(true));
    assert_eq!(field(&run.shared(&claims), "stale"), Value::Bool(true));
    for _ in 0..VALUES {
        run.research_run(panel::rows::INVENTORY, json::object([]));
    }
    assert_eq!(field(&run.research_read(&check), "state"), string("current"));
    assert_eq!(field(&run.shared(&check), "dropped"), Value::Bool(false));
    assert_eq!(field(&run.research_status(), "last_valid/research.check.run/stale"), Value::Bool(false));
}

#[test]
fn p8_06_regrant_while_queued_does_not_redirect_export() {
    let mut run = Run::new();
    run.research_open(&fresh("regrant"), false);
    let scratch = run.grant_exported_files("regrant-files");
    let (import, imported) = run.research_run(panel::rows::IMPORT, four_members_args());
    assert_eq!(field(&imported, "state"), string("current"), "{}", field(&imported, "detail").canonical());
    let (query, _) = run.research_invoke(panel::rows::CLAIMS, json::object([]));
    let (bundle, _) = run.research_invoke(
        panel::rows::BUNDLE,
        json::object([("destination", string(BUNDLE_OUT)), ("records", Value::Array(vec![string(R01)]))]),
    );
    let other = scratch.join("other.zip");
    run.research_grant_write(BUNDLE_OUT, &other);
    assert_eq!(field(&run.research_read(&import), "state"), string("stale"));
    run.settled_row(&query);
    let result = run.settled_row(&bundle);
    assert!(!other.exists());
    assert!(std::fs::read(scratch.join("bundle.zip")).unwrap().starts_with(b"PK"));
    assert_eq!(field(&result, "state"), string("stale"));
}

#[test]
fn p8_10_open_is_a_cancellable_job() {
    let mut run = Run::new();
    let folder = fresh("loading");
    run.temp_dirs.push(folder.clone());
    run.ok(run.research_open_raw(&folder, 0));
    let loading = run.answer();
    assert_eq!(field(&loading, "state"), string("loading"));
    let job = field(&loading, "job").as_i64().unwrap() as u64;
    assert!(array(&run.jobs(), "jobs").iter().any(|r| field(r, "job") == int(job as i64)));
    assert_eq!(run.cancel(M6H_JOB_RESEARCH, job).0, 1);
    let status = run.research_status();
    assert_eq!(field(&status, "open"), Value::Bool(false));
    assert_eq!(field(&status, "state"), string("cancelled"));
}

#[test]
fn p8_12_old_receipts_and_jobs_cannot_select_a_replacement_session() {
    let mut run = Run::new();
    let first = run.research_open(&fresh("identity-a"), false);
    let (a, _) = run.research_run(panel::rows::INVENTORY, json::object([]));
    run.research_close();
    let folder = fresh("identity-b");
    let second = run.research_open(&folder, false);
    let (b, new) = run.research_invoke(panel::rows::INVENTORY, json::object([]));
    assert_ne!(field(&first, "revision/session"), field(&second, "revision/session"));
    assert_ne!(field(&a, "command"), field(&b, "command"));
    assert_ne!(field(&a, "request"), field(&b, "request"));
    let old = field(&a, "job").as_i64().unwrap() as u64;
    assert_ne!(old, new);
    assert_eq!(run.cancel(M6H_JOB_RESEARCH, old).0, 0);
    assert_eq!(
        run.research_read_raw(field(&a, "command").as_str().unwrap(), field(&a, "request").as_str().unwrap()),
        M6H_E_HOST
    );
    assert_eq!(field(&run.settled_row(&b), "state"), string("empty"));
    run.research_close();
    let reopened = run.research_open(&folder, true);
    assert_eq!(field(&second, "revision/session"), field(&reopened, "revision/session"));
    assert_ne!(field(&second, "revision/epoch"), field(&reopened, "revision/epoch"));
}

#[test]
fn p8_02_storage_aliases_never_become_native_grants() {
    let mut run = Run::new();
    let solve = run.open_solving("protected", M6H_PUZZLE_JUMBLE_OFF);
    let research = fresh("protected-r");
    run.research_open(&research, false);
    let scratch = fresh("aliases");
    std::fs::create_dir_all(&scratch).unwrap();
    run.temp_dirs.push(scratch.clone());
    let other = scratch.join("other");
    std::fs::create_dir_all(&other).unwrap();
    std::fs::write(other.join("journal"), b"other").unwrap();
    std::fs::write(other.join("lock"), b"").unwrap();
    let alias = scratch.join("alias");
    std::fs::hard_link(other.join("journal"), &alias).unwrap();
    let original = std::fs::read(solve.join("journal")).unwrap();
    for path in [
        solve.join("journal"),
        solve.join("objects/../journal"),
        research.join("lock"),
        research.join("research/session"),
        other.join("journal"),
        alias,
    ] {
        let file = path_str(path.clone());
        // SAFETY: live handle, valid UTF-8 name and path.
        let code = unsafe { m6h_research_grant_write(run.host, b"d".as_ptr(), 1, file.as_ptr(), file.len()) };
        assert_eq!(code, M6H_E_HOST);
        assert_eq!(field(&run.research_grant_read("source", &path), "state"), string("error"));
    }
    assert!(std::fs::read(solve.join("journal")).unwrap() == original);
    assert_eq!(std::fs::read(other.join("journal")).unwrap(), b"other");
}

#[test]
fn p8_04_export_and_cancel_have_one_winner() {
    let mut run = Run::new();
    run.research_open(&fresh("publication"), false);
    let scratch = run.grant_exported_files("pub-files");
    run.research_run(panel::rows::IMPORT, four_members_args());
    let path = scratch.join("bundle.zip");
    let args = json::object([("destination", string(BUNDLE_OUT)), ("records", Value::Array(vec![string(R01)]))]);
    let (receipt, id) = run.research_invoke(panel::rows::BUNDLE, args.clone());
    let (won, why) = run.cancel(M6H_JOB_RESEARCH, id);
    if won == 1 {
        assert_eq!(field(&run.settled_row(&receipt), "code"), string(c600_command::code::BY_USER));
        assert_eq!(field(&run.research_status(), "live_jobs"), int(0));
        assert!(!path.exists());
    } else {
        // While it was being published nobody could say so yet; the outcome does.
        let code = field(&why, "code");
        assert!([string("m6h:job.publishing"), string("m6h:job.too_late")].contains(&code), "{code:?}");
        assert_eq!(field(&run.settled_row(&receipt), "state"), string("current"));
        assert!(path.exists());
    }
    let (completed, read) = run.research_run(panel::rows::BUNDLE, args);
    assert_eq!(field(&read, "state"), string("current"));
    let (won, why) = run.cancel(M6H_JOB_RESEARCH, field(&completed, "job").as_i64().unwrap() as u64);
    assert_eq!(won, 0);
    assert_eq!(field(&why, "code"), string("m6h:job.too_late"));
    assert!(std::fs::read(path).unwrap().starts_with(b"PK"));
}
