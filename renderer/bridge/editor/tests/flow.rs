//! LP4-3's write-check-run flow, headless: the editor library and the host library through their C interfaces, as the
//! shell's panel drives them, over the bridge's C shim and the fake core. The solver types a macro with an error and
//! sees its diagnostic, fixes it, checks it, activates it explicitly, runs it as a program job from the palette and by
//! its key in the runtime's own process, sees the word it returned as the preview, commits the preview by the key route's
//! token and undoes the commit. Every step that reaches the session goes through the command layer: the invocations
//! through the shell, the run's end as the job's result with its preview, the commit and the undo as rows the keys
//! invoke. `tests/tool.rs` follows a tool's origin and its refusals. Every key event here is synthetic and every
//! frame a fake core's; none of this is Windows, input or GPU evidence.

mod driver;
#[path = "../../../../rust/c600-overlay/tests/common/mod.rs"]
mod sample;

use std::ptr;
use std::time::{Duration, Instant};

use c600_kernel::json::{self, Value};
use c600_shell_editor::*;
use c600_shell_host::overlay::{
    m6h_overlay_commit, m6h_overlay_lay, m6h_overlay_open, m6h_overlay_preview, m6h_overlay_state,
};
use c600_shell_host::results::m6h_receipts;
use c600_shell_host::services::m6h_documents;
use c600_shell_host::turns::Puzzle;
use c600_shell_host::*;
use driver::*;

/// The macro as the solver first types it: its command returns a truth value where it declares a word.
const BROKEN: &str = "edition \"6cs-1\";\nmodule flow requires [];\n\n\
                      export command shown() -> Word effects [] {\n    return true;\n}\n";
/// The fix: the word it returns.
const FIX: &str = "word[+1, -2, +3]";
const WORD: [i64; 3] = [1, -2, 3];
const ROW: &str = "tool.flow.shown";
const KEY: &str = "Ctrl+Shift+KeyR";

#[test]
fn the_abi_versions() {
    assert_eq!(m6e_abi_version(), 5);
    assert_eq!(m6h_abi_version(), 19);
}

#[test]
fn a_macro_is_written_checked_activated_run_previewed_committed_and_undone_through_the_command_layer() {
    let host = Host::open("flow");
    let editor = Editor::new();

    // Write: the macro with an error, and its diagnostic.
    let digest = editor.set_text(BROKEN);
    let diagnosis = editor.diagnose();
    assert_eq!(field(&diagnosis, "digest"), field(&digest, "digest"));
    assert_eq!(field(&diagnosis, "verdict"), "refused", "{}", diagnosis.canonical());
    let first = &diagnosis.get("diagnostics").and_then(Value::as_array).expect("diagnostics")[0];
    assert_eq!(field(first, "code"), "LG2:type.mismatch", "{}", diagnosis.canonical());
    let at = BROKEN.find("true").unwrap();
    let place = first.get("at").expect("a range");
    assert_eq!(place.get("line").and_then(Value::as_i64), Some(5), "{}", diagnosis.canonical());
    assert!(place.get("start").and_then(Value::as_i64).is_some_and(|s| s as usize <= at), "{}", diagnosis.canonical());
    // A draft that does not check is refused before the module set sees it.
    let (code, error) = editor.check();
    assert_eq!(code, M6E_E_REFUSED, "{error}");
    assert_eq!(field(&parse(&error), "code"), "LG2:type.mismatch");

    // Fix: replace `true` with the word; completion offers `word` where the solver types it.
    editor.edit(at, at + "true".len(), "wor");
    let completion = editor.complete(at + 3);
    let labels: Vec<&str> =
        completion.get("candidates").and_then(Value::as_array).unwrap().iter().map(|c| field(c, "label")).collect();
    assert!(labels.contains(&"word"), "{labels:?}");
    assert_eq!(field(&completion, "prefix"), "wor");
    editor.edit(at, at + 3, FIX);
    let diagnosis = editor.diagnose();
    assert_eq!(field(&diagnosis, "verdict"), "checked", "{}", diagnosis.canonical());
    assert_eq!(field(&diagnosis, "module"), "flow");
    assert_eq!(diagnosis.get("exports"), Some(&Value::Array(vec![Value::String("shown".into())])));

    let command = &diagnosis.get("commands").and_then(Value::as_array).expect("the commands")[0];
    assert_eq!(field(command, "name"), "shown");
    assert_eq!(command.get("at").and_then(|at| at.get("line")).and_then(Value::as_i64), Some(4), "{command:?}");

    // Check: a candidate, not active.
    let (code, checked) = editor.check();
    assert_eq!(code, M6E_OK, "{checked}");
    let checked = parse(&checked);
    assert_eq!(field(&checked, "module"), "flow");
    assert_eq!(checked.get("entries"), diagnosis.get("exports"));
    assert_eq!(checked.get("active"), Some(&Value::Null));
    let (candidate, reference) = (unhex(field(&checked, "candidate")), unhex(field(&checked, "reference")));

    // Checked is not active: the host runs no program for the job the palette starts, so the panel takes it and fails it.
    let early = Host::open("flow-unchecked");
    assert_eq!(early.register("flow", "shown", "Show the flow word", ""), M6H_OK, "{}", early.error());
    let (receipt, id) = early.invoke(ROW);
    assert_eq!(status(&receipt), "running", "{}", receipt.canonical());
    let (job, _) = early.take_job().expect("a program job");
    assert_eq!(job, id);
    let receipt = early.fail(job, "EV1:input.module_not_checked", "not active");
    assert_eq!(status(&receipt), "failed", "{}", receipt.canonical());
    assert!(early.take_job().is_none());

    // Activate, explicitly; a stale expectation is refused.
    assert_eq!(editor.activate("flow", Some([7; 32]), candidate, reference), M6E_E_REFUSED);
    assert_eq!(field(&parse(&editor.error()), "code"), "EV1:stale.activation_base");
    assert_eq!(editor.activate("flow", None, candidate, reference), M6E_OK, "{}", editor.error());
    let activation = editor.answer();
    assert_eq!(activation.get("previous"), Some(&Value::Null));
    assert_eq!(field(&activation, "new"), field(&checked, "candidate"));

    // The host takes the active version, and runs it from the palette: the job completes with the word.
    let program = activation.get("program").expect("the active program").clone();
    host.text(field(&diagnosis, "digest"));
    assert_eq!(host.set_program(&program), M6H_OK, "{}", host.error());
    assert_eq!(host.answer().get("rows"), Some(&Value::Array(vec![Value::String(ROW.into())])));
    // The module's row, with its key, in the palette.
    assert_eq!(host.register("flow", "shown", "Show the flow word", KEY), M6H_OK, "{}", host.error());
    assert_eq!(field(&host.answer(), "row"), ROW);
    assert_eq!(host.register("flow", "shown", "Again", ""), M6H_E_HOST, "a row registers once");
    assert_eq!(host.register("flow", "other", "Taken", KEY), M6H_E_HOST, "a key binds one row");
    let palette = host.palette();
    let entry = palette
        .get("entries")
        .and_then(Value::as_array)
        .unwrap()
        .iter()
        .find(|e| field(e, "row") == ROW)
        .unwrap_or_else(|| panic!("{ROW} is not in the palette: {}", palette.canonical()))
        .clone();
    assert_eq!(field(&entry, "label"), "Show the flow word");
    assert_eq!(entry.get("language_defined"), Some(&Value::Bool(true)));
    assert_eq!(entry.get("keys"), Some(&Value::Array(vec![Value::String(KEY.into())])), "{}", entry.canonical());

    let (receipt, id) = host.invoke(ROW);
    assert_eq!(status(&receipt), "running");
    assert!(host.take_job().is_none(), "the host runs its own programs");
    let (ran, result) = host.ran();
    assert_eq!((field(&ran, "status"), ran.get("job")), ("completed", Some(&Value::Int(id as i64))), "{ran:?}");
    assert_eq!(field(&result, "closure"), field(&checked, "candidate"));
    assert_eq!(field(&result, "output"), "[1,-2,3]\n");
    assert_eq!((result.get("word"), field(&result, "state")), (Some(&word(&WORD)), "preview"), "{result:?}");

    // Run by its key: the same word. While the code field has the focus, a twist key types and reaches no row.
    host.focus(M6H_FOCUS_EDITOR);
    let typed = host.press("KeyJ");
    assert_eq!(typed.press, M6H_PRESS_NONE);
    assert_eq!(host.programs().1, result);
    host.focus(M6H_FOCUS_PUZZLE);
    let before = host.press(KEY);
    assert_eq!(before.press, M6H_PRESS_NONE, "a tool's row changes no state");
    let (ran, result) = host.ran();
    assert_eq!((field(&ran, "status"), result.get("word")), ("completed", Some(&word(&WORD))), "{ran:?}");
    assert_ne!(result.get("job"), Some(&Value::Int(id as i64)));

    // Preview: the run made it, inside the solver's command, and it changes no state; the frames that show it are confirmed
    // and reported to the layer.
    assert_eq!(field(&result, "state"), "preview", "{result:?}");
    let unseen = host.press(COMMIT_KEY);
    assert_eq!(unseen.press, M6H_PRESS_NONE, "no commit before a frame showed the preview");
    assert!(!host.present().is_empty(), "a frame showed the preview");

    // Commit by the key route's token, once the solver has had the preview before them for the settle interval, then
    // undo: both adopt a new head.
    std::thread::sleep(Duration::from_millis(300));
    host.focus(M6H_FOCUS_EDITOR);
    let committed = host.press(EDITOR_COMMIT_KEY);
    host.focus(M6H_FOCUS_PUZZLE);
    assert_eq!(committed.press, M6H_PRESS_OTHER, "the commit changed the head");
    assert_eq!(committed.engine_revision, before.engine_revision + 1);
    host.present();
    let undone = host.press(UNDO_KEY);
    assert_eq!(undone.press, M6H_PRESS_OTHER, "the undo changed the head");
    assert_eq!(undone.engine_revision, committed.engine_revision + 1);
    host.present();

    // A second commit by key finds no presented preview: nothing commits without one.
    let again = host.press(COMMIT_KEY);
    assert_eq!(again.press, M6H_PRESS_NONE);
    assert_eq!(again.engine_revision, undone.engine_revision);

    // The close's control: two changes that were no twist press (the commit and the undo), a journal that reopens to
    // the live head, and a live head that is the start again, as the replay of no twist press gives it. (The control
    // passes only for twist presses, so it does not pass here.)
    let control = host.close();
    assert_eq!(control.get("other_changes").and_then(Value::as_i64), Some(2), "{}", control.canonical());
    assert_eq!(control.get("committed").and_then(Value::as_i64), Some(0));
    let live = control.get("live").and_then(Value::as_str).expect("a live head");
    assert_eq!(control.get("reopened").and_then(Value::as_str), Some(live), "{}", control.canonical());
    assert_eq!(control.get("replayed").and_then(Value::as_str), Some(live), "{}", control.canonical());
}

/// A host with a session and the overlay over the product, whose settings nobody has changed.
fn customisable(name: &str) -> Host {
    let host = Host::open(name);
    let user = fresh(&format!("{name}-user"));
    // SAFETY: a live handle and readable bytes.
    unsafe {
        host.ok(m6h_overlay_open(host.host, user.as_ptr(), user.len(), 0), "open the overlay");
        host.ok(m6h_overlay_lay(host.host, sample::PRODUCT.as_ptr(), sample::PRODUCT.len()), "lay the overlay");
    }
    host
}

/// Checks and activates the customisation module `source`, gives it to the host and runs `entry` from the palette; the
/// active program, the run and the last result.
fn customise(host: &Host, editor: &Editor, source: &str, entry: &str) -> (Value, Value, Value) {
    let (document, program) = editor.program(source);
    host.text(&document);
    assert_eq!(host.set_program(&program), M6H_OK, "{}", host.error());
    // The row stays when a new version of the module is activated.
    let _ = host.register("customise", entry, entry, "");
    let (receipt, _) = host.invoke(&format!("tool.customise.{entry}"));
    assert_eq!(status(&receipt), "running", "{}", receipt.canonical());
    let (ran, result) = host.ran();
    (program, ran, result)
}

/// The template with one more command whose body is `body`.
fn with_command(body: &str) -> String {
    format!("{}\nexport command tried() -> Unit effects [view] {{\n    {body}\n}}\n", customisation::TEMPLATE)
}

/// The operations that a completed run staged, in order. The window names its preview by the script and the entry that
/// stand beside them.
fn operations(result: &Value) -> Vec<String> {
    assert_eq!(field(result, "state"), "staged", "{}", result.canonical());
    for name in ["module", "entry"] {
        let named = result.get("customisation").and_then(|staged| staged.get(name)).and_then(Value::as_str);
        assert_eq!(named, Some(field(result, name)), "{}", result.canonical());
    }
    let staged = result.get("customisation").and_then(|staged| staged.get("operations")).and_then(Value::as_array);
    staged.expect("the operations").iter().map(Value::canonical).collect()
}

/// The number by which the overlay knows the run of `result`.
fn number(result: &Value) -> i64 {
    let run = result.get("customisation").and_then(|staged| staged.get("run")).and_then(Value::as_i64);
    run.unwrap_or_else(|| panic!("no number in {}", result.canonical()))
}

const STUDIO: [&str; 3] = [
    r#"{"direction":"stacked","op":"pair","share_permille":600,"version":1}"#,
    r#"{"op":"density","preset":"comfortable","version":1}"#,
    r#"{"chord":"Ctrl+F10","context":"global","op":"bind","target":"tool.customise.studio","version":1}"#,
];

#[test]
fn customisation_template_checks_and_runs_in_the_host() {
    let (host, editor) = (customisable("c2-helpers"), Editor::new());
    editor.set_text(customisation::TEMPLATE);
    let diagnosis = editor.diagnose();
    assert_eq!(field(&diagnosis, "verdict"), "checked", "{}", diagnosis.canonical());
    let exports = ["side_by_side", "stacked", "studio"].map(|e| Value::String(e.into())).to_vec();
    assert_eq!(diagnosis.get("exports"), Some(&Value::Array(exports)), "the helpers stay private");
    // Every helper, with both ends of each number.
    let calls = [
        (r#"arrange("side", 200)"#, r#"{"direction":"side","op":"pair","share_permille":200,"version":1}"#),
        (r#"arrange("side", 800)"#, r#"{"direction":"side","op":"pair","share_permille":800,"version":1}"#),
        (r#"use_layout("studio")"#, r#"{"id":"studio","op":"use_layout","version":1}"#),
        (r#"reset_layout("studio")"#, r#"{"id":"studio","op":"reset_layout","version":1}"#),
        (r#"density("compact")"#, r#"{"op":"density","preset":"compact","version":1}"#),
        (
            r#"bind("global", "F8", "filter.open")"#,
            r#"{"chord":"F8","context":"global","op":"bind","target":"filter.open","version":1}"#,
        ),
        (r#"unbind("global", "F8")"#, r#"{"chord":"F8","context":"global","op":"unbind","version":1}"#),
        (
            r#"bind_preset("global", "Ctrl+F8", "orbit", 33)"#,
            r#"{"chord":"Ctrl+F8","context":"global","op":"bind_preset","orbit":33,"preset":"orbit","version":1}"#,
        ),
        (
            r#"bind_preset_here("global", "Ctrl+F9", "orbit")"#,
            r#"{"chord":"Ctrl+F9","context":"global","op":"bind_preset","preset":"orbit","version":1}"#,
        ),
        (
            r#"bind_load("global", "Ctrl+F11", "near cap 1")"#,
            r#"{"chord":"Ctrl+F11","context":"global","name":"near cap 1","op":"bind_load","version":1}"#,
        ),
        ("key_defaults()", r#"{"op":"key_defaults","version":1}"#),
        (r#"key_name("Mine")"#, r#"{"name":"Mine","op":"key_name","version":1}"#),
        (r#"theme_select("dark")"#, r#"{"family":"dark","op":"theme_select","version":1}"#),
        ("theme_system()", r#"{"op":"theme_system","version":1}"#),
        (
            r#"theme_tune("dark", "k", 0)"#,
            r#"{"family":"dark","knob":"k","millionths":0,"op":"theme_tune","version":1}"#,
        ),
        (
            r#"theme_tune("dark", "k", -9000000)"#,
            r#"{"family":"dark","knob":"k","millionths":-9000000,"op":"theme_tune","version":1}"#,
        ),
    ];
    let steps: Vec<String> = calls.iter().enumerate().map(|(i, (call, _))| format!("let s{i} = {call};")).collect();
    let body = format!("{}\n    return key_defaults();", steps.join("\n    "));
    let (_, ran, result) = customise(&host, &editor, &with_command(&body), "tried");
    assert_eq!(field(&ran, "status"), "completed", "{}", ran.canonical());
    let mut expected: Vec<&str> = calls.iter().map(|(_, record)| *record).collect();
    expected.push(r#"{"op":"key_defaults","version":1}"#);
    assert_eq!(operations(&result), expected);
}

/// A script asks for a preset or a saved filter: the result names the press for the window, once, and nothing is staged,
/// written or turned. Beside anything else that the run asks for, it is refused whole.
#[test]
fn a_script_asks_for_a_filter_and_the_window_presses_it() {
    let (host, editor) = (customisable("c2-filter"), Editor::new());
    for (body, command, argument) in [
        (r#"return filter_preset("unsolved-in-orbit", 33);"#, "filter.preset", "unsolved-in-orbit O33"),
        (r#"return filter_preset_here("orbit");"#, "filter.preset", "orbit working"),
        (r#"return filter_load("near cap 1");"#, "filter.load", "near cap 1"),
    ] {
        let (_, ran, result) = customise(&host, &editor, &with_command(body), "tried");
        assert_eq!(field(&ran, "status"), "completed", "{}", ran.canonical());
        let asked = result.get("filter").expect("the filter");
        assert_eq!((field(asked, "command"), field(asked, "argument")), (command, argument), "{}", result.canonical());
        assert_eq!(result.get("customisation"), Some(&Value::Null), "{}", result.canonical());
        assert_eq!(result.get("word"), Some(&Value::Null), "{}", result.canonical());
    }
    for body in [
        "let a = density(\"compact\");\n    return filter_load(\"near cap 1\");",
        "let a = filter_load(\"near cap 1\");\n    return density(\"compact\");",
        "let a = filter_load(\"near cap 1\");\n    return filter_preset(\"orbit\", 3);",
        "return filter_preset(\"orbit\", 35);",
        "return filter_preset(\"solved\", 3);",
        "return bind(\"global\", \"Ctrl+F8\", \"filter.preset\");",
    ] {
        let (_, ran, result) = customise(&host, &editor, &with_command(body), "tried");
        let filter = result.get("filter").cloned().unwrap_or(Value::Null);
        assert_eq!(filter, Value::Null, "{body}: {} {}", ran.canonical(), result.canonical());
        // Nor is the other half of a mixed run waiting for the solver.
        let staged = field(&ran, "status") == "completed" && field(&result, "state") == "staged";
        assert_eq!(staged, body.contains("bind("), "{body}: {} {}", ran.canonical(), result.canonical());
    }
}

/// A durable solve that the solver may customise, and its reset.
fn durable(name: &str) -> (Host, Value) {
    let host = Host::start();
    let user = fresh(&format!("{name}-user"));
    let confirm = || ("confirm", Value::Bool(true));
    let menu = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../research/jumbling/fixtures/wj-I_a.json");
    let (menu, puzzle) = (Value::String(menu.to_owned()), Value::String("jumble-off".to_owned()));
    let new = json::object([("session", Value::String(fresh(name))), ("menu", menu), ("puzzle", puzzle), confirm()]);
    let solve = host.solve("session.new", new);
    // SAFETY: a live handle and readable bytes.
    unsafe {
        host.ok(m6h_overlay_open(host.host, user.as_ptr(), user.len(), 0), "open the overlay");
        host.ok(m6h_overlay_lay(host.host, sample::PRODUCT.as_ptr(), sample::PRODUCT.len()), "lay the overlay");
    }
    (host, json::object([("session", solve.get("session").unwrap().clone()), confirm()]))
}

/// The filter that a run asked for goes with the version of the script that ran and with the epoch: the window may read
/// the result again at any time, and an old request must not press the panel's button then.
#[test]
fn a_filters_request_ends_with_its_version_and_its_epoch() {
    let ((host, reset), editor) = (durable("c2-filter-ends"), Editor::new());
    let asks = with_command(r#"return filter_preset("orbit", 33);"#);
    let gone = |what: &str| {
        let (_, result) = host.programs();
        assert_eq!((result.get("filter"), field(&result, "state")), (Some(&Value::Null), "void"), "{what}");
        assert!(field(&result, "detail").contains("run it again"), "{what}: {}", result.canonical());
    };
    let (_, _, result) = customise(&host, &editor, &asks, "tried");
    assert_ne!(result.get("filter"), Some(&Value::Null), "{}", result.canonical());
    assert_eq!(host.programs().1.get("filter"), result.get("filter"), "a second look changes nothing");
    let (document, other) = editor.program(&with_command(r#"return filter_preset("orbit", 7);"#));
    host.text(&document);
    assert_eq!(host.set_program(&other), M6H_OK, "{}", host.error());
    gone("another version is active");

    let (_, _, result) = customise(&host, &editor, &asks, "tried");
    assert_ne!(result.get("filter"), Some(&Value::Null), "{}", result.canonical());
    host.solve("session.reset", reset);
    gone("the solve began anew");
}

/// Nor does a request go over a reset or a switch of Jumble on or off, wherever the run stands then: it still runs, it has
/// ended and nobody read what it asked for, or the window has read it. The reset is of a solve that stands solved, which
/// moves nothing.
#[test]
fn a_filters_request_goes_over_no_reset_and_no_switch_of_jumble() {
    let ((host, reset), editor) = (durable("c2-filter-over"), Editor::new());
    let asks = with_command(r#"return filter_preset("orbit", 33);"#);
    let (_, _, result) = customise(&host, &editor, &asks, "tried");
    assert_ne!(result.get("filter"), Some(&Value::Null), "{}", result.canonical());
    let anew = || drop(host.solve("session.reset", reset.clone()));
    let cross = |row: &str| {
        let revision = host.receipt().get("after").expect("a revision").clone();
        let (receipt, _) = host.invoke_with(row, &json::object([("revision", revision)]).canonical());
        assert_eq!(status(&receipt), "committed", "{row}: {}", receipt.canonical());
    };
    let there_and_back = || {
        cross("jumble.on");
        cross("jumble.off");
    };
    for (what, act) in [("a reset", &anew as &dyn Fn()), ("Jumble on and off", &there_and_back)] {
        for stands in ["running", "ended", "offered"] {
            let (receipt, _) = host.invoke("tool.customise.tried");
            assert_eq!(status(&receipt), "running", "{}", receipt.canonical());
            let deadline = Instant::now() + Duration::from_secs(120);
            while stands == "ended" && !host.jobs().get("jobs").and_then(Value::as_array).unwrap().is_empty() {
                assert!(Instant::now() < deadline, "the run did not end");
                std::thread::sleep(Duration::from_millis(5));
                // The session hears of the end here, and nobody asks for the result.
                // SAFETY: a live handle.
                host.ok(unsafe { m6h_pump(host.host) }, "pump");
            }
            if stands == "offered" {
                let (_, result) = host.ran();
                assert_ne!(result.get("filter"), Some(&Value::Null), "{what}: {}", result.canonical());
            }
            act();
            let (ran, result) = host.ran();
            assert_eq!(result.get("filter"), Some(&Value::Null), "{what}, {stands}: {}", result.canonical());
            if field(&ran, "status") == "completed" {
                assert_eq!(field(&result, "state"), "void", "{what}, {stands}: {}", result.canonical());
                assert!(field(&result, "detail").contains("run it again"), "{what}, {stands}: {}", result.canonical());
            }
            assert_eq!(host.programs().1, result, "{what}, {stands}: a second look changes nothing");
        }
    }
}

/// In the record of a unit, the request of a script is the solver's press that ran the script, however many frames later
/// the window takes it: the result names that press, and the window presses the filter's button as of it. A run that no
/// press is behind names none, and nor does a program without a record.
#[cfg(windows)]
#[test]
fn a_filters_request_names_the_press_that_ran_its_script() {
    use std::os::windows::io::{AsHandle, IntoRawHandle};
    const CHILD: &str = "M600_FLOW_RECORD_CHILD";
    let named = || {
        let (host, editor) = (customisable("c2-filter-press"), Editor::new());
        let asks = with_command(r#"return filter_preset("orbit", 33);"#);
        let press = |result: &Value| result.get("filter").and_then(|f| f.get("press")).and_then(Value::as_i64);
        let nobody = press(&customise(&host, &editor, &asks, "tried").2);
        // The press of one frame, and the frames after it have none.
        m6h_evidence(1, 501, 0);
        host.invoke("tool.customise.tried");
        m6h_evidence(1, 0, 0);
        (nobody, press(&host.ran().1))
    };
    if std::env::var_os(CHILD).is_some() {
        let pipe = std::io::stdin().as_handle().try_clone_to_owned().unwrap().into_raw_handle() as usize;
        std::env::set_var("M600_EVIDENCE", format!("7 {pipe}"));
        assert_eq!(named(), (Some(0), Some(501)));
        return;
    }
    assert_eq!(named(), (Some(0), Some(0)), "without a record nothing is behind a run");
    let (mut reader, writer) = std::io::pipe().unwrap();
    let child = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "a_filters_request_names_the_press_that_ran_its_script", "--test-threads=1"])
        .env(CHILD, "1")
        .stdin(writer)
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let rows = std::thread::spawn(move || std::io::Read::read_to_end(&mut reader, &mut Vec::new()));
    let ended = child.wait_with_output().unwrap();
    rows.join().unwrap().unwrap();
    assert!(ended.status.success(), "{}", String::from_utf8_lossy(&ended.stdout));
}

/// A run that stages changes is one proposal and no word: it makes no preview of the puzzle, it writes nothing, and the
/// overlay gives it one number, however often the result is read. A turn afterwards does not void it.
#[test]
fn studio_produces_one_proposal_and_no_word() {
    let (host, editor) = (customisable("c2-studio"), Editor::new());
    let (head, written) = (host.digest(), host.files());
    let (program, ran, result) = customise(&host, &editor, customisation::TEMPLATE, "studio");
    assert_eq!(field(&ran, "status"), "completed", "{}", ran.canonical());
    assert_eq!(operations(&result), STUDIO);
    let nothing = ["word", "block", "preview", "label", "commit"].map(|key| result.get(key));
    assert_eq!(nothing, [Some(&Value::Null); 5], "a customisation is no word");
    assert_eq!((field(&result, "entry"), field(&result, "author")), ("studio", "own"));
    for key in ["module", "closure", "source"] {
        assert_eq!(result.get(key), program.get(key), "{key}");
    }
    assert_eq!((host.digest(), host.files()), (head, written), "a run changes nothing");
    assert_eq!(host.preview().get("preview"), Some(&Value::Null));
    let run = number(&result);
    host.press("KeyJ");
    let later = host.programs().1;
    assert_eq!((number(&later), operations(&later)), (run, operations(&result)));
}

/// A proposal of a version that is no longer in use when the window asks for it is void, and the result says why.
#[test]
fn a_change_of_a_replaced_version_is_void_in_words() {
    let (host, editor) = (customisable("c2-replaced"), Editor::new());
    customise(&host, &editor, customisation::TEMPLATE, "studio");
    let (receipt, _) = host.invoke("tool.customise.studio");
    // The run ends, and nobody has read its result yet.
    let deadline = Instant::now() + Duration::from_secs(120);
    while field(&host.receipt(), "command") != field(&receipt, "command") {
        assert!(Instant::now() < deadline, "the run did not end");
        std::thread::sleep(Duration::from_millis(5));
        // SAFETY: a live handle.
        host.ok(unsafe { m6h_pump(host.host) }, "pump");
    }
    let (document, program) = editor.program(&with_command("return key_defaults();"));
    host.text(&document);
    assert_eq!(host.set_program(&program), M6H_OK, "{}", host.error());
    let result = host.programs().1;
    assert_eq!(field(&result, "state"), "void", "{}", result.canonical());
    assert!(field(&result, "detail").contains("run it again"), "{}", result.canonical());
    assert_eq!(result.get("customisation").and_then(|staged| staged.get("run")), Some(&Value::Null));
}

/// The template as it is shipped, in a clean session and over settings that nobody has changed: checked, approved,
/// activated, run by the host, previewed and applied. The key that it binds then runs the entry that was approved, and the
/// layout history takes the whole change back.
#[test]
fn the_shipped_template_goes_the_whole_way() {
    let (host, editor) = (customisable("c2-template"), Editor::new());
    let (_, _, result) = customise(&host, &editor, customisation::TEMPLATE, "studio");
    assert_eq!(operations(&result), STUDIO);
    let request = format!(r#"{{"run": {}, "layout": "solve"}}"#, number(&result));
    let mut preview = 0;
    // SAFETY: a live handle, readable bytes and a writable id.
    host.ok(
        unsafe { m6h_overlay_preview(host.host, request.as_ptr(), request.len(), &mut preview) },
        "the template's change is previewed",
    );
    assert_eq!(host.answer().get("dropped"), Some(&Value::Array(Vec::new())));
    // SAFETY: a live handle.
    host.ok(unsafe { m6h_overlay_commit(host.host, preview) }, "apply");
    let applied = host.answer();
    // The router runs a key of the solver's own itself (K2 C5), and the window's key map names it.
    let row = |answer: &Value| {
        let keys = answer.get("keymap").and_then(|keymap| keymap.get("bindings")).and_then(Value::as_array).unwrap();
        keys.iter().find(|held| field(held, "key") == "Ctrl+F10").map(|held| field(held, "command").to_owned())
    };
    let state = || {
        // SAFETY: a live handle.
        host.ok(unsafe { m6h_overlay_state(host.host) }, "state");
        host.answer()
    };
    assert_eq!(field(&state(), "recorded"), "in-use");
    host.focus(M6H_FOCUS_PUZZLE);
    host.press("Ctrl+F10");
    assert!(row(&applied).is_some(), "the new key is in the window's key map");
    let (_, again) = host.ran();
    assert_eq!(operations(&again), STUDIO, "the new key runs the approved entry");
    assert_ne!(number(&again), number(&result), "another run is another proposal");

    // The layout history has no key: a button sends its row with the hint of the last receipt.
    // SAFETY: a live handle; the number is not asked for.
    host.ok(unsafe { m6h_receipts(host.host, 0, std::ptr::null_mut()) }, "receipts");
    let hint = host
        .answer()
        .get("receipts")
        .and_then(Value::as_array)
        .and_then(|all| all.last())
        .and_then(|last| last.get("history")?.get("workspace")?.get("undo"))
        .expect("a step")
        .canonical();
    assert_eq!(status(&host.invoke_with("layout.undo", &format!(r#"{{"hint": {hint}}}"#)).0), "committed");
    let undone = state();
    assert_eq!(field(&undone, "recorded"), "in-use");
    assert_eq!(row(undone.get("applied").expect("the window is told")), None, "the undo takes the key back");
}

#[test]
fn late_failure_discards_all_operations() {
    let (host, editor) = (customisable("c2-late"), Editor::new());
    // The words name the line of the script's last `place`.
    let refused = |body: &str, code: &str, place: &str, words: &str| {
        let source = with_command(body);
        let (_, ran, result) = customise(&host, &editor, &source, "tried");
        assert_eq!((field(&ran, "status"), field(&ran, "code")), ("failed", code), "{body}: {}", ran.canonical());
        assert_eq!(result, Value::Null, "{body}: a stopped run stages nothing");
        let line = 1 + source[..source.rfind(place).expect("the place")].matches('\n').count();
        assert_eq!(field(&ran, "detail"), words.replace("{line}", &line.to_string()), "{body}");
    };
    let no_change = "it failed at line {line}: what it publishes is no valid change of the window, and no drawing";
    // Two valid changes, then a value that is no change: the run stops and its first two go with it.
    refused(
        r#"let one = arrange("side", 500);
    let two = density("compact");
    return publish_view("not a change");"#,
        "KN5:input.argument_form",
        "publish_view(\"not a change\")",
        no_change,
    );
    // The same as the first thing that is published.
    let unknown = "publish_view(record { op = \"density\", preset = \"compact\", version = 2 })";
    refused(&format!("return {unknown};"), "KN5:input.argument_form", unknown, no_change);
    // One more change than a run may stage.
    let many: String = (0..64).map(|i| format!("let s{i} = key_defaults();\n    ")).collect();
    refused(
        &format!("{many}return key_defaults();"),
        "KN7:resource_limit.host_exhausted",
        "publish_view(record { op = \"key_defaults\"",
        "it reached a limit at line {line}: one run may ask for 64 changes of the window. Do less in one run",
    );
}

/// A program that stages a change does nothing else: one that reads the session, writes a record or returns a value
/// stages nothing.
#[test]
fn a_mixed_customisation_stages_nothing() {
    let (host, editor) = (customisable("c2-mixed"), Editor::new());
    for (signature, body) in [
        (
            "Unit effects [snapshot, view]",
            "let staged = density(\"compact\");\n    let n = read_snapshot<Int>(\"probe\");\n    return key_defaults();",
        ),
        (
            "Unit effects [view, workspace]",
            "let staged = density(\"compact\");\n    return write_workspace<Text>(\"design/density\", \"compact\");",
        ),
        ("Word effects [view]", "let staged = density(\"compact\");\n    return word[1, -2];"),
    ] {
        let source = format!("{}\nexport command tried() -> {signature} {{\n    {body}\n}}\n", customisation::TEMPLATE);
        let (_, ran, result) = customise(&host, &editor, &source, "tried");
        assert_eq!(field(&ran, "status"), "failed", "{signature}: {}", ran.canonical());
        assert_eq!(field(&ran, "code"), "LG3:capability.not_granted", "{signature}: {}", ran.canonical());
        assert_eq!(result, Value::Null, "{signature}");
    }
}

/// A recording names the version of an own tool that its step ran, which the host knows from the activation itself: the
/// window says nothing. The recording plays while that version is active, and no longer once another one is.
#[test]
fn a_recorded_step_names_the_version_that_the_host_activated() {
    let (host, editor) = (Host::open("recorded"), Editor::new());
    let macro_of = |word: &str| BROKEN.replace("true", word);
    let give = |source: &str| {
        let (document, program) = editor.program(source);
        host.text(&document);
        assert_eq!(host.set_program(&program), M6H_OK, "{}", host.error());
        program
    };
    let program = give(&macro_of(FIX));
    assert_eq!(host.register("flow", "shown", "Shown", ""), M6H_OK, "{}", host.error());
    let sent = |row: &str, args: &str| host.invoke_with(row, args).0;
    assert_ne!(status(&sent("recording.start", r#"{"name":"r"}"#)), "refused");
    host.invoke(ROW);
    assert_eq!(field(&host.ran().0, "status"), "completed");
    assert_ne!(status(&sent("recording.stop", r#"{"recording":"r"}"#)), "refused");
    let playable = || {
        // SAFETY: a live handle.
        host.ok(unsafe { m6h_documents(host.host) }, "documents");
        let held = host.answer();
        let recordings = held.get("recordings").and_then(Value::as_array).expect("the recordings");
        recordings[0].get("playable").cloned()
    };
    assert_eq!(playable(), Some(Value::Bool(true)));
    let other = give(&macro_of("word[+2]"));
    assert_ne!(other.get("closure"), program.get("closure"));
    assert_eq!(playable(), Some(Value::Bool(false)), "the step ran another version");
    give(&macro_of(FIX));
    assert_eq!(playable(), Some(Value::Bool(true)));
}

#[test]
fn a_refused_check_and_a_wrong_activation_leave_the_module_set() {
    let editor = Editor::new();
    let fixed = BROKEN.replace("true", FIX);
    // A version is active before, and every refusal leaves it.
    let (_, program) = editor.program(&fixed);
    let active = unhex(field(&program, "closure"));
    let still_active = || {
        editor.set_text(&fixed);
        let (code, checked) = editor.check();
        assert_eq!(code, M6E_OK, "{checked}");
        let checked = parse(&checked);
        assert_eq!(
            (field(&checked, "active"), field(&checked, "candidate")),
            (field(&program, "closure"), field(&program, "closure"))
        );
        let editor_holds = editor.activate("flow", Some(active), active, unhex(field(&checked, "reference")));
        assert_eq!(editor.ok(editor_holds, "the active version").get("program"), Some(&program));
    };
    still_active();
    // A module that exports nothing has no entry to check.
    editor.set_text(&fixed.replace("export ", ""));
    let (code, error) = editor.check();
    assert_eq!(code, M6E_E_REFUSED, "{error}");
    assert_eq!(field(&parse(&error), "code"), "EV1:input.module_not_checked");
    still_active();
    // A draft that does not check, and a candidate that no check created or that another version was expected under.
    editor.set_text(BROKEN);
    assert_eq!(editor.check().0, M6E_E_REFUSED);
    for expected in [None, Some([7; 32]), Some(active)] {
        assert_eq!(editor.activate("flow", expected, [1; 32], [2; 32]), M6E_E_REFUSED);
    }
    assert_eq!(field(&parse(&editor.error()), "code"), "EV1:input.module_not_checked");
    still_active();
    // A range off the buffer is refused and changes nothing.
    let before = editor.set_text(&fixed);
    // SAFETY: a live handle and readable bytes.
    let code = unsafe { m6e_edit(editor.0, 0, fixed.len() as u64 + 1, "x".as_ptr(), 1) };
    assert_eq!(code, M6E_E_REFUSED);
    assert_eq!(field(&parse(&editor.error()), "code"), "EV1:input.source_range_invalid");
    let after = editor.diagnose();
    assert_eq!(field(&after, "digest"), field(&before, "digest"));
    // The document's author class is one of BND.18's for a tool that is not built in.
    assert_eq!(editor.set_author("built_in"), M6E_E_INVALID_ARGUMENT);
    // A fork whose parent no record names counts as unknown (OV-5), so its check is refused.
    assert_eq!(editor.set_author("forked_built_in"), M6E_OK, "{}", editor.error());
    editor.set_text(&fixed);
    let (code, error) = editor.check();
    assert_eq!(code, M6E_E_REFUSED, "{error}");
    assert_eq!(field(&parse(&error), "code"), "LG3:capability.not_granted");
    assert_eq!(editor.set_fork("forked_built_in", "{}"), M6E_E_INVALID_ARGUMENT);
    assert_eq!(editor.set_author("own"), M6E_OK, "{}", editor.error());
    still_active();
    // Null arguments.
    // SAFETY: null pointers are refused before any use.
    unsafe {
        assert_eq!(m6e_create(M6E_UNITS_UTF8, ptr::null_mut()), M6E_E_INVALID_ARGUMENT);
        assert_eq!(m6e_diagnose(ptr::null_mut()), M6E_E_INVALID_ARGUMENT);
        assert_eq!(m6e_set_author(editor.0, ptr::null(), 0, ptr::null(), 0), M6E_E_INVALID_ARGUMENT);
        assert_eq!(
            m6e_activate(editor.0, ptr::null(), 0, ptr::null(), ptr::null(), ptr::null()),
            M6E_E_INVALID_ARGUMENT
        );
    }
}

/// FREEZE-02: a job the layer admitted on a Jumble-on session is never run under a substituted Full identity. A
/// Full-only pure entry (its approval names 600-cell-Full with no menu) is refused when installed directly on a
/// Jumble-on session, and if installed with Jumble off before crossing `jumble.on`, invoking it fails with
/// `KN1:input.identity_mismatch` before it binds or runs and leaves no result. The same module's job in a Jumble-off
/// session runs.
#[test]
fn a_job_from_a_jumble_on_session_is_refused_before_its_entry_runs() {
    let editor = Editor::new();
    let (document, program) = editor.program(&BROKEN.replace("true", FIX));

    let on = Host::open_puzzle("freeze-02-on", Puzzle::JumbleOn);
    on.text(&document);
    assert_eq!(on.set_program_at(&program, "no runtime"), M6H_E_HOST);
    assert!(on.error().contains("KN1:input.identity_mismatch"), "{}", on.error());

    // Installed on Jumble-off, then crossed to Jumble-on: no child is even started, and the reason is the identity's.
    let host = Host::open("freeze-02-cross");
    host.text(&document);
    assert_eq!(host.set_program_at(&program, "no runtime"), M6H_OK, "{}", host.error());
    assert_eq!(host.register("flow", "shown", "Show the flow word", ""), M6H_OK, "{}", host.error());
    let rev = host.receipt().get("after").expect("revision").clone();
    let args = c600_kernel::json::object([("revision", rev)]).canonical();
    let (crossed, _) = host.invoke_with("jumble.on", &args);
    assert_eq!(status(&crossed), "committed", "{}", crossed.canonical());
    host.present();
    let (receipt, _) = host.invoke(ROW);
    assert_eq!(status(&receipt), "running", "{}", receipt.canonical());
    let (ran, result) = host.ran();
    assert_eq!((field(&ran, "status"), field(&ran, "code")), ("failed", "KN1:input.identity_mismatch"), "{ran:?}");
    assert_eq!(result, Value::Null, "the entry never ran");
    assert!(host.take_job().is_none());

    // The same module in a Jumble-off session runs.
    let host = Host::open("freeze-02-off");
    host.text(&document);
    assert_eq!(host.set_program_at(&program, "no runtime"), M6H_OK, "{}", host.error());
    assert_eq!(host.register("flow", "shown", "Show the flow word", ""), M6H_OK, "{}", host.error());
    host.invoke(ROW);
    let ran = host.ran().0;
    assert_eq!((field(&ran, "status"), field(&ran, "code")), ("failed", "KN7:resource_limit.runtime_lost"), "{ran:?}");
    assert_eq!(host.set_program(&program), M6H_OK, "{}", host.error());
    host.invoke(ROW);
    let (ran, result) = host.ran();
    assert_eq!((field(&ran, "status"), result.get("word")), ("completed", Some(&word(&WORD))), "{ran:?}");
}

/// A stage reads without a mistake, in 600 Cell Script and in GLSL, and is no program: the diagnosis names what it draws,
/// so that the window promises no candidate, and its check answers why there is none (RPI.68, RPI.73).
#[test]
fn a_stage_is_read_and_its_check_says_why_it_is_no_program() {
    let editor = Editor::new();
    let examples = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/examples");
    for (file, module, draws) in [
        ("stages/01_hopf_rings.6cs", "hopf_rings", "map"),
        ("stages/05_cap_shell_colours.6cs", "cap_shell_colours", "colour"),
        ("glsl/01_angle_ball.6cs", "angle_ball", "map"),
        ("glsl/02_angle_rings.6cs", "angle_rings", "colour"),
    ] {
        editor.set_text(&std::fs::read_to_string(examples.join(file)).unwrap().replace("\r\n", "\n"));
        let read = editor.diagnose();
        assert_eq!((field(&read, "verdict"), field(&read, "module")), ("checked", module), "{}", read.canonical());
        assert_eq!(read.get("exports"), Some(&Value::Array(vec![Value::String("main".into())])), "{file}");
        assert_eq!(read.get("draws"), Some(&Value::String(draws.into())), "{file}");
        let (code, error) = editor.check();
        assert_eq!(code, M6E_E_REFUSED, "{error}");
        assert_eq!(field(&parse(&error), "code"), "LG2:type.stage_rule_violation", "{file}: {error}");
        assert!(error.contains("a stage is never a run's entry"), "{file}: {error}");
    }
    editor
        .set_text("edition \"6cs-1\";\nmodule m requires [];\n\nexport fn f() -> Nat effects [] {\n    return 1;\n}\n");
    assert_eq!(editor.diagnose().get("draws"), None);
}

/// What must never happen (point 5): a stage whose declared `ops` is smaller than its counted work must never read as
/// `checked` in the editor and only be refused when drawn.
#[test]
fn a_stage_with_too_few_ops_is_refused_by_the_editors_check() {
    let editor = Editor::new();
    let examples = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/examples");
    for (file, from) in [("stages/01_hopf_rings.6cs", "ops 193"), ("glsl/01_angle_ball.6cs", "ops 86")] {
        let text = std::fs::read_to_string(examples.join(file)).unwrap().replace("\r\n", "\n");
        let too_small = text.replacen(from, "ops 1", 1);
        assert_ne!(text, too_small, "{file}");
        editor.set_text(&too_small);
        let read = editor.diagnose();
        assert_eq!(field(&read, "verdict"), "refused", "{file}: {}", read.canonical());
        let diags = read.get("diagnostics").and_then(Value::as_array).expect("diagnostics");
        assert!(!diags.is_empty(), "{file}: {}", read.canonical());
        assert_eq!(field(&diags[0], "code"), "LG2:type.stage_rule_violation", "{file}: {}", read.canonical());
        assert!(field(&diags[0], "summary").contains("below"), "{file}: {}", read.canonical());
        let line = diags[0].get("at").and_then(|at| at.get("line")).and_then(Value::as_i64);
        assert!(line.is_some_and(|n| n > 0), "{file}: {}", read.canonical());
    }
}

/// What must never happen (point 6): a stage that imports another module or stage must never read as `checked` in the
/// editor when the own view refuses stages with imports.
#[test]
fn a_stage_that_imports_another_module_is_refused_by_the_editors_check() {
    let editor = Editor::new();
    let examples = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/examples");
    let other_stage = std::fs::read_to_string(examples.join("glsl/01_angle_ball.6cs")).unwrap().replace("\r\n", "\n");
    let other_digest = c600_digest::sha256_hex(other_stage.as_bytes());
    let imported_words = "edition \"6cs-1\";\nstage vertex s ops 20 overdraw 108;\nimport m \"words\";\n\n\
                          export fn main(x: Approx<P24>, y: Approx<P24>, z: Approx<P24>, w: Approx<P24>) \
                          -> record { x: Approx<P24>, y: Approx<P24>, z: Approx<P24> } effects [] {\n\
                              return record { x = x, y = y, z = z };\n}\n";
    let imported_stage = imported_words.replace("import m \"words\";", &format!("import h \"{other_digest}\";"));
    for (label, text) in [("shipped module", imported_words), ("stage digest", imported_stage.as_str())] {
        editor.set_text(text);
        let read = editor.diagnose();
        assert_eq!(field(&read, "verdict"), "refused", "{label}: {}", read.canonical());
        let diags = read.get("diagnostics").and_then(Value::as_array).expect("diagnostics");
        assert!(
            diags.iter().any(|d| field(d, "code") == "LG2:type.stage_rule_violation"
                && d.get("at").and_then(|at| at.get("line")).and_then(Value::as_i64) == Some(3)),
            "{label}: {}",
            read.canonical()
        );
    }
}
