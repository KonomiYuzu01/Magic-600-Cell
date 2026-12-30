//! Exact pose-history collector and Bruhat-Tits tree builder for one piece (K2 V1-04):
//!
//! - Rule 4: coverage is part of the drawing — one function returns `(rows, edges, coverage)` together, and an
//!   incomplete tree carries a visible and pickable end mark anchored on its last complete pose.
//! - Rule 5: a [`PoseTrace`] can only be made by replaying (`collect_poses`); model, menu, word and end digests come
//!   from the replay itself, `TreeData` and `MenuProvenance` are sealed, and a wrong-model trace is refused.
//! - Rule 6: the run record is derived from an admitted [`ViewPublication`] after publication; failure is a refusal,
//!   never a `null`.
//! - Rule 7: no persistent worker of its own; [`PoseTreeJobs`] follows the host's job model (the host's owner and job
//!   number, stop, epoch, at most one running + one waiting replaceable request, one answer for each request, stop
//!   checked in every loop, non-blocking close).

#![forbid(unsafe_code)]

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fmt;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::atomic::{AtomicBool, Ordering as AtomicOrdering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use c600_digest::sha256_hex;
use c600_display::plan::{RevisionRef, ViewId};
use c600_display::validate::Context as DisplayContext;
use c600_jumble::model::NP;
use c600_jumble::observe;
use c600_jumble::q5::{matmul, matrix_compact, matrix_from_json, transpose, Mat4};
use c600_jumble::state::{State, Status};
use c600_jumble::twist::Twist;
use c600_jumble::Context;
use c600_kernel::json::{self, Value as JsonValue};
use c600_run::value::Value as RunValue;

use crate::results::JobRow;

use super::layout::{fit, Viewport};
use super::publication::{build_publication, PublicationInputs, SourceOrigin, ViewPublication, COVERAGE_DEPENDENCY};
use super::record::{decode, record_value, resolve_columns, validate, SubjectBounds};

pub const ALGORITHM_VERSION: &str = "pose-tree/1";
pub const MAX_DISTINCT_POSES: usize = 256;
pub const MAX_PREFIXES: usize = 4_096;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum TreeFactor {
    #[default]
    Left,
    Right,
}
impl TreeFactor {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Left => "left",
            Self::Right => "right",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CancelPhase {
    WordProvenance,
    CollectPrefixes,
    ObservePoses,
    PairwiseDistances,
}
impl CancelPhase {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::WordProvenance => "word_provenance",
            Self::CollectPrefixes => "collect_prefixes",
            Self::ObservePoses => "observe_poses",
            Self::PairwiseDistances => "pairwise_distances",
        }
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct PoseBudget<'a> {
    pub eval_budget: Option<u64>,
    pub cancel: Option<&'a AtomicBool>,
    pub cancel_after: Option<u64>,
}

impl<'a> PoseBudget<'a> {
    pub fn unlimited() -> PoseBudget<'static> {
        PoseBudget { eval_budget: None, cancel: None, cancel_after: None }
    }
    pub fn with_cancel(cancel: &'a AtomicBool) -> PoseBudget<'a> {
        PoseBudget { eval_budget: None, cancel: Some(cancel), cancel_after: None }
    }
    fn is_cancelled(&self, completed: usize) -> bool {
        self.cancel.is_some_and(|f| f.load(AtomicOrdering::Relaxed))
            || self.cancel_after.is_some_and(|l| completed as u64 >= l)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PoseInputRefusal {
    InvalidPiece { piece: usize, max: usize },
    PrefixLimitExceeded { limit: usize, requested_prefixes: usize },
    DistinctPoseLimitExceeded { limit: usize, prefix_index: usize, distinct_seen: usize },
    InvalidTwist { step_index: usize, reason: String },
    InvalidTrace(String),
    IncompleteCoverage { word_len: usize, admitted_steps: usize, stopped_at: StoppedStep },
    HistoryCut { kept_turns: usize, total_turns: usize },
    Cancelled { phase: CancelPhase, completed: usize },
    PublicationRefused(String),
    JobNumberInUse { job: u64 },
    EngineError(String),
}

impl PoseInputRefusal {
    pub fn code(&self) -> &'static str {
        match self {
            Self::InvalidPiece { .. } => "pose_input:invalid_piece",
            Self::PrefixLimitExceeded { .. } => "pose_input:prefix_limit_exceeded",
            Self::DistinctPoseLimitExceeded { .. } => "pose_input:distinct_pose_limit_exceeded",
            Self::InvalidTwist { .. } => "pose_input:invalid_twist",
            Self::InvalidTrace(_) => "pose_input:invalid_trace",
            Self::IncompleteCoverage { .. } => "pose_input:incomplete_coverage",
            Self::HistoryCut { .. } => "pose_input:history_cut",
            Self::Cancelled { .. } => "pose_input:cancelled",
            Self::PublicationRefused(_) => "pose_input:publication_refused",
            Self::JobNumberInUse { .. } => "pose_input:job_number_in_use",
            Self::EngineError(_) => "pose_input:engine_error",
        }
    }
}

impl fmt::Display for PoseInputRefusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidPiece { piece, max } => write!(f, "piece {piece} out of range (0..={max})"),
            Self::PrefixLimitExceeded { limit, requested_prefixes } => {
                write!(f, "{requested_prefixes} prefixes exceeds {limit}")
            }
            Self::DistinctPoseLimitExceeded { limit, prefix_index, distinct_seen } => {
                write!(f, "{distinct_seen} poses at prefix {prefix_index} exceeds {limit}")
            }
            Self::InvalidTwist { step_index, reason } => write!(f, "invalid twist at step {step_index}: {reason}"),
            Self::InvalidTrace(msg) => write!(f, "invalid pose trace: {msg}"),
            Self::IncompleteCoverage { word_len, admitted_steps, stopped_at } => write!(
                f,
                "incomplete coverage ({admitted_steps}/{word_len}, stopped at step {} with {})",
                stopped_at.step_index,
                stopped_at.status.as_str()
            ),
            Self::HistoryCut { kept_turns, total_turns } => {
                write!(f, "history cut to last {kept_turns} of {total_turns} turns")
            }
            Self::Cancelled { phase, completed } => write!(f, "cancelled during {} after {completed}", phase.as_str()),
            Self::PublicationRefused(msg) => write!(f, "publication refused: {msg}"),
            Self::JobNumberInUse { job } => write!(f, "the pose-tree slot still holds a job {job}"),
            Self::EngineError(msg) => write!(f, "engine error: {msg}"),
        }
    }
}
impl std::error::Error for PoseInputRefusal {}

fn is_sha256_hex(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MenuProvenance {
    name: String,
    identity: String,
    order: String,
}

impl MenuProvenance {
    fn new(name: String, identity: String, order: String) -> Result<MenuProvenance, PoseInputRefusal> {
        if name.is_empty() || !is_sha256_hex(&identity) || !is_sha256_hex(&order) {
            return Err(PoseInputRefusal::InvalidTrace(
                "menu provenance requires non-empty name and 64-hex digests".into(),
            ));
        }
        Ok(MenuProvenance { name, identity, order })
    }
    pub fn name(&self) -> &str {
        &self.name
    }
    pub fn identity(&self) -> &str {
        &self.identity
    }
    pub fn order(&self) -> &str {
        &self.order
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WordStep {
    pub grip: usize,
    pub matrix_compact: String,
    pub matrix_digest: String,
}

pub fn replay_word_steps(ctx: &Context, steps: &[WordStep]) -> Result<Vec<Twist>, PoseInputRefusal> {
    steps
        .iter()
        .enumerate()
        .map(|(step_index, step)| {
            if sha256_hex(step.matrix_compact.as_bytes()) != step.matrix_digest {
                return Err(PoseInputRefusal::InvalidTwist {
                    step_index,
                    reason: "matrix_digest disagrees with matrix_compact".into(),
                });
            }
            let parsed = json::parse(step.matrix_compact.as_bytes())
                .map_err(|e| PoseInputRefusal::InvalidTwist { step_index, reason: format!("{e}") })?;
            let mat =
                matrix_from_json(&parsed).map_err(|reason| PoseInputRefusal::InvalidTwist { step_index, reason })?;
            Twist::new(ctx, step.grip, mat)
                .map_err(|e| PoseInputRefusal::InvalidTwist { step_index, reason: e.to_string() })
        })
        .collect()
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StoppedStep {
    pub step_index: usize,
    pub grip: usize,
    pub status: Status,
    pub code: Option<String>,
    pub message: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Coverage {
    pub word_len: usize,
    pub admitted_steps: usize,
    pub visited_prefixes: usize,
    pub complete: bool,
    pub stopped_at: Option<StoppedStep>,
    pub omitted_turns: usize,
    pub pose_limit: bool,
}

impl Coverage {
    pub fn tag(&self) -> String {
        match (&self.stopped_at, self.omitted_turns) {
            (None, 0) => format!("complete:{}/{}", self.admitted_steps, self.word_len),
            (None, omitted) if self.pose_limit => format!(
                "Showing the last {} of {} turns since Jumble was switched on (cut at the {}-pose limit).",
                self.admitted_steps,
                self.admitted_steps + omitted,
                MAX_DISTINCT_POSES,
            ),
            (None, omitted) => format!(
                "Showing the last {} of {} turns since Jumble was switched on.",
                self.admitted_steps,
                self.admitted_steps + omitted
            ),
            (Some(s), _) => format!(
                "incomplete:{}/{}:step_{}:{}",
                self.admitted_steps,
                self.word_len,
                s.step_index,
                s.status.as_str()
            ),
        }
    }
    pub fn to_run_value(&self) -> RunValue {
        let stopped_step = self.stopped_at.as_ref().map_or_else(Vec::new, |s| vec![RunValue::int(s.step_index as i64)]);
        let stopped_status = self.stopped_at.as_ref().map_or("", |s| s.status.as_str());
        RunValue::record(vec![
            ("admitted_steps", RunValue::int(self.admitted_steps as i64)),
            ("complete", RunValue::Bool(self.complete)),
            ("stopped_status", RunValue::text(stopped_status)),
            ("stopped_step", RunValue::list(stopped_step)),
            ("visited_prefixes", RunValue::int(self.visited_prefixes as i64)),
            ("word_len", RunValue::int(self.word_len as i64)),
        ])
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CollectedPose {
    pub id: usize,
    pub matrix: Mat4,
    pub digest: String,
    pub lattice_kidx: Option<u16>,
    pub visits: Vec<usize>,
}

/// Sealed pose history constructed ONLY by [`collect_poses`] replay (Rule 5).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PoseTrace {
    piece: usize,
    model_id: String,
    menu: Option<MenuProvenance>,
    start_digest: String,
    end_digest: String,
    word: Vec<WordStep>,
    word_digest: String,
    admitted_word_digest: String,
    poses: Vec<CollectedPose>,
    visit_sequence: Vec<usize>,
    coverage: Coverage,
}

impl PoseTrace {
    pub fn piece(&self) -> usize {
        self.piece
    }
    pub fn model_id(&self) -> &str {
        &self.model_id
    }
    pub fn menu(&self) -> Option<&MenuProvenance> {
        self.menu.as_ref()
    }
    pub fn start_digest(&self) -> &str {
        &self.start_digest
    }
    pub fn end_digest(&self) -> &str {
        &self.end_digest
    }
    pub fn word(&self) -> &[WordStep] {
        &self.word
    }
    pub fn word_digest(&self) -> &str {
        &self.word_digest
    }
    pub fn admitted_word_digest(&self) -> &str {
        &self.admitted_word_digest
    }
    pub fn poses(&self) -> &[CollectedPose] {
        &self.poses
    }
    pub fn visit_sequence(&self) -> &[usize] {
        &self.visit_sequence
    }
    pub fn coverage(&self) -> &Coverage {
        &self.coverage
    }
}

pub fn model_identity_digest(ctx: &Context) -> String {
    let mut entries = ctx.model.identity.clone();
    entries.sort();
    let arr = JsonValue::Array(
        entries.into_iter().map(|(k, v)| JsonValue::Array(vec![JsonValue::String(k), JsonValue::String(v)])).collect(),
    );
    sha256_hex(arr.canonical().as_bytes())
}

fn digest_word_steps(steps: &[WordStep]) -> String {
    let mut text = String::from("[");
    for (i, step) in steps.iter().enumerate() {
        if i > 0 {
            text.push(',');
        }
        text.push('[');
        text.push_str(&step.grip.to_string());
        text.push(',');
        text.push_str(&step.matrix_compact);
        text.push(']');
    }
    text.push(']');
    sha256_hex(text.as_bytes())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TreeCosts {
    pub distinct_poses: usize,
    pub distinct_vertices: usize,
    pub pairwise_tree_distance_calls: usize,
    pub rows_emitted: usize,
    pub edges_emitted: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TreeRow {
    pub h: u64,
    pub name: String,
    pub piece: Vec<u32>,
    pub visits: u64,
    pub x: u64,
    pub pose_index: Option<usize>,
    pub pose_digest: Option<String>,
    pub vertex_id: usize,
}

impl TreeRow {
    pub fn is_synthetic(&self) -> bool {
        self.pose_index.is_none()
    }
    pub fn to_run_value(&self) -> RunValue {
        RunValue::record(vec![
            ("h", RunValue::int(self.h as i64)),
            ("name", RunValue::text(&self.name)),
            ("piece", RunValue::list(self.piece.iter().map(|&p| RunValue::int(p as i64)).collect())),
            ("visits", RunValue::int(self.visits as i64)),
            ("x", RunValue::int(self.x as i64)),
        ])
    }
    pub fn to_partial_run_value(&self) -> RunValue {
        RunValue::record(vec![
            ("h", RunValue::list(vec![RunValue::int(self.h as i64)])),
            ("name", RunValue::text(&self.name)),
            ("piece", RunValue::list(self.piece.iter().map(|&p| RunValue::int(p as i64)).collect())),
            ("status", RunValue::text("admissible")),
            ("visits", RunValue::list(vec![RunValue::int(self.visits as i64)])),
            ("x", RunValue::list(vec![RunValue::int(self.x as i64)])),
        ])
    }
}

#[derive(Clone, Debug)]
pub struct TreeDrawArgs {
    pub rows: RunValue,
    pub edges: RunValue,
    pub coverage: Coverage,
    pub coverage_value: RunValue,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TreeData {
    algorithm_version: &'static str,
    piece: usize,
    factor: TreeFactor,
    model_id: String,
    menu: Option<MenuProvenance>,
    start_digest: String,
    end_digest: String,
    word: Vec<WordStep>,
    word_digest: String,
    admitted_word_digest: String,
    pose_digests: Vec<String>,
    pose_visits: Vec<Vec<usize>>,
    visit_sequence: Vec<usize>,
    coverage: Coverage,
    costs: TreeCosts,
    rows: Vec<TreeRow>,
    edges: Vec<[usize; 2]>,
}

fn build_height_record(rows: Vec<RunValue>, edges: Vec<RunValue>, status_col: &str) -> RunValue {
    record_value(
        RunValue::int(1),
        "xy",
        "piece",
        "x",
        "h",
        "h",
        "visits",
        "name",
        "piece",
        status_col,
        vec![RunValue::int(2), RunValue::int(4)],
        vec!["text.dim", "border.strong", "accent.strong"],
        vec![RunValue::int(2), RunValue::int(4)],
        rows,
        edges,
    )
}

impl TreeData {
    pub fn algorithm_version(&self) -> &'static str {
        self.algorithm_version
    }
    pub fn piece(&self) -> usize {
        self.piece
    }
    pub fn factor(&self) -> TreeFactor {
        self.factor
    }
    pub fn model_id(&self) -> &str {
        &self.model_id
    }
    pub fn menu(&self) -> Option<&MenuProvenance> {
        self.menu.as_ref()
    }
    pub fn start_digest(&self) -> &str {
        &self.start_digest
    }
    pub fn end_digest(&self) -> &str {
        &self.end_digest
    }
    pub fn word(&self) -> &[WordStep] {
        &self.word
    }
    pub fn word_digest(&self) -> &str {
        &self.word_digest
    }
    pub fn admitted_word_digest(&self) -> &str {
        &self.admitted_word_digest
    }
    pub fn pose_digests(&self) -> &[String] {
        &self.pose_digests
    }
    pub fn pose_visits(&self) -> &[Vec<usize>] {
        &self.pose_visits
    }
    pub fn visit_sequence(&self) -> &[usize] {
        &self.visit_sequence
    }
    pub fn costs(&self) -> TreeCosts {
        self.costs
    }

    /// Rule 4: rows and edges cannot be taken without coverage.
    pub fn drawing(&self) -> (&[TreeRow], &[[usize; 2]], &Coverage) {
        (&self.rows, &self.edges, &self.coverage)
    }

    pub fn mark_history_cut(&mut self, omitted_turns: usize, pose_limit: bool) {
        if omitted_turns > 0 {
            self.coverage.omitted_turns = omitted_turns;
            self.coverage.pose_limit = pose_limit;
            self.coverage.complete = false;
        }
    }

    pub fn draw_args(&self) -> TreeDrawArgs {
        let rows = RunValue::list(self.rows.iter().map(TreeRow::to_run_value).collect());
        let edges = RunValue::list(
            self.edges
                .iter()
                .map(|&[p, c]| RunValue::list(vec![RunValue::int(p as i64), RunValue::int(c as i64)]))
                .collect(),
        );
        TreeDrawArgs { rows, edges, coverage: self.coverage.clone(), coverage_value: self.coverage.to_run_value() }
    }

    pub fn height_record_value(&self) -> Result<RunValue, PoseInputRefusal> {
        if !self.coverage.complete {
            if let Some(stop) = self.coverage.stopped_at.clone() {
                return Err(PoseInputRefusal::IncompleteCoverage {
                    word_len: self.coverage.word_len,
                    admitted_steps: self.coverage.admitted_steps,
                    stopped_at: stop,
                });
            }
            if self.coverage.omitted_turns > 0 {
                return Err(PoseInputRefusal::HistoryCut {
                    kept_turns: self.coverage.admitted_steps,
                    total_turns: self.coverage.admitted_steps + self.coverage.omitted_turns,
                });
            }
            return Err(PoseInputRefusal::InvalidTrace("incomplete tree lacks stopped_at".into()));
        }
        let rows = self.rows.iter().map(TreeRow::to_run_value).collect();
        let edges = self
            .edges
            .iter()
            .map(|&[p, c]| RunValue::list(vec![RunValue::int(p as i64), RunValue::int(c as i64)]))
            .collect();
        Ok(build_height_record(rows, edges, ""))
    }

    pub fn partial_height_record_value(&self) -> Result<RunValue, PoseInputRefusal> {
        let mut rows: Vec<RunValue> = self.rows.iter().map(TreeRow::to_partial_run_value).collect();
        let mut edges: Vec<RunValue> = self
            .edges
            .iter()
            .map(|&[p, c]| RunValue::list(vec![RunValue::int(p as i64), RunValue::int(c as i64)]))
            .collect();
        if !self.coverage.complete {
            let (anchor_pose, frontier_name) = if let Some(stop) = self.coverage.stopped_at.as_ref() {
                let last_pose = *self
                    .visit_sequence
                    .last()
                    .ok_or_else(|| PoseInputRefusal::InvalidTrace("empty visit sequence".into()))?;
                (last_pose, format!("incomplete_step_{}_{}", stop.step_index, stop.status.as_str()))
            } else if self.coverage.omitted_turns > 0 {
                let first_pose = *self
                    .visit_sequence
                    .first()
                    .ok_or_else(|| PoseInputRefusal::InvalidTrace("empty visit sequence".into()))?;
                (first_pose, format!("earlier_{}_turns_omitted", self.coverage.omitted_turns))
            } else {
                return Err(PoseInputRefusal::InvalidTrace("incomplete tree lacks stopped_at".into()));
            };
            let anchor_row = self
                .rows
                .iter()
                .position(|r| r.pose_index == Some(anchor_pose))
                .ok_or_else(|| PoseInputRefusal::InvalidTrace("anchor pose missing from rows".into()))?;
            let frontier_idx = rows.len();
            rows.push(RunValue::record(vec![
                ("h", RunValue::list(vec![])),
                ("name", RunValue::text(&frontier_name)),
                ("piece", RunValue::list(vec![])),
                ("status", RunValue::text("incomplete")),
                ("visits", RunValue::list(vec![])),
                ("x", RunValue::list(vec![])),
            ]));
            edges.push(RunValue::list(vec![RunValue::int(anchor_row as i64), RunValue::int(frontier_idx as i64)]));
        }
        Ok(build_height_record(rows, edges, "status"))
    }

    pub fn publication_inputs(&self) -> PublicationInputs {
        let mut extra = BTreeMap::from([
            ("input:model".into(), self.model_id.clone()),
            ("input:start".into(), self.start_digest.clone()),
            ("input:end".into(), self.end_digest.clone()),
            ("input:word".into(), self.word_digest.clone()),
            ("input:admitted_word".into(), self.admitted_word_digest.clone()),
            ("input:factor".into(), self.factor.as_str().into()),
            (COVERAGE_DEPENDENCY.into(), self.coverage.tag()),
        ]);
        match &self.menu {
            Some(m) => {
                extra.insert("input:menu".into(), m.name.clone());
                extra.insert("input:menu_identity".into(), m.identity.clone());
                extra.insert("input:menu_order".into(), m.order.clone());
            }
            None => {
                extra.insert("input:menu".into(), "free".into());
            }
        }
        PublicationInputs { subject: None, derivation: None, extra_dependencies: extra }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn publish(
        &self,
        target: ViewId,
        base: &RevisionRef,
        display_ctx: &DisplayContext,
        viewport: Viewport,
        origin: &SourceOrigin,
        allow_partial: bool,
    ) -> Result<(ViewPublication, JsonValue), PoseInputRefusal> {
        let rec_val = if self.coverage.complete && !allow_partial {
            self.height_record_value()?
        } else if allow_partial {
            self.partial_height_record_value()?
        } else {
            return self.height_record_value().map(|_| unreachable!());
        };
        let pub_err = |e: super::record::ViewRefusal| PoseInputRefusal::PublicationRefused(e.to_string());
        let resolved = resolve_columns(
            &validate(decode(&rec_val).map_err(pub_err)?, &SubjectBounds::default(), &display_ctx.tokens)
                .map_err(pub_err)?,
        )
        .map_err(pub_err)?;
        let fitted = fit(&resolved, viewport).map_err(pub_err)?;
        let pub_view =
            build_publication(target, base, display_ctx, &resolved, fitted, origin, &self.publication_inputs())
                .map_err(pub_err)?;
        let record = self.run_record_for(&pub_view)?;
        Ok((pub_view, record))
    }

    /// Rule 6: builds the run record from an admitted [`ViewPublication`]; failure is a refusal, never `null`.
    pub fn run_record_for(&self, published: &ViewPublication) -> Result<JsonValue, PoseInputRefusal> {
        for (k, v) in &self.publication_inputs().extra_dependencies {
            if published.validated().dependencies.get(k) != Some(v) {
                return Err(PoseInputRefusal::InvalidTrace(format!(
                    "published view dependency `{k}` disagrees with tree"
                )));
            }
        }
        let pub_err = |e: super::record::ViewRefusal| PoseInputRefusal::PublicationRefused(e.to_string());
        let mut allowed =
            vec![decode(&self.partial_height_record_value()?).map_err(pub_err)?.record_digest().to_owned()];
        if self.coverage.complete {
            allowed.push(decode(&self.height_record_value()?).map_err(pub_err)?.record_digest().to_owned());
        }
        if !allowed.iter().any(|d| d == published.record_digest()) {
            return Err(PoseInputRefusal::InvalidTrace("published record_digest disagrees with this tree".into()));
        }
        let stopped = self.coverage.stopped_at.as_ref().map_or(JsonValue::Null, |s| {
            json::object([
                ("step_index", JsonValue::Int(s.step_index as i64)),
                ("grip", JsonValue::Int(s.grip as i64)),
                ("status", JsonValue::String(s.status.as_str().into())),
                ("code", s.code.as_ref().map_or(JsonValue::Null, |c| JsonValue::String(c.clone()))),
                ("message", s.message.as_ref().map_or(JsonValue::Null, |m| JsonValue::String(m.clone()))),
            ])
        });
        let menu = self.menu.as_ref().map_or(JsonValue::Null, |m| {
            json::object([
                ("name", JsonValue::String(m.name.clone())),
                ("identity", JsonValue::String(m.identity.clone())),
                ("order", JsonValue::String(m.order.clone())),
            ])
        });
        let word_steps = JsonValue::Array(
            self.word
                .iter()
                .map(|s| {
                    json::object([
                        ("grip", JsonValue::Int(s.grip as i64)),
                        ("matrix_compact", JsonValue::String(s.matrix_compact.clone())),
                        ("matrix_digest", JsonValue::String(s.matrix_digest.clone())),
                    ])
                })
                .collect(),
        );
        let poses = JsonValue::Array(
            self.pose_digests
                .iter()
                .zip(&self.pose_visits)
                .enumerate()
                .map(|(id, (d, v))| {
                    json::object([
                        ("id", JsonValue::Int(id as i64)),
                        ("digest", JsonValue::String(d.clone())),
                        ("visits", JsonValue::Array(v.iter().map(|&x| JsonValue::Int(x as i64)).collect())),
                    ])
                })
                .collect(),
        );
        let (publication, free) = published.drawing();
        let plan_marks = publication.plans.iter().map(|p| p.instances.len()).sum::<usize>();
        let drawing = [
            ("plan_marks", plan_marks),
            ("plan_edges", published.layout().edges().len() - free.edges.len()),
            ("free_marks", free.marks.len()),
            ("free_edges", free.edges.len()),
            ("end_marks", free.ends.len()),
            ("unplaced_rows", free.unplaced.rows.len()),
            ("unplaced_edges", free.unplaced.edges.len()),
        ];
        Ok(json::object([
            ("algorithm_version", JsonValue::String(self.algorithm_version.into())),
            ("piece", JsonValue::Int(self.piece as i64)),
            ("factor", JsonValue::String(self.factor.as_str().into())),
            ("model_id", JsonValue::String(self.model_id.clone())),
            ("menu", menu),
            ("start_digest", JsonValue::String(self.start_digest.clone())),
            ("end_digest", JsonValue::String(self.end_digest.clone())),
            ("word_digest", JsonValue::String(self.word_digest.clone())),
            ("admitted_word_digest", JsonValue::String(self.admitted_word_digest.clone())),
            ("word", word_steps),
            ("poses", poses),
            (
                "visit_sequence",
                JsonValue::Array(self.visit_sequence.iter().map(|&id| JsonValue::Int(id as i64)).collect()),
            ),
            (
                "coverage",
                json::object([
                    ("word_len", JsonValue::Int(self.coverage.word_len as i64)),
                    ("admitted_steps", JsonValue::Int(self.coverage.admitted_steps as i64)),
                    ("visited_prefixes", JsonValue::Int(self.coverage.visited_prefixes as i64)),
                    ("complete", JsonValue::Bool(self.coverage.complete)),
                    ("omitted_turns", JsonValue::Int(self.coverage.omitted_turns as i64)),
                    ("stopped_at", stopped),
                ]),
            ),
            (
                "costs",
                json::object([
                    ("distinct_poses", JsonValue::Int(self.costs.distinct_poses as i64)),
                    ("distinct_vertices", JsonValue::Int(self.costs.distinct_vertices as i64)),
                    ("pairwise_tree_distance_calls", JsonValue::Int(self.costs.pairwise_tree_distance_calls as i64)),
                    ("rows_emitted", JsonValue::Int(self.costs.rows_emitted as i64)),
                    ("edges_emitted", JsonValue::Int(self.costs.edges_emitted as i64)),
                ]),
            ),
            ("drawing", json::object(drawing.map(|(name, n)| (name, JsonValue::Int(n as i64))))),
            ("publication_digest", JsonValue::String(published.validated().digest.clone())),
            ("record_digest", JsonValue::String(published.record_digest().to_owned())),
        ]))
    }
}

pub fn collect_poses(
    ctx: &Context,
    piece: usize,
    word: &[Twist],
    start: &State,
    budget: PoseBudget<'_>,
) -> Result<PoseTrace, PoseInputRefusal> {
    if piece >= NP {
        return Err(PoseInputRefusal::InvalidPiece { piece, max: NP - 1 });
    }
    let requested_prefixes = word.len().saturating_add(1);
    if requested_prefixes > MAX_PREFIXES {
        return Err(PoseInputRefusal::PrefixLimitExceeded { limit: MAX_PREFIXES, requested_prefixes });
    }
    if budget.is_cancelled(0) {
        return Err(PoseInputRefusal::Cancelled { phase: CancelPhase::CollectPrefixes, completed: 0 });
    }

    let model_id = model_identity_digest(ctx);
    let menu =
        start.menu().map(|m| MenuProvenance::new(m.name.clone(), m.identity.clone(), m.order.clone())).transpose()?;
    let start_digest = start.digest(ctx);

    let mut word_steps = Vec::with_capacity(word.len());
    for (idx, twist) in word.iter().enumerate() {
        if budget.cancel.is_some_and(|f| f.load(AtomicOrdering::Relaxed)) {
            return Err(PoseInputRefusal::Cancelled { phase: CancelPhase::WordProvenance, completed: idx });
        }
        let compact = matrix_compact(&twist.matrix);
        let matrix_digest = sha256_hex(compact.as_bytes());
        word_steps.push(WordStep { grip: twist.grip, matrix_compact: compact, matrix_digest });
    }
    let word_digest = digest_word_steps(&word_steps);

    let mut working = start.clone();
    let (mut poses, mut index_by_key, mut visit_sequence): (Vec<CollectedPose>, HashMap<String, usize>, Vec<usize>) =
        (Vec::new(), HashMap::new(), Vec::with_capacity(requested_prefixes));
    let mut record_current = |state: &State, prefix_index: usize| -> Result<(), PoseInputRefusal> {
        let matrix = state.pose_matrix(ctx, state.pose_ids()[piece]);
        let key = matrix_compact(matrix);
        if let Some(&pid) = index_by_key.get(&key) {
            poses[pid].visits.push(prefix_index);
            visit_sequence.push(pid);
            return Ok(());
        }
        if poses.len() >= MAX_DISTINCT_POSES {
            return Err(PoseInputRefusal::DistinctPoseLimitExceeded {
                limit: MAX_DISTINCT_POSES,
                prefix_index,
                distinct_seen: poses.len() + 1,
            });
        }
        let pid = poses.len();
        poses.push(CollectedPose {
            id: pid,
            matrix: matrix.clone(),
            digest: sha256_hex(key.as_bytes()),
            lattice_kidx: state.pose_of(piece).kidx(),
            visits: vec![prefix_index],
        });
        index_by_key.insert(key, pid);
        visit_sequence.push(pid);
        Ok(())
    };
    record_current(&working, 0)?;

    let (mut admitted_steps, mut stopped_at) = (0usize, None);
    for (step_index, twist) in word.iter().enumerate() {
        if budget.is_cancelled(step_index + 1) {
            return Err(PoseInputRefusal::Cancelled { phase: CancelPhase::CollectPrefixes, completed: step_index + 1 });
        }
        let validated = Twist::new(ctx, twist.grip, (*twist.matrix).clone())
            .map_err(|e| PoseInputRefusal::InvalidTwist { step_index, reason: e.to_string() })?;
        if twist.kidx != validated.kidx {
            return Err(PoseInputRefusal::InvalidTwist {
                step_index,
                reason: format!("cached kidx {:?} != {:?}", twist.kidx, validated.kidx),
            });
        }
        let outcome = working
            .apply(ctx, &validated, budget.eval_budget, &[])
            .map_err(|e| PoseInputRefusal::EngineError(e.to_string()))?;
        if outcome.status != Status::Admissible {
            stopped_at = Some(StoppedStep {
                step_index,
                grip: outcome.grip,
                status: outcome.status,
                code: outcome.refusal.as_ref().map(|(c, _)| (*c).to_owned()),
                message: outcome.refusal.as_ref().map(|(_, m)| m.clone()),
            });
            break;
        }
        admitted_steps += 1;
        record_current(&working, admitted_steps)?;
    }

    let complete = stopped_at.is_none();
    let end_digest = working.digest(ctx);
    let admitted_word_digest = digest_word_steps(&word_steps[..admitted_steps]);
    Ok(PoseTrace {
        piece,
        model_id,
        menu,
        start_digest,
        end_digest,
        word: word_steps,
        word_digest,
        admitted_word_digest,
        poses,
        visit_sequence,
        coverage: Coverage {
            word_len: word.len(),
            admitted_steps,
            visited_prefixes: admitted_steps + 1,
            complete,
            stopped_at,
            omitted_turns: 0,
            pose_limit: false,
        },
    })
}

struct TreeVertex {
    depth: i64,
    rep_pose: Option<usize>,
    poses: Vec<usize>,
    children: Vec<usize>,
}
struct DisplayNode {
    depth: i64,
    pose_index: Option<usize>,
    least_digest: String,
    x: u64,
    children: Vec<DisplayNode>,
}

pub fn tree_rows(
    ctx: &Context,
    trace: &PoseTrace,
    factor: TreeFactor,
    budget: PoseBudget<'_>,
) -> Result<TreeData, PoseInputRefusal> {
    let ctx_model = model_identity_digest(ctx);
    if trace.model_id != ctx_model {
        return Err(PoseInputRefusal::InvalidTrace(format!(
            "trace model_id {} != context model_id {ctx_model}",
            trace.model_id
        )));
    }
    let tables = observe::tables(ctx).map_err(PoseInputRefusal::EngineError)?;
    let n = trace.poses.len();
    let (mut heights, mut branches, mut transposes) =
        (Vec::with_capacity(n), Vec::with_capacity(n), vec![None::<Mat4>; n]);

    let mut checks = 0usize;
    for (idx, pose) in trace.poses.iter().enumerate() {
        if budget.is_cancelled(checks) {
            return Err(PoseInputRefusal::Cancelled { phase: CancelPhase::ObservePoses, completed: idx });
        }
        checks += 1;
        let (dl, dr, bl, br) = tables.tree_facts(&pose.matrix).map_err(PoseInputRefusal::EngineError)?;
        let (h, b) = match factor {
            TreeFactor::Left => (dl, bl),
            TreeFactor::Right => (dr, br),
        };
        if h < 0 {
            return Err(PoseInputRefusal::EngineError(format!("negative tree height {h}")));
        }
        heights.push(h);
        branches.push(b);
    }

    let mut pairwise_calls = 0usize;
    let mut dist_between = |i: usize, j: usize| -> Result<i64, PoseInputRefusal> {
        if i == j {
            return Ok(0);
        }
        if budget.is_cancelled(checks) {
            return Err(PoseInputRefusal::Cancelled {
                phase: CancelPhase::PairwiseDistances,
                completed: pairwise_calls,
            });
        }
        checks += 1;
        let ti = transposes[i].get_or_insert_with(|| transpose(&trace.poses[i].matrix));
        let (dl, dr) =
            tables.tree_distances(&matmul(ti, &trace.poses[j].matrix)).map_err(PoseInputRefusal::EngineError)?;
        pairwise_calls += 1;
        let d = match factor {
            TreeFactor::Left => dl,
            TreeFactor::Right => dr,
        };
        if d < 0 {
            return Err(PoseInputRefusal::EngineError(format!("negative tree distance {d}")));
        }
        Ok(d)
    };

    let mut vertices = vec![TreeVertex { depth: 0, rep_pose: None, poses: Vec::new(), children: Vec::new() }];
    for i in 0..n {
        if budget.cancel.is_some_and(|f| f.load(AtomicOrdering::Relaxed)) {
            return Err(PoseInputRefusal::Cancelled {
                phase: CancelPhase::PairwiseDistances,
                completed: pairwise_calls,
            });
        }
        let (h_i, b_i, mut cur) = (heights[i], branches[i], 0usize);
        loop {
            let d_cur = vertices[cur].depth;
            if h_i == d_cur {
                vertices[cur].poses.push(i);
                if vertices[cur].rep_pose.is_none() {
                    vertices[cur].rep_pose = Some(i);
                }
                break;
            }
            let mut hit = None;
            for (slot, &child_vid) in vertices[cur].children.iter().enumerate() {
                let rep = vertices[child_vid]
                    .rep_pose
                    .ok_or_else(|| PoseInputRefusal::EngineError("missing representative".into()))?;
                if d_cur == 0 && branches[rep] != b_i {
                    continue;
                }
                let d_ij = dist_between(rep, i)?;
                let sum = heights[rep]
                    .checked_add(h_i)
                    .and_then(|s| s.checked_sub(d_ij))
                    .ok_or_else(|| PoseInputRefusal::EngineError("tree metric overflow".into()))?;
                if sum < 0 || sum % 2 != 0 {
                    return Err(PoseInputRefusal::EngineError("invalid tree metric parity".into()));
                }
                let lca = sum / 2;
                if lca > heights[rep] || lca > h_i {
                    return Err(PoseInputRefusal::EngineError("invalid LCA depth".into()));
                }
                if lca > d_cur {
                    hit = Some((slot, child_vid, lca));
                    break;
                }
            }
            match hit {
                None => {
                    let vid = vertices.len();
                    vertices.push(TreeVertex { depth: h_i, rep_pose: Some(i), poses: vec![i], children: Vec::new() });
                    vertices[cur].children.push(vid);
                    break;
                }
                Some((slot, child_vid, lca)) => {
                    if lca >= vertices[child_vid].depth {
                        cur = child_vid;
                    } else {
                        let rep = vertices[child_vid].rep_pose;
                        let split = vertices.len();
                        vertices.push(TreeVertex {
                            depth: lca,
                            rep_pose: rep,
                            poses: Vec::new(),
                            children: vec![child_vid],
                        });
                        vertices[cur].children[slot] = split;
                        if h_i == lca {
                            vertices[split].poses.push(i);
                        } else {
                            let vid = vertices.len();
                            vertices.push(TreeVertex {
                                depth: h_i,
                                rep_pose: Some(i),
                                poses: vec![i],
                                children: Vec::new(),
                            });
                            vertices[split].children.push(vid);
                        }
                        break;
                    }
                }
            }
        }
    }

    let distinct_vertices = vertices.len();
    let mut root = build_display_node(0, &vertices, &trace.poses);
    assign_x(&mut root, &mut 0);
    let pose_names = distinct_pose_names(&trace.poses);
    let (mut rows, mut edges, mut jcounts, mut next_vid) = (Vec::new(), Vec::new(), HashMap::new(), 0usize);
    emit_rows(&root, None, trace, &pose_names, &mut jcounts, &mut next_vid, &mut rows, &mut edges);

    Ok(TreeData {
        algorithm_version: ALGORITHM_VERSION,
        piece: trace.piece,
        factor,
        model_id: trace.model_id.clone(),
        menu: trace.menu.clone(),
        start_digest: trace.start_digest.clone(),
        end_digest: trace.end_digest.clone(),
        word: trace.word.clone(),
        word_digest: trace.word_digest.clone(),
        admitted_word_digest: trace.admitted_word_digest.clone(),
        pose_digests: trace.poses.iter().map(|p| p.digest.clone()).collect(),
        pose_visits: trace.poses.iter().map(|p| p.visits.clone()).collect(),
        visit_sequence: trace.visit_sequence.clone(),
        coverage: trace.coverage.clone(),
        costs: TreeCosts {
            distinct_poses: n,
            distinct_vertices,
            pairwise_tree_distance_calls: pairwise_calls,
            rows_emitted: rows.len(),
            edges_emitted: edges.len(),
        },
        rows,
        edges,
    })
}

fn build_display_node(vid: usize, vertices: &[TreeVertex], poses: &[CollectedPose]) -> DisplayNode {
    let v = &vertices[vid];
    let mut children: Vec<DisplayNode> = v.children.iter().map(|&c| build_display_node(c, vertices, poses)).collect();
    let pose_index = match v.poses.as_slice() {
        [] => None,
        &[only] => Some(only),
        many => {
            for &p in many {
                children.push(DisplayNode {
                    depth: v.depth,
                    pose_index: Some(p),
                    least_digest: poses[p].digest.clone(),
                    x: 0,
                    children: Vec::new(),
                });
            }
            None
        }
    };
    children.sort_by(|a, b| a.least_digest.cmp(&b.least_digest));
    let mut least_digest = pose_index.map(|p| poses[p].digest.clone());
    for c in &children {
        if least_digest.as_ref().is_none_or(|cur| c.least_digest < *cur) {
            least_digest = Some(c.least_digest.clone());
        }
    }
    DisplayNode { depth: v.depth, pose_index, least_digest: least_digest.expect("descendant pose"), x: 0, children }
}

fn assign_x(node: &mut DisplayNode, next_leaf_x: &mut u64) -> (u64, u64) {
    if node.children.is_empty() {
        let x = *next_leaf_x;
        *next_leaf_x += 2;
        node.x = x;
        return (x, x);
    }
    let (mut lo, mut hi) = (u64::MAX, 0u64);
    for c in &mut node.children {
        let (a, b) = assign_x(c, next_leaf_x);
        lo = lo.min(a);
        hi = hi.max(b);
    }
    node.x = (lo + hi) / 2;
    (lo, hi)
}

fn distinct_pose_names(poses: &[CollectedPose]) -> Vec<String> {
    for len in [8usize, 12, 16, 64] {
        let mut seen = HashSet::with_capacity(poses.len());
        let names: Vec<String> = poses.iter().map(|p| p.digest.chars().take(len).collect()).collect();
        if names.iter().all(|n| seen.insert(n.as_str())) {
            return names;
        }
    }
    poses.iter().map(|p| p.digest.clone()).collect()
}

#[allow(clippy::too_many_arguments)]
fn emit_rows(
    node: &DisplayNode,
    shared_vid: Option<usize>,
    trace: &PoseTrace,
    pose_names: &[String],
    jcounts: &mut HashMap<u64, usize>,
    next_vid: &mut usize,
    rows: &mut Vec<TreeRow>,
    edges: &mut Vec<[usize; 2]>,
) -> usize {
    let (idx, h) = (rows.len(), node.depth as u64);
    let vertex_id = shared_vid.unwrap_or_else(|| {
        let v = *next_vid;
        *next_vid += 1;
        v
    });
    let (name, piece, visits, pose_digest) = match node.pose_index {
        Some(p) => (
            pose_names[p].clone(),
            vec![trace.piece as u32],
            trace.poses[p].visits.len() as u64,
            Some(trace.poses[p].digest.clone()),
        ),
        None => {
            let ord = jcounts.entry(h).or_insert(0);
            let n = format!("j{h}_{}", *ord);
            *ord += 1;
            (n, Vec::new(), 0, None)
        }
    };
    rows.push(TreeRow { h, name, piece, visits, x: node.x, pose_index: node.pose_index, pose_digest, vertex_id });
    for c in &node.children {
        let child_shared =
            (node.pose_index.is_none() && c.depth == node.depth && c.pose_index.is_some()).then_some(vertex_id);
        edges.push([idx, rows.len()]);
        emit_rows(c, child_shared, trace, pose_names, jcounts, next_vid, rows, edges);
    }
    idx
}

// ----- Rule 7: host-job slot (owner, stop, epoch, <=1 running + <=1 waiting, one answer a request, non-blocking close)

pub struct PoseTreeRequest {
    pub piece: usize,
    pub word: Arc<[Twist]>,
    pub start: State,
    pub factor: TreeFactor,
    pub eval_budget: Option<u64>,
}
#[derive(Debug)]
pub struct PoseTreeCompleted {
    pub job: u64,
    pub trace: PoseTrace,
    pub tree: TreeData,
}
/// The one answer of a request, by its job number.
#[derive(Debug)]
pub enum PoseTreeAnswer {
    Ready(PoseTreeCompleted),
    Refused {
        job: u64,
        refusal: PoseInputRefusal,
    },
    Cancelled {
        job: u64,
    },
    /// The later request `by` took its place before it was done.
    Replaced {
        job: u64,
        by: u64,
    },
}

impl PoseTreeAnswer {
    pub fn job(&self) -> u64 {
        match self {
            Self::Ready(PoseTreeCompleted { job, .. })
            | Self::Refused { job, .. }
            | Self::Cancelled { job }
            | Self::Replaced { job, .. } => *job,
        }
    }
}

pub fn compute_tree(
    ctx: &Context,
    req: &PoseTreeRequest,
    stop: &AtomicBool,
) -> Result<(PoseTrace, TreeData), PoseInputRefusal> {
    let budget = PoseBudget { eval_budget: req.eval_budget, cancel: Some(stop), cancel_after: None };
    let trace = collect_poses(ctx, req.piece, &req.word, &req.start, budget)?;
    let tree = tree_rows(ctx, &trace, req.factor, budget)?;
    Ok((trace, tree))
}

struct RunningJob {
    epoch: u64,
    job: u64,
    request: String,
    stop: Arc<AtomicBool>,
}
enum WaitingWork {
    Direct(PoseTreeRequest),
    Prepared(Box<dyn FnOnce(&Context, &AtomicBool) -> Result<(PoseTrace, TreeData), PoseInputRefusal> + Send>),
}

struct WaitingJob {
    job: u64,
    request: String,
    work: WaitingWork,
}
/// Only the latest request can still be without an answer: it waits, or it runs with the slot's epoch.
#[derive(Default)]
struct JobSlotState {
    /// The number of requests taken, and so the latest one's place among them.
    epoch: u64,
    /// Whether a thread works the slot off: from a start that succeeded until it finds no request waiting.
    working: bool,
    running: Option<RunningJob>,
    waiting: Option<WaitingJob>,
    answer: Option<PoseTreeAnswer>,
}

impl JobSlotState {
    fn holds(&self, job: u64) -> bool {
        self.running.as_ref().is_some_and(|r| r.job == job)
            || self.waiting.as_ref().is_some_and(|w| w.job == job)
            || self.answer.as_ref().is_some_and(|a| a.job() == job)
    }

    /// Stops the latest request and gives its answer, unless that was taken: the one that lies ready, or else that it
    /// was cancelled or replaced by the request `by`.
    fn settle(&mut self, by: Option<u64>) -> Option<PoseTreeAnswer> {
        let waiting = self.waiting.take().map(|w| (w.job, false));
        let latest = self.running.as_ref().filter(|r| r.epoch == self.epoch);
        let running = latest.map(|r| (r.job, r.stop.swap(true, AtomicOrdering::Relaxed)));
        self.answer.take().or_else(|| {
            let (job, cancelled) = waiting.or(running)?;
            Some(match by.filter(|_| !cancelled) {
                Some(by) => PoseTreeAnswer::Replaced { job, by },
                None => PoseTreeAnswer::Cancelled { job },
            })
        })
    }
}

fn lock(state: &Mutex<JobSlotState>) -> MutexGuard<'_, JobSlotState> {
    state.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Works off the waiting requests, one after the other, until none is left.
fn work_off(ctx: &Context, state: &Mutex<JobSlotState>, compute: &Compute) {
    loop {
        let mut s = lock(state);
        let Some(WaitingJob { job, request, work }) = s.waiting.take() else {
            s.working = false;
            return;
        };
        let (epoch, stop) = (s.epoch, Arc::new(AtomicBool::new(false)));
        s.running = Some(RunningJob { epoch, job, request, stop: Arc::clone(&stop) });
        drop(s);

        let outcome = catch_unwind(AssertUnwindSafe(|| match work {
            WaitingWork::Direct(req) => compute(ctx, &req, &stop),
            WaitingWork::Prepared(run) => run(ctx, &stop),
        }))
        .unwrap_or_else(|panic| {
            let text = panic.downcast_ref::<String>().map(String::as_str);
            let text = text.or_else(|| panic.downcast_ref::<&str>().copied()).unwrap_or("no message");
            Err(PoseInputRefusal::EngineError(format!("the pose tree's computation panicked: {text}")))
        });
        let mut s = lock(state);
        s.running = None;
        if epoch == s.epoch {
            s.answer = Some(match outcome {
                _ if stop.load(AtomicOrdering::Relaxed) => PoseTreeAnswer::Cancelled { job },
                Ok((trace, tree)) => PoseTreeAnswer::Ready(PoseTreeCompleted { job, trace, tree }),
                Err(refusal) => PoseTreeAnswer::Refused { job, refusal },
            });
        }
    }
}

type Work = Box<dyn FnOnce() + Send>;
type Compute =
    dyn Fn(&Context, &PoseTreeRequest, &AtomicBool) -> Result<(PoseTrace, TreeData), PoseInputRefusal> + Send + Sync;

fn start_thread(work: Work) -> std::io::Result<()> {
    std::thread::Builder::new().name("c600-pose-tree-job".into()).spawn(work).map(drop)
}

/// The tree jobs of one `owner` of the host's job list. The caller numbers each request, and each gets exactly one
/// answer: from [`PoseTreeJobs::take_answer`], or from the call that ends it, which is the next
/// [`PoseTreeJobs::submit`] or [`PoseTreeJobs::close`]. Dropping the slot closes it and lets its answer go.
pub struct PoseTreeJobs {
    ctx: Arc<Context>,
    owner: u32,
    state: Arc<Mutex<JobSlotState>>,
    start: fn(Work) -> std::io::Result<()>,
    compute: Arc<Compute>,
}

impl PoseTreeJobs {
    pub fn new(ctx: Arc<Context>, owner: u32) -> Self {
        PoseTreeJobs { ctx, owner, state: Arc::default(), start: start_thread, compute: Arc::new(compute_tree) }
    }
    pub fn owner(&self) -> u32 {
        self.owner
    }

    /// Takes the request `job` in place of the one before it, whose answer it gives back unless that was taken. A
    /// refusal is this request's own answer, and the slot is as it was.
    pub fn submit(&self, job: u64, req: PoseTreeRequest) -> Result<Option<PoseTreeAnswer>, PoseInputRefusal> {
        let request = format!("piece:{}:len:{}:{}", req.piece, req.word.len(), req.factor.as_str());
        self.enqueue(job, request, WaitingWork::Direct(req))
    }

    /// Takes a prepared worker closure under `job` on the same slot and worker thread, keeping O(word) work off the
    /// caller's thread.
    pub fn submit_work<F>(
        &self,
        job: u64,
        request: String,
        work: F,
    ) -> Result<Option<PoseTreeAnswer>, PoseInputRefusal>
    where
        F: FnOnce(&Context, &AtomicBool) -> Result<(PoseTrace, TreeData), PoseInputRefusal> + Send + 'static,
    {
        self.enqueue(job, request, WaitingWork::Prepared(Box::new(work)))
    }

    fn enqueue(&self, job: u64, request: String, work: WaitingWork) -> Result<Option<PoseTreeAnswer>, PoseInputRefusal> {
        let mut s = lock(&self.state);
        if s.holds(job) {
            return Err(PoseInputRefusal::JobNumberInUse { job });
        }
        if !s.working {
            // The thread waits for the lock, so it finds the request.
            let (ctx, state, compute) = (Arc::clone(&self.ctx), Arc::clone(&self.state), Arc::clone(&self.compute));
            (self.start)(Box::new(move || work_off(&ctx, &state, &*compute)))
                .map_err(|e| PoseInputRefusal::EngineError(format!("failed to start pose-tree job: {e}")))?;
            s.working = true;
        }
        let previous = s.settle(Some(job));
        s.epoch += 1;
        s.waiting = Some(WaitingJob { job, request, work });
        Ok(previous)
    }

    /// Whether `job` is currently running or waiting in this slot.
    pub fn holds_live(&self, job: u64) -> bool {
        let s = lock(&self.state);
        s.running.as_ref().is_some_and(|r| r.job == job) || s.waiting.as_ref().is_some_and(|w| w.job == job)
    }

    /// Whether `job` is running or waiting, or has an answer that nobody took yet.
    pub fn holds(&self, job: u64) -> bool {
        lock(&self.state).holds(job)
    }

    /// Cancels the request `job` and says whether that ended it: [`PoseTreeJobs::take_answer`] then gives
    /// [`PoseTreeAnswer::Cancelled`], for a running one when its computation has stopped. A request that has its
    /// answer, or was cancelled before, is not live.
    pub fn cancel(&self, job: u64) -> bool {
        let mut s = lock(&self.state);
        if s.waiting.as_ref().is_some_and(|w| w.job == job) {
            s.answer = s.settle(None);
            return true;
        }
        let latest = s.running.as_ref().filter(|r| r.epoch == s.epoch && r.job == job);
        latest.is_some_and(|r| !r.stop.swap(true, AtomicOrdering::Relaxed))
    }

    /// The rows of the host's job list. A running job stays listed until its computation has stopped.
    pub fn jobs(&self) -> Vec<JobRow> {
        let s = lock(&self.state);
        let row = |job: u64, request: &str, running| JobRow {
            owner: self.owner,
            job,
            command: format!("pose_tree/{job}"),
            request: request.to_owned(),
            row: None,
            running,
            progress: None,
        };
        let running = s.running.iter().map(|r| row(r.job, &r.request, true));
        running.chain(s.waiting.iter().map(|w| row(w.job, &w.request, false))).collect()
    }

    pub fn take_answer(&self) -> Option<PoseTreeAnswer> {
        lock(&self.state).answer.take()
    }

    /// Ends the slot without waiting for the computation, and gives the latest request's answer unless it was taken.
    pub fn close(self) -> Option<PoseTreeAnswer> {
        self.shut()
    }

    fn shut(&self) -> Option<PoseTreeAnswer> {
        let mut s = lock(&self.state);
        let last = s.settle(None);
        s.epoch += 1;
        last
    }
}

impl Drop for PoseTreeJobs {
    fn drop(&mut self) {
        self.shut();
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;
    use std::sync::{mpsc, OnceLock};
    use std::time::{Duration, Instant};

    use c600_jumble::model::NP;

    use crate::results::{M6H_JOB_RESEARCH, M6H_JOB_VIEW};

    use super::*;

    const LONG: Duration = Duration::from_secs(60);

    fn context() -> Arc<Context> {
        static CONTEXT: OnceLock<Arc<Context>> = OnceLock::new();
        let load = || Context::load(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../assets")).unwrap();
        Arc::clone(CONTEXT.get_or_init(|| Arc::new(load())))
    }

    fn request(piece: usize) -> PoseTreeRequest {
        let (word, start) = (Arc::from([]), State::new(None));
        PoseTreeRequest { piece, word, start, factor: TreeFactor::Left, eval_budget: None }
    }

    fn wait_until<T>(what: &str, mut ready: impl FnMut() -> Option<T>) -> T {
        let until = Instant::now() + LONG;
        loop {
            if let Some(found) = ready() {
                return found;
            }
            assert!(Instant::now() < until, "{what} did not come");
            std::thread::yield_now();
        }
    }

    /// Holds each computation of a slot from its beginning until the test lets it go on.
    struct Gate {
        begun: mpsc::Receiver<()>,
        go_on: mpsc::Sender<()>,
    }

    impl Gate {
        fn begun(&self) {
            self.begun.recv_timeout(LONG).expect("a computation begins");
        }
        fn open(&self) {
            self.go_on.send(()).expect("a computation is held");
        }
    }

    fn gated(owner: u32) -> (PoseTreeJobs, Gate) {
        let ((begin, begun), (go_on, held)) = (mpsc::channel(), mpsc::channel());
        let held = Mutex::new(held);
        let mut jobs = PoseTreeJobs::new(context(), owner);
        jobs.compute = Arc::new(move |ctx, req, stop| {
            let _ = begin.send(());
            // A test that has ended lets go as well.
            let _ = held.lock().unwrap().recv();
            compute_tree(ctx, req, stop)
        });
        (jobs, Gate { begun, go_on })
    }

    fn said(answer: Option<PoseTreeAnswer>) -> String {
        match answer {
            Some(PoseTreeAnswer::Ready(done)) => format!("{} ready", done.job),
            Some(PoseTreeAnswer::Refused { job, refusal }) => format!("{job} {}", refusal.code()),
            Some(PoseTreeAnswer::Cancelled { job }) => format!("{job} cancelled"),
            Some(PoseTreeAnswer::Replaced { job, by }) => format!("{job} replaced by {by}"),
            None => "none".into(),
        }
    }

    /// The jobs that a slot lists, and whether each runs.
    fn listed(jobs: &PoseTreeJobs) -> Vec<(u64, bool)> {
        jobs.jobs().iter().map(|row| (row.job, row.running)).collect()
    }

    /// The slot answers each request once, whether it is replaced or cancelled while it runs, done, refused or closed,
    /// and a running one stays listed until its computation has stopped.
    #[test]
    fn every_request_gets_exactly_one_answer() {
        let (jobs, gate) = gated(M6H_JOB_VIEW);
        let submit = |job, piece| said(jobs.submit(job, request(piece)).unwrap());
        let next = |job| said(Some(wait_until(&format!("the answer of {job}"), || jobs.take_answer())));

        assert_eq!(submit(40, 0), "none");
        gate.begun();
        assert_eq!(submit(7, 0), "40 replaced by 7", "a running one");
        assert_eq!(listed(&jobs), [(40, true), (7, false)]);
        assert!(!jobs.cancel(40), "a replaced one has its answer");
        gate.open();
        gate.begun();
        assert_eq!(listed(&jobs), [(7, true)]);
        assert!(jobs.cancel(7) && !jobs.cancel(7) && !jobs.cancel(8), "a running one is cancelled once");
        assert_eq!((said(jobs.take_answer()), listed(&jobs)), ("none".into(), vec![(7, true)]), "it has not stopped");
        gate.open();
        assert_eq!(next(7), "7 cancelled");

        assert_eq!(submit(8, 0), "none");
        gate.begun();
        assert!(jobs.cancel(8));
        assert_eq!(submit(9, 0), "8 cancelled", "not replaced: it was cancelled");
        gate.open();
        gate.begun();
        gate.open();
        assert_eq!(next(9), "9 ready");
        assert!(!jobs.cancel(9) && jobs.take_answer().is_none());

        assert_eq!(submit(10, NP), "none");
        gate.begun();
        gate.open();
        assert_eq!(next(10), "10 pose_input:invalid_piece");
        assert_eq!(submit(11, 0), "none");
        gate.begun();
        gate.open();
        wait_until("the end of 11", || jobs.jobs().is_empty().then_some(()));
        assert_eq!(submit(12, 0), "11 ready", "an answer nobody took is not lost");
        gate.begun();
        assert_eq!(said(jobs.close()), "12 cancelled", "closing does not wait for the computation");
    }

    /// A waiting request is replaced or cancelled at once, although the one before it still winds down.
    #[test]
    fn a_waiting_request_is_answered_without_waiting() {
        let (jobs, gate) = gated(M6H_JOB_VIEW);
        let submit = |job| said(jobs.submit(job, request(0)).unwrap());
        assert_eq!(submit(1), "none");
        gate.begun();
        for job in 2..=50 {
            assert_eq!(submit(job), format!("{} replaced by {job}", job - 1));
        }
        assert_eq!(listed(&jobs), [(1, true), (50, false)]);
        assert!(jobs.cancel(50));
        assert_eq!((said(jobs.take_answer()), listed(&jobs)), ("50 cancelled".into(), vec![(1, true)]));
        gate.open();
        wait_until("the end of 1", || jobs.jobs().is_empty().then_some(()));
        assert!(jobs.close().is_none(), "every answer was taken");
    }

    /// The host's job list knows a job by its owner and number, so the slot takes both from the caller and refuses a
    /// number that it still holds. That refusal is the answer; the job that has the number goes on.
    #[test]
    fn the_caller_gives_the_number_and_the_owner() {
        let ((views, view_gate), (research, research_gate)) = (gated(M6H_JOB_VIEW), gated(M6H_JOB_RESEARCH));
        views.submit(501, request(0)).unwrap();
        research.submit(90, request(0)).unwrap();
        view_gate.begun();
        research_gate.begun();
        let row = |jobs: &PoseTreeJobs| {
            let rows = jobs.jobs();
            assert_eq!(rows.len(), 1);
            (rows[0].owner, rows[0].job, rows[0].command.clone(), rows[0].running)
        };
        assert_eq!(row(&views), (M6H_JOB_VIEW, 501, "pose_tree/501".into(), true));
        assert_eq!(row(&research), (M6H_JOB_RESEARCH, 90, "pose_tree/90".into(), true));
        let refused = views.submit(501, request(0)).unwrap_err();
        assert_eq!(refused, PoseInputRefusal::JobNumberInUse { job: 501 });
        assert_eq!(listed(&views), [(501, true)]);
        view_gate.open();
        assert_eq!(said(Some(wait_until("the answer of 501", || views.take_answer()))), "501 ready");
    }

    /// A thread that does not start is the refusal of its request. The slot holds nothing of it, keeps the answer that
    /// lay ready, and takes the next request.
    #[test]
    fn a_thread_that_does_not_start_leaves_the_slot_as_it_was() {
        let mut jobs = PoseTreeJobs::new(context(), M6H_JOB_VIEW);
        lock(&jobs.state).answer = Some(PoseTreeAnswer::Cancelled { job: 1 });
        jobs.start = |_| Err(std::io::Error::other("no thread"));
        let refusal = jobs.submit(2, request(0)).unwrap_err();
        assert_eq!(refusal, PoseInputRefusal::EngineError("failed to start pose-tree job: no thread".into()));
        assert!(jobs.jobs().is_empty());
        jobs.start = start_thread;
        assert_eq!(said(jobs.submit(2, request(0)).unwrap()), "1 cancelled");
        assert_eq!(said(Some(wait_until("the answer of 2", || jobs.take_answer()))), "2 ready");
    }
}
