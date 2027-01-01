//! One host without a window: the shell's C interface over the fake render core, and one solve in a folder of its own.
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::ptr;
use std::time::{Duration, Instant};

use c600_kernel::json::{self, Value};
use c600_render::FakeCore;
use c600_shell_host::filters::m6h_filters;
use c600_shell_host::lifecycle::m6h_lifecycle;
use c600_shell_host::overlay::m6h_overlay_open;
use c600_shell_host::preview::{m6h_preview_bind, m6h_preview_state};
use c600_shell_host::programs::{m6h_program_result, m6h_program_text, m6h_set_program};
use c600_shell_host::readings::m6h_solve_read;
use c600_shell_host::results::{m6h_job_result, m6h_jobs, m6h_receipts};
use c600_shell_host::services::{m6h_documents, m6h_invoke_on, m6h_open_folder, needs, Needs};
use c600_shell_host::*;

use crate::common::{functions, previews, support::SIZE, Shim};
use crate::research::is_research;

const CAMERA: [f32; 16] = [0., 1., 0., 0., -1., 0., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1.];

pub fn checkout() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..").canonicalize().expect("the checkout")
}

pub fn text(words: &str) -> Value {
    Value::String(words.to_owned())
}

pub fn path(at: &Path) -> Value {
    text(at.to_str().expect("a path in UTF-8"))
}

pub fn menu() -> PathBuf {
    checkout().join("research/jumbling/fixtures/wj-I_a.json")
}

/// The member of `value` at `keys`, which `/` parts: a name of an object or a place in a list.
pub fn find<'a>(value: &'a Value, keys: &str) -> Option<&'a Value> {
    keys.split('/').try_fold(value, |value, key| match value {
        Value::Array(list) => list.get(key.parse::<usize>().ok()?),
        value => value.get(key),
    })
}

/// [`find`], or null.
pub fn at(value: &Value, keys: &str) -> Value {
    find(value, keys).cloned().unwrap_or(Value::Null)
}

/// The text at `keys`, or an empty one.
pub fn word(value: &Value, keys: &str) -> String {
    find(value, keys).and_then(Value::as_str).unwrap_or_default().to_owned()
}

fn read(call: impl Fn(*mut u8, u32, &mut u32) -> i32) -> String {
    let mut size = 0;
    call(ptr::null_mut(), 0, &mut size);
    let mut bytes = vec![0; size as usize];
    assert_eq!(call(bytes.as_mut_ptr(), size, &mut size), M6H_OK, "a text of the host");
    bytes.pop();
    String::from_utf8(bytes).expect("UTF-8")
}

/// Why a call of the host's gave no answer: its code and its words.
#[derive(Clone, Debug)]
pub struct Broken(pub i32, pub String);

/// A handle of the host's. The solve in it changes from entry to entry; [`Stand::resume`] opens one.
pub struct Stand {
    pub host: *mut ShellHost,
    pub shim: *mut Shim,
    /// The folder of the entry that has this handle now.
    pub folder: RefCell<Option<PathBuf>>,
}

impl Drop for Stand {
    fn drop(&mut self) {
        // SAFETY: both were made in `new`, and nothing else has them.
        unsafe {
            m6h_destroy(self.host);
            drop(Box::from_raw(self.shim));
        }
    }
}

impl Stand {
    pub fn new() -> Stand {
        let shim = Box::into_raw(Box::new(Shim { fake: FakeCore::on_surface(SIZE), pad: 0 }));
        let assets = checkout().join("assets").to_str().expect("a path in UTF-8").to_owned();
        let mut table = functions();
        table.frame_submit_panes = previews::submit_panes;
        let mut host = ptr::null_mut();
        // SAFETY: the table is the shim's, the context a live shim, and the path's bytes are readable.
        let code = unsafe { m6h_create(&table, shim.cast(), assets.as_ptr(), assets.len(), &mut host) };
        assert_eq!(code, M6H_OK, "the host opens");
        let stand = Stand { host, shim, folder: RefCell::new(None) };
        // SAFETY: a live handle and 16 readable floats.
        unsafe {
            stand.must(m6h_set_viewport(host, SIZE.0, SIZE.1));
            stand.must(m6h_set_camera(host, CAMERA.as_ptr()));
            stand.must(m6h_preview_bind(host, Some(previews::poses), Some(previews::transform)));
        }
        stand
    }

    pub fn error(&self) -> String {
        // SAFETY: a live handle; `read` gives the buffer its size.
        read(|buffer, size, out| unsafe { m6h_last_error(self.host, buffer, size, out) })
    }

    pub fn answer(&self) -> Value {
        // SAFETY: a live handle; `read` gives the buffer its size.
        let text = read(|buffer, size, out| unsafe { m6h_answer(self.host, buffer, size, out) });
        json::parse(text.as_bytes()).expect("the answer is JSON")
    }

    pub fn ok(&self, code: i32) -> Result<(), Broken> {
        if code == M6H_OK {
            Ok(())
        } else {
            Err(Broken(code, self.error()))
        }
    }

    /// A call that the player itself needs, not the entry.
    pub fn must(&self, code: i32) {
        self.ok(code).unwrap_or_else(|Broken(code, why)| panic!("the player's own call answered {code}: {why}"));
    }

    pub fn pump(&self) {
        // SAFETY: a live handle.
        self.must(unsafe { m6h_pump(self.host) });
    }

    /// Adopts the pending head, then ends the fake device's uploads and installs what is ready.
    pub fn settle(&self) {
        for _ in 0..2 {
            // SAFETY: the host uses the shim only inside its calls, never at the same time as the player.
            unsafe { (*self.shim).fake.complete() };
            self.pump();
        }
    }

    pub fn lifecycle(&self, request: &Value) -> Result<Value, Broken> {
        let request = request.canonical();
        // SAFETY: a live handle and readable bytes.
        self.ok(unsafe { m6h_lifecycle(self.host, request.as_ptr(), request.len()) })?;
        Ok(self.answer())
    }

    /// The files of the entry by their places in its folder, with the digest of what each holds. The solve's own folder is
    /// the program's store, which no row names.
    pub fn files(&self) -> BTreeMap<String, String> {
        fn walk(root: &Path, at: &Path, found: &mut BTreeMap<String, String>) {
            for file in std::fs::read_dir(at).into_iter().flatten().flatten().map(|file| file.path()) {
                let name = file.strip_prefix(root).expect("inside").to_string_lossy().replace('\\', "/");
                if file.is_dir() && name != "solve" {
                    walk(root, &file, found);
                } else if let Ok(bytes) = std::fs::read(&file) {
                    found.insert(name, c600_digest::sha256_hex(&bytes));
                }
            }
        }
        let mut found = BTreeMap::new();
        if let Some(root) = &*self.folder.borrow() {
            walk(root, root, &mut found);
        }
        found
    }

    /// What the open solve holds: its revision, its three histories, the protection and the inventory.
    pub fn status(&self) -> Value {
        self.lifecycle(&json::object([])).unwrap_or(Value::Null)
    }

    pub fn row(&self, row: &str, args: Value) -> Result<Value, Broken> {
        self.lifecycle(&json::object([("row", text(row)), ("args", args)]))
    }

    pub fn create(&self, folder: &Path, jumble: bool) -> Value {
        let mut args = vec![("session", path(folder)), ("menu", path(&menu())), ("confirm", Value::Bool(true))];
        if jumble {
            args.push(("puzzle", text("jumble-on")));
        }
        let args = Value::Object(args.into_iter().map(|(name, value)| (name.to_owned(), value)).collect());
        let made = self.row("session.new", args).unwrap_or_else(|why| panic!("a new solve: {why:?}"));
        self.settle();
        made
    }

    pub fn resume(&self, folder: &Path) -> Result<Value, Broken> {
        let args = json::object([("session", path(folder)), ("menu", path(&menu()))]);
        let opened = self.row("session.resume", args)?;
        self.settle();
        Ok(opened)
    }

    pub fn close(&self) -> Result<u32, Broken> {
        let mut pass = 0;
        // SAFETY: a live handle and a writable number.
        self.ok(unsafe { m6h_close_session(self.host, 0, &mut pass) })?;
        Ok(pass)
    }

    /// Opens the folder that the entry's documents and files lie in: their names begin with its name.
    pub fn open_folder(&self, folder: &Path) -> Result<(), Broken> {
        let folder = folder.to_str().expect("a path in UTF-8");
        // SAFETY: a live handle and readable bytes.
        self.ok(unsafe { m6h_open_folder(self.host, folder.as_ptr(), folder.len()) })
    }

    /// Starts the program in safe mode, with the settings that a usual start would load in `folder`.
    pub fn safe_mode(&self, folder: &Path, settings: &str) -> Result<(), Broken> {
        std::fs::create_dir_all(folder).expect("the settings' folder");
        std::fs::write(folder.join("overlay.json"), settings).expect("the settings");
        let folder = folder.to_str().expect("a path in UTF-8");
        // SAFETY: a live handle and readable bytes.
        self.ok(unsafe { m6h_overlay_open(self.host, folder.as_ptr(), folder.len(), 1) })
    }

    /// Starts a program of the solver's own, which runs until something stops it: its worker is this player, which took the job
    /// and does nothing with it.
    pub fn program(&self) -> Result<(), String> {
        let told = |what: &'static str| move |Broken(code, why): Broken| format!("{what}: {code}, {why}");
        self.list("m", "go", "Go").map_err(told("the program's row"))?;
        self.send("tool.m.go", &json::object([])).map_err(told("the program"))?;
        let mut job = 0;
        // SAFETY: a live handle and a writable job.
        self.must(unsafe { m6h_take_job(self.host, &mut job) });
        if job == 0 {
            Err("the program did not start".to_owned())
        } else {
            Ok(())
        }
    }

    /// Lists the entry `name` of `module` as a row. The handle keeps the row when its solve is closed.
    pub fn list(&self, module: &str, name: &str, label: &str) -> Result<(), Broken> {
        let row = format!("tool.{module}.{name}");
        let palette = self.palette()?;
        let rows = find(&palette, "entries").and_then(Value::as_array).unwrap_or_default();
        if rows.iter().any(|entry| word(entry, "row") == row) {
            return Ok(());
        }
        // SAFETY: a live handle, readable texts and an absent chord.
        self.ok(unsafe {
            m6h_register_row(
                self.host,
                module.as_ptr(),
                module.len(),
                name.as_ptr(),
                name.len(),
                label.as_ptr(),
                label.len(),
                ptr::null(),
                0,
            )
        })
    }

    /// Tells the host of a text that the solver typed, by its digest: what the host says of it and of the open solve.
    pub fn typed(&self, digest: &str) -> Result<Value, Broken> {
        let route = "typed";
        // SAFETY: a live handle, readable texts and an absent lineage.
        self.ok(unsafe {
            let (host, none) = (self.host, ptr::null());
            m6h_program_text(host, digest.as_ptr(), digest.len(), route.as_ptr(), route.len(), none, 0)
        })?;
        Ok(self.answer())
    }

    /// Activates a program, which the host checks again; its runs start the runtime that this checkout builds.
    pub fn activate(&self, program: &Value) -> Result<(), Broken> {
        let (program, runtime) = (program.canonical(), env!("CARGO_BIN_EXE_c600-shell-runtime"));
        // SAFETY: a live handle and readable texts.
        self.ok(unsafe { m6h_set_program(self.host, program.as_ptr(), program.len(), runtime.as_ptr(), runtime.len()) })
    }

    /// The newest run of a program and its result ([`m6h_program_result`]).
    pub fn program_result(&self) -> Result<Value, Broken> {
        self.pump();
        // SAFETY: a live handle.
        self.ok(unsafe { m6h_program_result(self.host) })?;
        Ok(self.answer())
    }

    /// One reading of the open solve ([`m6h_solve_read`]).
    pub fn read(&self, request: &Value) -> Result<Value, Broken> {
        let request = request.canonical();
        // SAFETY: a live handle and readable bytes.
        self.ok(unsafe { m6h_solve_read(self.host, request.as_ptr(), request.len()) })?;
        Ok(self.answer())
    }

    pub fn filters(&self) -> Value {
        // SAFETY: a live handle.
        self.ok(unsafe { m6h_filters(self.host) }).map_or(Value::Null, |()| self.answer())
    }

    /// The palette's entry of every row, by its id.
    pub fn palette(&self) -> Result<Value, Broken> {
        // SAFETY: a live handle.
        self.ok(unsafe { m6h_palette(self.host) })?;
        Ok(self.answer())
    }

    pub fn documents(&self) -> Result<Value, Broken> {
        // SAFETY: a live handle.
        self.ok(unsafe { m6h_documents(self.host) })?;
        Ok(self.answer())
    }

    pub fn jobs(&self) -> Value {
        // SAFETY: a live handle.
        if self.ok(unsafe { m6h_jobs(self.host) }).is_err() {
            return Value::Null;
        }
        self.answer()
    }

    pub fn preview_state(&self) -> Value {
        // SAFETY: a live handle.
        if self.ok(unsafe { m6h_preview_state(self.host) }).is_err() {
            return Value::Null;
        }
        self.answer()
    }

    /// The number of the newest receipt.
    pub fn latest(&self) -> u64 {
        let mut latest = 0;
        // SAFETY: a live handle and a writable number.
        self.must(unsafe { m6h_receipts(self.host, u64::MAX, &mut latest) });
        latest
    }

    pub fn receipts(&self, after: u64) -> Vec<Value> {
        let mut latest = 0;
        // SAFETY: a live handle and a writable number.
        self.must(unsafe { m6h_receipts(self.host, after, &mut latest) });
        self.answer().get("receipts").and_then(Value::as_array).unwrap_or_default().to_vec()
    }

    /// What the caller of a document's row saw of it, as the window says it with the press.
    fn expectation(&self, row: &str, args: &Value) -> Option<String> {
        let need = needs(row).filter(|need| !matches!(need, Needs::Opening))?;
        let view = self.documents().ok()?;
        let docs = find(&view, "documents")?.as_array()?;
        let marks = |document: &Value, names: &[&str]| {
            Value::Object(names.iter().map(|&name| (name.to_owned(), at(document, name))).collect())
        };
        let part = match need {
            Needs::Document => {
                let id = args.get("document")?;
                let mut mark = match docs.iter().find(|document| document.get("document") == Some(id)) {
                    Some(document) => marks(document, &["document", "number", "edit", "sha256", "file"]),
                    None => json::object([
                        ("number", Value::Null),
                        ("edit", Value::Null),
                        ("sha256", Value::Null),
                        ("file", at(&view, "session_file")),
                    ]),
                };
                if let Value::Object(fields) = &mut mark {
                    fields.insert("document".to_owned(), id.clone());
                }
                ("document", mark)
            }
            _ => {
                let unsaved = docs.iter().filter(|document| document.get("dirty") == Some(&Value::Bool(true)));
                ("unsaved", Value::Array(unsaved.map(|d| marks(d, &["document", "number", "edit"])).collect()))
            }
        };
        Some(json::object([("opening", at(&view, "opening")), part]).canonical())
    }

    /// Sends `row` as the window does: the layer's answer to the call and the job that it started, or 0.
    pub fn send(&self, row: &str, args: &Value) -> Result<(Value, u64), Broken> {
        if is_research(row) {
            return self.research_send(row, args);
        }
        let expected = self.expectation(row, args);
        let (args, mut job) = (args.canonical(), 0);
        // SAFETY: a live handle, readable bytes and a writable job.
        self.ok(unsafe {
            match &expected {
                Some(e) => m6h_invoke_on(
                    self.host,
                    e.as_ptr(),
                    e.len(),
                    row.as_ptr(),
                    row.len(),
                    args.as_ptr(),
                    args.len(),
                    &mut job,
                ),
                None => m6h_invoke(self.host, row.as_ptr(), row.len(), args.as_ptr(), args.len(), &mut job),
            }
        })?;
        Ok((self.answer(), job))
    }

    /// The receipt of `command` once it has ended, among those after number `after`; `None` once `limit` has passed.
    pub fn ended(&self, command: &str, after: u64, limit: Duration) -> Option<Value> {
        let end = Instant::now() + limit;
        loop {
            if let Some(receipt) = self.receipts(after).into_iter().find(|r| word(r, "command") == command) {
                return Some(receipt);
            }
            if Instant::now() >= end {
                return None;
            }
            std::thread::sleep(Duration::from_millis(2));
            self.pump();
        }
    }

    /// The last receipt of a row that got `answer`; `after` is the number of the newest receipt before it was sent.
    pub fn end_of(&self, row: &str, answer: &Value, after: u64, limit: Duration) -> Option<Value> {
        if is_research(row) {
            self.research_ended(row, answer)
        } else {
            self.ended(&word(answer, "command"), after, limit)
        }
    }

    /// A row that the player itself needs: its receipt, with the typed result as `value`.
    pub fn done(&self, row: &str, args: Value) -> Result<Value, String> {
        if is_research(row) {
            let sent = self.research_send(row, &args).map_err(|broken| format!("`{row}`: {broken:?}"))?;
            let ended = self.research_ended(row, &sent.0).ok_or_else(|| format!("`{row}` does not end"))?;
            let good = word(&ended, "status") == "completed" && word(&ended, "code").is_empty();
            return if good { Ok(ended) } else { Err(format!("`{row}`: {}", said(&ended))) };
        }
        let after = self.latest();
        let (answer, _) =
            self.send(row, &args).map_err(|Broken(code, why)| format!("`{row}` answered {code}: {why}"))?;
        let command = word(&answer, "command");
        let receipt = self
            .ended(&command, after, Duration::from_secs(60))
            .ok_or_else(|| format!("`{row}` has no receipt: {}", answer.canonical()))?;
        if !["committed", "no_effect"].contains(&word(&receipt, "outcome").as_str()) {
            return Err(format!("`{row}` is {}: {}", word(&receipt, "outcome"), said(&receipt)));
        }
        self.settle();
        let value = self.result(&receipt);
        let Value::Object(mut fields) = receipt else { unreachable!("a receipt is an object") };
        fields.insert("value".to_owned(), at(&value, "value"));
        fields.insert("answer".to_owned(), answer);
        Ok(Value::Object(fields))
    }

    /// The typed result of `receipt`: `{"type", "value", ...}`, or null.
    pub fn result(&self, receipt: &Value) -> Value {
        let (command, digest) = (word(receipt, "command"), word(receipt, "result/digest"));
        if digest.is_empty() {
            return Value::Null;
        }
        // SAFETY: a live handle and readable bytes; an absent text has the length 0.
        let code = unsafe {
            m6h_job_result(self.host, command.as_ptr(), command.len(), ptr::null(), 0, digest.as_ptr(), digest.len())
        };
        if code == M6H_OK {
            self.answer()
        } else {
            Value::Null
        }
    }

    /// One turn by its key, settled.
    pub fn press(&self, chord: &str) -> M6hKey {
        let mut key = M6hKey::default();
        // SAFETY: a live handle, readable bytes and a writable row.
        unsafe {
            self.must(m6h_key_down(self.host, chord.as_ptr(), chord.len(), 0, &mut key));
            self.must(m6h_key_up(self.host, chord.as_ptr(), chord.len()));
        }
        self.settle();
        key
    }

    /// Draws one frame and lets the fake device confirm it.
    pub fn present(&self) {
        self.settle();
        let mut submitted = M6hFrame::default();
        let (mut rows, mut count) = (vec![M6hPresented::default(); 16], 0);
        // SAFETY: a live handle, a live shim, a writable frame and 16 writable rows.
        unsafe {
            self.must(m6h_set_pane(self.host, 0, VIEW.0, 0, 0, SIZE.0, SIZE.1, 0));
            let _ = m6h_set_pane_flags(self.host, 0, 2);
            self.must(m6h_frame(self.host, &mut submitted));
            assert_eq!(submitted.held, 0, "the frame is drawn");
            (*self.shim).fake.complete();
            let last = (*self.shim).fake.submitted.len() as u64;
            assert!((*self.shim).fake.show(last), "the frame is shown");
            self.must(m6h_read_presented(self.host, rows.as_mut_ptr(), rows.len() as u32, &mut count));
        }
    }
}

/// A receipt's code and words, in one line.
pub fn said(receipt: &Value) -> String {
    let (code, message) = (word(receipt, "code"), word(receipt, "message"));
    [code, message].into_iter().filter(|part| !part.is_empty()).collect::<Vec<_>>().join(": ")
}
