//! Comprehensive tests for `c600-names` (K2, package N1): `notation-names.md` and `notation.md`.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};

use c600_jumble::model::{CELL_SLOTS, NP, NS, POLES};
use c600_jumble::nu::{I_A_MENU_IDENTITY, I_A_ORDER_DIGEST};
use c600_jumble::q5::{dot, matmul, matvec, transpose, Mat4, Vec4, Q5};
use c600_jumble::twist::Menu;
use c600_jumble::Context;
use c600_kernel::{Kernel, ORBITS};
use c600_names::{
    menu_turns, moves_text, read_cell, read_orbit, short_twists_text, turns, turns_and_moves_text, twists_text,
    word_text, ChoiceRefusal, CopyForm, FilterRefusal, Kind, Members, Move, Names, Object, OldAddressRefusal,
    OldFilterRefusal, Refusal, Situation, TurnRefusal, MAX_FILTER_CHARS, MAX_FILTER_LEVELS, MAX_NAME_BYTES,
    OLD_EDITION,
};

struct Fixture {
    kernel: Arc<Kernel>,
    exact: Arc<Context>,
    names: Names,
}

fn assets_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..").join("assets")
}

fn fixture() -> &'static Fixture {
    static FIXTURE: OnceLock<Fixture> = OnceLock::new();
    FIXTURE.get_or_init(|| {
        let assets = assets_dir();
        let kernel = Arc::new(Kernel::load(&assets).expect("kernel loads"));
        let exact = Arc::new(Context::load(&assets).expect("exact model loads"));
        let names = Names::new(kernel.clone(), exact.clone()).expect("names build");
        Fixture { kernel, exact, names }
    })
}

fn solved_situation<'a>(f: &'a Fixture, working: Option<usize>, sets: &'a BTreeMap<String, Members>) -> Situation<'a> {
    static SOLVED: OnceLock<c600_kernel::Snapshot> = OnceLock::new();
    let state = SOLVED.get_or_init(|| f.kernel.solved());
    Situation { state, working, selected: None, protected: &[], preview: &[], sets }
}

/// What a lock on O30 holds.
fn places_of_orbit_30() -> Vec<usize> {
    let orbits = &fixture().exact.model.orbit_id;
    (0..NP).filter(|&place| orbits[place] == 30).collect()
}

fn count_chosen(mask: &[bool]) -> usize {
    mask.iter().filter(|&&b| b).count()
}

#[test]
fn computed_examples_from_notation_names_and_notation() {
    let f = fixture();
    let n = &f.names;
    let model_id = n.model_id();

    // Cells and poles (notation-names.md §1, notation.md §3.1)
    assert_eq!(n.display(Object::Cell(13)).as_deref(), Some("C14 (φ³, φ, 0, 1/φ)"));
    assert_eq!(n.short(Object::Cell(13)).as_deref(), Some("C14"));
    assert_eq!(n.typed(Object::Cell(13)).as_deref(), Some("C14"));
    assert_eq!(n.copy(Object::Cell(13), CopyForm::Typed).as_deref(), Some("C14"));
    assert_eq!(n.copy(Object::Cell(13), CopyForm::Canonical).as_deref(), Some("C14"));
    assert_eq!(n.display(Object::Cell(12)).as_deref(), Some("C13 (φ+2, φ, φ, φ)"));

    // Orbits and mirror twins (notation-names.md §1, §2; notation.md §3.2)
    assert_eq!(n.display(Object::Orbit(30)).as_deref(), Some("O30 (2, 16)"));
    assert_eq!(n.short(Object::Orbit(30)).as_deref(), Some("O30"));
    assert_eq!(n.typed(Object::Orbit(30)).as_deref(), Some("O30"));
    assert_eq!(n.copy(Object::Orbit(30), CopyForm::Typed).as_deref(), Some("O30"));
    assert_eq!(n.copy(Object::Orbit(30), CopyForm::Canonical).as_deref(), Some("O30"));
    assert_eq!(n.display(Object::Orbit(5)).as_deref(), Some("O05 (1, 5, +)"));
    assert_eq!(n.display(Object::Orbit(4)).as_deref(), Some("O04 (1, 5, −)"));
    // Check all four mirror twin pairs have opposite signs.
    for (a, b) in [(4, 5), (12, 13), (18, 19), (26, 27)] {
        let da = n.display(Object::Orbit(a)).unwrap();
        let db = n.display(Object::Orbit(b)).unwrap();
        assert!((da.ends_with(", +)") && db.ends_with(", −)")) || (da.ends_with(", −)") && db.ends_with(", +)")), "{da} vs {db}");
    }

    // Piece / position / slot / sticker 1000 & 8577 (notation-names.md §1, §2)
    assert_eq!(n.display(Object::Piece(1000)).as_deref(), Some("O30.C3.bad"));
    assert_eq!(n.short(Object::Piece(1000)).as_deref(), Some("C3.bad"));
    assert_eq!(n.typed(Object::Piece(1000)).as_deref(), Some("O30.C3.bad"));
    assert_eq!(n.plain_id(Object::Piece(1000)).as_deref(), Some("piece 1000"));
    assert_eq!(n.display(Object::Position(1000)).as_deref(), Some("@O30.C3.bad"));
    assert_eq!(n.short(Object::Position(1000)).as_deref(), Some("@C3.bad"));
    assert_eq!(n.typed(Object::Position(1000)).as_deref(), Some("@O30.C3.bad"));
    assert_eq!(n.plain_id(Object::Position(1000)).as_deref(), Some("position 1000"));
    assert_eq!(n.display(Object::Slot(8577)).as_deref(), Some("@O30.C3.bad:C20"));
    assert_eq!(n.short(Object::Slot(8577)).as_deref(), Some("@C3.bad:C20"));
    assert_eq!(n.typed(Object::Slot(8577)).as_deref(), Some("@O30.C3.bad:C20"));
    assert_eq!(n.plain_id(Object::Slot(8577)).as_deref(), Some("slot 8577"));
    assert_eq!(n.display(Object::Sticker(8577)).as_deref(), Some("O30.C3.bad:C20"));
    assert_eq!(n.short(Object::Sticker(8577)).as_deref(), Some("C3.bad:C20"));
    assert_eq!(n.typed(Object::Sticker(8577)), None);
    assert_eq!(n.plain_id(Object::Sticker(8577)).as_deref(), Some("sticker 8577"));
    assert_eq!(n.copy(Object::Sticker(8577), CopyForm::Typed).as_deref(), Some("O30.C3.bad:C20"));
    assert_eq!(n.copy(Object::Sticker(8577), CopyForm::Canonical).as_deref(), Some("sticker 8577"));

    // Addresses (notation.md §4.3)
    assert_eq!(
        n.copy(Object::Piece(1000), CopyForm::Typed).as_deref(),
        Some(format!("Magic600.Piece|corner-letters-v1|{model_id}|O30.C3.bad").as_str())
    );
    assert_eq!(
        n.copy(Object::Position(1000), CopyForm::Typed).as_deref(),
        Some(format!("Magic600.Position|corner-letters-v1|{model_id}|@O30.C3.bad").as_str())
    );
    assert_eq!(
        n.copy(Object::Slot(8577), CopyForm::Typed).as_deref(),
        Some(format!("Magic600.Slot|corner-letters-v1|{model_id}|@O30.C3.bad:C20").as_str())
    );
    assert_eq!(n.copy(Object::Piece(1000), CopyForm::Canonical).as_deref(), Some("piece 1000"));
    assert_eq!(n.copy(Object::Position(1000), CopyForm::Canonical).as_deref(), Some("position 1000"));
    assert_eq!(n.copy(Object::Slot(8577), CopyForm::Canonical).as_deref(), Some("slot 8577"));

    // Centre of C14 (notation-names.md §2, notation.md §3.2)
    assert_eq!(n.display(Object::Piece(4670)).as_deref(), Some("C14.0"));
    assert_eq!(n.short(Object::Piece(4670)).as_deref(), Some("C14.0"));
    assert_eq!(n.display(Object::Position(4670)).as_deref(), Some("@C14.0"));
    assert_eq!(n.display(Object::Sticker(5629)).as_deref(), Some("C14.0:C14"));
    assert_eq!(n.display(Object::Slot(5629)).as_deref(), Some("@C14.0:C14"));

    // Table in notation-names.md §5
    let table: &[(&str, usize, &[usize])] = &[
        ("O00.C1.acd", 1, &[1, 5630]),
        ("O07.C194.bc", 60000, &[83715]),
        ("O14.C15.bdc", 5000, &[6240, 7971]),
        ("O20.C10.dcb", 3700, &[4296, 5033]),
        ("O31.C328.ca", 100000, &[141947]),
        ("O33.C600.d", 177119, &[259798]),
        ("O34.C1.a", 116, &[116]),
    ];
    for &(expected_name, id, slots) in table {
        assert_eq!(n.display(Object::Piece(id)).as_deref(), Some(expected_name));
        assert_eq!(n.read_piece(expected_name, None), Ok(id));
        assert_eq!(n.read_position(&format!("@{expected_name}"), None), Ok(id));
        for &slot in slots {
            let cell_num = slot / CELL_SLOTS + 1;
            let expected_slot = format!("@{expected_name}:C{cell_num}");
            assert_eq!(n.display(Object::Slot(slot)).as_deref(), Some(expected_slot.as_str()));
            assert_eq!(n.find(&expected_slot, None), Ok(Object::Slot(slot)));
        }
    }
    assert_eq!(f.exact.model.hosts(116).len(), 20);

    // Ambiguity of C3.bad: 17 orbits read it, including O30 -> 1000, O05 -> 932, O32 -> 1028
    assert_eq!(n.read_piece("C3.bad", Some(30)), Ok(1000));
    assert_eq!(n.read_piece("C3.bad", Some(5)), Ok(932));
    assert_eq!(n.read_piece("C3.bad", Some(32)), Ok(1028));
    let matching_orbits = (0..ORBITS).filter(|&o| n.read_piece("C3.bad", Some(o)).is_ok()).count();
    assert_eq!(matching_orbits, 17);

    // Other examples in notation.md §3.1, §3.7
    assert_eq!(n.read_position("@O34.C3.a", None), Ok(909));
    assert_eq!(n.read_position("@C5.bca", Some(30)), Ok(1771));
    assert_eq!(n.read_position("@O30.C20.cad", None), Ok(1000));

    // Out-of-range ids return None
    assert_eq!(n.display(Object::Cell(POLES)), None);
    assert_eq!(n.display(Object::Orbit(ORBITS)), None);
    assert_eq!(n.display(Object::Piece(NP)), None);
    assert_eq!(n.display(Object::Position(NP)), None);
    assert_eq!(n.display(Object::Slot(NS)), None);
    assert_eq!(n.display(Object::Sticker(NS)), None);
}

#[test]
fn worked_example_and_turn_rules() {
    let f = fixture();
    let n = &f.names;
    let k = &f.kernel;

    // Worked example of notation-names.md §5: turn grip C3 by generator 6 (C3(acb)).
    let recipe = k.word(&[6]).unwrap();
    let solved = k.solved();
    let derived = match k.derive(&solved, &recipe, &c600_kernel::ProtectedSet::none()).unwrap() {
        c600_kernel::Derivation::Derived(d) => d,
        c600_kernel::Derivation::Refused(_) => panic!("generator 6 refused"),
    };
    let after = derived.state;
    let pos_info = k.positions(&after, &[1000]).unwrap();
    assert_eq!(pos_info[0].position, Some(894));
    assert_eq!(n.short(Object::Piece(1000)).as_deref(), Some("C3.bad"));
    assert_eq!(n.short(Object::Position(894)).as_deref(), Some("@C3.acd"));
    assert_eq!(n.short(Object::Piece(894)).as_deref(), Some("C3.acd"));

    // Slot @O30.C3.bad:C20 (8577) goes to @O30.C3.acd:C8 (notation.md §3.5, §3.6)
    let eff = k.effect(&recipe).unwrap();
    let map_slot = |eff: &c600_kernel::Effect, slot: i32| -> usize {
        match eff.source().binary_search(&slot) {
            Ok(idx) => eff.destination()[idx] as usize,
            Err(_) => slot as usize,
        }
    };
    assert_eq!(eff.moved_stickers(), 4596);
    assert_eq!(n.display(Object::Slot(map_slot(&eff, 8577))).as_deref(), Some("@O30.C3.acd:C8"));
    let c3_slot = n.find("@O30.C3.bad:C3", None).unwrap();
    let Object::Slot(c3_slot) = c3_slot else { panic!("expected slot") };
    assert_eq!(n.display(Object::Slot(map_slot(&eff, c3_slot as i32))).as_deref(), Some("@O30.C3.acd:C3"));

    // notation.md §3.3 turn-action table:
    // C1(ad)(bc) (gen 1) sends @O00.C1.acd (pos 1) to @O00.C1.abd
    let eff1 = k.effect(&k.word(&[1]).unwrap()).unwrap();
    let dst_slot1 = map_slot(&eff1, 1);
    assert_eq!(n.display(Object::Position(f.exact.model.slot_piece[dst_slot1] as usize)).as_deref(), Some("@O00.C1.abd"));

    // C2(ad)(bc) (gen 3) sends @O00.C2.abd (pos 437) to @O00.C1.bcd
    let pos437 = n.read_position("@O00.C2.abd", None).unwrap();
    assert_eq!(pos437, 437);
    let Object::Slot(slot437) = n.find("@O00.C2.abd:C2", None).unwrap() else { panic!() };
    let eff3 = k.effect(&k.word(&[3]).unwrap()).unwrap();
    let dst_slot3 = map_slot(&eff3, slot437 as i32);
    assert_eq!(n.display(Object::Position(f.exact.model.slot_piece[dst_slot3] as usize)).as_deref(), Some("@O00.C1.bcd"));

    // C3(acb) (gen 6) sends @O30.C1.dbc to @O30.C9.dba
    let Object::Slot(off_cell_slot) = n.find("@O30.C1.dbc:C1", None).unwrap() else { panic!() };
    let dst_off = map_slot(&eff, off_cell_slot as i32);
    assert_eq!(n.display(Object::Position(f.exact.model.slot_piece[dst_off] as usize)).as_deref(), Some("@O30.C9.dba"));

    // Filter checks in the state after C3(acb) (notation.md §3.10)
    let sets = BTreeMap::new();
    let sit_after = Situation { state: &after, working: None, selected: None, protected: &[], preview: &[], sets: &sets };
    let flt_piece = n.read_filter("O30.C3.bad", None).unwrap();
    let chosen_piece = n.choose(&flt_piece, &sit_after).unwrap();
    assert_eq!(count_chosen(&chosen_piece), 1);
    assert!(chosen_piece[894]);

    let flt_solved_o30 = n.read_filter("O30 & solved", None).unwrap();
    assert_eq!(count_chosen(&n.choose(&flt_solved_o30, &sit_after).unwrap()), 7008);

    let flt_cell_wrong = n.read_filter("cell_wrong", None).unwrap();
    assert!(n.choose(&flt_cell_wrong, &sit_after).unwrap()[894]);
}

#[test]
fn turns_and_menu_turns_examples_and_group() {
    let f = fixture();

    // Ordinary turns (notation.md §1, §3.3, §3.4)
    assert_eq!(word_text(&turns(&[]).unwrap()), "no moves");
    assert_eq!(word_text(&turns(&[1, 12]).unwrap()), "C1(ad)(bc) C6(acb)");
    assert_eq!(word_text(&turns(&[6, 6, 6, 6]).unwrap()), "C3(acb) · 4 moves");
    assert_eq!(word_text(&turns(&[6, 5]).unwrap()), "C3(abd) · 2 moves");
    assert_eq!(word_text(&turns(&[5, 6]).unwrap()), "C3(adc) · 2 moves");
    assert_eq!(word_text(&turns(&[5, 6, 5]).unwrap()), "C3(bcd) · 3 moves");
    assert_eq!(word_text(&turns(&[-6, 5, -6]).unwrap()), "C3(bcd) · 3 moves");
    assert_eq!(word_text(&turns(&[6, -6]).unwrap()), "C3 no turn · 2 moves");

    // Literal record preserved on collapsed turns
    let t = turns(&[5, 6, 5]).unwrap();
    assert_eq!(t.len(), 1);
    assert_eq!(t[0].cell(), 2);
    assert_eq!(t[0].moves(), &[Move::Generator(5), Move::Generator(6), Move::Generator(5)]);
    assert_eq!(t[0].cycles(), "(bcd)");
    assert_eq!(t[0].angle(), 120);
    assert!(!t[0].is_jumble());
    assert_eq!(t[0].short(), "C3(bcd) · 3 moves");

    let single = turns(&[6]).unwrap();
    assert_eq!(single[0].to_string(), "C3(acb)");
    assert_eq!(single[0].short(), "(acb)");
    assert_eq!(single[0].angle(), 120);

    // Star O30, node 703 (notation.md §3.4: 106 turns · 110 moves)
    let star_recipe = f
        .kernel
        .recipe(&c600_kernel::json::parse(br#"[{"kind":"star","orbit":30,"node":703,"sign":1}]"#).unwrap())
        .unwrap();
    let letters = f.kernel.letters(&star_recipe).unwrap();
    assert_eq!(letters.len(), 110);
    let star_turns = turns(&letters).unwrap();
    assert_eq!(turns_and_moves_text(&star_turns), "106 turns · 110 moves");
    assert_eq!(moves_text(&star_turns), "110 moves");

    // Jumble menu turns (notation.md §3.3, §3.12)
    let t0 = menu_turns(I_A_MENU_IDENTITY, I_A_ORDER_DIGEST, &[(91, 0)]).unwrap();
    assert_eq!(t0[0].to_string(), "no turn at C92");
    assert_eq!(t0[0].short(), "no turn");
    assert_eq!(t0[0].angle(), 0);
    assert!(!t0[0].is_jumble());

    let t50 = menu_turns(I_A_MENU_IDENTITY, I_A_ORDER_DIGEST, &[(91, 50)]).unwrap();
    assert_eq!(t50[0].to_string(), "C92(0ca) 120°");
    assert_eq!(t50[0].short(), "C92(0ca)");
    assert_eq!(t50[0].angle(), 120);
    assert!(t50[0].is_jumble());

    // Repair rows from notation.md §3.12 and Jumble length from §3.4
    let rep1 = menu_turns(I_A_MENU_IDENTITY, I_A_ORDER_DIGEST, &[(150, 1), (91, 50), (150, 1)]).unwrap();
    assert_eq!(word_text(&rep1), "C151(ad)(bc) C92(0ca) 120° C151(ad)(bc)");
    assert_eq!(twists_text(&rep1), "3 twists, menu I_a");
    assert_eq!(short_twists_text(&rep1), "3 twists");
    assert_eq!(twists_text(&t50), "1 twist, menu I_a");
    let rep2 = menu_turns(I_A_MENU_IDENTITY, I_A_ORDER_DIGEST, &[(91, 14), (227, 25)]).unwrap();
    assert_eq!(word_text(&rep2), "C92(0a)(cd) 180° C228(0c)(bd) 180°");

    // All 60 items of I_a are distinct and form a closed group of order 60 with valid angles
    let mut seen_cycles = HashSet::new();
    for item in 0..60 {
        let one = menu_turns(I_A_MENU_IDENTITY, I_A_ORDER_DIGEST, &[(0, item)]).unwrap();
        let cyc = one[0].cycles();
        assert!(seen_cycles.insert(cyc.clone()), "duplicate item {item}: {cyc}");
        if item == 0 {
            assert_eq!(one[0].angle(), 0);
        } else {
            assert!(matches!(one[0].angle(), 72 | 120 | 144 | 180), "item {item} angle {}", one[0].angle());
        }
    }
    assert_eq!(seen_cycles.len(), 60);
    for a in 0..60 {
        for b in 0..60 {
            let pair = menu_turns(I_A_MENU_IDENTITY, I_A_ORDER_DIGEST, &[(0, a), (0, b)]).unwrap();
            assert_eq!(pair.len(), 1);
            assert!(seen_cycles.contains(&pair[0].cycles()), "product ({a}, {b}) left A_5");
        }
    }

    // Refusals
    assert_eq!(turns(&[0]), Err(TurnRefusal::NotAMove(0)));
    assert_eq!(turns(&[1, 1201]), Err(TurnRefusal::NotAMove(1)));
    assert_eq!(turns(&[-1201]), Err(TurnRefusal::NotAMove(0)));
    assert_eq!(turns(&[i32::MIN]), Err(TurnRefusal::NotAMove(0)));
    assert_eq!(menu_turns("wrong", I_A_ORDER_DIGEST, &[(0, 1)]), Err(TurnRefusal::OtherMenu));
    assert_eq!(menu_turns(I_A_MENU_IDENTITY, "wrong", &[(0, 1)]), Err(TurnRefusal::OtherMenu));
    assert_eq!(menu_turns(I_A_MENU_IDENTITY, I_A_ORDER_DIGEST, &[(600, 1)]), Err(TurnRefusal::NotAMove(0)));
    assert_eq!(menu_turns(I_A_MENU_IDENTITY, I_A_ORDER_DIGEST, &[(0, 60)]), Err(TurnRefusal::NotAMove(0)));
}

#[test]
fn notation_4_5_all_41_accepted_and_62_refused() {
    let f = fixture();
    let n = &f.names;
    let m = n.model_id();
    let other_m = "0".repeat(64);
    let working = Some(30);
    let sets = BTreeMap::new();
    let sit = solved_situation(f, Some(30), &sets);

    // ---- 41 ACCEPTED ----
    let mut accepted = 0usize;

    // Cell (3)
    for (typed, expected_cell) in [("C14", 13), ("c600", 599), (" C3 ", 2)] {
        assert_eq!(read_cell(typed), Ok(expected_cell), "Cell {typed}");
        accepted += 1;
    }
    // Orbit (3)
    for (typed, expected_orbit) in [("O30", 30), ("O7", 7), ("o07", 7)] {
        assert_eq!(read_orbit(typed), Ok(expected_orbit), "Orbit {typed}");
        accepted += 1;
    }
    // Piece (7)
    let piece_addr = format!("Magic600.Piece|corner-letters-v1|{m}|O30.C3.bad");
    for (typed, id, canon) in [
        ("O30.C3.bad", 1000, "O30.C3.bad"),
        ("C3.bad", 1000, "O30.C3.bad"),
        ("o30.c3.BAD", 1000, "O30.C3.bad"),
        ("O30.C20.cad", 1000, "O30.C3.bad"),
        ("O00.C2.dba", 437, "O00.C2.abd"),
        ("C14.0", 4670, "C14.0"),
        (piece_addr.as_str(), 1000, "O30.C3.bad"),
    ] {
        assert_eq!(n.read_piece(typed, working), Ok(id), "Piece {typed}");
        assert_eq!(n.typed(Object::Piece(id)).as_deref(), Some(canon));
        accepted += 1;
    }
    // Position (6)
    let pos_addr = format!("Magic600.Position|corner-letters-v1|{m}|@O30.C3.bad");
    for (typed, id, canon) in [
        ("@O30.C3.bad", 1000, "@O30.C3.bad"),
        ("@C3.acd", 894, "@O30.C3.acd"),
        ("@C20.cad", 1000, "@O30.C3.bad"),
        ("@O34.C3.a", 909, "@O34.C3.a"),
        ("@C14.0", 4670, "@C14.0"),
        (pos_addr.as_str(), 1000, "@O30.C3.bad"),
    ] {
        assert_eq!(n.read_position(typed, working), Ok(id), "Position {typed}");
        assert_eq!(n.typed(Object::Position(id)).as_deref(), Some(canon));
        accepted += 1;
    }
    // Find (8)
    let slot_addr = format!("Magic600.Slot|corner-letters-v1|{m}|@O30.C3.bad:C20");
    for (typed, expected_obj, canon) in [
        ("C3", Object::Cell(2), "C3"),
        ("O30", Object::Orbit(30), "O30"),
        ("C3.bad", Object::Piece(1000), "O30.C3.bad"),
        ("@C3.bad", Object::Position(1000), "@O30.C3.bad"),
        ("@C3.bad:C20", Object::Slot(8577), "@O30.C3.bad:C20"),
        ("@O07.C194.bc:C194", Object::Slot(83715), "@O07.C194.bc:C194"),
        ("@C14.0:C14", Object::Slot(5629), "@C14.0:C14"),
        (slot_addr.as_str(), Object::Slot(8577), "@O30.C3.bad:C20"),
    ] {
        assert_eq!(n.find(typed, working), Ok(expected_obj), "Find {typed}");
        assert_eq!(n.typed(expected_obj).as_deref(), Some(canon));
        accepted += 1;
    }
    // Filter (14)
    for (typed, canon, expected_count) in [
        ("O30 & cell(C3)", "O30 & cell(C3)", Some(24)),
        ("O30&cell(C3)", "O30 & cell(C3)", Some(24)),
        ("O30 & cap_of(C3) & !cell(C3)", "O30 & cap_of(C3) & !cell(C3)", Some(168)),
        ("layer( C3 , L1 ) & o30", "layer(C3, L1) & O30", Some(96)),
        ("cell(C3) or not (O30 | O34)", "cell(C3) | !(O30 | O34)", Some(169_828)),
        ("C3.bad | @C3.acd", "O30.C3.bad | @O30.C3.acd", Some(2)),
        ("CELL(c3) AND solved", "cell(C3) & solved", Some(433)),
        ("home_cell(C3) & set(\"Case A | b\")", "home_cell(C3) & set(\"Case A | b\")", None),
        ("stickers >= 5 & cell(C3)", "stickers >= 5 & cell(C3)", Some(34)),
        ("rank = 0", "rank = 0", Some(600)),
        ("(rank = 0 | O00 | O01)", "(rank = 0 | O00 | O01)", Some(5_400)),
        ("!cell_wrong & O30", "!cell_wrong & O30", Some(7_200)),
        ("cell (C3)|layer(C3,\tL15)", "cell(C3) | layer(C3, L15)", Some(866)),
        ("set(\"a \\\"b\\\" \\\\ c\")", "set(\"a \\\"b\\\" \\\\ c\")", None),
    ] {
        let flt = n.read_filter(typed, working).unwrap_or_else(|e| panic!("Filter `{typed}` failed: {e}"));
        assert_eq!(flt.text(), canon, "Filter text for `{typed}`");
        // Round-trip canonical filter text
        let reparsed = n.read_filter(flt.text(), None).expect("canonical filter round-trips without working orbit");
        assert_eq!(reparsed, flt);
        if let Some(expected) = expected_count {
            let chosen = n.choose(&flt, &sit).unwrap();
            assert_eq!(count_chosen(&chosen), expected, "Filter count for `{typed}`");
        }
        accepted += 1;
    }
    assert_eq!(accepted, 41);

    // ---- 62 REFUSED ----
    let mut refused = 0usize;

    // Cell (8)
    for (typed, expected_msg) in [
        ("3", "write a cell as C1 to C600"),
        ("C013", "a cell number has no leading zero"),
        ("C0", "a cell number is 1 to 600"),
        ("C601", "a cell number is 1 to 600"),
        ("C 3", "write a cell as C1 to C600"),
        ("cap C3", "write a cell as C1 to C600"),
        ("C3.bad", "write a cell as C1 to C600"),
        ("С3", "only plain keyboard characters"), // Cyrillic С
    ] {
        let err = read_cell(typed).expect_err(&format!("Cell `{typed}` should fail"));
        assert_eq!(err.to_string(), expected_msg, "Cell `{typed}`");
        refused += 1;
    }
    // Orbit (3)
    for (typed, expected_msg) in [
        ("O35", "write an orbit as O00 to O34"),
        ("O007", "write an orbit as O00 to O34"),
        ("30", "write an orbit as O00 to O34"),
    ] {
        let err = read_orbit(typed).expect_err(&format!("Orbit `{typed}` should fail"));
        assert_eq!(err.to_string(), expected_msg, "Orbit `{typed}`");
        refused += 1;
    }
    // Piece (17)
    let p_wrong_kind = format!("Magic600.Position|corner-letters-v1|{m}|@O30.C3.bad");
    let p_other_ed = format!("Magic600.Piece|corner-letters-v2|{m}|O30.C3.bad");
    let p_other_m = format!("Magic600.Piece|corner-letters-v1|{other_m}|O30.C3.bad");
    let p_not_exact = format!("Magic600.Piece|corner-letters-v1|{m}|O30.C20.cad");
    let p_no_orbit = format!("Magic600.Piece|corner-letters-v1|{m}|C3.bad");
    let p_trailing = format!("Magic600.Piece|corner-letters-v1|{m}|O30.C3.bad x");
    for (typed, expected_msg) in [
        ("@C3.bad", "this place takes a piece, and this is a position"),
        ("C3", "a cell alone is not a piece or a place"),
        ("C3 .bad", "no name has this form"),
        ("C3.ba", "a name in O30 has 3 letters"),
        ("C3.aaa", "a corner is written twice"),
        ("C3.abe", "no name has this form"),
        ("O04.C3.bad", "O04 has no place with this corner order (its mirror twin has)"),
        ("O30.C14.0", "a centre has no orbit"),
        ("C3.bad:C20", "a sticker is not typed in 1.0; with @ in front it is a slot"),
        ("C3.bad C3.acd", "no name has this form"),
        ("p1000", "no name has this form"),
        (p_wrong_kind.as_str(), "this place takes a piece, and this is a position"),
        (p_other_ed.as_str(), "another naming edition: corner-letters-v2"),
        (p_other_m.as_str(), "another model"),
        (p_not_exact.as_str(), "an address holds the full name exactly as the program writes it"),
        (p_no_orbit.as_str(), "no orbit is set, so write it, as in O30.C3.bad"),
        (p_trailing.as_str(), "no name has this form"),
    ] {
        let err = n.read_piece(typed, working).expect_err(&format!("Piece `{typed}` should fail"));
        assert_eq!(err.to_string(), expected_msg, "Piece `{typed}`");
        refused += 1;
    }
    // Position (6)
    for (typed, expected_msg) in [
        ("C3.bad", "this place takes a position, and this is a piece"),
        ("@ C3.bad", "no name has this form"),
        ("@@C3.bad", "no name has this form"),
        ("@C3.bad:C20", "this place takes a position, and this is a slot"),
        ("@C3.bad:", "no name has this form"),
        ("A", "no name has this form"),
    ] {
        let err = n.read_position(typed, working).expect_err(&format!("Position `{typed}` should fail"));
        assert_eq!(err.to_string(), expected_msg, "Position `{typed}`");
        refused += 1;
    }
    // Find (3)
    for (typed, expected_msg) in [
        ("@C3.bad:C4", "this place is not on cell C4"),
        ("C3(acb)", "no name has this form"),
        ("[5, 6]", "no name has this form"),
    ] {
        let err = n.find(typed, working).expect_err(&format!("Find `{typed}` should fail"));
        assert_eq!(err.to_string(), expected_msg, "Find `{typed}`");
        refused += 1;
    }
    // Filter (25)
    let flt_addr = format!("Magic600.Piece|corner-letters-v1|{m}|O30.C3.bad");
    for (typed, expected_msg) in [
        ("cap(C3)", "old word that counts from 0: old cap(C3) is cap_of(C4)"),
        ("home(C013)", "old word that counts from 0: old home(C013) is home_cell(C14)"),
        ("shell(C3, 1)", "old word that counts from 0: old shell(C3, d) is layer(C4, Ld)"),
        ("color(C3)", "write home_cell(…); colour is only a class"),
        ("C3", "a cell alone chooses nothing; write cell(…) or home_cell(…)"),
        ("layer(C3, 1)", "write a layer as L0 to L15"),
        ("cell(C013)", "a cell number has no leading zero"),
        ("cell C3", "expected ( and found C3"),
        ("O30 cell(C3)", "unexpected cell"),
        ("O30 & (cell(C3)", "the filter stops too early"),
        ("O30 & cell(C3) &", "the filter stops too early"),
        ("set(Case A)", "write the name of a set in quotes"),
        ("set(\"\")", "the filter cannot read \"\")"),
        ("layer(C3, L 1)", "write a layer as L0 to L15"),
        ("layer(C3, L16)", "a layer number is 0 to 15"),
        ("layer(C3, L01)", "a layer number has no leading zero"),
        ("rank = 1 0", "unexpected 0"),
        ("stickers = 02", "the number has no leading zero"),
        ("stickers = 2or O30", "the filter cannot read 2or O30"),
        ("O30 and and O31", "unknown word and"),
        ("O30or O31", "unknown word O30or"),
        ("orbit < O02", "write the orbits themselves, as in O00 | O01"),
        ("color_wrong", "write cell_wrong; colour is only a class"),
        ("@C3.bad:C20", "a filter chooses whole places, not slots"),
        (flt_addr.as_str(), "the filter cannot read -letters"),
    ] {
        let err = n.read_filter(typed, working).expect_err(&format!("Filter `{typed}` should fail"));
        assert_eq!(err.to_string(), expected_msg, "Filter `{typed}`");
        refused += 1;
    }
    assert_eq!(refused, 62);
}

#[test]
fn old_filter_translation_table_and_limits() {
    let f = fixture();
    let n = &f.names;

    for (old, new) in [
        ("cap(C3)", "cap_of(C4)"),
        ("cap(3)", "cap_of(C4)"),
        ("shell(C3, 1)", "layer(C4, L1)"),
        ("shell(C3, 15)", "layer(C4, L15)"),
        ("shell(C3, 16)", "none"),
        ("shell(C3, 30)", "none"),
        ("home(C013)", "home_cell(C14)"),
        ("home_has(C013)", "home_cell(C14)"),
        ("current(C013)", "cell(C14)"),
        ("current_has(C013)", "cell(C14)"),
        ("color(C3)", "home_cell(C3)"),
        ("color_wrong", "cell_wrong"),
        ("cell(C013)", "cell(C13)"),
        ("adjacent(C013)", "adjacent(C13)"),
        ("layer(C013, L01)", "layer(C13, L1)"),
        ("home_layer(C013, L01)", "home_layer(C13, L1)"),
        ("orbit = O30", "O30"),
        ("orbit != O30", "!O30"),
        ("orbit < O02", "(rank = 0 | O00 | O01)"),
        ("orbit >= O02", "!(rank = 0 | O00 | O01)"),
        ("O35", "none"),
        ("piece(P177120)", "none"),
        ("position(P177120)", "none"),
        ("piece(P1000)", "O30.C3.bad"),
        ("position(P1000)", "@O30.C3.bad"),
        ("everything", "all"),
        ("nothing", "none"),
        ("preview_support", "preview"),
        ("set(name)", "set(\"name\")"),
    ] {
        let translated = n.translate_filter(old).unwrap_or_else(|e| panic!("old `{old}` failed: {e}"));
        assert_eq!(translated.text(), new, "old `{old}`");
        let reparsed = n.read_filter(translated.text(), None).expect("translated filter is valid 1.0");
        assert_eq!(reparsed, translated);
    }

    // 1.0-only words are refused by the 0.4 translator
    assert_eq!(n.translate_filter("cap_of(C3)"), Err(OldFilterRefusal::NotOld));
    assert_eq!(n.translate_filter("cell_wrong"), Err(OldFilterRefusal::NotOld));
    assert_eq!(n.translate_filter("shell(C3, 31)"), Err(OldFilterRefusal::NotOld));

    // Translated text exceeding 2,048 chars -> TooLong (each `orbit<O17` is 9 chars and expands to >100 chars)
    let long_old = vec!["orbit<O17"; 25].join("|");
    assert!(long_old.len() <= MAX_FILTER_CHARS);
    assert_eq!(n.translate_filter(&long_old), Err(OldFilterRefusal::TooLong));

    // Translated nesting exceeding 40 -> TooDeep (39 `!` around `orbit >= O02` which adds `!` and `(...)`)
    let deep_old = format!("{}orbit >= O02", "!".repeat(39));
    assert_eq!(n.translate_filter(&deep_old), Err(OldFilterRefusal::TooDeep));

    // Rule list is all-or-nothing
    assert_eq!(n.translate_rules(&["cap(C3)", &long_old]), Err((1, OldFilterRefusal::TooLong)));
    assert_eq!(n.translate_rules(&["cap(C3)", "color_wrong"]).unwrap().len(), 2);
}

#[test]
fn full_sweep_all_objects_unique_and_round_trip_through_every_cell() {
    let f = fixture();
    let n = &f.names;
    let model = &f.exact.model;

    // 1. All 600 cells
    let mut cell_displays = HashSet::with_capacity(POLES);
    for cell in 0..POLES {
        let disp = n.display(Object::Cell(cell)).expect("cell display");
        assert!(cell_displays.insert(disp));
        let typed = n.typed(Object::Cell(cell)).expect("cell typed");
        assert_eq!(read_cell(&typed), Ok(cell));
        assert_eq!(n.find(&typed, None), Ok(Object::Cell(cell)));
        assert_eq!(n.copy(Object::Cell(cell), CopyForm::Typed).as_deref(), Some(typed.as_str()));
        assert_eq!(n.copy(Object::Cell(cell), CopyForm::Canonical).as_deref(), Some(typed.as_str()));
    }

    // 2. All 35 orbits
    let mut orbit_displays = HashSet::with_capacity(ORBITS);
    for orbit in 0..ORBITS {
        let disp = n.display(Object::Orbit(orbit)).expect("orbit display");
        assert!(orbit_displays.insert(disp));
        let typed = n.typed(Object::Orbit(orbit)).expect("orbit typed");
        assert_eq!(read_orbit(&typed), Ok(orbit));
        assert_eq!(n.find(&typed, None), Ok(Object::Orbit(orbit)));
    }

    // Build cell-region letters table from cell C1 (slots 0..CELL_SLOTS) so we can construct the name
    // through EVERY hosting cell of every position and verify round-tripping through every cell!
    let mut region_letters: Vec<(Option<usize>, String)> = Vec::with_capacity(CELL_SLOTS);
    for region in 0..CELL_SLOTS {
        let pos = model.slot_piece[region] as usize;
        let orbit = usize::try_from(model.orbit_id[pos]).ok();
        let name = n.short(Object::Piece(pos)).unwrap();
        // pos is hosted on C1 (lowest cell!), so short name is "C1.<letters>"
        let letters = name.strip_prefix("C1.").expect("C1 is lowest cell").to_owned();
        region_letters.push((orbit, letters));
    }

    // 3. All 177,120 pieces and positions: unique, round-trip via full, short, and address
    let mut piece_names = HashSet::with_capacity(NP);
    let mut pos_names = HashSet::with_capacity(NP);
    for id in 0..NP {
        let orbit = usize::try_from(model.orbit_id[id]).ok();
        let p_full = n.typed(Object::Piece(id)).unwrap();
        let p_short = n.short(Object::Piece(id)).unwrap();
        assert!(piece_names.insert(p_full.clone()), "duplicate piece name {p_full}");
        assert_eq!(n.read_piece(&p_full, None), Ok(id));
        assert_eq!(n.read_piece(&p_short, orbit), Ok(id));
        let p_addr = n.copy(Object::Piece(id), CopyForm::Typed).unwrap();
        assert_eq!(n.read_piece(&p_addr, None), Ok(id));
        assert_eq!(n.read_address(&p_addr), Ok(Object::Piece(id)));

        let at_full = n.typed(Object::Position(id)).unwrap();
        let at_short = n.short(Object::Position(id)).unwrap();
        assert!(pos_names.insert(at_full.clone()), "duplicate position name {at_full}");
        assert_eq!(n.read_position(&at_full, None), Ok(id));
        assert_eq!(n.read_position(&at_short, orbit), Ok(id));
        let at_addr = n.copy(Object::Position(id), CopyForm::Typed).unwrap();
        assert_eq!(n.read_position(&at_addr, None), Ok(id));
        assert_eq!(n.read_address(&at_addr), Ok(Object::Position(id)));
    }

    // 4. All 259,800 sticker slots: unique, round-trip, AND read back the position/piece through EVERY cell!
    let mut slot_names = HashSet::with_capacity(NS);
    for slot in 0..NS {
        let cell = slot / CELL_SLOTS;
        let region = slot % CELL_SLOTS;
        let pos = model.slot_piece[slot] as usize;
        let (orbit, ref letters) = region_letters[region];

        // Read back the piece and position through THIS cell (not just the lowest cell!)
        let via_cell = match orbit {
            Some(o) => format!("O{o:02}.C{}.{letters}", cell + 1),
            None => format!("C{}.0", cell + 1),
        };
        assert_eq!(n.read_piece(&via_cell, None), Ok(pos), "piece {pos} via slot {slot} ({via_cell})");
        assert_eq!(n.read_position(&format!("@{via_cell}"), None), Ok(pos), "pos {pos} via slot {slot}");

        // Slot name itself is unique and round-trips
        let s_full = n.typed(Object::Slot(slot)).unwrap();
        assert!(slot_names.insert(s_full.clone()), "duplicate slot name {s_full}");
        assert_eq!(n.find(&s_full, None), Ok(Object::Slot(slot)));
        assert_eq!(n.read_slot(&s_full, None), Ok(slot));
        let s_addr = n.copy(Object::Slot(slot), CopyForm::Typed).unwrap();
        assert_eq!(n.read_address(&s_addr), Ok(Object::Slot(slot)));
        assert_eq!(n.read_slot(&s_addr, None), Ok(slot));
        // Also via this cell's name with `:C<cell+1>`
        let s_via_cell = format!("@{via_cell}:C{}", cell + 1);
        assert_eq!(n.find(&s_via_cell, None), Ok(Object::Slot(slot)));
        assert_eq!(n.read_slot(&s_via_cell, None), Ok(slot));
    }
}

#[test]
fn read_slot_and_orbit_patterns_and_equal_corners() {
    let f = fixture();
    let n = &f.names;
    let m = n.model_id();

    // read_slot accepted forms
    assert_eq!(n.read_slot("@O30.C3.bad:C20", None), Ok(8577));
    assert_eq!(n.read_slot("@C3.bad:C20", Some(30)), Ok(8577));
    assert_eq!(n.read_slot("@C20.cad:C20", Some(30)), Ok(8577));
    assert_eq!(n.read_slot("@C14.0:C14", None), Ok(5629));
    let slot_addr = format!("Magic600.Slot|corner-letters-v1|{m}|@O30.C3.bad:C20");
    assert_eq!(n.read_slot(&slot_addr, None), Ok(8577));

    // read_slot refusals
    assert_eq!(n.read_slot("O30.C3.bad", None), Err(Refusal::WrongKind { wanted: Kind::Slot, found: Kind::Piece }));
    assert_eq!(n.read_slot("@O30.C3.bad", None), Err(Refusal::WrongKind { wanted: Kind::Slot, found: Kind::Position }));
    assert_eq!(n.read_slot("O30.C3.bad:C20", None), Err(Refusal::Sticker));
    assert_eq!(n.read_slot("@O30.C3.bad:C4", None), Err(Refusal::NotOnCell(3)));
    assert_eq!(n.read_slot("@C3.bad:C20", None), Err(Refusal::NoWorkingOrbit));
    assert_eq!(n.read_slot("C3", None), Err(Refusal::CellAlone));
    let pos_addr = format!("Magic600.Position|corner-letters-v1|{m}|@O30.C3.bad");
    assert_eq!(n.read_slot(&pos_addr, None), Err(Refusal::WrongKind { wanted: Kind::Slot, found: Kind::Position }));

    // Orbit letter lengths match notation-names.md §2 table across all 35 orbits.
    let one_letter = [2, 15, 29, 33, 34];
    let two_equal = [1, 6];
    let two_ordered = [7, 10, 17, 21, 24, 28, 31];
    let three_equal = [0];
    let three_pair = [3, 8, 11, 22, 25, 32];
    let three_distinct = [4, 5, 9, 12, 13, 14, 16, 18, 19, 20, 23, 26, 27, 30];
    assert_eq!(
        one_letter.len() + two_equal.len() + two_ordered.len() + three_equal.len() + three_pair.len() + three_distinct.len(),
        ORBITS
    );

    let model = &f.exact.model;
    for orbit in 0..ORBITS {
        let rep = (0..CELL_SLOTS)
            .map(|r| model.slot_piece[r] as usize)
            .find(|&p| model.orbit_id[p] as usize == orbit)
            .unwrap();
        let short = n.short(Object::Piece(rep)).unwrap();
        let letters = short.strip_prefix("C1.").unwrap();
        let expected_len = if one_letter.contains(&orbit) {
            1
        } else if two_equal.contains(&orbit) || two_ordered.contains(&orbit) {
            2
        } else {
            3
        };
        assert_eq!(letters.len(), expected_len, "orbit O{orbit:02} letters `{letters}`");

        // Equally near corners accept reversed order and canonicalize alphabetically.
        if two_equal.contains(&orbit) || three_equal.contains(&orbit) {
            let rev: String = letters.chars().rev().collect();
            let typed = format!("O{orbit:02}.C1.{rev}");
            assert_eq!(n.read_piece(&typed, None), Ok(rep), "equal-corner reversal for O{orbit:02}");
        }
    }
}

#[test]
fn all_1200_generators_agree_with_corner_letters_in_all_600_cells() {
    let f = fixture();
    let n = &f.names;
    let model = &f.exact.model;
    let k = &f.kernel;

    // Extract region letters from C1.
    let mut region_letters: Vec<(Option<usize>, String)> = Vec::with_capacity(CELL_SLOTS);
    for region in 0..CELL_SLOTS {
        let pos = model.slot_piece[region] as usize;
        let orbit = usize::try_from(model.orbit_id[pos]).ok();
        let name = n.short(Object::Piece(pos)).unwrap();
        let letters = name.strip_prefix("C1.").unwrap().to_owned();
        region_letters.push((orbit, letters));
    }

    // Half-turn acts on corners as (ad)(bc), third-turn as (acb) (notation-names.md §6, notation.md §3.3).
    let map_half = |c: char| match c {
        'a' => 'd',
        'd' => 'a',
        'b' => 'c',
        'c' => 'b',
        _ => c,
    };
    let map_third = |c: char| match c {
        'a' => 'c',
        'c' => 'b',
        'b' => 'a',
        'd' => 'd',
        _ => c,
    };

    // Check all 1,200 generators (2 per cell: odd = half-turn, even = third-turn).
    for gen in 1..=1200 {
        let cell = (gen - 1) / 2;
        let is_half = gen % 2 == 1;
        let eff = k.effect(&k.word(&[gen as i64]).unwrap()).unwrap();
        let src = eff.source();
        let dst = eff.destination();

        let base = cell * CELL_SLOTS;
        for region in 0..CELL_SLOTS {
            let slot = (base + region) as i32;
            let moved_slot = match src.binary_search(&slot) {
                Ok(idx) => dst[idx] as usize,
                Err(_) => slot as usize,
            };
            let moved_pos = model.slot_piece[moved_slot] as usize;
            let (orbit, ref letters) = region_letters[region];
            let expected_pos = match orbit {
                None => model.slot_piece[base + region] as usize, // centre stays fixed
                Some(o) => {
                    let mapped: String = letters.chars().map(|c| if is_half { map_half(c) } else { map_third(c) }).collect();
                    let typed = format!("@O{o:02}.C{}.{mapped}", cell + 1);
                    n.read_position(&typed, None)
                        .unwrap_or_else(|e| panic!("gen {gen} cell {} region {region} `{typed}` failed: {e}", cell + 1))
                }
            };
            assert_eq!(moved_pos, expected_pos, "gen {gen} disagreed at cell {} region {region}", cell + 1);
        }
    }
}

#[test]
fn filter_evaluation_state_predicates_and_refusals() {
    let f = fixture();
    let n = &f.names;
    let solved = f.kernel.solved();

    let mut sets = BTreeMap::new();
    sets.insert("pieces".to_owned(), Members::Pieces(vec![1000]));
    sets.insert("places".to_owned(), Members::Positions(vec![1000, 894]));

    // After C3(acb), piece 1000 is at position 894
    let after = match f.kernel.derive(&solved, &f.kernel.word(&[6]).unwrap(), &c600_kernel::ProtectedSet::none()).unwrap() {
        c600_kernel::Derivation::Derived(d) => d.state,
        c600_kernel::Derivation::Refused(_) => panic!(),
    };
    // O30's real fixed buffers from the retained execution tree (notation.md §3.7: @C3.cba = 1133, @C573.bca = 170094).
    assert_eq!(n.read_position("@O30.C3.cba", None), Ok(1133));
    assert_eq!(n.read_position("@O30.C573.bca", None), Ok(170094));
    let orbit_30 = places_of_orbit_30();
    let sit = Situation {
        state: &after,
        working: Some(30),
        selected: Some(1000),
        protected: &orbit_30,
        preview: &[894],
        sets: &sets,
    };

    let eval = |expr: &str| n.choose(&n.read_filter(expr, Some(30)).unwrap(), &sit).unwrap();
    assert_eq!(count_chosen(&eval("all")), NP);
    assert_eq!(count_chosen(&eval("none")), 0);
    assert_eq!(count_chosen(&eval("active")), 7200);
    assert_eq!(count_chosen(&eval("protected")), 7200);
    let buf = eval("buffer");
    assert_eq!(count_chosen(&buf), 2);
    assert!(buf[1133] && buf[170094] && !buf[1000]);
    assert_eq!(count_chosen(&eval("buffer & @O30.C3.bad")), 0);
    assert_eq!(count_chosen(&eval("preview")), 1);
    assert!(eval("preview")[894]);
    assert_eq!(count_chosen(&eval("selected")), 1);
    assert!(eval("selected")[894]);
    assert_eq!(count_chosen(&eval("set(\"pieces\")")), 1);
    assert!(eval("set(\"pieces\")")[894]);
    assert_eq!(count_chosen(&eval("set(\"places\")")), 2);
    assert_eq!(count_chosen(&eval("O30 & position_correct")), 7008);
    assert_eq!(count_chosen(&eval("O30 & position_wrong")), 192);
    assert_eq!(count_chosen(&eval("O30 & orientation_wrong")), 0);
    assert_eq!(count_chosen(&eval("O30 & unsolved")), 192);
    assert_eq!(count_chosen(&eval("adjacent(C3)")), count_chosen(&eval("layer(C3, L1)")));
    assert_eq!(count_chosen(&eval("cell(C3) & cell(C593)")), 0);
    assert_eq!(count_chosen(&eval("cap_of(C3)")), 3097);
    assert_eq!(count_chosen(&eval("O30 & cap_of(C3)")), 192);

    // Equivalence of translated 0.4 filters in the turned state
    for (old, new) in [
        ("cap(C2)", "cap_of(C3)"),
        ("shell(C2, 1)", "layer(C3, L1)"),
        ("home(C002)", "home_cell(C3)"),
        ("current(C002)", "cell(C3)"),
        ("color_wrong", "cell_wrong"),
        ("piece(P1000)", "O30.C3.bad"),
        ("orbit < O02", "(rank = 0 | O00 | O01)"),
        ("orbit >= O02", "!(rank = 0 | O00 | O01)"),
    ] {
        let f_old = n.translate_filter(old).unwrap();
        let f_new = n.read_filter(new, Some(30)).unwrap();
        assert_eq!(n.choose(&f_old, &sit).unwrap(), n.choose(&f_new, &sit).unwrap(), "0.4 `{old}` vs 1.0 `{new}`");
    }
    // Centres are rank = 0, so `orbit < O00` chooses the 600 centres and `orbit >= O00` chooses the rest.
    let f_centres = n.translate_filter("orbit < O00").unwrap();
    assert_eq!(f_centres.text(), "rank = 0");
    assert_eq!(count_chosen(&n.choose(&f_centres, &sit).unwrap()), 600);
    let f_moving = n.translate_filter("orbit >= O00").unwrap();
    assert_eq!(count_chosen(&n.choose(&f_moving, &sit).unwrap()), NP - 600);

    // Orientation-wrong piece (piece 1 = O00.C1.acd has slots 1 and 5630; swap its own two stickers)
    let mut twisted_labels = solved.labels().to_vec();
    twisted_labels.swap(1, 5630);
    let twisted_state = f.kernel.state_from_labels(twisted_labels).unwrap();
    let twisted_sit = Situation {
        state: &twisted_state,
        working: None,
        selected: None,
        protected: &[],
        preview: &[],
        sets: &sets,
    };
    let ori = n.choose(&n.read_filter("orientation_wrong", None).unwrap(), &twisted_sit).unwrap();
    assert_eq!(count_chosen(&ori), 1);
    assert!(ori[1]);
    assert!(n.choose(&n.read_filter("position_correct", None).unwrap(), &twisted_sit).unwrap()[1]);
    assert!(!n.choose(&n.read_filter("solved", None).unwrap(), &twisted_sit).unwrap()[1]);
    assert!(n.choose(&n.read_filter("cell_wrong", None).unwrap(), &twisted_sit).unwrap()[1]);

    // Filter expansion pushing written form past MAX_FILTER_CHARS -> TooLong
    let short_many = vec!["C3.bad"; 220].join("|");
    assert!(short_many.chars().count() <= MAX_FILTER_CHARS);
    assert_eq!(n.read_filter(&short_many, Some(30)), Err(FilterRefusal::TooLong));

    // Filter set_names extraction
    let flt = n.read_filter("set(\"b\") | set(\"a\") | set(\"b\")", None).unwrap();
    assert_eq!(flt.set_names(), vec!["a", "b"]);

    // Choice refusals
    let empty_sets = BTreeMap::new();
    let no_work = Situation { state: &solved, working: None, selected: None, protected: &[], preview: &[], sets: &empty_sets };
    assert_eq!(n.choose(&n.read_filter("active", None).unwrap(), &no_work), Err(ChoiceRefusal::NoWorkingOrbit));
    assert_eq!(n.choose(&n.read_filter("buffer", None).unwrap(), &no_work), Err(ChoiceRefusal::NoWorkingOrbit));
    assert_eq!(
        n.choose(&n.read_filter("set(\"missing\")", None).unwrap(), &no_work),
        Err(ChoiceRefusal::NoSuchSet("missing".to_owned()))
    );
    let bad_sel = Situation { state: &solved, working: None, selected: Some(NP), protected: &[], preview: &[], sets: &empty_sets };
    assert_eq!(n.choose(&n.read_filter("selected", None).unwrap(), &bad_sel), Err(ChoiceRefusal::OutOfRange));

    // Split piece refusal on a tampered Snapshot
    let mut bad_labels = solved.labels().to_vec();
    bad_labels.swap(0, 1); // swaps two stickers of different orbits/pieces
    let split_state = f.kernel.state_from_labels(bad_labels).unwrap();
    let split_sit = Situation { state: &split_state, working: None, selected: None, protected: &[], preview: &[], sets: &empty_sets };
    assert_eq!(n.choose(&n.read_filter("all", None).unwrap(), &split_sit), Err(ChoiceRefusal::SplitPiece));
}

#[test]
fn bounded_inputs_no_panics_and_defect_checks() {
    let f = fixture();
    let n = &f.names;

    // Length bounds
    let over_name = "C".repeat(MAX_NAME_BYTES + 1);
    assert_eq!(read_cell(&over_name), Err(Refusal::TooLong));
    assert_eq!(read_orbit(&over_name), Err(Refusal::TooLong));
    assert_eq!(n.read_piece(&over_name, Some(30)), Err(Refusal::TooLong));
    assert_eq!(n.read_position(&over_name, Some(30)), Err(Refusal::TooLong));
    assert_eq!(n.find(&over_name, Some(30)), Err(Refusal::TooLong));
    assert_eq!(n.read_address(&over_name), Err(Refusal::TooLong));

    let over_filter = "O30 | ".repeat(MAX_FILTER_CHARS / 5);
    assert_eq!(n.read_filter(&over_filter, Some(30)), Err(FilterRefusal::TooLong));

    // Nesting limit: 39 `!` accepted (depth 40), 40 `!` refused (depth 41)
    let depth_40 = format!("{}O30", "!".repeat(MAX_FILTER_LEVELS - 1));
    assert!(n.read_filter(&depth_40, None).is_ok());
    let depth_41 = format!("{}O30", "!".repeat(MAX_FILTER_LEVELS));
    assert_eq!(n.read_filter(&depth_41, None), Err(FilterRefusal::TooDeep));

    // Empty and adversarial inputs never panic
    for junk in [
        "",
        "   \t  ",
        "\0",
        "\n",
        "@",
        "@@@",
        "|||",
        "Magic600.Piece|a|b|c|d",
        "Magic600.Foo|corner-letters-v1|0|O30.C3.bad",
        "C9999999999999999999999999999999",
        "O9999999999999999999999999999999",
        "O30.C3.abcd",
        "O30.C3.aaaa",
        "set(\"unclosed",
        "set(\"bad\\x\")",
        "set(\"line\nbreak\")",
        "stickers = 9999999999999999999999999999999999999999",
        "rank >= 0",
        "(((())))",
        "🦀",
    ] {
        let _ = read_cell(junk);
        let _ = read_orbit(junk);
        let _ = n.read_piece(junk, Some(30));
        let _ = n.read_position(junk, Some(30));
        let _ = n.find(junk, Some(30));
        let _ = n.read_address(junk);
        let _ = n.read_filter(junk, Some(30));
        let _ = n.translate_filter(junk);
    }

    // Address kind mismatch
    let bad_kind_addr = format!("Magic600.Piece|corner-letters-v1|{}|@O30.C3.bad", n.model_id());
    assert_eq!(
        n.read_address(&bad_kind_addr),
        Err(Refusal::AddressDisagrees { says: Kind::Piece, name: Kind::Position })
    );
}

#[test]
fn defect_many_spaces_before_unreadable_token() {
    let f = fixture();
    // Defect 1: many spaces before an unreadable token must still name that token, not empty string.
    assert_eq!(
        f.names.read_filter("stickers =          2or O30", Some(30)),
        Err(FilterRefusal::CannotRead("2or O30".to_owned()))
    );
}

#[test]
fn defect_non_comparison_after_counted_word_at_end() {
    let f = fixture();
    // Defect 2: non-comparison token after `rank` at end of input must be NotAComparison, not StopsEarly.
    assert_eq!(f.names.read_filter("rank foo", Some(30)), Err(FilterRefusal::NotAComparison));
    // Missing comparison at end of input is still StopsEarly.
    assert_eq!(f.names.read_filter("rank", Some(30)), Err(FilterRefusal::StopsEarly));
    assert_eq!(f.names.read_filter("rank =", Some(30)), Err(FilterRefusal::StopsEarly));
}

#[test]
fn n1_02_buffer_refuses_out_of_range_orbit() {
    let f = fixture();
    let solved = f.kernel.solved();
    let sets = BTreeMap::new();
    let bad_orbit = Situation {
        state: &solved,
        working: Some(ORBITS),
        selected: None,
        protected: &[],
        preview: &[],
        sets: &sets,
    };
    let flt_active = f.names.read_filter("active", None).unwrap();
    let flt_buffer = f.names.read_filter("buffer", None).unwrap();
    assert_eq!(f.names.choose(&flt_active, &bad_orbit).err(), Some(ChoiceRefusal::OutOfRange));
    assert_eq!(f.names.choose(&flt_buffer, &bad_orbit).err(), Some(ChoiceRefusal::OutOfRange));
}

#[test]
fn n1_03_old_shell_depths_16_to_30_hint_selects_nothing() {
    let f = fixture();
    for depth in 16..=30 {
        let input = format!("shell(C3, {depth})");
        let err = f.names.read_filter(&input, Some(30)).expect_err(&format!("{input} must be refused"));
        let msg = err.to_string();
        assert!(msg.contains("selects nothing") && msg.contains("none"), "unexpected hint for {input}: {msg}");
        assert!(!msg.contains("layer("), "hint for {input} must not recommend layer: {msg}");
        assert_eq!(f.names.translate_filter(&input).unwrap().text(), "none");
    }
    // Depths 0 to 15 still give the layer hint (and notation.md §4.5 text).
    for depth in [0usize, 1, 15] {
        let input = format!("shell(C3, {depth})");
        let err = f.names.read_filter(&input, Some(30)).expect_err(&format!("{input} must be refused"));
        assert_eq!(err.to_string(), "old word that counts from 0: old shell(C3, d) is layer(C4, Ld)");
    }
}

/// Independent helper: exact corner vectors V_a, V_b, V_c, V_d of cell C1 from the retained model alone.
fn independent_c1_corners(exact: &Context) -> [Vec4; 4] {
    let model = &exact.model;
    let mut vertices: Vec<Vec<u16>> = (0..CELL_SLOTS)
        .map(|r| model.slot_piece[r] as usize)
        .filter(|&p| model.orbit_id[p] == 34)
        .map(|p| {
            let mut h = model.hosts(p).to_vec();
            h.sort_unstable();
            h
        })
        .collect();
    assert_eq!(vertices.len(), 4);
    let (half, third) = (&model.rotperms[0], &model.rotperms[1]);
    let img = |perm: &[u16], idx: usize| -> usize {
        let mut mapped: Vec<u16> = vertices[idx].iter().map(|&c| perm[usize::from(c)]).collect();
        mapped.sort_unstable();
        vertices.iter().position(|v| *v == mapped).expect("vertex image in C1")
    };
    let d = (0..4).find(|&i| img(third, i) == i).expect("fixed corner d");
    let a = img(half, d);
    let c = img(third, a);
    let b = img(third, c);
    assert_eq!(img(third, b), a);
    assert_eq!(img(half, b), c);
    let corners = [a, b, c, d].map(|i| {
        std::array::from_fn(|k| {
            vertices[i].iter().fold(Q5::zero(), |sum, &cell| sum.add(&model.poles[usize::from(cell)][k]))
        })
    });
    // All four corners lie at the exact same radius from the origin.
    let r2 = dot(&corners[0], &corners[0]);
    for v in &corners[1..] {
        assert_eq!(dot(v, v), r2);
    }
    vertices.clear();
    corners
}

#[test]
fn n1_01_old_04_address_reader_sweeps_every_orbit_and_refusals() {
    let f = fixture();
    let n = &f.names;
    let m = n.model_id();

    // Fixture produced by running `work/experiments/magic600-04/mathematical_names.py`.
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join("old_addresses_04.json");
    let bytes = fs::read(&path).expect("read old_addresses_04.json");
    let json = c600_kernel::json::parse(&bytes).expect("parse old_addresses_04.json");
    assert_eq!(json.get("naming_version").and_then(|v| v.as_str()), Some(OLD_EDITION));
    assert_eq!(json.get("model_id").and_then(|v| v.as_str()), Some(m));

    let entries = json.get("entries").and_then(|v| v.as_array()).expect("entries array");
    let mut seen_orbits = BTreeSet::new();
    for entry in entries {
        let kind = entry.get("kind").and_then(|v| v.as_str()).unwrap();
        let id = entry.get("id").and_then(|v| v.as_i64()).unwrap() as usize;
        let orbit = entry.get("orbit").and_then(|v| v.as_i64()).unwrap();
        let addr = entry.get("address").and_then(|v| v.as_str()).unwrap();
        let expected = match kind {
            "Piece" => Object::Piece(id),
            "Position" => Object::Position(id),
            "Slot" => Object::Slot(id),
            other => panic!("unexpected kind {other}"),
        };
        assert_eq!(n.read_old_address(addr), Ok(expected), "0.4 address failed: {addr}");
        seen_orbits.insert(orbit);
    }
    // Every orbit is swept: -1 (fixed centres) and 0..34 (all 35 moving orbits).
    let expected_orbits: BTreeSet<i64> = (-1..ORBITS as i64).collect();
    assert_eq!(seen_orbits, expected_orbits);

    // Exact failing case from FINDINGS2.md: position 1000.
    let pos1000 = format!(
        "Magic600.Position|incidence-address-v1|{m}|⟨φ³,0,−(φ−1),−φ⟩ / 2S·16C·1 / u1: T⁻¹ H T"
    );
    assert_eq!(n.read_old_address(&pos1000), Ok(Object::Position(1000)));
    // ASCII T^-1 spelling accepted by mathematical_names.py._parse_address also resolves.
    let pos1000_ascii_word = pos1000.replace("T⁻¹", "T^-1");
    assert_eq!(n.read_old_address(&pos1000_ascii_word), Ok(Object::Position(1000)));
    // Leading/trailing spaces and tabs are dropped.
    assert_eq!(n.read_old_address(&format!(" \t{pos1000} ")), Ok(Object::Position(1000)));

    // The modern reader refuses a genuine 0.4 address by its edition, whatever its payload holds.
    assert_eq!(n.read_address(&pos1000), Err(Refusal::OtherEdition("incidence-address-v1".to_owned())));
    assert_eq!(
        n.read_address(&format!("Magic600.Position|incidence-address-v1|{m}|@O30.C3.bad")),
        Err(Refusal::OtherEdition("incidence-address-v1".to_owned()))
    );

    // Refusals: wrong model digest, wrong witness, another edition, bad header, bounds.
    let other_m = "0".repeat(64);
    assert_eq!(
        n.read_old_address(&pos1000.replace(m, &other_m)),
        Err(OldAddressRefusal::OtherModel)
    );
    assert_eq!(
        n.read_old_address(&n.copy(Object::Position(1000), CopyForm::Typed).unwrap()),
        Err(OldAddressRefusal::OtherEdition("corner-letters-v1".to_owned()))
    );
    assert_eq!(
        n.read_old_address(&pos1000.replace("incidence-address-v1", "incidence-address-v2")),
        Err(OldAddressRefusal::OtherEdition("incidence-address-v2".to_owned()))
    );
    assert_eq!(
        n.read_old_address(&pos1000.replace("Magic600.Position", "Magic600.Cell")),
        Err(OldAddressRefusal::AddressKind)
    );
    assert_eq!(
        n.read_old_address("Magic600.Position|incidence-address-v1|only-three"),
        Err(OldAddressRefusal::AddressParts)
    );
    assert_eq!(
        n.read_old_address(&format!("Magic600.Position|incidence-address-v1|{m}|⟨φ³,0,−(φ−1),−φ⟩ / 2S·16C·1")),
        Err(OldAddressRefusal::WitnessParts)
    );
    assert_eq!(
        n.read_old_address(&pos1000.replace("⟨φ³,0,−(φ−1),−φ⟩", "⟨0,0,0,0⟩")),
        Err(OldAddressRefusal::UnknownPole)
    );
    assert_eq!(
        n.read_old_address(&pos1000.replace("2S·16C·1", "2S·16C·C2")),
        Err(OldAddressRefusal::UnknownWitness)
    );
    assert_eq!(
        n.read_old_address(&pos1000.replace("u1: T⁻¹ H T", "u2: T⁻¹ H T")),
        Err(OldAddressRefusal::UnknownWitness)
    );
    assert_eq!(
        n.read_old_address(&pos1000.replace("u1: T⁻¹ H T", "T⁻¹ H T")),
        Err(OldAddressRefusal::UnknownWitness)
    );
    assert_eq!(
        n.read_old_address(&pos1000.replace("u1: T⁻¹ H T", "u1: H H")),
        Err(OldAddressRefusal::UnknownWitness)
    );
    assert_eq!(n.read_old_address(""), Err(OldAddressRefusal::Empty));
    assert_eq!(n.read_old_address(&"a".repeat(MAX_NAME_BYTES + 1)), Err(OldAddressRefusal::TooLong));
    assert_eq!(n.read_old_address(&format!("{pos1000}\n")), Err(OldAddressRefusal::ControlChar));
}

#[test]
fn n1_04_menu_items_and_3600_products_match_wj_ia_fixture() {
    let f = fixture();
    let fixture_path =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..").join("research/jumbling/fixtures/wj-I_a.json");
    let bytes = fs::read(&fixture_path).expect("read wj-I_a.json");
    let root = c600_kernel::json::parse(&bytes).expect("parse wj-I_a.json");
    let menu_val = root.get("menu").expect("menu field in wj-I_a.json");
    let menu = Menu::from_record(&f.exact, menu_val).expect("load menu I_a from wj-I_a.json");
    assert_eq!(menu.identity, I_A_MENU_IDENTITY);
    assert_eq!(menu.order, I_A_ORDER_DIGEST);
    assert_eq!(menu.items.len(), 60);

    let mats: Vec<&Mat4> = menu.items.iter().map(|(_, m)| m).collect();
    let mat_index: HashMap<Mat4, usize> = mats.iter().enumerate().map(|(i, m)| ((*m).clone(), i)).collect();

    // 1. Exact rotation angle for every item from cos(theta) = (tr(M) - 2)/2 in Q(sqrt5).
    let expected_angles: Vec<u16> = mats
        .iter()
        .map(|m| {
            let trace = (0..4).fold(Q5::zero(), |s, i| s.add(&m[i][i]));
            let cos = trace.sub(&Q5::int(2)).mul(&Q5::of(1, 0, 2));
            if cos == Q5::int(1) {
                0
            } else if cos == Q5::of(-1, 1, 4) {
                72
            } else if cos == Q5::of(-1, 0, 2) {
                120
            } else if cos == Q5::of(-1, -1, 4) {
                144
            } else if cos == Q5::int(-1) {
                180
            } else {
                panic!("unexpected cosine in I_a: {cos:?}");
            }
        })
        .collect();

    // 2. Identify the five conjugate A_4 subgroups [H_0, H_a, H_b, H_c, H_d] purely from matrices and C1 corners.
    let h0: Vec<usize> = (0..60)
        .filter(|&i| f.exact.kplus.index_of_matrix(mats[i], &f.exact.model).is_some())
        .collect();
    assert_eq!(h0.len(), 12);

    let conj = |g: &Mat4, sub: &[usize]| -> Vec<usize> {
        let gt = transpose(g);
        let mut out: Vec<usize> = sub.iter().map(|&h| mat_index[&matmul(&matmul(g, mats[h]), &gt)]).collect();
        out.sort_unstable();
        out
    };
    let mut all_subs: BTreeSet<Vec<usize>> = BTreeSet::new();
    for g in &mats {
        all_subs.insert(conj(g, &h0));
    }
    assert_eq!(all_subs.len(), 5);

    let corners = independent_c1_corners(&f.exact);
    let mut subgroups: Vec<Vec<usize>> = Vec::with_capacity(5);
    subgroups.push(h0.clone());
    for corner in &corners {
        let third_turns: Vec<usize> = h0
            .iter()
            .copied()
            .filter(|&h| expected_angles[h] == 120 && &matvec(mats[h], corner) == corner)
            .collect();
        assert_eq!(third_turns.len(), 2);
        let matched: Vec<Vec<usize>> = all_subs
            .iter()
            .filter(|sub| *sub != &h0 && third_turns.iter().all(|t| sub.binary_search(t).is_ok()))
            .cloned()
            .collect();
        assert_eq!(matched.len(), 1);
        subgroups.push(matched.into_iter().next().unwrap());
    }
    assert_eq!(subgroups.iter().collect::<BTreeSet<_>>().len(), 5);

    const MARKS: [char; 5] = ['0', 'a', 'b', 'c', 'd'];
    let format_cycles = |perm: [usize; 5]| -> String {
        let (mut text, mut seen) = (String::new(), [false; 5]);
        for start in 0..5 {
            if seen[start] || perm[start] == start {
                continue;
            }
            text.push('(');
            let mut m = start;
            while !seen[m] {
                seen[m] = true;
                text.push(MARKS[m]);
                m = perm[m];
            }
            text.push(')');
        }
        text
    };

    let expected_cycles: Vec<String> = mats
        .iter()
        .map(|g| {
            let perm: [usize; 5] = std::array::from_fn(|k| {
                let image = conj(g, &subgroups[k]);
                subgroups.iter().position(|s| *s == image).expect("conjugate in the 5 A_4 subgroups")
            });
            format_cycles(perm)
        })
        .collect();

    // Compare all 60 items by number, cycles and angle against wj-I_a.json.
    for item in 0..60 {
        let one = menu_turns(I_A_MENU_IDENTITY, I_A_ORDER_DIGEST, &[(0, item)]).unwrap();
        assert_eq!(one.len(), 1);
        assert_eq!(one[0].cycles(), expected_cycles[item], "item {item} cycles disagree with wj-I_a.json");
        assert_eq!(one[0].angle(), expected_angles[item], "item {item} angle disagrees with wj-I_a.json");
    }

    // Compare all 3,600 ordered products (a then b -> matrix M_b * M_a) with wj-I_a.json matrices.
    for a in 0..60 {
        for b in 0..60 {
            let prod = matmul(mats[b], mats[a]);
            let c = mat_index[&prod];
            let pair = menu_turns(I_A_MENU_IDENTITY, I_A_ORDER_DIGEST, &[(0, a), (0, b)]).unwrap();
            assert_eq!(pair.len(), 1);
            assert_eq!(
                pair[0].cycles(),
                expected_cycles[c],
                "product ({a}, {b}) -> item {c} cycles disagree with wj-I_a.json"
            );
            assert_eq!(
                pair[0].angle(),
                expected_angles[c],
                "product ({a}, {b}) -> item {c} angle disagrees with wj-I_a.json"
            );
        }
    }
}

#[test]
fn n1_05_nearest_first_corner_order_matches_retained_geometry() {
    let f = fixture();
    let n = &f.names;
    let model = &f.exact.model;
    let corners = independent_c1_corners(&f.exact);
    const LETTERS: [char; 4] = ['a', 'b', 'c', 'd'];

    // Check ALL 433 regions of C1 (every orbit, the centre, and every region whose corners are not equally near)
    // directly from the exact Q(sqrt5) polytope vertices in `exact.regions`, independent of `c600-names`.
    let mut orbits_checked = BTreeSet::new();
    let mut non_equal_checked = 0usize;

    for region in 0..CELL_SLOTS {
        let piece = model.slot_piece[region] as usize;
        let orbit = model.orbit_id[piece];
        orbits_checked.insert(orbit);

        let k_orbit = f.exact.regions.orbit_of[piece] as usize;
        let transport = f.exact.regions.transport[piece];
        let r_mat = f.exact.kplus.matrix(transport, model);
        let rep_verts = &f.exact.regions.rep_vertices[k_orbit];

        // Exact sum of the piece's vertices lying on facet C1 (dot(n_0, v) == |n|^2).
        let mut sum: Vec4 = [Q5::zero(), Q5::zero(), Q5::zero(), Q5::zero()];
        let mut on_c1 = 0usize;
        for v in rep_verts {
            let tv = matvec(r_mat, v);
            if dot(&model.poles[0], &tv) == model.nn {
                for k in 0..4 {
                    sum[k] = sum[k].add(&tv[k]);
                }
                on_c1 += 1;
            }
        }
        assert!(on_c1 > 0, "region {region} (piece {piece}) has no vertices on C1");

        // All four corners share the same norm, so larger dot(sum, V_i) means strictly nearer to corner i.
        let scores: [Q5; 4] = std::array::from_fn(|i| dot(&sum, &corners[i]));
        let mut distinct: Vec<Q5> = Vec::new();
        for s in &scores {
            if !distinct.contains(s) {
                distinct.push(s.clone());
            }
        }
        // Descending order: nearest first.
        distinct.sort_by(|a, b| b.cmp(a));

        let expected_letters = if distinct.len() == 1 {
            "0".to_owned()
        } else {
            non_equal_checked += 1;
            // Drop the farthest group; sort equally near letters alphabetically within each group.
            let mut out = String::new();
            for level in &distinct[..distinct.len() - 1] {
                for i in 0..4 {
                    if &scores[i] == level {
                        out.push(LETTERS[i]);
                    }
                }
            }
            out
        };

        let expected_short = format!("C1.{expected_letters}");
        assert_eq!(
            n.short(Object::Piece(piece)).as_deref(),
            Some(expected_short.as_str()),
            "nearest-first geometry disagreed at C1 region {region} (piece {piece}, orbit {orbit})"
        );
    }

    // All 35 moving orbits plus the fixed centre (-1) and all 432 non-centre regions were checked.
    let expected_orbits: BTreeSet<i16> = (-1..ORBITS as i16).collect();
    assert_eq!(orbits_checked, expected_orbits);
    assert_eq!(non_equal_checked, CELL_SLOTS - 1);

    // Explicit failing case from FINDINGS2.md: O10.C1.ab is piece 22 and O10.C1.ba is piece 162.
    assert_eq!(n.display(Object::Piece(22)).as_deref(), Some("O10.C1.ab"));
    assert_eq!(n.display(Object::Piece(162)).as_deref(), Some("O10.C1.ba"));
}

#[test]
fn n1_06_malformed_old_shell_does_not_say_write_none() {
    let f = fixture();
    let n = &f.names;
    let empty_shell_hint = FilterRefusal::OldWord("old word shell with depth 16 to 30 selects nothing; write none");

    // Well-formed old shell calls with a valid 0-based cell (0..600), depth 16..=30, and closing `)`:
    // 0.4 accepts them as selecting nothing, so the "write none" hint is true.
    for (valid, translated) in [
        ("shell(C3, 16)", "none"),
        ("shell(3, 30)", "none"),
        ("shell(C000, 16)", "none"),
        ("shell(c599, 25)", "none"),
        ("shell(C3, 016)", "none"),
        ("shell(C1_0, 16)", "none"),
        ("shell(C3, 16) & O30", "none & O30"),
    ] {
        assert_eq!(n.read_filter(valid, None), Err(empty_shell_hint.clone()), "valid old shell `{valid}`");
        assert_eq!(n.translate_filter(valid).unwrap().text(), translated, "0.4 translates `{valid}`");
    }

    // Malformed old shell calls (invalid/out-of-range cell, missing `)`, extra arguments, or depth outside 16..=30):
    // 0.4 refuses these, so advising "write none" is wrong; they must get the general counts-from-zero refusal.
    for (malformed, expected_cell) in [
        ("shell(C600, 16)", None),
        ("shell(C999, 20)", None),
        ("shell(foo, 16)", None),
        ("shell(C1__0, 16)", None),
        ("shell(C3, 16", Some(("C3".to_owned(), 3))),
        ("shell(C3, 16, 1)", Some(("C3".to_owned(), 3))),
        ("shell(C3, 16 foo)", Some(("C3".to_owned(), 3))),
        ("shell(C3, 31)", Some(("C3".to_owned(), 3))),
    ] {
        assert_eq!(
            n.read_filter(malformed, None),
            Err(FilterRefusal::CountsFromZero { old: "shell".to_owned(), new: "layer", cell: expected_cell }),
            "malformed old shell `{malformed}` must not suggest `write none`"
        );
        assert_eq!(n.translate_filter(malformed), Err(OldFilterRefusal::NotOld), "0.4 refuses `{malformed}`");
    }
}

#[test]
fn bound_name_and_dynamic_atoms_diverge() {
    let f = fixture();
    let n = &f.names;
    let solved = f.kernel.solved();
    let empty_sets = BTreeMap::new();

    // Short name `C3.bad` entered in O30 binds immediately to piece 1000 and does NOT depend on working orbit.
    let bound = n.read_filter("C3.bad", Some(30)).expect("binds in O30");
    assert_eq!(bound.text(), "O30.C3.bad");
    assert!(!bound.uses_working_orbit());
    assert!(!bound.uses_selected());
    assert!(!bound.uses_protected());
    assert!(!bound.uses_preview());
    assert!(bound.uses_state());
    assert_eq!(bound.bound_objects(), vec![Object::Piece(1000)]);

    let active = n.read_filter("active", Some(30)).expect("active");
    let buffer = n.read_filter("buffer", Some(30)).expect("buffer");
    let selected = n.read_filter("selected", None).expect("selected");
    let protected = n.read_filter("protected", None).expect("protected");
    let preview = n.read_filter("preview", None).expect("preview");

    assert!(active.uses_working_orbit() && !active.uses_selected() && !active.uses_protected() && !active.uses_preview());
    assert!(buffer.uses_working_orbit() && !buffer.uses_selected());
    assert!(selected.uses_selected() && !selected.uses_working_orbit() && selected.uses_state());
    assert!(protected.uses_protected() && !protected.uses_working_orbit());
    assert!(preview.uses_preview() && !preview.uses_working_orbit());

    let orbit_30 = places_of_orbit_30();
    let sit_30 = Situation {
        state: &solved,
        working: Some(30),
        selected: None,
        protected: &orbit_30,
        preview: &[],
        sets: &empty_sets,
    };
    let sit_5 = Situation {
        state: &solved,
        working: Some(5),
        selected: Some(1000),
        protected: &[],
        preview: &[],
        sets: &empty_sets,
    };
    let sit_none = Situation {
        state: &solved,
        working: None,
        selected: None,
        protected: &[],
        preview: &[],
        sets: &empty_sets,
    };

    // Bound `C3.bad` remains piece 1000 after the working orbit changes, while `active` and `buffer` diverge.
    let bound_30 = n.choose(&bound, &sit_30).unwrap();
    let bound_5 = n.choose(&bound, &sit_5).unwrap();
    assert_eq!(bound_30, bound_5);
    assert_eq!(bound_30.iter().filter(|&&b| b).count(), 1);
    assert!(bound_30[1000]);

    assert_ne!(n.choose(&active, &sit_30).unwrap(), n.choose(&active, &sit_5).unwrap());
    assert_ne!(n.choose(&buffer, &sit_30).unwrap(), n.choose(&buffer, &sit_5).unwrap());

    // Missing working orbit is an error for `active` and `buffer`, while no selection/preview yields empty sets.
    assert_eq!(n.choose(&active, &sit_none), Err(ChoiceRefusal::NoWorkingOrbit));
    assert_eq!(n.choose(&buffer, &sit_none), Err(ChoiceRefusal::NoWorkingOrbit));
    assert!(n.choose(&selected, &sit_none).unwrap().iter().all(|&b| !b));
    assert!(n.choose(&preview, &sit_none).unwrap().iter().all(|&b| !b));
    let sel_1000 = n.choose(&selected, &sit_5).unwrap();
    assert!(sel_1000[1000] && sel_1000.iter().filter(|&&b| b).count() == 1);
    assert!(n.choose(&protected, &sit_30).unwrap()[1000]);
    assert!(n.choose(&protected, &sit_5).unwrap().iter().all(|&b| !b));
}

#[test]
fn preview_net_support_cancels_inverse() {
    let f = fixture();
    let n = &f.names;
    let solved = f.kernel.solved();
    let empty_sets = BTreeMap::new();
    let preview_filter = n.read_filter("preview", None).expect("preview");

    let positions_of = |moves: &[i64]| -> Vec<usize> {
        let recipe = f.kernel.word(moves).expect("word");
        let derived = f.kernel.derive(&solved, &recipe, &f.kernel.protected_set(&[]).unwrap()).unwrap();
        let effect = match derived {
            c600_kernel::Derivation::Derived(d) => d.effect,
            c600_kernel::Derivation::Refused(_) => panic!("unprotected word refused"),
        };
        let mut pos: Vec<usize> = effect
            .source()
            .iter()
            .map(|&slot| f.exact.model.slot_piece[slot as usize] as usize)
            .collect();
        pos.sort_unstable();
        pos.dedup();
        pos
    };

    let moved_single = positions_of(&[1]);
    assert!(!moved_single.is_empty());
    let sit_single = Situation {
        state: &solved,
        working: None,
        selected: None,
        protected: &[],
        preview: &moved_single,
        sets: &empty_sets,
    };
    let mask_single = n.choose(&preview_filter, &sit_single).unwrap();
    assert_eq!(mask_single.iter().filter(|&&b| b).count(), moved_single.len());
    for &p in &moved_single {
        assert!(mask_single[p]);
    }

    // Word followed by its exact inverse has empty net moved slots, so `preview` chooses nothing.
    let moved_cancelled = positions_of(&[1, -1]);
    assert!(moved_cancelled.is_empty());
    let sit_cancelled = Situation {
        state: &solved,
        working: None,
        selected: None,
        protected: &[],
        preview: &moved_cancelled,
        sets: &empty_sets,
    };
    assert!(n.choose(&preview_filter, &sit_cancelled).unwrap().iter().all(|&b| !b));
}

/// N1B-02: the header of an address, its kind and its edition, is read before the rules for its payload, by both
/// readers. An address of another edition is refused as one, whatever stands in its payload.
#[test]
fn n1b_02_an_address_names_its_edition_before_its_payload_is_read() {
    // Its own tables, so that the count of their builds is this test's alone.
    let n = &Names::new(fixture().kernel.clone(), fixture().exact.clone()).expect("names build");
    let m = n.model_id();
    let old = format!("Magic600.Position|incidence-address-v1|{m}|⟨φ³,0,−(φ−1),−φ⟩ / 2S·16C·1 / u1: T⁻¹ H T");
    let other = |edition: &str| Refusal::OtherEdition(edition.to_owned());

    assert_eq!(n.read_address(&old), Err(other("incidence-address-v1")));
    for edition in ["incidence-address-v2", "corner-letters-v2"] {
        let text = old.replace("incidence-address-v1", edition);
        assert_eq!(n.read_address(&text), Err(other(edition)));
        assert_eq!(n.find(&text, Some(30)), Err(other(edition)));
        assert_eq!(n.read_piece(&text, Some(30)), Err(other(edition)));
        assert_eq!(n.read_position(&text, Some(30)), Err(other(edition)));
        assert_eq!(n.read_slot(&text, Some(30)), Err(other(edition)));
        assert_eq!(read_cell(&text), Err(other(edition)));
        assert_eq!(read_orbit(&text), Err(other(edition)));
        // The 0.4 reader too, also when the payload holds what 0.4 never writes.
        assert_eq!(n.read_old_address(&text), Err(OldAddressRefusal::OtherEdition(edition.to_owned())));
        assert_eq!(n.read_old_address(&format!("{text}\n")), Err(OldAddressRefusal::OtherEdition(edition.to_owned())));
    }
    // The kind stands before the edition.
    assert_eq!(n.read_address(&old.replace("Position", "Vertex")), Err(Refusal::AddressKind));
    // In this edition the payload has this edition's rules, and an edition is plain text.
    assert_eq!(n.read_address(&old.replace("incidence-address-v1", "corner-letters-v1")), Err(Refusal::NotPlain));
    assert_eq!(n.read_address(&old.replace("incidence-address-v1", "incidence‑address-v1")), Err(Refusal::NotPlain));
    assert_eq!(
        n.read_old_address(&old.replace("incidence-address-v1", "incidence\naddress")),
        Err(OldAddressRefusal::ControlChar)
    );
    // No refusal tried a witness; the genuine address computes the tables, once.
    assert_eq!(n.old_table_builds(), 0);
    assert_eq!(n.read_old_address(&old), Ok(Object::Position(1000)));
    assert_eq!(n.read_old_address(&old), Ok(Object::Position(1000)));
    assert_eq!(n.old_table_builds(), 1);
}

/// N1B-08: both readers take an edition from a text only when the `|` that ends it stands there; before that the text is
/// an address with missing parts.
#[test]
fn n1b_08_a_header_without_its_last_delimiter_names_no_edition() {
    let n = &fixture().names;
    for text in [
        "Magic600.Piece|",
        "Magic600.Piece|corner-lett",
        "Magic600.Piece|corner-letters-v1",
        "Magic600.Piece|corner-letters-v2",
        "Magic600.Piece|incidence-addr",
        "Magic600.Piece|incidence-address-v1",
    ] {
        assert_eq!(n.read_address(text), Err(Refusal::AddressParts), "`{text}`");
        assert_eq!(n.find(text, Some(30)), Err(Refusal::AddressParts), "`{text}`");
        assert_eq!(n.read_old_address(text), Err(OldAddressRefusal::AddressParts), "`{text}`");
    }
    assert_eq!(
        n.read_address("Magic600.Piece|corner-letters-v2|"),
        Err(Refusal::OtherEdition("corner-letters-v2".to_owned()))
    );
}

/// N1B-03: the hint for an old word takes the cell numbers that the translation of 0.4 texts takes, and no others: 0.4
/// allows single underscores between digits, and before a cell of `home` and `current` also a p.
#[test]
fn n1b_03_the_hint_and_the_translation_take_the_same_old_cells() {
    let n = &fixture().names;
    let none = FilterRefusal::OldWord("old word shell with depth 16 to 30 selects nothing; write none");
    for typed in ["C1_0", "c5_9_9", "C0_0_3", "C010", "C0"] {
        let shell = format!("shell({typed}, 16)");
        assert_eq!(n.translate_filter(&shell).unwrap().text(), "none", "{shell}");
        assert_eq!(n.read_filter(&shell, None), Err(none.clone()), "{shell}");
    }
    let general = |old: &str, new: &'static str| FilterRefusal::CountsFromZero { old: old.to_owned(), new, cell: None };
    for typed in ["C1__0", "C_10", "C10_", "C6_00", "C600", "P10", "Cx"] {
        let shell = format!("shell({typed}, 16)");
        assert_eq!(n.translate_filter(&shell), Err(OldFilterRefusal::NotOld), "{shell}");
        assert_eq!(n.read_filter(&shell, None), Err(general("shell", "layer")), "{shell}");
    }
    for (old, translated, hint) in [
        ("cap(C1_0)", "cap_of(C11)", "old cap(C1_0) is cap_of(C11)"),
        ("shell(C1_0, 3)", "layer(C11, L3)", "old shell(C1_0, d) is layer(C11, Ld)"),
        ("home(P013)", "home_cell(C14)", "old home(P013) is home_cell(C14)"),
        ("current_has(C1_3)", "cell(C14)", "old current_has(C1_3) is cell(C14)"),
    ] {
        assert_eq!(n.translate_filter(old).unwrap().text(), translated);
        let refusal = n.read_filter(old, None).unwrap_err().to_string();
        assert_eq!(refusal, format!("old word that counts from 0: {hint}"));
    }
    assert_eq!(n.translate_filter("cap(P13)"), Err(OldFilterRefusal::NotOld));
    assert_eq!(n.read_filter("cap(P13)", None), Err(general("cap", "cap_of")));
}

#[test]
fn p5_14_filter_check_limits_enforces_chars_and_depth_without_tables() {
    use c600_names::{Filter, MAX_FILTER_CHARS, MAX_FILTER_LEVELS};
    // At limit: 39 `!` around `all` = 40 levels.
    let at_depth = format!("{}all", "!".repeat(MAX_FILTER_LEVELS - 1));
    assert_eq!(Filter::check_limits(&at_depth), Ok(()));
    // Over limit: 40 `!` around `all` = 41 levels.
    let over_depth = format!("{}all", "!".repeat(MAX_FILTER_LEVELS));
    assert_eq!(Filter::check_limits(&over_depth), Err(FilterRefusal::TooDeep));
    // Parentheses depth at and over limit.
    let at_parens = format!("{}all{}", "(".repeat(MAX_FILTER_LEVELS - 1), ")".repeat(MAX_FILTER_LEVELS - 1));
    assert_eq!(Filter::check_limits(&at_parens), Ok(()));
    let over_parens = format!("{}all{}", "(".repeat(MAX_FILTER_LEVELS), ")".repeat(MAX_FILTER_LEVELS));
    assert_eq!(Filter::check_limits(&over_parens), Err(FilterRefusal::TooDeep));
    // Over character limit.
    let over_chars = "a".repeat(MAX_FILTER_CHARS + 1);
    assert_eq!(Filter::check_limits(&over_chars), Err(FilterRefusal::TooLong));
}

/// The program's window spells the names of the open solve's pieces and places itself (`tools/looklab/app/Chrome/Model/PlaceNames.cs`):
/// from the orbit, the lowest slot of the place, and the letters of that slot's region. The letters and one name of each
/// end of every orbit are in the file that the window's own tests read. `C600_WRITE_NAMES=1` writes it.
#[test]
fn the_window_spells_the_names_from_the_lowest_slot() {
    let f = fixture();
    let mut lowest = vec![usize::MAX; NP];
    for (slot, &piece) in f.exact.model.slot_piece.iter().enumerate().rev() {
        lowest[piece as usize] = slot;
    }
    let name = |at: usize| f.names.typed(Object::Piece(at)).expect("every piece has a name");
    let mut letters = vec![String::new(); CELL_SLOTS];
    for at in 0..NP {
        if lowest[at] < CELL_SLOTS {
            letters[lowest[at]] = name(at).rsplit('.').next().unwrap().to_owned();
        }
    }
    let mut ends: BTreeMap<i64, (usize, usize)> = BTreeMap::new();
    for at in 0..NP {
        let (cell, region) = (lowest[at] / CELL_SLOTS + 1, &letters[lowest[at] % CELL_SLOTS]);
        let orbit = i64::from(f.exact.model.orbit_id[at]);
        let spelled = if orbit < 0 { format!("C{cell}.{region}") } else { format!("O{orbit:02}.C{cell}.{region}") };
        assert_eq!(name(at), spelled, "piece {at}");
        assert_eq!(f.names.typed(Object::Position(at)).unwrap(), format!("@{spelled}"), "position {at}");
        ends.entry(orbit).and_modify(|ends| ends.1 = at).or_insert((at, at));
    }
    let known: Vec<String> = ends
        .values()
        .flat_map(|&(first, last)| [first, last])
        .map(|at| format!("  \"{at}\": \"{}\"", name(at)))
        .collect();
    let written = format!("{{\n \"letters\": \"{}\",\n \"names\": {{\n{}\n }}\n}}\n", letters.join(" "), known.join(",\n"));
    let path = assets_dir().join("..").join("tools").join("looklab").join("tests").join("host_names.json");
    if std::env::var_os("C600_WRITE_NAMES").is_some() {
        fs::write(&path, &written).expect("the file of the window's tests is written");
    }
    assert_eq!(fs::read_to_string(&path).expect("the file of the window's tests").replace("\r\n", "\n"), written);
}
