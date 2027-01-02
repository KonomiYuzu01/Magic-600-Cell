//! One command of the solver's own tool on 600-cell-Full reads the state, works out a word and prepares its preview (owner,
//! 31 December 2026, Q9.5), headless and through the C interfaces: the preview says that it read the state, it is of the
//! revision that was read, and only the solver's key commits it. Every frame is a fake core's and every key synthetic, so
//! none of this is Windows, input or GPU evidence.

#[path = "../../host/tests/clock/mod.rs"]
mod clock;
mod driver;

use c600_digest::sha256_hex;
use c600_kernel::json::{self, Value};
use c600_shell_editor::*;
use c600_shell_host::preview::m6h_preview_result;
use c600_shell_host::turns::Puzzle;
use c600_shell_host::*;
use driver::*;

/// `prepared` proposes the word that it worked out from the state, and `returned` returns it.
const BOTH: &str = r#"edition "6cs-1";
module mine requires [];

fn worked_out() -> Word effects [snapshot] {
    let rows = read_snapshot<List<record { home: List<Nat>, orbit: Int, piece: Nat, position: Int, slots: List<Nat> }>>("positions", list<Nat>(364));
    return match index(rows, 0).position {
        364 => word[1, 3];
        _ => word[3, 1];
    };
}

export command prepared() -> Text effects [preview, snapshot] {
    return receipt_id(propose(worked_out(), target("operation.preview")));
}

export command returned() -> Word effects [snapshot] {
    return worked_out();
}
"#;
const PREPARED: &str = "tool.mine.prepared";
const RETURNED: &str = "tool.mine.returned";
/// The same without a read.
const BLIND: &str = "edition \"6cs-1\";\nmodule mine requires [];\n\n\
    export command prepared() -> Text effects [preview] {\n    \
    return receipt_id(propose(word[1, 3], target(\"operation.preview\")));\n}\n";

/// Shows `source` as a text that came by `route` and checks it for the open solve, as the panel does.
fn check(host: &Host, editor: &Editor, source: &str, route: &str, lineage: &str) -> Result<Value, String> {
    let digest = field(&editor.set_text(source), "digest").to_owned();
    host.came(&digest, route, lineage);
    let told = host.answer();
    let line = told.get("lineage").expect("a lineage").canonical();
    assert_eq!(editor.set_fork(field(&told, "author"), &line), M6E_OK, "{}", editor.error());
    let context = json::object([("identity", told.get("identity").expect("the identity").clone())]).canonical();
    // SAFETY: a live handle and readable bytes.
    assert_eq!(unsafe { m6e_set_modules(editor.0, context.as_ptr(), context.len()) }, M6E_OK, "{}", editor.error());
    match editor.check() {
        (M6E_OK, answer) => Ok(parse(&answer)),
        (_, why) => Err(why),
    }
}

/// Activates what `check` gave and gives it to the host with its rows.
fn give(host: &Host, editor: &Editor, checked: &Value) {
    let expected = checked.get("active").and_then(Value::as_str).map(unhex);
    let (candidate, reference) = (unhex(field(checked, "candidate")), unhex(field(checked, "reference")));
    let answer = editor.ok(editor.activate(field(checked, "module"), expected, candidate, reference), "activate");
    let program = answer.get("program").expect("the active program");
    assert_eq!(host.set_program(program), M6H_OK, "{}", host.error());
    for entry in program.get("entries").and_then(Value::as_array).expect("the entries") {
        let entry = entry.as_str().unwrap();
        let _ = host.register(field(program, "module"), entry, entry, "");
    }
}

fn install(name: &str, source: &str) -> (Host, Editor) {
    let (host, editor) = (Host::open(name), Editor::new());
    let checked = check(&host, &editor, source, "typed", "").unwrap_or_else(|why| panic!("{why}"));
    give(&host, &editor, &checked);
    (host, editor)
}

fn run(host: &Host, row: &str) -> (Value, Value) {
    let (receipt, _) = host.invoke(row);
    assert_eq!(status(&receipt), "running", "{}", receipt.canonical());
    host.ran()
}

/// What the preview of the last result says about its word, as the window reads it: where it came from and who made it.
fn told(host: &Host) -> (String, Value) {
    let result = host.programs().1;
    let id = result.get("preview").and_then(Value::as_i64).expect("a preview") as u64;
    // SAFETY: a live handle.
    host.ok(unsafe { m6h_preview_result(host.host, id) }, "result");
    let effect = host.answer().get("effect").expect("an effect").clone();
    let kind = field(effect.get("origin").expect("an origin"), "kind").to_owned();
    (kind, effect.get("source").expect("a source").clone())
}

#[test]
fn one_command_reads_prepares_and_the_solver_commits() {
    let (host, _editor) = install("both", BOTH);
    for row in [PREPARED, RETURNED] {
        let head = host.digest();
        let (run, result) = run(&host, row);
        assert_eq!(field(&run, "status"), "completed", "{row}: {}", run.canonical());
        assert_eq!(field(&result, "state"), "preview", "{row}: {}", result.canonical());
        let label = result.get("label").expect("a label");
        assert_eq!((field(label, "author"), label.get("read_state")), ("own", Some(&Value::Bool(true))), "{row}");
        let (kind, source) = told(&host);
        assert_eq!((&*kind, source.get("read_state")), ("script", Some(&Value::Bool(true))), "{row}");
        // Nothing but the solver's key commits it.
        host.present();
        assert_eq!(host.digest(), head, "{row}: a run commits nothing");
        assert_eq!(host.commit(), M6H_PRESS_OTHER, "{row}: the commit changed the head");
        assert_ne!(host.digest(), head, "{row}");
    }
}

#[test]
fn a_preview_that_read_nothing_says_nothing_of_it() {
    let (host, _editor) = install("blind", BLIND);
    assert_eq!(field(&run(&host, PREPARED).1, "state"), "preview");
    let (kind, source) = told(&host);
    assert_eq!((&*kind, source.get("read_state")), ("script", None), "{}", source.canonical());
}

/// The preview is of the revision that was read: a turn while the run goes on leaves none, and a turn after it leaves
/// none that the key would commit.
#[test]
fn never_a_preview_of_a_state_that_has_changed() {
    let (host, _editor) = install("changed", BOTH);
    for row in [PREPARED, RETURNED] {
        let (receipt, job) = host.invoke(row);
        assert_eq!(status(&receipt), "running", "{}", receipt.canonical());
        // The run that the last turn stopped ends before this one begins.
        clock::wait_until("the run begins", || {
            host.present();
            let run = host.programs().0;
            if run.get("job").and_then(Value::as_i64) == Some(job as i64) { Ok(()) } else { Err(run.canonical()) }
        });
        assert_eq!(host.press("KeyJ").press, M6H_PRESS_COMMITTED);
        let (run, _) = host.ran();
        assert_eq!(field(&run, "status"), "void", "{row}: {}", run.canonical());
        let head = host.digest();
        assert_eq!((host.commit(), host.digest()), (M6H_PRESS_NONE, head), "{row}: no preview");
    }
    assert_eq!(field(&run(&host, PREPARED).1, "state"), "preview");
    assert_eq!(host.press("KeyJ").press, M6H_PRESS_COMMITTED);
    assert_eq!(field(&host.programs().1, "state"), "void");
    let head = host.digest();
    assert_eq!((host.commit(), host.digest()), (M6H_PRESS_NONE, head), "the old preview is gone");
}

/// Nobody else's tool does it, and no tool on the jumbled puzzle: the check says so, and a word that such a tool read
/// its way to and returns is no preview.
#[test]
fn never_another_authors_tool_or_the_jumbled_puzzle() {
    let refused = |host: &Host, route: &str, lineage: &str, what: &str| {
        let why = check(host, &Editor::new(), BOTH, route, lineage).unwrap_err();
        assert_eq!(field(&parse(&why), "code"), "LG3:capability.not_granted", "{what}: {why}");
        host.came(&sha256_hex(b""), "typed", "");
        why
    };
    let host = Host::open("others");
    assert!(refused(&host, "imported", "", "imported").contains("prepares no preview"));
    assert!(refused(&host, "elsewhere", "", "unknown").contains("never approved"));
    let host = Host::open("a-fork");
    let why = refused(&host, "forked", "[\"words\"]", "a fork");
    assert!(why.contains("one tool that reads, and another that prepares the preview"), "{why}");
    let host = Host::open_puzzle("jumbled", Puzzle::JumbleOn);
    let why = refused(&host, "typed", "", "on the jumbled puzzle");
    assert!(why.contains("one tool that reads, and another that prepares the preview"), "{why}");

    // A fork that returns the word: its run completes, and the word stays a value with the reason.
    let returned = BOTH.replace("effects [preview, snapshot]", "effects [snapshot]").replace(
        "receipt_id(propose(worked_out(), target(\"operation.preview\")))",
        "\"\"",
    );
    let (host, editor) = (Host::open("a-fork-returns"), Editor::new());
    let checked = check(&host, &editor, &returned, "forked", "[\"words\"]").unwrap_or_else(|why| panic!("{why}"));
    give(&host, &editor, &checked);
    let head = host.digest();
    let (run, result) = run(&host, RETURNED);
    assert_eq!(field(&run, "status"), "completed", "{}", run.canonical());
    assert_eq!(field(&result, "state"), "value", "{}", result.canonical());
    assert!(field(&result, "detail").contains("a tool that you write yourself may do both"), "{}", result.canonical());
    assert_eq!((host.commit(), host.digest()), (M6H_PRESS_NONE, head));
}

/// The check says which entries only read: a notebook runs the cell of such a one again by itself, and no other.
#[test]
fn the_check_says_which_entries_only_read() {
    let counted = "\nexport command counted() -> Int effects [snapshot] {\n    \
        let rows = read_snapshot<List<record { home: List<Nat>, orbit: Int, piece: Nat, position: Int, slots: List<Nat> }>>(\"positions\", list<Nat>(364));\n    \
        return index(rows, 0).position;\n}\n";
    let (host, editor) = (Host::open("only-reads"), Editor::new());
    let checked = check(&host, &editor, &format!("{BOTH}{counted}"), "typed", "").unwrap_or_else(|why| panic!("{why}"));
    let names = |of: &str| -> Vec<String> {
        let names = checked.get(of).and_then(Value::as_array).expect("names");
        names.iter().map(|name| name.as_str().unwrap().to_owned()).collect()
    };
    assert_eq!(names("entries").len(), 3);
    assert_eq!(names("reads"), ["counted"]);
}
