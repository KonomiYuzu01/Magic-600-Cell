//! The calls for the pictures of a notebook ([`c600_shell_host::pictures`], package P7-H3) through the host's C interface, over
//! the bridge's C shim and the fake core.
//!
//! What must never happen, with the test that shows it:
//! - the picture of another notebook, of another version or of a closed notebook is shown:
//!   `only_the_picture_that_the_cell_has_is_shown`, `a_picture_of_a_notebook_that_was_closed_is_not_shown`;
//! - a picture is lost, or takes another one's place, because its notebook was edited or saved meanwhile:
//!   `a_picture_comes_in_whatever_happened_to_its_notebook`, `two_pictures_of_one_name_both_come_in`,
//!   `pictures_come_in_in_the_order_of_their_requests`;
//! - a name leads out of the notebook's folder: `no_name_leads_out_of_the_notebooks_folder`;
//! - a request is dropped without a word, or is answered twice: `a_full_queue_answers_every_request_once`,
//!   `a_session_that_ends_answers_what_was_asked`, `a_fault_beside_the_frame_is_an_answer`;
//! - the frame's thread waits for a picture: `a_full_queue_answers_every_request_once`, whose calls all come back while the
//!   worker is held;
//! - a refusal changes the notebook: `a_refusal_names_its_reason_and_changes_nothing`.

#[path = "../../tests/common/mod.rs"]
mod common;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::ptr;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use c600_digest::sha256_hex;
use c600_kernel::json::{self, Value};
use c600_render::FakeCore;
use c600_shell_host::pictures::*;
use c600_shell_host::preload::load_exact;
use c600_shell_host::results::*;
use c600_shell_host::services::*;
use c600_shell_host::turns::{Opening, Turns};
use c600_shell_host::*;
use common::support::SIZE;
use common::{functions, Shim};

const ARGUMENT: &str = "KN5:input.argument_form";
const STALE: &str = "KN5:stale.revision_changed";
const PATIENCE: Duration = Duration::from_secs(60);

fn checkout() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..")
}

fn path(path: &Path) -> String {
    path.to_str().expect("a UTF-8 path").to_owned()
}

fn menu() -> String {
    path(&checkout().join("research/jumbling/fixtures/wj-I_a.json"))
}

fn string(value: &str) -> Value {
    Value::String(value.to_owned())
}

fn object(fields: impl Iterator<Item = (&'static str, Value)>) -> Value {
    Value::Object(fields.map(|(name, value)| (name.to_owned(), value)).collect())
}

fn field(value: &Value, at: &str) -> Value {
    value.get(at).cloned().unwrap_or_else(|| panic!("no `{at}` in {}", value.canonical()))
}

fn word(value: &Value, at: &str) -> String {
    field(value, at).as_str().unwrap_or_else(|| panic!("`{at}` is no text in {}", value.canonical())).to_owned()
}

fn read(call: impl Fn(*mut u8, u32, &mut u32) -> i32) -> String {
    let mut size = 0u32;
    assert_eq!(call(ptr::null_mut(), 0, &mut size), M6H_E_INVALID_ARGUMENT);
    let mut buffer = vec![0u8; size as usize];
    assert_eq!(call(buffer.as_mut_ptr(), size, &mut size), M6H_OK);
    assert_eq!(buffer.pop(), Some(0));
    String::from_utf8(buffer).expect("UTF-8")
}

/// The bytes of a PNG as far as the program looks at them, each `n` its own.
fn png(n: u8) -> Vec<u8> {
    [b"\x89PNG\r\n\x1a\n".as_slice(), &[n; 40]].concat()
}

/// Every file below `folder` with its bytes.
fn files(folder: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut all = BTreeMap::new();
    for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
        let at = entry.path();
        if entry.file_type().unwrap().is_dir() {
            all.extend(files(&at));
        } else {
            all.insert(at.clone(), std::fs::read(&at).unwrap_or_default());
        }
    }
    all
}

/// An object of [`m6h_picture_new`] or [`m6h_picture_take`], freed at its end.
struct Picture(*mut M6hPicture);

impl Picture {
    fn new(bytes: &[u8]) -> Picture {
        let mut made = ptr::null_mut();
        // SAFETY: readable bytes and a writable output.
        assert_eq!(unsafe { m6h_picture_new(bytes.as_ptr(), bytes.len(), &mut made) }, M6H_OK);
        Picture(made)
    }

    fn bytes(&self) -> Vec<u8> {
        let (mut at, mut len) = (ptr::null(), 0);
        // SAFETY: a live object and writable outputs; its bytes stand until it is freed.
        unsafe {
            assert_eq!(m6h_picture_bytes(self.0, &mut at, &mut len), M6H_OK);
            std::slice::from_raw_parts(at, len).to_vec()
        }
    }
}

impl Drop for Picture {
    fn drop(&mut self) {
        // SAFETY: the object is not used again.
        unsafe { m6h_picture_free(self.0) }
    }
}

/// Holds the worker before each of its requests until the test lets one go.
struct Gate {
    go: Sender<()>,
    at: Receiver<()>,
}

impl Gate {
    /// Waits until the worker stands before its next request, so that it is done with the one before.
    fn reached(&self) {
        self.at.recv_timeout(PATIENCE).expect("the worker's next request");
    }

    /// Lets the worker do the request that it stands before.
    fn open(&self) {
        self.go.send(()).unwrap();
    }

    /// From now on nothing holds the worker.
    fn leave(self) {}
}

/// A host with a session of its own and an open folder of documents beside it.
struct Run {
    shim: *mut Shim,
    host: *mut ShellHost,
    session: PathBuf,
    docs: PathBuf,
    root: PathBuf,
    /// The documents' folder by the name that the documents have.
    folder: String,
}

impl Run {
    fn open(name: &str) -> Run {
        let mut run = Run::without_session(name);
        let (menu, folder) = (menu(), path(&run.session));
        // SAFETY: a live handle, readable bytes and 16 readable floats.
        unsafe {
            run.ok(m6h_open_session(
                run.host,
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
        run.open_docs();
        run
    }

    fn without_session(name: &str) -> Run {
        let root = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("p7h3-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let (session, docs) = (root.join("session"), root.join("docs"));
        std::fs::create_dir_all(&docs).expect("the documents' folder");
        let shim = Box::into_raw(Box::new(Shim { fake: FakeCore::on_surface(SIZE), pad: 0 }));
        let assets = path(&checkout().join("assets"));
        let mut host = ptr::null_mut();
        let camera = [0.0, 1.0, 0.0, 0.0, -1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0f32];
        let run = |host| Run { shim, host, session, docs, root, folder: String::new() };
        // SAFETY: the table is the shim's, the context a live shim, and bytes and floats are readable.
        unsafe {
            assert_eq!(m6h_create(&functions(), shim.cast(), assets.as_ptr(), assets.len(), &mut host), M6H_OK);
            let run = run(host);
            run.ok(m6h_set_viewport(host, SIZE.0, SIZE.1));
            run.ok(m6h_set_camera(host, camera.as_ptr()));
            run
        }
    }

    fn open_docs(&mut self) {
        let docs = path(&self.docs);
        // SAFETY: a live handle and readable bytes.
        self.ok(unsafe { m6h_open_folder(self.host, docs.as_ptr(), docs.len()) });
        self.folder = word(&self.answer(), "folder");
    }

    /// Closes the session, runs `between`, and opens it again from its journal.
    fn reopen(&mut self, between: impl FnOnce(&Run)) {
        // SAFETY: a live handle, used on this thread only and between calls.
        let host = unsafe { &mut *self.host };
        host.retire_session().expect("the session ends");
        between(self);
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
        self.open_docs();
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

    fn settle(&self) {
        for _ in 0..2 {
            // SAFETY: a live handle; the host uses the shim only inside its calls.
            unsafe {
                (*self.shim).fake.complete();
                self.ok(m6h_pump(self.host));
            }
        }
    }

    fn opening(&self) -> String {
        // SAFETY: a live handle.
        self.ok(unsafe { m6h_documents(self.host) });
        word(&self.answer(), "opening")
    }

    /// An open document with its text.
    fn document(&self, id: &str) -> Value {
        // SAFETY: a live handle and readable bytes.
        self.ok(unsafe { m6h_document(self.host, id.as_ptr(), id.len()) });
        self.answer()
    }

    /// The expectation of an edit or a row of the document `id`.
    fn expect(&self, id: &str) -> String {
        let told = self.document(id);
        let names = ["document", "number", "edit", "sha256", "file"];
        let of = Value::Object(names.map(|name| (name.to_owned(), field(&told, name))).into());
        json::object([("document", of), ("opening", string(&self.opening()))]).canonical()
    }

    /// The document that `row` names once it has ended, and whether it took effect.
    fn row<const N: usize>(&self, row: &str, expect: &str, args: [(&'static str, &str); N]) -> Value {
        let args = json::object(args.map(|(name, value)| (name, string(value)))).canonical();
        let mut job = 0;
        // SAFETY: a live handle, readable bytes and a writable job.
        self.ok(unsafe {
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
        });
        let command = word(&self.answer(), "command");
        let end = Instant::now() + PATIENCE;
        loop {
            self.ok(unsafe { m6h_receipts(self.host, 0, &mut 0) });
            let receipts = field(&self.answer(), "receipts").as_array().expect("a list").to_vec();
            if let Some(receipt) = receipts.iter().find(|receipt| field(receipt, "command") == string(&command)) {
                assert_eq!(field(receipt, "code"), Value::Null, "{}", receipt.canonical());
                return field(receipt, "document");
            }
            assert!(Instant::now() < end, "`{row}` does not end");
            self.settle();
        }
    }

    fn general(&self) -> String {
        json::object([("opening", string(&self.opening()))]).canonical()
    }

    /// A new notebook without a file: its id.
    fn notebook(&self) -> String {
        word(&self.row("file.document.new", &self.general(), [("kind", "notebook")]), "document")
    }

    fn save(&self, id: &str) {
        self.row("file.document.save", &self.expect(id), [("document", id)]);
    }

    /// Saves it as `name` in the documents' folder. It keeps its id.
    fn save_as(&self, id: &str, name: &str) {
        let file = format!("{}/{name}", self.folder);
        self.row("file.document.save_as", &self.expect(id), [("document", id), ("destination", &file)]);
    }

    fn open_file(&self, name: &str) -> String {
        let file = format!("{}/{name}", self.folder);
        word(&self.row("file.document.open", &self.general(), [("file", &file)]), "document")
    }

    fn close(&self, id: &str) {
        self.row("file.document.close", &self.expect(id), [("document", id)]);
    }

    fn text(&self, id: &str) -> String {
        word(&self.document(id), "contents")
    }

    fn edit(&self, id: &str, contents: &str) -> Value {
        let expect = self.expect(id);
        let reply = read(|buffer, capacity, size| unsafe {
            // SAFETY: a live handle and readable bytes; `read` gives the buffer its size.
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
        json::parse(reply.as_bytes()).expect("the answer is JSON")
    }

    /// The pictures that the cells of the notebook `id` name, in their order.
    fn cells(&self, id: &str) -> Vec<Value> {
        let book = json::parse(self.text(id).as_bytes()).expect("a notebook");
        let all = field(&book, "cells").as_array().expect("a list").to_vec();
        all.into_iter().filter(|cell| field(cell, "kind") == string("picture")).collect()
    }

    /// A request about the notebook `id` as it is now, with `more` of its own.
    fn request<const N: usize>(&self, id: &str, name: &str, more: [(&'static str, Value); N]) -> Value {
        let number = field(&self.document(id), "number");
        let all = [("opening", string(&self.opening())), ("document", string(id)), ("number", number)];
        object(all.into_iter().chain([("name", string(name))]).chain(more))
    }

    fn ask_read(&self, request: &Value) -> (i32, u64) {
        let (request, mut ticket) = (request.canonical(), 99);
        // SAFETY: a live handle, readable bytes and a writable ticket.
        let code = unsafe { m6h_picture_read(self.host, request.as_ptr(), request.len(), &mut ticket) };
        (code, ticket)
    }

    fn ask_add(&self, request: &Value, picture: *const M6hPicture) -> (i32, u64) {
        let (request, mut ticket) = (request.canonical(), 99);
        // SAFETY: a live handle, readable bytes, a live picture or null, and a writable ticket.
        let code = unsafe { m6h_picture_add(self.host, request.as_ptr(), request.len(), picture, &mut ticket) };
        (code, ticket)
    }

    /// Asks for the picture that the cell has.
    fn look(&self, id: &str, name: &str, sha256: &str) -> u64 {
        let (code, ticket) = self.ask_read(&self.request(id, name, [("sha256", string(sha256))]));
        self.ok(code);
        ticket
    }

    /// Asks for `bytes` to come into the notebook after the cell `after`, and frees the window's own object at once.
    fn put(&self, id: &str, name: &str, after: Option<&str>, bytes: &[u8]) -> u64 {
        let more = [("caption", string("A ring")), ("after", after.map_or(Value::Null, string))];
        let (code, ticket) = self.ask_add(&self.request(id, name, more), Picture::new(bytes).0);
        self.ok(code);
        ticket
    }

    fn take(&self) -> (Value, Option<Picture>) {
        let mut picture = ptr::dangling_mut();
        // SAFETY: a live handle and a writable output.
        self.ok(unsafe { m6h_picture_take(self.host, &mut picture) });
        (self.answer(), (!picture.is_null()).then_some(Picture(picture)))
    }

    /// The next answer, which is that of `ticket`.
    fn taken(&self, ticket: u64) -> (Value, Option<Picture>) {
        let end = Instant::now() + PATIENCE;
        loop {
            let (answer, picture) = self.take();
            if field(&answer, "ticket") == Value::Int(ticket as i64) {
                return (answer, picture);
            }
            assert_eq!(field(&answer, "ticket"), Value::Null, "{}", answer.canonical());
            assert_eq!(field(&answer, "waits"), Value::Bool(true), "the answer to {ticket} is lost");
            assert!(picture.is_none() && Instant::now() < end, "no answer to {ticket}");
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    /// The new cell of `ticket`.
    fn came(&self, ticket: u64) -> Value {
        let (answer, _) = self.taken(ticket);
        assert_eq!(field(&answer, "code"), Value::Null, "{}", answer.canonical());
        field(&answer, "cell")
    }

    /// The code that `ticket` is refused with, and the words.
    fn refused(&self, ticket: u64) -> (String, String) {
        let (answer, picture) = self.taken(ticket);
        assert!(picture.is_none());
        for none in ["state", "bytes", "kind", "edited", "cell", "at"] {
            assert!(answer.get(none).is_none_or(|value| *value == Value::Null), "{}", answer.canonical());
        }
        (word(&answer, "code"), word(&answer, "message"))
    }

    /// The state of the picture that `ticket` asked for, and its bytes.
    fn shown(&self, ticket: u64) -> (String, Option<Vec<u8>>) {
        let (answer, picture) = self.taken(ticket);
        assert_eq!(field(&answer, "code"), Value::Null, "{}", answer.canonical());
        (word(&answer, "state"), picture.map(|picture| picture.bytes()))
    }

    /// The worker stops before each request from now on. To be called before the first one.
    fn hold(&self) -> Gate {
        let ((go, wait), (reach, at)) = (channel(), channel());
        let wait = Mutex::new(wait);
        let watch = move || {
            let _ = reach.send(());
            // Without the gate nothing is waited for.
            let _ = wait.lock().unwrap().recv_timeout(PATIENCE);
        };
        // SAFETY: a live handle, used on this thread only and between calls.
        unsafe { (*self.host).watch_pictures(Some(Arc::new(watch))) };
        Gate { go, at }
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

/// The whole way: a picture comes into a notebook without a file with its cell, and is there for the cell before a save, after
/// it, and when the notebook was opened again.
#[test]
fn a_picture_comes_in_with_its_cell_and_is_shown() {
    let mut run = Run::open("whole-way");
    let (id, ring) = (run.notebook(), png(1));
    let before = run.document(&id);
    let (answer, none) = run.taken(run.put(&id, "ring.png", None, &ring));
    assert!(none.is_none());
    let (of, name) = (word(&answer, "of"), word(&answer, "name"));
    assert_eq!((of, name, word(&answer, "document")), ("add".into(), "ring.png".into(), id.clone()));
    assert_eq!((field(&answer, "at"), field(&answer, "waits")), (Value::Int(0), Value::Bool(false)));
    // The answer names the text as it is now, as an edit's does, and has the cell that is in it.
    let (edited, now) = (field(&answer, "edited"), run.document(&id));
    for same in ["version", "document", "number", "kind", "file", "sha256", "edit", "dirty", "readable"] {
        assert_eq!(field(&edited, same), field(&now, same), "{same}");
    }
    assert_eq!(word(&edited, "opening"), run.opening());
    assert_ne!(field(&before, "edit"), field(&now, "edit"));
    assert_eq!(word(&now, "sha256"), sha256_hex(word(&now, "contents").as_bytes()));
    let cell = field(&answer, "cell");
    assert_eq!(run.cells(&id), std::slice::from_ref(&cell));
    let digest = sha256_hex(&ring);
    assert_eq!((word(&cell, "sha256"), word(&cell, "caption")), (digest.clone(), "A ring".into()));
    assert_eq!((word(&cell, "name"), field(&cell, "bytes")), ("ring.png".into(), Value::Int(ring.len() as i64)));

    let whole = |run: &Run, id: &str| {
        let (answer, picture) = run.taken(run.look(id, "ring.png", &digest));
        assert_eq!((word(&answer, "of"), word(&answer, "state")), ("read".into(), "whole".into()));
        assert_eq!((word(&answer, "sha256"), word(&answer, "kind")), (digest.clone(), "png".into()));
        assert_eq!(field(&answer, "bytes"), Value::Int(ring.len() as i64));
        assert_eq!(picture.expect("the bytes").bytes(), ring);
    };
    whole(&run, &id);
    run.save_as(&id, "book.6nb");
    assert_eq!(std::fs::read(run.docs.join("book.files/ring.png")).unwrap(), ring);
    whole(&run, &id);
    run.close(&id);
    run.reopen(|_| ());
    whole(&run, &run.open_file("book.6nb"));
}

/// Two notebooks have a picture of one name. Each shows its own, and none of them one whose file has other bytes by now.
#[test]
fn only_the_picture_that_the_cell_has_is_shown() {
    let run = Run::open("own-picture");
    let [(one, a), (two, b)] = [("one.6nb", png(1)), ("two.6nb", png(2))].map(|(file, bytes)| {
        let id = run.notebook();
        run.came(run.put(&id, "ring.png", None, &bytes));
        run.save_as(&id, file);
        (id, bytes)
    });
    let (of_a, of_b) = (sha256_hex(&a), sha256_hex(&b));
    assert_eq!(run.shown(run.look(&one, "ring.png", &of_a)), ("whole".into(), Some(a.clone())));
    assert_eq!(run.shown(run.look(&two, "ring.png", &of_b)), ("whole".into(), Some(b.clone())));
    // The first notebook has no cell with the second one's picture, whatever lies on the disk.
    std::fs::write(run.docs.join("one.files/ring.png"), &b).unwrap();
    assert_eq!(run.refused(run.look(&one, "ring.png", &of_b)).0, ARGUMENT);
    // The session has its own copy of what was put in, so the file that changed is not missed until the solve is opened again.
    std::fs::remove_dir_all(run.session.join("saves/pictures")).unwrap();
    assert_eq!(run.shown(run.look(&one, "ring.png", &of_a)), ("changed".into(), None));
    std::fs::remove_file(run.docs.join("one.files/ring.png")).unwrap();
    assert_eq!(run.shown(run.look(&one, "ring.png", &of_a)), ("missing".into(), None));
    assert_eq!(run.shown(run.look(&two, "ring.png", &of_b)), ("whole".into(), Some(b)));
}

/// A notebook that is closed while its picture is read shows none, also when it is open again under its id.
#[test]
fn a_picture_of_a_notebook_that_was_closed_is_not_shown() {
    let run = Run::open("closed");
    let gate = run.hold();
    let (id, bytes) = (run.notebook(), png(1));
    let digest = sha256_hex(&bytes);
    let ticket = run.put(&id, "ring.png", None, &bytes);
    gate.reached();
    gate.open();
    run.came(ticket);
    run.save_as(&id, "book.6nb");
    run.close(&id);
    let id = run.open_file("book.6nb");
    // The bytes are read, since the worker has gone on to the next request, and the notebook is closed before they are taken.
    let asked = run.request(&id, "ring.png", [("sha256", string(&digest))]);
    let [first, second] = [(); 2].map(|()| run.look(&id, "ring.png", &digest));
    gate.reached();
    gate.open();
    gate.reached();
    run.close(&id);
    assert_eq!(run.refused(first).0, STALE);
    gate.leave();
    assert_eq!(run.refused(second).0, ARGUMENT);
    // It is open again under its id, and is another one for the earlier request.
    assert_eq!(run.open_file("book.6nb"), id);
    let (code, ticket) = run.ask_read(&asked);
    run.ok(code);
    assert_eq!(run.refused(ticket).0, ARGUMENT);
    assert_eq!(run.shown(run.look(&id, "ring.png", &digest)), ("whole".into(), Some(bytes)));
}

/// The notebook is edited, saved, or saved under another name while the worker has the picture, before its cell is made and
/// after it. The picture comes in every time, and nothing of what the solver did meanwhile is lost.
#[test]
fn a_picture_comes_in_whatever_happened_to_its_notebook() {
    let run = Run::open("meanwhile");
    let gate = run.hold();
    let mut n = 0;
    for made in [false, true] {
        for what in ["edited", "saved", "other", "taken"] {
            n += 2;
            let (first, second) = (png(n), png(n + 1));
            let (id, name) = (run.notebook(), format!("{what}-{made}"));
            let ticket = run.put(&id, "first.png", None, &first);
            gate.reached();
            gate.open();
            run.came(ticket);
            run.save_as(&id, &format!("{name}.6nb"));
            let ticket = run.put(&id, "ring.png", None, &second);
            gate.reached();
            if made {
                // The cell is made for the text as it is now: the worker has gone on to the next request.
                run.look(&id, "first.png", &sha256_hex(&first));
                gate.open();
                gate.reached();
            }
            let mut folder = run.docs.join(format!("{name}.files"));
            match what {
                "edited" => assert_eq!(
                    field(&run.edit(&id, &run.text(&id).replace("A ring", "Typed meanwhile")), "document"),
                    string(&id)
                ),
                "saved" => run.save(&id),
                _ => {
                    folder = run.docs.join(format!("{name}-2.files"));
                    if what == "taken" {
                        // Another program's picture has the name where the notebook goes.
                        std::fs::create_dir(&folder).unwrap();
                        std::fs::write(folder.join("ring.png"), png(99)).unwrap();
                    }
                    run.save_as(&id, &format!("{name}-2.6nb"));
                }
            }
            let (had, file) = (run.cells(&id), field(&run.document(&id), "file"));
            gate.open();
            let mut cell = None;
            let end = Instant::now() + PATIENCE;
            loop {
                let (answer, _) = run.take();
                if field(&answer, "ticket") == Value::Int(ticket as i64) {
                    assert_eq!(field(&answer, "code"), Value::Null, "{name}: {}", answer.canonical());
                    cell = Some(field(&answer, "cell"));
                }
                if field(&answer, "waits") == Value::Bool(false) {
                    break;
                }
                assert!(Instant::now() < end, "{name}");
                while gate.at.try_recv().is_ok() {
                    gate.open();
                }
                std::thread::sleep(Duration::from_millis(1));
            }
            let cell = cell.expect("the picture's cell");
            assert_eq!(run.cells(&id), [std::slice::from_ref(&cell), &*had].concat(), "{name}");
            assert_eq!(field(&run.document(&id), "file"), file);
            run.save(&id);
            assert_eq!(std::fs::read(folder.join(word(&cell, "name"))).unwrap(), second, "{name}");
            assert_eq!(std::fs::read(folder.join("first.png")).unwrap(), first, "{name}");
            if what == "taken" {
                assert_eq!(word(&cell, "name"), "ring-2.png");
                assert_eq!(std::fs::read(folder.join("ring.png")).unwrap(), png(99), "the other program's file");
            }
        }
    }
}

/// Two pictures of one name that are asked for at once both come in, each under a name of its own and in the order of the
/// requests, and so does one that has the bytes of the first.
#[test]
fn two_pictures_of_one_name_both_come_in() {
    let run = Run::open("one-name");
    let id = run.notebook();
    let all = [png(1), png(2), png(1)];
    let tickets = all.each_ref().map(|bytes| run.put(&id, "ring.png", None, bytes));
    let cells = tickets.map(|ticket| run.came(ticket));
    assert_eq!(cells.each_ref().map(|cell| word(cell, "name")), ["ring.png", "ring-2.png", "ring.png"]);
    // Each was to be the first cell when its turn came.
    let [a, b, c] = &cells;
    assert_eq!(run.cells(&id), [c.clone(), b.clone(), a.clone()]);
    for (cell, bytes) in cells.iter().zip(all) {
        let ticket = run.look(&id, &word(cell, "name"), &word(cell, "sha256"));
        assert_eq!(run.shown(ticket), ("whole".into(), Some(bytes)));
    }
    // Several in a row: each goes behind the one before it.
    let id = run.notebook();
    let mut last = None;
    for n in 1..4 {
        last = Some(word(&run.came(run.put(&id, "ring.png", last.as_deref(), &png(n))), "id"));
    }
    let names: Vec<_> = run.cells(&id).iter().map(|cell| word(cell, "name")).collect();
    assert_eq!(names, ["ring.png", "ring-2.png", "ring-3.png"]);
}

/// A cell that has to be made again, since the notebook was edited meanwhile, still comes in before the next one.
#[test]
fn pictures_come_in_in_the_order_of_their_requests() {
    let run = Run::open("order");
    let gate = run.hold();
    let id = run.notebook();
    let first = run.put(&id, "ring.png", None, &png(1));
    // The worker stands before this one, so the first cell is made.
    let between = run.look(&id, "ring.png", &sha256_hex(&png(1)));
    gate.reached();
    gate.open();
    gate.reached();
    let second = run.put(&id, "ring.png", None, &png(2));
    run.edit(&id, &run.text(&id));
    let (answer, _) = run.take();
    assert_eq!(field(&answer, "ticket"), Value::Null, "the cell is of another text: {}", answer.canonical());
    gate.leave();
    // Nothing had named it when it was asked for.
    assert_eq!(run.refused(between).0, ARGUMENT);
    let names = [first, second].map(|ticket| word(&run.came(ticket), "name"));
    assert_eq!(names, ["ring.png", "ring-2.png"]);
}

/// No name and no link leads out of the folder of the notebook's pictures, for a read and for an add.
#[test]
fn no_name_leads_out_of_the_notebooks_folder() {
    let run = Run::open("outside");
    let (id, ring, secret) = (run.notebook(), png(1), png(2));
    let (digest, other) = (sha256_hex(&ring), sha256_hex(&secret));
    run.came(run.put(&id, "ring.png", None, &ring));
    run.save_as(&id, "book.6nb");
    std::fs::write(run.docs.join("secret.png"), &secret).unwrap();
    std::fs::create_dir(run.root.join("elsewhere")).unwrap();
    std::fs::write(run.root.join("elsewhere/ring.png"), &secret).unwrap();
    let (good, had) = (run.text(&id), files(&run.root));
    let drive = format!("{}/secret.png", run.docs.display());
    for name in
        ["../secret.png", "..\\secret.png", "a/ring.png", "a\\ring.png", "C:ring.png", "..", "", "nul.png", &drive]
    {
        let (code, _) = run.refused(run.put(&id, name, None, &png(3)));
        assert_eq!(code, ARGUMENT, "{name}");
        assert_eq!(run.refused(run.look(&id, name, &other)).0, ARGUMENT, "{name}");
        // Also where the text names it so.
        let cell = good.replace("\"ring.png\"", &string(name).canonical()).replace(&digest, &other);
        assert_ne!(cell, good);
        run.edit(&id, &cell);
        assert_eq!(run.refused(run.look(&id, name, &other)).0, ARGUMENT, "{name}");
        run.edit(&id, &good);
    }
    assert_eq!(files(&run.root), had, "a refusal writes nothing");

    // The folder of the pictures is a link to another one.
    std::fs::remove_dir_all(run.docs.join("book.files")).unwrap();
    lead(&run.docs.join("book.files"), &run.root.join("elsewhere"));
    run.edit(&id, &good.replace(&digest, &other));
    assert_eq!(run.shown(run.look(&id, "ring.png", &other)), ("unread".into(), None));
    assert_eq!(run.refused(run.put(&id, "new.png", None, &png(3))).0, ARGUMENT);
    assert_eq!(files(&run.root.join("elsewhere")).len(), 1);
    let link = run.docs.join("book.files");
    std::fs::remove_dir(&link).or_else(|_| std::fs::remove_file(&link)).unwrap();
}

/// A link `at` to the folder `to`.
fn lead(at: &Path, to: &Path) {
    #[cfg(unix)]
    std::os::unix::fs::symlink(to, at).expect("a link");
    #[cfg(not(unix))]
    {
        // `mklink` reads a `/` in a path as a switch.
        let plain = [at, to].map(|path| path.components().collect::<PathBuf>());
        let made = std::process::Command::new("cmd").args(["/D", "/C", "mklink", "/J"]).args(plain).output();
        assert!(made.expect("cmd runs").status.success(), "a junction");
    }
}

/// Each refusal says why, and the notebook, its folder and the session's own pictures are as they were.
#[test]
fn a_refusal_names_its_reason_and_changes_nothing() {
    let run = Run::open("refusals");
    let id = run.notebook();
    run.came(run.put(&id, "ring.png", None, &png(1)));
    run.save_as(&id, "book.6nb");
    let (text, had) = (run.text(&id), files(&run.root));
    let most = 16 << 20;
    let mut large = png(1);
    large.resize(most + 1, 0);
    assert!(Picture::new(&large).bytes().is_empty(), "too many bytes are not copied");
    for (bytes, says) in [
        (&b"MZ not a picture"[..], "this is not a PNG, JPEG, WebP or BMP picture"),
        (b"BM", "this is not a PNG"),
        (b"BMW is no picture, however it begins", "this is not a PNG"),
        (b"RIFF\x10\0\0\0WAVE and more", "this is not a PNG"),
        (b"", "a picture has 1 byte to 16 MiB"),
        (&large, "the picture has 16777217 bytes, and it may have 16 MiB"),
    ] {
        let (code, why) = run.refused(run.put(&id, "new.png", None, bytes));
        assert_eq!(code, ARGUMENT);
        assert!(why.starts_with(says), "{why}");
    }
    // A script and the live session are no notebooks, and a caption has a limit.
    let script = word(&run.row("file.document.new", &run.general(), [("kind", "script")]), "document");
    assert_eq!(
        run.refused(run.put(&script, "new.png", None, &png(2))),
        (ARGUMENT.into(), format!("`{script}` is not a notebook"))
    );
    let long = [("caption", string(&"x".repeat(2 << 20))), ("after", Value::Null)];
    let (code, ticket) = run.ask_add(&run.request(&id, "new.png", long), Picture::new(&png(2)).0);
    run.ok(code);
    assert_eq!(run.refused(ticket).0, ARGUMENT);
    assert_eq!((run.text(&id), files(&run.root)), (text.clone(), had));

    // A picture of exactly 16 MiB goes in, and comes out as it was.
    large.pop();
    let cell = run.came(run.put(&id, "large.png", None, &large));
    assert_eq!(run.shown(run.look(&id, "large.png", &word(&cell, "sha256"))), ("whole".into(), Some(large)));
    run.edit(&id, &text);

    // Another program wrote the notebook: the solver chooses first.
    std::fs::write(run.docs.join("book.6nb"), text.replace("A ring", "Another one")).unwrap();
    let had = files(&run.session.join("saves/pictures"));
    let (code, why) = run.refused(run.put(&id, "new.png", None, &png(2)));
    assert_eq!(code, "KN5:input.confirmation_required", "{why}");
    assert_eq!((run.text(&id), files(&run.session.join("saves/pictures"))), (text, had));
}

/// Each kind is told by its bytes, whatever the name ends with. Whole bytes of another program that are none of the four come
/// out without a kind.
#[test]
fn the_kind_is_that_of_the_bytes() {
    let run = Run::open("kinds");
    let id = run.notebook();
    let bmp = |header: u8| [&b"BM\x46\0\0\0\0\0\0\0\x36\0\0\0"[..], &[header, 0, 0, 0, 1, 0]].concat();
    for (bytes, kind) in [
        (png(1), "png"),
        (b"\xff\xd8\xff\xe0 and more".to_vec(), "jpeg"),
        (b"RIFF\x10\0\0\0WEBPVP8 ".to_vec(), "webp"),
        (bmp(40), "bmp"),
        (bmp(124), "bmp"),
    ] {
        let cell = run.came(run.put(&id, "any.png", None, &bytes));
        let (answer, picture) = run.taken(run.look(&id, &word(&cell, "name"), &word(&cell, "sha256")));
        assert_eq!((word(&answer, "kind"), picture.unwrap().bytes()), (kind.to_owned(), bytes));
    }
    let (other, digest) = (b"GIF89a", sha256_hex(b"GIF89a"));
    run.save_as(&id, "book.6nb");
    std::fs::write(run.docs.join("book.files/any.png"), other).unwrap();
    run.edit(&id, &run.text(&id).replace(&sha256_hex(&png(1)), &digest));
    let (answer, picture) = run.taken(run.look(&id, "any.png", &digest));
    assert_eq!((word(&answer, "state"), field(&answer, "kind")), ("whole".into(), Value::Null));
    assert_eq!(picture.unwrap().bytes(), other);
}

/// While the worker is held, every call comes back at once, an edit of the notebook too. Of 70 requests it takes on 68, four
/// with the worker and 64 that wait; the others are refused as busy. Each of them is answered once.
#[test]
fn a_full_queue_answers_every_request_once() {
    let run = Run::open("full-queue");
    let gate = run.hold();
    let (id, digest) = (run.notebook(), sha256_hex(&png(1)));
    let ticket = run.put(&id, "ring.png", None, &png(1));
    gate.reached();
    gate.open();
    run.came(ticket);
    let request = run.request(&id, "ring.png", [("sha256", string(&digest))]);
    let tickets: Vec<u64> =
        (0..70).map(|_| run.ask_read(&request)).map(|(code, ticket)| (run.ok(code), ticket).1).collect();
    gate.reached();
    run.edit(&id, &run.text(&id).replace("A ring", "Typed meanwhile"));
    for ticket in &tickets[68..] {
        assert_eq!(run.refused(*ticket).0, "KN7:busy.lane_full");
    }
    let (answer, _) = run.take();
    assert_eq!((field(&answer, "ticket"), field(&answer, "waits")), (Value::Null, Value::Bool(true)));
    assert_eq!(answer.as_object().unwrap().len(), 3);
    gate.leave();
    for ticket in &tickets[..68] {
        assert_eq!(run.shown(*ticket), ("whole".into(), Some(png(1))));
    }
    let (answer, _) = run.take();
    assert_eq!((field(&answer, "ticket"), field(&answer, "waits")), (Value::Null, Value::Bool(false)));
}

/// The requests of a session that ended are answered in the next one, and change nothing there. Without a session there is an
/// answer too, and no request.
#[test]
fn a_session_that_ends_answers_what_was_asked() {
    let mut run = Run::open("ended");
    let gate = run.hold();
    let id = run.notebook();
    let ticket = run.put(&id, "ring.png", None, &png(1));
    gate.reached();
    gate.open();
    run.came(ticket);
    run.save_as(&id, "book.6nb");
    run.close(&id);
    let id = run.open_file("book.6nb");
    let digest = sha256_hex(&png(1));
    // One whose cell is made, one that the worker stands before, and more than it takes at once.
    let add = run.put(&id, "new.png", None, &png(2));
    let reads: Vec<u64> = (0..6).map(|_| run.look(&id, "ring.png", &digest)).collect();
    gate.reached();
    gate.open();
    gate.reached();
    let (text, session) = (run.text(&id), run.opening());
    let mut left: Vec<u64> = reads.into_iter().chain([add]).collect();
    let mut told = |(answer, picture): (Value, Option<Picture>)| {
        assert!(picture.is_none());
        if let Some(ticket) = field(&answer, "ticket").as_i64() {
            assert_eq!(word(&answer, "code"), STALE, "{}", answer.canonical());
            let at = left.iter().position(|one| *one == ticket as u64).expect("a ticket that has no answer yet");
            left.remove(at);
        }
        assert_eq!(field(&answer, "waits"), Value::Bool(!left.is_empty()));
        left.len()
    };
    run.reopen(|run| {
        assert_eq!(told(run.take()), 6, "the cell that was made is told without a session");
        assert_eq!(run.ask_read(&json::object([])), (M6H_E_INVALID_ARGUMENT, 0));
        let request = [("name", "ring.png"), ("document", &*id), ("opening", &*session), ("sha256", &*digest)];
        let request = request.map(|(name, value)| (name, string(value)));
        let request = object(request.into_iter().chain([("number", Value::Int(1))]));
        assert_eq!(run.ask_read(&request), (M6H_E_SESSION, 0));
    });
    gate.leave();
    let end = Instant::now() + PATIENCE;
    while told(run.take()) != 0 {
        assert!(Instant::now() < end, "an answer is lost");
    }
    let id = run.open_file("book.6nb");
    assert_eq!(run.text(&id), text);
    // A request that names the earlier session keeps nothing in this one, though a notebook with that name and number is open.
    let mut old = run.request(&id, "new.png", [("caption", string("")), ("after", Value::Null)]);
    if let Value::Object(fields) = &mut old {
        fields.insert("opening".to_owned(), string(&session));
    }
    let (code, ticket) = run.ask_add(&old, Picture::new(&png(3)).0);
    run.ok(code);
    assert_eq!(run.refused(ticket).0, STALE);
    assert!(!run.session.join("saves/pictures").join(sha256_hex(&png(3))).exists());
}

/// A request that is none has no ticket, and a null object is refused or let be.
#[test]
fn a_request_of_another_form_has_no_ticket() {
    let run = Run::open("forms");
    let (id, digest) = (run.notebook(), sha256_hex(&png(1)));
    let good = run.request(&id, "ring.png", [("sha256", string(&digest))]);
    let change = |base: &Value, name: &str, value: Option<Value>| {
        let mut fields = base.as_object().unwrap().clone();
        fields.remove(name);
        fields.extend(value.map(|value| (name.to_owned(), value)));
        Value::Object(fields)
    };
    let bad = (M6H_E_INVALID_ARGUMENT, 0);
    for request in [
        Value::Null,
        change(&good, "opening", None),
        change(&good, "more", Some(Value::Null)),
        change(&good, "number", Some(Value::Int(0))),
        change(&good, "number", Some(string("1"))),
        change(&good, "name", Some(Value::Null)),
        change(&good, "sha256", Some(string(&digest.to_uppercase()))),
        change(&good, "sha256", Some(string(&digest[1..]))),
    ] {
        assert_eq!(run.ask_read(&request), bad, "{}", request.canonical());
    }
    let picture = Picture::new(&png(1));
    let good = run.request(&id, "ring.png", [("caption", string("")), ("after", Value::Null)]);
    for (name, value) in [("after", Value::Int(1)), ("caption", Value::Null), ("sha256", string(&digest))] {
        assert_eq!(run.ask_add(&change(&good, name, Some(value)), picture.0), bad, "{name}");
    }
    assert_eq!(run.ask_add(&good, ptr::null()), bad);
    // SAFETY: null is what these calls are to refuse, or to let be.
    unsafe {
        let request = good.canonical();
        let (at, len) = (request.as_ptr(), request.len());
        assert_eq!(m6h_picture_add(run.host, at, len, picture.0, ptr::null_mut()), M6H_E_INVALID_ARGUMENT);
        assert_eq!(m6h_picture_read(run.host, at, len, ptr::null_mut()), M6H_E_INVALID_ARGUMENT);
        assert_eq!(m6h_picture_take(run.host, ptr::null_mut()), M6H_E_INVALID_ARGUMENT);
        assert_eq!(m6h_picture_new(ptr::null(), 1, &mut ptr::null_mut()), M6H_E_INVALID_ARGUMENT);
        assert_eq!(m6h_picture_new(ptr::null(), 0, ptr::null_mut()), M6H_E_INVALID_ARGUMENT);
        assert_eq!(m6h_picture_bytes(ptr::null(), &mut ptr::null(), &mut 0), M6H_E_INVALID_ARGUMENT);
        m6h_picture_free(ptr::null_mut());
    }
    assert_eq!(field(&run.take().0, "waits"), Value::Bool(false));
    assert!(run.cells(&id).is_empty());
}

/// A fault of the worker is the answer to the request that it had, and to no other one.
#[test]
fn a_fault_beside_the_frame_is_an_answer() {
    let run = Run::open("fault");
    let times = Arc::new(AtomicUsize::new(0));
    let watch = move || assert!(times.fetch_add(1, Ordering::Relaxed) != 1, "a test ends the second request here");
    // SAFETY: a live handle, used on this thread only and between calls.
    unsafe { (*run.host).watch_pictures(Some(Arc::new(watch))) };
    let (id, digest) = (run.notebook(), sha256_hex(&png(1)));
    run.came(run.put(&id, "ring.png", None, &png(1)));
    let [lost, good] = [(); 2].map(|()| run.look(&id, "ring.png", &digest));
    assert_eq!(run.refused(lost).0, "KN5:resource_limit.engine_lost");
    assert_eq!(run.shown(good), ("whole".into(), Some(png(1))));
}
