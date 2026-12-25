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
        let gate = host.gate().expect("the kernel check");
        let opening = Opening {
            kernel: Arc::new(c600_kernel::Kernel::load(&assets).expect("the model")),
            exact: Box::new(|| load_exact(&assets)),
            folder: &self.session,
            menu_file: Path::new(&menu),
            overlay: None,
            gate: &gate,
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

    /// The document that the answer of `row` names. The receipt that it has at once or once it has ended names the same.
    fn told(&self, row: &str, args: Value) -> Value {
        let (command, _) = self.send(row, args);
        let told = field(&self.answer(), "document");
        assert_eq!(field(&self.ended(&command), "document"), told);
        told
    }

    /// What a new script of the text `contents` is called.
    fn script(&self, contents: &str) -> String {
        let id = word(&self.told("file.document.new", args([("kind", "script")])), "document");
        self.edit(&id, contents);
        id
    }

    /// The open documents as [`m6h_documents`] lists them.
    fn listed(&self) -> Vec<Value> {
        field(&self.documents(), "documents").as_array().expect("a list").to_vec()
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

fn truth(value: bool) -> Value {
    Value::Bool(value)
}

/// `value` with `fields` in place of its own of these names.
fn with_fields<const N: usize>(value: &Value, fields: [(&str, Value); N]) -> Value {
    let mut all = value.as_object().expect("an object").clone();
    all.extend(fields.map(|(name, value)| (name.to_owned(), value)));
    Value::Object(all)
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
        assert!(!saves.exists(), "nothing was saved yet, so nothing was made");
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

/// K2 P3, P3-01: a session that `m6h_open_session` opened goes over no unsaved document either, by its close or for
/// another session. It stays open and in play, and ends once the document is closed with the solver's word or saved.
#[test]
fn a_session_of_a_run_ends_over_no_unsaved_document() {
    let run = Run::open("unsaved");
    let docs = run.docs();
    let why = "KN5:input.confirmation_required: this session has unsaved documents (1): save or close them first";
    let draft = |run: &Run| {
        run.done("file.document.new", args([("kind", "script")]));
        let id = word(&field(&run.documents(), "documents").as_array().expect("a list")[0], "document");
        run.edit(&id, "// only here\n");
        id
    };
    let id = draft(&run);
    for _ in 0..2 {
        let host = run.host;
        // SAFETY: a live handle, used on this thread only and between calls.
        let retired = unsafe { &mut *host }.retire_session();
        assert_eq!(retired, Err((M6H_E_SESSION, why.to_owned())), "the session made way for another");
        let mut pass = 9;
        // SAFETY: a live handle and a writable flag.
        assert_eq!(unsafe { m6h_close_session(run.host, 0, &mut pass) }, M6H_E_SESSION, "the session closed");
        assert_eq!((run.error().as_str(), pass), (why, 0));
        let kept = run.document(&id);
        assert_eq!((field(&kept, "contents"), field(&kept, "dirty")), (string("// only here\n"), Value::Bool(true)));
        assert_eq!(run.absent(), []);
        run.press();
    }
    run.done("file.document.close", json::object([("discard", Value::Bool(true)), ("document", string(&id))]));
    run.reopen(|| ());
    run.docs();
    let id = draft(&run);
    let destination = format!("{docs}/a.6cs");
    run.done("file.document.save_as", args([("destination", &destination), ("document", &id)]));
    // SAFETY: a live handle and a writable flag.
    run.ok(unsafe { m6h_close_session(run.host, 0, &mut 0) });
    assert_eq!(std::fs::read(run.docs.join("a.6cs")).expect("the saved file"), b"// only here\n");
}

/// K2 P3, P3-12: the answer of `file.document.new` names the document that it made, so that nobody has to look for it in two
/// inventories; and the inventory names the opening of the session that it is of, and the document that came last.
#[test]
fn a_new_documents_answer_names_it() {
    let run = Run::open("new");
    let empty = run.documents();
    assert_eq!((field(&empty, "active"), field(&empty, "documents")), (Value::Null, Value::Array(vec![])));

    let told = run.told("file.document.new", args([("kind", "script")]));
    let first = json::object([
        ("document", string("untitled-1")),
        ("number", int(1)),
        ("kind", string("script")),
        ("file", Value::Null),
        ("sha256", string(&c600_digest::sha256_hex(b""))),
        ("edit", int(1)),
        ("dirty", truth(true)),
        ("readable", truth(true)),
    ]);
    assert_eq!(told, with_fields(&first, [("made", truth(true)), ("untitled", truth(true))]));
    assert_eq!(run.listed(), [first]);
    let log = run.told("file.document.new", args([("kind", "log")]));
    assert_eq!((word(&log, "document"), word(&log, "kind")), ("untitled-2".to_owned(), "log".to_owned()));

    // An edit's answer is the document as it is now, with a new number of its text.
    run.edit("untitled-1", "// one\n");
    let edited = run.answer();
    assert_eq!(field(&edited, "sha256"), string(&c600_digest::sha256_hex(b"// one\n")));
    assert_eq!((field(&edited, "number"), field(&edited, "edit")), (int(1), int(3)));
    assert_eq!(edited, with_fields(&run.listed()[0], [("version", int(SERVICES_VERSION))]));

    // The inventory is of one opening of the session, as every receipt's revisions are.
    let opening =
        |answer: &Value, at: &str| (field(answer, &format!("{at}session")), field(answer, &format!("{at}epoch")));
    let (inventory, receipts) = (run.documents(), run.receipts());
    assert_eq!(field(&inventory, "active"), string("untitled-2"));
    assert_eq!(opening(&inventory, ""), opening(receipts.last().expect("a receipt"), "after/"));
    for id in ["untitled-1", "untitled-2"] {
        run.done("file.document.close", json::object([("discard", truth(true)), ("document", string(id))]));
    }
    assert_eq!(field(&run.documents(), "active"), Value::Null);
    run.reopen(|| ());
    let again = run.documents();
    assert_eq!(field(&again, "session"), field(&inventory, "session"));
    assert_ne!(field(&again, "epoch"), field(&inventory, "epoch"), "another opening of the session");
}

/// K2 P3, P3-12: a file that is open already, here by another name, answers the document that has it, with its unsaved text.
#[test]
fn an_open_files_answer_names_the_document_that_has_it() {
    let run = Run::open("again");
    std::fs::create_dir(run.docs.join("deep")).expect("a folder");
    std::fs::write(run.docs.join("deep/a.6cs"), b"// one\n").expect("a file");
    let folder = run.docs();
    run.ok(run.open_folder(&path(run.docs.join("deep"))));
    let deep = word(&run.answer(), "folder");
    assert_ne!(folder, deep);
    let (one, other) = (format!("{folder}/deep/a.6cs"), format!("{deep}/a.6cs"));

    let made = run.told("file.document.open", args([("file", &one)]));
    let digest = |text: &str| string(&c600_digest::sha256_hex(text.as_bytes()));
    let expected = json::object([
        ("document", string(&one)),
        ("number", int(1)),
        ("kind", string("script")),
        ("file", string(&one)),
        ("sha256", digest("// one\n")),
        ("edit", int(1)),
        ("dirty", truth(false)),
        ("readable", truth(true)),
        ("made", truth(true)),
    ]);
    assert_eq!(made, expected);
    run.edit(&one, "// mine\n");
    let new = run.script("");
    assert_eq!(field(&run.documents(), "active"), string(&new));

    let again = run.told("file.document.open", args([("file", &other)]));
    let mine = [("sha256", digest("// mine\n")), ("edit", int(2)), ("dirty", truth(true)), ("made", truth(false))];
    assert_eq!(again, with_fields(&expected, mine));
    assert_eq!((run.listed().len(), field(&run.documents(), "active")), (2, string(&one)));

    // A file that is not there has no document, and the answer names the file.
    let absent = format!("{folder}/absent.6cs");
    let refused = run.told("file.document.open", args([("file", &absent)]));
    let nothing = ["document", "number", "sha256", "edit", "dirty", "readable"].map(|name| (name, Value::Null));
    let named = [("file", string(&absent)), ("made", truth(false))];
    assert_eq!(refused, with_fields(&with_fields(&expected, nothing), named));
}

/// K2 P3, P3-12: a save's answer names the document, the file and the text that the file has now, and a close's the document
/// that is gone.
#[test]
fn a_saves_answer_names_the_document_its_file_and_the_text_it_wrote() {
    let run = Run::open("save-as");
    let folder = run.docs();
    let id = run.script("// one\n");
    let file = format!("{folder}/a.6cs");
    let digest = || string(&c600_digest::sha256_hex(&std::fs::read(run.docs.join("a.6cs")).expect("the file")));

    let told = run.told("file.document.save_as", args([("destination", &file), ("document", &id)]));
    let expected = json::object([
        ("document", string(&id)),
        ("number", int(1)),
        ("kind", string("script")),
        ("file", string(&file)),
        ("sha256", digest()),
        ("edit", int(2)),
        ("dirty", truth(false)),
        ("readable", truth(true)),
        ("made", truth(false)),
    ]);
    assert_eq!(told, expected);
    run.edit(&id, "// two\n");
    let told = run.told("file.document.save", args([("document", &id)]));
    assert_eq!(told, with_fields(&expected, [("sha256", digest()), ("edit", int(3))]));

    // The live session has no text of its own: its log is told by the file and the digest.
    let copy = format!("{folder}/copy.c600log");
    let told = run.told("file.document.save_as", args([("destination", &copy), ("document", "session")]));
    let log = std::fs::read(run.docs.join("copy.c600log")).expect("the log");
    let expected = json::object([
        ("document", string("session")),
        ("number", Value::Null),
        ("kind", string("log")),
        ("file", string(&copy)),
        ("sha256", string(&c600_digest::sha256_hex(&log))),
        ("edit", Value::Null),
        ("dirty", truth(false)),
        ("readable", Value::Null),
        ("made", truth(false)),
    ]);
    assert_eq!(told, expected);
    assert_eq!(run.told("file.document.open", args([("file", &copy)])), expected, "nothing changed since");

    run.edit(&id, "// three\n");
    let before = run.listed();
    let told = run.told("file.document.close", json::object([("discard", truth(true)), ("document", string(&id))]));
    assert_eq!(told, with_fields(&before[0], [("made", truth(false)), ("discarded", truth(true))]));
    assert_eq!(run.listed(), []);
    assert_eq!(
        field(&run.invoke("protection.orbit.set", json::parse(br#"{"orbits":[1]}"#).unwrap()), "document"),
        Value::Null
    );
}

/// K2 P3, P3-12: a refused save names the document and the file that it was about, and the text that is not saved.
#[test]
fn a_refused_saves_answer_names_the_document_and_the_file() {
    let run = Run::open("refused");
    let folder = run.docs();
    let (id, file) = (run.script("// one\n"), format!("{folder}/a.6cs"));
    let named = |row: &str, args: Value, code: &str, expected: Value| {
        assert_eq!(run.told(row, args), with_fields(&expected, [("made", truth(false))]));
        let receipt = run.receipts().pop().expect("its receipt");
        assert_eq!((word(&receipt, "outcome"), word(&receipt, "code")), ("refused".to_owned(), code.to_owned()));
    };
    let (form, disk) = ("KN5:input.argument_form", "KN4:resource_limit.disk_full");
    let save = || args([("document", &id)]);
    named("file.document.save", save(), form, run.listed()[0].clone());

    // The file gives way to a folder: the save fails, and the document stays unsaved with its file.
    run.done("file.document.save_as", args([("destination", &file), ("document", &id)]));
    run.edit(&id, "// two\n");
    std::fs::remove_file(run.docs.join("a.6cs")).expect("the file is gone");
    std::fs::create_dir_all(run.docs.join("a.6cs/held")).expect("a folder in its place");
    let document = run.listed()[0].clone();
    assert_eq!((field(&document, "file"), field(&document, "dirty")), (string(&file), truth(true)));
    named("file.document.save", save(), disk, document.clone());

    // A save as names the file that it was to write, which another document has here.
    let other = run.script("// other\n");
    let of_other = run.listed()[1].clone();
    let destination = args([("destination", &file), ("document", &other)]);
    named("file.document.save_as", destination, form, with_fields(&of_other, [("file", string(&file))]));
    assert_eq!(run.listed(), [document.clone(), of_other], "the documents are as they were");

    // A document that is not open keeps its name, and nothing else is known of it.
    let nothing = ["number", "kind", "file", "sha256", "edit", "dirty", "readable"].map(|name| (name, Value::Null));
    let absent = with_fields(&with_fields(&document, nothing), [("document", string("untitled-9"))]);
    named("file.document.save", args([("document", "untitled-9")]), form, absent);
}

/// K2 P3, P3-12: a text that is not UTF-8 is told as such and is no empty text.
#[test]
fn a_text_that_is_not_utf8_is_told_as_such() {
    let run = Run::open("bytes");
    let folder = run.docs();
    for (name, bytes, readable) in [("a.6cs", b"\xff\xfe".as_slice(), false), ("b.6cs", b"", true)] {
        std::fs::write(run.docs.join(name), bytes).expect("a file");
        let file = format!("{folder}/{name}");
        let told = run.told("file.document.open", args([("file", &file)]));
        assert_eq!(field(&told, "readable"), truth(readable), "{name}");
        assert_eq!(field(&told, "sha256"), string(&c600_digest::sha256_hex(bytes)));
        let contents = if readable { string("") } else { Value::Null };
        let document = run.document(&file);
        assert_eq!((field(&document, "readable"), field(&document, "contents")), (truth(readable), contents));
        run.done("file.document.save", args([("document", &file)]));
        assert_eq!(std::fs::read(run.docs.join(name)).expect("the file"), bytes, "its bytes are its own");
    }
}

/// K2 P3, rule 1: the files of the program have one owner among all its sessions, whichever host opened them, until that
/// one closes the document.
#[test]
fn a_file_has_one_document_in_the_whole_program() {
    let (run, other) = (Run::open("owner"), Run::open("guest"));
    let (folder, file) = (run.docs(), run.docs.join("a.6cs"));
    other.ok(other.open_folder(&path(run.docs.clone())));
    assert_eq!(word(&other.answer(), "folder"), folder);
    std::fs::write(&file, b"// one\n").expect("a file");
    let name = format!("{folder}/a.6cs");
    let open = || args([("file", &name)]);
    run.done("file.document.open", open());
    run.edit(&name, "// mine\n");

    let in_use = |row: &str, args: Value| {
        let (code, message) = other.refused(row, args);
        assert_eq!((code.as_str(), message.contains("in use")), ("KN5:input.argument_form", true), "{message}");
    };
    in_use("file.document.open", open());
    let theirs = other.script("// theirs\n");
    let save_as = || args([("destination", &name), ("document", &theirs)]);
    in_use("file.document.save_as", save_as());
    assert_eq!(std::fs::read(&file).expect("the file"), b"// one\n");
    run.done("file.document.save", args([("document", &name)]));
    run.done("file.document.close", args([("document", &name)]));
    other.done("file.document.save_as", save_as());
    assert_eq!(std::fs::read(&file).expect("the file"), b"// theirs\n");
    // What the other one has now, this one gets only when that session has ended.
    assert_eq!(run.refused("file.document.open", open()).0, "KN5:input.argument_form");
    drop(other);
    run.done("file.document.open", open());
    assert_eq!(field(&run.document(&name), "contents"), string("// theirs\n"));
}

/// R3-01: an export has its file from the moment that its row is admitted, so one to a document's file is refused at once and
/// begins no job. R3-06: what the folder's last check finds after an export is told apart from it, and here there is nothing.
#[test]
fn an_export_to_the_file_of_a_document_begins_no_job() {
    let run = Run::open("reserved");
    let file = format!("{}/a.c600log", run.docs());
    let document = word(&run.told("file.document.new", args([("kind", "log")])), "document");
    run.done("file.document.save_as", args([("destination", &file), ("document", &document)]));
    let written = std::fs::read(run.docs.join("a.c600log")).expect("the file");
    let export = |file: &str| args([("history", "session"), ("format", "c600log"), ("destination", file)]);
    let (command, job) = run.send("file.log.export", export(&file));
    let receipt = run.ended(&command);
    assert_eq!(job, 0, "{}", receipt.canonical());
    assert_eq!(
        (word(&receipt, "outcome"), word(&receipt, "code")),
        ("refused".into(), "KN5:input.argument_form".into())
    );
    assert_eq!(std::fs::read(run.docs.join("a.c600log")).expect("the file"), written);
    run.done("file.log.export", export(&format!("{}/b.c600log", run.docs())));
    assert_eq!(field(&run.documents(), "moved"), Value::Array(vec![]));
}

/// K2 P3, rule 11: the inventory lists the session's recordings, with their steps and whether each plays now, or why not.
#[test]
fn the_inventory_lists_the_recordings_and_whether_they_play() {
    let run = Run::open("recordings");
    let recordings = || field(&run.documents(), "recordings");
    assert_eq!(recordings(), Value::Array(vec![]));
    run.tool();
    let play = || run.invoke("recording.play", args([("recording", "r")]));
    let version = |digest: &str| run.ok(run.activate("m", &digest.repeat(32)));
    version("a1");
    for name in ["r", "empty"] {
        run.done("recording.start", args([("name", name)]));
        if name == "r" {
            let (command, _) = run.send("tool.m.go", json::object([]));
            run.work("1");
            run.ended(&command);
            run.press();
        }
        run.done("recording.stop", args([("recording", name)]));
    }
    // What the list says is what the row does.
    let listed = |code: Option<&str>| {
        let rows = recordings().as_array().expect("a list").to_vec();
        assert_eq!(rows.iter().map(|row| word(row, "name")).collect::<Vec<_>>(), ["empty", "r"]);
        assert_eq!(rows.iter().map(|row| field(row, "steps")).collect::<Vec<_>>(), [int(0), int(2)]);
        assert_eq!(field(&rows[1], "playable"), truth(code.is_none()), "{}", rows[1].canonical());
        match code {
            Some(code) => assert_eq!(word(&rows[1], "why/code"), code),
            None => assert_eq!(field(&rows[1], "why"), Value::Null),
        }
    };
    listed(None);
    version("b2");
    listed(Some("EV4:input.recording_identity_mismatch"));
    assert_eq!(field(&play(), "code"), string("EV4:input.recording_identity_mismatch"));
    version("a1");
    listed(None);
    assert_eq!(field(&play(), "code"), Value::Null);
    listed(None);
}

/// An export whose file is there when its session ends is answered as completed, with its answer, though no pump saw its
/// thread end; one that had not begun to write is cancelled with its session and writes nothing.
#[test]
fn a_session_that_ends_answers_its_export_as_the_export_ended() {
    let run = Run::open("ending");
    let folder = run.docs();
    let export = |name: &str| {
        let destination = format!("{folder}/{name}");
        let args = args([("history", "session"), ("format", "c600log"), ("destination", &destination)]);
        let (command, job) = run.send("file.log.export", args);
        assert_ne!(job, 0, "the export is a job");
        command
    };
    let done = export("done.c600log");
    let file = run.docs.join("done.c600log");
    // Runs the job without a look at its end.
    run.pump();
    let end = Instant::now() + Duration::from_secs(60);
    while !file.is_file() {
        assert!(Instant::now() < end, "the export does not write");
        std::thread::sleep(Duration::from_millis(1));
    }
    std::thread::sleep(Duration::from_millis(50));
    run.reopen(|| ());
    let receipt = run.ended(&done);
    assert_eq!(field(&receipt, "outcome"), string("no_effect"), "{}", receipt.canonical());
    assert_eq!(word(&run.result(&receipt), "sha256").len(), 64);

    assert_eq!(run.docs(), folder);
    let waits = export("waits.c600log");
    run.reopen(|| ());
    let receipt = run.ended(&waits);
    assert_eq!(field(&receipt, "outcome"), string("cancelled"), "{}", receipt.canonical());
    assert_eq!(word(&receipt, "code"), "m6h:cancelled.session_closed");
    assert!(!run.docs.join("waits.c600log").exists());
}

/// The session's saves are a plain folder in the session's own: a link in their place opens no documents, another folder
/// that takes their place in an open session gets nothing, and what lies behind the link stays as it was.
#[test]
fn the_saves_are_a_folder_of_the_session_and_no_other() {
    let run = Run::open("saves");
    let (saves, outside) = (run.session.join(SAVES), run.root.join("outside"));
    std::fs::create_dir(&outside).expect("a folder outside the session");
    std::fs::write(outside.join("session.c600log"), b"another's").expect("a file in it");
    let save = || args([("document", "session")]);
    let kept = || {
        assert_eq!(std::fs::read(outside.join("session.c600log")).expect("the file"), b"another's");
        assert_eq!(std::fs::read_dir(&outside).expect("the folder").count(), 1);
    };
    lead(&saves, &outside);
    assert!(saves.join("session.c600log").is_file(), "the link leads outside");
    let (code, message) = run.refused("file.document.save", save());
    assert_eq!(code, "KN4:resource_limit.disk_full", "{message}");
    kept();
    run.reopen(|| ());
    assert_eq!(run.absent(), [("documents".to_owned(), "KN4:resource_limit.disk_full".to_owned())]);
    let (_, message) = run.refused("file.document.save", save());
    assert!(message.starts_with("the session's saves do not open"), "{message}");
    kept();

    run.reopen(|| std::fs::remove_dir(&saves).or_else(|_| std::fs::remove_file(&saves)).expect("the link is gone"));
    run.done("file.document.save", save());
    // Windows keeps the open folder in its place; elsewhere another one that takes it gets nothing.
    let moved = std::fs::rename(&saves, run.root.join("moved"));
    assert_eq!(moved.is_ok(), cfg!(unix), "{moved:?}");
    if moved.is_ok() {
        std::fs::create_dir(&saves).expect("another folder in their place");
        let (code, message) = run.refused("file.document.save", save());
        assert_eq!(code, "KN4:resource_limit.disk_full", "{message}");
        assert_eq!(std::fs::read_dir(&saves).expect("the folder").count(), 0);
    } else {
        run.done("file.document.save", save());
    }
}

/// Makes `link` lead to the folder `target`: a junction on Windows, which needs no right, and a symbolic link elsewhere.
fn lead(link: &Path, target: &Path) {
    #[cfg(unix)]
    std::os::unix::fs::symlink(target, link).expect("a link");
    #[cfg(not(unix))]
    {
        // `mklink` reads a `/` in a path as a switch.
        let plain = [link, target].map(|path| path.components().collect::<PathBuf>());
        let made = std::process::Command::new("cmd").args(["/D", "/C", "mklink", "/J"]).args(plain).output();
        assert!(made.expect("cmd runs").status.success(), "a junction");
    }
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

/// The solver's word picked from the list of the solver's own tool, whose block it has as its part, and its `c600-pick`
/// record (FP.38), both kept in `run` as a host keeps them.
fn picked(run: &mut c600_run::boundary::Store) -> [u8; 32] {
    use c600_run::provenance::{self, digest_ref, Author, Json, Producer, Profile};
    let producer = Producer {
        contract: c600_tools::tool::contract(),
        checker: Some(c600_tools::tool::checker()),
        author: Author::Own,
        module: c600_digest::sha256(b"the solver's own module\n"),
        entry: "search".to_owned(),
        profile: Profile::Solving,
    };
    let made = run.keep(&provenance::canonical(&provenance::program(&producer, true, &[])));
    let content = |bytes: &[u8]| digest_ref("content", &c600_digest::sha256(bytes));
    let named = |name: &str| ("format", Json::text(name));
    let payload = Json::object([
        ("list", digest_ref("content", &provenance::list_identity(&producer))),
        ("fixed", Json::Bool(false)),
        ("options", content(b"[[1,2]]\n")),
        ("chosen", content(b"[1,2]\n")),
        ("target", Json::text("t")),
    ]);
    let record = Json::object([
        named("c600-pick"),
        ("version", Json::Int(1)),
        ("identity", Json::Null),
        ("provenance", Json::Null),
        ("payload", payload),
    ]);
    let content_of = digest_ref("content", &run.keep_pick(&provenance::canonical(&record)));
    let reference = Json::object([named("c600-pick"), ("version", Json::Int(1)), ("content", content_of)]);
    let pick = Json::object([("record", reference), ("chosen", content(b"[1,2]\n"))]);
    run.keep(&with(&[made], Some(pick)))
}

/// A hand-entered word's block with `parts` and `pick`.
fn with(parts: &[[u8; 32]], pick: Option<c600_run::provenance::Json>) -> Vec<u8> {
    use c600_run::provenance::{self, digest_ref, Json};
    let Json::Object(mut fields) = provenance::manual(&c600_tools::tool::contract()) else { panic!("an object") };
    fields.insert("parts".to_owned(), Json::List(parts.iter().map(|part| digest_ref("content", part)).collect()));
    fields.extend(pick.map(|pick| ("pick".to_owned(), pick)));
    provenance::canonical(&Json::Object(fields))
}

/// A picked word, and one that took a picked word in, names its tool while the host has the pick's record. The journal
/// keeps the producer's block and has no place for that record, so in a session opened again by a reader that keeps
/// nothing the word is refused and the solver is told to run the tool and pick again: it is never read as typed by hand.
#[test]
fn a_picked_word_of_a_reopened_session_is_picked_again_and_never_read_as_typed() {
    use c600_command::{CommandLayer, Secret, Shell, Status, Table};
    use c600_session::{disk::FsDisk, JournalStore};
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("p3-picks-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    let kernel = Arc::new(c600_kernel::Kernel::load(&checkout().join("assets")).expect("the model"));
    let secret = Secret::fixed([7; 32]);
    let mut run = c600_run::boundary::Store::default();
    let direct = picked(&mut run);
    let nested = run.keep(&with(&[direct], None));
    let deeper = run.keep(&with(&[nested], None));
    let words = [("direct", direct), ("nested", nested), ("deeper", deeper)];
    let preview = |layer: &mut CommandLayer<JournalStore>, shell: &mut Shell, record: &str| {
        let receipt = shell.invoke(layer, "operation.preview", draft(record)).expect("the preview is sent");
        layer.run_jobs();
        match receipt.status {
            Status::Running(_) => Ok(layer.preview().expect("the preview").source.clone()),
            Status::Refused(error) => Err(error),
            status => panic!("{status:?}"),
        }
    };
    for keeps in [true, false] {
        let disk = FsDisk::new(&folder).expect("the folder");
        let store = JournalStore::create(Box::new(disk)).expect("a journal");
        let (solved, none) = (kernel.solved(), c600_kernel::ProtectedSet::none());
        let mut layer = CommandLayer::new(kernel.clone(), Table::h08(), secret.clone(), store, "picks", solved, none);
        let reader = c600_tools::workspace::install(&mut layer);
        let mut shell = Shell::new(secret.clone(), "first");
        // A reader that has the run only after the writes keeps none of its part blocks in the journal either.
        if keeps {
            reader.keep_run(&run);
        }
        for (record, block) in words {
            let args = json::object([
                ("payload", Value::Array(vec![int(1), int(2)])),
                ("provenance", string(std::str::from_utf8(&run.blocks[&block]).expect("a block is text"))),
                ("record", string(record)),
            ]);
            let receipt = shell.invoke(&mut layer, "workspace.set", args).expect("the write is sent");
            assert!(matches!(receipt.status, Status::Completed(_)), "{:?}", receipt.status);
        }
        reader.keep_run(&run);
        let before = words.map(|(record, _)| preview(&mut layer, &mut shell, record).expect("it is admitted"));
        for source in &before {
            let source = source.as_ref().expect("its source");
            let tools = source.get("tools").and_then(Value::as_array).unwrap_or(std::slice::from_ref(source));
            assert_eq!(tools.iter().map(|tool| word(tool, "author")).collect::<Vec<_>>(), ["own"]);
        }
        drop(layer);

        let store = JournalStore::open(Box::new(FsDisk::new(&folder).expect("the folder"))).expect("the journal");
        let mut layer = CommandLayer::open(kernel.clone(), Table::h08(), secret.clone(), store).expect("it reopens");
        c600_tools::workspace::install(&mut layer);
        let mut shell = Shell::new(secret.clone(), "second");
        let after = words.map(|(record, _)| preview(&mut layer, &mut shell, record));
        for ((record, _), after) in words.iter().zip(after) {
            let refused = after.expect_err("a word was admitted with no record of its pick");
            // Without its part blocks, a word that took the picked one in has no origin at all.
            if keeps || *record == "direct" {
                assert_eq!(refused.code, "PS1:capability.provenance_incompatible", "{record}");
                assert!(refused.detail.ends_with("; run its tool and pick again"), "{record}: {}", refused.detail);
            }
        }
        drop(layer);
        std::fs::remove_dir_all(&folder).expect("the folder is gone");
    }
}
