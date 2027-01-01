//! The tree of a solve on the disk (ADR-D01.15 and .16, revision 7; P3-H): what must never happen when the power goes, and
//! what a backup must keep. `c600-command`'s `goals.rs` and `branches.rs` have the cases of the layer.
//!
//! - An act stands by half after a kill at any write of it: a goal that began beside one that is still open, for one.
//! - An act that was answered is gone, or one that nobody answered for comes again by itself.
//! - A backup leads to another tree, or its check refuses one that the program made.

mod common;

use std::fs;
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;

use c600_command::{
    draft_args, CommandLayer, Direction, HeadlessFrames, Provenance, Receipt, Secret, Shell, Status, Table,
};
use c600_kernel::json::{object, Value};
use c600_kernel::ProtectedSet;
use c600_session::command_store::SessionDisk;
use c600_session::disk::{Disk, Fault, FsDisk, MemDisk};
use c600_session::persist::backup::{Backup, Fs};
use c600_session::JournalStore;

fn text(s: &str) -> Value {
    Value::String(s.to_owned())
}

fn number(n: u64) -> Value {
    Value::Int(n as i64)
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

fn landed(receipt: &Receipt) -> bool {
    matches!(receipt.status, Status::Committed(_) | Status::Completed(_))
}

fn goal(n: u64, version: u64) -> (&'static str, Value) {
    ("goal", object([("record", text(&format!("goal/{n}"))), ("version", number(version))]))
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

    fn done(&mut self, row: &str, args: Value) {
        let receipt = self.press(row, args);
        assert!(landed(&receipt), "{row}: {:?}", receipt.status);
    }

    fn turn(&mut self, letters: &[i64]) {
        let moves = Value::Array(letters.iter().copied().map(Value::Int).collect());
        let word = Value::Array(vec![object([("kind", text("word")), ("moves", moves)])]);
        let Status::Running(id) = self.press("operation.preview", draft_args(&word)).status else { panic!() };
        self.layer.run_jobs();
        self.frames.present(&mut self.shell, &mut self.layer, id).unwrap();
        self.done("operation.execute", object([("preview", number(id))]));
    }

    fn undo(&mut self) {
        let hint = self.layer.undo_hint(Direction::Undo).unwrap();
        self.done("session.undo", object([("hint", hint.to_json())]));
    }

    fn go(&mut self, to: u64) {
        let receipt = go(self, to);
        assert!(landed(&receipt), "{:?}", receipt.status);
    }

    /// The state, the journal's length and all that the tree says.
    fn stands(&self) -> (String, u64, String) {
        let told = self.layer.solve_tree(&object([])).unwrap().canonical();
        (self.layer.revision().digest.clone(), self.layer.position().order, told)
    }
}

fn go(f: &mut Solve, to: u64) -> Receipt {
    f.press("session.branch.select", object([("confirm", Value::Bool(true)), ("head", number(to))]))
}

fn of(line: u64) -> (&'static str, Value) {
    ("line", number(line))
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

/// An act of the tree: what stands before it, and the press that makes it.
type Act = (&'static str, fn(&mut Solve), fn(&mut Solve) -> Receipt);

/// Every act of the tree, each in a solve where it does all that it can do.
fn acts() -> Vec<Act> {
    fn begun(f: &mut Solve) {
        f.turn(&[1, 2]);
        f.done("solve.goal.begin", object([("name", text("ring"))]));
        f.turn(&[3]);
    }
    /// Two lines, the first from step 1 to step 2 and the other, 3, from there to step 4, where the solver is.
    fn parted(f: &mut Solve) {
        f.turn(&[1, 2]);
        f.turn(&[3]);
        f.done("session.branch.open", object([("at", number(1)), ("name", text("another way"))]));
        f.turn(&[4]);
    }
    vec![
        ("a goal that ends another", begun, |f| {
            f.press("solve.goal.begin", object([("name", text("next")), ("done", text("when it is closed"))]))
        }),
        ("a goal's name", begun, |f| f.press("solve.goal.name", object([goal(1, 1), ("name", text("outer"))]))),
        ("a goal's end", begun, |f| f.press("solve.goal.end", object([goal(1, 1)]))),
        ("a line that opens", begun, |f| f.press("session.branch.open", object([("at", number(1))]))),
        ("a line that opens with a name", begun, |f| {
            f.press("session.branch.open", object([("at", number(1)), ("name", text("another way"))]))
        }),
        ("a way to another line", parted, |f| go(f, 2)),
        ("a line that is taken", parted, |f| f.press("session.branch.take", object([of(3)]))),
        ("a line's name", parted, |f| f.press("session.branch.name", object([of(3), ("name", text("the way"))]))),
        (
            "a line that is dropped",
            |f| {
                parted(f);
                f.go(2);
            },
            |f| f.press("session.branch.drop", object([of(3), ("on", Value::Bool(true))])),
        ),
    ]
}

/// Never: half an act, an act that was answered and is gone, or one that comes again by itself, wherever the power goes.
#[test]
fn a_kill_at_any_write_of_an_act_leaves_it_whole_or_not_at_all() {
    for (name, before, act) in acts() {
        let prepared = || {
            let disk = MemDisk::new();
            let mut f = Solve::new(Box::new(disk.clone()));
            before(&mut f);
            let writes = disk.writes();
            (disk, f, writes)
        };
        let (disk, mut f, start) = prepared();
        let old = f.stands();
        let receipt = act(&mut f);
        assert!(landed(&receipt), "{name}: {:?}", receipt.status);
        let (new, writes) = (f.stands(), disk.writes() - start);
        assert!(writes >= 2, "{name}: the entry and its sync: {writes}");
        assert_eq!(new.1, old.1 + 1, "{name}: one act is one action");
        let mut seen = Vec::new();
        for fault in [None, Some(Fault::Error), Some(Fault::Partial(7)), Some(Fault::Persisted)] {
            for lost in 0..=writes {
                let (disk, mut f, start) = prepared();
                match fault {
                    None => disk.fail_from(start + lost),
                    Some(fault) => disk.fail_write(start + lost, fault),
                }
                let answered = landed(&act(&mut f));
                assert_eq!(f.stands() == new, answered, "{name}, {fault:?} {lost}: what the layer says before the end");
                drop(f);
                disk.heal();
                disk.crash();
                let mut f = Solve::open(Box::new(disk.clone()));
                let stands = f.stands();
                assert!(stands == old || stands == new, "{name}, {fault:?} {lost}: half an act: {stands:?}");
                assert!(!answered || stands == new, "{name}, {fault:?} {lost}: an answered act is lost");
                if stands == old {
                    assert!(landed(&act(&mut f)), "{name}, {fault:?} {lost}: the act can be made again");
                    assert_eq!(f.stands(), new, "{name}, {fault:?} {lost}");
                }
                seen.push((answered, stands == new));
            }
        }
        assert!(seen.contains(&(false, false)) && seen.contains(&(true, true)), "{name}: {seen:?}");
    }
}

/// Never: a backup that the check refuses, or that leads to another tree.
#[test]
fn a_backup_brings_the_whole_tree_back() {
    let tmp = Temp::new("tree");
    let mut f = Solve::new(Box::new(FsDisk::new(&tmp.0.join("first")).unwrap()));
    f.turn(&[1, 2]);
    for (_, _, act) in acts() {
        f.done("solve.goal.begin", object([("name", text("ring"))]));
        f.turn(&[3]);
        f.turn(&[4]);
        f.undo();
        act(&mut f);
        f.turn(&[5]);
    }
    // Two lines more, of which one is dropped, and the solver on a third, which does not stand.
    let left = f.layer.position().order;
    f.done("session.branch.open", object([("at", number(1)), ("name", text("dropped"))]));
    f.turn(&[6]);
    f.go(left);
    f.done("session.branch.drop", object([of(left + 1), ("on", Value::Bool(true))]));
    f.done("session.branch.open", object([("at", number(1))]));
    f.turn(&[7, 8]);
    let (k, fs_disk, run) = (common::kernel(), Fs::default(), AtomicBool::new(false));
    let backup = Backup::new(&k, None, &fs_disk);
    let (zip, folder) = (tmp.0.join("backup.zip"), tmp.0.join("restored"));
    backup.write(&f.layer.store().history_reader(), &tmp.0.join("first"), &zip, &mut |_| {}, &run).unwrap();
    fs::create_dir(&folder).unwrap();
    backup.unpack(&zip, &folder, &mut |_| {}, &run).unwrap();
    let pending = SessionDisk::existing(&folder).unwrap().prepare();
    let store = JournalStore::open_pending(pending.clone()).unwrap();
    let mut restored = Solve::over(CommandLayer::open(k, Table::h08(), secret(), store).unwrap());
    assert_eq!(restored.stands(), f.stands());
    pending.accept(restored.layer.revision().epoch).unwrap();
    for f in [&mut restored, &mut f] {
        f.undo();
        f.undo();
        f.go(1);
    }
    assert_eq!(restored.stands(), f.stands());
}

/// The budget of a backup counts the turns of a way, as a reopening goes over them, and those of its undo and its redo.
#[test]
fn a_backups_budget_counts_the_ways() {
    let tmp = Temp::new("ways");
    let mut f = Solve::new(Box::new(FsDisk::new(&tmp.0).unwrap()));
    let (k, fs_disk) = (common::kernel(), Fs::default());
    let backup = Backup::new(&k, None, &fs_disk);
    let reader = f.layer.store().history_reader();
    let mut meter = backup.meter(&reader, &tmp.0);
    let mut used = 0;
    let mut costs = |more: u64, what: &str| {
        used += more;
        assert_eq!(meter.room().unwrap()["archive_replay"].used, used, "{what}");
    };
    f.turn(&[1, 2]);
    f.turn(&[3]);
    costs(3, "the turns");
    f.done("session.branch.open", object([("at", number(1))]));
    costs(1, "one step back");
    f.turn(&[4, 5, 6]);
    costs(3, "the turns there");
    f.go(2);
    costs(3 + 1, "back to where the lines part, and forward");
    f.undo();
    costs(3 + 1, "the undo of the way");
    f.done("session.branch.take", object([of(3)]));
    costs(0, "a word on a line");
    f.go(0);
    costs(3 + 2, "to the start");
    f.go(4);
    costs(3 + 2, "and forward");
}
