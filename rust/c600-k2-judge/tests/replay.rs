mod support;
use c600_session::journal::{frame, scan};
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    process::Command,
};
use support::*;

struct Copy {
    root: PathBuf,
    folder: PathBuf,
}
impl Copy {
    fn new(name: &str) -> Self {
        let root = std::env::temp_dir().join(format!("k2-a-{name}-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        Self { folder: root.join("closed"), root }
    }

    fn judge(&self, expect: &Value, exit: i32) -> Value {
        let before = tree(&self.folder);
        let seal = self.root.join("expect.json");
        let out = self.root.join("out.json");
        fs::write(&seal, expect.canonical()).unwrap();
        let result = Command::new(env!("CARGO_BIN_EXE_c600-k2-judge"))
            .arg("replay")
            .arg(&self.folder)
            .arg("--expect")
            .arg(&seal)
            .arg("--out")
            .arg(&out)
            .output()
            .unwrap();
        assert_eq!(before, tree(&self.folder), "evidence changed");
        let report = json::parse(&fs::read(&out).unwrap()).unwrap();
        fs::remove_file(out).unwrap();
        assert_eq!(result.status.code(), Some(exit), "{}", String::from_utf8_lossy(&result.stderr));
        assert_eq!(v(&report, "exit"), &Value::Int(exit as i64));
        if exit == 0 {
            let mut actions = 0;
            for row in v(&report, "entries").as_array().unwrap() {
                assert_eq!(v(row, "first_difference"), &Value::Null);
                if row.get("number").is_some() {
                    actions += 1;
                    assert_eq!(v(row, "number"), &Value::Int(actions));
                    assert_eq!(v(row, "before"), v(row, "recorded_before"));
                    assert_eq!(v(row, "after"), v(row, "recorded_after"));
                }
            }
            assert_eq!(v(expect, "length"), &Value::Int(actions));
        } else {
            assert_ne!(v(&report, "first_difference"), &Value::Null);
        }
        report
    }
}
impl Drop for Copy {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.root).unwrap();
    }
}

fn tree(root: &Path) -> BTreeMap<PathBuf, String> {
    let mut files = BTreeMap::new();
    for entry in fs::read_dir(root).unwrap() {
        let p = entry.unwrap().path();
        if p.is_dir() {
            files.insert(p.clone(), String::new());
            files.extend(tree(&p));
        } else {
            files.insert(p.clone(), c600_digest::sha256_hex(&fs::read(p).unwrap()));
        }
    }
    files
}

fn actions(report: &Value) -> Vec<&Value> {
    v(report, "entries").as_array().unwrap().iter().filter(|r| r.get("number").is_some()).collect()
}

#[test]
fn full_word_partial_inverse_branch_and_reopens() {
    let copy = Copy::new("full");
    let mut s = Solve::new(&copy.folder);
    s.turn(1);
    s.word(&[12, -67, 1200, 13]);
    s.layout();
    s.send("session.undo.partial", object([("entry", Value::Int(2)), ("move", Value::Int(2))]));
    s.step("session.undo");
    let mut s = s.reopen();
    s.step("session.redo");
    s.step("session.undo");
    s.word(&[-13, -1200, 67, -12, -1]);
    s.send("protection.orbit.set", object([("orbits", Value::Array(vec![Value::Int(2)]))]));
    let hint = s.layer.undo_hint(c600_command::Direction::Undo).unwrap();
    s.send("session.undo", object([("hint", hint.to_json()), ("confirm", Value::Bool(true))]));
    let mut s = s.reopen();
    s.step("session.redo");
    let report = copy.judge(&s.close(), 0);
    let a = actions(&report);
    assert_eq!(v(a[0], "kind"), &text("turn"));
    assert_eq!(v(a[3], "partial"), &object([("entry", Value::Int(2)), ("applied", Value::Int(2))]));
    assert_eq!(v(a[3], "head_entry"), &Value::Int(2));
    assert_eq!(v(a[3], "applied"), &Value::Int(2));
    assert_eq!(v(a[4], "applied"), &Value::Int(4));
    assert_eq!(v(a[4], "target"), &Value::Int(4));
    assert_eq!(v(a[4], "steps"), &Value::Array(vec![Value::Int(1200), Value::Int(13)]));
    assert_eq!(v(a[7], "after"), v(a[0], "before"));
    assert_eq!(v(v(a[7], "moves"), "redo"), &Value::Null);
    assert_eq!(v(a[8], "kind"), &text("protection"));
}

#[test]
fn every_generator_and_a_first_crossing_from_a_retained_word() {
    let copy = Copy::new("generators");
    let mut s = Solve::new(&copy.folder);
    let all: Vec<_> = (1..=1200).collect();
    s.word(&all);
    s.step("session.undo");
    s.word(&[-11, 4, 601]);
    s.cross("jumble.on");
    s.cross("jumble.off");
    let report = copy.judge(&s.close(), 0);
    let a = actions(&report);
    assert_eq!(v(a[0], "steps").as_array().unwrap().len(), 1200);
    assert_eq!(v(a[1], "steps").as_array().unwrap()[0], Value::Int(-1200));
    assert_eq!(v(a[1], "after"), v(a[0], "before"));
    assert_eq!(v(a[4], "after"), v(a[2], "after"));
}

#[test]
fn rollback_including_an_interrupted_gesture() {
    let copy = Copy::new("rollback");
    let mut s = Solve::new(&copy.folder);
    for i in 1..=4 {
        s.word(&[i]);
    }
    s.rollback(1, false);
    s.rollback(4, false);
    s.rollback(1, true);
    let s = s.reopen();
    let report = copy.judge(&s.close(), 0);
    let a = actions(&report);
    assert_eq!(a.len(), 12);
    assert_eq!(v(a[4], "kind"), &text("rollback_step"));
    assert_eq!(v(a[6], "after"), v(a[0], "after"));
    assert_eq!(v(a[9], "after"), v(a[3], "after"));
    assert_eq!(v(v(a[11], "rollback"), "step"), &Value::Int(2));
    assert_eq!(v(v(a[11], "rollback"), "of"), &Value::Int(3));
}

#[test]
fn repair_layout_and_inverse_crossings() {
    let copy = Copy::new("jumble");
    let mut s = Solve::new(&copy.folder);
    s.layout();
    s.cross("jumble.on");
    s.repair();
    let mut s = s.reopen();
    s.step("layout.undo");
    for _ in 0..3 {
        s.step("session.undo");
    }
    s.cross("jumble.off");
    let mut s = s.reopen();
    s.step("session.undo");
    s.step("layout.redo");
    s.step("session.undo");
    s.step("session.redo");
    s.step("session.redo");
    s.word(&[1, -65]);
    s.cross("jumble.on");
    s.cross("jumble.off");
    let report = copy.judge(&s.close(), 0);
    let a = actions(&report);
    let entries = v(&report, "entries").as_array().unwrap();
    assert_eq!(entries.iter().filter(|r| v(r, "kind") == &text("epoch")).count(), 2);
    assert_eq!(v(v(a[4], "origin"), "kind"), &text("repair"));
    assert_eq!(v(a[5], "history"), &text("layout"));
    assert_eq!(v(a[5], "after_domain"), &text("jumble"));
    assert_eq!(v(a[10], "after_domain"), &text("jumble"));
    assert_eq!(v(a[12], "after_domain"), &text("full"));
    assert_eq!(v(a[16], "after_domain"), &text("jumble"));
}

fn change<'a>(value: &'a mut Value, key: &str) -> &'a mut Value {
    let Value::Object(fields) = value else { panic!() };
    fields.get_mut(key).unwrap()
}

#[test]
fn closed_copy_refuses_damage_cuts_and_foreign_evidence() {
    let copy = Copy::new("damage");
    let mut s = Solve::new(&copy.folder);
    s.word(&[1, 2, -3]);
    s.send(
        "workspace.set",
        object([("record", text("sample")), ("payload", text("value")), ("provenance", text("block"))]),
    );
    s.step("session.undo");
    s.step("session.redo");
    s.word(&[4, -111, 9]);
    let expect = s.close();
    let report = copy.judge(&expect, 0);
    assert_eq!(v(actions(&report)[1], "kind"), &text("record"));
    let path = copy.folder.join("journal");
    let journal = fs::read(&path).unwrap();
    let payloads = scan(&journal).payloads;
    let mut frames: Vec<_> = payloads.iter().map(|b| frame(b)).collect();
    let record = json::parse(&payloads[2]).unwrap();
    let hash = v(v(v(v(&record, "transaction"), "record"), "value"), "object").as_str().unwrap();
    let removed = copy.folder.join("objects").join(hash);
    let bytes = fs::read(&removed).unwrap();
    fs::remove_file(&removed).unwrap();
    copy.judge(&expect, 2);
    fs::write(&removed, bytes).unwrap();

    for key in ["last", "length"] {
        let mut absent = expect.clone();
        *change(&mut absent, key) = Value::Null;
        let r = copy.judge(&absent, 4);
        assert!(v(&r, "first_difference").canonical().contains(key));
    }
    for key in ["identity", "last"] {
        let mut wrong = expect.clone();
        *change(&mut wrong, key) = text(&"0".repeat(64));
        copy.judge(&wrong, 2);
    }
    let mut late = journal.clone();
    late[journal.len() - 37] ^= 1;
    fs::write(&path, late).unwrap();
    copy.judge(&expect, 2);
    fs::write(&path, &journal[..journal.len() - 1]).unwrap();
    copy.judge(&expect, 2);
    fs::write(&path, frames[..5].concat()).unwrap();
    let notes = copy.folder.join("notes");
    let original_notes = fs::read_to_string(&notes).unwrap();
    let prefix = original_notes.lines().take(4).collect::<Vec<_>>().join("\n") + "\n";
    fs::write(&notes, &prefix).unwrap();
    assert!(v(&copy.judge(&expect, 4), "first_difference").canonical().contains("short journal"));
    fs::write(&path, &journal).unwrap();
    assert!(v(&copy.judge(&expect, 4), "first_difference").canonical().contains("origin"));
    fs::write(&notes, &original_notes).unwrap();

    frames.swap(2, 3);
    fs::write(&path, frames.concat()).unwrap();
    copy.judge(&expect, 2);
    frames.swap(2, 3);
    let mut foreign = json::parse(&payloads[0]).unwrap();
    *change(&mut foreign, "session") = text("other");
    frames[0] = frame(foreign.canonical().as_bytes());
    fs::write(&path, frames.concat()).unwrap();
    copy.judge(&expect, 2);
    frames[0] = frame(&payloads[0]);

    // Correct framing and note binding cannot hide a false mechanical claim.
    let mut last = json::parse(&payloads[5]).unwrap();
    let mut note = json::parse(original_notes.lines().last().unwrap().as_bytes()).unwrap();
    *change(change(&mut last, "transaction"), "post") = text(&"0".repeat(64));
    let bytes = last.canonical();
    frames[5] = frame(bytes.as_bytes());
    *change(&mut note, "digest") = text(&c600_digest::sha256_hex(bytes.as_bytes()));
    fs::write(&notes, prefix + &note.canonical() + "\n").unwrap();
    fs::write(&path, frames.concat()).unwrap();
    let mismatch = copy.judge(&expect, 2);
    assert_eq!(v(actions(&mismatch)[4], "first_difference"), &text("post"));
    *change(change(&mut last, "transaction"), "kind") = text("future_move");
    frames[5] = frame(last.canonical().as_bytes());
    fs::write(&path, frames.concat()).unwrap();
    assert!(v(&copy.judge(&expect, 4), "first_difference").canonical().contains("future_move"));
}

#[test]
fn no_output_inside_the_copy_or_over_an_existing_file() {
    let copy = Copy::new("paths");
    let expect = Solve::new(&copy.folder).close();
    let before = tree(&copy.folder);
    let path = copy.root.join("expect.json");
    fs::write(&path, expect.canonical()).unwrap();
    for out in
        [copy.folder.join("out.json"), copy.folder.join("objects/../out"), copy.folder.join("journal"), path.clone()]
    {
        assert!(c600_k2_judge::replay(&copy.folder, &path, &out).is_err());
    }
    assert_eq!(before, tree(&copy.folder));
    assert_eq!(expect.canonical(), fs::read_to_string(path).unwrap());
    let exit = Command::new(env!("CARGO_BIN_EXE_c600-k2-judge")).arg("replay").arg(&copy.folder).output().unwrap();
    assert_eq!(exit.status.code(), Some(4));
}

#[test]
#[ignore = "release workload generation, run separately from the measured processes"]
fn release_inputs() {
    let root = PathBuf::from(std::env::var_os("K2_MEASURE_DIR").unwrap());
    fs::create_dir(&root).unwrap();
    for (name, count, len) in [("turns", 1000, 1), ("words", 900, 500), ("literal", 1, 100000)] {
        let mut s = Solve::new(&root.join(name));
        for i in 0..count {
            let letter = |j: i64| 1 + (i * len + j) * 179 % 1200;
            if len == 1 {
                s.turn(letter(0));
            } else {
                s.word(&(0..len).map(letter).collect::<Vec<_>>());
            }
        }
        fs::write(root.join(format!("{name}.json")), s.close().canonical()).unwrap();
    }
}
