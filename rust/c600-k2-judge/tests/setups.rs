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

/// Names the two buffers of orbit 33, by the solver's rows, or, where they are not built, as the records that they write.
fn buffers(s: &mut Solve) {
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
}

/// Puts a way around the Core, from a position of orbit 33 that no single turn leads to.
fn around(s: &mut Solve) {
    let target = 7914;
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
    buffers(&mut s);
    phase(&mut s, "Core", &core);
    let mut used = 0;
    for _ in 0..2 {
        // The draft stands after a commit, and a way that stands there is not written again.
        phase(&mut s, "Prepare", &[3]);
        around(&mut s);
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
    let stand = |tx: &mut Value, parts: [Vec<Value>; 2]| {
        for ((record, name), parts) in records(tx).iter_mut().zip([CLEANUP, PREPARE]).zip(parts) {
            *change(record, "value") = phase_of(&copy, USE, name, parts);
        }
    };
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
    // The way of the product's phases, and what a damaged one says of itself.
    let file = fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/execution_trees.json.gz")).unwrap();
    let way = |s: &[(&str, Value)]| {
        let mut way = object([
            ("entry", text(c600_kernel::build().rsplit(':').next().unwrap())),
            ("for", text("target")),
            ("node", Value::Int(100)),
            ("orbit", Value::Int(33)),
            ("position", Value::Int(7914)),
            ("table", text(&c600_digest::sha256_hex(&file))),
        ]);
        s.iter().for_each(|(key, value)| *change(&mut way, key) = value.clone());
        way
    };
    let both = |tx: &mut Value, way: &Value| {
        let part = |word: &[i64]| vec![object([("letters", ints(word)), ("way", way.clone())])];
        stand(tx, [part(&[37, 256]), part(&[-256, -37])]);
    };
    println!("as written: {}", forged(&copy, &expect, used, &|tx| both(tx, &way(&[])), 0));
    let table = "that is not in the table as it says";
    for (key, value, words) in [
        ("node", Value::Int(7), table),
        ("position", Value::Int(7915), table),
        ("orbit", Value::Int(32), table),
        ("orbit", Value::Int(35), table),
        ("table", text(&"0".repeat(64)), table),
        ("for", text("best"), "the place of a way"),
        ("entry", text("kernel"), "the digest of a way"),
    ] {
        refused(key, used, &|tx| both(tx, &way(&[(key, value.clone())])), words);
    }
    refused("no mark", used, &|tx| stand(tx, [letters(&[37, 256]), letters(&[-256, -37])]), "missing way");
    let part = |word: &[i64]| vec![object([("letters", ints(word)), ("way", way(&[]))])];
    refused("a mark on Cleanup only", used, &|tx| stand(tx, [part(&[37, 256]), letters(&[-256, -37])]), undoes);
    refused("the mark on other letters", used, &|tx| stand(tx, [part(&[5]), part(&[-5])]), table);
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

/// A macro that was saved from a recording leads to it also where a way of the table stands in the word: to the version
/// when the word is the macro's, and to `unsaid` when the way's turns stand around it. A way around a program's word, or
/// a program's word or a scramble under the same turns, leads to no version.
#[test]
fn a_way_beside_a_saved_recording_leads_to_it() {
    let copy = Copy::new("setups-recording");
    let mut s = Solve::new(&copy.folder);
    buffers(&mut s);
    s.record("Corner", |s| {
        s.turn(1);
        s.turn(14);
    });
    s.convert("Corner", "draft");
    s.save("m", object([("record", text("draft/recording/Corner"))]));
    s.play_saved("m");
    let revision = object([("record", text("macro/m")), ("version", Value::Int(1))]);
    s.send("macro.add", object([("macro", revision), ("phase", text("Core"))]));
    around(&mut s);
    s.play_draft(c600_command::solving::draft_ref());
    let expect = s.close();

    let notes = copy.folder.join("notes");
    let whole = fs::read_to_string(&notes).unwrap();
    let played: Vec<&str> = whole.lines().filter(|line| line.contains(r#""record":"macro/m""#)).collect();
    let origin = |line: &str| v(&json::parse(line.as_bytes()).unwrap(), "origin").clone();
    let [alone, within] = [0, 1].map(|at| origin(played[at]));
    assert_eq!((v(&alone, "kind"), v(&within, "kind"), v(&within, "from")), (&text("macro"), &text("way"), &alone));
    // What the two plays are of, when the note of the one at `at` says `origin`.
    let told = |at: usize, origin: &Value| -> Vec<Value> {
        let mut note = json::parse(played[at].as_bytes()).unwrap();
        *change(&mut note, "origin") = origin.clone();
        fs::write(&notes, whole.replace(played[at], &note.canonical())).unwrap();
        let report = copy.judge(&expect, 0);
        let rows = actions(&report);
        let of =
            |row: &str| rows.iter().filter(|r| v(r, "row") == &text(row)).map(|r| v(r, "recording").clone()).collect();
        let saved: Vec<Value> = of("macro.save");
        assert!(saved[0].as_str().is_some_and(|version| version.len() == 64), "the macro is the recording's");
        [saved, of("operation.execute")].concat()
    };
    let version = told(0, &alone)[0].clone();
    let unsaid = text("unsaid");
    assert_eq!(told(0, &alone), [version.clone(), version.clone(), unsaid.clone()], "as the product writes it");
    let with = |from: Value| {
        let mut way = within.clone();
        *change(&mut way, "from") = from;
        way
    };
    assert_eq!(told(0, &with(alone.clone())), [version.clone(), version.clone(), unsaid.clone()], "the same word");
    let script = object([("document", Value::Null), ("kind", text("script")), ("source", Value::Null)]);
    let scramble = object([
        ("generator", text("c600-scramble-1")),
        ("kind", text("scramble")),
        ("length", Value::Int(2)),
        ("seed", Value::Int(7)),
    ]);
    for other in [with(script.clone()), script, scramble] {
        assert_eq!(told(0, &other), [version.clone(), unsaid.clone(), unsaid.clone()], "{}", other.canonical());
        assert_eq!(told(1, &other), [version.clone(), version.clone(), Value::Null], "{}", other.canonical());
    }
}

/// The origin of a word with a way: its ways, each with its own fields, and what the other turns are from. Where it says
/// that this is not known, the evidence is missing.
#[test]
fn the_origin_of_a_way_has_its_own_fields_and_no_other() {
    let copy = Copy::new("setups-origin");
    let (expect, ..) = solved(&copy);
    let notes = copy.folder.join("notes");
    let whole = fs::read_to_string(&notes).unwrap();
    let line = whole.lines().find(|line| line.contains(r#""kind":"way""#)).unwrap();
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
    fn way(origin: &mut Value) -> &mut Value {
        let Value::Array(ways) = change(origin, "ways") else { panic!() };
        &mut ways[0]
    }
    println!("{line}");
    judge("as written", 0, &|_| ());
    judge("nothing around", 0, &|origin| put(origin, "from", None));
    assert!(judge("not known", 4, &|origin| put(origin, "from", Some(Value::Null))).contains("not recorded"));
    let kind = |kind: &str| Some(object([("kind", text(kind))]));
    for other in ["turn", "workspace", "way"] {
        assert!(judge(other, 2, &|origin| put(origin, "from", kind(other))).contains("way origin"));
    }
    assert!(judge("no ways", 2, &|origin| put(origin, "ways", Some(Value::Array(vec![])))).contains("ways"));
    assert!(judge("another field", 2, &|origin| put(origin, "best", kind("typed"))).contains("origin fields"));
    for key in ["entry", "for", "node", "orbit", "position", "table"] {
        assert!(judge("a missing field", 2, &|origin| put(way(origin), key, None)).contains(key));
    }
    assert!(judge("one field more", 2, &|origin| put(way(origin), "best", kind("typed"))).contains("way fields"));
    // A part of such a word is a part like another.
    judge("a part of it", 0, &|origin| {
        let from = origin.clone();
        *origin = object([("kind", text("part")), ("first", Value::Int(1)), ("of", Value::Int(2)), ("from", from)]);
    });
}
