//! Flow 3 (K2's package P6), headless and through the C interfaces: a tool that the solver wrote goes from its source text
//! to a committed twist, and its origin goes with it. What it proposes is a preview that names its source, and only the
//! solver previews and commits it. A tool of another author is refused with the host's reason, a cancelled run and a
//! failed one leave the last valid result and the puzzle, and a change between the run and the preview voids the result in
//! words. The runs are the runtime's own process; every key is synthetic and every frame a fake core's, so none of this is
//! Windows, input or GPU evidence.

mod driver;

use std::time::{Duration, Instant};

use c600_digest::sha256_hex;
use c600_kernel::json::Value;
use c600_run::provenance;
use c600_shell_editor::M6E_E_REFUSED;
use c600_shell_host::turns::Puzzle;
use c600_shell_host::*;
use driver::*;

/// The solver's own tool of the wiring benchmark (B6): it proposes a word.
const TRY: &str = "edition \"6cs-1\";\nmodule mine requires [];\n\n\
    export command tryword() -> record { base: Text, id: Text } effects [preview] {\n    \
    let r = propose(word[1, 3], target(\"operation.preview\"));\n    \
    return record { base = receipt_base(r), id = receipt_id(r) };\n}\n";
const TRY_ROW: &str = "tool.mine.tryword";
/// A tool that only returns a word.
const SHOWN: &str = "edition \"6cs-1\";\nmodule theirs requires [];\n\n\
    export command shown() -> Word effects [] {\n    return word[1, 3];\n}\n";
/// A long pure run with no host call: only a cancel ends it in this test's time.
const SPIN: &str = "edition \"6cs-1\";\nmodule slow requires [];\n\n\
    fn spin(n: Nat, top: Nat) -> Nat effects [] {\n    return match exact_less(n, top) {\n        \
    true => exact_add(spin(exact_add(n, 1), top), spin(exact_add(n, 1), top));\n        _ => 0;\n    };\n}\n\n\
    export command forever() -> Nat effects [] {\n    return spin(0, 64);\n}\n";

/// Installs `source`'s entry in the session with its document and its row, and gives the editor's program and digest.
fn install(host: &Host, editor: &Editor, source: &str, entry: &str) -> (String, Value) {
    let (document, program) = editor.program(source, entry);
    assert_eq!(host.set_program(&program), M6H_OK, "{}", host.error());
    host.text(&document);
    let _ = host.register(field(&program, "module"), entry, entry, "");
    (document, program)
}

/// The invocation's job of a row that runs.
fn start(host: &Host, row: &str) -> u64 {
    let (receipt, job) = host.invoke(row);
    assert_eq!(status(&receipt), "running", "{}", receipt.canonical());
    job
}

#[test]
fn an_own_tool_goes_from_source_to_a_committed_twist_with_its_origin() {
    let (host, editor) = (Host::open("own"), Editor::new());
    let (document, program) = install(&host, &editor, TRY, "tryword");
    let solved = host.digest();
    let job = start(&host, TRY_ROW);
    let (_, run, result) = host.ran();
    assert_eq!((field(&run, "status"), run.get("job")), ("completed", Some(&Value::Int(job as i64))), "{run:?}");

    // The result names the version that ran, its class and the word's block, which holds the same names.
    let named =
        ["module", "entry", "author", "closure", "source"].map(|key| (field(&result, key), field(&program, key)));
    assert!(named.iter().all(|(result, program)| result == program), "{named:?}");
    assert_eq!((field(&result, "author"), field(&result, "profile")), ("own", "solving"));
    assert_eq!((field(&result, "source"), field(&result, "document")), (&*sha256_hex(TRY.as_bytes()), &*document));
    assert_eq!((result.get("word"), field(&result, "state")), (Some(&word(&[1, 3])), "draft"), "{result:?}");
    let block = provenance::read(field(&result, "block").as_bytes()).expect("the word's block");
    let origin = (provenance::field::author(&block), provenance::field::producer(&block));
    assert_eq!(origin, ("own", "program"), "{result:?}");
    assert!(field(&result, "block").contains(field(&program, "source")), "the block names the module");
    assert!(field(&result, "block").contains("tryword"), "the block names the entry");

    // The program chose, previewed and executed nothing: without the solver's keys no frame and no key commits its word.
    host.present();
    assert_eq!(host.press(COMMIT_KEY).press, M6H_PRESS_NONE);
    assert_eq!((host.digest(), field(&host.programs().1, "state")), (solved.clone(), "draft"));

    // The solver previews the draft and commits the preview: one commit, of the tool's word, and the origin stays.
    host.press(PREVIEW_KEY);
    host.present();
    let shown = host.programs().1;
    assert_eq!((field(&shown, "state"), shown.get("block")), ("preview", result.get("block")), "{shown:?}");
    assert_eq!(host.digest(), solved, "a preview changes no state");
    assert_eq!(host.press(COMMIT_KEY).press, M6H_PRESS_OTHER, "the commit changed the head");
    host.present();
    let done = host.programs().1;
    assert_eq!((field(&done, "state"), done.get("preview")), ("committed", shown.get("preview")), "{done:?}");
    assert_eq!((done.get("block"), field(&done, "author")), (result.get("block"), "own"));
    assert!(field(&done, "commit").starts_with('e'), "{done:?}");
    assert_ne!(host.digest(), solved);
    // The draft went with the commit, so the same key previews and commits nothing again.
    let head = host.digest();
    host.press(PREVIEW_KEY);
    host.present();
    host.press(COMMIT_KEY);
    assert_eq!(host.digest(), head, "one press, one commit");
    let control = host.close();
    assert_eq!(control.get("other_changes"), Some(&Value::Int(1)), "{}", control.canonical());
}

#[test]
fn a_tool_of_another_author_is_refused_with_the_hosts_reason() {
    let (host, editor) = (Host::open("imported"), Editor::new());
    let (_, own) = editor.program(TRY, "tryword");
    // The check of another person's proposing tool already refuses it.
    let imported = "a tool of class `imported` prepares no preview in a solving session";
    let unknown = "author `unknown` is never approved";
    for (author, reason) in [("imported", imported), ("unknown", unknown)] {
        editor.set_author(author);
        let (code, error) = editor.check("tryword");
        assert_eq!(code, M6E_E_REFUSED, "{error}");
        assert_eq!(field(&parse(&error), "code"), "LG3:capability.not_granted");
        assert!(error.contains(reason), "{error}");
        // And so does the host, whatever a library handed over; a program that names no author is not the solver's.
        let mut claimed = own.as_object().unwrap().clone();
        claimed.insert("author".to_owned(), Value::String(author.to_owned()));
        assert_eq!(host.set_program(&Value::Object(claimed.clone())), M6H_E_HOST, "{author}");
        assert!(host.error().contains(reason), "{}", host.error());
        claimed.remove("author");
        assert_eq!(host.set_program(&Value::Object(claimed)), M6H_E_HOST);
        assert!(host.error().contains(unknown), "{}", host.error());
    }
    // A text that is not the activated version is no program either.
    let mut other = own.as_object().unwrap().clone();
    other.insert("closure".to_owned(), Value::String("0".repeat(64)));
    assert_eq!(host.set_program(&Value::Object(other)), M6H_E_HOST);
    assert!(host.error().starts_with("EV1:input.module_not_checked"), "{}", host.error());

    // A word that an imported tool returns is shown, with the host's reason, and never becomes a draft.
    editor.set_author("imported");
    install(&host, &editor, SHOWN, "shown");
    let solved = host.digest();
    start(&host, "tool.theirs.shown");
    let (_, run, result) = host.ran();
    assert_eq!((field(&run, "status"), field(&result, "state")), ("completed", "value"), "{run:?} {result:?}");
    assert_eq!((result.get("word"), result.get("record")), (Some(&word(&[1, 3])), Some(&Value::Null)));
    assert_eq!(field(&result, "code"), "LG3:capability.not_granted");
    assert!(field(&result, "detail").contains("`imported`"), "{result:?}");
    host.press(PREVIEW_KEY);
    host.present();
    host.press(COMMIT_KEY);
    assert_eq!(host.digest(), solved);
}

/// A row keeps a word only when its program can give the solver one: a tool that returns a number, and an imported one,
/// keep a query row, whose run changes nothing. A row keeps its kind, so a later version with a word is refused in words
/// and the active version stays.
#[test]
fn a_row_keeps_a_word_only_when_its_program_can_give_one() {
    let (host, editor) = (Host::open("kinds"), Editor::new());
    let kind = |row: &str| {
        let palette = host.palette();
        let entries = palette.get("entries").and_then(Value::as_array).unwrap();
        field(entries.iter().find(|entry| field(entry, "row") == row).expect("the row"), "kind").to_owned()
    };
    install(&host, &editor, TRY, "tryword");
    let count = SHOWN.replace("theirs", "count").replace("Word", "Nat").replace("word[1, 3]", "42");
    let (_, counted) = install(&host, &editor, &count, "shown");
    editor.set_author("imported");
    install(&host, &editor, SHOWN, "shown");
    editor.set_author("own");
    let kinds = [TRY_ROW, "tool.count.shown", "tool.theirs.shown"].map(kind);
    assert_eq!(kinds, ["workspace", "query", "query"]);

    let (_, words) = editor.program(&SHOWN.replace("theirs", "count"), "shown");
    assert_eq!(host.set_program(&words), M6H_E_HOST);
    let reason =
        "KN5:input.overlay_row_conflict: `tool.count.shown` is registered as a row that keeps no word; give the \
                  entry another name";
    assert_eq!(host.error(), reason);
    start(&host, "tool.count.shown");
    let (_, run, result) = host.ran();
    assert_eq!(
        (field(&run, "status"), field(&result, "output")),
        ("completed", "{\"int\":\"42\"}\n"),
        "{run:?} {result:?}"
    );
    assert_eq!(result.get("closure"), counted.get("closure"), "the active version stays");
}

/// The research tier gives a solving session nothing, not even through the solver's own document: a shipped research
/// module's functions are outside the base tier, and changed bytes under its name are not that module (OV-5, BND.64).
#[test]
fn an_own_tool_gets_no_research_output_in_a_solving_session() {
    let editor = Editor::new();
    let shipped = include_str!("../../../../rust/c600-library/src/research_slp.6cs").replace("\r\n", "\n");
    for (text, reason) in [
        (shipped.clone(), "is outside the admitted base tier (OV-5, BND.64, BND.67)"),
        (format!("{shipped}\n"), "takes a shipped module's name but is not its shipped bytes (OV-5, BND.21, BND.64)"),
    ] {
        editor.set_text(&text);
        let (code, error) = editor.check("program_word");
        assert_eq!(code, M6E_E_REFUSED, "{error}");
        assert_eq!(field(&parse(&error), "code"), "LG3:capability.not_granted", "{error}");
        assert!(error.contains(reason), "{error}");
    }
}
#[test]
fn a_cancelled_run_leaves_the_last_result_and_the_puzzle() {
    let (host, editor) = (Host::open("cancelled"), Editor::new());
    install(&host, &editor, TRY, "tryword");
    start(&host, TRY_ROW);
    let (_, _, before) = host.ran();
    assert_eq!(field(&before, "state"), "draft", "{before:?}");
    let solved = host.digest();

    let (document, _) = (field(&before, "document").to_owned(), install(&host, &editor, SPIN, "forever"));
    host.text(&document);
    // The other document voided the first result; run the tool again for one that holds.
    start(&host, TRY_ROW);
    let (_, _, before) = host.ran();
    assert_eq!(field(&before, "state"), "draft", "{before:?}");

    // Cancelled at its first frame, long before its budget ends it.
    let job = start(&host, "tool.slow.forever");
    host.present();
    assert_eq!(field(&host.programs().0, "status"), "running");
    assert!(host.cancel(job), "{}", host.answer().canonical());
    let (_, run, result) = host.ran();
    assert_eq!((field(&run, "status"), run.get("job")), ("cancelled", Some(&Value::Int(job as i64))), "{run:?}");
    assert_eq!((&result, host.digest()), (&before, solved.clone()), "the last valid result and the puzzle stay");

    // Left alone, the run ends at its step budget. The frame thread goes on while it runs, and a failed run leaves the
    // last result and the puzzle too.
    start(&host, "tool.slow.forever");
    let (mut frames, mut longest) = (0, Duration::ZERO);
    while field(&host.programs().0, "status") == "running" {
        let one = Instant::now();
        host.present();
        longest = longest.max(one.elapsed());
        frames += 1;
    }
    assert!(frames > 10 && longest < Duration::from_millis(200), "{frames} frames, the longest {longest:?}");
    let (_, run, result) = host.ran();
    assert_eq!((field(&run, "status"), field(&run, "code")), ("failed", "KN7:budget.steps"), "{run:?}");
    assert_eq!((&result, host.digest()), (&before, solved));

    // So does a run that no runtime can start.
    let program = editor.program(SPIN, "forever").1.canonical();
    let nowhere = "";
    // SAFETY: a live handle and readable bytes.
    let code = unsafe {
        programs::m6h_set_program(host.host, program.as_ptr(), program.len(), nowhere.as_ptr(), nowhere.len())
    };
    host.ok(code, "a program without a runtime");
    start(&host, "tool.slow.forever");
    let (_, run, result) = host.ran();
    assert_eq!((field(&run, "status"), field(&run, "detail")), ("failed", "no runtime is loaded"), "{run:?}");
    assert_eq!(result, before);
    // The kept draft still previews and commits.
    host.press(PREVIEW_KEY);
    host.present();
    assert_eq!(host.press(COMMIT_KEY).press, M6H_PRESS_OTHER);
    assert_eq!(field(&host.programs().1, "state"), "committed");
}

#[test]
fn a_change_between_the_run_and_the_preview_voids_the_result_in_words() {
    let (host, editor) = (Host::open("stale"), Editor::new());
    let (document, _) = install(&host, &editor, TRY, "tryword");
    let void = |what: &str| {
        let result = host.programs().1;
        let detail = format!("the {what} changed after the run started, so its result is void");
        assert_eq!((field(&result, "state"), field(&result, "detail")), ("void", &*detail), "{result:?}");
        // The key previews nothing, and nothing commits.
        let head = host.digest();
        host.press(PREVIEW_KEY);
        host.present();
        host.press(COMMIT_KEY);
        assert_eq!((host.digest(), field(&host.programs().1, "state")), (head, "void"));
    };

    // The document.
    start(&host, TRY_ROW);
    assert_eq!(field(&host.ran().2, "state"), "draft");
    host.text(field(&editor.set_text(&format!("{TRY}\n")), "digest"));
    void("document");
    host.text(&document);

    // The state, by a twist of the solver's.
    start(&host, TRY_ROW);
    assert_eq!(field(&host.ran().2, "state"), "draft");
    assert_eq!(host.press("KeyJ").press, M6H_PRESS_COMMITTED);
    void("state");

    // The document while the run goes on: the run's end counts for nothing, and the last result stays as it was.
    start(&host, TRY_ROW);
    host.text(field(&editor.set_text(SHOWN), "digest"));
    let (_, run, _) = host.ran();
    let words = "the document changed after the run started, so its result is void";
    assert_eq!((field(&run, "status"), field(&run, "detail")), ("void", words), "{run:?}");

    // The session: another one holds neither the result nor the program.
    host.text(&document);
    start(&host, TRY_ROW);
    host.switch("stale-next", Puzzle::JumbleOff);
    assert_eq!(host.programs(), (Value::Null, Value::Null));
    host.press(PREVIEW_KEY);
    host.present();
    assert_eq!(host.press(COMMIT_KEY).press, M6H_PRESS_NONE);
}
