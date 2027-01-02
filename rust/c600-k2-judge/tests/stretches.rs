//! A recording is a stretch of the history between two marks (OV-6): the journal has its ends and its name, and the turns
//! stand only in the actions between them. The judge reads it as it reads a recording of the earlier form.
mod support;
use c600_session::journal::{frame, scan};
use std::fs;
use support::*;

/// What the solver typed as the name. No result repeats it.
const CORNER: &str = "Quiet corner";

fn marks(s: &mut Solve, name: &str, work: impl FnOnce(&mut Solve)) {
    s.send("recording.start", object([("name", text(name))]));
    work(s);
    s.send("recording.stop", object([("recording", text(name))]));
}

/// Writes the stretch `n` again from its `version`, with this name and these ends. Without ends the mark goes away.
fn set(s: &mut Solve, n: u64, version: i64, name: &str, ends: Option<(i64, i64)>) {
    let stretch = object([("record", text(&format!("stretch/{n}"))), ("version", Value::Int(version))]);
    let mut args = vec![("line", Value::Int(0)), ("name", text(name)), ("stretch", stretch)];
    args.extend(ends.into_iter().flat_map(|(first, last)| [("first", Value::Int(first)), ("last", Value::Int(last))]));
    s.send("recording.stretch.set", Value::Object(args.into_iter().map(|(key, value)| (key.to_owned(), value)).collect()));
}

fn draft(name: &str) -> Value {
    object([("record", text(&format!("draft/recording/{name}")))])
}

/// The rows about recordings and playbacks. None moves the puzzle, and none is an action.
fn takes<'a>(report: &'a Value, kind: &str) -> Vec<&'a Value> {
    let written = report.canonical();
    assert!(!written.contains("corner") && !written.contains("Another"), "a text of the solver: {written}");
    let rows: Vec<_> = v(report, "entries").as_array().unwrap().iter().filter(|row| v(row, "kind") == &text(kind)).collect();
    for row in &rows {
        assert_eq!(v(row, "before"), v(row, "after"));
        assert!(row.get("number").is_none());
    }
    rows
}

/// What the actions of `row` lead to.
fn led(report: &Value, row: &str) -> Vec<Value> {
    actions(report).into_iter().filter(|action| v(action, "row") == &text(row)).map(|action| v(action, "recording").clone()).collect()
}

#[test]
fn a_marked_recording_leads_to_its_macro() {
    let copy = Copy::new("stretch");
    let mut s = Solve::new(&copy.folder);
    s.word(&[5]);
    marks(&mut s, CORNER, |s| {
        s.turn(1);
        s.word(&[14, 3]);
    });
    s.convert(CORNER, "draft");
    s.save("m", draft(CORNER));
    let mut s = s.reopen();
    s.play_saved("m");
    let report = copy.judge(&s.close(), 0);
    let [take] = takes(&report, "recording")[..] else { panic!("{}", report.canonical()) };
    assert_eq!((v(take, "steps"), v(take, "replaces")), (&ints(&[1, 14, 3]), &Value::Null));
    assert!(v(take, "effect_size").as_i64().unwrap() > 0);
    let own = v(take, "recording").clone();
    assert_eq!(led(&report, "recording.convert"), [own.clone()]);
    assert_eq!(led(&report, "macro.save"), [own.clone()]);
    let word = actions(&report).into_iter().rfind(|row| v(row, "kind") == &text("word")).unwrap();
    assert_eq!((v(word, "recording"), v(word, "steps")), (&own, &ints(&[1, 14, 3])));
}

/// What was undone is not in it, and of a commit inside which the solver went back only the turns that stayed.
#[test]
fn only_the_turns_that_stand_are_in_it() {
    let copy = Copy::new("stretch-stands");
    let mut s = Solve::new(&copy.folder);
    marks(&mut s, CORNER, |s| {
        s.turn(1);
        s.turn(14);
        s.step("session.undo");
        s.turn(5);
        s.word(&[7, 9, 11]);
        s.send("session.undo.partial", object([("entry", Value::Int(5)), ("move", Value::Int(2))]));
    });
    s.convert(CORNER, "draft");
    let report = copy.judge(&s.close(), 0);
    let take = takes(&report, "recording")[0];
    assert_eq!(v(take, "steps"), &ints(&[1, 5, 7, 9]));
    assert_eq!(led(&report, "recording.convert"), [v(take, "recording").clone()]);
}

/// Another end makes another recording, another name does not. A name leads to the newest stretch that has it.
#[test]
fn the_ends_make_it_and_the_name_finds_it() {
    let copy = Copy::new("stretch-ends");
    let mut s = Solve::new(&copy.folder);
    marks(&mut s, CORNER, |s| {
        s.turn(1);
        s.turn(14);
    });
    set(&mut s, 1, 1, CORNER, Some((2, 2)));
    set(&mut s, 1, 2, "Another", Some((2, 2)));
    s.convert("Another", "draft");
    marks(&mut s, "Another", |s| s.turn(5));
    for name in ["Another", "stretch/1"] { s.convert(name, "draft"); }
    set(&mut s, 2, 1, "", None); // The mark goes away.
    s.convert("Another", "draft");
    let report = copy.judge(&s.close(), 0);
    let takes = takes(&report, "recording");
    let told: Vec<_> = takes.iter().map(|take| (v(take, "steps").clone(), v(take, "replaces").clone())).collect();
    let of = |n: usize| v(takes[n], "recording").clone();
    assert_eq!(told, [(ints(&[1, 14]), Value::Null), (ints(&[14]), of(0)), (ints(&[14]), Value::Null), (ints(&[5]), Value::Null)]);
    assert!(of(1) == of(2) && of(0) != of(1) && of(3) != of(2));
    assert_eq!(led(&report, "recording.convert"), [of(1), of(3), of(1), of(1)]);
}

/// The record of a source has a digest that only the program can write, and the journal says no more: nothing leads to it.
#[test]
fn a_source_of_one_says_nothing() {
    let copy = Copy::new("stretch-source");
    let mut s = Solve::new(&copy.folder);
    marks(&mut s, CORNER, |s| s.turn(1));
    s.convert(CORNER, "source");
    assert_eq!(led(&copy.judge(&s.close(), 0), "recording.convert"), [text("unsaid")]);
}

/// The state of a playback names the stretch by the digest that the judge finds too.
#[test]
fn a_playback_of_one_is_of_it() {
    let copy = Copy::new("stretch-play");
    let mut s = Solve::new(&copy.folder);
    marks(&mut s, CORNER, |s| s.turn(1));
    s.send("recording.play", object([("recording", text(CORNER))]));
    let report = copy.judge(&s.close(), 0);
    let (take, plays) = (takes(&report, "recording")[0], takes(&report, "playback"));
    assert!(!plays.is_empty() && plays.iter().all(|play| v(play, "recording") == v(take, "recording")));
}

/// A macro that an import brought does not lose its mark by being recorded, saved again and used under another name.
#[test]
fn an_imported_macro_keeps_its_mark_through_one() {
    let copy = Copy::new("stretch-import");
    let mut s = Solve::new(&copy.folder);
    let import = object([
        ("author", text("imported")),
        ("block", text("fp17/1")),
        ("declassified", ints(&[])),
        ("depends", object([("read_state", text("no"))])),
        ("legacy", Value::Null),
        ("parts", ints(&[])),
        ("pick", Value::Null),
        ("producer", object([("kind", text("import"))])),
        ("profile", text("none")),
    ]);
    let stored = [("record", text("stored/in")), ("payload", ints(&[1, 2])), ("provenance", text(&(import.canonical() + "\n")))];
    s.send("workspace.set", object(stored));
    s.save("brought", object([("record", text("stored/in"))]));
    marks(&mut s, CORNER, |s| {
        s.turn(5);
        s.play_saved("brought");
    });
    s.convert(CORNER, "draft");
    s.save("m", draft(CORNER));
    s.play_saved("m");
    let expect = s.close();
    // The program notes the mark beside each action. Without its notes the journal alone leads to it.
    let path = copy.folder.join("notes");
    let bare: String = fs::read_to_string(&path).unwrap().lines().map(|line| {
        let Value::Object(mut note) = json::parse(line.as_bytes()).unwrap() else { panic!() };
        note.remove("import");
        Value::Object(note).canonical() + "\n"
    }).collect();
    fs::write(&path, bare).unwrap();
    let report = copy.judge(&expect, 0);
    assert_eq!(v(takes(&report, "recording")[0], "steps"), &ints(&[5, 1, 2]));
    let marks: Vec<_> = ["recording.convert", "macro.save"].map(|row| {
        let last = actions(&report).into_iter().rfind(|action| v(action, "row") == &text(row)).unwrap();
        last.get("import").cloned()
    }).into();
    assert!(marks.iter().all(|mark| mark.as_ref().is_some_and(|mark| mark != &Value::Null)), "{marks:?}");
    let word = actions(&report).into_iter().rfind(|row| v(row, "kind") == &text("word")).unwrap();
    assert!(word.get("import").is_some_and(|mark| mark != &Value::Null), "{}", word.canonical());
}

/// A stretch with an imported macro in it that becomes a source keeps the mark of an import, though nothing in the journal
/// says which recording the source is of.
#[test]
fn a_source_of_one_with_an_import_keeps_its_mark() {
    let copy = Copy::new("stretch-source-import");
    let mut s = Solve::new(&copy.folder);
    let import = object([
        ("author", text("imported")),
        ("block", text("fp17/1")),
        ("declassified", ints(&[])),
        ("depends", object([("read_state", text("no"))])),
        ("legacy", Value::Null),
        ("parts", ints(&[])),
        ("pick", Value::Null),
        ("producer", object([("kind", text("import"))])),
        ("profile", text("none")),
    ]);
    let stored = [("record", text("stored/in")), ("payload", ints(&[1, 2])), ("provenance", text(&(import.canonical() + "\n")))];
    s.send("workspace.set", object(stored));
    s.save("brought", object([("record", text("stored/in"))]));
    marks(&mut s, CORNER, |s| {
        s.turn(5);
        s.play_saved("brought");
    });
    s.convert(CORNER, "source");
    let expect = s.close();
    // Without the program's notes the journal alone leads to the mark.
    let path = copy.folder.join("notes");
    let bare: String = fs::read_to_string(&path).unwrap().lines().map(|line| {
        let Value::Object(mut note) = json::parse(line.as_bytes()).unwrap() else { panic!() };
        note.remove("import");
        Value::Object(note).canonical() + "\n"
    }).collect();
    fs::write(&path, bare).unwrap();
    let report = copy.judge(&expect, 0);
    let convert = actions(&report).into_iter().rfind(|action| v(action, "row") == &text("recording.convert")).unwrap();
    assert_eq!(v(convert, "recording"), &text("unsaid"));
    assert!(convert.get("import").is_some_and(|mark| mark != &Value::Null), "{}", convert.canonical());
}

/// A journal whose stretch has an end that is no step, or whose last step does not follow the first, proves nothing.
#[test]
fn ends_that_do_not_follow_each_other_are_refused() {
    let copy = Copy::new("stretch-forged");
    let mut s = Solve::new(&copy.folder);
    s.turn(1);
    marks(&mut s, CORNER, |s| {
        s.turn(14);
        s.turn(3);
    });
    let expect = s.close();
    let (path, notes) = (copy.folder.join("journal"), copy.folder.join("notes"));
    let (whole, noted) = (fs::read(&path).unwrap(), fs::read_to_string(&notes).unwrap());
    for (first, last, exit) in [(1, 3, 0), (3, 2, 2), (2, 9, 2)] {
        let mut frames: Vec<Value> = scan(&whole).payloads.iter().map(|payload| json::parse(payload).unwrap()).collect();
        let marked = frames.last_mut().unwrap();
        let digest = |value: &Value| c600_digest::sha256_hex(value.canonical().as_bytes());
        let before = digest(marked);
        let Value::Array(records) = change(change(marked, "transaction"), "records") else { panic!() };
        let value = change(&mut records[0], "value");
        let object_path = |name: &str| copy.folder.join("objects").join(name);
        let mut content = json::parse(&fs::read(object_path(v(value, "object").as_str().unwrap())).unwrap()).unwrap();
        *change(change(&mut content, "payload"), "first") = Value::Int(first);
        *change(change(&mut content, "payload"), "last") = Value::Int(last);
        fs::write(object_path(&digest(&content)), content.canonical()).unwrap();
        *value = object([("object", text(&digest(&content)))]);
        let (after, mut expect) = (digest(marked), expect.clone());
        fs::write(&notes, noted.replace(&before, &after)).unwrap();
        let bytes: Vec<u8> = frames.iter().flat_map(|value| frame(value.canonical().as_bytes())).collect();
        *change(&mut expect, "journal") = text(&c600_digest::sha256_hex(&bytes));
        fs::write(&path, bytes).unwrap();
        let report = copy.judge(&expect, exit);
        assert!(exit == 0 || v(&report, "first_difference").canonical().contains("a stretch whose last step"), "{}", report.canonical());
    }
}
