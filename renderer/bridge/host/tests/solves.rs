//! The list of the user's solves over the C interface and the fake core (K2 gap package 18). `LOCALAPPDATA` is a folder of
//! this test for the whole process, so that no test ever looks at a real user's solves.

#[path = "../../tests/common/mod.rs"]
mod common;
mod last;

use std::collections::BTreeMap;
use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::ptr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use c600_kernel::json::{self, Value};
use c600_render::FakeCore;
use c600_session::journal::{frame, scan};
use c600_shell_host::lifecycle::m6h_lifecycle;
use c600_shell_host::solves::m6h_solve_list;
use c600_shell_host::*;
use common::{functions, support::SIZE, Shim};
use last::clock;

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..")
}

fn text(s: &str) -> Value {
    Value::String(s.into())
}

fn field<'a>(value: &'a Value, key: &str) -> &'a Value {
    value.get(key).unwrap_or_else(|| panic!("no `{key}` in {}", value.canonical()))
}

fn read(call: impl Fn(*mut u8, u32, &mut u32) -> i32) -> String {
    let mut size = 0;
    assert_eq!(call(ptr::null_mut(), 0, &mut size), M6H_E_INVALID_ARGUMENT);
    let mut bytes = vec![0; size as usize];
    assert_eq!(call(bytes.as_mut_ptr(), size, &mut size), M6H_OK);
    bytes.pop();
    String::from_utf8(bytes).unwrap()
}

/// The bytes that this thread read so far, from whatever file; 0 where the system does not say.
fn read_so_far() -> u64 {
    let told = fs::read_to_string("/proc/thread-self/io").unwrap_or_default();
    told.lines().find_map(|line| line.strip_prefix("rchar: ")?.parse().ok()).unwrap_or(0)
}

/// One host over an empty folder of solves. The folder is the process's, so one test has it at a time.
struct Desk {
    host: *mut ShellHost,
    shim: *mut Shim,
    root: PathBuf,
    looks: i64,
    /// `None` for a further window over the folder.
    _one: Option<MutexGuard<'static, ()>>,
}

impl Drop for Desk {
    fn drop(&mut self) {
        unsafe {
            m6h_destroy(self.host);
            drop(Box::from_raw(self.shim));
        }
        if self._one.is_some() {
            fs::remove_dir_all(self.root.ancestors().nth(2).unwrap()).unwrap();
        }
    }
}

/// A host with its fake core: one window of the program.
fn window() -> (*mut ShellHost, *mut Shim) {
    let shim = Box::into_raw(Box::new(Shim { fake: FakeCore::on_surface(SIZE), pad: 0 }));
    let assets = repo().join("assets");
    let assets = assets.to_str().unwrap();
    let mut host = ptr::null_mut();
    assert_eq!(unsafe { m6h_create(&functions(), shim.cast(), assets.as_ptr(), assets.len(), &mut host) }, M6H_OK);
    let camera = [0., 1., 0., 0., -1., 0., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1.];
    assert_eq!(unsafe { m6h_set_viewport(host, SIZE.0, SIZE.1) }, M6H_OK);
    assert_eq!(unsafe { m6h_set_camera(host, camera.as_ptr()) }, M6H_OK);
    (host, shim)
}

fn root() -> PathBuf {
    static HOME: OnceLock<PathBuf> = OnceLock::new();
    HOME.get_or_init(|| {
        let own = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("p18-{}", std::process::id()));
        // A program that a test starts looks at the solves of that test.
        let home = std::env::var_os("P18_HOME").map_or(own, PathBuf::from);
        for name in ["LOCALAPPDATA", "XDG_DATA_HOME"] {
            std::env::set_var(name, &home);
        }
        let root = c600_session::sessions_root().unwrap();
        assert!(root.starts_with(env!("CARGO_TARGET_TMPDIR")), "{}", root.display());
        root
    })
    .clone()
}

impl Desk {
    fn new() -> Desk {
        static ONE: Mutex<()> = Mutex::new(());
        let one = ONE.lock().unwrap_or_else(|held| held.into_inner());
        let root = root();
        if root.exists() {
            fs::remove_dir_all(&root).unwrap();
        }
        fs::create_dir_all(&root).unwrap();
        let (host, shim) = window();
        Desk { host, shim, root, looks: 0, _one: Some(one) }
    }

    fn error(&self) -> String {
        read(|b, n, s| unsafe { m6h_last_error(self.host, b, n, s) })
    }

    fn answer(&self) -> Value {
        json::parse(read(|b, n, s| unsafe { m6h_answer(self.host, b, n, s) }).as_bytes()).unwrap()
    }

    fn ask(&self, request: &str) -> Result<Value, (i32, String)> {
        match unsafe { m6h_solve_list(self.host, request.as_ptr(), request.len()) } {
            M6H_OK => Ok(self.answer()),
            code => Err((code, self.error())),
        }
    }

    /// The page from `from` of the look `look`, asked for as the window does: once in each frame.
    fn page(&self, look: i64, from: usize) -> Value {
        let (request, began) = (format!(r#"{{"look":{look},"from":{from}}}"#), Instant::now());
        loop {
            let answer = self.ask(&request).unwrap_or_else(|(code, why)| panic!("{code}: {why}"));
            assert_eq!(field(&answer, "look"), &Value::Int(look));
            if field(&answer, "status").as_str() == Some("ready") {
                return answer;
            }
            assert_eq!(field(&answer, "status").as_str(), Some("pending"));
            assert!(began.elapsed() < Duration::from_secs(60), "the list does not come");
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    /// The first page of a new look, by the name of each folder.
    fn look(&mut self) -> BTreeMap<String, Value> {
        self.looks += 1;
        let page = self.page(self.looks, 0);
        let solves = field(&page, "solves").as_array().unwrap();
        assert_eq!(field(&page, "total"), &Value::Int(solves.len() as i64));
        solves.iter().map(|solve| (name(solve), solve.clone())).collect()
    }

    fn row(&self, row: &str, args: Value) -> Value {
        self.lifecycle(json::object([("row", text(row)), ("args", args)]))
    }

    fn lifecycle(&self, request: Value) -> Value {
        let request = request.canonical();
        assert_eq!(unsafe { m6h_lifecycle(self.host, request.as_ptr(), request.len()) }, M6H_OK, "{}", self.error());
        self.answer()
    }

    /// A new solve that names no folder: it goes to the user's own.
    fn create(&self, puzzle: &str) -> PathBuf {
        let made = self.row(
            "session.new",
            json::object([("puzzle", text(puzzle)), ("menu", menu()), ("confirm", Value::Bool(true))]),
        );
        let folder = PathBuf::from(field(&made, "folder").as_str().unwrap());
        for object in fs::read_dir(folder.join("objects")).unwrap().map(|entry| entry.unwrap()) {
            fs::copy(object.path(), objects().join(object.file_name())).unwrap();
        }
        folder
    }

    fn close(&self) {
        let mut pass = 0;
        assert_eq!(unsafe { m6h_close_session(self.host, 0, &mut pass) }, M6H_OK, "{}", self.error());
        assert_eq!(pass, 1);
    }

    /// A folder that looks as a closed solve does, with this journal.
    fn put(&self, name: &str, journal: &[u8]) -> PathBuf {
        put(&self.root, name, journal)
    }
}

/// Where the objects of the solves are kept that a test made, for the folders that [`put`] makes.
fn objects() -> PathBuf {
    let folder = root().parent().unwrap().join("kept-objects");
    fs::create_dir_all(&folder).unwrap();
    folder
}

fn put(root: &Path, name: &str, journal: &[u8]) -> PathBuf {
    let folder = root.join(name);
    fs::create_dir_all(folder.join("objects")).unwrap();
    // The objects of every solve that this process made.
    for object in fs::read_dir(objects()).unwrap().map(|entry| entry.unwrap()) {
        fs::copy(object.path(), folder.join("objects").join(object.file_name())).unwrap();
    }
    fs::write(folder.join("lock"), b"").unwrap();
    fs::write(folder.join("journal"), journal).unwrap();
    folder
}

fn menu() -> Value {
    text(repo().join("research/jumbling/fixtures/wj-I_a.json").to_str().unwrap())
}

fn name(solve: &Value) -> String {
    let folder = Path::new(field(solve, "folder").as_str().unwrap());
    folder.file_name().unwrap().to_str().unwrap().to_owned()
}

fn why(solve: &Value) -> Option<&str> {
    field(solve, "why").as_str()
}

/// `journal` with `change` made in its first record.
fn changed(journal: &[u8], change: impl Fn(&mut BTreeMap<String, Value>)) -> Vec<u8> {
    let payloads = scan(journal).payloads;
    let Value::Object(mut first) = json::parse(&payloads[0]).unwrap() else { panic!("no record") };
    change(&mut first);
    let first = frame(Value::Object(first).canonical().as_bytes());
    first.into_iter().chain(payloads[1..].iter().flat_map(|payload| frame(payload))).collect()
}

/// Every name in the folder with its bytes and its times.
fn everything(folder: &Path) -> BTreeMap<PathBuf, (Vec<u8>, SystemTime)> {
    let mut found = BTreeMap::new();
    for entry in fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        let about = path.symlink_metadata().unwrap();
        let bytes = if about.is_file() { fs::read(&path).unwrap() } else { Vec::new() };
        if about.is_dir() {
            found.extend(everything(&path));
        }
        found.insert(path, (bytes, about.modified().unwrap()));
    }
    found
}

fn written(folder: &Path, seconds: u64) {
    let journal = File::options().write(true).open(folder.join("journal")).unwrap();
    journal.set_modified(UNIX_EPOCH + Duration::from_secs(seconds)).unwrap();
}

/// Never 1: a look takes no lock, writes nothing, puts nothing back, cuts no torn journal and accepts no epoch.
#[test]
fn a_look_changes_no_solve_and_takes_no_lock() {
    let mut desk = Desk::new();
    let made = desk.create("jumble-off");
    desk.close();
    let whole = fs::read(made.join("journal")).unwrap();
    // The last step was cut by a power loss.
    let torn = [whole.as_slice(), &frame(b"{}")[..20]].concat();
    desk.put("torn", &torn);
    // Something took the lock file away.
    fs::remove_file(desk.put("bare", &whole).join("lock")).unwrap();
    let before = everything(&desk.root);

    // Another program opens the solve again and again meanwhile. No look may ever stand in its way.
    let (stop, lock) = (Arc::new(AtomicBool::new(false)), made.join("lock"));
    let ends = Arc::clone(&stop);
    let other = std::thread::spawn(move || {
        let (mut taken, mut refused) = (0, 0);
        while !ends.load(Ordering::SeqCst) {
            match c600_platform::open_lock_file(&lock, false).map(|file| file.try_lock()) {
                Ok(Ok(())) => taken += 1,
                _ => refused += 1,
            }
            // Linux lets a lock go a moment late once in some million turns, also where nobody looks at the file.
            std::thread::sleep(Duration::from_micros(50));
        }
        (taken, refused)
    });
    for _ in 0..200 {
        assert_eq!(desk.look().len(), 3);
    }
    stop.store(true, Ordering::SeqCst);
    let (taken, refused) = other.join().unwrap();
    assert!(taken > 200, "the other program had {taken} turns");
    assert_eq!(refused, 0, "a look held the lock of a solve");
    let after = everything(&desk.root);
    let names = |all: &BTreeMap<PathBuf, _>| all.keys().cloned().collect::<Vec<_>>();
    assert_eq!(names(&after), names(&before), "a look made or removed a file");
    assert!(after == before, "a look wrote to a solve");
}

/// P3.30: how a solve stands is what the host wrote beside the journal at the close, and a note of another journal says nothing.
#[test]
fn how_a_solve_stands_is_known_by_the_note_of_just_its_journal() {
    let mut desk = Desk::new();
    let made = desk.create("jumble-off");
    let own = made.file_name().unwrap().to_str().unwrap().to_owned();
    desk.close();
    // It began at home, so it was never solved.
    let closed = desk.look();
    assert_eq!(field(&closed[&own], "stands").canonical(), r#"{"after":null,"finished":false,"line":null,"name":null}"#);

    let whole = fs::read(made.join("journal")).unwrap();
    let note = fs::read_to_string(made.join("stands.json")).unwrap();
    let on = note.replace(
        r#"{"after":null,"finished":false,"line":null,"name":null}"#,
        r#"{"after":96,"finished":true,"line":118,"name":"other corner"}"#,
    );
    assert_ne!(on, note);
    let put = |name: &str, journal: &[u8], note: Option<&str>| {
        let folder = desk.put(name, journal);
        note.iter().for_each(|note| fs::write(folder.join("stands.json"), note).unwrap());
    };
    put("on another line", &whole, Some(&on));
    put("none", &whole, None);
    put("half", &whole, Some(&on[..on.len() / 2]));
    put("newer", &whole, Some(&on.replace(r#""version":1"#, r#""version":2"#)));
    put("older journal", &[&whole[..], &frame(b"{}")].concat(), Some(&on));
    put("other", &changed(&whole, |first| drop(first.insert("session".into(), text("another")))), Some(&on));
    let listed = desk.look();
    let stands = |name: &str| field(&listed[name], "stands").canonical();
    assert_eq!(stands("on another line"), r#"{"after":96,"finished":true,"line":118,"name":"other corner"}"#);
    for name in ["none", "half", "newer", "older journal", "other"] {
        assert_eq!(stands(name), "null", "{name}");
    }

    // The solve goes on: until the next close or the next look at its record, nobody knows.
    let open = json::object([("session", text(made.to_str().unwrap())), ("menu", menu())]);
    desk.row("session.resume", open);
    let (read, journal) = (r#"{"read":"solve.record","solve":1}"#, made.join("journal"));
    let asked = || unsafe { c600_shell_host::readings::m6h_solve_read(desk.host, read.as_ptr(), read.len()) };
    let code = asked();
    assert_eq!(code, M6H_OK, "{}", desk.error());
    let size = format!(r#""journal":{}"#, journal.metadata().unwrap().len());
    assert!(fs::read_to_string(made.join("stands.json")).unwrap().contains(&size), "the record was read and nothing says so");
    desk.close();
}

/// Never 2: a solve that is damaged, unfinished or newer stays in the list with its reason, beside the others.
#[test]
fn a_solve_that_does_not_read_stays_in_the_list_with_its_reason() {
    let mut desk = Desk::new();
    let standard = desk.create("jumble-off");
    let jumbling = desk.create("jumble-on");
    desk.close();
    let whole = fs::read(standard.join("journal")).unwrap();
    let mut flipped = whole.clone();
    flipped[20] ^= 1;
    desk.put("damaged", &flipped);
    desk.put("empty", b"");
    desk.put("cut", &whole[..30]);
    // In the second record: the host opens a solve whose last step is torn, and none with a wrong byte.
    let second = frame(&scan(&whole).payloads[0]).len();
    desk.put("cut later", &whole[..second + 30]);
    let mut flipped = whole.clone();
    flipped[second + 20] ^= 1;
    desk.put("damaged later", &flipped);
    desk.put("newer", &changed(&whole, |first| drop(first.insert("format".into(), text("c600-command-journal-9")))));
    // A record that only a newer version knows, behind a start that this one reads.
    let later = frame(br#"{"record":"command_later"}"#);
    desk.put("newer later", &[&whole[..], &later].concat());
    desk.put("research", &changed(&whole, |first| drop(first.insert("profile".into(), text("research")))));
    fs::remove_file(desk.put("bare", &whole).join("journal")).unwrap();
    fs::write(desk.put("marked", &whole).join("unfinished"), b"").unwrap();
    desk.put(".begun.123-4.new", &whole);
    // What is no folder is no solve.
    fs::write(desk.root.join("last.json"), b"{}").unwrap();

    let listed = desk.look();
    let reasons: BTreeMap<&str, Option<&str>> =
        listed.iter().map(|(name, solve)| (name.as_str(), why(solve))).collect();
    let expected = [
        (standard.file_name().unwrap().to_str().unwrap(), None),
        (jumbling.file_name().unwrap().to_str().unwrap(), None),
        ("damaged", Some("damaged")),
        ("empty", Some("damaged")),
        ("cut", Some("damaged")),
        ("cut later", None),
        ("damaged later", Some("damaged")),
        ("newer", Some("version")),
        ("newer later", Some("version")),
        ("research", Some("other")),
        ("bare", Some("missing")),
        ("marked", Some("unfinished")),
        (".begun.123-4.new", Some("unfinished")),
    ];
    assert_eq!(reasons, expected.into_iter().collect());
    let puzzle = |folder: &Path| field(&listed[folder.file_name().unwrap().to_str().unwrap()], "puzzle").as_str();
    assert_eq!((puzzle(&standard), puzzle(&jumbling)), (Some("jumble-off"), Some("jumble-on")));
}

/// Never 4: an entry says what was looked at and nothing else: no state, no progress and no "finished".
#[test]
fn an_entry_says_only_what_was_looked_at() {
    let mut desk = Desk::new();
    let made = desk.create("jumble-off");
    desk.close();
    written(&made, 1_800_000_000);
    let whole = fs::read(made.join("journal")).unwrap();
    let listed = desk.look();
    let solve = &listed[made.file_name().unwrap().to_str().unwrap()];
    let expected = json::object([
        ("folder", text(made.to_str().unwrap())),
        ("written", Value::Int(1_800_000_000_000)),
        ("size", Value::Int(whole.len() as i64)),
        ("practice", Value::Bool(false)),
        ("puzzle", text("jumble-off")),
        ("open", if cfg!(windows) { Value::Bool(false) } else { Value::Null }),
        ("why", Value::Null),
        ("checked", Value::Bool(true)),
        ("whole", Value::Null),
        // The close noted it: a solve that began at home is none that was solved.
        (
            "stands",
            json::object([
                ("finished", Value::Bool(false)),
                ("line", Value::Null),
                ("name", Value::Null),
                ("after", Value::Null),
            ]),
        ),
    ]);
    assert_eq!(solve.canonical(), expected.canonical());
}

/// K2 W12: a solve that is damaged behind its first records is marked in the list with the steps that are whole, and the
/// solver's yes to its sentence makes a new solve of them, which the list has beside the old one. Nothing of the old one
/// changes. A solve of which no step is whole has no such sentence, and an open one is not read.
#[test]
fn a_damaged_solve_says_how_far_it_is_whole_and_comes_back() {
    let mut desk = Desk::new();
    let made = desk.create("jumble-off");
    let own = made.file_name().unwrap().to_str().unwrap().to_owned();
    for _ in 0..3 {
        let session = field(&desk.lifecycle(json::object([])), "session").clone();
        desk.row("session.reset", json::object([("session", session), ("confirm", Value::Bool(true))]));
    }
    if cfg!(windows) {
        assert_eq!(field(&desk.look()[&own], "checked"), &Value::Bool(false), "an open solve was read");
    }
    desk.close();
    let journal = fs::read(made.join("journal")).unwrap();
    let steps: Vec<usize> = {
        let (mut at, mut steps) = (0, Vec::new());
        for payload in scan(&journal).payloads {
            if json::parse(&payload).unwrap().get("transaction").is_some() {
                steps.push(at);
            }
            at += frame(&payload).len();
        }
        steps
    };
    let damage = |step: usize| {
        let mut damaged = journal.clone();
        damaged[steps[step - 1] + 60] ^= 1;
        fs::write(made.join("journal"), damaged).unwrap();
    };
    damage(1);
    let listed = desk.look();
    assert_eq!((why(&listed[&own]), field(&listed[&own], "whole")), (Some("damaged"), &Value::Null));

    let (kept, lost) = (steps.len() - 2, 2);
    damage(kept + 1);
    let before = everything(&made);
    let listed = desk.look();
    let solve = &listed[&own];
    let whole = field(solve, "whole");
    let says = format!("The solve is whole up to step {kept}. The {lost} steps after it do not read and are lost.");
    let expected = json::object([
        ("steps", Value::Int(kept as i64)),
        ("lost", Value::Int(lost)),
        ("least", Value::Bool(false)),
        ("says", text(&says)),
    ]);
    assert_eq!((why(solve), whole.canonical()), (Some("damaged"), expected.canonical()));
    // The question about it has the same from that look, and reads no journal on the thread that asks.
    let inspect = json::object([("inspect", field(solve, "folder").clone()), ("whole", Value::Bool(true))]);
    let from = read_so_far();
    let told = desk.lifecycle(inspect);
    let spent = read_so_far() - from;
    assert_eq!(field(&told, "whole").canonical(), expected.canonical());
    assert!(spent * 10 < journal.len() as u64, "{spent} bytes are read, of a journal of {}", journal.len());
    for more in ["", "-2"] {
        let yes = [
            ("from", field(solve, "folder").clone()),
            ("steps", field(whole, "steps").clone()),
            ("confirm", Value::Bool(true)),
            ("menu", menu()),
        ];
        let answer = desk.row("session.rescue", json::object(yes));
        let new = made.with_file_name(format!("{own}-rescued{more}"));
        assert_eq!(field(&answer, "folder"), &text(new.to_str().unwrap()));
        assert_eq!(field(field(&answer, "rescued"), "says"), &text(&says));
        desk.close();
        let listed = desk.look();
        assert_eq!(why(&listed[new.file_name().unwrap().to_str().unwrap()]), None);
        assert_eq!(why(&listed[&own]), Some("damaged"));
        assert!(everything(&made) == before, "the damaged solve changed");
    }
}

/// K2 W12: one page reads so many bytes of journals whole and no more, the newest first, and says of each whether it did.
#[test]
fn a_page_reads_whole_journals_only_up_to_its_bound() {
    let mut desk = Desk::new();
    let made = desk.create("jumble-off");
    desk.close();
    let whole = fs::read(made.join("journal")).unwrap();
    fs::remove_dir_all(&made).unwrap();
    // A wrong byte behind the whole records, and then as much as a long solve has.
    for (name, size, since) in [("newest", 40 << 20, 3), ("long", 40 << 20, 2), ("short", 0, 1)] {
        let folder = desk.put(name, &[&whole[..], b"no frame"].concat());
        if size > 0 {
            File::options().write(true).open(folder.join("journal")).unwrap().set_len(size).unwrap();
        }
        written(&folder, 1_700_000_000 + since);
    }
    let listed = desk.look();
    let of = |name: &str| (field(&listed[name], "checked") == &Value::Bool(true), why(&listed[name]));
    assert_eq!(of("newest"), (true, Some("damaged")));
    assert_eq!(of("long"), (false, None));
    assert_eq!(of("short"), (true, Some("damaged")));
}

/// A solve that is open anywhere is marked so, and the mark goes with its lock. A practice copy is known by its journal.
#[test]
fn a_solve_that_is_open_somewhere_is_marked() {
    let mut desk = Desk::new();
    let made = desk.create("jumble-off");
    let own = made.file_name().unwrap().to_str().unwrap().to_owned();
    let other = desk.put("other", &fs::read(made.join("journal")).unwrap());
    let copy = json::object([
        ("session", text(&format!("{}-practice-1", made.display()))),
        ("menu", menu()),
        ("open", Value::Bool(false)),
        ("confirm", Value::Bool(true)),
    ]);
    desk.row("session.practice", copy);
    let held = c600_platform::open_lock_file(&other.join("lock"), false).unwrap();
    held.try_lock().unwrap();
    let open = |listed: &BTreeMap<String, Value>, name: &str| field(&listed[name], "open") == &Value::Bool(true);
    let listed = desk.look();
    assert_eq!((open(&listed, &own), open(&listed, "other")), (true, true));
    let copies: Vec<_> = listed.iter().filter(|(_, solve)| field(solve, "practice") == &Value::Bool(true)).collect();
    assert_eq!(copies.iter().map(|(name, _)| name.as_str()).collect::<Vec<_>>(), [format!("{own}-practice-1")]);
    held.unlock().unwrap();
    desk.close();
    let listed = desk.look();
    assert_eq!((open(&listed, &own), open(&listed, "other")), (false, false));
}

/// Makes `link` lead to the folder `target`: a junction on Windows, which needs no right.
fn lead(link: &Path, target: &Path) {
    #[cfg(windows)]
    {
        // `mklink` reads a `/` in a path as a switch.
        let plain = [link, target].map(|path| path.components().collect::<PathBuf>());
        let made = std::process::Command::new("cmd").args(["/D", "/C", "mklink", "/J"]).args(plain).output().unwrap();
        assert!(made.status.success(), "{}", String::from_utf8_lossy(&made.stderr));
    }
    #[cfg(not(windows))]
    std::os::unix::fs::symlink(target, link).unwrap();
}

/// Never 5: no other folder is read, no link in this one is followed, and no path leaves but in the answer.
#[test]
fn only_the_folder_of_the_solves_is_read() {
    let mut desk = Desk::new();
    let made = desk.create("jumble-off");
    desk.close();
    let whole = fs::read(made.join("journal")).unwrap();
    let outside = desk.root.parent().unwrap().join("outside");
    let solve = put(&outside, "theirs", &whole);
    lead(&desk.root.join("linked"), &solve);
    // A folder of its own whose journal is a folder's link.
    let within = desk.put("within", &whole);
    fs::remove_file(within.join("journal")).unwrap();
    lead(&within.join("journal"), &solve);

    let listed = desk.look();
    let reasons: Vec<_> =
        ["linked", "within"].iter().map(|name| (why(&listed[*name]), field(&listed[*name], "puzzle"))).collect();
    assert_eq!(reasons, [(Some("link"), &Value::Null), (Some("link"), &Value::Null)]);

    // Nobody names a folder to look at.
    let folder = outside.to_str().unwrap().replace('\\', "\\\\");
    for request in [
        format!(r#"{{"look":9,"from":0,"folder":"{folder}"}}"#),
        format!(r#"{{"look":"{folder}","from":0}}"#),
        folder.clone(),
        String::new(),
        r#"{"look":9}"#.to_owned(),
        r#"{"look":9,"from":-1}"#.to_owned(),
    ] {
        let (code, words) = desk.ask(&request).expect_err(&request);
        assert_eq!(code, M6H_E_INVALID_ARGUMENT, "{request}");
        assert!(!words.contains("outside") && !words.contains("Sessions"), "{words}");
    }
    // A folder that cannot be listed says why, and not where it is.
    fs::remove_dir(desk.root.join("linked")).unwrap();
    fs::remove_dir(within.join("journal")).unwrap();
    fs::remove_dir_all(&desk.root).unwrap();
    fs::write(&desk.root, b"no folder").unwrap();
    let refused = loop {
        match desk.ask(r#"{"look":10,"from":0}"#) {
            Ok(answer) => assert_eq!(field(&answer, "status").as_str(), Some("pending")),
            Err(refused) => break refused,
        }
    };
    assert_eq!(refused.0, M6H_E_SESSION);
    assert!(!refused.1.contains("Sessions") && !refused.1.contains('\\'), "{}", refused.1);
    // A user without a solve has no folder yet, and the look makes none.
    fs::remove_file(&desk.root).unwrap();
    assert!(desk.look().is_empty());
    assert!(!desk.root.exists());
    fs::create_dir(&desk.root).unwrap();
    fs::remove_dir_all(&outside).unwrap();
}

/// Never 6: the frame only asks. The pages of one look hold together, the newest solve first and the practice copies last.
#[test]
fn five_hundred_solves_come_in_pages_and_hold_up_no_frame() {
    five_hundred(None);
}

/// The same with journals of 50 MB each, which an NTFS disk gives without writing them.
#[test]
#[ignore = "takes 25 GB of the disk for a moment"]
fn five_hundred_long_solves_come_as_fast() {
    five_hundred(Some(50_000_000));
}

fn five_hundred(long: Option<u64>) {
    let desk = Desk::new();
    let made = desk.create("jumble-off");
    desk.close();
    let whole = fs::read(made.join("journal")).unwrap();
    fs::remove_dir_all(&made).unwrap();
    let copy = |n: u64| n % 10 == 3;
    let named = |n: u64| if copy(n) { format!("s{}-practice-{}", n - 1, n) } else { format!("s{n}") };
    for n in 0..500 {
        let folder = desk.put(&named(n), &whole);
        if let Some(size) = long {
            File::options().write(true).open(folder.join("journal")).unwrap().set_len(size).unwrap();
        }
        written(&folder, 1_700_000_000 + (n * 7919) % 500);
    }
    let mut expected: Vec<u64> = (0..500).collect();
    expected.sort_by_key(|&n| (copy(n), std::cmp::Reverse((n * 7919) % 500)));

    // The page that is asked for next is held before the folder is looked at, so a call that looked itself, or waited for
    // the look, would wait until its gate runs out.
    let held: Arc<Mutex<Option<clock::GatePass>>> = Arc::default();
    let holds = Arc::clone(&held);
    // SAFETY: a live handle between two calls.
    unsafe { &mut *desk.host }.watch_solves(Some(Arc::new(move || {
        let pass = holds.lock().unwrap().take();
        pass.iter().for_each(clock::GatePass::block);
    })));
    let (mut names, began) = (Vec::new(), Instant::now());
    while names.len() < 500 {
        let request = format!(r#"{{"look":1,"from":{}}}"#, names.len());
        let ready = |answer: &Value| field(answer, "status").as_str() == Some("ready");
        let (gate, pass) = clock::Gate::new();
        *held.lock().unwrap() = Some(pass);
        for call in 0..3 {
            let answer = gate.check_call("a call waited for the look", || desk.ask(&request).unwrap());
            assert!(!ready(&answer), "call {call} had the page before the folder was looked at");
            gate.wait_arrived("the look at the folder");
        }
        gate.release("a call waited for the look");
        let page = clock::wait_until("the page", || {
            let answer = desk.ask(&request).unwrap();
            if ready(&answer) {
                Ok(answer)
            } else {
                Err(answer.canonical())
            }
        });
        assert_eq!((field(&page, "total"), field(&page, "from")), (&Value::Int(500), &Value::Int(names.len() as i64)));
        let solves = field(&page, "solves").as_array().unwrap();
        assert_eq!(solves.len(), 50);
        names.extend(solves.iter().map(name));
        if names.len() == 50 {
            println!("the first page came after {:?}", began.elapsed());
            // What changes on the disk meanwhile moves no entry of this look.
            desk.put("late", &whole);
        }
    }
    println!("500 solves in {:?}", began.elapsed());
    assert_eq!(names, expected.iter().map(|&n| named(n)).collect::<Vec<_>>());
}
