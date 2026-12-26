//! K2, the rows that put a way around the solver's Core: the judge accepts what the product writes and refuses the same
//! damaged journals. Its inverse is its own. The seed of `assets/seed_atlas.json` stands in for the solver's macro.
mod support;
use c600_command::RecordValue;
use c600_session::journal::{frame, scan};
use std::fs;
use support::*;

const PREPARE: &str = "solving/draft/prepare";
const CLEANUP: &str = "solving/draft/cleanup";
const USE: &str = "setup.row.use";
const FROM_PREPARE: &str = "operation.cleanup.from_prepare";

fn numbers(value: &Value) -> Vec<i64> {
    value.as_array().unwrap().iter().map(|n| n.as_i64().unwrap()).collect()
}

fn ints(numbers: &[i64]) -> Value {
    Value::Array(numbers.iter().copied().map(Value::Int).collect())
}

fn phase(s: &mut Solve, name: &str, letters: &[i64]) {
    let word: Vec<String> = letters.iter().map(i64::to_string).collect();
    let word = object([("text", text(&format!("word[{}]", word.join(","))))]);
    s.send("operation.phase.edit", object([("phase", text(name)), ("word", word)]));
}

/// Two ways used and one Cleanup made from a Prepare with a macro in it, each played, with undos, a redo and a restart.
/// The two actions are the second use and the Cleanup.
fn solved(copy: &Copy) -> (Value, i64, i64) {
    let atlas = fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/seed_atlas.json")).unwrap();
    let seed = json::parse(&atlas).unwrap().as_array().unwrap()[33].clone();
    let to = numbers(v(&seed, "relocation"));
    let back: Vec<i64> = to.iter().rev().map(|letter| -letter).collect();
    let core = [back, numbers(v(&seed, "word")), to].concat();
    let mut s = Solve::new(&copy.folder);
    // By the solver's rows, or, where they are not built, as the records that they write.
    let built = s.layer.availability("orbit.switch").is_ok();
    if built {
        s.send("orbit.switch", object([("orbit", Value::Int(33))]));
    }
    for (role, name, at) in [("A", "solving/buffer/a", 2712), ("B", "solving/buffer/b", 175618)] {
        if built {
            s.send("buffer.assign", object([("role", text(role)), ("position", Value::Int(at))]));
        } else {
            let payload = object([("position", Value::Int(at))]);
            s.layer.fault_replace_record(name, RecordValue { payload, provenance: "buffer.assign".into() });
        }
    }
    phase(&mut s, "Core", &core);
    // A position of orbit 33 that no single turn leads to.
    let target = 7914;
    let mut used = 0;
    for _ in 0..2 {
        s.send("target.current.set", object([("piece", Value::Int(target)), ("destination", Value::Int(target))]));
        let place = s.layer.setup_place("target").unwrap();
        let way = s.layer.setup_ways(&place).unwrap().remove(0);
        assert!(way.word.len() > 1);
        let row = [
            ("for", text("target")),
            ("node", Value::Int(way.node)),
            ("orbit", Value::Int(place.orbit)),
            ("position", Value::Int(place.position)),
        ];
        s.send(USE, object([("row", object(row))]));
        used = s.layer.position().order as i64;
        s.step("session.undo");
        s.step("session.redo");
        s.play_draft(c600_command::solving::draft_ref());
    }
    let mut s = s.reopen();
    s.save("m", object([("recipe", Value::Array(vec![object([("kind", text("word")), ("moves", ints(&[7, 9]))])]))]));
    phase(&mut s, "Prepare", &[2, -5]);
    let revision = object([("record", text("macro/m")), ("version", Value::Int(1))]);
    s.send("macro.add", object([("macro", revision), ("phase", text("Prepare"))]));
    s.send(FROM_PREPARE, object([("draft", c600_command::solving::draft_ref())]));
    let made = s.layer.position().order as i64;
    s.play_draft(c600_command::solving::draft_ref());
    (s.close(), used, made)
}

/// Rewrites action `order` with its note, as `tests/replay.rs` does.
fn forged(copy: &Copy, expect: &Value, order: i64, edit: &dyn Fn(&mut Value), exit: i32) -> String {
    let (path, notes) = (copy.folder.join("journal"), copy.folder.join("notes"));
    let (whole, lines) = (fs::read(&path).unwrap(), fs::read_to_string(&notes).unwrap());
    let (mut frames, mut told) = (Vec::new(), lines.clone());
    for payload in scan(&whole).payloads {
        let mut record = json::parse(&payload).unwrap();
        if record.get("transaction").is_some_and(|tx| v(tx, "order") == &Value::Int(order)) {
            edit(change(&mut record, "transaction"));
            let digest = c600_digest::sha256_hex;
            told = told.replace(&digest(&payload), &digest(record.canonical().as_bytes()));
        }
        frames.extend(frame(record.canonical().as_bytes()));
    }
    let mut expect = expect.clone();
    *change(&mut expect, "journal") = text(&c600_digest::sha256_hex(&frames));
    fs::write(&path, frames).unwrap();
    fs::write(&notes, told).unwrap();
    let report = copy.judge(&expect, exit);
    fs::write(path, whole).unwrap();
    fs::write(notes, lines).unwrap();
    v(&report, "first_difference").canonical()
}

/// The reference of a phase with these parts.
fn phase_of(copy: &Copy, row: &str, name: &str, parts: Vec<Value>) -> Value {
    let payload = object([("parts", Value::Array(parts))]);
    let provenance = format!("{row}/{name}/{}", c600_digest::sha256_hex(payload.canonical().as_bytes()));
    let value = object([("payload", payload), ("provenance", text(&provenance))]).canonical();
    let digest = c600_digest::sha256_hex(value.as_bytes());
    fs::write(copy.folder.join("objects").join(&digest), value).unwrap();
    object([("object", text(&digest))])
}

fn records(tx: &mut Value) -> &mut Vec<Value> {
    let Value::Array(records) = change(tx, "records") else { panic!() };
    records
}

#[test]
fn the_ways_that_the_product_writes_are_judged_and_the_damaged_ones_refused() {
    let copy = Copy::new("setups");
    let (expect, used, made) = solved(&copy);
    let report = copy.judge(&expect, 0);
    let rows = actions(&report);
    let of = |row: &str| rows.iter().filter(|action| v(action, "row") == &text(row)).count();
    assert_eq!((of(USE), of(FROM_PREPARE)), (2, 1));
    let letters = |letters: &[i64]| vec![object([("letters", ints(letters))])];
    let other = phase_of(&copy, USE, PREPARE, letters(&[3]));
    let wrong = phase_of(&copy, FROM_PREPARE, CLEANUP, letters(&[3]));
    let refused = |what: &str, order: i64, edit: &dyn Fn(&mut Value), words: &str| {
        let said = forged(&copy, &expect, order, edit, 2);
        println!("{what}: {said}");
        assert!(said.contains(words), "{what}: {said}");
    };
    let foreign = "records that `setup.row.use` does not write";
    refused("one phase", used, &|tx| drop(records(tx).pop()), foreign);
    refused("Core", used, &|tx| *change(&mut records(tx)[1], "name") = text("solving/draft/core"), foreign);
    let more = |tx: &mut Value| {
        let mut record = records(tx)[1].clone();
        *change(&mut record, "name") = text("zzz");
        records(tx).push(record);
    };
    refused("a third record", used, &more, foreign);
    let undoes = "that does not undo Prepare";
    refused("another way back", used, &|tx| *change(&mut records(tx)[1], "value") = other.clone(), undoes);
    refused("no Prepare", used, &|tx| *change(&mut records(tx)[1], "value") = Value::Null, "unreadable");
    let run = |tx: &mut Value| *change(tx, "caller") = object([("runtime", text("run"))]);
    refused("a run", used, &run, "caller is not the shell");
    let record = |tx: &mut Value, key: &str, value: Value| *change(change(tx, "record"), key) = value;
    refused("another Cleanup", made, &|tx| record(tx, "value", wrong.clone()), undoes);
    let words = "records that `operation.cleanup.from_prepare` does not write";
    refused("Prepare for Cleanup", made, &|tx| record(tx, "name", text(PREPARE)), words);
    // A single phase that says it came with a way.
    refused("a phase alone", made, &|tx| *change(tx, "row") = text(USE), foreign);
}

/// The undo of a way brings Prepare back, and the Cleanup that is made next is of that Prepare.
#[test]
fn a_cleanup_after_an_undo_is_of_the_prepare_that_stands() {
    let copy = Copy::new("setups-undo");
    let mut s = Solve::new(&copy.folder);
    phase(&mut s, "Prepare", &[2, -5]);
    phase(&mut s, "Prepare", &[7]);
    s.step("session.undo");
    s.send(FROM_PREPARE, object([("draft", c600_command::solving::draft_ref())]));
    assert_eq!(s.layer.current_draft().unwrap(), [vec![2, -5], vec![], vec![5, -2]]);
    copy.judge(&s.close(), 0);
}
