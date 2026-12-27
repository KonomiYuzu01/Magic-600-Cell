//! Guarding tests for the six invariants of K2 performance work plus the second-opinion proof suite.
//!
//! Written before any engine optimization so every rule has a concrete guard and a test-only copy
//! of the original exact evaluator, classifier, straddler scan and repair oracle.
//! No floating-point type appears anywhere in this file or crate (CT-KN2-05).

use std::cell::Cell;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};

use c600_jumble::eval::{
    int_q5_iv, iv_mul_shift, iv_pullback, mat_iv, q5_iv, Class, Evaluator, SmallMat, IV_BOUND, IV_SHIFT, KAPPA_IV,
};
use c600_jumble::kplus::ORDER;
use c600_jumble::levels;
use c600_jumble::model::{KAPPA_FORM, NP, POLES, SIG_WORDS};
use c600_jumble::observe::{self, cuts::{self, RepairSearch, RepairStatus}};
use c600_jumble::q5::{
    dot, identity4, int_form, matmul, matrix_spaced, matvec, sign5, sign5_small, transpose, Mat4, Q5, SMALL_LIMIT,
};
use c600_jumble::regions::VForm;
use c600_jumble::state::{Cancel, Certificate, Classification, Counts, Halt, Pose, State, Status, StraddlerSet};
use c600_jumble::twist::{self, Menu, Twist};
use c600_jumble::Context;
use c600_kernel::json::{self, Value};
use num_bigint::BigInt;
use num_traits::{One, Signed, Zero};

fn repository() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..")
}

struct OldCutTables {
    by_pole: Vec<Vec<(u32, u32)>>,
    piece_of: Vec<u32>,
}

impl OldCutTables {
    fn build(ctx: &Context) -> OldCutTables {
        let model = &ctx.model;
        let mut sig_index: HashMap<[u64; SIG_WORDS], u32> = HashMap::with_capacity(NP);
        for p in 0..NP {
            sig_index.insert(*model.sig_bits(p), p as u32);
        }
        let core = NP as u32;
        let mut by_pole = vec![Vec::new(); POLES];
        for q in 0..NP {
            let bits = model.sig_bits(q);
            for &e in model.signature(q) {
                let mut lower = *bits;
                lower[e as usize / 64] &= !(1u64 << (e as usize % 64));
                let below = if lower.iter().all(|&w| w == 0) { Some(core) } else { sig_index.get(&lower).copied() };
                if let Some(below) = below {
                    by_pole[e as usize].push((below, q as u32));
                }
            }
        }
        let n_orbits = ctx.regions.reps.len();
        let mut piece_of = vec![0u32; n_orbits * ORDER];
        for (o, &rep) in ctx.regions.reps.iter().enumerate() {
            let sig = model.signature(rep as usize);
            for (k, perm) in ctx.kplus.perms.iter().enumerate() {
                let mut bits = [0u64; SIG_WORDS];
                for &e in sig {
                    let f = perm[e as usize] as usize;
                    bits[f / 64] |= 1u64 << (f % 64);
                }
                piece_of[o * ORDER + k] = sig_index[&bits];
            }
        }
        OldCutTables { by_pole, piece_of }
    }

    #[inline]
    fn image(&self, ctx: &Context, p: u32, k: u16) -> u32 {
        let (o, tr) = ctx.regions.rep_of(p as usize);
        self.piece_of[o * ORDER + ctx.kplus.compose(k, tr) as usize]
    }
}

struct Setup {
    ctx: Context,
    cuts: OldCutTables,
    menu_ia: Arc<Menu>,
    menu_ib: Arc<Menu>,
    menu_s4: Arc<Menu>,
    records_ia: Vec<Value>,
    records_ib: Vec<Value>,
    records_s4: Vec<Value>,
}

fn load_fixture(ctx: &Context, name: &str) -> (Arc<Menu>, Vec<Value>) {
    let raw = std::fs::read(repository().join("research/jumbling/fixtures").join(name)).expect("fixture");
    let doc = json::parse(&raw).expect("JSON");
    let menu = Arc::new(Menu::from_record(ctx, doc.get("menu").expect("menu")).expect("menu record"));
    let records =
        doc.get("journal").and_then(|j| j.get("records")).and_then(Value::as_array).expect("records").to_vec();
    (menu, records)
}

fn setup() -> &'static Setup {
    static SETUP: OnceLock<Setup> = OnceLock::new();
    SETUP.get_or_init(|| {
        let ctx = Context::load(&repository().join("assets")).expect("model");
        let cuts = OldCutTables::build(&ctx);
        let (menu_ia, records_ia) = load_fixture(&ctx, "wj-I_a.json");
        let (menu_ib, records_ib) = load_fixture(&ctx, "wj-I_b.json");
        let (menu_s4, records_s4) = load_fixture(&ctx, "wj-S4.json");
        Setup { ctx, cuts, menu_ia, menu_ib, menu_s4, records_ia, records_ib, records_s4 }
    })
}

struct Rng(u64);

impl Rng {
    fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    fn below(&mut self, n: usize) -> usize {
        (self.next_u64() as usize) % n
    }
}

// ================================================================================================
// Second-opinion oracle: test-only copy of the original exact BigInt math and state classification
// ================================================================================================

fn old_sign_of(x: &BigInt) -> i32 {
    if x.is_positive() {
        1
    } else if x.is_negative() {
        -1
    } else {
        0
    }
}

/// Test-only reference sign of x + y*sqrt(5), purely in BigInt.
fn old_sign5(x: &BigInt, y: &BigInt) -> i32 {
    let (sx, sy) = (old_sign_of(x), old_sign_of(y));
    if sy == 0 {
        return sx;
    }
    if sx == 0 || sx == sy {
        return if sx == 0 { sy } else { sx };
    }
    let t = x * x - BigInt::from(5) * y * y;
    let s = old_sign_of(&t);
    if sx > 0 {
        s
    } else {
        -s
    }
}

struct OldEvaluator {
    a: [BigInt; 4],
    b: [BigInt; 4],
    dy: BigInt,
}

impl OldEvaluator {
    fn new(g: &Mat4, pole: &[Q5]) -> OldEvaluator {
        let y: Vec<Q5> =
            (0..4).map(|j| dot(&[g[0][j].clone(), g[1][j].clone(), g[2][j].clone(), g[3][j].clone()], pole)).collect();
        let form = int_form(&y);
        let k3 = BigInt::from(KAPPA_FORM.2);
        let a = std::array::from_fn(|i| &form.a[i] * &k3);
        let b = std::array::from_fn(|i| &form.b[i] * &k3);
        OldEvaluator { a, b, dy: form.d }
    }

    fn sign_row(&self, e: i64, row: &[i64; 8]) -> i32 {
        let mut p = BigInt::zero();
        let mut q = BigInt::zero();
        for i in 0..4 {
            let (x, z) = (BigInt::from(row[i]), BigInt::from(row[4 + i]));
            p += &self.a[i] * &x + BigInt::from(5) * &self.b[i] * &z;
            q += &self.a[i] * &z + &self.b[i] * &x;
        }
        let de = &self.dy * BigInt::from(e);
        old_sign5(&(p - &de * KAPPA_FORM.0), &(q - &de * KAPPA_FORM.1))
    }

    fn classify(&self, v: &VForm, budget: Option<u64>) -> Class {
        let mut below = None;
        let mut above = None;
        let mut n = 0u64;
        for (j, row) in v.rows.iter().enumerate() {
            if budget.is_some_and(|b| n >= b) {
                return Class::Uncertain(n);
            }
            let s = self.sign_row(v.e, row);
            n += 1;
            if s < 0 {
                let first_below = *below.get_or_insert(j);
                if let Some(first_above) = above {
                    return Class::Straddle { n, below: first_below, above: first_above };
                }
            } else if s > 0 {
                let first_above = *above.get_or_insert(j);
                if let Some(first_below) = below {
                    return Class::Straddle { n, below: first_below, above: first_above };
                }
            }
        }
        match (below, above) {
            (None, _) => Class::In(n),
            (_, None) => Class::Out(n),
            _ => unreachable!(),
        }
    }
}

fn old_anchors(ctx: &Context, members: &[u32]) -> Vec<(usize, Vec<u32>)> {
    let model = &ctx.model;
    let mut left: Vec<u32> = members.to_vec();
    let mut out = Vec::new();
    let mut counts = vec![0u32; POLES];
    while !left.is_empty() {
        counts.iter_mut().for_each(|c| *c = 0);
        for &p in &left {
            for &c in model.signature(p as usize) {
                counts[c as usize] += 1;
            }
        }
        let best = *counts.iter().max().unwrap_or(&0);
        let a = counts.iter().position(|&c| c == best).unwrap_or(0);
        let (sel, rest): (Vec<u32>, Vec<u32>) = left.iter().partition(|&&p| model.in_sig(p as usize, a));
        out.push((a, sel));
        left = rest;
    }
    out
}

fn old_certificate(ctx: &Context, state: &State, p: u32, pid: u32, e: usize, jneg: usize, jpos: usize) -> Certificate {
    let model = &ctx.model;
    let g = state.pose_matrix(ctx, pid);
    let home = ctx.regions.vertices(p as usize, &ctx.kplus, model);
    let (xb, xa) = (matvec(g, &home[jneg]), matvec(g, &home[jpos]));
    let (hb, ha) = (model.h(e, &xb), model.h(e, &xa));
    let sig = model.signature(p as usize);
    assert!(
        hb.sign() < 0 && ha.sign() > 0 && model.posed_point_check(sig, g, &xb) && model.posed_point_check(sig, g, &xa)
    );
    let (orbit, transport) = ctx.regions.rep_of(p as usize);
    Certificate {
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
    }
}

/// Lightweight pose configuration for the independent old-way oracle: holds only the exact pose table and
/// per-piece pose IDs, completely independent of `State::apply`, `FastEval`, `SmallMat`, and `PoseMeta`.
struct OldState {
    poses: Vec<Pose>,
    pose_id: Vec<u32>,
}

impl OldState {
    fn from_state(state: &State) -> OldState {
        OldState { poses: state.poses().to_vec(), pose_id: state.pose_ids().to_vec() }
    }

    fn pose_matrix<'a>(&'a self, ctx: &'a Context, id: u32) -> &'a Mat4 {
        match &self.poses[id as usize] {
            Pose::K(k) => ctx.kplus.matrix(*k, &ctx.model),
            Pose::M(m) => m,
        }
    }

    fn apply_with_inside(&self, ctx: &Context, tw: &Twist, inside: &[u32]) -> OldState {
        let mut poses = self.poses.clone();
        let mut mapped: Vec<Option<u32>> = vec![None; self.poses.len()];
        let mut pose_id = self.pose_id.clone();
        for &p in inside {
            let id = self.pose_id[p as usize] as usize;
            let new_id = *mapped[id].get_or_insert_with(|| {
                let m = matmul(&tw.matrix, self.pose_matrix(ctx, id as u32));
                let np = match ctx.kplus.index_of_matrix(&m, &ctx.model) {
                    Some(k) => Pose::K(k),
                    None => Pose::M(Arc::new(m)),
                };
                if let Some(pos) = poses.iter().position(|x| x == &np) {
                    pos as u32
                } else {
                    poses.push(np);
                    (poses.len() - 1) as u32
                }
            });
            pose_id[p as usize] = new_id;
        }
        OldState { poses, pose_id }
    }

    fn apply(&self, ctx: &Context, tw: &Twist, cache: &mut OldClassCache) -> Option<OldState> {
        let cl = old_classify_raw(ctx, self, tw.grip, true, true, None, Some(cache));
        if cl.status() != Status::Admissible {
            return None;
        }
        Some(self.apply_with_inside(ctx, tw, cl.inside.as_deref().unwrap()))
    }
}

/// Pure-BigInt memo table for `old_classify_raw` inside `old_repair_oracle`: avoids re-evaluating
/// identical `(pose, cap, anchor/piece)` pairs across the 59 x |meeting| trials while still using only
/// `OldEvaluator` (zero `FastEval`, zero `SmallMat`).
#[derive(Default)]
struct OldClassCache {
    caps: HashMap<(u64, usize, usize), Class>,
    pieces: HashMap<(u64, usize, u32), Class>,
}

fn pose_hash(m: &Mat4) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    m.hash(&mut h);
    h.finish()
}

/// Test-only copy of the original State::classify using pure BigInt evaluation and no caches.
fn old_classify(
    ctx: &Context,
    state: &State,
    e: usize,
    need_inside: bool,
    stop_at_straddle: bool,
    budget: Option<u64>,
) -> Classification {
    old_classify_raw(ctx, &OldState::from_state(state), e, need_inside, stop_at_straddle, budget, None)
}

fn old_classify_raw(
    ctx: &Context,
    state: &OldState,
    e: usize,
    need_inside: bool,
    stop_at_straddle: bool,
    budget: Option<u64>,
    mut cache: Option<&mut OldClassCache>,
) -> Classification {
    let (model, kp, reg) = (&ctx.model, &ctx.kplus, &ctx.regions);
    let mut cl = Classification {
        grip: e,
        inside: None,
        straddle: None,
        uncertain: 0,
        counts: Counts::default(),
        exact_evaluations: 0,
    };
    let mut inside = Vec::new();
    let mut groups: Vec<Vec<u32>> = vec![Vec::new(); state.poses.len()];
    for (p, &id) in state.pose_id.iter().enumerate() {
        match state.poses[id as usize] {
            Pose::K(k) => {
                cl.counts.signature += 1;
                if need_inside {
                    let ep = kp.perms[kp.inv[k as usize] as usize][e];
                    if model.in_sig(p, ep as usize) {
                        inside.push(p as u32);
                    }
                }
            }
            Pose::M(_) => groups[id as usize].push(p as u32),
        }
    }
    for (pid, members) in groups.into_iter().enumerate() {
        if members.is_empty() {
            continue;
        }
        let g = state.pose_matrix(ctx, pid as u32);
        let ph = if cache.is_some() { pose_hash(g) } else { 0 };
        let mut ev_opt: Option<OldEvaluator> = None;
        for (anchor, sub) in old_anchors(ctx, &members) {
            if budget.is_some_and(|b| cl.exact_evaluations >= b) {
                cl.uncertain += sub.len() as u64;
                continue;
            }
            let left = budget.map(|b| b.saturating_sub(cl.exact_evaluations));
            let r = if budget.is_none() {
                if let Some(c) = cache.as_deref_mut() {
                    *c.caps.entry((ph, e, anchor)).or_insert_with(|| {
                        let ev = ev_opt.get_or_insert_with(|| OldEvaluator::new(g, &model.poles[e]));
                        ev.classify(reg.cap_vform(anchor, kp, model), None)
                    })
                } else {
                    let ev = ev_opt.get_or_insert_with(|| OldEvaluator::new(g, &model.poles[e]));
                    ev.classify(reg.cap_vform(anchor, kp, model), None)
                }
            } else {
                let ev = ev_opt.get_or_insert_with(|| OldEvaluator::new(g, &model.poles[e]));
                ev.classify(reg.cap_vform(anchor, kp, model), left)
            };
            cl.exact_evaluations += r.evaluations();
            match r {
                Class::Uncertain(_) => {
                    cl.uncertain += sub.len() as u64;
                    continue;
                }
                Class::In(_) => {
                    cl.counts.group_superset += sub.len() as u64;
                    if need_inside {
                        inside.extend_from_slice(&sub);
                    }
                    continue;
                }
                Class::Out(_) => {
                    cl.counts.group_superset += sub.len() as u64;
                    continue;
                }
                Class::Straddle { .. } => {}
            }
            for &p in &sub {
                let left = budget.map(|b| b.saturating_sub(cl.exact_evaluations));
                let r = if budget.is_none() {
                    if let Some(c) = cache.as_deref_mut() {
                        *c.pieces.entry((ph, e, p)).or_insert_with(|| {
                            let ev = ev_opt.get_or_insert_with(|| OldEvaluator::new(g, &model.poles[e]));
                            ev.classify(&reg.vform(p as usize, kp, model), None)
                        })
                    } else {
                        let ev = ev_opt.get_or_insert_with(|| OldEvaluator::new(g, &model.poles[e]));
                        ev.classify(&reg.vform(p as usize, kp, model), None)
                    }
                } else {
                    let ev = ev_opt.get_or_insert_with(|| OldEvaluator::new(g, &model.poles[e]));
                    ev.classify(&reg.vform(p as usize, kp, model), left)
                };
                cl.exact_evaluations += r.evaluations();
                match r {
                    Class::Uncertain(_) => cl.uncertain += 1,
                    Class::Straddle { below, above, .. } => {
                        if cl.straddle.is_none() {
                            let home = reg.vertices(p as usize, kp, model);
                            let (xb, xa) = (matvec(g, &home[below]), matvec(g, &home[above]));
                            let (hb, ha) = (model.h(e, &xb), model.h(e, &xa));
                            let sig = model.signature(p as usize);
                            assert!(
                                hb.sign() < 0
                                    && ha.sign() > 0
                                    && model.posed_point_check(sig, g, &xb)
                                    && model.posed_point_check(sig, g, &xa)
                            );
                            let (orbit, transport) = reg.rep_of(p as usize);
                            cl.straddle = Some(Certificate {
                                piece: p,
                                grip: e,
                                orbit,
                                transport,
                                vertex_below: below,
                                vertex_above: above,
                                point_below: xb,
                                point_above: xa,
                                h_below: hb,
                                h_above: ha,
                            });
                        }
                        if stop_at_straddle {
                            return cl;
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
    cl
}

/// Test-only copy of the original State::straddler_set using pure BigInt evaluation.
fn old_straddler_set(ctx: &Context, state: &State, cap: usize, budget: Option<u64>) -> StraddlerSet {
    let (model, kp, reg) = (&ctx.model, &ctx.kplus, &ctx.regions);
    let mut counts = Counts::default();
    let mut uncertain = 0u64;
    let mut exact_evaluations = 0u64;
    let mut groups: Vec<Vec<u32>> = vec![Vec::new(); state.poses().len()];
    for (p, &id) in state.pose_ids().iter().enumerate() {
        if state.poses()[id as usize].kidx().is_some() {
            counts.signature += 1;
        } else {
            groups[id as usize].push(p as u32);
        }
    }
    let mut certificates = Vec::new();
    for (pid, members) in groups.into_iter().enumerate() {
        if members.is_empty() {
            continue;
        }
        let ev = OldEvaluator::new(state.pose_matrix(ctx, pid as u32), &model.poles[cap]);
        for (anchor, sub) in old_anchors(ctx, &members) {
            if budget.is_some_and(|b| exact_evaluations >= b) {
                uncertain += sub.len() as u64;
                continue;
            }
            let left = budget.map(|b| b.saturating_sub(exact_evaluations));
            let r = ev.classify(reg.cap_vform(anchor, kp, model), left);
            exact_evaluations += r.evaluations();
            match r {
                Class::Uncertain(_) => {
                    uncertain += sub.len() as u64;
                    continue;
                }
                Class::Straddle { .. } => {}
                _ => {
                    counts.group_superset += sub.len() as u64;
                    continue;
                }
            }
            for &p in &sub {
                let left = budget.map(|b| b.saturating_sub(exact_evaluations));
                let r = ev.classify(&reg.vform(p as usize, kp, model), left);
                exact_evaluations += r.evaluations();
                match r {
                    Class::Uncertain(_) => uncertain += 1,
                    Class::Straddle { below, above, .. } => {
                        certificates.push(old_certificate(ctx, state, p, pid as u32, cap, below, above));
                    }
                    _ => counts.piece_vertices += 1,
                }
            }
        }
    }
    certificates.sort_by_key(|c| c.piece);
    StraddlerSet {
        pieces: certificates.iter().map(|c| c.piece).collect(),
        certificates,
        uncertain,
        counts,
        exact_evaluations,
    }
}

/// Test-only independent exact digest from pose matrices and piece IDs.
fn old_digest(ctx: &Context, state: &State) -> String {
    let mut members: Vec<Vec<u32>> = vec![Vec::new(); state.poses().len()];
    for (p, &id) in state.pose_ids().iter().enumerate() {
        if id != 0 {
            members[id as usize].push(p as u32);
        }
    }
    let mut items: Vec<(String, Vec<u32>)> = members
        .into_iter()
        .enumerate()
        .filter(|(_, m)| !m.is_empty())
        .map(|(id, m)| (matrix_spaced(state.pose_matrix(ctx, id as u32)), m))
        .collect();
    items.sort();
    let mut bytes = Vec::new();
    for (k, m) in items {
        bytes.extend_from_slice(k.as_bytes());
        for p in m {
            bytes.extend_from_slice(&(p as i32).to_le_bytes());
        }
    }
    c600_digest::sha256_hex(&bytes)
}

/// Test-only independent exact apply: classifies using `old_classify` (pure BigInt, no `FastEval`),
/// multiplies each inside piece's pose by `tw.matrix`, and rebuilds the state via `levels::state_of`.
fn old_apply_with_inside(ctx: &Context, state: &State, tw: &Twist, inside: &[u32]) -> State {
    let mut mapped: Vec<Option<Pose>> = vec![None; state.poses().len()];
    let mut poses: Vec<Pose> = state.pose_ids().iter().map(|&id| state.poses()[id as usize].clone()).collect();
    for &p in inside {
        let id = state.pose_ids()[p as usize] as usize;
        let new_pose = mapped[id].get_or_insert_with(|| {
            let m = matmul(&tw.matrix, state.pose_matrix(ctx, id as u32));
            match ctx.kplus.index_of_matrix(&m, &ctx.model) {
                Some(k) => Pose::K(k),
                None => Pose::M(Arc::new(m)),
            }
        });
        poses[p as usize] = new_pose.clone();
    }
    levels::state_of(ctx, state.menu_arc(), &poses).expect("old_apply state_of")
}

fn old_cap_n_only(ctx: &Context, state: &State, c: usize) -> i64 {
    let sc = observe::seam_cells(ctx, state).expect("seam_cells");
    let target = &ctx.model.poles[c];
    let matching_plane = sc.normals.iter().position(|n| n == target);
    match matching_plane {
        Some(pl) => sc.cells.iter().filter(|cell| cell.plane as usize == pl).count() as i64,
        None => 0,
    }
}

/// Independent exact calculation of `N_c` before and after every twist in `twists` at an admissible cap `c`,
/// using pure `BigInt` matrix products, `OldCutTables`, and `kplus.index_of_matrix` — zero `FastEval`,
/// zero `SmallMat`, zero `cap_cells_direct_until`, zero `RepairSearch`.
fn old_cap_n_all_twists(ctx: &Context, cuts: &OldCutTables, state: &OldState, c: usize, twists: &[Twist]) -> (i64, Vec<i64>) {
    let (model, kp) = (&ctx.model, &ctx.kplus);
    let core = NP as u32;
    let id4 = identity4();

    // Group active poses (those whose pullback of n_c is a pole) into K+-cosets directly via index_of_matrix.
    let mut dom_reps: Vec<Mat4> = vec![id4.clone()];
    let mut dom_reps_t: Vec<Mat4> = vec![id4.clone()];
    let mut dom_pole: Vec<usize> = vec![c];
    let mut pose_dom: Vec<Option<(usize, u16)>> = vec![None; state.poses.len()];
    for (pid, pose) in state.poses.iter().enumerate() {
        match pose {
            Pose::K(k) => pose_dom[pid] = Some((0, *k)),
            Pose::M(m) => {
                let pb = matvec(&transpose(m), &model.poles[c]);
                let Some(e) = model.pole_of(&pb) else { continue };
                let mut found = None;
                for d in 1..dom_reps.len() {
                    if let Some(k) = kp.index_of_matrix(&matmul(&dom_reps_t[d], m), model) {
                        found = Some((d, k));
                        break;
                    }
                }
                let (d, k) = match found {
                    Some(dk) => dk,
                    None => {
                        let d = dom_reps.len();
                        dom_reps_t.push(transpose(m));
                        dom_reps.push((**m).clone());
                        dom_pole.push(e);
                        (d, 0u16)
                    }
                };
                pose_dom[pid] = Some((d, k));
            }
        }
    }

    // Collect held chambers per active domain.
    let mut dom_chambers: Vec<Vec<u32>> = vec![Vec::new(); dom_reps.len()];
    for (p, &pid) in state.pose_id.iter().enumerate() {
        if let Some((d, k)) = pose_dom[pid as usize] {
            dom_chambers[d].push(cuts.image(ctx, p as u32, k));
        }
    }

    // Partition held cut cells of cap c into lower sides and upper sides.
    let mut lower_sides: Vec<(Mat4, HashSet<u32>)> = Vec::new();
    let mut upper_sides: Vec<(Mat4, Vec<u32>)> = Vec::new();
    let mut total_lo = 0i64;
    let mut total_up = 0i64;
    let mut now_aligned = 0i64;
    let mut mark = vec![0u32; NP + 1];
    for d in 0..dom_reps.len() {
        if dom_chambers[d].is_empty() && d != 0 {
            continue;
        }
        let stamp = (d + 1) as u32;
        for &ch in &dom_chambers[d] {
            mark[ch as usize] = stamp;
        }
        if d == 0 {
            mark[core as usize] = stamp;
        }
        let mut lo_ups = HashSet::new();
        let mut ups = Vec::new();
        for &(lo, up) in &cuts.by_pole[dom_pole[d]] {
            let lo_h = mark[lo as usize] == stamp;
            let up_h = mark[up as usize] == stamp;
            if lo_h {
                lo_ups.insert(up);
                total_lo += 1;
            }
            if up_h {
                ups.push(up);
                total_up += 1;
            }
            if lo_h && up_h {
                now_aligned += 1;
            }
        }
        if !lo_ups.is_empty() {
            lower_sides.push((dom_reps_t[d].clone(), lo_ups));
        }
        if !ups.is_empty() {
            upper_sides.push((dom_reps[d].clone(), ups));
        }
    }
    let now_n = total_lo + total_up - 2 * now_aligned;

    let mut after = Vec::with_capacity(twists.len());
    for tw in twists {
        if *tw.matrix == id4 {
            after.push(now_n);
            continue;
        }
        let mut matched = 0i64;
        for (rep_u, ups) in &upper_sides {
            let r_new = matmul(&tw.matrix, rep_u);
            for (rep_l_t, lo_ups) in &lower_sides {
                if let Some(k) = kp.index_of_matrix(&matmul(rep_l_t, &r_new), model) {
                    for &u in ups {
                        if lo_ups.contains(&cuts.image(ctx, u, k)) {
                            matched += 1;
                        }
                    }
                    break;
                }
            }
        }
        after.push(total_lo + total_up - 2 * matched);
    }
    (now_n, after)
}

/// Test-only brute-force exact repair-row oracle: uses `old_classify` + `old_apply` (independent of
/// `FastEval` and `State::apply`) and `old_cap_n_all_twists` (independent of `RepairSearch`, `SmallMat`,
/// and `cap_cells_direct_until`), for the first `max_items` non-identity items (or all of them when
/// `max_items >= twists_c.len()`).
fn old_repair_oracle(
    ctx: &Context,
    cuts_tbl: &OldCutTables,
    state: &State,
    cap: usize,
    max_items: usize,
) -> (Vec<usize>, Vec<Value>, Vec<Value>) {
    let menu = state.menu().expect("menu");
    let twists_c = menu.for_cap(ctx, cap).expect("twists_c");
    let id4 = identity4();
    let items: Vec<usize> = (0..twists_c.len()).filter(|&x| *twists_c[x].matrix != id4).take(max_items).collect();

    let mut cache = OldClassCache::default();
    let base = OldState::from_state(state);
    let cl_start = old_classify_raw(ctx, &base, cap, true, true, None, Some(&mut cache));
    assert_eq!(cl_start.status(), Status::Admissible, "cap admissible");
    let inside_c = cl_start.inside.expect("inside_c");
    let (now_c, after_c) = old_cap_n_all_twists(ctx, cuts_tbl, &base, cap, &twists_c);
    assert_eq!(now_c, old_cap_n_only(ctx, state, cap), "old_cap_n agrees with seam_cells");
    assert!(now_c > 0);

    // Meeting caps of cap in ascending order (computed directly from pole dot products, independent of cuts).
    let poles = &ctx.model.poles;
    let mut dots: Vec<Q5> = poles.iter().map(|n| dot(&poles[0], n)).collect();
    dots.sort_by(|a, b| b.cmp(a));
    let threshold = &dots[80];
    let domain: Vec<usize> = (0..POLES).filter(|&d| d != cap && dot(&poles[cap], &poles[d]) >= *threshold).collect();
    let mut meeting = Vec::new();
    for d in domain {
        if old_classify_raw(ctx, &base, d, false, true, None, Some(&mut cache)).status() == Status::Admissible
            && old_cap_n_all_twists(ctx, cuts_tbl, &base, d, &[]).0 > 0
        {
            meeting.push(d);
        }
    }

    let mut outcomes = Vec::new();
    let mut rows = Vec::new();
    for &x in &items {
        let sx = base.apply_with_inside(ctx, &twists_c[x], &inside_c);
        for &d in &meeting {
            let twists_d = menu.for_cap(ctx, d).expect("twists_d");
            let cl_d = old_classify_raw(ctx, &sx, d, false, true, None, Some(&mut cache));
            if cl_d.status() != Status::Admissible {
                outcomes.push(Value::Array(vec![
                    Value::Int(x as i64),
                    Value::Int(d as i64),
                    Value::Null,
                    Value::String("d_blocked_or_closed".into()),
                ]));
                continue;
            }
            let (n_d, after_d) = old_cap_n_all_twists(ctx, cuts_tbl, &sx, d, &twists_d);
            if n_d <= 0 {
                outcomes.push(Value::Array(vec![
                    Value::Int(x as i64),
                    Value::Int(d as i64),
                    Value::Null,
                    Value::String("d_blocked_or_closed".into()),
                ]));
                continue;
            }
            let (after_dy, y) = after_d.iter().enumerate().map(|(y, &v)| (v, y)).min().expect("non-empty menu");
            if after_dy >= n_d {
                outcomes.push(Value::Array(vec![
                    Value::Int(x as i64),
                    Value::Int(d as i64),
                    Value::Null,
                    Value::String("d_no_drop".into()),
                ]));
                continue;
            }
            let sxy = sx.apply(ctx, &twists_d[y], &mut cache).expect("d admissible for best y");
            let cl_c2 = old_classify_raw(ctx, &sxy, cap, false, true, None, Some(&mut cache));
            if cl_c2.status() != Status::Admissible {
                outcomes.push(Value::Array(vec![
                    Value::Int(x as i64),
                    Value::Int(d as i64),
                    Value::Null,
                    Value::String("c_blocked_or_closed".into()),
                ]));
                continue;
            }
            let (n_c, after_c2) = old_cap_n_all_twists(ctx, cuts_tbl, &sxy, cap, &twists_c);
            if n_c <= 0 {
                outcomes.push(Value::Array(vec![
                    Value::Int(x as i64),
                    Value::Int(d as i64),
                    Value::Null,
                    Value::String("c_blocked_or_closed".into()),
                ]));
                continue;
            }
            let (after_cz, z) = after_c2.iter().enumerate().map(|(z, &v)| (v, z)).min().expect("non-empty menu");
            let delta = (after_c[x] - now_c) + (after_dy - n_d) + (after_cz - n_c);
            if delta < 0 {
                rows.push(Value::Array(vec![
                    Value::Int(x as i64),
                    Value::Int(d as i64),
                    Value::Int(y as i64),
                    Value::Int(z as i64),
                    Value::Int(delta),
                ]));
            }
            outcomes.push(Value::Array(vec![
                Value::Int(x as i64),
                Value::Int(d as i64),
                Value::Int(delta),
                Value::Array(vec![Value::Int(y as i64), Value::Int(z as i64)]),
            ]));
        }
    }
    (meeting, rows, outcomes)
}

fn assert_classification_eq(ctx: &Context, state: &State, tag: &str, got: &Classification, want: &Classification) {
    assert_eq!(got.grip, want.grip, "{tag}: grip");
    assert_eq!(got.status(), want.status(), "{tag}: status");
    assert_eq!(got.inside, want.inside, "{tag}: inside");
    assert_eq!(got.uncertain, want.uncertain, "{tag}: uncertain");
    assert_eq!(got.counts.signature, want.counts.signature, "{tag}: signature count");
    if got.status() != Status::Blocked {
        assert_eq!(
            got.counts.group_superset + got.counts.piece_vertices,
            want.counts.group_superset + want.counts.piece_vertices,
            "{tag}: off-lattice certified count"
        );
    } else {
        for (which, cert) in [("got", got.straddle.as_ref()), ("want", want.straddle.as_ref())] {
            let cert = cert.unwrap_or_else(|| panic!("{tag}: {which} straddle witness missing"));
            assert_eq!(cert.grip, got.grip, "{tag}: {which} witness grip");
            assert!(
                state.check_certificate(ctx, got.grip, cert.piece as usize, &cert.point_below, &cert.point_above),
                "{tag}: {which} witness failed check_certificate for piece {}",
                cert.piece
            );
            assert_eq!(ctx.model.h(got.grip, &cert.point_below), cert.h_below, "{tag}: {which} h_below");
            assert_eq!(ctx.model.h(got.grip, &cert.point_above), cert.h_above, "{tag}: {which} h_above");
            let (orbit, transport) = ctx.regions.rep_of(cert.piece as usize);
            assert_eq!((cert.orbit, cert.transport), (orbit, transport), "{tag}: {which} orbit/transport");
            let g = state.pose_matrix(ctx, state.pose_ids()[cert.piece as usize]);
            let home = ctx.regions.vertices(cert.piece as usize, &ctx.kplus, &ctx.model);
            assert_eq!(matvec(g, &home[cert.vertex_below]), cert.point_below, "{tag}: {which} point_below");
            assert_eq!(matvec(g, &home[cert.vertex_above]), cert.point_above, "{tag}: {which} point_above");
        }
    }
}

fn assert_straddlers_eq(tag: &str, got: &StraddlerSet, want: &StraddlerSet) {
    assert_eq!(got.pieces, want.pieces, "{tag}: pieces");
    assert_eq!(got.certificates, want.certificates, "{tag}: certificates");
    assert_eq!(got.uncertain, want.uncertain, "{tag}: uncertain");
    assert_eq!(got.counts.signature, want.counts.signature, "{tag}: signature count");
    assert_eq!(
        got.counts.group_superset + got.counts.piece_vertices,
        want.counts.group_superset + want.counts.piece_vertices,
        "{tag}: off-lattice certified count"
    );
}

fn apply_records(ctx: &Context, menu: &Arc<Menu>, records: &[Value], n: usize) -> State {
    let mut st = State::new(Some(menu.clone()));
    for (i, rec) in records.iter().take(n).enumerate() {
        let tw = Twist::from_record(ctx, rec).expect("record twist");
        let out = st.apply(ctx, &tw, None, &[]).expect("apply");
        assert_eq!(out.status, Status::Admissible, "record {i}");
    }
    st
}

fn find_misaligned_with_meeting(ctx: &Context, state: &State) -> usize {
    let mut probe = state.clone();
    let summary = cuts::rim_summary(ctx, &mut probe, None, None).expect("rim_summary");
    let rows = summary.get("rows").and_then(Value::as_array).expect("rows");
    let open = |c: usize| rows[c].get("N_c").and_then(Value::as_i64).is_some_and(|n| n > 0);
    let mut first_open = None;
    for c in (0..POLES).filter(|&c| open(c)) {
        if first_open.is_none() {
            first_open = Some(c);
        }
        let cov = cuts::covers(ctx, &mut probe, c as i64, Some(0)).expect("covers");
        let has_m = cov
            .get("domain")
            .and_then(Value::as_array)
            .expect("domain")
            .iter()
            .filter_map(Value::as_i64)
            .any(|d| open(d as usize));
        if has_m {
            return c;
        }
    }
    first_open.expect("no misaligned cap")
}

// ================================================================================================
// Guarding tests for the six rules of TASK.md
// ================================================================================================

/// Rule 1: Exactness — every answer (pose, digest, inside set, straddlers, refusal, witness, counts,
/// record bytes) matches the old exact BigInt path, including hand-made cases near zero that force
/// the exact fallback past any integer-interval fast filter.
#[test]
fn rule1_exact_answers_and_near_zero_fallback() {
    let s = setup();

    // 1a. Hand-made near-zero cases for Evaluator::sign_row and sign5:
    // Exact zero: y = (kappa, 0, 0, 0), v = (1, 0, 0, 0) => y.v - kappa == 0.
    // Perturbations by +/- 1 / 2^180 around kappa: strictly narrower than any 64/128-bit fixed-point
    // interval, forcing the exact BigInt fallback to decide the sign.
    let kappa = Q5::of(KAPPA_FORM.0, KAPPA_FORM.1, KAPPA_FORM.2);
    let tiny = Q5::new(BigInt::one(), BigInt::zero(), BigInt::one() << 180usize);
    let y_zero = [kappa.clone(), Q5::zero(), Q5::zero(), Q5::zero()];
    let y_plus = [kappa.add(&tiny), Q5::zero(), Q5::zero(), Q5::zero()];
    let y_minus = [kappa.sub(&tiny), Q5::zero(), Q5::zero(), Q5::zero()];
    let unit_row = [1i64, 0, 0, 0, 0, 0, 0, 0];
    assert_eq!(Evaluator::new(&y_zero).sign_row(1, &unit_row), 0, "exact zero");
    assert_eq!(Evaluator::new(&y_plus).sign_row(1, &unit_row), 1, "+2^-180 fallback");
    assert_eq!(Evaluator::new(&y_minus).sign_row(1, &unit_row), -1, "-2^-180 fallback");

    // Lucas-Fibonacci irrational near-zero: L_n - F_n*sqrt(5) has |L_n^2 - 5 F_n^2| = 4.
    // Put y_0 = kappa + (L_n - F_n*sqrt(5)) / 2^200 for n = 200..220 (alternating + and -).
    let (mut l0, mut l1) = (BigInt::from(2), BigInt::from(1));
    let (mut f0, mut f1) = (BigInt::from(0), BigInt::from(1));
    for n in 0..=220usize {
        if n >= 200 {
            let expected = if n % 2 == 0 { 1 } else { -1 };
            let eps = Q5::new(l0.clone(), -&f0, BigInt::one() << 200usize);
            let y = [kappa.add(&eps), Q5::zero(), Q5::zero(), Q5::zero()];
            assert_eq!(Evaluator::new(&y).sign_row(1, &unit_row), expected, "near-zero Lucas-Fib n={n}");
            assert_eq!(sign5(&l0, &-&f0), old_sign5(&l0, &-&f0), "sign5 n={n}");
        }
        let nl = &l0 + &l1;
        l0 = l1;
        l1 = nl;
        let nf = &f0 + &f1;
        f0 = f1;
        f1 = nf;
    }

    // 1b. Recorded fixture states (wj-I_a, wj-I_b, wj-S4): compare classify, straddlers, digest, record,
    // refusals, and witnesses against the old-way oracle.
    for (name, menu, records) in [
        ("wj-I_a", &s.menu_ia, &s.records_ia),
        ("wj-I_b", &s.menu_ib, &s.records_ib),
        ("wj-S4", &s.menu_s4, &s.records_s4),
    ] {
        let mut st = apply_records(&s.ctx, menu, records, 12);
        assert_eq!(st.digest(&s.ctx), old_digest(&s.ctx, &st), "{name}: digest");
        let rec_before = st.record(&s.ctx).canonical();
        let mut checked_open = 0usize;
        let mut checked_blocked = 0usize;
        for c in (0..POLES).step_by(17) {
            let want = old_classify(&s.ctx, &st, c, true, true, None);
            let got = st.classify(&s.ctx, c, true, true, None).expect("classify");
            assert_classification_eq(&s.ctx, &st, &format!("{name} cap {c}"), &got, &want);
            if got.status() == Status::Admissible {
                checked_open += 1;
            } else if got.status() == Status::Blocked && checked_blocked < 3 {
                let want_s = old_straddler_set(&s.ctx, &st, c, None);
                let got_s = st.straddler_set(&s.ctx, c, None).expect("straddler_set");
                assert_straddlers_eq(&format!("{name} strad {c}"), &got_s, &want_s);
                // Also test with a tight mid-budget.
                if want_s.exact_evaluations > 20 {
                    let b = want_s.exact_evaluations / 2;
                    let want_b = old_straddler_set(&s.ctx, &st, c, Some(b));
                    let got_b = st.straddler_set(&s.ctx, c, Some(b)).expect("straddler_set budget");
                    assert_straddlers_eq(&format!("{name} strad budget {c}"), &got_b, &want_b);
                }
                checked_blocked += 1;
            }
        }
        assert!(checked_open > 0 && checked_blocked > 0, "{name}: exercised both open and blocked");
        assert_eq!(st.record(&s.ctx).canonical(), rec_before, "{name}: record unchanged");
    }

    // 1c. FastEval exact-fallback cases via State::classify and State::straddler_set:
    //   (i) true zero on a boundary vertex,
    //   (ii) nonzero value strictly inside the 2^40 interval (both + and -, flipping In vs Straddle),
    //   (iii) interval == None (both y_iv == None via pole_iv and rep_iv == None via regions.rep_iv).
    let (model, kp, reg) = (&s.ctx.model, &s.ctx.kplus, &s.ctx.regions);
    let iv_straddles_zero = |g: &Mat4, e: usize, v_iv: &[(i64, i64); 4]| -> bool {
        let g_iv = mat_iv(g).expect("rotation fits iv");
        let y_iv = iv_pullback(&g_iv, &model.pole_iv[e]).expect("y_iv");
        let (mut lo, mut hi) = (-KAPPA_IV.1, -KAPPA_IV.0);
        for i in 0..4 {
            let (p_lo, p_hi) = iv_mul_shift(y_iv[i], v_iv[i]);
            lo += p_lo;
            hi += p_hi;
        }
        lo <= 0 && hi >= 0
    };
    let state_with_one_pose = |p: usize, m: Mat4| -> State {
        let mut poses = vec![Pose::K(0); NP];
        poses[p] = Pose::M(Arc::new(m));
        levels::state_of(&s.ctx, None, &poses).expect("state_of")
    };
    let eps = Q5::new(BigInt::one(), BigInt::zero(), BigInt::one() << 55usize);
    let mut found_fast_eval = None;
    'search: for &p in model.cap_members(0) {
        let sig = model.signature(p as usize);
        if sig.len() < 2 {
            continue;
        }
        let verts = reg.vertices(p as usize, kp, model);
        for &e16 in sig {
            let e = e16 as usize;
            if e == 0 {
                continue;
            }
            let on_cut: Vec<usize> =
                verts.iter().enumerate().filter(|(_, v)| dot(&model.poles[e], *v) == model.kappa).map(|(j, _)| j).collect();
            if on_cut.is_empty() {
                continue;
            }
            for other in 1..20usize {
                if other == e {
                    continue;
                }
                for axis in 0..3usize {
                    let mut omega = [Q5::zero(), Q5::zero(), Q5::zero()];
                    omega[axis] = eps.clone();
                    let gp = twist::cayley_matrix(&model.poles[other], &omega, &model.nn);
                    if kp.index_of_matrix(&gp, model).is_some() {
                        continue;
                    }
                    let gm = transpose(&gp);
                    let signs = |g: &Mat4| -> (bool, bool) {
                        let mut any_neg = false;
                        let mut any_pos = false;
                        for v in &verts {
                            let h = model.h(e, &matvec(g, v)).sign();
                            any_neg |= h < 0;
                            any_pos |= h > 0;
                        }
                        (any_neg, any_pos)
                    };
                    let (np, pp) = signs(&gp);
                    let (nm, pm) = signs(&gm);
                    if (!np && pp && nm && pm) || (np && pp && !nm && pm) {
                        let (g_in, g_out) = if !np { (gp, gm) } else { (gm, gp) };
                        let (o, k) = reg.rep_of(p as usize);
                        let r_iv = kp.int_mat_iv(k, model).expect("r_iv");
                        let rep_iv = reg.rep_iv[o].as_deref().expect("rep_iv");
                        // Confirm the deciding vertex is strictly inside the 2^40 interval for both poses.
                        let v_idx = on_cut[0];
                        let v_trans_iv = c600_jumble::eval::iv_matvec(r_iv, &rep_iv[v_idx]).expect("v_iv");
                        if iv_straddles_zero(&g_in, e, &v_trans_iv) && iv_straddles_zero(&g_out, e, &v_trans_iv) {
                            found_fast_eval = Some((p as usize, e, v_idx, g_in, g_out));
                            break 'search;
                        }
                    }
                }
            }
        }
    }
    let (p_fe, e_fe, v_fe, g_in, g_out) = found_fast_eval.expect("found FastEval near-zero witness");

    // (i) True zero through FastEval (both classify_transported on piece p_fe and classify_vform on cap e_fe).
    let g_zero = twist::cayley_matrix(&model.poles[e_fe], &[Q5::int(2), Q5::int(1), Q5::int(0)], &model.nn);
    let mut st_zero = state_with_one_pose(p_fe, g_zero.clone());
    let got_zero = st_zero.classify(&s.ctx, e_fe, true, true, None).expect("classify");
    let want_zero = old_classify(&s.ctx, &st_zero, e_fe, true, true, None);
    assert_classification_eq(&s.ctx, &st_zero, "FastEval true-zero piece", &got_zero, &want_zero);
    let mut st_cap_zero = State::new(None);
    let tw_zero = Twist::new(&s.ctx, e_fe, g_zero).expect("tw_zero");
    assert_eq!(st_cap_zero.apply(&s.ctx, &tw_zero, None, &[]).expect("apply").status, Status::Admissible);
    let got_cap_zero = st_cap_zero.classify(&s.ctx, e_fe, true, false, None).expect("classify");
    let want_cap_zero = old_classify(&s.ctx, &st_cap_zero, e_fe, true, false, None);
    assert_classification_eq(&s.ctx, &st_cap_zero, "FastEval true-zero cap", &got_cap_zero, &want_cap_zero);

    // (ii) Strictly nonzero values inside the 2^40 interval through FastEval: +tiny -> In, -tiny -> Straddle.
    let verts_fe = reg.vertices(p_fe, kp, model);
    assert_eq!(model.h(e_fe, &matvec(&g_in, &verts_fe[v_fe])).sign(), 1, "g_in strictly > 0");
    assert_eq!(model.h(e_fe, &matvec(&g_out, &verts_fe[v_fe])).sign(), -1, "g_out strictly < 0");
    let mut st_in = state_with_one_pose(p_fe, g_in);
    let mut st_out = state_with_one_pose(p_fe, g_out);
    let cl_in = st_in.classify(&s.ctx, e_fe, true, true, None).expect("classify in");
    let cl_out = st_out.classify(&s.ctx, e_fe, true, true, None).expect("classify out");
    assert_eq!(cl_in.status(), Status::Admissible, "FastEval +tiny inside interval -> Admissible");
    assert_eq!(cl_out.status(), Status::Blocked, "FastEval -tiny inside interval -> Blocked");
    assert_classification_eq(&s.ctx, &st_in, "FastEval +tiny", &cl_in, &old_classify(&s.ctx, &st_in, e_fe, true, true, None));
    assert_classification_eq(&s.ctx, &st_out, "FastEval -tiny", &cl_out, &old_classify(&s.ctx, &st_out, e_fe, true, true, None));
    assert_straddlers_eq(
        "FastEval -tiny straddlers",
        &st_out.straddler_set(&s.ctx, e_fe, None).expect("strad"),
        &old_straddler_set(&s.ctx, &st_out, e_fe, None),
    );

    // (iii) Interval == None through FastEval: both y_iv == None (pole_iv) and rep_iv == None (regions.rep_iv).
    let mut ctx_none = Context::load(&repository().join("assets")).expect("local ctx");
    let saved_pole_iv = ctx_none.model.pole_iv[e_fe];
    ctx_none.model.pole_iv[e_fe] = [(i64::MIN, i64::MAX); 4];
    let mut st_in_n = st_in.clone();
    let mut st_out_n = st_out.clone();
    let got_in_n = st_in_n.classify(&ctx_none, e_fe, true, true, None).expect("classify");
    let want_in_n = old_classify(&ctx_none, &st_in_n, e_fe, true, true, None);
    assert_classification_eq(&ctx_none, &st_in_n, "FastEval y_iv=None in", &got_in_n, &want_in_n);
    let got_out_n = st_out_n.classify(&ctx_none, e_fe, true, true, None).expect("classify");
    let want_out_n = old_classify(&ctx_none, &st_out_n, e_fe, true, true, None);
    assert_classification_eq(&ctx_none, &st_out_n, "FastEval y_iv=None out", &got_out_n, &want_out_n);
    assert_straddlers_eq(
        "FastEval y_iv=None straddlers",
        &st_out_n.straddler_set(&ctx_none, e_fe, None).expect("strad"),
        &old_straddler_set(&ctx_none, &st_out_n, e_fe, None),
    );
    ctx_none.model.pole_iv[e_fe] = saved_pole_iv;
    let (orb_fe, _) = ctx_none.regions.rep_of(p_fe);
    ctx_none.regions.rep_iv[orb_fe] = None;
    let mut st_in_r = st_in.clone();
    let mut st_out_r = st_out.clone();
    let got_in_r = st_in_r.classify(&ctx_none, e_fe, true, true, None).expect("classify");
    let want_in_r = old_classify(&ctx_none, &st_in_r, e_fe, true, true, None);
    assert_classification_eq(&ctx_none, &st_in_r, "FastEval rep_iv=None in", &got_in_r, &want_in_r);
    let got_out_r = st_out_r.classify(&ctx_none, e_fe, true, true, None).expect("classify");
    let want_out_r = old_classify(&ctx_none, &st_out_r, e_fe, true, true, None);
    assert_classification_eq(&ctx_none, &st_out_r, "FastEval rep_iv=None out", &got_out_r, &want_out_r);
    assert_straddlers_eq(
        "FastEval rep_iv=None straddlers",
        &st_out_r.straddler_set(&ctx_none, e_fe, None).expect("strad"),
        &old_straddler_set(&ctx_none, &st_out_r, e_fe, None),
    );
}

/// Rule 2: No float type token anywhere in rust/c600-jumble or rust/c600-kernel, tests and examples included
/// (CT-KN2-05, matching FLOAT_TYPE in tests/test_jumbling_rust_candidate.py).
#[test]
fn rule2_no_floats_anywhere_in_jumble_or_kernel() {
    let tok32 = format!("{}{}", 'f', 32);
    let tok64 = format!("{}{}", 'f', 64);
    let has_float_token = |line: &str| -> bool {
        let bytes = line.as_bytes();
        for tok in [tok32.as_str(), tok64.as_str()] {
            let tb = tok.as_bytes();
            let mut pos = 0usize;
            while let Some(rel) = line[pos..].find(tok) {
                let start = pos + rel;
                let end = start + tb.len();
                let prev_bad = start > 0 && matches!(bytes[start - 1], b'A'..=b'Z' | b'a'..=b'z' | b'_' | b'.');
                let next_bad =
                    end < bytes.len() && matches!(bytes[end], b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'_');
                if !prev_bad && !next_bad {
                    return true;
                }
                pos = start + 1;
            }
        }
        false
    };

    // Self-check that the scanner catches planted lines and ignores file suffixes / identifiers.
    assert!(has_float_token(&format!("let x: {tok64} = 1.0;")));
    assert!(has_float_token(&format!("let y = 2{tok32};")));
    assert!(has_float_token(&format!("fn h(v: Vec<{tok64}>)")));
    assert!(!has_float_token(&format!("assets/cell_normals.{tok32}")));
    assert!(!has_float_token("let buf64 = 0u64;"));

    fn collect_rs(dir: &Path, out: &mut Vec<PathBuf>) {
        for entry in std::fs::read_dir(dir).expect("read_dir") {
            let p = entry.expect("entry").path();
            if p.is_dir() {
                collect_rs(&p, out);
            } else if p.extension().and_then(|e| e.to_str()) == Some("rs") {
                out.push(p);
            }
        }
    }

    let mut files = Vec::new();
    for crate_name in ["c600-jumble", "c600-kernel"] {
        collect_rs(&repository().join("rust").join(crate_name), &mut files);
    }
    assert!(!files.is_empty());
    let mut hits = Vec::new();
    for file in files {
        let text = std::fs::read_to_string(&file).expect("utf-8 rust source");
        for (idx, line) in text.lines().enumerate() {
            if has_float_token(line) {
                hits.push(format!("{}:{}", file.display(), idx + 1));
            }
        }
    }
    assert!(hits.is_empty(), "forbidden float tokens found: {hits:?}");
}

/// Rule 3: No silent integer overflow in release or debug — fixed-width paths handle boundary values
/// and huge BigInt inputs by checking and falling back to wide arithmetic.
#[test]
fn rule3_no_silent_integer_overflow_in_release() {
    // Boundary tests on sign5_small just below SMALL_LIMIT = 2^126.
    let near_lim = (SMALL_LIMIT - 1) as i128;
    for (x, y) in [
        (near_lim, -(near_lim / 3)),
        (near_lim, -(near_lim / 2)),
        (-near_lim, near_lim / 3),
        (-near_lim, near_lim / 2),
        (near_lim, near_lim),
        (-near_lim, -near_lim),
    ] {
        assert_eq!(sign5_small(x, y), old_sign5(&BigInt::from(x), &BigInt::from(y)), "small limit {x} {y}");
    }

    // Extreme Evaluator inputs that WOULD overflow unchecked i64/i128 arithmetic:
    // huge y numerators (> 2^100, > 2^500), huge denominators, and i64::MAX / i64::MIN vertex rows.
    let huge_a: BigInt = (BigInt::one() << 140usize) + BigInt::from(7);
    let huge_d: BigInt = (BigInt::one() << 138usize) + BigInt::from(3);
    let y_huge = [
        Q5::new(huge_a.clone(), BigInt::from(-3), huge_d.clone()),
        Q5::new(BigInt::one() << 512usize, -(BigInt::one() << 510usize), BigInt::one() << 510usize),
        Q5::new(-(BigInt::one() << 200usize), BigInt::one() << 198usize, BigInt::one() << 199usize),
        Q5::of(1, -1, 1),
    ];
    let ev = Evaluator::new(&y_huge);
    let form = int_form(&y_huge);
    let k3 = BigInt::from(KAPPA_FORM.2);
    let old_a: [BigInt; 4] = std::array::from_fn(|i| &form.a[i] * &k3);
    let old_b: [BigInt; 4] = std::array::from_fn(|i| &form.b[i] * &k3);
    let old_ev = OldEvaluator { a: old_a, b: old_b, dy: form.d };

    let extreme_rows: &[(i64, [i64; 8])] = &[
        (1, [i64::MAX, 0, 0, 0, 0, 0, 0, 0]),
        (1, [i64::MIN, 0, 0, 0, 0, 0, 0, 0]),
        (i64::MAX, [i64::MAX, i64::MIN, i64::MAX, i64::MIN, i64::MAX, i64::MIN, i64::MAX, i64::MIN]),
        (1, [1 << 60, -(1 << 60), 1 << 59, -(1 << 59), -(1 << 58), 1 << 58, -(1 << 57), 1 << 57]),
    ];
    for &(e, row) in extreme_rows {
        assert_eq!(ev.sign_row(e, &row), old_ev.sign_row(e, &row), "extreme overflow row e={e}");
    }

    // Small y (fitting in SMALL_INPUT = 2^62) whose product 5*b*z reaches 1250 * 2^117 in (2^127, 2^128),
    // guaranteed to wrap negative in unchecked i128 arithmetic while the exact value is positive (q == 0).
    let y_wrap = [Q5::of(0, 1 << 55, 1), Q5::of(0, 1 << 55, 1), Q5::zero(), Q5::zero()];
    let ev_s = Evaluator::new(&y_wrap);
    let form_s = int_form(&y_wrap);
    let old_s = OldEvaluator {
        a: std::array::from_fn(|i| &form_s.a[i] * &k3),
        b: std::array::from_fn(|i| &form_s.b[i] * &k3),
        dy: form_s.d,
    };
    let wrap_row = [0, 0, 0, 0, 1 << 62, 1 << 62, 0, 0];
    assert_eq!(ev_s.sign_row(1, &wrap_row), old_s.sign_row(1, &wrap_row), "i128 wraparound row");
    for &(e, row) in extreme_rows {
        assert_eq!(ev_s.sign_row(e, &row), old_s.sign_row(e, &row), "small-y extreme row e={e}");
    }

    // ---- Limits of SmallMat::from_mat4 (SMALL_MAT_LIMIT = 2^45) from both sides ----
    const SM_LIM: i64 = 1i64 << 45;
    let mut mat_d_ok = identity4();
    mat_d_ok[0][0] = Q5::of(1, 0, SM_LIM - 1);
    let sm_d_ok = SmallMat::from_mat4(&mat_d_ok).expect("d = 2^45 - 1 fits SmallMat");
    assert_eq!(sm_d_ok.d, SM_LIM - 1);
    let mut mat_d_over = identity4();
    mat_d_over[0][0] = Q5::of(1, 0, SM_LIM);
    assert!(SmallMat::from_mat4(&mat_d_over).is_none(), "d = 2^45 exceeds SmallMat");

    for (tag, a, b, d, want) in [
        ("a = +lim-1", SM_LIM - 1, 0, 1, true),
        ("a = +lim", SM_LIM, 0, 1, false),
        ("a = -lim+1", -(SM_LIM - 1), 0, 1, true),
        ("a = -lim", -SM_LIM, 0, 1, false),
        ("b = +lim-1", 0, SM_LIM - 1, 1, true),
        ("b = +lim", 0, SM_LIM, 1, false),
        ("b = -lim+1", 0, -(SM_LIM - 1), 1, true),
        ("b = -lim", 0, -SM_LIM, 1, false),
    ] {
        let mut m = identity4();
        m[0][1] = Q5::of(a, b, d);
        assert_eq!(SmallMat::from_mat4(&m).is_some(), want, "SmallMat {tag}");
    }
    // LCM scaling across two entries pushing scaled numerator to 2^45 - 1 (Some) vs 2^45 (None).
    let mut m_lcm_ok = identity4();
    m_lcm_ok[0][0] = Q5::of(1, 0, 1i64 << 22);
    m_lcm_ok[0][1] = Q5::of((1i64 << 23) - 1, 0, 1);
    assert!(SmallMat::from_mat4(&m_lcm_ok).is_some(), "LCM-scaled a < 2^45");
    let mut m_lcm_over = m_lcm_ok.clone();
    m_lcm_over[0][1] = Q5::of(1i64 << 23, 0, 1);
    assert!(SmallMat::from_mat4(&m_lcm_over).is_none(), "LCM-scaled a == 2^45");

    // ---- Limits of int_q5_iv and q5_iv from both sides (d <= 0, +/-IV_BOUND, i64 extreme, fast/slow) ----
    let assert_encloses = |tag: &str, a: i64, b: i64, d: i64, iv: (i64, i64)| {
        assert!(iv.0 >= -IV_BOUND && iv.1 <= IV_BOUND && iv.0 <= iv.1, "{tag}: bounds");
        let a_sh = BigInt::from(a) << (IV_SHIFT as usize);
        let b_sh = BigInt::from(b) << (IV_SHIFT as usize);
        let lo_d = BigInt::from(iv.0) * BigInt::from(d);
        let hi_d = BigInt::from(iv.1) * BigInt::from(d);
        assert!(old_sign5(&(&a_sh - &lo_d), &b_sh) >= 0, "{tag}: lo <= exact");
        assert!(old_sign5(&(&hi_d - &a_sh), &-&b_sh) >= 0, "{tag}: exact <= hi");
    };
    assert!(int_q5_iv(0, 0, 0).is_none(), "d == 0");
    assert!(int_q5_iv(0, 0, -1).is_none(), "d == -1");
    assert!(int_q5_iv(0, 0, i64::MIN).is_none(), "d == i64::MIN");
    let iv_pos = int_q5_iv(16, 0, 1).expect("+IV_BOUND exact");
    assert_eq!(iv_pos, (IV_BOUND, IV_BOUND));
    assert!(int_q5_iv(16_001, 0, 1_000).is_none(), "just above +IV_BOUND");
    let iv_neg = int_q5_iv(-16, 0, 1).expect("-IV_BOUND exact");
    assert_eq!(iv_neg, (-IV_BOUND, -IV_BOUND));
    assert!(int_q5_iv(-16_001, 0, 1_000).is_none(), "just below -IV_BOUND");
    for (tag, a, b, d, want) in [
        ("+7*sqrt5 inside", 0, 7, 1, true),
        ("+8*sqrt5 outside", 0, 8, 1, false),
        ("-7*sqrt5 inside", 0, -7, 1, true),
        ("-8*sqrt5 outside", 0, -8, 1, false),
        ("i64::MAX ratio inside", i64::MAX, i64::MAX, i64::MAX, true),
        ("i64::MIN ratio inside", i64::MIN, i64::MIN, i64::MAX, true),
        ("i64::MAX d=1 outside", i64::MAX, 0, 1, false),
        ("i64::MIN d=1 outside", i64::MIN, 0, 1, false),
        ("q5_iv fast |a|=2^48-1", (1i64 << 48) - 1, 1i64 << 45, 1i64 << 45, true),
        ("q5_iv slow |a|=2^48", 1i64 << 48, 1i64 << 45, 1i64 << 45, true),
        ("q5_iv |b|=d+1 slow", 0, (1i64 << 44) + 1, 1i64 << 44, true),
    ] {
        let r_int = int_q5_iv(a, b, d);
        let r_q5 = q5_iv(&Q5::of(a, b, d));
        assert_eq!(r_int.is_some(), want, "int_q5_iv {tag}");
        assert_eq!(r_q5.is_some(), want, "q5_iv {tag}");
        if let Some(iv) = r_int {
            assert_encloses(tag, a, b, d, iv);
        }
        if let Some(iv) = r_q5 {
            assert_encloses(tag, a, b, d, iv);
        }
    }

    // ---- Limits of small_mv_pole_i128, small_pullback (2^62), and Q5::of_i128_fast from both sides ----
    let s = setup();
    let g_in = twist::cayley_matrix(&s.ctx.model.poles[0], &[Q5::int((1 << 20) + 3), Q5::int(1), Q5::int(0)], &s.ctx.model.nn);
    let g_over = twist::cayley_matrix(&s.ctx.model.poles[0], &[Q5::int(1 << 23), Q5::int(1), Q5::int(0)], &s.ctx.model.nn);
    let sm_in = SmallMat::from_mat4(&g_in).expect("g_in fits SmallMat");
    assert!(sm_in.d > (1i64 << 40), "g_in sits near SmallMat limit: d={}", sm_in.d);
    assert!(SmallMat::from_mat4(&g_over).is_none(), "g_over exceeds SmallMat limit");

    // Apply g_in (exercises small_mv_pole_i128 + Q5::of_i128_fast via repair_list/cap_cells_direct_until and
    // small_pullback via classify) and g_over (exercises the BigInt/matvec fallback beyond SmallMat).
    for (tag, g) in [("near_small_mat_in", &g_in), ("over_small_mat_fallback", &g_over)] {
        let mut st = State::new(Some(s.menu_ia.clone()));
        let tw = Twist::new(&s.ctx, 0, g.clone()).expect("cayley twist");
        let inside0 = old_classify(&s.ctx, &st, 0, true, true, None).inside.unwrap();
        let mut st_applied = old_apply_with_inside(&s.ctx, &st, &tw, &inside0);
        // Check classify against old_classify on cap 0 (open) and a meeting cap (blocked).
        for cap in [0usize, 1, 7] {
            let got = st_applied.classify(&s.ctx, cap, true, true, None).expect("classify");
            let want = old_classify(&s.ctx, &st_applied, cap, true, true, None);
            assert_classification_eq(&s.ctx, &st_applied, &format!("{tag} cap {cap}"), &got, &want);
        }
        // Check repair_list (max_pairs = 2) on cap 0: reaches cap_cells_direct_until -> small_matvec_pole ->
        // small_mv_pole_i128 -> Q5::of_i128_fast for g_in, and matvec fallback for g_over.
        let rep = cuts::repair_list(&s.ctx, &st_applied, 0, Some(2), None, None).expect("repair_list");
        assert!(
            matches!(rep.get("status").and_then(Value::as_str), Some("completed" | "cut_off")),
            "{tag}: repair status {:?}",
            rep.get("status")
        );
        let _ = &mut st;
    }

    // Scale pole n1/n2/poles consistently in a local Context to cross small_pullback's SMALL_INPUT (2^62)
    // and push small_mv_pole_i128 past 64-bit i64 products (into >2^95 i128 intermediates) from both sides.
    let mut ctx_lim = Context::load(&repository().join("assets")).expect("local ctx");
    let test_cap = 1usize;
    let base_n1 = ctx_lim.model.n1[test_cap];
    let base_n2 = ctx_lim.model.n2[test_cap];
    let base_pole = ctx_lim.model.poles[test_cap].clone();
    let mut poses = vec![Pose::K(0); NP];
    poses[0] = Pose::M(Arc::new(g_in.clone()));
    let base_st = levels::state_of(&s.ctx, None, &poses).expect("state_of");
    // Scale = 1: |y1 * 125| ~ 2^52 < 2^62 (inside small_pullback);
    // Scale = 1 << 14: |y1 * 125| ~ 2^66 >= 2^62 (above SMALL_INPUT, falls back to Evaluator);
    // Scale = 1 << 54: |g1 * n1| ~ 2^100 > 2^63 (high i128 intermediate in small_mv_pole_i128, falls back).
    for (tag, scale) in [("small_pullback_below_2_62", 1i64), ("small_pullback_above_2_62", 1i64 << 14), ("small_mv_i128_wide", 1i64 << 54)] {
        ctx_lim.model.n1[test_cap] = base_n1.map(|v| v * scale);
        ctx_lim.model.n2[test_cap] = base_n2.map(|v| v * scale);
        ctx_lim.model.poles[test_cap] =
            std::array::from_fn(|j| base_pole[j].mul(&Q5::int(scale)));
        // Force FastEval's exact path (bypassing interval) so small_pullback / small_mv_pole_i128 always runs.
        ctx_lim.model.pole_iv[test_cap] = [(i64::MIN, i64::MAX); 4];
        let mut st_c = base_st.clone();
        let got = st_c.classify(&ctx_lim, test_cap, true, true, None).expect("classify");
        let want = old_classify(&ctx_lim, &st_c, test_cap, true, true, None);
        assert_classification_eq(&ctx_lim, &st_c, tag, &got, &want);
    }
}

/// Rule 4: Caches never belong to another state, cap, or model, and remain bounded.
#[test]
fn rule4_caches_scoped_and_bounded() {
    let s = setup();
    let mut s1 = apply_records(&s.ctx, &s.menu_ia, &s.records_ia, 3);
    let mut s2 = apply_records(&s.ctx, &s.menu_ia, &s.records_ia, 5);

    // Warm caches on s1 and verify s1 vs s2 and cap A vs cap B never cross-contaminate.
    let c1_0 = s1.classify(&s.ctx, 0, true, true, None).expect("s1 cap 0");
    let c1_1 = s1.classify(&s.ctx, 1, true, true, None).expect("s1 cap 1");
    let c2_0 = s2.classify(&s.ctx, 0, true, true, None).expect("s2 cap 0");
    assert_classification_eq(&s.ctx, &s1, "s1 cap 0", &c1_0, &old_classify(&s.ctx, &s1, 0, true, true, None));
    assert_classification_eq(&s.ctx, &s1, "s1 cap 1", &c1_1, &old_classify(&s.ctx, &s1, 1, true, true, None));
    assert_classification_eq(&s.ctx, &s2, "s2 cap 0", &c2_0, &old_classify(&s.ctx, &s2, 0, true, true, None));
    assert_ne!(s1.digest(&s.ctx), s2.digest(&s.ctx));

    // Mutation on s1 MUST invalidate caches so subsequent reads reflect the new state, not the old one.
    assert!(s1.cache_state().0, "groups cache warmed");
    let tw = Twist::from_record(&s.ctx, &s.records_ia[3]).expect("rec 3");
    let out = s1.apply(&s.ctx, &tw, None, &[]).expect("apply");
    assert_eq!(out.status, Status::Admissible);
    assert_eq!(s1.cache_state(), (false, 0), "apply invalidated state caches");
    let c1_after = s1.classify(&s.ctx, 0, true, true, None).expect("s1 after");
    assert_classification_eq(&s.ctx, &s1, "s1 after apply", &c1_after, &old_classify(&s.ctx, &s1, 0, true, true, None));

    // Menu caches across caps (> KEPT_CAPS = 32 and > KEPT_ITEMS = 256) and across distinct menus (I_a vs I_b).
    for cap in 0..40 {
        let a = s.menu_ia.for_cap(&s.ctx, cap).expect("ia for_cap");
        let b = s.menu_ib.for_cap(&s.ctx, cap).expect("ib for_cap");
        assert_eq!(a[0].grip, cap);
        assert_eq!(b[0].grip, cap);
        assert_ne!(s.menu_ia.identity, s.menu_ib.identity);
        // Verify item_at agrees with for_cap for sampled items beyond KEPT_ITEMS.
        for idx in (0..a.len()).step_by(7) {
            let it = s.menu_ia.item_at(&s.ctx, cap, idx).expect("item_at");
            assert_eq!((it.grip, it.kidx, &it.matrix), (a[idx].grip, a[idx].kidx, &a[idx].matrix));
        }
    }

    // Cancelled read leaves state caches untouched.
    let fresh = State::from_record(&s.ctx, Some(s.menu_ia.clone()), &s2.record(&s.ctx)).expect("from_record");
    assert_eq!(fresh.cache_state(), (false, 0));
    let mut probe = fresh.clone();
    let stop = || true;
    assert_eq!(probe.classify_until(&s.ctx, 0, false, true, None, Cancel(Some(&stop))).err(), Some(Halt::Cancelled));
    assert_eq!(probe.cache_state(), (false, 0));
}

/// Rule 5: Repair search ranks, chooses, and answers in the exact same order as the brute-force oracle,
/// and stops no later than today when told to stop (via Cancel, cancel_after, or max_pairs).
/// Compares the WHOLE repair list and straddler sets against the old BigInt path (with `old_apply`
/// independent of `FastEval`) on states with many domains (>= 200 letters, two menus: I_a and I_b).
#[test]
fn rule5_repair_search_order_and_stop_timing() {
    let s = setup();

    // Compare the WHOLE repair list (all non-identity items x all meeting caps) and blocked-cap straddler
    // sets against the old-way oracle on >= 200-letter states from two distinct menus (I_a and I_b).
    for (name, menu, records, n_letters) in [
        ("wj-I_a[200]", &s.menu_ia, &s.records_ia, 200usize),
        ("wj-I_b[200]", &s.menu_ib, &s.records_ib, 200usize),
    ] {
        assert!(records.len() >= n_letters && n_letters >= 200, "{name}: fixture has >= 200 records");
        let state = apply_records(&s.ctx, menu, records, n_letters);
        let domains = observe::seam_cells(&s.ctx, &state).expect("seam_cells").keys.len();
        assert!(domains >= 15, "{name}: expected many domains, got {domains}");

        let cap = find_misaligned_with_meeting(&s.ctx, &state);
        let (want_meeting, want_rows, want_outcomes) = old_repair_oracle(&s.ctx, &s.cuts, &state, cap, usize::MAX);
        assert!(!want_meeting.is_empty(), "{name}: cap {cap} has meeting caps");
        let got = cuts::repair_list(&s.ctx, &state, cap as i64, None, None, None).expect("repair_list");
        assert_eq!(got.get("status").and_then(Value::as_str), Some("completed"), "{name}");
        let got_meeting: Vec<usize> = got
            .get("coverage")
            .and_then(|c| c.get("meeting_caps"))
            .and_then(Value::as_array)
            .expect("meeting_caps")
            .iter()
            .map(|v| v.as_i64().unwrap() as usize)
            .collect();
        assert_eq!(got_meeting, want_meeting, "{name}: meeting_caps order");
        let got_outcomes = got.get("outcomes").and_then(Value::as_array).expect("outcomes");
        let got_rows = got.get("rows").and_then(Value::as_array).expect("rows");
        assert_eq!(got_outcomes, &want_outcomes, "{name}: full outcomes order and values");
        assert_eq!(got_rows, &want_rows, "{name}: full repair rows order and values");
        assert_eq!(got_outcomes.len(), (menu.items.len() - 1) * want_meeting.len(), "{name}: full outcome count");

        // Compare full and budgeted straddler sets against old_straddler_set on blocked caps of this deep state.
        let mut probe = state.clone();
        let mut checked_strad = 0usize;
        for c in (0..POLES).step_by(37) {
            if checked_strad >= 3 {
                break;
            }
            let cl = probe.classify(&s.ctx, c, false, true, None).expect("classify");
            if cl.status() == Status::Blocked {
                let want_s = old_straddler_set(&s.ctx, &probe, c, None);
                let got_s = probe.straddler_set(&s.ctx, c, None).expect("straddler_set");
                assert_straddlers_eq(&format!("{name} strad cap {c}"), &got_s, &want_s);
                if want_s.exact_evaluations > 20 {
                    let b = want_s.exact_evaluations / 2;
                    let got_b = probe.straddler_set(&s.ctx, c, Some(b)).expect("straddler_set budget");
                    assert!(got_b.uncertain > 0, "{name} strad budget cap {c}: truncated by budget");
                    assert_eq!(got_b.counts.signature, want_s.counts.signature);
                    for cert in &got_b.certificates {
                        assert!(want_s.certificates.contains(cert), "{name} strad budget cap {c}: valid cert");
                    }
                }
                checked_strad += 1;
            }
        }
        assert!(checked_strad >= 2, "{name}: verified multiple blocked-cap straddler sets");
    }

    // Stop timing on a small state: cancel_after, max_pairs, and live Cancel.
    let state = apply_records(&s.ctx, &s.menu_ia, &s.records_ia, 3);
    let cap = find_misaligned_with_meeting(&s.ctx, &state);
    for n in [0u64, 1, 2, 5] {
        let cut = cuts::repair_list(&s.ctx, &state, cap as i64, Some(n), None, None).expect("max_pairs");
        assert_eq!(cut.get("status").and_then(Value::as_str), Some("cut_off"));
        assert_eq!(cut.get("rows"), Some(&Value::Null));
        assert_eq!(cut.get("outcomes").and_then(Value::as_array).expect("outcomes").len(), n as usize);

        let can = cuts::repair_list(&s.ctx, &state, cap as i64, None, Some(n), None).expect("cancel_after");
        assert_eq!(can.get("status").and_then(Value::as_str), Some("cancelled"));
        assert_eq!(can.get("rows"), Some(&Value::Null));
        assert_eq!(can.get("outcomes").and_then(Value::as_array).expect("outcomes").len(), n as usize);
    }

    // Live Cancel stops on the very question it returns true — never asks a single question after.
    for trigger in [1u64, 2, 5, 20] {
        let asked = Cell::new(0u64);
        let stop = || {
            let n = asked.get() + 1;
            asked.set(n);
            n >= trigger
        };
        let ans = cuts::repair_list_until(&s.ctx, &state, cap as i64, None, None, Cancel(Some(&stop)), &mut |_, _| {})
            .expect("cancelled");
        assert_eq!(asked.get(), trigger, "stopped immediately at question {trigger}");
        assert_eq!(ans.get("status").and_then(Value::as_str), Some("cancelled"));
        assert_eq!(ans.get("rows"), Some(&Value::Null));
    }
}

/// Rule 6: The live search (`repair_list_until` and chunked `RepairSearch`) and the direct search
/// (`repair_list`) produce identical canonical JSON bytes on complete runs, cutoffs, and error cases.
#[test]
fn rule6_live_and_direct_repair_search_agree() {
    let s = setup();
    let cases = [
        ("wj-I_a[3]", apply_records(&s.ctx, &s.menu_ia, &s.records_ia, 3)),
        ("wj-I_b[10]", apply_records(&s.ctx, &s.menu_ib, &s.records_ib, 10)),
        ("wj-S4[10]", apply_records(&s.ctx, &s.menu_s4, &s.records_s4, 10)),
    ];
    for (tag, st) in &cases {
        let cap = find_misaligned_with_meeting(&s.ctx, st) as i64;
        for max_pairs in [None, Some(0), Some(1), Some(5)] {
            let direct = cuts::repair_list(&s.ctx, st, cap, max_pairs, None, None).expect("direct");
            let live =
                cuts::repair_list_until(&s.ctx, st, cap, max_pairs, None, Cancel::NEVER, &mut |_, _| {}).expect("live");
            assert_eq!(live.canonical(), direct.canonical(), "{tag} max_pairs={max_pairs:?}: live vs direct");

            for chunk_size in [1usize, 4, usize::MAX] {
                let mut search = RepairSearch::new(&s.ctx, st, cap, max_pairs, None, Cancel::NEVER).expect("new");
                while search.status() == RepairStatus::Running {
                    search.next_chunk(&s.ctx, chunk_size, Cancel::NEVER, &mut |_, _| {}).expect("chunk");
                }
                assert_eq!(
                    search.finish().canonical(),
                    direct.canonical(),
                    "{tag} max_pairs={max_pairs:?} chunk={chunk_size}"
                );
            }
        }
    }

    // Error / refusal agreement: out-of-range cap, closed cap, free mode.
    let solved = State::new(Some(s.menu_ia.clone()));
    let free = State::new(None);
    for (tag, st, cap) in [("oob", &solved, 600), ("closed", &solved, 0), ("free", &free, 0)] {
        let direct = cuts::repair_list(&s.ctx, st, cap, None, None, None).expect("direct");
        let live = cuts::repair_list_until(&s.ctx, st, cap, None, None, Cancel::NEVER, &mut |_, _| {}).expect("live");
        assert_eq!(live.canonical(), direct.canonical(), "{tag}: live vs direct");
    }
}

// ================================================================================================
// Proof suite: >= 2,000 random legal turns with crossings to and from the lattice + fixtures
// ================================================================================================

/// Step 4 proof: compares the engine against the test-only old-way oracle across 2,200 random legal
/// turns with explicit crossings off and back onto the lattice, plus deeper jumbled states.
#[test]
fn proof_two_thousand_random_turns_with_lattice_crossings() {
    let s = setup();
    let id4 = identity4();
    let non_id: Vec<usize> = (0..s.menu_ia.items.len()).filter(|&i| s.menu_ia.items[i].1 != id4).collect();
    let mut inv_item = vec![0usize; s.menu_ia.items.len()];
    for i in 0..s.menu_ia.items.len() {
        let t = transpose(&s.menu_ia.items[i].1);
        inv_item[i] = (0..s.menu_ia.items.len()).find(|&j| s.menu_ia.items[j].1 == t).expect("menu inverse-closed");
    }

    let mut rng = Rng(0x2026_1225_0000_2000);
    let mut total_turns = 0usize;
    let mut crossings_off = 0usize;
    let mut crossings_on = 0usize;

    // Part A: 100 episodes x (10 random legal turns + 10 exact inverses back to the lattice) = 2,000 turns.
    let mut state = State::new(Some(s.menu_ia.clone()));
    for ep in 0..100usize {
        assert_eq!(state.off_lattice_count(), 0, "episode {ep} starts on lattice");
        let mut history: Vec<(usize, usize)> = Vec::with_capacity(10);
        while history.len() < 10 {
            let c = rng.below(POLES);
            let item = non_id[rng.below(non_id.len())];
            let tw = s.menu_ia.item_at(&s.ctx, c, item).expect("item_at");
            let was_on = state.off_lattice_count() == 0;
            // Verify classification against old_classify every 5th turn (and on every first blocked hit).
            let check_cl = (total_turns % 5 == 0) || history.len() == 9;
            let want_cl = check_cl.then(|| old_classify(&s.ctx, &state, c, true, true, None));
            let out = state.apply(&s.ctx, &tw, None, &[]).expect("apply");
            if let Some(want) = want_cl {
                assert_eq!(out.status, want.status(), "ep {ep} step {}", history.len());
                assert_eq!(out.counts.signature, want.counts.signature, "ep {ep} signature count");
                if out.status == Status::Admissible {
                    assert_eq!(
                        out.counts.group_superset + out.counts.piece_vertices,
                        want.counts.group_superset + want.counts.piece_vertices,
                        "ep {ep} certified count"
                    );
                    assert_eq!(out.inside, want.inside.unwrap(), "ep {ep} inside");
                } else {
                    let cert = out.straddle.as_ref().expect("blocked straddle witness");
                    assert!(state.check_certificate(&s.ctx, c, cert.piece as usize, &cert.point_below, &cert.point_above));
                }
            }
            if out.status != Status::Admissible {
                continue;
            }
            if was_on && state.off_lattice_count() > 0 {
                crossings_off += 1;
            }
            history.push((c, item));
            total_turns += 1;
        }
        // Unwind in reverse order to cross back onto the lattice.
        while let Some((c, item)) = history.pop() {
            let was_off = state.off_lattice_count() > 0;
            let tw = s.menu_ia.item_at(&s.ctx, c, inv_item[item]).expect("inv item_at");
            let check_cl = history.is_empty();
            let want_cl = check_cl.then(|| old_classify(&s.ctx, &state, c, true, true, None));
            let out = state.apply(&s.ctx, &tw, None, &[]).expect("unwind apply");
            assert_eq!(out.status, Status::Admissible);
            if let Some(want) = want_cl {
                assert_eq!(out.inside, want.inside.unwrap(), "ep {ep} unwind inside");
            }
            if was_off && state.off_lattice_count() == 0 {
                crossings_on += 1;
            }
            total_turns += 1;
        }
        assert_eq!(state.off_lattice_count(), 0, "episode {ep} returned to lattice");
        assert_eq!(state.digest(&s.ctx), old_digest(&s.ctx, &state), "ep {ep} digest");
    }

    // Part B: 200 sustained jumbled legal turns without unwinding, checking classify, straddlers, digest, record.
    let mut deep = State::new(Some(s.menu_ia.clone()));
    let mut deep_turns = 0usize;
    while deep_turns < 200 {
        let c = rng.below(POLES);
        let item = non_id[rng.below(non_id.len())];
        let tw = s.menu_ia.item_at(&s.ctx, c, item).expect("item_at");
        let out = deep.apply(&s.ctx, &tw, None, &[]).expect("apply");
        if out.status != Status::Admissible {
            continue;
        }
        deep_turns += 1;
        total_turns += 1;
        if deep_turns == 50 || deep_turns == 120 || deep_turns == 200 {
            assert_eq!(deep.digest(&s.ctx), old_digest(&s.ctx, &deep), "deep {deep_turns} digest");
            let mut strad_checked = 0usize;
            for cap in (0..POLES).step_by(43) {
                let want = old_classify(&s.ctx, &deep, cap, true, true, None);
                let got = deep.classify(&s.ctx, cap, true, true, None).expect("deep classify");
                assert_classification_eq(&s.ctx, &deep, &format!("deep {deep_turns} cap {cap}"), &got, &want);
                if got.status() == Status::Blocked && strad_checked < 2 {
                    let ws = old_straddler_set(&s.ctx, &deep, cap, None);
                    let gs = deep.straddler_set(&s.ctx, cap, None).expect("deep strad");
                    assert_straddlers_eq(&format!("deep {deep_turns} strad {cap}"), &gs, &ws);
                    strad_checked += 1;
                }
            }
        }
    }

    assert!(total_turns >= 2200, "ran {total_turns} legal turns");
    assert!(crossings_off >= 50 && crossings_on >= 50, "crossings off={crossings_off} on={crossings_on}");

    // Free-mode Cayley twist check (non-menu exact rotation).
    let mut free = State::new(None);
    let omega = [Q5::int(2), Q5::int(1), Q5::int(0)];
    let mat = twist::cayley_matrix(&s.ctx.model.poles[0], &omega, &s.ctx.model.nn);
    let tw = Twist::new(&s.ctx, 0, mat).expect("cayley");
    let out = free.apply(&s.ctx, &tw, None, &[]).expect("free apply");
    assert_eq!(out.status, Status::Admissible);
    assert_eq!(free.digest(&s.ctx), old_digest(&s.ctx, &free));
    let want = old_classify(&s.ctx, &free, 1, true, true, None);
    let got = free.classify(&s.ctx, 1, true, true, None).expect("free classify");
    assert_classification_eq(&s.ctx, &free, "free cayley cap 1", &got, &want);
}
