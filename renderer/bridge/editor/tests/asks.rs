//! What a script takes, through the C interfaces (K2): a parameter that is named for a piece, a place, an orbit, a cell or a cap
//! gets the one that the solver clicks, each number is set in a control of the window, and one key runs the last script again.
//! What must never happen has a test each:
//!
//! 1. a click that fills another script, another text of it or another session than the one that showed that it waits;
//! 2. two scripts that wait at once;
//! 3. a click or the key that commits, or a click that starts a second run;
//! 4. a place that is not the one of the picture that was clicked;
//! 5. kept inputs that reach another program, another session or a text that asks for something else;
//! 6. a key that runs another script than the last one, or a second run beside the first;
//! 7. a wait that outlives its session, its program or the solver's word;
//! 8. a program of another author that gets a click;
//! 9. a control that runs what prepares a preview, stages a change or returns a word, or a second run beside one;
//! 10. a drawing of other inputs than the controls show, and no word of it;
//! 11. a control with a value that its parameter does not have.
//!
//! The runs are the runtime's own process; the clicks are calls, so nothing here is Windows, input or GPU evidence.

mod driver;

use c600_kernel::json::{self, Value};
use c600_shell_host::own_views::*;
use c600_shell_host::programs::m6h_program_result;
use c600_shell_host::readings::m6h_solve_read;
use c600_shell_host::turns::Puzzle;
use c600_shell_host::*;
use driver::*;

const LOOK: &str = "tool.look.at";
const PLOT: &str = "tool.plot.draw";

/// A module whose command `params` publishes a table: one row for each of `cells`, which names a piece and shows a number.
fn table(module: &str, entry: &str, params: &str, cells: &[&str]) -> String {
    let rows: Vec<_> = cells.iter().map(|cell| format!("record {{ got = {cell}, piece = {cell} }}")).collect();
    format!(
        "edition \"6cs-1\";\nmodule {module} requires [];\n\n\
         export command {entry}({params}) -> Unit effects [view] {{\n    return publish_view(record {{\n        \
         cuts = list<Nat>(), edges = list<List<Nat>>(), ink = list<Text>(), kind = \"piece\", label = \"\", \
         layout = \"table\",\n        link = \"piece\", radii = list<Nat>(), rows = list<record {{ got: Nat, piece: Nat }}>({}),\n        \
         size = \"\", status = \"\", v = 1, value = \"\", x = \"\", y = \"\"\n    }});\n}}\n",
        rows.join(", ")
    )
}

/// The script that wants one piece.
fn look() -> String {
    table("look", "at", "piece: Nat", &["piece"])
}

/// Marks on the puzzle: where the piece `piece` stands, and the place of that number.
fn marks(piece: i64) -> String {
    format!(
        "edition \"6cs-1\";\nmodule plot requires [];\n\nexport command draw() -> Unit effects [view] {{\n    \
         return publish_view(record {{\n        cuts = list<Nat>(), edges = list<List<Nat>>(), ink = list<Text>(), \
         kind = \"piece\", label = \"\", layout = \"puzzle\", link = \"piece\", radii = list<Nat>(),\n        \
         rows = list<record {{ mark: Text, piece: Nat }}>(record {{ mark = \"piece\", piece = {piece} }}, \
         record {{ mark = \"place\", piece = {piece} }}),\n        \
         size = \"\", status = \"\", v = 1, value = \"\", x = \"\", y = \"\"\n    }});\n}}\n"
    )
}

/// A script that returns a word for the piece.
const WORD: &str = "edition \"6cs-1\";\nmodule look requires [];\n\n\
    export command at(piece: Nat) -> Word effects [] {\n    return word[1, 3];\n}\n";

/// Installs `source` as the solver's own program, with its row.
fn install(host: &Host, editor: &Editor, source: &str, (module, entry): (&str, &str)) {
    let (document, program) = editor.program(source);
    host.text(&document);
    assert_eq!(host.set_program(&program), M6H_OK, "{}", host.error());
    let _ = host.register(module, entry, entry, "");
}

fn read_view(host: &Host) -> Value {
    // SAFETY: a live handle.
    host.ok(unsafe { m6h_own_view_read(host.host) }, "read");
    host.answer()
}

/// What waits: its number, the row, and the name and the kind of the parameter.
fn asks(host: &Host) -> Option<(u64, String)> {
    let view = read_view(host);
    let asks = view.get("asks").expect("a word on what waits");
    let number = asks.get("number").and_then(Value::as_i64)?;
    Some((number as u64, format!("{} {} {}", field(asks, "row"), field(asks, "name"), field(asks, "kind"))))
}

/// The revision of the head, which a frame shows after [`Host::present`].
fn revision(host: &Host) -> u64 {
    // SAFETY: a live handle.
    host.ok(unsafe { preview::m6h_preview_report(host.host) }, "preview report");
    host.answer().get("head_revision").and_then(Value::as_i64).expect("the head's revision") as u64
}

/// Gives the script `number` the piece `id` of a click, or the row `id` of the drawing `drawing`; whether it has all then.
fn give_from(host: &Host, number: u64, drawing: u64, id: u32, revision: u64) -> Result<bool, String> {
    // SAFETY: a live handle.
    match unsafe { m6h_own_view_give(host.host, number, drawing, id, revision) } {
        M6H_OK => Ok(host.answer().get("ready") == Some(&Value::Bool(true))),
        _ => Err(host.error()),
    }
}

fn give(host: &Host, number: u64, piece: u32) -> Result<bool, String> {
    give_from(host, number, 0, piece, revision(host))
}

/// Asks for the script `row` with the inputs of its last run, or for the last script with none: the row that is to run.
fn again(host: &Host, row: &str) -> Result<String, String> {
    // SAFETY: a live handle and readable bytes.
    match unsafe { m6h_own_view_again(host.host, row.as_ptr(), row.len()) } {
        M6H_OK => Ok(field(&host.answer(), "row").to_owned()),
        _ => Err(host.error()),
    }
}

fn leave(host: &Host, number: u64, last: u32) {
    // SAFETY: a live handle.
    host.ok(unsafe { m6h_own_view_leave(host.host, number, last) }, "leave");
}

/// Runs `row` to its end, or until it waits: the status.
fn run(host: &Host, row: &str) -> String {
    let (receipt, _) = host.invoke(row);
    assert_eq!(status(&receipt), "running", "{}", receipt.canonical());
    field(&host.ran().0, "status").to_owned()
}

/// Starts `row`, which waits for its first input: the number.
fn waits(host: &Host, row: &str) -> u64 {
    assert_eq!(run(host, row), "asks", "{}", read_view(host).canonical());
    asks(host).expect("a script that waits").0
}

/// The first column of the drawing that is shown.
fn got(host: &Host) -> Vec<String> {
    let view = read_view(host);
    let generation = view.get("drawing").and_then(|d| d.get("generation")).and_then(Value::as_i64);
    let generation = generation.unwrap_or_else(|| panic!("no drawing: {}", view.canonical()));
    // SAFETY: a live handle.
    host.ok(unsafe { m6h_own_view_drawing(host.host, generation as u64) }, "drawing");
    let cells = host.answer().get("cells").and_then(Value::as_array).unwrap().to_vec();
    cells.iter().map(|row| row.as_array().unwrap()[2].as_array().unwrap()[0].as_str().unwrap().to_owned()).collect()
}

fn generation(host: &Host) -> u64 {
    read_view(host).get("drawing").and_then(|d| d.get("generation")).and_then(Value::as_i64).expect("a drawing") as u64
}

/// The inputs of the last run that ended.
fn inputs(host: &Host) -> String {
    let (_, ends) = host.ends(host.session(), 0);
    ends.last().expect("a run's end").get("inputs").expect("its inputs").canonical()
}

/// Where the move history stands and what the state is: what no script changes.
fn solve(host: &Host) -> (String, usize) {
    (host.digest(), host.journal().len())
}

/// A piece that KeyJ has moved: its number, where it stands, and its orbit.
fn moved(host: &Host) -> (u32, i64, i64) {
    let asked = r#"{"read":"solve.completion","limit":50,"after":null,"at":null}"#;
    // SAFETY: a live handle and readable bytes.
    host.ok(unsafe { m6h_solve_read(host.host, asked.as_ptr(), asked.len()) }, "completion");
    let answer = host.answer();
    let pieces = answer.get("value").and_then(|v| v.get("pieces")).and_then(Value::as_array).expect("the pieces");
    let of = |piece: &Value, name: &str| piece.get(name).and_then(Value::as_i64);
    let piece = pieces.iter().find(|piece| piece.get("issue").and_then(Value::as_str) == Some("moved")).expect("one");
    let (id, stands) = (of(piece, "piece").unwrap(), of(piece, "stands").unwrap());
    assert_ne!(id, stands);
    let orbit = (0..35).find(|orbit| {
        let asked = format!(r#"{{"read":"solve.unfinished","orbit":{orbit},"after":null,"limit":500,"at":null}}"#);
        // SAFETY: a live handle and readable bytes.
        host.ok(unsafe { m6h_solve_read(host.host, asked.as_ptr(), asked.len()) }, "unfinished");
        let answer = host.answer();
        let positions = answer.get("value").and_then(|v| v.get("positions")).and_then(Value::as_array).unwrap();
        positions.iter().any(|at| of(at, "position") == Some(id))
    });
    (id as u32, stands, orbit.expect("an orbit"))
}

/// The script says that it wants a piece, and nothing runs until the click; the click's piece is what the run gets, and
/// the end of the run says so.
#[test]
fn a_script_waits_for_what_its_parameter_names() {
    let (host, editor) = (Host::open("asks"), Editor::new());
    install(&host, &editor, &look(), ("look", "at"));
    assert_eq!(asks(&host), None);
    let before = solve(&host);
    let number = waits(&host, LOOK);
    assert_eq!(asks(&host), Some((number, "tool.look.at piece piece".to_owned())));
    let (_, ends) = host.ends(host.session(), 0);
    assert_eq!((read_view(&host).get("drawing"), ends.len()), (Some(&Value::Null), 0), "it did not run");
    assert_eq!(give(&host, number, 177_120).unwrap_err(), "a piece is 0 to 177119");
    assert_eq!(asks(&host).map(|asks| asks.0), Some(number), "a refused click leaves it waiting");
    assert_eq!(give(&host, number, 4242), Ok(true));
    assert_eq!(asks(&host), None);
    assert_eq!(run(&host, LOOK), "completed");
    assert_eq!((got(&host), inputs(&host)), (vec!["4242".to_owned()], r#"[["piece",4242]]"#.to_owned()));
    assert_eq!(solve(&host), before);
    // Started by its own row once more, it asks once more.
    waits(&host, LOOK);
    // A parameter for which there is no control gets nothing, whatever stands beside it, and the refusal names it.
    for (params, name) in [("piece: Bool", "piece"), ("piece: Nat, q: Text", "q"), ("a: F5", "a")] {
        install(&host, &editor, &table("look", "at", params, &["3"]), ("look", "at"));
        let (receipt, _) = host.invoke(LOOK);
        assert_eq!(status(&receipt), "running", "{}", receipt.canonical());
        let ran = host.ran().0;
        assert_eq!((field(&ran, "status"), field(&ran, "code")), ("failed", "KN5:input.argument_form"), "{params}");
        let why = format!("nothing gives `{name}` a value: no control is there for");
        assert!(field(&ran, "detail").starts_with(&why), "{}", ran.canonical());
        assert_eq!(
            controls(&host).get("none").and_then(Value::as_str),
            Some(field(&ran, "detail")),
            "said before a run too"
        );
        assert_eq!(asks(&host), None);
    }
}

/// Rules 1 and 7: a click that comes with the number of another wait fills nothing, and a wait ends with its text, with its
/// session and at the solver's word.
#[test]
fn a_click_reaches_only_the_script_that_waits() {
    let (host, editor) = (Host::open("only"), Editor::new());
    let none = "no script waits for that any more";
    install(&host, &editor, &look(), ("look", "at"));
    assert_eq!(give(&host, 0, 7).unwrap_err(), none);
    let first = waits(&host, LOOK);
    let second = waits(&host, LOOK);
    assert_ne!(first, second);
    assert_eq!(give(&host, first, 7).unwrap_err(), none, "the earlier start waits no more");
    install(&host, &editor, &table("look", "at", "piece: Nat", &["piece", "3"]), ("look", "at"));
    assert_eq!((asks(&host), give(&host, second, 7)), (None, Err(none.to_owned())), "another text");
    let third = waits(&host, LOOK);
    leave(&host, third, 0);
    assert_eq!((asks(&host), give(&host, third, 7)), (None, Err(none.to_owned())), "the solver ended it");
    let fourth = waits(&host, LOOK);
    host.retire();
    host.switch("only-two", Puzzle::JumbleOff);
    assert_eq!((asks(&host), give(&host, fourth, 7)), (None, Err(none.to_owned())), "another session");
    install(&host, &editor, &look(), ("look", "at"));
    assert!(waits(&host, LOOK) > fourth);
}

/// Rule 2: a script that asks takes the place of the one that waited. A script that asks for nothing runs beside it, and a
/// row of its drawing is an input too.
#[test]
fn one_script_waits() {
    let (host, editor) = (Host::open("one-waits"), Editor::new());
    install(&host, &editor, &look(), ("look", "at"));
    install(&host, &editor, &table("two", "of", "orbit: Nat", &["orbit"]), ("two", "of"));
    install(&host, &editor, &table("plot", "draw", "", &["5", "6"]), ("plot", "draw"));
    let first = waits(&host, LOOK);
    let second = waits(&host, "tool.two.of");
    assert_eq!(asks(&host), Some((second, "tool.two.of orbit orbit".to_owned())));
    assert!(give(&host, first, 7).is_err());
    let third = waits(&host, LOOK);
    assert_eq!(run(&host, PLOT), "completed");
    assert_eq!(asks(&host).map(|asks| asks.0), Some(third), "it still waits");
    let drawn = generation(&host);
    assert_eq!(give_from(&host, third, drawn, 2, 0).unwrap_err(), "the drawing has no row 2");
    assert!(give_from(&host, third, drawn + 1, 1, 0).unwrap_err().contains("no longer shown"));
    assert_eq!(give_from(&host, third, drawn, 1, 0), Ok(true));
    assert_eq!(run(&host, LOOK), "completed");
    assert_eq!(got(&host), ["6"]);
}

/// Rule 3: one click is one run, whose word is a preview that only the solver commits; so is the key's.
#[test]
fn a_click_and_the_key_commit_nothing() {
    let (host, editor) = (Host::open("no-commit"), Editor::new());
    install(&host, &editor, WORD, ("look", "at"));
    let before = solve(&host);
    let number = waits(&host, LOOK);
    assert_eq!(give(&host, number, 7), Ok(true));
    assert!(give(&host, number, 7).is_err(), "one click, one run");
    assert_eq!(run(&host, LOOK), "completed");
    assert_eq!(field(&host.programs().1, "state"), "preview");
    assert_eq!(solve(&host), before);
    assert_eq!(again(&host, ""), Ok(LOOK.to_owned()));
    assert!(again(&host, "").is_err(), "one press, one run");
    assert_eq!(run(&host, LOOK), "completed");
    assert_eq!((field(&host.programs().1, "state"), solve(&host)), ("preview", before));
    assert_eq!(inputs(&host), r#"[["piece",7]]"#);
}

/// Rule 4: a clicked piece gives the place where it stands and its orbit, as the solve's own readings say them; a click on an
/// older picture gives no place. A mark for a place gives that place, and the piece that stands there.
#[test]
fn a_place_is_of_the_present_picture() {
    let (host, editor) = (Host::open("place"), Editor::new());
    let three = "piece_from: Nat, place: Nat, orbit: Int";
    install(&host, &editor, &table("look", "at", three, &["piece_from", "place"]), ("look", "at"));
    assert_eq!(host.press("KeyJ").press, M6H_PRESS_COMMITTED);
    host.present();
    let (piece, stands, orbit) = moved(&host);
    let shown = |place: i64| vec![piece.to_string(), place.to_string()];
    let number = waits(&host, LOOK);
    assert_eq!(give(&host, number, piece), Ok(false));
    let (number, wanted) = asks(&host).unwrap();
    assert_eq!(wanted, "tool.look.at place place");
    let old = give_from(&host, number, 0, piece, revision(&host) - 1).unwrap_err();
    assert_eq!(old, "the puzzle has changed since that click");
    assert_eq!(give(&host, number, piece), Ok(false));
    assert_eq!(give(&host, asks(&host).unwrap().0, piece), Ok(true));
    assert_eq!(run(&host, LOOK), "completed");
    let all = format!(r#"[["piece_from",{piece}],["place",{stands}],["orbit",{orbit}]]"#);
    assert_eq!((got(&host), inputs(&host)), (shown(stands), all));

    install(&host, &editor, &marks(piece.into()), ("plot", "draw"));
    let row = |drawn: u64, row: u32| give_from(&host, asks(&host).unwrap().0, drawn, row, 0);
    assert_eq!(run(&host, PLOT), "completed");
    waits(&host, LOOK);
    let drawn = generation(&host);
    assert_eq!((row(drawn, 0), row(drawn, 0), row(drawn, 1)), (Ok(false), Ok(false), Ok(true)));
    assert_eq!(run(&host, LOOK), "completed");
    assert_eq!(got(&host), shown(stands), "the mark of a piece");
    assert_eq!(run(&host, PLOT), "completed");
    waits(&host, LOOK);
    let drawn = generation(&host);
    assert_eq!((row(drawn, 1), row(drawn, 1)), (Ok(false), Ok(false)));
    let given = read_view(&host).get("asks").and_then(|asks| asks.get("given")).unwrap().canonical();
    let holds: i64 = given.split([',', ']']).nth(1).unwrap().parse().unwrap();
    assert_eq!(given, format!(r#"[["piece_from",{holds}],["place",{piece}]]"#), "the mark of a place");
    assert_ne!(holds, i64::from(piece), "another piece stands at the place of that number");
    // The second turn solves the puzzle, and the third makes the next drawing one of an older state.
    assert_eq!(host.press("KeyJ").press, M6H_PRESS_COMMITTED);
    host.present();
    assert_eq!(run(&host, PLOT), "completed");
    let drawn = generation(&host);
    assert_eq!(host.press("KeyJ").press, M6H_PRESS_COMMITTED);
    host.present();
    waits(&host, LOOK);
    assert_eq!(row(drawn, 0), Ok(false), "a piece keeps its name");
    let old = row(drawn, 0).unwrap_err();
    assert!(old.starts_with("the drawing is out of date: the state changed"), "{old}");
}

/// Rules 5 and 6: the key runs the last script on the present state with its inputs; another text that asks for the same
/// gets them, and one that asks for something else asks. No other script and no other session gets them.
#[test]
fn the_key_runs_the_last_script_with_its_own_inputs() {
    let (host, editor) = (Host::open("again"), Editor::new());
    assert_eq!(again(&host, "").unwrap_err(), "no script has run in this solve");
    install(&host, &editor, &look(), ("look", "at"));
    let number = waits(&host, LOOK);
    assert_eq!(again(&host, "").unwrap_err(), "look.at waits for a piece");
    give(&host, number, 42).unwrap();
    assert_eq!(run(&host, LOOK), "completed");
    assert_eq!(host.press("KeyJ").press, M6H_PRESS_COMMITTED);
    host.present();
    assert_eq!(again(&host, ""), Ok(LOOK.to_owned()));
    let (_, job) = host.invoke(LOOK);
    assert_eq!(again(&host, "").unwrap_err(), "a run of this program is on its way");
    assert_eq!(field(&host.ran().0, "status"), "completed", "job {job}");
    assert_eq!(got(&host), ["42"]);
    let view = read_view(&host);
    assert_eq!(view.get("drawing").and_then(|d| d.get("stale")), Some(&Value::Null), "it is of the present state");
    assert_eq!(view.get("again").unwrap().canonical(), r#"{"given":[["piece",42]],"row":"tool.look.at"}"#);

    install(&host, &editor, &table("look", "at", "piece: Nat", &["piece", "3"]), ("look", "at"));
    again(&host, "").unwrap();
    assert_eq!((run(&host, LOOK).as_str(), got(&host).len(), got(&host)[0].as_str()), ("completed", 2, "42"));
    install(&host, &editor, &table("look", "at", "orbit: Nat", &["orbit"]), ("look", "at"));
    again(&host, "").unwrap();
    assert_eq!(run(&host, LOOK), "asks", "a piece is no orbit");
    leave(&host, asks(&host).unwrap().0, 0);

    install(&host, &editor, &look(), ("look", "at"));
    let number = waits(&host, LOOK);
    give(&host, number, 9).unwrap();
    run(&host, LOOK);
    install(&host, &editor, &table("plot", "draw", "", &["5"]), ("plot", "draw"));
    assert_eq!(run(&host, PLOT), "completed");
    assert_eq!(again(&host, ""), Ok(PLOT.to_owned()), "the last one");
    assert_eq!((run(&host, PLOT).as_str(), inputs(&host).as_str()), ("completed", "[]"));
    assert_eq!(
        again(&host, LOOK),
        Ok(LOOK.to_owned()),
        "the one whose drawing the panel shows is asked for by its row"
    );
    assert_eq!((run(&host, LOOK).as_str(), got(&host)), ("completed", vec!["9".to_owned()]));

    host.retire();
    host.switch("again-two", Puzzle::JumbleOff);
    install(&host, &editor, &look(), ("look", "at"));
    assert_eq!(again(&host, "").unwrap_err(), "no script has run in this solve");
    waits(&host, LOOK);
}

/// Rule 6: inputs whose run did not start are not kept for another start of the script: it waits for the last one again, or
/// for nothing after the key.
#[test]
fn inputs_of_a_run_that_did_not_start_are_taken_back() {
    let (host, editor) = (Host::open("back"), Editor::new());
    install(
        &host,
        &editor,
        &table("look", "at", "piece_a: Nat, piece_b: Nat", &["piece_a", "piece_b"]),
        ("look", "at"),
    );
    let number = waits(&host, LOOK);
    assert_eq!(give(&host, number, 1), Ok(false));
    let number = asks(&host).unwrap().0;
    assert_eq!(give(&host, number, 2), Ok(true));
    leave(&host, number, 1);
    let (number, wanted) = asks(&host).unwrap();
    assert_eq!(wanted, "tool.look.at piece_b piece");
    assert_eq!(give(&host, number, 3), Ok(true));
    assert_eq!((run(&host, LOOK).as_str(), got(&host)), ("completed", vec!["1".to_owned(), "3".to_owned()]));
    again(&host, "").unwrap();
    leave(&host, 0, 0);
    waits(&host, LOOK);
    // A run that was stopped before it began takes its inputs with it.
    leave(&host, 0, 0);
    again(&host, "").unwrap();
    let (_, job) = host.invoke(LOOK);
    assert!(host.cancel(job));
    host.present();
    waits(&host, LOOK);
}

/// Rule 8: a program of another author does not wait for a click. It fails as a run without its argument does.
#[test]
fn a_foreign_program_gets_no_click() {
    let (host, editor) = (Host::open("foreign"), Editor::new());
    assert_eq!(editor.set_author("imported"), c600_shell_editor::M6E_OK, "{}", editor.error());
    let (document, program) = editor.program(&look());
    host.account(&fresh("foreign-user"));
    host.receives("foreign", &look());
    host.came(&document, "opened", "");
    host.trust(&look());
    assert_eq!(host.set_program(&program), M6H_OK, "{}", host.error());
    let _ = host.register("look", "at", "at", "");
    assert_eq!(run(&host, LOOK), "failed");
    assert_eq!(asks(&host), None);
}

/// The answer of a number that is not there, for the shape of what the window reads.
#[test]
fn the_answer_has_both_words_from_the_first() {
    let host = Host::open("shape");
    let view = read_view(&host);
    assert_eq!((view.get("asks"), view.get("again")), (Some(&Value::Null), Some(&Value::Null)));
    assert_eq!(json::parse(view.canonical().as_bytes()).unwrap(), view);
}

fn status_number(host: &Host) -> u64 {
    let mut change = 0;
    // SAFETY: a live handle and a writable number.
    host.ok(unsafe { m6h_own_view_status(host.host, &mut change) }, "status");
    change
}

/// The window reads further only at another number, so each word on what waits comes with one: a wait, an input of several,
/// an end of the wait, and the run.
#[test]
fn every_change_of_a_wait_is_told() {
    let (host, editor) = (Host::open("told"), Editor::new());
    install(
        &host,
        &editor,
        &table("look", "at", "piece_a: Nat, piece_b: Nat", &["piece_a", "piece_b"]),
        ("look", "at"),
    );
    let mut told = vec![status_number(&host)];
    let mut next = || {
        let now = status_number(&host);
        assert!(!told.contains(&now), "{now} says nothing new: {told:?}");
        told.push(now);
    };
    let number = waits(&host, LOOK);
    next();
    assert_eq!(give(&host, number, 5), Ok(false));
    next();
    leave(&host, 0, 0);
    next();
    let number = waits(&host, LOOK);
    next();
    assert_eq!(give(&host, number, 5), Ok(false));
    assert_eq!(give(&host, asks(&host).unwrap().0, 6), Ok(true));
    next();
    assert_eq!(run(&host, LOOK), "completed");
    next();
    assert_eq!(got(&host), ["5", "6"]);
}

/// Rule 7: with Jumble on nothing waits, since no script runs there.
#[test]
fn a_wait_ends_with_jumble_on() {
    let (host, editor) = (Host::open("wait-crossing"), Editor::new());
    install(&host, &editor, &look(), ("look", "at"));
    let number = waits(&host, LOOK);
    // SAFETY: a live handle.
    host.ok(unsafe { filters::m6h_filters(host.host) }, "filters");
    let revision = host.answer().get("revision").expect("the revision").canonical();
    host.invoke_with("jumble.on", &format!(r#"{{"revision":{revision}}}"#));
    let end = std::time::Instant::now() + std::time::Duration::from_secs(120);
    while asks(&host).is_some() {
        assert!(std::time::Instant::now() < end, "it still waits with Jumble on");
        std::thread::sleep(std::time::Duration::from_millis(5));
        // SAFETY: a live handle.
        host.ok(unsafe { m6h_pump(host.host) }, "pump");
    }
    assert!(give(&host, number, 7).is_err());
}

/// Another module that becomes active leaves the wait of a script alone whose own version stays, and the waiting script's own
/// newer version ends it.
#[test]
fn a_wait_outlives_another_module() {
    let (host, editor) = (Host::open("wait-beside"), Editor::new());
    install(&host, &editor, &look(), ("look", "at"));
    let number = waits(&host, LOOK);
    install(&host, &editor, &table("plot", "draw", "", &["5"]), ("plot", "draw"));
    assert_eq!(asks(&host).map(|asked| asked.0), Some(number), "it waits as before");
    give(&host, number, 7).unwrap();
    assert_eq!((run(&host, LOOK).as_str(), got(&host)), ("completed", vec!["7".to_owned()]));
    waits(&host, LOOK);
    install(&host, &editor, &table("look", "at", "piece: Nat", &["piece", "3"]), ("look", "at"));
    assert_eq!(asks(&host), None, "the version that waited is gone");
}

/// The controls of the one script that has some.
fn controls(host: &Host) -> Value {
    let view = read_view(host);
    let all = view.get("inputs").and_then(Value::as_array).expect("the inputs");
    assert_eq!(all.len(), 1, "{}", view.canonical());
    all[0].clone()
}

/// What the controls show, by their parameters.
fn shown(host: &Host) -> String {
    let controls = controls(host);
    let params = controls.get("params").and_then(Value::as_array).expect("the parameters");
    let shown = |param: &Value| format!("{} {}", field(param, "name"), param.get("value").unwrap().canonical());
    params.iter().map(shown).collect::<Vec<_>>().join(", ")
}

/// Sets the controls of `row` to `values`, and with `run` asks for the run with them: whether the window is to start it.
fn hold(host: &Host, row: &str, values: &str, run: bool) -> Result<bool, String> {
    // SAFETY: a live handle and readable bytes.
    let code =
        unsafe { m6h_own_view_hold(host.host, row.as_ptr(), row.len(), values.as_ptr(), values.len(), u32::from(run)) };
    match code {
        M6H_OK => Ok(host.answer().get("ready") == Some(&Value::Bool(true))),
        // The window asks again later, and says every other refusal.
        M6H_E_UNAVAILABLE => Err(format!("later: {}", host.error())),
        _ => Err(host.error()),
    }
}

fn pick(host: &Host, row: &str, at: u32) -> Result<(), String> {
    // SAFETY: a live handle and readable bytes.
    match unsafe { m6h_own_view_pick_input(host.host, row.as_ptr(), row.len(), at) } {
        M6H_OK => Ok(()),
        _ => Err(host.error()),
    }
}

fn stale(host: &Host) -> Option<String> {
    read_view(host).get("drawing").and_then(|d| d.get("stale")).and_then(Value::as_str).map(str::to_owned)
}

/// The last run's end: what it says of its inputs, and whether a control started it.
fn started_by_a_control(host: &Host) -> bool {
    let (_, ends) = host.ends(host.session(), 0);
    ends.last().expect("a run's end").get("control") == Some(&Value::Bool(true))
}

/// The same script for another orbit and another number, without a word of its text: each value of a control is the input of the
/// next run, and the drawing says so while it is of another one (rule 10).
#[test]
fn a_control_gives_the_next_run_its_input() {
    let (host, editor) = (Host::open("control"), Editor::new());
    install(&host, &editor, &table("look", "at", "orbit: Nat, n: Nat, k: Int", &["orbit", "n"]), ("look", "at"));
    let before = solve(&host);
    let told = controls(&host);
    let param = |name: &str, kind: &str, [least, most, value]: [&str; 3]| {
        format!(r#"{{"kind":"{kind}","least":{least},"most":{most},"name":"{name}","value":{value}}}"#)
    };
    let params = [
        param("orbit", "orbit", ["0", "34", "null"]),
        param("n", "number", ["0", "null", "0"]),
        param("k", "number", ["null", "null", "0"]),
    ];
    assert_eq!(told.get("params").unwrap().canonical(), format!("[{}]", params.join(",")));
    assert_eq!([told.get("held_back"), told.get("none"), told.get("ran")], [Some(&Value::Null); 3]);
    assert_eq!(hold(&host, LOOK, "[null,2,0]", true).unwrap_err(), "orbit is not set yet");
    assert_eq!(shown(&host), "orbit null, n 2, k 0", "what was set stays set");
    assert_eq!(hold(&host, LOOK, "[33,2,-4]", true), Ok(true));
    assert_eq!((run(&host, LOOK).as_str(), got(&host)), ("completed", vec!["33".to_owned(), "2".to_owned()]));
    assert_eq!(inputs(&host), r#"[["orbit",33],["n",2],["k",-4]]"#);
    assert!(started_by_a_control(&host));
    assert_eq!((stale(&host), controls(&host).get("ran").unwrap().canonical()), (None, "[33,2,-4]".to_owned()));
    // The drawing is of 33 until the run with 7 has ended.
    assert_eq!(hold(&host, LOOK, "[7,2,-4]", false), Ok(false));
    assert_eq!(stale(&host).as_deref(), Some("it is of orbit 33, and the controls show another value"));
    assert_eq!(hold(&host, LOOK, "[7,2,-4]", true), Ok(true));
    let (_, job) = host.invoke(LOOK);
    assert!(stale(&host).is_some(), "job {job} has not drawn yet");
    assert_eq!(field(&host.ran().0, "status"), "completed");
    assert_eq!((stale(&host), got(&host)), (None, vec!["7".to_owned(), "2".to_owned()]));
    // Its own key takes what the controls show and asks for nothing.
    assert_eq!((run(&host, LOOK).as_str(), got(&host)[0].as_str()), ("completed", "7"));
    assert!(!started_by_a_control(&host));
    // A new version keeps the values of the parameters that it still has.
    install(&host, &editor, &table("look", "at", "n: Nat, orbit: Nat, piece: Nat", &["n"]), ("look", "at"));
    assert_eq!(shown(&host), "n 2, orbit 7, piece null");
    assert_eq!(solve(&host), before);
}

/// Rule 9: only what reads is run by a control. A script that proposes a word, returns one or stages a change of the shell keeps
/// the values for its own key, and no job begins.
#[test]
fn a_control_never_runs_what_does_more_than_read() {
    let (host, editor) = (Host::open("control-reads"), Editor::new());
    let propose = "edition \"6cs-1\";\nmodule look requires [];\n\nexport command at(piece: Nat) -> Text effects [preview] {\n    \
                   let r = propose(word[1, 3], target(\"operation.preview\"));\n    return receipt_id(r);\n}\n";
    for source in [WORD, propose] {
        install(&host, &editor, source, ("look", "at"));
        let before = (solve(&host), host.files(), host.preview().canonical());
        let why = "it does more than read, so only its own key or button runs it";
        assert_eq!(controls(&host).get("held_back").and_then(Value::as_str), Some(why), "{source}");
        assert_eq!(hold(&host, LOOK, "[7]", true).unwrap_err(), why);
        assert_eq!(shown(&host), "piece 7");
        assert_eq!((solve(&host), host.files(), host.preview().canonical()), before);
        assert_eq!(run(&host, LOOK), "completed", "its own key takes the value");
        assert_eq!((field(&host.programs().1, "state"), inputs(&host).as_str()), ("preview", r#"[["piece",7]]"#));
    }
}

/// Rule 9 where the check cannot say it: a script that draws for one number and stages a change of the shell for another one.
#[test]
fn a_run_by_a_control_leaves_nothing_but_a_drawing() {
    let (host, editor) = (Host::open("control-guard"), Editor::new());
    let drawn = table("look", "at", "n: Nat", &["n"]);
    let (head, body) = drawn.split_once("{\n").expect("a body");
    let drawing = body.trim_start().strip_prefix("return ").and_then(|body| body.split_once(";\n}")).expect("a view").0;
    let both = format!(
        "{head}{{\n    return match exact_eq(n, 0) {{\n        true => {drawing};\n        \
         _ => publish_view(record {{ op = \"key_defaults\", version = 1 }});\n    }};\n}}\n"
    );
    install(&host, &editor, &both, ("look", "at"));
    assert_eq!(hold(&host, LOOK, "[0]", true), Ok(true));
    assert_eq!((run(&host, LOOK).as_str(), got(&host)), ("completed", vec!["0".to_owned()]));
    let files = host.files();
    assert_eq!(hold(&host, LOOK, "[1]", true), Ok(true));
    assert_eq!(run(&host, LOOK), "failed");
    let (ran, result) = host.programs();
    assert!(field(&ran, "detail").contains("its own key or button runs it"), "{}", ran.canonical());
    assert!(result.get("customisation").is_none_or(|staged| *staged == Value::Null), "{}", result.canonical());
    assert_eq!(host.files(), files);
    // Its own key does what it did before there were controls.
    assert_eq!(run(&host, LOOK), "completed");
    assert!(result_stages(&host));
}

fn result_stages(host: &Host) -> bool {
    host.programs().1.get("customisation").is_some_and(|staged| *staged != Value::Null)
}

/// Rule 9: one run at a time. While one is on its way the values wait, and the run that is on its way has its own.
#[test]
fn a_control_starts_no_second_run() {
    let (host, editor) = (Host::open("control-one"), Editor::new());
    install(&host, &editor, &table("look", "at", "n: Nat", &["n"]), ("look", "at"));
    assert_eq!(hold(&host, LOOK, "[1]", true), Ok(true));
    assert_eq!(hold(&host, LOOK, "[2]", true).unwrap_err(), "later: a run of this program is on its way");
    host.invoke(LOOK);
    assert_eq!(hold(&host, LOOK, "[3]", true).unwrap_err(), "later: a run of this program is on its way");
    assert_eq!(field(&host.ran().0, "status"), "completed");
    assert_eq!(
        (got(&host), inputs(&host), shown(&host)),
        (vec!["1".to_owned()], r#"[["n",1]]"#.to_owned(), "n 3".to_owned())
    );
    assert_eq!(stale(&host).as_deref(), Some("it is of n 1, and the controls show another value"));
    assert_eq!(hold(&host, LOOK, "[3]", true), Ok(true));
    // A run that the window could not start takes its inputs with it, and the control keeps the value.
    leave(&host, 0, 0);
    assert_eq!((asks(&host), shown(&host)), (None, "n 3".to_owned()));
    assert_eq!(hold(&host, LOOK, "[3]", true), Ok(true));
    assert_eq!((run(&host, LOOK).as_str(), got(&host), stale(&host)), ("completed", vec!["3".to_owned()], None));
}

/// Rule 11.
#[test]
fn a_control_holds_only_what_its_parameter_can_be() {
    let (host, editor) = (Host::open("control-bounds"), Editor::new());
    let params = "orbit: Nat, cell: Nat, piece: Nat, n: Nat, k: Int, cap: Nat";
    install(&host, &editor, &table("look", "at", params, &["cap"]), ("look", "at"));
    let first = shown(&host);
    for values in [
        "[35,0,0,0,0,0]",
        "[-1,0,0,0,0,0]",
        "[0,600,0,0,0,0]",
        "[0,0,177120,0,0,0]",
        "[0,0,-1,0,0,0]",
        "[0,0,0,-1,0,0]",
        "[0,0,0,0,0,600]",
        "[0,0,0,0,0]",
        "[0,0,0,0,0,0,0]",
        "[]",
    ] {
        assert_eq!(hold(&host, LOOK, values, true).unwrap_err(), "these are no inputs of look.at", "{values}");
        assert_eq!(shown(&host), first, "{values}");
    }
    for values in ["7", "[\"7\",0,0,0,0,0]", "[1.5,0,0,0,0,0]", "", "[0"] {
        assert!(hold(&host, LOOK, values, false).unwrap_err().contains("no JSON array of whole numbers"), "{values}");
    }
    assert_eq!(hold(&host, LOOK, "[34,599,177119,9000000000,-5,1]", true), Ok(true));
    assert_eq!((run(&host, LOOK).as_str(), got(&host)), ("completed", vec!["1".to_owned()]));
    assert!(inputs(&host).contains(r#"["n",9000000000],["k",-5]"#), "{}", inputs(&host));
    assert!(hold(&host, "tool.look.other", "[]", false).unwrap_err().contains("not active"));
}

/// A cell is clicked for its control, and nothing runs by the click. The click after it gives nothing more. A piece that is typed ends
/// the wait of the script's own start.
#[test]
fn a_click_fills_one_control() {
    let (host, editor) = (Host::open("control-click"), Editor::new());
    install(&host, &editor, &table("look", "at", "n: Nat, cell: Nat, piece: Nat", &["cell", "piece"]), ("look", "at"));
    assert!(pick(&host, LOOK, 0).is_err() && pick(&host, LOOK, 3).is_err(), "a number is not clicked");
    let ended = host.ends(host.session(), 0).1.len();
    pick(&host, LOOK, 1).unwrap();
    let (number, wanted) = asks(&host).unwrap();
    assert_eq!(wanted, "tool.look.at cell cell");
    assert!(give(&host, number, 259_800).is_err(), "there is no such sticker");
    assert_eq!(give(&host, number, 57 * 433 + 432), Ok(false), "nothing is to run");
    assert_eq!((asks(&host), shown(&host)), (None, "n 0, cell 57, piece null".to_owned()));
    assert!(give(&host, number, 3).is_err(), "one click");
    pick(&host, LOOK, 2).unwrap();
    assert_eq!(give(&host, asks(&host).unwrap().0, 4242), Ok(false));
    assert_eq!(host.ends(host.session(), 0).1.len(), ended, "a click for a control runs nothing");
    // The script's own start asks for nothing that a control has.
    assert_eq!((run(&host, LOOK).as_str(), got(&host)), ("completed", vec!["57".to_owned(), "4242".to_owned()]));
    install(&host, &editor, &table("look", "at", "cell: Nat, piece_b: Nat", &["cell", "piece_b"]), ("look", "at"));
    let number = waits(&host, LOOK);
    assert_eq!(asks(&host).unwrap().1, "tool.look.at piece_b piece", "the cell stands in its control");
    assert_eq!(hold(&host, LOOK, "[57,9]", true), Ok(true), "typed instead of clicked");
    assert!(give(&host, number, 3).is_err(), "the wait is over");
    assert_eq!((run(&host, LOOK).as_str(), got(&host)), ("completed", vec!["57".to_owned(), "9".to_owned()]));
}

/// A number that the solver types while the script waits for a click goes to the script, and the click still comes to it. Only a value
/// for what the wait asks takes its place.
#[test]
fn a_typed_number_ends_no_wait_for_a_click() {
    let (host, editor) = (Host::open("typed-beside"), Editor::new());
    install(&host, &editor, &table("look", "at", "n: Nat, piece: Nat, piece_b: Nat", &["n", "piece", "piece_b"]), ("look", "at"));
    let number = waits(&host, LOOK);
    assert_eq!(hold(&host, LOOK, "[12,null,null]", false), Ok(false));
    assert_eq!(asks(&host), Some((number, "tool.look.at piece piece".to_owned())), "the same wait");
    assert_eq!(give(&host, number, 5), Ok(false));
    // A run by a control that has not all its inputs is refused, and ends no wait either.
    assert_eq!(hold(&host, LOOK, "[13,null,null]", true).unwrap_err(), "piece is not set yet");
    let (number, wanted) = asks(&host).unwrap();
    assert_eq!(wanted, "tool.look.at piece_b piece");
    assert_eq!(give(&host, number, 7), Ok(true));
    let ran = (run(&host, LOOK), got(&host));
    assert_eq!(ran, ("completed".to_owned(), vec!["13".to_owned(), "5".to_owned(), "7".to_owned()]), "the newest number");
    // The same beside a control that waits for its click.
    pick(&host, LOOK, 1).unwrap();
    let number = asks(&host).unwrap().0;
    assert_eq!(hold(&host, LOOK, "[14,5,7]", false), Ok(false));
    assert_eq!(give(&host, number, 9), Ok(false));
    assert_eq!(shown(&host), "n 14, piece 9, piece_b 7");
    pick(&host, LOOK, 1).unwrap();
    assert_eq!(hold(&host, LOOK, "[14,8,7]", false), Ok(false));
    assert_eq!((asks(&host), shown(&host)), (None, "n 14, piece 8, piece_b 7".to_owned()), "typed instead of clicked");
}

/// With Jumble on nothing in the picture names a piece, and a number is a number.
#[test]
fn a_number_is_set_with_jumble_on_too() {
    let (host, editor) = (Host::open_puzzle("control-jumble", Puzzle::JumbleOn), Editor::new());
    let identity = host.answer_of_text().get("identity").expect("the open puzzle").clone();
    let modules = json::object([("identity", identity)]).canonical();
    // SAFETY: a live handle and readable bytes.
    let code = unsafe { c600_shell_editor::m6e_set_modules(editor.0, modules.as_ptr(), modules.len()) };
    assert_eq!(code, c600_shell_editor::M6E_OK, "{}", editor.error());
    install(&host, &editor, &table("look", "at", "n: Nat", &["n"]), ("look", "at"));
    assert_eq!(hold(&host, LOOK, "[5]", true), Ok(true));
    assert_eq!((run(&host, LOOK).as_str(), got(&host)), ("completed", vec!["5".to_owned()]));
    // The key runs it once more with the inputs of that run, whatever its control shows by now, as with Jumble off.
    assert_eq!(hold(&host, LOOK, "[6]", false), Ok(false));
    assert_eq!(again(&host, ""), Ok(LOOK.to_owned()));
    assert_eq!((run(&host, LOOK).as_str(), got(&host), inputs(&host).as_str()), ("completed", vec!["5".to_owned()], r#"[["n",5]]"#));
    install(&host, &editor, &look(), ("look", "at"));
    assert_eq!(pick(&host, LOOK, 0).unwrap_err(), "off while Jumble is on");
}

/// What the panel and the commit say of the inputs of the last result and of the open preview: `others` of `m6h_program_result`
/// and of `m6h_preview_state`.
fn others(host: &Host) -> [Option<String>; 2] {
    let words = |answer: Value| answer.get("others").and_then(Value::as_str).map(str::to_owned);
    // SAFETY: a live handle.
    host.ok(unsafe { m6h_program_result(host.host) }, "program result");
    [words(host.answer()), words(host.preview())]
}

const OF_3: &str = "it is of n 3, and the controls show another value";

/// An open preview stands when a control of its script is turned: both answers name what it is of from then on, until the control
/// shows that again. The result itself does not change, which the window would take for another end. A later run of another
/// script takes the result away and leaves the preview, which still says it.
#[test]
fn an_open_preview_says_of_which_inputs_it_is() {
    let (host, editor) = (Host::open("control-preview"), Editor::new());
    install(&host, &editor, &WORD.replace("piece: Nat", "n: Nat"), ("look", "at"));
    install(&host, &editor, &table("plot", "draw", "", &["7"]), ("plot", "draw"));
    assert_eq!(hold(&host, LOOK, "[3]", false), Ok(false));
    assert_eq!(run(&host, LOOK), "completed");
    let told = host.programs();
    assert_eq!((field(&told.1, "state"), others(&host)), ("preview", [None, None]));
    assert_eq!(hold(&host, LOOK, "[4]", false), Ok(false));
    assert_eq!(others(&host), [Some(OF_3.to_owned()), Some(OF_3.to_owned())]);
    assert_eq!(host.programs(), told, "a changed result would be another end to the window");
    assert_eq!(hold(&host, LOOK, "[3]", false), Ok(false));
    assert_eq!(others(&host), [None, None], "the control shows it again");
    assert_eq!(hold(&host, LOOK, "[4]", false), Ok(false));
    assert_eq!(run(&host, PLOT), "completed");
    assert_eq!(host.preview().get("preview"), told.1.get("preview"), "the preview is still open");
    assert_eq!(others(&host), [None, Some(OF_3.to_owned())]);
    // Another preview has nothing of that one's.
    host.invoke_with(
        "operation.preview.cancel",
        &format!("{{\"preview\":{}}}", told.1.get("preview").unwrap().canonical()),
    );
    assert_eq!(run(&host, LOOK), "completed");
    assert_eq!((field(&host.programs().1, "state"), others(&host)), ("preview", [None, None]));
}

/// What a script that reads has returned says it too, once no run of the new value is on its way: that one was let go, or it failed.
#[test]
fn a_returned_value_says_of_which_inputs_it_is() {
    let (host, editor) = (Host::open("control-value"), Editor::new());
    let value = "edition \"6cs-1\";\nmodule look requires [];\n\nexport command at(n: Nat) -> Nat effects [] {\n    return n;\n}\n";
    install(&host, &editor, value, ("look", "at"));
    assert_eq!(hold(&host, LOOK, "[3]", true), Ok(true));
    assert_eq!((run(&host, LOOK).as_str(), others(&host)), ("completed", [None, None]));
    assert_eq!(hold(&host, LOOK, "[9]", true), Ok(true));
    assert_eq!(others(&host), [None, None], "its run comes");
    leave(&host, 0, 0);
    assert_eq!(others(&host), [Some(OF_3.to_owned()), None], "it does not come any more");
    // One that fails for the new value.
    let drawn = table("look", "at", "n: Nat", &["n"]);
    let (head, body) = drawn.split_once("{\n").expect("a body");
    let drawing = body.trim_start().strip_prefix("return ").and_then(|body| body.split_once(";\n}")).expect("a view").0;
    let fails = format!("{head}{{\n    return match exact_eq(n, 9) {{\n        true => publish_view(\"none\");\n        _ => {drawing};\n    }};\n}}\n");
    install(&host, &editor, &fails, ("look", "at"));
    assert_eq!(hold(&host, LOOK, "[3]", true), Ok(true));
    assert_eq!((run(&host, LOOK).as_str(), others(&host)), ("completed", [None, None]));
    assert_eq!(hold(&host, LOOK, "[9]", true), Ok(true));
    assert_eq!((run(&host, LOOK).as_str(), others(&host)), ("failed", [Some(OF_3.to_owned()), None]));
}
