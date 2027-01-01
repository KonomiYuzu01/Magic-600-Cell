//! What a log carries of a solve beside its moves (P3-H; ADR-D01.2, .65, .78): goals, names and states of lines, the line
//! that stands, stretches, the plan and the layers of locks, each in an extension of its own. What goes out comes in; each
//! damage is a problem of the step `format`; a closed layer is refused by a reader that does not know it; and a log that has
//! none of this keeps its bytes.

mod common;

use std::collections::{BTreeMap, BTreeSet};

use c600_kernel::json::{self, Value};
use c600_kernel::{ORBITS, PIECES};
use c600_log::solve::{BlockMember, Goal, Group, Holds, Layer, Line, OrbitPlan, Parts, Plan, Stands, Stretch, Tool};
use c600_log::{code, compile, read, record, write, Extension, Gate, Log, MoveAction, Problem, Recorder};

use common::{kernel, sha256};

const CLOSED: &str = "solve.locks.closed";
const NAMES: [&str; 6] = ["solve.goals", "solve.lines", CLOSED, "solve.locks.open", "solve.plans", "solve.stretches"];

fn word(letters: &[i64]) -> Value {
    let moves = Value::Array(letters.iter().map(|&m| Value::Int(m)).collect());
    Value::Array(vec![json::object([("kind", Value::String("word".to_owned())), ("moves", moves)])])
}

fn text(s: &str) -> Value {
    Value::String(s.to_owned())
}

/// The nodes of [`moves`]: 1, 2 and 3 on the first line, 5 and 6 on a second one that leaves it after 1, 8 on a third one
/// that was opened by itself after 2, and 9, the same with fewer letters. 4 and 7 move the cursor.
fn moves() -> Log {
    let mut r = Recorder::new(kernel());
    let commit = |r: &mut Recorder<'_>, letters: &[i64]| r.commit(&word(letters), "hand", "turn", None).unwrap();
    let ids = [commit(&mut r, &[2, 4, 6]), commit(&mut r, &[8]), commit(&mut r, &[10, 12])];
    assert!(r.select(Some(&ids[0]), None));
    commit(&mut r, &[14]);
    r.workspace("macro.save", json::object([("name", text("corner"))]), None);
    assert!(r.select(Some(&ids[1]), None));
    commit(&mut r, &[16, 18, 20]);
    r.partial_undo(1, None).unwrap();
    let log = r.finish();
    assert_eq!(
        log.moves.iter().map(|m| m.id.as_str()).collect::<Vec<_>>(),
        ["1", "2", "3", "4", "5", "6", "7", "8", "9"]
    );
    log
}

fn some(s: &str) -> Option<String> {
    Some(s.to_owned())
}

fn set<T: Ord + Clone>(of: &[T]) -> BTreeSet<T> {
    of.iter().cloned().collect()
}

/// [`moves`] with each part, each member of each form set at least once and null or empty at least once.
fn full() -> Log {
    let mut log = moves();
    let goal = |name: Option<&str>, done: Option<&str>, from, to| Goal {
        name: name.map(str::to_owned),
        done: done.map(str::to_owned),
        from,
        to,
    };
    let line = |line, name, dropped, opened| Line { line, name, dropped, opened };
    let stretch =
        |name, line, first: &str, last: &str| Stretch { name, line, first: first.to_owned(), last: last.to_owned() };
    let orbit = |note, tool, buffers, aside| OrbitPlan { note, tool, buffers, aside };
    let groups = set(&["set/ring".to_owned(), "block/home".to_owned(), "set/lost".to_owned()]);
    let last = PIECES as u64 - 1;
    log.solve = Parts {
        goals: vec![
            goal(Some("Cross"), Some("ring-count(4) == 0"), 0, Some(2)),
            goal(None, None, 2, Some(2)),
            goal(Some("Ring"), None, 5, None),
        ],
        lines: vec![
            line(None, some("first"), false, None),
            line(some("5"), None, true, None),
            line(some("t1"), some("try"), false, Some(7)),
        ],
        stands: vec![Stands { solve: None, line: some("t1") }],
        stretches: vec![stretch(some("cycle a"), None, "2", "3"), stretch(None, some("t1"), "1", "9")],
        layers: BTreeMap::from([
            (
                1,
                Layer {
                    name: some("Cross"),
                    on: true,
                    holds: Holds { places: set(&[0, 812, last]), pieces: set(&[7]), groups, orbits: set(&[3]) },
                },
            ),
            (
                2,
                Layer {
                    name: None,
                    on: false,
                    holds: Holds { groups: set(&["set/ring".to_owned(), "set/own".to_owned()]), ..Holds::default() },
                },
            ),
            (10, Layer { name: some("Nothing"), on: true, holds: Holds::default() }),
        ]),
        groups: BTreeMap::from([
            ("set/ring".to_owned(), Group::Places(set(&[5, 6]))),
            ("set/own".to_owned(), Group::Pieces(set(&[9]))),
            (
                "block/home".to_owned(),
                Group::Block(vec![
                    BlockMember { place: 4, piece: 3, exact: true, slots: Some(vec![9, 7]) },
                    BlockMember { place: 1, piece: 2, exact: false, slots: None },
                ]),
            ),
            ("set/lost".to_owned(), Group::Missing),
        ]),
        jumble: None,
        plans: vec![
            Plan {
                solve: None,
                order: vec![4, 1, 7],
                orbits: BTreeMap::from([
                    (
                        4,
                        orbit(
                            some("with the long cycle"),
                            Some(Tool::Macro { record: "macro/ring".to_owned(), version: 2 }),
                            Some([Some(812), Some(40)]),
                            false,
                        ),
                    ),
                    (34, orbit(None, Some(Tool::Module("cycles@3".to_owned())), Some([Some(812), None]), true)),
                    (0, orbit(None, None, None, false)),
                ]),
                tomorrow: some("finish the third ring"),
                told: Some(true),
            },
            Plan { solve: some("5"), order: Vec::new(), orbits: BTreeMap::new(), tomorrow: None, told: None },
        ],
    };
    log
}

/// The value of each extension as it stands in the record: `name`, `required`, `value`.
fn extensions(log: &Log) -> Vec<(String, bool, Value)> {
    let record = record(log).unwrap();
    let Some(list) = record.get("extensions").map(|v| v.as_array().unwrap()) else { return Vec::new() };
    let read = |e: &Value| {
        assert_eq!(e.as_object().unwrap().len(), 3);
        let Some(Value::Bool(required)) = e.get("required") else { panic!() };
        (e.get("name").unwrap().as_str().unwrap().to_owned(), *required, e.get("value").unwrap().clone())
    };
    list.iter().map(read).collect()
}

/// The stored bytes of `log` with other extensions, sealed anew as a writer would seal them.
fn with(log: &Log, extensions: &[(String, bool, Value)]) -> Vec<u8> {
    let Value::Object(mut fields) = record(log).unwrap() else { panic!() };
    let Some(Value::Object(payload)) = fields.get_mut("payload") else { panic!() };
    payload.remove("seal");
    let list = extensions.iter().map(|(name, required, value)| {
        json::object([("name", text(name)), ("required", Value::Bool(*required)), ("value", value.clone())])
    });
    fields.insert("extensions".to_owned(), Value::Array(list.collect()));
    let seal = sha256(&c600_log::wire::json_bytes(&Value::Object(fields.clone())).unwrap());
    let Some(Value::Object(payload)) = fields.get_mut("payload") else { panic!() };
    payload.insert("seal".to_owned(), c600_log::wire::digest_ref("content", &seal));
    c600_log::wire::encode(&Value::Object(fields)).unwrap()
}

/// Asserts that the step `format` refuses these bytes with `code`, and that nothing of the log is taken over.
fn refused(bytes: &[u8], code: &str, why: &str) -> Problem {
    let compiled = compile(kernel(), bytes);
    let problem = compiled.problems().first().unwrap_or_else(|| panic!("{why}: it passed"));
    assert_eq!((problem.code, problem.gate), (code, Gate::Format), "{why}: {problem}");
    assert!(problem.at.starts_with("extensions"), "{why}: {problem}");
    assert!(compiled.log().is_none() && compiled.state().is_none(), "{why}");
    problem.clone()
}

/// The value at `path`, whose steps are names of members and indexes joined by dots.
fn at<'a>(value: &'a mut Value, path: &str) -> &'a mut Value {
    path.split('.').filter(|step| !step.is_empty()).fold(value, |value, step| match value {
        Value::Object(fields) => fields.get_mut(step).unwrap_or_else(|| panic!("{path}: no {step}")),
        Value::Array(items) => &mut items[step.parse::<usize>().unwrap()],
        _ => panic!("{path}: nothing in {step}"),
    })
}

fn parsed(text: &str) -> Value {
    json::parse(text.as_bytes()).unwrap()
}

#[test]
fn a_log_without_these_parts_keeps_its_bytes() {
    let log = moves();
    assert_eq!(
        sha256(&write(&log).unwrap()),
        "94e486d4e81e3c9822da6849a36932a4337af76ce33a46aea9f45b52bde20057",
        "taken from the writer before it knew any part"
    );
}

#[test]
fn what_goes_out_comes_in() {
    let log = full();
    let bytes = write(&log).unwrap();
    let compiled = compile(kernel(), &bytes);
    assert!(compiled.passed(), "{:#?}", compiled.problems());
    assert_eq!(compiled.log(), Some(&log));
    assert_eq!(write(&read(&bytes).unwrap()).unwrap(), bytes);
    assert!(
        log.extensions.is_empty() && compiled.log().unwrap().extensions.is_empty(),
        "none of them is an unknown one"
    );

    // Each part alone, and the log without any.
    let whole = full().solve;
    let alone = [
        ("solve.goals", Parts { goals: whole.goals.clone(), ..Parts::default() }),
        ("solve.lines", Parts { stands: vec![Stands { solve: None, line: some("5") }], ..Parts::default() }),
        ("solve.plans", Parts { plans: whole.plans.clone(), ..Parts::default() }),
        ("solve.stretches", Parts { stretches: whole.stretches[..1].to_vec(), ..Parts::default() }),
        (CLOSED, Parts { layers: BTreeMap::from([(10, whole.layers[&10].clone())]), ..Parts::default() }),
    ];
    for (name, solve) in alone {
        let log = Log { solve, ..moves() };
        assert_eq!(extensions(&log).iter().map(|e| e.0.as_str()).collect::<Vec<_>>(), [name]);
        assert_eq!(read(&write(&log).unwrap()).unwrap(), log, "{name}");
    }
    assert_eq!(record(&moves()).unwrap().get("extensions"), None);
}

/// The form of each extension. A change here is a change of what older logs hold: such a form takes another name.
#[test]
fn the_extensions_have_this_form() {
    let written = extensions(&full());
    assert_eq!(written.iter().map(|e| e.0.as_str()).collect::<Vec<_>>(), NAMES);
    assert!(written.iter().all(|(name, required, _)| *required == (name == CLOSED)), "only a closed layer is required");
    let last = PIECES - 1;
    let form = [
        r#"[{"done":"ring-count(4) == 0","from":"0","name":"Cross","to":"2"},{"done":null,"from":"2","name":null,"to":"2"},
            {"done":null,"from":"5","name":"Ring","to":null}]"#,
        r#"{"lines":[{"dropped":false,"line":null,"name":"first","opened":null},{"dropped":true,"line":"5","name":null,"opened":null},
            {"dropped":false,"line":"t1","name":"try","opened":"7"}],"stands":[{"line":"t1","solve":null}]}"#,
        &format!(
            r#"{{"groups":[{{"group":"block/home","kind":"block","members":[{{"exact":true,"piece":3,"place":4,"slots":[9,7]}},{{"exact":false,"piece":2,"place":1,"slots":null}}]}},
            {{"group":"set/lost","kind":null,"members":null}},{{"group":"set/ring","kind":"position","members":[5,6]}}],
            "layers":[{{"holds":{{"groups":["block/home","set/lost","set/ring"],"orbits":[3],"pieces":[7],"places":[0,812,{last}]}},"layer":"1","name":"Cross"}},
            {{"holds":{{"groups":[],"orbits":[],"pieces":[],"places":[]}},"layer":"10","name":"Nothing"}}]}}"#
        ),
        r#"{"groups":[{"group":"set/own","kind":"identity","members":[9]}],
            "layers":[{"holds":{"groups":["set/own","set/ring"],"orbits":[],"pieces":[],"places":[]},"layer":"2","name":null}]}"#,
        r#"[{"orbits":{"0":{"aside":false,"buffers":null,"note":null,"tool":null},"34":{"aside":true,"buffers":[812,null],"note":null,"tool":{"module":"cycles@3"}},
            "4":{"aside":false,"buffers":[812,40],"note":"with the long cycle","tool":{"record":"macro/ring","version":"2"}}},
            "order":[4,1,7],"solve":null,"told":true,"tomorrow":"finish the third ring"},{"orbits":{},"order":[],"solve":"5","told":null,"tomorrow":null}]"#,
        r#"[{"first":"2","last":"3","line":null,"name":"cycle a"},{"first":"1","last":"9","line":"t1","name":null}]"#,
    ];
    for ((name, _, value), form) in written.iter().zip(form) {
        assert_eq!(value.canonical(), parsed(form).canonical(), "{name}");
    }
}

/// Every place of a value: the path of each value in it, itself included.
fn places(value: &Value, path: &str, out: &mut Vec<String>) {
    out.push(path.to_owned());
    let mut go = |step: String, value: &Value| {
        places(value, &if path.is_empty() { step } else { format!("{path}.{step}") }, out)
    };
    match value {
        Value::Object(fields) => fields.iter().for_each(|(key, value)| go(key.clone(), value)),
        Value::Array(items) => items.iter().enumerate().for_each(|(i, value)| go(i.to_string(), value)),
        _ => {}
    }
}

/// Every single damage of a form: a value of another kind in each place, a member too few and one too many in each object.
#[test]
fn a_damage_in_any_place_is_a_problem_of_the_format() {
    let log = full();
    let whole = extensions(&log);
    let mut done = 0;
    for n in 0..whole.len() {
        let mut all = Vec::new();
        places(&whole[n].2, "", &mut all);
        for path in all {
            let mut damage = |what: &str, by: &dyn Fn(&mut Value)| {
                let mut changed = whole.clone();
                by(at(&mut changed[n].2, &path));
                refused(
                    &with(&log, &changed),
                    code::PERSISTENCE_FORMAT,
                    &format!("{} at `{path}`: {what}", whole[n].0),
                );
                done += 1;
            };
            damage("another kind of value", &|value| {
                *value = match value {
                    Value::Int(_) => Value::Bool(true),
                    Value::Null | Value::Array(_) => json::object([]),
                    Value::Object(_) => Value::Array(Vec::new()),
                    _ => Value::Int(1),
                }
            });
            let mut value = whole[n].2.clone();
            let Value::Object(fields) = at(&mut value, &path) else { continue };
            damage("a member too many", &|value| {
                let Value::Object(fields) = value else { panic!() };
                fields.insert("x".to_owned(), Value::Null);
            });
            // The orbits of a plan are a map: any of them may be missing.
            for key in fields.keys().filter(|_| !path.ends_with("orbits")) {
                damage("a member too few", &|value| {
                    let Value::Object(fields) = value else { panic!() };
                    fields.remove(key);
                });
            }
        }
    }
    assert!(done > 250, "{done}");
}

/// Damages that keep the kinds of the values: an order, an end, a reference or a range that does not hold. Each case is the
/// place that is changed, after `>` the place that the problem names where that is another one, the new value there and what
/// is wrong with it; a case without a word on this is no damage.
#[test]
fn a_part_that_does_not_hold_together_is_a_problem_of_the_format() {
    let log = full();
    let whole = extensions(&log);
    let (pieces, orbits) = (PIECES.to_string(), ORBITS.to_string());
    let twice = r#"[{"done":null,"from":"0","name":"a","to":"3"},{"done":null,"from":"2","name":"b","to":"4"}]"#;
    let open = r#"[{"done":null,"from":"0","name":"a","to":null},{"done":null,"from":"2","name":"b","to":"4"}]"#;
    // The layer holds one piece besides.
    let many = |n: u64| format!("[{}]", (0..n).map(|n| n.to_string()).collect::<Vec<_>>().join(","));
    let layers = |ids: std::ops::Range<u64>| {
        let holds = r#"{"groups":[],"orbits":[],"pieces":[],"places":[]}"#;
        let layers = ids.map(|id| format!(r#"{{"holds":{holds},"layer":"{id}","name":""}}"#)).collect::<Vec<_>>();
        format!(r#"{{"groups":[],"layers":[{}]}}"#, layers.join(","))
    };
    let cases: &[(&str, &str, &str, &str)] = &[
        ("solve.goals", "", "[]", "a part that holds nothing is not written"),
        ("solve.goals", " > 1.from", twice, "two goals at one time"),
        ("solve.goals", " > 1.from", open, "an open goal that another one follows"),
        ("solve.goals", "0.to", r#""10""#, "an end after the last entry"),
        ("solve.goals", "2.from", r#""10""#, "a beginning after the last entry"),
        ("solve.goals", "2.to", r#""4""#, "an end before the beginning"),
        ("solve.goals", "0.from", r#""00""#, "a number in another spelling"),
        ("solve.lines", "", r#"{"lines":[],"stands":[]}"#, "a part that holds nothing"),
        ("solve.lines", "lines.1.line", r#""4""#, "a line that a move of the cursor opened"),
        ("solve.lines", "lines.1.line", r#""77""#, "a line of no entry"),
        ("solve.lines", "lines.1.line", "null", "a line twice"),
        ("solve.lines", "lines.0.line > lines.1.line", r#""8""#, "lines in another order than they began"),
        ("solve.lines", "lines.2.line", r#""6""#, "a line opened by itself with the name of an entry"),
        ("solve.lines", "lines.2.line", "null", "a line opened by itself without a name of its own"),
        ("solve.lines", "lines.2.line", r#""""#, "a line opened by itself with an empty name"),
        ("solve.lines", "lines.2.opened", r#""10""#, "a line opened after the last entry"),
        (
            "solve.lines",
            "lines.2.opened > lines.2.line",
            r#""3""#,
            "a line opened before the one that stands ahead of it",
        ),
        ("solve.lines", "lines.2.dropped > stands.0.line", "true", "the line that stands is dropped"),
        ("solve.lines", "stands.0.line", r#""5""#, "the line that stands is dropped"),
        ("solve.lines", "stands.0.line", r#""t2""#, "no such line stands"),
        ("solve.lines", "stands.0.solve", r#""t1""#, "a solve that no entry began"),
        (
            "solve.lines",
            "stands > stands.1.solve",
            r#"[{"line":"2","solve":null},{"line":"3","solve":null}]"#,
            "two lines of one solve stand",
        ),
        (CLOSED, "", r#"{"groups":[],"layers":[]}"#, "a part that holds nothing"),
        (CLOSED, "layers.0.layer > layers.1.layer", r#""10""#, "one number twice"),
        (CLOSED, "layers.0.layer > layers.1.layer", r#""11""#, "layers in another order"),
        (CLOSED, "layers.0.holds.places", "[812,0]", "places in another order"),
        (CLOSED, "layers.0.holds.places", "[0,0]", "a place twice"),
        (CLOSED, "layers.0.holds.places", &format!("[{pieces}]"), "a place that is none"),
        (CLOSED, "layers.0.holds.places", "[-1]", "a place that is none"),
        (CLOSED, "layers.0.holds.places", &many(4_095), ""),
        (CLOSED, "layers.0.holds.places", &many(4_096), "more than 4,096 single members"),
        (CLOSED, "layers.0.holds.pieces", &format!("[{pieces}]"), "a piece that is none"),
        (CLOSED, "layers.0.holds.orbits", &format!("[{orbits}]"), "an orbit that is none"),
        (CLOSED, "layers.0.holds.groups > groups", r#"["block/home","set/lost"]"#, "a group that no layer holds"),
        (
            CLOSED,
            "layers.0.holds.groups > groups",
            r#"["block/home","set/lost","set/other","set/ring"]"#,
            "a group that is not told",
        ),
        (CLOSED, "layers.0.holds.groups", r#"["block/home","set/lost","set/lost","set/ring"]"#, "a group twice"),
        (CLOSED, "groups.1.group > groups", r#""set/ring""#, "a group told twice"),
        (CLOSED, "groups.0.kind", r#""position""#, "a block told as places"),
        (CLOSED, "groups.2.kind", r#""block""#, "a set told as a block"),
        (CLOSED, "groups.2.kind", r#""ring""#, "a kind that is none"),
        (CLOSED, "groups.2.kind", "null", "members of no kind"),
        (CLOSED, "groups.1.kind > groups.1.members", r#""position""#, "a kind without members"),
        (CLOSED, "groups.2.members", "[6,5]", "members in another order"),
        (CLOSED, "groups.2.members", &format!("[{pieces}]"), "a member that is none"),
        (CLOSED, "groups.0.members.0.piece", &pieces, "a piece of a block that is none"),
        (CLOSED, "groups.0.members.0.place", &pieces, "a place of a block that is none"),
        ("solve.locks.open", "layers.0.layer", r#""1""#, "the number of a closed layer"),
        ("solve.locks.open", "groups", r#"[]"#, "a group that is not told"),
        (
            "solve.locks.open",
            "groups",
            r#"[{"group":"set/own","kind":"identity","members":[9]},{"group":"set/ring","kind":"position","members":[1]}]"#,
            "a group of a closed layer told again",
        ),
        ("solve.plans", "", "[]", "a part that holds nothing"),
        ("solve.plans", "1.solve", "null", "two plans of one solve"),
        ("solve.plans", "1.solve", r#""7""#, "a solve that no node began"),
        ("solve.plans", "0.solve > 1.solve", r#""8""#, "solves in another order"),
        ("solve.plans", "0.order", "[4,4]", "an orbit twice in the order"),
        ("solve.plans", "0.order", &format!("[{orbits}]"), "an orbit that is none"),
        ("solve.plans", "0.orbits.4.buffers", "[40,40]", "the same place twice"),
        ("solve.plans", "0.orbits.4.buffers", "[null,null]", "no buffer in the form of two"),
        ("solve.plans", "0.orbits.4.buffers", "[40]", "one buffer"),
        ("solve.plans", "0.orbits.4.buffers", "[40,41,42]", "three buffers"),
        ("solve.plans", "0.orbits.4.buffers", &format!("[40,{pieces}]"), "a place that is none"),
        (
            "solve.plans",
            "0.orbits.4.tool > 0.orbits.4.tool.record",
            r#"{"module":"a","record":"b","version":"1"}"#,
            "a tool that is two",
        ),
        ("solve.plans", "0.orbits.4.tool > 0.orbits.4.tool.record", "{}", "a tool that is none"),
        ("solve.stretches", "", "[]", "a part that holds nothing"),
        ("solve.stretches", "0.line", r#""t2""#, "a stretch on no line"),
        ("solve.stretches", "0.first", r#""3""#, ""),
        ("solve.stretches", "0.last", r#""1""#, "an end before the beginning"),
        ("solve.stretches", "0.last", r#""5""#, "ends on two ways"),
        ("solve.stretches", "0.last", r#""6""#, "an end that is no turn"),
        ("solve.stretches", "0.last", r#""7""#, "an end that is a move of the cursor"),
        ("solve.stretches", "0.first", r#""77""#, "an end that is no entry"),
    ];
    for (name, path, to, why) in cases {
        let (path, told) = path.split_once(" > ").unwrap_or((path, path));
        let mut changed = whole.clone();
        let n = changed.iter().position(|e| e.0 == *name).unwrap();
        *at(&mut changed[n].2, path) = parsed(to);
        let bytes = with(&log, &changed);
        if why.is_empty() {
            assert!(read(&bytes).is_ok(), "{name} at `{path}`: {to} is no damage");
            continue;
        }
        let problem = refused(&bytes, code::PERSISTENCE_FORMAT, &format!("{name} at `{path}`: {why}"));
        let place = problem.at.replace("].", ".").replace(']', "").replace('[', ".");
        let told = format!("extensions.{n}.value.{told}");
        assert_eq!(place, told.trim_end_matches('.'), "{name} at `{path}`: {why}: {problem}");
    }
    // An orbit of a plan under a name that is none.
    for name in ["35", "04", "-1", "x", ""] {
        let mut changed = whole.clone();
        let Value::Object(orbits) = at(&mut changed[4].2, "0.orbits") else { panic!() };
        let one = orbits.remove("4").unwrap();
        orbits.insert(name.to_owned(), one);
        refused(&with(&log, &changed), code::PERSISTENCE_FORMAT, name);
    }
    // 64 layers, the closed and the open ones together.
    let locks = |closed: String, open: String| {
        [(CLOSED.to_owned(), true, parsed(&closed)), ("solve.locks.open".to_owned(), false, parsed(&open))]
    };
    assert!(read(&with(&log, &locks(layers(1..33), layers(33..65)))).is_ok());
    refused(&with(&log, &locks(layers(1..33), layers(33..66))), code::PERSISTENCE_FORMAT, "65 layers");
    // Without the lines, a stretch on one that was opened by itself has none.
    let mut changed = whole.clone();
    changed.remove(1);
    refused(&with(&log, &changed), code::PERSISTENCE_FORMAT, "the line of a stretch is gone");
}

/// A log says of each extension whether a reader that does not know it may go on. A known one says it as it is, an unknown
/// one that is required refuses the log, and an unknown one that is not is kept and written back.
#[test]
fn a_reader_keeps_what_it_may_and_refuses_what_it_must() {
    let log = full();
    let whole = extensions(&log);
    for n in 0..whole.len() {
        let mut changed = whole.clone();
        changed[n].1 = !changed[n].1;
        refused(&with(&log, &changed), code::PERSISTENCE_FORMAT, &format!("{} with the other word", whole[n].0));
    }
    // To a reader that does not know it, a closed layer is this.
    let mut changed = whole.clone();
    changed[2].0 = "solve.locks.closed.later".to_owned();
    refused(&with(&log, &changed), code::PERSISTENCE_VERSION, "a required one that nobody here knows");

    let unknown =
        |name: &str| Extension { name: name.to_owned(), required: false, value: json::object([("a", Value::Int(1))]) };
    let extended =
        Log { extensions: vec![unknown("a.first"), unknown("solve.notebooks"), unknown("x.later")], ..full() };
    let written = extensions(&extended);
    assert!(written.is_sorted_by(|a, b| a.0 < b.0) && written.len() == 9);
    let bytes = write(&extended).unwrap();
    assert_eq!(read(&bytes).unwrap(), extended);
    assert!(compile(kernel(), &bytes).passed());
    // One of them twice, and the known ones in another order.
    let mut changed = whole.clone();
    changed.insert(1, changed[0].clone());
    refused(&with(&log, &changed), code::NONCANONICAL, "a known one twice");
    let mut changed = whole;
    changed.swap(0, 1);
    refused(&with(&log, &changed), code::NONCANONICAL, "in another order");
}

/// The writer makes nothing that the reader refuses: what a solve must not hold is a problem of the export.
#[test]
fn the_writer_refuses_what_the_reader_would() {
    let layer = |orbit: u64| Layer { name: None, on: true, holds: Holds { orbits: set(&[orbit]), ..Holds::default() } };
    let goal = |from, to| Goal { name: some("a"), done: None, from, to };
    let stretch = |line: Option<&str>, first: &str, last: &str| Stretch {
        name: None,
        line: line.map(str::to_owned),
        first: first.to_owned(),
        last: last.to_owned(),
    };
    let orbit = OrbitPlan { note: None, tool: None, buffers: Some([None, None]), aside: false };
    let plan = Plan { solve: None, order: vec![], orbits: BTreeMap::from([(1, orbit)]), tomorrow: None, told: None };
    let parts = Parts::default;
    let cases = [
        ("65 layers", Parts { layers: (1..66).map(|n| (n, layer(n % 35))).collect(), ..parts() }),
        (
            "a group that no layer holds",
            Parts { groups: BTreeMap::from([("set/a".to_owned(), Group::Missing)]), ..parts() },
        ),
        (
            "a group that is not told",
            Parts {
                layers: BTreeMap::from([(
                    1,
                    Layer { holds: Holds { groups: set(&["set/a".to_owned()]), ..Holds::default() }, ..layer(1) },
                )]),
                ..parts()
            },
        ),
        ("two goals at one time", Parts { goals: vec![goal(0, Some(3)), goal(2, None)], ..parts() }),
        (
            "a stretch whose way leads past its first step",
            Parts { stretches: vec![stretch(None, "8", "9")], ..parts() },
        ),
        ("a stretch on no line", Parts { stretches: vec![stretch(some("t2").as_deref(), "2", "3")], ..parts() }),
        ("no buffer in the form of two", Parts { plans: vec![plan], ..parts() }),
    ];
    for (why, solve) in cases {
        let refused = write(&Log { solve, ..moves() });
        let problem = refused.err().unwrap_or_else(|| panic!("{why}: it was written"));
        assert_eq!((problem.code, problem.gate), (code::PERSISTENCE_FORMAT, Gate::Format), "{why}: {problem}");
        assert!(problem.at.starts_with("extensions"), "{why}: {problem}");
    }
    // An action that is none, which no reader ever sees in the moves.
    let mut torn = moves();
    let MoveAction::Commit(commit) = &mut torn.moves[1].action else { panic!() };
    commit.parent = some("77");
    torn.solve = Parts { stretches: vec![stretch(None, "2", "3")], ..parts() };
    assert!(write(&torn).is_ok(), "the moves are the check of a compile");
}

/// A log from outside with as many stretches as it has moves is read in the time of its length.
#[test]
fn many_stretches_over_a_long_way_do_not_hold_the_reader() {
    const MOVES: usize = 40_000;
    let mut log = moves();
    let one = log.moves[0].clone();
    log.moves = (1..=MOVES)
        .map(|n| {
            let mut entry = one.clone();
            entry.id = n.to_string();
            let MoveAction::Commit(commit) = &mut entry.action else { panic!() };
            commit.parent = (n > 1).then(|| (n - 1).to_string());
            entry
        })
        .collect();
    log.saved.moves = some(&MOVES.to_string());
    let stretch = |last: usize| Stretch { name: None, line: None, first: "1".to_owned(), last: last.to_string() };
    log.solve = Parts { stretches: (1..=MOVES).map(stretch).collect(), ..Parts::default() };
    let begun = std::time::Instant::now();
    let bytes = write(&log).unwrap();
    assert_eq!(read(&bytes).unwrap(), log);
    // Some seconds in a debug build, and minutes if each stretch walked its way.
    assert!(begun.elapsed().as_secs() < 60, "{:?}", begun.elapsed());
}
