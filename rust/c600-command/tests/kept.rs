//! The records of the round of the ADR changes (`src/layer/kept.rs`; owner, 31 December 2026): each has one form, one
//! reader and one writer. What is written reads back as it was, by the bytes that the documentation shows, and a
//! payload with another member, without one or with one of another kind is refused whole.

use c600_command::code;
use c600_command::kept::{
    Block, BlockMember, BlockMode, Boxed, Branch, Goal, Holds, Kept, Lock, OrbitPlan, Plan, PlanTool, Shelf, Stretch,
};
use c600_kernel::json::{self, Value};

fn parse(text: &str) -> Value {
    json::parse(text.as_bytes()).unwrap_or_else(|_| panic!("{text}"))
}

/// `record` has the payload `text`, and only that payload under the names of its kind gives it back.
fn reads<T: Kept + PartialEq + std::fmt::Debug>(record: T, text: &str) {
    let payload = parse(text);
    assert_eq!(record.to_payload().canonical(), payload.canonical());
    let name = format!("{}1", T::PREFIX);
    assert_eq!(T::read(&name, &payload).as_ref(), Ok(&record), "{text}");
    for foreign in ["note/1", "", "macro/m"] {
        assert_eq!(T::read(foreign, &payload).unwrap_err().code, code::NAMED_OBJECT_INVALID, "{foreign}");
    }
    for (what, other) in broken(&payload) {
        let read = T::read(&name, &other);
        assert_eq!(read.map_err(|e| e.code), Err(code::NAMED_OBJECT_INVALID), "{what}: {}", other.canonical());
    }
}

/// `value` with one thing wrong, at every object in it: a member more, a member less, a member of a kind that no record
/// has.
fn broken(value: &Value) -> Vec<(String, Value)> {
    let mut out = Vec::new();
    match value {
        Value::Object(members) => {
            // The orbits of a plan are named by their numbers: any other name is wrong there, and one of them may be
            // missing.
            let numbered = !members.is_empty() && members.keys().all(|key| key.parse::<u64>().is_ok());
            let mut more = members.clone();
            more.insert("more".to_owned(), Value::Null);
            out.push(("a member more".to_owned(), Value::Object(more)));
            for (key, member) in members {
                let mut less = members.clone();
                less.remove(key);
                if !numbered {
                    out.push((format!("without {key}"), Value::Object(less)));
                }
                // No member is a list of lists, and none is a number below zero.
                for wrong in [Value::Array(vec![Value::Array(Vec::new())]), Value::Int(-1)] {
                    let mut other = members.clone();
                    other.insert(key.clone(), wrong);
                    out.push((format!("another {key}"), Value::Object(other)));
                }
                for (what, inner) in broken(member) {
                    let mut other = members.clone();
                    other.insert(key.clone(), inner);
                    out.push((format!("{key}: {what}"), Value::Object(other)));
                }
            }
        }
        Value::Array(items) => {
            for (n, item) in items.iter().enumerate() {
                for (what, inner) in broken(item) {
                    let mut other = items.clone();
                    other[n] = inner;
                    out.push((format!("{n}: {what}"), Value::Array(other)));
                }
            }
        }
        _ => {}
    }
    out
}

fn some(text: &str) -> Option<String> {
    Some(text.to_owned())
}

#[test]
fn a_goal_reads_back() {
    let open = Goal { name: "first ring".into(), done: None, from: 90, to: None };
    reads(open, r#"{"name": "first ring", "done": null, "from": 90, "to": null}"#);
    let ended = Goal { name: "ring".into(), done: some("when it is closed"), from: 0, to: Some(131) };
    reads(ended, r#"{"name": "ring", "done": "when it is closed", "from": 0, "to": 131}"#);
}

#[test]
fn a_line_and_a_stretch_read_back() {
    reads(Branch { name: some("other corner"), dropped: false }, r#"{"name": "other corner", "dropped": false}"#);
    reads(Branch { name: None, dropped: true }, r#"{"name": null, "dropped": true}"#);
    let marked = Stretch { name: some("cycle a"), line: 118, first: Some(120), last: Some(126) };
    reads(marked, r#"{"name": "cycle a", "line": 118, "first": 120, "last": 126}"#);
    let gone = Stretch { name: None, line: 0, first: None, last: None };
    reads(gone, r#"{"name": null, "line": 0, "first": null, "last": null}"#);
}

#[test]
fn a_lock_and_a_block_read_back() {
    let holds = Holds { places: vec![812], pieces: vec![7], groups: vec!["set/ring".into()], orbits: vec![3] };
    reads(
        Lock { name: "Cross".into(), on: true, holds },
        r#"{"name": "Cross", "on": true,
            "holds": {"places": [812], "pieces": [7], "groups": ["set/ring"], "orbits": [3]}}"#,
    );
    reads(
        Lock { name: "empty".into(), on: false, holds: Holds::default() },
        r#"{"name": "empty", "on": false, "holds": {"places": [], "pieces": [], "groups": [], "orbits": []}}"#,
    );
    let members = vec![
        BlockMember { place: 5, piece: 9, mode: BlockMode::Exact, slots: Some(vec![31, 30]) },
        BlockMember { place: 6, piece: 6, mode: BlockMode::Position, slots: None },
    ];
    reads(
        Block { members },
        r#"{"members": [{"place": 5, "piece": 9, "mode": "exact", "slots": [31, 30]},
                        {"place": 6, "piece": 6, "mode": "position", "slots": null}]}"#,
    );
    reads(Block::default(), r#"{"members": []}"#);
    // The rows' two modes and no other word.
    let other = parse(r#"{"members": [{"place": 5, "piece": 9, "mode": "both", "slots": null}]}"#);
    assert!(Block::read("block/home", &other).is_err());
}

#[test]
fn a_plan_reads_back() {
    // Nothing was ordered or said, and nobody fills it in.
    reads(Plan::default(), r#"{"order": [], "orbits": {}, "tomorrow": null, "told": null}"#);
    let plan = |tool| {
        let orbit =
            OrbitPlan { note: some("with the long cycle"), tool, buffers: Some([Some(812), Some(40)]), aside: false };
        let orbits = [(4, orbit), (12, OrbitPlan { aside: true, ..OrbitPlan::default() })].into();
        Plan { order: vec![4, 1, 7], orbits, tomorrow: some("finish the third ring"), told: Some(true) }
    };
    let written = |tool: &str| {
        format!(
            r#"{{"order": [4, 1, 7],
                "orbits": {{"4": {{"note": "with the long cycle", "tool": {tool}, "buffers": [812, 40], "aside": false}},
                            "12": {{"note": null, "tool": null, "buffers": null, "aside": true}}}},
                "tomorrow": "finish the third ring", "told": true}}"#
        )
    };
    // A saved macro, a module of the solver's own with its version, and a shipped one.
    let saved = PlanTool::Macro { record: "macro/ring".into(), version: 2 };
    reads(plan(Some(saved)), &written(r#"{"record": "macro/ring", "version": 2}"#));
    for module in ["cycles@3", "words"] {
        let tool = PlanTool::Module { module: module.into() };
        reads(plan(Some(tool)), &written(&format!(r#"{{"module": "{module}"}}"#)));
    }
    for tool in [
        r#"{"record": "set/ring", "version": 2}"#,
        r#"{"record": "macro/", "version": 2}"#,
        r#"{"record": "macro/ring", "version": 0}"#,
        r#"{"record": "macro/ring"}"#,
        r#"{"module": ""}"#,
        r#"{"module": "@3"}"#,
        r#"{"module": "cycles@0"}"#,
        r#"{"module": "cycles@03"}"#,
        r#"{"module": "cycles@"}"#,
        r#"{"module": "cycles", "version": 3}"#,
        r#""words""#,
    ] {
        assert!(Plan::read("plan/0", &parse(&written(tool))).is_err(), "{tool}");
    }
    // An orbit has one name: its number, as it is written.
    for name in ["04", "+4", "-4", "four", ""] {
        let orbit = r#"{"note": null, "tool": null, "buffers": null, "aside": true}"#;
        let named =
            parse(&format!(r#"{{"order": [], "orbits": {{"{name}": {orbit}}}, "tomorrow": null, "told": null}}"#));
        assert!(Plan::read("plan/0", &named).is_err(), "{name}");
    }
    // The buffers are a pair of which one side may be missing. Without both nothing stands there, as in a log.
    let planned = |pair: &str| {
        let orbit = format!(r#"{{"note": null, "tool": null, "buffers": {pair}, "aside": true}}"#);
        format!(r#"{{"order": [], "orbits": {{"4": {orbit}}}, "tomorrow": null, "told": null}}"#)
    };
    for (pair, buffers) in [("[812, null]", [Some(812), None]), ("[null, 40]", [None, Some(40)])] {
        let orbit = OrbitPlan { buffers: Some(buffers), aside: true, ..OrbitPlan::default() };
        reads(Plan { orbits: [(4, orbit)].into(), ..Plan::default() }, &planned(pair));
    }
    for pair in ["[]", "[812]", "[812, 40, 7]", "[812, 812]", "[null, null]", "[-1, 40]", "812"] {
        assert!(Plan::read("plan/0", &parse(&planned(pair))).is_err(), "{pair}");
    }
}

#[test]
fn a_file_in_the_box_reads_back() {
    reads(Boxed::default(), r#"{"shelf": null, "pinned": null}"#);
    for (shelf, name) in [
        (Shelf::Notes, "notes"),
        (Shelf::Tools, "tools"),
        (Shelf::Results, "results"),
        (Shelf::Trials, "trials"),
        (Shelf::Pictures, "pictures"),
    ] {
        assert_eq!((shelf.name(), Shelf::from_name(name)), (name, Some(shelf)));
        reads(Boxed { shelf: Some(shelf), pinned: Some(true) }, &format!(r#"{{"shelf": "{name}", "pinned": true}}"#));
    }
    assert!(Boxed::read("box/a", &parse(r#"{"shelf": "rings", "pinned": null}"#)).is_err());
}
