//! The lessons of the side branches (W9, `docs/progress/1.0/wiring-2/W9.md`): what must never happen.
//!
//! The language path, whose lessons are readings of recorded files:
//! 1. A reading shows a turn, a word or a macro that its file holds (rules B-5 and B-7), or shows or takes another file
//!    than the recorded one.
//! 2. A reading is passed by a wrong answer, by a part of the answers or by words alone, or a right answer is not seen.
//! 3. A check says what would be right, or needs or changes a solve.

#[path = "../../tests/common/mod.rs"]
mod common;
#[allow(dead_code)]
#[path = "stage3/stand.rs"]
mod stand;
/// What the stand asks for a row of a research session. A lesson's own test asks it directly.
#[allow(dead_code)]
mod research {
    use super::{Broken, Stand, Value};

    pub fn is_research(_row: &str) -> bool {
        false
    }

    impl Stand {
        pub fn research_send(&self, row: &str, _args: &Value) -> Result<(Value, u64), Broken> {
            unreachable!("{row} is no row of a solve")
        }

        pub fn research_ended(&self, _row: &str, _answer: &Value) -> Option<Value> {
            None
        }
    }
}

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};

use c600_kernel::json::{self, Value};
use c600_kernel::{Derivation, Kernel, ProtectedSet, Snapshot};
use c600_shell_host::lessons::table::lessons;
use c600_shell_host::lessons::{m6h_lesson, readings};
use c600_shell_host::overlay::m6h_overlay_open;
use stand::{at, checkout, path, text, word, Broken, Stand};

#[allow(dead_code)]
#[path = "lessons/copies.rs"]
mod copies;
use copies::*;

fn words(words: &[&str]) -> Value {
    Value::Array(words.iter().map(|word| text(word)).collect())
}

/// The answers that `docs/progress/1.0/glossary/learning-path.json` expects of each step.
fn expected(level: &str) -> Value {
    let yes = Value::Bool(true);
    let fields = match level {
        "S1" => vec![
            ("phi", Value::Int(1094)),
            ("beam", Value::Int(64)),
            ("depth", Value::Int(3)),
            ("exhausted", Value::Bool(false)),
            ("through", Value::Int(2)),
            ("candidates", Value::Int(0)),
            ("word", text("not found within budget")),
            ("scope", text("the words of family R that this search looked at, at this stop")),
            ("narrower", text("finite instance")),
        ],
        "S2" => vec![
            ("parameter", text("default_layer")),
            ("value", Value::Int(2)),
            ("refused", text("its value is computed")),
            ("cites", text(" assets/manifest.json ")),
            ("inherits", text("none of it")),
            ("keeps", text("references")),
        ],
        "S3" => vec![("kind", text("workspace")), ("gates", words(&["confirm"])), ("undo", text("layout"))],
        "S4" => vec![("length", Value::Int(46)), ("form", text("nested commutator")), ("orbits", ints(&[30]))],
        "S5" => vec![("count", Value::Int(1577)), ("floor", Value::Int(103))],
        "S6" => vec![("capabilities", words(&[])), ("effects", words(&[]))],
        "S7" => vec![("match", yes), ("shows", text("these are the cited bytes"))],
        other => panic!("{other}"),
    };
    object(fields)
}

fn object(fields: Vec<(&str, Value)>) -> Value {
    Value::Object(fields.into_iter().map(|(name, value)| (name.to_owned(), value)).collect())
}

fn pages(run: &Try, level: &str) -> Vec<Value> {
    let told = run.ask(&json::object([("read", text(level))])).unwrap();
    assert_eq!(word(&told, "level"), level);
    at(&told, "pages").as_array().unwrap().to_vec()
}

/// What the pages of `level` show, each row as `name: value`.
fn shown(run: &Try, level: &str) -> Vec<String> {
    let rows = pages(run, level).into_iter().flat_map(|page| at(&page, "rows").as_array().unwrap().to_vec());
    rows.map(|row| format!("{}: {}", word(&row, "name"), word(&row, "value"))).collect()
}

/// Every file under `folder` by its path, with its bytes. Windows lets nobody read a file that the open solve has
/// locked (its lock, and the index of the store's log): such a file holds no data, and only its name is held.
fn held(folder: &Path) -> std::collections::BTreeMap<PathBuf, Vec<u8>> {
    let (mut open, mut found) = (vec![folder.to_owned()], std::collections::BTreeMap::new());
    while let Some(folder) = open.pop() {
        for entry in std::fs::read_dir(folder).unwrap() {
            let at = entry.unwrap().path();
            if at.is_dir() {
                open.push(at);
            } else {
                let locked = |why: &std::io::Error| cfg!(windows) && why.raw_os_error() == Some(33);
                let bytes = std::fs::read(&at).or_else(|why| if locked(&why) { Ok(Vec::new()) } else { Err(why) });
                found.insert(at, bytes.unwrap());
            }
        }
    }
    found
}

const STEPS: [&str; 7] = ["S1", "S2", "S3", "S4", "S5", "S6", "S7"];

/// Never 1. The files are those of the learning path, at their digests, and no row of a page holds a turn.
#[test]
fn a_reading_shows_the_named_parts_of_the_recorded_files_and_no_turn() {
    let run = Try::settings("S1", folder("readings"));
    for level in STEPS {
        for page in pages(&run, level) {
            let (file, digest) = (word(&page, "file"), word(&page, "sha256"));
            let bytes = std::fs::read(checkout().join(&file)).unwrap();
            assert_eq!(digest, c600_digest::sha256_hex(&bytes), "{file}");
            assert!(!at(&page, "rows").as_array().unwrap().is_empty(), "{file}");
        }
    }
    assert_eq!(
        shown(&run, "S1"),
        [
            "run/phi: 1094",
            "run/steps/3/families/R/beam: 64",
            "run/steps/3/families/R/depth: 3",
            "run/steps/3/families/R/exhausted: false",
            "run/steps/3/families/R/exhaustive_through: 2",
            "run/steps/3/families/R/candidates: 0"
        ]
    );
    assert_eq!(shown(&run, "S2")[..3], ["31: fn default_layer() -> Nat effects [] {", "32:     return 2;", "33: }"]);
    assert_eq!(
        shown(&run, "S3"),
        [
            "keymap.edit/label: Change key",
            "keymap.edit/kind: workspace",
            "keymap.edit/gates: confirm",
            "keymap.edit/undo: layout"
        ]
    );
    // The turns of the formula are left out: what stands there is a word that the solver did not make.
    assert_eq!(
        shown(&run, "S4"),
        ["26/orbit: 26", "26/seed_length: 46", "26/formula: [[[[·, ·], ·], ·], ·]", "26/collateral: 30"]
    );
    assert_eq!(shown(&run, "S5").len(), 2);
    assert!(!shown(&run, "S5").join(" ").contains("49"), "the twist that the manual finds is not shown");
    assert!(shown(&run, "S6")[0].ends_with(": module seeds requires [];"));
    let trees = c600_digest::sha256_hex(&std::fs::read(checkout().join("assets/execution_trees.json.gz")).unwrap());
    assert_eq!(shown(&run, "S7").last().unwrap(), &format!("sha256: {trees}"));
}

/// Never 2 and 3, without a solve: each answer alone decides its point, and no sentence holds what would be right.
#[test]
fn a_reading_is_passed_by_all_that_its_files_show_and_by_nothing_less() {
    let mut run = Try::settings("S1", folder("answers"));
    for level in STEPS {
        run.level = level;
        let Value::Object(right) = expected(level) else { unreachable!() };
        let asks: Vec<String> = readings::of(level).unwrap().asks.iter().map(|ask| ask.name.clone()).collect();
        assert_eq!(asks.iter().collect::<std::collections::BTreeSet<_>>(), right.keys().collect(), "{level}");
        assert_eq!(run.undone(), asks);
        for ask in &asks {
            let mut part = right.clone();
            part.remove(ask);
            assert_eq!(run.missing(Value::Object(part.clone())), [ask.as_str()], "{level}");
            let other = match &right[ask] {
                Value::Int(n) => vec![Value::Int(n + 1), Value::Int(-1 - n), text(&n.to_string())],
                Value::Bool(yes) => vec![Value::Bool(!yes), Value::Int(0)],
                Value::Array(said) if said.is_empty() => vec![words(&["file"]), text("")],
                Value::Array(said) => vec![words(&[]), Value::Array([&said[..], &said[..]].concat()), said[0].clone()],
                _ => vec![text("refuted"), text(""), Value::Null, words(&[])],
            };
            for wrong in other {
                part.insert(ask.clone(), wrong);
                assert_eq!(run.missing(Value::Object(part.clone())), [ask.as_str()], "{level}");
            }
        }
        assert!(!run.marked(level));
        assert_eq!(run.missing(Value::Object(right)), NOTHING, "{level}");
        assert!(run.marked(level));
    }
    let list = run.list();
    let branches = at(&list, "branches").as_array().unwrap().to_vec();
    let language = branches.iter().find(|branch| word(branch, "part") == "language").unwrap();
    assert_eq!(at(language, "passed"), Value::Bool(true));
}

/// Never 3: what a check says of a wrong answer holds neither the value nor another hint.
#[test]
fn no_sentence_of_a_reading_says_what_would_be_right() {
    let run = Try::settings("S1", folder("says"));
    for level in STEPS {
        let told = run.ask(&json::object([("check", text(level)), ("answer", json::object([]))])).unwrap();
        for point in at(&told, "points").as_array().unwrap() {
            assert_eq!(word(point, "says"), "This is not answered yet.");
        }
        let wrong = readings::of(level).unwrap().asks.iter().map(|ask| (ask.name.as_str(), Value::Null));
        let told = run.ask(&json::object([("check", text(level)), ("answer", object(wrong.collect()))])).unwrap();
        for point in at(&told, "points").as_array().unwrap() {
            assert_eq!(word(point, "says"), "The files do not show this.");
        }
    }
}

/// Never 1: a file beside the program that is not the recorded one is neither shown nor taken for an answer.
#[test]
fn another_file_than_the_recorded_one_is_refused() {
    let away = folder("files");
    for (level, file) in [("S4", "seed_atlas.json"), ("S7", "execution_trees.json.gz")] {
        let reading = readings::of(level).unwrap();
        assert!(readings::read(reading, &away).unwrap_err().contains(file), "{level}: a file that is not there");
        let mut bytes = std::fs::read(checkout().join("assets").join(file)).unwrap();
        std::fs::write(away.join(file), &bytes).unwrap();
        assert!(readings::read(reading, &away).is_ok());
        let last = bytes.len() - 1;
        bytes[last] ^= 1;
        std::fs::write(away.join(file), &bytes).unwrap();
        assert!(readings::read(reading, &away).unwrap_err().contains("another file than the recorded one"), "{level}");
    }
}

/// Never 3: the solve that stands open is not touched, and a level with a copy is no reading.
#[test]
fn a_reading_leaves_the_open_solve_alone() {
    let run = Try::settings("S5", folder("beside"));
    let solve = run.home.join("solve");
    run.stand.create(&solve, false);
    let before = held(&solve);
    assert_eq!(run.missing(expected("S5")), NOTHING);
    assert!(!before.is_empty() && held(&solve) == before);
    assert!(run.ask(&json::object([("read", text("LV1"))])).is_err());
}
