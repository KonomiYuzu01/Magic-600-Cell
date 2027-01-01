//! What the flow tests share: the editor library and the host library through their C interfaces, as the shell's panel
//! drives them, over the bridge's C shim and the fake core. A session is the product's own, with everything that
//! `Turns` installs in it: no test adds a part.

#![allow(dead_code)]

#[path = "../../../tests/common/mod.rs"]
mod common;
pub mod desk;

use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::ptr;
use std::sync::Arc;
use std::time::{Duration, Instant};

use c600_kernel::json::{self, Value};
use c600_kernel::Kernel;
use c600_render::FakeCore;
use c600_render_ffi::StageFunctions;
use c600_shell_editor::*;
use c600_shell_host::lifecycle::m6h_lifecycle;
use c600_shell_host::overlay::{m6h_overlay_copies, m6h_overlay_lay, m6h_overlay_open};
use c600_shell_host::own_stage::*;
use c600_shell_host::preload::load_exact;
use c600_shell_host::preview::{m6h_preview_bind, m6h_preview_state};
use c600_shell_host::programs::*;
use c600_shell_host::results::*;
use c600_shell_host::services::{
    m6h_choose_document_on, m6h_document, m6h_document_file, m6h_documents, m6h_edit_document_on, m6h_invoke_on,
    m6h_open_folder,
};
use c600_shell_host::turns::{Opening, Puzzle, Turns};
use c600_shell_host::*;
use common::support::SIZE;
use common::{functions, previews, stages, Shim};

/// What the program ships, for the customisations to lie over.
pub const PRODUCT: &str = r#"{"format": "magic600-overlay-product", "version": 1, "layouts": [], "keymap": [], "commands": {},
    "theme": {"families": {"instrument": {"contrast": [0, 1]}}, "densities": ["default"], "scenes": ["solving"], "roles": [],
    "scale": [0.5, 4]}}"#;

const CAMERA: [f32; 16] = [0.0, 1.0, 0.0, 0.0, -1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0];

/// The commit's key outside the code field ([`M6H_FOCUS_PUZZLE`]). In the code field the same key asks for a preview of the
/// draft, and the commit is [`EDITOR_COMMIT_KEY`] (ADR-D03.32).
pub const COMMIT_KEY: &str = "Ctrl+Enter";
pub const EDITOR_COMMIT_KEY: &str = "Ctrl+Shift+Enter";
pub const UNDO_KEY: &str = "Ctrl+KeyZ";
/// The desk's undo as the keymap gives it, also as a physical chord.
pub const DESK_UNDO_KEY: &str = "Ctrl+Alt+KeyZ";
/// The runtime's child, which the host starts for a run.
pub const RUNTIME: &str = env!("CARGO_BIN_EXE_c600-shell-editor-runtime");

pub fn checkout() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..")
}

fn path_text(path: PathBuf) -> String {
    path.to_str().expect("a UTF-8 path").to_owned()
}

/// A session folder that does not exist yet, under the build's own temporary folder (never %TEMP%).
pub fn fresh(name: &str) -> String {
    let path = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("lp4-3-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&path);
    path_text(path)
}

/// Reads a NUL-terminated text through one of the libraries' sized calls.
pub fn read(call: impl Fn(*mut u8, u32, *mut u32) -> i32) -> String {
    let mut size = 0u32;
    call(ptr::null_mut(), 0, &mut size);
    let mut buffer = vec![0u8; size as usize];
    assert_eq!(call(buffer.as_mut_ptr(), size, &mut size), 0);
    assert_eq!(buffer.pop(), Some(0));
    String::from_utf8(buffer).expect("UTF-8")
}

pub fn parse(text: &str) -> Value {
    json::parse(text.as_bytes()).unwrap_or_else(|e| panic!("{e:?}: {text}"))
}

pub fn field<'a>(value: &'a Value, key: &str) -> &'a str {
    value.get(key).and_then(Value::as_str).unwrap_or_else(|| panic!("no `{key}` in {}", value.canonical()))
}

pub fn unhex(text: &str) -> [u8; 32] {
    let mut out = [0u8; 32];
    for (i, byte) in out.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&text[2 * i..2 * i + 2], 16).unwrap();
    }
    out
}

/// The receipt's status name.
pub fn status(receipt: &Value) -> &str {
    receipt.get("status").and_then(|s| s.get("name")).and_then(Value::as_str).expect("a status")
}

pub fn word(letters: &[i64]) -> Value {
    Value::Array(letters.iter().map(|&letter| Value::Int(letter)).collect())
}

/// The host on the fake core with a session open.
pub struct Host {
    shim: *mut Shim,
    pub host: *mut ShellHost,
    /// The open session's folder.
    folder: RefCell<String>,
    /// The job of the last invocation.
    job: Cell<u64>,
}

impl Host {
    pub fn open(name: &str) -> Host {
        Host::open_puzzle(name, Puzzle::JumbleOff)
    }

    pub fn open_puzzle(name: &str, puzzle: Puzzle) -> Host {
        let run = Host::start();
        run.switch(name, puzzle);
        run
    }

    /// The host as the program starts it: no session is open yet.
    pub fn start() -> Host {
        Host::start_with(checkout().join("assets"))
    }

    /// [`Host::start`] with the model's files in the folder `assets`.
    pub fn start_with(assets: PathBuf) -> Host {
        let shim = Box::into_raw(Box::new(Shim { fake: FakeCore::on_surface(SIZE), pad: 0 }));
        let assets = path_text(assets);
        let mut host = ptr::null_mut();
        let mut table = functions();
        table.frame_submit_panes = previews::submit_panes;
        // SAFETY: the table is the shim's, the context a live shim, the path's bytes are readable.
        let code = unsafe { m6h_create(&table, shim.cast(), assets.as_ptr(), assets.len(), &mut host) };
        assert_eq!(code, M6H_OK);
        let run = Host { shim, host, folder: RefCell::default(), job: Cell::default() };
        run.fake().complete();
        // SAFETY: a live handle and a readable matrix.
        unsafe {
            assert_eq!(m6h_pump(host), M6H_OK);
            assert_eq!(m6h_preview_bind(host, Some(previews::poses), Some(previews::transform)), M6H_OK);
            assert_eq!(m6h_set_viewport(host, SIZE.0, SIZE.1), M6H_OK);
            assert_eq!(m6h_set_camera(host, CAMERA.as_ptr()), M6H_OK);
        }
        run
    }

    /// Opens the account's folder and puts what it has in force, as the window does once: the customisations, the solver's
    /// library with their consents, and the record of texts.
    pub fn account(&self, folder: &str) {
        self.account_in(folder, false);
    }

    pub fn account_in(&self, folder: &str, safe_mode: bool) {
        // SAFETY: a live handle and readable bytes.
        unsafe {
            let code = m6h_overlay_open(self.host, folder.as_ptr(), folder.len(), u32::from(safe_mode));
            self.ok(code, "the account's folder");
            self.ok(m6h_overlay_lay(self.host, PRODUCT.as_ptr(), PRODUCT.len()), "lay the overlay");
        }
    }

    /// Asks for something of the solver's modules and what they agreed to (`m6h_overlay_copies`): what the call itself says.
    pub fn copies(&self, request: &Value) -> Value {
        let request = request.canonical();
        // SAFETY: a live handle and readable bytes.
        self.ok(unsafe { m6h_overlay_copies(self.host, request.as_ptr(), request.len()) }, &request);
        self.answer()
    }

    /// The answer with the number `asked`, or its refusal. The answers before it are passed over.
    pub fn copies_told(&self, asked: i64) -> Result<Value, String> {
        for _ in 0..20_000 {
            let taken = self.copies(&json::object([("do", Value::String("take".to_owned()))]));
            if taken.get("number") == Some(&Value::Int(asked)) {
                let refused = taken.get("refused").and_then(Value::as_str);
                return refused.map_or_else(|| Ok(taken.get("answer").unwrap().clone()), |why| Err(why.to_owned()));
            }
            std::thread::sleep(Duration::from_millis(1));
        }
        panic!("no answer to {asked}");
    }

    /// The solver looks at what the open script `source` of another author asks for, and agrees.
    pub fn trust(&self, source: &str) {
        let digest = c600_digest::sha256_hex(source.as_bytes());
        let ask = |fields: &[(&str, &str)]| {
            let request = fields.iter().map(|(name, value)| ((*name).to_owned(), Value::String((*value).to_owned())));
            let number = self.copies(&Value::Object(request.collect())).get("number").and_then(Value::as_i64);
            self.copies_told(number.expect("a number")).unwrap_or_else(|why| panic!("{why}"))
        };
        let shown = ask(&[("do", "script"), ("digest", &digest)]);
        ask(&[("do", "agree"), ("digest", &digest), ("sheet", field(&shown, "sheet"))]);
    }

    /// Runs a row of the solver's own solves (`m6h_lifecycle`): what the window shows of the solve that is open then.
    pub fn solve(&self, row: &str, args: Value) -> Value {
        let request = json::object([("row", Value::String(row.to_owned())), ("args", args)]).canonical();
        // SAFETY: a live handle and readable bytes.
        self.ok(unsafe { m6h_lifecycle(self.host, request.as_ptr(), request.len()) }, row);
        let answer = self.answer();
        self.folder.replace(field(&answer, "session").to_owned());
        answer
    }

    /// Opens the solver's own view, over the stage calls of the core.
    pub fn open_stages(&self) {
        // SAFETY: a live handle and the table of the shim that it has.
        unsafe {
            self.ok(m6h_bind_stages(self.host, &stages::table(), size_of::<StageFunctions>()), "the stage calls");
            self.ok(m6h_open_own_view(self.host), "the own view");
        }
    }

    /// Asks for the stage `text`, called `name`, in the own view.
    pub fn ask_stage(&self, name: &str, text: &str) {
        // SAFETY: a live handle and readable bytes.
        let code = unsafe { m6h_own_stage_check(self.host, name.as_ptr(), name.len(), text.as_ptr(), text.len()) };
        self.ok(code, "a stage");
    }

    /// How the own view stands, after one more pump of the host.
    pub fn stages(&self) -> Value {
        // SAFETY: a live handle.
        unsafe {
            self.ok(m6h_pump(self.host), "pump");
            self.ok(m6h_own_stage(self.host), "the own stages");
        }
        self.answer()
    }

    /// The same once the newest request is neither checked nor compiled any more.
    pub fn staged(&self) -> Value {
        for _ in 0..20_000 {
            let now = self.stages();
            let state = now.get("asked").and_then(|asked| asked.get("state")).and_then(Value::as_str);
            if !matches!(state, Some("checking" | "compiling")) {
                return now;
            }
            std::thread::sleep(Duration::from_millis(1));
        }
        panic!("no answer to the stage")
    }

    /// How many polls of the core each compile takes from now on.
    pub fn compiles_slowly(&self, polls: u32) {
        self.fake().stage_waits = polls;
    }

    /// The stages that the core holds, and those among them that it draws a view with.
    pub fn drawn_stages(&self) -> (usize, usize) {
        let drawn =
            self.fake().view_stages.map_or(0, |set| [set.vertex, set.fragment].iter().filter(|&&one| one != 0).count());
        (self.fake().stages.len(), drawn)
    }

    /// The open document `id` with its contents.
    pub fn document(&self, id: &str) -> Value {
        // SAFETY: a live handle and readable bytes.
        self.ok(unsafe { m6h_document(self.host, id.as_ptr(), id.len()) }, "document");
        self.answer()
    }

    /// Puts `contents` into the open script `id`, as the panel's field does.
    pub fn edit_script(&self, id: &str, contents: &str) {
        let document = self.document(id);
        let mark =
            ["document", "number", "edit", "sha256", "file"].map(|key| (key, document.get(key).unwrap().clone()));
        let expect = [("opening", document.get("opening").unwrap().clone()), ("document", json::object(mark))];
        let expect = json::object(expect).canonical();
        let (mut buffer, mut size) = (vec![0u8; 1 << 16], 0u32);
        // SAFETY: a live handle, readable bytes and a buffer of its capacity.
        let code = unsafe {
            m6h_edit_document_on(
                self.host,
                expect.as_ptr(),
                expect.len(),
                contents.as_ptr(),
                contents.len(),
                buffer.as_mut_ptr(),
                buffer.len() as u32,
                &mut size,
            )
        };
        self.ok(code, "edit");
        assert_eq!(self.document(id).get("contents").and_then(Value::as_str), Some(contents));
    }

    /// The document `id` with what its file has now, which the window asks for.
    pub fn document_file(&self, id: &str) -> Value {
        // SAFETY: a live handle and readable bytes.
        self.ok(unsafe { m6h_document_file(self.host, id.as_ptr(), id.len()) }, "document file");
        self.answer()
    }

    /// The solver goes on with one `version` of the document `id`: its own `text`, or that of its `file`, which is `found`.
    pub fn choose(&self, id: &str, found: &str, version: &str) {
        let document = self.document(id);
        let mark =
            ["document", "number", "edit", "sha256", "file"].map(|key| (key, document.get(key).unwrap().clone()));
        let opening = document.get("opening").unwrap().clone();
        let expect = json::object([("opening", opening), ("document", json::object(mark))]).canonical();
        let sha256 = c600_digest::sha256_hex(found.as_bytes());
        let [expect, sha256, version] = [&*expect, &*sha256, version].map(str::as_bytes);
        // SAFETY: a live handle and readable bytes.
        let code = unsafe {
            m6h_choose_document_on(
                self.host,
                expect.as_ptr(),
                expect.len(),
                sha256.as_ptr(),
                sha256.len(),
                version.as_ptr(),
                version.len(),
            )
        };
        self.ok(code, "choose");
    }

    /// Opens the folder `folder` to the documents: the name by which a file in it is named.
    pub fn grant(&self, folder: &str) -> String {
        // SAFETY: a live handle and readable bytes.
        self.ok(unsafe { m6h_open_folder(self.host, folder.as_ptr(), folder.len()) }, "open the folder");
        field(&self.answer(), "folder").to_owned()
    }

    /// Opens a new session in place of an open one.
    pub fn switch(&self, name: &str, puzzle: Puzzle) {
        self.begin(fresh(name), |opening| Turns::create(opening, puzzle).expect("the new session"));
    }

    /// Ends the open session, as a switch does before it opens the next one.
    pub fn retire(&self) {
        // SAFETY: a live handle, used on this thread only and between calls.
        unsafe { &mut *self.host }.retire_session().expect("an open session");
    }

    /// Every file of the session's folder: what the session has written. The record of the texts that ran here is the
    /// host's and no part of the session, and a thread writes it at any time (`record.rs` has its tests).
    pub fn files(&self) -> Vec<(String, Vec<u8>)> {
        let entries = std::fs::read_dir(&*self.folder.borrow()).expect("the session's folder");
        let files = entries.filter_map(Result::ok).filter(|e| e.file_type().is_ok_and(|kind| kind.is_file()));
        let of_the_host = |name: &str| name.starts_with("workspace-record") || name.ends_with(".tmp");
        let files = files.filter(|file| !of_the_host(&file.file_name().to_string_lossy()));
        let mut files: Vec<_> = files
            .map(|file| {
                (file.file_name().to_string_lossy().into_owned(), std::fs::read(file.path()).unwrap_or_default())
            })
            .collect();
        files.sort();
        files
    }

    /// The open session's folder.
    pub fn folder(&self) -> PathBuf {
        PathBuf::from(&*self.folder.borrow())
    }

    /// Where the session's journal holds a commit whose word has `block`.
    pub fn journaled(&self, block: &Value) -> Vec<usize> {
        let field = format!("\"block\":{}", block.canonical()).into_bytes();
        let journal = self.journal();
        journal.windows(field.len()).enumerate().filter(|(_, window)| *window == field).map(|(at, _)| at).collect()
    }

    /// The bytes of the session's journal.
    pub fn journal(&self) -> Vec<u8> {
        self.files().into_iter().find(|(name, _)| name == "journal").expect("the journal").1
    }

    /// The newest receipt.
    pub fn receipt(&self) -> Value {
        // SAFETY: a live handle and no place for the number.
        self.ok(unsafe { m6h_receipts(self.host, 0, ptr::null_mut()) }, "receipts");
        let answer = self.answer();
        answer.get("receipts").and_then(Value::as_array).and_then(<[Value]>::last).expect("a receipt").clone()
    }

    /// The jobs of the session and their results, which bring its runs up to date and read no result of one.
    pub fn jobs(&self) -> Value {
        // SAFETY: a live handle.
        self.ok(unsafe { m6h_jobs(self.host) }, "jobs");
        self.answer()
    }

    /// The token of the open session.
    pub fn session(&self) -> i64 {
        // SAFETY: a live handle.
        self.ok(unsafe { m6h_program_result(self.host) }, "program result");
        self.answer().get("session").and_then(Value::as_i64).expect("a session token")
    }

    /// Closes the session and opens it again from its journal.
    pub fn reopen(&self) {
        self.reopen_after(|_| ());
    }

    /// Closes the session, does `between` with its folder and opens it again.
    pub fn reopen_after(&self, between: impl FnOnce(&Path)) {
        let folder = self.folder.borrow().clone();
        self.begin(folder, |opening| {
            between(opening.folder);
            Turns::resume(opening).expect("the reopened session")
        });
    }

    fn begin(&self, folder: String, open: impl FnOnce(Opening<'_>) -> Turns) {
        // SAFETY: a live handle, used on this thread only and between calls.
        let host = unsafe { &mut *self.host };
        let _ = host.retire_session();
        let gate = host.gate().expect("the kernel check");
        let assets = checkout().join("assets");
        let opening = Opening {
            kernel: Arc::new(Kernel::load(&assets).expect("the model")),
            exact: Box::new(|| load_exact(&assets)),
            folder: Path::new(&folder),
            menu_file: &checkout().join("research/jumbling/fixtures/wj-I_a.json"),
            overlay: None,
            gate: &gate,
            disk: None,
        };
        host.start_session(open(opening), Path::new(&folder)).expect("the session starts");
        self.folder.replace(folder);
        self.job.set(0);
    }

    #[allow(clippy::mut_from_ref)]
    fn fake(&self) -> &mut FakeCore {
        // SAFETY: the host uses the shim only inside its calls, never at the same time as the test.
        unsafe { &mut (*self.shim).fake }
    }

    pub fn error(&self) -> String {
        // SAFETY: a live handle; the buffer holds `capacity` bytes.
        read(|buffer, capacity, size| unsafe { m6h_last_error(self.host, buffer, capacity, size) })
    }

    pub fn answer(&self) -> Value {
        // SAFETY: a live handle; the buffer holds `capacity` bytes.
        parse(&read(|buffer, capacity, size| unsafe { m6h_answer(self.host, buffer, capacity, size) }))
    }

    pub fn ok(&self, code: i32, what: &str) {
        assert_eq!(code, M6H_OK, "{what}: {}", self.error());
    }

    pub fn focus(&self, focus: u32) {
        // SAFETY: a live handle.
        self.ok(unsafe { m6h_set_focus(self.host, focus) }, "focus");
    }

    /// A key-down and its key-up; the press it was and the adopted revision after it.
    pub fn press(&self, chord: &str) -> M6hKey {
        let mut key = M6hKey::default();
        // SAFETY: a live handle, readable bytes and a writable row.
        self.ok(unsafe { m6h_key_down(self.host, chord.as_ptr(), chord.len(), 0, &mut key) }, chord);
        // SAFETY: a live handle and readable bytes.
        self.ok(unsafe { m6h_key_up(self.host, chord.as_ptr(), chord.len()) }, chord);
        key
    }

    /// Submits a frame, confirms every submitted frame and reads the confirmations, which the host reports to the
    /// command layer. The frame draws the state after the preview, if there is a preview.
    pub fn present(&self) -> Vec<M6hPresented> {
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

    pub fn register(&self, module: &str, entry: &str, label: &str, chord: &str) -> i32 {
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

    pub fn palette(&self) -> Value {
        // SAFETY: a live handle.
        self.ok(unsafe { m6h_palette(self.host) }, "palette");
        self.answer()
    }

    /// Invokes `row` from the palette; its receipt and its program job's ID (0 for none).
    pub fn invoke(&self, row: &str) -> (Value, u64) {
        self.invoke_with(row, "")
    }

    /// Invokes `row` with `args`, a JSON object or nothing.
    pub fn invoke_with(&self, row: &str, args: &str) -> (Value, u64) {
        let mut job = u64::MAX;
        let bytes = if args.is_empty() { ptr::null() } else { args.as_ptr() };
        // SAFETY: a live handle, readable bytes and a writable ID.
        let code = unsafe { m6h_invoke(self.host, row.as_ptr(), row.len(), bytes, args.len(), &mut job) };
        self.ok(code, row);
        self.job.set(job);
        (self.answer(), job)
    }

    /// Takes the next program job that the host runs no program for: its ID and its JSON.
    pub fn take_job(&self) -> Option<(u64, String)> {
        let mut job = u64::MAX;
        // SAFETY: a live handle and a writable ID.
        self.ok(unsafe { m6h_take_job(self.host, &mut job) }, "take job");
        // SAFETY: a live handle; the buffer holds `capacity` bytes.
        let text = read(|buffer, capacity, size| unsafe { m6h_answer(self.host, buffer, capacity, size) });
        (job != 0).then_some((job, text))
    }

    /// Ends the job with an error; the receipt of the command that invoked the job.
    pub fn fail(&self, job: u64, code: &str, detail: &str) -> Value {
        // SAFETY: a live handle and readable bytes.
        let code = unsafe {
            m6h_finish_job(self.host, job, ptr::null(), 0, code.as_ptr(), code.len(), detail.as_ptr(), detail.len())
        };
        self.ok(code, "finish job");
        self.answer()
    }

    /// Gives the session an activated program, as the panel does after `m6e_activate`: `m6h_set_program`'s code.
    pub fn set_program(&self, program: &Value) -> i32 {
        self.set_program_at(program, RUNTIME)
    }

    /// [`Host::set_program`] with the runtime's program at `runtime`.
    pub fn set_program_at(&self, program: &Value, runtime: &str) -> i32 {
        let program = program.canonical();
        // SAFETY: a live handle and readable bytes.
        unsafe { m6h_set_program(self.host, program.as_ptr(), program.len(), runtime.as_ptr(), runtime.len()) }
    }

    /// Tells the host the editor's document, whose text the solver typed.
    pub fn text(&self, digest: &str) {
        self.came(digest, "typed", "");
    }

    /// Tells the host that the document changed, before its digest is known, as the panel does at once.
    pub fn changed(&self) {
        self.came("", "typed", "");
    }

    /// Tells the host the editor's document and how its text came.
    pub fn came(&self, digest: &str, route: &str, lineage: &str) {
        // SAFETY: a live handle and readable bytes.
        let code = unsafe {
            m6h_program_text(
                self.host,
                digest.as_ptr(),
                digest.len(),
                route.as_ptr(),
                route.len(),
                lineage.as_ptr(),
                lineage.len(),
            )
        };
        self.ok(code, "text");
    }

    /// What the host says of an empty text: the open puzzle is in it.
    pub fn answer_of_text(&self) -> Value {
        self.known(&c600_digest::sha256_hex(b""))
    }

    /// Whose the text with `digest` is, without a script that shows it.
    pub fn known(&self, digest: &str) -> Value {
        // SAFETY: a live handle and readable bytes.
        self.ok(unsafe { m6h_known_text(self.host, digest.as_ptr(), digest.len()) }, "known text");
        self.answer()
    }

    /// Makes `program` active again as the version `kept` of a solve that was closed.
    pub fn restore(&self, program: &Value, kept: &str) -> Result<Value, String> {
        let program = program.canonical();
        // SAFETY: a live handle and readable bytes.
        let code = unsafe {
            m6h_restore_program(
                self.host,
                program.as_ptr(),
                program.len(),
                RUNTIME.as_ptr(),
                RUNTIME.len(),
                kept.as_ptr(),
                kept.len(),
            )
        };
        if code == M6H_OK { Ok(self.answer()) } else { Err(self.error()) }
    }

    /// The newest run and the last valid result.
    pub fn programs(&self) -> (Value, Value) {
        // SAFETY: a live handle.
        self.ok(unsafe { m6h_program_result(self.host) }, "program result");
        let answer = self.answer();
        (answer.get("run").expect("a run").clone(), answer.get("result").expect("a result").clone())
    }

    /// The ends of the runs of the session `session` after the one with the number `after`, and the open session's number.
    pub fn ends(&self, session: i64, after: i64) -> (i64, Vec<Value>) {
        // SAFETY: a live handle.
        self.ok(unsafe { m6h_program_ends(self.host, session as u64, after as u64) }, "program ends");
        let answer = self.answer();
        let ends = answer.get("ends").and_then(Value::as_array).expect("the ends").to_vec();
        (answer.get("session").and_then(Value::as_i64).expect("the session"), ends)
    }

    /// Pumps the host until the run of the last invocation, or a later one, has ended, and gives the run and the last
    /// result.
    pub fn ran(&self) -> (Value, Value) {
        let deadline = Instant::now() + Duration::from_secs(120);
        loop {
            // SAFETY: a live handle.
            self.ok(unsafe { m6h_pump(self.host) }, "pump");
            let (run, result) = self.programs();
            let newest = run.get("job").and_then(Value::as_i64).is_some_and(|job| job as u64 >= self.job.get());
            if newest && field(&run, "status") != "running" {
                return (run, result);
            }
            assert!(Instant::now() < deadline, "the run did not end");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    /// Shows the pending preview, waits out the settle interval of a preview that a run prepared (ADR-D01.9) and presses
    /// the commit key; the press.
    pub fn commit(&self) -> u32 {
        self.present();
        std::thread::sleep(Duration::from_millis(300));
        let pressed = self.press(COMMIT_KEY).press;
        self.present();
        pressed
    }

    /// Cancels the session's job `job` ("Stop").
    pub fn cancel(&self, job: u64) -> bool {
        let mut cancelled = u32::MAX;
        // SAFETY: a live handle and a writable flag.
        self.ok(unsafe { m6h_job_cancel(self.host, M6H_JOB_SESSION, job, &mut cancelled) }, "cancel");
        cancelled == 1
    }

    /// The head's digest.
    pub fn digest(&self) -> String {
        // SAFETY: a live handle.
        self.ok(unsafe { m6h_state_digest(self.host) }, "state digest");
        field(&self.answer(), "digest").to_owned()
    }

    /// The pending preview as the command layer has it.
    pub fn preview(&self) -> Value {
        // SAFETY: a live handle.
        self.ok(unsafe { m6h_preview_state(self.host) }, "preview state");
        self.answer()
    }

    /// Pumps until the host's worker has computed the preview of a word that is too long for the call of its key.
    pub fn computed(&self) {
        while self.preview().get("computing") != Some(&Value::Null) {
            std::thread::yield_now();
            // SAFETY: a live handle.
            self.ok(unsafe { m6h_pump(self.host) }, "pump");
        }
    }

    /// Opens the folder `folder` to the documents, and the script `name` in it.
    pub fn open_script(&self, folder: &str, name: &str) {
        let file = format!("{}/{name}", self.grant(folder));
        let (receipt, _) = self.invoke_with("file.document.open", &format!(r#"{{"file":"{file}"}}"#));
        let deadline = Instant::now() + Duration::from_secs(120);
        while field(&self.receipt(), "command") != field(&receipt, "command") {
            assert!(Instant::now() < deadline, "the script does not open");
            std::thread::sleep(Duration::from_millis(2));
            // SAFETY: a live handle.
            self.ok(unsafe { m6h_pump(self.host) }, "pump");
        }
        assert_eq!(self.receipt().get("code"), Some(&Value::Null), "{}", self.receipt().canonical());
    }

    /// Opens a file with `source`, as somebody sent it, for the test `name`.
    pub fn receives(&self, name: &str, source: &str) {
        let folder = fresh(&format!("{name}-received"));
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(Path::new(&folder).join("sent.6cs"), source).unwrap();
        self.open_script(&folder, "sent.6cs");
    }

    /// Sends a row of the documents and expects it to complete; the document that the row's answer names.
    pub fn document_row(&self, row: &str, args: &Value) -> Value {
        let (answer, _) = self.document_sent(row, args);
        assert_eq!(status(&answer), "completed", "{row}: {}", answer.canonical());
        answer.get("document").expect("the document").clone()
    }

    /// Sends a row of the documents as the window does, with what it shows of the document that `args` names, or of all
    /// that are unsaved; its answer and its job.
    pub fn document_sent(&self, row: &str, args: &Value) -> (Value, u64) {
        let marks = |document: &Value, keys: &[&str]| {
            Value::Object(keys.iter().map(|&key| (key.to_owned(), document.get(key).unwrap().clone())).collect())
        };
        // SAFETY: a live handle.
        self.ok(unsafe { m6h_documents(self.host) }, "documents");
        let open = self.answer();
        let all = open.get("documents").and_then(Value::as_array).expect("the documents");
        let shown = match args.get("document") {
            Some(id) => {
                let document =
                    all.iter().find(|document| document.get("document") == Some(id)).expect("an open document");
                ("document", marks(document, &["document", "number", "edit", "sha256", "file"]))
            }
            None => {
                let unsaved = all.iter().filter(|document| document.get("dirty") == Some(&Value::Bool(true)));
                ("unsaved", Value::Array(unsaved.map(|one| marks(one, &["document", "number", "edit"])).collect()))
            }
        };
        let expect = json::object([("opening", open.get("opening").unwrap().clone()), shown]).canonical();
        let (args, mut job) = (args.canonical(), 0);
        // SAFETY: a live handle, readable bytes and a writable ID.
        let code = unsafe {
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
        };
        self.ok(code, row);
        (self.answer(), job)
    }

    /// Closes the session and gives its control record.
    pub fn close(&self) -> Value {
        let mut pass = u32::MAX;
        // SAFETY: a live handle and a writable flag.
        self.ok(unsafe { m6h_close_session(self.host, 0, &mut pass) }, "close");
        // SAFETY: a live handle; the buffer holds `capacity` bytes.
        parse(&read(|buffer, capacity, size| unsafe { m6h_check(self.host, buffer, capacity, size) }))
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
pub struct Editor(pub *mut ShellEditor);

impl Editor {
    pub fn new() -> Editor {
        let mut handle = ptr::null_mut();
        // SAFETY: a writable handle.
        assert_eq!(unsafe { m6e_create(M6E_UNITS_UTF8, &mut handle) }, M6E_OK);
        assert!(!handle.is_null());
        Editor(handle)
    }

    pub fn error(&self) -> String {
        // SAFETY: a live handle; the buffer holds `capacity` bytes.
        read(|buffer, capacity, size| unsafe { m6e_last_error(self.0, buffer, capacity, size) })
    }

    pub fn answer(&self) -> Value {
        // SAFETY: a live handle; the buffer holds `capacity` bytes.
        parse(&read(|buffer, capacity, size| unsafe { m6e_answer(self.0, buffer, capacity, size) }))
    }

    pub fn ok(&self, code: i32, what: &str) -> Value {
        assert_eq!(code, M6E_OK, "{what}: {}", self.error());
        self.answer()
    }

    pub fn set_text(&self, text: &str) -> Value {
        // SAFETY: a live handle and readable bytes.
        self.ok(unsafe { m6e_set_text(self.0, text.as_ptr(), text.len()) }, "set text")
    }

    pub fn edit(&self, start: usize, end: usize, text: &str) -> Value {
        // SAFETY: a live handle and readable bytes.
        self.ok(unsafe { m6e_edit(self.0, start as u64, end as u64, text.as_ptr(), text.len()) }, "edit")
    }

    pub fn diagnose(&self) -> Value {
        // SAFETY: a live handle.
        self.ok(unsafe { m6e_diagnose(self.0) }, "diagnose")
    }

    pub fn complete(&self, position: usize) -> Value {
        // SAFETY: a live handle.
        self.ok(unsafe { m6e_complete(self.0, position as u64) }, "complete")
    }

    pub fn set_author(&self, author: &str) -> i32 {
        self.set_fork(author, "")
    }

    /// Sets the document's author class with the lineage `lineage`, a JSON array or nothing.
    pub fn set_fork(&self, author: &str, lineage: &str) -> i32 {
        // SAFETY: a live handle and readable bytes.
        unsafe { m6e_set_author(self.0, author.as_ptr(), author.len(), lineage.as_ptr(), lineage.len()) }
    }

    pub fn check(&self) -> (i32, String) {
        // SAFETY: a live handle.
        let code = unsafe { m6e_check(self.0) };
        (code, if code == M6E_OK { self.answer().canonical() } else { self.error() })
    }

    pub fn activate(&self, module: &str, expected: Option<[u8; 32]>, candidate: [u8; 32], reference: [u8; 32]) -> i32 {
        let expected = expected.as_ref().map_or(ptr::null(), |d| d.as_ptr());
        // SAFETY: a live handle, readable bytes and 32-byte digests.
        unsafe { m6e_activate(self.0, module.as_ptr(), module.len(), expected, candidate.as_ptr(), reference.as_ptr()) }
    }

    /// Writes, checks and activates `source`: the document's digest and the active program.
    pub fn program(&self, source: &str) -> (String, Value) {
        let document = field(&self.set_text(source), "digest").to_owned();
        let (code, checked) = self.check();
        assert_eq!(code, M6E_OK, "{checked}");
        let checked = parse(&checked);
        let expected = checked.get("active").and_then(Value::as_str).map(unhex);
        let (candidate, reference) = (unhex(field(&checked, "candidate")), unhex(field(&checked, "reference")));
        let code = self.activate(field(&checked, "module"), expected, candidate, reference);
        let activation = self.ok(code, "activate");
        (document, activation.get("program").expect("the active program").clone())
    }
}

impl Drop for Editor {
    fn drop(&mut self) {
        // SAFETY: the handle is not used again.
        unsafe { m6e_destroy(self.0) }
    }
}
