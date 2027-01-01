//! The example scripts through the C interfaces of the editor library and the host: each passes the product's own checker as
//! a script of the solver's own on its puzzle, and each of its entries runs on the state of a new solve.
//!
//! The runs are the runtime's own process and the frames a fake core's, so nothing here is Windows, input or GPU evidence.

mod driver;

use std::ptr;
use std::time::{Duration, Instant};

use c600_kernel::json::{self, Value};
use c600_shell_editor::examples::EXAMPLES;
use c600_shell_editor::*;
use c600_shell_host::m6h_pump;
use c600_shell_host::preview::m6h_preview_result;
use c600_shell_host::turns::Puzzle;
use driver::*;

/// Opens a new solve of `puzzle` and gives it `source` as the solver's own script, with its rows; the program's entries.
fn install(name: &str, puzzle: Puzzle, source: &str) -> (Host, Vec<String>) {
    let host = Host::open_puzzle(name, puzzle);
    let rows = give(&host, name, source);
    (host, rows)
}

/// Gives the open solve `source` as the solver's own script, with its rows; the program's entries.
fn give(host: &Host, name: &str, source: &str) -> Vec<String> {
    let editor = Editor::new();
    host.text(field(&editor.set_text(source), "digest"));
    let identity = host.answer().get("identity").expect("the open puzzle").clone();
    let modules = json::object([("identity", identity)]).canonical();
    // SAFETY: a live handle and readable bytes.
    assert_eq!(unsafe { m6e_set_modules(editor.0, modules.as_ptr(), modules.len()) }, M6E_OK, "{}", editor.error());
    let (code, checked) = editor.check();
    assert_eq!(code, M6E_OK, "{name}: {checked}");
    let checked = parse(&checked);
    let (candidate, reference) = (unhex(field(&checked, "candidate")), unhex(field(&checked, "reference")));
    let code = editor.activate(field(&checked, "module"), None, candidate, reference);
    let program = editor.ok(code, "activate").get("program").expect("the active program").clone();
    host.ok(host.set_program(&program), name);
    let entries = program.get("entries").and_then(Value::as_array).expect("the entries");
    let entries: Vec<String> = entries.iter().map(|entry| entry.as_str().unwrap().to_owned()).collect();
    for entry in &entries {
        host.ok(host.register(field(&program, "module"), entry, entry, ""), entry);
    }
    entries.iter().map(|entry| format!("tool.{}.{entry}", field(&program, "module"))).collect()
}

/// Mixes the open jumbled solve as the window does: the scramble's draw, its preview and the commit.
fn mix(host: &Host, length: u32) {
    let (receipt, _) = host.invoke_with("jumble.scramble", &format!(r#"{{"length":{length},"seed":7}}"#));
    assert_eq!(status(&receipt), "running", "{}", receipt.canonical());
    let deadline = Instant::now() + Duration::from_secs(300);
    let staged = || host.invoke_with("operation.preview", r#"{"draft":{"record":"jumble/scramble"}}"#).0;
    while status(&staged()) == "refused" {
        assert!(Instant::now() < deadline, "no scramble");
        std::thread::sleep(Duration::from_millis(200));
        // SAFETY: a live handle.
        host.ok(unsafe { m6h_pump(host.host) }, "pump");
    }
    host.computed();
    host.present();
    std::thread::sleep(Duration::from_millis(300));
    let id = host.preview().get("preview").and_then(Value::as_i64).expect("the preview") as u64;
    // SAFETY: a live handle.
    host.ok(unsafe { m6h_preview_result(host.host, id) }, "the preview's result");
    let args = host.answer().get("value").and_then(|value| value.get("commit_args")).expect("the commit").canonical();
    assert_eq!(status(&host.invoke_with("jumble.word.commit", &args).0), "committed");
}

/// The puzzle of an example, as the host opens it.
fn puzzle(name: &str) -> Puzzle {
    match name {
        "full" => Puzzle::JumbleOff,
        "jumbling" => Puzzle::JumbleOn,
        other => panic!("no puzzle `{other}`"),
    }
}

#[test]
fn every_example_runs_as_the_solvers_own_script() {
    for (n, example) in EXAMPLES.iter().enumerate() {
        let (host, rows) = install(&format!("example-{n}"), puzzle(example.puzzle), example.text);
        let (head, journal) = (host.digest(), host.journal());
        assert_eq!(rows.len(), example.text.matches("\nexport ").count(), "{}", example.name);
        let mut wrong = Vec::new();
        for row in &rows {
            let (receipt, _) = host.invoke(row);
            assert_eq!(status(&receipt), "running", "{}: {row}: {}", example.name, receipt.canonical());
            let (run, result) = host.ran();
            if field(&run, "status") != "completed" {
                wrong.push(format!("{row}: {}", run.canonical()));
                continue;
            }
            let drawn = run.get("view").and_then(Value::as_str) == Some("drawn");
            assert_eq!(drawn, example.name.starts_with("Draw"), "{row}: {}", run.canonical());
            assert_eq!((field(&result, "author"), field(&result, "state")), ("own", "value"), "{row}");
        }
        assert!(wrong.is_empty(), "{}:\n{}", example.name, wrong.join("\n"));
        assert_eq!((host.digest(), host.journal()), (head, journal), "{}: a read changes nothing", example.name);
    }
}

/// Goes through all poses in portions and adds up their pieces.
const SUMS: &str = r#"edition "6cs-1";
module sums requires [];

export command all() -> record { next: Int, pieces: Nat, poses: Nat } effects [snapshot] {
    return repeat(44, record { next = 0, pieces = 0, poses = 0 }, fn(done: record { next: Int, pieces: Nat, poses: Nat }) -> record { next: Int, pieces: Nat, poses: Nat } {
        return match exact_less(done.next, 0) {
            true => done;
            _ => more(done);
        };
    });
}

fn more(done: record { next: Int, pieces: Nat, poses: Nat }) -> record { next: Int, pieces: Nat, poses: Nat } effects [snapshot] {
    let portion = read_snapshot<record { next: Int, poses: Map<Text, record { count: Nat }> }>("heights", record { from = done.next, limit = 4096 });
    let poses = entries(portion.poses, ascending);
    let pieces = repeat(length(poses), record { at = 0, sum = done.pieces }, fn(so: record { at: Nat, sum: Nat }) -> record { at: Nat, sum: Nat } {
        return record { at = exact_add(so.at, 1), sum = exact_add(so.sum, index(poses, so.at).value.count) };
    });
    return record { next = portion.next, pieces = pieces.sum, poses = exact_add(done.poses, length(poses)) };
}
"#;

/// On a mixed jumbled solve nearly each piece has a pose of its own, and one answer has at most 16 MiB. The reads of the
/// example fit there, also the first one, for which nothing of the state is known yet, and the drawing, which reads one
/// portion. A read of what never fits says so, and its portions have all of it.
#[test]
fn the_reads_of_the_example_fit_a_mixed_solve() {
    let host = Host::open_puzzle("example-mixed", Puzzle::JumbleOn);
    mix(&host, 100);
    let reads = EXAMPLES.iter().find(|example| example.name == "Reads, Jumble").expect("the example");
    let mut rows = give(&host, "reads", reads.text);
    let units = rows.iter().position(|row| row.ends_with(".units_of_all_pieces")).expect("the units");
    rows.swap(0, units);
    let mut poses = Vec::new();
    let number = |output: &str, field: &str| {
        let output = parse(output);
        let told = output.get(field).and_then(|n| n.get("int")).and_then(Value::as_str);
        told.unwrap_or_else(|| panic!("{field}: {}", output.canonical())).parse::<i64>().unwrap()
    };
    for (n, row) in rows.iter().enumerate() {
        assert_eq!(status(&host.invoke(row).0), "running", "{row}");
        let (run, result) = host.ran();
        assert_eq!(field(&run, "status"), "completed", "{row}: {}", run.canonical());
        let output = field(&result, "output");
        if row.ends_with(".poses_in_portions") {
            assert_eq!(number(output, "next"), -1, "{row}: {output}");
            poses.push(number(output, "poses"));
        }
        assert!(n > 0 || output.matches("members").count() > 20_000, "{row}: {} bytes", output.len());
    }
    // Each piece has one pose, so the portions of a run hold every pose once when their pieces add up to all of them.
    let row = &give(&host, "sums", SUMS)[0];
    assert_eq!(status(&host.invoke(row).0), "running");
    let (run, result) = host.ran();
    assert_eq!(field(&run, "status"), "completed", "{}", run.canonical());
    let output = field(&result, "output");
    assert_eq!((number(output, "next"), number(output, "pieces")), (-1, c600_kernel::PIECES as i64), "{output}");
    assert_eq!(vec![number(output, "poses")], poses);
    assert!(poses[0] > 4_096, "more than one portion: {poses:?}");
    let points = EXAMPLES.iter().find(|example| example.name == "Draw points, Jumble").expect("the example");
    let row = &give(&host, "points", points.text)[0];
    assert_eq!(status(&host.invoke(row).0), "running");
    let run = host.ran().0;
    assert_eq!((field(&run, "status"), run.get("view").and_then(Value::as_str)), ("completed", Some("drawn")));
    let whole = points.text.replace("record { next: Int, poses:", "record { poses:");
    let whole = whole.replace(", record { from = 0, limit = 4096 });", ");").replace("example_points", "whole_points");
    let row = &give(&host, "points-whole", &whole)[0];
    assert_eq!(status(&host.invoke(row).0), "running");
    let run = host.ran().0;
    let line = 1 + whole.split_once("read_snapshot<").expect("the read").0.matches('\n').count();
    let words = "one answer may hold 16 MiB. Ask for fewer fields, or take a part";
    assert_eq!(field(&run, "detail"), format!("it reached a limit at line {line}: {words}"));
    assert_eq!((field(&run, "status"), field(&run, "code")), ("failed", "KN7:resource_limit.host_exhausted"));
}

/// Which caps' turns may change places with one of cap 0, as trace keys say it.
const TRACES: &str = r#"edition "6cs-1";
module traces requires [];

fn one(x: MenuWord, y: MenuWord) -> Bool effects [] {
    return exact_eq(trace_key(concat(x, y)), trace_key(concat(y, x)));
}

export command many() -> List<Bool> effects [] {
    return list<Bool>(CAPS);
}
"#;

/// With Jumble on, turns at two caps that never share a piece are one word in either order, and turns at one cap are not.
/// The answers are the jumbled puzzle's own: a cap meets 80 others there (`c600_jumble::locality::PARTNERS`), and more pairs
/// meet than without Jumble. The run leaves an answer alone, no word, and the solve stays as it was.
#[test]
fn a_script_takes_the_trace_keys_of_menu_words() {
    let host = Host::open_puzzle("menu-traces", Puzzle::JumbleOn);
    let caps: Vec<String> = (0..600).map(|cap| format!("one(menu[0:1], menu[{cap}:2])")).collect();
    let row = &give(&host, "traces", &TRACES.replace("CAPS", &caps.join(", ")))[0];
    let before = (host.digest(), host.journal());
    assert_eq!(status(&host.invoke(row).0), "running");
    let (run, result) = host.ran();
    assert_eq!(field(&run, "status"), "completed", "{}", run.canonical());
    assert_eq!((field(&result, "state"), result.get("word")), ("value", Some(&Value::Null)));
    let kernel = c600_kernel::Kernel::load(&checkout().join("assets")).expect("the model");
    let full = c600_tools::supports::full_relation(&kernel).expect("the relation of the model");
    let told = field(&result, "output").trim_end().trim_matches(['[', ']']).split(',').map(|one| one == "true");
    let told: Vec<bool> = told.collect();
    let without: Vec<bool> = (0..600).map(|cap| full.independent(1, 2 * cap + 1)).collect();
    assert_eq!((told.len(), told[0], told.iter().filter(|&&apart| !apart).count()), (600, false, 81));
    assert!(told.iter().zip(&without).all(|(&jumbled, &apart)| apart || !jumbled), "{told:?}");
    assert_ne!(told, without);
    assert_eq!((host.digest(), host.journal()), before);
}

/// The window tells the host the text of an example as one that is written in it, before the field shows it as any other
/// text that is opened. So it is the solver's own there, and a text that nobody told is imported.
#[test]
fn an_example_that_is_opened_is_the_solvers_own() {
    let host = Host::open_puzzle("example-class", Puzzle::JumbleOn);
    let author = || field(&host.answer(), "author").to_owned();
    let of = |text: &str| c600_digest::sha256_hex(text.as_bytes());
    for example in &EXAMPLES {
        // Whatever was open, the field shows the new empty script first.
        host.came(&of("nobody told this one"), "opened", "");
        assert_eq!(author(), "imported");
        host.came(&of(""), "opened", "");
        host.came(&of(example.text), "typed", "");
        host.came("", "opened", "");
        host.came(&of(example.text), "opened", "");
        assert_eq!(author(), "own", "{}", example.name);
    }
}

/// A check stops at no first entry: its refusal has each entry that is refused by itself, and nothing becomes a candidate.
#[test]
fn a_refused_check_names_every_refused_entry() {
    let host = Host::open_puzzle("refused-entries", Puzzle::JumbleOn);
    let editor = Editor::new();
    let written = editor.set_text(
        r#"edition "6cs-1";
module mixed requires [];

import quadratic "quadratic";

export command r15_quadratic() -> Int effects [] {
    return quadratic.compare_q5(q5(1/1, 0/1), q5(0/1, 1/1));
}

export command r65_nu() -> Nat effects [snapshot] {
    return length(read_snapshot<record { reason: List<Text>, values: List<Int> }>("nu").values);
}

export command r68_straddlers() -> Nat effects [snapshot] {
    return length(read_snapshot<record { pieces: List<Nat>, status: Text }>("straddlers", 0).pieces);
}
"#,
    );
    host.text(field(&written, "digest"));
    let identity = host.answer().get("identity").expect("the open puzzle").clone();
    let modules = json::object([("identity", identity)]).canonical();
    // SAFETY: a live handle and readable bytes.
    assert_eq!(unsafe { m6e_set_modules(editor.0, modules.as_ptr(), modules.len()) }, M6E_OK, "{}", editor.error());
    assert_eq!(editor.set_author("imported"), M6E_OK);
    let (code, refused) = editor.check();
    assert_eq!(code, M6E_E_REFUSED, "{refused}");
    let refused = parse(&refused);
    let why = |row: &str| format!("read row `{row}` is outside the admitted base tier (OV-5, BND.64, BND.67)");
    assert_eq!(field(&refused, "code"), "LG3:capability.not_granted");
    assert_eq!(field(&refused, "detail"), format!("mixed.r65_nu at entry: {}", why("nu")));
    let entries = refused.get("entries").and_then(Value::as_array).expect("the refused entries");
    let told: Vec<_> = entries.iter().map(|one| (field(one, "entry"), field(one, "detail").to_owned())).collect();
    assert_eq!(told, [("r65_nu", why("nu")), ("r68_straddlers", why("straddlers"))]);
    // The same text as the solver's own passes.
    assert_eq!(editor.set_author("own"), M6E_OK);
    let (code, checked) = editor.check();
    assert_eq!(code, M6E_OK, "{checked}");
}

/// The window reads the examples without a handle, so it can offer them before a script is open.
#[test]
fn the_library_answers_the_examples() {
    // SAFETY: a null buffer asks for the size, and the second call has a buffer of it.
    let answer = parse(&read(|buffer, size, out| unsafe { m6e_examples(buffer, size, out) }));
    let told = answer
        .as_array()
        .expect("a list")
        .iter()
        .map(|one| (field(one, "name").to_owned(), field(one, "puzzle").to_owned(), field(one, "text").to_owned()));
    let own = EXAMPLES.map(|one| (one.name.to_owned(), one.puzzle.to_owned(), one.text.to_owned()));
    assert_eq!(told.collect::<Vec<_>>(), own);
    // SAFETY: the contract asks for a size to write.
    assert_eq!(unsafe { m6e_examples(ptr::null_mut(), 0, ptr::null_mut()) }, M6E_E_INVALID_ARGUMENT);
}
