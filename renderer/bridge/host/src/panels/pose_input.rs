//! Exact pose-history collector and Bruhat-Tits tree builder for one piece (K2 V1-04).
//!
//! This is an observation-only research input builder: it streams admitted prefixes of a finite twist word, retains
//! only the named piece's exact 4×4 rotation matrices (never a full puzzle state per prefix), stops at the first
//! refused step with explicit coverage, and reconstructs the exact rooted tree of visited poses on the selected
//! Bruhat-Tits factor (`TreeFactor::Left` by default, matching EJ height, or `TreeFactor::Right`).
//!
//! Everything uses exact arithmetic over Q(√5) and integers; no floating-point value decides any topology, ordering,
//! or coordinate. It never searches for a descent, ranks moves, or suggests a turn.

use std::collections::HashMap;
use std::fmt;

use c600_jumble::model::NP;
use c600_jumble::observe;
use c600_jumble::q5::{matmul, matrix_compact, transpose, Mat4};
use c600_jumble::state::{State, Status};
use c600_jumble::twist::Twist;
use c600_jumble::Context;
use c600_kernel::json::{self, Value};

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

/// Typed refusal returned whenever inputs exceed declared bounds or invariants fail.
/// A refusal never resembles a completed tree or trace.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PoseInputRefusal {
    /// Piece ID is outside `0..NP`.
    InvalidPiece { piece: usize, max: usize },
    /// The input word implies more than [`MAX_PREFIXES`] visited prefixes.
    PrefixLimitExceeded { limit: usize, requested_prefixes: usize },
    /// More than [`MAX_DISTINCT_POSES`] distinct poses were encountered.
    DistinctPoseLimitExceeded { limit: usize, prefix_index: usize, distinct_seen: usize },
    /// `tree_rows` received a trace with no poses.
    EmptyTrace,
    /// An engine or observation invariant failed.
    EngineError(String),
}

impl PoseInputRefusal {
    pub fn code(&self) -> &'static str {
        match self {
            PoseInputRefusal::InvalidPiece { .. } => "pose_input:invalid_piece",
            PoseInputRefusal::PrefixLimitExceeded { .. } => "pose_input:prefix_limit_exceeded",
            PoseInputRefusal::DistinctPoseLimitExceeded { .. } => "pose_input:distinct_pose_limit_exceeded",
            PoseInputRefusal::EmptyTrace => "pose_input:empty_trace",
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
            PoseInputRefusal::EmptyTrace => write!(f, "pose trace has no poses"),
            PoseInputRefusal::EngineError(msg) => write!(f, "engine error: {msg}"),
        }
    }
}

impl std::error::Error for PoseInputRefusal {}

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

/// One distinct exact pose of the tracked piece.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CollectedPose {
    /// First-discovery index (0..distinct_poses).
    pub id: usize,
    /// Exact 4×4 rotation matrix over Q(√5).
    pub matrix: Mat4,
    /// SHA-256 hex digest of the canonical compact matrix JSON.
    pub digest: String,
    /// K⁺ index when the pose lies on the lattice, else `None`.
    pub lattice_kidx: Option<u16>,
    /// Chronological prefix indices (0..visited_prefixes) at which the piece held this pose.
    pub visits: Vec<usize>,
}

/// Exact pose history of one piece along the admitted prefixes of a finite word.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PoseTrace {
    pub piece: usize,
    pub start_digest: String,
    pub poses: Vec<CollectedPose>,
    /// Chronological pose IDs for every visited prefix `0..coverage.visited_prefixes`.
    pub visit_sequence: Vec<usize>,
    pub coverage: Coverage,
}

/// Costs recorded for the tree construction run record.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TreeCosts {
    pub distinct_poses: usize,
    pub distinct_vertices: usize,
    pub pairwise_tree_facts_calls: usize,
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
    /// `true` for synthetic junctions (unoccupied branch points, unoccupied root, or shared-vertex hubs).
    pub synthetic: bool,
}

impl TreeRow {
    /// Serializes the exact five fields required by `heightmap.6cs`: `{ h, name, piece, visits, x }`.
    pub fn to_draw_json(&self) -> Value {
        json::object([
            ("h", Value::Int(self.h as i64)),
            ("name", Value::String(self.name.clone())),
            ("piece", Value::Array(self.piece.iter().map(|&p| Value::Int(p as i64)).collect())),
            ("visits", Value::Int(self.visits as i64)),
            ("x", Value::Int(self.x as i64)),
        ])
    }
}

/// Complete output of [`tree_rows`]: exact rows, edges, coverage, and run-record metadata.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TreeData {
    pub algorithm_version: &'static str,
    pub piece: usize,
    pub factor: TreeFactor,
    pub start_digest: String,
    pub coverage: Coverage,
    pub costs: TreeCosts,
    pub rows: Vec<TreeRow>,
    pub edges: Vec<[usize; 2]>,
}

impl TreeData {
    /// Status string for the height record: empty when the word completed, non-empty when stopped at a refusal.
    pub fn status_text(&self) -> String {
        match &self.coverage.stopped_at {
            None => String::new(),
            Some(stop) => format!("stopped_at_step_{}:{}", stop.step_index, stop.status.as_str()),
        }
    }

    /// Exact `(rows, edges)` arguments for `heightmap.6cs::draw`.
    pub fn draw_args_json(&self) -> (Value, Value) {
        let rows = Value::Array(self.rows.iter().map(TreeRow::to_draw_json).collect());
        let edges = Value::Array(
            self.edges
                .iter()
                .map(|&[p, c]| Value::Array(vec![Value::Int(p as i64), Value::Int(c as i64)]))
                .collect(),
        );
        (rows, edges)
    }

    /// Exact height drawing record matching the illustrative fixture in `DESIGN.md`.
    pub fn height_record_json(&self) -> Value {
        let (rows, edges) = self.draw_args_json();
        json::object([
            ("v", Value::Int(1)),
            ("layout", Value::String("xy".into())),
            ("kind", Value::String("piece".into())),
            ("x", Value::String("x".into())),
            ("y", Value::String("h".into())),
            ("value", Value::String("h".into())),
            ("size", Value::String("visits".into())),
            ("label", Value::String("name".into())),
            ("link", Value::String("piece".into())),
            ("status", Value::String(self.status_text())),
            ("cuts", Value::Array(vec![Value::Int(2), Value::Int(4)])),
            (
                "ink",
                Value::Array(vec![
                    Value::String("text.dim".into()),
                    Value::String("border.strong".into()),
                    Value::String("accent.strong".into()),
                ]),
            ),
            ("radii", Value::Array(vec![Value::Int(2), Value::Int(4)])),
            ("rows", rows),
            ("edges", edges),
        ])
    }

    /// Run record binding exact inputs, algorithm version, coverage, costs, and drawing record.
    pub fn run_record_json(&self) -> Value {
        let stopped = match &self.coverage.stopped_at {
            None => Value::Null,
            Some(stop) => json::object([
                ("step_index", Value::Int(stop.step_index as i64)),
                ("grip", Value::Int(stop.grip as i64)),
                ("status", Value::String(stop.status.as_str().into())),
                ("code", stop.code.as_ref().map_or(Value::Null, |c| Value::String(c.clone()))),
                ("message", stop.message.as_ref().map_or(Value::Null, |m| Value::String(m.clone()))),
            ]),
        };
        json::object([
            ("algorithm_version", Value::String(self.algorithm_version.into())),
            ("piece", Value::Int(self.piece as i64)),
            ("factor", Value::String(self.factor.as_str().into())),
            ("start_digest", Value::String(self.start_digest.clone())),
            (
                "coverage",
                json::object([
                    ("word_len", Value::Int(self.coverage.word_len as i64)),
                    ("admitted_steps", Value::Int(self.coverage.admitted_steps as i64)),
                    ("visited_prefixes", Value::Int(self.coverage.visited_prefixes as i64)),
                    ("complete", Value::Bool(self.coverage.complete)),
                    ("stopped_at", stopped),
                ]),
            ),
            (
                "costs",
                json::object([
                    ("distinct_poses", Value::Int(self.costs.distinct_poses as i64)),
                    ("distinct_vertices", Value::Int(self.costs.distinct_vertices as i64)),
                    ("pairwise_tree_facts_calls", Value::Int(self.costs.pairwise_tree_facts_calls as i64)),
                    ("rows_emitted", Value::Int(self.costs.rows_emitted as i64)),
                    ("edges_emitted", Value::Int(self.costs.edges_emitted as i64)),
                ]),
            ),
            ("record", self.height_record_json()),
        ])
    }

    /// Exact weighted distance between two rows in the drawn tree, where each edge `[p, c]` has length `h(c) - h(p)`.
    pub fn drawn_tree_distance(&self, a: usize, b: usize) -> Option<u64> {
        let n = self.rows.len();
        if a >= n || b >= n {
            return None;
        }
        let mut parent = vec![None; n];
        for &[p, c] in &self.edges {
            if p >= n || c >= n || parent[c].is_some() {
                return None;
            }
            parent[c] = Some(p);
        }
        let mut dist_from_a = HashMap::new();
        let mut cur = a;
        let mut acc = 0u64;
        loop {
            dist_from_a.insert(cur, acc);
            match parent[cur] {
                Some(p) => {
                    acc = acc.checked_add(self.rows[cur].h.checked_sub(self.rows[p].h)?)?;
                    cur = p;
                }
                None => break,
            }
        }
        let mut cur = b;
        let mut acc = 0u64;
        loop {
            if let Some(&da) = dist_from_a.get(&cur) {
                return da.checked_add(acc);
            }
            match parent[cur] {
                Some(p) => {
                    acc = acc.checked_add(self.rows[cur].h.checked_sub(self.rows[p].h)?)?;
                    cur = p;
                }
                None => return None,
            }
        }
    }
}

/// Streams the admitted prefixes of `word` from `start`, retaining only the named `piece`'s exact rotation matrices,
/// chronological visits, and exact pose digests. Never retains a full `State` per prefix.
///
/// Stops at the first refused twist step and reports exact coverage. Refuses inputs that name an out-of-range piece
/// or exceed [`MAX_PREFIXES`] (4,096) prefixes or [`MAX_DISTINCT_POSES`] (256) distinct poses.
pub fn collect_poses(
    ctx: &Context,
    piece: usize,
    word: &[Twist],
    start: &State,
) -> Result<PoseTrace, PoseInputRefusal> {
    if piece >= NP {
        return Err(PoseInputRefusal::InvalidPiece { piece, max: NP - 1 });
    }
    let requested_prefixes = word.len().saturating_add(1);
    if requested_prefixes > MAX_PREFIXES {
        return Err(PoseInputRefusal::PrefixLimitExceeded { limit: MAX_PREFIXES, requested_prefixes });
    }

    let start_digest = start.digest(ctx);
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
        let digest = c600_digest::sha256_hex(key.as_bytes());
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
        let outcome = working
            .apply(ctx, twist, None, &[])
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
    Ok(PoseTrace {
        piece,
        start_digest,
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
struct DisplayNode {
    depth: i64,
    pose_index: Option<usize>,
    synthetic: bool,
    least_digest: String,
    x: u64,
    children: Vec<DisplayNode>,
}

/// Builds the rooted union of exact Bruhat-Tits paths for `trace` on `factor`, keeping branch points, collapsing
/// unoccupied degree-two chains, preserving distinct coincident poses as separate marks under their shared vertex in
/// digest order, ordering children by least descendant pose digest, and assigning doubled-integer `x` coordinates.
pub fn tree_rows(
    ctx: &Context,
    trace: &PoseTrace,
    factor: TreeFactor,
) -> Result<TreeData, PoseInputRefusal> {
    if trace.piece >= NP {
        return Err(PoseInputRefusal::InvalidPiece { piece: trace.piece, max: NP - 1 });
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
    if trace.coverage.visited_prefixes > MAX_PREFIXES || trace.visit_sequence.len() > MAX_PREFIXES {
        return Err(PoseInputRefusal::PrefixLimitExceeded {
            limit: MAX_PREFIXES,
            requested_prefixes: trace.coverage.visited_prefixes.max(trace.visit_sequence.len()),
        });
    }

    let tables = observe::tables(ctx).map_err(PoseInputRefusal::EngineError)?;
    let n = trace.poses.len();
    let mut heights = Vec::with_capacity(n);
    let mut branches = Vec::with_capacity(n);
    let mut transposes: Vec<Option<Mat4>> = vec![None; n];
    for pose in &trace.poses {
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
        let ti = transposes[i].get_or_insert_with(|| transpose(&trace.poses[i].matrix));
        let rel = matmul(ti, &trace.poses[j].matrix);
        let (dl, dr, _, _) = tables.tree_facts(&rel).map_err(PoseInputRefusal::EngineError)?;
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
                let num = heights[rep] + h_i - d_ij;
                if num < 0 || num % 2 != 0 {
                    return Err(PoseInputRefusal::EngineError(format!(
                        "invalid tree metric parity for poses ({rep}, {i}): h_rep={}, h_i={h_i}, d={d_ij}",
                        heights[rep]
                    )));
                }
                let lca = num / 2;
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
        pairwise_tree_facts_calls: pairwise_calls,
        rows_emitted: rows.len(),
        edges_emitted: edges.len(),
    };
    Ok(TreeData {
        algorithm_version: ALGORITHM_VERSION,
        piece: trace.piece,
        factor,
        start_digest: trace.start_digest.clone(),
        coverage: trace.coverage.clone(),
        costs,
        rows,
        edges,
    })
}

fn build_display_node(vid: usize, vertices: &[TreeVertex], poses: &[CollectedPose]) -> DisplayNode {
    let v = &vertices[vid];
    let mut local_poses = v.poses.clone();
    local_poses.sort_by(|&a, &b| poses[a].digest.cmp(&poses[b].digest));

    let mut children: Vec<DisplayNode> =
        v.children.iter().map(|&c| build_display_node(c, vertices, poses)).collect();

    let (pose_index, synthetic) = match local_poses.as_slice() {
        [] => (None, true),
        &[only] => (Some(only), false),
        many => {
            for &p in many {
                children.push(DisplayNode {
                    depth: v.depth,
                    pose_index: Some(p),
                    synthetic: false,
                    least_digest: poses[p].digest.clone(),
                    x: 0,
                    children: Vec::new(),
                });
            }
            (None, true)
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
        synthetic,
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

/// Chooses the shortest hex prefix length in `{8, 12, 16, 64}` that uniquely names every distinct pose.
fn distinct_pose_names(poses: &[CollectedPose]) -> Vec<String> {
    for len in [8usize, 12, 16, 64] {
        let mut seen = std::collections::HashSet::with_capacity(poses.len());
        let names: Vec<String> = poses.iter().map(|p| p.digest[..len.min(p.digest.len())].to_owned()).collect();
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
        synthetic: node.synthetic,
    });
    for child in &node.children {
        let child_shared = if node.synthetic && child.depth == node.depth && child.pose_index.is_some() {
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
