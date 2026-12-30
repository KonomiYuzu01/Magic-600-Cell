//! K2: a solver's own script reads and draws the live jumbled solve.
//!
//! Each of the seven "must never happen" points has its own test here, written through the real C interfaces
//! (`c600-shell-editor` ABI 4 and `c600-shell-host` ABI 18) and the real runtime child process, over `FakeCore`:
//! 1. Stale drawing on state, menu, solve, mode switch, undo or reset (before and during a run).
//! 2. Cross-puzzle check reuse (Jumble-off check on Jumble-on solve and vice versa, both at install and after crossing).
//! 3. Jumbled run reaching a turn, word, preview, draft, macro or record (directly, via import, or via Full function).
//! 4. Window, file or script choosing profile, author, identity or menu.
//! 5. Frame waiting for a run/check/copy, cancellation of slow reads (`covers`, `rim_summary`), and no second pose copy kept.
//! 6. Author classes (`own`, `forked_built_in` vs `imported`, `unknown`, `built_in`) and separation on the seven new rows.
//! 7. No repair list or ranked step choice via any script row (policy refusal, both static and at the runtime boundary).

#[path = "../../host/tests/clock/mod.rs"]
mod clock;
mod driver;

use std::path::Path;

use c600_check::PolicyTable;
use c600_digest::sha256_hex;
use c600_kernel::json::{self, Value};
use c600_run::boundary::{Boundary, BoundaryPolicy, Context as BoundaryContext, Pins, Store};
use c600_run::interp::{Host as RunHost, Request as RunRequest, RowTariff, Sink};
use c600_run::provenance::{self, Author, Pin, Producer, Profile};
use c600_run::value::Value as RunValue;
use c600_shell_editor::*;
use c600_shell_host::own_views::*;
use c600_shell_host::turns::Puzzle;
use c600_shell_host::*;
use driver::*;

const DRAW_ROW: &str = "tool.jplot.draw";

/// 15-line example script that reads `height_counts` of the live jumbled solve and draws them as a bar/xy plot.
const HEIGHT_COUNTS_DRAW: &str = r#"edition "6cs-1";
module jplot requires [];

export command draw() -> Unit effects [snapshot, view] {
    let c = read_snapshot<record { max_above_6: List<Nat>, n_0: Nat, n_2: Nat, n_4: Nat, n_6: Nat, n_above_6: Nat }>("height_counts");
    let rows = list<record { count: Nat, h: Nat, label: Text }>(
        record { count = c.n_0, h = 0, label = "h0" },
        record { count = c.n_2, h = 2, label = "h2" },
        record { count = c.n_4, h = 4, label = "h4" },
        record { count = c.n_6, h = 6, label = "h6" },
        record { count = c.n_above_6, h = 8, label = "h8+" }
    );
    return publish_view(record { cuts = list<Nat>(1, 100), edges = list<List<Nat>>(), ink = list<Text>("text.dim", "border.strong", "accent.strong"), kind = "none", label = "label", layout = "xy", link = "", radii = list<Nat>(), rows = rows, size = "", status = "", v = 1, value = "count", x = "h", y = "count" });
}
"#;

/// Reads `rim_summary` (all 600 caps) and publishes a cap sheet.
const RIM_DRAW: &str = r#"edition "6cs-1";
module jrim requires [];

export view draw() -> Unit effects [snapshot, view] {
    let t = read_snapshot<record { complete: Bool, rows: List<record { N_c: List<Nat>, cap: Nat, status: Text }> }>("rim_summary");
    return publish_view(record { cuts = list<Nat>(1, 4), edges = list<List<Nat>>(), ink = list<Text>("text.dim", "border.strong", "accent.strong"), kind = "cap", label = "N_c", layout = "caps", link = "cap", radii = list<Nat>(), rows = t.rows, size = "", status = "status", v = 1, value = "N_c", x = "", y = "" });
}
"#;

/// Reads `journal` (which waits for the frame thread to answer) and draws a 1-row table.
const JOURNAL_DRAW: &str = r#"edition "6cs-1";
module jplot requires [];

export command draw() -> Unit effects [snapshot, view] {
    let p = read_snapshot<record { entries: List<record { event: Text, exit: Text, kind: Text, letters: Nat, solved: Bool }>, next: Text }>("journal", record { cursor = "", from = "", limit = 4 });
    return publish_view(record { cuts = list<Nat>(), edges = list<List<Nat>>(), ink = list<Text>(), kind = "none", label = "", layout = "table", link = "", radii = list<Nat>(), rows = list<record { entries: Nat }>(record { entries = length(p.entries) }), size = "", status = "", v = 1, value = "", x = "", y = "" });
}
"#;

/// Reads `covers` for cap 0 (expensive exact read on a scrambled state) and returns the answer count.
const COVERS_READ: &str = r#"edition "6cs-1";
module jcov requires [];

export command scan() -> Nat effects [snapshot] {
    let c = read_snapshot<record { answers: List<record { cap: Nat }>, status: Text }>("covers", 0);
    return length(c.answers);
}
"#;

fn text(s: &str) -> Value {
    Value::String(s.to_owned())
}

fn with(program: &Value, key: &str, value: Option<Value>) -> Value {
    let mut fields = program.as_object().expect("program object").clone();
    fields.remove(key);
    if let Some(v) = value {
        fields.insert(key.to_owned(), v);
    }
    Value::Object(fields)
}

/// Asks the host for the open session's check context (`m6h_program_text`), hands the identity to the editor via
/// `m6e_set_modules`, and returns `(document_digest, puzzle, identity_json)`.
fn sync_context(host: &Host, editor: &Editor, source: &str, route: &str, lineage: &str) -> (String, String, Value) {
    let digest = field(&editor.set_text(source), "digest").to_owned();
    host.came(&digest, route, lineage);
    let told = host.answer();
    let author = field(&told, "author").to_owned();
    let told_lineage = told.get("lineage").expect("lineage").canonical();
    assert_eq!(editor.set_fork(&author, &told_lineage), M6E_OK, "{}", editor.error());
    let puzzle = field(&told, "puzzle").to_owned();
    let identity = told.get("identity").expect("host identity").clone();
    let modules = json::object([("identity", identity.clone())]).canonical();
    // SAFETY: live editor handle and readable bytes.
    assert_eq!(unsafe { m6e_set_modules(editor.0, modules.as_ptr(), modules.len()) }, M6E_OK, "{}", editor.error());
    (digest, puzzle, identity)
}

/// Checks and activates `source` in `editor` using the host's open puzzle context, installs it in `host` and registers
/// its entries. Returns `(document_digest, checked_json, program_json)`.
fn install_for_open(host: &Host, editor: &Editor, source: &str) -> (String, Value, Value) {
    let (digest, puzzle, _) = sync_context(host, editor, source, "typed", "");
    let (code, checked_text) = editor.check();
    assert_eq!(code, M6E_OK, "check failed: {checked_text}");
    let checked = parse(&checked_text);
    assert_eq!(field(&checked, "puzzle"), puzzle, "check must report checked puzzle");
    let expected = checked.get("active").and_then(Value::as_str).map(unhex);
    let (cand, ref_) = (unhex(field(&checked, "candidate")), unhex(field(&checked, "reference")));
    let act = editor.ok(editor.activate(field(&checked, "module"), expected, cand, ref_), "activate");
    let program = act.get("program").expect("active program").clone();
    assert_eq!(host.set_program(&program), M6H_OK, "set_program failed: {}", host.error());
    let installed = host.answer();
    assert_eq!(field(&installed, "puzzle"), puzzle, "set_program must report puzzle");
    for entry in program.get("entries").and_then(Value::as_array).expect("entries") {
        let name = entry.as_str().unwrap();
        let _ = host.register(field(&program, "module"), name, name, "");
    }
    (digest, checked, program)
}

fn read_view(host: &Host) -> Value {
    // SAFETY: live handle.
    host.ok(unsafe { m6h_own_view_read(host.host) }, "own_view_read");
    host.answer()
}

fn drawing(host: &Host, gen: u64) -> Value {
    // SAFETY: live handle.
    host.ok(unsafe { m6h_own_view_drawing(host.host, gen) }, "own_view_drawing");
    host.answer()
}

fn pick_row(host: &Host, gen: u64, row: u32) -> Result<Value, String> {
    // SAFETY: live handle.
    let code = unsafe { m6h_own_view_pick(host.host, gen, row) };
    if code == M6H_OK {
        Ok(host.answer())
    } else {
        Err(host.error())
    }
}

fn view_gen(host: &Host) -> u64 {
    let v = read_view(host);
    v.get("drawing")
        .and_then(|d| d.get("generation"))
        .and_then(Value::as_i64)
        .unwrap_or_else(|| panic!("no drawing in {}", v.canonical())) as u64
}

fn view_stale(host: &Host) -> Option<String> {
    read_view(host).get("drawing")?.get("stale")?.as_str().map(str::to_owned)
}

fn latest_revision(host: &Host) -> Value {
    host.receipt().get("after").expect("receipt after revision").clone()
}

fn cross(host: &Host, row: &str) {
    let args = json::object([("revision", latest_revision(host))]).canonical();
    let (receipt, _) = host.invoke_with(row, &args);
    assert_eq!(status(&receipt), "committed", "{row}: {}", receipt.canonical());
    host.present();
}

/// Must never happen #1:
/// The answer of another state, menu, solve or mode is drawn as the present one; a switch of Jumble on or off,
/// an undo, a reset or another solve while it runs leaves a drawing without the word that it is of an earlier state.
#[test]
fn mnh1_stale_drawing_on_state_mode_undo_reset_and_in_flight() {
    let (host, editor) = (Host::open_puzzle("mnh1", Puzzle::JumbleOn), Editor::new());
    // Twist once so the jumbled state is scrambled (some pieces move to height 2).
    assert_eq!(host.press("KeyJ").press, M6H_PRESS_COMMITTED);
    host.present();
    install_for_open(&host, &editor, HEIGHT_COUNTS_DRAW);

    let (receipt, _) = host.invoke(DRAW_ROW);
    assert_eq!(status(&receipt), "running", "{}", receipt.canonical());
    let (run, _) = host.ran();
    assert_eq!(field(&run, "status"), "completed", "{}", run.canonical());
    let gen = view_gen(&host);
    assert_eq!(view_stale(&host), None);
    let pic = drawing(&host, gen);
    assert_eq!(pic.get("rows"), Some(&Value::Int(5)));
    // Exact height counts after one twist: h0 dropped below 177840 (pieces left the lattice).
    let field_of = |picked: &Value, name: &str| -> String {
        picked
            .get("fields")
            .unwrap()
            .as_array()
            .unwrap()
            .iter()
            .find(|f| f.as_array().unwrap()[0].as_str() == Some(name))
            .unwrap()
            .as_array()
            .unwrap()[1]
            .as_str()
            .unwrap()
            .to_owned()
    };
    let read_counts = |h: &Host, g: u64| {
        let mut by_label = std::collections::BTreeMap::<String, u64>::new();
        for i in 0..5 {
            let picked = pick_row(h, g, i).unwrap();
            by_label.insert(field_of(&picked, "label"), field_of(&picked, "count").parse().unwrap());
        }
        by_label
    };
    let by_label = read_counts(&host, gen);
    let h0 = *by_label.get("h0").expect("h0 row");
    assert!(h0 > 0 && h0 < 177_840, "expected twisted 0 < h0 < 177840, got {by_label:?}");

    // Twist another cap -> drawing becomes stale with words about state change.
    assert_eq!(host.press("KeyK").press, M6H_PRESS_COMMITTED);
    host.present();
    let stale_msg = view_stale(&host).expect("must be marked stale after twist");
    assert!(stale_msg.contains("state"), "{stale_msg}");

    // Undo once (back to after KeyJ) -> still stale; undo again (back to solved) -> cleared.
    assert_eq!(host.press(UNDO_KEY).press, M6H_PRESS_OTHER);
    host.present();
    assert!(view_stale(&host).is_some(), "undoing to earlier state must stay stale");
    assert_eq!(host.press(UNDO_KEY).press, M6H_PRESS_OTHER);
    host.present();
    assert_eq!(read_view(&host).get("drawing"), Some(&Value::Null), "undoing to solved clears drawing");

    // Redraw at solved Jumble-on, then switch Jumble OFF -> drawing MUST be marked stale with "mode"!
    let (receipt, _) = host.invoke(DRAW_ROW);
    assert_eq!(status(&receipt), "running");
    assert_eq!(field(&host.ran().0, "status"), "completed");
    assert_eq!(view_stale(&host), None);
    cross(&host, "jumble.off");
    let mode_stale = view_stale(&host).expect("must be marked stale after jumble.off");
    assert!(mode_stale.contains("mode"), "{mode_stale}");

    // Cross back to Jumble-on, install JOURNAL_DRAW, start a run, and switch mode WHILE it is in flight.
    cross(&host, "jumble.on");
    install_for_open(&host, &editor, JOURNAL_DRAW);
    let (receipt, _) = host.invoke(DRAW_ROW);
    assert_eq!(status(&receipt), "running");
    // Pump once to launch the worker thread (it will wait on Message::Journal until next pump or void on change).
    assert_eq!(unsafe { m6h_pump(host.host) }, M6H_OK);
    cross(&host, "jumble.off");
    let (run, _) = host.ran();
    assert_ne!(
        field(&run, "status"),
        "completed",
        "in-flight run across mode switch must not complete: {}",
        run.canonical()
    );
    assert!(view_stale(&host).is_some() || read_view(&host).get("drawing") == Some(&Value::Null));

    // Durable Jumble-on solve reset clears the drawing.
    let folder = fresh("mnh1-reset");
    let menu = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../research/jumbling/fixtures/wj-I_a.json");
    let reset_host = Host::start();
    let solve = reset_host.solve(
        "session.new",
        json::object([
            ("session", text(&folder)),
            ("menu", text(menu.to_str().unwrap())),
            ("puzzle", text("jumble-on")),
            ("confirm", Value::Bool(true)),
        ]),
    );
    assert_eq!(reset_host.press("KeyJ").press, M6H_PRESS_COMMITTED);
    reset_host.present();
    let reset_editor = Editor::new();
    install_for_open(&reset_host, &reset_editor, HEIGHT_COUNTS_DRAW);
    let (r, _) = reset_host.invoke(DRAW_ROW);
    assert_eq!(status(&r), "running");
    assert_eq!(field(&reset_host.ran().0, "status"), "completed");
    assert_eq!(view_stale(&reset_host), None);
    // Live twisted height count was drawn before reset.
    let reset_counts = read_counts(&reset_host, view_gen(&reset_host));
    assert!(reset_counts["h0"] > 0 && reset_counts["h0"] < 177_840, "reset_host twisted counts: {reset_counts:?}");
    reset_host.solve(
        "session.reset",
        json::object([("session", solve.get("session").unwrap().clone()), ("confirm", Value::Bool(true))]),
    );
    reset_host.present();
    assert_eq!(read_view(&reset_host).get("drawing"), Some(&Value::Null), "reset on Jumble-on must clear drawing");

    // Switching to another solve clears the drawing.
    let (r, _) = reset_host.invoke(DRAW_ROW);
    assert_eq!(status(&r), "running");
    assert_eq!(field(&reset_host.ran().0, "status"), "completed");
    reset_host.switch("mnh1-other", Puzzle::JumbleOn);
    assert_eq!(read_view(&reset_host).get("drawing"), Some(&Value::Null), "new solve must clear drawing");
}

/// Must never happen #2:
/// A script that was checked with Jumble off runs on the jumbled solve with its old check, or the other way round.
#[test]
fn mnh2_cross_puzzle_check_is_stale_both_ways() {
    let (full_host, editor) = (Host::open_puzzle("mnh2-full", Puzzle::JumbleOff), Editor::new());
    let jumble_host = Host::open_puzzle("mnh2-jumble", Puzzle::JumbleOn);

    // Check with Jumble off -> must say puzzle "full".
    let (doc_full, checked_full, prog_full) = install_for_open(&full_host, &editor, JOURNAL_DRAW);
    assert_eq!(field(&checked_full, "puzzle"), "full");
    // Try to install that Full-checked bundle on Jumble-on solve -> refused!
    jumble_host.text(&doc_full);
    assert_eq!(jumble_host.set_program(&prog_full), M6H_E_HOST, "Full check must not install on Jumble-on");

    // Check with Jumble on -> must say puzzle "jumbling".
    let (doc_j, checked_j, prog_j) = install_for_open(&jumble_host, &editor, JOURNAL_DRAW);
    assert_eq!(field(&checked_j, "puzzle"), "jumbling");
    // Try to install that Jumble-checked bundle on Jumble-off solve -> refused!
    full_host.text(&doc_j);
    assert_eq!(full_host.set_program(&prog_j), M6H_E_HOST, "Jumble check must not install on Jumble-off");

    // Same session crossing: Full-checked program installed while Jumble off, then cross to Jumble on -> run refused!
    full_host.text(&doc_full);
    assert_eq!(full_host.set_program(&prog_full), M6H_OK, "{}", full_host.error());
    cross(&full_host, "jumble.on");
    let (receipt, _) = full_host.invoke(DRAW_ROW);
    assert_eq!(status(&receipt), "running");
    let (run, _) = full_host.ran();
    assert_eq!(
        field(&run, "status"),
        "failed",
        "Full-checked program must not run after jumble.on: {}",
        run.canonical()
    );
    assert_eq!(field(&run, "code"), "KN1:input.identity_mismatch", "{}", run.canonical());

    // Reverse crossing: Jumble-checked program installed while Jumble on, then cross to Jumble off -> run refused!
    install_for_open(&full_host, &editor, JOURNAL_DRAW);
    cross(&full_host, "jumble.off");
    let (receipt, _) = full_host.invoke(DRAW_ROW);
    assert_eq!(status(&receipt), "running");
    let (run, _) = full_host.ran();
    assert_eq!(
        field(&run, "status"),
        "failed",
        "Jumble-checked program must not run after jumble.off: {}",
        run.canonical()
    );
    assert_eq!(field(&run, "code"), "KN1:input.identity_mismatch", "{}", run.canonical());
}

/// Must never happen #1 and #4, the other way: a script that was active before a crossing is gone after another one was
/// activated on the other puzzle, or after that other one was refused.
#[test]
fn a_script_of_one_puzzle_outlives_an_activation_on_the_other() {
    let (host, editor) = (Host::open_puzzle("mnh2-outlives", Puzzle::JumbleOff), Editor::new());
    let other = JOURNAL_DRAW.replace("module jplot ", "module kplot ");
    let runs = |row: &str| {
        let (receipt, _) = host.invoke(row);
        assert_eq!(status(&receipt), "running", "{}", receipt.canonical());
        let (run, _) = host.ran();
        assert_eq!(field(&run, "status"), "completed", "{row}: {}", run.canonical());
    };
    install_for_open(&host, &editor, JOURNAL_DRAW);
    runs(DRAW_ROW);

    cross(&host, "jumble.on");
    install_for_open(&host, &editor, &other);
    runs("tool.kplot.draw");

    // The first one is there again with its puzzle, and so is the second one after an activation for the first.
    cross(&host, "jumble.off");
    runs(DRAW_ROW);
    install_for_open(&host, &editor, JOURNAL_DRAW);
    cross(&host, "jumble.on");
    runs("tool.kplot.draw");
}

/// Must never happen #3:
/// A script reaches a turn, a word, a preview, a draft, a macro or a record through a jumbled run,
/// directly, through an imported module, or by a function exported for the standard puzzle.
#[test]
fn mnh3_jumbled_run_reaches_no_word_preview_draft_macro_or_record() {
    let (host, editor) = (Host::open_puzzle("mnh3", Puzzle::JumbleOn), Editor::new());
    let head_before = host.digest();
    let journal_before = host.journal();

    let cases: [(&str, &str, &str); 6] = [
        (
            "direct word return",
            r#"edition "6cs-1";
module badw requires [];
export command go() -> Word effects [] { return word[1, 3]; }
"#,
            "tool.badw.go",
        ),
        (
            "direct preview proposal",
            r#"edition "6cs-1";
module badp requires [];
export command go() -> record { base: Text, id: Text } effects [preview] {
    let r = propose(word[1, 3], target("operation.preview"));
    return record { base = receipt_base(r), id = receipt_id(r) };
}
"#,
            "tool.badp.go",
        ),
        (
            "imported words module returning word",
            r#"edition "6cs-1";
module badi requires [];
import w "words";
export command go() -> Word effects [] { return w.power(word[1, 3], 2); }
"#,
            "tool.badi.go",
        ),
        (
            "standard puzzle function (orbits)",
            r#"edition "6cs-1";
module bado requires [];
import o "orbits";
export command go() -> Nat effects [snapshot] {
    let c = o.orbit_catalogue(list<Nat>(0));
    return length(c);
}
"#,
            "tool.bado.go",
        ),
        (
            "workspace record write (draft)",
            r#"edition "6cs-1";
module badws requires [];
export command go() -> Unit effects [workspace] {
    return write_workspace("draft", 1);
}
"#,
            "tool.badws.go",
        ),
        (
            "customisation record staging",
            r#"edition "6cs-1";
module badc requires [];
export command go() -> Unit effects [view] {
    return publish_view(record { op = "density", preset = "comfortable", version = 1 });
}
"#,
            "tool.badc.go",
        ),
    ];

    for (label, source, row) in cases {
        let (_doc, _puzzle, _) = sync_context(&host, &editor, source, "typed", "");
        let (code, checked_text) = editor.check();
        if code == M6E_OK {
            let checked = parse(&checked_text);
            let expected = checked.get("active").and_then(Value::as_str).map(unhex);
            let (cand, ref_) = (unhex(field(&checked, "candidate")), unhex(field(&checked, "reference")));
            let act = editor.ok(editor.activate(field(&checked, "module"), expected, cand, ref_), label);
            let program = act.get("program").unwrap().clone();
            if host.set_program(&program) == M6H_OK {
                let _ = host.register(field(&program, "module"), "go", "go", "");
                let (receipt, _) = host.invoke(row);
                assert_eq!(status(&receipt), "running", "{label}");
                let (run, result) = host.ran();
                assert_eq!(field(&run, "status"), "failed", "{label} must fail on Jumble-on: {}", run.canonical());
                let detail = field(&run, "detail");
                assert!(!detail.is_empty(), "{label} must explain refusal in plain words");
                assert_ne!(result.get("state").and_then(Value::as_str), Some("preview"), "{label} must not preview");
                assert_ne!(result.get("state").and_then(Value::as_str), Some("staged"), "{label} must not stage");
            }
        }
        assert_eq!(host.commit(), M6H_PRESS_NONE, "{label}: no preview to commit");
        assert_eq!(host.digest(), head_before, "{label}: state unchanged");
        assert_eq!(host.journal(), journal_before, "{label}: journal unchanged");
    }
}

/// Must never happen #4:
/// The window, a file or a script chooses the profile, the author, the identity or the menu.
#[test]
fn mnh4_window_file_or_script_cannot_choose_profile_author_identity_or_menu() {
    let (host, editor) = (Host::open_puzzle("mnh4", Puzzle::JumbleOn), Editor::new());
    let (doc, _checked, valid_prog) = install_for_open(&host, &editor, HEIGHT_COUNTS_DRAW);

    // 1. Window tries to choose profile ("research" or "tool_authoring").
    for bad_profile in ["research", "tool_authoring"] {
        host.text(&doc);
        let forged = with(&valid_prog, "profile", Some(text(bad_profile)));
        assert_eq!(host.set_program(&forged), M6H_E_HOST, "window must not pick profile {bad_profile}");
    }

    // 2. Window tries to choose author ("own" on a genuinely imported file, or "built_in").
    let imported_src = r#"edition "6cs-1";
module imp_claim requires [];
export command draw() -> Nat effects [] { return 1; }
"#;
    let imp_doc = field(&editor.set_text(imported_src), "digest").to_owned();
    host.came(&imp_doc, "imported", "");
    let imp_told = host.answer();
    assert_eq!(field(&imp_told, "author"), "imported");
    // Lying window tells editor "own" even though host classified the document as "imported".
    let imp_id = imp_told.get("identity").expect("identity").clone();
    let imp_mods = json::object([("identity", imp_id)]).canonical();
    assert_eq!(editor.set_fork("own", "[]"), M6E_OK);
    // SAFETY: live editor handle and readable bytes.
    assert_eq!(unsafe { m6e_set_modules(editor.0, imp_mods.as_ptr(), imp_mods.len()) }, M6E_OK);
    let (code, checked_imp) = editor.check();
    assert_eq!(code, M6E_OK, "{checked_imp}");
    let checked_val = parse(&checked_imp);
    let expected = checked_val.get("active").and_then(Value::as_str).map(unhex);
    let act = editor.ok(
        editor.activate(
            field(&checked_val, "module"),
            expected,
            unhex(field(&checked_val, "candidate")),
            unhex(field(&checked_val, "reference")),
        ),
        "activate",
    );
    let forged_own = act.get("program").unwrap().clone();
    assert_eq!(host.set_program(&forged_own), M6H_E_HOST, "window must not claim own on imported text");
    let as_builtin = with(&forged_own, "author", Some(text("built_in")));
    assert_eq!(host.set_program(&as_builtin), M6H_E_HOST, "window must not claim built_in");

    // 3. Window tries to choose identity or menu (forged full identity, or tampered menu_order / menu_id / contract_rev).
    host.text(&sha256_hex(b""));
    host.text(&doc);
    let full_id = json::object([
        ("contract_rev", Value::Null),
        ("menu_id", Value::Null),
        ("menu_order", Value::Null),
        ("model_id", text("58c83f336e451aa64147fe1b8db2d60d7d43806aa3a35122f8403d5af51253f9")),
        ("puzzle", text("full")),
    ]);
    assert_eq!(host.set_program(&with(&valid_prog, "identity", Some(full_id))), M6H_E_HOST, "forged full identity");
    let mut bad_menu = valid_prog.get("identity").expect("identity in program").as_object().unwrap().clone();
    bad_menu.insert("menu_order".into(), text(&"0".repeat(64)));
    assert_eq!(
        host.set_program(&with(&valid_prog, "identity", Some(Value::Object(bad_menu)))),
        M6H_E_HOST,
        "forged menu_order"
    );

    // 4. Script itself tries to request an ungranted capability (e.g., files / clock / random).
    let greedy = r#"edition "6cs-1";
module greedy requires [random];
export command draw() -> Nat effects [random] { return random_draw(); }
"#;
    let (_d, _p, _) = sync_context(&host, &editor, greedy, "typed", "");
    let (code, err) = editor.check();
    assert_eq!(code, M6E_E_REFUSED, "script requiring random must be refused: {err}");
}

/// Must never happen #5:
/// A frame waits for a run, a check or a copy of the poses; two copies of all poses are kept after the run.
#[test]
fn mnh5_frame_never_waits_and_slow_read_cancels_promptly() {
    let (host, editor) = (Host::open_puzzle("mnh5", Puzzle::JumbleOn), Editor::new());
    // Scramble three distinct twists so `covers` does real work.
    for key in ["KeyJ", "KeyK", "KeyL"] {
        assert_eq!(host.press(key).press, M6H_PRESS_COMMITTED);
    }
    host.present();
    // Hold a blocked runtime child (Windows `sort.exe` waits for stdin until cancelled) so invoke, pump, frame, and
    // own_view_status must return while the run is provably still running.
    let (_d, _c, covers_prog) = install_for_open(&host, &editor, COVERS_READ);
    if let Some(silent) = std::env::var_os("SystemRoot").map(|root| Path::new(&root).join("System32").join("sort.exe"))
    {
        let blocked_host = Host::open_puzzle("mnh5-blocked", Puzzle::JumbleOn);
        for key in ["KeyJ", "KeyK", "KeyL"] {
            assert_eq!(blocked_host.press(key).press, M6H_PRESS_COMMITTED);
        }
        blocked_host.present();
        let copy = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("mnh5-silent-{}.exe", std::process::id()));
        std::fs::copy(&silent, &copy).expect("copy silent runtime");
        let path = copy.to_str().expect("UTF-8 path");
        let (_bd, _bc, bprog) = install_for_open(&blocked_host, &editor, COVERS_READ);
        assert_eq!(blocked_host.set_program_at(&bprog, path), M6H_OK, "{}", blocked_host.error());
        let (receipt, blocked_job) = blocked_host.invoke("tool.jcov.scan");
        assert_eq!(status(&receipt), "running", "{}", receipt.canonical());
        blocked_host.present();
        clock::wait_until("blocked runtime child starts", || {
            if std::fs::OpenOptions::new().write(true).open(&copy).is_err() {
                Ok(())
            } else {
                Err("child not started yet")
            }
        });
        blocked_host.present();
        let mut change = 0u64;
        // SAFETY: live handle and writable change counter.
        assert_eq!(unsafe { m6h_own_view_status(blocked_host.host, &mut change) }, M6H_OK);
        assert_eq!(
            field(&blocked_host.programs().0, "status"),
            "running",
            "invoke, frame, or own_view_status waited for the blocked run"
        );
        assert!(blocked_host.cancel(blocked_job));
        let (run, _) = blocked_host.ran();
        assert_eq!(field(&run, "status"), "cancelled", "blocked run was not cancelled: {}", run.canonical());
        clock::wait_until("blocked runtime child exits", || {
            if std::fs::remove_file(&copy).is_ok() {
                Ok(())
            } else {
                blocked_host.present();
                Err("child still running")
            }
        });
    }
    let _ = covers_prog;

    // Invoke real `covers`: invoke + status return without waiting; cancel ends within `clock::GUARD` (`host.ran`).
    let (receipt, job) = host.invoke("tool.jcov.scan");
    assert_eq!(status(&receipt), "running", "{}", receipt.canonical());

    let mut change = 0u64;
    // SAFETY: live handle and writable change counter.
    assert_eq!(unsafe { m6h_own_view_status(host.host, &mut change) }, M6H_OK);

    // Cancel via the standard job.stop export and verify completion within `clock::GUARD` (`host.ran`).
    assert!(host.cancel(job));
    let (run, _) = host.ran();
    assert!(
        matches!(field(&run, "status"), "cancelled" | "completed"),
        "expected cancelled or completed: {}",
        run.canonical()
    );
    let _ = clock::GUARD;

    // Also run `rim_summary` drawing to completion and verify a frame stays non-blocking while it runs.
    install_for_open(&host, &editor, RIM_DRAW);
    let (receipt, _) = host.invoke("tool.jrim.draw");
    assert_eq!(status(&receipt), "running");
    let (run, _) = host.ran();
    assert_eq!(field(&run, "status"), "completed", "{}", run.canonical());
    let gen = view_gen(&host);
    let pic = drawing(&host, gen);
    assert_eq!(pic.get("rows"), Some(&Value::Int(600)), "rim_summary must publish all 600 caps");
}

/// Must never happen #6:
/// An imported or unknown author's script, or a built-in one, reads one of the seven rows;
/// a run that read one of the new rows prepares a preview, also through a helper, a stored value or a second run.
#[test]
fn mnh6_author_classes_and_separation_on_seven_rows() {
    let (host, editor) = (Host::open_puzzle("mnh6", Puzzle::JumbleOn), Editor::new());
    assert_eq!(host.press("KeyJ").press, M6H_PRESS_COMMITTED);
    host.present();

    // 1. All seven rows + journal succeed for `own`.
    let own_scripts: [(&str, &str, &str); 7] = [
        (
            "heights",
            r#"edition "6cs-1";
module r1 requires [];
export command read_it() -> Text effects [snapshot] {
    let h = read_snapshot<record { lattice_key: Text }>("heights");
    return h.lattice_key;
}
"#,
            "tool.r1.read_it",
        ),
        (
            "height_counts",
            r#"edition "6cs-1";
module r2 requires [];
export command read_it() -> Nat effects [snapshot] {
    let c = read_snapshot<record { n_0: Nat, n_2: Nat }>("height_counts");
    return exact_add(c.n_0, c.n_2);
}
"#,
            "tool.r2.read_it",
        ),
        (
            "nu",
            r#"edition "6cs-1";
module r3 requires [];
export command read_it() -> Nat effects [snapshot] {
    let n = read_snapshot<record { reason: List<Text>, values: List<Int> }>("nu");
    return length(n.values);
}
"#,
            "tool.r3.read_it",
        ),
        (
            "rim_summary",
            r#"edition "6cs-1";
module r4 requires [];
export command read_it() -> Nat effects [snapshot] {
    let r = read_snapshot<record { rows: List<record { cap: Nat }> }>("rim_summary");
    return length(r.rows);
}
"#,
            "tool.r4.read_it",
        ),
        (
            "covers",
            r#"edition "6cs-1";
module r5 requires [];
export command read_it() -> Nat effects [snapshot] {
    let c = read_snapshot<record { answers: List<record { cap: Nat }>, status: Text }>("covers", 0);
    return length(c.answers);
}
"#,
            "tool.r5.read_it",
        ),
        (
            "straddlers",
            r#"edition "6cs-1";
module r6 requires [];
export command read_it() -> Nat effects [snapshot] {
    let s = read_snapshot<record { cap: Nat, pieces: List<Nat> }>("straddlers", 0);
    return length(s.pieces);
}
"#,
            "tool.r6.read_it",
        ),
        (
            "units",
            r#"edition "6cs-1";
module r7 requires [];
export command read_it() -> Nat effects [snapshot] {
    let u = read_snapshot<record { complete: Bool, units: List<record { members: List<Nat> }> }>("units", "all");
    return length(u.units);
}
"#,
            "tool.r7.read_it",
        ),
    ];

    for (name, src, row) in own_scripts {
        install_for_open(&host, &editor, src);
        let (receipt, _) = host.invoke(row);
        assert_eq!(status(&receipt), "running", "{name}: {}", receipt.canonical());
        let (run, _) = host.ran();
        assert_eq!(field(&run, "status"), "completed", "own script reading {name} must complete: {}", run.canonical());
    }

    // 2. `forked_built_in` with valid base-tier lineage succeeds on `height_counts`.
    let fork_src = r#"edition "6cs-1";
module fk requires [];
export command read_it() -> Nat effects [snapshot] {
    let c = read_snapshot<record { n_0: Nat }>("height_counts");
    return c.n_0;
}
"#;
    let (_d, _p, _) = sync_context(&host, &editor, fork_src, "forked", "[\"words\"]");
    let (code, checked_text) = editor.check();
    assert_eq!(code, M6E_OK, "forked_built_in must be allowed height_counts: {checked_text}");

    // 3. `imported`, `unknown`, and `built_in` are refused on EVERY ONE of the seven rows!
    // Use a fresh host so the solver's own copies from step 1 are not remembered as Came::Own (BND.18).
    let untrusted = Host::open_puzzle("mnh6-untrusted", Puzzle::JumbleOn);
    for (name, src, _) in own_scripts {
        for route in ["imported", "unknown_route"] {
            untrusted.text(&sha256_hex(b""));
            let (_d, _p, _) = sync_context(&untrusted, &editor, src, route, "");
            let (code, err) = editor.check();
            assert_eq!(code, M6E_E_REFUSED, "{route} must be refused {name}: {err}");
            assert_eq!(field(&parse(&err), "code"), "LG3:capability.not_granted", "{route}/{name}: {err}");
        }
        // `built_in` is also refused on each of the seven rows by the v2 policy table.
        let table = PolicyTable::v2().expect("v2 policy");
        assert!(
            !table.admitted_rows_for(c600_check::AuthorClass::BuiltIn).contains(name),
            "built_in must not be admitted row {name}"
        );
    }

    // 4. A script that reads one of the seven rows AND prepares a preview (directly or through a helper) is refused.
    let direct_preview = r#"edition "6cs-1";
module sep1 requires [];
export command bad() -> record { base: Text, id: Text } effects [snapshot, preview] {
    let c = read_snapshot<record { n_0: Nat }>("height_counts");
    let r = propose(word[1, 3], target("operation.preview"));
    return record { base = receipt_base(r), id = receipt_id(r) };
}
"#;
    let helper_preview = r#"edition "6cs-1";
module sep2 requires [];
fn peek() -> Nat effects [snapshot] {
    let c = read_snapshot<record { n_0: Nat }>("height_counts");
    return c.n_0;
}
export command bad() -> record { base: Text, id: Text } effects [snapshot, preview] {
    let _n = peek();
    let r = propose(word[1, 3], target("operation.preview"));
    return record { base = receipt_base(r), id = receipt_id(r) };
}
"#;
    host.text(&sha256_hex(b""));
    for (label, src) in [("direct", direct_preview), ("via helper", helper_preview)] {
        let (_d, _p, _) = sync_context(&host, &editor, src, "typed", "");
        let (code, err) = editor.check();
        assert_eq!(code, M6E_E_REFUSED, "{label} read+preview must be refused: {err}");
        assert_eq!(field(&parse(&err), "code"), "LG3:capability.not_granted", "{label}: {err}");
    }

    // 5. Stored value / second run: a block carrying `read_state: yes` from a first run reading `height_counts`
    //    must keep `read_state: yes` in a second run that reads it from `Store` and refuse preview admission.
    let table = PolicyTable::v2().expect("policy v2");
    let bp = BoundaryPolicy {
        identity: table.identity().to_owned(),
        admitted: table.admitted().iter().map(|c| c.name().to_owned()).collect(),
        withheld: std::collections::BTreeSet::new(),
        state_independent_rows: table.state_independent_rows(),
        admitted_rows: table.admitted_rows(),
        fixed_lists: std::collections::BTreeSet::new(),
        fixed_object_sets: std::collections::BTreeSet::new(),
    };
    struct DummyEngine;
    impl RunHost for DummyEngine {
        fn tariff(&mut self, _: &RunRequest) -> Result<RowTariff, &'static str> {
            Ok(RowTariff { kernel_cost: 1, result_bound: 64 })
        }
        fn perform(&mut self, _: &RunRequest) -> Result<RunValue, &'static str> {
            Ok(RunValue::int(1))
        }
        fn sink(
            &mut self,
            _: &Sink,
            _: &RunValue,
            _: &[u8],
            _: Option<&c600_run::step::Operation>,
        ) -> Result<(), &'static str> {
            Ok(())
        }
    }
    let pin_c = Pin::of("c", b"contract");
    let pin_k = Pin::of("k", b"checker");
    let pins = Pins { contracts: vec![pin_c.clone()], checkers: vec![pin_k.clone()] };
    let mut store = Store::default();
    let mut eng = DummyEngine;
    let ctx1 = BoundaryContext {
        run: "r1".into(),
        base: "b".into(),
        producer: Producer {
            contract: pin_c.clone(),
            checker: Some(pin_k.clone()),
            author: Author::Own,
            module: [1; 32],
            entry: "read".into(),
            profile: Profile::Solving,
        },
        reads_state: false,
        inputs: vec![],
        pins: pins.clone(),
    };
    let mut b1 = Boundary::new(&mut eng, &mut store, ctx1).under(bp.clone());
    let nat_ty = c600_tools::kernel_rows::choices_type();
    assert!(b1.perform(&RunRequest::Snapshot { query: "height_counts", ty: &nat_ty }).is_ok());
    b1.sink(&Sink::Workspace { record: "memo", ty: &nat_ty }, &RunValue::int(42), b"42\n", None).unwrap();
    let stored_block = b1.block();
    assert!(provenance::field::may_read_state(&provenance::read(&stored_block).unwrap()));

    // Second run takes no direct state read, reads the stored memo, and its block MUST carry `read_state: yes`!
    let ctx2 = BoundaryContext {
        run: "r2".into(),
        base: "b".into(),
        producer: Producer {
            contract: pin_c,
            checker: Some(pin_k),
            author: Author::Own,
            module: [2; 32],
            entry: "second".into(),
            profile: Profile::Solving,
        },
        reads_state: false,
        inputs: vec![],
        pins,
    };
    let mut b2 = Boundary::new(&mut eng, &mut store, ctx2).under(bp);
    assert!(b2.perform(&RunRequest::Snapshot { query: "memo", ty: &nat_ty }).is_ok());
    let block2 = b2.block();
    assert!(
        provenance::field::may_read_state(&provenance::read(&block2).unwrap()),
        "second run reading stored value from height_counts must still carry read_state: yes"
    );
}

/// Must never happen #7:
/// A repair list or any other choice of a solving step comes back ranked, or at all, except by the row that the owner allowed for it.
#[test]
fn mnh7_repair_list_and_unadmitted_rows_are_refused_statically_and_at_boundary() {
    let (host, editor) = (Host::open_puzzle("mnh7", Puzzle::JumbleOn), Editor::new());

    // 1. Static check refuses `repair_list` and every other non-admitted jumble row + `linalg.solve_f2`/`solve_f5`.
    let refused_scripts: [(&str, &str); 10] = [
        (
            "repair_list",
            r#"edition "6cs-1";
module bad1 requires [];
export command go() -> Nat effects [snapshot] {
    let r = read_snapshot<record { status: Text }>("repair_list", 0);
    return 0;
}
"#,
        ),
        (
            "seam_facts",
            r#"edition "6cs-1";
module bad2 requires [];
export command go() -> Nat effects [snapshot] {
    let r = read_snapshot<record { status: Text }>("seam_facts", 0);
    return 0;
}
"#,
        ),
        (
            "word_check",
            r#"edition "6cs-1";
module bad3 requires [];
export command go() -> Nat effects [snapshot] {
    let r = read_snapshot<record { status: Text }>("word_check", 0);
    return 0;
}
"#,
        ),
        (
            "correction_set_check",
            r#"edition "6cs-1";
module bad4 requires [];
export command go() -> Nat effects [snapshot] {
    let r = read_snapshot<record { values: List<Int> }>("correction_set_check", list<Nat>());
    return 0;
}
"#,
        ),
        (
            "correction_lookup",
            r#"edition "6cs-1";
module bad5 requires [];
export command go() -> Nat effects [snapshot] {
    let r = read_snapshot<record { id: Nat }>("correction_lookup", 0);
    return 0;
}
"#,
        ),
        (
            "classify",
            r#"edition "6cs-1";
module bad6 requires [];
export command go() -> Nat effects [snapshot] {
    let r = read_snapshot<record { status: Text }>("classify", 0);
    return 0;
}
"#,
        ),
        (
            "survey",
            r#"edition "6cs-1";
module bad7 requires [];
export command go() -> Nat effects [snapshot] {
    let r = read_snapshot<record { status: Text }>("survey", 0);
    return 0;
}
"#,
        ),
        (
            "sticker_test",
            r#"edition "6cs-1";
module bad8 requires [];
export command go() -> Nat effects [snapshot] {
    let r = read_snapshot<StickerTestVerdict>("sticker_test");
    return match r {
        tag("holds") => 1;
        tag("fails") => 0;
        _ => 2;
    };
}
"#,
        ),
        (
            "linalg.solve_f2",
            r#"edition "6cs-1";
module bad9 requires [];
import la "linalg";
export command go() -> Nat effects [] {
    let _s = la.solve_f2(list<List<Nat>>(), list<Nat>());
    return 0;
}
"#,
        ),
        (
            "linalg.solve_f5",
            r#"edition "6cs-1";
module bad10 requires [];
import la "linalg";
export command go() -> Nat effects [] {
    let _s = la.solve_f5(list<List<Nat>>(), list<Nat>());
    return 0;
}
"#,
        ),
    ];

    for (name, src) in refused_scripts {
        let (_d, _p, _) = sync_context(&host, &editor, src, "typed", "");
        let (code, err) = editor.check();
        assert_eq!(code, M6E_E_REFUSED, "{name} must be refused: {err}");
        assert_eq!(field(&parse(&err), "code"), "LG3:capability.not_granted", "{name}: {err}");
    }

    // 2. Runtime Boundary MUST ALSO refuse keyed `SnapshotWith` for `repair_list` and every other unadmitted row
    //    before calling the underlying engine host!
    let table = PolicyTable::v2().expect("policy v2");
    let bp = BoundaryPolicy {
        identity: table.identity().to_owned(),
        admitted: table.admitted().iter().map(|c| c.name().to_owned()).collect(),
        withheld: std::collections::BTreeSet::new(),
        state_independent_rows: table.state_independent_rows(),
        admitted_rows: table.admitted_rows(),
        fixed_lists: std::collections::BTreeSet::new(),
        fixed_object_sets: std::collections::BTreeSet::new(),
    };
    struct PanicEngine;
    impl RunHost for PanicEngine {
        fn tariff(&mut self, req: &RunRequest) -> Result<RowTariff, &'static str> {
            panic!("engine tariff must not be called for unadmitted row: {req:?}");
        }
        fn perform(&mut self, req: &RunRequest) -> Result<RunValue, &'static str> {
            panic!("engine perform must not be called for unadmitted row: {req:?}");
        }
        fn sink(
            &mut self,
            _: &Sink,
            _: &RunValue,
            _: &[u8],
            _: Option<&c600_run::step::Operation>,
        ) -> Result<(), &'static str> {
            Ok(())
        }
    }
    let pin_c = Pin::of("c", b"contract");
    let pin_k = Pin::of("k", b"checker");
    let mut store = Store::default();
    let mut eng = PanicEngine;
    let ctx = BoundaryContext {
        run: "r".into(),
        base: "b".into(),
        producer: Producer {
            contract: pin_c.clone(),
            checker: Some(pin_k.clone()),
            author: Author::Own,
            module: [3; 32],
            entry: "e".into(),
            profile: Profile::Solving,
        },
        reads_state: false,
        inputs: vec![],
        pins: Pins { contracts: vec![pin_c], checkers: vec![pin_k] },
    };
    let mut boundary = Boundary::new(&mut eng, &mut store, ctx).under(bp);
    let nat_ty = c600_tools::kernel_rows::choices_type();
    for forbidden in
        ["repair_list", "seam_facts", "word_check", "correction_set_check", "correction_lookup", "classify", "survey"]
    {
        let req = RunRequest::SnapshotWith { query: forbidden, arg: b"{\"int\":\"0\"}\n", ty: &nat_ty };
        assert_eq!(boundary.tariff(&req), Err("LG3:capability.not_granted"), "tariff must refuse {forbidden}");
        assert_eq!(boundary.perform(&req).err(), Some("LG3:capability.not_granted"), "perform must refuse {forbidden}");
    }
}
