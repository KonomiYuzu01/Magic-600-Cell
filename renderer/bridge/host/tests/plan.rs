//! ADR-D01.63 and .64 over the C interface (P4-H, draft): the readings `solve.plan` and `solve.day`, Next in `solve.roles`,
//! the receipt of a take-over, and what a practice copy takes along. What the layer makes of a plan is judged in
//! `c600-command/tests/plan.rs`.

#[path = "../src/bin/c600-k2-fixtures/host.rs"]
mod host;

use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock};

use c600_kernel::json::{self, Value};
use c600_kernel::Kernel;
use c600_shell_host::fixture;
use host::Host;

struct Temp(PathBuf);
impl Drop for Temp {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).unwrap();
    }
}

impl Temp {
    fn new(name: &str) -> Temp {
        let root = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("plan-{name}-{}", std::process::id()));
        std::fs::create_dir(&root).unwrap();
        Temp(root)
    }
}

fn repo() -> PathBuf {
    std::path::absolute(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..")).unwrap()
}

fn menu() -> PathBuf {
    repo().join("research/jumbling/fixtures/wj-I_a.json")
}

fn text(text: &str) -> Value {
    Value::String(text.to_owned())
}

fn parsed(text: &str) -> Value {
    json::parse(text.as_bytes()).unwrap()
}

#[track_caller]
fn at<'a>(value: &'a Value, keys: &str) -> &'a Value {
    keys.split('/').fold(value, |value, key| value.get(key).unwrap_or_else(|| panic!("no {key} in {value:?}")))
}

fn tile(plan: &Value, orbit: usize) -> &Value {
    &at(plan, "tiles").as_array().unwrap()[orbit]
}

/// Two places of `orbit`.
fn places(orbit: usize) -> [i64; 2] {
    static KERNEL: LazyLock<Kernel> = LazyLock::new(|| Kernel::load(&repo().join("assets")).unwrap());
    let of: Vec<i64> = KERNEL.orbit_buffers(orbit).unwrap().into_iter().take(2).map(|place| place as i64).collect();
    of.try_into().unwrap()
}

/// A new solve in the folder `solve` of `folder`.
fn opened(folder: &Temp) -> Host {
    let host = Host::new(&repo().join("assets")).unwrap();
    let paths =
        [("session", folder.0.join("solve")), ("menu", menu())].map(|(name, path)| (name, host::text(&path).unwrap()));
    let [session, menu] = paths;
    host.lifecycle("session.new", json::object([session, menu, ("confirm", Value::Bool(true))])).unwrap();
    host
}

#[track_caller]
fn done(host: &Host, row: &str, args: &Value) -> Value {
    let receipt = host.invoke(row, args).unwrap();
    assert_eq!(at(&receipt, "status/name"), &text("completed"), "{row}: {}", receipt.canonical());
    receipt
}

fn plan(host: &Host, edits: &str) {
    done(host, "solve.plan.set", &json::object([("plan", parsed(edits))]));
}

fn day(host: &Host) -> Value {
    host.reading_with(&parsed(r#"{"read":"solve.day","since":"2026-12-31T00:00:00Z"}"#)).unwrap()
}

/// The host's newest receipt.
fn newest(host: &Host) -> Value {
    host.pump().unwrap();
    let receipts = host.receipts().unwrap();
    at(&receipts, "receipts").as_array().unwrap().last().unwrap().clone()
}

/// Never: a fresh solve has an order, a Next or a word that nobody gave it.
#[test]
fn a_fresh_solve_tells_no_plan_and_no_next() {
    let folder = Temp::new("fresh");
    let host = opened(&folder);
    let told = host.reading("solve.plan").unwrap();
    assert_eq!(at(&told, "plan"), &parsed(r#"{"record":"plan/1","version":0}"#), "the solve began at e1");
    assert_eq!(
        [at(&told, "order"), at(&told, "next"), at(&told, "tomorrow")],
        [&Value::Array(vec![]), &Value::Null, &Value::Null]
    );
    assert_eq!(at(&told, "tiles").as_array().unwrap().len(), 35);
    assert_eq!(at(&host.reading("solve.roles").unwrap(), "next"), &Value::Null);
    let counts = ["commits", "turns", "marks", "documents", "unsaved"].map(|name| at(&day(&host), name).clone());
    assert_eq!(counts, [0; 5].map(Value::Int));
    host.close().unwrap();
}

/// The page of the day counts the open documents and those that no file holds.
#[test]
fn the_day_counts_the_open_documents() {
    let folder = Temp::new("day");
    let host = opened(&folder);
    for _ in 0..2 {
        done(&host, "file.document.new", &json::object([("kind", text("script"))]));
    }
    let docs = host.documents().unwrap();
    let open = at(&docs, "documents").as_array().unwrap();
    assert_eq!(open.len(), 2);
    let dirty = open.iter().filter(|document| at(document, "dirty") == &Value::Bool(true)).count();
    let told = day(&host);
    assert_eq!([at(&told, "documents"), at(&told, "unsaved")], [2, dirty as i64].map(Value::Int).each_ref());
    let named = ["document", "number", "edit", "sha256", "file"].map(|name| (name, at(&open[0], name).clone()));
    let expect = json::object([("opening", at(&docs, "opening").clone()), ("document", json::object(named))]);
    host.edit_document_on(&expect, "a note\n").unwrap();
    let told = day(&host);
    assert_eq!([at(&told, "documents"), at(&told, "unsaved")], [2, 1.max(dirty as i64)].map(Value::Int).each_ref());
}

/// Never: a take-over whose receipt leaves the window to guess the tool, or the checker's line with the solver's word.
#[test]
fn the_receipt_of_a_take_over_names_the_tool_with_its_version() {
    let (folder, menu) = (Temp::new("receipt"), menu());
    let (out, assets) = (folder.0.join("fixture"), repo().join("assets"));
    // One turn, so that some orbits are open.
    fixture::write(Arc::new(Kernel::load(&assets).unwrap()), &assets, &menu, &out, &["KeyK"]).unwrap();
    let host = Host::new(&assets).unwrap();
    host.resume(&out.join(fixture::SESSION), &menu).unwrap();
    host.record().unwrap();
    let told = host.reading("solve.plan").unwrap();
    let open = (0..35).find(|&orbit| at(tile(&told, orbit), "left") != &Value::Int(0)).unwrap();
    let word = parsed(r#"{"confirm":true,"name":"ring","word":{"recipe":[{"kind":"word","moves":[5,-8]}]}}"#);
    done(&host, "macro.save", &word);
    let [a, b] = places(open);
    plan(&host, &format!(r#"[{{"set":"order","to":[{open}]}},{{"set":"buffers","orbit":{open},"to":[{a},{b}]}}]"#));
    let tool = r#"{"record":"macro/ring","version":1}"#;
    plan(&host, &format!(r#"[{{"set":"tool","orbit":{open},"to":{tool}}}]"#));
    let take = |tool: bool| {
        let plan = at(&host.reading("solve.plan").unwrap(), "plan").clone();
        let ticks = [("buffers", Value::Bool(true)), ("tool", Value::Bool(tool))];
        let [buffers, tool] = ticks;
        done(
            &host,
            "solve.plan.take",
            &json::object([("orbit", Value::Int(open as i64)), ("plan", plan), buffers, tool]),
        )
    };
    let undo = || {
        let hint = at(&host.status().unwrap(), "desk/undo").clone();
        let receipt = host.invoke("desk.undo", &json::object([("hint", hint)])).unwrap();
        assert_eq!(at(&receipt, "status/name"), &text("committed"), "{receipt:?}");
        assert_eq!(at(&newest(&host), "result"), &Value::Null);
    };
    for (ticked, named) in [(true, parsed(tool)), (false, Value::Null)] {
        let answer = take(ticked);
        let receipt = newest(&host);
        assert_eq!(at(&receipt, "row"), &text("solve.plan.take"));
        assert_eq!([at(&receipt, "result/type"), at(&receipt, "result/tool")], [&text("plan"), &named]);
        assert_eq!(at(&answer, "tool"), &named, "the answer to the press names it as well");
        assert_eq!(at(&host.reading("solve.roles").unwrap(), "orbit"), &Value::Int(open as i64));
        undo();
        assert_eq!(at(&host.reading("solve.roles").unwrap(), "orbit"), &Value::Null);
    }
    // On the orbit already, with the buffers as the plan has them: the tool is named, and there is nothing to step back to.
    take(false);
    let before = at(&host.status().unwrap(), "desk").clone();
    assert_eq!(at(&take(true), "tool"), &parsed(tool));
    assert_eq!(at(&newest(&host), "result/tool"), &parsed(tool));
    assert_eq!(at(&host.status().unwrap(), "desk"), &before);
    // A shipped module is there by its name; whether a version of the solver's own is, this host cannot say yet.
    let missing = |module: &str| {
        plan(&host, &format!(r#"[{{"set":"tool","orbit":7,"to":{{"module":"{module}"}}}}]"#));
        at(tile(&host.reading("solve.plan").unwrap(), 7), "tool/missing").clone()
    };
    let shipped = c600_module::fork::catalogue().keys().next().unwrap();
    assert_eq!([missing(shipped), missing("nothing_of_that_name")], [false, true].map(Value::Bool));
    host.close().unwrap();
    let lines = host.record_lines().unwrap();
    let results = lines.as_array().unwrap().iter().map(|line| at(line, "receipt/result"));
    let taken: Vec<_> = results.filter(|result| result.get("type") == Some(&text("plan"))).collect();
    assert_eq!(taken.len(), 4);
    assert!(taken.iter().all(|result| result.get("tool").is_none()));
}

/// Takes the seconds out of `tile`.
fn without_seconds(tile: &mut Value) -> Value {
    let Value::Object(fields) = tile else { panic!("a tile is an object") };
    fields.remove("seconds").unwrap()
}

/// Never: a practice copy without the plan or Next of its solve, with another one, or one that gives something back.
#[test]
fn a_practice_copy_takes_the_plan_and_next_along() {
    let folder = Temp::new("practice");
    let host = opened(&folder);
    let edits: Vec<String> = (0..35)
        .flat_map(|orbit| {
            let [a, b] = places(orbit);
            [
                format!(r#"{{"set":"note","orbit":{orbit},"to":"note {orbit}"}}"#),
                format!(r#"{{"set":"buffers","orbit":{orbit},"to":[{a},{b}]}}"#),
                format!(r#"{{"set":"tool","orbit":{orbit},"to":{{"record":"macro/ring","version":2}}}}"#),
            ]
        })
        .collect();
    for part in edits.chunks(64) {
        plan(&host, &format!("[{}]", part.join(",")));
    }
    plan(&host, r#"[{"set":"order","to":[7,4]},{"set":"tomorrow","to":"the third ring"},{"set":"told","to":true}]"#);
    done(&host, "orbit.switch", &parsed(r#"{"orbit":4}"#));
    let [piece, destination] = places(7);
    let pair = json::object([("piece", Value::Int(piece)), ("destination", Value::Int(destination))]);
    done(&host, "target.next.set", &pair);
    let told = || {
        let (Value::Object(mut plan), roles) =
            (host.reading("solve.plan").unwrap(), host.reading("solve.roles").unwrap())
        else {
            panic!("the plan is an object")
        };
        // A copy counts its own time.
        let own = ["plan", "seconds_elsewhere"].map(|name| plan.remove(name));
        let Some(Value::Array(tiles)) = plan.get_mut("tiles") else { panic!("the tiles are a list") };
        let hours: Vec<Value> = tiles.iter_mut().map(without_seconds).collect();
        let next = ["piece", "destination", "orbit", "at"].map(|name| at(&roles, &format!("next/{name}")).clone());
        (Value::Object(plan), next, at(&roles, "orbit").clone(), (own, hours))
    };
    let before = told();
    let args =
        json::object([("session", host::text(&folder.0.join("practice")).unwrap()), ("confirm", Value::Bool(true))]);
    let copy = host.lifecycle("session.practice", args).unwrap();
    let there = told();
    assert_eq!((&there.0, &there.1, &there.2), (&before.0, &before.1, &before.2));
    plan(&host, r#"[{"set":"order","to":[1]},{"set":"note","orbit":4,"to":null}]"#);
    let bookmark = json::object([
        ("record", text("solving/next")),
        ("version", at(&host.reading("solve.roles").unwrap(), "next/version").clone()),
    ]);
    done(&host, "target.next.clear", &json::object([("bookmark", bookmark)]));
    let Value::Object(mut back) = at(&copy, "practice").clone() else { panic!("a practice copy names its solve") };
    back.insert("confirm".to_owned(), Value::Bool(true));
    host.lifecycle("session.practice", Value::Object(back)).unwrap();
    assert_eq!(told(), before, "the solve has nothing of the copy");
    host.close().unwrap();
}
