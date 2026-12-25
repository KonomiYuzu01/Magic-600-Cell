//! Completion tests for the rigid jumbling puzzle (Part C):
//! - Exact identity pose requirement (including fixed cell centres turned in place).
//! - Off-lattice pieces are never colour-home and carry `stands: None, issue: OffLattice`.
//! - Collision-free lattice states agree with `c600-kernel::completion` on `colours_restored` and per-orbit
//!   `colour_home` across solved, random retained turns, and the 234-letter colour-restored 3-cycle word.
//! - Synthetic colliding lattice tables are never called `colours_restored`.
//! - Verification on the recorded `wj-I_a.json`, `wj-I_b.json`, and `wj-S4.json` fixtures.

use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};

use c600_jumble::completion::{self, PieceIssue};
use c600_jumble::levels::{self, Partial};
use c600_jumble::model::NP;
use c600_jumble::state::{State, Status};
use c600_jumble::twist::{Menu, Twist};
use c600_jumble::Context;
use c600_kernel::completion as full_completion;
use c600_kernel::json::{self, Value};
use c600_kernel::Kernel;

fn repository() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..")
}

fn ctx() -> &'static Context {
    static CTX: OnceLock<Context> = OnceLock::new();
    CTX.get_or_init(|| Context::load(&repository().join("assets")).expect("jumbling model loads"))
}

fn kernel() -> &'static Kernel {
    static KERNEL: OnceLock<Kernel> = OnceLock::new();
    KERNEL.get_or_init(|| Kernel::load(&repository().join("assets")).expect("kernel loads"))
}

fn apply_retained_word(ctx: &Context, state: &mut State, word: &[i32]) {
    for &letter in word {
        let g = (letter.unsigned_abs() - 1) as usize;
        let cap = g / 2;
        let mut k = ctx.kplus.gen_idx[g];
        if letter < 0 {
            k = ctx.kplus.inv[k as usize];
        }
        let twist = Twist {
            grip: cap,
            matrix: Arc::new(ctx.kplus.matrix(k, &ctx.model).clone()),
            kidx: Some(k),
        };
        let outcome = state.apply(ctx, &twist, None, &[]).expect("no engine error");
        assert_eq!(outcome.status, Status::Admissible, "retained letter {letter} must be admissible");
    }
}

#[test]
fn solved_state_is_complete_and_colours_restored() {
    let ctx = ctx();
    let state = State::new(None);
    let facts = completion::facts(ctx, &state).unwrap();
    assert!(facts.complete);
    assert!(facts.colours_restored);
    assert_eq!(facts.left, 0);
    assert_eq!(facts.off_lattice, 0);
    assert_eq!(facts.totals.pieces, NP);
    assert_eq!(facts.totals.home, NP);
    assert_eq!(facts.totals.colour_home, NP);
    assert!(completion::left_pieces(ctx, &state).unwrap().is_empty());
}

/// Turning a single fixed cell centre by a non-identity element of A4_0 leaves projected labels equal to
/// solved (so Part A calls it complete and colour-restored), whereas Part C requires the exact identity pose:
/// `complete` is false, `left == 1` (the centre, `TurnedInPlace`), and `colours_restored` matches Part A (true).
#[test]
fn turned_centre_is_not_complete_at_pose_level_but_colours_restored_matches_full() {
    let ctx = ctx();
    let kernel = kernel();

    let centre = *ctx
        .model
        .centre_pieces
        .iter()
        .find(|&&p| ctx.model.signature(p as usize) == [0])
        .expect("cell 0 centre");
    let k = *ctx.kplus.a4(0).iter().find(|&&k| k != 0).expect("non-identity element of A4_0");

    // Build a raw lattice state where only `centre` has pose K(k) and every other piece has K(0).
    let mut pose_ids = vec![0u32; NP];
    pose_ids[centre as usize] = 1;
    let raw_bytes: Vec<u8> = pose_ids.iter().flat_map(|id| id.to_le_bytes()).collect();
    let record = json::object([
        ("pose_table", Value::Array(vec![
            json::object([("k", Value::Int(0))]),
            json::object([("k", Value::Int(k as i64))]),
        ])),
        ("pose_ids", json::object([
            ("encoding", Value::String("u32le-base64".into())),
            ("count", Value::Int(NP as i64)),
            ("sha256", Value::String(c600_digest::sha256_hex(&raw_bytes))),
            ("data", Value::String(c600_jumble::b64::encode(&raw_bytes))),
        ])),
    ]);
    let state = State::from_record(ctx, None, &record).expect("valid synthetic lattice state");

    let j_facts = completion::facts(ctx, &state).unwrap();
    assert!(!j_facts.complete, "non-identity pose is never complete");
    assert!(j_facts.colours_restored, "every sticker stays in its home cell");
    assert_eq!(j_facts.left, 1);
    assert_eq!(j_facts.off_lattice, 0);
    assert_eq!(j_facts.totals.turned_in_place, 1);
    assert_eq!(j_facts.totals.position_wrong, 0);

    let left = completion::left_pieces(ctx, &state).unwrap();
    assert_eq!(left.len(), 1);
    assert_eq!(left[0].piece, centre as usize);
    assert_eq!(left[0].orbit, -1);
    assert_eq!(left[0].stands, Some(centre as usize));
    assert_eq!(left[0].belongs, centre as usize);
    assert_eq!(left[0].issue, PieceIssue::TurnedInPlace);

    // Project to labels and compare with Part A: labels are identity, so Part A agrees on colours_restored.
    let Partial::Total(proj) = levels::labels(ctx, &state).unwrap() else {
        panic!("collision-free lattice state must have total labels");
    };
    let k_facts = full_completion::facts_from_labels(kernel, &proj.labels).unwrap();
    assert!(k_facts.complete);
    assert_eq!(j_facts.colours_restored, k_facts.colours_restored);
    for (jr, kr) in j_facts.orbits.iter().zip(&k_facts.orbits) {
        assert_eq!(jr.orbit, kr.orbit);
        assert_eq!(jr.colour_home, kr.colour_home);
    }
}

/// On lattice states (single retained turn, 10 retained turns, and the 234-letter colour-restored 3-cycle),
/// Part C agrees with Part A on `colours_restored` and on every orbit's `colour_home` count.
#[test]
fn lattice_states_agree_with_full_completion_on_same_labels() {
    let ctx = ctx();
    let kernel = kernel();

    // 1. After 1 retained turn.
    let mut s1 = State::new(None);
    apply_retained_word(ctx, &mut s1, &[1]);

    // 2. After 10 retained turns.
    let mut s10 = State::new(None);
    apply_retained_word(ctx, &mut s10, &[1, -2, 17, 233, -64, 511, 777, -1000, 42, -9]);

    // 3. After the explicit 234-letter orbit-33 colour-restored 3-cycle word.
    let recipe_text = r#"[
        {"kind": "star", "orbit": 33, "node": 132, "sign": -1},
        {"kind": "star", "orbit": 33, "node": 0,   "sign":  1},
        {"kind": "star", "orbit": 33, "node": 31,  "sign": -1},
        {"kind": "star", "orbit": 33, "node": 132, "sign":  1}
    ]"#;
    let recipe = kernel.recipe(&json::parse(recipe_text.as_bytes()).unwrap()).unwrap();
    let word = kernel.letters(&recipe).unwrap();
    assert_eq!(word.len(), 234);
    let mut s_col = State::new(None);
    apply_retained_word(ctx, &mut s_col, &word);

    for (tag, state, expect_colours) in [
        ("after_1", &s1, false),
        ("after_10", &s10, false),
        ("colour_restored_3_cycle", &s_col, true),
    ] {
        let j_facts = completion::facts(ctx, state).unwrap();
        let Partial::Total(proj) = levels::labels(ctx, state).unwrap() else {
            panic!("{tag}: lattice state must have total labels");
        };
        let k_facts = full_completion::facts_from_labels(kernel, &proj.labels).unwrap();

        assert_eq!(j_facts.off_lattice, 0, "{tag}");
        assert!(!j_facts.complete, "{tag}");
        assert_eq!(j_facts.colours_restored, expect_colours, "{tag}");
        assert_eq!(j_facts.colours_restored, k_facts.colours_restored, "{tag}: colours_restored");
        assert_eq!(j_facts.totals.colour_home, k_facts.totals.colour_home, "{tag}: total colour_home");
        for (jr, kr) in j_facts.orbits.iter().zip(&k_facts.orbits) {
            assert_eq!(jr.orbit, kr.orbit, "{tag}");
            assert_eq!(jr.pieces, kr.pieces, "{tag} orbit {}", jr.orbit);
            assert_eq!(jr.colour_home, kr.colour_home, "{tag} orbit {}", jr.orbit);
        }

        let left = completion::left_pieces(ctx, state).unwrap();
        assert_eq!(left.len(), j_facts.left, "{tag}: left length");
        assert!(left.windows(2).all(|w| w[0].piece < w[1].piece), "{tag}: sorted unique");
        assert!(left.iter().all(|p| p.stands.is_some() && p.issue != PieceIssue::OffLattice), "{tag}");
    }
}

/// A synthetic raw lattice table with colliding pieces in the same cell is never called colours-restored.
#[test]
fn colliding_raw_lattice_table_is_not_colours_restored() {
    let ctx = ctx();
    let tables = levels::tables(ctx).unwrap();

    // Pick a piece `p` in cell 0 (1 host cell = 0) and a non-identity `k` in A4_0 that moves `p` to another piece `q`
    // in cell 0; leaving `q` at K(0) and setting `p` to K(k) makes both fix cell 0 while colliding in chamber `q`.
    let k = *ctx.kplus.a4(0).iter().find(|&&k| k != 0).unwrap();
    let p = (0..NP)
        .find(|&p| ctx.model.hosts(p) == [0] && tables.image(ctx, p, k) as usize != p)
        .expect("a cell-0 piece moved by A4_0");

    let mut pose_ids = vec![0u32; NP];
    pose_ids[p] = 1;
    let raw_bytes: Vec<u8> = pose_ids.iter().flat_map(|id| id.to_le_bytes()).collect();
    let record = json::object([
        ("pose_table", Value::Array(vec![
            json::object([("k", Value::Int(0))]),
            json::object([("k", Value::Int(k as i64))]),
        ])),
        ("pose_ids", json::object([
            ("encoding", Value::String("u32le-base64".into())),
            ("count", Value::Int(NP as i64)),
            ("sha256", Value::String(c600_digest::sha256_hex(&raw_bytes))),
            ("data", Value::String(c600_jumble::b64::encode(&raw_bytes))),
        ])),
    ]);
    let state = State::from_record(ctx, None, &record).unwrap();
    let facts = completion::facts(ctx, &state).unwrap();
    assert_eq!(facts.off_lattice, 0);
    assert!(!facts.complete);
    assert!(!facts.colours_restored, "colliding lattice state must not be colours_restored");
}

/// Off-lattice states from `wj-I_a.json`: off-lattice pieces are never colour-home and appear with `OffLattice`.
#[test]
fn off_lattice_state_from_wj_fixture_is_never_colour_home() {
    let ctx = ctx();
    let raw = std::fs::read(repository().join("research/jumbling/fixtures/wj-I_a.json")).expect("wj-I_a.json");
    let fixture = json::parse(&raw).expect("JSON");
    let menu = Arc::new(Menu::from_record(ctx, fixture.get("menu").unwrap()).unwrap());
    let records = fixture.get("journal").and_then(|j| j.get("records")).and_then(Value::as_array).unwrap();

    let mut state = State::new(Some(menu));
    for record in &records[..3] {
        let twist = Twist::from_record(ctx, record).unwrap();
        let outcome = state.apply(ctx, &twist, None, &[]).unwrap();
        assert_eq!(outcome.status, Status::Admissible);
    }

    let facts = completion::facts(ctx, &state).unwrap();
    assert!(facts.off_lattice > 0);
    assert_eq!(facts.off_lattice, state.off_lattice_count());
    assert!(!facts.complete);
    assert!(!facts.colours_restored);
    assert_eq!(facts.left, state.moved_count());
    assert_eq!(
        facts.totals.home + facts.totals.position_wrong + facts.totals.turned_in_place + facts.totals.off_lattice,
        NP
    );
    assert!(facts.totals.colour_home <= NP - facts.off_lattice);

    let left = completion::left_pieces(ctx, &state).unwrap();
    assert_eq!(left.len(), facts.left);
    assert!(left.windows(2).all(|w| w[0].piece < w[1].piece));
    let off_in_list = left.iter().filter(|p| p.issue == PieceIssue::OffLattice && p.stands.is_none()).count();
    assert_eq!(off_in_list, facts.off_lattice);
}

/// Release measurement (Part C): `completion::facts` and `completion::left_pieces` on all `wj-*.json` end states
/// and on the `ej_words.json` states (`EJ4`, `EJ6`, `EJ8`).
#[test]
#[ignore]
fn measure_release_recorded_states() {
    use std::time::Instant;

    let ctx = ctx();
    let fmt_ms = |ns: u128| format!("{}.{:03}", ns / 1_000_000, (ns % 1_000_000) / 1_000);
    let median = |v: &[u128]| {
        if v.len() % 2 == 1 { v[v.len() / 2] } else { (v[v.len() / 2 - 1] + v[v.len() / 2]) / 2 }
    };

    let measure = |label: &str, state: &State| {
        let _ = completion::facts(ctx, state).unwrap();
        let _ = completion::left_pieces(ctx, state).unwrap();
        let runs = 20usize;
        let mut facts_ns = Vec::with_capacity(runs);
        let mut left_ns = Vec::with_capacity(runs);
        let mut last_facts = None;
        for _ in 0..runs {
            let t0 = Instant::now();
            let f = completion::facts(ctx, state).unwrap();
            facts_ns.push(t0.elapsed().as_nanos());
            last_facts = Some(f);

            let t1 = Instant::now();
            let l = completion::left_pieces(ctx, state).unwrap();
            left_ns.push(t1.elapsed().as_nanos());
            assert_eq!(l.len(), last_facts.as_ref().unwrap().left);
        }
        facts_ns.sort_unstable();
        left_ns.sort_unstable();
        let f = last_facts.unwrap();
        println!(
            "jumble_{label}: poses={} off={} left={} | facts median={} ms worst={} ms | left_pieces median={} ms worst={} ms",
            state.poses().len(),
            f.off_lattice,
            f.left,
            fmt_ms(median(&facts_ns)),
            fmt_ms(*facts_ns.last().unwrap()),
            fmt_ms(median(&left_ns)),
            fmt_ms(*left_ns.last().unwrap()),
        );
    };

    // 1. All wj-*.json fixtures at their end states.
    let mut ia_menu = None;
    for name in ["wj-I_a.json", "wj-I_b.json", "wj-S4.json"] {
        let raw = std::fs::read(repository().join("research/jumbling/fixtures").join(name)).expect(name);
        let fixture = json::parse(&raw).expect("JSON");
        let menu = Arc::new(Menu::from_record(ctx, fixture.get("menu").unwrap()).unwrap());
        if name == "wj-I_a.json" {
            ia_menu = Some(menu.clone());
        }
        let records = fixture.get("journal").and_then(|j| j.get("records")).and_then(Value::as_array).unwrap();
        let mut state = State::new(Some(menu));
        for record in records {
            let twist = Twist::from_record(ctx, record).unwrap();
            let out = state.apply(ctx, &twist, None, &[]).unwrap();
            assert_eq!(out.status, Status::Admissible);
        }
        if let Some(expected) = fixture
            .get("stages")
            .and_then(|s| s.get("end"))
            .and_then(|e| e.get("digest"))
            .and_then(Value::as_str)
        {
            assert_eq!(state.digest(ctx), expected, "{name} end digest");
        }
        measure(name, &state);
    }

    // 2. ej_words.json states (EJ4, EJ6, EJ8) if present.
    let ej_path = repository().join("renderer/shell/k2_reference/ej_words.json");
    if ej_path.is_file() {
        let menu = ia_menu.expect("I_a menu loaded");
        let ej = json::parse(&std::fs::read(&ej_path).unwrap()).unwrap();
        let states = ej.get("states").and_then(Value::as_array).unwrap();
        for target in ["EJ4", "EJ6", "EJ8"] {
            let entry = states.iter().find(|s| s.get("name").and_then(Value::as_str) == Some(target)).unwrap();
            let mut state = State::new(Some(menu.clone()));
            for pair in entry.get("word").and_then(Value::as_array).unwrap() {
                let pair = pair.as_array().unwrap();
                let (g, x) = (pair[0].as_i64().unwrap() as usize, pair[1].as_i64().unwrap() as usize);
                let twists = menu.for_cap(ctx, g).unwrap();
                let out = state.apply(ctx, &twists[x], None, &[]).unwrap();
                assert_eq!(out.status, Status::Admissible);
            }
            assert_eq!(state.digest(ctx), entry.get("state_digest").and_then(Value::as_str).unwrap(), "{target}");
            measure(target, &state);
        }
    }
}
