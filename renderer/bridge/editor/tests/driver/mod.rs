//! What the flow tests share: the editor library and the host library through their C interfaces, as the shell's panel
//! drives them, over the bridge's C shim and the fake core. A session opens with a stand-in for the provenance reader
//! that the services install (K2 P3): policy table version 1 over the blocks that the runs and the session keep.

#![allow(dead_code)]

#[path = "../../../tests/common/mod.rs"]
mod common;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::ptr;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use c600_command::{Error, Provenance};
use c600_kernel::json::{self, Value};
use c600_kernel::Kernel;
use c600_module::HostPolicy;
use c600_render::FakeCore;
use c600_run::boundary::{admit_preview_under, Store};
use c600_run::provenance;
use c600_shell_editor::*;
use c600_shell_host::preload::load_exact;
use c600_shell_host::programs::*;
use c600_shell_host::results::*;
use c600_shell_host::turns::{Opening, Puzzle, Turns};
use c600_shell_host::*;
use common::support::SIZE;
use common::{functions, Shim};

const CAMERA: [f32; 16] = [0.0, 1.0, 0.0, 0.0, -1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0];

pub const PREVIEW_KEY: &str = "Ctrl+Enter";
pub const COMMIT_KEY: &str = "Ctrl+Shift+Enter";
pub const UNDO_KEY: &str = "Ctrl+KeyZ";
/// The runtime's child, which the host starts for a run.
pub const RUNTIME: &str = env!("CARGO_BIN_EXE_c600-shell-editor-runtime");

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

/// The stand-in for the installed reader: it reads a block, and admits it under version 1 over what it was given to keep
/// and what the session keeps, as the reader of the services does.
#[derive(Clone, Default)]
pub struct Tools(Arc<Mutex<Store>>);

impl Tools {
    fn kept(&self) -> MutexGuard<'_, Store> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn admit_over(&self, block: &[u8], store: &Store) -> Result<(), Error> {
        admit_preview_under(block, store, &c600_tools::tool::pins(), &HostPolicy::v1().boundary())
            .map_err(|refusal| Error::new(refusal.code, refusal.detail))
    }
}

impl Keeper for Tools {
    fn keep_run(&self, store: &Store) {
        let mut kept = self.kept();
        kept.blocks.extend(store.blocks.clone());
        kept.picks.extend(store.picks.clone());
    }
}

impl Provenance for Tools {
    fn check(&self, block: &[u8]) -> Result<(), Error> {
        provenance::read(block).map(|_| ()).map_err(|code| Error::new(code, "the block does not read (PS1.16)"))
    }

    fn admit(&self, block: &[u8]) -> Result<(), Error> {
        self.admit_over(block, &self.kept())
    }

    fn parts(&self, block: &[u8]) -> Vec<String> {
        let kept = self.kept();
        let digests = provenance::read(block).map(|block| provenance::field::parts(&block)).unwrap_or_default();
        let part = |digest: &[u8; 32]| kept.blocks.get(digest).and_then(|part| String::from_utf8(part.clone()).ok());
        digests.iter().filter_map(part).collect()
    }

    fn admit_kept(&self, block: &[u8], kept: &BTreeMap<String, String>) -> Result<(), Error> {
        let mut store = self.kept().clone();
        for text in kept.values() {
            store.keep(text.as_bytes());
        }
        self.admit_over(block, &store)
    }
}

/// The host on the fake core with a session open.
pub struct Host {
    shim: *mut Shim,
    pub host: *mut ShellHost,
}

impl Host {
    pub fn open(name: &str) -> Host {
        Host::open_puzzle(name, Puzzle::JumbleOff)
    }

    pub fn open_puzzle(name: &str, puzzle: Puzzle) -> Host {
        let shim = Box::into_raw(Box::new(Shim { fake: FakeCore::on_surface(SIZE), pad: 0 }));
        let assets = path_text(checkout().join("assets"));
        let mut host = ptr::null_mut();
        // SAFETY: the table is the shim's, the context a live shim, the path's bytes are readable.
        let code = unsafe { m6h_create(&functions(), shim.cast(), assets.as_ptr(), assets.len(), &mut host) };
        assert_eq!(code, M6H_OK);
        let run = Host { shim, host };
        run.fake().complete();
        // SAFETY: a live handle and a readable matrix.
        unsafe {
            assert_eq!(m6h_pump(host), M6H_OK);
            assert_eq!(m6h_set_viewport(host, SIZE.0, SIZE.1), M6H_OK);
            assert_eq!(m6h_set_camera(host, CAMERA.as_ptr()), M6H_OK);
        }
        run.switch(name, puzzle);
        run
    }

    /// Opens a new session, with the stand-in for the reader, in place of an open one.
    pub fn switch(&self, name: &str, puzzle: Puzzle) {
        let (folder, assets) = (fresh(name), checkout().join("assets"));
        let opening = Opening {
            kernel: Arc::new(Kernel::load(&assets).expect("the model")),
            exact: Box::new(|| load_exact(&assets)),
            folder: Path::new(&folder),
            menu_file: &checkout().join("research/jumbling/fixtures/wj-I_a.json"),
            overlay: None,
            disk: None,
        };
        let mut turns = Turns::create(opening, puzzle).expect("the new session");
        turns.set_tool_reader(&Tools::default()).expect("the reader");
        // SAFETY: a live handle, used on this thread only and between calls.
        let host = unsafe { &mut *self.host };
        let _ = host.retire_session();
        host.start_session(turns, Path::new(&folder)).expect("the session starts");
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
    /// command layer.
    pub fn present(&self) -> Vec<M6hPresented> {
        let mut submitted = M6hFrame::default();
        // SAFETY: a live handle and a writable row.
        self.ok(unsafe { m6h_frame(self.host, &mut submitted) }, "frame");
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
        let mut job = u64::MAX;
        // SAFETY: a live handle, readable bytes, no arguments and a writable ID.
        self.ok(unsafe { m6h_invoke(self.host, row.as_ptr(), row.len(), ptr::null(), 0, &mut job) }, row);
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
        let program = program.canonical();
        // SAFETY: a live handle and readable bytes.
        unsafe { m6h_set_program(self.host, program.as_ptr(), program.len(), RUNTIME.as_ptr(), RUNTIME.len()) }
    }

    /// Tells the session the editor's document.
    pub fn text(&self, digest: &str) {
        // SAFETY: a live handle and readable bytes.
        self.ok(unsafe { m6h_program_text(self.host, digest.as_ptr(), digest.len()) }, "text");
    }

    /// The newest run and the last valid result.
    pub fn programs(&self) -> (Value, Value) {
        // SAFETY: a live handle.
        self.ok(unsafe { m6h_program_result(self.host) }, "program result");
        let answer = self.answer();
        (answer.get("run").expect("a run").clone(), answer.get("result").expect("a result").clone())
    }

    /// Pumps the host until the run in progress has ended, and gives the longest pump, the run and the last result.
    pub fn ran(&self) -> (Duration, Value, Value) {
        let (deadline, mut longest) = (Instant::now() + Duration::from_secs(120), Duration::ZERO);
        loop {
            let start = Instant::now();
            // SAFETY: a live handle.
            self.ok(unsafe { m6h_pump(self.host) }, "pump");
            longest = longest.max(start.elapsed());
            let (run, result) = self.programs();
            if run != Value::Null && field(&run, "status") != "running" {
                return (longest, run, result);
            }
            assert!(Instant::now() < deadline, "the run did not end");
            std::thread::sleep(Duration::from_millis(5));
        }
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
        // SAFETY: a live handle and readable bytes.
        unsafe { m6e_set_author(self.0, author.as_ptr(), author.len()) }
    }

    pub fn check(&self, entry: &str) -> (i32, String) {
        // SAFETY: a live handle and readable bytes.
        let code = unsafe { m6e_check(self.0, entry.as_ptr(), entry.len()) };
        (code, if code == M6E_OK { self.answer().canonical() } else { self.error() })
    }

    pub fn activate(&self, module: &str, expected: Option<[u8; 32]>, candidate: [u8; 32], reference: [u8; 32]) -> i32 {
        let expected = expected.as_ref().map_or(ptr::null(), |d| d.as_ptr());
        // SAFETY: a live handle, readable bytes and 32-byte digests.
        unsafe { m6e_activate(self.0, module.as_ptr(), module.len(), expected, candidate.as_ptr(), reference.as_ptr()) }
    }

    /// Writes, checks and activates `source` with its entry `entry`: the document's digest and the active program.
    pub fn program(&self, source: &str, entry: &str) -> (String, Value) {
        let document = field(&self.set_text(source), "digest").to_owned();
        let (code, checked) = self.check(entry);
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
