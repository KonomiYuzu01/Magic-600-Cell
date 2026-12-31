//! A run's word becomes a preview inside the command that started its run (ADR-D01.58; the owner's reading of
//! 18 November 2026, items 1 and 4). The layer decides whether it does, and nothing is written on the way: no record, no
//! action in a history, no entry in the journal. Headless, with a test reader: these tests stand in a host that ran the
//! program and has its value, its word and the word's block.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use c600_command::{
    code, draft_args, Caller, CommandLayer, CompletionKind, Direction, Error, HeadlessFrames, Kind, MemoryRecorder,
    MemoryStore, Origin, Overlay, PreviewState, Profile, Provenance, Receipt, RunEnd, RunWord, Secret, Shell, Status,
    Table, JOB_STOP_ROW, JUMBLE_OFF_ROW, POLICY_ROW, RECORDING_START_ROW, RECORDING_STOP_ROW, RECORD_ROW,
};
use c600_kernel::json::{self, Value};
use c600_kernel::Kernel;

const SECRET: [u8; 32] = [7; 32];
/// Two tools' rows, and a view row, whose newer invocation fences the job that runs.
const TOOL: &str = "tool.mine.tryword";
const OTHER: &str = "tool.theirs.tryword";
const VIEW: &str = "tool.mine.view";
/// A workspace row.
const NOTE: &str = "tool.mine.note";

fn kernel() -> Arc<Kernel> {
    static KERNEL: OnceLock<Arc<Kernel>> = OnceLock::new();
    Arc::clone(KERNEL.get_or_init(|| {
        let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..").join("assets");
        Arc::new(Kernel::load(&assets).unwrap_or_else(|e| panic!("the model in assets/ does not load: {e}")))
    }))
}

fn text(s: &str) -> Value {
    Value::String(s.to_owned())
}

fn recipe(letters: &[i64]) -> Value {
    json::parse(format!(r#"[{{"kind": "word", "moves": {letters:?}}}]"#).as_bytes()).unwrap()
}

/// A block of these tests: it names the tool and its class, and the reader admits the class `own`.
fn block(tool: &str, class: &str) -> String {
    json::object([("class", text(class)), ("tool", text(tool))]).canonical() + "\n"
}

struct Reader;

impl Provenance for Reader {
    fn check(&self, block: &[u8]) -> Result<(), Error> {
        self.admit(block)
    }

    fn admit(&self, block: &[u8]) -> Result<(), Error> {
        let class = json::parse(block).ok().and_then(|block| Some(block.get("class")?.as_str()?.to_owned()));
        match class.as_deref() {
            Some("own") => Ok(()),
            Some(class) => Err(Error::new(code::NOT_GRANTED, format!("the class `{class}` is not admitted"))),
            None => Err(Error::new(code::PROVENANCE_INCOMPATIBLE, "the block does not read")),
        }
    }
}

struct F {
    layer: CommandLayer,
    shell: Shell,
    frames: HeadlessFrames,
}

fn fixture_with(profile: Profile, reader: bool) -> F {
    let k = kernel();
    let (start, protected) = (k.solved(), k.protected_set(&[]).unwrap());
    let table = Table::h08().with_drafts();
    let (secret, store) = (Secret::fixed(SECRET), MemoryStore::default());
    let mut layer = CommandLayer::new_with_profile(k, table, secret, store, "s1", start, protected, profile);
    if reader {
        layer.set_provenance(Box::new(Reader));
    }
    for (row, kind) in [(TOOL, Kind::Query), (OTHER, Kind::Query), (VIEW, Kind::View), (NOTE, Kind::Workspace)] {
        layer.register_overlay(row, kind, &[], Overlay { module: "m".into(), entry: row.into() }).unwrap();
    }
    layer.set_program_capacity(2);
    layer.set_settle(Duration::ZERO);
    F { layer, shell: Shell::new(Secret::fixed(SECRET), "shell"), frames: HeadlessFrames::new() }
}

fn fixture() -> F {
    fixture_with(Profile::Solving, true)
}

/// What a run may not change: the revision, the journal, the records and both histories.
type Written = (c600_command::Revision, usize, usize, [bool; 4]);

impl F {
    fn invoke(&mut self, row: &str, args: Value) -> Receipt {
        self.shell.invoke(&mut self.layer, row, args).unwrap()
    }

    /// Invokes `row` and takes its job, as the host does; the job's ID and the word `letters` of that command.
    fn run(&mut self, row: &str, letters: &[i64]) -> (u64, RunWord) {
        let receipt = self.invoke(row, json::object([]));
        assert!(matches!(receipt.status, Status::Running(_)), "{:?}", receipt.status);
        let job = self.layer.take_program_job().expect("the row's job");
        let word = RunWord {
            command: job.command.clone(),
            revision: job.revision.clone(),
            profile: self.layer.profile(),
            letters: letters.to_vec(),
            block: block(row, "own"),
            document: Some("mine.6cs".to_owned()),
        };
        (job.job, word)
    }

    fn finish(&mut self, job: u64, word: RunWord) -> RunEnd {
        self.layer.finish_run(job, text("value"), word).expect("the job runs")
    }

    fn present(&mut self) -> u64 {
        let id = self.layer.preview().expect("a pending preview").id;
        self.frames.present(&mut self.shell, &mut self.layer, id).unwrap();
        id
    }

    fn execute(&mut self) -> Receipt {
        let id = self.present();
        self.invoke("operation.execute", json::object([("preview", Value::Int(id as i64))]))
    }

    fn written(&self) -> Written {
        let hints = [Direction::Undo, Direction::Redo]
            .map(|direction| [self.layer.undo_hint(direction), self.layer.layout_hint(direction)].map(|h| h.is_some()));
        let hints = [hints[0][0], hints[0][1], hints[1][0], hints[1][1]];
        (self.layer.revision().clone(), self.layer.store().log.len(), self.layer.records().len(), hints)
    }
}

fn refused(end: &RunEnd) -> &Error {
    let error = end.preview.as_ref().expect_err("no preview");
    assert_eq!(end.receipt.status, Status::Failed(error.clone()), "the job fails with the reason");
    error
}

/// The run's word is the pending preview, with the run as its caller and its block, inside the solver's command; the job
/// completed as a query. Nothing was written: the revision, the journal, the records and both histories are as before the
/// command. The solver's commit is the one action.
#[test]
fn a_runs_word_is_the_pending_preview_and_nothing_is_written() {
    let mut f = fixture();
    let before = f.written();
    let (job, word) = f.run(TOOL, &[1, 3]);
    let end = f.finish(job, word.clone());
    let id = end.preview.clone().expect("a preview");
    let Status::Completed(done) = &end.receipt.status else { panic!("{:?}", end.receipt.status) };
    assert_eq!((done.kind, &end.receipt.command), (CompletionKind::Query, &word.command));
    assert_eq!(f.layer.outcome(&word.command, &end.receipt.request), Some(end.receipt));
    assert_eq!(f.written(), before, "a run writes nothing");

    let preview = f.layer.preview().expect("the pending preview").clone();
    assert_eq!((preview.id, &preview.command, preview.state), (id, &word.command, PreviewState::Ready));
    assert_eq!(preview.caller, Caller::Runtime { run: format!("job-{job}") });
    assert_eq!((preview.block.as_ref(), preview.resolved.is_none()), (Some(&word.block), true));
    // The block of these tests names no program, so no source is known (`commit_block.rs` has a real one).
    let origin = Origin::Script { document: word.document.clone(), source: None };
    assert_eq!(preview.origin, Some(origin));
    assert_eq!(preview.recipe, kernel().word(&[1, 3]).unwrap());
    // It has the end that the typed word's preview has.
    let mut typed = fixture();
    typed.invoke("operation.preview", draft_args(&recipe(&[1, 3])));
    typed.layer.run_jobs();
    let typed = typed.layer.preview().expect("the typed word's preview").clone();
    let end = |preview: &c600_command::Preview| preview.end.as_ref().map(|end| end.digest().to_owned());
    assert_eq!((end(&preview), &typed.origin, &typed.block), (end(&typed), &Some(Origin::Typed), &None));
    assert!(end(&preview).is_some());

    let committed = f.execute();
    assert!(matches!(committed.status, Status::Committed(_)), "{:?}", committed.status);
    assert_eq!((f.layer.store().log.len(), f.layer.records().len()), (before.1 + 1, before.2), "one action");
}

/// The word is void, with what changed, when the state, the protected set, the protection's policy or the session
/// changed while the run ran, or when the host says that the run stood on another revision or profile. A protection
/// change keeps the state and still voids it. A workspace write voids nothing.
#[test]
fn a_change_under_the_run_refuses_its_word_in_words() {
    let orbits = json::object([("orbits", Value::Array(vec![Value::Int(0)]))]);
    let policy = json::object([("confirm", Value::Bool(true)), ("policy", text("strict"))]);
    let mut other = fixture();
    other.invoke("operation.preview", draft_args(&recipe(&[5])));
    other.layer.run_jobs();
    let commit = |f: &mut F| {
        f.invoke("operation.preview", draft_args(&recipe(&[5])));
        f.layer.run_jobs();
        f.execute()
    };
    type Change<'a> = (&'a str, Box<dyn Fn(&mut F) -> Receipt + 'a>);
    let changes: Vec<Change> = vec![
        ("state", Box::new(commit)),
        ("protection", Box::new(|f| f.invoke("protection.orbit.set", orbits.clone()))),
        ("protection", Box::new(|f| f.invoke(POLICY_ROW, policy.clone()))),
    ];
    for (what, change) in changes {
        let mut f = fixture();
        let (_, word) = f.run(TOOL, &[1, 3]);
        let receipt = change(&mut f);
        assert!(matches!(receipt.status, Status::Committed(_) | Status::Completed(_)), "{what}: {:?}", receipt.status);
        // The change replaced the revision, so the first job is over; a host that still holds its word offers it with a
        // run of the current revision and is refused for what the word stood on.
        let (job, now) = f.run(TOOL, &[1, 3]);
        let end = f.finish(job, RunWord { command: now.command, ..word });
        let error = refused(&end);
        assert_eq!(error.code, code::REVISION_CHANGED);
        assert_eq!(error.detail, format!("the {what} changed after the run started, so its result is void"));
        assert!(f.layer.preview().is_none());
    }

    let mut f = fixture();
    let (job, word) = f.run(TOOL, &[1, 3]);
    let end = f.finish(job, RunWord { profile: Profile::Research, ..word });
    assert!(refused(&end).detail.starts_with("the profile changed"), "{end:?}");
    let (job, word) = f.run(TOOL, &[1, 3]);
    let mut revision = word.revision.clone();
    revision.session = "s2".to_owned();
    let end = f.finish(job, RunWord { revision, ..word });
    assert!(refused(&end).detail.starts_with("the session changed"), "{end:?}");

    // A record that the solver writes meanwhile changes nothing that the run read.
    let (job, word) = f.run(TOOL, &[1, 3]);
    let note = json::object([
        ("payload", Value::Array(vec![Value::Int(7)])),
        ("provenance", text(&block("note", "own"))),
        ("record", text("note")),
    ]);
    let wrote = f.invoke(RECORD_ROW, note);
    assert!(matches!(wrote.status, Status::Completed(_)), "{:?}", wrote.status);
    assert!(f.finish(job, word).preview.is_ok());
}

/// The word must be of the job's own command, and the installed reader must admit its block: another class's word, a
/// block that does not read, and a session without a reader get no preview, and the job fails with the reason.
#[test]
fn only_an_admitted_word_of_the_same_command_becomes_a_preview() {
    let mut f = fixture();
    let (job, word) = f.run(TOOL, &[1, 3]);
    let end = f.finish(job, RunWord { command: "shell/9".to_owned(), ..word });
    assert_eq!(refused(&end).code, code::OUTSIDE_SOLVER_COMMAND);
    for (given, code) in
        [(block(TOOL, "imported"), code::NOT_GRANTED), ("{}".to_owned(), code::PROVENANCE_INCOMPATIBLE)]
    {
        let (job, word) = f.run(TOOL, &[1, 3]);
        let end = f.finish(job, RunWord { block: given, ..word });
        assert_eq!(refused(&end).code, code);
    }
    // A letter that is no generator.
    let (job, word) = f.run(TOOL, &[1, 3]);
    let end = f.finish(job, RunWord { letters: vec![0], ..word });
    refused(&end);
    assert!(f.layer.preview().is_none());

    // A row that keeps what its job gives: its completion would be an action of the workspace history.
    let (job, word) = f.run(NOTE, &[1, 3]);
    let before = f.written();
    let end = f.finish(job, word);
    assert_eq!((refused(&end).code, f.written()), (code::NOT_GRANTED, before));

    let mut bare = fixture_with(Profile::Solving, false);
    let (job, word) = bare.run(TOOL, &[1, 3]);
    let end = bare.finish(job, word);
    assert_eq!(refused(&end).detail, "a run's word needs the host's provenance reader (KN5.26)");
    assert!(bare.layer.preview().is_none());
}

/// A preview that the solver saw stays: the job completes with its value, and the end says that a preview is open. One
/// that no frame showed is replaced. A research session's run prepares none.
#[test]
fn a_shown_preview_is_never_replaced_by_a_run() {
    let mut f = fixture();
    f.invoke("operation.preview", draft_args(&recipe(&[5])));
    f.layer.run_jobs();
    let open = f.present();
    let (job, word) = f.run(TOOL, &[1, 3]);
    let end = f.finish(job, word);
    let error = end.preview.expect_err("the shown preview stays");
    assert_eq!((error.code, &*error.detail), (code::PREVIEW_SHOWN, &*format!("preview {open} is open")));
    assert!(matches!(end.receipt.status, Status::Completed(_)), "{:?}", end.receipt.status);
    assert_eq!(f.layer.preview().map(|p| (p.id, p.state)), Some((open, PreviewState::Presented)));

    f.execute();
    let (job, word) = f.run(TOOL, &[1, 3]);
    let first = f.finish(job, word).preview.expect("a preview");
    let (job, word) = f.run(OTHER, &[1, 3]);
    let second = f.finish(job, word).preview.expect("no frame showed the first");
    assert_eq!(f.layer.preview_state(first), Some(PreviewState::Replaced));
    assert_eq!(f.layer.preview().map(|p| p.id), Some(second));

    let mut research = fixture_with(Profile::Research, true);
    let (job, word) = research.run(TOOL, &[1, 3]);
    let end = research.finish(job, word);
    assert_eq!(end.preview.expect_err("no preview").code, code::NOT_GRANTED);
    assert!(matches!(end.receipt.status, Status::Completed(_)) && research.layer.preview().is_none());
}

/// A run that ends while the worker still computes the solver's word leaves that word: the job completes with its value,
/// and the end says that the lane is full.
#[test]
fn a_run_that_ends_beside_a_computation_leaves_the_solvers_word() {
    let mut f = fixture();
    let (job, word) = f.run(TOOL, &[1, 3]);
    let sent = f.invoke("operation.preview", draft_args(&recipe(&[5, 7, 9])));
    let mine = f.layer.take_preview_job(1).expect("the solver's word goes to the worker");
    let end = f.finish(job, word);
    assert_eq!(end.preview.expect_err("the lane is the solver's").code, code::LANE_FULL);
    assert!(matches!(end.receipt.status, Status::Completed(_)), "{:?}", end.receipt.status);
    assert!(f.layer.preview().is_none());
    assert_eq!(f.layer.computing().map(|(id, _)| Some(id)), Some(sent.job));
    let landed = f.layer.finish_preview_job(mine.run()).expect("the solver's preview");
    assert!(matches!(landed.status, Status::Completed(_)), "{:?}", landed.status);
    assert_eq!(f.layer.preview().map(|preview| Some(preview.id)), Some(sent.job));
}

/// A job that a cancel or a newer invocation of its row ended counts for nothing: its end is taken once, its word is no
/// preview, and the lane is free again.
#[test]
fn a_job_that_is_over_gives_no_preview() {
    let mut f = fixture();
    let (job, word) = f.run(TOOL, &[1, 3]);
    let cancelled = f.invoke(JOB_STOP_ROW, json::object([("job", Value::Int(job as i64))]));
    assert!(matches!(cancelled.status, Status::Completed(_)), "{:?}", cancelled.status);
    assert_eq!(f.layer.finish_run(job, Value::Null, word), None);
    assert!(f.layer.preview().is_none());

    // The newer job starts once the older one's end is taken, and that end counts once.
    let (old, word) = f.run(VIEW, &[1, 3]);
    let newer = f.invoke(VIEW, json::object([]));
    assert!(f.layer.take_program_job().is_none(), "the fenced job holds its row until its end is reported");
    assert_eq!(f.layer.finish_run(old, Value::Null, word.clone()), None);
    let job = f.layer.take_program_job().expect("the newer job");
    assert_eq!(newer.status, Status::Running(job.job));
    assert_eq!(f.layer.finish_run(old, Value::Null, word.clone()), None);
    assert!(f.layer.preview().is_none());
    let word = RunWord { command: job.command.clone(), ..word };
    assert!(f.finish(job.job, word).preview.is_ok());
}

/// Equal words of two tools are two drafts, and each preview keeps its own tool's block. A recording that captures the
/// commit stores the block with the step's word, so the step does not read as a word that the solver typed.
#[test]
fn each_preview_and_a_recorded_commit_keep_the_words_block() {
    let mut f = fixture();
    f.layer.set_recorder(Box::new(MemoryRecorder::new())).unwrap();
    let started = f.invoke(RECORDING_START_ROW, json::object([("name", text("r1"))]));
    assert!(matches!(started.status, Status::Completed(_)), "{:?}", started.status);
    let mut literals = BTreeMap::new();
    for row in [TOOL, OTHER] {
        let (job, word) = f.run(row, &[1, 3]);
        assert!(f.finish(job, word).preview.is_ok());
        let preview = f.layer.preview().unwrap();
        assert_eq!(preview.block, Some(block(row, "own")));
        literals.insert(preview.deps.draft.clone(), row);
        assert!(matches!(f.execute().status, Status::Committed(_)));
    }
    assert_eq!(literals.len(), 2, "{literals:?}");
    f.invoke("operation.preview", draft_args(&recipe(&[2])));
    f.layer.run_jobs();
    assert!(matches!(f.execute().status, Status::Committed(_)));
    f.invoke(RECORDING_STOP_ROW, json::object([("recording", text("r1"))]));
    let recording = f.layer.recording("r1").expect("the recording");
    let blocks: Vec<Option<&str>> = recording
        .steps
        .iter()
        .filter(|step| step.row == "operation.execute")
        .map(|step| step.word.as_ref()?.get("provenance")?.as_str())
        .collect();
    assert_eq!(blocks, [Some(&*block(TOOL, "own")), Some(&*block(OTHER, "own")), None]);
}

/// With no menu a session has no Jumble mode to enter, so a mode change is shown on the revision that the host gives.
#[test]
fn a_mode_change_is_named() {
    let f = fixture();
    let now = f.layer.revision().clone();
    let mut then = now.clone();
    then.mode = c600_command::layer::JUMBLE_ON_MODE;
    let stale = c600_command::run_is_stale(&then, &now).expect("another mode");
    assert_eq!(stale.detail, "the mode changed after the run started, so its result is void");
    then = now.clone();
    then.workspace += 1;
    assert_eq!(c600_command::run_is_stale(&then, &now), None);
    assert!(f.layer.table().row(JUMBLE_OFF_ROW).is_some());
}

fn commit(f: &mut F, letter: i64) {
    f.invoke("operation.preview", draft_args(&recipe(&[letter])));
    f.layer.run_jobs();
    assert!(matches!(f.execute().status, Status::Committed(_)));
}

fn lives(f: &F, job: u64) -> bool {
    f.layer.live_jobs().iter().any(|live| live.id == job)
}

/// A run that stood at its limit goes on when the solver turns or undoes (owner, 31 December 2026; OV-11). Its word stands on
/// the older revision and is refused in words, and a value completes with the revision that it read. A run that never stood
/// ends with the turn as before.
#[test]
fn a_run_that_stood_goes_on_after_a_turn_without_a_preview() {
    let mut f = fixture();
    let (stands, word) = f.run(TOOL, &[1, 3]);
    let (runs, _) = f.run(OTHER, &[1]);
    assert!(f.layer.let_stand(stands));
    commit(&mut f, 5);
    assert!(lives(&f, stands) && !lives(&f, runs));
    let hint = f.layer.undo_hint(Direction::Undo).expect("a turn to undo").to_json();
    let undone = f.invoke("session.undo", json::object([("hint", hint)]));
    assert!(matches!(undone.status, Status::Committed(_)), "{:?}", undone.status);
    assert!(lives(&f, stands));
    let before = f.written();
    let end = f.finish(stands, word);
    let error = refused(&end);
    assert_eq!(
        (error.code, &*error.detail),
        (code::REVISION_CHANGED, "the state changed after the run started, so its result is void")
    );
    assert!(f.layer.preview().is_none());
    assert_eq!(f.written(), before);

    let (reads, word) = f.run(TOOL, &[]);
    assert!(f.layer.let_stand(reads));
    commit(&mut f, 5);
    let receipt = f.layer.finish_program_job(reads, Ok(text("value"))).expect("the run lives");
    let Status::Completed(completion) = &receipt.status else { panic!("{:?}", receipt.status) };
    assert_eq!((completion.kind, &completion.revision), (CompletionKind::Query, &word.revision));
}

/// Only a job that reads or draws stands; one that writes, and one that does not run, end as before.
#[test]
fn a_job_that_writes_does_not_stand() {
    let mut f = fixture();
    let (note, _) = f.run(NOTE, &[]);
    assert!(!f.layer.let_stand(note));
    commit(&mut f, 5);
    assert!(!lives(&f, note));
    assert!(!f.layer.let_stand(note), "it runs no more");
}

/// A reset is another solve and ends a run that stands, also at the solved state, where it moves nothing; so does the
/// solver's stop.
#[test]
fn a_reset_or_a_stop_ends_a_run_that_stood() {
    for turned in [true, false] {
        let mut f = fixture();
        if turned {
            commit(&mut f, 5);
        }
        let (stands, _) = f.run(TOOL, &[]);
        assert!(f.layer.let_stand(stands));
        let receipt =
            f.invoke("session.reset", json::object([("confirm", Value::Bool(true)), ("session", text("s1"))]));
        assert!(matches!(receipt.status, Status::Committed(_) | Status::Completed(_)), "{:?}", receipt.status);
        assert!(!lives(&f, stands), "turned: {turned}");
        assert_eq!(f.layer.finish_program_job(stands, Ok(Value::Null)), None);
    }
    let mut f = fixture();
    let (stands, _) = f.run(TOOL, &[]);
    assert!(f.layer.let_stand(stands));
    f.invoke(JOB_STOP_ROW, json::object([("job", Value::Int(stands as i64))]));
    assert!(!lives(&f, stands));
}
