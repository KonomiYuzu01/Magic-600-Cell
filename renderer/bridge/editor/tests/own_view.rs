//! The solver's own views through the C interfaces (K2, V1): a program that the solver wrote draws, and the panel's calls
//! give what it drew. What must never happen has a test each:
//!
//! 1. a drawing of an older state, text or session given as the present one;
//! 2. a click that lands on a mark of another drawing;
//! 3. a part of the record that has no place in the drawing and is not named;
//! 4. a frame that waits for a run or for its layout;
//! 5. marks that stay after a reset, another session or the loss of the run's process;
//! 6. a view that changes the puzzle or stages a preview;
//! 7. marked rows that reach another run than the one they were given to, or one of an older drawing.
//!
//! The runs are the runtime's own process; the keys are synthetic and the frames a fake core's, so nothing here is Windows,
//! input or GPU evidence.

mod driver;

use std::path::Path;
use std::time::{Duration, Instant};

use c600_kernel::json::{self, Value};
use c600_shell_host::own_views::*;
use c600_shell_host::turns::Puzzle;
use c600_shell_host::*;
use driver::*;

const ROW: &str = "tool.plot.draw";

/// Two pieces, a row without an object, an incomplete row behind the second piece and a blocked row, with edges between
/// them.
const DRAW: &str = r#"edition "6cs-1";
module plot requires [];

export command draw() -> Unit effects [view] {
    return publish_view(record {
        cuts = list<Nat>(2), edges = list<List<Nat>>(list<Nat>(0, 1), list<Nat>(1, 2), list<Nat>(1, 3), list<Nat>(2, 4)),
        ink = list<Text>("text.dim", "tint.jumble.height.2"), kind = "piece", label = "name", layout = "xy",
        link = "piece", radii = list<Nat>(),
        rows = list<record { name: Text, piece: List<Nat>, status: Text, x: List<Nat> }>(
            record { name = "start", piece = list<Nat>(7), status = "admissible", x = list<Nat>(1) },
            record { name = "next", piece = list<Nat>(9), status = "admissible", x = list<Nat>(3) },
            record { name = "joint", piece = list<Nat>(), status = "admissible", x = list<Nat>(4) },
            record { name = "open", piece = list<Nat>(), status = "incomplete", x = list<Nat>() },
            record { name = "shut", piece = list<Nat>(), status = "blocked", x = list<Nat>() }
        ),
        size = "", status = "status", v = 1, value = "x", x = "x", y = "x"
    });
}
"#;

/// A table whose first cell is how many marked rows the run got and whose second is the first of them.
const MARKED: &str = r#"edition "6cs-1";
module plot requires [];

export command draw(marked: List<Nat>) -> Unit effects [view] {
    let first = match exact_less(0, length(marked)) {
        true => index(marked, 0);
        _ => 99;
    };
    return publish_view(record {
        cuts = list<Nat>(), edges = list<List<Nat>>(), ink = list<Text>(), kind = "none", label = "", layout = "table",
        link = "", radii = list<Nat>(),
        rows = list<record { first: Nat, marked: Nat }>(
            record { first = first, marked = length(marked) },
            record { first = 0, marked = 0 },
            record { first = 0, marked = 0 }
        ),
        size = "", status = "", v = 1, value = "", x = "", y = ""
    });
}
"#;

/// The most rows that a record may have, in a chain.
const MANY: &str = r#"edition "6cs-1";
module plot requires [];

export command draw() -> Unit effects [view] {
    let built = repeat(4096, record { next = 0, rows = list<record { n: Nat }>() },
        fn(s: record { next: Nat, rows: List<record { n: Nat }> }) -> record { next: Nat, rows: List<record { n: Nat }> } {
            return record { next = exact_add(s.next, 1), rows = push(s.rows, record { n = s.next }) };
        });
    return publish_view(record {
        cuts = list<Nat>(), edges = list<List<Nat>>(), ink = list<Text>(), kind = "none", label = "", layout = "xy",
        link = "", radii = list<Nat>(), rows = built.rows, size = "", status = "", v = 1, value = "", x = "n", y = "n"
    });
}
"#;

/// `DRAW`, but it also returns a word.
fn returning() -> String {
    let source = DRAW.replace("draw() -> Unit", "draw() -> Word");
    source
        .replace("    return publish_view(", "    let done = publish_view(")
        .replace("    });\n}", "    });\n    return word[1, 3];\n}")
}

/// Installs `source` as the solver's own program, with its row.
fn install(host: &Host, editor: &Editor, source: &str) -> String {
    let (document, program) = editor.program(source);
    host.text(&document);
    assert_eq!(host.set_program(&program), M6H_OK, "{}", host.error());
    let _ = host.register("plot", "draw", "draw", "");
    document
}

/// The number that says whether the panel has something to read, from `before`.
fn change(host: &Host, before: u64) -> u64 {
    let mut change = before;
    // SAFETY: a live handle and a writable number.
    host.ok(unsafe { m6h_own_view_status(host.host, &mut change) }, "status");
    change
}

fn read_view(host: &Host) -> Value {
    // SAFETY: a live handle.
    host.ok(unsafe { m6h_own_view_read(host.host) }, "read");
    host.answer()
}

/// The generation of the drawing that is shown.
fn generation(host: &Host) -> u64 {
    let view = read_view(host);
    let drawing = view.get("drawing").expect("a drawing or null");
    drawing.get("generation").and_then(Value::as_i64).unwrap_or_else(|| panic!("no drawing: {}", view.canonical()))
        as u64
}

fn stale(host: &Host) -> Option<String> {
    let view = read_view(host);
    view.get("drawing")?.get("stale")?.as_str().map(str::to_owned)
}

fn shows_nothing(host: &Host, what: &str) {
    assert_eq!(read_view(host).get("drawing"), Some(&Value::Null), "{what}");
}

fn drawing(host: &Host, generation: u64) -> Value {
    // SAFETY: a live handle.
    host.ok(unsafe { m6h_own_view_drawing(host.host, generation) }, "drawing");
    host.answer()
}

fn pick(host: &Host, generation: u64, row: u32) -> Result<Value, String> {
    // SAFETY: a live handle.
    let code = unsafe { m6h_own_view_pick(host.host, generation, row) };
    if code == M6H_OK {
        Ok(host.answer())
    } else {
        Err(host.error())
    }
}

fn mark(host: &Host, generation: u64, rows: &[u32]) -> Result<(), String> {
    // SAFETY: a live handle and readable numbers.
    let code = unsafe { m6h_own_view_input(host.host, generation, rows.as_ptr(), rows.len()) };
    if code == M6H_OK {
        Ok(())
    } else {
        Err(host.error())
    }
}

/// Runs the drawing program to its end: the run.
fn run(host: &Host) -> Value {
    let (receipt, _) = host.invoke(ROW);
    assert_eq!(status(&receipt), "running", "{}", receipt.canonical());
    host.ran().0
}

/// Runs it and gives the new drawing's generation.
fn draw(host: &Host) -> u64 {
    let run = run(host);
    assert_eq!(field(&run, "status"), "completed", "{}", run.canonical());
    generation(host)
}

fn json_of(text: &str) -> Value {
    json::parse(text.as_bytes()).unwrap()
}

/// Rules 3 and 6: every part of the record is a mark, an edge or named as having no place; the run writes nothing, and
/// neither the state nor a preview comes of it. A mark says what the record has of its row and where the program drew it.
#[test]
fn a_program_draws_every_part_of_its_record_and_nothing_else() {
    let (host, editor) = (Host::open("draw"), Editor::new());
    shows_nothing(&host, "before the first run");
    install(&host, &editor, DRAW);
    let (state, files) = (host.digest(), host.files());
    let before = change(&host, 0);
    let made = draw(&host);
    assert_ne!(change(&host, 0), before);
    let view = drawing(&host, made);
    let marks = view.get("marks").and_then(Value::as_array).unwrap();
    let marks: Vec<_> = marks
        .iter()
        .map(|mark| {
            let mark = mark.as_array().unwrap();
            Value::Array([0, 4, 5, 6, 7].map(|at| mark[at].clone()).to_vec()).canonical()
        })
        .collect();
    let expected = [
        r#"[0,"text.dim","admissible",null,"start"]"#,
        r#"[1,"tint.jumble.height.2","admissible",null,"next"]"#,
        r#"[2,"tint.jumble.height.2","admissible",null,"joint"]"#,
        r#"[3,null,"incomplete",1,"open"]"#,
    ];
    assert_eq!(marks, expected);
    for (key, expected) in [
        ("rows", "5"),
        ("edges", "[[0,1],[1,2],[1,3]]"),
        ("unplaced_rows", r#"[[4,"blocked","shut"]]"#),
        ("unplaced_edges", "[[2,4]]"),
        ("coverage", r#"{"incomplete":1,"stated":null}"#),
        ("author", r#""own""#),
    ] {
        assert_eq!(view.get(key), Some(&json_of(expected)), "{key}");
    }
    let picked = pick(&host, made, 1).unwrap();
    assert_eq!(picked.get("target"), Some(&json_of(r#"{"id":9,"kind":"piece"}"#)));
    let source = picked.get("source").unwrap();
    // The runtime's process does not say which call published, so the place is the entry's declaration, and is called so.
    assert_eq!((source.get("line"), field(&picked, "attribution")), (Some(&Value::Int(4)), "declaration"));
    assert_eq!(field(source, "text"), "export command draw() -> Unit effects [view] {");
    assert_eq!(pick(&host, made, 2).unwrap().get("target"), Some(&json_of(r#"{"id":2,"kind":"row"}"#)));
    assert_eq!(pick(&host, made, 5).unwrap_err(), "the drawing has no row 5");
    assert_eq!((host.digest(), host.files()), (state, files), "a view writes nothing");
    assert_eq!(host.commit(), M6H_PRESS_NONE, "there is no preview");
}

/// Rule 1: the first change of what the drawing stands on makes it out of date in words, for good; and its number says so.
#[test]
fn a_drawing_is_out_of_date_from_the_first_change_on() {
    let (host, editor) = (Host::open("old"), Editor::new());
    let document = install(&host, &editor, DRAW);
    let turn = || assert_eq!(host.press("KeyJ").press, M6H_PRESS_COMMITTED);
    let back = || {
        host.changed();
        host.text(&document);
    };
    let cases: [(&str, &dyn Fn()); 2] = [("state", &turn), ("document", &back)];
    for (what, changes) in cases {
        let made = draw(&host);
        assert_eq!(stale(&host), None, "{what}");
        let before = change(&host, 0);
        changes();
        host.present();
        let words = format!("the {what} changed after the run started, so its result is void");
        assert_eq!(stale(&host), Some(words.clone()));
        assert_ne!(change(&host, 0), before, "{what}: the panel learns of it");
        assert_eq!(pick(&host, made, 0).unwrap().get("stale"), Some(&Value::String(words.clone())));
        // An undo brings the old state back, and the drawing stays out of date.
        host.press(UNDO_KEY);
        host.present();
        assert_eq!(stale(&host).is_none_or(|now| now == words), true);
        assert!(stale(&host).is_some() || read_view(&host).get("drawing") == Some(&Value::Null));
    }
}

/// Rule 2: a mark is named by its drawing, so a click on a drawing that was replaced reaches nothing of the new one.
#[test]
fn a_click_on_a_replaced_drawing_lands_on_no_mark() {
    let (host, editor) = (Host::open("click"), Editor::new());
    install(&host, &editor, DRAW);
    let first = draw(&host);
    let second = draw(&host);
    assert_ne!(first, second);
    assert!(pick(&host, second, 0).is_ok());
    assert_eq!(pick(&host, first, 0).unwrap_err(), "that drawing is no longer shown");
    // SAFETY: a live handle.
    assert_eq!(unsafe { m6h_own_view_drawing(host.host, first) }, M6H_E_HOST);
}

/// Rule 5: no mark stays in another session, and no number of the earlier one comes back.
#[test]
fn a_drawing_ends_with_its_session() {
    let (host, editor) = (Host::open("one"), Editor::new());
    install(&host, &editor, DRAW);
    let made = draw(&host);
    let before = change(&host, 0);
    host.retire();
    assert_eq!(change(&host, 7), 0, "no session, no view");
    host.switch("two", Puzzle::JumbleOff);
    assert!(change(&host, 0) > before);
    shows_nothing(&host, "another session");
    assert!(pick(&host, made, 0).is_err());
}

/// Rule 5: a reset takes the marks away, whatever the drawing was of; so does the loss of the run's process, and a run of
/// the program that fails.
#[test]
fn a_reset_and_a_lost_process_take_the_marks_away() {
    let folder = fresh("own-view-reset");
    let menu = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../research/jumbling/fixtures/wj-I_a.json");
    let text = |text: &str| Value::String(text.to_owned());
    let (host, editor) = (Host::start(), Editor::new());
    let confirm = || ("confirm", Value::Bool(true));
    let args = [("session", text(&folder)), ("menu", text(menu.to_str().unwrap())), confirm()];
    let solve = host.solve("session.new", json::object(args));
    install(&host, &editor, DRAW);
    for turned in [false, true] {
        if turned {
            assert_eq!(host.press("KeyJ").press, M6H_PRESS_COMMITTED);
        }
        draw(&host);
        host.solve("session.reset", json::object([("session", solve.get("session").unwrap().clone()), confirm()]));
        host.present();
        shows_nothing(&host, "after a reset");
    }
    draw(&host);
    let (_, program) = editor.program(DRAW);
    assert_eq!(host.set_program_at(&program, &format!("{folder}/none.exe")), M6H_OK, "{}", host.error());
    let lost = run(&host);
    assert_eq!((field(&lost, "status"), field(&lost, "code")), ("failed", "KN7:resource_limit.runtime_lost"));
    shows_nothing(&host, "after the loss of the process");
}

/// Rule 6: a program that draws and does something else is refused as a whole, and so is a second drawing in one run and a
/// record that is no view, each in words.
#[test]
fn a_run_that_draws_does_nothing_else() {
    let (host, editor) = (Host::open("alone"), Editor::new());
    let twice = DRAW.replace("    return publish_view(", "    let one = publish_view(");
    let body = &DRAW[DRAW.find("    return publish_view(").unwrap()..];
    let twice = twice.replace("    });\n}\n", &format!("    }});\n{body}"));
    let refusals = [
        (returning(), "LG3:capability.not_granted", "a program that draws does nothing else"),
        (twice, "", "this one published a second"),
        (DRAW.replace("layout = \"xy\"", "layout = \"pie\""), "m6h:view.refused", "unknown layout `pie`"),
        (DRAW.replace("text.dim", "no.token"), "m6h:view.refused", "no.token"),
    ];
    let state = host.digest();
    for (source, code, why) in refusals {
        install(&host, &editor, DRAW);
        draw(&host);
        install(&host, &editor, &source);
        let run = run(&host);
        assert_eq!(field(&run, "status"), "failed", "{why}: {}", run.canonical());
        assert!(field(&run, "detail").contains(why) && field(&run, "code").contains(code), "{}", run.canonical());
        shows_nothing(&host, why);
        assert_eq!(host.commit(), M6H_PRESS_NONE, "{why}: no preview");
        assert_eq!(host.digest(), state, "{why}");
    }
}

/// Rule 4: while a program computes and while its drawing is built, no call of a frame waits for it; and a stop ends it and
/// leaves the drawing before it.
#[test]
fn no_frame_waits_for_a_drawing_and_a_stop_ends_it() {
    let (host, editor) = (Host::open("many"), Editor::new());
    install(&host, &editor, MANY);
    let (receipt, job) = host.invoke(ROW);
    assert_eq!(status(&receipt), "running");
    let (mut longest, mut frames, begun) = (Duration::ZERO, 0u32, Instant::now());
    loop {
        let one = Instant::now();
        // SAFETY: a live handle and a writable number.
        host.ok(unsafe { m6h_pump(host.host) }, "pump");
        change(&host, 0);
        longest = longest.max(one.elapsed());
        frames += 1;
        if read_view(&host)
            .get("run")
            .is_some_and(|run| run.get("job") == Some(&Value::Int(job as i64)) && field(run, "status") != "running")
        {
            break;
        }
        assert!(begun.elapsed() < Duration::from_secs(120));
        std::thread::sleep(Duration::from_millis(1));
    }
    let (whole, made) = (begun.elapsed(), generation(&host));
    println!("a drawing of 4,096 rows: {whole:?} in {frames} pumps, the longest {longest:?}");
    assert!(longest < whole / 4, "a frame waited: {longest:?} of {whole:?}");
    assert_eq!(drawing(&host, made).get("marks").and_then(Value::as_array).unwrap().len(), 4096);
    let (_, job) = host.invoke(ROW);
    // SAFETY: a live handle.
    host.ok(unsafe { m6h_pump(host.host) }, "pump");
    assert!(host.cancel(job));
    let run = host.ran().0;
    assert_eq!(field(&run, "status"), "cancelled", "{}", run.canonical());
    assert_eq!((generation(&host), stale(&host)), (made, None), "the drawing before it");
}

/// Rule 7: the marked rows reach the run that they were given to, in the order of the marks, and no other one; and none when
/// their drawing is out of date or replaced.
#[test]
fn marked_rows_reach_the_run_they_were_given_to_only() {
    let (host, editor) = (Host::open("marked"), Editor::new());
    let got = |made: u64| {
        let view = drawing(&host, made);
        view.get("cells").and_then(Value::as_array).unwrap()[0].as_array().unwrap()[2].canonical()
    };
    let ran = |status: &str| {
        let ran = host.ran().0;
        assert_eq!(field(&ran, "status"), status, "{}", ran.canonical());
        ran.get("detail").map(Value::canonical).unwrap_or_default()
    };
    install(&host, &editor, MARKED);
    let first = draw(&host);
    assert_eq!(got(first), r#"["99","0"]"#, "no rows were marked");
    assert_eq!(read_view(&host).get("drawing").and_then(|d| d.get("takes")), Some(&Value::String("marked".to_owned())));
    for wrong in [&[3][..], &[1, 1][..]] {
        assert_eq!(mark(&host, first, wrong).unwrap_err(), "the marked rows are not rows of the drawing, each once");
    }
    mark(&host, first, &[2, 0]).unwrap();
    host.invoke(ROW);
    assert_eq!(mark(&host, first, &[1]).unwrap_err(), "a run of this program is on its way");
    ran("completed");
    let second = generation(&host);
    assert_eq!(got(second), r#"["2","2"]"#);
    // A run that was stopped keeps its rows to itself: the first one here has begun, the second still waits for its end.
    for _ in 0..2 {
        mark(&host, second, &[1]).unwrap();
        let (_, job) = host.invoke(ROW);
        assert!(host.cancel(job));
    }
    host.present();
    let third = draw(&host);
    assert_eq!(got(third), r#"["99","0"]"#, "the rows of a stopped run reach no other");
    assert_eq!(mark(&host, second, &[0]).unwrap_err(), "that drawing is no longer shown");
    // Rows whose run was refused are forgotten by their caller.
    mark(&host, third, &[1]).unwrap();
    mark(&host, third, &[]).unwrap();
    let third = draw(&host);
    assert_eq!(got(third), r#"["99","0"]"#);
    // The state changes between the mark and the run.
    mark(&host, third, &[1]).unwrap();
    assert_eq!(host.press("KeyJ").press, M6H_PRESS_COMMITTED);
    host.invoke(ROW);
    assert!(ran("failed").contains("the state changed"));
    let fourth = draw(&host);
    assert_eq!(got(fourth), r#"["99","0"]"#, "rows of an older state reach no run");
    // A second turn solves the puzzle, which takes the drawing away; the third makes the next one out of date.
    assert_eq!(host.press("KeyJ").press, M6H_PRESS_COMMITTED);
    host.present();
    assert_eq!(mark(&host, fourth, &[1]).unwrap_err(), "that drawing is no longer shown");
    let fifth = draw(&host);
    assert_eq!(host.press("KeyJ").press, M6H_PRESS_COMMITTED);
    host.present();
    let old = mark(&host, fifth, &[1]).unwrap_err();
    assert!(old.contains("out of date: the state changed"), "{old}");
    install(&host, &editor, DRAW);
    let plain = draw(&host);
    assert_eq!(mark(&host, plain, &[0]).unwrap_err(), "this program takes no marked rows");
}

/// While a batch of keys holds the session, the frame's question changes nothing and waits for nothing.
#[test]
fn the_frames_question_does_not_wait_for_keys() {
    let (host, editor) = (Host::open("keys"), Editor::new());
    install(&host, &editor, DRAW);
    draw(&host);
    let known = change(&host, 0);
    let (chord, mut ticket) = ("KeyJ", 0u64);
    // SAFETY: a live handle, readable bytes and a writable ticket.
    host.ok(unsafe { m6h_key_post(host.host, chord.as_ptr(), chord.len(), 0, 0, M6H_NONE, 0, &mut ticket) }, "post");
    assert_eq!(change(&host, 12345), 12345, "the number stays while the keys hold the session");
    // SAFETY: a live handle.
    assert_eq!(unsafe { m6h_own_view_read(host.host) }, M6H_E_UNAVAILABLE);
    host.digest();
    host.present();
    assert_ne!(change(&host, known), known, "the turn made the drawing out of date");
    assert!(stale(&host).is_some_and(|why| why.contains("the state changed")));
}
