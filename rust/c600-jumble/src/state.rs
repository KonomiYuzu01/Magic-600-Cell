//! Configurations of the rigid jumbling puzzle (state contract, sections 2, 3 and 5).
//!
//! Every piece has an exact pose, interned in a pose table: id 0 is the identity, a pose in K⁺ is kept by its K⁺ index
//! and any other pose by its exact matrix. A piece is on the lattice exactly when its pose lies in K⁺.
//!
//! A twist (c, g) is classified exactly for the cut of c. A lattice piece is classified by its transported signature.
//! Off-lattice pieces with one pose form a pose group, which is split by anchor caps a (a lies in the signature of every
//! piece of the subgroup): the posed cap region of a contains every posed piece region of the subgroup, so one exact
//! one-sided bound over its vertices certifies the whole subgroup. Otherwise every piece is classified over the
//! complete exact vertex set of its posed region. A straddling piece gives two exact points with h < 0 and h > 0, each
//! re-checked against all 1,200 constraints of its posed region before a certificate is issued. A budget of exact
//! evaluations may leave pieces without a certificate: the twist is then uncertain. A blocked, invalid, uncertain or
//! protection-refused twist changes nothing.
//!
//! The pose table is kept canonical after every commit (identity first, then by exact key), so equal configurations
//! have equal tables, and the digest covers the exact pose of every moved piece.

use std::borrow::Cow;
use std::cell::Cell;
use std::collections::HashMap;
use std::sync::{Arc, OnceLock};

use c600_kernel::json::{self, Value};
use num_traits::ToPrimitive;

use crate::eval::{mat_iv, Class, FastEval, IvMat, SmallMat};
use crate::kplus::ORDER;
use crate::model::NP;
use crate::q5::{is_rotation, json_int, matmul, matrix_from_json, matrix_json, matrix_spaced, matvec, Mat4, Vec4, Q5};
use crate::twist::{Menu, Twist};
use crate::{b64, codes, Context};

/// An internal failure: a broken invariant, never a refusal of the input.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EngineError(pub String);

impl std::fmt::Display for EngineError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for EngineError {}

/// The question whether to stop, which a read of a state asks between two of its items (K2 P7-03): often enough to end
/// within a few milliseconds of a yes, after which it asks nothing more and does nothing more. [`Cancel::NEVER`] has no
/// question and lets the read run to its end.
#[derive(Clone, Copy)]
pub struct Cancel<'a>(pub Option<&'a dyn Fn() -> bool>);

impl Cancel<'_> {
    pub const NEVER: Cancel<'static> = Cancel(None);

    /// [`Halt::Cancelled`] when the read is to stop.
    pub fn check(self) -> Result<(), Halt> {
        match self.0 {
            Some(stopped) if stopped() => Err(Halt::Cancelled),
            _ => Ok(()),
        }
    }
}

/// Why a read of a state has no answer: it was to stop ([`Cancel`]), or the engine failed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Halt {
    Cancelled,
    Failed(String),
}

impl From<String> for Halt {
    fn from(error: String) -> Halt {
        Halt::Failed(error)
    }
}

impl From<&str> for Halt {
    fn from(error: &str) -> Halt {
        Halt::Failed(error.to_owned())
    }
}

impl From<EngineError> for Halt {
    fn from(error: EngineError) -> Halt {
        Halt::Failed(error.0)
    }
}

/// The words of a read that was given no question, so that it can only fail.
impl From<Halt> for String {
    fn from(halt: Halt) -> String {
        match halt {
            Halt::Cancelled => "the read was cancelled".to_owned(),
            Halt::Failed(error) => error,
        }
    }
}

/// An exact pose: a K⁺ index or a matrix outside K⁺.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Pose {
    K(u16),
    M(Arc<Mat4>),
}

impl Pose {
    pub fn kidx(&self) -> Option<u16> {
        match self {
            Pose::K(k) => Some(*k),
            Pose::M(_) => None,
        }
    }
}

/// Cached exact and interval metadata for an off-lattice pose `Pose::M(m)`, bounded 1:1 by `State::poses`.
/// Shared across `State::clone` via `Arc` and dropped automatically when `State::compact` removes unused poses.
pub(crate) struct PoseMeta {
    /// `"M" + matrix_spaced(m)`, matching [`Pose::sort_key`]; `&sort_key[1..]` is the canonical matrix text.
    pub(crate) sort_key: String,
    /// Proven 2^40 interval enclosure of `m`.
    pub(crate) iv: Option<IvMat>,
    /// Exact common-denominator integer form when all entries and LCM denominator fit in `|v| < 2^45`.
    pub(crate) small: Option<SmallMat>,
}

impl PoseMeta {
    fn of(m: &Mat4) -> Arc<PoseMeta> {
        Arc::new(PoseMeta { sort_key: format!("M{}", matrix_spaced(m)), iv: mat_iv(m), small: SmallMat::from_mat4(m) })
    }
}

/// How the certified pieces were certified.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Counts {
    pub signature: u64,
    pub group_superset: u64,
    pub piece_vertices: u64,
}

/// Two exact points of a posed piece region on either side of a cut, both re-checked against the whole region.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Certificate {
    pub piece: u32,
    pub grip: usize,
    pub orbit: usize,
    pub transport: u16,
    pub vertex_below: usize,
    pub vertex_above: usize,
    pub point_below: Vec4,
    pub point_above: Vec4,
    pub h_below: Q5,
    pub h_above: Q5,
}

impl Certificate {
    pub fn to_json(&self) -> Value {
        let point = |p: &Vec4| Value::Array(p.iter().map(Q5::to_json).collect());
        json::object([
            ("piece", Value::Int(self.piece as i64)),
            ("grip", Value::Int(self.grip as i64)),
            ("orbit", Value::Int(self.orbit as i64)),
            ("transport", Value::Int(self.transport as i64)),
            ("vertex_below", Value::Int(self.vertex_below as i64)),
            ("vertex_above", Value::Int(self.vertex_above as i64)),
            ("point_below", point(&self.point_below)),
            ("point_above", point(&self.point_above)),
            ("h_below", self.h_below.to_json()),
            ("h_above", self.h_above.to_json()),
            ("points_checked_against_all_constraints", Value::Bool(true)),
        ])
    }
}

/// The status of a twist or grip.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Admissible,
    Blocked,
    Invalid,
    Uncertain,
    /// Refused by pose-level protection.
    Protected,
}

impl Status {
    pub fn as_str(self) -> &'static str {
        match self {
            Status::Admissible => "admissible",
            Status::Blocked => "blocked",
            Status::Invalid => "invalid",
            Status::Uncertain => "uncertain",
            Status::Protected => "protected",
        }
    }

    /// The survey letter: a, b or u.
    pub fn letter(self) -> &'static str {
        match self {
            Status::Admissible => "a",
            Status::Blocked => "b",
            _ => "u",
        }
    }
}

/// The exact classification of every piece for one cut.
#[derive(Clone, Debug)]
pub struct Classification {
    pub grip: usize,
    /// The pieces inside the cap, ascending; `None` when not requested or when the scan stopped at a straddler.
    pub inside: Option<Vec<u32>>,
    pub straddle: Option<Certificate>,
    pub uncertain: u64,
    pub counts: Counts,
    pub exact_evaluations: u64,
}

impl Classification {
    fn new(grip: usize) -> Classification {
        Classification {
            grip,
            inside: None,
            straddle: None,
            uncertain: 0,
            counts: Counts::default(),
            exact_evaluations: 0,
        }
    }

    pub fn status(&self) -> Status {
        if self.straddle.is_some() {
            Status::Blocked
        } else if self.uncertain > 0 {
            Status::Uncertain
        } else {
            Status::Admissible
        }
    }
}

/// Selection 4: the pose-level Net protection report.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PoseProtection {
    /// The protected pieces, ascending.
    pub protected: Vec<u32>,
    /// The protected pieces whose pose would change, ascending.
    pub pieces: Vec<u32>,
}

impl PoseProtection {
    pub fn moves(&self) -> bool {
        !self.pieces.is_empty()
    }

    pub fn to_json(&self) -> Value {
        let ids = |v: &[u32]| Value::Array(v.iter().map(|&p| Value::Int(p as i64)).collect());
        json::object([
            ("level", Value::String("poses".into())),
            ("mode", Value::String("net".into())),
            ("protected", ids(&self.protected)),
            ("pieces", ids(&self.pieces)),
            ("verdict", Value::String(if self.moves() { "moves" } else { "clear" }.into())),
            ("first_refused_prefix", Value::Null),
        ])
    }
}

/// The outcome of a twist. Only an admissible outcome changed the state.
#[derive(Clone, Debug)]
pub struct Outcome {
    pub status: Status,
    pub grip: usize,
    /// The pieces that moved (the inside set), ascending; empty unless admissible.
    pub inside: Vec<u32>,
    /// The chapter 13 code and message of a refusal that has one.
    pub refusal: Option<(&'static str, String)>,
    pub straddle: Option<Certificate>,
    pub uncertain: u64,
    pub counts: Counts,
    pub exact_evaluations: u64,
    pub protection: Option<PoseProtection>,
}

impl Outcome {
    fn refused(status: Status, grip: usize, code: &'static str, message: String) -> Outcome {
        Outcome {
            status,
            grip,
            inside: Vec::new(),
            refusal: Some((code, message)),
            straddle: None,
            uncertain: 0,
            counts: Counts::default(),
            exact_evaluations: 0,
            protection: None,
        }
    }

    fn from_classification(cl: Classification) -> Outcome {
        Outcome {
            status: cl.status(),
            grip: cl.grip,
            inside: Vec::new(),
            refusal: None,
            straddle: cl.straddle,
            uncertain: cl.uncertain,
            counts: cl.counts,
            exact_evaluations: cl.exact_evaluations,
            protection: None,
        }
    }

    pub fn moved(&self) -> usize {
        self.inside.len()
    }
}

/// Every certified straddler of a named cap (the `straddlers` observation of the differential harness).
#[derive(Clone, Debug)]
pub struct StraddlerSet {
    pub pieces: Vec<u32>,
    pub certificates: Vec<Certificate>,
    pub uncertain: u64,
    pub counts: Counts,
    pub exact_evaluations: u64,
}

impl StraddlerSet {
    pub fn status(&self) -> &'static str {
        if self.uncertain > 0 {
            "uncertain"
        } else if self.pieces.is_empty() {
            "admissible"
        } else {
            "blocked"
        }
    }

    /// True when every piece was classified, with none left uncertain under a budget.
    pub fn is_complete(&self) -> bool {
        self.uncertain == 0
    }
}

type Anchors = Arc<Vec<(usize, Vec<u32>)>>;

/// What this thread has done so far, for the tests that count it: what a session's opening costs is judged by these
/// counts and not by a clock.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Work {
    /// Pose digests computed ([`State::digest`]).
    pub digests: u64,
    /// Twists applied one at a time ([`State::apply`]).
    pub turns: u64,
    /// Letters given to a literal digest ([`crate::levels::word_digest`]).
    pub hashed: u64,
}

thread_local! {
    static WORK: Cell<Work> = const { Cell::new(Work { digests: 0, turns: 0, hashed: 0 }) };
}

/// [`Work`] of this thread so far.
pub fn work() -> Work {
    WORK.with(Cell::get)
}

pub(crate) fn count(done: impl FnOnce(&mut Work)) {
    let mut work = work();
    done(&mut work);
    WORK.with(|w| w.set(work));
}

/// Saved `State` cache fields so a multi-step read can leave caches unchanged on cancellation.
pub(crate) struct CacheSnapshot {
    groups: Option<Arc<Vec<(u32, Vec<u32>)>>>,
    anchors: HashMap<u32, Anchors>,
}

/// A configuration: the pose of every piece, an optional twist menu, and caches that never change a result.
#[derive(Clone)]
pub struct State {
    menu: Option<Arc<Menu>>,
    pose_id: Vec<u32>,
    poses: Vec<Pose>,
    /// Per-pose metadata parallel to `poses` (`None` for `Pose::K`, `Some` for `Pose::M`).
    pose_meta: Vec<Option<Arc<PoseMeta>>>,
    lookup: HashMap<Pose, u32>,
    /// Off-lattice pose groups (pose id, ascending members), valid until the next change.
    groups: Option<Arc<Vec<(u32, Vec<u32>)>>>,
    /// Anchor splits by pose id, valid until the next change.
    anchors: HashMap<u32, Anchors>,
    /// The digest once it was asked, valid until the next change.
    digest: OnceLock<String>,
}

impl State {
    /// The solved configuration; `menu` is `None` in free mode.
    pub fn new(menu: Option<Arc<Menu>>) -> State {
        let identity = Pose::K(0);
        State {
            menu,
            pose_id: vec![0; NP],
            poses: vec![identity.clone()],
            pose_meta: vec![None],
            lookup: HashMap::from([(identity, 0)]),
            groups: None,
            anchors: HashMap::new(),
            digest: OnceLock::new(),
        }
    }

    /// The configuration whose piece p has the lattice pose `poses[p]`, one K⁺ index for each piece, with the canonical
    /// table that [`State::apply`] leaves.
    pub(crate) fn of_lattice(menu: Option<Arc<Menu>>, poses: &[u16]) -> State {
        let mut id_of = vec![0u32; ORDER];
        poses.iter().for_each(|&k| id_of[k as usize] = 1);
        id_of[0] = 0;
        let mut state = State::new(menu);
        for k in 1..ORDER {
            if id_of[k] != 0 {
                id_of[k] = state.intern(Pose::K(k as u16));
            }
        }
        state.pose_id = poses.iter().map(|&k| id_of[k as usize]).collect();
        state
    }

    pub fn menu(&self) -> Option<&Menu> {
        self.menu.as_deref()
    }

    pub fn menu_arc(&self) -> Option<Arc<Menu>> {
        self.menu.clone()
    }

    pub fn pose_ids(&self) -> &[u32] {
        &self.pose_id
    }

    pub fn poses(&self) -> &[Pose] {
        &self.poses
    }

    pub fn pose_of(&self, piece: usize) -> &Pose {
        &self.poses[self.pose_id[piece] as usize]
    }

    fn intern(&mut self, pose: Pose) -> u32 {
        if let Some(&i) = self.lookup.get(&pose) {
            return i;
        }
        let i = self.poses.len() as u32;
        let meta = match &pose {
            Pose::K(_) => None,
            Pose::M(m) => Some(PoseMeta::of(m)),
        };
        self.poses.push(pose.clone());
        self.pose_meta.push(meta);
        self.lookup.insert(pose, i);
        i
    }

    pub(crate) fn pose_meta(&self, pid: u32) -> Option<&PoseMeta> {
        self.pose_meta[pid as usize].as_deref()
    }

    fn intern_matrix(&mut self, ctx: &Context, m: Mat4) -> u32 {
        match ctx.kplus.index_of_matrix(&m, &ctx.model) {
            Some(k) => self.intern(Pose::K(k)),
            None => self.intern(Pose::M(Arc::new(m))),
        }
    }

    /// The exact matrix of a pose.
    pub fn pose_matrix<'a>(&'a self, ctx: &'a Context, pid: u32) -> &'a Mat4 {
        match &self.poses[pid as usize] {
            Pose::K(k) => ctx.kplus.matrix(*k, &ctx.model),
            Pose::M(m) => m,
        }
    }

    pub fn is_lattice_piece(&self, piece: usize) -> bool {
        self.pose_of(piece).kidx().is_some()
    }

    pub fn off_lattice_count(&self) -> usize {
        self.pose_id.iter().filter(|&&id| self.poses[id as usize].kidx().is_none()).count()
    }

    /// Every piece whose exact pose lies outside K⁺, ascending. Distinct from a blocked cap's [`State::straddler_set`].
    pub fn off_lattice_pieces(&self) -> Vec<u32> {
        self.pose_id
            .iter()
            .enumerate()
            .filter_map(|(p, &id)| self.poses[id as usize].kidx().is_none().then_some(p as u32))
            .collect()
    }

    pub fn moved_count(&self) -> usize {
        self.pose_id.iter().filter(|&&id| id != 0).count()
    }

    /// Whether the off-lattice pose groups are cached, and how many pose anchor splits are cached.
    pub fn cache_state(&self) -> (bool, usize) {
        (self.groups.is_some(), self.anchors.len())
    }

    pub(crate) fn cache_snapshot(&self) -> CacheSnapshot {
        CacheSnapshot { groups: self.groups.clone(), anchors: self.anchors.clone() }
    }

    pub(crate) fn restore_cache(&mut self, snap: CacheSnapshot) {
        self.groups = snap.groups;
        self.anchors = snap.anchors;
    }

    fn invalidate(&mut self) {
        self.groups = None;
        self.anchors.clear();
        self.digest = OnceLock::new();
    }

    /// The off-lattice pose groups: ascending pose id, members ascending. Checks `cancel` every 4,096 pieces when
    /// scanning off-lattice poses and stores the cache only on completion.
    fn groups_until(&mut self, cancel: Cancel) -> Result<Arc<Vec<(u32, Vec<u32>)>>, Halt> {
        if let Some(g) = &self.groups {
            return Ok(g.clone());
        }
        if self.poses.iter().all(|p| p.kidx().is_some()) {
            let empty = Arc::new(Vec::new());
            self.groups = Some(empty.clone());
            return Ok(empty);
        }
        let mut counts = vec![0usize; self.poses.len()];
        for (p, &id) in self.pose_id.iter().enumerate() {
            if p % 4096 == 0 {
                cancel.check()?;
            }
            if self.poses[id as usize].kidx().is_none() {
                counts[id as usize] += 1;
            }
        }
        let mut members: Vec<Vec<u32>> = counts.into_iter().map(Vec::with_capacity).collect();
        for (p, &id) in self.pose_id.iter().enumerate() {
            if self.poses[id as usize].kidx().is_none() {
                members[id as usize].push(p as u32);
            }
        }
        let groups: Vec<(u32, Vec<u32>)> =
            members.into_iter().enumerate().filter(|(_, m)| !m.is_empty()).map(|(id, m)| (id as u32, m)).collect();
        let groups = Arc::new(groups);
        self.groups = Some(groups.clone());
        Ok(groups)
    }

    /// The anchor split of a pose group: repeatedly the cap held by the most remaining members (lowest pole on a tie),
    /// with the remaining members that it holds, in member order. Uses caller-owned scratch (`counts` all zero on entry
    /// and restored to zero on exit) so small groups touch only the poles present in their signatures.
    fn anchors(
        &mut self,
        ctx: &Context,
        pid: u32,
        members: &[u32],
        counts: &mut [u32; crate::model::POLES],
        touched: &mut Vec<u16>,
    ) -> Result<Anchors, EngineError> {
        if let Some(a) = self.anchors.get(&pid) {
            return Ok(a.clone());
        }
        let model = &ctx.model;
        if members.len() == 1 {
            let sig = model.signature(members[0] as usize);
            let Some(&first) = sig.first() else {
                return Err(EngineError("a piece has an empty signature".into()));
            };
            let out = Arc::new(vec![(first as usize, vec![members[0]])]);
            self.anchors.insert(pid, out.clone());
            return Ok(out);
        }
        let mut left: Vec<u32> = members.to_vec();
        let mut out = Vec::new();
        touched.clear();
        for &p in &left {
            for &c in model.signature(p as usize) {
                if counts[c as usize] == 0 {
                    touched.push(c);
                }
                counts[c as usize] += 1;
            }
        }
        while !left.is_empty() {
            let mut best = 0u32;
            let mut a = usize::MAX;
            for &c in touched.iter() {
                let cnt = counts[c as usize];
                if cnt > best || (cnt == best && cnt > 0 && (c as usize) < a) {
                    best = cnt;
                    a = c as usize;
                }
            }
            if best == 0 {
                for &c in touched.iter() {
                    counts[c as usize] = 0;
                }
                return Err(EngineError("a piece has an empty signature".into()));
            }
            let mut sel = Vec::new();
            let mut rest = Vec::new();
            for &p in &left {
                if model.in_sig(p as usize, a) {
                    sel.push(p);
                } else {
                    rest.push(p);
                }
            }
            for &p in &sel {
                for &c in model.signature(p as usize) {
                    counts[c as usize] -= 1;
                }
            }
            out.push((a, sel));
            left = rest;
        }
        let out = Arc::new(out);
        self.anchors.insert(pid, out.clone());
        Ok(out)
    }

    /// Exact classification of every piece for the cut of pole e, with certificates.
    pub fn classify(
        &mut self,
        ctx: &Context,
        e: usize,
        need_inside: bool,
        stop_at_straddle: bool,
        budget: Option<u64>,
    ) -> Result<Classification, EngineError> {
        self.classify_until(ctx, e, need_inside, stop_at_straddle, budget, Cancel::NEVER)
            .map_err(|halt| EngineError(halt.into()))
    }

    /// [`State::classify`], which `cancel` ends before the first item and between pose groups, anchors and pieces.
    /// A cancelled call leaves `self`'s caches unchanged.
    pub fn classify_until(
        &mut self,
        ctx: &Context,
        e: usize,
        need_inside: bool,
        stop_at_straddle: bool,
        budget: Option<u64>,
        cancel: Cancel,
    ) -> Result<Classification, Halt> {
        cancel.check()?;
        let had_groups = self.groups.is_some();
        let mut added_anchors: Vec<u32> = Vec::new();
        let res = self.classify_inner(ctx, e, need_inside, stop_at_straddle, budget, cancel, &mut added_anchors);
        if matches!(res, Err(Halt::Cancelled)) {
            if !had_groups {
                self.groups = None;
            }
            for pid in added_anchors {
                self.anchors.remove(&pid);
            }
        }
        res
    }

    fn classify_inner(
        &mut self,
        ctx: &Context,
        e: usize,
        need_inside: bool,
        stop_at_straddle: bool,
        budget: Option<u64>,
        cancel: Cancel,
        added_anchors: &mut Vec<u32>,
    ) -> Result<Classification, Halt> {
        let (model, kp, reg) = (&ctx.model, &ctx.kplus, &ctx.regions);
        let mut cl = Classification::new(e);
        let mut inside: Vec<u32> = Vec::new();
        let ep_of_pose: Vec<u16> = self
            .poses
            .iter()
            .map(|pose| match pose {
                Pose::K(k) => kp.perms[kp.inv[*k as usize] as usize][e],
                Pose::M(_) => u16::MAX,
            })
            .collect();
        if need_inside {
            for (p, &id) in self.pose_id.iter().enumerate() {
                let ep = ep_of_pose[id as usize];
                if ep != u16::MAX {
                    cl.counts.signature += 1;
                    if model.in_sig(p, ep as usize) {
                        inside.push(p as u32);
                    }
                }
            }
        } else {
            for &id in &self.pose_id {
                if ep_of_pose[id as usize] != u16::MAX {
                    cl.counts.signature += 1;
                }
            }
        }
        let groups = self.groups_until(cancel)?;
        let pole = &model.poles[e];
        let pole_iv = &model.pole_iv[e];
        let (n1, n2) = (&model.n1[e], &model.n2[e]);
        let mut anchor_counts = [0u32; crate::model::POLES];
        let mut anchor_touched = Vec::with_capacity(64);
        for (pid, members) in groups.iter() {
            cancel.check()?;
            let had = self.anchors.contains_key(pid);
            let anchors = self.anchors(ctx, *pid, members, &mut anchor_counts, &mut anchor_touched)?;
            if !had {
                added_anchors.push(*pid);
            }
            let g = self.pose_matrix(ctx, *pid);
            let meta = self.pose_meta(*pid);
            let ev = FastEval::new(
                g,
                meta.and_then(|m| m.iv.as_ref()),
                meta.and_then(|m| m.small.as_ref()),
                pole,
                pole_iv,
                n1,
                n2,
            );
            for (anchor, sub) in anchors.iter() {
                cancel.check()?;
                if budget.is_some_and(|b| cl.exact_evaluations >= b) {
                    cl.uncertain += sub.len() as u64;
                    continue;
                }
                let left = budget.map(|b| b.saturating_sub(cl.exact_evaluations));
                let r = ev.classify_vform(reg.cap_vform(*anchor, kp, model), reg.cap_iv(*anchor, kp, model), left);
                cl.exact_evaluations += r.evaluations();
                match r {
                    Class::Uncertain(_) => {
                        cl.uncertain += sub.len() as u64;
                        continue;
                    }
                    Class::In(_) => {
                        cl.counts.group_superset += sub.len() as u64;
                        if need_inside {
                            inside.extend_from_slice(sub);
                        }
                        continue;
                    }
                    Class::Out(_) => {
                        cl.counts.group_superset += sub.len() as u64;
                        continue;
                    }
                    Class::Straddle { .. } => {}
                }
                for &p in sub {
                    cancel.check()?;
                    let left = budget.map(|b| b.saturating_sub(cl.exact_evaluations));
                    let (o, k) = reg.rep_of(p as usize);
                    let r = ev.classify_transported(
                        kp.int_matrix(k, model),
                        kp.int_mat_iv(k, model),
                        &reg.rep_vform[o],
                        reg.rep_iv[o].as_deref(),
                        left,
                    );
                    cl.exact_evaluations += r.evaluations();
                    match r {
                        Class::Uncertain(_) => cl.uncertain += 1,
                        Class::Straddle { below, above, .. } => {
                            if cl.straddle.is_none() {
                                cl.straddle = Some(self.certificate(ctx, p, *pid, e, below, above)?);
                            }
                            if stop_at_straddle {
                                return Ok(cl);
                            }
                        }
                        Class::In(_) => {
                            cl.counts.piece_vertices += 1;
                            if need_inside {
                                inside.push(p);
                            }
                        }
                        Class::Out(_) => cl.counts.piece_vertices += 1,
                    }
                }
            }
        }
        if need_inside {
            inside.sort_unstable();
            cl.inside = Some(inside);
        }
        Ok(cl)
    }

    fn certificate(
        &self,
        ctx: &Context,
        p: u32,
        pid: u32,
        e: usize,
        jneg: usize,
        jpos: usize,
    ) -> Result<Certificate, EngineError> {
        let model = &ctx.model;
        let g = self.pose_matrix(ctx, pid);
        let home = ctx.regions.vertices(p as usize, &ctx.kplus, model);
        let (xb, xa) = (matvec(g, &home[jneg]), matvec(g, &home[jpos]));
        let (hb, ha) = (model.h(e, &xb), model.h(e, &xa));
        let sig = model.signature(p as usize);
        if !(hb.sign() < 0
            && ha.sign() > 0
            && model.posed_point_check(sig, g, &xb)
            && model.posed_point_check(sig, g, &xa))
        {
            return Err(EngineError("a straddle certificate failed its exact re-check".into()));
        }
        let (orbit, transport) = ctx.regions.rep_of(p as usize);
        Ok(Certificate {
            piece: p,
            grip: e,
            orbit,
            transport,
            vertex_below: jneg,
            vertex_above: jpos,
            point_below: xb,
            point_above: xa,
            h_below: hb,
            h_above: ha,
        })
    }

    /// An independent check of a certificate against this state: both points lie in the piece's posed region, and
    /// h < 0 at the first and h > 0 at the second.
    pub fn check_certificate(&self, ctx: &Context, cap: usize, piece: usize, below: &Vec4, above: &Vec4) -> bool {
        if cap >= crate::model::POLES || piece >= NP {
            return false;
        }
        let model = &ctx.model;
        let g = self.pose_matrix(ctx, self.pose_id[piece]);
        let sig = model.signature(piece);
        model.posed_point_check(sig, g, below)
            && model.posed_point_check(sig, g, above)
            && model.h(cap, below).sign() < 0
            && model.h(cap, above).sign() > 0
    }

    /// Applies a twist if it is certified admissible and clears the protection; otherwise nothing changes.
    /// `protect` lists protected pieces (selection 4).
    pub fn apply(
        &mut self,
        ctx: &Context,
        twist: &Twist,
        budget: Option<u64>,
        protect: &[u32],
    ) -> Result<Outcome, EngineError> {
        self.apply_until(ctx, twist, budget, protect, Cancel::NEVER).map_err(|halt| EngineError(halt.into()))
    }

    /// [`State::apply`], which `cancel` ends before committing; a cancelled twist changes nothing.
    pub fn apply_until(
        &mut self,
        ctx: &Context,
        twist: &Twist,
        budget: Option<u64>,
        protect: &[u32],
        cancel: Cancel,
    ) -> Result<Outcome, Halt> {
        cancel.check()?;
        if let Some(menu) = &self.menu {
            if !menu.contains(ctx, twist) {
                return Ok(Outcome::refused(
                    Status::Invalid,
                    twist.grip,
                    codes::TWIST_OFF_MENU,
                    format!("The twist is not in menu {}", menu.name),
                ));
            }
        }
        let cl = self.classify_until(ctx, twist.grip, true, true, budget, cancel)?;
        if cl.status() != Status::Admissible {
            return Ok(Outcome::from_classification(cl));
        }
        let mut cl = cl;
        let inside = cl.inside.take().unwrap_or_default();
        let mut outcome = Outcome::from_classification(cl);
        if !protect.is_empty() {
            let mut protected = protect.to_vec();
            protected.sort_unstable();
            protected.dedup();
            // The pose of an inside piece changes from g_A to g g_A, so it changes exactly when g is not the identity.
            let pieces = if twist.kidx == Some(0) {
                Vec::new()
            } else {
                protected.iter().copied().filter(|p| inside.binary_search(p).is_ok()).collect()
            };
            let report = PoseProtection { protected, pieces };
            if report.moves() {
                outcome.status = Status::Protected;
                outcome.refusal = Some((
                    codes::PIECE_WOULD_MOVE,
                    format!("The twist would change the pose of protected piece {}", report.pieces[0]),
                ));
                outcome.protection = Some(report);
                return Ok(outcome);
            }
            outcome.protection = Some(report);
        }
        self.commit(ctx, twist, &inside);
        outcome.inside = inside;
        Ok(outcome)
    }

    /// Commits a twist already certified admissible on this exact state with its sorted `inside` set,
    /// preserving cached anchor splits for untouched off-lattice poses (used only on ephemeral `RepairSearch` trials).
    pub(crate) fn commit_known(
        &mut self,
        ctx: &Context,
        twist: &Twist,
        inside: &[u32],
        cancel: Cancel,
    ) -> Result<(), Halt> {
        cancel.check()?;
        self.commit_inner(ctx, twist, inside, true);
        Ok(())
    }

    /// Replaces g_A by g g_A for the inside pieces and makes the table canonical.
    fn commit(&mut self, ctx: &Context, twist: &Twist, inside: &[u32]) {
        self.commit_inner(ctx, twist, inside, false);
    }

    fn commit_inner(&mut self, ctx: &Context, twist: &Twist, inside: &[u32], keep_anchors: bool) {
        count(|w| w.turns += 1);
        let old_anchors = if keep_anchors { std::mem::take(&mut self.anchors) } else { HashMap::new() };
        let mut uniq: Vec<u32> = inside.iter().map(|&p| self.pose_id[p as usize]).collect();
        uniq.sort_unstable();
        uniq.dedup();
        let old_len = self.poses.len();
        let mut new_of = HashMap::with_capacity(uniq.len());
        for &u in &uniq {
            let n = match (self.poses[u as usize].kidx(), twist.kidx) {
                (Some(k), Some(t)) => self.intern(Pose::K(ctx.kplus.compose(t, k))),
                _ => {
                    let m = matmul(&twist.matrix, self.pose_matrix(ctx, u));
                    self.intern_matrix(ctx, m)
                }
            };
            new_of.insert(u, n);
        }
        let touched = if keep_anchors && !old_anchors.is_empty() {
            let mut t = vec![false; self.poses.len().max(old_len)];
            for &u in &uniq {
                t[u as usize] = true;
            }
            for &n in new_of.values() {
                t[n as usize] = true;
            }
            Some(t)
        } else {
            None
        };
        for &p in inside {
            let id = &mut self.pose_id[p as usize];
            *id = new_of[&*id];
        }
        let remap = self.compact_returning_remap();
        self.invalidate();
        if let Some(touched) = touched {
            for (old_pid, anchor) in old_anchors {
                let idx = old_pid as usize;
                if idx < touched.len() && !touched[idx] {
                    let new_pid = remap.as_ref().map_or(old_pid, |r| r[idx]);
                    if new_pid != u32::MAX {
                        self.anchors.insert(new_pid, anchor);
                    }
                }
            }
        }
    }

    /// Drops unused poses and orders the rest canonically: identity first, then by exact key.
    fn compact(&mut self) {
        let _ = self.compact_returning_remap();
    }

    fn compact_returning_remap(&mut self) -> Option<Vec<u32>> {
        let mut used = vec![false; self.poses.len()];
        used[0] = true;
        for &id in &self.pose_id {
            used[id as usize] = true;
        }
        let mut rest: Vec<u32> = (1..self.poses.len() as u32).filter(|&i| used[i as usize]).collect();
        rest.sort_unstable_by(|&a, &b| match (&self.poses[a as usize], &self.poses[b as usize]) {
            (Pose::K(ka), Pose::K(kb)) => ka.cmp(kb),
            (Pose::K(_), Pose::M(_)) => std::cmp::Ordering::Less,
            (Pose::M(_), Pose::K(_)) => std::cmp::Ordering::Greater,
            (Pose::M(_), Pose::M(_)) => {
                let sa = &self.pose_meta[a as usize].as_ref().expect("Pose::M has meta").sort_key;
                let sb = &self.pose_meta[b as usize].as_ref().expect("Pose::M has meta").sort_key;
                sa.cmp(sb)
            }
        });
        let keep: Vec<u32> = std::iter::once(0).chain(rest).collect();
        if keep.iter().enumerate().all(|(n, &i)| n as u32 == i) && keep.len() == self.poses.len() {
            return None;
        }
        let mut remap = vec![u32::MAX; self.poses.len()];
        for (n, &i) in keep.iter().enumerate() {
            remap[i as usize] = n as u32;
        }
        for id in self.pose_id.iter_mut() {
            *id = remap[*id as usize];
        }
        self.poses = keep.iter().map(|&i| self.poses[i as usize].clone()).collect();
        self.pose_meta = keep.iter().map(|&i| self.pose_meta[i as usize].clone()).collect();
        self.lookup.retain(|_, id| used[*id as usize]);
        for id in self.lookup.values_mut() {
            *id = remap[*id as usize];
        }
        self.invalidate();
        Some(remap)
    }

    /// The canonical digest: SHA-256 over the spaced JSON matrix and the sorted little-endian member IDs of every moved
    /// pose group, in key order. Equal configurations have equal digests. It is computed when it is first asked and kept
    /// until the state changes.
    pub fn digest(&self, ctx: &Context) -> String {
        self.digest.get_or_init(|| self.compute_digest(ctx)).clone()
    }

    fn compute_digest(&self, ctx: &Context) -> String {
        count(|w| w.digests += 1);
        let mut members: Vec<Vec<u32>> = vec![Vec::new(); self.poses.len()];
        for (p, &id) in self.pose_id.iter().enumerate() {
            if id != 0 {
                members[id as usize].push(p as u32);
            }
        }
        let key = |id: usize| match &self.poses[id] {
            Pose::K(k) => Cow::Borrowed(ctx.kplus.text(*k, &ctx.model)),
            Pose::M(_) => Cow::Borrowed(&self.pose_meta[id].as_ref().expect("Pose::M has meta").sort_key[1..]),
        };
        let groups = members.iter().enumerate().filter(|(_, m)| !m.is_empty());
        let mut items: Vec<(Cow<str>, &[u32])> = groups.map(|(id, m)| (key(id), m.as_slice())).collect();
        items.sort();
        let mut bytes = Vec::new();
        for (key, m) in items {
            bytes.extend_from_slice(key.as_bytes());
            for &p in m {
                bytes.extend_from_slice(&(p as i32).to_le_bytes());
            }
        }
        c600_digest::sha256_hex(&bytes)
    }

    /// SHA-256 over one byte per piece: 1 on the lattice, 0 off it.
    pub fn lattice_digest(&self) -> String {
        let flags: Vec<u8> = self.pose_id.iter().map(|&id| self.poses[id as usize].kidx().is_some() as u8).collect();
        c600_digest::sha256_hex(&flags)
    }

    /// The status of each grip, each classified exactly (the scan stops at the first straddler).
    pub fn survey(&mut self, ctx: &Context, grips: &[usize], budget: Option<u64>) -> Result<Vec<Status>, EngineError> {
        grips.iter().map(|&e| Ok(self.classify(ctx, e, false, true, budget)?.status())).collect()
    }

    /// Every certified straddler of cap `cap`; pieces a budget leaves unclassified count as uncertain only.
    pub fn straddler_set(
        &mut self,
        ctx: &Context,
        cap: usize,
        budget: Option<u64>,
    ) -> Result<StraddlerSet, EngineError> {
        self.straddler_set_until(ctx, cap, budget, Cancel::NEVER).map_err(|halt| EngineError(halt.into()))
    }

    /// [`State::straddler_set`], which `cancel` ends before the first item and between pose groups, anchors and pieces.
    /// A cancelled call leaves `self`'s caches unchanged.
    pub fn straddler_set_until(
        &mut self,
        ctx: &Context,
        cap: usize,
        budget: Option<u64>,
        cancel: Cancel,
    ) -> Result<StraddlerSet, Halt> {
        cancel.check()?;
        if cap >= crate::model::POLES {
            return Err(Halt::Failed(format!("cap {cap} is outside 0..599")));
        }
        let had_groups = self.groups.is_some();
        let mut added_anchors: Vec<u32> = Vec::new();
        let res = self.straddler_set_inner(ctx, cap, budget, cancel, &mut added_anchors);
        if matches!(res, Err(Halt::Cancelled)) {
            if !had_groups {
                self.groups = None;
            }
            for pid in added_anchors {
                self.anchors.remove(&pid);
            }
        }
        res
    }

    fn straddler_set_inner(
        &mut self,
        ctx: &Context,
        cap: usize,
        budget: Option<u64>,
        cancel: Cancel,
        added_anchors: &mut Vec<u32>,
    ) -> Result<StraddlerSet, Halt> {
        let (model, kp, reg) = (&ctx.model, &ctx.kplus, &ctx.regions);
        let mut cl = Classification::new(cap);
        cl.counts.signature = (NP - self.off_lattice_count()) as u64;
        let mut certificates = Vec::new();
        let groups = self.groups_until(cancel)?;
        let pole = &model.poles[cap];
        let pole_iv = &model.pole_iv[cap];
        let (n1, n2) = (&model.n1[cap], &model.n2[cap]);
        let mut anchor_counts = [0u32; crate::model::POLES];
        let mut anchor_touched = Vec::with_capacity(64);
        for (pid, members) in groups.iter() {
            cancel.check()?;
            let had = self.anchors.contains_key(pid);
            let anchors = self.anchors(ctx, *pid, members, &mut anchor_counts, &mut anchor_touched)?;
            if !had {
                added_anchors.push(*pid);
            }
            let g = self.pose_matrix(ctx, *pid);
            let meta = self.pose_meta(*pid);
            let ev = FastEval::new(
                g,
                meta.and_then(|m| m.iv.as_ref()),
                meta.and_then(|m| m.small.as_ref()),
                pole,
                pole_iv,
                n1,
                n2,
            );
            for (anchor, sub) in anchors.iter() {
                cancel.check()?;
                if budget.is_some_and(|b| cl.exact_evaluations >= b) {
                    cl.uncertain += sub.len() as u64;
                    continue;
                }
                let left = budget.map(|b| b.saturating_sub(cl.exact_evaluations));
                let r = ev.classify_vform(reg.cap_vform(*anchor, kp, model), reg.cap_iv(*anchor, kp, model), left);
                cl.exact_evaluations += r.evaluations();
                match r {
                    Class::Uncertain(_) => {
                        cl.uncertain += sub.len() as u64;
                        continue;
                    }
                    Class::Straddle { .. } => {}
                    _ => {
                        cl.counts.group_superset += sub.len() as u64;
                        continue;
                    }
                }
                for &p in sub {
                    cancel.check()?;
                    let left = budget.map(|b| b.saturating_sub(cl.exact_evaluations));
                    let (o, k) = reg.rep_of(p as usize);
                    let r = ev.classify_transported(
                        kp.int_matrix(k, model),
                        kp.int_mat_iv(k, model),
                        &reg.rep_vform[o],
                        reg.rep_iv[o].as_deref(),
                        left,
                    );
                    cl.exact_evaluations += r.evaluations();
                    match r {
                        Class::Uncertain(_) => cl.uncertain += 1,
                        Class::Straddle { below, above, .. } => {
                            certificates.push(self.certificate(ctx, p, *pid, cap, below, above)?)
                        }
                        _ => cl.counts.piece_vertices += 1,
                    }
                }
            }
        }
        certificates.sort_by_key(|c| c.piece);
        Ok(StraddlerSet {
            pieces: certificates.iter().map(|c| c.piece).collect(),
            certificates,
            uncertain: cl.uncertain,
            counts: cl.counts,
            exact_evaluations: cl.exact_evaluations,
        })
    }

    /// The state record: the canonical pose table, the little-endian pose IDs and the digest.
    pub fn record(&self, ctx: &Context) -> Value {
        let table = self
            .poses
            .iter()
            .map(|p| match p {
                Pose::K(k) => json::object([("k", Value::Int(*k as i64))]),
                Pose::M(m) => json::object([("m", matrix_json(m))]),
            })
            .collect();
        let raw: Vec<u8> = self.pose_id.iter().flat_map(|id| id.to_le_bytes()).collect();
        json::object([
            ("pose_table", Value::Array(table)),
            (
                "pose_ids",
                json::object([
                    ("encoding", Value::String("u32le-base64".into())),
                    ("count", Value::Int(NP as i64)),
                    ("sha256", Value::String(c600_digest::sha256_hex(&raw))),
                    ("data", Value::String(b64::encode(&raw))),
                ]),
            ),
            ("digest", Value::String(self.digest(ctx))),
        ])
    }

    /// Reads a state record exactly. The table must start with the identity, hold no repeated pose, and keep every
    /// pose in K⁺ as its index; every matrix entry must be an exact rotation. The stated digest must match.
    pub fn from_record(ctx: &Context, menu: Option<Arc<Menu>>, record: &Value) -> Result<State, String> {
        let table = record.get("pose_table").and_then(Value::as_array).ok_or("a state record needs a pose table")?;
        let mut state = State::new(menu);
        state.poses.clear();
        state.pose_meta.clear();
        state.lookup.clear();
        for (index, entry) in table.iter().enumerate() {
            let fields =
                entry.as_object().filter(|f| f.len() == 1).ok_or(format!("pose {index} needs one field, k or m"))?;
            let pose = if let Some(k) = fields.get("k") {
                let k = json_int(k).map_err(|e| format!("pose {index}: {e}"))?;
                let k =
                    k.to_u16().filter(|&k| (k as usize) < ORDER).ok_or(format!("pose {index}: k is not a K+ index"))?;
                Pose::K(k)
            } else if let Some(m) = fields.get("m") {
                let m = matrix_from_json(m).map_err(|e| format!("pose {index}: {e}"))?;
                if !is_rotation(&m) {
                    return Err(format!("pose {index} is not an exact rotation"));
                }
                if ctx.kplus.index_of_matrix(&m, &ctx.model).is_some() {
                    return Err(format!("pose {index} lies in K+ and must be stored by its index"));
                }
                Pose::M(Arc::new(m))
            } else {
                return Err(format!("pose {index} needs one field, k or m"));
            };
            if index == 0 && pose != Pose::K(0) {
                return Err("the pose table must start with the identity".into());
            }
            if state.lookup.insert(pose.clone(), index as u32).is_some() {
                return Err(format!("pose {index} repeats an earlier pose"));
            }
            let meta = match &pose {
                Pose::K(_) => None,
                Pose::M(m) => Some(PoseMeta::of(m)),
            };
            state.pose_meta.push(meta);
            state.poses.push(pose);
        }
        if state.poses.is_empty() {
            return Err("the pose table must start with the identity".into());
        }
        let ids = record.get("pose_ids").ok_or("a state record needs pose IDs")?;
        if ids.get("encoding").and_then(Value::as_str) != Some("u32le-base64")
            || ids.get("count").and_then(Value::as_i64) != Some(NP as i64)
        {
            return Err("pose IDs must be u32le-base64 with one ID per piece".into());
        }
        let raw = ids.get("data").and_then(Value::as_str).and_then(b64::decode).ok_or("pose IDs are not base64")?;
        if raw.len() != 4 * NP
            || ids.get("sha256").and_then(Value::as_str) != Some(c600_digest::sha256_hex(&raw).as_str())
        {
            return Err("pose IDs do not match their count and SHA-256".into());
        }
        for (p, chunk) in raw.chunks_exact(4).enumerate() {
            let id = u32::from_le_bytes(chunk.try_into().expect("four bytes"));
            if id as usize >= state.poses.len() {
                return Err(format!("piece {p} names no pose"));
            }
            state.pose_id[p] = id;
        }
        state.compact();
        if let Some(stated) = record.get("digest") {
            if stated.as_str() != Some(state.digest(ctx).as_str()) {
                return Err("the state record's digest differs from its poses".into());
            }
        }
        Ok(state)
    }
}
