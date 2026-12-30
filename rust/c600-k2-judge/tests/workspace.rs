//! J0: recordings and playbacks stand in the journal outside the order of the actions. A solve that holds them replays,
//! also across a restart. One whose recordings do not read whole, or do not fit it, proves nothing.
mod support;
use c600_session::journal::{frame, scan};
use std::fs;
use support::*;

/// What the solver typed as the names of the recordings. No result repeats it.
const CORNER: &str = "Quiet corner";
const MARKS: &str = "Marks #1/play/2";

/// Two turns recorded, stopped and saved as a macro, a restart, the saved version used, and a second recording played.
fn recorded(copy: &Copy) -> Value {
    let mut s = Solve::new(&copy.folder);
    s.word(&[5]);
    s.record(CORNER, |s| {
        s.turn(1);
        s.turn(14);
    });
    s.convert(CORNER, "draft");
    s.save("m", draft());
    let mut s = s.reopen();
    s.play_saved("m");
    s.record(MARKS, |s| {
        s.set("sample", "a");
        s.set("sample", "b");
    });
    s.replay(MARKS);
    s.close()
}

/// The draft that a conversion of [`CORNER`] wrote.
fn draft() -> Value {
    object([("record", text(&format!("draft/recording/{CORNER}")))])
}

#[test]
fn attack_typed_macro_name() {
    let copy = Copy::new("private-origin");
    let mut s = Solve::new(&copy.folder);
    s.save("never-publish",object([("recipe",Value::Array(vec![object([("kind",text("word")),("moves",Value::Array(vec![Value::Int(8)]))])]))]));
    s.play_saved("never-publish");
    let report = copy.judge(&s.close(),0);
    assert!(!report.canonical().contains("never-publish"));
}

#[test]
fn attack_unknown_macro_version() {
    let copy = Copy::new("unknown-version");
    let expect = recorded(&copy);
    let notes = copy.folder.join("notes");
    let whole = fs::read_to_string(&notes).unwrap();
    let altered = whole.replace(r#""version":1"#,r#""version":999"#);
    assert_ne!(whole,altered);
    fs::write(notes,altered).unwrap();
    copy.judge(&expect,4);
}

#[test]
fn sixth_key_import_note_reads_and_old_origin_fields_are_refused() {
    let copy = Copy::new("sixth-key-import");
    let mut s = Solve::new(&copy.folder);
    s.play(&[1, 2]);
    let expect = s.close();
    let path = copy.folder.join("notes");
    let notes = fs::read_to_string(&path).unwrap();
    let mut with_sixth = String::new();
    for (i, line) in notes.lines().enumerate() {
        let mut note = json::parse(line.as_bytes()).unwrap();
        let Value::Object(fields) = &mut note else { panic!() };
        if i == 0 {
            fields.insert("import".into(), text("whole"));
        } else if fields["origin"].get("kind") == Some(&text("macro")) {
            fields.insert("import".into(), text("parts"));
        }
        with_sixth.push_str(&note.canonical());
        with_sixth.push('\n');
    }
    fs::write(&path, &with_sixth).unwrap();
    let report = copy.judge(&expect, 0);
    assert_eq!(actions(&report)[0].get("import"), Some(&text("whole")));
    assert_eq!(actions(&report)[1].get("import"), Some(&text("parts")));
    let word = actions(&report).into_iter().find(|e| v(e, "kind") == &text("word")).unwrap();
    assert_eq!(word.get("import"), Some(&text("parts")));

    // Old origin.imported / origin.imported_parts fields are refused (exit 2).
    let first = notes.lines().next().unwrap();
    for old in ["imported", "imported_parts"] {
        let mut note = json::parse(first.as_bytes()).unwrap();
        let Value::Object(origin) = change(&mut note, "origin") else { panic!() };
        origin.insert(old.into(), Value::Bool(true));
        fs::write(&path, notes.replacen(first, &note.canonical(), 1)).unwrap();
        copy.judge(&expect, 2);
    }
}

#[test]
fn imported_origin_reaches_chronology() {
    let copy = Copy::new("imported-origin");
    let mut s = Solve::new(&copy.folder);
    let import_block = object([
        ("author", text("imported")),
        ("block", text("fp17/1")),
        ("declassified", Value::Array(vec![])),
        ("depends", object([("read_state", text("no"))])),
        ("legacy", Value::Null),
        ("parts", Value::Array(vec![])),
        ("pick", Value::Null),
        ("producer", object([("kind", text("import"))])),
        ("profile", text("none")),
    ])
    .canonical()
        + "\n";
    s.send(
        "workspace.set",
        object([
            ("record", text("stored/in")),
            ("payload", Value::Array(vec![Value::Int(1), Value::Int(2)])),
            ("provenance", text(&import_block)),
        ]),
    );
    s.save("m", object([("record", text("stored/in"))]));
    s.play_saved("m");
    let expect = s.close();
    let report = copy.judge(&expect, 0);
    let a = actions(&report);
    assert_eq!(a[0].get("import"), Some(&text("whole")), "imported stored word");
    assert_eq!(a[1].get("import"), Some(&text("whole")), "saved macro keeps import block");
    assert_eq!(a[2].get("import"), Some(&text("parts")), "pin of imported macro");
    let word = a.into_iter().find(|e| v(e, "kind") == &text("word")).unwrap();
    assert_eq!(word.get("import"), Some(&text("whole")));

    // Strip the sixth key from the notes: the judge still takes the mark from provenance blocks through their parts.
    let notes_path = copy.folder.join("notes");
    let stripped: String = fs::read_to_string(&notes_path)
        .unwrap()
        .lines()
        .map(|line| {
            let mut note = json::parse(line.as_bytes()).unwrap();
            if let Value::Object(fields) = &mut note {
                fields.remove("import");
            }
            note.canonical() + "\n"
        })
        .collect();
    fs::write(&notes_path, stripped).unwrap();
    let report = copy.judge(&expect, 0);
    let word = actions(&report).into_iter().find(|e| v(e, "kind") == &text("word")).unwrap();
    assert_eq!(word.get("import"), Some(&text("whole")));
}

#[test]
fn recording_net_replays_the_surviving_letters() {
    let copy = Copy::new("recording-net");
    let mut s = Solve::new(&copy.folder);
    s.record(CORNER, |s| {
        s.turn(1);
        s.word(&[-1]);
    });
    let report = copy.judge(&s.close(),0);
    let take = v(&report,"entries").as_array().unwrap().iter().find(|r| v(r,"kind")==&text("recording")).unwrap();
    assert_eq!(take.get("steps"),Some(&Value::Array(vec![Value::Int(1),Value::Int(-1)])));
    assert_eq!(take.get("effect_size"),Some(&Value::Int(0)));
}

fn journal(copy: &Copy) -> Vec<Value> {
    let bytes = fs::read(copy.folder.join("journal")).unwrap();
    scan(&bytes).payloads.iter().map(|payload| json::parse(payload).unwrap()).collect()
}

/// Judges the copy with these frames as its journal, puts it back, and gives what the judge says is wrong. The seal of
/// the whole file is left out when `sealed` is not set, as if the change had been there when it was made.
fn altered(copy: &Copy, expect: &Value, frames: &[Value], sealed: bool, exit: i32) -> String {
    let path = copy.folder.join("journal");
    let whole = fs::read(&path).unwrap();
    let bytes: Vec<u8> = frames.iter().flat_map(|value| frame(value.canonical().as_bytes())).collect();
    let mut expect = expect.clone();
    if !sealed {
        *change(&mut expect, "journal") = text(&c600_digest::sha256_hex(&bytes));
    }
    fs::write(&path, bytes).unwrap();
    let report = copy.judge(&expect, exit);
    fs::write(path, whole).unwrap();
    let written = report.canonical();
    assert!(!written.contains("corner") && !written.contains("Marks"), "a text of the solver: {written}");
    v(&report, "first_difference").canonical()
}

/// Writes `value` as an object of the copy and gives its reference.
fn object_of(copy: &Copy, value: &Value) -> Value {
    let name = c600_digest::sha256_hex(value.canonical().as_bytes());
    fs::write(copy.folder.join("objects").join(&name), value.canonical()).unwrap();
    object([("object", text(&name))])
}

#[test]
fn attack_worksheet_with_the_same_macro() {
    let copy = Copy::new("worksheet");
    let mut s = Solve::new(&copy.folder);
    s.record(CORNER, |s| s.turn(3));
    s.convert(CORNER, "draft");
    let expect = s.close();
    let mut frames = journal(&copy);
    let frame = frames.last_mut().unwrap();
    let digest = |f:&Value| c600_digest::sha256_hex(f.canonical().as_bytes());
    let before = digest(frame);
    let written = change(change(change(frame,"transaction"),"record"),"value");
    let bytes = fs::read(copy.folder.join("objects").join(v(written,"object").as_str().unwrap())).unwrap();
    let mut content = json::parse(&bytes).unwrap();
    let worksheet = change(change(&mut content,"payload"),"worksheet");
    *change(change(worksheet,"phases"),"prepare") = Value::Array(vec![Value::Int(1)]);
    *written = object_of(&copy,&content);
    let path = copy.folder.join("notes");
    let notes = fs::read_to_string(&path).unwrap().replace(&before,&digest(frame));
    fs::write(path,notes).unwrap();
    assert!(altered(&copy,&expect,&frames,false,2).contains("recording draft"));
}

#[test]
fn j0_recording_restart() {
    let copy = Copy::new("recording");
    let expect = recorded(&copy);
    let report = copy.judge(&expect, 0);
    let written = report.canonical();
    assert!(!written.contains("corner") && !written.contains("Marks"), "a text of the solver: {written}");
    let entries = v(&report, "entries").as_array().unwrap();
    let of = |kind: &str| entries.iter().filter(|r| v(r, "kind") == &text(kind)).collect::<Vec<_>>();
    let (recordings, playbacks) = (of("recording"), of("playback"));
    assert_eq!(recordings.len(), 2);
    assert!(playbacks.len() >= 3, "a playback writes its state at every step");
    // The frames move nothing: what stands before one stands after it, and the next action goes on from there.
    for row in recordings.iter().chain(&playbacks) {
        assert_eq!(v(row, "before"), v(row, "after"));
        assert!(row.get("number").is_none());
    }
    let used = actions(&report);
    let origin = |row: &Value| v(v(row, "origin"), "kind").clone();
    assert_eq!(used.iter().filter(|row| origin(row) == text("macro")).count(), 1);
    assert_eq!(v(used[2], "steps"), &Value::Array(vec![Value::Int(14)]));

    let frames = journal(&copy);
    let at = |kind: &str| frames.iter().position(|f| f.get("kind") == Some(&text(kind))).unwrap();
    let (recording, playback) = (at("c600-recording-draft"), at("c600-playback-draft"));
    let name = v(v(&frames[recording], "value"), "object").as_str().unwrap().to_owned();
    let path = copy.folder.join("objects").join(&name);
    let bytes = fs::read(&path).unwrap();

    // The object that the recording names is taken away, or is another one.
    fs::remove_file(&path).unwrap();
    assert!(altered(&copy, &expect, &frames, true, 2).contains("object"));
    fs::write(&path, "{}").unwrap();
    assert!(altered(&copy, &expect, &frames, true, 2).contains("object"));
    fs::write(&path, &bytes).unwrap();

    // The file ends cleanly after a whole auxiliary frame: after the recording, and one frame before its end.
    assert_eq!(v(frames.last().unwrap(), "record"), &text("command_workspace"));
    for end in [recording + 1, frames.len() - 1] {
        assert!(altered(&copy, &expect, &frames[..end], false, 4).contains("short journal"));
    }

    // A recording under the same name, whole by itself, that is not the one that was made.
    let mut other = json::parse(&bytes).unwrap();
    let Value::Array(steps) = change(&mut other, "steps") else { panic!() };
    steps.pop();
    let mut swapped = frames.clone();
    *change(&mut swapped[recording], "value") = object_of(&copy, &other);
    assert!(altered(&copy, &expect, &swapped, true, 2).contains("journal"));
    for (field, value) in [("action", Value::Int(1)), ("action", Value::Int(90)), ("request", text("0"))] {
        let mut other = json::parse(&bytes).unwrap();
        let Value::Array(steps) = change(&mut other, "steps") else { panic!() };
        *change(&mut steps[0], field) = value;
        *change(&mut swapped[recording], "value") = object_of(&copy, &other);
        assert!(altered(&copy, &expect, &swapped, false, 2).contains("recording"), "{field}");
    }
    let mut other = json::parse(&bytes).unwrap();
    let Value::Array(steps) = change(&mut other, "steps") else { panic!() };
    let recipe = object([("kind", text("word")), ("moves", Value::Array(vec![Value::Int(2)]))]);
    *change(change(&mut steps[0], "word"), "recipe") = Value::Array(vec![recipe]);
    *change(&mut swapped[recording], "value") = object_of(&copy, &other);
    assert!(altered(&copy, &expect, &swapped, false, 2).contains("recording"), "the letters");

    // A kind that nobody told the judge about, and a playback of a recording that is not there.
    let mut unknown = frames.clone();
    *change(&mut unknown[recording], "kind") = text("c600-corner-draft");
    assert!(altered(&copy, &expect, &unknown, false, 4).contains("kind"));
    let mut without = frames.clone();
    *change(change(&mut without[playback], "value"), "recording") = text(&"0".repeat(64));
    assert!(altered(&copy, &expect, &without, false, 4).contains("playback"));

    // Nothing but the seal of the file binds a frame that stands outside the order of the actions.
    let mut open = expect.clone();
    *change(&mut open, "journal") = Value::Null;
    assert!(v(&copy.judge(&open, 4), "first_difference").canonical().contains("journal"));
    copy.judge(&expect, 0);
}

/// The solver records twice under each of two names, saves and plays each version, and uses the new one and the old one
/// after a restart. Gives the seal and the frames that hold a recording: the corner's two and the marks' two.
fn recorded_again(copy: &Copy) -> (Value, [usize; 4]) {
    let mut s = Solve::new(&copy.folder);
    s.record(CORNER, |s| {
        s.turn(1);
        s.turn(14);
        s.step("session.undo");
        s.turn(9);
    });
    s.convert(CORNER, "draft");
    s.save("old", draft());
    s.record(MARKS, |s| s.set("sample", "a"));
    s.record(CORNER, |s| {
        s.turn(2);
        s.turn(15);
    });
    s.convert(CORNER, "draft");
    s.step("session.undo"); // the draft is the first version's again
    s.save("back", draft());
    s.convert(CORNER, "draft");
    s.save("new", draft());
    s.convert(CORNER, "source");
    s.save("old", draft());
    s.step("session.undo"); // and so is the macro, as its third version
    *s.versions.get_mut("old").unwrap() += 1;
    s.send("recording.play", object([("recording", text(MARKS))])); // does not come to run before the restart
    s.record(MARKS, |s| s.set("sample", "b"));
    let mut s = s.reopen();
    s.replay(MARKS);
    s.play_saved("new");
    s.play_saved("old");
    s.play_saved("back");
    s.word(&[2, 15]); // the letters of the second version, and nothing says where they come from
    s.play_draft(draft()); // the journal keeps the letters alone
    s.word(&[3, 15]);
    let expect = s.close();
    let frames = journal(copy);
    let is = |f: &Value| f.get("kind") == Some(&text("c600-recording-draft"));
    let at: Vec<usize> = (0..frames.len()).filter(|&i| is(&frames[i])).collect();
    (expect, [at[0], at[2], at[1], at[3]])
}

/// To record again under a name that is taken is ordinary use. Both versions stand, and what was saved, played or used
/// is bound to the version that it came from.
#[test]
fn j0_recording_again_under_the_same_name() {
    let copy = Copy::new("again");
    let (expect, at) = recorded_again(&copy);
    let report = copy.judge(&expect, 0);
    let written = report.canonical();
    assert!(!written.contains("corner") && !written.contains("Marks"), "a text of the solver: {written}");
    let frames = journal(&copy);
    let [old, new, a, b] = at.map(|i| v(v(&frames[i], "value"), "object").clone());
    let rows = v(&report, "entries").as_array().unwrap();
    let of = |kind: &str, name: &str| -> Vec<Value> {
        rows.iter().filter(|r| r.get(name) == Some(&text(kind))).map(|r| v(r, "recording").clone()).collect()
    };
    let twice = |kind: &str| {
        rows.iter().filter(|r| v(r, "kind") == &text(kind)).map(|r| v(r, "replaces").clone()).collect::<Vec<_>>()
    };
    assert_eq!(of("recording", "kind"), [&old, &a, &new, &b].map(Value::clone));
    assert_eq!(twice("recording"), [Value::Null, Value::Null, old.clone(), a.clone()]);
    let played = of("playback", "kind");
    assert_eq!((played.first(), played.last()), (Some(&a), Some(&b)));
    // The playback that the restart cut off ends after the second version was made, and still is one of the first.
    let ended = rows.iter().rposition(|r| v(r, "kind") == &text("playback") && v(r, "recording") == &a);
    assert!(ended > rows.iter().position(|r| r.get("replaces") == Some(&a)));
    assert_eq!(of("recording.convert", "row"), [&old, &new, &new, &new].map(Value::clone));
    assert_eq!(of("macro.save", "row"), [&old, &old, &new, &new].map(Value::clone));
    assert_eq!(of("operation.execute", "row"), [new, old.clone(), old, text("unsaid"), text("unsaid"), Value::Null]);
    assert!(of("twist.apply", "row").iter().all(|said| said == &Value::Null));

    // A recording that is written twice, as after a write whose fate was unknown, takes no other's place.
    let (mut twice, mut longer) = (frames.clone(), expect.clone());
    twice.insert(at[3], frames[at[3]].clone());
    *change(&mut longer, "frames") = Value::Int(twice.len() as i64);
    altered(&copy, &longer, &twice, false, 0);
}

/// A macro that is saved from one entry of the history is of the recording that this entry is of, and of none when the
/// entry says none. One of more entries is of none. A scramble is no macro, and where the entry's note calls its turns a
/// program's or a scramble's, neither the entry nor the macro has the version.
#[test]
fn j0_a_macro_saved_from_the_history() {
    let copy = Copy::new("from-history");
    let mut s = Solve::new(&copy.folder);
    s.record(CORNER, |s| {
        s.turn(1);
        s.turn(14);
    });
    s.convert(CORNER, "draft");
    s.save("m", draft());
    let entries = |first: u64, last: u64| {
        object([("history", object([("first", Value::Int(first as i64)), ("last", Value::Int(last as i64))]))])
    };
    s.play_saved("m");
    // Each empties the draft after its commit.
    let committed = |s: &Solve| s.layer.position().order - 1;
    let played = committed(&s);
    s.word(&[3]);
    let typed = s.layer.position().order;
    s.save("again", entries(played, played));
    s.save("typed", entries(typed, typed));
    s.save("both", entries(played, typed));
    let mut s = s.reopen();
    s.play_saved("again");
    s.scramble(7, 3);
    let scramble = s.layer.position().order;
    s.refused(
        "macro.save",
        object([("confirm", Value::Bool(true)), ("name", text("no")), ("word", entries(scramble, scramble))]),
    );
    let expect = s.close();

    let of = |row: &str| -> Vec<Value> {
        let report = copy.judge(&expect, 0);
        actions(&report).iter().filter(|r| v(r, "row") == &text(row)).map(|r| v(r, "recording").clone()).collect()
    };
    let version = of("macro.save")[0].clone();
    assert!(version.as_str().is_some_and(|version| version.len() == 64));
    let none = Value::Null;
    assert_eq!(of("macro.save"), [version.clone(), version.clone(), none.clone(), none.clone()]);
    assert_eq!(of("operation.execute"), [version.clone(), none.clone(), version.clone(), none.clone()]);

    let notes = copy.folder.join("notes");
    let whole = fs::read_to_string(&notes).unwrap();
    let line = whole.lines().find(|line| line.contains(r#""record":"macro/m""#)).unwrap();
    let script = object([("document", Value::Null), ("kind", text("script")), ("source", Value::Null)]);
    let scramble = object([
        ("generator", text("c600-scramble-1")),
        ("kind", text("scramble")),
        ("length", Value::Int(2)),
        ("seed", Value::Int(7)),
    ]);
    for origin in [script, scramble] {
        let mut note = json::parse(line.as_bytes()).unwrap();
        *change(&mut note, "origin") = origin.clone();
        fs::write(&notes, whole.replace(line, &note.canonical())).unwrap();
        let said = of("macro.save");
        assert_eq!((&said[0], said[1] == version), (&version, false), "{}", origin.canonical());
        assert!(of("operation.execute").iter().all(|said| said != &version), "{}", origin.canonical());
    }
}

/// A version that is told in the place of another one.
#[test]
fn j0_a_version_in_the_place_of_another() {
    let copy = Copy::new("versions");
    let (expect, [old, new, a, b]) = recorded_again(&copy);
    let frames = journal(&copy);
    let with = |change_it: &dyn Fn(&mut Vec<Value>)| {
        let mut frames = frames.clone();
        change_it(&mut frames);
        frames
    };
    let value = |i: usize| v(&frames[i], "value").clone();
    // The first frame names the record of the second, which nobody had made then, and the other way round.
    let early = with(&|f| *change(&mut f[old], "value") = value(new));
    assert!(altered(&copy, &expect, &early, false, 2).contains("does not stand before it"));
    let late = with(&|f| *change(&mut f[new], "value") = value(old));
    assert!(altered(&copy, &expect, &late, false, 2).contains("a conversion of another recording"));
    // The first frame is taken out.
    let without = with(&|f| drop(f.remove(old)));
    assert!(altered(&copy, &expect, &without, false, 2).contains("does not stand before it"));
    // A playback claims the other version: from its start, or in the middle, and the first one what comes later.
    let states: Vec<usize> =
        (0..frames.len()).filter(|&i| frames[i].get("kind") == Some(&text("c600-playback-draft"))).collect();
    let second = states.iter().position(|&i| v(&value(i), "recording") == v(&value(b), "object")).unwrap();
    for (states, other) in [(&states[second..], a), (&states[second + 1..], a), (&states[..second], b)] {
        let told = v(&value(other), "object").clone();
        let claimed = with(&|f| {
            for &i in states {
                *change(change(&mut f[i], "value"), "recording") = told.clone();
            }
        });
        assert!(altered(&copy, &expect, &claimed, false, 4).contains("playback"));
    }
    copy.judge(&expect, 0);
}

/// Each kind of action that a recording can name fits the action that the journal holds.
#[test]
fn j0_every_kind_of_step_recorded() {
    let copy = Copy::new("steps");
    let mut s = Solve::new(&copy.folder);
    s.record(CORNER, |s| {
        s.stretch(0);
        s.rollback(3, false);
        s.send("protection.orbit.set", object([("orbits", Value::Array(vec![]))]));
        s.send("protection.policy.set", object([("policy", text("strict")), ("confirm", Value::Bool(true))]));
        s.episode(0, false);
        s.reset();
    });
    let expect = s.close();
    let report = copy.judge(&expect, 0);
    let frames = journal(&copy);
    let object = v(v(frames.last().unwrap(), "value"), "object").as_str().unwrap();
    let recording = json::parse(&fs::read(copy.folder.join("objects").join(object)).unwrap()).unwrap();
    let named = v(&recording, "steps").as_array().unwrap().iter().filter(|step| v(step, "action") != &Value::Null);
    // A rollback is one step with an action for each of its own, and names none of them.
    let single = actions(&report).into_iter().filter(|row| v(row, "row") != &text("session.rollback"));
    assert_eq!(named.count(), single.count());
}
