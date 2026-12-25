//! LP4-3's write-check-run flow, headless: the editor library and the host library through their C interfaces, as the
//! shell's panel drives them, over the bridge's C shim and the fake core. The solver types a macro with an error and
//! sees its diagnostic, fixes it, checks it, activates it explicitly, runs it as a program job from the palette and by
//! its key in the runtime's own process, sees the word it returned as the preview, commits the preview by the key route's
//! token and undoes the commit. Every step that reaches the session goes through the command layer: the invocations
//! through the shell, the run's end as the job's result with its preview, the commit and the undo as rows the keys
//! invoke. `tests/tool.rs` follows a tool's origin and its refusals. Every key event here is synthetic and every
//! frame a fake core's; none of this is Windows, input or GPU evidence.

mod driver;

use std::ptr;

use c600_kernel::json::Value;
use c600_shell_editor::*;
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
    assert_eq!(m6e_abi_version(), 3);
    assert_eq!(m6h_abi_version(), 17);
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

    // Run by its key: the same word. While the editor's text field has the focus, a twist key types and reaches no row.
    host.focus(M6H_FOCUS_TEXT);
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
    std::thread::sleep(std::time::Duration::from_millis(300));
    let committed = host.press(COMMIT_KEY);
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
/// Full-only pure entry (its approval names 600-cell-Full with no menu), registered as an overlay row on a Jumble-on
/// session and invoked, fails with `KN1:input.identity_mismatch` before it binds or runs, and leaves no result. The same
/// module's job in a Jumble-off session runs.
#[test]
fn a_job_from_a_jumble_on_session_is_refused_before_its_entry_runs() {
    let editor = Editor::new();
    let (document, program) = editor.program(&BROKEN.replace("true", FIX));

    let host = Host::open_puzzle("freeze-02-on", Puzzle::JumbleOn);
    host.text(&document);
    // No child is even started: this runtime does not exist, and the reason is the identity's, not its.
    assert_eq!(host.set_program_at(&program, "no runtime"), M6H_OK, "{}", host.error());
    assert_eq!(host.register("flow", "shown", "Show the flow word", ""), M6H_OK, "{}", host.error());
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
