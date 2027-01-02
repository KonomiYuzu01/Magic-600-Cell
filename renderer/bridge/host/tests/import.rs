//! K2: the host's half of "Import from 0.4" over the C interface and the fake core. The numbers N1 to N9 are those of
//! `docs/progress/1.0/k2-import-host.md`, "What must never happen". The 0.4 solves are the fixtures of c600-migrate.
//!
//! The user's folder of solves and the temporary folder are this test's own for the whole process. A directory watch of the
//! test stands in for the one of Windows, so this is evidence of the host's logic and not of that watch.

#[path = "../../tests/common/mod.rs"]
mod common;

use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};
use std::ptr;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant};

use c600_command::code::{BY_USER, CONFIRMATION_REQUIRED, LANE_FULL};
use c600_digest::sha256_hex;
use c600_kernel::json::{self, Value};
use c600_platform::legacy::{entry_metadata, DirectoryWatch, EntryMetadata, WatchReport};
use c600_render::FakeCore;
use c600_session::{code::DISK_FULL, fresh};
use c600_shell_host::lifecycle::import::{
    m6h_import_look, m6h_import_start, m6h_import_state, ImportStep, ImportWatch,
};
use c600_shell_host::lifecycle::m6h_lifecycle;
use c600_shell_host::results::{m6h_job_cancel, m6h_jobs, m6h_receipts, M6H_JOB_IMPORT};
use c600_shell_host::solves::m6h_solve_list;
use c600_shell_host::*;
use common::{functions, support::SIZE, Shim};

macro_rules! legacy {
    ($name:literal) => {
        include_bytes!(concat!("../../../../rust/c600-migrate/fixtures/legacy/", $name, ".bin"))
    };
}

const FORMAT: &str = "PS1:input.persistence_format";
const LOCKED: &str = "PS3:busy.legacy_session_locked";
const UNVERIFIED: &str = "PS3:input.source_preservation_unverified";
const REPLAY: &str = "PS3:input.checkpoint_replay";
const TOO_LARGE: &str = "PS1:resource_limit.persistence_size";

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
fn word<'a>(v: &'a Value, keys: &str) -> Option<&'a str> {
    at(v, keys).as_str()
}
fn list<'a>(v: &'a Value, keys: &str) -> &'a [Value] {
    at(v, keys).as_array().unwrap()
}
fn read(call: impl Fn(*mut u8, u32, &mut u32) -> i32) -> String {
    let mut size = 0;
    assert_eq!(call(ptr::null_mut(), 0, &mut size), M6H_E_INVALID_ARGUMENT);
    let mut bytes = vec![0; size as usize];
    assert_eq!(call(bytes.as_mut_ptr(), size, &mut size), M6H_OK);
    bytes.pop();
    String::from_utf8(bytes).unwrap()
}

/// What the frozen reference expects of the fixture `name`, with its raw copy.
fn expected(name: &str) -> Value {
    static ALL: OnceLock<Value> = OnceLock::new();
    let bytes = include_bytes!("../../../../rust/c600-migrate/fixtures/legacy/expected.json");
    at(ALL.get_or_init(|| json::parse(bytes).unwrap()), &format!("{name}/true")).clone()
}

/// Everything that a folder is: each name in it with its bytes, times and identity.
fn everything(folder: &Path) -> BTreeMap<PathBuf, (EntryMetadata, Option<String>)> {
    let (mut all, mut open) = (BTreeMap::new(), vec![folder.to_owned()]);
    while let Some(at) = open.pop() {
        let metadata = entry_metadata(&at).unwrap();
        if metadata.directory {
            open.extend(fs::read_dir(&at).unwrap().map(|entry| entry.unwrap().path()));
        }
        // Windows refuses the bytes of a lock that is held.
        let digest = metadata.regular.then(|| fs::read(&at).ok()).flatten().map(|bytes| sha256_hex(&bytes));
        all.insert(at, (metadata, digest));
    }
    all
}

struct Quiet;
impl DirectoryWatch for Quiet {
    fn arm(&mut self, _: &Path) -> io::Result<()> {
        Ok(())
    }
    fn stop_and_drain(&mut self) -> WatchReport {
        WatchReport { armed: true, ..WatchReport::default() }
    }
}

fn quiet() -> Option<Box<dyn DirectoryWatch>> {
    Some(Box::new(Quiet))
}

/// The process's own user folder, with `solves`, `temp` and `work`; one test has it at a time.
struct Home {
    solves: PathBuf,
    temp: PathBuf,
    work: PathBuf,
    _one: MutexGuard<'static, ()>,
}

impl Home {
    fn new() -> Home {
        static ONE: Mutex<()> = Mutex::new(());
        static HOME: OnceLock<PathBuf> = OnceLock::new();
        let one = ONE.lock().unwrap_or_else(|held| held.into_inner());
        let home = HOME.get_or_init(|| {
            let home = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("import-{}", std::process::id()));
            for name in ["LOCALAPPDATA", "XDG_DATA_HOME"] {
                std::env::set_var(name, &home);
            }
            for name in ["TMPDIR", "TMP", "TEMP"] {
                std::env::set_var(name, home.join("temp"));
            }
            home
        });
        if home.exists() {
            fs::remove_dir_all(home).unwrap();
        }
        let (temp, work, solves) = (home.join("temp"), home.join("work"), c600_session::sessions_root().unwrap());
        assert!(solves.starts_with(home) && std::env::temp_dir().starts_with(home));
        fs::create_dir_all(&temp).unwrap();
        fs::create_dir_all(&work).unwrap();
        Home { solves, temp, work, _one: one }
    }

    /// A 0.4 session folder with this database.
    fn legacy(&self, name: &str, database: &[u8]) -> PathBuf {
        let folder = self.work.join(name);
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join("session.sqlite3"), database).unwrap();
        fs::write(folder.join("engine.lock"), b"0").unwrap();
        fs::write(folder.join("engine.log"), b"nothing that an import needs\n").unwrap();
        folder
    }

    /// Nothing is left of an import: neither in the temporary folder nor beside a solve.
    fn clean(&self) {
        let names = |folder: &Path| -> Vec<String> {
            fs::read_dir(folder).map_or(vec![], |all| {
                all.map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned()).collect()
            })
        };
        assert_eq!(names(&self.temp), [""; 0]);
        for folder in [&self.solves, &self.work] {
            assert!(names(folder).iter().all(|name| !name.ends_with(".new")), "{:?}", names(folder));
        }
    }

    /// The solves in the user's folder.
    fn made(&self) -> Vec<PathBuf> {
        fs::read_dir(&self.solves).map_or(vec![], |all| all.map(|entry| entry.unwrap().path()).collect())
    }
}

impl Drop for Home {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(self.work.parent().unwrap());
    }
}

/// One window of the program.
struct Desk(*mut ShellHost, *mut Shim);

impl Drop for Desk {
    fn drop(&mut self) {
        unsafe {
            m6h_destroy(self.0);
            drop(Box::from_raw(self.1));
        }
    }
}

impl Desk {
    /// A window whose imports have the watch of the test.
    fn new() -> Desk {
        let desk = Desk::plain();
        desk.watch(|_| ());
        desk
    }

    fn plain() -> Desk {
        let shim = Box::into_raw(Box::new(Shim { fake: FakeCore::on_surface(SIZE), pad: 0 }));
        let assets = repo().join("assets");
        let assets = assets.to_str().unwrap();
        let mut host = ptr::null_mut();
        let made = unsafe { m6h_create(&functions(), shim.cast(), assets.as_ptr(), assets.len(), &mut host) };
        assert_eq!(made, M6H_OK);
        let desk = Desk(host, shim);
        let camera = [0., 1., 0., 0., -1., 0., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1.];
        desk.ok(unsafe { m6h_set_viewport(host, SIZE.0, SIZE.1) });
        desk.ok(unsafe { m6h_set_camera(host, camera.as_ptr()) });
        desk
    }

    fn watch(&self, at: impl Fn(ImportStep) + Send + Sync + 'static) {
        // SAFETY: a live handle between two calls.
        unsafe { &mut *self.0 }.watch_imports(ImportWatch { at: Arc::new(at), directory: quiet });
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
    fn pump(&self) {
        self.ok(unsafe { m6h_pump(self.0) });
    }
    fn state(&self) -> Value {
        self.ok(unsafe { m6h_import_state(self.0) });
        self.answer()
    }

    /// Asks for a look at `source`, and gives it once it stands.
    fn look(&self, source: &Path) -> Value {
        let request = json::object([("source", path(source))]).canonical();
        self.ok(unsafe { m6h_import_look(self.0, request.as_ptr(), request.len()) });
        let began = Instant::now();
        loop {
            self.pump();
            let look = at(&self.state(), "look").clone();
            assert_eq!(at(&look, "source"), &path(source));
            if word(&look, "state") == Some("ready") {
                return look;
            }
            assert_eq!(word(&look, "state"), Some("running"));
            assert!(began.elapsed() < Duration::from_secs(120), "the look does not come");
            std::thread::sleep(Duration::from_millis(1));
        }
    }
    /// The one solve of a look at `source`.
    fn one(&self, source: &Path) -> Value {
        let look = self.look(source);
        assert_eq!((word(&look, "kind"), list(&look, "solves").len()), (Some("solve"), 1), "{}", look.canonical());
        list(&look, "solves")[0].clone()
    }

    fn start(&self, args: Value) -> Result<u64, String> {
        let (bytes, mut job) = (args.canonical(), 99);
        match unsafe { m6h_import_start(self.0, bytes.as_ptr(), bytes.len(), &mut job) } {
            M6H_OK => Ok(job),
            _ => {
                assert_eq!(job, 0);
                Err(self.error())
            }
        }
    }
    fn starts(&self, source: &Path, target: &Path) -> u64 {
        self.start(ask(source, target)).unwrap()
    }
    fn receipts(&self, job: u64) -> Vec<Value> {
        self.ok(unsafe { m6h_receipts(self.0, 0, ptr::null_mut()) });
        let all = self.answer();
        let mine = |receipt: &&Value| at(receipt, "job") == &Value::Int(job as i64);
        list(&all, "receipts").iter().filter(mine).cloned().collect()
    }
    fn job(&self) -> Option<Value> {
        self.ok(unsafe { m6h_jobs(self.0) });
        let jobs = self.answer();
        let mut rows = list(&jobs, "jobs").iter().filter(|job| word(job, "owner") == Some("import"));
        let row = rows.next().cloned();
        assert!(rows.next().is_none(), "one import runs at a time");
        row
    }
    /// Pumps until the import `job` has its receipt, which is the only one, and says what [`Desk::state`] says.
    fn ends(&self, job: u64) -> Value {
        let began = Instant::now();
        while self.receipts(job).is_empty() {
            assert!(began.elapsed() < Duration::from_secs(120), "the import does not end");
            self.pump();
            std::thread::sleep(Duration::from_millis(1));
        }
        for _ in 0..3 {
            self.pump();
        }
        let receipts = self.receipts(job);
        assert_eq!(receipts.len(), 1, "{receipts:?}");
        let (receipt, state) = (receipts[0].clone(), at(&self.state(), "import").clone());
        assert_eq!((word(&receipt, "source"), at(&receipt, "row")), (Some("job"), &Value::Null));
        assert_eq!(at(&state, "job"), at(&receipt, "job"));
        assert_eq!(at(&state, "code"), at(&receipt, "code"));
        let outcome = match word(&state, "state").unwrap() {
            "made" => "no_effect",
            other => other,
        };
        assert_eq!(word(&receipt, "outcome"), Some(outcome));
        assert_eq!(self.job(), None);
        receipt
    }
    /// Whether the call says that it ended the import, and its code.
    fn stop(&self, job: u64) -> (bool, Option<String>) {
        let mut cancelled = 9;
        self.ok(unsafe { m6h_job_cancel(self.0, M6H_JOB_IMPORT, job, &mut cancelled) });
        let answer = self.answer();
        assert_eq!(at(&answer, "cancelled"), &Value::Bool(cancelled == 1));
        (cancelled == 1, word(&answer, "code").map(str::to_owned))
    }

    fn row(&self, row: &str, args: Value) -> Result<Value, String> {
        let request = json::object([("row", text(row)), ("args", args)]).canonical();
        match unsafe { m6h_lifecycle(self.0, request.as_ptr(), request.len()) } {
            M6H_OK => Ok(self.answer()),
            _ => Err(self.error()),
        }
    }
    fn create(&self, folder: &Path) -> Value {
        let args = [("session", path(folder)), ("menu", menu()), ("confirm", Value::Bool(true))];
        self.row("session.new", json::object(args)).unwrap()
    }
    fn resume(&self, folder: &Path) -> Value {
        self.row("session.resume", json::object([("session", path(folder)), ("menu", menu())])).unwrap()
    }
    fn status(&self) -> Value {
        self.ok(unsafe { m6h_lifecycle(self.0, b"{}".as_ptr(), 2) });
        self.answer()
    }
    fn key(&self) {
        self.ok(unsafe { m6h_key_down(self.0, b"KeyJ".as_ptr(), 4, 0, ptr::null_mut()) });
        self.ok(unsafe { m6h_key_up(self.0, b"KeyJ".as_ptr(), 4) });
    }
    fn close(&self) {
        let mut pass = 0;
        self.ok(unsafe { m6h_close_session(self.0, 0, &mut pass) });
        assert_eq!(pass, 1);
    }
}

fn ask(source: &Path, target: &Path) -> Value {
    json::object([("source", path(source)), ("session", path(target)), ("menu", menu())])
}
fn with(mut args: Value, name: &str, value: Value) -> Value {
    let Value::Object(fields) = &mut args else { panic!() };
    fields.insert(name.into(), value);
    args
}

/// The receipt of an import that made the solve `folder`.
fn made(receipt: &Value, folder: &Path) {
    assert_eq!((word(receipt, "outcome"), at(receipt, "code")), (Some("no_effect"), &Value::Null), "{receipt:?}");
    assert_eq!(at(receipt, "args/session"), &path(folder));
    assert!(folder.join("journal").is_file());
}
/// The receipt of an import that made none.
fn refused(receipt: &Value, code: &str, folder: &Path) {
    assert_eq!((word(receipt, "outcome"), word(receipt, "code")), (Some("refused"), Some(code)), "{receipt:?}");
    assert_eq!(receipt.get("args").and_then(|args| args.get("session")), None);
    assert!(!folder.exists());
}

/// Holds the worker of a window's import at a step until the test lets it go on, or the import is told to stop.
struct Hand(Arc<(Mutex<(Option<ImportStep>, bool)>, Condvar)>);

impl Hand {
    fn at(desk: &Desk, step: ImportStep) -> Hand {
        let all = Arc::new((Mutex::new((Some(step), false)), Condvar::new()));
        let theirs = Arc::clone(&all);
        desk.watch(move |step| {
            let (state, changed) = &*theirs;
            let mut now = state.lock().unwrap();
            if step == ImportStep::Stopping {
                now.1 = false;
                changed.notify_all();
            } else if now.0.take_if(|held| *held == step).is_some() {
                now.1 = true;
                changed.notify_all();
                drop(changed.wait_while(now, |now| now.1).unwrap());
            }
        });
        Hand(all)
    }
    fn stands(&self) {
        let now = self.0 .0.lock().unwrap();
        let (now, late) = self.0 .1.wait_timeout_while(now, Duration::from_secs(120), |now| !now.1).unwrap();
        assert!(!late.timed_out() && now.1, "the worker does not come to the step");
    }
    fn go(&self) {
        self.0 .0.lock().unwrap().1 = false;
        self.0 .1.notify_all();
    }
}

/// N1, N3: the new solve is the head of the 0.4 solve with its protection, opens as every solve does, goes on, and offers no
/// undo to before the import; the 0.4 folder is as it was.
#[test]
fn the_new_solve_is_the_head_of_the_old_one_and_goes_on() {
    let home = Home::new();
    let desk = Desk::new();
    for (name, database, wal) in [
        ("linear", &legacy!("linear")[..], None),
        ("abandoned-branch", &legacy!("abandoned-branch")[..], None),
        ("preferences", &legacy!("preferences")[..], None),
        ("wal-only", &legacy!("wal-only")[..], Some(&legacy!("wal-only-wal")[..])),
    ] {
        let source = home.legacy(name, database);
        if let Some(wal) = wal {
            fs::write(source.join("session.sqlite3-wal"), wal).unwrap();
        }
        let before = everything(&source);
        let seen = desk.one(&source);
        let target = home.work.join(format!("{name}-new"));
        let receipt = desk.ends(desk.starts(&source, &target));
        made(&receipt, &target);
        assert_eq!(everything(&source), before, "{name}");
        home.clean();

        let open = desk.resume(&target);
        assert_eq!(at(&open, "revision/digest"), at(&seen, "head"));
        if wal.is_none() {
            assert_eq!(at(&seen, "head"), at(&expected(name), "head_hash"));
        }
        let orbits: &[i64] = if name == "preferences" { &[0, 34] } else { &[] };
        let orbits = Value::Array(orbits.iter().map(|orbit| Value::Int(*orbit)).collect());
        assert_eq!((at(&open, "protection"), at(&seen, "protected")), (&orbits, &orbits));
        assert_eq!((at(&open, "mechanical/undo"), at(&open, "mechanical/length")), (&Value::Null, &Value::Int(0)));
        if name != "preferences" {
            desk.key();
            let turned = desk.status();
            assert_ne!(at(&turned, "revision/digest"), at(&open, "revision/digest"));
            desk.close();
            assert_eq!(at(&desk.resume(&target), "revision/digest"), at(&turned, "revision/digest"));
            // The undo ends at the import.
            let undo = |open: &Value| {
                json::object([("hint", at(open, "mechanical/undo").clone()), ("confirm", Value::Bool(true))])
            };
            let back = desk.row("session.undo", undo(&desk.status())).unwrap();
            assert_eq!(at(&back, "revision/digest"), at(&open, "revision/digest"));
            assert_eq!(at(&back, "mechanical/undo"), &Value::Null);
        }
        desk.close();
    }
}

/// N1, N2, N4: a stop holds at every step up to the last one, and nothing is left. After that one the stop says that it came
/// too late, and the solve stands.
#[test]
fn a_stop_at_any_step_leaves_nothing() {
    let home = Home::new();
    let desk = Desk::new();
    let source = home.legacy("old", legacy!("linear"));
    let before = everything(&source);
    let target = home.work.join("new");
    use ImportStep::*;
    for step in [Began, Copied, Replaying, Packed, Published, Made, Placing, Placed] {
        let hand = Hand::at(&desk, step);
        let job = desk.starts(&source, &target);
        hand.stands();
        assert_eq!(desk.job().map(|row| at(&row, "job").clone()), Some(Value::Int(job as i64)));
        let stops = !matches!(step, Placing | Placed);
        let answer = desk.stop(job);
        assert_eq!(answer, (stops, (!stops).then(|| "m6h:job.too_late".to_owned())), "{step:?}");
        hand.go();
        let receipt = desk.ends(job);
        assert_eq!(everything(&source), before, "{step:?}");
        home.clean();
        if stops {
            assert_eq!((word(&receipt, "outcome"), word(&receipt, "code")), (Some("cancelled"), Some(BY_USER)));
            assert!(!target.exists(), "{step:?}");
        } else {
            made(&receipt, &target);
            assert_eq!(word(&desk.resume(&target), "revision/digest"), word(&expected("linear"), "head_hash"));
            desk.close();
            fs::remove_dir_all(&target).unwrap();
        }
    }
    assert_eq!(home.made(), [] as [PathBuf; 0]);
}

/// N1, N2, N4, N5: whichever write fails, as on a full disk, the import is refused and nothing is left, or it made the whole
/// solve. The solve that is open meanwhile is as it was.
#[test]
fn a_full_disk_leaves_nothing_whichever_write_it_meets() {
    let home = Home::new();
    let desk = Desk::new();
    let (open, target) = (home.work.join("open"), home.work.join("new"));
    desk.create(&open);
    let source = home.legacy("old", legacy!("fresh"));
    let (before, solve) = (everything(&source), everything(&open));
    let mut ended = false;
    for fails in 1.. {
        desk.watch(move |step| match step {
            ImportStep::Began => {
                let mut left = fails;
                fresh::watch(Some(Box::new(move |step, _| {
                    // Taking back is no write, and how often a rename is tried again depends on other programs.
                    if !matches!(step, fresh::Step::Undo | fresh::Step::Retry) {
                        left -= 1;
                        if left == 0 {
                            return Err(io::ErrorKind::StorageFull.into());
                        }
                    }
                    Ok(())
                })));
            }
            ImportStep::Ended => fresh::watch(None),
            _ => (),
        });
        let receipt = desk.ends(desk.starts(&source, &target));
        home.clean();
        assert_eq!((everything(&source) == before, everything(&open) == solve), (true, true), "write {fails}");
        if target.exists() {
            assert_eq!(word(&receipt, "outcome"), Some("no_effect"));
            assert!(at(&receipt, "args/session") == &path(&target));
            // The last write syncs the folder that holds the new name: the solve stands, and the import says what is not
            // certain.
            let uncertain = word(&desk.state(), "import/why") == Some("unsynced");
            assert_eq!(word(&receipt, "message").is_some(), uncertain);
            fs::remove_dir_all(&target).unwrap();
            if !uncertain {
                ended = true;
                assert!(fails > 20, "only {fails} writes");
                break;
            }
        } else {
            refused(&receipt, DISK_FULL, &target);
            assert_eq!(word(&desk.state(), "import/why"), Some("full"), "write {fails}");
        }
    }
    assert!(ended);
}

/// N2: an access that is denied, a file that another program holds and a full disk are told apart, wherever the new solve
/// meets them: where its folder is made, in the publication, in the journal, in its other files and at the rename.
#[test]
fn what_stood_in_the_way_of_the_new_solve_is_told() {
    let home = Home::new();
    let desk = Desk::new();
    let (source, target) = (home.legacy("old", legacy!("fresh")), home.work.join("new"));
    type At = fn(fresh::Step, &Path) -> bool;
    let ways: [(&str, At); 5] = [
        ("folder", |step, _| step == fresh::Step::Folder),
        ("package", |step, at| step == fresh::Step::Write && at.parent().unwrap().ends_with("objects")),
        ("journal", |step, at| step == fresh::Step::Write && at.ends_with("journal")),
        ("notes", |step, at| step == fresh::Step::Write && at.ends_with(c600_session::NOTES)),
        ("rename", |step, _| step == fresh::Step::Publish),
    ];
    for (way, here) in ways {
        for (kind, why) in [
            (io::ErrorKind::StorageFull, "full"),
            (io::ErrorKind::QuotaExceeded, "full"),
            (io::ErrorKind::PermissionDenied, "denied"),
            (io::ErrorKind::ReadOnlyFilesystem, "denied"),
            (io::ErrorKind::ResourceBusy, "held"),
            (io::ErrorKind::TimedOut, "disk"),
        ] {
            desk.watch(move |step| match step {
                ImportStep::Began => {
                    fresh::watch(Some(Box::new(move |step, at| if here(step, at) { Err(kind.into()) } else { Ok(()) })))
                }
                ImportStep::Ended => fresh::watch(None),
                _ => (),
            });
            let receipt = desk.ends(desk.starts(&source, &target));
            assert_eq!(word(&desk.state(), "import/why"), Some(why), "{way}: {kind}");
            refused(&receipt, DISK_FULL, &target);
            home.clean();
        }
    }
}

/// N2: a folder that the solver may not write to, or not even look into, is a denied access and no solve that is there
/// already.
#[cfg(unix)]
#[test]
fn a_folder_that_is_closed_to_the_solver_is_told_as_denied() {
    use std::os::unix::fs::PermissionsExt;
    let home = Home::new();
    let desk = Desk::new();
    let (source, closed) = (home.legacy("old", legacy!("fresh")), home.work.join("closed"));
    fs::create_dir_all(closed.join("empty")).unwrap();
    for (at, mode) in [(&closed, 0o500), (&closed, 0), (&closed.join("empty"), 0)] {
        fs::set_permissions(at, fs::Permissions::from_mode(mode)).unwrap();
        // Nothing is closed to root.
        let open = File::create(at.join("probe")).is_ok();
        for target in [closed.join("new"), closed.join("empty")] {
            if !open && (at == &closed || target.ends_with("empty")) {
                match desk.start(ask(&source, &target)) {
                    Ok(job) => {
                        let receipt = desk.ends(job);
                        assert_eq!(word(&receipt, "code"), Some(DISK_FULL), "{mode:o} {}", target.display());
                        assert_eq!(word(&desk.state(), "import/why"), Some("denied"), "{mode:o} {}", target.display());
                    }
                    // The request is refused where the place cannot even be named.
                    Err(why) => assert!(why.contains("denied"), "{why}"),
                }
            }
        }
        fs::set_permissions(at, fs::Permissions::from_mode(0o700)).unwrap();
        let _ = fs::remove_file(at.join("probe"));
    }
}

/// N2: without room for the copy of the 0.4 solve the disk is named too.
#[test]
fn a_copy_that_cannot_be_written_is_the_disks_refusal() {
    let home = Home::new();
    let desk = Desk::new();
    let (source, target) = (home.legacy("old", legacy!("fresh")), home.work.join("new"));
    let before = everything(&source);
    fs::remove_dir(&home.temp).unwrap();
    assert_eq!((word(&desk.one(&source), "why"), word(&desk.one(&source), "code")), (Some("disk"), Some(DISK_FULL)));
    refused(&desk.ends(desk.starts(&source, &target)), DISK_FULL, &target);
    assert_eq!((word(&desk.state(), "import/why"), everything(&source)), (Some("disk"), before));
}

/// N2: a program that is killed while its copy stands leaves it in the temporary folder, and the next look or import removes
/// it. The 0.4 solve is as it was.
#[test]
fn what_a_killed_import_left_goes_with_the_next_one() {
    const KILLED: &str = "C600_TEST_KILLED_IMPORT";
    const NAME: &str = "what_a_killed_import_left_goes_with_the_next_one";
    if let Some(work) = std::env::var_os(KILLED).map(PathBuf::from) {
        let desk = Desk::new();
        desk.watch(|step| {
            if step == ImportStep::Copied {
                std::process::abort();
            }
        });
        desk.ends(desk.starts(&work.join("old"), &work.join("new")));
        unreachable!("the import went on");
    }
    let home = Home::new();
    let source = home.legacy("old", legacy!("linear"));
    let before = everything(&source);
    let left = || fs::read_dir(&home.temp).unwrap().map(|entry| entry.unwrap().path()).collect::<Vec<_>>();
    for looks in [true, false] {
        let mut killed = std::process::Command::new(std::env::current_exe().unwrap());
        killed.args([NAME, "--exact"]).env(KILLED, &home.work).stdout(std::process::Stdio::null());
        assert!(!killed.stderr(std::process::Stdio::null()).status().unwrap().success());
        let [folder] = &left()[..] else { panic!("{:?}", left()) };
        assert_eq!(fs::read(folder.join("copy/copy.sqlite3")).unwrap(), legacy!("linear"));
        assert_eq!(everything(&source), before);

        let desk = Desk::new();
        if looks {
            assert_eq!(word(&desk.one(&source), "why"), None);
        } else {
            made(&desk.ends(desk.starts(&source, &home.work.join("new"))), &home.work.join("new"));
        }
        assert_eq!(left(), [PathBuf::new(); 0]);
    }
}

/// N4: when nobody can say whether the rename happened, the receipt says so, names the place and claims nothing.
#[test]
fn an_unknown_end_is_told_as_unknown() {
    let home = Home::new();
    let desk = Desk::new();
    let (source, target) = (home.legacy("old", legacy!("fresh")), home.work.join("new"));
    let away = home.work.join("away");
    desk.watch(move |step| {
        let away = away.clone();
        match step {
            ImportStep::Began => fresh::watch(Some(Box::new(move |step, at| match step {
                fresh::Step::Publish => {
                    let mut names = fs::read_dir(at.parent().unwrap())?.map(|entry| entry.unwrap().path());
                    fs::rename(names.find(|name| name.extension().is_some_and(|new| new == "new")).unwrap(), &away)?;
                    Err(io::Error::other("the connection is lost"))
                }
                _ => Ok(()),
            }))),
            ImportStep::Ended => fresh::watch(None),
            _ => (),
        }
    });
    let receipt = desk.ends(desk.starts(&source, &target));
    assert_eq!(word(&receipt, "outcome"), Some("unknown"), "{receipt:?}");
    assert_eq!(word(&receipt, "code"), Some("PS3:unknown_outcome.import_publication"));
    assert_eq!(at(&receipt, "args/session"), &path(&target));
    let state = at(&desk.state(), "import").clone();
    assert_eq!((word(&state, "why"), at(&state, "origin")), (Some("unknown"), &Value::Null));
}

/// N2: a panic of the worker is a refusal, wherever it comes, and the next import works.
#[test]
fn a_panic_is_a_refusal_and_leaves_nothing() {
    let home = Home::new();
    let desk = Desk::new();
    let (source, target) = (home.legacy("old", legacy!("linear")), home.work.join("new"));
    let before = everything(&source);
    use ImportStep::*;
    for fails in [Began, Copied, Replaying, Packed, Published, Made, Placing] {
        desk.watch(move |step| assert_ne!(step, fails));
        let receipt = desk.ends(desk.starts(&source, &target));
        assert_eq!(word(&receipt, "outcome"), Some("refused"), "{fails:?}");
        assert_eq!((word(&desk.state(), "import/why"), target.exists()), (Some("other"), false), "{fails:?}");
        assert_eq!(everything(&source), before, "{fails:?}");
        home.clean();
    }
    // Also when the thread itself is lost.
    desk.watch(|step| assert_ne!(step, Ended));
    let receipt = desk.ends(desk.starts(&source, &home.work.join("lost")));
    assert_eq!(word(&receipt, "outcome"), Some("unknown"));
    desk.watch(|_| ());
    made(&desk.ends(desk.start(with(ask(&source, &target), "again", Value::Bool(true))).unwrap()), &target);
}

/// Build 2: the new solve's own record says which 0.4 file it was made of, also in the copy that the next solve keeps of it.
#[test]
fn the_record_of_the_new_solve_says_where_it_came_from() {
    let home = Home::new();
    let desk = Desk::new();
    let (source, target) = (home.legacy("old", legacy!("linear")), home.work.join("new"));
    made(&desk.ends(desk.starts(&source, &target)), &target);
    let told = at(&desk.state(), "import/origin").clone();
    let read = |folder: &Path| {
        let disk = c600_session::command_store::SessionDisk::read_only(folder).unwrap();
        let mut publisher = c600_session::persist::migrate::Publisher::new(disk);
        c600_migrate::import::origin(&mut publisher).unwrap().unwrap()
    };
    let origin = read(&target);
    assert_eq!(word(&told, "source"), Some(sha256_hex(legacy!("linear")).as_str()));
    let words = [&origin.generation, &origin.package_sha256, &origin.source_sha256, &origin.head];
    assert_eq!(["generation", "package", "source", "head"].map(|name| word(&told, name).unwrap()), words);
    // The whole package, with the 0.4 file in it, is one of the solve's objects.
    let package = fs::read(target.join("objects").join(&origin.package_sha256)).unwrap();
    assert_eq!(sha256_hex(&package), origin.package_sha256);

    desk.resume(&target);
    desk.key();
    let next = home.work.join("next");
    desk.create(&next);
    assert_eq!(read(&target), origin);
    assert_eq!(read(&next.join("previous")), origin);
}

/// N1, N7: a file of another program, a damaged one and a solve that 0.4 has open are told apart, by the look and by the
/// import, and give no solve.
#[test]
fn what_is_no_sound_solve_of_the_model_gives_none() {
    let home = Home::new();
    let desk = Desk::new();
    let target = home.work.join("new");
    let mut other_program = include_bytes!("../../../../rust/c600-migrate/fixtures/sqlite/plain/main.bin").to_vec();
    for at in 0..other_program.len() - 4 {
        if &other_program[at..at + 4] == b"meta" {
            other_program[at..at + 4].copy_from_slice(b"zeta");
        }
    }
    let linear: &[u8] = legacy!("linear");
    let cases: [(&str, &[u8], &str, &str, Option<&str>); 8] = [
        ("another program's database", &other_program, FORMAT, "foreign", None),
        ("a text", b"Dear diary", FORMAT, "foreign", None),
        ("nothing", b"", FORMAT, "foreign", None),
        ("half", &linear[..linear.len() / 2], FORMAT, "damaged", None),
        ("another model", legacy!("model-mismatch"), FORMAT, "model", None),
        ("a wrong head", legacy!("corrupt-head"), REPLAY, "replay", Some("head")),
        ("a wrong protection", legacy!("invalid-protection"), FORMAT, "item", Some("protection")),
        ("too many steps", legacy!("too-many-steps"), TOO_LARGE, "size", None),
    ];
    let check = |source: &Path, code: &str, why: &str, item: Option<&str>| {
        let before = everything(source);
        let seen = desk.one(source);
        assert_eq!((word(&seen, "code"), word(&seen, "why")), (Some(code), Some(why)), "{}", seen.canonical());
        assert_eq!((at(&seen, "head"), at(&seen, "protected")), (&Value::Null, &Value::Null));
        if item.is_some() {
            assert_eq!(word(&seen, "item"), item);
        }
        refused(&desk.ends(desk.starts(source, &target)), code, &target);
        assert_eq!(word(&desk.state(), "import/why"), Some(why));
        assert_eq!(everything(source), before);
        home.clean();
    };
    for (name, database, code, why, item) in cases {
        check(&home.legacy(name, database), code, why, item);
    }
    let held = home.legacy("held", linear);
    let lock = File::options().read(true).write(true).open(held.join("engine.lock")).unwrap();
    lock.lock().unwrap();
    check(&held, LOCKED, "locked", None);
    drop(lock);
    made(&desk.ends(desk.starts(&held, &target)), &target);
    fs::remove_dir_all(&target).unwrap();
    let bare = home.legacy("bare", linear);
    fs::remove_file(bare.join("engine.lock")).unwrap();
    check(&bare, LOCKED, "unlocked", None);
}

/// N1, N7: a 0.4 solve whose log is damaged before its last turns is not taken over without them. The look calls it
/// damaged, and the import says that changes may be left out, and what the solver can do.
#[test]
fn a_log_that_is_damaged_before_later_turns_gives_no_solve() {
    let home = Home::new();
    let desk = Desk::new();
    let target = home.work.join("new");
    let source = home.legacy("torn", legacy!("wal-only"));
    let mut wal = legacy!("wal-only-wal").to_vec();
    // In the first frame of the second of two commits.
    wal[32 + 3 * (24 + 4096) + 24 + 100] ^= 1;
    fs::write(source.join("session.sqlite3-wal"), wal).unwrap();
    let before = everything(&source);
    let seen = desk.one(&source);
    assert_eq!((word(&seen, "code"), word(&seen, "why")), (Some(FORMAT), Some("damaged")), "{}", seen.canonical());
    let receipt = desk.ends(desk.starts(&source, &target));
    refused(&receipt, FORMAT, &target);
    let told = word(&receipt, "message").unwrap_or_default();
    assert!(told.contains("changes behind the damage may be left out"), "{told}");
    assert_eq!(word(&desk.state(), "import/why"), Some("damaged"));
    assert_eq!(everything(&source), before);
    home.clean();
}

/// N1: without a watch over the 0.4 folder there is no import.
#[test]
fn a_source_that_nobody_watches_is_refused() {
    let home = Home::new();
    let desk = Desk::plain();
    // SAFETY: a live handle between two calls.
    unsafe { &mut *desk.0 }.watch_imports(ImportWatch { at: Arc::new(|_| ()), directory: || None });
    let (source, target) = (home.legacy("old", legacy!("fresh")), home.work.join("new"));
    refused(&desk.ends(desk.starts(&source, &target)), UNVERIFIED, &target);
    assert_eq!(word(&desk.state(), "import/why"), Some("unwatched"));
    home.clean();
}

/// N8: a solve that was imported already is named, and imported again only at the solver's word.
#[test]
fn a_solve_is_imported_again_only_at_the_solvers_word() {
    let home = Home::new();
    let desk = Desk::new();
    let source = home.legacy("old", legacy!("linear"));
    assert_eq!(list(&desk.one(&source), "same"), []);
    // Without a name the new solve goes to the user's folder of solves.
    let ask = json::object([("source", path(&source)), ("menu", menu())]);
    let receipt = desk.ends(desk.start(ask.clone()).unwrap());
    let first = PathBuf::from(word(&receipt, "args/session").unwrap());
    made(&receipt, &first);
    assert_eq!(home.made(), std::slice::from_ref(&first));
    // The list of the solver's solves has it as one that opens.
    let page = loop {
        let request = br#"{"look":1,"from":0}"#;
        desk.ok(unsafe { m6h_solve_list(desk.0, request.as_ptr(), request.len()) });
        let page = desk.answer();
        if word(&page, "status") == Some("ready") {
            break page;
        }
        std::thread::sleep(Duration::from_millis(1));
    };
    let [entry] = list(&page, "solves") else { panic!("{}", page.canonical()) };
    assert_eq!((at(entry, "folder"), at(entry, "why")), (&path(&first), &Value::Null));
    assert_eq!((at(entry, "practice"), at(entry, "puzzle")), (&Value::Bool(false), &Value::Null));

    assert_eq!(list(&desk.one(&source), "same"), [path(&first)]);
    let receipt = desk.ends(desk.start(ask.clone()).unwrap());
    refused(&receipt, CONFIRMATION_REQUIRED, &home.work.join("none"));
    let state = at(&desk.state(), "import").clone();
    assert_eq!((word(&state, "why"), list(&state, "solve/same")), (Some("again"), &[path(&first)][..]));
    assert_eq!(home.made().len(), 1);
    home.clean();

    // Also when the solver went on in the new solve, and when 0.4 wrote its file anew without a turn.
    desk.resume(&first);
    desk.key();
    desk.close();
    let mut touched = legacy!("linear").to_vec();
    touched[24..28].copy_from_slice(&u32::from_be_bytes([0, 0, 1, 0]).to_be_bytes());
    touched[92..96].copy_from_slice(&u32::from_be_bytes([0, 0, 1, 0]).to_be_bytes());
    fs::write(source.join("session.sqlite3"), touched).unwrap();
    assert_eq!(list(&desk.one(&source), "same"), [path(&first)]);

    let receipt = desk.ends(desk.start(with(ask, "again", Value::Bool(true))).unwrap());
    made(&receipt, Path::new(word(&receipt, "args/session").unwrap()));
    assert_eq!(home.made().len(), 2);
    // Another solve that was never turned is not the same one.
    let one = home.legacy("fresh", legacy!("fresh"));
    let receipt = desk.ends(desk.start(json::object([("source", path(&one)), ("menu", menu())])).unwrap());
    assert_eq!(word(&receipt, "outcome"), Some("no_effect"));
    assert_eq!(list(&desk.one(&home.legacy("other", legacy!("preferences"))), "same"), []);
}

/// Names in any script and with spaces work on both sides.
#[test]
fn folders_have_names_in_any_script() {
    let home = Home::new();
    let desk = Desk::new();
    let source = home.legacy("Löser – 六百胞体 🧊", legacy!("linear"));
    let target = home.work.join("Мой куб – 新しい");
    assert_eq!(word(&desk.one(&source.join("session.sqlite3")), "folder"), source.to_str());
    made(&desk.ends(desk.starts(&source, &target)), &target);
    assert_eq!(word(&desk.resume(&target), "revision/digest"), word(&expected("linear"), "head_hash"));
}

/// One import runs at a time, a look waits for none and stops none, and of two windows that want one place one gets it.
#[test]
fn of_two_imports_at_once_one_is_refused() {
    let home = Home::new();
    let desk = Desk::new();
    let source = home.legacy("old", legacy!("linear"));
    let (target, second) = (home.work.join("new"), home.work.join("second"));
    let hand = Hand::at(&desk, ImportStep::Published);
    let job = desk.starts(&source, &target);
    hand.stands();
    let refusal = desk.start(ask(&source, &second)).unwrap_err();
    assert!(refusal.starts_with(LANE_FULL), "{refusal}");
    let request = json::object([("source", path(&source))]).canonical();
    assert_ne!(unsafe { m6h_import_look(desk.0, request.as_ptr(), request.len()) }, M6H_OK);
    assert!(desk.error().starts_with(LANE_FULL));

    // The other window finds the place free and builds beside it; the one that comes second is refused.
    let other = Desk::new();
    let theirs = other.start(with(ask(&source, &target), "again", Value::Bool(true))).unwrap();
    made(&other.ends(theirs), &target);
    let solve = everything(&target);
    hand.go();
    let receipt = desk.ends(job);
    assert_eq!(word(&receipt, "outcome"), Some("refused"), "{receipt:?}");
    assert_eq!(everything(&target), solve);
    assert!(!second.exists());
    home.clean();
}

/// N5: the solve that is open stays open and usable through an import, may be closed and replaced meanwhile, and the import
/// changes nothing of it.
#[test]
fn the_open_solve_goes_on_through_an_import() {
    let home = Home::new();
    let desk = Desk::new();
    let source = home.legacy("old", legacy!("linear"));
    let (open, next, target) = (home.work.join("open"), home.work.join("next"), home.work.join("new"));
    let first = desk.create(&open);
    let hand = Hand::at(&desk, ImportStep::Replaying);
    let job = desk.starts(&source, &target);
    hand.stands();
    desk.key();
    let turned = desk.status();
    assert_ne!(at(&turned, "revision/digest"), at(&first, "revision/digest"));
    let row = desk.job().unwrap();
    assert_eq!((at(&row, "row"), word(&row, "state")), (&Value::Null, Some("running")));
    let (done, total) = (at(&row, "progress/done").as_i64().unwrap(), at(&row, "progress/total").as_i64().unwrap());
    assert!((0..total).contains(&done), "{done} of {total}");
    desk.close();
    let solve = everything(&open);
    desk.create(&next);
    let now = desk.status();
    hand.go();
    let receipt = desk.ends(job);
    made(&receipt, &target);
    assert_eq!(at(&receipt, "before"), at(&receipt, "after"));
    assert_eq!(at(&receipt, "after"), at(&now, "revision"));
    assert_eq!((desk.status(), everything(&open)), (now, solve));
    // The new solve opens in place of it, as every other one.
    assert_eq!(word(&desk.resume(&target), "folder"), target.to_str());
}

/// N6: an import replaces nothing, and makes no solve in a 0.4 folder, in the open solve or in a folder that is being built.
#[test]
fn an_import_takes_no_place_that_is_not_free() {
    let home = Home::new();
    let desk = Desk::new();
    let source = home.legacy("old", legacy!("fresh"));
    let open = home.work.join("open");
    desk.create(&open);
    let full = home.work.join("full");
    fs::create_dir(&full).unwrap();
    fs::write(full.join("notes.txt"), b"mine").unwrap();
    let before = everything(&home.work);
    let places = [
        full.clone(),
        full.join("notes.txt"),
        open.clone(),
        open.join("objects").join("new"),
        source.clone(),
        source.join("new"),
        source.join("a").join("new"),
        home.work.join(".new.1-1.new"),
        PathBuf::from("new"),
    ];
    for place in places {
        match desk.start(ask(&source, &place)) {
            Err(why) => assert!(!why.is_empty()),
            Ok(job) => {
                let receipt = desk.ends(job);
                assert_eq!(word(&receipt, "outcome"), Some("refused"), "{}", place.display());
                assert_eq!(word(&desk.state(), "import/why"), Some("place"));
            }
        }
        assert_eq!(everything(&home.work), before, "{}", place.display());
    }
    home.clean();
    // An empty folder is free.
    let empty = home.work.join("empty");
    fs::create_dir(&empty).unwrap();
    made(&desk.ends(desk.starts(&source, &empty)), &empty);
}

/// N1, N9: a look changes nothing, and says of everything whether the new solve has it, only its record, or only the copy of
/// the 0.4 file in that record.
#[test]
fn a_look_tells_what_the_new_solve_has_and_what_only_its_record_keeps() {
    let home = Home::new();
    let desk = Desk::new();
    for (name, database) in [
        ("abandoned-branch", &legacy!("abandoned-branch")[..]),
        ("exchanged-labels", &legacy!("exchanged-labels")[..]),
        ("experiment-workspace", &legacy!("experiment-workspace")[..]),
        ("macro-library", &legacy!("macro-library")[..]),
        ("unknown-preference", &legacy!("unknown-preference")[..]),
        ("workspace", &legacy!("workspace")[..]),
    ] {
        let source = home.legacy(name, database);
        let before = everything(&home.work);
        let seen = desk.one(&source);
        assert_eq!((at(&seen, "code"), at(&seen, "why")), (&Value::Null, &Value::Null));
        let items: Vec<(&str, &str, Vec<&str>)> = list(&seen, "items")
            .iter()
            .map(|row| {
                let names = list(row, "names").iter().map(|name| name.as_str().unwrap()).collect();
                (word(row, "item").unwrap(), word(row, "kept").unwrap(), names)
            })
            .collect();
        let live: Vec<_> = items.iter().filter(|(_, kept, _)| *kept == "solve").map(|(item, ..)| *item).collect();
        assert_eq!(live, ["head", "protection"], "{name}");
        let kept = |item: &str, at: &str| items.iter().find(|row| (row.0, row.1) == (item, at)).map(|row| &row.2);
        for outcome in list(&expected(name), "outcomes") {
            let (item, status) = (word(outcome, "item").unwrap(), word(outcome, "status").unwrap());
            let (family, named) = item.split_once(':').unwrap_or((item, ""));
            match (item, status) {
                ("head" | "protection" | "raw_copy" | "logs", _) => (),
                // The sum of the named ones, or nothing at all.
                (_, "converted") if named.is_empty() && item != "recipes" => (),
                (_, "converted") => {
                    let names = kept(family, "record").unwrap_or_else(|| panic!("{name}: {item}"));
                    assert!(named.is_empty() || names.contains(&named), "{name}: {item}");
                }
                _ => {
                    let names = kept(family, "copy").unwrap_or_else(|| panic!("{name}: {item}"));
                    assert!(named.is_empty() || names.contains(&named), "{name}: {item}");
                }
            }
        }
        if name == "abandoned-branch" {
            // Three commits lead to the head, two of them of two turns.
            assert_eq!((at(&seen, "commits"), at(&seen, "turns")), (&Value::Int(3), &Value::Int(5)));
            assert_eq!(kept("events", "copy").map(|names| names.contains(&"created")), Some(true));
        }
        assert_eq!((everything(&home.work), home.made().len()), (before, 0));
        home.clean();
    }
}

/// The progress counts the commits of a whole part, however many checkpoints and branches the solve has: it never goes back,
/// and its total stands from the first commit to the last.
#[test]
fn the_progress_of_a_part_never_starts_again() {
    let home = Home::new();
    let desk = Desk::new();
    let (stands, step) = std::sync::mpsc::channel();
    let (go, goes) = std::sync::mpsc::channel();
    let goes = Mutex::new(goes);
    desk.watch(move |step| {
        stands.send(step).unwrap();
        goes.lock().unwrap().recv_timeout(Duration::from_secs(120)).unwrap();
    });
    // Three commits to the head and one on a branch, with a checkpoint at every one of them.
    let source = home.legacy("old", legacy!("abandoned-branch"));
    let (target, mut seen) = (home.work.join("new"), Vec::new());
    let job = desk.starts(&source, &target);
    loop {
        let step = step.recv_timeout(Duration::from_secs(120)).unwrap();
        let state = desk.state();
        let commits = at(&state, "import/commits");
        if step == ImportStep::Replaying {
            let [done, total] = ["done", "total"].map(|name| at(commits, name).as_i64().unwrap());
            seen.push((word(&state, "import/part").unwrap().to_owned(), done, total));
        } else if matches!(step, ImportStep::Began | ImportStep::Copied | ImportStep::Made) {
            assert_eq!(commits, &Value::Null, "{step:?}");
        }
        go.send(()).unwrap();
        if step == ImportStep::Ended {
            break;
        }
    }
    made(&desk.ends(job), &target);
    // The package is read before its publication and again behind it.
    let part = |name: &str, total: i64| (0..total).map(|done| (name.to_owned(), done, total)).collect::<Vec<_>>();
    assert_eq!(seen, [part("convert", 4), part("publish", 8)].concat());
}

/// A look at a folder finds the 0.4 solves one level below it, one at another program's file finds none, and a new look or an
/// import ends the one before.
#[test]
fn a_look_finds_the_solves_of_a_folder() {
    let home = Home::new();
    let desk = Desk::new();
    let none = desk.look(&home.work);
    assert_eq!((word(&none, "kind"), list(&none, "solves").len()), (Some("none"), 0));
    let (good, bad) = (home.legacy("b", legacy!("linear")), home.legacy("a", b"no database"));
    fs::create_dir(home.work.join("c")).unwrap();
    let note = home.work.join("note.txt");
    fs::write(&note, b"mine").unwrap();
    let look = desk.look(&home.work);
    let found: Vec<_> = list(&look, "solves").iter().map(|one| (at(one, "folder"), word(one, "why"))).collect();
    assert_eq!(found, [(&path(&bad), Some("foreign")), (&path(&good), None)]);
    assert_eq!((word(&look, "kind"), at(&look, "more")), (Some("folder"), &Value::Bool(false)));
    for other in [note, home.work.join("missing")] {
        assert_eq!(word(&desk.look(&other), "kind"), Some("none"));
    }
    // The look that runs is given up for the import.
    let hand = Hand::at(&desk, ImportStep::Copied);
    let request = json::object([("source", path(&good))]).canonical();
    desk.ok(unsafe { m6h_import_look(desk.0, request.as_ptr(), request.len()) });
    hand.stands();
    let target = home.work.join("new");
    let job = desk.starts(&good, &target);
    assert_eq!(at(&desk.state(), "look"), &Value::Null);
    made(&desk.ends(job), &target);
    home.clean();
}

/// What the new solve does not have, as the document says it: a way back to the solved start of the 0.4 solve.
#[test]
fn a_solve_that_begins_scrambled_has_no_way_back_to_solved() {
    let home = Home::new();
    let desk = Desk::new();
    for (name, database, solved) in [("linear", &legacy!("linear")[..], false), ("fresh", &legacy!("fresh")[..], true)]
    {
        let (source, target) = (home.legacy(name, database), home.work.join(format!("{name}-new")));
        made(&desk.ends(desk.starts(&source, &target)), &target);
        let open = desk.resume(&target);
        let (row, args) = ("jumble.on", json::object([("revision", at(&open, "revision").clone())]).canonical());
        let mut job = 0;
        desk.ok(unsafe { m6h_invoke(desk.0, row.as_ptr(), row.len(), args.as_ptr(), args.len(), &mut job) });
        let answer = desk.answer();
        assert_eq!(word(&answer, "status/name"), Some(if solved { "committed" } else { "refused" }));
        if !solved {
            assert_eq!(word(&answer, "status/error/code"), Some("KN5:input.jumble_on_labels_only"));
        }
        let reset = json::object([("session", at(&open, "session").clone()), ("confirm", Value::Bool(true))]);
        assert_eq!(desk.row("session.reset", reset).is_ok(), solved);
        if !solved {
            assert_eq!(at(&desk.status(), "revision/digest"), at(&open, "revision/digest"));
        }
        desk.close();
    }
}

/// N3: a practice copy of an imported solve is the solve as it is now, right after the import and after turns, with its
/// locks, and opens again. The solve does not change by a byte.
#[test]
fn a_practice_copy_of_an_imported_solve_is_the_solve_as_it_is() {
    let home = Home::new();
    let desk = Desk::new();
    for (name, database) in [("linear", &legacy!("linear")[..]), ("preferences", &legacy!("preferences")[..])] {
        let (source, target) = (home.legacy(name, database), home.work.join(format!("{name}-new")));
        made(&desk.ends(desk.starts(&source, &target)), &target);
        for turns in 0..3 {
            let mut open = desk.resume(&target);
            // Every orbit of the second solve that a turn moves is locked.
            if name == "linear" && turns > 0 {
                desk.key();
                open = desk.status();
            }
            desk.close();
            for beside in [true, false] {
                assert_eq!(at(&desk.resume(&target), "revision/digest"), at(&open, "revision/digest"));
                let kept = everything(&target);
                let copy = home.work.join(format!("{name}-copy-{turns}-{beside}"));
                let args = [("session", path(&copy)), ("confirm", Value::Bool(true)), ("open", Value::Bool(!beside))];
                let after = desk.row("session.practice", json::object(args)).unwrap();
                let entered = matches!(after.get("practice"), Some(Value::Object(_)));
                assert_eq!((at(&after, "revision/digest"), entered), (at(&open, "revision/digest"), !beside));
                assert_eq!(everything(&target), kept, "{name} after {turns} turns");
                assert!(!copy.join("active").exists());
                desk.close();
                let copied = desk.resume(&copy);
                for same in ["revision/digest", "protection"] {
                    assert_eq!(at(&copied, same), at(&open, same), "{name} after {turns} turns: {same}");
                }
                // Practice ends where it began, and goes on.
                assert_eq!(at(&copied, "mechanical/undo"), &Value::Null);
                if name == "linear" {
                    desk.key();
                    assert_ne!(at(&desk.status(), "revision/digest"), at(&open, "revision/digest"));
                }
                desk.close();
            }
        }
    }
}

/// N2: a window that goes away stops its import and waits until nothing is left of it.
#[test]
fn the_end_of_the_window_ends_its_import() {
    let home = Home::new();
    let (source, target) = (home.legacy("old", legacy!("linear")), home.work.join("new"));
    for step in [ImportStep::Copied, ImportStep::Published] {
        let desk = Desk::new();
        let hand = Hand::at(&desk, step);
        desk.starts(&source, &target);
        hand.stands();
        drop(desk);
        assert!(!target.exists());
        home.clean();
    }
}

/// A measured run, which has no solve of the program open, is not disturbed by a look or an import.
#[test]
fn a_measured_run_imports_nothing() {
    let home = Home::new();
    let desk = Desk::new();
    let source = home.legacy("old", legacy!("fresh"));
    let (run, menu) = (home.work.join("run"), repo().join("research/jumbling/fixtures/wj-I_a.json"));
    let (run, menu) = (run.to_str().unwrap(), menu.to_str().unwrap());
    let (at_run, at_menu, none) = (run.as_ptr(), menu.as_ptr(), ptr::null());
    desk.ok(unsafe { m6h_open_session(desk.0, 0, at_run, run.len(), at_menu, menu.len(), none, 0, ptr::null_mut()) });
    desk.start(ask(&source, &home.work.join("new"))).unwrap_err();
    let request = json::object([("source", path(&source))]).canonical();
    assert_ne!(unsafe { m6h_import_look(desk.0, request.as_ptr(), request.len()) }, M6H_OK);
    assert_eq!((at(&desk.state(), "look"), at(&desk.state(), "import")), (&Value::Null, &Value::Null));
}

/// A request that is not one is refused at the call, without a number.
#[test]
fn a_request_has_its_form() {
    let home = Home::new();
    let desk = Desk::new();
    let source = home.legacy("old", legacy!("fresh"));
    let target = home.work.join("new");
    let good = ask(&source, &target);
    for bad in [
        json::object([("menu", menu())]),
        with(good.clone(), "source", text("old")),
        with(good.clone(), "again", text("yes")),
        with(good.clone(), "confirm", Value::Bool(true)),
        with(good.clone(), "session", Value::Null),
        json::object([("source", path(&source)), ("session", path(&target))]),
    ] {
        desk.start(bad.clone()).expect_err(&bad.canonical());
    }
    assert_eq!(at(&desk.state(), "import"), &Value::Null);
    assert_eq!(desk.stop(1), (false, Some("m6h:job.not_live".into())));
    assert!(!target.exists());
}
