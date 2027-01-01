//! Of which script a run is (K2, flow 3), headless and through the C interfaces: the window has one code field and the
//! session several open scripts. A run, its result and its drawing stand on the text of their own script, and that another
//! one is made, opened, shown or typed into is nothing to them. What must never happen has a test each:
//!
//! 1. a result or a drawing of an older text that is given as one of the present text, also when a change was undone, when
//!    the script was closed and opened again, and when its file has another text by then;
//! 2. a preview of a run whose script changed or was closed before the run's end;
//! 3. a script that is taken for the one that had its id before, there or in another solve;
//! 4. a script that is taken for another one because the two have one text;
//! 5. an open preview of an older text that does not say so.
//!
//! The runs are the runtime's own process and the frames a fake core's, so nothing here is Windows, input or GPU evidence.

mod driver;

use std::cell::Cell;
use std::path::Path;
use std::ptr;
use std::time::{Duration, Instant};

use c600_digest::sha256_hex;
use c600_kernel::json::{self, Value};
use c600_shell_host::own_views::m6h_own_view_read;
use c600_shell_host::results::m6h_job_result;
use c600_shell_host::services::m6h_choose_document_on;
use c600_shell_host::turns::Puzzle;
use c600_shell_host::*;
use driver::*;

/// It proposes a word, which becomes the open preview.
const WORD: &str = "edition \"6cs-1\";\nmodule mine requires [];\n\n\
    export command tryword() -> record { base: Text, id: Text } effects [preview] {\n    \
    let r = propose(word[1, 3], target(\"operation.preview\"));\n    \
    return record { base = receipt_base(r), id = receipt_id(r) };\n}\n";
const WORD_ROW: &str = "tool.mine.tryword";
/// It returns a value once a pump has answered its read of the journal: it does not end before the test looks at it.
const VALUE: &str = "edition \"6cs-1\";\nmodule paged requires [];\n\n\
    export command last() -> record { entries: List<record { event: Text, exit: Text, kind: Text, letters: Nat, \
    solved: Bool }>, next: Text } effects [snapshot] {\n    \
    return read_snapshot<record { entries: List<record { event: Text, exit: Text, kind: Text, letters: Nat, \
    solved: Bool }>, next: Text }>(\"journal\", record { cursor = \"\", from = \"\", limit = 8 });\n}\n";
const VALUE_ROW: &str = "tool.paged.last";
/// It draws one mark.
const DRAWS: &str = "edition \"6cs-1\";\nmodule plot requires [];\n\n\
    export command draw() -> Unit effects [view] {\n    return publish_view(record {\n        \
    cuts = list<Nat>(), edges = list<List<Nat>>(), ink = list<Text>(), kind = \"none\", label = \"\", layout = \"xy\",\n        \
    link = \"\", radii = list<Nat>(), rows = list<record { n: Nat }>(record { n = 1 }), size = \"\", status = \"\",\n        \
    v = 1, value = \"\", x = \"n\", y = \"n\"\n    });\n}\n";
const DRAWS_ROW: &str = "tool.plot.draw";
const VOID: &str = "the document changed after the run started, so its result is void";

/// The window's editor over a host, which tells the host what the shell tells it, in the same order.
struct Window {
    host: Host,
    editor: Editor,
    /// The folder of the scripts' files.
    folder: String,
}

impl Window {
    fn open(name: &str) -> Window {
        let folder = fresh(&format!("{name}-scripts"));
        std::fs::create_dir_all(&folder).expect("a folder");
        Window { host: Host::open(name), editor: Editor::new(), folder }
    }

    fn row<const N: usize>(&self, row: &str, args: [(&str, Value); N]) -> Value {
        let (answer, _) = self.host.invoke_with(row, &json::object(args).canonical());
        assert_eq!(status(&answer), "completed", "{row}: {}", answer.canonical());
        answer.get("document").expect("the document").clone()
    }

    fn file(&self, name: &str) -> Value {
        Value::String(format!("{}/{name}", self.host.grant(&self.folder)))
    }

    /// The field shows the open script `id`, and the window says which one it is.
    fn show(&self, id: &str) {
        self.opened(id, &Value::Array(vec![Value::String(id.to_owned())]).canonical());
    }

    /// The field shows the open script `id`, and nobody says which one it is.
    fn show_unnamed(&self, id: &str) {
        self.opened(id, "");
    }

    fn opened(&self, id: &str, name: &str) {
        let contents = field(&self.host.document(id), "contents").to_owned();
        self.host.came(&sha256_hex(contents.as_bytes()), "opened", name);
    }

    /// The solver types until the shown script `id` is `source`.
    fn types(&self, id: &str, source: &str) {
        self.host.changed();
        self.host.edit_script(id, source);
        self.host.text(&sha256_hex(source.as_bytes()));
    }

    /// A new script of the solver's own with the text `source`, which the field shows.
    fn writes(&self, source: &str) -> String {
        let made = self.row("file.document.new", [("kind", Value::String("script".to_owned()))]);
        let id = field(&made, "document").to_owned();
        self.show(&id);
        self.types(&id, source);
        id
    }

    fn opens(&self, name: &str) -> String {
        let id = field(&self.row("file.document.open", [("file", self.file(name))]), "document").to_owned();
        self.show(&id);
        id
    }

    fn closes(&self, id: &str) {
        let args = [("document", Value::String(id.to_owned())), ("discard", Value::Bool(true))];
        self.host.document_row("file.document.close", &json::object(args));
    }

    /// Another program writes `contents` to the file `name` of the script `id`, and the solver goes on with that text. The
    /// editor's field does not tell of it.
    fn takes_file(&self, id: &str, name: &str, contents: &str) {
        std::fs::write(Path::new(&self.folder).join(name), contents).expect("the script's file");
        let document = self.host.document(id);
        let mark =
            ["document", "number", "edit", "sha256", "file"].map(|key| (key, document.get(key).unwrap().clone()));
        let opening = document.get("opening").unwrap().clone();
        let expect = json::object([("opening", opening), ("document", json::object(mark))]).canonical();
        let sha256 = sha256_hex(contents.as_bytes());
        let [expect, sha256, version] = [&*expect, &*sha256, "file"].map(str::as_bytes);
        // SAFETY: a live handle and readable bytes.
        let code = unsafe {
            m6h_choose_document_on(
                self.host.host,
                expect.as_ptr(),
                expect.len(),
                sha256.as_ptr(),
                sha256.len(),
                version.as_ptr(),
                version.len(),
            )
        };
        self.host.ok(code, "choose");
        assert_eq!(field(&self.host.document(id), "contents"), contents, "the file's text was taken");
    }

    /// The solver's own script in the file `name`, opened from there, so that it has the same id each time.
    fn keeps(&self, name: &str, source: &str) -> String {
        let id = self.writes(source);
        let args = [("document", Value::String(id.clone())), ("destination", self.file(name))];
        self.host.document_row("file.document.save_as", &json::object(args));
        self.closes(&id);
        self.opens(name)
    }

    /// What the session's compile of the open script `id` says.
    fn compiles(&self, id: &str) -> Value {
        let args = json::object([("document", Value::String(id.to_owned()))]);
        let (started, job) = self.host.document_sent("file.document.compile", &args);
        assert_ne!(job, 0, "{}", started.canonical());
        let command = field(&started, "command");
        let deadline = Instant::now() + Duration::from_secs(120);
        while field(&self.host.receipt(), "command") != command {
            assert!(Instant::now() < deadline, "the compile does not end");
            std::thread::sleep(Duration::from_millis(2));
            // SAFETY: a live handle.
            self.host.ok(unsafe { m6h_pump(self.host.host) }, "pump");
        }
        // SAFETY: a live handle and readable bytes.
        let code =
            unsafe { m6h_job_result(self.host.host, command.as_ptr(), command.len(), ptr::null(), 0, ptr::null(), 0) };
        self.host.ok(code, "job result");
        self.host.answer().get("value").expect("the compile's value").clone()
    }

    /// Checks and activates `source`, the text of the shown script.
    fn activates(&self, source: &str) {
        let (_, program) = self.editor.program(source);
        assert_eq!(self.host.set_program(&program), M6H_OK, "{}", self.host.error());
        for entry in program.get("entries").and_then(Value::as_array).expect("the entries") {
            let entry = entry.as_str().unwrap();
            let _ = self.host.register(field(&program, "module"), entry, entry, "");
        }
    }

    /// Starts `row` with no preview open, which a run's word would not replace.
    fn starts(&self, row: &str) {
        if let Some(id) = self.host.preview().get("preview").and_then(Value::as_i64) {
            let (receipt, _) = self.host.invoke_with("operation.preview.cancel", &format!("{{\"preview\":{id}}}"));
            assert_eq!(status(&receipt), "completed", "{}", receipt.canonical());
        }
        let (receipt, _) = self.host.invoke(row);
        assert_eq!(status(&receipt), "running", "{}", receipt.canonical());
    }

    /// Runs `row` to its completed end.
    fn runs(&self, row: &str) {
        self.starts(row);
        self.ends(row);
    }

    fn ends(&self, what: &str) {
        let run = self.host.ran().0;
        assert_eq!(field(&run, "status"), "completed", "{what}: {}", run.canonical());
    }

    /// The state of the last result, and why it is void or no preview.
    fn result(&self) -> (String, Option<String>) {
        let result = self.host.programs().1;
        (field(&result, "state").to_owned(), result.get("detail").and_then(Value::as_str).map(str::to_owned))
    }

    /// The digest of the text that ran, and whether the pending preview says that its script has another text by now.
    fn ran_text(&self) -> (String, bool) {
        let older = self.host.preview().get("older") == Some(&Value::Bool(true));
        (field(&self.host.programs().1, "document").to_owned(), older)
    }

    /// Why the drawing that is shown is out of date.
    fn stale(&self) -> Option<String> {
        self.host.present();
        // SAFETY: a live handle.
        self.host.ok(unsafe { m6h_own_view_read(self.host.host) }, "read");
        let view = self.host.answer();
        let drawing = view.get("drawing").expect("a drawing or null");
        assert_ne!(drawing, &Value::Null, "the drawing is there");
        drawing.get("stale").and_then(Value::as_str).map(str::to_owned)
    }
}

impl Drop for Window {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.folder);
    }
}

/// The fault of 29 December: a script is made, opened from a file, shown again and typed into, and another one is closed,
/// while a run of the first one goes on and after it. Its run, its result, its preview and its drawing stand.
#[test]
fn another_script_voids_nothing() {
    let window = Window::open("beside-scripts");
    std::fs::write(Path::new(&window.folder).join("theirs.6cs"), WORD.replace("[1, 3]", "[5]")).expect("a file");
    let other = window.writes("// another one\n");
    let count = Cell::new(0);
    let theirs = Cell::new(String::new());
    let steps: [(&str, &dyn Fn()); 6] = [
        ("another one is shown", &|| window.show(&other)),
        ("a new one is made and typed into", &|| {
            count.set(count.get() + 1);
            window.writes(&format!("// new {}\n", count.get()));
        }),
        ("a file is opened", &|| theirs.set(window.opens("theirs.6cs"))),
        ("the opened one is closed", &|| {
            window.closes(&theirs.take());
            window.show(&other);
        }),
        ("the other one is typed into", &|| {
            count.set(count.get() + 1);
            window.show(&other);
            window.types(&other, &format!("// changed {}\n", count.get()));
        }),
        ("no script is shown", &|| window.host.came("", "opened", "")),
    ];
    for (source, row) in [(VALUE, VALUE_ROW), (WORD, WORD_ROW), (DRAWS, DRAWS_ROW)] {
        let own = window.writes(source);
        window.activates(source);
        let stands = |what: &str| match row {
            DRAWS_ROW => assert_eq!(window.stale(), None, "{what}"),
            WORD_ROW => assert_eq!(window.result().0, "preview", "{what}"),
            _ => assert_eq!(window.result(), ("value".to_owned(), None), "{what}"),
        };
        for (what, step) in &steps {
            let what = format!("{row}: {what}");
            window.show(&own);
            window.starts(row);
            step();
            window.ends(&what);
            stands(&what);
            window.show(&own);
            stands(&what);
        }
        for (what, step) in &steps {
            step();
            stands(&format!("{row}, after its end: {what}"));
        }
        window.show(&own);
        stands(row);
    }
}

/// What makes the text of the script `id` in the file `name` another one, or takes the script away.
type Change = fn(&Window, &str, &str, &str);

/// Never 1 and 2: each change of the run's own script voids what is on its way and what is there, in the same words.
#[test]
fn a_change_of_the_runs_own_script_voids_it() {
    let changes: [(&str, Change); 8] = [
        ("typed", |window, id, _, source| window.types(id, &format!("{source}\n"))),
        ("told and not yet read", |window, _, _, _| window.host.changed()),
        ("typed and undone", |window, id, _, source| {
            window.types(id, &format!("{source}\n"));
            window.types(id, source);
        }),
        ("closed", |window, id, _, _| window.closes(id)),
        ("closed behind another one", |window, id, _, _| {
            window.writes("// another one\n");
            window.closes(id);
        }),
        ("closed and opened again", |window, id, name, _| {
            window.closes(id);
            assert_eq!(window.opens(name), id, "the same id");
        }),
        ("another text in its file", |window, id, name, source| {
            window.closes(id);
            std::fs::write(Path::new(&window.folder).join(name), format!("{source}\n")).expect("the script's file");
            assert_eq!(window.opens(name), id, "the same id");
        }),
        ("its file's text taken while it is open", |window, id, name, source| {
            window.takes_file(id, name, &format!("{source}\n"));
        }),
    ];
    let window = Window::open("own-script");
    let mut made = 0;
    for (source, row) in [(VALUE, VALUE_ROW), (WORD, WORD_ROW), (DRAWS, DRAWS_ROW)] {
        for (what, change) in changes {
            made += 1;
            let name = format!("own-{made}.6cs");
            let what = format!("{row}: {what}");
            let id = window.keeps(&name, source);
            window.activates(source);

            // While the run goes on: its end counts for nothing, and the puzzle has no preview of it.
            window.starts(row);
            change(&window, &id, &name, source);
            let run = window.host.ran().0;
            assert_eq!((field(&run, "status"), field(&run, "detail")), ("void", VOID), "{what}: {}", run.canonical());
            assert_eq!(window.host.commit(), M6H_PRESS_NONE, "{what}: no preview");

            // After its end. A preview names the version that ran, and stays until the solver ends or commits it.
            if row == WORD_ROW {
                continue;
            }
            let name = format!("own-{made}-after.6cs");
            let id = window.keeps(&name, source);
            window.activates(source);
            window.runs(row);
            if row == DRAWS_ROW {
                assert_eq!(window.stale(), None, "{what}");
            }
            change(&window, &id, &name, source);
            match row {
                DRAWS_ROW => assert_eq!(window.stale().as_deref(), Some(VOID), "{what}"),
                _ => assert_eq!(window.result(), ("void".to_owned(), Some(VOID.to_owned())), "{what}"),
            }
        }
    }
}

/// Never 5: the preview of a word stays when the text of its script changes, since it names the version that ran. It says so
/// then, and the result gives the digest of the text that ran and of no later one. What the solver commits is that word.
#[test]
fn a_preview_of_an_older_text_says_so() {
    let window = Window::open("older-word");
    let (ran, edited) = (sha256_hex(WORD.as_bytes()), WORD.replace("[1, 3]", "[5]"));
    let id = window.writes(WORD);
    window.activates(WORD);
    window.runs(WORD_ROW);
    assert_eq!(window.ran_text(), (ran.clone(), false));
    let told = window.host.programs();
    window.types(&id, &edited);
    assert_eq!(window.ran_text(), (ran.clone(), true), "typed after the run");
    assert_eq!(window.host.programs(), told, "a changed result would be another end to the window");
    assert_eq!(window.result(), ("preview".to_owned(), None), "it stands");
    window.types(&id, WORD);
    assert_eq!(window.ran_text(), (ran.clone(), false), "it is the text that ran again");
    let other = window.writes("// another one\n");
    window.types(&other, "// another one, changed\n");
    assert_eq!(window.ran_text(), (ran.clone(), false), "another script");

    // The active version is still the one before the edit.
    window.show(&id);
    window.types(&id, &edited);
    window.runs(WORD_ROW);
    assert_eq!(window.ran_text(), (ran.clone(), true), "edited and not activated");
    window.host.present();
    assert_eq!(window.host.commit(), M6H_PRESS_OTHER);
    assert_eq!(window.result().0, "committed");
    assert_eq!(window.ran_text(), (ran, false), "the word of the text that ran is committed");

    window.activates(&edited);
    window.runs(WORD_ROW);
    assert_eq!(window.ran_text(), (sha256_hex(edited.as_bytes()), false));
}

/// Never 4: two scripts have one text, and the window says which of them the field shows. The run is of that one, whichever was
/// made or opened last, and only a change of that one counts.
#[test]
fn of_two_scripts_with_one_text_the_shown_one_runs() {
    let window = Window::open("named-twins");
    let first = window.writes(VALUE);
    let second = window.writes(VALUE);
    for (own, other) in [(&first, &second), (&second, &first)] {
        window.show(own);
        window.activates(VALUE);
        window.runs(VALUE_ROW);
        window.show(other);
        window.types(other, &format!("{VALUE}\n"));
        assert_eq!(window.result().0, "value", "the other one was typed into");
        window.types(other, VALUE);
        window.show(own);
        window.types(own, &format!("{VALUE}\n"));
        assert_eq!(window.result(), ("void".to_owned(), Some(VOID.to_owned())), "the run's own was");
        window.types(own, VALUE);
    }
}

/// Never 1: two scripts have one text, and nobody says which of them the field shows. The one that the solver types into
/// counts, and from its first change on it is known.
#[test]
fn of_two_scripts_with_one_text_the_changed_one_counts() {
    let window = Window::open("twin-scripts");
    let first = window.writes(VALUE);
    window.activates(VALUE);
    window.runs(VALUE_ROW);
    window.writes(VALUE);
    window.show_unnamed(&first);
    assert_eq!(window.result().0, "value", "nothing changed");
    window.types(&first, &format!("{VALUE}\n"));
    assert_eq!(window.result(), ("void".to_owned(), Some(VOID.to_owned())));

    // The program of the second one runs, while the first one is typed into.
    window.types(&first, VALUE);
    window.writes(VALUE);
    window.activates(VALUE);
    window.show_unnamed(&first);
    window.types(&first, &format!("{VALUE}\n"));
    window.runs(VALUE_ROW);
    window.types(&first, &format!("{VALUE}\n\n"));
    assert_eq!(window.result().0, "value", "the script of the run did not change");
}

/// Never 3: another solve has a script with the id of this one. No result of the first solve is there, and what counts for
/// the second script is its own text.
#[test]
fn another_solve_knows_its_own_script_by_the_same_id() {
    let window = Window::open("solve-one");
    let first = window.keeps("same.6cs", VALUE);
    window.activates(VALUE);
    window.runs(VALUE_ROW);
    window.starts(VALUE_ROW);

    window.host.switch("solve-two", Puzzle::JumbleOff);
    assert_eq!(window.host.programs(), (Value::Null, Value::Null), "nothing of the first solve");
    std::fs::write(Path::new(&window.folder).join("same.6cs"), DRAWS).expect("the script's file");
    assert_eq!(window.opens("same.6cs"), first, "the same id");
    let own = window.writes(VALUE);
    window.activates(VALUE);
    window.runs(VALUE_ROW);
    window.show(&first);
    window.types(&first, VALUE);
    assert_eq!(window.result().0, "value", "the script of the same id is another one than the run's");
    window.show(&own);
    window.types(&own, &format!("{VALUE}\n"));
    assert_eq!(window.result(), ("void".to_owned(), Some(VOID.to_owned())));
}

/// Never 5 again, where another script has run since: the last result is that one's, and the preview is still of the older text.
#[test]
fn a_later_run_takes_no_mark_from_an_open_preview() {
    let window = Window::open("older-later");
    let id = window.writes(WORD);
    window.activates(WORD);
    window.runs(WORD_ROW);
    let open = window.host.preview().get("preview").cloned();
    window.types(&id, &WORD.replace("[1, 3]", "[5]"));
    window.writes(VALUE);
    window.activates(VALUE);
    let (receipt, _) = window.host.invoke(VALUE_ROW);
    assert_eq!(status(&receipt), "running", "{}", receipt.canonical());
    window.ends(VALUE_ROW);
    assert_eq!((window.host.preview().get("preview").cloned(), window.result().0.as_str()), (open, "value"));
    assert_eq!(window.host.preview().get("older"), Some(&Value::Bool(true)), "{}", window.host.preview().canonical());
}

/// Never: the session's compile of an open script passes a stage that the editor and the solver's own view refuse, or
/// says of it something else. All three have the limits of one file (`own_stage_limits.json`).
#[test]
fn the_sessions_compile_of_a_stage_says_what_the_editor_says() {
    let window = Window::open("stage-limits");
    let shipped = |file: &str| {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/examples").join(file);
        std::fs::read_to_string(path).expect("an example").replace("\r\n", "\n")
    };
    let (rings, ball) = (shipped("stages/01_hopf_rings.6cs"), shipped("glsl/01_angle_ball.6cs"));
    let header = rings.lines().find(|line| line.starts_with("stage ")).expect("a stage's header");
    let importing = rings.replacen(header, &format!("{header}\nimport h \"{}\";", sha256_hex(ball.as_bytes())), 1);
    let refused = Some("LG2:type.stage_rule_violation");
    for (label, source, code) in [
        ("a map", rings.clone(), None),
        ("a map in GLSL", ball.clone(), None),
        ("a colour", shipped("stages/05_cap_shell_colours.6cs"), None),
        ("a module", WORD.to_owned(), None),
        ("a map that counts more than it says", rings.replacen("ops 193", "ops 1", 1), refused),
        ("the same in GLSL", ball.replacen("ops 86", "ops 1", 1), refused),
        ("a map that may count too much", rings.replacen("ops 193", "ops 100000", 1), refused),
        ("a map that imports", importing, refused),
    ] {
        window.editor.set_text(&source);
        let read = window.editor.diagnose();
        let found = read.get("diagnostics").and_then(Value::as_array).expect("the diagnostics");
        assert_eq!(found.first().map(|one| field(one, "code")), code, "{label}: {}", read.canonical());
        let id = window.writes(&source);
        let compiled = window.compiles(&id);
        assert_eq!(compiled.get("passed"), Some(&Value::Bool(code.is_none())), "{label}: {}", compiled.canonical());
        let problems = compiled.get("problems").and_then(Value::as_array).expect("the problems");
        let words = |list: &[Value], key: &str| {
            list.iter().map(|one| [field(one, "code"), field(one, key)].map(str::to_owned)).collect::<Vec<_>>()
        };
        assert_eq!(words(problems, "message"), words(found, "summary"), "{label}");
        window.closes(&id);
    }
}
