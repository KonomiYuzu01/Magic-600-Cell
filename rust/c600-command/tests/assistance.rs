//! LP6 B3: labels and `AssistanceSummary` (BND.35; OV-5's labels) through `c600_command::assistance`.
//!
//! Blocks are built with `c600-run`'s host-side builders, as a host builds them; expected values come from the
//! clauses and from this file's own inputs, never from the module under test.
//!
//! Evidence kind: source. One run covers one platform; nothing here is Windows/DirectX evidence.

use std::collections::{BTreeMap, BTreeSet};

use c600_command::assistance::{
    label, refused, summary, summary_under, JournalRow, RunInput, ADMITTED_CLASS, SOLVER_PICK,
};
use c600_command::Table;
use c600_digest::{sha256, sha256_hex};
use c600_kernel::json::{self, Value};
use c600_run::provenance::{self, Author, Json, Pin, Producer, Profile};

const POLICY: &str = "f61457a29f54f4e23bacc70b1d2bc1bf915596ec1fa97b0d93331ef1ed1b8866";

fn contract() -> Pin {
    Pin::of("fixture-1", b"p3 fixture capability contract 1\n")
}

fn program(author: Author, profile: Profile, entry: &str, parts: &[[u8; 32]]) -> Vec<u8> {
    let producer = Producer {
        contract: contract(),
        checker: None,
        author,
        module: sha256(b"module m\n"),
        entry: entry.into(),
        profile,
    };
    provenance::canonical(&provenance::program(&producer, false, parts))
}

fn manual() -> Vec<u8> {
    provenance::canonical(&provenance::manual(&contract()))
}

fn imported_macro() -> Vec<u8> {
    provenance::canonical(&provenance::import(&contract(), b"[{\"kind\":\"word\",\"moves\":[1,-1]}]"))
}

/// A word the solver picked: `own` and `manual` (BND.23) with `parts` and a non-null `pick`.
fn picked(parts: &[[u8; 32]]) -> Vec<u8> {
    let Json::Object(mut block) = provenance::manual(&contract()) else { panic!("an object") };
    block.insert("parts".into(), Json::List(parts.iter().map(|d| provenance::digest_ref("content", d)).collect()));
    let content = provenance::digest_ref("content", &[5; 32]);
    let reference =
        Json::object([("format", Json::text("c600-pick")), ("version", Json::Int(1)), ("content", content.clone())]);
    block.insert("pick".into(), Json::object([("record", reference), ("chosen", content)]));
    provenance::canonical(&Json::Object(block))
}

fn kept(blocks: &[&[u8]]) -> BTreeMap<String, String> {
    blocks.iter().map(|b| (sha256_hex(b), String::from_utf8(b.to_vec()).unwrap())).collect()
}

fn read(bytes: &[u8]) -> Value {
    assert_eq!(bytes.last(), Some(&b'\n'), "one terminal line feed");
    let value = json::parse(bytes).expect("the summary is JSON");
    assert_eq!(format!("{}\n", value.canonical()).as_bytes(), bytes, "canonical bytes");
    value
}

fn text<'a>(value: &'a Value, key: &str) -> &'a str {
    value.get(key).and_then(Value::as_str).unwrap_or_else(|| panic!("no text `{key}`"))
}

fn list(value: &Value, key: &str) -> Vec<String> {
    let items = value.get(key).and_then(Value::as_array).unwrap_or_else(|| panic!("no list `{key}`"));
    items.iter().map(|item| item.as_str().expect("text").to_string()).collect()
}

/// The `commits` row whose producer is `producer` and whose author is `author`, with no declassifier use, or with
/// `unknown` for an unreadable block.
fn commit<'a>(summary: &'a Value, author: &str, producer: &str) -> &'a Value {
    let rows = summary.get("commits").and_then(Value::as_array).expect("commits");
    let mut found =
        rows.iter().filter(|row| text(row, "author") == author && text(row, "producer") == producer && plain(row));
    let row = found.next().unwrap_or_else(|| panic!("no commit row {author}/{producer}"));
    assert!(found.next().is_none(), "one row per key");
    row
}

fn plain(row: &Value) -> bool {
    let used = list(row, "declassifiers");
    used.is_empty() || used == ["unknown"]
}

fn count(row: &Value) -> i64 {
    row.get("count").and_then(Value::as_i64).expect("count")
}

struct Fixture {
    blocks: Vec<Vec<u8>>,
    kept: BTreeMap<String, String>,
    records: Vec<(Vec<u8>, Vec<u8>, Option<&'static str>)>,
}

/// A solve's journal range: a typed word, an imported 0.4 macro, an own tool's previewed word, a word picked from an
/// imported tool's list, a live twist with no block, and an unreadable block; and two run records, a built-in
/// `tracking` tool and the own tool.
fn fixture() -> Fixture {
    let imported_list = program(Author::Imported, Profile::Solving, "list", &[]);
    let blocks = vec![
        manual(),
        imported_macro(),
        program(Author::Own, Profile::Solving, "go", &[]),
        picked(&[sha256(&imported_list)]),
        b"{not a block".to_vec(),
    ];
    let records = vec![
        (
            b"run record: tracking\n".to_vec(),
            program(Author::BuiltIn, Profile::Solving, "inspect", &[]),
            Some("tracking"),
        ),
        (b"run record: own\n".to_vec(), program(Author::Own, Profile::Solving, "go", &[]), None),
    ];
    Fixture { blocks, kept: kept(&[&imported_list]), records }
}

impl Fixture {
    fn rows(&self) -> Vec<JournalRow<'_>> {
        let mut rows: Vec<JournalRow<'_>> = Vec::new();
        for (i, block) in self.blocks.iter().enumerate() {
            rows.push(JournalRow { event: ["e1", "e2", "e3", "e4", "e6"][i], commit: true, block: Some(block) });
        }
        rows.insert(4, JournalRow { event: "e5", commit: false, block: None });
        rows
    }

    fn runs(&self) -> Vec<RunInput<'_>> {
        self.records.iter().map(|(record, block, boundary)| RunInput { record, block, boundary: *boundary }).collect()
    }

    fn summary(&self, runs: &[RunInput<'_>]) -> Vec<u8> {
        summary("s1", 2, &self.rows(), runs, POLICY, &self.kept)
    }
}

/// CT-BND-21 (whole):
/// - Recomputing `AssistanceSummary` from one journal range, one set of run records and one policy gives the same
///   bytes, whatever the order in which the run records arrive.
/// - Two sets of run records that differ by one view-only run give summaries with different `runs`. The view-only run
///   leaves no journal row, so `journal` and `commits` stand still while `tools` counts it.
/// - No program can write the summary: the command table has no row that writes one, and the summary is a function
///   of the host's inputs only, so a run record that claims a summary changes nothing but `runs`.
/// - Imported 0.4 macros appear as imported (producer `import`), apart from typed words (BND.23, BND.35).
#[test]
fn ct_bnd_21_assistance_summary_is_recomputable_and_host_only() {
    let f = fixture();
    let runs = f.runs();
    let first = f.summary(&runs);
    assert_eq!(f.summary(&runs), first, "the same inputs give the same bytes");
    let reversed: Vec<RunInput<'_>> = runs.iter().rev().copied().collect();
    assert_eq!(f.summary(&reversed), first, "the order of the run records does not matter");
    let doubled: Vec<RunInput<'_>> = runs.iter().chain(runs.iter()).copied().collect();
    assert_eq!(f.summary(&doubled), first, "a run record read twice counts once");

    let value = read(&first);
    assert_eq!(text(&value, "policy"), POLICY);
    let session = value.get("session").expect("session");
    assert_eq!((text(session, "id"), session.get("epoch").and_then(Value::as_i64)), ("s1", Some(2)));
    let mut digests: Vec<String> = f.records.iter().map(|(record, _, _)| sha256_hex(record)).collect();
    digests.sort();
    let expected_runs =
        sha256_hex(Value::Array(digests.into_iter().map(Value::String).collect()).canonical().as_bytes());
    assert_eq!(text(&value, "runs"), expected_runs, "the digest of the sorted run-record digests");

    // One more view-only run: a built-in view aid, which leaves no journal row.
    let view = (b"run record: view only\n".to_vec(), program(Author::BuiltIn, Profile::Solving, "show", &[]));
    let mut more = runs.clone();
    more.push(RunInput { record: &view.0, block: &view.1, boundary: Some("view_aid") });
    let later = read(&f.summary(&more));
    assert_ne!(text(&later, "runs"), text(&value, "runs"), "a view-only run changes `runs`");
    assert_eq!(text(&later, "journal"), text(&value, "journal"), "the journal stands still");
    assert_eq!(later.get("commits"), value.get("commits"));
    assert_ne!(later.get("tools"), value.get("tools"), "the view-only run's class appears in `tools`");

    // No program writes it. The summary is a function of the host's arguments alone, so a run record's bytes that
    // claim a summary change only `runs`. As a guard against a writer row, no row of the shipped table names a
    // summary; this scan reads row names only, and the function's signature is what keeps programs out. The one name
    // that says summary is a query that sums up a log file and writes nothing.
    for row in Table::h08().with_drafts().rows() {
        if row.id == "file.log.summary" {
            assert_eq!(row.kind, c600_command::Kind::Query);
            continue;
        }
        let id = row.id.to_ascii_lowercase();
        assert!(!id.contains("assistance") && !id.contains("summary"), "row `{}`", row.id);
    }
    let forged_record = format!("run record: own\n{}", String::from_utf8(first.clone()).unwrap()).into_bytes();
    let forged = [runs[0], RunInput { record: &forged_record, block: runs[1].block, boundary: None }];
    let forged = read(&f.summary(&forged));
    assert_eq!(forged.get("commits"), value.get("commits"));
    assert_eq!(forged.get("tools"), value.get("tools"));
    assert_ne!(text(&forged, "runs"), text(&value, "runs"));

    // Imported 0.4 macros appear as imported, apart from typed words; the rest of the range as recorded.
    let typed = commit(&value, "own", "manual");
    assert_eq!(count(typed), 1, "only the typed word is `manual` without a pick");
    let macro_row = commit(&value, "own", "import");
    assert_eq!(count(macro_row), 1);
    assert_eq!(text(macro_row, "profile"), "none");
    let tool = commit(&value, "own", "program");
    assert_eq!((count(tool), text(tool, "profile")), (1, "solving"));
    let rows = value.get("commits").and_then(Value::as_array).unwrap();
    let pick = rows.iter().find(|row| list(row, "declassifiers") == [SOLVER_PICK]).expect("the pick's row");
    assert_eq!(list(pick, "classes"), ["imported", "own"], "a pick from an imported tool's list shows `imported`");
    assert_eq!(count(commit(&value, "none", "none")), 1, "the live twist carries no block");
    assert_eq!(count(commit(&value, "unknown", "unknown")), 1, "an unreadable block reads unknown (BND.21)");
    assert_eq!(rows.iter().map(count).sum::<i64>(), 6, "every row of the range is counted");

    let tools = value.get("tools").and_then(Value::as_array).unwrap();
    let tracking = tools.iter().find(|t| text(t, "boundary") == "tracking").expect("the built-in tool");
    assert_eq!((text(tracking, "author"), count(tracking)), ("built_in", 1));
    let own = tools.iter().find(|t| text(t, "author") == "own").expect("the own tool");
    assert_eq!(text(own, "boundary"), "none");

    // The journal digest follows the range: one row less is another range.
    let shorter = summary("s1", 2, &f.rows()[1..], &runs, POLICY, &f.kept);
    assert_ne!(text(&read(&shorter), "journal"), text(&value, "journal"));
    let other_policy = summary("s1", 2, &f.rows(), &runs, "another identity", &f.kept);
    assert_ne!(other_policy, first, "the policy identity is an input");
}

/// OV-5's labels: a shown preview names its program and author class. A word an own tool produced names the module's
/// source digest and the entry. A typed word names no program. A picked word lists the classes of its parts, and a
/// part the session does not keep reads `unknown` (BND.21, BND.85). An unreadable block reads `unknown`.
#[test]
fn b3_a_preview_label_names_its_program_and_author_class() {
    let own = program(Author::Own, Profile::Solving, "go", &[]);
    let shown = json::parse(label(&own, &BTreeMap::new()).as_bytes()).unwrap();
    assert_eq!((text(&shown, "author"), text(&shown, "producer")), ("own", "program"));
    let program_name = shown.get("program").expect("program");
    assert_eq!(text(program_name, "entry"), "go");
    assert_eq!(text(program_name, "module"), sha256_hex(b"module m\n"));
    assert_eq!(list(&shown, "classes"), ["own"]);

    let typed = json::parse(label(&manual(), &BTreeMap::new()).as_bytes()).unwrap();
    assert_eq!(typed.get("program"), Some(&Value::Null));
    assert_eq!((text(&typed, "author"), text(&typed, "producer")), ("own", "manual"));

    let list_block = program(Author::Imported, Profile::Solving, "list", &[]);
    let word = picked(&[sha256(&list_block)]);
    let with_part = json::parse(label(&word, &kept(&[&list_block])).as_bytes()).unwrap();
    assert_eq!(list(&with_part, "classes"), ["imported", "own"]);
    let without = json::parse(label(&word, &BTreeMap::new()).as_bytes()).unwrap();
    assert_eq!(list(&without, "classes"), ["own", "unknown"]);

    let unreadable = json::parse(label(b"\xff", &BTreeMap::new()).as_bytes()).unwrap();
    assert_eq!((text(&unreadable, "author"), text(&unreadable, "producer")), ("unknown", "unknown"));
    let distinct: BTreeSet<String> = [&own, &manual(), &word].iter().map(|b| label(b, &BTreeMap::new())).collect();
    assert_eq!(distinct.len(), 3, "each source gets its own label");
}

/// Owner, 31 December 2026 (Q9.5): the label of a program's word says that the program read the state, by its block alone.
/// Every other label is as it was: a program that read none, a block that does not record it, and a typed word.
#[test]
fn a_preview_label_says_that_its_program_read_the_state() {
    let made = |read_state: bool| {
        let producer = Producer {
            contract: contract(),
            checker: None,
            author: Author::Own,
            module: sha256(b"module m\n"),
            entry: "go".into(),
            profile: Profile::Solving,
        };
        provenance::canonical(&provenance::program(&producer, read_state, &[]))
    };
    let shown = |block: &[u8]| json::parse(label(block, &BTreeMap::new()).as_bytes()).unwrap();
    assert_eq!(shown(&made(true)).get("read_state"), Some(&Value::Bool(true)));
    for block in [made(false), manual(), imported_macro(), b"\xff".to_vec()] {
        assert_eq!(shown(&block).get("read_state"), None, "{}", String::from_utf8_lossy(&block));
    }
}

/// B3, the read's minors on BND.21 and determinism: a word commit whose block is missing reads `unknown`, never `none`
/// or `own`; a kept part whose text does not have its key's digest reads `unknown`; a run record given twice with
/// different blocks counts once as `unknown`, in either order, so a forged duplicate cannot hide a class.
#[test]
fn b3_missing_forged_and_conflicting_inputs_read_unknown() {
    let rows = [JournalRow { event: "e1", commit: true, block: None }];
    let value = read(&summary("s1", 1, &rows, &[], POLICY, &BTreeMap::new()));
    assert_eq!(count(commit(&value, "unknown", "unknown")), 1, "a commit that lost its block");

    let list_block = program(Author::Imported, Profile::Solving, "list", &[]);
    let word = picked(&[sha256(&list_block)]);
    let forged: BTreeMap<String, String> = [(
        sha256_hex(&list_block),
        String::from_utf8(program(Author::BuiltIn, Profile::Solving, "list", &[])).unwrap(),
    )]
    .into();
    let shown = json::parse(label(&word, &forged).as_bytes()).unwrap();
    assert_eq!(list(&shown, "classes"), ["own", "unknown"], "a kept text under another digest reads unknown");

    let record = b"run record\n".to_vec();
    let (built_in, imported) = (
        program(Author::BuiltIn, Profile::Solving, "inspect", &[]),
        program(Author::Imported, Profile::Solving, "inspect", &[]),
    );
    let a = RunInput { record: &record, block: &built_in, boundary: Some("tracking") };
    let b = RunInput { record: &record, block: &imported, boundary: None };
    let one = summary("s1", 1, &[], &[a, b], POLICY, &BTreeMap::new());
    assert_eq!(one, summary("s1", 1, &[], &[b, a], POLICY, &BTreeMap::new()), "the order does not matter");
    let tools = read(&one);
    let tools = tools.get("tools").and_then(Value::as_array).unwrap();
    assert_eq!(tools.len(), 1);
    assert_eq!((text(&tools[0], "author"), text(&tools[0], "boundary")), ("unknown", "unknown"));
}

/// B3, a refused word shows its reason (OV-5; ADR-D01.8): the code and the refusal's detail, and a refusal with no
/// detail still shows a reason. A program word whose module or entry is missing names them `unknown`.
#[test]
fn b3_a_refused_word_shows_its_reason() {
    let shown = json::parse(refused("LG3:capability.not_granted", "is research output (BND.61)").as_bytes()).unwrap();
    assert_eq!(text(&shown, "code"), "LG3:capability.not_granted");
    assert_eq!(text(&shown, "reason"), "is research output (BND.61)");
    let bare = json::parse(refused("LG3:capability.not_granted", " ").as_bytes()).unwrap();
    assert_eq!(text(&bare, "reason"), "unknown");

    let Json::Object(mut block) = provenance::read(&program(Author::Own, Profile::Solving, "go", &[])).unwrap() else {
        panic!("an object")
    };
    block.insert("producer".into(), Json::object([("kind", Json::text("program"))]));
    let shown = json::parse(label(&provenance::canonical(&Json::Object(block)), &BTreeMap::new()).as_bytes()).unwrap();
    let program_name = shown.get("program").expect("program");
    assert_eq!((text(program_name, "module"), text(program_name, "entry")), ("unknown", "unknown"));
}

/// LP6-10 (BND.53's admitted-class declassifier, BND.35; OV-5 decision 3): under policy table version 1 a committed
/// word that an `own` or `forked_built_in` program produced, directly or as a part of a picked word, counts the
/// `admitted_class` declassifier in its commit row, beside its class in `classes` and the policy identity in `policy`,
/// all recomputed from the stored block bytes. A built-in tool's word, an imported tool's word, a hand-entered word and
/// the same journal under the interim reading (no admitted class) count none. Without the fix no row counts it.
#[test]
fn lp6_10_an_admitted_word_counts_the_admitted_class_declassifier() {
    let own = program(Author::Own, Profile::Solving, "save", &[]);
    let forked = program(Author::ForkedBuiltIn, Profile::Solving, "fork", &[]);
    let built = program(Author::BuiltIn, Profile::Solving, "repair", &[]);
    let imported = program(Author::Imported, Profile::Solving, "theirs", &[]);
    let pick = picked(&[sha256(&forked)]);
    let typed = manual();
    let blocks: Vec<&[u8]> = vec![&own, &pick, &built, &imported, &typed];
    // The journal holds each block's bytes as stored; the summary reads them back.
    let stored: Vec<Vec<u8>> = blocks.iter().map(|b| String::from_utf8(b.to_vec()).unwrap().into_bytes()).collect();
    let events = ["e1", "e2", "e3", "e4", "e5"];
    let rows: Vec<JournalRow> =
        stored.iter().zip(events).map(|(b, event)| JournalRow { event, commit: true, block: Some(b) }).collect();
    let kept = kept(&[&forked]);
    let admitted: BTreeSet<String> = ["own", "forked_built_in"].into_iter().map(String::from).collect();

    let v1 = read(&summary_under("s1", 2, &rows, &[], POLICY, &admitted, &kept));
    assert_eq!(text(&v1, "policy"), POLICY, "the summary names the policy identity");
    let own_row = row_of(&v1, "own", "program", false);
    assert_eq!(list(own_row, "declassifiers"), vec![ADMITTED_CLASS.to_string()]);
    assert_eq!(list(own_row, "classes"), vec!["own".to_string()]);
    let pick_row = row_of(&v1, "own", "manual", true);
    assert_eq!(list(pick_row, "declassifiers"), vec![ADMITTED_CLASS.to_string(), SOLVER_PICK.to_string()]);
    assert_eq!(list(pick_row, "classes"), vec!["forked_built_in".to_string(), "own".to_string()]);
    for (author, producer) in [("built_in", "program"), ("imported", "program")] {
        let row = row_of(&v1, author, producer, false);
        assert!(!list(row, "declassifiers").contains(&ADMITTED_CLASS.to_string()), "{author}");
    }
    let uses: i64 = match v1.get("commits") {
        Some(Value::Array(rows)) => {
            rows.iter().filter(|row| list(row, "declassifiers").contains(&ADMITTED_CLASS.to_string())).map(count).sum()
        }
        _ => panic!("commits"),
    };
    assert_eq!(uses, 2, "the own word and the pick from a forked tool's list");

    let interim = read(&summary("s1", 2, &rows, &[], POLICY, &kept));
    let Some(Value::Array(rows)) = interim.get("commits") else { panic!("commits") };
    assert!(rows.iter().all(|row| !list(row, "declassifiers").contains(&ADMITTED_CLASS.to_string())));
}

/// The one `commits` row whose author is `author`, whose producer is `producer` and that counts the solver's pick
/// or not, whatever its other declassifiers.
fn row_of<'a>(summary: &'a Value, author: &str, producer: &str, pick: bool) -> &'a Value {
    let rows = summary.get("commits").and_then(Value::as_array).expect("commits");
    let mut found = rows.iter().filter(|row| {
        let picked = list(row, "declassifiers").contains(&SOLVER_PICK.to_string());
        text(row, "author") == author && text(row, "producer") == producer && picked == pick
    });
    let row = found.next().unwrap_or_else(|| panic!("no commit row {author}/{producer}"));
    assert!(found.next().is_none(), "one row per key");
    row
}
