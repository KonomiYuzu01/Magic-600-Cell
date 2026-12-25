//! K2's wiring package P3 through the host's C interface, over the bridge's C shim and the fake core: the session's
//! services on creating and on reopening a session, a service that does not open, an unreadable checkpoint and a
//! cancelled document job. Every picture is the fake core's: no GPU run and no input evidence.

#[path = "../../tests/common/mod.rs"]
mod common;

use std::path::{Path, PathBuf};
use std::ptr;
use std::sync::Arc;
use std::time::{Duration, Instant};

use c600_kernel::json::{self, Value};
use c600_render::FakeCore;
use c600_shell_host::preload::load_exact;
use c600_shell_host::results::*;
use c600_shell_host::services::*;
use c600_shell_host::turns::{Opening, Turns};
use c600_shell_host::*;
use c600_tools::tool::{named_word_block, MODULE};
use common::support::SIZE;
use common::{functions, Shim};

const CAMERA: [f32; 16] = [0.0, 1.0, 0.0, 0.0, -1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0];

fn checkout() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..")
}

fn path(path: PathBuf) -> String {
    path.to_str().expect("a UTF-8 path").to_owned()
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

fn word(value: &Value, at: &str) -> String {
    field(value, at).as_str().unwrap_or_else(|| panic!("`{at}` is no text in {}", value.canonical())).to_owned()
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

/// A host with a session of its own, and a folder of documents beside it.
struct Run {
    shim: *mut Shim,
    host: *mut ShellHost,
    /// The session's folder and the documents' folder, both in `root`, under the build's own temporary folder.
    session: PathBuf,
    docs: PathBuf,
    root: PathBuf,
}

impl Run {
    fn open(name: &str) -> Run {
        let root = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("p3-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let (session, docs) = (root.join("session"), root.join("docs"));
        std::fs::create_dir_all(&docs).expect("the documents' folder");
        let shim = Box::into_raw(Box::new(Shim { fake: FakeCore::on_surface(SIZE), pad: 0 }));
        let assets = path(checkout().join("assets"));
        let mut host = ptr::null_mut();
        // SAFETY: the table is the shim's, the context a live shim, and the path's bytes are readable.
        let code = unsafe { m6h_create(&functions(), shim.cast(), assets.as_ptr(), assets.len(), &mut host) };
        assert_eq!(code, M6H_OK);
        let run = Run { shim, host, session, docs, root };
        let (menu, folder) = (menu(), path(run.session.clone()));
        // SAFETY: a live handle, readable bytes and 16 readable floats.
        unsafe {
            run.ok(m6h_set_viewport(host, SIZE.0, SIZE.1));
            run.ok(m6h_set_camera(host, CAMERA.as_ptr()));
            run.ok(m6h_open_session(
                host,
                M6H_PUZZLE_JUMBLE_OFF,
                folder.as_ptr(),
                folder.len(),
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

    /// Closes the session, runs `between` while it is closed, and opens it again from its journal.
    fn reopen(&self, between: impl FnOnce()) {
        // SAFETY: a live handle, used on this thread only and between calls.
        let host = unsafe { &mut *self.host };
        host.retire_session().expect("the session ends");
        between();
        let (assets, menu) = (checkout().join("assets"), menu());
        let opening = Opening {
            kernel: Arc::new(c600_kernel::Kernel::load(&assets).expect("the model")),
            exact: Box::new(|| load_exact(&assets)),
            folder: &self.session,
            menu_file: Path::new(&menu),
            overlay: None,
            disk: None,
        };
        let turns = Turns::resume(opening).expect("the session opens again");
        host.start_session(turns, &self.session).expect("the session is the handle's");
        self.settle();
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

    /// Adopts the pending head, then ends the fake device's uploads and installs what is ready.
    fn settle(&self) {
        for _ in 0..2 {
            // SAFETY: the host uses the shim only inside its calls, never at the same time as the test.
            unsafe { (*self.shim).fake.complete() };
            self.pump();
        }
    }

    fn pump(&self) {
        // SAFETY: a live handle.
        self.ok(unsafe { m6h_pump(self.host) });
    }

    /// One committed twist.
    fn press(&self) {
        let (chord, mut key) = ("KeyJ", M6hKey::default());
        // SAFETY: a live handle, readable bytes and a writable row.
        unsafe {
            self.ok(m6h_key_down(self.host, chord.as_ptr(), chord.len(), 0, &mut key));
            self.ok(m6h_key_up(self.host, chord.as_ptr(), chord.len()));
        }
        assert_eq!(key.press, M6H_PRESS_COMMITTED);
        self.settle();
    }

    fn receipts(&self) -> Vec<Value> {
        let mut latest = 0;
        // SAFETY: a live handle and a writable number.
        self.ok(unsafe { m6h_receipts(self.host, 0, &mut latest) });
        field(&self.answer(), "receipts").as_array().expect("a list").to_vec()
    }

    /// Sends `row`: its command and the job it started, or 0.
    fn send(&self, row: &str, args: Value) -> (String, u64) {
        let args = args.canonical();
        let mut job = 0;
        // SAFETY: a live handle, readable bytes and a writable job.
        self.ok(unsafe { m6h_invoke(self.host, row.as_ptr(), row.len(), args.as_ptr(), args.len(), &mut job) });
        (word(&self.answer(), "command"), job)
    }

    /// The receipt of `command` once it has ended.
    fn ended(&self, command: &str) -> Value {
        let end = Instant::now() + Duration::from_secs(120);
        loop {
            let mut receipts = self.receipts().into_iter();
            if let Some(receipt) = receipts.find(|receipt| field(receipt, "command") == string(command)) {
                return receipt;
            }
            assert!(Instant::now() < end, "`{command}` does not end");
            std::thread::sleep(Duration::from_millis(2));
            self.pump();
        }
    }

    /// Sends `row` and waits for its receipt.
    fn invoke(&self, row: &str, args: Value) -> Value {
        self.ended(&self.send(row, args).0)
    }

    /// [`Run::invoke`] of a row that must take effect or answer.
    fn done(&self, row: &str, args: Value) -> Value {
        let receipt = self.invoke(row, args);
        let outcome = word(&receipt, "outcome");
        assert!(["committed", "no_effect"].contains(&outcome.as_str()), "{}", receipt.canonical());
        assert_eq!(field(&receipt, "code"), Value::Null, "{}", receipt.canonical());
        receipt
    }

    /// The code and the words `row` is refused with.
    fn refused(&self, row: &str, args: Value) -> (String, String) {
        let receipt = self.invoke(row, args);
        assert_eq!(field(&receipt, "outcome"), string("refused"), "{}", receipt.canonical());
        (word(&receipt, "code"), word(&receipt, "message"))
    }

    /// The value a completed job of `receipt` gave.
    fn result(&self, receipt: &Value) -> Value {
        let (command, digest) = (word(receipt, "command"), word(receipt, "result/digest"));
        // SAFETY: a live handle and readable bytes.
        self.ok(unsafe {
            m6h_job_result(self.host, command.as_ptr(), command.len(), ptr::null(), 0, digest.as_ptr(), digest.len())
        });
        field(&self.answer(), "value")
    }

    /// The names of the services that are absent, each with its reason's code.
    fn absent(&self) -> Vec<(String, String)> {
        // SAFETY: a live handle.
        self.ok(unsafe { m6h_services(self.host) });
        let answer = self.answer();
        assert_eq!(field(&answer, "version"), int(SERVICES_VERSION));
        let services = field(&answer, "services").as_object().expect("an object").clone();
        assert_eq!(
            services.keys().map(String::as_str).collect::<Vec<_>>(),
            ["documents", "modules", "provenance", "recording", "views"]
        );
        let absent = services.into_iter().filter(|(_, why)| *why != Value::Null);
        absent.map(|(name, why)| (name, word(&why, "code"))).collect()
    }

    fn open_folder(&self, folder: &str) -> i32 {
        // SAFETY: a live handle and readable bytes.
        unsafe { m6h_open_folder(self.host, folder.as_ptr(), folder.len()) }
    }

    /// Opens the documents' folder and answers its name.
    fn docs(&self) -> String {
        self.ok(self.open_folder(&path(self.docs.clone())));
        word(&self.answer(), "folder")
    }

    fn documents(&self) -> Value {
        // SAFETY: a live handle.
        self.ok(unsafe { m6h_documents(self.host) });
        self.answer()
    }

    fn document(&self, id: &str) -> Value {
        // SAFETY: a live handle and readable bytes.
        self.ok(unsafe { m6h_document(self.host, id.as_ptr(), id.len()) });
        self.answer()
    }

    fn edit(&self, id: &str, contents: &str) {
        // SAFETY: a live handle and readable bytes.
        self.ok(unsafe { m6h_edit_document(self.host, id.as_ptr(), id.len(), contents.as_ptr(), contents.len()) });
    }

    fn activate(&self, module: &str, digest: &str) -> i32 {
        // SAFETY: a live handle and readable bytes.
        unsafe { m6h_active_module(self.host, module.as_ptr(), module.len(), digest.as_ptr(), digest.len()) }
    }

    /// The open views: their names, and whether each is drawn.
    fn views(&self) -> Vec<(String, bool)> {
        // SAFETY: a live handle.
        self.ok(unsafe { m6h_views(self.host) });
        let views = field(&self.answer(), "views");
        let row = |view: &Value| (word(view, "view"), field(view, "drawn") == Value::Bool(true));
        views.as_array().expect("a list").iter().map(row).collect()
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

    /// Takes the next program job and reports `value` for it.
    fn work(&self, value: &str) {
        let mut job = 0;
        // SAFETY: a live handle, readable bytes and a writable job.
        unsafe {
            self.ok(m6h_take_job(self.host, &mut job));
            assert_ne!(job, 0, "a program job waits");
            self.ok(m6h_finish_job(self.host, job, value.as_ptr(), value.len(), ptr::null(), 0, ptr::null(), 0));
        }
    }

    /// The mechanical digest of the head.
    fn state(&self) -> Value {
        field(self.receipts().last().expect("a receipt"), "after/digest")
    }
}

impl Drop for Run {
    fn drop(&mut self) {
        // SAFETY: the handle is not used again; the shim outlives it.
        unsafe {
            m6h_destroy(self.host);
            drop(Box::from_raw(self.shim));
        }
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

fn args<const N: usize>(fields: [(&'static str, &str); N]) -> Value {
    json::object(fields.map(|(name, value)| (name, string(value))))
}

/// A workspace record of the solver's typed word.
fn typed(record: &str, letters: &[i64]) -> Value {
    json::object([
        ("payload", Value::Array(letters.iter().copied().map(int).collect())),
        ("provenance", Value::String(String::from_utf8(named_word_block()).expect("a block is text"))),
        ("record", string(record)),
    ])
}

fn draft(record: &str) -> Value {
    json::object([("draft", args([("record", record)]))])
}

fn view(name: &str) -> Value {
    json::object([("view", string(name)), ("source", args([("built_in", MODULE)]))])
}

/// A new session has every service, and a reopened one has them again: the recording, the record's value and the saved
/// document are there, and the further view, the open folders and the module versions went with the old session.
#[test]
fn a_new_session_and_a_reopened_one_have_the_same_services() {
    let run = Run::open("kept");
    assert_eq!(run.absent(), []);

    // A document that the editor and the rows share, in the one open folder.
    let folder = run.docs();
    assert_eq!(run.docs(), folder, "a folder has one name");
    run.done("file.document.new", args([("kind", "script")]));
    let listed = run.documents();
    assert_eq!(field(&listed, "folders"), Value::Array(vec![string(&folder)]));
    let id = word(&field(&listed, "documents").as_array().expect("a list")[0], "document");
    let file = format!("{folder}/a.6cs");
    run.edit(&id, "// é\n");
    assert_eq!(field(&run.document(&id), "dirty"), Value::Bool(true));
    run.done("file.document.save_as", args([("document", &id), ("destination", &file)]));
    assert_eq!(std::fs::read(run.docs.join("a.6cs")).expect("the saved file"), "// é\n".as_bytes());
    run.edit(&id, "// two\n");
    assert_eq!(std::fs::read(run.docs.join("a.6cs")).expect("the saved file"), "// é\n".as_bytes());
    run.done("file.document.save", args([("document", &id)]));
    let saved = run.document(&id);
    assert_eq!((field(&saved, "file"), field(&saved, "dirty")), (string(&file), Value::Bool(false)));

    // A recording of a module's row, whose active version its step names, and of a twist.
    run.tool();
    assert_eq!(run.activate("m", "ABC"), M6H_E_INVALID_ARGUMENT);
    run.ok(run.activate("m", &"a1".repeat(32)));
    run.done("recording.start", args([("name", "r")]));
    let (command, _) = run.send("tool.m.go", json::object([]));
    run.work("1");
    run.ended(&command);
    run.press();
    run.done("recording.stop", args([("recording", "r")]));

    // A record's value, which the provenance reader admits to a preview.
    run.done("workspace.set", typed("own", &[1, 2]));
    run.done("operation.preview", draft("own"));

    // A further view.
    run.done("view.open", view("chart"));
    let two = [("global".to_owned(), true), ("local".to_owned(), false)];
    assert_eq!(run.views(), [two.as_slice(), &[("chart".to_owned(), false)]].concat());
    run.done("view.close", args([("view", "chart")]));
    assert_eq!(run.views(), two);
    run.done("view.open", view("chart"));

    let state = run.state();
    run.reopen(|| ());
    assert_eq!((run.absent(), run.state()), (vec![], state), "the same services at the same state");
    assert_eq!(run.views(), two, "the further view was retired with its session");
    run.done("view.open", view("chart"));
    run.done("operation.preview", draft("own"));

    let (code, _) = run.refused("file.document.open", args([("file", &file)]));
    assert_eq!(code, "LG3:capability.not_granted", "the folder is not open in this session yet");
    assert_eq!(run.docs(), folder);
    run.done("file.document.open", args([("file", &file)]));
    assert_eq!(field(&run.document(&file), "contents"), string("// two\n"));

    // The recording was kept, and it plays with the version of the module that its step names, not with another.
    run.tool();
    run.ok(run.activate("m", &"b2".repeat(32)));
    let (code, _) = run.refused("recording.play", args([("recording", "r")]));
    assert_eq!(code, "EV4:input.recording_identity_mismatch");
    run.ok(run.activate("m", &"a1".repeat(32)));
    run.done("recording.play", args([("recording", "r")]));
}

/// The documents reach the open folders only: a session's own folder is not one, and a name leads nowhere else.
#[test]
fn a_document_lies_in_an_open_folder_and_never_in_a_session() {
    let run = Run::open("folders");
    assert_eq!(run.open_folder("docs"), M6H_E_INVALID_ARGUMENT, "a folder is an absolute path");
    for folder in [&run.session, &run.root, &run.session.join(SAVES)] {
        assert_eq!(run.open_folder(&path(folder.clone())), M6H_E_HOST, "{}", folder.display());
    }
    let folder = run.docs();
    run.done("file.document.save", args([("document", "session")]));
    let log = run.session.join(SAVES).join("session.c600log");
    assert!(log.is_file(), "the live session's log lies in the session's saves");
    for name in ["session.c600log", "saves/session.c600log", "docs/../session/saves/session.c600log", "other/a.6cs"] {
        let (code, _) = run.refused("file.document.open", args([("file", name)]));
        assert!(code == "LG3:capability.not_granted" || code == "KN5:input.argument_form", "{name}: {code}");
    }
    let destination = format!("{folder}/copy.c600log");
    run.done("file.document.save_as", args([("document", "session"), ("destination", &destination)]));
    assert!(run.docs.join("copy.c600log").is_file());
}

/// A service that does not open leaves the session open: its rows and its exports refuse with its own reason, and the
/// others work.
#[test]
fn a_service_that_does_not_open_refuses_with_its_reason_and_the_session_opens() {
    let run = Run::open("absent");
    let saves = run.session.join(SAVES);
    run.reopen(|| {
        std::fs::remove_dir_all(&saves).expect("the saves are gone");
        std::fs::write(&saves, b"no folder").expect("a file in their place");
    });
    let disk = "KN4:resource_limit.disk_full";
    assert_eq!(run.absent(), [("documents".to_owned(), disk.to_owned())]);
    for (row, args) in [
        ("file.document.new", args([("kind", "script")])),
        ("file.document.save", args([("document", "session")])),
        ("file.document.compile", args([("document", "session")])),
        ("file.log.check", args([("file", "docs/a.c600log")])),
    ] {
        let (code, message) = run.refused(row, args);
        assert_eq!(code, disk, "{row}");
        assert!(message.starts_with("the session's saves do not open"), "{row}: {message}");
    }
    assert_eq!(run.open_folder(&path(run.docs.clone())), M6H_E_HOST);
    assert!(run.error().contains(disk), "{}", run.error());

    run.done("recording.start", args([("name", "r")]));
    run.press();
    run.done("recording.stop", args([("recording", "r")]));
    run.done("view.open", view("chart"));
    run.done("workspace.set", typed("own", &[1]));
    run.done("operation.preview", draft("own"));
    assert_eq!(std::fs::read(&saves).expect("the file"), b"no folder", "nothing wrote over it");

    // The next opening finds the folder again.
    run.reopen(|| std::fs::remove_file(&saves).expect("the file is gone"));
    assert_eq!(run.absent(), []);
    run.done("file.document.save", args([("document", "session")]));
}

/// A checkpoint that is there and does not read is not a free name: the import it stands before is refused and changes
/// nothing, and the next one, with the name free, keeps the state it replaced.
#[test]
fn an_unreadable_checkpoint_stops_the_import_and_is_not_overwritten() {
    let run = Run::open("checkpoint");
    let folder = run.docs();
    let file = format!("{folder}/a.c600log");
    run.press();
    run.done("file.log.export", args([("history", "session"), ("format", "c600log"), ("destination", &file)]));
    let exported = run.state();
    run.press();
    let checked = run.done("file.log.check", args([("file", &file)]));
    let sha256 = word(&run.result(&checked), "sha256");
    let import =
        || json::object([("checked", args([("file", &file), ("sha256", &sha256)])), ("confirm", Value::Bool(true))]);

    let checkpoint = run.session.join(SAVES).join("session.checkpoint-1.c600log");
    std::fs::create_dir_all(checkpoint.join("held")).expect("a folder under the checkpoint's name");
    let before = run.state();
    let (code, message) = run.refused("file.log.import", import());
    assert_eq!(code, "KN4:resource_limit.disk_full", "{message}");
    assert_eq!(run.state(), before, "the refused import changes nothing");
    assert!(checkpoint.join("held").is_dir());
    assert_eq!(std::fs::read_dir(run.session.join(SAVES)).expect("the saves").count(), 1, "no other checkpoint");

    std::fs::remove_dir_all(&checkpoint).expect("the folder is gone");
    let imported = run.done("file.log.import", import());
    assert_eq!((field(&imported, "outcome"), run.state()), (string("committed"), exported));
    let kept = std::fs::read(&checkpoint).expect("the checkpoint");
    assert!(!kept.is_empty());
}

/// A document job works off the caller's thread, and a cancel and its write exclude each other. A cancel that ends it
/// leaves the last valid export as it was; one that comes when the export already writes says so, and the new export is
/// there. An export of a short session takes a few milliseconds, so the test tries until a cancel was in time.
#[test]
fn a_cancelled_export_writes_nothing_and_the_earlier_file_stands() {
    let run = Run::open("cancel");
    let file = format!("{}/a.c600log", run.docs());
    let export = || args([("history", "session"), ("format", "c600log"), ("destination", &file)]);
    let written = || c600_digest::sha256_hex(&std::fs::read(run.docs.join("a.c600log")).expect("the export"));
    run.press();
    run.done("file.log.export", export());
    let mut in_time = false;
    for _ in 0..50 {
        let good = written();
        run.press();
        let (command, job) = run.send("file.log.export", export());
        assert_ne!(job, 0);
        let mut cancelled = u32::MAX;
        // SAFETY: a live handle and a writable flag.
        run.ok(unsafe { m6h_job_cancel(run.host, M6H_JOB_SESSION, job, &mut cancelled) });
        let ended = run.ended(&command);
        // The next job of the lane waits for this one's thread, so nothing of it is still to come.
        let compiled = run.done("file.document.compile", args([("document", "session")]));
        assert_eq!(field(&run.result(&compiled), "passed"), Value::Bool(true));
        assert_eq!(std::fs::read_dir(&run.docs).expect("the folder").count(), 1, "nothing half written is left");
        if cancelled == 0 {
            assert_eq!(field(&ended, "status"), string("completed"));
            assert_ne!(written(), good, "the export came first");
            continue;
        }
        assert_eq!((field(&ended, "outcome"), field(&ended, "result")), (string("cancelled"), Value::Null));
        assert_eq!(field(&ended, "code"), string("KN7:cancelled.by_user"));
        assert_eq!(written(), good, "the last valid export stands");
        in_time = true;
        break;
    }
    assert!(in_time, "no cancel of 50 was in time");
}
