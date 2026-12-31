//! The 20 rows of the round of the ADR changes (`docs/progress/1.0/command-rows-round.json`; owner, 31 December 2026): the
//! seat that nine packages fill. All but the two of a claim are the solver's hand only, no entry takes the place of a row
//! that the layer owns, and a row that no package has built yet says so and writes nothing.

use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};

use c600_command::{
    code, Caller, CommandLayer, Error, Invocation, Kind, MemoryRecorder, MemoryStore, Overlay, Profile, Provenance,
    Receipt, Secret, Shell, Status, Table, UndoClass, RECORDING_START_ROW, RECORDING_STOP_ROW,
};
use c600_kernel::json::{self, Value};
use c600_kernel::Kernel;

const SECRET: [u8; 32] = [7; 32];

/// The rows with arguments of their forms. `built` is for the package that builds a row: it then has tests of its own.
const ROWS: [(&str, &str, bool); 20] = [
    ("session.branch.open", r#"{"at": 0, "name": "the long way"}"#, false),
    ("session.branch.name", r#"{"line": 0, "name": "n"}"#, false),
    ("session.branch.take", r#"{"line": 0}"#, false),
    ("session.branch.drop", r#"{"line": 0, "on": true}"#, false),
    ("solve.goal.begin", r#"{"name": "the first ring", "done": "when it is closed"}"#, false),
    ("solve.goal.name", r#"{"goal": {"record": "goal/1", "version": 1}, "name": "n"}"#, false),
    ("solve.goal.end", r#"{"goal": {"record": "goal/1", "version": 1}}"#, false),
    ("recording.stretch.set", r#"{"first": 1, "last": 2, "line": 0, "name": "n"}"#, false),
    ("protection.layer.save", r#"{"holds": {"orbits": [1]}, "name": "n", "on": true}"#, false),
    ("protection.layer.switch", r#"{"layer": {"record": "lock/1", "version": 1}, "on": false}"#, false),
    ("protection.layer.remove", r#"{"layer": {"record": "lock/1", "version": 1}}"#, false),
    ("solve.plan.set", r#"{"plan": []}"#, false),
    (
        "solve.plan.take",
        r#"{"buffers": false, "orbit": 4, "plan": {"record": "plan/0", "version": 1}, "tool": true}"#,
        false,
    ),
    ("macro.socket.set", r#"{"macro": {"record": "macro/m", "version": 1}, "sockets": []}"#, false),
    ("file.box.set", r#"{"document": "a.c600log", "pinned": true, "shelf": "rings"}"#, false),
    ("file.log.summary", r#"{"file": "a.c600log"}"#, false),
    ("research.claim.make", r#"{"claim": {"sentence": "s"}}"#, false),
    ("research.claim.edit", r#"{"claim": {"record": "claim/c1", "version": 1}, "edit": {}}"#, false),
    ("desk.undo", r#"{"hint": {"order": 1, "target": 1}}"#, false),
    ("desk.redo", r#"{"hint": {"order": 1, "target": 1}}"#, false),
];

/// The two rows of a claim, which the research host serves as it serves the rows of its panel. They are the researcher's, by
/// their hand and by their scripts.
const CLAIMS: [&str; 2] = ["research.claim.make", "research.claim.edit"];

/// The rows whose words or numbers no recording keeps. The locks and the steps of the desk history are not among them.
const UNRECORDED: [&str; 10] = [
    "session.branch.open",
    "session.branch.name",
    "session.branch.take",
    "session.branch.drop",
    "solve.goal.begin",
    "solve.goal.name",
    "solve.goal.end",
    "recording.stretch.set",
    "solve.plan.set",
    "file.box.set",
];

struct Reader;

impl Provenance for Reader {
    fn check(&self, _block: &[u8]) -> Result<(), Error> {
        Ok(())
    }

    fn admit(&self, _block: &[u8]) -> Result<(), Error> {
        Ok(())
    }
}

fn repository() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..")
}

fn kernel() -> Arc<Kernel> {
    static KERNEL: OnceLock<Arc<Kernel>> = OnceLock::new();
    KERNEL
        .get_or_init(|| match Kernel::load(&repository().join("assets")) {
            Ok(kernel) => Arc::new(kernel),
            Err(error) => panic!("the model in assets/ does not load: {error}"),
        })
        .clone()
}

fn parse(text: &str) -> Value {
    json::parse(text.as_bytes()).unwrap()
}

fn text(s: &str) -> Value {
    Value::String(s.to_owned())
}

fn overlay(entry: &str) -> Overlay {
    Overlay { module: "tools/fixture".into(), entry: entry.into() }
}

struct Fixture {
    layer: CommandLayer,
    shell: Shell,
}

fn fixture() -> Fixture {
    let k = kernel();
    let (start, protected) = (k.solved(), k.protected_set(&[]).unwrap());
    let table = Table::h08().with_drafts();
    let mut layer = CommandLayer::new(k, table, Secret::fixed(SECRET), MemoryStore::default(), "s1", start, protected);
    layer.set_provenance(Box::new(Reader));
    layer.set_recorder(Box::new(MemoryRecorder::new())).unwrap();
    Fixture { layer, shell: Shell::new(Secret::fixed(SECRET), "shell") }
}

impl Fixture {
    fn press(&mut self, row: &str, args: Value) -> Receipt {
        self.shell.invoke(&mut self.layer, row, args).unwrap()
    }
}

/// The table has the 20 rows as this file has them. A lock layer and what the plan gives ask first, and the summary of a log
/// alone is a job.
#[test]
fn the_rounds_rows_are_the_tables() {
    let table = Table::h08();
    for (id, args, _) in ROWS {
        let row = table.row(id).unwrap_or_else(|| panic!("{id}"));
        let summary = id == "file.log.summary";
        assert_eq!((row.kind == Kind::Query, row.job), (summary, summary), "{id}");
        assert!(matches!(row.kind, Kind::Workspace | Kind::Commit) || summary, "{id}: {:?}", row.kind);
        let asks = id.starts_with("protection.layer.") || id == "solve.plan.take";
        assert_eq!(row.gates, if asks { vec!["confirm".to_owned()] } else { Vec::new() }, "{id}");
        let given = parse(args);
        for (name, ty) in &row.arguments {
            let known = given.as_object().unwrap().contains_key(name) || ty.ends_with('?') || ty == "UserActionToken";
            assert!(known, "{id} has no example of `{name}: {ty}`");
        }
    }
    let steps: Vec<&str> =
        ROWS.iter().map(|row| row.0).filter(|id| table.row(id).unwrap().undo == UndoClass::Workspace).collect();
    assert_eq!(steps, ["solve.plan.take", "macro.socket.set"], "the steps of the desk history: no lock is one");
}

/// A row that nobody has built answers that it is not built, to a press and to the question whether it is there, and writes
/// nothing: no row says "done" that did nothing.
#[test]
fn a_row_that_is_not_built_says_so_and_writes_nothing() {
    let mut f = fixture();
    for (id, args, built) in ROWS {
        if built {
            continue;
        }
        let before = (f.layer.revision().clone(), f.layer.store().log.len());
        assert_eq!(f.layer.availability(id).unwrap_err().code, code::ROW_NOT_BUILT, "{id}");
        let receipt = f.press(id, parse(args));
        assert!(matches!(receipt.status, Status::Refused(_)), "{id}: {:?}", receipt.status);
        assert_eq!(receipt.status.code(), Some(code::ROW_NOT_BUILT), "{id}");
        assert_eq!((f.layer.revision().clone(), f.layer.store().log.len()), before, "{id}");
    }
}

/// No run of a solving session reaches any of the 20, whatever command the solver pressed it with.
#[test]
fn no_program_reaches_the_rounds_rows() {
    let mut f = fixture();
    f.layer.register_overlay("tool.m.run", Kind::Query, &[], overlay("run")).unwrap();
    let started = f.press("tool.m.run", json::object([]));
    assert!(matches!(started.status, Status::Running(_)), "{:?}", started.status);
    let run = Caller::Runtime { run: f.layer.take_program_job().expect("the job").run() };
    for (n, (id, args, _)) in ROWS.into_iter().enumerate() {
        let commit = Table::h08().row(id).unwrap().kind == Kind::Commit;
        let invocation = Invocation {
            command: format!("run-{n}"),
            row: id.to_owned(),
            args: parse(args),
            token: None,
            epoch: f.layer.revision().epoch,
            budget: None,
        };
        let receipt = f.layer.invoke(&run, invocation);
        let expected = if commit { code::COMMIT_ROW_REFUSED } else { code::NOT_GRANTED };
        assert_eq!(receipt.status.code(), Some(expected), "{id}: {:?}", receipt.status);
    }
}

/// A run of a research session meets the rows of a claim as it meets the other rows of the research panel, and no other of
/// the 20.
#[test]
fn a_researchers_run_meets_a_claim_as_any_research_row() {
    let k = kernel();
    let (start, protected) = (k.solved(), k.protected_set(&[]).unwrap());
    let (table, store, profile) = (Table::h08().with_drafts(), MemoryStore::default(), Profile::Research);
    let secret = Secret::fixed(SECRET);
    let mut layer = CommandLayer::new_with_profile(k, table, secret, store, "research", start, protected, profile);
    layer.set_provenance(Box::new(Reader));
    let mut f = Fixture { layer, shell: Shell::new(Secret::fixed(SECRET), "shell") };
    let started = |f: &mut Fixture| {
        f.layer.register_overlay("tool.m.run", Kind::Query, &[], overlay("run")).unwrap();
        f.press("tool.m.run", json::object([]));
        Caller::Runtime { run: f.layer.take_program_job().expect("the job").run() }
    };
    let run = started(&mut f);
    let answer = |f: &mut Fixture, id: &str, args: &str| {
        let epoch = f.layer.revision().epoch;
        let (command, args) = (format!("run-{id}-{epoch}-{}", args.len()), parse(args));
        let call = Invocation { command, row: id.to_owned(), args, token: None, epoch, budget: None };
        f.layer.invoke(&run, call).status.code().expect("a refusal").to_owned()
    };
    let check = answer(&mut f, "research.run.reproduce", r#"{"run": "r"}"#);
    assert_eq!(check, code::ROW_NOT_BUILT);
    for (id, args, _) in ROWS {
        let commit = Table::h08().row(id).unwrap().kind == Kind::Commit;
        let expected = match (CLAIMS.contains(&id), commit) {
            (true, _) => check.as_str(),
            (_, true) => code::COMMIT_ROW_REFUSED,
            (_, false) => code::NOT_GRANTED,
        };
        assert_eq!(answer(&mut f, id, args), expected, "{id}");
    }
}

/// No entry of a module takes the place of a row that the layer owns, built or not. The research host serves the two rows
/// of a claim.
#[test]
fn no_entry_takes_the_place_of_the_solvers_rows() {
    for (id, _, _) in ROWS {
        let mut table = Table::h08();
        let served = table.serve_row(id, overlay("entry"));
        match CLAIMS.contains(&id) {
            true => assert!(served.is_ok(), "{id}: {served:?}"),
            false => assert_eq!(served.unwrap_err().code, code::OVERLAY_ROW_CONFLICT, "{id}"),
        }
    }
}

/// A recording keeps the locks, the steps of the desk history and their undo and redo, and none of the solver's words.
#[test]
fn a_recording_keeps_the_desks_steps_and_no_words() {
    let mut f = fixture();
    let started = f.press(RECORDING_START_ROW, json::object([("name", text("r"))]));
    assert!(matches!(started.status, Status::Completed(_)), "{:?}", started.status);
    for (id, args, _) in ROWS {
        f.press(id, parse(args));
    }
    f.press(RECORDING_STOP_ROW, json::object([("recording", text("r"))]));
    let kept: Vec<&str> =
        f.layer.recording("r").expect("the recording").steps.iter().map(|step| step.row.as_str()).collect();
    let expected: Vec<&str> = ROWS.iter().map(|row| row.0).filter(|id| !UNRECORDED.contains(id)).collect();
    assert_eq!(kept, expected);
}

/// The references name one version of one record under the prefix of their kind, the open types take an object or a list of
/// at most 256 KiB, and an action is a number.
#[test]
fn the_rounds_arguments_have_closed_forms() {
    let mut f = fixture();
    let list = |letters: usize| format!("[\"{}\"]", "a".repeat(letters));
    let mut cases = Vec::new();
    let references = [
        ("GoalRef", "goal/"),
        ("StretchRef", "stretch/"),
        ("LayerRef", "lock/"),
        ("PlanRef", "plan/"),
        ("ClaimRef", "claim/"),
    ];
    for (ty, prefix) in references {
        let named = |record: &str, version: &str| format!(r#"{{"record": "{record}", "version": {version}}}"#);
        cases.push((ty, named(&format!("{prefix}1"), "1"), true));
        for bad in [
            named(prefix, "1"),
            named("macro/m", "1"),
            named("research.claim/c1", "1"),
            named(&format!("{prefix}1"), "0"),
            named(&format!("{prefix}1"), "-1"),
            named(&format!("{prefix}1"), "\"1\""),
            format!(r#"{{"record": "{prefix}1"}}"#),
            format!(r#"{{"record": "{prefix}1", "version": 1, "more": 1}}"#),
            format!("\"{prefix}1\""),
        ] {
            cases.push((ty, bad, false));
        }
    }
    for ty in ["LayerMembers", "PlanEdits", "SocketList", "ClaimText", "ClaimOrigin"] {
        let most = 256 * 1024;
        for good in ["{}".to_owned(), "[]".to_owned(), r#"{"a": [1]}"#.to_owned(), list(most - 4)] {
            cases.push((ty, good, true));
        }
        for bad in ["1".to_owned(), "\"a\"".to_owned(), "true".to_owned(), "null".to_owned(), list(most - 3)] {
            cases.push((ty, bad, false));
        }
    }
    for ty in ["ActionNumber", "JournalHeadRef"] {
        cases.push((ty, "0".to_owned(), true));
        cases.push((ty, "-1".to_owned(), false));
        cases.push((ty, "\"1\"".to_owned(), false));
    }
    for (n, (ty, value, formed)) in cases.into_iter().enumerate() {
        let row = format!("tool.form{n}");
        f.layer.register_overlay(&row, Kind::Query, &[("value", ty)], overlay("forms")).unwrap();
        let shown: String = value.chars().take(80).collect();
        let receipt = f.press(&row, json::object([("value", parse(&value))]));
        match formed {
            true => assert!(matches!(receipt.status, Status::Running(_)), "{ty} {shown}: {:?}", receipt.status),
            false => assert_eq!(receipt.status.code(), Some(code::ARGUMENT_FORM), "{ty} {shown}"),
        }
        if let Some(job) = f.layer.take_program_job() {
            f.layer.finish_program_job(job.job, Ok(Value::Null)).unwrap();
        }
    }
}
