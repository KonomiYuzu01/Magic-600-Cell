//! The host's provenance reader ([`c600_tools::workspace::Reader`]) on the command layer (KN5's stage 3): a
//! `workspace.set` whose block the reader refuses is refused with the reader's error and writes nothing (PS1.16), and a
//! draft that names a record, `{"record": name}`, is admitted or refused by the reader's preview admission (KN5.26,
//! BND.84, BND.85). Each test names the conformance rows it covers headless with PHS.62 markers.

mod process_support;

use std::collections::{BTreeMap, BTreeSet};

use c600_command::{
    code, CommandLayer, Completion, CompletionKind, PickOrigin, Provenance, Receipt, RecordValue, Shell, Status,
    RECORD_ROW,
};
use c600_digest::{sha256, sha256_hex};
use c600_kernel::json::{self, Value as Json};
use c600_kernel::ProtectedSet;
use c600_run::boundary::{admit_preview, Answer, Store as RunStore};
use c600_run::provenance::{self, field, Author, Pin, Producer, Profile};
use c600_tools::bridge::Bridge;
use c600_tools::process::{invoke_tool, run_in_process};
use c600_tools::tool::{self, named_word_block, Tool};
use c600_tools::workspace::{self, Reader};
use process_support::{kernel, secret};

const WORD: [i32; 3] = [3, -7, 12];

struct Fixture {
    layer: CommandLayer,
    reader: Reader,
    shell: Shell,
}

/// A session at the solved state on the host's table, with the host's reader installed as `c600-lp3-source` installs
/// it: under the pins of the tools' runs, keeping no block yet.
fn fixture() -> Fixture {
    let kernel = kernel();
    let solved = kernel.solved();
    let none = ProtectedSet::none();
    let mut layer =
        CommandLayer::new(kernel, workspace::table(), secret(), Default::default(), "records", solved, none);
    let reader = workspace::install(&mut layer);
    Fixture { layer, reader, shell: Shell::new(secret(), "shell") }
}

fn letters(word: &[i32]) -> Json {
    Json::Array(word.iter().map(|&letter| Json::Int(i64::from(letter))).collect())
}

/// `workspace.set`'s arguments: a word's letters under `record`, with `block` as the record's provenance.
fn record_args(record: &str, word: &[i32], block: &str) -> Json {
    json::object([
        ("payload", letters(word)),
        ("provenance", Json::String(block.into())),
        ("record", Json::String(record.into())),
    ])
}

/// A draft that names record `record` (a `ResolvedDraftRef`).
fn record_draft(record: &str) -> Json {
    json::object([("draft", json::object([("record", Json::String(record.into()))]))])
}

fn text(block: &[u8]) -> String {
    String::from_utf8(block.to_vec()).expect("a block is UTF-8 text")
}

fn completed(receipt: &Receipt) -> bool {
    matches!(receipt.status, Status::Completed(Completion { kind: CompletionKind::Workspace, .. }))
}

/// The block of another person's tool's output (BND.22): a program producer with author `imported`, in the solving
/// profile.
fn imported_tool_block() -> Vec<u8> {
    let producer = Producer {
        contract: tool::contract(),
        checker: Some(tool::checker()),
        author: Author::Imported,
        module: sha256(b"a module another person wrote\n"),
        entry: "theirs".into(),
        profile: Profile::Solving,
    };
    provenance::canonical(&provenance::program(&producer, false, &[]))
}

/// The 600-cell-Full tool's proposal of WORD, from a run on a scratch session inside the command the solver invoked
/// there: the run's store and the proposal's block, a built-in tool's block whose one part is the named word's block.
fn proposal() -> (RunStore, Vec<u8>) {
    let tool = Tool::full_600_cell().expect("the tool builds");
    let (mut scratch, mut scratch_shell) = process_support::session("scratch");
    let command = invoke_tool(&mut scratch_shell, &mut scratch, &tool, &WORD).expect("the tool's row");
    let mut run = RunStore::default();
    let mut bridge = Bridge::new(&mut scratch, &command.run()).with_budget(command.job.budget);
    let ran = run_in_process(&tool, &command, &mut bridge, &mut run).expect("the tool runs");
    let [shown] = &ran.shell[..] else { panic!("one proposal: {:?}", ran.shell) };
    assert!(matches!(shown.answer, Answer::Previewed(_)), "{:?}", shown.answer);
    assert_eq!(shown.word, WORD);
    let proposed = run.blocks[&shown.block].clone();
    let read_back = provenance::read(&proposed).expect("the proposal's block reads");
    assert_eq!((field::author(&read_back), field::producer(&read_back)), ("built_in", "program"));
    assert_eq!(field::parts(&read_back), [sha256(&named_word_block())], "the named word is its one part");
    (run, proposed)
}

impl Fixture {
    /// `workspace.set` from the shell.
    fn write(&mut self, record: &str, word: &[i32], block: &str) -> Receipt {
        self.shell.invoke(&mut self.layer, RECORD_ROW, record_args(record, word, block)).expect("prepared")
    }

    /// `operation.preview` from the shell.
    fn ask(&mut self, args: Json) -> Receipt {
        self.shell.invoke(&mut self.layer, "operation.preview", args).expect("prepared")
    }

    /// Previews the draft in `args`, which must be admitted, and builds the preview; returns its ID.
    fn preview_with(&mut self, args: Json) -> u64 {
        let receipt = self.ask(args);
        let Status::Running(id) = receipt.status else { panic!("the draft was not admitted: {:?}", receipt.status) };
        assert_eq!(self.layer.run_jobs(), 1);
        let built = self.layer.outcome(&receipt.command, &receipt.request).expect("the preview's outcome");
        let ready = matches!(built.status, Status::Completed(Completion { kind: CompletionKind::PreviewReady, .. }));
        assert!(ready, "{:?}", built.status);
        id
    }

    /// What a refusal may not change: the revision, the records, the durable log and the pending preview.
    fn fixed(&self) -> String {
        let pending = self.layer.preview().map(|p| p.id);
        format!("{:?} {:?} {} {pending:?}", self.layer.revision(), self.layer.records(), self.layer.store().log.len())
    }
}

/// PS1.16 and BND.21 (draft for the code: `PS1:capability.provenance_incompatible`, the code
/// `c600_run::provenance::read` gives): `workspace.set` with a block that does not read as a canonical FP.17 block is
/// refused with the reader's own error, code and detail, and writes nothing: no record, no workspace revision, no
/// durable action. A block that reads is written whatever its admission would say: the check reads the block alone, so
/// another person's word is stored, and its preview is refused at admission (KN5.26; the next test).
#[test]
fn a_record_write_whose_block_the_reader_refuses_is_refused_with_the_readers_error() {
    let mut f = fixture();
    let manual = text(&named_word_block());
    let unterminated = manual.strip_suffix('\n').expect("a canonical block ends with a newline").to_owned();
    let spaced = manual.replacen(',', ", ", 1);
    let extra = manual.replacen('{', "{\"agent\":\"x\",", 1);
    assert!(f.reader.check(manual.as_bytes()).is_ok(), "the unchanged block reads");
    for (what, block) in [
        ("text that is no block", "not a block".to_owned()),
        ("a block without its final newline", unterminated),
        ("a block in another layout", spaced),
        ("a block with a field FP.17 does not define", extra),
    ] {
        let expected = f.reader.check(block.as_bytes()).expect_err(what);
        assert_eq!(expected.code, code::PROVENANCE_INCOMPATIBLE, "{what}");
        let before = f.fixed();
        let receipt = f.write("w", &WORD, &block);
        assert_eq!(receipt.status, Status::Refused(expected), "{what}");
        assert_eq!(f.fixed(), before, "{what}");
    }
    assert!(f.layer.records().is_empty());
    assert_eq!(f.layer.revision().workspace, 0);

    let theirs = text(&imported_tool_block());
    for (record, block) in [("typed", manual), ("theirs", theirs.clone())] {
        assert!(completed(&f.write(record, &WORD, &block)), "{record}");
        assert_eq!(f.layer.record(record), Some(&RecordValue { payload: letters(&WORD), provenance: block }));
    }
    assert_eq!(f.layer.revision().workspace, 2);
    assert_eq!(f.reader.admit(theirs.as_bytes()).unwrap_err().code, code::NOT_GRANTED);
}

/// KN5.26 and CT-KN5-13 (part: the BND.84/BND.85 adapter LP3's host gives the layer, at the admission of a draft that
/// names a workspace record: a hand-entered word passes, another person's tool's word is refused, and a built-in tool's word
/// passes once the host keeps its run's blocks and fails closed on its missing part before, each refusal the
/// adapter's code and detail and none installing a preview; not run: picks, draft insertion, composition, file round
/// trips, imported 0.4 macros and KN5.9's preview with a protection conflict), and CT-BND-29 (part: a hand-entered
/// word in a record passes BND.84's producer check through the command layer, and a contract pin the policy does not
/// hold is refused with `PS1:capability.provenance_incompatible`).
#[test]
fn a_record_draft_is_admitted_or_refused_by_the_readers_admission() {
    let (run, proposed) = proposal();
    let mut f = fixture();
    let other = Pin::of("another-contract", b"a contract the policy in force does not hold\n");
    let unheld = provenance::canonical(&provenance::manual(&other));
    for (record, block) in
        [("typed", named_word_block()), ("proposed", proposed), ("theirs", imported_tool_block()), ("unheld", unheld)]
    {
        assert!(completed(&f.write(record, &WORD, &text(&block))), "{record}");
    }

    for (record, expected, rule) in [
        ("theirs", code::NOT_GRANTED, "(BND.84)"),
        ("proposed", code::NOT_GRANTED, "(BND.21, BND.85)"),
        ("unheld", code::PROVENANCE_INCOMPATIBLE, "(FP.17)"),
    ] {
        let block = f.layer.record(record).expect("the record").provenance.clone();
        let theirs = f.reader.admit(block.as_bytes()).expect_err(record);
        let before = f.fixed();
        let receipt = f.ask(record_draft(record));
        assert_eq!(receipt.status, Status::Refused(theirs.clone()), "{record}");
        assert_eq!(theirs.code, expected, "{record}");
        assert!(theirs.detail.ends_with(rule), "{record}: {}", theirs.detail);
        assert_eq!((f.fixed(), f.layer.run_jobs()), (before, 0), "{record}");
    }

    // A hand-entered word has no part to find.
    let typed = f.preview_with(record_draft("typed"));
    // The built-in tool's word passes once the host keeps the run's blocks, which hold its part.
    f.reader.keep_run(&run);
    let proposed = f.preview_with(record_draft("proposed"));
    assert_ne!(typed, proposed);
    let preview = f.layer.preview().expect("the record's preview");
    assert_eq!(preview.id, proposed);
    let resolved = preview.resolved.as_ref().expect("a record draft");
    let word: Vec<i64> = WORD.iter().map(|&letter| i64::from(letter)).collect();
    assert_eq!((resolved.letters.clone(), resolved.reads[0].record.as_str()), (word, "proposed"));
}

/// CT-BND-27 (part, draft: the host's reader lists the parts of a record's block that the host keeps, recursively;
/// the layer keeps them with the record's write; and a reader that keeps nothing admits the record's word with the
/// parts the layer keeps, while on its own it fails closed; not run here: a reopen, which `c600-durable`'s
/// `tests/ct_rte_08_persisted_word.rs` runs on M6's journal) and KN5.26.
#[test]
fn a_record_write_keeps_the_parts_the_host_keeps_and_admission_reads_them() {
    let (run, proposed) = proposal();
    let named = text(&named_word_block());
    let mut f = fixture();

    // Before the host keeps the run's blocks, the reader lists no part, so a write of the word keeps none.
    assert!(f.reader.parts(&proposed).is_empty());
    assert!(completed(&f.write("early", &WORD, &text(&proposed))));
    assert!(f.layer.blocks().is_empty());

    // Once it keeps them, it lists the proposal's one part, and a write of the word keeps it under its digest.
    f.reader.keep_run(&run);
    assert_eq!(f.reader.parts(&proposed), std::slice::from_ref(&named));
    assert!(completed(&f.write("proposed", &WORD, &text(&proposed))));
    let kept = BTreeMap::from([(sha256_hex(named.as_bytes()), named.clone())]);
    assert_eq!(f.layer.blocks(), &kept);

    // The list is recursive: a block whose part is the proposal lists the proposal and the named word, each once.
    let producer = Producer {
        contract: tool::contract(),
        checker: Some(tool::checker()),
        author: Author::BuiltIn,
        module: sha256(b"a module that composes the proposal\n"),
        entry: "composed".into(),
        profile: Profile::Solving,
    };
    let composed = provenance::canonical(&provenance::program(&producer, false, &[sha256(&proposed)]));
    let listed = f.reader.parts(&composed);
    assert_eq!(listed.len(), 2, "{listed:?}");
    assert_eq!(listed.into_iter().collect::<BTreeSet<_>>(), BTreeSet::from([text(&proposed), named]));

    // A reader that keeps nothing refuses the word on its own, and admits it with the parts the layer keeps.
    let fresh = Reader::new(tool::pins());
    let alone = fresh.admit(&proposed).expect_err("no part is held");
    assert_eq!(alone.code, code::NOT_GRANTED);
    assert!(alone.detail.ends_with("(BND.21, BND.85)"), "{}", alone.detail);
    assert_eq!(fresh.admit_kept(&proposed, f.layer.blocks()), Ok(()));

    // With that reader installed, the layer admits both records' drafts, the one written before the host kept the
    // run's blocks too: the layer gives back every part it keeps.
    f.layer.set_provenance(Box::new(fresh));
    for record in ["early", "proposed"] {
        let id = f.preview_with(record_draft(record));
        assert_eq!(f.layer.preview().map(|preview| preview.id), Some(id), "{record}");
    }
}

// ----- policy table version 1 (OV-5) in place of the interim reading -----

/// The producer of a tool of `author`, run in `profile`.
fn tool_of(author: Author, profile: Profile) -> Producer {
    Producer {
        contract: tool::contract(),
        checker: Some(tool::checker()),
        author,
        module: sha256(format!("a module of {}\n", author.name()).as_bytes()),
        entry: "search".into(),
        profile,
    }
}

/// The block of a word that a tool of `author` made in `profile`, with or without a state read.
fn made(author: Author, profile: Profile, reads_state: bool, parts: &[[u8; 32]]) -> Vec<u8> {
    provenance::canonical(&provenance::program(&tool_of(author, profile), reads_state, parts))
}

fn with(mut block: provenance::Json, name: &str, value: provenance::Json) -> Vec<u8> {
    let provenance::Json::Object(fields) = &mut block else { panic!("a block is an object") };
    fields.insert(name.to_owned(), value);
    provenance::canonical(&block)
}

/// A hand-entered word that took in `parts`.
fn typed_with(parts: &[[u8; 32]]) -> Vec<u8> {
    let refs = parts.iter().map(|digest| provenance::digest_ref("content", digest)).collect();
    with(provenance::manual(&tool::contract()), "parts", provenance::Json::List(refs))
}

/// The solver's word picked from the list `list` names, its `c600-pick` record kept in `store` (FP.38), with `parts`.
fn picked_from(store: &mut RunStore, list: [u8; 32], fixed: bool, parts: &[[u8; 32]]) -> Vec<u8> {
    use provenance::Json as J;
    let content = |bytes: &[u8]| provenance::digest_ref("content", &sha256(bytes));
    let record = J::object([
        ("format", J::text("c600-pick")),
        ("version", J::Int(1)),
        ("identity", J::Null),
        ("provenance", J::Null),
        (
            "payload",
            J::object([
                ("list", provenance::digest_ref("content", &list)),
                ("fixed", J::Bool(fixed)),
                ("options", content(b"[[3,-7,12]]\n")),
                ("chosen", content(b"[3,-7,12]\n")),
                ("target", J::text("t")),
            ]),
        ),
    ]);
    let digest = store.keep_pick(&provenance::canonical(&record));
    let named = J::object([
        ("format", J::text("c600-pick")),
        ("version", J::Int(1)),
        ("content", provenance::digest_ref("content", &digest)),
    ]);
    let pick = J::object([("record", named), ("chosen", content(b"[3,-7,12]\n"))]);
    let typed = provenance::parse(&typed_with(parts)).expect("a block");
    with(typed, "pick", pick)
}

/// One case of the policy table: a word's block, what the interim reading answered, what the host's reader answers now,
/// and the clause that says so.
struct Case {
    what: &'static str,
    block: Vec<u8>,
    before: Result<(), &'static str>,
    after: Result<(), &'static str>,
    clause: &'static str,
}

/// Every kind of word that can reach preview admission in a solving session, with the parts and the pick records that
/// `store` keeps.
fn policy_cases(store: &mut RunStore) -> Vec<Case> {
    use Author::{BuiltIn, ForkedBuiltIn, Imported, Own, Unknown};
    use Profile::{Research, Solving, ToolAuthoring};
    const REFUSED: Result<(), &str> = Err(code::NOT_GRANTED);
    const UNREAD: Result<(), &str> = Err(code::PROVENANCE_INCOMPATIBLE);
    let contract = tool::contract();
    let own = store.keep(&made(Own, Solving, true, &[]));
    let forked = store.keep(&made(ForkedBuiltIn, Solving, true, &[]));
    let built_in = store.keep(&made(BuiltIn, Solving, true, &[]));
    let imported = store.keep(&made(Imported, Solving, false, &[]));
    let unknown = store.keep(&made(Unknown, Solving, false, &[]));
    let research = store.keep(&made(Own, Research, false, &[]));
    let built_in_research = store.keep(&made(BuiltIn, Research, false, &[]));
    let authoring = store.keep(&made(Own, ToolAuthoring, false, &[]));
    let built_in_authoring = store.keep(&made(BuiltIn, ToolAuthoring, true, &[]));
    let deep = |store: &mut RunStore, part: [u8; 32]| {
        let inner = store.keep(&typed_with(&[part]));
        typed_with(&[inner])
    };
    let list = |author: Author| provenance::list_identity(&tool_of(author, Solving));
    let other = Pin::of("another-contract", b"a contract the policy in force does not hold\n");
    let foreign = Producer { checker: Some(other.clone()), ..tool_of(Own, Solving) };
    let case = |what, block, before, after, clause| Case { what, block, before, after, clause };
    vec![
        // Unchanged: admitted.
        case("a hand-entered word", typed_with(&[]), Ok(()), Ok(()), "BND.23"),
        case("a 0.4 macro", provenance::canonical(&provenance::import(&contract, b"m")), Ok(()), Ok(()), "BND.23, OV-5"),
        case("a built-in tool's word", made(BuiltIn, Solving, true, &[]), Ok(()), Ok(()), "OV-5"),
        // Changed: refused before, admitted now.
        case("an own tool's word", made(Own, Solving, false, &[]), REFUSED, Ok(()), "points 1 to 3, OV-5 `admitted`"),
        case(
            "an own tool's word after a state read, a search or a ranking",
            made(Own, Solving, true, &[]),
            REFUSED,
            Ok(()),
            "points 2 and 3, OV-5 `admitted`",
        ),
        case("a forked built-in tool's word", made(ForkedBuiltIn, Solving, true, &[]), REFUSED, Ok(()), "point 1, OV-5"),
        case("a typed word that took in an own tool's", typed_with(&[own]), REFUSED, Ok(()), "BND.85 under OV-5"),
        case("a typed word that took in a fork's", typed_with(&[forked]), REFUSED, Ok(()), "BND.85 under OV-5"),
        case("an own tool's word two parts deep", deep(store, own), REFUSED, Ok(()), "BND.85 under OV-5"),
        case(
            "a built-in tool's word from an own tool's",
            made(BuiltIn, Solving, true, &[own]),
            REFUSED,
            Ok(()),
            "BND.85 under OV-5",
        ),
        case(
            "a pick from an own tool's list",
            picked_from(store, list(Own), false, &[own]),
            REFUSED,
            Ok(()),
            "BND.55 as LQ2's decision 9 settles it",
        ),
        case(
            "a pick from a fork's list",
            picked_from(store, list(ForkedBuiltIn), false, &[forked]),
            REFUSED,
            Ok(()),
            "BND.55 as LQ2's decision 9 settles it",
        ),
        case(
            "a pick from a built-in tool's list that is not fixed",
            picked_from(store, list(BuiltIn), false, &[built_in]),
            REFUSED,
            Ok(()),
            "BND.55 as LQ2's decision 9 settles it",
        ),
        // Changed the other way: a list that calls itself fixed, with nothing that shows who built it.
        case(
            "a pick from a list marked fixed whose producer is not kept",
            picked_from(store, [5; 32], true, &[]),
            Ok(()),
            REFUSED,
            "BND.85, BND.21, OV-5's fork limits",
        ),
        // Unchanged: refused.
        case("an imported tool's word", made(Imported, Solving, false, &[]), REFUSED, REFUSED, "point 6, BND.84"),
        case("a typed word that took in an imported tool's", typed_with(&[imported]), REFUSED, REFUSED, "point 6, BND.85"),
        case(
            "an own tool's word that took in an imported tool's",
            made(Own, Solving, false, &[imported]),
            REFUSED,
            REFUSED,
            "point 6, BND.85",
        ),
        case(
            "a pick from an imported tool's list",
            picked_from(store, list(Imported), false, &[imported]),
            REFUSED,
            REFUSED,
            "point 6, LQ2's decision 9",
        ),
        case(
            "a pick from an own tool's list whose producer is not kept",
            picked_from(store, list(Own), false, &[]),
            REFUSED,
            REFUSED,
            "BND.85, BND.21",
        ),
        case("a word of an unknown author", made(Unknown, Solving, false, &[]), REFUSED, REFUSED, "BND.21"),
        case("a word that took in an unknown author's", typed_with(&[unknown]), REFUSED, REFUSED, "BND.21, BND.85"),
        case("a word with a part nobody keeps", typed_with(&[[9; 32]]), REFUSED, REFUSED, "BND.21, BND.85"),
        case("an own tool's word with a part nobody keeps", made(Own, Solving, false, &[[9; 32]]), REFUSED, REFUSED, "BND.85"),
        case("an own tool's research output", made(Own, Research, false, &[]), REFUSED, REFUSED, "points 1 and 4, BND.61"),
        case("a fork's research output", made(ForkedBuiltIn, Research, false, &[]), REFUSED, REFUSED, "point 1, BND.61"),
        case("the shipped research library's output", made(BuiltIn, Research, false, &[]), REFUSED, REFUSED, "BND.61"),
        case("an own tool's word from research output", made(Own, Solving, false, &[research]), REFUSED, REFUSED, "BND.61"),
        case("research output two parts deep", deep(store, built_in_research), REFUSED, REFUSED, "BND.61, BND.85"),
        case("a word under another contract", provenance::canonical(&provenance::manual(&other)), UNREAD, UNREAD, "FP.17"),
        case(
            "an own tool's word under another checker",
            provenance::canonical(&provenance::program(&foreign, false, &[])),
            UNREAD,
            UNREAD,
            "FP.17",
        ),
        case("bytes that are no block", b"no block".to_vec(), UNREAD, UNREAD, "BND.21"),
        // No clause admits these, so they stay refused: a tool-authoring run is not held to the base tier, and its
        // `propose` is a capture that no engine preview follows.
        case(
            "an own tool's word from a tool-authoring run",
            made(Own, ToolAuthoring, false, &[]),
            REFUSED,
            REFUSED,
            "BND.60, point 1",
        ),
        case(
            "a fork's word from a tool-authoring run",
            made(ForkedBuiltIn, ToolAuthoring, true, &[]),
            REFUSED,
            REFUSED,
            "BND.60, point 1",
        ),
        case(
            "a built-in tool's word from a tool-authoring run",
            made(BuiltIn, ToolAuthoring, true, &[]),
            Ok(()),
            REFUSED,
            "BND.60",
        ),
        case(
            "a typed word that took in a built-in tool's from a tool-authoring run",
            typed_with(&[built_in_authoring]),
            Ok(()),
            REFUSED,
            "BND.60, BND.85",
        ),
        case(
            "a built-in tool's word two parts deep in a tool-authoring run's",
            deep(store, built_in_authoring),
            Ok(()),
            REFUSED,
            "BND.60, BND.85",
        ),
        case("a typed word that took in a tool-authoring run's", typed_with(&[authoring]), REFUSED, REFUSED, "BND.60, BND.85"),
        case(
            "an own tool's word that took in a tool-authoring run's",
            made(Own, Solving, false, &[authoring]),
            REFUSED,
            REFUSED,
            "BND.60, BND.85",
        ),
    ]
}

/// Policy table version 1 (OV-5) at the host's reader, case by case (owner decision of 6 December 2026, points 1 to 7;
/// BND.21, BND.55, BND.60, BND.61, BND.84, BND.85): what the interim reading answered and what the reader answers, alone
/// and with the parts the session keeps. The cases whose answer changes are exactly the ones listed at the end.
#[test]
fn the_reader_answers_policy_table_version_1_case_by_case() {
    let mut store = RunStore::default();
    let cases = policy_cases(&mut store);
    let reader = Reader::new(tool::pins());
    reader.keep_run(&store);
    let blocks: BTreeMap<String, String> =
        store.blocks.values().map(|block| (sha256_hex(block), text(block))).collect();
    let mut changed = Vec::new();
    for Case { what, block, before, after, clause } in &cases {
        let interim = admit_preview(block, &store, &tool::pins()).map_err(|refusal| refusal.code);
        assert_eq!(interim, *before, "the interim reading of {what}");
        let now = reader.admit(block);
        assert_eq!(now.clone().map_err(|error| error.code), *after, "{what} ({clause}): {now:?}");
        assert_eq!(reader.admit_kept(block, &blocks), now, "{what}, with the parts the session keeps");
        if before != after {
            changed.push(*what);
        }
    }
    let expected = [
        "an own tool's word",
        "an own tool's word after a state read, a search or a ranking",
        "a forked built-in tool's word",
        "a typed word that took in an own tool's",
        "a typed word that took in a fork's",
        "an own tool's word two parts deep",
        "a built-in tool's word from an own tool's",
        "a pick from an own tool's list",
        "a pick from a fork's list",
        "a pick from a built-in tool's list that is not fixed",
        "a pick from a list marked fixed whose producer is not kept",
        "a built-in tool's word from a tool-authoring run",
        "a typed word that took in a built-in tool's from a tool-authoring run",
        "a built-in tool's word two parts deep in a tool-authoring run's",
    ];
    assert_eq!(changed, expected);
}

/// Point 3 of the boundary: an admitted preview names its source. A picked word's source is the producer of the list it
/// was picked from (BND.85, LQ2's decision 9), and a word that no program made, or a pick that does not resolve, names
/// none.
#[test]
fn a_picked_words_preview_names_the_lists_producer() {
    let mut store = RunStore::default();
    let own = made(Author::Own, Profile::Solving, true, &[]);
    let part = store.keep(&own);
    let list = provenance::list_identity(&tool_of(Author::Own, Profile::Solving));
    let picked = picked_from(&mut store, list, false, &[part]);
    let lost = picked_from(&mut store, list, false, &[]);
    let mut f = fixture();
    assert_eq!(f.reader.pick_origin(&picked, &BTreeMap::new()), None, "no pick record is kept yet");
    f.reader.keep_run(&store);
    assert_eq!(f.reader.pick_origin(&picked, &BTreeMap::new()), Some(PickOrigin::Producer(text(&own))));
    assert_eq!(f.reader.pick_origin(&lost, &BTreeMap::new()), None);
    assert_eq!(f.reader.pick_origin(&typed_with(&[]), &BTreeMap::new()), None);

    assert!(completed(&f.write("picked", &WORD, &text(&picked))));
    assert!(completed(&f.write("mine", &WORD, &text(&own))));
    for record in ["picked", "mine"] {
        f.preview_with(record_draft(record));
        let source = f.layer.preview().expect("the preview").source.clone();
        let author = source.as_ref().and_then(|source| source.get("author")).and_then(Json::as_str);
        assert_eq!(author, Some("own"), "{record}: {source:?}");
    }
}

/// Point 3 of the boundary for a mixed word (K2 P3): a hand-entered word, a conversion's draft or a tool's word that took
/// in other tools' words names every one of them with its author, however deep, each once; and the program that made the
/// word itself stays the label's own. The classes are those of all of them, also where a picked word's other parts are not
/// the list producer's (R3-08).
#[test]
fn a_mixed_words_preview_names_every_tool_that_had_a_part_in_it() {
    use Author::{BuiltIn, ForkedBuiltIn, Own};
    let mut store = RunStore::default();
    let block = |author: Author, parts: &[[u8; 32]]| made(author, Profile::Solving, true, parts);
    let own = store.keep(&block(Own, &[]));
    let fork = store.keep(&block(ForkedBuiltIn, &[]));
    let nested = store.keep(&typed_with(&[own, fork]));
    let list = provenance::list_identity(&tool_of(Own, Profile::Solving));
    let picked = picked_from(&mut store, list, false, &[own, fork]);
    let mut f = fixture();
    f.reader.keep_run(&store);
    let converted = f.reader.assemble("draft", None, &[text(&block(Own, &[])), text(&typed_with(&[]))]).unwrap();
    for (record, word, author, program, tools) in [
        ("own", text(&typed_with(&[own])), "own", None, &["own"][..]),
        ("fork", text(&typed_with(&[fork])), "own", None, &["forked_built_in"]),
        ("nested", text(&typed_with(&[nested, own])), "own", None, &["forked_built_in", "own"]),
        ("converted", converted, "own", None, &["own"]),
        ("composed", text(&block(BuiltIn, &[nested])), "built_in", Some(BuiltIn), &["built_in", "forked_built_in", "own"]),
        ("picked", text(&picked), "own", Some(Own), &["forked_built_in", "own"]),
        ("alone", text(&block(Own, &[])), "own", Some(Own), &[]),
    ] {
        assert!(completed(&f.write(record, &WORD, &word)), "{record}");
        f.preview_with(record_draft(record));
        let source = f.layer.preview().expect("the preview").source.clone();
        let source = source.unwrap_or_else(|| panic!("{record}: the preview names no source"));
        assert_eq!(source.get("author").and_then(Json::as_str), Some(author), "{record}: {source:?}");
        let named = |author: Author| {
            let module = sha256_hex(format!("a module of {}\n", author.name()).as_bytes());
            json::object([("entry", Json::String("search".into())), ("module", Json::String(module))])
        };
        assert_eq!(source.get("program"), Some(&program.map_or(Json::Null, named)), "{record}: {source:?}");
        let listed = source.get("tools").and_then(Json::as_array).unwrap_or_default();
        let classes: Vec<&str> = listed.iter().filter_map(|tool| tool.get("author")?.as_str()).collect();
        assert_eq!(classes, tools, "{record}: {source:?}");
        // Alone it lists no tools, and a hand-entered word and a pick are the solver's own.
        let classes: BTreeSet<&str> = tools.iter().copied().chain([author]).collect();
        let classes = classes.into_iter().map(|class| Json::String(class.into())).collect();
        assert_eq!(source.get("classes"), Some(&Json::Array(classes)), "{record}: {source:?}");
        for author in [BuiltIn, ForkedBuiltIn, Own] {
            let found = listed.iter().find(|tool| tool.get("author").and_then(Json::as_str) == Some(author.name()));
            assert!(found.is_none_or(|tool| tool.get("program") == Some(&named(author))), "{record}: {source:?}");
        }
    }
    assert!(completed(&f.write("typed", &WORD, &text(&typed_with(&[])))));
    f.preview_with(record_draft("typed"));
    assert_eq!(f.layer.preview().expect("the preview").source, None, "a word no tool had a part in");
}

/// `f`'s session opened again, with a host that has no block yet.
fn reopened(f: Fixture, shell: &str) -> Fixture {
    let store = f.layer.store().clone();
    let mut layer = CommandLayer::open(kernel(), workspace::table(), secret(), store).expect("the session opens");
    let reader = workspace::install(&mut layer);
    Fixture { layer, reader, shell: Shell::new(secret(), shell) }
}
/// K2 P3, R2-08: a label is made over the graph that admission reads, the blocks that the host and the session keep together.
/// Here the session keeps a part that the host has no more, and behind it lies the word of a tool that the host ran again:
/// the preview names that tool and the class of its author. A record written now keeps that word's block too, so the session
/// names them when it is opened again and the host has no block at all.
#[test]
fn a_label_reaches_through_the_blocks_of_the_host_and_the_session() {
    for author in [Author::Own, Author::ForkedBuiltIn] {
        let made = made(author, Profile::Solving, true, &[]);
        let between = typed_with(&[sha256(&made)]);
        let word = text(&typed_with(&[sha256(&between)]));
        let labelled = |f: &mut Fixture, record: &str| {
            f.preview_with(record_draft(record));
            let source = f.layer.preview().expect("the preview").source.clone();
            let source = source.unwrap_or_else(|| panic!("{record}: no source names the tool of {}", author.name()));
            let module = sha256_hex(format!("a module of {}\n", author.name()).as_bytes());
            let program = json::object([("entry", Json::String("search".into())), ("module", Json::String(module))]);
            let tool = json::object([("author", Json::String(author.name().into())), ("program", program)]);
            assert_eq!(source.get("tools"), Some(&Json::Array(vec![tool])), "{record}");
            let classes = BTreeSet::from([author.name(), "own"]).into_iter().map(|class| Json::String(class.into()));
            assert_eq!(source.get("classes"), Some(&Json::Array(classes.collect())), "{record}");
        };
        let mut f = fixture();
        f.reader.keep(&between);
        assert!(completed(&f.write("word", &WORD, &word)));

        let mut f = reopened(f, "second");
        f.reader.keep(&made);
        labelled(&mut f, "word");
        assert!(completed(&f.write("again", &WORD, &word)));
        let mut f = reopened(f, "third");
        labelled(&mut f, "word");
        labelled(&mut f, "again");
    }
}

/// R3-08 over both stores: a picked word names the list's producer, and its tools and classes take in the word of a sibling
/// tool that lies behind a part which only the session keeps, while the host has that tool's word and the pick alone.
#[test]
fn a_picked_label_counts_the_programs_of_both_stores() {
    let fork = made(Author::ForkedBuiltIn, Profile::Solving, true, &[]);
    let between = typed_with(&[sha256(&fork)]);
    let mut store = RunStore::default();
    let own = store.keep(&made(Author::Own, Profile::Solving, true, &[]));
    let list = provenance::list_identity(&tool_of(Author::Own, Profile::Solving));
    let word = text(&picked_from(&mut store, list, false, &[own, sha256(&between)]));
    let mut f = fixture();
    f.reader.keep_run(&store);
    f.reader.keep(&between);
    assert!(completed(&f.write("picked", &WORD, &word)));

    let mut f = reopened(f, "second");
    f.reader.keep_run(&store);
    f.reader.keep(&fork);
    f.preview_with(record_draft("picked"));
    let source = f.layer.preview().expect("the preview").source.clone().expect("the producer");
    assert_eq!(source.get("author").and_then(Json::as_str), Some("own"), "the producer comes first: {source:?}");
    let tools = source.get("tools").and_then(Json::as_array).unwrap_or_default();
    let tools: Vec<&str> = tools.iter().filter_map(|tool| tool.get("author")?.as_str()).collect();
    assert_eq!(tools, ["forked_built_in", "own"], "{source:?}");
    let classes = ["forked_built_in", "own"].map(|class| Json::String(class.into())).to_vec();
    assert_eq!(source.get("classes"), Some(&Json::Array(classes)), "{source:?}");
}

/// P6-H, part 2: a question reads only what its word reaches. Never: a block that the session keeps under the digest of
/// another one stands in for that part, or a part, a pick or a list's producer that only one of the two stores has is
/// missed. The rest of what a long solve keeps changes no answer.
#[test]
fn an_answer_over_a_long_solve_is_that_of_the_words_own_parts() {
    let session = |blocks: &[&[u8]]| -> BTreeMap<String, String> {
        blocks.iter().map(|block| (sha256_hex(block), text(block))).collect()
    };
    let mut store = RunStore::default();
    let theirs = imported_tool_block();
    let own = made(Author::Own, Profile::Solving, true, &[]);
    let list = provenance::list_identity(&tool_of(Author::Own, Profile::Solving));
    let picked = picked_from(&mut store, list, false, &[sha256(&own)]);
    let inside = typed_with(&[sha256(&picked)]);
    let word = typed_with(&[sha256(&inside)]);
    let mut kept: BTreeMap<String, String> = (0..200)
        .map(|n: u32| typed_with(&[sha256(&n.to_le_bytes())]))
        .map(|block| (sha256_hex(&block), text(&block)))
        .collect();
    kept.extend(session(&[&theirs]));

    // The pick is only the host's, and the producer of its list only the session's.
    let reader = Reader::new(tool::pins());
    reader.keep_run(&store);
    kept.extend(session(&[&inside, &picked]));
    let lost = reader.admit_kept(&word, &kept).unwrap_err();
    assert_eq!(lost.code, code::NOT_GRANTED, "{}", lost.detail);
    assert_eq!(reader.pick_origin(&picked, &kept), None);
    kept.extend(session(&[&own]));
    assert_eq!(reader.admit_kept(&word, &kept), Ok(()));
    assert_eq!(reader.pick_origin(&picked, &kept), Some(PickOrigin::Producer(text(&own))));

    // A part of another person's at that depth is refused, and so is one whose place another block takes.
    let word = typed_with(&[sha256(&typed_with(&[sha256(&theirs)]))]);
    kept.extend(session(&[&typed_with(&[sha256(&theirs)])]));
    let refused = reader.admit_kept(&word, &kept).unwrap_err();
    assert_eq!(refused.code, code::NOT_GRANTED, "{}", refused.detail);
    assert!(refused.detail.contains(&sha256_hex(&theirs)), "{}", refused.detail);
    kept.insert(sha256_hex(&theirs), text(&own));
    let refused = reader.admit_kept(&word, &kept).unwrap_err();
    assert!(refused.detail.contains("no stored content"), "{}", refused.detail);
}
