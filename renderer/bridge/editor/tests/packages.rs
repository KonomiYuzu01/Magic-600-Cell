//! Packages and opened scripts of other authors (P7-H2, second part; ADR-D01.32), headless and through the C interfaces: what
//! the sheet shows of one, what the solver's consent lets run, and what a consent that ended stops. Every frame is a fake
//! core's and every key synthetic, so none of this is Windows, input or GPU evidence.
//!
//! What must never happen, each with its tests below:
//!
//! 1. an entry of a package runs without a consent for exactly its bytes: before one, after a restart, in safe mode, through an
//!    import, by a key, or with a consent whose file is cut or damaged;
//! 2. a package becomes the solver's own;
//! 3. a refusal has changed something, or reading a package has;
//! 4. a run goes on after its consent was taken back;
//! 5. a script of another author that is only opened runs, or goes on by a consent for other bytes, for fewer words than it
//!    asks for, or for a file that changed since;
//! 6. more is written down than the solver was shown;
//! 7. a consent promises what a solve then withholds, or a drawing shows something of the state that its program read;
//! 8. a practice copy has another library or other consents than its solve had, or what is saved, agreed to or taken back in the
//!    one is in force or on the disk in the other.

mod driver;

use std::path::{Path, PathBuf};
use std::time::Duration;

use c600_digest::sha256_hex;
use c600_kernel::json::{self, Value};
use c600_shell_editor::M6E_OK;
use c600_shell_host::overlay::{m6h_overlay_commit, m6h_overlay_copies, m6h_overlay_open, m6h_overlay_preview};
use c600_shell_host::own_views::m6h_own_view_read;
use c600_shell_host::programs::m6h_run_share;
use c600_shell_host::*;
use driver::desk::*;
use driver::*;

const NOT_AGREED: &str = "another author wrote it, and you have not agreed to it";
const TAKEN_BACK: &str = "another author wrote it, and you took your consent back";
const CHANGED: &str = "another author wrote it, and your consent ended when its file had another text";
const ROW: &str = "tool.rings.turn";
const FILE: &str = "rings.6cs";
/// A drawing stage as the program's examples have one.
const STAGE: &str = include_str!("../src/examples/stages/02_cap_shells.6cs");

/// A module of another author with one command, whose word is its cycle `times` times.
fn rings(times: u32) -> String {
    let body = format!("export command turn() -> Word effects [] {{\n    return w.power(word[1, 3], {times});\n}}\n");
    source("rings", "import w \"words\";\n", &body)
}

/// One whose command goes on until something ends it.
fn endless() -> String {
    let body = "fn spin(n: Nat, top: Nat) -> Nat effects [] {\n    return match exact_less(n, top) {\n        true => \
                exact_add(spin(exact_add(n, 1), top), spin(exact_add(n, 1), top));\n        _ => 0;\n    };\n}\n\n\
                export command turn() -> Nat effects [] {\n    return spin(0, 64);\n}\n";
    source("rings", "", body)
}

fn words(all: &[&str]) -> Value {
    Value::Array(all.iter().map(|word| text(word)).collect())
}

/// The file of a package with the text `source` that says it asks for `asks`, and with the members of `other` in the place of
/// its own; one that is null is left out.
fn package(source: &str, asks: &[&str], other: &[(&str, Value)]) -> String {
    let own = [
        ("format", text("magic600-script-package")),
        ("id", text("ring-tools")),
        ("title", text("Ring tools")),
        ("author", text("another author")),
        ("digest", text(&format!("sha256:{}", sha256_hex(source.as_bytes())))),
        ("capabilities", words(asks)),
        ("file", text("rings.6cs")),
        ("source", text(source)),
    ];
    let mut whole: std::collections::BTreeMap<String, Value> =
        own.into_iter().chain(other.iter().cloned()).map(|(name, value)| (name.to_owned(), value)).collect();
    whole.retain(|_, value| *value != Value::Null);
    Value::Object(whole).canonical()
}

/// The module `rings` with one command more, which reads the solve.
fn reads_too(times: u32) -> String {
    let more = "\nexport command count() -> Nat effects [snapshot] {\n    return length(read_snapshot<record { entries: \
                List<record { event: Text, exit: Text, kind: Text, letters: Nat, solved: Bool }>, next: Text }>(\"journal\", \
                record { cursor = \"\", from = \"\", limit = 8 }).entries);\n}\n";
    rings(times) + more
}

fn digest(source: &str) -> String {
    sha256_hex(source.as_bytes())
}

impl Desk {
    fn read_package(&self, package: &str) -> Result<Value, String> {
        self.ask(&request("package", &[("text", package)]))
    }

    fn withdraw(&self, source: &str) -> Result<Value, String> {
        self.ask(&request("withdraw", &[("digest", &digest(source))]))
    }

    /// Reads the package of `source` and agrees to it: the answer.
    fn take_in(&self, source: &str, asks: &[&str]) -> Value {
        self.read_package(&package(source, asks, &[])).unwrap_or_else(|why| panic!("{why}"));
        self.agree(source).unwrap_or_else(|why| panic!("{why}"))
    }

    /// The consent that the list has for the version `number` of the module `name`.
    fn consent(&self, name: &str, number: i64) -> Value {
        self.version(name, number).get("consent").expect("`consent`").clone()
    }

    /// Presses the key of the package's entry and gives the run's end.
    fn pressed(&self) -> (Value, Value) {
        let had = self.host.programs().0.get("job").cloned();
        self.host.focus(M6H_FOCUS_PUZZLE);
        self.host.press(KEY);
        for _ in 0..1_000 {
            let ran = self.host.ran();
            if ran.0.get("job") != had.as_ref() {
                return ran;
            }
            std::thread::sleep(Duration::from_millis(1));
        }
        panic!("the key started no run: {}", self.host.error())
    }

    /// Puts `source` into the file `rings.6cs`, as another author sent it, and opens that: the script's document.
    fn receives(&self, source: &str) -> String {
        std::fs::write(self.file(FILE), source).unwrap();
        self.opens(FILE)
    }

    /// Looks at the open script with the text `source` and agrees to it.
    fn trust(&self, source: &str) -> Value {
        self.sheet(source).unwrap_or_else(|why| panic!("{why}"));
        self.agree(source).unwrap_or_else(|why| panic!("{why}"))
    }

    /// The program's one consent for the text `source`, as the list has it.
    fn consent_for(&self, source: &str) -> Value {
        let all = rows(&self.list(), "consents");
        all.into_iter().find(|one| field(one, "digest") == digest(source)).expect("a consent")
    }

    /// The word's length in the last result of the key.
    fn letters(&self) -> usize {
        let (run, result) = self.pressed();
        assert_eq!(field(&run, "status"), "completed", "{}", run.canonical());
        assert_eq!(
            (field(&result, "author"), field(&result, "state")),
            ("imported", "value"),
            "{}",
            result.canonical()
        );
        rows(&result, "word").len()
    }

    /// Saves the open script `id`.
    fn saves(&self, id: &str) {
        self.host.document_row("file.document.save", &json::object([("document", text(id))]));
    }

    /// Opens the text of the package in a script and activates it. Its entry has the key [`KEY`] from then on.
    fn open(&self, source: &str) -> Result<Value, String> {
        Ok(self.install_from(source, "opened")?.1)
    }
}

fn consent_file(desk: &Desk, source: &str) -> PathBuf {
    Path::new(&desk.user).join("modules").join("consents").join(format!("{}.json", digest(source)))
}

fn is_null(value: &Value, key: &str) -> bool {
    value.get(key) == Some(&Value::Null)
}

/// The run ended as one that was refused before it began, with `why` in its reason, and left no result.
fn refused_run(ended: &(Value, Value), why: &str) {
    refused_again(ended, why);
    assert_eq!(ended.1, Value::Null, "{}", ended.1.canonical());
}

/// The same after an earlier run, whose result stands.
fn refused_again((run, result): &(Value, Value), why: &str) {
    assert_eq!(field(run, "status"), "failed", "{}", run.canonical());
    assert_eq!(field(run, "code"), "LG3:capability.not_granted", "{}", run.canonical());
    assert!(field(run, "detail").contains(why), "{}", run.canonical());
    assert!(result == &Value::Null || result.get("job") != run.get("job"), "{}", result.canonical());
    // Nobody reads that they stopped it.
    assert_eq!(run.get("stopped"), Some(&Value::Bool(false)), "{}", run.canonical());
}

// What the sheet shows.

#[test]
fn the_sheet_has_the_manifest_and_what_the_entries_ask_for_and_nothing_changes() {
    let desk = Desk::new("packages-sheet");
    let body = "export command turn() -> Word effects [] {\n    return word[1, 3];\n}\n\nexport command count() -> Nat effects \
                [snapshot] {\n    return length(read_snapshot<record { entries: List<record { event: Text, exit: Text, kind: \
                Text, letters: Nat, solved: Bool }>, next: Text }>(\"journal\", record { cursor = \"\", from = \"\", limit = 8 \
                }).entries);\n}\n\nexport fn twice(n: Nat) -> Nat effects [] {\n    return exact_add(n, n);\n}\n";
    let source = source("rings", "", body);
    let sheet = desk.read_package(&package(&source, &["read", "preview", "canvas"], &[])).unwrap();
    assert_eq!((field(&sheet, "id"), field(&sheet, "title")), ("ring-tools", "Ring tools"));
    assert_eq!((field(&sheet, "author"), field(&sheet, "file")), ("another author", "rings.6cs"));
    assert_eq!((field(&sheet, "module"), field(&sheet, "digest")), ("rings", &*digest(&source)));
    assert_eq!(sheet.get("digest_matches"), Some(&Value::Bool(true)));
    assert_eq!(sheet.get("capabilities"), Some(&words(&["canvas", "preview", "read"])));
    let entries: Vec<_> = rows(&sheet, "entries")
        .iter()
        .map(|entry| (field(entry, "name").to_owned(), field(entry, "kind").to_owned(), rows(entry, "asks")))
        .collect();
    let entry = |name: &str, kind: &str, asks: &[&str]| {
        (name.to_owned(), kind.to_owned(), asks.iter().map(|word| text(word)).collect::<Vec<_>>())
    };
    let expected =
        [entry("turn", "command", &["preview"]), entry("count", "command", &["read"]), entry("twice", "helper", &[])];
    assert_eq!(entries, expected);
    assert!(is_null(&sheet, "consent"), "{}", sheet.canonical());
    // Never 3: nothing is there that was not there, and nothing of it can be used.
    assert_eq!(desk.files(), []);
    let list = desk.list();
    assert_eq!((rows(&list, "library"), rows(&list, "consents")), (vec![], vec![]));
    assert!(desk.check(&caller("rings@1")).unwrap_err().contains("you have saved no module rings"));
}

/// The drawing of `own_view.rs`, small, and a record that arranges the window.
#[test]
fn a_drawing_asks_for_the_canvas_and_what_else_is_published_for_the_view() {
    let desk = Desk::new("packages-view");
    let drawn = "record {\n        cuts = list<Nat>(), edges = list<List<Nat>>(), ink = list<Text>(), kind = \"none\", label = \
                 \"\", layout = \"table\", link = \"\", radii = list<Nat>(), rows = list<record { n: Nat }>(record { n = 1 }), \
                 size = \"\", status = \"\", v = 1, value = \"\", x = \"\", y = \"\"\n    }";
    let of = |value: &str, before: &str| {
        let body =
            format!("export command draw() -> Unit effects [view] {{\n{before}    return publish_view({value});\n}}\n");
        source("rings", "", &body)
    };
    let drawing = of(drawn, "");
    let asks = |source: &str| {
        let sheet = desk.read_package(&package(source, &["view"], &[])).unwrap_or_else(|why| panic!("{why}"));
        rows(&rows(&sheet, "entries")[0], "asks")
    };
    assert_eq!(asks(&drawing), [text("canvas")]);
    // What is published by a name is not known to be a drawing.
    let named = of("shown", &format!("    let shown = {drawn};\n"));
    assert_eq!(asks(&named), [text("view")]);
    // What the entry publishes by another function counts with what it publishes itself.
    let helped = |helps: &str, own: &str| {
        let helper = format!("fn help() -> Unit effects [view] {{\n    return publish_view({helps});\n}}\n");
        of(own, "    let told = help();\n") + &helper
    };
    let whole = |of: &str| format!("record {{ v = 1, pane = \"{of}\" }}");
    assert_eq!(asks(&helped(drawn, drawn)), [text("canvas")]);
    assert_eq!(asks(&helped(&whole("global"), drawn)), [text("view")]);
    let only_helped = helped(drawn, drawn).replacen(&format!("return publish_view({drawn})"), "return help()", 1);
    assert_eq!(asks(&only_helped), [text("canvas")]);
    // Each of the three words lets a drawing through, and only `view` the rest.
    for word in ["canvas", "panel", "view"] {
        assert!(desk.read_package(&package(&drawing, &[word], &[])).is_ok(), "{word}");
        assert_eq!(desk.read_package(&package(&named, &[word], &[])).is_ok(), word == "view", "{word}");
    }
    let why = desk.read_package(&package(&drawing, &["read", "preview"], &[])).unwrap_err();
    assert_eq!(why, "this package was not read: its entry draw asks for canvas, and the package does not say so");
}

// Never 3: a refusal has changed something.

#[test]
fn what_is_no_package_is_refused_with_the_reason_and_changes_nothing() {
    let desk = Desk::new("packages-refused");
    desk.save(&cycles(1)).unwrap();
    let had = desk.files();
    let good = rings(2);
    let asks = ["preview"];
    let with = |other: &[(&str, Value)]| package(&good, &asks, other);
    let of = |source: &str| package(source, &asks, &[]);
    let long = |n: usize| "x".repeat(n);
    let reads = "export command turn() -> Nat effects [snapshot] {\n    return length(read_snapshot<record { entries: List<record \
                 { event: Text, exit: Text, kind: Text, letters: Nat, solved: Bool }>, next: Text }>(\"journal\", record { \
                 cursor = \"\", from = \"\", limit = 8 }).entries);\n}\n";
    let keeps =
        "export command turn() -> Unit effects [workspace] {\n    return write_workspace<Nat>(\"kept\", 1);\n}\n";
    let cases: Vec<(String, &str)> = vec![
        ("{".to_owned(), "it is no JSON text"),
        ("[]".to_owned(), "it is no JSON object"),
        (with(&[]).replacen('{', "{\"id\":\"other\",", 1), "it is no JSON text"),
        (with(&[("format", text("magic600-script-package-2"))]), "its format is not `magic600-script-package`"),
        (with(&[("format", Value::Null)]), "it has no `format`"),
        (with(&[("source", Value::Null)]), "it has no `source`"),
        (with(&[("title", Value::Int(3))]), "its `title` is no text"),
        (with(&[("network", text("https://example.invalid/"))]), "it has a member `network`, which no package has"),
        (with(&[("id", text("../rings"))]), "its `id` has other characters than letters, digits, `-`, `_` and `.`"),
        (with(&[("id", text(""))]), "its `id` has 1 to 64 characters"),
        (with(&[("id", text(&long(65)))]), "its `id` has 1 to 64 characters"),
        (with(&[("title", text(&long(201)))]), "its `title` has 1 to 200 characters"),
        (with(&[("title", text("Ring\ntools"))]), "its `title` has a character that is not shown"),
        (with(&[("author", text("you\u{202e}rohtua"))]), "its `author` has a character that is not shown"),
        (with(&[("author", text("  "))]), "its `author` is empty"),
        (with(&[("file", text("../rings.6cs"))]), "its `file` is no name of a .6cs file"),
        (with(&[("file", text("C:rings.6cs"))]), "its `file` is no name of a .6cs file"),
        (with(&[("file", text("rings.txt"))]), "its `file` is no name of a .6cs file"),
        (with(&[("capabilities", text("preview"))]), "its `capabilities` are no list"),
        (
            with(&[("capabilities", words(&["preview", "network"]))]),
            "it asks for `network`, which is no word of a package",
        ),
        (with(&[("capabilities", words(&["preview", "preview"]))]), "it names `preview` twice"),
        (with(&[("digest", text(&digest(&good)))]), "its `digest` is not `sha256:` with 64 digits"),
        (with(&[("digest", text(&format!("sha256:{}", digest(&rings(3)))))]), "its digest is not the one of its text"),
        (with(&[("source", text(&rings(3)))]), "its digest is not the one of its text"),
        (package(&good, &[], &[]), "its entry turn asks for preview, and the package does not say so"),
        (of(&source("rings", "", reads)), "its entry turn asks for read, and the package does not say so"),
        (
            of(&rings(2).replace("requires []", "requires [clock]")),
            "it asks for the clock, and no word of a package covers that",
        ),
        (of(&rings(2).replace("words", "cycles@1")), "it uses cycles@1, and a package is one module by itself"),
        (of(&rings(2).replace("module rings", "module words")), "the program has a module of this name itself"),
        (of(&rings(2).replace("w.power", "w.powder")), "line 6"),
        (of(&rings(2).replace("return", "retrn")), "line 6"),
        (of(&source("rings", "", "fn turn() -> Nat effects [] {\n    return 1;\n}\n")), "it exports nothing"),
        (of(STAGE), "the language check refuses it"),
        (of(&source("rings", "", keeps)), "its entry turn asks for a change of your records, and no word of a package"),
        (of(&format!("{}{}", rings(2), " ".repeat(256 * 1024))), "a module has at most 256 KiB"),
    ];
    for (package, why) in &cases {
        let told = desk.read_package(package).unwrap_err();
        assert!(told.starts_with("this package was not read: ") && told.contains(why), "{why}: {told}");
        assert_eq!(desk.files(), had, "{why}");
    }
    // Nor is there anything to agree to by then.
    for of in [&good, &rings(3)] {
        let why = desk.agree(of).unwrap_err();
        assert_eq!(why, "you did not agree to this text: the program has none with this digest; read its file first");
        assert_eq!(desk.withdraw(of).unwrap_err(), "you never agreed to this text");
    }
    for no_digest in ["../../x", "", "sha256:", &digest(&good)[1..], &digest(&good).to_uppercase()] {
        for what in ["agree", "withdraw", "script"] {
            let other = digest(&good);
            let sheet = (what == "agree").then_some(("sheet", &*other));
            let request =
                request(what, &[("digest", no_digest)].into_iter().chain(sheet).collect::<Vec<_>>()).canonical();
            // SAFETY: a live handle and readable bytes.
            let code = unsafe { m6h_overlay_copies(desk.host.host, request.as_ptr(), request.len()) };
            assert_eq!(code, M6H_E_INVALID_ARGUMENT, "{request}");
        }
    }
    assert_eq!(desk.files(), had);
    // The last one that was read whole can still be agreed to after a refused one.
    desk.read_package(&package(&good, &asks, &[])).unwrap();
    desk.read_package("{").unwrap_err();
    assert_eq!(desk.files(), had);
    assert_eq!(number(&desk.agree(&good).unwrap(), "number"), 1);
}

/// The sample of the lab has no head and calls what the program does not have.
#[test]
fn the_sample_of_the_lab_is_refused_with_its_first_fault() {
    let sample =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../tools/looklab/data/samples/packages/ring-tools.json");
    let desk = Desk::new("packages-sample");
    let why = desk.read_package(&std::fs::read_to_string(sample).unwrap()).unwrap_err();
    assert!(why.starts_with("this package was not read: line "), "{why}");
    assert_eq!(desk.files(), []);
}

// Never 1: a run without a consent for exactly its bytes.

#[test]
fn a_package_runs_after_the_solvers_consent_and_prepares_no_preview() {
    let desk = Desk::new("packages-agreed");
    let given = desk.take_in(&rings(2), &["preview", "read"]);
    let is = (field(&given, "module"), number(&given, "number"), given.get("agreed"));
    assert_eq!(is, ("rings", 1, Some(&Value::Bool(true))));
    assert_eq!(rows(&given, "told"), []);
    let consent = desk.consent("rings", 1);
    assert_eq!(field(&consent, "digest"), digest(&rings(2)));
    assert_eq!((field(&consent, "title"), field(&consent, "author")), ("Ring tools", "another author"));
    assert_eq!(consent.get("capabilities"), Some(&words(&["preview", "read"])));
    assert!(
        number(&consent, "agreed") > 1_700_000_000 && is_null(&consent, "withdrawn") && is_null(&consent, "reason")
    );
    // Settings has every consent, with the versions that it is for.
    let [one] = &rows(&desk.list(), "consents")[..] else { panic!("one consent") };
    assert_eq!((field(one, "digest"), field(one, "id")), (&*digest(&rings(2)), "ring-tools"));
    assert_eq!(rows(one, "versions"), [text("rings@1")]);

    desk.open(&rings(2)).unwrap();
    let (run, result) = desk.pressed();
    assert_eq!(field(&run, "status"), "completed", "{}", run.canonical());
    assert_eq!((field(&result, "author"), field(&result, "state")), ("imported", "value"), "{}", result.canonical());
}

/// Nor is the word of the solver's own script a preview, once a package had a part in it.
#[test]
fn a_word_that_came_by_a_package_is_no_preview() {
    let desk = Desk::new("packages-by-own");
    desk.take_in(&cycles(2), &[]);
    desk.install(&caller("cycles@1"));
    let (run, result) = desk.run();
    assert_eq!(field(&run, "status"), "completed", "{}", run.canonical());
    assert_eq!((field(&result, "author"), field(&result, "state")), ("imported", "value"), "{}", result.canonical());
    assert_eq!(desk.host.preview().get("preview"), Some(&Value::Null));
}

#[test]
fn without_a_consent_nothing_of_the_text_runs() {
    let desk = Desk::new("packages-none");
    // The solver saved the text of another author as a module, which is no consent.
    desk.save_from(&rings(2), "imported").unwrap();
    desk.save_from(&cycles(2), "imported").unwrap();
    for refusal in [desk.open(&rings(2)).unwrap_err(), desk.check(&caller("cycles@1")).unwrap_err()] {
        assert!(refusal.contains(NOT_AGREED), "{refusal}");
    }
    // Nor is it built on, and the list says why, and what it asks for.
    let why = desk.save(&passes("near", "cycles@1")).unwrap_err();
    assert!(why.contains(NOT_AGREED), "{why}");
    let version = desk.version("rings", 1);
    assert!(field(&version, "reason").contains(NOT_AGREED), "{}", version.canonical());
    let consent = version.get("consent").unwrap();
    assert_eq!(consent.get("capabilities"), Some(&words(&["preview"])));
    assert!(is_null(consent, "agreed") && is_null(consent, "title"), "{}", consent.canonical());
    assert_eq!(rows(&desk.list(), "consents"), []);
    // It needs no file to be agreed to: the program has the text and what it asks for.
    assert_eq!(number(&desk.agree(&rings(2)).unwrap(), "number"), 1);
    desk.open(&rings(2)).unwrap();
    assert_eq!(field(&desk.pressed().0, "status"), "completed");
    // The other one is as it was.
    assert!(desk.check(&caller("cycles@1")).unwrap_err().contains(NOT_AGREED));
}

/// The disk takes the module and not the consent: the answer says that the package is not agreed to, and nothing of it runs.
#[test]
fn a_consent_that_is_not_written_down_is_none() {
    let desk = Desk::new("packages-unagreed");
    let consents = consent_file(&desk, &rings(2)).parent().unwrap().to_owned();
    std::fs::create_dir_all(consents.parent().unwrap()).unwrap();
    std::fs::write(&consents, "no folder").unwrap();
    let given = desk.take_in(&rings(2), &["preview"]);
    assert_eq!((number(&given, "number"), given.get("agreed")), (1, Some(&Value::Bool(false))));
    let told = Value::Array(rows(&given, "told")).canonical();
    assert!(told.contains("your consent was not written down: "), "{told}");
    // The library has it by now, so a second press fails as one that changed nothing.
    assert!(desk.agree(&rings(2)).unwrap_err().starts_with("your consent was not written down: "));
    let why = desk.open(&rings(2)).unwrap_err();
    assert!(!field(&desk.version("rings", 1), "reason").is_empty(), "{why}");
    std::fs::remove_file(&consents).unwrap();
    let given = desk.agree(&rings(2)).unwrap();
    assert_eq!((number(&given, "number"), given.get("agreed")), (1, Some(&Value::Bool(true))));
    desk.open(&rings(2)).unwrap();
    assert_eq!(field(&desk.pressed().0, "status"), "completed");
}

#[test]
fn a_consent_is_for_one_text_only() {
    let desk = Desk::new("packages-bytes");
    desk.take_in(&rings(2), &["preview"]);
    // Another text under the same name, id, title and file, and one that differs in a space at the end.
    for (other, number) in [(rings(3), 2), (format!("{} ", rings(2)), 3)] {
        let sheet = desk.read_package(&package(&other, &["preview"], &[])).unwrap();
        assert!(is_null(&sheet, "consent"), "{}", sheet.canonical());
        assert!(desk.open(&other).unwrap_err().contains(NOT_AGREED));
        desk.save_from(&other, "imported").unwrap();
        assert!(desk.open(&other).unwrap_err().contains(NOT_AGREED));
        assert!(is_null(&desk.consent("rings", number), "agreed"));
    }
    assert!(desk.open(&rings(2)).is_ok());
}

#[test]
fn two_versions_with_one_text_have_one_consent() {
    let desk = Desk::new("packages-two");
    for number in [1, 2] {
        assert_eq!(self::number(&desk.save_from(&cycles(2), "imported").unwrap(), "number"), number);
    }
    // No third one is made for the same text.
    desk.agree(&cycles(2)).unwrap();
    assert_eq!(rows(&desk.row("cycles"), "versions").len(), 2);
    let [one] = &rows(&desk.list(), "consents")[..] else { panic!("one consent") };
    assert_eq!(rows(one, "versions"), [text("cycles@1"), text("cycles@2")]);
    for of in ["cycles@1", "cycles@2"] {
        assert!(desk.check(&caller(of)).is_ok(), "{of}");
    }
    desk.withdraw(&cycles(2)).unwrap();
    for of in ["cycles@1", "cycles@2"] {
        assert!(desk.check(&caller(of)).unwrap_err().contains(TAKEN_BACK), "{of}");
    }
}

#[test]
fn a_consent_and_its_end_stay_after_a_restart() {
    let desk = Desk::new("packages-restart");
    let (user, a, b) = (desk.user.clone(), rings(2), cycles(2));
    desk.take_in(&a, &["preview"]);
    desk.take_in(&b, &[]);
    let program = desk.open(&a).unwrap();
    desk.withdraw(&b).unwrap();
    drop(desk);

    let desk = Desk::over("packages-restart-2", &user, false);
    assert!(desk.check(&caller("cycles@1")).unwrap_err().contains(TAKEN_BACK));
    desk.open(&a).unwrap();
    assert_eq!(field(&desk.pressed().0, "status"), "completed");
    desk.withdraw(&a).unwrap();
    drop(desk);

    // What was active when the solve was closed does not come back either.
    let desk = Desk::over("packages-restart-3", &user, false);
    let kept = json::object([
        ("text", text(&digest(&a))),
        ("closure", text(field(&program, "closure"))),
        ("author", text("imported")),
        ("script", Value::Null),
    ]);
    let why = desk.host.restore(&program, &kept.canonical()).unwrap_err();
    assert!(why.contains(TAKEN_BACK), "{why}");
    assert!(desk.open(&a).unwrap_err().contains(TAKEN_BACK));
    // Its text is still there, and a new consent brings it back.
    let version = desk.version("rings", 1);
    let given = desk.ask(&request("text", &[("module", "rings@1"), ("digest", field(&version, "digest"))])).unwrap();
    assert_eq!(field(&given, "text"), a);
    assert_eq!(number(&desk.agree(&a).unwrap(), "number"), 1);
    let consent = desk.consent("rings", 1);
    assert_eq!((field(&consent, "title"), is_null(&consent, "withdrawn")), ("Ring tools", true));
    desk.open(&a).unwrap();
    assert_eq!(field(&desk.pressed().0, "status"), "completed");
}

/// Between the opening of the account's folder and the lay of the customisations nobody has read the consents.
#[test]
fn before_the_consents_are_read_no_text_of_another_author_runs() {
    let desk = Desk::new("packages-before");
    let user = desk.user.clone();
    desk.take_in(&rings(2), &["preview"]);
    desk.withdraw(&rings(2)).unwrap();
    drop(desk);
    let host = Host::open("packages-before-2");
    // SAFETY: a live handle and readable bytes.
    host.ok(unsafe { m6h_overlay_open(host.host, user.as_ptr(), user.len(), 0) }, "the account's folder");
    let desk = Desk::of(host, "packages-before-2", &user);
    let why = desk.open(&rings(2)).unwrap_err();
    assert!(why.contains("your customisations are not in force yet"), "{why}");
}

#[test]
fn safe_mode_runs_no_text_of_another_author() {
    let desk = Desk::new("packages-safe");
    let user = desk.user.clone();
    desk.take_in(&rings(2), &["preview"]);
    let had = desk.files();
    drop(desk);
    let desk = Desk::over("packages-safe-2", &user, true);
    let why = desk.open(&rings(2)).unwrap_err();
    assert!(why.contains("safe mode does not read your own modules"), "{why}");
    assert!(desk.check(&caller("rings@1")).is_err());
    for refused in [
        desk.read_package(&package(&rings(3), &["preview"], &[])).map(|_| Value::Null),
        desk.agree(&rings(2)),
        desk.withdraw(&rings(2)),
    ] {
        assert!(refused.is_err_and(|why| why.contains("safe mode")));
    }
    // The solver's own scripts run there as ever.
    let own = source("mine", "", "export command named() -> Word effects [] {\n    return word[1, 3];\n}\n");
    desk.install(&own);
    assert_eq!(desk.word(), times(1));
    drop(desk);
    assert_eq!(Desk::over("packages-safe-3", &user, false).files(), had);
}

#[test]
fn no_import_reaches_a_package_without_its_consent() {
    let desk = Desk::new("packages-import");
    desk.take_in(&cycles(2), &[]);
    // The solver's own module over it, and one over that.
    for (name, of) in [("near", "cycles@1"), ("far", "near@1")] {
        assert_eq!(field(&desk.save(&passes(name, of)).unwrap(), "origin"), "imported", "{name}");
        assert!(is_null(&desk.version(name, 1), "consent"), "{name} is the solver's");
    }
    desk.install(&caller("far@1"));
    assert_eq!(field(&desk.run().0, "status"), "completed");
    let last = desk.host.programs().1;

    desk.withdraw(&cycles(2)).unwrap();
    // The active program is stopped too, though its text and the two modules between are the solver's.
    let (run, result) = desk.run();
    assert_eq!((field(&run, "status"), result), ("failed", last), "{}", run.canonical());
    assert!(
        field(&run, "detail").contains("cycles@1") && field(&run, "detail").contains(TAKEN_BACK),
        "{}",
        run.canonical()
    );
    for of in ["cycles@1", "near@1", "far@1"] {
        let why = desk.check(&caller(of)).unwrap_err();
        assert!(why.contains("cycles@1") && why.contains(TAKEN_BACK), "{of}: {why}");
    }
    for (name, version) in [("cycles", 1), ("near", 1), ("far", 1)] {
        assert!(field(&desk.version(name, version), "reason").contains(TAKEN_BACK), "{name}");
    }
    desk.agree(&cycles(2)).unwrap();
    desk.install(&caller("far@1"));
    assert_eq!(field(&desk.run().0, "status"), "completed");
}

#[test]
fn a_key_of_a_package_says_why_it_does_not_run() {
    let desk = Desk::new("packages-key");
    desk.take_in(&rings(2), &["preview"]);
    desk.open(&rings(2)).unwrap();
    desk.withdraw(&rings(2)).unwrap();
    refused_run(&desk.pressed(), TAKEN_BACK);
    desk.agree(&rings(2)).unwrap();
    // The program that was active is that text still.
    assert_eq!(field(&desk.pressed().0, "status"), "completed");
}

#[test]
fn a_cut_or_damaged_consent_is_none() {
    let desk = Desk::new("packages-torn");
    desk.take_in(&rings(2), &["preview"]);
    desk.open(&rings(2)).unwrap();
    let path = consent_file(&desk, &rings(2));
    let whole = std::fs::read(&path).unwrap();
    // The program has the consent in memory; each run asks the disk again.
    for end in (0..whole.len()).step_by(29).chain([whole.len() - 1]) {
        std::fs::write(&path, &whole[..end]).unwrap();
        refused_run(&desk.pressed(), "is damaged");
    }
    let mut other = whole.clone();
    let at = whole.windows(7).position(|part| part == b"preview").unwrap();
    other[at] ^= 1;
    std::fs::remove_file(&path).unwrap();
    refused_run(&desk.pressed(), NOT_AGREED);
    std::fs::write(&path, &other).unwrap();
    refused_run(&desk.pressed(), "is damaged");
    let version = desk.version("rings", 1);
    assert!(field(&version, "reason").contains("is damaged"), "{}", version.canonical());
    assert!(desk.open(&rings(2)).unwrap_err().contains("is damaged"));
    let (user, had) = (desk.user.clone(), desk.files());
    drop(desk);
    let desk = Desk::over("packages-torn-2", &user, false);
    assert!(desk.open(&rings(2)).unwrap_err().contains("is damaged"));
    assert_eq!(desk.files(), had, "a damaged one is not mended by itself");
    // Without the file nobody agreed.
    std::fs::remove_file(&path).unwrap();
    assert!(field(&desk.version("rings", 1), "reason").contains(NOT_AGREED));
    desk.agree(&rings(2)).unwrap();
    desk.open(&rings(2)).unwrap();
    assert_eq!(field(&desk.pressed().0, "status"), "completed");
}

/// Another window of the program takes a consent back, and this one has not looked since.
#[test]
fn a_consent_that_another_window_took_back_is_none() {
    let desk = Desk::new("packages-other");
    desk.take_in(&rings(2), &["preview"]);
    desk.open(&rings(2)).unwrap();
    let other = Desk::over("packages-other-2", &desk.user, false);
    other.withdraw(&rings(2)).unwrap();
    refused_run(&desk.pressed(), TAKEN_BACK);
}

/// The solver takes a consent back before the program has said that it is written down.
#[test]
fn a_withdrawal_right_after_the_consent_holds() {
    let desk = Desk::new("packages-at-once");
    let sheet = desk.read_package(&package(&rings(2), &["preview"], &[])).unwrap();
    let ask = |what: &str, more: &[(&str, &str)]| {
        let text = digest(&rings(2));
        let of = [&[("digest", &*text)], more].concat();
        number(&desk.call(&request(what, &of)), "number")
    };
    let (agreed, withdrawn) = (ask("agree", &[("sheet", field(&sheet, "sheet"))]), ask("withdraw", &[]));
    assert_eq!(desk.answer_of(agreed).unwrap().get("agreed"), Some(&Value::Bool(true)));
    assert!(desk.open(&rings(2)).unwrap_err().contains(TAKEN_BACK));
    desk.answer_of(withdrawn).unwrap();
    assert!(desk.open(&rings(2)).unwrap_err().contains(TAKEN_BACK));
    // A withdrawal of what the solver never agreed to stops nothing, whoever wrote it.
    let own = cycles(2);
    desk.save(&own).unwrap();
    assert!(desk.withdraw(&own).is_err() && desk.agree(&own).is_err() && desk.withdraw(&own).is_err());
    desk.install(&caller("cycles@1"));
    assert_eq!(desk.word(), times(2));
}

/// A sheet that names more words is a new consent, and one that names too few is none.
#[test]
fn a_wish_for_more_asks_again() {
    let desk = Desk::new("packages-more");
    desk.take_in(&rings(2), &["preview"]);
    let sheet = desk.read_package(&package(&rings(2), &["preview", "read"], &[])).unwrap();
    assert_eq!(sheet.get("consent").unwrap().get("capabilities"), Some(&words(&["preview"])), "{}", sheet.canonical());
    assert_eq!(desk.consent("rings", 1).get("capabilities"), Some(&words(&["preview"])));
    desk.agree_to(&rings(2), field(&sheet, "sheet")).unwrap();
    assert_eq!(desk.consent("rings", 1).get("capabilities"), Some(&words(&["preview", "read"])));
    assert_eq!(rows(&desk.row("rings"), "versions").len(), 1);
}

/// A consent that names less than the text asks for by today's check, as one that an earlier check wrote may, lets nothing run
/// until the solver has seen the sheet again.
#[test]
fn a_consent_for_less_than_the_text_asks_for_is_none() {
    let desk = Desk::new("packages-less");
    let user = desk.user.clone();
    desk.take_in(&rings(2), &["preview"]);
    let path = consent_file(&desk, &rings(2));
    drop(desk);
    let whole = std::fs::read_to_string(&path).unwrap();
    let line = whole.lines().next().unwrap().replace("\"words\":[\"preview\"]", "\"words\":[]") + "\n";
    std::fs::write(&path, format!("{line}{}\n", sha256_hex(line.as_bytes()))).unwrap();

    let desk = Desk::over("packages-less-2", &user, false);
    assert_eq!(desk.consent("rings", 1).get("capabilities"), Some(&words(&[])));
    let why = desk.open(&rings(2)).unwrap_err();
    assert!(why.contains("you did not agree that it asks for preview; agree to that first"), "{why}");
    desk.take_in(&rings(2), &["preview"]);
    desk.open(&rings(2)).unwrap();
    assert_eq!(field(&desk.pressed().0, "status"), "completed");
}

// Never 5: an opened script of another author runs without a consent that is its own.

/// Why the shown text is not activated, and that nothing of it can be started then.
fn stays_out(desk: &Desk, why: &str) -> String {
    let refusal = desk.activate().expect_err("it was activated");
    assert!(refusal.contains("LG3:capability.not_granted: rings does not run: "), "{refusal}");
    assert!(refusal.contains(why), "{why}: {refusal}");
    refusal
}

#[test]
fn an_opened_script_of_another_author_runs_only_after_the_solver_agreed() {
    let desk = Desk::new("opened-script");
    desk.receives(&reads_too(2));
    let refusal = stays_out(&desk, NOT_AGREED);
    assert!(refusal.ends_with("; it asks for preview and read"), "{refusal}");
    desk.host.press(KEY);
    assert_eq!(desk.host.programs(), (Value::Null, Value::Null));
    // Looking at it writes nothing down.
    let sheet = desk.sheet(&reads_too(2)).unwrap();
    assert_eq!((field(&sheet, "module"), field(&sheet, "digest")), ("rings", &*digest(&reads_too(2))));
    assert_eq!(sheet.get("capabilities"), Some(&words(&["preview", "read"])));
    let entries = rows(&sheet, "entries").iter().map(|entry| rows(entry, "asks")).collect::<Vec<_>>();
    assert_eq!(entries, [vec![text("preview")], vec![text("read")]]);
    assert!(is_null(&sheet, "consent"), "{}", sheet.canonical());
    assert_eq!(desk.files(), []);
    stays_out(&desk, NOT_AGREED);

    let given = desk.agree(&reads_too(2)).unwrap();
    assert_eq!((given.get("agreed"), is_null(&given, "number")), (Some(&Value::Bool(true)), true));
    // It is no module of the library by that.
    assert_eq!(rows(&desk.list(), "library"), []);
    let consent = desk.consent_for(&reads_too(2));
    assert_eq!((field(&consent, "id"), consent.get("script")), ("rings", Some(&Value::Bool(true))));
    assert_eq!(consent.get("capabilities"), Some(&words(&["preview", "read"])));
    desk.activate().unwrap();
    assert_eq!(desk.letters(), 4);
}

/// The bytes that the solver read as a package and did not agree to come as a plain script.
#[test]
fn a_declined_package_does_not_run_as_an_opened_script() {
    let desk = Desk::new("opened-declined");
    desk.read_package(&package(&rings(2), &["preview"], &[])).unwrap();
    desk.receives(&rings(2));
    stays_out(&desk, NOT_AGREED);
    assert_eq!(desk.files(), []);
}

/// One changed byte of a package is another text, whether the package's consent holds or was taken back.
#[test]
fn a_changed_byte_of_a_package_asks_again() {
    let desk = Desk::new("opened-byte");
    desk.take_in(&rings(2), &["preview"]);
    let id = desk.gives(&rings(2));
    desk.activate().unwrap();
    assert_eq!(desk.letters(), 4);
    desk.types(&id, &format!("{} ", rings(2)));
    stays_out(&desk, NOT_AGREED);
    // The active version is the package still, and stops with it.
    assert_eq!(desk.letters(), 4);
    desk.withdraw(&rings(2)).unwrap();
    stays_out(&desk, TAKEN_BACK);
    refused_again(&desk.pressed(), TAKEN_BACK);
    // Nor does it when the program gives the text once more.
    let id = desk.gives(&rings(2));
    stays_out(&desk, TAKEN_BACK);
    desk.types(&id, &format!("{} ", rings(2)));
    stays_out(&desk, TAKEN_BACK);
    // The changed text can be agreed to by itself.
    desk.trust(&format!("{} ", rings(2)));
    desk.activate().unwrap();
    assert_eq!(desk.letters(), 4);
    assert!(!is_null(&desk.consent_for(&rings(2)), "withdrawn"));
}

#[test]
fn a_consent_for_a_script_goes_on_for_what_is_typed_into_it() {
    let user = fresh("opened-typed-user");
    let start = |n: u32| Desk::at_home(&format!("opened-typed-{n}"), &user);
    let desk = start(1);
    let id = desk.receives(&rings(2));
    desk.trust(&rings(2));
    desk.activate().unwrap();
    for times in [3, 4] {
        desk.types(&id, &rings(times));
        desk.activate().unwrap();
        assert_eq!(desk.letters(), 2 * times as usize);
    }
    // Neither another script in the field nor a save and a new opening of the same bytes ends it.
    let other = desk.gives(&cycles(1));
    desk.shows(&id);
    desk.activate().unwrap();
    desk.saves(&id);
    desk.closes(&id);
    let id = desk.opens(FILE);
    let program = desk.activate().unwrap().1;
    desk.types(&id, &rings(5));
    desk.activate().unwrap();
    assert_eq!(desk.letters(), 10);
    desk.closes(&other);
    drop(desk);

    let desk = start(2);
    let kept = json::object([
        ("text", text(&digest(&rings(4)))),
        ("closure", text(field(&program, "closure"))),
        ("author", text("imported")),
        ("script", Value::Null),
    ]);
    desk.host.restore(&program, &kept.canonical()).unwrap_or_else(|why| panic!("{why}"));
    desk.host.register("rings", TURN, TURN, KEY);
    assert_eq!(desk.letters(), 8);
    let id = desk.opens(FILE);
    desk.types(&id, &rings(6));
    desk.activate().unwrap();
    assert_eq!(desk.letters(), 12);
    // The withdrawal is for the whole line.
    desk.withdraw(&rings(2)).unwrap();
    refused_again(&desk.pressed(), TAKEN_BACK);
    stays_out(&desk, TAKEN_BACK);
    drop(desk);
    let desk = start(3);
    desk.opens(FILE);
    stays_out(&desk, TAKEN_BACK);
}

#[test]
fn a_typed_change_that_asks_for_more_asks_again() {
    let user = fresh("opened-wider-user");
    let desk = Desk::at_home("opened-wider-1", &user);
    let id = desk.receives(&rings(2));
    desk.trust(&rings(2));
    desk.activate().unwrap();
    desk.types(&id, &reads_too(3));
    let why = stays_out(&desk, "you did not agree that it asks for read");
    assert!(why.ends_with("; it asks for preview and read"), "{why}");
    // What was active before stays so.
    assert_eq!(desk.letters(), 4);
    desk.trust(&reads_too(3));
    desk.activate().unwrap();
    assert_eq!(desk.letters(), 6);
    // From here it goes on with both words, also from a new start of the program, and back to the text before.
    for times in [4, 3, 5] {
        desk.types(&id, &reads_too(times));
        desk.activate().unwrap();
    }
    for back in [rings(2), reads_too(6), reads_too(3)] {
        desk.types(&id, &back);
        desk.activate().unwrap();
    }
    desk.saves(&id);
    desk.host.document_row("app.exit", &json::object([]));
    drop(desk);
    let desk = Desk::at_home("opened-wider-2", &user);
    let id = desk.opens(FILE);
    desk.types(&id, &reads_too(7));
    desk.activate().unwrap();
    assert_eq!(desk.letters(), 14);
}

/// Bytes that somebody sent are not typed, though they come into the script that the solver agreed to.
#[test]
fn a_text_that_is_imported_into_an_agreed_script_asks_again() {
    let desk = Desk::new("opened-imported");
    let id = desk.receives(&rings(2));
    desk.trust(&rings(2));
    for told in [true, false] {
        desk.host.edit_script(&id, &rings(3));
        if !told {
            desk.host.came("", "imported", "");
        }
        desk.host.came(&digest(&rings(3)), if told { "imported" } else { "typed" }, "");
        desk.shown(&rings(3));
        stays_out(&desk, NOT_AGREED);
        desk.types(&id, &rings(4));
        stays_out(&desk, NOT_AGREED);
        desk.shows(&id);
        desk.types(&id, &rings(2));
        desk.activate().unwrap();
    }
}

#[test]
fn a_file_that_changes_on_the_disk_ends_the_consent_for_its_script() {
    let user = fresh("opened-changed-user");
    let desk = Desk::at_home("opened-changed-1", &user);
    let id = desk.receives(&rings(2));
    desk.trust(&rings(2));
    desk.types(&id, &rings(3));
    desk.saves(&id);
    // The program's own save is no change.
    desk.activate().unwrap();
    assert_eq!(desk.letters(), 6);
    std::fs::write(desk.file(FILE), rings(4)).unwrap();
    // Nobody has told the program: the run finds it.
    refused_again(&desk.pressed(), CHANGED);
    // The archive has it without another word of the solver.
    let paper = consent_file(&desk, &rings(2));
    let written = || std::fs::read_to_string(&paper).unwrap().contains("\"changed\":true");
    assert!((0..20_000).any(|_| {
        desk.host.present();
        std::thread::sleep(Duration::from_millis(1));
        written()
    }));
    stays_out(&desk, CHANGED);
    let ended = desk.consent_for(&rings(2));
    assert!(!is_null(&ended, "withdrawn") && field(&ended, "reason").contains(CHANGED), "{}", ended.canonical());
    // While the two texts stand against each other nobody can agree to one.
    for refused in [desk.sheet(&rings(3)).and_then(|_| desk.agree(&rings(3))), desk.agree(&rings(2))] {
        let why = refused.unwrap_err();
        assert!(why.contains("its file has another text on the disk by now; choose one of the two first"), "{why}");
    }
    // The file's text is another one, and so is the solver's own, by a new consent.
    desk.host.document_file(&id);
    desk.host.choose(&id, &rings(4), "text");
    desk.shows(&id);
    stays_out(&desk, CHANGED);
    desk.host.document_row("app.exit", &json::object([]));
    drop(desk);
    let desk = Desk::at_home("opened-changed-2", &user);
    // The unsaved text came back with the solve, and its file was changed meanwhile. The solver takes the file's.
    std::fs::write(desk.file(FILE), rings(2)).unwrap();
    let id = desk.opens(FILE);
    desk.host.document_file(&id);
    desk.host.choose(&id, &rings(2), "file");
    desk.shows(&id);
    stays_out(&desk, CHANGED);
    desk.types(&id, &rings(3));
    stays_out(&desk, CHANGED);
    desk.trust(&rings(3));
    desk.activate().unwrap();
    assert_eq!(desk.letters(), 6);
}

/// The window sees the other text first, and the solver takes one of the two.
#[test]
fn neither_text_of_a_changed_file_goes_on_by_the_earlier_consent() {
    for (version, why) in [("text", CHANGED), ("file", NOT_AGREED)] {
        let desk = Desk::new(&format!("opened-choice-{version}"));
        let id = desk.receives(&rings(2));
        desk.trust(&rings(2));
        desk.types(&id, &rings(3));
        desk.activate().unwrap();
        std::fs::write(desk.file(FILE), rings(4)).unwrap();
        desk.host.document_file(&id);
        desk.host.choose(&id, &rings(4), version);
        desk.shows(&id);
        stays_out(&desk, why);
        // What was active is of the script before.
        refused_again(&desk.pressed(), CHANGED);
        let now = if version == "text" { rings(3) } else { rings(4) };
        desk.trust(&now);
        desk.activate().unwrap();
        assert_eq!(desk.letters(), if version == "text" { 6 } else { 8 });
        assert!(!is_null(&desk.consent_for(&rings(2)), "withdrawn"));
    }
}

#[test]
fn a_closed_script_that_opens_with_other_bytes_has_no_consent() {
    let desk = Desk::new("opened-closed");
    let id = desk.receives(&rings(2));
    desk.trust(&rings(2));
    desk.types(&id, &rings(3));
    desk.activate().unwrap();
    desk.closes(&id);
    // The active version is still what the solver agreed to.
    assert_eq!(desk.letters(), 6);
    desk.receives(&rings(4));
    stays_out(&desk, NOT_AGREED);
    refused_again(&desk.pressed(), CHANGED);
    assert!(field(&desk.consent_for(&rings(2)), "reason").contains(CHANGED));
}

/// The consent for a package is for its bytes, wherever they are: the file of a script with them ends nothing.
#[test]
fn a_consent_for_a_package_does_not_end_with_a_file() {
    let desk = Desk::new("opened-package-file");
    desk.take_in(&rings(2), &["preview"]);
    let id = desk.receives(&rings(2));
    desk.activate().unwrap();
    std::fs::write(desk.file(FILE), rings(4)).unwrap();
    assert_eq!(desk.letters(), 4);
    desk.host.document_file(&id);
    desk.host.present();
    desk.activate().unwrap();
    assert_eq!(desk.letters(), 4);
    assert!(is_null(&desk.consent("rings", 1), "reason"));
}

/// A script that was never activated has its consent like the others, and a withdrawal stays one.
#[test]
fn a_consent_ends_with_its_file_whether_it_was_used_or_not() {
    for withdrawn in [false, true] {
        let desk = Desk::new(&format!("opened-unused-{withdrawn}"));
        let id = desk.receives(&rings(2));
        desk.trust(&rings(2));
        if withdrawn {
            desk.withdraw(&rings(2)).unwrap();
        }
        std::fs::write(desk.file(FILE), rings(4)).unwrap();
        desk.host.document_file(&id);
        desk.host.present();
        let why = if withdrawn { TAKEN_BACK } else { CHANGED };
        stays_out(&desk, why);
        assert!(field(&desk.consent_for(&rings(2)), "reason").contains(why));
    }
}

/// A version that the program brings back after a restart is looked at like one that the solver activated, whatever script the
/// field shows.
#[test]
fn a_restored_script_ends_with_its_file_too() {
    let user = fresh("opened-restored-user");
    let desk = Desk::at_home("opened-restored-1", &user);
    desk.receives(&rings(2));
    desk.trust(&rings(2));
    let program = desk.activate().unwrap().1;
    drop(desk);
    let desk = Desk::at_home("opened-restored-2", &user);
    let id = desk.brings(FILE);
    let kept = json::object([
        ("text", text(&digest(&rings(2)))),
        ("closure", text(field(&program, "closure"))),
        ("author", text("imported")),
        ("script", text(&id)),
    ]);
    desk.host.restore(&program, &kept.canonical()).unwrap_or_else(|why| panic!("{why}"));
    desk.host.register("rings", TURN, TURN, KEY);
    assert_eq!(desk.letters(), 4);
    std::fs::write(desk.file(FILE), rings(4)).unwrap();
    refused_again(&desk.pressed(), CHANGED);
    desk.host.present();
    assert!(field(&desk.consent_for(&rings(2)), "reason").contains(CHANGED));
}

/// The name of an open script says nothing in another session.
#[test]
fn a_script_of_another_session_ends_no_consent() {
    let desk = Desk::new("opened-sessions");
    let shows = |folder: &str, source: &str| {
        desk.host.receives(folder, source);
        desk.host.came(&digest(source), "opened", "");
        desk.shown(source);
    };
    shows("opened-sessions-a", &rings(2));
    desk.trust(&rings(2));
    desk.activate().unwrap();
    desk.host.switch("opened-sessions-next", c600_shell_host::turns::Puzzle::JumbleOff);
    shows("opened-sessions-b", &rings(4));
    stays_out(&desk, NOT_AGREED);
    assert!(is_null(&desk.consent_for(&rings(2)), "reason"));
}

/// A text that somebody had sent before it was typed into the agreed script goes on by that one.
#[test]
fn a_typed_text_that_was_sent_before_goes_on_too() {
    let desk = Desk::new("opened-before");
    std::fs::write(desk.file("other.6cs"), rings(3)).unwrap();
    desk.opens("other.6cs");
    stays_out(&desk, NOT_AGREED);
    let id = desk.receives(&rings(2));
    desk.trust(&rings(2));
    desk.types(&id, &rings(3));
    desk.shows(&id);
    desk.activate().unwrap();
    assert_eq!(desk.letters(), 6);
}

/// A run that is over before the next frame does not outrun the look at its file. The wait only gives a run that began the
/// time to end.
#[test]
fn a_short_run_of_a_changed_script_gives_nothing() {
    let desk = Desk::new("opened-short");
    desk.receives(&rings(2));
    desk.trust(&rings(2));
    desk.activate().unwrap();
    std::fs::write(desk.file(FILE), rings(4)).unwrap();
    assert_eq!(status(&desk.host.invoke(ROW).0), "running");
    std::thread::sleep(Duration::from_secs(3));
    refused_run(&desk.host.ran(), CHANGED);
}

/// Nobody knows what a file has that does not read, so the script waits until it does.
#[test]
fn a_script_whose_file_cannot_be_looked_at_does_not_run() {
    let desk = Desk::new("opened-unread");
    let id = desk.receives(&rings(2));
    desk.trust(&rings(2));
    desk.activate().unwrap();
    let (file, away) = (desk.file(FILE), desk.file("away.6cs"));
    std::fs::rename(&file, &away).unwrap();
    std::fs::create_dir(&file).unwrap();
    refused_run(&desk.pressed(), "its file cannot be looked at now, and may have another text; try again");
    let sheet = field(&desk.consent_for(&rings(2)), "sheet").to_owned();
    let why = desk.agree_to(&rings(2), &sheet).unwrap_err();
    assert!(why.contains("its file cannot be looked at now"), "{why}");
    std::fs::remove_dir(&file).unwrap();
    std::fs::rename(&away, &file).unwrap();
    desk.shows(&id);
    assert_eq!(desk.letters(), 4);
}

/// A look of the window finds the other text while a run goes on. An answer that read the disk before that does not let the
/// script run again.
#[test]
fn a_run_ends_when_the_file_of_its_script_is_seen_with_another_text() {
    let desk = Desk::new("opened-running");
    let id = desk.receives(&endless());
    desk.trust(&endless());
    desk.activate().unwrap();
    assert_eq!(status(&desk.host.invoke(ROW).0), "running");
    for _ in 0..20 {
        desk.host.present();
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(field(&desk.host.programs().0, "status"), "running");
    let listed = number(&desk.call(&request("list", &[])), "number");
    std::thread::sleep(Duration::from_millis(300));
    std::fs::write(desk.file(FILE), rings(4)).unwrap();
    desk.host.document_file(&id);
    desk.host.present();
    desk.host.present();
    let ended = desk.host.programs();
    refused_run(&ended, CHANGED);
    no_job_is_left(&desk);
    desk.host.choose(&id, &rings(4), "text");
    desk.answer_of(listed).unwrap();
    stays_out(&desk, CHANGED);
    assert!(field(&desk.consent_for(&endless()), "reason").contains(CHANGED));
}

/// A consent for a script that ended is given again where the solver sees it, whatever script has the text now.
#[test]
fn an_ended_consent_for_a_script_is_given_again_from_the_list() {
    let desk = Desk::new("opened-again");
    let id = desk.receives(&rings(2));
    desk.trust(&rings(2));
    desk.activate().unwrap();
    desk.closes(&id);
    desk.withdraw(&rings(2)).unwrap();
    refused_run(&desk.pressed(), TAKEN_BACK);
    let sheet = field(&desk.consent_for(&rings(2)), "sheet").to_owned();
    desk.agree_to(&rings(2), &sheet).unwrap();
    assert_eq!(desk.letters(), 4);
    assert!(is_null(&desk.consent_for(&rings(2)), "withdrawn"));
}

/// What the solver copied by hand is theirs (BND.20), whatever becomes of the consent for the script that they copied it from:
/// its program runs on, and is activated anew.
#[test]
fn a_text_copied_by_hand_runs_on_when_the_consent_for_its_original_ends() {
    for changes in [false, true] {
        let desk = Desk::new(&format!("opened-copied-{changes}"));
        let theirs = desk.receives(&rings(2));
        desk.trust(&rings(2));
        // The program goes on by the consent, so that a change of the file ends that.
        desk.activate().unwrap();
        let mine = desk.gives("");
        desk.types(&mine, &rings(2));
        desk.activate().unwrap();
        let own = || {
            let (run, result) = desk.pressed();
            assert_eq!(field(&run, "status"), "completed", "{}", run.canonical());
            assert_eq!(field(&result, "author"), "own", "{}", result.canonical());
        };
        own();
        if changes {
            std::fs::write(desk.file(FILE), rings(4)).unwrap();
            desk.host.document_file(&theirs);
            desk.host.present();
        } else {
            desk.withdraw(&rings(2)).unwrap();
        }
        let ended = desk.consent_for(&rings(2));
        assert!(field(&ended, "reason").contains(if changes { CHANGED } else { TAKEN_BACK }), "{}", ended.canonical());
        own();
        desk.activate().unwrap();
        own();
    }
}

/// The run of such a copy does not end with the consent either.
#[test]
fn a_run_of_a_text_copied_by_hand_goes_on_after_a_withdrawal() {
    let desk = Desk::new("opened-copied-running");
    desk.receives(&endless());
    desk.trust(&endless());
    let mine = desk.gives("");
    desk.types(&mine, &endless());
    desk.activate().unwrap();
    assert_eq!(status(&desk.host.invoke(ROW).0), "running");
    desk.withdraw(&endless()).unwrap();
    for _ in 0..20 {
        desk.host.present();
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(field(&desk.host.programs().0, "status"), "running");
}

/// The library has the same bytes as another author's, and nobody agreed to them: the solver's own script runs, and what it
/// uses from the library still needs a consent.
#[test]
fn an_own_script_runs_beside_the_same_bytes_of_another_author_in_the_library() {
    let desk = Desk::new("opened-beside");
    for source in [rings(2), cycles(2)] {
        assert_eq!(field(&desk.save_from(&source, "imported").unwrap(), "origin"), "imported");
    }
    let mine = desk.gives("");
    desk.types(&mine, &rings(2));
    desk.activate().unwrap_or_else(|why| panic!("{why}"));
    assert_eq!(field(&desk.pressed().1, "author"), "own");
    let uses = desk.gives("");
    desk.types(&uses, &caller("cycles@1"));
    let why = desk.activate().unwrap_err();
    assert!(why.contains(&format!("cycles@1 cannot be used: {NOT_AGREED}")), "{why}");
}

/// The disk does not take the end of a consent at once: it holds for nothing all the same, and is written down later.
#[test]
fn an_end_that_is_not_written_down_is_written_later() {
    let desk = Desk::new("opened-unwritten");
    let user = desk.user.clone();
    let id = desk.receives(&rings(2));
    desk.trust(&rings(2));
    desk.activate().unwrap();
    let path = consent_file(&desk, &rings(2));
    let (consents, away) = (path.parent().unwrap().to_owned(), path.parent().unwrap().with_extension("away"));
    std::fs::write(desk.file(FILE), rings(4)).unwrap();
    std::fs::rename(&consents, &away).unwrap();
    std::fs::write(&consents, "no folder").unwrap();
    desk.host.document_file(&id);
    // No frame comes between the look and the activation.
    stays_out(&desk, CHANGED);
    let _ = desk.ask(&request("list", &[]));
    std::fs::remove_file(&consents).unwrap();
    std::fs::rename(&away, &consents).unwrap();
    let ended = desk.consent_for(&rings(2));
    assert!(field(&ended, "reason").contains(CHANGED), "{}", ended.canonical());
    desk.list();
    drop(desk);
    let desk = Desk::over("opened-unwritten-2", &user, false);
    assert!(field(&desk.consent_for(&rings(2)), "reason").contains(CHANGED));
}

/// What the solver writes or pastes into a script of their own is theirs (BND.18 to BND.20).
#[test]
fn a_text_that_is_pasted_by_hand_into_an_own_script_stays_the_solvers() {
    let desk = Desk::new("opened-own");
    let id = desk.gives("");
    desk.types(&id, &rings(2));
    desk.activate().unwrap();
    let (run, result) = desk.pressed();
    assert_eq!((field(&run, "status"), field(&result, "author")), ("completed", "own"), "{}", run.canonical());
    let why = desk.sheet(&rings(2)).unwrap_err();
    assert_eq!(why, "this script was not looked at: it is your own text, and nobody has to agree to it");
}

/// Before the account's folder is open the program has nothing to say who agreed to what.
#[test]
fn without_the_accounts_folder_no_text_of_another_author_runs() {
    let name = "opened-default";
    let desk = Desk::of(Host::open(name), name, &fresh(&format!("{name}-user")));
    let author = |source: &str| {
        desk.editor.set_text(source);
        assert_eq!(desk.editor.set_author(field(&desk.host.answer(), "author")), M6E_OK);
    };
    std::fs::write(desk.file("mine.6cs"), rings(2)).unwrap();
    desk.host.came(&digest(&rings(2)), "opened", "");
    author(&rings(2));
    stays_out(&desk, "your customisations are not open yet");
    let own = source("mine", "", "export command named() -> Word effects [] {\n    return word[1, 3];\n}\n");
    desk.host.came(&digest(""), "typed", "");
    desk.host.came(&digest(&own), "typed", "");
    author(&own);
    desk.activate().unwrap();
    assert_eq!(desk.word(), times(1));
}

/// What no word of a sheet covers, a text whose author nobody knows, and one that no open script has.
#[test]
fn what_nobody_can_agree_to_says_why() {
    let desk = Desk::new("opened-never");
    let clock = rings(2).replace("requires []", "requires [clock]");
    desk.receives(&clock);
    let why = desk.sheet(&clock).unwrap_err();
    assert_eq!(why, "this script was not looked at: it asks for the clock, and no word of a package covers that");
    let id = desk.gives(&rings(2));
    desk.host.came(&digest(&rings(2)), "elsewhere", "");
    assert_eq!(field(&desk.host.answer(), "author"), "unknown");
    let why = desk.sheet(&rings(2)).unwrap_err();
    assert_eq!(why, "this script was not looked at: it is not known where it came from");
    desk.closes(&id);
    let gone = "this script was not looked at: no open script has this text";
    assert_eq!(desk.sheet(&rings(2)).unwrap_err(), gone);
    assert_eq!(desk.files(), []);
}

// Never 6: more is written down than the solver was shown.

#[test]
fn agreeing_again_after_a_declined_wider_sheet_writes_what_the_list_shows() {
    let desk = Desk::new("sheet-again");
    desk.take_in(&rings(2), &["preview"]);
    desk.withdraw(&rings(2)).unwrap();
    let shown = field(&desk.consent_for(&rings(2)), "sheet").to_owned();
    let wider = desk.read_package(&package(&rings(2), &["preview", "read", "view"], &[])).unwrap();
    assert_ne!(field(&wider, "sheet"), shown);
    assert_eq!(field(wider.get("consent").unwrap(), "sheet"), shown);
    // The solver declines the wider one and agrees again in the list.
    desk.agree_to(&rings(2), &shown).unwrap();
    assert_eq!(desk.consent_for(&rings(2)).get("capabilities"), Some(&words(&["preview"])));
    // The version in the library shows the same consent.
    assert_eq!(field(&desk.consent("rings", 1), "sheet"), shown);
    let had = desk.files();
    for (other, why) in [
        (digest("another sheet"), "what it asks for is not what you were shown; look at it again"),
        (digest(&rings(2)), "what it asks for is not what you were shown; look at it again"),
    ] {
        let refused = desk.agree_to(&rings(2), &other).unwrap_err();
        assert_eq!(refused, format!("you did not agree to this text: {why}"));
    }
    assert_eq!(desk.files(), had);
    // Without a sheet there is nothing to agree to.
    for sheet in [None, Some(""), Some("sha256:"), Some("../../x")] {
        let (is, digest) = (sheet.map(|sheet| ("sheet", sheet)), digest(&rings(2)));
        let asked = request("agree", &[("digest", &*digest)].into_iter().chain(is).collect::<Vec<_>>()).canonical();
        // SAFETY: a live handle and readable bytes.
        let code = unsafe { m6h_overlay_copies(desk.host.host, asked.as_ptr(), asked.len()) };
        assert_eq!(code, M6H_E_INVALID_ARGUMENT, "{asked}");
    }
    desk.agree_to(&rings(2), field(&wider, "sheet")).unwrap();
    assert_eq!(desk.consent_for(&rings(2)).get("capabilities"), Some(&words(&["preview", "read", "view"])));
}

// Never 2: a package becomes the solver's own.

#[test]
fn a_package_stays_another_authors() {
    let desk = Desk::new("packages-class");
    desk.take_in(&rings(2), &["preview"]);
    assert_eq!(field(&desk.version("rings", 1), "origin"), "imported");
    let version = desk.version("rings", 1);
    desk.ask(&request("text", &[("module", "rings@1"), ("digest", field(&version, "digest"))])).unwrap();
    // However its text comes into a script, the program knows whose it is.
    for route in ["opened", "typed"] {
        desk.host.came(&digest(&rings(2)), route, "");
        assert_eq!(field(&desk.host.answer(), "author"), "imported", "{route}");
    }
    let changed = rings(2).replace("module rings", "module mine");
    desk.host.came(&digest(&changed), "typed", "");
    assert_eq!(field(&desk.host.answer(), "author"), "imported");
}

#[test]
fn a_package_takes_no_name_of_an_own_module() {
    let desk = Desk::new("packages-name");
    desk.save(&rings(1)).unwrap();
    let had = desk.files();
    let why = desk.read_package(&package(&rings(2), &["preview"], &[])).unwrap_err();
    assert_eq!(why, "this package was not read: rings is the name of a module of your own, and no package takes it");
    // Nor when the solver's came between the sheet and the consent.
    let two = rings(2).replace("module rings", "module two");
    desk.read_package(&package(&two, &["preview"], &[])).unwrap();
    desk.save(&rings(1).replace("module rings", "module two")).unwrap();
    let had_two = desk.files();
    let why = desk.agree(&two).unwrap_err();
    assert!(why.contains("two is the name of a module of your own"), "{why}");
    assert_eq!(desk.files(), had_two);
    assert_ne!(had, had_two);
    // A copy of a shipped module is the solver's own as well.
    let copy = desk.ask(&request("copy", &[("module", "words")])).unwrap();
    let of = |key| text(field(&copy, key));
    let tool = json::object([("replaces", text("words")), ("module", of("module")), ("digest", of("digest"))]);
    let (tool, mut id) = (json::object([("tool", tool)]).canonical(), 0);
    // SAFETY: a live handle, readable bytes and a writable number.
    unsafe {
        desk.host.ok(m6h_overlay_preview(desk.host.host, tool.as_ptr(), tool.len(), &mut id), "preview");
        desk.host.ok(m6h_overlay_commit(desk.host.host, id), "commit");
    }
    let named = rings(2).replace("module rings", &format!("module {}", field(&copy, "module")));
    let why = desk.read_package(&package(&named, &["preview"], &[])).unwrap_err();
    assert!(why.ends_with(" is the name of a module of your own, and no package takes it"), "{why}");
}

/// The same bytes that the solver's own script has are no own module once they came as a package.
#[test]
fn an_own_script_with_the_text_of_a_package_is_saved_as_the_package() {
    let desk = Desk::new("packages-same");
    let id = desk.write("mine", &rings(2), "typed");
    desk.take_in(&rings(2), &["preview"]);
    let saved = desk.ask(&request("save", &[("text", &rings(2))])).unwrap();
    assert_eq!(field(&saved, "origin"), "imported", "{}", saved.canonical());
    desk.end(&id);
}

// Never 4: a run goes on after its consent was taken back.

#[test]
fn a_withdrawal_ends_the_run_of_the_package() {
    for name in ["rings", "mine"] {
        let desk = Desk::new(&format!("packages-running-{name}"));
        desk.take_in(&endless(), &[]);
        if name == "rings" {
            desk.open(&endless()).unwrap();
        } else {
            // Through the solver's own script.
            let body = "export command named() -> Nat effects [] {\n    return c.turn();\n}\n";
            desk.install(&source("mine", "import c \"rings@1\";\n", body));
        }
        let row = if name == "rings" { ROW } else { NAMED };
        assert_eq!(status(&desk.host.invoke(row).0), "running");
        for _ in 0..20 {
            desk.host.present();
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(field(&desk.host.programs().0, "status"), "running");
        // Another window holds the folder, so nothing is written yet: the run ends all the same, within the next frame.
        let lock = Path::new(&desk.user).join("overlay.lock");
        let lock = std::fs::File::options().create(true).truncate(false).write(true).open(lock).unwrap();
        lock.lock().unwrap();
        let asked = number(&desk.call(&request("withdraw", &[("digest", &digest(&endless()))])), "number");
        desk.host.present();
        let ended = desk.host.programs();
        assert_eq!(field(&ended.0, "status"), "failed", "{name}: {}", ended.0.canonical());
        refused_run(&ended, TAKEN_BACK);
        no_job_is_left(&desk);
        // Nor does another one begin while the disk still has the consent.
        let (run, _) = desk.host.invoke(row);
        assert_eq!(status(&run), "running");
        refused_run(&desk.host.ran(), TAKEN_BACK);
        // And no other script may import it.
        assert!(desk.check(&caller("rings@1")).unwrap_err().contains(TAKEN_BACK), "{name}");
        lock.unlock().unwrap();
        let answer = desk.answer_of(asked).unwrap();
        assert_eq!(rows(&answer, "told"), [], "{name}");
        assert!(!is_null(&desk.consent("rings", 1), "withdrawn"), "{name}");
    }
}

/// The job is over once the run's thread is, which was told to stop. It failed for the consent, and nobody stopped it.
fn no_job_is_left(desk: &Desk) {
    let jobs = || desk.host.jobs().get("jobs").and_then(Value::as_array).map(<[Value]>::len);
    for _ in 0..5_000 {
        if jobs() == Some(0) {
            let receipt = desk.host.receipt();
            let ended = (field(&receipt, "status"), field(&receipt, "code"));
            assert_eq!(ended, ("failed", "LG3:capability.not_granted"), "{}", receipt.canonical());
            return;
        }
        std::thread::sleep(Duration::from_millis(1));
        // SAFETY: a live handle.
        desk.host.ok(unsafe { m6h_pump(desk.host.host) }, "pump");
    }
    panic!("the run goes on: {}", desk.host.jobs().canonical())
}

/// A run at a limit of its own waits, and a press of the solver gives it one more share. After the withdrawal none does.
#[test]
fn a_withdrawal_ends_a_run_that_stands_at_its_limit() {
    let desk = Desk::new("packages-standing");
    let body =
        "export command turn() -> Nat effects [] {\n    return repeat(4000000000, 0, fn(s: Nat) -> Nat { return \
                exact_add(s, 1); });\n}\n";
    let counts = source("rings", "", body);
    desk.take_in(&counts, &[]);
    desk.open(&counts).unwrap();
    let (receipt, job) = desk.host.invoke(ROW);
    assert_eq!(status(&receipt), "running");
    let mut run = Value::Null;
    for _ in 0..12_000 {
        desk.host.present();
        run = desk.host.programs().0;
        if !is_null(&run, "stands") {
            break;
        }
        assert_eq!(field(&run, "status"), "running", "{}", run.canonical());
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(!is_null(&run, "stands"), "{}", run.canonical());
    let asked = number(&desk.call(&request("withdraw", &[("digest", &digest(&counts))])), "number");
    desk.host.present();
    let ended = desk.host.programs();
    refused_run(&ended, TAKEN_BACK);
    assert!(is_null(&ended.0, "stands"), "{}", ended.0.canonical());
    // SAFETY: a live handle.
    assert_ne!(unsafe { m6h_run_share(desk.host.host, job, 1) }, M6H_OK);
    no_job_is_left(&desk);
    let ended = desk.host.programs();
    refused_run(&ended, TAKEN_BACK);
    assert_eq!(ended.0.get("shares").map(|shares| number(shares, "steps")), Some(0), "{}", ended.0.canonical());
    desk.answer_of(asked).unwrap();
}

/// The disk does not take the withdrawal: the solver is told, and the package is stopped until the program ends.
#[test]
fn a_withdrawal_that_is_not_written_down_holds_until_the_end_of_the_program() {
    let desk = Desk::new("packages-unwritten");
    desk.take_in(&rings(2), &["preview"]);
    desk.open(&rings(2)).unwrap();
    let had = desk.files();
    let lock = Path::new(&desk.user).join("overlay.lock");
    let lock = std::fs::File::options().create(true).truncate(false).write(true).open(lock).unwrap();
    lock.lock().unwrap();
    let why = desk.withdraw(&rings(2)).unwrap_err();
    assert!(why.starts_with("your consent was not taken back: "), "{why}");
    assert!(
        why.ends_with("; the text is stopped until the program ends, and may run again after that; try again"),
        "{why}"
    );
    lock.unlock().unwrap();
    assert_eq!(desk.files(), had);
    // Also after the list has read the disk, where the consent still stands.
    desk.list();
    refused_run(&desk.pressed(), TAKEN_BACK);
    assert!(field(&desk.version("rings", 1), "reason").contains(TAKEN_BACK));
    desk.withdraw(&rings(2)).unwrap();
    desk.agree(&rings(2)).unwrap();
    assert_eq!(field(&desk.pressed().0, "status"), "completed");
}

// Never 7: a consent promises what a solve then withholds, or a drawing of another author shows something of the state.

/// A read of the journal, which is of the state of the solve.
const JOURNAL: &str =
    "length(read_snapshot<record { entries: List<record { event: Text, exit: Text, kind: Text, letters: Nat, \
                       solved: Bool }>, next: Text }>(\"journal\", record { cursor = \"\", from = \"\", limit = 8 \
                       }).entries)";

/// The command `name` with the effects `effects` and the result `returns`.
fn command(name: &str, effects: &str, returns: &str, body: &str) -> String {
    format!("export command {name} -> {returns} effects [{effects}] {{\n    return {body};\n}}\n\n")
}

/// A publication of one row with the number `n`.
fn drawn(n: &str) -> String {
    format!(
        "publish_view(record {{\n        cuts = list<Nat>(), edges = list<List<Nat>>(), ink = list<Text>(), kind = \"none\", \
         label = \"\", layout = \"table\", link = \"\", radii = list<Nat>(), rows = list<record {{ n: Nat }}>(record {{ n = \
         {n} }}), size = \"\", status = \"\", v = 1, value = \"\", x = \"\", y = \"\"\n    }})"
    )
}

const READS: &str = "It reads the state of your solve, so in a solve it shows nothing.";
const NO_PREVIEW: &str = "In a solve it prepares no preview.";
const NO_INPUTS: &str = "It needs inputs, and only a script of your own gets them.";

impl Desk {
    /// The drawing that the panel shows, or null.
    fn drawing(&self) -> Value {
        // SAFETY: a live handle.
        self.host.ok(unsafe { m6h_own_view_read(self.host.host) }, "read");
        self.host.answer().get("drawing").expect("`drawing`").clone()
    }
}

/// The name of an entry, whether it reads the state, and what a solve withholds of it.
type Line = (String, bool, Option<String>);

/// What a sheet says of a solve: of each entry its name, whether it reads the state and what a solve withholds of it, and the
/// same of the whole.
fn in_a_solve(sheet: &Value) -> (Vec<Line>, Option<String>) {
    let line = |of: &Value| of.get("in_a_solve").expect("`in_a_solve`").as_str().map(str::to_owned);
    let reads = |of: &Value| of.get("reads_state") == Some(&Value::Bool(true));
    let all = rows(sheet, "entries");
    (all.iter().map(|one| (field(one, "name").to_owned(), reads(one), line(one))).collect(), line(sheet))
}

/// The sheet of a package and that of an opened script say of each entry what a solve withholds of it, and the run keeps to it:
/// what reads nothing of the state is shown, and of what reads it nothing is.
#[test]
fn a_sheet_says_what_a_solve_withholds_and_the_run_keeps_to_it() {
    let none = |name: &str| -> Line { (name.to_owned(), false, None) };
    let some = |name: &str, reads: bool, why: &str| (name.to_owned(), reads, Some(why.to_owned()));
    let whole = |entry: &str| Some(format!("In a solve none of it runs as a script, because of its entry {entry}."));
    // A read of what is the same in every solve is none of the state.
    let fixed = "length(read_snapshot<List<record { orbit: Int, pieces: List<Nat> }>>(\"orbits\", list<Int>(0)))";
    let (two, count) = (command("turn()", "", "Nat", "2"), command("count()", "snapshot", "Nat", JOURNAL));
    let seen = command("seen()", "snapshot, view", "Unit", &drawn(JOURNAL));
    let offers = "export command gives() -> Text effects [preview] {\n    let r = propose(word[1, 3], \
                  target(\"operation.preview\"));\n    return receipt_id(r);\n}\n";
    let twice = "export fn twice(n: Nat) -> Nat effects [] {\n    return exact_add(n, n);\n}\n";
    let cases = [
        ("value", two.clone() + &count + twice, vec![none("turn"), some("count", true, READS), none("twice")], None),
        ("fixed", command("turn()", "snapshot", "Nat", fixed), vec![none("turn")], None),
        ("reads", command("turn()", "snapshot", "Nat", JOURNAL), vec![some("turn", true, READS)], None),
        ("word", command("turn()", "", "Word", "word[1, 3]"), vec![some("turn", false, NO_PREVIEW)], None),
        ("input", command("turn(n: Nat)", "", "Nat", "n"), vec![some("turn", false, NO_INPUTS)], None),
        ("draws", command("turn()", "view", "Unit", &drawn("1")), vec![none("turn")], None),
        ("seen", two.clone() + &seen, vec![none("turn"), some("seen", true, READS)], whole("seen")),
        ("gives", two + offers, vec![none("turn"), some("gives", false, NO_PREVIEW)], whole("gives")),
    ];
    for (name, body, entries, all) in cases {
        let desk = Desk::new(&format!("packages-solve-{name}"));
        let source = source("rings", "", &body);
        let said = (entries, all);
        let id = desk.receives(&source);
        assert_eq!(in_a_solve(&desk.sheet(&source).unwrap()), said, "{name}, the script");
        desk.closes(&id);
        assert_eq!(in_a_solve(&desk.read_package(&package(&source, &["preview", "read", "view"], &[])).unwrap()), said);
        desk.agree(&source).unwrap_or_else(|why| panic!("{name}: {why}"));
        let opened = desk.open(&source);
        assert_eq!(opened.is_err(), said.1.is_some(), "{name}: {opened:?}");
        if said.1.is_some() {
            continue;
        }
        let (run, result) = desk.pressed();
        let withheld = matches!(said.0[0].2.as_deref(), Some(READS | NO_INPUTS));
        assert_eq!(field(&run, "status"), if withheld { "failed" } else { "completed" }, "{name}: {}", run.canonical());
        assert_eq!(result == Value::Null, withheld, "{name}: {}", result.canonical());
        assert_eq!(desk.host.preview().get("preview"), Some(&Value::Null), "{name}");
        assert_eq!(desk.drawing() != Value::Null, name == "draws", "{name}");
    }
}

/// Where the solver agrees in the list of the modules, it says the same of a version that they did not agree to yet.
#[test]
fn the_list_says_what_a_solve_withholds_of_a_version() {
    let desk = Desk::new("packages-solve-list");
    let source = reads_too(2);
    desk.save_from(&source, "imported").unwrap();
    let consent = desk.consent("rings", 1);
    let said = vec![
        ("turn".to_owned(), false, Some(NO_PREVIEW.to_owned())),
        ("count".to_owned(), true, Some(READS.to_owned())),
    ];
    assert_eq!(in_a_solve(&consent), (said, None));
    assert_eq!(rows(&rows(&consent, "entries")[1], "asks"), [text("read")]);
}

/// A drawing that reads nothing of the state is shown after the consent, with the class of its author, and a run without the
/// consent takes it away.
#[test]
fn a_drawing_of_another_author_is_shown_by_a_consent_only() {
    let desk = Desk::new("packages-drawing");
    let draws = source("rings", "", &command("turn()", "view", "Unit", &drawn("1")));
    let why = desk.open(&draws).unwrap_err();
    assert!(why.contains(NOT_AGREED), "{why}");
    assert_eq!(desk.drawing(), Value::Null);
    desk.take_in(&draws, &["canvas"]);
    desk.open(&draws).unwrap();
    let (run, _) = desk.pressed();
    assert_eq!((field(&run, "status"), field(&run, "view")), ("completed", "drawn"), "{}", run.canonical());
    assert_ne!(desk.drawing(), Value::Null);
    desk.withdraw(&draws).unwrap();
    refused_again(&desk.pressed(), TAKEN_BACK);
    assert_eq!(desk.drawing(), Value::Null);
}

/// The solver's own script that draws by a module of another author draws by the consent for that, and shows nothing of what the
/// module reads.
#[test]
fn an_own_script_draws_with_a_module_of_another_author() {
    let desk = Desk::new("packages-drawing-by-own");
    let fixed = source("fixed", "", "export fn many() -> Nat effects [] {\n    return 7;\n}\n");
    let reads =
        source("reads", "", &format!("export fn many() -> Nat effects [snapshot] {{\n    return {JOURNAL};\n}}\n"));
    let by = |module: &str, effects: &str| {
        let draws = command("turn()", effects, "Unit", &drawn("other.many()"));
        source("near", &format!("import other \"{module}@1\";\n"), &draws)
    };
    desk.take_in(&fixed, &[]);
    desk.take_in(&reads, &["read"]);
    desk.install(&by("fixed", "view"));
    let (run, _) = desk.pressed();
    assert_eq!((field(&run, "status"), field(&run, "view")), ("completed", "drawn"), "{}", run.canonical());
    assert_ne!(desk.drawing(), Value::Null);
    let why = desk.check(&by("reads", "snapshot, view")).unwrap_err();
    assert!(why.contains("that read the state publishes nothing in a solving session"), "{why}");
}

/// No call of a frame waits: what a package needs of the disk is done beside it.
#[test]
fn a_package_waits_beside_the_frame() {
    let desk = Desk::new("packages-frames");
    desk.take_in(&rings(2), &["preview"]);
    let next = package(&rings(3), &["preview"], &[]);
    let sheet = field(&desk.read_package(&next).unwrap(), "sheet").to_owned();
    let lock = Path::new(&desk.user).join("overlay.lock");
    let lock = std::fs::File::options().create(true).truncate(false).write(true).open(lock).unwrap();
    lock.lock().unwrap();
    let start = std::time::Instant::now();
    let asked = [
        request("package", &[("text", &next)]),
        request("agree", &[("digest", &digest(&rings(3))), ("sheet", &sheet)]),
        request("withdraw", &[("digest", &digest(&rings(2)))]),
    ]
    .map(|request| number(&desk.call(&request), "number"));
    assert!(start.elapsed() < Duration::from_secs(1), "{:?}", start.elapsed());
    lock.unlock().unwrap();
    assert!(desk.answer_of(asked[0]).is_ok());
    assert_eq!(number(&desk.answer_of(asked[1]).unwrap(), "number"), 2);
    assert!(desk.answer_of(asked[2]).is_ok());
    assert!(desk.check(&caller("rings@1")).unwrap_err().contains(TAKEN_BACK));
}

// A stage of another author in the solver's own view: it is drawn as a program runs, by a consent for its text only.

const STAGE_FILE: &str = "cap_shells.6cs";

impl Desk {
    /// Asks for the stage `source` and waits for its answer: the state and the sentence of `slot`.
    fn draws(&self, source: &str, slot: &str) -> (String, String) {
        self.host.ask_stage(STAGE_FILE, source);
        said(&self.host.staged(), slot)
    }
}

/// What the answer `stages` says in `slot`.
fn said(stages: &Value, slot: &str) -> (String, String) {
    let told = stages.get(slot).unwrap_or_else(|| panic!("no {slot}"));
    assert!(*told != Value::Null, "{}", stages.canonical());
    (field(told, "state").to_owned(), field(told, "text").to_owned())
}

/// The state with the sentence for a stage that does not run because of `why`.
fn stays_undrawn(desk: &Desk, source: &str, why: &str) {
    let (state, told) = desk.draws(source, "asked");
    assert_eq!(state, "refused", "{told}");
    assert!(told.starts_with(&format!("{STAGE_FILE} does not run: {why}")), "{told}");
    assert_eq!(desk.host.drawn_stages(), (0, 0), "{told}");
}

#[test]
fn a_stage_of_another_author_is_drawn_only_while_a_consent_for_it_holds() {
    let desk = Desk::new("stage-consent");
    desk.host.open_stages();
    let id = desk.receives(STAGE);
    stays_undrawn(&desk, STAGE, NOT_AGREED);
    desk.trust(STAGE);
    assert_eq!(desk.draws(STAGE, "view").0, "waiting");
    assert_eq!(desk.host.drawn_stages(), (1, 1));
    // A withdrawal takes it out with the next look, and the built-in picture is back.
    desk.withdraw(STAGE).unwrap();
    let stages = desk.host.stages();
    let (state, told) = said(&stages, "view");
    assert_eq!((state.as_str(), stages.get("vertex")), ("refused", Some(&Value::Null)), "{told}");
    assert!(told.contains(TAKEN_BACK) && told.ends_with(" The built-in picture is back."), "{told}");
    assert_eq!(desk.host.drawn_stages(), (0, 0));
    stays_undrawn(&desk, STAGE, TAKEN_BACK);
    // It is given again and drawn again: nothing was wrong with the stage.
    desk.agree(STAGE).unwrap();
    assert_eq!(desk.draws(STAGE, "view").0, "waiting");
    // Another text in the script's file ends it too.
    std::fs::write(desk.file(FILE), format!("{STAGE}\n")).unwrap();
    desk.host.document_file(&id);
    desk.host.present();
    assert!(said(&desk.host.stages(), "view").1.contains(CHANGED));
    assert_eq!(desk.host.drawn_stages(), (0, 0));
    stays_undrawn(&desk, STAGE, CHANGED);
}

/// The consent ends while the stage is compiled, or another window ended it, or the file has another text that nobody has seen
/// yet: nothing of it comes into the view.
#[test]
fn a_consent_that_ends_before_the_stage_is_drawn_ends_the_stage() {
    let desk = Desk::new("stage-late");
    desk.host.open_stages();
    desk.receives(STAGE);
    desk.trust(STAGE);
    desk.host.compiles_slowly(1_000);
    desk.host.ask_stage(STAGE_FILE, STAGE);
    for _ in 0..20_000 {
        if said(&desk.host.stages(), "asked").0 == "compiling" {
            break;
        }
        std::thread::sleep(Duration::from_millis(1));
    }
    desk.withdraw(STAGE).unwrap();
    let (state, told) = said(&desk.host.stages(), "asked");
    assert!(state == "refused" && told.contains(TAKEN_BACK), "{state}: {told}");
    desk.host.compiles_slowly(0);
    for _ in 0..5 {
        desk.host.stages();
    }
    assert_eq!(desk.host.drawn_stages(), (0, 0));
    desk.agree(STAGE).unwrap();
    std::fs::write(desk.file(FILE), format!("{STAGE}\n")).unwrap();
    stays_undrawn(&desk, STAGE, CHANGED);
}

#[test]
fn a_stage_whose_consent_another_window_took_back_is_not_drawn() {
    let desk = Desk::new("stage-window");
    desk.host.open_stages();
    desk.receives(STAGE);
    desk.trust(STAGE);
    let other = Desk::over("stage-window-2", &desk.user, false);
    other.withdraw(STAGE).unwrap();
    stays_undrawn(&desk, STAGE, TAKEN_BACK);
}

/// A stage that the solver typed or copied by hand is theirs, and is drawn whatever became of the consent for the same bytes.
#[test]
fn an_own_stage_needs_no_consent() {
    let desk = Desk::new("stage-own");
    desk.host.open_stages();
    desk.receives(STAGE);
    desk.trust(STAGE);
    desk.withdraw(STAGE).unwrap();
    let mine = desk.gives("");
    desk.types(&mine, STAGE);
    assert_eq!(desk.draws(STAGE, "view").0, "waiting");
    assert_eq!(desk.host.drawn_stages(), (1, 1));
    let why = desk.sheet(STAGE).unwrap_err();
    assert_eq!(why, "this script was not looked at: it is your own text, and nobody has to agree to it");
}

/// The sheet of a stage names it as one, and what the own view does not take nobody can agree to.
#[test]
fn the_sheet_of_a_stage_says_what_it_is() {
    let desk = Desk::new("stage-sheet");
    let id = desk.receives(STAGE);
    let sheet = desk.sheet(STAGE).unwrap();
    assert_eq!((field(&sheet, "module"), rows(&sheet, "capabilities")), ("cap_shells", Vec::new()));
    let [entry] = &rows(&sheet, "entries")[..] else { panic!("{}", sheet.canonical()) };
    assert_eq!((field(entry, "name"), field(entry, "kind"), rows(entry, "asks")), ("main", "stage", Vec::new()));
    desk.closes(&id);
    let costly = STAGE.replacen("ops 38", "ops 1", 1);
    desk.receives(&costly);
    let why = desk.sheet(&costly).unwrap_err();
    assert!(why.starts_with("this script was not looked at: your own view does not take it: "), "{why}");
}

// A practice copy, which has an archive of its own (wiring round 2, W4).

/// Opens a practice copy of the open solve: what leads back.
fn practises(desk: &Desk) -> Value {
    let args = [("session", text(&fresh(&format!("{}-copy", desk.name)))), ("confirm", Value::Bool(true))];
    let copy = desk.host.solve("session.practice", json::object(args));
    let Some(Value::Object(mut back)) = copy.get("practice").cloned() else { panic!("{}", copy.canonical()) };
    back.insert("confirm".to_owned(), Value::Bool(true));
    Value::Object(back)
}

fn goes_back(desk: &Desk, back: Value) {
    desk.host.solve("session.practice", back);
}

/// Never 8, both ways.
#[test]
fn a_practice_copy_has_the_library_and_the_consents_and_keeps_its_own_changes() {
    let desk = Desk::at_home("packages-copy", &fresh("packages-copy-user"));
    desk.take_in(&rings(2), &["preview"]);
    desk.save(&cycles(2)).unwrap();
    let had = desk.files();
    let back = practises(&desk);
    desk.install(&caller("cycles@1"));
    assert_eq!(desk.word(), times(2));
    desk.open(&rings(2)).unwrap();
    assert_eq!(desk.letters(), 4);
    // The copy's own: another version, another consent, and the end of the one that came.
    desk.save(&cycles(3)).unwrap();
    desk.install(&caller("cycles@2"));
    assert_eq!(desk.word(), times(3));
    desk.take_in(&rings(3), &["preview"]);
    desk.open(&rings(3)).unwrap();
    assert_eq!(desk.letters(), 6);
    desk.withdraw(&rings(2)).unwrap();
    assert!(desk.open(&rings(2)).unwrap_err().contains(TAKEN_BACK));
    assert!(desk.files() == had, "the account has a change of the copy");

    goes_back(&desk, back);
    desk.open(&rings(2)).unwrap();
    assert_eq!(desk.letters(), 4);
    assert!(desk.open(&rings(3)).unwrap_err().contains(NOT_AGREED));
    assert!(desk.check(&caller("cycles@2")).is_err(), "a version of the copy is in the solve");
    desk.install(&caller("cycles@1"));
    assert_eq!(desk.word(), times(2));
    assert!(desk.files() == had, "the account has a change of the copy");
}

/// Never 8: what was asked for in the one and is answered in the other.
#[test]
fn an_answer_that_comes_after_the_change_is_for_the_archive_that_was_asked() {
    let desk = Desk::at_home("packages-copy-late", &fresh("packages-copy-late-user"));
    let back = practises(&desk);
    let sheet = desk.read_package(&package(&rings(2), &["preview"], &[])).unwrap();
    let asked =
        desk.call(&request("agree", &[("digest", &digest(&rings(2))), ("sheet", field(&sheet, "sheet"))]));
    goes_back(&desk, back);
    assert_eq!(desk.answer_of(number(&asked, "number")).unwrap().get("agreed"), Some(&Value::Bool(true)));
    assert!(desk.open(&rings(2)).unwrap_err().contains(NOT_AGREED), "a consent of the copy is in force in the solve");

    // The other way: the consent ends in the solve, and the copy is asked for before anybody heard of it.
    desk.take_in(&rings(3), &["preview"]);
    desk.take_in(&rings(4), &["preview"]);
    let asked = desk.call(&request("withdraw", &[("digest", &digest(&rings(3)))]));
    let back = practises(&desk);
    assert!(desk.open(&rings(3)).unwrap_err().contains(TAKEN_BACK));
    desk.open(&rings(4)).unwrap();
    assert_eq!(desk.letters(), 8);
    desk.answer_of(number(&asked, "number")).unwrap();
    assert!(desk.open(&rings(3)).unwrap_err().contains(TAKEN_BACK));
    desk.open(&rings(4)).unwrap();
    goes_back(&desk, back);
    assert!(desk.open(&rings(3)).unwrap_err().contains(TAKEN_BACK));
    desk.open(&rings(4)).unwrap();
}
