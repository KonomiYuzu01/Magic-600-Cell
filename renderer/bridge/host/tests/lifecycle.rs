//! Product lifecycle over the C shim and fake core, with real isolated session folders.
//!
//! What must never happen to a solve's time (K2): a refused reset stops it, although the solve stays; an exit leaves it running, also
//! that of a session without a document service, so that the next opening tells of an interruption that was none.
mod answers;
#[path = "../../tests/common/mod.rs"]
mod common;
#[path = "../../tests/older/mod.rs"]
mod older;
mod lessons;
#[macro_use]
mod openings;
mod rescue;
#[path = "../../../../rust/c600-session/tests/walk/mod.rs"]
mod walk;

use c600_kernel::json::{self, Value};
use c600_render::FakeCore;
use c600_shell_host::lifecycle::{m6h_lifecycle, m6h_session_inventory};
use c600_shell_host::results::{m6h_job_result, m6h_jobs, m6h_receipts};
use c600_shell_host::services::{
    m6h_document, m6h_documents, m6h_edit_document_on, m6h_invoke_on, m6h_keep_texts, m6h_open_folder, m6h_services,
    needs, Needs, SAVES,
};
use c600_shell_host::*;
use common::{functions, previews, support::SIZE, Shim};
use openings::leaving::asks_to_leave_for;
use std::{
    fs,
    path::{Path, PathBuf},
    ptr,
    sync::Arc,
};

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..")
}
fn text(s: &str) -> Value {
    Value::String(s.into())
}
fn path(p: &Path) -> Value {
    text(p.to_str().unwrap())
}
fn menu() -> Value {
    path(&repo().join("research/jumbling/fixtures/wj-I_a.json"))
}
fn at<'a>(v: &'a Value, keys: &str) -> &'a Value {
    keys.split('/').fold(v, |v, k| v.get(k).unwrap_or_else(|| panic!("missing {k} in {v:?}")))
}
fn read(call: impl Fn(*mut u8, u32, &mut u32) -> i32) -> String {
    let mut size = 0;
    assert_eq!(call(ptr::null_mut(), 0, &mut size), M6H_E_INVALID_ARGUMENT);
    let mut bytes = vec![0; size as usize];
    assert_eq!(call(bytes.as_mut_ptr(), size, &mut size), M6H_OK);
    bytes.pop();
    String::from_utf8(bytes).unwrap()
}
struct Temp(PathBuf);
impl Temp {
    /// A folder of its own for each call: two tests that choose the same name run beside each other.
    fn new(name: &str) -> Self {
        static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let form = if openings::beside() { "-beside" } else { "" };
        let root = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("p2-{name}-{}-{n}{form}", std::process::id()));
        fs::create_dir(&root).unwrap();
        Self(root)
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}

/// What only an open document holds.
const DRAFT: &str = "// only here\n";

struct Run(*mut ShellHost, *mut Shim);
impl Drop for Run {
    fn drop(&mut self) {
        unsafe {
            m6h_destroy(self.0);
            drop(Box::from_raw(self.1));
        }
    }
}
impl Run {
    fn new() -> Self {
        let shim = Box::into_raw(Box::new(Shim { fake: FakeCore::on_surface(SIZE), pad: 0 }));
        let assets = repo().join("assets");
        let assets = assets.to_str().unwrap();
        let mut host = ptr::null_mut();
        let mut table = functions();
        table.frame_submit_panes = previews::submit_panes;
        unsafe {
            assert_eq!(m6h_create(&table, shim.cast(), assets.as_ptr(), assets.len(), &mut host), M6H_OK);
            let run = Run(host, shim);
            run.ok(m6h_set_viewport(host, SIZE.0, SIZE.1));
            let camera = [0., 1., 0., 0., -1., 0., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1.];
            run.ok(m6h_set_camera(host, camera.as_ptr()));
            run
        }
    }
    fn error(&self) -> String {
        read(|b, n, s| unsafe { m6h_last_error(self.0, b, n, s) })
    }
    fn ok(&self, code: i32) {
        assert_eq!(code, M6H_OK, "{}", self.error());
    }
    fn answer(&self) -> Value {
        json::parse(read(|b, n, s| unsafe { m6h_answer(self.0, b, n, s) }).as_bytes()).unwrap()
    }
    fn send(&self, request: Value) -> i32 {
        if openings::beside() && request.get("row").is_some() {
            return self.sends_beside(&request);
        }
        self.sends(&request)
    }
    /// The direct call.
    fn sends(&self, request: &Value) -> i32 {
        let bytes = request.canonical();
        unsafe { m6h_lifecycle(self.0, bytes.as_ptr(), bytes.len()) }
    }
    fn request(&self, request: Value) -> Value {
        self.ok(self.send(request));
        self.answer()
    }
    fn status(&self) -> Value {
        self.request(json::object([]))
    }
    fn row(&self, row: &str, args: Value) -> Value {
        self.request(request(row, args))
    }
    fn create(&self, folder: &Path) -> Value {
        self.row("session.new", new_args(folder))
    }
    /// Opens a solve and closes it again: why it did not open, if it did not.
    fn shortly(&self, row: &str, args: Value) -> Result<(), String> {
        if self.send(request(row, args)) != M6H_OK {
            return Err(self.error());
        }
        self.close();
        Ok(())
    }
    fn jumble(&self, folder: &Path) -> Value {
        let Value::Object(mut args) = new_args(folder) else { unreachable!() };
        args.insert("puzzle".into(), text("jumble-on"));
        self.row("session.new", Value::Object(args))
    }
    fn resume(&self, folder: &Path) -> Value {
        self.row(
            "session.resume",
            json::object([("session", path(folder)), ("menu", menu()), ("puzzle", text("jumble-on"))]),
        )
    }
    fn expected(&self, document: Option<&str>) -> String {
        self.ok(unsafe { m6h_documents(self.0) });
        let inventory = self.answer();
        let docs = at(&inventory, "documents").as_array().unwrap();
        let part = match document {
            Some("session") => (
                "document",
                json::object([
                    ("document", text("session")),
                    ("file", at(&inventory, "session_file").clone()),
                    ("number", Value::Null),
                    ("edit", Value::Null),
                    ("sha256", Value::Null),
                ]),
            ),
            Some(id) => {
                let d = docs.iter().find(|d| at(d, "document") == &text(id)).unwrap();
                (
                    "document",
                    json::object(["document", "number", "edit", "sha256", "file"].map(|k| (k, at(d, k).clone()))),
                )
            }
            None => (
                "unsaved",
                Value::Array(
                    docs.iter()
                        .filter(|d| at(d, "dirty") == &Value::Bool(true))
                        .map(|d| json::object(["document", "number", "edit"].map(|k| (k, at(d, k).clone()))))
                        .collect(),
                ),
            ),
        };
        json::object([("opening", at(&inventory, "opening").clone()), part]).canonical()
    }
    fn invoke(&self, row: &str, args: Value) -> Value {
        let answer = self.asked(row, args);
        assert!(!matches!(at(&answer, "status/name").as_str(), Some("failed" | "refused")), "{answer:?}");
        answer
    }
    /// What `row` answers, also where it is refused.
    fn asked(&self, row: &str, args: Value) -> Value {
        let expected = matches!(needs(row), Some(Needs::Document | Needs::Unsaved))
            .then(|| self.expected(args.get("document").and_then(Value::as_str)));
        let args = args.canonical();
        let mut job = 0;
        self.ok(unsafe {
            match expected {
                Some(e) => m6h_invoke_on(
                    self.0,
                    e.as_ptr(),
                    e.len(),
                    row.as_ptr(),
                    row.len(),
                    args.as_ptr(),
                    args.len(),
                    &mut job,
                ),
                None => m6h_invoke(self.0, row.as_ptr(), row.len(), args.as_ptr(), args.len(), &mut job),
            }
        });
        self.answer()
    }
    /// The receipt of the row that `answer` is of, once it has ended.
    fn ended(&self, answer: &Value) -> Value {
        for _ in 0..60_000 {
            self.ok(unsafe { m6h_receipts(self.0, 0, ptr::null_mut()) });
            let receipts = self.answer();
            let mut of = at(&receipts, "receipts").as_array().unwrap().iter();
            if let Some(one) = of.find(|one| at(one, "command") == at(answer, "command")) {
                return one.clone();
            }
            std::thread::sleep(std::time::Duration::from_millis(2));
            self.ok(unsafe { m6h_pump(self.0) });
        }
        panic!("it does not end: {answer:?}")
    }
    /// The value that the job of the row that `answer` is of gave.
    fn result(&self, answer: &Value) -> Value {
        let receipt = self.ended(answer);
        assert_eq!(at(&receipt, "code"), &Value::Null, "{receipt:?}");
        let of = |key| at(&receipt, key).as_str().unwrap();
        let (command, digest) = (of("command"), of("result/digest"));
        self.ok(unsafe {
            m6h_job_result(self.0, command.as_ptr(), command.len(), ptr::null(), 0, digest.as_ptr(), digest.len())
        });
        at(&self.answer(), "value").clone()
    }
    fn key(&self) {
        let key = "KeyJ";
        unsafe {
            self.ok(m6h_key_down(self.0, key.as_ptr(), key.len(), 0, ptr::null_mut()));
            self.ok(m6h_key_up(self.0, key.as_ptr(), key.len()));
        }
    }
    fn close(&self) {
        let mut pass = 0;
        self.ok(unsafe { m6h_close_session(self.0, 0, &mut pass) });
        assert_eq!(pass, 1);
    }
    /// A new script with contents that no file holds, and its id.
    fn draft(&self) -> String {
        let id = "untitled-1";
        self.invoke("file.document.new", json::object([("kind", text("script"))]));
        let e = self.expected(Some(id));
        let answer = read(|p, n, size| unsafe {
            m6h_edit_document_on(self.0, e.as_ptr(), e.len(), DRAFT.as_ptr(), DRAFT.len(), p, n, size)
        });
        assert_eq!(at(&json::parse(answer.as_bytes()).unwrap(), "document"), &text(id));
        self.drafted(id);
        id.to_owned()
    }
    /// Has the host write [`Run::draft`] into the folder of the open `solve` now, which it does in the next seconds anyway:
    /// nothing more is written there until the solver changes something. No editor says here whose text it is, so the record
    /// of the classes gets no entry.
    fn kept(&self, solve: &Path) {
        self.ok(unsafe { m6h_keep_texts(self.0, 1, &mut 0) });
        let end = std::time::Instant::now() + std::time::Duration::from_secs(30);
        while !solve.join(SAVES).join("recovery.json").exists() {
            assert!(std::time::Instant::now() < end, "the text was not written");
            std::thread::sleep(std::time::Duration::from_millis(5));
            self.ok(unsafe { m6h_pump(self.0) });
        }
    }
    /// The open script still has the contents that [`Run::draft`] gave it.
    fn drafted(&self, id: &str) {
        self.ok(unsafe { m6h_document(self.0, id.as_ptr(), id.len()) });
        let document = self.answer();
        assert_eq!((at(&document, "contents"), at(&document, "dirty")), (&text(DRAFT), &Value::Bool(true)));
    }
    fn discard(&self, id: &str) {
        self.invoke("file.document.close", json::object([("document", text(id)), ("discard", Value::Bool(true))]));
    }
    fn open_folder(&self, folder: &Path) {
        let folder = folder.to_str().unwrap();
        self.ok(unsafe { m6h_open_folder(self.0, folder.as_ptr(), folder.len()) });
    }
    /// Saves the live session's log at `destination`, where it is saved from then on.
    fn choose_log(&self, destination: &str) {
        let args = json::object([("document", text("session")), ("destination", text(destination))]);
        self.invoke("file.document.save_as", args);
    }
    /// The close is refused, and why.
    fn stays(&self) -> String {
        assert_eq!(unsafe { m6h_close_session(self.0, 0, &mut 0) }, M6H_E_SESSION, "the session closed");
        self.error()
    }
    /// The ids of the open documents.
    fn documents(&self) -> Vec<String> {
        self.ok(unsafe { m6h_documents(self.0) });
        let id = |document: &Value| at(document, "document").as_str().unwrap().to_owned();
        at(&self.answer(), "documents").as_array().unwrap().iter().map(id).collect()
    }
    fn start_job(&self) -> u64 {
        let mut job = 0;
        unsafe {
            self.ok(m6h_register_row(self.0, b"m".as_ptr(), 1, b"go".as_ptr(), 2, b"Go".as_ptr(), 2, ptr::null(), 0));
            self.invoke("tool.m.go", json::object([]));
            self.ok(m6h_take_job(self.0, &mut job));
        }
        assert_ne!(job, 0);
        job
    }
    fn finish(&self, job: u64) -> Value {
        self.ok(unsafe { m6h_finish_job(self.0, job, b"ok".as_ptr(), 2, ptr::null(), 0, ptr::null(), 0) });
        self.answer()
    }
}
fn request(row: &str, args: Value) -> Value {
    json::object([("row", text(row)), ("args", args)])
}
fn new_args(p: &Path) -> Value {
    json::object([("session", path(p)), ("menu", menu()), ("confirm", Value::Bool(true))])
}
fn step(status: &Value, how: &str) -> Value {
    json::object([("hint", at(status, &format!("mechanical/{how}")).clone()), ("confirm", Value::Bool(true))])
}
/// The arguments of the next step `how` of the desk.
fn desk(status: &Value, how: &str) -> Value {
    json::object([("hint", at(status, &format!("desk/{how}")).clone()), ("confirm", Value::Bool(true))])
}
/// The working orbit that `orbit.switch` names, and that a reading says.
fn orbit(orbit: i64) -> Value {
    json::object([("orbit", Value::Int(orbit))])
}
fn working(run: &Run) -> Value {
    let asked = br#"{"read":"solve.roles"}"#;
    run.ok(unsafe { readings::m6h_solve_read(run.0, asked.as_ptr(), asked.len()) });
    at(&run.answer(), "value/orbit").clone()
}
fn locks(orbits: &[i64]) -> Value {
    json::object([("orbits", Value::Array(orbits.iter().copied().map(Value::Int).collect()))])
}
fn same_state(a: &Value, b: &Value) {
    for field in [
        "session",
        "mechanical",
        "workspace",
        "desk",
        "protection",
        "inventory",
        "revision/head",
        "revision/digest",
        "revision/mode",
    ] {
        assert_eq!(at(a, field), at(b, field), "{field}");
    }
}
/// The copies that resets and torn journals left in the solve `folder`.
fn copies(folder: &Path) -> Vec<PathBuf> {
    let entries = fs::read_dir(folder).unwrap().map(|entry| entry.unwrap());
    entries.filter(|e| e.file_name().to_string_lossy().starts_with("recovery-")).map(|e| e.path()).collect()
}
/// The one copy in the solve `folder`, which `answer` must name.
fn named_copy(folder: &Path, answer: &str) -> PathBuf {
    let copies = copies(folder);
    assert_eq!(copies.len(), 1, "{copies:?}");
    assert!(answer.contains(copies[0].file_name().unwrap().to_str().unwrap()), "{answer}");
    copies[0].clone()
}
/// Runs `once` at the first step of a change to the file system of this thread at which `when` holds.
fn meanwhile(when: impl Fn() -> bool + 'static, once: impl FnOnce() -> std::io::Result<()> + 'static) {
    let mut once = Some(once);
    c600_session::fresh::watch(Some(Box::new(move |_, _| match once.take_if(|_| when()) {
        Some(once) => once(),
        None => Ok(()),
    })));
}
fn reset_args(status: &Value) -> Value {
    json::object([("session", at(status, "session").clone()), ("confirm", Value::Bool(true))])
}
fn same(a: &Value, b: &Value) {
    assert_eq!(at(a, "folder"), at(b, "folder"), "folder");
    same_state(a, b);
}

/// What a session's way may use of the stack: half of the 1 MiB that a program's first thread has on Windows. The window
/// opens its solves on that thread, and its own frames stand below the host's. A layer is large, so the host boxes it
/// where it makes it: a build without optimisation needs about 300 KiB so, and 500 to 700 KiB with the layer held by value.
const HALF_OF_THE_FIRST_THREAD: usize = 512 << 10;

/// Every way in and out of a session fits its share of the first thread, in a build without optimisation too: a new solve
/// with Jumble off and on, its turn, its close with the control's replays, its resume, a reset, and a measured session.
#[test]
fn a_session_opens_resumes_and_closes_on_half_the_stack_of_the_first_thread() {
    let work = || {
        let tmp = Temp::new("stack");
        let run = Run::new();
        for (name, jumbled) in [("off", false), ("on", true)] {
            let folder = tmp.0.join(name);
            let made = if jumbled { run.jumble(&folder) } else { run.create(&folder) };
            run.key();
            let moved = run.status();
            assert_ne!(at(&made, "revision/digest"), at(&moved, "revision/digest"), "{name}");
            run.close();
            let resumed = run.resume(&folder);
            assert_eq!(at(&resumed, "revision/digest"), at(&moved, "revision/digest"), "{name}");
            run.row("session.reset", reset_args(&resumed));
            run.close();
        }
        for (name, puzzle) in [("measured-off", M6H_PUZZLE_JUMBLE_OFF), ("measured-on", M6H_PUZZLE_JUMBLE_ON)] {
            let (folder, menu, run) = (tmp.0.join(name), menu(), Run::new());
            let (folder, menu) = (folder.to_str().unwrap(), menu.as_str().unwrap());
            let ((folder, folder_len), (menu, menu_len)) =
                ((folder.as_ptr(), folder.len()), (menu.as_ptr(), menu.len()));
            let (fixture, revision) = (ptr::null(), ptr::null_mut());
            run.ok(unsafe {
                m6h_open_session(run.0, puzzle, folder, folder_len, menu, menu_len, fixture, 0, revision)
            });
            run.key();
            // No frame showed the turn, so the control has nothing to say yes to.
            run.ok(unsafe { m6h_close_session(run.0, 0, &mut 0) });
        }
    };
    let thread = std::thread::Builder::new().stack_size(HALF_OF_THE_FIRST_THREAD).spawn(work).unwrap();
    thread.join().unwrap();
}

#[test]
fn durable_solve_reset_new_undo_and_conflicting_text() {
    let tmp = Temp::new("solve");
    let folder = tmp.0.join("solve");
    let run = Run::new();
    assert_eq!(at(&run.status(), "session"), &Value::Null);
    let unconfirmed = json::object([("session", path(&folder)), ("menu", menu())]);
    assert_eq!(run.send(request("session.new", unconfirmed)), M6H_E_SESSION);
    assert!(!folder.exists());
    let start = run.create(&folder);
    run.key();
    let moved = run.status();
    assert_ne!(at(&start, "revision/digest"), at(&moved, "revision/digest"));
    let reset = json::object([("session", at(&start, "session").clone()), ("confirm", Value::Bool(true))]);
    let after = run.row("session.reset", reset);
    assert_eq!(at(&start, "revision/digest"), at(&after, "revision/digest"));
    assert!(fs::read_dir(&folder).unwrap().any(|p| p.unwrap().file_name().to_string_lossy().starts_with("recovery-")));
    run.invoke("session.undo", step(&after, "undo"));
    assert_eq!(at(&moved, "revision/digest"), at(&run.status(), "revision/digest"));
    run.invoke("protection.orbit.set", locks(&[1]));
    run.invoke("orbit.switch", orbit(33));
    run.invoke("orbit.switch", orbit(30));
    run.invoke("desk.undo", desk(&run.status(), "undo"));
    let data = json::parse(br#"{"active":"a","tabs":[{"id":"a","text":"mine","file":"f","dirty":true,"saved":"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"},{"id":"b","text":"untitled","file":null,"saved":null,"dirty":true}],"preferences":"dark","start_actions":[1,2]}"#).unwrap();
    let snapshot = json::object([("revision", at(&run.status(), "revision").clone()), ("inventory", data)]).canonical();
    run.ok(unsafe { m6h_session_inventory(run.0, snapshot.as_ptr(), snapshot.len()) });
    let before = run.status();
    // The undone reset and the undone change of the orbit each keep their redo.
    for side in ["mechanical", "desk"] {
        assert_ne!(at(&before, &format!("{side}/redo")), &Value::Null, "{side}");
    }
    run.close();
    drop(run);
    let run = Run::new();
    let resumed = run.resume(&folder);
    same(&before, &resumed);
    assert_ne!(at(&before, "revision/epoch"), at(&resumed, "revision/epoch"));
    assert_eq!(unsafe { m6h_session_inventory(run.0, snapshot.as_ptr(), snapshot.len()) }, M6H_E_SESSION);
    let both = run.request(json::parse(br#"{"files":{"a":"theirs"}}"#).unwrap());
    assert_eq!(at(&both, "conflicts"), &json::parse(br#"[{"id":"a","disk":"theirs","session":"mine"}]"#).unwrap());
    let bytes = fs::read(folder.join("journal")).unwrap();
    assert_eq!(run.send(request("session.new", new_args(&folder))), M6H_E_SESSION);
    same(&before, &run.status());
    assert_eq!(fs::read(folder.join("journal")).unwrap(), bytes);
    let next = run.create(&tmp.0.join("next"));
    assert_ne!(at(&next, "session"), at(&before, "session"));
    assert_eq!(at(&next, "inventory/preferences"), &text("dark"));
    run.invoke("session.undo", step(&next, "undo"));
    same(&before, &run.status());
    // The key asks first, and the row that carries the yes goes there.
    let next = run.create(&tmp.0.join("by-key"));
    asks_to_leave_for("solve", &run.pressed("Ctrl+KeyZ").unwrap_err());
    same(&next, &run.status());
    run.row("session.undo", step(&next, "undo"));
    same(&before, &run.status());
    run.close();
}

#[test]
fn reset_checkpoint_reopens_and_interrupted_publication_never_replaces_the_solve() {
    let tmp = Temp::new("checkpoint");
    let folder = tmp.0.join("solve");
    let run = Run::new();
    let start = run.create(&folder);
    run.key();
    let moved = run.status();
    let reset = run.row(
        "session.reset",
        json::object([("session", at(&start, "session").clone()), ("confirm", Value::Bool(true))]),
    );
    let checkpoint = fs::read_dir(&folder)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .find(|p| p.file_name().unwrap().to_string_lossy().starts_with("recovery-"))
        .unwrap();
    // Even a fully written journal is inadmissible until the last publication step.
    let marker = checkpoint.join("unfinished");
    fs::write(&marker, []).unwrap();
    let earlier = contents(&folder);
    let open = request("session.resume", json::object([("session", path(&checkpoint)), ("menu", menu())]));
    assert_eq!(run.send(open), M6H_E_SESSION);
    assert!(run.error().contains("unfinished"));
    assert!(earlier == contents(&folder));
    same(&reset, &run.status());
    fs::remove_file(marker).unwrap();
    // An interruption before the inventory rename must preserve the complete version.
    fs::write(checkpoint.join(".workspace-1-2"), b"{").unwrap();
    run.close();
    same_state(&moved, &run.resume(&checkpoint));
    run.close();
    same(&reset, &run.resume(&folder));
    run.close();
}

fn solve_time(run: &Run) -> Value {
    let request = br#"{"read":"solve.time"}"#;
    run.ok(unsafe { readings::m6h_solve_read(run.0, request.as_ptr(), request.len()) });
    at(&run.answer(), "value").clone()
}

#[test]
fn the_timer_stays_with_the_solve_across_practice_and_close() {
    let tmp = Temp::new("timer");
    let (solve, copy) = (tmp.0.join("solve"), tmp.0.join("practice"));
    let run = Run::new();
    run.create(&solve);
    let start = || run.invoke("session.timer.start", json::object([]));
    let report = || run.invoke("session.report", json::object([]));
    assert_eq!(at(&start(), "changed"), &Value::Bool(true));
    let entries = at(&report(), "report/entries").as_i64().unwrap();
    assert_eq!(at(&start(), "changed"), &Value::Bool(false));
    assert_eq!(at(&report(), "report/entries"), &Value::Int(entries));
    assert_eq!(at(&solve_time(&run), "running"), &Value::Bool(true));
    let args = json::object([("session", path(&copy)), ("confirm", Value::Bool(true))]);
    let practice = run.row("session.practice", args);
    assert_eq!(at(&solve_time(&run), "running"), &Value::Bool(false));
    assert_eq!(at(&solve_time(&run), "seconds"), &Value::Int(0));
    start();
    let Value::Object(mut leave) = at(&practice, "practice").clone() else { panic!() };
    leave.insert("confirm".into(), Value::Bool(true));
    run.row("session.practice", Value::Object(leave));
    let time = solve_time(&run);
    assert_eq!(at(&time, "running"), &Value::Bool(false));
    assert_eq!(at(&time, "interrupted"), &Value::Bool(false));
    assert_eq!(at(&report(), "report/time"), &time);
    assert_eq!(at(&report(), "report/entries"), &Value::Int(entries + 1));
    start();
    run.close();
    run.resume(&solve);
    assert_eq!(at(&solve_time(&run), "running"), &Value::Bool(false));
    assert_eq!(at(&report(), "report/entries"), &Value::Int(entries + 3));
    run.close();
    run.resume(&copy);
    assert_eq!(at(&solve_time(&run), "interrupted"), &Value::Bool(false));
    run.close();
}

/// The solver's window sends only the exit row, and its host goes: no close runs after it. The time is paused then, and not
/// before, since the solver may still stay. An unsaved text is kept by the exit and stays unsaved.
#[test]
fn a_host_that_goes_after_the_exit_pauses_the_time_also_beside_an_unsaved_text() {
    let tmp = Temp::new("timer-exit");
    let folder = tmp.0.join("solve");
    let mut run = Run::new();
    run.create(&folder);
    for (round, draft) in [false, true, true].into_iter().enumerate() {
        if round == 1 {
            run.draft();
        }
        run.invoke("session.timer.start", json::object([]));
        assert_eq!(at(&solve_time(&run), "running"), &Value::Bool(true));
        run.invoke("app.exit", json::object([]));
        assert_eq!(at(&solve_time(&run), "running"), &Value::Bool(true), "round {round}");
        // The last round ends with the close and its second replay as well.
        if round == 2 {
            run.close();
        }
        drop(run);
        run = Run::new();
        run.resume(&folder);
        let time = solve_time(&run);
        assert_eq!(at(&time, "interrupted"), &Value::Bool(false), "round {round}");
        assert!(time.get("notice").is_none(), "round {round}");
        assert_eq!(run.documents().len(), usize::from(draft), "round {round}");
    }
}

/// The rows of the journal in `folder`, in order.
fn journal_rows(run: &Run, folder: &Path) -> Vec<String> {
    let records = at(&run.request(json::object([("inspect", path(folder))])), "records").clone();
    records.as_array().unwrap().iter().map(|record| at(record, "row").as_str().unwrap().to_owned()).collect()
}

/// Lead 5 of the stage 3 player. The window sends the exit row before it asks the solver. Never: one who stays has their time
/// stopped by it, or the exit writes a stop and a start that nobody asked for.
#[test]
fn an_exit_that_the_solver_takes_back_leaves_the_time() {
    let tmp = Temp::new("timer-stay");
    let folder = tmp.0.join("solve");
    let run = Run::new();
    run.create(&folder);
    run.invoke("session.timer.start", json::object([]));
    let before = journal_rows(&run, &folder);
    for _ in 0..2 {
        run.invoke("app.exit", json::object([]));
        assert_eq!(at(&solve_time(&run), "running"), &Value::Bool(true));
    }
    assert_eq!(journal_rows(&run, &folder), before);
    run.key();
    run.invoke("app.exit", json::object([]));
    run.close();
    let rows = journal_rows(&run, &folder);
    let of_the_time: Vec<_> = rows.iter().filter(|row| row.starts_with("session.timer.")).collect();
    assert_eq!(of_the_time, ["session.timer.start", "session.timer.stop"]);
    assert_eq!(rows.last().map(String::as_str), Some("session.timer.stop"), "the close is what ends the time");
    run.resume(&folder);
    assert_eq!(at(&solve_time(&run), "interrupted"), &Value::Bool(false));
    run.close();
}

/// Never: a close that is refused, so that the session stays, leaves its time stopped.
#[test]
fn a_refused_close_leaves_the_time() {
    let tmp = Temp::new("timer-refused");
    let (folder, docs) = (tmp.0.join("solve"), tmp.0.join("docs"));
    fs::create_dir(&docs).unwrap();
    let run = Run::new();
    run.create(&folder);
    run.open_folder(&docs);
    run.choose_log("docs/log.c600log");
    let id = run.draft();
    // A folder stands where the log goes.
    fs::remove_file(docs.join("log.c600log")).unwrap();
    fs::create_dir_all(docs.join("log.c600log").join("held")).unwrap();
    // A time that does not run is not started by a close that is refused.
    run.stays();
    assert_eq!(at(&solve_time(&run), "running"), &Value::Bool(false));
    run.invoke("session.timer.start", json::object([]));
    for _ in 0..2 {
        run.stays();
        assert_eq!(at(&solve_time(&run), "running"), &Value::Bool(true));
    }
    run.discard(&id);
    run.close();
    run.resume(&folder);
    assert_eq!(at(&solve_time(&run), "interrupted"), &Value::Bool(false));
    run.close();
}

/// F19 of the stage 3 player: a row that opens or closes a solve refuses its arguments with the code that every other row
/// has for that, with a solve open and with none, and another session with the code of a state that is gone.
#[test]
fn a_row_of_a_solve_refuses_its_arguments_with_their_code() {
    let tmp = Temp::new("lifecycle-form");
    let folder = tmp.0.join("solve");
    let run = Run::new();
    let with = |args: Value, name: &str, value: Value| {
        let Value::Object(mut args) = args else { panic!() };
        args.insert(name.into(), value);
        Value::Object(args)
    };
    let refused = |row: &str, args: Value, code: &str, words: &str| {
        let before = contents(&tmp.0);
        assert_eq!(run.send(request(row, args)), M6H_E_SESSION, "{row}: {words}");
        assert_eq!(run.error(), format!("{code}: {words}"), "{row}");
        assert!(contents(&tmp.0) == before, "{row}: {words}");
    };
    let form = |row: &str, args: Value, words: &str| refused(row, args, "KN5:input.argument_form", words);
    let new = || new_args(&tmp.0.join("other"));
    let resume = || json::object([("session", path(&folder)), ("menu", menu())]);
    let unknown = "unknown lifecycle argument";
    for open in [false, true] {
        if open {
            run.create(&folder);
        }
        for row in ["session.new", "session.practice"] {
            form(row, with(new(), "colour", text("red")), unknown);
        }
        form("session.reset", with(json::object([("confirm", Value::Bool(true))]), "colour", text("red")), unknown);
        form("session.resume", with(resume(), "colour", text("red")), unknown);
        form("session.new", with(new(), "puzzle", text("cube")), "puzzle must be `jumble-off` or `jumble-on`");
        form("session.new", with(new(), "puzzle", Value::Int(1)), "puzzle must be `jumble-off` or `jumble-on`");
        form("session.new", with(new(), "session", Value::Int(1)), "a new session folder is required");
        form("session.new", with(new(), "session", text("solve")), "use an absolute session folder");
        form("session.resume", with(resume(), "session", text("solve")), "use an absolute session folder");
        form("session.resume", json::object([("menu", menu())]), "a session folder is required");
        form("session.practice", with(new(), "open", Value::Int(1)), "`open` must be true or false");
    }
    let other = with(reset_args(&run.status()), "session", text("another"));
    refused("session.reset", other, "KN5:stale.revision_changed", "another session is open");
    run.close();
}

/// Never: a reset that is refused stops the time of the solve that stays.
#[test]
fn a_refused_reset_leaves_the_time() {
    let tmp = Temp::new("timer-reset");
    let folder = tmp.0.join("solve");
    let run = Run::new();
    run.create(&folder);
    (0..3).for_each(|_| run.key());
    run.invoke("session.timer.start", json::object([]));
    let lock = |orbits: Vec<Value>| {
        run.invoke(
            "protection.orbit.set",
            json::object([("orbits", Value::Array(orbits)), ("confirm", Value::Bool(true))]),
        )
    };
    lock(vec![Value::Int(0)]);
    let before = run.status();
    let reset = || request("session.reset", reset_args(&before));
    assert_eq!(run.send(reset()), M6H_E_SESSION);
    assert!(run.error().contains("KN2:protection.orbit_would_move"), "{}", run.error());
    same(&before, &run.status());
    assert_eq!(at(&solve_time(&run), "running"), &Value::Bool(true));
    // Unlocked, it goes through and stops the time.
    lock(vec![]);
    run.ok(run.send(reset()));
    assert_eq!(at(&solve_time(&run), "running"), &Value::Bool(false));
    run.close();
}

/// Never: the exit of a session that has no document service leaves the time running, and the next opening
/// tells of an interruption.
#[test]
fn the_exit_by_the_journal_alone_pauses_the_time() {
    let tmp = Temp::new("timer-journal");
    let folder = tmp.0.join("solve");
    let run = Run::new();
    let Value::Object(mut args) = new_args(&folder) else { panic!() };
    args.insert("puzzle".into(), text("jumble-on"));
    run.row("session.new", Value::Object(args));
    run.invoke("session.timer.start", json::object([]));
    assert_eq!(at(&solve_time(&run), "running"), &Value::Bool(true));
    run.invoke("app.exit", json::object([]));
    assert_eq!(at(&solve_time(&run), "running"), &Value::Bool(true));
    drop(run);
    let run = Run::new();
    run.resume(&folder);
    assert_eq!(at(&solve_time(&run), "interrupted"), &Value::Bool(false));
    run.close();
}

#[test]
fn a_dropped_host_leaves_one_interruption_on_accepted_resume() {
    let tmp = Temp::new("timer-drop");
    let folder = tmp.0.join("solve");
    let run = Run::new();
    run.create(&folder);
    run.invoke("session.timer.start", json::object([]));
    drop(run);
    let run = Run::new();
    run.resume(&folder);
    let first = solve_time(&run);
    assert_eq!(at(&first, "running"), &Value::Bool(false));
    assert_eq!(at(&first, "interrupted"), &Value::Bool(true));
    assert!(first.get("notice").is_some());
    assert!(solve_time(&run).get("notice").is_none());
    let entries = run.invoke("session.report", json::object([]));
    run.close();
    run.resume(&folder);
    assert!(solve_time(&run).get("notice").is_none());
    let again = run.invoke("session.report", json::object([]));
    assert_eq!(at(&again, "report"), at(&entries, "report"));
    run.close();
}

#[test]
fn a_timer_pauses_before_the_previous_solve_is_copied_and_before_undoing_new() {
    let tmp = Temp::new("timer-switch");
    let (first, second) = (tmp.0.join("first"), tmp.0.join("second"));
    let run = Run::new();
    run.create(&first);
    run.invoke("session.timer.start", json::object([]));
    run.create(&second);
    assert_eq!(at(&solve_time(&run), "running"), &Value::Bool(false));
    run.invoke("session.timer.start", json::object([]));
    run.invoke("session.undo", step(&run.status(), "undo"));
    assert_eq!(at(&run.status(), "folder"), &path(&first));
    let time = solve_time(&run);
    assert_eq!(at(&time, "running"), &Value::Bool(false));
    assert_eq!(at(&time, "interrupted"), &Value::Bool(false));
    assert!(at(&time, "seconds").as_i64().is_some());
    run.close();
}

#[test]
fn a_failed_timer_pause_does_not_prevent_closing() {
    let tmp = Temp::new("timer-write");
    let folder = tmp.0.join("solve");
    let run = Run::new();
    run.create(&folder);
    run.invoke("session.timer.start", json::object([]));
    c600_session::command_store::fail_journal_sync(1, false);
    run.close();
    run.resume(&folder);
    assert_eq!(at(&solve_time(&run), "interrupted"), &Value::Bool(true));
    run.close();
}

/// The `solve` as a kill of the program at this moment leaves it, in `to`.
fn kill(solve: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(solve).unwrap() {
        let (from, to) = (entry.as_ref().unwrap().path(), to.join(entry.unwrap().file_name()));
        match from.is_dir() {
            true => kill(&from, &to),
            false => drop(fs::copy(&from, &to).unwrap()),
        }
    }
}

/// The texts while the program runs (`c600_session::documents::keeper`), through the C interface: a kill is a copy of the
/// solve's folder that another program opens. What must never happen here: a text that was typed is gone, one that was thrown
/// away is back, and either of them is in the solve that was opened next.
#[test]
fn unsaved_texts_outlive_a_kill_and_stay_in_their_own_solve() {
    let temp = Temp::new("keeper");
    let [one, two] = ["one", "two"].map(|name| temp.0.join(name));
    let (run, mut news) = (Run::new(), 0);
    run.ok(unsafe { m6h_keep_texts(run.0, 1, &mut news) });
    assert_eq!(news, 0, "before the first session");
    run.create(&one);
    let id = run.draft();
    let opening = run.expected(None);
    // The window loses the front.
    run.kept(&one);
    // The window sees the same documents, and no row ran.
    assert_eq!(run.expected(None), opening);
    run.drafted(&id);
    let killed = temp.0.join("killed");
    kill(&one, &killed);
    {
        let next = Run::new();
        next.resume(&killed);
        next.drafted(&id);
        next.ok(unsafe { m6h_documents(next.0) });
        let told = next.answer();
        assert_eq!(at(&told, "drafts/back"), &Value::Array(vec![text(&id)]));
        assert_eq!(at(&told, "keeping"), &Value::Null);
        next.discard(&id);
        next.close();
    }
    // The text is thrown away, and another solve begins at once.
    run.discard(&id);
    run.create(&two);
    let after = temp.0.join("after");
    kill(&one, &after);
    assert!(run.documents().is_empty() && !two.join(SAVES).join("recovery.json").exists());
    let other = run.draft();
    run.kept(&two);
    run.discard(&other);
    run.resume(&one);
    assert!(run.documents().is_empty(), "a text came back that was thrown away");
    run.close();
    let next = Run::new();
    next.resume(&after);
    assert!(next.documents().is_empty(), "a text came back after the kill that was thrown away");
    next.close();
}

/// A place that takes nothing: the window is told of it once, the documents go on as they were, and once the place is free the
/// text is written and nothing is left to tell.
#[test]
fn a_place_that_takes_no_text_is_told_and_tried_again() {
    let temp = Temp::new("keeper-trouble");
    let (run, one, mut news) = (Run::new(), temp.0.join("one"), 0);
    run.create(&one);
    let saves = one.join(SAVES);
    fs::write(&saves, b"in the way").unwrap();
    let id = run.draft();
    let end = std::time::Instant::now() + std::time::Duration::from_secs(60);
    let mut until = |changed: u64| loop {
        run.ok(unsafe { m6h_keep_texts(run.0, 0, &mut news) });
        if news == changed {
            break run.ok(unsafe { m6h_documents(run.0) });
        }
        assert!(std::time::Instant::now() < end, "{news} and not {changed}");
        std::thread::sleep(std::time::Duration::from_millis(5));
    };
    until(1);
    let told = run.answer();
    assert!(["keeping/code", "keeping/message"].iter().all(|of| at(&told, of).as_str().is_some()), "{told:?}");
    run.drafted(&id);
    fs::remove_file(&saves).unwrap();
    until(2);
    assert_eq!(at(&run.answer(), "keeping"), &Value::Null);
    assert!(saves.join("recovery.json").exists());
    run.discard(&id);
    run.close();
}

#[test]
fn practice_isolated_and_return_requires_confirmation() {
    let tmp = Temp::new("practice");
    let folder = tmp.0.join("solve");
    let fixture = tmp.0.join("fixture");
    let assets = repo().join("assets");
    let kernel = Arc::new(c600_kernel::Kernel::load(&assets).unwrap());
    fixture::write(kernel, &assets, Path::new(menu().as_str().unwrap()), &fixture, &["KeyK"]).unwrap();
    let run = Run::new();
    let Value::Object(mut start) = new_args(&folder) else { panic!() };
    let inventory =
        json::parse(br#"{"active":null,"tabs":[],"preferences":"night","start_actions":[{"cap":1,"item":5}]}"#)
            .unwrap();
    start.insert("inventory".into(), inventory);
    run.row("session.new", Value::Object(start));
    run.key();
    let before = run.status();
    let journal = fs::read(folder.join("journal")).unwrap();
    let noted = notes(&folder);
    let practice = tmp.0.join("practice");
    let args = json::object([
        ("session", path(&practice)),
        ("fixture", path(&fixture.join("fixture.json"))),
        ("confirm", Value::Bool(true)),
    ]);
    // The on-disk fixture is genuine, but its advertised letters are wrong.
    // This fails after the practice journal has been created.
    let record = fixture.join("fixture.json");
    let saved = fs::read(&record).unwrap();
    let Value::Object(mut broken) = json::parse(&saved).unwrap() else { panic!() };
    broken.insert("committed".into(), Value::Array(vec![json::object([])]));
    fs::write(&record, Value::Object(broken).canonical()).unwrap();
    assert_eq!(run.send(request("session.practice", args.clone())), M6H_E_SESSION);
    assert!(!practice.exists());
    same(&before, &run.status());
    fs::write(record, saved).unwrap();
    let old_job = run.start_job();
    let copy = run.row("session.practice", args);
    let practice_job = run.start_job();
    assert_ne!(old_job, practice_job);
    assert_eq!(run.finish(old_job), Value::Null);
    assert_ne!(run.finish(practice_job), Value::Null);
    assert_ne!(at(&copy, "session"), at(&before, "session"));
    assert_eq!(at(&copy, "revision/digest"), at(&copy, "practice/fixture"));
    assert_eq!(notes(&practice), [""; 0], "a practice copy begins without notes");
    run.key();
    assert_eq!(notes(&practice).len(), 1);
    assert_eq!(notes(&folder), noted);
    assert_eq!(fs::read(folder.join("journal")).unwrap(), journal);
    assert!(c600_session::command_store::SessionDisk::existing(&folder).is_err());
    let mut leave = at(&copy, "practice").clone();
    assert_eq!(run.send(request("session.practice", leave.clone())), M6H_E_SESSION);
    if let Value::Object(args) = &mut leave {
        args.insert("confirm".into(), Value::Bool(true));
    }
    let returned = run.row("session.practice", leave);
    same(&before, &returned);
    assert_ne!(at(&before, "revision/epoch"), at(&returned, "revision/epoch"));
    run.close();
    same(&before, &run.resume(&folder));
    run.close();
}

#[test]
fn jumble_journal_exits_and_reopens_in_its_own_mode() {
    let tmp = Temp::new("jumble");
    let folder = tmp.0.join("solve");
    let run = Run::new();
    let start = run.create(&folder);
    run.invoke("jumble.on", json::object([("revision", at(&start, "revision").clone())]));
    let on = run.status();
    run.invoke("app.exit", json::object([]));
    run.close();
    let reopened = run.row(
        "session.resume",
        json::object([("session", path(&folder)), ("menu", menu()), ("puzzle", text("jumble-off"))]),
    );
    same(&on, &reopened);
    run.key();
    let moved = run.status();
    assert_ne!(at(&on, "revision/digest"), at(&moved, "revision/digest"));
    let reset = run.row(
        "session.reset",
        json::object([("session", at(&moved, "session").clone()), ("confirm", Value::Bool(true))]),
    );
    assert_eq!(at(&on, "revision/digest"), at(&reset, "revision/digest"));
    run.invoke("session.undo", step(&reset, "undo"));
    run.close();
    let again = run.resume(&folder);
    assert_eq!(at(&again, "revision/digest"), at(&moved, "revision/digest"));
    run.invoke("session.undo", step(&again, "undo"));
    run.invoke("session.undo", step(&run.status(), "undo"));
    assert_eq!(at(&run.status(), "revision/mode"), &text("jumble_off"));
    run.invoke("app.exit", json::object([]));
    run.close();
}

/// W13: a solve that had Jumble on goes into a log as any other. Its check turns every step again under the session's own
/// menu and says the poses that the log ends with, and why an import can not take it over; the exit leaves the solve's own log.
#[test]
fn a_solve_that_had_jumble_on_is_exported_checked_and_left_with_its_log() {
    let tmp = Temp::new("jumble-log");
    let (folder, docs) = (tmp.0.join("solve"), tmp.0.join("docs"));
    fs::create_dir(&docs).unwrap();
    let run = Run::new();
    run.create(&folder);
    run.open_folder(&docs);
    let none = || json::object([]);
    let now = || at(&run.status(), "revision").clone();
    let checked = |file: &str| {
        let args = [("history", text("session")), ("format", text("c600log")), ("destination", text(file))];
        run.ended(&run.invoke("file.log.export", json::object(args)));
        run.result(&run.invoke("file.log.check", json::object([("file", text(file))])))
    };
    run.key();
    let labels = at(&now(), "digest").clone();
    run.invoke("jumble.on", json::object([("revision", now())]));
    run.key();
    let poses = at(&now(), "digest").clone();
    let check = checked("docs/on.c600log");
    let ends = ["passed", "state", "poses"].map(|key| at(&check, key));
    assert_eq!(ends, [&Value::Bool(true), &Value::Null, &poses]);
    let unproved = text("KN4:input.branch_path_unproved");
    assert_eq!(at(&check, "no_import/code"), &unproved);
    let file = json::object([("file", text("docs/on.c600log")), ("sha256", at(&check, "sha256").clone())]);
    let import = run.asked("file.log.import", json::object([("checked", file), ("confirm", Value::Bool(true))]));
    assert_eq!((at(&import, "status/error/code"), at(&now(), "digest")), (&unproved, &poses));

    run.invoke("session.undo", step(&run.status(), "undo"));
    run.invoke("jumble.off", json::object([("revision", now())]));
    let check = checked("docs/off.c600log");
    assert_eq!((at(&check, "passed"), at(&check, "state")), (&Value::Bool(true), &labels));
    assert_eq!((check.get("poses"), at(&check, "no_import/code")), (None, &unproved));

    run.invoke("app.exit", none());
    run.close();
    let check = json::parse(read(|b, n, s| unsafe { m6h_check(run.0, b, n, s) }).as_bytes()).unwrap();
    let own = fs::read(folder.join(SAVES).join("session.c600log")).expect("the solve's own log");
    assert_eq!(at(&check, "log/file"), &text("session.c600log"));
    assert_eq!(at(&check, "log/sha256"), &text(&c600_digest::sha256_hex(&own)));
    assert_eq!(at(&check, "log/unwritten"), &Value::Null);
}

/// The notes of time and origin beside a session's journal, as lines; none without a file.
fn notes(folder: &Path) -> Vec<String> {
    let text = fs::read_to_string(folder.join("notes")).unwrap_or_default();
    text.lines().map(str::to_owned).collect()
}

/// Every copy of a solve carries its notes. A solve that starts, and a practice copy, begin without those of the solve
/// before them, and a copy whose notes cannot be read or are missing is still a whole copy of the solve.
#[test]
fn the_copies_of_a_solve_carry_its_notes_and_no_new_solve_inherits_them() {
    let tmp = Temp::new("notes");
    let (a, b) = (tmp.0.join("a"), tmp.0.join("b"));
    let run = Run::new();
    run.create(&a);
    run.key();
    let first = notes(&a);
    assert_eq!(first.len(), 2, "the start of the solve and one turn");
    assert!(first[1].contains(r#""origin":{"kind":"turn"}"#), "{}", first[1]);
    let start = run.create(&b);
    assert_eq!(notes(&b.join("previous")), first);
    let own = notes(&b);
    assert_eq!(own.len(), 1);
    assert_eq!(notes(&a), first);
    let reset = || json::object([("session", at(&start, "session").clone()), ("confirm", Value::Bool(true))]);
    run.key();
    let before = notes(&b);
    let recoveries = || {
        let entries = fs::read_dir(&b).unwrap().map(|entry| entry.unwrap().path());
        entries.filter(|p| p.file_name().unwrap().to_string_lossy().starts_with("recovery-")).collect::<Vec<_>>()
    };
    run.row("session.reset", reset());
    let copy = recoveries().pop().unwrap();
    assert_eq!((before.len(), notes(&copy)), (2, before.clone()));
    assert_eq!(notes(&b).len(), 3, "the reset has its own note");
    // Without the file the reset and its recovery copy are made as before.
    fs::remove_file(b.join("notes")).unwrap();
    fs::create_dir(b.join("notes")).unwrap();
    run.row("session.reset", reset());
    let bare = recoveries().into_iter().find(|p| *p != copy).unwrap();
    assert!(!bare.join("notes").exists());
    // The file is gone, as in a solve from before there were notes: the copy is made, and the reset begins a new file.
    fs::remove_dir(b.join("notes")).unwrap();
    run.row("session.reset", reset());
    let gone = recoveries().into_iter().find(|p| *p != copy && *p != bare).unwrap();
    assert!(!gone.join("notes").exists());
    assert_eq!(notes(&b).iter().filter(|line| !line.is_empty()).count(), 1);
    run.close();
    run.resume(&bare);
    run.close();
}

/// Every entry in the folder, an empty folder too.
fn contents(path: &Path) -> std::collections::BTreeMap<PathBuf, Vec<u8>> {
    let mut result = std::collections::BTreeMap::new();
    for e in fs::read_dir(path).unwrap() {
        let p = e.unwrap().path();
        if p.is_dir() {
            result.extend(contents(&p));
            result.insert(p, Vec::new());
        } else {
            // Windows denies even a read of the exclusively locked zero-length lock file.
            let bytes = if p.metadata().unwrap().len() == 0 { Vec::new() } else { fs::read(&p).unwrap() };
            result.insert(p, bytes);
        }
    }
    result
}

#[test]
fn refused_resume_keeps_every_byte_and_does_not_retire_the_live_solve() {
    use c600_session::journal::{frame, scan};
    let tmp = Temp::new("admission");
    let folder = tmp.0.join("candidate");
    let run = Run::new();
    run.create(&folder);
    run.key();
    run.close();
    // Without the folder that its first save made, the candidate shows one that a refusal makes.
    fs::remove_dir_all(folder.join("saves")).unwrap();
    let active = tmp.0.join("active");
    let before = run.create(&active);
    let open = request("session.resume", json::object([("session", path(&folder)), ("menu", menu())]));
    let refuse = || {
        let bytes = contents(&folder);
        assert_eq!(run.send(open.clone()), M6H_E_SESSION);
        let reason = run.error();
        assert!(!reason.is_empty());
        assert!(bytes == contents(&folder), "a refused session changed");
        same(&before, &run.status());
        reason
    };
    let lock = c600_session::command_store::SessionDisk::existing(&folder).unwrap();
    assert!(refuse().contains("locked"));
    drop(lock);
    let file = folder.join("journal");
    let bytes = fs::read(&file).unwrap();
    let mut damaged = bytes.clone();
    let interior = damaged.len() - 40;
    damaged[interior] ^= 1;
    fs::write(&file, damaged).unwrap();
    let reason = refuse();
    assert!(reason.contains("damaged"), "{reason}");
    let locked = c600_session::command_store::SessionDisk::existing(&folder).unwrap();
    let read = locked.inspect().unwrap();
    assert!(read.damaged.is_some() && !read.transactions.is_empty());
    drop(locked);
    let unchanged = contents(&folder);
    let summary = run.request(json::object([("inspect", path(&folder))]));
    assert!(at(&summary, "damage").as_str().unwrap().contains("damaged"));
    let records = at(&summary, "records").as_array().unwrap();
    assert_eq!(records.len(), read.transactions.len());
    assert_eq!(at(&records[0], "row"), &text("session.new"));
    assert!(unchanged == contents(&folder));
    same(&before, &run.status());
    for key in ["format", "profile", "model_id", "post"] {
        let mut payloads = scan(&bytes).payloads;
        let index = if key == "post" { payloads.len() - 1 } else { 0 };
        let Value::Object(mut record) = json::parse(&payloads[index]).unwrap() else { panic!() };
        match key {
            "format" => {
                record.insert(key.into(), text("future"));
            }
            "profile" => {
                record.insert(key.into(), text("research"));
            }
            other => {
                let part = if other == "post" { "transaction" } else { "identity" };
                let Value::Object(fields) = record.get_mut(part).unwrap() else { panic!() };
                fields.insert(key.into(), text(&"0".repeat(64)));
            }
        }
        payloads[index] = Value::Object(record).canonical().into_bytes();
        fs::write(&file, payloads.iter().flat_map(|p| frame(p)).collect::<Vec<_>>()).unwrap();
        let reason = refuse();
        if key == "format" {
            assert!(reason.contains("unsupported command session format"), "{reason}");
        }
        if key == "profile" {
            let unchanged = contents(&folder);
            assert_eq!(run.send(json::object([("inspect", path(&folder))])), M6H_E_SESSION);
            assert!(run.error().contains("profile"));
            assert!(unchanged == contents(&folder));
        }
    }
    fs::write(&file, bytes).unwrap();
    let inventory = folder.join("workspace.json");
    let original = fs::read(&inventory).unwrap();
    let Value::Object(mut record) = json::parse(&original).unwrap() else { panic!() };
    record.insert("order".into(), text(&"0".repeat(64)));
    fs::write(&inventory, Value::Object(record).canonical()).unwrap();
    assert!(refuse().contains("menu"));
    fs::write(&inventory, original).unwrap();
    run.key();
    assert_ne!(at(&before, "revision/digest"), at(&run.status(), "revision/digest"));
    run.close();
}

#[test]
fn refused_staging_removes_only_the_new_folder() {
    let tmp = Temp::new("stage");
    let run = Run::new();
    let live = tmp.0.join("live");
    run.create(&live);
    run.key();
    let before = run.status();
    let earlier = contents(&live);
    let target = tmp.0.join("candidate");
    let Value::Object(mut args) = new_args(&target) else { panic!() };
    args.insert("inventory".into(), json::object([]));
    assert_eq!(run.send(request("session.new", Value::Object(args))), M6H_E_SESSION);
    assert!(!target.exists());
    same(&before, &run.status());
    assert!(earlier == contents(&live));
    let foreign = tmp.0.join("foreign");
    fs::create_dir(&foreign).unwrap();
    fs::write(foreign.join("keep"), b"private").unwrap();
    assert_eq!(run.send(request("session.new", new_args(&foreign))), M6H_E_SESSION);
    assert_eq!(fs::read(foreign.join("keep")).unwrap(), b"private");
    assert!(!foreign.join("objects").exists());
    let reset = json::object([("session", at(&before, "session").clone())]);
    assert_eq!(run.send(request("session.reset", reset.clone())), M6H_E_SESSION);
    assert!(earlier == contents(&live));
    run.close();
}

fn menu_b() -> Value {
    path(&repo().join("research/jumbling/fixtures/wj-I_b.json"))
}

#[test]
fn a_reset_that_fails_keeps_and_names_its_copy() {
    let tmp = Temp::new("reset-fate");
    let folder = tmp.0.join("solve");
    let run = Run::new();
    let start = run.create(&folder);
    run.key();
    let moved = run.status();
    let reset = request("session.reset", reset_args(&start));
    let clean = contents(&folder);
    c600_session::command_store::fail_journal_sync(1, false);
    assert_eq!(run.send(reset.clone()), M6H_E_SESSION);
    let first = named_copy(&folder, &run.error());
    fs::remove_dir_all(first).unwrap();
    assert!(contents(&folder) == clean);
    same(&moved, &run.status());
    c600_session::command_store::fail_journal_sync(1, true);
    assert_eq!(run.send(reset), M6H_E_SESSION);
    let reason = run.error();
    let backup = named_copy(&folder, &reason);
    assert!(reason.contains("unknown_outcome"), "{reason}");
    assert_eq!(at(&run.answer(), "recovery_folder"), &path(&backup));
    assert_eq!(fs::read(backup.join("journal")).unwrap(), clean[&folder.join("journal")]);
    drop(run);
    let run = Run::new();
    assert_eq!(at(&run.resume(&folder), "revision/digest"), at(&start, "revision/digest"));
    run.close();
    same_state(&moved, &run.resume(&backup));
    run.close();
}

/// P8-57: a reset goes on only when its copy opens as the solve that is open, with the texts of that solve.
#[test]
fn a_reset_needs_a_copy_that_opens_as_the_open_solve() {
    let tmp = Temp::new("reset-copy");
    let folder = tmp.0.join("solve");
    let run = Run::new();
    let start = run.create(&folder);
    run.key();
    let file = folder.join("workspace.json");
    let earlier = fs::read(&file).unwrap();
    let texts = json::parse(br#"{"active":null,"tabs":[],"preferences":"dark","start_actions":[]}"#).unwrap();
    let texts = json::object([("revision", at(&run.status(), "revision").clone()), ("inventory", texts)]).canonical();
    run.ok(unsafe { m6h_session_inventory(run.0, texts.as_ptr(), texts.len()) });
    let whole = fs::read(&file).unwrap();
    let before = run.status();
    let other = Run::new();
    other.create(&tmp.0.join("other"));
    other.close();
    let foreign = fs::read(tmp.0.join("other/workspace.json")).unwrap();
    for (what, bytes) in [
        ("missing", None),
        ("cut", Some(whole[..whole.len() / 2].to_vec())),
        ("not an inventory", Some(b"{}".to_vec())),
        ("another solve's", Some(foreign)),
        ("an earlier one", Some(earlier)),
    ] {
        match bytes {
            None => fs::remove_file(&file).unwrap(),
            Some(bytes) => fs::write(&file, bytes).unwrap(),
        }
        let left = contents(&folder);
        assert_eq!(run.send(request("session.reset", reset_args(&start))), M6H_E_SESSION, "{what}");
        assert!(contents(&folder) == left, "{what}: {}", run.error());
        same(&before, &run.status());
    }
    fs::write(&file, &whole).unwrap();
    let copy = named_copy(&folder, &run.row("session.reset", reset_args(&start)).canonical());
    run.close();
    same_state(&before, &run.resume(&copy));
    run.close();
}

/// Rule 3, P8-60: the solve that waits behind a practice copy is looked at again before anybody returns to it. The
/// practice stays open until the folder may be a solve again.
#[test]
fn a_return_from_practice_looks_at_the_folder_again() {
    let tmp = Temp::new("return");
    let folder = tmp.0.join("above/solve");
    fs::create_dir(tmp.0.join("above")).unwrap();
    let fixture = tmp.0.join("fixture");
    let assets = repo().join("assets");
    let kernel = Arc::new(c600_kernel::Kernel::load(&assets).unwrap());
    fixture::write(kernel, &assets, Path::new(menu().as_str().unwrap()), &fixture, &["KeyK"]).unwrap();
    let run = Run::new();
    run.create(&folder);
    run.key();
    let before = run.status();
    let args = json::object([
        ("session", path(&tmp.0.join("practice"))),
        ("fixture", path(&fixture.join("fixture.json"))),
        ("confirm", Value::Bool(true)),
    ]);
    let copy = run.row("session.practice", args);
    let Value::Object(mut leave) = at(&copy, "practice").clone() else { panic!() };
    leave.insert("confirm".into(), Value::Bool(true));
    let leave = Value::Object(leave);
    for (put, why) in [
        ("above/solve/unfinished", "was not finished"),
        ("above/solve/creating", "was not finished"),
        ("above/solve/research/session", "LG3:capability.grant_mismatch"),
        ("above/solve/objects/theirs/research/session", "LG3:capability.grant_mismatch"),
        ("above/research/session", "LG3:capability.grant_mismatch"),
    ] {
        let put = tmp.0.join(put);
        fs::create_dir_all(put.parent().unwrap()).unwrap();
        fs::write(&put, b"").unwrap();
        let left = contents(&tmp.0.join("above"));
        assert_eq!(run.send(request("session.practice", leave.clone())), M6H_E_SESSION, "{put:?}");
        assert!(run.error().contains(why), "{put:?}: {}", run.error());
        assert!(contents(&tmp.0.join("above")) == left, "{put:?}");
        same(&copy, &run.status());
        fs::remove_file(&put).unwrap();
    }
    same(&before, &run.row("session.practice", leave));
    run.close();
}

#[test]
fn origin_epoch_and_failed_opening_undo_leave_the_new_session_retryable() {
    use c600_session::command_store::{fail_journal_sync, SessionDisk};
    let tmp = Temp::new("epoch");
    let a = tmp.0.join("a");
    let b = tmp.0.join("b");
    let run = Run::new();
    let earlier = run.create(&a);
    let next = run.jumble(&b);
    let undo = request("session.undo", step(&next, "undo"));
    let previous = contents(&b);
    let epoch = || SessionDisk::existing(&a).unwrap().inspect().unwrap().epochs.len();
    let initial = epoch();
    for fail_at in 1..=3 {
        fail_journal_sync(fail_at, false);
        assert_eq!(run.send(undo.clone()), M6H_E_SESSION, "append {fail_at}");
        same(&next, &run.status());
        assert!(previous == contents(&b), "append {fail_at} consumed B");
        assert_eq!(epoch(), initial + fail_at - 1, "accept A before B, then release its lock");
    }
    fail_journal_sync(1, true);
    assert_eq!(run.send(undo), M6H_E_SESSION);
    assert!(run.error().contains("opening epoch needs recovery"));
    assert_eq!(epoch(), initial + 3);
    same(&next, &run.status());
    assert!(previous == contents(&b));
    run.invoke("session.undo", step(&next, "undo"));
    same(&earlier, &run.status());
    run.close();
    assert_eq!(at(&run.resume(&b), "mechanical/cursor"), &Value::Int(0));
    run.close();
}

/// An orbit that the solver works on in a new solve is a step of the desk and a lock is one of no history (ADR-D01.14), so
/// the undo of the moves takes the opening back. Never: the earlier solve gets the step or the lock, or the new solve
/// loses one of them or the step's undo.
#[test]
fn the_undo_of_an_opening_leaves_the_new_solve_its_desk() {
    let tmp = Temp::new("opening-desk");
    let run = Run::new();
    run.create(&tmp.0.join("a"));
    run.key();
    run.invoke("protection.orbit.set", locks(&[1]));
    let earlier = run.status();
    let folder = tmp.0.join("b");
    run.create(&folder);
    run.invoke("orbit.switch", orbit(33));
    run.invoke("protection.orbit.set", locks(&[2]));
    run.invoke("orbit.switch", orbit(30));
    run.invoke("desk.undo", desk(&run.status(), "undo"));
    let edited = run.status();
    assert_eq!(working(&run), Value::Int(33));
    assert_eq!((at(&edited, "desk/cursor"), at(&edited, "desk/length")), (&Value::Int(1), &Value::Int(2)));
    let journal = fs::read(folder.join("journal")).unwrap();
    run.invoke("session.undo", step(&edited, "undo"));
    same(&earlier, &run.status());
    let left = fs::read(folder.join("journal")).unwrap();
    assert!(left.starts_with(&journal), "the undo of its opening comes after all that the new solve has");
    run.close();
    let resumed = run.resume(&folder);
    for field in ["desk/cursor", "desk/length", "desk/undo/target", "desk/redo/target", "protection", "revision/digest"]
    {
        assert_eq!(at(&resumed, field), at(&edited, field), "{field}");
    }
    // A name counts in the solve that it was given in, so this one waits until the opening stands again.
    assert_eq!(working(&run), Value::Null);
    run.invoke("session.redo", step(&resumed, "redo"));
    assert_eq!(working(&run), Value::Int(33));
    run.invoke("desk.redo", desk(&run.status(), "redo"));
    assert_eq!(working(&run), Value::Int(30));
    for left in [Value::Int(33), Value::Null] {
        run.invoke("desk.undo", desk(&run.status(), "undo"));
        assert_eq!((working(&run), at(&run.status(), "protection").canonical().as_str()), (left, "[2]"));
    }
    run.close();
}

#[test]
fn editing_key_after_redo_of_first_action_never_undoes_it() {
    let tmp = Temp::new("edit-redo");
    let run = Run::new();
    let folder = tmp.0.join("b");
    let b = run.jumble(&folder);
    run.invoke("session.undo", step(&b, "undo"));
    run.invoke("session.redo", step(&run.status(), "redo"));
    let first = run.status();
    assert_eq!(at(&first, "mechanical/cursor"), &Value::Int(1));
    let before = contents(&folder);
    run.ok(unsafe { m6h_set_focus(run.0, M6H_FOCUS_TEXT) });
    run.key();
    assert!(contents(&folder) == before);
    same(&first, &run.status());
    run.close();
}

/// The window's focus does not move with the session: the place stays, and the router of the next session has it. Only
/// the preview on the screen goes with the session that showed it.
#[test]
fn a_new_session_keeps_the_place_of_the_focus() {
    let tmp = Temp::new("place");
    let run = Run::new();
    run.ok(unsafe { preview::m6h_preview_bind(run.0, Some(previews::poses), Some(previews::transform)) });
    let facts = || {
        let mut facts = M6hPressFacts::default();
        run.ok(unsafe { m6h_press_facts(run.0, &mut facts) });
        facts
    };
    let editor = M6hPressFacts { place: M6H_FOCUS_EDITOR, route: M6H_ROUTE_PREPARE, ..Default::default() };
    run.create(&tmp.0.join("a"));
    run.ok(unsafe { m6h_set_focus(run.0, M6H_FOCUS_EDITOR) });
    let draft = json::parse(br#"{"draft":{"recipe":[{"kind":"word","moves":[3]}]}}"#).unwrap();
    run.invoke("operation.preview", draft);
    let mut rows = [M6hPresented::default(); 8];
    let mut count = 0;
    unsafe {
        run.ok(m6h_set_pane(run.0, 0, VIEW.0, 0, 0, SIZE.0, SIZE.1, 0));
        run.ok(m6h_set_pane_flags(run.0, 0, 2));
        for _ in 0..2 {
            (*run.1).fake.complete();
            run.ok(m6h_pump(run.0));
        }
        run.ok(m6h_frame(run.0, &mut M6hFrame::default()));
        (*run.1).fake.complete();
        let newest = (*run.1).fake.submitted.len() as u64;
        assert!((*run.1).fake.show(newest));
        run.ok(m6h_read_presented(run.0, rows.as_mut_ptr(), 8, &mut count));
    }
    assert_eq!((facts().place, facts().screen), (M6H_FOCUS_EDITOR, M6H_SCREEN_PREVIEW));

    let next = run.create(&tmp.0.join("b"));
    run.key();
    same(&next, &run.status());
    assert_eq!(facts(), editor);

    // With no session open the place stays as well, and a focus that moves meanwhile is the next session's.
    run.close();
    assert_eq!(facts(), M6hPressFacts { route: 0, ..editor });
    let next = run.create(&tmp.0.join("c"));
    run.key();
    same(&next, &run.status());
    run.close();
    assert_eq!(unsafe { m6h_set_focus(run.0, M6H_FOCUS_PUZZLE) }, M6H_E_SESSION);
    let next = run.create(&tmp.0.join("d"));
    run.key();
    assert_ne!(at(&next, "revision/digest"), at(&run.status(), "revision/digest"));
    run.close();
}

/// An undo that the window held back is the opening's if it was pressed outside a text field, wherever the focus is when it
/// is posted, and asks before it leaves the solve; one that was pressed in the editor is the text's.
#[test]
fn an_undo_held_back_by_the_window_acts_where_it_was_pressed() {
    let tmp = Temp::new("held-undo");
    let run = Run::new();
    run.create(&tmp.0.join("a"));
    run.key();
    let next = run.create(&tmp.0.join("b"));
    let undo = |place: u32| {
        let (chord, facts) = ("Ctrl+KeyZ", M6hPressFacts { place, ..Default::default() });
        let mut answer = M6hKeyAnswer::default();
        let mut ticket = 0;
        unsafe {
            run.ok(m6h_key_post_as(run.0, chord.as_ptr(), chord.len(), 0, 0, 0, 0, &facts, &mut ticket));
            run.ok(m6h_key_up(run.0, chord.as_ptr(), chord.len()));
            run.ok(m6h_key_drain(run.0));
            run.ok(m6h_key_poll(run.0, &mut answer));
        }
        assert_eq!(answer.ticket, ticket);
        (answer.code, answer.press)
    };
    assert_eq!(undo(M6H_FOCUS_EDITOR), (M6H_OK, M6H_PRESS_NONE));
    same(&next, &run.status());
    run.ok(unsafe { m6h_set_focus(run.0, M6H_FOCUS_EDITOR) });
    assert_eq!(undo(M6H_FOCUS_PUZZLE).0, M6H_E_SESSION);
    asks_to_leave_for("a", &run.error());
    same(&next, &run.status());
    run.close();
}

/// K2, never: the draft route goes along into another solve, or a key of the draft that the window held back until the undo
/// had opened the earlier solve turns that one. It was pressed in the draft, so it turns nothing there.
#[test]
fn a_key_of_the_draft_behind_an_undo_that_opens_the_earlier_solve_turns_nothing() {
    let tmp = Temp::new("draft-undo");
    let run = Run::new();
    run.create(&tmp.0.join("a"));
    run.key();
    let before = run.status();
    run.create(&tmp.0.join("b"));
    let facts = || {
        let mut facts = M6hPressFacts::default();
        run.ok(unsafe { m6h_press_facts(run.0, &mut facts) });
        facts
    };
    run.invoke("input.destination.set", json::object([("destination", text("draft")), ("phase", text("Core"))]));
    let drafting = facts();
    assert_eq!(drafting.route, M6H_ROUTE_DRAFT + M6H_ROUTE_CORE);
    let press = |chord: &str| {
        let (mut ticket, mut answer) = (0, M6hKeyAnswer::default());
        unsafe {
            run.ok(m6h_key_post_as(run.0, chord.as_ptr(), chord.len(), 0, 0, 0, 0, &drafting, &mut ticket));
            run.ok(m6h_key_drain(run.0));
            run.ok(m6h_key_poll(run.0, &mut answer));
        }
        assert_eq!(answer.ticket, ticket);
        answer
    };
    assert_eq!(press("Ctrl+KeyZ").code, M6H_E_SESSION);
    asks_to_leave_for("a", &run.error());
    assert_eq!(facts().route, drafting.route, "the question leaves the route");
    run.row("session.undo", step(&run.status(), "undo"));
    let answer = press("KeyJ");
    run.ok(answer.code);
    assert_eq!((answer.press, answer.route), (M6H_PRESS_REFUSED, M6H_ROUTE_PREPARE));
    same(&before, &run.status());
    assert_eq!(facts().route, M6H_ROUTE_PREPARE, "the earlier solve starts at its own route");
    run.close();
}

#[test]
fn posted_undo_finishes_both_steps_before_the_next_ticket() {
    let tmp = Temp::new("posted-undo");
    let run = Run::new();
    // No solve before it: the undo of its start stays in the solve.
    let folder = tmp.0.join("solve");
    run.jumble(&folder);
    let post = |chord: &str| {
        let mut ticket = 0;
        run.ok(unsafe { m6h_key_post(run.0, chord.as_ptr(), chord.len(), 0, 0, 0, 0, &mut ticket) });
        ticket
    };
    // The first key holds the batch until the host lands it, leaving both later keys queued.
    let tickets = [post("Escape"), post("Ctrl+KeyZ"), post("KeyJ")];
    run.ok(unsafe { m6h_key_drain(run.0) });
    let mut last = 0;
    for (ticket, press) in tickets.into_iter().zip([M6H_PRESS_NONE, M6H_PRESS_OTHER, M6H_PRESS_COMMITTED]) {
        let mut answer = M6hKeyAnswer::default();
        run.ok(unsafe { m6h_key_poll(run.0, &mut answer) });
        assert_eq!(answer.ticket, ticket);
        run.ok(answer.code);
        assert_eq!(answer.press, press);
        assert!(answer.engine_revision > last);
        last = answer.engine_revision;
    }
    let moved = run.status();
    assert_eq!(at(&moved, "folder"), &path(&folder));
    assert_eq!(at(&moved, "mechanical/cursor"), &Value::Int(1), "both steps went, and the turn is the only one");
    run.close();
    same(&moved, &run.resume(&folder));
    run.close();
}

#[test]
fn previous_is_inspectable_but_never_an_independent_solve() {
    let tmp = Temp::new("previous");
    let run = Run::new();
    let a = run.create(&tmp.0.join("a"));
    let b = tmp.0.join("b");
    run.create(&b);
    let copy = b.join("previous");
    let bytes = contents(&copy);
    let second = Run::new();
    let info = second.request(json::object([("inspect", path(&copy))]));
    assert_eq!(at(&info, "session"), at(&a, "session"));
    let resume = request("session.resume", json::object([("session", path(&copy)), ("menu", menu())]));
    assert_eq!(second.send(resume), M6H_E_SESSION);
    assert!(second.error().contains("recovery"));
    assert!(!copy.join("lock").exists());
    // Old copies with a lock are also protected.
    fs::write(copy.join("lock"), []).unwrap();
    let legacy = contents(&copy);
    let resume = request("session.resume", json::object([("session", path(&copy)), ("menu", menu())]));
    assert_eq!(second.send(resume), M6H_E_SESSION);
    assert!(legacy == contents(&copy));
    fs::remove_file(copy.join("lock")).unwrap();
    assert!(contents(&copy) == bytes);
    run.close();
}

#[test]
fn missing_previous_after_restart_refuses_local_undo() {
    let tmp = Temp::new("missing-previous");
    let run = Run::new();
    run.create(&tmp.0.join("a"));
    let b = tmp.0.join("b");
    run.create(&b);
    run.close();
    drop(run);
    fs::rename(b.join("previous"), tmp.0.join("gone")).unwrap();
    let run = Run::new();
    let next = run.resume(&b);
    let before = contents(&b);
    assert_eq!(run.send(request("session.undo", step(&next, "undo"))), M6H_E_SESSION);
    assert!(run.error().contains("recovery point"), "{}", run.error());
    assert!(contents(&b) == before);
    same(&next, &run.status());
    run.close();
}

#[test]
fn undo_restores_the_origins_own_twist_menu() {
    let tmp = Temp::new("origin-menu");
    let run = Run::new();
    run.create(&tmp.0.join("a"));
    run.key();
    let before = run.status();
    let Value::Object(mut args) = new_args(&tmp.0.join("b")) else { unreachable!() };
    args.insert("menu".into(), menu_b());
    let next = run.row("session.new", Value::Object(args));
    run.invoke("session.undo", step(&next, "undo"));
    same(&before, &run.status());
    run.close();
}

#[test]
fn resume_requires_an_absolute_folder_and_resolves_it_before_use() {
    let tmp = Temp::new("relative");
    let run = Run::new();
    let folder = tmp.0.join("solve");
    run.create(&folder);
    run.close();
    let cwd = std::env::current_dir().unwrap();
    let relative = cwd
        .ancestors()
        .enumerate()
        .find_map(|(levels, root)| {
            let tail = folder.strip_prefix(root).ok()?;
            Some((0..levels).fold(PathBuf::new(), |p, _| p.join("..")).join(tail))
        })
        .unwrap();
    assert_eq!(relative.canonicalize().unwrap(), folder.canonicalize().unwrap());
    let before = contents(&folder);
    let args = json::object([("session", path(&relative)), ("menu", menu())]);
    assert_eq!(run.send(request("session.resume", args)), M6H_E_SESSION);
    assert!(run.error().contains("absolute"));
    assert!(before == contents(&folder));
    let alias = folder.join("objects/..");
    assert_eq!(at(&run.resume(&alias), "folder"), &path(&folder));
    run.close();
}

#[test]
fn generic_resume_keeps_an_unread_notice_until_a_successful_answer_copy() {
    let tmp = Temp::new("unread");
    let folder = tmp.0.join("solve");
    let run = Run::new();
    run.create(&folder);
    run.close();
    let file = folder.join("journal");
    let mut bytes = fs::read(&file).unwrap();
    bytes.extend_from_within(..5);
    fs::write(file, &bytes).unwrap();
    let args = json::object([("session", path(&folder)), ("menu", menu())]);
    let s = args.canonical();
    run.ok(unsafe { m6h_invoke(run.0, b"session.resume".as_ptr(), 14, s.as_ptr(), s.len(), &mut 0) });
    let mut size = 0;
    assert_eq!(unsafe { m6h_answer(run.0, ptr::null_mut(), 0, &mut size) }, M6H_E_INVALID_ARGUMENT);
    drop(run);
    let retry = Run::new();
    let answer = retry.invoke("session.resume", args);
    assert_eq!(at(&answer, "unfinished_step_dropped"), &Value::Bool(true));
    let backup = Path::new(at(&answer, "recovery_folder").as_str().unwrap());
    assert_eq!(fs::read(backup.join("journal")).unwrap(), bytes);
    retry.close();
    assert!(retry.resume(&folder).get("unfinished_step_dropped").is_none());
    retry.close();
}

#[test]
fn both_resume_routes_report_a_cut_even_when_epoch_acceptance_fails() {
    let tmp = Temp::new("cut");
    for generic in [false, true] {
        let run = Run::new();
        let folder = tmp.0.join(format!("solve-{generic}"));
        run.create(&folder);
        run.close();
        let file = folder.join("journal");
        let clean = fs::read(&file).unwrap();
        let mut torn = clean.clone();
        torn.extend_from_slice(&clean[..5]);
        fs::write(&file, &torn).unwrap();
        let args = json::object([("session", path(&folder)), ("menu", menu())]);
        let open = |run: &Run| {
            if generic {
                let s = args.canonical();
                unsafe { m6h_invoke(run.0, b"session.resume".as_ptr(), 14, s.as_ptr(), s.len(), &mut 0) }
            } else {
                run.send(request("session.resume", args.clone()))
            }
        };
        c600_session::command_store::fail_journal_sync(1, false);
        assert_eq!(open(&run), M6H_E_SESSION);
        assert_eq!(fs::read(&file).unwrap(), clean);
        assert!(run.error().contains("unfinished step was dropped"), "{}", run.error());
        let failure = run.answer();
        assert_eq!(at(&failure, "unfinished_step_dropped"), &Value::Bool(true));
        drop(run);
        let retry = Run::new();
        retry.ok(open(&retry));
        let success = retry.answer();
        assert_eq!(at(&success, "unfinished_step_dropped"), &Value::Bool(true));
        assert_eq!(at(&success, "recovery_folder"), at(&failure, "recovery_folder"));
        let backup = Path::new(at(&success, "recovery_folder").as_str().unwrap());
        assert_eq!(fs::read(backup.join("journal")).unwrap(), torn);
        retry.close();
        retry.ok(open(&retry));
        assert!(retry.answer().get("unfinished_step_dropped").is_none());
        retry.close();
    }
}

#[test]
fn undo_new_session_returns_to_original_folder_and_refuses_bad_origin() {
    let tmp = Temp::new("undo-origin");
    let a = tmp.0.join("a");
    let b = tmp.0.join("b");
    let run = Run::new();
    run.create(&a);
    run.key();
    let before = run.status();
    let next = run.create(&b);
    let prev_bytes = contents(&b.join("previous"));

    // Focus::Text Ctrl+KeyZ must not touch a, b, or b/previous even if a is locked.
    let a_lock = c600_session::command_store::SessionDisk::existing(&a).unwrap();
    let b_bytes = contents(&b);
    run.ok(unsafe { m6h_set_focus(run.0, M6H_FOCUS_TEXT) });
    let mut key_out = M6hKey::default();
    run.ok(unsafe { m6h_key_down(run.0, b"Ctrl+KeyZ".as_ptr(), 9, 0, &mut key_out) });
    assert_eq!(key_out.press, M6H_PRESS_NONE);
    assert_eq!(contents(&b), b_bytes);
    assert_eq!(contents(&b.join("previous")), prev_bytes);
    run.ok(unsafe { m6h_set_focus(run.0, M6H_FOCUS_PUZZLE) });

    // Locked earlier folder must refuse undo and change nothing.
    assert_eq!(run.send(request("session.undo", step(&next, "undo"))), M6H_E_SESSION);
    assert_eq!(contents(&b), b_bytes);
    assert_eq!(contents(&b.join("previous")), prev_bytes);
    same(&next, &run.status());
    drop(a_lock);

    // Modified earlier folder (different workspace.json) must refuse undo and change nothing.
    let a_ws = a.join("workspace.json");
    let orig_ws = fs::read(&a_ws).unwrap();
    fs::write(&a_ws, b"{}").unwrap();
    assert_eq!(run.send(request("session.undo", step(&next, "undo"))), M6H_E_SESSION);
    assert_eq!(contents(&b), b_bytes);
    assert_eq!(contents(&b.join("previous")), prev_bytes);
    fs::write(&a_ws, orig_ws).unwrap();

    // Missing earlier folder must refuse undo and change nothing.
    let a_moved = tmp.0.join("a-moved");
    fs::rename(&a, &a_moved).unwrap();
    assert_eq!(run.send(request("session.undo", step(&next, "undo"))), M6H_E_SESSION);
    assert_eq!(contents(&b), b_bytes);
    fs::rename(&a_moved, &a).unwrap();

    // Valid undo returns to a's OWN folder, never b/previous; further moves write to a/journal.
    run.invoke("session.undo", step(&next, "undo"));
    same(&before, &run.status());
    assert_eq!(at(&run.status(), "folder"), &path(&a));
    assert_eq!(contents(&b.join("previous")), prev_bytes);
    let a_journal_before = fs::read(a.join("journal")).unwrap();
    run.key();
    assert_ne!(fs::read(a.join("journal")).unwrap(), a_journal_before);
    assert_eq!(contents(&b.join("previous")), prev_bytes);

    // session.rollback targeting 0 also restores original folder.
    let after_a = run.status();
    let c = tmp.0.join("c");
    run.create(&c);
    run.key();
    let c_order = at(&run.status(), "mechanical/cursor").as_i64().unwrap();
    let rb = json::object([
        ("hint", json::object([("order", Value::Int(c_order)), ("target", Value::Int(0))])),
        ("confirm", Value::Bool(true)),
    ]);
    run.invoke("session.rollback", rb);
    same(&after_a, &run.status());
    assert_eq!(at(&run.status(), "folder"), &path(&a));
    run.close();
    drop(run);

    // After a restart (fresh host), undo of session.new must be refused and leave b untouched.
    let d = tmp.0.join("d");
    let run1 = Run::new();
    run1.resume(&a);
    let d_status = run1.create(&d);
    run1.close();
    drop(run1);
    let run2 = Run::new();
    let d_resumed = run2.resume(&d);
    let d_bytes = contents(&d);
    assert_eq!(run2.send(request("session.undo", step(&d_resumed, "undo"))), M6H_E_SESSION);
    assert_eq!(contents(&d), d_bytes);
    same(&d_status, &run2.status());
    run2.close();
}

#[test]
fn jumble_reset_at_solved_and_refused_reset_both_name_their_copy() {
    let tmp = Temp::new("jumble-reset");
    let folder = tmp.0.join("solve");
    let run = Run::new();
    let start = run.create(&folder);
    run.invoke("jumble.on", json::object([("revision", at(&start, "revision").clone())]));
    let on = run.status();
    // Reset at solved poses must succeed.
    let reset_solved = run
        .row("session.reset", json::object([("session", at(&on, "session").clone()), ("confirm", Value::Bool(true))]));
    assert_eq!(at(&reset_solved, "revision/digest"), at(&on, "revision/digest"));
    let copy = named_copy(&folder, at(&reset_solved, "recovery_folder").as_str().unwrap());
    fs::remove_dir_all(copy).unwrap();
    run.close();
    let reopened = run.resume(&folder);
    run.key();
    // Protect orbit 0 so reset is refused by protection.
    run.invoke("protection.orbit.set", json::object([("orbits", Value::Array(vec![Value::Int(0)]))]));
    let before = run.status();
    assert_eq!(run.send(request("session.reset", reset_args(&reopened))), M6H_E_SESSION);
    // The copy was made before anything asked whether the reset is allowed, and it stays.
    let copy = named_copy(&folder, &run.error());
    assert_eq!(at(&run.answer(), "recovery_folder"), &path(&copy));
    assert_eq!(at(&run.answer(), "opening"), at(&reopened, "opening"), "the solve that is still open");
    same(&before, &run.status());
    // The other route in names it too.
    fs::remove_dir_all(copy).unwrap();
    let (row, args) = ("session.reset", reset_args(&reopened).canonical());
    let mut job = 0;
    let code = unsafe { m6h_invoke(run.0, row.as_ptr(), row.len(), args.as_ptr(), args.len(), &mut job) };
    assert_eq!(code, M6H_E_SESSION);
    let copy = named_copy(&folder, &run.error());
    assert_eq!(at(&run.answer(), "recovery_folder"), &path(&copy));
    run.close();
}

/// P8-41: another host opens the copy of a reset as soon as it is there, plays on in it and closes it. Whatever comes
/// of the reset, what that host wrote stays, and the answer or the error names the copy.
#[test]
fn a_copy_that_another_host_took_up_outlives_every_end_of_the_reset() {
    use c600_session::command_store::fail_journal_sync;
    for end in ["success", "protected", "rolled back", "unknown", "not durable"] {
        let tmp = Temp::new(&format!("reset-{}", end.replace(' ', "-")));
        let folder = tmp.0.join("solve");
        let run = Run::new();
        let start = run.create(&folder);
        run.key();
        if end == "protected" {
            run.invoke("protection.orbit.set", json::object([("orbits", Value::Array(vec![Value::Int(0)]))]));
        }
        let before = run.status();
        let live = fs::read(folder.join("journal")).unwrap();
        let ready = |folder: &Path| {
            let whole = |copy: &PathBuf| copy.join("journal").exists() && !copy.join("unfinished").exists();
            copies(folder).into_iter().find(whole)
        };
        let theirs = std::rc::Rc::new(std::cell::RefCell::new(None));
        let (seen, inside, looked) = (theirs.clone(), folder.clone(), folder.clone());
        meanwhile(
            move || ready(&looked).is_some(),
            move || {
                let copy = ready(&inside).unwrap();
                let other = Run::new();
                other.resume(&copy);
                other.key();
                let played = other.status();
                other.close();
                *seen.borrow_mut() = Some((played, contents(&copy)));
                match end {
                    "rolled back" => fail_journal_sync(1, false),
                    "unknown" => fail_journal_sync(1, true),
                    "not durable" => return Err(std::io::Error::other("injected")),
                    _ => {}
                }
                Ok(())
            },
        );
        let code = run.send(request("session.reset", reset_args(&start)));
        c600_session::fresh::watch(None);
        assert_eq!(code == M6H_OK, end == "success", "{end}: {}", run.error());
        let named = if code == M6H_OK { run.answer().canonical() } else { run.error() };
        let copy = named_copy(&folder, &named);
        assert_eq!(at(&run.answer(), "recovery_folder"), &path(&copy), "{end}");
        let (played, bytes) = theirs.borrow_mut().take().expect("the other host was there");
        assert!(contents(&copy) == bytes, "{end}: the other host's solve changed");
        match end {
            "success" => assert_eq!(at(&run.answer(), "revision/digest"), at(&start, "revision/digest")),
            "unknown" => assert!(named.contains("unknown_outcome"), "{named}"),
            _ => {
                same(&before, &run.status());
                assert_eq!(fs::read(folder.join("journal")).unwrap(), live, "{end}");
            }
        }
        if end == "protected" {
            assert!(named.contains("protect"), "{named}");
        }
        drop(run);
        let again = Run::new();
        same(&played, &again.resume(&copy));
        again.close();
    }
}

#[test]
fn torn_tail_resume_saves_recovery_copy_cuts_tail_and_reports_drop() {
    let tmp = Temp::new("torn-resume");
    let folder = tmp.0.join("solve");
    let run = Run::new();
    run.create(&folder);
    run.key();
    let before = run.status();
    run.close();

    let journal_path = folder.join("journal");
    let clean = fs::read(&journal_path).unwrap();
    let mut torn = clean.clone();
    torn.extend_from_slice(&clean[..5]);
    fs::write(&journal_path, &torn).unwrap();

    let resumed = run.resume(&folder);
    same(&before, &resumed);
    assert_eq!(at(&resumed, "unfinished_step_dropped"), &Value::Bool(true));
    // A recovery folder holds the exact pre-cut torn bytes.
    let recovery = named_copy(&folder, at(&resumed, "recovery_folder").as_str().unwrap());
    assert_eq!(fs::read(recovery.join("journal")).unwrap(), torn);
    // The live journal is clean (no torn tail).
    let after = fs::read(&journal_path).unwrap();
    assert_eq!(c600_session::journal::scan(&after).tail, c600_session::journal::Tail::Clean);
    run.close();
}

#[test]
fn practice_and_inspect_work_without_lock_file_and_with_layout_redo_and_jumble() {
    let tmp = Temp::new("readonly-practice");
    let folder = tmp.0.join("solve");
    let fixture_dir = tmp.0.join("fixture");
    let assets = repo().join("assets");
    let kernel = Arc::new(c600_kernel::Kernel::load(&assets).unwrap());
    fixture::write_for(
        c600_shell_host::turns::Puzzle::JumbleOn,
        kernel.clone(),
        &assets,
        Path::new(menu().as_str().unwrap()),
        &fixture_dir,
        &["KeyK"],
    )
    .unwrap();
    // Remove lock file from fixture session to prove practice reads without lock file or write.
    fs::remove_file(fixture_dir.join("session/lock")).unwrap();
    let fixture_before = contents(&fixture_dir.join("session"));
    assert!(!fixture_dir.join("session/saves").exists(), "nothing was saved in the fixture");

    // Create a solve with both mechanical redo AND layout history (undo + redo) before entering practice.
    let run = Run::new();
    run.create(&folder);
    run.key();
    run.key();
    run.invoke("session.undo", step(&run.status(), "undo"));
    run.close();
    {
        // Append two layout-history steps (`theme.select`) and one `layout.undo` to the journal so the
        // solve carries a non-empty layout history with redo into and back out of practice.
        struct AcceptBlock;
        impl c600_command::Provenance for AcceptBlock {
            fn check(&self, _: &[u8]) -> Result<(), c600_command::Error> {
                Ok(())
            }
            fn admit(&self, _: &[u8]) -> Result<(), c600_command::Error> {
                Ok(())
            }
        }
        let disk = c600_session::disk::FsDisk::new(&folder).unwrap();
        let store = c600_session::JournalStore::open(Box::new(disk)).unwrap();
        let sec = c600_command::Secret::launch();
        let mut layer =
            c600_command::CommandLayer::open(kernel.clone(), c600_command::Table::h08(), sec.clone(), store).unwrap();
        layer.set_provenance(Box::new(AcceptBlock));
        layer
            .serve_row("theme.select", c600_command::Overlay { module: "tools/design".into(), entry: "theme".into() })
            .unwrap();
        let mut shell = c600_command::Shell::new(sec, "layout");
        for theme in ["dawn", "dusk"] {
            let job =
                shell.invoke(&mut layer, "theme.select", json::object([("family", text(theme))])).unwrap().job.unwrap();
            layer.take_program_job().unwrap();
            let rec = c600_command::RecordValue { payload: text(theme), provenance: "b".into() };
            let out = c600_command::JobOutput {
                value: Value::Null,
                views: vec![],
                records: [("design/theme".to_owned(), rec)].into_iter().collect(),
            };
            layer.finish_program_job_with(job, Ok(out)).unwrap();
        }
        let lhint = layer.layout_hint(c600_command::Direction::Undo).unwrap().to_json();
        shell.invoke(&mut layer, "layout.undo", json::object([("hint", lhint)])).unwrap();
    }
    let before = run.resume(&folder);
    assert_ne!(at(&before, "mechanical/redo"), &Value::Null);
    assert_eq!(at(&before, "workspace/cursor"), &Value::Int(1));
    assert_ne!(at(&before, "workspace/redo"), &Value::Null);

    // Inspect works on a folder without a lock file, AND while another session is open/locked!
    let summary = run.request(json::object([("inspect", path(&fixture_dir.join("session")))]));
    assert_eq!(at(&summary, "damage"), &Value::Null);
    assert_eq!(contents(&fixture_dir.join("session")), fixture_before);
    assert!(!fixture_dir.join("session/lock").exists());

    // Practice opens the Jumble-on fixture without creating or locking fixture/session/lock.
    let practice = tmp.0.join("practice");
    let args = json::object([
        ("session", path(&practice)),
        ("fixture", path(&fixture_dir.join("fixture.json"))),
        ("confirm", Value::Bool(true)),
    ]);
    let copy = run.row("session.practice", args);
    assert_eq!(at(&copy, "revision/mode"), &text("jumble_on"));
    assert_eq!(contents(&fixture_dir.join("session")), fixture_before);
    assert!(!fixture_dir.join("session/lock").exists());

    // Return from practice restores move redo stack cleanly.
    let mut leave = at(&copy, "practice").clone();
    if let Value::Object(fields) = &mut leave {
        fields.insert("confirm".into(), Value::Bool(true));
    }
    let returned = run.row("session.practice", leave);
    same(&before, &returned);
    run.close();
}

#[test]
fn pane_preview_cleared_on_session_switch_even_when_core_clear_fails() {
    use std::ffi::c_void;
    unsafe extern "C" fn poses_fail_clear(
        _ctx: *mut c_void,
        _rev: u64,
        _idx: *const i32,
        idx_len: u32,
        _rows: *const f32,
        _lat: *const i32,
        _lat_len: u32,
        _mask: *const u8,
    ) -> i32 {
        if idx_len == 0 {
            -1
        } else {
            0
        }
    }
    unsafe extern "C" fn transform_ok(
        _ctx: *mut c_void,
        _rev: u64,
        _u: *const f32,
        _v: *const f32,
        _angle: f32,
        _mask: *const u8,
        _count: u32,
        _phase: f32,
    ) -> i32 {
        0
    }

    let tmp = Temp::new("preview-clear");
    let a = tmp.0.join("a");
    let b = tmp.0.join("b");
    let run = Run::new();
    run.ok(unsafe { preview::m6h_preview_bind(run.0, Some(poses_fail_clear), Some(transform_ok)) });
    let start = run.create(&a);
    run.invoke("jumble.on", json::object([("revision", at(&start, "revision").clone())]));
    for _ in 0..2 {
        unsafe { (*run.1).fake.complete() };
        run.ok(unsafe { m6h_pump(run.0) });
    }
    let letters: [[u32; 2]; 2] = [[0, 1], [0, 2]];
    run.ok(unsafe { preview::m6h_preview_build(run.0, letters.as_ptr(), 2) });
    run.close();
    run.resume(&a);
    // Settle the fake core so revision == assigned.
    for _ in 0..2 {
        unsafe { (*run.1).fake.complete() };
        run.ok(unsafe { m6h_pump(run.0) });
    }
    run.ok(unsafe { preview::m6h_preview_build(run.0, letters.as_ptr(), 2) });
    let id = at(&run.answer(), "id").as_i64().unwrap() as u64;

    // Switching sessions retires the old session; core clear fails, yet pending preview must still be cleared.
    run.create(&b);
    let mut moved = vec![0u8; c600_render::abi::PIECES];
    assert_eq!(
        unsafe { preview::m6h_preview_moved(run.0, id, moved.as_mut_ptr(), moved.len() as u32) },
        M6H_E_INVALID_ARGUMENT
    );
    run.close();
}

#[test]
fn c_interface_validation_close_out_pass_and_measured_run_guard() {
    let tmp = Temp::new("c-abi");
    let folder = tmp.0.join("solve");
    let run = Run::new();
    run.create(&folder);
    run.close();

    // Closing again with no session open must write *out_pass = 0 and clear m6h_check.
    let mut pass = 99u32;
    assert_eq!(unsafe { m6h_close_session(run.0, 0, &mut pass) }, M6H_E_SESSION);
    assert_eq!(pass, 0, "out_pass must be zeroed on close error");
    assert_eq!(read(|b, n, s| unsafe { m6h_check(run.0, b, n, s) }), "");

    // Malformed m6h_lifecycle requests must fail with M6H_E_INVALID_ARGUMENT.
    for bad in [
        r#"{"row":""}"#,
        r#"{"row":123}"#,
        r#"{"unknown":1}"#,
        r#"{"files":123}"#,
        r#"{"args":{}}"#,
        r#"{"inspect":123}"#,
    ] {
        let code = unsafe { m6h_lifecycle(run.0, bad.as_ptr(), bad.len()) };
        assert_eq!(code, M6H_E_INVALID_ARGUMENT, "expected INVALID_ARGUMENT for {bad}");
    }

    // Malformed m6h_session_inventory JSON must return M6H_E_INVALID_ARGUMENT.
    let bad_json = b"{not-json";
    assert_eq!(unsafe { m6h_session_inventory(run.0, bad_json.as_ptr(), bad_json.len()) }, M6H_E_INVALID_ARGUMENT);

    // session.resume must refuse to replace a measured run opened by m6h_open_session.
    let measured_run = Run::new();
    let measured = tmp.0.join("measured");
    let menu_s = menu().as_str().unwrap().to_owned();
    let meas_s = measured.to_str().unwrap();
    measured_run.ok(unsafe {
        m6h_open_session(
            measured_run.0,
            M6H_PUZZLE_JUMBLE_OFF,
            meas_s.as_ptr(),
            meas_s.len(),
            menu_s.as_ptr(),
            menu_s.len(),
            ptr::null(),
            0,
            ptr::null_mut(),
        )
    });
    assert_eq!(
        measured_run.send(request("session.resume", json::object([("session", path(&folder)), ("menu", menu())]))),
        M6H_E_SESSION
    );
    let mut pass = 0;
    measured_run.ok(unsafe { m6h_close_session(measured_run.0, 0, &mut pass) });
}

#[test]
fn live_jumble_on_updates_twist_keymap_immediately() {
    let tmp = Temp::new("live-jumble");
    let folder = tmp.0.join("solve");
    let run = Run::new();
    let start = run.create(&folder);
    run.invoke("jumble.on", json::object([("revision", at(&start, "revision").clone())]));
    let on = run.status();
    // Without closing and reopening, KeyJ must commit jumble.twist.menu and advance the pose digest.
    let mut key = M6hKey::default();
    run.ok(unsafe { m6h_key_down(run.0, b"KeyJ".as_ptr(), 4, 0, &mut key) });
    run.ok(unsafe { m6h_key_up(run.0, b"KeyJ".as_ptr(), 4) });
    assert_eq!(key.press, M6H_PRESS_COMMITTED);
    let after = run.status();
    assert_ne!(at(&on, "revision/digest"), at(&after, "revision/digest"));
    let transform = || {
        let mut moving = vec![0; c600_render::abi::PIECES];
        unsafe { m6h_twist_transform(run.0, 0, 6, [0.; 8].as_mut_ptr(), &mut 0., moving.as_mut_ptr(), &mut 0, &mut 0) }
    };
    run.ok(transform());
    run.invoke("session.undo", step(&after, "undo"));
    run.invoke("session.undo", step(&run.status(), "undo"));
    assert_eq!(transform(), M6H_E_SESSION);
    run.invoke("session.redo", step(&run.status(), "redo"));
    run.ok(transform());
    run.close();
}

#[test]
fn new_session_puzzle_option_jumble_on_undo_and_failed_entry() {
    let tmp = Temp::new("new-puzzle");
    let a = tmp.0.join("a");
    let b = tmp.0.join("b");
    let bad = tmp.0.join("bad");
    let run = Run::new();

    // Default puzzle is jumble-off.
    let a_start = run.create(&a);
    assert_eq!(at(&a_start, "revision/mode"), &text("jumble_off"));
    run.key();
    let a_moved = run.status();

    // Invalid puzzle value is refused and leaves no folder.
    let mut bad_args = new_args(&bad);
    if let Value::Object(fields) = &mut bad_args {
        fields.insert("puzzle".into(), text("bogus"));
    }
    assert_eq!(run.send(request("session.new", bad_args)), M6H_E_SESSION);
    assert!(!bad.exists());
    same(&a_moved, &run.status());

    // puzzle: "jumble-on" starts in jumble_on with session.new + jumble.on recorded.
    let mut b_args = new_args(&b);
    if let Value::Object(fields) = &mut b_args {
        fields.insert("puzzle".into(), text("jumble-on"));
    }
    let b_start = run.row("session.new", b_args);
    assert_eq!(at(&b_start, "revision/mode"), &text("jumble_on"));
    assert_eq!(at(&b_start, "mechanical/cursor"), &Value::Int(2));

    // Undoing session.new (jumble-on) goes back over BOTH jumble.on and session.new to a's folder!
    run.invoke("session.undo", step(&b_start, "undo"));
    same(&a_moved, &run.status());
    assert_eq!(at(&run.status(), "folder"), &path(&a));

    // Create another jumble-on session, twist, close, and reopen asking for jumble-off -> keeps jumble_on!
    let c = tmp.0.join("c");
    let mut c_args = new_args(&c);
    if let Value::Object(fields) = &mut c_args {
        fields.insert("puzzle".into(), text("jumble-on"));
    }
    let c_start = run.row("session.new", c_args);
    run.key();
    let c_moved = run.status();
    assert_ne!(at(&c_start, "revision/digest"), at(&c_moved, "revision/digest"));

    // Failed jumble.on (unreadable menu file) leaves no folder and keeps earlier solve open!
    let failed_dir = tmp.0.join("failed-jumble");
    let failed_args = json::object([
        ("session", path(&failed_dir)),
        ("menu", path(&tmp.0.join("no-such-menu.json"))),
        ("puzzle", text("jumble-on")),
        ("confirm", Value::Bool(true)),
    ]);
    assert_eq!(run.send(request("session.new", failed_args)), M6H_E_SESSION);
    assert!(!failed_dir.exists());
    same(&c_moved, &run.status());

    run.close();
    let c_reopened = run
        .row("session.resume", json::object([("session", path(&c)), ("menu", menu()), ("puzzle", text("jumble-off"))]));
    same(&c_moved, &c_reopened);
    assert_eq!(at(&c_reopened, "revision/mode"), &text("jumble_on"));
    run.close();

    // Undoing a standalone `session.new` (`jumble-on`, no earlier solve) also goes back over both steps.
    let solo = tmp.0.join("solo");
    let mut solo_args = new_args(&solo);
    if let Value::Object(fields) = &mut solo_args {
        fields.insert("puzzle".into(), text("jumble-on"));
    }
    let solo_start = run.row("session.new", solo_args);
    assert_eq!(at(&solo_start, "mechanical/cursor"), &Value::Int(2));
    run.invoke("session.undo", step(&solo_start, "undo"));
    let undone = run.status();
    assert_eq!(at(&undone, "mechanical/cursor"), &Value::Int(0));
    assert_eq!(at(&undone, "revision/mode"), &text("jumble_off"));
    run.close();
}

/// A press of `grip.rebind`: two slots of the solver's own, in place of the map with the payload `over`.
fn rebind(cap: i64, over: &Value) -> Value {
    let slot = |cap: i64| json::object([("cap", Value::Int(cap)), ("frame", text("f0"))]);
    json::object([
        ("anchor", Value::Int(17)),
        ("map", Value::Array(vec![slot(cap), slot(cap + 1)])),
        ("expected_map", text(&c600_command::digest(over))),
    ])
}

/// The command table says `preserve` for the slot map of a new solve and of a practice copy: the solver's last rebind goes
/// with them, whatever the new solve is made of, and stands in it after a restart too.
#[test]
fn a_new_solve_and_a_practice_copy_keep_the_slot_map() {
    let tmp = Temp::new("slot-map");
    let fixture = tmp.0.join("fixture");
    let assets = repo().join("assets");
    let kernel = Arc::new(c600_kernel::Kernel::load(&assets).unwrap());
    let model = kernel.identity().model_id;
    fixture::write(kernel, &assets, Path::new(menu().as_str().unwrap()), &fixture, &["KeyK"]).unwrap();
    let run = Run::new();
    // A rebind names the map that it replaces, so that it completes over the very map that it names, and is refused over
    // every other one.
    let map = |cap: i64| {
        let Value::Object(mut map) = rebind(cap, &Value::Null) else { unreachable!() };
        map.remove("expected_map");
        map.insert("model".into(), text(&model));
        Value::Object(map)
    };
    let has = |cap: i64| {
        let over = rebind(cap, &map(cap)).canonical();
        let row = "grip.rebind";
        let mut job = 0;
        run.ok(unsafe { m6h_invoke(run.0, row.as_ptr(), row.len(), over.as_ptr(), over.len(), &mut job) });
        at(&run.answer(), "status/name") == &text("completed")
    };

    let source = tmp.0.join("source");
    run.create(&source);
    run.key();
    run.invoke("grip.rebind", rebind(3, &Value::Null));
    let before = run.status();
    let with = |folder: &Path, more: &[(&str, Value)]| {
        let Value::Object(mut args) = new_args(folder) else { unreachable!() };
        args.extend(more.iter().map(|(name, value)| ((*name).to_owned(), value.clone())));
        Value::Object(args)
    };
    let made = [
        ("standard", "session.new", vec![]),
        ("jumbling", "session.new", vec![("puzzle", text("jumble-on"))]),
        ("present", "session.practice", vec![]),
        ("letters", "session.practice", vec![("fixture", path(&fixture.join("fixture.json")))]),
    ];
    for (name, row, more) in made {
        let folder = tmp.0.join(name);
        let start = run.row(row, with(&folder, &more));
        assert_eq!(at(&solve_time(&run), "running"), &Value::Bool(false), "{name}: its time has not begun");
        run.close();
        same(&start, &run.resume(&folder));
        assert!(has(3), "{name}: the solver's map stands in it");
        run.close();
        same(&before, &run.resume(&source));
    }
    assert!(has(3), "the solve that was left has its own");
    run.close();

    // With no solve open before it, a new solve has the default map, as it had.
    run.create(&tmp.0.join("first"));
    run.invoke("grip.rebind", rebind(5, &Value::Null));
    run.close();
}

/// The map that a new solve took along is a part of its start: one undo goes back over all of it to the solve before, by
/// the row, by a key and by a rollback, and a map that the solver sets later is an action of their own.
#[test]
fn an_undo_goes_back_over_a_start_with_a_slot_map() {
    let tmp = Temp::new("slot-map-undo");
    let run = Run::new();
    let source = tmp.0.join("source");
    run.create(&source);
    run.key();
    run.invoke("grip.rebind", rebind(3, &Value::Null));
    let before = run.status();
    let puzzle = |jumble: bool, folder: &Path| if jumble { run.jumble(folder) } else { run.create(folder) };
    for (jumble, steps) in [(false, 1), (true, 2)] {
        let folder = |name: &str| tmp.0.join(format!("{name}-{steps}"));
        let start = puzzle(jumble, &folder("row"));
        // The slot map stands in the history of the desk.
        assert_eq!(at(&start, "mechanical/cursor"), &Value::Int(steps));
        run.invoke("session.undo", step(&start, "undo"));
        same(&before, &run.status());

        puzzle(jumble, &folder("key"));
        // The key cannot give the yes that leaves the solve, and a yes goes back over every step of the start at once.
        let made = run.status();
        asks_to_leave_for("source", &run.pressed("Ctrl+KeyZ").unwrap_err());
        same(&made, &run.status());
        run.invoke("session.undo", step(&made, "undo"));
        same(&before, &run.status());

        // The solver's own actions come off one at a time, down to the start.
        let start = puzzle(jumble, &folder("own"));
        run.key();
        let turned = run.status();
        run.invoke("session.undo", step(&turned, "undo"));
        assert_eq!(at(&run.status(), "mechanical/cursor"), &Value::Int(steps));
        assert_eq!(at(&run.status(), "revision/digest"), at(&start, "revision/digest"));
        run.invoke("session.redo", step(&run.status(), "redo"));
        let order = at(&run.status(), "mechanical/undo/order").clone();
        let hint = json::object([("order", order), ("target", Value::Int(0))]);
        run.invoke("session.rollback", json::object([("hint", hint), ("confirm", Value::Bool(true))]));
        same(&before, &run.status());
    }
    run.close();
}

#[test]
fn resume_rejects_wrong_menu_even_without_workspace_json() {
    let tmp = Temp::new("menu-pin");
    let folder = tmp.0.join("solve");
    let run = Run::new();
    run.create(&folder);
    run.key();
    run.close();
    fs::remove_file(folder.join("workspace.json")).unwrap();
    // Missing workspace.json on a session.new journal would fail missing inventory unless we test with a
    // plain journal or different menu. Check different menu is refused by the rotation pin loop before inventory!
    assert_eq!(
        run.send(request("session.resume", json::object([("session", path(&folder)), ("menu", menu_b())]))),
        M6H_E_SESSION
    );
    assert!(run.error().contains("different twist menu"), "{}", run.error());
}

#[test]
fn session_in_recovery_can_close_and_releases_lock() {
    let tmp = Temp::new("recovery-close");
    let folder = tmp.0.join("solve");
    let run = Run::new();
    run.create(&folder);
    run.key();
    let journal = folder.join("journal");
    let mut perms = fs::metadata(&journal).unwrap().permissions();
    perms.set_readonly(true);
    fs::set_permissions(&journal, perms.clone()).unwrap();
    // Twist fails both append and rollback truncate, putting CommandLayer into read-only recovery (COMMIT_FATE).
    run.key();
    // Even while in recovery, m6h_close_session succeeds, releases the session/lock, and reports not whole.
    let mut pass = 99u32;
    run.ok(unsafe { m6h_close_session(run.0, 0, &mut pass) });
    assert_eq!(pass, 0, "closing a session in recovery must report pass=0");
    let check = json::parse(read(|b, n, s| unsafe { m6h_check(run.0, b, n, s) }).as_bytes()).unwrap();
    assert_eq!(at(&check, "pass"), &Value::Bool(false));
    assert_eq!(at(&check, "whole"), &Value::Bool(false));
    assert!(at(&check, "reason").as_str().is_some_and(|s| !s.is_empty()));
    // Restore writable permission and verify the lock was released.
    perms.set_readonly(false);
    fs::set_permissions(&journal, perms).unwrap();
    let locked =
        c600_session::command_store::SessionDisk::existing(&folder).expect("lock must be released after close");
    drop(locked);
}

#[test]
fn os_random_source_is_fresh_and_failure_refuses_session() {
    let tmp = Temp::new("rand");
    let a = tmp.0.join("a");
    let b = tmp.0.join("b");
    let run = Run::new();
    let s1 = lifecycle::secret(&a).unwrap();
    let s2 = lifecycle::secret(&a).unwrap();
    let k = Arc::new(c600_kernel::Kernel::load(&repo().join("assets")).unwrap());
    let binding = c600_command::TokenBinding {
        nonce: 1,
        session: "s".into(),
        epoch: 1,
        command: "c".into(),
        row: "r".into(),
        args: "a".into(),
        identity: k.identity().model_id.clone(),
        preview: None,
        revision: Some((0, 0)),
        hint: None,
    };
    let tok = c600_command::Token::mint(&s1, binding);
    assert!(tok.verify(&s1) && !tok.verify(&s2), "OS random secrets must be fresh");

    run.create(&a);
    let before = run.status();
    lifecycle::set_random_fault(true);
    assert!(lifecycle::secret(&b).is_err());
    assert_eq!(run.send(request("session.new", new_args(&b))), M6H_E_SESSION);
    lifecycle::set_random_fault(false);
    assert!(!b.exists());
    same(&before, &run.status());
    run.close();
}

#[test]
fn host_write_failures_table_for_staging_checkpoint_save_and_torn_backup() {
    use c600_shell_host::lifecycle::reset_write_fault;
    struct ClearFault;
    impl Drop for ClearFault {
        fn drop(&mut self) {
            reset_write_fault(0);
        }
    }
    let _guard = ClearFault;

    let tmp = Temp::new("write-table");
    let run = Run::new();
    let live = tmp.0.join("live");
    run.create(&live);
    run.key();
    let live_status = run.status();

    // 1. Table over every write of staging (`session.new` for both jumble-off and jumble-on).
    for puzzle in ["jumble-off", "jumble-on"] {
        let probe = tmp.0.join(format!("probe-{puzzle}"));
        let mut probe_args = new_args(&probe);
        if let Value::Object(fields) = &mut probe_args {
            fields.insert("puzzle".into(), text(puzzle));
        }
        reset_write_fault(0);
        run.row("session.new", probe_args);
        let total = reset_write_fault(0);
        assert!(total > 0);
        // Return to `live` for the failure loop.
        run.close();
        run.resume(&live);
        let before = run.status();
        let mut before_bytes = contents(&live);
        for step in 1..=total {
            let dest = tmp.0.join(format!("stage-{puzzle}-{step}"));
            let mut args = new_args(&dest);
            if let Value::Object(fields) = &mut args {
                fields.insert("puzzle".into(), text(puzzle));
            }
            reset_write_fault(step);
            assert_eq!(run.send(request("session.new", args)), M6H_E_SESSION, "staging {puzzle} write {step}/{total}");
            assert_eq!(reset_write_fault(0), step);
            assert!(run.error().contains(&format!("injected host write failure at step {step}")));
            // The last two are the sync after the session began to exist, and its opening: it stays, and the error says so.
            let made = step + 1 >= total;
            assert_eq!(dest.exists(), made, "failed staging {puzzle} write {step}/{total}: destination folder");
            assert_eq!(run.error().contains("was made, but it is not open"), made, "{}", run.error());
            same(&before, &run.status());
            assert_eq!(contents(&live), before_bytes);
            if made {
                run.close();
                run.resume(&dest);
                run.close();
                run.resume(&live);
                before_bytes = contents(&live);
            }
        }
    }

    // 2. Table over every write of checkpoint (`session.reset`).
    let reset_probe_dir = tmp.0.join("reset-probe");
    run.close();
    run.create(&reset_probe_dir);
    run.key();
    let sid = at(&run.status(), "session").clone();
    reset_write_fault(0);
    run.row("session.reset", json::object([("session", sid.clone()), ("confirm", Value::Bool(true))]));
    let total_ckpt = reset_write_fault(0);
    assert!(total_ckpt > 0);
    run.close();

    run.resume(&live);
    let sid = at(&run.status(), "session").clone();
    let before = run.status();
    let before_bytes = contents(&live);
    for step in 1..=total_ckpt {
        reset_write_fault(step);
        assert_eq!(
            run.send(request(
                "session.reset",
                json::object([("session", sid.clone()), ("confirm", Value::Bool(true))])
            )),
            M6H_E_SESSION,
            "checkpoint write {step}/{total_ckpt}"
        );
        assert_eq!(reset_write_fault(0), step);
        assert!(run.error().contains(&format!("injected host write failure at step {step}")));
        // The last one is the sync after the copy began to exist: it stays, and nothing was reset.
        if step == total_ckpt {
            fs::remove_dir_all(named_copy(&live, &run.error())).unwrap();
        }
        same(&before, &run.status());
        assert_eq!(contents(&live), before_bytes);
    }

    // 3. Table over every write of `save()` (`m6h_session_inventory`), including post-rename `sync_directory`.
    let make_snap = |rev: &Value, pref: &str| {
        let inv = json::object([
            ("active", Value::Null),
            ("tabs", Value::Array(vec![])),
            ("preferences", text(pref)),
            ("start_actions", Value::Array(vec![])),
        ]);
        json::object([("revision", rev.clone()), ("inventory", inv)]).canonical()
    };
    let rev = at(&run.status(), "revision").clone();
    let snap_probe = make_snap(&rev, "probe");
    reset_write_fault(0);
    run.ok(unsafe { m6h_session_inventory(run.0, snap_probe.as_ptr(), snap_probe.len()) });
    let total_save = reset_write_fault(0);
    assert!(total_save >= 5, "expected create/write/sync/rename/sync_dir writes, got {total_save}");
    for step in 1..=total_save {
        let rev = at(&run.status(), "revision").clone();
        let snap = make_snap(&rev, &format!("step-{step}"));
        reset_write_fault(step);
        assert_eq!(
            unsafe { m6h_session_inventory(run.0, snap.as_ptr(), snap.len()) },
            M6H_E_SESSION,
            "save write {step}/{total_save}"
        );
        assert_eq!(reset_write_fault(0), step);
        assert!(run.error().contains(&format!("injected host write failure at step {step}")), "{}", run.error());
        let expected = if step == 5 { text("step-5") } else { text("probe") };
        assert_eq!(at(&run.status(), "inventory/preferences"), &expected);
        // No temp file left behind, and `close()` must still succeed (even after post-rename sync_directory fails!).
        assert!(
            !fs::read_dir(&live).unwrap().any(|e| e.unwrap().file_name().to_string_lossy().starts_with(".workspace-")),
            "leftover temp file at save write {step}"
        );
        run.close();
        assert_eq!(at(&run.resume(&live), "inventory/preferences"), &expected);
    }
    run.close();
    let _ = live_status;

    // 4. Table over every write of torn-tail backup during `session.resume`.
    let torn_dir = tmp.0.join("torn-table");
    run.create(&torn_dir);
    run.key();
    let expected = run.status();
    run.close();
    let journal_path = torn_dir.join("journal");
    let clean = fs::read(&journal_path).unwrap();
    let mut torn = clean.clone();
    torn.extend_from_slice(&clean[..5]);

    // Measure torn backup write count on a copy.
    let torn_probe = tmp.0.join("torn-probe");
    run.create(&torn_probe);
    run.key();
    run.close();
    let probe_j = torn_probe.join("journal");
    let probe_clean = fs::read(&probe_j).unwrap();
    let mut probe_torn = probe_clean.clone();
    probe_torn.extend_from_slice(&probe_clean[..5]);
    fs::write(&probe_j, &probe_torn).unwrap();
    reset_write_fault(0);
    run.resume(&torn_probe);
    let total_torn = reset_write_fault(0);
    assert!(total_torn > 0);
    run.close();

    fs::write(&journal_path, &torn).unwrap();
    // P8-51: a copy that an earlier try left changes nothing of this. Each try makes its own, and only that one counts.
    let mut earlier: Vec<PathBuf> = Vec::new();
    for _ in 0..2 {
        for step in 1..=total_torn {
            reset_write_fault(step);
            assert_eq!(
                run.send(request("session.resume", json::object([("session", path(&torn_dir)), ("menu", menu())]))),
                M6H_E_SESSION,
                "torn backup write {step}/{total_torn}"
            );
            assert_eq!(reset_write_fault(0), step);
            assert!(run.error().contains(&format!("injected host write failure at step {step}")));
            // Failed backup must NEVER cut the torn journal. Only one that was there already when a sync failed stays.
            assert_eq!(fs::read(&journal_path).unwrap(), torn, "journal mutated on failed torn backup write {step}");
            let new: Vec<PathBuf> = copies(&torn_dir).into_iter().filter(|copy| !earlier.contains(copy)).collect();
            assert_eq!(new.len(), usize::from(step == total_torn), "{}", run.error());
            for copy in new {
                assert!(run.error().contains(copy.to_str().unwrap()), "{}", run.error());
                // What somebody makes of it later is no matter.
                fs::remove_file(copy.join("lock")).unwrap();
                earlier.push(copy);
            }
        }
    }
    // Once healed, resume succeeds, cuts the tail, and names the newest copy, which is whole.
    let kept: Vec<_> = earlier.iter().map(|copy| contents(copy)).collect();
    let resumed = run.resume(&torn_dir);
    same(&expected, &resumed);
    assert_eq!(at(&resumed, "unfinished_step_dropped"), &Value::Bool(true));
    let named = PathBuf::from(at(&resumed, "recovery_folder").as_str().unwrap());
    assert!(!earlier.contains(&named) && copies(&torn_dir).contains(&named), "{named:?}");
    assert_eq!(fs::read(named.join("journal")).unwrap(), torn);
    assert!(named.join("lock").exists());
    assert_eq!(fs::read(&journal_path).unwrap()[..clean.len()], clean);
    for (copy, mut before) in earlier.iter().zip(kept) {
        before.remove(&copy.join("unfinished-step")).expect("nobody was told of it before");
        assert!(contents(copy) == before, "an earlier copy changed");
    }
    // The caller was told, and is not told of an earlier copy later.
    run.close();
    assert!(run.resume(&torn_dir).get("unfinished_step_dropped").is_none());
    run.close();
}

/// Runs `act` on a disk that is full from its `from`-th write on, counted from 1, and answers how many writes it tried.
/// What takes something back still works on a full disk.
fn on_a_full_disk(from: usize, act: impl FnOnce()) -> usize {
    use c600_session::fresh::{watch, Step};
    let count = std::rc::Rc::new(std::cell::Cell::new(0));
    let tried = count.clone();
    watch(Some(Box::new(move |step, _| {
        if matches!(step, Step::Undo | Step::Retry | Step::Check | Step::Open) {
            return Ok(());
        }
        tried.set(tried.get() + 1);
        if tried.get() >= from {
            return Err(std::io::ErrorKind::StorageFull.into());
        }
        Ok(())
    })));
    act();
    watch(None);
    count.get()
}

const FULL: &str = "KN4:resource_limit.disk_full: ";

/// The error of a write that found no room has the store's code once and in front, where the window takes it off: what is
/// left is a sentence that says what stands.
fn told_as_full(run: &Run, what: &str, stands: bool) {
    let why = run.error();
    let Some(said) = why.strip_prefix(FULL) else { panic!("{what}: {why}") };
    assert!(!said.contains("KN4:"), "{what}: {why}");
    assert_eq!(said.contains("was made") || said.contains("recovery folder"), stands, "{what}: {why}");
}

/// Makes a solve or a practice copy by `ask` beside an open solve, on a disk that is full from each of its writes on, until
/// one has the room.
fn made_on_a_full_disk(name: &str, ask: impl Fn(&Path) -> Value) {
    let tmp = Temp::new(&format!("full-{name}"));
    let run = Run::new();
    on_a_full_disk(1, || assert_eq!(run.send(ask(&tmp.0.join("first"))), M6H_E_SESSION));
    if name != "practice" {
        told_as_full(&run, "the first solve", false);
    }
    run.create(&tmp.0.join("live"));
    run.key();
    let before = run.status();
    for from in 1.. {
        let place = tmp.0.join(format!("{name}-{from}"));
        let mut code = M6H_OK;
        let tried = on_a_full_disk(from, || code = run.send(ask(&place)));
        if code == M6H_OK {
            assert!(from > 5 && tried == from - 1, "{name}: {tried} writes");
            break;
        }
        assert_eq!(code, M6H_E_SESSION);
        // Where only the sync of its name finds no room, it is whole and stands.
        told_as_full(&run, &format!("{name} {from}"), place.exists());
        same(&before, &run.status());
    }
    run.close();
}

/// W14: a full disk stays one in what the solver reads, whichever write of a new solve finds no room. The open solve stays
/// as it was.
#[test]
fn a_full_disk_is_named_by_a_new_solve() {
    made_on_a_full_disk("new", |folder| request("session.new", new_args(folder)));
}

#[test]
fn a_full_disk_is_named_by_a_new_solve_with_jumble_on() {
    made_on_a_full_disk("jumbled", |folder| {
        let Value::Object(mut args) = new_args(folder) else { panic!() };
        args.insert("puzzle".into(), text("jumble-on"));
        request("session.new", Value::Object(args))
    });
}

#[test]
fn a_full_disk_is_named_by_a_practice_copy() {
    let tmp = Temp::new("full-fixture");
    let fixture = tmp.0.join("fixture");
    let assets = repo().join("assets");
    let kernel = Arc::new(c600_kernel::Kernel::load(&assets).unwrap());
    fixture::write(kernel, &assets, Path::new(menu().as_str().unwrap()), &fixture, &["KeyK"]).unwrap();
    let record = path(&fixture.join("fixture.json"));
    made_on_a_full_disk("practice", |folder| {
        let args = [("session", path(folder)), ("fixture", record.clone()), ("confirm", Value::Bool(true))];
        request("session.practice", json::object(args))
    });
}

/// The same for the copy before a reset, the inventory and the copy of a torn journal: the journal stays byte for byte.
#[test]
fn a_full_disk_is_named_by_a_reset_an_inventory_and_a_resume() {
    let tmp = Temp::new("full");
    let run = Run::new();
    let live = tmp.0.join("live");
    let status = run.create(&live);
    run.key();
    let journal = live.join("journal");
    let bytes = fs::read(&journal).unwrap();
    for from in 1.. {
        let mut code = M6H_OK;
        on_a_full_disk(from, || code = run.send(request("session.reset", reset_args(&status))));
        if code == M6H_OK {
            assert!(from > 5, "{from}");
            break;
        }
        told_as_full(&run, &format!("reset {from}"), !copies(&live).is_empty());
        assert_eq!(fs::read(&journal).unwrap(), bytes, "reset {from}");
        without_copies(&live);
    }

    for from in 1.. {
        let nothing =
            [("active", Value::Null), ("tabs", Value::Array(vec![])), ("start_actions", Value::Array(vec![]))];
        let revision = at(&run.status(), "revision").clone();
        let snap = json::object([("revision", revision), ("inventory", json::object(nothing))]).canonical();
        let mut code = M6H_OK;
        on_a_full_disk(from, || code = unsafe { m6h_session_inventory(run.0, snap.as_ptr(), snap.len()) });
        if code == M6H_OK {
            assert!(from > 3, "{from}");
            break;
        }
        told_as_full(&run, &format!("inventory {from}"), false);
    }
    run.close();

    let mut torn = fs::read(&journal).unwrap();
    torn.extend_from_slice(&torn[..5].to_vec());
    fs::write(&journal, &torn).unwrap();
    without_copies(&live);
    let resume = request("session.resume", json::object([("session", path(&live)), ("menu", menu())]));
    for from in 1.. {
        let mut code = M6H_OK;
        on_a_full_disk(from, || code = run.send(resume.clone()));
        if code == M6H_OK {
            assert!(from > 3, "{from}");
            break;
        }
        told_as_full(&run, &format!("torn {from}"), !copies(&live).is_empty());
        assert_eq!(fs::read(&journal).unwrap(), torn, "torn {from}");
        without_copies(&live);
    }
    run.close();
}

/// Takes away what earlier runs left of copies in the solve `folder`, those that were not finished included.
fn without_copies(folder: &Path) {
    for left in walk::unfinished(folder).into_iter().chain(copies(folder)) {
        // A note that somebody put in the stead of a copy is a file.
        let _ = if left.is_dir() { fs::remove_dir_all(left) } else { fs::remove_file(left) };
    }
}

/// Rules 1 to 4 and 7 for the copy before a reset: whatever happens at a step of its making, the solve is reset only
/// after the copy is whole and durable.
#[test]
fn every_step_of_the_copy_before_a_reset() {
    let tmp = Temp::new("reset-walk");
    let folder = tmp.0.join("solve");
    let run = Run::new();
    let status = run.create(&folder);
    run.key();
    // The first reset adds an object, which every later copy has too.
    run.row("session.reset", reset_args(&status));
    let journal = std::cell::RefCell::new(Vec::new());
    let other = std::rc::Rc::new(Run::new());
    let rival = other.clone();
    walk::Walk {
        prepare: &|| {
            without_copies(&folder);
            *journal.borrow_mut() = fs::read(folder.join("journal")).unwrap();
        },
        make: &|| {
            if run.send(request("session.reset", reset_args(&status))) == M6H_OK {
                return Ok(());
            }
            assert_eq!(fs::read(folder.join("journal")).unwrap(), *journal.borrow());
            Err(run.error())
        },
        rival: std::rc::Rc::new(move |place| rival.shortly("session.new", new_args(place))),
        opens: &|place| {
            if place == folder {
                return Ok(());
            }
            other.shortly("session.resume", json::object([("session", path(place)), ("menu", menu())]))
        },
        still: &|what| assert_eq!(at(&run.status(), "folder"), &path(&folder), "{what}"),
        nested: true,
        steps: "Barrier 3, Check 4, File 6, Folder 3, Publish 1, Sync 6, Write 6",
        part: (0, 1),
    }
    .walk();
    run.close();
}

/// The same for the copy of a torn journal: the journal is cut only after its copy is whole and durable.
#[test]
fn every_step_of_the_copy_of_a_torn_journal() {
    let tmp = Temp::new("torn-walk");
    let folder = tmp.0.join("solve");
    let run = Run::new();
    run.create(&folder);
    run.key();
    run.close();
    let mut torn = fs::read(folder.join("journal")).unwrap();
    torn.extend_from_slice(&torn[..5].to_vec());
    let bytes = torn.clone();
    walk::Walk {
        prepare: &|| {
            without_copies(&folder);
            fs::write(folder.join("journal"), &torn).unwrap();
        },
        make: &|| {
            let resume = json::object([("session", path(&folder)), ("menu", menu())]);
            if run.send(request("session.resume", resume)) == M6H_OK {
                run.close();
                assert!(fs::read(folder.join("journal")).unwrap().starts_with(&torn[..torn.len() - 5]));
                return Ok(());
            }
            assert!(fs::read(folder.join("journal")).unwrap() == torn);
            Err(run.error())
        },
        rival: std::rc::Rc::new(move |place| {
            use c600_session::{admission::SOLVE, Fresh};
            let fresh = Fresh::start(place, SOLVE).map_err(|e| e.to_string())?;
            fresh
                .file("journal", &bytes)
                .and_then(|()| fresh.file("unfinished-step", &[]))
                .map_err(|e| e.to_string())?;
            fresh.publish(|| Ok(())).map(drop).map_err(|e| e.to_string())
        }),
        opens: &|place| {
            c600_session::refuse_unfinished(place).map_err(|e| e.to_string())?;
            if place != folder {
                assert!(fs::read(place.join("journal")).unwrap() == torn);
                assert!(place.join("unfinished-step").exists() && place.join("lock").exists());
            }
            Ok(())
        },
        still: &|_| (),
        nested: true,
        steps: "Barrier 2, Check 4, File 3, Folder 2, Publish 1, Sync 3, Write 3",
        part: (0, 1),
    }
    .walk();
}

/// Rule 5: what somebody does with a new solve right after it was published stays, whatever it is. The creator says that
/// the solve is there and not open, and the solve that was open before still is.
#[test]
fn a_solve_that_somebody_took_first_stands_and_is_not_opened() {
    let tmp = Temp::new("taken");
    let menu_file = tmp.0.join("menu.json");
    let live = tmp.0.join("live");
    let run = Run::new();
    run.create(&live);
    for direct in [false, true] {
        for what in ["hold", "open", "key", "undo", "texts", "menu"] {
            fs::copy(menu().as_str().unwrap(), &menu_file).unwrap();
            let place = tmp.0.join(format!("{what}-{direct}"));
            let theirs = std::rc::Rc::new(std::cell::RefCell::new(None));
            let (seen, looked, folder, menu_at) = (theirs.clone(), place.clone(), place.clone(), menu_file.clone());
            meanwhile(
                move || looked.join("journal").exists(),
                move || {
                    if what == "menu" {
                        fs::copy(menu_b().as_str().unwrap(), menu_at)?;
                        *seen.borrow_mut() = Some((None, contents(&folder)));
                        return Ok(());
                    }
                    let other = Run::new();
                    let puzzle = text(if direct { "jumble-off" } else { "jumble-on" });
                    let args = [("session", path(&folder)), ("menu", menu()), ("puzzle", puzzle)];
                    other.row("session.resume", json::object(args));
                    if what == "key" || what == "undo" {
                        other.key();
                    }
                    if what == "undo" {
                        other.invoke("session.undo", step(&other.status(), "undo"));
                    }
                    if what == "texts" {
                        let texts =
                            json::parse(br#"{"active":null,"tabs":[],"preferences":"dark","start_actions":[]}"#);
                        let revision = at(&other.status(), "revision").clone();
                        let texts = json::object([("revision", revision), ("inventory", texts.unwrap())]).canonical();
                        other.ok(unsafe { m6h_session_inventory(other.0, texts.as_ptr(), texts.len()) });
                    }
                    if what != "hold" {
                        other.close();
                    }
                    *seen.borrow_mut() = Some((Some(other), contents(&folder)));
                    Ok(())
                },
            );
            let direct_run = Run::new();
            let before = run.status();
            let why = if direct {
                let (at, menu, none, mut revision) = (place.to_str().unwrap(), path(&menu_file), ptr::null(), 0);
                let menu = menu.as_str().unwrap();
                let code = unsafe {
                    let (at, at_len, menu, menu_len) = (at.as_ptr(), at.len(), menu.as_ptr(), menu.len());
                    m6h_open_session(
                        direct_run.0,
                        M6H_PUZZLE_JUMBLE_OFF,
                        at,
                        at_len,
                        menu,
                        menu_len,
                        none,
                        0,
                        &mut revision,
                    )
                };
                assert_ne!(code, M6H_OK, "{what}");
                direct_run.error()
            } else {
                let Value::Object(mut args) = new_args(&place) else { unreachable!() };
                args.insert("menu".into(), path(&menu_file));
                args.insert("puzzle".into(), text("jumble-on"));
                assert_eq!(run.send(request("session.new", Value::Object(args))), M6H_E_SESSION, "{what}");
                run.error()
            };
            c600_session::fresh::watch(None);
            let made = format!("the session in `{}` was made, but it is not open", place.display());
            assert!(why.contains(&made), "{direct}, {what}: {why}");
            same(&before, &run.status());
            let (other, bytes) = theirs.borrow_mut().take().expect("somebody was there");
            assert!(contents(&place) == bytes, "{direct}, {what}: the solve that somebody took changed");
            // It is a whole solve, and theirs if they still hold it.
            if what == "hold" {
                assert!(why.contains("session_locked"), "{why}");
                other.unwrap().close();
            } else {
                assert_eq!(why.contains("the twist menu file changed"), direct && what == "menu", "{why}");
                assert_eq!(why.contains("another program changed `journal`"), what != "menu", "{why}");
            }
            let puzzle = text(if direct { "jumble-off" } else { "jumble-on" });
            direct_run
                .shortly(
                    "session.resume",
                    json::object([("session", path(&place)), ("menu", menu()), ("puzzle", puzzle)]),
                )
                .unwrap();
        }
    }
    run.close();
}

/// An open solve writes in place into its journal alone, so one that has another name outside is not opened.
#[test]
fn a_solve_whose_journal_has_another_name_is_not_opened() {
    let tmp = Temp::new("names");
    let folder = tmp.0.join("solve");
    let run = Run::new();
    run.create(&folder);
    run.key();
    run.close();
    let (whole, outside) = (contents(&folder), tmp.0.join("outside"));
    fs::hard_link(folder.join("journal"), &outside).unwrap();
    let resume = json::object([("session", path(&folder)), ("menu", menu())]);
    assert_eq!(run.send(request("session.resume", resume)), M6H_E_SESSION);
    assert!(contents(&folder) == whole, "{}", run.error());
    fs::remove_file(outside).unwrap();
    run.resume(&folder);
    run.close();
}

/// The notes are written in place too. A file with another name outside stays as it is: the times and origins are not
/// recorded, and the solve goes on.
#[test]
fn notes_that_have_another_name_are_not_written() {
    let tmp = Temp::new("notes-names");
    let folder = tmp.0.join("solve");
    let run = Run::new();
    run.create(&folder);
    run.key();
    run.close();
    let (before, outside) = (notes(&folder), tmp.0.join("outside"));
    fs::hard_link(folder.join("notes"), &outside).unwrap();
    run.resume(&folder);
    let journal = fs::read(folder.join("journal")).unwrap();
    run.key();
    assert_ne!(fs::read(folder.join("journal")).unwrap(), journal);
    assert_eq!(notes(&folder), before);
    fs::remove_file(outside).unwrap();
    run.key();
    assert_eq!(notes(&folder).iter().filter(|line| !line.is_empty()).count(), before.len() + 1);
    run.close();
}

/// Rule 5: every field that a caller gets is the one that it got when a session was still built in its own folder. What
/// is different is listed here.
#[test]
fn a_caller_gets_what_it_got_before() {
    type Fields<'a> = std::collections::BTreeMap<&'a str, &'a str>;
    const OVERLAY: &str = "1d508620846d999d44b3e7416d10c5919d3d32277d5a974c6a87d08370af58b2";
    let now = answers::answers();
    let mut before: Fields =
        include_str!("answers/4b3f7f1f.txt").lines().map(|l| l.split_once(" = ").unwrap()).collect();
    let mut now: Fields = now.iter().map(|line| line.split_once(" = ").unwrap()).collect();
    // Practice begins with the copy as it was made: there is nothing to undo yet (K2 gap 13).
    for field in ["practice/mechanical/undo/order", "practice/mechanical/undo/target"] {
        assert_eq!((before.remove(field), now.get(field)), (Some("3"), None));
    }
    assert_eq!(before.keys().find(|field| !now.contains_key(*field)), None);
    // A new session is opened as every other one, in an epoch of its own, which the names of its commands hold.
    let opened = [
        ("direct journal", "command_session command_epoch twist.apply command_epoch"),
        ("direct jumble journal", "command_session jumble.on command_epoch jumble.twist.menu command_epoch"),
        ("practice journal", "command_session session.practice twist.apply twist.apply command_epoch"),
        ("research journal", "command_session command_epoch"),
        ("research again journal", "command_session command_epoch command_epoch"),
        // Both indexes are there from the start.
        (
            "research files",
            "journal lock objects/<object> research/imports.json research/published.json research/session",
        ),
        (
            "research again files",
            "journal lock objects/<object> research/imports.json research/published.json research/session",
        ),
        // A reset names the copy that it made. A close gives no answer of its own, so the reset's is still there.
        ("reset/recovery_folder", "<varies>"),
        ("reset by a row/recovery_folder", "<varies>"),
        ("close/recovery_folder", "<varies>"),
        // The times and origins of a solve's actions stand beside its journal, and a copy takes them along (K2 P4).
        ("direct files", "journal lock notes objects/<object>"),
        ("direct jumble files", "journal lock notes objects/<object>"),
        (
            "new after another files",
            concat!(
                "journal lock notes objects/<object> objects/<object> previous/journal previous/notes ",
                "previous/objects/<object> previous/objects/<object> previous/workspace.json workspace.json",
            ),
        ),
        // The state of the customisations says more than it did (K2 C2), names the file that a write is made from (K2 C5) and
        // the keys that a set is made from (ADR-D01.74), and says whether they are a practice copy's own (W4).
        ("direct overlay", OVERLAY),
        ("direct jumble overlay", OVERLAY),
        ("new overlay", OVERLAY),
        ("new after another overlay", OVERLAY),
        ("practice overlay", OVERLAY),
        ("practice/mechanical/cursor", "0"),
        ("practice/mechanical/length", "0"),
        ("practice/mechanical/undo", "null"),
        ("practice/copy", "true"),
        // The start of a solve that followed another one is undone to that one, after a question (K2).
        ("new after another/undo_leaves_to", "\"<root>/solve\""),
        ("new by a row, then/undo_leaves_to", "\"<root>/solve\""),
    ];
    for (field, value) in opened {
        assert_eq!(now.remove(field), Some(value), "{field}");
        assert_ne!(before.get(field), Some(&value), "{field}");
    }
    let mut other = Vec::new();
    for (field, value) in now {
        let ours = field.starts_with("direct ") || field.starts_with("research/");
        let epoch = ours && ["epoch", "command", "request"].iter().any(|end| field.ends_with(end));
        // A solve has a name of its own, where every one had the same.
        let name = ours && field.ends_with("/session") && before.get(field) == Some(&"\"c9-shell\"");
        let same = before.get(field) == Some(&value);
        // K2 P3: every answer names its opening and the unsaved documents that came back, and a receipt its document.
        // SM-04: a receipt tells the moments of a finished puzzle that its command earned. K2 gap 13: every report says
        // whether the open solve is a practice copy, and which solve the next undo would leave it for. ADR-D01.14: the desk
        // has a history of its own, here without a step.
        let told = [
            ("/desk/cursor", "0"),
            ("/desk/length", "0"),
            ("/desk/redo", "null"),
            ("/desk/undo", "null"),
            ("/desk/before", "null"),
            ("/desk/before/cursor", "0"),
            ("/desk/before/length", "0"),
            ("/desk/after/cursor", "0"),
            ("/desk/after/length", "0"),
            ("/drafts/back", "[]"),
            ("/drafts/kept", "[]"),
            ("/drafts/unread", "null"),
            ("/drafts/good", "[]"),
            ("/opening", "<varies>"),
            ("/document", "null"),
            ("/moments", "[]"),
            ("/copy", "false"),
            ("/undo_leaves_to", "null"),
        ];
        let added = before.get(field).is_none() && told.iter().any(|(end, new)| field.ends_with(end) && value == *new);
        // The rows that the program serves grow with every package, and none of those that it served may go.
        let served = field.ends_with(" palette") && before.contains_key(field);
        if field.ends_with(" rows") {
            let rows: Vec<&str> = value.split(' ').collect();
            let gone = include_str!("answers/rows.txt").lines().filter(|row| !rows.contains(row));
            other.extend(gone.map(|row| format!("{field}: `{row}` is gone")));
            continue;
        }
        if !(same || added || served || (epoch || name) && value == "<varies>") {
            other.push(format!("{field}: {:?}, now {value}", before.get(field)));
        }
    }
    assert!(other.is_empty(), "{}", other.join("\n"));
}

/// P8-25: a creation that fails removes what it made and nothing else.
#[test]
fn a_failed_creation_keeps_what_others_put_where_it_is_built() {
    let tmp = Temp::new("foreign");
    let fixture = tmp.0.join("fixture");
    let assets = repo().join("assets");
    let kernel = Arc::new(c600_kernel::Kernel::load(&assets).unwrap());
    fixture::write(kernel, &assets, Path::new(menu().as_str().unwrap()), &fixture, &["KeyK"]).unwrap();
    let run = Run::new();
    run.create(&tmp.0.join("solve"));
    // Its letters are wrong, which shows only after the practice journal was made.
    let record = fixture.join("fixture.json");
    let Value::Object(mut broken) = json::parse(&fs::read(&record).unwrap()).unwrap() else { panic!() };
    broken.insert("committed".into(), Value::Array(vec![json::object([])]));
    fs::write(&record, Value::Object(broken).canonical()).unwrap();
    let practice = tmp.0.join("practice");
    let built = {
        let root = tmp.0.clone();
        move || {
            let mut entries = fs::read_dir(&root).unwrap().map(|entry| entry.unwrap().path());
            entries.find(|at| at.extension().is_some_and(|end| end == "new"))
        }
    };
    // Another program puts its files there as soon as the journal is.
    let (looks, puts) = (built.clone(), built.clone());
    meanwhile(
        move || looks().is_some_and(|built| built.join("journal").exists()),
        move || {
            let built = puts().unwrap();
            fs::write(built.join("note.txt"), b"note").unwrap();
            fs::create_dir(built.join("objects/theirs")).unwrap();
            fs::write(built.join("objects/theirs/deep.txt"), b"deep")
        },
    );
    let args = json::object([("session", path(&practice)), ("fixture", path(&record)), ("confirm", Value::Bool(true))]);
    assert_eq!(run.send(request("session.practice", args)), M6H_E_SESSION);
    c600_session::fresh::watch(None);
    let built = built().expect("the folder with the other program's files stays");
    assert_eq!(fs::read(built.join("note.txt")).ok().as_deref(), Some(b"note".as_slice()), "{}", run.error());
    assert_eq!(fs::read(built.join("objects/theirs/deep.txt")).ok().as_deref(), Some(b"deep".as_slice()));
    // P8-50: it is not only what was made, so nothing of it goes.
    assert!(built.join("journal").exists() && built.join("lock").exists(), "{:?}", contents(&built).keys());
    assert!(!practice.exists());
    let why = run.error();
    assert!(why.contains("not taken back") && why.contains(built.to_str().unwrap()), "{why}");
    // The next creation there names the folder that stays.
    let next = run.create(&practice);
    assert_eq!(at(&next, "unfinished_folders"), &Value::Array(vec![path(&built)]));
    run.close();
}

/// K2 P3, P3-01: an exit whose log is not written keeps the session open with its unsaved documents, byte for byte, and
/// says why. It closes once the log can be written, which then holds them, or once the solver has discarded them.
#[test]
fn a_failed_exit_keeps_the_session_and_its_unsaved_documents() {
    for discard in [false, true] {
        let tmp = Temp::new(&format!("exit-{discard}"));
        let folder = tmp.0.join("solve");
        let run = Run::new();
        run.create(&folder);
        run.key();
        let before = run.status();
        let id = run.draft();
        // A folder stands where the log goes.
        let log = folder.join("saves/session.c600log");
        fs::create_dir_all(log.join("held")).unwrap();
        for _ in 0..2 {
            assert_eq!(unsafe { m6h_close_session(run.0, 0, &mut 0) }, M6H_E_SESSION, "the session closed");
            let reason = run.error();
            assert!(reason.contains("KN4:resource_limit.disk_full"), "{reason}");
            assert!(reason.contains("unsaved documents (1)"), "{reason}");
            same(&before, &run.status());
            run.drafted(&id);
        }
        if discard {
            run.discard(&id);
            // The journal has the solve, so the session goes without its log.
            let mut pass = 9;
            run.ok(unsafe { m6h_close_session(run.0, 0, &mut pass) });
            assert_eq!(pass, 0);
        } else {
            fs::remove_dir_all(&log).unwrap();
            run.close();
            assert!(fs::read_to_string(&log).unwrap().contains(DRAFT.trim_end()), "the log holds the script");
            // Every opening of the solve brings the script back, byte for byte and unsaved, however often it is closed,
            // until the solver saves or discards it.
            for _ in 0..2 {
                let resumed = run.resume(&folder);
                run.drafted(&id);
                let back = json::object([
                    ("back", Value::Array(vec![text(&id)])),
                    ("good", Value::Array(vec![])),
                    ("kept", Value::Array(vec![])),
                    ("unread", Value::Null),
                ]);
                assert_eq!(at(&resumed, "drafts"), &back);
                run.close();
                assert!(fs::read_to_string(&log).unwrap().contains(DRAFT.trim_end()), "the log holds it still");
            }
            run.resume(&folder);
            run.discard(&id);
            run.close();
            assert!(!fs::read_to_string(&log).unwrap().contains(DRAFT.trim_end()), "it was discarded");
            let resumed = run.resume(&folder);
            assert_eq!(at(&resumed, "drafts/back"), &Value::Array(vec![]));
            assert!(run.documents().is_empty());
            run.close();
        }
    }
}

/// K2 P3, R2-02: a log of the last exit that does not read is not written over: a copy beside it keeps it, and the answer of
/// the resume names that. A log that cannot be looked at now stays, and so does the session with an unsaved document.
#[test]
fn a_log_with_unread_drafts_is_kept() {
    let tmp = Temp::new("unread-log");
    let folder = tmp.0.join("solve");
    let saves = folder.join(SAVES);
    let log = saves.join("session.c600log");
    let run = Run::new();
    run.create(&folder);
    run.close();
    fs::write(&log, b"a later version's log").unwrap();
    let resumed = run.resume(&folder);
    run.close();
    assert_ne!(fs::read(&log).unwrap(), b"a later version's log", "this session's log has its place");
    let kept = "session.unread-1.c600log";
    assert_eq!(fs::read(saves.join(kept)).ok().as_deref(), Some(b"a later version's log".as_slice()), "it is lost");
    assert_eq!(at(&resumed, "drafts/kept"), &Value::Array(vec![text(kept)]));

    fs::remove_file(&log).unwrap();
    fs::create_dir_all(log.join("held")).unwrap();
    let resumed = run.resume(&folder);
    assert_eq!(at(&resumed, "drafts/unread/code"), &text(c600_command::code::ARGUMENT_FORM));
    let id = run.draft();
    assert!(run.stays().contains("unsaved documents (1)"));
    run.drafted(&id);
    fs::remove_dir_all(&log).unwrap();
    run.close();
    assert_eq!(at(&run.resume(&folder), "drafts/back"), &Value::Array(vec![text(&id)]));
    run.drafted(&id);
    run.discard(&id);
    run.close();
}

/// K2 P3, R2-07: a session's journal comes to lie in the folder that holds the chosen log, so that log can be written no
/// more. The solver leaves all the same once nothing is unsaved: the session's own log takes the session, and the record of
/// the close says so.
#[test]
fn a_solve_whose_chosen_log_is_refused_closes_with_its_own() {
    let tmp = Temp::new("way-out");
    let (folder, docs) = (tmp.0.join("solve"), tmp.0.join("docs"));
    fs::create_dir(&docs).unwrap();
    let run = Run::new();
    run.create(&folder);
    run.open_folder(&docs);
    run.choose_log("docs/copy.c600log");
    let before = fs::read(docs.join("copy.c600log")).unwrap();
    run.key();
    let id = run.draft();
    fs::write(docs.join("journal"), b"another session's").unwrap();
    for _ in 0..2 {
        let reason = run.stays();
        assert!(reason.contains(c600_command::code::NOT_GRANTED), "{reason}");
        assert!(reason.contains("unsaved documents (1)"), "{reason}");
        run.drafted(&id);
    }
    run.discard(&id);
    run.close();
    let check = json::parse(read(|b, n, s| unsafe { m6h_check(run.0, b, n, s) }).as_bytes()).unwrap();
    let own = fs::read(folder.join(SAVES).join("session.c600log")).unwrap();
    assert_eq!(at(&check, "log/file"), &text("session.c600log"));
    assert_eq!(at(&check, "log/sha256"), &text(&c600_digest::sha256_hex(&own)));
    assert_eq!(at(&check, "log/unwritten/file"), &text("docs/copy.c600log"));
    assert_eq!(at(&check, "log/unwritten/code"), &text(c600_command::code::NOT_GRANTED));
    assert_eq!(fs::read(docs.join("copy.c600log")).unwrap(), before, "nothing was written beside the journal");
}

/// K2 P3, R2-03: whether a session goes is decided by the code of its failed exit. The chosen log is named after the code
/// that asks for a confirmation here, where the system allows such a name.
#[test]
fn a_file_named_after_a_code_lets_no_unsaved_document_go() {
    let tmp = Temp::new("named");
    let (folder, docs) = (tmp.0.join("solve"), tmp.0.join("docs"));
    fs::create_dir(&docs).unwrap();
    let run = Run::new();
    run.create(&folder);
    run.open_folder(&docs);
    let code = c600_command::code::CONFIRMATION_REQUIRED;
    let name = format!("{}.c600log", if cfg!(unix) { code } else { "log" });
    run.choose_log(&format!("docs/{name}"));
    let id = run.draft();
    // A folder stands where the log goes.
    fs::remove_file(docs.join(&name)).unwrap();
    fs::create_dir_all(docs.join(&name).join("held")).unwrap();
    for _ in 0..2 {
        let reason = run.stays();
        assert!(reason.contains(c600_session::code::DISK_FULL) && reason.contains(&name), "{reason}");
        run.drafted(&id);
    }
    run.discard(&id);
    run.close();
}

/// K2 P3, P3-01: a session that can only be read keeps its unsaved documents too. They can still be saved, or closed with
/// the solver's word, and it closes then.
#[test]
fn a_session_in_recovery_keeps_its_unsaved_documents() {
    let tmp = Temp::new("recovery-documents");
    let (folder, docs) = (tmp.0.join("solve"), tmp.0.join("docs"));
    fs::create_dir(&docs).unwrap();
    let run = Run::new();
    run.create(&folder);
    run.open_folder(&docs);
    let id = run.draft();
    let journal = folder.join("journal");
    let mut perms = fs::metadata(&journal).unwrap().permissions();
    perms.set_readonly(true);
    fs::set_permissions(&journal, perms.clone()).unwrap();
    run.key();
    assert_eq!(unsafe { m6h_close_session(run.0, 0, &mut 0) }, M6H_E_SESSION, "the session closed");
    assert!(run.error().contains("unsaved documents (1)"), "{}", run.error());
    run.drafted(&id);
    let to = json::object([("document", text(&id)), ("destination", text("docs/a.6cs"))]);
    run.invoke("file.document.save_as", to);
    assert_eq!(fs::read(docs.join("a.6cs")).unwrap(), DRAFT.as_bytes());
    let mut pass = 9;
    run.ok(unsafe { m6h_close_session(run.0, 0, &mut pass) });
    assert_eq!(pass, 0);
    perms.set_readonly(false);
    fs::set_permissions(&journal, perms).unwrap();
}

/// K2 P3, P3-02: no way to another session drops an unsaved document: a new one, a resumed one, a practice, the return
/// from it and the undo of a new session are refused while one is open, with Jumble off and on, and go on once it is
/// closed. A reset stays in the session and keeps its documents.
#[test]
fn no_other_session_opens_over_unsaved_documents() {
    let tmp = Temp::new("switch");
    let fixture = tmp.0.join("fixture");
    let assets = repo().join("assets");
    let kernel = Arc::new(c600_kernel::Kernel::load(&assets).unwrap());
    fixture::write(kernel, &assets, Path::new(menu().as_str().unwrap()), &fixture, &["KeyK"]).unwrap();
    let run = Run::new();
    run.create(&tmp.0.join("other"));
    run.close();
    for jumble in [false, true] {
        let place = |name: &str| tmp.0.join(format!("{name}-{jumble}"));
        let refused = |request: Value, id: &str| {
            let before = run.status();
            assert_eq!(run.send(request.clone()), M6H_E_SESSION, "{}", request.canonical());
            let reason = run.error();
            assert!(reason.contains("KN5:input.confirmation_required"), "{reason}");
            assert!(reason.contains("unsaved documents (1): save or close them first"), "{reason}");
            same(&before, &run.status());
            run.drafted(id);
        };
        let open = |folder: &Path| if jumble { run.jumble(folder) } else { run.create(folder) };
        open(&place("solve"));
        run.key();
        let id = run.draft();
        let reset = json::object([("session", at(&run.status(), "session").clone()), ("confirm", Value::Bool(true))]);
        run.row("session.reset", reset);
        run.drafted(&id);

        let resume = || json::object([("session", path(&tmp.0.join("other"))), ("menu", menu())]);
        refused(request("session.resume", resume()), &id);
        refused(request("session.new", new_args(&place("next"))), &id);
        assert!(!place("next").exists());
        let practice = json::object([
            ("session", path(&place("practice"))),
            ("fixture", path(&fixture.join("fixture.json"))),
            ("confirm", Value::Bool(true)),
        ]);
        refused(request("session.practice", practice.clone()), &id);
        assert!(!place("practice").exists());
        run.discard(&id);

        let copy = run.row("session.practice", practice);
        let id = run.draft();
        let Value::Object(mut leave) = at(&copy, "practice").clone() else { panic!("{copy:?}") };
        leave.insert("confirm".into(), Value::Bool(true));
        let leave = Value::Object(leave);
        refused(request("session.practice", leave.clone()), &id);
        run.discard(&id);
        run.row("session.practice", leave);

        // The undo of a new session goes back to the earlier one, by its row and by its key.
        let next = open(&place("next"));
        let id = run.draft();
        refused(request("session.undo", step(&next, "undo")), &id);
        let earlier = place("solve");
        let earlier = earlier.file_name().unwrap().to_str().unwrap();
        asks_to_leave_for(earlier, &run.pressed("Ctrl+KeyZ").unwrap_err());
        run.drafted(&id);
        same(&next, &run.status());
        run.discard(&id);
        run.row("session.undo", step(&next, "undo"));
        assert_eq!(at(&run.status(), "folder"), &path(&place("solve")));
        run.row("session.resume", resume());
        run.close();
    }
}
/// K2 P3, P3-13: a playback that a lost engine left running is stopped in the journal once its session's resume is
/// accepted, and once only. A resume that is refused writes nothing, and where the stop cannot be written the session
/// says that its recording is unavailable.
#[test]
fn an_accepted_resume_recovers_an_interrupted_playback_and_a_refused_one_writes_nothing() {
    use c600_command::code::ENGINE_LOST;
    use c600_command::{Fate, PlayStatus, PlaybackState, Recorder, Stop};
    let tmp = Temp::new("playback");
    let folder = tmp.0.join("solve");
    let run = Run::new();
    run.create(&folder);
    run.close();
    let layout = json::object([("layout", text("main"))]);
    let recording = older::keep(&folder, "r", vec![older::step("view.layout.select", layout, None)]).digest();
    let interrupt = || {
        let disk = c600_session::disk::FsDisk::new(&folder).unwrap();
        let mut recorder = c600_session::JournalStore::open(Box::new(disk)).unwrap().recorder();
        assert_eq!(recorder.save_playback("r", &PlaybackState::new("p", &recording, 0)), Fate::Durable);
    };
    // Every state of the playback that the journal holds, in order.
    let states = || -> Vec<PlayStatus> {
        let frames = c600_session::journal::scan(&fs::read(folder.join("journal")).unwrap()).payloads;
        let frames = frames.iter().map(|frame| json::parse(frame).unwrap());
        let playback = frames.filter(|frame| frame.get("kind") == Some(&text("c600-playback-draft")));
        playback.map(|frame| PlaybackState::from_json(at(&frame, "value")).unwrap().status).collect()
    };
    let recording = || {
        run.ok(unsafe { m6h_services(run.0) });
        at(&run.answer(), "services/recording").clone()
    };
    let (running, stopped) = (PlayStatus::Running, PlayStatus::Stopped(Stop::Code(ENGINE_LOST.to_owned())));
    interrupt();

    // Refused at its last check, after the replay.
    let inventory = folder.join("workspace.json");
    let whole = fs::read(&inventory).unwrap();
    fs::write(&inventory, b"{").unwrap();
    let before = contents(&folder);
    let open = json::object([("session", path(&folder)), ("menu", menu())]);
    assert_eq!(run.send(request("session.resume", open)), M6H_E_SESSION);
    assert!(before == contents(&folder), "a refused resume wrote");
    fs::write(&inventory, whole).unwrap();

    for _ in 0..2 {
        run.resume(&folder);
        assert_eq!(states(), [running.clone(), stopped.clone()], "the journal of the accepted session");
        assert_eq!(recording(), Value::Null);
        run.close();
    }

    interrupt();
    // The first append is the epoch, the second the stop.
    c600_session::command_store::fail_journal_sync(2, false);
    run.resume(&folder);
    c600_session::command_store::fail_journal_sync(0, false);
    assert_eq!(states(), [running.clone(), stopped.clone(), running.clone()]);
    let why = recording();
    assert_eq!(at(&why, "code"), &text("KN4:resource_limit.disk_full"), "{why:?}");
    let (row, args) = ("recording.play", r#"{"recording":"r"}"#);
    run.ok(unsafe { m6h_invoke(run.0, row.as_ptr(), row.len(), args.as_ptr(), args.len(), &mut 0) });
    assert_eq!(at(&run.answer(), "status/error/code"), at(&why, "code"));
    run.close();
    run.resume(&folder);
    assert_eq!(states(), [running.clone(), stopped.clone(), running, stopped]);
    assert_eq!(recording(), Value::Null);
    run.close();
}
/// K2 P3, P3-14: a result belongs to the session and the epoch that made it. In another solve at the same state, and in
/// the same solve once it is opened again, it is stale and names where it came from.
#[test]
fn a_result_is_stale_in_every_other_session_and_epoch() {
    let tmp = Temp::new("results");
    let run = Run::new();
    let first = run.create(&tmp.0.join("first"));
    let sent = run.invoke("file.document.compile", json::object([("document", text("session"))]));
    let command = at(&sent, "command").as_str().unwrap().to_owned();
    let result = || {
        run.ok(unsafe { m6h_jobs(run.0) });
        let listed = run.answer();
        let row = at(&listed, "results").as_array().unwrap().iter().find(|row| at(row, "type") == &text("document"));
        row.cloned()
    };
    let end = std::time::Instant::now() + std::time::Duration::from_secs(60);
    while result().is_none() {
        assert!(std::time::Instant::now() < end, "the compile does not end");
        std::thread::sleep(std::time::Duration::from_millis(2));
        run.ok(unsafe { m6h_pump(run.0) });
    }
    let look = |stale: bool| {
        let listed = result().unwrap();
        let (request, digest) = (at(&listed, "request").as_str().unwrap(), at(&listed, "digest").as_str().unwrap());
        run.ok(unsafe {
            m6h_job_result(
                run.0,
                command.as_ptr(),
                command.len(),
                request.as_ptr(),
                request.len(),
                digest.as_ptr(),
                digest.len(),
            )
        });
        let rows = [listed, run.answer()];
        for row in &rows {
            assert_eq!(at(row, "opening"), at(&first, "opening"));
            assert_eq!(at(row, "stale"), &Value::Bool(stale), "{}", row.canonical());
        }
        rows
    };
    look(false);
    let second = run.create(&tmp.0.join("second"));
    assert_eq!(at(&second, "revision/digest"), at(&first, "revision/digest"), "the two solves are at one state");
    look(true);
    let again = run.resume(&tmp.0.join("first"));
    assert_eq!(at(&again, "session"), at(&first, "session"));
    for row in look(true) {
        assert_eq!(at(&row, "session"), at(&first, "session"));
        assert_eq!(at(&row, "epoch"), at(&first, "revision/epoch"));
    }
    run.close();
}
#[test]
fn the_checked_row_sees_an_undone_opening_and_no_token_is_recycled() {
    let tmp = Temp::new("opening");
    let run = Run::new();
    let none = run.status();
    let a = run.create(&tmp.0.join("a"));
    let b = run.create(&tmp.0.join("b"));
    let mark = json::object([("opening", at(&b, "opening").clone())]).canonical();
    let row = "file.document.new";
    let args = r#"{"kind":"script"}"#;
    let mut job = 99;
    run.row("session.undo", step(&b, "undo"));
    run.ok(unsafe {
        m6h_invoke_on(run.0, mark.as_ptr(), mark.len(), row.as_ptr(), row.len(), args.as_ptr(), args.len(), &mut job)
    });
    assert_eq!(job, 0);
    let refused = run.answer();
    let again = run.status();
    assert_eq!(at(&again, "session"), at(&a, "session"));
    assert_eq!(at(&refused, "opening"), at(&again, "opening"));
    assert_eq!(at(&refused, "code"), &text("KN5:stale.revision_changed"));
    assert!(run.documents().is_empty());
    run.close();
    let after = run.status();
    let openings = [&none, &a, &b, &again, &after].map(|v| at(v, "opening").as_str().unwrap());
    assert_eq!(std::collections::BTreeSet::from(openings).len(), 5);
    for status in [a, b] {
        assert_eq!(at(&status, "opening"), at(&status, "receipt/opening"));
    }
}
