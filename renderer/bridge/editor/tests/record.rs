//! Whose text a script is, over the end of the program (BND.18 to BND.21): the scripts of the solver's own solves as the
//! panel drives them through the C interfaces, with the account's record in a folder of the test and never the solver's. A
//! restart is the end of one host and the start of another one, over the same solve, files and record. Every key is
//! synthetic and every frame a fake core's, so none of this is Windows, input or GPU evidence.

#[path = "../../host/tests/clock/mod.rs"]
mod clock;
mod driver;

use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use c600_digest::sha256_hex;
use c600_kernel::json::{self, Value};
use c600_kernel::Kernel;
use c600_shell_editor::{M6E_E_REFUSED, M6E_OK};
use c600_shell_host::own_views::m6h_own_view_hold;
use c600_shell_host::turns::Puzzle;
use c600_shell_host::{fixture, M6H_OK};
use driver::*;

/// A tool that proposes a word.
const TRY: &str = "edition \"6cs-1\";\nmodule mine requires [];\n\n\
    export command tryword() -> record { base: Text, id: Text } effects [preview] {\n    \
    let r = propose(word[1, 3], target(\"operation.preview\"));\n    \
    return record { base = receipt_base(r), id = receipt_id(r) };\n}\n";
/// A tool that proposes nothing, so that one of another author may run.
const COUNT: &str = "edition \"6cs-1\";\nmodule mine requires [];\n\n\
    export command tryword() -> Nat effects [] {\n    return 3;\n}\n";
const RECORD: &str = "workspace-record.json";
const RECORD_LOCK: &str = "workspace-record.lock";
const SET_ASIDE: &str = "workspace-record.set-aside-1.json";

fn text(text: &str) -> Value {
    Value::String(text.to_owned())
}

/// The tool in another text: the same program, and other bytes.
fn variant(n: usize) -> String {
    format!("{TRY}{}", "\n".repeat(n))
}

/// What stays when the program ends: a solve, the solver's scripts and the account's folder.
struct Place(PathBuf);

impl Place {
    fn new(name: &str) -> Place {
        let place = Place(PathBuf::from(fresh(&format!("record-{name}"))));
        fs::create_dir_all(place.0.join("scripts")).unwrap();
        place
    }

    fn at(&self, name: &str) -> String {
        self.0.join(name).to_str().unwrap().to_owned()
    }

    fn script(&self, name: &str) -> PathBuf {
        self.0.join("scripts").join(name)
    }

    fn record(&self) -> Option<String> {
        fs::read_to_string(self.0.join("account").join(RECORD)).ok()
    }

    /// The class that the record in `folder` has of `source`, with what stands behind it.
    fn entry(&self, folder: &str, source: &str) -> Option<String> {
        let record = json::parse(&fs::read(self.0.join(folder).join(RECORD)).ok()?).expect("a record");
        let entries = record.get("entries").and_then(Value::as_array).expect("the entries");
        let digest = text(&sha256_hex(source.as_bytes()));
        let entry = entries.iter().find(|entry| entry.as_array().unwrap()[0] == digest)?;
        Some(Value::Array(entry.as_array().unwrap()[1..].to_vec()).canonical())
    }

    /// Every file of the solve `solve` with its bytes.
    fn files(&self, solve: &str) -> Vec<(String, Vec<u8>)> {
        let entries = fs::read_dir(self.0.join(solve)).expect("the solve").filter_map(Result::ok);
        let files = entries.filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_file()));
        let mut files: Vec<_> = files
            .map(|file| (file.file_name().to_string_lossy().into_owned(), fs::read(file.path()).unwrap_or_default()))
            .collect();
        files.sort();
        files
    }

    fn lock_at(path: &Path) -> File {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        let lock = File::create(path).unwrap();
        lock.try_lock().expect("the lock is free");
        lock
    }

    /// Starts the program and opens the solve `solve`, a new one the first time.
    fn start_in(&self, solve: &str) -> Program<'_> {
        let host = Host::start();
        host.account(&self.at("account"));
        let mut args = self.args(solve);
        let row = if self.0.join(solve).exists() {
            "session.resume"
        } else {
            args.push(("confirm", Value::Bool(true)));
            "session.new"
        };
        host.solve(row, object(args));
        Program { place: self, host, editor: Editor::new() }
    }

    fn start(&self) -> Program<'_> {
        self.start_in("solve")
    }

    fn args(&self, solve: &str) -> Vec<(&'static str, Value)> {
        let menu = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../research/jumbling/fixtures/wj-I_a.json");
        vec![("session", text(&self.at(solve))), ("menu", text(menu.to_str().unwrap()))]
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn object(fields: Vec<(&str, Value)>) -> Value {
    Value::Object(fields.into_iter().map(|(key, value)| (key.to_owned(), value)).collect())
}

/// One start of the program, with the panel's editor. Its drop is the program's end.
struct Program<'a> {
    place: &'a Place,
    host: Host,
    editor: Editor,
}

impl Program<'_> {
    /// Runs a row that needs none of the window's picture.
    fn row(&self, row: &str, args: Vec<(&str, Value)>) -> Value {
        let (answer, _) = self.host.invoke_with(row, &object(args).canonical());
        assert_eq!(status(&answer), "completed", "{row}: {}", answer.canonical());
        answer.get("document").expect("the document").clone()
    }

    fn on(&self, row: &str, args: Vec<(&str, Value)>) {
        self.host.document_row(row, &object(args));
    }

    fn file(&self, name: &str) -> Value {
        text(&format!("{}/{name}", self.host.grant(&self.place.at("scripts"))))
    }

    /// The host hears of the text with `digest`, as the panel tells it: its class.
    fn told(&self, digest: &str, route: &str) -> String {
        self.host.came(digest, route, "");
        field(&self.host.answer(), "author").to_owned()
    }

    /// A new empty script, shown in the field: its id.
    fn new_script(&self) -> String {
        let id = field(&self.row("file.document.new", vec![("kind", text("script"))]), "document").to_owned();
        assert_eq!(self.told(&sha256_hex(b""), "opened"), "own");
        id
    }

    /// The solver types until the script `id` is `source`: its class.
    fn types(&self, id: &str, source: &str) -> String {
        self.host.changed();
        self.host.edit_script(id, source);
        self.told(&sha256_hex(source.as_bytes()), "typed")
    }

    fn save(&self, id: &str) {
        self.on("file.document.save", vec![("document", text(id))]);
    }

    fn save_as(&self, id: &str, name: &str) {
        let destination = self.file(name);
        self.on("file.document.save_as", vec![("document", text(id)), ("destination", destination)]);
    }

    fn close(&self, id: &str) {
        self.on("file.document.close", vec![("document", text(id)), ("discard", Value::Bool(false))]);
    }

    /// Opens the script `name` and shows it: its id and its class.
    fn open(&self, name: &str) -> (String, String) {
        let file = self.file(name);
        let id = field(&self.row("file.document.open", vec![("file", file)]), "document").to_owned();
        let class = self.show(&id);
        (id, class)
    }

    /// Shows the open script `id`: its class.
    fn show(&self, id: &str) -> String {
        let contents = field(&self.host.document(id), "contents").replace("\r\n", "\n");
        self.told(&sha256_hex(contents.as_bytes()), "opened")
    }

    fn class(&self, name: &str) -> String {
        self.open(name).1
    }

    /// Opens a practice copy: the answer.
    fn practise(&self) -> Value {
        let checkout = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
        let assets = checkout.join("assets");
        let kernel = std::sync::Arc::new(Kernel::load(&assets).unwrap());
        let menu = checkout.join("research/jumbling/fixtures/wj-I_a.json");
        fixture::write(kernel, &assets, &menu, &self.place.0.join("fixture"), &["KeyK"]).unwrap();
        let mut args = self.place.args("practice");
        args.push(("fixture", text(&self.place.at("fixture/fixture.json"))));
        args.push(("confirm", Value::Bool(true)));
        self.host.solve("session.practice", object(args))
    }

    /// Checks and activates the shown tool, whose text is `source`, and runs it: whether its word is a preview. The check
    /// refuses a tool that may prepare none.
    fn prepares(&self, source: &str) -> bool {
        self.told(&sha256_hex(source.as_bytes()), "typed");
        let answer = self.host.answer();
        let lineage = answer.get("lineage").expect("the lineage").canonical();
        self.editor.set_text(source);
        assert_eq!(self.editor.set_fork(field(&answer, "author"), &lineage), M6E_OK);
        let (code, refusal) = self.editor.check();
        if code == M6E_E_REFUSED {
            assert!(refusal.contains("prepares no preview") || refusal.contains("never approved"), "{refusal}");
            return false;
        }
        let (_, program) = self.editor.program(source);
        assert_eq!(self.host.set_program(&program), M6H_OK, "{}", self.host.error());
        self.host.register("mine", "tryword", "tryword", "");
        let (receipt, _) = self.host.invoke("tool.mine.tryword");
        assert_eq!(status(&receipt), "running", "{}", receipt.canonical());
        let (run, result) = self.host.ran();
        assert_eq!(field(&run, "status"), "completed", "{run:?}");
        assert_eq!(field(result.get("label").expect("a label"), "author"), field(&answer, "author"));
        field(&result, "state") == "preview"
    }

    /// Checks and activates the shown tool, whose text is `source`, and runs it: how the run ended, or why the host takes no
    /// program of it.
    fn runs(&self, source: &str) -> Result<String, String> {
        self.editor.set_text(source);
        assert_eq!(self.editor.set_author(field(&self.host.answer(), "author")), M6E_OK);
        let (code, answer) = self.editor.check();
        assert_eq!(code, M6E_OK, "{answer}");
        if self.host.set_program(&self.editor.program(source).1) != M6H_OK {
            return Err(self.host.error());
        }
        self.host.register("mine", "tryword", "tryword", "");
        assert_eq!(status(&self.host.invoke("tool.mine.tryword").0), "running");
        Ok(field(&self.host.ran().0, "status").to_owned())
    }

    /// Asks for the sheet of the open script with the text `source`.
    fn sheet(&self, source: &str) -> Result<Value, String> {
        let asked =
            self.host.copies(&object(vec![("do", text("script")), ("digest", text(&sha256_hex(source.as_bytes())))]));
        self.host.copies_told(asked.get("number").and_then(Value::as_i64).expect("a number"))
    }

    /// The line about the record that the next shown text brings, if any.
    fn notice(&self) -> Option<String> {
        self.host.came(&sha256_hex(b""), "opened", "");
        self.host.answer().get("notice").expect("a notice").as_str().map(str::to_owned)
    }
}

/// A script that the solver wrote and saved is theirs after the program was closed and opened again, in this solve and in
/// another one, and it prepares its preview at once. A rename, a copy and other line ends change nothing of that.
#[test]
fn an_own_script_is_the_solvers_after_a_restart() {
    let place = Place::new("own");
    {
        let program = place.start();
        let id = program.new_script();
        assert_eq!(program.types(&id, TRY), "own");
        program.save_as(&id, "mine.6cs");
        program.close(&id);
        assert!(program.notice().is_none());
    }
    assert_eq!(place.entry("account", TRY).as_deref(), Some("[\"own\"]"));
    fs::copy(place.script("mine.6cs"), place.script("copy.6cs")).unwrap();
    fs::write(place.script("windows.6cs"), TRY.replace('\n', "\r\n")).unwrap();
    {
        let program = place.start();
        assert_eq!(program.class("mine.6cs"), "own");
        assert!(program.prepares(TRY), "a run prepares its preview");
    }
    fs::rename(place.script("mine.6cs"), place.script("renamed.6cs")).unwrap();
    let program = place.start_in("another solve");
    for name in ["renamed.6cs", "copy.6cs", "windows.6cs"] {
        let (id, class) = program.open(name);
        assert_eq!(class, "own", "{name}");
        program.close(&id);
    }
    // A new version keeps the class of its parent, and a change in the file by another program is nobody's known text.
    let (id, _) = program.open("copy.6cs");
    assert_eq!(program.types(&id, &variant(1)), "own");
    program.save(&id);
    drop(program);
    fs::write(place.script("renamed.6cs"), variant(2)).unwrap();
    let program = place.start();
    assert_eq!(program.class("renamed.6cs"), "imported");
    assert!(!program.prepares(&variant(2)));
    assert_eq!(program.class("copy.6cs"), "own");
    // No path and no text is in the record.
    let record = place.record().unwrap();
    for part in ["scripts", "6cs\"", "tryword", "edition", "copy", &*place.0.to_string_lossy()] {
        assert!(!record.contains(part), "{part}: {record}");
    }
}

/// Another person's script stays an import over a change, a save, another name and any number of restarts. The one way to
/// make its text the solver's own is a copy by hand into a new script (BND.20), and that holds after a restart too.
#[test]
fn an_import_stays_an_import() {
    let place = Place::new("import");
    fs::write(place.script("theirs.6cs"), TRY).unwrap();
    {
        let program = place.start();
        let (id, class) = program.open("theirs.6cs");
        assert_eq!(class, "imported");
        assert!(!program.prepares(TRY));
        program.save(&id);
        program.save_as(&id, "mine.6cs");
        assert_eq!(program.types(&id, &variant(1)), "imported");
        program.save(&id);
        program.close(&id);
        assert_eq!(program.class("theirs.6cs"), "imported");
    }
    let origin = sha256_hex(TRY.as_bytes());
    for source in [TRY, &variant(1)] {
        assert_eq!(place.entry("account", source), Some(format!("[\"imported\",\"{origin}\"]")));
    }
    fs::rename(place.script("mine.6cs"), place.script("renamed.6cs")).unwrap();
    for start in 0..2 {
        let program = place.start();
        for name in ["theirs.6cs", "renamed.6cs"] {
            let (id, class) = program.open(name);
            assert_eq!(class, "imported", "{name}, start {start}");
            program.save(&id);
            program.close(&id);
        }
    }
    {
        let program = place.start();
        let id = program.new_script();
        assert_eq!(program.types(&id, &variant(1)), "own");
        program.save_as(&id, "copied.6cs");
    }
    let program = place.start();
    assert_eq!(program.class("copied.6cs"), "own");
    assert_eq!(program.class("theirs.6cs"), "imported", "the text that was not copied");
}

/// Bytes that the solver wrote here first stay theirs when a file brings them back: they are the same bytes, and somebody
/// who sends them takes nothing away.
#[test]
fn an_import_of_the_solvers_own_bytes_takes_nothing_away() {
    let place = Place::new("sent-back");
    {
        let program = place.start();
        let id = program.new_script();
        program.types(&id, TRY);
        program.save_as(&id, "mine.6cs");
    }
    let program = place.start();
    let id = program.new_script();
    assert_eq!(program.told(&sha256_hex(TRY.as_bytes()), "imported"), "own");
    program.host.edit_script(&id, TRY);
    program.save_as(&id, "sent back.6cs");
    drop(program);
    let program = place.start();
    assert_eq!(program.class("mine.6cs"), "own");
    assert_eq!(program.class("sent back.6cs"), "own");
}

/// A fork of a built-in tool stays one, with the digest that it began as and the modules that it descends from.
#[test]
fn a_fork_stays_a_fork_with_its_origin() {
    let place = Place::new("fork");
    {
        let program = place.start();
        let id = program.new_script();
        program.host.came(&sha256_hex(TRY.as_bytes()), "forked", "[\"words\"]");
        program.host.edit_script(&id, TRY);
        assert_eq!(program.types(&id, &variant(1)), "forked_built_in");
        program.save_as(&id, "fork.6cs");
    }
    let entry = format!("[\"forked_built_in\",\"{}\",[\"words\"]]", sha256_hex(TRY.as_bytes()));
    assert_eq!(place.entry("account", &variant(1)), Some(entry.clone()));
    let program = place.start();
    let (id, class) = program.open("fork.6cs");
    assert_eq!(class, "forked_built_in");
    assert_eq!(program.host.answer().get("lineage").unwrap().canonical(), "[\"words\"]");
    assert!(program.prepares(&variant(1)), "a fork of a tool of the base tier prepares its preview");
    assert_eq!(program.types(&id, &variant(2)), "forked_built_in");
    program.save(&id);
    drop(program);
    assert_eq!(place.entry("account", &variant(2)), Some(entry), "a new version has the same origin");
}

/// A text is written down when it runs and when the session keeps it, and not for each change: a script whose text only ran
/// is the solver's when they put it into a file by another way, and an unsaved one that the exit kept is theirs when it is
/// open again.
#[test]
fn a_text_that_ran_or_that_the_session_kept_is_known_after_a_restart() {
    let place = Place::new("kept");
    {
        let program = place.start();
        let id = program.new_script();
        program.types(&id, &variant(1));
        assert_eq!(program.types(&id, TRY), "own");
        assert!(program.prepares(TRY));
        assert_eq!(program.types(&id, &variant(2)), "own");
        program.on("app.exit", Vec::new());
    }
    assert_eq!(place.entry("account", &variant(1)), None, "a text that was only typed");
    fs::write(place.script("ran.6cs"), TRY).unwrap();
    fs::write(place.script("typed.6cs"), variant(1)).unwrap();
    let program = place.start();
    assert_eq!(program.show("untitled-1"), "own", "the script that came back");
    assert!(program.prepares(&variant(2)));
    assert_eq!(program.class("ran.6cs"), "own");
    assert_eq!(program.class("typed.6cs"), "imported");
}

/// The solver types and saves within one frame: the editor told of the change and not yet of the text. The save writes the
/// text down with the class that it gets.
#[test]
fn a_save_in_the_frame_of_the_last_letter_is_written_down() {
    let place = Place::new("same-frame");
    fs::write(place.script("theirs.6cs"), TRY).unwrap();
    {
        let program = place.start();
        let id = program.new_script();
        program.types(&id, &variant(1));
        program.host.changed();
        program.host.edit_script(&id, &variant(2));
        program.save_as(&id, "mine.6cs");
        let (id, _) = program.open("theirs.6cs");
        program.host.changed();
        program.host.edit_script(&id, &variant(3));
        program.save(&id);
        assert_eq!(program.told(&sha256_hex(variant(3).as_bytes()), "typed"), "imported");
    }
    assert_eq!(place.entry("account", &variant(2)).as_deref(), Some("[\"own\"]"));
    let program = place.start();
    assert_eq!(program.class("mine.6cs"), "own");
    assert_eq!(program.class("theirs.6cs"), "imported");
}

/// What the window keeps of the active version of `program`, whose text came from the script `script`.
fn kept(program: &Value, author: &str, script: &str) -> String {
    let digest = sha256_hex(field(program, "text").as_bytes());
    let fields =
        [("text", digest.as_str()), ("closure", field(program, "closure")), ("author", author), ("script", script)];
    object(fields.map(|(key, value)| (key, text(value))).to_vec()).canonical()
}

/// The check of the kept text `source` in an editor of its own, with the class that the host knows it by; its program.
fn checked(program: &Program, source: &str) -> Value {
    let whose = program.host.known(&sha256_hex(source.as_bytes()));
    let editor = Editor::new();
    let lineage = whose.get("lineage").expect("the lineage").canonical();
    editor.set_text(source);
    assert_eq!(editor.set_fork(field(&whose, "author"), &lineage), M6E_OK);
    editor.program(source).1
}

/// A script that was activated yesterday is active again today, and nothing else happened: no run, no preview, nothing in the
/// solve's files and no other text in the field. Its key then does what it did. The changed draft stays beside it, and a preview
/// of the old text says that the script has another one.
#[test]
fn a_version_that_was_active_is_active_again_and_nothing_runs() {
    let place = Place::new("active-again");
    let (id, was) = {
        let program = place.start();
        let id = program.new_script();
        program.types(&id, TRY);
        let (_, was) = program.editor.program(TRY);
        // It never ran: the activation alone says whose it is after the restart.
        assert_eq!(program.host.set_program(&was), M6H_OK, "{}", program.host.error());
        program.types(&id, &variant(1));
        program.on("app.exit", Vec::new());
        (id, was)
    };
    let program = place.start();
    assert_eq!(program.show(&id), "own", "the draft came back");
    let before = (place.files("solve"), program.host.digest(), program.host.document(&id));
    let again = checked(&program, TRY);
    assert_eq!(again.get("closure"), was.get("closure"));
    let answer = program.host.restore(&again, &kept(&was, "own", &id)).expect("it is active again");
    assert_eq!(answer.get("rows").expect("its rows").canonical(), "[\"tool.mine.tryword\"]");
    let after = (place.files("solve"), program.host.digest(), program.host.document(&id));
    assert_eq!(after, before, "the solve, its state and the draft are as they were");
    assert_eq!((program.host.programs().0, program.host.ends(program.host.session(), 0).1.len()), (Value::Null, 0));
    assert_eq!(program.host.preview().get("preview"), Some(&Value::Null));
    assert_eq!(program.told(&sha256_hex(variant(1).as_bytes()), "typed"), "own", "the field has its own text");
    program.host.register("mine", "tryword", "tryword", "");
    let (receipt, _) = program.host.invoke("tool.mine.tryword");
    assert_eq!(status(&receipt), "running", "{}", receipt.canonical());
    let (run, result) = program.host.ran();
    assert_eq!((field(&run, "status"), field(&result, "state")), ("completed", "preview"), "{run:?}");
    assert_eq!(field(&result, "closure"), field(&was, "closure"));
    assert_eq!(program.host.preview().get("older"), Some(&Value::Bool(true)), "{}", program.host.preview().canonical());
}

/// What is not the kept version does not become active, and each refusal leaves everything as it was: another text, another
/// closure, a class that nobody can vouch for, and a module that has an active version, which the solver chose since.
#[test]
fn only_the_kept_version_becomes_active_again() {
    let place = Place::new("only-kept");
    let was = {
        let program = place.start();
        let id = program.new_script();
        program.types(&id, TRY);
        let (_, was) = program.editor.program(TRY);
        assert_eq!(program.host.set_program(&was), M6H_OK, "{}", program.host.error());
        was
    };
    let program = place.start();
    let refused = |program_: &Value, kept: &str| {
        let why = program.host.restore(program_, kept).unwrap_err();
        let row = "tool.mine.tryword";
        // SAFETY: a live handle and readable bytes.
        let code = unsafe { m6h_own_view_hold(program.host.host, row.as_ptr(), row.len(), "[]".as_ptr(), 2, 0) };
        assert_ne!(code, M6H_OK);
        assert!(program.host.error().contains("is not active"), "{why}: {}", program.host.error());
        why
    };
    let known = checked(&program, TRY);
    let other = program.editor.program(&variant(1)).1;
    assert!(refused(&other, &kept(&was, "own", "x")).contains("its text is not the one that was active"));
    let closure = kept(&was, "own", "x").replace(field(&was, "closure"), &"0".repeat(64));
    assert!(refused(&known, &closure).contains("what it imports is not what it was active with"));
    let nobody = kept(&other, "own", "x");
    assert!(refused(&other, &nobody).contains("nothing says any more whose script it is"), "no record has that text");
    for malformed in ["", "{}", "[]", r#"{"text":"a","closure":"b"}"#] {
        assert_eq!(refused(&known, malformed), "the kept version is malformed");
    }
    // The solver was faster.
    let id = program.new_script();
    program.types(&id, &variant(2));
    let (_, newer) = program.editor.program(&variant(2));
    assert_eq!(program.host.set_program(&newer), M6H_OK, "{}", program.host.error());
    let why = program.host.restore(&known, &kept(&was, "own", "x")).unwrap_err();
    assert!(why.contains("a version of mine is active already"), "{why}");
    // And a restored one gives way to the one that the solver activates.
    drop(program);
    let program = place.start();
    program.host.restore(&checked(&program, TRY), &kept(&was, "own", "x")).expect("active again");
    assert!(program.prepares(&variant(3)));
}

/// Another person's script that was active is active again as an import, and stays one: it draws nothing and prepares nothing, and the
/// kept word cannot make it the solver's own.
#[test]
fn an_import_comes_back_as_an_import() {
    let place = Place::new("import-again");
    let theirs = "edition \"6cs-1\";\nmodule theirs requires [];\n\nexport command two() -> Nat effects [] {\n    return 2;\n}\n";
    fs::write(place.script("theirs.6cs"), theirs).unwrap();
    let was = {
        let program = place.start();
        assert_eq!(program.class("theirs.6cs"), "imported");
        assert_eq!(program.editor.set_fork("imported", "[]"), M6E_OK);
        let (_, was) = program.editor.program(theirs);
        assert_ne!(program.host.set_program(&was), M6H_OK, "nobody agreed to it");
        program.host.trust(theirs);
        assert_eq!(program.host.set_program(&was), M6H_OK, "{}", program.host.error());
        was
    };
    let program = place.start();
    assert_eq!(field(&program.host.known(&sha256_hex(theirs.as_bytes())), "author"), "imported");
    assert_eq!(program.editor.set_fork("own", "[]"), M6E_OK);
    let own = program.editor.program(theirs).1;
    for (bundle, author) in [(&own, "own"), (&own, "imported")] {
        assert!(program.host.restore(bundle, &kept(&was, author, "x")).is_err(), "{author}");
    }
    program.host.restore(&checked(&program, theirs), &kept(&was, "imported", "x")).expect("active again");
    program.host.register("theirs", "two", "two", "");
    assert_eq!(status(&program.host.invoke("tool.theirs.two").0), "running");
    let (run, result) = program.host.ran();
    assert_eq!((field(&run, "status"), field(&result, "author")), ("completed", "imported"), "{run:?}");
    let refusal = program.editor.set_fork("imported", "[]");
    assert_eq!(refusal, M6E_OK);
    assert!(!program.prepares(TRY) || program.class("theirs.6cs") == "imported");
    assert_eq!(program.class("theirs.6cs"), "imported", "the copy by hand is still the one way");
}

/// Nothing is the solver's own from a damaged record. They are told once, the file is kept beside a new one, and the rest
/// goes on: the script opens, and what is saved from then on is known again.
#[test]
fn a_damaged_a_missing_and_an_unreadable_record() {
    let place = Place::new("damaged");
    let record = place.0.join("account").join(RECORD);
    let save = |n: usize| {
        let program = place.start();
        let id = program.new_script();
        assert_eq!(program.types(&id, &variant(n)), "own");
        program.save_as(&id, &format!("{n}.6cs"));
    };
    save(1);
    let whole = fs::read(&record).unwrap();
    let large = [&whole[..], &vec![b' '; 1 << 20]].concat();
    for damaged in [whole[..whole.len() / 2].to_vec(), large] {
        fs::write(&record, &damaged).unwrap();
        {
            let program = place.start();
            assert_eq!(program.class("1.6cs"), "imported");
            let deadline = Instant::now() + Duration::from_secs(60);
            let first = field_or_none(&program.host.answer(), "notice");
            let line = first.or_else(|| loop {
                if let Some(line) = program.notice() {
                    break Some(line);
                }
                assert!(Instant::now() < deadline, "the solver is not told");
            });
            let line = line.unwrap();
            assert!(line.contains("damaged") && line.contains("copy its text into a new script"), "{line}");
            assert!(!line.contains(&*place.0.to_string_lossy()), "{line}");
            assert_eq!(program.notice(), None, "once");
        }
        assert_eq!(fs::read(place.0.join("account").join(SET_ASIDE)).unwrap(), damaged);
        fs::remove_file(place.0.join("account").join(SET_ASIDE)).unwrap();
        save(2);
        let program = place.start();
        assert_eq!((&*program.class("2.6cs"), &*program.class("1.6cs")), ("own", "imported"));
        drop(program);
        fs::write(&record, &whole).unwrap();
        fs::remove_file(place.script("2.6cs")).unwrap();
    }

    fs::remove_file(&record).unwrap();
    {
        let program = place.start();
        assert_eq!((&*program.class("1.6cs"), program.notice()), ("imported", None));
    }

    // One that the system does not give says nothing of anybody (BND.21): `unknown`, and not `imported`.
    let _ = fs::remove_file(&record);
    fs::create_dir(&record).unwrap();
    let program = place.start();
    assert_eq!(program.class("1.6cs"), "unknown");
    assert!(!program.prepares(&variant(1)));
    let id = program.new_script();
    assert_eq!(program.types(&id, &variant(3)), "own", "a new script is the solver's");
    drop(program);
    fs::remove_dir(&record).unwrap();
    fs::write(&record, &whole).unwrap();
    assert_eq!(place.start().class("1.6cs"), "own", "it reads again");
}

fn field_or_none(value: &Value, key: &str) -> Option<String> {
    value.get(key)?.as_str().map(str::to_owned)
}

/// While another program holds the record's lock, a save and an opening wait for nothing. When the lock is free the entry
/// is written. A program that ends before that, as in a crash between the text's write and the record's, leaves the script
/// whole and without an entry, so it reads as imported and never as somebody's own.
#[test]
fn a_locked_record_and_an_end_before_its_write() {
    let place = Place::new("locked");
    let account = place.0.join("account");
    let lock_path = account.join(RECORD_LOCK);
    let (gate, pass) = clock::Gate::new();
    let held_lock = gate.hold_resource(pass, "the record lock is held", move || Place::lock_at(&lock_path));
    {
        let program = place.start();
        let id = program.new_script();
        program.types(&id, TRY);
        // No write gives up meanwhile, so who waits for one waits until the lock is free.
        let patient = clock::Patient::with(&account);
        gate.check_call("save_as or class waited for the locked record", || {
            program.save_as(&id, "mine.6cs");
            assert_eq!(program.class("mine.6cs"), "own");
        });
        drop(patient);
        // The program ends while the lock is held: its end gives the write a moment, and gives it up then.
        gate.check_call("the program's end waits until the record is free", || drop(program));
    }
    assert_eq!((place.record(), fs::read(place.script("mine.6cs")).unwrap()), (None, TRY.as_bytes().to_vec()));
    {
        let program = place.start();
        assert_eq!(program.class("mine.6cs"), "imported");
        let id = program.new_script();
        program.types(&id, &variant(1));
        let _patient = clock::Patient::with(&account);
        gate.check_call("later save_as waited for the locked record", || program.save_as(&id, "later.6cs"));
        held_lock.release("a call waited for the locked record");
    }
    let program = place.start();
    assert_eq!((&*program.class("later.6cs"), &*program.class("mine.6cs")), ("own", "imported"));
}

/// Two windows of the program at once know each other's scripts without a restart, and neither loses an entry.
#[test]
fn two_programs_write_in_turn() {
    let place = Place::new("two");
    let programs = [place.start_in("one"), place.start_in("two")];
    for turn in 0..4 {
        let (writer, reader) = (&programs[turn % 2], &programs[1 - turn % 2]);
        let id = writer.new_script();
        writer.types(&id, &variant(turn));
        writer.save_as(&id, &format!("{turn}.6cs"));
        writer.close(&id);
        let deadline = Instant::now() + Duration::from_secs(60);
        while place.entry("account", &variant(turn)).is_none() {
            assert!(Instant::now() < deadline, "nothing is written");
            std::thread::sleep(Duration::from_millis(2));
        }
        let (id, class) = reader.open(&format!("{turn}.6cs"));
        assert_eq!(class, "own", "turn {turn}");
        reader.close(&id);
    }
    drop(programs);
    let program = place.start();
    for turn in 0..4 {
        assert_eq!(program.class(&format!("{turn}.6cs")), "own");
    }
}

/// Another window fills the record while a script is open here. Its entry is there again when this program ends.
#[test]
fn a_full_record_keeps_the_class_of_an_open_script() {
    let place = Place::new("full");
    {
        let program = place.start();
        let id = program.new_script();
        program.types(&id, TRY);
        program.save_as(&id, "mine.6cs");
    }
    let full = || {
        let entry = |n: usize| format!("[\"{}\",\"own\"]", sha256_hex(n.to_string().as_bytes()));
        let entries = (0..2_048).map(entry).collect::<Vec<_>>().join(",");
        let form = "\"format\":\"magic600-workspace-record\",\"replaced\":0,\"version\":1";
        fs::write(place.0.join("account").join(RECORD), format!("{{\"entries\":[{entries}],{form}}}\n")).unwrap();
    };
    for (closes, entry) in [(false, Some("[\"own\"]")), (true, None)] {
        {
            let program = place.start();
            let (id, class) = program.open("mine.6cs");
            assert_eq!(class, "own");
            if closes {
                program.close(&id);
            }
            full();
        }
        assert_eq!(place.entry("account", TRY).as_deref(), entry, "closed: {closes}");
    }
}

/// A measured run has a record in its own folder. It never reads the solver's, and never writes there.
#[test]
fn a_measured_run_leaves_the_solvers_record_alone() {
    let place = Place::new("measured");
    {
        let program = place.start();
        let id = program.new_script();
        program.types(&id, TRY);
        program.save_as(&id, "mine.6cs");
    }
    let before = place.record();
    let host = Host::start();
    host.account(&place.at("account"));
    host.switch("record-measured-run", Puzzle::JumbleOff);
    let own = host.folder().join(RECORD);
    assert!(!own.exists() && !own.with_file_name(RECORD_LOCK).exists(), "no script, no record");
    let program = Program { place: &place, host, editor: Editor::new() };
    assert_eq!(program.class("mine.6cs"), "imported");
    let id = program.new_script();
    assert_eq!(program.types(&id, &variant(1)), "own");
    program.save_as(&id, "measured.6cs");
    assert!(program.prepares(&variant(1)));
    program.host.retire();
    program.host.switch("record-measured-next", Puzzle::JumbleOff);
    assert_eq!(program.class("measured.6cs"), "imported", "each run has its own");
    drop(program);
    assert!(own.exists());
    assert_eq!(place.record(), before);
    let program = place.start();
    assert_eq!((&*program.class("mine.6cs"), &*program.class("measured.6cs")), ("own", "imported"));
}

/// A practice copy has a record of its own as well, also when it is opened again later as a solve; the solve that the
/// solver returns to has the account's.
#[test]
fn a_practice_copy_leaves_the_solvers_record_alone() {
    let place = Place::new("practice");
    let program = place.start();
    let id = program.new_script();
    program.types(&id, TRY);
    program.save_as(&id, "mine.6cs");
    program.close(&id);
    let copy = program.practise();
    assert_eq!(program.class("mine.6cs"), "imported");
    let id = program.new_script();
    assert_eq!(program.types(&id, &variant(1)), "own");
    program.save_as(&id, "practice.6cs");
    program.close(&id);
    let Some(Value::Object(mut leave)) = copy.get("practice").cloned() else { panic!("{copy:?}") };
    leave.insert("confirm".to_owned(), Value::Bool(true));
    program.host.solve("session.practice", Value::Object(leave));
    assert_eq!((&*program.class("mine.6cs"), &*program.class("practice.6cs")), ("own", "imported"));
    drop(program);
    assert_eq!(place.entry("account", &variant(1)), None);
    assert_eq!(place.entry("practice", &variant(1)).as_deref(), Some("[\"own\"]"));

    let program = place.start_in("practice");
    assert_eq!((&*program.class("mine.6cs"), &*program.class("practice.6cs")), ("imported", "own"));
}

/// Never: a module of the solver's counts as another author's because they saved it from a practice copy, whose own record
/// does not know the text.
#[test]
fn an_own_module_that_is_saved_from_a_practice_copy_is_the_solvers() {
    let place = Place::new("module");
    let theirs = desk::cycles(3).replace("module cycles", "module theirs");
    fs::write(place.script("theirs.6cs"), &theirs).unwrap();
    let program = place.start();
    let save = |source: &str| {
        let asked = program.host.copies(&desk::request("save", &[("text", source)]));
        let saved = program.host.copies_told(desk::number(&asked, "number"))?;
        Ok::<_, String>((field(&saved, "origin").to_owned(), desk::number(&saved, "number")))
    };
    let (id, tools) = (program.new_script(), desk::cycles(2));
    program.types(&id, &tools);
    program.save_as(&id, "tools.6cs");
    assert_eq!(save(&tools), Ok(("own".to_owned(), 1)));
    program.close(&id);
    program.practise();
    let (id, class) = program.open("tools.6cs");
    assert_eq!(class, "imported");
    assert_eq!(save(&tools), Ok(("own".to_owned(), 2)), "the account knows the text");
    // The record of the practice copy has it as imported from now on.
    program.save_as(&id, "again.6cs");
    assert_eq!(save(&tools), Ok(("own".to_owned(), 3)));
    let typed = format!("{tools}\n");
    program.types(&id, &typed);
    program.save_as(&id, "typed.6cs");
    assert_eq!(save(&typed), Ok(("own".to_owned(), 4)), "typed into the solver's own text");
    program.close(&id);
    // Another author's stays one.
    let (id, _) = program.open("theirs.6cs");
    program.save_as(&id, "theirs-again.6cs");
    assert_eq!(save(&theirs), Ok(("imported".to_owned(), 1)));
}

/// In a measured run and in a practice copy the solver's own scripts read as imported, and nobody asks for a consent for them:
/// the account's record knows them. A text that it does not know asks there as it does everywhere.
#[test]
fn an_own_script_needs_no_consent_in_a_measured_run_or_a_practice_copy() {
    let place = Place::new("unasked");
    let theirs = format!("{COUNT}\n\n");
    fs::write(place.script("theirs.6cs"), &theirs).unwrap();
    {
        let program = place.start();
        let id = program.new_script();
        program.types(&id, COUNT);
        program.save_as(&id, "mine.6cs");
        program.close(&id);
    }
    let before = place.record();
    let apart = |program: &Program| {
        let (id, class) = program.open("mine.6cs");
        assert_eq!(class, "imported");
        assert_eq!(program.runs(COUNT).as_deref(), Ok("completed"));
        let why = program.sheet(COUNT).unwrap_err();
        assert_eq!(why, "this script was not looked at: it is your own text, and nobody has to agree to it");
        // What the solver types into it is theirs as well, also once it is closed and opened again.
        let typed = format!("{COUNT}\n");
        assert_eq!(program.types(&id, &typed), "imported");
        assert_eq!(program.runs(&typed).as_deref(), Ok("completed"));
        program.save_as(&id, "typed.6cs");
        program.close(&id);
        let (id, _) = program.open("typed.6cs");
        assert_eq!(program.runs(&typed).as_deref(), Ok("completed"));
        program.close(&id);
        // Another author's text that is imported into it is not.
        let (id, _) = program.open("mine.6cs");
        program.host.edit_script(&id, &theirs);
        assert_eq!(program.told(&sha256_hex(theirs.as_bytes()), "imported"), "imported");
        assert!(program.runs(&theirs).unwrap_err().contains("you have not agreed to it"));
        program.types(&id, COUNT);
        program.close(&id);
        let (id, class) = program.open("theirs.6cs");
        assert_eq!(class, "imported");
        let why = program.runs(&theirs).unwrap_err();
        assert!(why.contains("another author wrote it, and you have not agreed to it"), "{why}");
        assert!(program.sheet(&theirs).is_ok());
        program.close(&id);
        fs::remove_file(place.script("typed.6cs")).unwrap();
    };
    let host = Host::start();
    host.account(&place.at("account"));
    host.switch("record-measured-unasked", Puzzle::JumbleOff);
    apart(&Program { place: &place, host, editor: Editor::new() });
    let program = place.start();
    program.practise();
    apart(&program);
    drop(program);
    assert_eq!(place.record(), before, "the solver's record was written");
}
