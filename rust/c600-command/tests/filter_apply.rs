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
const PLAY: &str = "grip.select";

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

    /// A job of `grip.select`, a stored row whose undo class is `none`, whose output writes `payload` to `name`: no
    /// undo reaches the write.
    fn play(&mut self, name: &str, payload: Value) -> Receipt {
        let job = self.start(PLAY, json::object([("cap", Value::Int(1)), ("frame", Value::Int(0))]));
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

    /// The undo or redo of the solver's last change of a record.
    fn step(&mut self, direction: Direction) -> Receipt {
        let hint = self.layer.desk_hint(direction).expect("an eligible target");
        let row = if direction == Direction::Undo { "desk.undo" } else { "desk.redo" };
        self.shell.invoke(&mut self.layer, row, json::object([("hint", hint.to_json())])).unwrap()
    }

    /// The record's version and value as the layer holds it.
    fn record(&self, name: &str) -> (u64, Option<Value>) {
        let record = self.layer.records().get(name).cloned().unwrap_or_default();
        (record.version, record.value.map(|value| value.payload.clone()))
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
/// predicate prepared before the reopen previews and applies after it. No opening gives a filter's job the ID of
/// another opening's; the reference from before the reopen stays stale for the hint and the shell, and only the new
/// reference applies.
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
    assert_ne!(job_of(&again), job_of(&preview), "an opening's jobs have IDs of their own");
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
    let top = f.layer.desk_hint(Direction::Undo).map(|hint| hint.target);
    let job = f.start(WORKSPACE_APPLY, json::object([]));
    assert!(completed(&f.finish(job, JobOutput::of(Value::Null))));
    assert_eq!(f.layer.desk_hint(Direction::Undo).map(|hint| hint.target), top);
    let g = reopen(&f.layer);
    assert_eq!(g.desk_hint(Direction::Undo), f.layer.desk_hint(Direction::Undo));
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
        let below = f.layer.desk_hint(Direction::Undo).map(|hint| hint.target);
        assert!(completed(&f.workspace_apply(&[(FILTERED, letters(&[7]))])));
        if undone {
            assert!(committed(&f.step(Direction::Undo)));
            assert!(f.layer.desk_hint(Direction::Redo).is_some());
        }
        let args = if writer == LAYER { layer_args(1, 2) } else { json::object([]) };
        let job = f.start(writer, args);
        assert!(completed(&f.finish(job, output(Value::Null, &[(FILTERED, letters(&[9]))]))));
        assert_eq!(f.record(FILTERED).1, Some(letters(&[9])), "{writer} {undone}");
        assert!(f.layer.desk_hint(Direction::Redo).is_none(), "{writer} {undone}");
        let g = reopen(&f.layer);
        for direction in [Direction::Undo, Direction::Redo] {
            assert_eq!(g.desk_hint(direction), f.layer.desk_hint(direction), "{writer} {undone} {direction:?}");
        }
        assert!(committed(&f.step(Direction::Undo)));
        let applied = if undone { None } else { Some(letters(&[7])) };
        assert_eq!(f.record(FILTERED).1, applied, "{writer} {undone}: the job's undo");
        if !undone {
            assert!(committed(&f.step(Direction::Undo)));
            assert_eq!(f.record(FILTERED).1, None, "{writer}: the apply's undo");
        }
        assert_eq!(f.layer.desk_hint(Direction::Undo).map(|hint| hint.target), below, "{writer} {undone}");
        assert_eq!(f.record("w").1, Some(letters(&[1])), "{writer} {undone}");
    }
}

/// The cut runs on through the other records of a workspace completion it drops.
#[test]
fn a_cut_runs_on_through_the_other_records_of_an_applied_filter() {
    for case in ["plain", "written after", "undone"] {
        let mut f = fixture();
        let top = |f: &Fixture| f.layer.desk_hint(Direction::Undo).map(|hint| hint.target);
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
        assert!(f.layer.desk_hint(Direction::Redo).is_none(), "{case}");
        let g = reopen(&f.layer);
        for direction in [Direction::Undo, Direction::Redo] {
            assert_eq!(g.desk_hint(direction), f.layer.desk_hint(direction), "{case} {direction:?}");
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
    let top = |f: &Fixture| f.layer.desk_hint(Direction::Undo).map(|hint| hint.target);
    let _predicate = f.predicate(letters(&[1]));
    assert!(completed(&f.write("w", letters(&[1]))));
    let below = top(&f);
    assert!(completed(&f.workspace_apply(&[(FILTERED, letters(&[7])), ("z", letters(&[8]))])));
    assert!(completed(&f.write("z", letters(&[3]))));
    assert!(committed(&f.step(Direction::Undo)));
    assert!(committed(&f.step(Direction::Undo)));
    assert_eq!((f.record("z").1, f.record(FILTERED).1), (None, None));
    assert!(f.layer.desk_hint(Direction::Redo).is_some());
    assert!(completed(&f.play(FILTERED, letters(&[9]))));
    assert!(f.layer.desk_hint(Direction::Redo).is_none(), "both undone actions leave the redo stack");
    assert_eq!(top(&f), below);
    let g = reopen(&f.layer);
    for direction in [Direction::Undo, Direction::Redo] {
        assert_eq!(g.desk_hint(direction), f.layer.desk_hint(direction), "{direction:?}");
    }
}

/// CT-LG3-03 and CT-LB7-01 (multi-record workspace completion undo/redo on its dedicated workspace test row).
#[test]
fn an_applied_filter_undoes_and_redoes_in_the_workspace() {
    let mut f = fixture();
    let _predicate = f.predicate(letters(&[1]));
    let first = f.layer.desk_hint(Direction::Undo).map(|hint| hint.target);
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
        assert_eq!(g.desk_hint(direction), f.layer.desk_hint(direction), "{direction:?}");
    }

    assert!(committed(&f.step(Direction::Redo)));
    assert_eq!((f.record(FILTERED), f.record("count")), ((4, Some(letters(&[7]))), (3, Some(letters(&[5])))));
    assert_eq!(f.layer.revision().workspace, workspace + 2);
    let g = reopen(&f.layer);
    assert_eq!(g.records(), f.layer.records());
    for direction in [Direction::Undo, Direction::Redo] {
        assert_eq!(g.desk_hint(direction), f.layer.desk_hint(direction), "{direction:?}");
    }

    assert!(committed(&f.step(Direction::Undo)));
    assert!(committed(&f.step(Direction::Undo)));
    assert_eq!((f.record(FILTERED), f.record("count")), ((6, None), (4, None)));
    assert_eq!(f.layer.desk_hint(Direction::Undo).map(|hint| hint.target), first, "the predicate's completion");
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
        AppliedFilterState, CanonicalObjectRef, CheckedEvaluation, CommandLayer, Completion, CompletionKind, CountPair,
        Direction, Error, FilterBinding, FilterComposition, FilterDisplayPolicy, FilterEvaluator, FilterKind,
        FilterPreviewRequest, FilterRef, FilterReport, FilterRule, FilterUnavailable, HeadlessFrames, JobOutput, Kind,
        MemberSets, MemoryStore, Object, Overlay, Receipt, RecordValue, RuleScope, SavedFilter, SavedSet, Secret,
        Shell, Status, StoredFilter, StoredFilterError, SyncFilterEvaluator, Table, FILTER_APPLY_RECORD,
        FILTER_APPLY_ROW, FILTER_DRAFT_RECORD, FILTER_EDIT_ROW, FILTER_LOAD_ROW, FILTER_PRESET_ROW, FILTER_PREVIEW_ROW,
        FILTER_SAVE_ROW, MAX_FILTER_AGGREGATE_CHARS, MAX_FILTER_BINDINGS, MAX_FILTER_CHAIN_DEPTH, MAX_FILTER_RULES,
        RECORD_ROW, SET_SAVE_RECORD, SET_SAVE_ROW, STRUCTURE_LAYER_ROW,
    };
    use c600_jumble::Context;
    use c600_kernel::json::{self, Value};
    use c600_kernel::PIECES;

    use super::{kernel, repository, word, Reader, SECRET};

    fn exact() -> Arc<Context> {
        static CONTEXT: OnceLock<Arc<Context>> = OnceLock::new();
        CONTEXT
            .get_or_init(|| Arc::new(Context::load(&repository().join("assets")).expect("exact context loads")))
            .clone()
    }

    /// The library's evaluator, whose tables all the tests share.
    fn evaluator() -> Arc<SyncFilterEvaluator> {
        static EVALUATOR: OnceLock<Arc<SyncFilterEvaluator>> = OnceLock::new();
        EVALUATOR.get_or_init(|| Arc::new(SyncFilterEvaluator::new(kernel(), exact()).unwrap())).clone()
    }

    struct Shared;

    impl FilterEvaluator for Shared {
        fn evaluate(&self, request: &FilterPreviewRequest) -> Result<CheckedEvaluation, Error> {
            evaluator().evaluate(request)
        }

        fn exact_context(&self) -> Option<Arc<Context>> {
            evaluator().exact_context()
        }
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
            records: [(name.to_owned(), RecordValue { payload, provenance: "block".to_owned() })].into_iter().collect(),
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
        layer.set_filter_evaluator(Box::new(Shared));
        serve_all(&mut layer);
        P5Fixture {
            layer,
            shell: Shell::new(Secret::fixed(SECRET), "shell"),
            frames: HeadlessFrames::new(),
            evaluator: evaluator(),
            next_gen: 1,
        }
    }

    impl P5Fixture {
        /// The solver switches to work on `orbit`.
        fn work_on(&mut self, orbit: usize) {
            let args = json::object([("orbit", Value::Int(orbit as i64))]);
            let switched = self.shell.invoke(&mut self.layer, "orbit.switch", args).unwrap();
            assert!(matches!(switched.status, Status::Completed(_)), "{switched:?}");
        }
    }

    fn reopen_p5(layer: &CommandLayer) -> CommandLayer {
        let store = layer.store().clone();
        let mut reopened =
            CommandLayer::open(kernel(), Table::h08().with_drafts(), Secret::fixed(SECRET), store).unwrap();
        reopened.set_provenance(Box::new(Reader));
        reopened.set_filter_context(exact()).unwrap();
        reopened.set_filter_evaluator(Box::new(Shared));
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
            self.layer.finish_program_job_with(job, Ok(out_record(FILTER_APPLY_RECORD, preview_ref))).unwrap()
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
            assert!(self.layer.take_program_job_where(|program| program.job == job).is_some());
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
            self.layer.finish_program_job_with(job, Ok(out_record(FILTER_SAVE_ROW, Value::Null))).unwrap()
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
            ("bindings", Value::Array(vec![json::object([("id", Value::Int(30)), ("kind", text("orbit"))])])),
            ("format", text("filter-1")),
            ("kind", text("query")),
            ("model", text(&model)),
            ("rules", Value::Array(vec![json::object([("scope", text("work")), ("text", text("O30 & !solved"))])])),
        ]);
        let decoded = StoredFilter::from_payload_for_model(&example, &model).expect("valid query");
        assert_eq!(decoded.to_payload(), example);
        assert_eq!(decoded.kind, FilterKind::Query);
        assert_eq!(decoded.rules, vec![FilterRule::work("O30 & !solved")]);
        assert_eq!(decoded.bindings, vec![FilterBinding::Orbit(30)]);

        // Valid frozen identity and position round-trips: the persisted form keeps the work and the reference IDs.
        let ids = |ids: &[i64]| Value::Array(ids.iter().map(|&id| Value::Int(id)).collect());
        let frozen = |kind: &str, bound: &str, rule: &str, members: &[i64], references: &[i64]| {
            json::object([
                ("bindings", Value::Array(vec![json::object([("id", Value::Int(1000)), ("kind", text(bound))])])),
                ("format", text("filter-1")),
                ("kind", text(kind)),
                ("members", ids(members)),
                ("model", text(&model)),
                ("references", ids(references)),
                ("revision", f.layer.revision().to_json()),
                ("rules", Value::Array(vec![json::object([("scope", text("work")), ("text", text(rule))])])),
            ])
        };
        let payload = frozen("identity", "piece", "O30.C3.bad", &[1000], &[]);
        let frozen_id = StoredFilter::from_payload_for_model(&payload, &model).unwrap();
        assert_eq!(frozen_id.to_payload(), payload);
        assert_eq!(frozen_id.members.as_deref(), Some(&[1000][..]));
        assert_eq!(frozen_id.references.as_deref(), Some(&[][..]));
        let payload = frozen("position", "position", "@O30.C3.bad", &[], &[1000]);
        let frozen_pos = StoredFilter::from_payload_for_model(&payload, &model).unwrap();
        assert_eq!(frozen_pos.to_payload(), payload);
        assert_eq!(frozen_pos.references.as_deref(), Some(&[1000][..]));
        let shared = frozen("position", "position", "@O30.C3.bad", &[1000], &[1000]);
        assert!(matches!(StoredFilter::from_payload(&shared), Err(StoredFilterError::Malformed(_))), "both scopes");

        // Legacy layer predicate decoding: cell 2, layer 1 -> `layer(C3, L1)`.
        assert_eq!(
            decode_legacy_layer_predicate(&json::object([("cell", int_val(2)), ("layer", int_val(1))])),
            Some((2, 1))
        );
        assert_eq!(legacy_layer_text(2, 1), "layer(C3, L1)");
        assert_eq!(StoredFilter::from_legacy_layer(&model, 2, 1).as_layer_predicate(), Some((2, 1)));
        assert_eq!(decode_legacy_layer_predicate(&json::object([("cell", int_val(600)), ("layer", int_val(1))])), None);
        assert_eq!(decode_legacy_layer_predicate(&json::object([("cell", int_val(2)), ("layer", int_val(16))])), None);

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
                    json::object([("payload", Value::Null), ("provenance", text("block")), ("record", text(name))]),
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
        let hint = f.layer.desk_hint(Direction::Undo).unwrap();
        let r = f.shell.invoke(&mut f.layer, "desk.undo", json::object([("hint", hint.to_json())])).unwrap();
        assert!(matches!(r.status, Status::Committed(_)));
        assert_eq!(f.layer.applied_filter().unwrap(), Some(def1.clone()));
        assert_eq!(f.mechanics(), before_mech);

        f.layer = reopen_p5(&f.layer);
        f.shell = Shell::new(Secret::fixed(SECRET), "shell");
        assert_eq!(f.layer.applied_filter().unwrap(), Some(def1.clone()));
        assert_eq!(f.mechanics(), before_mech);

        // Redo on the REOPENED layer restores def2 and survives another reopen!
        let hint = f.layer.desk_hint(Direction::Redo).unwrap();
        let r = f.shell.invoke(&mut f.layer, "desk.redo", json::object([("hint", hint.to_json())])).unwrap();
        assert!(matches!(r.status, Status::Committed(_)));
        assert_eq!(f.layer.applied_filter().unwrap(), Some(def2.clone()));
        assert_eq!(reopen_p5(&f.layer).applied_filter().unwrap(), Some(def2));
        assert_eq!(f.mechanics(), before_mech);

        // Undoing both on the reopened layer returns to no applied filter.
        for _ in 0..2 {
            let hint = f.layer.desk_hint(Direction::Undo).unwrap();
            let r = f.shell.invoke(&mut f.layer, "desk.undo", json::object([("hint", hint.to_json())])).unwrap();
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
        let r = f.shell.invoke(&mut f.layer, FILTER_EDIT_ROW, json::object([("predicate", cand.to_json())])).unwrap();
        let Status::Running(edit_job) = r.status else { panic!("{r:?}") };
        f.layer.take_program_job().unwrap();
        let done = f.layer.finish_program_job_with(edit_job, Ok(out_record(FILTER_DRAFT_RECORD, Value::Null))).unwrap();
        assert!(matches!(done.status, Status::Completed(_)));
        assert_eq!(f.layer.applied_filter().unwrap(), None, "filter.edit must not change active filter");
        let draft = f.layer.draft_filter().expect("staged draft");
        assert_eq!(draft.definition.rules, vec![FilterRule::work("O30 & cell(C3)")]);

        // 3. `filter.preview` via `SyncFilterEvaluator`: O30 & cell(C3) = 24 pieces / 48 slots.
        let edit_ref = FilterRef { job: edit_job, digest: draft.digest() };
        let (pjob, pdone) = f.run_preview(edit_ref.to_json());
        assert!(matches!(pdone.status, Status::Completed(_)), "{pdone:?}");
        let preview = f.layer.filter_preview(pjob).expect("kept preview").clone();
        assert_eq!(preview.counts().matched, CountPair { pieces: 24, slots: 48 });
        assert_eq!(f.layer.applied_filter().unwrap(), None, "filter.preview must not change active filter");

        // Cross-check cell 2, layer 1 (`layer(C3, L1)`) against `CommandLayer::layer_counts(2, 1)`.
        let layer_cand =
            f.layer.prepare_filter("layer(C3, L1)", None, FilterKind::Query, FilterComposition::Replace, 2).unwrap();
        let (ljob, ldone) = f.run_preview(layer_cand.to_json());
        assert!(matches!(ldone.status, Status::Completed(_)));
        let kernel_counts = f.layer.layer_counts(2, 1).unwrap();
        assert_eq!(
            f.layer.filter_preview(ljob).unwrap().counts().matched,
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
            let done = f.layer.finish_program_job_with(j, Ok(out_record(FILTER_DRAFT_RECORD, Value::Null))).unwrap();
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
        assert_eq!(
            f.save_applied_filter(applied_ref.clone(), "Edges", false).status.code(),
            Some(code::SAVED_SET_EXISTS)
        );
        assert!(matches!(f.save_applied_filter(applied_ref, "Edges", true).status, Status::Completed(_)));

        let saved_ref = f.layer.saved_filter_ref("Edges").expect("saved ref");
        let r = f.shell.invoke(&mut f.layer, FILTER_LOAD_ROW, json::object([("filter", saved_ref.to_json())])).unwrap();
        let Status::Running(ljob) = r.status else { panic!("{r:?}") };
        f.layer.take_program_job().unwrap();
        assert!(matches!(
            f.layer.finish_program_job_with(ljob, Ok(out_record(FILTER_DRAFT_RECORD, Value::Null))).unwrap().status,
            Status::Completed(_)
        ));
        assert_eq!(f.layer.draft_filter().unwrap().composition, FilterComposition::Replace);
        assert_eq!(f.layer.applied_filter().unwrap(), Some(applied_def));
        assert_eq!(f.mechanics(), before_mech);
    }

    #[test]
    fn fabricated_or_prior_epoch_candidate_is_refused() {
        let mut f = p5_fixture();
        let cand = f.layer.prepare_filter("O30", None, FilterKind::Query, FilterComposition::Replace, 1).unwrap();

        // Fabricated job ID and wrong digest are refused on edit, preview, and save.
        let fake_job = FilterRef { job: 999, digest: cand.digest.clone() };
        let bad_digest = FilterRef { job: cand.job, digest: "0".repeat(64) };
        for bad in [&fake_job, &bad_digest] {
            let r =
                f.shell.invoke(&mut f.layer, FILTER_EDIT_ROW, json::object([("predicate", bad.to_json())])).unwrap();
            assert_eq!(r.status.code(), Some(code::NAMED_OBJECT_INVALID));
            let (_, r) = f.run_preview(bad.to_json());
            assert_eq!(r.status.code(), Some(code::NAMED_OBJECT_INVALID));
            assert_eq!(
                f.save_applied_filter(bad.clone(), "Bad", false).status.code(),
                Some(code::NAMED_OBJECT_INVALID)
            );
        }

        // Candidate from a prior epoch is retired on restart and refused.
        f.layer.restart(Secret::fixed([11; 32]));
        f.shell = Shell::new(Secret::fixed([11; 32]), "shell");
        let (_, r) = f.run_preview(cand.to_json());
        assert_eq!(r.status.code(), Some(code::NAMED_OBJECT_INVALID));

        // Candidate eviction past bounded capacity (64): earliest candidate is retired and refused.
        let first = f.layer.prepare_filter("O00", None, FilterKind::Query, FilterComposition::Replace, 1).unwrap();
        for g in 2..=66 {
            f.layer.prepare_filter("O00", None, FilterKind::Query, FilterComposition::Replace, g).unwrap();
        }
        let (_, r) = f.run_preview(first.to_json());
        assert_eq!(r.status.code(), Some(code::NAMED_OBJECT_INVALID));
    }

    #[test]
    fn dependencies_are_captured_before_dispatch() {
        let mut f = p5_fixture();
        f.work_on(30);
        let cand =
            f.layer.prepare_filter("active", Some(30), FilterKind::Query, FilterComposition::Replace, 1).unwrap();

        let args = json::object([("predicate", cand.to_json()), ("revision", f.layer.revision().to_json())]);
        let r = f.shell.invoke(&mut f.layer, FILTER_PREVIEW_ROW, args).unwrap();
        let Status::Running(job) = r.status else { panic!("{r:?}") };
        assert_eq!(f.layer.take_program_job().map(|j| j.job), Some(job));
        let request = f.layer.filter_preview_request(job).expect("captured before dispatch").clone();
        assert_eq!(request.working_orbit(), Some(30));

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
        f.work_on(5);
        finish_barrier.wait();

        let worker_eval = worker.join().unwrap().unwrap();
        // Worker counted O30 (captured before dispatch), not O05!
        let o30_pieces = exact().model.orbit_id.iter().filter(|&&o| o == 30).count();
        assert_eq!(worker_eval.counts().matched.pieces, o30_pieces);

        // Completion revalidates basis, rejects the stale result, and never keeps it for apply.
        let done = f.layer.finish_filter_preview(FilterReport::evaluated(worker_eval)).unwrap();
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
                f.work_on(30);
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
                let cand =
                    f.layer.prepare_filter(expr, Some(30), FilterKind::Query, FilterComposition::Replace, 1).unwrap();

                let mutate = |f: &mut P5Fixture| match mutation {
                    Mutation::WorkingOrbit => f.work_on(5),
                    Mutation::Selected => f.layer.set_selected_piece(Some(1001)).unwrap(),
                    Mutation::Protection => {
                        let r = f
                            .shell
                            .invoke(
                                &mut f.layer,
                                "protection.orbit.set",
                                json::object([("orbits", Value::Array(vec![Value::Int(0)]))]),
                            )
                            .unwrap();
                        assert!(matches!(r.status, Status::Completed(_)));
                    }
                    Mutation::SavedSet => {
                        assert!(matches!(
                            f.save_set("identity", "S", &[1000, 1001], true).status,
                            Status::Completed(_)
                        ));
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
                    let named = request.handle();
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
                    let done = f.layer.finish_filter_preview(named.report(res)).unwrap();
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
                    let done =
                        f.layer.finish_program_job_with(ajob, Ok(out_record(FILTER_APPLY_RECORD, pref))).unwrap();
                    assert_eq!(done.status.code(), Some(code::STALE_FILTER_PREVIEW), "apply race {mutation:?}");
                    assert_eq!(f.layer.applied_filter().unwrap(), None, "apply race {mutation:?}");
                }
            }
        }

        // Unrelated edits (working orbit, selection, protection, unread workspace record) do NOT invalidate a preview
        // of `O30 & cell(C3)`.
        let mut f = p5_fixture();
        let cand =
            f.layer.prepare_filter("O30 & cell(C3)", None, FilterKind::Query, FilterComposition::Replace, 1).unwrap();
        let (pjob, pdone) = f.run_preview(cand.to_json());
        assert!(matches!(pdone.status, Status::Completed(_)));
        let pref = f.layer.filter_preview(pjob).unwrap().reference();
        f.work_on(12);
        f.layer.set_selected_piece(Some(1000)).unwrap();
        assert!(matches!(
            f.shell
                .invoke(
                    &mut f.layer,
                    "protection.orbit.set",
                    json::object([("orbits", Value::Array(vec![Value::Int(0)]))])
                )
                .unwrap()
                .status,
            Status::Completed(_)
        ));
        assert!(matches!(
            f.shell
                .invoke(
                    &mut f.layer,
                    RECORD_ROW,
                    json::object([
                        ("payload", Value::Int(1)),
                        ("provenance", text("block")),
                        ("record", text("notes"))
                    ]),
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
                let named = request.handle();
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
                let done = f.layer.finish_filter_preview(named.report(handle.join().unwrap())).unwrap();
                assert_eq!(done.status.code(), Some(code::STALE_FILTER_PREVIEW));
                assert!(f.layer.filter_preview(job).is_none());
            } else {
                let (pjob, pdone) = f.run_preview(cand.to_json());
                assert!(matches!(pdone.status, Status::Completed(_)));
                let pref = f.layer.filter_preview(pjob).unwrap().reference();
                let r =
                    f.shell.invoke(&mut f.layer, FILTER_APPLY_ROW, json::object([("preview", pref.clone())])).unwrap();
                let Status::Running(ajob) = r.status else { panic!("{r:?}") };
                f.layer.take_program_job().unwrap();
                assert!(matches!(f.save_set("identity", "Same", &[1000], true).status, Status::Completed(_)));
                let done = f.layer.finish_program_job_with(ajob, Ok(out_record(FILTER_APPLY_RECORD, pref))).unwrap();
                assert_eq!(done.status.code(), Some(code::STALE_FILTER_PREVIEW));
                assert_eq!(f.layer.applied_filter().unwrap(), None);
            }
        }
    }

    #[test]
    fn prior_session_result_cannot_publish() {
        let mut f = p5_fixture();
        let cand =
            f.layer.prepare_filter("O30 & cell(C3)", None, FilterKind::Query, FilterComposition::Replace, 1).unwrap();
        let args = json::object([("predicate", cand.to_json()), ("revision", f.layer.revision().to_json())]);
        let r = f.shell.invoke(&mut f.layer, FILTER_PREVIEW_ROW, args).unwrap();
        let Status::Running(job) = r.status else { panic!("{r:?}") };
        let old_epoch = f.layer.revision().epoch;
        f.layer.take_program_job().unwrap();
        let request = f.layer.filter_preview_request(job).unwrap().clone();
        let named = request.handle();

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
        assert!(f.layer.finish_filter_preview(named.report(res)).is_none(), "retired job cannot publish");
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
        let q2_cand =
            f.layer.prepare_filter("set(\"Q2\")", None, FilterKind::Query, FilterComposition::Replace, gen).unwrap();
        let (pjob, pdone) = f.run_preview(q2_cand.to_json());
        assert!(matches!(pdone.status, Status::Completed(_)));
        assert_eq!(f.layer.filter_preview(pjob).unwrap().counts().matched.pieces, 1);

        // After twisting so piece 1000 leaves position 1000: IdSet follows piece 1000 to its new position, while
        // PosSet stays at position 1000, so Q2 = IdSet | PosSet now matches 2 distinct positions!
        f.commit_word(&[moving_gen]);
        let (pjob2, pdone2) = f.run_preview(q2_cand.to_json());
        assert!(matches!(pdone2.status, Status::Completed(_)));
        assert_eq!(f.layer.filter_preview(pjob2).unwrap().counts().matched.pieces, 2);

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
        let q2_ambig =
            f.layer.prepare_filter("set(\"Q2\")", None, FilterKind::Query, FilterComposition::Replace, gen).unwrap();
        let (_, r) = f.run_preview(q2_ambig.to_json());
        assert_eq!(r.status.code(), Some(code::NAMED_OBJECT_INVALID), "ambiguous provider must fail");

        // 6. A dependency cycle (`CycA -> CycB -> CycA`) is refused at the save that would close it.
        let mut f2 = p5_fixture();
        let _ = f2.apply_expression("O30", FilterKind::Query, FilterComposition::Replace);
        let r_b = f2.layer.applied_filter_ref().unwrap();
        assert!(matches!(f2.save_applied_filter(r_b, "CycB", false).status, Status::Completed(_)));
        let _ = f2.apply_expression("set(\"CycB\")", FilterKind::Query, FilterComposition::Replace);
        let r_a = f2.layer.applied_filter_ref().unwrap();
        assert!(matches!(f2.save_applied_filter(r_a, "CycA", false).status, Status::Completed(_)));
        let _ = f2.apply_expression("set(\"CycA\")", FilterKind::Query, FilterComposition::Replace);
        let closing = f2.layer.applied_filter_ref().unwrap();
        let (records, log) = (f2.layer.records().clone(), f2.layer.store().log.len());
        let r = f2.save_applied_filter(closing, "CycB", true);
        assert_eq!(r.status.code(), Some(code::NAMED_OBJECT_INVALID), "cycle must be refused: {r:?}");
        assert_eq!((f2.layer.records(), f2.layer.store().log.len()), (&records, log));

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
        assert!(matches!(
            f3.apply_preview(f3.layer.filter_preview(pjob2).unwrap().reference()).status,
            Status::Completed(_)
        ));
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
        assert_eq!(
            f.save_applied_filter(applied_ref.clone(), "Edges", false).status.code(),
            Some(code::SAVED_SET_EXISTS)
        );

        // One-use approval is consumed by the next invocation of `filter.save` even if that invocation fails!
        f.layer.approve_filter_save_replace(&applied_ref, &v1_ref).unwrap();
        let bad_invoke = f
            .shell
            .invoke(
                &mut f.layer,
                FILTER_SAVE_ROW,
                json::object([("name", text("")), ("predicate", applied_ref.to_json())]),
            )
            .unwrap();
        assert_eq!(bad_invoke.status.code(), Some(code::ARGUMENT_FORM));
        // Now the approval is gone, so saving "Edges" without re-approving fails!
        assert_eq!(
            f.save_applied_filter(applied_ref.clone(), "Edges", false).status.code(),
            Some(code::SAVED_SET_EXISTS)
        );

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
        let hint = f.layer.desk_hint(Direction::Undo).unwrap();
        // Wait: top of undo stack is the save of v2; let's test the race directly without changing applied filter!
        let _ = hint;
        // Completing J1 must fail (applied ref changed or destination version changed) and leave "Edges" at v2!
        let done_j1 = f.layer.finish_program_job_with(j1, Ok(out_record(FILTER_SAVE_ROW, Value::Null))).unwrap();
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
            let r =
                f.shell.invoke(&mut f.layer, FILTER_LOAD_ROW, json::object([("filter", saved_ref.to_json())])).unwrap();
            let Status::Running(ljob) = r.status else { panic!("{name}: {r:?}") };
            f.layer.take_program_job().unwrap();
            assert!(matches!(
                f.layer.finish_program_job_with(ljob, Ok(out_record(FILTER_DRAFT_RECORD, Value::Null))).unwrap().status,
                Status::Completed(_)
            ));
            let draft = f.layer.draft_filter().unwrap();
            assert_eq!(draft.target, draft.definition.kind, "{name}: a loaded frozen filter is not captured again");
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
        let cand =
            f.layer.prepare_filter("O30 & cell(C3)", None, FilterKind::Query, FilterComposition::Replace, 1).unwrap();
        let kept = JobOutput::of(json::object([("kept", Value::Int(24))]));
        let null = JobOutput::of(Value::Null);
        for (bad_out, by_job) in [(null.clone(), false), (null, true), (kept.clone(), false), (kept, true)] {
            let rev = f.layer.revision().to_json();
            let r = f
                .shell
                .invoke(
                    &mut f.layer,
                    FILTER_PREVIEW_ROW,
                    json::object([("predicate", cand.to_json()), ("revision", rev)]),
                )
                .unwrap();
            let Status::Running(job) = r.status else { panic!("{r:?}") };
            f.layer.take_program_job().unwrap();
            // An entry counts only a standing layer, whether its report names the request or the job alone.
            let done = if by_job {
                f.layer.finish_program_job_with(job, Ok(bad_out)).unwrap()
            } else {
                let named = f.layer.filter_preview_request(job).unwrap().handle();
                f.layer.finish_filter_preview(named.entry(bad_out)).unwrap()
            };
            assert!(matches!(done.status, Status::Failed(_)), "an entry's output on a candidate must fail: {done:?}");
            assert!(f.layer.filter_preview(job).is_none());
        }

        // 2. Legacy `structure.layer(2, 1)`: null, malformed view, wrong layer, and wrong counts all fail; exact view succeeds!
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
        let lout = out_record(STRUCTURE_LAYER_ROW, json::object([("cell", int_val(2)), ("layer", int_val(1))]));
        assert!(matches!(
            f.layer.finish_program_job_with(ljob, Ok(lout.clone())).unwrap().status,
            Status::Completed(_)
        ));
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
            JobOutput {
                value: Value::Null,
                views: vec![json::object([("bad", Value::Int(1))])],
                records: Default::default(),
            },
            view_of(2, 2, other_counts.pieces, other_counts.slots),
            view_of(2, 1, exact_counts.pieces + 1, exact_counts.slots),
        ] {
            let rev = f.layer.revision().to_json();
            let r = f
                .shell
                .invoke(
                    &mut f.layer,
                    FILTER_PREVIEW_ROW,
                    json::object([("predicate", lref.to_json()), ("revision", rev)]),
                )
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
        let done =
            f.layer.finish_program_job_with(job, Ok(view_of(2, 1, exact_counts.pieces, exact_counts.slots))).unwrap();
        assert!(matches!(done.status, Status::Completed(_)), "{done:?}");
        assert_eq!(
            f.layer.filter_preview(job).unwrap().counts().matched,
            CountPair { pieces: exact_counts.pieces, slots: exact_counts.slots }
        );
    }

    /// P5-04: The reports of two independent layers, delivered to each other, leave both running jobs intact, and each
    /// legitimate evaluation publishes at most once. The two layers' jobs have IDs of their own.
    #[test]
    fn p5_04_foreign_worker_evaluation_does_not_consume_job() {
        let mut a = p5_fixture();
        let mut b = p5_fixture();
        let cand_a =
            a.layer.prepare_filter("O30 & cell(C3)", None, FilterKind::Query, FilterComposition::Replace, 1).unwrap();
        let cand_b = b.layer.prepare_filter("O00", None, FilterKind::Query, FilterComposition::Replace, 1).unwrap();
        let rev_a = a.layer.revision().to_json();
        let rev_b = b.layer.revision().to_json();
        let ra = a
            .shell
            .invoke(
                &mut a.layer,
                FILTER_PREVIEW_ROW,
                json::object([("predicate", cand_a.to_json()), ("revision", rev_a)]),
            )
            .unwrap();
        let rb = b
            .shell
            .invoke(
                &mut b.layer,
                FILTER_PREVIEW_ROW,
                json::object([("predicate", cand_b.to_json()), ("revision", rev_b)]),
            )
            .unwrap();
        let (Status::Running(ja), Status::Running(jb)) = (ra.status, rb.status) else { panic!() };
        assert_ne!(ja, jb);
        a.layer.take_program_job().unwrap();
        b.layer.take_program_job().unwrap();
        let eval_a = a.evaluator.evaluate(a.layer.filter_preview_request(ja).unwrap()).unwrap();
        let eval_b = b.evaluator.evaluate(b.layer.filter_preview_request(jb).unwrap()).unwrap();
        assert_ne!(eval_a.request_id(), eval_b.request_id());

        // Cross-delivery must be ignored and leave both receiving jobs intact.
        assert!(a.layer.finish_filter_preview(FilterReport::evaluated(eval_b.clone())).is_none());
        assert!(b.layer.finish_filter_preview(FilterReport::evaluated(eval_a.clone())).is_none());
        assert!(a.layer.filter_preview_request(ja).is_some());
        assert!(b.layer.filter_preview_request(jb).is_some());

        // Legitimate results publish once and second delivery returns None.
        let done_a = a.layer.finish_filter_preview(FilterReport::evaluated(eval_a.clone())).expect("legitimate A");
        let done_b = b.layer.finish_filter_preview(FilterReport::evaluated(eval_b.clone())).expect("legitimate B");
        assert!(matches!(done_a.status, Status::Completed(_)));
        assert!(matches!(done_b.status, Status::Completed(_)));
        assert_eq!(a.layer.filter_preview(ja).unwrap().counts().matched, CountPair { pieces: 24, slots: 48 });
        for (layer, eval) in [(&mut a.layer, eval_a), (&mut b.layer, eval_b)] {
            let again = layer.finish_filter_preview(FilterReport::evaluated(eval));
            assert!(again.is_none(), "second delivery must not publish");
        }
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
        let named = req1.handle();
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
        assert!(f.layer.finish_filter_preview(named.report(res1)).is_none());
        assert_eq!(f.layer.outcome(&r1.command, &r1.request).unwrap().status.code(), Some(code::STALE_FILTER_PREVIEW));
        assert!(f.layer.filter_preview(j1).is_none());
        assert_eq!(
            f.apply_preview(c600_command::filter::preview_ref(j1, f.layer.revision().epoch)).status.code(),
            Some(code::STALE_FILTER_PREVIEW)
        );
        // Gen 2 still previews and applies cleanly.
        let (j2, d2) = f.run_preview(c2.to_json());
        assert!(matches!(d2.status, Status::Completed(_)));
        assert!(matches!(
            f.apply_preview(f.layer.filter_preview(j2).unwrap().reference()).status,
            Status::Completed(_)
        ));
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
        let done_a1 = f2.layer.finish_program_job_with(a1, Ok(out_record(FILTER_APPLY_RECORD, pref1))).unwrap();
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
                    let hint = f.layer.desk_hint(Direction::Undo).unwrap();
                    assert!(matches!(
                        f.shell
                            .invoke(&mut f.layer, "desk.undo", json::object([("hint", hint.to_json())]))
                            .unwrap()
                            .status,
                        Status::Committed(_)
                    ));
                    let done = f.layer.finish_filter_preview(FilterReport::evaluated(eval)).unwrap();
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
                    let hint = f.layer.desk_hint(Direction::Undo).unwrap();
                    assert!(matches!(
                        f.shell
                            .invoke(&mut f.layer, "desk.undo", json::object([("hint", hint.to_json())]))
                            .unwrap()
                            .status,
                        Status::Committed(_)
                    ));
                    let done =
                        f.layer.finish_program_job_with(ajob, Ok(out_record(FILTER_APPLY_RECORD, pref))).unwrap();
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
        assert!(eval1.counts().matched.pieces > 0, "P1 moves pieces");

        // Queue inverse-cancelling replacement `[1, -1]` (NOT yet run via `run_jobs`).
        let r2 = f.shell.invoke(&mut f.layer, "operation.preview", draft_args(&word(&[1, -1]))).unwrap();
        assert!(matches!(r2.status, Status::Running(_)));

        // Prior filter preview `fp1_job` must immediately fail stale at completion!
        let done1 = f.layer.finish_filter_preview(FilterReport::evaluated(eval1)).unwrap();
        assert_eq!(done1.status.code(), Some(code::STALE_FILTER_PREVIEW));

        // A new filter preview captured while the replacement is queued must see empty support (0 pieces).
        let (fp2_job, fp2_done) = f.run_preview(c1.to_json());
        assert!(matches!(fp2_done.status, Status::Completed(_)));
        assert_eq!(f.layer.filter_preview(fp2_job).unwrap().counts().matched.pieces, 0);
        let fp2_pref = f.layer.filter_preview(fp2_job).unwrap().reference();

        // Building the inverse-cancelling replacement makes `fp2_pref` stale (Building -> Open) and new preview has 0 support.
        assert_eq!(f.layer.run_jobs(), 1);
        assert_eq!(f.apply_preview(fp2_pref).status.code(), Some(code::STALE_FILTER_PREVIEW));
        let (fp3_job, fp3_done) = f.run_preview(c1.to_json());
        assert!(matches!(fp3_done.status, Status::Completed(_)));
        assert_eq!(f.layer.filter_preview(fp3_job).unwrap().counts().matched.pieces, 0);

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
        assert!(f.layer.filter_preview(fp4_job).unwrap().counts().matched.pieces > 0);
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
        // Stored bindings must contain provider, member_kind, digest, origin for the WHOLE chain (`Q1` and `Dep`).
        let raw = def.to_payload();
        let bindings = raw.get("bindings").unwrap().as_array().unwrap();
        assert_eq!(bindings.len(), 2, "must store full chain Q1 + Dep: {bindings:?}");
        for b in bindings {
            assert!(
                b.get("provider").is_some()
                    && b.get("member_kind").is_some()
                    && b.get("digest").is_some()
                    && b.get("origin").is_some()
            );
        }
        // Replace `Dep` from identity -> position: applied `set("Q1")` must become Unavailable(DependencyChanged)!
        assert!(matches!(f.save_set("position", "Dep", &[1000], true).status, Status::Completed(_)));
        assert!(matches!(
            f.layer.applied_filter_state(),
            AppliedFilterState::Unavailable(FilterUnavailable::DependencyChanged(_))
        ));
        assert!(matches!(
            reopen_p5(&f.layer).applied_filter_state(),
            AppliedFilterState::Unavailable(FilterUnavailable::DependencyChanged(_))
        ));

        // 2. Equal-value rewrite of `Dep` (identity [1000] -> identity [1000], advancing version 1 -> 2) before & after reopen!
        let mut f2 = p5_fixture();
        assert!(matches!(f2.save_set("identity", "SameDep", &[1000], false).status, Status::Completed(_)));
        let _ = f2.apply_expression("set(\"SameDep\")", FilterKind::Query, FilterComposition::Replace);
        assert!(matches!(f2.layer.applied_filter_state(), AppliedFilterState::Active(_)));
        assert!(matches!(f2.save_set("identity", "SameDep", &[1000], true).status, Status::Completed(_)));
        assert!(matches!(
            f2.layer.applied_filter_state(),
            AppliedFilterState::Unavailable(FilterUnavailable::DependencyChanged(_))
        ));
        assert!(matches!(
            reopen_p5(&f2.layer).applied_filter_state(),
            AppliedFilterState::Unavailable(FilterUnavailable::DependencyChanged(_))
        ));

        // 3. Saved-query-to-frozen-provider replacement (`filter/saved/Inner`: Query -> Frozen Position) under a saved
        //    `Outer`: `Outer` loads neither before nor after a reopen, and the undo of the replacement gives it back.
        let mut f3 = p5_fixture();
        let _ = f3.apply_expression("O30", FilterKind::Query, FilterComposition::Replace);
        let r_inner = f3.layer.applied_filter_ref().unwrap();
        assert!(matches!(f3.save_applied_filter(r_inner, "Inner", false).status, Status::Completed(_)));
        let _ = f3.apply_expression("set(\"Inner\")", FilterKind::Query, FilterComposition::Replace);
        let r_outer = f3.layer.applied_filter_ref().unwrap();
        assert!(matches!(f3.save_applied_filter(r_outer, "Outer", false).status, Status::Completed(_)));
        let outer = f3.layer.saved_filter_ref("Outer").unwrap();
        let _ = f3.apply_expression("O30.C3.bad", FilterKind::Position, FilterComposition::Replace);
        let r_frozen = f3.layer.applied_filter_ref().unwrap();
        assert!(matches!(f3.save_applied_filter(r_frozen, "Inner", true).status, Status::Completed(_)));
        let load = |f: &mut P5Fixture| {
            let args = json::object([("filter", outer.to_json())]);
            f.shell.invoke(&mut f.layer, FILTER_LOAD_ROW, args).unwrap().status
        };
        for _ in 0..2 {
            assert_eq!(f3.layer.saved_filter_ref("Outer"), None, "a saved filter whose dependency changed");
            assert_eq!(load(&mut f3).code(), Some(code::NAMED_OBJECT_INVALID));
            f3.layer = reopen_p5(&f3.layer);
            f3.shell = Shell::new(Secret::fixed(SECRET), "shell");
        }
        let step = |f: &mut P5Fixture, row: &str, direction| {
            let hint = f.layer.desk_hint(direction).unwrap();
            let r = f.shell.invoke(&mut f.layer, row, json::object([("hint", hint.to_json())])).unwrap();
            assert!(matches!(r.status, Status::Committed(_)), "{r:?}");
        };
        step(&mut f3, "desk.undo", Direction::Undo);
        assert_eq!(f3.layer.saved_filter_ref("Outer"), Some(outer.clone()), "the undo gives `Inner`'s own write back");
        assert!(matches!(load(&mut f3), Status::Running(_)));

        // A saved set of the same name makes the name ambiguous.
        let mut f4 = p5_fixture();
        let _ = f4.apply_expression("O30", FilterKind::Query, FilterComposition::Replace);
        let r_i = f4.layer.applied_filter_ref().unwrap();
        assert!(matches!(f4.save_applied_filter(r_i, "Inner", false).status, Status::Completed(_)));
        let _ = f4.apply_expression("set(\"Inner\")", FilterKind::Query, FilterComposition::Replace);
        assert!(matches!(f4.save_set("position", "Inner", &[1000], false).status, Status::Completed(_)));
        assert!(matches!(
            f4.layer.applied_filter_state(),
            AppliedFilterState::Unavailable(FilterUnavailable::DependencyChanged(_))
        ));
        assert!(matches!(
            reopen_p5(&f4.layer).applied_filter_state(),
            AppliedFilterState::Unavailable(FilterUnavailable::DependencyChanged(_))
        ));

        // 4. The creation of a named set undone and redone, the later action that depends on it first, as the undo
        //    stack has them: without the set the name is refused, and the redos give both back as they were.
        let mut f5 = p5_fixture();
        assert!(matches!(f5.save_set("identity", "TempSet", &[1000], false).status, Status::Completed(_)));
        let applied = f5.apply_expression("set(\"TempSet\")", FilterKind::Query, FilterComposition::Replace);
        let reference = f5.layer.applied_filter_ref().unwrap();
        step(&mut f5, "desk.undo", Direction::Undo);
        step(&mut f5, "desk.undo", Direction::Undo);
        assert!(f5.layer.record(&saved_set_record("TempSet")).is_none());
        let gen = f5.next_gen;
        f5.next_gen += 1;
        let named = f5
            .layer
            .prepare_filter("set(\"TempSet\")", None, FilterKind::Query, FilterComposition::Replace, gen)
            .unwrap();
        let (_, absent) = f5.run_preview(named.to_json());
        assert_eq!(absent.status.code(), Some(code::NAMED_OBJECT_INVALID), "no such set: {absent:?}");
        step(&mut f5, "desk.redo", Direction::Redo);
        step(&mut f5, "desk.redo", Direction::Redo);
        for layer in [&f5.layer, &reopen_p5(&f5.layer)] {
            assert_eq!(layer.applied_filter_state(), AppliedFilterState::Active(applied.clone()));
            assert_eq!(layer.applied_filter_ref().as_ref(), Some(&reference));
        }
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
            g.layer.set_filter_evaluator(Box::new(Shared));
            serve_all(&mut g.layer);
            assert!(matches!(g.layer.applied_filter_state(), AppliedFilterState::Unavailable(_)));
            // Replace preview must succeed with `added: None, removed: None` (no invented diff counts!).
            let cand = g
                .layer
                .prepare_filter("O30 & cell(C3)", None, FilterKind::Query, FilterComposition::Replace, 1)
                .unwrap();
            let (pjob, pdone) = g.run_preview(cand.to_json());
            assert!(matches!(pdone.status, Status::Completed(_)));
            let counts = g.layer.filter_preview(pjob).unwrap().counts();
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
                        let ac = f
                            .layer
                            .prepare_filter_rules(ar, None, FilterKind::Query, FilterComposition::Replace, g)
                            .unwrap();
                        let (pj, pd) = f.run_preview(ac.to_json());
                        assert!(matches!(pd.status, Status::Completed(_)));
                        assert!(matches!(
                            f.apply_preview(f.layer.filter_preview(pj).unwrap().reference()).status,
                            Status::Completed(_)
                        ));
                    }
                    let g = f.next_gen;
                    f.next_gen += 1;
                    let cand = f.layer.prepare_filter_rules(staged, None, FilterKind::Query, comp, g).unwrap();
                    let (pjob, pdone) = f.run_preview(cand.to_json());
                    assert!(matches!(pdone.status, Status::Completed(_)), "{comp:?}: {pdone:?}");
                    let preview_counts = f.layer.filter_preview(pjob).unwrap().counts();
                    let pref = f.layer.filter_preview(pjob).unwrap().reference();
                    assert!(matches!(f.apply_preview(pref).status, Status::Completed(_)));

                    // Fresh evaluation of the exact durable result via `resolve_applied_membership`:
                    let resolved = f.layer.resolve_applied_membership().unwrap().expect("active");
                    assert_eq!(
                        preview_counts.work.pieces,
                        resolved.work.positions.len(),
                        "work pieces mismatch: active={active_rules:?} staged={staged:?} comp={comp:?}"
                    );
                    assert_eq!(
                        preview_counts.reference_only.pieces,
                        resolved.reference.positions.len(),
                        "reference pieces mismatch: active={active_rules:?} staged={staged:?} comp={comp:?}"
                    );
                    assert_eq!(
                        preview_counts.visible.pieces,
                        resolved.work.positions.union(&resolved.reference.positions).count(),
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

    /// The reference from before `filter-1` is read only in the form that the entries wrote: a record of exactly the two
    /// fields, each `{"int": "n"}` with canonical decimal digits that fit.
    #[test]
    fn a_legacy_reference_is_read_only_in_the_form_the_entries_wrote() {
        let int = |digits: &str| json::object([("int", text(digits))]);
        let pair = |epoch: Value, job: Value| json::object([("epoch", epoch), ("job", job)]);
        let read = c600_command::decode_legacy_apply_ref;
        assert_eq!(read(&pair(int("3"), int("12"))), Some((3, 12)));
        assert_eq!(read(&pair(int("0"), int("18446744073709551615"))), Some((0, u64::MAX)));
        let loose = json::object([("int", text("3")), ("more", Value::Null)]);
        for payload in [
            pair(Value::Int(3), Value::Int(12)),
            json::object([("epoch", int("3"))]),
            json::object([("epoch", int("3")), ("job", int("12")), ("more", int("1"))]),
            pair(int("-3"), int("12")),
            pair(int("+3"), int("12")),
            pair(int("007"), int("12")),
            pair(int("3"), int("00")),
            pair(int(" 3"), int("12")),
            pair(int(""), int("12")),
            pair(int("18446744073709551616"), int("12")),
            pair(loose, int("12")),
            Value::Null,
        ] {
            assert_eq!(read(&payload), None, "{payload:?}");
        }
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
            .invoke(
                &mut f.layer,
                STRUCTURE_LAYER_ROW,
                json::object([("cell", Value::Int(1)), ("layer", Value::Int(2))]),
            )
            .unwrap();
        let Status::Running(ljob) = r.status else { panic!("{r:?}") };
        f.layer.take_program_job().unwrap();
        let mock_out = out_record("layer", Value::Array(vec![Value::Int(1)]));
        assert!(matches!(
            f.layer.finish_program_job_with(ljob, Ok(mock_out.clone())).unwrap().status,
            Status::Completed(_)
        ));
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
        assert!(
            reopened.recovery().is_none(),
            "historic filter/custom must recover writable: {:?}",
            reopened.recovery()
        );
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
        let at_bindings: Vec<Value> =
            (0..MAX_FILTER_BINDINGS).map(|i| FilterBinding::Cell(i as u64).to_json()).collect();
        let over_bindings: Vec<Value> =
            (0..=MAX_FILTER_BINDINGS).map(|i| FilterBinding::Cell(i as u64).to_json()).collect();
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
            .prepare_filter(
                &format!("set(\"Chain{MAX_FILTER_CHAIN_DEPTH}\")"),
                None,
                FilterKind::Query,
                FilterComposition::Replace,
                g_ok,
            )
            .unwrap();
        let (_, ok_res) = f.run_preview(at_chain.to_json());
        assert!(matches!(ok_res.status, Status::Completed(_)), "{ok_res:?}");

        // One link more is refused where it would be made, and the applied filter stands.
        let at_limit = f.apply_expression(
            &format!("set(\"Chain{MAX_FILTER_CHAIN_DEPTH}\")"),
            FilterKind::Query,
            FilterComposition::Replace,
        );
        let applied = f.layer.applied_filter_ref().unwrap();
        let log = f.layer.store().log.len();
        let over = f.save_applied_filter(applied, &format!("Chain{}", MAX_FILTER_CHAIN_DEPTH + 1), false);
        assert_eq!(over.status.code(), Some(code::NAMED_OBJECT_INVALID), "{over:?}");
        assert_eq!(f.layer.store().log.len(), log);
        assert_eq!(f.layer.applied_filter().unwrap(), Some(at_limit), "previous application preserved");
        let prev_re = f.apply_expression("O30", FilterKind::Query, FilterComposition::Replace);
        assert_eq!(prev_re.rules, prev.rules);
    }

    /// P5-15: Repeatedly cancelling queued and running filter preview jobs (including jobs with large named sets) via
    /// `job.stop` and via commit (`end_revision`) drops their pending requests immediately and late completions cannot
    /// publish or recreate them.
    #[test]
    fn p5_15_cancelled_filter_jobs_drop_pending_requests() {
        let mut f = p5_fixture();
        let big_members: Vec<u64> = (0..500).collect();
        assert!(matches!(f.save_set("position", "BigSet", &big_members, false).status, Status::Completed(_)));
        let cand =
            f.layer.prepare_filter("set(\"BigSet\")", None, FilterKind::Query, FilterComposition::Replace, 1).unwrap();

        // 1. Repeatedly cancel queued and running preview jobs via `job.stop`.
        for take_before_stop in [false, true, false, true] {
            let rev = f.layer.revision().to_json();
            let r = f
                .shell
                .invoke(
                    &mut f.layer,
                    FILTER_PREVIEW_ROW,
                    json::object([("predicate", cand.to_json()), ("revision", rev)]),
                )
                .unwrap();
            let Status::Running(job) = r.status else { panic!("{r:?}") };
            let req = f.layer.filter_preview_request(job).unwrap().clone();
            if take_before_stop {
                f.layer.take_program_job().unwrap();
            }
            let stop =
                f.shell.invoke(&mut f.layer, "job.stop", json::object([("job", Value::Int(job as i64))])).unwrap();
            assert!(matches!(stop.status, Status::Completed(_)));
            assert!(f.layer.filter_preview_request(job).is_none(), "pending request must drop immediately");
            assert_eq!(f.layer.pending_filter_jobs(), 0);
            // Late completion cannot publish or recreate it.
            let late_eval = f.evaluator.evaluate(&req).unwrap();
            assert!(f.layer.finish_filter_preview(FilterReport::evaluated(late_eval)).is_none());
            assert!(f.layer.filter_preview(job).is_none());
            assert_eq!(f.layer.pending_filter_jobs(), 0);
        }

        // 2. Cancel queued AND running preview jobs via commit (`end_revision`).
        let rev = f.layer.revision().to_json();
        let rq = f
            .shell
            .invoke(
                &mut f.layer,
                FILTER_PREVIEW_ROW,
                json::object([("predicate", cand.to_json()), ("revision", rev.clone())]),
            )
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
        assert!(f.layer.finish_filter_preview(FilterReport::evaluated(late)).is_none());
        assert_eq!(f.layer.pending_filter_jobs(), 0);
    }

    /// P5-16: a changed working orbit, and one that goes away and comes back, stops a count that reads it; the bound short
    /// name `C3.bad` does not depend on it.
    #[test]
    fn p5_16_working_orbit_race_and_bound_name_independence() {
        // 1. A switch invalidates an `active` preview.
        let mut f = p5_fixture();
        f.work_on(30);
        let cand =
            f.layer.prepare_filter("active", Some(30), FilterKind::Query, FilterComposition::Replace, 1).unwrap();
        let rev = f.layer.revision().to_json();
        let r = f
            .shell
            .invoke(&mut f.layer, FILTER_PREVIEW_ROW, json::object([("predicate", cand.to_json()), ("revision", rev)]))
            .unwrap();
        let Status::Running(job) = r.status else { panic!("{r:?}") };
        f.layer.take_program_job().unwrap();
        let eval = f.evaluator.evaluate(f.layer.filter_preview_request(job).unwrap()).unwrap();
        f.work_on(5);
        let done = f.layer.finish_filter_preview(FilterReport::evaluated(eval)).unwrap();
        assert_eq!(done.status.code(), Some(code::STALE_FILTER_PREVIEW));

        // 2. Away and back is a change too.
        let mut f2 = p5_fixture();
        f2.work_on(30);
        let cand2 =
            f2.layer.prepare_filter("active", Some(30), FilterKind::Query, FilterComposition::Replace, 1).unwrap();
        let rev2 = f2.layer.revision().to_json();
        let args = json::object([("predicate", cand2.to_json()), ("revision", rev2)]);
        let r2 = f2.shell.invoke(&mut f2.layer, FILTER_PREVIEW_ROW, args).unwrap();
        let Status::Running(job2) = r2.status else { panic!("{r2:?}") };
        f2.layer.take_program_job().unwrap();
        let eval2 = f2.evaluator.evaluate(f2.layer.filter_preview_request(job2).unwrap()).unwrap();
        f2.work_on(5);
        f2.work_on(30);
        let done2 = f2.layer.finish_filter_preview(FilterReport::evaluated(eval2)).unwrap();
        assert_eq!(done2.status.code(), Some(code::STALE_FILTER_PREVIEW));

        // 3. Bound short name `C3.bad` entered in O30 stays independent of every switch.
        let mut f3 = p5_fixture();
        f3.work_on(30);
        let bound =
            f3.layer.prepare_filter("C3.bad", Some(30), FilterKind::Query, FilterComposition::Replace, 1).unwrap();
        let (pjob, pdone) = f3.run_preview(bound.to_json());
        assert!(matches!(pdone.status, Status::Completed(_)));
        let pref = f3.layer.filter_preview(pjob).unwrap().reference();
        f3.work_on(5);
        f3.work_on(12);
        assert!(matches!(f3.apply_preview(pref).status, Status::Completed(_)));
        assert_eq!(f3.layer.applied_filter().unwrap().unwrap().rules[0].text, "O30.C3.bad");
    }

    // ---- The seven rules of the third read ----

    mod rules {
        use super::*;

        fn done(receipt: &Receipt) -> bool {
            matches!(receipt.status, Status::Completed(Completion { kind: CompletionKind::Workspace, .. }))
        }

        fn step(f: &mut P5Fixture, row: &str, direction: Direction) {
            let hint = f.layer.desk_hint(direction).expect("an eligible target");
            let r = f.shell.invoke(&mut f.layer, row, json::object([("hint", hint.to_json())])).unwrap();
            assert!(matches!(r.status, Status::Committed(_)), "{row}: {r:?}");
        }

        fn undo(f: &mut P5Fixture) {
            step(f, "desk.undo", Direction::Undo);
        }

        fn redo(f: &mut P5Fixture) {
            step(f, "desk.redo", Direction::Redo);
        }

        /// Takes the last twist back.
        fn untwist(f: &mut P5Fixture) {
            let hint = f.layer.undo_hint(Direction::Undo).expect("a twist");
            let args = json::object([("hint", hint.to_json())]);
            let r = f.shell.invoke(&mut f.layer, "session.undo", args).unwrap();
            assert!(matches!(r.status, Status::Committed(_)), "{r:?}");
        }

        fn candidate(f: &mut P5Fixture, expr: &str, kind: FilterKind) -> FilterRef {
            let generation = f.next_gen;
            f.next_gen += 1;
            f.layer.prepare_filter(expr, None, kind, FilterComposition::Replace, generation).unwrap()
        }

        /// Invokes `row`, takes its job and returns the job, or the refusal.
        fn start(f: &mut P5Fixture, row: &str, args: Value) -> Result<u64, Receipt> {
            let r = f.shell.invoke(&mut f.layer, row, args).unwrap();
            let Status::Running(job) = r.status else { return Err(r) };
            assert_eq!(f.layer.take_program_job().map(|j| j.job), Some(job), "{row}");
            Ok(job)
        }

        fn edit(f: &mut P5Fixture, predicate: &FilterRef) -> (u64, Receipt) {
            match start(f, FILTER_EDIT_ROW, json::object([("predicate", predicate.to_json())])) {
                Err(refused) => (0, refused),
                Ok(job) => {
                    let out = out_record(FILTER_DRAFT_RECORD, Value::Null);
                    (job, f.layer.finish_program_job_with(job, Ok(out)).unwrap())
                }
            }
        }

        fn preview_args(f: &P5Fixture, predicate: &FilterRef) -> Value {
            json::object([("predicate", predicate.to_json()), ("revision", f.layer.revision().to_json())])
        }

        fn open(store: MemoryStore) -> CommandLayer {
            CommandLayer::open(kernel(), Table::h08().with_drafts(), Secret::fixed(SECRET), store).unwrap()
        }

        /// `store` with the last write of record `name` holding `payload` and its action's result recomputed for it.
        fn rewritten(store: &MemoryStore, name: &str, payload: Value, digest: String) -> MemoryStore {
            let mut store = store.clone();
            let write = |t: &&mut c600_command::Transaction| t.records.iter().any(|w| w.name == name);
            let transaction = store.log.iter_mut().rev().find(write).expect("a write of the record");
            for w in transaction.records.iter_mut().filter(|w| w.name == name) {
                w.value.as_mut().unwrap().payload = payload.clone();
            }
            transaction.result = Some(digest);
            store
        }

        /// A draft over names is as readable as any other, live and after a replay: a set, a saved query that names one,
        /// and one that is to be frozen. A name that changes while the edit runs stops it.
        #[test]
        fn named_edit_is_readable_and_replays_through_twist() {
            let named = |def: &StoredFilter| {
                let name = |b: &FilterBinding| match b {
                    FilterBinding::Named { name, .. } => Some(name.clone()),
                    _ => None,
                };
                def.bindings.iter().filter_map(name).collect::<Vec<String>>()
            };
            for (expr, kind, names) in [
                ("set(\"Edges\")", FilterKind::Query, vec!["Edges"]),
                ("set(\"Nested\") | O05", FilterKind::Query, vec!["Edges", "Nested"]),
                ("set(\"Nested\")", FilterKind::Position, vec!["Edges", "Nested"]),
                ("set(\"Edges\")", FilterKind::Identity, vec!["Edges"]),
            ] {
                let mut f = p5_fixture();
                assert!(done(&f.save_set("identity", "Edges", &[1000, 1001], false)));
                save(&mut f, "Nested", "set(\"Edges\")");
                let staged = candidate(&mut f, expr, kind);
                let (job, receipt) = edit(&mut f, &staged);
                assert!(done(&receipt), "{expr}: {receipt:?}");
                let draft = f.layer.draft_filter().expect("a named draft reads back");
                assert_eq!(
                    (named(&draft.definition), draft.target),
                    (names.iter().map(|n| n.to_string()).collect(), kind)
                );
                f.commit_word(&[1]);
                let reopened = reopen_p5(&f.layer);
                assert!(reopened.recovery().is_none(), "{expr}: {:?}", reopened.recovery());
                assert_eq!(reopened.draft_filter(), Some(draft.clone()), "{expr}");
                counted(&mut f, &FilterRef { job, digest: draft.digest() });

                let staged = candidate(&mut f, expr, kind);
                let running = start(&mut f, FILTER_EDIT_ROW, json::object([("predicate", staged.to_json())])).unwrap();
                assert!(done(&f.save_set("identity", "Edges", &[1000], true)));
                let before = standing(&f.layer);
                let out = out_record(FILTER_DRAFT_RECORD, Value::Null);
                let refused = f.layer.finish_program_job_with(running, Ok(out)).unwrap();
                assert_eq!(refused.status.code(), Some(code::REVISION_CHANGED), "{expr}: {refused:?}");
                assert_eq!(standing(&f.layer), before, "{expr}");
            }
        }

        /// Rule 1.
        #[test]
        fn rule_1_an_unchecked_definition_gives_no_reference_before_a_context() {
            let mut f = p5_fixture();
            let mut def = f.apply_expression("O30 & cell(C3)", FilterKind::Query, FilterComposition::Replace);
            def.rules[0].text = "O30 & cell(C4)".to_owned();
            let layer = open(rewritten(f.layer.store(), FILTER_APPLY_RECORD, def.to_payload(), def.digest()));
            assert!(layer.applied_filter_ref().is_none(), "no context has checked the definition");
        }

        /// Rule 2.
        #[test]
        fn rule_2_an_undone_second_application_gives_back_the_first_reference() {
            let mut f = p5_fixture();
            f.apply_expression("O30", FilterKind::Query, FilterComposition::Replace);
            let first = f.layer.applied_filter_ref().unwrap();
            f.apply_expression("O30", FilterKind::Query, FilterComposition::Replace);
            let second = f.layer.applied_filter_ref().unwrap();
            assert_ne!(first, second);
            undo(&mut f);
            assert_eq!(f.layer.applied_filter_ref(), Some(first));
        }

        /// Rule 3.
        #[test]
        fn rule_3_a_save_that_names_itself_is_refused() {
            let mut f = p5_fixture();
            f.apply_expression("O30", FilterKind::Query, FilterComposition::Replace);
            let o30 = f.layer.applied_filter_ref().unwrap();
            assert!(done(&f.save_applied_filter(o30, "Loop", false)));
            f.apply_expression("set(\"Loop\")", FilterKind::Query, FilterComposition::Replace);
            let applied = f.layer.applied_filter_ref().unwrap();
            let log = f.layer.store().log.len();
            let refused = f.save_applied_filter(applied, "Loop", true);
            assert_eq!(refused.status.code(), Some(code::NAMED_OBJECT_INVALID), "{refused:?}");
            assert_eq!(f.layer.store().log.len(), log);
        }

        /// Rule 3.
        #[test]
        fn rule_3_a_destination_that_disappears_stops_the_save() {
            let mut f = p5_fixture();
            f.apply_expression("O30", FilterKind::Query, FilterComposition::Replace);
            let applied = f.layer.applied_filter_ref().unwrap();
            assert!(done(&f.save_applied_filter(applied.clone(), "Edges", false)));
            let existing = f.layer.saved_filter_ref("Edges").unwrap();
            f.layer.approve_filter_save_replace(&applied, &existing).unwrap();
            let args = json::object([("name", text("Edges")), ("predicate", applied.to_json())]);
            let job = start(&mut f, FILTER_SAVE_ROW, args).unwrap();
            undo(&mut f);
            assert!(f.layer.record(&saved_filter_record("Edges")).is_none());
            let (log, redo_top) = (f.layer.store().log.len(), f.layer.desk_hint(Direction::Redo));
            let out = out_record(FILTER_SAVE_ROW, Value::Null);
            let receipt = f.layer.finish_program_job_with(job, Ok(out)).unwrap();
            assert_eq!(receipt.status.code(), Some(code::REVISION_CHANGED), "{receipt:?}");
            assert_eq!(f.layer.store().log.len(), log);
            assert_eq!(f.layer.desk_hint(Direction::Redo), redo_top);
        }

        /// Rule 3.
        #[test]
        fn rule_3_a_chain_of_seventeen_is_refused_at_its_save() {
            let mut f = p5_fixture();
            f.apply_expression("O30", FilterKind::Query, FilterComposition::Replace);
            let applied = f.layer.applied_filter_ref().unwrap();
            assert!(done(&f.save_applied_filter(applied, "Chain1", false)));
            for i in 2..=MAX_FILTER_CHAIN_DEPTH {
                let expr = format!("set(\"Chain{}\")", i - 1);
                f.apply_expression(&expr, FilterKind::Query, FilterComposition::Replace);
                let applied = f.layer.applied_filter_ref().unwrap();
                assert!(done(&f.save_applied_filter(applied, &format!("Chain{i}"), false)));
            }
            let expr = format!("set(\"Chain{MAX_FILTER_CHAIN_DEPTH}\")");
            f.apply_expression(&expr, FilterKind::Query, FilterComposition::Replace);
            let applied = f.layer.applied_filter_ref().unwrap();
            let log = f.layer.store().log.len();
            let refused = f.save_applied_filter(applied, "Chain17", false);
            assert_eq!(refused.status.code(), Some(code::NAMED_OBJECT_INVALID), "{refused:?}");
            assert_eq!(f.layer.store().log.len(), log);
        }

        /// Rule 5.
        #[test]
        fn rule_5_a_journaled_apply_with_an_extra_write_stops_the_replay() {
            let mut f = p5_fixture();
            f.apply_expression("O30", FilterKind::Query, FilterComposition::Replace);
            let mut store = f.layer.store().clone();
            let transaction = store.log.last_mut().unwrap();
            let mut extra = transaction.records[0].clone();
            extra.name = "extra".to_owned();
            transaction.records.insert(0, extra);
            let layer = open(store);
            assert_eq!(layer.recovery().map(|e| e.code), Some(code::UNADMITTED_JOURNAL_ACTION));
            assert!(layer.records().is_empty(), "nothing of the action is applied");
        }

        /// Rule 5.
        #[test]
        fn rule_5_an_apply_writes_only_the_submitted_reference() {
            let mut f = p5_fixture();
            let staged = candidate(&mut f, "O30", FilterKind::Query);
            let (job, counted) = f.run_preview(staged.to_json());
            assert!(matches!(counted.status, Status::Completed(_)));
            let named = f.layer.filter_preview(job).unwrap().reference();
            let apply = start(&mut f, FILTER_APPLY_ROW, json::object([("preview", named)])).unwrap();
            let other = c600_command::filter::preview_ref(job + 1, f.layer.revision().epoch);
            let receipt = f.layer.finish_program_job_with(apply, Ok(out_record(FILTER_APPLY_RECORD, other))).unwrap();
            assert_eq!(receipt.status.code(), Some(code::NAMED_OBJECT_INVALID), "{receipt:?}");
        }

        /// Rule 6.
        #[test]
        fn rule_6_two_openings_give_distinct_references() {
            let (mut a, mut b) = (p5_fixture(), p5_fixture());
            let (one, two) = (candidate(&mut a, "O30", FilterKind::Query), candidate(&mut b, "O30", FilterKind::Query));
            assert_ne!(one, two, "a reference names one opening's candidate");
        }

        /// Rule 7.
        #[test]
        fn rule_7_a_frozen_reference_rule_keeps_its_members() {
            for (kind, expr) in [(FilterKind::Identity, "O30.C3.bad"), (FilterKind::Position, "@O30.C3.bad")] {
                let mut f = p5_fixture();
                let rules = [FilterRule::reference(expr)];
                let staged = f.layer.prepare_filter_rules(&rules, None, kind, FilterComposition::Replace, 1).unwrap();
                let (job, counted) = f.run_preview(staged.to_json());
                assert!(matches!(counted.status, Status::Completed(_)), "{counted:?}");
                let named = f.layer.filter_preview(job).unwrap().reference();
                assert!(done(&f.apply_preview(named)));
                let resolved = f.layer.resolve_applied_membership().unwrap().expect("active");
                assert_eq!(resolved.reference.positions.into_iter().collect::<Vec<_>>(), [1000], "{kind:?}");
                assert_eq!(resolved.work, MemberSets::default(), "{kind:?}");
            }
        }

        /// Rule 7.
        #[test]
        fn rule_7_resolved_slots_are_the_home_slots_of_the_positions() {
            let mut f = p5_fixture();
            f.apply_expression("layer(C3, L1) & all", FilterKind::Query, FilterComposition::Replace);
            let resolved = f.layer.resolve_applied_membership().unwrap().expect("active");
            let members = f.layer.layer_members(2, 1).unwrap();
            let numbers = |ids: &[usize]| ids.iter().map(|&id| id as u32).collect::<std::collections::BTreeSet<u32>>();
            assert_eq!(resolved.work.positions, numbers(&members.pieces));
            assert_eq!(resolved.work.slots, numbers(&members.slots));
        }

        /// Applies `expr` as a live query and saves it as `name`.
        fn save(f: &mut P5Fixture, name: &str, expr: &str) {
            f.apply_expression(expr, FilterKind::Query, FilterComposition::Replace);
            let applied = f.layer.applied_filter_ref().unwrap();
            let r = f.save_applied_filter(applied, name, false);
            assert!(done(&r), "{name}: {r:?}");
        }

        fn active(layer: &CommandLayer) -> bool {
            matches!(layer.applied_filter_state(), AppliedFilterState::Active(_))
        }

        fn unavailable(layer: &CommandLayer) -> FilterUnavailable {
            match layer.applied_filter_state() {
                AppliedFilterState::Unavailable(why) => why,
                state => panic!("{state:?}"),
            }
        }

        fn counted(f: &mut P5Fixture, predicate: &FilterRef) -> u64 {
            let (job, counted) = f.run_preview(predicate.to_json());
            assert!(matches!(counted.status, Status::Completed(_)), "{counted:?}");
            job
        }

        /// The state that a refused step leaves as it was.
        fn standing(layer: &CommandLayer) -> (usize, String, [Option<c600_command::ActionHint>; 2]) {
            let hints = [layer.desk_hint(Direction::Undo), layer.desk_hint(Direction::Redo)];
            (layer.store().log.len(), format!("{:?} {:?}", layer.revision(), layer.records()), hints)
        }

        // ---- Rule 1 ----

        /// A definition that nothing has checked supplies nothing, in whatever order the names come. A valid one is
        /// usable as soon as they are there, and a layer predicate without them.
        #[test]
        fn rule_1_only_a_checked_definition_is_usable_before_after_and_with_a_context() {
            enum Then {
                Usable,
                Form,
            }
            let text_of = |def: &mut StoredFilter, text: &str| def.rules[0].text = text.to_owned();
            let cases: [(&str, &dyn Fn(&mut StoredFilter), Then); 7] = [
                ("O30 & cell(C3)", &|_| {}, Then::Usable),
                ("O30 & cell(C3)", &|def| text_of(def, "O30 & cell(C4)"), Then::Form),
                ("O30 & cell(C3)", &|def| text_of(def, "O30 and cell(C3)"), Then::Form),
                (
                    "O30 & cell(C3)",
                    &|def| def.bindings = vec![FilterBinding::Cell(9), FilterBinding::Orbit(30)],
                    Then::Form,
                ),
                ("O30 & cell(C3)", &|def| def.bindings.clear(), Then::Form),
                ("O30 & cell(C3)", &|def| def.bindings.reverse(), Then::Form),
                ("O30 & cell(C3)", &|def| text_of(def, "O30 & cell(C601)"), Then::Form),
            ];
            for (at, (expr, damage, then)) in cases.into_iter().enumerate() {
                let mut f = p5_fixture();
                save(&mut f, "Kept", expr);
                let whole = f.layer.applied_filter_ref().unwrap();
                let mut def = f.layer.applied_filter().unwrap().unwrap();
                damage(&mut def);
                let kept = SavedFilter { name: "Kept".into(), definition: def.clone() };
                let store = rewritten(f.layer.store(), FILTER_APPLY_RECORD, def.to_payload(), def.digest());
                let store = rewritten(&store, &saved_filter_record("Kept"), kept.to_payload(), kept.digest());

                let nothing_is_usable = |layer: &mut CommandLayer, refusal: &str| {
                    assert!(layer.recovery().is_none(), "case {at}: {:?}", layer.recovery());
                    assert_eq!(layer.applied_filter_ref(), None, "case {at}");
                    assert_eq!(layer.saved_filter_ref("Kept"), None, "case {at}");
                    assert!(layer.applied_filter().is_err(), "case {at}");
                    assert!(layer.resolve_applied_membership().is_err(), "case {at}");
                    let log = layer.store().log.len();
                    let named = FilterRef { job: whole.job, digest: def.digest() };
                    let args = json::object([("name", text("Again")), ("predicate", named.to_json())]);
                    // Another shell each time: the same command again would only give its receipt back.
                    let r = Shell::new(Secret::fixed(SECRET), refusal).invoke(layer, FILTER_SAVE_ROW, args).unwrap();
                    assert_eq!(r.status.code(), Some(refusal), "case {at}: {r:?}");
                    assert_eq!(layer.store().log.len(), log, "case {at}");
                };
                let settled = |layer: &mut CommandLayer| match then {
                    Then::Usable => {
                        assert!(active(layer), "case {at}: {:?}", layer.applied_filter_state());
                        assert_eq!(layer.applied_filter_ref().as_ref(), Some(&whole), "case {at}");
                        assert!(layer.saved_filter_ref("Kept").is_some(), "case {at}");
                        assert_eq!(layer.resolve_applied_membership().unwrap().unwrap().work.positions.len(), 24);
                    }
                    Then::Form => {
                        assert!(matches!(unavailable(layer), FilterUnavailable::Form(_)), "case {at}");
                        nothing_is_usable(layer, code::NAMED_OBJECT_INVALID);
                    }
                };

                let mut before = open(store.clone());
                before.set_provenance(Box::new(Reader));
                serve_all(&mut before);
                assert!(before.recovery().is_none(), "case {at}: {:?}", before.recovery());
                match unavailable(&before) {
                    FilterUnavailable::AwaitingNames => nothing_is_usable(&mut before, code::ROW_NOT_BUILT),
                    // Bindings out of their order are a fault that needs no names.
                    FilterUnavailable::Form(_) if at == 5 => nothing_is_usable(&mut before, code::NAMED_OBJECT_INVALID),
                    why => panic!("case {at}: {why:?}"),
                }
                before.set_filter_context(exact()).unwrap();
                settled(&mut before);

                // The evaluator's context, when the host pins none.
                let mut evaluated = open(store.clone());
                evaluated.set_provenance(Box::new(Reader));
                evaluated.set_filter_evaluator(Box::new(Shared));
                serve_all(&mut evaluated);
                settled(&mut evaluated);

                // The menu's context, which is there before the replay.
                let (table, secret) = (Table::h08().with_drafts(), Secret::fixed(SECRET));
                let mut menu = CommandLayer::open_with_menu(kernel(), table, secret, store, exact(), pinned()).unwrap();
                menu.set_provenance(Box::new(Reader));
                serve_all(&mut menu);
                settled(&mut menu);
            }
        }

        /// A text that no names can make a filter is no record of this format: the replay stops before it whether the
        /// names are there or not.
        #[test]
        fn rule_1_a_record_outside_the_grammar_stops_the_replay_with_and_without_names() {
            let mut f = p5_fixture();
            f.apply_expression("O30 & cell(C3)", FilterKind::Query, FilterComposition::Replace);
            let whole = f.layer.applied_filter().unwrap().unwrap();
            let damaged = |damage: &dyn Fn(&mut StoredFilter)| {
                let mut def = whole.clone();
                damage(&mut def);
                rewritten(f.layer.store(), FILTER_APPLY_RECORD, def.to_payload(), def.digest())
            };
            for store in [
                damaged(&|def| def.rules[0].text = "O30 & cell(C3".to_owned()),
                damaged(&|def| def.rules[0].text = String::new()),
            ] {
                let (table, secret) = (Table::h08().with_drafts(), Secret::fixed(SECRET));
                let named =
                    CommandLayer::open_with_menu(kernel(), table, secret, store.clone(), exact(), pinned()).unwrap();
                for layer in [open(store), named] {
                    assert_eq!(layer.recovery().map(|e| e.code), Some(code::UNADMITTED_JOURNAL_ACTION));
                    assert_eq!(layer.applied_filter_ref(), None);
                }
            }
        }

        /// The I_a menu, whose fixture the journal's tests pin.
        fn pinned() -> c600_jumble::twist::Menu {
            let path = repository().join("research/jumbling/fixtures/wj-I_a.json");
            let fixture = json::parse(&std::fs::read(path).unwrap()).unwrap();
            c600_jumble::twist::Menu::from_record(&exact(), fixture.get("menu").unwrap()).unwrap()
        }

        /// The one definition that needs no names: a single layer predicate with its cell.
        #[test]
        fn rule_1_a_canonical_layer_needs_no_names() {
            let mut f = p5_fixture();
            save(&mut f, "Shell", "layer(C3, L1)");
            let whole = f.layer.applied_filter_ref();
            let wanted = f.layer.resolve_applied_membership().unwrap();
            let bare = open(f.layer.store().clone());
            assert!(active(&bare), "{:?}", bare.applied_filter_state());
            assert_eq!(bare.applied_filter_ref(), whole);
            assert!(bare.saved_filter_ref("Shell").is_some());
            assert_eq!(bare.resolve_applied_membership().unwrap(), wanted);

            // With another cell bound it is no layer predicate, so it waits, and then it is refused.
            let mut def = f.layer.applied_filter().unwrap().unwrap();
            def.bindings = vec![FilterBinding::Cell(9)];
            let store = f.layer.store().clone();
            let mut short = store.clone();
            short.log.pop();
            let mut other = open(rewritten(&short, FILTER_APPLY_RECORD, def.to_payload(), def.digest()));
            assert!(other.recovery().is_none(), "{:?}", other.recovery());
            assert_ne!(other.applied_filter_ref(), whole);
            assert_eq!(other.applied_filter_ref(), None, "{:?}", other.applied_filter_state());
            other.set_filter_context(exact()).unwrap();
            assert!(matches!(unavailable(&other), FilterUnavailable::Form(_)));
        }

        // ---- Rule 2 ----

        #[test]
        fn named_origin_survives_history_but_equal_rewrite_does_not() {
            for expr in ["set(\"Dep\")", "set(\"Nested\") | O05"] {
                let mut f = p5_fixture();
                assert!(done(&f.save_set("identity", "Dep", &[1000], false)));
                save(&mut f, "Nested", "set(\"Dep\")");
                f.apply_expression(expr, FilterKind::Query, FilterComposition::Replace);
                let whole = f.layer.applied_filter_ref().unwrap();
                let changed = |layer: &CommandLayer| {
                    assert!(matches!(unavailable(layer), FilterUnavailable::DependencyChanged(_)), "{expr}");
                    assert_eq!(layer.applied_filter_ref(), None, "{expr}");
                };
                let stands = |layer: &CommandLayer| {
                    assert!(active(layer), "{expr}: {:?}", layer.applied_filter_state());
                    assert_eq!(layer.applied_filter_ref().as_ref(), Some(&whole), "{expr}");
                };
                stands(&f.layer);
                assert!(done(&f.save_set("identity", "Dep", &[1000], true)));
                // An equal value written again is another write.
                changed(&f.layer);
                undo(&mut f);
                stands(&f.layer);
                f.layer = reopen_p5(&f.layer);
                f.shell = Shell::new(Secret::fixed(SECRET), "shell");
                stands(&f.layer);
                assert!(f.layer.saved_filter_ref("Nested").is_some());
                redo(&mut f);
                changed(&f.layer);
                assert_eq!(f.layer.saved_filter_ref("Nested"), None, "it names the same set");
                changed(&reopen_p5(&f.layer));
            }
        }

        // ---- Rule 3 ----

        /// A replacement names what it replaces. Whatever happens to that name between the approval and the write stops
        /// the save, also what ends with the name as free as it was.
        #[test]
        fn rule_3_every_change_of_the_destination_stops_the_save() {
            // Deleted after the approval, before the save is asked for.
            let mut f = p5_fixture();
            save(&mut f, "Edges", "O30");
            let applied = f.layer.applied_filter_ref().unwrap();
            let existing = f.layer.saved_filter_ref("Edges").unwrap();
            f.layer.approve_filter_save_replace(&applied, &existing).unwrap();
            undo(&mut f);
            let before = standing(&f.layer);
            let args = json::object([("name", text("Edges")), ("predicate", applied.to_json())]);
            let refused = start(&mut f, FILTER_SAVE_ROW, args.clone()).unwrap_err();
            assert_eq!(refused.status.code(), Some(code::REVISION_CHANGED), "{refused:?}");
            assert_eq!(standing(&f.layer), before);

            // Free at the admission; another save takes the name and is undone while this one runs.
            let late = start(&mut f, FILTER_SAVE_ROW, args.clone()).unwrap();
            let other = start(&mut f, FILTER_SAVE_ROW, args).unwrap();
            let entry = || Ok(out_record(FILTER_SAVE_ROW, Value::Null));
            assert!(done(&f.layer.finish_program_job_with(other, entry()).unwrap()));
            undo(&mut f);
            assert!(f.layer.record(&saved_filter_record("Edges")).is_none());
            let before = standing(&f.layer);
            assert!(before.2[1].is_some(), "the undone save can be redone");
            let receipt = f.layer.finish_program_job_with(late, entry()).unwrap();
            assert_eq!(receipt.status.code(), Some(code::REVISION_CHANGED), "{receipt:?}");
            assert_eq!(standing(&f.layer), before);
            redo(&mut f);
            assert!(f.layer.saved_filter_ref("Edges").is_some());
        }

        /// The graph is checked with the save in it, so no save closes a cycle or gives a name two meanings.
        #[test]
        fn rule_3_a_save_that_reaches_itself_or_a_saved_set_is_refused() {
            let mut f = p5_fixture();
            save(&mut f, "Loop", "O30");
            save(&mut f, "Middle", "set(\"Loop\")");
            f.apply_expression("set(\"Middle\")", FilterKind::Query, FilterComposition::Replace);
            let applied = f.layer.applied_filter_ref().unwrap();
            let log = f.layer.store().log.len();
            let refused = f.save_applied_filter(applied, "Loop", true);
            assert_eq!(refused.status.code(), Some(code::NAMED_OBJECT_INVALID), "{refused:?}");
            assert!(done(&f.save_set("identity", "Edges", &[1000], false)));
            let refused = f.save_applied_filter(f.layer.applied_filter_ref().unwrap(), "Edges", false);
            assert_eq!(refused.status.code(), Some(code::NAMED_OBJECT_INVALID), "{refused:?}");
            assert_eq!(f.layer.store().log.len(), log + 1, "only the set was written");
        }

        /// Two ways to one shared tail: the short one is legal, the long one is one name too deep. The refusal does not
        /// depend on which of them the filter names first.
        #[test]
        fn rule_3_the_longest_way_to_a_shared_name_counts() {
            let mut f = p5_fixture();
            save(&mut f, "Chain1", "O30");
            for i in 2..=10 {
                save(&mut f, &format!("Chain{i}"), &format!("set(\"Chain{}\")", i - 1));
            }
            save(&mut f, "X1", "set(\"Chain10\")");
            for i in 2..=6 {
                save(&mut f, &format!("X{i}"), &format!("set(\"X{}\")", i - 1));
            }
            for (at, (text, legal)) in [
                ("set(\"Chain10\") | set(\"X6\")", false),
                ("set(\"X6\") | set(\"Chain10\")", false),
                ("set(\"Chain10\") | set(\"X5\")", true),
                ("set(\"X5\") | set(\"Chain10\")", true),
            ]
            .into_iter()
            .enumerate()
            {
                // The filter itself is legal: its longest way is 16 or 15 names. A name for it is one more.
                f.apply_expression(text, FilterKind::Query, FilterComposition::Replace);
                let applied = f.layer.applied_filter_ref().unwrap();
                let log = f.layer.store().log.len();
                let r = f.save_applied_filter(applied, &format!("Top{at}"), false);
                assert_eq!(done(&r), legal, "{text}: {r:?}");
                assert_eq!(f.layer.store().log.len(), log + usize::from(legal), "{text}");
                if !legal {
                    assert_eq!(r.status.code(), Some(code::NAMED_OBJECT_INVALID), "{text}: {r:?}");
                }
            }
        }

        /// 64 names are the most a filter may reach. A save counts the name it makes.
        #[test]
        fn rule_3_sixty_four_names_are_legal_and_sixty_five_are_not() {
            let mut f = p5_fixture();
            for i in 0..65 {
                assert!(done(&f.save_set("identity", &format!("S{i}"), &[1000 + i], false)));
            }
            let union =
                |names: std::ops::Range<u64>| names.map(|i| format!("set(\"S{i}\")")).collect::<Vec<_>>().join(" | ");
            let over = candidate(&mut f, &union(0..65), FilterKind::Query);
            let (_, refused) = f.run_preview(over.to_json());
            assert_eq!(refused.status.code(), Some(code::NAMED_OBJECT_INVALID), "{refused:?}");
            f.apply_expression(&union(0..64), FilterKind::Query, FilterComposition::Replace);
            assert_eq!(f.layer.resolve_applied_membership().unwrap().unwrap().work.positions.len(), 64);
            let refused = f.save_applied_filter(f.layer.applied_filter_ref().unwrap(), "All", false);
            assert_eq!(refused.status.code(), Some(code::NAMED_OBJECT_INVALID), "{refused:?}");
            save(&mut f, "All", &union(0..63));
        }

        /// A saved query binds exactly the names it reaches. A journal in which one binds a name too few stops at its
        /// save; one that binds a name too many can be replayed, and nothing uses it.
        #[test]
        fn rule_3_an_inner_query_with_a_missing_or_a_surplus_binding_is_refused() {
            let mut f = p5_fixture();
            assert!(done(&f.save_set("identity", "Dep", &[1000], false)));
            assert!(done(&f.save_set("identity", "Other", &[1001], false)));
            save(&mut f, "Middle", "set(\"Dep\")");
            let surplus = {
                f.apply_expression("set(\"Other\")", FilterKind::Query, FilterComposition::Replace);
                f.layer.applied_filter().unwrap().unwrap().bindings
            };
            save(&mut f, "Outer", "set(\"Middle\")");
            let whole = f.layer.applied_filter().unwrap().unwrap();
            let with = |bindings: Vec<FilterBinding>| {
                let definition = StoredFilter::query(whole.model.clone(), whole.rules.clone(), bindings);
                let outer = SavedFilter { name: "Outer".into(), definition: definition.clone() };
                let store =
                    rewritten(f.layer.store(), FILTER_APPLY_RECORD, definition.to_payload(), definition.digest());
                rewritten(&store, &saved_filter_record("Outer"), outer.to_payload(), outer.digest())
            };

            let is_dep = |b: &FilterBinding| matches!(b, FilterBinding::Named { name, .. } if name == "Dep");
            let missing = with(whole.bindings.iter().filter(|b| !is_dep(b)).cloned().collect());
            let layer = reopen_p5(&open(missing));
            assert_eq!(layer.recovery().map(|e| e.code), Some(code::UNADMITTED_JOURNAL_ACTION));
            assert!(layer.record(&saved_filter_record("Outer")).is_none(), "nothing of the save is applied");
            assert!(layer.record(FILTER_APPLY_RECORD).is_some(), "the action before it stands");

            let mut g = p5_fixture();
            g.layer = reopen_p5(&open(with(whole.bindings.iter().chain(&surplus).cloned().collect())));
            assert!(g.layer.recovery().is_none(), "{:?}", g.layer.recovery());
            assert!(matches!(unavailable(&g.layer), FilterUnavailable::Form(_)));
            assert_eq!(g.layer.saved_filter_ref("Outer"), None);
            let root = candidate(&mut g, "set(\"Outer\")", FilterKind::Query);
            let (_, refused) = g.run_preview(root.to_json());
            assert_eq!(refused.status.code(), Some(code::NAMED_OBJECT_INVALID), "{refused:?}");
        }

        // ---- Rule 4 ----

        /// A record over a limit is refused on the borrowed value: nothing copies it whole and nothing hashes it, in a
        /// replay, when a name is resolved, when a count is captured and when its freshness is checked again.
        #[test]
        fn rule_4_an_oversized_record_is_neither_copied_nor_hashed() {
            use c600_command::filter::probe::counts;

            let mut f = p5_fixture();
            let whole = f.apply_expression("O30", FilterKind::Query, FilterComposition::Replace);
            let of = |rules: Vec<FilterRule>, bindings: Vec<FilterBinding>| {
                StoredFilter::query(whole.model.clone(), rules, bindings).to_payload()
            };
            let long = vec!["O30"; 400].join(" | ");
            let most = MAX_FILTER_AGGREGATE_CHARS / long.len() + 1;
            assert!(most <= MAX_FILTER_RULES);
            let cells = (0..=MAX_FILTER_BINDINGS as u64).map(FilterBinding::Cell).collect();
            for (what, payload) in [
                ("rules", of(vec![FilterRule::work("O30"); MAX_FILTER_RULES + 1], vec![FilterBinding::Orbit(30)])),
                ("bindings", of(vec![FilterRule::work("O30")], cells)),
                ("text", of(vec![FilterRule::work(long); most], vec![FilterBinding::Orbit(30)])),
            ] {
                assert!(StoredFilter::from_payload(&payload).is_err(), "{what}");
                let store = rewritten(f.layer.store(), FILTER_APPLY_RECORD, payload, "0".repeat(64));
                let before = counts();
                let layer = open(store);
                assert_eq!(counts(), before, "{what}: the replay");
                assert_eq!(layer.recovery().map(|e| e.code), Some(code::UNADMITTED_JOURNAL_ACTION), "{what}");
                assert!(layer.records().is_empty(), "{what}");
            }

            // A saved set belongs to `set.save`, so a damaged one is replayed; no filter reads past its limits.
            let mut f = p5_fixture();
            assert!(done(&f.save_set("identity", "Big", &[1000, 1001], false)));
            f.apply_expression("set(\"Big\")", FilterKind::Query, FilterComposition::Replace);
            let entry = f.layer.record(&saved_set_record("Big")).unwrap().payload.clone();
            let with_members = |members: Vec<Value>| {
                let Value::Object(mut fields) = entry.clone() else { panic!("{entry:?}") };
                fields.insert("members".into(), Value::Array(members));
                Value::Object(fields)
            };
            let digits = json::object([("int", text(&"9".repeat(4_000)))]);
            for (what, payload) in [
                ("digits", with_members(vec![digits])),
                ("members", with_members((0..=c600_kernel::PIECES as u64).map(int_val).collect())),
            ] {
                let mut g = p5_fixture();
                g.layer =
                    reopen_p5(&open(rewritten(f.layer.store(), &saved_set_record("Big"), payload, "0".repeat(64))));
                assert!(g.layer.recovery().is_none(), "{what}: {:?}", g.layer.recovery());
                let named = candidate(&mut g, "set(\"Big\")", FilterKind::Query);
                let before = counts();
                let refused = edit(&mut g, &named).1;
                assert_eq!(refused.status.code(), Some(code::NAMED_OBJECT_INVALID), "{what}: {refused:?}");
                assert_eq!(counts(), before, "{what}: the name is resolved");

                // The applied filter names the set too, so a count of another filter reads it. What is copied and
                // hashed is the applied definition, which is in the limits: as much as when the set is not there.
                let probe = |f: &mut P5Fixture| {
                    let staged = candidate(f, "O30", FilterKind::Query);
                    let before = counts();
                    let job = counted(f, &staged);
                    assert!(!active(&f.layer) && f.layer.filter_fresh(f.layer.filter_preview(job).unwrap()));
                    let after = counts();
                    (after.0 - before.0, after.1 - before.1)
                };
                let mut absent = p5_fixture();
                let mut store = f.layer.store().clone();
                let write =
                    store.log.iter_mut().flat_map(|t| &mut t.records).find(|w| w.name == saved_set_record("Big"));
                write.unwrap().name = saved_set_record("Small");
                absent.layer = reopen_p5(&open(store));
                assert!(absent.layer.recovery().is_none(), "{:?}", absent.layer.recovery());
                assert_eq!(probe(&mut g), probe(&mut absent), "{what}: a count is captured and checked again");
            }
        }

        // ---- Rule 5 ----

        /// Each filter row writes its one record and nothing else. A journal that says otherwise stops before the action,
        /// and nothing of the action is applied.
        #[test]
        fn rule_5_the_journal_of_every_filter_row_holds_its_one_record() {
            let mut f = p5_fixture();
            let staged = candidate(&mut f, "O30", FilterKind::Query);
            assert!(done(&edit(&mut f, &staged).1));
            save(&mut f, "My Edges", "O30");
            let object = CanonicalObjectRef::of(Object::Orbit(5)).to_json();
            let preset =
                start(&mut f, FILTER_PRESET_ROW, json::object([("object", object), ("preset", text("orbit"))]));
            let entry = |row: &str| Ok(out_record(row, Value::Null));
            assert!(done(&f.layer.finish_program_job_with(preset.unwrap(), entry(FILTER_PRESET_ROW)).unwrap()));
            let saved = f.layer.saved_filter_ref("My Edges").unwrap();
            let load = start(&mut f, FILTER_LOAD_ROW, json::object([("filter", saved.to_json())])).unwrap();
            assert!(done(&f.layer.finish_program_job_with(load, entry(FILTER_LOAD_ROW)).unwrap()));

            let log = f.layer.store().log.clone();
            let rows: Vec<&str> = log.iter().map(|t| t.row.as_str()).collect();
            assert_eq!(rows, [FILTER_EDIT_ROW, FILTER_APPLY_ROW, FILTER_SAVE_ROW, FILTER_PRESET_ROW, FILTER_LOAD_ROW]);
            let mut whole = f.layer.store().clone();
            for (at, transaction) in log.iter().enumerate() {
                let row = transaction.row.as_str();
                whole.log.truncate(at);
                whole.log.extend_from_slice(&log[at..=at]);
                assert!(open(whole.clone()).recovery().is_none(), "{row} as it was written");
                whole.log.pop();
                let before = open(whole.clone());

                let own = transaction.records[0].clone();
                let named = |name: &str| {
                    let mut write = own.clone();
                    write.name = name.to_owned();
                    write
                };
                let absent = {
                    let mut write = own.clone();
                    write.value = None;
                    write
                };
                let elsewhere = match own.name.as_str() {
                    FILTER_DRAFT_RECORD => FILTER_APPLY_RECORD,
                    _ => FILTER_DRAFT_RECORD,
                };
                let mut damages = vec![
                    ("no write", vec![], None),
                    ("an extra write", vec![own.clone(), named("other")], None),
                    ("an extra write before it", vec![named("other"), own.clone()], None),
                    ("another record", vec![named("other")], None),
                    ("another filter record", vec![named(elsewhere)], None),
                    ("the record twice", vec![own.clone(), own.clone()], None),
                    ("the record removed", vec![absent], None),
                    ("another result", vec![own.clone()], Some("0".repeat(64))),
                ];
                if row == FILTER_SAVE_ROW {
                    damages.push(("another saved name", vec![named(&saved_filter_record("Edges"))], None));
                    damages.push(("another spelling", vec![named("filter/saved/My%20%45dges")], None));
                    let mut other = SavedFilter::from_payload(&own.value.as_ref().unwrap().payload).unwrap();
                    other.definition.rules[0].scope = RuleScope::Reference;
                    let mut write = own.clone();
                    write.value.as_mut().unwrap().payload = other.to_payload();
                    damages.push(("another definition", vec![write], Some(other.digest())));
                }
                if [FILTER_PRESET_ROW, FILTER_LOAD_ROW].contains(&row) {
                    let mut write = own.clone();
                    let value = write.value.as_mut().unwrap();
                    let Value::Object(draft) = &mut value.payload else { panic!("a draft") };
                    draft.insert("composition".into(), text("union"));
                    let result = c600_command::digest(&value.payload);
                    damages.push(("a draft that does not replace", vec![write], Some(result)));
                }
                for (what, records, result) in damages {
                    let mut damaged = transaction.clone();
                    damaged.records = records;
                    damaged.result = result.or(damaged.result);
                    let mut store = whole.clone();
                    store.log.push(damaged);
                    let layer = open(store);
                    assert_eq!(
                        layer.recovery().map(|e| e.code),
                        Some(code::UNADMITTED_JOURNAL_ACTION),
                        "{row}, {what}: {:?}",
                        layer.recovery()
                    );
                    assert_eq!(layer.records(), before.records(), "{row}, {what}");
                    assert_eq!(layer.snapshot().digest(), before.snapshot().digest(), "{row}, {what}");
                    assert_eq!(layer.applied_filter_ref(), before.applied_filter_ref(), "{row}, {what}");
                }
                whole.log.push(transaction.clone());
            }
        }

        /// The reference that sessions applied before `filter-1` is a record of its owner: it replays and is
        /// unavailable, the row that owns it writes the next one, and no other row may write it.
        #[test]
        fn rule_5_a_reference_from_before_the_format_replays_under_its_owner() {
            let mut f = p5_fixture();
            f.apply_expression("O30", FilterKind::Query, FilterComposition::Replace);
            let legacy = json::object([("epoch", int_val(1)), ("job", int_val(17))]);
            let store = rewritten(f.layer.store(), FILTER_APPLY_RECORD, legacy, "0".repeat(64));
            let mut g = p5_fixture();
            g.layer = reopen_p5(&open(store.clone()));
            assert!(g.layer.recovery().is_none(), "{:?}", g.layer.recovery());
            assert_eq!(unavailable(&g.layer), FilterUnavailable::OtherEpoch);
            assert_eq!(g.layer.applied_filter_ref(), None);
            g.apply_expression("O05", FilterKind::Query, FilterComposition::Replace);
            assert!(active(&g.layer));

            let mut stolen = store;
            stolen.log.last_mut().unwrap().row = "tool.other".to_owned();
            assert_eq!(open(stolen).recovery().map(|e| e.code), Some(code::UNADMITTED_JOURNAL_ACTION));
        }

        // ---- Rule 6 ----

        /// Only the report that names the running request ends it. Another layer's result or failure, a report before
        /// the job is taken, a second one and one from before a restart leave the pending count, the running job and the
        /// receipts as they were.
        #[test]
        fn rule_6_only_the_running_requests_own_report_ends_it() {
            let failure = || Error::new(code::ROW_NOT_BUILT, "a worker's failure");
            let (mut a, mut b) = (p5_fixture(), p5_fixture());
            let one = candidate(&mut a, "O30", FilterKind::Query);
            let other = candidate(&mut b, "O30", FilterKind::Query);
            let asked = preview_args(&a, &one);
            let receipt = a.shell.invoke(&mut a.layer, FILTER_PREVIEW_ROW, asked).unwrap();
            let Status::Running(job) = receipt.status else { panic!("{receipt:?}") };
            let foreign_args = preview_args(&b, &other);
            let foreign_job = start(&mut b, FILTER_PREVIEW_ROW, foreign_args).unwrap();
            let foreign = b.layer.filter_preview_request(foreign_job).unwrap().clone();
            let own = a.layer.filter_preview_request(job).unwrap().clone();

            let ignored = |f: &mut P5Fixture, asked: &Receipt, request: &FilterPreviewRequest, what: &str| {
                let look = |layer: &CommandLayer| {
                    let receipt = layer.outcome(&asked.command, &asked.request).map(|r| format!("{r:?}"));
                    (layer.pending_filter_jobs(), layer.live_jobs(), receipt, standing(layer))
                };
                let before = look(&f.layer);
                assert!(f.layer.finish_filter_preview(request.handle().failed(failure())).is_none(), "{what}");
                let answer = f.evaluator.evaluate(request).unwrap();
                assert!(f.layer.finish_filter_preview(FilterReport::evaluated(answer)).is_none(), "{what}");
                assert_eq!(look(&f.layer), before, "{what}");
            };
            ignored(&mut a, &receipt, &foreign, "another layer's, while the job is queued");
            ignored(&mut a, &receipt, &own, "its own, while the job is queued");
            assert_eq!(a.layer.take_program_job().map(|j| j.job), Some(job));
            ignored(&mut a, &receipt, &foreign, "another layer's, while the job runs");
            assert_eq!(a.layer.pending_filter_jobs(), 1);
            let answer = a.evaluator.evaluate(&own).unwrap();
            let done_once = a.layer.finish_filter_preview(FilterReport::evaluated(answer)).unwrap();
            assert!(matches!(done_once.status, Status::Completed(_)), "{done_once:?}");
            ignored(&mut a, &receipt, &own, "a second one");

            // A reference of another opening names nothing here.
            let answer = b.evaluator.evaluate(&foreign).unwrap();
            b.layer.finish_filter_preview(FilterReport::evaluated(answer)).unwrap();
            let elsewhere = b.layer.filter_preview(foreign_job).unwrap().reference();
            assert_ne!(elsewhere, a.layer.filter_preview(job).unwrap().reference());
            let before = standing(&a.layer);
            let refused = a.apply_preview(elsewhere);
            assert_eq!(refused.status.code(), Some(code::STALE_FILTER_PREVIEW), "{refused:?}");
            assert_eq!(standing(&a.layer), before);

            // A restart, then the same work again: the old report does not end the new job.
            a.layer.restart(Secret::fixed([9; 32]));
            a.shell = Shell::new(Secret::fixed([9; 32]), "shell");
            let again = a.layer.prepare_filter("O30", None, FilterKind::Query, FilterComposition::Replace, 1).unwrap();
            let asked = preview_args(&a, &again);
            let receipt = a.shell.invoke(&mut a.layer, FILTER_PREVIEW_ROW, asked).unwrap();
            let Status::Running(replacement) = receipt.status else { panic!("{receipt:?}") };
            assert_eq!(a.layer.take_program_job().map(|j| j.job), Some(replacement));
            ignored(&mut a, &receipt, &own, "one from before the restart");
            assert_eq!(a.layer.pending_filter_jobs(), 1);
        }

        /// The two barriers of P5-05 with an edited draft: a newer preparation, of an equal generation too, stops the
        /// draft's count and its apply.
        #[test]
        fn rule_6_a_newer_candidate_stops_the_count_and_the_apply_of_an_edited_draft() {
            for generation in [1, 2] {
                let edited = |f: &mut P5Fixture| {
                    let staged = candidate(f, "O30", FilterKind::Query);
                    let (job, receipt) = edit(f, &staged);
                    assert!(done(&receipt), "{receipt:?}");
                    FilterRef { job, digest: f.layer.draft_filter().unwrap().digest() }
                };
                let newer = |f: &mut P5Fixture| {
                    f.layer
                        .prepare_filter("O00", None, FilterKind::Query, FilterComposition::Replace, generation)
                        .unwrap()
                };
                let mut f = p5_fixture();
                let draft = edited(&mut f);
                let args = preview_args(&f, &draft);
                let asked = f.shell.invoke(&mut f.layer, FILTER_PREVIEW_ROW, args).unwrap();
                let Status::Running(job) = asked.status else { panic!("{asked:?}") };
                f.layer.take_program_job().unwrap();
                let request = f.layer.filter_preview_request(job).unwrap().clone();
                let next = newer(&mut f);
                let before = standing(&f.layer);
                let answer = f.evaluator.evaluate(&request);
                assert!(f.layer.finish_filter_preview(request.handle().report(answer)).is_none());
                let outcome = f.layer.outcome(&asked.command, &asked.request).unwrap();
                assert_eq!(outcome.status.code(), Some(code::STALE_FILTER_PREVIEW));
                assert!(f.layer.filter_preview(job).is_none());
                assert_eq!(standing(&f.layer), before);
                counted(&mut f, &next);

                let mut f = p5_fixture();
                let draft = edited(&mut f);
                let job = counted(&mut f, &draft);
                let named = f.layer.filter_preview(job).unwrap().reference();
                let apply = start(&mut f, FILTER_APPLY_ROW, json::object([("preview", named.clone())])).unwrap();
                newer(&mut f);
                let before = standing(&f.layer);
                let out = out_record(FILTER_APPLY_RECORD, named);
                let receipt = f.layer.finish_program_job_with(apply, Ok(out)).unwrap();
                assert_eq!(receipt.status.code(), Some(code::STALE_FILTER_PREVIEW), "{receipt:?}");
                assert_eq!(standing(&f.layer), before);
                assert_eq!(f.layer.applied_filter().unwrap(), None);
            }
        }

        // ---- The read of 3550408f ----

        /// What a staged filter can be asked for with, besides the editor's own candidate: a preset, a saved filter and the
        /// standing layer predicate.
        fn staged_requests(f: &mut P5Fixture) -> [(&'static str, Value); 3] {
            save(f, "Kept", "O30 & cell(C3)");
            let pair = json::object([("cell", Value::Int(2)), ("layer", Value::Int(1))]);
            let job = start(f, STRUCTURE_LAYER_ROW, pair).unwrap();
            let out = out_record(STRUCTURE_LAYER_ROW, json::object([("cell", int_val(2)), ("layer", int_val(1))]));
            assert!(done(&f.layer.finish_program_job_with(job, Ok(out.clone())).unwrap()));
            let saved = f.layer.saved_filter_ref("Kept").unwrap();
            let orbit = CanonicalObjectRef::of(Object::Orbit(5)).to_json();
            [
                (FILTER_PRESET_ROW, json::object([("object", orbit), ("preset", text("orbit"))])),
                (FILTER_LOAD_ROW, json::object([("filter", saved.to_json())])),
                (FILTER_EDIT_ROW, json::object([("predicate", FilterRef { job, digest: out.digest() }.to_json())])),
            ]
        }

        fn staged(f: &mut P5Fixture, job: u64) -> Receipt {
            f.layer.finish_program_job_with(job, Ok(out_record(FILTER_DRAFT_RECORD, Value::Null))).unwrap()
        }

        /// F2: what stages a filter is stamped when it is asked for. One that completes after the solver has typed
        /// something newer changes nothing but its own job's answer.
        #[test]
        fn a_staged_filter_does_not_replace_one_that_was_typed_after_it_was_asked_for() {
            for which in 0..3 {
                let mut f = p5_fixture();
                let (row, args) = staged_requests(&mut f)[which].clone();
                let late = start(&mut f, row, args).unwrap();
                let typed = candidate(&mut f, "O00", FilterKind::Query);
                let count = counted(&mut f, &typed);
                let before = standing(&f.layer);
                let receipt = staged(&mut f, late);
                assert_eq!(receipt.status.code(), Some(code::STALE_FILTER_PREVIEW), "{row}: {receipt:?}");
                assert_eq!(standing(&f.layer), before, "{row}");
                assert_eq!(f.layer.pending_filter_jobs(), 0, "{row}");
                // What was typed is as it was: it is staged and its count is applied.
                assert!(done(&edit(&mut f, &typed).1), "{row}");
                let named = f.layer.filter_preview(count).expect("the count is kept").reference();
                assert!(done(&f.apply_preview(named)), "{row}");
            }
        }

        /// F2, between two that are staged: the one asked for last stands, in whatever order they complete, and one that
        /// fails leaves the typed filter, its count and the draft as they were.
        #[test]
        fn of_two_staged_filters_the_one_asked_for_last_stands() {
            for (first, second) in [(0, 1), (1, 0), (0, 2), (2, 1)] {
                for newest_first in [false, true] {
                    let mut f = p5_fixture();
                    let requests = staged_requests(&mut f);
                    let [older, newer] = [first, second].map(|which| requests[which].clone());
                    let what = format!("{} then {}, newest first: {newest_first}", older.0, newer.0);
                    let older = start(&mut f, older.0, older.1).unwrap();
                    let newer = start(&mut f, newer.0, newer.1).unwrap();
                    for job in if newest_first { [newer, older] } else { [older, newer] } {
                        let receipt = staged(&mut f, job);
                        let refused = (job == older).then_some(code::STALE_FILTER_PREVIEW);
                        assert_eq!(receipt.status.code(), refused, "{what}: {receipt:?}");
                    }
                    let draft = FilterRef { job: newer, digest: f.layer.draft_filter().expect(&what).digest() };
                    counted(&mut f, &draft);
                }
            }
            let mut f = p5_fixture();
            let requests = staged_requests(&mut f);
            let typed = candidate(&mut f, "O00", FilterKind::Query);
            let (job, receipt) = edit(&mut f, &typed);
            assert!(done(&receipt), "{receipt:?}");
            let draft = FilterRef { job, digest: f.layer.draft_filter().unwrap().digest() };
            let count = counted(&mut f, &typed);
            for (row, args) in requests {
                let failing = start(&mut f, row, args).unwrap();
                let error = Error::new(code::ROW_NOT_BUILT, "the entry failed");
                let receipt = f.layer.finish_program_job_with(failing, Err(error)).unwrap();
                assert_eq!(receipt.status.code(), Some(code::ROW_NOT_BUILT), "{row}");
                assert!(f.layer.filter_preview(count).is_some_and(|kept| f.layer.filter_fresh(kept)), "{row}");
            }
            counted(&mut f, &draft);
            counted(&mut f, &typed);
        }

        /// F3: nine counts of one filter leave one kept preview, the newest. The others are applied as a stale one is,
        /// and an apply that runs publishes the count it was admitted with, though a later one of the same took its place.
        #[test]
        fn nine_counts_of_one_filter_keep_one_preview() {
            let mut f = p5_fixture();
            let typed = candidate(&mut f, "O30", FilterKind::Query);
            let mut counts: Vec<(u64, Value)> = Vec::new();
            for _ in 0..9 {
                let job = counted(&mut f, &typed);
                counts.push((job, f.layer.filter_preview(job).expect("the newest is kept").reference()));
                let kept = counts.iter().filter(|(job, _)| f.layer.filter_preview(*job).is_some()).count();
                assert_eq!(kept, 1, "after {} counts", counts.len());
            }
            let (_, newest) = counts.pop().unwrap();
            let before = standing(&f.layer);
            for (job, replaced) in counts {
                let refused = f.apply_preview(replaced);
                assert_eq!(refused.status.code(), Some(code::STALE_FILTER_PREVIEW), "{job}: {refused:?}");
            }
            assert_eq!(standing(&f.layer), before);
            let apply = start(&mut f, FILTER_APPLY_ROW, json::object([("preview", newest.clone())])).unwrap();
            counted(&mut f, &typed);
            let receipt = f.layer.finish_program_job_with(apply, Ok(out_record(FILTER_APPLY_RECORD, newest))).unwrap();
            assert!(done(&receipt), "{receipt:?}");
        }

        /// A report that names a typed count by its job alone ends the job: an answer is refused, since it names no
        /// request, and an error is the job's. While the job is queued it changes nothing.
        #[test]
        fn a_report_by_the_job_alone_ends_a_typed_count_as_failed() {
            let failure = || Error::new(code::ROW_NOT_BUILT, "the worker failed");
            for (result, refusal) in
                [(Ok(JobOutput::of(Value::Null)), code::NAMED_OBJECT_INVALID), (Err(failure()), code::ROW_NOT_BUILT)]
            {
                let mut f = p5_fixture();
                let typed = candidate(&mut f, "O30", FilterKind::Query);
                let args = preview_args(&f, &typed);
                let asked = f.shell.invoke(&mut f.layer, FILTER_PREVIEW_ROW, args).unwrap();
                let Status::Running(job) = asked.status else { panic!("{asked:?}") };
                let before = standing(&f.layer);
                assert!(f.layer.finish_program_job_with(job, result.clone()).is_none(), "the job is queued");
                assert_eq!((f.layer.pending_filter_jobs(), f.layer.live_jobs().len()), (1, 1));
                assert_eq!(f.layer.take_program_job().map(|program| program.job), Some(job));
                let request = f.layer.filter_preview_request(job).unwrap().clone();
                let receipt = f.layer.finish_program_job_with(job, result.clone()).expect("the job has ended");
                assert_eq!(receipt.status.code(), Some(refusal), "{receipt:?}");
                assert_eq!((f.layer.pending_filter_jobs(), f.layer.live_jobs().len()), (0, 0));
                assert!(f.layer.filter_preview(job).is_none());
                let answer = f.evaluator.evaluate(&request);
                assert!(f.layer.finish_filter_preview(request.handle().report(answer)).is_none(), "too late");
                assert!(f.layer.finish_program_job_with(job, result).is_none(), "a second one");
                assert_eq!(standing(&f.layer), before);
                counted(&mut f, &typed);
            }
        }

        /// With Jumble on an applied filter of any kind has no members and says why, as before, and it stands: with
        /// Jumble off again it selects what it selected.
        #[test]
        fn an_applied_filter_has_no_members_while_jumble_is_on() {
            let fixture = std::fs::read(repository().join("research/jumbling/fixtures/wj-I_a.json")).unwrap();
            let menu = json::parse(&fixture).unwrap().get("menu").expect("a menu").clone();
            let mut f = p5_fixture();
            f.layer.pin_menu(exact(), c600_jumble::twist::Menu::from_record(&exact(), &menu).unwrap()).unwrap();
            f.commit_word(&[1, 5]);
            let cross = |f: &mut P5Fixture, row: &str| {
                let args = json::object([("revision", f.layer.revision().to_json())]);
                let press = f.shell.prepare(&f.layer, row, args).unwrap();
                let receipt = f.shell.send(&mut f.layer, press);
                assert!(matches!(receipt.status, Status::Committed(_)), "{row}: {receipt:?}");
            };
            for kind in [FilterKind::Query, FilterKind::Position, FilterKind::Identity] {
                f.apply_expression("O30 & cell(C3)", kind, FilterComposition::Replace);
                let off = f.layer.resolve_applied_membership().unwrap().expect("active");
                assert_eq!((off.work.positions.len(), off.work.pieces.len()), (24, 24), "{kind:?}");
                cross(&mut f, "jumble.on");
                let refused = FilterUnavailable::Refused(code::RETAINED_TOOL_NEEDS_JUMBLE_OFF);
                assert_eq!(f.layer.resolve_applied_membership(), Err(refused), "{kind:?}");
                cross(&mut f, "jumble.off");
                assert_eq!(f.layer.resolve_applied_membership(), Ok(Some(off)), "{kind:?}");
            }
        }

        // ---- Rule 7 ----

        fn ids(ids: &std::collections::BTreeSet<u32>) -> Vec<u64> {
            ids.iter().map(|&id| u64::from(id)).collect()
        }

        /// The home slots of positions, from the model's own table.
        fn homes(positions: &std::collections::BTreeSet<u32>) -> std::collections::BTreeSet<u32> {
            let slot_piece = &exact().model.slot_piece;
            (0..slot_piece.len() as u32)
                .filter(|&slot| positions.contains(&(slot_piece[slot as usize] as u32)))
                .collect()
        }

        /// The IDs at `positions` on the present state, ascending: what an identity filter captures.
        fn occupants(f: &P5Fixture, positions: &std::collections::BTreeSet<u32>) -> Vec<u64> {
            let slot_piece = &exact().model.slot_piece;
            let labels = f.layer.snapshot().labels();
            let mut held = vec![0; PIECES];
            slot_piece.iter().zip(labels).for_each(|(&at, &label)| held[at as usize] = slot_piece[label as usize]);
            let mut ids: Vec<u64> = positions.iter().map(|&position| u64::from(held[position as usize])).collect();
            ids.sort_unstable();
            ids
        }

        /// Holds the four sets of a membership to each other on the present state: the slots are those of the
        /// positions, the pieces are the ones in them, and the stickers are those of the pieces.
        fn check_sets(f: &P5Fixture, sets: &MemberSets) {
            assert_eq!(sets.slots, homes(&sets.positions));
            assert_eq!(ids(&sets.pieces), occupants(f, &sets.positions));
            assert_eq!(sets.stickers, homes(&sets.pieces));
        }

        /// One evaluation gives the counts, what is frozen and what is displayed, for every kind of filter. What is
        /// frozen is the two rule scopes; the buffers that the display adds are never among them, and nothing afterwards
        /// changes them.
        #[test]
        fn rule_7_both_scopes_are_frozen_and_the_buffers_are_not() {
            let staged_sets = [
                vec![FilterRule::reference("O30 & cell(C3)")],
                vec![FilterRule::reference("O30 & cell(C3)"), FilterRule::work("O30")],
                vec![FilterRule::work("O30 & cell(C3)"), FilterRule::reference("O05 & cell(C3)")],
            ];
            for rules in &staged_sets {
                // The live query's scopes on this state are the oracle for both frozen kinds.
                let mut f = p5_fixture();
                f.commit_word(&[1, 5]);
                let apply = |f: &mut P5Fixture, kind: FilterKind| {
                    let generation = f.next_gen;
                    f.next_gen += 1;
                    let staged = f
                        .layer
                        .prepare_filter_rules(rules, None, kind, FilterComposition::Replace, generation)
                        .unwrap();
                    let job = counted(f, &staged);
                    let kept = f.layer.filter_preview(job).unwrap();
                    let (counts, named) = (kept.counts(), kept.reference());
                    assert!(done(&f.apply_preview(named)), "{kind:?} {rules:?}");
                    counts
                };
                apply(&mut f, FilterKind::Query);
                let live = f.layer.resolve_applied_membership().unwrap().unwrap();
                check_sets(&f, &live.work);
                check_sets(&f, &live.reference);

                f.work_on(30);
                for kind in [FilterKind::Position, FilterKind::Identity] {
                    // The buffers of O30 are shown while the filter is counted and applied.
                    f.layer.set_filter_display_policy(FilterDisplayPolicy { show_reference_buffers: true });
                    let counts = apply(&mut f, kind);
                    let shown = f.layer.resolve_applied_membership().unwrap().unwrap();
                    for (count, sets) in [(counts.work, &shown.work), (counts.reference_only, &shown.reference)] {
                        assert_eq!((count.pieces, count.slots), (sets.positions.len(), sets.slots.len()), "{kind:?}");
                        assert_eq!((count.pieces, count.slots), (sets.pieces.len(), sets.stickers.len()), "{kind:?}");
                        check_sets(&f, sets);
                    }
                    assert_eq!(counts.visible.pieces, counts.work.pieces + counts.reference_only.pieces, "{kind:?}");
                    assert_eq!(counts.visible.slots, counts.work.slots + counts.reference_only.slots, "{kind:?}");
                    assert!(shown.work.positions.is_disjoint(&shown.reference.positions), "{kind:?} {rules:?}");
                    assert!(shown.reference.positions.is_superset(&live.reference.positions), "{kind:?} {rules:?}");

                    let frozen = f.layer.applied_filter().unwrap().unwrap();
                    let (work, reference) = match kind {
                        FilterKind::Position => (ids(&live.work.positions), ids(&live.reference.positions)),
                        _ => (ids(&live.work.pieces), ids(&live.reference.pieces)),
                    };
                    assert_eq!(frozen.members.as_ref(), Some(&work), "{kind:?} {rules:?}");
                    assert_eq!(frozen.references.as_ref(), Some(&reference), "{kind:?} {rules:?}");
                    let payload = f.layer.record(FILTER_APPLY_RECORD).unwrap().payload.clone();

                    // Without the buffers the display is exactly the two frozen scopes.
                    f.layer.set_filter_display_policy(FilterDisplayPolicy { show_reference_buffers: false });
                    assert_eq!(f.layer.resolve_applied_membership().unwrap().unwrap(), live, "{kind:?} {rules:?}");

                    // A twist moves the pieces; an identity filter goes with them, a position filter stays where it is,
                    // and neither is captured anew.
                    f.commit_word(&[3]);
                    let moved = f.layer.resolve_applied_membership().unwrap().unwrap();
                    for (sets, captured) in [(&moved.work, work), (&moved.reference, reference)] {
                        check_sets(&f, sets);
                        let stays = if kind == FilterKind::Position { &sets.positions } else { &sets.pieces };
                        assert_eq!(ids(stays), captured, "{kind:?} {rules:?}");
                    }
                    let same = |layer: &CommandLayer, what: &str| {
                        let now = &layer.record(FILTER_APPLY_RECORD).unwrap().payload;
                        assert_eq!(now, &payload, "{what}: {kind:?} {rules:?}");
                        assert_eq!(layer.resolve_applied_membership().unwrap().as_ref(), Some(&moved), "{what}");
                    };
                    same(&f.layer, "after a twist");
                    let name = format!("Kept {}", kind.as_str());
                    assert!(done(&f.save_applied_filter(f.layer.applied_filter_ref().unwrap(), &name, false)));
                    let saved = f.layer.saved_filter_ref(&name).unwrap();
                    let load = start(&mut f, FILTER_LOAD_ROW, json::object([("filter", saved.to_json())])).unwrap();
                    let out = out_record(FILTER_LOAD_ROW, Value::Null);
                    assert!(done(&f.layer.finish_program_job_with(load, Ok(out)).unwrap()));
                    let draft = FilterRef { job: load, digest: f.layer.draft_filter().unwrap().digest() };
                    let job = counted(&mut f, &draft);
                    let named = f.layer.filter_preview(job).unwrap().reference();
                    assert!(done(&f.apply_preview(named)));
                    same(&f.layer, "after a save and a load");
                    undo(&mut f);
                    same(&f.layer, "after an undo");
                    redo(&mut f);
                    same(&f.layer, "after a redo");
                    same(&reopen_p5(&f.layer), "after a reopen");
                    // Back to the state of the capture, for the next kind.
                    for _ in 0..3 {
                        undo(&mut f);
                    }
                    untwist(&mut f);
                }
            }
        }

        /// `O30 & cell(C3)` is 24 pieces with 48 stickers, wherever it is counted or resolved.
        #[test]
        fn rule_7_a_known_filter_has_its_known_pieces_and_slots() {
            let mut f = p5_fixture();
            let staged = candidate(&mut f, "O30 & cell(C3)", FilterKind::Query);
            let job = counted(&mut f, &staged);
            let counts = f.layer.filter_preview(job).unwrap().counts();
            let known = CountPair { pieces: 24, slots: 48 };
            assert_eq!([counts.matched, counts.work, counts.visible], [known; 3]);
            let named = f.layer.filter_preview(job).unwrap().reference();
            assert!(done(&f.apply_preview(named)));
            let resolved = f.layer.resolve_applied_membership().unwrap().unwrap();
            assert_eq!((resolved.work.positions.len(), resolved.work.slots.len()), (24, 48));
        }

        /// A number and what it counts are one selection: after a move, for every set, the members are as many as the
        /// number says, each piece is the one that is in its place, and the composed sets are what they are called. What
        /// cannot be compared has no number and no members.
        #[test]
        fn a_number_and_its_members_never_differ() {
            use c600_command::CountedSet;
            let members = |f: &P5Fixture, job: u64| {
                let kept = f.layer.filter_preview(job).unwrap();
                assert_eq!(kept.selection().state().digest(), f.layer.snapshot().digest());
                CountedSet::ALL.map(|set| {
                    let (mut sets, mut pair) = (MemberSets::default(), CountPair::default());
                    for member in kept.selection().members(set)? {
                        assert!(kept.selection().has(set, member.position), "{set:?}");
                        assert_eq!(kept.selection().occupants()[member.position] as usize, member.piece);
                        sets.positions.insert(member.position as u32);
                        sets.pieces.insert(member.piece as u32);
                        sets.slots.extend(member.slots);
                        sets.stickers.extend(member.stickers());
                        pair.pieces += 1;
                        pair.slots += member.slots.len();
                    }
                    check_sets(f, &sets);
                    let json = kept.counts().to_json();
                    assert_eq!(json.get(set.name()), Some(&pair.to_json()), "{set:?}");
                    Some(sets)
                })
            };
            let mut f = p5_fixture();
            f.commit_word(&[1, 5]);
            f.apply_expression("O30 & cap_of(C3)", FilterKind::Query, FilterComposition::Replace);
            let count = |f: &mut P5Fixture, text: &str, composition| {
                let generation = f.next_gen;
                f.next_gen += 1;
                let staged = f.layer.prepare_filter(text, None, FilterKind::Query, composition, generation).unwrap();
                counted(f, &staged)
            };
            let job = count(&mut f, "cell(C3)", FilterComposition::Subtract);
            let [matched, work, visible, added, removed, reference] = members(&f, job).map(Option::unwrap);
            assert!(
                !matched.positions.is_disjoint(&removed.positions) && work.positions.is_disjoint(&removed.positions)
            );
            assert!(work.positions.is_disjoint(&matched.positions) && added == MemberSets::default());
            assert_eq!((visible, reference), (work.clone(), MemberSets::default()));
            assert_ne!(ids(&work.pieces), ids(&work.positions), "the move put other pieces there");

            // With an applied filter that cannot be evaluated nothing is added or removed, not even nothing.
            assert!(done(&f.save_set("identity", "Dep", &[1000], false)));
            f.apply_expression("set(\"Dep\")", FilterKind::Query, FilterComposition::Replace);
            assert!(done(&f.save_set("identity", "Dep", &[1001], true)));
            let job = count(&mut f, "cell(C3)", FilterComposition::Replace);
            let sets = members(&f, job);
            assert!(sets[3].is_none() && sets[4].is_none(), "added and removed are unknown");
            assert_eq!(f.layer.filter_preview(job).unwrap().selection().count(CountedSet::Added), None);
        }

        /// A worker evaluates the applied filter from what was captured, without the layer. What it gives is of that state,
        /// and the layer says as soon as that is not the present one. The definition is read once, not at every move.
        #[test]
        fn a_worker_gives_the_applied_filter_of_the_captured_state_alone() {
            use c600_command::CountedSet;
            let given = |f: &P5Fixture, request: &c600_command::AppliedFilterRequest| {
                let request = request.clone();
                let selection = thread::spawn(move || evaluator().applied(&request)).join().unwrap().unwrap();
                [CountedSet::Work, CountedSet::ReferenceOnly].map(|set| {
                    let members: Vec<_> = selection.members(set).unwrap().collect();
                    let of = |pick: &dyn Fn(&c600_command::Member) -> usize| {
                        members.iter().map(|m| pick(m) as u32).collect()
                    };
                    let sets: [std::collections::BTreeSet<u32>; 2] = [of(&|m| m.position), of(&|m| m.piece)];
                    assert_eq!(sets[0].len(), sets[1].len(), "{:?}", f.layer.revision());
                    sets
                })
            };
            let wanted = |f: &P5Fixture| {
                let shown = f.layer.resolve_applied_membership().unwrap().unwrap();
                [shown.work, shown.reference].map(|sets| [sets.positions, sets.pieces])
            };
            let mut f = p5_fixture();
            assert!(f.layer.applied_filter_request(None).unwrap().is_none(), "no filter is applied");
            for (text, kind) in [("O30 & unsolved", FilterKind::Query), ("O30 & cell(C3)", FilterKind::Identity)] {
                f.apply_expression(text, kind, FilterComposition::Replace);
                let before = f.layer.applied_filter_request(None).unwrap().unwrap();
                assert!(f.layer.applied_filter_stands(&before));
                let old = given(&f, &before);
                assert_eq!(old, wanted(&f), "{kind:?}");

                f.commit_word(&[1, 5]);
                assert!(!f.layer.applied_filter_stands(&before), "it is of an earlier state");
                let now = f.layer.applied_filter_request(Some(&before)).unwrap().unwrap();
                assert!(f.layer.applied_filter_stands(&now));
                assert_eq!(given(&f, &now), wanted(&f), "{kind:?}");
                assert_eq!(given(&f, &before), old, "a captured request never changes");
                assert_ne!(old, wanted(&f), "{kind:?}");

                // An undo of the apply gives the earlier filter back, or none; what was captured says nothing of it.
                undo(&mut f);
                untwist(&mut f);
                assert!(!f.layer.applied_filter_stands(&now) && !f.layer.applied_filter_stands(&before));
                assert!(f.layer.applied_filter_request(Some(&now)).unwrap().is_none(), "no filter is applied again");
            }

            // The working orbit is read only by a filter that names it.
            f.work_on(30);
            f.apply_expression("active", FilterKind::Query, FilterComposition::Replace);
            let of_30 = f.layer.applied_filter_request(None).unwrap().unwrap();
            f.work_on(5);
            assert!(!f.layer.applied_filter_stands(&of_30));
            let of_5 = f.layer.applied_filter_request(Some(&of_30)).unwrap().unwrap();
            assert_eq!(given(&f, &of_5), wanted(&f));
            let args = json::object([("session", text("s-p5")), ("confirm", Value::Bool(true))]);
            let new = f.shell.invoke(&mut f.layer, "session.reset", args).unwrap();
            assert_eq!(f.layer.working_orbit(), None, "another solve begins without one: {new:?}");
            assert!(f.layer.applied_filter_request(Some(&of_5)).is_err(), "`active` needs a working orbit");
        }

        /// What an editor lists: the candidate and the draft while they stand, the counts that are asked for, and every
        /// saved filter, the one that cannot be used with its reason.
        #[test]
        fn the_editor_s_lists_name_what_stands() {
            let mut f = p5_fixture();
            let staged = candidate(&mut f, "O30&cell(C3)", FilterKind::Position);
            let (named, rules, composition, target) = f.layer.filter_candidate().unwrap();
            assert_eq!((&named, composition, target), (&staged, FilterComposition::Replace, FilterKind::Position));
            assert_eq!(rules, [FilterRule::work("O30 & cell(C3)")]);
            let edit = start(&mut f, FILTER_EDIT_ROW, json::object([("predicate", staged.to_json())])).unwrap();
            assert!(f.layer.draft_filter_ref().is_none());
            assert!(done(
                &f.layer.finish_program_job_with(edit, Ok(out_record(FILTER_EDIT_ROW, Value::Null))).unwrap()
            ));
            let draft = f.layer.draft_filter_ref().expect("the draft stands");
            assert_eq!(draft, FilterRef { job: edit, digest: f.layer.draft_filter().unwrap().digest() });

            let args = json::object([("predicate", draft.to_json()), ("revision", f.layer.revision().to_json())]);
            let job = start(&mut f, FILTER_PREVIEW_ROW, args).unwrap();
            assert_eq!(f.layer.filter_counts_asked().collect::<Vec<_>>(), [(job, &draft.to_json())]);
            f.layer.run_filter_preview(job).unwrap();
            assert_eq!(f.layer.filter_counts_asked().count(), 0);
            assert_eq!(f.layer.filter_previews().map(|kept| kept.job).collect::<Vec<_>>(), [job]);
            candidate(&mut f, "O05", FilterKind::Query);
            assert!(f.layer.draft_filter_ref().is_none(), "a newer candidate supersedes the draft");

            assert!(done(&f.save_set("identity", "Dep", &[1000], false)));
            f.apply_expression("set(\"Dep\")", FilterKind::Query, FilterComposition::Replace);
            assert!(done(&f.save_applied_filter(f.layer.applied_filter_ref().unwrap(), "By a set", false)));
            f.apply_expression("O30", FilterKind::Query, FilterComposition::Replace);
            assert!(done(&f.save_applied_filter(f.layer.applied_filter_ref().unwrap(), "Orbit % 30", false)));
            assert!(done(&f.save_set("identity", "Dep", &[1001], true)));
            let saved = f.layer.saved_filters();
            let names: Vec<&str> = saved.iter().map(|(name, _)| name.as_str()).collect();
            assert_eq!(names, ["By a set", "Orbit % 30"]);
            assert!(saved[0].1.is_err() && f.layer.saved_filter_ref("By a set").is_none());
            assert_eq!(saved[1].1.as_ref().ok(), f.layer.saved_filter_ref("Orbit % 30").as_ref());
        }

        /// The pinned entry of `filter.preview` and the typed route compare the same layer with the same applied filter
        /// and give the same counts, whatever is applied and shown.
        #[test]
        fn rule_7_the_pinned_route_counts_as_the_typed_route() {
            let changed = |f: &mut P5Fixture| {
                assert!(done(&f.save_set("identity", "Dep", &[1000], false)));
                f.apply_expression("set(\"Dep\")", FilterKind::Query, FilterComposition::Replace);
                assert!(done(&f.save_set("identity", "Dep", &[1001], true)));
                assert!(matches!(unavailable(&f.layer), FilterUnavailable::DependencyChanged(_)));
            };
            let applied = |expr: &'static str| {
                move |f: &mut P5Fixture| {
                    f.apply_expression(expr, FilterKind::Query, FilterComposition::Replace);
                }
            };
            let cases: [(&str, &dyn Fn(&mut P5Fixture)); 5] = [
                ("none", &|_| {}),
                ("a query", &applied("O30")),
                ("a layer", &applied("layer(C3, L2)")),
                ("the same layer", &applied("layer(C3, L1)")),
                ("unavailable", &changed),
            ];
            for (what, arrange) in cases {
                for buffers in [false, true] {
                    let mut f = p5_fixture();
                    arrange(&mut f);
                    f.work_on(30);
                    f.layer.set_filter_display_policy(FilterDisplayPolicy { show_reference_buffers: buffers });
                    let args = json::object([("cell", Value::Int(2)), ("layer", Value::Int(1))]);
                    let layer_job = start(&mut f, STRUCTURE_LAYER_ROW, args).unwrap();
                    let pair = json::object([("cell", int_val(2)), ("layer", int_val(1))]);
                    let out = out_record(STRUCTURE_LAYER_ROW, pair);
                    assert!(done(&f.layer.finish_program_job_with(layer_job, Ok(out.clone())).unwrap()));
                    let pinned = FilterRef { job: layer_job, digest: out.digest() };
                    let args = preview_args(&f, &pinned);
                    let job = start(&mut f, FILTER_PREVIEW_ROW, args).unwrap();
                    let view_of = |pieces: usize| {
                        let counted = f.layer.layer_counts(2, 1).unwrap();
                        let view = json::object([
                            ("cell", int_val(2)),
                            ("layer", int_val(1)),
                            ("pieces", int_val(pieces as u64)),
                            ("slots", int_val(counted.slots as u64)),
                        ]);
                        JobOutput { value: Value::Null, views: vec![view], records: Default::default() }
                    };
                    let out = view_of(f.layer.layer_counts(2, 1).unwrap().pieces);
                    let receipt = f.layer.finish_program_job_with(job, Ok(out)).unwrap();
                    assert!(matches!(receipt.status, Status::Completed(_)), "{what}: {receipt:?}");
                    let entry = f.layer.filter_preview(job).unwrap().counts();
                    let typed = candidate(&mut f, "layer(C3, L1)", FilterKind::Query);
                    let typed_job = counted(&mut f, &typed);
                    assert_eq!(entry, f.layer.filter_preview(typed_job).unwrap().counts(), "{what}, buffers {buffers}");
                    assert_eq!(entry.added.is_none(), what == "unavailable", "{what}: {entry:?}");
                    assert_eq!(entry.reference_only.pieces > 0, buffers, "{what}: {entry:?}");
                }
            }
        }
    }

    // ---- The orders in which the filter's operations can meet ----

    /// What the filter rows check and what they do about it are separate operations, and any other operation can come
    /// between them. The walks here do them in many orders. After every step they compare the layer with a small
    /// account of it: each job and each kept preview has the facts it was made from, and it may publish exactly while
    /// every one of them is as it was. The account knows nothing of how the layer finds that out, so a check that
    /// forgets a fact fails here without a test of its own.
    mod orders {
        use std::collections::BTreeMap;

        use c600_command::{
            ActionHint, Error, FilterPreviewRequest, LiveJob, PreviewState, RequestOrigin, Revision, WorkspaceRecord,
        };

        use super::*;

        /// Something a filter job is made from.
        #[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
        enum Fact {
            /// A workspace record: what matters is its last write, not its value.
            Record(String),
            State,
            Protection,
            Orbit,
            Selected,
            /// The operation preview that is open, or the queued one that replaces it.
            Open,
            Policy,
            /// The filter editor's newest preparation.
            Editor,
            Opening,
        }

        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        enum From {
            Candidate,
            Draft,
            Layer,
        }

        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        enum Op {
            Prepare(usize),
            PrepareFrozen(usize),
            Count(From),
            Edit(From),
            Preset,
            Load,
            Approve,
            Save,
            Apply,
            /// A worker takes the oldest or the newest queued job.
            Take {
                newest: bool,
            },
            /// The oldest or the newest job ends as its worker should end it, also while it is only queued.
            Finish {
                newest: bool,
            },
            /// The newest job's work fails.
            Fail,
            /// Reports that answer nothing here, another layer's and one for a job that has ended, and an apply of a
            /// count that is not kept any more.
            Foreign,
            /// The newest typed count is reported by its job alone, which names no request.
            Nameless,
            Stop,
            SaveDep {
                same: bool,
            },
            CollideEdges,
            WriteLayer,
            Note,
            Undo,
            Redo,
            Twist,
            Protect,
            Orbit(usize),
            Select(usize),
            ShowBuffers,
            OpenPreview,
            BuildPreview,
            CancelPreview,
            Restart,
            Reopen,
        }

        /// Texts whose facts differ: none, a named set, a saved filter, and each value that is not in a record.
        const TEXTS: [&str; 7] = [
            "O30 & cell(C3)",
            "set(\"Dep\")",
            "set(\"Edges\") | O05",
            "active & cell(C3)",
            "selected | O05",
            "protected & cell(C3)",
            "preview | O05",
        ];

        #[derive(Clone, Debug)]
        enum Work {
            Count(FilterPreviewRequest),
            /// `stamp` is the editor's preparation that a staged draft belongs to; a save has none.
            Write {
                row: &'static str,
                stamp: Option<u64>,
            },
            Apply {
                reference: Value,
                definition: Value,
            },
        }

        /// An admitted job with the facts it was made from.
        #[derive(Clone, Debug)]
        struct Open {
            work: Work,
            taken: bool,
            made_from: BTreeMap<Fact, String>,
        }

        /// A completed count that is kept, and the facts it was made from.
        struct Counted {
            job: u64,
            reference: Value,
            request: FilterPreviewRequest,
            made_from: BTreeMap<Fact, String>,
        }

        /// Everything that a refused, failed or foreign step leaves as it was.
        #[derive(Clone, Debug, PartialEq)]
        struct Standing {
            log: usize,
            records: BTreeMap<String, WorkspaceRecord>,
            revision: Revision,
            hints: [Option<ActionHint>; 4],
            mechanics: (String, Vec<usize>),
            applied: AppliedFilterState,
            reference: Option<FilterRef>,
        }

        /// The undo and redo targets of the moves and of the desk.
        fn hints(layer: &CommandLayer) -> [Option<ActionHint>; 4] {
            let [undo, redo] = [Direction::Undo, Direction::Redo];
            [layer.undo_hint(undo), layer.undo_hint(redo), layer.desk_hint(undo), layer.desk_hint(redo)]
        }

        struct Walk {
            f: P5Fixture,
            open: BTreeMap<u64, Open>,
            /// The kept counts, the newest last.
            counted: Vec<Counted>,
            /// The last count that a newer one took the place of, or that was dropped as stale.
            dropped: Option<(u64, Value)>,
            candidate: Option<(FilterRef, String)>,
            layer_ref: Option<FilterRef>,
            /// The approval that the next save uses up: the applied reference and the write it may replace.
            approved: Option<(FilterRef, u64)>,
            /// A count that has ended here, and one of another layer.
            ended: Option<FilterPreviewRequest>,
            foreign: FilterPreviewRequest,
            selected: u64,
            /// The preparation that is in force in the editor, and how many have been asked for.
            editor: u64,
            asked: u64,
            opening: u64,
            /// The protection revision at which each operation preview was built.
            built_under: BTreeMap<u64, u64>,
            trace: Vec<String>,
            /// Whether each step that writes is also read back from the journal.
            reopens: bool,
            /// How often each kind of step did what it is for, so the walks cannot pass by doing nothing.
            done: BTreeMap<String, usize>,
        }

        fn names_in(text: &str) -> impl Iterator<Item = &str> {
            text.split("set(\"").skip(1).filter_map(|rest| rest.split('"').next())
        }

        impl Walk {
            fn new() -> Walk {
                let mut other = p5_fixture();
                let staged =
                    other.layer.prepare_filter("O00", None, FilterKind::Query, FilterComposition::Replace, 1).unwrap();
                let args =
                    json::object([("predicate", staged.to_json()), ("revision", other.layer.revision().to_json())]);
                let r = other.shell.invoke(&mut other.layer, FILTER_PREVIEW_ROW, args).unwrap();
                let Status::Running(job) = r.status else { panic!("{r:?}") };
                let mut walk = Walk {
                    f: p5_fixture(),
                    open: BTreeMap::new(),
                    counted: Vec::new(),
                    dropped: None,
                    candidate: None,
                    layer_ref: None,
                    approved: None,
                    ended: None,
                    foreign: other.layer.filter_preview_request(job).unwrap().clone(),
                    selected: 0,
                    editor: 0,
                    asked: 0,
                    opening: 0,
                    built_under: BTreeMap::new(),
                    trace: Vec::new(),
                    reopens: true,
                    done: BTreeMap::new(),
                };
                walk.f.layer.set_program_capacity(64);
                for op in [Op::Orbit(30), Op::Select(1000), Op::SaveDep { same: false }, Op::WriteLayer] {
                    walk.step(op);
                }
                walk
            }

            fn note(&mut self, what: impl Into<String>) {
                *self.done.entry(what.into()).or_default() += 1;
            }

            fn trace(&self) -> String {
                let from = self.trace.len().saturating_sub(40);
                format!("after {}", self.trace[from..].join(", "))
            }

            fn standing(&self) -> Standing {
                let layer = &self.f.layer;
                Standing {
                    log: layer.store().log.len(),
                    records: layer.records().clone(),
                    revision: layer.revision().clone(),
                    hints: hints(layer),
                    mechanics: self.f.mechanics(),
                    applied: layer.applied_filter_state(),
                    reference: layer.applied_filter_ref(),
                }
            }

            fn live(&self) -> Vec<LiveJob> {
                self.f.layer.live_jobs().into_iter().filter(|job| job.row != "operation.preview").collect()
            }

            fn version(&self, record: &str) -> u64 {
                self.f.layer.records().get(record).map_or(0, |entry| entry.version)
            }

            fn value(&self, fact: &Fact) -> String {
                let layer = &self.f.layer;
                match fact {
                    Fact::Record(name) => self.version(name).to_string(),
                    Fact::State => format!("{} {}", layer.revision().state, layer.snapshot().digest()),
                    Fact::Protection => layer.revision().protection.to_string(),
                    Fact::Orbit => self.version("solving/orbit").to_string(),
                    Fact::Selected => self.selected.to_string(),
                    Fact::Policy => layer.filter_display_policy().show_reference_buffers.to_string(),
                    Fact::Editor => self.editor.to_string(),
                    Fact::Opening => self.opening.to_string(),
                    Fact::Open => {
                        let building = layer.live_jobs().into_iter().find(|job| job.row == "operation.preview");
                        let shown = layer.preview().filter(|p| {
                            matches!(p.state, PreviewState::Ready | PreviewState::Presented)
                                && self.built_under.get(&p.id) == Some(&layer.revision().protection)
                        });
                        match (building, shown) {
                            (Some(job), _) => format!("building {}", job.id),
                            (None, Some(shown)) => format!("open {}", shown.id),
                            (None, None) => "none".to_owned(),
                        }
                    }
                }
            }

            fn held(&self, facts: impl IntoIterator<Item = Fact>) -> BTreeMap<Fact, String> {
                facts.into_iter().chain([Fact::Opening]).map(|fact| (fact.clone(), self.value(&fact))).collect()
            }

            fn stands(&self, made_from: &BTreeMap<Fact, String>) -> bool {
                made_from.iter().all(|(fact, value)| self.value(fact) == *value)
            }

            /// The facts that a query of these texts reads, through every saved filter it reaches.
            fn read_by(&self, texts: &[String]) -> Vec<Fact> {
                let mut facts = Vec::new();
                let mut texts = texts.to_vec();
                let mut names: Vec<String> = Vec::new();
                while let Some(text) = texts.pop() {
                    for (word, fact) in [
                        ("active", Fact::Orbit),
                        ("selected", Fact::Selected),
                        ("protected", Fact::Protection),
                        ("preview", Fact::Open),
                    ] {
                        if text.contains(word) {
                            facts.push(fact);
                        }
                    }
                    for name in names_in(&text) {
                        if names.iter().any(|known| known == name) {
                            continue;
                        }
                        names.push(name.to_owned());
                        facts.push(Fact::Record(saved_set_record(name)));
                        facts.push(Fact::Record(saved_filter_record(name)));
                        // A name that means two things is read no further.
                        let ambiguous = self.f.layer.record(&saved_set_record(name)).is_some();
                        let saved = self.f.layer.record(&saved_filter_record(name)).filter(|_| !ambiguous);
                        let saved = saved.and_then(|value| value.payload.get("definition"));
                        texts.extend(saved.map(Self::texts_of).unwrap_or_default());
                    }
                }
                facts
            }

            /// The rule texts that a stored definition evaluates; none for a frozen one.
            fn texts_of(definition: &Value) -> Vec<String> {
                if definition.get("kind").and_then(Value::as_str) != Some("query") {
                    return Vec::new();
                }
                let rules = definition.get("rules").and_then(Value::as_array).into_iter().flatten();
                rules.filter_map(|rule| rule.get("text").and_then(Value::as_str)).map(str::to_owned).collect()
            }

            fn applied_texts(&self) -> Vec<String> {
                let applied = self.f.layer.record(FILTER_APPLY_RECORD);
                applied.map(|value| Self::texts_of(&value.payload)).unwrap_or_default()
            }

            fn draft_definition(&self) -> Option<&Value> {
                self.f.layer.record(FILTER_DRAFT_RECORD).and_then(|value| value.payload.get("definition"))
            }

            fn apply_record() -> Fact {
                Fact::Record(FILTER_APPLY_RECORD.to_owned())
            }

            fn draft_record() -> Fact {
                Fact::Record(FILTER_DRAFT_RECORD.to_owned())
            }

            /// What a `FilterRef` source is made from, and the reference; `None` when the walk has no such source.
            fn source(&self, from: From) -> Option<(FilterRef, Vec<Fact>)> {
                match from {
                    From::Candidate => {
                        let (reference, text) = self.candidate.clone()?;
                        let mut facts = self.read_by(&[text]);
                        facts.push(Fact::Editor);
                        Some((reference, facts))
                    }
                    From::Draft => {
                        let definition = self.draft_definition()?;
                        let log = &self.f.layer.store().log;
                        let writes = |t: &&c600_command::Transaction| {
                            t.kind == c600_command::TransactionKind::Workspace
                                && t.records.iter().any(|w| w.name == FILTER_DRAFT_RECORD)
                                && Some(&t.records[0]).and_then(|w| w.value.as_ref())
                                    == self.f.layer.record(FILTER_DRAFT_RECORD)
                        };
                        let wrote = log.iter().rev().find(writes)?;
                        let reference = FilterRef { job: wrote.job?, digest: wrote.result.clone()? };
                        let mut facts = self.read_by(&Self::texts_of(definition));
                        facts.extend([Fact::Editor, Self::draft_record()]);
                        Some((reference, facts))
                    }
                    From::Layer => {
                        let facts = vec![Fact::Record(STRUCTURE_LAYER_ROW.to_owned())];
                        Some((self.layer_ref.clone()?, facts))
                    }
                }
            }

            /// Invokes `row` and enters its job with what it was made from. A refusal changes nothing.
            fn admit(
                &mut self,
                row: &'static str,
                args: Value,
                facts: Vec<Fact>,
                work: impl FnOnce(&Walk, u64) -> Work,
            ) -> Option<&'static str> {
                let before = self.standing();
                let r = self.f.shell.invoke(&mut self.f.layer, row, args).unwrap();
                assert_eq!(self.standing(), before, "admitting {row} writes nothing, {}", self.trace());
                let Status::Running(job) = r.status else {
                    self.note(format!("{row} refused"));
                    return Some(r.status.code().unwrap_or_else(|| panic!("{r:?}")));
                };
                let made_from = self.held(facts);
                let work = work(self, job);
                self.open.insert(job, Open { work, taken: false, made_from });
                self.note(format!("{row} admitted"));
                None
            }

            fn pick(&self, newest: bool) -> Option<u64> {
                if newest { self.open.keys().next_back() } else { self.open.keys().next() }.copied()
            }

            fn entry(&self, work: &Work) -> JobOutput {
                match work {
                    Work::Apply { reference, .. } => out_record(FILTER_APPLY_RECORD, reference.clone()),
                    Work::Write { row, .. } => out_record(row, Value::Null),
                    Work::Count(request) => {
                        let layer = request.staged().definition.as_layer_predicate();
                        let (cell, depth) = layer.expect("only a layer's count has an entry");
                        let counted = self.f.layer.layer_counts(cell as i64, depth as i64).unwrap();
                        let view = json::object([
                            ("cell", int_val(cell as u64)),
                            ("layer", int_val(depth as u64)),
                            ("pieces", int_val(counted.pieces as u64)),
                            ("slots", int_val(counted.slots as u64)),
                        ]);
                        JobOutput { value: Value::Null, views: vec![view], records: Default::default() }
                    }
                }
            }

            fn report(&mut self, job: u64, work: &Work, failed: Option<Error>) -> Option<Receipt> {
                let result = match failed {
                    Some(error) => Err(error),
                    None => Ok(()),
                };
                match work {
                    Work::Count(request) if matches!(request.id().origin(), RequestOrigin::Editor(_)) => {
                        let result = result.and_then(|()| self.f.evaluator.evaluate(request));
                        self.f.layer.finish_filter_preview(request.handle().report(result))
                    }
                    _ => {
                        let result = result.map(|()| self.entry(work));
                        self.f.layer.finish_program_job_with(job, result)
                    }
                }
            }

            /// Ends job `job` as its worker does, and holds the layer to the account.
            fn finish(&mut self, job: u64, failed: bool) {
                let open = self.open[&job].clone();
                let before = self.standing();
                let (live, pending) = (self.live(), self.f.layer.pending_filter_jobs());
                let newest = self.asked_last(job, &open.work);
                let expected = self.stands(&open.made_from) && newest;
                let error = failed.then(|| Error::new(code::ROW_NOT_BUILT, "the worker failed"));
                let receipt = self.report(job, &open.work, error);
                let trace = self.trace();
                if !open.taken {
                    assert!(receipt.is_none(), "job {job} was never taken: {receipt:?}, {trace}");
                    assert_eq!((self.standing(), self.live()), (before, live), "{trace}");
                    assert_eq!(self.f.layer.pending_filter_jobs(), pending, "{trace}");
                    return;
                }
                let receipt = receipt.unwrap_or_else(|| panic!("job {job} is running: {open:?}, {trace}"));
                self.open.remove(&job);
                if let Work::Count(request) = &open.work {
                    self.ended = Some(request.clone());
                }
                let rest: Vec<LiveJob> = live.into_iter().filter(|other| other.id != job).collect();
                let completed = matches!(receipt.status, Status::Completed(_));
                assert_eq!(completed, expected && !failed, "job {job} {open:?}: {receipt:?}, {trace}");
                if !completed {
                    let code = receipt.status.code().unwrap_or_else(|| panic!("{receipt:?}, {trace}"));
                    let allowed: &[&str] = match (&open.work, failed) {
                        (_, true) => &[code::ROW_NOT_BUILT],
                        (Work::Write { .. }, _) if newest => &[code::REVISION_CHANGED, code::NAMED_OBJECT_INVALID],
                        // The newer one may have been staged and undone since: then the draft's versions tell.
                        (Work::Write { .. }, _) => &[code::STALE_FILTER_PREVIEW, code::REVISION_CHANGED],
                        _ => &[code::STALE_FILTER_PREVIEW],
                    };
                    assert!(allowed.contains(&code), "job {job}: {receipt:?}, {trace}");
                    assert_eq!((self.standing(), self.live()), (before, rest), "{trace}");
                    let kept = self.f.layer.filter_preview(job);
                    assert!(kept.is_none(), "a count that did not complete is kept, {trace}");
                    self.note(format!("refused at its end {}", Self::row_of(&open.work)));
                    if !newest && !failed {
                        self.note(NOT_THE_NEWEST);
                    }
                    return;
                }
                self.note(format!("published {}", Self::row_of(&open.work)));
                let after = self.standing();
                assert_eq!(after.mechanics, before.mechanics, "{trace}");
                match &open.work {
                    Work::Count(request) => {
                        assert_eq!((&after, self.live()), (&before, rest), "a count writes nothing, {trace}");
                        let kept = self.f.layer.filter_preview(job).expect("a completed count is kept");
                        assert_eq!(kept.request_id(), request.id());
                        let reference = kept.reference();
                        self.keep(Counted {
                            job,
                            reference,
                            request: request.clone(),
                            made_from: open.made_from.clone(),
                        });
                    }
                    Work::Write { row, stamp } => {
                        assert_eq!(after.log, before.log + 1, "{trace}");
                        if stamp.is_some_and(|stamp| stamp != self.editor) {
                            self.editor = stamp.unwrap();
                            self.candidate = None;
                        }
                        let record = if *row == FILTER_SAVE_ROW {
                            saved_filter_record("Edges")
                        } else {
                            FILTER_DRAFT_RECORD.to_owned()
                        };
                        self.wrote_only(&before, &record);
                    }
                    Work::Apply { definition, .. } => {
                        assert_eq!(after.log, before.log + 1, "{trace}");
                        self.wrote_only(&before, FILTER_APPLY_RECORD);
                        let stored = &self.f.layer.record(FILTER_APPLY_RECORD).unwrap().payload;
                        assert_eq!(stored, definition, "what was counted is what is applied, {trace}");
                        assert_eq!(after.reference.map(|reference| reference.job), Some(job), "{trace}");
                    }
                }
            }

            fn row_of(work: &Work) -> &'static str {
                match work {
                    Work::Count(_) => FILTER_PREVIEW_ROW,
                    Work::Write { row, .. } => row,
                    Work::Apply { .. } => FILTER_APPLY_ROW,
                }
            }

            fn wrote_only(&self, before: &Standing, record: &str) {
                let changed = |(name, entry): (&String, &WorkspaceRecord)| {
                    (before.records.get(name) != Some(entry)).then(|| name.clone())
                };
                let changed: Vec<String> = self.f.layer.records().iter().filter_map(changed).collect();
                assert_eq!(changed, [record], "{}", self.trace());
            }

            /// The editor has a newer preparation: what older ones asked for is over.
            fn prepared_anew(&mut self) {
                self.asked += 1;
                self.editor = self.asked;
                self.candidate = None;
            }

            /// Whether `work` may stage its filter: nothing newer is in force, and nothing newer was asked for that may
            /// still be staged.
            fn asked_last(&self, job: u64, work: &Work) -> bool {
                let Work::Write { stamp: Some(stamp), .. } = work else { return true };
                let newer = |(other, open): (&u64, &Open)| {
                    *other != job && matches!(&open.work, Work::Write { stamp: Some(other), .. } if other > stamp)
                };
                self.editor <= *stamp && !self.open.iter().any(newer)
            }

            /// Keeps a completed count in the place of one of the same filter on the same basis, and drops stale ones.
            fn keep(&mut self, new: Counted) {
                for old in std::mem::take(&mut self.counted) {
                    let same =
                        old.request.staged() == new.request.staged() && old.request.basis() == new.request.basis();
                    if same {
                        self.note(TOOK_ITS_PLACE);
                    }
                    if same || !self.stands(&old.made_from) {
                        self.dropped = Some((old.job, old.reference));
                    } else {
                        self.counted.push(old);
                    }
                }
                self.counted.push(new);
            }

            fn restart(&mut self, reopen: bool) {
                if reopen {
                    self.f.layer = reopen_p5(&self.f.layer);
                    self.f.shell = Shell::new(Secret::fixed(SECRET), "shell");
                    self.f.layer.set_program_capacity(64);
                    self.f.layer.set_selected_piece(Some(1000)).unwrap();
                } else {
                    self.f.layer.restart(Secret::fixed([11; 32]));
                    self.f.shell = Shell::new(Secret::fixed([11; 32]), "shell");
                }
                self.f.frames = HeadlessFrames::new();
                self.opening += 1;
                self.selected += 1;
                self.f.next_gen = 1;
                self.dropped = self.counted.pop().map(|old| (old.job, old.reference)).or(self.dropped.take());
                self.counted.clear();
                (self.candidate, self.approved) = (None, None);
                self.prepared_anew();
            }

            /// Does one operation, if it means something now, and compares the layer with the account.
            fn step(&mut self, op: Op) {
                self.trace.push(format!("{op:?}"));
                let before = self.standing();
                let mut mechanical = false;
                match op {
                    Op::Prepare(at) | Op::PrepareFrozen(at) => {
                        let kind = if matches!(op, Op::Prepare(_)) { FilterKind::Query } else { FilterKind::Position };
                        let generation = self.f.next_gen;
                        self.f.next_gen += 1;
                        let text = TEXTS[at];
                        let prepared =
                            self.f.layer.prepare_filter(text, None, kind, FilterComposition::Replace, generation);
                        self.prepared_anew();
                        self.candidate = Some((prepared.unwrap(), text.to_owned()));
                        assert_eq!(self.standing(), before, "a preparation writes nothing, {}", self.trace());
                    }
                    Op::Count(from) => {
                        let Some((reference, mut facts)) = self.source(from) else { return };
                        facts.extend([Fact::State, Fact::Policy, Self::apply_record()]);
                        let mut compared = self.read_by(&self.applied_texts());
                        if matches!(before.applied, AppliedFilterState::Unavailable(_)) {
                            // Nothing is compared with it, so only the records say when it can be used again.
                            compared.retain(|fact| matches!(fact, Fact::Record(_)));
                        }
                        facts.extend(compared);
                        if self.f.layer.filter_display_policy().show_reference_buffers {
                            facts.push(Fact::Orbit);
                        }
                        let args = json::object([
                            ("predicate", reference.to_json()),
                            ("revision", self.f.layer.revision().to_json()),
                        ]);
                        let refused = self.admit(FILTER_PREVIEW_ROW, args, facts, |walk, job| {
                            Work::Count(walk.f.layer.filter_preview_request(job).unwrap().clone())
                        });
                        assert!(
                            matches!(refused, None | Some(code::NAMED_OBJECT_INVALID)),
                            "{refused:?} {}",
                            self.trace()
                        );
                    }
                    Op::Edit(from) => {
                        let Some((reference, mut facts)) = self.source(from) else { return };
                        // Staging reads the names a filter reaches and no value that a count will read.
                        facts.retain(|fact| matches!(fact, Fact::Record(_) | Fact::Editor));
                        facts.push(Self::draft_record());
                        let args = json::object([("predicate", reference.to_json())]);
                        // A layer predicate starts a preparation; the others go on from the one in force.
                        let stamp = if from == From::Layer { self.asked + 1 } else { self.editor };
                        let work = move |_: &Walk, _| Work::Write { row: FILTER_EDIT_ROW, stamp: Some(stamp) };
                        let refused = self.admit(FILTER_EDIT_ROW, args, facts, work);
                        self.asked = self.asked.max(stamp);
                        assert!(
                            matches!(refused, None | Some(code::NAMED_OBJECT_INVALID)),
                            "{refused:?} {}",
                            self.trace()
                        );
                    }
                    Op::Preset => {
                        let args = json::object([
                            ("object", CanonicalObjectRef::of(Object::Orbit(5)).to_json()),
                            ("preset", text("orbit")),
                        ]);
                        self.asked += 1;
                        let work = |walk: &Walk, _| Work::Write { row: FILTER_PRESET_ROW, stamp: Some(walk.asked) };
                        let refused = self.admit(FILTER_PRESET_ROW, args, vec![Self::draft_record()], work);
                        assert_eq!(refused, None, "{}", self.trace());
                    }
                    Op::Load => {
                        let Some(saved) = self.f.layer.saved_filter_destination("Edges").unwrap() else { return };
                        let record = saved_filter_record("Edges");
                        let definition = self.f.layer.record(&record).unwrap().payload.get("definition").cloned();
                        let mut facts = self.read_by(&Self::texts_of(&definition.unwrap()));
                        facts.retain(|fact| matches!(fact, Fact::Record(_)));
                        facts.extend([Fact::Record(record), Self::draft_record()]);
                        let args = json::object([("filter", saved.to_json())]);
                        self.asked += 1;
                        let work = |walk: &Walk, _| Work::Write { row: FILTER_LOAD_ROW, stamp: Some(walk.asked) };
                        let usable = self.f.layer.saved_filter_ref("Edges").is_some();
                        let refused = self.admit(FILTER_LOAD_ROW, args, facts, work);
                        let expected = (!usable).then_some(code::NAMED_OBJECT_INVALID);
                        assert_eq!(refused, expected, "{}", self.trace());
                    }
                    Op::Approve => {
                        let (applied, saved) = (
                            self.f.layer.applied_filter_ref(),
                            self.f.layer.saved_filter_destination("Edges").unwrap(),
                        );
                        let (Some(applied), Some(saved)) = (applied, saved) else { return };
                        self.f.layer.approve_filter_save_replace(&applied, &saved).unwrap();
                        self.approved = Some((applied, saved.version));
                    }
                    Op::Save => {
                        let Some(applied) = self.f.layer.applied_filter_ref() else { return };
                        let (set, saved) = (saved_set_record("Edges"), saved_filter_record("Edges"));
                        let approved = self.approved.take().filter(|(reference, _)| *reference == applied);
                        let stands = self.f.layer.record(&saved).is_some().then(|| self.version(&saved));
                        let texts = self.applied_texts();
                        let itself = texts.iter().any(|text| names_in(text).any(|name| name == "Edges"));
                        let expected = match (stands, approved) {
                            (stands, Some((_, version))) if stands != Some(version) => Some(code::REVISION_CHANGED),
                            (Some(_), None) => Some(code::SAVED_SET_EXISTS),
                            _ if itself || self.f.layer.record(&set).is_some() => Some(code::NAMED_OBJECT_INVALID),
                            _ => None,
                        };
                        let mut facts = self.read_by(&texts);
                        facts.retain(|fact| matches!(fact, Fact::Record(_)));
                        facts.extend([Self::apply_record(), Fact::Record(set), Fact::Record(saved)]);
                        let args = json::object([("name", text("Edges")), ("predicate", applied.to_json())]);
                        let work = |_: &Walk, _| Work::Write { row: FILTER_SAVE_ROW, stamp: None };
                        let refused = self.admit(FILTER_SAVE_ROW, args, facts, work);
                        assert_eq!(refused, expected, "{}", self.trace());
                    }
                    Op::Apply => {
                        let Some(counted) = self.counted.last() else { return };
                        let (job, reference) = (counted.job, counted.reference.clone());
                        let made_from = counted.made_from.clone();
                        let expected = (!self.stands(&made_from)).then_some(code::STALE_FILTER_PREVIEW);
                        let args = json::object([("preview", reference.clone())]);
                        let refused = self.admit(FILTER_APPLY_ROW, args, Vec::new(), |walk, _| {
                            let definition = walk.f.layer.filter_preview(job).unwrap().definition().to_payload();
                            Work::Apply { reference, definition }
                        });
                        assert_eq!(refused, expected, "{}", self.trace());
                        if refused.is_none() {
                            // It publishes the count, so it stands on what the count was made from, not on what
                            // happened to be there when it was admitted.
                            self.open.values_mut().next_back().unwrap().made_from = made_from;
                        }
                    }
                    Op::Take { newest } => {
                        let queued = self.open.iter().filter(|(_, open)| !open.taken).map(|(&job, _)| job);
                        let Some(job) = (if newest { queued.max() } else { queued.min() }) else { return };
                        assert!(self.f.layer.take_program_job_where(|program| program.job == job).is_some());
                        self.open.get_mut(&job).unwrap().taken = true;
                    }
                    Op::Finish { newest } => {
                        let Some(job) = self.pick(newest) else { return };
                        self.finish(job, false);
                    }
                    Op::Fail => {
                        let Some(job) = self.pick(true) else { return };
                        self.finish(job, true);
                    }
                    Op::Foreign => {
                        let (live, pending) = (self.live(), self.f.layer.pending_filter_jobs());
                        for request in [Some(self.foreign.clone()), self.ended.clone()].into_iter().flatten() {
                            let error = Error::new(code::ROW_NOT_BUILT, "another worker's failure");
                            assert!(self.f.layer.finish_filter_preview(request.handle().failed(error)).is_none());
                            let answer = self.f.evaluator.evaluate(&request).unwrap();
                            let reported = self.f.layer.finish_filter_preview(FilterReport::evaluated(answer));
                            assert!(reported.is_none(), "{}", self.trace());
                        }
                        if let Some((job, reference)) = self.dropped.clone() {
                            assert!(self.f.layer.filter_preview(job).is_none(), "{}", self.trace());
                            let refused = self.f.shell.invoke(
                                &mut self.f.layer,
                                FILTER_APPLY_ROW,
                                json::object([("preview", reference)]),
                            );
                            let code = refused.unwrap().status.code();
                            assert_eq!(code, Some(code::STALE_FILTER_PREVIEW), "{}", self.trace());
                        }
                        assert_eq!((self.standing(), self.live()), (before.clone(), live), "{}", self.trace());
                        assert_eq!(self.f.layer.pending_filter_jobs(), pending, "{}", self.trace());
                    }
                    Op::Nameless => {
                        let typed = |open: &Open| match &open.work {
                            Work::Count(request) => matches!(request.id().origin(), RequestOrigin::Editor(_)),
                            _ => false,
                        };
                        let Some((&job, open)) = self.open.iter().rev().find(|(_, open)| typed(open)) else { return };
                        let (open, live) = (open.clone(), self.live());
                        let stands = self.stands(&open.made_from);
                        let receipt = self.f.layer.finish_program_job_with(job, Ok(JobOutput::of(Value::Null)));
                        if open.taken {
                            let refusal = if stands { code::NAMED_OBJECT_INVALID } else { code::STALE_FILTER_PREVIEW };
                            let code = receipt.expect("the job has ended").status.code();
                            assert_eq!(code, Some(refusal), "{}", self.trace());
                            self.open.remove(&job);
                            self.note(BY_ITS_JOB);
                        } else {
                            assert!(receipt.is_none(), "job {job} was never taken: {receipt:?}, {}", self.trace());
                        }
                        let rest: Vec<LiveJob> = live.into_iter().filter(|o| !open.taken || o.id != job).collect();
                        assert_eq!((self.standing(), self.live()), (before.clone(), rest), "{}", self.trace());
                    }
                    Op::Stop => {
                        let Some(job) = self.pick(true) else { return };
                        let args = json::object([("job", Value::Int(job as i64))]);
                        let r = self.f.shell.invoke(&mut self.f.layer, "job.stop", args).unwrap();
                        assert!(matches!(r.status, Status::Completed(_)), "{r:?}");
                        let open = self.open.remove(&job).unwrap();
                        assert!(self.report(job, &open.work, None).is_none(), "a stopped job, {}", self.trace());
                        assert_eq!(self.standing().records, before.records, "{}", self.trace());
                    }
                    Op::SaveDep { same } => {
                        let exists = self.f.layer.record(&saved_set_record("Dep")).is_some();
                        let other = self.trace.len() as u64 % 50 + 2_000;
                        let members = if same { [1000, 1001] } else { [1000, other] };
                        let r = self.f.save_set("identity", "Dep", &members, exists);
                        assert!(matches!(r.status, Status::Completed(_)), "{r:?}");
                    }
                    Op::CollideEdges => {
                        let exists = self.f.layer.record(&saved_set_record("Edges")).is_some();
                        let r = self.f.save_set("position", "Edges", &[1000], exists);
                        assert!(matches!(r.status, Status::Completed(_)), "{r:?}");
                    }
                    Op::WriteLayer => {
                        let pair = json::object([("cell", int_val(2)), ("layer", int_val(1))]);
                        let args = json::object([("cell", Value::Int(2)), ("layer", Value::Int(1))]);
                        let r = self.f.shell.invoke(&mut self.f.layer, STRUCTURE_LAYER_ROW, args).unwrap();
                        let Status::Running(job) = r.status else { panic!("{r:?}") };
                        assert!(self.f.layer.take_program_job_where(|program| program.job == job).is_some());
                        let out = out_record(STRUCTURE_LAYER_ROW, pair);
                        let done = self.f.layer.finish_program_job_with(job, Ok(out.clone())).unwrap();
                        assert!(matches!(done.status, Status::Completed(_)), "{done:?}");
                        self.layer_ref = Some(FilterRef { job, digest: out.digest() });
                    }
                    Op::Note => {
                        let args = json::object([
                            ("payload", Value::Int(self.trace.len() as i64)),
                            ("provenance", text("block")),
                            ("record", text("filter/custom")),
                        ]);
                        let r = self.f.shell.invoke(&mut self.f.layer, RECORD_ROW, args).unwrap();
                        assert!(matches!(r.status, Status::Completed(_)), "{r:?}");
                    }
                    Op::Undo | Op::Redo => {
                        let direction = if matches!(op, Op::Undo) { Direction::Undo } else { Direction::Redo };
                        // The newest action first back and the oldest first forward, of the desk's changes and the moves.
                        let mut hints = [
                            (self.f.layer.desk_hint(direction), ["desk.undo", "desk.redo"]),
                            (self.f.layer.undo_hint(direction), ["session.undo", "session.redo"]),
                        ];
                        hints.sort_by_key(|(hint, _)| hint.as_ref().map_or(0, |hint| hint.target));
                        let next = match direction {
                            Direction::Undo => hints.iter().rev().find(|(hint, _)| hint.is_some()),
                            Direction::Redo => hints.iter().find(|(hint, _)| hint.is_some()),
                        };
                        let Some((Some(hint), rows)) = next else { return };
                        let row = rows[usize::from(direction == Direction::Redo)];
                        let draft = self.version(FILTER_DRAFT_RECORD);
                        let args = json::object([("confirm", Value::Bool(true)), ("hint", hint.to_json())]);
                        let r = self.f.shell.invoke(&mut self.f.layer, row, args).unwrap();
                        if row.starts_with("session.") && !self.f.layer.protected().orbits().is_empty() {
                            // A lock that came after a twist was taken back is in the way of its redo.
                            assert_eq!(r.status.code(), Some(code::ORBIT_WOULD_MOVE), "{r:?}");
                            assert_eq!(self.standing(), before, "{}", self.trace());
                            return;
                        }
                        assert!(matches!(r.status, Status::Committed(_)), "{r:?}");
                        mechanical = true;
                        if self.version(FILTER_DRAFT_RECORD) != draft
                            && self.f.layer.record(FILTER_DRAFT_RECORD).is_some()
                        {
                            // The draft that comes back is a new preparation, whoever staged it before.
                            self.prepared_anew();
                        }
                    }
                    Op::Twist => {
                        if !self.f.layer.protected().orbits().is_empty() {
                            return;
                        }
                        // A twist needs the lane that a queued operation preview holds.
                        self.f.layer.run_jobs();
                        self.f.commit_word(&[1]);
                        mechanical = true;
                    }
                    Op::Protect => {
                        let orbits: Vec<Value> = match self.f.layer.protected().orbits() {
                            [] => vec![Value::Int(12)],
                            _ => Vec::new(),
                        };
                        let args = json::object([("confirm", Value::Bool(true)), ("orbits", Value::Array(orbits))]);
                        let r = self.f.shell.invoke(&mut self.f.layer, "protection.orbit.set", args).unwrap();
                        assert!(matches!(r.status, Status::Completed(_)), "{r:?}");
                        mechanical = true;
                    }
                    Op::Orbit(orbit) => {
                        if self.f.layer.working_orbit() != Some(orbit) {
                            self.f.work_on(orbit);
                        }
                    }
                    Op::Select(piece) => {
                        self.f.layer.set_selected_piece(Some(piece)).unwrap();
                        self.selected += 1;
                    }
                    Op::ShowBuffers => {
                        let show = !self.f.layer.filter_display_policy().show_reference_buffers;
                        self.f.layer.set_filter_display_policy(FilterDisplayPolicy { show_reference_buffers: show });
                    }
                    Op::OpenPreview => {
                        let r = self
                            .f
                            .shell
                            .invoke(&mut self.f.layer, "operation.preview", draft_args(&word(&[1])))
                            .unwrap();
                        match r.status {
                            Status::Running(id) => {
                                self.built_under.insert(id, self.f.layer.revision().protection);
                            }
                            // One operation preview is built at a time.
                            status => assert_eq!(status.code(), Some("KN7:busy.lane_full"), "{}", self.trace()),
                        }
                    }
                    Op::BuildPreview => {
                        self.f.layer.run_jobs();
                    }
                    Op::CancelPreview => {
                        let Some(shown) = self.f.layer.preview().map(|p| p.id) else { return };
                        let args = json::object([("preview", Value::Int(shown as i64))]);
                        let r = self.f.shell.invoke(&mut self.f.layer, "operation.preview.cancel", args).unwrap();
                        assert!(matches!(r.status, Status::Completed(_)), "{r:?}");
                    }
                    Op::Restart => self.restart(false),
                    Op::Reopen => self.restart(true),
                }
                self.compare(&before, mechanical);
            }

            /// Holds the layer to the account after a step.
            fn compare(&mut self, before: &Standing, mechanical: bool) {
                let after = self.standing();
                let trace = self.trace();
                assert!(self.f.layer.recovery().is_none(), "{:?}, {trace}", self.f.layer.recovery());
                assert!(mechanical || after.mechanics == before.mechanics, "{trace}");

                // A job the layer ended by itself was over: what it was made from is gone, or its state is.
                let live = self.live();
                let over: Vec<u64> =
                    self.open.keys().copied().filter(|job| !live.iter().any(|open| open.id == *job)).collect();
                for job in over {
                    let open = self.open.remove(&job).unwrap();
                    let state = after.revision.state != before.revision.state;
                    assert!(state || !self.stands(&open.made_from), "job {job} {open:?} was ended, {trace}");
                    assert!(self.report(job, &open.work, None).is_none(), "job {job} has ended, {trace}");
                    assert_eq!(self.standing(), after, "a late report changes nothing, {trace}");
                    if let Work::Count(request) = open.work {
                        self.ended = Some(request);
                    }
                }
                let filter_rows = live.iter().filter(|job| job.row.starts_with("filter.")).count();
                assert_eq!(self.f.layer.pending_filter_jobs(), filter_rows, "each live job has one capture, {trace}");
                assert_eq!(filter_rows, self.open.len(), "{live:?}, {trace}");

                // A kept count is fresh exactly while what it was made from stands.
                for counted in &self.counted {
                    let kept = self.f.layer.filter_preview(counted.job);
                    let fresh = kept.is_some_and(|kept| self.f.layer.filter_fresh(kept));
                    assert_eq!(fresh, self.stands(&counted.made_from), "the count {:?}, {trace}", counted.made_from);
                }
                let active = matches!(after.applied, AppliedFilterState::Active(_));
                assert_eq!(after.reference.is_some(), active, "{:?}, {trace}", after.applied);

                // What the journal gives back is what stands.
                if self.reopens && after.log != before.log {
                    let mut reopened = open_store(self.f.layer.store().clone());
                    reopened.set_filter_context(exact()).unwrap();
                    assert!(reopened.recovery().is_none(), "{:?}, {trace}", reopened.recovery());
                    assert_eq!(reopened.records(), self.f.layer.records(), "{trace}");
                    assert_eq!(reopened.applied_filter_state(), after.applied, "{trace}");
                    assert_eq!(reopened.applied_filter_ref(), after.reference, "{trace}");
                    assert_eq!(reopened.draft_filter(), self.f.layer.draft_filter(), "{trace}");
                    assert_eq!(reopened.saved_filter_ref("Edges"), self.f.layer.saved_filter_ref("Edges"), "{trace}");
                    assert_eq!(hints(&reopened), after.hints, "{trace}");
                    assert_eq!(reopened.snapshot().digest(), after.mechanics.0, "{trace}");
                    assert_eq!(reopened.protected().orbits(), after.mechanics.1, "{trace}");
                }
            }
        }

        /// The operations that can come between two steps of another.
        const BETWEEN: [Op; 28] = [
            Op::Prepare(0),
            Op::PrepareFrozen(1),
            Op::Count(From::Candidate),
            Op::Count(From::Layer),
            Op::Edit(From::Candidate),
            Op::Edit(From::Layer),
            Op::Preset,
            Op::Load,
            Op::Approve,
            Op::Save,
            Op::Foreign,
            Op::Nameless,
            Op::SaveDep { same: true },
            Op::CollideEdges,
            Op::WriteLayer,
            Op::Note,
            Op::Undo,
            Op::Redo,
            Op::Twist,
            Op::Protect,
            Op::Orbit(30),
            Op::Orbit(5),
            Op::Select(1000),
            Op::ShowBuffers,
            Op::OpenPreview,
            Op::CancelPreview,
            Op::Restart,
            Op::Reopen,
        ];

        /// The longer operations, each with what must have happened before it is admitted.
        const STARTS: [(&[Op], Op); 18] = [
            (&[Op::Prepare(0)], Op::Count(From::Candidate)),
            (&[Op::Prepare(1)], Op::Count(From::Candidate)),
            (&[Op::Prepare(2)], Op::Count(From::Candidate)),
            (&[Op::Prepare(3)], Op::Count(From::Candidate)),
            (&[Op::Prepare(4)], Op::Count(From::Candidate)),
            (&[Op::Prepare(5)], Op::Count(From::Candidate)),
            (&[Op::OpenPreview, Op::BuildPreview, Op::Prepare(6)], Op::Count(From::Candidate)),
            (&[Op::Prepare(1), Op::Edit(From::Candidate), TAKE, FINISH], Op::Count(From::Draft)),
            (&[], Op::Count(From::Layer)),
            (&[Op::Prepare(1), Op::Count(From::Candidate), TAKE, FINISH], Op::Apply),
            (&[Op::PrepareFrozen(3), Op::Count(From::Candidate), TAKE, FINISH], Op::Apply),
            (&[Op::Count(From::Layer), TAKE, FINISH], Op::Apply),
            (&[Op::Prepare(1)], Op::Edit(From::Candidate)),
            (&[Op::Prepare(1), Op::Edit(From::Candidate), TAKE, FINISH], Op::Edit(From::Draft)),
            (&[], Op::Edit(From::Layer)),
            (&[Op::Prepare(0)], Op::Preset),
            (&[], Op::Load),
            (&[Op::Approve], Op::Save),
        ];

        /// Pairs and whole operations that can come between, too: what changes and is put back, and jobs that end.
        const BETWEEN_AS_A_WHOLE: [&[Op]; 14] = [
            &[Op::SaveDep { same: false }, Op::Undo],
            &[Op::SaveDep { same: true }, Op::Undo, Op::Redo],
            &[Op::CollideEdges, Op::Undo],
            &[Op::Orbit(5), Op::Orbit(30)],
            &[Op::Select(5), Op::Select(1000)],
            &[Op::ShowBuffers, Op::ShowBuffers],
            &[Op::OpenPreview, Op::BuildPreview],
            &[Op::Edit(From::Candidate), TAKE, FINISH],
            &[Op::Preset, TAKE, FINISH, Op::Undo],
            &[Op::Preset, TAKE, FINISH],
            &[Op::Count(From::Candidate), TAKE, FINISH],
            &[Op::Count(From::Candidate), TAKE, Op::Nameless],
            &[Op::Approve, Op::Save, TAKE, FINISH],
            &[Op::Prepare(0), Op::Count(From::Candidate), TAKE, FINISH, Op::Apply, TAKE, FINISH],
        ];

        const TAKE: Op = Op::Take { newest: true };
        const FINISH: Op = Op::Finish { newest: true };

        impl Walk {
            /// The walk goes on from `store` in a new opening.
            fn from(&mut self, store: MemoryStore) {
                self.f.layer = open_store(store);
                self.open.clear();
                self.restart(true);
                let layer = &self.f.layer;
                let pair = layer.store().log.iter().rev().find(|t| t.row == STRUCTURE_LAYER_ROW);
                let named = pair.and_then(|t| Some(FilterRef { job: t.job?, digest: t.result.clone()? }));
                self.layer_ref = named;
            }
        }

        fn open_store(store: MemoryStore) -> CommandLayer {
            CommandLayer::open(kernel(), Table::h08().with_drafts(), Secret::fixed(SECRET), store).unwrap()
        }

        /// Every operation between the admission of another and its start, and between its start and its end.
        fn between(starts: std::ops::Range<usize>) {
            let mut walk = Walk::new();
            // A saved filter over a named set, and an applied one over the same set.
            let arrange = [Op::Prepare(1), Op::Count(From::Candidate), TAKE, FINISH, Op::Apply, TAKE, FINISH, Op::Save];
            for op in arrange.into_iter().chain([TAKE, FINISH, Op::Note]) {
                walk.step(op);
            }
            let arranged = walk.f.layer.store().clone();
            walk.reopens = false;
            for (before, start) in &STARTS[starts] {
                let others = BETWEEN.iter().map(std::slice::from_ref).chain(BETWEEN_AS_A_WHOLE);
                for other in others {
                    for taken in [false, true] {
                        walk.trace.clear();
                        walk.from(arranged.clone());
                        for op in *before {
                            walk.step(*op);
                        }
                        assert!(walk.open.is_empty());
                        walk.step(*start);
                        let job = *walk.open.keys().next().unwrap_or_else(|| panic!("not admitted, {}", walk.trace()));
                        let (first, last): (&[Op], &[Op]) =
                            if taken { (&[TAKE], other) } else { (other, &[Op::Take { newest: false }]) };
                        for op in first.iter().chain(last) {
                            walk.step(*op);
                        }
                        if walk.open.contains_key(&job) {
                            walk.step(Op::Finish { newest: false });
                            assert!(!walk.open.contains_key(&job), "{}", walk.trace());
                        }
                    }
                }
                let row = match start {
                    Op::Count(_) => FILTER_PREVIEW_ROW,
                    Op::Apply => FILTER_APPLY_ROW,
                    Op::Edit(_) => FILTER_EDIT_ROW,
                    Op::Preset => FILTER_PRESET_ROW,
                    Op::Load => FILTER_LOAD_ROW,
                    _ => FILTER_SAVE_ROW,
                };
                for what in ["published", "refused at its end"] {
                    let done = walk.done.remove(&format!("{what} {row}")).unwrap_or(0);
                    assert!(done > 0, "{start:?} was never {what}: {:?}", walk.done);
                }
            }
        }

        #[test]
        fn every_operation_between_the_steps_of_a_count() {
            between(0..5);
        }

        #[test]
        fn every_operation_between_the_steps_of_a_count_of_other_sources() {
            between(5..9);
        }

        #[test]
        fn every_operation_between_the_steps_of_an_apply() {
            between(9..12);
        }

        #[test]
        fn every_operation_between_the_steps_of_a_staged_write() {
            between(12..18);
        }

        /// Walks of any operations in any order. The seeds are fixed, so a failure comes again.
        fn wander(seeds: std::ops::Range<u64>) {
            let mut done: BTreeMap<String, usize> = BTreeMap::new();
            for seed in seeds {
                let mut walk = Walk::new();
                let mut random = 0x9e37_79b9_7f4a_7c15 ^ (seed + 1).wrapping_mul(0xbf58_476d_1ce4_e5b9);
                let mut below = |bound: usize| {
                    random ^= random << 13;
                    random ^= random >> 7;
                    random ^= random << 17;
                    (random % bound as u64) as usize
                };
                for _ in 0..STEPS {
                    let newest = below(3) > 0;
                    let whole = match below(20) {
                        0 => {
                            walk.step(Op::Prepare(below(TEXTS.len())));
                            &[Op::Count(From::Candidate), TAKE, FINISH][..]
                        }
                        1 => &[Op::Count(From::Draft), TAKE, FINISH],
                        2 => &[Op::Apply, TAKE, FINISH],
                        3 => BETWEEN_AS_A_WHOLE[below(BETWEEN_AS_A_WHOLE.len())],
                        _ => &[],
                    };
                    for op in whole {
                        walk.step(*op);
                    }
                    let op = match below(100) {
                        0..14 => Op::Take { newest },
                        14..30 => Op::Finish { newest },
                        30..36 => Op::Prepare(below(TEXTS.len())),
                        36..38 => Op::PrepareFrozen(below(TEXTS.len())),
                        38..46 => Op::Count([From::Candidate, From::Draft, From::Layer][below(3)]),
                        46..50 => Op::Edit([From::Candidate, From::Draft, From::Layer][below(3)]),
                        50..56 => Op::Apply,
                        56..60 => Op::Save,
                        60..63 => Op::Approve,
                        63..66 => Op::Load,
                        66..67 => Op::Fail,
                        67..68 => Op::Stop,
                        68..69 => Op::BuildPreview,
                        69..73 => Op::Undo,
                        73..76 => Op::Redo,
                        _ => match BETWEEN[below(BETWEEN.len())] {
                            // Each of these ends almost everything, so they come seldom.
                            Op::Restart | Op::Reopen | Op::Twist if below(4) > 0 => Op::Foreign,
                            op => op,
                        },
                    };
                    walk.step(op);
                }
                for (what, times) in walk.done {
                    *done.entry(what).or_default() += times;
                }
            }
            for row in [FILTER_PREVIEW_ROW, FILTER_APPLY_ROW, FILTER_EDIT_ROW, FILTER_PRESET_ROW, FILTER_SAVE_ROW] {
                assert!(done.contains_key(&format!("published {row}")), "`{row}` never published: {done:?}");
            }
            for what in [NOT_THE_NEWEST, TOOK_ITS_PLACE, BY_ITS_JOB] {
                assert!(done.contains_key(what), "no walk came to this: {what}: {done:?}");
            }
        }

        const STEPS: usize = 120;

        const NOT_THE_NEWEST: &str = "a staged filter was refused after a newer one";
        const TOOK_ITS_PLACE: &str = "a count took another's place";
        const BY_ITS_JOB: &str = "a count ended by its job alone";

        #[test]
        fn any_order_of_the_operations_keeps_the_account_1() {
            wander(0..8);
        }

        #[test]
        fn any_order_of_the_operations_keeps_the_account_2() {
            wander(8..16);
        }

        #[test]
        fn any_order_of_the_operations_keeps_the_account_3() {
            wander(16..24);
        }
    }
}
