//! Boundary tests for `c600-command`'s document/log import path (`file.log.import`):
//! - 256 vs 257 steps from genesis and after a nonempty current history (plus a >256-step current history);
//! - 100,000 vs 100,001 letters of a word (and 0 letters);
//! - 3,000,000 vs 3,000,001 combined primitives (from genesis and after a history);
//! - jumbling / foreign model identity refusal and missing-native-profile refusal.
//! Every refusal verifies that state, revision, journal, recovery checkpoint and playback state are unchanged.
//!
//! And of `file.session.backup` (K2 P9), what must never happen:
//! 1. Two operations have one destination, or a backup is refused by its own reservation, or a destination comes from a
//!    path in an argument ([`a_backup_has_the_one_destination_that_was_granted`]).
//! 2. What a backup is said to hold is of two moments, or an edit after its admission passes for saved, also when an undo
//!    came back to the same state ([`a_backup_names_the_one_moment_of_its_admission`]).
//! 3. A stop and a publication both win or neither does, a published file is called cancelled, or an uncertain end is told
//!    as a certain one or tried again ([`a_backup_is_stopped_or_published_and_told_once`]).
//! 4. Another session, a run, a folder that is not open, a recovery or a busy lane is admitted, or a refusal changes
//!    anything ([`a_backup_that_is_refused_changes_nothing`]).

use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};
use std::time::{Duration, Instant};

use c600_command::{
    code, draft_args, BackupEnd, Caller, CancelReason, CheckedFile, CommandLayer, CompletionKind, Direction,
    DocumentKind, Documents, Error, Fate, HeadlessFrames, ImportPlan, Invocation, JobEnd, LogFormat, MemoryStore,
    Receipt, Reserved, Secret, Shell, SolveMoment, Status, Table, TextsMoment, BACKUP_ROW, LOG_CHECK_ROW,
    LOG_EXPORT_ROW, LOG_IMPORT_ROW, WHOLE_SESSION,
};
use c600_kernel::json::{self, Value};
use c600_kernel::{Derivation, Kernel};

const SECRET: [u8; 32] = [13; 32];
const SHA: &str = "1111111111111111111111111111111111111111111111111111111111111111";
const BRANCH_PATH_UNPROVED: &str = "KN4:input.branch_path_unproved";

fn kernel() -> Arc<Kernel> {
    static KERNEL: OnceLock<Arc<Kernel>> = OnceLock::new();
    KERNEL
        .get_or_init(|| {
            let assets = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..").join("assets");
            Arc::new(Kernel::load(&assets).unwrap_or_else(|e| panic!("assets load failed: {e}")))
        })
        .clone()
}

fn text(value: &str) -> Value {
    Value::String(value.to_owned())
}

fn word_step(moves: Vec<i64>) -> Value {
    json::object([("kind", text("word")), ("moves", Value::Array(moves.into_iter().map(Value::Int).collect()))])
}

fn star_step(orbit: i64, node: i64, sign: i64) -> Value {
    json::object([
        ("kind", text("star")),
        ("orbit", Value::Int(orbit)),
        ("node", Value::Int(node)),
        ("sign", Value::Int(sign)),
    ])
}

fn derive_digest(steps: &Value) -> String {
    let k = kernel();
    let recipe = k.recipe(steps).unwrap();
    match k.derive(&k.solved(), &recipe, &k.protected_set(&[]).unwrap()).unwrap() {
        Derivation::Derived(d) => d.state.digest().to_owned(),
        Derivation::Refused(r) => panic!("unexpected refusal: {r:?}"),
    }
}

/// Builds a compact step array of exact primitive length using orbit-34 stars plus at most one small word step.
fn exact_primitives_steps(target: usize) -> Vec<Value> {
    let k = kernel();
    let one_star = star_step(34, 0, 1);
    let star_len = k.recipe(&Value::Array(vec![one_star.clone()])).unwrap().primitive_count();
    let count = target / star_len;
    let rem = target % star_len;
    let mut steps = vec![one_star; count];
    if rem > 0 {
        let moves = (0..rem).map(|i| if i % 2 == 0 { 1 } else { -1 }).collect();
        steps.push(word_step(moves));
    }
    steps
}

#[derive(Default)]
struct State {
    plan: Option<ImportPlan>,
    checkpoints: usize,
    check_error: Option<Error>,
    export_error: Option<Error>,
    backups: Shelf,
}

/// The folder `shelf` that the solver opened, for the backups of [`FakeDocs`].
#[derive(Default)]
struct Shelf {
    files: BTreeMap<String, String>,
    owned: BTreeSet<String>,
    /// What a backup asked of the service, in order.
    asked: Vec<String>,
    texts: Option<TextsMoment>,
    /// The writer waits for a word before it asks for the decision, and for another before it writes. It says so.
    turn: Option<(Receiver<()>, Sender<&'static str>)>,
    how: How,
}

/// How the writer ends once it may write.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum How {
    #[default]
    Published,
    Uncertain,
    Unknown,
    NotPublished,
    Breaks,
    BreaksEarly,
}

/// What an admitted backup owns: its destination, until it goes.
struct Owned(FakeDocs, String);

impl Drop for Owned {
    fn drop(&mut self) {
        assert!(self.0.lock().backups.owned.remove(&self.1), "it was given back before");
    }
}

#[derive(Clone, Default)]
struct FakeDocs(Arc<Mutex<State>>);

impl FakeDocs {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn set_plan(&self, model: String, line: Value, state: String) {
        self.lock().plan = Some(ImportPlan {
            checked: CheckedFile { file: "in.c600log".into(), sha256: SHA.into() },
            model,
            start: kernel().solved().digest().to_owned(),
            line,
            state,
            preferences: None,
            left_out: Default::default(),
        });
    }

    fn checkpoints(&self) -> usize {
        self.lock().checkpoints
    }
}

impl Documents for FakeDocs {
    fn create(&mut self, _kind: DocumentKind) -> Result<Value, Error> {
        Ok(json::object([]))
    }
    fn open(&mut self, _file: &str) -> Result<Value, Error> {
        Ok(json::object([]))
    }
    fn save(&mut self, _document: &str) -> Result<Value, Error> {
        Ok(json::object([]))
    }
    fn save_as(&mut self, _document: &str, _destination: &str) -> Result<Value, Error> {
        Ok(json::object([]))
    }
    fn compile(&mut self, _document: &str) -> Result<Value, Error> {
        Ok(json::object([]))
    }
    fn close(&mut self, _document: &str, _discard: bool) -> Result<Value, Error> {
        Ok(json::object([]))
    }
    fn check(&mut self, _file: &str) -> Result<Value, Error> {
        if let Some(err) = self.lock().check_error.clone() {
            return Err(err);
        }
        Ok(json::object([("passed", Value::Bool(true)), ("sha256", text(SHA))]))
    }
    fn export(&mut self, _format: LogFormat, _destination: &str) -> Result<Value, Error> {
        if let Some(err) = self.lock().export_error.clone() {
            return Err(err);
        }
        Ok(json::object([("file", text("out"))]))
    }
    fn reserve(&mut self, format: LogFormat, destination: &str) -> Result<Reserved, Error> {
        Ok(Reserved::new((format, destination.to_owned())))
    }
    fn export_reserved(&mut self, reserved: &Reserved) -> Result<Value, Error> {
        let kept = |held: &(LogFormat, String)| held.clone();
        let (format, destination) = reserved.inspect(kept).expect("this stand-in made it");
        self.export(format, &destination)
    }
    fn import_plan(&mut self, checked: &CheckedFile) -> Result<ImportPlan, Error> {
        match self.lock().plan.clone() {
            Some(plan) if plan.checked == *checked => Ok(plan),
            _ => Err(Error::new(code::RESULT_GONE, "no checked plan")),
        }
    }
    fn checkpoint(&mut self) -> Result<String, Error> {
        let mut s = self.lock();
        s.checkpoints += 1;
        Ok(format!("live.checkpoint-{}.c600log", s.checkpoints))
    }
    fn exit(&mut self) -> Result<Value, Error> {
        Ok(json::object([]))
    }
    fn backup_ready(&self) -> Result<(), Error> {
        self.backup_moment().map(|_| ())
    }
    fn backup_moment(&self) -> Result<TextsMoment, Error> {
        self.lock().backups.texts.clone().ok_or_else(|| Error::new(code::ROW_NOT_BUILT, "no workspace is open"))
    }
    fn reserve_backup(&mut self, solve: &SolveMoment, destination: &str) -> Result<(TextsMoment, Reserved), Error> {
        let texts = self.backup_moment()?;
        let mut state = self.lock();
        state.backups.asked.push(format!("reserve {destination} at {}", solve.order));
        if !destination.starts_with("shelf/") {
            return Err(Error::new(code::NOT_GRANTED, "its folder is not open"));
        }
        if !state.backups.owned.insert(destination.to_owned()) {
            return Err(Error::new(code::LANE_FULL, "another has the file"));
        }
        drop(state);
        Ok((texts, Reserved::new(Owned(self.clone(), destination.to_owned()))))
    }
    fn backup_reserved(
        &mut self,
        reserved: &Reserved,
        stop: &AtomicBool,
        decide: &mut dyn FnMut() -> bool,
    ) -> BackupEnd {
        self.lock().backups.asked.push("write".to_owned());
        let stopped = || BackupEnd::NotPublished(Error::new(code::BY_USER, "the backup was stopped"));
        let Some(owned) = reserved.take().and_then(|owned| owned.downcast::<Owned>().ok()) else { return stopped() };
        let (go, said) = self.lock().backups.turn.take().expect("the test gives the words");
        said.send("works").unwrap();
        let _ = go.recv();
        assert_ne!(self.lock().backups.how, How::BreaksEarly, "the service broke");
        let first = decide();
        assert_eq!(first, !stop.load(Ordering::SeqCst), "the flag of a stopped job is set");
        said.send(if first { "names" } else { "stopped" }).unwrap();
        if first {
            let _ = go.recv();
        }
        let how = self.lock().backups.how;
        self.lock().backups.turn = Some((go, said));
        if !first {
            return stopped();
        }
        let uncertain = || Error::new(code::COMMIT_FATE, "look at the file before another try");
        let manifest = json::object([("actions", text("2"))]);
        if matches!(how, How::Published | How::Uncertain) {
            self.lock().backups.files.insert(owned.1.clone(), "a backup".to_owned());
        }
        match how {
            How::Published => BackupEnd::Published(manifest),
            How::Uncertain => BackupEnd::Uncertain(manifest, uncertain()),
            How::Unknown => BackupEnd::Unknown(uncertain()),
            How::NotPublished => BackupEnd::NotPublished(Error::new(code::PERSISTENCE_FORMAT, "the disk refused")),
            How::Breaks | How::BreaksEarly => panic!("the service broke"),
        }
    }
}

struct Harness {
    layer: CommandLayer<MemoryStore>,
    shell: Shell,
    frames: HeadlessFrames,
    docs: FakeDocs,
}

impl Harness {
    fn new() -> Self {
        let k = kernel();
        let store = MemoryStore::default();
        let mut layer = CommandLayer::new(
            k.clone(),
            Table::h08(),
            Secret::fixed(SECRET),
            store,
            "cmd-limits",
            k.solved(),
            k.protected_set(&[]).unwrap(),
        );
        let docs = FakeDocs::default();
        layer.set_documents(Box::new(docs.clone()));
        Self { layer, shell: Shell::new(Secret::fixed(SECRET), "shell"), frames: HeadlessFrames::new(), docs }
    }

    fn commit_recipe(&mut self, recipe: &Value) {
        let receipt = self.shell.invoke(&mut self.layer, "operation.preview", draft_args(recipe)).unwrap();
        let Status::Running(id) = receipt.status else { panic!("preview refused: {:?}", receipt.status) };
        assert_eq!(self.layer.run_jobs(), 1);
        self.frames.present(&mut self.shell, &mut self.layer, id).unwrap();
        let exec = self
            .shell
            .invoke(&mut self.layer, "operation.execute", json::object([("preview", Value::Int(id as i64))]))
            .unwrap();
        assert!(matches!(exec.status, Status::Committed(_)), "{:?}", exec.status);
    }

    fn import(&mut self) -> Receipt {
        self.shell
            .invoke(
                &mut self.layer,
                LOG_IMPORT_ROW,
                json::object([
                    ("checked", json::object([("file", text("in.c600log")), ("sha256", text(SHA))])),
                    ("confirm", Value::Bool(true)),
                ]),
            )
            .unwrap()
    }

    fn snapshot_state(&self) -> (String, c600_command::Revision, usize, usize, Option<String>) {
        (
            self.layer.snapshot().digest().to_owned(),
            self.layer.revision().clone(),
            self.layer.store().log.len(),
            self.docs.checkpoints(),
            self.layer.import_checkpoint().map(str::to_owned),
        )
    }
}

#[test]
fn import_256_and_257_steps_from_genesis_leaves_session_unchanged_on_refusal() {
    let k = kernel();
    let mut h = Harness::new();
    let before = h.snapshot_state();

    // 257 steps from genesis -> refused, nothing changed, no checkpoint written
    let steps_257 = Value::Array((0..257).map(|i| word_step(vec![if i % 2 == 0 { 1 } else { -1 }])).collect());
    h.docs.set_plan(k.identity().model_id, steps_257, k.solved().digest().to_owned());
    let r = h.import();
    assert_eq!(r.status.code(), Some(c600_kernel::codes::RECIPE_SHAPE));
    assert_eq!(h.snapshot_state(), before);

    // 0 steps from genesis -> refused, nothing changed
    h.docs.set_plan(k.identity().model_id, Value::Array(vec![]), k.solved().digest().to_owned());
    let r0 = h.import();
    assert_eq!(r0.status.code(), Some(c600_kernel::codes::RECIPE_SHAPE));
    assert_eq!(h.snapshot_state(), before);

    // 256 steps from genesis -> commits cleanly
    let steps_256 = Value::Array((0..256).map(|i| word_step(vec![if i % 2 == 0 { 1 } else { 2 }])).collect());
    let target = derive_digest(&steps_256);
    h.docs.set_plan(k.identity().model_id, steps_256, target.clone());
    let ok = h.import();
    assert!(matches!(ok.status, Status::Committed(_)), "{:?}", ok.status);
    assert_eq!(h.layer.snapshot().digest(), target);
    assert_eq!(h.docs.checkpoints(), 1);
}

#[test]
fn import_256_and_257_combined_steps_after_nonempty_history() {
    let k = kernel();
    let mut h = Harness::new();
    // 5 commits in current history => return path has 5 steps.
    for i in 0..5 {
        h.commit_recipe(&Value::Array(vec![word_step(vec![if i % 2 == 0 { 3 } else { 4 }])]));
    }
    let before = h.snapshot_state();

    // 5 return + 252 import = 257 steps -> refused, session unchanged, no checkpoint
    let steps_252 = Value::Array((0..252).map(|i| word_step(vec![if i % 2 == 0 { 1 } else { -1 }])).collect());
    h.docs.set_plan(k.identity().model_id, steps_252, k.solved().digest().to_owned());
    let r = h.import();
    assert_eq!(r.status.code(), Some(c600_kernel::codes::RECIPE_SHAPE));
    assert_eq!(h.snapshot_state(), before);

    // 5 return + 251 import = 256 steps -> commits cleanly
    let steps_251 = Value::Array((0..251).map(|i| word_step(vec![if i % 2 == 0 { 1 } else { 2 }])).collect());
    let target = derive_digest(&steps_251);
    h.docs.set_plan(k.identity().model_id, steps_251, target.clone());
    let ok = h.import();
    assert!(matches!(ok.status, Status::Committed(_)), "{:?}", ok.status);
    assert_eq!(h.layer.snapshot().digest(), target);
    assert_eq!(h.docs.checkpoints(), 1);
}

#[test]
fn import_refuses_when_current_return_path_alone_exceeds_256_steps() {
    let k = kernel();
    let mut h = Harness::new();
    // 257 single-step commits in current session -> self.path(0) exceeds 256 steps.
    for i in 0..257 {
        h.commit_recipe(&Value::Array(vec![word_step(vec![if i % 2 == 0 { 1 } else { -1 }])]));
    }
    let before = h.snapshot_state();

    let one_step = Value::Array(vec![word_step(vec![5])]);
    let target = derive_digest(&one_step);
    h.docs.set_plan(k.identity().model_id, one_step, target);
    let r = h.import();
    assert_eq!(r.status.code(), Some(BRANCH_PATH_UNPROVED));
    assert_eq!(h.snapshot_state(), before);
}

#[test]
fn import_word_length_100000_passes_and_100001_refuses_unchanged() {
    let k = kernel();
    let mut h = Harness::new();
    let before = h.snapshot_state();

    // 100,001 letters -> refused, nothing changed
    let over_word: Vec<i64> = (0..100_001).map(|i| if i % 2 == 0 { 1 } else { -1 }).collect();
    h.docs.set_plan(k.identity().model_id, Value::Array(vec![word_step(over_word)]), k.solved().digest().to_owned());
    let r = h.import();
    assert_eq!(r.status.code(), Some(c600_kernel::codes::RECIPE_SHAPE));
    assert_eq!(h.snapshot_state(), before);

    // 100,000 letters -> commits cleanly
    let exact_word: Vec<i64> = (0..100_000).map(|i| if i % 2 == 0 { 1 } else { -1 }).collect();
    let exact_line = Value::Array(vec![word_step(exact_word)]);
    h.docs.set_plan(k.identity().model_id, exact_line, k.solved().digest().to_owned());
    let ok = h.import();
    assert!(matches!(ok.status, Status::Committed(_)), "{:?}", ok.status);
    assert_eq!(h.layer.snapshot().digest(), k.solved().digest());
    assert_eq!(h.docs.checkpoints(), 1);
}

#[test]
fn import_primitives_3000000_passes_and_3000001_refuses_from_genesis_and_after_history() {
    let k = kernel();

    // From genesis: 3,000,001 refuses; 3,000,000 commits.
    let mut h = Harness::new();
    let before = h.snapshot_state();
    let over = Value::Array(exact_primitives_steps(3_000_001));
    h.docs.set_plan(k.identity().model_id, over, k.solved().digest().to_owned());
    let r = h.import();
    assert_eq!(r.status.code(), Some(c600_kernel::codes::PRIMITIVE_CEILING));
    assert_eq!(h.snapshot_state(), before);

    let exact = Value::Array(exact_primitives_steps(3_000_000));
    let target = derive_digest(&exact);
    h.docs.set_plan(k.identity().model_id, exact, target.clone());
    let ok = h.import();
    assert!(matches!(ok.status, Status::Committed(_)), "{:?}", ok.status);
    assert_eq!(h.layer.snapshot().digest(), target);

    // After a 10-primitive history: 2,999,991 import (= 3,000,001 combined) refuses; 2,999,990 (= 3,000,000) commits.
    let mut h2 = Harness::new();
    h2.commit_recipe(&Value::Array(vec![word_step(vec![1, 2, 3, 4, 5, 6, 7, 8, 9, 10])]));
    let before2 = h2.snapshot_state();

    let over2 = Value::Array(exact_primitives_steps(2_999_991));
    h2.docs.set_plan(k.identity().model_id, over2, k.solved().digest().to_owned());
    let r2 = h2.import();
    assert_eq!(r2.status.code(), Some(c600_kernel::codes::PRIMITIVE_CEILING));
    assert_eq!(h2.snapshot_state(), before2);

    let exact2 = Value::Array(exact_primitives_steps(2_999_990));
    let target2 = derive_digest(&exact2);
    h2.docs.set_plan(k.identity().model_id, exact2, target2.clone());
    let ok2 = h2.import();
    assert!(matches!(ok2.status, Status::Committed(_)), "{:?}", ok2.status);
    assert_eq!(h2.layer.snapshot().digest(), target2);
}

#[test]
fn import_refuses_jumbling_model_identity_and_missing_native_profile_unchanged() {
    let k = kernel();
    let mut h = Harness::new();
    h.commit_recipe(&Value::Array(vec![word_step(vec![1])]));
    let before = h.snapshot_state();

    // Jumbling / foreign model identity refused before checkpoint or commit
    h.docs.set_plan("600-cell-jumbling".into(), Value::Array(vec![word_step(vec![2])]), k.solved().digest().to_owned());
    let r = h.import();
    assert_eq!(r.status.code(), Some(c600_kernel::codes::IDENTITY_MISMATCH));
    assert_eq!(h.snapshot_state(), before);

    // Missing native profile for .log check/export settles job as Failed(ROW_NOT_BUILT), session unchanged
    h.docs.lock().check_error = Some(Error::new(code::ROW_NOT_BUILT, "an MPUlt log needs the host's native profile"));
    let started = h.shell.invoke(&mut h.layer, LOG_CHECK_ROW, json::object([("file", text("solve.log"))])).unwrap();
    assert!(matches!(started.status, Status::Running(_)));
    assert_eq!(h.layer.run_jobs(), 1);
    let outcome = h.layer.kernel_outcome(&Caller::Shell, &started.command, &started.request);
    assert_eq!(outcome.status.code(), Some(code::ROW_NOT_BUILT));
    assert_eq!(h.snapshot_state(), before);

    h.docs.lock().export_error =
        Some(Error::new(code::ROW_NOT_BUILT, "an MPUlt export needs the host's native profile"));
    let started_exp = h
        .shell
        .invoke(
            &mut h.layer,
            LOG_EXPORT_ROW,
            json::object([
                ("destination", text("out.log")),
                ("format", text(LogFormat::Mpult.name())),
                ("history", text(WHOLE_SESSION)),
            ]),
        )
        .unwrap();
    assert!(matches!(started_exp.status, Status::Running(_)));
    assert_eq!(h.layer.run_jobs(), 1);
    let outcome_exp = h.layer.kernel_outcome(&Caller::Shell, &started_exp.command, &started_exp.request);
    assert_eq!(outcome_exp.status.code(), Some(code::ROW_NOT_BUILT));
    assert_eq!(h.snapshot_state(), before);
}

// ----- file.session.backup (K2 P9) -----

/// A session whose service makes backups on a worker, with the words that let the writer go on.
struct Backups {
    h: Harness,
    go: Sender<()>,
    said: Receiver<&'static str>,
}

fn backups(how: How) -> Backups {
    let mut h = Harness::new();
    let ((go, word), (says, said)) = (channel(), channel());
    let texts = TextsMoment { journal: "j0".to_owned(), workspace: Some(SHA.to_owned()), documents: 7 };
    h.docs.lock().backups = Shelf { texts: Some(texts), turn: Some((word, says)), how, ..Shelf::default() };
    h.layer.set_document_worker(Box::new(h.docs.clone()), Arc::new(JobEnd::default()));
    Backups { h, go, said }
}

fn backup_args(session: &str, destination: &str) -> Value {
    json::object([("session", text(session)), ("destination", text(destination))])
}

impl Backups {
    fn press(&mut self, row: &str, args: Value) -> Receipt {
        self.h.shell.invoke(&mut self.h.layer, row, args).unwrap()
    }

    fn ask(&mut self) -> Receipt {
        self.press(BACKUP_ROW, backup_args("cmd-limits", "shelf/a.zip"))
    }

    /// Admits a backup, and its job.
    fn admit(&mut self) -> (Receipt, u64) {
        let receipt = self.ask();
        let Status::Running(job) = receipt.status else { panic!("{:?}", receipt.status) };
        (receipt, job)
    }

    /// Lets the worker begin and waits until it does what `word` says.
    fn until(&mut self, word: &str) {
        self.h.layer.run_jobs();
        assert_eq!(self.said.recv_timeout(Duration::from_secs(300)).unwrap(), word);
    }

    fn outcome(&mut self, started: &Receipt) -> Status {
        self.h.layer.kernel_outcome(&Caller::Shell, &started.command, &started.request).status
    }

    fn settled(&mut self, started: &Receipt) -> Status {
        let end = Instant::now() + Duration::from_secs(300);
        loop {
            self.h.layer.run_jobs();
            let status = self.outcome(started);
            if !matches!(status, Status::Running(_)) {
                return status;
            }
            assert!(Instant::now() < end, "the backup does not end");
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    /// One backup from its admission to its end, without a stop.
    fn whole(&mut self) -> (u64, Status) {
        let (started, job) = self.admit();
        self.until("works");
        self.go.send(()).unwrap();
        self.until("names");
        self.go.send(()).unwrap();
        (job, self.settled(&started))
    }

    fn stop(&mut self, job: u64) -> Status {
        self.press("job.stop", json::object([("job", Value::Int(job as i64))])).status
    }

    fn turn(&mut self, letters: Vec<i64>) {
        self.h.commit_recipe(&Value::Array(vec![word_step(letters)]));
    }

    fn history(&mut self, row: &str) {
        let direction = if row.ends_with(".undo") { Direction::Undo } else { Direction::Redo };
        let layer = &self.h.layer;
        let hint = if row.starts_with("desk") { layer.desk_hint(direction) } else { layer.undo_hint(direction) };
        let hint = hint.unwrap().to_json();
        let status = self.press(row, json::object([("hint", hint), ("confirm", Value::Bool(true))])).status;
        assert!(matches!(status, Status::Committed(_) | Status::Completed(_)), "{status:?}");
    }

    fn protect(&mut self) {
        let status = self.press("protection.orbit.set", json::object([("orbits", Value::Array(vec![Value::Int(1)]))]));
        assert!(matches!(status.status, Status::Completed(_)), "{:?}", status.status);
    }

    /// Lets the lock go, which no undo does (ADR-D01.14).
    fn release(&mut self) {
        let args = json::object([("confirm", Value::Bool(true)), ("orbits", Value::Array(vec![]))]);
        let status = self.press("protection.orbit.set", args).status;
        assert!(matches!(status, Status::Completed(_)), "{status:?}");
    }

    /// A step of the draft, which stands in the history of the desk.
    fn draft(&mut self) {
        let word = json::object([("text", text("word[2]"))]);
        let status = self.press("operation.phase.edit", json::object([("phase", text("Core")), ("word", word)])).status;
        assert!(matches!(status, Status::Completed(_)), "{status:?}");
    }

    fn owned(&self) -> Vec<String> {
        self.h.docs.lock().backups.owned.iter().cloned().collect()
    }

    fn asked(&self) -> Vec<String> {
        self.h.docs.lock().backups.asked.clone()
    }

    fn files(&self) -> Vec<String> {
        self.h.docs.lock().backups.files.keys().cloned().collect()
    }
}

/// Never 1.
#[test]
fn a_backup_has_the_one_destination_that_was_granted() {
    let mut b = backups(How::Published);
    for path in [
        "a.zip",
        "/a.zip",
        "C:/a.zip",
        "C:a.zip",
        "shelf:a/b.zip",
        "C:\\a.zip",
        "\\\\host\\a.zip",
        "//host/a.zip",
        "shelf\\a.zip",
        "shelf/../a.zip",
        "../shelf/a.zip",
        "shelf/./a.zip",
        "shelf//a.zip",
        "shelf/",
        "shelf/a\0.zip",
    ] {
        let status = b.press(BACKUP_ROW, backup_args("cmd-limits", path)).status;
        assert_eq!(status.code(), Some(code::ARGUMENT_FORM), "{path:?}: {status:?}");
        assert!(b.asked().is_empty(), "{path:?} reached the service");
    }
    let (job, status) = b.whole();
    assert!(matches!(status, Status::Completed(_)), "{status:?}");
    assert_eq!(b.asked(), ["reserve shelf/a.zip at 0", "write"], "it is taken once, before the work");
    assert_eq!((b.files(), b.owned()), (vec!["shelf/a.zip".to_owned()], vec![]));
    let result = b.h.layer.backup_result(job).unwrap();
    assert_eq!(result.get("file"), Some(&text("shelf/a.zip")));

    // It is owned while the job lives, and by nobody after any end.
    for (how, stopped) in [
        (How::Published, None),
        (How::Published, Some("waits")),
        (How::Published, Some("works")),
        (How::Uncertain, None),
        (How::Unknown, None),
        (How::NotPublished, None),
        (How::Breaks, None),
    ] {
        let mut b = backups(how);
        let (started, job) = b.admit();
        assert_eq!(b.owned(), ["shelf/a.zip"], "{how:?}, {stopped:?}");
        if stopped != Some("waits") {
            b.until("works");
        }
        if stopped.is_some() {
            assert!(matches!(b.stop(job), Status::Completed(_)));
            let _ = b.go.send(());
        } else {
            b.go.send(()).unwrap();
            b.until("names");
            assert_eq!(b.owned(), ["shelf/a.zip"], "{how:?}");
            b.go.send(()).unwrap();
        }
        b.settled(&started);
        let end = Instant::now() + Duration::from_secs(300);
        while !b.owned().is_empty() {
            assert!(Instant::now() < end, "{how:?}, {stopped:?}: the destination is not given back");
            std::thread::sleep(Duration::from_millis(1));
        }
    }
}

/// Never 2.
#[test]
fn a_backup_names_the_one_moment_of_its_admission() {
    let mut b = backups(How::Published);
    b.turn(vec![3]);
    b.turn(vec![5]);
    b.history("session.undo");
    b.protect();
    b.draft();
    let at = b.h.layer.position();
    let (started, job) = b.admit();
    b.until("works");

    // The solver goes on: the document is typed in, and the solve comes back to the same state by an undo and a redo.
    b.h.docs.lock().backups.texts.as_mut().unwrap().documents += 1;
    b.history("desk.undo");
    b.history("desk.redo");
    let now = b.h.layer.position();
    assert_eq!((now.revision.digest.clone(), now.moves, now.desk), (at.revision.digest.clone(), at.moves, at.desk));
    b.go.send(()).unwrap();
    b.until("names");
    b.go.send(()).unwrap();
    let status = b.settled(&started);
    let Status::Completed(completion) = &status else { panic!("{status:?}") };
    assert_eq!(completion.kind, CompletionKind::File);
    let result = b.h.layer.document_result(&completion.result.as_ref().unwrap().digest).unwrap().clone();
    assert_eq!(b.h.layer.backup_result(job), Some(&result));
    let basis = result.get("basis").unwrap();
    let number = |n: u64| Value::Int(n as i64);
    for (field, value) in [
        ("revision", at.revision.to_json()),
        ("order", number(at.order)),
        ("journal", text("j0")),
        ("workspace", text(SHA)),
        ("documents", number(7)),
        ("protected", Value::Array(vec![number(1)])),
        ("policy", text("net")),
        ("menu", Value::Null),
    ] {
        assert_eq!(basis.get(field), Some(&value), "{field}");
    }
    let cursor = basis.get("moves").unwrap();
    assert_eq!((cursor.get("undo"), cursor.get("redo")), (Some(&number(at.moves.undo)), Some(&number(at.moves.redo))));
    assert_eq!((at.desk.undo, basis.get("desk").unwrap().get("undo")), (1, Some(&number(1))));
    assert_eq!(basis.get("layout").unwrap().get("undo"), Some(&number(at.layout.undo)));
    assert!(!b.h.layer.backup_is_current(job), "what came after the admission is not in the backup");

    // A backup that nothing followed holds the present. Each change ends that, and the undo of it does not bring it back.
    b.release();
    type Change = fn(&mut Backups);
    let changes: [(&str, Change); 7] = [
        ("a move", |b| b.turn(vec![9])),
        ("a move and its undo", |b| {
            let before = b.h.layer.revision().digest.clone();
            b.turn(vec![9]);
            b.history("session.undo");
            assert_eq!(b.h.layer.revision().digest, before);
        }),
        ("a document", |b| b.h.docs.lock().backups.texts.as_mut().unwrap().documents += 1),
        ("the workspace", |b| b.h.docs.lock().backups.texts.as_mut().unwrap().workspace = None),
        ("a recording, which takes no order", |b| {
            b.h.docs.lock().backups.texts.as_mut().unwrap().journal = "j1".into()
        }),
        ("a protection", Backups::protect),
        ("an action that may be durable", |b| {
            b.h.layer.store_mut().inject.push_back(Fate::Unknown);
            let args = json::object([("orbits", Value::Array(vec![Value::Int(1), Value::Int(2)]))]);
            assert_eq!(b.press("protection.orbit.set", args).status, Status::UnknownOutcome);
        }),
    ];
    for (name, change) in changes {
        let (job, status) = b.whole();
        assert!(matches!(status, Status::Completed(_)), "{name}: {status:?}");
        assert!(b.h.layer.backup_is_current(job), "{name}: nothing came after it");
        change(&mut b);
        assert!(!b.h.layer.backup_is_current(job), "{name} came after it");
    }
}

/// Never 3.
#[test]
fn a_backup_is_stopped_or_published_and_told_once() {
    // A stop before the decision wins, and nothing is written.
    for early in [true, false] {
        let mut b = backups(How::Published);
        let (started, job) = b.admit();
        if !early {
            b.until("works");
        }
        assert!(matches!(b.stop(job), Status::Completed(_)), "early: {early}");
        assert_eq!(b.outcome(&started), Status::Cancelled(CancelReason::ByUser));
        assert_eq!(b.stop(job).code(), Some(code::ROW_NOT_BUILT), "the second stop finds no job");
        if !early {
            b.go.send(()).unwrap();
            b.until("stopped");
        }
        assert_eq!(b.settled(&started), Status::Cancelled(CancelReason::ByUser));
        assert_eq!((b.files(), b.h.layer.backup_result(job)), (vec![], None));
        assert!(!b.h.layer.backup_is_current(job));
    }
    // One that broke before the decision wrote nothing, and that is certain.
    let mut b = backups(How::BreaksEarly);
    let (started, job) = b.admit();
    b.until("works");
    b.go.send(()).unwrap();
    assert_eq!(b.settled(&started).code(), Some(code::ENGINE_LOST));
    assert_eq!((b.files(), b.h.layer.backup_result(job)), (vec![], None));
    // After the decision a stop is too late, whatever comes of the write, and says so.
    for how in [How::Published, How::Uncertain, How::Unknown, How::NotPublished, How::Breaks] {
        let mut b = backups(how);
        let (started, job) = b.admit();
        b.until("works");
        b.go.send(()).unwrap();
        b.until("names");
        let Status::Refused(late) = b.stop(job) else { panic!("{how:?}: the stop won too") };
        assert!(late.detail.contains("too late"), "{}", late.detail);
        assert!(matches!(b.outcome(&started), Status::Running(_)));
        b.go.send(()).unwrap();
        let status = b.settled(&started);
        let result = b.h.layer.backup_result(job).cloned();
        let field = |name: &str| result.as_ref().and_then(|result| result.get(name)).cloned();
        match how {
            How::Published => {
                assert!(matches!(status, Status::Completed(_)), "{status:?}");
                assert_eq!((field("publication"), field("problem")), (Some(text("published")), Some(Value::Null)));
            }
            How::Uncertain => {
                assert!(matches!(status, Status::Completed(_)), "{status:?}");
                assert_eq!(field("publication"), Some(text("uncertain")));
                assert_eq!(field("problem").unwrap().get("code"), Some(&text(code::COMMIT_FATE)));
            }
            // One that broke once it might write may have written.
            How::Unknown | How::Breaks | How::BreaksEarly => {
                assert_eq!(status, Status::UnknownOutcome, "{how:?}");
                assert_eq!(field("publication"), Some(text("unknown")));
                assert_eq!(field("file"), Some(text("shelf/a.zip")));
            }
            How::NotPublished => assert_eq!((status.code(), &result), (Some(code::PERSISTENCE_FORMAT), &None)),
        }
        assert_eq!(b.h.layer.backup_is_current(job), how == How::Published, "{how:?}: only a certain one counts");
        // It is told once and is not tried again, also when its command is sent again.
        for _ in 0..3 {
            b.h.layer.run_jobs();
        }
        let again = b.h.layer.outcome(&started.command, &started.request).unwrap();
        assert_eq!((again.status, again.job), (status, Some(job)), "{how:?}");
        assert_eq!(b.asked().iter().filter(|asked| *asked == "write").count(), 1, "{how:?}");
    }
    // The end of the session takes the worker's word: what already writes has an unknown outcome until it tells.
    for how in [How::Published, How::Unknown] {
        let mut b = backups(how);
        let (started, job) = b.admit();
        b.until("works");
        b.go.send(()).unwrap();
        b.until("names");
        b.h.layer.end_document_jobs();
        assert_eq!(b.outcome(&started), Status::UnknownOutcome);
        b.go.send(()).unwrap();
        let end = Instant::now() + Duration::from_secs(300);
        while b.h.layer.backup_result(job).is_none() {
            assert!(Instant::now() < end, "{how:?}: the late end is lost");
            b.h.layer.run_jobs();
            std::thread::sleep(Duration::from_millis(1));
        }
        let told = matches!(b.outcome(&started), Status::Completed(_));
        assert_eq!(told, how == How::Published, "{how:?}");
    }
}

/// Never 4.
#[test]
fn a_backup_that_is_refused_changes_nothing() {
    type Make = fn(&mut Backups);
    let nothing: Make = |_| ();
    let cases: [(&str, Make, &str, &str, &str); 9] = [
        ("another session", nothing, "another", "shelf/a.zip", code::UNKNOWN_SESSION),
        ("no session", nothing, "", "shelf/a.zip", code::UNKNOWN_SESSION),
        ("a folder that is not open", nothing, "cmd-limits", "other/a.zip", code::NOT_GRANTED),
        (
            "a file that another has",
            |b| assert!(b.h.docs.lock().backups.owned.insert("shelf/a.zip".to_owned())),
            "cmd-limits",
            "shelf/a.zip",
            code::LANE_FULL,
        ),
        (
            "a recovery",
            |b| {
                b.h.layer.store_mut().inject.push_back(Fate::Unknown);
                let orbits = json::object([("orbits", Value::Array(vec![Value::Int(1)]))]);
                assert_eq!(b.press("protection.orbit.set", orbits).status, Status::UnknownOutcome);
            },
            "cmd-limits",
            "shelf/a.zip",
            code::READ_ONLY_RECOVERY,
        ),
        (
            "a busy lane",
            |b| {
                let args = json::object([("file", text("shelf/in.c600log"))]);
                assert!(matches!(b.press(LOG_CHECK_ROW, args).status, Status::Running(_)));
            },
            "cmd-limits",
            "shelf/a.zip",
            code::LANE_FULL,
        ),
        ("a commit", |b| b.h.layer.hold_commit_lane(true), "cmd-limits", "shelf/a.zip", code::COMMIT_IN_FLIGHT),
        (
            "a head that is not the recorded one",
            |b| {
                let k = kernel();
                let recipe = k.recipe(&Value::Array(vec![word_step(vec![4])])).unwrap();
                let Derivation::Derived(other) =
                    k.derive(&k.solved(), &recipe, &k.protected_set(&[]).unwrap()).unwrap()
                else {
                    panic!("a turn of the solved state")
                };
                b.h.layer.fault_replace_head(other.state);
            },
            "cmd-limits",
            "shelf/a.zip",
            code::STATE_HASH_MISMATCH,
        ),
        (
            "a service that makes none now",
            |b| b.h.docs.lock().backups.texts = None,
            "cmd-limits",
            "shelf/a.zip",
            code::ROW_NOT_BUILT,
        ),
    ];
    let mark = |b: &Backups| {
        let live: Vec<u64> = b.h.layer.live_jobs().iter().map(|job| job.id).collect();
        (b.h.snapshot_state(), b.h.layer.position(), b.h.layer.generation(), live, b.owned(), b.files())
    };
    for (name, make, session, destination, expected) in cases {
        let mut b = backups(How::Published);
        make(&mut b);
        let before = mark(&b);
        let status = b.press(BACKUP_ROW, backup_args(session, destination)).status;
        assert_eq!(status.code(), Some(expected), "{name}: {status:?}");
        assert!(matches!(status, Status::Refused(_)), "{name}: {status:?}");
        assert_eq!(mark(&b), before, "{name}");
        assert!(!b.asked().iter().any(|asked| asked == "write"), "{name}");
    }

    // A run is refused whatever it names, inside a command of the solver's or not.
    let mut b = backups(How::Published);
    let (before, epoch) = (mark(&b), b.h.layer.revision().epoch);
    let args = backup_args("cmd-limits", "shelf/a.zip");
    let run = Invocation { command: "r/1".into(), row: BACKUP_ROW.into(), args, token: None, epoch, budget: None };
    let status = b.h.layer.invoke(&Caller::Runtime { run: "r".into() }, run).status;
    assert_eq!(status.code(), Some(code::NOT_GRANTED), "{status:?}");
    assert_eq!((mark(&b), b.asked()), (before, vec![]));

    // Without a worker nothing could stop it, so it is not built; and the row says why before a press.
    let mut h = Harness::new();
    h.docs.lock().backups.texts = Some(TextsMoment { journal: "j".into(), workspace: None, documents: 0 });
    assert_eq!(h.layer.availability(BACKUP_ROW).unwrap_err().code, code::ROW_NOT_BUILT);
    let receipt = h.shell.invoke(&mut h.layer, BACKUP_ROW, backup_args("cmd-limits", "shelf/a.zip")).unwrap();
    assert_eq!(receipt.status.code(), Some(code::ROW_NOT_BUILT));
    assert!(h.docs.lock().backups.asked.is_empty());
    h.layer.set_document_worker(Box::new(h.docs.clone()), Arc::new(JobEnd::default()));
    assert_eq!(h.layer.availability(BACKUP_ROW), Ok(()));

    // A job of one opening has no number of another's, so a late word never finds the wrong one.
    let (mut one, mut two) = (backups(How::Published), backups(How::Published));
    assert_ne!(one.admit().1, two.admit().1);
}
