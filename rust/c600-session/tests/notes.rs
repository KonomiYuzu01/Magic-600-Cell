#![forbid(unsafe_code)]
//! The notes of time and origin beside the journal (P4, part 2). They decide nothing: whatever stands in the file, the
//! session opens as its journal says, and an action whose note does not fit is an action without a note.
//!
//! What must never happen (K2 P9):
//! - an action that gets no note is waited for, or passes for one whose time is known
//!   ([`an_action_that_gets_no_note_is_waited_for_no_longer`]);
//! - a stop of a strict opening is heard later than one entry, or it or a history that does not replay whole leaves a layer
//!   or a byte behind ([`a_strict_opening_is_whole_or_leaves_nothing`]).

mod common;

use std::io;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use c600_command::{code, CommandLayer, Error, Fate, Secret, Shell, Status, Store, Table};
use c600_digest::sha256_hex;
use c600_kernel::json::{self, Value};
use c600_kernel::ProtectedSet;
use c600_session::command_store::SessionDisk;
use c600_session::disk::{Disk, Fault, FsDisk, MemDisk};
use c600_session::{journal, JournalStore, HANDED, NOTES};

const ACTION: &str = "command_action";

fn noon() -> SystemTime {
    UNIX_EPOCH + Duration::from_secs(1_798_196_584)
}

/// The arguments of the shortest durable action: `orbit` alone is protected.
fn protect(orbit: i64) -> Value {
    json::object([("orbits", Value::Array(vec![Value::Int(orbit)])), ("confirm", Value::Bool(true))])
}

struct Session {
    disk: MemDisk,
    layer: CommandLayer<JournalStore>,
    shell: Shell,
}

impl Session {
    fn over(disk: &MemDisk, store: JournalStore, open: bool) -> Session {
        let secret = Secret::fixed([7; 32]);
        let (kernel, table) = (common::kernel(), Table::h08());
        let mut layer = match open {
            true => CommandLayer::open(kernel, table, secret.clone(), store).unwrap(),
            false => CommandLayer::new(
                kernel.clone(),
                table,
                secret.clone(),
                store,
                "s",
                kernel.solved(),
                ProtectedSet::none(),
            ),
        };
        assert!(layer.recovery().is_none(), "{:?}", layer.recovery());
        layer.set_wall_clock(noon);
        Session { disk: disk.clone(), layer, shell: Shell::new(secret, "solver") }
    }

    /// A new session with `n` durable actions, each a step of the draft.
    fn new(n: i64) -> Session {
        let disk = MemDisk::new();
        let mut session = Session::over(&disk, JournalStore::create(Box::new(disk.clone())).unwrap(), false);
        (1..=n).for_each(|letter| session.act(letter));
        session
    }

    /// Writes the turn `letter` into the draft: a step of the desk's history, whose entries have the notes' times.
    fn act(&mut self, letter: i64) {
        let word = json::object([("text", Value::String(format!("word[{letter}]")))]);
        let args = json::object([("phase", Value::String("Core".into())), ("word", word)]);
        let receipt = self.shell.invoke(&mut self.layer, "operation.phase.edit", args).unwrap();
        assert!(matches!(receipt.status, Status::Completed(_)), "{:?}", receipt.status);
    }

    /// The number of the write that appends the next action's note: an action writes its frame, syncs it and appends its
    /// note last.
    fn note_of_the_next(&self) -> u64 {
        let an_action = Session::new(2).disk.writes() - Session::new(1).disk.writes();
        assert!(an_action >= 3, "{an_action} writes");
        self.disk.writes() + an_action - 1
    }

    fn reopen(self) -> Session {
        let disk = self.disk.clone();
        drop(self);
        Session::over(&disk, JournalStore::open(Box::new(disk.clone())).unwrap(), true)
    }

    fn noted(&self) -> (Vec<i64>, i64) {
        noted(&self.layer)
    }
}

/// The orders of the entries that have a time, and how many could not be noted.
fn noted(layer: &CommandLayer<JournalStore>) -> (Vec<i64>, i64) {
    let request = json::object([
        ("history", Value::String("desk".into())),
        ("limit", Value::Int(100)),
        ("before", Value::Null),
        ("at", Value::Null),
    ]);
    let page = layer.history_page(&request).unwrap();
    let entries = page.get("entries").and_then(Value::as_array).unwrap();
    let noted = entries.iter().filter(|e| e.get("utc") != Some(&Value::Null));
    let mut orders: Vec<i64> = noted.map(|e| e.get("entry").and_then(Value::as_i64).unwrap()).collect();
    orders.sort_unstable();
    (orders, page.get("unrecorded").and_then(|u| u.get("entries")).and_then(Value::as_i64).unwrap_or(0))
}

fn file(disk: &MemDisk) -> Option<String> {
    disk.clone().read(NOTES).unwrap().map(|bytes| String::from_utf8(bytes).unwrap())
}

/// The line that belongs to each action of the journal, computed from the journal's own frames.
fn lines(disk: &MemDisk) -> Vec<String> {
    let payloads = journal::scan(&disk.clone().read("journal").unwrap().unwrap()).payloads;
    let actions = payloads
        .into_iter()
        .filter(|payload| json::parse(payload).unwrap().get("record").and_then(Value::as_str) == Some(ACTION));
    let line = |(index, payload): (usize, Vec<u8>)| {
        let (digest, order) = (sha256_hex(&payload), index + 1);
        let origin = r#"{"kind":"workspace"}"#;
        format!(r#"{{"digest":"{digest}","order":{order},"origin":{origin},"utc":"2026-12-25T11:03:04Z","v":1}}"#)
            + "\n"
    };
    actions.enumerate().map(line).collect()
}

#[test]
fn each_durable_action_has_its_line_beside_the_journal_and_a_reopening_reads_it() {
    let session = Session::new(0);
    assert_eq!(file(&session.disk), None, "a new session has no notes");
    let mut session = Session::new(3);
    assert_eq!(file(&session.disk).unwrap(), lines(&session.disk).concat());
    let hint = session.layer.desk_hint(c600_command::Direction::Undo).unwrap().to_json();
    session
        .shell
        .invoke(&mut session.layer, "desk.undo", json::object([("hint", hint), ("confirm", Value::Bool(true))]))
        .unwrap();
    assert_eq!(file(&session.disk).unwrap(), lines(&session.disk).concat(), "an undo is an action too");
    assert_eq!(lines(&session.disk).len(), 4);
    let before = session.noted();
    let session = session.reopen();
    assert_eq!((session.noted(), before.1), (before, 0));
    assert_eq!(file(&session.disk).unwrap(), lines(&session.disk).concat(), "an opening writes no note");
}

#[test]
fn a_line_that_does_not_fit_the_journal_is_an_entry_without_a_note() {
    let session = Session::new(3);
    let disk = session.disk.clone();
    drop(session);
    let good = lines(&disk);
    let [a, b, c] = good.as_slice() else { panic!("three lines") };
    let foreign = b.replace(&b[11..75], &"0".repeat(64));
    let moved = b.replace(r#""order":2"#, r#""order":3"#);
    let long = b.replace(
        r#"{"kind":"workspace"}"#,
        &format!(r#"{{"document":"{}","kind":"script","source":"{}"}}"#, "x".repeat(4_096), "0".repeat(64)),
    );
    let loose = b.replace(r#","v":1"#, r#", "v":1"#);
    let other = b.replace("11:03:04", "12:00:00");
    for (name, bytes, noted) in [
        ("no file is needed", String::new(), vec![]),
        ("a missing line", [a.as_str(), c].concat(), vec![1, 3]),
        ("another order of lines", [c.as_str(), a, b].concat(), vec![1, 2, 3]),
        ("a cut last line", [a, &b[..40]].concat(), vec![1]),
        ("a cut line with a line after it", [a.as_str(), &b[..40], "\n", c].concat(), vec![1, 3]),
        ("a last line without its end", [a.as_str(), b.trim_end()].concat(), vec![1, 2]),
        ("a foreign line", [a.as_str(), &foreign, c].concat(), vec![1, 3]),
        ("a line of another entry", [a.as_str(), &moved, c].concat(), vec![1, 3]),
        ("a doubled line", [a.as_str(), b, b, c].concat(), vec![1, 3]),
        ("two lines for one entry", [a.as_str(), b, &other, c].concat(), vec![1, 3]),
        ("a line longer than 4 KiB", [a.as_str(), &long, c].concat(), vec![1, 3]),
        ("a line that is not canonical", [a.as_str(), &loose, c].concat(), vec![1, 3]),
        ("no notes at all", "\u{0}\u{1}\n[]\n{}\nnull\n\n".to_owned(), vec![]),
    ] {
        disk.overwrite(NOTES, bytes.as_bytes());
        let mut session = Session::over(&disk, JournalStore::open(Box::new(disk.clone())).unwrap(), true);
        assert_eq!(session.noted(), (noted.clone(), 0), "{name}");
        assert_eq!(session.layer.position().order, 3, "{name}");
        // The next note stands on a line of its own and is read again.
        session.act(9);
        let session = session.reopen();
        assert_eq!(session.noted().0, [noted, vec![4]].concat(), "{name}");
        drop(session);
        // The journal without the action of this turn, for the next one.
        let bytes = disk.clone().read("journal").unwrap().unwrap();
        let mut payloads = journal::scan(&bytes).payloads;
        while !json::parse(payloads.last().unwrap())
            .unwrap()
            .get("transaction")
            .is_some_and(|t| t.get("order") == Some(&Value::Int(3)))
        {
            payloads.pop();
        }
        disk.overwrite("journal", &payloads.iter().flat_map(|p| journal::frame(p)).collect::<Vec<_>>());
    }
    // A file that is no text is no damage either.
    disk.overwrite(NOTES, &[0xff, b'\n', 0xfe]);
    let session = Session::over(&disk, JournalStore::open(Box::new(disk.clone())).unwrap(), true);
    assert_eq!(session.noted(), (vec![], 0));
}

/// The file is read up to 4 KiB for each action of the journal and one more, so a file that something else let grow
/// costs an opening no more than that. What stands behind is not recorded.
#[test]
fn what_stands_behind_the_bound_of_the_file_is_not_recorded() {
    let session = Session::new(3);
    let disk = session.disk.clone();
    drop(session);
    let good = lines(&disk);
    let [a, b, c] = good.as_slice() else { panic!("three lines") };
    let bound = 4 * 4_096;
    let filled = |to: usize| [a.as_str(), b, &"x".repeat(to - 1 - a.len() - b.len()), "\n"].concat();
    for (name, bytes, noted) in [
        ("a line up to the bound", filled(bound - c.len()) + c, vec![1, 2, 3]),
        ("a line over the bound", filled(bound - c.len() + 2) + c, vec![1, 2]),
        ("a line behind the bound", filled(bound) + c, vec![1, 2]),
        ("a cut line behind the bound", filled(bound) + &c[..40], vec![1, 2]),
    ] {
        disk.overwrite(NOTES, bytes.as_bytes());
        let mut store = JournalStore::open(Box::new(disk.clone())).unwrap();
        let read = store.notes();
        assert_eq!(read.keys().copied().collect::<Vec<_>>(), noted, "{name}");
        // The next line does not join what stands at the end of the file, read or not.
        assert!(store.note(&read[&1]), "{name}");
        drop(store);
        assert_eq!(file(&disk).unwrap().lines().last(), Some(a.trim_end()), "{name}");
    }
}

/// A disk whose files beside the journal are too large to be read whole.
struct Grown(MemDisk);

impl Disk for Grown {
    fn read(&mut self, name: &str) -> io::Result<Option<Vec<u8>>> {
        assert!(![NOTES, HANDED].contains(&name), "the whole file is read");
        self.0.read(name)
    }
    fn read_start(&mut self, name: &str, limit: usize) -> io::Result<Option<Vec<u8>>> {
        self.0.read_start(name, limit)
    }
    fn append(&mut self, name: &str, bytes: &[u8]) -> io::Result<()> {
        self.0.append(name, bytes)
    }
    fn create(&mut self, name: &str, bytes: &[u8]) -> io::Result<()> {
        self.0.create(name, bytes)
    }
    fn truncate(&mut self, name: &str, len: u64) -> io::Result<()> {
        self.0.truncate(name, len)
    }
    fn sync(&mut self, name: &str) -> io::Result<()> {
        self.0.sync(name)
    }
    fn lock(&mut self) -> io::Result<()> {
        self.0.lock()
    }
}

/// The bound holds down to the disk of the session, through the layers that the host opens a session with.
#[test]
fn no_opening_reads_the_whole_file() {
    let session = Session::new(2);
    let disk = session.disk.clone();
    drop(session);
    let opened = |disk: &MemDisk| {
        let opening = SessionDisk::lock_disk(Box::new(Grown(disk.clone()))).unwrap().prepare();
        JournalStore::open(Box::new(opening)).unwrap()
    };
    let mut store = opened(&disk);
    assert_eq!((store.notes().len(), store.handed_out(99)), (2, Vec::new()), "no run handed out a word");
    assert!(!store.hand_out(b"first\n", false), "an opening that the host has not accepted writes nothing");
    drop(store);
    let writes = |lines: &[(&[u8], bool)]| {
        let mut store = JournalStore::open(Box::new(disk.clone())).unwrap();
        assert!(lines.iter().all(|&(line, anew)| store.hand_out(line, anew)));
    };
    writes(&[(b"first\n", false), (b"second\n", false)]);
    let mut store = opened(&disk);
    assert_eq!((store.handed_out(8), store.handed_out(99)), (b"first\nse".to_vec(), b"first\nsecond\n".to_vec()));
    drop(store);
    writes(&[(b"third\n", true)]);
    assert_eq!(opened(&disk).handed_out(99), b"third\n", "written anew");
}

/// A power cut takes the notes that the system had not written yet, and may cut the last one. The journal keeps every
/// action, and the next note starts a line of its own.
#[test]
fn a_crash_loses_notes_and_no_action() {
    for kept in [0, 1, 200, usize::MAX] {
        let session = Session::new(3);
        let disk = session.disk.clone();
        drop(session);
        let all = lines(&disk).concat();
        // The notes were never synced, so a cut can leave any part of them, or no file.
        disk.crash();
        assert_eq!(file(&disk), None);
        if kept > 0 {
            disk.overwrite(NOTES, &all.as_bytes()[..kept.min(all.len())]);
        }
        let mut session = Session::over(&disk, JournalStore::open(Box::new(disk.clone())).unwrap(), true);
        assert_eq!(session.layer.position().order, 3);
        let whole = all[..kept.min(all.len())].matches('\n').count() as i64;
        assert_eq!(session.noted(), ((1..=whole).collect(), 0));
        session.act(9);
        assert_eq!(session.reopen().noted(), ((1..=whole).chain([4]).collect(), 0));
    }
}

/// A frame that the journal loses leaves a line that fits nothing. The action that takes its order has its own.
#[test]
fn a_rolled_back_frame_leaves_a_line_that_fits_nothing() {
    let session = Session::new(3);
    let disk = session.disk.clone();
    drop(session);
    let mut bytes = disk.clone().read("journal").unwrap().unwrap();
    bytes.pop();
    disk.overwrite("journal", &bytes);
    let mut session = Session::over(&disk, JournalStore::open(Box::new(disk.clone())).unwrap(), true);
    assert_eq!((session.layer.position().order, session.noted()), (2, (vec![1, 2], 0)));
    session.act(9);
    assert_eq!(session.noted(), (vec![1, 2, 3], 0));
    assert_eq!(session.reopen().noted(), (vec![1, 2, 3], 0));
}

#[test]
fn a_note_that_fails_changes_no_answer_and_is_counted() {
    for fault in [Fault::Error, Fault::Partial(7), Fault::Partial(400), Fault::Persisted] {
        let mut session = Session::new(1);
        let note = session.note_of_the_next();
        session.disk.fail_write(note, fault);
        session.act(8);
        assert_eq!(session.disk.writes(), note + 1);
        assert_eq!(session.noted(), (vec![1], 1), "{fault:?}");
        assert!(session.layer.recovery().is_none());
        session.act(9);
        assert_eq!(session.noted(), (vec![1, 3], 1), "{fault:?}");
        let written = matches!(fault, Fault::Persisted | Fault::Partial(400));
        let noted = if written { vec![1, 2, 3] } else { vec![1, 3] };
        assert_eq!(session.reopen().noted(), (noted, 0), "{fault:?}");
    }
}

/// A session that is still being made takes no other file, so its first notes are held in memory and make one file.
#[test]
fn held_notes_are_the_file_that_the_disk_would_have_got() {
    let disk = MemDisk::new();
    let store = JournalStore::create(Box::new(disk.clone())).unwrap();
    store.hold_notes();
    let mut session = Session::over(&disk, store, false);
    session.act(1);
    session.act(2);
    assert_eq!(session.noted(), (vec![1, 2], 0));
    assert_eq!(file(&disk), None);
    let held = session.layer.store().held_notes();
    assert_eq!(String::from_utf8(held.clone()).unwrap(), lines(&disk).concat());
    drop(session);
    disk.overwrite(NOTES, &held);
    let mut session = Session::over(&disk, JournalStore::open(Box::new(disk.clone())).unwrap(), true);
    assert_eq!(session.noted(), (vec![1, 2], 0));
    session.act(3);
    assert_eq!(file(&disk).unwrap(), lines(&disk).concat());
    // No run of a program works in a session that is still being made, so no word is kept as handed out there.
    let disk = MemDisk::new();
    let mut store = JournalStore::create(Box::new(disk.clone())).unwrap();
    store.hold_notes();
    assert!(!store.hand_out(b"line\n", false));
    assert_eq!(disk.clone().read(HANDED).unwrap(), None);
}

/// The note of an action that the journal does not hold is refused, and nothing is written.
#[test]
fn only_an_action_of_the_journal_can_be_noted() {
    let session = Session::new(1);
    let disk = session.disk.clone();
    drop(session);
    let mut store = JournalStore::open(Box::new(disk.clone())).unwrap();
    let before = file(&disk);
    let mut note = store.notes().remove(&1).unwrap();
    note.order = 2;
    assert!(!store.note(&note));
    note.order = 0;
    assert!(!store.note(&note));
    assert_eq!(file(&disk), before);
}

/// The same on a folder, whose file a second opening reads as text, line by line.
#[test]
fn the_notes_stand_in_the_session_folder() {
    let folder = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("notes-{}", std::process::id()));
    std::fs::create_dir(&folder).unwrap();
    let secret = Secret::launch();
    let kernel = common::kernel();
    let store = JournalStore::create(Box::new(FsDisk::new(&folder).unwrap())).unwrap();
    let start = kernel.solved();
    let mut layer = CommandLayer::new(kernel, Table::h08(), secret.clone(), store, "s", start, ProtectedSet::none());
    let mut shell = Shell::new(secret, "solver");
    for orbit in [1, 2] {
        assert!(matches!(
            shell.invoke(&mut layer, "protection.orbit.set", protect(orbit)).unwrap().status,
            Status::Completed(_)
        ));
    }
    drop(layer);
    let text = std::fs::read_to_string(folder.join("notes")).unwrap();
    assert_eq!((text.lines().count(), text.ends_with('\n')), (2, true));
    for disk in [&mut FsDisk::new(&folder).unwrap() as &mut dyn Disk, &mut SessionDisk::read_only(&folder).unwrap()] {
        assert_eq!(disk.read_start(NOTES, 9).unwrap().as_deref(), Some(&text.as_bytes()[..9]));
        assert_eq!(disk.read_start(NOTES, 1 << 20).unwrap().as_deref(), Some(text.as_bytes()));
        assert_eq!(disk.read_start("none", 9).unwrap(), None);
    }
    let mut store = JournalStore::open(Box::new(FsDisk::new(&folder).unwrap())).unwrap();
    assert_eq!(store.notes().len(), 2);
    drop(store);
    // A name that is no file is an unreadable one: the session opens, and each later note is one that was not written.
    std::fs::remove_file(folder.join("notes")).unwrap();
    std::fs::create_dir(folder.join("notes")).unwrap();
    let store = JournalStore::open(Box::new(FsDisk::new(&folder).unwrap())).unwrap();
    let secret = Secret::launch();
    let mut layer = CommandLayer::open(common::kernel(), Table::h08(), secret.clone(), store).unwrap();
    let receipt = Shell::new(secret, "solver").invoke(&mut layer, "protection.orbit.set", protect(3)).unwrap();
    assert!(matches!(receipt.status, Status::Completed(_)), "{:?}", receipt.status);
    assert_eq!(noted(&layer), (vec![], 1));
    drop(layer);
    std::fs::remove_dir_all(&folder).unwrap();
}

#[test]
#[cfg_attr(debug_assertions, ignore = "10,000 notes measured in a release build")]
fn ten_thousand_notes_on_a_disk() {
    use std::time::Instant;
    let folder = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("notes-time-{}", std::process::id()));
    std::fs::create_dir(&folder).unwrap();
    let store = JournalStore::create(Box::new(FsDisk::new(&folder).unwrap())).unwrap();
    let (secret, kernel) = (Secret::launch(), common::kernel());
    let start = kernel.solved();
    let mut layer = CommandLayer::new(kernel, Table::h08(), secret.clone(), store, "s", start, ProtectedSet::none());
    let mut shell = Shell::new(secret, "solver");
    let actions = Instant::now();
    for orbit in 0..200 {
        shell.invoke(&mut layer, "protection.orbit.set", protect(orbit % 30)).unwrap();
    }
    println!("an action with its sync and its note: {:?}", actions.elapsed() / 200);
    drop(layer);
    let mut store = JournalStore::open(Box::new(FsDisk::new(&folder).unwrap())).unwrap();
    let note = store.notes().remove(&200).unwrap();
    let writes = Instant::now();
    for _ in 0..9_800 {
        assert!(store.note(&note));
    }
    println!("a note alone: {:?}", writes.elapsed() / 9_800);
    let read = Instant::now();
    assert_eq!(store.notes().len(), 199);
    println!("reading 10,000 lines: {:?}", read.elapsed());
    drop(store);
    std::fs::remove_dir_all(&folder).unwrap();
}

#[test]
fn an_action_that_gets_no_note_is_waited_for_no_longer() {
    let settled = |s: &Session| s.layer.store().history_reader().basis().map(|_| ());
    let mut session = Session::new(1);
    assert_eq!(settled(&session), Ok(()));
    // No note can hold a time before 1970, so the layer makes none.
    session.layer.set_wall_clock(|| UNIX_EPOCH - Duration::from_secs(1));
    session.act(8);
    assert_eq!(settled(&session), Ok(()), "a backup waits for a note that never comes");
    assert_eq!(session.noted(), (vec![1], 1), "no time is made up for it");
    // The disk refuses the next one.
    session.layer.set_wall_clock(noon);
    session.disk.fail_write(session.note_of_the_next(), Fault::Error);
    session.act(9);
    assert_eq!((settled(&session), session.noted()), (Ok(()), (vec![1], 2)));
    session.act(10);
    assert_eq!((settled(&session), session.noted()), (Ok(()), (vec![1, 4], 2)));
    let history = session.layer.store().history_reader().history().unwrap();
    assert_eq!(session.reopen().noted(), (vec![1, 4], 0));

    // A note that is still to come is waited for, and only its own action's word ends that.
    let mut store = JournalStore::create(Box::new(MemDisk::new())).unwrap();
    assert_eq!(store.begin(&history.genesis), Fate::Durable);
    let reader = store.history_reader();
    let waits = || reader.basis().map(|_| ()).unwrap_err().code;
    for action in &history.transactions[..2] {
        assert_eq!(store.transact(action), Fate::Durable);
        assert_eq!(waits(), code::LANE_FULL);
        store.no_note(action.order + 1);
        store.no_note(action.order - 1);
        assert_eq!(waits(), code::LANE_FULL);
        store.no_note(action.order);
        assert!(reader.basis().is_ok());
    }
}

#[test]
fn a_strict_opening_is_whole_or_leaves_nothing() {
    let session = Session::new(4);
    let disk = session.disk.clone();
    drop(session);
    let journal = |disk: &MemDisk| disk.clone().read("journal").unwrap().unwrap();
    type Opened = Result<CommandLayer<JournalStore>, Error>;
    let open = |disk: &MemDisk, goes_on: &mut dyn FnMut(usize, usize) -> bool| -> Opened {
        let store = JournalStore::open(Box::new(disk.clone())).unwrap();
        CommandLayer::open_strict(common::kernel(), Table::h08(), Secret::fixed([7; 32]), store, None, goes_on)
    };
    let before = journal(&disk);
    for stop in 0..=4 {
        let mut asked = Vec::new();
        let opened = open(&disk, &mut |done, of| {
            asked.push((done, of));
            done < stop
        });
        assert_eq!(opened.err().map(|e| e.code), Some(code::BY_USER), "stopped at {stop}");
        assert_eq!(asked, (0..=stop).map(|done| (done, 4)).collect::<Vec<_>>(), "it is heard before the next entry");
        assert_eq!(journal(&disk), before, "stopped at {stop}");
    }
    let layer = open(&disk, &mut |_, _| true).unwrap();
    assert_eq!((layer.position().order, layer.recovery()), (4, None));
    drop(layer);

    // A history with a hole opens as a recovery that shows what stands before it. A strict opening gives no layer.
    let mut payloads = journal::scan(&before).payloads;
    let hole = payloads.iter().position(|payload| {
        let order = json::parse(payload).unwrap().get("transaction").and_then(|t| t.get("order").cloned());
        order == Some(Value::Int(2))
    });
    payloads.remove(hole.unwrap());
    disk.overwrite("journal", &payloads.iter().flat_map(|payload| journal::frame(payload)).collect::<Vec<_>>());
    let before = journal(&disk);
    assert!(open(&disk, &mut |_, _| true).is_err());
    assert_eq!(journal(&disk), before);
    let store = JournalStore::open(Box::new(disk.clone())).unwrap();
    let layer = CommandLayer::open(common::kernel(), Table::h08(), Secret::fixed([7; 32]), store).unwrap();
    assert!(layer.recovery().is_some());
}
