//! LP5 piece R10: the research output panel's rows, driven headless through the command layer.
//!
//! The driver runs the panel's flow as a shell would: it reads the palette, invokes each row through `Shell::invoke`,
//! lets the research host run the row's program job, and reads the answer with its D2 state. Every run uses fresh
//! data: a new session in memory, the restoration corpus's members read in place (read-only) through the host's file
//! grant, and the written files in a fresh folder under the test's scratch directory.
//!
//! R10 has no indexed conformance test of its own (LP5 plan, section 5). Two tests here run parts of other pieces'
//! LP5 tests through the rows R10 serves, R9's obligation export and R8's preflight and archived runs, and their docs
//! carry those tests' PHS.62 markers; the other two tests name none. What is not run: the panel's look, layout, text
//! and motion (ADR-D02, K2); a commit's cancellation of a queued row (a research session has no commit route, since
//! `operation.preview` is the solving profile's); `session.branch.select`, which the command layer does not build; Lean,
//! which no test runs (LP5-2). `job.stop` ends a queued row and a running check here (K2 P1 built it, K2 P8 uses it).
//! The reopened sessions are on the product's disk, in the scratch folder.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::OnceLock;

use c600_archive::bindings::Bindings;
use c600_checkers::engines::Loaded;
use c600_command::{
    code, CommandLayer, Kind, Lane, MemoryStore, PreviewRule, Profile, Receipt, Secret, Shell, Status, Store, UndoClass,
};
use c600_research::panel::{self, invoke, Grant, Host, Read, D2, H08_ROWS, MODULE, ROWS, UNBUILT};
use c600_session::disk::FsDisk;
use c600_session::persist::codec::Json;
use c600_session::JournalStore;

const MANIFEST: &str = "work/experiments/language-lx/envelope-facts/MANIFEST.json";
const R01: &str = "research/jumbling/restoration/15-lowering-machine/results/certificates/R01.json";
const R01_CHECK: &str = "research/jumbling/restoration/15-lowering-machine/results/certificates/R01-check.json";
const STOP: &str = "research/jumbling/restoration/15-lowering-machine/results/runs/s7305-pstar.json";
const JAMS: &str = "research/jumbling/restoration/16-six-jams/jams.json";
/// R01's start table: stage 13's checkpoint table, outside the corpus, granted to the host.
const TABLE: &str =
    "research/jumbling/restoration/13-tutorial-runner/runs/dev/d2-s7302/component-checkpoint/tables/00021.json";
/// The start digest R01 states (`table_digest`).
const R01_TABLE_DIGEST: &str = "2430f4cc99ea121a6d3476ec21b66fc401e277d13809ad5e1c979e6e0abe1472";
const R01_GROUP: &str = "15/macro:research/jumbling/restoration/15-lowering-machine/results/certificates/R01.json#";
const Q11: &str = "19/q11:research/jumbling/restoration/19-height-depth-framework/records/\
                   type-lex-trimmed-independent-results.json#/q11_depth_certificate";
const GLOBAL_OPEN: &str =
    "19/global_open:research/jumbling/restoration/19-height-depth-framework/README.md#Remaining obligations (prose)";
/// The I_a menu record, written fresh into the scratch folder and granted under this name.
const MENU: &str = "fixtures/wj-I_a.menu.json";
/// The format packet's supported obligation body, written fresh and granted under this name.
const SUPPORTED: &str = "obligations/supported-statement.json";
const BUNDLE_OUT: &str = "out/bundle.zip";
const LEAN_OUT: &str = "out/obligation.lean";
const REFUSED_OUT: &str = "out/refused.lean";

fn repository() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn read(relative: &str) -> Vec<u8> {
    std::fs::read(repository().join(relative)).unwrap_or_else(|e| panic!("{relative}: {e}"))
}

fn loaded() -> &'static Loaded {
    static LOADED: OnceLock<Loaded> = OnceLock::new();
    LOADED.get_or_init(|| Loaded::load(&repository().join("assets")).expect("the model in assets/ loads"))
}

/// A fresh, empty folder under the test's scratch directory.
fn scratch(tag: &str) -> PathBuf {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join("r10-panel").join(format!(
        "{tag}-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::SeqCst)
    ));
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).expect("a scratch folder");
    folder
}

// ------------------------------------------------------------------------------------------------------- JSON

fn t(text: &str) -> Json {
    Json::text(text)
}

fn obj(fields: &[(&str, Json)]) -> Json {
    Json::Object(fields.iter().map(|(name, value)| ((*name).to_owned(), value.clone())).collect())
}

fn texts(items: &[&str]) -> Json {
    Json::List(items.iter().map(|item| t(item)).collect())
}

fn at<'a>(value: &'a Json, path: &[&str]) -> &'a Json {
    path.iter().fold(value, |value, key| value.get(key).unwrap_or_else(|| panic!("no `{key}` in {value:?}")))
}

fn text_at<'a>(value: &'a Json, path: &[&str]) -> &'a str {
    at(value, path).as_text().unwrap_or_else(|| panic!("{path:?} is not text"))
}

/// A value's canonical text, as the command layer writes it.
fn text_of(value: &Json) -> String {
    let bytes = c600_session::persist::codec::canonical(value);
    String::from_utf8(bytes).expect("UTF-8").trim_end().to_owned()
}

fn items(value: &Json) -> &[Json] {
    match value {
        Json::List(items) => items,
        other => panic!("not a list: {other:?}"),
    }
}

// ---------------------------------------------------------------------------------------------------- the panel

/// A research session on the panel's table, with the tools' provenance reader, the shell and the research host.
struct Panel<S: Store = MemoryStore> {
    layer: CommandLayer<S>,
    shell: Shell,
    host: Host<'static>,
    folder: PathBuf,
}

fn layer(profile: Profile) -> CommandLayer<MemoryStore> {
    let kernel = loaded().kernel().clone();
    let solved = kernel.solved();
    let none = kernel.protected_set(&[]).expect("no protected orbit");
    let secret = Secret::fixed([7; 32]);
    CommandLayer::new_with_profile(kernel, panel::table(), secret, MemoryStore::default(), "r10", solved, none, profile)
}

/// The grant: the corpus manifest and four of its members, every stored input of R01's claim group, the I_a menu and
/// the supported obligation body for reading, and two files for writing.
fn grant(folder: &Path) -> Grant {
    let menu = {
        let fixture = read("research/jumbling/fixtures/wj-I_a.json");
        let doc = c600_checkers::claims::document(&fixture).ok().expect("the fixture is JSON");
        doc.get("menu").expect("a menu").canonical().into_bytes()
    };
    std::fs::write(folder.join("menu.json"), menu).expect("the menu is written");
    std::fs::write(folder.join("supported.json"), supported().0).expect("the body is written");
    let mut grant = Grant::new();
    let bindings = Bindings::edition_1();
    let row = bindings.find(R01_GROUP).expect("R01's group");
    let stored: Vec<String> =
        bindings.stored(row).into_iter().map(|(file, _)| bindings.file(file).path.clone()).collect();
    for name in [MANIFEST, R01, R01_CHECK, STOP, JAMS].into_iter().chain(stored.iter().map(String::as_str)) {
        grant = grant.read(name, &repository().join(name)).expect("a repository file");
    }
    grant
        .read(MENU, &folder.join("menu.json"))
        .and_then(|grant| grant.read(SUPPORTED, &folder.join("supported.json")))
        .expect("the scratch files")
        .write(BUNDLE_OUT, &folder.join("bundle.zip"))
        .write(LEAN_OUT, &folder.join("obligation.lean"))
}

/// The format packet's `supported-statement` vector: its body's canonical bytes, its StatementId and its expected
/// Lean source and digest.
fn supported() -> (Vec<u8>, String, String, String) {
    use c600_evidence::obligation::json;
    let vectors = json::parse(&read("docs/architecture/1.0/language/format-packet/vectors.json")).expect("JSON");
    let vector = vectors
        .get("obligations")
        .and_then(json::Json::as_array)
        .and_then(|all| all.iter().find(|v| v.get("id").and_then(json::Json::as_text) == Some("supported-statement")))
        .expect("the supported vector")
        .clone();
    let given = vector.get("given").expect("given");
    let body = json::canonical(given.get("body").expect("a body")).expect("canonical");
    let text = |value: &json::Json, path: &[&str]| -> String {
        let found = path.iter().fold(value, |value, key| value.get(key).expect("a field"));
        found.as_text().expect("text").to_owned()
    };
    let id = text(given, &["statement", "id", "content", "sha256"]);
    let expected = vector.get("expected").expect("expected");
    (body, id, text(expected, &["source"]), text(expected, &["sha256"]))
}

impl Panel {
    fn new() -> Panel {
        let folder = scratch("flow");
        let mut layer = layer(Profile::Research);
        c600_tools::workspace::install(&mut layer);
        let host = Host::new(loaded(), grant(&folder));
        host.serve(&mut layer).expect("a research session serves the panel's rows");
        Panel { layer, shell: Shell::new(Secret::fixed([7; 32]), "panel"), host, folder }
    }
}

/// What a new research session has beside its journal.
fn begin(folder: &Path) {
    std::fs::create_dir(folder.join("session/research")).expect("the research folder");
    for (name, bytes) in panel::files::first_indexes() {
        std::fs::write(folder.join("session/research").join(name), bytes).expect("an index");
    }
}

impl Panel<JournalStore> {
    /// The research session of `folder/session`, on the product's disk: a new one with [`grant`]'s files, or the one the
    /// folder holds, reopened in a new launch with no file granted.
    fn on_disk(folder: &Path, reopened: bool) -> Panel<JournalStore> {
        let disk = Box::new(FsDisk::new(&folder.join("session")).expect("the session folder"));
        let secret = Secret::launch();
        let kernel = loaded().kernel().clone();
        let mut layer = if reopened {
            let store = JournalStore::open(disk).expect("the journal opens");
            CommandLayer::open(kernel, panel::table(), secret.clone(), store).expect("the session reopens")
        } else {
            begin(folder);
            let store = JournalStore::create(disk).expect("a new journal");
            let (solved, none) = (kernel.solved(), kernel.protected_set(&[]).expect("no protected orbit"));
            let profile = Profile::Research;
            CommandLayer::new_with_profile(kernel, panel::table(), secret.clone(), store, "r", solved, none, profile)
        };
        assert_eq!(layer.recovery(), None);
        c600_tools::workspace::install(&mut layer);
        let mut host = Host::new(loaded(), if reopened { Grant::new() } else { grant(folder) });
        host.serve(&mut layer).expect("a research session serves the panel's rows");
        host.restore(&layer, &folder.join("session/research"));
        Panel { layer, shell: Shell::new(secret, "panel"), host, folder: folder.to_owned() }
    }
}

impl<S: Store> Panel<S> {
    /// A control's press: the row through the shell and the command layer, the host's run of every queued job, and
    /// the answer as the panel reads it.
    fn press(&mut self, row: &str, args: Json) -> (Receipt, Read) {
        let receipt = invoke(&mut self.shell, &mut self.layer, row, &args).expect("the shell sends the invocation");
        assert!(self.host.run_pending(&mut self.layer).is_empty(), "every queued job is the panel's");
        let read = self.host.read(&self.layer, &receipt);
        (receipt, read)
    }

    /// A press whose answer must be current (or empty), returning the answer. The answer names the revision its job
    /// read: the head when the row was pressed.
    fn answer(&mut self, row: &str, args: Json) -> (Receipt, Json) {
        let pressed = self.layer.revision().to_json().canonical();
        let (receipt, read) = self.press(row, args);
        assert!(matches!(read.state, D2::Current | D2::Empty), "{row}: {read:?}");
        let answer = read.answer.expect("an answer");
        assert_eq!(text_at(&answer, &["row"]), row);
        assert_eq!(text_of(at(&answer, &["revision"])), pressed, "{row}: computed at the revision it read");
        assert_eq!(text_at(&answer, &["research"]), self.host.research());
        (receipt, at(&answer, &["answer"]).clone())
    }

    /// Ends `job` in the layer, as the solver's stop does.
    fn stop(&mut self, job: u64) {
        let args = obj(&[("job", Json::Int(job as i64))]);
        let receipt = invoke(&mut self.shell, &mut self.layer, "job.stop", &args).expect("sent");
        assert!(matches!(receipt.status, Status::Completed(_)), "{receipt:?}");
    }

    fn failed(&mut self, row: &str, args: Json) -> &'static str {
        let (_, read) = self.press(row, args);
        match read.state {
            D2::Error { code } => code,
            other => panic!("{row}: {other:?}"),
        }
    }
}

/// The import of the four granted members of the corpus.
fn four_members() -> Json {
    obj(&[("manifest", t(MANIFEST)), ("members", texts(&[R01, R01_CHECK, STOP, JAMS]))])
}

/// The check of R01's claim group.
fn r01_check() -> Json {
    obj(&[
        ("group", t(R01_GROUP)),
        ("checker", t("s15.macro")),
        ("certificate", t(R01)),
        ("inputs", obj(&[("table", t(TABLE)), ("menu", t(MENU)), ("jams", t(JAMS))])),
        ("level", t("poses")),
        ("digest", t(R01_TABLE_DIGEST)),
        ("puzzle", t("jumbling")),
    ])
}

fn completion_kind(receipt: &Receipt, layer: &CommandLayer<MemoryStore>) -> &'static str {
    match layer.outcome(&receipt.command, &receipt.request).expect("an outcome").status {
        Status::Completed(completion) => completion.kind.name(),
        other => panic!("not completed: {other:?}"),
    }
}

// ------------------------------------------------------------------------------------------------------ tests

/// The panel's rows are LP5's block of the command table as the host serves it, eleven rows with the section 6 shapes,
/// and the two rows of a claim: none a commit or app row, none taking a token, preparing a preview or having a gate;
/// H-08 holds them as its fifth delta (owner, 23 November 2026, item 3.1), so the table is H-08's rows as H-08 has
/// them, none added twice, and the H-08 rows the panel invokes are in the table.
///
/// CT-LB5-11 (source, part: `research.obligation.export` is a `file` row that takes no token and has no gate, action
/// guard or preview, so an export reaches no commit gate; not run here: the export, which `panel_driver_end_to_end`
/// and `tests/obligation_export.rs` run).
/// CT-RTE-23 (source, part: the same row shape, which gives an export no commit authority; not run here: the export).
#[test]
fn panel_rows_are_lp5s_block_of_the_command_table() {
    let table = panel::table();
    let h08 = c600_command::Table::h08();
    for row in h08.rows() {
        assert_eq!(table.row(&row.id), Some(row), "{} is H-08's", row.id);
    }
    assert_eq!(table.rows().count(), h08.rows().count());
    let delta = c600_session::persist::codec::parse(panel::DELTA.as_bytes()).expect("the block reads");
    assert_eq!(text_at(&delta, &["format"]), "c600-command-rows-delta-1");
    assert!(items(at(&delta, &["amend"])).is_empty(), "the block amends no row");
    let ids: Vec<&str> = items(at(&delta, &["add"])).iter().map(|row| text_at(row, &["id"])).collect();
    let claims = [panel::rows::CLAIM_MAKE, panel::rows::CLAIM_EDIT];
    assert_eq!([&ids[..], &claims].concat(), ROWS.iter().map(|row| row.id).collect::<Vec<_>>());
    for row in &ROWS {
        let stored = table.row(row.id).expect("the row is in the table");
        assert_eq!(h08.row(row.id), Some(stored), "{} is H-08's own row", row.id);
        assert_eq!((stored.kind, stored.lane, stored.undo), (row.kind, row.lane, row.undo), "{}", row.id);
        let arguments: Vec<(&str, &str)> = stored.arguments.iter().map(|(n, t)| (n.as_str(), t.as_str())).collect();
        assert_eq!(arguments, row.arguments, "{}", row.id);
        assert!(!matches!(row.kind, Kind::Commit | Kind::App), "{}", row.id);
        assert!(!stored.takes_token() && stored.gates.is_empty() && stored.action_guard.is_none(), "{}", row.id);
        assert_eq!(stored.preview, PreviewRule::None, "{}", row.id);
        // A claim is written at once, as a record is; the other rows that are no reads are jobs.
        let job = row.kind != Kind::Query && !claims.contains(&row.id);
        assert_eq!((stored.job, row.lane), (job, if job { Lane::Program } else { Lane::None }), "{}", row.id);
        assert_eq!(row.undo, UndoClass::None, "{}", row.id);
    }
    for id in H08_ROWS {
        assert_eq!(table.row(id), h08.row(id), "{id} is H-08's");
        assert!(table.row(id).is_some(), "{id}");
    }
}

/// A solving session gets none of the panel: the host refuses to serve it with `LG3:capability.grant_mismatch` and
/// serves nothing, so the rows stay H-08's unserved rows and no job reaches the host. The research library's searching
/// entries stay its four research tier candidates; no panel row runs a library entry.
#[test]
fn a_solving_session_is_served_no_panel_row() {
    let mut layer = layer(Profile::Solving);
    let host = Host::new(loaded(), Grant::new());
    let refused = host.serve(&mut layer).expect_err("refused");
    assert_eq!(refused.code, "LG3:capability.grant_mismatch");
    for row in &ROWS {
        assert!(layer.table().row(row.id).expect("in the table").overlay.is_none(), "{} is not served", row.id);
    }
    let mut shell = Shell::new(Secret::fixed([7; 32]), "solving");
    let receipt = invoke(&mut shell, &mut layer, panel::rows::CLAIMS, &obj(&[]));
    if let Ok(receipt) = receipt {
        assert!(!matches!(receipt.status, Status::Running(_) | Status::Completed(_)), "{receipt:?}");
    }
    assert!(layer.take_program_job().is_none(), "no job reaches a host");
    let tier: Vec<&str> = c600_library::research::research_tier_rows().iter().map(|row| row.entry).collect();
    assert_eq!(
        tier,
        [
            "Restricted word search",
            "Search reductions and gates",
            "Strategies, selectors and ranks",
            "Admitted-domain membership"
        ]
    );
    assert!(ROWS.iter().all(|row| !row.id.starts_with("library.")), "no panel row is a library row");
    assert_eq!(MODULE, "research.panel");
}

/// D2's pending states: a pressed row reads `loading` until the host has run its job; a job row pressed while the
/// program lane holds another reads `busy` with the lane's code, while a read on the `none` lane still queues; then
/// both queued rows complete as current.
#[test]
fn a_queued_row_reads_loading_and_a_full_lane_reads_busy() {
    let mut p = Panel::new();
    let import = obj(&[("manifest", t(MANIFEST)), ("members", texts(&[R01]))]);
    let queued = invoke(&mut p.shell, &mut p.layer, panel::rows::IMPORT, &import).expect("sent");
    assert_eq!(p.host.read(&p.layer, &queued).state, D2::Loading { job: queued.job });
    let bundle = obj(&[("records", texts(&[R01])), ("destination", t(BUNDLE_OUT))]);
    let full = invoke(&mut p.shell, &mut p.layer, panel::rows::BUNDLE, &bundle).expect("sent");
    assert_eq!(p.host.read(&p.layer, &full).state, D2::Busy { code: code::LANE_FULL });
    let read = invoke(&mut p.shell, &mut p.layer, panel::rows::OBLIGATIONS, &obj(&[])).expect("sent");
    assert!(matches!(p.host.read(&p.layer, &read).state, D2::Loading { .. }));
    assert!(p.host.run_pending(&mut p.layer).is_empty());
    assert_eq!(p.host.read(&p.layer, &queued).state, D2::Current);
    // The read ran after the import was published, from the same research data.
    assert_eq!(p.host.read(&p.layer, &read).state, D2::Current);
    assert!(!p.folder.join("bundle.zip").exists(), "the refused export wrote nothing");
    // A queued row that `job.stop` ends never reaches the host, and what the host holds stays.
    let research = p.host.research();
    let queued = invoke(&mut p.shell, &mut p.layer, panel::rows::IMPORT, &import).expect("sent");
    p.stop(queued.job.expect("a job"));
    assert!(p.layer.take_program_job().is_none(), "no job is left");
    assert_eq!(p.host.read(&p.layer, &queued).state, D2::Error { code: code::BY_USER });
    assert_eq!(p.host.research(), research);
}

/// The panel's flow end to end, with fresh data: the palette; the inventory before and after an import of four granted
/// members of the corpus; the claims with LB5.14's preflight; a KN6 check job of R01's claim group; its report, the
/// group's evidence word and the runs; a reproduction; the check bundle and the obligation exports; and the stale
/// answers after the revision or the research data moved. Every answer carries the revision it was computed at.
///
/// R10 has no indexed conformance test; these markers name the parts of other pieces' tests that the flow runs.
///
/// CT-LB5-11 (source, part: the row writes the supported statement's exact text only to a file granted for writing,
/// and an ungranted destination and two statements with no body write nothing; not run here: the refusal vectors and
/// the checks that an export changes no evidence, claim or revision, which `tests/obligation_export.rs` runs).
/// CT-PS1-26 (source, part: the format packet's supported statement exported byte for byte, with its SHA-256, through
/// a granted file, and statements with no body refused with `LB5:input.obligation_untranslatable`, writing nothing; not
/// run here: the unknown-symbol, wrong-arity and named-statement vectors at the row, which
/// `tests/obligation_export.rs` runs).
/// CT-RTE-23 (source, part: the export through LB5.18's file grant; not run here: its format, pins and the checks that
/// it promotes no claim, which `tests/obligation_export.rs` runs).
/// CT-ERR-19 (source, part: a refused `research.obligation.export` writes no file; not run here: the codes' owning
/// chapters, refusal form and retries, which `c600-evidence/tests/obligation.rs` runs).
/// CT-LB5-06 (source, part: LB5.14's preflight at the claims row, R01's group ready and q11 unavailable with its
/// missing dependency and its label word for word, a check of q11 refused before anything runs, and an import adding
/// no check; not run here: stage 19's digests, tables and certificates).
/// CT-DET-24 (source, part: the archive's runs listed as recorded, stage 15's stop among them, each reproducing as
/// `not run`, and R01 counted only through a check job of its own, with that job's scope; not run here: the
/// data-only archive of stage 19).
#[test]
fn panel_driver_end_to_end() {
    let mut p = Panel::new();

    // The palette: every panel row is available once served, and one that is not built says so; it grants nothing.
    let palette = panel::palette(&p.layer);
    assert_eq!(&palette.revision, p.layer.revision());
    for row in &ROWS {
        let expected = if UNBUILT.contains(&row.id) { Err(code::ROW_NOT_BUILT) } else { Ok(()) };
        assert_eq!(palette.answer(row.id, &c600_command::Binding::Computed), Some(expected), "{}", row.id);
    }
    let claim = obj(&[("claim", obj(&[("sentence", t("s"))]))]);
    let pressed = invoke(&mut p.shell, &mut p.layer, panel::rows::CLAIM_MAKE, &claim).expect("sent");
    assert_eq!(pressed.status.code(), Some(code::ROW_NOT_BUILT), "{:?}", pressed.status);
    for id in H08_ROWS {
        // The command layer builds no `session.branch.select`, and `job.stop` has no job to end yet.
        let answer = palette.answer(id, &c600_command::Binding::Computed);
        assert_eq!(answer, Some(Err(code::ROW_NOT_BUILT)), "{id}");
    }

    // Before an import the inventory is empty.
    let (early, read) = p.press(panel::rows::INVENTORY, obj(&[]));
    assert_eq!(read.state, D2::Empty);
    assert_eq!(at(read.answer.as_ref().expect("an answer"), &["answer"]), &Json::Null);

    // The import publishes the granted members; it is a file row, so the revision stays and the research data moves.
    let head = p.layer.revision().clone();
    let (receipt, imported) = p.answer(
        panel::rows::IMPORT,
        obj(&[("manifest", t(MANIFEST)), ("members", texts(&[R01, R01_CHECK, STOP, JAMS]))]),
    );
    assert_eq!(completion_kind(&receipt, &p.layer), "file");
    assert_eq!(p.layer.revision(), &head);
    assert_eq!(text_at(&imported, &["manifest", "name"]), MANIFEST);
    let stale = p.host.read(&p.layer, &early);
    assert_eq!(stale.state, D2::Stale { at: Some(head.clone()), research_moved: true });

    // An ungranted member refuses the import, which publishes nothing.
    let research = p.host.research();
    let refused =
        p.failed(panel::rows::IMPORT, obj(&[("manifest", t(MANIFEST)), ("members", texts(&["not/granted.json"]))]));
    assert_eq!(refused, code::NOT_GRANTED);
    assert_eq!(p.host.research(), research);

    // Before any check the runs list only the archive's runs as recorded, which is something to show.
    let (_, read) = p.press(panel::rows::RUNS, obj(&[]));
    assert_eq!(read.state, D2::Current, "archived runs are listed");
    let answer = read.answer.expect("an answer");
    assert!(items(at(&answer, &["answer", "rows"])).is_empty());
    assert!(!items(at(&answer, &["answer", "archived"])).is_empty());

    // The inventory of stage 15: each record with its Git blob, SHA-256, format and its integrity, recognition and
    // interpretation as separate results.
    let (_, inventory) = p.answer(panel::rows::INVENTORY, obj(&[("stage", Json::Int(15))]));
    let rows = items(at(&inventory, &["rows"]));
    assert!(rows.iter().all(|row| at(row, &["stage"]) == &Json::Int(15)));
    let r01 = rows.iter().find(|row| text_at(row, &["name"]) == R01).expect("R01 is listed");
    assert_eq!(text_at(r01, &["git_blob"]), "ec847b1c900fae35b3b3d92743b553e3c99a3a49");
    assert_eq!(text_at(r01, &["sha256"]), "8d1fc7758ba20766ba927f5ac405a6a3ffcb5e6e31f03a408b4660c138ec45f5");
    assert_eq!(at(r01, &["present"]), &Json::Bool(true));
    assert_eq!(text_at(r01, &["integrity"]), "pass");
    assert_eq!(text_at(r01, &["recognition"]), "declared");
    assert!(rows.iter().any(|row| at(row, &["present"]) == &Json::Bool(false)), "ungranted members are listed");
    assert!(!rows.iter().any(|row| text_at(row, &["name"]) == JAMS), "stage 16's member is not stage 15's");

    // The claims: R01's group is ready, q11 is unavailable with its label word for word, and a preflight is no verdict.
    let (before, claims) = p.answer(panel::rows::CLAIMS, obj(&[("group", t(R01_GROUP))]));
    let group = &items(at(&claims, &["rows"]))[0];
    assert_eq!(text_at(group, &["preflight", "kind"]), "ready");
    let checkers: Vec<&str> =
        items(at(group, &["preflight", "checkers"])).iter().map(|c| text_at(c, &["id"])).collect();
    assert_eq!(checkers, ["s15.macro"]);
    assert_eq!(at(group, &["latest_check"]), &Json::Null);
    let (_, q11) = p.answer(panel::rows::CLAIMS, obj(&[("group", t(Q11))]));
    let q11 = &items(at(&q11, &["rows"]))[0];
    assert_eq!(text_at(q11, &["preflight", "kind"]), "unavailable");
    let reasons: Vec<&str> = items(at(q11, &["preflight", "reasons"])).iter().map(|r| r.as_text().unwrap()).collect();
    assert!(reasons.contains(&"dependency_missing"), "{reasons:?}");
    assert_eq!(text_at(q11, &["label"]), "PASS_SHORTENED_THREE_BLOCK_WITNESS_AND_Q11_DEPTH3");
    assert_eq!(at(q11, &["latest_check"]), &Json::Null);

    // A check of a group whose preflight is unavailable is refused before anything runs.
    let refused = p.failed(
        panel::rows::CHECK,
        obj(&[
            ("group", t(Q11)),
            ("checker", t("s15.macro")),
            ("certificate", t(R01)),
            ("inputs", obj(&[])),
            ("level", t("poses")),
            ("digest", t(R01_TABLE_DIGEST)),
            ("puzzle", t("jumbling")),
        ]),
    );
    assert_eq!(refused, code::NOT_GRANTED, "q11's missing input is a dependency the host does not hold");

    // The check job of R01's group: a workspace row whose run record is its workspace record.
    let (receipt, run) = p.answer(panel::rows::CHECK, r01_check());
    assert_eq!(completion_kind(&receipt, &p.layer), "workspace");
    assert_eq!(p.layer.revision().workspace, head.workspace + 1, "the run record is one workspace action");
    assert_eq!(text_at(&run, &["outcome"]), "completed");
    assert_eq!(text_at(&run, &["reading", "kind"]), "complete");
    assert_eq!(text_at(&run, &["branch", "digest"]), R01_TABLE_DIGEST);
    let check = &items(at(&run, &["checks"]))[0];
    assert_eq!(text_at(check, &["checker", "id"]), "s15.macro");
    assert_eq!(text_at(check, &["verdict", "kind"]), "pass");
    let sha = text_at(&run, &["run"]).to_owned();
    let record = p.layer.record(&format!("research.run/{sha}")).expect("the run record is a workspace record");
    let payload = c600_session::persist::codec::parse(record.payload.canonical().as_bytes()).expect("JSON");
    assert_eq!(c600_digest::sha256_hex(text_at(&payload, &["record"]).as_bytes()), sha);

    // The claims answer from before the check is stale: the revision moved and so did the research data.
    let stale = p.host.read(&p.layer, &before);
    assert!(matches!(stale.state, D2::Stale { at: Some(_), research_moved: true }), "{stale:?}");
    assert!(stale.answer.is_some(), "a stale answer is still shown, marked stale");
    let (_, claims) = p.answer(panel::rows::CLAIMS, obj(&[("group", t(R01_GROUP))]));
    let latest = at(&items(at(&claims, &["rows"]))[0], &["latest_check"]);
    assert_eq!(text_at(latest, &["run"]), sha);
    assert_eq!(text_at(&items(at(latest, &["verdicts"]))[0], &["kind"]), "pass");
    assert_eq!(text_at(&items(at(&claims, &["rows"]))[0], &["preflight", "kind"]), "ready", "preflight is unchanged");

    // The check's KN6 report, steppable without the producer, with the checker's source digest.
    let (_, report) = p.answer(panel::rows::REPORT, obj(&[("run", t(&sha)), ("check", Json::Int(0))]));
    let source = c600_checkers::archive::find("s15.macro").expect("registered").checker.sources.identity().source;
    assert_eq!(text_at(&report, &["checker", "source"]), source);
    assert_eq!(text_at(&report, &["report", "verdict", "kind"]), "pass");
    assert!(!items(at(&report, &["report", "trace"])).is_empty(), "the checker's own trace");
    assert_eq!(p.failed(panel::rows::REPORT, obj(&[("run", t(&sha)), ("check", Json::Int(1))])), code::ARGUMENT_FORM);

    // The group's evidence word: at the key the run covers, where the run's report is admitted through the job, a
    // finite instance on one instance; at the binding's key, scoped to the record's bytes, which no check covers, open.
    let (_, word) = p.answer(panel::rows::WORD, obj(&[("group", t(R01_GROUP))]));
    let words = items(at(&word, &["rows"]));
    assert_eq!(words.len(), 2);
    assert_eq!(at(&words[0], &["run"]), &Json::Null);
    assert_eq!(text_at(&words[0], &["scope", "input", "role"]), "bytes");
    assert_eq!(text_at(&words[0], &["word", "word"]), "open");
    assert_eq!(text_at(&words[1], &["run"]), sha);
    assert_eq!(at(&words[1], &["admitted", "leaves"]), &Json::Int(1));
    assert_eq!(text_at(&words[1], &["scope", "input", "role"]), "poses");
    assert_eq!(text_at(&words[1], &["scope", "input", "sha256"]), R01_TABLE_DIGEST);
    assert_eq!(text_at(&words[1], &["word", "word"]), "finite instance");
    assert_eq!(text_at(&words[1], &["word", "scope_phrase"]), "on one instance");
    assert_eq!(text_at(&words[0], &["scope", "identity"]), text_at(&words[1], &["scope", "identity"]));

    // The runs: the check job, then the archive's runs as recorded, which reproduce as not run.
    let (_, runs) = p.answer(panel::rows::RUNS, obj(&[]));
    assert_eq!(text_at(&items(at(&runs, &["rows"]))[0], &["run"]), sha);
    let archived = items(at(&runs, &["archived"]));
    assert!(archived.iter().any(|run| text_at(run, &["member"]) == STOP && at(run, &["stop"]) == &Json::Bool(true)));
    assert!(archived.iter().all(|run| text_at(run, &["reproduction", "kind"]) == "not_run"));

    // The reproduction: the same payload, byte for byte, written as a workspace record.
    let workspace = p.layer.revision().workspace;
    let (receipt, again) = p.answer(panel::rows::REPRODUCE, obj(&[("run", t(&sha))]));
    assert_eq!(completion_kind(&receipt, &p.layer), "workspace");
    assert_eq!(p.layer.revision().workspace, workspace + 1);
    assert_eq!(text_at(&again, &["answer", "kind"]), "same");
    assert!(p.layer.record(&format!("research.reproduction/{sha}")).is_some());
    let (_, runs) = p.answer(panel::rows::RUNS, obj(&[("group", t(R01_GROUP))]));
    assert_eq!(text_at(&items(at(&runs, &["rows"]))[0], &["reproduction", "kind"]), "same");
    let unknown = "0".repeat(64);
    assert_eq!(p.failed(panel::rows::REPRODUCE, obj(&[("run", t(&unknown))])), code::NAMED_OBJECT_INVALID);

    // The check bundle of R01 with its stored inputs, written to the granted file only.
    let (receipt, bundle) =
        p.answer(panel::rows::BUNDLE, obj(&[("records", texts(&[R01])), ("destination", t(BUNDLE_OUT))]));
    assert_eq!(completion_kind(&receipt, &p.layer), "file");
    let zip = std::fs::read(p.folder.join("bundle.zip")).expect("the bundle is written");
    assert!(zip.starts_with(b"PK"));
    assert_eq!(text_at(&bundle, &["sha256"]), c600_digest::sha256_hex(&zip));
    assert_eq!(
        p.failed(panel::rows::BUNDLE, obj(&[("records", texts(&[R01])), ("destination", t(REFUSED_OUT))])),
        code::NOT_GRANTED
    );

    // The obligation export: the format packet's supported statement, byte for byte; R01's claim statement and a
    // statement with no body are untranslatable and write nothing; an ungranted destination writes nothing.
    let (_, statement, source, source_sha) = supported();
    let (_, exported) =
        p.answer(panel::rows::OBLIGATION, obj(&[("statement", t(&statement)), ("destination", t(LEAN_OUT))]));
    let written = std::fs::read(p.folder.join("obligation.lean")).expect("the obligation is written");
    assert_eq!(written, source.as_bytes());
    assert_eq!(text_at(&exported, &["sha256"]), source_sha);
    std::fs::remove_file(p.folder.join("obligation.lean")).expect("removed");
    let r01_statement = Bindings::edition_1().find(R01_GROUP).expect("R01's group").statement.id.clone();
    for refused in [r01_statement.as_str(), "1".repeat(64).as_str()] {
        let code = p.failed(panel::rows::OBLIGATION, obj(&[("statement", t(refused)), ("destination", t(LEAN_OUT))]));
        assert_eq!(code, "LB5:input.obligation_untranslatable", "{refused}");
        assert!(!p.folder.join("obligation.lean").exists(), "a refusal writes nothing");
    }
    let code = p.failed(panel::rows::OBLIGATION, obj(&[("statement", t(&statement)), ("destination", t(REFUSED_OUT))]));
    assert_eq!(code, code::NOT_GRANTED);
    assert!(!p.folder.join("refused.lean").exists());

    // The open obligations: stage 19's remaining obligations among the record-only anchors, and every export.
    let (_, obligations) = p.answer(panel::rows::OBLIGATIONS, obj(&[]));
    let anchors = items(at(&obligations, &["rows"]));
    assert!(anchors.iter().any(|row| text_at(row, &["group"]) == GLOBAL_OPEN));
    let exports = items(at(&obligations, &["exports"]));
    let results: Vec<&str> = exports.iter().map(|e| text_at(e, &["result", "kind"])).collect();
    assert_eq!(results, ["written", "refused", "refused"]);
}

/// A check that is stopped publishes nothing: the group's earlier check stays its latest one, the stopped check is no run
/// of the group, and it leaves no record (`docs/progress/1.0/k2-wiring-1-plan.md`, decision 5).
#[test]
fn a_stopped_check_leaves_the_earlier_result() {
    let mut p = Panel::new();
    p.answer(panel::rows::IMPORT, four_members());
    let (_, run) = p.answer(panel::rows::CHECK, r01_check());
    let sha = text_at(&run, &["run"]).to_owned();
    let (research, revision) = (p.host.research(), p.layer.revision().clone());
    let receipt = invoke(&mut p.shell, &mut p.layer, panel::rows::CHECK, &r01_check()).expect("sent");
    let job = p.layer.take_program_job().expect("the check is queued");
    p.host.stopper().cancel();
    let Ok(computed) = p.host.compute(job) else { panic!("the panel's job") };
    p.stop(receipt.job.expect("a job"));
    assert!(p.host.finish(&mut p.layer, computed).is_none(), "the layer holds the job no more");
    let read = p.host.read(&p.layer, &receipt);
    assert_eq!((read.status, read.state, read.answer), ("cancelled", D2::Error { code: code::BY_USER }, None));
    assert_eq!((p.host.research(), p.layer.revision()), (research, &revision), "nothing moved");
    let (_, claims) = p.answer(panel::rows::CLAIMS, obj(&[("group", t(R01_GROUP))]));
    let latest = at(&items(at(&claims, &["rows"]))[0], &["latest_check"]);
    assert_eq!((text_at(latest, &["run"]), text_at(latest, &["outcome"])), (sha.as_str(), "completed"));
    let (_, runs) = p.answer(panel::rows::RUNS, obj(&[("group", t(R01_GROUP))]));
    assert_eq!(items(at(&runs, &["rows"])).len(), 1, "the stopped check is no run");
    // A stopped reproduction leaves the earlier answer too, and the next job is not stopped by the spent handle.
    p.answer(panel::rows::REPRODUCE, obj(&[("run", t(&sha))]));
}

/// The one run that `research.runs` lists for R01's group.
fn r01_run<S: Store>(p: &mut Panel<S>) -> Json {
    let (_, runs) = p.answer(panel::rows::RUNS, obj(&[("group", t(R01_GROUP))]));
    let rows = items(at(&runs, &["rows"]));
    assert_eq!(rows.len(), 1);
    rows[0].clone()
}

/// The number of evidence words R01's group has: its binding's own, and one per run that counts.
fn r01_words<S: Store>(p: &mut Panel<S>) -> usize {
    let (_, word) = p.answer(panel::rows::WORD, obj(&[("group", t(R01_GROUP))]));
    items(at(&word, &["rows"])).len()
}

/// A reopened session has its imports, validated again, and lists its runs as recorded: a recorded run is no evidence
/// until it is run again from the bytes the session kept, with no file granted in this launch. The run that repeats it
/// has the first one's record, byte for byte.
#[test]
fn a_reopened_session_has_its_imports_and_its_recorded_runs() {
    let folder = scratch("reopen");
    let mut p = Panel::on_disk(&folder, false);
    p.answer(panel::rows::IMPORT, four_members());
    let (_, run) = p.answer(panel::rows::CHECK, r01_check());
    let sha = text_at(&run, &["run"]).to_owned();
    drop(p);

    let mut p = Panel::on_disk(&folder, true);
    assert_eq!(text_at(&items(at(p.host.restored(), &["imports"]))[0], &["state"]), "restored");
    let (_, inventory) = p.answer(panel::rows::INVENTORY, obj(&[("stage", Json::Int(15))]));
    let rows = items(at(&inventory, &["rows"]));
    let r01 = rows.iter().find(|row| text_at(row, &["name"]) == R01).expect("R01 is listed");
    assert_eq!((at(r01, &["present"]), text_at(r01, &["integrity"])), (&Json::Bool(true), "pass"));

    // The recorded run: what its record states, and no verdict, no report and no evidence word.
    let recorded = r01_run(&mut p);
    for field in ["run", "record", "group", "branch", "key", "outcome", "code", "outputs"] {
        assert_eq!(at(&recorded, &[field]), at(&run, &[field]), "{field}");
    }
    assert_eq!(text_at(&recorded, &["reading", "kind"]), "open");
    assert_eq!(text_at(&recorded, &["reading", "code"]), code::RESULT_GONE);
    let check = &items(at(&recorded, &["checks"]))[0];
    assert_eq!((text_at(check, &["checker", "id"]), at(check, &["verdict"])), ("s15.macro", &Json::Null));
    let (_, claims) = p.answer(panel::rows::CLAIMS, obj(&[("group", t(R01_GROUP))]));
    let latest = at(&items(at(&claims, &["rows"]))[0], &["latest_check"]);
    assert_eq!((text_at(latest, &["run"]), text_at(latest, &["reading", "kind"])), (sha.as_str(), "open"));
    assert!(items(at(latest, &["verdicts"])).is_empty());
    let report = obj(&[("run", t(&sha)), ("check", Json::Int(0))]);
    assert_eq!(p.failed(panel::rows::REPORT, report.clone()), code::RESULT_GONE);
    assert_eq!(r01_words(&mut p), 1);

    // No file is granted in this launch, and the run is reproduced from the bytes the session kept.
    assert_eq!(p.failed(panel::rows::IMPORT, four_members()), code::NOT_GRANTED);
    let (_, again) = p.answer(panel::rows::REPRODUCE, obj(&[("run", t(&sha))]));
    assert_eq!(text_at(&again, &["answer", "kind"]), "same");
    let live = r01_run(&mut p);
    for field in ["run", "record", "group", "branch", "key", "outcome", "code", "outputs", "reading", "checks"] {
        assert_eq!(at(&live, &[field]), at(&run, &[field]), "{field}");
    }
    let (_, report) = p.answer(panel::rows::REPORT, report);
    assert_eq!(text_at(&report, &["report", "verdict", "kind"]), "pass");
    assert_eq!(r01_words(&mut p), 2);
}

/// Kept bytes that are gone or changed are never used: the import is not restored and names the file, the run loses its
/// claim, says which evidence is not there, and its reproduction does not run.
#[test]
fn a_reopened_session_marks_changed_evidence_as_not_available() {
    let folder = scratch("changed");
    let mut p = Panel::on_disk(&folder, false);
    p.answer(panel::rows::IMPORT, four_members());
    let (_, run) = p.answer(panel::rows::CHECK, r01_check());
    let sha = text_at(&run, &["run"]).to_owned();
    drop(p);
    let kept = folder.join("session/research/files").join(c600_digest::sha256_hex(&read(R01)));
    let mut bytes = std::fs::read(&kept).expect("R01's bytes are kept");
    bytes[0] ^= 1;
    std::fs::write(&kept, bytes).expect("changed");

    let mut p = Panel::on_disk(&folder, true);
    let import = items(at(p.host.restored(), &["imports"]))[0].clone();
    assert_eq!((text_at(&import, &["state"]), at(&import, &["missing"])), ("not_available", &texts(&[R01])));
    let (_, read) = p.press(panel::rows::INVENTORY, obj(&[]));
    assert_eq!(read.state, D2::Empty, "no import is published");
    let lone_run = |p: &mut Panel<JournalStore>| {
        let (_, runs) = p.answer(panel::rows::RUNS, obj(&[]));
        let rows = items(at(&runs, &["rows"]));
        assert_eq!((rows.len(), text_at(&rows[0], &["run"]), at(&rows[0], &["group"])), (1, sha.as_str(), &Json::Null));
        rows[0].clone()
    };
    assert_eq!(text_at(&lone_run(&mut p), &["reading", "code"]), "LG4:input.repro_input_missing");
    let restored = &items(at(p.host.restored(), &["runs"]))[0];
    assert_eq!((text_at(restored, &["state"]), text_at(restored, &["lost_claim"])), ("not_available", R01_GROUP));
    let (_, claims) = p.answer(panel::rows::CLAIMS, obj(&[("group", t(R01_GROUP))]));
    assert_eq!(at(&items(at(&claims, &["rows"]))[0], &["latest_check"]), &Json::Null);
    let (_, again) = p.answer(panel::rows::REPRODUCE, obj(&[("run", t(&sha))]));
    assert_eq!(text_at(&again, &["answer", "kind"]), "not_run");
    assert_eq!(text_at(&lone_run(&mut p), &["reading", "kind"]), "open");
    assert_eq!(r01_words(&mut p), 1);
}

/// A workspace record that names a run but was not written by the research host, or does not hold what its name states, is
/// no run of the reopened session.
#[test]
fn a_record_of_another_provenance_is_no_run() {
    let folder = scratch("provenance");
    let mut p = Panel::on_disk(&folder, false);
    p.answer(panel::rows::IMPORT, four_members());
    let (_, run) = p.answer(panel::rows::CHECK, r01_check());
    let sha = text_at(&run, &["run"]).to_owned();
    let record = p.layer.record(&format!("research.run/{sha}")).expect("the run's record").clone();
    let write = |p: &mut Panel<JournalStore>, sha: &str, provenance: &str| {
        let payload = c600_session::persist::codec::parse(record.payload.canonical().as_bytes()).expect("FP.5 JSON");
        let name = format!("research.run/{sha}");
        let args = obj(&[("record", t(&name)), ("payload", payload), ("provenance", t(provenance))]);
        let receipt = invoke(&mut p.shell, &mut p.layer, "workspace.set", &args).expect("sent");
        assert!(matches!(receipt.status, Status::Completed(_) | Status::Committed(_)), "{receipt:?}");
    };
    // The same payload under the block of a program the solver wrote, and under a name that is not its digest.
    let other = record.provenance.replace("\"author\":\"built_in\"", "\"author\":\"own\"");
    assert_ne!(other, record.provenance);
    let another = "0".repeat(64);
    write(&mut p, &another, &record.provenance);
    write(&mut p, &sha, &other);
    drop(p);

    let mut p = Panel::on_disk(&folder, true);
    let runs = items(at(p.host.restored(), &["runs"])).to_vec();
    let mut codes: Vec<(&str, &str)> =
        runs.iter().map(|run| (text_at(run, &["run"]), text_at(run, &["code"]))).collect();
    let mut expected =
        [(another.as_str(), c600_archive::DIGEST_MISMATCH), (sha.as_str(), code::PROVENANCE_INCOMPATIBLE)];
    codes.sort();
    expected.sort();
    assert_eq!(codes, expected);
    assert!(runs.iter().all(|run| text_at(run, &["state"]) == "not_available"));
    let (_, listed) = p.answer(panel::rows::RUNS, obj(&[]));
    assert!(items(at(&listed, &["rows"])).is_empty());
    assert_eq!(p.failed(panel::rows::REPRODUCE, obj(&[("run", t(&sha))])), code::NAMED_OBJECT_INVALID);
}

/// A grant using only the public files shipped in this export (without the Python convention sources outside it).
fn exported_grant(folder: &Path) -> Grant {
    let menu = {
        let fixture = read("research/jumbling/fixtures/wj-I_a.json");
        let doc = c600_checkers::claims::document(&fixture).ok().expect("the fixture is JSON");
        doc.get("menu").expect("a menu").canonical().into_bytes()
    };
    std::fs::write(folder.join("menu.json"), menu).expect("the menu is written");
    std::fs::write(folder.join("supported.json"), supported().0).expect("the body is written");
    let mut grant = Grant::new();
    for name in [MANIFEST, R01, R01_CHECK, STOP, JAMS, TABLE] {
        grant = grant.read(name, &repository().join(name)).expect("an exported file");
    }
    grant
        .read(MENU, &folder.join("menu.json"))
        .and_then(|grant| grant.read(SUPPORTED, &folder.join("supported.json")))
        .expect("the scratch files")
        .write(BUNDLE_OUT, &folder.join("bundle.zip"))
        .write(LEAN_OUT, &folder.join("obligation.lean"))
}

/// Standalone check of R01 (no claim group) using the exported files: exercises `s15.macro`, `00021.json`, `jams.json`
/// and `wj-I_a.json`.
fn r01_standalone_check() -> Json {
    obj(&[
        ("checker", t("s15.macro")),
        ("certificate", t(R01)),
        ("inputs", obj(&[("table", t(TABLE)), ("menu", t(MENU)), ("jams", t(JAMS))])),
        ("level", t("poses")),
        ("digest", t(R01_TABLE_DIGEST)),
        ("puzzle", t("jumbling")),
    ])
}

fn exported_disk_panel(folder: &Path, reopened: bool) -> Panel<JournalStore> {
    let disk = Box::new(FsDisk::new(&folder.join("session")).expect("the session folder"));
    let secret = Secret::launch();
    let kernel = loaded().kernel().clone();
    let mut layer = if reopened {
        let store = JournalStore::open(disk).expect("the journal opens");
        CommandLayer::open(kernel, panel::table(), secret.clone(), store).expect("the session reopens")
    } else {
        begin(folder);
        let store = JournalStore::create(disk).expect("a new journal");
        let (solved, none) = (kernel.solved(), kernel.protected_set(&[]).expect("no protected orbit"));
        CommandLayer::new_with_profile(
            kernel,
            panel::table(),
            secret.clone(),
            store,
            "r",
            solved,
            none,
            Profile::Research,
        )
    };
    assert_eq!(layer.recovery(), None);
    c600_tools::workspace::install(&mut layer);
    let mut host = Host::owned(loaded().clone(), if reopened { Grant::new() } else { exported_grant(folder) });
    host.serve(&mut layer).expect("a research session serves the panel's rows");
    host.restore(&layer, &folder.join("session/research"));
    Panel { layer, shell: Shell::new(secret, "panel"), host, folder: folder.to_owned() }
}

/// Reopening a research session rejects malformed `reports` or `group` fields in a stored run record instead of
/// silently dropping them, and a stopped check whose cancel handle fired before `job.stop` still publishes nothing.
#[test]
fn exported_end_to_end_reopen_reproduce_cancel_and_malformed_record_rejection() {
    let folder = scratch("exported-e2e");
    let mut p = exported_disk_panel(&folder, false);

    // Import, check, reproduce, stale check, and cooperative cancel.
    let (early, _) = p.press(panel::rows::INVENTORY, obj(&[]));
    p.answer(panel::rows::IMPORT, four_members());
    assert!(matches!(p.host.read(&p.layer, &early).state, D2::Stale { research_moved: true, .. }));
    let (_, run) = p.answer(panel::rows::CHECK, r01_standalone_check());
    let sha = text_at(&run, &["run"]).to_owned();
    assert_eq!(text_at(&items(at(&run, &["checks"]))[0], &["verdict", "kind"]), "pass");
    let (_, report) = p.answer(panel::rows::REPORT, obj(&[("run", t(&sha)), ("check", Json::Int(0))]));
    assert_eq!(text_at(&report, &["report", "verdict", "kind"]), "pass");
    let (_, again) = p.answer(panel::rows::REPRODUCE, obj(&[("run", t(&sha))]));
    assert_eq!(text_at(&again, &["answer", "kind"]), "same");

    // Cooperative cancel before `finish`, even without `job.stop`, refuses and keeps the earlier run untouched.
    let before_research = p.host.research();
    let receipt = invoke(&mut p.shell, &mut p.layer, panel::rows::CHECK, &r01_standalone_check()).expect("sent");
    let job = p.layer.take_program_job().expect("queued");
    p.host.stopper().cancel();
    let Ok(computed) = p.host.compute(job) else { panic!("panel job") };
    let _ = p.host.finish(&mut p.layer, computed);
    assert_eq!(p.host.read(&p.layer, &receipt).state, D2::Error { code: code::BY_USER });
    assert_eq!(p.host.research(), before_research, "a cooperatively stopped check publishes nothing");

    // Write a run record with a non-text entry in `reports` under a matching digest (using a second folder for `group`).
    let good = p.layer.record(&format!("research.run/{sha}")).expect("record").clone();
    let base_payload = c600_session::persist::codec::parse(good.payload.canonical().as_bytes()).expect("JSON");
    drop(p);

    // Reopen with zero grants: valid import + run restore, and reproduce produces equal results.
    let mut p = exported_disk_panel(&folder, true);
    assert_eq!(text_at(&items(at(p.host.restored(), &["imports"]))[0], &["state"]), "restored");
    let (_, again) = p.answer(panel::rows::REPRODUCE, obj(&[("run", t(&sha))]));
    assert_eq!(text_at(&again, &["answer", "kind"]), "same");
    let (_, report) = p.answer(panel::rows::REPORT, obj(&[("run", t(&sha)), ("check", Json::Int(0))]));
    assert_eq!(text_at(&report, &["report", "verdict", "kind"]), "pass");

    // Now overwrite `research.run/{sha}` with malformed `reports` (contains null): must be rejected as PERSISTENCE_FORMAT.
    let mut bad_reports = base_payload.clone();
    if let Json::Object(ref mut map) = bad_reports {
        if let Some(Json::List(ref mut list)) = map.get_mut("reports") {
            list.push(Json::Null);
        }
    }
    let write_record = |p: &mut Panel<JournalStore>, payload: Json| {
        let args = obj(&[
            ("record", t(&format!("research.run/{sha}"))),
            ("payload", payload),
            ("provenance", t(&good.provenance)),
        ]);
        let r = invoke(&mut p.shell, &mut p.layer, "workspace.set", &args).expect("sent");
        assert!(matches!(r.status, Status::Completed(_) | Status::Committed(_)), "{r:?}");
    };
    write_record(&mut p, bad_reports);
    drop(p);

    let mut p = exported_disk_panel(&folder, true);
    let entry = items(at(p.host.restored(), &["runs"])).iter().find(|r| text_at(r, &["run"]) == sha).expect("listed");
    assert_eq!(text_at(entry, &["state"]), "not_available");
    assert_eq!(text_at(entry, &["code"]), code::PERSISTENCE_FORMAT);

    // Now overwrite `research.run/{sha}` with a non-text `group` (int): must also be rejected as PERSISTENCE_FORMAT.
    let mut bad_group = base_payload;
    if let Json::Object(ref mut map) = bad_group {
        map.insert("group".to_owned(), Json::Int(42));
    }
    write_record(&mut p, bad_group);
    drop(p);

    let p = exported_disk_panel(&folder, true);
    let entry = items(at(p.host.restored(), &["runs"])).iter().find(|r| text_at(r, &["run"]) == sha).expect("listed");
    assert_eq!(text_at(entry, &["state"]), "not_available");
    assert_eq!(text_at(entry, &["code"]), code::PERSISTENCE_FORMAT);
}

#[test]
fn p8_02_grants_exclude_session_storage_even_after_binding() {
    let folder = scratch("storage");
    let disk = folder.join("other");
    std::fs::create_dir_all(disk.join("objects")).unwrap();
    let target = disk.join("objects/export");
    let old = Grant::new().write("d", &target);
    std::fs::write(disk.join("journal"), b"journal").unwrap();
    std::fs::write(disk.join("lock"), b"").unwrap();
    assert!(Grant::new().read("j", &disk.join("objects/../journal")).is_err());
    assert!(Grant::new().write("d", &target).writable("d").is_err());
    assert!(old.writable("d").is_err());
    // The native C test exercises the bridge's handle check on Windows.
    #[cfg(unix)]
    {
        let alias = folder.join("alias");
        std::fs::hard_link(disk.join("journal"), &alias).unwrap();
        assert!(Grant::new().read("j", &alias).is_err());
        assert!(Grant::new().write("d", &alias).writable("d").is_err());
    }
    assert_eq!(std::fs::read(disk.join("journal")).unwrap(), b"journal");
}

#[test]
fn p8_03_same_number_does_not_authorize_another_layer_or_receipt() {
    let mut p = Panel::new();
    let mut q = Panel::new();
    let a = invoke(&mut p.shell, &mut p.layer, panel::rows::INVENTORY, &obj(&[])).unwrap();
    let b = invoke(&mut q.shell, &mut q.layer, panel::rows::INVENTORY, &obj(&[("stage", Json::Int(15))])).unwrap();
    assert_eq!(a.job, b.job);
    let job = p.layer.take_program_job().unwrap();
    let other = q.layer.take_program_job().unwrap();
    let Ok(done) = p.host.compute(job) else { panic!() };
    assert!(p.host.finish(&mut q.layer, done).is_none());
    assert_eq!(q.layer.live_jobs()[0].id, other.job);
    assert!(q.host.run(&mut q.layer, other).is_ok());
    let finished = q.layer.outcome(&b.command, &b.request).unwrap();
    assert!(q.host.read(&q.layer, &finished).answer.is_some());
    assert!(q.host.read(&layer(Profile::Solving), &finished).answer.is_none());
    assert!(q.host.read(&layer(Profile::Research), &finished).answer.is_none());
}

#[test]
fn p8_04_cancel_before_finish_keeps_both_destinations_and_digest() {
    let mut p = Panel::new();
    p.answer(panel::rows::IMPORT, four_members());
    for (row, name, path, arg) in [
        (panel::rows::BUNDLE, BUNDLE_OUT, "bundle.zip", ("records", texts(&[R01]))),
        (panel::rows::OBLIGATION, LEAN_OUT, "obligation.lean", ("statement", t(&supported().1))),
    ] {
        let file = p.folder.join(path);
        std::fs::write(&file, b"old").unwrap();
        let before = p.host.research();
        let args = obj(&[("destination", t(name)), arg]);
        let r = invoke(&mut p.shell, &mut p.layer, row, &args).unwrap();
        let Ok(done) = p.host.compute(p.layer.take_program_job().unwrap()) else { panic!() };
        assert_eq!(std::fs::read(&file).unwrap(), b"old");
        p.stop(r.job.unwrap());
        assert!(p.host.finish(&mut p.layer, done).is_none());
        assert_eq!(std::fs::read(&file).unwrap(), b"old");
        assert_eq!(p.host.research(), before);
    }
}

#[test]
fn p8_06_rebinding_a_destination_changes_the_grant_without_disclosing_paths() {
    let mut p = Panel::new();
    let (before, _) = p.answer(panel::rows::INVENTORY, obj(&[]));
    p.host.grant_mut().add(Grant::new().write(BUNDLE_OUT, &p.folder.join("elsewhere.zip")));
    assert!(matches!(p.host.read(&p.layer, &before).state, D2::Stale { research_moved: true, .. }));
    assert!(!text_of(&p.host.grant().json()).contains("elsewhere"));
}

fn forged_run(tag: &str, group: bool) {
    let folder = scratch(tag);
    let mut p = exported_disk_panel(&folder, false);
    let (_, run) = p.answer(panel::rows::CHECK, r01_standalone_check());
    let sha = text_at(&run, &["run"]);
    let value = p.layer.record(&format!("research.run/{sha}")).unwrap().clone();
    let mut payload = c600_session::persist::codec::parse(value.payload.canonical().as_bytes()).unwrap();
    let Json::Object(fields) = &mut payload else { panic!() };
    let mut key = sha.to_owned();
    if group {
        fields.insert("group".into(), t(R01_GROUP));
    } else {
        let bytes = fields["record"].as_text().unwrap().replace("\"author\":\"built_in\"", "\"author\":\"own\"");
        c600_session::persist::run::Record::read(bytes.as_bytes()).expect("structurally valid");
        key = c600_digest::sha256_hex(bytes.as_bytes());
        assert_ne!(sha, key);
        fields.insert("record".into(), t(&bytes));
    }
    let args = obj(&[
        ("record", t(&format!("research.run/{key}"))),
        ("payload", payload),
        ("provenance", t(&value.provenance)),
    ]);
    let r = invoke(&mut p.shell, &mut p.layer, "workspace.set", &args).unwrap();
    assert!(matches!(r.status, Status::Completed(_) | Status::Committed(_)));
    drop(p);
    let mut p = exported_disk_panel(&folder, true);
    let entry = items(at(p.host.restored(), &["runs"])).iter().find(|r| text_at(r, &["run"]) == key).unwrap();
    assert_eq!(text_at(entry, &["state"]), "not_available");
    if !group {
        assert_eq!(text_at(entry, &["code"]), code::PROVENANCE_INCOMPATIBLE);
    }
    assert_eq!(p.failed(panel::rows::REPRODUCE, obj(&[("run", t(&key))])), code::NAMED_OBJECT_INVALID);
}

#[test]
fn p8_07_standalone_cannot_gain_a_group_without_preflight() {
    forged_run("preflight", true);
}

#[test]
fn p8_08_own_embedded_record_with_builtin_wrapper_is_unavailable() {
    forged_run("embedded", false);
}

#[test]
fn p8_09_equal_records_keep_occurrences_and_group_order() {
    let folder = scratch("occurrences");
    let mut p = Panel::on_disk(&folder, false);
    let (_, a) = p.answer(panel::rows::CHECK, r01_check());
    let (_, b) = p.answer(panel::rows::CHECK, r01_standalone_check());
    assert_eq!(at(&a, &["run"]), at(&b, &["run"]));
    drop(p);
    let mut p = Panel::on_disk(&folder, true);
    let (_, runs) = p.answer(panel::rows::RUNS, obj(&[]));
    let rows = items(at(&runs, &["rows"]));
    assert_eq!(rows.len(), 2);
    assert_eq!(at(&rows[0], &["group"]), &t(R01_GROUP));
    assert_eq!(at(&rows[1], &["group"]), &Json::Null);
    p.answer(panel::rows::REPRODUCE, obj(&[("run", at(&a, &["run"]).clone())]));
    let (_, runs) = p.answer(panel::rows::RUNS, obj(&[]));
    assert_eq!(items(at(&runs, &["rows"])).len(), 2);
}

#[test]
fn p8_11_cancel_import_before_validation_keeps_storage_empty() {
    let folder = scratch("cancel-import");
    let mut p = exported_disk_panel(&folder, false);
    let before = p.host.research();
    p.host.stopper().cancel();
    assert_eq!(p.failed(panel::rows::IMPORT, four_members()), code::BY_USER);
    assert!(!folder.join("session/research/files").exists());
    assert_eq!(p.host.research(), before);
    // Cancel after the validator has returned, before any file can be saved.
    let request = invoke(&mut p.shell, &mut p.layer, panel::rows::IMPORT, &four_members()).unwrap();
    let Ok(computed) = p.host.compute(p.layer.take_program_job().unwrap()) else { panic!() };
    p.host.stopper().cancel();
    p.host.finish(&mut p.layer, computed).unwrap();
    assert_eq!(p.host.read(&p.layer, &request).state, D2::Error { code: code::BY_USER });
    assert!(!folder.join("session/research/files").exists());
    assert_eq!(p.host.research(), before);
    p.answer(panel::rows::IMPORT, four_members());
}

#[test]
fn p8_13_missing_corrupt_and_replaced_indexes_cannot_be_overwritten() {
    for damage in
        [None, Some(b"bad".as_slice()), Some(br#"{"format":"c600-research-imports-draft-1","imports":[]}"#.as_slice())]
    {
        let folder = scratch("lost-import");
        let mut p = exported_disk_panel(&folder, false);
        p.answer(panel::rows::IMPORT, four_members());
        drop(p);
        let index = folder.join("session/research/imports.json");
        if let Some(bytes) = damage {
            std::fs::write(&index, bytes).unwrap()
        } else {
            std::fs::remove_file(&index).unwrap()
        }
        let mut p = exported_disk_panel(&folder, true);
        assert!(items(at(p.host.restored(), &["imports"])).iter().any(|v| text_at(v, &["state"]) == "not_available"));
        p.host.grant_mut().add(exported_grant(&folder));
        assert_eq!(p.failed(panel::rows::IMPORT, four_members()), code::PERSISTENCE_FORMAT);
        assert_eq!(std::fs::read(index).ok().as_deref(), damage);
    }
}

#[test]
fn p8_14_last_valid_answer_survives_the_window() {
    let mut p = Panel::new();
    let (check, _) = p.answer(panel::rows::CHECK, r01_check());
    for _ in 0..panel::ANSWERS {
        p.answer(panel::rows::INVENTORY, obj(&[]));
    }
    assert_eq!(p.host.read(&p.layer, &check).state, D2::Current);
}

#[test]
fn p8_15_genuine_preview_token_and_live_tool_cannot_cross_profiles() {
    let mut solve = layer(Profile::Solving);
    let mut shell = Shell::new(Secret::fixed([7; 32]), "solver");
    let mut p = Panel::new();
    let draft = c600_checkers::claims::document(br#"{"draft":{"recipe":[{"kind":"word","moves":[1,2]}]}}"#).unwrap();
    let id = shell.invoke(&mut solve, "operation.preview", draft).unwrap().job.unwrap();
    solve.run_jobs();
    c600_command::HeadlessFrames::new().present(&mut shell, &mut solve, id).unwrap();
    let args = c600_checkers::claims::document(format!(r#"{{"preview":{id}}}"#).as_bytes()).unwrap();
    let token = shell.prepare(&solve, "operation.execute", args).unwrap();
    assert!(token.token.is_some());
    // Use a different launch and session for the rejecting side.
    let secret = Secret::launch();
    let k = loaded().kernel().clone();
    let mut other = CommandLayer::new_with_profile(
        k.clone(),
        panel::table(),
        secret,
        MemoryStore::default(),
        "separate",
        k.solved(),
        k.protected_set(&[]).unwrap(),
        Profile::Research,
    );
    let target = Host::new(loaded(), Grant::new());
    target.serve(&mut other).unwrap();
    let before = other.revision().clone();
    let refused = other.invoke(&c600_command::Caller::Shell, token.clone());
    assert!(matches!(refused.status, Status::Refused(_)));
    assert_eq!(other.revision(), &before);
    assert!(matches!(shell.send(&mut solve, token).status, Status::Committed(_)));

    let mut solve = layer(Profile::Solving);
    solve
        .register_overlay(
            "tool.full.run",
            Kind::Query,
            &[],
            c600_command::Overlay { module: "tools/full".into(), entry: "run".into() },
        )
        .unwrap();
    let foreign = invoke(&mut shell, &mut solve, "tool.full.run", &obj(&[])).unwrap();
    let actual = solve.take_program_job().unwrap();
    let local = invoke(&mut p.shell, &mut p.layer, panel::rows::INVENTORY, &obj(&[])).unwrap();
    assert_eq!(foreign.job, local.job);
    let Ok(done) = p.host.compute(p.layer.take_program_job().unwrap()) else { panic!() };
    assert!(p.host.finish(&mut solve, done).is_none());
    assert!(solve.live_jobs().iter().any(|j| j.id == actual.job && j.running));
    let value = c600_checkers::claims::document(b"99").unwrap();
    assert!(matches!(solve.finish_program_job(actual.job, Ok(value)).unwrap().status, Status::Completed(_)));
    assert_eq!(p.host.read(&p.layer, &local).state, D2::Loading { job: local.job });
}

#[test]
fn p8_07_missing_saved_convention_prevents_reproduction_as_claim_evidence() {
    let folder = scratch("missing-preflight");
    let mut p = Panel::on_disk(&folder, false);
    let (_, run) = p.answer(panel::rows::CHECK, r01_check());
    let sha = text_at(&run, &["run"]).to_owned();
    let bindings = Bindings::edition_1();
    let row = bindings.find(R01_GROUP).unwrap();
    let pin = bindings
        .stored(row)
        .into_iter()
        .map(|(i, _)| bindings.file(i))
        .find(|pin| ![R01, TABLE, JAMS, R01_CHECK, MENU].contains(&pin.path.as_str()))
        .expect("a convention file");
    drop(p);
    std::fs::remove_file(folder.join("session/research/files").join(&pin.sha256)).unwrap();
    let mut p = Panel::on_disk(&folder, true);
    // The run lost its claim, not its own evidence: every input of the check itself is there, so it runs again, and even
    // then it counts for no group.
    let restored = &items(at(p.host.restored(), &["runs"]))[0];
    assert_eq!((text_at(restored, &["state"]), text_at(restored, &["lost_claim"])), ("recorded", R01_GROUP));
    let (_, again) = p.answer(panel::rows::REPRODUCE, obj(&[("run", t(&sha))]));
    assert_eq!(text_at(&again, &["answer", "kind"]), "same");
    let (_, runs) = p.answer(panel::rows::RUNS, obj(&[("group", t(R01_GROUP))]));
    assert!(items(at(&runs, &["rows"])).is_empty());
    assert_eq!(r01_words(&mut p), 1);
}

#[test]
fn p8_06_changed_grant_between_compute_and_finish_cannot_redirect_a_write() {
    let mut p = Panel::new();
    let args = obj(&[("statement", t(&supported().1)), ("destination", t(LEAN_OUT))]);
    let request = invoke(&mut p.shell, &mut p.layer, panel::rows::OBLIGATION, &args).unwrap();
    let Ok(done) = p.host.compute(p.layer.take_program_job().unwrap()) else { panic!() };
    let other = p.folder.join("new.lean");
    p.host.grant_mut().add(Grant::new().write(LEAN_OUT, &other));
    p.host.finish(&mut p.layer, done).unwrap();
    assert_eq!(p.host.read(&p.layer, &request).state, D2::Error { code: code::NOT_GRANTED });
    assert!(!p.folder.join("obligation.lean").exists() && !other.exists());
}
