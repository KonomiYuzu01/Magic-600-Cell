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

use crate::eval::{mat_iv, Class, FastEval, IvMat, MatInt, SmallMat};
use crate::kplus::{KMatSource, ORDER};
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

/// Lazily materialised canonical pose table for [`State::poses`], [`State::pose_ids`], [`State::pose_of`], and
/// [`State::record`]. Built only when a caller asks for the flat pose table; `apply`, `classify`, `straddler_set`, and
/// `digest` work directly on the factored coset representation.
struct PoseTable {
    pose_id: Vec<u32>,
    poses: Vec<Pose>,
}

/// A configuration: exact piece poses factored as `g_A = h_{u(A)} * k_A` (`h_0 = I`, `h_u` off-lattice, `k_A` in K⁺),
/// with each piece's lattice chamber image `slot[A] = k_A * A` so occupied regions are `h_{u(A)}(slot[A]_0)`.
/// Classification and commits operate on the small coset table `cosets` rather than unfactored `h_u * k_A` matrices.
#[derive(Clone)]
pub struct State {
    menu: Option<Arc<Menu>>,
    /// Coset frames: entry 0 is `None` (the lattice identity I); entry `u >= 1` is an exact off-lattice matrix `h_u`.
    cosets: Vec<Option<Arc<Mat4>>>,
    /// Per-coset metadata parallel to `cosets` (`None` at 0, `Some` for `u >= 1`).
    coset_meta: Vec<Option<Arc<PoseMeta>>>,
    /// Lookup from off-lattice coset matrix `h_u` to its coset id `u >= 1`.
    coset_lookup: HashMap<Mat4, u32>,
    /// Coset id per piece (`0` = on lattice).
    coset_id: Vec<u32>,
    /// Right K⁺ factor per piece (`0..ORDER`).
    k_id: Vec<u16>,
    /// Chamber image `k_id[p] * p` per piece: occupied region is `cosets[coset_id[p]](slot[p]_0)`.
    slot: Vec<u32>,
    /// Number of pieces currently off the lattice (`coset_id[p] != 0`).
    off_count: usize,
    /// Shared K⁺ matrix table from the context, populated on first non-identity write.
    kmat: Option<Arc<KMatSource>>,
    /// Off-lattice coset groups (coset id, ascending members), valid until the next change.
    groups: Option<Arc<Vec<(u32, Vec<u32>)>>>,
    /// Anchor splits by coset id (over members' `slot[p]`), valid until the next change.
    anchors: HashMap<u32, Anchors>,
    /// The digest once it was asked, valid until the next change.
    digest: OnceLock<String>,
    /// Lazily materialised canonical flat pose table, valid until the next change.
    table: OnceLock<Arc<PoseTable>>,
}

impl State {
    /// The solved configuration; `menu` is `None` in free mode.
    pub fn new(menu: Option<Arc<Menu>>) -> State {
        State {
            menu,
            cosets: vec![None],
            coset_meta: vec![None],
            coset_lookup: HashMap::new(),
            coset_id: vec![0; NP],
            k_id: vec![0; NP],
            slot: (0..NP as u32).collect(),
            off_count: 0,
            kmat: None,
            groups: None,
            anchors: HashMap::new(),
            digest: OnceLock::new(),
            table: OnceLock::new(),
        }
    }

    /// The configuration whose piece p has the lattice pose `poses[p]` and chamber image `slots[p]`.
    pub(crate) fn of_lattice(ctx: &Context, menu: Option<Arc<Menu>>, poses: &[u16], slots: &[u32]) -> State {
        debug_assert_eq!(poses.len(), NP);
        debug_assert_eq!(slots.len(), NP);
        State {
            menu,
            cosets: vec![None],
            coset_meta: vec![None],
            coset_lookup: HashMap::new(),
            coset_id: vec![0; NP],
            k_id: poses.to_vec(),
            slot: slots.to_vec(),
            off_count: 0,
            kmat: Some(ctx.kplus.mats()),
            groups: None,
            anchors: HashMap::new(),
            digest: OnceLock::new(),
            table: OnceLock::new(),
        }
    }

    pub fn menu(&self) -> Option<&Menu> {
        self.menu.as_deref()
    }

    pub fn menu_arc(&self) -> Option<Arc<Menu>> {
        self.menu.clone()
    }

    /// The same configuration in free mode, where the exact inverse of a menu twist can be turned too.
    pub fn without_menu(&self) -> State {
        State { menu: None, ..self.clone() }
    }

    fn build_table(&self) -> Arc<PoseTable> {
        let mut poses = vec![Pose::K(0)];
        let mut pose_meta: Vec<Option<Arc<PoseMeta>>> = vec![None];
        if self.cosets.len() == 1 {
            let mut present = vec![false; ORDER];
            self.k_id.iter().for_each(|&k| present[k as usize] = true);
            let mut id_of = vec![0u32; ORDER];
            for k in 1..ORDER {
                if present[k] {
                    id_of[k] = poses.len() as u32;
                    poses.push(Pose::K(k as u16));
                }
            }
            return Arc::new(PoseTable {
                pose_id: self.k_id.iter().map(|&k| id_of[k as usize]).collect(),
                poses,
            });
        }
        let kmat = self.kmat.as_deref();
        let mut lookup: HashMap<Pose, u32> = HashMap::from([(Pose::K(0), 0)]);
        let mut pair_cache: HashMap<(u32, u16), u32> = HashMap::from([((0, 0), 0)]);
        let mut raw_ids = vec![0u32; NP];
        for p in 0..NP {
            let pair = (self.coset_id[p], self.k_id[p]);
            raw_ids[p] = *pair_cache.entry(pair).or_insert_with(|| {
                let (pose, meta) = match pair {
                    (0, k) => (Pose::K(k), None),
                    (u, 0) => (Pose::M(self.cosets[u as usize].clone().unwrap()), self.coset_meta[u as usize].clone()),
                    (u, k) => {
                        let m = self.coset_int(u as usize).mul_int_mat(kmat.unwrap().int_matrix(k));
                        let meta = Some(PoseMeta::of(&m));
                        (Pose::M(Arc::new(m)), meta)
                    }
                };
                *lookup.entry(pose.clone()).or_insert_with(|| {
                    poses.push(pose);
                    pose_meta.push(meta);
                    (poses.len() - 1) as u32
                })
            });
        }
        let mut rest: Vec<u32> = (1..poses.len() as u32).collect();
        rest.sort_unstable_by(|&a, &b| match (&poses[a as usize], &poses[b as usize]) {
            (Pose::K(ka), Pose::K(kb)) => ka.cmp(kb),
            (Pose::K(_), Pose::M(_)) => std::cmp::Ordering::Less,
            (Pose::M(_), Pose::K(_)) => std::cmp::Ordering::Greater,
            (Pose::M(_), Pose::M(_)) => pose_meta[a as usize].as_ref().unwrap().sort_key.cmp(&pose_meta[b as usize].as_ref().unwrap().sort_key),
        });
        let keep: Vec<u32> = std::iter::once(0).chain(rest).collect();
        let mut remap = vec![0u32; poses.len()];
        keep.iter().enumerate().for_each(|(n, &o)| remap[o as usize] = n as u32);
        Arc::new(PoseTable {
            pose_id: raw_ids.into_iter().map(|id| remap[id as usize]).collect(),
            poses: keep.iter().map(|&i| poses[i as usize].clone()).collect(),
        })
    }

    fn coset_int(&self, u: usize) -> MatInt {
        self.coset_meta[u]
            .as_deref()
            .and_then(|m| m.small.as_ref())
            .map(MatInt::from_small)
            .unwrap_or_else(|| MatInt::of(self.cosets[u].as_deref().expect("off-lattice coset")))
    }

    fn table(&self) -> &PoseTable {
        self.table.get_or_init(|| self.build_table())
    }

    pub fn pose_ids(&self) -> &[u32] {
        &self.table().pose_id
    }

    pub fn poses(&self) -> &[Pose] {
        &self.table().poses
    }

    pub fn pose_of(&self, piece: usize) -> &Pose {
        let t = self.table();
        &t.poses[t.pose_id[piece] as usize]
    }

    /// Exact K⁺ pose index of `piece`, or `None` when off-lattice, without materialising the flat pose table.
    pub(crate) fn kidx_of(&self, piece: usize) -> Option<u16> {
        (self.coset_id[piece] == 0).then(|| self.k_id[piece])
    }

    /// Factored coset tables for direct coset-level reads (`observe::cuts`): `(cosets, coset_meta, coset_id, k_id, slot)`.
    pub(crate) fn coset_entries(
        &self,
    ) -> (&[Option<Arc<Mat4>>], &[Option<Arc<PoseMeta>>], &[u32], &[u16], &[u32]) {
        (&self.cosets, &self.coset_meta, &self.coset_id, &self.k_id, &self.slot)
    }

    /// Number of coset frames currently stored (1 when all pieces are on the lattice).
    pub fn coset_count(&self) -> usize {
        self.cosets.len()
    }

    /// Approximate heap bytes currently held by this `State` (excluding shared `Context`/`Menu` tables).
    pub fn memory_bytes(&self) -> usize {
        use std::mem::size_of;
        let mut b = size_of::<State>()
            + (self.coset_id.capacity() + self.slot.capacity()) * size_of::<u32>()
            + self.k_id.capacity() * size_of::<u16>()
            + self.cosets.capacity() * (size_of::<Option<Arc<Mat4>>>() + size_of::<Option<Arc<PoseMeta>>>())
            + self.coset_lookup.capacity() * (size_of::<Mat4>() + size_of::<u32>() + 16);
        for (h, m) in self.cosets.iter().zip(&self.coset_meta) {
            if h.is_some() {
                b += size_of::<Mat4>() + size_of::<PoseMeta>() + m.as_deref().map_or(0, |x| x.sort_key.capacity());
            }
        }
        if let Some(g) = &self.groups {
            b += g.capacity() * size_of::<(u32, Vec<u32>)>() + g.iter().map(|(_, m)| m.capacity() * 4).sum::<usize>();
        }
        b += self.anchors.values().map(|a| a.capacity() * size_of::<(usize, Vec<u32>)>() + a.iter().map(|(_, s)| s.capacity() * 4).sum::<usize>()).sum::<usize>();
        if let Some(t) = self.table.get() {
            b += t.pose_id.capacity() * 4 + t.poses.capacity() * size_of::<Pose>();
        }
        b
    }

    fn piece_matrix<'a>(&'a self, ctx: &'a Context, piece: usize) -> Cow<'a, Mat4> {
        let (u, k) = (self.coset_id[piece] as usize, self.k_id[piece]);
        if u == 0 {
            Cow::Borrowed(ctx.kplus.matrix(k, &ctx.model))
        } else if k == 0 {
            Cow::Borrowed(self.cosets[u].as_deref().expect("off-lattice coset"))
        } else {
            Cow::Owned(self.coset_int(u).mul_int_mat(ctx.kplus.int_matrix(k, &ctx.model)))
        }
    }

    /// Exact pose of `piece`, without materialising the full flat pose table.
    pub(crate) fn piece_pose(&self, ctx: &Context, piece: usize) -> Pose {
        let u = self.coset_id[piece] as usize;
        if u == 0 {
            Pose::K(self.k_id[piece])
        } else {
            Pose::M(Arc::new(self.piece_matrix(ctx, piece).into_owned()))
        }
    }

    /// Whether `self`'s piece `p` has the exact same pose as `other`'s piece `q`, without materialising flat tables.
    pub(crate) fn piece_pose_eq(&self, ctx: &Context, p: usize, other: &State, q: usize) -> bool {
        let (u1, k1) = (self.coset_id[p] as usize, self.k_id[p]);
        let (u2, k2) = (other.coset_id[q] as usize, other.k_id[q]);
        match (u1 == 0, u2 == 0) {
            (true, true) => k1 == k2,
            (true, false) | (false, true) => false,
            (false, false) => {
                if k1 == k2 && self.cosets[u1] == other.cosets[u2] {
                    return true;
                }
                self.piece_matrix(ctx, p).as_ref() == other.piece_matrix(ctx, q).as_ref()
            }
        }
    }

    fn intern_coset(&mut self, m: Mat4) -> u32 {
        if let Some(&u) = self.coset_lookup.get(&m) {
            return u;
        }
        let u = self.cosets.len() as u32;
        let meta = PoseMeta::of(&m);
        let arc = Arc::new(m.clone());
        self.cosets.push(Some(arc));
        self.coset_meta.push(Some(meta));
        self.coset_lookup.insert(m, u);
        u
    }

    /// The exact matrix of a pose in the flat pose table.
    pub fn pose_matrix<'a>(&'a self, ctx: &'a Context, pid: u32) -> &'a Mat4 {
        match &self.table().poses[pid as usize] {
            Pose::K(k) => ctx.kplus.matrix(*k, &ctx.model),
            Pose::M(m) => m,
        }
    }

    pub fn is_lattice_piece(&self, piece: usize) -> bool {
        self.coset_id[piece] == 0
    }

    pub fn off_lattice_count(&self) -> usize {
        self.off_count
    }

    /// Every piece whose exact pose lies outside K⁺, ascending. Distinct from a blocked cap's [`State::straddler_set`].
    pub fn off_lattice_pieces(&self) -> Vec<u32> {
        self.coset_id.iter().enumerate().filter_map(|(p, &u)| (u != 0).then_some(p as u32)).collect()
    }

    pub fn moved_count(&self) -> usize {
        self.coset_id.iter().zip(&self.k_id).filter(|&(&u, &k)| u != 0 || k != 0).count()
    }

    /// Whether the off-lattice coset groups are cached, and how many coset anchor splits are cached.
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
        self.table = OnceLock::new();
    }

    /// The off-lattice coset groups: ascending coset id, members ascending. Checks `cancel` every 4,096 pieces when
    /// scanning off-lattice pieces and stores the cache only on completion.
    fn groups_until(&mut self, cancel: Cancel) -> Result<Arc<Vec<(u32, Vec<u32>)>>, Halt> {
        if let Some(g) = &self.groups {
            return Ok(g.clone());
        }
        if self.cosets.len() <= 1 {
            let empty = Arc::new(Vec::new());
            self.groups = Some(empty.clone());
            return Ok(empty);
        }
        let mut counts = vec![0usize; self.cosets.len()];
        for (p, &u) in self.coset_id.iter().enumerate() {
            if p % 4096 == 0 {
                cancel.check()?;
            }
            if u != 0 {
                counts[u as usize] += 1;
            }
        }
        let mut members: Vec<Vec<u32>> = counts.into_iter().map(Vec::with_capacity).collect();
        for (p, &u) in self.coset_id.iter().enumerate() {
            if u != 0 {
                members[u as usize].push(p as u32);
            }
        }
        let groups: Vec<(u32, Vec<u32>)> =
            members.into_iter().enumerate().filter(|(_, m)| !m.is_empty()).map(|(id, m)| (id as u32, m)).collect();
        let groups = Arc::new(groups);
        self.groups = Some(groups.clone());
        Ok(groups)
    }

    /// The anchor split of a coset group over members' occupied chambers `slot[p]`: repeatedly the cap held by the most
    /// remaining members (lowest pole on a tie), with the remaining members that it holds, in member order.
    /// Built with a flat pole->member CSR index so cost is linear in total signature entries, not quadratic in anchors.
    fn anchors(
        &mut self,
        ctx: &Context,
        uid: u32,
        members: &[u32],
        counts: &mut [u32; crate::model::POLES],
        touched: &mut Vec<u16>,
    ) -> Result<Anchors, EngineError> {
        if let Some(a) = self.anchors.get(&uid) {
            return Ok(a.clone());
        }
        let model = &ctx.model;
        if members.len() == 1 {
            let sig = model.signature(self.slot[members[0] as usize] as usize);
            let Some(&first) = sig.first() else {
                return Err(EngineError("a piece has an empty signature".into()));
            };
            let out = Arc::new(vec![(first as usize, vec![members[0]])]);
            self.anchors.insert(uid, out.clone());
            return Ok(out);
        }
        touched.clear();
        let mut total = 0usize;
        for &p in members {
            let sig = model.signature(self.slot[p as usize] as usize);
            if sig.is_empty() {
                for &c in touched.iter() {
                    counts[c as usize] = 0;
                }
                return Err(EngineError("a piece has an empty signature".into()));
            }
            for &c in sig {
                if counts[c as usize] == 0 {
                    touched.push(c);
                }
                counts[c as usize] += 1;
                total += 1;
            }
        }
        let (mut start, mut cursor, mut off) = ([0u32; crate::model::POLES], [0u32; crate::model::POLES], 0u32);
        for &c in touched.iter() {
            (start[c as usize], cursor[c as usize]) = (off, off);
            off += counts[c as usize];
        }
        let mut by_pole = vec![0u32; total];
        for (idx, &p) in members.iter().enumerate() {
            for &c in model.signature(self.slot[p as usize] as usize) {
                by_pole[cursor[c as usize] as usize] = idx as u32;
                cursor[c as usize] += 1;
            }
        }
        let (mut taken, mut remaining, mut out) = (vec![false; members.len()], members.len(), Vec::new());
        while remaining > 0 {
            let (mut best, mut a) = (0u32, usize::MAX);
            for &c in touched.iter() {
                let cnt = counts[c as usize];
                if cnt > best || (cnt == best && cnt > 0 && (c as usize) < a) {
                    (best, a) = (cnt, c as usize);
                }
            }
            if best == 0 {
                touched.iter().for_each(|&c| counts[c as usize] = 0);
                return Err(EngineError("a piece has an empty signature".into()));
            }
            let mut sel = Vec::with_capacity(best as usize);
            for &idx in &by_pole[start[a] as usize..cursor[a] as usize] {
                if !std::mem::replace(&mut taken[idx as usize], true) {
                    remaining -= 1;
                    let p = members[idx as usize];
                    sel.push(p);
                    model.signature(self.slot[p as usize] as usize).iter().for_each(|&c| counts[c as usize] -= 1);
                }
            }
            out.push((a, sel));
        }
        let out = Arc::new(out);
        self.anchors.insert(uid, out.clone());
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
        cl.counts.signature = (NP - self.off_count) as u64;
        let mut inside: Vec<u32> = Vec::new();
        let groups = self.groups_until(cancel)?;
        let pole = &model.poles[e];
        let pole_iv = &model.pole_iv[e];
        let (n1, n2) = (&model.n1[e], &model.n2[e]);
        let mut anchor_counts = [0u32; crate::model::POLES];
        let mut anchor_touched = Vec::with_capacity(64);
        for (uid, members) in groups.iter() {
            cancel.check()?;
            let had = self.anchors.contains_key(uid);
            let anchors = self.anchors(ctx, *uid, members, &mut anchor_counts, &mut anchor_touched)?;
            if !had {
                added_anchors.push(*uid);
            }
            let g = self.cosets[*uid as usize].as_deref().expect("off-lattice coset");
            let meta = self.coset_meta[*uid as usize].as_deref();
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
                    let (o, k) = reg.rep_of(self.slot[p as usize] as usize);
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
                                cl.straddle = Some(self.certificate_piece(ctx, p, *uid, e, &ev, below, above)?);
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
            for (p, (&u, &s)) in self.coset_id.iter().zip(&self.slot).enumerate() {
                if u == 0 && model.in_sig(s as usize, e) {
                    inside.push(p as u32);
                }
            }
            inside.sort_unstable();
            cl.inside = Some(inside);
        }
        Ok(cl)
    }

    fn certificate_piece(
        &self,
        ctx: &Context,
        p: u32,
        uid: u32,
        e: usize,
        ev: &FastEval<'_>,
        jneg: usize,
        jpos: usize,
    ) -> Result<Certificate, EngineError> {
        let k_p = self.k_id[p as usize];
        if k_p == 0 {
            let g = self.cosets[uid as usize].as_deref().expect("off-lattice coset");
            return self.certificate_mat(ctx, p, g, e, jneg, jpos);
        }
        // g_p(home_p[j]) = h_u * K_{k_p} * K_{t_p} * rep_vform[o][j] = h_u * K_{compose(k_p, t_p)} * rep_vform[o][j].
        // Reuse the coset's already-built FastEval without allocating PoseMeta or calling BigInt::sqrt.
        let (model, kp, reg) = (&ctx.model, &ctx.kplus, &ctx.regions);
        let (o, t_p) = reg.rep_of(p as usize);
        let k_total = kp.compose(k_p, t_p);
        let Class::Straddle { below, above, .. } = ev.classify_transported(
            kp.int_matrix(k_total, model),
            kp.int_mat_iv(k_total, model),
            &reg.rep_vform[o],
            reg.rep_iv[o].as_deref(),
            None,
        ) else {
            return Err(EngineError("a straddling piece did not straddle under its exact pose".into()));
        };
        let g = self.piece_matrix(ctx, p as usize);
        self.certificate_mat(ctx, p, g.as_ref(), e, below, above)
    }

    fn certificate_mat(
        &self,
        ctx: &Context,
        p: u32,
        g: &Mat4,
        e: usize,
        jneg: usize,
        jpos: usize,
    ) -> Result<Certificate, EngineError> {
        let model = &ctx.model;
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
        let g = self.piece_matrix(ctx, piece);
        let sig = model.signature(piece);
        model.posed_point_check(sig, g.as_ref(), below)
            && model.posed_point_check(sig, g.as_ref(), above)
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
        self.apply_inner(ctx, twist, budget, protect, cancel, false)
    }

    /// [`State::apply`] preserving cached anchor splits for untouched cosets across a batch derivation
    /// (`levels::derive_claimed`), which clears all caches before returning the derived state.
    pub(crate) fn apply_keeping_anchors(
        &mut self,
        ctx: &Context,
        twist: &Twist,
        protect: &[u32],
    ) -> Result<Outcome, EngineError> {
        self.apply_inner(ctx, twist, None, protect, Cancel::NEVER, true).map_err(|halt| EngineError(halt.into()))
    }

    pub(crate) fn clear_caches(&mut self) {
        self.groups = None;
        self.anchors.clear();
    }

    fn apply_inner(
        &mut self,
        ctx: &Context,
        twist: &Twist,
        budget: Option<u64>,
        protect: &[u32],
        cancel: Cancel,
        keep_anchors: bool,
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
        self.commit_inner(ctx, twist, &inside, keep_anchors)?;
        outcome.inside = inside;
        Ok(outcome)
    }

    /// Commits a twist already certified admissible on this exact state with its sorted `inside` set,
    /// preserving cached anchor splits for untouched off-lattice cosets (used only on ephemeral `RepairSearch` trials).
    pub(crate) fn commit_known(
        &mut self,
        ctx: &Context,
        twist: &Twist,
        inside: &[u32],
        cancel: Cancel,
    ) -> Result<(), Halt> {
        cancel.check()?;
        self.commit_inner(ctx, twist, inside, true)?;
        Ok(())
    }

    fn commit_inner(
        &mut self,
        ctx: &Context,
        twist: &Twist,
        inside: &[u32],
        keep_anchors: bool,
    ) -> Result<(), EngineError> {
        count(|w| w.turns += 1);
        if self.kmat.is_none() {
            self.kmat = Some(ctx.kplus.mats());
        }
        let old_anchors = if keep_anchors { std::mem::take(&mut self.anchors) } else { HashMap::new() };
        let mut uniq: Vec<u32> = inside.iter().map(|&p| self.coset_id[p as usize]).collect();
        uniq.sort_unstable();
        uniq.dedup();
        let old_len = self.cosets.len();
        // Per old coset id `u`: either `(0, Some(q))` (lands on lattice, left-multiplying k by q) or `(new_u, None)`.
        let mut action: HashMap<u32, (u32, Option<u16>)> = HashMap::with_capacity(uniq.len());
        let mut need_tables = false;
        for &u in &uniq {
            let next = match (u, twist.kidx) {
                (0, Some(t)) => {
                    if t != 0 {
                        need_tables = true;
                    }
                    (0, Some(t))
                }
                (0, None) => (self.intern_coset((*twist.matrix).clone()), None),
                (u, Some(_)) => {
                    let h = self.cosets[u as usize].as_deref().expect("off-lattice coset");
                    let m = matmul(&twist.matrix, h);
                    (self.intern_coset(m), None)
                }
                (u, None) => {
                    let h = self.cosets[u as usize].as_deref().expect("off-lattice coset");
                    let m = matmul(&twist.matrix, h);
                    match ctx.kplus.index_of_matrix(&m, &ctx.model) {
                        Some(q) => {
                            if q != 0 {
                                need_tables = true;
                            }
                            (0, Some(q))
                        }
                        None => (self.intern_coset(m), None),
                    }
                }
            };
            action.insert(u, next);
        }
        let touched = if keep_anchors && !old_anchors.is_empty() {
            let mut t = vec![false; self.cosets.len().max(old_len)];
            for &u in &uniq {
                t[u as usize] = true;
            }
            for &(n, _) in action.values() {
                t[n as usize] = true;
            }
            Some(t)
        } else {
            None
        };
        let tables = if need_tables { Some(crate::levels::tables(ctx)?) } else { None };
        for &p in inside {
            let idx = p as usize;
            let u = self.coset_id[idx];
            let (new_u, q) = action[&u];
            if u == 0 && new_u != 0 {
                self.off_count += 1;
            } else if u != 0 && new_u == 0 {
                self.off_count -= 1;
            }
            self.coset_id[idx] = new_u;
            if let Some(q) = q {
                if q != 0 {
                    self.k_id[idx] = ctx.kplus.compose(q, self.k_id[idx]);
                    self.slot[idx] = tables.as_ref().expect("tables").image(ctx, self.slot[idx] as usize, q);
                }
            }
        }
        let remap = self.compact_returning_remap();
        self.invalidate();
        if let Some(touched) = touched {
            for (old_uid, anchor) in old_anchors {
                let idx = old_uid as usize;
                if idx < touched.len() && !touched[idx] {
                    let new_uid = remap.as_ref().map_or(old_uid, |r| r[idx]);
                    if new_uid != u32::MAX {
                        self.anchors.insert(new_uid, anchor);
                    }
                }
            }
        }
        Ok(())
    }

    /// Drops unused coset frames and orders the rest canonically: lattice 0 first, then by exact `sort_key`.
    fn compact(&mut self) {
        let _ = self.compact_returning_remap();
    }

    fn compact_returning_remap(&mut self) -> Option<Vec<u32>> {
        let mut used = vec![false; self.cosets.len()];
        used[0] = true;
        for &u in &self.coset_id {
            used[u as usize] = true;
        }
        let mut rest: Vec<u32> = (1..self.cosets.len() as u32).filter(|&i| used[i as usize]).collect();
        rest.sort_unstable_by(|&a, &b| {
            let sa = &self.coset_meta[a as usize].as_ref().expect("coset meta").sort_key;
            let sb = &self.coset_meta[b as usize].as_ref().expect("coset meta").sort_key;
            sa.cmp(sb)
        });
        let keep: Vec<u32> = std::iter::once(0).chain(rest).collect();
        if keep.iter().enumerate().all(|(n, &i)| n as u32 == i) && keep.len() == self.cosets.len() {
            return None;
        }
        let mut remap = vec![u32::MAX; self.cosets.len()];
        for (n, &i) in keep.iter().enumerate() {
            remap[i as usize] = n as u32;
        }
        for u in self.coset_id.iter_mut() {
            *u = remap[*u as usize];
        }
        self.cosets = keep.iter().map(|&i| self.cosets[i as usize].clone()).collect();
        self.coset_meta = keep.iter().map(|&i| self.coset_meta[i as usize].clone()).collect();
        self.coset_lookup.retain(|_, u| used[*u as usize]);
        for u in self.coset_lookup.values_mut() {
            *u = remap[*u as usize];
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
        let mut moved: Vec<(u32, u16, u32)> = Vec::new();
        for p in 0..NP {
            let (u, k) = (self.coset_id[p], self.k_id[p]);
            if u != 0 || k != 0 {
                moved.push((u, k, p as u32));
            }
        }
        moved.sort_unstable();
        let mut runs: Vec<(Cow<str>, usize, usize)> = Vec::new();
        let mut cached_mi: Option<(u32, MatInt)> = None;
        let mut i = 0;
        while i < moved.len() {
            let (u, k, _) = moved[i];
            let start = i;
            i += 1;
            while i < moved.len() && moved[i].0 == u && moved[i].1 == k {
                i += 1;
            }
            let key: Cow<str> = if u == 0 {
                Cow::Borrowed(ctx.kplus.text(k, &ctx.model))
            } else if k == 0 {
                Cow::Borrowed(&self.coset_meta[u as usize].as_ref().expect("coset meta").sort_key[1..])
            } else {
                if cached_mi.as_ref().is_none_or(|(cu, _)| *cu != u) {
                    cached_mi = Some((u, self.coset_int(u as usize)));
                }
                Cow::Owned(cached_mi.as_ref().unwrap().1.mul_int_spaced(ctx.kplus.int_matrix(k, &ctx.model)))
            };
            runs.push((key, start, i));
        }
        runs.sort_unstable_by(|a, b| a.0.cmp(&b.0));
        let mut bytes = Vec::new();
        let mut r = 0;
        while r < runs.len() {
            let key = &runs[r].0;
            let mut end_r = r + 1;
            while end_r < runs.len() && runs[end_r].0 == *key {
                end_r += 1;
            }
            bytes.extend_from_slice(key.as_bytes());
            if end_r == r + 1 {
                for &(_, _, p) in &moved[runs[r].1..runs[r].2] {
                    bytes.extend_from_slice(&(p as i32).to_le_bytes());
                }
            } else {
                let mut merged: Vec<u32> = Vec::new();
                for &(_, s, e) in &runs[r..end_r] {
                    merged.extend(moved[s..e].iter().map(|&(_, _, p)| p));
                }
                merged.sort_unstable();
                for p in merged {
                    bytes.extend_from_slice(&(p as i32).to_le_bytes());
                }
            }
            r = end_r;
        }
        c600_digest::sha256_hex(&bytes)
    }

    /// SHA-256 over one byte per piece: 1 on the lattice, 0 off it.
    pub fn lattice_digest(&self) -> String {
        let flags: Vec<u8> = self.coset_id.iter().map(|&u| u8::from(u == 0)).collect();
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

    /// [`State::straddler_set`], which `cancel` ends before the first item and between coset groups, anchors and pieces.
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
            for uid in added_anchors {
                self.anchors.remove(&uid);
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
        for (uid, members) in groups.iter() {
            cancel.check()?;
            let had = self.anchors.contains_key(uid);
            let anchors = self.anchors(ctx, *uid, members, &mut anchor_counts, &mut anchor_touched)?;
            if !had {
                added_anchors.push(*uid);
            }
            let g = self.cosets[*uid as usize].as_deref().expect("off-lattice coset");
            let meta = self.coset_meta[*uid as usize].as_deref();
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
                    let (o, k) = reg.rep_of(self.slot[p as usize] as usize);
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
                            certificates.push(self.certificate_piece(ctx, p, *uid, cap, &ev, below, above)?)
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
        let t = self.table();
        let table = t
            .poses
            .iter()
            .map(|p| match p {
                Pose::K(k) => json::object([("k", Value::Int(*k as i64))]),
                Pose::M(m) => json::object([("m", matrix_json(m))]),
            })
            .collect();
        let raw: Vec<u8> = t.pose_id.iter().flat_map(|id| id.to_le_bytes()).collect();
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
        let mut parsed: Vec<Pose> = Vec::with_capacity(table.len());
        let mut seen: HashMap<Pose, u32> = HashMap::with_capacity(table.len());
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
            if seen.insert(pose.clone(), index as u32).is_some() {
                return Err(format!("pose {index} repeats an earlier pose"));
            }
            parsed.push(pose);
        }
        if parsed.is_empty() {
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
        let mut state = State::new(menu);
        state.kmat = Some(ctx.kplus.mats());
        let mut coset_of_parsed: Vec<u32> = Vec::with_capacity(parsed.len());
        for pose in &parsed {
            match pose {
                Pose::K(_) => coset_of_parsed.push(0),
                Pose::M(m) => coset_of_parsed.push(state.intern_coset((**m).clone())),
            }
        }
        let tables = crate::levels::tables(ctx).map_err(|e| e.0)?;
        for (p, chunk) in raw.chunks_exact(4).enumerate() {
            let id = u32::from_le_bytes(chunk.try_into().expect("four bytes")) as usize;
            if id >= parsed.len() {
                return Err(format!("piece {p} names no pose"));
            }
            match &parsed[id] {
                Pose::K(0) => {}
                Pose::K(k) => {
                    state.k_id[p] = *k;
                    state.slot[p] = tables.image(ctx, p, *k);
                }
                Pose::M(_) => {
                    state.coset_id[p] = coset_of_parsed[id];
                    state.off_count += 1;
                }
            }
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
