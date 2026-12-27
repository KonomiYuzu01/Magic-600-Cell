//! K2 gap 25 (draft): marked places and returns on the disk. What must never happen on a crash, each with its test here;
//! `c600-command`'s `checkpoints.rs` has the cases of the layer.
//!
//! - A mark stands in the list and its state is missing, or is another one. A state without a mark is harmless.
//! - Half a return: the solve is where it was, or at the mark, and a return that was answered is at the mark.
//! - The place that the solver returned from is lost: undo leads to it, also after a kill.
//! - A state that was damaged later, or that a backup has not, keeps the solver from a mark: the journal alone decides.

mod common;

use std::fs;
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;

use c600_command::{
    code, draft_args, CommandLayer, Direction, HeadlessFrames, Provenance, Receipt, Secret, Shell, Status, Table,
};
use c600_digest::sha256_hex;
use c600_kernel::json::{object, Value};
use c600_kernel::ProtectedSet;
use c600_session::command_store::SessionDisk;
use c600_session::disk::{Disk, Fault, FsDisk, MemDisk};
use c600_session::persist::backup::{Backup, Fs};
use c600_session::JournalStore;

const SAVE: &str = "session.checkpoint.save";
const RESTORE: &str = "session.checkpoint.restore";

mod timer;

fn text(s: &str) -> Value {
    Value::String(s.to_owned())
}

struct Reader;

impl Provenance for Reader {
    fn check(&self, _: &[u8]) -> Result<(), c600_command::Error> {
        Ok(())
    }
    fn admit(&self, _: &[u8]) -> Result<(), c600_command::Error> {
        Ok(())
    }
}

fn secret() -> Secret {
    Secret::fixed([7; 32])
}

struct Solve {
    layer: CommandLayer<JournalStore>,
    shell: Shell,
    frames: HeadlessFrames,
}

fn at(name: &str) -> Value {
    object([("record", text(&format!("checkpoint/{name}"))), ("version", Value::Int(1))])
}

impl Solve {
    fn new(disk: Box<dyn Disk>) -> Solve {
        let k = common::kernel();
        let store = JournalStore::create(disk).unwrap();
        Solve::over(CommandLayer::new(k.clone(), Table::h08(), secret(), store, "s", k.solved(), ProtectedSet::none()))
    }

    fn open(disk: Box<dyn Disk>) -> Solve {
        let store = JournalStore::open(disk).unwrap();
        Solve::over(CommandLayer::open(common::kernel(), Table::h08(), secret(), store).unwrap())
    }

    fn over(mut layer: CommandLayer<JournalStore>) -> Solve {
        assert_eq!(layer.recovery(), None);
        layer.set_provenance(Box::new(Reader));
        Solve { layer, shell: Shell::new(secret(), "solver"), frames: HeadlessFrames::new() }
    }

    fn press(&mut self, row: &str, args: Value) -> Receipt {
        self.shell.invoke(&mut self.layer, row, args).unwrap()
    }

    fn turn(&mut self, letters: &[i64]) {
        let moves = Value::Array(letters.iter().copied().map(Value::Int).collect());
        let word = Value::Array(vec![object([("kind", text("word")), ("moves", moves)])]);
        let Status::Running(id) = self.press("operation.preview", draft_args(&word)).status else { panic!() };
        self.layer.run_jobs();
        self.frames.present(&mut self.shell, &mut self.layer, id).unwrap();
        assert!(landed(&self.press("operation.execute", object([("preview", Value::Int(id as i64))]))));
    }

    fn save(&mut self, name: &str) -> Receipt {
        let revision = self.layer.revision().to_json();
        self.press(SAVE, object([("name", text(name)), ("revision", revision)]))
    }

    fn go(&mut self, name: &str) -> Receipt {
        self.press(RESTORE, object([("checkpoint", at(name)), ("confirm", Value::Bool(true))]))
    }

    fn undo(&mut self) {
        let hint = self.layer.undo_hint(Direction::Undo).unwrap();
        assert!(landed(&self.press("session.undo", object([("hint", hint.to_json())]))));
    }

    fn digest(&self) -> String {
        self.layer.revision().digest.clone()
    }

    /// The digest of the state after `entry`, as the history shows it.
    fn seen(&mut self, entry: i64) -> String {
        let revision = self.layer.revision();
        let (session, epoch) = (text(&revision.session), Value::Int(revision.epoch as i64));
        let read = object([("session", session), ("epoch", epoch), ("entry", Value::Int(entry))]);
        self.layer.history_state(&read).unwrap().digest().to_owned()
    }

    /// The marks and the state that each names.
    fn marks(&self) -> Vec<(String, String)> {
        let page = self.layer.checkpoints(None, 50).unwrap();
        let field = |mark: &Value, name: &str| mark.get(name).and_then(Value::as_str).unwrap().to_owned();
        let marks = page.get("marks").and_then(Value::as_array).unwrap();
        marks.iter().map(|mark| (field(mark, "name"), field(mark, "state"))).collect()
    }
}

fn landed(receipt: &Receipt) -> bool {
    matches!(receipt.status, Status::Committed(_) | Status::Completed(_))
}

/// Whether the disk holds the labels whose digest is `state`, as a session's start state.
fn holds(disk: &MemDisk, state: &str) -> bool {
    disk.durable(&format!("objects/{state}"))
        .is_some_and(|bytes| bytes.len() == 259_800 * 4 && sha256_hex(&bytes) == state)
}

struct Temp(PathBuf);

impl Temp {
    fn new(name: &str) -> Temp {
        let folder =
            std::env::current_exe().unwrap().parent().unwrap().join(format!("test-{name}-{}", std::process::id()));
        fs::create_dir(&folder).unwrap();
        Temp(folder)
    }
}

impl Drop for Temp {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}

/// The disk of a solve with two turns, and how many writes made it.
fn prepared() -> (MemDisk, Solve, u64) {
    let disk = MemDisk::new();
    let mut f = Solve::new(Box::new(disk.clone()));
    f.turn(&[1, 2]);
    f.turn(&[3]);
    let writes = disk.writes();
    (disk, f, writes)
}

/// Never: a mark in the list whose state is missing or another one, wherever the power goes.
#[test]
fn a_kill_at_any_write_of_a_save_leaves_the_mark_with_its_state_or_no_mark() {
    let (disk, mut f, before) = prepared();
    assert!(landed(&f.save("here")));
    let writes = disk.writes() - before;
    assert!(writes >= 4, "the state and its sync, the entry and its sync: {writes}");
    let mut seen = Vec::new();
    for fault in [None, Some(Fault::Error), Some(Fault::Partial(7)), Some(Fault::Persisted)] {
        for lost in 0..=writes {
            let (disk, mut f, before) = prepared();
            let here = f.digest();
            match fault {
                None => disk.fail_from(before + lost),
                Some(fault) => disk.fail_write(before + lost, fault),
            }
            let answered = landed(&f.save("here"));
            drop(f);
            disk.heal();
            disk.crash();
            let mut f = Solve::open(Box::new(disk.clone()));
            let marks = f.marks();
            assert_eq!(f.digest(), here, "{fault:?} {lost}: a save moves nothing");
            assert!(!answered || marks.len() == 1, "{fault:?} {lost}: an answered mark is lost");
            for (name, state) in &marks {
                assert_eq!((&**name, state), ("here", &here), "{fault:?} {lost}");
                assert!(holds(&disk, state), "{fault:?} {lost}: a mark without its state");
            }
            seen.push((answered, marks.len(), holds(&disk, &here)));
            // What stood on the disk before does not stand in the way of the next save.
            if marks.is_empty() {
                assert!(landed(&f.save("here")), "{fault:?} {lost}");
                assert!(holds(&disk, &here), "{fault:?} {lost}");
            }
        }
    }
    assert!(seen.contains(&(false, 0, false)) && seen.contains(&(false, 0, true)) && seen.contains(&(true, 1, true)));
}

/// Never: half a return, or a lost place, wherever the power goes; and nothing returns by itself after it.
#[test]
fn a_kill_at_any_write_of_a_return_leaves_one_of_the_two_places() {
    let marked = || {
        let (disk, mut f, _) = prepared();
        let there = f.digest();
        assert!(landed(&f.save("there")));
        f.turn(&[5, 6]);
        let (here, before) = (f.digest(), disk.writes());
        (disk, f, before, here, there)
    };
    let (disk, mut f, before, ..) = marked();
    assert!(landed(&f.go("there")));
    let writes = disk.writes() - before;
    let mut seen = Vec::new();
    for fault in [None, Some(Fault::Error), Some(Fault::Partial(7)), Some(Fault::Persisted)] {
        for lost in 0..=writes {
            let (disk, mut f, before, here, there) = marked();
            match fault {
                None => disk.fail_from(before + lost),
                Some(fault) => disk.fail_write(before + lost, fault),
            }
            let receipt = f.go("there");
            let (answered, unknown) = (landed(&receipt), receipt.status == Status::UnknownOutcome);
            assert_eq!(f.digest() == there, answered, "{fault:?} {lost}: the layer moves with a durable entry only");
            if unknown {
                assert_eq!(f.layer.recovery().map(|error| error.code), Some(code::COMMIT_FATE));
                assert!(!landed(&f.go("there")), "{fault:?} {lost}: a second return on an unknown one");
            }
            drop(f);
            disk.heal();
            disk.crash();
            let mut f = Solve::open(Box::new(disk.clone()));
            let stood = f.digest();
            assert!(stood == here || stood == there, "{fault:?} {lost}: another place");
            assert!(!answered || stood == there, "{fault:?} {lost}: an answered return is lost");
            if stood == there {
                f.undo();
            }
            assert_eq!(f.digest(), here, "{fault:?} {lost}: the place that was left");
            assert_eq!(f.marks().len(), 1);
            seen.push((answered, unknown, stood == there));
        }
    }
    assert!(seen.contains(&(false, false, false)) && seen.contains(&(true, false, true)), "{seen:?}");
}

/// Never: a state that was damaged, or that a backup has not, takes a mark from the solver or leads them elsewhere.
#[test]
fn the_journal_leads_to_a_mark_whatever_became_of_its_state() {
    // The last one is a whole state, but that of the solve's start.
    let start = common::kernel().solved().labels().iter().flat_map(|label| label.to_le_bytes()).collect();
    for damage in [vec![0; 259_800 * 4], b"cut".to_vec(), start] {
        let (disk, mut f, _) = prepared();
        let there = f.digest();
        assert!(landed(&f.save("there")));
        f.turn(&[5, 6]);
        drop(f);
        disk.end_holder();
        disk.overwrite(&format!("objects/{there}"), &damage);
        let mut f = Solve::open(Box::new(disk.clone()));
        assert_eq!(f.marks(), [("there".to_owned(), there.clone())]);
        assert_eq!(f.seen(2), there);
        assert!(landed(&f.go("there")));
        assert_eq!(f.digest(), there);
        // The next mark in this state has it whole again.
        assert!(!holds(&disk, &there) && landed(&f.save("again")) && holds(&disk, &there));
    }

    let tmp = Temp::new("marks");
    let mut f = Solve::new(Box::new(FsDisk::new(&tmp.0.join("first")).unwrap()));
    f.turn(&[1, 2]);
    let there = f.digest();
    assert!(landed(&f.save("there")));
    f.turn(&[5, 6]);
    let here = f.digest();
    assert!(landed(&f.go("there")));
    f.undo();
    let (k, fs_disk, run) = (common::kernel(), Fs::default(), AtomicBool::new(false));
    let backup = Backup::new(&k, None, &fs_disk);
    let (zip, folder) = (tmp.0.join("backup.zip"), tmp.0.join("restored"));
    backup.write(&f.layer.store().history_reader(), &tmp.0.join("first"), &zip, &mut |_| {}, &run).unwrap();
    fs::create_dir(&folder).unwrap();
    backup.unpack(&zip, &folder, &mut |_| {}, &run).unwrap();
    let store = JournalStore::open_pending(SessionDisk::existing(&folder).unwrap().prepare()).unwrap();
    let mut restored = Solve::over(CommandLayer::open(k, Table::h08(), secret(), store).unwrap());
    assert_eq!((restored.digest(), restored.marks()), (here, f.marks()));
    // A restored solve is read until the host accepts it, so the way back is only asked for here.
    let page = restored.layer.checkpoints(None, 1).unwrap();
    let way = page.get("marks").and_then(Value::as_array).unwrap()[0].get("return").cloned().unwrap();
    assert_eq!(way.get("turns"), Some(&Value::Int(2)), "{way:?}");
    assert_eq!(restored.seen(1), there);
}
