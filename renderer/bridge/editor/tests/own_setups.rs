//! The certified setup table for the solver's own scripts, through the C interfaces of the editor library and the host: with
//! Jumble off a script that names an orbit and a position gets the setups that the kernel itself has for them, by the row
//! `setups` and by the shipped `guarded_setups.setups_for`. On a jumbled solve the row stays refused, and a table that does
//! not load refuses the read and says so.
//!
//! The runs are the runtime's own process and the frames a fake core's, so nothing here is Windows, input or GPU evidence.

mod driver;

use std::path::Path;

use c600_kernel::json::{self, Value};
use c600_kernel::{Kernel, Step};
use c600_shell_editor::*;
use c600_shell_host::turns::Puzzle;
use c600_shell_host::*;
use driver::*;

/// The row's answer and a position in each of two orbits.
const ANSWER: &str =
    "record { buffers: List<Nat>, family: Text, orbit: Nat, position: Nat, setups: List<record { frame: \
                      List<Nat>, node: Nat, setup: Word }>, table_sha256: Text }";
const PLACES: [(i64, i64); 2] = [(0, 6290), (33, 20616)];

fn text(text: &str) -> Value {
    Value::String(text.to_owned())
}

fn int(number: i64) -> Value {
    json::object([("int", text(&number.to_string()))])
}

/// A script that reads the setups of a position by the row and by the shipped function, for each place of [`PLACES`].
fn script() -> String {
    let mut source = "edition \"6cs-1\";\nmodule ways requires [];\n\nimport g \"guarded_setups\";\n".to_owned();
    for (orbit, position) in PLACES {
        let goal = format!("record {{ orbit = {orbit}, position = {position} }}");
        for (name, read) in [
            ("row", format!("read_snapshot<{ANSWER}>(\"setups\", {goal})")),
            ("module", format!("g.setups_for({goal})")),
        ] {
            source += &format!(
                "\nexport command {name}_{orbit}() -> {ANSWER} effects [snapshot] {{\n    return {read};\n}}\n"
            );
        }
    }
    source
}

fn assets() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../assets")
}

/// The buffers of `orbit`, and the nodes and setups that the kernel has for `position`, as a run writes them.
fn of_the_kernel(kernel: &Kernel, orbit: i64, position: i64) -> (Value, Vec<(Value, Value)>) {
    let buffers = kernel.orbit_buffers(orbit as usize).expect("a moving orbit").map(|buffer| int(buffer as i64));
    let nodes = kernel.setup_nodes(orbit, position).expect("a position of the orbit");
    let setups = nodes.into_iter().map(|node| {
        let recipe = star(kernel, orbit, node as i64);
        let [Step::Star(star)] = recipe.steps() else { panic!("one star") };
        (int(node as i64), word(&star.path().iter().map(|&letter| letter.into()).collect::<Vec<i64>>()))
    });
    (Value::Array(buffers.to_vec()), setups.collect())
}

fn star(kernel: &Kernel, orbit: i64, node: i64) -> c600_kernel::Recipe {
    let numbers = [("node", node), ("orbit", orbit), ("sign", 1)].map(|(key, number)| (key, Value::Int(number)));
    let step = [("kind", text("star"))].into_iter().chain(numbers).map(|(key, value)| (key.to_owned(), value));
    kernel.recipe(&Value::Array(vec![Value::Object(step.collect())])).expect("a star")
}

/// Tells `host` the document, checks and activates `source` for the open puzzle, and gives it to the session with its rows;
/// or why the library or the host refuses it.
fn install(host: &Host, editor: &Editor, source: &str) -> Result<(), String> {
    let digest = field(&editor.set_text(source), "digest").to_owned();
    host.text(&digest);
    let identity = host.answer().get("identity").expect("the open puzzle").clone();
    let modules = json::object([("identity", identity)]).canonical();
    // SAFETY: a live handle and readable bytes.
    assert_eq!(unsafe { m6e_set_modules(editor.0, modules.as_ptr(), modules.len()) }, M6E_OK, "{}", editor.error());
    let (code, checked) = editor.check();
    if code != M6E_OK {
        return Err(checked);
    }
    let checked = parse(&checked);
    let expected = checked.get("active").and_then(Value::as_str).map(unhex);
    let (candidate, reference) = (unhex(field(&checked, "candidate")), unhex(field(&checked, "reference")));
    let code = editor.activate(field(&checked, "module"), expected, candidate, reference);
    let program = editor.ok(code, "activate").get("program").expect("the active program").clone();
    if host.set_program(&program) != M6H_OK {
        return Err(host.error());
    }
    for entry in program.get("entries").and_then(Value::as_array).expect("the entries") {
        let entry = entry.as_str().unwrap();
        let _ = host.register(field(&program, "module"), entry, entry, "");
    }
    Ok(())
}

fn run(host: &Host, row: &str) -> (Value, Value) {
    let (receipt, _) = host.invoke(row);
    assert_eq!(status(&receipt), "running", "{row}: {}", receipt.canonical());
    host.ran()
}

/// Runs `row` to its completion: its output.
fn output(host: &Host, row: &str) -> Value {
    let (run, result) = run(host, row);
    assert_eq!(field(&run, "status"), "completed", "{row}: {}", run.canonical());
    parse(field(&result, "output"))
}

#[test]
fn an_own_script_reads_the_kernels_setups_of_two_orbits() {
    let (host, editor) = (Host::open("own-setups"), Editor::new());
    install(&host, &editor, &script()).expect("the script is installed");
    let kernel = Kernel::load(&assets()).expect("the model");
    let (head, journal) = (host.digest(), host.journal());
    for (orbit, position) in PLACES {
        let (buffers, setups) = of_the_kernel(&kernel, orbit, position);
        assert!(!setups.is_empty(), "O{orbit:02} has a setup for {position}");
        let by_row = output(&host, &format!("tool.ways.row_{orbit}"));
        assert_eq!((by_row.get("orbit"), by_row.get("position")), (Some(&int(orbit)), Some(&int(position))));
        assert_eq!(by_row.get("buffers"), Some(&buffers));
        let read = by_row.get("setups").and_then(Value::as_array).expect("the setups");
        let of = |one: &Value, key: &str| one.get(key).expect("a field of the setup").clone();
        let read: Vec<(Value, Value)> = read.iter().map(|one| (of(one, "node"), of(one, "setup"))).collect();
        assert_eq!(read, setups, "O{orbit:02}");
        assert_eq!(output(&host, &format!("tool.ways.module_{orbit}")), by_row, "O{orbit:02}");
    }
    assert_eq!((host.digest(), host.journal()), (head, journal), "a read changes nothing");
}

#[test]
fn a_jumbled_solve_refuses_the_setups_as_before() {
    let (host, editor) = (Host::open_puzzle("own-setups-jumbled", Puzzle::JumbleOn), Editor::new());
    install(&host, &editor, &script()).expect("the read is refused, not the script");
    for row in ["tool.ways.row_0", "tool.ways.module_0"] {
        let (run, _) = run(&host, row);
        assert_eq!(field(&run, "status"), "failed", "{row}: {}", run.canonical());
        assert_eq!(field(&run, "code"), "KN5:input.retained_tool_needs_jumble_off", "{row}: {}", run.canonical());
    }
}

/// The model's files lie in a folder of their own here, and the table goes from it after the program started.
#[test]
fn a_table_that_does_not_load_keeps_the_read_refused_and_is_said() {
    let folder = Path::new(&fresh("own-setups-assets")).join("assets");
    std::fs::create_dir_all(&folder).unwrap();
    for entry in std::fs::read_dir(assets()).unwrap() {
        let path = entry.unwrap().path();
        std::fs::copy(&path, folder.join(path.file_name().unwrap())).unwrap();
    }
    let (host, editor) = (Host::start_with(folder.clone()), Editor::new());
    host.switch("own-setups-lost", Puzzle::JumbleOff);
    install(&host, &editor, &script()).expect("the script is installed");
    let (table, away) = (folder.join("execution_trees.json.gz"), folder.join("away"));
    std::fs::rename(&table, &away).unwrap();
    let (run, _) = run(&host, "tool.ways.row_0");
    assert_eq!((field(&run, "status"), field(&run, "code")), ("failed", "LG3:capability.not_granted"));
    assert!(field(&run, "detail").starts_with("the setup table could not be read: "), "{}", run.canonical());
    // The next run that reads it tries again, and from then on it stays loaded.
    std::fs::rename(&away, &table).unwrap();
    let read = output(&host, "tool.ways.row_0");
    std::fs::remove_file(&table).unwrap();
    assert_eq!(output(&host, "tool.ways.module_0"), read);
    drop(host);
    let _ = std::fs::remove_dir_all(folder.parent().unwrap());
}

/// A script that prepares a preview may name a star by the node that an earlier run read, and read what the star moves: the
/// step chooses nothing and its effect is no fact of the state. Only a word can be the preview.
#[test]
fn a_script_with_a_preview_may_hold_a_star_step() {
    let (host, editor) = (Host::open("own-setups-star"), Editor::new());
    let node = 113;
    let source = format!(
        r#"edition "6cs-1";
module held requires [];

import rec "recipes";

export command turn() -> record {{ id: Text, moved: Nat }} effects [preview, snapshot] {{
    let report = rec.effect_report(list<record {{ kind: Text, moves: Word, node: Nat, orbit: Nat, sign: Int }}>(rec.star_step(0, {node}, 1)));
    let r = propose(word[1, 3], target("operation.preview"));
    return record {{ id = receipt_id(r), moved = report.moved_stickers }};
}}
"#
    );
    install(&host, &editor, &source).expect("the rules allow it");
    let (run, result) = run(&host, "tool.held.turn");
    assert_eq!(field(&run, "status"), "completed", "{}", run.canonical());
    assert_eq!((field(&result, "state"), result.get("word")), ("preview", Some(&word(&[1, 3]))));
    let kernel = Kernel::load(&assets()).expect("the model");
    let moved = kernel.effect(&star(&kernel, 0, node)).expect("the star's effect").source().len();
    assert_eq!(parse(field(&result, "output")).get("moved"), Some(&int(moved as i64)));
}
