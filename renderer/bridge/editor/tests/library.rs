//! The solver's own library (P7-H2), headless and through the C interfaces: what a script of the session is saved as, what
//! another script gets of it by name and version, what the window is told of it, and what stays. The scripts are written, saved,
//! checked and run as the window does it. Every frame is a fake core's and every key synthetic, so none of this is Windows,
//! input or GPU evidence.

mod driver;

use std::path::Path;

use c600_digest::sha256_hex;
use c600_kernel::json::{self, Value};
use c600_module::fork::{catalogue, Ingress, Kept};
use c600_shell_editor::*;
use c600_shell_host::overlay::{
    m6h_overlay_commit, m6h_overlay_copies, m6h_overlay_lay, m6h_overlay_open, m6h_overlay_preview,
};
use c600_shell_host::*;
use driver::*;

const PRODUCT: &str = r#"{"format": "magic600-overlay-product", "version": 1, "layouts": [], "keymap": [], "commands": {},
    "theme": {"families": {"instrument": {"contrast": [0, 1]}}, "densities": ["default"], "scenes": ["solving"], "roles": [],
    "scale": [0.5, 4]}}"#;
const NAMED: &str = "tool.mine.named";

fn text(text: &str) -> Value {
    Value::String(text.to_owned())
}

fn request(what: &str, more: &[(&str, &str)]) -> Value {
    let all = [("do", what)].into_iter().chain(more.iter().copied());
    Value::Object(all.map(|(name, value)| (name.to_owned(), text(value))).collect())
}

fn rows(value: &Value, key: &str) -> Vec<Value> {
    let list = value.get(key).and_then(Value::as_array);
    list.unwrap_or_else(|| panic!("no list `{key}` in {}", value.canonical())).to_vec()
}

fn number(value: &Value, key: &str) -> i64 {
    value.get(key).and_then(Value::as_i64).unwrap_or_else(|| panic!("no number `{key}` in {}", value.canonical()))
}

fn source(module: &str, imports: &str, body: &str) -> String {
    format!("edition \"6cs-1\";\nmodule {module} requires [];\n{imports}\n{body}")
}

/// A module whose `go` gives its word `times` times.
fn cycles(times: u32) -> String {
    let body = format!("export fn go(x: Word) -> Word effects [] {{\n    return w.power(x, {times});\n}}\n");
    source("cycles", "import w \"words\";\n", &body)
}

/// A module `name` that passes the call on to what `of` names.
fn passes(name: &str, of: &str) -> String {
    let body = "export fn go(x: Word) -> Word effects [] {\n    return c.go(x);\n}\n";
    source(name, &format!("import c \"{of}\";\n"), body)
}

/// The solver's script with one command, which calls `go` of what `of` names.
fn caller(of: &str) -> String {
    let body = "export command named() -> Word effects [] {\n    return c.go(word[1, 3]);\n}\n";
    source("mine", &format!("import c \"{of}\";\n"), body)
}

fn times(times: usize) -> Vec<i64> {
    [1, 3].repeat(times)
}

/// `source` after the edit that `offer` has, as the window applies it: its places count Unicode scalars.
fn edited(source: &str, offer: &Value) -> String {
    let edit = offer.get("edit").unwrap();
    let letters: Vec<char> = source.chars().collect();
    let (start, end) = (number(edit, "start") as usize, number(edit, "end") as usize);
    letters[..start].iter().chain(&field(edit, "text").chars().collect::<Vec<_>>()).chain(&letters[end..]).collect()
}

/// The program with an open session, the account's folder and the panel's editor.
struct Desk {
    host: Host,
    editor: Editor,
    name: String,
    /// The account's folder.
    user: String,
}

impl Desk {
    fn new(name: &str) -> Desk {
        Desk::over(name, &fresh(&format!("{name}-user")), false)
    }

    /// A start of the program over the account's folder `user`.
    fn over(name: &str, user: &str, safe_mode: bool) -> Desk {
        let host = Host::open(name);
        // SAFETY: a live handle and readable bytes.
        unsafe {
            let code = m6h_overlay_open(host.host, user.as_ptr(), user.len(), u32::from(safe_mode));
            host.ok(code, "the account's folder");
            host.ok(m6h_overlay_lay(host.host, PRODUCT.as_ptr(), PRODUCT.len()), "lay the overlay");
        }
        let mut editor = std::ptr::null_mut();
        // The window's text field counts Unicode scalars. SAFETY: a writable handle.
        assert_eq!(unsafe { m6e_create(M6E_UNITS_SCALAR, &mut editor) }, M6E_OK);
        Desk { host, editor: Editor(editor), name: name.to_owned(), user: user.to_owned() }
    }

    fn call(&self, request: &Value) -> Value {
        let request = request.canonical();
        // SAFETY: a live handle and readable bytes.
        self.host.ok(unsafe { m6h_overlay_copies(self.host.host, request.as_ptr(), request.len()) }, &request);
        self.host.answer()
    }

    /// The answer to `request`, which the host works out beside the frame, or its refusal.
    fn ask(&self, request: &Value) -> Result<Value, String> {
        let number = self.call(request).get("number").cloned();
        for _ in 0..20_000 {
            let taken = self.call(&self::request("take", &[]));
            if taken.get("number") == number.as_ref() {
                return match taken.get("refused").and_then(Value::as_str) {
                    None => Ok(taken.get("answer").unwrap().clone()),
                    Some(why) => Err(why.to_owned()),
                };
            }
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        panic!("no answer to {}", request.canonical());
    }

    /// Writes `source`, which came by `route`, into a script of the session and saves that as `name`: the script's document.
    fn write(&self, name: &str, source: &str, route: &str) -> String {
        let (made, _) = self.host.invoke_with("file.document.new", r#"{"kind":"script"}"#);
        let id = field(made.get("document").expect("a document"), "document").to_owned();
        // The editor shows the new empty script.
        self.host.came(&sha256_hex(b""), "typed", "");
        self.host.edit_script(&id, source);
        self.host.came(&sha256_hex(source.as_bytes()), route, "");
        let folder = fresh(&format!("{}-{name}", self.name));
        std::fs::create_dir_all(&folder).unwrap();
        let to = text(&format!("{}/{name}.6cs", self.host.grant(&folder)));
        let args = json::object([("document", text(&id)), ("destination", to)]);
        self.host.document_row("file.document.save_as", &args);
        self.host.came(&sha256_hex(b""), "typed", "");
        id
    }

    /// Ends the script `id`, so that the session has it no longer.
    fn end(&self, id: &str) {
        self.host.document_row("file.document.close", &json::object([("document", text(id))]));
    }

    /// The solver writes `source` and saves it as a module: the answer of that.
    fn save(&self, source: &str) -> Result<Value, String> {
        self.save_from(source, "typed")
    }

    fn save_from(&self, source: &str, route: &str) -> Result<Value, String> {
        let id = self.write("module", source, route);
        let saved = self.ask(&request("save", &[("text", source)]));
        self.end(&id);
        saved
    }

    fn list(&self) -> Value {
        self.ask(&request("list", &[])).unwrap_or_else(|why| panic!("{why}"))
    }

    /// The row of the module `name` in the list's library.
    fn row(&self, name: &str) -> Value {
        let all = rows(&self.list(), "library");
        all.iter().find(|row| field(row, "name") == name).unwrap_or_else(|| panic!("no {name}")).clone()
    }

    /// The version `number` of the module `name` in the list's library.
    fn version(&self, name: &str, number: i64) -> Value {
        let all = rows(&self.row(name), "versions");
        all.into_iter().find(|one| self::number(one, "version") == number).expect("a version")
    }

    fn remove(&self, name: &str, number: i64) -> Result<Value, String> {
        self.ask(&request("remove", &[("name", field(&self.version(name, number), "digest"))]))
    }

    /// The answer to bringing the version `number` of `name` back, which has the digest `digest`.
    fn restore(&self, name: &str, number: i64, digest: &str) -> Result<Value, String> {
        let of =
            [("do", text("restore")), ("name", text(name)), ("version", Value::Int(number)), ("digest", text(digest))];
        self.ask(&json::object(of))
    }

    /// What the host has for the script `source`, as the panel asks for it.
    fn stands(&self, source: &str) -> Value {
        self.call(&request("stands", &[("text", source)]))
    }

    /// Gives `source` and what the host has for it to the editor.
    fn show(&self, source: &str) {
        self.host.text(field(&self.editor.set_text(source), "digest"));
        let stands = self.stands(source).canonical();
        // SAFETY: a live handle and readable bytes.
        let code = unsafe { m6e_set_modules(self.editor.0, stands.as_ptr(), stands.len()) };
        assert_eq!(code, M6E_OK, "{}", self.editor.error());
    }

    fn check(&self, source: &str) -> Result<Value, String> {
        self.show(source);
        match self.editor.check() {
            (M6E_OK, answer) => Ok(parse(&answer)),
            (_, why) => Err(why),
        }
    }

    /// Checks and activates `source`: the check's answer.
    fn install(&self, source: &str) -> Value {
        let checked = self.check(source).unwrap_or_else(|why| panic!("{why}"));
        let expected = checked.get("active").and_then(Value::as_str).map(unhex);
        let (candidate, reference) = (unhex(field(&checked, "candidate")), unhex(field(&checked, "reference")));
        let code = self.editor.activate(field(&checked, "module"), expected, candidate, reference);
        let program = self.editor.ok(code, "activate").get("program").expect("the active program").clone();
        assert_eq!(self.host.set_program(&program), M6H_OK, "{}", self.host.error());
        for entry in rows(&program, "entries") {
            let entry = entry.as_str().unwrap();
            let _ = self.host.register(field(&program, "module"), entry, entry, "");
        }
        checked
    }

    fn run(&self) -> (Value, Value) {
        let (receipt, _) = self.host.invoke(NAMED);
        assert_eq!(status(&receipt), "running", "{}", receipt.canonical());
        self.host.ran()
    }

    /// The word that the script's run gives, which is the open preview then.
    fn word(&self) -> Vec<i64> {
        let (run, result) = self.run();
        assert_eq!(field(&run, "status"), "completed", "{}", run.canonical());
        assert_eq!(field(&result, "state"), "preview", "{}", result.canonical());
        rows(&result, "word").iter().map(|letter| letter.as_i64().unwrap()).collect()
    }

    /// Every file of the archive, by its name.
    fn files(&self) -> Vec<(String, Vec<u8>)> {
        let modules = Path::new(&self.user).join("modules");
        let mut files = Vec::new();
        for (folder, before) in [(modules.clone(), ""), (modules.join("removed"), "removed/")] {
            for entry in std::fs::read_dir(folder).into_iter().flatten().map(Result::unwrap) {
                if entry.path().is_file() {
                    let name = format!("{before}{}", entry.file_name().to_string_lossy());
                    files.push((name, std::fs::read(entry.path()).unwrap()));
                }
            }
        }
        files.sort();
        files
    }
}

/// The versions of a module's row in the list, each with whether it was removed.
fn versions(row: &Value) -> Vec<(i64, bool)> {
    let removed = |one: &Value| match one.get("removed") {
        Some(Value::Bool(removed)) => *removed,
        _ => panic!("{} does not say whether it was removed", one.canonical()),
    };
    rows(row, "versions").iter().map(|one| (number(one, "version"), removed(one))).collect()
}

const REMOVED: &str = "it was removed; bring it back from the list of your modules, or name another version";

/// The labels of a completion, by their headings in the order of the answer.
fn offered(answer: &Value) -> Vec<(String, Vec<String>)> {
    let mut all: Vec<(String, Vec<String>)> = Vec::new();
    for one in rows(answer, "candidates") {
        let (heading, label) = (field(&one, "heading").to_owned(), field(&one, "label").to_owned());
        match all.last_mut().filter(|(last, _)| *last == heading) {
            Some((_, labels)) => labels.push(label),
            None => all.push((heading, vec![label])),
        }
    }
    all
}

// Must never: an importer gets another version without an edit of its text.

#[test]
fn an_importer_stays_on_its_version_until_its_text_is_edited() {
    let desk = Desk::new("library-stays");
    let first = desk.save(&cycles(1)).unwrap();
    assert_eq!((field(&first, "module"), number(&first, "number"), field(&first, "origin")), ("cycles", 1, "own"));
    // A letter of two bytes before the import: the edit's places are the editor's, not the file's.
    let mine = caller("cycles@1").replace("import c", "# \u{fc}ber\nimport c");
    let checked = desk.install(&mine);
    let import = &rows(&checked, "imports")[0];
    let is = (field(import, "alias"), field(import, "module"), number(import, "version"), import.get("pinned"));
    assert_eq!(is, ("c", "cycles", 1, Some(&Value::Bool(true))));
    assert_eq!(rows(&checked, "imports").len(), 1, "what cycles imports itself is no import of this text");
    assert_eq!(desk.word(), times(1));
    assert_eq!(rows(&desk.stands(&mine), "take"), []);

    assert_eq!(number(&desk.save(&cycles(3)).unwrap(), "number"), 2);
    // The program that was activated runs on without a new check, and a new check gives the same program.
    assert_eq!(desk.word(), times(1));
    assert_eq!(desk.install(&mine).get("candidate"), checked.get("candidate"));
    assert_eq!(desk.word(), times(1));

    // The host offers the edit, and only the edited text gets the new version.
    let offers = rows(&desk.stands(&mine), "take");
    let [offer] = &offers[..] else { panic!("{offers:?}") };
    assert_eq!((field(offer, "name"), field(offer, "module")), ("mine", "cycles"));
    assert_eq!((number(offer, "from"), number(offer, "to")), (1, 2));
    let next = edited(&mine, offer);
    assert_eq!(next, mine.replace("cycles@1", "cycles@2"));
    assert_ne!(desk.install(&next).get("candidate"), checked.get("candidate"));
    assert_eq!(desk.word(), times(3));
    assert_eq!(rows(&desk.stands(&next), "take"), []);
}

#[test]
fn the_list_has_the_library_and_the_newer_versions_that_can_be_taken() {
    let desk = Desk::new("library-list");
    let saved = [cycles(1), cycles(2), passes("finder", "cycles@1"), passes("finder", "cycles@2"), cycles(3)]
        .map(|source| desk.save(&source).unwrap());
    let list = desk.list();
    // What the list had is there as before.
    assert_eq!((rows(&list, "copies"), rows(&list, "entries"), rows(&list, "told")), (vec![], vec![], vec![]));
    assert!(rows(&list, "modules").contains(&text("words")));
    let library = rows(&list, "library");
    assert_eq!(library.iter().map(|row| field(row, "name")).collect::<Vec<_>>(), ["cycles", "finder"]);
    let versions = rows(&library[0], "versions");
    assert_eq!(versions.iter().map(|one| number(one, "version")).collect::<Vec<_>>(), [1, 2, 3]);
    for (one, saved) in versions.iter().zip([&saved[0], &saved[1], &saved[4]]) {
        assert_eq!((field(one, "digest"), field(one, "origin")), (field(saved, "digest"), "own"));
        assert!(number(one, "saved") > 1_700_000_000 && one.get("reason") == Some(&Value::Null));
    }
    let used: Vec<_> = rows(&library[0], "used_by")
        .iter()
        .map(|by| (field(by, "name").to_owned(), number(by, "version"), number(by, "on"), number(by, "newest")))
        .collect();
    assert_eq!(used, [("finder".to_owned(), 1, 1, 3), ("finder".to_owned(), 2, 2, 3)]);
    assert_eq!(rows(&library[1], "used_by"), []);

    // The offer is one for the newest version of the importer; its text comes by the list's name and digest.
    let offers = rows(&list, "take");
    let [offer] = &offers[..] else { panic!("{offers:?}") };
    assert_eq!((field(offer, "name"), number(offer, "from"), number(offer, "to")), ("finder", 2, 3));
    assert_eq!(offer.get("reason"), Some(&Value::Null));
    let of = [("module", "finder@2"), ("digest", field(&saved[3], "digest"))];
    let given = desk.ask(&request("text", &of)).unwrap();
    assert_eq!((field(&given, "module"), field(&given, "replaces")), ("finder", ""));
    assert_eq!(field(&given, "text"), passes("finder", "cycles@2"));
    let next = desk.save(&edited(field(&given, "text"), offer)).unwrap();
    assert_eq!(number(&next, "number"), 3);
    desk.install(&caller("finder@3"));
    assert_eq!(desk.word(), times(3));
    desk.install(&caller("finder@2"));
    assert_eq!(desk.word(), times(2));
    // A digest of another version, and a version that is not there.
    for (name, digest) in [("finder@1", field(&saved[3], "digest")), ("finder@9", field(&saved[3], "digest"))] {
        let why = desk.ask(&request("text", &[("module", name), ("digest", digest)])).unwrap_err();
        assert_eq!(why, format!("there is no {name} with this digest; look at the list again"));
    }
}

#[test]
fn an_offer_of_the_list_says_why_the_edited_text_would_be_refused() {
    let desk = Desk::new("library-offer");
    let both = passes("both", "cycles@1").replace("\n\n", "\nimport f \"finder@1\";\n\n");
    for source in [&cycles(1), &passes("finder", "cycles@1"), &both, &cycles(2)] {
        desk.save(source).unwrap();
    }
    let offers = rows(&desk.list(), "take");
    let [offer, finder] = &offers[..] else { panic!("{offers:?}") };
    assert_eq!((field(finder, "name"), finder.get("reason")), ("finder", Some(&Value::Null)));
    let why = field(offer, "reason");
    assert!(why.starts_with("one program holds one version of a module"), "{why}");
    assert_eq!(desk.save(&edited(&both, offer)).unwrap_err(), format!("both was not saved: {why}"));
    // The question of a frame has the same edit and does not say so; the check of the edited text does.
    let live = rows(&desk.stands(&both), "take");
    assert_eq!((live.len(), live[0].get("edit"), live[0].get("reason")), (1, offer.get("edit"), None));
}

/// The start of the program reads the library, before any list, and a window that asks as before gets every text.
#[test]
fn a_new_start_knows_the_library() {
    let desk = Desk::new("library-start");
    desk.save(&cycles(2)).unwrap();
    desk.save(&passes("finder", "cycles@1")).unwrap();
    let user = desk.user.clone();
    drop(desk);
    let desk = Desk::over("library-start-again", &user, false);
    desk.install(&caller("finder@1"));
    assert_eq!(desk.word(), times(2));
    let all = rows(&desk.call(&request("stands", &[])), "stands");
    let names: Vec<_> = all.iter().map(|row| (field(row, "replaces"), rows(row, "line").len())).collect();
    assert_eq!(names, [("cycles@1", 1), ("finder@1", 1)]);
    // For a script that names one of them, the other is only a name.
    let one = rows(&desk.stands(&caller("cycles@1")), "stands");
    let names: Vec<_> = one.iter().map(|row| (field(row, "replaces"), rows(row, "line").len())).collect();
    assert_eq!(names, [("cycles@1", 1), ("finder@1", 0)]);
}

#[test]
fn a_library_that_cannot_be_read_is_said_to_be_one() {
    let desk = Desk::new("library-safe");
    desk.save(&cycles(2)).unwrap();
    let (user, files) = (desk.user.clone(), desk.files());
    drop(desk);
    let desk = Desk::over("library-safe-again", &user, true);
    let why = desk.check(&caller("cycles@1")).unwrap_err();
    assert!(why.contains("cycles@1 cannot be used: ") && !why.contains("you have saved no module"), "{why}");
    assert!(desk.ask(&request("save", &[("text", &cycles(3))])).is_err());
    assert_eq!(rows(&desk.list(), "library"), []);
    assert_eq!(desk.files(), files);
}

/// What a version imports of the program's modules is what is in use in their places, as for a script's own imports: a change
/// of that waits for a new check of the script, and the version stays the same.
#[test]
fn a_copy_in_use_reaches_a_script_through_a_version_only_by_a_new_check() {
    let desk = Desk::new("library-copy");
    desk.save(&cycles(2)).unwrap();
    let mine = caller("cycles@1");
    desk.install(&mine);
    assert_eq!(desk.word(), times(2));
    let copy = desk.ask(&request("copy", &[("module", "words")])).unwrap();
    let of = |key| text(field(&copy, key));
    let tool = json::object([("replaces", text("words")), ("module", of("module")), ("digest", of("digest"))]);
    let (request, mut id) = (json::object([("tool", tool)]).canonical(), 0);
    // SAFETY: a live handle, readable bytes and a writable number.
    unsafe {
        let code = m6h_overlay_preview(desk.host.host, request.as_ptr(), request.len(), &mut id);
        desk.host.ok(code, "preview");
        desk.host.ok(m6h_overlay_commit(desk.host.host, id), "commit");
    }
    let (run, _) = desk.run();
    let stale = "another text of words is in use since mine was checked; check and activate it again";
    assert_eq!((field(&run, "status"), field(&run, "detail")), ("failed", stale));
    desk.install(&mine);
    assert_eq!(desk.word(), times(2));
    assert_eq!(rows(&desk.stands(&mine), "take"), []);
}

// Must never: an import widens rights, or a stranger's module becomes the solver's.

#[test]
fn a_strangers_module_makes_the_whole_a_strangers() {
    let desk = Desk::new("library-stranger");
    assert_eq!(field(&desk.save_from(&cycles(2), "imported").unwrap(), "origin"), "imported");
    // The solver's own module over it, and one over that.
    for (name, of) in [("near", "cycles@1"), ("far", "near@1")] {
        assert_eq!(field(&desk.save(&passes(name, of)).unwrap(), "origin"), "imported", "{name}");
    }
    assert_eq!(field(&desk.version("far", 1), "origin"), "imported");
    for of in ["cycles@1", "near@1", "far@1"] {
        // The text is the solver's; what runs is not, and prepares no preview.
        desk.install(&caller(of));
        let (run, result) = desk.run();
        assert_eq!(field(&run, "status"), "completed", "{of}: {}", run.canonical());
        assert_eq!(field(&result, "author"), "imported", "{of}: {}", result.canonical());
        assert_ne!(result.get("state").and_then(Value::as_str), Some("preview"), "{of}: {}", result.canonical());
    }
    // The same functions of the solver's own prepare one.
    let own = desk.save(&cycles(2).replace("module cycles", "module rings")).unwrap();
    assert_eq!(field(&own, "origin"), "own");
    desk.install(&caller("rings@1"));
    assert_eq!(desk.word(), times(2));
}

#[test]
fn a_strangers_module_stays_one_when_it_is_changed_renamed_and_saved_again() {
    let desk = Desk::new("library-renamed");
    let had = desk.save_from(&cycles(2), "imported").unwrap();
    let given = desk.ask(&request("text", &[("module", "cycles@1"), ("digest", field(&had, "digest"))])).unwrap();
    // The window opens the text of the library in a script, and the solver types a new name into it.
    let (made, _) = desk.host.invoke_with("file.document.new", r#"{"kind":"script"}"#);
    let id = field(made.get("document").unwrap(), "document").to_owned();
    desk.host.came(&sha256_hex(b""), "typed", "");
    let (text, renamed) = (field(&given, "text"), cycles(2).replace("module cycles", "module rings"));
    desk.host.edit_script(&id, text);
    desk.host.came(&sha256_hex(text.as_bytes()), "opened", "");
    assert_eq!(field(&desk.host.answer(), "author"), "imported");
    desk.host.edit_script(&id, &renamed);
    desk.host.came(&sha256_hex(renamed.as_bytes()), "typed", "");
    assert_eq!(field(&desk.host.answer(), "author"), "imported");
    let folder = fresh("library-renamed-script");
    std::fs::create_dir_all(&folder).unwrap();
    let to = self::text(&format!("{}/rings.6cs", desk.host.grant(&folder)));
    desk.host
        .document_row("file.document.save_as", &json::object([("document", self::text(&id)), ("destination", to)]));
    let saved = desk.ask(&request("save", &[("text", &renamed)])).unwrap();
    assert_eq!((field(&saved, "module"), field(&saved, "origin")), ("rings", "imported"));
    assert_eq!(field(&desk.version("rings", 1), "origin"), "imported");
}

/// An own tool may read the state and prepare a preview in one command (OV-9), with its own text and the built-in modules only.
/// A module of the library is a text beside it, so that takes the right away.
#[test]
fn an_own_module_gives_a_script_no_right() {
    let desk = Desk::new("library-rights");
    let reads = "effects [snapshot] {\n    return length(read_snapshot<record { entries: List<record { event: Text, exit: Text, \
        kind: Text, letters: Nat, solved: Bool }>, next: Text }>(\"journal\", record { cursor = \"\", from = \"\", \
        limit = 8 }).entries);\n}\n";
    let both = |count: &str| {
        format!(
            "export command both() -> record {{ id: Text, n: Nat }} effects [preview, snapshot] {{\n    let n = {count};\n    \
             let r = propose(word[1, 3], target(\"operation.preview\"));\n    return record {{ id = receipt_id(r), n = n }};\n}}\n"
        )
    };
    let alone = source("mine", "", &format!("fn count() -> Nat {reads}\n{}", both("count()")));
    desk.save(&source("counts", "", &format!("export fn count() -> Nat {reads}"))).unwrap();
    let through = source("mine", "import c \"counts@1\";\n", &both("c.count()"));
    desk.check(&alone).unwrap_or_else(|why| panic!("{why}"));
    let why = desk.check(&through).unwrap_err();
    assert!(field(&parse(&why), "code").contains("not_granted"), "{why}");
    assert!(why.contains("uses module `counts`"), "{why}");
}

// What is not saved, and why. The archive stays as it was, to the byte.

#[test]
fn a_text_that_is_no_module_of_the_solvers_is_not_saved() {
    let desk = Desk::new("library-refused");
    desk.save(&cycles(1)).unwrap();
    desk.save(&passes("near", "cycles@1")).unwrap();
    let copy = desk.ask(&request("copy", &[("module", "words")])).unwrap();
    let files = desk.files();
    let begins = "this text was not saved as a module: ";
    // A text that no script of the session has had, one that nobody knows, and the text of a copy.
    let first = "save its script first, so that the program writes down where it came from";
    assert_eq!(desk.ask(&request("save", &[("text", &cycles(7))])).unwrap_err(), format!("{begins}{first}"));
    let unknown = desk.save_from(&cycles(8), "elsewhere").unwrap_err();
    assert_eq!(unknown, format!("{begins}it is not known where it came from"));
    let why = desk.ask(&request("save", &[("text", field(&copy, "text"))])).unwrap_err();
    assert_eq!(why, format!("{begins}it is a copy of words, which is kept as a copy and has no versions"));
    for (source, why) in [
        // The circle is found here, and names its way.
        (passes("cycles", "near@1"), "cycles was not saved: its imports go in a circle: cycles, near, cycles"),
        (passes("near", "cycles@2"), "near was not saved: there is no version 2 of your module cycles; the newest is \"cycles@1\""),
        (passes("near", "rings@1"), "near was not saved: you have saved no module rings"),
        (
            passes("near", "cycles"),
            "near was not saved: cycles is your own module, and its import names the version too: the newest is \"cycles@1\"",
        ),
        (
            cycles(1).replace("module cycles", "module words"),
            "words was not saved: the program has a module of this name itself; give yours another",
        ),
    ] {
        assert_eq!(desk.save(&source).unwrap_err(), why);
    }
    // A fault has its line, also one that the use of an own module makes.
    let why = desk.save(&cycles(1).replace("w.power(x, 1)", "w.power(x)")).unwrap_err();
    assert!(why.starts_with("cycles was not saved: line 6: "), "{why}");
    assert_eq!(desk.files(), files);
}

#[test]
fn a_module_with_the_name_of_a_copy_is_not_saved_and_a_copy_takes_no_name_of_a_module() {
    let desk = Desk::new("library-names");
    desk.save(&cycles(1).replace("module cycles", "module words_2")).unwrap();
    let copy = desk.ask(&request("copy", &[("module", "words")])).unwrap();
    assert_eq!(field(&copy, "module"), "words_3");
    let why = desk.save(&cycles(1).replace("module cycles", "module words_3")).unwrap_err();
    assert!(why.starts_with("words_3 was not saved: your copy of a module of the program has this name"), "{why}");
}

// Must never: a version that something still names is gone, or a removed one with its text.

#[test]
fn a_version_that_something_uses_stays() {
    let desk = Desk::new("library-remove");
    for source in [cycles(1), cycles(2), cycles(3), passes("finder", "cycles@1")] {
        desk.save(&source).unwrap();
    }
    let mine = caller("cycles@2");
    let id = desk.write("finder33", &mine, "typed");
    let files = desk.files();
    let why = "your module cycles@1 stays: finder@1 uses it";
    assert_eq!(desk.remove("cycles", 1).unwrap_err(), why);
    let why = desk.remove("cycles", 2).unwrap_err();
    assert_eq!(why, "your module cycles@2 stays: the script finder33.6cs, which is open, uses it");
    // So does a change of a script that is not saved yet.
    desk.host.edit_script(&id, &caller("cycles@3"));
    let why = desk.remove("cycles", 3).unwrap_err();
    assert_eq!(why, "your module cycles@3 stays: the script finder33.6cs, which is open, uses it");
    assert_eq!(desk.files(), files);

    // What nothing names goes, and the answer is the list after it; its number is not given again.
    let after = desk.remove("cycles", 2).unwrap();
    assert_eq!(versions(&rows(&after, "library")[0]), [(1, false), (2, true), (3, false)]);
    let why = desk.check(&mine).unwrap_err();
    assert!(why.contains(&format!("cycles@2 cannot be used: {REMOVED}")), "{why}");
    assert_eq!(desk.remove("cycles", 2).unwrap_err(), "your module cycles@2 was removed already");
    desk.remove("finder", 1).unwrap();
    desk.remove("cycles", 1).unwrap();
    desk.host.edit_script(&id, &caller("words"));
    desk.remove("cycles", 3).unwrap();
    assert_eq!(versions(&desk.row("cycles")), [(1, true), (2, true), (3, true)]);
    assert_eq!(number(&desk.save(&cycles(1)).unwrap(), "number"), 4);
}

/// The script of a solve that is closed names a version, which the program cannot see: the version can be removed, and it
/// comes back as it was, also at another start.
#[test]
fn a_removed_version_comes_back_and_a_script_that_names_it_runs_as_before() {
    let desk = Desk::new("library-restore");
    for source in [cycles(1), cycles(2)] {
        desk.save(&source).unwrap();
    }
    let mine = caller("cycles@2");
    let checked = desk.install(&mine);
    assert_eq!(desk.word(), times(2));
    let had = desk.version("cycles", 2);
    let digest = field(&had, "digest").to_owned();
    let row = |list: &Value| rows(&rows(list, "library")[0], "versions")[1].clone();

    let after = row(&desk.remove("cycles", 2).unwrap());
    let told =
        (after.get("removed"), after.get("digest"), after.get("saved"), after.get("origin"), after.get("reason"));
    let null = Some(&Value::Null);
    assert_eq!(told, (Some(&Value::Bool(true)), had.get("digest"), had.get("saved"), null, null));
    let why = desk.check(&mine).unwrap_err();
    assert!(why.contains(&format!("cycles@2 cannot be used: {REMOVED}")), "{why}");
    let why = desk.save(&passes("near", "cycles@2")).unwrap_err();
    assert_eq!(why, format!("near was not saved: cycles@2 cannot be used: {REMOVED}"));
    let of = [("module", "cycles@2"), ("digest", &*digest)];
    assert_eq!(desk.ask(&request("text", &of)).unwrap_err(), format!("cycles@2 cannot be used: {REMOVED}"));
    // Nothing offers it, neither the completion nor an edit; one that is newer than it is offered.
    let head = "edition \"6cs-1\";\nmodule other requires [];\nimport c \"";
    desk.show(head);
    let own = offered(&desk.editor.complete(head.chars().count()));
    assert_eq!(own.last(), Some(&("Your modules".to_owned(), vec!["cycles@1".to_owned()])));
    assert_eq!(rows(&desk.stands(&caller("cycles@1")), "take"), []);

    let user = desk.user.clone();
    drop(desk);
    let desk = Desk::over("library-restore-again", &user, false);
    let why = desk.check(&mine).unwrap_err();
    assert!(why.contains(&format!("cycles@2 cannot be used: {REMOVED}")), "{why}");
    assert_eq!(number(&desk.save(&cycles(3)).unwrap(), "number"), 3);
    let offers = rows(&desk.stands(&mine), "take");
    assert_eq!((offers.len(), number(&offers[0], "from"), number(&offers[0], "to")), (1, 2, 3));

    // What does not name it as the list does brings nothing back.
    let files = desk.files();
    let one = field(&desk.version("cycles", 1), "digest").to_owned();
    for (name, number, digest) in [("cycles", 2, &one), ("cycles", 9, &digest), ("rings", 2, &digest)] {
        let why = desk.restore(name, number, digest).unwrap_err();
        assert_eq!(why, format!("there is no {name}@{number} with this digest; look at the list again"));
    }
    assert_eq!(desk.restore("cycles", 1, &one).unwrap_err(), "your module cycles@1 is there already");
    for wrong in [Value::Int(-1), Value::Int(1 << 40), text("2"), Value::Null] {
        let of = [("do", text("restore")), ("name", text("cycles")), ("version", wrong), ("digest", text(&digest))];
        let request = json::object(of).canonical();
        // SAFETY: a live handle and readable bytes.
        let code = unsafe { m6h_overlay_copies(desk.host.host, request.as_ptr(), request.len()) };
        assert_eq!(code, M6H_E_INVALID_ARGUMENT, "{request}");
    }
    assert_eq!(desk.files(), files);

    assert_eq!(row(&desk.restore("cycles", 2, &digest).unwrap()), had);
    assert_eq!(desk.install(&mine).get("candidate"), checked.get("candidate"));
    assert_eq!(desk.word(), times(2));
}

#[test]
fn a_strangers_module_is_one_after_a_removal_and_back() {
    let desk = Desk::new("library-stranger-back");
    let had = desk.save_from(&cycles(2), "imported").unwrap();
    desk.remove("cycles", 1).unwrap();
    desk.restore("cycles", 1, field(&had, "digest")).unwrap();
    assert_eq!(field(&desk.version("cycles", 1), "origin"), "imported");
    assert_eq!(field(&desk.save(&passes("near", "cycles@1")).unwrap(), "origin"), "imported");
}

/// Somebody else's file in the empty folder of a new account: no start, list or save makes it the solver's own.
#[test]
fn a_file_that_somebody_put_into_an_empty_folder_is_not_the_solvers() {
    let desk = Desk::new("library-foreign");
    let digest = field(&desk.save(&cycles(2)).unwrap(), "digest").to_owned();
    let name = format!("{digest}.txt");
    let theirs = desk.files().into_iter().find(|(file, _)| *file == name).unwrap().1;
    drop(desk);
    let user = fresh("library-foreign-mine-user");
    let modules = Path::new(&user).join("modules");
    std::fs::create_dir_all(&modules).unwrap();
    std::fs::write(modules.join(&name), &theirs).unwrap();
    let desk = Desk::over("library-foreign-mine", &user, false);
    for _ in 0..2 {
        assert!(desk.check(&caller("cycles@1")).unwrap_err().contains("you have saved no module cycles"));
        let list = desk.list();
        assert_eq!(rows(&list, "library"), []);
        let [one] = &rows(&list, "copies")[..] else { panic!("{}", list.canonical()) };
        assert_eq!((field(one, "name"), field(one, "state")), (&*digest, "damaged"));
        assert!(field(one, "reason").contains("comes from another folder"), "{}", one.canonical());
        let told = rows(&list, "told");
        assert!(told[0].as_str().unwrap().contains("move the modules that are not yours out of modules"), "{told:?}");
        assert!(desk.save(&cycles(1)).unwrap_err().contains("they may come from another folder"));
        assert_eq!(desk.files(), [(name.clone(), theirs.clone())]);
    }
    std::fs::remove_file(modules.join(&name)).unwrap();
    assert_eq!(number(&desk.save(&cycles(1)).unwrap(), "number"), 1);
    std::fs::write(modules.join(&name), &theirs).unwrap();
    desk.list();
    desk.install(&caller("cycles@1"));
    assert_eq!(desk.word(), times(1));
}

/// No call of a frame waits for another window's lock or reads a file.
#[test]
fn a_save_and_a_removal_wait_beside_the_frame() {
    let desk = Desk::new("library-frames");
    desk.save(&cycles(1)).unwrap();
    let digest = field(&desk.version("cycles", 1), "digest").to_owned();
    let next = cycles(2);
    desk.write("next", &next, "typed");
    let lock = Path::new(&desk.user).join("overlay.lock");
    let lock = std::fs::File::options().create(true).truncate(false).write(true).open(lock).unwrap();
    lock.lock().unwrap();
    let asked = [request("save", &[("text", &next)]), request("remove", &[("name", &digest)])]
        .map(|request| number(&desk.call(&request), "number"));
    let had = desk.stands(&caller("cycles@1"));
    for _ in 0..50 {
        let taken = desk.call(&request("take", &[]));
        assert_eq!((taken.get("number"), taken.get("waits")), (Some(&Value::Null), Some(&Value::Bool(true))));
        assert_eq!(desk.stands(&caller("cycles@1")), had);
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    lock.unlock().unwrap();
    let mut answers = Vec::new();
    for _ in 0..20_000 {
        let taken = desk.call(&request("take", &[]));
        if taken.get("number") != Some(&Value::Null) {
            assert_eq!(taken.get("refused"), Some(&Value::Null), "{}", taken.canonical());
            answers.push(number(&taken, "number"));
        }
        if answers.len() == asked.len() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    assert_eq!(answers, asked);
    let left = rows(&desk.stands(&caller("cycles@1")), "stands");
    assert_eq!(left.iter().map(|row| field(row, "replaces")).collect::<Vec<_>>(), ["cycles@1", "cycles@2"]);
    assert_eq!(field(&left[0], "reason"), REMOVED);
}

// The editor: what fits in an import, and a fault in an imported module.

#[test]
fn an_import_is_completed_with_the_shipped_modules_and_the_newest_own_ones() {
    let desk = Desk::new("library-completes");
    for source in [cycles(1), cycles(2), passes("finder", "cycles@1")] {
        desk.save(&source).unwrap();
    }
    let shipped: Vec<_> =
        catalogue().iter().filter(|(_, row)| row.ruling.is_ok()).map(|(name, _)| name.clone()).collect();
    let fits = |source: &str| {
        desk.show(&source.replace('|', ""));
        // The place in scalars, as the editor counts.
        desk.editor.complete(source.split('|').next().unwrap().chars().count())
    };
    let head = "edition \"6cs-1\";\nmodule mine requires [];\n# \u{fc}ber\n";
    let all = fits(&format!("{head}import c \"|"));
    let own =
        |names: &[&str]| ("Your modules".to_owned(), names.iter().map(|&name| name.to_owned()).collect::<Vec<_>>());
    assert_eq!(offered(&all), [("Modules of the program".to_owned(), shipped), own(&["cycles@2", "finder@1"])]);
    let kinds: Vec<_> = rows(&all, "candidates").iter().map(|one| field(one, "kind").to_owned()).collect();
    assert!(kinds.contains(&"module".to_owned()) && kinds.contains(&"own_module".to_owned()), "{kinds:?}");

    // Of a name that is there, the whole name is replaced.
    let some = fits(&format!("{head}import c \"cy|cles@1\";\n"));
    assert_eq!((field(&some, "prefix"), offered(&some)), ("cy", vec![own(&["cycles@2"])]));
    let replace = some.get("replace").unwrap();
    let start = head.chars().count() as i64 + 10;
    assert_eq!((number(replace, "start"), number(replace, "end")), (start, start + 8));
    // A module is not offered to itself, and elsewhere the services answer as before.
    let itself = fits("edition \"6cs-1\";\nmodule cycles requires [];\nimport c \"|");
    assert_eq!(offered(&itself).last(), Some(&own(&["finder@1"])));
    let other = fits(&caller("cycles@1").replace("c.go", "c.|go"));
    assert_eq!(rows(&other, "candidates").iter().map(|one| field(one, "label")).collect::<Vec<_>>(), ["go"]);
    assert!(rows(&other, "candidates")[0].get("heading").is_none());
}

/// A module that the language refuses is not saved; one that came into the archive by another way is told with its name, its
/// version and its own line, in the diagnosis and in the check.
#[test]
fn a_fault_in_an_imported_module_has_its_name_its_version_and_its_line() {
    let desk = Desk::new("library-fault");
    let row = |name: &str, source: &str| {
        let kept = Kept::own(source.as_bytes(), Ingress::Local).unwrap();
        let (record, _) = &kept.line()[0];
        let line = [("record", text(&String::from_utf8(record.bytes()).unwrap())), ("text", text(source))];
        let digest = text(&sha256_hex(source.as_bytes()));
        let line = Value::Array(vec![json::object(line)]);
        json::object([("replaces", text(name)), ("digest", digest), ("line", line), ("reason", Value::Null)])
    };
    let bad = cycles(1).replace("return w.power(x, 1);", "\n    return w.power(x);");
    for (stands, of) in [
        (vec![row("cycles@4", &bad)], "cycles@4"),
        (vec![row("cycles@4", &bad), row("near@1", &passes("near", "cycles@4"))], "near@1"),
    ] {
        let mine = caller(of);
        desk.host.text(field(&desk.editor.set_text(&mine), "digest"));
        let told = json::object([("stands", Value::Array(stands))]).canonical();
        // SAFETY: a live handle and readable bytes.
        assert_eq!(unsafe { m6e_set_modules(desk.editor.0, told.as_ptr(), told.len()) }, M6E_OK);
        let answer = desk.editor.diagnose();
        assert_ne!(field(&answer, "verdict"), "checked");
        let first = &rows(&answer, "diagnostics")[0];
        let summary = field(first, "summary");
        assert!(summary.starts_with("cycles@4, line 7: "), "{summary}");
        assert_eq!(first.get("at"), Some(&Value::Null), "it is no place of the text that is shown");
        let (code, why) = desk.editor.check();
        assert!(code != M6E_OK && why.contains("cycles@4, line 7: "), "{why}");
    }
}
