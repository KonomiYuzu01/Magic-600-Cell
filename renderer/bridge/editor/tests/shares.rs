//! A script's run that reaches a limit stands there, and each press of the solver gives it one more share (owner, 31 December
//! 2026, Q9.7; KN7.7, KN7.10; OV-11), headless and through the C interfaces with the real child. Every frame is a fake
//! core's, every key synthetic and the time limit set short, so none of this is Windows, input or performance evidence.

#[path = "../../host/tests/clock/mod.rs"]
mod clock;
mod driver;

use std::path::Path;
use std::time::{Duration, Instant};

use c600_kernel::json::{self, Value};
use c600_shell_host::own_views::{m6h_own_view_read, m6h_own_view_status};
use c600_shell_host::programs::m6h_run_share;
use c600_shell_host::turns::Puzzle;
use c600_shell_host::*;
use driver::*;

/// Each command counts for a while first, and that takes more than one share of steps. `TURNS` stands for how far.
const TOOL: &str = r#"edition "6cs-1";
module mine requires [];

fn counted() -> Nat effects [] {
    return repeat(TURNS, 0, fn(s: Nat) -> Nat { return exact_add(s, 1); });
}

export command number() -> Nat effects [] {
    return counted();
}

export command ready() -> Nat effects [] {
    return 1;
}

export command wording() -> Word effects [] {
    return match counted() {
        TURNS => word[1, 3];
        _ => word[3, 1];
    };
}

export command drawing() -> Unit effects [view] {
    return publish_view(record { cuts = list<Nat>(), edges = list<List<Nat>>(), ink = list<Text>(), kind = "none", label = "", layout = "table", link = "", radii = list<Nat>(), rows = list<record { turns: Nat }>(record { turns = counted() }), size = "", status = "", v = 1, value = "", x = "", y = "" });
}

export command late() -> Nat effects [snapshot] {
    let done = counted();
    return length(read_snapshot<record { entries: List<record { event: Text, exit: Text, kind: Text, letters: Nat, solved: Bool }>, next: Text }>("journal", record { cursor = "", from = "", limit = 8 }).entries);
}
"#;
const TURNS: &str = "1000000";
const COUNTED: &str = "{\"int\":\"1000000\"}\n";
const NUMBER: &str = "tool.mine.number";
const WORD: &str = "tool.mine.wording";
const DRAWING: &str = "tool.mine.drawing";
const LATE: &str = "tool.mine.late";
/// No limit of steps ends it in the time of a test.
const LONG: &str = "4000000000";

fn install(host: &Host, turns: &str) {
    let editor = Editor::new();
    let (document, program) = editor.program(&TOOL.replace("TURNS", turns));
    host.text(&document);
    assert_eq!(host.set_program(&program), M6H_OK, "{}", host.error());
    for entry in ["number", "wording", "drawing", "late", "ready"] {
        let _ = host.register("mine", entry, entry, "");
    }
}

fn open(name: &str) -> Host {
    let host = Host::open(name);
    install(&host, TURNS);
    host
}

fn start(host: &Host, row: &str) -> u64 {
    let (receipt, job) = host.invoke(row);
    assert_eq!(status(&receipt), "running", "{}", receipt.canonical());
    job
}

fn number(value: &Value, key: &str) -> i64 {
    value.get(key).and_then(Value::as_i64).unwrap_or_else(|| panic!("{key} of {}", value.canonical()))
}

/// Pumps until the run of `job` stands, and gives its question.
fn stands(host: &Host, job: u64) -> Value {
    clock::wait_until("the run stands", || {
        host.present();
        let run = host.programs().0;
        let here = run.get("job").and_then(Value::as_i64) == Some(job as i64);
        assert!(!here || field(&run, "status") == "running", "it ended: {}", run.canonical());
        let question = run.get("stands").filter(|stands| here && **stands != Value::Null).cloned();
        question.ok_or_else(|| run.canonical())
    })
}

fn share(host: &Host, job: u64, share: u64) -> i32 {
    // SAFETY: a live handle.
    unsafe { m6h_run_share(host.host, job, share) }
}

/// Gives the run of `job` every share it asks for, and says how many.
fn give_all(host: &Host, job: u64) -> i64 {
    let mut given = 0;
    clock::wait_until("the run ends", || {
        host.present();
        let run = host.programs().0;
        assert_eq!(number(&run, "job"), job as i64);
        if field(&run, "status") != "running" {
            return Ok(());
        }
        if run.get("stands") != Some(&Value::Null) {
            assert_eq!(share(host, job, given as u64 + 1), M6H_OK, "{}", host.error());
            given += 1;
        }
        Err(run.canonical())
    });
    given
}

fn shares(value: &Value) -> (i64, i64) {
    let shares = value.get("shares").expect("the shares");
    (number(shares, "steps"), number(shares, "time"))
}

fn last_end(host: &Host) -> Value {
    host.ends(host.session(), 0).1.pop().expect("an end")
}

fn turn(host: &Host) {
    assert_eq!(host.press("KeyJ").press, M6H_PRESS_COMMITTED);
    host.present();
}

/// The number of what the views' panel is told, which the window asks for once a frame, and the question that it reads there.
fn panel(host: &Host) -> (u64, Value) {
    let mut change = 0;
    // SAFETY: a live handle and a writable number.
    host.ok(unsafe { m6h_own_view_status(host.host, &mut change) }, "status");
    // SAFETY: a live handle.
    host.ok(unsafe { m6h_own_view_read(host.host) }, "own view");
    (change, host.answer().get("run").and_then(|run| run.get("stands")).expect("a run").clone())
}

/// The run stands with all it has, each press gives one share, and the record says how many there were. A repeat needs as
/// many.
#[test]
fn each_press_gives_one_share_and_the_record_has_the_count() {
    let host = open("shares");
    let mut counts = Vec::new();
    for _ in 0..2 {
        let job = start(&host, NUMBER);
        let question = stands(&host, job);
        assert_eq!((field(&question, "limit"), number(&question, "share")), ("steps", 1));
        assert_eq!(field(&question, "detail"), "one run may take 2,097,152 steps");
        // Time alone, frames, and the presses of other keys give nothing.
        for _ in 0..40 {
            host.present();
            std::thread::sleep(Duration::from_millis(5));
        }
        host.press("Enter");
        let run = host.programs().0;
        assert_eq!((run.get("stands"), shares(&run)), (Some(&question), (0, 0)));

        // A press for another run, for another question, and the same press again.
        assert_eq!(share(&host, job + 1, 1), M6H_E_HOST);
        assert_eq!(share(&host, job, 2), M6H_E_HOST);
        assert_eq!(share(&host, job, 0), M6H_E_HOST);
        assert_eq!(host.programs().0.get("stands"), Some(&question));
        let shown = panel(&host);
        assert_eq!(shown.1, question);
        assert_eq!(share(&host, job, 1), M6H_OK, "{}", host.error());
        let goes_on = panel(&host);
        assert!(goes_on.0 != shown.0 && goes_on.1 == Value::Null, "the panel still shows the question");
        assert_eq!(share(&host, job, 1), M6H_E_HOST, "one press gives one share");
        assert_eq!(share(&host, job, 2), M6H_E_HOST, "no share is given before the run asks for it");
        let second = stands(&host, job);
        assert_eq!(number(&second, "share"), 2);
        assert_eq!(field(&second, "detail"), "one run may take 2,097,152 steps, and this one had as many again once");
        assert_eq!(shares(&host.programs().0), (1, 0));
        let mut given = 1;
        clock::wait_until("the run ends", || {
            host.present();
            let run = host.programs().0;
            if field(&run, "status") != "running" {
                return Ok(());
            }
            if let Some(share_number) = run.get("stands").and_then(|stands| stands.get("share")).and_then(Value::as_i64)
            {
                assert_eq!(share_number, given + 1);
                assert_eq!(share(&host, job, share_number as u64), M6H_OK);
                given += 1;
            }
            Err(run.canonical())
        });
        let (run, result) = host.programs();
        assert_eq!((field(&run, "status"), shares(&run)), ("completed", (given, 0)), "{}", run.canonical());
        assert_eq!((field(&result, "state"), field(&result, "output")), ("value", COUNTED));
        let end = last_end(&host);
        assert_eq!((number(&end, "job"), shares(&end)), (job as i64, (given, 0)));
        assert_eq!(share(&host, job, given as u64 + 1), M6H_E_HOST, "an ended run gets none");
        counts.push(given);
    }
    assert_eq!(counts[0], counts[1], "a repeat stands as often");
}

/// The solver's stop ends a run that stands with the end that the limit always gave, and leaves nothing.
#[test]
fn a_stop_ends_it_with_the_end_of_the_limit() {
    let host = open("stop");
    let (head, journal) = (host.digest(), host.journal());
    let job = start(&host, WORD);
    stands(&host, job);
    assert_eq!(share(&host, job, 1), M6H_OK);
    stands(&host, job);
    assert!(host.cancel(job), "{}", host.answer().canonical());
    let (run, result) = host.ran();
    assert_eq!((field(&run, "status"), field(&run, "code")), ("failed", "KN7:budget.steps"), "{}", run.canonical());
    let detail = field(&run, "detail").to_owned();
    let why = "one run may take 2,097,152 steps, and this one had as many again once. Do less in one run";
    assert!(detail.starts_with("it reached a limit at line ") && detail.ends_with(why), "{detail}");
    assert_eq!((result, shares(&run)), (Value::Null, (1, 0)));
    // The window drops what waits behind a run that the solver ended, and the end's own word is the limit's.
    assert_eq!(run.get("stopped"), Some(&Value::Bool(true)), "{}", run.canonical());
    let end = last_end(&host);
    assert_eq!((field(&end, "status"), field(&end, "detail"), shares(&end)), ("failed", &*detail, (1, 0)));
    assert_eq!((host.digest(), host.journal()), (head, journal));
    // The next run begins with nothing of it.
    let job = start(&host, WORD);
    assert_eq!(number(&stands(&host, job), "share"), 1);
    assert_eq!(shares(&host.programs().0), (0, 0));
    assert_eq!(host.programs().0.get("stopped"), Some(&Value::Bool(false)));
}

/// Turns and an undo go on while the run stands, and it goes on after them. Its word is refused then, with the reason, and
/// no key commits anything of it.
#[test]
fn after_a_turn_the_run_goes_on_and_its_word_is_refused() {
    let host = open("turned");
    for undone in [false, true] {
        let job = start(&host, WORD);
        let question = stands(&host, job);
        turn(&host);
        if undone {
            assert_eq!(host.press("Ctrl+KeyZ").press, M6H_PRESS_OTHER);
            host.present();
        }
        assert_eq!(host.programs().0.get("stands"), Some(&question), "undone: {undone}");
        assert!(give_all(&host, job) > 0);
        let run = host.programs().0;
        assert_eq!(
            (field(&run, "status"), field(&run, "code")),
            ("void", "KN5:stale.revision_changed"),
            "{}",
            run.canonical()
        );
        let head = host.digest();
        assert_eq!((host.commit(), host.digest()), (M6H_PRESS_NONE, head), "undone: {undone}");
    }
    // Without a turn, the word becomes the preview that only the solver's key commits.
    let (head, job) = (host.digest(), start(&host, WORD));
    assert!(give_all(&host, job) > 0);
    let (run, result) = host.programs();
    assert_eq!((field(&run, "status"), field(&result, "state")), ("completed", "preview"), "{}", run.canonical());
    host.present();
    assert_eq!(host.digest(), head);
    assert_eq!(host.commit(), M6H_PRESS_OTHER);
    assert_ne!(host.digest(), head);
}

/// A run that only reads or draws ends after a turn as it would have ended before it: what it shows is of the older state,
/// and says so.
#[test]
fn after_a_turn_what_a_run_shows_is_told_as_older() {
    let host = open("shown");
    let job = start(&host, NUMBER);
    stands(&host, job);
    turn(&host);
    let given = give_all(&host, job);
    let (run, result) = host.programs();
    assert_eq!((field(&run, "status"), shares(&run)), ("completed", (given, 0)), "{}", run.canonical());
    assert_eq!((field(&result, "state"), field(&result, "output")), ("void", COUNTED), "{}", result.canonical());
    assert!(!field(&result, "detail").is_empty());

    // Another turn than the first, which would solve the puzzle again and take every older drawing away.
    let job = start(&host, DRAWING);
    stands(&host, job);
    assert_eq!(host.press("KeyK").press, M6H_PRESS_COMMITTED);
    host.present();
    give_all(&host, job);
    let run = host.programs().0;
    assert_eq!((field(&run, "status"), field(&run, "view")), ("completed", "drawn"), "{}", run.canonical());
    // SAFETY: a live handle.
    host.ok(unsafe { m6h_own_view_read(host.host) }, "read");
    let view = host.answer();
    let stale = view.get("drawing").and_then(|drawing| drawing.get("stale")).and_then(Value::as_str);
    assert_eq!(stale, Some("the state changed after the run started, so its result is void"), "{}", view.canonical());
}

/// A run never mixes two revisions: the journal is the session's own, and after a turn no run of an older one reads it.
#[test]
fn after_a_turn_no_run_reads_a_newer_journal() {
    let host = open("journal");
    let job = start(&host, LATE);
    stands(&host, job);
    turn(&host);
    give_all(&host, job);
    let run = host.programs().0;
    assert_eq!(
        (field(&run, "status"), field(&run, "code")),
        ("void", "KN5:stale.revision_changed"),
        "{}",
        run.canonical()
    );
    assert!(field(&run, "detail").contains("this read would give what is there now"), "{}", run.canonical());
    // Without a turn it reads: the solve's begin and the turn.
    let job = start(&host, LATE);
    give_all(&host, job);
    assert_eq!(field(&host.programs().1, "output"), "{\"int\":\"2\"}\n");
}

/// The time limit asks as well, for the run that computes: the clock stands while the run does, and a share of time is no
/// share of steps.
#[test]
fn the_time_limit_asks_too() {
    let host = Host::open("time");
    install(&host, LONG);
    // The child is there before the clock counts, and the time is over before the steps are.
    start(&host, "tool.mine.ready");
    assert_eq!(field(&host.ran().0, "status"), "completed");
    let deadline = Duration::from_millis(100);
    // SAFETY: a live handle, used on this thread only and between calls.
    unsafe { &mut *host.host }.watch_run_deadline(deadline);
    let job = start(&host, NUMBER);
    let (mut time, mut steps) = (0, 0);
    while time < 2 {
        let question = stands(&host, job);
        let number = number(&question, "share");
        assert_eq!(number, time + steps + 1);
        if field(&question, "limit") == "time" {
            // Far longer than the limit: standing takes no time from the run.
            std::thread::sleep(10 * deadline);
            assert_eq!(stands(&host, job), question);
            time += 1;
        } else {
            steps += 1;
        }
        assert_eq!(share(&host, job, number as u64), M6H_OK, "{}", host.error());
    }
    clock::wait_until("it stands at the time limit", || {
        let question = stands(&host, job);
        if field(&question, "limit") == "time" {
            return Ok(());
        }
        assert_eq!(share(&host, job, number(&question, "share") as u64), M6H_OK, "{}", host.error());
        steps += 1;
        Err(question.canonical())
    });
    assert!(host.cancel(job));
    let run = host.ran().0;
    assert_eq!(field(&run, "status"), "failed", "{}", run.canonical());
    let why =
        "it reached a limit: one run may take 60 seconds, and this one had as many again 2 times. Do less in one run";
    assert_eq!((field(&run, "detail"), shares(&run)), (why, (steps, 2)));
}

/// One run stands at a time, and everything else goes on: saving is the journal's, a second script is told that one runs, and
/// closing the solve is not held up and leaves no process.
#[test]
fn closing_ends_it_at_once() {
    let host = Host::open("closing");
    let path = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("shares-{}.exe", std::process::id()));
    std::fs::copy(RUNTIME, &path).expect("the runtime's copy");
    let editor = Editor::new();
    let (document, program) = editor.program(&TOOL.replace("TURNS", TURNS));
    host.text(&document);
    assert_eq!(host.set_program_at(&program, path.to_str().unwrap()), M6H_OK, "{}", host.error());
    for entry in ["number", "wording"] {
        assert_eq!(host.register("mine", entry, entry, ""), M6H_OK, "{}", host.error());
    }
    let job = start(&host, NUMBER);
    stands(&host, job);
    let (second, _) = host.invoke(WORD);
    assert_eq!(status(&second), "refused", "{}", second.canonical());
    assert!(second.canonical().contains("the program lane is full"), "{}", second.canonical());
    let written = host.journal().len();
    turn(&host);
    assert!(host.journal().len() > written, "a turn is kept while the run stands");
    stands(&host, job);
    let one = Instant::now();
    host.retire();
    assert!(one.elapsed() < Duration::from_secs(5), "{:?}", one.elapsed());
    clock::wait_until("the process is left", || std::fs::remove_file(&path).map_err(|error| error.to_string()));
}

/// Another solve ends it: a reset does, also when nothing was turned.
#[test]
fn a_reset_ends_it() {
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("shares-reset-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    let menu = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../research/jumbling/fixtures/wj-I_a.json");
    let text = |text: &str| Value::String(text.to_owned());
    let confirm = || ("confirm", Value::Bool(true));
    let host = Host::start();
    let args = [("session", text(folder.to_str().unwrap())), ("menu", text(menu.to_str().unwrap())), confirm()];
    let solve = host.solve("session.new", json::object(args));
    install(&host, TURNS);
    for turned in [true, false] {
        let job = start(&host, NUMBER);
        stands(&host, job);
        if turned {
            turn(&host);
            stands(&host, job);
        }
        host.solve("session.reset", json::object([("session", solve.get("session").unwrap().clone()), confirm()]));
        let run = host.ran().0;
        assert_eq!((number(&run, "job"), field(&run, "status")), (job as i64, "void"), "{}", run.canonical());
        assert!(!field(&run, "detail").is_empty(), "{}", run.canonical());
        assert_eq!(share(&host, job, 1), M6H_E_HOST);
    }
}

/// A script on the jumbled puzzle stands as well.
#[test]
fn a_run_on_the_jumbled_puzzle_stands_too() {
    let host = Host::open_puzzle("jumbled-shares", Puzzle::JumbleOn);
    let source = "edition \"6cs-1\";\nmodule jcount requires [];\n\nexport command number() -> Nat effects [] {\n    \
                  return repeat(1000000, 0, fn(s: Nat) -> Nat { return exact_add(s, 1); });\n}\n";
    let editor = Editor::new();
    let digest = field(&editor.set_text(source), "digest").to_owned();
    host.came(&digest, "typed", "");
    let context = json::object([("identity", host.answer().get("identity").unwrap().clone())]).canonical();
    // SAFETY: a live handle and readable bytes.
    let set = unsafe { c600_shell_editor::m6e_set_modules(editor.0, context.as_ptr(), context.len()) };
    assert_eq!(set, c600_shell_editor::M6E_OK, "{}", editor.error());
    let checked = parse(&editor.check().1);
    let (candidate, reference) = (unhex(field(&checked, "candidate")), unhex(field(&checked, "reference")));
    let answer = editor.ok(editor.activate(field(&checked, "module"), None, candidate, reference), "activate");
    assert_eq!(host.set_program(answer.get("program").unwrap()), M6H_OK, "{}", host.error());
    let _ = host.register("jcount", "number", "number", "");
    let job = start(&host, "tool.jcount.number");
    assert_eq!(field(&stands(&host, job), "limit"), "steps");
    let given = give_all(&host, job);
    let (run, result) = host.programs();
    assert_eq!((field(&run, "status"), shares(&run)), ("completed", (given, 0)), "{}", run.canonical());
    assert_eq!(field(&result, "output"), COUNTED);
}
