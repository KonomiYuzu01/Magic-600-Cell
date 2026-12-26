//! Release-build profile of (a) one turn off the lattice and (b) one repair search
//! on deterministic states after 100, 1,000 and 4,000 legal I_a letters.
//!
//! No floating-point types are used anywhere in this crate (CT-KN2-05).

use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;

use c600_jumble::eval::{pullback, Evaluator};
use c600_jumble::model::{NP, POLES};
use c600_jumble::observe::{self, cuts};
use c600_jumble::q5::{dot, identity4, matmul, matrix_compact, matrix_spaced, Q5};
use c600_jumble::state::{Pose, State, Status};
use c600_jumble::twist::Menu;
use c600_jumble::Context;
use c600_kernel::json::{self, Value};

const SEED: u64 = 0xC600_2026_1225_0001;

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

#[derive(Clone, Copy)]
struct Micros(u128);

impl std::fmt::Display for Micros {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(out, "{}.{:03}", self.0 / 1000, self.0 % 1000)
    }
}

fn repository() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..")
}

fn load_setup() -> (Context, Arc<Menu>) {
    let ctx = Context::load(&repository().join("assets")).expect("model loads");
    let raw = std::fs::read(repository().join("research/jumbling/fixtures/wj-I_a.json")).expect("wj-I_a.json");
    let doc = json::parse(&raw).expect("JSON");
    let menu = Arc::new(Menu::from_record(&ctx, doc.get("menu").expect("menu")).expect("I_a menu"));
    (ctx, menu)
}

fn build_neighbors(ctx: &Context) -> Vec<Vec<usize>> {
    // Every cap d whose cut can intersect cap c (cosine > 3/5 is the 80 meeting caps; use > 1/2 to be conservative).
    let threshold = Q5::of(1, 0, 2).mul(&ctx.model.nn);
    (0..POLES)
        .map(|c| {
            (0..POLES)
                .filter(|&d| d != c && dot(&ctx.model.poles[c], &ctx.model.poles[d]) >= threshold)
                .collect()
        })
        .collect()
}

fn max_pose_bits(state: &State) -> (u64, u64, usize, usize) {
    let mut max_num = 0u64;
    let mut max_den = 0u64;
    let mut off_poses = 0usize;
    let mut wide_poses = 0usize;
    for pose in state.poses() {
        if let Pose::M(m) = pose {
            off_poses += 1;
            let mut local_max = 0u64;
            for row in m.iter() {
                for x in row {
                    let nb = x.a().bits().max(x.b().bits());
                    let db = x.d().bits();
                    max_num = max_num.max(nb);
                    max_den = max_den.max(db);
                    local_max = local_max.max(nb).max(db);
                }
            }
            if local_max >= 55 {
                wide_poses += 1;
            }
        }
    }
    (max_num, max_den, off_poses, wide_poses)
}

fn choose_turn_cap(ctx: &Context, state: &State, start_cap: usize) -> usize {
    let mut probe = state.clone();
    for offset in 0..POLES {
        let c = (start_cap + offset) % POLES;
        let cl = probe.classify(ctx, c, false, true, None).expect("classify");
        if cl.status() == Status::Admissible {
            return c;
        }
    }
    panic!("no admissible cap found");
}

fn choose_repair_cap(ctx: &Context, state: &State) -> (usize, usize) {
    let mut probe = state.clone();
    let summary = cuts::rim_summary(ctx, &mut probe, None, None).expect("rim_summary");
    let rows = summary.get("rows").and_then(Value::as_array).expect("rows");
    let open = |c: usize| rows[c].get("N_c").and_then(Value::as_i64).is_some_and(|n| n > 0);
    let mut fallback = None;
    for c in (0..POLES).filter(|&c| open(c)) {
        let cov = cuts::covers(ctx, &mut probe, c as i64, Some(0)).expect("covers domain");
        let meeting = cov
            .get("domain")
            .and_then(Value::as_array)
            .expect("domain")
            .iter()
            .filter_map(Value::as_i64)
            .filter(|&d| open(d as usize))
            .count();
        if meeting >= 2 {
            return (c, meeting);
        }
        if fallback.is_none() && meeting >= 1 {
            fallback = Some((c, meeting));
        }
    }
    fallback.expect("no misaligned cap with a misaligned meeting cap")
}

fn profile_state(
    label: usize,
    ctx: &Context,
    menu: &Arc<Menu>,
    state: &State,
    off_item: usize,
    run_repair: bool,
) {
    let (max_num, max_den, off_poses, wide_poses) = max_pose_bits(state);
    let off_pieces = state.off_lattice_count();
    let total_poses = state.poses().len();
    println!(
        "=== letters={label} poses={total_poses} off_poses={off_poses} wide55={wide_poses} off_pieces={off_pieces}/{NP} max_num_bits={max_num} max_den_bits={max_den} ==="
    );
    let _ = std::io::stdout().flush();

    // (a) One turn off the lattice: cold-cache apply plus component breakdown.
    let turn_cap = choose_turn_cap(ctx, state, (label * 13 + 7) % POLES);
    let twist = menu.item_at(ctx, turn_cap, off_item).expect("off-lattice twist");
    assert!(twist.kidx.is_none(), "selected item must be off-lattice");

    let t_mc = Instant::now();
    let ok = menu.contains(ctx, &twist);
    let us_mc = t_mc.elapsed().as_micros();
    assert!(ok);

    let mut s_cl = state.clone();
    let t_cl = Instant::now();
    let cl = s_cl.classify(ctx, turn_cap, true, true, None).expect("classify");
    let us_cl_cold = t_cl.elapsed().as_micros();
    assert_eq!(cl.status(), Status::Admissible);
    let inside = cl.inside.as_ref().expect("inside");

    let t_cl2 = Instant::now();
    let cl2 = s_cl.classify(ctx, turn_cap, true, true, None).expect("classify warm");
    let us_cl_warm = t_cl2.elapsed().as_micros();
    assert_eq!(cl2.status(), Status::Admissible);

    let mut off_pids = Vec::new();
    for pid in 0..state.poses().len() {
        if state.poses()[pid].kidx().is_none() {
            off_pids.push(pid as u32);
        }
    }
    let t_ev = Instant::now();
    let mut evs = Vec::with_capacity(off_pids.len());
    for &pid in &off_pids {
        evs.push(Evaluator::new(&pullback(state.pose_matrix(ctx, pid), &ctx.model.poles[turn_cap])));
    }
    let us_ev = t_ev.elapsed().as_micros();
    drop(evs);

    let mut uniq: Vec<u32> = inside.iter().map(|&p| state.pose_ids()[p as usize]).collect();
    uniq.sort_unstable();
    uniq.dedup();
    let t_mm = Instant::now();
    let mut prod = Vec::with_capacity(uniq.len());
    for &u in &uniq {
        prod.push(matmul(&twist.matrix, state.pose_matrix(ctx, u)));
    }
    let us_mm = t_mm.elapsed().as_micros();

    let t_kp = Instant::now();
    let mut k_hits = 0usize;
    for m in &prod {
        if ctx.kplus.index_of_matrix(m, &ctx.model).is_some() {
            k_hits += 1;
        }
    }
    let us_kp = t_kp.elapsed().as_micros();

    let t_sk_all = Instant::now();
    let mut all_key_bytes = 0usize;
    for &pid in &off_pids {
        all_key_bytes += matrix_spaced(state.pose_matrix(ctx, pid)).len();
    }
    let us_sk_all = t_sk_all.elapsed().as_micros();

    // Measure full State::apply (median of 5 runs on fresh clones, cold caches).
    let mut apply_samples = Vec::with_capacity(5);
    let mut last_outcome = None;
    for _ in 0..5 {
        let mut s = state.clone();
        let t0 = Instant::now();
        let out = s.apply(ctx, &twist, None, &[]).expect("apply");
        apply_samples.push(t0.elapsed().as_micros());
        assert_eq!(out.status, Status::Admissible);
        last_outcome = Some(out);
    }
    apply_samples.sort_unstable();
    let apply_med = apply_samples[apply_samples.len() / 2];
    let out = last_outcome.unwrap();
    let commit_est = apply_med.saturating_sub(us_mc + us_cl_cold);
    println!(
        "  turn(cap={turn_cap}, item={off_item}): apply_med={} ms (samples_ms={:?})",
        Micros(apply_med),
        apply_samples.iter().map(|&u| Micros(u).to_string()).collect::<Vec<_>>()
    );
    println!(
        "    counts: inside={} uniq_inside_poses={} k_hits={} evals={} sig={} superset={} piece_v={}",
        inside.len(),
        uniq.len(),
        k_hits,
        out.exact_evaluations,
        out.counts.signature,
        out.counts.group_superset,
        out.counts.piece_vertices
    );
    println!(
        "    breakdown_ms: menu_contains={} classify_cold={} (warm={}, pullback_ev={}) commit_est={} (matmul={} kplus_check={} compact_keys_all={} key_bytes={})",
        Micros(us_mc),
        Micros(us_cl_cold),
        Micros(us_cl_warm),
        Micros(us_ev),
        Micros(commit_est),
        Micros(us_mm),
        Micros(us_kp),
        Micros(us_sk_all),
        all_key_bytes
    );
    let _ = std::io::stdout().flush();

    if !run_repair {
        return;
    }

    // (b) One repair search on the first misaligned admissible cap with >= 2 misaligned meeting caps.
    let (rep_cap, meeting_est) = choose_repair_cap(ctx, state);

    // Measure component costs of one trial step of repair_list on a fresh clone:
    let mut s_trial = state.clone();
    let rep_tw = menu.item_at(ctx, rep_cap, off_item).expect("rep twist");
    let t_tr_apply = Instant::now();
    let _ = s_trial.apply(ctx, &rep_tw, None, &[]).expect("trial apply");
    let us_tr_apply = t_tr_apply.elapsed().as_micros();

    let t_tr_facts = Instant::now();
    let _ = observe::pose_rows(ctx, &s_trial).expect("pose_rows");
    let us_tr_facts_cold = t_tr_facts.elapsed().as_micros();

    let t_tr_facts2 = Instant::now();
    let _ = observe::pose_rows(ctx, &s_trial).expect("pose_rows warm");
    let us_tr_facts_warm = t_tr_facts2.elapsed().as_micros();

    let t_tr_key = Instant::now();
    let mut compact_bytes = 0usize;
    for pose in s_trial.poses() {
        if let Pose::M(m) = pose {
            compact_bytes += matrix_compact(m).len();
        }
    }
    let us_tr_compact = t_tr_key.elapsed().as_micros();

    let t_tr_sc = Instant::now();
    let _ = observe::seam_cells(ctx, &s_trial).expect("seam_cells");
    let us_tr_seam_cells = t_tr_sc.elapsed().as_micros();

    let t_rep = Instant::now();
    let ans = cuts::repair_list(ctx, state, rep_cap as i64, None, None, None).expect("repair_list");
    let us_rep = t_rep.elapsed().as_micros();
    assert_eq!(ans.get("status").and_then(Value::as_str), Some("completed"));
    let cov = ans.get("coverage").expect("coverage");
    let pairs = cov.get("pairs_tried").and_then(Value::as_i64).unwrap_or(0);
    let meeting = cov.get("meeting_caps").and_then(Value::as_array).map_or(0, <[Value]>::len);
    let rows = ans.get("rows").and_then(Value::as_array).map_or(0, <[Value]>::len);
    let outcomes = ans.get("outcomes").and_then(Value::as_array).expect("outcomes");
    let (mut n_d_blk, mut n_d_nodrop, mut n_c_blk, mut n_scored) = (0usize, 0usize, 0usize, 0usize);
    for o in outcomes {
        let arr = o.as_array().expect("outcome");
        match arr[3].as_str() {
            Some("d_blocked_or_closed") => n_d_blk += 1,
            Some("d_no_drop") => n_d_nodrop += 1,
            Some("c_blocked_or_closed") => n_c_blk += 1,
            None => n_scored += 1,
            _ => {}
        }
    }
    let sxy_calls = n_c_blk + n_scored;
    println!(
        "  repair(cap={rep_cap}, meeting={meeting}/{meeting_est}): total={} ms pairs={pairs} rows={rows} [d_blk={n_d_blk} d_nodrop={n_d_nodrop} c_blk={n_c_blk} scored={n_scored} sxy_calls={sxy_calls}]",
        Micros(us_rep)
    );
    println!(
        "    repair_unit_ms: trial_apply={} pose_facts_cold={} pose_facts_warm={} compact_keys={} (bytes={compact_bytes}) seam_cells_warm={}",
        Micros(us_tr_apply),
        Micros(us_tr_facts_cold),
        Micros(us_tr_facts_warm),
        Micros(us_tr_compact),
        Micros(us_tr_seam_cells)
    );
    let _ = std::io::stdout().flush();
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let max_letters: usize = args
        .windows(2)
        .find(|w| w[0] == "--max")
        .and_then(|w| w[1].parse().ok())
        .unwrap_or(4000);
    let skip_repair = args.iter().any(|a| a == "--no-repair");

    let t0 = Instant::now();
    let (ctx, menu) = load_setup();
    observe::tables(&ctx).expect("observe tables");
    let neighbors = build_neighbors(&ctx);
    println!("setup_ms={} seed=0x{SEED:016X} max_letters={max_letters}", Micros(t0.elapsed().as_micros()));

    let id4 = identity4();
    let non_id: Vec<usize> = (0..menu.items.len()).filter(|&i| menu.items[i].1 != id4).collect();
    let twists0 = menu.for_cap(&ctx, 0).expect("cap 0 twists");
    let off_item = *non_id.iter().find(|&&i| twists0[i].kidx.is_none()).expect("an off-lattice menu item");

    let mut rng = Rng(SEED);
    let mut state = State::new(Some(menu.clone()));
    let mut blocked = [false; POLES];
    let mut checkpoints = vec![100usize, 1000, 4000];
    checkpoints.retain(|&n| n <= max_letters);
    let mut next_cp = 0usize;
    let mut attempts = 0u64;
    let t_gen = Instant::now();

    let mut applied = 0usize;
    while applied < max_letters {
        let open_caps: Vec<usize> = (0..POLES).filter(|&c| !blocked[c]).collect();
        if open_caps.is_empty() {
            blocked = [false; POLES];
            continue;
        }
        attempts += 1;
        let c = open_caps[rng.below(open_caps.len())];
        let item = non_id[rng.below(non_id.len())];
        let twist = menu.item_at(&ctx, c, item).expect("item_at");
        let out = state.apply(&ctx, &twist, None, &[]).expect("apply");
        if out.status == Status::Blocked {
            blocked[c] = true;
            continue;
        }
        assert_eq!(out.status, Status::Admissible);
        for &d in &neighbors[c] {
            blocked[d] = false;
        }
        applied += 1;
        if applied % 500 == 0 {
            println!(
                "  generated {applied}/{max_letters} (attempts={attempts}, poses={}, elapsed={} ms)",
                state.poses().len(),
                Micros(t_gen.elapsed().as_micros())
            );
            let _ = std::io::stdout().flush();
        }
        if next_cp < checkpoints.len() && applied == checkpoints[next_cp] {
            profile_state(applied, &ctx, &menu, &state, off_item, !skip_repair);
            next_cp += 1;
        }
    }
    println!("profile_k2: done in {} ms", Micros(t_gen.elapsed().as_micros()));
}
