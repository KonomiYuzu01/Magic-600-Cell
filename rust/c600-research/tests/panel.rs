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
//! `operation.preview` is the solving profile's); `session.branch.select`, which needs a second line; Lean,
//! which no test runs (LP5-2). `job.stop` ends a queued row and a running check here (K2 P1 built it, K2 P8 uses it).
//! The reopened sessions are on the product's disk, in the scratch folder.
//!
//! The last part is the researcher's own claims (ADR-D02.44, package P9-H): the two rows that write them, what
//! `research.claims` reads of them, and the files of their pictures. Their record's rules are `tests/claims.rs`'s.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

use c600_archive::bindings::Bindings;
use c600_checkers::engines::Loaded;
use c600_command::{
    code, Budget, Caller, CommandLayer, Error, Invocation, JobOutput, Kind, Lane, MemoryStore, Overlay, PreviewRule,
    Profile, Receipt, RecordValue, Secret, Shell, Status, Store, UndoClass,
};
use c600_research::panel::{self, invoke, Grant, Host, Read, D2, H08_ROWS, MODULE, ROWS};
use c600_session::disk::{Disk, FsDisk};
use c600_session::fresh::{watch, Step};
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
        Panel::on(folder, reopened, disk, if reopened { Grant::new() } else { grant(folder) })
    }

    fn on(folder: &Path, reopened: bool, disk: Box<dyn Disk>, granted: Grant) -> Panel<JournalStore> {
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
        let mut host = Host::new(loaded(), granted);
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

    // The palette: every panel row is available once served, and it grants nothing.
    let palette = panel::palette(&p.layer);
    assert_eq!(&palette.revision, p.layer.revision());
    for row in &ROWS {
        assert_eq!(palette.answer(row.id, &c600_command::Binding::Computed), Some(Ok(())), "{}", row.id);
    }
    for id in H08_ROWS {
        // A research session has no other line for `session.branch.select`, and `job.stop` has no job to end yet.
        let answer = palette.answer(id, &c600_command::Binding::Computed);
        let why = if id == "job.stop" { code::JOB_NOT_LIVE } else { code::ROW_NOT_BUILT };
        assert_eq!(answer, Some(Err(why)), "{id}");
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

// ------------------------------------------------------------------------------------- the researcher's own claims

use c600_research::claims;
use panel::rows::{CLAIMS, CLAIM_EDIT, CLAIM_MAKE};

fn sentence(text: &str) -> Json {
    obj(&[("sentence", t(text))])
}

/// The arguments of a new claim. One that is written by hand leaves the origin out: no optional argument is null.
fn made(claim: Json, origin: Json) -> Json {
    match origin {
        Json::Null => obj(&[("claim", claim)]),
        origin => obj(&[("claim", claim), ("origin", origin)]),
    }
}

fn edited(id: &str, version: i64, edit: Json) -> Json {
    obj(&[("claim", obj(&[("record", t(&format!("claim/{id}"))), ("version", Json::Int(version))])), ("edit", edit)])
}

/// The reference that both rows answer: the one that the next edit takes.
fn reference(id: &str, version: i64) -> Json {
    obj(&[("claim", obj(&[("record", t(&format!("claim/{id}"))), ("version", Json::Int(version))]))])
}

fn with(value: &Json, name: &str, member: Json) -> Json {
    let Json::Object(mut fields) = value.clone() else { panic!("no object") };
    fields.insert(name.into(), member);
    Json::Object(fields)
}

/// A PNG of one grey point, with `more` in a chunk of its own, so that each has its own digest.
fn png(more: &[u8]) -> Vec<u8> {
    let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
    let mut chunk = |kind: &[u8; 4], data: &[u8]| {
        let mut crc = u32::MAX;
        for byte in kind.iter().chain(data) {
            crc ^= u32::from(*byte);
            for _ in 0..8 {
                crc = (crc >> 1) ^ (0xEDB8_8320 & (crc & 1).wrapping_neg());
            }
        }
        out.extend(u32::try_from(data.len()).unwrap().to_be_bytes());
        out.extend(kind);
        out.extend(data);
        out.extend((!crc).to_be_bytes());
    };
    chunk(b"IHDR", &[0, 0, 0, 1, 0, 0, 0, 1, 8, 0, 0, 0, 0]);
    chunk(b"ruNd", more);
    chunk(b"IDAT", &[0x78, 0x01, 0x01, 0x02, 0x00, 0xfd, 0xff, 0x00, 0x80, 0x00, 0x82, 0x00, 0x81]);
    chunk(b"IEND", &[]);
    out
}

fn sha(bytes: &[u8]) -> String {
    c600_digest::sha256_hex(bytes)
}

fn shot(digest: &str) -> Json {
    obj(&[("digest", t(digest)), ("caption", t("what the window showed"))])
}

fn from_solve(picture: &str) -> Json {
    obj(&[
        ("from", t("solve")),
        ("value", t("N = 14")),
        ("state", t(&sha(b"state"))),
        ("turns", Json::Int(1204)),
        ("step", Json::Int(1204)),
        ("jumble", Json::Bool(true)),
        ("picture", t(picture)),
        ("taken", Json::Int(1_767_170_000)),
    ])
}

/// Every file and folder below `dir`, a file with its bytes. Only its holder may read the lock.
fn contents(dir: &Path) -> BTreeMap<PathBuf, Option<Vec<u8>>> {
    let (mut found, mut open) = (BTreeMap::new(), vec![dir.to_owned()]);
    while let Some(at) = open.pop() {
        for entry in std::fs::read_dir(at).into_iter().flatten() {
            let path = entry.expect("an entry").path();
            let plain = path.is_file() && !path.ends_with("lock");
            found.insert(path.clone(), plain.then(|| std::fs::read(&path).expect("a file")));
            if path.is_dir() {
                open.push(path);
            }
        }
    }
    found
}

impl<S: Store> Panel<S> {
    /// Grants `bytes` for reading under the name of the picture `digest`, as the window does before it names it.
    fn show(&mut self, digest: &str, bytes: &[u8]) {
        let file = self.folder.join("chosen.png");
        std::fs::write(&file, bytes).expect("the picture is written");
        let granted = Grant::new().read(&format!("picture/{digest}"), &file).expect("the picture is granted");
        self.host.grant_mut().add(granted);
        std::fs::remove_file(&file).expect("the row needs the solver's own file no more");
    }

    fn error(&mut self, row: &str, args: &Json) -> Error {
        let receipt = invoke(&mut self.shell, &mut self.layer, row, args).expect("the shell sends the invocation");
        assert!(self.host.run_pending(&mut self.layer).is_empty(), "every queued job is the panel's");
        match self.layer.outcome(&receipt.command, &receipt.request).expect("an outcome").status {
            Status::Refused(error) | Status::Failed(error) => error,
            other => panic!("{row}: {other:?}"),
        }
    }

    /// The solver's own claims, as `research.claims` lists them. No shipped claim is of stage 99.
    fn own(&mut self) -> Vec<Json> {
        let (_, answer) = self.answer(CLAIMS, obj(&[("stage", Json::Int(99))]));
        assert!(items(at(&answer, &["rows"])).is_empty());
        items(at(&answer, &["own"])).to_vec()
    }

    fn page(&mut self, id: &str) -> Json {
        self.answer(CLAIMS, obj(&[("group", t(&format!("claim/{id}")))])).1
    }

    /// The payload of the claim's record in the store.
    fn stored(&self, id: &str) -> Json {
        let value = self.layer.record(&format!("claim/{id}")).expect("the claim's record");
        c600_session::persist::codec::parse(value.payload.canonical().as_bytes()).expect("JSON")
    }
}

fn picture_file(folder: &Path, digest: &str) -> PathBuf {
    folder.join("session/research/pictures").join(format!("{digest}.png"))
}

/// A claim is made, edited, read and listed through the rows, each as one workspace action that no history holds, and
/// after a reopen it is the same to the byte. Its verdict is that of the run the host has, and a run that only the
/// session's record tells of decides nothing until it is reproduced.
#[test]
fn a_claim_is_made_edited_read_and_listed_through_the_rows() {
    let folder = scratch("claims");
    let mut p = Panel::on_disk(&folder, false);
    assert!(p.own().is_empty());
    let head = p.layer.revision().clone();
    let (receipt, answer) = p.answer(CLAIM_MAKE, made(sentence("N falls by one"), Json::Null));
    assert_eq!(answer, reference("c1", 1));
    assert_eq!(p.layer.revision().workspace, head.workspace + 1, "one record in one write");
    assert_eq!(p.layer.revision().digest, head.digest, "the puzzle does not move");
    let block = p.layer.record("claim/c1").expect("the record").provenance.clone();
    let block = c600_session::persist::codec::parse(block.as_bytes()).expect("JSON");
    assert_eq!((text_at(&block, &["producer", "entry"]), text_at(&block, &["profile"])), (CLAIM_MAKE, "research"));

    // A page with nothing in its lists is a page, not an empty answer.
    let (page_receipt, read) = p.press(CLAIMS, obj(&[("group", t("claim/c1"))]));
    assert_eq!(read.state, D2::Current);
    let page = at(read.answer.as_ref().expect("an answer"), &["answer"]).clone();
    assert_eq!((text_at(&page, &["id"]), text_at(&page, &["sentence"])), ("c1", "N falls by one"));
    assert_eq!(at(&page, &["record"]), &p.stored("c1"));
    assert_eq!(text_at(&page, &["verdict", "kind"]), "not_checked");

    let (_, answer) = p.answer(CLAIM_EDIT, edited("c1", 1, sentence("N falls by one at every repair")));
    assert_eq!(answer, reference("c1", 2));
    // The answers from before the edit are stale, the making's own among them.
    for old in [&receipt, &page_receipt] {
        assert!(matches!(p.host.read(&p.layer, old).state, D2::Stale { research_moved: true, .. }));
    }
    // Two edits at one version: the second one is refused and names the present one.
    let late = p.error(CLAIM_EDIT, &edited("c1", 1, sentence("the second edit")));
    assert_eq!(late.code, code::REVISION_CHANGED);
    assert_eq!(late.detail, "c1 is at revision 2; this edit was made at revision 1");
    assert_eq!(text_at(&p.page("c1"), &["sentence"]), "N falls by one at every repair");

    // A second claim, with a link to the first one and a run that was started for its sentence.
    let linked = with(&with(&sentence("the lemma"), "links", texts(&["c1"])), "assumes", texts(&["the cap is 3"]));
    assert_eq!(p.answer(CLAIM_MAKE, made(linked, Json::Null)).1, reference("c2", 1));
    let (_, run) = p.answer(panel::rows::CHECK, check_of("c2"));
    let name = format!("research.run/{}", text_at(&run, &["run"]));
    let digest = at(&p.page("c2"), &["claims"]).clone();
    let check = obj(&[("kind", t("run")), ("run", t(&name)), ("claims", digest)]);
    p.answer(CLAIM_EDIT, edited("c2", 1, obj(&[("check", check)])));
    let page = p.page("c2");
    assert_eq!(text_at(&page, &["verdict", "kind"]), "pass");
    assert_eq!(at(&page, &["checked"]).get("run"), Some(&t(&name)));
    let own = p.own();
    let shown: Vec<(&str, &str)> =
        own.iter().map(|row| (text_at(row, &["id"]), text_at(row, &["verdict", "kind"]))).collect();
    assert_eq!(shown, [("c1", "not_checked"), ("c2", "pass")]);

    // Put away and brought back, by the same row.
    p.answer(CLAIM_EDIT, edited("c1", 2, obj(&[("away", Json::Bool(true))])));
    assert_eq!(text_at(&p.own()[0], &["state"]), "put_away");
    p.answer(CLAIM_EDIT, edited("c1", 3, obj(&[("away", Json::Bool(false))])));
    assert_eq!(text_at(&p.own()[0], &["state"]), "there");
    let before = [p.stored("c1"), p.stored("c2")];
    let undo = [p.layer.undo_hint(c600_command::Direction::Undo), p.layer.desk_hint(c600_command::Direction::Undo)];
    assert_eq!(undo, [None, None], "no history has a claim");
    drop(p);

    let mut p = Panel::on_disk(&folder, true);
    assert_eq!([p.stored("c1"), p.stored("c2")], before);
    let page = p.page("c2");
    let line = "The run is only a record of an earlier launch; it has to be reproduced first.";
    assert_eq!(text_at(&page, &["verdict", "kind"]), "not_checked");
    assert_eq!(items(at(&page, &["verdict", "lines"])), [t(line)]);
    p.answer(panel::rows::REPRODUCE, obj(&[("run", t(name.strip_prefix("research.run/").unwrap()))]));
    assert_eq!(text_at(&p.page("c2"), &["verdict", "kind"]), "pass");
    p.answer(CLAIM_EDIT, edited("c2", 2, sentence("another lemma")));
    let page = p.page("c2");
    assert_eq!(text_at(&page, &["verdict", "kind"]), "not_checked");
    assert_eq!(items(at(&page, &["verdict", "lines"])), [t(claims::CHANGED)]);
    assert_eq!(p.answer(CLAIM_MAKE, made(sentence("the third"), Json::Null)).1, reference("c3", 1));
}

/// A refusal writes nothing: no record, no file, and no answer of before goes stale.
#[test]
fn a_refused_claim_writes_nothing() {
    let folder = scratch("claims-refused");
    let mut p = Panel::on_disk(&folder, false);
    p.answer(CLAIM_MAKE, made(sentence("the first"), Json::Null));
    let (kept, _) = p.answer(CLAIMS, obj(&[("group", t("claim/c1"))]));
    let long = "x".repeat(claims::LINE + 1);
    let picture = sha(b"nobody granted it");
    let edit = |record: &str, version: Json, edit: Json| {
        obj(&[("claim", obj(&[("record", t(record)), ("version", version)])), ("edit", edit)])
    };
    let one = || Json::Int(1);
    let cases: Vec<(&str, Json, &str)> = vec![
        (CLAIM_MAKE, made(sentence(" "), Json::Null), code::ARGUMENT_FORM),
        (CLAIM_MAKE, made(sentence(&long), Json::Null), code::ARGUMENT_FORM),
        (CLAIM_MAKE, made(with(&sentence("x"), "verdict", t("pass")), Json::Null), code::ARGUMENT_FORM),
        (CLAIM_MAKE, made(with(&sentence("x"), "revision", one()), Json::Null), code::ARGUMENT_FORM),
        (CLAIM_MAKE, made(with(&sentence("x"), "links", texts(&["c2"])), Json::Null), code::ARGUMENT_FORM),
        (CLAIM_MAKE, made(sentence("x"), obj(&[("from", t("elsewhere"))])), code::ARGUMENT_FORM),
        (
            CLAIM_MAKE,
            made(with(&sentence("x"), "pictures", Json::List(vec![shot(&picture)])), Json::Null),
            code::NOT_GRANTED,
        ),
        (CLAIM_MAKE, made(sentence("x"), from_solve(&picture)), code::NOT_GRANTED),
        (CLAIM_EDIT, edit("claim/c1", one(), obj(&[])), code::ARGUMENT_FORM),
        (CLAIM_EDIT, edit("claim/c1", one(), obj(&[("origin", Json::Null)])), code::ARGUMENT_FORM),
        (CLAIM_EDIT, edit("claim/c1", one(), obj(&[("note", t("x"))])), code::ARGUMENT_FORM),
        (CLAIM_EDIT, edit("claim/c1", Json::Int(2), sentence("x")), code::REVISION_CHANGED),
        (CLAIM_EDIT, edit("claim/c1", Json::Int(0), sentence("x")), code::ARGUMENT_FORM),
        (CLAIM_EDIT, edit("claim/c2", one(), sentence("x")), code::NAMED_OBJECT_INVALID),
        (CLAIM_EDIT, edit("claim/", one(), sentence("x")), code::ARGUMENT_FORM),
        (CLAIM_EDIT, edit("c1", one(), sentence("x")), code::ARGUMENT_FORM),
        (CLAIM_EDIT, edit("research.run/c1", one(), sentence("x")), code::ARGUMENT_FORM),
        (CLAIMS, obj(&[("group", t("claim/c2"))]), code::NAMED_OBJECT_INVALID),
        (CLAIMS, obj(&[("group", t("claim/"))]), code::NAMED_OBJECT_INVALID),
        (CLAIMS, obj(&[("group", t("claim/c1")), ("stage", Json::Int(15))]), code::ARGUMENT_FORM),
    ];
    let (before, research) = (contents(&folder.join("session")), p.host.research());
    for (row, args, expected) in cases {
        let error = p.error(row, &args);
        assert_eq!(error.code, expected, "{row} {args:?}: {}", error.detail);
        assert!(contents(&folder.join("session")) == before, "{row} {args:?}");
        assert_eq!(p.host.research(), research);
    }
    assert_eq!(p.host.read(&p.layer, &kept).state, D2::Current);
    assert_eq!(p.answer(CLAIM_MAKE, made(sentence("the second"), Json::Null)).1, reference("c2", 1));
}

/// What `research.claims` says of the shipped claims has no word more or less for a claim of the researcher's own: the
/// list gains `own` beside it, and one group's answer nothing. No shipped group can be taken for an own claim.
#[test]
fn the_shipped_claims_answers_stay_as_they_were() {
    let mut p = Panel::new();
    let asked = [obj(&[]), obj(&[("stage", Json::Int(15))]), obj(&[("group", t(R01_GROUP))])];
    let before: Vec<Json> = asked.iter().map(|args| p.answer(CLAIMS, args.clone()).1).collect();
    let names = |answer: &Json| match answer {
        Json::Object(fields) => fields.keys().cloned().collect::<Vec<_>>(),
        other => panic!("{other:?}"),
    };
    assert_eq!(
        before.iter().map(names).map(|names| names.join(" ")).collect::<Vec<_>>(),
        ["bindings own rows", "bindings own rows", "bindings rows"]
    );
    p.answer(CLAIM_MAKE, made(sentence("one of my own"), Json::Null));
    for (args, before) in asked.iter().zip(&before) {
        let (_, after) = p.answer(CLAIMS, args.clone());
        let mut expected = before.clone();
        if before.get("own").is_some() {
            assert_eq!((items(at(before, &["own"])).len(), items(at(&after, &["own"])).len()), (0, 1));
            expected = with(before, "own", at(&after, &["own"]).clone());
        }
        assert_eq!(text_of(&after), text_of(&expected));
    }
    assert!(Bindings::edition_1().rows().iter().all(|row| !row.group.starts_with(claims::RECORD)));
}

/// A claim's pictures are files of the session under their digests, copied from what the solver granted, and the page
/// says of each whether it is there: after a reopen, when it is gone and when it was changed. The claim stays, and so
/// does every text of it. No path of the solver's disk is in the record or in an answer.
#[test]
fn a_claims_pictures_are_kept_and_said_to_be_missing() {
    let folder = scratch("pictures");
    let mut p = Panel::on_disk(&folder, false);
    let (one, two, start) = (png(b"one"), png(b"two"), png(b"start"));
    let (first, second, origin) = (sha(&one), sha(&two), sha(&start));
    for (digest, bytes) in [(&first, &one), (&second, &two), (&origin, &start)] {
        p.show(digest, bytes);
    }
    let shots = |digests: &[&str]| Json::List(digests.iter().map(|digest| shot(digest)).collect());
    let claim = with(&sentence("with pictures"), "pictures", shots(&[&first, &second, &first]));
    assert_eq!(p.answer(CLAIM_MAKE, made(claim, from_solve(&origin))).1, reference("c1", 1));
    let kept = |folder: &Path| -> Vec<String> {
        let entries = std::fs::read_dir(folder.join("session/research/pictures")).expect("the pictures' folder");
        let mut names: Vec<String> =
            entries.map(|entry| entry.expect("an entry").file_name().to_str().expect("a name").to_owned()).collect();
        names.sort();
        names
    };
    let mut names = [&first, &second, &origin].map(|digest| format!("{digest}.png"));
    names.sort();
    assert_eq!(kept(&folder), names);
    assert_eq!(std::fs::read(picture_file(&folder, &first)).expect("the file"), one);
    let states = |page: &Json| {
        let shown = items(at(page, &["pictures"])).iter().map(|state| state.as_text().expect("a state").to_owned());
        (shown.collect::<Vec<_>>().join(" "), text_at(page, &["origin_picture"]).to_owned())
    };
    let there = || ("there there there".to_owned(), "there".to_owned());
    let page = p.page("c1");
    assert_eq!(states(&page), there());
    let private = p.folder.to_str().expect("text").to_owned();
    for text in [text_of(&page), text_of(&p.stored("c1")), text_of(&p.host.grant().json())] {
        assert!(!text.contains(&private) && !text.contains("chosen"), "{text}");
    }
    // Another claim with the same picture needs no other file, and none granted again.
    p.answer(CLAIM_MAKE, made(with(&sentence("the same one"), "pictures", shots(&[&first])), Json::Null));
    assert_eq!(kept(&folder), names);
    drop(p);

    // In a new launch nothing is granted. The files are there, and one of them goes, another one is changed.
    let mut p = Panel::on_disk(&folder, true);
    assert_eq!(states(&p.page("c1")), there());
    std::fs::remove_file(picture_file(&folder, &first)).expect("removed");
    std::fs::write(picture_file(&folder, &second), png(b"another")).expect("changed");
    std::fs::write(picture_file(&folder, &origin), b"").expect("emptied");
    let gone = || ("missing missing missing".to_owned(), "missing".to_owned());
    let page = p.page("c1");
    assert_eq!((states(&page), text_at(&page, &["state"])), (gone(), "there"));
    assert_eq!(p.own().len(), 2);
    // Its texts can be edited, and the pictures it has can be named again, in another order and with other words.
    p.answer(CLAIM_EDIT, edited("c1", 1, sentence("still mine")));
    p.answer(CLAIM_EDIT, edited("c1", 2, obj(&[("pictures", shots(&[&second, &first]))])));
    assert_eq!(states(&p.page("c1")).0, "missing missing");
    // A picture that is gone comes back when it is granted and named again. A changed file is never replaced.
    let changed = contents(&folder.join("session/research/pictures"));
    p.show(&first, &one);
    p.show(&second, &two);
    p.answer(CLAIM_EDIT, edited("c1", 3, obj(&[("pictures", shots(&[&second, &first]))])));
    assert_eq!(states(&p.page("c1")).0, "missing there");
    assert_eq!(states(&p.page("c1")).1, "missing");
    let after = contents(&folder.join("session/research/pictures"));
    assert!(changed.iter().all(|(path, bytes)| after.get(path) == Some(bytes)));
    let new = made(with(&sentence("x"), "pictures", shots(&[&second])), Json::Null);
    let error = p.error(CLAIM_MAKE, &new);
    assert_eq!(error.code, code::PERSISTENCE_FORMAT);
    assert!(error.detail.contains(&format!("pictures/{second}.png")), "{}", error.detail);
    std::fs::remove_file(picture_file(&folder, &second)).expect("the solver moves the changed one away");
    p.answer(CLAIM_MAKE, new);
    assert_eq!(states(&p.page("c1")).0, "there there");
}

/// The picture that the solver grants is a PNG with the digest of its name and of at most 16 MiB, or the claim is
/// refused, and then no file and no record is written.
#[test]
fn a_file_that_is_not_the_picture_it_is_named_is_refused() {
    const LIMIT: usize = 16 << 20;
    let folder = scratch("no-picture");
    let mut p = Panel::on_disk(&folder, false);
    p.answer(CLAIM_MAKE, made(sentence("the first"), Json::Null));
    let good = png(b"good");
    let empty = png(b"").len();
    let part = |range: std::ops::Range<usize>| good[range].to_vec();
    let header = |at: usize, byte: u8| {
        let mut bytes = good.clone();
        bytes[at] = byte;
        bytes
    };
    let form = code::ARGUMENT_FORM;
    let whole = good.len();
    let cases: Vec<(&str, Vec<u8>, Option<&str>, &str)> = vec![
        ("another picture's digest", good.clone(), Some("0"), c600_archive::DIGEST_MISMATCH),
        ("one byte above the limit", png(&vec![7; LIMIT + 1 - empty]), None, c600_archive::SIZE_LIMIT),
        ("nothing", Vec::new(), None, form),
        ("a JPEG", b"\xff\xd8\xff\xe0\x00\x10JFIF\x00".to_vec(), None, form),
        ("only the signature", part(0..8), None, form),
        ("no end", part(0..whole - 12), None, form),
        ("cut in its last chunk", part(0..whole - 1), None, form),
        ("cut in its image", part(0..whole - 20), None, form),
        ("more after its end", [&good[..], b"<script>"].concat(), None, form),
        ("no width", header(19, 0), None, form),
        ("no height", header(23, 0), None, form),
        ("a depth that no colour has", header(24, 3), None, form),
        ("a chunk longer than the file", header(33, 0x7f), None, form),
        ("another first chunk", [&good[..8], &good[33..]].concat(), None, form),
        ("no image", [&good[..whole - 37], &good[whole - 12..]].concat(), None, form),
    ];
    let before = contents(&folder.join("session"));
    for (what, bytes, name, expected) in cases {
        let digest = name.map_or_else(|| sha(&bytes), |name| name.repeat(64));
        p.show(&digest, &bytes);
        let claim = with(&sentence("x"), "pictures", Json::List(vec![shot(&digest)]));
        for args in [made(claim, Json::Null), made(sentence("x"), from_solve(&digest))] {
            let error = p.error(CLAIM_MAKE, &args);
            assert_eq!(error.code, expected, "{what}: {}", error.detail);
        }
        let error = p.error(CLAIM_EDIT, &edited("c1", 1, obj(&[("pictures", Json::List(vec![shot(&digest)]))])));
        assert_eq!(error.code, expected, "{what}: {}", error.detail);
        assert!(contents(&folder.join("session")) == before, "{what}");
    }
    // A file above the limit is not read to its end: what the grant holds of it is one byte more than a picture has.
    let large = png(&vec![7; LIMIT]);
    p.show(&sha(&large), &large);
    assert!(text_of(&p.host.grant().json()).contains(&sha(&large[..=LIMIT])));
    let claim = with(&sentence("x"), "pictures", Json::List(vec![shot(&sha(&large))]));
    assert_eq!(p.error(CLAIM_MAKE, &made(claim, Json::Null)).code, c600_archive::SIZE_LIMIT);

    let most = png(&vec![7; LIMIT - empty]);
    assert_eq!(most.len(), LIMIT);
    p.show(&sha(&most), &most);
    let claim = with(&sentence("x"), "pictures", Json::List(vec![shot(&sha(&most))]));
    assert_eq!(p.answer(CLAIM_MAKE, made(claim, Json::Null)).1, reference("c2", 1));
    assert_eq!(items(at(&p.page("c2"), &["pictures"])), [t("there")]);

    // A host that keeps no files says so, and takes the claim without the picture.
    let mut p = Panel::new();
    p.show(&sha(&good), &good);
    let claim = with(&sentence("x"), "pictures", Json::List(vec![shot(&sha(&good))]));
    assert_eq!(p.error(CLAIM_MAKE, &made(claim, Json::Null)).code, code::PERSISTENCE_FORMAT);
    p.answer(CLAIM_MAKE, made(sentence("x"), Json::Null));
}

/// The claim with two pictures of its own and one of its origin's that the tests below stop, and its files' digests.
fn pictured(p: &mut Panel<JournalStore>) -> (Json, [String; 3]) {
    let shots = [png(b"a"), png(b"b"), png(b"origin")];
    let digests = [sha(&shots[0]), sha(&shots[1]), sha(&shots[2])];
    for (digest, bytes) in digests.iter().zip(&shots) {
        p.show(digest, bytes);
    }
    let pictures = Json::List(digests[..2].iter().map(|digest| shot(digest)).collect());
    (made(with(&sentence("with pictures"), "pictures", pictures), from_solve(&digests[2])), digests)
}

fn whole(page: &Json) -> bool {
    items(at(page, &["pictures"])).iter().chain([at(page, &["origin_picture"])]).all(|state| state == &t("there"))
}

/// Never: a claim that names a picture whose file is not there because the program stopped between the two, or a file
/// that a refused claim leaves behind. Every step on the disk fails once, and the program ends once at each.
#[test]
fn a_stop_at_any_step_leaves_no_claim_without_its_pictures() {
    for ends in [false, true] {
        let (mut stopped_at, mut refused) = (0, 0);
        loop {
            let folder = scratch("claim-stop");
            let mut p = Panel::on_disk(&folder, false);
            p.answer(CLAIM_MAKE, made(sentence("the first"), Json::Null));
            let (args, _) = pictured(&mut p);
            let session = folder.join("session");
            let (before, research) = (contents(&session), p.host.research());
            let steps = Arc::new(Mutex::new(Vec::new()));
            let seen = steps.clone();
            watch(Some(Box::new(move |step: Step, _| {
                let mut seen = seen.lock().expect("the steps");
                seen.push(step);
                match seen.len() == stopped_at + 1 || ends && seen.len() > stopped_at {
                    true => Err(std::io::Error::other("stopped")),
                    false => Ok(()),
                }
            })));
            let receipt = invoke(&mut p.shell, &mut p.layer, CLAIM_MAKE, &args).expect("sent");
            p.host.run_pending(&mut p.layer);
            watch(None);
            let stop = steps.lock().expect("the steps").get(stopped_at).copied();
            let what = format!("step {stopped_at}, {stop:?}, ends: {ends}");
            let status = p.layer.outcome(&receipt.command, &receipt.request).expect("an outcome").status;
            let written = matches!(status, Status::Completed(_));
            assert!(written || matches!(status, Status::Failed(_)), "{what}: {status:?}");
            if !ends {
                // A temporary file that does not go at once is tried again; everything else is needed.
                assert_eq!(written, matches!(stop, None | Some(Step::Undo)), "{what}: {status:?}");
                if !written {
                    assert!(contents(&session) == before, "{what}");
                    assert_eq!((p.host.research(), p.own().len()), (research, 1), "{what}");
                }
                assert!(contents(&session).keys().all(|path| !path.to_string_lossy().contains("partial")), "{what}");
            }
            refused += usize::from(!written);
            drop(p);

            let mut p = Panel::on_disk(&folder, true);
            assert_eq!(p.own().len(), 1 + usize::from(written), "{what}");
            if !written {
                // What the stop left behind is in no one's way.
                let (args, _) = pictured(&mut p);
                assert_eq!(p.answer(CLAIM_MAKE, args).1, reference("c2", 1), "{what}");
            }
            assert!(whole(&p.page("c2")), "{what}");
            if stop.is_none() {
                break;
            }
            stopped_at += 1;
        }
        // Three files, each made, written, synced and named, their folder, and the barriers.
        assert!(refused >= 14, "{refused} of {stopped_at}");
    }
}

/// A disk whose journal takes no append while `stuck`, or, `unsure`, takes it and does not say so.
struct Stuck {
    disk: FsDisk,
    stuck: Arc<AtomicBool>,
    unsure: bool,
}
impl Stuck {
    fn check(&self, name: &str, before: bool) -> std::io::Result<()> {
        match name == "journal" && self.stuck.load(Ordering::SeqCst) && before != self.unsure {
            true => Err(std::io::Error::other("stuck")),
            false => Ok(()),
        }
    }
}
impl Disk for Stuck {
    fn read(&mut self, name: &str) -> std::io::Result<Option<Vec<u8>>> {
        self.disk.read(name)
    }
    fn append(&mut self, name: &str, bytes: &[u8]) -> std::io::Result<()> {
        self.check(name, true)?;
        self.disk.append(name, bytes)
    }
    fn create(&mut self, name: &str, bytes: &[u8]) -> std::io::Result<()> {
        self.disk.create(name, bytes)
    }
    fn truncate(&mut self, name: &str, len: u64) -> std::io::Result<()> {
        self.check(name, false)?;
        self.disk.truncate(name, len)
    }
    fn sync(&mut self, name: &str) -> std::io::Result<()> {
        self.check(name, false)?;
        self.disk.sync(name)
    }
    fn lock(&mut self) -> std::io::Result<()> {
        self.disk.lock()
    }
}

/// The record comes last. When the journal does not take it, the pictures go too; when nobody can say whether it did,
/// they stay, and the next launch finds the claim with all of them.
#[test]
fn a_record_that_is_not_written_takes_its_pictures_along() {
    for unsure in [false, true] {
        let folder = scratch("claim-record");
        let stuck = Arc::new(AtomicBool::new(false));
        let disk = FsDisk::new(&folder.join("session")).expect("the session folder");
        let disk = Box::new(Stuck { disk, stuck: stuck.clone(), unsure });
        let mut p = Panel::on(&folder, false, disk, Grant::new());
        let (args, digests) = pictured(&mut p);
        let research = p.host.research();
        stuck.store(true, Ordering::SeqCst);
        let receipt = invoke(&mut p.shell, &mut p.layer, CLAIM_MAKE, &args).expect("sent");
        p.host.run_pending(&mut p.layer);
        let status = p.layer.outcome(&receipt.command, &receipt.request).expect("an outcome").status;
        assert_eq!(matches!(status, Status::UnknownOutcome), unsure, "{status:?}");
        assert_eq!(matches!(status, Status::Failed(_)), !unsure, "{status:?}");
        assert!(digests.iter().all(|digest| picture_file(&folder, digest).exists() == unsure));
        if !unsure {
            assert_eq!((p.host.research(), p.own().len()), (research, 0));
        }
        drop(p);
        let mut p = Panel::on_disk(&folder, true);
        assert_eq!(p.own().len(), usize::from(unsure));
        if unsure {
            assert!(whole(&p.page("c1")));
        }
    }
}

/// A claim that the solver stops before it is written leaves nothing, whichever way it is stopped.
#[test]
fn a_stopped_claim_leaves_nothing() {
    let folder = scratch("claim-cancel");
    let mut p = Panel::on_disk(&folder, false);
    let (args, _) = pictured(&mut p);
    let (saved, research) = (contents(&folder.join("session/research")), p.host.research());
    for way in 0..4 {
        let receipt = invoke(&mut p.shell, &mut p.layer, CLAIM_MAKE, &args).expect("sent");
        let job = p.layer.take_program_job().expect("queued");
        if way == 0 {
            p.host.stopper().cancel();
        }
        let Ok(computed) = p.host.compute(job) else { panic!("the panel's job") };
        assert!(p.layer.record("claim/c1").is_none());
        match way {
            0 => assert!(p.host.finish(&mut p.layer, computed).is_some()),
            1 => {
                p.host.stopper().cancel();
                assert!(p.host.finish(&mut p.layer, computed).is_some());
            }
            2 => {
                p.stop(receipt.job.expect("a job"));
                assert!(p.host.finish(&mut p.layer, computed).is_none());
            }
            _ => {
                assert!(p.host.finish_if(&mut p.layer, computed, |_| false).is_none());
                p.stop(receipt.job.expect("a job"));
            }
        }
        assert_eq!(p.host.read(&p.layer, &receipt).state, D2::Error { code: code::BY_USER }, "way {way}");
        assert!(contents(&folder.join("session/research")) == saved, "way {way}");
        assert_eq!((p.host.research(), p.own().len()), (research.clone(), 0), "way {way}");
    }
    assert_eq!(p.answer(CLAIM_MAKE, args).1, reference("c1", 1));
}

/// Writes `payload` as the claim `id` past the host, as a newer program may have written it: through a row's job.
fn past_the_host(p: &mut Panel<JournalStore>, id: &str, payload: &Json) {
    let receipt = invoke(&mut p.shell, &mut p.layer, CLAIM_MAKE, &made(sentence("x"), Json::Null)).expect("sent");
    let job = p.layer.take_program_job().expect("queued");
    assert_eq!(Some(job.job), receipt.job);
    let provenance = p.layer.record("claim/c1").expect("a claim").provenance.clone();
    let payload = c600_checkers::claims::document(text_of(payload).as_bytes()).expect("JSON");
    let records = BTreeMap::from([(format!("claim/{id}"), RecordValue { payload, provenance })]);
    let value = c600_checkers::claims::document(b"null").expect("JSON");
    let done = p.layer.finish_program_job_with(job.job, Ok(JobOutput { value, views: Vec::new(), records }));
    assert!(matches!(done.expect("it ends").status, Status::Completed(_)));
}

/// A record with a member that this program does not know is damaged: it stays in the list with a reason that names the
/// member, its page has no record, no edit is taken, and its bytes stay. The other claims are as they were.
#[test]
fn a_claim_of_a_newer_program_is_named_and_left_alone() {
    let folder = scratch("claim-newer");
    let mut p = Panel::on_disk(&folder, false);
    p.answer(CLAIM_MAKE, made(sentence("the first"), Json::Null));
    let newer = with(&with(&p.stored("c1"), "weight", Json::Int(3)), "sentence", t("the newer one"));
    past_the_host(&mut p, "c2", &newer);
    // The host learns of a claim that it did not write before it could write over it.
    let error = p.error(CLAIM_MAKE, &made(sentence("the third"), Json::Null));
    assert_eq!(error.code, code::REVISION_CHANGED);
    assert_eq!(p.stored("c2"), newer);
    assert_eq!(p.answer(CLAIM_MAKE, made(sentence("the third"), Json::Null)).1, reference("c3", 1));
    drop(p);

    let mut p = Panel::on_disk(&folder, true);
    let own = p.own();
    let states: Vec<(&str, &str)> = own.iter().map(|row| (text_at(row, &["id"]), text_at(row, &["state"]))).collect();
    assert_eq!(states, [("c1", "there"), ("c2", "damaged"), ("c3", "there")]);
    let reason = "weight: no claim of this program has it; a newer program may have written it";
    assert_eq!((text_at(&own[1], &["reason"]), at(&own[1], &["sentence"])), (reason, &Json::Null));
    let page = p.page("c2");
    assert_eq!((text_at(&page, &["reason"]), at(&page, &["record"])), (reason, &Json::Null));
    assert!(!text_of(&page).contains("the newer one"));
    let error = p.error(CLAIM_EDIT, &edited("c2", 1, sentence("mine now")));
    assert_eq!(error.code, code::PERSISTENCE_FORMAT);
    assert_eq!(p.stored("c2"), newer);
}

/// A run whose record was damaged since says so on a claim that tried it, and passes nothing.
#[test]
fn a_run_whose_record_does_not_read_is_said_to_be_damaged() {
    let folder = scratch("claim-run");
    let mut p = Panel::on_disk(&folder, false);
    let (_, run) = p.answer(panel::rows::CHECK, r01_check());
    let name = format!("research.run/{}", text_at(&run, &["run"]));
    let tried = |run: &str| obj(&[("text", t("with this run")), ("run", t(run))]);
    let other = format!("research.run/{}", sha(b"no run"));
    let claim = with(&sentence("x"), "tried", Json::List(vec![tried(&name), tried(&other)]));
    p.answer(CLAIM_MAKE, made(claim, Json::Null));
    p.answer(panel::rows::CHECK, check_of("c1"));
    let digest = at(&p.page("c1"), &["claims"]).clone();
    let check = obj(&[("kind", t("run")), ("run", t(&name)), ("claims", digest)]);
    p.answer(CLAIM_EDIT, edited("c1", 1, obj(&[("check", check)])));
    let page = p.page("c1");
    assert_eq!((text_at(&page, &["verdict", "kind"]), at(&page, &["tried"])), ("pass", &texts(&["there", "missing"])));
    let provenance = t(&p.layer.record(&name).expect("the run's record").provenance.clone());
    let torn = obj(&[("record", t(&name)), ("payload", t("torn")), ("provenance", provenance)]);
    let receipt = invoke(&mut p.shell, &mut p.layer, "workspace.set", &torn).expect("sent");
    assert!(matches!(receipt.status, Status::Completed(_)), "{receipt:?}");
    drop(p);

    let mut p = Panel::on_disk(&folder, true);
    let page = p.page("c1");
    assert_eq!(at(&page, &["tried"]), &texts(&["damaged", "missing"]));
    assert_eq!(text_at(&page, &["verdict", "kind"]), "not_checked");
    let line = "The run's record is there, but the run could not be read from it.";
    assert_eq!(items(at(&page, &["verdict", "lines"])), [t(line)]);
}

/// A script of the researcher that runs now: the caller of its rows.
fn script<S: Store>(layer: &mut CommandLayer<S>, shell: &mut Shell) -> Caller {
    layer.set_program_capacity(4);
    let entry = Overlay { module: "tools/own".into(), entry: "run".into() };
    layer.register_overlay("tool.own.run", Kind::Query, &[], entry).expect("a tool's row");
    invoke(shell, layer, "tool.own.run", &obj(&[])).expect("sent");
    let job = layer.take_program_job().expect("the script's job");
    Caller::Runtime { run: job.run() }
}

/// The script's `n`th call of `row`.
fn call<S: Store>(layer: &mut CommandLayer<S>, run: &Caller, n: usize, row: &str, args: &Json) -> Receipt {
    let args = c600_checkers::claims::document(text_of(args).as_bytes()).expect("JSON");
    let (command, epoch) = (format!("script/{n}/{row}"), layer.revision().epoch);
    let budget = Some(Budget::CEILING);
    layer.invoke(run, Invocation { command, row: row.into(), args, token: None, epoch, budget })
}

impl<S: Store> Panel<S> {
    /// What became of the script's `n`th call of `row`, which the layer lets it make.
    fn called(&mut self, run: &Caller, n: usize, row: &str, args: &Json) -> Status {
        let receipt = call(&mut self.layer, run, n, row, args);
        assert!(matches!(receipt.status, Status::Running(_)), "{receipt:?}");
        assert!(self.host.run_pending(&mut self.layer).is_empty());
        self.layer.kernel_outcome(run, &receipt.command, &receipt.request).status
    }
}

/// The researcher's own scripts call both rows in a research session (ADR-D02.1), and the host answers them as it
/// answers the panel. In a solving session no run and nobody else writes a claim.
#[test]
fn a_script_of_the_researcher_makes_and_edits_a_claim_in_research_alone() {
    let calls = [
        (CLAIM_MAKE, made(sentence("a script found it"), Json::Null)),
        (CLAIM_EDIT, edited("c1", 1, obj(&[("assumes", texts(&["the cap is 3"]))]))),
    ];
    let mut p = Panel::new();
    let run = script(&mut p.layer, &mut p.shell);
    for (n, (row, args)) in calls.iter().enumerate() {
        let done = p.called(&run, n, row, args);
        assert!(matches!(done, Status::Completed(_)), "{done:?}");
        assert_eq!(at(&p.stored("c1"), &["revision"]), &Json::Int(n as i64 + 1));
    }
    let page = p.page("c1");
    assert_eq!(
        (text_at(&page, &["sentence"]), at(&page, &["record", "assumes"])),
        ("a script found it", &texts(&["the cap is 3"]))
    );

    let mut layer = layer(Profile::Solving);
    let mut shell = Shell::new(Secret::fixed([7; 32]), "solving");
    let host = Host::new(loaded(), Grant::new());
    assert_eq!(host.serve(&mut layer).expect_err("refused").code, "LG3:capability.grant_mismatch");
    let run = script(&mut layer, &mut shell);
    for (row, args) in &calls {
        let Status::Refused(why) = call(&mut layer, &run, 0, row, args).status else { panic!("{row}") };
        assert_eq!(why.code, code::NOT_GRANTED, "{}", why.detail);
        let receipt = invoke(&mut shell, &mut layer, row, args).expect("sent");
        assert!(matches!(receipt.status, Status::Refused(_)), "{receipt:?}");
    }
    assert!(layer.take_program_job().is_none() && layer.records().is_empty());
}

/// A script takes a claim all the way: it makes it, starts its check and attaches the run, and the verdict is the one that
/// the check gives, also after a reopen. A check of a shipped claim, or of none, is not a script's to start.
#[test]
fn a_script_starts_the_check_of_a_claim_and_the_session_opens_again() {
    let folder = scratch("claims-script-check");
    let mut p = Panel::on_disk(&folder, false);
    let run = script(&mut p.layer, &mut p.shell);
    for (n, args) in [(10, r01_check()), (11, check_alone())] {
        let Status::Refused(why) = call(&mut p.layer, &run, n, panel::rows::CHECK, &args).status else {
            panic!("{args:?}")
        };
        assert_eq!(why.code, code::NOT_GRANTED, "{}", why.detail);
    }
    let mut done = |n: usize, row: &str, args: &Json| {
        let done = p.called(&run, n, row, args);
        assert!(matches!(done, Status::Completed(_)), "{done:?}");
    };
    done(1, CLAIM_MAKE, &made(sentence("the word of R01 is an identity"), Json::Null));
    done(2, panel::rows::CHECK, &check_of("c1"));
    let page = p.page("c1");
    assert_eq!(verdict_of(&page), ("not_checked", vec![]), "a check that nobody attached");
    let (_, runs) = p.answer(panel::rows::RUNS, obj(&[]));
    let of = text_at(&items(at(&runs, &["rows"]))[0], &["run"]).to_owned();
    let attach = p.called(&run, 3, CLAIM_EDIT, &edited("c1", 1, attached(&of, at(&page, &["claims"]))));
    assert!(matches!(attach, Status::Completed(_)), "{attach:?}");
    assert_eq!(verdict_of(&p.page("c1")), ("pass", vec![]));
    drop(p);

    let mut p = Panel::on_disk(&folder, true);
    p.answer(panel::rows::REPRODUCE, obj(&[("run", t(&of))]));
    assert_eq!(verdict_of(&p.page("c1")), ("pass", vec![]));
}

/// Never: a script checks a certificate of its own and the claim reads as if its solver had checked it. Who started the
/// check stands beside every verdict of the claim, on its page, in the list and in what was checked, and with the run
/// itself; a reopen changes nothing in it. A check that the solver started for that very text is the solver's, whoever
/// repeats it before or after.
#[test]
fn a_verdict_says_whether_its_solver_or_a_script_started_the_check() {
    let folder = scratch("claims-started-by");
    let mut p = Panel::on_disk(&folder, false);
    let run = script(&mut p.layer, &mut p.shell);
    let done = |status: Status| assert!(matches!(status, Status::Completed(_)), "{status:?}");
    let by_run = |p: &mut Panel<JournalStore>| -> Vec<String> {
        let (_, runs) = p.answer(panel::rows::RUNS, obj(&[]));
        let one =
            |run: &Json| format!("{} {}", text_at(run, &["claim", "record"]), text_at(run, &["claim", "started_by"]));
        items(at(&runs, &["rows"])).iter().map(one).collect()
    };
    for (n, id) in ["c1", "c2"].into_iter().enumerate() {
        p.answer(CLAIM_MAKE, made(sentence("the word of R01 is an identity"), Json::Null));
        done(p.called(&run, n, panel::rows::CHECK, &check_of(id)));
    }
    // The solver starts the second one as well, and then the script once more.
    let (_, checked) = p.answer(panel::rows::CHECK, check_of("c2"));
    assert_eq!(text_at(&checked, &["claim", "started_by"]), "solver");
    done(p.called(&run, 2, panel::rows::CHECK, &check_of("c2")));
    let of = text_at(&checked, &["run"]).to_owned();
    assert_eq!(p.started_by("c1"), None, "nobody has attached it");
    // Who attaches a run changes nothing: the solver takes the script's, and the script takes the solver's.
    let claims = at(&p.page("c1"), &["claims"]).clone();
    p.answer(CLAIM_EDIT, edited("c1", 1, attached(&of, &claims)));
    done(p.called(&run, 3, CLAIM_EDIT, &edited("c2", 1, attached(&of, &claims))));
    let runs = ["claim/c1 script", "claim/c2 script", "claim/c2 solver", "claim/c2 script"];
    let expect = |p: &mut Panel<JournalStore>, one: &str, two: &str| {
        for (id, by) in [("c1", one), ("c2", two)] {
            assert_eq!(verdict_of(&p.page(id)), ("pass", vec![]));
            assert_eq!(p.started_by(id).as_deref(), Some(by), "{id}");
        }
    };
    expect(&mut p, "script", "solver");
    assert_eq!(by_run(&mut p), runs);
    drop(p);

    let mut p = Panel::on_disk(&folder, true);
    assert_eq!(by_run(&mut p), runs);
    assert_eq!((p.started_by("c1"), p.started_by("c2")), (None, None), "no run of this launch speaks for them yet");
    p.answer(panel::rows::REPRODUCE, obj(&[("run", t(&of))]));
    expect(&mut p, "script", "solver");
    // The solver checks the first one too, and the next launch still knows it.
    p.host.grant_mut().add(grant(&folder));
    p.answer(panel::rows::CHECK, check_of("c1"));
    expect(&mut p, "solver", "solver");
    drop(p);
    let mut p = Panel::on_disk(&folder, true);
    p.answer(panel::rows::REPRODUCE, obj(&[("run", t(&of))]));
    expect(&mut p, "solver", "solver");
}

/// Never: a script that gives a claim a verdict, or that says it comes from where the script was not. A script of
/// research has no solve, so it takes no value from one; a file it names is one that the researcher granted, with that
/// name and those bytes. The researcher's own hand is not asked.
#[test]
fn a_script_writes_no_verdict_and_no_origin_that_it_did_not_have() {
    let from_file = |name: &str, digest: &str| obj(&[("from", t("file")), ("name", t(name)), ("digest", t(digest))]);
    let r01 = sha(&read(R01));
    let solve = with(&from_solve(""), "picture", Json::Null);
    let mut p = Panel::on_disk(&scratch("claims-script"), false);
    let run = script(&mut p.layer, &mut p.shell);
    let claim =
        |more: &[(&str, Json)]| more.iter().fold(sentence("s"), |all, (name, value)| with(&all, name, value.clone()));
    let no_solve = "a script of research has no solve: it cannot say that a value comes from one";
    let no_file = "a script says only of a file it was granted that a claim comes from it";
    let verdict = obj(&[("kind", t("pass"))]);
    let page = shot(&sha(b"never granted"));
    for (n, (claim, origin, code, detail)) in [
        (claim(&[]), solve.clone(), code::NOT_GRANTED, no_solve),
        (claim(&[]), from_file("R02.json", &r01), code::NOT_GRANTED, no_file),
        (claim(&[]), from_file("R01.json", &sha(b"other bytes")), code::NOT_GRANTED, no_file),
        (
            claim(&[("verdict", verdict.clone())]),
            Json::Null,
            code::ARGUMENT_FORM,
            "only these members can be written: ",
        ),
        (claim(&[("origin", solve.clone())]), Json::Null, code::ARGUMENT_FORM, "only these members can be written: "),
        (claim(&[("pictures", Json::List(vec![page]))]), Json::Null, code::NOT_GRANTED, "`picture/"),
    ]
    .into_iter()
    .enumerate()
    {
        let Status::Failed(why) = p.called(&run, n, CLAIM_MAKE, &made(claim, origin)) else { panic!("{n}: {detail}") };
        assert_eq!(why.code, code, "{}", why.detail);
        assert!(why.detail.starts_with(detail), "{}", why.detail);
        assert!(p.layer.records().keys().all(|name| !name.starts_with("claim/")));
    }

    let had = from_file("R01.json", &r01);
    let done = p.called(&run, 10, CLAIM_MAKE, &made(sentence("read from R01"), had.clone()));
    assert!(matches!(done, Status::Completed(_)), "{done:?}");
    assert_eq!(at(&p.stored("c1"), &["origin"]), &had);
    for (n, edit) in [("verdict", verdict), ("origin", solve.clone())].into_iter().enumerate() {
        let edit = edited("c1", 1, obj(&[edit]));
        let Status::Failed(why) = p.called(&run, 11 + n, CLAIM_EDIT, &edit) else { panic!("{n}") };
        assert_eq!(why.code, code::ARGUMENT_FORM, "{}", why.detail);
    }
    // The hand of the researcher took the value itself.
    p.answer(CLAIM_MAKE, made(sentence("N falls"), solve.clone()));
    p.answer(CLAIM_MAKE, made(sentence("from my notes"), from_file("notes.txt", &sha(b"notes"))));
    assert_eq!(at(&p.stored("c2"), &["origin"]), &solve);
}

/// Never: a way from a claim back into a solve. Neither row prepares a preview or has a view, no answer has a member
/// that could hold a word, a macro, a target or a preview, and the letters that a solver types stay a sentence.
#[test]
fn no_answer_of_a_claim_holds_a_word_a_preview_or_a_macro() {
    fn walk(value: &Json, names: &mut std::collections::BTreeSet<String>) {
        match value {
            Json::Object(fields) => fields.iter().for_each(|(name, value)| {
                names.insert(name.clone());
                walk(value, names);
            }),
            Json::List(items) => items.iter().for_each(|item| walk(item, names)),
            _ => {}
        }
    }
    let mut p = Panel::new();
    let letters = with(&sentence("[3, -7, 12] lowers N"), "assumes", texts(&["{\"moves\":[3,-7,12]}"]));
    let (first, made_it) = p.answer(CLAIM_MAKE, made(letters, Json::Null));
    let (_, run) = p.answer(panel::rows::CHECK, check_of("c1"));
    let digest = at(&p.page("c1"), &["claims"]).clone();
    let name = format!("research.run/{}", text_at(&run, &["run"]));
    let check = obj(&[("kind", t("run")), ("run", t(&name)), ("claims", digest)]);
    let (second, edited_it) = p.answer(CLAIM_EDIT, edited("c1", 1, obj(&[("check", check)])));
    let (third, page) = p.answer(CLAIMS, obj(&[("group", t("claim/c1"))]));
    let own = Json::List(p.own());
    for receipt in [first, second, third] {
        let shown = p.layer.outcome(&receipt.command, &receipt.request).expect("an outcome").to_json().canonical();
        assert!(!shown.contains("preview") && !shown.contains("\"views\""), "{shown}");
    }
    let mut names = std::collections::BTreeSet::new();
    [&made_it, &edited_it, &page, &own].into_iter().for_each(|answer| walk(answer, &mut names));
    for none in
        ["word", "words", "moves", "letters", "macro", "macros", "recipe", "preview", "target", "views", "steps"]
    {
        assert!(!names.contains(none), "{none} in {names:?}");
    }
    assert!(p.layer.live_jobs().is_empty());
}

// ------------------------------------------------------------------------- a run belongs to the text it is started for

/// R01's check, started from the claim `id`.
fn check_of(id: &str) -> Json {
    with(&r01_check(), "group", t(&format!("claim/{id}")))
}

/// R01's check, started from no claim at all.
fn check_alone() -> Json {
    let Json::Object(mut fields) = r01_check() else { panic!("no object") };
    fields.remove("group");
    Json::Object(fields)
}

/// The edit that attaches the run `run` as the check of the text with the digest `claims`.
fn attached(run: &str, claims: &Json) -> Json {
    let check = [("kind", t("run")), ("run", t(&format!("research.run/{run}"))), ("claims", claims.clone())];
    obj(&[("check", obj(&check))])
}

impl<S: Store> Panel<S> {
    /// Who started the check that the verdict of the claim `id` comes from, as its page, its line in the list and what
    /// was checked say: all three the same.
    fn started_by(&mut self, id: &str) -> Option<String> {
        let page = self.page(id);
        let by = at(&page, &["started_by"]).as_text().map(str::to_owned);
        let row = self.own().into_iter().find(|row| text_at(row, &["id"]) == id).expect("its line in the list");
        assert_eq!(at(&row, &["started_by"]).as_text(), by.as_deref(), "the list");
        match at(&page, &["checked"]) {
            Json::Null => assert_eq!(by, None),
            checked => assert_eq!(at(checked, &["started_by"]).as_text(), by.as_deref(), "what was checked"),
        }
        by
    }
}

fn verdict_of(page: &Json) -> (&str, Vec<&str>) {
    let lines = items(at(page, &["verdict", "lines"])).iter().map(|line| line.as_text().expect("a line")).collect();
    (text_at(page, &["verdict", "kind"]), lines)
}

/// Never: a run that was started for one text and passes another. The host keeps with a run from which claim and for
/// which text it was started, and only that text takes it as its check, in this launch and after a reopen. A run that
/// was started elsewhere is something that was tried.
#[test]
fn a_run_passes_only_the_text_that_it_was_started_for() {
    let folder = scratch("claim-binding");
    let mut p = Panel::on_disk(&folder, false);
    let digest = |p: &mut Panel<JournalStore>, id: &str| at(&p.page(id), &["claims"]).clone();
    p.answer(CLAIM_MAKE, made(sentence("text A"), Json::Null));
    p.answer(CLAIM_MAKE, made(sentence("text A"), Json::Null));
    let a = digest(&mut p, "c1");
    assert_eq!(digest(&mut p, "c2"), a, "two claims may say the same");

    // The same run, started from no claim: it is nobody's check, and may stand among what was tried.
    let (_, run) = p.answer(panel::rows::CHECK, check_alone());
    assert_eq!(at(&run, &["claim"]), &Json::Null);
    let run = text_at(&run, &["run"]).to_owned();
    let error = p.error(CLAIM_EDIT, &edited("c1", 1, attached(&run, &a)));
    assert_eq!(error.code, code::ARGUMENT_FORM);
    let elsewhere = "check: this run was not started from c1; a run that was started elsewhere can only be named \
                     among what was tried";
    assert_eq!(error.detail, elsewhere);
    let line = obj(&[("text", t("the same check, on its own")), ("run", t(&format!("research.run/{run}")))]);
    p.answer(CLAIM_EDIT, edited("c1", 1, obj(&[("tried", Json::List(vec![line]))])));
    let page = p.page("c1");
    assert_eq!((verdict_of(&page), at(&page, &["tried"])), (("not_checked", vec![]), &texts(&["there"])));

    // Started from the claim, for text A; the claim then says B.
    let (_, started) = p.answer(panel::rows::CHECK, check_of("c1"));
    assert_eq!(text_at(&started, &["run"]), run, "a run is named by what it says");
    assert_eq!(at(&started, &["group"]), &Json::Null);
    let by_hand = obj(&[("record", t("claim/c1")), ("claims", a.clone()), ("started_by", t("solver"))]);
    assert_eq!(at(&started, &["claim"]), &by_hand);
    p.answer(CLAIM_EDIT, edited("c1", 2, sentence("text B")));
    let b = digest(&mut p, "c1");
    let error = p.error(CLAIM_EDIT, &edited("c1", 3, attached(&run, &b)));
    assert_eq!(error.code, code::ARGUMENT_FORM);
    let another = "check: this run was started for another text of c1; start it again for the present one";
    assert_eq!(error.detail, another);
    assert_eq!(verdict_of(&p.page("c1")), ("not_checked", vec![]));
    // It is no check of another claim either, with the same words though it has.
    assert_eq!(p.error(CLAIM_EDIT, &edited("c2", 1, attached(&run, &a))).detail, elsewhere.replace("c1", "c2"));

    // The text it was started for takes it.
    p.answer(CLAIM_EDIT, edited("c1", 3, sentence("text A")));
    p.answer(CLAIM_EDIT, edited("c1", 4, attached(&run, &a)));
    assert_eq!(verdict_of(&p.page("c1")), ("pass", vec![]));
    let before = p.stored("c1");
    drop(p);

    let mut p = Panel::on_disk(&folder, true);
    assert_eq!(p.stored("c1"), before);
    let (_, runs) = p.answer(panel::rows::RUNS, obj(&[]));
    let claims: Vec<&Json> = items(at(&runs, &["rows"])).iter().map(|run| at(run, &["claim"])).collect();
    assert_eq!(claims, [&Json::Null, &by_hand]);
    p.answer(panel::rows::REPRODUCE, obj(&[("run", t(&run))]));
    assert_eq!(verdict_of(&p.page("c1")), ("pass", vec![]));
    assert_eq!(p.error(CLAIM_EDIT, &edited("c2", 1, attached(&run, &a))).detail, elsewhere.replace("c1", "c2"));
    p.answer(CLAIM_EDIT, edited("c1", 5, sentence("text B")));
    assert_eq!(p.error(CLAIM_EDIT, &edited("c1", 6, attached(&run, &b))).code, code::ARGUMENT_FORM);
    // Started once more, for B: one run, and both texts have been checked with it.
    p.host.grant_mut().add(grant(&folder));
    p.answer(panel::rows::CHECK, check_of("c1"));
    p.answer(CLAIM_EDIT, edited("c1", 6, attached(&run, &b)));
    assert_eq!(verdict_of(&p.page("c1")), ("pass", vec![]));
}

/// A record that names a run which was not started for it passes nothing, whoever wrote it.
#[test]
fn a_check_past_the_host_passes_nothing_without_its_start() {
    let folder = scratch("claim-binding-past");
    let mut p = Panel::on_disk(&folder, false);
    p.answer(CLAIM_MAKE, made(sentence("the first"), Json::Null));
    let digest = at(&p.page("c1"), &["claims"]).clone();
    let (_, run) = p.answer(panel::rows::CHECK, check_alone());
    let check = attached(text_at(&run, &["run"]), &digest);
    let unstarted = with(&p.stored("c1"), "check", at(&check, &["check"]).clone());
    past_the_host(&mut p, "c2", &unstarted);
    p.press(CLAIM_EDIT, edited("c1", 1, obj(&[("tried", Json::List(Vec::new()))])));
    let page = p.page("c2");
    assert_eq!(verdict_of(&page), ("not_checked", vec!["The run was not started for this sentence."]));
    assert_eq!((at(&page, &["checked"]), at(&page, &["start"])), (&Json::Null, &Json::Null));
}

/// A run is for the text that its solver saw. A claim that was written after the check was asked for, and before it
/// begins, stops it; so does a claim that is not there or cannot be read. None of them leaves a run.
#[test]
fn a_run_is_not_started_for_a_text_that_its_solver_did_not_see() {
    let folder = scratch("claim-start");
    let mut p = Panel::on_disk(&folder, false);
    p.answer(CLAIM_MAKE, made(sentence("text A"), Json::Null));
    let edit = invoke(&mut p.shell, &mut p.layer, CLAIM_EDIT, &edited("c1", 1, sentence("text B"))).expect("sent");
    let check = invoke(&mut p.shell, &mut p.layer, panel::rows::CHECK, &check_of("c1")).expect("sent");
    assert!(p.host.run_pending(&mut p.layer).is_empty());
    assert_eq!(p.host.read(&p.layer, &edit).status, "completed");
    assert_eq!(p.host.read(&p.layer, &check).state, D2::Error { code: code::REVISION_CHANGED });

    // A write of another claim is nothing to it.
    invoke(&mut p.shell, &mut p.layer, CLAIM_MAKE, &made(sentence("another"), Json::Null)).expect("sent");
    let check = invoke(&mut p.shell, &mut p.layer, panel::rows::CHECK, &check_of("c1")).expect("sent");
    assert!(p.host.run_pending(&mut p.layer).is_empty());
    assert_eq!(p.host.read(&p.layer, &check).status, "completed");

    let runs = |p: &mut Panel<JournalStore>| items(at(&p.answer(panel::rows::RUNS, obj(&[])).1, &["rows"])).len();
    assert_eq!(runs(&mut p), 1);
    past_the_host(&mut p, "c3", &obj(&[("torn", Json::Null)]));
    p.press(CLAIM_EDIT, edited("c2", 1, sentence("the host sees the third")));
    for (id, expected) in
        [("c9", code::NAMED_OBJECT_INVALID), ("", code::NAMED_OBJECT_INVALID), ("c3", code::PERSISTENCE_FORMAT)]
    {
        assert_eq!(p.error(panel::rows::CHECK, &check_of(id)).code, expected, "{id}");
    }
    assert_eq!(runs(&mut p), 1);
}

/// Never: a check of one state that passes a claim about another. A claim that took a value of a solve along is about
/// that value's state, and a run on another state says so and decides nothing.
#[test]
fn a_check_on_another_state_than_the_claims_is_no_pass_of_it() {
    let folder = scratch("claim-state");
    let mut p = Panel::on_disk(&folder, false);
    for (id, state, kind, lines) in [
        ("c1", R01_TABLE_DIGEST.to_owned(), "pass", vec![]),
        (
            "c2",
            sha(b"state"),
            "not_checked",
            vec!["The check was made on another state than the claim's own.", "there: pass"],
        ),
    ] {
        let bytes = png(id.as_bytes());
        p.show(&sha(&bytes), &bytes);
        let origin = with(&from_solve(&sha(&bytes)), "state", t(&state));
        p.answer(CLAIM_MAKE, made(sentence("N = 14 here"), origin));
        let (_, run) = p.answer(panel::rows::CHECK, check_of(id));
        let digest = at(&p.page(id), &["claims"]).clone();
        p.answer(CLAIM_EDIT, edited(id, 1, attached(text_at(&run, &["run"]), &digest)));
        let page = p.page(id);
        assert_eq!(verdict_of(&page), (kind, lines), "{id}");
        assert_eq!(text_at(&page, &["checked", "input", "digest"]), R01_TABLE_DIGEST, "{id}: which state it was");
        let row = p.own().into_iter().find(|row| text_at(row, &["id"]) == id).expect("a row");
        for member in ["verdict", "start"] {
            assert_eq!(at(&row, &[member]), at(&page, &[member]), "{id}: the list says the same");
        }
    }
}

/// `ClaimRef.version` is the claim's revision, which its page and its row give, and not the store's count of the
/// record's writes: the two differ after a write that no edit made.
#[test]
fn an_edit_is_made_at_the_claims_revision_and_not_at_the_stores_count() {
    let folder = scratch("claim-revision");
    let mut p = Panel::on_disk(&folder, false);
    p.answer(CLAIM_MAKE, made(sentence("the first text"), Json::Null));
    let first = p.stored("c1");
    p.answer(CLAIM_EDIT, edited("c1", 1, sentence("the text that is taken back")));
    past_the_host(&mut p, "c1", &first);
    drop(p);

    let mut p = Panel::on_disk(&folder, true);
    assert_eq!(p.layer.records()["claim/c1"].version, 3);
    assert_eq!((at(&p.page("c1"), &["revision"]), at(&p.own()[0], &["revision"])), (&Json::Int(1), &Json::Int(1)));
    for stale in [2, 3] {
        let error = p.error(CLAIM_EDIT, &edited("c1", stale, sentence("late")));
        assert_eq!(error.code, code::REVISION_CHANGED);
        assert_eq!(error.detail, format!("c1 is at revision 1; this edit was made at revision {stale}"));
    }
    assert_eq!(p.answer(CLAIM_EDIT, edited("c1", 1, sentence("the next text"))).1, reference("c1", 4));
    assert_eq!(p.answer(CLAIM_EDIT, edited("c1", 4, sentence("and one more"))).1, reference("c1", 5));
}

/// Two claims that are asked for at once get two numbers: a claim's number is counted and written in one job, and a
/// job that was counted before another one wrote is refused and writes over nothing.
#[test]
fn two_claims_made_at_once_never_share_a_number() {
    let folder = scratch("claim-numbers");
    let mut p = Panel::on_disk(&folder, false);
    let make = |p: &mut Panel<JournalStore>, text: &str| {
        invoke(&mut p.shell, &mut p.layer, CLAIM_MAKE, &made(sentence(text), Json::Null)).expect("sent")
    };
    let asked = [make(&mut p, "one"), make(&mut p, "two")];
    assert!(p.host.run_pending(&mut p.layer).is_empty());
    for receipt in &asked {
        assert_eq!(p.host.read(&p.layer, receipt).status, "completed");
    }
    assert_eq!((text_at(&p.stored("c1"), &["sentence"]), text_at(&p.stored("c2"), &["sentence"])), ("one", "two"));

    let asked = [make(&mut p, "three"), make(&mut p, "four")];
    let computed = [(); 2].map(|()| {
        let job = p.layer.take_program_job().expect("queued");
        p.host.compute(job).unwrap_or_else(|_| panic!("the panel's job"))
    });
    for done in computed {
        assert!(p.host.finish(&mut p.layer, done).is_some());
    }
    assert_eq!(p.host.read(&p.layer, &asked[0]).status, "completed");
    assert_eq!(p.host.read(&p.layer, &asked[1]).state, D2::Error { code: code::REVISION_CHANGED });
    assert_eq!(text_at(&p.stored("c3"), &["sentence"]), "three");
    assert_eq!(p.own().len(), 3);
}
