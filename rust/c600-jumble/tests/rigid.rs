//! The rigid copies of a word of turns (`c600_jumble::rigid`; ADR-D01.68, revision 7; the ADR round, package P6-H). Each
//! test is one case that must never happen. The slot action of K⁺ is the reference, and the kernel says what a word does:
//! no test takes the module's own word for what a copy moves. Source evidence, headless.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};
use std::time::Instant;

use c600_jumble::kplus::ORDER;
use c600_jumble::levels::{self, Tables};
use c600_jumble::model::{NP, NS, POLES};
use c600_jumble::rigid::{copies_through, copy_lengths, copy_word, is_copy, moves, Copy, MOVES};
use c600_jumble::state::EngineError;
use c600_jumble::Context;
use c600_kernel::json::{self, Value};
use c600_kernel::{Effect, Kernel, GENERATORS};

fn assets() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets")
}

struct Setup {
    ctx: Context,
    tables: Arc<Tables>,
    kernel: Kernel,
}

fn setup() -> &'static Setup {
    static SETUP: OnceLock<Setup> = OnceLock::new();
    SETUP.get_or_init(|| {
        let ctx = Context::load(&assets()).expect("the jumbling model loads");
        let tables = levels::tables(&ctx).expect("the level tables");
        Setup { ctx, tables, kernel: Kernel::load(&assets()).expect("the kernel loads") }
    })
}

impl Setup {
    fn effect(&self, letters: &[i64]) -> Effect {
        self.kernel.effect(&self.kernel.word(letters).expect("legal turns")).expect("an effect")
    }

    fn copy(&self, letters: &[i64], rotation: u16) -> Vec<i64> {
        copy_word(&self.ctx, letters, rotation).expect("a copy")
    }

    fn copies(&self, effect: &Effect, position: usize) -> Vec<Copy> {
        copies_through(&self.ctx, &self.tables, effect, position, &mut || true).expect("the copies").expect("all")
    }

    fn lengths(&self, letters: &[i64], rotations: &[u16]) -> Result<Vec<u64>, EngineError> {
        copy_lengths(&self.ctx, letters, rotations, &mut || true).map(|lengths| lengths.expect("all"))
    }

    fn slot(&self, slot: i32, rotation: u16) -> i32 {
        self.tables.slot_image(&self.ctx, slot as u32, rotation).expect("the slot action") as i32
    }

    fn piece(&self, slot: i32) -> u32 {
        self.ctx.model.slot_piece[slot as usize]
    }

    /// The word of a star of `orbit`, a cycle of three pieces of that orbit alone.
    fn star(&self, orbit: i64, node: i64) -> Vec<i64> {
        let int = Value::Int;
        let kind = ("kind", Value::String("star".to_owned()));
        let step = json::object([kind, ("orbit", int(orbit)), ("node", int(node)), ("sign", int(1))]);
        let recipe = self.kernel.recipe(&Value::Array(vec![step])).expect("a star");
        self.kernel.letters(&recipe).expect("its letters").into_iter().map(i64::from).collect()
    }
}

/// SplitMix64, so that every run has the same words.
struct Random(u64);

impl Random {
    fn below(&mut self, bound: usize) -> usize {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        ((z ^ (z >> 31)) % bound as u64) as usize
    }

    fn rotation(&mut self) -> u16 {
        self.below(ORDER) as u16
    }

    fn word(&mut self, length: usize) -> Vec<i64> {
        let mut letter = || (self.below(GENERATORS) as i64 + 1) * if self.below(2) == 0 { 1 } else { -1 };
        (0..length).map(|_| letter()).collect()
    }
}

/// Where the sticker of each slot goes.
fn net(effect: &Effect) -> Vec<i32> {
    let mut net: Vec<i32> = (0..NS as i32).collect();
    for (&from, &to) in effect.source().iter().zip(effect.destination()) {
        net[from as usize] = to;
    }
    net
}

/// Does `work` for 0 to `count` on the processors that there are.
fn each(count: usize, work: impl Fn(usize) + Sync) {
    let threads = std::thread::available_parallelism().map_or(1, usize::from).min(8);
    std::thread::scope(|scope| {
        for thread in 0..threads {
            let work = &work;
            scope.spawn(move || (thread..count).step_by(threads).for_each(work));
        }
    });
}

/// Never: a copy whose effect is not the image of the original's effect. All 259,800 slots of 200 random words.
#[test]
fn a_copy_does_what_the_original_does_carried_by_the_rotation() {
    let s = setup();
    let mut random = Random(1);
    let cases: Vec<(Vec<i64>, u16)> = (0..200).map(|at| (random.word(at % 12 + 1), random.rotation())).collect();
    each(cases.len(), |at| {
        let (word, rotation) = &cases[at];
        let (effect, own) = (s.effect(word), s.effect(&s.copy(word, *rotation)));
        let (original, copy) = (net(&effect), net(&own));
        let image: Vec<i32> = (0..NS as i32).map(|slot| s.slot(slot, *rotation)).collect();
        for slot in 0..NS {
            let (from, to) = (image[slot] as usize, image[original[slot] as usize]);
            assert_eq!(copy[from], to, "slot {slot} of {word:?} under {rotation}");
        }
        // What the host asks before it hands a copy out, and what it must refuse.
        let judged = |copy: &Effect, rotation| is_copy(&s.ctx, &s.tables, &effect, copy, rotation);
        assert_eq!(judged(&own, *rotation), Ok(true), "{word:?} under {rotation}");
        let mut other = s.copy(word, *rotation);
        other.push(other[0]);
        assert_eq!(judged(&s.effect(&other), *rotation), Ok(false), "{other:?} is no copy of {word:?}");
        let turned = (*rotation + 1) % ORDER as u16;
        assert_eq!(judged(&own, turned), Ok(net(&s.effect(&s.copy(word, turned))) == copy), "{word:?} under {turned}");
        assert!(judged(&own, ORDER as u16).is_err());
    });
}

/// Never: a turn that the puzzle does not have, or a letter that is none of its own taken for a turn.
#[test]
fn every_letter_of_a_copy_is_a_legal_turn() {
    let s = setup();
    let kp = &s.ctx.kplus;
    let mut random = Random(2);
    let legal = 1..=GENERATORS as u64;
    let mut lengths = [0; 4];
    for cap in 0..POLES {
        for letter in [2 * cap as i64 + 1, 2 * cap as i64 + 2].into_iter().flat_map(|id| [id, -id]) {
            let rotation = random.below(ORDER - 1) as u16 + 1;
            let copy = s.copy(&[letter], rotation);
            assert!(copy.iter().all(|letter| legal.contains(&letter.unsigned_abs())), "{letter} under {rotation}");
            // One turn of the cap that the rotation carries this cap to, in the shortest word for it.
            let turn = kp.gen_idx[letter.unsigned_abs() as usize - 1];
            let turn = if letter < 0 { kp.inv[turn as usize] } else { turn };
            let carried = kp.compose(rotation, kp.compose(turn, kp.inv[rotation as usize]));
            let to = kp.perms[rotation as usize][cap] as usize;
            assert_eq!(Some(&copy), kp.a4_word(to, carried).as_ref(), "{letter} under {rotation}");
            lengths[copy.len()] += 1;
        }
    }
    assert!(lengths[0] == 0 && lengths[1..].iter().all(|&count| count > 0), "one to three letters: {lengths:?}");
    for wrong in [0, GENERATORS as i64 + 1, -(GENERATORS as i64) - 1, i64::MIN, i64::MAX] {
        assert!(copy_word(&s.ctx, &[1, wrong], 0).is_err(), "{wrong}");
        assert!(copy_word(&s.ctx, &[1, wrong], 5).is_err(), "{wrong}");
        assert!(s.lengths(&[1, wrong], &[5]).is_err(), "{wrong}");
    }
    assert!(copy_word(&s.ctx, &[1], ORDER as u16).is_err());
    assert!(s.lengths(&[1], &[0, ORDER as u16]).is_err());
}

/// Never: the copy where the macro stands already is another word, a copy of a copy is another copy than the one of both
/// rotations together, or a length is told that the word does not have.
#[test]
fn copies_go_together_as_the_rotations_do() {
    let s = setup();
    let mut random = Random(3);
    let cases: Vec<(Vec<i64>, u16, u16)> =
        (0..60).map(|at| (random.word(at % 12 + 1), random.rotation(), random.rotation())).collect();
    each(cases.len(), |at| {
        let (word, first, second) = &cases[at];
        assert_eq!(&s.copy(word, 0), word);
        let both = s.ctx.kplus.compose(*second, *first);
        let (twice, once) = (s.copy(&s.copy(word, *first), *second), s.copy(word, both));
        let (twice, once) = (s.effect(&twice), s.effect(&once));
        assert_eq!((twice.source(), twice.destination()), (once.source(), once.destination()), "{word:?}");
        let back = s.effect(&s.copy(&s.copy(word, *first), s.ctx.kplus.inv[*first as usize]));
        assert_eq!(back.net_sha256, s.effect(word).net_sha256, "{word:?} there and back");
        let rotations = [0, *first, *second, both];
        let told = s.lengths(word, &rotations).unwrap();
        assert_eq!(told, rotations.map(|rotation| s.copy(word, rotation).len() as u64), "{word:?}");
    });
    assert_eq!(copy_word(&s.ctx, &[], 7), Ok(Vec::new()));
}

/// The rotations under which a net has an image that moves `position`, by the slow way: every net whole, for each of the
/// 7,200 rotations. The lowest number of each net, in the order of the numbers.
fn slow(s: &Setup, effect: &Effect, position: usize) -> Vec<(u16, Vec<[u32; 2]>)> {
    let nets: Vec<OnceLock<Vec<(i32, i32)>>> = (0..ORDER).map(|_| OnceLock::new()).collect();
    each(ORDER, |rotation| {
        let pairs = effect.source().iter().zip(effect.destination());
        let image = |&slot: &i32| s.slot(slot, rotation as u16);
        let mut net: Vec<(i32, i32)> = pairs.map(|(from, to)| (image(from), image(to))).collect();
        if net.iter().any(|&(from, _)| s.piece(from) as usize == position) {
            net.sort_unstable();
            nets[rotation].set(net).unwrap();
        }
    });
    let mut seen: HashMap<&Vec<(i32, i32)>, usize> = HashMap::new();
    let mut found = Vec::new();
    for (rotation, net) in nets.iter().enumerate().filter_map(|(rotation, net)| Some((rotation, net.get()?))) {
        if seen.insert(net, rotation).is_none() {
            let of = |piece: u32| s.ctx.model.orbit_id[piece as usize];
            let pairs = net.iter().map(|&(from, to)| [s.piece(from), s.piece(to)]);
            let pairs: BTreeMap<u32, u32> =
                pairs.filter(|pair| of(pair[0]) == of(position as u32)).map(|[from, to]| (from, to)).collect();
            found.push((rotation as u16, pairs.into_iter().map(|(from, to)| [from, to]).collect()));
        }
    }
    found
}

/// Never: a place is left out, named twice, named where the macro does not lie or told with moves that are not the copy's,
/// and the order is one of merit. Cycles of three in orbits of 7,200, 720, 1,200 and 120 pieces, and one turn, whose net
/// some rotations keep.
#[test]
fn the_places_are_those_of_the_slow_loop() {
    let s = setup();
    let mut kept = 0;
    for (letters, orbit) in
        [(s.star(5, 100), 5), (s.star(6, 9), 6), (s.star(0, 40), 0), (s.star(34, 3), 34), (vec![1], 6)]
    {
        let effect = s.effect(&letters);
        let mut held: Vec<usize> = effect.source().iter().map(|&slot| s.piece(slot) as usize).collect();
        held.retain(|&piece| s.ctx.model.orbit_id[piece] == orbit);
        // Where it stands already, and where it does not.
        let away = (0..NP).find(|piece| s.ctx.model.orbit_id[*piece] == orbit && !held.contains(piece)).unwrap();
        // The whole nets of one turn are long to compare, and one position shows what its rotations keep.
        for position in [held[0], away].into_iter().take(if letters.len() == 1 { 1 } else { 2 }) {
            let slow = slow(s, &effect, position);
            let copies = s.copies(&effect, position);
            assert!(!copies.is_empty(), "orbit {orbit}");
            assert!(copies.is_sorted_by(|a, b| a.rotation < b.rotation));
            assert_eq!(copies.len(), slow.len(), "orbit {orbit}, position {position}");
            for (copy, (rotation, pairs)) in copies.iter().zip(slow) {
                assert_eq!((copy.rotation, copy.more), (rotation, false), "orbit {orbit}, position {position}");
                assert_eq!(copy.moves, pairs, "orbit {orbit}, position {position}, rotation {rotation}");
                assert!(copy.moves.iter().any(|pair| pair[0] as usize == position));
            }
            let candidates = (0..ORDER as u16)
                .filter(|&rotation| moves(&s.ctx, &s.tables, &effect, rotation, position).unwrap())
                .count();
            kept += usize::from(candidates > copies.len());
        }
        assert_eq!(s.copies(&effect, held[0]).first().map(|copy| copy.rotation), Some(0), "the macro lies where it is");
    }
    assert!(kept > 0, "no net here is kept by a rotation, so nothing was given once instead of twice");
}

/// Never: a role is told as held by a copy that does not move it, or the other way round. Each position of three orbits
/// under a few rotations, against the effect of the copy's own turns.
#[test]
fn a_copy_moves_what_its_own_turns_move() {
    let s = setup();
    let word = [3, -88, 17, 404];
    let effect = s.effect(&word);
    for rotation in [0, 1, 512, 7199] {
        let mut moved = vec![false; NP];
        for &slot in s.effect(&s.copy(&word, rotation)).source() {
            moved[s.piece(slot) as usize] = true;
        }
        for (position, &moved) in moved.iter().enumerate() {
            let told = moves(&s.ctx, &s.tables, &effect, rotation, position);
            assert_eq!(told, Ok(moved), "position {position} under {rotation}");
        }
    }
    assert!(moves(&s.ctx, &s.tables, &effect, 0, NP).is_err());
    assert!(moves(&s.ctx, &s.tables, &effect, ORDER as u16, 0).is_err());
}

/// Never: a place at a position that the macro cannot reach. A cycle in one orbit has no copy through a position of any
/// other orbit or through a centre, and a word that does nothing has none anywhere.
#[test]
fn another_orbit_has_no_place() {
    let s = setup();
    let effect = s.effect(&s.star(33, 12));
    let mut orbits = Vec::new();
    for orbit in -1..35 {
        let position = (0..NP).rev().find(|&piece| s.ctx.model.orbit_id[piece] == orbit).unwrap();
        orbits.extend((!s.copies(&effect, position).is_empty()).then_some(orbit));
    }
    assert_eq!(orbits, [33]);
    let nothing = s.effect(&[7, -7]);
    assert_eq!(nothing.moved_stickers(), 0);
    assert_eq!(s.copies(&nothing, 115), []);
    assert!(copies_through(&s.ctx, &s.tables, &effect, NP, &mut || true).is_err(), "a position outside the puzzle");
}

/// Never: a long list of moves is cut without saying so, or without the piece at the position that was asked for.
#[test]
fn a_long_list_of_moves_says_that_it_is_cut() {
    let s = setup();
    let word = [1, 500, -900, 44, 1111, 7];
    let effect = s.effect(&word);
    let orbit = effect.support.iter().max_by_key(|row| row.pieces).unwrap().orbit as i16;
    let held = effect.source().iter().rev().map(|&slot| s.piece(slot) as usize);
    let position = held.into_iter().find(|&piece| s.ctx.model.orbit_id[piece] == orbit).unwrap();
    let copies = s.copies(&effect, position);
    let mut cut = 0;
    for copy in copies.iter().step_by(copies.len() / 40 + 1) {
        let own = s.effect(&s.copy(&word, copy.rotation));
        let pairs = own.source().iter().zip(own.destination()).map(|(&from, &to)| (s.piece(from), s.piece(to)));
        let pairs: BTreeMap<u32, u32> =
            pairs.filter(|&(from, _)| s.ctx.model.orbit_id[from as usize] == orbit).collect();
        assert_eq!(copy.moves.len(), pairs.len().min(MOVES));
        assert_eq!(copy.more, pairs.len() > MOVES);
        assert!(copy.moves.is_sorted_by(|a, b| a[0] < b[0]));
        assert!(copy.moves.iter().all(|[from, to]| pairs.get(from) == Some(to)), "rotation {}", copy.rotation);
        assert!(copy.moves.iter().any(|pair| pair[0] as usize == position), "rotation {}", copy.rotation);
        cut += usize::from(copy.more);
    }
    assert!(cut > 0, "no list was longer than {MOVES}");
}

/// Never: work that nobody waits for any more goes on over the other rotations, or a part of an answer passes for the whole.
#[test]
fn a_stop_ends_the_search_at_the_next_rotation() {
    let s = setup();
    let word = [1, 500, -900, 44, 1111, 7];
    let effect = s.effect(&word);
    let position = s.piece(effect.source()[0]) as usize;
    let rotations: Vec<u16> = (0..ORDER as u16).collect();
    // How often the search asked, when it is told to stop at the question with the number `at`.
    let asked = |at: usize, search: &dyn Fn(&mut dyn FnMut() -> bool) -> bool| {
        let mut asked = 0;
        let whole = search(&mut || {
            asked += 1;
            asked != at
        });
        (whole, asked)
    };
    let places = |goes_on: &mut dyn FnMut() -> bool| {
        copies_through(&s.ctx, &s.tables, &effect, position, goes_on).unwrap().is_some()
    };
    let lengths =
        |goes_on: &mut dyn FnMut() -> bool| copy_lengths(&s.ctx, &word, &rotations, goes_on).unwrap().is_some();
    assert_eq!(asked(0, &places), (true, 2 * ORDER - 1), "once for each rotation of the two searches");
    assert_eq!(asked(0, &lengths), (true, ORDER));
    for at in [1, 2, 700, ORDER] {
        assert_eq!(asked(at, &places), (false, at));
        assert_eq!(asked(at, &lengths), (false, at));
    }
    assert_eq!(asked(2 * ORDER - 1, &places), (false, 2 * ORDER - 1));
}

/// The times that the package reports: `cargo test --release -p c600-jumble --test rigid -- --ignored --nocapture`.
#[test]
#[ignore = "a measurement, for a release build"]
fn measured() {
    let s = setup();
    let middle = |work: &dyn Fn()| {
        let mut times: Vec<_> = (0..21).map(|_| (Instant::now(), work()).0.elapsed()).collect();
        times.sort_unstable();
        (times[10], times[20])
    };
    // A commutator within a commutator, brought in and out by two turns: 14 turns, of all last turns the one that moves
    // the fewest pieces.
    let nested = |last: i64| {
        let mut word = vec![404, -88, 1, 4, -1, -4, last, 4, 1, -4, -1, -last];
        word.extend([88, -404]);
        word
    };
    let few = (1..=GENERATORS as i64).map(nested).map(|word| (s.effect(&word).moved_pieces, word));
    let (_, few) = few.filter(|(moved, _)| *moved > 0).min().unwrap();
    let words = [
        ("a nested commutator", few),
        ("a random word", Random(14).word(14)),
        ("the shortest star of orbit 34", s.star(34, 0)),
    ];
    for (name, word) in words {
        let effect = s.effect(&word);
        let position = s.piece(effect.source()[0]) as usize;
        let copies = s.copies(&effect, position);
        let rotations: Vec<u16> = copies.iter().map(|copy| copy.rotation).collect();
        println!("{name}: {} turns, {} pieces, {} places", word.len(), effect.moved_pieces, copies.len());
        println!("  effect          {:?}", middle(&|| drop(s.effect(&word))));
        println!("  copies_through  {:?}", middle(&|| drop(s.copies(&effect, position))));
        println!("  copy_lengths    {:?}", middle(&|| drop(s.lengths(&word, &rotations))));
        println!("  copy_word       {:?}", middle(&|| drop(s.copy(&word, 512))));
        let all: Vec<u16> = (0..ORDER as u16).collect();
        let lengths = s.lengths(&word, &all).unwrap();
        let (least, most) = (lengths.iter().min().unwrap(), lengths.iter().max().unwrap());
        println!("  a copy has {least} to {most} turns over all rotations");
    }
}
