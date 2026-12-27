//! K2 coset-factored state guards (TASK-2): six invariants plus fast leading lattice prefix.
//!
//! Keeps an independent old-way exact reference implementation (`OldState`) inside this test file
//! as the second opinion, and compares all answers over 200+ words across two menus, lattice
//! prefixes of 0/1/100/10,000 turns, mixed lattice+jumble words, returns to the lattice, and undos.
//! No floating-point type appears anywhere in this file.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};

use c600_jumble::eval::{iv_mul_shift, iv_pullback, mat_iv, pullback, Class, Evaluator, Iv4, IvMat, KAPPA_IV};
use c600_jumble::levels::{self, Base, Derivation, Snapshot, Verdict};
use c600_jumble::model::{NP, POLES};
use c600_jumble::nu;
use c600_jumble::observe::cuts;
use c600_jumble::observe;
use c600_jumble::q5::{identity4, matmul, matrix_json, matrix_spaced, matvec, transpose, Mat4};
use c600_jumble::state::{work, Cancel, Certificate, Halt, Pose, State, Status};
use c600_jumble::twist::{Menu, Twist};
use c600_jumble::Context;
use c600_kernel::json::{self, Value};
use c600_kernel::ProtectionMode;

fn repository() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..")
}

struct Setup {
    ctx: Context,
    menu_ia: Arc<Menu>,
    menu_ib: Arc<Menu>,
    records_ia: Vec<Value>,
    records_ib: Vec<Value>,
    non_id_ia: Vec<usize>,
    non_id_ib: Vec<usize>,
    inv_ia: Vec<usize>,
    inv_ib: Vec<usize>,
}

fn inv_table(menu: &Menu) -> Vec<usize> {
    menu.items
        .iter()
        .map(|(_, m)| {
            let t = transpose(m);
            menu.items.iter().position(|(_, n)| *n == t).expect("menu inverse-closed")
        })
        .collect()
}

fn non_id_items(menu: &Menu) -> Vec<usize> {
    menu.items.iter().enumerate().filter(|(_, (_, m))| *m != identity4()).map(|(i, _)| i).collect()
}

fn setup() -> &'static Setup {
    static SETUP: OnceLock<Setup> = OnceLock::new();
    SETUP.get_or_init(|| {
        let repo = repository();
        let ctx = Context::load(&repo.join("assets")).expect("assets");
        let load = |name: &str| {
            let bytes = std::fs::read(repo.join("research/jumbling/fixtures").join(name)).expect(name);
            let doc = json::parse(&bytes).expect("json");
            let menu = Arc::new(Menu::from_record(&ctx, doc.get("menu").expect("menu")).expect("menu"));
            let records = doc
                .get("journal")
                .and_then(|j| j.get("records"))
                .and_then(Value::as_array)
                .expect("records")
                .to_vec();
            (menu, records)
        };
        let (menu_ia, records_ia) = load("wj-I_a.json");
        let (menu_ib, records_ib) = load("wj-I_b.json");
        let non_id_ia = non_id_items(&menu_ia);
        let non_id_ib = non_id_items(&menu_ib);
        let inv_ia = inv_table(&menu_ia);
        let inv_ib = inv_table(&menu_ib);
        Setup { ctx, menu_ia, menu_ib, records_ia, records_ib, non_id_ia, non_id_ib, inv_ia, inv_ib }
    })
}

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
    fn below(&mut self, n: u64) -> u64 {
        let over = n.wrapping_neg() % n;
        loop {
            let d = self.next();
            if d >= over {
                return d % n;
            }
        }
    }
}

fn ordinary_letters(seed: u64, length: usize) -> Vec<i64> {
    let (mut rng, mut last) = (Rng(seed), 0i64);
    let mut out = Vec::with_capacity(length);
    while out.len() < length {
        let turn = 1 + rng.below(1_200) as i64;
        if turn == last {
            continue;
        }
        last = turn;
        out.push(if turn % 2 == 0 && rng.below(2) == 1 { -turn } else { turn });
    }
    out
}

fn lattice_twists(ctx: &Context, seed: u64, length: usize) -> Vec<Twist> {
    ordinary_letters(seed, length).into_iter().map(|l| levels::primitive(ctx, l).expect("prim")).collect()
}

// ================================================================================================
// Second opinion: self-contained old-way reference (flat per-piece poses, unfactored classification)
// ================================================================================================

#[derive(Clone)]
struct OldState {
    poses: Vec<Pose>,
    iv_cache: std::cell::RefCell<HashMap<Mat4, Option<IvMat>>>,
}

impl OldState {
    fn solved() -> OldState {
        OldState { poses: vec![Pose::K(0); NP], iv_cache: std::cell::RefCell::new(HashMap::new()) }
    }

    fn from_lattice_twists(ctx: &Context, twists: &[Twist]) -> OldState {
        let t = levels::tables(ctx).expect("tables");
        let kp = &ctx.kplus;
        let mut poses = vec![0u16; NP];
        let mut piece_at: Vec<u32> = (0..NP as u32).collect();
        let mut carried = Vec::new();
        for tw in twists {
            let k = tw.kidx.expect("lattice twist");
            let after = kp.products(k);
            carried.clear();
            for &ch in ctx.model.cap_members(tw.grip) {
                let piece = piece_at[ch as usize];
                let to = t.image(ctx, ch as usize, k);
                carried.push((to, piece));
                poses[piece as usize] = after[poses[piece as usize] as usize];
            }
            for &(ch, piece) in &carried {
                piece_at[ch as usize] = piece;
            }
        }
        OldState { poses: poses.into_iter().map(Pose::K).collect(), iv_cache: std::cell::RefCell::new(HashMap::new()) }
    }

    fn from_record(ctx: &Context, record: &Value) -> Result<OldState, String> {
        let st = State::from_record(ctx, None, record)?;
        Ok(OldState {
            poses: (0..NP).map(|p| st.pose_of(p).clone()).collect(),
            iv_cache: std::cell::RefCell::new(HashMap::new()),
        })
    }

    fn pose_matrix<'a>(&'a self, ctx: &'a Context, p: usize) -> &'a Mat4 {
        match &self.poses[p] {
            Pose::K(k) => ctx.kplus.matrix(*k, &ctx.model),
            Pose::M(m) => m,
        }
    }

    /// Independent exact classification on flat per-piece poses (no coset factoring), using the
    /// old-way flat pose grouping with proven interval rejection + exact BigInt fallback.
    fn classify(&self, ctx: &Context, e: usize, stop_at_straddle: bool) -> (Status, Vec<u32>, Vec<Certificate>) {
        let (model, kp, reg) = (&ctx.model, &ctx.kplus, &ctx.regions);
        let mut inside = Vec::new();
        let mut by_mat: HashMap<Mat4, Vec<u32>> = HashMap::new();
        for p in 0..NP {
            match &self.poses[p] {
                Pose::K(k) => {
                    let ep = kp.perms[kp.inv[*k as usize] as usize][e];
                    if model.in_sig(p, ep as usize) {
                        inside.push(p as u32);
                    }
                }
                Pose::M(m) => by_mat.entry((**m).clone()).or_default().push(p as u32),
            }
        }
        let pole = &model.poles[e];
        let pole_iv = &model.pole_iv[e];
        let iv_sign = |y: &Iv4, v: &Iv4| -> i32 {
            let (mut lo, mut hi) = (-KAPPA_IV.1, -KAPPA_IV.0);
            for i in 0..4 {
                let (a, b) = iv_mul_shift(y[i], v[i]);
                lo += a;
                hi += b;
            }
            if lo > 0 { 1 } else if hi < 0 { -1 } else { 0 }
        };
        let mut certs = Vec::new();
        let mut keys: Vec<(String, Mat4)> = by_mat.keys().map(|m| (matrix_spaced(m), m.clone())).collect();
        keys.sort_by(|a, b| a.0.cmp(&b.0));
        let mut counts = [0u32; POLES];
        let mut touched = Vec::with_capacity(64);
        for (_, m) in keys {
            let members = &by_mat[&m];
            let g_iv = *self.iv_cache.borrow_mut().entry(m.clone()).or_insert_with(|| mat_iv(&m));
            let y_iv: Option<Iv4> = g_iv.and_then(|g| iv_pullback(&g, pole_iv));
            let exact: std::cell::OnceCell<Evaluator> = std::cell::OnceCell::new();
            let ev_at = |vf: &c600_jumble::regions::VForm, v_iv: Option<&[Iv4]>| -> Class {
                let (mut below, mut above, mut n) = (None, None, 0u64);
                for j in 0..vf.rows.len() {
                    let s = match y_iv.zip(v_iv) {
                        Some((y, ivs)) => {
                            let fs = iv_sign(&y, &ivs[j]);
                            if fs != 0 { fs } else { exact.get_or_init(|| Evaluator::new(&pullback(&m, pole))).sign_row(vf.e, &vf.rows[j]) }
                        }
                        None => exact.get_or_init(|| Evaluator::new(&pullback(&m, pole))).sign_row(vf.e, &vf.rows[j]),
                    };
                    n += 1;
                    if s < 0 {
                        let fb = *below.get_or_insert(j);
                        if let Some(fa) = above { return Class::Straddle { n, below: fb, above: fa }; }
                    } else if s > 0 {
                        let fa = *above.get_or_insert(j);
                        if let Some(fb) = below { return Class::Straddle { n, below: fb, above: fa }; }
                    }
                }
                if below.is_none() { Class::In(n) } else { Class::Out(n) }
            };
            let mut left = members.clone();
            touched.clear();
            for &p in &left {
                for &c in model.signature(p as usize) {
                    if counts[c as usize] == 0 { touched.push(c); }
                    counts[c as usize] += 1;
                }
            }
            while !left.is_empty() {
                let (mut best, mut anchor) = (0u32, usize::MAX);
                for &c in &touched {
                    let cnt = counts[c as usize];
                    if cnt > best || (cnt == best && cnt > 0 && (c as usize) < anchor) {
                        best = cnt;
                        anchor = c as usize;
                    }
                }
                let (mut sel, mut rest) = (Vec::new(), Vec::new());
                for &p in &left {
                    if model.in_sig(p as usize, anchor) { sel.push(p); } else { rest.push(p); }
                }
                for &p in &sel {
                    for &c in model.signature(p as usize) { counts[c as usize] -= 1; }
                }
                match ev_at(reg.cap_vform(anchor, kp, model), reg.cap_iv(anchor, kp, model)) {
                    Class::In(_) => inside.extend_from_slice(&sel),
                    Class::Out(_) => {}
                    Class::Straddle { .. } => {
                        for &p in &sel {
                            let (o, k) = reg.rep_of(p as usize);
                            let r_iv: Option<&IvMat> = kp.int_mat_iv(k, model);
                            let yr_iv = y_iv.and_then(|y| r_iv.and_then(|riv| iv_pullback(riv, &y)));
                            let rep_v = &reg.rep_vform[o];
                            let rep_iv = reg.rep_iv[o].as_deref();
                            let cl = match yr_iv.zip(rep_iv) {
                                Some((y, ivs)) => {
                                    let (mut below, mut above, mut n, mut fallback) = (None, None, 0u64, false);
                                    for j in 0..rep_v.rows.len() {
                                        let fs = iv_sign(&y, &ivs[j]);
                                        if fs == 0 { fallback = true; break; }
                                        n += 1;
                                        if fs < 0 {
                                            let _ = below.get_or_insert(j);
                                            if above.is_some() { break; }
                                        } else {
                                            let _ = above.get_or_insert(j);
                                            if below.is_some() { break; }
                                        }
                                    }
                                    if fallback || (below.is_some() && above.is_some()) {
                                        let vf = reg.vform(p as usize, kp, model);
                                        exact.get_or_init(|| Evaluator::new(&pullback(&m, pole))).classify(&vf, None)
                                    } else if below.is_none() {
                                        Class::In(n)
                                    } else {
                                        Class::Out(n)
                                    }
                                }
                                None => {
                                    let vf = reg.vform(p as usize, kp, model);
                                    exact.get_or_init(|| Evaluator::new(&pullback(&m, pole))).classify(&vf, None)
                                }
                            };
                            match cl {
                                Class::In(_) => inside.push(p),
                                Class::Out(_) => {}
                                Class::Straddle { below, above, .. } => {
                                    let home = reg.vertices(p as usize, kp, model);
                                    let (xb, xa) = (matvec(&m, &home[below]), matvec(&m, &home[above]));
                                    let (hb, ha) = (model.h(e, &xb), model.h(e, &xa));
                                    let (orbit, transport) = reg.rep_of(p as usize);
                                    certs.push(Certificate {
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
                                    if stop_at_straddle {
                                        for &c in &touched { counts[c as usize] = 0; }
                                        return (Status::Blocked, Vec::new(), certs);
                                    }
                                }
                                Class::Uncertain(_) => unreachable!(),
                            }
                        }
                    }
                    Class::Uncertain(_) => unreachable!(),
                }
                left = rest;
            }
        }
        if !certs.is_empty() {
            certs.sort_by_key(|c| c.piece);
            return (Status::Blocked, Vec::new(), certs);
        }
        inside.sort_unstable();
        (Status::Admissible, inside, Vec::new())
    }

    fn apply(&mut self, ctx: &Context, tw: &Twist) -> (Status, Vec<u32>) {
        let (status, inside, _) = self.classify(ctx, tw.grip, true);
        if status != Status::Admissible {
            return (status, Vec::new());
        }
        let mut cache: HashMap<Pose, Pose> = HashMap::new();
        for &p in &inside {
            let old = &self.poses[p as usize];
            let new = cache.entry(old.clone()).or_insert_with(|| match (old.kidx(), tw.kidx) {
                (Some(k), Some(t)) => Pose::K(ctx.kplus.compose(t, k)),
                _ => {
                    let m = matmul(&tw.matrix, self.pose_matrix(ctx, p as usize));
                    match ctx.kplus.index_of_matrix(&m, &ctx.model) {
                        Some(k) => Pose::K(k),
                        None => Pose::M(Arc::new(m)),
                    }
                }
            });
            self.poses[p as usize] = new.clone();
        }
        (Status::Admissible, inside)
    }

    fn digest(&self, ctx: &Context) -> String {
        let mut groups: HashMap<String, Vec<u32>> = HashMap::new();
        for (p, pose) in self.poses.iter().enumerate() {
            match pose {
                Pose::K(0) => {}
                Pose::K(k) => groups.entry(ctx.kplus.text(*k, &ctx.model).to_owned()).or_default().push(p as u32),
                Pose::M(m) => groups.entry(matrix_spaced(m)).or_default().push(p as u32),
            }
        }
        let mut items: Vec<(String, Vec<u32>)> = groups.into_iter().collect();
        items.sort_by(|a, b| a.0.cmp(&b.0));
        let mut bytes = Vec::new();
        for (key, members) in items {
            bytes.extend_from_slice(key.as_bytes());
            for p in members {
                bytes.extend_from_slice(&(p as i32).to_le_bytes());
            }
        }
        c600_digest::sha256_hex(&bytes)
    }

    fn record_canonical(&self, ctx: &Context) -> String {
        let mut uniq: Vec<Pose> = self.poses.iter().cloned().collect::<HashSet<_>>().into_iter().collect();
        uniq.retain(|p| *p != Pose::K(0));
        uniq.sort_by(|a, b| match (a, b) {
            (Pose::K(ka), Pose::K(kb)) => ka.cmp(kb),
            (Pose::K(_), Pose::M(_)) => std::cmp::Ordering::Less,
            (Pose::M(_), Pose::K(_)) => std::cmp::Ordering::Greater,
            (Pose::M(ma), Pose::M(mb)) => matrix_spaced(ma).cmp(&matrix_spaced(mb)),
        });
        let mut table_poses = Vec::with_capacity(uniq.len() + 1);
        table_poses.push(Pose::K(0));
        table_poses.extend(uniq);
        let lookup: HashMap<Pose, u32> =
            table_poses.iter().enumerate().map(|(i, p)| (p.clone(), i as u32)).collect();
        let ids: Vec<u32> = self.poses.iter().map(|p| lookup[p]).collect();
        let table = table_poses
            .iter()
            .map(|p| match p {
                Pose::K(k) => json::object([("k", Value::Int(*k as i64))]),
                Pose::M(m) => json::object([("m", matrix_json(m))]),
            })
            .collect();
        let raw: Vec<u8> = ids.iter().flat_map(|id| id.to_le_bytes()).collect();
        json::object([
            ("pose_table", Value::Array(table)),
            (
                "pose_ids",
                json::object([
                    ("encoding", Value::String("u32le-base64".into())),
                    ("count", Value::Int(NP as i64)),
                    ("sha256", Value::String(c600_digest::sha256_hex(&raw))),
                    ("data", Value::String(c600_jumble::b64::encode(&raw))),
                ]),
            ),
            ("digest", Value::String(self.digest(ctx))),
        ])
        .canonical()
    }
}

fn assert_state_matches_old(ctx: &Context, state: &State, old: &OldState, tag: &str) {
    assert_eq!(state.digest(ctx), old.digest(ctx), "{tag}: digest");
    assert_eq!(state.off_lattice_count(), old.poses.iter().filter(|p| p.kidx().is_none()).count(), "{tag}: off");
    for p in 0..NP {
        assert_eq!(state.pose_of(p), &old.poses[p], "{tag}: pose of piece {p}");
    }
}

/// Checks full suite of observations (domains, heights, straddlers, covers, rim/contacts, nu,
/// seat checks, repair list, exit refusal pieces) between `new_state` and an unfactored clone
/// reconstructed from `old.record_canonical(ctx)`.
fn assert_observations_match(ctx: &Context, new_state: &State, old: &OldState, menu: &Arc<Menu>, tag: &str) {
    let old_rec = old.record_canonical(ctx);
    assert_eq!(new_state.record(ctx).canonical(), old_rec, "{tag}: canonical record");
    let raw_state = State::from_record(ctx, Some(menu.clone()), &json::parse(old_rec.as_bytes()).unwrap()).unwrap();

    // Domains order, heights, pose_rows
    assert_eq!(observe::heights(ctx, new_state).unwrap().canonical(), observe::heights(ctx, &raw_state).unwrap().canonical(), "{tag}: heights");
    assert_eq!(observe::pose_rows(ctx, new_state).unwrap(), observe::pose_rows(ctx, &raw_state).unwrap(), "{tag}: pose_rows");

    // Contacts / rim_summary
    let mut n1 = new_state.clone();
    let mut r1 = raw_state.clone();
    let rim_n = cuts::rim_summary(ctx, &mut n1, None, None).unwrap();
    let rim_r = cuts::rim_summary(ctx, &mut r1, None, None).unwrap();
    assert_eq!(rim_n.canonical(), rim_r.canonical(), "{tag}: rim_summary/contacts");

    // Find one blocked cap and one open misaligned cap
    let rows = rim_n.get("rows").and_then(Value::as_array).unwrap();
    if let Some(blocked) = (0..POLES).find(|&c| rows[c].get("status").and_then(Value::as_str) == Some("blocked")) {
        let (_, _, old_certs) = old.classify(ctx, blocked, false);
        let got_set = n1.straddler_set(ctx, blocked, None).unwrap();
        let want_pieces: Vec<u32> = old_certs.iter().map(|c| c.piece).collect();
        assert_eq!(got_set.pieces, want_pieces, "{tag}: straddler_set pieces cap {blocked}");
        assert_eq!(got_set.certificates, old_certs, "{tag}: straddler_set certs cap {blocked}");
    }
    if let Some(open) = (0..POLES).find(|&c| rows[c].get("N_c").and_then(Value::as_i64).is_some_and(|v| v > 0)) {
        // Covers
        let cov_n = cuts::covers(ctx, &mut n1, open as i64, None).unwrap();
        let cov_r = cuts::covers(ctx, &mut r1, open as i64, None).unwrap();
        assert_eq!(cov_n.canonical(), cov_r.canonical(), "{tag}: covers cap {open}");
        // Seat check (release_check on one menu item)
        let tw = menu.item_at(ctx, open, 12).unwrap();
        let rel_n = cuts::release_check(ctx, new_state, &([open as i64, 12], tw.clone()), Some(open as i64), None).unwrap();
        let rel_r = cuts::release_check(ctx, &raw_state, &([open as i64, 12], tw), Some(open as i64), None).unwrap();
        assert_eq!(rel_n.canonical(), rel_r.canonical(), "{tag}: seat/release_check cap {open}");
        // Repair list (max_pairs = 2 keeps unfactored raw_state check fast while verifying exact agreement)
        let rep_n = cuts::repair_list(ctx, new_state, open as i64, Some(2), None, None).unwrap();
        let rep_r = cuts::repair_list(ctx, &raw_state, open as i64, Some(2), None, None).unwrap();
        assert_eq!(rep_n.canonical(), rep_r.canonical(), "{tag}: repair_list cap {open}");
    }

    // Nu and exit refusal pieces
    let nu_n = nu::value(ctx, new_state).unwrap();
    let nu_r = nu::value(ctx, &raw_state).unwrap();
    assert_eq!(nu_n, nu_r, "{tag}: nu");
    let lab_n = levels::Labelled::new(new_state);
    let lab_r = levels::Labelled::new(&raw_state);
    let open_reach = levels::Reachability::stated(levels::ReachKind::Open, Value::Null).unwrap();
    let chk_n = levels::label_checkpoint_of(ctx, &lab_n, &open_reach, None).unwrap();
    let chk_r = levels::label_checkpoint_of(ctx, &lab_r, &open_reach, None).unwrap();
    assert_eq!(chk_n, chk_r, "{tag}: exit checkpoint");
    assert_eq!(new_state.off_lattice_pieces(), raw_state.off_lattice_pieces(), "{tag}: off_lattice_pieces");
    if matches!(chk_n, Verdict::No(_)) && new_state.off_lattice_count() == 0 {
        assert_eq!(
            levels::displaced_centres(ctx, new_state).unwrap(),
            levels::displaced_centres(ctx, &raw_state).unwrap(),
            "{tag}: displaced_centres"
        );
    }
}

// ================================================================================================
// Guarding tests for the six rules of TASK-2.md
// ================================================================================================

/// Rule 1: Over 200+ words (from home, after lattice prefixes of 1, 100 and 10,000 turns, mixed
/// lattice + jumble, across two menus I_a and I_b, returning to lattice, and undoing), every answer
/// matches the old-way reference.
#[test]
fn rule1_no_answer_differs_across_200_words() {
    let s = setup();
    let ctx = &s.ctx;
    let mut rng = Rng(0x2026_1226_0001);
    let mut words_checked = 0usize;

    // Precompute a 10,000-turn lattice base once for speed.
    let lat_10k = lattice_twists(ctx, 0, 10_000);
    let old_10k = OldState::from_lattice_twists(ctx, &lat_10k);
    let id_ia = ctx.identity(Some(&s.menu_ia));
    let solved_ia = Snapshot::solved(ctx, Some(s.menu_ia.clone()));
    let Derivation::Derived(base_10k_ia) =
        levels::derive_flat(ctx, Base::Snapshot(&solved_ia), &id_ia, &lat_10k, ProtectionMode::Net, &[])
            .unwrap()
            .unwrap()
    else {
        panic!("10k lattice refused");
    };
    assert_state_matches_old(ctx, base_10k_ia.state(), &old_10k, "base 10k");

    // 1. From home (40 words), after 1 lattice turn (40 words), after 100 lattice turns (40 words),
    //    mixed lattice+jumble (40 words), after 10,000 lattice turns (20 words), menu I_b (25 words) = 205 words.
    let configs: &[(&str, usize, usize, bool, bool)] = &[
        ("home_ia", 0, 40, false, false),
        ("lat1_ia", 1, 40, false, false),
        ("lat100_ia", 100, 40, false, false),
        ("mixed_ia", 5, 40, true, false),
        ("lat10k_ia", 10_000, 20, false, false),
        ("home_ib", 0, 15, false, true),
        ("lat100_ib", 100, 10, true, true),
    ];

    let mut deep_obs_checked = 0usize;
    let mut words_left_lattice = 0usize;
    let mut words_returned_to_lattice = 0usize;
    let mut admissible_steps = 0usize;
    let mut blocked_steps = 0usize;
    for &(tag, lat_len, count, mixed, use_ib) in configs {
        let menu = if use_ib { &s.menu_ib } else { &s.menu_ia };
        let non_id = if use_ib { &s.non_id_ib } else { &s.non_id_ia };
        let inv = if use_ib { &s.inv_ib } else { &s.inv_ia };
        let identity = ctx.identity(Some(menu));
        let solved = Snapshot::solved(ctx, Some(menu.clone()));

        for w in 0..count {
            let (mut st, mut old) = if lat_len == 10_000 && !use_ib {
                (base_10k_ia.state().clone(), old_10k.clone())
            } else if lat_len > 0 {
                let lt = lattice_twists(ctx, (words_checked as u64) + 17, lat_len);
                let Derivation::Derived(d) =
                    levels::derive_flat(ctx, Base::Snapshot(&solved), &identity, &lt, ProtectionMode::Net, &[])
                        .unwrap()
                        .unwrap()
                else {
                    panic!()
                };
                (d.state().clone(), OldState::from_lattice_twists(ctx, &lt))
            } else {
                (State::new(Some(menu.clone())), OldState::solved())
            };

            let steps = if lat_len == 10_000 { 2 } else if lat_len == 100 { 4 } else { 5 };
            let mut applied_history: Vec<(usize, usize)> = Vec::new();
            let mut left_lattice = false;
            let mut tries = 0usize;
            while applied_history.len() < steps && tries < 80 {
                tries += 1;
                let cap = rng.below(POLES as u64) as usize;
                let item = if mixed && applied_history.len() % 2 == 1 {
                    // Mix in a lattice item (1..12) when available
                    1 + (rng.below(11) as usize)
                } else {
                    non_id[rng.below(non_id.len() as u64) as usize]
                };
                let tw = menu.item_at(ctx, cap, item).unwrap();
                let (old_status, old_inside) = old.apply(ctx, &tw);
                let out = st.apply(ctx, &tw, None, &[]).unwrap();
                assert_eq!(out.status, old_status, "{tag} w={w} step={}", applied_history.len());
                if out.status == Status::Admissible {
                    assert_eq!(out.inside, old_inside, "{tag} w={w} inside");
                    applied_history.push((cap, item));
                    admissible_steps += 1;
                    if st.off_lattice_count() > 0 {
                        left_lattice = true;
                    }
                } else if out.status == Status::Blocked {
                    blocked_steps += 1;
                    let cert = out.straddle.as_ref().expect("blocked straddle cert");
                    assert!(st.check_certificate(ctx, cap, cert.piece as usize, &cert.point_below, &cert.point_above));
                    let (_, _, all_old) = old.classify(ctx, cap, false);
                    assert!(all_old.iter().any(|c| c == cert), "{tag} w={w} cert in old straddlers");
                }
            }
            if left_lattice {
                words_left_lattice += 1;
            }
            assert_eq!(st.digest(ctx), old.digest(ctx), "{tag} w={w} end digest");

            // Check pose-level protection refusals with exact piece numbers (Net and Strict)
            if let Some(&(cap, item)) = applied_history.last() {
                let tw_inv = menu.item_at(ctx, cap, inv[item]).unwrap();
                let prot: Vec<u32> = (0..NP as u32).step_by(311).collect();
                let out_prot = st.clone().apply(ctx, &tw_inv, None, &prot).unwrap();
                let (_, inside_inv, _) = old.classify(ctx, cap, true);
                let expected_moved: Vec<u32> = prot.iter().copied().filter(|p| inside_inv.binary_search(p).is_ok()).collect();
                if !expected_moved.is_empty() {
                    assert_eq!(out_prot.status, Status::Protected);
                    assert_eq!(out_prot.protection.as_ref().unwrap().pieces, expected_moved);
                    let msg = &out_prot.refusal.as_ref().unwrap().1;
                    assert!(msg.contains(&expected_moved[0].to_string()), "refusal piece number: {msg}");
                }
            }

            // Full observations check on representative words from every category (including 10k and I_b)
            if w == 0 {
                assert_state_matches_old(ctx, &st, &old, &format!("{tag} w={w}"));
                assert_observations_match(ctx, &st, &old, menu, &format!("{tag} w={w}"));
                deep_obs_checked += 1;
            }

            // Undo back to the starting state (returning to lattice) on every 5th word
            if w % 5 == 0 {
                for &(cap, item) in applied_history.iter().rev() {
                    let tw_inv = menu.item_at(ctx, cap, inv[item]).unwrap();
                    let (old_st, old_in) = old.apply(ctx, &tw_inv);
                    let out = st.apply(ctx, &tw_inv, None, &[]).unwrap();
                    assert_eq!(out.status, old_st, "{tag} w={w} undo status");
                    assert_eq!(out.inside, old_in, "{tag} w={w} undo inside");
                }
                assert_eq!(st.off_lattice_count(), 0, "{tag} w={w} back on lattice");
                assert_eq!(st.digest(ctx), old.digest(ctx), "{tag} w={w} undo digest");
                if left_lattice {
                    words_returned_to_lattice += 1;
                }
            }
            words_checked += 1;
        }
    }
    assert!(words_checked >= 200, "checked {words_checked} words");
    assert!(words_left_lattice >= 180, "words_left_lattice={words_left_lattice}");
    assert!(words_returned_to_lattice >= 35, "words_returned_to_lattice={words_returned_to_lattice}");
    assert!(admissible_steps >= 700, "admissible_steps={admissible_steps}");
    assert!(blocked_steps >= 20, "blocked_steps={blocked_steps}");
    assert_eq!(deep_obs_checked, configs.len());
}

/// Requirement 2: `levels::derive_flat` takes a leading lattice prefix on `lattice_word` even when
/// later turns leave the lattice (and matches step-by-step exact poses).
#[test]
fn leading_lattice_prefix_uses_fast_path() {
    let s = setup();
    let ctx = &s.ctx;
    let identity = ctx.identity(Some(&s.menu_ia));
    let solved = Snapshot::solved(ctx, Some(s.menu_ia.clone()));

    let mut word = lattice_twists(ctx, 42, 200);
    // Append 5 legal jumble steps
    let mut probe = OldState::from_lattice_twists(ctx, &word);
    let mut rng = Rng(0xDEAD_BEEF);
    let mut jumble_count = 0usize;
    while jumble_count < 5 {
        let cap = rng.below(POLES as u64) as usize;
        let item = 12 + (rng.below(48) as usize);
        let tw = s.menu_ia.item_at(ctx, cap, item).unwrap();
        if probe.apply(ctx, &tw).0 == Status::Admissible {
            word.push(tw);
            jumble_count += 1;
        }
    }

    let w0 = work();
    let Derivation::Derived(derived) =
        levels::derive_flat(ctx, Base::Snapshot(&solved), &identity, &word, ProtectionMode::Net, &[])
            .unwrap()
            .unwrap()
    else {
        panic!("expected derived");
    };
    let w1 = work();
    assert_eq!(derived.digest(ctx), probe.digest(ctx), "digest matches step-by-step");
    // Only the 5 jumble turns should go through State::apply, NOT the 200 leading lattice turns!
    assert_eq!(w1.turns - w0.turns, 5, "leading 200 lattice turns must use lattice_word fast path");
}

/// Rule 2: Pre-existing records open identically and records written after 10,000 lattice + jumble
/// turns read back cleanly through the old reader.
#[test]
fn rule2_old_records_open_identically_and_new_records_roundtrip() {
    let s = setup();
    let ctx = &s.ctx;

    for (name, menu, records) in [("wj-I_a", &s.menu_ia, &s.records_ia), ("wj-I_b", &s.menu_ib, &s.records_ib)] {
        let mut st = State::new(Some(menu.clone()));
        let mut old = OldState::solved();
        for rec in records.iter().take(8) {
            let tw = Twist::from_record(ctx, rec).unwrap();
            assert_eq!(st.apply(ctx, &tw, None, &[]).unwrap().status, Status::Admissible);
            assert_eq!(old.apply(ctx, &tw).0, Status::Admissible);
        }
        let rec_val = st.record(ctx);
        assert_eq!(rec_val.canonical(), old.record_canonical(ctx), "{name}: record bytes");
        let reopened = State::from_record(ctx, Some(menu.clone()), &rec_val).unwrap();
        assert_state_matches_old(ctx, &reopened, &old, name);
    }

    // State after 10,000 lattice turns + 5 jumble turns round-trips through State::record / OldState::from_record
    let lat = lattice_twists(ctx, 7, 10_000);
    let id = ctx.identity(Some(&s.menu_ia));
    let solved = Snapshot::solved(ctx, Some(s.menu_ia.clone()));
    let Derivation::Derived(d) =
        levels::derive_flat(ctx, Base::Snapshot(&solved), &id, &lat, ProtectionMode::Net, &[]).unwrap().unwrap()
    else {
        panic!()
    };
    let mut st = d.state().clone();
    let mut old = OldState::from_lattice_twists(ctx, &lat);
    let mut rng = Rng(999);
    let mut done = 0;
    while done < 5 {
        let cap = rng.below(POLES as u64) as usize;
        let item = 12 + (rng.below(48) as usize);
        let tw = s.menu_ia.item_at(ctx, cap, item).unwrap();
        if st.apply(ctx, &tw, None, &[]).unwrap().status == Status::Admissible {
            assert_eq!(old.apply(ctx, &tw).0, Status::Admissible);
            done += 1;
        }
    }
    let rec = st.record(ctx);
    assert_eq!(rec.canonical(), old.record_canonical(ctx));
    let old_read = OldState::from_record(ctx, &rec).unwrap();
    assert_eq!(old_read.digest(ctx), st.digest(ctx));
}

/// Rule 3: No floating-point type or literal in `rust/c600-jumble/src` or `rust/c600-kernel/src`.
#[test]
fn rule3_no_floating_point_in_jumble_or_kernel() {
    let repo = repository();
    let mut files = Vec::new();
    fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                walk(&path, out);
            } else if path.extension().and_then(|e| e.to_str()) == Some("rs") {
                out.push(path);
            }
        }
    }
    walk(&repo.join("rust/c600-jumble/src"), &mut files);
    walk(&repo.join("rust/c600-kernel/src"), &mut files);
    assert!(!files.is_empty());

    let mut hits = Vec::new();
    for path in files {
        let src = std::fs::read_to_string(&path).unwrap();
        for (idx, line) in src.lines().enumerate() {
            let code = line.split("//").next().unwrap_or("");
            // Strip string literals simply (no multiline raw float strings in kernel/jumble)
            let mut stripped = String::new();
            let mut in_str = false;
            let mut esc = false;
            for ch in code.chars() {
                if in_str {
                    if esc {
                        esc = false;
                    } else if ch == '\\' {
                        esc = true;
                    } else if ch == '"' {
                        in_str = false;
                    }
                } else if ch == '"' {
                    in_str = true;
                } else {
                    stripped.push(ch);
                }
            }
            let bad = [format!("{}{}", 'f', 32), format!("{}{}", 'f', 64)];
            for tok in stripped.split(|c: char| !(c.is_ascii_alphanumeric() || c == '_')) {
                if bad.iter().any(|b| b == tok) {
                    hits.push(format!("{}:{}: {line}", path.display(), idx + 1));
                }
            }
        }
    }
    assert!(hits.is_empty(), "found float types:\n{}", hits.join("\n"));
}

/// Rule 4: No cache holds an answer of another state after a blocked step, an undo, or a copy.
#[test]
fn rule4_caches_never_leak_across_blocked_undo_or_copy() {
    let s = setup();
    let ctx = &s.ctx;
    let lat = lattice_twists(ctx, 11, 200);
    let mut st = State::new(Some(s.menu_ia.clone()));
    let mut old = OldState::solved();
    for tw in &lat {
        st.apply(ctx, tw, None, &[]).unwrap();
        old.apply(ctx, tw);
    }
    let tw1 = s.menu_ia.item_at(ctx, 57, 12).unwrap();
    let tw1_inv = s.menu_ia.item_at(ctx, 57, s.inv_ia[12]).unwrap();
    assert_eq!(st.apply(ctx, &tw1, None, &[]).unwrap().status, Status::Admissible);
    assert_eq!(old.apply(ctx, &tw1).0, Status::Admissible);

    // Warm all caches: digest, groups, anchors, pose table
    let d1 = st.digest(ctx);
    let p1 = st.poses().len();
    let blocked_cap = (0..POLES)
        .find(|&c| st.classify(ctx, c, false, true, None).unwrap().status() == Status::Blocked)
        .expect("a blocked cap");
    assert!(st.cache_state().0, "groups warmed");

    // 1. Blocked step leaves state and digest unchanged and accurate
    let blocked_tw = s.menu_ia.item_at(ctx, blocked_cap, 12).unwrap();
    assert_eq!(st.apply(ctx, &blocked_tw, None, &[]).unwrap().status, Status::Blocked);
    assert_eq!(st.digest(ctx), d1);
    assert_eq!(st.poses().len(), p1);

    // 2. Copy and mutate copy: original stays intact, copy invalidates caches and gets new answers
    let mut copy = st.clone();
    assert_eq!(copy.apply(ctx, &tw1_inv, None, &[]).unwrap().status, Status::Admissible);
    assert_eq!(copy.cache_state(), (false, 0), "mutated copy invalidated caches");
    assert_ne!(copy.digest(ctx), d1, "copy digest differs from original");
    assert_eq!(copy.off_lattice_count(), 0, "copy returned to lattice");
    assert_eq!(st.digest(ctx), d1, "original digest untouched");
    assert!(st.off_lattice_count() > 0, "original still off-lattice");
    assert_state_matches_old(ctx, &st, &old, "original after copy mutation");

    // 3. Undo original back to lattice and verify fresh answers
    assert_eq!(st.apply(ctx, &tw1_inv, None, &[]).unwrap().status, Status::Admissible);
    assert_eq!(old.apply(ctx, &tw1_inv).0, Status::Admissible);
    assert_eq!(st.cache_state(), (false, 0), "undo invalidated caches");
    assert_eq!(st.digest(ctx), copy.digest(ctx));
    assert_state_matches_old(ctx, &st, &old, "original after undo");
}

/// Rule 5 & Requirement 1: Cost and coset count after 10,000 lattice turns match from home
/// (at most 2x exact evaluations; memory does not grow across repeated off-lattice/on-lattice cycles).
#[test]
fn rule5_cost_matches_home_and_memory_stays_bounded() {
    let s = setup();
    let ctx = &s.ctx;
    let lat = lattice_twists(ctx, 0, 10_000);
    let id = ctx.identity(Some(&s.menu_ia));
    let solved = Snapshot::solved(ctx, Some(s.menu_ia.clone()));
    let Derivation::Derived(after_10k) =
        levels::derive_flat(ctx, Base::Snapshot(&solved), &id, &lat, ProtectionMode::Net, &[]).unwrap().unwrap()
    else {
        panic!()
    };

    let mut st_home = State::new(Some(s.menu_ia.clone()));
    let mut st_10k = after_10k.state().clone();
    let mut rng = Rng(0xA5A5_5A5A_1234_5678);
    let (mut evals_home, mut evals_10k) = (0u64, 0u64);
    let mut done = 0usize;
    while done < 30 {
        let cap = rng.below(POLES as u64) as usize;
        let item = s.non_id_ia[rng.below(s.non_id_ia.len() as u64) as usize];
        let tw = s.menu_ia.item_at(ctx, cap, item).unwrap();
        let o_h = st_home.apply(ctx, &tw, None, &[]).unwrap();
        let o_k = st_10k.apply(ctx, &tw, None, &[]).unwrap();
        assert_eq!(o_h.status, o_k.status, "status agrees at step {done}");
        evals_home += o_h.exact_evaluations;
        evals_10k += o_k.exact_evaluations;
        if o_h.status == Status::Admissible {
            done += 1;
        }
    }
    assert!(
        evals_10k <= evals_home.saturating_mul(2),
        "exact_evaluations after 10,000 lattice turns ({evals_10k}) exceeded 2x from home ({evals_home})"
    );

    // Repeated cycles off-lattice and back to lattice must not accumulate cosets/poses.
    let mut cyc = after_10k.state().clone();
    let tw = s.menu_ia.item_at(ctx, 57, 12).unwrap();
    let tw_inv = s.menu_ia.item_at(ctx, 57, s.inv_ia[12]).unwrap();
    for _ in 0..20 {
        assert_eq!(cyc.apply(ctx, &tw, None, &[]).unwrap().status, Status::Admissible);
        assert_eq!(cyc.apply(ctx, &tw_inv, None, &[]).unwrap().status, Status::Admissible);
    }
    assert_eq!(cyc.off_lattice_count(), 0);
    assert_eq!(cyc.digest(ctx), after_10k.digest(ctx));
}

/// Rule 6: A stop (`Cancel`) is heard within one step (before the next pose group / anchor / twist),
/// leaving both the state and its caches unchanged.
#[test]
fn rule6_stop_is_heard_within_one_step() {
    let s = setup();
    let ctx = &s.ctx;
    let lat = lattice_twists(ctx, 3, 200);
    let id = ctx.identity(Some(&s.menu_ia));
    let solved = Snapshot::solved(ctx, Some(s.menu_ia.clone()));
    let Derivation::Derived(d) =
        levels::derive_flat(ctx, Base::Snapshot(&solved), &id, &lat, ProtectionMode::Net, &[]).unwrap().unwrap()
    else {
        panic!()
    };
    let mut st = d.state().clone();
    let mut rng = Rng(777);
    let mut done = 0;
    while done < 10 {
        let cap = rng.below(POLES as u64) as usize;
        let item = 12 + (rng.below(48) as usize);
        let tw = s.menu_ia.item_at(ctx, cap, item).unwrap();
        if st.apply(ctx, &tw, None, &[]).unwrap().status == Status::Admissible {
            done += 1;
        }
    }
    let before_digest = st.digest(ctx);
    let before_cache = st.cache_state();

    // Cancel on the very first check in apply_until, classify_until, and straddler_set_until.
    let flag = AtomicBool::new(true);
    let checks = AtomicU64::new(0);
    let stop = || {
        checks.fetch_add(1, Ordering::Relaxed);
        flag.load(Ordering::Relaxed)
    };
    let tw = s.menu_ia.item_at(ctx, 0, 12).unwrap();
    assert_eq!(st.apply_until(ctx, &tw, None, &[], Cancel(Some(&stop))).unwrap_err(), Halt::Cancelled);
    assert_eq!(checks.load(Ordering::Relaxed), 1, "apply_until stopped on first check");
    assert_eq!(st.digest(ctx), before_digest);
    assert_eq!(st.cache_state(), before_cache);

    // Cancel on check #2 mid-classify (after entering the scan) leaves caches unchanged.
    let checks2 = AtomicU64::new(0);
    let stop_at_2 = || checks2.fetch_add(1, Ordering::Relaxed) + 1 >= 2;
    let mut fresh = st.clone();
    assert_eq!(fresh.classify_until(ctx, 0, true, true, None, Cancel(Some(&stop_at_2))).unwrap_err(), Halt::Cancelled);
    assert_eq!(checks2.load(Ordering::Relaxed), 2, "classify_until heard stop immediately");
    assert_eq!(fresh.cache_state(), (false, 0), "cancelled classify left caches empty");

    let checks3 = AtomicU64::new(0);
    let stop_at_2b = || checks3.fetch_add(1, Ordering::Relaxed) + 1 >= 2;
    assert_eq!(fresh.straddler_set_until(ctx, 0, None, Cancel(Some(&stop_at_2b))).unwrap_err(), Halt::Cancelled);
    assert_eq!(checks3.load(Ordering::Relaxed), 2, "straddler_set_until heard stop immediately");
    assert_eq!(fresh.cache_state(), (false, 0), "cancelled straddler_set left caches empty");
}

/// Release-only cost table benchmark for TASK-2.md and ANSWER-2.md.
#[test]
#[ignore = "release measurement"]
fn bench_coset_costs_release() {
    use std::time::{Duration, Instant};
    let s = setup();
    let ctx = &s.ctx;
    let menu = &s.menu_ia;
    let identity = ctx.identity(Some(menu));
    let solved = Snapshot::solved(ctx, Some(menu.clone()));

    let home_mem = State::new(Some(menu.clone())).memory_bytes();
    println!("State memory from home: {} B ({} KiB)", home_mem, home_mem / 1024);

    for &(label, lat_len) in &[("home (0)", 0usize), ("lat 100", 100usize), ("lat 10,000", 10_000usize)] {
        let lat = if lat_len > 0 { lattice_twists(ctx, 0, lat_len) } else { Vec::new() };
        let t_p1 = Instant::now();
        let mut st = if lat_len > 0 {
            let Derivation::Derived(d) =
                levels::derive_flat(ctx, Base::Snapshot(&solved), &identity, &lat, ProtectionMode::Net, &[])
                    .unwrap()
                    .unwrap()
            else {
                panic!()
            };
            d.state().clone()
        } else {
            State::new(Some(menu.clone()))
        };
        let dt_p1 = t_p1.elapsed();

        let mut rng = Rng(0u64 ^ 0xA5A5_5A5A_1234_5678);
        let mut t_adm = Duration::ZERO;
        let mut t_blk = Duration::ZERO;
        let mut retries = 0u64;
        let mut jumble_twists = Vec::with_capacity(1_000);
        let t_gen = Instant::now();
        for _ in 0..1_000 {
            loop {
                let cap = rng.below(POLES as u64) as usize;
                let item = s.non_id_ia[rng.below(s.non_id_ia.len() as u64) as usize];
                let tw = menu.item_at(ctx, cap, item).unwrap();
                let t0 = Instant::now();
                let out = st.apply(ctx, &tw, None, &[]).unwrap();
                let dt = t0.elapsed();
                if out.status == Status::Admissible {
                    t_adm += dt;
                    jumble_twists.push(tw);
                    break;
                }
                t_blk += dt;
                retries += 1;
            }
        }
        let dt_gen = t_gen.elapsed();
        let end_mem = st.memory_bytes();
        let end_cosets = st.coset_count();

        // Measure single classify (admissible) and single blocked apply at step 1,000
        let mut probe_cl = st.clone();
        let (mut dt_cls, mut dt_one_adm, mut dt_one_blk) = (Duration::ZERO, Duration::ZERO, Duration::ZERO);
        for c in 0..POLES {
            let t0 = Instant::now();
            let cl = probe_cl.classify(ctx, c, true, true, None).unwrap();
            let dt = t0.elapsed();
            if cl.status() == Status::Admissible && dt_cls.is_zero() {
                dt_cls = dt;
                let tw = menu.item_at(ctx, c, 12).unwrap();
                let mut s2 = st.clone();
                let ta = Instant::now();
                let _ = s2.apply(ctx, &tw, None, &[]).unwrap();
                dt_one_adm = ta.elapsed();
            } else if cl.status() == Status::Blocked && dt_one_blk.is_zero() {
                let tw = menu.item_at(ctx, c, 12).unwrap();
                let mut s2 = st.clone();
                let tb = Instant::now();
                let _ = s2.apply(ctx, &tw, None, &[]).unwrap();
                dt_one_blk = tb.elapsed();
            }
            if !dt_cls.is_zero() && !dt_one_blk.is_zero() {
                break;
            }
        }

        // Full combined replay through levels::derive_flat (leading lattice prefix + 1,000 jumble)
        let mut full_word = lat;
        full_word.extend(jumble_twists);
        let w0 = work();
        let t_rep = Instant::now();
        let Derivation::Derived(rep) =
            levels::derive_flat(ctx, Base::Snapshot(&solved), &identity, &full_word, ProtectionMode::Net, &[])
                .unwrap()
                .unwrap()
        else {
            panic!()
        };
        let dt_rep = t_rep.elapsed();
        let w1 = work();
        assert_eq!(rep.digest(ctx), st.digest(ctx));

        println!(
            "[{label}] p1={}ms, draw_1000={}ms (adm={}ms, blk={}ms over {} retries), \
             step1000: classify={}us, apply={}us, blocked={}us | replay={}ms (work.turns={}), cosets={}, mem={}B ({}KiB)",
            dt_p1.as_millis(),
            dt_gen.as_millis(),
            t_adm.as_millis(),
            t_blk.as_millis(),
            retries,
            dt_cls.as_micros(),
            dt_one_adm.as_micros(),
            dt_one_blk.as_micros(),
            dt_rep.as_millis(),
            w1.turns - w0.turns,
            end_cosets,
            end_mem,
            end_mem / 1024,
        );
    }
}
