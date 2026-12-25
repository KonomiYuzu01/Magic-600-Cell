//! Tests and real-state proofs for `c600_shell_host::panels::pose_input` (K2 V1-04).

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

use c600_digest::sha256_hex;
use c600_display::pick::PickBinding;
use c600_display::plan::{Primitive, RevisionRef, ViewId};
use c600_display::produce::{fixture_context, revision as full_revision, GeometryInput};
use c600_display::validate::{Context as DisplayContext, LimitProfile};
use c600_jumble::model::NP;
use c600_jumble::observe;
use c600_jumble::q5::{identity4, matmul, matrix_compact, transpose, Mat4, Q5};
use c600_jumble::state::{State, Status};
use c600_jumble::twist::{self, cayley_matrix, Menu, Twist};
use c600_jumble::Context;
use c600_kernel::json::{self, Value};
use c600_kernel::Kernel;
use c600_run::interp::{Host, Request, RowTariff, Sink};
use c600_run::meter::Outcome;
use c600_runtime::{run_in_process, Ended, Job, JobOptions};
use c600_shell_host::panels::layout::{EncodedInk, EncodedRadius, Viewport};
use c600_shell_host::panels::pick::{
    hit_test, resolve_selection, HitCandidate, HitResult, PickStamp, PixelPoint, SelectionOutcome, SelectionTarget,
};
use c600_shell_host::panels::pose_input::{
    collect_poses, model_identity_digest, replay_word_steps, tree_rows, CancelPhase, PoseBudget, PoseInputRefusal,
    PoseTrace, PoseTreeAnswer, PoseTreeJobs, PoseTreeRequest, TreeData, TreeFactor, ALGORITHM_VERSION,
    MAX_DISTINCT_POSES, MAX_PREFIXES,
};
use c600_shell_host::panels::publication::{
    reconstruct_from_publication, DrawnCoverage, SourceOrigin, ViewPublication,
};
use c600_shell_host::panels::record::{
    chart_token_table, decode, decode_canonical, resolve_columns, validate, ExactNumber, ObjectKind, ResolvedLink,
    RowStatus, SubjectBounds, ViewLayout,
};
use c600_shell_host::results::{M6H_JOB_RESEARCH, M6H_JOB_VIEW};
use c600_shell_host::VIEW_LIMITS;

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..")
}

struct Setup {
    ctx: Arc<Context>,
    menu_ia: Arc<Menu>,
    display_ctx: DisplayContext,
    display_base: RevisionRef,
}

fn setup() -> &'static Setup {
    static SETUP: OnceLock<Setup> = OnceLock::new();
    SETUP.get_or_init(|| {
        let assets = repo().join("assets");
        let ctx = Arc::new(Context::load(&assets).expect("jumbling model loads"));
        let bytes = std::fs::read(repo().join("research/jumbling/fixtures/wj-I_a.json")).expect("wj-I_a.json");
        let doc = json::parse(&bytes).expect("json");
        let menu_ia = Arc::new(Menu::from_record(&ctx, doc.get("menu").expect("menu")).expect("I_a menu"));
        let geometry = GeometryInput::load(&assets).expect("shipped geometry");
        let kernel = Kernel::load(&assets).expect("shipped kernel");
        let display_base = full_revision(&geometry.identity, 1, &kernel.solved());
        let mut display_ctx = fixture_context(&geometry, LimitProfile::uniform("pose-test/1", 1 << 30));
        display_ctx.tokens = chart_token_table();
        Setup { ctx, menu_ia, display_ctx, display_base }
    })
}

fn ia_twist(s: &Setup, cap: usize, item: usize) -> Twist {
    s.menu_ia.for_cap(&s.ctx, cap).expect("cap twists")[item].clone()
}

fn first_piece_in_cap(ctx: &Context, cap: usize) -> usize {
    (0..NP).find(|&p| ctx.model.in_sig(p, cap)).expect("cap holds pieces")
}

/// Shared progress-checked one-piece 256-pose witness generator (V1C-14).
fn witness_one_piece_word(s: &Setup, target_distinct: usize) -> (usize, Vec<Twist>) {
    let solved = State::new(Some(s.menu_ia.clone()));
    let piece0 = (0..NP).find(|&p| s.ctx.model.signature(p).len() >= 4).expect("multi-cap piece");
    let home_sig = s.ctx.model.signature(piece0);
    let mut probe = solved;
    let mut seen_k: HashSet<u16> = HashSet::from([0u16]);
    let mut stream_word: Vec<Twist> = Vec::new();
    let mut cap_cursor = 0usize;
    while seen_k.len() < target_distinct {
        let cur_k = probe.pose_of(piece0).kidx().expect("retained pose");
        let perm = &s.ctx.kplus.perms[cur_k as usize];
        let mut advanced = false;
        for step in 0..home_sig.len() {
            let cap = perm[home_sig[(cap_cursor + step) % home_sig.len()] as usize] as usize;
            let tws = s.menu_ia.for_cap(&s.ctx, cap).unwrap();
            for tw in tws.iter().filter(|t| t.kidx.is_some() && *t.matrix != identity4()) {
                let next_k = s.ctx.kplus.compose(tw.kidx.unwrap(), cur_k);
                if seen_k.insert(next_k) {
                    assert_eq!(probe.apply(&s.ctx, tw, None, &[]).unwrap().status, Status::Admissible);
                    stream_word.push(tw.clone());
                    cap_cursor = cap_cursor + step + 1;
                    advanced = true;
                    break;
                }
            }
            if advanced {
                break;
            }
        }
        assert!(advanced, "witness generator must make progress on every step");
    }
    (piece0, stream_word)
}

/// Shared census scramble loader (`ia-k100-s7102.json`: 277 real twists).
fn load_census_word(s: &Setup) -> (Vec<Twist>, usize) {
    let bytes =
        std::fs::read(repo().join("research/jumbling/restoration/11-scramble-census/runs/round1/ia-k100-s7102.json"))
            .expect("ia-k100-s7102.json");
    let doc = json::parse(&bytes).expect("json");
    let history = doc.get("history").and_then(Value::as_array).expect("history");
    let moves = doc.get("moves").and_then(Value::as_array).expect("moves");
    let word: Vec<Twist> = history
        .iter()
        .chain(moves.iter())
        .map(|entry| {
            let pair = entry.as_array().expect("[cap, item]");
            ia_twist(s, pair[0].as_i64().unwrap() as usize, pair[1].as_i64().unwrap() as usize)
        })
        .collect();
    (word, history.len())
}

/// Independent splitting oracle: exact weighted distance between two rows in a preorder tree (`p < c`).
fn drawn_tree_distance(rows: &[u64], edges: &[[usize; 2]], a: usize, b: usize) -> Option<u64> {
    let n = rows.len();
    if a >= n || b >= n {
        return None;
    }
    let mut parent = vec![None; n];
    for &[p, c] in edges {
        if p >= c || c >= n || parent[c].is_some() {
            return None;
        }
        parent[c] = Some(p);
    }
    let mut dist_from_a = HashMap::new();
    let (mut cur, mut acc) = (a, 0u64);
    loop {
        dist_from_a.insert(cur, acc);
        match parent[cur] {
            Some(p) => {
                acc = acc.checked_add(rows[cur].checked_sub(rows[p])?)?;
                cur = p;
            }
            None => break,
        }
    }
    let (mut cur, mut acc) = (b, 0u64);
    loop {
        if let Some(&da) = dist_from_a.get(&cur) {
            return da.checked_add(acc);
        }
        match parent[cur] {
            Some(p) => {
                acc = acc.checked_add(rows[cur].checked_sub(rows[p])?)?;
                cur = p;
            }
            None => return None,
        }
    }
}

/// Round-trips a `TreeData` through Part A (`decode`, `validate`, `resolve_columns`, `decode_canonical`, `fit`,
/// `TreeData::publish`, `run_record_for`, `reconstruct_from_publication`) (Rules 4, 6).
fn assert_part_a_roundtrip(s: &Setup, tree: &TreeData) {
    let tokens = chart_token_table();
    let vp = Viewport::new(800, 600, 30).unwrap();
    let origin = SourceOrigin::missing(sha256_hex(b"pose-tree-view"), "pose tree test").unwrap();
    let (rows, edges, coverage) = tree.drawing();

    if coverage.complete {
        let rec_val = tree.height_record_value().expect("complete tree yields height_record_value");
        let raw = decode(&rec_val).expect("Part A decode");
        let raw_canon = decode_canonical(raw.canonical_bytes()).expect("Part A decode_canonical");
        assert_eq!(raw.record_digest(), raw_canon.record_digest());
        let resolved = resolve_columns(&validate(raw, &SubjectBounds::default(), &tokens).unwrap()).unwrap();
        assert_eq!(resolved.layout(), ViewLayout::Xy);
        assert_eq!(resolved.kind(), ObjectKind::Piece);
        assert_eq!(resolved.rows().len(), rows.len());
        assert_eq!(resolved.edges(), edges);
        for (row, trow) in resolved.rows().iter().zip(rows) {
            assert_eq!(row.x(), Some(&ExactNumber::from_i64(trow.x as i64)));
            assert_eq!(row.y(), Some(&ExactNumber::from_i64(trow.h as i64)));
            assert_eq!(row.value(), Some(&ExactNumber::from_i64(trow.h as i64)));
            assert_eq!(row.size(), Some(&ExactNumber::from_i64(trow.visits as i64)));
            assert_eq!(row.label(), Some(trow.name.as_str()));
            assert_eq!(row.link(), (!trow.is_synthetic()).then_some(ResolvedLink::Piece(tree.piece() as u32)));
        }
        let (pub_view, run_rec) =
            tree.publish(ViewId(1), &s.display_base, &s.display_ctx, vp, &origin, false).expect("publish complete");
        assert_eq!(run_rec.get("record_digest").and_then(Value::as_str), Some(pub_view.record_digest()));
        assert_eq!(
            run_rec.get("publication_digest").and_then(Value::as_str),
            Some(pub_view.validated().digest.as_str())
        );
        let rebuilt = reconstruct_from_publication(pub_view.drawing().0, &s.display_ctx).unwrap();
        assert_eq!(rebuilt.validated().digest, pub_view.validated().digest);
        assert_published_whole(s, tree, &pub_view);
    } else {
        assert!(matches!(tree.height_record_value(), Err(PoseInputRefusal::IncompleteCoverage { .. })));
        let partial_val = tree.partial_height_record_value().expect("partial_height_record_value");
        let raw = decode(&partial_val).expect("Part A decode partial");
        let raw_canon = decode_canonical(raw.canonical_bytes()).expect("Part A decode_canonical partial");
        assert_eq!(raw.record_digest(), raw_canon.record_digest());
        assert_eq!(raw.selectors().status, "status");
        let resolved = resolve_columns(&validate(raw, &SubjectBounds::default(), &tokens).unwrap()).unwrap();
        assert_eq!(resolved.rows().len(), rows.len() + 1, "incomplete frontier row appended");
        let frontier = resolved.rows().last().unwrap();
        assert_eq!(frontier.status(), Some(RowStatus::Incomplete));
        assert_eq!(frontier.value(), None);
        assert_eq!(frontier.size(), None);
        assert_eq!(frontier.link(), None);
        assert!(frontier.label().unwrap().starts_with("incomplete_step_"));
        let (pub_view, run_rec) =
            tree.publish(ViewId(1), &s.display_base, &s.display_ctx, vp, &origin, true).expect("publish partial");
        assert_eq!(run_rec.get("record_digest").and_then(Value::as_str), Some(pub_view.record_digest()));
        let rebuilt = reconstruct_from_publication(pub_view.drawing().0, &s.display_ctx).unwrap();
        assert_eq!(rebuilt.validated().digest, pub_view.validated().digest);
        assert_published_whole(s, tree, &pub_view);
    }
}

fn assert_tree_invariants(s: &Setup, trace: &PoseTrace, tree: &TreeData) {
    let ctx = &s.ctx;
    let tables = observe::tables(ctx).expect("tables");
    let (rows, edges, coverage) = tree.drawing();
    let costs = tree.costs();
    assert_eq!(tree.algorithm_version(), ALGORITHM_VERSION);
    assert_eq!(tree.piece(), trace.piece());
    assert_eq!(tree.model_id(), trace.model_id());
    assert_eq!(tree.menu(), trace.menu());
    assert_eq!(tree.start_digest(), trace.start_digest());
    assert_eq!(tree.end_digest(), trace.end_digest());
    assert_eq!(tree.word_digest(), trace.word_digest());
    assert_eq!(tree.admitted_word_digest(), trace.admitted_word_digest());
    assert_eq!(tree.visit_sequence(), trace.visit_sequence());
    assert_eq!(coverage, trace.coverage());
    assert_eq!(rows.len(), costs.rows_emitted);
    assert_eq!(edges.len(), costs.edges_emitted);
    assert_eq!(edges.len() + 1, rows.len(), "a rooted tree has |V| - 1 edges");
    assert_eq!(rows[0].h, 0, "root row must sit at height 0");

    let n_rows = rows.len();
    let mut children: Vec<Vec<usize>> = vec![Vec::new(); n_rows];
    let mut has_parent = vec![false; n_rows];
    for &[p, c] in edges {
        assert!(p < c && c < n_rows, "edge [{p}, {c}] violates pre-order");
        assert!(!has_parent[c], "row {c} has multiple parents");
        assert!(rows[p].h <= rows[c].h, "edge [{p}, {c}] decreases height");
        has_parent[c] = true;
        children[p].push(c);
    }
    assert!(!has_parent[0]);
    assert!(has_parent[1..].iter().all(|&b| b));

    let mut pose_row: BTreeMap<usize, usize> = BTreeMap::new();
    for (idx, row) in rows.iter().enumerate() {
        if row.is_synthetic() {
            assert!(row.pose_index.is_none() && row.pose_digest.is_none() && row.piece.is_empty());
            assert_eq!(row.visits, 0);
            if idx > 0 {
                assert!(children[idx].len() >= 2);
            }
        } else {
            let pidx = row.pose_index.unwrap();
            assert!(pose_row.insert(pidx, idx).is_none());
            assert_eq!(row.piece, vec![trace.piece() as u32]);
            assert_eq!(row.visits, trace.poses()[pidx].visits.len() as u64);
            assert_eq!(row.pose_digest.as_deref(), Some(trace.poses()[pidx].digest.as_str()));
            let (dl, dr) = tables.tree_distances(&trace.poses()[pidx].matrix).unwrap();
            let expected_h = match tree.factor() {
                TreeFactor::Left => dl,
                TreeFactor::Right => dr,
            };
            assert_eq!(row.h, expected_h as u64);
        }
    }
    assert_eq!(pose_row.len(), trace.poses().len());

    let row_heights: Vec<u64> = rows.iter().map(|r| r.h).collect();
    let transposes: Vec<Mat4> = trace.poses().iter().map(|p| transpose(&p.matrix)).collect();
    for i in 0..trace.poses().len() {
        let ri = pose_row[&i];
        assert_eq!(drawn_tree_distance(&row_heights, edges, ri, ri), Some(0));
        for j in (i + 1)..trace.poses().len() {
            let rj = pose_row[&j];
            let rel = matmul(&transposes[i], &trace.poses()[j].matrix);
            let (dl, dr) = tables.tree_distances(&rel).unwrap();
            let exact_d = match tree.factor() {
                TreeFactor::Left => dl,
                TreeFactor::Right => dr,
            } as u64;
            let drawn_d = drawn_tree_distance(&row_heights, edges, ri, rj).unwrap();
            assert_eq!(drawn_d, exact_d);
            if exact_d == 0 {
                assert_eq!(rows[ri].vertex_id, rows[rj].vertex_id);
                assert_ne!(ri, rj);
            } else {
                assert_ne!(rows[ri].vertex_id, rows[rj].vertex_id);
            }
        }
    }

    fn check_subtree(
        u: usize,
        rows: &[c600_shell_host::panels::pose_input::TreeRow],
        children: &[Vec<usize>],
        leaves_x: &mut Vec<u64>,
    ) -> (String, u64, u64) {
        if children[u].is_empty() {
            let x = rows[u].x;
            leaves_x.push(x);
            return (rows[u].pose_digest.clone().expect("leaf pose"), x, x);
        }
        let mut child_digests = Vec::with_capacity(children[u].len());
        let (mut min_x, mut max_x) = (u64::MAX, 0u64);
        for &c in &children[u] {
            let (cdig, cmin, cmax) = check_subtree(c, rows, children, leaves_x);
            child_digests.push(cdig);
            min_x = min_x.min(cmin);
            max_x = max_x.max(cmax);
        }
        for pair in child_digests.windows(2) {
            assert!(pair[0] < pair[1]);
        }
        assert_eq!((min_x + max_x) % 2, 0);
        assert_eq!(rows[u].x, (min_x + max_x) / 2);
        let mut least = rows[u].pose_digest.clone();
        for d in child_digests {
            if least.as_ref().is_none_or(|cur| d < *cur) {
                least = Some(d);
            }
        }
        (least.unwrap(), min_x, max_x)
    }

    let mut leaves_x = Vec::new();
    check_subtree(0, rows, &children, &mut leaves_x);
    let expected_leaves_x: Vec<u64> = (0..leaves_x.len() as u64).map(|k| 2 * k).collect();
    assert_eq!(leaves_x, expected_leaves_x);
    assert_part_a_roundtrip(s, tree);
}

#[test]
fn real_state_solved() {
    let s = setup();
    let solved = State::new(Some(s.menu_ia.clone()));
    let trace = collect_poses(&s.ctx, 0, &[], &solved, PoseBudget::unlimited()).unwrap();
    assert_eq!(trace.poses().len(), 1);
    assert_eq!(trace.visit_sequence(), &[0]);
    assert_eq!(trace.start_digest(), trace.end_digest());
    for factor in [TreeFactor::Left, TreeFactor::Right] {
        let tree = tree_rows(&s.ctx, &trace, factor, PoseBudget::unlimited()).unwrap();
        assert_tree_invariants(s, &trace, &tree);
        let (rows, edges, _) = tree.drawing();
        assert_eq!((rows.len(), edges.len()), (1, 0));
        assert_eq!((rows[0].h, rows[0].x, rows[0].visits), (0, 0, 1));
    }
}

#[test]
fn real_state_one_admitted_twist() {
    let s = setup();
    let solved = State::new(Some(s.menu_ia.clone()));
    let cap0 = s.menu_ia.for_cap(&s.ctx, 0).unwrap();
    let j1 = (0..cap0.len()).find(|&i| cap0[i].kidx.is_none()).unwrap();
    let piece = first_piece_in_cap(&s.ctx, 0);
    let trace = collect_poses(&s.ctx, piece, &[cap0[j1].clone()], &solved, PoseBudget::unlimited()).unwrap();
    assert_ne!(trace.start_digest(), trace.end_digest());

    let left = tree_rows(&s.ctx, &trace, TreeFactor::Left, PoseBudget::unlimited()).unwrap();
    assert_tree_invariants(s, &trace, &left);
    let (lrows, ledges, _) = left.drawing();
    assert_eq!((lrows.len(), ledges), (2, &[[0, 1]][..]));

    let right = tree_rows(&s.ctx, &trace, TreeFactor::Right, PoseBudget::unlimited()).unwrap();
    assert_tree_invariants(s, &trace, &right);
    let (rrows, _, _) = right.drawing();
    assert_eq!(rrows.len(), 3);
    assert!(rrows[0].is_synthetic());
    assert_eq!(rrows[1].vertex_id, rrows[2].vertex_id);
}

#[test]
fn real_state_height_two_and_back_with_branching() {
    let s = setup();
    let tables = observe::tables(&s.ctx).unwrap();
    let solved = State::new(Some(s.menu_ia.clone()));
    let cap0 = s.menu_ia.for_cap(&s.ctx, 0).unwrap();
    let jumble: Vec<usize> = (0..cap0.len()).filter(|&i| cap0[i].kidx.is_none()).collect();
    let j1 = jumble[0];
    let (_, _, b1, _) = tables.tree_facts(&cap0[j1].matrix).unwrap();
    let j2 = *jumble
        .iter()
        .find(|&&k| {
            let (dk, _, bk, _) = tables.tree_facts(&cap0[k].matrix).unwrap();
            let (d12, _) = tables.tree_distances(&matmul(&transpose(&cap0[j1].matrix), &cap0[k].matrix)).unwrap();
            dk == 2 && bk == b1 && d12 == 2
        })
        .unwrap();
    let inv =
        |idx: usize| (0..cap0.len()).find(|&k| matmul(&cap0[k].matrix, &cap0[idx].matrix) == identity4()).unwrap();
    let (j1_inv, j2_inv) = (inv(j1), inv(j2));
    let piece = first_piece_in_cap(&s.ctx, 0);

    let fork_word = vec![cap0[j1].clone(), cap0[j1_inv].clone(), cap0[j2].clone(), cap0[j2_inv].clone()];
    let fork_trace = collect_poses(&s.ctx, piece, &fork_word, &solved, PoseBudget::unlimited()).unwrap();
    let fork_tree = tree_rows(&s.ctx, &fork_trace, TreeFactor::Left, PoseBudget::unlimited()).unwrap();
    assert_tree_invariants(s, &fork_trace, &fork_tree);
    let (frows, fedges, _) = fork_tree.drawing();
    assert_eq!((frows.len(), fedges), (4, &[[0, 1], [1, 2], [1, 3]][..]));
    assert!(frows[1].is_synthetic());

    // Swapping branch visit order keeps identical drawing bytes while changing word/run provenance.
    let alt_word = vec![cap0[j2].clone(), cap0[j2_inv].clone(), cap0[j1].clone(), cap0[j1_inv].clone()];
    let alt_trace = collect_poses(&s.ctx, piece, &alt_word, &solved, PoseBudget::unlimited()).unwrap();
    let alt_tree = tree_rows(&s.ctx, &alt_trace, TreeFactor::Left, PoseBudget::unlimited()).unwrap();
    assert_tree_invariants(s, &alt_trace, &alt_tree);
    assert_eq!(
        decode(&fork_tree.height_record_value().unwrap()).unwrap().canonical_bytes(),
        decode(&alt_tree.height_record_value().unwrap()).unwrap().canonical_bytes()
    );
    assert_ne!(fork_tree.word_digest(), alt_tree.word_digest());
    let vp = Viewport::new(800, 600, 30).unwrap();
    let origin = SourceOrigin::missing(sha256_hex(b"fork"), "test").unwrap();
    let (_, fork_rec) = fork_tree.publish(ViewId(1), &s.display_base, &s.display_ctx, vp, &origin, false).unwrap();
    let (_, alt_rec) = alt_tree.publish(ViewId(1), &s.display_base, &s.display_ctx, vp, &origin, false).unwrap();
    assert_ne!(fork_rec.canonical(), alt_rec.canonical());

    let free_solved = State::new(None);
    let free_trace = collect_poses(&s.ctx, piece, &fork_word, &free_solved, PoseBudget::unlimited()).unwrap();
    let free_tree = tree_rows(&s.ctx, &free_trace, TreeFactor::Left, PoseBudget::unlimited()).unwrap();
    assert!(free_tree.menu().is_none());
    assert!(fork_tree.menu().is_some());
    let (_, free_rec) = free_tree.publish(ViewId(1), &s.display_base, &s.display_ctx, vp, &origin, false).unwrap();
    assert_ne!(fork_rec.canonical(), free_rec.canonical());
}

#[test]
fn short_one_piece_witness_with_deeper_ancestry_below_last_step() {
    let s = setup();
    let tables = observe::tables(&s.ctx).unwrap();
    let n0 = &s.ctx.model.poles[0];
    let piece = first_piece_in_cap(&s.ctx, 0);
    let q5_zphi = |x: i64, y: i64| Q5::of(2 * x + y, y, 2);
    let (mut ax, mut ay, bx, by) = (1i64, 1i64, 2i64, 1i64);
    for m in 2..6u32 {
        let rx = ax * ax + ay * ay + bx * bx + by * by + 1;
        let ry = 2 * ax * ay + ay * ay + 2 * bx * by + by * by;
        let bit = 1i64 << (m + 1);
        let (qx, qy) = ((rx / bit) & 1, (ry / bit) & 1);
        ax += (qy & 1) << m;
        ay += ((qx ^ qy) & 1) << m;
    }
    let mut cands = Vec::new();
    for &(dax, day) in &[(0i64, 0i64), (4, 0), (0, 4), (4, 4), (8, 0), (0, 8), (8, 8)] {
        for &(cx, cy) in &[(0i64, 0i64), (2, 0), (0, 2), (2, 2), (4, 0), (0, 4), (4, 4), (4, 2)] {
            let omega = [q5_zphi(ax + dax, ay + day), q5_zphi(bx, by), q5_zphi(cx, cy)];
            let m = cayley_matrix(n0, &omega, &s.ctx.model.nn);
            let (dl, _, bl, _) = tables.tree_facts(&m).unwrap();
            if dl >= 3 {
                cands.push((Twist::new(&s.ctx, 0, m).unwrap(), dl, bl));
            }
        }
    }
    let mut witness = None;
    'outer: for i in 0..cands.len() {
        let (ref tw1, h1, b1) = cands[i];
        for (tw2, h2, b2) in &cands[i + 1..] {
            if *h2 != h1 || *b2 != b1 {
                continue;
            }
            let (d12, _) = tables.tree_distances(&matmul(&transpose(&tw1.matrix), &tw2.matrix)).unwrap();
            let lca = (h1 + *h2 - d12) / 2;
            if lca >= 1 && lca < h1 - 1 {
                let tw1_inv = Twist::new(&s.ctx, 0, transpose(&tw1.matrix)).unwrap();
                witness = Some((vec![tw1.clone(), tw1_inv, tw2.clone()], h1 as u64, lca as u64));
                break 'outer;
            }
        }
    }
    let (word, h, lca) = witness.expect("3-twist deeper-ancestry witness");
    let trace = collect_poses(&s.ctx, piece, &word, &State::new(None), PoseBudget::unlimited()).unwrap();
    let tree = tree_rows(&s.ctx, &trace, TreeFactor::Left, PoseBudget::unlimited()).unwrap();
    assert_tree_invariants(s, &trace, &tree);
    let (rows, _, _) = tree.drawing();
    assert_eq!(rows.len(), 4);
    assert!(rows[1].is_synthetic() && rows[1].h == lca && lca >= 1 && lca < h - 1);
    assert_eq!((rows[2].h, rows[3].h), (h, h));
}

#[test]
fn ej_starts_7301_and_7303_non_solved_collection() {
    let s = setup();
    let tables = observe::tables(&s.ctx).unwrap();
    let id_twist = s.menu_ia.for_cap(&s.ctx, 0).unwrap()[0].clone();

    for (fixture_name, expect_off, expect_h2, expect_h4, expect_h6, target_h) in [
        ("ej-7301.json", 122_499usize, 121_744i64, 755i64, 0i64, 4i64),
        ("ej-7303.json", 120_259usize, 119_983i64, 189i64, 87i64, 6i64),
    ] {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/views").join(fixture_name);
        let doc = json::parse(&std::fs::read(&path).unwrap()).unwrap();
        let hist = doc.get("history").and_then(Value::as_array).unwrap();
        assert_eq!(hist.len(), 500);

        let mut st = State::new(Some(s.menu_ia.clone()));
        for (step, entry) in hist.iter().enumerate() {
            let pair = entry.as_array().unwrap();
            let tw = ia_twist(s, pair[0].as_i64().unwrap() as usize, pair[1].as_i64().unwrap() as usize);
            assert_eq!(st.apply(&s.ctx, &tw, None, &[]).unwrap().status, Status::Admissible, "{fixture_name} {step}");
        }
        assert_eq!(st.off_lattice_count(), expect_off);
        let heights = observe::heights(&s.ctx, &st).unwrap();
        let hc = heights.get("height_counts").unwrap();
        assert_eq!(hc.get("n_2").and_then(Value::as_i64), Some(expect_h2));
        assert_eq!(hc.get("n_4").and_then(Value::as_i64), Some(expect_h4));
        assert_eq!(hc.get("n_6").and_then(Value::as_i64), Some(expect_h6));

        let high_piece = (0..NP)
            .find(|&p| tables.tree_distances(st.pose_matrix(&s.ctx, st.pose_ids()[p])).unwrap().0 == target_h)
            .unwrap();
        let start_pose_digest =
            sha256_hex(matrix_compact(st.pose_matrix(&s.ctx, st.pose_ids()[high_piece])).as_bytes());
        let expected_start_digest = st.digest(&s.ctx);

        let mut short_word = vec![id_twist.clone()];
        for c in 0..c600_jumble::model::POLES {
            let cl = st.classify(&s.ctx, c, true, true, None).unwrap();
            if cl.status() == Status::Admissible
                && cl.inside.as_ref().is_some_and(|ins| ins.binary_search(&(high_piece as u32)).is_ok())
            {
                if let Some(tw) = s.menu_ia.for_cap(&s.ctx, c).unwrap().iter().find(|t| t.kidx.is_none()) {
                    short_word.push(tw.clone());
                    break;
                }
            }
        }
        let trace = collect_poses(&s.ctx, high_piece, &short_word, &st, PoseBudget::unlimited()).unwrap();
        assert_eq!(trace.start_digest(), expected_start_digest);
        assert_eq!(trace.poses()[0].digest, start_pose_digest);

        let tree = tree_rows(&s.ctx, &trace, TreeFactor::Left, PoseBudget::unlimited()).unwrap();
        assert_tree_invariants(s, &trace, &tree);
        let (rows, _, _) = tree.drawing();
        assert!(rows[0].is_synthetic() && rows[0].h == 0 && rows[0].visits == 0 && rows[0].piece.is_empty());
        assert!(rows
            .iter()
            .any(|r| r.h == target_h as u64 && r.pose_digest.as_deref() == Some(start_pose_digest.as_str())));
    }
}

#[test]
fn real_state_census_scramble_reaching_height_four() {
    let s = setup();
    let tables = observe::tables(&s.ctx).unwrap();
    let (word, hist_len) = load_census_word(s);
    assert_eq!(word.len(), 277);
    let solved = State::new(Some(s.menu_ia.clone()));
    let mut st = solved.clone();
    for twist in &word[..hist_len] {
        assert_eq!(st.apply(&s.ctx, twist, None, &[]).unwrap().status, Status::Admissible);
    }
    let piece =
        (0..NP).find(|&p| tables.tree_distances(st.pose_matrix(&s.ctx, st.pose_ids()[p])).unwrap().0 == 4).unwrap();
    let trace = collect_poses(&s.ctx, piece, &word, &solved, PoseBudget::unlimited()).unwrap();
    assert!(trace.coverage().complete && trace.coverage().admitted_steps == 277);
    for factor in [TreeFactor::Left, TreeFactor::Right] {
        let tree = tree_rows(&s.ctx, &trace, factor, PoseBudget::unlimited()).unwrap();
        assert_tree_invariants(s, &trace, &tree);
        if factor == TreeFactor::Left {
            assert!(tree.drawing().0.iter().map(|r| r.h).max().unwrap_or(0) >= 4);
        }
    }
}

#[test]
fn both_factors_on_ib_and_s4_fixtures() {
    let s = setup();
    for (file, steps, want_left_pos, want_right_pos) in [
        ("research/jumbling/fixtures/wj-I_b.json", 40usize, false, true),
        ("research/jumbling/fixtures/wj-S4.json", 60usize, true, true),
    ] {
        let doc = json::parse(&std::fs::read(repo().join(file)).unwrap()).unwrap();
        let menu = Arc::new(Menu::from_record(&s.ctx, doc.get("menu").unwrap()).unwrap());
        let recs = doc.get("journal").and_then(|j| j.get("records")).and_then(Value::as_array).unwrap();
        let word: Vec<Twist> = recs.iter().take(steps).map(|r| Twist::from_record(&s.ctx, r).unwrap()).collect();
        let solved = State::new(Some(menu));
        let mut st = solved.clone();
        for tw in &word {
            assert_eq!(st.apply(&s.ctx, tw, None, &[]).unwrap().status, Status::Admissible);
        }
        let tables = observe::tables(&s.ctx).unwrap();
        let piece = (0..NP)
            .find(|&p| {
                let (dl, dr) = tables.tree_distances(st.pose_matrix(&s.ctx, st.pose_ids()[p])).unwrap();
                (!want_left_pos || dl > 0) && (!want_right_pos || dr > 0)
            })
            .unwrap();
        let trace = collect_poses(&s.ctx, piece, &word, &solved, PoseBudget::unlimited()).unwrap();
        let left = tree_rows(&s.ctx, &trace, TreeFactor::Left, PoseBudget::unlimited()).unwrap();
        let right = tree_rows(&s.ctx, &trace, TreeFactor::Right, PoseBudget::unlimited()).unwrap();
        assert_tree_invariants(s, &trace, &left);
        assert_tree_invariants(s, &trace, &right);
        if want_left_pos {
            assert!(left.drawing().0.iter().any(|r| r.h > 0));
        }
        if want_right_pos {
            assert!(right.drawing().0.iter().any(|r| r.h > 0));
        }
    }
}

#[test]
fn coincident_poses_and_pose_order_invariance() {
    let s = setup();
    let solved = State::new(Some(s.menu_ia.clone()));
    let cap0 = s.menu_ia.for_cap(&s.ctx, 0).unwrap();
    let retained = (1..cap0.len()).find(|&i| cap0[i].kidx.is_some() && *cap0[i].matrix != identity4()).unwrap();
    let retained_inv =
        (0..cap0.len()).find(|&k| matmul(&cap0[k].matrix, &cap0[retained].matrix) == identity4()).unwrap();
    let j1 = (0..cap0.len()).find(|&i| cap0[i].kidx.is_none()).unwrap();
    let j1_inv = (0..cap0.len()).find(|&k| matmul(&cap0[k].matrix, &cap0[j1].matrix) == identity4()).unwrap();
    let piece = first_piece_in_cap(&s.ctx, 0);

    let word1 = vec![cap0[j1].clone(), cap0[j1_inv].clone(), cap0[retained].clone(), cap0[j1].clone()];
    let trace1 = collect_poses(&s.ctx, piece, &word1, &solved, PoseBudget::unlimited()).unwrap();
    assert_eq!(trace1.poses().len(), 4);
    let tree1 = tree_rows(&s.ctx, &trace1, TreeFactor::Left, PoseBudget::unlimited()).unwrap();
    assert_tree_invariants(s, &trace1, &tree1);
    let (rows1, edges1, _) = tree1.drawing();
    let by_h0: Vec<_> = rows1.iter().filter(|r| !r.is_synthetic() && r.h == 0).collect();
    let by_h2: Vec<_> = rows1.iter().filter(|r| !r.is_synthetic() && r.h == 2).collect();
    assert_eq!((by_h0.len(), by_h2.len()), (2, 2));
    assert_eq!(by_h0[0].vertex_id, by_h0[1].vertex_id);
    assert_eq!(by_h2[0].vertex_id, by_h2[1].vertex_id);
    assert_ne!(by_h0[0].vertex_id, by_h2[0].vertex_id);
    assert!(by_h0[0].pose_digest < by_h0[1].pose_digest && by_h2[0].pose_digest < by_h2[1].pose_digest);

    // Genuine replay visiting the same 4 poses in a different discovery order produces identical tree structure/order!
    let word2 = vec![
        cap0[retained].clone(),
        cap0[j1].clone(),
        cap0[j1_inv].clone(),
        cap0[retained_inv].clone(),
        cap0[j1].clone(),
    ];
    let trace2 = collect_poses(&s.ctx, piece, &word2, &solved, PoseBudget::unlimited()).unwrap();
    assert_eq!(trace2.poses().len(), 4);
    assert_ne!(trace1.poses()[1].digest, trace2.poses()[1].digest, "different discovery order");
    let tree2 = tree_rows(&s.ctx, &trace2, TreeFactor::Left, PoseBudget::unlimited()).unwrap();
    assert_tree_invariants(s, &trace2, &tree2);
    let (rows2, edges2, _) = tree2.drawing();
    assert_eq!(edges1, edges2);
    assert_eq!(
        rows1.iter().map(|r| (&r.name, r.h, r.x, r.vertex_id)).collect::<Vec<_>>(),
        rows2.iter().map(|r| (&r.name, r.h, r.x, r.vertex_id)).collect::<Vec<_>>()
    );
}

#[test]
fn refused_prefix_stops_early_and_never_matches_completed_word() {
    let s = setup();
    let solved = State::new(Some(s.menu_ia.clone()));
    let cap0 = s.menu_ia.for_cap(&s.ctx, 0).unwrap();
    let j1 = (0..cap0.len()).find(|&i| cap0[i].kidx.is_none()).unwrap();
    let piece = first_piece_in_cap(&s.ctx, 0);

    let mut after1 = solved.clone();
    assert_eq!(after1.apply(&s.ctx, &cap0[j1], None, &[]).unwrap().status, Status::Admissible);
    let grips: Vec<usize> = (0..c600_jumble::model::POLES).collect();
    let blocked_cap =
        after1.survey(&s.ctx, &grips, None).unwrap().iter().position(|&st| st == Status::Blocked).unwrap();
    let blocked_twist = ia_twist(s, blocked_cap, 1);

    let complete_trace = collect_poses(&s.ctx, piece, &[cap0[j1].clone()], &solved, PoseBudget::unlimited()).unwrap();
    let refused_word = vec![cap0[j1].clone(), blocked_twist, cap0[j1].clone()];
    let refused_trace = collect_poses(&s.ctx, piece, &refused_word, &solved, PoseBudget::unlimited()).unwrap();

    assert!(complete_trace.coverage().complete && !refused_trace.coverage().complete);
    let stop = refused_trace.coverage().stopped_at.as_ref().unwrap();
    assert_eq!((stop.step_index, stop.grip, stop.status), (1, blocked_cap, Status::Blocked));

    let complete_tree = tree_rows(&s.ctx, &complete_trace, TreeFactor::Left, PoseBudget::unlimited()).unwrap();
    let refused_tree = tree_rows(&s.ctx, &refused_trace, TreeFactor::Left, PoseBudget::unlimited()).unwrap();
    assert_tree_invariants(s, &complete_trace, &complete_tree);
    assert_tree_invariants(s, &refused_trace, &refused_tree);

    let complete_args = complete_tree.draw_args();
    let refused_args = refused_tree.draw_args();
    assert_ne!(complete_args.coverage, refused_args.coverage);
    let (mut c_bytes, mut r_bytes) = (Vec::new(), Vec::new());
    c600_run::encode::encode(&complete_args.coverage_value, &mut c_bytes).unwrap();
    c600_run::encode::encode(&refused_args.coverage_value, &mut r_bytes).unwrap();
    assert_ne!(c_bytes, r_bytes);

    assert!(complete_tree.height_record_value().is_ok());
    assert!(matches!(
        refused_tree.height_record_value(),
        Err(PoseInputRefusal::IncompleteCoverage { word_len: 3, admitted_steps: 1, .. })
    ));
    let c_partial = decode(&complete_tree.partial_height_record_value().unwrap()).unwrap();
    let r_partial = decode(&refused_tree.partial_height_record_value().unwrap()).unwrap();
    assert_ne!(c_partial.record_digest(), r_partial.record_digest());

    // Off-menu twist in menu mode stops cleanly at step 0.
    let omega = [Q5::int(2), Q5::int(0), Q5::int(0)];
    let off_menu = Twist::new(&s.ctx, 0, twist::cayley_matrix(&s.ctx.model.poles[0], &omega, &s.ctx.model.nn)).unwrap();
    let off_trace = collect_poses(&s.ctx, piece, &[off_menu], &solved, PoseBudget::unlimited()).unwrap();
    assert!(!off_trace.coverage().complete && off_trace.coverage().admitted_steps == 0);
    assert_eq!(off_trace.coverage().stopped_at.as_ref().unwrap().status, Status::Invalid);
    let off_tree = tree_rows(&s.ctx, &off_trace, TreeFactor::Left, PoseBudget::unlimited()).unwrap();
    assert_tree_invariants(s, &off_trace, &off_tree);
}

#[test]
fn unchecked_twists_are_validated_lazily_on_reach() {
    let s = setup();
    let menu_solved = State::new(Some(s.menu_ia.clone()));
    let free_solved = State::new(None);
    let cap0 = s.menu_ia.for_cap(&s.ctx, 0).unwrap();
    let j1 = (0..cap0.len()).find(|&i| cap0[i].kidx.is_none()).unwrap();
    let piece = first_piece_in_cap(&s.ctx, 0);

    let bad_grip = Twist { grip: 600, matrix: Arc::new(identity4()), kidx: Some(0) };
    assert!(matches!(
        collect_poses(&s.ctx, piece, &[bad_grip.clone()], &free_solved, PoseBudget::unlimited()),
        Err(PoseInputRefusal::InvalidTwist { step_index: 0, .. })
    ));
    assert!(matches!(
        collect_poses(&s.ctx, piece, &[bad_grip.clone()], &menu_solved, PoseBudget::unlimited()),
        Err(PoseInputRefusal::InvalidTwist { step_index: 0, .. })
    ));

    for bad in [
        Twist { grip: 0, matrix: Arc::new(identity4()), kidx: Some(7200) },
        Twist { grip: 0, matrix: Arc::new(identity4()), kidx: Some(1) },
        Twist { grip: 0, matrix: Arc::new(identity4()), kidx: None },
        Twist { grip: 0, matrix: cap0[j1].matrix.clone(), kidx: Some(0) },
    ] {
        assert!(matches!(
            collect_poses(&s.ctx, piece, &[bad], &free_solved, PoseBudget::unlimited()),
            Err(PoseInputRefusal::InvalidTwist { step_index: 0, .. })
        ));
    }

    let omega = [Q5::int(2), Q5::int(0), Q5::int(0)];
    let off_menu = Twist::new(&s.ctx, 0, cayley_matrix(&s.ctx.model.poles[0], &omega, &s.ctx.model.nn)).unwrap();
    let trace = collect_poses(&s.ctx, piece, &[off_menu, bad_grip], &menu_solved, PoseBudget::unlimited()).unwrap();
    assert!(!trace.coverage().complete && trace.coverage().admitted_steps == 0 && trace.word().len() == 2);
}

#[test]
fn drawn_tree_distance_rejects_cycles_and_allows_coincident_marks() {
    assert_eq!(drawn_tree_distance(&[0], &[[0, 0]], 0, 0), None);
    assert_eq!(drawn_tree_distance(&[0, 0], &[[0, 1], [1, 0]], 0, 1), None);
    assert_eq!(drawn_tree_distance(&[2, 0], &[[1, 0]], 0, 1), None);
    assert_eq!(drawn_tree_distance(&[0, 0, 0], &[[0, 1], [0, 2]], 1, 2), Some(0));
}

#[test]
fn cooperative_cancellation_and_host_job_slot() {
    let s = setup();
    let solved = State::new(Some(s.menu_ia.clone()));
    let cap0 = s.menu_ia.for_cap(&s.ctx, 0).unwrap();
    let jumble: Vec<usize> = (0..cap0.len()).filter(|&i| cap0[i].kidx.is_none()).collect();
    let j1 = jumble[0];
    let j1_inv = (0..cap0.len()).find(|&k| matmul(&cap0[k].matrix, &cap0[j1].matrix) == identity4()).unwrap();
    let j2 = *jumble.iter().find(|&&k| k != j1).unwrap();
    let piece = first_piece_in_cap(&s.ctx, 0);
    let word = vec![cap0[j1].clone(), cap0[j1_inv].clone(), cap0[j2].clone()];

    let flag = AtomicBool::new(true);
    assert!(matches!(
        collect_poses(&s.ctx, piece, &word, &solved, PoseBudget::with_cancel(&flag)),
        Err(PoseInputRefusal::Cancelled { phase: CancelPhase::CollectPrefixes, completed: 0 })
    ));
    assert!(matches!(
        collect_poses(
            &s.ctx,
            piece,
            &word,
            &solved,
            PoseBudget { eval_budget: None, cancel: None, cancel_after: Some(1) }
        ),
        Err(PoseInputRefusal::Cancelled { phase: CancelPhase::CollectPrefixes, completed: 1 })
    ));

    let trace = collect_poses(&s.ctx, piece, &word, &solved, PoseBudget::unlimited()).unwrap();
    assert!(matches!(
        tree_rows(
            &s.ctx,
            &trace,
            TreeFactor::Left,
            PoseBudget { eval_budget: None, cancel: None, cancel_after: Some(1) }
        ),
        Err(PoseInputRefusal::Cancelled { phase: CancelPhase::ObservePoses, completed: 1 })
    ));

    let tables = observe::tables(&s.ctx).unwrap();
    let (_, _, b1, _) = tables.tree_facts(&cap0[j1].matrix).unwrap();
    let j2_same = *jumble
        .iter()
        .find(|&&k| {
            let (dk, _, bk, _) = tables.tree_facts(&cap0[k].matrix).unwrap();
            let (d12, _) = tables.tree_distances(&matmul(&transpose(&cap0[j1].matrix), &cap0[k].matrix)).unwrap();
            dk == 2 && bk == b1 && d12 == 2
        })
        .unwrap();
    let sb_trace = collect_poses(
        &s.ctx,
        piece,
        &[cap0[j1].clone(), cap0[j1_inv].clone(), cap0[j2_same].clone()],
        &solved,
        PoseBudget::unlimited(),
    )
    .unwrap();
    let cutoff = sb_trace.poses().len() as u64;
    assert!(matches!(
        tree_rows(
            &s.ctx,
            &sb_trace,
            TreeFactor::Left,
            PoseBudget { eval_budget: None, cancel: None, cancel_after: Some(cutoff) }
        ),
        Err(PoseInputRefusal::Cancelled { phase: CancelPhase::PairwiseDistances, completed: 0 })
    ));

    let mut st1 = solved.clone();
    assert_eq!(st1.apply(&s.ctx, &cap0[j1], None, &[]).unwrap().status, Status::Admissible);
    let budgeted = collect_poses(
        &s.ctx,
        piece,
        &[ia_twist(s, 1, 1)],
        &st1,
        PoseBudget { eval_budget: Some(1), cancel: None, cancel_after: None },
    )
    .unwrap();
    assert_eq!(budgeted.coverage().stopped_at.as_ref().unwrap().status, Status::Uncertain);

    // Rule 7: PoseTreeJobs replaces waiting request, caps live jobs at <=2, and computes only the latest one's tree.
    let jobs = PoseTreeJobs::new(Arc::clone(&s.ctx), M6H_JOB_VIEW);
    let t0 = Instant::now();
    let first = PoseTreeRequest {
        piece: 0,
        word: vec![ia_twist(s, 0, 0); 2000].into(),
        start: solved.clone(),
        factor: TreeFactor::Left,
        eval_budget: None,
    };
    assert!(jobs.submit(71, first).unwrap().is_none());
    let second = PoseTreeRequest {
        piece,
        word: Arc::from(vec![cap0[j1].clone()]),
        start: solved,
        factor: TreeFactor::Left,
        eval_budget: None,
    };
    assert!(matches!(jobs.submit(72, second).unwrap(), Some(PoseTreeAnswer::Replaced { job: 71, by: 72 })));
    assert!(t0.elapsed() < Duration::from_millis(200));
    assert!(jobs.jobs().len() <= 2);
    let deadline = Instant::now() + Duration::from_secs(15);
    let mut got_e2 = false;
    while Instant::now() < deadline {
        if let Some(ans) = jobs.take_answer() {
            match ans {
                PoseTreeAnswer::Ready(done) => {
                    assert_eq!(done.job, 72);
                    assert_eq!(done.tree.drawing().0.len(), 2);
                    got_e2 = true;
                    break;
                }
                other => panic!("unexpected answer: {other:?}"),
            }
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(got_e2);
}

#[test]
fn bounds_and_invalid_inputs_return_typed_refusals() {
    let s = setup();
    let solved = State::new(Some(s.menu_ia.clone()));
    let id_twist = ia_twist(s, 0, 0);
    assert_eq!(
        collect_poses(&s.ctx, NP, &[], &solved, PoseBudget::unlimited()),
        Err(PoseInputRefusal::InvalidPiece { piece: NP, max: NP - 1 })
    );

    let ok_trace =
        collect_poses(&s.ctx, 0, &vec![id_twist.clone(); MAX_PREFIXES - 1], &solved, PoseBudget::unlimited()).unwrap();
    assert_eq!(ok_trace.coverage().visited_prefixes, MAX_PREFIXES);
    assert_eq!(
        collect_poses(&s.ctx, 0, &vec![id_twist; MAX_PREFIXES], &solved, PoseBudget::unlimited()),
        Err(PoseInputRefusal::PrefixLimitExceeded { limit: MAX_PREFIXES, requested_prefixes: MAX_PREFIXES + 1 })
    );

    let (piece0, stream_word) = witness_one_piece_word(s, MAX_DISTINCT_POSES + 1);
    assert_eq!(stream_word.len(), MAX_DISTINCT_POSES);
    let at_limit =
        collect_poses(&s.ctx, piece0, &stream_word[..MAX_DISTINCT_POSES - 1], &solved, PoseBudget::unlimited())
            .unwrap();
    assert_eq!(at_limit.poses().len(), MAX_DISTINCT_POSES);
    let tree_at_limit = tree_rows(&s.ctx, &at_limit, TreeFactor::Left, PoseBudget::unlimited()).unwrap();
    assert_eq!(tree_at_limit.costs().distinct_poses, MAX_DISTINCT_POSES);
    assert_part_a_roundtrip(s, &tree_at_limit);

    assert_eq!(
        collect_poses(&s.ctx, piece0, &stream_word, &solved, PoseBudget::unlimited()),
        Err(PoseInputRefusal::DistinctPoseLimitExceeded {
            limit: MAX_DISTINCT_POSES,
            prefix_index: MAX_DISTINCT_POSES,
            distinct_seen: MAX_DISTINCT_POSES + 1
        })
    );
}

/// V1C-03 (Rule 4): incomplete tree frontier is visible and pickable on the last complete pose, and typed
/// `(rows, edges, coverage)` arguments flow through a real `.6cs` script without dropping coverage.
#[test]
fn v1c_03_incomplete_tree_frontier_is_visible_and_pickable_at_last_complete_pose() {
    let s = setup();
    let solved = State::new(Some(s.menu_ia.clone()));
    let cap0 = s.menu_ia.for_cap(&s.ctx, 0).unwrap();
    let j1 = (0..cap0.len()).find(|&i| cap0[i].kidx.is_none()).unwrap();
    let piece = first_piece_in_cap(&s.ctx, 0);
    let mut after1 = solved.clone();
    assert_eq!(after1.apply(&s.ctx, &cap0[j1], None, &[]).unwrap().status, Status::Admissible);
    let grips: Vec<usize> = (0..c600_jumble::model::POLES).collect();
    let blocked_cap =
        after1.survey(&s.ctx, &grips, None).unwrap().iter().position(|&st| st == Status::Blocked).unwrap();
    let trace = collect_poses(
        &s.ctx,
        piece,
        &[cap0[j1].clone(), ia_twist(s, blocked_cap, 1)],
        &solved,
        PoseBudget::unlimited(),
    )
    .unwrap();
    let tree = tree_rows(&s.ctx, &trace, TreeFactor::Left, PoseBudget::unlimited()).unwrap();
    let (rows, _, cov) = tree.drawing();
    assert!(!cov.complete);

    let vp = Viewport::new(800, 600, 40).unwrap();
    let origin = SourceOrigin::missing(sha256_hex(b"v1c03"), "test").unwrap();
    let (pub_view, _) = tree.publish(ViewId(1), &s.display_base, &s.display_ctx, vp, &origin, true).unwrap();
    let frontier_idx = pub_view.layout().marks().len() - 1;
    let last_pose_id = *trace.visit_sequence().last().unwrap();
    let anchor_idx = rows.iter().position(|r| r.pose_index == Some(last_pose_id)).unwrap();
    assert_eq!(pub_view.layout().marks()[frontier_idx].position, pub_view.layout().marks()[anchor_idx].position);
    assert!(pub_view.layout().marks()[frontier_idx].position.is_some());
    assert_eq!(pub_view.layout().marks()[frontier_idx].encoding.ink, EncodedInk::Missing);
    assert_eq!(pub_view.layout().marks()[frontier_idx].encoding.radius, EncodedRadius::Missing);

    let binding = PickBinding {
        device_epoch: 1,
        surface: 1,
        surface_generation: 1,
        view: ViewId(1),
        view_generation: 1,
        publication_generation: 1,
        viewport: (800, 600),
        camera: 1,
        visibility: 1,
        interaction: 1,
        dependencies: pub_view.validated().dependencies.clone(),
    };
    let stamp = PickStamp::from_binding(&pub_view, &binding);
    let [fx, fy] = pub_view.layout().marks()[anchor_idx].position.unwrap();
    let pt = PixelPoint::from_px((fx * 800.0).round() as i64, (fy * 600.0).round() as i64);
    let HitResult::Hits(hits) = hit_test(&pub_view, &stamp, &stamp, &pt, &ExactNumber::from_i64(2)) else {
        panic!("expected hit at last complete pose");
    };
    let frontier_hit = hits.iter().find(|h| h.row == frontier_idx).expect("incomplete frontier must be pickable");
    let SelectionOutcome::Selected(sel) = resolve_selection(&pub_view, frontier_hit, &stamp, None) else {
        panic!("expected frontier selection");
    };
    assert_eq!(sel.target, SelectionTarget::ProgramRow { row: frontier_idx });
    assert_eq!(sel.inspection.status, Some(RowStatus::Incomplete));

    // Real 3-argument `.6cs` script receiving `(rows, edges, coverage)` together from `draw_args()`.
    let script = br#"edition "6cs-1";
module pose_tree_draw requires [];

export view draw(
    rows: List<record { h: Nat, name: Text, piece: List<Nat>, visits: Nat, x: Nat }>,
    edges: List<List<Nat>>,
    coverage: record { admitted_steps: Nat, complete: Bool, stopped_status: Text, stopped_step: List<Nat>, visited_prefixes: Nat, word_len: Nat }
) -> Unit effects [view] {
    return match coverage.complete {
        true => publish_view(record { cuts = list<Nat>(2, 4), edges = edges, ink = list<Text>("text.dim", "border.strong", "accent.strong"), kind = "piece", label = "name", layout = "xy", link = "piece", radii = list<Nat>(2, 4), rows = rows, size = "visits", status = "", v = 1, value = "h", x = "x", y = "h" });
        _ => publish_view(record { cuts = list<Nat>(), edges = list<List<Nat>>(), ink = list<Text>(), kind = "none", label = "status", layout = "table", link = "", radii = list<Nat>(), rows = list<record { admitted: Nat, status: Text }>(record { admitted = coverage.admitted_steps, status = coverage.stopped_status }), size = "", status = "", v = 1, value = "", x = "", y = "" });
    };
}
"#;
    struct CapHost(Vec<c600_run::value::Value>);
    impl Host for CapHost {
        fn tariff(&mut self, _: &Request) -> Result<RowTariff, &'static str> {
            Err(c600_run::meter::code::NOT_GRANTED)
        }
        fn perform(&mut self, _: &Request) -> Result<c600_run::value::Value, &'static str> {
            Err(c600_run::meter::code::NOT_GRANTED)
        }
        fn sink(
            &mut self,
            sink: &Sink,
            value: &c600_run::value::Value,
            _: &[u8],
            _: Option<&c600_run::step::Operation>,
        ) -> Result<(), &'static str> {
            if matches!(sink, Sink::View) {
                self.0.push(value.clone());
                Ok(())
            } else {
                Err(c600_run::meter::code::NOT_GRANTED)
            }
        }
    }
    let args = tree.draw_args();
    let job = Job {
        sources: vec![script.to_vec()],
        module: "pose_tree_draw".into(),
        entry: "draw".into(),
        args: vec![args.rows, args.edges, args.coverage_value],
        options: JobOptions { record: false, ..JobOptions::new(VIEW_LIMITS) },
    };
    let mut host = CapHost(Vec::new());
    let Ended::Ran(ran) = run_in_process(&job, &mut host, None) else { panic!("script failed") };
    assert_eq!(ran.summary.outcome, Outcome::Completed);
    let raw = decode(&host.0[0]).unwrap();
    assert_eq!(raw.layout(), ViewLayout::Table, "incomplete coverage routed to explicit incomplete branch");
}

/// V1C-04 & V1C-05 (Rule 5): MenuProvenance is sealed with full unsliced 64-hex digests; wrong-model Context is refused.
#[test]
fn v1c_04_and_05_sealed_provenance_and_model_mismatch_refused() {
    let s = setup();
    let solved = State::new(Some(s.menu_ia.clone()));
    let trace = collect_poses(&s.ctx, 0, &[], &solved, PoseBudget::unlimited()).unwrap();
    let tree = tree_rows(&s.ctx, &trace, TreeFactor::Left, PoseBudget::unlimited()).unwrap();
    let deps = tree.publication_inputs().extra_dependencies;
    let m = tree.menu().expect("menu provenance");
    assert_eq!(deps.get("input:menu").map(String::as_str), Some(m.name()));
    assert_eq!(deps.get("input:menu_identity").map(String::as_str), Some(m.identity()));
    assert_eq!(deps.get("input:menu_order").map(String::as_str), Some(m.order()));
    assert_eq!(m.identity().len(), 64);
    assert_eq!(m.order().len(), 64);

    // Wrong model Context MUST refuse combining with `trace`!
    let mut other_ctx = Context::load(&repo().join("assets")).unwrap();
    other_ctx.model.identity.push(("fork".into(), "other-model".into()));
    assert_ne!(model_identity_digest(&other_ctx), trace.model_id());
    assert!(matches!(
        tree_rows(&other_ctx, &trace, TreeFactor::Left, PoseBudget::unlimited()),
        Err(PoseInputRefusal::InvalidTrace(_))
    ));
}

/// V1C-06 (Rule 6): run record binds the actual admitted publication (never null), rejects mismatched publications,
/// and retained WordSteps replay both a free-mode Cayley word and a refused suffix.
#[test]
fn v1c_06_run_record_binds_actual_publication_and_replays_word_steps() {
    let s = setup();
    let vp = Viewport::new(800, 600, 30).unwrap();
    let origin = SourceOrigin::missing(sha256_hex(b"v1c06"), "test").unwrap();

    // Free-mode Cayley word + replay from retained WordSteps.
    let omega = [Q5::int(2), Q5::int(0), Q5::int(0)];
    let cayley = Twist::new(&s.ctx, 0, cayley_matrix(&s.ctx.model.poles[0], &omega, &s.ctx.model.nn)).unwrap();
    let piece = first_piece_in_cap(&s.ctx, 0);
    let free = State::new(None);
    let trace_free = collect_poses(&s.ctx, piece, &[cayley.clone()], &free, PoseBudget::unlimited()).unwrap();
    let tree_free = tree_rows(&s.ctx, &trace_free, TreeFactor::Left, PoseBudget::unlimited()).unwrap();
    let (pub_free, rec_free) =
        tree_free.publish(ViewId(1), &s.display_base, &s.display_ctx, vp, &origin, false).unwrap();
    assert_eq!(rec_free.get("record_digest").and_then(Value::as_str), Some(pub_free.record_digest()));
    assert_eq!(rec_free.get("end_digest").and_then(Value::as_str), Some(trace_free.end_digest()));

    let replayed = replay_word_steps(&s.ctx, tree_free.word()).expect("replay free-mode Cayley word");
    let trace_replayed = collect_poses(&s.ctx, piece, &replayed, &free, PoseBudget::unlimited()).unwrap();
    assert_eq!(trace_replayed, trace_free);

    // Refused suffix in menu mode + replay from retained WordSteps.
    let menu_solved = State::new(Some(s.menu_ia.clone()));
    let trace_ref = collect_poses(&s.ctx, piece, &[cayley], &menu_solved, PoseBudget::unlimited()).unwrap();
    assert!(!trace_ref.coverage().complete);
    let tree_ref = tree_rows(&s.ctx, &trace_ref, TreeFactor::Left, PoseBudget::unlimited()).unwrap();
    let replayed_ref = replay_word_steps(&s.ctx, tree_ref.word()).expect("replay refused suffix");
    assert_eq!(collect_poses(&s.ctx, piece, &replayed_ref, &menu_solved, PoseBudget::unlimited()).unwrap(), trace_ref);

    // Mismatched tree/publication MUST be refused by `run_record_for`.
    let (pub_ref, _) = tree_ref.publish(ViewId(1), &s.display_base, &s.display_ctx, vp, &origin, true).unwrap();
    assert!(matches!(tree_free.run_record_for(&pub_ref), Err(PoseInputRefusal::InvalidTrace(_))));
    assert!(matches!(tree_ref.run_record_for(&pub_free), Err(PoseInputRefusal::InvalidTrace(_))));
}

/// V1C-07 (Rule 7): burst replacement keeps at most 1 answer (never 20 queued replies), stop is seen in provenance
/// loop, and dropping a busy job slot returns immediately without joining.
#[test]
fn v1c_07_provenance_loop_checks_cancel_and_slot_drop_does_not_wait() {
    let s = setup();
    let solved = State::new(Some(s.menu_ia.clone()));
    let cap0 = s.menu_ia.for_cap(&s.ctx, 0).unwrap();
    let j1 = (0..cap0.len()).find(|&i| cap0[i].kidx.is_none()).unwrap();
    let j1_inv = (0..cap0.len()).find(|&k| matmul(&cap0[k].matrix, &cap0[j1].matrix) == identity4()).unwrap();
    let heavy_word: Arc<[Twist]> =
        (0..400).map(|i| if i % 2 == 0 { cap0[j1].clone() } else { cap0[j1_inv].clone() }).collect();

    // 1. Burst submit 20 requests without polling: latest-wins slot produces <= 1 answer.
    let jobs = PoseTreeJobs::new(Arc::clone(&s.ctx), M6H_JOB_VIEW);
    for job in 1..=20 {
        let request = PoseTreeRequest {
            piece: 0,
            word: Arc::from(vec![ia_twist(s, 0, 0)]),
            start: solved.clone(),
            factor: TreeFactor::Left,
            eval_budget: None,
        };
        assert_eq!(jobs.submit(job, request).unwrap().map(|a| a.job()), (job > 1).then(|| job - 1));
        assert!(jobs.jobs().len() <= 2, "at most 1 running + 1 waiting");
    }
    let deadline = Instant::now() + Duration::from_secs(5);
    let mut events = 0usize;
    let mut got_last = false;
    while Instant::now() < deadline {
        if let Some(ev) = jobs.take_answer() {
            events += 1;
            if matches!(ev, PoseTreeAnswer::Ready(done) if done.job == 20) {
                got_last = true;
                break;
            }
        }
        std::thread::sleep(Duration::from_millis(2));
    }
    assert!(got_last);
    assert!(events <= 2, "V1C-07: burst produced {events} replies instead of <= 2");

    // 2. Dropping while running a heavy word returns immediately without joining.
    let jobs2 = PoseTreeJobs::new(Arc::clone(&s.ctx), M6H_JOB_VIEW);
    let heavy =
        PoseTreeRequest { piece: 0, word: heavy_word, start: solved, factor: TreeFactor::Left, eval_budget: None };
    jobs2.submit(1, heavy).unwrap();
    std::thread::sleep(Duration::from_millis(15));
    let t0 = Instant::now();
    drop(jobs2);
    assert!(t0.elapsed() < Duration::from_millis(50), "V1C-07: drop waited {:?}", t0.elapsed());
}

/// Release-build measurement (Rule 13 / V1C-14): genuine replayed workloads only, shared progress-checked witness
/// generator, and full retained-memory accounting.
#[test]
#[ignore]
fn benchmark_256_real_poses() {
    let s = setup();
    let solved = State::new(Some(s.menu_ia.clone()));
    let _ = observe::tables(&s.ctx).unwrap();

    // 1. Identity-replay 4,096 prefixes.
    let max_word = vec![ia_twist(s, 0, 0); MAX_PREFIXES - 1];
    let t_id = Instant::now();
    let id_trace = collect_poses(&s.ctx, 0, &max_word, &solved, PoseBudget::unlimited()).unwrap();
    let identity_4096_ms = t_id.elapsed().as_secs_f64() * 1000.0;

    // 2. Witnessed one-piece 256-pose word (progress-checked generator).
    let (piece0, stream_word) = witness_one_piece_word(s, MAX_DISTINCT_POSES);
    let t_w_c = Instant::now();
    let w256_trace = collect_poses(&s.ctx, piece0, &stream_word, &solved, PoseBudget::unlimited()).unwrap();
    let w256_collect_ms = t_w_c.elapsed().as_secs_f64() * 1000.0;
    let t_w_t = Instant::now();
    let w256_tree = tree_rows(&s.ctx, &w256_trace, TreeFactor::Left, PoseBudget::unlimited()).unwrap();
    let w256_tree_ms = t_w_t.elapsed().as_secs_f64() * 1000.0;

    // 3. Nontrivial census one-piece history (ia-k100-s7102: 277 real twists reaching height 4).
    let (census_word, _) = load_census_word(s);
    let cen_piece = first_piece_in_cap(&s.ctx, census_word[0].grip);
    let t_c_c = Instant::now();
    let cen_trace = collect_poses(&s.ctx, cen_piece, &census_word, &solved, PoseBudget::unlimited()).unwrap();
    let cen_collect_ms = t_c_c.elapsed().as_secs_f64() * 1000.0;
    let t_c_t = Instant::now();
    let cen_tree = tree_rows(&s.ctx, &cen_trace, TreeFactor::Left, PoseBudget::unlimited()).unwrap();
    let cen_tree_ms = t_c_t.elapsed().as_secs_f64() * 1000.0;

    let bigint_bytes = |m: &Mat4| -> usize {
        m.iter()
            .flatten()
            .map(|q| {
                (q.a().bits() as usize).div_ceil(8)
                    + (q.b().bits() as usize).div_ceil(8)
                    + (q.d().bits() as usize).div_ceil(8)
            })
            .sum()
    };
    let word_bytes = |steps: &[c600_shell_host::panels::pose_input::WordStep]| -> usize {
        steps.len() * std::mem::size_of::<c600_shell_host::panels::pose_input::WordStep>()
            + steps.iter().map(|w| w.matrix_compact.len() + w.matrix_digest.len()).sum::<usize>()
    };
    let retained_trace_bytes = std::mem::size_of::<PoseTrace>()
        + w256_trace.poses().len() * std::mem::size_of::<c600_shell_host::panels::pose_input::CollectedPose>()
        + w256_trace
            .poses()
            .iter()
            .map(|p| p.digest.len() + p.visits.len() * std::mem::size_of::<usize>() + bigint_bytes(&p.matrix))
            .sum::<usize>()
        + w256_trace.visit_sequence().len() * std::mem::size_of::<usize>()
        + word_bytes(w256_trace.word());
    let (wrows, wedges, _) = w256_tree.drawing();
    let retained_tree_bytes = std::mem::size_of::<TreeData>()
        + wrows.len() * std::mem::size_of::<c600_shell_host::panels::pose_input::TreeRow>()
        + wrows
            .iter()
            .map(|r| r.name.len() + r.piece.len() * 4 + r.pose_digest.as_ref().map_or(0, String::len))
            .sum::<usize>()
        + wedges.len() * std::mem::size_of::<[usize; 2]>()
        + w256_tree.pose_digests().iter().map(String::len).sum::<usize>()
        + w256_tree.pose_visits().iter().map(|v| v.len() * std::mem::size_of::<usize>()).sum::<usize>()
        + w256_tree.visit_sequence().len() * std::mem::size_of::<usize>()
        + word_bytes(w256_tree.word());

    eprintln!(
        "BENCH_WITNESSED: identity_replay_4096_ms={:.2} (prefixes={}) | witnessed_256_one_piece_collect_ms={:.2} tree_ms={:.2} (poses={} calls={} rows={} edges={}) | census_277_one_piece_collect_ms={:.2} tree_ms={:.2} (poses={}) | retained_w256_trace_B={} retained_w256_tree_B={}",
        identity_4096_ms, id_trace.coverage().visited_prefixes,
        w256_collect_ms, w256_tree_ms, w256_tree.costs().distinct_poses, w256_tree.costs().pairwise_tree_distance_calls,
        w256_tree.costs().rows_emitted, w256_tree.costs().edges_emitted,
        cen_collect_ms, cen_tree_ms, cen_tree.costs().distinct_poses,
        retained_trace_bytes, retained_tree_bytes,
    );
    assert_tree_invariants(s, &w256_trace, &w256_tree);
    assert_tree_invariants(s, &cen_trace, &cen_tree);
}

/// A tree whose word starts from a state that has already moved the piece: no pose stands at height 0, so a junction
/// without a pose is the root. With `stopped`, the word ends at a blocked twist and the last row is its end mark.
fn tree_from_an_unsolved_start(s: &Setup, stopped: bool) -> TreeData {
    let piece = first_piece_in_cap(&s.ctx, 0);
    let first = s.menu_ia.for_cap(&s.ctx, 0).unwrap().into_iter().find(|t| t.kidx.is_none()).unwrap();
    let mut start = State::new(Some(s.menu_ia.clone()));
    assert_eq!(start.apply(&s.ctx, &first, None, &[]).unwrap().status, Status::Admissible);
    let grips: Vec<usize> = (0..c600_jumble::model::POLES).collect();
    for cap in (0..c600_jumble::model::POLES).filter(|&cap| s.menu_ia.for_cap(&s.ctx, cap).is_ok()) {
        for turn in s.menu_ia.for_cap(&s.ctx, cap).unwrap() {
            let mut after = start.clone();
            if !matches!(after.apply(&s.ctx, &turn, None, &[]), Ok(done) if done.status == Status::Admissible) {
                continue;
            }
            let mut word = vec![turn.clone()];
            if stopped {
                let survey = after.survey(&s.ctx, &grips, None).unwrap();
                word.push(ia_twist(s, survey.iter().position(|&st| st == Status::Blocked).unwrap(), 1));
            }
            let trace = collect_poses(&s.ctx, piece, &word, &start, PoseBudget::unlimited()).unwrap();
            let tree = tree_rows(&s.ctx, &trace, TreeFactor::Left, PoseBudget::unlimited()).unwrap();
            let (rows, _, coverage) = tree.drawing();
            if rows[0].is_synthetic() && rows.len() > 2 {
                assert_eq!(coverage.complete, !stopped);
                return tree;
            }
        }
    }
    panic!("no word of the menu gives a tree with a junction for its root");
}

/// A mark of the publication as (row, anchor, position) and an edge as (from, to, start, end).
type Mark = (usize, Option<usize>, [f32; 2]);
type Edge = (usize, usize, [f32; 2], [f32; 2]);

/// The marks and edges that the display plan of a publication holds, read back from its arrays.
fn plan_parts(view: &ViewPublication) -> (Vec<Mark>, Vec<Edge>) {
    let (mut marks, mut edges) = (Vec::new(), Vec::new());
    for primitive in &view.drawing().0.plans[0].primitives {
        let Primitive::Layout(sheet) = primitive else { continue };
        let row = |id| view.inspections().iter().find(|i| i.instance == Some(id)).unwrap().row;
        let at = sheet.positions.as_f32();
        let held: Vec<(usize, [f32; 2])> =
            sheet.instances.iter().zip(at.chunks_exact(2)).map(|(&id, p)| (row(id), [p[0], p[1]])).collect();
        marks.extend(held.iter().map(|&(row, p)| (row, None, p)));
        for pair in sheet.edges.as_ref().map(|e| e.as_u32()).unwrap_or_default().chunks_exact(2) {
            let (a, b) = (held[pair[0] as usize], held[pair[1] as usize]);
            edges.push((a.0, b.0, a.1, b.1));
        }
    }
    (marks, edges)
}

/// The tree is in the publication, row for row and edge for edge where the fit has placed them, with one row and one
/// edge more for its end, and so it is in the reconstruction. Returns the number of marks and edges of the plan and of
/// free marks, free edges and end marks.
fn assert_published_whole(s: &Setup, tree: &TreeData, view: &ViewPublication) -> [usize; 5] {
    let (publication, free) = view.drawing();
    let (mut marks, mut edges) = plan_parts(view);
    let counts = [marks.len(), edges.len(), free.marks.len(), free.edges.len(), free.ends.len()];
    marks.extend(free.marks.iter().map(|m| (m.row, None, m.position)));
    marks.extend(free.ends.iter().map(|m| (m.row, Some(m.anchor), m.position)));
    edges.extend(free.edges.iter().map(|e| (e.from_row, e.to_row, e.start, e.end)));
    marks.sort_by_key(|m| m.0);
    edges.sort_by_key(|e| (e.0, e.1));
    let (rows, tree_edges, coverage) = tree.drawing();
    let mut joined = tree_edges.to_vec();
    if !coverage.complete {
        let last = *tree.visit_sequence().last().unwrap();
        joined.push([rows.iter().position(|r| r.pose_index == Some(last)).unwrap(), rows.len()]);
    }
    joined.sort_unstable();
    let count = rows.len() + usize::from(!coverage.complete);
    assert_eq!((marks.len(), edges.len()), (count, joined.len()), "marks and edges");
    let fitted = view.layout().marks();
    let at = |row: usize| fitted[row].position.expect("each row of a tree has a place");
    let placed: Vec<Mark> = (0..count).map(|row| (row, fitted[row].anchor, at(row))).collect();
    let drawn: Vec<Edge> = joined.iter().map(|&[a, b]| (a, b, at(a), at(b))).collect();
    assert_eq!((marks, edges), (placed, drawn));
    assert!(free.unplaced.rows.is_empty() && free.unplaced.edges.is_empty());

    let rebuilt = reconstruct_from_publication(publication, &s.display_ctx).unwrap();
    assert_eq!(rebuilt.drawing(), view.drawing());
    counts
}

fn publish_tree(s: &Setup, tree: &TreeData) -> (ViewPublication, Value) {
    let origin = SourceOrigin::missing(sha256_hex(b"whole"), "test").unwrap();
    let partial = !tree.drawing().2.complete;
    let vp = Viewport::new(800, 600, 40).unwrap();
    tree.publish(ViewId(1), &s.display_base, &s.display_ctx, vp, &origin, partial).unwrap()
}

/// Rules 4 and 12: a tree whose root is a junction keeps its first edges, and an incomplete tree its end mark with
/// the coverage.
#[test]
fn a_partial_tree_from_an_unsolved_start_is_published_whole() {
    let s = setup();
    let tree = tree_from_an_unsolved_start(s, true);
    let (view, record) = publish_tree(s, &tree);
    let counts = assert_published_whole(s, &tree, &view);
    assert_eq!(counts, [2, 0, 2, 4, 1]);
    let drawing = record.get("drawing").expect("the run's record counts both parts");
    let counted = ["plan_marks", "plan_edges", "free_marks", "free_edges", "end_marks"];
    let recorded = |name| drawing.get(name).and_then(Value::as_i64);
    assert_eq!(counted.map(recorded), counts.map(|n| Some(n as i64)));
    assert_eq!(["unplaced_rows", "unplaced_edges"].map(recorded), [Some(0), Some(0)]);
    let (_, free) = view.drawing();
    let end = &free.ends[0];
    let last = *tree.visit_sequence().last().unwrap();
    assert_eq!(tree.drawing().0[end.anchor].pose_index, Some(last), "on the last complete pose");
    assert_eq!(view.inspections()[end.row].status, Some(RowStatus::Incomplete));
    assert_eq!(free.coverage, Some(DrawnCoverage { incomplete_rows: 1, stated: Some(tree.drawing().2.tag()) }));
}

#[test]
fn a_complete_tree_with_a_junction_for_its_root_is_published_whole() {
    let s = setup();
    let tree = tree_from_an_unsolved_start(s, false);
    let (view, _) = publish_tree(s, &tree);
    assert_eq!(assert_published_whole(s, &tree, &view), [2, 0, 2, 3, 0]);
    assert_eq!(view.drawing().1.coverage, None, "no incomplete row, no coverage beside it");
}

/// Two poses on one vertex hang on a junction, which has no piece.
#[test]
fn a_tree_with_coincident_vertices_is_published_whole() {
    let s = setup();
    let cap0 = s.menu_ia.for_cap(&s.ctx, 0).unwrap();
    let turning = cap0.iter().find(|t| t.kidx.is_some() && *t.matrix != identity4()).unwrap();
    let start = State::new(Some(s.menu_ia.clone()));
    let piece = first_piece_in_cap(&s.ctx, 0);
    let trace = collect_poses(&s.ctx, piece, &[turning.clone()], &start, PoseBudget::unlimited()).unwrap();
    let tree = tree_rows(&s.ctx, &trace, TreeFactor::Left, PoseBudget::unlimited()).unwrap();
    let rows = tree.drawing().0;
    assert_eq!((rows.len(), rows[1].vertex_id), (3, rows[2].vertex_id));
    assert_eq!(assert_published_whole(s, &tree, &publish_tree(s, &tree).0), [2, 0, 1, 2, 0]);
}

/// Every mark is found by the one hit test at the place where the publication puts it, a free mark and an end mark
/// like a mark of the plan.
#[test]
fn free_marks_and_end_marks_are_picked_where_the_publication_puts_them() {
    let s = setup();
    let (view, _) = publish_tree(s, &tree_from_an_unsolved_start(s, true));
    let binding = PickBinding {
        device_epoch: 1,
        surface: 1,
        surface_generation: 1,
        view: ViewId(1),
        view_generation: 1,
        publication_generation: 1,
        viewport: (800, 600),
        camera: 1,
        visibility: 1,
        interaction: 1,
        dependencies: view.validated().dependencies.clone(),
    };
    let stamp = PickStamp::from_binding(&view, &binding);
    let picked = |[x, y]: [f32; 2]| {
        let point = PixelPoint::from_px((x * 800.0).round() as i64, (y * 600.0).round() as i64);
        match hit_test(&view, &stamp, &stamp, &point, &ExactNumber::from_i64(0)) {
            HitResult::Hits(hits) => hits,
            other => panic!("no hit at {point:?}: {other:?}"),
        }
    };
    let target = |hit: &HitCandidate| match resolve_selection(&view, hit, &stamp, None) {
        SelectionOutcome::Selected(selection) => selection.target,
        other => panic!("not selected: {other:?}"),
    };
    let (_, free) = view.drawing();
    assert_eq!((free.marks.len(), free.ends.len()), (2, 1));
    for mark in &free.marks {
        let hits = picked(mark.position);
        assert_eq!(hits.iter().map(|h| h.row).collect::<Vec<_>>(), [mark.row]);
        assert_eq!(target(&hits[0]), SelectionTarget::ProgramRow { row: mark.row });
    }
    let end = &free.ends[0];
    let hits = picked(end.position);
    assert_eq!(hits.iter().map(|h| h.row).collect::<Vec<_>>(), [end.anchor, end.row]);
    assert!(matches!(target(&hits[0]), SelectionTarget::PuzzleObject(_)));
    assert_eq!(target(&hits[1]), SelectionTarget::ProgramRow { row: end.row });
}

/// A request whose computation takes seconds unless it is stopped.
fn long_request(s: &Setup) -> PoseTreeRequest {
    let cap0 = s.menu_ia.for_cap(&s.ctx, 0).unwrap();
    let there = cap0.iter().find(|t| t.kidx.is_none()).unwrap();
    let back = cap0.iter().find(|t| matmul(&t.matrix, &there.matrix) == identity4()).unwrap();
    let word = (0..MAX_PREFIXES - 1).map(|i| if i % 2 == 0 { there.clone() } else { back.clone() }).collect();
    let start = State::new(Some(s.menu_ia.clone()));
    PoseTreeRequest { piece: 0, word, start, factor: TreeFactor::Left, eval_budget: None }
}

fn short_request(s: &Setup, piece: usize) -> PoseTreeRequest {
    let word = vec![ia_twist(s, 0, 0); 3].into();
    let start = State::new(Some(s.menu_ia.clone()));
    PoseTreeRequest { piece, word, start, factor: TreeFactor::Left, eval_budget: None }
}

fn wait_until<T>(what: &str, mut ready: impl FnMut() -> Option<T>) -> T {
    let until = Instant::now() + Duration::from_secs(60);
    loop {
        if let Some(found) = ready() {
            return found;
        }
        assert!(Instant::now() < until, "{what} did not come");
        std::thread::sleep(Duration::from_millis(2));
    }
}

/// The slot answers each request once, whether it is replaced while it runs or waits, cancelled while it runs or
/// waits, done, refused or closed, and it lists it under the number and the owner that the caller gave.
#[test]
fn every_request_gets_exactly_one_answer() {
    let s = setup();
    let jobs = PoseTreeJobs::new(Arc::clone(&s.ctx), M6H_JOB_VIEW);
    let runs = |job| {
        wait_until("the running job", || jobs.jobs().iter().any(|r| (r.job, r.running) == (job, true)).then_some(()))
    };
    let said = |answer: Option<PoseTreeAnswer>| match answer {
        Some(PoseTreeAnswer::Ready(done)) => format!("{} ready", done.job),
        Some(PoseTreeAnswer::Refused { job, refusal }) => format!("{job} {}", refusal.code()),
        Some(PoseTreeAnswer::Cancelled { job }) => format!("{job} cancelled"),
        Some(PoseTreeAnswer::Replaced { job, by }) => format!("{job} replaced by {by}"),
        None => "none".into(),
    };
    let next = |job| said(Some(wait_until(&format!("the answer of {job}"), || jobs.take_answer())));

    assert_eq!(said(jobs.submit(40, long_request(s)).unwrap()), "none");
    runs(40);
    assert_eq!(said(jobs.submit(7, long_request(s)).unwrap()), "40 replaced by 7", "a running one");
    let rows = jobs.jobs();
    let row = rows.last().unwrap();
    assert_eq!((row.owner, row.job, row.command.as_str()), (M6H_JOB_VIEW, 7, "pose_tree/7"));
    assert!(!jobs.cancel(40), "a replaced one has its answer");
    runs(7);
    assert!(jobs.cancel(7) && !jobs.cancel(7) && !jobs.cancel(8), "a running one is cancelled once");
    assert_eq!(next(7), "7 cancelled");

    assert_eq!(said(jobs.submit(8, long_request(s)).unwrap()), "none");
    runs(8);
    assert!(jobs.cancel(8));
    assert_eq!(said(jobs.submit(9, short_request(s, 0)).unwrap()), "8 cancelled", "not replaced: it was cancelled");
    assert_eq!(next(9), "9 ready");
    assert!(!jobs.cancel(9) && jobs.take_answer().is_none());

    assert_eq!(said(jobs.submit(10, short_request(s, NP)).unwrap()), "none");
    assert_eq!(next(10), "10 pose_input:invalid_piece");
    assert_eq!(said(jobs.submit(11, short_request(s, 0)).unwrap()), "none");
    wait_until("the end of 11", || jobs.jobs().is_empty().then_some(()));
    assert_eq!(said(jobs.submit(12, long_request(s)).unwrap()), "11 ready", "an answer nobody took is not lost");
    runs(12);
    assert_eq!(said(jobs.close()), "12 cancelled");
}

/// A waiting request is replaced or cancelled at once, although the one before it still winds down.
#[test]
fn a_waiting_request_is_answered_without_waiting() {
    let s = setup();
    let jobs = PoseTreeJobs::new(Arc::clone(&s.ctx), M6H_JOB_VIEW);
    let mut answers = Vec::new();
    for job in 1..=50 {
        answers.extend(jobs.submit(job, long_request(s)).unwrap());
    }
    assert!(jobs.cancel(50));
    answers.push(wait_until("the last answer", || jobs.take_answer()));
    assert_eq!(answers.iter().map(PoseTreeAnswer::job).collect::<Vec<_>>(), (1..=50).collect::<Vec<_>>());
    assert!(matches!(answers.pop(), Some(PoseTreeAnswer::Cancelled { job: 50 })));
    assert!(answers.iter().all(|a| matches!(a, PoseTreeAnswer::Replaced { job, by } if *by == job + 1)));
    assert!(jobs.close().is_none(), "every answer was taken");
}

/// The host's job list knows a job by its owner and number, so the slot takes both from the caller and refuses a
/// number that it still holds. That refusal is the answer; the job that has the number goes on.
#[test]
fn the_caller_gives_the_number_and_the_owner() {
    let s = setup();
    let (views, research) =
        (PoseTreeJobs::new(s.ctx.clone(), M6H_JOB_VIEW), PoseTreeJobs::new(s.ctx.clone(), M6H_JOB_RESEARCH));
    views.submit(501, long_request(s)).unwrap();
    research.submit(90, long_request(s)).unwrap();
    let key = |jobs: &PoseTreeJobs| jobs.jobs().iter().map(|r| (r.owner, r.job)).collect::<Vec<_>>();
    assert_eq!((key(&views), key(&research)), (vec![(M6H_JOB_VIEW, 501)], vec![(M6H_JOB_RESEARCH, 90)]));
    let refused = views.submit(501, short_request(s, 0)).unwrap_err();
    assert_eq!(refused, PoseInputRefusal::JobNumberInUse { job: 501 });
    assert_eq!(key(&views), [(M6H_JOB_VIEW, 501)]);
    assert!(matches!(views.close(), Some(PoseTreeAnswer::Cancelled { job: 501 })));
}

/// A computation that panics is a refusal of its request, and the slot goes on to the next one.
#[test]
fn a_panic_in_the_computation_is_an_answer_and_frees_the_slot() {
    let s = setup();
    let mut broken = Context::load(&repo().join("assets")).unwrap();
    broken.kplus.perms.clear();
    let jobs = PoseTreeJobs::new(Arc::new(broken), M6H_JOB_VIEW);
    for job in [1, 2] {
        assert!(jobs.submit(job, short_request(s, 0)).unwrap().is_none());
        match wait_until("the answer of a panic", || jobs.take_answer()) {
            PoseTreeAnswer::Refused { job: refused, refusal: PoseInputRefusal::EngineError(why) } => {
                assert_eq!(refused, job);
                assert!(why.contains("panicked: index out of bounds"), "{why}");
            }
            other => panic!("unexpected answer: {other:?}"),
        }
        assert!(jobs.jobs().is_empty());
    }
}
