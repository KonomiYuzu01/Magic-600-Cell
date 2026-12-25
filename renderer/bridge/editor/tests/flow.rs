//! LP4-3's write-check-run flow, headless: the editor library and the host library through their C interfaces, as the
//! shell's panel drives them, over the bridge's C shim and the fake core. The solver types a macro with an error and
//! sees its diagnostic, fixes it, checks it, activates it explicitly, runs it as a program job from the palette and by
//! its key (in this process and in the runtime's own process), previews the word it returned with a command, commits
//! the preview by the key route's token and undoes the commit. Every step that reaches the session goes through the
//! command layer: the invocations through the shell, the run's end as the job's result, the preview, the commit and
//! the undo as rows the keys invoke. Every key event here is synthetic and every frame a fake core's; none of this is
//! Windows, input or GPU evidence.

#[path = "../../tests/common/mod.rs"]
mod common;
#[path = "../../../../rust/c600-overlay/tests/common/mod.rs"]
mod sample;

use std::path::{Path, PathBuf};
use std::ptr;

use c600_kernel::json::{self, Value};
use c600_render::FakeCore;
use c600_shell_editor::*;
use c600_shell_host::overlay::*;
use c600_shell_host::preview::{m6h_preview_bind, m6h_preview_state};
use c600_shell_host::*;
use common::support::SIZE;
use common::{functions, previews, Shim};

const CAMERA: [f32; 16] = [0.0, 1.0, 0.0, 0.0, -1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0];

/// The macro as the solver first types it: its command returns a truth value where it declares a word.
const BROKEN: &str = "edition \"6cs-1\";\nmodule flow requires [];\n\n\
                      export command shown() -> Word effects [] {\n    return true;\n}\n";
/// The fix: the word it returns.
const FIX: &str = "word[+1, -2, +3]";
const WORD: [i32; 3] = [1, -2, 3];
const ROW: &str = "tool.flow.shown";
const KEY: &str = "Ctrl+Shift+KeyR";
const PREVIEW_KEY: &str = "Ctrl+Enter";
const COMMIT_KEY: &str = "Ctrl+Enter";
const UNDO_KEY: &str = "Ctrl+KeyZ";

fn checkout() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..")
}

fn path_text(path: PathBuf) -> String {
    path.to_str().expect("a UTF-8 path").to_owned()
}

/// A session folder that does not exist yet, under the build's own temporary folder (never %TEMP%).
fn fresh(name: &str) -> String {
    let path = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("lp4-3-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&path);
    path_text(path)
}

/// Reads a NUL-terminated text through one of the libraries' sized calls.
fn read(call: impl Fn(*mut u8, u32, *mut u32) -> i32) -> String {
    let mut size = 0u32;
    call(ptr::null_mut(), 0, &mut size);
    let mut buffer = vec![0u8; size as usize];
    assert_eq!(call(buffer.as_mut_ptr(), size, &mut size), 0);
    assert_eq!(buffer.pop(), Some(0));
    String::from_utf8(buffer).expect("UTF-8")
}

fn parse(text: &str) -> Value {
    json::parse(text.as_bytes()).unwrap_or_else(|e| panic!("{e:?}: {text}"))
}

fn field<'a>(value: &'a Value, key: &str) -> &'a str {
    value.get(key).and_then(Value::as_str).unwrap_or_else(|| panic!("no `{key}` in {}", value.canonical()))
}

fn unhex(text: &str) -> [u8; 32] {
    let mut out = [0u8; 32];
    for (i, byte) in out.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&text[2 * i..2 * i + 2], 16).unwrap();
    }
    out
}

/// The receipt's status name.
fn status(receipt: &Value) -> &str {
    receipt.get("status").and_then(|s| s.get("name")).and_then(Value::as_str).expect("a status")
}

/// The host on the fake core with a session open.
struct Host {
    shim: *mut Shim,
    host: *mut ShellHost,
}

impl Host {
    fn open(name: &str) -> Host {
        Host::open_puzzle(name, M6H_PUZZLE_JUMBLE_OFF)
    }

    fn open_puzzle(name: &str, puzzle: u32) -> Host {
        let shim = Box::into_raw(Box::new(Shim { fake: FakeCore::on_surface(SIZE), pad: 0 }));
        let assets = path_text(checkout().join("assets"));
        let mut host = ptr::null_mut();
        let mut table = functions();
        table.frame_submit_panes = previews::submit_panes;
        // SAFETY: the table is the shim's, the context a live shim, the path's bytes are readable.
        let code = unsafe { m6h_create(&table, shim.cast(), assets.as_ptr(), assets.len(), &mut host) };
        assert_eq!(code, M6H_OK);
        let run = Host { shim, host };
        run.fake().complete();
        let (folder, menu) = (fresh(name), path_text(checkout().join("research/jumbling/fixtures/wj-I_a.json")));
        // SAFETY: a live handle, readable bytes, no fixture and no revision output.
        unsafe {
            assert_eq!(m6h_pump(host), M6H_OK);
            assert_eq!(m6h_preview_bind(host, Some(previews::poses), Some(previews::transform)), M6H_OK);
            assert_eq!(m6h_set_viewport(host, SIZE.0, SIZE.1), M6H_OK);
            assert_eq!(m6h_set_camera(host, CAMERA.as_ptr()), M6H_OK);
            let code = m6h_open_session(
                host,
                puzzle,
                folder.as_ptr(),
                folder.len(),
                menu.as_ptr(),
                menu.len(),
                ptr::null(),
                0,
                ptr::null_mut(),
            );
            assert_eq!(code, M6H_OK, "{}", run.error());
        }
        run
    }

    #[allow(clippy::mut_from_ref)]
    fn fake(&self) -> &mut FakeCore {
        // SAFETY: the host uses the shim only inside its calls, never at the same time as the test.
        unsafe { &mut (*self.shim).fake }
    }

    fn error(&self) -> String {
        // SAFETY: a live handle; the buffer holds `capacity` bytes.
        read(|buffer, capacity, size| unsafe { m6h_last_error(self.host, buffer, capacity, size) })
    }

    fn answer(&self) -> Value {
        // SAFETY: a live handle; the buffer holds `capacity` bytes.
        parse(&read(|buffer, capacity, size| unsafe { m6h_answer(self.host, buffer, capacity, size) }))
    }

    fn ok(&self, code: i32, what: &str) {
        assert_eq!(code, M6H_OK, "{what}: {}", self.error());
    }

    fn focus(&self, focus: u32) {
        // SAFETY: a live handle.
        self.ok(unsafe { m6h_set_focus(self.host, focus) }, "focus");
    }

    /// A key-down and its key-up; the press it was and the adopted revision after it.
    fn press(&self, chord: &str) -> M6hKey {
        let mut key = M6hKey::default();
        // SAFETY: a live handle, readable bytes and a writable row.
        self.ok(unsafe { m6h_key_down(self.host, chord.as_ptr(), chord.len(), 0, &mut key) }, chord);
        // SAFETY: a live handle and readable bytes.
        self.ok(unsafe { m6h_key_up(self.host, chord.as_ptr(), chord.len()) }, chord);
        key
    }

    /// Submits a frame, confirms every submitted frame and reads the confirmations, which the host reports to the
    /// command layer. The frame draws the state after the preview, if there is a preview.
    fn present(&self) -> Vec<M6hPresented> {
        let mut submitted = M6hFrame::default();
        // A frame of panes is held until every pane shows the adopted head, whose picture a thread builds: the first pump
        // waits for that build, the core then makes its set ready, and the second pump takes it in.
        // SAFETY: a live handle and a writable row. The flag (2, after) is refused, and stays off, with no preview.
        unsafe {
            self.ok(m6h_pump(self.host), "pump");
            self.fake().complete();
            self.ok(m6h_pump(self.host), "pump");
            self.ok(m6h_set_pane(self.host, 0, VIEW.0, 0, 0, SIZE.0, SIZE.1, 0), "pane");
            let _ = m6h_set_pane_flags(self.host, 0, 2);
            self.ok(m6h_frame(self.host, &mut submitted), "frame");
        }
        assert_eq!(submitted.held, 0, "the frame was held");
        self.fake().complete();
        let last = self.fake().submitted.len() as u64;
        assert!(self.fake().show(last));
        let mut rows = vec![M6hPresented::default(); 16];
        let mut count = 0u32;
        // SAFETY: `rows` holds 16 rows.
        self.ok(unsafe { m6h_read_presented(self.host, rows.as_mut_ptr(), 16, &mut count) }, "presented");
        rows.truncate(count as usize);
        rows
    }

    fn register(&self, module: &str, entry: &str, label: &str, chord: &str) -> i32 {
        // SAFETY: a live handle and readable bytes.
        unsafe {
            m6h_register_row(
                self.host,
                module.as_ptr(),
                module.len(),
                entry.as_ptr(),
                entry.len(),
                label.as_ptr(),
                label.len(),
                chord.as_ptr(),
                chord.len(),
            )
        }
    }

    fn palette(&self) -> Value {
        // SAFETY: a live handle.
        self.ok(unsafe { m6h_palette(self.host) }, "palette");
        self.answer()
    }

    /// Invokes `row` from the palette; its receipt and its program job's ID (0 for none).
    fn invoke(&self, row: &str) -> (Value, u64) {
        let mut job = u64::MAX;
        // SAFETY: a live handle, readable bytes, no arguments and a writable ID.
        self.ok(unsafe { m6h_invoke(self.host, row.as_ptr(), row.len(), ptr::null(), 0, &mut job) }, row);
        (self.answer(), job)
    }

    /// Takes the next program job: its ID and its JSON.
    fn take_job(&self) -> Option<(u64, String)> {
        let mut job = u64::MAX;
        // SAFETY: a live handle and a writable ID.
        self.ok(unsafe { m6h_take_job(self.host, &mut job) }, "take job");
        // SAFETY: a live handle; the buffer holds `capacity` bytes.
        let text = read(|buffer, capacity, size| unsafe { m6h_answer(self.host, buffer, capacity, size) });
        (job != 0).then_some((job, text))
    }

    /// Reports the job with the run's record: its output as the value, or its code and detail as the error. The
    /// receipt of the command that invoked the job.
    fn finish(&self, job: u64, record: &Value) -> Value {
        let (value, code, detail) = match field(record, "status") {
            "completed" => (field(record, "output"), "", ""),
            _ => ("", field(record, "code"), field(record, "detail")),
        };
        // SAFETY: a live handle and readable bytes.
        let code = unsafe {
            m6h_finish_job(
                self.host,
                job,
                value.as_ptr(),
                value.len(),
                code.as_ptr(),
                code.len(),
                detail.as_ptr(),
                detail.len(),
            )
        };
        self.ok(code, "finish job");
        self.answer()
    }

    fn set_draft(&self, word: &[i32]) {
        // SAFETY: a live handle and `word.len()` readable letters.
        self.ok(unsafe { m6h_set_draft_word(self.host, word.as_ptr(), word.len()) }, "draft");
    }

    /// Pumps until the host's worker has computed the preview of a word that is too long for the call of its key.
    fn computed(&self) {
        loop {
            // SAFETY: a live handle.
            self.ok(unsafe { m6h_preview_state(self.host) }, "preview state");
            if self.answer().get("computing") == Some(&Value::Null) {
                return;
            }
            std::thread::yield_now();
            // SAFETY: a live handle.
            self.ok(unsafe { m6h_pump(self.host) }, "pump");
        }
    }
}

impl Drop for Host {
    fn drop(&mut self) {
        // SAFETY: the handle is not used again; the shim outlives it.
        unsafe {
            m6h_destroy(self.host);
            drop(Box::from_raw(self.shim));
        }
    }
}

/// The editor library's handle.
struct Editor(*mut ShellEditor);

impl Editor {
    fn new() -> Editor {
        let mut handle = ptr::null_mut();
        // SAFETY: a writable handle.
        assert_eq!(unsafe { m6e_create(M6E_UNITS_UTF8, &mut handle) }, M6E_OK);
        assert!(!handle.is_null());
        Editor(handle)
    }

    fn error(&self) -> String {
        // SAFETY: a live handle; the buffer holds `capacity` bytes.
        read(|buffer, capacity, size| unsafe { m6e_last_error(self.0, buffer, capacity, size) })
    }

    fn answer(&self) -> Value {
        // SAFETY: a live handle; the buffer holds `capacity` bytes.
        parse(&read(|buffer, capacity, size| unsafe { m6e_answer(self.0, buffer, capacity, size) }))
    }

    fn ok(&self, code: i32, what: &str) -> Value {
        assert_eq!(code, M6E_OK, "{what}: {}", self.error());
        self.answer()
    }

    fn set_text(&self, text: &str) -> Value {
        // SAFETY: a live handle and readable bytes.
        self.ok(unsafe { m6e_set_text(self.0, text.as_ptr(), text.len()) }, "set text")
    }

    fn edit(&self, start: usize, end: usize, text: &str) -> Value {
        // SAFETY: a live handle and readable bytes.
        self.ok(unsafe { m6e_edit(self.0, start as u64, end as u64, text.as_ptr(), text.len()) }, "edit")
    }

    fn diagnose(&self) -> Value {
        // SAFETY: a live handle.
        self.ok(unsafe { m6e_diagnose(self.0) }, "diagnose")
    }

    fn complete(&self, position: usize) -> Value {
        // SAFETY: a live handle.
        self.ok(unsafe { m6e_complete(self.0, position as u64) }, "complete")
    }

    fn check(&self, entry: &str) -> (i32, String) {
        // SAFETY: a live handle and readable bytes.
        let code = unsafe { m6e_check(self.0, entry.as_ptr(), entry.len()) };
        (code, if code == M6E_OK { self.answer().canonical() } else { self.error() })
    }

    fn activate(&self, module: &str, expected: Option<[u8; 32]>, candidate: [u8; 32], reference: [u8; 32]) -> i32 {
        let expected = expected.as_ref().map_or(ptr::null(), |d| d.as_ptr());
        // SAFETY: a live handle, readable bytes and 32-byte digests.
        unsafe { m6e_activate(self.0, module.as_ptr(), module.len(), expected, candidate.as_ptr(), reference.as_ptr()) }
    }

    /// Runs a job and waits for its record.
    fn run(&self, job: &str) -> Value {
        let mut ticket = 0u64;
        // SAFETY: a live handle, readable bytes and a writable ticket.
        self.ok(unsafe { m6e_run(self.0, job.as_ptr(), job.len(), &mut ticket) }, "run");
        assert_ne!(ticket, 0);
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(120);
        loop {
            let mut state = u32::MAX;
            // SAFETY: a live handle and a writable state.
            let record = self.ok(unsafe { m6e_run_poll(self.0, ticket, &mut state) }, "poll");
            match state {
                M6E_RUN_PENDING => {
                    assert!(std::time::Instant::now() < deadline, "the run did not end");
                    std::thread::sleep(std::time::Duration::from_millis(5));
                }
                M6E_RUN_COMPLETED => {
                    assert_eq!(field(&record, "status"), "completed");
                    return record;
                }
                M6E_RUN_REFUSED => {
                    assert_eq!(field(&record, "status"), "refused");
                    return record;
                }
                other => panic!("an unknown run state {other}"),
            }
        }
    }

    fn load_runtime(&self, program: &str) -> i32 {
        // SAFETY: a live handle and readable bytes.
        unsafe { m6e_load_runtime(self.0, program.as_ptr(), program.len()) }
    }
}

impl Drop for Editor {
    fn drop(&mut self) {
        // SAFETY: the handle is not used again.
        unsafe { m6e_destroy(self.0) }
    }
}

fn word(record: &Value) -> Vec<i32> {
    record
        .get("word")
        .and_then(Value::as_array)
        .unwrap_or_else(|| panic!("no word in {}", record.canonical()))
        .iter()
        .map(|l| l.as_i64().unwrap() as i32)
        .collect()
}

#[test]
fn the_abi_versions() {
    assert_eq!(m6e_abi_version(), 1);
    assert_eq!(m6h_abi_version(), 17);
}

#[test]
fn a_macro_is_written_checked_activated_run_previewed_committed_and_undone_through_the_command_layer() {
    let host = Host::open("flow");
    let editor = Editor::new();

    // Write: the macro with an error, and its diagnostic.
    let digest = editor.set_text(BROKEN);
    let diagnosis = editor.diagnose();
    assert_eq!(field(&diagnosis, "digest"), field(&digest, "digest"));
    assert_eq!(field(&diagnosis, "verdict"), "refused", "{}", diagnosis.canonical());
    let first = &diagnosis.get("diagnostics").and_then(Value::as_array).expect("diagnostics")[0];
    assert_eq!(field(first, "code"), "LG2:type.mismatch", "{}", diagnosis.canonical());
    let at = BROKEN.find("true").unwrap();
    let place = first.get("at").expect("a range");
    assert_eq!(place.get("line").and_then(Value::as_i64), Some(5), "{}", diagnosis.canonical());
    assert!(place.get("start").and_then(Value::as_i64).is_some_and(|s| s as usize <= at), "{}", diagnosis.canonical());
    // A draft that does not check is refused before the module set sees it.
    let (code, error) = editor.check("shown");
    assert_eq!(code, M6E_E_REFUSED, "{error}");
    assert_eq!(field(&parse(&error), "code"), "LG2:type.mismatch");

    // Fix: replace `true` with the word; completion offers `word` where the solver types it.
    editor.edit(at, at + "true".len(), "wor");
    let completion = editor.complete(at + 3);
    let labels: Vec<&str> =
        completion.get("candidates").and_then(Value::as_array).unwrap().iter().map(|c| field(c, "label")).collect();
    assert!(labels.contains(&"word"), "{labels:?}");
    assert_eq!(field(&completion, "prefix"), "wor");
    editor.edit(at, at + 3, FIX);
    let diagnosis = editor.diagnose();
    assert_eq!(field(&diagnosis, "verdict"), "checked", "{}", diagnosis.canonical());
    assert_eq!(field(&diagnosis, "module"), "flow");
    assert_eq!(diagnosis.get("exports"), Some(&Value::Array(vec![Value::String("shown".into())])));

    // Check: a candidate, not active.
    let (code, checked) = editor.check("shown");
    assert_eq!(code, M6E_OK, "{checked}");
    let checked = parse(&checked);
    assert_eq!(field(&checked, "module"), "flow");
    assert_eq!(checked.get("active"), Some(&Value::Null));
    let (candidate, reference) = (unhex(field(&checked, "candidate")), unhex(field(&checked, "reference")));

    // The module's row, with its key, in the palette.
    assert_eq!(host.register("flow", "shown", "Show the flow word", KEY), M6H_OK, "{}", host.error());
    assert_eq!(field(&host.answer(), "row"), ROW);
    assert_eq!(host.register("flow", "shown", "Again", ""), M6H_E_HOST, "a row registers once");
    assert_eq!(host.register("flow", "other", "Taken", KEY), M6H_E_HOST, "a key binds one row");
    let palette = host.palette();
    let entry = palette
        .get("entries")
        .and_then(Value::as_array)
        .unwrap()
        .iter()
        .find(|e| field(e, "row") == ROW)
        .unwrap_or_else(|| panic!("{ROW} is not in the palette: {}", palette.canonical()))
        .clone();
    assert_eq!(field(&entry, "label"), "Show the flow word");
    assert_eq!(entry.get("language_defined"), Some(&Value::Bool(true)));
    assert_eq!(entry.get("keys"), Some(&Value::Array(vec![Value::String(KEY.into())])), "{}", entry.canonical());

    // Checked is not active: the job the palette starts is refused when the editor binds it, and fails.
    let (receipt, id) = host.invoke(ROW);
    assert_eq!(status(&receipt), "running", "{}", receipt.canonical());
    let (job, text) = host.take_job().expect("a program job");
    assert_eq!(job, id);
    let refused = editor.run(&text);
    assert_eq!(field(&refused, "code"), "EV1:input.module_not_checked", "{}", refused.canonical());
    let receipt = host.finish(job, &refused);
    assert_eq!(status(&receipt), "failed", "{}", receipt.canonical());
    assert!(host.take_job().is_none());

    // Activate, explicitly; a stale expectation is refused.
    assert_eq!(editor.activate("flow", Some([7; 32]), candidate, reference), M6E_E_REFUSED);
    assert_eq!(field(&parse(&editor.error()), "code"), "EV1:stale.activation_base");
    assert_eq!(editor.activate("flow", None, candidate, reference), M6E_OK, "{}", editor.error());
    let activation = editor.answer();
    assert_eq!(activation.get("previous"), Some(&Value::Null));
    assert_eq!(field(&activation, "new"), field(&checked, "candidate"));

    // Run from the palette, in this process: the job completes with the word.
    let (receipt, id) = host.invoke(ROW);
    assert_eq!(status(&receipt), "running");
    let (job, text) = host.take_job().expect("a program job");
    assert_eq!(job, id);
    let job_json = parse(&text);
    assert_eq!(
        (field(&job_json, "module"), field(&job_json, "entry"), field(&job_json, "row")),
        ("flow", "shown", ROW)
    );
    let ran = editor.run(&text);
    assert_eq!(field(&ran, "host"), "in-process");
    assert_eq!(field(&ran, "closure"), field(&checked, "candidate"));
    assert_eq!(field(&ran, "output"), "[1,-2,3]\n");
    assert_eq!(word(&ran), WORD);
    let receipt = host.finish(job, &ran);
    assert_eq!(status(&receipt), "completed", "{}", receipt.canonical());

    // Run by its key, in the runtime's own process: the same word. While the editor's text field has the focus, a
    // twist key types and reaches no row.
    assert_eq!(editor.load_runtime(env!("CARGO_BIN_EXE_c600-shell-editor-runtime")), M6E_OK, "{}", editor.error());
    host.focus(M6H_FOCUS_EDITOR);
    let typed = host.press("KeyJ");
    assert_eq!(typed.press, M6H_PRESS_NONE);
    assert!(host.take_job().is_none());
    host.focus(M6H_FOCUS_PUZZLE);
    let before = host.press(KEY);
    assert_eq!(before.press, M6H_PRESS_NONE, "a query row changes no state");
    let (job, text) = host.take_job().expect("the key's program job");
    let ran = editor.run(&text);
    assert_eq!(field(&ran, "host"), "process", "{}", ran.canonical());
    assert_eq!(word(&ran), WORD);
    assert_eq!(status(&host.finish(job, &ran)), "completed");

    // Preview: the solver sets the returned word as the draft and previews it by operation.preview's key in the editor;
    // the frames that show the preview are confirmed and reported to the layer. The commit key is the one outside it.
    host.set_draft(&word(&ran));
    host.focus(M6H_FOCUS_EDITOR);
    let previewed = host.press(PREVIEW_KEY);
    host.computed();
    host.focus(M6H_FOCUS_PUZZLE);
    assert_eq!(previewed.press, M6H_PRESS_NONE, "a preview changes no state");
    assert_eq!(previewed.engine_revision, before.engine_revision);
    let unseen = host.press(COMMIT_KEY);
    assert_eq!(unseen.press, M6H_PRESS_NONE, "no commit before a frame showed the preview");
    assert!(!host.present().is_empty(), "a frame showed the preview");

    // Commit by the key route's token, then undo: both adopt a new head.
    let committed = host.press(COMMIT_KEY);
    assert_eq!(committed.press, M6H_PRESS_OTHER, "the commit changed the head");
    assert_eq!(committed.engine_revision, before.engine_revision + 1);
    host.present();
    let undone = host.press(UNDO_KEY);
    assert_eq!(undone.press, M6H_PRESS_OTHER, "the undo changed the head");
    assert_eq!(undone.engine_revision, committed.engine_revision + 1);
    host.present();

    // A second commit by key finds no presented preview: nothing commits without one.
    let again = host.press(COMMIT_KEY);
    assert_eq!(again.press, M6H_PRESS_NONE);
    assert_eq!(again.engine_revision, undone.engine_revision);

    // The close's control: two changes that were no twist press (the commit and the undo), a journal that reopens to
    // the live head, and a live head that is the start again, as the replay of no twist press gives it. (The control
    // passes only for twist presses, so it does not pass here.)
    let mut pass = u32::MAX;
    // SAFETY: a live handle and a writable flag.
    host.ok(unsafe { m6h_close_session(host.host, 0, &mut pass) }, "close");
    // SAFETY: a live handle; the buffer holds `capacity` bytes.
    let control = parse(&read(|buffer, capacity, size| unsafe { m6h_check(host.host, buffer, capacity, size) }));
    assert_eq!(control.get("other_changes").and_then(Value::as_i64), Some(2), "{}", control.canonical());
    assert_eq!(control.get("committed").and_then(Value::as_i64), Some(0));
    let live = control.get("live").and_then(Value::as_str).expect("a live head");
    assert_eq!(control.get("reopened").and_then(Value::as_str), Some(live), "{}", control.canonical());
    assert_eq!(control.get("replayed").and_then(Value::as_str), Some(live), "{}", control.canonical());
}

/// Checks and activates `entry` of the customisation module `source`; the check's answer.
fn activate_entry(editor: &Editor, source: &str, entry: &str) -> Value {
    editor.set_text(source);
    let (code, checked) = editor.check(entry);
    assert_eq!(code, M6E_OK, "{entry}: {checked}");
    let checked = parse(&checked);
    let (candidate, reference) = (unhex(field(&checked, "candidate")), unhex(field(&checked, "reference")));
    let active = checked.get("active").and_then(Value::as_str).map(unhex);
    assert_eq!(editor.activate("customise", active, candidate, reference), M6E_OK, "{}", editor.error());
    checked
}

/// A job for `entry` of the module `customise`, as the host queues one.
fn customise_job(entry: &str) -> String {
    format!(
        r#"{{"job":4,"row":"tool.customise.{entry}","module":"customise","entry":"{entry}","run":"job-4","base":"b",
            "inputs":[],"identity":"58c83f336e451aa64147fe1b8db2d60d7d43806aa3a35122f8403d5af51253f9",
            "mode":"jumble_off","limits":{{"steps":"100000","kernel_cost":"100000","memory":"1000000",
            "output":"100000"}}}}"#
    )
}

/// The template with one more command whose body is `body`.
fn with_command(body: &str) -> String {
    format!("{}\nexport command tried() -> Unit effects [view] {{\n    {body}\n}}\n", customisation::TEMPLATE)
}

/// The operations a completed run staged, in order.
fn operations(record: &Value) -> Vec<String> {
    assert_eq!(field(record, "status"), "completed", "{}", record.canonical());
    let staged = record.get("customisation").unwrap_or_else(|| panic!("no preview in {}", record.canonical()));
    staged.get("operations").and_then(Value::as_array).expect("operations").iter().map(Value::canonical).collect()
}

const STUDIO: [&str; 3] = [
    r#"{"direction":"stacked","op":"pair","share_permille":600,"version":1}"#,
    r#"{"op":"density","preset":"comfortable","version":1}"#,
    r#"{"chord":"Ctrl+F10","context":"global","op":"bind","target":"tool.customise.studio","version":1}"#,
];

#[test]
fn customisation_template_checks_and_runs_in_child() {
    let editor = Editor::new();
    editor.set_text(customisation::TEMPLATE);
    let diagnosis = editor.diagnose();
    assert_eq!(field(&diagnosis, "verdict"), "checked", "{}", diagnosis.canonical());
    let exports = ["side_by_side", "stacked", "studio"].map(|e| Value::String(e.into())).to_vec();
    assert_eq!(diagnosis.get("exports"), Some(&Value::Array(exports)), "the helpers stay private");
    // Every helper, with both ends of each number.
    let calls = [
        (r#"arrange("side", 200)"#, r#"{"direction":"side","op":"pair","share_permille":200,"version":1}"#),
        (r#"arrange("side", 800)"#, r#"{"direction":"side","op":"pair","share_permille":800,"version":1}"#),
        (r#"use_layout("studio")"#, r#"{"id":"studio","op":"use_layout","version":1}"#),
        (r#"reset_layout("studio")"#, r#"{"id":"studio","op":"reset_layout","version":1}"#),
        (r#"density("compact")"#, r#"{"op":"density","preset":"compact","version":1}"#),
        (
            r#"bind("global", "F8", "filter.open")"#,
            r#"{"chord":"F8","context":"global","op":"bind","target":"filter.open","version":1}"#,
        ),
        (r#"unbind("global", "F8")"#, r#"{"chord":"F8","context":"global","op":"unbind","version":1}"#),
        ("key_defaults()", r#"{"op":"key_defaults","version":1}"#),
        (r#"key_name("Mine")"#, r#"{"name":"Mine","op":"key_name","version":1}"#),
        (r#"theme_select("dark")"#, r#"{"family":"dark","op":"theme_select","version":1}"#),
        ("theme_system()", r#"{"op":"theme_system","version":1}"#),
        (
            r#"theme_tune("dark", "k", 0)"#,
            r#"{"family":"dark","knob":"k","millionths":0,"op":"theme_tune","version":1}"#,
        ),
        (
            r#"theme_tune("dark", "k", -9000000)"#,
            r#"{"family":"dark","knob":"k","millionths":-9000000,"op":"theme_tune","version":1}"#,
        ),
    ];
    let steps: Vec<String> = calls.iter().enumerate().map(|(i, (call, _))| format!("let s{i} = {call};")).collect();
    let body = format!("{}\n    return key_defaults();", steps.join("\n    "));
    activate_entry(&editor, &with_command(&body), "tried");
    let mut expected: Vec<&str> = calls.iter().map(|(_, record)| *record).collect();
    expected.push(calls[7].1);
    let here = editor.run(&customise_job("tried"));
    assert_eq!(field(&here, "host"), "in-process");
    assert_eq!(operations(&here), expected);
    assert_eq!(editor.load_runtime(env!("CARGO_BIN_EXE_c600-shell-editor-runtime")), M6E_OK, "{}", editor.error());
    let child = editor.run(&customise_job("tried"));
    assert_eq!(field(&child, "host"), "process");
    assert_eq!(operations(&child), expected, "the child stages what this process stages");
}

#[test]
fn studio_produces_one_preview_and_no_word() {
    let editor = Editor::new();
    let checked = activate_entry(&editor, customisation::TEMPLATE, "studio");
    assert_eq!(editor.load_runtime(env!("CARGO_BIN_EXE_c600-shell-editor-runtime")), M6E_OK, "{}", editor.error());
    let ran = editor.run(&customise_job("studio"));
    assert_eq!(operations(&ran), STUDIO);
    assert_eq!(ran.get("word"), Some(&Value::Null), "a customisation is no word");
    let staged = ran.get("customisation").expect("a preview");
    assert_eq!(field(staged, "module"), "customise");
    assert_eq!(field(staged, "entry"), "studio");
    assert_eq!(field(staged, "author"), "own");
    assert_eq!(field(staged, "closure"), field(&checked, "candidate"));
    assert_eq!(field(staged, "source"), field(&checked, "source"));
}

/// The template as it is shipped, in a clean session and over settings that nobody has changed: checked, approved,
/// activated, run as a job, previewed and applied. The key that it binds then runs the entry that was approved, and the
/// layout history takes the whole change back.
#[test]
fn the_shipped_template_goes_the_whole_way() {
    let editor = Editor::new();
    assert_eq!(editor.load_runtime(env!("CARGO_BIN_EXE_c600-shell-editor-runtime")), M6E_OK, "{}", editor.error());
    let checked = activate_entry(&editor, customisation::TEMPLATE, "studio");
    let host = Host::open("c2-template");
    let user = fresh("c2-template-user");
    // SAFETY: a live handle and readable bytes.
    unsafe {
        host.ok(m6h_overlay_open(host.host, user.as_ptr(), user.len(), 0), "open the overlay");
        host.ok(m6h_overlay_lay(host.host, sample::PRODUCT.as_ptr(), sample::PRODUCT.len()), "lay the overlay");
    }
    // What an activation does: the approved entry's row, and the version that is in use.
    assert_eq!(host.register("customise", "studio", "Studio", ""), M6H_OK, "{}", host.error());
    let reference = field(&checked, "reference");
    // SAFETY: a live handle, used on this thread only and between calls.
    activated(unsafe { &mut *host.host }, "customise", field(&checked, "candidate"), reference);

    let (receipt, id) = host.invoke("tool.customise.studio");
    assert_eq!(status(&receipt), "running", "{}", receipt.canonical());
    let (job, text) = host.take_job().expect("a program job");
    assert_eq!(job, id);
    // SAFETY: this is the host's outstanding job, before the child runs.
    let launch = launched(unsafe { &mut *host.host }, reference).unwrap();
    let ran = editor.run(&text);
    assert_eq!(operations(&ran), STUDIO);
    assert_eq!(status(&host.finish(job, &ran)), "completed");
    // SAFETY: as above.
    let run = completed(unsafe { &mut *host.host }, ran.get("customisation").unwrap(), launch);
    let request = format!(r#"{{"run": {}, "layout": "solve"}}"#, run.expect("the run is taken"));
    let mut preview = 0;
    // SAFETY: a live handle, readable bytes and a writable id.
    host.ok(
        unsafe { m6h_overlay_preview(host.host, request.as_ptr(), request.len(), &mut preview) },
        "the template's change is previewed",
    );
    assert_eq!(host.answer().get("dropped"), Some(&Value::Array(Vec::new())));
    // SAFETY: a live handle.
    host.ok(unsafe { m6h_overlay_commit(host.host, preview) }, "apply");
    let applied = host.answer();
    // The router has no built-in binding of a tool's row, so the key is the window's: it looks the key up in the key map
    // of its last answer and invokes that row.
    let row = |answer: &Value| {
        let keys = answer.get("keymap").and_then(|keymap| keymap.get("bindings")).and_then(Value::as_array).unwrap();
        keys.iter().find(|held| field(held, "key") == "Ctrl+F10").map(|held| field(held, "command").to_owned())
    };
    let state = || {
        // SAFETY: a live handle.
        host.ok(unsafe { m6h_overlay_state(host.host) }, "state");
        host.answer()
    };
    assert_eq!(field(&state(), "recorded"), "in-use");
    host.focus(M6H_FOCUS_PUZZLE);
    host.press("Ctrl+F10");
    assert!(host.take_job().is_none(), "the router leaves the key to the window");
    let (receipt, id) = host.invoke(&row(&applied).expect("the new key is in the window's key map"));
    assert_eq!(status(&receipt), "running", "{}", receipt.canonical());
    let (job, text) = host.take_job().expect("the new key runs the approved entry");
    assert_eq!(job, id);
    assert_eq!(operations(&editor.run(&text)), STUDIO);

    host.press("Ctrl+Alt+KeyZ");
    let undone = state();
    assert_eq!(field(&undone, "recorded"), "in-use");
    assert_eq!(row(undone.get("applied").expect("the window is told")), None, "the undo takes the key back");
}
#[test]
fn late_failure_discards_all_operations() {
    let editor = Editor::new();
    assert_eq!(editor.load_runtime(env!("CARGO_BIN_EXE_c600-shell-editor-runtime")), M6E_OK, "{}", editor.error());
    let refused = |entry: &str, body: &str, code: &str| {
        activate_entry(&editor, &with_command(body), entry);
        let ran = editor.run(&customise_job(entry));
        assert_eq!(field(&ran, "status"), "refused", "{body}: {}", ran.canonical());
        assert_eq!(field(&ran, "code"), code, "{body}: {}", ran.canonical());
        assert!(ran.get("customisation").is_none(), "{body}: a stopped run stages nothing");
    };
    // Two valid changes, then a value that is no change: the run stops and its first two go with it.
    refused(
        "tried",
        r#"let one = arrange("side", 500);
    let two = density("compact");
    return publish_view("not a change");"#,
        "KN5:input.argument_form",
    );
    // One more change than a run may stage.
    let many = "let one = key_defaults();\n    ".replace("one", "s");
    let many: String = (0..64).map(|i| many.replace("let s", &format!("let s{i}"))).collect();
    refused("tried", &format!("{many}return key_defaults();"), "KN7:resource_limit.host_exhausted");
}

/// A program that stages a change does nothing else: one that reads the session, writes a record or returns a value
/// stages nothing.
#[test]
fn a_mixed_customisation_stages_nothing() {
    let editor = Editor::new();
    for (signature, body) in [
        (
            "Unit effects [snapshot, view]",
            "let staged = density(\"compact\");\n    let n = read_snapshot<Int>(\"probe\");\n    return key_defaults();",
        ),
        (
            "Unit effects [view, workspace]",
            "let staged = density(\"compact\");\n    return write_workspace<Text>(\"design/density\", \"compact\");",
        ),
        ("Word effects [view]", "let staged = density(\"compact\");\n    return word[1, -2];"),
    ] {
        let source = format!("{}\nexport command tried() -> {signature} {{\n    {body}\n}}\n", customisation::TEMPLATE);
        activate_entry(&editor, &source, "tried");
        let ran = editor.run(&customise_job("tried"));
        assert_eq!(field(&ran, "status"), "refused", "{signature}: {}", ran.canonical());
        assert_eq!(field(&ran, "code"), "LG3:capability.not_granted", "{signature}: {}", ran.canonical());
        assert!(ran.get("customisation").is_none(), "{signature}");
    }
}

#[test]
fn a_refused_check_and_a_wrong_activation_leave_the_module_set() {
    let editor = Editor::new();
    let fixed = BROKEN.replace("true", FIX);
    editor.set_text(&fixed);
    // An entry the module does not export is refused by the module set.
    let (code, error) = editor.check("missing");
    assert_eq!(code, M6E_E_REFUSED, "{error}");
    // A candidate no check created is refused.
    assert_eq!(editor.activate("flow", None, [1; 32], [2; 32]), M6E_E_REFUSED);
    assert_eq!(field(&parse(&editor.error()), "code"), "EV1:input.module_not_checked");
    // A range off the buffer is refused and changes nothing.
    let before = editor.set_text(&fixed);
    // SAFETY: a live handle and readable bytes.
    let code = unsafe { m6e_edit(editor.0, 0, fixed.len() as u64 + 1, "x".as_ptr(), 1) };
    assert_eq!(code, M6E_E_REFUSED);
    assert_eq!(field(&parse(&editor.error()), "code"), "EV1:input.source_range_invalid");
    let after = editor.diagnose();
    assert_eq!(field(&after, "digest"), field(&before, "digest"));
    // A job that names no active module's entry is a refused run at once.
    let job = r#"{"job":9,"row":"tool.none.go","module":"none","entry":"go","run":"job-9","base":"b","inputs":[],
                 "identity":"58c83f336e451aa64147fe1b8db2d60d7d43806aa3a35122f8403d5af51253f9","mode":"jumble_off",
                 "limits":{"steps":"1","kernel_cost":"1","memory":"1","output":"1"}}"#;
    let record = editor.run(job);
    assert_eq!(field(&record, "code"), "EV1:input.module_not_checked");
    assert_eq!(record.get("job").and_then(Value::as_i64), Some(9));
    // Null arguments.
    // SAFETY: null pointers are refused before any use.
    unsafe {
        assert_eq!(m6e_create(M6E_UNITS_UTF8, ptr::null_mut()), M6E_E_INVALID_ARGUMENT);
        assert_eq!(m6e_diagnose(ptr::null_mut()), M6E_E_INVALID_ARGUMENT);
        assert_eq!(m6e_run(editor.0, ptr::null(), 0, ptr::null_mut()), M6E_E_INVALID_ARGUMENT);
        assert_eq!(
            m6e_activate(editor.0, ptr::null(), 0, ptr::null(), ptr::null(), ptr::null()),
            M6E_E_INVALID_ARGUMENT
        );
    }
}

/// FREEZE-02: a job the layer admitted on a Jumble-on session is never run under a substituted Full identity. A
/// Full-only pure entry (its approval names 600-cell-Full with no menu), registered as an overlay row on a Jumble-on
/// session, invoked and taken, reaches the editor with the session's own mode, and the editor refuses it with
/// `KN1:input.identity_mismatch` before it binds or runs: the record carries no output and no host, and the job
/// fails. The same module's job from a Jumble-off session runs.
#[test]
fn a_job_from_a_jumble_on_session_is_refused_before_its_entry_runs() {
    let editor = Editor::new();
    editor.set_text(&BROKEN.replace("true", FIX));
    let (code, checked) = editor.check("shown");
    assert_eq!(code, M6E_OK, "{checked}");
    let checked = parse(&checked);
    let (candidate, reference) = (unhex(field(&checked, "candidate")), unhex(field(&checked, "reference")));
    assert_eq!(editor.activate("flow", None, candidate, reference), M6E_OK, "{}", editor.error());

    let host = Host::open_puzzle("freeze-02-on", M6H_PUZZLE_JUMBLE_ON);
    assert_eq!(host.register("flow", "shown", "Show the flow word", ""), M6H_OK, "{}", host.error());
    let (receipt, id) = host.invoke(ROW);
    assert_eq!(status(&receipt), "running", "{}", receipt.canonical());
    let (job, text) = host.take_job().expect("a program job");
    assert_eq!(job, id);
    let job_json = parse(&text);
    assert_eq!(field(&job_json, "mode"), "jumble_on", "the job carries the admitting session's mode");
    let refused = editor.run(&text);
    assert_eq!(field(&refused, "status"), "refused", "{}", refused.canonical());
    assert_eq!(field(&refused, "code"), "KN1:input.identity_mismatch", "{}", refused.canonical());
    assert!(refused.get("output").is_none() && refused.get("host").is_none(), "the entry never ran");
    assert_eq!(status(&host.finish(job, &refused)), "failed");
    assert!(host.take_job().is_none());

    // A job without the session's identity is malformed, not a Full job.
    let stripped = text.replace(r#""mode":"jumble_on","#, "");
    assert_ne!(stripped, text);
    let mut ticket = 0u64;
    // SAFETY: a live handle, readable bytes and a writable ticket.
    let code = unsafe { m6e_run(editor.0, stripped.as_ptr(), stripped.len(), &mut ticket) };
    assert_eq!(code, M6E_E_INVALID_ARGUMENT);

    // The same module from a Jumble-off session runs.
    let host = Host::open("freeze-02-off");
    assert_eq!(host.register("flow", "shown", "Show the flow word", ""), M6H_OK, "{}", host.error());
    let (_, id) = host.invoke(ROW);
    let (job, text) = host.take_job().expect("a program job");
    assert_eq!(job, id);
    assert_eq!(field(&parse(&text), "mode"), "jumble_off");
    let ran = editor.run(&text);
    assert_eq!(word(&ran), WORD, "{}", ran.canonical());
    assert_eq!(status(&host.finish(job, &ran)), "completed");
}
