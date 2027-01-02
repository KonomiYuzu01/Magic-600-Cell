//! K2's wiring package P3 through the host's C interface, over the bridge's C shim and the fake core: the session's
//! services on creating and on reopening a session, a service that does not open, an unreadable checkpoint and a
//! cancelled document job. Every picture is the fake core's: no GPU run and no input evidence.

#[path = "../../tests/common/mod.rs"]
mod common;
#[path = "../../tests/older/mod.rs"]
mod older;

use std::path::{Path, PathBuf};
use std::ptr;
use std::sync::Arc;
use std::time::{Duration, Instant};

use c600_kernel::json::{self, Value};
use c600_render::FakeCore;
use c600_shell_host::preload::load_exact;
use c600_shell_host::readings::m6h_solve_read;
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
        self.reopen_with(between, |_| ());
    }

    fn reopen_with(&self, between: impl FnOnce(), bind: impl FnOnce(&mut Turns)) {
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
        let mut turns = Turns::resume(opening).expect("the session opens again");
        bind(&mut turns);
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

    fn expect(&self, row: &str, args: &Value) -> Value {
        let view = self.documents();
        let base = json::object([("opening", field(&view, "opening"))]);
        let docs = view.get("documents").unwrap().as_array().unwrap();
        match needs(row).unwrap() {
            Needs::Opening => base,
            Needs::Document => {
                let id = word(args, "document");
                let mark = if id == "session" {
                    json::object([
                        ("document", string(&id)),
                        ("number", Value::Null),
                        ("edit", Value::Null),
                        ("sha256", Value::Null),
                        ("file", field(&view, "session_file")),
                    ])
                } else {
                    let d = docs.iter().find(|d| word(d, "document") == id).unwrap();
                    json::object(["document", "number", "edit", "sha256", "file"].map(|key| (key, field(d, key))))
                };
                with_fields(&base, [("document", mark)])
            }
            Needs::Unsaved => {
                let list = docs
                    .iter()
                    .filter(|d| field(d, "dirty") == truth(true))
                    .map(|d| json::object(["document", "number", "edit"].map(|key| (key, field(d, key)))))
                    .collect();
                with_fields(&base, [("unsaved", Value::Array(list))])
            }
        }
    }

    fn checked(&self, expect: &str, row: &str, args: &Value) -> (i32, u64) {
        let mut job = 99;
        let args = args.canonical();
        // SAFETY: a live handle, readable bytes and a writable job.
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
        (code, job)
    }

    /// Sends `row`: its command and the job it started, or 0.
    fn send(&self, row: &str, args: Value) -> (String, u64) {
        let mut job = 0;
        if matches!(needs(row), Some(Needs::Document | Needs::Unsaved)) && unsafe { m6h_documents(self.host) } == M6H_OK
        {
            let (code, given) = self.checked(&self.expect(row, &args).canonical(), row, &args);
            self.ok(code);
            job = given;
        } else {
            let args = args.canonical();
            self.ok(unsafe { m6h_invoke(self.host, row.as_ptr(), row.len(), args.as_ptr(), args.len(), &mut job) });
        }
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

    /// The open documents that [`m6h_documents`] lists, as every answer names them: without their places in the box
    /// ([`Run::boxed`]).
    fn listed(&self) -> Vec<Value> {
        let mut all = field(&self.documents(), "documents").as_array().expect("a list").to_vec();
        for one in &mut all {
            let Value::Object(fields) = one else { panic!("no document: {one:?}") };
            assert!(fields.remove("shelf").is_some() && fields.remove("pinned").is_some(), "{fields:?}");
        }
        all
    }

    /// The kind, the shelf and the pin of each open document.
    fn boxed(&self) -> Vec<(String, String, Value)> {
        let all = field(&self.documents(), "documents").as_array().expect("a list").to_vec();
        all.iter().map(|one| (word(one, "kind"), word(one, "shelf"), field(one, "pinned"))).collect()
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

    /// The document with its file's text ([`m6h_document_file`]).
    fn looked(&self, id: &str) -> Value {
        // SAFETY: a live handle and readable bytes.
        self.ok(unsafe { m6h_document_file(self.host, id.as_ptr(), id.len()) });
        self.answer()
    }

    fn choose(&self, expect: &str, sha256: &str, version: &str) -> i32 {
        let [expect, sha256, version] = [expect, sha256, version].map(str::as_bytes);
        // SAFETY: a live handle and readable bytes.
        unsafe {
            m6h_choose_document_on(
                self.host,
                expect.as_ptr(),
                expect.len(),
                sha256.as_ptr(),
                sha256.len(),
                version.as_ptr(),
                version.len(),
            )
        }
    }

    /// What the solver's choice is answered.
    fn chosen(&self, expect: &Value, sha256: &str, version: &str) -> Value {
        self.ok(self.choose(&expect.canonical(), sha256, version));
        self.answer()
    }

    fn edit(&self, id: &str, contents: &str) {
        let expect = self.expect("file.document.save", &args([("document", id)])).canonical();
        let reply = self.edit_on(&expect, contents);
        assert_eq!(reply, self.answer());
        assert_eq!(word(&reply, "document"), id);
    }

    fn edit_on(&self, expect: &str, contents: &str) -> Value {
        let reply = read(|buffer, capacity, size| unsafe {
            m6h_edit_document_on(
                self.host,
                expect.as_ptr(),
                expect.len(),
                contents.as_ptr(),
                contents.len(),
                buffer,
                capacity,
                size,
            )
        });
        json::parse(reply.as_bytes()).unwrap()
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

#[test]
fn module_and_record_views_share_the_four_panes() {
    let run = Run::open("views");
    let extra = |name, source| json::object([("view", string(name)), ("source", args([("built_in", source)]))]);
    run.done("view.open", extra("map", "orbits/0"));
    assert_eq!(run.refused("view.open", view("map")).0, "EV3:input.view_id_in_use");
    run.done("view.open", view("chart"));
    assert_eq!(run.views().len(), 4);
    let ceiling = "EV3:resource_limit.display_plan_ceiling";
    assert_eq!(run.refused("view.open", extra("past", "record/0")).0, ceiling);
    assert_eq!(run.refused("view.open", view("second")).0, ceiling);
    run.done("view.close", args([("view", "map")]));
    assert_eq!(run.refused("view.open", extra("chart", "record/0")).0, "EV3:input.view_id_in_use");
    run.done("view.open", extra("past", "record/0"));
    run.done("view.close", args([("view", "chart")]));
    run.done("view.close", args([("view", "past")]));
    assert_eq!(run.views().len(), 2);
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

    // A module's version, and a recording of a twist.
    run.tool();
    assert_eq!(run.activate("m", "ABC"), M6H_E_INVALID_ARGUMENT);
    run.ok(run.activate("m", &"a1".repeat(32)));
    assert_eq!((word(&run.answer(), "module"), word(&run.answer(), "closure")), ("m".to_owned(), "a1".repeat(32)));
    run.ok(run.activate("m", ""));
    assert_eq!(field(&run.answer(), "closure"), Value::Null, "no version is active any more");
    run.done("recording.start", args([("name", "r")]));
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

    // A solve that an older build played has a recording of a module's row, whose active version its step names.
    let of = |version: &str| vec![older::step("tool.m.go", json::object([]), Some(&version.repeat(32)))];
    let state = run.state();
    run.reopen(|| drop(older::keep(&run.session, "older", of("a1"))));
    assert_eq!((run.absent(), run.state()), (vec![], state), "the same services at the same state");
    assert_eq!(run.views(), two, "the further view was retired with its session");
    run.done("view.open", view("chart"));
    run.done("operation.preview", draft("own"));

    // The document has its file again (K2 P4-30): its folder is open, the file goes to its tab, and a save knows what it
    // last read there.
    assert_eq!(field(&run.documents(), "folders"), Value::Array(vec![string(&folder)]));
    let back = run.document(&id);
    assert_eq!((field(&back, "file"), field(&back, "dirty")), (string(&file), Value::Bool(false)));
    assert_eq!((field(&back, "contents"), back.get("place")), (string("// two\n"), None));
    let again = run.told("file.document.open", args([("file", &file)]));
    assert_eq!((word(&again, "document"), field(&again, "made")), (id.clone(), Value::Bool(false)));
    run.edit(&id, "// three\n");
    std::fs::write(run.docs.join("a.6cs"), "// theirs\n").expect("another program's file");
    let (code, _) = run.refused("file.document.save", args([("document", &id)]));
    assert_eq!(code, "KN5:input.confirmation_required");
    assert_eq!(std::fs::read(run.docs.join("a.6cs")).expect("the file"), b"// theirs\n");
    assert_eq!(word(&run.document(&id), "place/state"), "changed");
    // The solver keeps the document's text, and the save writes it.
    assert_eq!(field(&run.looked(&id), "disk/contents"), string("// theirs\n"));
    let sha256 = word(&run.looked(&id), "disk/sha256");
    let expect = run.expect("file.document.save", &args([("document", &id)]));
    assert_eq!(field(&run.chosen(&expect, &sha256, "text"), "dirty"), truth(true));
    run.done("file.document.save", args([("document", &id)]));
    assert_eq!(std::fs::read(run.docs.join("a.6cs")).expect("the file"), b"// three\n");

    // Both recordings were kept, and the older one plays with the version of the module that its step names, not with
    // another.
    run.tool();
    run.ok(run.activate("m", &"b2".repeat(32)));
    let (code, _) = run.refused("recording.play", args([("recording", "older")]));
    assert_eq!(code, "EV4:input.recording_identity_mismatch");
    run.ok(run.activate("m", &"a1".repeat(32)));
    run.done("recording.play", args([("recording", "older")]));
    let playable = |row: &Value| (word(row, "name"), field(row, "playable"));
    let listed =
        field(&run.documents(), "recordings").as_array().expect("a list").iter().map(playable).collect::<Vec<_>>();
    assert_eq!(listed, [("older".to_owned(), truth(true)), ("r".to_owned(), truth(true))]);
}

/// K2 A-01: a file with another text than its document read or saved there is written over by no row, a yes to a Save As
/// included, before the solver was shown it; and a choice is only for what was shown.
#[test]
fn the_solver_is_shown_a_changed_file_before_a_save_writes_over_it() {
    let run = Run::open("two-texts");
    let folder = run.docs();
    let (file, at) = (format!("{folder}/a.6cs"), run.docs.join("a.6cs"));
    let there = || std::fs::read_to_string(&at).expect("the file");
    std::fs::write(&at, "one").expect("the file");
    std::fs::write(run.docs.join("b.6cs"), "b").expect("another file");
    let id = word(&run.told("file.document.open", args([("file", &file)])), "document");
    let marked = || run.expect("file.document.save", &args([("document", &id)]));
    assert_eq!((word(&run.looked(&id), "disk/contents"), run.looked(&id).get("place")), ("one".to_owned(), None));
    run.edit(&id, "two");
    std::fs::write(&at, "theirs").expect("another program's text");

    // No row writes over it, and none but a look has to say so first.
    let over = args([("document", &id), ("destination", &file)]);
    let save = args([("document", &id)]);
    for (row, given, replace) in [
        ("file.document.save", &save, false),
        ("file.document.save_as", &over, false),
        ("file.document.save_as", &over, true),
    ] {
        let mut expect = run.expect(row, given);
        if replace {
            expect = with_fields(&expect, [("replace", truth(true))]);
        }
        run.ok(run.checked(&expect.canonical(), row, given).0);
        let answer = run.answer();
        assert_eq!(word(&answer, "status/error/code"), "KN5:input.confirmation_required", "{}", answer.canonical());
        assert_eq!((answer.get("exists"), there()), (None, "theirs".to_owned()), "{row}, replace: {replace}");
        assert_eq!(word(&run.document(&id), "place/state"), "changed");
    }
    // A file that is not the document's own is still a question of a yes.
    let other = args([("document", &id), ("destination", &format!("{folder}/b.6cs"))]);
    run.ok(run.checked(&run.expect("file.document.save_as", &other).canonical(), "file.document.save_as", &other).0);
    assert_eq!(run.answer().get("exists"), Some(&truth(true)));

    // A choice about another text, another file or another opening chooses nothing, and says what is current.
    let looked = run.looked(&id);
    assert_eq!((word(&looked, "contents"), word(&looked, "disk/contents")), ("two".to_owned(), "theirs".to_owned()));
    let (old, sha256) = (marked(), word(&looked, "disk/sha256"));
    let stale = |answer: Value| {
        assert_eq!(word(&answer, "code"), "KN5:stale.revision_changed", "{}", answer.canonical());
        assert_eq!(field(&answer, "current"), field(&marked(), "document"));
        assert_eq!(
            (word(&run.document(&id), "place/state"), run.document(&id).get("disk")),
            ("changed".to_owned(), None)
        );
    };
    run.edit(&id, "three");
    for version in ["text", "file"] {
        stale(run.chosen(&old, &sha256, version));
        stale(run.chosen(&with_fields(&marked(), [("opening", string("o0"))]), &sha256, version));
        stale(run.chosen(&marked(), &"0".repeat(64), version));
    }
    std::fs::write(&at, "newer").expect("another program's text");
    stale(run.chosen(&marked(), &sha256, "text"));
    assert_eq!((word(&run.document(&id), "contents"), there()), ("three".to_owned(), "newer".to_owned()));
    assert_eq!(run.choose(&marked().canonical(), &sha256, "both"), M6H_E_INVALID_ARGUMENT);
    assert_eq!(run.choose("{}", &sha256, "text"), M6H_E_INVALID_ARGUMENT);

    // The document's own text: the save writes it. The file's: the document has it, and nothing is left to be saved.
    let kept = run.chosen(&marked(), &word(&run.looked(&id), "disk/sha256"), "text");
    assert_eq!(
        (word(&kept, "contents"), field(&kept, "dirty"), kept.get("place")),
        ("three".to_owned(), truth(true), None)
    );
    assert_eq!(there(), "newer", "a choice writes no file");
    run.done("file.document.save", save);
    assert_eq!(there(), "three");
    run.edit(&id, "four");
    std::fs::write(&at, "last").expect("another program's text");
    let taken = run.chosen(&marked(), &word(&run.looked(&id), "disk/sha256"), "file");
    assert_eq!((word(&taken, "contents"), field(&taken, "dirty")), ("last".to_owned(), truth(false)));
    assert_eq!((word(&run.document(&id), "contents"), there()), ("last".to_owned(), "last".to_owned()));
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
    assert_eq!(
        edited,
        with_fields(&run.listed()[0], [("version", int(SERVICES_VERSION)), ("opening", field(&empty, "opening"))])
    );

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

/// ADR-D01.79: a notebook is a document as a script is, by its own name's end, and each kind has its shelf in the box.
#[test]
fn a_notebook_is_a_document_and_each_kind_has_its_shelf() {
    let run = Run::open("box");
    for kind in ["log", "script", "notebook"] {
        run.done("file.document.new", args([("kind", kind)]));
    }
    let of = |kind: &str, shelf: &str| (kind.to_owned(), shelf.to_owned(), truth(false));
    assert_eq!(run.boxed(), [of("log", "results"), of("script", "tools"), of("notebook", "notes")]);

    let (id, file) = (word(&run.listed()[2], "document"), format!("{}/a.6nb", run.docs()));
    let made = field(&run.document(&id), "contents");
    run.done("file.document.save_as", args([("destination", &file), ("document", &id)]));
    let written = std::fs::read_to_string(run.docs.join("a.6nb")).expect("the file");
    assert_eq!(string(&written), made);
    run.done("file.document.close", args([("document", &id)]));
    let told = run.told("file.document.open", args([("file", &file)]));
    assert_eq!((word(&told, "file"), word(&told, "kind")), (file, "notebook".to_owned()));
    assert_eq!(field(&run.document(&word(&told, "document")), "contents"), made);
}

/// ADR-D01.79: the box has the files that the solve opened or saved, the closed ones too and at the next opening as well, each
/// where the solver put it. What the disk has of them is known after a look that was asked for, and never before.
#[test]
fn the_box_has_the_closed_files_too() {
    let run = Run::open("box-files");
    let folder = run.docs();
    std::fs::write(run.docs.join("a.6cs"), b"// one\n").expect("a file");
    let (script, book) = (format!("{folder}/a.6cs"), format!("{folder}/b.6nb"));
    let id = word(&run.told("file.document.open", args([("file", &script)])), "document");
    let set = |run: &Run, document: &str, shelf: &str, pinned: bool| {
        let args = [("document", string(document)), ("pinned", truth(pinned)), ("shelf", string(shelf))];
        run.done("file.box.set", json::object(args));
    };
    set(&run, &script, "trials", true);
    let of = |kind: &str, shelf: &str, pinned| (kind.to_owned(), shelf.to_owned(), truth(pinned));
    assert_eq!(run.boxed(), [of("script", "trials", true)]);
    let new = word(&run.told("file.document.new", args([("kind", "notebook")])), "document");
    let (code, why) = run.refused("file.box.set", args([("document", &new), ("shelf", "results")]));
    assert_eq!(code, "KN5:input.argument_form");
    assert!(why.contains("Save it first"), "{why}");
    run.done("file.document.save_as", args([("destination", &book), ("document", &new)]));
    run.done("file.document.close", args([("document", &id)]));

    let entry = |file: &str, kind: &str, shelf: &str, pinned, document: Value, there: Value| {
        json::object([
            ("file", string(file)),
            ("kind", string(kind)),
            ("shelf", string(shelf)),
            ("pinned", truth(pinned)),
            ("document", document),
            ("there", there),
        ])
    };
    let boxed = |run: &Run| field(&run.documents(), "box");
    let pictures = |entry: &Value, pictures: Value| with_fields(entry, [("pictures", pictures)]);
    let unseen = |document: Value| {
        let notebook = entry(&book, "notebook", "notes", false, document, Value::Null);
        let script = entry(&script, "script", "trials", true, Value::Null, Value::Null);
        Value::Array(vec![script, pictures(&notebook, Value::Null)])
    };
    assert_eq!(boxed(&run), unseen(string(&new)));
    let look = |run: &Run| {
        run.ok(unsafe { m6h_look_at_box(run.host) });
        let end = Instant::now() + Duration::from_secs(60);
        while field(&run.documents(), "looking") == truth(true) {
            assert!(Instant::now() < end, "the look does not end");
            std::thread::sleep(Duration::from_millis(2));
        }
    };
    let seen = |document: Value, there: bool| {
        let notebook = entry(&book, "notebook", "notes", false, document, truth(true));
        let script = entry(&script, "script", "trials", true, Value::Null, truth(there));
        Value::Array(vec![script, pictures(&notebook, Value::Array(vec![]))])
    };
    look(&run);
    assert_eq!(boxed(&run), seen(string(&new), true));

    // The session ends without an exit. The box is as it was, with its files' names and the notebook that was saved, and
    // what the disk has of them is to be looked at anew.
    run.reopen(|| ());
    assert_eq!(boxed(&run), unseen(string(&new)));
    std::fs::remove_file(run.docs.join("a.6cs")).expect("the file is gone");
    look(&run);
    assert_eq!(boxed(&run), seen(string(&new), false));
    // Out of the box, and still on the disk.
    run.done("file.box.set", args([("document", &book), ("shelf", "")]));
    assert_eq!(field(&run.documents(), "box").as_array().expect("a list").len(), 1);
    assert!(run.docs.join("b.6nb").exists());
}

/// ADR-D01.80: a log takes the notebooks of the box with their pictures where they are ticked, and an import opens them again. What the solver is
/// told of it is in the answers of the rows, each time.
#[test]
fn the_notebooks_go_with_a_log_and_come_back() {
    let run = Run::open("log-notebooks");
    let folder = run.docs();
    let data = b"a picture, as far as a log knows";
    let sha256 = c600_digest::sha256_hex(data);
    let cell = |id: &str, name: &str| {
        let n = data.len();
        format!(r#"{{"id":"{id}","kind":"picture","name":"{name}","sha256":"{sha256}","bytes":{n},"caption":""}}"#)
    };
    let cells = [cell("a", "red.png"), cell("b", "gone.png")].join(",\n");
    let book = format!("{{\"format\":\"600-cell-notebook-1\",\"title\":\"\",\"cells\":[\n{cells}\n]}}\n");
    std::fs::create_dir(run.docs.join("a.files")).expect("the pictures' folder");
    std::fs::write(run.docs.join("a.files/red.png"), data).expect("a picture");
    std::fs::write(run.docs.join("a.6nb"), &book).expect("a notebook");
    let (at, log, bare) =
        (format!("{folder}/a.6nb"), format!("{folder}/solve.c600log"), format!("{folder}/bare.c600log"));
    let id = word(&run.told("file.document.open", args([("file", &at)])), "document");
    run.done("file.document.close", args([("document", &id)]));
    run.press();
    let says = |answer: &Value| {
        let n = |name: &str| answer.get(name).cloned().unwrap_or(Value::Null).canonical();
        (n("notebooks"), n("pictures"), n("message"))
    };
    let told = |notebooks: &str, pictures: &str, message: &str| {
        (notebooks.to_owned(), pictures.to_owned(), string(message).canonical())
    };
    let export = |file: &str, more: Option<bool>| {
        let Value::Object(mut args) = args([("history", "session"), ("format", "c600log"), ("destination", file)])
        else {
            unreachable!()
        };
        args.extend(more.map(|with| ("notebooks".to_owned(), truth(with))));
        run.result(&run.done("file.log.export", Value::Object(args)))
    };
    let answer = export(&log, Some(true));
    assert_eq!(says(&answer), told("1", "1", "The log carries 1 notebook and 1 picture. 1 picture stays behind."));
    let stays = format!(r#"[{{"notebook":"{at}","picture":"gone.png","why":"its file is not there"}}]"#);
    assert_eq!(field(&answer, "stay").canonical(), stays);
    // Without a tick it stays at home, whether the request says so or names no switch (owner, 1 January 2027, answer 11).
    for unticked in [None, Some(false)] {
        assert_eq!(says(&export(&bare, unticked)), told("0", "0", "1 notebook stays behind."), "{unticked:?}");
    }

    for (file, notebooks, pictures) in [(&log, 1, 1), (&bare, 0, 0)] {
        let says = run.result(&run.done("file.log.summary", args([("file", file)])));
        assert_eq!((field(&says, "notebooks"), field(&says, "pictures")), (int(notebooks), int(pictures)), "{file}");
    }

    run.done("file.box.set", args([("document", &at), ("shelf", "")]));
    let checked = run.result(&run.done("file.log.check", args([("file", &log)])));
    assert_eq!(says(&checked), told("1", "1", "An import opens the 1 notebook and 1 picture of this log here."));
    let checked = args([("file", &log), ("sha256", &word(&checked, "sha256"))]);
    let (command, _) =
        run.send("file.log.import", json::object([("checked", checked), ("confirm", Value::Bool(true))]));
    let answer = run.answer();
    assert_eq!(field(&answer, "message"), string("1 notebook from the log is open now and not saved yet."));
    assert_eq!(field(&answer, "opened").canonical(), r#"["a.6nb"]"#);
    assert_eq!(field(&run.ended(&command), "outcome"), string("committed"));
    assert_eq!(field(&run.document("a.6nb"), "contents"), string(&book));
}

/// What a log says of its solve is the answer of a job, and nothing of the solve or its documents changes.
#[test]
fn a_logs_summary_is_a_jobs_answer() {
    let run = Run::open("summary");
    let file = format!("{}/a.c600log", run.docs());
    run.done("file.document.save_as", args([("destination", &file), ("document", "session")]));
    let before = run.documents();
    let receipt = run.done("file.log.summary", args([("file", &file)]));
    let says = run.result(&receipt);
    assert_eq!((field(&says, "steps"), field(&says, "turns"), field(&says, "seconds")), (int(0), int(0), Value::Null));
    assert_eq!(field(&says, "checked"), Value::Null);
    assert_eq!(run.documents(), before);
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

    // A document that is no longer open has no current mark. No command is dispatched.
    let expect = run.expect("file.document.save", &save());
    run.done("file.document.close", with_fields(&save(), [("discard", truth(true))]));
    assert_eq!(run.checked(&expect.canonical(), "file.document.save", &save()), (M6H_OK, 0));
    assert_eq!(field(&run.answer(), "current"), Value::Null);
    assert_eq!(word(&run.answer(), "code"), "KN5:stale.revision_changed");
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
    // The file is free, but it is there: the window asks its solver first (ruling 9 on the read of 6f44c51f).
    assert_eq!(other.refused("file.document.save_as", save_as()).0, "KN5:input.confirmation_required");
    assert_eq!(std::fs::read(&file).expect("the file"), b"// mine\n");
    let replaces = with_fields(&other.expect("file.document.save_as", &save_as()), [("replace", truth(true))]);
    other.ok(other.checked(&replaces.canonical(), "file.document.save_as", &save_as()).0);
    assert_eq!(field(&other.ended(&word(&other.answer(), "command")), "code"), Value::Null);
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
    for name in ["r", "empty"] {
        run.done("recording.start", args([("name", name)]));
        if name == "r" {
            run.press();
        }
        run.done("recording.stop", args([("recording", name)]));
    }
    // One of an older build, whose first step ran a module's version: it plays while that version is active.
    let steps = || {
        let layout = args([("layout", "main")]);
        let module = Some("a1".repeat(32));
        vec![
            older::step("tool.m.go", json::object([]), module.as_deref()),
            older::step("view.layout.select", layout, None),
        ]
    };
    run.reopen(|| drop(older::keep(&run.session, "older", steps())));
    run.tool();
    let play = || run.invoke("recording.play", args([("recording", "older")]));
    let version = |digest: &str| run.ok(run.activate("m", &digest.repeat(32)));
    version("a1");
    // What the list says is what the row does.
    let listed = |code: Option<&str>| {
        let rows = recordings().as_array().expect("a list").to_vec();
        assert_eq!(
            rows.iter().map(|row| word(row, "name")).collect::<Vec<_>>(),
            ["older", "r"],
            "nothing marked is none"
        );
        assert_eq!(rows.iter().map(|row| field(row, "steps")).collect::<Vec<_>>(), [int(2), int(1)]);
        assert_eq!((field(&rows[1], "playable"), field(&rows[1], "why")), (truth(true), Value::Null));
        assert_eq!(field(&rows[0], "playable"), truth(code.is_none()), "{}", rows[0].canonical());
        match code {
            Some(code) => assert_eq!(word(&rows[0], "why/code"), code),
            None => assert_eq!(field(&rows[0], "why"), Value::Null),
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

/// An export whose file is there when its session ends is never answered as one that wrote nothing: as completed, with the
/// digest of its file, though no pump saw its thread end, or as one whose end is not known where its thread is still at it.
/// One that had not begun to write is cancelled with its session and writes nothing.
#[test]
fn a_session_that_ends_answers_its_export_as_the_export_ended() {
    let run = Run::open("ending");
    let folder = run.docs();
    let to = |name: &str| {
        let destination = format!("{folder}/{name}");
        args([("history", "session"), ("format", "c600log"), ("destination", &destination)])
    };
    let (done, job) = run.send("file.log.export", to("done.c600log"));
    assert_ne!(job, 0, "the export is a job");
    let file = run.docs.join("done.c600log");
    // Runs the job without a look at its end.
    run.pump();
    let end = Instant::now() + Duration::from_secs(60);
    while !file.is_file() {
        assert!(Instant::now() < end, "the export does not write");
        std::thread::sleep(Duration::from_millis(1));
    }
    run.reopen(|| ());
    let receipt = run.ended(&done);
    match word(&receipt, "outcome").as_str() {
        "no_effect" => {
            let written = c600_digest::sha256_hex(&std::fs::read(&file).expect("the log"));
            assert_eq!(word(&run.result(&receipt), "sha256"), written);
        }
        outcome => assert_eq!(outcome, "unknown_outcome", "{}", receipt.canonical()),
    }

    assert_eq!(run.docs(), folder);
    // Sent past the C interface, which would run the job at once: so its thread has not begun when the session ends.
    // SAFETY: a live handle, used on this thread only.
    let waits =
        unsafe { (*run.host).turns_for_test() }.invoke("file.log.export", to("waits.c600log")).expect("a receipt");
    run.reopen(|| ());
    let receipt = run.ended(&waits.command);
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
    let (refused, _) = run.send("file.log.import", import());
    assert_eq!(run.answer().get("checkpoint"), None, "the answer names no checkpoint");
    assert_eq!(field(&run.ended(&refused), "outcome"), string("refused"));
    assert_eq!(run.state(), before, "the refused import changes nothing");
    assert!(checkpoint.join("held").is_dir());
    assert_eq!(std::fs::read_dir(run.session.join(SAVES)).expect("the saves").count(), 1, "no other checkpoint");

    std::fs::remove_dir_all(&checkpoint).expect("the folder is gone");
    let (command, _) = run.send("file.log.import", import());
    assert_eq!(field(&run.answer(), "checkpoint"), string("session.checkpoint-1.c600log"));
    assert_eq!((field(&run.ended(&command), "outcome"), run.state()), (string("committed"), exported));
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

fn image(root: &Path) -> std::collections::BTreeMap<PathBuf, Vec<u8>> {
    let mut entries = std::collections::BTreeMap::new();
    for child in std::fs::read_dir(root).unwrap() {
        let child = child.unwrap().path();
        if child.is_dir() {
            entries.extend(image(&child));
            entries.insert(child, Vec::new());
        } else {
            // Windows denies reads of the exclusively held zero-byte session lock.
            let bytes = if child.metadata().unwrap().len() == 0 { vec![] } else { std::fs::read(&child).unwrap() };
            entries.insert(child, bytes);
        }
    }
    entries
}

impl Run {
    fn observed(&self) -> (Value, Vec<Value>, Value, Vec<Value>) {
        let view = self.documents();
        let docs = self.listed().iter().map(|d| self.document(&word(d, "document"))).collect();
        self.ok(unsafe { m6h_jobs(self.host) });
        (view, docs, self.answer(), self.receipts())
    }
}

#[test]
fn every_stale_row_leaves_the_entire_folder_store_receipts_and_jobs_alone() {
    let run = Run::open("stale");
    let folder = run.docs();
    let id = run.script("// held");
    let document = args([("document", &id)]);
    let original = run.expect("file.document.save", &document);
    let opening = field(&original, "opening");
    let mark = field(&original, "document");
    let stale = string("a different opening");
    let exit = run.expect("app.exit", &json::object([]));
    let before = run.observed();
    let files = image(&run.root);
    for row in c600_command::Table::h08().rows() {
        let row = row.id.as_str();
        let need = needs(row).unwrap();
        let expected = match need {
            Needs::Document => original.clone(),
            Needs::Unsaved => exit.clone(),
            Needs::Opening => json::object([]),
        };
        let expect = with_fields(&expected, [("opening", stale.clone())]).canonical();
        let dest = format!("{folder}/never/create.c600log");
        let args = match row {
            "file.document.new" => args([("kind", "script")]),
            "file.document.open" => args([("file", &dest)]),
            "file.document.close" => with_fields(&document, [("discard", truth(true))]),
            "file.document.save_as" => args([("document", &id), ("destination", &format!("{folder}/never/text.6cs"))]),
            "file.log.export" => args([("format", "c600log"), ("history", "session"), ("destination", &dest)]),
            _ if need == Needs::Document => document.clone(),
            _ => json::object([]),
        };
        assert_eq!(run.checked(&expect, row, &args), (M6H_OK, 0), "{row}");
        let current = match need {
            Needs::Opening => Value::Null,
            Needs::Document => mark.clone(),
            Needs::Unsaved => field(&exit, "unsaved"),
        };
        assert_eq!(
            run.answer(),
            json::object([
                ("opening", opening.clone()),
                ("current", current),
                ("code", string("KN5:stale.revision_changed"))
            ]),
            "{row}"
        );
        assert_eq!(run.observed(), before, "{row}");
        assert!(image(&run.root) == files, "{row} changed the folder");
        if need != Needs::Opening {
            let a = args.canonical();
            let mut job = 99;
            assert_eq!(
                unsafe { m6h_invoke(run.host, row.as_ptr(), row.len(), a.as_ptr(), a.len(), &mut job) },
                M6H_E_INVALID_ARGUMENT
            );
            assert_eq!(job, 0);
        }
    }
    assert_eq!(run.observed(), before);
}

#[test]
fn edits_rebindings_and_equal_counts_cannot_reuse_a_decision() {
    let run = Run::open("changed");
    let dest = format!("{}/x.6cs", run.docs());
    let id = run.script("// A");
    let save = args([("document", &id)]);
    let expect = run.expect("file.document.save", &save);
    let old = expect.canonical();
    let exit = run.expect("app.exit", &json::object([])).canonical();
    run.edit(&id, "// B");
    run.edit(&id, "// A");
    let now = run.expect("file.document.save", &save);
    let current = field(&now, "document");
    let unsaved = field(&run.expect("app.exit", &json::object([])), "unsaved");
    let no = json::object([
        ("opening", field(&now, "opening")),
        ("code", string("KN5:stale.revision_changed")),
        ("current", current.clone()),
    ]);
    let before = run.observed();
    let files = image(&run.root);
    assert_eq!(run.edit_on(&old, "// lost"), no);
    for row in ["file.document.close", "file.document.compile", "file.document.save", "file.document.save_as"] {
        let args = match row {
            "file.document.close" => with_fields(&save, [("discard", truth(true))]),
            "file.document.save_as" => with_fields(&save, [("destination", string(&dest))]),
            _ => save.clone(),
        };
        assert_eq!(run.checked(&old, row, &args), (M6H_OK, 0));
        assert_eq!(run.answer(), no);
        assert_eq!(run.observed(), before);
        assert!(image(&run.root) == files);
    }
    assert_eq!(run.checked(&exit, "app.exit", &json::object([])), (M6H_OK, 0));
    // A refused exit says what is unsaved now, as an expectation names it.
    assert_eq!(unsaved.as_array().map(|list| list.len()), Some(1));
    assert_eq!(run.answer(), with_fields(&no, [("current", unsaved)]));
    assert_eq!(run.observed(), before);
    assert!(image(&run.root) == files);
    run.done("file.document.save_as", args([("destination", &dest), ("document", &id)]));
    assert_eq!(run.checked(&now.canonical(), "file.document.save", &save), (M6H_OK, 0));
    let bound = field(&run.answer(), "current");
    assert_eq!(bound, with_fields(&current, [("file", string(&dest))]));
    run.done("file.document.close", save);
    let file = args([("file", &dest)]);
    run.done("file.document.open", file.clone());
    let shown = args([("document", &dest)]);
    let first = run.expect("file.document.save", &shown);
    run.done("file.document.close", shown);
    run.done("file.document.open", file);
    let answer = run.edit_on(&first.canonical(), "// wrong");
    assert_ne!(field(&answer, "current/number"), field(&first, "document/number"));
    assert_eq!(word(&run.document(&dest), "contents"), "// A");
}

#[test]
fn only_exact_expectations_are_admitted() {
    let run = Run::open("exact");
    let id = run.script("// A");
    run.script("// B");
    let args = args([("document", &id)]);
    let e = run.expect("file.document.save", &args);
    let opening = field(&e, "opening");
    let mark = field(&e, "document");
    let just = json::object([("opening", opening)]);
    let extra = with_fields(&mark, [("dirty", truth(true))]);
    let before = run.observed();
    for invalid in [
        "{}".into(),
        "[]".into(),
        just.canonical(),
        r#"{"opening":"a","opening":"b"}"#.into(),
        with_fields(&e, [("unknown", truth(true))]).canonical(),
        with_fields(&e, [("document", extra)]).canonical(),
        with_fields(&e, [("document", args.clone())]).canonical(),
        with_fields(&e, [("document", with_fields(&mark, [("number", int(-1))]))]).canonical(),
    ] {
        assert_eq!(run.checked(&invalid, "file.document.save", &args), (M6H_E_INVALID_ARGUMENT, 0));
    }
    assert_eq!(
        run.checked(&e.canonical(), "file.document.close", &with_fields(&args, [("document", string("untitled-2"))])),
        (M6H_E_INVALID_ARGUMENT, 0)
    );
    assert_eq!(run.checked(&e.canonical(), "session.undo", &json::object([])), (M6H_E_INVALID_ARGUMENT, 0));
    let exit = run.expect("app.exit", &args);
    let mut list = field(&exit, "unsaved").as_array().unwrap().to_vec();
    list.reverse();
    for bad in [list.clone(), vec![list[0].clone(); 2], vec![mark]] {
        let invalid = with_fields(&exit, [("unsaved", Value::Array(bad))]);
        assert_eq!(run.checked(&invalid.canonical(), "app.exit", &json::object([])), (M6H_E_INVALID_ARGUMENT, 0));
    }
    assert_eq!(run.observed(), before);
}

#[test]
fn jobs_use_the_text_at_admission_even_when_edited_before_the_first_pump() {
    let run = Run::open("snapshots");
    let folder = run.docs();
    let id = run.script("// original");
    let first = run.document(&id);
    let (command, job) = run.send("file.document.compile", args([("document", &id)]));
    assert_ne!(job, 0);
    run.edit(&id, "// different");
    let receipt = run.ended(&command);
    assert_eq!(field(&receipt, "opening"), field(&first, "opening"));
    let value = run.result(&receipt);
    assert_eq!(field(&run.answer(), "opening"), field(&first, "opening"));
    for key in ["sha256", "edit"] {
        assert_eq!(field(&value, key), field(&first, key));
    }
    let dest = format!("{folder}/before.c600log");
    let export = args([("format", "c600log"), ("destination", &dest), ("history", "session")]);
    let expected = run.expect("file.log.export", &export);
    let (code, job) = run.checked(&expected.canonical(), "file.log.export", &export);
    run.ok(code);
    assert_ne!(job, 0);
    let command = word(&run.answer(), "command");
    run.edit(&id, "// later");
    run.ended(&command);
    let log = std::fs::read_to_string(run.docs.join("before.c600log")).unwrap();
    assert!(log.contains("// different") && !log.contains("// later"), "wrong export");
}

/// Block the actual call, including its exclusive handle borrow. The edit must return through
/// its own buffer before the blocked call is released. No shared m6h_answer access here.
#[test]
fn an_edit_never_waits_for_a_save_an_export_or_an_exit() {
    use c600_session::documents::{on_points, Point};
    use std::sync::mpsc::channel;
    let run = Run::open("nonblocking");
    let folder = run.docs();
    let id = run.script("// accepted");
    let save = args([("document", &id)]);
    let dest = format!("{folder}/owned.6cs");
    run.done("file.document.save_as", with_fields(&save, [("destination", string(&dest))]));
    run.edit(&id, "// unsaved");
    let export =
        args([("format", "c600log"), ("history", "session"), ("destination", &format!("{folder}/log.c600log"))]);
    for (row, args, stop) in [
        ("file.document.save", save.clone(), Point::Taken),
        ("file.log.export", export, Point::Placed),
        ("app.exit", json::object([]), Point::Taken),
    ] {
        let opening = field(&run.documents(), "opening");
        let mark = run.expect("file.document.save", &save).canonical();
        let expect = run.expect(row, &args).canonical();
        let address = run.host as usize;
        let (go, start) = channel();
        let (give, take) = channel();
        let edit = std::thread::spawn(move || {
            start.recv_timeout(Duration::from_secs(15)).unwrap();
            let mut size = 0;
            let mut bytes = [0; 1024];
            // SAFETY: the main thread holds invoke_on open and owns the handle for this entire attempt.
            let code = unsafe {
                m6h_edit_document_on(
                    address as *mut ShellHost,
                    mark.as_ptr(),
                    mark.len(),
                    b"X".as_ptr(),
                    1,
                    bytes.as_mut_ptr(),
                    1024,
                    &mut size,
                )
            };
            give.send((code, json::parse(&bytes[..size as usize - 1]).unwrap())).unwrap();
        });
        let seen = std::rc::Rc::new(std::cell::Cell::new(false));
        let called = seen.clone();
        on_points(Some(Box::new(move |at| {
            if at == stop && !called.replace(true) {
                go.send(()).unwrap();
                let answer = take.recv_timeout(Duration::from_secs(5)).expect("an edit waited for disk");
                assert_eq!(
                    answer,
                    (M6H_OK, json::object([("code", string("KN7:busy.lane_full")), ("opening", opening.clone())]))
                );
            }
            true
        })));
        let (code, job) = run.checked(&expect, row, &args);
        on_points(None);
        run.ok(code);
        assert!(seen.get(), "{row}");
        edit.join().unwrap();
        if job != 0 {
            run.ended(&word(&run.answer(), "command"));
        }
        assert_eq!(word(&run.document(&id), "contents"), "// unsaved");
    }
}

#[test]
fn posted_document_keys_require_the_original_target() {
    use c600_input::{Arg, BindingSpec, RoutingClass};
    let run = Run::open("posted-mark");
    let chord = "Ctrl+Shift+KeyQ";
    run.reopen_with(
        || (),
        |turns| {
            let mut specs = turns.bindings().to_vec();
            specs.push(BindingSpec::new(
                &[chord],
                RoutingClass::Global,
                "file.document.close",
                vec![("document", Arg::Fixed(string("untitled-1"))), ("discard", Arg::Fixed(truth(true)))],
            ));
            turns.rebind(specs).unwrap();
        },
    );
    let id = run.script("// first");
    let bind = || {
        let mark = run.expect("file.document.close", &args([("document", &id)])).canonical();
        run.ok(unsafe { m6h_bind_document_on(run.host, mark.as_ptr(), mark.len()) });
        assert_eq!(run.answer().canonical(), mark);
    };
    let post = || {
        let mut ticket = 0;
        let mut answer = M6hKeyAnswer::default();
        unsafe {
            run.ok(m6h_key_post(run.host, chord.as_ptr(), chord.len(), 0, 0, 0, 0, &mut ticket));
            run.ok(m6h_key_drain(run.host));
            run.ok(m6h_key_poll(run.host, &mut answer));
            assert_eq!(ticket, answer.ticket);
            // The router holds a refused key as any other.
            run.ok(m6h_key_up(run.host, chord.as_ptr(), chord.len()));
        }
        answer.code
    };
    let before = run.observed();
    assert_eq!(post(), M6H_E_INVALID_ARGUMENT);
    assert_eq!(run.observed(), before);
    bind();
    run.edit(&id, "// newer");
    let before = run.observed();
    assert_eq!(post(), M6H_E_INVALID_ARGUMENT);
    assert!(run.error().contains("KN5:stale.revision_changed"));
    assert_eq!(run.observed(), before);
    bind();
    assert_eq!(post(), M6H_OK);
    assert!(run.listed().is_empty());
}

/// The rulings on the read of 6f44c51f, 5: an exit that is refused names every unsaved document, as its expectation does, and
/// that list with the answer's opening is the next expectation.
#[test]
fn a_refused_exit_names_what_is_unsaved_now() {
    let run = Run::open("exit-list");
    let none = json::object([]);
    let first = run.expect("app.exit", &none);
    assert_eq!(field(&first, "unsaved"), Value::Array(Vec::new()));
    run.script("// one");
    run.script("// two");
    assert_eq!(run.checked(&first.canonical(), "app.exit", &none), (M6H_OK, 0));
    let refused = run.answer();
    let now = run.expect("app.exit", &none);
    assert_eq!(field(&refused, "current"), field(&now, "unsaved"));
    assert_eq!(field(&refused, "current").as_array().map(|list| list.len()), Some(2));
    let next = json::object([("opening", field(&refused, "opening")), ("unsaved", field(&refused, "current"))]);
    assert_eq!(next, now);
    // The other way round: what was unsaved is not any more.
    for id in ["untitled-1", "untitled-2"] {
        run.done("file.document.close", with_fields(&args([("document", id)]), [("discard", truth(true))]));
    }
    assert_eq!(run.checked(&next.canonical(), "app.exit", &none), (M6H_OK, 0));
    assert_eq!(field(&run.answer(), "current"), Value::Array(Vec::new()));
}

/// Ruling 6: a key that is bound to a document row goes the router's way first. A text field takes what it takes of any key,
/// a repeat does not fire, a refused key closes the prefix that led to it, and only a key that would send its row is
/// compared with the mark.
#[test]
fn a_document_key_goes_through_the_router_first() {
    use c600_input::{Arg, BindingSpec, RoutingClass};
    let run = Run::open("key-order");
    run.reopen_with(
        || (),
        |turns| {
            let mut specs = turns.bindings().to_vec();
            for keys in [&["Ctrl+KeyC"][..], &["Ctrl+Shift+KeyU", "KeyQ"][..]] {
                specs.push(BindingSpec::new(
                    keys,
                    RoutingClass::Global,
                    "file.document.close",
                    vec![("document", Arg::Fixed(string("untitled-1"))), ("discard", Arg::Fixed(truth(true)))],
                ));
            }
            turns.rebind(specs).unwrap();
        },
    );
    let id = run.script("// held");
    let down = |chord: &str, repeat: i32| {
        let mut key = M6hKey::default();
        // SAFETY: a live handle, readable bytes and a writable row.
        let code = unsafe { m6h_key_down(run.host, chord.as_ptr(), chord.len(), repeat as _, &mut key) };
        (code, key.press)
    };
    // SAFETY: a live handle and readable bytes.
    let up = |chord: &str| run.ok(unsafe { m6h_key_up(run.host, chord.as_ptr(), chord.len()) });
    let before = run.observed();

    // No mark is bound, so a key that reaches the row is refused.
    run.ok(unsafe { m6h_set_focus(run.host, M6H_FOCUS_TEXT) });
    assert_eq!(down("Ctrl+KeyC", 0), (M6H_OK, M6H_PRESS_NONE), "a text field copies");
    up("Ctrl+KeyC");
    run.ok(unsafe { m6h_set_focus(run.host, M6H_FOCUS_PUZZLE) });
    assert_eq!(down("Ctrl+KeyC", 1), (M6H_OK, M6H_PRESS_NONE), "a repeat of a key that nobody holds");
    assert_eq!(down("Ctrl+KeyC", 0).0, M6H_E_INVALID_ARGUMENT);
    assert_eq!(down("Ctrl+KeyC", 1), (M6H_OK, M6H_PRESS_NONE), "a repeat does not fire");
    up("Ctrl+KeyC");

    // The refused call closed the prefix: the next key is its own again.
    assert_eq!(down("Ctrl+Shift+KeyU", 0), (M6H_OK, M6H_PRESS_NONE));
    up("Ctrl+Shift+KeyU");
    assert_eq!(down("KeyQ", 0).0, M6H_E_INVALID_ARGUMENT);
    up("KeyQ");
    assert_eq!(run.observed(), before);
    run.press();

    // With its mark the same keys close the document.
    let mark = run.expect("file.document.close", &args([("document", &id)])).canonical();
    run.ok(unsafe { m6h_bind_document_on(run.host, mark.as_ptr(), mark.len()) });
    for chord in ["Ctrl+Shift+KeyU", "KeyQ"] {
        assert_eq!(down(chord, 0).0, M6H_OK, "{}", run.error());
        up(chord);
    }
    assert!(run.listed().is_empty());
}

/// Ruling 9: a Save As and an export that the window sends onto a file that is there, and that the document does not have,
/// write nothing and say so. With `replace` they write. A file that another document has stays refused, a row without an
/// expectation has its own meaning, and the document's own file is no question.
#[test]
fn a_file_that_is_there_is_replaced_only_when_the_expectation_says_so() {
    let run = Run::open("exists");
    let folder = run.docs();
    let (id, other) = (run.script("// new"), run.script("// other"));
    let at = |name: &str| format!("{folder}/{name}");
    let save_as = |id: &str, name: &str| args([("document", id), ("destination", &at(name))]);
    let export = |name: &str| args([("format", "c600log"), ("history", "session"), ("destination", &at(name))]);
    let record = |name: &str| {
        let of = json::object([("entry", Value::Null), ("solve", Value::Int(0))]);
        with_fields(&args([("destination", &at(name))]), [("record", of), ("words", truth(false))])
    };
    let turns = json::parse(br#"{"confirm": true, "name": "m", "word": {"recipe": [{"kind": "word", "moves": [1, 2]}]}}"#);
    run.done("macro.save", turns.unwrap());
    let certificate = |name: &str| {
        let of = json::object([("record", string("macro/m")), ("version", int(1))]);
        with_fields(&args([("destination", &at(name))]), [("macro", of)])
    };
    run.done("file.document.save_as", save_as(&other, "held.6cs"));
    run.done("file.log.export", export("held.c600log"));
    run.done("file.document.open", args([("file", &at("held.c600log"))]));
    let replacing = |row: &str, given: &Value| with_fields(&run.expect(row, given), [("replace", truth(true))]);
    let send = |expect: &Value, row: &str, given: &Value| {
        let (code, job) = run.checked(&expect.canonical(), row, given);
        run.ok(code);
        (run.answer(), job)
    };
    for (row, there, held, given) in [
        ("file.document.save_as", "there.6cs", "held.6cs", &save_as as &dyn Fn(&str, &str) -> Value),
        ("file.document.save_as", "there.c600log", "held.c600log", &save_as),
        ("file.log.export", "export.c600log", "held.c600log", &|_, name| export(name)),
        ("file.solve.record.export", "record.json", "held.6cs", &|_, name| record(name)),
        ("file.certificate.export", "certificate.json", "held.6cs", &|_, name| certificate(name)),
    ] {
        let id = if there == "there.c600log" { "session" } else { id.as_str() };
        std::fs::write(run.docs.join(there), "there").unwrap();
        let files = image(&run.docs);
        let asked = given(id, there);
        let (answer, job) = send(&run.expect(row, &asked), row, &asked);
        let what = format!("{row} {there}: {}", answer.canonical());
        assert_eq!((job, field(&answer, "exists")), (0, truth(true)), "{what}");
        assert_eq!(word(&answer, "status/name"), "refused", "{what}");
        assert_eq!(word(&answer, "status/error/code"), "KN5:input.confirmation_required", "{what}");
        assert!(image(&run.docs) == files, "{what}");

        // The name of another open document stays refused, and there is nothing to ask.
        for replace in [false, true] {
            let taken = given(id, held);
            let expect = if replace { replacing(row, &taken) } else { run.expect(row, &taken) };
            let (answer, job) = send(&expect, row, &taken);
            let what = format!("{row} {held}, replace: {replace}: {}", answer.canonical());
            assert_eq!((job, answer.get("exists")), (0, None), "{what}");
            assert_eq!(word(&answer, "status/error/code"), "KN5:input.argument_form", "{what}");
            assert!(image(&run.docs) == files, "{what}");
        }

        let (answer, _) = send(&replacing(row, &asked), row, &asked);
        assert_eq!(answer.get("exists"), None, "{}", answer.canonical());
        let receipt = run.ended(&word(&answer, "command"));
        assert_eq!(field(&receipt, "code"), Value::Null, "{}", receipt.canonical());
        assert_ne!(std::fs::read(run.docs.join(there)).unwrap(), b"there", "{row}");
        if row == "file.document.save_as" {
            // It is the document's own file now.
            let (answer, _) = send(&run.expect(row, &asked), row, &asked);
            assert_eq!(answer.get("exists"), None, "{}", answer.canonical());
            assert_eq!(field(&run.ended(&word(&answer, "command")), "code"), Value::Null);
        }
    }

    // A program and a typed command keep the row's meaning.
    std::fs::write(run.docs.join("export.c600log"), "there").unwrap();
    run.done("file.log.export", export("export.c600log"));
    assert_ne!(std::fs::read(run.docs.join("export.c600log")).unwrap(), b"there");

    // Only the rows above know the word, and only as `true`.
    let before = run.observed();
    let (mark, given) = (run.expect("file.document.save", &args([("document", &id)])), save_as(&id, "there.6cs"));
    for (row, given, replace) in [
        ("file.document.save_as", &given, truth(false)),
        ("file.document.save_as", &given, Value::Null),
        ("file.document.save", &args([("document", &id)]), truth(true)),
        ("file.document.close", &args([("document", &id)]), truth(true)),
    ] {
        let expect = with_fields(&mark, [("replace", replace)]).canonical();
        assert_eq!(run.checked(&expect, row, given), (M6H_E_INVALID_ARGUMENT, 0), "{row}: {expect}");
    }
    for (row, given) in [("file.log.check", args([("file", &at("held.c600log"))])), ("app.exit", json::object([]))] {
        let expect = replacing(row, &given).canonical();
        assert_eq!(run.checked(&expect, row, &given), (M6H_E_INVALID_ARGUMENT, 0), "{row}: {expect}");
    }
    let bound = replacing("file.document.save", &args([("document", &id)])).canonical();
    assert_eq!(unsafe { m6h_bind_document_on(run.host, bound.as_ptr(), bound.len()) }, M6H_E_INVALID_ARGUMENT);
    assert_eq!(run.observed(), before);
}

/// Never: an export leaves the solve's closed locks behind without a word. Its result says how many there are. For a window
/// that asks the solver first it writes nothing until they agreed; a yes to a file that is there is none to this, nor the
/// other way round. A log keeps the locks, and there is nothing to ask or say. Only an export knows the word.
#[test]
fn an_export_says_or_asks_about_the_closed_locks_that_it_leaves_behind() {
    let run = Run::open("closed_locks");
    let folder = run.docs();
    run.press();
    let list = |places: &[i64]| Value::Array(places.iter().copied().map(Value::Int).collect());
    let holds = [("groups", list(&[])), ("orbits", list(&[])), ("pieces", list(&[])), ("places", list(&[7]))];
    let layer = [("holds", json::object(holds)), ("name", string("Cross")), ("on", truth(true))];
    run.done("protection.layer.save", json::object(layer));
    let export = |format: &str| {
        let at = format!("{folder}/solve.{format}");
        args([("format", format), ("history", "session"), ("destination", &at)])
    };
    let row = "file.log.export";
    let send = |format: &str, says: &[(&'static str, bool)]| {
        let given = export(format);
        let says = says.iter().map(|(what, yes)| (*what, truth(*yes)));
        let expect = says.fold(run.expect(row, &given), |expect, says| with_fields(&expect, [says]));
        let (code, job) = run.checked(&expect.canonical(), row, &given);
        run.ok(code);
        let answer = run.answer();
        let asks = ["closed_locks", "exists"].map(|what| answer.get(what).cloned());
        if job == 0 {
            assert_eq!(word(&answer, "status/error/code"), "KN5:input.confirmation_required", "{}", answer.canonical());
            return Err(asks);
        }
        assert_eq!(asks, [None, None]);
        let receipt = run.ended(&word(&answer, "command"));
        assert_eq!(field(&receipt, "code"), Value::Null, "{}", receipt.canonical());
        assert!(run.docs.join(format!("solve.{format}")).is_file());
        Ok(run.result(&receipt).get("closed_locks").cloned())
    };
    let (ask, agreed, goes) = (("without_locks", false), ("without_locks", true), ("replace", true));
    let (locks, there) = (Err([Some(Value::Int(1)), None]), Err([None, Some(truth(true))]));
    let files = image(&run.docs);
    assert_eq!(send("c600", &[ask]), locks);
    assert_eq!(send("c600", &[goes, ask]), locks);
    assert!(image(&run.docs) == files);
    assert_eq!(send("c600", &[]), Ok(Some(Value::Int(1))));
    assert_eq!(send("c600", &[ask]), there);
    assert_eq!(send("c600", &[agreed]), there);
    assert_eq!(send("c600", &[goes, ask]), locks);
    assert_eq!(send("c600", &[goes, agreed]), Ok(Some(Value::Int(1))));
    assert_eq!(send("c600log", &[ask]), Ok(None));
    for (row, given, yes) in [
        (row, export("c600"), Value::Null),
        ("file.log.check", args([("file", &format!("{folder}/solve.c600"))]), truth(true)),
    ] {
        let expect = with_fields(&run.expect(row, &given), [("without_locks", yes)]).canonical();
        assert_eq!(run.checked(&expect, row, &given), (M6H_E_INVALID_ARGUMENT, 0), "{row}: {expect}");
    }
}

/// K2 P4: the readings of the solve (`readings.rs`) through the C interface change no file, receipt, job or revision, name
/// the present opening, and fail with a code where no reading is: a session that is closed has no empty history.
#[test]
fn a_reading_of_the_solve_changes_nothing_and_a_closed_one_has_none() {
    let run = Run::open("readings");
    run.press();
    run.press();
    // SAFETY: a live handle and readable bytes.
    let ask = |request: &str| unsafe { m6h_solve_read(run.host, request.as_ptr(), request.len()) };
    let page = r#"{"read":"history.page","history":"moves","limit":1,"before":null,"at":null}"#;
    let (before, files) = (run.observed(), image(&run.root));
    let library = r#"{"read":"macro.library","limit":5,"after":null,"at":null}"#;
    for request in [page, library, r#"{"read":"macro.selected"}"#, r#"{"read":"draft.phases"}"#] {
        run.ok(ask(request));
        let answer = run.answer();
        assert_eq!(field(&answer, "refused"), Value::Null, "{request}");
        assert_eq!(field(&answer, "request"), json::parse(request.as_bytes()).unwrap());
        for (at, of) in [("opening", "opening"), ("revision/session", "session"), ("revision/epoch", "epoch")] {
            assert_eq!(field(&answer, at), field(&before.0, of), "{request}: {at}");
        }
        assert_eq!(run.observed(), before, "{request}");
        assert!(image(&run.root) == files, "{request} changed the folder");
    }
    run.ok(ask(page));
    let first = run.answer();
    let entry = field(&first, "value/entries").as_array().unwrap()[0].clone();
    assert_eq!((field(&entry, "entry"), field(&first, "value/next")), (int(2), int(2)));
    let action = json::object([
        ("read", string("history.action")),
        ("history", string("moves")),
        ("at", field(&first, "reading")),
        ("entry", int(1)),
        ("action", string("rollback")),
    ]);
    run.ok(ask(&action.canonical()));
    assert_eq!(field(&run.answer(), "value/args/hint/target"), int(1));
    assert_eq!(run.observed(), before);
    assert!(image(&run.root) == files);

    // A turn in between: the action that was asked for on the page before it is refused, and nothing is done.
    run.press();
    run.ok(ask(&action.canonical()));
    let stale = run.answer();
    assert_eq!(
        (field(&stale, "value"), word(&stale, "refused/code")),
        (Value::Null, "KN5:stale.revision_changed".into())
    );

    assert_eq!(ask("{}"), M6H_E_INVALID_ARGUMENT);
    assert_eq!(run.answer(), stale, "a request that is none leaves the answer before it");
    let mut pass = 0;
    // SAFETY: a live handle and a writable flag.
    run.ok(unsafe { m6h_close_session(run.host, 0, &mut pass) });
    assert_eq!(ask(page), M6H_E_SESSION);
    assert!(!run.error().is_empty());
}

/// K2 SM-04: the turn that finishes the puzzle says so on its own receipt and on no other: also when the next turn comes
/// before any frame, when only the reopening tells that its write landed, and after further reopenings. So does the turn
/// after which every member of a block of the solver stands right (K2 P5-H).
#[test]
fn a_finished_puzzle_is_told_once_on_its_receipt() {
    let run = Run::open("finished");
    let file = format!("{}/a.c600log", run.docs());
    let told = |receipt: &Value| field(receipt, "moments").as_array().expect("a list").to_vec();
    let all = || run.receipts().iter().flat_map(told).collect::<Vec<_>>();
    let complete = || {
        let request = r#"{"after":null,"at":null,"limit":0,"read":"solve.completion"}"#;
        // SAFETY: a live handle and readable bytes.
        run.ok(unsafe { m6h_solve_read(run.host, request.as_ptr(), request.len()) });
        let answer = run.answer();
        assert_eq!(field(&answer, "revision/digest"), run.state());
        (field(&answer, "value/facts/complete") == truth(true), field(&answer, "value/moments"))
    };
    // The same key turns the same cap by the same rotation, so a few presses more bring everything home.
    let key = || {
        let (chord, mut key) = ("KeyJ", M6hKey::default());
        // SAFETY: a live handle, readable bytes and a writable row.
        unsafe {
            let code = m6h_key_down(run.host, chord.as_ptr(), chord.len(), 0, &mut key);
            m6h_key_up(run.host, chord.as_ptr(), chord.len());
            code
        }
    };
    run.press();
    run.done("file.log.export", args([("history", "session"), ("format", "c600log"), ("destination", &file)]));
    let import = || {
        let checked = run.done("file.log.check", args([("file", &file)]));
        let sha256 = word(&run.result(&checked), "sha256");
        let checked = args([("file", &file), ("sha256", &sha256)]);
        run.done("file.log.import", json::object([("checked", checked), ("confirm", Value::Bool(true))]));
    };
    run.press();
    import();
    let page = r#"{"after":null,"at":null,"limit":3,"read":"solve.completion"}"#;
    // SAFETY: a live handle and readable bytes.
    run.ok(unsafe { m6h_solve_read(run.host, page.as_ptr(), page.len()) });
    let away = field(&run.answer(), "value/pieces").as_array().expect("a list").to_vec();
    let away = away.iter().map(|piece| field(piece, "piece")).collect();
    let block = [("positions", Value::Array(away)), ("mode", Value::String("exact".to_owned()))];
    run.done("block.add_home", json::object(block));
    let mut turns = 0;
    while !complete().0 {
        assert!(all().is_empty() && turns < 5);
        run.ok(key());
        turns += 1;
    }
    // Nothing was shown since, and another turn overtakes the one that finished it.
    run.ok(key());
    run.settle();
    let receipts = run.receipts();
    let last: Vec<_> = receipts.iter().rev().take(2).map(told).collect();
    let entry = field(&receipts[receipts.len() - 2], "after/head");
    assert_eq!((last[0].len(), all().len()), (0, last[1].len()));
    // The same turn brought the last pieces home and finished the orbits that the log had mixed (K2 hook 4).
    let names: Vec<_> = last[1].iter().map(|one| word(one, "moment")).collect();
    let orbits: Vec<_> = last[1].iter().filter_map(|one| field(one, "orbit").as_i64()).collect();
    assert_eq!((&*names[0], &**names.last().unwrap()), ("piece_placed", "complete"));
    assert_eq!(names[1], "block_joined");
    assert!(names[2..names.len() - 1].iter().all(|name| name == "orbit_finished") && orbits.is_sorted());
    assert_eq!(orbits.len(), names.len() - 3);
    let blocks: Vec<_> = last[1].iter().map(|one| field(one, "block")).filter(|block| *block != Value::Null).collect();
    assert_eq!(blocks, [Value::String("home".to_owned())]);
    assert!(!orbits.is_empty() && orbits.iter().all(|orbit| (0..35).contains(orbit)));
    for one in &last[1] {
        assert_eq!(string(&format!("e{}", field(one, "entry").as_i64().unwrap())), entry);
        assert_eq!(field(one, "left"), int(0));
    }
    assert_eq!(complete().1, Value::Array(last[1].clone()));

    // The write of the last turn lands, and the store does not say so.
    import();
    for _ in 1..turns {
        run.press();
    }
    let before = all();
    c600_session::command_store::fail_journal_sync(1, true);
    key();
    run.settle();
    assert_eq!(all(), before, "nothing is told while the write is uncertain");
    run.reopen(|| ());
    assert_eq!(all().len(), before.len() + last[1].len());
    assert_eq!(told(run.receipts().last().unwrap()), complete().1.as_array().unwrap());
    let after = all();
    run.reopen(|| ());
    run.press();
    assert_eq!(all(), after, "and not again");
}

/// K2: `file.macro.export`, `file.macro.check` and `file.macro.import` through the host C API: export asks before
/// overwriting an existing file (`exists: true`, then `replace: true`), check reports `new`/`same`/`conflict` and
/// local effects, import refuses conflicts until resolved via `leave_out`/`rename`, undoes in one step, and reopens.
#[test]
fn macro_set_export_check_import_and_overwrite_ask_through_host() {
    let a = Run::open("macro-export-a");
    let file = format!("{}/pack.c600macros", a.docs());
    let save = |run: &Run, name: &str, moves: &[i64]| {
        let word = json::object([(
            "recipe",
            Value::Array(vec![json::object([
                ("kind", string("word")),
                ("moves", Value::Array(moves.iter().map(|&n| int(n)).collect())),
            ])]),
        )]);
        run.done("macro.save", json::object([("confirm", truth(true)), ("name", string(name)), ("word", word)]));
    };
    save(&a, "alpha", &[1, 2]);
    save(&a, "beta", &[3, 4]);
    let set_note = json::object([
        ("macro", json::object([("record", string("macro/alpha")), ("version", int(1))])),
        (
            "metadata",
            json::object([
                ("note", string("keep this")),
                ("tile", json::object([("colour", int(2)), ("lit", int(9))])),
            ]),
        ),
    ]);
    a.done("macro.metadata.set", set_note);

    let export_args = json::object([
        ("destination", string(&file)),
        (
            "macros",
            Value::Array(vec![
                json::object([("record", string("macro/alpha")), ("version", int(1))]),
                json::object([("record", string("macro/beta")), ("version", int(1))]),
            ]),
        ),
    ]);
    // First export succeeds.
    let exp = a.done("file.macro.export", export_args.clone());
    assert_eq!(word(&a.result(&exp), "format"), "c600-macro-set");
    assert_eq!(field(&a.result(&exp), "macros"), int(2));

    // Exporting again onto the existing file asks first (`exists: true`), then overwrites with `replace: true`.
    let expect = a.expect("file.macro.export", &export_args);
    let (code, _) = a.checked(&expect.canonical(), "file.macro.export", &export_args);
    a.ok(code);
    let asked = a.answer();
    assert_eq!(word(&asked, "status/name"), "refused");
    assert_eq!(word(&asked, "status/error/code"), "KN5:input.confirmation_required");
    assert_eq!(field(&asked, "exists"), truth(true));

    let replace = with_fields(&expect, [("replace", truth(true))]);
    let (code, _) = a.checked(&replace.canonical(), "file.macro.export", &export_args);
    a.ok(code);
    let replaced = a.ended(&word(&a.answer(), "command"));
    assert_eq!(word(&replaced, "outcome"), "no_effect");

    // Another solve checks and imports from the same file.
    let b = Run::open("macro-import-b");
    let dst = b.docs.join("pack.c600macros");
    std::fs::copy(a.docs.join("pack.c600macros"), &dst).unwrap();
    let b_file = format!("{}/pack.c600macros", b.docs());
    save(&b, "beta", &[5, 6]);

    let chk = b.done("file.macro.check", args([("file", &b_file)]));
    let ans = b.result(&chk);
    assert_eq!(field(&ans, "passed"), truth(true));
    let rows = field(&ans, "macros").as_array().unwrap().to_vec();
    assert_eq!(rows.len(), 2);
    assert_eq!((word(&rows[0], "name"), word(&rows[0], "action")), ("alpha".into(), "new".into()));
    assert_eq!((word(&rows[1], "name"), word(&rows[1], "action")), ("beta".into(), "conflict".into()));

    let checked = json::object([
        ("check", field(&ans, "check")),
        ("file", string(&b_file)),
        ("sha256", string(&word(&ans, "sha256"))),
    ]);
    // Conflict refuses import until resolved.
    let (code, _) =
        b.refused("file.macro.import", json::object([("checked", checked.clone()), ("confirm", truth(true))]));
    assert_eq!(code, "KN5:input.saved_set_exists");

    // Resolve conflict by renaming `beta` -> `beta_in` and import in one undoable step.
    let imp_args = json::object([
        ("checked", checked),
        ("confirm", truth(true)),
        ("rename", json::object([("beta", string("beta_in"))])),
    ]);
    let imp = b.done("file.macro.import", imp_args);
    let undo_hint = field(&imp, "history/desk/undo");

    // One undo removes both imported macros; redo puts both back; reopen replays identically.
    let undone = b.done("desk.undo", json::object([("hint", undo_hint)]));
    let redo_hint = field(&undone, "history/desk/redo");
    b.done("desk.redo", json::object([("hint", redo_hint)]));
    b.reopen(|| ());
    // After reopen, grant the docs folder again and verify checking reports `alpha` as `same`.
    let b_file = format!("{}/pack.c600macros", b.docs());
    let chk2 = b.done("file.macro.check", args([("file", &b_file)]));
    let rows2 = field(&b.result(&chk2), "macros").as_array().unwrap().to_vec();
    assert_eq!((word(&rows2[0], "name"), word(&rows2[0], "action")), ("alpha".into(), "same".into()));
}

/// Repair #7: `file.macro.export` via `m6h_invoke` (without an expectation) still refuses to overwrite an existing
/// destination with `KN5:input.confirmation_required` and `exists: true`, while `m6h_invoke_on` with `replace: true`
/// overwrites, and other file rows (`file.log.export`) keep their existing behavior.
#[test]
fn repair_7_macro_export_without_expectation_refuses_overwrite() {
    let a = Run::open("macro-export-no-expect");
    let file = format!("{}/pack.c600macros", a.docs());
    let word_val = json::object([(
        "recipe",
        Value::Array(vec![json::object([("kind", string("word")), ("moves", Value::Array(vec![int(1), int(2)]))])]),
    )]);
    a.done("macro.save", json::object([("confirm", truth(true)), ("name", string("alpha")), ("word", word_val)]));
    let export_args = json::object([
        ("destination", string(&file)),
        ("macros", Value::Array(vec![json::object([("record", string("macro/alpha")), ("version", int(1))])])),
    ]);

    // First export via plain `m6h_invoke` succeeds.
    a.done("file.macro.export", export_args.clone());
    let first_bytes = std::fs::read(a.docs.join("pack.c600macros")).unwrap();

    // Second export via plain `m6h_invoke` (no expectation) MUST be refused with `exists: true` and not overwrite.
    let _ = a.send("file.macro.export", export_args);
    let asked = a.answer();
    assert_eq!(word(&asked, "status/name"), "refused", "plain m6h_invoke must refuse overwrite: {asked:?}");
    assert_eq!(word(&asked, "status/error/code"), "KN5:input.confirmation_required");
    assert_eq!(field(&asked, "exists"), truth(true));
    assert_eq!(std::fs::read(a.docs.join("pack.c600macros")).unwrap(), first_bytes);

    // Other file rows (`file.log.export`) via plain `m6h_invoke` still overwrite as before.
    let log_file = format!("{}/out.c600log", a.docs());
    let log_args = args([("destination", &log_file), ("format", "c600log"), ("history", "session")]);
    a.done("file.log.export", log_args.clone());
    a.done("file.log.export", log_args);
}

// ----- D1: a save whose selection may not last, and a folder that confirms nothing -----
//
// What must never happen, with the test that shows it:
// - a save is refused until the program is started again, because an earlier one did not know whether its selection stays:
//   `a_save_after_an_uncertain_one_goes_through_and_changes_no_open_text`;
// - an open text is changed, doubled or closed by reading that selection again: the same test;
// - what does not read then is dropped in silence, or the next saves do not say why:
//   `what_does_not_read_after_an_uncertain_save_is_told_until_it_reads`, for an opening as well;
// - a file is told as saved without the words that its folder could not confirm it, or with them where it could:
//   `a_save_tells_that_its_folder_could_not_confirm_it`.

/// Until it is dropped, the syncs of this thread for the folder `of` and what is in it end as `answer` says.
struct Syncs;

impl Syncs {
    fn of(of: &Path, answer: impl Fn() -> Option<std::io::Error> + 'static) -> Syncs {
        let of = std::fs::canonicalize(of).expect("the folder");
        c600_session::documents::on_sync_directory(Some(Box::new(move |at| {
            let within = std::fs::canonicalize(at).is_ok_and(|at| at.starts_with(&of));
            within.then(&answer).flatten().map(Err)
        })));
        Syncs
    }

    /// The sync fails that comes after the selection of the session's texts got its name.
    fn after_the_selection(run: &Run, then: impl Fn() + 'static) -> Syncs {
        let selected = run.session.join(SAVES).join("recovery.json");
        assert!(!selected.exists(), "the first selection");
        Syncs::of(&run.session.join(SAVES), move || {
            selected.exists().then(|| {
                then();
                std::io::Error::other("a test's folder does not sync")
            })
        })
    }
}

impl Drop for Syncs {
    fn drop(&mut self) {
        c600_session::documents::on_sync_directory(None);
    }
}

/// The three rows that save the session, each with a file of its own where it takes one.
fn session_saves(folder: &str, number: usize) -> [(&'static str, Value); 3] {
    let copy = format!("{folder}/copy-{number}.c600log");
    [
        ("file.document.save", args([("document", "session")])),
        ("file.document.save_as", args([("destination", &copy), ("document", "session")])),
        ("app.exit", json::object([])),
    ]
}

const FATE: &str = "KN5:unknown_outcome.commit_fate";

#[test]
fn a_save_after_an_uncertain_one_goes_through_and_changes_no_open_text() {
    for row in 0..3 {
        let run = Run::open(&format!("uncertain-{row}"));
        std::fs::create_dir_all(run.session.join(SAVES)).expect("the saves");
        let folder = run.docs();
        let (id, other) = (run.script("// typed\n"), run.script("// another\n"));
        let open = |run: &Run| (run.listed(), field(&run.document(&id), "contents"), field(&run.documents(), "active"));
        let before = open(&run);
        let failing = Syncs::after_the_selection(&run, || ());
        let (name, given) = session_saves(&folder, 1)[row].clone();
        let receipt = run.invoke(name, given);
        assert_eq!(word(&receipt, "code"), FATE, "{name}: {}", receipt.canonical());
        drop(failing);
        assert_eq!(open(&run), before, "{name}: the texts on the screen");
        assert_eq!(field(&run.documents(), "drafts/unread"), Value::Null, "{name}: the selection was read again");

        // What is typed after it is what the next save keeps.
        run.edit(&id, "// typed since\n");
        let (name, given) = session_saves(&folder, 2)[row].clone();
        run.done(name, given);
        assert_eq!(run.listed().len(), 2, "{name}");

        // Another opening of what is on the disk by now has both texts, each once.
        let again = Run::open(&format!("uncertain-{row}-again"));
        again.reopen(|| {
            std::fs::remove_dir_all(&again.session).expect("its own solve goes");
            copy_solve(&run.session, &again.session);
        });
        let mut texts: Vec<_> =
            again.listed().iter().map(|one| word(&again.document(&word(one, "document")), "contents")).collect();
        texts.sort();
        assert_eq!(texts, ["// another\n", "// typed since\n"], "{name}: {other}");
    }
}

/// The folder of an open solve, with a lock of its own.
fn copy_solve(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).expect("a folder");
    for entry in std::fs::read_dir(from).expect("the folder") {
        let entry = entry.expect("an entry");
        let at = to.join(entry.file_name());
        match entry.file_type().expect("its type") {
            kind if kind.is_dir() => copy_solve(&entry.path(), &at),
            _ if entry.file_name() == "lock" => std::fs::write(at, b"").expect("a lock"),
            _ => std::fs::copy(entry.path(), at).map(drop).expect("a file"),
        }
    }
}

#[test]
fn what_does_not_read_after_an_uncertain_save_is_told_until_it_reads() {
    let run = Run::open("uncertain-unread");
    let saves = run.session.join(SAVES);
    std::fs::create_dir_all(&saves).expect("the saves");
    let id = run.script("// typed\n");
    let before = run.listed();
    let (selected, aside) = (saves.join("recovery.json"), run.root.join("aside.json"));
    // The disk loses more than the sync: what is selected does not read any more either.
    let failing = Syncs::after_the_selection(&run, {
        let (selected, aside) = (selected.clone(), aside.clone());
        move || {
            if !aside.exists() {
                std::fs::copy(&selected, &aside).expect("a copy");
                std::fs::write(&selected, b"damaged").expect("the damage");
            }
        }
    });
    let save = || args([("document", "session")]);
    assert_eq!(word(&run.invoke("file.document.save", save()), "code"), FATE);
    drop(failing);
    let told = field(&run.documents(), "drafts/unread");
    assert_ne!(word(&told, "code"), FATE, "the reason why it does not read: {}", told.canonical());
    for row in ["file.document.save", "app.exit"] {
        let receipt = run.invoke(row, if row == "app.exit" { json::object([]) } else { save() });
        assert_eq!(
            (field(&receipt, "code"), field(&receipt, "message")),
            (field(&told, "code"), field(&told, "message"))
        );
        assert_eq!(field(&run.documents(), "drafts/unread"), told, "{row}");
    }
    assert_eq!(run.listed(), before);
    assert_eq!(std::fs::read(&selected).expect("the file"), b"damaged", "nothing is written over it");

    std::fs::copy(&aside, &selected).expect("it reads again");
    run.done("file.document.save", save());
    assert_eq!(field(&run.documents(), "drafts/unread"), Value::Null);
    assert_eq!((run.listed(), field(&run.document(&id), "contents")), (before, string("// typed\n")));

    // Another opening that does not read it says so too, and its texts come with the first save after it reads.
    let again = Run::open("uncertain-unread-again");
    let selected = again.session.join(SAVES).join("recovery.json");
    let mut good = Vec::new();
    again.reopen(|| {
        std::fs::remove_dir_all(&again.session).expect("its own solve goes");
        copy_solve(&run.session, &again.session);
        good = std::fs::read(&selected).expect("the selection");
        std::fs::write(&selected, b"damaged").expect("the damage");
    });
    let told = field(&again.documents(), "drafts/unread");
    let refused = again.refused("file.document.save", save());
    assert_eq!((word(&told, "code"), word(&told, "message")), refused);
    assert_eq!((again.listed(), std::fs::read(&selected).expect("the file")), (vec![], b"damaged".to_vec()));
    std::fs::write(&selected, good).expect("it reads again");
    again.done("file.document.save", save());
    assert_eq!(field(&again.documents(), "drafts/unread"), Value::Null);
    assert_eq!(field(&again.document(&id), "contents"), string("// typed\n"));
}

#[test]
fn a_save_tells_that_its_folder_could_not_confirm_it() {
    let run = Run::open("share");
    std::fs::create_dir_all(run.session.join(SAVES)).expect("the saves");
    let folder = run.docs();
    let id = run.script("// one\n");
    let words = "written and read back, but this place can not confirm that it is durable";
    // What a network folder answers.
    let share = || Some(std::io::Error::from_raw_os_error(if cfg!(windows) { 50 } else { 22 }));
    let file = format!("{folder}/a.6cs");
    for confirms in [false, true] {
        let on = (!confirms).then(|| Syncs::of(&run.root, share));
        run.edit(&id, if confirms { "// three\n" } else { "// two\n" });
        let mut rows = session_saves(&folder, confirms.into()).to_vec();
        if !confirms {
            rows.insert(0, ("file.document.save_as", args([("destination", &file), ("document", &id)])));
            rows.insert(1, ("file.document.save", args([("document", &id)])));
        } else {
            rows.insert(0, ("file.document.save", args([("document", &id)])));
        }
        for (row, given) in rows {
            let told = run.told(row, given.clone());
            let expected = (!confirms).then(|| string(words));
            assert_eq!(told.get("unconfirmed"), expected.as_ref(), "{row} {}: {}", given.canonical(), told.canonical());
            assert_eq!(field(&told, "dirty"), truth(false), "{row}: it is saved all the same");
        }
        drop(on);
    }
}
