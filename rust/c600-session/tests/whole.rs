//! How far a damaged journal is whole, by where the damage lies (`command_store/whole.rs`; K2 W12.1). What must never happen:
//! fewer steps are told as lost than may be, without "at least"; and nothing is said of the locks where a step behind the
//! whole ones may have changed them. `renderer/bridge/host/tests/rescue` has the rescue itself.
//!
//! The journals are made of the frames of a real solve. Where a step of a form is wanted that no row writes any more, or that
//! would take long to make, its record is changed and framed anew.
mod common;

use std::collections::BTreeMap;

use c600_command::{CommandLayer, Secret, Shell, Status, Table};
use c600_kernel::{
    json::{self, Value},
    ProtectedSet,
};
use c600_session::{
    command_store::{Locks, SessionDisk, Whole},
    disk::MemDisk,
    journal::{frame, scan},
    JournalStore,
};

const START: &str = "session.timer.start";
const STOP: &str = "session.timer.stop";
/// What stands before a payload in its frame.
const HEAD: usize = 8;

struct Solve {
    disk: MemDisk,
    /// The payloads of its records: the session, and then one for each step.
    records: Vec<String>,
    notes: Vec<u8>,
}

impl Solve {
    /// A solve whose orbit 5 is locked in its first step, and that then has `steps` steps which change no lock.
    fn new(steps: usize) -> Solve {
        let (disk, k) = (MemDisk::new(), common::kernel());
        let store = JournalStore::create(Box::new(disk.clone())).unwrap();
        let (secret, none) = (Secret::fixed([7; 32]), ProtectedSet::none());
        let mut layer = CommandLayer::new(k.clone(), Table::h08(), secret, store, "s", k.solved(), none);
        let mut shell = Shell::new(Secret::fixed([7; 32]), "solver");
        let mut press = |row: &str, args| {
            let answer = shell.invoke(&mut layer, row, args).unwrap();
            assert!(matches!(answer.status, Status::Committed(_) | Status::Completed(_)), "{row}: {answer:?}");
        };
        press("protection.orbit.set", json::object([("orbits", Value::Array(vec![Value::Int(5)]))]));
        (0..steps).for_each(|n| press(if n % 2 == 0 { START } else { STOP }, json::object([])));
        drop(layer);
        let journal = disk.durable("journal").unwrap();
        let text = |payload| String::from_utf8(payload).unwrap();
        let records: Vec<_> = scan(&journal).payloads.into_iter().map(text).collect();
        assert_eq!(records.len(), steps + 2);
        // The notes are not synced, so they are read as they stand.
        let notes = c600_session::disk::Disk::read(&mut disk.clone(), "notes").unwrap().unwrap();
        Solve { disk, records, notes }
    }

    /// What is told of the journal with these records, of which `damage` changes the frames' bytes.
    fn told(&self, records: &[String], notes: &[u8], damage: impl FnOnce(&mut Vec<u8>, &[usize])) -> Whole {
        let (mut journal, mut frames) = (Vec::new(), Vec::new());
        for record in records {
            frames.push(journal.len());
            journal.extend(frame(record.as_bytes()));
        }
        damage(&mut journal, &frames);
        self.disk.overwrite("journal", &journal);
        self.disk.overwrite("notes", notes);
        let disk = SessionDisk::lock_disk(Box::new(self.disk.clone())).unwrap();
        disk.read_once(true).unwrap().whole().unwrap().expect("the journal is not damaged")
    }

    /// The same with one wrong byte where `part` begins in the record `index`, and one in the middle of it.
    fn wrong(&self, records: &[String], index: usize, part: &str) -> [Whole; 2] {
        let at = records[index].find(part).unwrap_or_else(|| panic!("no {part} in {}", records[index]));
        [at + 1, at + part.len() / 2]
            .map(|at| self.told(records, b"", |journal, frames| journal[frames[index] + HEAD + at] ^= 1))
    }
}

/// The record with `change` made to its action.
fn with(record: &str, change: impl FnOnce(&mut BTreeMap<String, Value>)) -> String {
    let Value::Object(mut all) = json::parse(record.as_bytes()).unwrap() else { panic!() };
    let Some(Value::Object(action)) = all.get_mut("transaction") else { panic!() };
    change(action);
    Value::Object(all).canonical()
}

fn text(s: &str) -> Value {
    Value::String(s.to_owned())
}

/// The last append behind the damage did not end, or the journal's end is gone: nobody knows whether it was a step, and what
/// was behind it.
#[test]
fn a_step_that_is_cut_off_behind_the_damage_may_be_lost_too() {
    let solve = Solve::new(6);
    // The steps 1 to 3 are whole, the fourth is damaged, and the seventh is cut off somewhere.
    let cut = |keep: fn(usize) -> usize, notes: &[u8]| {
        solve.told(&solve.records, notes, |journal, frames| {
            journal[frames[4] + HEAD + 40] ^= 1;
            let last = frames[7];
            journal.truncate(last + keep(journal.len() - last));
        })
    };
    for keep in [|_| 3, |_| 8, |_| 30, |length| length / 2, |length| length - 40, |length| length - 1] {
        let whole = cut(keep, b"");
        assert_eq!((whole.steps, whole.lost, whole.least), (3, 3, true), "{}", whole.says());
        assert_eq!(whole.locks, Locks::Perhaps, "{}", whole.says());
        assert!(whole.says().contains("At least 3 steps"), "{}", whole.says());
    }
    // Its note says that it was there.
    let noted = cut(|length| length / 2, &solve.notes);
    assert_eq!((noted.lost, noted.least, noted.locks), (4, true, Locks::Perhaps), "{}", noted.says());
}

/// The end of the journal is empty, as a disk leaves what it lost: that can have been any number of steps.
#[test]
fn an_empty_end_behind_the_damage_may_have_been_many_steps() {
    let solve = Solve::new(6);
    for from in [5, 7] {
        let whole = solve.told(&solve.records, b"", |journal, frames| {
            journal[frames[3] + HEAD + 40] ^= 1;
            journal[frames[from]..].fill(0);
        });
        assert_eq!((whole.steps, whole.lost, whole.least), (2, from as u64 - 3, true), "{}", whole.says());
        assert_eq!(whole.locks, Locks::Perhaps, "{}", whole.says());
    }
}

/// The notes name a step behind everything that the journal has: then the journal lost its end, and there can be more.
#[test]
fn notes_of_later_steps_say_that_the_end_is_gone() {
    let solve = Solve::new(6);
    let lines: Vec<&[u8]> = solve.notes.split_inclusive(|&byte| byte == b'\n').collect();
    assert_eq!(lines.len(), 7);
    for (notes, lost) in [(6, 4), (7, 5)] {
        let whole = solve.told(&solve.records[..5], &lines[..notes].concat(), |journal, frames| {
            journal[frames[3] + HEAD + 40] ^= 1;
        });
        assert_eq!((whole.steps, whole.lost, whole.least), (2, lost, true), "{}", whole.says());
        assert_eq!(whole.locks, Locks::Perhaps, "{}", whole.says());
        assert_eq!(whole.recordings, None, "{}", whole.says());
    }
}

/// However few steps are whole, the last note counts.
#[test]
fn all_the_notes_are_read() {
    let solve = Solve::new(60);
    let whole = solve.told(&solve.records, &solve.notes, |journal, frames| {
        journal[frames[2]] ^= 1;
        journal.truncate(frames[3]);
    });
    assert!(solve.notes.len() > 2 * c600_command::NOTE_BYTES, "{}", solve.notes.len());
    assert_eq!((whole.steps, whole.lost, whole.least), (1, 60, true), "{}", whole.says());
}

/// Bytes are gone with a whole step, and only the number of the next one says it: what that step did, nobody knows.
#[test]
fn a_gap_in_the_numbers_may_have_changed_the_locks() {
    let solve = Solve::new(6);
    let mut records = solve.records.clone();
    records.remove(5);
    let whole = solve.told(&records, b"", |journal, frames| journal[frames[3] + HEAD + 40] ^= 1);
    assert_eq!((whole.steps, whole.lost, whole.least), (2, 5, false), "{}", whole.says());
    assert_eq!(whole.locks, Locks::Perhaps, "{}", whole.says());
}

/// One wrong byte anywhere in what would say that a step changed the locks: then they are not told as the same.
#[test]
fn a_damaged_step_says_that_the_locks_are_the_same_only_where_all_of_it_is_there() {
    let solve = Solve::new(4);
    let same = |whole: &Whole| whole.locks == Locks::Same;
    // A wrong byte somewhere else in a step that changed no lock: nothing is asked of the solver.
    for part in ["\"event\":", "\"pre\":", "\"command\":", "\"caller\":"] {
        for whole in solve.wrong(&solve.records, 4, part) {
            assert!(same(&whole) && !whole.least && whole.lost == 2, "{part}: {}", whole.says());
        }
    }
    // An undo of a policy, as journals have it from before locks left the undo.
    let mut undone = solve.records.clone();
    undone[4] = with(&undone[4], |action| {
        drop(action.insert("row".into(), text("desk.undo")));
        drop(action.insert("policy".into(), text("net")));
    });
    for part in ["\"policy\":", "\"policy\":\"net\"", "\"pre\":"] {
        for whole in solve.wrong(&undone, 4, part) {
            assert!(!same(&whole), "{part}: {}", whole.says());
        }
    }
    // The orbits that it leaves.
    for part in ["\"orbits\":[5]", "\"orbits\":"] {
        for whole in solve.wrong(&solve.records, 4, part) {
            assert!(!same(&whole), "{part}: {}", whole.says());
        }
    }
    // A step on a layer leaves the same orbits. What names another row inside of it is not its own row.
    for (inside, own) in [("recipe", "protection.layer.save"), ("crossing", "protection.layer.switch")] {
        let mut layer = solve.records.clone();
        layer[4] = with(&layer[4], |action| {
            let other = [("orbits", Value::Array(vec![Value::Int(5)])), ("row", text("twist.apply"))];
            drop(action.insert(inside.into(), json::object(other)));
            drop(action.insert("row".into(), text(own)));
        });
        for part in ["\"pre\":", "\"row\":\"protection", "protection", "\"target\":", "\"kind\":"] {
            for whole in solve.wrong(&layer, 4, part) {
                assert!(!same(&whole), "{inside}, {part}: {}", whole.says());
            }
        }
    }
}

/// A step that reads, and that took back a layer, as an older program could write it.
#[test]
fn a_step_that_wrote_a_layer_changed_the_locks_whatever_its_row_is() {
    let solve = Solve::new(4);
    let mut records = solve.records.clone();
    records[4] = with(&records[4], |action| {
        drop(action.insert("row".into(), text("desk.undo")));
        let write = json::object([("name", text("lock/1")), ("value", Value::Null)]);
        drop(action.insert("records".into(), Value::Array(vec![write])));
    });
    for (damage, locks) in [(None, Locks::Changed), (Some(40), Locks::Perhaps)] {
        let whole = solve.told(&records, b"", |journal, frames| {
            journal[frames[3] + HEAD + 40] ^= 1;
            damage.into_iter().for_each(|at| journal[frames[4] + HEAD + at] ^= 1);
        });
        assert_eq!(whole.locks, locks, "{damage:?}: {}", whole.says());
    }
    // A wrong byte in what names the layer: the step took something back, and nobody knows what.
    for part in ["\"name\":\"lock/", "lock/1", "\"records\":", "\"value\":null"] {
        for whole in solve.wrong(&records, 4, part) {
            assert_ne!(whole.locks, Locks::Same, "{part}: {}", whole.says());
        }
    }
    // And a hole over all that says that something was put back.
    let hole = records[4].find("\"records\"").unwrap()..records[4].find("lock/1").unwrap() + 6;
    for fill in [0, b'x'] {
        let whole = solve.told(&records, b"", |journal, frames| {
            journal[frames[4] + HEAD + hole.start..frames[4] + HEAD + hole.end].fill(fill);
        });
        assert_ne!(whole.locks, Locks::Same, "{}", whole.says());
    }
    // One that put nothing back says so.
    records[4] = with(&records[4], |action| drop(action.remove("records")));
    for whole in solve.wrong(&records, 4, "\"pre\":") {
        assert_eq!(whole.locks, Locks::Same, "{}", whole.says());
    }
}

/// A recording is no step and has no number. Where the damage hides what a record was, it can have been one.
#[test]
fn a_recording_that_the_damage_hides_may_be_lost() {
    let solve = Solve::new(4);
    let mut records = solve.records.clone();
    let cited = json::object([("object", text(&"0".repeat(64)))]);
    let fields = |format| {
        [("record", text("command_workspace")), ("id", text("r")), ("kind", text(format)), ("value", cited.clone())]
    };
    records.insert(5, json::object(fields("c600-recording-draft")).canonical());
    const LOST: &str = " Recordings made or changed after it are lost too.";
    const PERHAPS: &str = " Recordings made or changed after it may be lost too.";
    for (part, says) in
        [("\"id\":", LOST), ("c600-recording-draft", PERHAPS), ("\"kind\":", LOST), ("command_workspace", LOST)]
    {
        for whole in solve.wrong(&records, 5, part) {
            assert!(whole.says().contains(says), "{part}: {}", whole.says());
        }
    }
    let length = solve.told(&records, b"", |journal, frames| journal[frames[5]] ^= 1);
    assert!(length.says().contains(PERHAPS), "{}", length.says());
    // A playback is none, and neither is a step.
    records[5] = json::object(fields("c600-playback-draft")).canonical();
    for (index, part) in [(5, "\"id\":"), (4, "\"pre\":")] {
        for whole in solve.wrong(&records, index, part) {
            assert!(!whole.says().contains("Recordings"), "{part}: {}", whole.says());
        }
    }
}

/// A hole over the records of an undo or a redo, whatever history it steps.
#[test]
fn a_return_with_a_hole_over_what_it_put_back_says_nothing_of_the_locks() {
    for row in ["session.undo", "session.redo", "layout.undo", "desk.redo"] {
        let solve = Solve::new(4);
        let mut records = solve.records.clone();
        records[4] = with(&records[4], |action| {
            drop(action.insert("row".into(), text(row)));
            let write = json::object([("name", text("lock/1")), ("value", Value::Null)]);
            drop(action.insert("records".into(), Value::Array(vec![write])));
        });
        let hole = records[4].find("\"records\"").unwrap()..records[4].find("lock/1").unwrap() + 6;
        let whole = solve.told(&records, b"", |journal, frames| {
            journal[frames[4] + HEAD + hole.start..frames[4] + HEAD + hole.end].fill(0);
        });
        assert_eq!(whole.locks, Locks::Perhaps, "{row}: {}", whole.says());
    }
}
