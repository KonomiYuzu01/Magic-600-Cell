//! Packages of other authors (P7-H2, second part; ADR-D01.32), headless and through the C interfaces: what the sheet shows of a
//! file, what the solver's consent lets run, and what a consent that was taken back stops. Every frame is a fake core's and
//! every key synthetic, so none of this is Windows, input or GPU evidence.
//!
//! What must never happen, each with its tests below:
//!
//! 1. an entry of a package runs without a consent for exactly its bytes: before one, after a restart, in safe mode, through an
//!    import, by a key, or with a consent whose file is cut or damaged;
//! 2. a package becomes the solver's own;
//! 3. a refusal has changed something, or reading a package has;
//! 4. a run goes on after its consent was taken back.

mod driver;

use std::path::{Path, PathBuf};
use std::time::Duration;

use c600_digest::sha256_hex;
use c600_kernel::json::{self, Value};
use c600_shell_host::overlay::{m6h_overlay_commit, m6h_overlay_copies, m6h_overlay_open, m6h_overlay_preview};
use c600_shell_host::own_views::m6h_own_view_read;
use c600_shell_host::programs::m6h_run_share;
use c600_shell_host::*;
use driver::desk::*;
use driver::*;

const NOT_AGREED: &str = "another author wrote it, and you have not agreed to it";
const TAKEN_BACK: &str = "another author wrote it, and you took your consent back";
const ROW: &str = "tool.rings.turn";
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
fn refused_run((run, result): &(Value, Value), why: &str) {
    assert_eq!(field(run, "status"), "failed", "{}", run.canonical());
    assert_eq!(field(run, "code"), "LG3:capability.not_granted", "{}", run.canonical());
    assert!(field(run, "detail").contains(why), "{}", run.canonical());
    assert_eq!(result, &Value::Null, "{}", result.canonical());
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
        assert_eq!(why, "there is no package with this digest to agree to; read its file first");
        assert_eq!(desk.withdraw(of).unwrap_err(), "you never agreed to this package");
    }
    for no_digest in ["../../x", "", "sha256:", &digest(&good)[1..], &digest(&good).to_uppercase()] {
        for what in ["agree", "withdraw"] {
            let request = request(what, &[("digest", no_digest)]).canonical();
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
    desk.read_package(&package(&rings(2), &["preview"], &[])).unwrap();
    let ask = |what: &str| number(&desk.call(&request(what, &[("digest", &digest(&rings(2)))])), "number");
    let (agreed, withdrawn) = (ask("agree"), ask("withdraw"));
    assert_eq!(desk.answer_of(agreed).unwrap().get("agreed"), Some(&Value::Bool(true)));
    assert!(desk.open(&rings(2)).unwrap_err().contains(TAKEN_BACK));
    desk.answer_of(withdrawn).unwrap();
    assert!(desk.open(&rings(2)).unwrap_err().contains(TAKEN_BACK));
    // A withdrawal of what the solver never agreed to stops nothing, whoever wrote it.
    let own = cycles(2);
    desk.save(&own).unwrap();
    for what in ["withdraw", "agree", "withdraw"] {
        assert!(desk.ask(&request(what, &[("digest", &digest(&own))])).is_err(), "{what}");
    }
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
    desk.agree(&rings(2)).unwrap();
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
    assert!(why.contains("you did not agree that it asks for preview; read its file again"), "{why}");
    desk.take_in(&rings(2), &["preview"]);
    desk.open(&rings(2)).unwrap();
    assert_eq!(field(&desk.pressed().0, "status"), "completed");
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
        why.ends_with("; the package is stopped until the program ends, and may run again after that; try again"),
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

/// A consent opens nothing that the class of the text does not: only the solver's own script draws.
#[test]
fn a_consent_gives_a_package_no_right_that_its_class_has_not() {
    let desk = Desk::new("packages-drawing");
    let body = "export command turn() -> Unit effects [view] {\n    return publish_view(record {\n        cuts = list<Nat>(), edges = \
                list<List<Nat>>(), ink = list<Text>(), kind = \"none\", label = \"\", layout = \"table\", link = \"\", radii = \
                list<Nat>(), rows = list<record { n: Nat }>(record { n = 1 }), size = \"\", status = \"\", v = 1, value = \"\", x \
                = \"\", y = \"\"\n    });\n}\n";
    let draws = source("rings", "", body);
    desk.take_in(&draws, &["canvas"]);
    desk.open(&draws).unwrap();
    let (run, _) = desk.pressed();
    assert_eq!((field(&run, "status"), field(&run, "view")), ("failed", "none"), "{}", run.canonical());
    assert!(field(&run, "detail").contains("a script of class `imported` draws nothing"), "{}", run.canonical());
    // SAFETY: a live handle.
    desk.host.ok(unsafe { m6h_own_view_read(desk.host.host) }, "read");
    assert!(is_null(&desk.host.answer(), "drawing"));
}

/// No call of a frame waits: what a package needs of the disk is done beside it.
#[test]
fn a_package_waits_beside_the_frame() {
    let desk = Desk::new("packages-frames");
    desk.take_in(&rings(2), &["preview"]);
    let lock = Path::new(&desk.user).join("overlay.lock");
    let lock = std::fs::File::options().create(true).truncate(false).write(true).open(lock).unwrap();
    lock.lock().unwrap();
    let start = std::time::Instant::now();
    let asked = [
        request("package", &[("text", &package(&rings(3), &["preview"], &[]))]),
        request("agree", &[("digest", &digest(&rings(3)))]),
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
