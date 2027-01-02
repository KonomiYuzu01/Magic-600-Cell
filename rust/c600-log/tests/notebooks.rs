//! The notebooks of a solve's box in its log (package P7-H1, test 5 of its brief).
//!
//! What must never happen here:
//! 1. A notebook or a picture comes out of a log other than it went in, or what stayed out is not told.
//! 2. A picture that is missing, changed or too large stops the export of a solve.
//! 3. A damaged extension is read in part, or gives a file whose name leads out of its folder or is no picture's.
//! 4. A build that does not know the extension loses it, or a solve without notebooks has other bytes than before.
//!
//! That the notebooks of a session's box come out of `session_log` and into another session is tested where the session is,
//! once `session_log` calls [`put`].

mod common;

use std::cell::RefCell;
use std::collections::BTreeMap;

use c600_editor::notebook;
use c600_kernel::json::{self, Value};
use c600_log::notebooks::{put, read, Carried, Held, LeftOut, Put, NAME};
use c600_log::solve::{Goal, Parts};
use c600_log::{code, compile, record, wire, write, Extension, Gate, Log, Recorder};

use common::{kernel, sha256};

fn log() -> Log {
    let mut recorder = Recorder::new(kernel());
    let word = json::object([
        ("kind", Value::String("word".to_owned())),
        ("moves", Value::Array(vec![Value::Int(2), Value::Int(4)])),
    ]);
    recorder.commit(&Value::Array(vec![word]), "hand", "first", None).unwrap();
    recorder.finish()
}

/// Bytes by chance that are the same at each run.
fn bytes(seed: u64, len: usize) -> Vec<u8> {
    let mut state = seed;
    let mut next = || {
        state = state.wrapping_mul(0x5851_f42d_4c95_7f2d).wrapping_add(0x1405_7b7e_f767_814f);
        (state >> 56) as u8
    };
    (0..len).map(|_| next()).collect()
}

fn picture_cell(id: &str, name: &str, data: &[u8]) -> String {
    let (sha256, bytes) = (sha256(data), data.len());
    format!(r#"{{"id":"{id}","kind":"picture","name":"{name}","sha256":"{sha256}","bytes":{bytes},"caption":""}}"#)
}

fn file(title: &str, cells: &[String]) -> String {
    let end = if cells.is_empty() { "" } else { "\n" };
    let cells = cells.join(",\n") + end;
    let file = format!(
        "{{\"format\":\"600-cell-notebook-1\",\"title\":\"{title}\",\"cells\":[\n{cells}],\"unknown\":{{}}}}\n"
    );
    let read = notebook::read(file.as_bytes()).unwrap();
    assert_eq!(notebook::write(&read), file.as_bytes());
    file
}

fn there(log: &Log) -> Vec<Carried> {
    match read(log).unwrap_or_else(|why| panic!("{why}")) {
        Held::Here(notebooks) => notebooks,
        other => panic!("{other:?}"),
    }
}

/// The log after a write and a read, whose compile passes and whose bytes are the same again.
fn through(log: &Log) -> Log {
    let bytes = write(log).unwrap();
    let compiled = compile(kernel(), &bytes);
    assert!(compiled.passed(), "{:#?}", compiled.problems());
    let back = compiled.log().unwrap().clone();
    assert_eq!(write(&back).unwrap(), bytes);
    back
}

fn none(_: usize, picture: &str) -> Result<Vec<u8>, String> {
    panic!("nobody asked for {picture}")
}

fn left(notebook: &str, picture: Option<&str>, why: &str) -> LeftOut {
    LeftOut { notebook: notebook.to_owned(), picture: picture.map(str::to_owned), why: why.to_owned() }
}

#[test]
fn notebooks_with_their_pictures_come_out_as_they_went_in() {
    let (ring, layer) = (bytes(1, 30_001), bytes(2, 70_000));
    let one = file(
        "Second ring \u{1d516} \\\" \\u0000",
        &[
            r#"{"id":"a","kind":"text","text":"a \"quote\"\r\n\t环"}"#.to_owned(),
            picture_cell("b", "ring.png", &ring),
            picture_cell("c", "layer 2.JPG", &layer),
            // One picture in two cells is carried once.
            picture_cell("d", "ring.png", &ring),
        ],
    );
    // Another build's, with its own order and spaces and a kind that this one does not know.
    let two =
        "{ \"cells\" : [ { \"kind\" : \"graph\" , \"id\" : \"x\" , \"y\" : [ 1.50 ] } ] ,\n\n  \"later\" : null ,\n \
               \"title\" : \"\" , \"format\" : \"600-cell-notebook-1\" }";
    assert_ne!(notebook::write(&notebook::read(two.as_bytes()).unwrap()), two.as_bytes());

    let mut whole = log();
    let other = |name: &str| Extension { name: name.to_owned(), required: false, value: Value::Int(1) };
    whole.extensions = vec![other("a.first"), other("x.later")];
    let before = whole.clone();
    let asked = RefCell::new(Vec::new());
    let mut picture = |notebook: usize, name: &str| {
        asked.borrow_mut().push(format!("{notebook}: {name}"));
        Ok(if name == "ring.png" { ring.clone() } else { layer.clone() })
    };
    let out = put(&mut whole, &[("ring.6nb", one.as_bytes()), ("theirs.6NB", two.as_bytes())], &mut picture).unwrap();
    assert_eq!(out, Put { notebooks: 2, pictures: 2, left: vec![] });
    assert_eq!(*asked.borrow(), ["0: ring.png", "0: layer 2.JPG"]);
    let names: Vec<_> = whole.extensions.iter().map(|extension| (&*extension.name, extension.required)).collect();
    assert_eq!(names, [("a.first", false), (NAME, false), ("x.later", false)]);

    let back = through(&whole);
    let pictures = BTreeMap::from([("ring.png".to_owned(), ring.clone()), ("layer 2.JPG".to_owned(), layer.clone())]);
    let carried = [
        Carried { name: "ring.6nb".to_owned(), text: one.clone(), pictures },
        Carried { name: "theirs.6NB".to_owned(), text: two.to_owned(), pictures: BTreeMap::new() },
    ];
    assert_eq!(there(&back), carried);

    // All else in the log is as before, and a second time they take the place of the first.
    let mut again = back.clone();
    assert_eq!(put(&mut again, &[], &mut none), Ok(Put::default()));
    assert_eq!(again, before);
    put(&mut again, &[("b.6nb", two.as_bytes())], &mut none).unwrap();
    put(&mut again, &[("ring.6nb", one.as_bytes()), ("theirs.6NB", two.as_bytes())], &mut picture).unwrap();
    assert_eq!(again, back);
}

#[test]
fn a_solve_without_notebooks_has_the_bytes_of_before() {
    let mut whole = log();
    let before = write(&whole).unwrap();
    assert_eq!(read(&whole), Ok(Held::None));
    assert_eq!(put(&mut whole, &[], &mut none), Ok(Put::default()));
    assert_eq!(write(&whole).unwrap(), before);
    // Nor has one whose notebooks all stay out.
    let out = put(&mut whole, &[("ring.6nb", b"{")], &mut none).unwrap();
    assert_eq!((out.notebooks, out.pictures), (0, 0));
    assert_eq!(out.left, [left("ring.6nb", None, "it cannot be read: line 1: the file ends before the notebook does")]);
    assert_eq!(write(&whole).unwrap(), before);
}

/// A build that does not know the extension has it as one of [`Log::extensions`]: `log::read` and `compile` know none.
/// This is also what this build does with one that a later build wrote.
#[test]
fn what_a_build_does_not_know_stays_unread() {
    let mut whole = log();
    let value = json::object([("version", Value::Int(2)), ("sheets", Value::Bool(true)), ("notebooks", Value::Null)]);
    whole.extensions = vec![Extension { name: NAME.to_owned(), required: false, value }];
    let back = through(&whole);
    assert_eq!(back.extensions, whole.extensions);
    assert_eq!(read(&back), Ok(Held::Later(2)));
}

/// Two documents can have one name, such as one that came back while another took its file. Each goes with its own pictures.
#[test]
fn two_notebooks_of_one_name_keep_their_own_pictures() {
    let all = [bytes(1, 40), bytes(2, 40)];
    let texts = all.each_ref().map(|data| file("", &[picture_cell("a", "one.png", data)]));
    let files: Vec<(&str, &[u8])> = texts.iter().map(|text| ("home/a.6nb", text.as_bytes())).collect();
    let mut whole = log();
    let out = put(&mut whole, &files, &mut |n, _| Ok(all[n].clone())).unwrap();
    assert_eq!(out, Put { notebooks: 2, pictures: 2, left: vec![] });
    let there = there(&through(&whole));
    assert_eq!(there.iter().map(|one| &*one.name).collect::<Vec<_>>(), ["a.6nb", "a-2.6nb"]);
    for (n, one) in there.iter().enumerate() {
        assert_eq!((&one.text, &one.pictures["one.png"]), (&texts[n], &all[n]));
    }
}

/// The solver gets the solve's log and the list of what is not in it.
#[test]
fn what_cannot_travel_is_told_and_stops_nothing() {
    let data = bytes(3, 900);
    let cells = |names: &[&str]| -> Vec<String> {
        names.iter().enumerate().map(|(n, name)| picture_cell(&n.to_string(), name, &data)).collect()
    };
    let ring = file("", &cells(&["ok.png", "gone.png", "other.png", "longer.png", "desktop.ini", "ok2.png"]));
    let empty = file("", &cells(&[]));
    let mut picture = |notebook: usize, name: &str| match name {
        "gone.png" => Err("its file is not there".to_owned()),
        "other.png" => Ok(bytes(4, 900)),
        "longer.png" => Ok([&data[..], b"\n"].concat()),
        "ok.png" | "ok2.png" if notebook == 0 => Ok(data.clone()),
        _ => panic!("nobody asked for {name}"),
    };
    let files: [(&str, &[u8]); 9] = [
        ("plans/ring.6nb", ring.as_bytes()),
        ("plans/broken.6nb", &ring.as_bytes()[..300]),
        ("other plans/deep/Ring.6nb", empty.as_bytes()),
        ("C:\\Users\\somebody\\ring-2.6nb", empty.as_bytes()),
        ("untitled-3", empty.as_bytes()),
        ("plans/NUL.6nb", empty.as_bytes()),
        ("plans/", empty.as_bytes()),
        ("..", empty.as_bytes()),
        ("环", empty.as_bytes()),
    ];
    let mut whole = log();
    let Put { notebooks, pictures, left: out } = put(&mut whole, &files, &mut picture).unwrap();
    assert_eq!((notebooks, pictures), (6, 2));
    let changed = "its file is not the picture that was put into the notebook";
    let name = "its name is not one that a file has on every system";
    assert_eq!(out.len(), 7, "{out:#?}");
    assert_eq!((&*out[0].notebook, &out[0].picture), ("plans/broken.6nb", &None));
    assert!(out[0].why.starts_with("it cannot be read: cell 2, line 3: the file ends"), "{}", out[0].why);
    let told = [
        left("plans/NUL.6nb", None, name),
        left("plans/", None, name),
        left("plans/ring.6nb", Some("gone.png"), "its file is not there"),
        left("plans/ring.6nb", Some("other.png"), changed),
        left("plans/ring.6nb", Some("longer.png"), changed),
        left("plans/ring.6nb", Some("desktop.ini"), "its name is not that of a picture"),
    ];
    assert_eq!(out[1..], told);

    let back = through(&whole);
    let notebooks = there(&back);
    // No folder is in the log, and twins have a number.
    let names: Vec<_> = notebooks.iter().map(|one| &*one.name).collect();
    assert_eq!(names, ["ring.6nb", "Ring-2.6nb", "ring-2-2.6nb", "untitled-3.6nb", "...6nb", "环.6nb"]);
    let bytes = String::from_utf8(write(&back).unwrap()).unwrap();
    assert!(!["plans", "deep", "Users", "somebody"].iter().any(|folder| bytes.contains(folder)));
    assert_eq!(notebooks[0].text, ring);
    assert_eq!(notebooks[0].pictures.keys().collect::<Vec<_>>(), ["ok.png", "ok2.png"]);
}

/// The log is filled up, and by one byte more what does not fit stays out. The writer keeps a byte for each list that is not
/// empty, since it counts a comma after the last of its values too.
#[test]
fn a_log_without_room_is_written_with_what_fits() {
    let data = bytes(5, 3_000);
    let ring = file("", &[picture_cell("a", "one.png", &data), picture_cell("b", "two.png", &data)]);
    let small = file("", &[r#"{"id":"a","kind":"text","text":""}"#.to_owned()]);
    let files: [(&str, &[u8]); 2] = [("ring.6nb", ring.as_bytes()), ("small.6nb", small.as_bytes())];
    let size = |log: &Log| wire::json_bytes(&record(log).unwrap()).unwrap().len();
    let asked = RefCell::new(0);
    // The pictures that travel and what is told, for a log with `filled` more bytes than the empty one.
    let with = |filled: usize| {
        let mut whole = log();
        // Wide characters, since a log is written character by character.
        whole.workspace = Value::String("𝔖".repeat(filled / 4) + &"x".repeat(filled % 4));
        *asked.borrow_mut() = 0;
        let out = put(&mut whole, &files, &mut |_, _| {
            *asked.borrow_mut() += 1;
            Ok(data.clone())
        });
        (whole, out)
    };
    let (all, _) = with(0);
    let mut bare = all.clone();
    put(&mut bare, &files, &mut |_, _| Err(String::new())).unwrap();
    let room = wire::RECORD_DECODED - 2 - size(&all);
    let why = "the log has no room for it: a log has up to 64 MB";
    let pictures = |log: &Log| there(log).iter().map(|one| one.pictures.len()).collect::<Vec<_>>();

    let (whole, out) = with(room);
    assert_eq!((size(&whole), pictures(&whole)), (wire::RECORD_DECODED - 2, vec![2, 0]));
    assert_eq!(out.unwrap(), Put { notebooks: 2, pictures: 2, left: vec![] });
    assert!(write(&whole).is_ok());
    let (whole, out) = with(room + 1);
    let without = Put { notebooks: 2, pictures: 1, left: vec![left("ring.6nb", Some("two.png"), why)] };
    assert_eq!((out.unwrap(), pictures(&whole)), (without, vec![1, 0]));
    assert_eq!(*asked.borrow(), 1, "a picture without room is not even read");
    assert!(size(&whole) <= wire::RECORD_DECODED);
    // The texts come first: with room for them alone, both travel.
    let room = wire::RECORD_DECODED - 1 - size(&bare);
    let (whole, out) = with(room);
    assert_eq!((out.unwrap().left.len(), pictures(&whole)), (2, vec![0, 0]));
    assert_eq!(size(&whole), wire::RECORD_DECODED - 1);
    // A later one still does when an earlier one does not.
    let (whole, out) = with(room + 300);
    assert_eq!(out.unwrap(), Put { notebooks: 1, pictures: 0, left: vec![left("ring.6nb", None, why)] });
    assert!(there(&whole).len() == 1 && size(&whole) <= wire::RECORD_DECODED);
}

#[test]
fn a_damaged_one_is_a_problem_of_the_step_format() {
    let data = bytes(6, 500);
    let ring = file("", &[picture_cell("a", "ring.png", &data), picture_cell("b", "desktop.ini", &data)]);
    let mut whole = log();
    put(&mut whole, &[("ring.6nb", ring.as_bytes()), ("b.6nb", ring.as_bytes())], &mut |_, _| Ok(data.clone()))
        .unwrap();
    assert_eq!(there(&whole).len(), 2);

    type Change = fn(&mut BTreeMap<String, Value>);
    fn text(text: &str) -> Value {
        Value::String(text.to_owned())
    }
    fn first(value: &mut Value) -> &mut BTreeMap<String, Value> {
        let Value::Array(items) = value else { panic!() };
        let Value::Object(fields) = &mut items[0] else { panic!() };
        fields
    }
    fn book(value: &mut BTreeMap<String, Value>) -> &mut BTreeMap<String, Value> {
        first(value.get_mut("notebooks").unwrap())
    }
    fn picture(value: &mut BTreeMap<String, Value>) -> &mut BTreeMap<String, Value> {
        first(book(value).get_mut("pictures").unwrap())
    }
    fn set(fields: &mut BTreeMap<String, Value>, name: &str, value: Value) {
        assert!(fields.insert(name.to_owned(), value).is_some(), "{name}");
    }
    fn data_of(value: &mut BTreeMap<String, Value>) -> String {
        picture(value)["data"].as_str().unwrap().to_owned()
    }
    let changes: &[(Change, &str, &str)] = &[
        (|v| drop(v.remove("version")), "version", "a required field is missing"),
        (|v| set(v, "version", Value::Int(0)), "version", "a version is a whole number from 1"),
        (|v| set(v, "version", text("1")), "version", "a version is a whole number from 1"),
        (|v| drop(v.insert("more".to_owned(), Value::Null)), "more", "an unknown field"),
        (|v| set(v, "notebooks", Value::Null), "notebooks", "a list is required here"),
        (|v| set(v, "notebooks", Value::Array(vec![Value::Null])), "notebooks[0]", "an object is required here"),
        (|v| drop(book(v).insert("path".to_owned(), text("x"))), "notebooks[0].path", "an unknown field"),
        (|v| set(book(v), "name", text("B.6NB")), "notebooks[1].name", "an earlier notebook has this name"),
        (|v| set(book(v), "name", text("../ring.6nb")), "notebooks[0].name", "not the name of a notebook's file"),
        (|v| set(book(v), "name", text("C:ring.6nb")), "notebooks[0].name", "not the name of a notebook's file"),
        (|v| set(book(v), "name", text("nul.6nb")), "notebooks[0].name", "not the name of a notebook's file"),
        (|v| set(book(v), "name", text("ring.exe")), "notebooks[0].name", "not the name of a notebook's file"),
        (|v| drop(book(v).remove("sha256")), "notebooks[0].sha256", "a required field is missing"),
        // A notebook still, and not the one that went into the log.
        (
            |v| {
                let other = book(v)["text"].as_str().unwrap().replace("caption\":\"", "caption\":\"x");
                set(book(v), "text", text(&other));
            },
            "notebooks[0].sha256",
            "the notebook was changed or cut",
        ),
        (
            |v| {
                set(book(v), "text", text("{}"));
                set(book(v), "sha256", text(&sha256(b"{}")));
            },
            "notebooks[0].text",
            "the notebook cannot be read: line 1: this is no",
        ),
        (
            |v| {
                let cut = book(v)["text"].as_str().unwrap().replace("ring.png", "a/ring.png");
                set(book(v), "sha256", text(&sha256(cut.as_bytes())));
                set(book(v), "text", text(&cut));
            },
            "notebooks[0].text",
            "cell 1, line 2: the name of its picture has a slash",
        ),
        (|v| drop(book(v).remove("pictures")), "notebooks[0].pictures", "a required field is missing"),
        (|v| drop(picture(v).remove("data")), "notebooks[0].pictures[0].data", "a required field is missing"),
        (|v| drop(picture(v).insert("x".to_owned(), text(""))), "notebooks[0].pictures[0].x", "an unknown field"),
        (|v| set(picture(v), "name", text("Ring.png")), "notebooks[0].pictures[0].name", "no cell of the notebook"),
        (|v| set(picture(v), "name", text("..")), "notebooks[0].pictures[0].name", "no cell of the notebook"),
        // The notebook names it and its bytes are right, but it is a file that Windows acts on.
        (
            |v| set(picture(v), "name", text("desktop.ini")),
            "notebooks[0].pictures[0].name",
            "not the name of a picture",
        ),
        (
            |v| {
                let Value::Array(items) = book(v).get_mut("pictures").unwrap() else { panic!() };
                items.push(items[0].clone());
            },
            "notebooks[0].pictures[1].name",
            "or it is here twice",
        ),
        (
            |v| {
                let data = data_of(v);
                set(picture(v), "data", text(&data[1..]));
            },
            "notebooks[0].pictures[0].data",
            "strict base64",
        ),
        (
            |v| {
                let data = data_of(v);
                set(picture(v), "data", text(&data[4..]));
            },
            "notebooks[0].pictures[0].data",
            "not the picture that the notebook's cell names",
        ),
        (
            |v| {
                let data = data_of(v);
                set(picture(v), "data", text(&format!("AAAA{}", &data[4..])));
            },
            "notebooks[0].pictures[0].data",
            "not the picture that the notebook's cell names",
        ),
    ];
    for (n, (change, at, message)) in changes.iter().enumerate() {
        let mut bad = whole.clone();
        let Value::Object(fields) = &mut bad.extensions[0].value else { panic!() };
        change(fields);
        // The log's own reader does not look inside. Its check does, and then nothing of the log is taken.
        let bytes = write(&bad).unwrap();
        let bad = c600_log::read(&bytes).unwrap();
        let problem = read(&bad).unwrap_err();
        let compiled = compile(kernel(), &bytes);
        assert!(compiled.log().is_none() && compiled.state().is_none(), "{n}");
        assert_eq!(compiled.problems(), [problem.clone()], "{n}");
        assert_eq!((problem.code, problem.gate), (code::PERSISTENCE_FORMAT, Gate::Format), "{n}: {problem}");
        assert_eq!(problem.at, format!("extensions[0].value.{at}"), "{n}: {problem}");
        assert!(problem.message.contains(message), "{n}: {problem}");
    }
    whole.extensions[0].value = Value::Array(vec![]);
    assert_eq!(read(&whole).unwrap_err().gate, Gate::Format);
    // In a log with other parts of the solve the problem names the place in the file too.
    let goal = Goal { name: Some("a".to_owned()), done: None, from: 0, to: None };
    whole.solve = Parts { goals: vec![goal], ..Parts::default() };
    let all = record(&whole).unwrap();
    let names = all.get("extensions").and_then(Value::as_array).unwrap().iter().map(|one| one.get("name").unwrap());
    let at = names.map(|name| name.as_str().unwrap()).position(|name| name == NAME).unwrap();
    assert!(at == 1 && read(&whole).unwrap_err().at.starts_with("extensions[1].value"));
}
