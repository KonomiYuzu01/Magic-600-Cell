//! K2 P4-05: what the host answers about a preview, for the window's own tests. The window (HostPreview.cs, HostWord) reads
//! `m6h_preview_state`, `m6h_preview_result` and the receipts. Its tests run without a host, so this one plays every case on
//! the real host and keeps the answers in `tools/looklab/tests/host_preview_answers.json`, which K2P4PreviewTests.cs reads.
//! Nobody writes that file by hand. After a change of an answer this command writes it anew:
//!
//! `C600_WRITE_ANSWERS=1 cargo test --manifest-path renderer/bridge/Cargo.toml -p c600-shell-editor --test preview_answers`
//!
//! The frames are a fake core's; none of this is Windows, input or GPU evidence.

mod driver;

use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use c600_command::{Origin, Scramble, TableWay};
use c600_kernel::json::{self, Value};
use c600_kernel::request::{menu_request, Binding, MenuPin, Operation};
use c600_shell_host::own_views::m6h_own_view_hold;
use c600_shell_host::preview::{m6h_preview_build, m6h_preview_moved, m6h_preview_result, m6h_preview_scrub};
use c600_shell_host::programs::m6h_program_result;
use c600_shell_host::turns::Puzzle;
use c600_shell_host::*;
use driver::*;

const FILE: &str = "../../../tools/looklab/tests/host_preview_answers.json";
const PROGRAM: &str = "edition \"6cs-1\";\nmodule flow requires [];\n\n\
                       export command shown() -> Word effects [] {\n    return word[+1, -2, +3];\n}\n";
/// The solver's own tool that works its word out from the state (owner, 31 December 2026, Q9.5).
const READER: &str = "edition \"6cs-1\";\nmodule reader requires [];\n\n\
                      export command shown() -> Word effects [snapshot] {\n    \
                      let rows = read_snapshot<List<record { home: List<Nat>, orbit: Int, piece: Nat, position: Int, \
                      slots: List<Nat> }>>(\"positions\", list<Nat>(364));\n    \
                      return match length(rows) {\n        0 => word[+1];\n        _ => word[+1, -2, +3];\n    };\n}\n";
/// A word that a control has an input for.
const ASKS: &str = "edition \"6cs-1\";\nmodule asks requires [];\n\n\
                    export command shown(n: Nat) -> Word effects [] {\n    return word[+1, -2, +3];\n}\n";
const PIECES: usize = 177_120;

/// The answers so far, by the name of their case.
struct Kept(Vec<(String, Value)>);

fn object<const N: usize>(fields: [(&str, Value); N]) -> Value {
    json::object(fields)
}

fn draft(kind: &str, value: Value) -> String {
    object([("draft", object([(kind, value)]))]).canonical()
}

/// A word of the solver's own turns.
fn recipe(moves: &[i64]) -> String {
    draft("recipe", Value::Array(vec![object([("kind", Value::String("word".to_owned())), ("moves", word(moves))])]))
}

fn named(id: u64) -> String {
    object([("preview", Value::Int(id as i64))]).canonical()
}

/// What preview `id` is and does, as the window reads it.
fn result(host: &Host, id: u64) -> Value {
    // SAFETY: a live handle.
    host.ok(unsafe { m6h_preview_result(host.host, id) }, "result");
    let answer = host.answer();
    assert_ne!(answer, Value::Null, "the window can read every preview that is pending");
    answer
}

/// `value` with what belongs to one run in one form: the session and its epoch, and what is left of the settle interval,
/// which the clock decides. The file says that none is left; a window test that needs some sets it.
fn steady(value: Value) -> Value {
    match value {
        Value::Object(fields) => {
            let one = |(key, value): (String, Value)| {
                let value = match (key.as_str(), value) {
                    ("epoch", Value::Int(_)) => Value::Int(1),
                    ("session", Value::String(_)) => Value::String("one session".to_owned()),
                    ("remaining_ms", Value::Int(left)) => {
                        assert!(left >= 0, "{left}");
                        Value::Int(0)
                    }
                    (_, value) => steady(value),
                };
                (key, value)
            };
            Value::Object(fields.into_iter().map(one).collect())
        }
        Value::Array(items) => Value::Array(items.into_iter().map(steady).collect()),
        other => other,
    }
}

/// [`steady`] for a receipt, whose command, request and result are named after the session too.
fn steady_receipt(receipt: Value) -> Value {
    let Value::Object(mut fields) = steady(receipt) else { panic!("a receipt is an object") };
    for key in ["command", "request"] {
        if let Some(Value::String(name)) = fields.get_mut(key) {
            *name = format!("one {key}");
        }
    }
    if let Some(Value::Object(result)) = fields.get_mut("result") {
        result.insert("digest".to_owned(), Value::String("one digest".to_owned()));
    }
    Value::Object(fields)
}

impl Kept {
    /// Keeps the host's answers in the case `name`: the state, and the result of the preview that is pending.
    fn case(&mut self, host: &Host, name: &str) {
        let state = host.preview();
        let id = state.get("preview").and_then(Value::as_i64);
        let mut fields = vec![("state", state.clone())];
        if let Some(id) = id {
            let mut moved = vec![0u8; PIECES];
            // SAFETY: a live handle and a buffer of its count.
            let code = unsafe { m6h_preview_moved(host.host, id as u64, moved.as_mut_ptr(), PIECES as u32) };
            host.ok(code, "the picture of the pending preview");
            fields.push(("result", result(host, id as u64)));
        }
        let case = Value::Object(fields.into_iter().map(|(key, value)| (key.to_owned(), steady(value))).collect());
        self.0.push((name.to_owned(), case));
    }

    /// [`Kept::case`] with the receipt of the command that led to it.
    fn told(&mut self, host: &Host, name: &str) {
        let receipt = steady_receipt(host.receipt());
        self.case(host, name);
        self.also("receipt", receipt);
    }

    /// Adds a field to the newest case.
    fn also(&mut self, field: &str, value: Value) {
        let Some((_, Value::Object(fields))) = self.0.last_mut() else { panic!("a case is an object") };
        fields.insert(field.to_owned(), value);
    }
}

/// Previews `draft` and waits for its worker; the preview's number.
fn preview(host: &Host, draft: &str) -> u64 {
    let (receipt, id) = host.invoke_with("operation.preview", draft);
    host.computed();
    assert_eq!(host.preview().get("preview"), Some(&Value::Int(id as i64)), "{}", receipt.canonical());
    id
}

/// Asks for a commit of preview `id` that no frame showed; the session's words for its refusal. Such a call has no receipt.
fn refused_commit(host: &Host, id: u64) -> String {
    let (row, args, mut job) = ("operation.execute", named(id), u64::MAX);
    let head = host.digest();
    // SAFETY: a live handle, readable bytes and a writable ID.
    let code = unsafe { m6h_invoke(host.host, row.as_ptr(), row.len(), args.as_ptr(), args.len(), &mut job) };
    let words = host.error();
    // The session judged it: a call that it could not read has another code and none of its words.
    assert_eq!(code, M6H_E_HOST, "{words}");
    assert!(words.contains("stale.no_fresh_preview"), "{words}");
    assert_eq!(host.digest(), head, "a refused commit changes nothing");
    words
}

fn scrub(host: &Host, id: u64, step: u32) {
    // SAFETY: a live handle.
    host.ok(unsafe { m6h_preview_scrub(host.host, id, step, 0.0) }, "scrub");
    host.present();
}

/// Shows the pending preview for longer than the settle interval.
fn settled(host: &Host) {
    host.present();
    std::thread::sleep(Duration::from_millis(300));
}

/// A letter of the pinned menu, as `jumble.word.commit` takes it.
fn menu_letter(cap: u32, item: u64) -> Value {
    let pin = MenuPin {
        set: "fddc8532b9184bd1b413c1032b5a7a305dd9fd1f10385d87ba6ec4fd06eb958c".to_owned(),
        order: "5a0429d2946fbf58b495d8f300e24a3fa164b1d9518ce4a5c3f4ef0a40625c3c".to_owned(),
    };
    let request = menu_request(&pin.set, &pin.order, item);
    let binding = Binding { request, cap, operation: Operation::MenuDirect, menu: Some(pin) };
    let Value::Object(mut fields) = binding.to_json() else { panic!("a binding is an object") };
    let cap = fields.remove("cap").unwrap();
    object([("cap", cap), ("letter", Value::Object(fields))])
}

/// Every source that the host can name for a word, by itself and of the first letters of a longer word.
fn origins() -> Value {
    let own = |name: &str| Some(name.to_owned());
    let way = TableWay {
        named: "target".to_owned(),
        orbit: 33,
        position: 7_914,
        node: 100,
        entry: "e".repeat(64),
        table: "a".repeat(64),
    };
    let around = |from: Option<Option<Origin>>| {
        let from = from.map(|from| from.map(Box::new));
        Origin::Way { ways: vec![way.clone()], from }
    };
    let all = [
        Origin::Turn,
        Origin::Typed,
        Origin::Macro { record: "macro:swap".to_owned(), version: 2 },
        Origin::Script { document: own("document:flow"), source: None },
        Origin::Repair,
        Origin::Import,
        Origin::Scramble(Scramble { generator: "c600-scramble-1".to_owned(), length: 1_000, seed: 7 }),
        Origin::Workspace,
        around(None),
        around(Some(None)),
        around(Some(Some(Origin::Macro { record: "macro/swap".to_owned(), version: 2 }))),
    ];
    // A new kind does not compile here before it is in the list.
    let listed = |origin: &Origin| match origin {
        Origin::Turn | Origin::Typed | Origin::Macro { .. } | Origin::Script { .. } => true,
        Origin::Repair | Origin::Import | Origin::Scramble(_) | Origin::Workspace | Origin::Way { .. } => true,
        Origin::Part { .. } => false,
    };
    assert!(all.iter().all(listed));
    let parts = all.clone().map(|origin| origin.part(3, 7));
    Value::Array(all.iter().chain(&parts).map(Origin::to_json).collect())
}

#[test]
fn the_windows_tests_have_the_hosts_own_answers() {
    let mut kept = Kept(Vec::new());
    let host = Host::open("answers");
    kept.case(&host, "nothing");

    // A typed word: built, shown, settled, scrubbed back and refused there.
    let typed = preview(&host, &recipe(&[1, -2, 3, 4]));
    kept.told(&host, "typed, not shown");
    host.present();
    kept.case(&host, "typed, just shown");
    std::thread::sleep(Duration::from_millis(300));
    kept.case(&host, "typed");
    scrub(&host, typed, 2);
    kept.case(&host, "scrubbed");
    let refused = refused_commit(&host, typed);
    kept.case(&host, "refused commit");
    kept.also("error", Value::String(refused));
    scrub(&host, typed, 4);
    settled(&host);

    // A long word that its worker computes beside it; the worker waits for as long as the gate is held.
    let gate = Arc::new(Mutex::new(()));
    let held = gate.lock().unwrap();
    let waits = Arc::clone(&gate);
    // SAFETY: a live handle between two calls.
    unsafe { &mut *host.host }.watch_previews(Arc::new(move |_| drop(waits.lock())));
    let long: Vec<i64> = (0..24).map(|n| n % 7 + 1).collect();
    let (_, work) = host.invoke_with("operation.preview", &recipe(&long));
    kept.case(&host, "at work");
    host.invoke_with("operation.preview.cancel", &named(work));
    kept.told(&host, "work ended");
    drop(held);

    // The first letters of the shown word, as a preview of their own.
    let cut = object([("first", Value::Int(2)), ("preview", Value::Int(typed as i64))]);
    let part = preview(&host, &draft("part", cut));
    kept.told(&host, "cut");
    settled(&host);

    // Another protection: the preview is out of date, and the solver's cancel drops it.
    host.invoke_with("protection.orbit.set", r#"{"confirm":true,"orbits":[3]}"#);
    kept.case(&host, "stale");
    host.invoke_with("operation.preview.cancel", &named(part));
    kept.told(&host, "dropped");
    let against = preview(&host, &recipe(&[1, -2, 3, 4]));
    kept.case(&host, "against the protection");
    host.invoke_with("operation.preview.cancel", &named(against));
    host.invoke_with("protection.orbit.set", r#"{"confirm":true,"orbits":[]}"#);

    let commits = preview(&host, &recipe(&[5, 6]));
    settled(&host);
    host.invoke_with("operation.execute", &named(commits));
    kept.told(&host, "committed");
    host.present();

    // The word of a program that the solver ran. Its preview is made inside the command of the run.
    let editor = Editor::new();
    let (document, program) = editor.program(PROGRAM);
    host.text(&document);
    assert_eq!(host.set_program(&program), M6H_OK, "{}", host.error());
    assert_eq!(host.register("flow", "shown", "Show the flow word", ""), M6H_OK, "{}", host.error());
    host.invoke("tool.flow.shown");
    let (_, ran) = host.ran();
    assert_eq!(field(&ran, "state"), "preview", "{ran:?}");
    assert_eq!(host.preview().get("preview"), ran.get("preview"));
    kept.case(&host, "program");
    let made = ran.get("preview").and_then(Value::as_i64).expect("the preview's number") as u64;
    refused_commit(&host, made);
    settled(&host);
    kept.case(&host, "program, shown");
    host.invoke_with("operation.execute", &named(made));
    kept.told(&host, "program, committed");
    // The word stays when its script gets another text, and says so.
    host.present();
    let (made, _) = host.invoke_with("file.document.new", r#"{"kind":"script"}"#);
    let script = field(made.get("document").expect("the document"), "document").to_owned();
    host.edit_script(&script, PROGRAM);
    host.came(&document, "opened", &Value::Array(vec![Value::String(script.clone())]).canonical());
    assert_eq!(host.set_program(&program), M6H_OK, "{}", host.error());
    host.invoke("tool.flow.shown");
    assert_eq!(field(&host.ran().1, "state"), "preview");
    host.edit_script(&script, "// another text\n");
    kept.case(&host, "program, older text");
    // The word of a program that read the state says so.
    let (document, program) = editor.program(READER);
    host.text(&document);
    assert_eq!(host.set_program(&program), M6H_OK, "{}", host.error());
    assert_eq!(host.register("reader", "shown", "Show the word of the state", ""), M6H_OK, "{}", host.error());
    host.invoke("tool.reader.shown");
    assert_eq!(field(&host.ran().1, "state"), "preview");
    kept.case(&host, "program that read the state");
    // So does the word of another input than its control shows by now. The panel reads that beside the run and its result.
    let open = host.preview().get("preview").and_then(Value::as_i64).expect("the preview's number") as u64;
    host.invoke_with("operation.preview.cancel", &named(open));
    let (document, program) = editor.program(ASKS);
    host.text(&document);
    assert_eq!(host.set_program(&program), M6H_OK, "{}", host.error());
    assert_eq!(host.register("asks", "shown", "Show the word", ""), M6H_OK, "{}", host.error());
    let holds = |values: &str| {
        let row = "tool.asks.shown";
        // SAFETY: a live handle and readable bytes.
        let code = unsafe {
            m6h_own_view_hold(host.host, row.as_ptr(), row.len(), values.as_ptr(), values.len(), 0)
        };
        host.ok(code, "the control");
    };
    holds("[3]");
    host.invoke("tool.asks.shown");
    assert_eq!(field(&host.ran().1, "state"), "preview");
    let panel = |kept: &mut Kept| {
        // SAFETY: a live handle.
        host.ok(unsafe { m6h_program_result(host.host) }, "program result");
        let Value::Object(mut answer) = host.answer() else { panic!("an answer is an object") };
        answer.insert("session".to_owned(), Value::Int(1));
        kept.also("program", Value::Object(answer));
    };
    kept.case(&host, "program with an input");
    panel(&mut kept);
    holds("[4]");
    kept.case(&host, "program, other input");
    panel(&mut kept);

    // A word of the menu, which has a commit call of its own.
    let jumble = Host::open_puzzle("answers-jumble", Puzzle::JumbleOn);
    preview(&jumble, &draft("letters", Value::Array(vec![menu_letter(0, 1), menu_letter(3, 2)])));
    kept.case(&jumble, "menu word");

    // The same word as a repair, which the window has built by a call of its own and reads from that call's answer.
    let letters = [[0u32, 1], [3, 2]];
    // SAFETY: a live handle and readable letters of the count that is given.
    let code = unsafe { m6h_preview_build(jumble.host, letters.as_ptr(), letters.len() as u32) };
    jumble.ok(code, "the repair");
    let built = jumble.answer();
    kept.case(&jumble, "repair");
    kept.also("built", steady(built));

    kept.0.push(("origins".to_owned(), origins()));
    let lines: Vec<String> = kept
        .0
        .iter()
        .map(|(name, case)| format!("  {}: {}", Value::String(name.clone()).canonical(), case.canonical()))
        .collect();
    let now = format!("{{\n{}\n}}\n", lines.join(",\n"));
    let file = Path::new(env!("CARGO_MANIFEST_DIR")).join(FILE);
    if std::env::var_os("C600_WRITE_ANSWERS").is_some() {
        std::fs::write(&file, now).expect("the answers are written");
        return;
    }
    let was = std::fs::read_to_string(&file).unwrap_or_default().replace('\r', "");
    for (was, now) in was.lines().zip(now.lines()) {
        assert_eq!(was, now, "the host answers otherwise than the file: write it anew (the command stands above) and run the window's tests");
    }
    assert_eq!(was.lines().count(), now.lines().count(), "the file has other cases: write it anew");
}
