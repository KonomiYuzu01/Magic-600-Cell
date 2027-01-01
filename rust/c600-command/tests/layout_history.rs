//! ADR-D01's layout history and explore state (owner, 22 November 2026, item 4; ADR-D01.14, ADR-D01.39; draft).
//!
//! A completion of a workspace row whose undo class is `layout` is a step of the layout history, which `layout.undo`
//! and `layout.redo` step and `session.undo` and `session.redo` never reach; the move history's steps are out of the
//! layout rows' reach the same way. A step journals as a workspace transaction, and its undo or redo as an undo or redo
//! transaction whose row names the history, so a reopen rebuilds both histories from the journal. A change of the
//! arrangement alone stands in no history (owner, 31 December 2026), but in the solves of earlier builds. While the
//! explore state is on, every commit row but the two layout rows is refused before its token is spent.

use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};

use c600_command::customisation::{
    Change, FilterAsk, Operation, Origin, Run, Staged, CUSTOMISATION_ROWS, LAYOUT_RECORD, OVERLAY_RECORD,
};
use c600_command::documents::CheckedFile;
use c600_command::layer::{EXPLORE_ROW, LAYOUT_REDO_ROW, LAYOUT_UNDO_ROW};
use c600_command::{
    code, draft_args, eligibility, Caller, CommandLayer, Completion, CompletionKind, Direction, Error, Fate,
    HeadlessFrames, Invocation, JobOutput, Kind, MemoryRecorder, MemoryStore, Overlay, PlayStatus, Provenance, Receipt,
    RecordValue, Recorded, RecordedStep, Recording, Secret, Shell, Stands, Status, Table, TransactionKind, RECORD_ROW,
    ROLLBACK_ROW,
};
use c600_kernel::json::{self, Value};
use c600_kernel::Kernel;

const SECRET: [u8; 32] = [7; 32];
const THEME: &str = "theme.select";
const DENSITY: &str = "density.preset.set";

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

fn text(s: &str) -> Value {
    Value::String(s.to_owned())
}

fn word(letters: &[i64]) -> Value {
    json::parse(format!(r#"[{{"kind": "word", "moves": {letters:?}}}]"#).as_bytes()).unwrap()
}

fn preview_args(id: u64) -> Value {
    json::object([("preview", Value::Int(id as i64))])
}

fn record(payload: &str) -> RecordValue {
    RecordValue { payload: text(payload), provenance: "block".into() }
}

fn code_of(receipt: &Receipt) -> &'static str {
    receipt.status.code().unwrap_or_else(|| panic!("not refused or failed: {:?}", receipt.status))
}

fn committed(receipt: &Receipt) -> bool {
    matches!(receipt.status, Status::Committed(_))
}

/// The host's provenance reader as the tests stand it in: it accepts every block.
struct Reader;

impl Provenance for Reader {
    fn check(&self, _block: &[u8]) -> Result<(), Error> {
        Ok(())
    }

    fn admit(&self, _block: &[u8]) -> Result<(), Error> {
        Ok(())
    }
}

struct Fixture {
    layer: CommandLayer,
    shell: Shell,
    frames: HeadlessFrames,
}

/// A session at the solved state that protects nothing, on H-08's table with its drafts, the test reader, and
/// `theme.select` and `density.preset.set` served.
fn fixture() -> Fixture {
    let k = kernel();
    let (start, protected) = (k.solved(), k.protected_set(&[]).unwrap());
    let table = Table::h08().with_drafts();
    let mut layer = CommandLayer::new(k, table, Secret::fixed(SECRET), MemoryStore::default(), "s1", start, protected);
    layer.set_provenance(Box::new(Reader));
    serve(&mut layer);
    Fixture { layer, shell: Shell::new(Secret::fixed(SECRET), "shell"), frames: HeadlessFrames::new() }
}

fn serve(layer: &mut CommandLayer) {
    let overlay = |entry: &str| Overlay { module: "tools/design".into(), entry: entry.into() };
    layer.serve_row(THEME, overlay("theme")).unwrap();
    layer.serve_row(DENSITY, overlay("density")).unwrap();
}

/// A reopen of `layer`'s store; the host serves the rows again.
fn reopen(layer: &CommandLayer) -> CommandLayer {
    let store = layer.store().clone();
    let mut reopened = CommandLayer::open(kernel(), Table::h08().with_drafts(), Secret::fixed(SECRET), store).unwrap();
    reopened.set_provenance(Box::new(Reader));
    serve(&mut reopened);
    reopened
}

impl Fixture {
    /// Previews, presents and commits `recipe` through the command route.
    fn commit(&mut self, recipe: &Value) -> Receipt {
        let receipt = self.shell.invoke(&mut self.layer, "operation.preview", draft_args(recipe)).unwrap();
        let Status::Running(id) = receipt.status else { panic!("preview not admitted: {:?}", receipt.status) };
        assert_eq!(self.layer.run_jobs(), 1);
        self.frames.present(&mut self.shell, &mut self.layer, id).unwrap();
        let press = self.shell.prepare(&self.layer, "operation.execute", preview_args(id)).unwrap();
        self.shell.send(&mut self.layer, press)
    }

    /// Invokes a served layout row and completes its job with the one record `name` = `payload`.
    fn step(&mut self, row: &str, args: Value, name: &str, payload: &str) -> Receipt {
        let started = self.shell.invoke(&mut self.layer, row, args).unwrap();
        let Status::Running(job) = started.status else { panic!("{row} not admitted: {:?}", started.status) };
        assert_eq!(self.layer.take_program_job().map(|taken| taken.job), Some(job));
        let records = [(name.to_owned(), record(payload))].into_iter().collect();
        let output = JobOutput { value: Value::Null, views: Vec::new(), records };
        let done = self.layer.finish_program_job_with(job, Ok(output)).unwrap();
        assert!(
            matches!(done.status, Status::Completed(Completion { kind: CompletionKind::Workspace, .. })),
            "{:?}",
            done.status
        );
        done
    }

    fn theme(&mut self, name: &str, payload: &str) -> Receipt {
        self.step(THEME, json::object([("family", text("dawn"))]), name, payload)
    }

    /// `workspace.set` of `name` = `payload`: a step of the move history (undo class `workspace`).
    fn write(&mut self, name: &str, payload: &str) -> Receipt {
        let args = json::object([("payload", text(payload)), ("provenance", text("block")), ("record", text(name))]);
        self.shell.invoke(&mut self.layer, RECORD_ROW, args).unwrap()
    }

    fn press(&mut self, keys: &str) -> Result<Receipt, Error> {
        self.shell.press(&mut self.layer, keys, false).map(|receipt| receipt.expect("a bound key"))
    }

    /// The next step of the layout history. It has no key: a button of the window presses the row (ADR-D01.14).
    fn layout(&mut self, direction: Direction) -> Result<Receipt, Error> {
        layout_step(&mut self.layer, &mut self.shell, direction)
    }

    fn payload(&self, name: &str) -> Option<Value> {
        self.layer.record(name).map(|value| value.payload.clone())
    }

    fn last_order(&self) -> Option<u64> {
        self.layer.store().log.last().map(|t| t.order)
    }

    fn explore(&mut self, on: bool) -> Receipt {
        self.shell.invoke(&mut self.layer, EXPLORE_ROW, json::object([("on", Value::Bool(on))])).unwrap()
    }

    /// Starts `tool.probe` (registered by the test) from the shell and takes its job: the job and the caller of a run
    /// inside a command the solver invoked.
    fn probe(&mut self) -> (u64, Caller) {
        let probe = self.shell.invoke(&mut self.layer, "tool.probe", json::object([])).unwrap();
        assert!(matches!(probe.status, Status::Running(_)), "{:?}", probe.status);
        let taken = self.layer.take_program_job().expect("the probe's job");
        (taken.job, Caller::Runtime { run: taken.run() })
    }

    /// `explore.set {on}` from `caller`'s run under command ID `command`.
    fn run_explore(&mut self, caller: &Caller, command: &str, on: bool) -> Receipt {
        let invocation = Invocation {
            command: command.into(),
            row: EXPLORE_ROW.into(),
            args: json::object([("on", Value::Bool(on))]),
            token: None,
            epoch: self.layer.revision().epoch,
            budget: None,
        };
        self.layer.invoke(caller, invocation)
    }

    fn desk_step(&mut self, direction: Direction) -> Receipt {
        let row = if direction == Direction::Undo { "desk.undo" } else { "desk.redo" };
        let hint = self.layer.desk_hint(direction).expect("a step of the desk");
        self.shell.invoke(&mut self.layer, row, json::object([("hint", hint.to_json())])).unwrap()
    }
}

fn layout_step(layer: &mut CommandLayer, shell: &mut Shell, direction: Direction) -> Result<Receipt, Error> {
    let row = if direction == Direction::Undo { LAYOUT_UNDO_ROW } else { LAYOUT_REDO_ROW };
    let hint = layer.layout_hint(direction).ok_or_else(|| Error::new(code::UNDO_SUPERSEDED, "no step"))?;
    shell.invoke(layer, row, json::object([("hint", hint.to_json())]))
}

fn register_probe(layer: &mut CommandLayer) {
    layer.register_overlay("tool.probe", Kind::Query, &[], Overlay { module: "t".into(), entry: "p".into() }).unwrap();
}

/// ADR-D01.14: a design-profile step is the layout history's, not the move history's. `layout.undo` undoes it and
/// `layout.redo` redoes it, while `Ctrl+KeyZ` passes over it to the commit before it; each history's redo survives a
/// step of the other. The steps journal as a workspace transaction and as undo and redo transactions whose rows name
/// the history, and a reopen rebuilds both histories.
#[test]
fn a_layout_step_is_undone_in_its_own_history() {
    let mut f = fixture();
    assert!(committed(&f.commit(&word(&[1]))));
    let commit = f.last_order().unwrap();
    assert_eq!(f.layer.layout_hint(Direction::Undo), None);
    f.theme("design/theme", "dawn");
    let step = f.last_order().unwrap();
    assert_eq!(f.layer.undo_hint(Direction::Undo).map(|h| h.target), Some(commit), "session.undo passes the step");
    assert_eq!(f.layer.layout_hint(Direction::Undo).map(|h| h.target), Some(step));
    assert_eq!(f.layer.availability(LAYOUT_UNDO_ROW), Ok(()));
    assert_eq!(f.layer.availability(LAYOUT_REDO_ROW).unwrap_err().code, code::UNDO_SUPERSEDED);

    let undone = f.layout(Direction::Undo).unwrap();
    assert!(committed(&undone), "{:?}", undone.status);
    assert_eq!(f.payload("design/theme"), None);
    assert_eq!(f.layer.layout_hint(Direction::Redo).map(|h| h.target), Some(step));
    assert_eq!(f.layer.layout_hint(Direction::Undo), None);
    assert_eq!(f.layer.undo_hint(Direction::Undo).map(|h| h.target), Some(commit));

    assert!(committed(&f.press("Ctrl+KeyZ").unwrap()), "the move history undoes the commit");
    assert_eq!(f.layer.undo_hint(Direction::Redo).map(|h| h.target), Some(commit));
    assert_eq!(f.layer.layout_hint(Direction::Redo).map(|h| h.target), Some(step), "a move undo keeps the layout redo");

    assert!(committed(&f.layout(Direction::Redo).unwrap()));
    assert_eq!(f.payload("design/theme"), Some(text("dawn")));
    assert_eq!(f.layer.undo_hint(Direction::Redo).map(|h| h.target), Some(commit), "a layout redo keeps the move redo");

    let log = &f.layer.store().log;
    let kinds: Vec<(TransactionKind, &str)> = log.iter().map(|t| (t.kind, t.row.as_str())).collect();
    assert_eq!(
        kinds,
        [
            (TransactionKind::Commit, "operation.execute"),
            (TransactionKind::Workspace, THEME),
            (TransactionKind::Undo, LAYOUT_UNDO_ROW),
            (TransactionKind::Undo, "session.undo"),
            (TransactionKind::Redo, LAYOUT_REDO_ROW),
        ]
    );
    assert_eq!(log[2].target, Some(step));
    assert_eq!(log[2].pre, log[2].post, "a layout undo moves no label");

    let g = reopen(&f.layer);
    for direction in [Direction::Undo, Direction::Redo] {
        assert_eq!(g.layout_hint(direction), f.layer.layout_hint(direction), "{direction:?}");
        assert_eq!(g.undo_hint(direction), f.layer.undo_hint(direction), "{direction:?}");
    }
    assert_eq!(g.record("design/theme").map(|v| v.payload.clone()), Some(text("dawn")));
}

/// Neither history's rows reach the other's steps: with only a layout step, `Ctrl+KeyZ` has no target, and a
/// `session.undo` carrying the layout hint is `KN5:stale.undo_superseded`; with only a commit, a `layout.undo` carrying
/// the move hint is refused the same way. Nothing is written for either refusal.
#[test]
fn neither_history_reaches_the_others_steps() {
    let mut f = fixture();
    f.theme("design/theme", "dawn");
    let layout = f.layer.layout_hint(Direction::Undo).expect("the step");
    assert_eq!(f.layer.undo_hint(Direction::Undo), None);
    assert_eq!(f.press("Ctrl+KeyZ").unwrap_err().code, code::UNDO_SUPERSEDED);
    assert_eq!(f.layer.availability("session.undo").unwrap_err().code, code::UNDO_SUPERSEDED);
    let hint = json::object([("hint", layout.to_json())]);
    let forged = f.shell.invoke(&mut f.layer, "session.undo", hint).unwrap();
    assert_eq!(code_of(&forged), code::UNDO_SUPERSEDED);
    assert_eq!(f.layer.store().log.len(), 1);

    let mut g = fixture();
    assert!(committed(&g.commit(&word(&[1]))));
    let moves = g.layer.undo_hint(Direction::Undo).expect("the commit");
    assert_eq!(g.layer.layout_hint(Direction::Undo), None);
    assert_eq!(g.layout(Direction::Undo).unwrap_err().code, code::UNDO_SUPERSEDED);
    let hint = json::object([("hint", moves.to_json())]);
    let forged = g.shell.invoke(&mut g.layer, LAYOUT_UNDO_ROW, hint).unwrap();
    assert_eq!(code_of(&forged), code::UNDO_SUPERSEDED);
    assert_eq!(g.layer.store().log.len(), 1);
}

/// A step of one history cuts the other history's actions that wrote one of its records, so no undo writes over the
/// newer step: a write of the desk to a record that a layout step wrote leaves the layout history without that step, and a
/// layout step that writes a record a write of the desk wrote leaves the desk's history without that write. A step that
/// writes another record cuts nothing.
#[test]
fn a_step_of_one_history_cuts_the_others_writes_of_its_records() {
    let mut f = fixture();
    f.theme("shared", "layout");
    f.theme("design/theme", "dawn");
    let kept = f.last_order().unwrap();
    assert!(matches!(f.write("shared", "desk").status, Status::Completed(_)));
    let write = f.last_order().unwrap();
    assert_eq!(f.layer.layout_hint(Direction::Undo).map(|h| h.target), Some(kept), "the older shared step is cut");
    assert_eq!(f.layer.desk_hint(Direction::Undo).map(|h| h.target), Some(write));
    assert!(committed(&f.layout(Direction::Undo).unwrap()));
    assert_eq!(f.layer.layout_hint(Direction::Undo), None, "the cut step is not reached beneath the kept one");
    assert_eq!(f.payload("shared"), Some(text("desk")));

    let mut g = fixture();
    assert!(matches!(g.write("shared", "desk").status, Status::Completed(_)));
    assert!(matches!(g.write("other", "desk").status, Status::Completed(_)));
    let other = g.last_order().unwrap();
    g.step(DENSITY, json::object([("preset", text("compact"))]), "shared", "layout");
    assert_eq!(g.layer.desk_hint(Direction::Undo).map(|h| h.target), Some(other));
    assert!(committed(&g.desk_step(Direction::Undo)));
    assert_eq!(g.layer.desk_hint(Direction::Undo), None, "the shared write left the desk's history");
    assert_eq!(g.payload("shared"), Some(text("layout")));
    assert_eq!(g.payload("other"), None);

    let h = reopen(&g.layer);
    for direction in [Direction::Undo, Direction::Redo] {
        assert_eq!(h.layout_hint(direction), g.layer.layout_hint(direction), "{direction:?}");
        assert_eq!(h.desk_hint(direction), g.layer.desk_hint(direction), "{direction:?}");
    }
}

/// The cut reaches the redo stacks too: a write of the desk to a record whose layout step was undone leaves the layout
/// redo without that step, so a layout redo never writes over the newer write, and a layout step that writes a record
/// whose write by the desk was undone leaves the desk's redo without that write. A write of another record keeps the
/// other history's redo. A reopen rebuilds the same stacks.
#[test]
fn a_step_of_one_history_cuts_the_others_redo_of_its_records() {
    let mut f = fixture();
    f.theme("design/theme", "dawn");
    assert!(committed(&f.layout(Direction::Undo).unwrap()));
    let undone = f.layer.layout_hint(Direction::Redo).map(|h| h.target).expect("the undone step");
    assert!(matches!(f.write("other", "desk").status, Status::Completed(_)));
    assert_eq!(f.layer.layout_hint(Direction::Redo).map(|h| h.target), Some(undone), "another record cuts nothing");
    assert!(matches!(f.write("design/theme", "desk").status, Status::Completed(_)));
    assert_eq!(f.layer.layout_hint(Direction::Redo), None, "the undone step left the layout redo");
    assert_eq!(f.layout(Direction::Redo).unwrap_err().code, code::UNDO_SUPERSEDED);
    assert_eq!(f.payload("design/theme"), Some(text("desk")));
    let g = reopen(&f.layer);
    for direction in [Direction::Undo, Direction::Redo] {
        assert_eq!(g.layout_hint(direction), f.layer.layout_hint(direction), "{direction:?}");
        assert_eq!(g.desk_hint(direction), f.layer.desk_hint(direction), "{direction:?}");
    }

    let mut g = fixture();
    assert!(matches!(g.write("shared", "desk").status, Status::Completed(_)));
    assert!(committed(&g.desk_step(Direction::Undo)));
    let undone = g.layer.desk_hint(Direction::Redo).map(|h| h.target).expect("the undone write");
    g.theme("design/theme", "dawn");
    assert_eq!(g.layer.desk_hint(Direction::Redo).map(|h| h.target), Some(undone), "another record cuts nothing");
    g.step(DENSITY, json::object([("preset", text("compact"))]), "shared", "layout");
    assert_eq!(g.layer.desk_hint(Direction::Redo), None, "the undone write left the desk's redo");
    assert_eq!(g.layer.availability("desk.redo").unwrap_err().code, code::UNDO_SUPERSEDED);
    assert_eq!(g.payload("shared"), Some(text("layout")));
    let h = reopen(&g.layer);
    for direction in [Direction::Undo, Direction::Redo] {
        assert_eq!(h.layout_hint(direction), g.layer.layout_hint(direction), "{direction:?}");
        assert_eq!(h.desk_hint(direction), g.layer.desk_hint(direction), "{direction:?}");
    }
}

/// A journal of a commit, a layout step, and the undo and redo of both in turn: commit, `theme.select`,
/// `layout.undo`, `session.undo`, `layout.redo`, `session.redo`.
fn both_histories_stepped() -> Fixture {
    let mut f = fixture();
    assert!(committed(&f.commit(&word(&[1]))));
    f.theme("design/theme", "dawn");
    for (direction, keys) in [(Direction::Undo, "Ctrl+KeyZ"), (Direction::Redo, "Ctrl+KeyY")] {
        assert!(committed(&f.layout(direction).unwrap()), "{direction:?}");
        assert!(committed(&f.press(keys).unwrap()), "{keys}");
    }
    let rows: Vec<&str> = f.layer.store().log.iter().map(|t| t.row.as_str()).collect();
    let expected = ["operation.execute", THEME, LAYOUT_UNDO_ROW, "session.undo", LAYOUT_REDO_ROW, "session.redo"];
    assert_eq!(rows, expected);
    assert_eq!(reopen(&f.layer).recovery(), None, "the journal as written replays");
    f
}

fn reopen_forged(forged: MemoryStore) -> Option<&'static str> {
    let reopened = CommandLayer::open(kernel(), Table::h08().with_drafts(), Secret::fixed(SECRET), forged).unwrap();
    reopened.recovery().map(|error| error.code)
}

/// An undo or redo journals with the row of its own direction and history: a stored undo action whose row is
/// `layout.redo`, `session.redo` or no undo row at all, or a redo action whose row is `layout.undo` or `session.undo`,
/// stops the replay in read-only recovery, as an action that inverts or repeats nothing does.
#[test]
fn an_undo_or_redo_on_another_directions_row_stops_the_replay() {
    let f = both_histories_stepped();
    let forgeries = [
        (2, TransactionKind::Undo, LAYOUT_REDO_ROW),
        (3, TransactionKind::Undo, "session.redo"),
        (3, TransactionKind::Undo, "operation.execute"),
        (4, TransactionKind::Redo, LAYOUT_UNDO_ROW),
        (5, TransactionKind::Redo, "session.undo"),
    ];
    for (index, kind, row) in forgeries {
        let mut forged = f.layer.store().clone();
        assert_eq!(forged.log[index].kind, kind);
        forged.log[index].row = row.into();
        assert_eq!(reopen_forged(forged), Some(code::READ_ONLY_RECOVERY), "{row} on {kind:?}");
    }
}

/// A journal that gives a history step to a run does not reopen intact (B7; finding F5 of the row 1 attack): no run
/// reaches the four undo and redo rows, which are commit rows, or a stored workspace row's job, a layout step's
/// included, so a stored undo, redo or layout step whose caller is a run stops the replay with
/// `KN5:consistency.unadmitted_journal_action`.
#[test]
fn a_journal_that_gives_a_history_step_to_a_run_does_not_reopen_intact() {
    let f = both_histories_stepped();
    for index in 1..6 {
        let mut forged = f.layer.store().clone();
        forged.log[index].caller = Caller::Runtime { run: "probe/2".into() };
        let row = f.layer.store().log[index].row.clone();
        assert_eq!(reopen_forged(forged), Some(code::UNADMITTED_JOURNAL_ACTION), "{row}");
    }
}

/// The two keymap rows that ask the solver's confirmation have no generic way in: no entry serves them, and an
/// invocation without a server is refused and writes nothing.
#[test]
fn confirmed_keymap_rows_cannot_be_generically_served() {
    let mut f = fixture();
    let before = f.layer.revision().clone();
    for row in ["keymap.edit", "keymap.save"] {
        let overlay = Overlay { module: "tools/design".into(), entry: "keys".into() };
        assert_eq!(f.layer.serve_row(row, overlay).unwrap_err().code, code::OVERLAY_ROW_KIND, "{row}");
        let args = match row {
            "keymap.edit" => json::object([("candidate", json::object([])), ("keymap", json::object([]))]),
            _ => json::object([("candidate", json::object([]))]),
        };
        let receipt = f.shell.invoke(&mut f.layer, row, args).unwrap();
        assert!(matches!(receipt.status, Status::Refused(_)), "{row}: {:?}", receipt.status);
    }
    assert_eq!(f.layer.revision(), &before);
    assert!(f.layer.store().log.is_empty());
    assert_eq!(f.layer.layout_hint(Direction::Undo), None);
}

/// `workspace.set` is a step of the desk's history whatever record it names, so it is no way into the layout history.
#[test]
fn workspace_set_does_not_enter_layout_history() {
    let mut f = fixture();
    let written = f.write("design/density", "compact");
    assert!(matches!(written.status, Status::Completed(_)), "{:?}", written.status);
    assert_eq!(f.layer.layout_hint(Direction::Undo), None);
    assert_eq!(f.layer.desk_hint(Direction::Undo).map(|h| h.target), f.last_order());
    assert_eq!(f.layout(Direction::Undo).unwrap_err().code, code::UNDO_SUPERSEDED);
    assert_eq!(f.payload("design/density"), Some(text("compact")));
}

// ----- the customisations (K2, package C2) -----

/// A digest that stands for the content of an overlay.
fn content(name: &str) -> String {
    c600_digest::sha256_hex(name.as_bytes())
}

fn density(preset: &str) -> Operation {
    Operation::Density { preset: preset.into() }
}

fn stacked() -> Operation {
    Operation::Pair { stacked: true, share_permille: 600 }
}

fn bind() -> Operation {
    Operation::Bind { context: "global".into(), chord: "F8".into(), target: "filter.open".into() }
}

fn theme(preset: &str) -> Value {
    json::object([("density", text(preset))])
}

/// The change from the overlay `base` to the overlay `next`, whose theme part goes from `before` to `after`.
fn change(base: &str, next: &str, before: Value, after: Value) -> Change {
    let part = |value: Value| [("theme".to_owned(), value)].into_iter().collect();
    Change {
        base: content(base),
        next: content(next),
        before: part(before),
        after: part(after),
        left_out: Vec::new(),
        origin: Origin::Run(Run {
            module: "customise".into(),
            entry: "studio".into(),
            closure: content("program"),
            source: content("text"),
            policy: None,
        }),
    }
}

/// A session with no served row, over the overlay `overlay`.
fn customised(overlay: &str) -> Fixture {
    let k = kernel();
    let (start, protected) = (k.solved(), k.protected_set(&[]).unwrap());
    let table = Table::h08().with_drafts();
    let mut layer = CommandLayer::new(k, table, Secret::fixed(SECRET), MemoryStore::default(), "s1", start, protected);
    layer.set_provenance(Box::new(Reader));
    layer.set_overlay(Some(content(overlay)), false);
    Fixture { layer, shell: Shell::new(Secret::fixed(SECRET), "shell"), frames: HeadlessFrames::new() }
}

impl Fixture {
    /// The solver's press on Apply: the host approves the staged change and invokes its row.
    fn apply(&mut self, staged: &Staged) -> Receipt {
        self.layer.approve_customisation(&staged.reference).unwrap();
        self.shell.invoke(&mut self.layer, staged.row, staged.args.clone()).unwrap()
    }

    /// The host puts the last step in force: the overlay is `name` then.
    fn publish(&mut self, name: &str) {
        self.layer.take_overlay_step().expect("a step waits");
        self.layer.set_overlay(Some(content(name)), false);
    }

    /// What a refused command must leave alone.
    fn durable(&self) -> (usize, c600_command::Revision, Option<c600_command::ActionHint>, Option<Value>) {
        let hint = self.layer.layout_hint(Direction::Undo);
        (self.layer.store().log.len(), self.layer.revision().clone(), hint, self.payload(OVERLAY_RECORD))
    }
}

fn completed(receipt: &Receipt) -> bool {
    matches!(receipt.status, Status::Completed(Completion { kind: CompletionKind::Workspace, .. }))
}

const HAND: &str = "overlay/hand1";
const SET: &str = "work.layout.set";

fn hand(f: &mut Fixture, data: &str) -> Receipt {
    let args = json::object([("layout", json::object([("hand1", text(data))]))]);
    f.shell.invoke(&mut f.layer, SET, args).unwrap()
}

/// The session of `layer`'s journal as the build before the desk's history wrote it: no action says where it stands, and a
/// choice of a layout has the name of the settings' changes.
fn as_before(layer: &CommandLayer) -> CommandLayer {
    let mut store = layer.store().clone();
    for t in &mut store.log {
        t.history = None;
        t.records.iter_mut().filter(|w| w.name == LAYOUT_RECORD).for_each(|w| w.name = OVERLAY_RECORD.into());
    }
    let mut layer = CommandLayer::open(kernel(), Table::h08().with_drafts(), Secret::fixed(SECRET), store).unwrap();
    assert_eq!(layer.recovery(), None);
    layer.set_provenance(Box::new(Reader));
    layer
}

#[test]
fn hand_preserves_turn_redo_and_never_enters_moves() {
    let mut f = fixture();
    assert!(committed(&f.commit(&word(&[1]))));
    assert!(committed(&f.press("Ctrl+KeyZ").unwrap()));
    let moves = f.layer.position().moves;
    let done = hand(&mut f, "YWJj");
    assert!(completed(&done), "{:?}", done.status);
    assert_eq!(moves, f.layer.position().moves);
    assert!(committed(&f.press("Ctrl+KeyY").unwrap()));
    assert_eq!(f.layer.layout_hint(Direction::Undo).unwrap().target, 3);
}

#[test]
fn hand_reopens_at_both_redo_targets() {
    let mut f = fixture();
    assert!(committed(&f.commit(&word(&[1]))));
    hand(&mut f, "YWJj");
    assert!(committed(&f.press("Ctrl+KeyZ").unwrap()));
    assert!(committed(&f.layout(Direction::Undo).unwrap()), "missing hand undo");
    f.layer = reopen(&f.layer);
    assert_eq!(f.layer.undo_hint(Direction::Redo).unwrap().target, 1);
    assert_eq!(f.layer.layout_hint(Direction::Redo).unwrap().target, 2);
    assert!(committed(&f.layout(Direction::Redo).unwrap()));
    assert_eq!(f.payload(HAND), Some(text("YWJj")));
    assert!(committed(&f.press("Ctrl+KeyY").unwrap()));
}

#[test]
fn hand_in_safe_mode_is_reversible_and_stays_apart_from_previews() {
    let mut f = customised("a");
    let staged = f
        .layer
        .stage_customisation(&[density("comfortable")], change("a", "b", theme("compact"), theme("comfortable")))
        .unwrap();
    assert!(completed(&f.apply(&staged)));
    f.publish("b");
    f.layer.set_overlay(None, false);
    hand(&mut f, "YWJj");
    hand(&mut f, "ZGVm");
    assert_eq!(f.payload(HAND), Some(text("ZGVm")));
    for expected in [Some(text("YWJj")), None] {
        assert!(committed(&f.layout(Direction::Undo).unwrap()));
        assert_eq!(f.payload(HAND), expected);
        assert!(f.layer.take_overlay_step().is_none());
    }
    assert_eq!(code_of(&f.layout(Direction::Undo).unwrap()), code::ROW_NOT_BUILT);
    f.layer.set_overlay(Some(content("b")), false);
    assert!(committed(&f.layout(Direction::Undo).unwrap()));
}

#[test]
fn hand_yields_to_a_turn_in_flight() {
    let mut f = fixture();
    f.layer.hold_commit_lane(true);
    assert_eq!(code_of(&hand(&mut f, "YWJj")), code::COMMIT_IN_FLIGHT);
    assert_eq!(f.last_order(), None);
    f.layer.hold_commit_lane(false);
    assert!(committed(&f.commit(&word(&[1]))));
    assert!(completed(&hand(&mut f, "YWJj")));
    assert_eq!(f.layer.undo_hint(Direction::Undo).unwrap().target, 1);
    assert_eq!(f.layer.layout_hint(Direction::Undo).unwrap().target, 2);
}

#[test]
fn hand_bounds_and_validates_the_record() {
    let mut f = fixture();
    assert!(completed(&hand(&mut f, &"A".repeat(8192))), "maximum rejected");
    let before = f.durable();
    for bad in ["", "!", &"A".repeat(8196)] {
        assert_eq!(code_of(&hand(&mut f, bad)), code::ARGUMENT_FORM);
        assert_eq!(f.durable(), before);
    }
    for bad in ["", "QQ=="] {
        let mut store = f.layer.store().clone();
        store.log[0].records[0].value.as_mut().unwrap().payload = text(bad);
        assert!(reopen_forged(store).is_some());
    }
    assert!(!completed(&f.write(HAND, "other")));
}

#[test]
fn hand_keeps_old_entries_byte_for_byte() {
    let mut f = fixture();
    f.theme("design/theme", "dawn");
    let old = f.layer.store().log[0].to_json().canonical();
    f.layer = reopen(&f.layer);
    hand(&mut f, "YWJj");
    f.layer = reopen(&f.layer);
    assert_eq!(f.layer.store().log.len(), 2);
    assert_eq!(f.layer.store().log[0].to_json().canonical(), old);
    assert_eq!(f.payload("design/theme"), Some(text("dawn")));
    assert!(committed(&f.layout(Direction::Undo).unwrap()));
    assert_eq!(f.layer.layout_hint(Direction::Undo).unwrap().target, 1);
}

/// Never: an arrangement by hand is a step that an undo reaches, or it takes a step from either history: not the way back
/// of a run or a theme, and not what a redo would bring again (owner, 31 December 2026, Q2.3).
#[test]
fn an_arrangement_by_hand_is_kept_and_is_no_step() {
    let mut f = fixture();
    assert!(committed(&f.commit(&word(&[1]))));
    assert!(committed(&f.press("Ctrl+KeyZ").unwrap()));
    f.theme("design/theme", "dawn");
    hand(&mut f, "YWJj");
    f.theme("design/theme", "dusk");
    assert!(committed(&f.layout(Direction::Undo).unwrap()));
    let stands = |f: &Fixture| {
        let layout = [Direction::Undo, Direction::Redo].map(|way| f.layer.layout_hint(way).map(|hint| hint.target));
        (f.layer.position().moves, f.layer.undo_hint(Direction::Redo).map(|hint| hint.target), layout)
    };
    let before = stands(&f);
    assert_eq!((before.1, before.2), (Some(1), [Some(4), Some(5)]));
    let now = |f: &Fixture| f.layer.hand_layouts().get("now").cloned();
    assert_eq!(now(&f), Some(Value::Null), "a run's step is no arrangement by hand");
    for data in ["AAAAZGVm", "AAAAZ2hp"] {
        assert!(completed(&hand(&mut f, data)));
        assert_eq!((stands(&f), now(&f)), (before.clone(), Some(text(data))));
        f.layer = reopen(&f.layer);
        assert_eq!((stands(&f), now(&f)), (before.clone(), Some(text(data))));
    }
    assert!(committed(&f.layout(Direction::Redo).unwrap()));
    assert_eq!(f.payload("design/theme"), Some(text("dusk")));
    for _ in 0..3 {
        assert!(committed(&f.layout(Direction::Undo).unwrap()));
    }
    assert_eq!((f.payload("design/theme"), f.payload(HAND)), (None, None));
    assert_eq!(f.layer.layout_hint(Direction::Undo), None);
    assert!(committed(&f.press("Ctrl+KeyY").unwrap()));
    assert!(reopen(&f.layer).recovery().is_none());
}

/// ADR-D01.14: an action says itself that it stands in no history, and a run of the window stands where every arrangement
/// stood before. Never: a journal of the build that kept an arrangement by hand without that word opens with a step more.
#[test]
fn an_arrangement_by_hand_says_that_it_is_no_step() {
    let mut f = fixture();
    let said = |f: &Fixture| f.layer.store().log.iter().map(|t| t.history).collect::<Vec<_>>();
    for data in ["YWJj", "AAAAZGVm", "Z2hp", "AAAAamts"] {
        assert!(completed(&hand(&mut f, data)));
    }
    assert_eq!(said(&f), [None, Some(Stands::Nowhere), None, Some(Stands::Nowhere)]);
    let steps = |layer: &CommandLayer| {
        let steps = Value::Array(vec![text("YWJj"), text("Z2hp")]);
        assert_eq!(
            layer.hand_layouts(),
            json::object([("at", Value::Int(2)), ("now", text("AAAAamts")), ("steps", steps)])
        );
        assert_eq!(layer.layout_hint(Direction::Undo).map(|hint| hint.target), Some(3));
    };
    steps(&f.layer);
    steps(&reopen(&f.layer));
    let older = as_before(&f.layer);
    assert_eq!(older.store().log[1].history, None);
    steps(&older);
}

/// A change of the layout, the density and a key is one step of the layout history: one transaction with one record,
/// the puzzle's hashes equal, and the move history as it was. One undo takes the whole change back and one redo makes
/// it again.
#[test]
fn compound_overlay_is_one_layout_step() {
    let mut f = customised("a");
    assert!(committed(&f.commit(&word(&[1]))));
    let (moves, state) = (f.layer.undo_hint(Direction::Undo).unwrap().target, f.layer.revision().digest.clone());
    let mut whole = change("a", "b", theme("compact"), theme("comfortable"));
    whole.before.extend([("keymap".to_owned(), Value::Array(vec![])), ("layouts".to_owned(), Value::Array(vec![]))]);
    let one = |name: &str| Value::Array(vec![json::object([("id", text(name))])]);
    whole.after.extend([("keymap".to_owned(), one("key")), ("layouts".to_owned(), one("layout"))]);

    let staged = f.layer.stage_customisation(&[stacked(), density("comfortable"), bind()], whole.clone()).unwrap();
    assert_eq!(staged.row, "work.layout.set");
    assert_eq!(staged.args, json::object([("layout", staged.reference.to_json())]));
    assert_eq!(f.layer.store().log.len(), 1, "a staged change writes nothing");
    let done = f.apply(&staged);
    assert!(completed(&done), "{:?}", done.status);

    let step = f.layer.store().log.last().unwrap().clone();
    assert_eq!(
        (f.layer.store().log.len(), step.kind, step.row.as_str()),
        (2, TransactionKind::Workspace, "work.layout.set")
    );
    assert_eq!((step.records.len(), step.confirm, &step.pre), (1, true, &step.post));
    assert_eq!(f.payload(OVERLAY_RECORD), Some(whole.to_payload()));
    assert_eq!(f.layer.layout_hint(Direction::Undo).map(|hint| hint.target), Some(step.order));
    assert_eq!(f.layer.undo_hint(Direction::Undo).map(|hint| hint.target), Some(moves));
    assert_eq!(f.layer.revision().digest, state);
    let live = f.layer.take_overlay_step().expect("the host publishes the step");
    assert_eq!((live.from(), live.to(), live.parts()), (content("a").as_str(), content("b").as_str(), &whole.after));
    assert_eq!(f.layer.take_overlay_step(), None, "a step is published once");

    f.layer.set_overlay(Some(content("b")), false);
    assert!(committed(&f.layout(Direction::Undo).unwrap()));
    let back = f.layer.take_overlay_step().expect("the undo is a step too");
    assert_eq!((back.from(), back.to(), back.parts()), (content("b").as_str(), content("a").as_str(), &whole.before));
    assert_eq!((f.payload(OVERLAY_RECORD), f.layer.layout_hint(Direction::Undo)), (None, None));
    f.layer.set_overlay(Some(content("a")), false);
    assert!(committed(&f.layout(Direction::Redo).unwrap()));
    assert_eq!(f.layer.take_overlay_step().map(|step| step.to().to_owned()), Some(content("b")));
    assert_eq!(f.payload(OVERLAY_RECORD), Some(whole.to_payload()));
    assert_eq!(f.layer.store().log.len(), 4);
}

/// Every command that changes the customisations and is refused writes nothing and leaves both histories alone: a
/// malformed last operation, a change that is not sound, one for another overlay, one with nothing staged, and one
/// whose write the store rolls back, which keeps the change staged.
#[test]
fn invalid_last_operation_changes_nothing() {
    let good = r#"{"op": "density", "preset": "compact", "version": 1}"#;
    for bad in [
        r#"{"op": "density", "preset": "tiny", "version": 1}"#,
        r#"{"op": "density", "preset": "compact", "version": 2}"#,
        r#"{"op": "density", "preset": "compact", "version": 1, "extra": 1}"#,
        r#"{"op": "pair", "direction": "side", "share_permille": 900, "version": 1}"#,
        r#"{"op": "run", "version": 1}"#,
    ] {
        let list = json::parse(format!("[{good}, {bad}]").as_bytes()).unwrap();
        assert_eq!(Operation::list(&list), Err("change 2 is not one of the known changes".to_owned()), "{bad}");
    }
    assert!(Operation::list(&Value::Array(vec![])).is_err());
    let one = json::parse(good.as_bytes()).unwrap();
    assert!(Operation::list(&Value::Array(vec![one.clone(); 64])).is_ok());
    assert!(Operation::list(&Value::Array(vec![one; 65])).is_err());

    let mut f = customised("a");
    let before = f.durable();
    let same = change("a", "b", theme("compact"), theme("compact"));
    assert_eq!(f.layer.stage_customisation(&[density("compact")], same).unwrap_err().code, code::ARGUMENT_FORM);
    let other = change("c", "b", theme("compact"), theme("default"));
    assert_eq!(f.layer.stage_customisation(&[density("default")], other).unwrap_err().code, code::REVISION_CHANGED);
    for (row, args) in
        [(DENSITY, json::object([("preset", text("compact"))])), (THEME, json::object([("family", text("dawn"))]))]
    {
        assert_eq!(f.layer.availability(row).unwrap_err().code, code::ROW_NOT_BUILT);
        assert_eq!(code_of(&f.shell.invoke(&mut f.layer, row, args).unwrap()), code::ROW_NOT_BUILT);
    }
    assert_eq!(f.durable(), before);

    let staged =
        f.layer.stage_customisation(&[density("default")], change("a", "b", theme("compact"), theme("default")));
    let staged = staged.unwrap();
    f.layer.store_mut().inject.push_back(Fate::RolledBack(Error::new("test:disk", "full")));
    assert!(matches!(f.apply(&staged).status, Status::Failed(_)));
    assert_eq!((f.durable(), f.layer.take_overlay_step()), (before, None));
    assert!(completed(&f.apply(&staged)), "the change stayed staged for another press");
}

/// Consent is the solver's own press in the host. The `confirm` argument is none, a run may not invoke the rows at all,
/// and a playback waits at them, where even the solver's step action holds no approval.
#[test]
fn runtime_and_playback_cannot_supply_consent() {
    let mut f = customised("a");
    let staged = f.layer.stage_customisation(&[bind()], change("a", "b", theme("compact"), theme("default"))).unwrap();
    assert_eq!((staged.row, staged.args.get("confirm")), ("keymap.edit", Some(&Value::Bool(true))));
    let before = f.durable();
    let direct = f.shell.invoke(&mut f.layer, staged.row, staged.args.clone()).unwrap();
    assert_eq!(code_of(&direct), code::CONFIRMATION_REQUIRED, "an argument is no consent");

    register_probe(&mut f.layer);
    let (job, run) = f.probe();
    f.layer.approve_customisation(&staged.reference).unwrap();
    for (i, row) in CUSTOMISATION_ROWS.iter().enumerate() {
        let invocation = Invocation {
            command: format!("run/{i}"),
            row: (*row).into(),
            args: staged.args.clone(),
            token: None,
            epoch: f.layer.revision().epoch,
            budget: None,
        };
        assert_eq!(code_of(&f.layer.invoke(&run, invocation)), code::NOT_GRANTED, "{row}");
        let stored = f.layer.table().row(row).unwrap();
        assert!(!eligibility(stored).unattended(), "{row}: a playback waits");
    }
    assert_eq!(f.durable(), before);
    f.layer.drop_customisation();
    f.layer.finish_program_job_with(job, Ok(JobOutput::of(Value::Null))).unwrap();

    // A recording of the row, with the very arguments that are staged now, waits for the solver, whose step action is
    // not the approval of a prepared change.
    let staged = f.layer.stage_customisation(&[bind()], change("a", "b", theme("compact"), theme("default"))).unwrap();
    let mut arguments = staged.args.as_object().unwrap().clone();
    arguments.remove("confirm");
    let recorder = MemoryRecorder::new();
    let step = RecordedStep {
        row: staged.row.into(),
        arguments: Value::Object(arguments),
        word: None,
        depends: Vec::new(),
        module: None,
        action: None,
        command: "shell/1".into(),
        request: "r".into(),
        outcome: Some(json::parse(br#"{"command": "shell/1", "job": null, "request": "r", "status": {"kind": "workspace", "name": "completed"}}"#).unwrap()),
    };
    let recording = Recording {
        name: "r".into(),
        session: "s1".into(),
        identity: c600_command::identity_json(&kernel().identity()),
        started: Value::Null,
        steps: vec![step],
    };
    recorder.put(Recorded {
        recordings: [("r".to_owned(), recording)].into_iter().collect(),
        playbacks: Default::default(),
    });
    f.layer.set_recorder(Box::new(recorder)).unwrap();
    let played = f.shell.invoke(&mut f.layer, "recording.play", json::object([("recording", text("r"))])).unwrap();
    assert!(matches!(played.status, Status::Running(_)), "{:?}", played.status);
    f.layer.run_jobs();
    assert_eq!(f.layer.playback("r").map(|state| state.status.clone()), Some(PlayStatus::Waiting(0)));
    let stepped = f.shell.step(&mut f.layer, "r", true).unwrap();
    assert_eq!(code_of(&stepped), code::CONFIRMATION_REQUIRED);
    assert_eq!(f.durable(), before);
}

/// An approval names one staged change and one press. It is spent by any of the ten rows, and it does not hold for a
/// change that was replaced or dropped, for other arguments, in another epoch, or once the overlay in force changed.
#[test]
fn stale_or_reused_approval_is_refused() {
    let mut f = customised("a");
    let ab = || change("a", "b", theme("compact"), theme("default"));
    let first = f.layer.stage_customisation(&[density("default")], ab()).unwrap();
    let before = f.durable();
    let second = f.layer.stage_customisation(&[density("default")], ab()).unwrap();
    assert_ne!(first.reference, second.reference);
    assert_eq!(f.layer.approve_customisation(&first.reference).unwrap_err().code, code::REVISION_CHANGED);

    // Other arguments, or another of the rows, spend the approval.
    for (row, args) in [(DENSITY, json::object([("preset", text("compact"))])), (THEME, json::object([]))] {
        f.layer.approve_customisation(&second.reference).unwrap();
        assert_eq!(code_of(&f.shell.invoke(&mut f.layer, row, args).unwrap()), code::REVISION_CHANGED, "{row}");
        let again = f.shell.invoke(&mut f.layer, second.row, second.args.clone()).unwrap();
        assert_eq!(code_of(&again), code::CONFIRMATION_REQUIRED, "{row} spent it");
    }

    // So do an argument of another form, a missing one and one too many, which are refused before the change is looked at.
    let mut extra = second.args.as_object().unwrap().clone();
    extra.insert("more".into(), Value::Int(1));
    for args in [json::object([("preset", Value::Int(5))]), json::object([]), Value::Object(extra)] {
        f.layer.approve_customisation(&second.reference).unwrap();
        assert_eq!(code_of(&f.shell.invoke(&mut f.layer, DENSITY, args.clone()).unwrap()), code::ARGUMENT_FORM);
        let again = f.shell.invoke(&mut f.layer, second.row, second.args.clone()).unwrap();
        assert_eq!(code_of(&again), code::CONFIRMATION_REQUIRED, "{} spent it", args.canonical());
        assert_eq!(f.durable(), before);
    }

    // The overlay in force changed, or is not in use.
    for (overlay, refused) in [(Some(content("c")), code::REVISION_CHANGED), (None, code::ROW_NOT_BUILT)] {
        f.layer.set_overlay(overlay, false);
        assert_eq!(code_of(&f.apply(&second)), refused);
    }
    f.layer.set_overlay(Some(content("a")), false);
    assert_eq!(f.durable(), before);

    // A new epoch and a dropped change.
    f.layer.restart(Secret::fixed(SECRET));
    f.shell.restart(Secret::fixed(SECRET));
    assert_eq!(f.layer.approve_customisation(&second.reference).unwrap_err().code, code::REVISION_CHANGED);
    let third = f.layer.stage_customisation(&[density("default")], ab()).unwrap();
    f.layer.drop_customisation();
    assert_eq!(f.layer.approve_customisation(&third.reference).unwrap_err().code, code::REVISION_CHANGED);

    // One approval, one step.
    let fourth = f.layer.stage_customisation(&[density("default")], ab()).unwrap();
    assert!(completed(&f.apply(&fourth)));
    let log = f.layer.store().log.len();
    assert_eq!(code_of(&f.shell.invoke(&mut f.layer, fourth.row, fourth.args.clone()).unwrap()), code::ROW_NOT_BUILT);
    assert_eq!(f.layer.approve_customisation(&fourth.reference).unwrap_err().code, code::REVISION_CHANGED);
    assert_eq!(f.layer.store().log.len(), log);
}

/// Steps of both histories in turn, then a reopen: both histories and the record are rebuilt, nothing waits for the host
/// to publish, and the last change is there to compare with the file. A step over an overlay that is not one of the
/// change's own is refused before anything is written.
#[test]
fn interleaved_move_layout_undo_reopen() {
    let mut f = customised("a");
    assert!(committed(&f.commit(&word(&[1]))));
    for (base, next, preset) in [("a", "b", "compact"), ("b", "c", "comfortable")] {
        let from = if base == "a" { "default" } else { "compact" };
        let staged = f.layer.stage_customisation(&[density(preset)], change(base, next, theme(from), theme(preset)));
        assert!(completed(&f.apply(&staged.unwrap())));
        f.publish(next);
        assert!(committed(&f.commit(&word(&[2]))));
    }
    assert!(committed(&f.layout(Direction::Undo).unwrap()));
    f.publish("b");
    assert!(committed(&f.press("Ctrl+KeyZ").unwrap()));
    let log = f.layer.store().log.len();

    let store = f.layer.store().clone();
    let mut g = CommandLayer::open(kernel(), Table::h08().with_drafts(), Secret::fixed(SECRET), store).unwrap();
    assert_eq!(g.recovery(), None);
    for direction in [Direction::Undo, Direction::Redo] {
        assert_eq!(g.layout_hint(direction), f.layer.layout_hint(direction), "{direction:?}");
        assert_eq!(g.undo_hint(direction), f.layer.undo_hint(direction), "{direction:?}");
    }
    assert_eq!(g.record(OVERLAY_RECORD), f.layer.record(OVERLAY_RECORD));
    assert_eq!(g.take_overlay_step(), None, "a replayed step publishes nothing");
    let last = g.settings_step().expect("the last step").clone();
    assert_eq!((last.back, last.from(), last.to()), (true, content("c").as_str(), content("b").as_str()));

    // The redo leads from b to c; the undo of the first change leads from b to a.
    let mut shell = Shell::new(Secret::fixed(SECRET), "again");
    for (overlay, refused) in [(None, code::ROW_NOT_BUILT), (Some(content("d")), code::REVISION_CHANGED)] {
        g.set_overlay(overlay, false);
        for (row, direction) in [(LAYOUT_UNDO_ROW, Direction::Undo), (LAYOUT_REDO_ROW, Direction::Redo)] {
            assert_eq!(g.availability(row).unwrap_err().code, refused);
            let hint = json::object([("hint", g.layout_hint(direction).unwrap().to_json())]);
            assert_eq!(code_of(&shell.invoke(&mut g, row, hint).unwrap()), refused, "{row}");
        }
    }
    assert_eq!(g.store().log.len(), log, "nothing was written");
    g.set_overlay(Some(content("b")), false);
    assert!(committed(&layout_step(&mut g, &mut shell, Direction::Undo).unwrap()));
    assert_eq!(g.take_overlay_step().map(|step| step.to().to_owned()), Some(content("a")));
    assert_eq!(g.record(OVERLAY_RECORD), None);
}

/// A choice of a layout alone, and a change of the arrangement alone in the settings, stand in no history (ADR-D01.14).
/// Both leave the settings' last step its undo. The host carries both out as any other step, and a reopen gives them back.
#[test]
fn an_arrangement_that_the_settings_give_is_no_step() {
    let mut f = customised("a");
    let made = |f: &mut Fixture, operation: Operation, change: Change| {
        let next = change.next.clone();
        let staged = f.layer.stage_customisation(&[operation], change).unwrap();
        assert!(completed(&f.apply(&staged)));
        let step = f.layer.take_overlay_step().expect("the host publishes it");
        assert_eq!((step.to(), step.back), (next.as_str(), false));
        f.layer.set_overlay(Some(next), false);
        let store = f.layer.store().clone();
        let again = CommandLayer::open(kernel(), Table::h08().with_drafts(), Secret::fixed(SECRET), store).unwrap();
        for direction in [Direction::Undo, Direction::Redo] {
            assert_eq!(again.layout_hint(direction), f.layer.layout_hint(direction), "{direction:?}");
        }
        assert_eq!((again.recovery(), again.settings_step()), (None, f.layer.settings_step()));
        f.last_order().unwrap()
    };
    let theme_step = made(&mut f, density("compact"), change("a", "b", theme("default"), theme("compact")));
    hand(&mut f, "AAAAYWJj");
    let kept = f.payload(OVERLAY_RECORD);
    let layout = |id: &str| [("layout".to_owned(), text(id))].into_iter().collect();
    let shown = Change { before: layout("solve"), after: layout("learn"), ..change("b", "b", theme("x"), theme("y")) };
    made(&mut f, Operation::UseLayout { id: "learn".into() }, shown.clone());
    assert_eq!((f.payload(OVERLAY_RECORD), f.payload(LAYOUT_RECORD)), (kept.clone(), Some(shown.to_payload())));
    assert_eq!(f.layer.layout_hint(Direction::Undo).map(|hint| hint.target), Some(theme_step));
    assert!(committed(&f.layout(Direction::Undo).unwrap()));
    f.publish("a");
    assert!(committed(&f.layout(Direction::Redo).unwrap()));
    f.publish("b");
    assert_eq!(f.payload(LAYOUT_RECORD), Some(shown.to_payload()));

    let panes = |id: &str| [("layouts".to_owned(), Value::Array(vec![json::object([("id", text(id))])]))].into();
    let arranged = Change { before: panes("one"), after: panes("two"), ..change("b", "c", theme("x"), theme("y")) };
    let order = made(&mut f, stacked(), arranged);
    let step = f.layer.store().log.last().unwrap();
    assert_eq!((step.order, step.history), (order, Some(Stands::Nowhere)));
    assert_eq!(f.payload(OVERLAY_RECORD), kept, "the change wrote over no step of the settings");
    assert_eq!(f.layer.layout_hint(Direction::Undo).map(|hint| hint.target), Some(theme_step));
    // The next change of the settings is a step again, from the file as it is now.
    let next = made(&mut f, density("default"), change("c", "d", theme("compact"), theme("default")));
    assert_eq!(f.layer.layout_hint(Direction::Undo).map(|hint| hint.target), Some(next));
}

/// The solver's settings as their file has them: their own layouts, and the density.
fn settings(layouts: &[&str], preset: &str) -> Value {
    let layouts = layouts.iter().map(|id| json::object([("id", text(id))])).collect();
    json::object([("format", text("overlay")), ("layouts", Value::Array(layouts)), ("theme", theme(preset))])
}

/// The change from the settings `from` to `to`, of the parts in which they differ.
fn between(from: &Value, to: &Value) -> Change {
    let part = |of: &Value, name: &str| (name.to_owned(), of.get(name).unwrap().clone());
    let differ = |of: &Value| {
        let names = ["layouts", "theme"].into_iter().filter(|name| from.get(name) != to.get(name));
        names.map(|name| part(of, name)).collect()
    };
    let digest = |of: &Value| c600_digest::sha256_hex(of.canonical().as_bytes());
    Change {
        base: digest(from),
        next: digest(to),
        before: differ(from),
        after: differ(to),
        ..change("a", "b", theme("x"), theme("y"))
    }
}

/// Never: a new form of the window that a script gave takes away the undo and the redo of the keys and the look. Each
/// goes on from the settings that it knows, under the arrangement that stands now, also after a reopen. An arrangement
/// that the solve does not know, and other keys or another look, are still a change that it does not go over.
#[test]
fn a_new_arrangement_keeps_the_steps_of_the_settings() {
    let mut f = customised("");
    let mut now = settings(&[], "default");
    f.layer.set_settings(now.clone(), false);
    let mut to = |f: &mut Fixture, next: Value, operation: Operation| {
        let staged = f.layer.stage_customisation(&[operation], between(&now, &next)).unwrap();
        assert!(completed(&f.apply(&staged)));
        f.layer.take_overlay_step().expect("the host publishes it");
        f.layer.set_settings(next.clone(), false);
        now = next;
        f.last_order().unwrap()
    };
    let first = to(&mut f, settings(&[], "compact"), density("compact"));
    let second = to(&mut f, settings(&[], "comfortable"), density("comfortable"));
    to(&mut f, settings(&["stacked"], "comfortable"), stacked());
    let hints = |layer: &CommandLayer| {
        [Direction::Undo, Direction::Redo].map(|direction| layer.layout_hint(direction).map(|hint| hint.target))
    };
    assert_eq!(hints(&f.layer), [Some(second), None]);

    // Not in force: an arrangement from elsewhere, and another look under an arrangement that the solve knows.
    let log = f.layer.store().log.len();
    for other in [settings(&["elsewhere"], "comfortable"), settings(&["stacked"], "default")] {
        f.layer.set_settings(other, false);
        assert_eq!(f.layer.availability(LAYOUT_UNDO_ROW).unwrap_err().code, code::REVISION_CHANGED);
        assert_eq!(code_of(&f.layout(Direction::Undo).unwrap()), code::REVISION_CHANGED);
    }
    assert_eq!(f.layer.store().log.len(), log, "nothing was written");
    f.layer.set_settings(settings(&["stacked"], "comfortable"), false);

    let step = |f: &mut Fixture, direction: Direction, preset: &str, then: [Option<u64>; 2]| {
        assert!(committed(&f.layout(direction).unwrap()), "{direction:?} to {preset}");
        let step = f.layer.take_overlay_step().expect("the host publishes it");
        assert_eq!(step.parts(), &[("theme".to_owned(), theme(preset))].into_iter().collect());
        f.layer.set_settings(settings(&["stacked"], preset), false);
        assert_eq!(hints(&f.layer), then);
        let store = f.layer.store().clone();
        let mut again = CommandLayer::open(kernel(), Table::h08().with_drafts(), Secret::fixed(SECRET), store).unwrap();
        again.set_provenance(Box::new(Reader));
        again.set_settings(settings(&["stacked"], preset), false);
        assert_eq!((again.recovery(), hints(&again)), (None, then));
        *f = Fixture { layer: again, shell: Shell::new(Secret::fixed(SECRET), "again"), frames: HeadlessFrames::new() };
    };
    step(&mut f, Direction::Undo, "compact", [Some(first), Some(second)]);
    step(&mut f, Direction::Undo, "default", [None, Some(first)]);
    step(&mut f, Direction::Redo, "compact", [Some(first), Some(second)]);
    step(&mut f, Direction::Redo, "comfortable", [Some(second), None]);
}

/// The first build in which a change of the arrangement stands in no history wrote it under the name of the settings'
/// changes. Such a solve opens with the histories that it had, and what it did is still told.
#[test]
fn an_arrangement_under_the_settings_name_opens() {
    let mut f = customised("a");
    let staged = f.layer.stage_customisation(&[density("compact")], change("a", "b", theme("a"), theme("compact")));
    assert!(completed(&f.apply(&staged.unwrap())));
    f.publish("b");
    let panes = |id: &str| [("layouts".to_owned(), Value::Array(vec![json::object([("id", text(id))])]))].into();
    let arranged = Change { before: panes("one"), after: panes("two"), ..change("b", "c", theme("x"), theme("y")) };
    let staged = f.layer.stage_customisation(&[stacked()], arranged.clone()).unwrap();
    assert!(completed(&f.apply(&staged)));
    let mut store = f.layer.store().clone();
    store.log.last_mut().unwrap().records[0].name = OVERLAY_RECORD.into();
    let again = CommandLayer::open(kernel(), Table::h08().with_drafts(), Secret::fixed(SECRET), store).unwrap();
    assert_eq!((again.recovery(), again.layout_hint(Direction::Undo)), (None, None));
    assert_eq!(again.settings_step().map(|step| step.change.clone()), Some(arranged));
}

/// A step of the layout history waits until the one before it is with the host, which alone carries out what no file
/// holds: here the layout in use, which leaves the overlay as it is. The refusal writes nothing. The choice of a layout is
/// a step in an older solve alone.
#[test]
fn a_second_layout_step_waits_for_the_first() {
    let mut f = customised("a");
    let first =
        f.layer.stage_customisation(&[density("compact")], change("a", "b", theme("default"), theme("compact")));
    assert!(completed(&f.apply(&first.unwrap())));
    let layout = |id: &str| [("layout".to_owned(), text(id))].into_iter().collect();
    let shown = Change { before: layout("solve"), after: layout("learn"), ..change("b", "b", theme("x"), theme("y")) };
    let use_layout = [Operation::UseLayout { id: "learn".into() }];
    let early = f.layer.stage_customisation(&use_layout, shown.clone()).unwrap_err();
    assert_eq!(early.code, code::COMMIT_IN_FLIGHT, "no change is made before the last one is in force either");
    f.publish("b");
    let second = f.layer.stage_customisation(&use_layout, shown).unwrap();
    assert!(completed(&f.apply(&second)));
    f.publish("b");
    f.layer = as_before(&f.layer);
    f.layer.set_overlay(Some(content("b")), false);

    assert!(committed(&f.layout(Direction::Undo).unwrap()));
    let before = f.durable();
    assert_eq!(f.layer.availability(LAYOUT_UNDO_ROW).unwrap_err().code, code::COMMIT_IN_FLIGHT);
    for direction in [Direction::Undo, Direction::Redo] {
        assert_eq!(code_of(&f.layout(direction).unwrap()), code::COMMIT_IN_FLIGHT, "{direction:?}");
    }
    assert_eq!(f.durable(), before);
    let back = f.layer.take_overlay_step().expect("the first undo is still there");
    assert_eq!(back.parts(), &layout("solve"));

    // A guarded settings step stays reachable in both directions through a layout-only action.
    for direction in [Direction::Redo, Direction::Undo] {
        f.layer.set_overlay(Some(content("b")), true);
        assert!(committed(&f.layout(direction).unwrap()), "{direction:?}");
        assert!(f.layer.take_overlay_step().unwrap().change.layout_only());
    }
    f.layer.set_overlay(Some(content("b")), true);
    assert!(committed(&f.layout(Direction::Undo).unwrap()));
    assert_eq!(f.layer.take_overlay_step().map(|step| step.to().to_owned()), Some(content("a")));
}

/// One answer for every step of the customisations: while they are not in use, a change of the layout alone is refused
/// as a change of the settings is, as a new step, and in an older solve as an undo and a redo, and nothing is written.
#[test]
fn a_layout_alone_is_refused_where_the_settings_are() {
    let layout = |id: &str| [("layout".to_owned(), text(id))].into_iter().collect();
    let shown = Change { before: layout("solve"), after: layout("learn"), ..change("a", "a", theme("x"), theme("y")) };
    let set = change("a", "b", theme("default"), theme("compact"));
    let kinds = [(density("compact"), set, "b"), (Operation::UseLayout { id: "learn".into() }, shown, "a")];
    let [settings, layout] = kinds.map(|(operation, change, next)| {
        let mut f = customised("a");
        let staged = f.layer.stage_customisation(&[operation], change).unwrap();
        let mut told = Vec::new();
        // The step, its undo and its redo, each refused first and then made.
        for (direction, row, to) in [
            (None, staged.row, next),
            (Some(Direction::Undo), LAYOUT_UNDO_ROW, "a"),
            (Some(Direction::Redo), LAYOUT_REDO_ROW, next),
        ] {
            if direction.is_some() && next == "a" {
                assert_eq!(f.layer.layout_hint(Direction::Undo), None, "a choice of a layout is no step");
                if row == LAYOUT_UNDO_ROW {
                    f.layer = as_before(&f.layer);
                }
            }
            let step = |f: &mut Fixture| match direction {
                None => f.apply(&staged),
                Some(direction) => f.layout(direction).unwrap(),
            };
            let here = f.layer.settings_step().map_or_else(|| content("a"), |step| step.to().to_owned());
            f.layer.set_overlay(None, true);
            let before = f.durable();
            let refused = step(&mut f);
            assert_eq!(f.durable(), before, "{row} {next}");
            let Status::Refused(error) = refused.status else { panic!("{row} {next}: {:?}", refused.status) };
            told.push(error);
            f.layer.set_overlay(Some(here), false);
            let made = step(&mut f);
            assert!(completed(&made) || committed(&made), "{row} {next}: {:?}", made.status);
            f.publish(to);
        }
        told
    });
    assert_eq!(layout, settings);
    assert!(layout.iter().all(|error| error.code == code::ROW_NOT_BUILT));
}

/// While a step is not in force its own way back is the one way out, so nothing else takes it from its history: a served
/// row's step, which would drop the whole redo of the layout history, is refused before anything is written, also in the
/// session opened again. Once the step is settled the row's step is made.
#[test]
fn no_other_action_drops_the_way_back_of_a_step_that_is_not_in_force() {
    let served = |layer: &mut CommandLayer| {
        layer.serve_row(THEME, Overlay { module: "tools/design".into(), entry: "theme".into() }).unwrap()
    };
    let other = |f: &mut Fixture| {
        let started = f.shell.invoke(&mut f.layer, THEME, json::object([("family", text("dawn"))])).unwrap();
        let Status::Running(job) = started.status else { panic!("{:?}", started.status) };
        f.layer.take_program_job().unwrap();
        let records = [("design/theme".to_owned(), record("dawn"))].into_iter().collect();
        let output = JobOutput { value: Value::Null, views: Vec::new(), records };
        f.layer.finish_program_job_with(job, Ok(output)).unwrap()
    };
    let mut f = customised("a");
    served(&mut f.layer);
    let staged =
        f.layer.stage_customisation(&[density("compact")], change("a", "b", theme("default"), theme("compact")));
    assert!(completed(&f.apply(&staged.unwrap())));
    f.publish("b");
    assert!(committed(&f.layout(Direction::Undo).unwrap()));

    let way_back = f.layer.layout_hint(Direction::Redo).expect("the way back");
    let before = f.durable();
    let kept = |f: &mut Fixture, reason: &'static str| {
        assert_eq!(code_of(&other(f)), reason);
        assert_eq!((f.durable(), f.layer.layout_hint(Direction::Redo)), (before.clone(), Some(way_back.clone())));
    };
    kept(&mut f, code::COMMIT_IN_FLIGHT);
    f.layer.take_overlay_step().expect("the undo waits");
    f.layer.set_overlay(Some(content("b")), true);
    kept(&mut f, code::REVISION_CHANGED);

    let store = f.layer.store().clone();
    let layer = CommandLayer::open(kernel(), Table::h08().with_drafts(), Secret::fixed(SECRET), store).unwrap();
    let mut g = Fixture { layer, shell: Shell::new(Secret::fixed(SECRET), "again"), frames: HeadlessFrames::new() };
    g.layer.set_provenance(Box::new(Reader));
    served(&mut g.layer);
    g.layer.set_overlay(None, false); // before lay, and in safe mode
    let (log, hint) = (g.layer.store().log.len(), g.layer.layout_hint(Direction::Redo));
    assert!(hint.is_some());
    assert_eq!(code_of(&other(&mut g)), code::REVISION_CHANGED);
    assert_eq!((g.layer.store().log.len(), g.layer.layout_hint(Direction::Redo)), (log, hint));

    g.layer.set_overlay(Some(content("b")), true);
    assert_eq!(code_of(&other(&mut g)), code::REVISION_CHANGED);
    for f in [&mut f, &mut g] {
        assert!(committed(&f.layout(Direction::Redo).unwrap()), "the way back is open");
        f.publish("b");
        assert!(completed(&other(f)));
    }
}
/// A session from before the customisations may hold records under `overlay/` that `workspace.set` or a job wrote, one
/// of them with the very payload of a change. It replays whole, none of them is a step, and neither is the undo of one.
#[test]
fn an_older_record_under_the_reserved_name_is_plain_data() {
    let mut f = fixture();
    let payload = change("a", "b", theme("compact"), theme("default")).to_payload();
    let args =
        json::object([("payload", payload.clone()), ("provenance", text("block")), ("record", text("old/change"))]);
    f.write("old/notes", "mine");
    assert!(completed(&f.shell.invoke(&mut f.layer, RECORD_ROW, args).unwrap()));
    f.theme("old/theme", "dawn");
    assert!(committed(&f.commit(&word(&[1]))));
    let mut older = f.layer.store().clone();
    for write in older.log.iter_mut().flat_map(|t| t.record.iter_mut().chain(&mut t.records)) {
        write.name = write.name.replace("old/", "overlay/");
    }
    older.log.iter_mut().for_each(|t| t.history = None);
    let mut g = CommandLayer::open(kernel(), Table::h08().with_drafts(), Secret::fixed(SECRET), older).unwrap();
    assert_eq!(g.recovery(), None);
    assert_eq!(g.revision().digest, f.layer.revision().digest);
    assert_eq!(g.record("overlay/notes"), Some(&record("mine")));
    assert_eq!(g.record(OVERLAY_RECORD).map(|record| &record.payload), Some(&payload));
    assert_eq!((g.settings_step().cloned(), g.take_overlay_step()), (None, None));

    // The move, then the older `overlay/change`, are undone as any record is, and publish nothing.
    let mut shell = Shell::new(Secret::fixed(SECRET), "again");
    g.set_provenance(Box::new(Reader));
    g.set_overlay(Some(content("b")), false);
    for _ in 0..2 {
        assert!(committed(&shell.press(&mut g, "Ctrl+KeyZ", false).unwrap().unwrap()));
    }
    assert_eq!(g.record(OVERLAY_RECORD), None);
    assert!(committed(&layout_step(&mut g, &mut shell, Direction::Undo).unwrap()));
    assert_eq!((g.record("overlay/theme").cloned(), g.settings_step().cloned()), (None, None));
    assert_eq!(g.take_overlay_step(), None);
    let args = json::object([("payload", text("x")), ("provenance", text("block")), ("record", text("overlay/notes"))]);
    assert_eq!(
        code_of(&shell.invoke(&mut g, RECORD_ROW, args).unwrap()),
        code::ARGUMENT_FORM,
        "a new write is refused"
    );
}

/// Only a confirmed change writes the record: `workspace.set` and a program job may not. A journal that has a change of
/// a customisation row without its confirmation, from a run, in another form or with another result does not reopen
/// intact. What another row wrote is no step, and neither is what an entry wrote that served one of the nine.
#[test]
fn only_a_confirmed_change_writes_the_record() {
    let mut f = fixture();
    assert_eq!(code_of(&f.write(OVERLAY_RECORD, "x")), code::ARGUMENT_FORM);
    let started = f.shell.invoke(&mut f.layer, THEME, json::object([("family", text("dawn"))])).unwrap();
    let Status::Running(job) = started.status else { panic!("{:?}", started.status) };
    f.layer.take_program_job().unwrap();
    let records = [(OVERLAY_RECORD.to_owned(), record("x"))].into_iter().collect();
    let output = JobOutput { value: Value::Null, views: Vec::new(), records };
    let done = f.layer.finish_program_job_with(job, Ok(output)).unwrap();
    assert_eq!(code_of(&done), code::NAMED_OBJECT_INVALID);
    f.layer.set_overlay(Some(content("a")), false);
    let served =
        f.layer.stage_customisation(&[density("default")], change("a", "b", theme("compact"), theme("default")));
    assert_eq!(served.unwrap_err().code, code::OVERLAY_ROW_CONFLICT, "an entry serves the row");
    assert!(f.layer.store().log.is_empty());

    let mut g = customised("a");
    let mut whole = change("a", "b", theme("compact"), theme("default"));
    whole.before.insert("layout".into(), text("solve"));
    whole.after.insert("layout".into(), text("learn"));
    let staged = g.layer.stage_customisation(&[density("default"), stacked()], whole);
    assert!(completed(&g.apply(&staged.unwrap())));
    assert_eq!(reopen_forged(g.layer.store().clone()), None, "the journal as written replays");
    let forge = |edit: &dyn Fn(&mut c600_command::Transaction)| {
        let mut forged = g.layer.store().clone();
        edit(&mut forged.log[0]);
        reopen_forged(forged)
    };
    let unadmitted = Some(code::UNADMITTED_JOURNAL_ACTION);
    assert_eq!(forge(&|t| t.confirm = false), unadmitted);
    assert_eq!(forge(&|t| t.caller = Caller::Runtime { run: "probe/2".into() }), unadmitted);
    assert_eq!(forge(&|t| t.records[0].name = "overlay/other".into()), unadmitted);
    assert_eq!(forge(&|t| t.records[0].value.as_mut().unwrap().payload = text("x")), unadmitted);
    assert_eq!(
        forge(&|t| t.records.push(c600_command::RecordWrite { name: "z".into(), value: Some(record("x")) })),
        unadmitted
    );

    // The result is the digest of the payload, so neither changes alone.
    type Payload = std::collections::BTreeMap<String, Value>;
    let payload = |t: &mut c600_command::Transaction, edit: &dyn Fn(&mut Payload)| {
        let value = t.records[0].value.as_mut().unwrap();
        let mut fields = value.payload.as_object().unwrap().clone();
        edit(&mut fields);
        value.payload = Value::Object(fields);
    };
    let other_layout = json::object([("layout", text("mine")), ("theme", theme("compact"))]);
    assert_eq!(forge(&|t| t.result = Some(content("other"))), unadmitted, "the result");
    let run = change("a", "b", theme("x"), theme("y")).origin.run().unwrap().clone();
    let other_run = Run { source: content("other"), ..run };
    let source = |f: &mut Payload| drop(f.insert("run".into(), other_run.to_json()));
    assert_eq!(forge(&|t| payload(t, &source)), unadmitted, "the source");
    let before = |f: &mut Payload| drop(f.insert("before".into(), other_layout.clone()));
    assert_eq!(forge(&|t| payload(t, &before)), unadmitted, "the layout before");

    // The same write by another row, or as a plain record, is that row's data. So is the completion of an entry that
    // served `keymap.edit` before the row was the layer's own: its gate stored a confirmation, and its record has the
    // entry's provenance.
    let as_record = |t: &mut c600_command::Transaction| {
        (t.kind, t.row, t.job, t.result) = (TransactionKind::Record, RECORD_ROW.into(), None, None);
        t.record = t.records.pop();
    };
    let served = |t: &mut c600_command::Transaction| {
        assert!(t.confirm);
        (t.row, t.records[0].value) = ("keymap.edit".into(), Some(record("x")));
    };
    let another = |t: &mut c600_command::Transaction| t.row = "structure.compare".into();
    for edit in [&as_record as &dyn Fn(&mut c600_command::Transaction), &another, &served] {
        let mut plain = g.layer.store().clone();
        edit(&mut plain.log[0]);
        let plain = CommandLayer::open(kernel(), Table::h08().with_drafts(), Secret::fixed(SECRET), plain).unwrap();
        assert_eq!((plain.recovery(), plain.settings_step()), (None, None));
    }
}

/// ADR-D01.39: the explore state may only pause commits, never enable them, so no run ends the pause the solver set
/// (finding F1 of the row 1 attack): a run's `explore.set {on: false}` is refused with `LG3:capability.not_granted`
/// and the pause holds, and a run's `on: true` leaves it the solver's. A run ends a pause a run provided; the solver's
/// `on: true` makes a run's pause the solver's, which no run ends either. A run's pause outlives its run (the state is
/// signalled on every view frame), and the solver ends it.
#[test]
fn no_run_ends_the_pause_the_solver_set() {
    let mut f = fixture();
    assert!(committed(&f.commit(&word(&[1]))));
    register_probe(&mut f.layer);
    let (job, run) = f.probe();
    f.explore(true);
    assert_eq!(code_of(&f.run_explore(&run, "a1", false)), code::NOT_GRANTED);
    assert!(f.layer.explore());
    assert_eq!(f.run_explore(&run, "a2", true).status, Status::Accepted);
    assert_eq!(code_of(&f.run_explore(&run, "a3", false)), code::NOT_GRANTED, "a run's on leaves the solver's pause");
    assert_eq!(f.layer.availability("session.undo").unwrap_err().code, code::COMMITS_PAUSED);

    f.explore(false);
    assert_eq!(f.run_explore(&run, "a4", true).status, Status::Accepted);
    assert_eq!(f.run_explore(&run, "a5", false).status, Status::Accepted, "a run ends a run's pause");
    assert!(!f.layer.explore());
    assert_eq!(f.run_explore(&run, "a6", true).status, Status::Accepted);
    f.explore(true);
    assert_eq!(code_of(&f.run_explore(&run, "a7", false)), code::NOT_GRANTED, "the solver's on makes it the solver's");
    f.explore(false);

    assert_eq!(f.run_explore(&run, "a8", true).status, Status::Accepted);
    let output = JobOutput { value: Value::Null, views: Vec::new(), records: Default::default() };
    f.layer.finish_program_job_with(job, Ok(output)).unwrap();
    assert!(f.layer.explore(), "the run's pause outlives its run");
    assert_eq!(code_of(&f.run_explore(&run, "a9", false)), code::NOT_GRANTED, "the ended run turns nothing");
    f.explore(false);
    assert!(committed(&f.press("Ctrl+KeyZ").unwrap()));
}

/// A new layout step drops the layout history's redo, as a new action drops the move history's; a move-history step
/// keeps it.
#[test]
fn a_new_layout_step_drops_only_the_layout_redo() {
    let mut f = fixture();
    f.theme("design/theme", "dawn");
    assert!(committed(&f.layout(Direction::Undo).unwrap()));
    assert!(f.layer.layout_hint(Direction::Redo).is_some());
    assert!(committed(&f.commit(&word(&[1]))));
    assert!(f.layer.layout_hint(Direction::Redo).is_some(), "a commit keeps the layout redo");
    f.theme("design/density", "compact");
    assert_eq!(f.layer.layout_hint(Direction::Redo), None);
    assert!(f.layer.undo_hint(Direction::Undo).is_some(), "the commit stays undoable");
}

/// ADR-D01.39: while the explore state is on, every commit row but the two layout rows is unavailable and refused with
/// `KN5:capability.commits_paused` before its token is spent, so the shell's next press commits once the state is off. A
/// layout undo is not paused, a preview may still be asked, and the state writes nothing and answers `accepted`.
#[test]
fn the_explore_state_pauses_commits_before_their_token_is_spent() {
    let mut f = fixture();
    assert!(committed(&f.commit(&word(&[1]))));
    f.theme("design/theme", "dawn");
    let before = (f.layer.store().log.len(), f.layer.revision().clone());
    let on = f.explore(true);
    assert_eq!((on.job, &on.status), (None, &Status::Accepted));
    assert!(f.layer.explore());
    assert_eq!((f.layer.store().log.len(), f.layer.revision().clone()), before);
    for row in ["session.undo", "operation.execute", "session.new"] {
        assert_eq!(f.layer.availability(row).unwrap_err().code, code::COMMITS_PAUSED, "{row}");
    }

    let hint = f.layer.undo_hint(Direction::Undo).expect("the commit");
    let press = f.shell.prepare(&f.layer, "session.undo", json::object([("hint", hint.to_json())])).unwrap();
    let paused = f.shell.send(&mut f.layer, press.clone());
    assert_eq!(code_of(&paused), code::COMMITS_PAUSED);
    assert_eq!(f.layer.store().log.len(), before.0);

    let asked = f.shell.invoke(&mut f.layer, "operation.preview", draft_args(&word(&[2]))).unwrap();
    assert!(matches!(asked.status, Status::Running(_)), "a preview is no commit: {:?}", asked.status);
    assert_eq!(f.layer.availability(LAYOUT_UNDO_ROW), Ok(()));
    assert!(committed(&f.layout(Direction::Undo).unwrap()), "a layout undo is not paused");
    assert!(committed(&f.layout(Direction::Redo).unwrap()));

    let off = f.explore(false);
    assert_eq!(off.status, Status::Accepted);
    assert!(!f.layer.explore());
    let hint = f.layer.undo_hint(Direction::Undo).expect("the commit");
    let press = f.shell.prepare(&f.layer, "session.undo", json::object([("hint", hint.to_json())])).unwrap();
    assert!(committed(&f.shell.send(&mut f.layer, press)), "the token was not spent");
}

/// The refusal comes before authentication, so it spends no token and a forged press gets it too. As for the other
/// refusals there (ruling 4; KN5.21), an authentic press's refusal attaches to its command ID, so a retry answers the
/// same refusal, also after the state is turned off. Nothing is written, and the shell's next press commits.
#[test]
fn a_paused_press_is_answered_like_any_refusal_before_authentication() {
    let mut f = fixture();
    assert!(committed(&f.commit(&word(&[1]))));
    let hint = json::object([("hint", f.layer.undo_hint(Direction::Undo).expect("the commit").to_json())]);
    f.explore(true);
    let mut forger = Shell::new(Secret::fixed([9; 32]), "forger");
    let forged = forger.prepare(&f.layer, "session.undo", hint.clone()).unwrap();
    let refused = f.layer.invoke(&Caller::Shell, forged);
    assert_eq!(code_of(&refused), code::COMMITS_PAUSED);

    let press = f.shell.prepare(&f.layer, "session.undo", hint.clone()).unwrap();
    let paused = f.layer.invoke(&Caller::Shell, press.clone());
    assert_eq!(code_of(&paused), code::COMMITS_PAUSED);
    assert_eq!(f.layer.outcome(&press.command, &paused.request), Some(paused.clone()));
    f.explore(false);
    assert_eq!(f.layer.invoke(&Caller::Shell, press), paused, "a retry never changes its answer");
    assert_eq!(f.layer.store().log.len(), 1);
    let again = f.shell.prepare(&f.layer, "session.undo", hint).unwrap();
    assert!(committed(&f.shell.send(&mut f.layer, again)));
}

/// A run turns the explore state only inside a command the solver invoked (ADR-D01.2's first route): any other run is
/// refused with `LG3:capability.not_granted`. A run inside one may turn it on and off. A restart clears it, and a bad
/// `on` is an argument-form refusal.
#[test]
fn only_a_run_inside_a_solver_command_turns_the_explore_state() {
    let mut f = fixture();
    let invocation = |command: &str, on: bool, epoch: u64| Invocation {
        command: command.into(),
        row: EXPLORE_ROW.into(),
        args: json::object([("on", Value::Bool(on))]),
        token: None,
        epoch,
        budget: None,
    };
    let epoch = f.layer.revision().epoch;
    let outside = f.layer.invoke(&Caller::Runtime { run: "recompute/1".into() }, invocation("r1", true, epoch));
    assert_eq!(code_of(&outside), code::NOT_GRANTED);
    assert!(!f.layer.explore());

    register_probe(&mut f.layer);
    let (_, caller) = f.probe();
    assert_eq!(f.layer.invoke(&caller, invocation("p1", true, epoch)).status, Status::Accepted);
    assert!(f.layer.explore());
    assert_eq!(f.layer.invoke(&caller, invocation("p2", false, epoch)).status, Status::Accepted);
    assert!(!f.layer.explore());

    let bad = f.shell.invoke(&mut f.layer, EXPLORE_ROW, json::object([("on", text("yes"))])).unwrap();
    assert_eq!(code_of(&bad), code::ARGUMENT_FORM);
    f.explore(true);
    f.layer.restart(Secret::fixed(SECRET));
    assert!(!f.layer.explore(), "a restart clears the explore state");
}

/// ADR-D01.14 and ADR-D01.15 (the integrator's ruling, point 6): a multi-step rollback walks the move history only. A
/// span with layout steps between its commits passes over them, the layout history and its records stay, and no
/// layout step is a rollback target.
#[test]
fn a_rollback_passes_over_the_layout_steps_in_its_span() {
    let mut f = fixture();
    assert!(committed(&f.commit(&word(&[1]))));
    f.theme("design/theme", "dawn");
    let first = f.last_order().unwrap();
    assert!(committed(&f.commit(&word(&[2]))));
    f.theme("design/theme", "dusk");
    let second = f.last_order().unwrap();
    assert!(committed(&f.commit(&word(&[3]))));
    let layout = f.layer.layout_hint(Direction::Undo).map(|hint| hint.target);
    assert_eq!(layout, Some(second));
    assert_eq!(f.layer.rollback_hint(first), None, "a layout step is no target");
    assert_eq!(f.layer.rollback_hint(second), None, "a layout step is no target");

    let hint = f.layer.rollback_hint(0).expect("three commits to roll back");
    let press = f.shell.invoke(&mut f.layer, ROLLBACK_ROW, json::object([("hint", hint.to_json())])).unwrap();
    assert!(committed(&press), "{:?}", press.status);
    assert_eq!(f.layer.rollback().map(|r| (r.of, r.landed)), Some((3, 3)));
    let rows: Vec<&str> = f.layer.store().log.iter().skip(5).map(|t| t.row.as_str()).collect();
    assert_eq!(rows, [ROLLBACK_ROW; 3]);
    assert_eq!(f.layer.undo_hint(Direction::Undo), None);
    assert_eq!(f.layer.layout_hint(Direction::Undo).map(|hint| hint.target), layout, "the layout history stays");
    assert_eq!(f.layer.layout_hint(Direction::Redo), None);
    assert_eq!(f.payload("design/theme"), Some(text("dusk")));
    let g = reopen(&f.layer);
    assert_eq!(g.recovery(), None);
    assert_eq!(g.layout_hint(Direction::Undo), f.layer.layout_hint(Direction::Undo));
}

/// A script asks for a filter in one closed form, alone in its run, and a key holds the same press.
#[test]
fn a_filter_is_asked_for_alone_and_in_its_closed_form() {
    let ask = |text: &str| FilterAsk::in_run(&json::parse(text.as_bytes()).unwrap());
    let good = [
        (r#"{"op":"filter_preset","orbit":33,"preset":"unsolved-in-orbit","version":1}"#, "filter.preset", "unsolved-in-orbit O33"),
        (r#"{"op":"filter_preset","orbit":0,"preset":"orbit","version":1}"#, "filter.preset", "orbit O00"),
        (r#"{"op":"filter_preset","preset":"orbit","version":1}"#, "filter.preset", "orbit working"),
        (r#"{"name":"near cap 1","op":"filter_load","version":1}"#, "filter.load", "near cap 1"),
    ];
    for (record, row, argument) in good {
        let got = ask(&format!("[{record}]")).unwrap().unwrap();
        assert_eq!((got.row(), got.argument().as_str()), (row, argument), "{record}");
        assert_eq!(FilterAsk::read(row, argument), Some(got), "{record}");
        // As a change of the shell the same record is none: it never waits among the changes that a press confirms.
        assert!(Operation::list(&json::parse(format!("[{record}]").as_bytes()).unwrap()).is_err(), "{record}");
        let density = r#"{"op":"density","preset":"compact","version":1}"#;
        for mixed in [format!("[{record},{density}]"), format!("[{density},{record}]"), format!("[{record},{record}]")] {
            assert!(ask(&mixed).unwrap_err().contains("changes nothing else"), "{mixed}");
        }
    }
    assert_eq!(ask(r#"[{"op":"density","preset":"compact","version":1}]"#), Ok(None));
    for bad in [
        r#"{"op":"filter_preset","orbit":35,"preset":"orbit","version":1}"#,
        r#"{"op":"filter_preset","orbit":-1,"preset":"orbit","version":1}"#,
        r#"{"op":"filter_preset","orbit":"O33","preset":"orbit","version":1}"#,
        r#"{"op":"filter_preset","orbit":3,"preset":"solved","version":1}"#,
        r#"{"op":"filter_preset","orbit":3,"preset":"orbit","version":2}"#,
        r#"{"extra":1,"op":"filter_preset","orbit":3,"preset":"orbit","version":1}"#,
        r#"{"op":"filter_load","version":1}"#,
        r#"{"name":"  ","op":"filter_load","version":1}"#,
        r#"{"name":"a|b","op":"filter_load","version":1}"#,
    ] {
        assert!(ask(&format!("[{bad}]")).is_err(), "{bad}");
    }
    for (row, argument) in [
        ("filter.preset", "orbit"),
        ("filter.preset", "orbit O3"),
        ("filter.preset", "orbit O35"),
        ("filter.preset", "orbit  O03"),
        ("filter.preset", "orbit o03"),
        ("filter.apply", "orbit O03"),
        ("filter.load", ""),
    ] {
        assert_eq!(FilterAsk::read(row, argument), None, "{row} {argument}");
    }
    let key = r#"{"chord":"Ctrl+F8","context":"global","op":"bind_preset","preset":"orbit","version":1}"#;
    let [Operation::BindFilter { ask, .. }] = &Operation::list(&json::parse(format!("[{key}]").as_bytes()).unwrap()).unwrap()[..] else { panic!() };
    assert_eq!((ask.argument().as_str(), ask.label().as_str()), ("orbit working", "Only the working orbit"));
}

fn key_set(sha256: &str) -> (CheckedFile, Change) {
    let one = |row: &str| json::object([("command", text(row)), ("context", text("global")), ("key", text("F7"))]);
    let part = |keys: Vec<Value>| [("keymap".to_owned(), Value::Array(keys))].into_iter().collect();
    let change = Change {
        base: content("a"),
        next: content("b"),
        before: part(vec![one("view.reset")]),
        after: part(vec![one("help.open")]),
        left_out: Vec::new(),
        origin: Origin::Keys { name: "Left hand".into(), sha256: sha256.into() },
    };
    (CheckedFile { file: "keys/left hand.c600keys".into(), sha256: sha256.into() }, change)
}

/// ADR-D01.74: a set of keys that is read in is one prepared change as every other: the solver confirms it, one undo of
/// the layout history takes the whole of it back, and a reopen has it with both. Never: it lands without the solver's
/// press, or the journal says where the file was.
#[test]
fn a_set_of_keys_is_one_confirmed_step() {
    let mut f = customised("a");
    assert!(committed(&f.commit(&word(&[1]))));
    let (checked, change) = key_set(&content("file"));
    let staged = f.layer.stage_key_set(&checked, change.clone()).unwrap();
    assert_eq!(staged.row, "file.keymap.apply");
    assert_eq!(staged.args, json::object([("checked", checked.to_json()), ("confirm", Value::Bool(true))]));
    let before = f.durable();
    let direct = f.shell.invoke(&mut f.layer, staged.row, staged.args.clone()).unwrap();
    assert_eq!((code_of(&direct), f.durable()), (code::CONFIRMATION_REQUIRED, before.clone()));
    // An approval of this change is none of another file.
    f.layer.approve_customisation(&staged.reference).unwrap();
    let other = CheckedFile { file: "keys/other.c600keys".into(), ..checked.clone() };
    let args = json::object([("checked", other.to_json()), ("confirm", Value::Bool(true))]);
    let other = f.shell.invoke(&mut f.layer, staged.row, args).unwrap();
    assert_eq!((code_of(&other), f.durable()), (code::REVISION_CHANGED, before));

    assert!(completed(&f.apply(&staged)));
    let step = f.layer.store().log.last().unwrap().clone();
    assert_eq!((step.row.as_str(), step.kind, step.confirm), ("file.keymap.apply", TransactionKind::Workspace, true));
    assert_eq!((step.history, step.records.len(), &step.pre), (None, 1, &step.post));
    let written = f.payload(OVERLAY_RECORD).unwrap();
    assert_eq!((&written, Change::from_payload(&written)), (&change.to_payload(), Some(change.clone())));
    assert_eq!((written.get("run"), written.get("keys").unwrap().get("name")), (None, Some(&text("Left hand"))));
    assert!(!step.to_json().canonical().contains("keys/left"), "the journal has no place of the file");
    f.publish("b");
    let again = |f: &Fixture| {
        let store = f.layer.store().clone();
        let again = CommandLayer::open(kernel(), Table::h08().with_drafts(), Secret::fixed(SECRET), store).unwrap();
        assert_eq!((again.recovery(), again.settings_step()), (None, f.layer.settings_step()));
        assert_eq!(again.records(), f.layer.records());
        for way in [Direction::Undo, Direction::Redo] {
            assert_eq!(again.layout_hint(way), f.layer.layout_hint(way), "{way:?}");
            assert_eq!(again.undo_hint(way), f.layer.undo_hint(way), "{way:?}");
            assert_eq!(again.desk_hint(way), None, "{way:?}");
        }
    };
    again(&f);
    assert!(committed(&f.layout(Direction::Undo).unwrap()));
    assert_eq!(f.layer.take_overlay_step().map(|step| step.parts().clone()), Some(change.before.clone()));
    f.layer.set_overlay(Some(content("a")), false);
    assert_eq!(f.payload(OVERLAY_RECORD), None);
    again(&f);
    assert!(committed(&f.layout(Direction::Redo).unwrap()));
    assert_eq!(f.layer.take_overlay_step().map(|step| step.parts().clone()), Some(change.after.clone()));
    again(&f);
    assert_eq!(f.layer.undo_hint(Direction::Undo).map(|hint| hint.target), Some(1), "the moves are as they were");
}

/// A change says truly where it comes from: a set of keys is staged by its own call with the digest that was checked, it
/// changes nothing but the keys, and only its own row can have written it. Never: a journal opens in which a run's change
/// says it was a file, or the other way round.
#[test]
fn a_set_of_keys_says_where_it_comes_from() {
    let mut f = customised("a");
    let (checked, change) = key_set(&content("file"));
    let form = |f: &mut Fixture, checked: &CheckedFile, change: Change| {
        f.layer.stage_key_set(checked, change).unwrap_err().code
    };
    let elsewhere = CheckedFile { sha256: content("another"), ..checked.clone() };
    assert_eq!(form(&mut f, &elsewhere, change.clone()), code::ARGUMENT_FORM, "another file's digest");
    let mut look = change.clone();
    look.before.insert("theme".into(), theme("default"));
    look.after.insert("theme".into(), theme("compact"));
    assert_eq!(form(&mut f, &checked, look), code::ARGUMENT_FORM, "the look as well");
    let run = self::change("a", "b", theme("default"), theme("compact"));
    assert_eq!(form(&mut f, &checked, run), code::ARGUMENT_FORM, "a run's change");
    assert_eq!(f.layer.stage_customisation(&[bind()], change.clone()).unwrap_err().code, code::ARGUMENT_FORM);
    for name in ["", "  ", "two\nlines", &"n".repeat(201)] {
        let named =
            Change { origin: Origin::Keys { name: name.into(), sha256: checked.sha256.clone() }, ..change.clone() };
        assert_eq!(form(&mut f, &checked, named), code::ARGUMENT_FORM, "{name:?}");
    }
    assert!(f.layer.store().log.is_empty());

    let staged = f.layer.stage_key_set(&checked, change.clone()).unwrap();
    assert!(completed(&f.apply(&staged)));
    assert_eq!(reopen_forged(f.layer.store().clone()), None);
    let mut other_row = f.layer.store().clone();
    other_row.log[0].row = "keymap.edit".into();
    assert_eq!(reopen_forged(other_row), Some(code::UNADMITTED_JOURNAL_ACTION));
    // The record as a run's: its result is of the new bytes, so only the origin is wrong.
    let mut as_run = f.layer.store().clone();
    let origin = self::change("a", "b", theme("x"), theme("y")).origin;
    let payload = Change { origin, ..change }.to_payload();
    as_run.log[0].result = Some(c600_command::digest(&payload));
    as_run.log[0].records[0].value.as_mut().unwrap().payload = payload;
    assert_eq!(reopen_forged(as_run), Some(code::UNADMITTED_JOURNAL_ACTION));
}
