//! Boundary tests for `c600-command`'s document/log import path (`file.log.import`):
//! - 256 vs 257 steps from genesis and after a nonempty current history (plus a >256-step current history);
//! - 100,000 vs 100,001 letters of a word (and 0 letters);
//! - 3,000,000 vs 3,000,001 combined primitives (from genesis and after a history);
//! - jumbling / foreign model identity refusal and missing-native-profile refusal.
//! Every refusal verifies that state, revision, journal, recovery checkpoint and playback state are unchanged.

use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};

use c600_command::{
    code, draft_args, Caller, CheckedFile, CommandLayer, DocumentKind, Documents, Error, HeadlessFrames, ImportPlan,
    LogFormat, MemoryStore, Receipt, Reserved, Secret, Shell, Status, Table, LOG_CHECK_ROW, LOG_EXPORT_ROW,
    LOG_IMPORT_ROW, WHOLE_SESSION,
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
