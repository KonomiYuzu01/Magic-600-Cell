//! The 20 rows of the round of the ADR changes (`docs/progress/1.0/command-rows-round.json`; owner, 31 December 2026): the
//! seat that nine packages fill. All but the two of a claim are the solver's hand only, no entry takes the place of a row
//! that the layer owns, and a row that no package has built yet says so and writes nothing.

use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};

use c600_command::{
    class_before, code, Caller, CommandLayer, Direction, Error, Invocation, JobOutput, Kind, MemoryRecorder,
    MemoryStore, Overlay, Profile, Provenance, Receipt, RecordValue, Revision, Secret, Shell, Status, Table, UndoClass,
    RECORDING_START_ROW, RECORDING_STOP_ROW,
};
use c600_kernel::json::{self, Value};
use c600_kernel::Kernel;

const SECRET: [u8; 32] = [7; 32];

const LAYER: &str = r#"{"holds": {"groups": [], "orbits": [1], "pieces": [], "places": []}, "name": "n", "on": true}"#;

/// The rows with arguments of their forms. `built` is for the package that builds a row: it then has tests of its own.
const ROWS: [(&str, &str, bool); 20] = [
    ("session.branch.open", r#"{"at": 0, "name": "the long way"}"#, false),
    ("session.branch.name", r#"{"line": 0, "name": "n"}"#, false),
    ("session.branch.take", r#"{"line": 0}"#, false),
    ("session.branch.drop", r#"{"line": 0, "on": true}"#, false),
    ("solve.goal.begin", r#"{"name": "the first ring", "done": "when it is closed"}"#, true),
    ("solve.goal.name", r#"{"goal": {"record": "goal/1", "version": 1}, "name": "n"}"#, true),
    ("solve.goal.end", r#"{"goal": {"record": "goal/1", "version": 1}}"#, true),
    ("recording.stretch.set", r#"{"first": 1, "last": 2, "line": 0, "name": "n"}"#, false),
    ("protection.layer.save", LAYER, true),
    ("protection.layer.switch", r#"{"layer": {"record": "lock/1", "version": 1}, "on": false}"#, true),
    ("protection.layer.remove", r#"{"layer": {"record": "lock/1", "version": 1}}"#, true),
    ("solve.plan.set", r#"{"plan": [{"set": "order", "to": [4]}]}"#, true),
    (
        "solve.plan.take",
        r#"{"buffers": false, "orbit": 4, "plan": {"record": "plan/0", "version": 1}, "tool": true}"#,
        true,
    ),
    ("macro.socket.set", r#"{"macro": {"record": "macro/m", "version": 1}, "sockets": []}"#, true),
    ("file.box.set", r#"{"document": "docs/a.c600log", "pinned": true, "shelf": "results"}"#, true),
    ("file.log.summary", r#"{"file": "a.c600log"}"#, true),
    ("research.claim.make", r#"{"claim": {"sentence": "s"}}"#, false),
    ("research.claim.edit", r#"{"claim": {"record": "claim/c1", "version": 1}, "edit": {}}"#, false),
    ("desk.undo", r#"{"hint": {"order": 1, "target": 1}}"#, true),
    ("desk.redo", r#"{"hint": {"order": 1, "target": 1}}"#, true),
];

/// The two rows of a claim, which the research host serves as it serves the rows of its panel. They are the
/// researcher's, by their hand and by their scripts.
const CLAIMS: [&str; 2] = ["research.claim.make", "research.claim.edit"];
/// The research host's row of a check, which a script starts from a claim only.
const CHECK: &str = "research.check.run";

/// The rows whose words or numbers no recording keeps: a layer's version means nothing in another solve. The steps of the
/// desk history are not among them.
const UNRECORDED: [&str; 14] = [
    "session.branch.open",
    "session.branch.name",
    "session.branch.take",
    "session.branch.drop",
    "solve.goal.begin",
    "solve.goal.name",
    "solve.goal.end",
    "recording.stretch.set",
    "protection.layer.save",
    "protection.layer.switch",
    "protection.layer.remove",
    "solve.plan.set",
    "solve.plan.take",
    "file.box.set",
];

const SHEET: &str = r#"{"payload": [1, 2], "provenance": "block", "record": "own"}"#;

/// The prefixes of the records that only the rows of this round and of the solver's blocks write.
const RESERVED: [&str; 9] =
    ["branch/", "goal/", "stretch/", "lock/", "block/", "plan/", "macro-socket/", "box/", "claim/"];

/// The older rows that go to the handlers of the round's packages, with arguments of their forms; the last member says
/// whether the row is built.
const OLDER: [(&str, &str, bool); 6] = [
    ("session.branch.select", r#"{"head": 0}"#, false),
    ("protection.position.protect", r#"{"mode": "exact", "position": 7}"#, true),
    ("protection.position.release", r#"{"mode": "both", "position": 7}"#, true),
    ("block.add_current", r#"{"mode": "exact", "positions": [7]}"#, true),
    ("block.add_home", r#"{"mode": "position", "positions": [7]}"#, true),
    ("block.remove", r#"{"requirement": {"position": 7}}"#, true),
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

/// The table has the 20 rows as this file has them. A lock layer and what the plan gives ask first, and the summary of
/// a log alone is a job.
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

/// A row that nobody has built answers that it is not built, to a press and to the question whether it is there, and
/// writes nothing: no row says "done" that did nothing.
#[test]
fn a_row_that_is_not_built_says_so_and_writes_nothing() {
    let mut f = fixture();
    for (id, args, _) in ROWS.into_iter().chain(OLDER).filter(|row| !row.2) {
        let args = parse(args);
        let before = (f.layer.revision().clone(), f.layer.store().log.len());
        assert_eq!(f.layer.availability(id).unwrap_err().code, code::ROW_NOT_BUILT, "{id}");
        let receipt = f.press(id, args);
        assert!(matches!(receipt.status, Status::Refused(_)), "{id}: {:?}", receipt.status);
        assert_eq!(receipt.status.code(), Some(code::ROW_NOT_BUILT), "{id}");
        assert_eq!((f.layer.revision().clone(), f.layer.store().log.len()), before, "{id}");
    }
}

/// Never: an older journal's action is read by the classes of a later table. The history of an action that names none
/// goes by the table of 222 rows, which the code keeps: the rows of the round have no class there, and seven rows have
/// changed theirs since.
#[test]
fn the_classes_of_the_older_table_are_kept() {
    let changed = [
        ("protection.orbit.set", UndoClass::Workspace),
        ("protection.orbit.unlock", UndoClass::Workspace),
        ("protection.position.protect", UndoClass::Workspace),
        ("protection.position.release", UndoClass::Workspace),
        ("protection.policy.set", UndoClass::Workspace),
        ("work.layout.set", UndoClass::Layout),
        ("work.layout.reset", UndoClass::Layout),
    ];
    let table = Table::h08();
    let mut counted = 0;
    for row in table.rows() {
        let before = class_before(&row.id);
        if ROWS.iter().any(|(id, _, _)| *id == row.id) {
            assert_eq!(before, None, "{}", row.id);
        } else if let Some((_, class)) = changed.iter().find(|(id, _)| *id == row.id) {
            assert_eq!((before, row.undo), (Some(*class), UndoClass::None), "{}", row.id);
        } else if row.kind == Kind::Workspace {
            assert_eq!(before, Some(row.undo), "{}", row.id);
        } else {
            // Only the completion of a workspace row asks for a class.
            assert_eq!(before, None, "{}", row.id);
        }
        counted += usize::from(before.is_some());
    }
    assert_eq!(counted, 89, "the workspace rows of the older table");
}

/// What the session keeps: its revision, its journal's length, its records and the undo and redo of the desk.
fn stands(layer: &CommandLayer) -> String {
    let hints = [Direction::Undo, Direction::Redo].map(|way| (layer.desk_hint(way), layer.undo_hint(way)));
    format!("{:?} {} {:?} {hints:?}", layer.revision(), layer.store().log.len(), layer.records())
}

/// Never: a row writes a record that belongs to another row. Neither the row that writes any record nor a saved work sheet
/// nor an entry's output takes a name under a reserved prefix, and each of them leaves the session as it was.
#[test]
fn no_other_row_writes_under_a_reserved_prefix() {
    let mut f = fixture();
    f.layer.register_overlay("tool.m.keep", Kind::Workspace, &[], overlay("keep")).unwrap();
    f.layer.serve_row("theme.select", overlay("theme")).unwrap();
    f.layer.serve_row(CLAIMS[0], overlay("claims")).unwrap();
    assert!(matches!(f.press("workspace.set", parse(SHEET)).status, Status::Completed(_)));
    for prefix in RESERVED {
        let name = format!("{prefix}x");
        let before = stands(&f.layer);
        let write = json::object([("payload", text("p")), ("provenance", text("block")), ("record", text(&name))]);
        assert_eq!(f.press("workspace.set", write).status.code(), Some(code::ARGUMENT_FORM), "{name}");
        let save = json::object([("draft", json::object([("record", text("own"))])), ("name", text(&name))]);
        assert_eq!(f.press("worksheet.save", save).status.code(), Some(code::ARGUMENT_FORM), "{name}");
        for (row, args) in [
            ("tool.m.keep", "{}"),
            ("theme.select", r#"{"family": "dawn"}"#),
            (CLAIMS[0], r#"{"claim": {"sentence": "s"}}"#),
        ] {
            if (row, prefix) == (CLAIMS[0], "claim/") {
                continue;
            }
            let receipt = give(&mut f, row, args, &[&name]);
            assert_eq!(receipt.status.code(), Some(code::NAMED_OBJECT_INVALID), "{row} writes {name}");
            let receipt = give(&mut f, row, args, &["free", &name]);
            assert_eq!(receipt.status.code(), Some(code::NAMED_OBJECT_INVALID), "{row} writes {name} beside another");
        }
        assert_eq!(stands(&f.layer), before, "{name}");
    }
}

/// Presses a served row, whose entry gives the records `names` back, and gives the end of its job.
fn give(f: &mut Fixture, row: &str, args: &str, names: &[&str]) -> Receipt {
    let started = f.press(row, parse(args));
    let Status::Running(job) = started.status else { panic!("{row}: {:?}", started.status) };
    f.layer.take_program_job().expect("the job");
    let value = RecordValue { payload: text("p"), provenance: "block".into() };
    let records = names.iter().map(|name| ((*name).to_owned(), value.clone())).collect();
    f.layer.finish_program_job_with(job, Ok(JobOutput { value: Value::Null, views: Vec::new(), records })).unwrap()
}

/// Never: an undo or a redo writes a claim. The write of a claim is no step of any history, and the steps around it go
/// back and forward past it. Where an earlier build let another row write such a name, that step is no longer one once
/// the claim's own row has written it, and until then it can be taken back as it could.
#[test]
fn no_step_of_a_history_writes_a_claim() {
    const CLAIM: &str = r#"{"claim": {"sentence": "s"}}"#;
    let write = |record: &str| {
        json::object([("payload", text("mine")), ("provenance", text("block")), ("record", text(record))])
    };
    let mut f = fixture();
    f.layer.serve_row(CLAIMS[0], overlay("claims")).unwrap();
    f.press("workspace.set", write("one"));
    let done = give(&mut f, CLAIMS[0], CLAIM, &["claim/x"]);
    assert!(matches!(done.status, Status::Completed(_)), "{:?}", done.status);
    f.press("workspace.set", write("two"));
    let claim = |layer: &CommandLayer| layer.records().get("claim/x").map(|held| (held.version, held.value.is_some()));
    let target = |layer: &CommandLayer, way| layer.desk_hint(way).map(|hint| hint.target);
    assert_eq!(target(&f.layer, Direction::Undo), Some(3));
    for (row, way, next) in [
        ("desk.undo", Direction::Undo, Some(1)),
        ("desk.undo", Direction::Undo, None),
        ("desk.redo", Direction::Redo, Some(3)),
        ("desk.redo", Direction::Redo, None),
    ] {
        let hint = f.layer.desk_hint(way).unwrap();
        let receipt = f.press(row, json::object([("hint", hint.to_json())]));
        assert!(matches!(receipt.status, Status::Committed(_)), "{row}: {:?}", receipt.status);
        assert_eq!((target(&f.layer, way), claim(&f.layer)), (next, Some((1, true))), "{row}");
    }
    let reopen = |store: MemoryStore| {
        CommandLayer::open(kernel(), Table::h08().with_drafts(), Secret::fixed(SECRET), store).unwrap()
    };
    assert_eq!(reopen(f.layer.store().clone()).recovery(), None);
    // A journal that says that an undo wrote the claim does not replay.
    let mut store = f.layer.store().clone();
    let undone = store.log[3].record.as_mut().expect("the undone record");
    undone.name = "claim/x".into();
    assert!(reopen(store).recovery().is_some());

    // An earlier build's journal, where `workspace.set` wrote the name.
    let mut f = fixture();
    f.press("workspace.set", write("claim-x"));
    let mut store = f.layer.store().clone();
    store.log[0].record.as_mut().unwrap().name = "claim/x".into();
    store.log[0].history = None;
    let mut older = reopen(store);
    assert_eq!((older.recovery(), older.undo_hint(Direction::Undo).map(|hint| hint.target)), (None, Some(1)));
    older.set_provenance(Box::new(Reader));
    older.serve_row(CLAIMS[0], overlay("claims")).unwrap();
    f.layer = older;
    f.shell = Shell::new(Secret::fixed(SECRET), "again");
    let mut back = Fixture { layer: reopen(f.layer.store().clone()), shell: Shell::new(Secret::fixed(SECRET), "back") };
    let hint = back.layer.undo_hint(Direction::Undo).unwrap();
    let undone = back.press("session.undo", json::object([("hint", hint.to_json())]));
    assert!(matches!(undone.status, Status::Committed(_)), "{:?}", undone.status);
    let done = give(&mut f, CLAIMS[0], CLAIM, &["claim/x"]);
    assert!(matches!(done.status, Status::Completed(_)), "{:?}", done.status);
    for way in [Direction::Undo, Direction::Redo] {
        assert_eq!((f.layer.undo_hint(way), f.layer.desk_hint(way)), (None, None));
    }
}

/// No run of a solving session reaches any of the 20 or of the older rows beside them, whatever command the solver pressed
/// it with. A run that asks for a claim is told why: a claim belongs to research.
#[test]
fn no_program_reaches_the_rounds_rows() {
    let mut f = fixture();
    f.layer.register_overlay("tool.m.run", Kind::Query, &[], overlay("run")).unwrap();
    let started = f.press("tool.m.run", json::object([]));
    assert!(matches!(started.status, Status::Running(_)), "{:?}", started.status);
    let run = Caller::Runtime { run: f.layer.take_program_job().expect("the job").run() };
    for (n, (id, args, _)) in ROWS.into_iter().chain(OLDER).enumerate() {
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
        if CLAIMS.contains(&id) {
            let Status::Refused(why) = receipt.status else { unreachable!() };
            assert!(why.detail.starts_with("a claim belongs to research"), "{}", why.detail);
        }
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

/// A session of the profile `profile` whose research host serves the rows of a claim, with a run of a script in it.
fn scripted(profile: Profile) -> (Fixture, Caller) {
    let k = kernel();
    let (start, protected) = (k.solved(), k.protected_set(&[]).unwrap());
    let (table, store, secret) = (Table::h08().with_drafts(), MemoryStore::default(), Secret::fixed(SECRET));
    let mut layer = CommandLayer::new_with_profile(k, table, secret, store, "study", start, protected, profile);
    layer.set_provenance(Box::new(Reader));
    layer.set_program_capacity(4);
    for row in CLAIMS.into_iter().chain(["theme.select", CHECK, "research.run.reproduce"]) {
        layer.serve_row(row, overlay("entry")).unwrap();
    }
    layer.register_overlay("tool.m.run", Kind::Query, &[], overlay("run")).unwrap();
    layer.register_overlay("tool.m.keep", Kind::Workspace, &[], overlay("keep")).unwrap();
    let mut f = Fixture { layer, shell: Shell::new(Secret::fixed(SECRET), "shell") };
    f.press("tool.m.run", json::object([]));
    let run = Caller::Runtime { run: f.layer.take_program_job().expect("the job").run() };
    (f, run)
}

/// Never: a script of the research panel cannot make the claim that its researcher asked it for (ADR-D02.1), or the solve
/// does not open again after it did. No other row that writes is open to it, and no other profile opens these two.
#[test]
fn a_researchers_script_makes_and_edits_a_claim_and_writes_nothing_else() {
    let call = |f: &mut Fixture, run: &Caller, row: &str, args: &str| {
        let epoch = f.layer.revision().epoch;
        let command = format!("run-{row}-{}", f.layer.store().log.len());
        // A program row's envelope carries a budget, and no other's does.
        let budget = (row != "workspace.set").then_some(c600_command::Budget::CEILING);
        f.layer.invoke(run, Invocation { command, row: row.into(), args: parse(args), token: None, epoch, budget })
    };
    let rows = [
        (CLAIMS[0], r#"{"claim": {"sentence": "s"}}"#),
        (CLAIMS[1], r#"{"claim": {"record": "claim/1", "version": 1}, "edit": {}}"#),
    ];
    let (mut f, run) = scripted(Profile::Research);
    for (n, (row, args)) in rows.into_iter().enumerate() {
        let taken = call(&mut f, &run, row, args).status;
        let Status::Running(job) = taken else { panic!("{row}: {taken:?}") };
        assert_eq!(f.layer.take_program_job().expect("the job").job, job);
        let value = RecordValue { payload: text(row), provenance: "block".into() };
        let records = [("claim/1".to_owned(), value.clone())].into_iter().collect();
        let output = JobOutput { value: Value::Null, views: Vec::new(), records };
        let done = f.layer.finish_program_job_with(job, Ok(output)).unwrap();
        assert!(matches!(done.status, Status::Completed(_)), "{row}: {:?}", done.status);
        assert_eq!((f.layer.record("claim/1"), f.layer.store().log.len()), (Some(&value), n + 1));
    }
    assert_eq!((f.layer.desk_hint(Direction::Undo), f.layer.undo_hint(Direction::Undo)), (None, None));
    let before = stands(&f.layer);
    for (row, args) in [("theme.select", r#"{"family": "dawn"}"#), ("tool.m.keep", "{}"), ("workspace.set", SHEET)] {
        assert_eq!(call(&mut f, &run, row, args).status.code(), Some(code::NOT_GRANTED), "{row}");
    }
    assert_eq!(stands(&f.layer), before);
    let open = |store| CommandLayer::open(kernel(), Table::h08().with_drafts(), Secret::fixed(SECRET), store).unwrap();
    let mut store = f.layer.store().clone();
    let again = open(store.clone());
    let now = Revision { epoch: again.revision().epoch, ..f.layer.revision().clone() };
    assert_eq!((again.recovery(), again.records(), again.revision()), (None, f.layer.records(), &now));
    // The same journal of a solve says something that no solve's journal can.
    store.genesis.as_mut().unwrap().profile = Profile::Solving;
    assert!(open(store).recovery().is_some());

    for profile in [Profile::Solving, Profile::ToolAuthoring] {
        let (mut f, run) = scripted(profile);
        for (row, args) in rows {
            let Status::Refused(why) = call(&mut f, &run, row, args).status else { panic!("{row} in {profile:?}") };
            assert_eq!(why.code, code::NOT_GRANTED);
            assert!(why.detail.starts_with("a claim belongs to research"), "{}", why.detail);
        }
        assert!(f.layer.store().log.is_empty());
    }
}

/// Never: the check that a script started for a claim is refused, or the session does not open again after it. The script
/// names one of its researcher's claims with it: it starts no other check and repeats none, and no other profile lets it.
#[test]
fn a_researchers_script_starts_the_check_of_a_claim_and_no_other() {
    let args = |group: &str| {
        let group = if group.is_empty() { String::new() } else { format!(r#""group": "{group}", "#) };
        let digest = "0".repeat(64);
        format!(
            r#"{{{group}"checker": "s15.macro", "certificate": "a.json", "inputs": {{}}, "level": "poses",
                "digest": "{digest}", "puzzle": "jumbling"}}"#
        )
    };
    let call = |f: &mut Fixture, run: &Caller, row: &str, args: &str| {
        let epoch = f.layer.revision().epoch;
        let command = format!("run-{row}-{}-{}", args.len(), f.layer.store().log.len());
        let budget = Some(c600_command::Budget::CEILING);
        f.layer.invoke(run, Invocation { command, row: row.into(), args: parse(args), token: None, epoch, budget })
    };
    let (mut f, run) = scripted(Profile::Research);
    let before = stands(&f.layer);
    for group in ["", "15/macro:a.json#", "claims/c1", "claim", "claim/"] {
        let Status::Refused(why) = call(&mut f, &run, CHECK, &args(group)).status else { panic!("{group}") };
        assert_eq!(why.code, code::NOT_GRANTED, "{group}: {}", why.detail);
        assert!(why.detail.starts_with("a script starts a check from a claim"), "{}", why.detail);
    }
    let again = call(&mut f, &run, "research.run.reproduce", r#"{"run": "r"}"#);
    assert_eq!(again.status.code(), Some(code::NOT_GRANTED));
    assert_eq!(stands(&f.layer), before);

    let taken = call(&mut f, &run, CHECK, &args("claim/c1")).status;
    let Status::Running(job) = taken else { panic!("{taken:?}") };
    assert_eq!(f.layer.take_program_job().expect("the job").caller, run);
    let value = RecordValue { payload: text("a run"), provenance: "block".into() };
    let records = [("research.run/1".to_owned(), value)].into_iter().collect();
    let done = f.layer.finish_program_job_with(job, Ok(JobOutput { value: Value::Null, views: Vec::new(), records }));
    assert!(matches!(done.unwrap().status, Status::Completed(_)));
    let open = |store| CommandLayer::open(kernel(), Table::h08().with_drafts(), Secret::fixed(SECRET), store).unwrap();
    let mut store = f.layer.store().clone();
    let again = open(store.clone());
    assert_eq!((again.recovery(), again.records()), (None, f.layer.records()));
    store.genesis.as_mut().unwrap().profile = Profile::Solving;
    assert!(open(store).recovery().is_some(), "no solve's journal can say it");

    for profile in [Profile::Solving, Profile::ToolAuthoring] {
        let (mut f, run) = scripted(profile);
        for group in ["claim/c1", ""] {
            let Status::Refused(why) = call(&mut f, &run, CHECK, &args(group)).status else { panic!("{profile:?}") };
            assert_eq!(why.code, code::NOT_GRANTED, "{}", why.detail);
        }
        assert!(f.layer.store().log.is_empty());
    }
}

/// No entry of a module takes the place of a row that the layer owns, built or not. The research host serves the two rows
/// of a claim.
#[test]
fn no_entry_takes_the_place_of_the_solvers_rows() {
    for id in ROWS.into_iter().chain(OLDER).map(|row| row.0) {
        let mut table = Table::h08();
        let served = table.serve_row(id, overlay("entry"));
        match CLAIMS.contains(&id) {
            true => assert!(served.is_ok(), "{id}: {served:?}"),
            false => assert_eq!(served.unwrap_err().code, code::OVERLAY_ROW_CONFLICT, "{id}"),
        }
    }
}

/// A recording keeps the steps of the desk history and their undo and redo, the solver's blocks, and none of the solver's
/// words and locks.
#[test]
fn a_recording_keeps_the_desks_steps_and_no_words() {
    let mut f = fixture();
    let started = f.press(RECORDING_START_ROW, json::object([("name", text("r"))]));
    assert!(matches!(started.status, Status::Completed(_)), "{:?}", started.status);
    for (id, args, _) in ROWS.into_iter().chain(OLDER) {
        f.press(id, parse(args));
    }
    f.press(RECORDING_STOP_ROW, json::object([("recording", text("r"))]));
    let kept: Vec<&str> =
        f.layer.recording("r").expect("the recording").steps.iter().map(|step| step.row.as_str()).collect();
    let older = ["block.add_current", "block.add_home", "block.remove"];
    let expected = ROWS.iter().map(|row| row.0).filter(|id| !UNRECORDED.contains(id)).chain(older);
    assert_eq!(kept, expected.collect::<Vec<_>>());
}

/// The references name one version of one record under the prefix of their kind, the open types take an object or a
/// list of at most 256 KiB, and an action is a number.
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
    let members = |places: &str, groups: &str, orbits: &str| {
        format!(r#"{{"groups": [{groups}], "orbits": [{orbits}], "pieces": [{places}], "places": [{places}]}}"#)
    };
    for good in [members("", "", ""), members("0, 177119", r#""set/a", "block/home""#, "0, 34")] {
        cases.push(("LayerMembers", good, true));
    }
    let many: Vec<String> = (0..2_049).map(|n| n.to_string()).collect();
    for bad in [
        "{}".to_owned(),
        "[]".to_owned(),
        "null".to_owned(),
        members("177120", "", ""),
        members("-1", "", ""),
        members("\"1\"", "", ""),
        members("", "1", ""),
        members("", "", "35"),
        members(&many.join(", "), "", ""),
        r#"{"groups": [], "orbits": [], "pieces": []}"#.to_owned(),
        r#"{"groups": [], "more": [], "orbits": [], "pieces": [], "places": []}"#.to_owned(),
    ] {
        cases.push(("LayerMembers", bad, false));
    }
    let forms = [
        ("PositionId", &["0", "177119"][..], &["-1", "177120", "\"1\"", "[1]", "null"][..]),
        ("PositionIds", &["[0]", "[177119, 5, 5]"], &["[]", "[177120]", "[-1]", "7", "[\"1\"]", "null"]),
        (
            "BlockRequirementRef",
            &[r#"{"position": 7}"#, r#"{"block": "home", "position": 7}"#, r#"{"block": "current", "position": 0}"#],
            &[
                "7",
                "{}",
                r#"{"block": "home"}"#,
                r#"{"position": 177120}"#,
                r#"{"block": "other", "position": 7}"#,
                r#"{"block": null, "position": 7}"#,
                r#"{"more": 1, "position": 7}"#,
            ],
        ),
    ];
    for (ty, good, bad) in forms {
        cases.extend(good.iter().map(|value| (ty, value.to_string(), true)));
        cases.extend(bad.iter().map(|value| (ty, value.to_string(), false)));
    }
    for ty in ["PlanEdits", "ClaimText", "ClaimOrigin"] {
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
