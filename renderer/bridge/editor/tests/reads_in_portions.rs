//! What is too much for one answer is read in portions, for observation only (owner, 31 December 2026, Q11.3), headless and
//! through the C interfaces: the portions of a run hold every entry once and are of one revision, and a tool that reads
//! so prepares nothing. Every frame is a fake core's and every key synthetic, so none of this is Windows, input or GPU
//! evidence.

#[path = "../../host/tests/clock/mod.rs"]
mod clock;
mod driver;

use c600_kernel::json::{self, Value};
use c600_shell_editor::*;
use c600_shell_host::turns::Puzzle;
use c600_shell_host::*;
use driver::*;

/// `all` goes through every portion of the labels: how many there are, how many begin with the label of their own place,
/// and how many slots they have. On the solved puzzle each slot holds the label of its own place.
const LABELS: &str = r#"edition "6cs-1";
module mine requires [];

fn next(met: record { from: Int, home: Nat, portions: Nat, slots: Nat }) -> record { from: Int, home: Nat, portions: Nat, slots: Nat } effects [snapshot] {
    let portion = read_snapshot<record { entries: List<Nat>, next: Int }>("labels", record { from = met.from, limit = 4096 });
    let own = match exact_eq(index(portion.entries, 0), met.slots) {
        true => 1;
        _ => 0;
    };
    return record { from = portion.next, home = exact_add(met.home, own), portions = exact_add(met.portions, 1), slots = exact_add(met.slots, length(portion.entries)) };
}

export command all() -> record { from: Int, home: Nat, portions: Nat, slots: Nat } effects [snapshot] {
    return repeat(80, record { from = 0, home = 0, portions = 0, slots = 0 }, fn(met: record { from: Int, home: Nat, portions: Nat, slots: Nat }) -> record { from: Int, home: Nat, portions: Nat, slots: Nat } {
        return match exact_less(met.from, 0) {
            true => met;
            _ => next(met);
        };
    });
}
"#;
const ALL: &str = "tool.mine.all";
/// Reads a portion and proposes a word.
const PROPOSES: &str = r#"edition "6cs-1";
module mine requires [];

export command all() -> Text effects [preview, snapshot] {
    let portion = read_snapshot<record { entries: List<Nat>, next: Int }>("labels", record { from = 0, limit = 8 });
    let worked_out = match index(portion.entries, 0) {
        0 => word[1, 3];
        _ => word[3, 1];
    };
    return receipt_id(propose(worked_out, target("operation.preview")));
}
"#;

/// Checks `source` for the open solve as a text that the solver typed.
fn check(host: &Host, editor: &Editor, source: &str) -> Result<Value, String> {
    let digest = field(&editor.set_text(source), "digest").to_owned();
    host.came(&digest, "typed", "");
    let context = json::object([("identity", host.answer().get("identity").expect("the identity").clone())]).canonical();
    // SAFETY: a live handle and readable bytes.
    assert_eq!(unsafe { m6e_set_modules(editor.0, context.as_ptr(), context.len()) }, M6E_OK, "{}", editor.error());
    match editor.check() {
        (M6E_OK, answer) => Ok(parse(&answer)),
        (_, why) => Err(why),
    }
}

#[test]
fn every_slot_is_read_once_in_portions_and_of_one_revision() {
    let (host, editor) = (Host::open("portions"), Editor::new());
    let checked = check(&host, &editor, LABELS).unwrap_or_else(|why| panic!("{why}"));
    let (candidate, reference) = (unhex(field(&checked, "candidate")), unhex(field(&checked, "reference")));
    let answer = editor.ok(editor.activate("mine", None, candidate, reference), "activate");
    assert_eq!(host.set_program(answer.get("program").expect("the active program")), M6H_OK, "{}", host.error());
    host.ok(host.register("mine", "all", "all", ""), "register");
    let (receipt, _) = host.invoke(ALL);
    assert_eq!(status(&receipt), "running", "{}", receipt.canonical());
    let (run, result) = host.ran();
    assert_eq!(field(&run, "status"), "completed", "{}", run.canonical());
    // 63 whole portions of 4,096 and the rest: 259,800 slots.
    let met = r#"{"from":{"int":"-1"},"home":{"int":"64"},"portions":{"int":"64"},"slots":{"int":"259800"}}"#;
    assert_eq!(field(&result, "output").trim_end(), met);

    // A turn while the run goes on: it is of no revision any more, so nothing of it stays.
    let (receipt, job) = host.invoke(ALL);
    assert_eq!(status(&receipt), "running", "{}", receipt.canonical());
    clock::wait_until("the run begins", || {
        host.present();
        let run = host.programs().0;
        if run.get("job").and_then(Value::as_i64) == Some(job as i64) { Ok(()) } else { Err(run.canonical()) }
    });
    assert_eq!(host.press("KeyJ").press, M6H_PRESS_COMMITTED);
    let (run, result) = host.ran();
    assert_eq!(field(&run, "status"), "void", "{}", run.canonical());
    assert_ne!(result.get("state").and_then(Value::as_str), Some("value"), "{}", result.canonical());
}

#[test]
fn a_tool_that_reads_in_portions_prepares_nothing() {
    for (name, puzzle) in [("portions-full", Puzzle::JumbleOff), ("portions-jumbling", Puzzle::JumbleOn)] {
        let host = Host::open_puzzle(name, puzzle);
        let why = check(&host, &Editor::new(), PROPOSES).unwrap_err();
        assert_eq!(field(&parse(&why), "code"), "LG3:capability.not_granted", "{name}: {why}");
        assert!(puzzle != Puzzle::JumbleOff || why.contains("name the pieces or slots that it needs"), "{why}");
    }
}

/// `first` returns what it read in a portion and `keeps` writes it down; `given` and `uses` would prepare a word from it.
const HANDS_ON: &str = r#"edition "6cs-1";
module mine requires [];

fn read() -> Nat effects [snapshot] {
    return exact_add(7, index(read_snapshot<record { entries: List<Nat>, next: Int }>("labels", record { from = 0, limit = 1 }).entries, 0));
}

fn offer(n: Nat) -> Text effects [preview] {
    let worked_out = match n {
        0 => word[1, 3];
        _ => word[3, 1];
    };
    return receipt_id(propose(worked_out, target("operation.preview")));
}

export command first() -> Nat effects [snapshot] {
    return read();
}

export command keeps() -> Unit effects [snapshot, workspace] {
    return write_workspace<Nat>("kept", read());
}

export command given(n: Nat) -> Text effects [preview] {
    return offer(n);
}

export command uses() -> Text effects [preview, snapshot] {
    return offer(read_snapshot<Nat>("kept"));
}
"#;

/// A value that a run read in portions reaches no other run with its record (OV-10): a parameter gets what the solver's
/// control shows and nothing else, and what one run writes down is not there for the next one.
#[test]
fn a_value_of_one_run_reaches_no_other_run() {
    let (host, editor) = (Host::open("portions-handed-on"), Editor::new());
    let checked = check(&host, &editor, HANDS_ON).unwrap_or_else(|why| panic!("{why}"));
    let (candidate, reference) = (unhex(field(&checked, "candidate")), unhex(field(&checked, "reference")));
    let answer = editor.ok(editor.activate("mine", None, candidate, reference), "activate");
    assert_eq!(host.set_program(answer.get("program").expect("the active program")), M6H_OK, "{}", host.error());
    let run = |entry: &str| {
        host.ok(host.register("mine", entry, entry, ""), entry);
        let (receipt, _) = host.invoke(&format!("tool.mine.{entry}"));
        assert_eq!(status(&receipt), "running", "{entry}: {}", receipt.canonical());
        host.ran()
    };
    let (ran, result) = run("first");
    assert_eq!((field(&ran, "status"), field(&result, "output").trim_end()), ("completed", r#"{"int":"7"}"#));
    let (kept, _) = run("keeps");
    let (ran, result) = run("uses");
    let told = format!("{}\n{}\n{}", kept.canonical(), ran.canonical(), result.canonical());
    assert_eq!((field(&ran, "status"), field(&ran, "code")), ("failed", "LG3:capability.not_granted"), "{told}");
    assert_ne!(result.get("state").and_then(Value::as_str), Some("preview"), "{told}");
    // The control shows 0 until the solver sets it, and that is what the run gets.
    let (ran, result) = run("given");
    let told = format!("{}\n{}", ran.canonical(), result.canonical());
    assert_eq!((field(&ran, "status"), field(&result, "state")), ("completed", "preview"), "{told}");
    assert_eq!(ran.get("given").map(Value::canonical).as_deref(), Some(r#"[["n",0]]"#), "{told}");
    assert_eq!(result.get("word").map(Value::canonical).as_deref(), Some("[1,3]"), "{told}");
}
