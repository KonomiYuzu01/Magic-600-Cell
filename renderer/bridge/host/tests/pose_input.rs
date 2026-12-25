//! Tests and real-state proofs for `c600_shell_host::panels::pose_input` (K2 V1-04).

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

use c600_digest::sha256_hex;
use c600_display::plan::{RevisionRef, ViewId};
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
use c600_shell_host::panels::layout::{fit, Viewport};
use c600_shell_host::panels::pose_input::{
    collect_poses, model_identity_digest, tree_rows, CancelPhase, CollectedPose, Coverage, PoseBudget,
    PoseInputRefusal, PoseTrace, PoseTreePoll, PoseTreeRequest, PoseTreeWorker, StoppedStep, TreeData, TreeFactor,
    WordStep, ALGORITHM_VERSION, MAX_DISTINCT_POSES, MAX_PREFIXES,
};
use c600_shell_host::panels::publication::{build_publication, reconstruct_from_publication, SourceOrigin};
use c600_shell_host::panels::record::{
    chart_token_table, decode, decode_canonical, resolve_columns, validate, ExactNumber, ObjectKind, ResolvedLink,
    RowStatus, SubjectBounds, ViewLayout,
};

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

/// Test-only exact weighted distance between two rows in a preorder tree (moved out of production `pose_input.rs`,
/// V1B-06). Rejects `p >= c` so self-loops and zero-length cycles terminate immediately with `None`, while preserving
/// valid equal-height coincident edges (`p < c` and `h(p) == h(c)`).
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
    let mut cur = a;
    let mut acc = 0u64;
    let mut steps = 0usize;
    loop {
        if steps > n {
            return None;
        }
        dist_from_a.insert(cur, acc);
        match parent[cur] {
            Some(p) => {
                acc = acc.checked_add(rows[cur].checked_sub(rows[p])?)?;
                cur = p;
                steps += 1;
            }
            None => break,
        }
    }
    let mut cur = b;
    let mut acc = 0u64;
    let mut steps = 0usize;
    loop {
        if steps > n {
            return None;
        }
        if let Some(&da) = dist_from_a.get(&cur) {
            return da.checked_add(acc);
        }
        match parent[cur] {
            Some(p) => {
                acc = acc.checked_add(rows[cur].checked_sub(rows[p])?)?;
                cur = p;
                steps += 1;
            }
            None => return None,
        }
    }
}

/// Round-trips a `TreeData`'s typed Part A record through `record::decode`, `record::validate`, `resolve_columns`,
/// `decode_canonical`, `fit`, `build_publication` and `reconstruct_from_publication` (V1B-01, V1B-02).
fn assert_part_a_roundtrip(s: &Setup, tree: &TreeData) {
    let tokens = chart_token_table();
    let vp = Viewport::new(800, 600, 30).unwrap();
    let origin = SourceOrigin::missing(sha256_hex(b"pose-tree-view"), "pose tree test").unwrap();

    if tree.coverage.complete {
        let rec_val = tree.height_record_value().expect("complete tree yields height_record_value");
        let raw = decode(&rec_val).expect("Part A decode");
        let raw_canon = decode_canonical(raw.canonical_bytes()).expect("Part A decode_canonical");
        assert_eq!(raw.record_digest(), raw_canon.record_digest());
        let validated = validate(raw, &SubjectBounds::default(), &tokens).expect("Part A validate");
        let resolved = resolve_columns(&validated).expect("Part A resolve_columns");
        assert_eq!(resolved.layout(), ViewLayout::Xy);
        assert_eq!(resolved.kind(), ObjectKind::Piece);
        assert_eq!(resolved.rows().len(), tree.rows.len());
        assert_eq!(resolved.edges(), tree.edges.as_slice());
        for (row, trow) in resolved.rows().iter().zip(&tree.rows) {
            assert_eq!(row.x(), Some(&ExactNumber::from_i64(trow.x as i64)));
            assert_eq!(row.y(), Some(&ExactNumber::from_i64(trow.h as i64)));
            assert_eq!(row.value(), Some(&ExactNumber::from_i64(trow.h as i64)));
            assert_eq!(row.size(), Some(&ExactNumber::from_i64(trow.visits as i64)));
            assert_eq!(row.label(), Some(trow.name.as_str()));
            if trow.is_synthetic() {
                assert_eq!(row.link(), None);
            } else {
                assert_eq!(row.link(), Some(ResolvedLink::Piece(tree.piece as u32)));
            }
        }
        let fitted = fit(&resolved, vp).expect("Part A fit");
        let pub_view = build_publication(
            ViewId(1),
            &s.display_base,
            &s.display_ctx,
            &resolved,
            fitted,
            &origin,
            &tree.publication_inputs(),
        )
        .expect("Part A build_publication");
        let rebuilt = reconstruct_from_publication(pub_view.publication(), &s.display_ctx)
            .expect("reconstruct pose tree from Publication alone");
        assert_eq!(rebuilt.validated().digest, pub_view.validated().digest);
    } else {
        // Incomplete trace MUST be refused by ordinary complete-only height_record_value!
        assert!(matches!(tree.height_record_value(), Err(PoseInputRefusal::IncompleteCoverage { .. })));
        // Explicit partial drawing MUST pass Part A with a valid `"status"` column and an explicit Incomplete frontier!
        let partial_val = tree.partial_height_record_value().expect("partial_height_record_value");
        let raw = decode(&partial_val).expect("Part A decode partial");
        let raw_canon = decode_canonical(raw.canonical_bytes()).expect("Part A decode_canonical partial");
        assert_eq!(raw.record_digest(), raw_canon.record_digest());
        assert_eq!(raw.selectors().status, "status", "status selector must be a column name, never status text");
        let validated = validate(raw, &SubjectBounds::default(), &tokens).expect("Part A validate partial");
        let resolved = resolve_columns(&validated).expect("Part A resolve_columns partial");
        assert_eq!(resolved.rows().len(), tree.rows.len() + 1, "incomplete frontier row appended");
        let frontier = resolved.rows().last().unwrap();
        assert_eq!(frontier.status(), Some(RowStatus::Incomplete));
        assert_eq!(frontier.value(), None);
        assert_eq!(frontier.size(), None);
        assert_eq!(frontier.link(), None);
        assert!(frontier.label().unwrap().starts_with("incomplete_step_"));
        let fitted = fit(&resolved, vp).expect("Part A fit partial");
        let pub_view = build_publication(
            ViewId(1),
            &s.display_base,
            &s.display_ctx,
            &resolved,
            fitted,
            &origin,
            &tree.publication_inputs(),
        )
        .expect("Part A build_publication partial");
        let rebuilt = reconstruct_from_publication(pub_view.publication(), &s.display_ctx)
            .expect("reconstruct partial pose tree from Publication alone");
        assert_eq!(rebuilt.validated().digest, pub_view.validated().digest);
    }
}

/// Verifies every structural, metric, layout, provenance, Part A round-trip and observation invariant of `TreeData`.
fn assert_tree_invariants(s: &Setup, trace: &PoseTrace, tree: &TreeData) {
    let ctx = &s.ctx;
    let tables = observe::tables(ctx).expect("tables");
    assert_eq!(tree.algorithm_version, ALGORITHM_VERSION);
    assert_eq!(tree.piece, trace.piece());
    assert_eq!(tree.model_id, trace.model_id());
    assert_eq!(tree.menu.as_ref(), trace.menu());
    assert_eq!(tree.start_digest, trace.start_digest());
    assert_eq!(tree.word_digest, trace.word_digest());
    assert_eq!(tree.admitted_word_digest, trace.admitted_word_digest());
    assert_eq!(tree.visit_sequence, trace.visit_sequence());
    assert_eq!(tree.coverage, *trace.coverage());
    assert_eq!(tree.rows.len(), tree.costs.rows_emitted);
    assert_eq!(tree.edges.len(), tree.costs.edges_emitted);
    assert_eq!(tree.edges.len() + 1, tree.rows.len(), "a rooted tree has |V| - 1 edges");
    assert_eq!(tree.rows[0].h, 0, "root row must sit at height 0");

    let n_rows = tree.rows.len();
    let mut children: Vec<Vec<usize>> = vec![Vec::new(); n_rows];
    let mut has_parent = vec![false; n_rows];
    for &[p, c] in &tree.edges {
        assert!(p < c && c < n_rows, "edge [{p}, {c}] violates pre-order");
        assert!(!has_parent[c], "row {c} has multiple parents");
        assert!(tree.rows[p].h <= tree.rows[c].h, "edge [{p}, {c}] decreases height");
        has_parent[c] = true;
        children[p].push(c);
    }
    assert!(!has_parent[0]);
    assert!(has_parent[1..].iter().all(|&b| b), "tree must be connected from row 0");

    let mut pose_row: BTreeMap<usize, usize> = BTreeMap::new();
    for (idx, row) in tree.rows.iter().enumerate() {
        if row.is_synthetic() {
            assert!(row.pose_index.is_none());
            assert!(row.pose_digest.is_none());
            assert!(row.piece.is_empty(), "synthetic junction must have empty piece link");
            assert_eq!(row.visits, 0, "synthetic junction must have zero visits");
            if idx > 0 {
                assert!(
                    children[idx].len() >= 2,
                    "non-root synthetic junction {idx} at h={} has only {} child(ren)",
                    row.h,
                    children[idx].len()
                );
            }
        } else {
            let pidx = row.pose_index.expect("occupied row has pose_index");
            assert!(pose_row.insert(pidx, idx).is_none(), "pose {pidx} emitted twice");
            assert_eq!(row.piece, vec![trace.piece() as u32]);
            assert_eq!(row.visits, trace.poses()[pidx].visits.len() as u64);
            assert_eq!(row.pose_digest.as_deref(), Some(trace.poses()[pidx].digest.as_str()));
            let (dl, dr) = tables.tree_distances(&trace.poses()[pidx].matrix).expect("tree_distances");
            let expected_h = match tree.factor {
                TreeFactor::Left => dl,
                TreeFactor::Right => dr,
            };
            assert_eq!(row.h, expected_h as u64, "height must equal observe.rs tree_distances");
        }
    }
    assert_eq!(pose_row.len(), trace.poses().len(), "every distinct pose must appear in the tree");

    let row_heights: Vec<u64> = tree.rows.iter().map(|r| r.h).collect();
    let transposes: Vec<Mat4> = trace.poses().iter().map(|p| transpose(&p.matrix)).collect();
    for i in 0..trace.poses().len() {
        let ri = pose_row[&i];
        assert_eq!(drawn_tree_distance(&row_heights, &tree.edges, ri, ri), Some(0));
        for j in (i + 1)..trace.poses().len() {
            let rj = pose_row[&j];
            let rel = matmul(&transposes[i], &trace.poses()[j].matrix);
            let (dl, dr) = tables.tree_distances(&rel).expect("pairwise tree_distances");
            let exact_d = match tree.factor {
                TreeFactor::Left => dl,
                TreeFactor::Right => dr,
            } as u64;
            let drawn_d = drawn_tree_distance(&row_heights, &tree.edges, ri, rj).expect("connected tree");
            assert_eq!(
                drawn_d, exact_d,
                "drawn distance ({drawn_d}) != exact distance ({exact_d}) for poses ({i}, {j}) on {:?}",
                tree.factor
            );
            if exact_d == 0 {
                assert_eq!(tree.rows[ri].vertex_id, tree.rows[rj].vertex_id);
                assert_ne!(ri, rj);
            } else {
                assert_ne!(tree.rows[ri].vertex_id, tree.rows[rj].vertex_id);
            }
        }
    }

    fn check_subtree(
        u: usize,
        tree: &TreeData,
        children: &[Vec<usize>],
        leaves_x: &mut Vec<u64>,
    ) -> (String, u64, u64) {
        if children[u].is_empty() {
            let x = tree.rows[u].x;
            leaves_x.push(x);
            let dig = tree.rows[u].pose_digest.clone().expect("leaf must be an occupied pose");
            return (dig, x, x);
        }
        let mut child_digests = Vec::with_capacity(children[u].len());
        let mut min_x = u64::MAX;
        let mut max_x = 0u64;
        for &c in &children[u] {
            let (cdig, cmin, cmax) = check_subtree(c, tree, children, leaves_x);
            child_digests.push(cdig);
            min_x = min_x.min(cmin);
            max_x = max_x.max(cmax);
        }
        for pair in child_digests.windows(2) {
            assert!(pair[0] < pair[1], "children of row {u} not sorted by least descendant pose digest");
        }
        assert_eq!((min_x + max_x) % 2, 0);
        assert_eq!(tree.rows[u].x, (min_x + max_x) / 2);
        let mut least = tree.rows[u].pose_digest.clone();
        for d in child_digests {
            if least.as_ref().is_none_or(|cur| d < *cur) {
                least = Some(d);
            }
        }
        (least.expect("subtree has a pose"), min_x, max_x)
    }

    let mut leaves_x = Vec::new();
    check_subtree(0, tree, &children, &mut leaves_x);
    let expected_leaves_x: Vec<u64> = (0..leaves_x.len() as u64).map(|k| 2 * k).collect();
    assert_eq!(leaves_x, expected_leaves_x);

    // Every tree round-trips cleanly through Part A's single canonical record and publication pipeline!
    assert_part_a_roundtrip(s, tree);
}

#[test]
fn real_state_solved() {
    let s = setup();
    let solved = State::new(Some(s.menu_ia.clone()));
    let trace = collect_poses(&s.ctx, 0, &[], &solved, PoseBudget::unlimited()).expect("solved trace");
    assert_eq!(trace.poses().len(), 1);
    assert_eq!(trace.visit_sequence(), &[0]);
    assert_eq!(trace.poses()[0].visits, vec![0]);
    assert_eq!(trace.poses()[0].lattice_kidx, Some(0));
    assert!(trace.coverage().complete);
    assert_eq!(trace.coverage().visited_prefixes, 1);

    for factor in [TreeFactor::Left, TreeFactor::Right] {
        let tree = tree_rows(&s.ctx, &trace, factor, PoseBudget::unlimited()).expect("tree");
        assert_tree_invariants(s, &trace, &tree);
        assert_eq!(tree.rows.len(), 1);
        assert_eq!(tree.edges.len(), 0);
        assert_eq!((tree.rows[0].h, tree.rows[0].x, tree.rows[0].visits), (0, 0, 1));
    }
}

#[test]
fn real_state_one_admitted_twist() {
    let s = setup();
    let solved = State::new(Some(s.menu_ia.clone()));
    let cap0 = s.menu_ia.for_cap(&s.ctx, 0).expect("cap 0");
    let j1 = (0..cap0.len()).find(|&i| cap0[i].kidx.is_none()).expect("jumble twist");
    let piece = first_piece_in_cap(&s.ctx, 0);

    let trace = collect_poses(&s.ctx, piece, &[cap0[j1].clone()], &solved, PoseBudget::unlimited()).expect("one twist");
    assert!(trace.coverage().complete);
    assert_eq!(trace.coverage().admitted_steps, 1);
    assert_eq!(trace.coverage().visited_prefixes, 2);
    assert_eq!(trace.poses().len(), 2);

    let left = tree_rows(&s.ctx, &trace, TreeFactor::Left, PoseBudget::unlimited()).expect("left tree");
    assert_tree_invariants(s, &trace, &left);
    assert_eq!(left.rows.len(), 2);
    assert_eq!(left.edges, vec![[0, 1]]);

    let right = tree_rows(&s.ctx, &trace, TreeFactor::Right, PoseBudget::unlimited()).expect("right tree");
    assert_tree_invariants(s, &trace, &right);
    assert_eq!(right.rows.len(), 3);
    assert!(right.rows[0].is_synthetic());
    assert_eq!(right.rows[1].vertex_id, right.rows[2].vertex_id);
}

#[test]
fn real_state_height_two_and_back_with_branching() {
    let s = setup();
    let tables = observe::tables(&s.ctx).expect("tables");
    let solved = State::new(Some(s.menu_ia.clone()));
    let cap0 = s.menu_ia.for_cap(&s.ctx, 0).expect("cap 0");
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
        .expect("second height-2 vertex on same branch");
    let inv = |idx: usize| {
        (0..cap0.len())
            .find(|&k| matmul(&cap0[k].matrix, &cap0[idx].matrix) == identity4())
            .expect("inverse in I_a")
    };
    let (j1_inv, j2_inv) = (inv(j1), inv(j2));
    let piece = first_piece_in_cap(&s.ctx, 0);

    let fork_word = vec![cap0[j1].clone(), cap0[j1_inv].clone(), cap0[j2].clone(), cap0[j2_inv].clone()];
    let fork_trace = collect_poses(&s.ctx, piece, &fork_word, &solved, PoseBudget::unlimited()).expect("fork trace");
    assert_eq!(fork_trace.poses().len(), 3);
    assert_eq!(fork_trace.poses()[0].visits, vec![0, 2, 4]);
    let fork_tree = tree_rows(&s.ctx, &fork_trace, TreeFactor::Left, PoseBudget::unlimited()).expect("fork tree");
    assert_tree_invariants(s, &fork_trace, &fork_tree);
    assert_eq!(fork_tree.rows.len(), 4);
    assert_eq!(fork_tree.edges, vec![[0, 1], [1, 2], [1, 3]]);
    assert!(fork_tree.rows[1].is_synthetic());

    // V1B-03: swapping the branch visit order produces IDENTICAL drawing geometry but STRICTLY DISTINCT provenance!
    let alt_word = vec![cap0[j2].clone(), cap0[j2_inv].clone(), cap0[j1].clone(), cap0[j1_inv].clone()];
    let alt_trace = collect_poses(&s.ctx, piece, &alt_word, &solved, PoseBudget::unlimited()).expect("alt trace");
    let alt_tree = tree_rows(&s.ctx, &alt_trace, TreeFactor::Left, PoseBudget::unlimited()).expect("alt tree");
    assert_tree_invariants(s, &alt_trace, &alt_tree);
    assert_eq!(
        decode(&fork_tree.height_record_value().unwrap()).unwrap().canonical_bytes(),
        decode(&alt_tree.height_record_value().unwrap()).unwrap().canonical_bytes(),
        "reordered branches keep identical canonical drawing record"
    );
    assert_ne!(fork_tree.word_digest, alt_tree.word_digest, "different words must have different word_digest");
    assert_ne!(fork_tree.run_digest(), alt_tree.run_digest(), "different words must have different run records");
    assert_ne!(
        fork_tree.publication_inputs().extra_dependencies,
        alt_tree.publication_inputs().extra_dependencies
    );

    // Menu mode vs free mode on the same twists also yields distinct run records.
    let free_solved = State::new(None);
    let free_trace = collect_poses(&s.ctx, piece, &fork_word, &free_solved, PoseBudget::unlimited()).unwrap();
    let free_tree = tree_rows(&s.ctx, &free_trace, TreeFactor::Left, PoseBudget::unlimited()).unwrap();
    assert!(free_tree.menu.is_none());
    assert!(fork_tree.menu.is_some());
    assert_ne!(fork_tree.run_digest(), free_tree.run_digest());
}

/// V1B-08: short witnessed one-piece word with two equal-height poses whose ancestry differs below the last step
/// (`1 <= LCA < h - 1`), verifying the synthetic junction at `LCA < h - 1`.
#[test]
fn short_one_piece_witness_with_deeper_ancestry_below_last_step() {
    let s = setup();
    let tables = observe::tables(&s.ctx).expect("tables");
    let n0 = &s.ctx.model.poles[0];
    let piece = first_piece_in_cap(&s.ctx, 0);
    let q5_zphi = |x: i64, y: i64| Q5::of(2 * x + y, y, 2); // x + y*phi
    let mut ax = 1i64;
    let mut ay = 1i64;
    let (bx, by) = (2i64, 1i64);
    for m in 2..6u32 {
        let rx = ax * ax + ay * ay + bx * bx + by * by + 1;
        let ry = 2 * ax * ay + ay * ay + 2 * bx * by + by * by;
        let bit = 1i64 << (m + 1);
        let qx = (rx / bit) & 1;
        let qy = (ry / bit) & 1;
        let cx = qy & 1;
        let cy = (qx ^ qy) & 1;
        ax += cx << m;
        ay += cy << m;
    }

    let mut cands: Vec<(Twist, i64, i64)> = Vec::new();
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
    let free = State::new(None);
    let trace = collect_poses(&s.ctx, piece, &word, &free, PoseBudget::unlimited()).expect("deep trace");
    let tree = tree_rows(&s.ctx, &trace, TreeFactor::Left, PoseBudget::unlimited()).expect("deep tree");
    assert_tree_invariants(s, &trace, &tree);
    assert_eq!(tree.rows.len(), 4, "root(h=0) -> synthetic(h=LCA) -> two leaves at h={h}");
    assert!(tree.rows[1].is_synthetic());
    assert_eq!(tree.rows[1].h, lca);
    assert!(lca >= 1 && lca < h - 1);
    assert_eq!((tree.rows[2].h, tree.rows[3].h), (h, h));
}

/// V1B-07: Replay the pinned 500-twist EJ start witnesses for seeds 7301 (height 4) and 7303 (height 6), verify the
/// documented counts, and collect from those NON-SOLVED start states on a named high piece (checking prefix 0,
/// start digest, full pose digests, visits, unoccupied synthetic root and all drawn distances).
#[test]
fn ej_starts_7301_and_7303_non_solved_collection() {
    let s = setup();
    let tables = observe::tables(&s.ctx).expect("tables");
    let cap0 = s.menu_ia.for_cap(&s.ctx, 0).expect("cap 0");
    let id_twist = cap0[0].clone();

    for (fixture_name, expect_off, expect_h2, expect_h4, expect_h6, target_h) in [
        ("ej-7301.json", 122_499usize, 121_744i64, 755i64, 0i64, 4i64),
        ("ej-7303.json", 120_259usize, 119_983i64, 189i64, 87i64, 6i64),
    ] {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/views").join(fixture_name);
        let bytes = std::fs::read(&path).unwrap_or_else(|e| panic!("missing {fixture_name}: {e}"));
        let doc = json::parse(&bytes).expect("parse EJ fixture");
        let hist = doc.get("history").and_then(Value::as_array).expect("history");
        assert_eq!(hist.len(), 500);

        let mut st = State::new(Some(s.menu_ia.clone()));
        for (step, entry) in hist.iter().enumerate() {
            let pair = entry.as_array().unwrap();
            let tw = ia_twist(s, pair[0].as_i64().unwrap() as usize, pair[1].as_i64().unwrap() as usize);
            let out = st.apply(&s.ctx, &tw, None, &[]).expect("engine");
            assert_eq!(out.status, Status::Admissible, "{fixture_name} step {step}");
        }
        assert_eq!(st.off_lattice_count(), expect_off, "{fixture_name} off-lattice count");
        let heights = observe::heights(&s.ctx, &st).expect("heights");
        let hc = heights.get("height_counts").unwrap();
        assert_eq!(hc.get("n_2").and_then(Value::as_i64), Some(expect_h2));
        assert_eq!(hc.get("n_4").and_then(Value::as_i64), Some(expect_h4));
        assert_eq!(hc.get("n_6").and_then(Value::as_i64), Some(expect_h6));

        // Pick a named high piece at target_h (4 for 7301, 6 for 7303) and find an admissible twist moving it.
        let high_piece = (0..NP)
            .find(|&p| tables.tree_distances(st.pose_matrix(&s.ctx, st.pose_ids()[p])).unwrap().0 == target_h)
            .expect("piece at target height");
        let start_mat = st.pose_matrix(&s.ctx, st.pose_ids()[high_piece]).clone();
        let start_pose_digest = sha256_hex(matrix_compact(&start_mat).as_bytes());
        let expected_start_digest = st.digest(&s.ctx);

        // Find one admissible cap on `st` containing `high_piece` (or fall back to identity revisit if all touching
        // caps are blocked, plus an admissible move on any cap).
        let mut short_word: Vec<Twist> = vec![id_twist.clone()];
        for c in 0..c600_jumble::model::POLES {
            let cl = st.classify(&s.ctx, c, true, true, None).unwrap();
            if cl.status() == Status::Admissible
                && cl.inside.as_ref().is_some_and(|ins| ins.binary_search(&(high_piece as u32)).is_ok())
            {
                let tws = s.menu_ia.for_cap(&s.ctx, c).unwrap();
                if let Some(tw) = tws.iter().find(|t| t.kidx.is_none()) {
                    short_word.push(tw.clone());
                    break;
                }
            }
        }

        let trace = collect_poses(&s.ctx, high_piece, &short_word, &st, PoseBudget::unlimited())
            .expect("collect from non-solved EJ start");
        assert_eq!(trace.start_digest(), expected_start_digest);
        assert_eq!(trace.poses()[0].digest, start_pose_digest, "prefix 0 must hold the non-solved start pose");
        assert_eq!(trace.poses()[0].visits[0], 0);
        assert_eq!(trace.visit_sequence()[0], 0);

        let tree = tree_rows(&s.ctx, &trace, TreeFactor::Left, PoseBudget::unlimited()).expect("EJ start tree");
        assert_tree_invariants(s, &trace, &tree);
        // Because the piece starts at height 4 or 6 and never visits solved, the root at h=0 MUST be synthetic/unoccupied!
        assert!(tree.rows[0].is_synthetic(), "{fixture_name}: root must be unoccupied synthetic junction");
        assert_eq!((tree.rows[0].h, tree.rows[0].visits), (0, 0));
        assert!(tree.rows[0].piece.is_empty());
        assert!(tree.rows.iter().any(|r| r.h == target_h as u64 && r.pose_digest.as_deref() == Some(start_pose_digest.as_str())));
    }
}

#[test]
fn real_state_census_scramble_reaching_height_four() {
    let s = setup();
    let tables = observe::tables(&s.ctx).expect("tables");
    let bytes = std::fs::read(
        repo().join("research/jumbling/restoration/11-scramble-census/runs/round1/ia-k100-s7102.json"),
    )
    .expect("ia-k100-s7102.json");
    let doc = json::parse(&bytes).expect("json");
    let history = doc.get("history").and_then(Value::as_array).expect("history");
    let moves = doc.get("moves").and_then(Value::as_array).expect("moves");

    let mut word: Vec<Twist> = Vec::with_capacity(history.len() + moves.len());
    for entry in history.iter().chain(moves.iter()) {
        let pair = entry.as_array().expect("[cap, item]");
        word.push(ia_twist(s, pair[0].as_i64().unwrap() as usize, pair[1].as_i64().unwrap() as usize));
    }
    assert_eq!(word.len(), 277);

    let solved = State::new(Some(s.menu_ia.clone()));
    let mut st = solved.clone();
    for twist in &word[..history.len()] {
        assert_eq!(st.apply(&s.ctx, twist, None, &[]).unwrap().status, Status::Admissible);
    }
    let piece = (0..NP)
        .find(|&p| tables.tree_distances(st.pose_matrix(&s.ctx, st.pose_ids()[p])).unwrap().0 == 4)
        .expect("a piece at height 4 after ia-k100-s7102 scramble");

    let trace = collect_poses(&s.ctx, piece, &word, &solved, PoseBudget::unlimited()).expect("census trace");
    assert!(trace.coverage().complete);
    assert_eq!(trace.coverage().admitted_steps, 277);
    assert_eq!(trace.coverage().visited_prefixes, 278);

    for factor in [TreeFactor::Left, TreeFactor::Right] {
        let tree = tree_rows(&s.ctx, &trace, factor, PoseBudget::unlimited()).expect("census tree");
        assert_tree_invariants(s, &trace, &tree);
        if factor == TreeFactor::Left {
            assert!(tree.rows.iter().map(|r| r.h).max().unwrap_or(0) >= 4);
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
        let bytes = std::fs::read(repo().join(file)).expect(file);
        let doc = json::parse(&bytes).expect("json");
        let menu = Arc::new(Menu::from_record(&s.ctx, doc.get("menu").expect("menu")).expect("menu"));
        let recs = doc.get("journal").and_then(|j| j.get("records")).and_then(Value::as_array).expect("records");
        let word: Vec<Twist> = recs.iter().take(steps).map(|r| Twist::from_record(&s.ctx, r).expect("twist")).collect();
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
            .expect("piece with nonzero target heights");

        let trace = collect_poses(&s.ctx, piece, &word, &solved, PoseBudget::unlimited()).expect("fixture trace");
        assert!(trace.coverage().complete);
        let left = tree_rows(&s.ctx, &trace, TreeFactor::Left, PoseBudget::unlimited()).expect("left");
        let right = tree_rows(&s.ctx, &trace, TreeFactor::Right, PoseBudget::unlimited()).expect("right");
        assert_tree_invariants(s, &trace, &left);
        assert_tree_invariants(s, &trace, &right);
        if want_left_pos {
            assert!(left.rows.iter().any(|r| r.h > 0));
        }
        if want_right_pos {
            assert!(right.rows.iter().any(|r| r.h > 0));
        }
    }
}

#[test]
fn coincident_poses_and_pose_order_invariance() {
    let s = setup();
    let solved = State::new(Some(s.menu_ia.clone()));
    let cap0 = s.menu_ia.for_cap(&s.ctx, 0).expect("cap 0");
    let retained = (1..cap0.len()).find(|&i| cap0[i].kidx.is_some() && *cap0[i].matrix != identity4()).unwrap();
    let j1 = (0..cap0.len()).find(|&i| cap0[i].kidx.is_none()).unwrap();
    let j1_inv = (0..cap0.len()).find(|&k| matmul(&cap0[k].matrix, &cap0[j1].matrix) == identity4()).unwrap();
    let piece = first_piece_in_cap(&s.ctx, 0);

    let word = vec![cap0[j1].clone(), cap0[j1_inv].clone(), cap0[retained].clone(), cap0[j1].clone()];
    let trace = collect_poses(&s.ctx, piece, &word, &solved, PoseBudget::unlimited()).expect("coincident trace");
    assert_eq!(trace.poses().len(), 4);

    let tree = tree_rows(&s.ctx, &trace, TreeFactor::Left, PoseBudget::unlimited()).expect("left tree");
    assert_tree_invariants(s, &trace, &tree);

    let by_h0: Vec<_> = tree.rows.iter().filter(|r| !r.is_synthetic() && r.h == 0).collect();
    let by_h2: Vec<_> = tree.rows.iter().filter(|r| !r.is_synthetic() && r.h == 2).collect();
    assert_eq!(by_h0.len(), 2);
    assert_eq!(by_h2.len(), 2);
    assert_eq!(by_h0[0].vertex_id, by_h0[1].vertex_id);
    assert_eq!(by_h2[0].vertex_id, by_h2[1].vertex_id);
    assert_ne!(by_h0[0].vertex_id, by_h2[0].vertex_id);
    assert!(by_h0[0].pose_digest < by_h0[1].pose_digest);
    assert!(by_h2[0].pose_digest < by_h2[1].pose_digest);

    // Reversing pose discovery order via validated PoseTrace::from_parts produces identical Part A drawing bytes.
    let n = trace.poses().len();
    let mut rev_poses: Vec<CollectedPose> = trace.poses().iter().rev().cloned().collect();
    for (new_id, p) in rev_poses.iter_mut().enumerate() {
        p.id = new_id;
    }
    let rev_seq: Vec<usize> = trace.visit_sequence().iter().map(|&old| n - 1 - old).collect();
    let reversed = PoseTrace::from_parts(
        trace.piece(),
        trace.model_id().to_owned(),
        trace.menu().cloned(),
        trace.start_digest().to_owned(),
        trace.word().to_vec(),
        rev_poses,
        rev_seq,
        trace.coverage().clone(),
    )
    .expect("valid reversed trace");
    let tree_rev = tree_rows(&s.ctx, &reversed, TreeFactor::Left, PoseBudget::unlimited()).expect("reversed tree");
    assert_eq!(
        decode(&tree.height_record_value().unwrap()).unwrap().canonical_bytes(),
        decode(&tree_rev.height_record_value().unwrap()).unwrap().canonical_bytes()
    );
    assert_eq!(tree.edges, tree_rev.edges);
}

/// V1B-01 & V1B-02: a refused word NEVER yields identical drawing arguments or record to a completed word with the
/// same admitted prefixes; ordinary drawing refuses incomplete coverage, and explicit partial drawing marks the
/// unfinished trace through Part A's `"status"` column (never putting status text into the selector field).
#[test]
fn refused_prefix_stops_early_and_never_matches_completed_word() {
    let s = setup();
    let solved = State::new(Some(s.menu_ia.clone()));
    let cap0 = s.menu_ia.for_cap(&s.ctx, 0).expect("cap 0");
    let j1 = (0..cap0.len()).find(|&i| cap0[i].kidx.is_none()).unwrap();
    let piece = first_piece_in_cap(&s.ctx, 0);

    let mut after1 = solved.clone();
    assert_eq!(after1.apply(&s.ctx, &cap0[j1], None, &[]).unwrap().status, Status::Admissible);
    let grips: Vec<usize> = (0..c600_jumble::model::POLES).collect();
    let statuses = after1.survey(&s.ctx, &grips, None).expect("survey");
    let blocked_cap = statuses.iter().position(|&st| st == Status::Blocked).expect("blocked cap");
    let blocked_twist = ia_twist(s, blocked_cap, 1);

    // Completed 1-step word vs refused-after-1-step word (identical admitted prefix!).
    let complete_trace = collect_poses(&s.ctx, piece, &[cap0[j1].clone()], &solved, PoseBudget::unlimited()).unwrap();
    let refused_word = vec![cap0[j1].clone(), blocked_twist, cap0[j1].clone()];
    let refused_trace = collect_poses(&s.ctx, piece, &refused_word, &solved, PoseBudget::unlimited()).unwrap();

    assert!(complete_trace.coverage().complete);
    assert!(!refused_trace.coverage().complete);
    assert_eq!(refused_trace.coverage().word_len, 3);
    assert_eq!(refused_trace.coverage().admitted_steps, 1);
    assert_eq!(refused_trace.coverage().visited_prefixes, 2);
    let stop = refused_trace.coverage().stopped_at.as_ref().expect("stopped_at");
    assert_eq!((stop.step_index, stop.grip, stop.status), (1, blocked_cap, Status::Blocked));
    assert_eq!(refused_trace.poses().len(), 2);

    let complete_tree = tree_rows(&s.ctx, &complete_trace, TreeFactor::Left, PoseBudget::unlimited()).unwrap();
    let refused_tree = tree_rows(&s.ctx, &refused_trace, TreeFactor::Left, PoseBudget::unlimited()).unwrap();
    assert_tree_invariants(s, &complete_trace, &complete_tree);
    assert_tree_invariants(s, &refused_trace, &refused_tree);

    // Drawing arguments MUST differ even though the admitted rows & edges match!
    let complete_args = complete_tree.draw_args();
    let refused_args = refused_tree.draw_args();
    assert_ne!(complete_args.coverage, refused_args.coverage);
    let mut complete_cov_bytes = Vec::new();
    let mut refused_cov_bytes = Vec::new();
    c600_run::encode::encode(&complete_args.coverage_value, &mut complete_cov_bytes).unwrap();
    c600_run::encode::encode(&refused_args.coverage_value, &mut refused_cov_bytes).unwrap();
    assert_ne!(complete_cov_bytes, refused_cov_bytes);

    // Complete-only drawing boundary refuses the unfinished trace with IncompleteCoverage!
    assert!(complete_tree.height_record_value().is_ok());
    assert!(matches!(
        refused_tree.height_record_value(),
        Err(PoseInputRefusal::IncompleteCoverage { word_len: 3, admitted_steps: 1, .. })
    ));

    // Partial drawing records differ in canonical bytes & digest between complete and refused words!
    let c_partial = decode(&complete_tree.partial_height_record_value().unwrap()).unwrap();
    let r_partial = decode(&refused_tree.partial_height_record_value().unwrap()).unwrap();
    assert_ne!(c_partial.record_digest(), r_partial.record_digest());

    // Off-menu twist in a menu-pinned state also refuses cleanly at step 0.
    let omega = [Q5::int(2), Q5::int(0), Q5::int(0)];
    let off_menu = Twist::new(&s.ctx, 0, twist::cayley_matrix(&s.ctx.model.poles[0], &omega, &s.ctx.model.nn))
        .expect("off-menu rotation");
    let off_trace = collect_poses(&s.ctx, piece, &[off_menu], &solved, PoseBudget::unlimited()).expect("off-menu stop");
    assert!(!off_trace.coverage().complete);
    assert_eq!(off_trace.coverage().admitted_steps, 0);
    assert_eq!(off_trace.coverage().stopped_at.as_ref().unwrap().status, Status::Invalid);
    let off_tree = tree_rows(&s.ctx, &off_trace, TreeFactor::Left, PoseBudget::unlimited()).unwrap();
    assert_tree_invariants(s, &off_trace, &off_tree);
}

/// V1B-04: invalid grips (free & menu modes), out-of-range/inconsistent cached `kidx`, and a malformed twist
/// following an earlier refusal.
#[test]
fn unchecked_twists_are_validated_lazily_on_reach() {
    let s = setup();
    let menu_solved = State::new(Some(s.menu_ia.clone()));
    let free_solved = State::new(None);
    let cap0 = s.menu_ia.for_cap(&s.ctx, 0).expect("cap 0");
    let j1 = (0..cap0.len()).find(|&i| cap0[i].kidx.is_none()).unwrap();
    let piece = first_piece_in_cap(&s.ctx, 0);

    // 1. Invalid grip >= 600 in BOTH free mode and menu mode -> typed InvalidTwist (never panics in Menu::contains!).
    let bad_grip = Twist { grip: 600, matrix: Arc::new(identity4()), kidx: Some(0) };
    assert!(matches!(
        collect_poses(&s.ctx, piece, &[bad_grip.clone()], &free_solved, PoseBudget::unlimited()),
        Err(PoseInputRefusal::InvalidTwist { step_index: 0, .. })
    ));
    assert!(matches!(
        collect_poses(&s.ctx, piece, &[bad_grip.clone()], &menu_solved, PoseBudget::unlimited()),
        Err(PoseInputRefusal::InvalidTwist { step_index: 0, .. })
    ));

    // 2. Out-of-range cached kidx (7200) -> typed InvalidTwist (never panics in kplus.compose!).
    let oob_kidx = Twist { grip: 0, matrix: Arc::new(identity4()), kidx: Some(7200) };
    assert!(matches!(
        collect_poses(&s.ctx, piece, &[oob_kidx], &free_solved, PoseBudget::unlimited()),
        Err(PoseInputRefusal::InvalidTwist { step_index: 0, .. })
    ));

    // 3. Inconsistent cached kidx (Some(1) on identity matrix; None on identity; Some(0) on off-lattice matrix).
    let wrong_kidx_id = Twist { grip: 0, matrix: Arc::new(identity4()), kidx: Some(1) };
    let missing_kidx_id = Twist { grip: 0, matrix: Arc::new(identity4()), kidx: None };
    let forged_kidx_off = Twist { grip: 0, matrix: cap0[j1].matrix.clone(), kidx: Some(0) };
    for bad in [wrong_kidx_id, missing_kidx_id, forged_kidx_off] {
        assert!(matches!(
            collect_poses(&s.ctx, piece, &[bad], &free_solved, PoseBudget::unlimited()),
            Err(PoseInputRefusal::InvalidTwist { step_index: 0, .. })
        ));
    }

    // 4. Malformed twist FOLLOWING an earlier refusal (step 0 off-menu -> Invalid stop; step 1 has grip=999):
    //    validation happens lazily as twists are reached, so step 0 stops cleanly without reaching step 1!
    let omega = [Q5::int(2), Q5::int(0), Q5::int(0)];
    let off_menu = Twist::new(&s.ctx, 0, cayley_matrix(&s.ctx.model.poles[0], &omega, &s.ctx.model.nn)).unwrap();
    let trace = collect_poses(&s.ctx, piece, &[off_menu, bad_grip], &menu_solved, PoseBudget::unlimited())
        .expect("refusal at step 0 stops before malformed step 1");
    assert!(!trace.coverage().complete);
    assert_eq!(trace.coverage().admitted_steps, 0);
    assert_eq!(trace.coverage().stopped_at.as_ref().unwrap().step_index, 0);
    assert_eq!(trace.word().len(), 2, "full word provenance still records refused suffix length");
}

/// V1B-05: public trace validation enforces canonical matrix digests, UTF-8 safety, unique poses, visit bounds and
/// exact visit partition, valid sequence IDs, and consistent coverage.
#[test]
fn public_trace_invariants_and_utf8_safe_names() {
    let s = setup();
    let solved = State::new(Some(s.menu_ia.clone()));
    let model_id = model_identity_digest(&s.ctx);
    let start_digest = solved.digest(&s.ctx);
    let id_mat = identity4();
    let id_digest = sha256_hex(matrix_compact(&id_mat).as_bytes());
    let ok_cov = Coverage { word_len: 0, admitted_steps: 0, visited_prefixes: 1, complete: true, stopped_at: None };

    // 1. Multi-byte UTF-8 digest (previously panicked at &digest[..8]): cleanly refused as InvalidTrace!
    let utf8_pose = CollectedPose {
        id: 0,
        matrix: id_mat.clone(),
        digest: "é".repeat(32),
        lattice_kidx: Some(0),
        visits: vec![0],
    };
    assert!(matches!(
        PoseTrace::from_parts(0, model_id.clone(), None, start_digest.clone(), vec![], vec![utf8_pose], vec![0], ok_cov.clone()),
        Err(PoseInputRefusal::InvalidTrace(_))
    ));

    // 2. Non-matching 64-hex digest: refused!
    let wrong_hex = CollectedPose {
        id: 0,
        matrix: id_mat.clone(),
        digest: "0".repeat(64),
        lattice_kidx: Some(0),
        visits: vec![0],
    };
    assert!(matches!(
        PoseTrace::from_parts(0, model_id.clone(), None, start_digest.clone(), vec![], vec![wrong_hex], vec![0], ok_cov.clone()),
        Err(PoseInputRefusal::InvalidTrace(_))
    ));

    // 3. Duplicate pose identities: refused!
    let step0 = WordStep { grip: 0, matrix_compact: matrix_compact(&id_mat), matrix_digest: id_digest.clone() };
    let cov2 = Coverage { word_len: 1, admitted_steps: 1, visited_prefixes: 2, complete: true, stopped_at: None };
    let dup_poses = vec![
        CollectedPose { id: 0, matrix: id_mat.clone(), digest: id_digest.clone(), lattice_kidx: Some(0), visits: vec![0] },
        CollectedPose { id: 1, matrix: id_mat.clone(), digest: id_digest.clone(), lattice_kidx: Some(0), visits: vec![1] },
    ];
    assert!(matches!(
        PoseTrace::from_parts(0, model_id.clone(), None, start_digest.clone(), vec![step0.clone()], dup_poses, vec![0, 1], cov2.clone()),
        Err(PoseInputRefusal::InvalidTrace(_))
    ));

    // 4. Duplicate visit inside a single pose (bypassing visit partition / limit): refused!
    let dup_visit_pose = CollectedPose {
        id: 0,
        matrix: id_mat.clone(),
        digest: id_digest.clone(),
        lattice_kidx: Some(0),
        visits: vec![0, 0],
    };
    assert!(matches!(
        PoseTrace::from_parts(0, model_id.clone(), None, start_digest.clone(), vec![step0.clone()], vec![dup_visit_pose], vec![0, 0], cov2.clone()),
        Err(PoseInputRefusal::InvalidTrace(_))
    ));

    // 5. Invalid visit_sequence ID (out of range): refused!
    let ok_pose = CollectedPose {
        id: 0,
        matrix: id_mat.clone(),
        digest: id_digest.clone(),
        lattice_kidx: Some(0),
        visits: vec![0],
    };
    assert!(matches!(
        PoseTrace::from_parts(0, model_id.clone(), None, start_digest.clone(), vec![], vec![ok_pose.clone()], vec![99], ok_cov.clone()),
        Err(PoseInputRefusal::InvalidTrace(_))
    ));

    // 6. Inconsistent coverage (claims complete=true with stopped_at=Some, or word_len mismatch): refused!
    let bad_cov_complete = Coverage {
        word_len: 1,
        admitted_steps: 0,
        visited_prefixes: 1,
        complete: true,
        stopped_at: Some(StoppedStep { step_index: 0, grip: 0, status: Status::Blocked, code: None, message: None }),
    };
    assert!(matches!(
        PoseTrace::from_parts(0, model_id.clone(), None, start_digest.clone(), vec![step0], vec![ok_pose.clone()], vec![0], bad_cov_complete),
        Err(PoseInputRefusal::InvalidTrace(_))
    ));
    let bad_cov_len = Coverage { word_len: 5, admitted_steps: 0, visited_prefixes: 1, complete: false, stopped_at: None };
    assert!(matches!(
        PoseTrace::from_parts(0, model_id, None, start_digest, vec![], vec![ok_pose], vec![0], bad_cov_len),
        Err(PoseInputRefusal::InvalidTrace(_))
    ));
}

/// V1B-06: cycle-safe preorder distance helper rejects self-loops and equal-height cycles immediately while accepting
/// valid coincident marks (`p < c` and `h(p) == h(c)`).
#[test]
fn drawn_tree_distance_rejects_cycles_and_allows_coincident_marks() {
    // Self-loop [0, 0]: rejected immediately.
    assert_eq!(drawn_tree_distance(&[0], &[[0, 0]], 0, 0), None);
    // Two-node equal-height cycle [0, 1], [1, 0]: rejected immediately (no infinite loop!).
    assert_eq!(drawn_tree_distance(&[0, 0], &[[0, 1], [1, 0]], 0, 1), None);
    // Reversed edge [1, 0] violating preorder: rejected.
    assert_eq!(drawn_tree_distance(&[2, 0], &[[1, 0]], 0, 1), None);
    // Valid coincident marks under shared root hub: row 0 (h=0) -> row 1 (h=0), row 0 -> row 2 (h=0).
    assert_eq!(drawn_tree_distance(&[0, 0, 0], &[[0, 1], [0, 2]], 1, 2), Some(0));
}

/// V1B-09: cooperative cancellation during every phase (`CollectPrefixes`, `ObservePoses`, `PairwiseDistances`),
/// `eval_budget` forwarded to `State::apply`, and `PoseTreeWorker` superseding an older job without blocking the
/// frame thread or publishing any stale/cancelled tree.
#[test]
fn cooperative_cancellation_and_worker_replacement() {
    let s = setup();
    let solved = State::new(Some(s.menu_ia.clone()));
    let cap0 = s.menu_ia.for_cap(&s.ctx, 0).expect("cap 0");
    let jumble: Vec<usize> = (0..cap0.len()).filter(|&i| cap0[i].kidx.is_none()).collect();
    let j1 = jumble[0];
    let j1_inv = (0..cap0.len()).find(|&k| matmul(&cap0[k].matrix, &cap0[j1].matrix) == identity4()).unwrap();
    let j2 = *jumble.iter().find(|&&k| k != j1).unwrap();
    let piece = first_piece_in_cap(&s.ctx, 0);
    let word = vec![cap0[j1].clone(), cap0[j1_inv].clone(), cap0[j2].clone()];

    // 1. Cancel during CollectPrefixes via AtomicBool and cancel_after.
    let flag = AtomicBool::new(true);
    assert!(matches!(
        collect_poses(&s.ctx, piece, &word, &solved, PoseBudget::with_cancel(&flag)),
        Err(PoseInputRefusal::Cancelled { phase: CancelPhase::CollectPrefixes, completed: 0 })
    ));
    let cancel_after_1 = PoseBudget { eval_budget: None, cancel: None, cancel_after: Some(1) };
    assert!(matches!(
        collect_poses(&s.ctx, piece, &word, &solved, cancel_after_1),
        Err(PoseInputRefusal::Cancelled { phase: CancelPhase::CollectPrefixes, completed: 1 })
    ));

    // Build a valid branching trace for tree_rows phase cancellations.
    let trace = collect_poses(&s.ctx, piece, &word, &solved, PoseBudget::unlimited()).unwrap();
    assert_eq!(trace.poses().len(), 3);

    // 2. Cancel during ObservePoses.
    assert!(matches!(
        tree_rows(&s.ctx, &trace, TreeFactor::Left, PoseBudget { eval_budget: None, cancel: None, cancel_after: Some(1) }),
        Err(PoseInputRefusal::Cancelled { phase: CancelPhase::ObservePoses, completed: 1 })
    ));

    // 3. Cancel during PairwiseDistances (make two height-2 poses on the SAME first branch so a pair query runs!).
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
    let same_branch_word = vec![cap0[j1].clone(), cap0[j1_inv].clone(), cap0[j2_same].clone()];
    let sb_trace = collect_poses(&s.ctx, piece, &same_branch_word, &solved, PoseBudget::unlimited()).unwrap();
    let sb_full = tree_rows(&s.ctx, &sb_trace, TreeFactor::Left, PoseBudget::unlimited()).unwrap();
    assert!(sb_full.costs.pairwise_tree_distance_calls >= 1);
    let cutoff = sb_trace.poses().len() as u64;
    let res = tree_rows(
        &s.ctx,
        &sb_trace,
        TreeFactor::Left,
        PoseBudget { eval_budget: None, cancel: None, cancel_after: Some(cutoff) },
    );
    assert!(
        matches!(res, Err(PoseInputRefusal::Cancelled { phase: CancelPhase::PairwiseDistances, completed: 0 })),
        "expected cancellation in PairwiseDistances after ObservePoses completes, got {res:?}"
    );

    // 4. eval_budget forwarded to State::apply: after 1 jumble twist, an off-lattice classification with budget=1
    //    stops cleanly with Status::Uncertain!
    let mut st1 = solved.clone();
    assert_eq!(st1.apply(&s.ctx, &cap0[j1], None, &[]).unwrap().status, Status::Admissible);
    let cap1_tw = ia_twist(s, 1, 1);
    let budgeted = collect_poses(
        &s.ctx,
        piece,
        &[cap1_tw],
        &st1,
        PoseBudget { eval_budget: Some(1), cancel: None, cancel_after: None },
    )
    .expect("tight eval_budget stops cleanly");
    assert!(!budgeted.coverage().complete);
    assert_eq!(budgeted.coverage().stopped_at.as_ref().unwrap().status, Status::Uncertain);

    // 5. PoseTreeWorker: submit a long request (ticket 1), immediately supersede with a short request (ticket 2).
    //    Verify submit/poll never block the frame thread, ticket 1 is NEVER returned as Ready, and ticket 2 publishes!
    let worker = PoseTreeWorker::start(Arc::clone(&s.ctx)).expect("start worker");
    let long_word: Arc<[Twist]> = vec![ia_twist(s, 0, 0); 2000].into();
    let t0 = Instant::now();
    let t1 = worker
        .submit(PoseTreeRequest {
            piece: 0,
            word: long_word,
            start: solved.clone(),
            factor: TreeFactor::Left,
            eval_budget: None,
        })
        .expect("submit 1");
    let t2 = worker
        .submit(PoseTreeRequest {
            piece,
            word: Arc::from(sb_trace.poses().len().min(1).checked_sub(0).map(|_| vec![cap0[j1].clone()]).unwrap()),
            start: solved.clone(),
            factor: TreeFactor::Left,
            eval_budget: None,
        })
        .expect("submit 2");
    assert!(t0.elapsed() < Duration::from_millis(200), "frame-thread submit must never wait for completion");
    assert!(t2 > t1);

    let deadline = Instant::now() + Duration::from_secs(15);
    let mut got_t2 = false;
    while Instant::now() < deadline {
        if let Some(ev) = worker.poll() {
            match ev {
                PoseTreePoll::Ready(done) => {
                    assert_eq!(done.ticket, t2, "superseded ticket {t1} must never be published as Ready!");
                    assert_eq!(done.tree.rows.len(), 2);
                    got_t2 = true;
                    break;
                }
                PoseTreePoll::Cancelled { ticket } => {
                    assert_eq!(ticket, t1);
                }
                PoseTreePoll::Refused { ticket, refusal } => {
                    panic!("unexpected refusal on ticket {ticket}: {refusal}");
                }
            }
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(got_t2, "newer request ticket {t2} must complete and publish");
}

#[test]
fn bounds_and_invalid_inputs_return_typed_refusals() {
    let s = setup();
    let solved = State::new(Some(s.menu_ia.clone()));
    let id_twist = ia_twist(s, 0, 0);
    assert_eq!(*id_twist.matrix, identity4());

    // 1. Out-of-range piece.
    assert_eq!(
        collect_poses(&s.ctx, NP, &[], &solved, PoseBudget::unlimited()),
        Err(PoseInputRefusal::InvalidPiece { piece: NP, max: NP - 1 })
    );

    // 2. Prefix bound: 4,095 twists = 4,096 prefixes is admitted; 4,096 twists = 4,097 prefixes is refused.
    let ok_word = vec![id_twist.clone(); MAX_PREFIXES - 1];
    let ok_trace = collect_poses(&s.ctx, 0, &ok_word, &solved, PoseBudget::unlimited()).expect("4096 prefixes admitted");
    assert_eq!(ok_trace.coverage().visited_prefixes, MAX_PREFIXES);
    assert_eq!(ok_trace.poses().len(), 1);
    assert_eq!(ok_trace.poses()[0].visits.len(), MAX_PREFIXES);

    let over_word = vec![id_twist; MAX_PREFIXES];
    assert_eq!(
        collect_poses(&s.ctx, 0, &over_word, &solved, PoseBudget::unlimited()),
        Err(PoseInputRefusal::PrefixLimitExceeded {
            limit: MAX_PREFIXES,
            requested_prefixes: MAX_PREFIXES + 1,
        })
    );

    // 3. Empty trace refused by PoseTrace::from_parts.
    assert_eq!(
        PoseTrace::from_parts(
            0,
            model_identity_digest(&s.ctx),
            None,
            solved.digest(&s.ctx),
            vec![],
            vec![],
            vec![],
            Coverage { word_len: 0, admitted_steps: 0, visited_prefixes: 0, complete: true, stopped_at: None },
        ),
        Err(PoseInputRefusal::EmptyTrace)
    );

    // 4. Distinct pose bound (256 admitted, 257 refused): retained-only I_a word moving a multi-cap piece through 257
    //    distinct K+ poses.
    let piece0 = (0..NP).find(|&p| s.ctx.model.signature(p).len() >= 4).expect("multi-cap piece");
    let home_sig = s.ctx.model.signature(piece0);
    let mut probe = solved.clone();
    let mut seen_k: HashSet<u16> = HashSet::from([0u16]);
    let mut stream_word: Vec<Twist> = Vec::new();
    let mut cap_cursor = 0usize;
    while seen_k.len() <= MAX_DISTINCT_POSES {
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
        assert!(advanced);
    }
    assert_eq!(stream_word.len(), MAX_DISTINCT_POSES);

    let at_limit = collect_poses(&s.ctx, piece0, &stream_word[..MAX_DISTINCT_POSES - 1], &solved, PoseBudget::unlimited())
        .expect("256 distinct poses admitted");
    assert_eq!(at_limit.poses().len(), MAX_DISTINCT_POSES);
    let tree_at_limit = tree_rows(&s.ctx, &at_limit, TreeFactor::Left, PoseBudget::unlimited()).expect("tree at 256 poses");
    assert_eq!(tree_at_limit.costs.distinct_poses, MAX_DISTINCT_POSES);
    // V1B-02: round-trip the max-size 256-pose tree through Part A!
    assert_part_a_roundtrip(s, &tree_at_limit);

    assert_eq!(
        collect_poses(&s.ctx, piece0, &stream_word, &solved, PoseBudget::unlimited()),
        Err(PoseInputRefusal::DistinctPoseLimitExceeded {
            limit: MAX_DISTINCT_POSES,
            prefix_index: MAX_DISTINCT_POSES,
            distinct_seen: MAX_DISTINCT_POSES + 1,
        })
    );
}

/// Release-build measurement (V1B-10): measures BOTH the assembled-matrix 256-pose sample & identity-replay 4,096
/// prefixes (honestly labeled!) AND witnessed one-piece 256-pose + census 277-twist histories, using `Tables::tree_distances`.
/// Run with:
///   cargo test --release --manifest-path renderer/bridge/Cargo.toml -p c600-shell-host --test pose_input benchmark_256_real_poses -- --ignored --nocapture
#[test]
#[ignore]
fn benchmark_256_real_poses() {
    let s = setup();
    let bytes = std::fs::read(
        repo().join("research/jumbling/restoration/11-scramble-census/runs/round1/ia-k1000-s7103.json"),
    )
    .expect("ia-k1000-s7103.json");
    let doc = json::parse(&bytes).expect("json");
    let history = doc.get("history").and_then(Value::as_array).expect("history");

    let mut st = State::new(Some(s.menu_ia.clone()));
    let mut distinct: Vec<(Mat4, Option<u16>)> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    for entry in history.iter().take(400) {
        let pair = entry.as_array().expect("[cap, item]");
        let tw = ia_twist(s, pair[0].as_i64().unwrap() as usize, pair[1].as_i64().unwrap() as usize);
        assert_eq!(st.apply(&s.ctx, &tw, None, &[]).unwrap().status, Status::Admissible);
        if st.poses().len() >= MAX_DISTINCT_POSES {
            break;
        }
    }
    for pid in 0..st.poses().len() {
        let m = st.pose_matrix(&s.ctx, pid as u32).clone();
        let key = matrix_compact(&m);
        if seen.insert(key) {
            distinct.push((m, st.poses()[pid].kidx()));
            if distinct.len() == MAX_DISTINCT_POSES {
                break;
            }
        }
    }
    assert_eq!(distinct.len(), MAX_DISTINCT_POSES);

    let poses: Vec<CollectedPose> = distinct
        .into_iter()
        .enumerate()
        .map(|(id, (matrix, lattice_kidx))| {
            let key = matrix_compact(&matrix);
            let digest = sha256_hex(key.as_bytes());
            CollectedPose { id, matrix, digest, lattice_kidx, visits: vec![id] }
        })
        .collect();
    let dummy_step = WordStep {
        grip: 0,
        matrix_compact: matrix_compact(&identity4()),
        matrix_digest: sha256_hex(matrix_compact(&identity4()).as_bytes()),
    };
    let assembled_trace = PoseTrace::from_parts(
        0,
        model_identity_digest(&s.ctx),
        None,
        st.digest(&s.ctx),
        vec![dummy_step; MAX_DISTINCT_POSES - 1],
        poses,
        (0..MAX_DISTINCT_POSES).collect(),
        Coverage {
            word_len: MAX_DISTINCT_POSES - 1,
            admitted_steps: MAX_DISTINCT_POSES - 1,
            visited_prefixes: MAX_DISTINCT_POSES,
            complete: true,
            stopped_at: None,
        },
    )
    .expect("assembled 256-pose trace");

    // Warm up observation tables once.
    let _ = observe::tables(&s.ctx).expect("tables");

    // 1. Assembled-matrix 256-pose sample (after Tables::tree_distances).
    let t0 = Instant::now();
    let tree = tree_rows(&s.ctx, &assembled_trace, TreeFactor::Left, PoseBudget::unlimited()).expect("256-pose tree");
    let assembled_ms = t0.elapsed().as_secs_f64() * 1000.0;

    // 2. Identity-replay 4,096 prefixes.
    let solved = State::new(Some(s.menu_ia.clone()));
    let id_tw = ia_twist(s, 0, 0);
    let max_word = vec![id_tw; MAX_PREFIXES - 1];
    let t_collect = Instant::now();
    let ctrace = collect_poses(&s.ctx, 0, &max_word, &solved, PoseBudget::unlimited()).expect("4096 prefixes");
    let identity_4096_ms = t_collect.elapsed().as_secs_f64() * 1000.0;
    assert_eq!(ctrace.coverage().visited_prefixes, MAX_PREFIXES);

    // 3. Witnessed one-piece 256-pose word (retained-only K+ stream visiting 256 distinct poses of one piece).
    let piece0 = (0..NP).find(|&p| s.ctx.model.signature(p).len() >= 4).unwrap();
    let home_sig = s.ctx.model.signature(piece0);
    let mut probe = solved.clone();
    let mut seen_k: HashSet<u16> = HashSet::from([0u16]);
    let mut stream_word: Vec<Twist> = Vec::new();
    let mut cap_cursor = 0usize;
    while seen_k.len() < MAX_DISTINCT_POSES {
        let cur_k = probe.pose_of(piece0).kidx().unwrap();
        let perm = &s.ctx.kplus.perms[cur_k as usize];
        for step in 0..home_sig.len() {
            let cap = perm[home_sig[(cap_cursor + step) % home_sig.len()] as usize] as usize;
            let tws = s.menu_ia.for_cap(&s.ctx, cap).unwrap();
            if let Some(tw) = tws
                .iter()
                .filter(|t| t.kidx.is_some() && *t.matrix != identity4())
                .find(|t| seen_k.insert(s.ctx.kplus.compose(t.kidx.unwrap(), cur_k)))
            {
                assert_eq!(probe.apply(&s.ctx, tw, None, &[]).unwrap().status, Status::Admissible);
                stream_word.push(tw.clone());
                cap_cursor = cap_cursor + step + 1;
                break;
            }
        }
    }
    let t_w256_c = Instant::now();
    let w256_trace = collect_poses(&s.ctx, piece0, &stream_word, &solved, PoseBudget::unlimited()).unwrap();
    let w256_collect_ms = t_w256_c.elapsed().as_secs_f64() * 1000.0;
    let t_w256_t = Instant::now();
    let w256_tree = tree_rows(&s.ctx, &w256_trace, TreeFactor::Left, PoseBudget::unlimited()).unwrap();
    let w256_tree_ms = t_w256_t.elapsed().as_secs_f64() * 1000.0;

    // 4. Nontrivial census one-piece history (ia-k100-s7102: 277 real twists reaching height 4).
    let c_bytes = std::fs::read(
        repo().join("research/jumbling/restoration/11-scramble-census/runs/round1/ia-k100-s7102.json"),
    )
    .unwrap();
    let c_doc = json::parse(&c_bytes).unwrap();
    let c_hist = c_doc.get("history").and_then(Value::as_array).unwrap();
    let c_moves = c_doc.get("moves").and_then(Value::as_array).unwrap();
    let census_word: Vec<Twist> = c_hist
        .iter()
        .chain(c_moves.iter())
        .map(|e| {
            let p = e.as_array().unwrap();
            ia_twist(s, p[0].as_i64().unwrap() as usize, p[1].as_i64().unwrap() as usize)
        })
        .collect();
    let cen_piece = first_piece_in_cap(&s.ctx, census_word[0].grip);
    let t_cen_c = Instant::now();
    let cen_trace = collect_poses(&s.ctx, cen_piece, &census_word, &solved, PoseBudget::unlimited()).unwrap();
    let cen_collect_ms = t_cen_c.elapsed().as_secs_f64() * 1000.0;
    let t_cen_t = Instant::now();
    let cen_tree = tree_rows(&s.ctx, &cen_trace, TreeFactor::Left, PoseBudget::unlimited()).unwrap();
    let cen_tree_ms = t_cen_t.elapsed().as_secs_f64() * 1000.0;

    let bigint_bytes = |m: &Mat4| -> usize {
        m.iter()
            .flatten()
            .map(|q| {
                ((q.a().bits() as usize).div_ceil(8))
                    + ((q.b().bits() as usize).div_ceil(8))
                    + ((q.d().bits() as usize).div_ceil(8))
            })
            .sum()
    };
    let retained_trace_bytes = std::mem::size_of::<PoseTrace>()
        + assembled_trace.poses().len() * std::mem::size_of::<CollectedPose>()
        + assembled_trace
            .poses()
            .iter()
            .map(|p| p.digest.len() + p.visits.len() * std::mem::size_of::<usize>() + bigint_bytes(&p.matrix))
            .sum::<usize>()
        + assembled_trace.visit_sequence().len() * std::mem::size_of::<usize>();
    let retained_tree_bytes = std::mem::size_of::<TreeData>()
        + tree.rows.len() * std::mem::size_of::<c600_shell_host::panels::pose_input::TreeRow>()
        + tree.edges.len() * std::mem::size_of::<[usize; 2]>();

    eprintln!(
        "BENCH_AFTER_TREE_DISTANCES: assembled_256_tree_ms={:.2} (calls={} rows={} edges={}) | identity_replay_4096_ms={:.2} | witnessed_256_one_piece_collect_ms={:.2} tree_ms={:.2} (poses={}) | census_277_one_piece_collect_ms={:.2} tree_ms={:.2} (poses={}) | retained_est_trace_B={} retained_est_tree_B={}",
        assembled_ms,
        tree.costs.pairwise_tree_distance_calls,
        tree.costs.rows_emitted,
        tree.costs.edges_emitted,
        identity_4096_ms,
        w256_collect_ms,
        w256_tree_ms,
        w256_tree.costs.distinct_poses,
        cen_collect_ms,
        cen_tree_ms,
        cen_tree.costs.distinct_poses,
        retained_trace_bytes,
        retained_tree_bytes,
    );

    assert_tree_invariants(s, &assembled_trace, &tree);
}
