mod support;
use c600_session::journal::{frame, scan};
use std::{fs, path::PathBuf, process::Command};
use support::*;

#[test]
#[ignore = "measure an optimized replay separately from generation"]
fn six_thousand_actions() {
    let copy = Copy::new("six-thousand");
    let mut s = Solve::new(&copy.folder);
    s.word(&(0..2000).map(|i| 1 + (i * 179) % 1200).collect::<Vec<_>>());
    for kept in (1..2000).rev() {
        s.send("session.undo.partial", object([("entry", Value::Int(1)), ("move", Value::Int(kept))]));
    }
    for _ in 0..2000 {
        s.cross("jumble.on");
        s.step("session.undo");
    }
    let expect = s.close();
    assert_eq!(v(&expect, "length"), &Value::Int(6000));
    let file = copy.root.join("expected");
    fs::write(&file, expect.canonical()).unwrap();
    let started = std::time::Instant::now();
    c600_k2_judge::replay(&copy.folder, &file, &copy.root.join("report")).unwrap();
    eprintln!("6000 actions took {:?}", started.elapsed());
}

#[test]
fn timer_entries_are_records_without_a_step_or_a_move() {
    let copy = Copy::new("timer");
    let mut s = Solve::new(&copy.folder);
    s.send("session.timer.start", object([]));
    s.turn(1);
    s.send("session.timer.stop", object([]));
    let mut s = s.reopen();
    s.step("session.undo");
    let report = copy.judge(&s.close(), 0);
    let a = actions(&report);
    for n in [0, 2] {
        assert_eq!(v(a[n], "kind"), &text("record"));
        assert_eq!(v(a[n], "after"), v(a[n], "before"));
    }
    assert_eq!(v(a[3], "target"), &Value::Int(2));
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
    let mut s = s.older(); // whose undo opens the lock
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

/// A marked place writes a record and moves nothing, and the return to it is a move that an undo takes back, with Jumble
/// off and on.
#[test]
fn a_mark_and_the_return_to_it_are_replayed() {
    let copy = Copy::new("marks");
    let mut s = Solve::new(&copy.folder);
    let save = |s: &mut Solve, name: &str| {
        let revision = s.layer.revision().to_json();
        s.send("session.checkpoint.save", object([("name", text(name)), ("revision", revision)]));
    };
    let back = |s: &mut Solve, name: &str| {
        let mark = object([("record", text(&format!("checkpoint/{name}"))), ("version", Value::Int(1))]);
        s.send("session.checkpoint.restore", object([("checkpoint", mark), ("confirm", Value::Bool(true))]));
    };
    s.word(&[12, -67]);
    save(&mut s, "off");
    s.word(&[1200, 13]);
    back(&mut s, "off");
    s.step("session.undo");
    s.cross("jumble.on");
    save(&mut s, "on");
    s.pose(3);
    back(&mut s, "on");
    let report = copy.judge(&s.close(), 0);
    let a = actions(&report);
    let kinds: Vec<_> = a.iter().map(|action| v(action, "kind").as_str().unwrap()).collect();
    assert_eq!(kinds, ["word", "record", "word", "return", "undo", "jumble_on", "record", "turn", "return"]);
    assert_eq!((v(a[3], "after"), v(a[4], "after")), (v(a[0], "after"), v(a[2], "after")));
    assert_eq!(v(a[8], "after"), v(a[5], "after"));
}

/// The working orbit, the buffers and an unlock replay with their steps back and forward, also after a restart, and an
/// unlock that takes away another set than one orbit proves nothing. In a solve of an earlier build the steps stand
/// among the moves, and the unlock is one of them.
#[test]
fn roles_and_an_unlock_are_replayed() {
    for (older, steps) in [(false, ["desk.undo", "desk.redo"]), (true, ["session.undo", "session.redo"])] {
        roles_and_an_unlock(older, steps);
    }
}

fn roles_and_an_unlock(older: bool, [undo, redo]: [&str; 2]) {
    let copy = Copy::new(if older { "roles-older" } else { "roles" });
    let mut s = Solve::new(&copy.folder);
    let int = |name: &'static str, n: i64| (name, Value::Int(n));
    let assign = |role: &str, position| object([("role", text(role)), int("position", position)]);
    s.send("orbit.switch", object([int("orbit", 33)]));
    s.send("target.current.set", object([int("piece", 364), int("destination", 431)]));
    s.send("buffer.assign", assign("A", 115));
    s.send("orbit.switch", object([int("orbit", 30)])); // 4: the Target and buffer A go
    s.step("desk.undo");
    s.send("buffer.assign", assign("B", 237));
    s.send("protection.orbit.set", object([("orbits", Value::Array([2, 5].map(Value::Int).to_vec()))]));
    s.send("protection.orbit.unlock", object([int("orbit", 5), ("confirm", Value::Bool(true))]));
    let mut s = if older { s.older() } else { s.reopen() };
    s.step(undo);
    let redone = c600_command::Direction::Redo;
    let hint = if older { s.layer.undo_hint(redone) } else { s.layer.desk_hint(redone) }.unwrap();
    s.send(redo, object([("hint", hint.to_json()), ("confirm", Value::Bool(true))]));
    let expect = s.close();
    let report = copy.judge(&expect, 0);
    assert_eq!(v(actions(&report)[8], "target"), &Value::Int(if older { 8 } else { 6 }), "the unlock or buffer B");
    let kinds: Vec<_> = actions(&report).iter().map(|action| v(action, "kind").clone()).collect();
    let told = ["record", "record", "record", "record", "undo", "record", "protection", "protection", "undo", "redo"];
    assert_eq!(kinds, told.map(text));
    // Only an action that names the work orbit, or takes a name back, says which one it is from there on.
    let work: Vec<_> = actions(&report).iter().map(|action| action.get("work_orbit").and_then(Value::as_i64)).collect();
    assert_eq!(work, [Some(33), None, None, Some(30), Some(33), None, None, None, None, None]);
    for orbits in [vec![], vec![2, 5], vec![5, 7]] {
        let orbits = Value::Array(orbits.into_iter().map(Value::Int).collect());
        let said = forged(&copy, &expect, 8, |tx| *change(tx, "orbits") = orbits.clone());
        assert!(said.contains("an unlock of other than one orbit"), "{said}");
    }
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

/// Judges the copy with action `order` rewritten, puts the copy back, and gives what the judge says is wrong.
fn forged(copy: &Copy, expect: &Value, order: i64, edit: impl Fn(&mut Value)) -> String {
    let whole = ["journal", "notes"].map(|name| (copy.folder.join(name), fs::read(copy.folder.join(name)).unwrap()));
    forge(copy, order, edit);
    let report = copy.judge(expect, 2);
    whole.iter().for_each(|(path, bytes)| fs::write(path, bytes).unwrap());
    v(&report, "first_difference").canonical()
}

/// A line counts for the judge exactly when it counts for the product. A line that fits nothing is no contradiction,
/// and an action without a line of its own is one whose origin nobody knows.
#[test]
fn a_note_counts_when_it_counts_for_the_product() {
    let write = |copy: &Copy, last: bool, landed: fn(usize) -> usize| {
        let mut s = Solve::new(&copy.folder);
        s.word(&[1]);
        s.fail_note(landed);
        s.word(&[2]);
        if !last {
            s.word(&[3]);
        }
        s.close()
    };
    let faults: [(&str, fn(usize) -> usize, i32); 4] =
        [("landed", |n| n, 0), ("without-its-end", |n| n - 1, 0), ("cut", |_| 40, 4), ("nothing", |_| 0, 4)];
    for (name, landed, exit) in faults {
        for last in [false, true] {
            let copy = Copy::new(&format!("note-{name}-{last}"));
            let expect = write(&copy, last, landed);
            let all = if last { vec![1, 2] } else { vec![1, 2, 3] };
            assert_eq!(known(&copy.folder) == all, exit == 0, "{name}");
            let report = copy.judge(&expect, exit);
            assert_eq!(exit == 4, v(&report, "first_difference").canonical().contains("origin of action 2"), "{name}");
        }
    }

    let copy = Copy::new("notes");
    let expect = write(&copy, false, |n| n);
    let notes = copy.folder.join("notes");
    let text = fs::read_to_string(&notes).unwrap();
    let lines: Vec<_> = text.split_inclusive('\n').filter(|line| line.len() > 1).collect();
    let [a, b, c] = lines[..] else { panic!("{text}") };
    let foreign = b.replace(&b[11..75], &"0".repeat(64));
    let (loose, late) = (b.replace(",", ", "), b.replace("\"utc\":\"2", "\"utc\":\"3"));
    let long = "x".repeat(5000) + "\n";
    for (name, bytes, ignored) in [
        ("whole", [a, b, c].concat(), Some(0)),
        ("the line of a frame that the journal lost", [a, &foreign, b, c].concat(), Some(1)),
        ("such a line at the end", [a, b, c, &foreign].concat(), Some(1)),
        ("no line at all", [a, "\n[]\nnull\n", b, &long, c].concat(), Some(3)),
        ("another order", [c, a, b].concat(), Some(0)),
        ("a missing line", [a, c].concat(), None),
        ("a missing last line", [a, b].concat(), None),
        ("a foreign line alone", [a, &foreign, c].concat(), None),
        ("a line in another form", [a, &loose, c].concat(), None),
        ("a doubled line", [a, b, b, c].concat(), None),
        ("a doubled last line", [a, b, c, c].concat(), None),
        ("two lines for one action", [a, b, c, &late].concat(), None),
        ("a line behind what the product reads", [a, b, &"x".repeat(4 * 4096), "\n", c].concat(), None),
    ] {
        fs::write(&notes, bytes).unwrap();
        assert_eq!(known(&copy.folder) == [1, 2, 3], ignored.is_some(), "{name}");
        let report = copy.judge(&expect, if ignored.is_some() { 0 } else { 4 });
        if let Some(n) = ignored {
            assert_eq!(v(&report, "ignored_notes"), &Value::Int(n), "{name}");
        }
    }
}

/// The product's texts name the folder in the first and the last case. The judge gives their codes ([`Copy::judge`] looks for
/// the folder in every report and on every stderr).
#[test]
fn no_error_names_a_folder_of_the_machine() {
    let mut copy = Copy::new("private");
    let mut s = Solve::new(&copy.folder);
    s.word(&[1]);
    let expect = s.close();
    let refused = |copy: &Copy, code: &str| {
        let said = v(&copy.judge(&expect, 2), "first_difference").canonical();
        assert!(said.contains(code), "{said}");
    };
    let inner = copy.folder.join("old");
    fs::create_dir_all(inner.join("research")).unwrap();
    fs::write(inner.join("research/session"), "").unwrap();
    refused(&copy, "LG3:capability.grant_mismatch");
    fs::remove_dir_all(inner).unwrap();
    let start = fs::read_dir(copy.folder.join("objects")).unwrap().next().unwrap().unwrap().path();
    let labels = fs::read(&start).unwrap();
    fs::write(&start, "").unwrap();
    refused(&copy, "PS1:input.persistence_format");
    fs::write(&start, labels).unwrap();
    copy.judge(&expect, 0);
    let unfinished = copy.root.join(".closed.1-1.new");
    fs::create_dir(&unfinished).unwrap();
    fs::rename(&copy.folder, unfinished.join("closed")).unwrap();
    copy.folder = unfinished.join("closed");
    refused(&copy, "PS1:input.persistence_format");
}

#[test]
fn a_reset_ends_at_solved_and_a_start_is_the_first_action() {
    let copy = Copy::new("reset");
    let mut s = Solve::new(&copy.folder);
    s.word(&[1, 2, -3]);
    s.reset(); // 2
    s.word(&[5]);
    s.reset(); // 4: back to 2
    s.reset(); // 5: at solved, a record
    s.step("session.undo");
    s.step("session.undo");
    s.step("session.redo"); // 8
    s.word(&[7]);
    s.cross("jumble.on");
    s.pose(9);
    s.reset(); // 12: at the solved poses
    s.reset(); // 13
    s.cross("jumble.off");
    s.word(&[4]); // 15
    s.set("sample", "value"); // 16
    let expect = s.close();
    let report = copy.judge(&expect, 0);
    let a = actions(&report);
    for (order, kind) in [(2, "reset"), (4, "reset"), (5, "record"), (12, "reset"), (13, "record")] {
        assert_eq!(v(a[order - 1], "row"), &text("session.reset"));
        assert_eq!(v(a[order - 1], "kind"), &text(kind));
    }
    let (reset, yes) = (|tx: &mut Value| *change(tx, "row") = text("session.reset"), Value::Bool(true));
    // Two words and a record, each said to be a confirmed reset, but none ends at solved.
    for order in [9, 15, 16] {
        let said = forged(&copy, &expect, order, |tx| {
            reset(tx);
            *change(tx, "confirm") = yes.clone();
        });
        assert!(said.contains("reset"), "{said}");
    }
    let no = |tx: &mut Value| *change(tx, "confirm") = Value::Bool(false);
    assert!(forged(&copy, &expect, 2, no).contains("confirm"));
    assert!(forged(&copy, &expect, 5, no).contains("confirm"));
    for row in ["session.new", "session.practice"] {
        let said = forged(&copy, &expect, 5, |tx| *change(tx, "row") = text(row));
        assert!(said.contains("start"), "{said}");
    }
}

/// A solve that a scramble began, solved again by the solver's own turns, undone, redone and scrambled once more.
#[test]
fn a_scramble_is_replayed_and_solved_again() {
    let copy = Copy::new("scramble");
    let mut s = Solve::new(&copy.folder);
    s.send("session.new", object([("session", text("proof-a")), ("confirm", Value::Bool(true))]));
    let word = s.scramble(7, 3); // 2 stages it, 3 commits it
    let mut s = s.reopen();
    // A half-turn undoes itself.
    word.iter().rev().for_each(|&m| s.turn(if m % 2 == 0 { -m } else { m })); // 4 to 6
    for _ in 0..4 {
        s.step("session.undo"); // 7 to 10
    }
    s.step("session.redo"); // 11
    s.reset(); // 12
    assert_eq!(s.scramble(7, 3), word); // 13 and 14: the first commit has emptied the draft
    let report = copy.judge(&s.close(), 0);
    let a = actions(&report);
    assert_eq!(a.len(), 14);
    assert_eq!((v(a[1], "row"), v(a[1], "kind")), (&text("session.scramble"), &text("record")));
    assert_eq!(v(a[1], "after"), v(a[0], "after"), "the row moves nothing");
    let made = object([
        ("kind", text("scramble")),
        ("generator", text("c600-scramble-1")),
        ("length", Value::Int(3)),
        ("seed", Value::Int(7)),
    ]);
    let steps = Value::Array(word.iter().copied().map(Value::Int).collect());
    for order in [3, 14] {
        let row = a[order - 1];
        assert_eq!((v(row, "kind"), v(row, "origin"), v(row, "steps")), (&text("word"), &made, &steps), "{order}");
    }
    for order in [10, 11] {
        assert_eq!((v(a[order - 1], "target"), v(a[order - 1], "origin")), (&Value::Int(3), &made), "{order}");
    }
    assert_eq!(v(a[5], "after"), v(a[0], "after"), "solved again");
    assert_ne!(v(a[2], "after"), v(a[0], "after"));
}

/// The table got the setup slot's two rows. A solve that was recorded without them is judged as before, and a record under
/// the one that writes is read as every workspace row's is; the search writes nothing, so nothing is recorded under it.
#[test]
fn the_setup_rows_change_no_recorded_solve() {
    let copy = Copy::new("setup-rows");
    let mut s = Solve::new(&copy.folder);
    s.set("own", "before"); // 1
    s.word(&[3, -4]); // 2
    s.step("session.undo"); // 3
    let mut expect = s.close();
    let before = copy.judge(&expect, 0);
    assert_eq!(actions(&before).len(), 3);
    forge(&copy, 1, |tx| *change(tx, "row") = text("setup.search"));
    let said = copy.judge(&expect, 4).canonical();
    assert!(said.contains("unsupported transaction record on setup.search"), "{said}");
    forge(&copy, 1, |tx| *change(tx, "row") = text("setup.row.use"));
    *change(&mut expect, "journal") = text(&c600_digest::sha256_hex(&fs::read(copy.folder.join("journal")).unwrap()));
    let after = copy.judge(&expect, 0);
    for (a, b) in actions(&before).into_iter().zip(actions(&after)) {
        assert_eq!((v(a, "kind"), v(a, "before"), v(a, "after")), (v(b, "kind"), v(b, "before"), v(b, "after")));
    }
}

/// The origin of a scramble has the fields that the product writes, each of its type and in its range, and no other.
/// A part of a scramble is no origin, since a scramble is committed and undone only as a whole.
#[test]
fn a_scramble_s_origin_has_its_own_fields_and_no_other() {
    let copy = Copy::new("scramble-origin");
    let mut s = Solve::new(&copy.folder);
    s.scramble(7, 2);
    let mut expect = s.close();
    // Nothing here needs the exact model, which takes the most time to load.
    let Value::Object(fields) = &mut expect else { panic!() };
    fields.remove("jumble");
    let notes = copy.folder.join("notes");
    let whole = fs::read_to_string(&notes).unwrap();
    let line = whole.lines().find(|line| line.contains("c600-scramble-1")).unwrap();
    let judge = |name: &str, exit: i32, edit: &dyn Fn(&mut Value)| {
        let mut note = json::parse(line.as_bytes()).unwrap();
        edit(change(&mut note, "origin"));
        fs::write(&notes, whole.replace(line, &note.canonical())).unwrap();
        let said = v(&copy.judge(&expect, exit), "first_difference").canonical();
        println!("{name}: {said}");
        said
    };
    fn put(origin: &mut Value, key: &str, value: Option<Value>) {
        let Value::Object(fields) = origin else { panic!() };
        fields.remove(key);
        fields.extend(value.map(|value| (key.to_owned(), value)));
    }
    judge("as written", 0, &|_| ());
    judge("a later generator, the longest word and the largest seed", 0, &|origin| {
        put(origin, "generator", Some(text("c600-scramble-2")));
        put(origin, "length", Some(Value::Int(10_000)));
        put(origin, "seed", Some(Value::Int(i64::MAX)));
    });
    for key in ["generator", "length", "seed"] {
        assert!(judge("a missing field", 2, &|origin| put(origin, key, None)).contains(key));
        assert!(judge("null", 2, &|origin| put(origin, key, Some(Value::Null))).contains(key));
    }
    let wrong = [
        ("generator", text("")),
        ("generator", Value::Int(1)),
        ("length", text("2")),
        ("length", Value::Int(0)),
        ("length", Value::Int(10_001)),
        ("seed", text("7")),
        ("seed", Value::Int(-1)),
    ];
    for (key, value) in wrong {
        let said = judge("a wrong field", 2, &|origin| put(origin, key, Some(value.clone())));
        assert!(said.contains(key), "{said}");
    }
    let said = judge("another field", 2, &|origin| put(origin, "phase", Some(text("Core"))));
    assert!(said.contains("origin fields"), "{said}");
    let said = judge("a part of it", 2, &|origin| {
        let from = origin.clone();
        let part = [("kind", text("part")), ("first", Value::Int(1)), ("of", Value::Int(2)), ("from", from)];
        *origin = object(part);
    });
    assert!(said.contains("part origin"), "{said}");
}

#[test]
fn each_action_is_the_shells() {
    let copy = Copy::new("caller");
    let mut s = Solve::new(&copy.folder);
    s.word(&[1]);
    s.set("sample", "value");
    s.send("protection.orbit.set", object([("orbits", Value::Array(vec![Value::Int(2)]))]));
    s.send("protection.policy.set", object([("policy", text("strict")), ("confirm", Value::Bool(true))]));
    s.layout();
    s.step("layout.undo");
    let expect = s.close();
    copy.judge(&expect, 0);
    for order in 1..=6 {
        let run = |tx: &mut Value| *change(tx, "caller") = object([("runtime", text("run-1"))]);
        assert!(forged(&copy, &expect, order, run).contains("shell"), "action {order}");
    }
}

#[test]
fn no_command_gesture_or_epoch_comes_twice() {
    let copy = Copy::new("twice");
    let mut s = Solve::new(&copy.folder);
    for i in 1..=4 {
        s.word(&[i]);
    }
    s.rollback(1, false); // 5 to 7, back
    s.rollback(2, false); // 8, forward
    let mut s = s.reopen();
    s.word(&[-9]); // 9
    let s = s.reopen();
    let expect = s.close();
    let report = copy.judge(&expect, 0);
    let command = |order: usize| v(actions(&report)[order - 1], "command").as_str().unwrap().to_owned();
    let gesture = |order: usize| command(order).split_once('#').unwrap().0.to_owned();
    assert_ne!(gesture(5), gesture(8));
    for (order, name) in [
        (9, command(1)),          // a command's
        (9, command(7)),          // a step's
        (8, gesture(5) + "#1/1"), // an earlier gesture's, with another count
        (8, command(2) + "#1/1"), // a gesture under the name of a command
    ] {
        let said = forged(&copy, &expect, order, |tx| *change(tx, "command") = text(&name));
        assert!(said.contains("twice"), "{said}");
    }

    let path = copy.folder.join("journal");
    let mut payloads = scan(&fs::read(&path).unwrap()).payloads;
    let first = v(&json::parse(&payloads[0]).unwrap(), "epoch").clone();
    let mut last = json::parse(payloads.last().unwrap()).unwrap();
    assert_eq!(v(&last, "record"), &text("command_epoch"));
    *change(&mut last, "epoch") = first;
    *payloads.last_mut().unwrap() = last.canonical().into_bytes();
    fs::write(&path, payloads.iter().flat_map(|p| frame(p)).collect::<Vec<_>>()).unwrap();
    assert!(v(&copy.judge(&expect, 2), "first_difference").canonical().contains("epoch"));
}

/// `twist.apply` keeps the exact rotation of its menu item, so a solve with a single turn needs the menu's identity.
#[test]
fn a_turn_needs_the_menu_of_the_expectation() {
    let copy = Copy::new("menu");
    let mut s = Solve::new(&copy.folder);
    s.word(&[1]);
    s.turn(2);
    let expect = s.close();
    copy.judge(&expect, 0);
    let mut absent = expect.clone();
    let Value::Object(fields) = &mut absent else { panic!() };
    fields.remove("jumble");
    let report = copy.judge(&absent, 4);
    assert_eq!(v(&report, "actions"), &Value::Int(2));
    assert!(v(&report, "first_difference").canonical().contains("jumble"));
}

/// An arrangement by hand is stored in the layout's record and is no step: the undo and the redo of the layout, which a
/// script's run made, stay what they were (owner, 31 December 2026, Q2.3). An earlier build did not say so of the
/// action.
#[test]
fn an_arrangement_by_hand_is_no_step_of_the_layout() {
    for (older, history) in [(false, "none"), (true, "layout")] {
        an_arrangement_by_hand(older, history);
    }
}

fn an_arrangement_by_hand(older: bool, history: &str) {
    let copy = Copy::new(if older { "by-hand-older" } else { "by-hand" });
    let mut s = Solve::new(&copy.folder);
    let hand = |layout: &str| object([("layout", object([("hand1", text(layout))]))]);
    s.layout();
    s.layout();
    s.step("layout.undo");
    s.send("work.layout.set", hand("AAAAYWJj"));
    s.step("layout.redo");
    s.send("work.layout.set", hand("AAAAZGVm"));
    s.step("layout.undo");
    let expect = if older { s.older() } else { s }.close();
    let report = copy.judge(&expect, 0);
    let a = actions(&report);
    for at in [3, 5] {
        assert_eq!(v(a[at], "layout"), v(a[at - 1], "layout"), "action {at}");
        assert_eq!((v(a[at], "stored_layout"), v(a[at], "history")), (&Value::Bool(true), &text(history)));
        assert_eq!(v(a[at], "layout_digest"), v(a[at - 1], "layout_digest"), "action {at}");
        assert_ne!(v(a[at], "arranged"), v(a[at - 1], "arranged"), "action {at}");
    }
    if !older {
        return;
    }
    // The same data under another row is a step of that row's history, as the command layer's `hand_record` has it.
    forge(&copy, 4, |tx| *change(tx, "row") = text("workspace.set"));
    let report = copy.judge(&expect, 2);
    let a = actions(&report);
    assert_ne!(v(a[3], "moves"), v(a[2], "moves"), "a step of another row counts as an arrangement by hand");
}

/// The window writes its record of what stands after every step of the layout, also after an undo and a redo. It has the steps of
/// this opening in it, so it is another one each time. The steps themselves give the same layout again, and the record is told apart.
#[test]
fn the_windows_own_record_changes_no_step_of_the_layout() {
    let copy = Copy::new("own-record");
    let mut s = Solve::new(&copy.folder);
    let kept = |s: &mut Solve, data: &str| _ = s.send("work.layout.set", object([("layout", object([("hand1", text(data))]))]));
    s.layout(); // 1
    kept(&mut s, "AAAAYWJj");
    s.step("layout.undo"); // 3
    kept(&mut s, "AAAAZGVm");
    let mut s = s.reopen();
    s.step("layout.redo"); // 5
    kept(&mut s, "AAAAZ2hp");
    // A run of a script that the window keeps is a step in the same record. Its undo puts the window's own one back.
    kept(&mut s, "YWJj"); // 7
    kept(&mut s, "AAAAamts");
    s.step("layout.undo"); // 9
    kept(&mut s, "AAAAbW5v");
    s.step("layout.redo"); // 11
    let report = copy.judge(&s.close(), 0);
    let a = actions(&report);
    let of = |order: usize, key: &str| v(a[order - 1], key).clone();
    assert_eq!([2, 5, 6, 9].map(|order| of(order, "layout_digest")), [1, 1, 1, 1].map(|order| of(order, "layout_digest")));
    assert_eq!((of(11, "layout_digest"), of(3, "layout_digest")), (of(7, "layout_digest"), of(4, "layout_digest")));
    assert!(of(1, "layout_digest") != of(3, "layout_digest") && of(7, "layout_digest") != of(6, "layout_digest"));
    let own = |order: usize| of(order, "arranged");
    assert_eq!([1, 7, 11].map(own), [1, 1, 1].map(|_| Value::Null));
    assert_eq!((own(3), own(5), own(9)), (own(2), own(4), own(6)));
    let all: std::collections::BTreeSet<_> = [2, 4, 6, 8, 10].into_iter().map(|order| own(order).canonical()).collect();
    assert_eq!(all.len(), 5);
}

/// The share of a pane and the size of a text are no integers. The solve has such a number as it is, and a log of it as `{"f64": …}`.
#[test]
fn a_layout_may_hold_a_number_that_is_no_integer() {
    let copy = Copy::new("fractions");
    let mut s = Solve::new(&copy.folder);
    s.word(&[5]);
    for payload in [r#"{"ratio":0.6,"sizes":[1.25,-0.5,1e-3,3]}"#, r#"{"ratio":{"f64":"3fe3333333333333"},"sizes":[{"f64":"3ff4000000000000"}]}"#] {
        s.layout_of(json::parse(payload.as_bytes()).unwrap());
    }
    s.step("layout.undo");
    s.step("layout.redo");
    let expect = s.reopen().close();
    let report = copy.judge(&expect, 0);
    let digests: Vec<_> = actions(&report).iter().map(|e| v(e, "layout_digest")).collect();
    assert_eq!((digests[1], digests[2]), (digests[3], digests[4]), "an undo and a redo give the numbers back");
    assert!(digests[1] != digests[2] && digests[0] != digests[1]);
}

/// A write cuts the steps of the other history that wrote the same record, and an undo gives back the value before. A
/// solve of an earlier build: every write that is none of the layout is a step among the moves.
#[test]
fn writes_cut_the_other_history_and_undo_to_the_value_before() {
    let copy = Copy::new("writes");
    let mut s = Solve::new(&copy.folder);
    let policy = |name: &str| object([("policy", text(name)), ("confirm", Value::Bool(true))]);
    s.set("sample", "a");
    s.send("protection.policy.set", policy("strict"));
    s.layout();
    s.set("sample", "b");
    s.step("layout.undo");
    s.set("theme", "mine"); // 6: the layout's redo goes
    s.send("protection.policy.set", policy("net"));
    s.word(&[1]);
    let mut s = s.older();
    for _ in 0..3 {
        s.step("session.undo");
    }
    s.layout(); // 12: the redo of 6 goes, those of 7 and 8 stay
    let hints = [c600_command::Direction::Undo, c600_command::Direction::Redo];
    let left = hints.map(|d| s.layer.undo_hint(d).unwrap().target as i64);
    let mut s = s.reopen();
    for _ in 0..4 {
        s.step("session.undo"); // 4, 2 and 1, and nothing else
        if s.layer.undo_hint(hints[0]).is_none() {
            break;
        }
    }
    s.step("session.redo");
    let report = copy.judge(&s.close(), 0);
    let a = actions(&report);
    let stack = |order: usize, name: &str| v(a[order - 1], name).clone();
    assert_eq!(stack(5, "layout"), object([("undo", Value::Null), ("redo", Value::Int(3))]));
    assert_eq!(stack(6, "layout"), object([("undo", Value::Null), ("redo", Value::Null)]));
    assert_eq!(stack(11, "moves"), object([("undo", Value::Int(4)), ("redo", Value::Int(6))]));
    let [undo, redo] = left.map(Value::Int);
    assert_eq!(redo, Value::Int(7));
    assert_eq!(stack(12, "moves"), object([("undo", undo), ("redo", redo)]));
}

#[test]
fn stretches_of_a_long_solve() {
    let copy = Copy::new("long");
    let mut s = Solve::new(&copy.folder);
    s.stretch(0);
    s.episode(0, true);
    let mut s = s.reopen();
    s.stretch(1);
    s.episode(1, false);
    s.step("session.undo"); // out of the second episode's exit
    s.cross("jumble.off");
    s.word(&[8, 9]);
    s.cross("jumble.on");
    s.pose(10);
    s.cross("jumble.off");
    let report = copy.judge(&s.close(), 0);
    let macros = actions(&report).iter().filter(|a| v(v(a, "origin"), "kind") == &text("macro")).count();
    assert_eq!(macros, 2);
}

#[test]
fn coset_factored_jumble_after_lattice_prefix() {
    let copy = Copy::new("coset-prefix");
    let mut s = Solve::new(&copy.folder);
    // 100 lattice turns before entering Jumble.
    let prefix: Vec<i64> = (0..100).map(|i| 1 + (i * 179 + 3) % 1200).collect();
    s.word(&prefix);
    s.cross("jumble.on");
    // A single jumble word with a leading lattice prefix (20 turns) followed by off-lattice jumble turns and a lattice turn.
    let mut mixed: Vec<(Value, Value)> = (0..20).map(|i| s.jumble_item(1 + (i * 73 + 5) % 1200)).collect();
    mixed.push(s.jumble_binding(0, 12));
    mixed.push(s.jumble_binding(0, 12));
    mixed.push(s.jumble_item(1)); // lattice turn while off-lattice
    mixed.push(s.jumble_binding(0, 12));
    s.jumble_word(mixed);
    let mut s = s.reopen();
    // Undo back to lattice, redo off-lattice, undo again and exit Jumble cleanly.
    s.step("session.undo");
    s.step("session.redo");
    s.step("session.undo");
    s.cross("jumble.off");
    s.word(&[-prefix[99]]);
    let report = copy.judge(&s.close(), 0);
    let a = actions(&report);
    assert_eq!(v(a[2], "kind"), &text("word"));
    assert_eq!(v(a[2], "after_domain"), &text("jumble"));
    assert_eq!(v(a[4], "after"), v(a[2], "after"));
    assert_eq!(v(a[5], "after"), v(a[1], "after"));
}

/// Invariant 8: The judge accepts a journal that the program wrote with `jumble.scramble` (stage, preview, commit,
/// undo, redo, reopen) and refuses one whose scramble origin has altered, missing, or extra fields.
#[test]
fn jumble_scramble_journal_passes_and_altered_origin_refused() {
    let copy = Copy::new("jumble-scramble");
    let mut s = Solve::new(&copy.folder);
    s.cross("jumble.on");
    s.jumble_scramble(17, 5);
    let mut s = s.reopen();
    s.step("session.undo");
    s.step("session.redo");
    let expect = s.close();
    let report = copy.judge(&expect, 0);
    let a = actions(&report);
    assert_eq!(v(a[1], "row"), &text("jumble.scramble"));
    assert_eq!(v(a[2], "row"), &text("jumble.word.commit"));
    assert_eq!(v(v(a[2], "origin"), "kind"), &text("scramble"));
    assert_eq!(v(v(a[2], "origin"), "lattice_length"), &Value::Int(10_000));
    assert_eq!(v(v(a[2], "origin"), "length"), &Value::Int(5));
    assert_eq!(v(v(a[2], "origin"), "seed"), &Value::Int(17));
    assert_eq!(v(a[4], "after"), v(a[2], "after"));

    // Mutating the scramble origin in notes (extra field, missing field, wrong lattice_length, part of scramble) is refused.
    let notes_path = copy.folder.join("notes");
    let original_notes = fs::read_to_string(&notes_path).unwrap();
    let good_origin = r#"{"generator":"c600-jumble-scramble-10000-1","kind":"scramble","lattice_length":10000,"length":5,"seed":17}"#;
    assert!(original_notes.contains(good_origin), "expected jumble scramble origin in notes");
    for bad_origin in [
        r#"{"extra":1,"generator":"c600-jumble-scramble-10000-1","kind":"scramble","lattice_length":10000,"length":5,"seed":17}"#,
        r#"{"generator":"c600-jumble-scramble-10000-1","kind":"scramble","lattice_length":0,"length":5,"seed":17}"#,
        r#"{"generator":"c600-jumble-scramble-10000-1","kind":"scramble","lattice_length":null,"length":5,"seed":17}"#,
        r#"{"generator":"","kind":"scramble","lattice_length":10000,"length":5,"seed":17}"#,
        r#"{"first":1,"from":{"generator":"c600-jumble-scramble-10000-1","kind":"scramble","lattice_length":10000,"length":5,"seed":17},"kind":"part","of":5}"#,
    ] {
        fs::write(&notes_path, original_notes.replace(good_origin, bad_origin)).unwrap();
        copy.judge(&expect, 2);
    }
    fs::write(&notes_path, &original_notes).unwrap();
    copy.judge(&expect, 0);
}

/// The long solve of the README's table: `K2_STRETCHES` stretches, and an episode of Jumble after each `K2_EPISODES`.
#[test]
#[ignore = "release workload generation, run separately from the measured processes"]
fn release_long() {
    let root = PathBuf::from(std::env::var_os("K2_MEASURE_DIR").unwrap());
    fs::create_dir_all(&root).unwrap();
    let [stretches, episodes] =
        ["K2_STRETCHES", "K2_EPISODES"].map(|name| std::env::var(name).unwrap().parse::<i64>().unwrap());
    let name = format!("long-{stretches}-{episodes}");
    let mut s = Solve::new(&root.join(&name));
    for i in 0..stretches {
        s.stretch(i);
        if i % episodes == episodes - 1 {
            s.episode(i, i + 1 == episodes);
        }
        if i % 50 == 49 {
            s = s.reopen();
        }
    }
    fs::write(root.join(format!("{name}.json")), s.close().canonical()).unwrap();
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

/// The desk of this build beside the moves, and what an earlier build left there. A new change of the desk takes over
/// the older steps that wrote its records, a lock takes the older locks out of the moves, and each step gives back the
/// value before.
#[test]
fn the_desk_is_replayed_and_takes_over_what_an_earlier_build_left_among_the_moves() {
    let copy = Copy::new("desk");
    let mut s = Solve::new(&copy.folder);
    let policy = |name: &str| object([("policy", text(name)), ("confirm", Value::Bool(true))]);
    s.set("sample", "a");
    s.send("protection.policy.set", policy("strict"));
    s.set("sample", "b");
    s.set("other", "x");
    s.word(&[1]);
    let mut s = s.older();
    let mut told = Vec::new();
    let mut note = |s: &Solve| {
        let top = |hint: Option<c600_command::ActionHint>| hint.map_or(Value::Null, |h| Value::Int(h.target as i64));
        let both = |undo, redo| object([("undo", top(undo)), ("redo", top(redo))]);
        let (back, on, layer) = (c600_command::Direction::Undo, c600_command::Direction::Redo, &s.layer);
        let at = layer.position();
        let counts = [at.moves.undo, at.moves.redo, at.desk.undo, at.desk.redo, at.layout.undo, at.layout.redo];
        let moves = both(layer.undo_hint(back), layer.undo_hint(on));
        told.push((at.order as usize, moves, both(layer.desk_hint(back), layer.desk_hint(on)), counts));
    };
    note(&s);
    s.set("sample", "c"); // 6 takes over 1 and 3
    note(&s);
    s.step("desk.undo");
    s.step("desk.undo"); // 3
    s.step("session.undo"); // the turn, beneath which 4 and 2 are left
    note(&s);
    s.step("desk.redo"); // 3 again
    s.word(&[2, 5]); // 11: the moves' redo goes and no other
    note(&s);
    let mut s = s.reopen();
    s.send("protection.policy.set", policy("net")); // 12 takes 2 out of the moves and is a step of nothing
    note(&s);
    s.layout(); // 13 writes a record of its own
    s.set("theme", "mine"); // 14 writes the layout's, whose step goes
    note(&s);
    s.step("desk.undo");
    s.step("session.undo");
    s.step("session.undo"); // 4, which nothing took over
    note(&s);
    let expect = s.close();
    let report = copy.judge(&expect, 0);
    let a = actions(&report);
    let counted: Vec<_> = told.iter().map(|one| (one.0, one.3)).collect();
    let counts = [
        (5, [5, 0, 0, 0, 0, 0]),
        (6, [3, 0, 3, 0, 0, 0]),
        (9, [2, 1, 1, 2, 0, 0]),
        (11, [3, 0, 2, 1, 0, 0]),
        (12, [2, 0, 2, 1, 0, 0]),
        (14, [2, 0, 3, 0, 0, 0]),
        (17, [0, 2, 2, 1, 0, 0]),
    ];
    assert_eq!(counted, counts);
    for (order, moves, desk, _) in &told {
        assert_eq!((v(a[order - 1], "moves"), v(a[order - 1], "desk")), (moves, desk), "after action {order}");
    }
    let stands: Vec<_> = a[5..].iter().map(|action| v(action, "history").as_str().unwrap()).collect();
    let (moves, desk) = ("moves", "desk");
    assert_eq!(stands, [desk, desk, desk, moves, desk, moves, "none", "layout", desk, desk, moves, moves]);
}

/// A practice copy of the present state, with its locks and policy, turned in, rolled back to its start and taken
/// forward. In the copy of an earlier build the lock that was opened is a step on the way.
#[test]
fn a_practice_copy_of_the_present_state_is_replayed() {
    for older in [false, true] {
        a_practice_copy(older);
    }
}

fn a_practice_copy(older: bool) {
    let copy = Copy::new(if older { "practice-older" } else { "practice" });
    let mut s = Solve::new(&copy.folder).starting();
    let yes = ("confirm", Value::Bool(true));
    s.send("session.practice", object([("session", text("proof-a")), ("fixture", text("digest")), yes.clone()]));
    s.word(&[1, 2, 3]);
    s.send("protection.policy.set", object([("policy", text("strict")), yes]));
    s.send("protection.orbit.set", object([("orbits", Value::Array(vec![Value::Int(3)]))]));
    let mut s = s.reopen();
    s.resume();
    assert_eq!(s.layer.position().moves.undo, 0);
    s.send("protection.orbit.set", object([("orbits", Value::Array(vec![])), ("confirm", Value::Bool(true))]));
    let opened = s.layer.position().order;
    s.word(&[7]);
    s.word(&[9, 8]);
    if older {
        s = s.older();
        s.resume();
    }
    let steps = if older { 3 } else { 2 };
    s.rollback(opened + 3 - steps, false);
    s.step("session.redo");
    let mut s = s.reopen();
    s.resume();
    assert_eq!((s.layer.position().moves.undo, s.layer.position().moves.redo), (2, steps - 2));
    s.rollback(0, false);
    assert_eq!((s.layer.position().moves.undo, s.layer.position().moves.redo), (0, steps), "at the start of practice");
    let expect = s.close();
    let report = copy.judge(&expect, 0);
    let rows: Vec<_> = actions(&report).iter().map(|action| v(action, "kind").as_str().unwrap().to_owned()).collect();
    println!("{rows:?}");
}

/// The record of a macro in the report's action `action`, by its name.
fn macro_pin(action: &Value, name: &str) -> Value {
    let name = format!("macro/{}", c600_digest::sha256_hex(format!("macro/{name}").as_bytes()));
    v(v(v(action, "records"), &name), "pin").clone()
}

/// The solver's things in a practice copy: their write is a record that stands in no history and moves nothing. A macro
/// keeps the version that it has in the solve, so a turn made with it, and a new version of it, are replayed. One that is
/// of a file, or of entries of the solve's history with nothing that says whose they were, is no word of the solver's, and the
/// macros beside it stay the solver's own.
#[test]
fn the_things_of_a_practice_copy_are_replayed() {
    let (from, copy) = (Copy::new("things-solve"), Copy::new("things"));
    let mut s = Solve::new(&from.folder);
    let foreign = |s: &mut Solve, name: &str, block: &str| {
        let record = format!("macro/{name}");
        let value = c600_command::RecordValue { provenance: block.into(), ..s.layer.record(&record).unwrap().clone() };
        s.layer.fault_replace_record(&record, value);
        *s.versions.get_mut(name).unwrap() += 1;
    };
    let word = |moves: &[i64]| {
        object([("recipe", Value::Array(vec![object([("kind", text("word")), ("moves", ints(moves))])]))])
    };
    s.save("m", word(&[1, 2]));
    s.save("m", word(&[3, 4]));
    s.word(&[5]);
    s.word(&[6]);
    let run = s.layer.position().order;
    let entries = object([("first", Value::Int(run as i64 - 1)), ("last", Value::Int(run as i64))]);
    s.save("walked", object([("history", entries)]));
    s.save("theirs", word(&[10]));
    // As a file brings it, and as an older build kept it.
    let theirs = s.layer.record("macro/m").unwrap().provenance.replace(r#""manual""#, r#""import""#);
    foreign(&mut s, "theirs", &theirs);
    foreign(&mut s, "walked", "macro.save");
    let hand = |layout: &str| object([("layout", object([("hand1", text(layout))]))]);
    s.send("work.layout.set", hand("AAAAYWJj"));
    let mut t = Solve::practice_of(&copy.folder, &s);
    t.word(&[7]);
    let mut t = t.reopen();
    t.resume();
    t.play_saved("m");
    let played = t.layer.position().order - 1;
    t.save("m", word(&[9]));
    t.play_saved("m");
    let last = t.layer.position().order - 1;
    t.play_saved("theirs");
    t.play_saved("walked");
    t.send("work.layout.set", hand("AAAAZGVm"));
    let expect = t.close();
    let report = copy.judge(&expect, 0);
    let a = actions(&report);
    assert_eq!((v(a[1], "kind"), v(a[1], "history")), (&text("record"), &text("none")));
    for same in ["after", "moves", "layout", "desk"] {
        assert_eq!(v(a[1], same), v(a[0], if same == "after" { "before" } else { same }), "{same}");
    }
    assert_eq!(v(&macro_pin(a[1], "m"), "version"), &Value::Int(2));
    assert_eq!(v(a[played as usize - 1], "origin_digest"), v(&macro_pin(a[1], "m"), "digest"));
    assert_eq!(v(a[played as usize - 1], "import"), &Value::Null, "the macro beside it makes no word a stranger's");
    let again = a.iter().rfind(|action| v(action, "row") == &text("macro.save")).unwrap();
    assert_eq!(v(&macro_pin(again, "m"), "version"), &Value::Int(3));
    assert_eq!(v(a[last as usize - 1], "origin_digest"), v(&macro_pin(again, "m"), "digest"));
    assert_eq!(v(a[last as usize - 1], "import"), &Value::Null);
    let words: Vec<_> = a.iter().filter(|action| v(action, "row") == &text("operation.execute")).collect();
    let marks: Vec<_> = words.iter().map(|word| v(word, "import").clone()).collect();
    let own = || Value::Null;
    assert_eq!(marks, [own(), own(), own(), text("whole"), text("parts")], "each word has its own mark");

    // At no other place, by no other command, and as no step.
    let row = |tx: &mut Value| *change(tx, "row") = text("session.practice.things");
    for (order, forge_it) in [
        (a.len() as i64, row as fn(&mut Value)),
        (2, |tx| *change(tx, "command") = text("test/99")),
        (2, |tx| *change(tx, "history") = text("desk")),
        (2, |tx| *change(tx, "caller") = object([("runtime", text("r1"))])),
    ] {
        let why = forged(&copy, &expect, order, forge_it);
        let known = ["the solver's things come elsewhere", "whose caller is not the shell"];
        assert!(known.iter().any(|known| why.contains(known)), "{why}");
    }
    let plain = Copy::new("things-nowhere");
    let mut solve = Solve::new(&plain.folder);
    solve.send("work.layout.set", hand("AAAAZGVm"));
    solve.save("theirs", word(&[10]));
    foreign(&mut solve, "theirs", &theirs);
    let only = Copy::new("things-theirs");
    let report = only.judge(&Solve::practice_of(&only.folder, &solve).close(), 0);
    assert_eq!(v(actions(&report)[1], "import"), &text("whole"));
    let why = forged(&plain, &solve.close(), 1, row);
    assert!(why.contains("the solver's things come elsewhere"), "in a solve that is no practice copy: {why}");
}

#[test]
fn attack_practice_notes() {
    let copy = Copy::new("bare-practice");
    let mut s = Solve::new(&copy.folder).starting();
    s.send("session.practice", object([("session", text("proof-a")), ("fixture", text("digest")), ("confirm", Value::Bool(true))]));
    s.word(&[7]);
    drop(s);
    fs::remove_file(copy.folder.join("notes")).unwrap();
    let mut s = Solve::open(&copy.folder);
    s.word(&[6]);
    let report = copy.judge(&s.close(), 0);
    assert_eq!(v(actions(&report)[0],"origin"), &Value::Null);
}

#[test]
fn attack_utc() {
    let copy = Copy::new("calendar");
    let mut s = Solve::new(&copy.folder);
    s.turn(1);
    let expect = s.close();
    let notes = copy.folder.join("notes");
    let mut note = json::parse(&fs::read(&notes).unwrap()).unwrap();
    for bad in ["2026-02-29T09:06:22Z", "2024-01-01T24:10:05Z", "xxxx-12-30T01:03:50Z"] {
        *change(&mut note,"utc") = text(bad);
        fs::write(&notes, note.canonical()+"\n").unwrap();
        copy.judge(&expect, 4);
    }
}

#[test]
fn attack_null_origin() {
    let copy = Copy::new("unknown-origin");
    let mut s = Solve::new(&copy.folder);
    s.word(&[1,2]);
    let expect = s.close();
    let notes = copy.folder.join("notes");
    let mut note = json::parse(&fs::read(&notes).unwrap()).unwrap();
    *change(&mut note,"origin") = Value::Null;
    fs::write(&notes, note.canonical()+"\n").unwrap();
    assert_eq!(v(actions(&copy.judge(&expect, 0))[0],"origin"), &Value::Null);
}

/// The program knows no origin for a draft that names a script's macro beside other turns, or for a word that it gave back and that
/// somebody then entered. The note tells no import either, and it cannot tell that there is none. The journal before it can.
#[test]
fn a_draft_beside_a_scripts_macro_is_proven_free_of_imports_by_the_journal() {
    use c600_command::macros::{literal_digest, Alphabet};
    let producer = |kind: &str| object([("kind", text(kind)), ("entry", text("next")), ("module", object([("sha256", text(&c600_digest::sha256_hex(b"a script")))]))]);
    let block = |kind: &str| object([
        ("author", text("own")), ("block", text("fp17/1")), ("declassified", Value::Array(vec![])),
        ("depends", object([("read_state", text("no"))])), ("legacy", Value::Null), ("parts", Value::Array(vec![])), ("pick", Value::Null),
        ("producer", producer(kind)), ("profile", text("none")),
    ]).canonical() + "\n";
    let recipe = |moves: &[i64]| {
        let moves = Value::Array(moves.iter().copied().map(Value::Int).collect());
        object([("recipe", Value::Array(vec![object([("kind", text("word")), ("moves", moves)])]))])
    };
    let played = |name: &str, kind: &str| {
        let copy = Copy::new(name);
        let mut s = Solve::new(&copy.folder);
        s.layer.run_handed_out(vec![literal_digest(Alphabet::Full, &[1, 3])], &block(kind), None);
        s.save("tool", recipe(&[1, 3]));
        // The macro alone is that macro. Two typed turns stand before it in the second draft.
        s.play_saved("tool");
        let word = object([("text", text("word[+5, +7]"))]);
        s.send("operation.phase.edit", object([("phase", text("Prepare")), ("word", word)]));
        s.play_saved("tool");
        let expect = s.close();
        let report = copy.judge(&expect, 0);
        let words: Vec<Value> = actions(&report).into_iter().filter(|r| v(r, "kind") == &text("word")).cloned().collect();
        let [alone, beside] = &words[..] else { panic!("{}", report.canonical()) };
        assert_eq!(v(v(alone, "origin"), "kind"), &text("macro"));
        (alone.clone(), beside.clone())
    };
    let (alone, beside) = played("scripts-macro", "program");
    assert_eq!([v(&beside, "origin"), v(&beside, "import")], [&Value::Null; 2]);
    assert_eq!([alone.get("nothing_imported"), beside.get("nothing_imported")], [Some(&Value::Bool(true)); 2]);
    // The same draft with an imported macro.
    let (alone, beside) = played("imported-macro", "import");
    assert_eq!([alone.get("nothing_imported"), beside.get("nothing_imported")], [Some(&Value::Bool(false)); 2]);
    assert_eq!(v(&beside, "import"), &text("parts"));
}

#[test]
fn attack_forged_word() {
    let copy = Copy::new("forged-word");
    let mut s = Solve::new(&copy.folder);
    s.word(&[1, 2, 3]);
    let mut expect = s.close();
    forge(&copy, 1, |tx| {
        let Value::Array(recipe) = change(tx, "recipe") else { panic!() };
        let Value::Array(moves) = change(&mut recipe[0], "moves") else { panic!() };
        moves[1] = Value::Int(9);
    });
    *change(&mut expect, "journal") = text(&c600_digest::sha256_hex(&fs::read(copy.folder.join("journal")).unwrap()));
    copy.judge(&expect,2);
}
