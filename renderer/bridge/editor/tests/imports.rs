//! A script that imports a module of the program (K2's package C3b), headless and through the C interfaces: the text that its
//! check names is the text that runs, as shipped, with the solver's own copy in its place and after the way back. The copy is
//! made, saved, confirmed and taken back as the window does it. Every frame is a fake core's and every key synthetic, so
//! none of this is Windows, input or GPU evidence.

mod driver;

use c600_digest::sha256_hex;
use c600_kernel::json::{self, Value};
use c600_kernel::Kernel;
use c600_module::fork::catalogue;
use c600_shell_editor::*;
use c600_shell_host::overlay::{m6h_overlay_commit, m6h_overlay_copies, m6h_overlay_lay, m6h_overlay_preview};
use c600_shell_host::turns::Puzzle;
use c600_shell_host::*;
use c600_tools::supports::full_relation;
use driver::*;

const PRODUCT: &str = r#"{"format": "magic600-overlay-product", "version": 1, "layouts": [], "keymap": [], "commands": {},
    "theme": {"families": {"instrument": {"contrast": [0, 1]}}, "densities": ["default"], "scenes": ["solving"], "roles": [],
    "scale": [0.5, 4]}}"#;
/// What `power(word[1, 3], 2)` is as shipped, and in the copy of these tests.
const TWICE: [i64; 4] = [1, 3, 1, 3];
const ONCE: [i64; 2] = [1, 3];
const NAMED: &str = "tool.mine.named";
const PINNED: &str = "tool.mine.pinned";

fn text(text: &str) -> Value {
    Value::String(text.to_owned())
}

fn shipped(module: &str) -> String {
    c600_digest::hex(&catalogue()[module].digest)
}

/// The solver's module `mine` with `imports` and `body`.
fn script(imports: &str, body: &str) -> String {
    format!("edition \"6cs-1\";\nmodule mine requires [];\n{imports}\n{body}")
}

/// An own function without arguments that calls an imported one with two, by the name and by the digest of its module.
fn caller() -> String {
    script(
        &format!("import w \"words\";\nimport fixed \"{}\";\n", shipped("words")),
        "fn twice(x: Word) -> Word effects [] {\n    return w.power(x, 2);\n}\n\n\
         export command named() -> Word effects [] {\n    return twice(word[1, 3]);\n}\n\n\
         export command pinned() -> Word effects [] {\n    return fixed.power(word[1, 3], 2);\n}\n",
    )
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
        let host = Host::open(name);
        let user = fresh(&format!("{name}-user"));
        host.account(&user);
        // SAFETY: a live handle and readable bytes.
        host.ok(unsafe { m6h_overlay_lay(host.host, PRODUCT.as_ptr(), PRODUCT.len()) }, "lay the overlay");
        Desk { host, editor: Editor::new(), name: name.to_owned(), user }
    }

    fn call(&self, request: &Value) -> Value {
        let request = request.canonical();
        // SAFETY: a live handle and readable bytes.
        self.host.ok(unsafe { m6h_overlay_copies(self.host.host, request.as_ptr(), request.len()) }, &request);
        self.host.answer()
    }

    /// The answer to `request`, which the host works out beside the frame.
    fn ask(&self, request: &Value) -> Value {
        let number = self.call(request).get("number").cloned();
        for _ in 0..20_000 {
            let taken = self.call(&json::object([("do", text("take"))]));
            if taken.get("number") == number.as_ref() {
                assert_eq!(taken.get("refused"), Some(&Value::Null), "{}", request.canonical());
                return taken.get("answer").unwrap().clone();
            }
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        panic!("no answer to {}", request.canonical());
    }

    /// The overlay's one confirmed change for `request`.
    fn confirm(&self, request: &Value) {
        let (request, mut id) = (request.canonical(), 0);
        // SAFETY: a live handle, readable bytes and a writable number.
        unsafe {
            let code = m6h_overlay_preview(self.host.host, request.as_ptr(), request.len(), &mut id);
            self.host.ok(code, "preview");
            self.host.ok(m6h_overlay_commit(self.host.host, id), "commit");
        }
    }

    /// A copy of `module` whose text has `to` where `from` stood: written into a script of the session, saved and kept.
    fn copy(&self, module: &str, from: &str, to: &str) -> Value {
        let copy = self.ask(&json::object([("do", text("copy")), ("module", text(module))]));
        let had = field(&copy, "text");
        let next = had.replace(from, to);
        assert_ne!(next, had);
        let (made, _) = self.host.invoke_with("file.document.new", r#"{"kind":"script"}"#);
        let id = field(made.get("document").expect("a document"), "document").to_owned();
        self.host.edit_script(&id, had);
        self.host.came(&sha256_hex(had.as_bytes()), "opened", "");
        self.host.edit_script(&id, &next);
        self.host.came(&sha256_hex(next.as_bytes()), "typed", "");
        let folder = fresh(&format!("{}-{}", self.name, field(&copy, "module")));
        std::fs::create_dir_all(&folder).unwrap();
        let to = text(&format!("{}/copy.6cs", self.host.grant(&folder)));
        self.host.document_row("file.document.save_as", &json::object([("document", text(&id)), ("destination", to)]));
        let of = |key: &str| copy.get(key).unwrap().clone();
        let keep = [("do", text("keep")), ("module", of("module")), ("digest", of("digest")), ("text", text(&next))];
        let kept = self.ask(&json::object(keep));
        // The solver goes back to a script of their own.
        self.host.came(&sha256_hex(b""), "typed", "");
        kept
    }

    /// The copy whose `power` gives its word once, whatever the number.
    fn once(&self) -> Value {
        self.copy("words", "_ => concat(w, power(w, exact_add(n, -1)));", "_ => w;")
    }

    fn put(&self, place: &str, copy: &Value) {
        let of = |key: &str| copy.get(key).unwrap().clone();
        let tool = json::object([("replaces", text(place)), ("module", of("module")), ("digest", of("digest"))]);
        self.confirm(&json::object([("tool", tool)]));
    }

    fn back(&self, place: &str) {
        self.confirm(&json::object([("shipped", text(place))]));
    }

    /// The host's answer of what stands in for the shipped modules, for the editor's library.
    fn stands(&self) -> String {
        self.call(&json::object([("do", text("stands"))])).canonical()
    }

    fn hand(&self, stands: &str) -> i32 {
        // SAFETY: a live handle and readable bytes.
        unsafe { m6e_set_modules(self.editor.0, stands.as_ptr(), stands.len()) }
    }

    /// The solver's Check of `source`: the text and what stands in for the modules go to the library, as the panel does it.
    fn check(&self, source: &str) -> Result<Value, String> {
        self.host.text(field(&self.editor.set_text(source), "digest"));
        assert_eq!(self.hand(&self.stands()), M6E_OK, "{}", self.editor.error());
        match self.editor.check() {
            (M6E_OK, answer) => Ok(parse(&answer)),
            (_, why) => Err(why),
        }
    }

    /// The solver's Activate of the checked candidate, in the library: the program that it gives to the host.
    fn activate(&self, checked: &Value) -> Value {
        let expected = checked.get("active").and_then(Value::as_str).map(unhex);
        let (candidate, reference) = (unhex(field(checked, "candidate")), unhex(field(checked, "reference")));
        let code = self.editor.activate(field(checked, "module"), expected, candidate, reference);
        self.editor.ok(code, "activate").get("program").expect("the active program").clone()
    }

    fn give(&self, program: &Value) -> Result<(), String> {
        if self.host.set_program(program) != M6H_OK {
            return Err(self.host.error());
        }
        for entry in program.get("entries").and_then(Value::as_array).expect("the entries") {
            let entry = entry.as_str().unwrap();
            let _ = self.host.register(field(program, "module"), entry, entry, "");
        }
        Ok(())
    }

    /// Checks and activates `source`: the check's answer.
    fn install(&self, source: &str) -> Value {
        let checked = self.check(source).unwrap_or_else(|why| panic!("{why}"));
        self.give(&self.activate(&checked)).unwrap_or_else(|why| panic!("{why}"));
        checked
    }

    fn run(&self, row: &str) -> (Value, Value) {
        let (receipt, _) = self.host.invoke(row);
        assert_eq!(status(&receipt), "running", "{}", receipt.canonical());
        self.host.ran()
    }

    /// The word that a run of `row` gives, which is the open preview then.
    fn word(&self, row: &str) -> Vec<i64> {
        let (run, result) = self.run(row);
        assert_eq!(field(&run, "status"), "completed", "{}", run.canonical());
        assert_eq!(field(&result, "state"), "preview", "{}", result.canonical());
        result.get("word").and_then(Value::as_array).expect("a word").iter().map(|x| x.as_i64().unwrap()).collect()
    }

    /// Why a run of `row` does not begin.
    fn refused(&self, row: &str) -> String {
        let (run, _) = self.run(row);
        assert_eq!(field(&run, "status"), "failed", "{}", run.canonical());
        field(&run, "detail").to_owned()
    }

    /// The first diagnostic of `source`: its line, column and sentence.
    fn told(&self, source: &str) -> (i64, i64, String) {
        self.editor.set_text(source);
        let answer = self.editor.diagnose();
        assert_ne!(field(&answer, "verdict"), "checked", "{}", answer.canonical());
        let first = &answer.get("diagnostics").and_then(Value::as_array).expect("diagnostics")[0];
        let at = |key: &str| first.get("at").and_then(|at| at.get(key)).and_then(Value::as_i64).expect("a place");
        (at("line"), at("column"), field(first, "summary").to_owned())
    }
}

/// Each import of a check's answer: its alias, its module, the copy that it uses and whether it is pinned.
fn imports(checked: &Value) -> Vec<(String, String, Option<(String, String)>, bool)> {
    let rows = checked.get("imports").and_then(Value::as_array).unwrap_or_else(|| panic!("{}", checked.canonical()));
    let word = |row: &Value, key: &str| row.get(key).and_then(Value::as_str).map(str::to_owned);
    let row = |row: &Value| {
        let copy = word(row, "copy").zip(word(row, "digest"));
        (word(row, "alias").unwrap(), word(row, "module").unwrap(), copy, row.get("pinned") == Some(&Value::Bool(true)))
    };
    rows.iter().map(row).collect()
}

fn uses(w: Option<&Value>) -> Vec<(String, String, Option<(String, String)>, bool)> {
    let copy = w.map(|copy| (field(copy, "module").to_owned(), field(copy, "digest").to_owned()));
    vec![("w".into(), "words".into(), copy, false), ("fixed".into(), "words".into(), None, true)]
}

/// Checked, activated and run with the shipped module, with a copy that behaves otherwise and after the way back.
#[test]
fn a_run_uses_the_text_that_its_check_named() {
    let (desk, source) = (Desk::new("imports-run"), caller());
    let first = desk.install(&source);
    assert_eq!(imports(&first), uses(None));
    assert_eq!((desk.word(NAMED), desk.word(PINNED)), (TWICE.into(), TWICE.into()));

    let copy = desk.once();
    desk.put("words", &copy);
    let second = desk.install(&source);
    assert_eq!(imports(&second), uses(Some(&copy)));
    assert_ne!(field(&first, "candidate"), field(&second, "candidate"));
    // The text is the solver's: the check names it by its own digest, whatever the import uses.
    assert_eq!(
        [&first, &second].map(|one| field(one, "source").to_owned()),
        [(); 2].map(|()| sha256_hex(source.as_bytes()))
    );
    assert_eq!((desk.word(NAMED), desk.word(PINNED)), (ONCE.into(), TWICE.into()));

    desk.back("words");
    let third = desk.install(&source);
    assert_eq!(imports(&third), uses(None));
    assert_eq!(
        ["candidate", "reference"].map(|key| field(&first, key)),
        ["candidate", "reference"].map(|key| field(&third, key))
    );
    assert_eq!((desk.word(NAMED), desk.word(PINNED)), (TWICE.into(), TWICE.into()));
}

/// `word_keys` in a script of the solver's own: it says which of the words that the script gives it are one word but for
/// the order of turns that share no sticker, as the model has it. It answers a question about words that are there: such
/// a run leaves an answer, no key, no word and no preview, and the solve stays as it was.
#[test]
fn a_script_takes_the_keys_of_its_own_words() {
    let desk = Desk::new("imports-word-keys");
    let kernel = Kernel::load(&checkout().join("assets")).expect("the model");
    let relation = full_relation(&kernel).expect("the relation of the model");
    let other = |independent| (3..=1_200).find(|&g| relation.independent(1, g) == independent).expect("a generator");
    let (apart, near) = (other(true), other(false));
    let tell =
        |name: &str, says: String| format!("\nexport command {name}() -> Bool effects [] {{\n    return {says};\n}}\n");
    let bodies = [
        tell("apart", format!("k.same_word(word[1, {apart}], word[{apart}, 1])")),
        tell("near", format!("k.same_word(word[1, {near}], word[{near}, 1])")),
        tell("own", format!("exact_eq(trace_key(word[{apart}, 1]), k.key(word[1, {apart}]))")),
        format!("\nexport command key() -> TraceEqualityKey effects [] {{\n    return k.key(word[{apart}, 1]);\n}}\n"),
    ];
    desk.install(&script("import k \"word_keys\";\n", &bodies.concat()));
    let before = (desk.host.digest(), desk.host.journal());
    for (row, says) in [("tool.mine.apart", "true\n"), ("tool.mine.near", "false\n"), ("tool.mine.own", "true\n")] {
        let (run, result) = desk.run(row);
        assert_eq!(field(&run, "status"), "completed", "{row}: {}", run.canonical());
        assert_eq!((field(&result, "state"), result.get("word")), ("value", Some(&Value::Null)), "{row}");
        assert_eq!(field(&result, "output"), says, "{row}");
    }
    // A key serves for a comparison in the run: it is no result.
    let run = desk.run("tool.mine.key").0;
    assert_eq!((field(&run, "status"), field(&run, "code")), ("failed", "PS1:input.noncanonical_value"));
    assert_eq!(desk.host.preview().get("preview"), Some(&Value::Null), "a key is no word to commit");
    assert_eq!((desk.host.digest(), desk.host.journal()), before);
}

// Must never 1: a run uses another text than the check showed.

#[test]
fn a_program_that_was_checked_with_another_text_is_not_taken() {
    let (desk, source) = (Desk::new("imports-late"), caller());
    let copy = desk.once();
    // Checked as shipped; the copy comes into use before the activation, and goes again before the next one.
    let shipped = desk.check(&source).unwrap();
    desk.put("words", &copy);
    let late = desk.activate(&shipped);
    let why = desk.give(&late).unwrap_err();
    assert!(why.contains("another text of words is in use now than at this script's check"), "{why}");
    let own = desk.activate(&desk.check(&source).unwrap());
    desk.back("words");
    let why = desk.give(&own).unwrap_err();
    assert!(why.contains("another text of words is in use now than at this script's check"), "{why}");

    // A library that was not told of the copy.
    desk.put("words", &copy);
    desk.host.text(field(&desk.editor.set_text(&source), "digest"));
    assert_eq!(desk.hand(""), M6E_OK);
    let blind = desk.activate(&parse(&desk.editor.check().1));
    assert!(desk.give(&blind).is_err());
    assert!(!desk.host.palette().canonical().contains(NAMED), "nothing of it is installed");
}

#[test]
fn the_library_takes_only_a_copy_with_its_whole_record() {
    let (desk, source) = (Desk::new("imports-record"), caller());
    desk.put("words", &desk.once());
    let stands = desk.stands();
    assert!(desk.check(&source).is_ok());
    // Another text under the record, a line without its end, and something else.
    let forged = stands.replace("_ => w;", "_ => word[2];");
    assert_ne!(forged, stands);
    for wrong in [&*forged, "{}", "[]", "stands", r#"{"stands":[{"replaces":"words","digest":"","line":[]}]}"#] {
        assert_eq!(desk.hand(wrong), M6E_E_INVALID_ARGUMENT, "{wrong}");
    }
    let kept = desk.editor.check();
    assert_eq!(kept.0, M6E_OK, "a refused answer changes nothing: {}", kept.1);
    assert!(parse(&kept.1).get("imports").unwrap().canonical().contains("words_2"));
}

// Must never 2: a replacement or a way back changes what an activated macro, a recording or a replay does.

#[test]
fn a_change_of_the_copy_stops_an_active_script_and_never_changes_it() {
    let (desk, source) = (Desk::new("imports-stale"), caller());
    let copy = desk.once();
    desk.install(&source);
    assert_eq!(desk.word(NAMED), TWICE);
    desk.put("words", &copy);
    let stale = "another text of words is in use since mine was checked; check and activate it again";
    // The whole program waits for its check, also an entry that does not use the import.
    assert_eq!((desk.refused(NAMED), desk.refused(PINNED)), (stale.to_owned(), stale.to_owned()));
    desk.install(&source);
    assert_eq!(desk.word(NAMED), ONCE);
    desk.back("words");
    assert_eq!(desk.refused(NAMED), stale);
    // The same text in use again is the one that was checked.
    desk.put("words", &copy);
    assert_eq!(desk.word(NAMED), ONCE);
}

#[test]
fn a_change_of_the_copy_during_a_run_voids_the_run() {
    let desk = Desk::new("imports-during");
    let spin = "fn spin(n: Nat, top: Nat) -> Nat effects [] {\n    return match exact_less(n, top) {\n        \
        true => exact_add(spin(exact_add(n, 1), top), spin(exact_add(n, 1), top));\n        _ => 0;\n    };\n}\n\n\
        export command slow() -> Word effects [] {\n    let n = spin(0, 14);\n    return match exact_eq(n, 0) {\n        \
        true => w.power(word[1, 3], 2);\n        _ => word[];\n    };\n}\n";
    let source = script("import w \"words\";\n", spin);
    let copy = desk.once();
    desk.install(&source);
    let (receipt, _) = desk.host.invoke("tool.mine.slow");
    assert_eq!(status(&receipt), "running", "{}", receipt.canonical());
    desk.host.present();
    assert_eq!(field(&desk.host.programs().0, "status"), "running");
    desk.put("words", &copy);
    let (run, result) = desk.host.ran();
    assert_eq!((field(&run, "status"), &result), ("void", &Value::Null), "{}", run.canonical());
    assert!(field(&run, "detail").contains("another text of words is in use"), "{}", run.canonical());
}

#[test]
fn a_recorded_step_keeps_its_own_word() {
    let (desk, source) = (Desk::new("imports-replay"), caller());
    let copy = desk.once();
    desk.put("words", &copy);
    desk.install(&source);
    let before = desk.host.digest();
    assert_eq!(desk.word(NAMED), ONCE);
    let block = desk.host.programs().1.get("block").expect("the word's block").clone();
    desk.host.commit();
    let (after, recorded) = (desk.host.digest(), desk.host.journaled(&block).len());
    assert_ne!(before, after);
    // With the shipped module back, the step goes back and forth, and the solve opens with the word that was committed.
    desk.back("words");
    desk.host.press(UNDO_KEY);
    assert_eq!(desk.host.digest(), before);
    desk.host.press("Ctrl+KeyY");
    assert_eq!(desk.host.digest(), after);
    desk.host.reopen();
    assert_eq!((desk.host.digest(), desk.host.journaled(&block).len()), (after, recorded));
    let control = desk.host.close();
    assert_eq!(control.get("replayed"), control.get("live"), "{}", control.canonical());
}

// Must never 3: an import widens rights.

#[test]
fn an_import_gives_a_script_no_right() {
    let desk = Desk::new("imports-rights");
    // What an own tool may do itself on this puzzle, and no more, it may do through a module: a preview from what it read of
    // the state. An imported text may not, by itself or through a module.
    let offer = "let r = propose(word[1, 3], target(\"operation.preview\"));\n    return record { id = receipt_id(r), n = n };\n}\n";
    let direct = format!(
        "export command both(slots: List<Nat>) -> record {{ id: Text, n: Nat }} effects [preview, snapshot] {{\n    \
         let n = length(read_snapshot<record {{ entries: List<record {{ event: Text, exit: Text, kind: Text, letters: Nat, \
         solved: Bool }}>, next: Text }}>(\"journal\", record {{ cursor = \"\", from = \"\", limit = 8 }}).entries);\n    {offer}"
    );
    let through = format!(
        "export command both(slots: List<Nat>) -> record {{ id: Text, n: Nat }} effects [preview, snapshot] {{\n    \
         let n = length(p.position_lock(slots).labels);\n    {offer}"
    );
    for source in [script("", &direct), script("import p \"protection\";\n", &through)] {
        desk.check(&source).unwrap_or_else(|why| panic!("{why}"));
        desk.host.came(&sha256_hex(source.as_bytes()), "imported", "");
        assert_eq!((desk.editor.set_author("imported"), desk.hand(&desk.stands())), (M6E_OK, M6E_OK));
        let (code, why) = desk.editor.check();
        assert_ne!(code, M6E_OK, "{why}");
        assert!(field(&parse(&why), "code").contains("not_granted"), "{why}");
        desk.host.came(&sha256_hex(b""), "typed", "");
        assert_eq!(desk.editor.set_author("own"), M6E_OK, "{}", desk.editor.error());
    }

    // Nor may a script that the solver wrote do it through a copy of a module: the copy is neither theirs nor the program's.
    // It may still use the copy to read alone, and then what it returns is no preview.
    let source = script("import p \"protection\";\n", &through);
    let looks = script(
        "import p \"protection\";\n",
        "export command look() -> Word effects [snapshot] {\n    let n = length(p.position_lock(list<Nat>(1)).labels);\n    \
         return match exact_less(n, 100) {\n        true => word[1, 3];\n        _ => word[3, 1];\n    };\n}\n",
    );
    desk.install(&looks);
    assert_eq!(desk.word("tool.mine.look"), ONCE);
    let read = "labels = read_snapshot<List<Nat>>(\"labels\", slots)";
    let other = "labels = match index(read_snapshot<List<Nat>>(\"labels\", slots), 0) { 1 => list<Nat>(1); _ => list<Nat>(2); }";
    let copy = desk.copy("protection", read, other);
    desk.put("protection", &copy);
    let why = desk.check(&source).unwrap_err();
    assert!(field(&parse(&why), "code").contains("not_granted"), "{why}");
    assert!(why.contains(&format!("uses module `{}`", field(&copy, "module"))), "{why}");
    desk.install(&looks);
    let (run, result) = desk.run("tool.mine.look");
    let told = format!("{} {}", run.canonical(), result.canonical());
    assert_ne!(field(&result, "state"), "preview", "{told}");
    assert!(told.contains(&format!("the tool uses module `{}`", field(&copy, "module"))), "{told}");
    desk.back("protection");
    desk.check(&source).unwrap_or_else(|why| panic!("{why}"));

    // A preview is all that a script with an import prepares, and only the solver's key commits it.
    let head = desk.host.digest();
    desk.install(&caller());
    assert_eq!(desk.word(NAMED), TWICE);
    desk.host.present();
    assert_eq!((desk.host.digest(), field(&desk.host.programs().1, "state")), (head.clone(), "preview"));
    desk.host.commit();
    assert_ne!(desk.host.digest(), head);
}

#[test]
fn an_import_makes_no_foreign_text_the_solvers() {
    let (desk, source) = (Desk::new("imports-class"), caller());
    let digest = sha256_hex(source.as_bytes());
    let mut codes = Vec::new();
    for (route, author) in [("imported", "imported"), ("elsewhere", "unknown")] {
        desk.host.came(&digest, route, "");
        assert_eq!(field(&desk.host.answer(), "author"), author);
        desk.editor.set_text(&source);
        assert_eq!((desk.editor.set_author(author), desk.hand("")), (M6E_OK, M6E_OK));
        let (code, answer) = desk.editor.check();
        // The library checks no text of an unknown author, and an imported one gets no preview.
        if code == M6E_OK {
            desk.give(&desk.activate(&parse(&answer))).unwrap();
            let (run, result) = desk.run(NAMED);
            assert_ne!(result.get("state").and_then(Value::as_str), Some("preview"), "{}", run.canonical());
        } else {
            codes.push(field(&parse(&answer), "code").to_owned());
        }
        desk.host.came(&sha256_hex(b""), "typed", "");
    }
    assert_eq!(codes.len(), 1, "{codes:?}");
    // A copy imports nothing, as the module that it was made from.
    desk.editor.set_text(&source);
    assert_eq!(desk.editor.set_fork("forked_built_in", "[\"words\"]"), M6E_OK);
    let (_, why) = desk.editor.check();
    assert!(why.contains("a copy of a module of the program imports nothing"), "{why}");
}

// Must never 4: a literal, pinned import is replaced. The first test runs one beside each named one.

#[test]
fn a_pinned_import_is_the_same_program_whatever_is_in_use() {
    let desk = Desk::new("imports-pinned");
    let source = script(
        &format!("import w \"{}\";\n", shipped("words")),
        "export command pinned() -> Word effects [] {\n    return w.power(word[1, 3], 2);\n}\n",
    );
    let first = desk.install(&source);
    desk.put("words", &desk.once());
    // It does not wait for a check either.
    assert_eq!(desk.word(PINNED), TWICE);
    let second = desk.check(&source).unwrap();
    for key in ["candidate", "reference", "imports"] {
        assert_eq!(first.get(key), second.get(key), "{key}");
    }
}

/// The digests of what the library answered for [`TRY`] without an import (updated in K2 when `puzzle`, `identity`,
/// and `profile` were added to check/activate answers, and whenever the source of `c600-check/src/lib.rs` changes,
/// since its digest is the checker's pin in the check's reference): its diagnosis, its check and its program.
const DIAGNOSED: &str = "a01f6135b323ec6e70f7fdec5293488c9d14f92ec1a39bda63bed4b8c19f354c";
const CHECKED: &str = "c95611d9e6208dd24a311363b9e3c62ce5621ecdc120238adb639163117485d2";
const GIVEN: &str = "a64b88f1555419762e3850458b92144c660ac74d85fbe2c3f73c804810896395";

// Must never 5: a script of today without an import gets another digest, another answer or needs a new activation.

const TRY: &str = "edition \"6cs-1\";\nmodule mine requires [];\n\n\
    export command tryword() -> record { base: Text, id: Text } effects [preview] {\n    \
    let r = propose(word[1, 3], target(\"operation.preview\"));\n    \
    return record { base = receipt_base(r), id = receipt_id(r) };\n}\n";

#[test]
fn a_script_without_an_import_is_checked_as_it_always_was() {
    let desk = Desk::new("imports-none");
    let told = |desk: &Desk| {
        desk.editor.set_text(TRY);
        [desk.editor.diagnose().canonical(), desk.editor.check().1].map(|answer| sha256_hex(answer.as_bytes()))
    };
    let blank = Desk::new("imports-none-blank");
    assert_eq!(
        told(&blank),
        [DIAGNOSED, CHECKED],
        "{}\n{}",
        blank.editor.diagnose().canonical(),
        blank.editor.check().1
    );
    assert_eq!(sha256_hex(blank.editor.program(TRY).1.canonical().as_bytes()), GIVEN);
    desk.install(TRY);
    desk.put("words", &desk.once());
    let (run, result) = desk.run("tool.mine.tryword");
    assert_eq!((field(&run, "status"), field(&result, "state")), ("completed", "preview"), "{}", run.canonical());
    assert_eq!(desk.hand(&desk.stands()), M6E_OK);
    desk.editor.set_text(TRY);
    let checked = parse(&desk.editor.check().1);
    let first = parse(&blank.editor.check().1);
    for key in ["candidate", "reference", "source", "entries"] {
        assert_eq!(checked.get(key), first.get(key), "{key}");
    }
}

// What is wrong with an import is said at its place, and nothing runs.

#[test]
fn a_wrong_import_is_said_at_its_place() {
    let desk = Desk::new("imports-wrong");
    let body = "export command named() -> Word effects [] {\n    return w.power(word[1, 3], 2);\n}\n";
    let line = |imports: &str| script(imports, body);
    let all = "it can import completion, guarded_setups, macros, orbits, protection, quadratic, recipes, seeds, trees, word_keys, words";
    for (name, why) in [
        ("word_s", format!("a script cannot import word_s; {all}")),
        ("linalg", format!("a script cannot import linalg; {all}")),
        ("mine", format!("a script cannot import mine; {all}")),
        (&*"0".repeat(64), "the program has no module with this digest".to_owned()),
    ] {
        let source = line(&format!("import w \"{name}\";\n"));
        assert_eq!(desk.told(&source), (3, 10, why.clone()));
        let refused = desk.check(&source).unwrap_err();
        assert!(refused.contains(&why), "{refused}");
    }
    // An export that the module has not, at the place that names it, also in a line after a name that is longer in the
    // language's text.
    let (at, column, why) = desk.told(&line("import w \"words\";\n").replace("w.power(", "w.powers("));
    assert_eq!((at, column), (6, 14), "{why}");
    assert!(why.contains("powers"), "{why}");

    // A copy that was confirmed and is damaged since: the text that was confirmed is used until a list finds the damage, and
    // the shipped module is not taken in silence then.
    let copy = desk.once();
    desk.put("words", &copy);
    desk.install(&caller());
    let file = std::path::Path::new(&desk.user).join("modules").join(format!("{}.txt", field(&copy, "digest")));
    let bytes = std::fs::read(&file).unwrap();
    std::fs::write(&file, b"torn").unwrap();
    let list = json::object([("do", text("list"))]);
    assert!(desk.check(&caller()).is_ok());
    desk.ask(&list);
    let refused = desk.check(&caller()).unwrap_err();
    assert!(refused.contains("your own copy in the place of words cannot be used"), "{refused}");
    assert_eq!(desk.told(&caller()).0, 3);
    assert!(desk.refused(NAMED).contains("check and activate it again"));
    std::fs::write(&file, bytes).unwrap();
    desk.ask(&list);
    assert!(desk.check(&caller()).is_ok());
}

/// The services read the text with the module in use, and every place is one of the solver's text.
#[test]
fn the_services_know_the_module_and_the_places_of_the_solvers_text() {
    let desk = Desk::new("imports-places");
    let source = caller();
    desk.check(&source).unwrap();
    let answer = desk.editor.diagnose();
    assert_eq!((field(&answer, "verdict"), field(&answer, "digest")), ("checked", &*sha256_hex(source.as_bytes())));
    for command in answer.get("commands").and_then(Value::as_array).unwrap() {
        let at = |key: &str| command.get("at").and_then(|at| at.get(key)).and_then(Value::as_i64).unwrap() as usize;
        let begins = format!("export command {}()", field(command, "name"));
        assert!(source[at("start")..at("end")].starts_with(&begins), "{}", command.canonical());
    }
    let open = source.replace("w.power(x, 2)", "w.po");
    desk.editor.set_text(&open);
    let caret = open.find("w.po").unwrap() + 4;
    let words = desk.editor.complete(caret);
    assert!(words.canonical().contains("\"power\""), "{}", words.canonical());
    let at = |key: &str| words.get("replace").and_then(|at| at.get(key)).and_then(Value::as_i64).unwrap() as usize;
    assert_eq!((at("start"), at("end")), (caret - 2, caret));
}

/// Another session and the same one opened again know nothing of the program, and check it with what is in use then.
#[test]
fn another_session_checks_the_script_anew() {
    let (desk, source) = (Desk::new("imports-session"), caller());
    desk.put("words", &desk.once());
    let program = desk.activate(&desk.check(&source).unwrap());
    desk.give(&program).unwrap();
    desk.host.switch("imports-session-next", Puzzle::JumbleOff);
    desk.back("words");
    desk.host.text(&sha256_hex(source.as_bytes()));
    assert!(desk.give(&program).is_err());
    desk.install(&source);
    assert_eq!(desk.word(NAMED), TWICE);
}
