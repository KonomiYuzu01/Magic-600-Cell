#![forbid(unsafe_code)]
//! What the frame's thread asks of the store takes as long for a solve of a hundred thousand steps as for one of ten: the
//! rest is a worker's (K2, wiring round 2). The host's `long_solves.rs` counts the bytes of both.
//!
//! What must never happen:
//! - a reader on another thread meets a step that was made after it took the history, or the session waits for it
//!   ([`a_shared_history_stays_as_it_was_while_the_session_goes_on`]);
//! - it meets a step whose fate nobody knows ([`a_shared_history_leaves_out_what_may_not_have_landed`]);
//! - a session is taken over whose journal is not the one that was read, whoever changed it and however it looks from
//!   outside ([`a_journal_that_changed_after_the_last_look_is_not_taken_over`],
//!   [`a_journal_that_changed_before_the_last_look_is_refused_there`]);
//! - its lock is let go on the way, or is another's by then ([`the_lock_is_held_from_the_reading_on`],
//!   [`a_lock_that_was_taken_away_is_noticed`]);
//! - what was looked at earlier makes the taking over cut or remove more or less than it did
//!   ([`a_torn_end_is_cut_as_it_was_looked_at`], [`only_the_leftovers_go`]).

mod common;

use std::fs::{self, File, FileTimes, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

use c600_command::{code, CommandLayer, Error, Fate, History, Secret, Shell, Status, Store, Table};
use c600_kernel::json::{self, Value};
use c600_kernel::ProtectedSet;
use c600_session::command_store::{PendingOpen, SessionDisk};
use c600_session::disk::{Fault, FsDisk, MemDisk};
use c600_session::{journal, JournalStore};

/// A session of three steps. The shortest durable step: one orbit is protected.
fn three_steps() -> History {
    let (kernel, secret) = (common::kernel(), Secret::fixed([7; 32]));
    let store = JournalStore::create(Box::new(MemDisk::new())).unwrap();
    let start = kernel.solved();
    let mut layer = CommandLayer::new(kernel, Table::h08(), secret.clone(), store, "s", start, ProtectedSet::none());
    let mut shell = Shell::new(secret, "solver");
    for orbit in 1..=3 {
        let args = json::object([("orbits", Value::Array(vec![Value::Int(orbit)])), ("confirm", Value::Bool(true))]);
        let receipt = shell.invoke(&mut layer, "protection.orbit.set", args).unwrap();
        assert!(matches!(receipt.status, Status::Completed(_)), "{:?}", receipt.status);
    }
    let history = layer.store().history_reader().history().unwrap();
    assert_eq!(history.transactions.len(), 3);
    history
}

/// Never: a reader on another thread meets a step that was made after it took the history, or one whose fate nobody knows;
/// and never: the session waits for that reader.
#[test]
fn a_shared_history_stays_as_it_was_while_the_session_goes_on() {
    let whole = three_steps();
    let mut store = JournalStore::create(Box::new(MemDisk::new())).unwrap();
    let reader = store.history_reader();
    assert_eq!(reader.shared().unwrap_err().code, code::UNKNOWN_SESSION);
    assert_eq!(store.begin(&whole.genesis), Fate::Durable);
    assert_eq!(store.begin_epoch(1), Fate::Durable);
    assert_eq!(store.transact(&whole.transactions[0]), Fate::Durable);
    let first = reader.shared().unwrap();
    // The session goes on in the middle of the reader's walk, on this one thread: a walk that held it would never end.
    for (at, action) in first.actions.iter().enumerate() {
        assert_eq!((at, action), (0, &whole.transactions[0]));
        assert_eq!(store.transact(&whole.transactions[1]), Fate::Durable);
        assert_eq!(store.begin_epoch(2), Fate::Durable);
    }
    assert_eq!((first.actions.len(), first.epochs.as_slice()), (1, &[1][..]));
    let second = reader.shared().unwrap();
    assert!(second.actions.iter().eq(&whole.transactions[..2]) && *second.genesis == whole.genesis);
    assert_eq!(second.epochs.as_slice(), [1, 2]);
    // Nothing was copied for the second reader either.
    assert!(std::ptr::eq(&first.actions[0], &second.actions[0]));
}

/// Never: a history with an action whose fate nobody knows, or a journal that is read again on the thread that asks.
#[test]
fn a_shared_history_leaves_out_what_may_not_have_landed() {
    let whole = three_steps();
    for fault in [Fault::Partial(9), Fault::Persisted] {
        let disk = MemDisk::new();
        let mut store = JournalStore::create(Box::new(disk.clone())).unwrap();
        assert_eq!(store.begin(&whole.genesis), Fate::Durable);
        assert_eq!(store.transact(&whole.transactions[0]), Fate::Durable);
        // The write and, where that is tried, its being taken back.
        (0..4).for_each(|later| disk.fail_write(disk.writes() + later, fault));
        assert_eq!(store.transact(&whole.transactions[1]), Fate::Unknown, "{fault:?}");
        let shared = store.history_reader().shared().unwrap();
        assert!(shared.actions.iter().eq(&whole.transactions[..1]), "{fault:?}");
    }
}

// ---------- The last look at a journal, and the taking over ----------

struct Folder(PathBuf);
impl Folder {
    /// A session of two steps.
    fn new(name: &str) -> Folder {
        let at = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("look-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&at);
        let whole = three_steps();
        let mut store = JournalStore::create(Box::new(FsDisk::new(&at).unwrap())).unwrap();
        assert_eq!(store.begin(&whole.genesis), Fate::Durable);
        assert_eq!(store.begin_epoch(1), Fate::Durable);
        for step in &whole.transactions[..2] {
            assert_eq!(store.transact(step), Fate::Durable);
        }
        Folder(at)
    }
    fn journal(&self) -> PathBuf {
        self.0.join("journal")
    }
    fn bytes(&self) -> Vec<u8> {
        fs::read(self.journal()).unwrap()
    }
    /// What the worker does before its last look: the session is read and replayed, and its second epoch waits.
    fn replayed(&self) -> PendingOpen {
        let pending = SessionDisk::existing(&self.0).unwrap().read_once(true).unwrap().prepare();
        let mut store = JournalStore::open_pending(pending.clone()).unwrap();
        assert_eq!(store.begin_epoch(2), Fate::Durable);
        pending
    }
    fn locked(&self) -> bool {
        match SessionDisk::existing(&self.0) {
            Ok(_) => false,
            Err(error) => {
                assert_eq!(error.code, "KN4:busy.session_locked", "{error:?}");
                true
            }
        }
    }
}
impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn epoch(n: i64) -> Vec<u8> {
    let record = json::object([("record", Value::String("command_epoch".into())), ("epoch", Value::Int(n))]);
    journal::frame(record.canonical().as_bytes())
}

/// What another program does to a journal.
type Change = fn(&Path) -> io::Result<()>;

/// A change of one byte in the last frame, and the file's time as it was.
fn edited(at: &Path) -> io::Result<()> {
    let (mut bytes, time) = (fs::read(at)?, fs::metadata(at)?.modified()?);
    let last = bytes.len() - 20;
    bytes[last] ^= 1;
    fs::write(at, bytes)?;
    File::options().write(true).open(at)?.set_times(FileTimes::new().set_modified(time))
}

const CHANGES: [(&str, Change); 6] = [
    ("a frame more", |at| OpenOptions::new().append(true).open(at)?.write_all(&epoch(9))),
    ("a part of a frame more", |at| OpenOptions::new().append(true).open(at)?.write_all(&epoch(9)[..7])),
    ("as long and as old as before", edited),
    ("a frame less", |at| {
        let bytes = fs::read(at)?;
        let scan = journal::scan(&bytes);
        let last = journal::frame(scan.payloads.last().unwrap()).len();
        OpenOptions::new().write(true).open(at)?.set_len((bytes.len() - last) as u64)
    }),
    ("another file, as long and as old", |at| {
        let other = at.with_file_name("other");
        fs::copy(at, &other)?;
        let time = fs::metadata(at)?.modified()?;
        edited(&other)?;
        File::options().write(true).open(&other)?.set_times(FileTimes::new().set_modified(time))?;
        fs::rename(other, at)
    }),
    ("no file", |at| fs::remove_file(at)),
];

/// Never: a session is taken over whose journal another program changed after the last look at it, or its bytes are not left as
/// that program wrote them. Where the system lets nobody at the file meanwhile, as Windows does, no change happens.
#[test]
fn a_journal_that_changed_after_the_last_look_is_not_taken_over() {
    let mut happened = 0;
    for (name, change) in CHANGES {
        let folder = Folder::new("after");
        let pending = folder.replayed();
        pending.look().unwrap();
        pending.still().unwrap();
        if change(&folder.journal()).is_err() {
            pending.still().unwrap();
            continue;
        }
        happened += 1;
        let changed = fs::read(folder.journal()).ok();
        let refused = |told: Result<(), Error>| assert!(told.is_err(), "{name}");
        refused(pending.still());
        refused(pending.clone().accept(2));
        refused(pending.accept(2));
        assert_eq!(fs::read(folder.journal()).ok(), changed, "{name}");
    }
    assert!(happened == 0 || happened == CHANGES.len(), "{happened} changes");
}

/// Never: a change between the reading and the last look goes unseen.
#[test]
fn a_journal_that_changed_before_the_last_look_is_refused_there() {
    for (name, change) in CHANGES {
        let folder = Folder::new("before");
        let pending = folder.replayed();
        change(&folder.journal()).unwrap();
        assert!(pending.look().is_err(), "{name}");
        assert!(pending.accept(2).is_err(), "{name}");
    }
}

/// What only touched the file is no change: what it holds decides then, and the second epoch stands behind it once.
#[test]
fn a_journal_that_was_only_touched_is_taken_over() {
    let touch: [Change; 3] = [
        |_| Ok(()),
        |at| File::options().write(true).open(at)?.set_times(FileTimes::new().set_modified(SystemTime::now())),
        |at| fs::write(at, fs::read(at)?),
    ];
    for (n, touch) in touch.into_iter().enumerate() {
        let folder = Folder::new("touched");
        let (before, pending) = (folder.bytes(), folder.replayed());
        // A later write has a later time than the one that was looked at, on a clock that stands still for some milliseconds too.
        let start = Instant::now();
        pending.look().unwrap();
        assert!(start.elapsed() >= Duration::from_millis(20));
        let _ = touch(&folder.journal());
        pending.still().unwrap();
        pending.accept(2).unwrap();
        assert!(folder.bytes() == [before, epoch(2)].concat(), "{n}");
    }
}

/// Never: another program gets the session between the reading and the taking over, or after it.
#[test]
fn the_lock_is_held_from_the_reading_on() {
    let folder = Folder::new("held");
    assert!(!folder.locked());
    let pending = folder.replayed();
    assert!(folder.locked());
    pending.look().unwrap();
    assert!(folder.locked());
    pending.still().unwrap();
    pending.clone().accept(2).unwrap();
    assert!(folder.locked());
    drop(pending);
    assert!(!folder.locked());
}

/// Never: a session is taken over whose lock file was taken away, so that somebody else may have it. Windows lets nobody take it
/// away.
#[test]
fn a_lock_that_was_taken_away_is_noticed() {
    for again in [false, true] {
        for looked in [false, true] {
            let folder = Folder::new("lost");
            let (before, pending, lock) = (folder.bytes(), folder.replayed(), folder.0.join("lock"));
            if looked {
                pending.look().unwrap();
            }
            if fs::remove_file(&lock).is_err() {
                assert!(folder.locked());
                continue;
            }
            if again {
                File::create(&lock).unwrap();
            }
            let other = again.then(|| SessionDisk::existing(&folder.0).unwrap());
            let told = if looked { pending.still().and_then(|()| pending.accept(2)) } else { pending.look() };
            assert_eq!(told.unwrap_err().code, "KN4:busy.session_locked", "{again} {looked}");
            assert!(folder.bytes() == before);
            drop(other);
        }
    }
}

/// Never: an end that a stop tore is cut elsewhere than where the last look saw it, or stays.
#[test]
fn a_torn_end_is_cut_as_it_was_looked_at() {
    let folder = Folder::new("torn");
    let before = folder.bytes();
    let torn = [before.as_slice(), &epoch(9)[..7]].concat();
    fs::write(folder.journal(), &torn).unwrap();
    let pending = folder.replayed();
    pending.look().unwrap();
    pending.still().unwrap();
    assert!(folder.bytes() == torn, "nothing is cut before the session is taken over");
    let mut cut = false;
    pending.accept_with_cut(2, &mut cut).unwrap();
    assert!(cut && folder.bytes() == [before, epoch(2)].concat());
}

/// Never: a file goes that is no leftover of this program, or a leftover stays because it was looked for earlier.
#[test]
fn only_the_leftovers_go() {
    let folder = Folder::new("leftovers");
    let (old, name) = (SystemTime::now() - Duration::from_secs(3_600), "c600-0123456789abcdef.tmp");
    fs::create_dir_all(folder.0.join("saves")).unwrap();
    let made = |at: PathBuf, time: SystemTime| {
        let file = File::create(&at).unwrap();
        file.set_times(FileTimes::new().set_modified(time)).unwrap();
        at
    };
    let gone = ["", "objects", "saves"].map(|part| made(folder.0.join(part).join(name), old));
    let stays =
        [("objects/c600-mine.tmp", old), ("saves/notes.tmp", old), ("c600-fedcba9876543210.tmp", SystemTime::now())];
    let stays = stays.map(|(name, time)| made(folder.0.join(name), time));
    let pending = folder.replayed();
    pending.look().unwrap();
    assert!(gone.iter().all(|at| at.is_file()), "nothing goes before the session is taken over");
    pending.accept(2).unwrap();
    assert!(gone.iter().all(|at| !at.exists()) && stays.iter().all(|at| at.is_file()));
}
