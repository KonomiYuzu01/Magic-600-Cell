//! A backup of a solve into a folder, the look at one, and the way back, over the C interface and the fake core. What must
//! never happen:
//!
//! 1. The solve that is backed up changes by a byte, however the backup ends.
//! 2. A half-written folder reads as whole.
//! 3. A backup goes over another solve's, over a file that is none, or over steps that the solve does not have; or, unless the
//!    solver says so, over a text that the solve does not have.
//! 4. A solve that is brought back replaces, joins or closes one that is there.
//! 5. A full disk, a fault or a stop leaves a folder that looks finished.
//! 6. The end of the program waits without bound for a copy, a look or a way back.
//! 7. A link in a backup's folder leads out of it.
//! 8. The window waits for a folder that the solver named, or for the bytes of a solve that comes back.
//!
//! A step of the copy is held or made to fail where the host itself takes it ([`backup::watch`]), so nothing here depends on
//! how fast a side is. The folder of the solves is one of this test for the whole process: no real user's is looked at.

#[path = "../../tests/common/mod.rs"]
mod common;

use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::ptr;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::thread::{current, ThreadId};
use std::time::{Duration, Instant};

use c600_kernel::json::{self, Value};
use c600_render::FakeCore;
use c600_session::journal::scan;
use c600_shell_host::backup::{self, m6h_backup_look, m6h_backup_restore, m6h_backup_start, Act, FILE};
use c600_shell_host::lifecycle::{m6h_lifecycle, m6h_lifecycle_take, m6h_session_inventory, OpeningStep};
use c600_shell_host::results::{
    m6h_job_cancel, m6h_job_result, m6h_jobs, m6h_receipts, M6H_JOB_OPENING, M6H_JOB_SESSION,
};
use c600_shell_host::services::{m6h_documents, m6h_edit_document_on, m6h_invoke_on, m6h_open_folder};
use c600_shell_host::*;
use common::{functions, support::SIZE, Shim};

/// Longer than any end of a program may take, and shorter than a test that hangs.
const BOUND: Duration = Duration::from_secs(20);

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
    keys.split('/').fold(v, |v, k| v.get(k).unwrap_or_else(|| panic!("missing {k} in {}", v.canonical())))
}

/// The member of `v` under `keys`, if it has one.
fn at_all<'a>(v: &'a Value, keys: &str) -> Option<&'a Value> {
    keys.split('/').try_fold(v, |v, key| v.get(key))
}

fn word<'a>(v: &'a Value, keys: &str) -> &'a str {
    at(v, keys).as_str().unwrap_or_else(|| panic!("{keys} is no text in {}", v.canonical()))
}

fn read(call: impl Fn(*mut u8, u32, &mut u32) -> i32) -> String {
    let mut size = 0;
    assert_eq!(call(ptr::null_mut(), 0, &mut size), M6H_E_INVALID_ARGUMENT);
    let mut bytes = vec![0; size as usize];
    assert_eq!(call(bytes.as_mut_ptr(), size, &mut size), M6H_OK);
    bytes.pop();
    String::from_utf8(bytes).unwrap()
}

/// The folder that new solves go to, in this test's own.
fn solves() -> PathBuf {
    static HOME: OnceLock<PathBuf> = OnceLock::new();
    HOME.get_or_init(|| {
        let home = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("w7-{}", std::process::id()));
        for name in ["LOCALAPPDATA", "XDG_DATA_HOME"] {
            std::env::set_var(name, &home);
        }
        let root = c600_session::sessions_root().unwrap();
        assert!(root.starts_with(env!("CARGO_TARGET_TMPDIR")), "{}", root.display());
        root
    })
    .clone()
}

/// The folder of the solves and one for backups, for one test at a time.
struct Ground {
    solves: PathBuf,
    /// In the spelling of the system, as a watch is asked for by it.
    backups: PathBuf,
    _one: MutexGuard<'static, ()>,
}

impl Ground {
    fn new() -> Ground {
        static ONE: Mutex<()> = Mutex::new(());
        let one = ONE.lock().unwrap_or_else(|held| held.into_inner());
        let solves = solves();
        let home = solves.ancestors().nth(2).unwrap().to_owned();
        let _ = fs::remove_dir_all(&home);
        fs::create_dir_all(&solves).unwrap();
        let backups = home.join("backups");
        fs::create_dir(&backups).unwrap();
        Ground { solves, backups: backups.canonicalize().unwrap(), _one: one }
    }

    /// A new folder for a backup.
    fn folder(&self, name: &str) -> PathBuf {
        let folder = self.backups.join(name);
        fs::create_dir(&folder).unwrap();
        folder
    }
}

impl Drop for Ground {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(self.solves.ancestors().nth(2).unwrap());
    }
}

/// Every file and folder below `folder` with its bytes. A link is told by where it leads.
fn all(folder: &Path) -> BTreeMap<PathBuf, Option<Vec<u8>>> {
    let (mut found, mut open) = (BTreeMap::new(), vec![folder.to_owned()]);
    while let Some(dir) = open.pop() {
        for entry in fs::read_dir(&dir).unwrap() {
            let (at, kind) = entry.map(|e| (e.path(), e.file_type().unwrap())).unwrap();
            let bytes = match (kind.is_symlink(), kind.is_dir()) {
                (true, _) => Some(fs::read_link(&at).unwrap().to_string_lossy().into_owned().into_bytes()),
                (_, true) => None,
                _ => Some(common::bytes_beside_an_open_solve(&at)),
            };
            open.extend(bytes.is_none().then(|| at.clone()));
            found.insert(at.strip_prefix(folder).unwrap().to_owned(), bytes);
        }
    }
    found
}

/// What a window that shows `document` expects of it.
fn expected(document: &Value) -> Value {
    json::object(["document", "number", "edit", "sha256", "file"].map(|key| (key, at(document, key).clone())))
}

/// The names in `folder`.
fn names(folder: &Path) -> Vec<String> {
    let mut names: Vec<_> =
        fs::read_dir(folder).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
    names.sort();
    names
}

/// One window of the program.
struct Run {
    host: *mut ShellHost,
    shim: *mut Shim,
    looks: std::cell::Cell<i64>,
}

impl Drop for Run {
    fn drop(&mut self) {
        unsafe {
            m6h_destroy(self.host);
            drop(Box::from_raw(self.shim));
        }
    }
}

impl Run {
    fn new() -> Run {
        let shim = Box::into_raw(Box::new(Shim { fake: FakeCore::on_surface(SIZE), pad: 0 }));
        let assets = repo().join("assets");
        let assets = assets.to_str().unwrap();
        let mut host = ptr::null_mut();
        let made = unsafe { m6h_create(&functions(), shim.cast(), assets.as_ptr(), assets.len(), &mut host) };
        assert_eq!(made, M6H_OK);
        let run = Run { host, shim, looks: Default::default() };
        run.ok(unsafe { m6h_set_viewport(host, SIZE.0, SIZE.1) });
        let camera = [0., 1., 0., 0., -1., 0., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1.];
        run.ok(unsafe { m6h_set_camera(host, camera.as_ptr()) });
        run
    }

    fn error(&self) -> String {
        read(|b, n, s| unsafe { m6h_last_error(self.host, b, n, s) })
    }

    fn ok(&self, code: i32) {
        assert_eq!(code, M6H_OK, "{}", self.error());
    }

    fn answer(&self) -> Value {
        json::parse(read(|b, n, s| unsafe { m6h_answer(self.host, b, n, s) }).as_bytes()).unwrap()
    }

    fn row(&self, row: &str, args: Value) -> Value {
        let request = json::object([("row", text(row)), ("args", args)]).canonical();
        self.ok(unsafe { m6h_lifecycle(self.host, request.as_ptr(), request.len()) });
        self.answer()
    }

    fn status(&self) -> Value {
        self.ok(unsafe { m6h_lifecycle(self.host, b"{}".as_ptr(), 2) });
        self.answer()
    }

    fn create(&self, folder: &Path, puzzle: &str) -> Value {
        let args =
            [("session", path(folder)), ("menu", menu()), ("puzzle", text(puzzle)), ("confirm", Value::Bool(true))];
        self.row("session.new", json::object(args))
    }

    fn resume(&self, folder: &Path) -> Value {
        self.row("session.resume", json::object([("session", path(folder)), ("menu", menu())]))
    }

    /// Saves a workspace with `theme` among its preferences, as the window does.
    fn prefers(&self, theme: &str) {
        let inventory = format!(r#"{{"active":null,"tabs":[],"preferences":"{theme}","start_actions":[]}}"#);
        let inventory = json::parse(inventory.as_bytes()).unwrap();
        let revision = at(&self.status(), "revision").clone();
        let saved = json::object([("revision", revision), ("inventory", inventory)]).canonical();
        self.ok(unsafe { m6h_session_inventory(self.host, saved.as_ptr(), saved.len()) });
    }

    fn turns(&self, count: usize) {
        for key in ["KeyK", "KeyJ"].into_iter().cycle().take(count) {
            self.ok(unsafe { m6h_key_down(self.host, key.as_ptr(), key.len(), 0, ptr::null_mut()) });
            self.ok(unsafe { m6h_key_up(self.host, key.as_ptr(), key.len()) });
        }
    }

    fn close(&self) {
        let mut pass = 0;
        self.ok(unsafe { m6h_close_session(self.host, 0, &mut pass) });
        assert_eq!(pass, 1);
    }

    /// A new script with `contents` that no file holds.
    fn draft(&self, contents: &str) {
        let (row, args) = ("file.document.new", r#"{"kind":"script"}"#);
        let mut job = 0;
        self.ok(unsafe { m6h_invoke(self.host, row.as_ptr(), row.len(), args.as_ptr(), args.len(), &mut job) });
        self.ok(unsafe { m6h_documents(self.host) });
        let open = self.answer();
        let newest = at(&open, "documents").as_array().unwrap().last().unwrap().clone();
        let on = [("opening", at(&open, "opening").clone()), ("document", expected(&newest))];
        let on = json::object(on).canonical();
        read(|p, n, size| unsafe {
            m6h_edit_document_on(self.host, on.as_ptr(), on.len(), contents.as_ptr(), contents.len(), p, n, size)
        });
    }

    fn pump(&self) {
        self.ok(unsafe { m6h_pump(self.host) });
    }

    /// Runs a row, with the document that it is for.
    fn runs(&self, row: &str, args: Value, document: Option<Value>) {
        self.ok(unsafe { m6h_documents(self.host) });
        let opening = ("opening", at(&self.answer(), "opening").clone());
        let on = match document {
            Some(document) => json::object([opening, ("document", document)]),
            None => json::object([opening]),
        };
        let (on, args, mut job) = (on.canonical(), args.canonical(), 0);
        self.ok(unsafe {
            let ((on, on_len), (at, len)) = ((on.as_ptr(), on.len()), (args.as_ptr(), args.len()));
            m6h_invoke_on(self.host, on, on_len, row.as_ptr(), row.len(), at, len, &mut job)
        });
        let answer = self.answer();
        assert!(["committed", "completed"].contains(&word(&answer, "status/name")), "{}", answer.canonical());
    }

    fn saves_macro(&self, name: &str, letters: &[i64]) {
        let moves = Value::Array(letters.iter().map(|&n| Value::Int(n)).collect());
        let word = json::object([("kind", text("word")), ("moves", moves)]);
        let recipe = json::object([("recipe", Value::Array(vec![word]))]);
        let args = [("name", text(name)), ("word", recipe), ("confirm", Value::Bool(true))];
        self.runs("macro.save", json::object(args), None);
    }

    /// The version of the macro `name` as the window reads it.
    fn macro_version(&self, name: &str) -> i64 {
        let asked = br#"{"read":"macro.library","limit":200,"after":null,"at":null}"#;
        self.ok(unsafe { c600_shell_host::readings::m6h_solve_read(self.host, asked.as_ptr(), asked.len()) });
        let library = self.answer();
        let macros = at(&library, "value/macros").as_array().unwrap();
        let one = macros.iter().find(|one| word(one, "name") == name).unwrap();
        at(one, "reference/version").as_i64().unwrap()
    }

    /// The open documents.
    fn documents(&self) -> Vec<Value> {
        self.ok(unsafe { m6h_documents(self.host) });
        at(&self.answer(), "documents").as_array().unwrap().to_vec()
    }

    /// Closes every document with what it holds.
    fn drops_texts(&self) {
        for document in self.documents() {
            let args = [("document", at(&document, "document").clone()), ("discard", Value::Bool(true))];
            self.runs("file.document.close", json::object(args), Some(expected(&document)));
        }
    }

    /// Asks for a backup into `folder`: the answer and the job, 0 for a refusal.
    fn asks(&self, folder: &Path) -> (Value, u64) {
        self.asks_for(json::object([("folder", path(folder))]))
    }

    fn asks_for(&self, request: Value) -> (Value, u64) {
        let (request, mut job) = (request.canonical(), 99);
        self.ok(unsafe { m6h_backup_start(self.host, request.as_ptr(), request.len(), &mut job) });
        (self.answer(), job)
    }

    /// The backup into `folder` begins. The thread of a copy that was stopped comes free for it.
    fn begins(&self, folder: &Path) -> u64 {
        let (answer, job) = self.asks(folder);
        assert_eq!(word(&answer, "status/name"), "running", "{}", answer.canonical());
        assert_eq!(at(&answer, "status/job"), &Value::Int(job as i64));
        assert_eq!(at(&answer, "folder"), &path(folder));
        job
    }

    /// The backup into `folder` does not begin: the code and the words.
    fn refused(&self, folder: &Path) -> (String, String) {
        let (answer, job) = self.asks(folder);
        assert_eq!((word(&answer, "status/name"), job), ("refused", 0), "{}", answer.canonical());
        (word(&answer, "status/error/code").to_owned(), word(&answer, "status/error/detail").to_owned())
    }

    /// The receipt of `job` of the solve, once it has ended.
    fn ends(&self, job: u64) -> Value {
        let end = Instant::now() + 3 * BOUND;
        while Instant::now() < end {
            self.ok(unsafe { m6h_receipts(self.host, 0, ptr::null_mut()) });
            let all = self.answer();
            let ended = at(&all, "receipts").as_array().unwrap().iter().rev().find(|receipt| {
                at(receipt, "job") == &Value::Int(job as i64) && at(receipt, "status") != &text("running")
            });
            if let Some(receipt) = ended {
                return receipt.clone();
            }
            self.pump();
            std::thread::yield_now();
        }
        panic!("the job {job} does not end");
    }

    /// What the job of `receipt`, which ended with a result, says of the backup.
    fn result(&self, receipt: &Value) -> Value {
        let (command, digest) = (word(receipt, "command"), word(receipt, "result/digest"));
        self.ok(unsafe {
            let (at, len) = (command.as_ptr(), command.len());
            m6h_job_result(self.host, at, len, ptr::null(), 0, digest.as_ptr(), digest.len())
        });
        let result = self.answer();
        assert_eq!(word(&result, "type"), "document", "{}", result.canonical());
        at(&result, "value").clone()
    }

    /// Backs the open solve up into `folder`; what the window is told of the file.
    fn backs_up(&self, folder: &Path) -> Value {
        let job = self.begins(folder);
        let receipt = self.ends(job);
        assert_eq!(word(&receipt, "status"), "completed", "{}", receipt.canonical());
        let result = self.result(&receipt);
        assert_eq!(word(&result, "publication"), "published", "{}", result.canonical());
        result
    }

    /// The backup into `folder` begins and fails: the code and the words.
    fn fails(&self, folder: &Path) -> (String, String) {
        let job = self.begins(folder);
        let receipt = self.ends(job);
        assert_eq!(word(&receipt, "status"), "failed", "{}", receipt.canonical());
        (word(&receipt, "code").to_owned(), word(&receipt, "message").to_owned())
    }

    fn stop(&self, owner: u32, job: u64) -> bool {
        let mut cancelled = 9;
        self.ok(unsafe { m6h_job_cancel(self.host, owner, job, &mut cancelled) });
        cancelled == 1
    }

    /// The live jobs of `owner`.
    fn jobs(&self, owner: &str) -> Vec<Value> {
        self.ok(unsafe { m6h_jobs(self.host) });
        let jobs = self.answer();
        at(&jobs, "jobs").as_array().unwrap().iter().filter(|job| at(job, "owner") == &text(owner)).cloned().collect()
    }

    fn asks_look(&self, look: i64, folder: &Path) -> Value {
        let request = json::object([("look", Value::Int(look)), ("folder", path(folder))]).canonical();
        self.ok(unsafe { m6h_backup_look(self.host, request.as_ptr(), request.len()) });
        self.answer()
    }

    /// Looks at the backup in `folder`.
    fn looks(&self, folder: &Path) -> Value {
        self.looks.set(self.looks.get() + 1);
        loop {
            let answer = self.asks_look(self.looks.get(), folder);
            if word(&answer, "status") == "ready" {
                return answer;
            }
            std::thread::yield_now();
        }
    }

    /// The backup in `folder` is not whole: why.
    fn no_backup(&self, folder: &Path) -> String {
        let look = self.looks(folder);
        assert_eq!(at(&look, "whole"), &Value::Bool(false), "{}", look.canonical());
        assert!(!word(&look, "message").is_empty());
        word(&look, "why").to_owned()
    }

    fn asks_back(&self, folder: &Path, place: Option<&Path>) -> (i32, u64) {
        let mut request = vec![("folder".to_owned(), path(folder)), ("menu".to_owned(), menu())];
        request.extend(place.map(|place| ("session".to_owned(), path(place))));
        let (request, mut job) = (Value::Object(request.into_iter().collect()).canonical(), 99);
        let code = unsafe { m6h_backup_restore(self.host, request.as_ptr(), request.len(), &mut job) };
        (code, job)
    }

    /// Begins to bring the backup in `folder` back.
    fn begins_back(&self, folder: &Path, place: Option<&Path>) -> u64 {
        let (code, job) = self.asks_back(folder, place);
        self.ok(code);
        assert_ne!(job, 0);
        job
    }

    /// Pumps until the opening `job` stands or has ended; its live row.
    fn stands(&self) -> Option<Value> {
        loop {
            match self.jobs("opening").pop() {
                Some(job) if at(&job, "state") == &text("running") => self.pump(),
                job => return job,
            }
            std::thread::yield_now();
        }
    }

    /// Brings the backup in `folder` back: what the window is told of the new solve.
    fn brings_back(&self, folder: &Path, place: Option<&Path>) -> Value {
        let job = self.begins_back(folder, place);
        let waits = self.stands();
        assert!(waits.is_some(), "{}", self.ends(job).canonical());
        self.ok(self.takes(job));
        let answer = self.answer();
        assert_eq!(word(&self.ends(job), "outcome"), "committed");
        answer
    }

    /// The opening `job` cannot be taken over yet.
    fn busy(&self, job: u64) {
        assert_eq!(unsafe { m6h_lifecycle_take(self.host, job) }, M6H_E_SESSION);
        assert!(self.error().starts_with("KN7:busy.lane_full"), "{}", self.error());
    }

    /// `watch` sees each step of the openings.
    fn watches(&self, watch: impl Fn(OpeningStep) + Send + Sync + 'static) {
        unsafe { &mut *self.host }.watch_openings(Arc::new(watch));
    }

    /// Takes the opening `job` over, as the window does: a busy answer is asked again.
    fn takes(&self, job: u64) -> i32 {
        loop {
            let code = unsafe { m6h_lifecycle_take(self.host, job) };
            if code == M6H_OK || !self.error().starts_with("KN7:busy.lane_full") {
                return code;
            }
            std::thread::yield_now();
        }
    }

    /// The backup in `folder` does not come back: the words.
    fn stays_away(&self, folder: &Path, place: Option<&Path>) -> String {
        let (code, job) = self.asks_back(folder, place);
        if code != M6H_OK {
            assert_eq!(job, 0);
            return self.error();
        }
        assert_eq!(self.stands(), None, "a backup that does not come back stands");
        let receipt = self.ends(job);
        assert_eq!(word(&receipt, "outcome"), "refused", "{}", receipt.canonical());
        word(&receipt, "message").to_owned()
    }
}

/// Lets the thread of a copy go on after a step at which a test holds it.
struct Hold {
    folder: PathBuf,
    reached: Receiver<()>,
    go: Option<Sender<()>>,
}

impl Hold {
    /// Holds the first `act` in `folder` until [`Hold::release`] or the end of the test.
    fn at(folder: &Path, act: Act) -> Hold {
        let ((reach, reached), (go, went)) = (channel(), channel::<()>());
        let parts = Mutex::new(Some((reach, went)));
        let watch = move |now, _: &Path| {
            if now == act {
                if let Some((reach, went)) = parts.lock().unwrap().take() {
                    reach.send(()).unwrap();
                    let _ = went.recv();
                }
            }
            Ok(())
        };
        backup::watch(folder, Some(Arc::new(watch)));
        Hold { folder: folder.to_owned(), reached, go: Some(go) }
    }

    /// Pumps until the thread is there.
    fn reached(&self, run: &Run) {
        let end = Instant::now() + BOUND;
        while self.reached.try_recv().is_err() {
            assert!(Instant::now() < end, "nothing came to the step");
            run.pump();
            std::thread::yield_now();
        }
    }

    fn release(&mut self) {
        self.go = None;
    }
}

impl Drop for Hold {
    fn drop(&mut self) {
        backup::watch(&self.folder, None);
    }
}

/// While it lives, the `nth` time of `act` in `folder`, counted from 0, fails as `kind`.
struct Fault(PathBuf, Arc<AtomicUsize>);

impl Fault {
    fn at(folder: &Path, act: Act, nth: usize, kind: io::ErrorKind) -> Fault {
        let count = Arc::new(AtomicUsize::new(0));
        let theirs = Arc::clone(&count);
        let watch = move |now, _: &Path| {
            let fails = now == act && theirs.fetch_add(1, Ordering::SeqCst) == nth;
            if fails {
                Err(io::Error::from(kind))
            } else {
                Ok(())
            }
        };
        backup::watch(folder, Some(Arc::new(watch)));
        Fault(folder.to_owned(), count)
    }

    /// Whether it came to that time.
    fn met(&self, nth: usize) -> bool {
        self.1.load(Ordering::SeqCst) > nth
    }
}

impl Drop for Fault {
    fn drop(&mut self) {
        backup::watch(&self.0, None);
    }
}

fn made(answer: &Value) -> PathBuf {
    PathBuf::from(word(answer, "made/folder"))
}

/// Backs up, looks and brings back, and the solve that comes back opens as every other one: the same head and history, the
/// same open texts, beside the first solve, which stays open and keeps every byte.
#[test]
fn a_backup_holds_the_solve_and_comes_back_as_one_of_its_own() {
    for puzzle in ["jumble-off", "jumble-on"] {
        let ground = Ground::new();
        let (folder, solve, run) = (ground.folder("usb"), ground.solves.join("first"), Run::new());
        run.create(&solve, puzzle);
        run.turns(5);
        run.draft("// only here\n");
        run.prefers("dark");
        // The open texts are kept beside the solve when nobody has typed for two seconds, whatever else runs then.
        let since = std::time::Instant::now();
        while !solve.join("saves/recovery.json").exists() {
            assert!(since.elapsed().as_secs() < 60, "the open texts are not kept");
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        let (before, bytes) = (run.status(), all(&solve));
        let told = run.backs_up(&folder);
        assert_eq!(all(&solve), bytes, "the solve changed");
        assert_eq!(names(&folder), [FILE]);
        let size = fs::metadata(folder.join(FILE)).unwrap().len();
        assert_eq!(at(&told, "manifest/bytes"), &Value::Int(size as i64));
        assert_eq!(at(&told, "manifest/session"), at(&before, "session"));
        let step = at(&before, "mechanical/undo/order").clone();
        assert_eq!(at(&told, "manifest/step"), &step);

        let look = run.looks(&folder);
        assert_eq!((at(&look, "whole"), at(&look, "why")), (&Value::Bool(true), &Value::Null), "{}", look.canonical());
        assert_eq!(at(&look, "backup/session"), at(&before, "session"));
        assert_eq!((word(&look, "backup/puzzle"), at(&look, "backup/practice")), (puzzle, &Value::Bool(false)));
        assert_eq!((at(&look, "backup/step"), at(&look, "backup/turns")), (&step, at(&before, "mechanical/cursor")));
        assert_eq!(at(&look, "backup/bytes"), &Value::Int(size as i64));
        assert!(at(&look, "backup/written").as_i64().unwrap() > 0);
        assert_eq!(word(&look, "backup/last").len(), "2026-12-31T00:00:00Z".len());
        let of = json::object([("folder", at(&before, "folder").clone()), ("relation", text("same"))]);
        assert_eq!(at(&look, "solves"), &Value::Array(vec![of]));

        let back = run.brings_back(&folder, None);
        let place = made(&back);
        assert_eq!(place.parent().unwrap().canonicalize().unwrap(), ground.solves.canonicalize().unwrap());
        assert_eq!((at(&back, "made/session"), at(&back, "made/step")), (at(&before, "session"), &step));
        assert_eq!(at(&back, "folder"), at(&before, "folder"), "the open solve stays open");
        assert_eq!(all(&solve), bytes, "the solve changed");
        assert_eq!(names(&ground.solves).len(), 2);
        run.draft("// and later\n");
        run.turns(1);
        drop(run);

        let run = Run::new();
        let opened = run.resume(&place);
        for field in ["session", "mechanical", "workspace", "protection", "revision/digest", "revision/mode"] {
            assert_eq!(at(&opened, field), at(&before, field), "{field}");
        }
        assert_eq!(at(&opened, "inventory/preferences"), &text("dark"));
        run.ok(unsafe { m6h_documents(run.host) });
        let documents = run.answer();
        let texts = at(&documents, "documents").as_array().unwrap();
        assert_eq!(texts.len(), 1, "{}", documents.canonical());
        assert_eq!(at(&texts[0], "dirty"), &Value::Bool(true));
        run.turns(2);
        let moved = run.status();
        // Nothing of the solve that came back leads to the first one.
        assert_eq!(at(&moved, "mechanical/undo/order"), &Value::Int(step.as_i64().unwrap() + 2));
    }
}

/// Nobody takes a backup for more than it is: what lies beside a notebook's own file is not in it, and the result says so,
/// with the count and the folder. One that lacks nothing says nothing.
#[test]
fn a_backup_names_the_pictures_that_lie_beside_a_notebook() {
    let ground = Ground::new();
    let (usb, docs, run) = (ground.folder("usb"), ground.folder("docs"), Run::new());
    run.create(&ground.solves.join("first"), "jumble-off");
    run.turns(1);
    let told = run.backs_up(&usb);
    assert_eq!((at_all(&told, "manifest/pictures_left"), at_all(&told, "manifest/message")), (None, None));

    let bytes = b"a picture";
    fs::create_dir(docs.join("rings.files")).unwrap();
    fs::write(docs.join("rings.files/red.png"), bytes).unwrap();
    let (sha256, n) = (c600_digest::sha256_hex(bytes), bytes.len());
    let cell =
        format!(r#"{{"id":"a","kind":"picture","name":"red.png","sha256":"{sha256}","bytes":{n},"caption":""}}"#);
    let book = format!("{{\"format\":\"600-cell-notebook-1\",\"title\":\"\",\"cells\":[\n{cell}\n]}}\n");
    fs::write(docs.join("rings.6nb"), book).unwrap();
    let folder = docs.to_str().unwrap();
    run.ok(unsafe { m6h_open_folder(run.host, folder.as_ptr(), folder.len()) });
    let folder = word(&run.answer(), "folder").to_owned();
    run.runs("file.document.open", json::object([("file", text(&format!("{folder}/rings.6nb")))]), None);
    let told = run.backs_up(&usb);
    let left = format!(r#"[{{"folder":"{folder}/rings.files","notebook":"{folder}/rings.6nb","pictures":1}}]"#);
    assert_eq!(at(&told, "manifest/pictures_left").canonical(), left);
    let message = format!("The backup lacks 1 picture. Copy its folder {folder}/rings.files too.");
    assert_eq!(word(&told, "manifest/message"), message);
    assert!(!told.canonical().contains(docs.to_str().unwrap()), "a path of the disk in {}", told.canonical());
}

/// How a backup stands to the solves of the list, by the steps that only one of the two has, whatever a file's time says.
#[test]
fn a_look_tells_newer_from_older_and_apart_and_changes_nothing() {
    let ground = Ground::new();
    let (early, late) = (ground.folder("early"), ground.folder("late"));
    let (first, run) = (ground.solves.join("first"), Run::new());
    run.create(&first, "jumble-off");
    run.turns(2);
    run.backs_up(&early);
    run.turns(3);
    run.backs_up(&late);
    run.close();
    // A solve of the state before, which goes another way from there.
    let second = made(&run.brings_back(&early, Some(&ground.solves.join("second"))));
    let relations = |folder: &Path| -> BTreeMap<String, String> {
        let (before, look, after) = (all(folder), run.looks(folder), all(folder));
        assert_eq!((before, at(&look, "whole")), (after, &Value::Bool(true)));
        let solves = at(&look, "solves").as_array().unwrap().iter();
        solves
            .map(|solve| {
                let name = Path::new(word(solve, "folder")).file_name().unwrap().to_str().unwrap().to_owned();
                (name, word(solve, "relation").to_owned())
            })
            .collect()
    };
    let of = |first: &str, second: &str| {
        BTreeMap::from([("first", first), ("second", second)].map(|(a, b)| (a.into(), b.into())))
    };
    let bytes = all(&ground.solves);
    assert_eq!(relations(&late), of("same", "newer"));
    assert_eq!(relations(&early), of("older", "same"));
    assert_eq!(all(&ground.solves), bytes, "a look changed a solve");
    // An opening alone is no step.
    run.resume(&second);
    assert_eq!(relations(&early), of("older", "same"));
    run.turns(1);
    assert_eq!(relations(&early), of("older", "older"));
    assert_eq!(relations(&late), of("same", "apart"));
    run.close();
    // The journal of a solve that does not read says nothing.
    fs::write(first.join("journal"), &fs::read(first.join("journal")).unwrap()[..100]).unwrap();
    assert_eq!(relations(&late).get("second").map(String::as_str), Some("apart"));
}

/// Must never happen 1 and 5: a fault at any step of the copy leaves the solve and the folder as they were, an earlier backup
/// in it included, and says which of the usual reasons it was.
#[test]
fn a_fault_at_any_step_leaves_the_solve_and_the_folder_as_they_were() {
    use io::ErrorKind::{NotFound, Other, PermissionDenied, ReadOnlyFilesystem, StorageFull};
    let ground = Ground::new();
    let (folder, solve, run) = (ground.folder("usb"), ground.solves.join("first"), Run::new());
    run.create(&solve, "jumble-off");
    run.turns(2);
    let mut steps = 0;
    // First into an empty folder, then over the earlier backup of the same solve.
    for round in 0..2 {
        let (bytes, stood) = (all(&solve), all(&folder));
        for (act, kinds) in [
            (Act::Look, &[Other][..]),
            (Act::Create, &[PermissionDenied, ReadOnlyFilesystem, StorageFull]),
            (Act::Write, &[StorageFull, Other, NotFound]),
            (Act::Sync, &[StorageFull]),
            (Act::Read, &[Other]),
            (Act::Replace, &[PermissionDenied, Other]),
        ] {
            for kind in kinds {
                // The first time, the second and a late one: the file's first byte, its middle and its end.
                for nth in [0, 1, 7] {
                    let fault = Fault::at(&folder, act, nth, *kind);
                    let job = run.begins(&folder);
                    let receipt = run.ends(job);
                    let what = format!("{act:?} {nth} {kind:?} in round {round}");
                    if !fault.met(nth) {
                        // The copy was whole before it came to that time.
                        assert_eq!(word(&receipt, "status"), "completed", "{what}");
                        drop(fault);
                        fs::remove_file(folder.join(FILE)).unwrap();
                        if let Some(old) = stood.get(Path::new(FILE)) {
                            fs::write(folder.join(FILE), old.as_ref().unwrap()).unwrap();
                        }
                        continue;
                    }
                    steps += 1;
                    assert_eq!(word(&receipt, "status"), "failed", "{what}: {}", receipt.canonical());
                    let (code, words) = (word(&receipt, "code"), word(&receipt, "message"));
                    let expected = match kind {
                        _ if act == Act::Replace && round == 1 => {
                            assert!(words.contains("the earlier backup"), "{what}: {words}");
                            backup::NOT_WRITABLE
                        }
                        StorageFull => "KN4:resource_limit.disk_full",
                        PermissionDenied | ReadOnlyFilesystem => backup::NOT_WRITABLE,
                        NotFound => backup::FOLDER,
                        _ => backup::NOT_WRITTEN,
                    };
                    // The earlier backup is read first.
                    let earlier = act == Act::Read && round == 1 && code == backup::UNREADABLE;
                    assert!(code == expected || earlier, "{what}: {code}: {words}");
                    assert!(words.contains("no backup was written"), "{what}: {words}");
                    assert_eq!(all(&folder), stood, "{what} left something");
                    assert_eq!(all(&solve), bytes, "{what} changed the solve");
                }
            }
        }
        run.backs_up(&folder);
        run.turns(1);
    }
    assert!(steps > 20, "{steps} faults");
}

/// Must never happen 5: what the folder cannot promise is told, and never as a plain success. What nobody looked at after the
/// copy got its name is not told as read either.
#[test]
fn a_folder_that_confirms_nothing_is_told_as_far_as_it_was_looked_at() {
    let ground = Ground::new();
    let run = Run::new();
    run.create(&ground.solves.join("first"), "jumble-off");
    // The system's own numbers: a folder that has no such confirmation, and a drive that was pulled out.
    let none = if cfg!(windows) { 1 } else { 22 };
    for (name, error, code, says) in [
        ("share", none, backup::UNCONFIRMED, "reads back whole"),
        ("stick", 5, backup::UNCHECKED, "look at the backup"),
    ] {
        let folder = ground.folder(name);
        let (asked, read) = (Arc::new(AtomicUsize::new(0)), Arc::new(AtomicUsize::new(0)));
        let counts = (Arc::clone(&asked), Arc::clone(&read));
        let fails = Arc::new(move |act, _: &Path| match act {
            Act::Barrier => {
                counts.0.fetch_add(1, Ordering::SeqCst);
                Err(io::Error::from_raw_os_error(error))
            }
            Act::Read if counts.0.load(Ordering::SeqCst) > 0 => {
                counts.1.fetch_add(1, Ordering::SeqCst);
                Ok(())
            }
            _ => Ok(()),
        });
        backup::watch(&folder, Some(fails));
        let job = run.begins(&folder);
        let receipt = run.ends(job);
        backup::watch(&folder, None);
        assert_eq!(asked.load(Ordering::SeqCst), 1);
        assert_eq!(word(&receipt, "status"), "completed", "{}", receipt.canonical());
        let result = run.result(&receipt);
        assert_eq!(word(&result, "publication"), "uncertain");
        let words = word(&result, "problem/detail");
        let again = read.load(Ordering::SeqCst) > 0;
        assert_eq!(words.contains("reads back whole"), again, "{name} was read again: {again}, and told: {words}");
        assert!(words.contains(says), "{words}");
        assert_eq!(word(&result, "problem/code"), code, "{words}");
        assert_eq!(at(&run.looks(&folder), "whole"), &Value::Bool(true));
    }
}

/// Must never happen 1, 2 and 5: a stop at any step that comes before the file's name leaves what was there.
#[test]
fn a_stop_leaves_the_folder_as_it_was() {
    let ground = Ground::new();
    let (folder, solve, run) = (ground.folder("usb"), ground.solves.join("first"), Run::new());
    run.create(&solve, "jumble-off");
    run.turns(2);
    for round in 0..2 {
        let (bytes, stood) = (all(&solve), all(&folder));
        for act in [Act::Look, Act::Create, Act::Write, Act::Sync, Act::Read] {
            let mut hold = Hold::at(&folder, act);
            let job = run.begins(&folder);
            hold.reached(&run);
            assert_eq!(run.jobs("session").len(), 1);
            // Another copy waits for no turn: the solver is told.
            assert_eq!(run.refused(&folder).0, "KN7:busy.lane_full");
            assert!(run.stop(M6H_JOB_SESSION, job), "{act:?}");
            let receipt = run.ends(job);
            assert_eq!((word(&receipt, "outcome"), word(&receipt, "code")), ("cancelled", "KN7:cancelled.by_user"));
            // While its thread still holds the file, nothing in the folder reads as a new backup.
            assert_eq!(all(&folder).get(Path::new(FILE)), stood.get(Path::new(FILE)), "{act:?}");
            hold.release();
            let end = Instant::now() + BOUND;
            while names(&folder).len() != stood.len() {
                assert!(Instant::now() < end, "{act:?} left {:?} in round {round}", names(&folder));
                std::thread::yield_now();
            }
            // Let go before its file is made, the thread may still make it and take it away again: the next step's wait sees one that stays.
            assert_eq!(fs::read(folder.join(FILE)).ok().as_ref(), stood.get(Path::new(FILE)).and_then(Option::as_ref), "{act:?}");
            drop(hold);
            assert_eq!(all(&solve), bytes, "{act:?} changed the solve");
        }
        run.backs_up(&folder);
        run.turns(1);
    }
}

/// Must never happen 2: whatever a lost program or a lost drive leaves, it is no whole backup, and no solve comes of it.
#[test]
fn a_part_of_a_backup_never_reads_as_whole() {
    let ground = Ground::new();
    let (whole, part, run) = (ground.folder("whole"), ground.folder("part"), Run::new());
    run.create(&ground.solves.join("first"), "jumble-off");
    run.turns(3);
    run.draft("// only here\n");
    run.backs_up(&whole);
    run.close();
    let bytes = fs::read(whole.join(FILE)).unwrap();
    let solves = names(&ground.solves);
    assert_eq!(run.no_backup(&part), "missing");
    assert!(run.stays_away(&part, None).contains("m6h:backup.missing"));

    // A program that ended in the middle leaves its own file, whole or not, and never the backup's name.
    let temporary = part.join("c600-0123456789abcdef.tmp");
    for left in [&bytes[..], &bytes[..bytes.len() / 2], b""] {
        fs::write(&temporary, left).unwrap();
        assert_eq!(run.no_backup(&part), "unfinished");
        assert!(run.stays_away(&part, None).contains("m6h:backup.unfinished"));
    }
    fs::remove_file(&temporary).unwrap();
    // And so does a copy whose own file does not go away again.
    let drive = ground.folder("drive");
    run.resume(&ground.solves.join("first"));
    let lost = Arc::new(|act, _: &Path| match act {
        Act::Sync | Act::Remove => Err(io::Error::other("the drive is gone")),
        _ => Ok(()),
    });
    backup::watch(&drive, Some(lost));
    let (_, words) = run.fails(&drive);
    backup::watch(&drive, None);
    let [left] = &names(&drive)[..] else { panic!("{:?}", names(&drive)) };
    assert!(words.contains(left.as_str()), "{words}");
    assert_eq!(run.no_backup(&drive), "unfinished");
    run.close();

    // Every cut, and one wrong byte in each part of the file.
    let file = part.join(FILE);
    let cuts = [0, 1, 29, 43, 400, bytes.len() / 3, bytes.len() / 2, bytes.len() - 23, bytes.len() - 1];
    for cut in cuts {
        fs::write(&file, &bytes[..cut]).unwrap();
        assert_eq!(run.no_backup(&part), "damaged", "{cut} of {} bytes", bytes.len());
        assert!(run.stays_away(&part, None).contains("m6h:backup.damaged"), "{cut}");
    }
    for spot in (0..24).map(|n| 45 + n * (bytes.len() - 46) / 23) {
        let mut wrong = bytes.clone();
        wrong[spot] ^= 1;
        fs::write(&file, &wrong).unwrap();
        run.no_backup(&part);
        run.stays_away(&part, None);
    }
    let mut longer = bytes.clone();
    longer.push(0);
    fs::write(&file, &longer).unwrap();
    assert_eq!(run.no_backup(&part), "damaged");
    fs::write(&file, b"these are the notes of my holiday, and they are no backup of anything").unwrap();
    assert_eq!(run.no_backup(&part), "other");
    fs::remove_file(&file).unwrap();
    fs::create_dir(&file).unwrap();
    run.no_backup(&part);
    assert_eq!(names(&ground.solves), solves, "a part became a solve, or left something");
    assert_eq!(run.no_backup(&part.join("nowhere")), "folder");
}

/// Must never happen 3.
#[test]
fn a_backup_goes_over_no_other_solve_and_over_no_step_that_only_it_has() {
    let ground = Ground::new();
    let (folder, run) = (ground.folder("usb"), Run::new());
    let (first, other) = (ground.solves.join("first"), ground.solves.join("other"));
    let file = folder.join(FILE);
    let refuses = |code: &str| {
        let stood = all(&folder);
        let (said, words) = run.fails(&folder);
        assert_eq!(said, code, "{words}");
        assert_eq!(all(&folder), stood, "{code}");
    };
    // Whatever else has the name stays.
    run.create(&first, "jumble-off");
    run.turns(2);
    fs::write(&file, b"these are the notes of my holiday, and they are no backup of anything").unwrap();
    refuses(backup::OTHER_FILE);
    fs::write(&file, b"").unwrap();
    refuses(backup::UNREADABLE);
    fs::remove_file(&file).unwrap();

    // The same solve goes over its own earlier backup, and only then.
    run.backs_up(&folder);
    let early = fs::read(&file).unwrap();
    run.turns(2);
    assert_eq!(at(&run.backs_up(&folder), "manifest/replaced"), &Value::Bool(true));
    let late = fs::read(&file).unwrap();
    assert_ne!(early, late);
    run.close();
    run.create(&other, "jumble-off");
    run.turns(4);
    refuses(backup::OTHER_SOLVE);
    run.close();

    // The state before, brought back, is the same solve. Its backup has fewer steps, and later other ones.
    fs::write(&file, &early).unwrap();
    let second = made(&run.brings_back(&folder, None));
    fs::write(&file, &late).unwrap();
    run.resume(&second);
    refuses(backup::HOLDS_MORE);
    run.turns(3);
    refuses(backup::HOLDS_MORE);
    // What does not read may hold anything.
    fs::write(&file, &late[..late.len() - 1000]).unwrap();
    let cut = all(&folder);
    let said = run.fails(&folder);
    assert!([backup::UNREADABLE, backup::HOLDS_MORE].contains(&said.0.as_str()), "{said:?}");
    assert_eq!(all(&folder), cut);
    fs::write(&file, &early).unwrap();
    run.backs_up(&folder);
}

/// Must never happen 3: a text that only the earlier backup has is not replaced without a word, whatever the steps say. One
/// that was continued is no question, and a macro is a step.
#[test]
fn a_backup_goes_over_no_text_that_only_it_has_unless_the_solver_says_so() {
    let ground = Ground::new();
    let (folder, run) = (ground.folder("usb"), Run::new());
    let file = folder.join(FILE);
    run.create(&ground.solves.join("first"), "jumble-off");
    run.turns(2);
    run.draft("the first idea\nand the second one\n");
    run.backs_up(&folder);
    // The same texts with more in them, and one text more.
    run.drops_texts();
    run.draft("before\nthe first idea\nbetween\nand the second one\nafter\n");
    run.draft("another\n");
    assert_eq!(at(&run.backs_up(&folder), "manifest/replaced"), &Value::Bool(true));
    let stood = fs::read(&file).unwrap();
    // One of them is gone, first with the same steps, then with one more.
    run.drops_texts();
    run.draft("before\nthe first idea\nbetween\nand the second one, put better\nafter\n");
    run.draft("another\n");
    for turns in [0, 1] {
        run.turns(turns);
        let (code, words) = run.fails(&folder);
        assert_eq!(code, backup::HOLDS_TEXTS, "{words}");
        assert!(words.contains("untitled") && words.contains("no backup was written"), "{words}");
        assert_eq!((names(&folder), fs::read(&file).unwrap()), (vec![FILE.to_owned()], stood.clone()));
    }
    // The solver lets them go. That says nothing of steps.
    let over = |folder: &Path| {
        let request = json::object([("folder", path(folder)), ("replace", Value::Bool(true))]);
        let (answer, job) = run.asks_for(request);
        assert_ne!(job, 0, "{}", answer.canonical());
        run.ends(job)
    };
    let receipt = over(&folder);
    assert_eq!(word(&receipt, "status"), "completed", "{}", receipt.canonical());
    assert_eq!(at(&run.result(&receipt), "manifest/replaced"), &Value::Bool(true));
    let early = fs::read(&file).unwrap();
    let moves = json::object([("kind", text("word")), ("moves", Value::Array(vec![Value::Int(1), Value::Int(2)]))]);
    let saved = json::object([("recipe", Value::Array(vec![moves]))]);
    run.runs(
        "macro.save",
        json::object([("confirm", Value::Bool(true)), ("name", text("mine")), ("word", saved)]),
        None,
    );
    run.backs_up(&folder);
    let late = fs::read(&file).unwrap();
    run.close();
    fs::write(&file, &early).unwrap();
    let second = made(&run.brings_back(&folder, None));
    fs::write(&file, &late).unwrap();
    run.resume(&second);
    let receipt = over(&folder);
    assert_eq!(word(&receipt, "code"), backup::HOLDS_MORE, "{}", receipt.canonical());
    assert_eq!(fs::read(&file).unwrap(), late);
}

/// Must never happen 3: what gets the name while the copy is written is not looked at any more, so it stays.
#[test]
fn a_file_that_comes_while_the_copy_is_written_stays() {
    let ground = Ground::new();
    let (folder, run) = (ground.folder("usb"), Run::new());
    run.create(&ground.solves.join("first"), "jumble-off");
    run.turns(1);
    for round in 0..2 {
        let file = folder.join(FILE);
        let theirs: &[u8] = b"another program's";
        let comes = {
            let file = file.clone();
            Arc::new(move |act, _: &Path| if act == Act::Replace { fs::write(&file, theirs) } else { Ok(()) })
        };
        backup::watch(&folder, Some(comes));
        let (code, words) = run.fails(&folder);
        backup::watch(&folder, None);
        assert_eq!(code, backup::CHANGED, "{words}");
        assert_eq!((names(&folder), fs::read(&file).unwrap()), (vec![FILE.to_owned()], theirs.to_vec()), "{round}");
        // The second time there is a backup of this solve, which another file replaces meanwhile.
        fs::remove_file(&file).unwrap();
        run.backs_up(&folder);
    }
}

/// What another program may change of an earlier backup without another file having its name: a synchronising program marks
/// a file that it fetched, and that is still the backup which was looked at.
#[cfg(unix)]
#[test]
fn an_earlier_backup_whose_marks_change_meanwhile_gives_way() {
    use std::os::unix::fs::PermissionsExt;
    let ground = Ground::new();
    let (folder, run) = (ground.folder("usb"), Run::new());
    run.create(&ground.solves.join("first"), "jumble-off");
    run.turns(1);
    run.backs_up(&folder);
    run.turns(1);
    let file = folder.join(FILE);
    let marks = Arc::new(move |act, _: &Path| match act {
        Act::Replace => fs::set_permissions(&file, fs::Permissions::from_mode(0o600)),
        _ => Ok(()),
    });
    backup::watch(&folder, Some(marks));
    let told = run.backs_up(&folder);
    backup::watch(&folder, None);
    assert_eq!(at(&told, "manifest/replaced"), &Value::Bool(true));
}

/// The folder is moved away while the copy is written, as a drive is, and another one may come in its place: neither has a
/// backup after that, and the solver is told that it was the folder.
#[test]
fn a_folder_that_goes_while_the_copy_is_written_has_no_backup() {
    let ground = Ground::new();
    let (solve, run) = (ground.solves.join("first"), Run::new());
    run.create(&solve, "jumble-off");
    run.turns(1);
    let bytes = all(&solve);
    for (name, another, expected) in [("usb", false, backup::FOLDER), ("share", true, backup::CHANGED)] {
        let (folder, away) = (ground.folder(name), ground.backups.join(format!("{name}-away")));
        let mut hold = Hold::at(&folder, Act::Sync);
        let job = run.begins(&folder);
        hold.reached(&run);
        if cfg!(windows) {
            // The program holds the folder, so Windows moves it for nobody, and the copy gets done.
            assert!(fs::rename(&folder, &away).is_err());
            hold.release();
            let receipt = run.ends(job);
            assert_eq!(word(&receipt, "status"), "completed", "{}", receipt.canonical());
            assert_eq!(all(&solve), bytes);
            continue;
        }
        fs::rename(&folder, &away).unwrap();
        if another {
            fs::create_dir(&folder).unwrap();
            fs::write(folder.join("theirs"), b"theirs").unwrap();
        }
        hold.release();
        let receipt = run.ends(job);
        assert_eq!((word(&receipt, "status"), word(&receipt, "code")), ("failed", expected), "{}", receipt.canonical());
        assert!(word(&receipt, "message").contains("folder"), "{}", receipt.canonical());
        assert_eq!(run.no_backup(&away), "unfinished");
        if another {
            assert_eq!(names(&folder), ["theirs"]);
        }
        assert_eq!(all(&solve), bytes);
    }
}

/// Which folders take no backup. The job says it, as the window's thread looks at no folder.
#[test]
fn a_folder_that_can_not_hold_a_backup_is_told() {
    let ground = Ground::new();
    let (folder, solve, run) = (ground.folder("usb"), ground.solves.join("first"), Run::new());
    run.create(&solve, "jumble-off");
    let bytes = all(&solve);
    assert_eq!(run.fails(&folder.join("nowhere")).0, backup::FOLDER);
    fs::write(folder.join("file"), b"").unwrap();
    assert_eq!(run.fails(&folder.join("file")).0, backup::FOLDER);
    for inside in [solve.clone(), solve.join("objects")] {
        assert_eq!(run.fails(&inside).0, backup::FOLDER);
    }
    fs::create_dir(folder.join(FILE)).unwrap();
    assert_eq!(run.fails(&folder).0, backup::OTHER_FILE);
    assert_eq!(all(&solve), bytes);
    let relative = json::object([("folder", text("usb"))]).canonical();
    for request in [relative.as_str(), "{}", "[]", r#"{"folder":"/x","more":1}"#] {
        let mut job = 99;
        let code = unsafe { m6h_backup_start(run.host, request.as_ptr(), request.len(), &mut job) };
        assert_eq!((code, job), (M6H_E_INVALID_ARGUMENT, 0), "{request}");
    }
    // A name that no document's file could have.
    #[cfg(unix)]
    {
        let odd = ground.folder(r"C:\a b");
        assert_eq!(run.backs_up(&odd).get("file").and_then(Value::as_str), Some(r"C__a b/solve.c600backup"));
    }
    run.close();
    let request = json::object([("folder", path(&folder))]).canonical();
    let code = unsafe { m6h_backup_start(run.host, request.as_ptr(), request.len(), &mut 0) };
    assert_eq!(code, M6H_E_SESSION, "no solve is open");
}

/// Must never happen 4.
#[test]
fn a_way_back_replaces_and_closes_nothing() {
    let ground = Ground::new();
    let (folder, solve, run) = (ground.folder("usb"), ground.solves.join("first"), Run::new());
    run.create(&solve, "jumble-off");
    run.turns(3);
    run.backs_up(&folder);
    run.turns(1);
    let kept = ground.solves.join("kept");
    fs::create_dir(&kept).unwrap();
    fs::write(kept.join("mine"), b"mine").unwrap();
    let (open, stood) = (run.status(), all(&ground.solves));
    for place in [solve.clone(), kept.clone(), kept.join("mine"), solve.join("inner"), solve.join("objects/inner")] {
        run.stays_away(&folder, Some(&place));
        assert_eq!(all(&ground.solves), stood, "{}", place.display());
    }
    // Something gets the place while the solve is brought back, or while it waits to be taken over.
    let place = ground.solves.join("place");
    let mut hold = Hold::at(&folder, Act::Read);
    let job = run.begins_back(&folder, Some(&place));
    hold.reached(&run);
    assert!(!place.exists(), "a half-made solve has its place");
    hold.release();
    drop(hold);
    assert!(run.stands().is_some());
    assert!(!place.exists(), "nobody took it over");
    fs::create_dir(&place).unwrap();
    fs::write(place.join("theirs"), b"theirs").unwrap();
    assert_eq!(run.takes(job), M6H_E_SESSION);
    assert!(run.error().contains("place"), "{}", run.error());
    assert_eq!(word(&run.ends(job), "outcome"), "refused");
    assert_eq!(names(&place), ["theirs"]);
    fs::remove_dir_all(&place).unwrap();
    assert_eq!(all(&ground.solves), stood);
    // The open solve is the one that was open, and goes on.
    assert_eq!(at(&run.status(), "revision"), at(&open, "revision"));
    run.turns(1);
    // A way back while nothing is open closes nothing either, and one after the other gives two.
    run.close();
    let stood = all(&solve);
    let (one, two) = (made(&run.brings_back(&folder, None)), made(&run.brings_back(&folder, None)));
    assert_ne!(one, two);
    assert_eq!(all(&solve), stood);
}

/// Must never happen 4 and 5: a stop of the way back leaves no new folder, whether it runs or waits.
#[test]
fn a_stopped_way_back_leaves_nothing() {
    let ground = Ground::new();
    let (folder, run) = (ground.folder("usb"), Run::new());
    run.create(&ground.solves.join("first"), "jumble-off");
    run.turns(3);
    run.backs_up(&folder);
    let (solves, backups) = (all(&ground.solves), all(&folder));
    let mut hold = Hold::at(&folder, Act::Read);
    let job = run.begins_back(&folder, None);
    hold.reached(&run);
    assert!(run.stop(M6H_JOB_OPENING, job));
    // The reading is still held: the stop does not wait for it.
    let receipt = run.ends(job);
    assert_eq!((word(&receipt, "outcome"), word(&receipt, "code")), ("cancelled", "KN7:cancelled.by_user"));
    assert_eq!(all(&ground.solves), solves);
    hold.release();
    drop(hold);
    let job = run.begins_back(&folder, None);
    assert_eq!(run.stands().map(|row| word(&row, "row").to_owned()).as_deref(), Some("file.session.restore"));
    assert!(run.stop(M6H_JOB_OPENING, job));
    assert_eq!(word(&run.ends(job), "outcome"), "cancelled");
    assert_eq!((all(&ground.solves), all(&folder)), (solves, backups));
}

/// Must never happen 5: a disk that is full from any write of the way back on is named as that, and leaves nothing. Only when
/// the solve has its place already does it stand, and then the words say so.
#[test]
fn a_full_disk_is_named_by_a_way_back() {
    use c600_session::fresh::{watch, Step};
    let ground = Ground::new();
    let (folder, run) = (ground.folder("usb"), Run::new());
    run.create(&ground.solves.join("first"), "jumble-off");
    run.turns(3);
    run.backs_up(&folder);
    let solves = all(&ground.solves);
    for from in 1.. {
        // The steps that the workers take, whichever thread has them.
        let tried = Arc::new(AtomicUsize::new(0));
        let counted = tried.clone();
        run.watches(move |at| match at {
            OpeningStep::Reading | OpeningStep::Standing => {
                let tried = counted.clone();
                watch(Some(Box::new(move |step, _| match step {
                    Step::Undo | Step::Retry | Step::Check | Step::Open => Ok(()),
                    _ if tried.fetch_add(1, Ordering::SeqCst) + 1 >= from => Err(io::ErrorKind::StorageFull.into()),
                    _ => Ok(()),
                })));
            }
            OpeningStep::Done => watch(None),
            _ => {}
        });
        let place = ground.solves.join("back");
        let job = run.begins_back(&folder, Some(&place));
        let taken = run.stands().is_some() && run.takes(job) == M6H_OK;
        let receipt = run.ends(job);
        if taken {
            assert!(tried.load(Ordering::SeqCst) < from && from > 5, "write {from} was not told");
            break;
        }
        let why = word(&receipt, "message");
        let Some(why) = why.strip_prefix("KN4:resource_limit.disk_full: ") else { panic!("write {from}: {why}") };
        assert!(!why.contains("KN4:") && !why.is_empty(), "write {from}: {why}");
        if place.exists() {
            assert!(why.contains("back"), "write {from}: {why}");
            fs::remove_dir_all(&place).unwrap();
        }
        assert!(all(&ground.solves) == solves, "write {from}: something stays: {why}");
    }
}

/// Must never happen 4 and 5: a stop that comes while the solve gets its place is in time and leaves nothing, or too late and
/// says so. Then the solve is there, and its opening ends also when nobody asks for it any more.
#[test]
fn a_stop_while_the_solve_gets_its_place_is_in_time_or_too_late() {
    let ground = Ground::new();
    let (folder, run) = (ground.folder("usb"), Run::new());
    run.create(&ground.solves.join("first"), "jumble-off");
    run.turns(2);
    run.backs_up(&folder);
    let (stood, place) = (all(&ground.solves), ground.solves.join("second"));
    for (step, late) in [(OpeningStep::Standing, false), (OpeningStep::Done, true)] {
        let job = run.begins_back(&folder, Some(&place));
        assert!(run.stands().is_some());
        let ((reach, reached), (go, went)) = (channel(), channel::<()>());
        let parts = Mutex::new(Some((reach, went)));
        let watch = move |now: OpeningStep| {
            if now == step {
                if let Some((reach, went)) = parts.lock().unwrap().take() {
                    reach.send(()).unwrap();
                    let _ = went.recv();
                }
            }
        };
        run.watches(watch);
        run.busy(job);
        reached.recv_timeout(BOUND).unwrap();
        run.busy(job);
        assert_eq!(run.stop(M6H_JOB_OPENING, job), !late);
        drop(go);
        let receipt = run.ends(job);
        assert_eq!(word(&receipt, "outcome"), if late { "committed" } else { "cancelled" }, "{}", receipt.canonical());
        assert_eq!(place.exists(), late);
        let code = unsafe { m6h_lifecycle_take(run.host, job) };
        if late {
            run.ok(code);
            assert_eq!(made(&run.answer()), place);
        } else {
            assert_eq!(code, M6H_E_SESSION);
            assert!(run.error().starts_with("KN7:cancelled.by_user"), "{}", run.error());
            assert_eq!(all(&ground.solves), stood);
        }
    }
    // The end of the session comes in time or too late as well, and what it says is what is there.
    run.watches(|_| ());
    let place = ground.solves.join("third");
    let job = run.begins_back(&folder, Some(&place));
    assert!(run.stands().is_some());
    run.busy(job);
    run.close();
    assert_eq!(word(&run.ends(job), "outcome") == "committed", place.exists());
}

/// Must never happen 6: the drive answers nothing any more, and the program ends all the same.
#[test]
fn the_end_of_the_program_waits_for_no_copy() {
    let ground = Ground::new();
    let folder = ground.folder("usb");
    let ends = |run: Run, what: &str| {
        let since = Instant::now();
        drop(run);
        assert!(since.elapsed() < BOUND, "the program waited {:?} for {what}", since.elapsed());
    };
    let run = Run::new();
    let solve = ground.solves.join("first");
    run.create(&solve, "jumble-off");
    run.turns(1);
    run.backs_up(&folder);
    let stood = all(&folder);
    run.turns(1);
    let hold = Hold::at(&folder, Act::Write);
    run.begins(&folder);
    hold.reached(&run);
    ends(run, "a copy");
    assert_eq!(all(&folder).get(Path::new(FILE)), stood.get(Path::new(FILE)));
    drop(hold);

    // The solve is free again, and its next copy is as good as any.
    let run = Run::new();
    run.resume(&solve);
    let hold = Hold::at(&folder, Act::Read);
    run.begins_back(&folder, None);
    hold.reached(&run);
    ends(run, "a way back");
    drop(hold);
    assert_eq!(names(&ground.solves), ["first"], "a way back that was cut off stays");

    let run = Run::new();
    let hold = Hold::at(&folder, Act::Read);
    assert_eq!(word(&run.asks_look(1, &folder), "status"), "pending");
    hold.reached(&run);
    // A window that looks elsewhere waits for the first look no more than its end does.
    let empty = ground.folder("empty");
    run.looks.set(1);
    assert_eq!(run.no_backup(&empty), "missing");
    ends(run, "a look");
}

/// Must never happen 8: whatever a drive makes wait, it is not the thread of the window that waits for it. Each step is told
/// with the thread that takes it.
#[test]
fn the_window_s_own_thread_takes_no_step_in_a_folder() {
    let ground = Ground::new();
    let (folder, run) = (ground.folder("usb"), Run::new());
    run.create(&ground.solves.join("first"), "jumble-off");
    run.turns(2);
    let told: Arc<Mutex<Vec<(String, ThreadId)>>> = Arc::default();
    let tells = |place: &'static str| {
        let told = Arc::clone(&told);
        move |step: String| told.lock().unwrap().push((format!("{place}: {step}"), current().id()))
    };
    // An earlier backup is there too, as that is read before it gives way.
    run.backs_up(&folder);
    run.turns(1);
    for (place, at) in [("the backup", &folder), ("the solves", &ground.solves)] {
        let tells = tells(place);
        let watch = move |act: Act, _: &Path| {
            tells(format!("{act:?}"));
            Ok(())
        };
        backup::watch(at, Some(Arc::new(watch)));
    }
    let tells = tells("the way back");
    let watch = move |step: OpeningStep| {
        if step != OpeningStep::Stopping {
            tells(format!("{step:?}"));
        }
    };
    run.watches(watch);
    run.backs_up(&folder);
    let place = ground.solves.join("second");
    assert_eq!(made(&run.brings_back(&folder, Some(&place))), place);
    backup::watch(&folder, None);
    backup::watch(&ground.solves, None);
    let told = std::mem::take(&mut *told.lock().unwrap());
    let steps = |here: bool| -> Vec<&str> {
        let of = told.iter().filter(|(_, thread)| (*thread == current().id()) == here);
        of.map(|(step, _)| step.as_str()).collect()
    };
    assert_eq!(steps(true), [""; 0], "the window waited for these");
    for step in ["the backup: Folder", "the backup: Replace", "the solves: Folder", "the way back: Standing"] {
        assert!(steps(false).contains(&step), "{step} was not taken");
    }
}

/// Must never happen 2 and 6: a close does not wait for a copy. It stops it, says so, and nothing of it stays.
#[test]
fn a_close_waits_for_no_copy_and_stops_it() {
    let ground = Ground::new();
    let (folder, solve, run) = (ground.folder("usb"), ground.solves.join("first"), Run::new());
    run.create(&solve, "jumble-off");
    run.turns(1);
    let mut hold = Hold::at(&folder, Act::Write);
    let job = run.begins(&folder);
    hold.reached(&run);
    run.close();
    let receipt = run.ends(job);
    assert_eq!(word(&receipt, "outcome"), "cancelled", "{}", receipt.canonical());
    assert!(!folder.join(FILE).exists());
    // The drive still has the copy's thread, and with it the solve's journal and lock: until it answers, the solve does not
    // open again, and says so.
    let request = json::object([("session", path(&solve)), ("menu", menu())]);
    let request = json::object([("row", text("session.resume")), ("args", request)]).canonical();
    let resumes = || unsafe { m6h_lifecycle(run.host, request.as_ptr(), request.len()) };
    assert_eq!(resumes(), M6H_E_SESSION);
    assert!(run.error().starts_with("KN4:busy.session_locked"), "{}", run.error());
    hold.release();
    let end = Instant::now() + BOUND;
    while resumes() != M6H_OK {
        assert!(Instant::now() < end, "{}", run.error());
        std::thread::yield_now();
    }
    assert_eq!(names(&folder), [""; 0]);
    assert_eq!(at(&run.status(), "mechanical/cursor"), &Value::Int(2), "the start and one turn");
}

/// Must never happen 7.
#[cfg(unix)]
#[test]
fn a_link_in_a_backup_folder_leads_nowhere() {
    use std::os::unix::fs::symlink;
    let ground = Ground::new();
    let (folder, elsewhere, run) = (ground.folder("usb"), ground.folder("elsewhere"), Run::new());
    run.create(&ground.solves.join("first"), "jumble-off");
    run.turns(1);
    run.backs_up(&elsewhere);
    let (real, file) = (elsewhere.join(FILE), folder.join(FILE));
    let stood = all(&elsewhere);
    // A link to a whole backup, one to nothing, and a second name of the file.
    symlink(&real, &file).unwrap();
    let links = |what: &str| {
        let before = all(&folder);
        assert_eq!(run.no_backup(&folder), "link", "{what}");
        assert!(run.stays_away(&folder, None).contains("m6h:backup.link"), "{what}");
        let (code, words) = run.fails(&folder);
        assert_eq!(code, backup::LINK, "{what}");
        // What a link leads to may be the solver's only copy: they are sent to another folder, and told to remove nothing.
        assert!(words.contains("choose another folder") && !words.contains("remove"), "{what}: {words}");
        assert_eq!(all(&folder), before, "{what}");
        fs::remove_file(&file).unwrap();
    };
    links("a link");
    symlink(elsewhere.join("nothing"), &file).unwrap();
    links("a link to nothing");
    fs::hard_link(&real, &file).unwrap();
    links("a second name");
    assert_eq!(all(&elsewhere), stood);
    // The solver's own folder may lie behind a link: that is where they sent the backup.
    let shortcut = ground.backups.join("shortcut");
    symlink(&folder, &shortcut).unwrap();
    run.backs_up(&shortcut);
    assert_eq!(names(&folder), [FILE]);
    assert_eq!(at(&run.looks(&shortcut), "whole"), &Value::Bool(true));
}

/// A backup is one of the moment at which it was asked for, whatever is turned meanwhile, and its progress only grows.
#[test]
fn a_backup_is_of_the_moment_and_the_solver_goes_on() {
    let ground = Ground::new();
    let (folder, solve, run) = (ground.folder("usb"), ground.solves.join("first"), Run::new());
    run.create(&solve, "jumble-off");
    run.turns(2);
    let asked = at(&run.status(), "mechanical/undo/order").clone();
    let mut hold = Hold::at(&folder, Act::Sync);
    let job = run.begins(&folder);
    hold.reached(&run);
    let progress = |run: &Run| {
        let jobs = run.jobs("session");
        assert_eq!(word(&jobs[0], "row"), "file.session.backup");
        let part = |key: &str| at(&jobs[0], &format!("progress/{key}")).as_i64().unwrap();
        (part("done"), part("total"))
    };
    let (done, total) = progress(&run);
    assert!(0 < done && done < total, "{done} of {total}");
    run.turns(3);
    hold.release();
    drop(hold);
    let receipt = run.ends(job);
    assert_eq!(word(&receipt, "status"), "completed");
    let result = run.result(&receipt);
    assert_eq!((at(&result, "manifest/step"), at(&result, "basis/order")), (&asked, &asked));
    let look = run.looks(&folder);
    assert_eq!(at(&look, "backup/step"), &asked);
    assert_eq!(word(&at(&look, "solves").as_array().unwrap()[0], "relation"), "older");
}

/// The solver turns before the copy has begun: the moment is the one of the request all the same.
#[test]
fn a_turn_before_the_copy_begins_neither_enters_nor_stops_it() {
    let ground = Ground::new();
    let (folder, run) = (ground.folder("usb"), Run::new());
    run.create(&ground.solves.join("first"), "jumble-off");
    run.turns(2);
    run.draft("before");
    let texts = || -> Vec<Value> { run.documents().iter().map(|text| at(text, "sha256").clone()).collect() };
    let (asked, before) = (at(&run.status(), "mechanical/undo/order").clone(), texts());
    let mut hold = Hold::at(&folder, Act::Folder);
    let job = run.begins(&folder);
    hold.reached(&run);
    run.turns(3);
    run.draft("after");
    hold.release();
    drop(hold);
    let receipt = run.ends(job);
    assert_eq!(word(&receipt, "status"), "completed", "{}", receipt.canonical());
    assert_eq!(at(&run.result(&receipt), "manifest/step"), &asked);
    let back = made(&run.brings_back(&folder, None));
    run.drops_texts();
    run.resume(&back);
    assert_eq!(at(&run.status(), "mechanical/undo/order"), &asked);
    assert_eq!(texts(), before);
}

/// A practice copy has a backup as every solve, which says what it is; a measured run has none.
#[test]
fn a_practice_copy_can_be_backed_up_and_a_measured_run_can_not() {
    let ground = Ground::new();
    let (folder, run) = (ground.folder("usb"), Run::new());
    run.create(&ground.solves.join("first"), "jumble-off");
    run.turns(2);
    run.saves_macro("m", &[3, 4]);
    let place = ground.solves.join("first-practice-1");
    let args = json::object([("session", path(&place)), ("confirm", Value::Bool(true))]);
    let copied = run.row("session.practice", args);
    let came = json::object([("count", Value::Int(1)), ("kind", text("macro"))]);
    assert_eq!(at(&copied, "things/came"), &Value::Array(vec![came]));
    run.turns(1);
    run.backs_up(&folder);
    let look = run.looks(&folder);
    assert_eq!((at(&look, "whole"), at(&look, "backup/practice")), (&Value::Bool(true), &Value::Bool(true)));
    let back = made(&run.brings_back(&folder, None));
    drop(run);
    let run = Run::new();
    assert_eq!(at(&run.resume(&back), "copy"), &Value::Bool(true));
    run.saves_macro("m", &[5]);
    assert_eq!(run.macro_version("m"), 2, "the macro came back with its version");
    drop(run);

    let (measured, menu, run) = (ground.folder("measured"), menu(), Run::new());
    let (measured, menu) = (measured.to_str().unwrap(), menu.as_str().unwrap());
    run.ok(unsafe {
        let ((at, len), (menu, menu_len)) = ((measured.as_ptr(), measured.len()), (menu.as_ptr(), menu.len()));
        m6h_open_session(run.host, M6H_PUZZLE_JUMBLE_OFF, at, len, menu, menu_len, ptr::null(), 0, ptr::null_mut())
    });
    assert_eq!(run.refused(&folder).0, "LG3:capability.not_granted");
    run.stays_away(&folder, None);
}

/// A solve that was made with other twists than the program has is whole, and told, and does not come back as if it had these.
#[test]
fn a_backup_with_other_twists_is_told() {
    let ground = Ground::new();
    let (folder, run) = (ground.folder("usb"), Run::new());
    let args = [
        ("session", path(&ground.solves.join("other"))),
        ("menu", path(&repo().join("research/jumbling/fixtures/wj-I_b.json"))),
        ("puzzle", text("jumble-off")),
        ("confirm", Value::Bool(true)),
    ];
    run.row("session.new", json::object(args));
    run.turns(2);
    run.backs_up(&folder);
    assert_eq!(at(&run.looks(&folder), "why"), &Value::Null);
    run.close();
    run.create(&ground.solves.join("first"), "jumble-off");
    let look = run.looks(&folder);
    assert_eq!((at(&look, "whole"), word(&look, "why")), (&Value::Bool(true), "menu"), "{}", look.canonical());
    assert_eq!(at(&look, "backup/turns"), &Value::Int(3));
    let solves = names(&ground.solves);
    assert!(run.stays_away(&folder, None).contains("m6h:backup.menu"));
    assert_eq!(names(&ground.solves), solves);
}

/// The journal of a backup is the solve's own, step by step.
#[test]
fn a_solve_that_came_back_has_the_steps_of_the_first() {
    let ground = Ground::new();
    let (folder, solve, run) = (ground.folder("usb"), ground.solves.join("first"), Run::new());
    run.create(&solve, "jumble-off");
    run.turns(4);
    run.backs_up(&folder);
    let place = made(&run.brings_back(&folder, None));
    let steps = |solve: &Path| scan(&fs::read(solve.join("journal")).unwrap()).payloads;
    assert_eq!(steps(&place), steps(&solve));
}
