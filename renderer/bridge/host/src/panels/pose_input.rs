//! Exact pose-history collector and Bruhat-Tits tree builder for one piece (K2 V1-04).
//!
//! This is an observation-only research input builder: it streams admitted prefixes of a finite twist word, retains
//! only the named piece's exact 4×4 rotation matrices (never a full puzzle state per prefix), stops at the first
//! refused step with explicit coverage, reconstructs the exact rooted tree of visited poses on the selected
//! Bruhat-Tits factor (`TreeFactor::Left` by default, matching EJ height, or `TreeFactor::Right`), and emits typed
//! `c600_run::value::Value` arguments for Part A's single canonical view record (`crate::panels::record`).
//!
//! **Caller contract**: the caller must run [`collect_poses`] and [`tree_rows`] off the frame thread with an
//! `eval_budget` and cancel flag (or via [`PoseTreeWorker`]) and discard any cancelled or superseded result.
//!
//! Everything uses exact arithmetic over Q(√5) and integers; no floating-point value decides any topology, ordering,
//! or coordinate. It never searches for a descent, ranks moves, or suggests a turn.

#![forbid(unsafe_code)]

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fmt;
use std::sync::atomic::{AtomicBool, Ordering as AtomicOrdering};
use std::sync::mpsc::{self, Receiver, Sender, TryRecvError};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::JoinHandle;

use c600_digest::sha256_hex;
use c600_jumble::model::NP;
use c600_jumble::observe;
use c600_jumble::q5::{matmul, matrix_compact, transpose, Mat4};
use c600_jumble::state::{State, Status};
use c600_jumble::twist::Twist;
use c600_jumble::Context;
use c600_kernel::json::{self, Value as JsonValue};
use c600_run::value::Value as RunValue;

use super::publication::PublicationInputs;
use super::record::{decode, record_value};

/// Algorithm version stamped into the run record.
pub const ALGORITHM_VERSION: &str = "pose-tree/1";
/// Maximum distinct poses admitted by this research construction.
pub const MAX_DISTINCT_POSES: usize = 256;
/// Maximum visited prefixes (including the initial pose at prefix 0).
pub const MAX_PREFIXES: usize = 4_096;

/// Which Bruhat-Tits tree factor to project onto.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum TreeFactor {
    /// Left quaternion factor (default, matching EJ height).
    #[default]
    Left,
    /// Right quaternion factor.
    Right,
}

impl TreeFactor {
    pub fn as_str(self) -> &'static str {
        match self {
            TreeFactor::Left => "left",
            TreeFactor::Right => "right",
        }
    }
}

/// Phase in which cooperative cancellation stopped long work.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CancelPhase {
    CollectPrefixes,
    ObservePoses,
    PairwiseDistances,
}

impl CancelPhase {
    pub fn as_str(self) -> &'static str {
        match self {
            CancelPhase::CollectPrefixes => "collect_prefixes",
            CancelPhase::ObservePoses => "observe_poses",
            CancelPhase::PairwiseDistances => "pairwise_distances",
        }
    }
}

/// Cooperative cancellation and exact evaluation budget for [`collect_poses`] and [`tree_rows`], matching
/// `c600_jumble::state::State::apply`'s `budget: Option<u64>` and `c600_jumble::observe::Batch`'s `cancel_after`
/// convention.
#[derive(Clone, Copy, Debug, Default)]
pub struct PoseBudget<'a> {
    /// Per-twist exact evaluation budget passed to `c600_jumble::state::State::apply`.
    pub eval_budget: Option<u64>,
    /// Shared cooperative cancel flag checked between prefixes, pose observations and pair queries.
    pub cancel: Option<&'a AtomicBool>,
    /// Optional deterministic cancellation hook after this many units in the active phase (like `observe::Batch`).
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
        self.cancel.is_some_and(|flag| flag.load(AtomicOrdering::Relaxed))
            || self.cancel_after.is_some_and(|limit| (completed as u64) >= limit)
    }
}

/// Typed refusal returned whenever inputs exceed declared bounds, invariants fail, coverage is incomplete for
/// complete-only drawing, or work is cancelled. A refusal never resembles a completed tree or trace.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PoseInputRefusal {
    /// Piece ID is outside `0..NP`.
    InvalidPiece { piece: usize, max: usize },
    /// The input word implies more than [`MAX_PREFIXES`] visited prefixes.
    PrefixLimitExceeded { limit: usize, requested_prefixes: usize },
    /// More than [`MAX_DISTINCT_POSES`] distinct poses were encountered.
    DistinctPoseLimitExceeded { limit: usize, prefix_index: usize, distinct_seen: usize },
    /// A reached twist failed exact rotation/grip validation or had an inconsistent cached K⁺ index.
    InvalidTwist { step_index: usize, reason: String },
    /// `tree_rows` received a trace with no poses.
    EmptyTrace,
    /// Public trace inputs violated canonical digest, uniqueness, visit-partition or coverage invariants.
    InvalidTrace(String),
    /// Ordinary complete-only drawing was requested for an incomplete (refused) trace.
    IncompleteCoverage { word_len: usize, admitted_steps: usize, stopped_at: StoppedStep },
    /// Cooperative cancellation stopped the operation before completion.
    Cancelled { phase: CancelPhase, completed: usize },
    /// An engine or observation invariant failed.
    EngineError(String),
}

impl PoseInputRefusal {
    pub fn code(&self) -> &'static str {
        match self {
            PoseInputRefusal::InvalidPiece { .. } => "pose_input:invalid_piece",
            PoseInputRefusal::PrefixLimitExceeded { .. } => "pose_input:prefix_limit_exceeded",
            PoseInputRefusal::DistinctPoseLimitExceeded { .. } => "pose_input:distinct_pose_limit_exceeded",
            PoseInputRefusal::InvalidTwist { .. } => "pose_input:invalid_twist",
            PoseInputRefusal::EmptyTrace => "pose_input:empty_trace",
            PoseInputRefusal::InvalidTrace(_) => "pose_input:invalid_trace",
            PoseInputRefusal::IncompleteCoverage { .. } => "pose_input:incomplete_coverage",
            PoseInputRefusal::Cancelled { .. } => "pose_input:cancelled",
            PoseInputRefusal::EngineError(_) => "pose_input:engine_error",
        }
    }
}

impl fmt::Display for PoseInputRefusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            PoseInputRefusal::InvalidPiece { piece, max } => {
                write!(f, "piece {piece} is out of range (must be in 0..={max})")
            }
            PoseInputRefusal::PrefixLimitExceeded { limit, requested_prefixes } => {
                write!(f, "word requires {requested_prefixes} prefixes, exceeding limit {limit}")
            }
            PoseInputRefusal::DistinctPoseLimitExceeded { limit, prefix_index, distinct_seen } => {
                write!(
                    f,
                    "distinct poses reached {distinct_seen} at prefix {prefix_index}, exceeding limit {limit}"
                )
            }
            PoseInputRefusal::InvalidTwist { step_index, reason } => {
                write!(f, "invalid twist at step {step_index}: {reason}")
            }
            PoseInputRefusal::EmptyTrace => write!(f, "pose trace has no poses"),
            PoseInputRefusal::InvalidTrace(msg) => write!(f, "invalid pose trace: {msg}"),
            PoseInputRefusal::IncompleteCoverage { word_len, admitted_steps, stopped_at } => {
                write!(
                    f,
                    "incomplete coverage ({admitted_steps}/{word_len} admitted, stopped at step {} with {}); refuse complete-only drawing",
                    stopped_at.step_index,
                    stopped_at.status.as_str()
                )
            }
            PoseInputRefusal::Cancelled { phase, completed } => {
                write!(f, "cancelled during {} after {completed} units", phase.as_str())
            }
            PoseInputRefusal::EngineError(msg) => write!(f, "engine error: {msg}"),
        }
    }
}

impl std::error::Error for PoseInputRefusal {}

/// Pinned menu identity bound into trace and run provenance (`None` in free mode).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MenuProvenance {
    pub name: String,
    pub identity: String,
    pub order: String,
}

/// One ordered twist step retained as an immutable replayable provenance reference (including any refused suffix).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WordStep {
    pub grip: usize,
    pub matrix_compact: String,
    pub matrix_digest: String,
}

/// First refused twist that stopped streaming a word.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StoppedStep {
    /// Zero-based index into the input word.
    pub step_index: usize,
    pub grip: usize,
    pub status: Status,
    pub code: Option<String>,
    pub message: Option<String>,
}

/// How far `collect_poses` walked along the input word.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Coverage {
    /// Total twists supplied in the word.
    pub word_len: usize,
    /// Number of leading twists admitted (applied).
    pub admitted_steps: usize,
    /// Total prefixes visited (`admitted_steps + 1`, counting prefix 0 = start state).
    pub visited_prefixes: usize,
    /// `true` iff every twist in the word was admitted.
    pub complete: bool,
    /// Details of the first refused step when `complete == false`.
    pub stopped_at: Option<StoppedStep>,
}

impl Coverage {
    /// Compact machine-readable coverage tag bound into `PublicationInputs` (`input:coverage`).
    pub fn tag(&self) -> String {
        match &self.stopped_at {
            None => format!("complete:{}/{}", self.admitted_steps, self.word_len),
            Some(stop) => format!(
                "incomplete:{}/{}:step_{}:{}",
                self.admitted_steps,
                self.word_len,
                stop.step_index,
                stop.status.as_str()
            ),
        }
    }

    /// Typed `c600_run::value::Value` representation of coverage passed alongside drawing arguments.
    pub fn to_run_value(&self) -> RunValue {
        let stopped_step = match &self.stopped_at {
            None => RunValue::list(vec![]),
            Some(stop) => RunValue::list(vec![RunValue::int(stop.step_index as i64)]),
        };
        let stopped_status = match &self.stopped_at {
            None => String::new(),
            Some(stop) => stop.status.as_str().to_owned(),
        };
        RunValue::record(vec![
            ("admitted_steps", RunValue::int(self.admitted_steps as i64)),
            ("complete", RunValue::Bool(self.complete)),
            ("stopped_status", RunValue::text(&stopped_status)),
            ("stopped_step", stopped_step),
            ("visited_prefixes", RunValue::int(self.visited_prefixes as i64)),
            ("word_len", RunValue::int(self.word_len as i64)),
        ])
    }
}

/// One distinct exact pose of the tracked piece.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CollectedPose {
    /// First-discovery index (0..distinct_poses).
    pub id: usize,
    /// Exact 4×4 rotation matrix over Q(√5).
    pub matrix: Mat4,
    /// Canonical 64-hex SHA-256 digest of `matrix_compact(&matrix)`.
    pub digest: String,
    /// K⁺ index when the pose lies on the lattice, else `None`.
    pub lattice_kidx: Option<u16>,
    /// Chronological prefix indices (0..visited_prefixes) at which the piece held this pose.
    pub visits: Vec<usize>,
}

/// Sealed exact pose history of one piece along the admitted prefixes of a finite word, with full input provenance.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PoseTrace {
    piece: usize,
    model_id: String,
    menu: Option<MenuProvenance>,
    start_digest: String,
    word: Vec<WordStep>,
    word_digest: String,
    admitted_word_digest: String,
    poses: Vec<CollectedPose>,
    /// Chronological pose IDs for every visited prefix `0..coverage.visited_prefixes`.
    visit_sequence: Vec<usize>,
    coverage: Coverage,
}

impl PoseTrace {
    /// Constructs a validated [`PoseTrace`] from explicit parts, enforcing every canonical digest, uniqueness,
    /// visit-partition, limit and coverage invariant before returning.
    #[allow(clippy::too_many_arguments)]
    pub fn from_parts(
        piece: usize,
        model_id: String,
        menu: Option<MenuProvenance>,
        start_digest: String,
        word: Vec<WordStep>,
        poses: Vec<CollectedPose>,
        visit_sequence: Vec<usize>,
        coverage: Coverage,
    ) -> Result<PoseTrace, PoseInputRefusal> {
        let word_digest = digest_word_steps(&word);
        let admitted_slice = word.get(..coverage.admitted_steps).unwrap_or(&[]);
        let admitted_word_digest = digest_word_steps(admitted_slice);
        let trace = PoseTrace {
            piece,
            model_id,
            menu,
            start_digest,
            word,
            word_digest,
            admitted_word_digest,
            poses,
            visit_sequence,
            coverage,
        };
        validate_trace(&trace)?;
        Ok(trace)
    }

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

fn is_sha256_hex(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// Canonical model identity digest over `ctx.model.identity`.
pub fn model_identity_digest(ctx: &Context) -> String {
    let mut entries = ctx.model.identity.clone();
    entries.sort();
    let arr = JsonValue::Array(
        entries
            .into_iter()
            .map(|(k, v)| JsonValue::Array(vec![JsonValue::String(k), JsonValue::String(v)]))
            .collect(),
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

fn validate_trace(trace: &PoseTrace) -> Result<(), PoseInputRefusal> {
    if trace.piece >= NP {
        return Err(PoseInputRefusal::InvalidPiece { piece: trace.piece, max: NP - 1 });
    }
    if !is_sha256_hex(&trace.model_id) || !is_sha256_hex(&trace.start_digest) {
        return Err(PoseInputRefusal::InvalidTrace("model_id and start_digest must be 64-hex SHA-256 digests".into()));
    }
    if trace.poses.is_empty() {
        return Err(PoseInputRefusal::EmptyTrace);
    }
    if trace.poses.len() > MAX_DISTINCT_POSES {
        return Err(PoseInputRefusal::DistinctPoseLimitExceeded {
            limit: MAX_DISTINCT_POSES,
            prefix_index: trace.coverage.visited_prefixes.saturating_sub(1),
            distinct_seen: trace.poses.len(),
        });
    }
    let max_req = trace
        .coverage
        .visited_prefixes
        .max(trace.visit_sequence.len())
        .max(trace.coverage.word_len.saturating_add(1))
        .max(trace.word.len().saturating_add(1));
    if max_req > MAX_PREFIXES {
        return Err(PoseInputRefusal::PrefixLimitExceeded { limit: MAX_PREFIXES, requested_prefixes: max_req });
    }
    if trace.word.len() != trace.coverage.word_len {
        return Err(PoseInputRefusal::InvalidTrace(format!(
            "word length {} disagrees with coverage.word_len {}",
            trace.word.len(),
            trace.coverage.word_len
        )));
    }
    if trace.coverage.admitted_steps > trace.coverage.word_len {
        return Err(PoseInputRefusal::InvalidTrace(format!(
            "admitted_steps {} exceeds word_len {}",
            trace.coverage.admitted_steps, trace.coverage.word_len
        )));
    }
    if trace.coverage.visited_prefixes != trace.coverage.admitted_steps + 1 {
        return Err(PoseInputRefusal::InvalidTrace(format!(
            "visited_prefixes {} must equal admitted_steps + 1 ({})",
            trace.coverage.visited_prefixes,
            trace.coverage.admitted_steps + 1
        )));
    }
    if trace.visit_sequence.len() != trace.coverage.visited_prefixes {
        return Err(PoseInputRefusal::InvalidTrace(format!(
            "visit_sequence length {} disagrees with visited_prefixes {}",
            trace.visit_sequence.len(),
            trace.coverage.visited_prefixes
        )));
    }
    if trace.coverage.complete {
        if trace.coverage.admitted_steps != trace.coverage.word_len || trace.coverage.stopped_at.is_some() {
            return Err(PoseInputRefusal::InvalidTrace(
                "complete coverage cannot have un-admitted steps or stopped_at".into(),
            ));
        }
    } else {
        let Some(stop) = &trace.coverage.stopped_at else {
            return Err(PoseInputRefusal::InvalidTrace("incomplete coverage requires stopped_at details".into()));
        };
        if stop.step_index != trace.coverage.admitted_steps || stop.step_index >= trace.coverage.word_len {
            return Err(PoseInputRefusal::InvalidTrace(format!(
                "stopped_at.step_index {} is inconsistent with admitted_steps {} / word_len {}",
                stop.step_index, trace.coverage.admitted_steps, trace.coverage.word_len
            )));
        }
        if stop.status == Status::Admissible {
            return Err(PoseInputRefusal::InvalidTrace("stopped_at cannot carry Admissible status".into()));
        }
    }
    if digest_word_steps(&trace.word) != trace.word_digest {
        return Err(PoseInputRefusal::InvalidTrace("word_digest disagrees with ordered word".into()));
    }
    if digest_word_steps(&trace.word[..trace.coverage.admitted_steps]) != trace.admitted_word_digest {
        return Err(PoseInputRefusal::InvalidTrace("admitted_word_digest disagrees with admitted prefix".into()));
    }

    // Validate pose digests, uniqueness, visit bounds and exact partition of 0..visited_prefixes.
    let n_poses = trace.poses.len();
    let n_prefixes = trace.coverage.visited_prefixes;
    let mut seen_digests = HashSet::with_capacity(n_poses);
    let mut covered_prefix = vec![false; n_prefixes];
    let mut total_visits = 0usize;

    for (idx, pose) in trace.poses.iter().enumerate() {
        if pose.id != idx {
            return Err(PoseInputRefusal::InvalidTrace(format!(
                "pose at index {idx} has mismatched id {}",
                pose.id
            )));
        }
        if !is_sha256_hex(&pose.digest) {
            return Err(PoseInputRefusal::InvalidTrace(format!(
                "pose {idx} digest is not a 64-character lowercase hex SHA-256"
            )));
        }
        let expected_digest = sha256_hex(matrix_compact(&pose.matrix).as_bytes());
        if pose.digest != expected_digest {
            return Err(PoseInputRefusal::InvalidTrace(format!(
                "pose {idx} digest does not match canonical matrix_compact digest"
            )));
        }
        if !seen_digests.insert(pose.digest.as_str()) {
            return Err(PoseInputRefusal::InvalidTrace(format!("duplicate pose digest at pose {idx}")));
        }
        if pose.visits.is_empty() {
            return Err(PoseInputRefusal::InvalidTrace(format!("pose {idx} has empty visits")));
        }
        total_visits = total_visits
            .checked_add(pose.visits.len())
            .ok_or_else(|| PoseInputRefusal::InvalidTrace("visit count overflow".into()))?;
        if total_visits > MAX_PREFIXES {
            return Err(PoseInputRefusal::PrefixLimitExceeded {
                limit: MAX_PREFIXES,
                requested_prefixes: total_visits,
            });
        }
        let mut prev_visit: Option<usize> = None;
        for &v in &pose.visits {
            if v >= n_prefixes {
                return Err(PoseInputRefusal::InvalidTrace(format!(
                    "pose {idx} visit {v} is outside 0..{n_prefixes}"
                )));
            }
            if prev_visit.is_some_and(|p| v <= p) {
                return Err(PoseInputRefusal::InvalidTrace(format!(
                    "pose {idx} has duplicate or unsorted visit {v}"
                )));
            }
            prev_visit = Some(v);
            if covered_prefix[v] {
                return Err(PoseInputRefusal::InvalidTrace(format!(
                    "prefix {v} is claimed by more than one pose"
                )));
            }
            if trace.visit_sequence[v] != idx {
                return Err(PoseInputRefusal::InvalidTrace(format!(
                    "visit_sequence[{v}] = {} disagrees with pose {idx}",
                    trace.visit_sequence[v]
                )));
            }
            covered_prefix[v] = true;
        }
    }
    if total_visits != n_prefixes || covered_prefix.iter().any(|&c| !c) {
        return Err(PoseInputRefusal::InvalidTrace(
            "pose visits do not form a complete partition of 0..visited_prefixes".into(),
        ));
    }
    for (prefix, &pid) in trace.visit_sequence.iter().enumerate() {
        if pid >= n_poses {
            return Err(PoseInputRefusal::InvalidTrace(format!(
                "visit_sequence[{prefix}] references pose {pid} outside 0..{n_poses}"
            )));
        }
    }
    Ok(())
}

/// Costs recorded for the tree construction run record.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TreeCosts {
    pub distinct_poses: usize,
    pub distinct_vertices: usize,
    pub pairwise_tree_distance_calls: usize,
    pub rows_emitted: usize,
    pub edges_emitted: usize,
}

/// One row of the drawn tree, matching `DESIGN.md`'s `heightmap.6cs` record schema plus exact provenance.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TreeRow {
    pub h: u64,
    pub name: String,
    pub piece: Vec<u32>,
    pub visits: u64,
    pub x: u64,
    /// Index into `PoseTrace::poses` for an occupied pose mark, or `None` for a synthetic junction.
    pub pose_index: Option<usize>,
    /// Exact pose digest for an occupied pose mark, or `None` for a synthetic junction.
    pub pose_digest: Option<String>,
    /// Canonical DFS-assigned tree vertex ID (coincident poses share the same `vertex_id`).
    pub vertex_id: usize,
}

impl TreeRow {
    /// True for synthetic junctions (unoccupied branch points, unoccupied root, or shared-vertex hubs).
    pub fn is_synthetic(&self) -> bool {
        self.pose_index.is_none()
    }

    /// Typed `c600_run::value::Value` row `{ h, name, piece, visits, x }` for `heightmap.6cs::draw`.
    pub fn to_run_value(&self) -> RunValue {
        RunValue::record(vec![
            ("h", RunValue::int(self.h as i64)),
            ("name", RunValue::text(&self.name)),
            ("piece", RunValue::list(self.piece.iter().map(|&p| RunValue::int(p as i64)).collect())),
            ("visits", RunValue::int(self.visits as i64)),
            ("x", RunValue::int(self.x as i64)),
        ])
    }

    /// Typed `c600_run::value::Value` row `{ h, name, piece, status, visits, x }` for partial/coverage-aware drawing.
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

/// Typed drawing arguments handed from Part B to Part A / script views, always carrying explicit coverage so a refused
/// word never produces identical arguments to a completed word with the same admitted prefixes (V1B-01, V1B-02).
#[derive(Clone, Debug)]
pub struct TreeDrawArgs {
    pub rows: RunValue,
    pub edges: RunValue,
    pub coverage: Coverage,
    pub coverage_value: RunValue,
}

/// Complete output of [`tree_rows`]: exact rows, edges, full input/visit provenance, coverage and costs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TreeData {
    pub algorithm_version: &'static str,
    pub piece: usize,
    pub factor: TreeFactor,
    pub model_id: String,
    pub menu: Option<MenuProvenance>,
    pub start_digest: String,
    pub word: Vec<WordStep>,
    pub word_digest: String,
    pub admitted_word_digest: String,
    pub pose_digests: Vec<String>,
    pub pose_visits: Vec<Vec<usize>>,
    pub visit_sequence: Vec<usize>,
    pub coverage: Coverage,
    pub costs: TreeCosts,
    pub rows: Vec<TreeRow>,
    pub edges: Vec<[usize; 2]>,
}

impl TreeData {
    /// Typed `(rows, edges, coverage)` arguments for `heightmap.6cs::draw` and Part A.
    /// No second JSON form exists; coverage is always attached so incomplete traces cannot impersonate complete runs.
    pub fn draw_args(&self) -> TreeDrawArgs {
        let rows = RunValue::list(self.rows.iter().map(TreeRow::to_run_value).collect());
        let edges = RunValue::list(
            self.edges
                .iter()
                .map(|&[p, c]| RunValue::list(vec![RunValue::int(p as i64), RunValue::int(c as i64)]))
                .collect(),
        );
        TreeDrawArgs {
            rows,
            edges,
            coverage: self.coverage.clone(),
            coverage_value: self.coverage.to_run_value(),
        }
    }

    /// Builds a typed Part A V1-03 `c600_run::value::Value` height record for a COMPLETE trace.
    ///
    /// Refuses incomplete traces with [`PoseInputRefusal::IncompleteCoverage`] so an unfinished trace is never drawn
    /// silently through the complete-only record path (V1B-01, V1B-02). Use [`TreeData::partial_height_record_value`]
    /// to draw a trace that explicitly marks its incomplete frontier inside the record itself.
    pub fn height_record_value(&self) -> Result<RunValue, PoseInputRefusal> {
        if !self.coverage.complete {
            let stop = self
                .coverage
                .stopped_at
                .clone()
                .ok_or_else(|| PoseInputRefusal::InvalidTrace("incomplete tree lacks stopped_at".into()))?;
            return Err(PoseInputRefusal::IncompleteCoverage {
                word_len: self.coverage.word_len,
                admitted_steps: self.coverage.admitted_steps,
                stopped_at: stop,
            });
        }
        let args = self.draw_args();
        Ok(record_value(
            RunValue::int(1),
            "xy",
            "piece",
            "x",
            "h",
            "h",
            "visits",
            "name",
            "piece",
            "",
            vec![RunValue::int(2), RunValue::int(4)],
            vec!["text.dim", "border.strong", "accent.strong"],
            vec![RunValue::int(2), RunValue::int(4)],
            match args.rows {
                RunValue::List(l) => l.items().to_vec(),
                _ => unreachable!(),
            },
            match args.edges {
                RunValue::List(l) => l.items().to_vec(),
                _ => unreachable!(),
            },
        ))
    }

    /// Builds a typed Part A V1-03 `c600_run::value::Value` height record that carries a valid `"status"` column
    /// (never status text in a column selector!). When the trace stopped early at a refused twist, an explicit
    /// unplaced frontier row with `status = "incomplete"`, empty measurements (`[]`) and label
    /// `incomplete_step_<k>_<status>` is appended so the unfinished state is visible inside the drawing itself
    /// and never produces the same record or digest as a completed word.
    pub fn partial_height_record_value(&self) -> Result<RunValue, PoseInputRefusal> {
        let mut rows: Vec<RunValue> = self.rows.iter().map(TreeRow::to_partial_run_value).collect();
        if !self.coverage.complete {
            let stop = self
                .coverage
                .stopped_at
                .as_ref()
                .ok_or_else(|| PoseInputRefusal::InvalidTrace("incomplete tree lacks stopped_at".into()))?;
            let frontier_label = format!("incomplete_step_{}_{}", stop.step_index, stop.status.as_str());
            rows.push(RunValue::record(vec![
                ("h", RunValue::list(vec![])),
                ("name", RunValue::text(&frontier_label)),
                ("piece", RunValue::list(vec![])),
                ("status", RunValue::text("incomplete")),
                ("visits", RunValue::list(vec![])),
                ("x", RunValue::list(vec![])),
            ]));
        }
        let edges: Vec<RunValue> = self
            .edges
            .iter()
            .map(|&[p, c]| RunValue::list(vec![RunValue::int(p as i64), RunValue::int(c as i64)]))
            .collect();
        Ok(record_value(
            RunValue::int(1),
            "xy",
            "piece",
            "x",
            "h",
            "h",
            "visits",
            "name",
            "piece",
            "status",
            vec![RunValue::int(2), RunValue::int(4)],
            vec!["text.dim", "border.strong", "accent.strong"],
            vec![RunValue::int(2), RunValue::int(4)],
            rows,
            edges,
        ))
    }

    /// Authoritative `input:*` publication dependencies binding the word, admitted prefix, start state, menu, model,
    /// factor, coverage and run digest into Part A's `PublicationInputs`.
    pub fn publication_inputs(&self) -> PublicationInputs {
        let mut extra_dependencies = BTreeMap::new();
        extra_dependencies.insert("input:model".to_owned(), self.model_id.clone());
        extra_dependencies.insert(
            "input:menu".to_owned(),
            match &self.menu {
                Some(m) => format!("{}:{}:{}", m.name, &m.identity[..16], &m.order[..16]),
                None => "free".to_owned(),
            },
        );
        extra_dependencies.insert("input:start".to_owned(), self.start_digest.clone());
        extra_dependencies.insert("input:word".to_owned(), self.word_digest.clone());
        extra_dependencies.insert("input:admitted_word".to_owned(), self.admitted_word_digest.clone());
        extra_dependencies.insert("input:factor".to_owned(), self.factor.as_str().to_owned());
        extra_dependencies.insert("input:coverage".to_owned(), self.coverage.tag());
        extra_dependencies.insert("input:run".to_owned(), self.run_digest());
        PublicationInputs { subject: None, derivation: None, extra_dependencies }
    }

    /// Canonical SHA-256 digest of the complete run record.
    pub fn run_digest(&self) -> String {
        sha256_hex(self.run_record_json().canonical().as_bytes())
    }

    /// Run metadata binding model, menu, start, full ordered word (including any refused suffix), full pose digests,
    /// chronological visit sequence, algorithm version, coverage, costs, and Part A canonical record digest.
    pub fn run_record_json(&self) -> JsonValue {
        let stopped = match &self.coverage.stopped_at {
            None => JsonValue::Null,
            Some(stop) => json::object([
                ("step_index", JsonValue::Int(stop.step_index as i64)),
                ("grip", JsonValue::Int(stop.grip as i64)),
                ("status", JsonValue::String(stop.status.as_str().into())),
                ("code", stop.code.as_ref().map_or(JsonValue::Null, |c| JsonValue::String(c.clone()))),
                ("message", stop.message.as_ref().map_or(JsonValue::Null, |m| JsonValue::String(m.clone()))),
            ]),
        };
        let menu = match &self.menu {
            None => JsonValue::Null,
            Some(m) => json::object([
                ("name", JsonValue::String(m.name.clone())),
                ("identity", JsonValue::String(m.identity.clone())),
                ("order", JsonValue::String(m.order.clone())),
            ]),
        };
        let word_steps = JsonValue::Array(
            self.word
                .iter()
                .map(|s| {
                    json::object([
                        ("grip", JsonValue::Int(s.grip as i64)),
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
                .map(|(id, (digest, visits))| {
                    json::object([
                        ("id", JsonValue::Int(id as i64)),
                        ("digest", JsonValue::String(digest.clone())),
                        ("visits", JsonValue::Array(visits.iter().map(|&v| JsonValue::Int(v as i64)).collect())),
                    ])
                })
                .collect(),
        );
        let visit_sequence = JsonValue::Array(self.visit_sequence.iter().map(|&id| JsonValue::Int(id as i64)).collect());
        let record_digest = self
            .height_record_value()
            .or_else(|_| self.partial_height_record_value())
            .ok()
            .and_then(|v| decode(&v).ok())
            .map(|r| r.record_digest().to_owned());

        json::object([
            ("algorithm_version", JsonValue::String(self.algorithm_version.into())),
            ("piece", JsonValue::Int(self.piece as i64)),
            ("factor", JsonValue::String(self.factor.as_str().into())),
            ("model_id", JsonValue::String(self.model_id.clone())),
            ("menu", menu),
            ("start_digest", JsonValue::String(self.start_digest.clone())),
            ("word_digest", JsonValue::String(self.word_digest.clone())),
            ("admitted_word_digest", JsonValue::String(self.admitted_word_digest.clone())),
            ("word", word_steps),
            ("poses", poses),
            ("visit_sequence", visit_sequence),
            (
                "coverage",
                json::object([
                    ("word_len", JsonValue::Int(self.coverage.word_len as i64)),
                    ("admitted_steps", JsonValue::Int(self.coverage.admitted_steps as i64)),
                    ("visited_prefixes", JsonValue::Int(self.coverage.visited_prefixes as i64)),
                    ("complete", JsonValue::Bool(self.coverage.complete)),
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
            (
                "record_digest",
                record_digest.map_or(JsonValue::Null, JsonValue::String),
            ),
        ])
    }
}

/// Streams the admitted prefixes of `word` from `start`, retaining only the named `piece`'s exact rotation matrices,
/// chronological visits, and exact pose/word/menu/model provenance. Never retains a full `State` per prefix.
///
/// Validates each twist as it is reached via `Twist::new` and refuses untrusted/inconsistent cached K⁺ indices.
/// Checks `budget` (cooperative cancel flag and per-twist `eval_budget`) before every prefix.
/// **Caller contract**: run off the frame thread with an `eval_budget` and cancel flag (or via [`PoseTreeWorker`])
/// and discard any cancelled or superseded result.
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
    let menu = start.menu().map(|m| MenuProvenance {
        name: m.name.clone(),
        identity: m.identity.clone(),
        order: m.order.clone(),
    });
    let start_digest = start.digest(ctx);

    // Record canonical ordered word provenance (including any refused suffix) without trusting cached kidx or indexing grip.
    let mut word_steps = Vec::with_capacity(word.len());
    for twist in word {
        let compact = matrix_compact(&twist.matrix);
        let matrix_digest = sha256_hex(compact.as_bytes());
        word_steps.push(WordStep { grip: twist.grip, matrix_compact: compact, matrix_digest });
    }
    let word_digest = digest_word_steps(&word_steps);

    let mut working = start.clone();
    let mut poses: Vec<CollectedPose> = Vec::new();
    let mut index_by_key: HashMap<String, usize> = HashMap::new();
    let mut visit_sequence: Vec<usize> = Vec::with_capacity(requested_prefixes.min(MAX_PREFIXES));

    let record_current = |state: &State,
                          prefix_index: usize,
                          poses: &mut Vec<CollectedPose>,
                          index_by_key: &mut HashMap<String, usize>,
                          visit_sequence: &mut Vec<usize>|
     -> Result<(), PoseInputRefusal> {
        let pid = state.pose_ids()[piece];
        let lattice_kidx = state.pose_of(piece).kidx();
        let matrix = state.pose_matrix(ctx, pid);
        let key = matrix_compact(matrix);
        if let Some(&pose_id) = index_by_key.get(&key) {
            poses[pose_id].visits.push(prefix_index);
            visit_sequence.push(pose_id);
            return Ok(());
        }
        if poses.len() >= MAX_DISTINCT_POSES {
            return Err(PoseInputRefusal::DistinctPoseLimitExceeded {
                limit: MAX_DISTINCT_POSES,
                prefix_index,
                distinct_seen: poses.len() + 1,
            });
        }
        let pose_id = poses.len();
        let digest = sha256_hex(key.as_bytes());
        poses.push(CollectedPose {
            id: pose_id,
            matrix: matrix.clone(),
            digest,
            lattice_kidx,
            visits: vec![prefix_index],
        });
        index_by_key.insert(key, pose_id);
        visit_sequence.push(pose_id);
        Ok(())
    };

    record_current(&working, 0, &mut poses, &mut index_by_key, &mut visit_sequence)?;

    let mut admitted_steps = 0usize;
    let mut stopped_at = None;
    for (step_index, twist) in word.iter().enumerate() {
        if budget.is_cancelled(step_index + 1) {
            return Err(PoseInputRefusal::Cancelled {
                phase: CancelPhase::CollectPrefixes,
                completed: step_index + 1,
            });
        }
        // V1B-04: validate each reached twist through Twist::new and verify cached kidx against exact matrix.
        let validated_twist = Twist::new(ctx, twist.grip, (*twist.matrix).clone()).map_err(|err| {
            PoseInputRefusal::InvalidTwist { step_index, reason: err.to_string() }
        })?;
        if twist.kidx != validated_twist.kidx {
            return Err(PoseInputRefusal::InvalidTwist {
                step_index,
                reason: format!(
                    "cached kidx {:?} disagrees with authoritative matrix kidx {:?}",
                    twist.kidx, validated_twist.kidx
                ),
            });
        }

        let outcome = working
            .apply(ctx, &validated_twist, budget.eval_budget, &[])
            .map_err(|err| PoseInputRefusal::EngineError(err.to_string()))?;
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
        record_current(&working, admitted_steps, &mut poses, &mut index_by_key, &mut visit_sequence)?;
    }

    let complete = stopped_at.is_none();
    let admitted_word_digest = digest_word_steps(&word_steps[..admitted_steps]);
    Ok(PoseTrace {
        piece,
        model_id,
        menu,
        start_digest,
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
        },
    })
}

/// Internal compressed Bruhat-Tits tree vertex before expanding coincident poses into marks.
struct TreeVertex {
    depth: i64,
    rep_pose: Option<usize>,
    poses: Vec<usize>,
    children: Vec<usize>,
}

/// Display tree node after expanding coincident poses into separate leaf marks under their shared vertex.
/// Synthetic status is derived directly from `pose_index.is_none()`.
struct DisplayNode {
    depth: i64,
    pose_index: Option<usize>,
    least_digest: String,
    x: u64,
    children: Vec<DisplayNode>,
}

/// Builds the rooted union of exact Bruhat-Tits paths for `trace` on `factor`, keeping branch points, collapsing
/// unoccupied degree-two chains, preserving distinct coincident poses as separate marks under their shared vertex in
/// digest order, ordering children by least descendant pose digest, and assigning doubled-integer `x` coordinates.
///
/// Uses `Tables::tree_distances` for pairwise queries and checks `budget` between individual pose observations and
/// pairwise distance queries.
/// **Caller contract**: run off the frame thread with an `eval_budget` and cancel flag (or via [`PoseTreeWorker`])
/// and discard any cancelled or superseded result.
pub fn tree_rows(
    ctx: &Context,
    trace: &PoseTrace,
    factor: TreeFactor,
    budget: PoseBudget<'_>,
) -> Result<TreeData, PoseInputRefusal> {
    validate_trace(trace)?;

    let tables = observe::tables(ctx).map_err(PoseInputRefusal::EngineError)?;
    let n = trace.poses.len();
    let mut heights = Vec::with_capacity(n);
    let mut branches = Vec::with_capacity(n);
    let mut transposes: Vec<Option<Mat4>> = vec![None; n];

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
        let rel = matmul(ti, &trace.poses[j].matrix);
        let (dl, dr) = tables.tree_distances(&rel).map_err(PoseInputRefusal::EngineError)?;
        pairwise_calls += 1;
        let d = match factor {
            TreeFactor::Left => dl,
            TreeFactor::Right => dr,
        };
        if d < 0 {
            return Err(PoseInputRefusal::EngineError(format!("negative pairwise tree distance {d}")));
        }
        Ok(d)
    };

    // Build the exact compressed rooted union of paths using pairwise distances d(M_i^T M_j) and LCA = (h_i + h_j - d)/2.
    let mut vertices = vec![TreeVertex { depth: 0, rep_pose: None, poses: Vec::new(), children: Vec::new() }];
    for i in 0..n {
        let h_i = heights[i];
        let b_i = branches[i];
        let mut cur = 0usize;
        loop {
            let d_cur = vertices[cur].depth;
            if h_i == d_cur {
                vertices[cur].poses.push(i);
                if vertices[cur].rep_pose.is_none() {
                    vertices[cur].rep_pose = Some(i);
                }
                break;
            }
            let mut hit: Option<(usize, usize, i64)> = None;
            for (slot, &child_vid) in vertices[cur].children.iter().enumerate() {
                let rep = vertices[child_vid]
                    .rep_pose
                    .ok_or_else(|| PoseInputRefusal::EngineError("non-root vertex lacks representative".into()))?;
                if d_cur == 0 && branches[rep] != b_i {
                    continue;
                }
                let d_ij = dist_between(rep, i)?;
                let sum = heights[rep]
                    .checked_add(h_i)
                    .and_then(|s| s.checked_sub(d_ij))
                    .ok_or_else(|| PoseInputRefusal::EngineError("tree metric arithmetic overflow".into()))?;
                if sum < 0 || sum % 2 != 0 {
                    return Err(PoseInputRefusal::EngineError(format!(
                        "invalid tree metric parity for poses ({rep}, {i}): h_rep={}, h_i={h_i}, d={d_ij}",
                        heights[rep]
                    )));
                }
                let lca = sum / 2;
                if lca > heights[rep] || lca > h_i {
                    return Err(PoseInputRefusal::EngineError(format!(
                        "invalid LCA depth {lca} for poses ({rep}, {i})"
                    )));
                }
                if lca > d_cur {
                    hit = Some((slot, child_vid, lca));
                    break;
                }
            }
            match hit {
                None => {
                    let new_vid = vertices.len();
                    vertices.push(TreeVertex {
                        depth: h_i,
                        rep_pose: Some(i),
                        poses: vec![i],
                        children: Vec::new(),
                    });
                    vertices[cur].children.push(new_vid);
                    break;
                }
                Some((slot, child_vid, lca)) => {
                    let d_child = vertices[child_vid].depth;
                    if lca >= d_child {
                        cur = child_vid;
                    } else {
                        let rep = vertices[child_vid].rep_pose;
                        let split_vid = vertices.len();
                        vertices.push(TreeVertex {
                            depth: lca,
                            rep_pose: rep,
                            poses: Vec::new(),
                            children: vec![child_vid],
                        });
                        vertices[cur].children[slot] = split_vid;
                        if h_i == lca {
                            vertices[split_vid].poses.push(i);
                        } else {
                            let new_vid = vertices.len();
                            vertices.push(TreeVertex {
                                depth: h_i,
                                rep_pose: Some(i),
                                poses: vec![i],
                                children: Vec::new(),
                            });
                            vertices[split_vid].children.push(new_vid);
                        }
                        break;
                    }
                }
            }
        }
    }

    let distinct_vertices = vertices.len();
    let mut root = build_display_node(0, &vertices, &trace.poses);
    let mut next_leaf_x = 0u64;
    assign_x(&mut root, &mut next_leaf_x);

    let pose_names = distinct_pose_names(&trace.poses);
    let mut rows = Vec::new();
    let mut edges = Vec::new();
    let mut junction_counts: HashMap<u64, usize> = HashMap::new();
    let mut next_vertex_id = 0usize;
    emit_rows(
        &root,
        None,
        trace,
        &pose_names,
        &mut junction_counts,
        &mut next_vertex_id,
        &mut rows,
        &mut edges,
    );

    let costs = TreeCosts {
        distinct_poses: n,
        distinct_vertices,
        pairwise_tree_distance_calls: pairwise_calls,
        rows_emitted: rows.len(),
        edges_emitted: edges.len(),
    };
    let pose_digests = trace.poses.iter().map(|p| p.digest.clone()).collect();
    let pose_visits = trace.poses.iter().map(|p| p.visits.clone()).collect();
    Ok(TreeData {
        algorithm_version: ALGORITHM_VERSION,
        piece: trace.piece,
        factor,
        model_id: trace.model_id.clone(),
        menu: trace.menu.clone(),
        start_digest: trace.start_digest.clone(),
        word: trace.word.clone(),
        word_digest: trace.word_digest.clone(),
        admitted_word_digest: trace.admitted_word_digest.clone(),
        pose_digests,
        pose_visits,
        visit_sequence: trace.visit_sequence.clone(),
        coverage: trace.coverage.clone(),
        costs,
        rows,
        edges,
    })
}

fn build_display_node(vid: usize, vertices: &[TreeVertex], poses: &[CollectedPose]) -> DisplayNode {
    let v = &vertices[vid];
    let mut children: Vec<DisplayNode> =
        v.children.iter().map(|&c| build_display_node(c, vertices, poses)).collect();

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
    for child in &children {
        if least_digest.as_ref().is_none_or(|cur| child.least_digest < *cur) {
            least_digest = Some(child.least_digest.clone());
        }
    }

    DisplayNode {
        depth: v.depth,
        pose_index,
        least_digest: least_digest.expect("every tree node has a descendant pose"),
        x: 0,
        children,
    }
}

/// Assigns consecutive even coordinates `0, 2, 4, ...` to leaves and the exact midpoint `(min_x + max_x) / 2`
/// of outermost descendants to internal nodes.
fn assign_x(node: &mut DisplayNode, next_leaf_x: &mut u64) -> (u64, u64) {
    if node.children.is_empty() {
        let x = *next_leaf_x;
        *next_leaf_x += 2;
        node.x = x;
        return (x, x);
    }
    let mut min_x = u64::MAX;
    let mut max_x = 0u64;
    for child in &mut node.children {
        let (cmin, cmax) = assign_x(child, next_leaf_x);
        min_x = min_x.min(cmin);
        max_x = max_x.max(cmax);
    }
    debug_assert_eq!((min_x + max_x) % 2, 0, "outermost leaf coordinates are even");
    node.x = (min_x + max_x) / 2;
    (min_x, max_x)
}

/// Chooses the shortest prefix length in `{8, 12, 16, 64}` that uniquely names every distinct pose (char-safe).
fn distinct_pose_names(poses: &[CollectedPose]) -> Vec<String> {
    for len in [8usize, 12, 16, 64] {
        let mut seen = HashSet::with_capacity(poses.len());
        let names: Vec<String> = poses.iter().map(|p| p.digest.chars().take(len).collect()).collect();
        if names.iter().all(|name| seen.insert(name.as_str())) {
            return names;
        }
    }
    poses.iter().map(|p| p.digest.clone()).collect()
}

#[allow(clippy::too_many_arguments)]
fn emit_rows(
    node: &DisplayNode,
    shared_vertex_id: Option<usize>,
    trace: &PoseTrace,
    pose_names: &[String],
    junction_counts: &mut HashMap<u64, usize>,
    next_vertex_id: &mut usize,
    rows: &mut Vec<TreeRow>,
    edges: &mut Vec<[usize; 2]>,
) -> usize {
    let idx = rows.len();
    let h = node.depth as u64;
    let vertex_id = match shared_vertex_id {
        Some(vid) => vid,
        None => {
            let vid = *next_vertex_id;
            *next_vertex_id += 1;
            vid
        }
    };
    let (name, piece, visits, pose_digest) = match node.pose_index {
        Some(p) => (
            pose_names[p].clone(),
            vec![trace.piece as u32],
            trace.poses[p].visits.len() as u64,
            Some(trace.poses[p].digest.clone()),
        ),
        None => {
            let ord = junction_counts.entry(h).or_insert(0);
            let name = format!("j{h}_{}", *ord);
            *ord += 1;
            (name, Vec::new(), 0, None)
        }
    };
    rows.push(TreeRow {
        h,
        name,
        piece,
        visits,
        x: node.x,
        pose_index: node.pose_index,
        pose_digest,
        vertex_id,
    });
    let synthetic = node.pose_index.is_none();
    for child in &node.children {
        let child_shared = if synthetic && child.depth == node.depth && child.pose_index.is_some() {
            Some(vertex_id)
        } else {
            None
        };
        let child_idx = rows.len();
        edges.push([idx, child_idx]);
        let actual = emit_rows(
            child,
            child_shared,
            trace,
            pose_names,
            junction_counts,
            next_vertex_id,
            rows,
            edges,
        );
        debug_assert_eq!(child_idx, actual);
    }
    idx
}

// ----- off-frame worker-owned request interface (V1B-09, matching deferred.rs / view.rs)

/// Immutable pinned inputs for one off-frame pose-tree job.
pub struct PoseTreeRequest {
    pub piece: usize,
    pub word: Arc<[Twist]>,
    pub start: State,
    pub factor: TreeFactor,
    pub eval_budget: Option<u64>,
}

/// Completed outcome for the latest non-stale request from [`PoseTreeWorker`].
#[derive(Debug)]
pub struct PoseTreeCompleted {
    pub ticket: u64,
    pub trace: PoseTrace,
    pub tree: TreeData,
}

/// Result polled off [`PoseTreeWorker`]; stale and cancelled results are never surfaced as publishable trees.
#[derive(Debug)]
pub enum PoseTreePoll {
    Ready(PoseTreeCompleted),
    Refused { ticket: u64, refusal: PoseInputRefusal },
    Cancelled { ticket: u64 },
}

struct WorkerJob {
    ticket: u64,
    req: PoseTreeRequest,
    cancel: Arc<AtomicBool>,
}

struct WorkerShared {
    latest_ticket: u64,
    cancelled_through: u64,
    active_cancel: Option<(u64, Arc<AtomicBool>)>,
}

/// Off-frame worker running [`collect_poses`] + [`tree_rows`] on a dedicated thread with bounded latest-wins
/// queuing, immediate cooperative cancellation on superseding requests, and stale-result rejection so the frame
/// thread never waits for completion and never publishes a stale or cancelled tree (V1B-09).
pub struct PoseTreeWorker {
    jobs: Option<Sender<WorkerJob>>,
    done: Receiver<(u64, Result<(PoseTrace, TreeData), PoseInputRefusal>)>,
    shared: Arc<Mutex<WorkerShared>>,
    thread: Option<JoinHandle<()>>,
}

impl PoseTreeWorker {
    pub fn start(ctx: Arc<Context>) -> Result<PoseTreeWorker, String> {
        let (jobs_tx, jobs_rx) = mpsc::channel::<WorkerJob>();
        let (done_tx, done_rx) = mpsc::channel();
        let shared = Arc::new(Mutex::new(WorkerShared {
            latest_ticket: 0,
            cancelled_through: 0,
            active_cancel: None,
        }));
        let state = Arc::clone(&shared);
        let thread = std::thread::Builder::new()
            .name("c600-shell-pose-tree".into())
            .spawn(move || {
                while let Ok(mut job) = jobs_rx.recv() {
                    // Latest-wins: drain any superseded queued jobs immediately without running them.
                    loop {
                        match jobs_rx.try_recv() {
                            Ok(newer) => {
                                job.cancel.store(true, AtomicOrdering::Relaxed);
                                let _ = done_tx.send((
                                    job.ticket,
                                    Err(PoseInputRefusal::Cancelled {
                                        phase: CancelPhase::CollectPrefixes,
                                        completed: 0,
                                    }),
                                ));
                                job = newer;
                            }
                            Err(TryRecvError::Empty) => break,
                            Err(TryRecvError::Disconnected) => return,
                        }
                    }
                    let cancelled = {
                        let s = state.lock().unwrap_or_else(PoisonError::into_inner);
                        job.ticket <= s.cancelled_through
                            || job.ticket < s.latest_ticket
                            || job.cancel.load(AtomicOrdering::Relaxed)
                    };
                    if cancelled {
                        let _ = done_tx.send((
                            job.ticket,
                            Err(PoseInputRefusal::Cancelled {
                                phase: CancelPhase::CollectPrefixes,
                                completed: 0,
                            }),
                        ));
                        continue;
                    }
                    let budget = PoseBudget {
                        eval_budget: job.req.eval_budget,
                        cancel: Some(&job.cancel),
                        cancel_after: None,
                    };
                    let outcome = collect_poses(&ctx, job.req.piece, &job.req.word, &job.req.start, budget)
                        .and_then(|trace| {
                            let tree = tree_rows(&ctx, &trace, job.req.factor, budget)?;
                            Ok((trace, tree))
                        });
                    if done_tx.send((job.ticket, outcome)).is_err() {
                        return;
                    }
                }
            })
            .map_err(|e| format!("failed to spawn pose-tree worker: {e}"))?;
        Ok(PoseTreeWorker { jobs: Some(jobs_tx), done: done_rx, shared, thread: Some(thread) })
    }

    /// Submits a new request without blocking the frame thread, immediately cancelling any older in-flight job.
    pub fn submit(&self, req: PoseTreeRequest) -> Result<u64, PoseInputRefusal> {
        let cancel = Arc::new(AtomicBool::new(false));
        let ticket = {
            let mut s = self.shared.lock().unwrap_or_else(PoisonError::into_inner);
            s.latest_ticket += 1;
            let ticket = s.latest_ticket;
            if let Some((_, old_cancel)) = s.active_cancel.replace((ticket, Arc::clone(&cancel))) {
                old_cancel.store(true, AtomicOrdering::Relaxed);
            }
            ticket
        };
        let Some(tx) = &self.jobs else {
            return Err(PoseInputRefusal::EngineError("pose-tree worker stopped".into()));
        };
        tx.send(WorkerJob { ticket, req, cancel })
            .map_err(|_| PoseInputRefusal::EngineError("pose-tree worker channel closed".into()))?;
        Ok(ticket)
    }

    /// Cancels all jobs up to `ticket` immediately without waiting.
    pub fn cancel(&self, ticket: u64) {
        let mut s = self.shared.lock().unwrap_or_else(PoisonError::into_inner);
        if ticket > s.cancelled_through {
            s.cancelled_through = ticket;
        }
        if let Some((active_ticket, flag)) = &s.active_cancel {
            if *active_ticket <= ticket {
                flag.store(true, AtomicOrdering::Relaxed);
            }
        }
    }

    /// Non-blocking poll for the frame thread. Never waits; rejects stale or cancelled trees so they are never
    /// published.
    pub fn poll(&self) -> Option<PoseTreePoll> {
        let (ticket, outcome) = self.done.try_recv().ok()?;
        let (latest, cancelled_through) = {
            let s = self.shared.lock().unwrap_or_else(PoisonError::into_inner);
            (s.latest_ticket, s.cancelled_through)
        };
        if ticket != latest || ticket <= cancelled_through {
            return Some(PoseTreePoll::Cancelled { ticket });
        }
        match outcome {
            Ok((trace, tree)) => Some(PoseTreePoll::Ready(PoseTreeCompleted { ticket, trace, tree })),
            Err(PoseInputRefusal::Cancelled { .. }) => Some(PoseTreePoll::Cancelled { ticket }),
            Err(refusal) => Some(PoseTreePoll::Refused { ticket, refusal }),
        }
    }
}

impl Drop for PoseTreeWorker {
    fn drop(&mut self) {
        {
            let mut s = self.shared.lock().unwrap_or_else(PoisonError::into_inner);
            s.cancelled_through = u64::MAX;
            if let Some((_, flag)) = s.active_cancel.take() {
                flag.store(true, AtomicOrdering::Relaxed);
            }
        }
        self.jobs = None;
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}
