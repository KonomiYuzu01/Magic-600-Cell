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
/// A stored workspace row whose undo class is `none`, which the tests serve: no undo reaches its job's writes.
/// A stored workspace row whose undo class is `none`, which an entry serves here (`recording.play` played this part
/// until LP4-9 built it in the layer).
const PLAY: &str = "session.timer.start";

/// The record the test's predicate job writes, and the record its apply job writes.
const PREDICATE: &str = "layer";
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

/// What a host does at every open: serves its rows again and registers its language-defined row.
fn serve(layer: &mut CommandLayer) {
    layer.serve_row(LAYER, overlay("layer_predicate")).unwrap();
    layer.serve_row(PREVIEW, overlay("filter_counts")).unwrap();
    layer.serve_row(APPLY, overlay("apply_filter")).unwrap();
    layer.serve_row(PLAY, overlay("play")).unwrap();
    layer.register_overlay(NOTE, Kind::Workspace, &[], overlay("note")).unwrap();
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

    /// Prepares a predicate whose job writes `payload` to the predicate's record, and returns its `FilterRef`.
    fn predicate(&mut self, payload: Value) -> Value {
        let job = self.start(LAYER, layer_args(1, 2));
        let out = output(Value::Null, &[(PREDICATE, payload)]);
        assert!(completed(&self.finish(job, out.clone())));
        filter_ref(job, &out.digest())
    }

    /// The receipt of `filter.preview` for `predicate`, at the current revision, before its job runs.
    fn ask_preview(&mut self, predicate: Value) -> Receipt {
        let args = json::object([("predicate", predicate), ("revision", self.layer.revision().to_json())]);
        self.shell.invoke(&mut self.layer, PREVIEW, args).unwrap()
    }

    /// A filter preview of `predicate`: its job completes with counts, and the layer keeps it under the job's ID. Its
    /// `FilterPreviewRef` names the job and the current epoch.
    fn preview(&mut self, predicate: Value) -> Value {
        let receipt = self.ask_preview(predicate);
        let Status::Running(job) = receipt.status else { panic!("{:?}", receipt.status) };
        assert_eq!(self.layer.take_program_job().map(|taken| taken.job), Some(job));
        let counts = json::object([("kept", Value::Int(12)), ("total", Value::Int(600))]);
        let before = self.layer.revision().clone();
        let done = self.finish(job, JobOutput::of(counts.clone()));
        let reference = ResultRef { job: Some(job), digest: JobOutput::of(counts).digest() };
        assert_eq!(
            done.status,
            Status::Completed(Completion { kind: CompletionKind::Query, revision: before, result: Some(reference) })
        );
        let reference = self.layer.filter_preview(job).expect("kept").reference();
        assert_eq!(reference, preview_ref(job, self.layer.revision().epoch));
        reference
    }

    /// `filter.apply` of filter preview `preview`, its job writing `payload` to the filtered record.
    fn apply(&mut self, preview: &Value, payload: Value) -> Receipt {
        let receipt = self.shell.invoke(&mut self.layer, APPLY, apply_args(preview.clone())).unwrap();
        let Status::Running(job) = receipt.status else { return receipt };
        assert_eq!(self.layer.take_program_job().map(|taken| taken.job), Some(job));
        self.finish(job, output(Value::Null, &[(FILTERED, payload)]))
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
    assert_eq!(f.record(FILTERED), (1, Some(letters(&[4, 5]))));
    assert_eq!(f.layer.store().log.len(), log + 1);
    assert_eq!(f.layer.store().log.last().map(|t| t.kind), Some(TransactionKind::Workspace));
    assert_eq!(f.layer.preview_state(waiting), shown);

    // The applied preview stays fresh: its filter did not read the record the apply wrote.
    assert!(completed(&f.apply(&preview, letters(&[6]))));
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
    let done = f.finish(job, output(Value::Null, &[(FILTERED, letters(&[3]))]));
    assert_eq!(code_of(&done), code::STALE_FILTER_PREVIEW);
    assert!(matches!(done.status, Status::Failed(_)));
    assert_eq!(f.fixed(), before);
    assert_eq!(f.record(FILTERED), (0, None));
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
/// completes: the query completes, but the layer keeps no filter preview for it, so an apply of it is stale.
#[test]
fn a_predicate_written_over_while_its_preview_runs_keeps_no_filter_preview() {
    let mut f = fixture();
    let predicate = f.predicate(letters(&[1]));
    let receipt = f.ask_preview(predicate);
    let Status::Running(job) = receipt.status else { panic!("{:?}", receipt.status) };
    assert_eq!(f.layer.take_program_job().map(|taken| taken.job), Some(job));
    assert!(completed(&f.write(PREDICATE, letters(&[2]))));
    let done = f.finish(job, JobOutput::of(Value::Int(1)));
    assert!(matches!(done.status, Status::Completed(Completion { kind: CompletionKind::Query, .. })), "{done:?}");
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
    assert_eq!(g.record(FILTERED), (1, Some(letters(&[2]))));
}

/// An apply whose job writes no record completes but changes nothing an undo could restore, so it takes no undo
/// entry: the undo stack's top stays the predicate's completion before it, before and after a reopen.
#[test]
fn an_apply_that_writes_no_record_takes_no_undo_entry() {
    let mut f = fixture();
    assert!(completed(&f.write("w", letters(&[1]))));
    let predicate = f.predicate(letters(&[1]));
    let top = f.layer.undo_hint(Direction::Undo).map(|hint| hint.target);
    let preview = f.preview(predicate);
    let job = f.start(APPLY, apply_args(preview.clone()));
    assert!(completed(&f.finish(job, JobOutput::of(Value::Null))));
    assert_eq!(f.layer.undo_hint(Direction::Undo).map(|hint| hint.target), top);
    let g = reopen(&f.layer);
    assert_eq!(g.undo_hint(Direction::Undo), f.layer.undo_hint(Direction::Undo));
}

/// A predicate row's completion is an undoable action of its own: H-08 gives `structure.layer` the undo class
/// `workspace` (LB7.2, since the command table's freeze). So is a language-defined workspace row's (LG3.5, LB7.2; LP2's
/// reading 18). When a job of either writes a record an applied filter wrote, the apply keeps its place beneath it:
/// the job's undo gives back the apply's value, and the apply's undo the value before it. With the apply undone first,
/// the job's action clears the redo stack, as every new undoable action does, and its undo gives back the empty
/// record. A reopen, which replays the language-defined row's completion before the host registers the row again,
/// offers the same undo and redo.
#[test]
fn a_job_that_writes_over_an_applied_filter_is_its_own_undo_entry() {
    for (writer, undone) in [(LAYER, false), (LAYER, true), (NOTE, false), (NOTE, true)] {
        let mut f = fixture();
        assert!(completed(&f.write("w", letters(&[1]))));
        let predicate = f.predicate(letters(&[1]));
        let below = f.layer.undo_hint(Direction::Undo).map(|hint| hint.target);
        let preview = f.preview(predicate);
        assert!(completed(&f.apply(&preview, letters(&[7]))));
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

/// The cut runs on through the other records of an apply it drops. The apply writes `filtered` and `b`, after
/// earlier writes of `w` and `b`, and a job of `recording.play`, a stored row whose undo class is `none` and so one no
/// undo reaches, then writes `filtered`:
/// - The apply leaves the undo stack, and so does the earlier write of `b`: its undo would write over the apply's `b`,
///   which no step reaches now. The write of `w` keeps its place, and so does the predicate's completion beneath it.
/// - A write of `b` after the apply keeps its place: its undo gives back the apply's `b`.
/// - With the apply undone first, its writes are gone: only the apply leaves the redo stack, and the earlier write of
///   `b` keeps its place on the undo stack.
///
/// A reopen offers the same undo and redo, and the undo steps that remain write no step over another.
#[test]
fn a_cut_runs_on_through_the_other_records_of_an_applied_filter() {
    for case in ["plain", "written after", "undone"] {
        let mut f = fixture();
        let top = |f: &Fixture| f.layer.undo_hint(Direction::Undo).map(|hint| hint.target);
        let predicate = f.predicate(letters(&[1]));
        let first = top(&f);
        assert!(completed(&f.write("w", letters(&[1]))));
        let below = top(&f);
        assert!(completed(&f.write("b", letters(&[2]))));
        let earlier = top(&f);
        let preview = f.preview(predicate);
        let job = f.start(APPLY, apply_args(preview));
        let out = output(Value::Null, &[(FILTERED, letters(&[7])), ("b", letters(&[8]))]);
        assert!(completed(&f.finish(job, out)));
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

/// The cut runs on through the redo stack too. An apply that wrote `filtered` and `z` and a later write of `z` are
/// both undone. A write of `filtered` by a job of `recording.play`, whose undo class is `none`, then drops the apply
/// from the redo stack, and with it the later write of `z` beneath it: that write's redo would start from the apply's
/// `z`, which no redo brings back now. The undo stack keeps its place, and a reopen offers the same undo and redo.
#[test]
fn the_cut_runs_on_through_the_redo_stack() {
    let mut f = fixture();
    let top = |f: &Fixture| f.layer.undo_hint(Direction::Undo).map(|hint| hint.target);
    let predicate = f.predicate(letters(&[1]));
    let preview = f.preview(predicate);
    assert!(completed(&f.write("w", letters(&[1]))));
    let below = top(&f);
    let job = f.start(APPLY, apply_args(preview));
    assert!(completed(&f.finish(job, output(Value::Null, &[(FILTERED, letters(&[7])), ("z", letters(&[8]))]))));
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

/// CT-LG3-03 and CT-LB7-01 (part: an invoked workspace change of a stored row, `filter.apply`, is one undoable action
/// whose undo and redo each move the workspace revision once; a language-defined row's is in `tests/job_output.rs`).
/// The workspace inverse (H-08: `filter.apply` undoes in the workspace): an undo writes back what each record held
/// before the apply, absent ones included, and a redo writes the apply's records again; each moves every written
/// record's version and the workspace revision once. An earlier record write keeps its place on the stack beneath
/// the apply, above the predicate's completion, and a reopen replays them and offers the same undo and redo.
#[test]
fn an_applied_filter_undoes_and_redoes_in_the_workspace() {
    let mut f = fixture();
    let predicate = f.predicate(letters(&[1]));
    let first = f.layer.undo_hint(Direction::Undo).map(|hint| hint.target);
    assert!(completed(&f.write(FILTERED, letters(&[1]))));
    let preview = f.preview(predicate);
    let receipt = f.shell.invoke(&mut f.layer, APPLY, apply_args(preview.clone())).unwrap();
    let Status::Running(job) = receipt.status else { panic!("{:?}", receipt.status) };
    f.layer.take_program_job().unwrap();
    let out = output(Value::Null, &[(FILTERED, letters(&[7])), ("count", letters(&[5]))]);
    assert!(completed(&f.finish(job, out)));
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
        CanonicalObjectRef, CommandLayer, Completion, CompletionKind, CountPair, Direction, FilterBinding,
        FilterComposition, FilterDisplayPolicy, FilterEvaluator, FilterKind, FilterRef, FilterRule, HeadlessFrames,
        JobOutput, Kind, MemoryStore, Object, Overlay, Receipt, RecordValue, RuleScope, SavedFilter, SavedSet, Secret,
        Shell, Status, StoredFilter, StoredFilterError, SyncFilterEvaluator, Table, FILTER_APPLY_RECORD,
        FILTER_APPLY_ROW, FILTER_DRAFT_RECORD, FILTER_EDIT_ROW, FILTER_LOAD_ROW, FILTER_PRESET_ROW, FILTER_PREVIEW_ROW,
        FILTER_SAVE_ROW, RECORD_ROW, SET_SAVE_RECORD, SET_SAVE_ROW, STRUCTURE_LAYER_ROW,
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
            let mut args = json::object([("name", text(name)), ("predicate", predicate.to_json())]);
            if replace {
                if let Value::Object(map) = &mut args {
                    map.insert("replace".into(), Value::Bool(true));
                }
            }
            let r = self.shell.invoke(&mut self.layer, FILTER_SAVE_ROW, args).unwrap();
            let Status::Running(job) = r.status else { return r };
            assert_eq!(self.layer.take_program_job().map(|j| j.job), Some(job));
            self.layer
                .finish_program_job_with(job, Ok(out_record(FILTER_SAVE_ROW, Value::Null)))
                .unwrap()
        }

        fn apply_expression(&mut self, expr: &str, kind: FilterKind, comp: FilterComposition) -> StoredFilter {
            let cand = self.layer.prepare_filter(expr, self.layer.working_orbit(), kind, comp, 1).unwrap();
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

        // Generic `workspace.set` refuses all reserved filter records.
        for name in [FILTER_APPLY_RECORD, FILTER_DRAFT_RECORD, &saved_filter_record("Edges"), "filter/custom"] {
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

        // Undo restores def1 (and survives reopen).
        let hint = f.layer.undo_hint(Direction::Undo).unwrap();
        let r = f.shell.invoke(&mut f.layer, "session.undo", json::object([("hint", hint.to_json())])).unwrap();
        assert!(matches!(r.status, Status::Committed(_)));
        assert_eq!(f.layer.applied_filter().unwrap(), Some(def1.clone()));
        assert_eq!(reopen_p5(&f.layer).applied_filter().unwrap(), Some(def1.clone()));

        // Redo restores def2.
        let hint = f.layer.undo_hint(Direction::Redo).unwrap();
        let r = f.shell.invoke(&mut f.layer, "session.redo", json::object([("hint", hint.to_json())])).unwrap();
        assert!(matches!(r.status, Status::Committed(_)));
        assert_eq!(f.layer.applied_filter().unwrap(), Some(def2));

        // Undoing both returns to no applied filter.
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
        let q2_cand = f
            .layer
            .prepare_filter("set(\"Q2\")", None, FilterKind::Query, FilterComposition::Replace, 1)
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

        // 3. Frozen Identity and Position definitions captured via `filter.preview` + `filter.apply` never change
        //    meaning across twists or reopen.
        let frozen_id = f.apply_expression("O30.C3.bad", FilterKind::Identity, FilterComposition::Replace);
        assert_eq!(frozen_id.kind, FilterKind::Identity);
        assert_eq!(frozen_id.members.as_deref(), Some(&[1000][..]));
        let frozen_pos = f.apply_expression("@O30.C3.bad", FilterKind::Position, FilterComposition::Replace);
        assert_eq!(frozen_pos.kind, FilterKind::Position);
        assert_eq!(frozen_pos.members.as_deref(), Some(&[1000][..]));
        assert_eq!(reopen_p5(&f.layer).applied_filter().unwrap(), Some(frozen_pos));

        // 4. Missing set name and wrong-case name are refused.
        for expr in ["set(\"Missing\")", "set(\"idset\")"] {
            let c = f.layer.prepare_filter(expr, None, FilterKind::Query, FilterComposition::Replace, 1).unwrap();
            let (_, r) = f.run_preview(c.to_json());
            assert_eq!(r.status.code(), Some(code::NAMED_OBJECT_INVALID), "{expr}");
        }

        // 5. Ambiguity between `set/Q1` and `filter/saved/Q1` is refused.
        assert!(matches!(f.save_set("position", "Q1", &[1000], false).status, Status::Completed(_)));
        let (_, r) = f.run_preview(q2_cand.to_json());
        assert_eq!(r.status.code(), Some(code::NAMED_OBJECT_INVALID), "ambiguous provider must fail");

        // 6. Dependency cycles (`CycA -> CycB -> CycA`) are refused.
        let mut f2 = p5_fixture();
        // Seed `CycB` with `O30`, save `CycA` referencing `CycB`, then replace `CycB` referencing `CycA` via store
        // or direct cycle via self-reference after save:
        let _ = f2.apply_expression("O30", FilterKind::Query, FilterComposition::Replace);
        let r_b = f2.layer.applied_filter_ref().unwrap();
        assert!(matches!(f2.save_applied_filter(r_b, "CycB", false).status, Status::Completed(_)));
        let _ = f2.apply_expression("set(\"CycB\")", FilterKind::Query, FilterComposition::Replace);
        let r_a = f2.layer.applied_filter_ref().unwrap();
        assert!(matches!(f2.save_applied_filter(r_a, "CycA", false).status, Status::Completed(_)));
        // Replace CycB with `set("CycA")`: since CycA already points to CycB, previewing `set("CycA")` now hits
        // cycle `CycA -> CycB -> CycA` when we attempt to preview it after replacing `CycB`.
        // Verify direct cycle detection on saved filter record replacement:
        let cyc_b_payload = SavedFilter {
            name: "CycB".into(),
            definition: StoredFilter::query(
                f2.layer.revision().identity.clone(),
                vec![FilterRule::work("set(\"CycA\")")],
                vec![],
            ),
        };
        let mut store = f2.layer.store().clone();
        for tx in &mut store.log {
            for w in &mut tx.records {
                if w.name == saved_filter_record("CycB") {
                    w.value.as_mut().unwrap().payload = cyc_b_payload.to_payload();
                }
            }
        }
        let mut cyc_layer =
            CommandLayer::open(kernel(), Table::h08().with_drafts(), Secret::fixed(SECRET), store).unwrap();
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

        // 7. Replacing a named query invalidates an existing preview (requires explicit re-preview).
        let mut f3 = p5_fixture();
        let _ = f3.apply_expression("O30", FilterKind::Query, FilterComposition::Replace);
        let r1 = f3.layer.applied_filter_ref().unwrap();
        assert!(matches!(f3.save_applied_filter(r1, "LiveQ", false).status, Status::Completed(_)));
        let use_q = f3
            .layer
            .prepare_filter("set(\"LiveQ\")", None, FilterKind::Query, FilterComposition::Replace, 1)
            .unwrap();
        let (pjob, pdone) = f3.run_preview(use_q.to_json());
        assert!(matches!(pdone.status, Status::Completed(_)));
        let pref = f3.layer.filter_preview(pjob).unwrap().reference();
        // Replace LiveQ with a different definition.
        let _ = f3.apply_expression("O00", FilterKind::Query, FilterComposition::Replace);
        let r2 = f3.layer.applied_filter_ref().unwrap();
        assert!(matches!(f3.save_applied_filter(r2, "LiveQ", true).status, Status::Completed(_)));
        assert_eq!(f3.apply_preview(pref).status.code(), Some(code::STALE_FILTER_PREVIEW));
        let (pjob2, pdone2) = f3.run_preview(use_q.to_json());
        assert!(matches!(pdone2.status, Status::Completed(_)));
        assert!(matches!(f3.apply_preview(f3.layer.filter_preview(pjob2).unwrap().reference()).status, Status::Completed(_)));

        // Unused import guard for saved_set_record & RuleScope.
        let _ = (saved_set_record("x"), RuleScope::Reference);
    }
}
