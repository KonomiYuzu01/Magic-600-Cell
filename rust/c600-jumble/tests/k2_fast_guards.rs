//! Guarding tests for the six invariants of K2 performance work plus the second-opinion proof suite.
//!
//! Written before any engine optimization so every rule has a concrete guard and a test-only copy
//! of the original exact evaluator, classifier, straddler scan and repair oracle.
//! No floating-point type appears anywhere in this file or crate (CT-KN2-05).

use std::cell::Cell;
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};

use c600_jumble::eval::{Class, Evaluator};
use c600_jumble::model::{KAPPA_FORM, POLES};
use c600_jumble::observe::cuts::{self, RepairSearch, RepairStatus};
use c600_jumble::q5::{
    dot, identity4, int_form, matrix_spaced, matvec, sign5, sign5_small, transpose, Mat4, Q5, SMALL_LIMIT,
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

struct Setup {
    ctx: Context,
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
        let (menu_ia, records_ia) = load_fixture(&ctx, "wj-I_a.json");
        let (menu_ib, records_ib) = load_fixture(&ctx, "wj-I_b.json");
        let (menu_s4, records_s4) = load_fixture(&ctx, "wj-S4.json");
        Setup { ctx, menu_ia, menu_ib, menu_s4, records_ia, records_ib, records_s4 }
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

/// Test-only copy of the original State::classify using pure BigInt evaluation and no caches.
fn old_classify(
    ctx: &Context,
    state: &State,
    e: usize,
    need_inside: bool,
    stop_at_straddle: bool,
    budget: Option<u64>,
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
    let mut groups: Vec<Vec<u32>> = vec![Vec::new(); state.poses().len()];
    for (p, &id) in state.pose_ids().iter().enumerate() {
        match state.poses()[id as usize] {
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
        let ev = OldEvaluator::new(state.pose_matrix(ctx, pid as u32), &model.poles[e]);
        for (anchor, sub) in old_anchors(ctx, &members) {
            if budget.is_some_and(|b| cl.exact_evaluations >= b) {
                cl.uncertain += sub.len() as u64;
                continue;
            }
            let left = budget.map(|b| b.saturating_sub(cl.exact_evaluations));
            let r = ev.classify(reg.cap_vform(anchor, kp, model), left);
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
                let r = ev.classify(&reg.vform(p as usize, kp, model), left);
                cl.exact_evaluations += r.evaluations();
                match r {
                    Class::Uncertain(_) => cl.uncertain += 1,
                    Class::Straddle { below, above, .. } => {
                        if cl.straddle.is_none() {
                            cl.straddle = Some(old_certificate(ctx, state, p, pid as u32, e, below, above));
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

/// Test-only brute-force exact repair-row oracle: actually applies x, then every y at d, then every z at c,
/// measuring exact N_c and N_d directly via `cuts::rim_summary` (zero shortcutting, zero repair-search internals),
/// for the first `max_items` non-identity items.
fn old_repair_oracle(
    ctx: &Context,
    state: &State,
    cap: usize,
    max_items: usize,
) -> (Vec<usize>, Vec<Value>, Vec<Value>) {
    let menu = state.menu().expect("menu");
    let twists_c = menu.for_cap(ctx, cap).expect("twists_c");
    let id4 = identity4();
    let items: Vec<usize> = (0..twists_c.len()).filter(|&x| *twists_c[x].matrix != id4).take(max_items).collect();

    let rim_n = |st: &State, c: usize| -> Option<i64> {
        let mut copy = st.clone();
        let ans = cuts::rim_summary(ctx, &mut copy, Some(&[c as i64]), None).expect("rim_summary");
        let row = &ans.get("rows").and_then(Value::as_array).expect("rows")[0];
        if row.get("status").and_then(Value::as_str) != Some("admissible") {
            return None;
        }
        row.get("N_c").and_then(Value::as_i64)
    };

    let now_c = rim_n(state, cap).expect("cap admissible");
    assert!(now_c > 0);
    let mut after_c = vec![0i64; twists_c.len()];
    for &x in &items {
        let mut sx = state.clone();
        let out = sx.apply(ctx, &twists_c[x], None, &[]).expect("apply x");
        assert_eq!(out.status, Status::Admissible);
        after_c[x] = rim_n(&sx, cap).expect("c open after x");
    }

    // Meeting caps of cap in ascending order.
    let cov = cuts::covers(ctx, &mut state.clone(), cap as i64, Some(0)).expect("covers domain");
    let domain: Vec<usize> = cov
        .get("domain")
        .and_then(Value::as_array)
        .expect("domain")
        .iter()
        .map(|v| v.as_i64().unwrap() as usize)
        .collect();
    let mut meeting = Vec::new();
    for d in domain {
        if rim_n(state, d).is_some_and(|n| n > 0) {
            meeting.push(d);
        }
    }

    let mut outcomes = Vec::new();
    let mut rows = Vec::new();
    for &x in &items {
        let mut sx = state.clone();
        let out = sx.apply(ctx, &twists_c[x], None, &[]).expect("apply x");
        assert_eq!(out.status, Status::Admissible);
        for &d in &meeting {
            let twists_d = menu.for_cap(ctx, d).expect("twists_d");
            let Some(n_d) = rim_n(&sx, d).filter(|&n| n > 0) else {
                outcomes.push(Value::Array(vec![
                    Value::Int(x as i64),
                    Value::Int(d as i64),
                    Value::Null,
                    Value::String("d_blocked_or_closed".into()),
                ]));
                continue;
            };
            let mut best_y = (i64::MAX, usize::MAX);
            for y in 0..twists_d.len() {
                let mut sxy = sx.clone();
                let o = sxy.apply(ctx, &twists_d[y], None, &[]).expect("apply y");
                assert_eq!(o.status, Status::Admissible);
                let val = rim_n(&sxy, d).expect("d open after y");
                if (val, y) < best_y {
                    best_y = (val, y);
                }
            }
            let (after_dy, y) = best_y;
            if after_dy >= n_d {
                outcomes.push(Value::Array(vec![
                    Value::Int(x as i64),
                    Value::Int(d as i64),
                    Value::Null,
                    Value::String("d_no_drop".into()),
                ]));
                continue;
            }
            let mut sxy = sx.clone();
            let o = sxy.apply(ctx, &twists_d[y], None, &[]).expect("apply y");
            assert_eq!(o.status, Status::Admissible);
            let Some(n_c) = rim_n(&sxy, cap).filter(|&n| n > 0) else {
                outcomes.push(Value::Array(vec![
                    Value::Int(x as i64),
                    Value::Int(d as i64),
                    Value::Null,
                    Value::String("c_blocked_or_closed".into()),
                ]));
                continue;
            };
            let mut best_z = (i64::MAX, usize::MAX);
            for z in 0..twists_c.len() {
                let mut sxyz = sxy.clone();
                let o = sxyz.apply(ctx, &twists_c[z], None, &[]).expect("apply z");
                assert_eq!(o.status, Status::Admissible);
                let val = rim_n(&sxyz, cap).expect("c open after z");
                if (val, z) < best_z {
                    best_z = (val, z);
                }
            }
            let (after_cz, z) = best_z;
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

fn assert_classification_eq(tag: &str, got: &Classification, want: &Classification) {
    assert_eq!(got.grip, want.grip, "{tag}: grip");
    assert_eq!(got.status(), want.status(), "{tag}: status");
    assert_eq!(got.inside, want.inside, "{tag}: inside");
    assert_eq!(got.straddle, want.straddle, "{tag}: straddle witness");
    assert_eq!(got.uncertain, want.uncertain, "{tag}: uncertain");
    assert_eq!(got.counts, want.counts, "{tag}: counts");
    assert_eq!(got.exact_evaluations, want.exact_evaluations, "{tag}: exact_evaluations");
}

fn assert_straddlers_eq(tag: &str, got: &StraddlerSet, want: &StraddlerSet) {
    assert_eq!(got.pieces, want.pieces, "{tag}: pieces");
    assert_eq!(got.certificates, want.certificates, "{tag}: certificates");
    assert_eq!(got.uncertain, want.uncertain, "{tag}: uncertain");
    assert_eq!(got.counts, want.counts, "{tag}: counts");
    assert_eq!(got.exact_evaluations, want.exact_evaluations, "{tag}: exact_evaluations");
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
            assert_classification_eq(&format!("{name} cap {c}"), &got, &want);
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
    assert_classification_eq("s1 cap 0", &c1_0, &old_classify(&s.ctx, &s1, 0, true, true, None));
    assert_classification_eq("s1 cap 1", &c1_1, &old_classify(&s.ctx, &s1, 1, true, true, None));
    assert_classification_eq("s2 cap 0", &c2_0, &old_classify(&s.ctx, &s2, 0, true, true, None));
    assert_ne!(s1.digest(&s.ctx), s2.digest(&s.ctx));

    // Mutation on s1 MUST invalidate caches so subsequent reads reflect the new state, not the old one.
    assert!(s1.cache_state().0, "groups cache warmed");
    let tw = Twist::from_record(&s.ctx, &s.records_ia[3]).expect("rec 3");
    let out = s1.apply(&s.ctx, &tw, None, &[]).expect("apply");
    assert_eq!(out.status, Status::Admissible);
    assert_eq!(s1.cache_state(), (false, 0), "apply invalidated state caches");
    let c1_after = s1.classify(&s.ctx, 0, true, true, None).expect("s1 after");
    assert_classification_eq("s1 after apply", &c1_after, &old_classify(&s.ctx, &s1, 0, true, true, None));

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
#[test]
fn rule5_repair_search_order_and_stop_timing() {
    let s = setup();
    let state = apply_records(&s.ctx, &s.menu_ia, &s.records_ia, 3);
    let cap = find_misaligned_with_meeting(&s.ctx, &state);

    // Exact comparison of meeting_caps, rows, outcomes, and tie-breaking order against brute-force oracle
    // on the first 3 non-identity items x all meeting caps, plus full-list pinned-order verification.
    let (want_meeting, want_rows_prefix, want_outcomes_prefix) = old_repair_oracle(&s.ctx, &state, cap, 3);
    let got = cuts::repair_list(&s.ctx, &state, cap as i64, None, None, None).expect("repair_list");
    assert_eq!(got.get("status").and_then(Value::as_str), Some("completed"));
    let got_meeting: Vec<usize> = got
        .get("coverage")
        .and_then(|c| c.get("meeting_caps"))
        .and_then(Value::as_array)
        .expect("meeting_caps")
        .iter()
        .map(|v| v.as_i64().unwrap() as usize)
        .collect();
    assert_eq!(got_meeting, want_meeting, "meeting_caps order");
    let got_outcomes = got.get("outcomes").and_then(Value::as_array).expect("outcomes");
    let got_rows = got.get("rows").and_then(Value::as_array).expect("rows");
    assert_eq!(
        &got_outcomes[..want_outcomes_prefix.len()],
        want_outcomes_prefix.as_slice(),
        "outcomes prefix order and values"
    );
    let prefix_items: Vec<i64> =
        want_outcomes_prefix.iter().map(|v| v.as_array().unwrap()[0].as_i64().unwrap()).collect();
    let got_rows_prefix: Vec<Value> = got_rows
        .iter()
        .filter(|r| prefix_items.contains(&r.as_array().unwrap()[0].as_i64().unwrap()))
        .cloned()
        .collect();
    assert_eq!(got_rows_prefix, want_rows_prefix, "rows prefix order and values");
    assert_eq!(got_outcomes.len(), 59 * want_meeting.len(), "full pinned outcome count");
    // Every outcome follows pinned (x ascending non-identity, d in meeting_caps order).
    for (idx, o) in got_outcomes.iter().enumerate() {
        let arr = o.as_array().expect("outcome");
        let expected_d = want_meeting[idx % want_meeting.len()] as i64;
        assert_eq!(arr[1].as_i64(), Some(expected_d), "outcome {idx} meeting cap order");
    }

    // Stop timing: cancel_after and max_pairs stop at the exact declared boundary with rows = null.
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
                assert_eq!(out.counts, want.counts, "ep {ep} counts");
                assert_eq!(out.exact_evaluations, want.exact_evaluations, "ep {ep} evals");
                if out.status == Status::Admissible {
                    assert_eq!(out.inside, want.inside.unwrap(), "ep {ep} inside");
                } else {
                    assert_eq!(out.straddle, want.straddle, "ep {ep} straddle");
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
                assert_eq!(out.exact_evaluations, want.exact_evaluations, "ep {ep} unwind evals");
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
                assert_classification_eq(&format!("deep {deep_turns} cap {cap}"), &got, &want);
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
    assert_classification_eq("free cayley cap 1", &got, &want);
}
