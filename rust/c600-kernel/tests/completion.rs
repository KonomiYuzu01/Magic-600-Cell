//! Completion facts, incremental tracking, mathematics, and pure moment machine tests for 600-cell-Full.
//!
//! Includes:
//! - One test per "what must never happen" rule (rules 1 to 7).
//! - An independent model-table reader that shares no completion function with the library, compared at home,
//!   after 1, 10 and 500 random legal turns, and on hand-made arrays.
//! - Mathematical tests of orbit -1 (fixed centres), distinct sticker colours per piece, even parity of all
//!   1,200 generators on all 35 moving orbits, exact colour-equivalence classes across all 177,120 pieces,
//!   and an explicit 234-letter legal word restoring all colours while leaving 3 pieces wrong.
//! - Cut-replay equivalence of the pure moment machine at every cut of a 320-step history with all step kinds.

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use c600_kernel::archive::{self, Zip};
use c600_kernel::completion::moments::{
    MomentMachine, MomentOutput, MomentStep, NoMomentReason, SolveStart, StateFacts, StepKind,
};
use c600_kernel::completion::{
    self, CompletionFacts, CompletionTotals, LeftPiece, OrbitCompletion, PieceIssue,
};
use c600_kernel::json::{self, Value};
use c600_kernel::{codes, Derivation, Kernel, ProtectedSet, Snapshot, GENERATORS, ORBITS, PIECES, SLOTS};

const CELL_STICKERS: usize = 433;
const CELLS: usize = 600;
const LIMIT: usize = 1 << 30;

fn repository() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..")
}

fn kernel() -> &'static Kernel {
    static KERNEL: OnceLock<Kernel> = OnceLock::new();
    KERNEL.get_or_init(|| match Kernel::load(&repository().join("assets")) {
        Ok(kernel) => kernel,
        Err(error) => panic!("the model in assets/ does not load: {error}"),
    })
}

/// Independent tables read directly from `assets/model.npz`, `assets/primitives.npz`, and `assets/census.json`,
/// sharing no completion code with `c600_kernel::completion`.
struct RawTables {
    slot_piece: Vec<i32>,
    piece_orbit: Vec<i32>,
    piece_slots: Vec<Vec<i32>>,
    move_offsets: Vec<i32>,
    move_src: Vec<i32>,
    move_dst: Vec<i32>,
    census_colors: Vec<i64>,
    census_pieces: Vec<usize>,
    census_ori_order: Vec<usize>,
    census_ori_group: Vec<String>,
}

fn raw_tables() -> &'static RawTables {
    static TABLES: OnceLock<RawTables> = OnceLock::new();
    TABLES.get_or_init(|| {
        let assets = repository().join("assets");
        let model_bytes = std::fs::read(assets.join("model.npz")).expect("model.npz");
        let model_zip = Zip::parse(&model_bytes).expect("model zip");
        let slot_piece = archive::read_npy(&model_zip.read("slot_piece.npy", LIMIT).unwrap()).unwrap().values;
        let piece_orbit = archive::read_npy(&model_zip.read("orbit_id.npy", LIMIT).unwrap()).unwrap().values;
        assert_eq!(slot_piece.len(), SLOTS);
        assert_eq!(piece_orbit.len(), PIECES);

        let mut piece_slots = vec![Vec::new(); PIECES];
        for (slot, &piece) in slot_piece.iter().enumerate() {
            piece_slots[piece as usize].push(slot as i32);
        }

        let prim_bytes = std::fs::read(assets.join("primitives.npz")).expect("primitives.npz");
        let prim_zip = Zip::parse(&prim_bytes).expect("primitives zip");
        let move_offsets = archive::read_npy(&prim_zip.read("offsets.npy", LIMIT).unwrap()).unwrap().values;
        let move_src = archive::read_npy(&prim_zip.read("src.npy", LIMIT).unwrap()).unwrap().values;
        let move_dst = archive::read_npy(&prim_zip.read("dst.npy", LIMIT).unwrap()).unwrap().values;

        let census_bytes = std::fs::read(assets.join("census.json")).expect("census.json");
        let census = json::parse(&census_bytes).expect("census json");
        let rows = census.get("orbits").and_then(Value::as_array).expect("orbits");
        let mut census_colors = Vec::with_capacity(ORBITS);
        let mut census_pieces = Vec::with_capacity(ORBITS);
        let mut census_ori_order = Vec::with_capacity(ORBITS);
        let mut census_ori_group = Vec::with_capacity(ORBITS);
        for row in rows {
            census_colors.push(row.get("colors").and_then(Value::as_i64).unwrap());
            census_pieces.push(row.get("pieces").and_then(Value::as_i64).unwrap() as usize);
            census_ori_order.push(row.get("orientation_order").and_then(Value::as_i64).unwrap() as usize);
            census_ori_group.push(row.get("orientation_group").and_then(Value::as_str).unwrap().to_owned());
        }

        RawTables {
            slot_piece,
            piece_orbit,
            piece_slots,
            move_offsets,
            move_src,
            move_dst,
            census_colors,
            census_pieces,
            census_ori_order,
            census_ori_group,
        }
    })
}

/// Independent count from raw tables alone (shares no function with `c600_kernel::completion`).
fn independent_count(raw: &RawTables, labels: &[i32]) -> Result<(CompletionFacts, Vec<LeftPiece>), ()> {
    if labels.len() != SLOTS {
        return Err(());
    }
    let mut now = vec![-1i32; SLOTS];
    for (slot, &label) in labels.iter().enumerate() {
        let Ok(h) = usize::try_from(label) else { return Err(()) };
        if h >= SLOTS || now[h] != -1 {
            return Err(());
        }
        now[h] = slot as i32;
    }

    let mut orbits: Vec<OrbitCompletion> = (-1..ORBITS as i32)
        .map(|orbit| OrbitCompletion {
            orbit,
            pieces: 0,
            home: 0,
            position_wrong: 0,
            turned_in_place: 0,
            colour_home: 0,
        })
        .collect();
    let mut totals = CompletionTotals::default();
    let mut left_list = Vec::new();

    for piece in 0..PIECES {
        let home = &raw.piece_slots[piece];
        let first_cur = now[home[0] as usize] as usize;
        let place = raw.slot_piece[first_cur] as usize;
        if raw.piece_slots[place].len() != home.len() {
            return Err(());
        }
        let mut all_home = true;
        let mut all_colour_home = true;
        for &h in home {
            let cur = now[h as usize] as usize;
            if raw.slot_piece[cur] as usize != place {
                return Err(());
            }
            if cur != h as usize {
                all_home = false;
            }
            if cur / CELL_STICKERS != h as usize / CELL_STICKERS {
                all_colour_home = false;
            }
        }
        let orbit = raw.piece_orbit[piece];
        let row = &mut orbits[(orbit + 1) as usize];
        row.pieces += 1;
        totals.pieces += 1;
        if all_colour_home {
            row.colour_home += 1;
            totals.colour_home += 1;
        }
        if all_home {
            row.home += 1;
            totals.home += 1;
        } else if place != piece {
            row.position_wrong += 1;
            totals.position_wrong += 1;
            left_list.push(LeftPiece { piece, orbit, stands: place, belongs: piece, issue: PieceIssue::Moved });
        } else {
            row.turned_in_place += 1;
            totals.turned_in_place += 1;
            left_list.push(LeftPiece { piece, orbit, stands: place, belongs: piece, issue: PieceIssue::TurnedInPlace });
        }
    }

    let left = totals.pieces - totals.home;
    let complete = left == 0;
    let colours_restored = totals.colour_home == totals.pieces;
    Ok((CompletionFacts { orbits, totals, complete, colours_restored, left }, left_list))
}

fn derived(base: &Snapshot, letters: &[i64]) -> Snapshot {
    let k = kernel();
    let recipe = k.word(letters).expect("legal letters");
    match k.derive(base, &recipe, &ProtectedSet::none()).expect("no certificate failure") {
        Derivation::Derived(d) => d.state,
        Derivation::Refused(r) => panic!("unexpected refusal: {}", r.refusal.code),
    }
}

/// Deterministic xorshift64 generator for reproducible random legal turns.
fn next_u64(state: &mut u64) -> u64 {
    let mut x = *state;
    x ^= x << 13;
    x ^= x >> 7;
    x ^= x << 17;
    *state = x;
    x
}

fn random_letters(seed: u64, count: usize) -> Vec<i64> {
    let mut rng = seed;
    (0..count)
        .map(|_| {
            let r = next_u64(&mut rng);
            let mag = (r % GENERATORS as u64) as i64 + 1;
            if (r >> 32) & 1 == 0 { mag } else { -mag }
        })
        .collect()
}

/// Explicit 4-star legal recipe (234 primitives) in orbit 33 that restores every colour while 3-cycling three
/// pieces of orbit 33 in cell 112: pieces 35611, 35686, 35778.
fn colour_restored_3_cycle_state() -> Snapshot {
    let k = kernel();
    let text = r#"[
        {"kind": "star", "orbit": 33, "node": 132, "sign": -1},
        {"kind": "star", "orbit": 33, "node": 0,   "sign":  1},
        {"kind": "star", "orbit": 33, "node": 31,  "sign": -1},
        {"kind": "star", "orbit": 33, "node": 132, "sign":  1}
    ]"#;
    let recipe = k.recipe(&json::parse(text.as_bytes()).unwrap()).unwrap();
    assert_eq!(recipe.primitive_count(), 234);
    match k.derive(&k.solved(), &recipe, &ProtectedSet::none()).unwrap() {
        Derivation::Derived(d) => d.state,
        Derivation::Refused(r) => panic!("unexpected refusal: {}", r.refusal.code),
    }
}

fn swap_pieces(raw: &RawTables, labels: &mut [i32], a: usize, b: usize) {
    let sa = &raw.piece_slots[a];
    let sb = &raw.piece_slots[b];
    assert_eq!(sa.len(), sb.len());
    for (&x, &y) in sa.iter().zip(sb.iter()) {
        labels.swap(x as usize, y as usize);
    }
}

fn cycle3_pieces(raw: &RawTables, labels: &mut [i32], a: usize, b: usize, c: usize) {
    let (sa, sb, sc) = (&raw.piece_slots[a], &raw.piece_slots[b], &raw.piece_slots[c]);
    assert_eq!(sa.len(), sb.len());
    assert_eq!(sb.len(), sc.len());
    for ((&x, &y), &z) in sa.iter().zip(sb.iter()).zip(sc.iter()) {
        let va = labels[x as usize];
        let vb = labels[y as usize];
        let vc = labels[z as usize];
        labels[y as usize] = va;
        labels[z as usize] = vb;
        labels[x as usize] = vc;
    }
}

// =========================================================================
// The seven "What must never happen" rule tests (written to fail first)
// =========================================================================

/// Rule 1: A puzzle with one label away from home is never called complete; also when every moving-orbit
/// `ProgressRow` looks right, and also for pieces that `piece_orbit` gives no orbit (-1, the 600 fixed centres).
#[test]
fn rule_1_never_complete_with_label_away_or_centre_moved() {
    let k = kernel();
    let raw = raw_tables();

    // Case 1a: one piece turned in place (orbit 0, 2 stickers swapped in place).
    let o0_piece = (0..PIECES).find(|&p| raw.piece_orbit[p] == 0).unwrap();
    let mut turned = k.solved().labels().to_vec();
    let slots = &raw.piece_slots[o0_piece];
    turned.swap(slots[0] as usize, slots[1] as usize);
    let snap_turned = k.state_from_labels(turned).unwrap();
    let f = completion::facts(k, &snap_turned).unwrap();
    assert!(!f.complete);
    assert_eq!(f.left, 1);

    // Case 1b: two fixed cell centres (orbit -1) exchanged. Every ProgressRow (orbits 0..34) looks solved,
    // yet two labels are away from home, so completion must be false and left must be 2.
    let centres: Vec<usize> = (0..PIECES).filter(|&p| raw.piece_orbit[p] < 0).collect();
    assert_eq!(centres.len(), CELLS);
    let mut centre_swapped = k.solved().labels().to_vec();
    swap_pieces(raw, &mut centre_swapped, centres[0], centres[1]);
    let snap_centres = k.state_from_labels(centre_swapped).unwrap();
    let prog = k.progress(&snap_centres).unwrap();
    assert!(prog.rows.iter().all(|r| r.solved == r.pieces && r.color_solved == r.pieces));
    let fc = completion::facts(k, &snap_centres).unwrap();
    assert!(!fc.complete);
    assert!(!fc.colours_restored);
    assert_eq!(fc.left, 2);

    // Case 1c: single label away from home (non-permutation: one slot changed) is refused, never complete.
    let mut one_bad = k.solved().labels().to_vec();
    one_bad[0] = 1;
    let err = completion::facts_from_labels(k, &one_bad).unwrap_err();
    assert_eq!(err.code, codes::NAMED_OBJECT_INVALID);
}

/// Rule 2: "Colours restored" is never said while one sticker lies outside its home cell, and IS said when all
/// stickers lie inside their home cells (even when labels are not home).
#[test]
fn rule_2_colours_restored_iff_every_sticker_in_home_cell() {
    let k = kernel();
    let raw = raw_tables();

    // Solved: every sticker in its home cell -> colours_restored == true.
    let solved_facts = completion::facts(k, &k.solved()).unwrap();
    assert!(solved_facts.complete);
    assert!(solved_facts.colours_restored);

    // Legal 3-cycle inside one cell (orbit 33, cell 112): all 259,800 stickers in home cells, 3 pieces left.
    let state_3 = colour_restored_3_cycle_state();
    let f3 = completion::facts(k, &state_3).unwrap();
    assert!(f3.colours_restored);
    assert!(!f3.complete);
    assert_eq!(f3.left, 3);

    // One piece turned in place (orbit 0, 2 stickers swapped across 2 cells): stickers lie outside home cells.
    let o0_piece = (0..PIECES).find(|&p| raw.piece_orbit[p] == 0).unwrap();
    let mut turned = k.solved().labels().to_vec();
    let s = &raw.piece_slots[o0_piece];
    turned.swap(s[0] as usize, s[1] as usize);
    let ft = completion::facts_from_labels(k, &turned).unwrap();
    assert!(!ft.colours_restored);
    assert!(!ft.complete);

    // After one legal turn from solved: stickers leave their home cells.
    let after1 = derived(&k.solved(), &[1]);
    let f1 = completion::facts(k, &after1).unwrap();
    assert!(!f1.colours_restored);
    assert!(!f1.complete);
}

/// Rule 3: An unreadable or impossible label array (wrong length, out-of-range, duplicate label / not a
/// permutation, or a piece whose stickers are split over places) is refused with existing kernel codes; never zero.
#[test]
fn rule_3_invalid_or_impossible_labels_refused_never_zero() {
    let k = kernel();
    let raw = raw_tables();

    // Wrong length.
    let err = completion::facts_from_labels(k, &[0, 1, 2]).unwrap_err();
    assert_eq!(err.code, codes::NAMED_OBJECT_INVALID);
    let err = completion::left_pieces_from_labels(k, &[0, 1, 2]).unwrap_err();
    assert_eq!(err.code, codes::NAMED_OBJECT_INVALID);

    // Out-of-range label.
    let mut oor = k.solved().labels().to_vec();
    oor[0] = SLOTS as i32;
    assert_eq!(completion::facts_from_labels(k, &oor).unwrap_err().code, codes::NAMED_OBJECT_INVALID);
    oor[0] = -1;
    assert_eq!(completion::facts_from_labels(k, &oor).unwrap_err().code, codes::NAMED_OBJECT_INVALID);

    // Double label (not a permutation).
    let mut dup = k.solved().labels().to_vec();
    dup[10] = dup[11];
    assert_eq!(completion::facts_from_labels(k, &dup).unwrap_err().code, codes::NAMED_OBJECT_INVALID);
    assert_eq!(completion::left_pieces_from_labels(k, &dup).unwrap_err().code, codes::NAMED_OBJECT_INVALID);

    // Split piece (still a permutation of slots, accepted by `state_from_labels`, but splits two 2-sticker pieces).
    let o0: Vec<usize> = (0..PIECES).filter(|&p| raw.piece_orbit[p] == 0).take(2).collect();
    let mut split = k.solved().labels().to_vec();
    let s0 = raw.piece_slots[o0[0]][0] as usize;
    let s1 = raw.piece_slots[o0[1]][0] as usize;
    split.swap(s0, s1);
    let snap_split = k.state_from_labels(split.clone()).expect("permutation of slots");
    assert_eq!(completion::facts(k, &snap_split).unwrap_err().code, codes::NAMED_OBJECT_INVALID);
    assert_eq!(completion::left_pieces(k, &snap_split).unwrap_err().code, codes::NAMED_OBJECT_INVALID);
    assert_eq!(completion::facts_from_labels(k, &split).unwrap_err().code, codes::NAMED_OBJECT_INVALID);
    assert_eq!(completion::tracker(k, &snap_split).err().unwrap().code, codes::NAMED_OBJECT_INVALID);
}

/// Rule 4: No piece that is left is missing from the list, stands in it twice, or is named with a wrong place
/// or a wrong home; the list is in ascending piece order.
#[test]
fn rule_4_left_pieces_complete_unique_and_exact_places() {
    let k = kernel();
    let raw = raw_tables();

    // Mix a 3-cycle of moved pieces, a turned-in-place piece, and two swapped fixed centres.
    let o1: Vec<usize> = (0..PIECES).filter(|&p| raw.piece_orbit[p] == 1).take(3).collect();
    let o0_piece = (0..PIECES).find(|&p| raw.piece_orbit[p] == 0).unwrap();
    let centres: Vec<usize> = (0..PIECES).filter(|&p| raw.piece_orbit[p] < 0).take(2).collect();

    let mut labels = k.solved().labels().to_vec();
    cycle3_pieces(raw, &mut labels, o1[0], o1[1], o1[2]);
    let s0 = &raw.piece_slots[o0_piece];
    labels.swap(s0[0] as usize, s0[1] as usize);
    swap_pieces(raw, &mut labels, centres[0], centres[1]);

    let snap = k.state_from_labels(labels.clone()).unwrap();
    let facts = completion::facts(k, &snap).unwrap();
    let list = completion::left_pieces(k, &snap).unwrap();

    assert_eq!(facts.left, 6);
    assert_eq!(list.len(), 6);
    assert!(list.windows(2).all(|w| w[0].piece < w[1].piece), "strictly ascending piece numbers without duplicates");

    // Verify exact stands, belongs, orbit, and issue for all 6 pieces.
    let mut expected = vec![
        LeftPiece { piece: o1[0], orbit: 1, stands: o1[1], belongs: o1[0], issue: PieceIssue::Moved },
        LeftPiece { piece: o1[1], orbit: 1, stands: o1[2], belongs: o1[1], issue: PieceIssue::Moved },
        LeftPiece { piece: o1[2], orbit: 1, stands: o1[0], belongs: o1[2], issue: PieceIssue::Moved },
        LeftPiece { piece: o0_piece, orbit: 0, stands: o0_piece, belongs: o0_piece, issue: PieceIssue::TurnedInPlace },
        LeftPiece { piece: centres[0], orbit: -1, stands: centres[1], belongs: centres[0], issue: PieceIssue::Moved },
        LeftPiece { piece: centres[1], orbit: -1, stands: centres[0], belongs: centres[1], issue: PieceIssue::Moved },
    ];
    expected.sort_by_key(|p| p.piece);
    assert_eq!(list, expected);
}

/// Rule 5: No congratulation for new, reset, imported, practised, reopened, replayed, undo, redo, rollback,
/// or a puzzle that was never mixed (one turn and its inverse on a fresh puzzle), or unknown start/facts.
#[test]
fn rule_5_no_congratulation_for_non_committed_or_unmixed_solve() {
    let mixed = StateFacts { complete: false, colours_restored: false, left: 100 };
    let colours = StateFacts { complete: false, colours_restored: true, left: 3 };
    let home = StateFacts { complete: true, colours_restored: true, left: 0 };

    let non_committed = [
        StepKind::Undo,
        StepKind::Redo,
        StepKind::Rollback,
        StepKind::Reset,
        StepKind::New,
        StepKind::Import,
        StepKind::Practice,
        StepKind::Reopen,
        StepKind::Replay,
    ];
    for kind in non_committed {
        let mut m = MomentMachine::new();
        for after in [colours, home] {
            let out = m.step(MomentStep { kind, before: Some(mixed), after: Some(after), start: SolveStart::Mixed });
            assert_eq!(out, MomentOutput::None(NoMomentReason::NotCommitted), "{kind:?}");
        }
    }

    // Never mixed: fresh puzzle (AtHome), one turn and its inverse back to home -> no moment.
    let mut m = MomentMachine::new();
    let out1 = m.step(MomentStep {
        kind: StepKind::Committed,
        before: Some(home),
        after: Some(mixed),
        start: SolveStart::AtHome,
    });
    assert_eq!(out1, MomentOutput::None(NoMomentReason::SolveNotMixed));
    let out2 = m.step(MomentStep {
        kind: StepKind::Committed,
        before: Some(mixed),
        after: Some(home),
        start: SolveStart::AtHome,
    });
    assert_eq!(out2, MomentOutput::None(NoMomentReason::SolveNotMixed));

    // Unknown start -> none with StartUnknown.
    let mut m = MomentMachine::new();
    let out_u = m.step(MomentStep {
        kind: StepKind::Committed,
        before: Some(mixed),
        after: Some(home),
        start: SolveStart::Unknown,
    });
    assert_eq!(out_u, MomentOutput::None(NoMomentReason::StartUnknown));

    // Unknown before or after facts -> none with FactsUnknown.
    let out_b = m.step(MomentStep {
        kind: StepKind::Committed,
        before: None,
        after: Some(home),
        start: SolveStart::Mixed,
    });
    assert_eq!(out_b, MomentOutput::None(NoMomentReason::FactsUnknown));
    let out_a = m.step(MomentStep {
        kind: StepKind::Committed,
        before: Some(mixed),
        after: None,
        start: SolveStart::Mixed,
    });
    assert_eq!(out_a, MomentOutput::None(NoMomentReason::FactsUnknown));
}

/// Rule 6: No second congratulation of the same kind in the same solve; no small one after the full one;
/// never both for one action. Reset or New begins a new solve.
#[test]
fn rule_6_no_duplicate_moment_or_small_after_full_or_both() {
    let mixed = StateFacts { complete: false, colours_restored: false, left: 42 };
    let colours = StateFacts { complete: false, colours_restored: true, left: 3 };
    let home = StateFacts { complete: true, colours_restored: true, left: 0 };

    // Case 6a: colours -> mixed -> colours (no second colours) -> complete (once) -> mixed -> colours (no small after full) -> complete (no second complete).
    let mut m = MomentMachine::new();
    assert_eq!(
        m.step(MomentStep { kind: StepKind::Committed, before: Some(mixed), after: Some(colours), start: SolveStart::Mixed }),
        MomentOutput::ColoursRestored { left: 3 }
    );
    assert_eq!(
        m.step(MomentStep { kind: StepKind::Committed, before: Some(colours), after: Some(mixed), start: SolveStart::Mixed }),
        MomentOutput::None(NoMomentReason::NotFinished)
    );
    assert_eq!(
        m.step(MomentStep { kind: StepKind::Committed, before: Some(mixed), after: Some(colours), start: SolveStart::Mixed }),
        MomentOutput::None(NoMomentReason::AlreadyAwardedColours)
    );
    assert_eq!(
        m.step(MomentStep { kind: StepKind::Committed, before: Some(colours), after: Some(home), start: SolveStart::Mixed }),
        MomentOutput::Complete
    );
    assert_eq!(
        m.step(MomentStep { kind: StepKind::Committed, before: Some(home), after: Some(mixed), start: SolveStart::Mixed }),
        MomentOutput::None(NoMomentReason::AlreadyAwardedComplete)
    );
    assert_eq!(
        m.step(MomentStep { kind: StepKind::Committed, before: Some(mixed), after: Some(colours), start: SolveStart::Mixed }),
        MomentOutput::None(NoMomentReason::AlreadyAwardedComplete)
    );
    assert_eq!(
        m.step(MomentStep { kind: StepKind::Committed, before: Some(mixed), after: Some(home), start: SolveStart::Mixed }),
        MomentOutput::None(NoMomentReason::AlreadyAwardedComplete)
    );

    // Case 6b: direct mixed -> complete gives ONLY Complete (never both), and blocks small afterwards.
    let mut m2 = MomentMachine::new();
    assert_eq!(
        m2.step(MomentStep { kind: StepKind::Committed, before: Some(mixed), after: Some(home), start: SolveStart::Mixed }),
        MomentOutput::Complete
    );
    assert_eq!(
        m2.step(MomentStep { kind: StepKind::Committed, before: Some(mixed), after: Some(colours), start: SolveStart::Mixed }),
        MomentOutput::None(NoMomentReason::AlreadyAwardedComplete)
    );

    // Reset and New each begin a fresh solve where moments can fire again.
    for starter in [StepKind::Reset, StepKind::New] {
        assert_eq!(
            m2.step(MomentStep { kind: starter, before: Some(home), after: Some(mixed), start: SolveStart::Mixed }),
            MomentOutput::None(NoMomentReason::NotCommitted)
        );
        assert_eq!(
            m2.step(MomentStep { kind: StepKind::Committed, before: Some(mixed), after: Some(colours), start: SolveStart::Mixed }),
            MomentOutput::ColoursRestored { left: 3 }
        );
        assert_eq!(
            m2.step(MomentStep { kind: StepKind::Committed, before: Some(colours), after: Some(home), start: SolveStart::Mixed }),
            MomentOutput::Complete
        );
    }
}

/// Rule 7: The quick incremental tracker after turns matches the full scan in every field and left list.
#[test]
fn rule_7_quick_tracker_matches_full_scan_after_turns() {
    let k = kernel();
    let letters = random_letters(0xC600_7777, 40);
    let mut tracker = completion::tracker_from_solved(k);
    let mut state = k.solved();

    assert_eq!(tracker.facts(), completion::facts(k, &state).unwrap());
    assert_eq!(tracker.left_pieces(), completion::left_pieces(k, &state).unwrap());

    for (step, &letter) in letters.iter().enumerate() {
        tracker.apply_primitive(letter).unwrap();
        state = derived(&state, &[letter]);
        assert_eq!(tracker.labels(), state.labels(), "step {step}");
        assert_eq!(tracker.facts(), completion::facts(k, &state).unwrap(), "step {step}");
        if step < 5 || step == letters.len() - 1 {
            assert_eq!(tracker.left_pieces(), completion::left_pieces(k, &state).unwrap(), "step {step}");
        }
    }

    // Undo every turn back to solved and check agreement with full scan.
    for &letter in letters.iter().rev() {
        tracker.apply_primitive(-letter).unwrap();
        state = derived(&state, &[-letter]);
    }
    assert_eq!(tracker.facts(), completion::facts(k, &k.solved()).unwrap());
    assert!(tracker.facts().complete);
    assert!(tracker.left_pieces().is_empty());

    // Also test apply_effect with the 4-star colour-restored 3-cycle recipe.
    let text = r#"[
        {"kind": "star", "orbit": 33, "node": 132, "sign": -1},
        {"kind": "star", "orbit": 33, "node": 0,   "sign":  1},
        {"kind": "star", "orbit": 33, "node": 31,  "sign": -1},
        {"kind": "star", "orbit": 33, "node": 132, "sign":  1}
    ]"#;
    let recipe = k.recipe(&json::parse(text.as_bytes()).unwrap()).unwrap();
    let effect = k.effect(&recipe).unwrap();
    tracker.apply_effect(&effect).unwrap();
    let expected_state = colour_restored_3_cycle_state();
    assert_eq!(tracker.facts(), completion::facts(k, &expected_state).unwrap());
    assert_eq!(tracker.left_pieces(), completion::left_pieces(k, &expected_state).unwrap());
}

// =========================================================================
// Independent count comparison (Part A)
// =========================================================================

#[test]
fn matches_independent_count_on_legal_turns_and_handmade_arrays() {
    let k = kernel();
    let raw = raw_tables();

    let check_ok = |labels: &[i32], tag: &str| {
        let (exp_facts, exp_left) = independent_count(raw, labels).expect("independent count ok");
        let got_facts = completion::facts_from_labels(k, labels).expect("facts ok");
        let got_left = completion::left_pieces_from_labels(k, labels).expect("left ok");
        assert_eq!(got_facts, exp_facts, "{tag}: facts");
        assert_eq!(got_left, exp_left, "{tag}: left");
        let snap = k.state_from_labels(labels.to_vec()).expect("valid permutation");
        assert_eq!(completion::facts(k, &snap).unwrap(), exp_facts, "{tag}: snapshot facts");
        assert_eq!(completion::left_pieces(k, &snap).unwrap(), exp_left, "{tag}: snapshot left");
    };

    // At home.
    check_ok(k.solved().labels(), "solved");

    // After 1, 10, and 500 random legal turns.
    for (seed, count) in [(0x1111, 1), (0x2222, 10), (0x3333, 500)] {
        let state = derived(&k.solved(), &random_letters(seed, count));
        check_ok(state.labels(), &format!("random_{count}"));
        // Also verify orbits 0..34 agree with existing Kernel::progress.
        let prog = k.progress(&state).unwrap();
        let facts = completion::facts(k, &state).unwrap();
        assert_eq!(facts.orbits.len(), ORBITS + 1);
        for (p_row, c_row) in prog.rows.iter().zip(&facts.orbits[1..]) {
            assert_eq!(c_row.orbit, p_row.orbit as i32);
            assert_eq!(c_row.pieces, p_row.pieces);
            assert_eq!(c_row.home, p_row.solved);
            assert_eq!(c_row.position_wrong, p_row.position_wrong);
            assert_eq!(c_row.turned_in_place, p_row.orientation_wrong);
            assert_eq!(c_row.colour_home, p_row.color_solved);
        }
    }

    // Hand-made arrays:
    let o1: Vec<usize> = (0..PIECES).filter(|&p| raw.piece_orbit[p] == 1).take(4).collect();
    let o0_list: Vec<usize> = (0..PIECES).filter(|&p| raw.piece_orbit[p] == 0).take(2).collect();

    // 1 pair exchanged (2 displaced pieces).
    let mut one_exchange = k.solved().labels().to_vec();
    swap_pieces(raw, &mut one_exchange, o1[0], o1[1]);
    check_ok(&one_exchange, "one_exchange_two_pieces");

    // 2 pairs exchanged (4 displaced pieces).
    let mut two_exchanges = one_exchange.clone();
    swap_pieces(raw, &mut two_exchanges, o1[2], o1[3]);
    check_ok(&two_exchanges, "two_exchanges");

    // 3 pieces exchanged in a 3-cycle.
    let mut three_cycle = k.solved().labels().to_vec();
    cycle3_pieces(raw, &mut three_cycle, o1[0], o1[1], o1[2]);
    check_ok(&three_cycle, "three_exchanged");

    // 1 turned piece.
    let mut one_turned = k.solved().labels().to_vec();
    let s = &raw.piece_slots[o0_list[0]];
    one_turned.swap(s[0] as usize, s[1] as usize);
    check_ok(&one_turned, "one_turned");

    // 1 split piece -> both independent and library refuse.
    let mut split = k.solved().labels().to_vec();
    split.swap(raw.piece_slots[o0_list[0]][0] as usize, raw.piece_slots[o0_list[1]][0] as usize);
    assert!(independent_count(raw, &split).is_err());
    assert_eq!(completion::facts_from_labels(k, &split).unwrap_err().code, codes::NAMED_OBJECT_INVALID);

    // 1 double label -> both independent and library refuse.
    let mut dbl = k.solved().labels().to_vec();
    dbl[5] = dbl[6];
    assert!(independent_count(raw, &dbl).is_err());
    assert_eq!(completion::facts_from_labels(k, &dbl).unwrap_err().code, codes::NAMED_OBJECT_INVALID);
}

// =========================================================================
// Mathematics tests (Part A)
// =========================================================================

/// Orbit -1 holds the 600 fixed cell centres (1 sticker each, 1 per cell), and no legal generator moves any of them.
#[test]
fn math_orbit_minus_one_is_fixed_cell_centres() {
    let raw = raw_tables();
    let centres: Vec<usize> = (0..PIECES).filter(|&p| raw.piece_orbit[p] == -1).collect();
    assert_eq!(centres.len(), CELLS);
    let mut cells = BTreeSet::new();
    let mut centre_slots = vec![false; SLOTS];
    for &p in &centres {
        assert_eq!(raw.piece_slots[p].len(), 1);
        let slot = raw.piece_slots[p][0] as usize;
        centre_slots[slot] = true;
        cells.insert(slot / CELL_STICKERS);
    }
    assert_eq!(cells.len(), CELLS);

    for g in 0..GENERATORS {
        let range = raw.move_offsets[g] as usize..raw.move_offsets[g + 1] as usize;
        for (&s, &d) in raw.move_src[range.clone()].iter().zip(&raw.move_dst[range]) {
            if s != d {
                assert!(!centre_slots[s as usize], "generator {} moved centre slot {s}", g + 1);
            }
        }
    }
}

/// Every piece has pairwise distinct sticker colours, so no piece turned in place can ever be colour-home;
/// therefore 1 piece left in a colour-restored state is impossible.
#[test]
fn math_every_piece_has_distinct_colours_so_one_left_is_impossible() {
    let raw = raw_tables();
    for piece in 0..PIECES {
        let slots = &raw.piece_slots[piece];
        let cells: BTreeSet<usize> = slots.iter().map(|&s| s as usize / CELL_STICKERS).collect();
        assert_eq!(cells.len(), slots.len(), "piece {piece} has duplicate cell colours");
    }
}

/// Every one of the 1,200 legal generators induces an even piece permutation on every moving orbit 0..34;
/// therefore every legal state has even permutation parity per orbit, so 2 pieces left is impossible.
#[test]
fn math_every_generator_is_even_on_every_orbit_so_two_left_is_impossible() {
    let raw = raw_tables();
    let mut pmap = vec![-1i32; PIECES];
    let mut touched = Vec::new();
    let mut visited = vec![0u32; PIECES];

    for g in 0..GENERATORS {
        let tag = g as u32 + 1;
        touched.clear();
        let range = raw.move_offsets[g] as usize..raw.move_offsets[g + 1] as usize;
        for (&s, &d) in raw.move_src[range.clone()].iter().zip(&raw.move_dst[range]) {
            if s != d {
                let ps = raw.slot_piece[s as usize] as usize;
                let pd = raw.slot_piece[d as usize];
                if pmap[ps] == -1 {
                    touched.push(ps);
                }
                pmap[ps] = pd;
            }
        }
        let mut orbit_parity = [0u8; ORBITS];
        for &start in &touched {
            if visited[start] == tag {
                continue;
            }
            let mut cur = start;
            let mut len = 0usize;
            while visited[cur] != tag {
                visited[cur] = tag;
                cur = pmap[cur] as usize;
                len += 1;
            }
            assert_eq!(cur, start);
            let orbit = raw.piece_orbit[start];
            assert!(orbit >= 0);
            if (len - 1) % 2 == 1 {
                orbit_parity[orbit as usize] ^= 1;
            }
        }
        for &p in &touched {
            pmap[p] = -1;
        }
        assert!(orbit_parity.iter().all(|&b| b == 0), "generator {} had odd parity on an orbit", g + 1);
    }
}

/// Exact colour-arrangement equivalence classes across all 177,120 pieces under the group generated by the
/// 1,200 primitives: verifies which 30 moving orbits have look-alikes, which 5 + orbit -1 are unique, and
/// exact class sizes (1, 3, 4, 6, 12).
#[test]
fn math_orbit_colour_equivalence_classes_and_sizes() {
    let raw = raw_tables();

    // Index generators touching each piece.
    let mut piece_gens: Vec<Vec<usize>> = vec![Vec::new(); PIECES];
    let mut gen_maps: Vec<BTreeMap<i32, i32>> = Vec::with_capacity(GENERATORS);
    let mut seen_piece = vec![0u32; PIECES];
    for g in 0..GENERATORS {
        let tag = g as u32 + 1;
        let range = raw.move_offsets[g] as usize..raw.move_offsets[g + 1] as usize;
        let mut mp = BTreeMap::new();
        for (&s, &d) in raw.move_src[range.clone()].iter().zip(&raw.move_dst[range]) {
            if s != d {
                mp.insert(s, d);
                let p = raw.slot_piece[s as usize] as usize;
                if seen_piece[p] != tag {
                    seen_piece[p] = tag;
                    piece_gens[p].push(g);
                }
            }
        }
        gen_maps.push(mp);
    }

    // Expected (class_size, num_classes) for each moving orbit 0..34.
    let expected: [(usize, usize); ORBITS] = [
        (1, 1200),  // 0: k=2, C2
        (6, 600),   // 1: k=1, trivial
        (4, 600),   // 2: k=1, trivial
        (3, 1200),  // 3: k=2, C2
        (12, 600),  // 4: k=1, trivial
        (12, 600),  // 5: k=1, trivial
        (1, 720),   // 6: k=5, D5
        (12, 600),  // 7: k=1, trivial
        (3, 1200),  // 8: k=2, C2
        (3, 2400),  // 9: k=2, trivial (6 per face split into 2 chiral triples)
        (12, 600),  // 10: k=1, trivial
        (3, 1200),  // 11: k=2, C2
        (12, 600),  // 12: k=1, trivial
        (12, 600),  // 13: k=1, trivial
        (3, 2400),  // 14: k=2, trivial
        (4, 600),   // 15: k=1, trivial
        (3, 2400),  // 16: k=2, trivial
        (1, 1440),  // 17: k=5, C5 (2 per edge have opposite cyclic order -> unique)
        (12, 600),  // 18: k=1, trivial
        (12, 600),  // 19: k=1, trivial
        (3, 2400),  // 20: k=2, trivial
        (12, 600),  // 21: k=1, trivial
        (3, 1200),  // 22: k=2, C2
        (3, 2400),  // 23: k=2, trivial
        (12, 600),  // 24: k=1, trivial
        (3, 1200),  // 25: k=2, C2
        (12, 600),  // 26: k=1, trivial
        (12, 600),  // 27: k=1, trivial
        (1, 1440),  // 28: k=5, C5 (unique)
        (4, 600),   // 29: k=1, trivial
        (3, 2400),  // 30: k=2, trivial
        (12, 600),  // 31: k=1, trivial
        (3, 1200),  // 32: k=2, C2
        (4, 600),   // 33: k=1, trivial
        (1, 120),   // 34: k=20, A5
    ];

    for o in 0..ORBITS {
        let rep = (0..PIECES).find(|&p| raw.piece_orbit[p] == o as i32).unwrap();
        let home = raw.piece_slots[rep].clone();
        assert_eq!(home.len() as i64, raw.census_colors[o]);

        let mut seen: BTreeSet<Vec<i32>> = BTreeSet::new();
        let mut queue = VecDeque::new();
        seen.insert(home.clone());
        queue.push_back(home);
        while let Some(cur) = queue.pop_front() {
            let p = raw.slot_piece[cur[0] as usize] as usize;
            for &g in &piece_gens[p] {
                let mp = &gen_maps[g];
                let nxt: Vec<i32> = cur.iter().map(|s| mp.get(s).copied().unwrap_or(*s)).collect();
                if seen.insert(nxt.clone()) {
                    queue.push_back(nxt);
                }
            }
        }
        assert_eq!(seen.len(), raw.census_pieces[o] * raw.census_ori_order[o], "orbit {o}: |G*rep|");

        let mut by_piece: BTreeMap<usize, Vec<Vec<usize>>> = BTreeMap::new();
        for t in seen {
            let p = raw.slot_piece[t[0] as usize] as usize;
            let cols: Vec<usize> = t.iter().map(|&s| s as usize / CELL_STICKERS).collect();
            by_piece.entry(p).or_default().push(cols);
        }
        assert_eq!(by_piece.len(), raw.census_pieces[o], "orbit {o}: transitive");

        let mut classes: BTreeMap<Vec<usize>, Vec<usize>> = BTreeMap::new();
        for (p, mut ctups) in by_piece {
            assert_eq!(ctups.len(), raw.census_ori_order[o], "orbit {o} ({}) piece {p}", raw.census_ori_group[o]);
            ctups.sort();
            classes.entry(ctups[0].clone()).or_default().push(p);
        }
        let (exp_size, exp_count) = expected[o];
        assert_eq!(classes.len(), exp_count, "orbit {o}: class count");
        assert!(classes.values().all(|v| v.len() == exp_size), "orbit {o}: uniform class size {exp_size}");
    }
}

/// Explicit 234-letter legal word restoring all 259,800 stickers to their home cells while leaving exactly 3
/// pieces of orbit 33 displaced — proving together with the parity & distinct-colour laws that 3 is the exact
/// minimum number of pieces left in a non-complete colour-restored legal state.
#[test]
fn math_explicit_legal_word_restores_colours_with_three_pieces_left() {
    let k = kernel();
    let state = colour_restored_3_cycle_state();
    let facts = completion::facts(k, &state).unwrap();
    assert!(facts.colours_restored);
    assert!(!facts.complete);
    assert_eq!(facts.left, 3);
    assert_eq!(facts.totals.turned_in_place, 0);
    assert_eq!(facts.totals.position_wrong, 3);

    let list = completion::left_pieces(k, &state).unwrap();
    assert_eq!(list.len(), 3);
    assert!(list.iter().all(|p| p.orbit == 33 && p.issue == PieceIssue::Moved));
    assert_eq!(list.iter().map(|p| p.piece).collect::<Vec<_>>(), vec![35611, 35686, 35778]);
}

// =========================================================================
// Part B: Cut-replay equivalence over 320 random steps with all kinds
// =========================================================================

#[test]
fn moments_rebuild_matches_at_every_cut_of_320_step_history() {
    let kinds = [
        StepKind::Committed,
        StepKind::Committed,
        StepKind::Committed,
        StepKind::Committed,
        StepKind::Undo,
        StepKind::Redo,
        StepKind::Rollback,
        StepKind::Reset,
        StepKind::New,
        StepKind::Import,
        StepKind::Practice,
        StepKind::Reopen,
        StepKind::Replay,
    ];
    let starts = [SolveStart::Mixed, SolveStart::Mixed, SolveStart::AtHome, SolveStart::Unknown];
    let fact_pool = [
        Some(StateFacts { complete: false, colours_restored: false, left: 10 }),
        Some(StateFacts { complete: false, colours_restored: true, left: 3 }),
        Some(StateFacts { complete: true, colours_restored: true, left: 0 }),
        None,
    ];

    let mut rng = 0x5EED_B0B0_2026u64;
    let mut history = Vec::with_capacity(320);
    // Guarantee every StepKind appears at least once, then fill randomly to 320 steps.
    for &kind in &[
        StepKind::New,
        StepKind::Committed,
        StepKind::Undo,
        StepKind::Redo,
        StepKind::Rollback,
        StepKind::Import,
        StepKind::Practice,
        StepKind::Reopen,
        StepKind::Replay,
        StepKind::Reset,
    ] {
        history.push(MomentStep { kind, before: fact_pool[0], after: fact_pool[1], start: SolveStart::Mixed });
    }
    while history.len() < 320 {
        let kind = kinds[(next_u64(&mut rng) as usize) % kinds.len()];
        let start = starts[(next_u64(&mut rng) as usize) % starts.len()];
        let before = fact_pool[(next_u64(&mut rng) as usize) % fact_pool.len()];
        let after = fact_pool[(next_u64(&mut rng) as usize) % fact_pool.len()];
        history.push(MomentStep { kind, before, after, start });
    }

    let (full_machine, full_outputs) = MomentMachine::replay(&history);
    assert!(full_outputs.iter().any(|o| matches!(o, MomentOutput::Complete)));
    assert!(full_outputs.iter().any(|o| matches!(o, MomentOutput::ColoursRestored { .. })));
    assert!(full_outputs.iter().any(|o| matches!(o, MomentOutput::None(_))));

    for cut in 0..=history.len() {
        let mut rebuilt = MomentMachine::from_recorded(&history[..cut]);
        for (offset, &step) in history[cut..].iter().enumerate() {
            let out = rebuilt.step(step);
            assert_eq!(out, full_outputs[cut + offset], "mismatch at cut {cut}, step {}", cut + offset);
        }
        assert_eq!(rebuilt, full_machine, "final machine state mismatch at cut {cut}");
    }
}

/// Release measurement (Part A): full scan vs quick incremental tracker over 200 legal turns (median and worst).
#[test]
#[ignore]
fn measure_release_200_turns() {
    use std::time::Instant;

    let k = kernel();
    let letters = random_letters(0xA11_200, 200);

    // Precompute the 200 states so full-scan timing measures only the scan, not `derive`.
    let mut states = Vec::with_capacity(letters.len());
    let mut cur = k.solved();
    for &m in &letters {
        cur = derived(&cur, &[m]);
        states.push(cur.clone());
    }

    // Warm up caches.
    let _ = completion::facts(k, &states[0]).unwrap();

    let mut full_ns = Vec::with_capacity(letters.len());
    let mut full_results = Vec::with_capacity(letters.len());
    for state in &states {
        let t0 = Instant::now();
        let f = completion::facts(k, state).unwrap();
        full_ns.push(t0.elapsed().as_nanos());
        full_results.push(f);
    }

    let mut tracker = completion::tracker_from_solved(k);
    let mut quick_ns = Vec::with_capacity(letters.len());
    for (i, &m) in letters.iter().enumerate() {
        let t0 = Instant::now();
        tracker.apply_primitive(m).unwrap();
        let f = tracker.facts();
        quick_ns.push(t0.elapsed().as_nanos());
        assert_eq!(f, full_results[i], "turn {i}");
    }

    full_ns.sort_unstable();
    quick_ns.sort_unstable();
    let median = |v: &[u128]| (v[v.len() / 2 - 1] + v[v.len() / 2]) / 2;
    let fmt_ms = |ns: u128| format!("{}.{:03}", ns / 1_000_000, (ns % 1_000_000) / 1_000);
    println!(
        "kernel_200_turns: full_scan median={} ms worst={} ms | quick_turn median={} ms worst={} ms",
        fmt_ms(median(&full_ns)),
        fmt_ms(*full_ns.last().unwrap()),
        fmt_ms(median(&quick_ns)),
        fmt_ms(*quick_ns.last().unwrap()),
    );
}
