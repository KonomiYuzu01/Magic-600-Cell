//! Tests and real-state proofs for `c600_shell_host::panels::pose_input` (K2 V1-04).

use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};

use c600_jumble::model::NP;
use c600_jumble::observe;
use c600_jumble::q5::{identity4, matmul, matrix_compact, transpose, Mat4, Q5};
use c600_jumble::state::{State, Status};
use c600_jumble::twist::{self, Menu, Twist};
use c600_jumble::Context;
use c600_kernel::json::{self, Value};
use c600_shell_host::panels::pose_input::{
    collect_poses, tree_rows, CollectedPose, Coverage, PoseInputRefusal, PoseTrace, TreeData, TreeFactor,
    ALGORITHM_VERSION, MAX_DISTINCT_POSES, MAX_PREFIXES,
};

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..")
}

struct Setup {
    ctx: Context,
    menu_ia: Arc<Menu>,
}

fn setup() -> &'static Setup {
    static SETUP: OnceLock<Setup> = OnceLock::new();
    SETUP.get_or_init(|| {
        let ctx = Context::load(&repo().join("assets")).expect("jumbling model loads");
        let bytes = std::fs::read(repo().join("research/jumbling/fixtures/wj-I_a.json")).expect("wj-I_a.json");
        let doc = json::parse(&bytes).expect("json");
        let menu_ia = Arc::new(Menu::from_record(&ctx, doc.get("menu").expect("menu")).expect("I_a menu"));
        Setup { ctx, menu_ia }
    })
}

fn ia_twist(s: &Setup, cap: usize, item: usize) -> Twist {
    s.menu_ia.for_cap(&s.ctx, cap).expect("cap twists")[item].clone()
}

fn first_piece_in_cap(ctx: &Context, cap: usize) -> usize {
    (0..NP).find(|&p| ctx.model.in_sig(p, cap)).expect("cap holds pieces")
}

/// Verifies every structural, metric, layout, and observation invariant of a built `TreeData`:
/// 1. Every pose in `trace` appears as exactly one occupied row with matching digest, piece link, and visit count.
/// 2. Every pose row's `h` equals `Tables::tree_facts` (from `rust/c600-jumble/src/observe.rs`).
/// 3. All pairwise drawn-tree distances between occupied pose rows equal exact `tree_facts(transpose(M_i) * M_j)`.
/// 4. Synthetic junctions have empty `piece` and `visits == 0`, and no unoccupied non-root junction has degree 2.
/// 5. Children of every node are strictly ordered by least descendant pose digest.
/// 6. Leaves have consecutive even `x = 0, 2, 4, ...` and internal nodes sit at `(min_leaf_x + max_leaf_x) / 2`.
/// 7. Edges form a valid rooted tree at row 0 with `parent < child` and `h(parent) <= h(child)`.
fn assert_tree_invariants(ctx: &Context, trace: &PoseTrace, tree: &TreeData) {
    let tables = observe::tables(ctx).expect("tables");
    assert_eq!(tree.algorithm_version, ALGORITHM_VERSION);
    assert_eq!(tree.piece, trace.piece);
    assert_eq!(tree.start_digest, trace.start_digest);
    assert_eq!(tree.coverage, trace.coverage);
    assert_eq!(tree.rows.len(), tree.costs.rows_emitted);
    assert_eq!(tree.edges.len(), tree.costs.edges_emitted);
    assert_eq!(tree.edges.len() + 1, tree.rows.len(), "a rooted tree has |V| - 1 edges");
    assert_eq!(tree.rows[0].h, 0, "root row must sit at height 0");

    // Build adjacency and verify tree topology.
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

    // Map pose_index -> row_index, verify occupied and synthetic row invariants.
    let mut pose_row: BTreeMap<usize, usize> = BTreeMap::new();
    for (idx, row) in tree.rows.iter().enumerate() {
        if row.synthetic {
            assert!(row.pose_index.is_none());
            assert!(row.pose_digest.is_none());
            assert!(row.piece.is_empty(), "synthetic junction must have empty piece link");
            assert_eq!(row.visits, 0, "synthetic junction must have zero visits");
            // Unoccupied degree-two chains must be collapsed: any non-root synthetic junction has >= 2 children.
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
            assert_eq!(row.piece, vec![trace.piece as u32]);
            assert_eq!(row.visits, trace.poses[pidx].visits.len() as u64);
            assert_eq!(row.pose_digest.as_deref(), Some(trace.poses[pidx].digest.as_str()));
            let (dl, dr, _, _) = tables.tree_facts(&trace.poses[pidx].matrix).expect("tree_facts");
            let expected_h = match tree.factor {
                TreeFactor::Left => dl,
                TreeFactor::Right => dr,
            };
            assert_eq!(row.h, expected_h as u64, "height must equal observe.rs tree_facts");
        }
    }
    assert_eq!(pose_row.len(), trace.poses.len(), "every distinct pose must appear in the tree");

    // Verify ALL pairwise drawn-tree distances equal exact tree_facts(transpose(M_i) * M_j).
    let transposes: Vec<Mat4> = trace.poses.iter().map(|p| transpose(&p.matrix)).collect();
    for i in 0..trace.poses.len() {
        let ri = pose_row[&i];
        assert_eq!(tree.drawn_tree_distance(ri, ri), Some(0));
        for j in (i + 1)..trace.poses.len() {
            let rj = pose_row[&j];
            let rel = matmul(&transposes[i], &trace.poses[j].matrix);
            let (dl, dr, _, _) = tables.tree_facts(&rel).expect("pairwise tree_facts");
            let exact_d = match tree.factor {
                TreeFactor::Left => dl,
                TreeFactor::Right => dr,
            } as u64;
            let drawn_d = tree.drawn_tree_distance(ri, rj).expect("connected tree");
            assert_eq!(
                drawn_d, exact_d,
                "drawn distance ({drawn_d}) != exact distance ({exact_d}) for poses ({i}, {j}) on {:?}",
                tree.factor
            );
            if exact_d == 0 {
                assert_eq!(
                    tree.rows[ri].vertex_id, tree.rows[rj].vertex_id,
                    "coincident poses ({i}, {j}) must share vertex_id"
                );
                assert_ne!(ri, rj, "distinct coincident poses remain separate marks");
            } else {
                assert_ne!(
                    tree.rows[ri].vertex_id, tree.rows[rj].vertex_id,
                    "poses at nonzero distance must not share vertex_id"
                );
            }
        }
    }

    // Verify child ordering by least descendant pose digest, and doubled-integer x coordinates.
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
            assert!(
                pair[0] < pair[1],
                "children of row {u} are not ordered by least descendant pose digest: {} vs {}",
                pair[0],
                pair[1]
            );
        }
        assert_eq!((min_x + max_x) % 2, 0);
        assert_eq!(
            tree.rows[u].x,
            (min_x + max_x) / 2,
            "internal row {u} x must be exact midpoint of outermost descendants"
        );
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
    assert_eq!(leaves_x, expected_leaves_x, "leaves must have consecutive even x coordinates");

    // Verify height record JSON shape matches DESIGN.md.
    let record = tree.height_record_json();
    assert_eq!(record.get("v"), Some(&Value::Int(1)));
    assert_eq!(record.get("layout"), Some(&Value::String("xy".into())));
    assert_eq!(record.get("kind"), Some(&Value::String("piece".into())));
    assert_eq!(record.get("x"), Some(&Value::String("x".into())));
    assert_eq!(record.get("y"), Some(&Value::String("h".into())));
    assert_eq!(record.get("value"), Some(&Value::String("h".into())));
    assert_eq!(record.get("size"), Some(&Value::String("visits".into())));
    assert_eq!(record.get("label"), Some(&Value::String("name".into())));
    assert_eq!(record.get("link"), Some(&Value::String("piece".into())));
    if tree.coverage.complete {
        assert_eq!(record.get("status"), Some(&Value::String(String::new())));
    } else {
        let st = record.get("status").and_then(Value::as_str).expect("status string");
        assert!(!st.is_empty(), "incomplete coverage must not have empty status");
    }
    let json_rows = record.get("rows").and_then(Value::as_array).expect("rows array");
    assert_eq!(json_rows.len(), tree.rows.len());
    for row in json_rows {
        let obj = row.as_object().expect("row object");
        assert_eq!(obj.len(), 5);
        for key in ["h", "name", "piece", "visits", "x"] {
            assert!(obj.contains_key(key), "missing key {key}");
        }
    }
}

#[test]
fn real_state_solved() {
    let s = setup();
    let solved = State::new(Some(s.menu_ia.clone()));
    let trace = collect_poses(&s.ctx, 0, &[], &solved).expect("solved trace");
    assert_eq!(trace.poses.len(), 1);
    assert_eq!(trace.visit_sequence, vec![0]);
    assert_eq!(trace.poses[0].visits, vec![0]);
    assert_eq!(trace.poses[0].lattice_kidx, Some(0));
    assert!(trace.coverage.complete);
    assert_eq!(trace.coverage.visited_prefixes, 1);

    for factor in [TreeFactor::Left, TreeFactor::Right] {
        let tree = tree_rows(&s.ctx, &trace, factor).expect("tree");
        assert_tree_invariants(&s.ctx, &trace, &tree);
        assert_eq!(tree.rows.len(), 1);
        assert_eq!(tree.edges.len(), 0);
        assert_eq!((tree.rows[0].h, tree.rows[0].x, tree.rows[0].visits), (0, 0, 1));
    }
    // Check agreement with observe::heights.
    let h = observe::heights(&s.ctx, &solved).expect("heights");
    assert_eq!(h.get("max_left_height"), Some(&Value::Int(0)));
}

#[test]
fn real_state_one_admitted_twist() {
    let s = setup();
    let solved = State::new(Some(s.menu_ia.clone()));
    let cap0 = s.menu_ia.for_cap(&s.ctx, 0).expect("cap 0");
    let j1 = (0..cap0.len()).find(|&i| cap0[i].kidx.is_none()).expect("jumble twist");
    let piece = first_piece_in_cap(&s.ctx, 0);

    let trace = collect_poses(&s.ctx, piece, &[cap0[j1].clone()], &solved).expect("one twist");
    assert!(trace.coverage.complete);
    assert_eq!(trace.coverage.admitted_steps, 1);
    assert_eq!(trace.coverage.visited_prefixes, 2);
    assert_eq!(trace.poses.len(), 2);

    // Left tree: h=0 -> h=2, unoccupied h=1 vertex collapsed.
    let left = tree_rows(&s.ctx, &trace, TreeFactor::Left).expect("left tree");
    assert_tree_invariants(&s.ctx, &trace, &left);
    assert_eq!(left.rows.len(), 2);
    assert_eq!(left.edges, vec![[0, 1]]);
    assert_eq!((left.rows[0].h, left.rows[1].h), (0, 2));
    assert_eq!((left.rows[0].x, left.rows[1].x), (0, 0));

    // Right tree: I_a keeps right height at 0, so both distinct poses share vertex v0 at h=0.
    let right = tree_rows(&s.ctx, &trace, TreeFactor::Right).expect("right tree");
    assert_tree_invariants(&s.ctx, &trace, &right);
    assert_eq!(right.rows.len(), 3, "shared root hub + 2 coincident pose marks");
    assert!(right.rows[0].synthetic);
    assert_eq!((right.rows[0].h, right.rows[0].x, right.rows[0].visits), (0, 1, 0));
    assert_eq!((right.rows[1].h, right.rows[1].x), (0, 0));
    assert_eq!((right.rows[2].h, right.rows[2].x), (0, 2));
    assert_eq!(right.rows[1].vertex_id, right.rows[2].vertex_id);
    assert_eq!(right.drawn_tree_distance(1, 2), Some(0));

    // Agreement with observe::heights on the resulting state.
    let mut after = solved.clone();
    assert_eq!(after.apply(&s.ctx, &cap0[j1], None, &[]).unwrap().status, Status::Admissible);
    let heights = observe::heights(&s.ctx, &after).expect("heights");
    assert_eq!(heights.get("max_left_height"), Some(&Value::Int(2)));
    let pose_key = matrix_compact(&trace.poses[1].matrix);
    let entry = heights.get("poses").and_then(|p| p.get(&pose_key)).expect("pose in observe::heights");
    assert_eq!(entry.get("heights"), Some(&Value::Array(vec![Value::Int(2), Value::Int(0)])));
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
            let (d12, _, _, _) = tables.tree_facts(&matmul(&transpose(&cap0[j1].matrix), &cap0[k].matrix)).unwrap();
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

    // Go to height 2 and back to solved: [j1, j1_inv].
    let back_word = vec![cap0[j1].clone(), cap0[j1_inv].clone()];
    let back_trace = collect_poses(&s.ctx, piece, &back_word, &solved).expect("back trace");
    assert_eq!(back_trace.poses.len(), 2);
    assert_eq!(back_trace.visit_sequence, vec![0, 1, 0]);
    assert_eq!(back_trace.poses[0].visits, vec![0, 2]);
    assert_eq!(back_trace.poses[1].visits, vec![1]);
    let back_tree = tree_rows(&s.ctx, &back_trace, TreeFactor::Left).expect("back tree");
    assert_tree_invariants(&s.ctx, &back_trace, &back_tree);
    assert_eq!(back_tree.rows.len(), 2);
    assert_eq!(back_tree.rows[0].visits, 2);
    assert_eq!(back_tree.rows[1].visits, 1);

    // Go to two distinct height-2 vertices on the SAME first branch and back each time:
    // synthetic branch junction must appear at height 1 with empty piece and 0 visits.
    let fork_word = vec![cap0[j1].clone(), cap0[j1_inv].clone(), cap0[j2].clone(), cap0[j2_inv].clone()];
    let fork_trace = collect_poses(&s.ctx, piece, &fork_word, &solved).expect("fork trace");
    assert_eq!(fork_trace.poses.len(), 3);
    assert_eq!(fork_trace.poses[0].visits, vec![0, 2, 4]);
    let fork_tree = tree_rows(&s.ctx, &fork_trace, TreeFactor::Left).expect("fork tree");
    assert_tree_invariants(&s.ctx, &fork_trace, &fork_tree);
    assert_eq!(fork_tree.rows.len(), 4, "root(h=0) -> synthetic(h=1) -> two height-2 leaves");
    assert_eq!(fork_tree.edges, vec![[0, 1], [1, 2], [1, 3]]);
    assert_eq!((fork_tree.rows[0].h, fork_tree.rows[0].x, fork_tree.rows[0].visits), (0, 1, 3));
    assert!(fork_tree.rows[1].synthetic);
    assert_eq!((fork_tree.rows[1].h, fork_tree.rows[1].x, fork_tree.rows[1].visits), (1, 1, 0));
    assert_eq!((fork_tree.rows[2].h, fork_tree.rows[2].x), (2, 0));
    assert_eq!((fork_tree.rows[3].h, fork_tree.rows[3].x), (2, 2));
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

    // 100 scramble twists + 177 descent twists = 277 real witnessed twists.
    let mut word: Vec<Twist> = Vec::with_capacity(history.len() + moves.len());
    for entry in history.iter().chain(moves.iter()) {
        let pair = entry.as_array().expect("[cap, item]");
        word.push(ia_twist(s, pair[0].as_i64().unwrap() as usize, pair[1].as_i64().unwrap() as usize));
    }
    assert_eq!(word.len(), 277);

    // Replay the 100-twist scramble once to pick a real piece that reaches height 4.
    let solved = State::new(Some(s.menu_ia.clone()));
    let mut st = solved.clone();
    for twist in &word[..history.len()] {
        assert_eq!(st.apply(&s.ctx, twist, None, &[]).unwrap().status, Status::Admissible);
    }
    let piece = (0..NP)
        .find(|&p| {
            let m = st.pose_matrix(&s.ctx, st.pose_ids()[p]);
            tables.tree_facts(m).unwrap().0 == 4
        })
        .expect("a piece at height 4 after ia-k100-s7102 scramble");

    let trace = collect_poses(&s.ctx, piece, &word, &solved).expect("census trace");
    assert!(trace.coverage.complete);
    assert_eq!(trace.coverage.admitted_steps, 277);
    assert_eq!(trace.coverage.visited_prefixes, 278);
    assert!(trace.poses.len() >= 4, "piece must visit multiple distinct poses");

    for factor in [TreeFactor::Left, TreeFactor::Right] {
        let tree = tree_rows(&s.ctx, &trace, factor).expect("census tree");
        assert_tree_invariants(&s.ctx, &trace, &tree);
        if factor == TreeFactor::Left {
            let max_h = tree.rows.iter().map(|r| r.h).max().unwrap_or(0);
            assert!(max_h >= 4, "piece must reach height 4 in drawn left tree, got {max_h}");
        }
    }

    // Confirm final pose height matches observe::heights on the full 277-twist end state.
    for twist in &word[history.len()..] {
        assert_eq!(st.apply(&s.ctx, twist, None, &[]).unwrap().status, Status::Admissible);
    }
    let end_heights = observe::heights(&s.ctx, &st).expect("observe::heights");
    let last_pose = &trace.poses[*trace.visit_sequence.last().unwrap()];
    let end_key = matrix_compact(&last_pose.matrix);
    let end_entry = end_heights.get("poses").and_then(|p| p.get(&end_key)).expect("final pose in observe::heights");
    let left_tree = tree_rows(&s.ctx, &trace, TreeFactor::Left).unwrap();
    let last_row = left_tree
        .rows
        .iter()
        .find(|r| r.pose_digest.as_deref() == Some(last_pose.digest.as_str()))
        .expect("final pose row");
    assert_eq!(
        end_entry.get("heights").and_then(Value::as_array).and_then(|a| a.first()).and_then(Value::as_i64),
        Some(last_row.h as i64)
    );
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

        // Find a piece whose final pose has nonzero height on the expected factor(s).
        let mut st = solved.clone();
        for tw in &word {
            assert_eq!(st.apply(&s.ctx, tw, None, &[]).unwrap().status, Status::Admissible);
        }
        let tables = observe::tables(&s.ctx).unwrap();
        let piece = (0..NP)
            .find(|&p| {
                let (dl, dr, _, _) = tables.tree_facts(st.pose_matrix(&s.ctx, st.pose_ids()[p])).unwrap();
                (!want_left_pos || dl > 0) && (!want_right_pos || dr > 0)
            })
            .expect("piece with nonzero target heights");

        let trace = collect_poses(&s.ctx, piece, &word, &solved).expect("fixture trace");
        assert!(trace.coverage.complete);
        let left = tree_rows(&s.ctx, &trace, TreeFactor::Left).expect("left");
        let right = tree_rows(&s.ctx, &trace, TreeFactor::Right).expect("right");
        assert_tree_invariants(&s.ctx, &trace, &left);
        assert_tree_invariants(&s.ctx, &trace, &right);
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

    // Visits: I (h=0), g1 (h=2), I (revisit), k (h=0, distinct from I), g1*k (h=2, distinct from g1, same left vertex!).
    let word = vec![cap0[j1].clone(), cap0[j1_inv].clone(), cap0[retained].clone(), cap0[j1].clone()];
    let trace = collect_poses(&s.ctx, piece, &word, &solved).expect("coincident trace");
    assert_eq!(trace.poses.len(), 4);

    let tree = tree_rows(&s.ctx, &trace, TreeFactor::Left).expect("left tree");
    assert_tree_invariants(&s.ctx, &trace, &tree);

    // Both h=0 poses share vertex_id; both h=2 poses share another vertex_id.
    let by_h0: Vec<_> = tree.rows.iter().filter(|r| !r.synthetic && r.h == 0).collect();
    let by_h2: Vec<_> = tree.rows.iter().filter(|r| !r.synthetic && r.h == 2).collect();
    assert_eq!(by_h0.len(), 2);
    assert_eq!(by_h2.len(), 2);
    assert_eq!(by_h0[0].vertex_id, by_h0[1].vertex_id);
    assert_eq!(by_h2[0].vertex_id, by_h2[1].vertex_id);
    assert_ne!(by_h0[0].vertex_id, by_h2[0].vertex_id);
    assert!(by_h0[0].pose_digest < by_h0[1].pose_digest);
    assert!(by_h2[0].pose_digest < by_h2[1].pose_digest);

    // Reversing the order of poses in `PoseTrace` must produce identical drawing JSON (canonical order!).
    let mut reversed = trace.clone();
    reversed.poses.reverse();
    let tree_rev = tree_rows(&s.ctx, &reversed, TreeFactor::Left).expect("reversed trace tree");
    assert_eq!(tree.height_record_json(), tree_rev.height_record_json());
    assert_eq!(tree.edges, tree_rev.edges);
}

#[test]
fn refused_prefix_stops_early_and_reports_coverage() {
    let s = setup();
    let solved = State::new(Some(s.menu_ia.clone()));
    let cap0 = s.menu_ia.for_cap(&s.ctx, 0).expect("cap 0");
    let j1 = (0..cap0.len()).find(|&i| cap0[i].kidx.is_none()).unwrap();
    let piece = first_piece_in_cap(&s.ctx, 0);

    // Apply one jumble twist to find a cap that becomes blocked.
    let mut after1 = solved.clone();
    assert_eq!(after1.apply(&s.ctx, &cap0[j1], None, &[]).unwrap().status, Status::Admissible);
    let grips: Vec<usize> = (0..c600_jumble::model::POLES).collect();
    let statuses = after1.survey(&s.ctx, &grips, None).expect("survey");
    let blocked_cap = statuses.iter().position(|&st| st == Status::Blocked).expect("blocked cap");
    let blocked_twist = ia_twist(s, blocked_cap, 1);

    // Word: [admissible, blocked, admissible_after_refusal].
    let word = vec![cap0[j1].clone(), blocked_twist, cap0[j1].clone()];
    let trace = collect_poses(&s.ctx, piece, &word, &solved).expect("stops cleanly at refused step");
    assert!(!trace.coverage.complete);
    assert_eq!(trace.coverage.word_len, 3);
    assert_eq!(trace.coverage.admitted_steps, 1);
    assert_eq!(trace.coverage.visited_prefixes, 2);
    let stop = trace.coverage.stopped_at.as_ref().expect("stopped_at");
    assert_eq!(stop.step_index, 1);
    assert_eq!(stop.grip, blocked_cap);
    assert_eq!(stop.status, Status::Blocked);
    assert_eq!(trace.poses.len(), 2, "step after refusal must not execute");

    let tree = tree_rows(&s.ctx, &trace, TreeFactor::Left).expect("partial tree");
    assert_tree_invariants(&s.ctx, &trace, &tree);
    assert!(!tree.coverage.complete);
    assert_eq!(tree.status_text(), "stopped_at_step_1:blocked");
    let run = tree.run_record_json();
    assert_eq!(run.get("coverage").and_then(|c| c.get("complete")), Some(&Value::Bool(false)));

    // Off-menu twist in a menu-pinned state also refuses cleanly at step 0.
    let omega = [Q5::int(2), Q5::int(0), Q5::int(0)];
    let off_menu = Twist::new(&s.ctx, 0, twist::cayley_matrix(&s.ctx.model.poles[0], &omega, &s.ctx.model.nn))
        .expect("off-menu rotation");
    let off_trace = collect_poses(&s.ctx, piece, &[off_menu], &solved).expect("off-menu stop");
    assert!(!off_trace.coverage.complete);
    assert_eq!(off_trace.coverage.admitted_steps, 0);
    assert_eq!(off_trace.coverage.visited_prefixes, 1);
    assert_eq!(off_trace.coverage.stopped_at.as_ref().unwrap().status, Status::Invalid);
}

#[test]
fn bounds_and_invalid_inputs_return_typed_refusals() {
    let s = setup();
    let solved = State::new(Some(s.menu_ia.clone()));
    let id_twist = ia_twist(s, 0, 0);
    assert_eq!(*id_twist.matrix, identity4());

    // 1. Out-of-range piece.
    assert_eq!(
        collect_poses(&s.ctx, NP, &[], &solved),
        Err(PoseInputRefusal::InvalidPiece { piece: NP, max: NP - 1 })
    );

    // 2. Prefix bound: 4,095 twists = 4,096 prefixes is admitted; 4,096 twists = 4,097 prefixes is refused.
    let ok_word = vec![id_twist.clone(); MAX_PREFIXES - 1];
    let ok_trace = collect_poses(&s.ctx, 0, &ok_word, &solved).expect("4096 prefixes admitted");
    assert_eq!(ok_trace.coverage.visited_prefixes, MAX_PREFIXES);
    assert_eq!(ok_trace.poses.len(), 1);
    assert_eq!(ok_trace.poses[0].visits.len(), MAX_PREFIXES);

    let over_word = vec![id_twist; MAX_PREFIXES];
    assert_eq!(
        collect_poses(&s.ctx, 0, &over_word, &solved),
        Err(PoseInputRefusal::PrefixLimitExceeded {
            limit: MAX_PREFIXES,
            requested_prefixes: MAX_PREFIXES + 1,
        })
    );

    // 3. Empty trace refused by tree_rows.
    let empty = PoseTrace {
        piece: 0,
        start_digest: solved.digest(&s.ctx),
        poses: Vec::new(),
        visit_sequence: Vec::new(),
        coverage: Coverage {
            word_len: 0,
            admitted_steps: 0,
            visited_prefixes: 0,
            complete: true,
            stopped_at: None,
        },
    };
    assert_eq!(tree_rows(&s.ctx, &empty, TreeFactor::Left), Err(PoseInputRefusal::EmptyTrace));

    // 4. Distinct pose bound (256 admitted, 257 refused): build a retained-only I_a word that moves a multi-cap piece
    //    through 257 distinct K+ poses (all admissible; retained twists never straddle any cut).
    let piece0 = (0..NP)
        .find(|&p| s.ctx.model.signature(p).len() >= 4)
        .expect("multi-cap piece");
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
                    assert_eq!(probe.pose_of(piece0).kidx(), Some(next_k));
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
        assert!(advanced, "must find 257 distinct K+ poses via piece 0's current caps");
    }
    assert_eq!(stream_word.len(), MAX_DISTINCT_POSES);

    // First 255 twists => 256 distinct poses: admitted!
    let at_limit = collect_poses(&s.ctx, piece0, &stream_word[..MAX_DISTINCT_POSES - 1], &solved)
        .expect("256 distinct poses admitted");
    assert_eq!(at_limit.poses.len(), MAX_DISTINCT_POSES);
    let tree_at_limit = tree_rows(&s.ctx, &at_limit, TreeFactor::Left).expect("tree at 256 poses");
    assert_eq!(tree_at_limit.costs.distinct_poses, MAX_DISTINCT_POSES);

    // All 256 twists => 257th distinct pose at prefix 256: typed refusal!
    assert_eq!(
        collect_poses(&s.ctx, piece0, &stream_word, &solved),
        Err(PoseInputRefusal::DistinctPoseLimitExceeded {
            limit: MAX_DISTINCT_POSES,
            prefix_index: MAX_DISTINCT_POSES,
            distinct_seen: MAX_DISTINCT_POSES + 1,
        })
    );

    // tree_rows also refuses an over-limit PoseTrace directly.
    let mut over_trace = at_limit.clone();
    over_trace.poses.push(CollectedPose {
        id: MAX_DISTINCT_POSES,
        matrix: identity4(),
        digest: "f".repeat(64),
        lattice_kidx: Some(0),
        visits: vec![MAX_DISTINCT_POSES],
    });
    assert_eq!(
        tree_rows(&s.ctx, &over_trace, TreeFactor::Left),
        Err(PoseInputRefusal::DistinctPoseLimitExceeded {
            limit: MAX_DISTINCT_POSES,
            prefix_index: MAX_DISTINCT_POSES - 1,
            distinct_seen: MAX_DISTINCT_POSES + 1,
        })
    );
}

/// Release-build measurement for 256 real distinct off-lattice poses across heights 0, 2, 4, 6 (from census scramble
/// ia-k1000-s7103). Run with:
///   cargo test --release --manifest-path renderer/bridge/Cargo.toml -p c600-shell-host --test pose_input benchmark_256_real_poses -- --ignored --nocapture
#[test]
#[ignore]
fn benchmark_256_real_poses() {
    use std::time::Instant;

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
    assert_eq!(distinct.len(), MAX_DISTINCT_POSES, "expected 256 distinct real poses");

    let poses: Vec<CollectedPose> = distinct
        .into_iter()
        .enumerate()
        .map(|(id, (matrix, lattice_kidx))| {
            let key = matrix_compact(&matrix);
            let digest = c600_digest::sha256_hex(key.as_bytes());
            CollectedPose { id, matrix, digest, lattice_kidx, visits: vec![id] }
        })
        .collect();
    let trace = PoseTrace {
        piece: 0,
        start_digest: st.digest(&s.ctx),
        poses,
        visit_sequence: (0..MAX_DISTINCT_POSES).collect(),
        coverage: Coverage {
            word_len: MAX_DISTINCT_POSES - 1,
            admitted_steps: MAX_DISTINCT_POSES - 1,
            visited_prefixes: MAX_DISTINCT_POSES,
            complete: true,
            stopped_at: None,
        },
    };

    // Warm up observation tables once (they are cached per Context).
    let _ = observe::tables(&s.ctx).expect("tables");

    let t0 = Instant::now();
    let tree = tree_rows(&s.ctx, &trace, TreeFactor::Left).expect("256-pose tree");
    let elapsed = t0.elapsed();

    let max_h = tree.rows.iter().map(|r| r.h).max().unwrap_or(0);
    // Estimate heap footprint of PoseTrace + TreeData (including BigInt buffers in Q5 matrices).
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
    let trace_bytes = std::mem::size_of::<PoseTrace>()
        + trace.poses.capacity() * std::mem::size_of::<CollectedPose>()
        + trace
            .poses
            .iter()
            .map(|p| p.digest.capacity() + p.visits.capacity() * std::mem::size_of::<usize>() + bigint_bytes(&p.matrix))
            .sum::<usize>()
        + trace.visit_sequence.capacity() * std::mem::size_of::<usize>();
    let tree_bytes = std::mem::size_of::<TreeData>()
        + tree.rows.capacity() * std::mem::size_of::<c600_shell_host::panels::pose_input::TreeRow>()
        + tree
            .rows
            .iter()
            .map(|r| r.name.capacity() + r.piece.capacity() * 4 + r.pose_digest.as_ref().map_or(0, |d| d.capacity()))
            .sum::<usize>()
        + tree.edges.capacity() * std::mem::size_of::<[usize; 2]>();
    let json_bytes = tree.run_record_json().canonical().len();

    // Also measure collect_poses streaming at the 4,096-prefix bound (identity twists).
    let solved = State::new(Some(s.menu_ia.clone()));
    let id_tw = ia_twist(s, 0, 0);
    let max_word = vec![id_tw; MAX_PREFIXES - 1];
    let t_collect = Instant::now();
    let ctrace = collect_poses(&s.ctx, 0, &max_word, &solved).expect("4096 prefixes");
    let collect_ms = t_collect.elapsed().as_secs_f64() * 1000.0;
    assert_eq!(ctrace.coverage.visited_prefixes, MAX_PREFIXES);

    eprintln!(
        "BENCH_256_POSES: tree_rows_ms={:.2} collect_4096_ms={:.2} max_h={} distinct_vertices={} pairwise_tree_facts_calls={} rows={} edges={} trace_bytes={} tree_bytes={} run_record_json_bytes={}",
        elapsed.as_secs_f64() * 1000.0,
        collect_ms,
        max_h,
        tree.costs.distinct_vertices,
        tree.costs.pairwise_tree_facts_calls,
        tree.costs.rows_emitted,
        tree.costs.edges_emitted,
        trace_bytes,
        tree_bytes,
        json_bytes,
    );

    assert_tree_invariants(&s.ctx, &trace, &tree);
}
