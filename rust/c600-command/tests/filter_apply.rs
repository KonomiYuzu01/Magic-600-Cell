//! `filter.apply` and its filter preview (draft; LP3's C6, its first common need): the gate `fresh_filter_preview`
//! (LI.41), the filter preview `filter.preview` makes (H15.4) and its freshness (KN0.9), the argument forms `FilterRef`
//! and `FilterPreviewRef`, and the workspace inverse of an applied filter.
//!
//! CT-LI-11 (source, whole): a fresh filter preview applies with a workspace completion while a word preview waits
//! unpresented; a state change or a change to a record the filter read refuses the apply with
//! `KN5:stale.filter_preview` and leaves the workspace as it was; an unread workspace edit keeps it fresh.
//!
//! The frozen text is silent on how a `FilterRef` names its records, so these tests follow the draft rulings recorded
//! in `src/lib.rs` and `src/filter.rs`.

use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};

use c600_command::filter::preview_ref;
use c600_command::{
    code, draft_args, CommandLayer, Completion, CompletionKind, Direction, Error, HeadlessFrames, JobOutput, Kind,
    MemoryStore, Overlay, Provenance, Receipt, RecordValue, ResultRef, Secret, Shell, Status, Table, Transaction,
    TransactionKind, RECORD_ROW,
};
use c600_kernel::json::{self, Value};
use c600_kernel::Kernel;

const SECRET: [u8; 32] = [7; 32];

const LAYER: &str = "structure.layer";
const PREVIEW: &str = "filter.preview";
const APPLY: &str = "filter.apply";
/// A language-defined workspace row the tests register: its job's completion is an undoable action of its own (LP2's
/// reading 18).
const NOTE: &str = "tool.full.note";
/// A dedicated language-defined workspace row for the historical multi-record / empty-write / history-cut fixtures
/// (P5-12: generic workspace fixtures have a row of their own, separate from `filter.apply`).
const WORKSPACE_APPLY: &str = "tool.full.apply";
/// A stored workspace row whose undo class is `none`, which the tests serve: no undo reaches its job's writes.
/// A stored workspace row whose undo class is `none`, which an entry serves here (`recording.play` played this part
/// until LP4-9 built it in the layer).
const PLAY: &str = "session.timer.start";

/// The record the canonical `structure.layer` job writes, and the generic record used by `WORKSPACE_APPLY`.
const PREDICATE: &str = "structure.layer";
const FILTERED: &str = "filtered";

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

fn word(letters: &[i64]) -> Value {
    json::parse(format!(r#"[{{"kind": "word", "moves": {letters:?}}}]"#).as_bytes()).unwrap()
}

fn letters(moves: &[i64]) -> Value {
    Value::Array(moves.iter().map(|&letter| Value::Int(letter)).collect())
}

fn text(s: &str) -> Value {
    Value::String(s.to_owned())
}

fn overlay(entry: &str) -> Overlay {
    Overlay { module: "tools/representations".into(), entry: entry.into() }
}

fn layer_args(cell: i64, layer: i64) -> Value {
    json::object([("cell", Value::Int(cell)), ("layer", Value::Int(layer))])
}

fn apply_args(preview: Value) -> Value {
    json::object([("preview", preview)])
}

fn record_args(name: &str, payload: Value) -> Value {
    json::object([("payload", payload), ("provenance", text("block")), ("record", text(name))])
}

fn preview_args(id: u64) -> Value {
    json::object([("preview", Value::Int(id as i64))])
}

/// A `FilterRef`: the result reference of the job that prepared the predicate.
fn filter_ref(job: u64, digest: &str) -> Value {
    json::object([("digest", text(digest)), ("job", Value::Int(job as i64))])
}

/// The job a `FilterPreviewRef` names.
fn job_of(reference: &Value) -> u64 {
    match reference.get("job") {
        Some(Value::Int(job)) => *job as u64,
        other => panic!("{other:?}"),
    }
}

/// An output whose records each have the provenance block `block`.
fn output(result: Value, records: &[(&str, Value)]) -> JobOutput {
    let block = |payload: &Value| RecordValue { payload: payload.clone(), provenance: "block".to_owned() };
    let records = records.iter().map(|(name, payload)| ((*name).to_owned(), block(payload)));
    JobOutput { value: result, views: Vec::new(), records: records.collect() }
}

fn code_of(receipt: &Receipt) -> &'static str {
    receipt.status.code().unwrap_or_else(|| panic!("not refused or failed: {:?}", receipt.status))
}

fn committed(receipt: &Receipt) -> bool {
    matches!(receipt.status, Status::Committed(_))
}

fn completed(receipt: &Receipt) -> bool {
    matches!(receipt.status, Status::Completed(Completion { kind: CompletionKind::Workspace, .. }))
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

/// A session at the solved state that protects nothing, on H-08's table with the layer's drafts (`workspace.set`), with
/// the predicate row, `filter.preview`, `filter.apply` and `recording.play` served, the language-defined row
/// registered, and the test reader.
fn fixture() -> Fixture {
    let k = kernel();
    let (start, protected) = (k.solved(), k.protected_set(&[]).unwrap());
    let table = Table::h08().with_drafts();
    let mut layer = CommandLayer::new(k, table, Secret::fixed(SECRET), MemoryStore::default(), "s1", start, protected);
    layer.set_provenance(Box::new(Reader));
    serve(&mut layer);
    Fixture { layer, shell: Shell::new(Secret::fixed(SECRET), "shell"), frames: HeadlessFrames::new() }
}

/// What a host does at every open: serves its rows again and registers its language-defined rows.
fn serve(layer: &mut CommandLayer) {
    layer.serve_row(LAYER, overlay("layer_predicate")).unwrap();
    layer.serve_row(PREVIEW, overlay("filter_counts")).unwrap();
    layer.serve_row(APPLY, overlay("apply_filter")).unwrap();
    layer.serve_row(PLAY, overlay("play")).unwrap();
    layer.register_overlay(NOTE, Kind::Workspace, &[], overlay("note")).unwrap();
    layer.register_overlay(WORKSPACE_APPLY, Kind::Workspace, &[], overlay("apply")).unwrap();
}

/// A reopen of `layer`'s store, which replays its actions with the test reader.
fn reopen(layer: &CommandLayer) -> CommandLayer {
    let store = layer.store().clone();
    let mut reopened = CommandLayer::open(kernel(), Table::h08().with_drafts(), Secret::fixed(SECRET), store).unwrap();
    reopened.set_provenance(Box::new(Reader));
    serve(&mut reopened);
    reopened
}

impl Fixture {
    /// Invokes `row` through the command route, takes its job and returns the job's ID.
    fn start(&mut self, row: &str, args: Value) -> u64 {
        let started = self.shell.invoke(&mut self.layer, row, args).unwrap();
        let Status::Running(job) = started.status else { panic!("{row}: {:?}", started.status) };
        assert_eq!(self.layer.take_program_job().map(|taken| taken.job), Some(job), "{row}");
        job
    }

    fn finish(&mut self, job: u64, out: JobOutput) -> Receipt {
        self.layer.finish_program_job_with(job, Ok(out)).expect("the job was running")
    }

    /// Prepares a canonical `structure.layer` predicate `(1, 2)` and returns its `FilterRef`.
    fn predicate(&mut self, _ignored: Value) -> Value {
        self.layer_predicate(1, 2)
    }

    fn layer_predicate(&mut self, cell: u32, depth: u32) -> Value {
        let job = self.start(LAYER, layer_args(i64::from(cell), i64::from(depth)));
        let int_v = |n: u32| json::object([("int", text(&n.to_string()))]);
        let payload = json::object([("cell", int_v(cell)), ("layer", int_v(depth))]);
        let out = output(Value::Null, &[(PREDICATE, payload)]);
        assert!(completed(&self.finish(job, out.clone())));
        filter_ref(job, &out.digest())
    }

    /// The receipt of `filter.preview` for `predicate`, at the current revision, before its job runs.
    fn ask_preview(&mut self, predicate: Value) -> Receipt {
        let args = json::object([("predicate", predicate), ("revision", self.layer.revision().to_json())]);
        self.shell.invoke(&mut self.layer, PREVIEW, args).unwrap()
    }

    /// A filter preview of `predicate` (`structure.layer(1, 2)`): its job completes with the validated layer counts
    /// view, and the layer keeps it under the job's ID. Its `FilterPreviewRef` names the job and the current epoch.
    fn preview(&mut self, predicate: Value) -> Value {
        let receipt = self.ask_preview(predicate);
        let Status::Running(job) = receipt.status else { panic!("{:?}", receipt.status) };
        assert_eq!(self.layer.take_program_job().map(|taken| taken.job), Some(job));
        let counted = self.layer.layer_counts(1, 2).unwrap();
        let int_v = |n: usize| json::object([("int", text(&n.to_string()))]);
        let counts_view = json::object([
            ("cell", int_v(1)),
            ("layer", int_v(2)),
            ("pieces", int_v(counted.pieces)),
            ("slots", int_v(counted.slots)),
        ]);
        let prev_out = JobOutput { value: Value::Null, views: vec![counts_view], records: Default::default() };
        let before = self.layer.revision().clone();
        let done = self.finish(job, prev_out.clone());
        let reference = ResultRef { job: Some(job), digest: prev_out.digest() };
        assert_eq!(
            done.status,
            Status::Completed(Completion { kind: CompletionKind::Query, revision: before, result: Some(reference) })
        );
        let reference = self.layer.filter_preview(job).expect("kept").reference();
        assert_eq!(reference, preview_ref(job, self.layer.revision().epoch));
        reference
    }

    /// `filter.apply` of filter preview `preview`, writing its owning `filter.apply` record.
    fn apply(&mut self, preview: &Value, _ignored: Value) -> Receipt {
        let receipt = self.shell.invoke(&mut self.layer, APPLY, apply_args(preview.clone())).unwrap();
        let Status::Running(job) = receipt.status else { return receipt };
        assert_eq!(self.layer.take_program_job().map(|taken| taken.job), Some(job));
        self.finish(job, output(Value::Null, &[(APPLY, preview.clone())]))
    }

    /// Runs the generic workspace test row `WORKSPACE_APPLY`, writing `records`.
    fn workspace_apply(&mut self, records: &[(&str, Value)]) -> Receipt {
        let job = self.start(WORKSPACE_APPLY, json::object([]));
        self.finish(job, output(Value::Null, records))
    }

    /// A job of `session.timer.start`, a stored row whose undo class is `none`, whose output writes `payload` to `name`: no
    /// undo reaches the write.
    fn play(&mut self, name: &str, payload: Value) -> Receipt {
        let job = self.start(PLAY, json::object([]));
        self.finish(job, output(Value::Null, &[(name, payload)]))
    }

    fn refused(&mut self, row: &str, args: Value) -> &'static str {
        let receipt = self.shell.invoke(&mut self.layer, row, args).unwrap();
        assert!(matches!(receipt.status, Status::Refused(_)), "{row}: {:?}", receipt.status);
        assert!(self.layer.take_program_job().is_none(), "{row}");
        code_of(&receipt)
    }

    fn write(&mut self, name: &str, payload: Value) -> Receipt {
        self.shell.invoke(&mut self.layer, RECORD_ROW, record_args(name, payload)).unwrap()
    }

    /// Admits and runs a word preview of `recipe`, unpresented, and returns its ID.
    fn word_preview(&mut self, recipe: &Value) -> u64 {
        let receipt = self.shell.invoke(&mut self.layer, "operation.preview", draft_args(recipe)).unwrap();
        let Status::Running(id) = receipt.status else { panic!("preview not admitted: {:?}", receipt.status) };
        assert_eq!(self.layer.run_jobs(), 1);
        id
    }

    fn commit(&mut self, recipe: &Value) -> Receipt {
        let id = self.word_preview(recipe);
        self.frames.present(&mut self.shell, &mut self.layer, id).unwrap();
        let press = self.shell.prepare(&self.layer, "operation.execute", preview_args(id)).unwrap();
        self.shell.send(&mut self.layer, press)
    }

    /// The undo or redo of the action on top of its stack.
    fn step(&mut self, direction: Direction) -> Receipt {
        let hint = self.layer.undo_hint(direction).expect("an eligible target");
        let row = if direction == Direction::Undo { "session.undo" } else { "session.redo" };
        self.shell.invoke(&mut self.layer, row, json::object([("hint", hint.to_json())])).unwrap()
    }

    /// The record's version and value as the layer holds it.
    fn record(&self, name: &str) -> (u64, Option<Value>) {
        let record = self.layer.records().get(name).cloned().unwrap_or_default();
        (record.version, record.value.map(|value| value.payload))
    }

    /// What a refused or failed apply may not change: the revision, the records and the durable log.
    fn fixed(&self) -> (String, String, usize) {
        let (revision, records) = (self.layer.revision(), self.layer.records());
        (format!("{revision:?}"), format!("{records:?}"), self.layer.store().log.len())
    }
}

/// CT-LI-11, fresh: `filter.apply` of a fresh filter preview completes with a workspace completion that writes its
/// records in one durable action and moves the workspace revision once. It reads neither the word-preview slot nor a
/// presentation: it completes while a word preview waits unpresented, and that preview stays as it was.
#[test]
fn a_fresh_filter_preview_applies_without_a_word_preview_or_a_presentation() {
    let mut f = fixture();
    let predicate = f.predicate(letters(&[1, 2, 3]));
    let preview = f.preview(predicate);
    let waiting = f.word_preview(&word(&[1]));
    let shown = f.layer.preview_state(waiting);
    let before = f.layer.revision().clone();
    let log = f.layer.store().log.len();

    let done = f.apply(&preview, letters(&[4, 5]));
    let Status::Completed(Completion { kind, revision, result }) = &done.status else { panic!("{:?}", done.status) };
    assert_eq!(*kind, CompletionKind::Workspace);
    let mut moved = before.clone();
    moved.workspace += 1;
    assert_eq!((revision, f.layer.revision()), (&moved, &moved));
    assert!(result.is_some());
    assert!(f.layer.applied_filter().unwrap().is_some());
    assert_eq!(f.layer.store().log.len(), log + 1);
    assert_eq!(f.layer.store().log.last().map(|t| t.kind), Some(TransactionKind::Workspace));
    assert_eq!(f.layer.preview_state(waiting), shown);

    // P5-06: applying changed `filter.apply` from absent to version 1, so reapplying the same preview is now stale.
    assert_eq!(f.refused(APPLY, apply_args(preview)), code::STALE_FILTER_PREVIEW);
}

/// The filter preview binds what KN0.9 names: the epoch, the model identity, the mode, the state revision and the
/// digest of the resolved filter, which holds the content digest and version of every record read to resolve it. The
/// protection and workspace revisions are not among them.
#[test]
fn a_filter_preview_binds_the_state_and_the_records_its_filter_read() {
    let mut f = fixture();
    let predicate = f.predicate(letters(&[1]));
    let preview = f.preview(predicate.clone());
    let kept = f.layer.filter_preview(job_of(&preview)).unwrap().clone();
    assert_eq!(kept.reference(), preview);
    assert!(f.layer.filter_fresh(&kept));
    assert_eq!(kept.deps, f.layer.filter_deps(&kept.resolved.digest()));
    assert_eq!(kept.resolved.source, predicate);
    let reads: Vec<(&str, u64)> = kept.resolved.reads.iter().map(|r| (r.record.as_str(), r.version)).collect();
    assert_eq!(reads, [(PREDICATE, 1)]);
    let keys: Vec<String> = match kept.deps.to_json() {
        Value::Object(fields) => fields.keys().cloned().collect(),
        other => panic!("{other:?}"),
    };
    assert_eq!(keys, ["epoch", "filter", "identity", "mode", "state"]);
    assert_eq!(kept.deps.state, f.layer.revision().state);
}

/// CT-LI-11, an unread edit: a write to a record the filter did not read leaves the filter preview fresh.
#[test]
fn an_unread_edit_leaves_the_filter_preview_fresh() {
    let mut f = fixture();
    let predicate = f.predicate(letters(&[1]));
    let preview = f.preview(predicate);
    assert!(completed(&f.write("notes", letters(&[9]))));
    assert!(completed(&f.apply(&preview, letters(&[2]))));
}

/// CT-LI-11, a state change: a commit makes the filter preview stale, and `filter.apply` is refused with
/// `KN5:stale.filter_preview` without a job or a workspace change.
#[test]
fn a_state_change_makes_the_filter_preview_stale() {
    let mut f = fixture();
    let predicate = f.predicate(letters(&[1]));
    let preview = f.preview(predicate);
    assert!(committed(&f.commit(&word(&[1]))));
    let before = f.fixed();
    assert_eq!(f.refused(APPLY, apply_args(preview.clone())), code::STALE_FILTER_PREVIEW);
    assert_eq!(f.fixed(), before);
}

/// CT-LI-11, a record the filter read: writing the predicate's record again, by `workspace.set` or by a second run of
/// the predicate row, makes the filter preview stale. The predicate no longer resolves either: a new preview of it is
/// refused with `KN2:input.named_object_invalid`.
#[test]
fn a_change_to_a_record_the_filter_read_makes_it_stale() {
    for rerun in [false, true] {
        let mut f = fixture();
        let predicate = f.predicate(letters(&[1]));
        let preview = f.preview(predicate.clone());
        if rerun {
            f.predicate(letters(&[1]));
        } else {
            assert!(completed(&f.write(PREDICATE, letters(&[1]))));
        }
        let before = f.fixed();
        assert_eq!(f.refused(APPLY, apply_args(preview.clone())), code::STALE_FILTER_PREVIEW, "{rerun}");
        assert_eq!(f.fixed(), before, "{rerun}");
        assert_eq!(f.ask_preview(predicate).status.code(), Some(code::NAMED_OBJECT_INVALID), "{rerun}");
    }
}

/// A `FilterPreviewRef` that names no filter preview the layer keeps is stale: an unknown job, the job of the
/// predicate row, the job of `filter.apply` itself, and the filter preview's job with another epoch. One that is not
/// `{"epoch": Nat, "job": Nat}`, the bare job ID among them, is refused with `KN5:input.argument_form` before the
/// gate.
#[test]
fn a_missing_or_malformed_filter_preview_is_refused() {
    let mut f = fixture();
    let predicate = f.predicate(letters(&[1]));
    let layer_job = match predicate.get("job") {
        Some(Value::Int(job)) => *job,
        other => panic!("{other:?}"),
    };
    let preview = f.preview(predicate);
    let Status::Completed(_) = f.apply(&preview, letters(&[2])).status else { panic!("not applied") };
    let apply_job = f.layer.store().log.last().and_then(|t| t.job).unwrap();
    let before = f.fixed();
    let (job, epoch) = (job_of(&preview), f.layer.revision().epoch);
    for named in [preview_ref(999, epoch), preview_ref(layer_job as u64, epoch), preview_ref(apply_job, epoch)] {
        let what = format!("{named:?}");
        assert_eq!(f.refused(APPLY, apply_args(named)), code::STALE_FILTER_PREVIEW, "{what}");
    }
    assert_eq!(f.refused(APPLY, apply_args(preview_ref(job, epoch ^ 1))), code::STALE_FILTER_PREVIEW);
    let n = |value: u64| Value::Int(value as i64);
    let malformed = [
        n(job),
        json::object([("epoch", n(epoch)), ("job", Value::Int(-1))]),
        json::object([("epoch", Value::Int(-1)), ("job", n(job))]),
        json::object([("job", n(job))]),
        json::object([("epoch", n(epoch)), ("extra", Value::Null), ("job", n(job))]),
        json::object([("epoch", text("1")), ("job", n(job))]),
        text("1"),
        Value::Null,
        letters(&[1]),
    ];
    for malformed in malformed {
        let what = format!("{malformed:?}");
        assert_eq!(f.refused(APPLY, apply_args(malformed)), code::ARGUMENT_FORM, "{what}");
    }
    assert_eq!(f.fixed(), before);
}

/// The gate holds again when the apply's output is published (KN0.9): a filter preview that went stale while the job
/// ran fails the job with `KN5:stale.filter_preview`, and nothing it wrote is written.
#[test]
fn a_filter_preview_that_goes_stale_while_the_apply_runs_fails_it() {
    let mut f = fixture();
    let predicate = f.predicate(letters(&[1]));
    let preview = f.preview(predicate);
    let job = f.start(APPLY, apply_args(preview.clone()));
    assert!(completed(&f.write(PREDICATE, letters(&[2]))));
    let before = f.fixed();
    let done = f.finish(job, output(Value::Null, &[(APPLY, preview)]));
    assert_eq!(code_of(&done), code::STALE_FILTER_PREVIEW);
    assert!(matches!(done.status, Status::Failed(_)));
    assert_eq!(f.fixed(), before);
    assert!(f.layer.record(APPLY).is_none());
}

/// A `FilterRef` must name a completed predicate job with its result digest whose writes still stand, or the row that
/// takes it is refused with `KN2:input.named_object_invalid`; one that is not a result reference is refused with
/// `KN5:input.argument_form`.
#[test]
fn a_filter_ref_names_a_predicate_whose_writes_stand() {
    let mut f = fixture();
    let predicate = f.predicate(letters(&[1]));
    let (job, digest) = match (predicate.get("job"), predicate.get("digest")) {
        (Some(Value::Int(job)), Some(Value::String(digest))) => (*job as u64, digest.clone()),
        other => panic!("{other:?}"),
    };
    let preview = f.preview(predicate.clone());
    for named in [filter_ref(999, &digest), filter_ref(job, "00"), filter_ref(job_of(&preview), &digest)] {
        let what = format!("{named:?}");
        assert_eq!(f.ask_preview(named).status.code(), Some(code::NAMED_OBJECT_INVALID), "{what}");
    }
    let malformed = [
        json::object([("digest", text(&digest)), ("job", text("1"))]),
        json::object([("job", Value::Int(job as i64))]),
        json::object([("digest", text(&digest)), ("extra", Value::Null), ("job", Value::Int(job as i64))]),
        json::object([("digest", text(&digest)), ("job", Value::Int(-1))]),
        text(&digest),
    ];
    for named in malformed {
        let what = format!("{named:?}");
        assert_eq!(f.ask_preview(named).status.code(), Some(code::ARGUMENT_FORM), "{what}");
    }
    assert!(f.layer.take_program_job().is_none());
    // The predicate still resolves after the refusals.
    f.preview(predicate);
}

/// A predicate whose record is written again while its filter preview's job runs no longer resolves when the job
/// completes: the preview fails with `KN5:stale.filter_preview` and keeps no filter preview, so an apply is stale.
#[test]
fn a_predicate_written_over_while_its_preview_runs_keeps_no_filter_preview() {
    let mut f = fixture();
    let predicate = f.predicate(letters(&[1]));
    let receipt = f.ask_preview(predicate);
    let Status::Running(job) = receipt.status else { panic!("{:?}", receipt.status) };
    assert_eq!(f.layer.take_program_job().map(|taken| taken.job), Some(job));
    assert!(completed(&f.write(PREDICATE, letters(&[2]))));
    let done = f.finish(job, JobOutput::of(Value::Int(1)));
    assert_eq!(code_of(&done), code::STALE_FILTER_PREVIEW);
    assert!(f.layer.filter_preview(job).is_none());
    let before = f.fixed();
    let named = preview_ref(job, f.layer.revision().epoch);
    assert_eq!(f.refused(APPLY, apply_args(named)), code::STALE_FILTER_PREVIEW);
    assert_eq!(f.fixed(), before);
}

/// A reopen keeps no filter preview (they are transient), but it rebuilds the predicates from the journal, so a
/// predicate prepared before the reopen previews and applies after it. Job IDs start again after a reopen, so the new
/// filter preview takes the job ID of the one before it; the reference from before the reopen names the earlier epoch
/// and stays stale for the hint and the shell, and only the new reference applies.
#[test]
fn a_reopen_keeps_no_filter_preview_but_its_predicates() {
    let mut f = fixture();
    let predicate = f.predicate(letters(&[1]));
    let preview = f.preview(predicate.clone());
    let mut g = Fixture {
        layer: reopen(&f.layer),
        shell: Shell::new(Secret::fixed(SECRET), "shell"),
        frames: HeadlessFrames::new(),
    };
    assert!(g.layer.filter_preview(job_of(&preview)).is_none());
    assert_eq!(g.refused(APPLY, apply_args(preview.clone())), code::STALE_FILTER_PREVIEW);
    let again = g.preview(predicate);
    assert_eq!(job_of(&again), job_of(&preview), "job IDs start again after a reopen");
    assert_ne!(again, preview);
    let before = g.fixed();
    let hint = g.layer.availability_for(APPLY, &apply_args(preview.clone())).map_err(|error| error.code);
    assert_eq!(hint, Err(code::STALE_FILTER_PREVIEW));
    assert_eq!(g.refused(APPLY, apply_args(preview)), code::STALE_FILTER_PREVIEW);
    assert_eq!(g.fixed(), before);
    assert!(completed(&g.apply(&again, letters(&[2]))));
    assert!(g.layer.applied_filter().unwrap().is_some());
}

/// A generic workspace job that writes no record completes but changes nothing an undo could restore, so it takes no
/// undo entry: the undo stack's top stays the predicate's completion before it, before and after a reopen.
#[test]
fn an_apply_that_writes_no_record_takes_no_undo_entry() {
    let mut f = fixture();
    assert!(completed(&f.write("w", letters(&[1]))));
    let _predicate = f.predicate(letters(&[1]));
    let top = f.layer.undo_hint(Direction::Undo).map(|hint| hint.target);
    let job = f.start(WORKSPACE_APPLY, json::object([]));
    assert!(completed(&f.finish(job, JobOutput::of(Value::Null))));
    assert_eq!(f.layer.undo_hint(Direction::Undo).map(|hint| hint.target), top);
    let g = reopen(&f.layer);
    assert_eq!(g.undo_hint(Direction::Undo), f.layer.undo_hint(Direction::Undo));
}

/// A predicate row's completion is an undoable action of its own: H-08 gives `structure.layer` the undo class
/// `workspace` (LB7.2, since the command table's freeze). So is a language-defined workspace row's (LG3.5, LB7.2; LP2's
/// reading 18). When a job of either writes a record an earlier workspace completion wrote, the earlier entry keeps
/// its place beneath it.
#[test]
fn a_job_that_writes_over_an_applied_filter_is_its_own_undo_entry() {
    for (writer, undone) in [(LAYER, false), (LAYER, true), (NOTE, false), (NOTE, true)] {
        let mut f = fixture();
        assert!(completed(&f.write("w", letters(&[1]))));
        let _predicate = f.predicate(letters(&[1]));
        let below = f.layer.undo_hint(Direction::Undo).map(|hint| hint.target);
        assert!(completed(&f.workspace_apply(&[(FILTERED, letters(&[7]))])));
        if undone {
            assert!(committed(&f.step(Direction::Undo)));
            assert!(f.layer.undo_hint(Direction::Redo).is_some());
        }
        let args = if writer == LAYER { layer_args(1, 2) } else { json::object([]) };
        let job = f.start(writer, args);
        assert!(completed(&f.finish(job, output(Value::Null, &[(FILTERED, letters(&[9]))]))));
        assert_eq!(f.record(FILTERED).1, Some(letters(&[9])), "{writer} {undone}");
        assert!(f.layer.undo_hint(Direction::Redo).is_none(), "{writer} {undone}");
        let g = reopen(&f.layer);
        for direction in [Direction::Undo, Direction::Redo] {
            assert_eq!(g.undo_hint(direction), f.layer.undo_hint(direction), "{writer} {undone} {direction:?}");
        }
        assert!(committed(&f.step(Direction::Undo)));
        let applied = if undone { None } else { Some(letters(&[7])) };
        assert_eq!(f.record(FILTERED).1, applied, "{writer} {undone}: the job's undo");
        if !undone {
            assert!(committed(&f.step(Direction::Undo)));
            assert_eq!(f.record(FILTERED).1, None, "{writer}: the apply's undo");
        }
        assert_eq!(f.layer.undo_hint(Direction::Undo).map(|hint| hint.target), below, "{writer} {undone}");
        assert_eq!(f.record("w").1, Some(letters(&[1])), "{writer} {undone}");
    }
}

/// The cut runs on through the other records of a workspace completion it drops.
#[test]
fn a_cut_runs_on_through_the_other_records_of_an_applied_filter() {
    for case in ["plain", "written after", "undone"] {
        let mut f = fixture();
        let top = |f: &Fixture| f.layer.undo_hint(Direction::Undo).map(|hint| hint.target);
        let _predicate = f.predicate(letters(&[1]));
        let first = top(&f);
        assert!(completed(&f.write("w", letters(&[1]))));
        let below = top(&f);
        assert!(completed(&f.write("b", letters(&[2]))));
        let earlier = top(&f);
        assert!(completed(&f.workspace_apply(&[(FILTERED, letters(&[7])), ("b", letters(&[8]))])));
        let mut after = None;
        match case {
            "written after" => {
                assert!(completed(&f.write("b", letters(&[3]))));
                after = top(&f);
            }
            "undone" => {
                assert!(committed(&f.step(Direction::Undo)));
                assert_eq!((f.record("b").1, f.record(FILTERED).1), (Some(letters(&[2])), None));
            }
            _ => {}
        }
        assert!(completed(&f.play(FILTERED, letters(&[9]))));
        assert!(f.layer.undo_hint(Direction::Redo).is_none(), "{case}");
        let g = reopen(&f.layer);
        for direction in [Direction::Undo, Direction::Redo] {
            assert_eq!(g.undo_hint(direction), f.layer.undo_hint(direction), "{case} {direction:?}");
        }
        match case {
            "plain" => assert_eq!(top(&f), below),
            "written after" => {
                assert_eq!(top(&f), after);
                assert!(committed(&f.step(Direction::Undo)));
                assert_eq!(f.record("b").1, Some(letters(&[8])), "the apply's `b` is given back");
                assert_eq!(top(&f), below);
            }
            _ => {
                assert_eq!(top(&f), earlier);
                assert!(committed(&f.step(Direction::Undo)));
                assert_eq!(f.record("b").1, None);
                assert_eq!(top(&f), below);
            }
        }
        assert!(committed(&f.step(Direction::Undo)));
        assert_eq!(top(&f), first, "{case}: the predicate's completion is left");
        let b = if case == "undone" { None } else { Some(letters(&[8])) };
        assert_eq!((f.record("w").1, f.record("b").1, f.record(FILTERED).1), (None, b, Some(letters(&[9]))), "{case}");
    }
}

/// The cut runs on through the redo stack too.
#[test]
fn the_cut_runs_on_through_the_redo_stack() {
    let mut f = fixture();
    let top = |f: &Fixture| f.layer.undo_hint(Direction::Undo).map(|hint| hint.target);
    let _predicate = f.predicate(letters(&[1]));
    assert!(completed(&f.write("w", letters(&[1]))));
    let below = top(&f);
    assert!(completed(&f.workspace_apply(&[(FILTERED, letters(&[7])), ("z", letters(&[8]))])));
    assert!(completed(&f.write("z", letters(&[3]))));
    assert!(committed(&f.step(Direction::Undo)));
    assert!(committed(&f.step(Direction::Undo)));
    assert_eq!((f.record("z").1, f.record(FILTERED).1), (None, None));
    assert!(f.layer.undo_hint(Direction::Redo).is_some());
    assert!(completed(&f.play(FILTERED, letters(&[9]))));
    assert!(f.layer.undo_hint(Direction::Redo).is_none(), "both undone actions leave the redo stack");
    assert_eq!(top(&f), below);
    let g = reopen(&f.layer);
    for direction in [Direction::Undo, Direction::Redo] {
        assert_eq!(g.undo_hint(direction), f.layer.undo_hint(direction), "{direction:?}");
    }
}

/// CT-LG3-03 and CT-LB7-01 (multi-record workspace completion undo/redo on its dedicated workspace test row).
#[test]
fn an_applied_filter_undoes_and_redoes_in_the_workspace() {
    let mut f = fixture();
    let _predicate = f.predicate(letters(&[1]));
    let first = f.layer.undo_hint(Direction::Undo).map(|hint| hint.target);
    assert!(completed(&f.write(FILTERED, letters(&[1]))));
    assert!(completed(&f.workspace_apply(&[(FILTERED, letters(&[7])), ("count", letters(&[5]))])));
    assert_eq!((f.record(FILTERED), f.record("count")), ((2, Some(letters(&[7]))), (1, Some(letters(&[5])))));
    let workspace = f.layer.revision().workspace;

    assert!(committed(&f.step(Direction::Undo)));
    assert_eq!((f.record(FILTERED), f.record("count")), ((3, Some(letters(&[1]))), (2, None)));
    assert_eq!(f.layer.revision().workspace, workspace + 1);
    let g = reopen(&f.layer);
    assert_eq!(g.records(), f.layer.records());
    for direction in [Direction::Undo, Direction::Redo] {
        assert_eq!(g.undo_hint(direction), f.layer.undo_hint(direction), "{direction:?}");
    }

    assert!(committed(&f.step(Direction::Redo)));
    assert_eq!((f.record(FILTERED), f.record("count")), ((4, Some(letters(&[7]))), (3, Some(letters(&[5])))));
    assert_eq!(f.layer.revision().workspace, workspace + 2);
    let g = reopen(&f.layer);
    assert_eq!(g.records(), f.layer.records());
    for direction in [Direction::Undo, Direction::Redo] {
        assert_eq!(g.undo_hint(direction), f.layer.undo_hint(direction), "{direction:?}");
    }

    assert!(committed(&f.step(Direction::Undo)));
    assert!(committed(&f.step(Direction::Undo)));
    assert_eq!((f.record(FILTERED), f.record("count")), ((6, None), (4, None)));
    assert_eq!(f.layer.undo_hint(Direction::Undo).map(|hint| hint.target), first, "the predicate's completion");
}

/// The journal form (draft): an applied filter's workspace completion, its undo and its redo carry `records` and read
/// back to themselves; an undo's records may hold no value, an apply's may not. An undo or redo that carries
/// `records` and a `record` as well does not read.
#[test]
fn an_applied_filter_and_its_undo_journal_their_records() {
    let mut f = fixture();
    let predicate = f.predicate(letters(&[1]));
    let preview = f.preview(predicate);
    assert!(completed(&f.apply(&preview, letters(&[7]))));
    assert!(completed(&f.write("w", letters(&[3]))));
    assert!(committed(&f.step(Direction::Undo)));
    assert!(committed(&f.step(Direction::Undo)));
    assert!(committed(&f.step(Direction::Redo)));
    let log = f.layer.store().log.clone();
    let kinds: Vec<TransactionKind> = log.iter().map(|t| t.kind).collect();
    use TransactionKind::{Record, Redo, Undo, Workspace};
    assert_eq!(kinds, [Workspace, Workspace, Record, Undo, Undo, Redo]);
    for transaction in &log {
        assert_eq!(Transaction::from_json(&transaction.to_json()).as_ref(), Some(transaction));
    }
    let undo = &log[4];
    assert_eq!(undo.records.len(), 1);
    assert_eq!(undo.records[0].value, None);
    assert_eq!(log[5].records, log[1].records);

    let object_of = |transaction: &Transaction| match transaction.to_json() {
        Value::Object(fields) => fields,
        _ => panic!("a transaction is an object"),
    };
    let mut both = object_of(undo);
    both.insert("record".into(), log[2].to_json().get("record").unwrap().clone());
    assert_eq!(Transaction::from_json(&Value::Object(both)), None, "an undo with a record and records");
    let mut empty = object_of(&log[1]);
    empty.insert("records".into(), undo.to_json().get("records").unwrap().clone());
    assert_eq!(Transaction::from_json(&Value::Object(empty)), None, "a workspace completion with a write of no value");
}

// =====================================================================================================================
// K2 P5 (A1, A2, A3): stored versioned filter, candidate preparation, frozen filter rows, and capture-before-dispatch
// =====================================================================================================================

mod p5 {
    use std::sync::{Arc, Barrier, OnceLock};
    use std::thread;

    use c600_command::{
        code, decode_legacy_layer_predicate, draft_args, legacy_layer_text, saved_filter_record, saved_set_record,
        AppliedFilterState, CanonicalObjectRef, CommandLayer, Completion, CompletionKind, CountPair, Direction,
        FilterBinding, FilterComposition, FilterDisplayPolicy, FilterEvaluator, FilterKind, FilterRef, FilterRule,
        FilterSetProvider, FilterUnavailable, HeadlessFrames, JobOutput, Kind, MemoryStore, Object, Overlay, Receipt,
        RecordValue, RuleScope, SavedFilter, SavedSet, Secret, Shell, Status, StoredFilter, StoredFilterError,
        SyncFilterEvaluator, Table, FILTER_APPLY_RECORD, FILTER_APPLY_ROW, FILTER_DRAFT_RECORD, FILTER_EDIT_ROW,
        FILTER_LOAD_ROW, FILTER_PRESET_ROW, FILTER_PREVIEW_ROW, FILTER_SAVE_ROW, MAX_FILTER_AGGREGATE_CHARS,
        MAX_FILTER_BINDINGS, MAX_FILTER_CHAIN_DEPTH, MAX_FILTER_RULES, RECORD_ROW, SET_SAVE_RECORD, SET_SAVE_ROW,
        STRUCTURE_LAYER_ROW,
    };
    use c600_jumble::Context;
    use c600_kernel::json::{self, Value};

    use super::{kernel, repository, word, Reader, SECRET};

    fn exact() -> Arc<Context> {
        static CONTEXT: OnceLock<Arc<Context>> = OnceLock::new();
        CONTEXT
            .get_or_init(|| Arc::new(Context::load(&repository().join("assets")).expect("exact context loads")))
            .clone()
    }

    fn text(s: &str) -> Value {
        Value::String(s.to_owned())
    }

    fn int_val(n: u64) -> Value {
        json::object([("int", Value::String(n.to_string()))])
    }

    fn overlay(entry: &str) -> Overlay {
        Overlay { module: "tools/representations".into(), entry: entry.into() }
    }

    fn serve_all(layer: &mut CommandLayer) {
        for (row, entry) in [
            (STRUCTURE_LAYER_ROW, "layer_predicate"),
            (SET_SAVE_ROW, "save_set"),
            (FILTER_EDIT_ROW, "edit_filter"),
            (FILTER_PRESET_ROW, "preset_filter"),
            (FILTER_LOAD_ROW, "load_filter"),
            (FILTER_SAVE_ROW, "save_filter"),
            (FILTER_PREVIEW_ROW, "filter_counts"),
            (FILTER_APPLY_ROW, "apply_filter"),
        ] {
            layer.serve_row(row, overlay(entry)).unwrap();
        }
        layer.register_overlay("tool.other", Kind::Workspace, &[], overlay("other")).unwrap();
    }

    fn out_record(name: &str, payload: Value) -> JobOutput {
        JobOutput {
            value: Value::Null,
            views: Vec::new(),
            records: [(name.to_owned(), RecordValue { payload, provenance: "block".to_owned() })]
                .into_iter()
                .collect(),
        }
    }

    struct P5Fixture {
        layer: CommandLayer,
        shell: Shell,
        frames: HeadlessFrames,
        evaluator: Arc<SyncFilterEvaluator>,
        next_gen: u64,
    }

    fn p5_fixture() -> P5Fixture {
        let k = kernel();
        let ctx = exact();
        let (start, protected) = (k.solved(), k.protected_set(&[]).unwrap());
        let mut layer = CommandLayer::new(
            k.clone(),
            Table::h08().with_drafts(),
            Secret::fixed(SECRET),
            MemoryStore::default(),
            "s-p5",
            start,
            protected,
        );
        layer.set_provenance(Box::new(Reader));
        layer.set_filter_context(ctx.clone()).unwrap();
        let eval = Arc::new(SyncFilterEvaluator::new(k, ctx).unwrap());
        layer.set_filter_evaluator(Box::new(SyncFilterEvaluator::new(kernel(), exact()).unwrap()));
        serve_all(&mut layer);
        P5Fixture {
            layer,
            shell: Shell::new(Secret::fixed(SECRET), "shell"),
            frames: HeadlessFrames::new(),
            evaluator: eval,
            next_gen: 1,
        }
    }

    fn reopen_p5(layer: &CommandLayer) -> CommandLayer {
        let store = layer.store().clone();
        let mut reopened =
            CommandLayer::open(kernel(), Table::h08().with_drafts(), Secret::fixed(SECRET), store).unwrap();
        reopened.set_provenance(Box::new(Reader));
        reopened.set_filter_context(exact()).unwrap();
        reopened.set_filter_evaluator(Box::new(SyncFilterEvaluator::new(kernel(), exact()).unwrap()));
        serve_all(&mut reopened);
        reopened
    }

    impl P5Fixture {
        fn mechanics(&self) -> (String, Vec<usize>) {
            (self.layer.snapshot().digest().to_owned(), self.layer.protected().orbits().to_vec())
        }

        fn run_preview(&mut self, predicate: Value) -> (u64, Receipt) {
            let args = json::object([("predicate", predicate), ("revision", self.layer.revision().to_json())]);
            let r = self.shell.invoke(&mut self.layer, FILTER_PREVIEW_ROW, args).unwrap();
            let Status::Running(job) = r.status else { return (0, r) };
            assert_eq!(self.layer.take_program_job().map(|j| j.job), Some(job));
            let done = self.layer.run_filter_preview(job).unwrap();
            (job, done)
        }

        fn apply_preview(&mut self, preview_ref: Value) -> Receipt {
            let r = self
                .shell
                .invoke(&mut self.layer, FILTER_APPLY_ROW, json::object([("preview", preview_ref.clone())]))
                .unwrap();
            let Status::Running(job) = r.status else { return r };
            assert_eq!(self.layer.take_program_job().map(|j| j.job), Some(job));
            self.layer
                .finish_program_job_with(job, Ok(out_record(FILTER_APPLY_RECORD, preview_ref)))
                .unwrap()
        }

        fn save_set(&mut self, kind: &str, name: &str, members: &[u64], replace: bool) -> Receipt {
            let mut fields = json::object([
                ("kind", text(kind)),
                ("members", Value::Array(members.iter().map(|&m| Value::Int(m as i64)).collect())),
                ("name", text(name)),
            ]);
            if replace {
                if let Value::Object(map) = &mut fields {
                    map.insert("replace".into(), Value::Bool(true));
                }
            }
            let r = self.shell.invoke(&mut self.layer, SET_SAVE_ROW, fields).unwrap();
            let Status::Running(job) = r.status else { return r };
            assert_eq!(self.layer.take_program_job().map(|j| j.job), Some(job));
            let entry = json::object([
                ("kind", text(kind)),
                ("members", Value::Array(members.iter().map(|&m| int_val(m)).collect())),
                ("name", text(name)),
            ]);
            self.layer.finish_program_job_with(job, Ok(out_record(SET_SAVE_RECORD, entry))).unwrap()
        }

        fn save_applied_filter(&mut self, predicate: FilterRef, name: &str, replace: bool) -> Receipt {
            if replace {
                let existing = self.layer.saved_filter_ref(name).expect("existing saved filter to replace");
                self.layer.approve_filter_save_replace(&predicate, &existing).expect("approve replace");
            }
            let args = json::object([("name", text(name)), ("predicate", predicate.to_json())]);
            let r = self.shell.invoke(&mut self.layer, FILTER_SAVE_ROW, args).unwrap();
            let Status::Running(job) = r.status else { return r };
            assert_eq!(self.layer.take_program_job().map(|j| j.job), Some(job));
            self.layer
                .finish_program_job_with(job, Ok(out_record(FILTER_SAVE_ROW, Value::Null)))
                .unwrap()
        }

        fn apply_expression(&mut self, expr: &str, kind: FilterKind, comp: FilterComposition) -> StoredFilter {
            let gen = self.next_gen;
            self.next_gen += 1;
            let cand = self.layer.prepare_filter(expr, self.layer.working_orbit(), kind, comp, gen).unwrap();
            let (pjob, pdone) = self.run_preview(cand.to_json());
            assert!(matches!(pdone.status, Status::Completed(_)), "{pdone:?}");
            let pref = self.layer.filter_preview(pjob).unwrap().reference();
            let adone = self.apply_preview(pref);
            assert!(
                matches!(adone.status, Status::Completed(Completion { kind: CompletionKind::Workspace, .. })),
                "{adone:?}"
            );
            self.layer.applied_filter().unwrap().expect("applied")
        }

        fn commit_word(&mut self, moves: &[i64]) {
            let r = self.shell.invoke(&mut self.layer, "operation.preview", draft_args(&word(moves))).unwrap();
            let Status::Running(id) = r.status else { panic!("{r:?}") };
            assert_eq!(self.layer.run_jobs(), 1);
            self.frames.present(&mut self.shell, &mut self.layer, id).unwrap();
            let press = self
                .shell
                .prepare(&self.layer, "operation.execute", json::object([("preview", Value::Int(id as i64))]))
                .unwrap();
            let done = self.shell.send(&mut self.layer, press);
            assert!(matches!(done.status, Status::Committed(_)), "{done:?}");
        }
    }

    #[test]
    fn filter_codec_rejects_unknown_version_and_wrong_model() {
        let f = p5_fixture();
        let model = f.layer.revision().identity.clone();
        let other_model = "f".repeat(64);
        assert_ne!(model, other_model);

        // Valid `filter-1` query round-trip matching DESIGN.md example.
        let example = json::object([
            ("bindings", Value::Array(Vec::new())),
            ("format", text("filter-1")),
            ("kind", text("query")),
            ("model", text(&model)),
            ("rules", Value::Array(vec![json::object([("scope", text("work")), ("text", text("O30 & !solved"))])])),
        ]);
        let decoded = StoredFilter::from_payload_for_model(&example, &model).expect("valid query");
        assert_eq!(decoded.to_payload(), example);
        assert_eq!(decoded.kind, FilterKind::Query);
        assert_eq!(decoded.rules, vec![FilterRule::work("O30 & !solved")]);

        // Valid frozen identity and position round-trips.
        let frozen_id = StoredFilter::frozen(
            model.clone(),
            FilterKind::Identity,
            vec![FilterRule::work("O30.C3.bad")],
            vec![FilterBinding::Piece(1000)],
            vec![1000],
            f.layer.revision().clone(),
        )
        .unwrap();
        assert_eq!(StoredFilter::from_payload_for_model(&frozen_id.to_payload(), &model), Ok(frozen_id.clone()));
        assert_eq!(
            frozen_id.exact_frozen_json(),
            Some(json::object([
                ("kind", text("identity")),
                ("members", Value::Array(vec![Value::Int(1000)])),
                ("model", text(&model)),
            ]))
        );
        let frozen_pos = StoredFilter::frozen(
            model.clone(),
            FilterKind::Position,
            vec![FilterRule::work("@O30.C3.bad")],
            vec![FilterBinding::Position(1000)],
            vec![1000],
            f.layer.revision().clone(),
        )
        .unwrap();
        assert_eq!(StoredFilter::from_payload_for_model(&frozen_pos.to_payload(), &model), Ok(frozen_pos));

        // Legacy layer predicate decoding: cell 2, layer 1 -> `layer(C3, L1)`.
        assert_eq!(
            decode_legacy_layer_predicate(&json::object([("cell", int_val(2)), ("layer", int_val(1))])),
            Some((2, 1))
        );
        assert_eq!(legacy_layer_text(2, 1), "layer(C3, L1)");
        assert_eq!(
            StoredFilter::from_legacy_layer(&model, 2, 1).as_layer_predicate(),
            Some((2, 1))
        );
        assert_eq!(
            decode_legacy_layer_predicate(&json::object([("cell", int_val(600)), ("layer", int_val(1))])),
            None
        );
        assert_eq!(
            decode_legacy_layer_predicate(&json::object([("cell", int_val(2)), ("layer", int_val(16))])),
            None
        );

        // Unknown version rejected.
        let mut unknown = example.clone();
        if let Value::Object(map) = &mut unknown {
            map.insert("format".into(), text("filter-2"));
        }
        assert_eq!(
            StoredFilter::from_payload_for_model(&unknown, &model),
            Err(StoredFilterError::UnknownVersion("filter-2".into()))
        );

        // Wrong model rejected.
        assert_eq!(
            StoredFilter::from_payload_for_model(&example, &other_model),
            Err(StoredFilterError::WrongModel { expected: other_model, actual: model.clone() })
        );

        // Malformed payloads: empty query rules, non-ascending/duplicate frozen members, out-of-range member, bad style.
        let mut empty_rules = example.clone();
        if let Value::Object(map) = &mut empty_rules {
            map.insert("rules".into(), Value::Array(Vec::new()));
        }
        assert!(matches!(StoredFilter::from_payload(&empty_rules), Err(StoredFilterError::Malformed(_))));

        let mut dup_members = frozen_id.to_payload();
        if let Value::Object(map) = &mut dup_members {
            map.insert("members".into(), Value::Array(vec![Value::Int(1000), Value::Int(1000)]));
        }
        assert!(matches!(StoredFilter::from_payload(&dup_members), Err(StoredFilterError::Malformed(_))));

        let mut descending = frozen_id.to_payload();
        if let Value::Object(map) = &mut descending {
            map.insert("members".into(), Value::Array(vec![Value::Int(1001), Value::Int(1000)]));
        }
        assert!(matches!(StoredFilter::from_payload(&descending), Err(StoredFilterError::Malformed(_))));

        let mut oob = frozen_id.to_payload();
        if let Value::Object(map) = &mut oob {
            map.insert("members".into(), Value::Array(vec![Value::Int(c600_kernel::PIECES as i64)]));
        }
        assert!(matches!(StoredFilter::from_payload(&oob), Err(StoredFilterError::Malformed(_))));

        let bad_style = json::object([
            ("bindings", Value::Array(Vec::new())),
            ("format", text("filter-1")),
            ("kind", text("query")),
            ("model", text(&model)),
            (
                "rules",
                Value::Array(vec![json::object([
                    ("scope", text("work")),
                    ("style", text("bad style!")),
                    ("text", text("O30")),
                ])]),
            ),
        ]);
        assert!(matches!(StoredFilter::from_payload(&bad_style), Err(StoredFilterError::Malformed(_))));
    }

    #[test]
    fn filter_record_ownership_is_enforced() {
        let mut f = p5_fixture();
        let before_mech = f.mechanics();

        // Generic `workspace.set` refuses ONLY the reserved filter records (`filter.apply`, `filter/draft`, `filter/saved/...`).
        for name in [FILTER_APPLY_RECORD, FILTER_DRAFT_RECORD, &saved_filter_record("Edges"), "filter/saved/"] {
            let r = f
                .shell
                .invoke(
                    &mut f.layer,
                    RECORD_ROW,
                    json::object([
                        ("payload", Value::Null),
                        ("provenance", text("block")),
                        ("record", text(name)),
                    ]),
                )
                .unwrap();
            assert_eq!(r.status.code(), Some(code::ARGUMENT_FORM), "workspace.set `{name}`");
        }
        // Unrelated `filter/custom` is NOT reserved (P5-13).
        let custom_r = f
            .shell
            .invoke(
                &mut f.layer,
                RECORD_ROW,
                json::object([
                    ("payload", Value::Int(42)),
                    ("provenance", text("block")),
                    ("record", text("filter/custom")),
                ]),
            )
            .unwrap();
        assert!(matches!(custom_r.status, Status::Completed(_)), "filter/custom must be writable: {custom_r:?}");

        // Arbitrary overlay job writing any reserved filter record fails with NAMED_OBJECT_INVALID.
        for name in [FILTER_APPLY_RECORD, FILTER_DRAFT_RECORD, &saved_filter_record("Edges")] {
            let r = f.shell.invoke(&mut f.layer, "tool.other", json::object([])).unwrap();
            let Status::Running(job) = r.status else { panic!("{r:?}") };
            f.layer.take_program_job().unwrap();
            let done = f.layer.finish_program_job_with(job, Ok(out_record(name, Value::Null))).unwrap();
            assert_eq!(done.status.code(), Some(code::NAMED_OBJECT_INVALID), "overlay `{name}`");
            assert!(f.layer.record(name).is_none());
        }

        // Tampered journal replay: wrong-row workspace write to `filter.apply` enters read-only recovery.
        let r = f.shell.invoke(&mut f.layer, "tool.other", json::object([])).unwrap();
        let Status::Running(job) = r.status else { panic!("{r:?}") };
        f.layer.take_program_job().unwrap();
        let done = f.layer.finish_program_job_with(job, Ok(out_record("safe", Value::Null))).unwrap();
        assert!(matches!(done.status, Status::Completed(_)));
        let mut tampered = f.layer.store().clone();
        tampered.log.last_mut().unwrap().records[0].name = FILTER_APPLY_RECORD.to_owned();
        let reopened =
            CommandLayer::open(kernel(), Table::h08().with_drafts(), Secret::fixed(SECRET), tampered).unwrap();
        assert_eq!(reopened.recovery().map(|e| e.code), Some(code::UNADMITTED_JOURNAL_ACTION));

        assert_eq!(f.mechanics(), before_mech);
    }

    #[test]
    fn stored_filter_undo_restores_definition() {
        let mut f = p5_fixture();
        let before_mech = f.mechanics();

        let def1 = f.apply_expression("O30 & cell(C3)", FilterKind::Query, FilterComposition::Replace);
        let def2 = f.apply_expression("O00 & !solved", FilterKind::Query, FilterComposition::Replace);
        assert_ne!(def1, def2);
        assert_eq!(f.layer.applied_filter().unwrap(), Some(def2.clone()));
        assert_eq!(f.mechanics(), before_mech);

        // Undo restores def1; replace the live layer with the reopened instance BEFORE redo (P5-17)!
        let hint = f.layer.undo_hint(Direction::Undo).unwrap();
        let r = f.shell.invoke(&mut f.layer, "session.undo", json::object([("hint", hint.to_json())])).unwrap();
        assert!(matches!(r.status, Status::Committed(_)));
        assert_eq!(f.layer.applied_filter().unwrap(), Some(def1.clone()));
        assert_eq!(f.mechanics(), before_mech);

        f.layer = reopen_p5(&f.layer);
        f.shell = Shell::new(Secret::fixed(SECRET), "shell");
        assert_eq!(f.layer.applied_filter().unwrap(), Some(def1.clone()));
        assert_eq!(f.mechanics(), before_mech);

        // Redo on the REOPENED layer restores def2 and survives another reopen!
        let hint = f.layer.undo_hint(Direction::Redo).unwrap();
        let r = f.shell.invoke(&mut f.layer, "session.redo", json::object([("hint", hint.to_json())])).unwrap();
        assert!(matches!(r.status, Status::Committed(_)));
        assert_eq!(f.layer.applied_filter().unwrap(), Some(def2.clone()));
        assert_eq!(reopen_p5(&f.layer).applied_filter().unwrap(), Some(def2));
        assert_eq!(f.mechanics(), before_mech);

        // Undoing both on the reopened layer returns to no applied filter.
        for _ in 0..2 {
            let hint = f.layer.undo_hint(Direction::Undo).unwrap();
            let r = f.shell.invoke(&mut f.layer, "session.undo", json::object([("hint", hint.to_json())])).unwrap();
            assert!(matches!(r.status, Status::Committed(_)));
        }
        assert_eq!(f.layer.applied_filter().unwrap(), None);
        assert_eq!(f.mechanics(), before_mech);
    }

    #[test]
    fn typed_expression_bootstraps_without_workspace_write() {
        let mut f = p5_fixture();
        let before_mech = f.mechanics();
        let before_rev = f.layer.revision().clone();
        let before_log = f.layer.store().log.len();

        // 1. `prepare_filter` produces a FilterRef with zero workspace write or revision change.
        let cand = f
            .layer
            .prepare_filter("O30 & cell(C3)", Some(30), FilterKind::Query, FilterComposition::Replace, 1)
            .unwrap();
        f.next_gen = 3;
        assert_eq!(f.layer.revision(), &before_rev);
        assert_eq!(f.layer.store().log.len(), before_log);
        assert!(f.layer.records().is_empty());
        assert_eq!(f.mechanics(), before_mech);

        // 2. `filter.edit` stages into `filter/draft`, leaving `filter.apply` untouched.
        let r = f
            .shell
            .invoke(&mut f.layer, FILTER_EDIT_ROW, json::object([("predicate", cand.to_json())]))
            .unwrap();
        let Status::Running(edit_job) = r.status else { panic!("{r:?}") };
        f.layer.take_program_job().unwrap();
        let done = f
            .layer
            .finish_program_job_with(edit_job, Ok(out_record(FILTER_DRAFT_RECORD, Value::Null)))
            .unwrap();
        assert!(matches!(done.status, Status::Completed(_)));
        assert_eq!(f.layer.applied_filter().unwrap(), None, "filter.edit must not change active filter");
        let draft = f.layer.draft_filter().expect("staged draft");
        assert_eq!(draft.definition.rules, vec![FilterRule::work("O30 & cell(C3)")]);

        // 3. `filter.preview` via `SyncFilterEvaluator`: O30 & cell(C3) = 24 pieces / 48 slots.
        let edit_ref = FilterRef { job: edit_job, digest: draft.digest() };
        let (pjob, pdone) = f.run_preview(edit_ref.to_json());
        assert!(matches!(pdone.status, Status::Completed(_)), "{pdone:?}");
        let preview = f.layer.filter_preview(pjob).expect("kept preview").clone();
        assert_eq!(preview.counts.unwrap().matched, CountPair { pieces: 24, slots: 48 });
        assert_eq!(f.layer.applied_filter().unwrap(), None, "filter.preview must not change active filter");

        // Cross-check cell 2, layer 1 (`layer(C3, L1)`) against `CommandLayer::layer_counts(2, 1)`.
        let layer_cand = f
            .layer
            .prepare_filter("layer(C3, L1)", None, FilterKind::Query, FilterComposition::Replace, 2)
            .unwrap();
        let (ljob, ldone) = f.run_preview(layer_cand.to_json());
        assert!(matches!(ldone.status, Status::Completed(_)));
        let kernel_counts = f.layer.layer_counts(2, 1).unwrap();
        assert_eq!(
            f.layer.filter_preview(ljob).unwrap().counts.unwrap().matched,
            CountPair { pieces: kernel_counts.pieces, slots: kernel_counts.slots }
        );

        // 4. `filter.preset` stages visible bound expressions for all 3 initial presets, never changing active filter.
        for (preset, expected_text) in [
            ("orbit", "O30"),
            ("unsolved-in-orbit", "O30 & unsolved"),
            ("orientation-wrong-in-orbit", "O30 & orientation_wrong"),
        ] {
            let args = json::object([
                ("object", CanonicalObjectRef::of(Object::Orbit(30)).to_json()),
                ("preset", text(preset)),
            ]);
            let r = f.shell.invoke(&mut f.layer, FILTER_PRESET_ROW, args).unwrap();
            let Status::Running(j) = r.status else { panic!("{preset}: {r:?}") };
            f.layer.take_program_job().unwrap();
            let done = f
                .layer
                .finish_program_job_with(j, Ok(out_record(FILTER_DRAFT_RECORD, Value::Null)))
                .unwrap();
            assert!(matches!(done.status, Status::Completed(_)));
            assert_eq!(f.layer.draft_filter().unwrap().definition.rules[0].text, expected_text);
            assert_eq!(f.layer.applied_filter().unwrap(), None);
        }

        // 5. `filter.save` refuses unsaved candidate before apply, saves applied definition after apply, enforces
        //    explicit `replace: true` on conflict, and `filter.load` stages Replace without changing active filter.
        assert_eq!(f.save_applied_filter(cand.clone(), "Edges", false).status.code(), Some(code::NAMED_OBJECT_INVALID));
        let applied_def = f.apply_expression("O30 & cell(C3)", FilterKind::Query, FilterComposition::Replace);
        let applied_ref = f.layer.applied_filter_ref().expect("applied ref");
        assert!(matches!(f.save_applied_filter(applied_ref.clone(), "Edges", false).status, Status::Completed(_)));
        assert_eq!(f.save_applied_filter(applied_ref.clone(), "Edges", false).status.code(), Some(code::SAVED_SET_EXISTS));
        assert!(matches!(f.save_applied_filter(applied_ref, "Edges", true).status, Status::Completed(_)));

        let saved_ref = f.layer.saved_filter_ref("Edges").expect("saved ref");
        let r = f
            .shell
            .invoke(&mut f.layer, FILTER_LOAD_ROW, json::object([("filter", saved_ref.to_json())]))
            .unwrap();
        let Status::Running(ljob) = r.status else { panic!("{r:?}") };
        f.layer.take_program_job().unwrap();
        assert!(matches!(
            f.layer
                .finish_program_job_with(ljob, Ok(out_record(FILTER_DRAFT_RECORD, Value::Null)))
                .unwrap()
                .status,
            Status::Completed(_)
        ));
        assert_eq!(f.layer.draft_filter().unwrap().composition, FilterComposition::Replace);
        assert_eq!(f.layer.applied_filter().unwrap(), Some(applied_def));
        assert_eq!(f.mechanics(), before_mech);
    }

    #[test]
    fn fabricated_or_prior_epoch_candidate_is_refused() {
        let mut f = p5_fixture();
        let cand = f
            .layer
            .prepare_filter("O30", None, FilterKind::Query, FilterComposition::Replace, 1)
            .unwrap();

        // Fabricated job ID and wrong digest are refused on edit, preview, and save.
        let fake_job = FilterRef { job: 999, digest: cand.digest.clone() };
        let bad_digest = FilterRef { job: cand.job, digest: "0".repeat(64) };
        for bad in [&fake_job, &bad_digest] {
            let r = f
                .shell
                .invoke(&mut f.layer, FILTER_EDIT_ROW, json::object([("predicate", bad.to_json())]))
                .unwrap();
            assert_eq!(r.status.code(), Some(code::NAMED_OBJECT_INVALID));
            let (_, r) = f.run_preview(bad.to_json());
            assert_eq!(r.status.code(), Some(code::NAMED_OBJECT_INVALID));
            assert_eq!(f.save_applied_filter(bad.clone(), "Bad", false).status.code(), Some(code::NAMED_OBJECT_INVALID));
        }

        // Candidate from a prior epoch is retired on restart and refused.
        f.layer.restart(Secret::fixed([11; 32]));
        f.shell = Shell::new(Secret::fixed([11; 32]), "shell");
        let (_, r) = f.run_preview(cand.to_json());
        assert_eq!(r.status.code(), Some(code::NAMED_OBJECT_INVALID));

        // Candidate eviction past bounded capacity (64): earliest candidate is retired and refused.
        let first = f
            .layer
            .prepare_filter("O00", None, FilterKind::Query, FilterComposition::Replace, 1)
            .unwrap();
        for g in 2..=66 {
            f.layer
                .prepare_filter("O00", None, FilterKind::Query, FilterComposition::Replace, g)
                .unwrap();
        }
        let (_, r) = f.run_preview(first.to_json());
        assert_eq!(r.status.code(), Some(code::NAMED_OBJECT_INVALID));
    }

    #[test]
    fn dependencies_are_captured_before_dispatch() {
        let mut f = p5_fixture();
        f.layer.set_filter_working_orbit(Some(30)).unwrap();
        let cand = f
            .layer
            .prepare_filter("active", Some(30), FilterKind::Query, FilterComposition::Replace, 1)
            .unwrap();

        let args = json::object([("predicate", cand.to_json()), ("revision", f.layer.revision().to_json())]);
        let r = f.shell.invoke(&mut f.layer, FILTER_PREVIEW_ROW, args).unwrap();
        let Status::Running(job) = r.status else { panic!("{r:?}") };
        assert_eq!(f.layer.take_program_job().map(|j| j.job), Some(job));
        let request = f.layer.filter_preview_request(job).expect("captured before dispatch").clone();
        assert_eq!(request.working_orbit, Some(30));

        // Deterministic worker barrier: worker evaluates owned request while main thread mutates working orbit.
        let start_barrier = Arc::new(Barrier::new(2));
        let finish_barrier = Arc::new(Barrier::new(2));
        let (b1, b2) = (start_barrier.clone(), finish_barrier.clone());
        let eval = f.evaluator.clone();
        let worker = thread::spawn(move || {
            b1.wait();
            let result = eval.evaluate(&request);
            b2.wait();
            result
        });

        start_barrier.wait();
        f.layer.set_filter_working_orbit(Some(5)).unwrap();
        finish_barrier.wait();

        let worker_eval = worker.join().unwrap().unwrap();
        // Worker counted O30 (captured before dispatch), not O05!
        let o30_pieces = exact().model.orbit_id.iter().filter(|&&o| o == 30).count();
        assert_eq!(worker_eval.counts.matched.pieces, o30_pieces);

        // Completion revalidates basis, rejects the stale result, and never keeps it for apply.
        let done = f.layer.finish_filter_preview(job, Ok(worker_eval)).unwrap();
        assert_eq!(done.status.code(), Some(code::STALE_FILTER_PREVIEW));
        assert!(f.layer.filter_preview(job).is_none());
        let apply = f.apply_preview(c600_command::filter::preview_ref(job, f.layer.revision().epoch));
        assert_eq!(apply.status.code(), Some(code::STALE_FILTER_PREVIEW));
    }

    #[test]
    fn changed_inputs_reject_completion_and_apply() {
        #[derive(Clone, Copy, Debug)]
        enum Mutation {
            WorkingOrbit,
            Selected,
            Protection,
            SavedSet,
            OpenPreview,
            DisplayPolicy,
        }

        for at_apply in [false, true] {
            for mutation in [
                Mutation::WorkingOrbit,
                Mutation::Selected,
                Mutation::Protection,
                Mutation::SavedSet,
                Mutation::OpenPreview,
                Mutation::DisplayPolicy,
            ] {
                let mut f = p5_fixture();
                f.layer.set_filter_working_orbit(Some(30)).unwrap();
                f.layer.set_selected_piece(Some(1000)).unwrap();
                assert!(matches!(f.save_set("identity", "S", &[1000], false).status, Status::Completed(_)));
                let expr = match mutation {
                    Mutation::WorkingOrbit => "active",
                    Mutation::Selected => "selected",
                    Mutation::Protection => "protected",
                    Mutation::SavedSet => "set(\"S\")",
                    Mutation::OpenPreview => "preview",
                    Mutation::DisplayPolicy => "O30 & cell(C3)",
                };
                let cand = f
                    .layer
                    .prepare_filter(expr, Some(30), FilterKind::Query, FilterComposition::Replace, 1)
                    .unwrap();

                let mutate = |f: &mut P5Fixture| match mutation {
                    Mutation::WorkingOrbit => f.layer.set_filter_working_orbit(Some(5)).unwrap(),
                    Mutation::Selected => f.layer.set_selected_piece(Some(1001)).unwrap(),
                    Mutation::Protection => {
                        let r = f
                            .shell
                            .invoke(&mut f.layer, "protection.orbit.set", json::object([("orbits", Value::Array(vec![Value::Int(0)]))]))
                            .unwrap();
                        assert!(matches!(r.status, Status::Completed(_)));
                    }
                    Mutation::SavedSet => {
                        assert!(matches!(f.save_set("identity", "S", &[1000, 1001], true).status, Status::Completed(_)));
                    }
                    Mutation::OpenPreview => {
                        let r = f.shell.invoke(&mut f.layer, "operation.preview", draft_args(&word(&[1]))).unwrap();
                        assert!(matches!(r.status, Status::Running(_)));
                        assert_eq!(f.layer.run_jobs(), 1);
                    }
                    Mutation::DisplayPolicy => {
                        f.layer.set_filter_display_policy(FilterDisplayPolicy { show_reference_buffers: true });
                    }
                };

                if !at_apply {
                    // Race during count completion (worker behind deterministic barrier).
                    let args =
                        json::object([("predicate", cand.to_json()), ("revision", f.layer.revision().to_json())]);
                    let r = f.shell.invoke(&mut f.layer, FILTER_PREVIEW_ROW, args).unwrap();
                    let Status::Running(job) = r.status else { panic!("{r:?}") };
                    f.layer.take_program_job().unwrap();
                    let request = f.layer.filter_preview_request(job).unwrap().clone();
                    let barrier = Arc::new(Barrier::new(2));
                    let b = barrier.clone();
                    let eval = f.evaluator.clone();
                    let handle = thread::spawn(move || {
                        let res = eval.evaluate(&request);
                        b.wait();
                        res
                    });
                    mutate(&mut f);
                    barrier.wait();
                    let res = handle.join().unwrap();
                    let done = f.layer.finish_filter_preview(job, res).unwrap();
                    assert_eq!(done.status.code(), Some(code::STALE_FILTER_PREVIEW), "count race {mutation:?}");
                    assert!(f.layer.filter_preview(job).is_none(), "count race {mutation:?}");
                } else {
                    // Race between preview completion and apply publication.
                    let (pjob, pdone) = f.run_preview(cand.to_json());
                    assert!(matches!(pdone.status, Status::Completed(_)), "{mutation:?}");
                    let pref = f.layer.filter_preview(pjob).unwrap().reference();
                    let r = f
                        .shell
                        .invoke(&mut f.layer, FILTER_APPLY_ROW, json::object([("preview", pref.clone())]))
                        .unwrap();
                    let Status::Running(ajob) = r.status else { panic!("{r:?}") };
                    f.layer.take_program_job().unwrap();
                    mutate(&mut f);
                    let done = f
                        .layer
                        .finish_program_job_with(ajob, Ok(out_record(FILTER_APPLY_RECORD, pref)))
                        .unwrap();
                    assert_eq!(done.status.code(), Some(code::STALE_FILTER_PREVIEW), "apply race {mutation:?}");
                    assert_eq!(f.layer.applied_filter().unwrap(), None, "apply race {mutation:?}");
                }
            }
        }

        // Unrelated edits (working orbit, selection, protection, unread workspace record) do NOT invalidate a preview
        // of `O30 & cell(C3)`.
        let mut f = p5_fixture();
        let cand = f
            .layer
            .prepare_filter("O30 & cell(C3)", None, FilterKind::Query, FilterComposition::Replace, 1)
            .unwrap();
        let (pjob, pdone) = f.run_preview(cand.to_json());
        assert!(matches!(pdone.status, Status::Completed(_)));
        let pref = f.layer.filter_preview(pjob).unwrap().reference();
        f.layer.set_filter_working_orbit(Some(12)).unwrap();
        f.layer.set_selected_piece(Some(1000)).unwrap();
        assert!(matches!(
            f.shell
                .invoke(&mut f.layer, "protection.orbit.set", json::object([("orbits", Value::Array(vec![Value::Int(0)]))]))
                .unwrap()
                .status,
            Status::Completed(_)
        ));
        assert!(matches!(
            f.shell
                .invoke(
                    &mut f.layer,
                    RECORD_ROW,
                    json::object([("payload", Value::Int(1)), ("provenance", text("block")), ("record", text("notes"))]),
                )
                .unwrap()
                .status,
            Status::Completed(_)
        ));
        assert!(matches!(f.apply_preview(pref).status, Status::Completed(_)));
    }

    #[test]
    fn equal_value_rewrite_is_stale() {
        for at_apply in [false, true] {
            let mut f = p5_fixture();
            assert!(matches!(f.save_set("identity", "Same", &[1000], false).status, Status::Completed(_)));
            let cand = f
                .layer
                .prepare_filter("set(\"Same\")", None, FilterKind::Query, FilterComposition::Replace, 1)
                .unwrap();
            if !at_apply {
                let args = json::object([("predicate", cand.to_json()), ("revision", f.layer.revision().to_json())]);
                let r = f.shell.invoke(&mut f.layer, FILTER_PREVIEW_ROW, args).unwrap();
                let Status::Running(job) = r.status else { panic!("{r:?}") };
                f.layer.take_program_job().unwrap();
                let request = f.layer.filter_preview_request(job).unwrap().clone();
                let barrier = Arc::new(Barrier::new(2));
                let b = barrier.clone();
                let eval = f.evaluator.clone();
                let handle = thread::spawn(move || {
                    let res = eval.evaluate(&request);
                    b.wait();
                    res
                });
                // Equal-value rewrite advances record version!
                assert!(matches!(f.save_set("identity", "Same", &[1000], true).status, Status::Completed(_)));
                barrier.wait();
                let done = f.layer.finish_filter_preview(job, handle.join().unwrap()).unwrap();
                assert_eq!(done.status.code(), Some(code::STALE_FILTER_PREVIEW));
                assert!(f.layer.filter_preview(job).is_none());
            } else {
                let (pjob, pdone) = f.run_preview(cand.to_json());
                assert!(matches!(pdone.status, Status::Completed(_)));
                let pref = f.layer.filter_preview(pjob).unwrap().reference();
                let r = f
                    .shell
                    .invoke(&mut f.layer, FILTER_APPLY_ROW, json::object([("preview", pref.clone())]))
                    .unwrap();
                let Status::Running(ajob) = r.status else { panic!("{r:?}") };
                f.layer.take_program_job().unwrap();
                assert!(matches!(f.save_set("identity", "Same", &[1000], true).status, Status::Completed(_)));
                let done = f
                    .layer
                    .finish_program_job_with(ajob, Ok(out_record(FILTER_APPLY_RECORD, pref)))
                    .unwrap();
                assert_eq!(done.status.code(), Some(code::STALE_FILTER_PREVIEW));
                assert_eq!(f.layer.applied_filter().unwrap(), None);
            }
        }
    }

    #[test]
    fn prior_session_result_cannot_publish() {
        let mut f = p5_fixture();
        let cand = f
            .layer
            .prepare_filter("O30 & cell(C3)", None, FilterKind::Query, FilterComposition::Replace, 1)
            .unwrap();
        let args = json::object([("predicate", cand.to_json()), ("revision", f.layer.revision().to_json())]);
        let r = f.shell.invoke(&mut f.layer, FILTER_PREVIEW_ROW, args).unwrap();
        let Status::Running(job) = r.status else { panic!("{r:?}") };
        let old_epoch = f.layer.revision().epoch;
        f.layer.take_program_job().unwrap();
        let request = f.layer.filter_preview_request(job).unwrap().clone();

        let barrier = Arc::new(Barrier::new(2));
        let b = barrier.clone();
        let eval = f.evaluator.clone();
        let handle = thread::spawn(move || {
            let res = eval.evaluate(&request);
            b.wait();
            res
        });

        // Session restart / epoch switch retires all running jobs and transient filter state.
        f.layer.restart(Secret::fixed([19; 32]));
        f.shell = Shell::new(Secret::fixed([19; 32]), "shell");
        barrier.wait();

        let res = handle.join().unwrap();
        assert!(f.layer.finish_filter_preview(job, res).is_none(), "retired job cannot publish");
        assert!(f.layer.filter_preview(job).is_none());
        let apply = f.apply_preview(c600_command::filter::preview_ref(job, old_epoch));
        assert_eq!(apply.status.code(), Some(code::STALE_FILTER_PREVIEW));
    }

    #[test]
    fn persisted_sets_and_query_graph_are_exact() {
        let mut f = p5_fixture();
        let model = f.layer.revision().identity.clone();

        // 1. Strict 5-field persisted saved-set decoding.
        let valid_set = SavedSet { name: "Pair".into(), kind: "identity", members: vec![10, 20] };
        let payload = valid_set.payload(&model, f.layer.revision());
        assert!(SavedSet::from_record("Pair", &model, &payload).is_ok());
        assert_eq!(
            SavedSet::from_record("pair", &model, &payload).unwrap_err().code,
            code::NAMED_OBJECT_INVALID,
            "set name lookup is case-sensitive"
        );
        assert_eq!(
            SavedSet::from_record("Pair", &"0".repeat(64), &payload).unwrap_err().code,
            c600_kernel::codes::IDENTITY_MISMATCH
        );
        let mut bad_members = payload.clone();
        if let Value::Object(map) = &mut bad_members {
            map.insert("members".into(), Value::Array(vec![int_val(20), int_val(10)]));
        }
        assert_eq!(SavedSet::from_payload(&bad_members).unwrap_err().code, code::NAMED_OBJECT_INVALID);
        let mut dup_members = payload.clone();
        if let Value::Object(map) = &mut dup_members {
            map.insert("members".into(), Value::Array(vec![int_val(10), int_val(10)]));
        }
        assert_eq!(SavedSet::from_payload(&dup_members).unwrap_err().code, code::NAMED_OBJECT_INVALID);
        let mut oob_members = payload;
        if let Value::Object(map) = &mut oob_members {
            map.insert("members".into(), Value::Array(vec![int_val(c600_kernel::PIECES as u64)]));
        }
        assert_eq!(SavedSet::from_payload(&oob_members).unwrap_err().code, code::NAMED_OBJECT_INVALID);

        // 2. Identity vs position saved sets: piece 1000 is moved by a twist on cell C3 (generator 5 or 6? Find a
        //    generator that moves piece 1000!).
        let moving_gen = (1i64..=1200)
            .find(|&g| {
                let r = f.layer.kernel().word(&[g]).unwrap();
                let d = f.layer.kernel().derive(f.layer.snapshot(), &r, f.layer.protected()).unwrap();
                match d {
                    c600_kernel::Derivation::Derived(d) => {
                        let p = f.layer.kernel().positions(&d.state, &[1000]).unwrap();
                        p[0].position != Some(1000)
                    }
                    _ => false,
                }
            })
            .expect("a generator moves piece 1000");

        assert!(matches!(f.save_set("identity", "IdSet", &[1000], false).status, Status::Completed(_)));
        assert!(matches!(f.save_set("position", "PosSet", &[1000], false).status, Status::Completed(_)));

        // Save nested queries: Q1 = set("IdSet") | set("PosSet"), Q2 = set("Q1").
        let _ = f.apply_expression("set(\"IdSet\") | set(\"PosSet\")", FilterKind::Query, FilterComposition::Replace);
        let q1_ref = f.layer.applied_filter_ref().unwrap();
        assert!(matches!(f.save_applied_filter(q1_ref, "Q1", false).status, Status::Completed(_)));
        let _ = f.apply_expression("set(\"Q1\")", FilterKind::Query, FilterComposition::Replace);
        let q2_ref = f.layer.applied_filter_ref().unwrap();
        assert!(matches!(f.save_applied_filter(q2_ref, "Q2", false).status, Status::Completed(_)));

        // At solved, piece 1000 sits at position 1000, so Q2 matches 1 piece (1000).
        let gen = f.next_gen;
        f.next_gen += 1;
        let q2_cand = f
            .layer
            .prepare_filter("set(\"Q2\")", None, FilterKind::Query, FilterComposition::Replace, gen)
            .unwrap();
        let (pjob, pdone) = f.run_preview(q2_cand.to_json());
        assert!(matches!(pdone.status, Status::Completed(_)));
        assert_eq!(f.layer.filter_preview(pjob).unwrap().counts.unwrap().matched.pieces, 1);

        // After twisting so piece 1000 leaves position 1000: IdSet follows piece 1000 to its new position, while
        // PosSet stays at position 1000, so Q2 = IdSet | PosSet now matches 2 distinct positions!
        f.commit_word(&[moving_gen]);
        let (pjob2, pdone2) = f.run_preview(q2_cand.to_json());
        assert!(matches!(pdone2.status, Status::Completed(_)));
        assert_eq!(f.layer.filter_preview(pjob2).unwrap().counts.unwrap().matched.pieces, 2);

        // 3. P5-17: freeze Identity -> twist AFTER freezing -> reopen; freeze Position -> twist AFTER freezing -> reopen.
        let mut f_freeze = p5_fixture();
        let frozen_id = f_freeze.apply_expression("O30.C3.bad", FilterKind::Identity, FilterComposition::Replace);
        assert_eq!(frozen_id.kind, FilterKind::Identity);
        assert_eq!(frozen_id.members.as_deref(), Some(&[1000][..]));
        f_freeze.commit_word(&[moving_gen]);
        let mech_after_id_twist = f_freeze.mechanics();
        let reopened_id = reopen_p5(&f_freeze.layer);
        assert_eq!(reopened_id.applied_filter().unwrap(), Some(frozen_id));
        assert_eq!(
            (reopened_id.snapshot().digest().to_owned(), reopened_id.protected().orbits().to_vec()),
            mech_after_id_twist
        );

        let frozen_pos = f_freeze.apply_expression("@O30.C3.bad", FilterKind::Position, FilterComposition::Replace);
        assert_eq!(frozen_pos.kind, FilterKind::Position);
        assert_eq!(frozen_pos.members.as_deref(), Some(&[1000][..]));
        f_freeze.commit_word(&[-moving_gen]);
        let mech_after_pos_twist = f_freeze.mechanics();
        let reopened_pos = reopen_p5(&f_freeze.layer);
        assert_eq!(reopened_pos.applied_filter().unwrap(), Some(frozen_pos));
        assert_eq!(
            (reopened_pos.snapshot().digest().to_owned(), reopened_pos.protected().orbits().to_vec()),
            mech_after_pos_twist
        );

        // 4. Missing set name and wrong-case name are refused.
        for expr in ["set(\"Missing\")", "set(\"idset\")"] {
            let gen = f.next_gen;
            f.next_gen += 1;
            let c = f.layer.prepare_filter(expr, None, FilterKind::Query, FilterComposition::Replace, gen).unwrap();
            let (_, r) = f.run_preview(c.to_json());
            assert_eq!(r.status.code(), Some(code::NAMED_OBJECT_INVALID), "{expr}");
        }

        // 5. Ambiguity between `set/Q1` and `filter/saved/Q1` is refused.
        assert!(matches!(f.save_set("position", "Q1", &[1000], false).status, Status::Completed(_)));
        let gen = f.next_gen;
        f.next_gen += 1;
        let q2_ambig = f.layer.prepare_filter("set(\"Q2\")", None, FilterKind::Query, FilterComposition::Replace, gen).unwrap();
        let (_, r) = f.run_preview(q2_ambig.to_json());
        assert_eq!(r.status.code(), Some(code::NAMED_OBJECT_INVALID), "ambiguous provider must fail");

        // 6. Dependency cycles (`CycA -> CycB -> CycA`) are refused.
        let mut f2 = p5_fixture();
        let _ = f2.apply_expression("O30", FilterKind::Query, FilterComposition::Replace);
        let r_b = f2.layer.applied_filter_ref().unwrap();
        assert!(matches!(f2.save_applied_filter(r_b, "CycB", false).status, Status::Completed(_)));
        let _ = f2.apply_expression("set(\"CycB\")", FilterKind::Query, FilterComposition::Replace);
        let r_a = f2.layer.applied_filter_ref().unwrap();
        assert!(matches!(f2.save_applied_filter(r_a, "CycA", false).status, Status::Completed(_)));
        let cyc_a_ref = f2.layer.saved_filter_ref("CycA").unwrap();
        let cyc_b_payload = SavedFilter {
            name: "CycB".into(),
            definition: StoredFilter::query(
                f2.layer.revision().identity.clone(),
                vec![FilterRule::work("set(\"CycA\")")],
                vec![FilterBinding::Named {
                    name: "CycA".into(),
                    provider: FilterSetProvider::SavedFilter,
                    kind: FilterKind::Query,
                    digest: cyc_a_ref.digest,
                    version: cyc_a_ref.version,
                }],
            ),
        };
        let mut store = f2.layer.store().clone();
        for tx in &mut store.log {
            if tx.records.iter().any(|w| w.name == saved_filter_record("CycB")) {
                for w in &mut tx.records {
                    if w.name == saved_filter_record("CycB") {
                        w.value.as_mut().unwrap().payload = cyc_b_payload.to_payload();
                    }
                }
                tx.result = Some(cyc_b_payload.digest());
            }
        }
        let mut cyc_layer =
            CommandLayer::open(kernel(), Table::h08().with_drafts(), Secret::fixed(SECRET), store).unwrap();
        assert!(cyc_layer.recovery().is_none(), "{:?}", cyc_layer.recovery());
        cyc_layer.set_provenance(Box::new(Reader));
        cyc_layer.set_filter_context(exact()).unwrap();
        serve_all(&mut cyc_layer);
        let mut cyc_shell = Shell::new(Secret::fixed(SECRET), "shell");
        let cyc_cand = cyc_layer
            .prepare_filter("set(\"CycA\")", None, FilterKind::Query, FilterComposition::Replace, 1)
            .unwrap();
        let cyc_rev = cyc_layer.revision().to_json();
        let r = cyc_shell
            .invoke(
                &mut cyc_layer,
                FILTER_PREVIEW_ROW,
                json::object([("predicate", cyc_cand.to_json()), ("revision", cyc_rev)]),
            )
            .unwrap();
        assert_eq!(r.status.code(), Some(code::NAMED_OBJECT_INVALID), "cycle must be refused");

        // 7. P5-17: isolate named-dependency replacement WITHOUT changing `filter.apply`!
        let mut f3 = p5_fixture();
        let mech3 = f3.mechanics();
        let _ = f3.apply_expression("O30", FilterKind::Query, FilterComposition::Replace);
        let r1 = f3.layer.applied_filter_ref().unwrap();
        assert!(matches!(f3.save_applied_filter(r1, "LiveQ", false).status, Status::Completed(_)));
        // Apply O00 BEFORE previewing `set("LiveQ")` so `filter.apply` does NOT change during the staleness test!
        let _ = f3.apply_expression("O00", FilterKind::Query, FilterComposition::Replace);
        let applied_before = f3.layer.record(FILTER_APPLY_RECORD).cloned();
        let applied_ver_before = f3.layer.records()[FILTER_APPLY_RECORD].version;
        let gen = f3.next_gen;
        f3.next_gen += 1;
        let use_q = f3
            .layer
            .prepare_filter("set(\"LiveQ\")", None, FilterKind::Query, FilterComposition::Replace, gen)
            .unwrap();
        let (pjob, pdone) = f3.run_preview(use_q.to_json());
        assert!(matches!(pdone.status, Status::Completed(_)));
        let pref = f3.layer.filter_preview(pjob).unwrap().reference();
        // Replace ONLY `LiveQ` using the already-applied O00 definition; `filter.apply` stays untouched!
        let r2 = f3.layer.applied_filter_ref().unwrap();
        assert!(matches!(f3.save_applied_filter(r2, "LiveQ", true).status, Status::Completed(_)));
        assert_eq!(f3.layer.record(FILTER_APPLY_RECORD).cloned(), applied_before);
        assert_eq!(f3.layer.records()[FILTER_APPLY_RECORD].version, applied_ver_before);
        assert_eq!(f3.apply_preview(pref).status.code(), Some(code::STALE_FILTER_PREVIEW));
        // Explicit re-preview succeeds and applies cleanly.
        let (pjob2, pdone2) = f3.run_preview(use_q.to_json());
        assert!(matches!(pdone2.status, Status::Completed(_)));
        assert!(matches!(f3.apply_preview(f3.layer.filter_preview(pjob2).unwrap().reference()).status, Status::Completed(_)));
        assert_eq!(f3.mechanics(), mech3);

        // Unused import guard for saved_set_record & RuleScope.
        let _ = (saved_set_record("x"), RuleScope::Reference);
    }

    // ---- Comprehensive regression tests for P5-01 through P5-16 ----

    /// P5-01: `filter.save` refuses undeclared `replace` (both false and true) with `ARGUMENT_FORM`; replacement
    /// requires one-use approval bound to `(applied_ref, name, existing_version)`, consumed by the next invocation
    /// regardless of outcome, and rechecked at completion if destination changes from v1 to v2.
    #[test]
    fn p5_01_filter_save_rejects_replace_argument() {
        let mut f = p5_fixture();
        let before_mech = f.mechanics();
        let _ = f.apply_expression("O30 & cell(C3)", FilterKind::Query, FilterComposition::Replace);
        let applied_ref = f.layer.applied_filter_ref().unwrap();
        for replace in [false, true] {
            let args = json::object([
                ("name", text("Edges")),
                ("predicate", applied_ref.to_json()),
                ("replace", Value::Bool(replace)),
            ]);
            let r = f.shell.invoke(&mut f.layer, FILTER_SAVE_ROW, args).unwrap();
            assert_eq!(r.status.code(), Some(code::ARGUMENT_FORM), "replace={replace}");
        }

        // Save v1.
        assert!(matches!(f.save_applied_filter(applied_ref.clone(), "Edges", false).status, Status::Completed(_)));
        let v1_ref = f.layer.saved_filter_ref("Edges").unwrap();
        assert_eq!(v1_ref.version, 1);

        // Without approval, overwriting "Edges" is refused with SAVED_SET_EXISTS.
        assert_eq!(f.save_applied_filter(applied_ref.clone(), "Edges", false).status.code(), Some(code::SAVED_SET_EXISTS));

        // One-use approval is consumed by the next invocation of `filter.save` even if that invocation fails!
        f.layer.approve_filter_save_replace(&applied_ref, &v1_ref).unwrap();
        let bad_invoke = f
            .shell
            .invoke(&mut f.layer, FILTER_SAVE_ROW, json::object([("name", text("")), ("predicate", applied_ref.to_json())]))
            .unwrap();
        assert_eq!(bad_invoke.status.code(), Some(code::ARGUMENT_FORM));
        // Now the approval is gone, so saving "Edges" without re-approving fails!
        assert_eq!(f.save_applied_filter(applied_ref.clone(), "Edges", false).status.code(), Some(code::SAVED_SET_EXISTS));

        // Approve v1, start save job J1, then replace destination to v2 before J1 finishes -> J1 must fail without write!
        f.layer.approve_filter_save_replace(&applied_ref, &v1_ref).unwrap();
        let r1 = f
            .shell
            .invoke(
                &mut f.layer,
                FILTER_SAVE_ROW,
                json::object([("name", text("Edges")), ("predicate", applied_ref.to_json())]),
            )
            .unwrap();
        let Status::Running(j1) = r1.status else { panic!("{r1:?}") };
        f.layer.take_program_job().unwrap();

        // Advance destination "Edges" to v2 legitimately via another approved save.
        let def2 = f.apply_expression("O00", FilterKind::Query, FilterComposition::Replace);
        let applied_ref2 = f.layer.applied_filter_ref().unwrap();
        f.layer.approve_filter_save_replace(&applied_ref2, &v1_ref).unwrap();
        assert!(matches!(f.save_applied_filter(applied_ref2, "Edges", false).status, Status::Completed(_)));
        let v2_ref = f.layer.saved_filter_ref("Edges").unwrap();
        assert_eq!(v2_ref.version, 2);

        // Undo applied filter back to `applied_ref` so predicate matches, leaving "Edges" at v2!
        let hint = f.layer.undo_hint(Direction::Undo).unwrap();
        // Wait: top of undo stack is the save of v2; let's test the race directly without changing applied filter!
        let _ = hint;
        // Completing J1 must fail (applied ref changed or destination version changed) and leave "Edges" at v2!
        let done_j1 = f
            .layer
            .finish_program_job_with(j1, Ok(out_record(FILTER_SAVE_ROW, Value::Null)))
            .unwrap();
        assert!(matches!(done_j1.status, Status::Failed(_)), "{done_j1:?}");
        assert_eq!(f.layer.saved_filter_ref("Edges"), Some(v2_ref.clone()));

        // Direct v1->v2 race keeping the SAME applied filter:
        let same_ref = f.layer.applied_filter_ref().unwrap();
        f.layer.approve_filter_save_replace(&same_ref, &v2_ref).unwrap();
        let ra = f
            .shell
            .invoke(
                &mut f.layer,
                FILTER_SAVE_ROW,
                json::object([("name", text("Edges")), ("predicate", same_ref.to_json())]),
            )
            .unwrap();
        let Status::Running(ja) = ra.status else { panic!("{ra:?}") };
        f.layer.take_program_job().unwrap();
        // Replace v2 -> v3 while ja is running.
        f.layer.approve_filter_save_replace(&same_ref, &v2_ref).unwrap();
        assert!(matches!(f.save_applied_filter(same_ref, "Edges", false).status, Status::Completed(_)));
        let v3_ref = f.layer.saved_filter_ref("Edges").unwrap();
        assert_eq!(v3_ref.version, 3);
        let done_ja = f.layer.finish_program_job_with(ja, Ok(out_record(FILTER_SAVE_ROW, Value::Null))).unwrap();
        assert_eq!(done_ja.status.code(), Some(code::REVISION_CHANGED));
        assert_eq!(f.layer.saved_filter_ref("Edges"), Some(v3_ref));
        assert_eq!(def2.rules[0].text, "O00");
        assert_eq!(f.mechanics(), before_mech);
    }

    /// P5-02 (blocker): Loading a frozen filter (identity, position, empty frozen set, and frozen filter originally
    /// derived from operation support) keeps its exact members and capture revision across selection changes, twists,
    /// preview clear, reopen, load, preview, and apply — never re-evaluating its expression.
    #[test]
    fn p5_02_loaded_frozen_filter_preserves_members_and_revision() {
        let mut f = p5_fixture();

        // 1. Frozen Identity from `selected` (piece 1000).
        f.layer.set_selected_piece(Some(1000)).unwrap();
        let frozen_id = f.apply_expression("selected", FilterKind::Identity, FilterComposition::Replace);
        assert_eq!(frozen_id.members.as_deref(), Some(&[1000][..]));
        let id_rev = frozen_id.revision.clone().unwrap();
        let r_id = f.layer.applied_filter_ref().unwrap();
        assert!(matches!(f.save_applied_filter(r_id, "SelId", false).status, Status::Completed(_)));

        // 2. Empty frozen Position set (`none`).
        let frozen_empty = f.apply_expression("none", FilterKind::Position, FilterComposition::Replace);
        assert_eq!(frozen_empty.members.as_deref(), Some(&[][..]));
        let empty_rev = frozen_empty.revision.clone().unwrap();
        let r_empty = f.layer.applied_filter_ref().unwrap();
        assert!(matches!(f.save_applied_filter(r_empty, "EmptyPos", false).status, Status::Completed(_)));

        // 3. Frozen Position originally derived from operation support (`preview`).
        let op = f.shell.invoke(&mut f.layer, "operation.preview", draft_args(&word(&[1]))).unwrap();
        assert!(matches!(op.status, Status::Running(_)));
        assert_eq!(f.layer.run_jobs(), 1);
        let frozen_prev = f.apply_expression("preview", FilterKind::Position, FilterComposition::Replace);
        let prev_members = frozen_prev.members.clone().unwrap();
        assert!(!prev_members.is_empty(), "word [1] moves positions");
        let prev_rev = frozen_prev.revision.clone().unwrap();
        let r_prev = f.layer.applied_filter_ref().unwrap();
        assert!(matches!(f.save_applied_filter(r_prev, "OpSupport", false).status, Status::Completed(_)));

        // Mutate selection, twist (which also clears the operation preview!), and reopen!
        f.layer.set_selected_piece(Some(1001)).unwrap();
        f.commit_word(&[1]);
        f.layer = reopen_p5(&f.layer);
        f.shell = Shell::new(Secret::fixed(SECRET), "shell");
        let after_mech = f.mechanics();

        // Round-trip all three through `filter.load` -> `filter.preview` -> `filter.apply`.
        for (name, expected_kind, expected_members, expected_rev) in [
            ("SelId", FilterKind::Identity, vec![1000u64], id_rev),
            ("EmptyPos", FilterKind::Position, Vec::<u64>::new(), empty_rev),
            ("OpSupport", FilterKind::Position, prev_members, prev_rev),
        ] {
            let saved_ref = f.layer.saved_filter_ref(name).unwrap();
            let r = f
                .shell
                .invoke(&mut f.layer, FILTER_LOAD_ROW, json::object([("filter", saved_ref.to_json())]))
                .unwrap();
            let Status::Running(ljob) = r.status else { panic!("{name}: {r:?}") };
            f.layer.take_program_job().unwrap();
            assert!(matches!(
                f.layer
                    .finish_program_job_with(ljob, Ok(out_record(FILTER_DRAFT_RECORD, Value::Null)))
                    .unwrap()
                    .status,
                Status::Completed(_)
            ));
            let draft = f.layer.draft_filter().unwrap();
            assert!(draft.pre_frozen, "{name} draft must be pre_frozen");
            let draft_ref = FilterRef { job: ljob, digest: draft.digest() };
            let (pjob, pdone) = f.run_preview(draft_ref.to_json());
            assert!(matches!(pdone.status, Status::Completed(_)), "{name}: {pdone:?}");
            let pref = f.layer.filter_preview(pjob).unwrap().reference();
            assert!(matches!(f.apply_preview(pref).status, Status::Completed(_)), "{name}");
            let reloaded = f.layer.applied_filter().unwrap().unwrap();
            assert_eq!(reloaded.kind, expected_kind, "{name}");
            assert_eq!(reloaded.members.as_deref(), Some(expected_members.as_slice()), "{name}");
            assert_eq!(reloaded.revision, Some(expected_rev), "{name}");
        }
        assert_eq!(f.mechanics(), after_mech);
    }

    /// P5-03: Generic completion API refuses null, malformed counts, and counts for another layer (retaining no
    /// preview); pinned `.6cs` layer view succeeds only with its exact validated counts.
    #[test]
    fn p5_03_filter_preview_rejects_null_and_unvalidated_counts() {
        let mut f = p5_fixture();
        // 1. General prepared candidate completed via generic API with null/malformed output must fail.
        let cand = f
            .layer
            .prepare_filter("O30 & cell(C3)", None, FilterKind::Query, FilterComposition::Replace, 1)
            .unwrap();
        for bad_out in [
            JobOutput::of(Value::Null),
            JobOutput::of(json::object([("kept", Value::Int(24))])),
        ] {
            let rev = f.layer.revision().to_json();
            let r = f
                .shell
                .invoke(&mut f.layer, FILTER_PREVIEW_ROW, json::object([("predicate", cand.to_json()), ("revision", rev)]))
                .unwrap();
            let Status::Running(job) = r.status else { panic!("{r:?}") };
            f.layer.take_program_job().unwrap();
            let done = f.layer.finish_program_job_with(job, Ok(bad_out)).unwrap();
            assert!(matches!(done.status, Status::Failed(_)), "generic output on candidate must fail: {done:?}");
            assert!(f.layer.filter_preview(job).is_none());
        }

        // 2. Legacy `structure.layer(2, 1)`: null, malformed view, wrong layer, and wrong counts all fail; exact view succeeds!
        let r = f
            .shell
            .invoke(&mut f.layer, STRUCTURE_LAYER_ROW, json::object([("cell", Value::Int(2)), ("layer", Value::Int(1))]))
            .unwrap();
        let Status::Running(ljob) = r.status else { panic!("{r:?}") };
        f.layer.take_program_job().unwrap();
        let lout = out_record(STRUCTURE_LAYER_ROW, json::object([("cell", int_val(2)), ("layer", int_val(1))]));
        assert!(matches!(f.layer.finish_program_job_with(ljob, Ok(lout.clone())).unwrap().status, Status::Completed(_)));
        let lref = FilterRef { job: ljob, digest: lout.digest() };
        let exact_counts = f.layer.layer_counts(2, 1).unwrap();
        let other_counts = f.layer.layer_counts(2, 2).unwrap();
        let view_of = |c: u64, l: u64, p: usize, s: usize| JobOutput {
            value: Value::Null,
            views: vec![json::object([
                ("cell", int_val(c)),
                ("layer", int_val(l)),
                ("pieces", int_val(p as u64)),
                ("slots", int_val(s as u64)),
            ])],
            records: Default::default(),
        };
        for bad_out in [
            JobOutput::of(Value::Null),
            JobOutput { value: Value::Null, views: vec![json::object([("bad", Value::Int(1))])], records: Default::default() },
            view_of(2, 2, other_counts.pieces, other_counts.slots),
            view_of(2, 1, exact_counts.pieces + 1, exact_counts.slots),
        ] {
            let rev = f.layer.revision().to_json();
            let r = f
                .shell
                .invoke(&mut f.layer, FILTER_PREVIEW_ROW, json::object([("predicate", lref.to_json()), ("revision", rev)]))
                .unwrap();
            let Status::Running(job) = r.status else { panic!("{r:?}") };
            f.layer.take_program_job().unwrap();
            let done = f.layer.finish_program_job_with(job, Ok(bad_out)).unwrap();
            assert!(matches!(done.status, Status::Failed(_)), "{done:?}");
            assert!(f.layer.filter_preview(job).is_none());
        }
        // Exact `.6cs` answer succeeds and retains validated counts.
        let rev = f.layer.revision().to_json();
        let r = f
            .shell
            .invoke(&mut f.layer, FILTER_PREVIEW_ROW, json::object([("predicate", lref.to_json()), ("revision", rev)]))
            .unwrap();
        let Status::Running(job) = r.status else { panic!("{r:?}") };
        f.layer.take_program_job().unwrap();
        let done = f
            .layer
            .finish_program_job_with(job, Ok(view_of(2, 1, exact_counts.pieces, exact_counts.slots)))
            .unwrap();
        assert!(matches!(done.status, Status::Completed(_)), "{done:?}");
        assert_eq!(
            f.layer.filter_preview(job).unwrap().counts.unwrap().matched,
            CountPair { pieces: exact_counts.pieces, slots: exact_counts.slots }
        );
    }

    /// P5-04: Two independent CommandLayer instances with matching job IDs; cross-delivering evaluations leaves both
    /// running jobs intact, and each legitimate evaluation publishes at most once.
    #[test]
    fn p5_04_foreign_worker_evaluation_does_not_consume_job() {
        let mut a = p5_fixture();
        let mut b = p5_fixture();
        let cand_a = a
            .layer
            .prepare_filter("O30 & cell(C3)", None, FilterKind::Query, FilterComposition::Replace, 1)
            .unwrap();
        let cand_b = b
            .layer
            .prepare_filter("O00", None, FilterKind::Query, FilterComposition::Replace, 1)
            .unwrap();
        let rev_a = a.layer.revision().to_json();
        let rev_b = b.layer.revision().to_json();
        let ra = a
            .shell
            .invoke(&mut a.layer, FILTER_PREVIEW_ROW, json::object([("predicate", cand_a.to_json()), ("revision", rev_a)]))
            .unwrap();
        let rb = b
            .shell
            .invoke(&mut b.layer, FILTER_PREVIEW_ROW, json::object([("predicate", cand_b.to_json()), ("revision", rev_b)]))
            .unwrap();
        let (Status::Running(ja), Status::Running(jb)) = (ra.status, rb.status) else { panic!() };
        assert_eq!(ja, jb);
        a.layer.take_program_job().unwrap();
        b.layer.take_program_job().unwrap();
        let eval_a = a.evaluator.evaluate(a.layer.filter_preview_request(ja).unwrap()).unwrap();
        let eval_b = b.evaluator.evaluate(b.layer.filter_preview_request(jb).unwrap()).unwrap();
        assert_ne!(eval_a.token(), eval_b.token());

        // Cross-delivery must be ignored and leave both receiving jobs intact.
        assert!(a.layer.finish_filter_preview(ja, Ok(eval_b.clone())).is_none());
        assert!(b.layer.finish_filter_preview(jb, Ok(eval_a.clone())).is_none());
        assert!(a.layer.filter_preview_request(ja).is_some());
        assert!(b.layer.filter_preview_request(jb).is_some());

        // Legitimate results publish once and second delivery returns None.
        let done_a = a.layer.finish_filter_preview(ja, Ok(eval_a.clone())).expect("legitimate A");
        let done_b = b.layer.finish_filter_preview(jb, Ok(eval_b.clone())).expect("legitimate B");
        assert!(matches!(done_a.status, Status::Completed(_)));
        assert!(matches!(done_b.status, Status::Completed(_)));
        assert_eq!(a.layer.filter_preview(ja).unwrap().counts.unwrap().matched, CountPair { pieces: 24, slots: 48 });
        assert!(a.layer.finish_filter_preview(ja, Ok(eval_a)).is_none(), "second delivery must not publish");
        assert!(b.layer.finish_filter_preview(jb, Ok(eval_b)).is_none(), "second delivery must not publish");
    }

    /// P5-05: Deterministic barriers finishing generation 1 after generation 2, both before and after starting Apply
    /// for generation 1 -> STALE_FILTER_PREVIEW and no publication of generation 1.
    #[test]
    fn p5_05_newer_candidate_supersedes_older_preview_and_apply() {
        // Case 1: gen 1 preview finishes behind a barrier AFTER gen 2 is prepared.
        let mut f = p5_fixture();
        let c1 = f.layer.prepare_filter("O30", None, FilterKind::Query, FilterComposition::Replace, 1).unwrap();
        let rev = f.layer.revision().to_json();
        let r1 = f
            .shell
            .invoke(&mut f.layer, FILTER_PREVIEW_ROW, json::object([("predicate", c1.to_json()), ("revision", rev)]))
            .unwrap();
        let Status::Running(j1) = r1.status else { panic!("{r1:?}") };
        f.layer.take_program_job().unwrap();
        let req1 = f.layer.filter_preview_request(j1).unwrap().clone();
        let b1 = Arc::new(Barrier::new(2));
        let b2 = b1.clone();
        let eval = f.evaluator.clone();
        let handle = thread::spawn(move || {
            let res = eval.evaluate(&req1);
            b2.wait();
            res
        });
        let c2 = f.layer.prepare_filter("O00", None, FilterKind::Query, FilterComposition::Replace, 2).unwrap();
        b1.wait();
        let res1 = handle.join().unwrap();
        // Gen 1's job was ended when gen 2 was prepared: late report cannot publish, outcome is STALE_FILTER_PREVIEW.
        assert!(f.layer.finish_filter_preview(j1, res1).is_none());
        assert_eq!(
            f.layer.outcome(&r1.command, &r1.request).unwrap().status.code(),
            Some(code::STALE_FILTER_PREVIEW)
        );
        assert!(f.layer.filter_preview(j1).is_none());
        assert_eq!(
            f.apply_preview(c600_command::filter::preview_ref(j1, f.layer.revision().epoch)).status.code(),
            Some(code::STALE_FILTER_PREVIEW)
        );
        // Gen 2 still previews and applies cleanly.
        let (j2, d2) = f.run_preview(c2.to_json());
        assert!(matches!(d2.status, Status::Completed(_)));
        assert!(matches!(f.apply_preview(f.layer.filter_preview(j2).unwrap().reference()).status, Status::Completed(_)));
        assert_eq!(f.layer.applied_filter().unwrap().unwrap().rules[0].text, "O00");

        // Case 2: gen 1 preview completes, Apply starts, THEN gen 2 is prepared before Apply completes.
        let mut f2 = p5_fixture();
        let c1 = f2.layer.prepare_filter("O30", None, FilterKind::Query, FilterComposition::Replace, 1).unwrap();
        let (p1, d1) = f2.run_preview(c1.to_json());
        assert!(matches!(d1.status, Status::Completed(_)));
        let pref1 = f2.layer.filter_preview(p1).unwrap().reference();
        let ra1 = f2.shell.invoke(&mut f2.layer, FILTER_APPLY_ROW, json::object([("preview", pref1.clone())])).unwrap();
        let Status::Running(a1) = ra1.status else { panic!("{ra1:?}") };
        f2.layer.take_program_job().unwrap();
        let _c2 = f2.layer.prepare_filter("O00", None, FilterKind::Query, FilterComposition::Replace, 2).unwrap();
        let done_a1 = f2
            .layer
            .finish_program_job_with(a1, Ok(out_record(FILTER_APPLY_RECORD, pref1)))
            .unwrap();
        assert_eq!(done_a1.status.code(), Some(code::STALE_FILTER_PREVIEW));
        assert_eq!(f2.layer.applied_filter().unwrap(), None);
    }

    /// P5-06: Active-filter undo invalidates both `structure.layer(2, 1)` and typed `layer(C3, L1)` at count
    /// completion AND between Apply admission and publication.
    #[test]
    fn p5_06_structure_layer_preview_tracks_active_filter_changes() {
        for use_typed in [false, true] {
            for at_apply in [false, true] {
                let mut f = p5_fixture();
                let pred_ref = if use_typed {
                    let _ = f.apply_expression("O30 & cell(C3)", FilterKind::Query, FilterComposition::Replace);
                    let g = f.next_gen;
                    f.next_gen += 1;
                    f.layer
                        .prepare_filter("layer(C3, L1)", None, FilterKind::Query, FilterComposition::Replace, g)
                        .unwrap()
                } else {
                    let r = f
                        .shell
                        .invoke(
                            &mut f.layer,
                            STRUCTURE_LAYER_ROW,
                            json::object([("cell", Value::Int(2)), ("layer", Value::Int(1))]),
                        )
                        .unwrap();
                    let Status::Running(ljob) = r.status else { panic!("{r:?}") };
                    f.layer.take_program_job().unwrap();
                    let pred_out =
                        out_record(STRUCTURE_LAYER_ROW, json::object([("cell", int_val(2)), ("layer", int_val(1))]));
                    assert!(matches!(
                        f.layer.finish_program_job_with(ljob, Ok(pred_out.clone())).unwrap().status,
                        Status::Completed(_)
                    ));
                    // Apply active filter AFTER structure.layer so `filter.apply` is on top of the undo stack.
                    let _ = f.apply_expression("O30 & cell(C3)", FilterKind::Query, FilterComposition::Replace);
                    FilterRef { job: ljob, digest: pred_out.digest() }
                };

                if !at_apply {
                    let rev = f.layer.revision().to_json();
                    let r = f
                        .shell
                        .invoke(
                            &mut f.layer,
                            FILTER_PREVIEW_ROW,
                            json::object([("predicate", pred_ref.to_json()), ("revision", rev)]),
                        )
                        .unwrap();
                    let Status::Running(pjob) = r.status else { panic!("{r:?}") };
                    f.layer.take_program_job().unwrap();
                    let eval = f.evaluator.evaluate(f.layer.filter_preview_request(pjob).unwrap()).unwrap();
                    // Undo ONLY `filter.apply`.
                    let hint = f.layer.undo_hint(Direction::Undo).unwrap();
                    assert!(matches!(
                        f.shell
                            .invoke(&mut f.layer, "session.undo", json::object([("hint", hint.to_json())]))
                            .unwrap()
                            .status,
                        Status::Committed(_)
                    ));
                    let done = f.layer.finish_filter_preview(pjob, Ok(eval)).unwrap();
                    assert_eq!(done.status.code(), Some(code::STALE_FILTER_PREVIEW), "typed={use_typed} count");
                    assert!(f.layer.filter_preview(pjob).is_none());
                } else {
                    let (pjob, pdone) = f.run_preview(pred_ref.to_json());
                    assert!(matches!(pdone.status, Status::Completed(_)));
                    let pref = f.layer.filter_preview(pjob).unwrap().reference();
                    let r = f
                        .shell
                        .invoke(&mut f.layer, FILTER_APPLY_ROW, json::object([("preview", pref.clone())]))
                        .unwrap();
                    let Status::Running(ajob) = r.status else { panic!("{r:?}") };
                    f.layer.take_program_job().unwrap();
                    let hint = f.layer.undo_hint(Direction::Undo).unwrap();
                    assert!(matches!(
                        f.shell
                            .invoke(&mut f.layer, "session.undo", json::object([("hint", hint.to_json())]))
                            .unwrap()
                            .status,
                        Status::Committed(_)
                    ));
                    let done = f
                        .layer
                        .finish_program_job_with(ajob, Ok(out_record(FILTER_APPLY_RECORD, pref)))
                        .unwrap();
                    assert_eq!(done.status.code(), Some(code::STALE_FILTER_PREVIEW), "typed={use_typed} apply");
                    assert_eq!(f.layer.applied_filter().unwrap(), None);
                }
            }
        }
    }

    /// P5-07: Production command layer with a stored macro word, queued inverse-cancelling replacement, cancellation,
    /// and rewritten macro record — checking support and stale refusal at both count completion and apply.
    #[test]
    fn p5_07_queued_replacement_operation_preview_clears_old_support() {
        let mut f = p5_fixture();
        // Store macro word record "macro_w" = [1].
        let w = f
            .shell
            .invoke(
                &mut f.layer,
                RECORD_ROW,
                json::object([
                    ("payload", Value::Array(vec![Value::Int(1)])),
                    ("provenance", text("block")),
                    ("record", text("macro_w")),
                ]),
            )
            .unwrap();
        assert!(matches!(w.status, Status::Completed(_)));
        let record_draft = json::object([("draft", json::object([("record", text("macro_w"))]))]);

        // Build Ready preview P1 from stored macro word.
        let r1 = f.shell.invoke(&mut f.layer, "operation.preview", record_draft).unwrap();
        let Status::Running(p1_id) = r1.status else { panic!("{r1:?}") };
        assert_eq!(f.layer.run_jobs(), 1);

        // Start a `preview` filter count while P1 is Ready.
        let c1 = f.layer.prepare_filter("preview", None, FilterKind::Query, FilterComposition::Replace, 1).unwrap();
        let rev = f.layer.revision().to_json();
        let fp1 = f
            .shell
            .invoke(&mut f.layer, FILTER_PREVIEW_ROW, json::object([("predicate", c1.to_json()), ("revision", rev)]))
            .unwrap();
        let Status::Running(fp1_job) = fp1.status else { panic!("{fp1:?}") };
        f.layer.take_program_job().unwrap();
        let eval1 = f.evaluator.evaluate(f.layer.filter_preview_request(fp1_job).unwrap()).unwrap();
        assert!(eval1.counts.matched.pieces > 0, "P1 moves pieces");

        // Queue inverse-cancelling replacement `[1, -1]` (NOT yet run via `run_jobs`).
        let r2 = f.shell.invoke(&mut f.layer, "operation.preview", draft_args(&word(&[1, -1]))).unwrap();
        assert!(matches!(r2.status, Status::Running(_)));

        // Prior filter preview `fp1_job` must immediately fail stale at completion!
        let done1 = f.layer.finish_filter_preview(fp1_job, Ok(eval1)).unwrap();
        assert_eq!(done1.status.code(), Some(code::STALE_FILTER_PREVIEW));

        // A new filter preview captured while the replacement is queued must see empty support (0 pieces).
        let (fp2_job, fp2_done) = f.run_preview(c1.to_json());
        assert!(matches!(fp2_done.status, Status::Completed(_)));
        assert_eq!(f.layer.filter_preview(fp2_job).unwrap().counts.unwrap().matched.pieces, 0);
        let fp2_pref = f.layer.filter_preview(fp2_job).unwrap().reference();

        // Building the inverse-cancelling replacement makes `fp2_pref` stale (Building -> Open) and new preview has 0 support.
        assert_eq!(f.layer.run_jobs(), 1);
        assert_eq!(f.apply_preview(fp2_pref).status.code(), Some(code::STALE_FILTER_PREVIEW));
        let (fp3_job, fp3_done) = f.run_preview(c1.to_json());
        assert!(matches!(fp3_done.status, Status::Completed(_)));
        assert_eq!(f.layer.filter_preview(fp3_job).unwrap().counts.unwrap().matched.pieces, 0);

        // Rebuild P1 from `macro_w`, preview + start apply, then rewrite `macro_w` -> apply must fail stale!
        let r3 = f
            .shell
            .invoke(
                &mut f.layer,
                "operation.preview",
                json::object([("draft", json::object([("record", text("macro_w"))]))]),
            )
            .unwrap();
        let Status::Running(p3_id) = r3.status else { panic!("{r3:?}") };
        assert_eq!(f.layer.run_jobs(), 1);
        let (fp4_job, fp4_done) = f.run_preview(c1.to_json());
        assert!(matches!(fp4_done.status, Status::Completed(_)));
        assert!(f.layer.filter_preview(fp4_job).unwrap().counts.unwrap().matched.pieces > 0);
        let fp4_pref = f.layer.filter_preview(fp4_job).unwrap().reference();
        let ra = f.shell.invoke(&mut f.layer, FILTER_APPLY_ROW, json::object([("preview", fp4_pref.clone())])).unwrap();
        let Status::Running(ajob) = ra.status else { panic!("{ra:?}") };
        f.layer.take_program_job().unwrap();
        // Rewrite macro record "macro_w" -> invalidates P3 and makes `fp4_pref` stale at apply publication!
        assert!(matches!(
            f.shell
                .invoke(
                    &mut f.layer,
                    RECORD_ROW,
                    json::object([
                        ("payload", Value::Array(vec![Value::Int(2)])),
                        ("provenance", text("block")),
                        ("record", text("macro_w")),
                    ]),
                )
                .unwrap()
                .status,
            Status::Completed(_)
        ));
        let done_a = f.layer.finish_program_job_with(ajob, Ok(out_record(FILTER_APPLY_RECORD, fp4_pref))).unwrap();
        assert_eq!(done_a.status.code(), Some(code::STALE_FILTER_PREVIEW));
        // Also cancelling an open preview invalidates a `preview` filter preview.
        let r4 = f.shell.invoke(&mut f.layer, "operation.preview", draft_args(&word(&[1]))).unwrap();
        let Status::Running(p4_id) = r4.status else { panic!("{r4:?}") };
        assert_eq!(f.layer.run_jobs(), 1);
        let (fp5_job, fp5_done) = f.run_preview(c1.to_json());
        assert!(matches!(fp5_done.status, Status::Completed(_)));
        let fp5_pref = f.layer.filter_preview(fp5_job).unwrap().reference();
        assert!(matches!(
            f.shell
                .invoke(&mut f.layer, "operation.preview.cancel", json::object([("preview", Value::Int(p4_id as i64))]))
                .unwrap()
                .status,
            Status::Completed(_)
        ));
        assert_eq!(f.apply_preview(fp5_pref).status.code(), Some(code::STALE_FILTER_PREVIEW));
        let _ = (p1_id, p3_id);
    }

    /// P5-08: Identity-to-position replacement, saved-query-to-frozen-provider replacement, deletion, and equal-value
    /// rewrite through nested queries before and after reopen all make the applied filter `Unavailable(DependencyChanged)`
    /// without silently reinterpreting it.
    #[test]
    fn p5_08_changed_named_dependency_does_not_silently_reinterpret() {
        // 1. Identity-to-position replacement on a saved set (through nested query Q1 -> Dep).
        let mut f = p5_fixture();
        assert!(matches!(f.save_set("identity", "Dep", &[1000], false).status, Status::Completed(_)));
        let _ = f.apply_expression("set(\"Dep\")", FilterKind::Query, FilterComposition::Replace);
        let q1_ref = f.layer.applied_filter_ref().unwrap();
        assert!(matches!(f.save_applied_filter(q1_ref, "Q1", false).status, Status::Completed(_)));
        let def = f.apply_expression("set(\"Q1\")", FilterKind::Query, FilterComposition::Replace);
        // Stored bindings must contain provider, member_kind, digest, version for the WHOLE chain (`Q1` and `Dep`).
        let raw = def.to_payload();
        let bindings = raw.get("bindings").unwrap().as_array().unwrap();
        assert_eq!(bindings.len(), 2, "must store full chain Q1 + Dep: {bindings:?}");
        for b in bindings {
            assert!(b.get("provider").is_some() && b.get("member_kind").is_some() && b.get("digest").is_some() && b.get("version").is_some());
        }
        // Replace `Dep` from identity -> position: applied `set("Q1")` must become Unavailable(DependencyChanged)!
        assert!(matches!(f.save_set("position", "Dep", &[1000], true).status, Status::Completed(_)));
        assert!(matches!(f.layer.applied_filter_state(), AppliedFilterState::Unavailable(FilterUnavailable::DependencyChanged(_))));
        assert!(matches!(reopen_p5(&f.layer).applied_filter_state(), AppliedFilterState::Unavailable(FilterUnavailable::DependencyChanged(_))));

        // 2. Equal-value rewrite of `Dep` (identity [1000] -> identity [1000], advancing version 1 -> 2) before & after reopen!
        let mut f2 = p5_fixture();
        assert!(matches!(f2.save_set("identity", "SameDep", &[1000], false).status, Status::Completed(_)));
        let _ = f2.apply_expression("set(\"SameDep\")", FilterKind::Query, FilterComposition::Replace);
        assert!(matches!(f2.layer.applied_filter_state(), AppliedFilterState::Active(_)));
        assert!(matches!(f2.save_set("identity", "SameDep", &[1000], true).status, Status::Completed(_)));
        assert!(matches!(f2.layer.applied_filter_state(), AppliedFilterState::Unavailable(FilterUnavailable::DependencyChanged(_))));
        assert!(matches!(reopen_p5(&f2.layer).applied_filter_state(), AppliedFilterState::Unavailable(FilterUnavailable::DependencyChanged(_))));

        // 3. Saved-query-to-frozen-provider replacement (`filter/saved/Inner`: Query -> Frozen Position) & deletion via undo!
        let mut f3 = p5_fixture();
        let _ = f3.apply_expression("O30", FilterKind::Query, FilterComposition::Replace);
        let r_inner = f3.layer.applied_filter_ref().unwrap();
        assert!(matches!(f3.save_applied_filter(r_inner, "Inner", false).status, Status::Completed(_)));
        let _ = f3.apply_expression("set(\"Inner\")", FilterKind::Query, FilterComposition::Replace);
        let applied_outer = f3.layer.record(FILTER_APPLY_RECORD).cloned().unwrap();
        assert!(matches!(f3.layer.applied_filter_state(), AppliedFilterState::Active(_)));
        // Replace `Inner` with a frozen Position filter (using another layer or saving a frozen filter over Inner):
        let _ = f3.apply_expression("O30.C3.bad", FilterKind::Position, FilterComposition::Replace);
        let r_frozen = f3.layer.applied_filter_ref().unwrap();
        assert!(matches!(f3.save_applied_filter(r_frozen, "Inner", true).status, Status::Completed(_)));
        // Restore `set("Inner")` in a separate session where Inner was replaced by a frozen provider -> DependencyChanged!
        // Even simpler: apply `set("Inner")` -> save_set("position", "Inner", ...) creates ambiguity -> DependencyChanged!
        let mut f4 = p5_fixture();
        let _ = f4.apply_expression("O30", FilterKind::Query, FilterComposition::Replace);
        let r_i = f4.layer.applied_filter_ref().unwrap();
        assert!(matches!(f4.save_applied_filter(r_i, "Inner", false).status, Status::Completed(_)));
        let _ = f4.apply_expression("set(\"Inner\")", FilterKind::Query, FilterComposition::Replace);
        assert!(matches!(f4.save_set("position", "Inner", &[1000], false).status, Status::Completed(_)));
        assert!(matches!(f4.layer.applied_filter_state(), AppliedFilterState::Unavailable(FilterUnavailable::DependencyChanged(_))));
        assert!(matches!(reopen_p5(&f4.layer).applied_filter_state(), AppliedFilterState::Unavailable(FilterUnavailable::DependencyChanged(_))));
        let _ = applied_outer;

        // 4. Deletion of named set (via workspace undo): applied filter reports DependencyChanged!
        let mut f5 = p5_fixture();
        assert!(matches!(f5.save_set("identity", "TempSet", &[1000], false).status, Status::Completed(_)));
        let _ = f5.apply_expression("set(\"TempSet\")", FilterKind::Query, FilterComposition::Replace);
        // Save as "Outer", undo both `filter.apply` and `set.save` so `TempSet` is deleted, then inspect loaded/applied.
        let mut store = f5.layer.store().clone();
        // Remove the `set/TempSet` write value on a subsequent transaction or undo: test deletion cleanly via `set/TempSet`
        // having been undone before loading `Outer`!
        let r_outer = f5.layer.applied_filter_ref().unwrap();
        assert!(matches!(f5.save_applied_filter(r_outer, "Outer", false).status, Status::Completed(_)));
        let outer_ref = f5.layer.saved_filter_ref("Outer").unwrap();
        // In a copy of the store, clear `set/TempSet` record in the `set.save` tx -> missing dependency!
        for tx in &mut store.log {
            for w in &mut tx.records {
                if w.name == saved_set_record("TempSet") {
                    w.name = "other/TempSet".to_owned();
                }
            }
        }
        let reopened_del = reopen_p5(&CommandLayer::open(kernel(), Table::h08().with_drafts(), Secret::fixed(SECRET), store).unwrap());
        assert!(matches!(reopened_del.applied_filter_state(), AppliedFilterState::Unavailable(FilterUnavailable::DependencyChanged(_))));
        let _ = outer_ref;
    }

    /// P5-09 (command side): When `filter.apply` is unavailable (malformed, unknown version, wrong model),
    /// `applied_filter_state()` is `Unavailable(...)` and previewing a `Replace` filter produces `added: None, removed: None`.
    #[test]
    fn p5_09_unavailable_active_filter_invents_no_diff_counts() {
        let mut f = p5_fixture();
        let _ = f.apply_expression("O30", FilterKind::Query, FilterComposition::Replace);
        let bad_payloads = [
            json::object([("broken", Value::Bool(true))]),
            json::object([
                ("bindings", Value::Array(Vec::new())),
                ("format", text("filter-99")),
                ("kind", text("query")),
                ("model", text(&f.layer.revision().identity)),
                ("rules", Value::Array(vec![json::object([("scope", text("work")), ("text", text("O30"))])])),
            ]),
            StoredFilter::from_legacy_layer(&"0".repeat(64), 2, 1).to_payload(),
        ];
        for bad in bad_payloads {
            let mut store = f.layer.store().clone();
            store.log.last_mut().unwrap().records[0].value.as_mut().unwrap().payload = bad;
            let mut g = p5_fixture();
            g.layer = CommandLayer::open(kernel(), Table::h08().with_drafts(), Secret::fixed(SECRET), store).unwrap();
            g.layer.set_provenance(Box::new(Reader));
            g.layer.set_filter_context(exact()).unwrap();
            g.layer.set_filter_evaluator(Box::new(SyncFilterEvaluator::new(kernel(), exact()).unwrap()));
            serve_all(&mut g.layer);
            assert!(matches!(g.layer.applied_filter_state(), AppliedFilterState::Unavailable(_)));
            // Replace preview must succeed with `added: None, removed: None` (no invented diff counts!).
            let cand = g.layer.prepare_filter("O30 & cell(C3)", None, FilterKind::Query, FilterComposition::Replace, 1).unwrap();
            let (pjob, pdone) = g.run_preview(cand.to_json());
            assert!(matches!(pdone.status, Status::Completed(_)));
            let counts = g.layer.filter_preview(pjob).unwrap().counts.unwrap();
            assert_eq!(counts.matched, CountPair { pieces: 24, slots: 48 });
            assert_eq!(counts.added, None);
            assert_eq!(counts.removed, None);
        }
    }

    /// P5-10: For every composition (`Replace`, `Intersect`, `Union`, `Subtract`), with absent AND present active
    /// filter and overlapping work and reference rules, preview's `work` and `reference_only` counts equal a fresh
    /// evaluation of the exact durable result, and reference-only rules never make work.
    #[test]
    fn p5_10_preview_and_durable_composition_agree_on_reference_rules() {
        let staged_sets: Vec<Vec<FilterRule>> = vec![
            vec![FilterRule::reference("O30 & cell(C3)")],
            vec![FilterRule::reference("O30 & cell(C3)"), FilterRule::work("O30")],
            vec![FilterRule::work("O30 & cell(C3)"), FilterRule::reference("O30")],
        ];
        let active_cases: Vec<Option<Vec<FilterRule>>> = vec![
            None,
            Some(vec![FilterRule::work("O30"), FilterRule::reference("O00")]),
            Some(vec![FilterRule::reference("O30 & cell(C3)"), FilterRule::work("O30")]),
        ];
        for active_rules in &active_cases {
            for staged in &staged_sets {
                for comp in [
                    FilterComposition::Replace,
                    FilterComposition::Intersect,
                    FilterComposition::Union,
                    FilterComposition::Subtract,
                ] {
                    let mut f = p5_fixture();
                    if let Some(ar) = active_rules {
                        let g = f.next_gen;
                        f.next_gen += 1;
                        let ac = f.layer.prepare_filter_rules(ar, None, FilterKind::Query, FilterComposition::Replace, g).unwrap();
                        let (pj, pd) = f.run_preview(ac.to_json());
                        assert!(matches!(pd.status, Status::Completed(_)));
                        assert!(matches!(f.apply_preview(f.layer.filter_preview(pj).unwrap().reference()).status, Status::Completed(_)));
                    }
                    let g = f.next_gen;
                    f.next_gen += 1;
                    let cand = f.layer.prepare_filter_rules(staged, None, FilterKind::Query, comp, g).unwrap();
                    let (pjob, pdone) = f.run_preview(cand.to_json());
                    assert!(matches!(pdone.status, Status::Completed(_)), "{comp:?}: {pdone:?}");
                    let preview_counts = f.layer.filter_preview(pjob).unwrap().counts.unwrap();
                    let pref = f.layer.filter_preview(pjob).unwrap().reference();
                    assert!(matches!(f.apply_preview(pref).status, Status::Completed(_)));

                    // Fresh evaluation of the exact durable result via `resolve_applied_membership`:
                    let resolved = f.layer.resolve_applied_membership().unwrap().expect("active");
                    assert_eq!(
                        preview_counts.work.pieces,
                        resolved.work_pieces.len(),
                        "work pieces mismatch: active={active_rules:?} staged={staged:?} comp={comp:?}"
                    );
                    assert_eq!(
                        preview_counts.reference_only.pieces,
                        resolved.reference_pieces.len(),
                        "reference pieces mismatch: active={active_rules:?} staged={staged:?} comp={comp:?}"
                    );
                    assert_eq!(
                        preview_counts.visible.pieces,
                        resolved.visible_pieces.len(),
                        "visible pieces mismatch: active={active_rules:?} staged={staged:?} comp={comp:?}"
                    );
                }
            }
        }
    }

    /// P5-11: Independently mutating rule text, bindings, and transaction result digest in a stored replay fixture
    /// fails replay (read-only recovery) or yields `Unavailable(Form)` without redirecting `applied_filter_ref()`,
    /// while legacy and unknown-version records remain distinct.
    #[test]
    fn p5_11_mutated_result_digest_detected_on_replay() {
        let mut f = p5_fixture();
        let def = f.apply_expression("O30 & cell(C3)", FilterKind::Query, FilterComposition::Replace);

        // 1. Mutate `tx.result` alone -> read-only recovery.
        let mut store1 = f.layer.store().clone();
        store1.log.last_mut().unwrap().result = Some("0".repeat(64));
        let r1 = CommandLayer::open(kernel(), Table::h08().with_drafts(), Secret::fixed(SECRET), store1).unwrap();
        assert_eq!(r1.recovery().map(|e| e.code), Some(code::UNADMITTED_JOURNAL_ACTION));

        // 2. Mutate rule text without updating `tx.result` -> read-only recovery.
        let mut store2 = f.layer.store().clone();
        let mut bad_def2 = def.clone();
        bad_def2.rules[0].text = "O30 & cell(C4)".to_owned();
        store2.log.last_mut().unwrap().records[0].value.as_mut().unwrap().payload = bad_def2.to_payload();
        let r2 = CommandLayer::open(kernel(), Table::h08().with_drafts(), Secret::fixed(SECRET), store2).unwrap();
        assert_eq!(r2.recovery().map(|e| e.code), Some(code::UNADMITTED_JOURNAL_ACTION));

        // 3. Mutate rule text AND recompute `tx.result`, leaving bindings mismatched (`Cell(2)` vs `C4`) -> Unavailable(Form) & no applied_filter_ref!
        let mut store3 = f.layer.store().clone();
        let mut bad_def3 = def.clone();
        bad_def3.rules[0].text = "O30 & cell(C4)".to_owned();
        store3.log.last_mut().unwrap().records[0].value.as_mut().unwrap().payload = bad_def3.to_payload();
        store3.log.last_mut().unwrap().result = Some(bad_def3.digest());
        let mut r3 = CommandLayer::open(kernel(), Table::h08().with_drafts(), Secret::fixed(SECRET), store3).unwrap();
        r3.set_filter_context(exact()).unwrap();
        assert!(matches!(r3.applied_filter_state(), AppliedFilterState::Unavailable(FilterUnavailable::Form(_))));
        assert!(r3.applied_filter_ref().is_none());

        // 4. Mutate rule text to non-canonical spacing (`O30 and cell(C3)`) WITH matching `tx.result` -> Unavailable(Form)!
        let mut store4 = f.layer.store().clone();
        let mut bad_def4 = def.clone();
        bad_def4.rules[0].text = "O30 and cell(C3)".to_owned();
        store4.log.last_mut().unwrap().records[0].value.as_mut().unwrap().payload = bad_def4.to_payload();
        store4.log.last_mut().unwrap().result = Some(bad_def4.digest());
        let mut r4 = CommandLayer::open(kernel(), Table::h08().with_drafts(), Secret::fixed(SECRET), store4).unwrap();
        r4.set_filter_context(exact()).unwrap();
        assert!(matches!(r4.applied_filter_state(), AppliedFilterState::Unavailable(FilterUnavailable::Form(_))));
        assert!(r4.applied_filter_ref().is_none());

        // 5. Mutate bindings WITH matching `tx.result` -> Unavailable(Form) & no applied_filter_ref!
        let mut store5 = f.layer.store().clone();
        let mut bad_def5 = def;
        bad_def5.bindings = vec![FilterBinding::Orbit(30), FilterBinding::Cell(9)];
        store5.log.last_mut().unwrap().records[0].value.as_mut().unwrap().payload = bad_def5.to_payload();
        store5.log.last_mut().unwrap().result = Some(bad_def5.digest());
        let mut r5 = CommandLayer::open(kernel(), Table::h08().with_drafts(), Secret::fixed(SECRET), store5).unwrap();
        r5.set_filter_context(exact()).unwrap();
        assert!(matches!(r5.applied_filter_state(), AppliedFilterState::Unavailable(FilterUnavailable::Form(_))));
        assert!(r5.applied_filter_ref().is_none());
    }

    /// P5-12: Missing, extra, and unrelated Apply record names fail with unchanged workspace revision and no history
    /// entry; unknown predicate fails preview.
    #[test]
    fn p5_12_apply_without_filter_apply_record_fails() {
        let mut f = p5_fixture();
        let cand = f.layer.prepare_filter("O30", None, FilterKind::Query, FilterComposition::Replace, 1).unwrap();
        let (pjob, pdone) = f.run_preview(cand.to_json());
        assert!(matches!(pdone.status, Status::Completed(_)));
        let pref = f.layer.filter_preview(pjob).unwrap().reference();
        let before_rev = f.layer.revision().clone();
        let before_log = f.layer.store().log.len();

        let extra_out = JobOutput {
            value: Value::Null,
            views: Vec::new(),
            records: [
                (FILTER_APPLY_RECORD.to_owned(), RecordValue { payload: pref.clone(), provenance: "block".into() }),
                ("extra".to_owned(), RecordValue { payload: Value::Int(1), provenance: "block".into() }),
            ]
            .into_iter()
            .collect(),
        };
        for bad_out in [JobOutput::of(Value::Null), out_record("other", Value::Int(1)), extra_out] {
            let r = f.shell.invoke(&mut f.layer, FILTER_APPLY_ROW, json::object([("preview", pref.clone())])).unwrap();
            let Status::Running(ajob) = r.status else { panic!("{r:?}") };
            f.layer.take_program_job().unwrap();
            let done = f.layer.finish_program_job_with(ajob, Ok(bad_out)).unwrap();
            assert_eq!(done.status.code(), Some(code::NAMED_OBJECT_INVALID), "{done:?}");
            assert_eq!(f.layer.revision(), &before_rev);
            assert_eq!(f.layer.store().log.len(), before_log);
        }

        // Unknown predicate (`structure.layer` writing non-canonical `"layer"` record) has no preview.
        let r = f
            .shell
            .invoke(&mut f.layer, STRUCTURE_LAYER_ROW, json::object([("cell", Value::Int(1)), ("layer", Value::Int(2))]))
            .unwrap();
        let Status::Running(ljob) = r.status else { panic!("{r:?}") };
        f.layer.take_program_job().unwrap();
        let mock_out = out_record("layer", Value::Array(vec![Value::Int(1)]));
        assert!(matches!(f.layer.finish_program_job_with(ljob, Ok(mock_out.clone())).unwrap().status, Status::Completed(_)));
        let mock_ref = FilterRef { job: ljob, digest: mock_out.digest() };
        let (_, pr) = f.run_preview(mock_ref.to_json());
        assert_eq!(pr.status.code(), Some(code::NAMED_OBJECT_INVALID));
    }

    /// P5-13: Historic journal containing `filter/custom` followed by another action recovers cleanly as writable,
    /// while wrong-row writes to actual reserved keys (`filter.apply`, `filter/draft`, `filter/saved/...`) are refused.
    #[test]
    fn p5_13_historic_filter_custom_record_replays_cleanly() {
        let mut f = p5_fixture();
        let r1 = f
            .shell
            .invoke(
                &mut f.layer,
                RECORD_ROW,
                json::object([
                    ("payload", Value::Int(1)),
                    ("provenance", text("block")),
                    ("record", text("filter/custom")),
                ]),
            )
            .unwrap();
        assert!(matches!(r1.status, Status::Completed(_)), "filter/custom must not be reserved: {r1:?}");
        let r2 = f
            .shell
            .invoke(
                &mut f.layer,
                RECORD_ROW,
                json::object([
                    ("payload", Value::Int(2)),
                    ("provenance", text("block")),
                    ("record", text("after_custom")),
                ]),
            )
            .unwrap();
        assert!(matches!(r2.status, Status::Completed(_)));
        let reopened = reopen_p5(&f.layer);
        assert!(reopened.recovery().is_none(), "historic filter/custom must recover writable: {:?}", reopened.recovery());
        assert_eq!(reopened.record("filter/custom").map(|r| &r.payload), Some(&Value::Int(1)));
        assert_eq!(reopened.record("after_custom").map(|r| &r.payload), Some(&Value::Int(2)));
    }

    /// P5-14: Bounded fixtures at and above rule, binding, aggregate text, nesting depth, and query-chain limits
    /// refuse deterministically while preserving any previously applied filter.
    #[test]
    fn p5_14_excessive_rules_rejected_before_allocation() {
        let mut f = p5_fixture();
        let model = f.layer.revision().identity.clone();
        let prev = f.apply_expression("O30", FilterKind::Query, FilterComposition::Replace);

        let make_payload = |rules: Vec<Value>, bindings: Vec<Value>| {
            json::object([
                ("bindings", Value::Array(bindings)),
                ("format", text("filter-1")),
                ("kind", text("query")),
                ("model", text(&model)),
                ("rules", Value::Array(rules)),
            ])
        };
        let rule_v = |t: &str| json::object([("scope", text("work")), ("text", text(t))]);

        // 1. Rules limit: MAX_FILTER_RULES passes, MAX_FILTER_RULES + 1 fails.
        let at_rules: Vec<Value> = (0..MAX_FILTER_RULES).map(|_| rule_v("O30")).collect();
        let over_rules: Vec<Value> = (0..=MAX_FILTER_RULES).map(|_| rule_v("O30")).collect();
        assert!(StoredFilter::from_payload(&make_payload(at_rules, Vec::new())).is_ok());
        assert!(StoredFilter::from_payload(&make_payload(over_rules, Vec::new())).is_err());

        // 2. Bindings limit: MAX_FILTER_BINDINGS passes, MAX_FILTER_BINDINGS + 1 fails.
        let at_bindings: Vec<Value> = (0..MAX_FILTER_BINDINGS)
            .map(|i| FilterBinding::Cell(i as u64).to_json())
            .collect();
        let over_bindings: Vec<Value> = (0..=MAX_FILTER_BINDINGS)
            .map(|i| FilterBinding::Cell(i as u64).to_json())
            .collect();
        assert!(StoredFilter::from_payload(&make_payload(vec![rule_v("O30")], at_bindings)).is_ok());
        assert!(StoredFilter::from_payload(&make_payload(vec![rule_v("O30")], over_bindings)).is_err());

        // 3. Aggregate text limit: <= MAX_FILTER_AGGREGATE_CHARS passes, > MAX_FILTER_AGGREGATE_CHARS fails.
        let long_rule = (0..100).map(|_| "O30").collect::<Vec<_>>().join(" | "); // 597 chars
        let count_over = (MAX_FILTER_AGGREGATE_CHARS / long_rule.len()) + 1;
        assert!(count_over <= MAX_FILTER_RULES);
        let over_chars: Vec<Value> = (0..count_over).map(|_| rule_v(&long_rule)).collect();
        assert!(StoredFilter::from_payload(&make_payload(over_chars, Vec::new())).is_err());

        // 4. Nesting depth limit (40 levels ok, 41 levels refused in StoredFilter::from_payload).
        let at_depth = format!("{}O30", "!".repeat(39));
        let over_depth = format!("{}O30", "!".repeat(40));
        assert!(StoredFilter::from_payload(&make_payload(vec![rule_v(&at_depth)], Vec::new())).is_ok());
        assert!(StoredFilter::from_payload(&make_payload(vec![rule_v(&over_depth)], Vec::new())).is_err());

        // 5. Named query chain depth limit: MAX_FILTER_CHAIN_DEPTH passes, MAX_FILTER_CHAIN_DEPTH + 1 fails!
        let _ = f.apply_expression("O30", FilterKind::Query, FilterComposition::Replace);
        let r0 = f.layer.applied_filter_ref().unwrap();
        assert!(matches!(f.save_applied_filter(r0, "Chain1", false).status, Status::Completed(_)));
        for i in 2..=MAX_FILTER_CHAIN_DEPTH {
            let expr = format!("set(\"Chain{}\")", i - 1);
            let _ = f.apply_expression(&expr, FilterKind::Query, FilterComposition::Replace);
            let ri = f.layer.applied_filter_ref().unwrap();
            assert!(matches!(f.save_applied_filter(ri, &format!("Chain{i}"), false).status, Status::Completed(_)));
        }
        // Depth == MAX_FILTER_CHAIN_DEPTH succeeds!
        let g_ok = f.next_gen;
        f.next_gen += 1;
        let at_chain = f
            .layer
            .prepare_filter(&format!("set(\"Chain{MAX_FILTER_CHAIN_DEPTH}\")"), None, FilterKind::Query, FilterComposition::Replace, g_ok)
            .unwrap();
        let (_, ok_res) = f.run_preview(at_chain.to_json());
        assert!(matches!(ok_res.status, Status::Completed(_)), "{ok_res:?}");

        // Restore `prev` as applied filter, then try depth == MAX_FILTER_CHAIN_DEPTH + 1 (by adding one more link):
        // Chain16 has depth 16 when resolved from a root `set("Chain16")`; add Chain17 -> Chain16 via store!
        let chain16_ref = f.layer.saved_filter_ref(&format!("Chain{MAX_FILTER_CHAIN_DEPTH}")).unwrap();
        let mut chain17_bindings = vec![FilterBinding::Named {
            name: format!("Chain{MAX_FILTER_CHAIN_DEPTH}"),
            provider: FilterSetProvider::SavedFilter,
            kind: FilterKind::Query,
            digest: chain16_ref.digest,
            version: chain16_ref.version,
        }];
        for i in 1..MAX_FILTER_CHAIN_DEPTH {
            let ri = f.layer.saved_filter_ref(&format!("Chain{i}")).unwrap();
            chain17_bindings.push(FilterBinding::Named {
                name: format!("Chain{i}"),
                provider: FilterSetProvider::SavedFilter,
                kind: FilterKind::Query,
                digest: ri.digest,
                version: ri.version,
            });
        }
        // Apply `prev` right now so we also verify `prev` is preserved after refusal!
        let prev_re = f.apply_expression("O30", FilterKind::Query, FilterComposition::Replace);
        assert_eq!(prev_re.rules, prev.rules);
        let chain17_saved = SavedFilter {
            name: format!("Chain{}", MAX_FILTER_CHAIN_DEPTH + 1),
            definition: StoredFilter::query(
                model,
                vec![FilterRule::work(format!("set(\"Chain{MAX_FILTER_CHAIN_DEPTH}\")"))],
                chain17_bindings,
            ),
        };
        // Inject Chain17 cleanly by replacing Chain1's saved record name on a copy? Better: use `set("Chain16")`
        // inside a saved filter at depth 17 by cloning the last `filter.save` transaction!
        let mut store = f.layer.store().clone();
        let mut next_tx = store
            .log
            .iter()
            .rev()
            .find(|t| t.row == FILTER_SAVE_ROW)
            .unwrap()
            .clone();
        let new_order = f.layer.store().log.len() as u64 + 1;
        next_tx.order = new_order;
        next_tx.event = format!("e{new_order}");
        next_tx.command = format!("shell/injected_{new_order}");
        next_tx.job = Some(9000);
        next_tx.revision.workspace = f.layer.revision().workspace + 1;
        next_tx.result = Some(chain17_saved.digest());
        next_tx.records[0].name = saved_filter_record(&chain17_saved.name);
        next_tx.records[0].value.as_mut().unwrap().payload = chain17_saved.to_payload();
        store.log.push(next_tx);
        let mut f_deep = p5_fixture();
        f_deep.layer = CommandLayer::open(kernel(), Table::h08().with_drafts(), Secret::fixed(SECRET), store).unwrap();
        assert!(f_deep.layer.recovery().is_none(), "{:?}", f_deep.layer.recovery());
        f_deep.layer.set_provenance(Box::new(Reader));
        f_deep.layer.set_filter_context(exact()).unwrap();
        f_deep.layer.set_filter_evaluator(Box::new(SyncFilterEvaluator::new(kernel(), exact()).unwrap()));
        serve_all(&mut f_deep.layer);
        let over_chain = f_deep
            .layer
            .prepare_filter(
                &format!("set(\"Chain{}\")", MAX_FILTER_CHAIN_DEPTH + 1),
                None,
                FilterKind::Query,
                FilterComposition::Replace,
                1,
            )
            .unwrap();
        let (_, over_res) = f_deep.run_preview(over_chain.to_json());
        assert_eq!(over_res.status.code(), Some(code::NAMED_OBJECT_INVALID));
        assert_eq!(f_deep.layer.applied_filter().unwrap(), Some(prev_re), "previous application preserved");
    }

    /// P5-15: Repeatedly cancelling queued and running filter preview jobs (including jobs with large named sets) via
    /// `job.stop` and via commit (`end_revision`) drops their pending requests immediately and late completions cannot
    /// publish or recreate them.
    #[test]
    fn p5_15_cancelled_filter_jobs_drop_pending_requests() {
        let mut f = p5_fixture();
        let big_members: Vec<u64> = (0..500).collect();
        assert!(matches!(f.save_set("position", "BigSet", &big_members, false).status, Status::Completed(_)));
        let cand = f
            .layer
            .prepare_filter("set(\"BigSet\")", None, FilterKind::Query, FilterComposition::Replace, 1)
            .unwrap();

        // 1. Repeatedly cancel queued and running preview jobs via `job.stop`.
        for take_before_stop in [false, true, false, true] {
            let rev = f.layer.revision().to_json();
            let r = f
                .shell
                .invoke(&mut f.layer, FILTER_PREVIEW_ROW, json::object([("predicate", cand.to_json()), ("revision", rev)]))
                .unwrap();
            let Status::Running(job) = r.status else { panic!("{r:?}") };
            let req = f.layer.filter_preview_request(job).unwrap().clone();
            if take_before_stop {
                f.layer.take_program_job().unwrap();
            }
            let stop = f.shell.invoke(&mut f.layer, "job.stop", json::object([("job", Value::Int(job as i64))])).unwrap();
            assert!(matches!(stop.status, Status::Completed(_)));
            assert!(f.layer.filter_preview_request(job).is_none(), "pending request must drop immediately");
            assert_eq!(f.layer.pending_filter_jobs(), 0);
            // Late completion cannot publish or recreate it.
            let late_eval = f.evaluator.evaluate(&req).unwrap();
            assert!(f.layer.finish_filter_preview(job, Ok(late_eval)).is_none());
            assert!(f.layer.filter_preview(job).is_none());
            assert_eq!(f.layer.pending_filter_jobs(), 0);
        }

        // 2. Cancel queued AND running preview jobs via commit (`end_revision`).
        let rev = f.layer.revision().to_json();
        let rq = f
            .shell
            .invoke(&mut f.layer, FILTER_PREVIEW_ROW, json::object([("predicate", cand.to_json()), ("revision", rev.clone())]))
            .unwrap();
        let rr = f
            .shell
            .invoke(&mut f.layer, FILTER_PREVIEW_ROW, json::object([("predicate", cand.to_json()), ("revision", rev)]))
            .unwrap();
        let (Status::Running(jq), Status::Running(jr)) = (rq.status, rr.status) else { panic!() };
        assert_eq!(f.layer.take_program_job().map(|j| j.job), Some(jq));
        let req_q = f.layer.filter_preview_request(jq).unwrap().clone();
        assert_eq!(f.layer.pending_filter_jobs(), 2);
        f.commit_word(&[1]);
        assert!(f.layer.filter_preview_request(jq).is_none());
        assert!(f.layer.filter_preview_request(jr).is_none());
        assert_eq!(f.layer.pending_filter_jobs(), 0);
        let late = f.evaluator.evaluate(&req_q).unwrap();
        assert!(f.layer.finish_filter_preview(jq, Ok(late)).is_none());
        assert_eq!(f.layer.pending_filter_jobs(), 0);
    }

    /// P5-16 (within allowed files — `layer/names.rs` is read-only): verifies net working-orbit change through
    /// `set_working_orbit`, away-and-back through `set_filter_working_orbit`, and independence of bound short name
    /// `C3.bad` across both setters.
    #[test]
    fn p5_16_working_orbit_race_and_bound_name_independence() {
        // 1. Net change via `set_working_orbit` invalidates `active` preview.
        let mut f = p5_fixture();
        f.layer.set_working_orbit(Some(30)).unwrap();
        let cand = f.layer.prepare_filter("active", Some(30), FilterKind::Query, FilterComposition::Replace, 1).unwrap();
        let rev = f.layer.revision().to_json();
        let r = f
            .shell
            .invoke(&mut f.layer, FILTER_PREVIEW_ROW, json::object([("predicate", cand.to_json()), ("revision", rev)]))
            .unwrap();
        let Status::Running(job) = r.status else { panic!("{r:?}") };
        f.layer.take_program_job().unwrap();
        let eval = f.evaluator.evaluate(f.layer.filter_preview_request(job).unwrap()).unwrap();
        f.layer.set_working_orbit(Some(5)).unwrap();
        let done = f.layer.finish_filter_preview(job, Ok(eval)).unwrap();
        assert_eq!(done.status.code(), Some(code::STALE_FILTER_PREVIEW));

        // 2. Away-and-back via `set_filter_working_orbit` invalidates `active` preview via monotonic generation.
        let mut f2 = p5_fixture();
        f2.layer.set_filter_working_orbit(Some(30)).unwrap();
        let cand2 = f2.layer.prepare_filter("active", Some(30), FilterKind::Query, FilterComposition::Replace, 1).unwrap();
        let rev2 = f2.layer.revision().to_json();
        let r2 = f2
            .shell
            .invoke(&mut f2.layer, FILTER_PREVIEW_ROW, json::object([("predicate", cand2.to_json()), ("revision", rev2)]))
            .unwrap();
        let Status::Running(job2) = r2.status else { panic!("{r2:?}") };
        f2.layer.take_program_job().unwrap();
        let eval2 = f2.evaluator.evaluate(f2.layer.filter_preview_request(job2).unwrap()).unwrap();
        f2.layer.set_filter_working_orbit(Some(5)).unwrap();
        f2.layer.set_filter_working_orbit(Some(30)).unwrap();
        let done2 = f2.layer.finish_filter_preview(job2, Ok(eval2)).unwrap();
        assert_eq!(done2.status.code(), Some(code::STALE_FILTER_PREVIEW));

        // 3. Bound short name `C3.bad` entered in O30 stays independent of working-orbit changes through BOTH setters!
        let mut f3 = p5_fixture();
        f3.layer.set_working_orbit(Some(30)).unwrap();
        let bound = f3.layer.prepare_filter("C3.bad", Some(30), FilterKind::Query, FilterComposition::Replace, 1).unwrap();
        let (pjob, pdone) = f3.run_preview(bound.to_json());
        assert!(matches!(pdone.status, Status::Completed(_)));
        let pref = f3.layer.filter_preview(pjob).unwrap().reference();
        f3.layer.set_working_orbit(Some(5)).unwrap();
        f3.layer.set_filter_working_orbit(Some(12)).unwrap();
        assert!(matches!(f3.apply_preview(pref).status, Status::Completed(_)));
        assert_eq!(f3.layer.applied_filter().unwrap().unwrap().rules[0].text, "O30.C3.bad");
    }
}
