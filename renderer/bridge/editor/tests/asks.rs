//! What a script takes from the puzzle, through the C interfaces (K2): a parameter that is named for a piece, a place or an
//! orbit gets the one that the solver clicks, and one key runs the last script again. What must never happen has a test
//! each:
//!
//! 1. a click that fills another script, another text of it or another session than the one that showed that it waits;
//! 2. two scripts that wait at once;
//! 3. a click or the key that commits, or a click that starts a second run;
//! 4. a place that is not the one of the picture that was clicked;
//! 5. kept inputs that reach another program, another session or a text that asks for something else;
//! 6. a key that runs another script than the last one, or a second run beside the first;
//! 7. a wait that outlives its session, its program or the solver's word;
//! 8. a program of another author that gets a click.
//!
//! The runs are the runtime's own process; the clicks are calls, so nothing here is Windows, input or GPU evidence.

mod driver;

use c600_kernel::json::{self, Value};
use c600_shell_host::own_views::*;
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
    // A parameter with another name, type or company gets nothing, and the refusal says which ones do.
    for params in ["p: Nat", "piece: Nat, p: Nat", "piece: Bool"] {
        install(&host, &editor, &table("look", "at", params, &["3"]), ("look", "at"));
        let (receipt, _) = host.invoke(LOOK);
        assert_eq!(status(&receipt), "running", "{}", receipt.canonical());
        let ran = host.ran().0;
        assert_eq!((field(&ran, "status"), field(&ran, "code")), ("failed", "KN5:input.argument_form"), "{params}");
        assert!(field(&ran, "detail").contains("a number named piece, place or orbit"), "{}", ran.canonical());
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
    host.came(&document, "imported", "");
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
