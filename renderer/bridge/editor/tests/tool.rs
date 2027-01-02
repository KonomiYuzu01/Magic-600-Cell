//! Flow 3 (K2's package P6), headless and through the C interfaces: a tool that the solver wrote goes from its source text
//! to a committed twist, and its origin goes with it. What a run gives becomes the preview inside the command that started
//! it, names its source and is committed by the solver only; the run itself changes nothing that the session holds. The
//! digests of the words that it gave stand beside the journal, so that they stay the script's. The host keeps how a document
//! came and refuses a program that says something else. A cancelled run and a failed one leave the last valid result and
//! the puzzle, and a change between the run's start and its end voids it in words. The runs are the runtime's own process,
//! and the session is the product's own; every key is synthetic and every frame a fake core's, so none of this is Windows,
//! input or GPU evidence.

#[path = "../../host/tests/clock/mod.rs"]
mod clock;
mod driver;

use std::cell::Cell;
use std::path::Path;
use std::ptr;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use c600_digest::{sha256, sha256_hex};
use c600_kernel::json::{self, Value};
use c600_module::{resolve, Files, Identity, Manifest};
use c600_run::provenance;
use c600_shell_editor::{M6E_E_REFUSED, M6E_OK};
use c600_shell_host::computing::PreviewStep;
use c600_shell_host::results::{m6h_job_result, m6h_jobs};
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
const SPIN_ROW: &str = "tool.slow.forever";
/// A tool that reads the session's journal, which the frame thread answers: it waits for the next pump.
const PAGED: &str = "edition \"6cs-1\";\nmodule paged requires [];\n\n\
    export command last() -> record { entries: List<record { event: Text, exit: Text, kind: Text, letters: Nat, \
    solved: Bool }>, next: Text } effects [snapshot] {\n    \
    return read_snapshot<record { entries: List<record { event: Text, exit: Text, kind: Text, letters: Nat, \
    solved: Bool }>, next: Text }>(\"journal\", record { cursor = \"\", from = \"\", limit = 8 });\n}\n";
const PAGED_ROW: &str = "tool.paged.last";

#[test]
fn choices_and_positions_share_the_launch_copy() {
    let source = r#"edition "6cs-1";
module mine requires [];
export command locate() -> Int effects [snapshot] {
    let c = read_snapshot<record {
        buffer_a: List<Nat>, buffer_b: List<Nat>, locked_orbits: List<Nat>, orbit: List<Nat>,
        picked: List<Nat>, target: List<Nat>, wanted: List<Nat> }>("choices", ());
    let rows = read_snapshot<List<record { home: List<Nat>, orbit: Int,
        piece: Nat, position: Int, slots: List<Nat> }>>("positions", c.wanted);
    return index(rows, 0).position;
}
"#;
    let (host, editor) = (Host::open("choices"), Editor::new());
    install(&host, &editor, source);
    let choose = |row: &str, args: &str| {
        let (receipt, _) = host.invoke_with(row, args);
        assert_eq!(status(&receipt), "completed", "{receipt:?}");
    };
    choose("orbit.switch", r#"{"orbit":33}"#);
    choose("target.current.set", r#"{"piece":364,"destination":431}"#);
    let row = "tool.mine.locate";
    start(&host, row);
    let (run, result) = host.ran();
    assert_eq!(field(&run, "status"), "completed", "{run:?}");
    assert_eq!(field(&result, "output"), "{\"int\":\"364\"}\n");
    choose("buffer.assign", r#"{"role":"B","position":237}"#);
    host.present();
    assert_eq!(field(&host.programs().1, "state"), "void");
    start(&host, row);
    host.present();
    choose("buffer.assign", r#"{"role":"A","position":115}"#);
    assert_eq!(field(&host.ran().0, "status"), "void");
}
/// A module of the research tier.
const RESEARCH: &str = include_str!("../../../../rust/c600-library/src/research_slp.6cs");
/// Far below the timeouts of 60 s that end a start or a run too, and far above what a stop takes on a busy machine.
const SOON: Duration = Duration::from_secs(20);

/// Tells the host the document, installs the active program and registers its rows, as the panel does; the document's
/// digest and the program.
fn install(host: &Host, editor: &Editor, source: &str) -> (String, Value) {
    let (document, program) = editor.program(source);
    host.text(&document);
    give(host, &program);
    (document, program)
}

/// Gives the open session `program` with its rows.
fn give(host: &Host, program: &Value) {
    assert_eq!(host.set_program(program), M6H_OK, "{}", host.error());
    for entry in program.get("entries").and_then(Value::as_array).expect("the entries") {
        let entry = entry.as_str().unwrap();
        let _ = host.register(field(program, "module"), entry, entry, "");
    }
}

/// The invocation's job of a row that runs.
fn start(host: &Host, row: &str) -> u64 {
    let (receipt, job) = host.invoke(row);
    assert_eq!(status(&receipt), "running", "{}", receipt.canonical());
    job
}

/// Invokes `row` and presents frames until its run goes on: a run that was stopped ends before the next one starts.
fn begin(host: &Host, row: &str) {
    let job = Value::Int(start(host, row) as i64);
    clock::wait_until(&format!("{row}: run starts"), || {
        let run = host.programs().0;
        if run.get("job") == Some(&job) {
            return Ok(());
        }
        host.present();
        Err(run.canonical())
    });
}

/// `program` with `key` as `value`, or without it.
fn with(program: &Value, key: &str, value: Option<Value>) -> Value {
    let mut fields = program.as_object().expect("a program").clone();
    fields.remove(key);
    fields.extend(value.map(|value| (key.to_owned(), value)));
    Value::Object(fields)
}

fn text(text: &str) -> Value {
    Value::String(text.to_owned())
}

fn texts(texts: &[&str]) -> Value {
    Value::Array(texts.iter().map(|one| text(one)).collect())
}

/// A program as an editor's library would hand it over that checked nothing.
fn unchecked(source: &str, module: &str, entries: &[&str], author: &str) -> Value {
    let manifest = Manifest {
        module: module.to_owned(),
        edition: "6cs-1".to_owned(),
        source: sha256(source.as_bytes()),
        dependencies: Vec::new(),
        capabilities: Vec::new(),
        boundary: None,
        principle: None,
        supports: vec![Identity::full()],
    }
    .bytes();
    let files = Files::new().with("src/root.6cs", source.as_bytes());
    let lock = resolve(&manifest, &files).expect("the lock").bytes();
    let utf8 = |bytes: Vec<u8>| Value::String(String::from_utf8(bytes).unwrap());
    json::object([
        ("module", text(module)),
        ("entries", texts(entries)),
        ("author", text(author)),
        ("closure", text(&"0".repeat(64))),
        ("file", text("src/root.6cs")),
        ("manifest", utf8(manifest)),
        ("lock", utf8(lock)),
        ("text", text(source)),
    ])
}

/// The host refuses `program` with `reason`.
#[track_caller]
fn refused(host: &Host, program: &Value, reason: &str) {
    assert_eq!(host.set_program(program), M6H_E_HOST, "{reason}");
    assert!(host.error().contains(reason), "{reason}: {}", host.error());
}

/// The open session has no row `row`.
fn unknown(host: &Host, row: &str) {
    let mut job = 0;
    // SAFETY: a live handle, readable bytes, no arguments and a writable ID.
    let code = unsafe { m6h_invoke(host.host, row.as_ptr(), row.len(), std::ptr::null(), 0, &mut job) };
    assert_eq!((code, host.error()), (M6H_E_HOST, format!("KN5:input.unknown_row: no row `{row}`")));
}

/// A copy of `program` that nobody else runs, so that its file can go only when no process of it runs.
fn copied(program: &Path, name: &str) -> String {
    let place = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("p6-{name}-{}.exe", std::process::id()));
    std::fs::copy(program, &place).expect("the copy");
    place.to_str().expect("a UTF-8 path").to_owned()
}

/// Waits until a process of the program at `path` runs.
#[track_caller]
fn started(path: &str) {
    clock::process_runs(Path::new(path));
}

/// Whether no process of the program at `path` runs within `wait`: Windows keeps a running program's file.
fn gone(path: &str, wait: Duration) -> bool {
    let deadline = Instant::now() + wait;
    while std::fs::remove_file(path).is_err() {
        if Instant::now() >= deadline {
            return false;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    true
}

/// A program of Windows that reads its input and never answers a runtime's greeting.
fn silent() -> Option<std::path::PathBuf> {
    std::env::var_os("SystemRoot").map(|root| Path::new(&root).join("System32").join("sort.exe"))
}

/// One tool's way to the puzzle in the open session: the run writes nothing but its word's digest beside the journal, its
/// word is the preview that names the tool, and the solver's commit is the session's one change, whose journal entry keeps
/// the word's block.
fn to_the_commit(host: &Host, program: &Value, document: &str) {
    // The words that runs handed out stand in a file of their own, by their digests, which decides nothing.
    let kept = || host.files().into_iter().filter(|(name, _)| name != "handed").collect::<Vec<_>>();
    let (head, written) = (host.digest(), kept());
    assert!(written.iter().any(|(_, bytes)| !bytes.is_empty()), "the journal is there: {written:?}");
    let job = start(host, TRY_ROW);
    let (run, result) = host.ran();
    assert_eq!((field(&run, "status"), run.get("job")), ("completed", Some(&Value::Int(job as i64))), "{run:?}");

    // The result names the version that ran, its class and the word's block, which holds the same names.
    let named = ["module", "author", "closure", "source"].map(|key| (field(&result, key), field(program, key)));
    assert!(named.iter().all(|(result, program)| result == program), "{named:?}");
    assert_eq!((field(&result, "author"), field(&result, "profile")), ("own", "solving"));
    assert_eq!((field(&result, "source"), field(&result, "document")), (&*sha256_hex(TRY.as_bytes()), document));
    assert_eq!((result.get("word"), field(&result, "state")), (Some(&word(&[1, 3])), "preview"), "{result:?}");
    let block = provenance::read(field(&result, "block").as_bytes()).expect("the word's block");
    let origin = (provenance::field::author(&block), provenance::field::producer(&block));
    assert_eq!(origin, ("own", "program"), "{result:?}");
    // The preview itself names the tool (OV-5's label).
    let label = result.get("label").expect("a label");
    let producer = label.get("program").expect("the producing program");
    assert_eq!((field(label, "author"), field(producer, "entry")), ("own", "tryword"), "{label:?}");
    assert_eq!(field(producer, "module"), field(program, "source"), "{label:?}");

    // The run changed nothing: no file of the session, no record, no step in a history, no revision.
    assert!(kept() == written, "a run changes no file of the session");
    let block = result.get("block").expect("the word's block");
    let journaled = host.journaled(block).len();
    let receipt = host.receipt();
    assert_eq!((field(&receipt, "row"), field(&receipt, "status")), (TRY_ROW, "completed"), "{receipt:?}");
    assert_eq!(receipt.get("before"), receipt.get("after"), "{receipt:?}");
    let history = receipt.get("history").expect("the histories");
    assert_eq!(field(history, "changed"), "none");
    for side in ["mechanical", "workspace", "desk"] {
        let side = history.get(side).unwrap();
        assert_eq!(side.get("before"), side.get("after"));
    }

    // Without a frame no key commits it, and without the solver's key no frame does.
    assert_eq!(host.press(COMMIT_KEY).press, M6H_PRESS_NONE);
    host.present();
    assert_eq!((host.digest(), field(&host.programs().1, "state")), (head.clone(), "preview"));

    // The solver commits the preview: one commit, of the tool's word, and the origin stays.
    assert_eq!(host.commit(), M6H_PRESS_OTHER, "the commit changed the head");
    let done = host.programs().1;
    assert_eq!((field(&done, "state"), done.get("preview")), ("committed", result.get("preview")), "{done:?}");
    assert_eq!((done.get("block"), field(&done, "author")), (result.get("block"), "own"));
    assert!(field(&done, "commit").starts_with('e'), "{done:?}");
    assert_eq!(host.journaled(block).len(), journaled + 1, "the commit keeps the word's block");
    let after = host.digest();
    assert_ne!(after, head);
    // Nothing is left to preview or to commit: neither key of the code field finds anything.
    host.focus(M6H_FOCUS_EDITOR);
    assert_eq!([COMMIT_KEY, EDITOR_COMMIT_KEY].map(|key| host.press(key).press), [M6H_PRESS_NONE; 2]);
    host.focus(M6H_FOCUS_PUZZLE);
    assert_eq!((host.commit(), host.digest()), (M6H_PRESS_NONE, after), "one press, one commit");
}

/// The whole way in a new session, in the same session reopened and in another one after a switch: every session of the
/// product has the reader that admits the word, and none keeps a program of the one before.
#[test]
fn an_own_tool_goes_from_source_to_a_committed_twist_with_its_origin() {
    let (host, editor) = (Host::open("own"), Editor::new());
    let (document, program) = install(&host, &editor, TRY);
    let mut sessions = vec![host.session()];
    to_the_commit(&host, &program, &document);
    let next: [&dyn Fn(); 2] = [&|| host.reopen(), &|| host.switch("own-next", Puzzle::JumbleOff)];
    for next in next {
        next();
        // By its token the panel knows that the session is another, whose rows and programs it must give again.
        assert!(!sessions.contains(&host.session()), "{sessions:?}");
        sessions.push(host.session());
        assert_eq!(host.programs(), (Value::Null, Value::Null));
        unknown(&host, TRY_ROW);
        give(&host, &program);
        to_the_commit(&host, &program, &document);
    }
    let control = host.close();
    assert_eq!(control.get("other_changes"), Some(&Value::Int(1)), "{}", control.canonical());
}

/// The preview of a script's word, and the note beside the journal after its commit, name the open script and the source
/// that ran. The document's name is that of its file, never the file's path, and a text that no open script holds has none.
#[test]
fn a_scripts_word_names_its_document_and_its_source() {
    let (host, editor) = (Host::open("document"), Editor::new());
    let folder = fresh("document-scripts");
    std::fs::create_dir_all(&folder).expect("a folder");
    std::fs::write(Path::new(&folder).join("mine.6cs"), TRY.replace('\n', "\r\n")).expect("the script's file");
    let source = sha256_hex(TRY.as_bytes());
    let named = |document: Value| {
        let parts = [("kind", text("script")), ("document", document), ("source", text(&source))];
        Value::Object(parts.map(|(key, value)| (key.to_owned(), value)).into_iter().collect())
    };
    let notes = |origin: &Value| {
        let written = format!("\"origin\":{}", origin.canonical()).into_bytes();
        let files = host.files();
        files.iter().filter(|(_, bytes)| bytes.windows(written.len()).any(|window| window == written)).count()
    };
    // No open script holds the text yet.
    let (_, program) = install(&host, &editor, TRY);
    start(&host, TRY_ROW);
    host.ran();
    assert_eq!(host.preview().get("origin"), Some(&named(Value::Null)));

    host.open_script(&folder, "mine.6cs");
    assert_eq!(host.set_program(&program), M6H_OK, "{}", host.error());
    start(&host, TRY_ROW);
    host.ran();
    let origin = named(text("mine.6cs"));
    assert_eq!(host.preview().get("origin"), Some(&origin));
    assert_eq!(notes(&origin), 0, "nothing is written before the solver's commit");
    assert_eq!(host.commit(), M6H_PRESS_OTHER);
    assert_eq!(notes(&origin), 1, "the note beside the journal");
    host.reopen();
    assert_eq!(notes(&origin), 1);
}

/// Types and commits the word: the source that its preview names, and how many commits name an author since.
fn typed(host: &Host, letters: &[i64]) -> (String, Option<Value>, [usize; 2]) {
    let recipe = json::object([("kind", text("word")), ("moves", word(letters))]);
    let draft = json::object([("recipe", Value::Array(vec![recipe]))]);
    let (receipt, _) = host.invoke_with("operation.preview", &json::object([("draft", draft)]).canonical());
    assert_eq!(status(&receipt), "running", "{}", receipt.canonical());
    host.computed();
    let shown = host.preview();
    let origin = shown.get("origin").unwrap();
    let authors = |author: &str| {
        let journal = String::from_utf8_lossy(&host.journal()).into_owned();
        journal.matches(&format!(r#""block":"{{\"author\":\"{author}\","#)).count()
    };
    let before = ["own", "imported"].map(authors);
    assert_eq!(host.commit(), M6H_PRESS_OTHER, "{letters:?}");
    let after = ["own", "imported"].map(authors);
    host.press(UNDO_KEY);
    let named = [after[0] - before[0], after[1] - before[1]];
    (field(origin, "kind").to_owned(), origin.get("source").cloned(), named)
}

/// Every word that a run hands out stays the script's when the solver types it, also when no preview was made of it: the
/// word of an imported tool, which is only shown, and the words inside a value. The preview and the journal have the run's
/// block, and the origin names the source. That holds in the session opened again, and a word that no run gave is the
/// solver's own. A run that is void hands out nothing.
#[test]
fn a_runs_word_typed_again_stays_the_scripts() {
    const SEVERAL: &str = "edition \"6cs-1\";\nmodule several requires [];\n\n\
        export command given() -> record { more: List<Word>, one: Word } effects [] {\n    \
        return record { more = list<Word>(word[7], word[9, 11]), one = word[5, 3] };\n}\n";
    let editor = Editor::new();
    let program = |source: &str, author: &str| {
        assert_eq!(editor.set_author(author), M6E_OK);
        editor.program(source)
    };
    for author in ["own", "imported"] {
        let host = Host::open(&format!("typed-again-{author}"));
        host.account(&fresh(&format!("typed-again-{author}-user")));
        let route = if author == "own" { "typed" } else { author };
        let theirs = |source: &str| {
            let origin = Some(text(&sha256_hex(source.as_bytes())));
            ("script".to_owned(), origin, ["own", "imported"].map(|class| usize::from(class == author)))
        };
        let own = ("typed".to_owned(), None, [0, 0]);
        // A script of another author runs once the solver agreed to it.
        let trusted = |source: &str| {
            if author == "imported" {
                // Each in a folder of its own: a file that is open already is not read again.
                let digest = sha256_hex(source.as_bytes());
                host.receives(&format!("typed-again-{}", &digest[..8]), source);
                host.came(&digest, "opened", "");
                host.trust(source);
            }
        };
        let run = |source: &str, row: &str| {
            let (document, program) = program(source, author);
            trusted(source);
            host.came(&document, route, "");
            give(&host, &program);
            start(&host, row);
            host.ran()
        };
        assert_eq!(typed(&host, &[5, 3]), own, "{author}: before any run");
        let (_, result) = run(SHOWN, "tool.theirs.shown");
        assert_eq!(field(&result, "state"), if author == "own" { "preview" } else { "value" }, "{result:?}");
        assert_eq!(typed(&host, &[1, 3]), theirs(SHOWN), "{author}");
        // The result of a word that no preview was made of has no block.
        let commits =
            result.get("block").filter(|block| **block != Value::Null).map(|block| host.journaled(block).len());
        assert_eq!(commits, (author == "own").then_some(1), "{author}: the typed word's commit has the run's block");

        let (_, result) = run(SEVERAL, "tool.several.given");
        assert_eq!((field(&result, "state"), result.get("word")), ("value", Some(&Value::Null)), "{result:?}");
        for letters in [&[5, 3][..], &[7], &[9, 11]] {
            assert_eq!(typed(&host, letters), theirs(SEVERAL), "{author}: {letters:?}");
        }
        assert_eq!(typed(&host, &[9, 11, 9]), own, "{author}: a longer word is another word");

        // A result that nobody was shown.
        let late = SHOWN.replace("theirs", "late").replace("1, 3", "13, 15");
        let (document, spin) = program(&late, author);
        trusted(&late);
        host.came(&document, route, "");
        give(&host, &spin);
        start(&host, "tool.late.shown");
        host.changed();
        assert_eq!(field(&host.ran().0, "status"), "void");
        assert_eq!(typed(&host, &[13, 15]), own, "{author}: a void run");

        host.reopen();
        assert_eq!(typed(&host, &[1, 3]), theirs(SHOWN), "{author}: after a restart");
        assert_eq!(typed(&host, &[9, 11]), theirs(SEVERAL), "{author}: after a restart");
        assert_eq!(typed(&host, &[13, 15]), own, "{author}: after a restart");
    }
}

/// Two tools whose names differ give the same word from the same state. The journal keeps each commit's own tool, in the
/// order of the commits, also when the session is opened again.
#[test]
fn the_journal_keeps_which_tool_gave_an_equal_word() {
    let (host, editor) = (Host::open("origins"), Editor::new());
    let head = host.digest();
    let mut results = Vec::new();
    for name in ["mine", "next"] {
        install(&host, &editor, &TRY.replace("mine", name));
        start(&host, &format!("tool.{name}.tryword"));
        let result = host.ran().1;
        assert_eq!(host.commit(), M6H_PRESS_OTHER, "{result:?}");
        results.push((host.digest(), result));
        host.press(UNDO_KEY);
        assert_eq!(host.digest(), head);
    }
    let [(one, first), (two, second)] = &results[..] else { panic!("two commits") };
    assert_eq!((one, first.get("word")), (two, second.get("word")), "the same word from the same state");
    let journaled = || [first, second].map(|result| host.journaled(result.get("block").expect("the word's block")));
    let places = journaled();
    assert!(matches!(&places, [one, two] if one.len() == 1 && two.len() == 1 && one < two), "{places:?}");
    host.reopen();
    assert_eq!(journaled(), places);
}

/// The host keeps how the document came, by the route that brought it, and takes class and entries from there: a program
/// that says something else is refused, and the class stays through typing, another version and another session until the
/// document is emptied.
#[test]
fn the_host_owns_the_class_of_a_document() {
    let (host, editor) = (Host::open("imported"), Editor::new());
    host.account(&fresh("imported-user"));
    let (own_document, own) = editor.program(TRY);
    let (shown_document, shown) = editor.program(SHOWN);
    let (next_document, next) = editor.program(&TRY.replace("mine", "next"));
    // Another person's version of the tool.
    let theirs = format!("{SHOWN}\n");
    let (their_document, as_own) = editor.program(&theirs);
    assert_eq!(editor.set_author("imported"), M6E_OK);
    let (_, imported) = editor.program(&theirs);
    let class = |named: &str, kept: &str| format!("names the author class `{named}`, and its text is `{kept}`");

    // Typed: a program that names another class, or none, is refused.
    host.text(&shown_document);
    refused(&host, &with(&shown, "author", Some(text("imported"))), &class("imported", "own"));
    refused(&host, &with(&shown, "author", None), &class("unknown", "own"));
    // A program of another text, of other entries or of another version is refused too.
    refused(&host, &own, "the program's text is not the text in the editor");
    for entries in [&[][..], &["shown", "shown"], &["other"]] {
        let program = with(&shown, "entries", Some(texts(entries)));
        refused(&host, &program, "the program's entries are not what `theirs` exports");
    }
    let other = with(&shown, "closure", Some(text(&"0".repeat(64))));
    refused(&host, &other, "EV1:input.module_not_checked: the program's text is not the version");
    give(&host, &shown);

    // The bytes that the solver typed stay theirs when somebody sends them. Another text that was imported is not the
    // solver's, whatever is typed after it, and the active version stays.
    host.came(&shown_document, "imported", "");
    give(&host, &shown);
    host.came(&their_document, "imported", "");
    refused(&host, &as_own, &class("own", "imported"));
    host.text(&own_document);
    refused(&host, &own, &class("own", "imported"));
    let proposer = with(&own, "author", Some(text("imported")));
    refused(&host, &proposer, "a tool of class `imported` prepares no preview in a solving session");
    host.text(&their_document);
    refused(&host, &imported, "another author wrote it, and you have not agreed to it");
    host.receives("imported", &theirs);
    host.came(&their_document, "opened", "");
    host.trust(&theirs);
    // What is typed into the opened script is not the solver's either.
    host.text(&own_document);
    refused(&host, &own, &class("own", "imported"));
    host.text(&their_document);
    assert_eq!(host.set_program(&imported), M6H_OK, "{}", host.error());
    assert_eq!(host.answer().get("previous"), shown.get("closure"), "{}", host.answer().canonical());

    // In the same session reopened and in another one the text is still imported.
    let others: [&dyn Fn(); 2] = [&|| host.reopen(), &|| host.switch("imported-next", Puzzle::JumbleOff)];
    for other in others {
        other();
        refused(&host, &as_own, &class("own", "imported"));
        give(&host, &imported);
    }

    // Its word is shown, with the host's reason, and never becomes a preview.
    let head = host.digest();
    start(&host, "tool.theirs.shown");
    let (run, result) = host.ran();
    assert_eq!((field(&run, "status"), field(&result, "state")), ("completed", "value"), "{run:?} {result:?}");
    assert_eq!((result.get("word"), result.get("preview")), (Some(&word(&[1, 3])), Some(&Value::Null)));
    assert_eq!(field(&result, "code"), "LG3:capability.not_granted");
    assert!(field(&result, "detail").contains("`imported`"), "{result:?}");
    assert_eq!((host.commit(), host.digest()), (M6H_PRESS_NONE, head));

    // An emptied document is the solver's again; the texts of before that an undo brings back are not.
    host.text(&sha256_hex(b""));
    host.text(&next_document);
    give(&host, &next);
    for (document, program) in [(&their_document, &as_own), (&own_document, &own)] {
        host.text(&sha256_hex(b""));
        host.text(document);
        refused(&host, program, &class("own", "imported"));
    }
    // A route that the host does not know is no author's.
    host.text(&sha256_hex(b""));
    host.came(&next_document, "pasted", "");
    refused(&host, &next, &class("own", "unknown"));
    refused(&host, &with(&next, "author", None), "author `unknown` is never approved");
}

/// A text that the session gives with one of its scripts was not typed there. It has the class that it had in this run of
/// the program; one that nobody told the host of counts as imported, as from a file, and so does what is typed into it. The
/// class starts anew with each script that is opened, and the host answers it, for the check in the editor. `record.rs` has
/// the class after a restart.
#[test]
fn an_opened_script_has_the_class_that_its_text_had() {
    let (host, editor) = (Host::open("opened"), Editor::new());
    let ((own_document, own), (shown_document, shown)) = (editor.program(TRY), editor.program(SHOWN));
    let (typed_document, typed) = editor.program(&SHOWN.replace("word[1, 3]", "word[1]"));
    let empty = sha256_hex(b"");
    let told = |document: &str, route: &str| {
        host.came(document, route, "");
        field(&host.answer(), "author").to_owned()
    };

    // A script from a file, and a change of it.
    assert_eq!(told(&shown_document, "opened"), "imported");
    refused(&host, &shown, "names the author class `own`, and its text is `imported`");
    assert_eq!(told(&typed_document, "typed"), "imported");
    refused(&host, &typed, "names the author class `own`, and its text is `imported`");

    // A new script is empty, and what the solver types into it is theirs, also when its tab comes back.
    assert_eq!(told(&empty, "opened"), "own");
    assert_eq!(told(&own_document, "typed"), "own");
    give(&host, &own);
    for (document, class) in [(&typed_document, "imported"), (&own_document, "own"), (&shown_document, "imported")] {
        assert_eq!(told(document, "opened"), class);
    }
    assert_eq!(told(&own_document, "opened"), "own");
    give(&host, &own);

    // A text whose digest has not come yet is nobody's own, and a run of the text before it is void.
    start(&host, TRY_ROW);
    assert_eq!(told("", "opened"), "imported");
    let (run, _) = host.ran();
    assert_eq!((field(&run, "status"), field(&run, "detail")), ("void", &*void("document")), "{run:?}");
    assert_eq!(told(&own_document, "typed"), "imported");

    // The bytes that the solver wrote here stay theirs when another person sends them back. A text that came first from
    // that person is not the solver's, and a fork keeps its lineage.
    assert_eq!(told(&empty, "opened"), "own");
    assert_eq!(told(&own_document, "imported"), "own");
    assert_eq!(told(&own_document, "opened"), "own");
    assert_eq!(told(&shown_document, "imported"), "imported");
    assert_eq!(told(&own_document, "typed"), "imported");
    assert_eq!(told(&own_document, "opened"), "own");
    assert_eq!(told(&empty, "typed"), "own");
    host.came(&sha256_hex(b"fork"), "forked", "[\"mine\",\"std\"]");
    for route in ["forked", "opened"] {
        let answer = host.answer();
        let lineage = answer.get("lineage").expect("a lineage").canonical();
        assert_eq!((field(&answer, "author"), &*lineage), ("forked_built_in", "[\"mine\",\"std\"]"), "{route}");
        assert_eq!(told(&own_document, "opened"), "own");
        host.came(&sha256_hex(b"fork"), "opened", "");
    }
}

/// The check of another person's proposing tool already refuses it, with the same reason as the host.
#[test]
fn a_tool_of_another_author_is_refused_with_the_hosts_reason() {
    let (host, editor) = (Host::open("authors"), Editor::new());
    let (document, own) = editor.program(TRY);
    let imported = "a tool of class `imported` prepares no preview in a solving session";
    let unknown = "author `unknown` is never approved";
    for (author, reason) in [("imported", imported), ("unknown", unknown)] {
        editor.set_author(author);
        let (code, error) = editor.check();
        assert_eq!(code, M6E_E_REFUSED, "{error}");
        assert_eq!(field(&parse(&error), "code"), "LG3:capability.not_granted");
        assert!(error.contains(reason), "{error}");
        host.came(&document, author, "");
        refused(&host, &with(&own, "author", Some(text(author))), reason);
    }
}

/// A fork is judged by the lineage that came with it, in the editor and in the host alike: a shipped parent of the base
/// tier is admitted, no parent reads unknown and a research parent is refused.
#[test]
fn a_fork_is_admitted_by_its_lineage_in_the_editor_and_in_the_host() {
    let (host, editor) = (Host::open("forks"), Editor::new());
    let research = "never a fork of the research-tier module `research_search`";
    for (lineage, reason) in [
        ("[]", "a forked built-in tool with an unrecorded parent reads unknown"),
        ("[\"research_search\"]", research),
        ("[\"theirs\",\"research_search\"]", research),
    ] {
        // A text keeps the lineage that it first came with, so each has its own.
        let source = format!("{TRY}{}", "\n".repeat(lineage.len()));
        let document = field(&editor.set_text(&source), "digest").to_owned();
        editor.set_fork("forked_built_in", lineage);
        let (code, error) = editor.check();
        assert!(code == M6E_E_REFUSED && error.contains(reason), "{lineage}: {error}");
        host.text(&sha256_hex(b""));
        host.came(&document, "forked", lineage);
        refused(&host, &unchecked(&source, "mine", &["tryword"], "forked_built_in"), reason);
    }
    editor.set_fork("forked_built_in", "[\"words\"]");
    let (document, fork) = editor.program(TRY);
    host.text(&sha256_hex(b""));
    host.came(&document, "forked", "[\"words\"]");
    give(&host, &fork);
    start(&host, TRY_ROW);
    let (run, result) = host.ran();
    assert_eq!((field(&run, "status"), field(&result, "state")), ("completed", "preview"), "{run:?} {result:?}");
    assert_eq!(field(result.get("label").unwrap(), "author"), "forked_built_in");
    // A text forked from a second tool has no lineage that the policy reads.
    host.came(&document, "forked", "[\"recipes\"]");
    refused(&host, &fork, "names the author class `forked_built_in`, and its text is `unknown`");
}

/// A tool's row keeps nothing, whatever its program returns, and so a later version may return something else.
#[test]
fn a_tools_row_keeps_nothing_whatever_it_returns() {
    let (host, editor) = (Host::open("kinds"), Editor::new());
    let kind = |row: &str| {
        let palette = host.palette();
        let entries = palette.get("entries").and_then(Value::as_array).unwrap();
        field(entries.iter().find(|entry| field(entry, "row") == row).expect("the row"), "kind").to_owned()
    };
    install(&host, &editor, TRY);
    let count = SHOWN.replace("theirs", "count").replace("Word", "Nat").replace("word[1, 3]", "42");
    install(&host, &editor, &count);
    assert_eq!([TRY_ROW, "tool.count.shown"].map(kind), ["query", "query"]);
    start(&host, "tool.count.shown");
    let (run, result) = host.ran();
    let shown = (field(&run, "status"), field(&result, "output"), field(&result, "state"));
    assert_eq!(shown, ("completed", "{\"int\":\"42\"}\n", "value"), "{run:?} {result:?}");
    assert_eq!((result.get("word"), result.get("code")), (Some(&Value::Null), Some(&Value::Null)));

    let (_, words) = install(&host, &editor, &SHOWN.replace("theirs", "count"));
    start(&host, "tool.count.shown");
    let (run, result) = host.ran();
    assert_eq!((field(&run, "status"), field(&result, "state")), ("completed", "preview"), "{run:?} {result:?}");
    assert_eq!(result.get("closure"), words.get("closure"));
}

/// The research tier gives a solving session nothing, not even through the solver's own document: a shipped research
/// module's functions are outside the base tier, and changed bytes under its name are not that module (OV-5, BND.64). The
/// host says the same when a library hands the text over unchecked, and a shipped name of the base tier fares no better.
#[test]
fn an_own_tool_gets_no_research_output_in_a_solving_session() {
    let (host, editor) = (Host::open("research"), Editor::new());
    let shipped = RESEARCH.replace("\r\n", "\n");
    let taken = SHOWN.replace("theirs", "words");
    let not_its_bytes = "takes a shipped module's name but is not its shipped bytes (OV-5, BND.21, BND.64)";
    for (source, module, reason) in [
        (shipped.clone(), "research_slp", "is outside the admitted base tier (OV-5, BND.64, BND.67)"),
        (format!("{shipped}\n"), "research_slp", not_its_bytes),
        (taken, "words", not_its_bytes),
    ] {
        let document = field(&editor.set_text(&source), "digest").to_owned();
        let (code, error) = editor.check();
        assert_eq!(code, M6E_E_REFUSED, "{error}");
        assert_eq!(field(&parse(&error), "code"), "LG3:capability.not_granted", "{error}");
        assert!(error.contains(reason), "{error}");
        let exports = editor.diagnose();
        let entries: Vec<&str> =
            exports.get("exports").and_then(Value::as_array).unwrap().iter().filter_map(Value::as_str).collect();
        host.text(&document);
        refused(&host, &unchecked(&source, module, &entries, "own"), reason);
        unknown(&host, &format!("tool.{module}.{}", entries[0]));
    }
}

/// A preview that the solver is shown stays: a later run says that it is open and gives its word as a value. One that no
/// frame has shown yet makes room.
#[test]
fn a_shown_preview_is_not_replaced_by_a_run() {
    let (host, editor) = (Host::open("shown"), Editor::new());
    let other = TRY.replace("mine", "second").replace("word[1, 3]", "word[5]");
    install(&host, &editor, TRY);
    install(&host, &editor, &other);
    start(&host, TRY_ROW);
    let first = host.ran().1;
    start(&host, "tool.second.tryword");
    let second = host.ran().1;
    assert_eq!((field(&first, "state"), field(&second, "state")), ("preview", "preview"), "{second:?}");
    assert_ne!(first.get("preview"), second.get("preview"));
    host.present();
    let shown = second.get("preview").and_then(Value::as_i64).unwrap();
    start(&host, TRY_ROW);
    let (run, third) = host.ran();
    assert_eq!((field(&run, "status"), field(&third, "state")), ("completed", "value"), "{run:?} {third:?}");
    assert_eq!(field(&third, "detail"), format!("preview {shown} is open"));
    // The solver commits the one they see.
    assert_eq!(host.commit(), M6H_PRESS_OTHER);
    assert_eq!(field(&host.programs().1, "detail"), void("state"));
}

#[test]
fn a_cancelled_run_leaves_the_last_result_and_the_puzzle() {
    let (host, editor) = (Host::open("cancelled"), Editor::new());
    install(&host, &editor, SPIN);
    install(&host, &editor, TRY);
    let solved = host.digest();
    start(&host, TRY_ROW);
    let before = host.ran().1;
    assert_eq!(field(&before, "state"), "preview", "{before:?}");

    // Cancelled at its first frame, long before its budget ends it.
    let job = start(&host, SPIN_ROW);
    host.present();
    assert_eq!(field(&host.programs().0, "status"), "running");
    assert!(host.cancel(job), "{}", host.answer().canonical());
    let (run, result) = host.ran();
    assert_eq!((field(&run, "status"), run.get("job")), ("cancelled", Some(&Value::Int(job as i64))), "{run:?}");
    assert_eq!((&result, host.digest()), (&before, solved.clone()), "the last valid result and the puzzle stay");

    // Left alone, the run stands at its step budget, and without a share it ends there. The frame thread goes on while it
    // runs, and a failed run leaves the last result and the puzzle too.
    begin(&host, SPIN_ROW);
    let mut frames = 0;
    while host.programs().0.get("stands") == Some(&Value::Null) {
        host.present();
        frames += 1;
    }
    assert!(frames > 10, "{frames} frames");
    no_share(&host);
    let (run, result) = host.ran();
    assert_eq!((field(&run, "status"), field(&run, "code")), ("failed", "KN7:budget.steps"), "{run:?}");
    assert_eq!((&result, host.digest()), (&before, solved));

    // So does a run that no runtime can start.
    let program = editor.program(TRY).1;
    assert_eq!(host.set_program_at(&program, ""), M6H_OK, "{}", host.error());
    start(&host, SPIN_ROW);
    let (run, result) = host.ran();
    assert_eq!((field(&run, "status"), field(&run, "detail")), ("failed", "no runtime is loaded"), "{run:?}");
    assert_eq!(result, before);
    // The preview still commits.
    assert_eq!(host.commit(), M6H_PRESS_OTHER);
    assert_eq!(field(&host.programs().1, "state"), "committed");
}

/// Waits until the newest run stands at its limit, and stops it there: the solver gives it no more (OV-11).
fn no_share(host: &Host) {
    let job = clock::wait_until("the run stands", || {
        host.present();
        let run = host.programs().0;
        let stands = run.get("stands").is_some_and(|stands| *stands != Value::Null);
        run.get("job").and_then(Value::as_i64).filter(|_| stands).ok_or_else(|| run.canonical())
    });
    assert!(host.cancel(job as u64), "{}", host.answer().canonical());
}

/// A run that left nothing says in words which limit or which error ended it, and at which line of the script. One that
/// the solver stopped has no reason, and the window says that they did it.
#[test]
fn a_run_that_left_nothing_says_why_and_at_which_line() {
    let (host, editor) = (Host::open("why"), Editor::new());
    let failing = [
        ("Nat effects []", "return index(list<Nat>(1, 2), 5);", "the list has nothing at that index"),
        ("Unit effects []", "return assert(exact_less(3, 2));", "the script's own check was false"),
        // This ends in an `assert` too, which is not the script's.
        ("Q5 effects []", "return q5_of(1, 0, 0);", "the Console has the code of the reason"),
        (
            "List<Int> effects [snapshot]",
            "return read_snapshot<List<Int>>(\"labels\", \"all\");",
            "the argument does not fit this read, or is missing",
        ),
    ];
    let mut script = SPIN.to_owned();
    for (n, (returns, body, _)) in failing.iter().enumerate() {
        script += &format!("\nexport command fails{n}() -> {returns} {{\n    {body}\n}}\n");
    }
    install(&host, &editor, &script);
    let ended = |entry: &str, stop: bool| {
        begin(&host, &format!("tool.slow.{entry}"));
        let job = host.programs().0.get("job").and_then(Value::as_i64).unwrap();
        assert!(!stop || host.cancel(job as u64), "{}", host.answer().canonical());
        if !stop && entry == "forever" {
            no_share(&host);
        }
        let run = host.ran().0;
        (field(&run, "status").to_owned(), run.get("detail").and_then(Value::as_str).map(str::to_owned))
    };
    let (status, limit) = ended("forever", false);
    let limit = limit.expect("a reason");
    let line = limit.strip_prefix("it reached a limit at line ").and_then(|rest| rest.split(':').next());
    assert!(status == "failed" && line.is_some_and(|line| ["5", "6"].contains(&line)), "{limit}");
    assert!(limit.ends_with(": one run may take 2,097,152 steps. Do less in one run"), "{limit}");
    for (n, (_, body, words)) in failing.iter().enumerate() {
        let line = 1 + script.lines().position(|line| line.trim() == *body).unwrap();
        let detail = format!("it failed at line {line}: {words}");
        assert_eq!(ended(&format!("fails{n}"), false), ("failed".to_owned(), Some(detail)));
    }
    assert_eq!(ended("forever", true), ("cancelled".to_owned(), None));
}

/// The reason of a run or a result that a change of `what` voided.
fn void(what: &str) -> String {
    format!("the {what} changed after the run started, so its result is void")
}

/// A run counts only for what it started on: a change that it meets voids it, whether the layer or the host sees it
/// first, also when it is taken back before the run's end is read.
#[test]
fn a_change_while_a_run_goes_on_voids_it_in_words() {
    let (host, editor) = (Host::open("stale"), Editor::new());
    install(&host, &editor, PAGED);
    let (document, _) = install(&host, &editor, TRY);
    let protect = |row: &str, args: &str| {
        let (receipt, _) = host.invoke_with(row, args);
        assert_eq!(status(&receipt), "completed", "{}", receipt.canonical());
    };
    let taken_back = || {
        host.changed();
        host.text(&document);
    };
    // Each call sets the other value, so that each is a change.
    let turn = Cell::new(false);
    let other = |one: &'static str, two: &'static str| if turn.replace(!turn.get()) { one } else { two };
    let changes: [(&str, &dyn Fn()); 5] = [
        // Typed and taken back: the digest is the old one again when the run's end is read.
        ("document", &taken_back),
        ("document", &|| host.text(&sha256_hex(SHOWN.as_bytes()))),
        ("state", &|| assert_eq!(host.press("KeyJ").press, M6H_PRESS_COMMITTED)),
        ("protection", &|| {
            protect("protection.orbit.set", other("{\"confirm\":true,\"orbits\":[1]}", "{\"orbits\":[1,2]}"))
        }),
        ("protection", &|| {
            let policy = other("{\"confirm\":true,\"policy\":\"net\"}", "{\"confirm\":true,\"policy\":\"strict\"}");
            protect("protection.policy.set", policy);
        }),
    ];
    for (what, change) in changes {
        for row in [TRY_ROW, PAGED_ROW] {
            host.text(&document);
            let last = host.programs().1;
            start(&host, row);
            host.present();
            // The end of the first tool waits here, unread; the other one waits for an answer that only a pump gives.
            std::thread::sleep(Duration::from_millis(1500));
            change();
            let (run, result) = host.ran();
            assert_eq!((field(&run, "status"), field(&run, "detail")), ("void", &*void(what)), "{row}: {run:?}");
            assert_eq!(result.get("job"), last.get("job"), "{what}: the last result is as it was");
            assert_eq!(host.commit(), M6H_PRESS_NONE, "{what}: no preview");
        }
    }
    // The next run stands on the new state of things.
    host.text(&document);
    start(&host, PAGED_ROW);
    let (run, result) = host.ran();
    assert_eq!((field(&run, "status"), field(&result, "state")), ("completed", "value"), "{run:?} {result:?}");
}

/// After the run's end a value is void as soon as something under it changes, and a preview when the session's side of it
/// does: the text may change on, since the preview names the version that ran.
#[test]
fn a_change_after_a_run_voids_its_result_in_words() {
    let (host, editor) = (Host::open("later"), Editor::new());
    install(&host, &editor, PAGED);
    let (document, _) = install(&host, &editor, TRY);
    let found = |state: &str, why: Option<&str>| {
        let result = host.programs().1;
        let detail = result.get("detail").and_then(Value::as_str).map(str::to_owned);
        assert_eq!((field(&result, "state"), detail), (state, why.map(void)), "{result:?}");
    };
    let run = |row: &str| {
        start(&host, row);
        let run = host.ran().0;
        assert_eq!(field(&run, "status"), "completed", "{run:?}");
    };
    run(PAGED_ROW);
    found("value", None);
    host.changed();
    found("void", Some("document"));
    host.text(&document);

    run(TRY_ROW);
    host.changed();
    found("preview", None);
    host.text(&document);
    assert_eq!(host.press("KeyJ").press, M6H_PRESS_COMMITTED);
    found("void", Some("state"));
    for (row, args) in [
        ("protection.orbit.set", "{\"orbits\":[1]}"),
        ("protection.policy.set", "{\"confirm\":true,\"policy\":\"strict\"}"),
    ] {
        run(TRY_ROW);
        found("preview", None);
        host.present();
        host.invoke_with(row, args);
        found("void", Some("protection"));
        let head = host.digest();
        assert_eq!((host.commit(), host.digest()), (M6H_PRESS_NONE, head), "{row}");
        // The solver sees the void preview until they end it.
        let id = host.programs().1.get("preview").expect("the preview").canonical();
        let (receipt, _) = host.invoke_with("operation.preview.cancel", &format!("{{\"preview\":{id}}}"));
        assert_eq!(status(&receipt), "completed", "{}", receipt.canonical());
    }
}

/// The host's worker of the previews, held at the first letter of a word or, when it is told to go on, at nothing.
struct Held {
    holds: Arc<AtomicBool>,
    done: Arc<AtomicUsize>,
    drawn: Arc<AtomicUsize>,
}

impl Drop for Held {
    /// The end of the session waits for its worker, also after a test that failed.
    fn drop(&mut self) {
        self.holds.store(false, Ordering::SeqCst);
    }
}

impl Held {
    fn new(host: &Host) -> Held {
        let held = Held { holds: Arc::new(AtomicBool::new(true)), done: Arc::default(), drawn: Arc::default() };
        let (holds, done, drawn) = (Arc::clone(&held.holds), Arc::clone(&held.done), Arc::clone(&held.drawn));
        let watch = move |step| {
            let deadline = std::time::Instant::now() + clock::GATE_GUARD;
            while holds.load(Ordering::SeqCst) {
                assert!(
                    std::time::Instant::now() < deadline,
                    "preview worker hold exceeded {:?}",
                    clock::GATE_GUARD
                );
                std::thread::sleep(Duration::from_millis(1));
            }
            if matches!(step, PreviewStep::Drawing(_)) {
                drawn.fetch_add(1, Ordering::SeqCst);
            }
            if matches!(step, PreviewStep::Done(_)) {
                done.fetch_add(1, Ordering::SeqCst);
            }
        };
        // SAFETY: a live handle between two calls.
        unsafe { &mut *host.host }.watch_previews(Arc::new(watch));
        held
    }

    /// Runs `row` until the worker has its word; the run's job and the preview's number.
    fn begin(&self, host: &Host, row: &str) -> (u64, u64) {
        self.holds.store(true, Ordering::SeqCst);
        let job = start(host, row);
        clock::wait_until(&format!("{row}: word reaches preview worker"), || {
            host.present();
            if let Some(id) = host.preview().get("computing").and_then(|computing| computing.get("preview")?.as_i64()) {
                assert_eq!(field(&host.programs().0, "status"), "running");
                return Ok((job, id as u64));
            }
            Err(host.programs().0.canonical())
        })
    }

    /// Lets the worker go on, and waits until its result is there, which no pump has read yet.
    fn finish(&self) {
        let before = self.done.load(Ordering::SeqCst);
        self.holds.store(false, Ordering::SeqCst);
        clock::wait_until("the preview worker ends", || {
            let now = self.done.load(Ordering::SeqCst);
            if now != before {
                Ok(())
            } else {
                Err(now)
            }
        });
        // From the last step to the channel.
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// Pumps the host until the run of job `job` has ended, whatever the solver invoked since; the run and the last result.
fn ended(host: &Host, job: u64) -> (Value, Value) {
    clock::wait_until(&format!("run {job} ends"), || {
        host.present();
        let (run, result) = host.programs();
        if run.get("job") == Some(&Value::Int(job as i64)) && field(&run, "status") != "running" {
            return Ok((run, result));
        }
        Err(run.canonical())
    })
}

/// The word that a run ended with is computed beside the frames when it is as long as a word of the solver's that is. The
/// run goes on until the preview is there, ends once, and the preview is the run's as before.
#[test]
fn the_word_of_a_run_is_computed_beside_the_frames() {
    let (host, editor) = (Host::open("beside"), Editor::new());
    let (document, _) = install(&host, &editor, TRY);
    let held = Held::new(&host);
    let session = host.ends(0, 0).0;
    let (job, id) = held.begin(&host, TRY_ROW);
    for _ in 0..20 {
        host.present();
    }
    let (run, result) = host.programs();
    assert_eq!((field(&run, "status"), &result), ("running", &Value::Null), "{run:?}");
    assert!(host.ends(session, 0).1.is_empty(), "the run has not ended");
    // SAFETY: a live handle.
    host.ok(unsafe { m6h_jobs(host.host) }, "jobs");
    let jobs = host.answer().get("jobs").and_then(Value::as_array).expect("the jobs").to_vec();
    let key = |row: &str| {
        let job = jobs.iter().find(|job| field(job, "row") == row).unwrap_or_else(|| panic!("no {row} in {jobs:?}"));
        (field(job, "command").to_owned(), field(job, "request").to_owned())
    };
    let (of_run, of_word) = (key(TRY_ROW), key("operation.preview"));
    held.finish();
    let (run, result) = host.ran();
    assert_eq!((field(&run, "status"), run.get("job")), ("completed", Some(&Value::Int(job as i64))), "{run:?}");
    assert_eq!((field(&result, "state"), result.get("preview")), ("preview", Some(&Value::Int(id as i64))));
    let label = result.get("label").expect("the preview's label");
    assert!(label.canonical().contains(&document), "the script's version: {}", label.canonical());
    let ends = host.ends(session, 0).1;
    assert_eq!((ends.len(), field(&ends[0], "status")), (1, "completed"), "{ends:?}");
    // The run's value is found by the run's names, and not by those of the computation of its word.
    let found = |(command, request): &(String, String)| {
        let (of, with) = ((command.as_ptr(), command.len()), (request.as_ptr(), request.len()));
        // SAFETY: a live handle and readable bytes.
        host.ok(unsafe { m6h_job_result(host.host, of.0, of.1, with.0, with.1, ptr::null(), 0) }, "job result");
        host.answer().get("job").cloned()
    };
    assert_eq!((found(&of_run), found(&of_word)), (Some(Value::Int(job as i64)), None));
    let head = host.digest();
    assert_eq!(host.commit(), M6H_PRESS_OTHER);
    assert_ne!(host.digest(), head);
    assert_eq!(field(&host.programs().1, "state"), "committed");
    assert_eq!(host.ends(session, 1).1.len(), 0, "a run ends twice");
}

/// Never: the preview of a run that is void by then. A change that comes while the word is computed, or when the result is
/// there and nobody has read it, voids the run as one that comes during the run does.
#[test]
fn a_change_while_the_word_of_a_run_is_computed_voids_the_run() {
    let (host, editor) = (Host::open("beside-stale"), Editor::new());
    let (document, _) = install(&host, &editor, TRY);
    let held = Held::new(&host);
    let session = host.ends(0, 0).0;
    let turn = Cell::new(false);
    let other = |one: &'static str, two: &'static str| if turn.replace(!turn.get()) { one } else { two };
    let set = |row: &str, args: &str| {
        let (receipt, _) = host.invoke_with(row, args);
        assert_eq!(status(&receipt), "completed", "{}", receipt.canonical());
    };
    let changes: [(&str, &dyn Fn()); 5] = [
        ("document", &|| {
            host.changed();
            host.text(&document);
        }),
        ("document", &|| host.text(&sha256_hex(SHOWN.as_bytes()))),
        ("state", &|| assert_eq!(host.press("KeyJ").press, M6H_PRESS_COMMITTED)),
        ("protection", &|| {
            set("protection.orbit.set", other("{\"confirm\":true,\"orbits\":[1]}", "{\"orbits\":[1,2]}"))
        }),
        ("protection", &|| {
            let policy = other("{\"confirm\":true,\"policy\":\"net\"}", "{\"confirm\":true,\"policy\":\"strict\"}");
            set("protection.policy.set", policy);
        }),
    ];
    let mut ends = 0;
    for (what, change) in changes {
        for unread in [false, true] {
            host.text(&document);
            let last = host.programs().1;
            let (job, id) = held.begin(&host, TRY_ROW);
            if unread {
                held.finish();
            }
            change();
            let (run, result) = host.ran();
            assert_eq!(run.get("job"), Some(&Value::Int(job as i64)));
            assert_eq!((field(&run, "status"), field(&run, "detail")), ("void", &*void(what)), "{unread}: {run:?}");
            assert_eq!(result.get("job"), last.get("job"), "{what}: the last result is as it was");
            held.holds.store(false, Ordering::SeqCst);
            // The computation that nobody wants any more ends, and is offered to nobody.
            for _ in 0..20 {
                host.present();
                std::thread::sleep(Duration::from_millis(5));
            }
            let pending = host.preview();
            assert_eq!(pending.get("computing"), Some(&Value::Null), "{what}: {}", pending.canonical());
            assert_ne!(pending.get("preview"), Some(&Value::Int(id as i64)), "{what}: a preview of a void run");
            assert_eq!(host.commit(), M6H_PRESS_NONE, "{what}: no preview");
            let (_, told) = host.ends(session, ends);
            assert_eq!((told.len(), field(&told[0], "status")), (1, "void"), "{what}: {told:?}");
            ends += 1;
        }
    }
    host.text(&document);
    start(&host, TRY_ROW);
    assert_eq!(field(&host.ran().1, "state"), "preview", "the next run stands on the new state of things");
}

/// The solver ends the run, or only its preview, or asks for a preview of their own: the run ends once and says why its word
/// is no preview, and what the solver ended comes back in no later frame.
#[test]
fn a_run_says_why_its_word_became_no_preview() {
    let (host, editor) = (Host::open("beside-ended"), Editor::new());
    install(&host, &editor, TRY);
    let held = Held::new(&host);
    let session = host.ends(0, 0).0;
    let later = |id: u64| {
        held.holds.store(false, Ordering::SeqCst);
        for _ in 0..20 {
            host.present();
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_ne!(host.preview().get("preview"), Some(&Value::Int(id as i64)), "an ended preview comes back");
    };

    let (job, id) = held.begin(&host, TRY_ROW);
    assert!(host.cancel(job), "{}", host.answer().canonical());
    let (run, result) = ended(&host, job);
    assert_eq!((field(&run, "status"), &result), ("cancelled", &Value::Null), "{run:?}");
    later(id);

    let (job, id) = held.begin(&host, TRY_ROW);
    let (receipt, _) = host.invoke_with("operation.preview.cancel", &format!("{{\"preview\":{id}}}"));
    assert_eq!(status(&receipt), "completed", "{}", receipt.canonical());
    let (run, result) = ended(&host, job);
    let why = format!("preview {id} was cancelled while it was computed");
    assert_eq!((field(&run, "status"), field(&result, "state")), ("completed", "value"), "{run:?} {result:?}");
    assert_eq!(field(&result, "detail"), why);
    later(id);
    let stopped = id;

    let (job, id) = held.begin(&host, TRY_ROW);
    let own = r#"{"draft":{"recipe":[{"kind":"word","moves":[5]}]}}"#;
    let (receipt, solvers) = host.invoke_with("operation.preview", own);
    assert_eq!(status(&receipt), "running", "{}", receipt.canonical());
    let (run, result) = ended(&host, job);
    let why = format!("preview {id} was replaced while it was computed");
    assert_eq!((field(&run, "status"), field(&result, "state")), ("completed", "value"), "{run:?} {result:?}");
    assert_eq!(field(&result, "detail"), why);
    later(id);
    assert_eq!(host.preview().get("preview"), Some(&Value::Int(solvers as i64)), "the solver's own preview stays");

    let ends = host.ends(session, 0).1;
    let told: Vec<_> = ends.iter().map(|end| field(end, "status")).collect();
    assert_eq!(told, ["cancelled", "completed", "completed"], "one end for each run");
    let codes: Vec<_> = ends[1..].iter().map(|end| (field(end, "code"), field(end, "detail"))).collect();
    let how = |(id, how): (u64, &str)| format!("preview {id} was {how} while it was computed");
    let (cancelled, replaced) = (how((stopped, "cancelled")), how((id, "replaced")));
    assert_eq!(codes, [("KN7:cancelled.by_user", &*cancelled), ("KN5:stale.preview_replaced", &*replaced)]);
}

/// A word is the script's once the run published it, also when only its preview was cancelled. A run that was stopped
/// or is void gave the solver nothing, so the word that they type afterwards is their own, there and in the session
/// opened again.
#[test]
fn a_run_that_gave_nothing_claims_no_word() {
    let (host, editor) = (Host::open("beside-claims"), Editor::new());
    let own = ("typed".to_owned(), None, [0, 0]);
    let mut words = Vec::new();
    for (name, letters) in [("stopped", [13, 15]), ("voided", [17, 19]), ("given", [21, 23])] {
        let [one, two] = letters;
        let source = TRY.replace("mine", name).replace("1, 3", &format!("{one}, {two}"));
        let (document, _) = install(&host, &editor, &source);
        let held = Held::new(&host);
        let (job, id) = held.begin(&host, &format!("tool.{name}.tryword"));
        match name {
            "stopped" => assert!(host.cancel(job), "{}", host.answer().canonical()),
            "voided" => host.changed(),
            _ => {
                let (receipt, _) = host.invoke_with("operation.preview.cancel", &format!("{{\"preview\":{id}}}"));
                assert_eq!(status(&receipt), "completed", "{}", receipt.canonical());
            }
        }
        let status = field(&ended(&host, job).0, "status").to_owned();
        assert_eq!(
            status,
            match name {
                "stopped" => "cancelled",
                "voided" => "void",
                _ => "completed",
            }
        );
        held.holds.store(false, Ordering::SeqCst);
        let whose = match name {
            "given" => ("script".to_owned(), Some(text(&document)), [1, 0]),
            _ => own.clone(),
        };
        assert_eq!(typed(&host, &letters), whose, "{name}");
        words.push((name, letters, whose));
    }
    host.reopen();
    for (name, letters, whose) in words {
        assert_eq!(typed(&host, &letters), whose, "{name}: after a restart");
    }
}

/// The session closes while the word of a run is computed: no one waits for more than the letter that turns, and the
/// session that opens next has neither the run nor its preview.
#[test]
fn a_session_closes_while_the_word_of_a_run_is_computed() {
    let (host, editor) = (Host::open("beside-closed"), Editor::new());
    install(&host, &editor, TRY);
    let held = Held::new(&host);
    held.begin(&host, TRY_ROW);
    let holds = Arc::clone(&held.holds);
    let release = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(100));
        holds.store(false, Ordering::SeqCst);
    });
    host.switch("beside-next", Puzzle::JumbleOff);
    release.join().unwrap();
    assert_eq!(held.drawn.load(Ordering::SeqCst), 0, "the switch waited for the whole word");
    for _ in 0..20 {
        host.present();
    }
    let preview = host.preview();
    assert_eq!((preview.get("preview"), preview.get("computing")), (Some(&Value::Null), Some(&Value::Null)));
    assert!(host.ends(0, 0).1.is_empty());
    install(&host, &editor, TRY);
    start(&host, TRY_ROW);
    assert_eq!(field(&host.ran().1, "state"), "preview");
}

/// Several commands of one script: a journal read that waits for the next pump, two values, a computation that ends at its
/// step budget, a text and a word.
fn several() -> String {
    let own = SPIN.split_once("fn spin").expect("the function").1.replace("forever", "endless");
    format!(
        "{}fn spin{own}\nexport command one() -> Nat effects [] {{\n    return 1;\n}}\n\n\
         export command two() -> Nat effects [] {{\n    return 2;\n}}\n\n\
         export command said() -> Text effects [] {{\n    return \"first\\nsecond\";\n}}\n\n\
         export command shown() -> Word effects [] {{\n    return word[1, 3];\n}}\n",
        PAGED.replace("paged", "several")
    )
}

/// The outputs of `one` and `two`: numbers in their canonical form.
const ONE: &str = "{\"int\":\"1\"}";
const TWO: &str = "{\"int\":\"2\"}";

/// The number, the entry, the status, the output and the code of each end.
fn told(ends: &[Value]) -> Vec<(i64, String, String, String, Option<String>)> {
    let one = |end: &Value| {
        let named = |key: &str| field(end, key).to_owned();
        let code = end.get("code").and_then(Value::as_str).map(str::to_owned);
        let number = end.get("number").and_then(Value::as_i64).expect("a number");
        (number, named("entry"), named("status"), named("output").trim_end().to_owned(), code)
    };
    ends.iter().map(one).collect()
}

/// [`told`] of a run that completed.
fn done(number: i64, entry: &str, output: &str) -> (i64, String, String, String, Option<String>) {
    (number, entry.to_owned(), "completed".to_owned(), output.to_owned(), None)
}

/// Pumps the host until the last invocation's run has ended, and looks at no end meanwhile.
fn unseen(host: &Host, entry: &str) {
    start(host, &format!("tool.several.{entry}"));
    host.ran();
}

/// Invokes `row` as soon as the layer takes it: one program's run holds the lane, and another's is refused until it ends.
/// The frames meanwhile look at no end.
fn next(host: &Host, row: &str) {
    let deadline = Instant::now() + Duration::from_secs(120);
    loop {
        let (receipt, _) = host.invoke(row);
        let told = receipt.get("status").expect("a status");
        if field(told, "name") == "running" {
            return;
        }
        let code = told.get("error").map(|error| field(error, "code"));
        assert_eq!(code, Some("KN7:busy.lane_full"), "{}", receipt.canonical());
        assert!(Instant::now() < deadline, "{row}: the lane stays full");
        std::thread::sleep(Duration::from_millis(5));
        host.present();
    }
}

/// The next run may start before the window looks at the end of the one before it. Both ends are there, in order, with what
/// each run left; a look says up to where the window has them, and gets no end again.
#[test]
fn the_end_of_a_run_is_kept_when_the_next_one_starts() {
    let (host, editor) = (Host::open("ends"), Editor::new());
    install(&host, &editor, &several());
    let (session, none) = host.ends(0, 0);
    assert!(none.is_empty(), "{none:?}");
    begin(&host, "tool.several.last");
    next(&host, "tool.several.said");
    host.ran();
    let (same, ends) = host.ends(session, 0);
    let read = told(&ends);
    assert_eq!(same, session);
    assert_eq!(read.len(), 2, "{read:?}");
    assert!(read[0].3.starts_with("{\"entries\":["), "what the first one read: {read:?}");
    assert_eq!(read, [done(1, "last", &read[0].3), done(2, "said", "\"first\\nsecond\"")]);
    for end in &ends {
        assert_eq!(
            (field(end, "module"), end.get("cut"), end.get("script")),
            ("several", Some(&Value::Int(0)), Some(&Value::Null))
        );
    }
    assert!(ends[0].get("job").and_then(Value::as_i64) < ends[1].get("job").and_then(Value::as_i64), "{ends:?}");
    assert_eq!(told(&host.ends(session, 1).1), read[1..], "the ends after the first");
    assert!(host.ends(session, 2).1.is_empty(), "an end that the window has comes again");

    // Three short runs between two looks.
    ["one", "two", "shown"].iter().for_each(|entry| unseen(&host, entry));
    let read = told(&host.ends(session, 2).1);
    assert_eq!(read, [done(3, "one", ONE), done(4, "two", TWO), done(5, "shown", "[1,3]")]);

    // Another session has none of them, whatever number the window has.
    host.switch("ends-next", Puzzle::JumbleOff);
    let (next, ends) = host.ends(session, 5);
    assert!(next != session && ends.is_empty(), "{next}: {ends:?}");
    install(&host, &editor, &several());
    unseen(&host, "two");
    assert_eq!(told(&host.ends(session, 5).1), [done(1, "two", TWO)], "a number of the session before hides an end");
}

/// The reason of an end is kept too: of a run that failed, of one that was stopped, of one that a commit voided, and of one
/// that no runtime could start.
#[test]
fn the_reason_of_an_end_is_kept_when_the_next_run_starts() {
    let (host, editor) = (Host::open("reasons"), Editor::new());
    let (document, program) = install(&host, &editor, &several());
    let session = host.ends(0, 0).0;
    let ended = |number: i64, entry: &str, status: &str, code: Option<&str>| {
        (number, entry.to_owned(), status.to_owned(), String::new(), code.map(str::to_owned))
    };
    begin(&host, "tool.several.endless");
    no_share(&host);
    next(&host, "tool.several.one");
    host.ran();
    let read = told(&host.ends(session, 0).1);
    assert_eq!(read, [ended(1, "endless", "failed", Some("KN7:budget.steps")), done(2, "one", ONE)]);

    // Stopped by the solver.
    begin(&host, "tool.several.endless");
    let job = host.programs().0.get("job").and_then(Value::as_i64).unwrap();
    assert!(host.cancel(job as u64), "{}", host.answer().canonical());
    next(&host, "tool.several.two");
    host.ran();
    let read = told(&host.ends(session, 2).1);
    assert_eq!(read, [ended(3, "endless", "cancelled", None), done(4, "two", TWO)]);

    // Void by a twist that the solver commits while it runs; the next run stands on the new state.
    start(&host, "tool.several.last");
    host.present();
    assert_eq!(host.press("KeyJ").press, M6H_PRESS_COMMITTED);
    next(&host, "tool.several.one");
    host.ran();
    let ends = host.ends(session, 4).1;
    assert_eq!(told(&ends), [ended(5, "last", "void", Some("KN5:stale.revision_changed")), done(6, "one", ONE)]);
    assert_eq!(field(&ends[0], "detail"), void("state"));

    // A change after a run's end voids its result, and is no other end of it.
    host.changed();
    assert_eq!(field(&host.programs().1, "state"), "void");
    host.text(&document);
    assert!(host.ends(session, 6).1.is_empty(), "a run ends twice");

    // No runtime starts the next run.
    assert_eq!(host.set_program_at(&program, ""), M6H_OK, "{}", host.error());
    unseen(&host, "one");
    let ends = host.ends(session, 6).1;
    assert_eq!((told(&ends)[0].2.as_str(), field(&ends[0], "detail")), ("failed", "no runtime is loaded"), "{ends:?}");
}

/// An end names the script that its own run came from, by the name at the run's start: another script that gives the module
/// a new version before the window looks does not take the run over. A text that no open script holds has no name.
#[test]
fn an_end_names_the_script_of_its_own_run() {
    let (host, editor) = (Host::open("end-names"), Editor::new());
    let folder = fresh("end-names-scripts");
    std::fs::create_dir_all(&folder).expect("a folder");
    let other = TRY.replace("word[1, 3]", "word[1, 5]");
    std::fs::write(Path::new(&folder).join("mine.6cs"), TRY).expect("a script's file");
    std::fs::write(Path::new(&folder).join("other.6cs"), &other).expect("a script's file");
    let run = || {
        start(&host, TRY_ROW);
        host.ran();
    };
    install(&host, &editor, TRY);
    run();
    host.open_script(&folder, "mine.6cs");
    install(&host, &editor, TRY);
    run();
    host.open_script(&folder, "other.6cs");
    install(&host, &editor, &other);
    let session = host.ends(0, 0).0;
    let names = |after: i64| -> Vec<(Value, bool)> {
        let of = |end: &Value| (end.get("script").unwrap().clone(), end.get("document") != Some(&Value::Null));
        host.ends(session, after).1.iter().map(of).collect()
    };
    assert_eq!(names(0), [(Value::Null, false), (text("mine.6cs"), true)]);
    run();
    assert_eq!(names(2), [(text("other.6cs"), true)]);
}

/// The host's end stops and joins a run in every phase, so nothing of it is left when the library may be unloaded: while
/// its child starts and never answers, in a computation with no call, and while it waits for an answer of the frame thread.
#[test]
fn the_hosts_end_leaves_no_process_of_a_run() {
    let editor = Editor::new();
    let cases = [
        ("starting", silent(), TRY, TRY_ROW),
        ("computing", Some(RUNTIME.into()), SPIN, SPIN_ROW),
        ("asking", Some(RUNTIME.into()), PAGED, PAGED_ROW),
    ];
    for (name, program, source, row) in cases {
        let Some(program) = program else { continue };
        let path = copied(&program, name);
        let host = Host::open(name);
        let (document, active) = editor.program(source);
        host.text(&document);
        assert_eq!(host.set_program_at(&active, &path), M6H_OK, "{}", host.error());
        let entry = row.rsplit('.').next().unwrap();
        assert_eq!(host.register(field(&active, "module"), entry, entry, ""), M6H_OK, "{}", host.error());
        start(&host, row);
        // The first pump starts the run; no later one answers it.
        host.present();
        started(&path);
        assert_eq!(field(&host.programs().0, "status"), "running", "{name}");
        let one = Instant::now();
        drop(host);
        assert!(one.elapsed() < SOON, "{name}: {:?}", one.elapsed());
        // Sooner than a stop that nobody waits for would end it (`CANCEL_GRACE`).
        assert!(gone(&path, Duration::from_millis(400)), "{name}: a process is left");
    }
}

/// A run whose child never answers its start is cancelled as any other, and a session that ends while a run goes on is
/// left at once: the run ends by itself, beside the frames.
#[test]
fn a_cancel_and_a_session_switch_do_not_wait_for_a_run() {
    let (host, editor) = (Host::open("switching"), Editor::new());
    // Nothing but the cancel and the end of the session stops a run whose child is silent while the test waits.
    // SAFETY: a live handle, used on this thread only and between calls.
    let patient = || unsafe { &mut *host.host }.watch_run_deadline(2 * clock::GUARD);
    if let Some(program) = silent() {
        patient();
        let path = copied(&program, "silent");
        let (document, program) = editor.program(TRY);
        host.text(&document);
        assert_eq!(host.set_program_at(&program, &path), M6H_OK, "{}", host.error());
        assert_eq!(host.register("mine", "tryword", "Try", ""), M6H_OK, "{}", host.error());
        let job = start(&host, TRY_ROW);
        host.present();
        started(&path);
        assert!(host.cancel(job), "{}", host.answer().canonical());
        let run = host.ran().0;
        assert_eq!(field(&run, "status"), "cancelled", "{run:?}");
        clock::wait_until("the silent child is left", || {
            if gone(&path, Duration::ZERO) {
                Ok(())
            } else {
                host.present();
                Err("child still running")
            }
        });
    }
    let cases = [("left", silent(), TRY, TRY_ROW), ("switched", Some(RUNTIME.into()), SPIN, SPIN_ROW)];
    for (name, program, source, row) in cases {
        let Some(program) = program else { continue };
        host.retire();
        host.switch(name, Puzzle::JumbleOff);
        patient();
        let path = copied(&program, name);
        let (document, active) = editor.program(source);
        host.text(&document);
        assert_eq!(host.set_program_at(&active, &path), M6H_OK, "{}", host.error());
        let entry = row.rsplit('.').next().unwrap();
        assert_eq!(host.register(field(&active, "module"), entry, entry, ""), M6H_OK, "{}", host.error());
        start(&host, row);
        host.present();
        started(&path);
        host.retire();
        clock::wait_until(&format!("{name}: the run of the closed session is left"), || {
            if gone(&path, Duration::ZERO) {
                return Ok(());
            }
            // SAFETY: a live handle.
            assert_eq!(unsafe { m6h_pump(host.host) }, M6H_OK, "{}", host.error());
            Err("closed session runtime still running")
        });
        host.switch(&format!("{name}-next"), Puzzle::JumbleOff);
    }
}

/// A runtime named while a run waits serves the next run, never the one that started on another: the first ends on its
/// own, and none is kept for a session that names a different one.
#[test]
fn a_run_ends_on_the_runtime_that_it_started_on() {
    let (host, editor) = (Host::open("runtimes"), Editor::new());
    let (first, second) = (copied(Path::new(RUNTIME), "first"), copied(Path::new(RUNTIME), "second"));
    let (document, program) = editor.program(PAGED);
    host.text(&document);
    assert_eq!(host.set_program_at(&program, &first), M6H_OK, "{}", host.error());
    assert_eq!(host.register("paged", "last", "Last", ""), M6H_OK, "{}", host.error());
    start(&host, PAGED_ROW);
    host.present();
    // The run waits for its journal page now, in the first runtime.
    started(&first);
    assert_eq!(host.set_program_at(&program, &second), M6H_OK, "{}", host.error());
    let run = host.ran().0;
    assert_eq!(field(&run, "status"), "completed", "{run:?}");
    clock::wait_until("the first runtime is kept", || {
        if gone(&first, Duration::ZERO) {
            Ok(())
        } else {
            host.present();
            Err("first runtime still running")
        }
    });
    start(&host, PAGED_ROW);
    let (run, result) = host.ran();
    assert_eq!(field(&run, "status"), "completed", "{run:?}");
    assert!(field(&result, "output").contains("\"start\""), "{result:?}");
    assert!(!cfg!(windows) || !gone(&second, Duration::ZERO), "the second runtime serves the next run");
}
