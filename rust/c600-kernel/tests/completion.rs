//! When 600-cell-Full is finished: the facts, the quick tracker, the mathematics behind them and the two moments.
//!
//! - One test for each of the seven rules of what must never happen.
//! - A count from the model's tables that shares no function with the library, compared at home, after 1, 10 and 500
//!   random legal turns and on hand-made arrays.
//! - The mathematics that the module's head names: the fixed centres, one sticker per cell in every piece, even
//!   generators, the look-alike classes, and a legal word that leaves three pieces with every colour restored.
//! - The two moments on recorded actions over real states, against a statement of the rules that knows the whole
//!   line of states, live, rebuilt at every cut, and with the facts computed again by the quick tracker.

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};

use c600_kernel::archive::{self, Zip};
use c600_kernel::completion::moments::{
    MomentMachine, MomentOutput, MomentStep, NoMomentReason, SolveStart, StateFacts, StepKind,
};
use c600_kernel::completion::{self, CompletionFacts, CompletionTotals, LeftPiece, OrbitCompletion, PieceIssue};
use c600_kernel::json::{self, Value};
use c600_kernel::{codes, Derivation, Kernel, ProtectedSet, Recipe, Snapshot, GENERATORS, ORBITS, PIECES, SLOTS};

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
    after(base, &kernel().word(letters).expect("legal letters"))
}

/// The state after a recipe.
fn after(base: &Snapshot, recipe: &Recipe) -> Snapshot {
    match kernel().derive(base, recipe, &ProtectedSet::none()).expect("no certificate failure") {
        Derivation::Derived(d) => d.state,
        Derivation::Refused(r) => panic!("unexpected refusal: {}", r.refusal.code),
    }
}

fn star(orbit: i64, node: i64, sign: i64) -> Value {
    let int = Value::Int;
    json::object([
        ("kind", Value::String("star".into())),
        ("orbit", int(orbit)),
        ("node", int(node)),
        ("sign", int(sign)),
    ])
}

fn word_step(letters: &[i64]) -> Value {
    let moves = letters.iter().map(|&m| Value::Int(m)).collect();
    json::object([("kind", Value::String("word".into())), ("moves", Value::Array(moves))])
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
            if (r >> 32) & 1 == 0 {
                mag
            } else {
                -mag
            }
        })
        .collect()
}

/// Explicit 4-star legal recipe (234 primitives) in orbit 33 that restores every colour while 3-cycling three
/// pieces of orbit 33 in cell 112: pieces 35611, 35686, 35778.
fn colour_restored_3_cycle_state() -> Snapshot {
    let k = kernel();
    let steps = vec![star(33, 132, -1), star(33, 0, 1), star(33, 31, -1), star(33, 132, 1)];
    let recipe = k.recipe(&Value::Array(steps)).unwrap();
    assert_eq!(recipe.primitive_count(), 234);
    after(&k.solved(), &recipe)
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

    // Two of those pieces exchanged by hand, which no legal word does: the colours are restored and two are left.
    let mut exchanged = k.solved().labels().to_vec();
    swap_pieces(raw, &mut exchanged, 35611, 35686);
    let f2 = completion::facts_from_labels(k, &exchanged).unwrap();
    assert_eq!((f2.complete, f2.colours_restored, f2.left), (false, true, 2));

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

const MIXED: StateFacts = StateFacts { complete: false, colours_restored: false, left: 100 };
const COLOURS: StateFacts = StateFacts { complete: false, colours_restored: true, left: 3 };
const HOME: StateFacts = StateFacts { complete: true, colours_restored: true, left: 0 };

fn moment_step(kind: StepKind, before: StateFacts, after: StateFacts) -> MomentStep {
    MomentStep { kind, before: Some(before), after: Some(after) }
}

/// A machine whose solve began in a state with these facts.
fn began(kind: StepKind, after: Option<StateFacts>) -> MomentMachine {
    let mut machine = MomentMachine::new();
    let output = machine.step(MomentStep { kind, before: Some(HOME), after });
    assert_eq!(output, MomentOutput::None(NoMomentReason::NotCommitted), "{kind:?}");
    machine
}

/// Rule 5: No congratulation for new, reset, imported, practised, reopened, replayed, undo, redo, rollback,
/// or a puzzle that was never mixed (one turn and its inverse on a fresh puzzle), or unknown start/facts.
#[test]
fn rule_5_no_congratulation_for_non_committed_or_unmixed_solve() {
    for kind in [
        StepKind::Undo,
        StepKind::Redo,
        StepKind::Rollback,
        StepKind::Reset,
        StepKind::New,
        StepKind::Import,
        StepKind::Practice,
        StepKind::Reopen,
        StepKind::Replay,
    ] {
        for after in [COLOURS, HOME] {
            let mut m = began(StepKind::New, Some(MIXED));
            let out = m.step(moment_step(kind, MIXED, after));
            assert_eq!(out, MomentOutput::None(NoMomentReason::NotCommitted), "{kind:?}");
            assert!(!m.awarded_colours() && !m.awarded_complete(), "{kind:?}");
        }
    }

    // Never mixed: one turn and its inverse on a puzzle that is new, reset or imported at home.
    for kind in [StepKind::New, StepKind::Reset, StepKind::Import] {
        let mut m = began(kind, Some(HOME));
        assert_eq!(m.start(), SolveStart::AtHome);
        for (before, after) in [(HOME, MIXED), (MIXED, HOME)] {
            let out = m.step(moment_step(StepKind::Committed, before, after));
            assert_eq!(out, MomentOutput::None(NoMomentReason::SolveNotMixed), "{kind:?}");
        }
    }

    // An unknown start: no step has begun a solve, or the facts of the state it began in are unknown or impossible.
    let impossible = StateFacts { complete: true, colours_restored: true, left: 2 };
    for mut m in [MomentMachine::new(), began(StepKind::New, None), began(StepKind::Import, Some(impossible))] {
        assert_eq!(m.start(), SolveStart::Unknown);
        let out = m.step(moment_step(StepKind::Committed, MIXED, HOME));
        assert_eq!(out, MomentOutput::None(NoMomentReason::StartUnknown));
    }

    // Unknown or impossible facts before or after the committed action.
    let mut m = began(StepKind::New, Some(MIXED));
    for (before, after, reason) in [
        (None, Some(HOME), NoMomentReason::FactsUnknown),
        (Some(MIXED), None, NoMomentReason::FactsUnknown),
        (Some(MIXED), Some(impossible), NoMomentReason::InconsistentFacts),
    ] {
        let out = m.step(MomentStep { kind: StepKind::Committed, before, after });
        assert_eq!(out, MomentOutput::None(reason));
    }
}

/// Rule 6: No second congratulation of the same kind in the same solve; no small one after the full one;
/// never both for one action. New, Reset and Import begin a new solve.
#[test]
fn rule_6_no_duplicate_moment_or_small_after_full_or_both() {
    let committed = |m: &mut MomentMachine, before, after| m.step(moment_step(StepKind::Committed, before, after));

    // Colours, mixed, colours again (no second small one), finished (once), then mixed, colours and finished again.
    let mut m = began(StepKind::New, Some(MIXED));
    for (before, after, expected) in [
        (MIXED, COLOURS, MomentOutput::ColoursRestored { left: 3 }),
        (COLOURS, MIXED, MomentOutput::None(NoMomentReason::NotFinished)),
        (MIXED, COLOURS, MomentOutput::None(NoMomentReason::AlreadyAwardedColours)),
        (COLOURS, COLOURS, MomentOutput::None(NoMomentReason::AlreadyAtTarget)),
        (COLOURS, HOME, MomentOutput::Complete),
        (HOME, MIXED, MomentOutput::None(NoMomentReason::AlreadyAwardedComplete)),
        (MIXED, COLOURS, MomentOutput::None(NoMomentReason::AlreadyAwardedComplete)),
        (MIXED, HOME, MomentOutput::None(NoMomentReason::AlreadyAwardedComplete)),
    ] {
        assert_eq!(committed(&mut m, before, after), expected, "{before:?} to {after:?}");
    }

    // From mixed to finished in one action earns the great moment alone, and no small one afterwards.
    let mut m = began(StepKind::New, Some(MIXED));
    assert_eq!(committed(&mut m, MIXED, HOME), MomentOutput::Complete);
    let none = MomentOutput::None(NoMomentReason::AlreadyAwardedComplete);
    assert_eq!(committed(&mut m, MIXED, COLOURS), none);

    // Each step that begins a solve lets both moments be earned again.
    for starter in [StepKind::Reset, StepKind::New, StepKind::Import] {
        assert_eq!(m.step(moment_step(starter, HOME, MIXED)), MomentOutput::None(NoMomentReason::NotCommitted));
        assert_eq!((m.start(), m.awarded_colours(), m.awarded_complete()), (SolveStart::Mixed, false, false));
        assert_eq!(committed(&mut m, MIXED, COLOURS), MomentOutput::ColoursRestored { left: 3 }, "{starter:?}");
        assert_eq!(committed(&mut m, COLOURS, HOME), MomentOutput::Complete, "{starter:?}");
    }
}

/// Rule 7: the quick tracker equals the full scan in every field and in the list of what is left, after legal
/// letters, macros and their inverses, from solved and from scrambled states. A refused letter changes nothing.
#[test]
fn rule_7_quick_tracker_matches_full_scan_after_turns_macros_and_refusals() {
    let k = kernel();
    let equal = |tracker: &completion::CompletionTracker<'_>, state: &Snapshot, tag: &str| {
        assert_eq!(tracker.labels(), state.labels(), "{tag}: labels");
        assert_eq!(tracker.facts(), completion::facts(k, state).unwrap(), "{tag}: facts");
        assert_eq!(tracker.left_pieces(), completion::left_pieces(k, state).unwrap(), "{tag}: left");
    };
    let refused = [0, 1201, -1201, 4000, i64::from(i32::MIN), i64::MIN, i64::MAX];
    // Macros with and without other orbits in their effect, the word that restores the colours, and one that is empty.
    let mut macros: Vec<Vec<Value>> = [(33, 31), (32, 5), (28, 40), (25, 9), (34, 7), (6, 11), (15, 200), (0, 17)]
        .map(|(o, n)| vec![star(o, n, 1)])
        .into();
    macros.push(vec![star(33, 132, -1), star(33, 0, 1), star(33, 31, -1), star(33, 132, 1)]);
    macros.push(vec![word_step(&[5, 17, -5, -17])]);
    macros.push(vec![word_step(&[9, -9])]);

    for scramble in [vec![], random_letters(0xC600_7777, 3), random_letters(0xC600_7778, 40)] {
        let mut state = k.solved();
        let mut tracker = completion::tracker_from_solved(k);
        equal(&tracker, &state, "solved");
        for &letter in &scramble {
            tracker.apply_primitive(letter).unwrap();
            state = derived(&state, &[letter]);
            equal(&tracker, &state, "a turn");
        }
        // A tracker that starts in the scrambled state goes the same way as the one that was turned there.
        let mut late = completion::tracker(k, &state).unwrap();
        for (index, steps) in macros.iter().enumerate() {
            for &letter in &refused {
                for tracker in [&mut tracker, &mut late] {
                    assert_eq!(tracker.apply_primitive(letter).unwrap_err().code, codes::RECIPE_SHAPE, "{letter}");
                }
            }
            equal(&tracker, &state, "refused letters");
            let there = k.recipe(&Value::Array(steps.clone())).unwrap();
            let back: Vec<i64> = k.letters(&there).unwrap().iter().rev().map(|&m| -i64::from(m)).collect();
            let before = tracker.facts();
            // There, back, and there again, so that the next macro starts from what this one left.
            for (way, recipe) in [("there", &there), ("back", &k.word(&back).unwrap()), ("again", &there)] {
                let effect = k.effect(recipe).unwrap();
                tracker.apply_effect(&effect).unwrap();
                late.apply_effect(&effect).unwrap();
                state = after(&state, recipe);
                let tag = format!("macro {index} {way} after {} letters", scramble.len());
                equal(&tracker, &state, &tag);
                equal(&late, &state, &tag);
                if way == "back" {
                    assert_eq!(tracker.facts(), before, "{tag}");
                }
            }
            for (letter, sign) in [(index as i64 + 1, 1), (index as i64 + 1, -1)] {
                tracker.apply_primitive(letter * sign).unwrap();
                late.apply_primitive(letter * sign).unwrap();
            }
            equal(&tracker, &state, "a turn and its inverse");
        }
    }
}

/// A tracker that shares its kernel follows from state to state, however far apart they are, and equals the full scan
/// at each: no turn, a turn back, solved, the colours restored, and a mixed state again.
#[test]
fn a_shared_tracker_follows_to_any_state() {
    let k = kernel();
    let shared = Arc::new(Kernel::load(&repository().join("assets")).unwrap());
    let mixed = derived(&k.solved(), &random_letters(0xC600_7779, 40));
    let turned = derived(&mixed, &[17]);
    let states = [&turned, &turned, &mixed, &k.solved(), &colour_restored_3_cycle_state(), &k.solved(), &turned];
    let mut tracker = completion::CompletionTracker::shared(shared, &mixed).unwrap();
    for (index, state) in states.into_iter().enumerate() {
        tracker.follow(state).unwrap();
        assert_eq!(tracker.labels(), state.labels(), "{index}: labels");
        assert_eq!(tracker.facts(), completion::facts(k, state).unwrap(), "{index}: facts");
        assert_eq!(tracker.left_pieces(), completion::left_pieces(k, state).unwrap(), "{index}: left");
    }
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
        (1, 1200), // 0: k=2, C2
        (6, 600),  // 1: k=1, trivial
        (4, 600),  // 2: k=1, trivial
        (3, 1200), // 3: k=2, C2
        (12, 600), // 4: k=1, trivial
        (12, 600), // 5: k=1, trivial
        (1, 720),  // 6: k=5, D5
        (12, 600), // 7: k=1, trivial
        (3, 1200), // 8: k=2, C2
        (3, 2400), // 9: k=2, trivial
        (12, 600), // 10: k=1, trivial
        (3, 1200), // 11: k=2, C2
        (12, 600), // 12: k=1, trivial
        (12, 600), // 13: k=1, trivial
        (3, 2400), // 14: k=2, trivial
        (4, 600),  // 15: k=1, trivial
        (3, 2400), // 16: k=2, trivial
        (1, 1440), // 17: k=5, C5
        (12, 600), // 18: k=1, trivial
        (12, 600), // 19: k=1, trivial
        (3, 2400), // 20: k=2, trivial
        (12, 600), // 21: k=1, trivial
        (3, 1200), // 22: k=2, C2
        (3, 2400), // 23: k=2, trivial
        (12, 600), // 24: k=1, trivial
        (3, 1200), // 25: k=2, C2
        (12, 600), // 26: k=1, trivial
        (12, 600), // 27: k=1, trivial
        (1, 1440), // 28: k=5, C5
        (4, 600),  // 29: k=1, trivial
        (3, 2400), // 30: k=2, trivial
        (12, 600), // 31: k=1, trivial
        (3, 1200), // 32: k=2, C2
        (4, 600),  // 33: k=1, trivial
        (1, 120),  // 34: k=20, A5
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
// The two moments over recorded actions and real states
// =========================================================================

/// What a record keeps of an action: words of letters, never a state or its facts.
#[derive(Clone, Debug)]
enum Action {
    /// New, Reset or Import: the solve begins in the state that these words give from solved.
    Begin(StepKind, Vec<Vec<i64>>),
    Commit(Vec<i64>),
    Undo,
    Redo,
    /// To the state after this many actions of the line, 0 being the solve's start.
    Rollback(usize),
    /// Practice, Reopen or Replay: the puzzle stays as it is.
    Other(StepKind),
}

/// One state on the line that undo and redo move along.
#[derive(Clone)]
struct Stand {
    state: Snapshot,
    facts: StateFacts,
}

/// Which way the facts of the states are computed: by the full scan, or by the quick tracker from the state before.
#[derive(Clone, Copy, PartialEq)]
enum Way {
    Scan,
    Track,
}

/// Plays recorded actions from nothing: the steps for the machine with facts from the real states, and what each
/// action must earn. The expectation reads the whole line of states and no field of the machine: a committed action
/// earns the great moment when its state is finished, no state of the line before it is, and the solve has not
/// earned it; it earns the small moment when its state has the colours restored and is not finished, the state
/// before it has not, no state of the line before it is finished, and the solve has earned neither.
fn play(actions: &[Action], way: Way) -> (Vec<MomentStep>, Vec<Option<MomentOutput>>) {
    let k = kernel();
    let scan = |state: &Snapshot| StateFacts::from(&completion::facts(k, state).unwrap());
    let solved = k.solved();
    let mut line = vec![Stand { facts: scan(&solved), state: solved.clone() }];
    let (mut at, mut small, mut great) = (0, false, false);
    let (mut steps, mut earned) = (Vec::new(), Vec::new());
    for action in actions {
        let before = line[at].facts;
        let mut moment = None;
        let kind = match action {
            Action::Begin(kind, words) => {
                let state = words.iter().fold(solved.clone(), |state, word| derived(&state, word));
                line = vec![Stand { facts: scan(&state), state }];
                (at, small, great) = (0, false, false);
                *kind
            }
            Action::Commit(word) => {
                let state = derived(&line[at].state, word);
                let facts = match way {
                    Way::Scan => scan(&state),
                    Way::Track => {
                        let mut tracker = completion::tracker(k, &line[at].state).unwrap();
                        tracker.apply_effect(&k.effect(&k.word(word).unwrap()).unwrap()).unwrap();
                        assert_eq!(tracker.labels(), state.labels());
                        StateFacts::from(&tracker.facts())
                    }
                };
                line.truncate(at + 1);
                if !great && line.iter().all(|stand| !stand.facts.complete) {
                    if facts.complete {
                        great = true;
                        moment = Some(MomentOutput::Complete);
                    } else if facts.colours_restored && !before.colours_restored && !small {
                        small = true;
                        moment = Some(MomentOutput::ColoursRestored { left: facts.left });
                    }
                }
                line.push(Stand { state, facts });
                at += 1;
                StepKind::Committed
            }
            Action::Undo => {
                at = at.saturating_sub(1);
                StepKind::Undo
            }
            Action::Redo => {
                at = (at + 1).min(line.len() - 1);
                StepKind::Redo
            }
            Action::Rollback(target) => {
                at = (*target).min(line.len() - 1);
                StepKind::Rollback
            }
            Action::Other(kind) => *kind,
        };
        steps.push(MomentStep { kind, before: Some(before), after: Some(line[at].facts) });
        earned.push(moment);
    }
    (steps, earned)
}

/// The moment of an output, if it is one.
fn moment(output: MomentOutput) -> Option<MomentOutput> {
    (!matches!(output, MomentOutput::None(_))).then_some(output)
}

/// Plays the actions, checks the machine against the expectation live and rebuilt at every cut, and returns what
/// each action earned.
fn earned(actions: &[Action]) -> Vec<Option<MomentOutput>> {
    let (steps, expected) = play(actions, Way::Scan);
    let (machine, outputs) = MomentMachine::replay(&steps);
    for (index, output) in outputs.iter().enumerate() {
        assert_eq!(moment(*output), expected[index], "action {index}: {:?} gives {output:?}", actions[index]);
    }
    for cut in 0..=steps.len() {
        let mut rebuilt = MomentMachine::from_recorded(&steps[..cut]);
        for (index, &step) in steps.iter().enumerate().skip(cut) {
            assert_eq!(moment(rebuilt.step(step)), expected[index], "action {index} after a rebuild at {cut}");
        }
        assert_eq!(rebuilt, machine, "rebuilt at {cut}");
    }
    expected
}

fn back(word: &[i64]) -> Vec<i64> {
    word.iter().rev().map(|&m| -m).collect()
}

/// The 234 letters that leave three pieces with every colour restored.
fn colours_word() -> Vec<i64> {
    let k = kernel();
    let steps = vec![star(33, 132, -1), star(33, 0, 1), star(33, 31, -1), star(33, 132, 1)];
    k.letters(&k.recipe(&Value::Array(steps)).unwrap()).unwrap().into_iter().map(i64::from).collect()
}

/// An import begins a new solve: after a finished puzzle, an imported mixed puzzle earns the great moment again when
/// it is finished, and the small one before it. The import itself earns nothing, also when it is finished already.
#[test]
fn an_import_begins_a_new_solve_and_earns_nothing_itself() {
    let colours = colours_word();
    let (small, great) = (Some(MomentOutput::ColoursRestored { left: 3 }), Some(MomentOutput::Complete));
    let actions = [
        Action::Begin(StepKind::New, vec![vec![5, 17]]),
        Action::Commit(vec![-17, -5]),
        Action::Begin(StepKind::Import, vec![colours.clone(), vec![9, -200]]),
        Action::Commit(vec![200, -9]),
        Action::Commit(back(&colours)),
        Action::Begin(StepKind::Import, vec![vec![30]]),
        Action::Commit(vec![-30]),
        Action::Begin(StepKind::Import, vec![]),
        Action::Commit(vec![30]),
        Action::Commit(vec![-30]),
        Action::Begin(StepKind::Import, vec![colours.clone()]),
        Action::Commit(back(&colours)),
    ];
    let expected = [None, great, None, small, great, None, great, None, None, None, None, great];
    assert_eq!(earned(&actions), expected);
}

/// What the start is after a rollback: the machine's own rule. A rollback stays in the solve and keeps what was
/// earned; a committed action that leaves a finished puzzle goes on from home; going forward again without one
/// changes nothing.
#[test]
fn the_start_after_a_rollback_is_the_machines_own_rule() {
    let great = Some(MomentOutput::Complete);
    let turn = |m: i64| Action::Commit(vec![m]);

    // Solved, rolled back to a mixed state and solved again: the same solve, so nothing new.
    let actions = [Action::Begin(StepKind::New, vec![vec![5, 17]]), turn(-17), turn(-5), Action::Rollback(1), turn(-5)];
    assert_eq!(earned(&actions), [None, None, great, None, None]);

    // Solved and turned on, rolled back to the solved checkpoint, one turn and its inverse: nothing new.
    let actions = [
        Action::Begin(StepKind::New, vec![vec![5, 17]]),
        turn(-17),
        turn(-5),
        turn(44),
        Action::Rollback(2),
        turn(9),
        turn(-9),
    ];
    assert_eq!(earned(&actions), [None, None, great, None, None, None, None]);

    // The same after a restart that rebuilds the machine, and after a reset to home.
    let mut actions = actions.to_vec();
    actions.push(Action::Other(StepKind::Reopen));
    actions.extend([turn(9), turn(-9), Action::Begin(StepKind::Reset, vec![]), turn(9), turn(-9)]);
    assert_eq!(earned(&actions).iter().flatten().count(), 1);

    // A solved checkpoint before the scramble, as a record holds it whose line goes back beyond the solve's start.
    // Nothing has been earned yet. A turn and its inverse from there earn nothing; a look and the way forward again
    // leave the solve mixed, and finishing it earns the great moment.
    let there = |kind, before, after| moment_step(kind, before, after);
    let mut m = began(StepKind::New, Some(MIXED));
    m.step(there(StepKind::Rollback, MIXED, HOME));
    m.step(there(StepKind::Redo, HOME, MIXED));
    assert_eq!(m.start(), SolveStart::Mixed);
    let mut stays = m;
    assert_eq!(m.step(there(StepKind::Committed, MIXED, HOME)), MomentOutput::Complete);
    stays.step(there(StepKind::Rollback, MIXED, HOME));
    let none = MomentOutput::None(NoMomentReason::SolveNotMixed);
    assert_eq!(stays.step(there(StepKind::Committed, HOME, MIXED)), none);
    assert_eq!(stays.start(), SolveStart::AtHome);
    assert_eq!(stays.step(there(StepKind::Committed, MIXED, HOME)), none);
}

/// 320 recorded actions of every kind over real states: scrambles, turns, macros and their inverses, undo, redo and
/// rollback. The machine earns what the line of states says, live and after a rebuild at every cut, and the facts
/// that the quick tracker computes from the same record give the same steps.
#[test]
fn moments_rebuild_matches_at_every_cut_of_320_actions_over_real_states() {
    let mut rng = 0x5EED_B0B0_2026u64;
    let mut draw = |n: usize| ((next_u64(&mut rng) >> 11) % n as u64) as usize;
    let colours = colours_word();
    let letter = |draw: &mut dyn FnMut(usize) -> usize| (draw(GENERATORS) as i64 + 1) * [1, -1][draw(2)];

    // For each state of the line the words that lead there from home, so that a draw can take the last one back.
    let mut line: Vec<Vec<Vec<i64>>> = vec![vec![]];
    let mut at = 0usize;
    let mut actions = Vec::with_capacity(320);
    while actions.len() < 320 {
        let begin = actions.is_empty() || draw(16) == 0;
        actions.push(if begin {
            let mut words = if draw(2) == 0 { vec![colours.clone()] } else { vec![] };
            words.extend((0..draw(3)).map(|_| vec![letter(&mut draw), letter(&mut draw)]));
            line = vec![words.clone()];
            at = 0;
            Action::Begin([StepKind::New, StepKind::Reset, StepKind::Import][draw(3)], words)
        } else {
            match draw(20) {
                0 | 1 => {
                    at = at.saturating_sub(1);
                    Action::Undo
                }
                2 => {
                    at = (at + 1).min(line.len() - 1);
                    Action::Redo
                }
                3 => {
                    at = draw(line.len());
                    Action::Rollback(at)
                }
                4 => Action::Other([StepKind::Practice, StepKind::Reopen, StepKind::Replay][draw(3)]),
                choice => {
                    let mut words = line[at].clone();
                    let word = if choice < 15 && !words.is_empty() {
                        back(&words.pop().unwrap())
                    } else {
                        words.push(if choice == 19 { colours.clone() } else { vec![letter(&mut draw)] });
                        words.last().unwrap().clone()
                    };
                    line.truncate(at + 1);
                    line.push(words);
                    at += 1;
                    Action::Commit(word)
                }
            }
        });
    }

    let moments = earned(&actions);
    let count = |wanted: fn(&MomentOutput) -> bool| moments.iter().flatten().filter(|m| wanted(m)).count();
    let great = count(|m| *m == MomentOutput::Complete);
    let small = count(|m| *m == MomentOutput::ColoursRestored { left: 3 });
    let (steps, _) = play(&actions, Way::Track);
    assert_eq!(steps, play(&actions, Way::Scan).0, "the tracker's facts give the same steps");
    let finished =
        steps.iter().filter(|s| s.kind == StepKind::Committed && s.after.is_some_and(|facts| facts.complete)).count();
    assert!(great >= 8 && small >= 4, "{great} great and {small} small moments");
    assert!(finished >= 2 * great, "{finished} committed finishes, of which {great} earn the moment");
    for kind in [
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
    ] {
        assert!(steps.iter().any(|s| s.kind == kind), "{kind:?} occurs");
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
