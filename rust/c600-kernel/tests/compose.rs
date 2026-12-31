//! KN2.9's agreement test of the composed words (`src/compose.rs`): a word that is composed in stretches, on any number
//! of threads, has the effect, the digests, the verdict and the refused prefix of the word that is played turn by turn
//! ([`Kernel::effect_by_replay`] and [`Kernel::replay`], which compose nothing). The words are those that an opening
//! replays (`docs/progress/1.0/k2-fast-resume.md`, N1, N3 and N7): one seed in many setups, seeds that hold repeats of
//! their own, words near the length from which a repeat is looked for, and words with one letter that is another.

use std::num::NonZeroUsize;
use std::path::Path;
use std::sync::OnceLock;
use std::time::Instant;

use c600_kernel::json::{self, Value};
use c600_kernel::{Derivation, Kernel, ProtectedSet, ProtectionMode, Recipe, Snapshot, PIECES};

fn kernel() -> &'static Kernel {
    static KERNEL: OnceLock<Kernel> = OnceLock::new();
    KERNEL.get_or_init(|| {
        let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
        Kernel::load(&assets).unwrap_or_else(|error| panic!("the model in assets/ does not load: {error}"))
    })
}

/// Letters and lengths drawn once and for all.
struct Drawn(u64);

impl Drawn {
    fn below(&mut self, limit: u64) -> usize {
        self.0 = self.0.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        ((self.0 >> 33) % limit) as usize
    }

    fn word(&mut self, length: usize) -> Vec<i64> {
        let mut letter = || match self.below(2_400) as i64 {
            m if m < 1_200 => m + 1,
            m => 1_199 - m,
        };
        (0..length).map(|_| letter()).collect()
    }

    /// `seed` in `count` setups of up to `longest` letters each.
    fn conjugates(&mut self, seed: &[i64], count: usize, longest: u64) -> Vec<i64> {
        let mut word = Vec::new();
        for _ in 0..count {
            let length = self.below(longest + 1);
            let setup = self.word(length);
            word.extend(&setup);
            word.extend(seed);
            word.extend(inverse(&setup));
        }
        word
    }
}

fn inverse(word: &[i64]) -> Vec<i64> {
    word.iter().rev().map(|m| -m).collect()
}

fn commutator(a: &[i64], b: &[i64]) -> Vec<i64> {
    [a, b, &inverse(a), &inverse(b)].concat()
}

/// A recipe of `word`, in word steps of at most `size` letters.
fn recipe(word: &[i64], size: usize) -> Recipe {
    let step = |letters: &[i64]| {
        let moves = letters.iter().map(|&m| Value::Int(m)).collect();
        json::object([("kind", Value::String("word".into())), ("moves", Value::Array(moves))])
    };
    kernel().recipe(&Value::Array(word.chunks(size).map(step).collect())).unwrap()
}

fn threads() -> impl Iterator<Item = NonZeroUsize> {
    [1, 2, 3, 8].into_iter().map(|n| NonZeroUsize::new(n).unwrap())
}

fn composed(
    threads: NonZeroUsize,
    mode: ProtectionMode,
    base: &Snapshot,
    word: &Recipe,
    set: &ProtectedSet,
) -> Derivation {
    kernel().derive_on(threads, mode, base, word, set, &mut || true).unwrap().expect("nothing stops it")
}

/// The words, each with its name.
fn words() -> Vec<(&'static str, Vec<i64>)> {
    let mut drawn = Drawn(600);
    let (short, other, long) = (drawn.word(24), drawn.word(31), drawn.word(400));
    let ladder = commutator(&commutator(&short[..3], &short[3..5]).repeat(6), &other[..4]);
    let mixed = (0..12).flat_map(|n| drawn.conjugates(if n % 3 == 0 { &other } else { &short }, 1, 9)).collect();
    let mut changed = drawn.conjugates(&long, 6, 5);
    let middle = changed.len() / 2;
    changed[middle] = if changed[middle] == 7 { 8 } else { 7 };
    let there = drawn.conjugates(&short, 20, 12);
    // One copy differs from the others in one late letter, and the letters around that one stand often enough
    // elsewhere that no count of theirs tells the copy from the others.
    let mut early = short.clone();
    early[14] = if early[14] == 7 { 8 } else { 7 };
    let tails = (0..5).flat_map(|n| [vec![900 + n], short[1..].to_vec()].concat());
    let alike: Vec<i64> = drawn.conjugates(&short, 20, 6).into_iter().chain(early).chain(tails).collect();
    let mut words = vec![
        ("one letter", vec![-1_200]),
        ("no repeat", drawn.word(900)),
        ("one seed in many setups", drawn.conjugates(&short, 60, 12)),
        ("one long seed", drawn.conjugates(&long, 6, 5)),
        ("a seed with repeats of its own", drawn.conjugates(&ladder, 25, 8)),
        ("two seeds by turns", mixed),
        ("a seed after itself, and no setup", short.repeat(40)),
        ("one letter again and again", vec![77; 700]),
        ("two letters by turns", [5, -9].repeat(500)),
        ("one letter of a repeat changed", changed),
        ("a copy that differs late", alike),
        ("there and back", [there.clone(), inverse(&there)].concat()),
    ];
    for length in [15, 16, 17, 31, 32, 33] {
        words.push(("a repeat near the shortest one", drawn.word(length).repeat(9)));
    }
    words
}

/// N1: the effect, every digest and the state are those of the replay turn by turn, whatever the threads, and however
/// the word is cut into steps.
#[test]
fn a_composed_word_is_the_word_played_turn_by_turn() {
    let kernel = kernel();
    let none = ProtectedSet::none();
    let Derivation::Derived(start) = kernel.derive(&kernel.solved(), &recipe(&[17, -400, 1_013], 9), &none).unwrap()
    else {
        panic!("refused without a protection")
    };
    for (name, word) in words() {
        let whole = recipe(&word, 100_000);
        let played = kernel.effect_by_replay(&whole).unwrap();
        let mut replay = kernel.replay(&start.state, &none).unwrap();
        replay.push(&word).unwrap();
        let Derivation::Derived(walked) = replay.finish() else { panic!("{name}: refused") };
        assert_eq!(walked.effect, played, "{name}");
        for threads in threads() {
            let Derivation::Derived(made) = composed(threads, ProtectionMode::Net, &start.state, &whole, &none) else {
                panic!("{name}: refused")
            };
            assert_eq!(made.effect, played, "{name}, {threads} threads");
            assert_eq!((made.state.digest(), &made.word), (walked.state.digest(), &walked.word), "{name}");
        }
        assert_eq!(
            kernel.effect(&recipe(&word, word.len().div_ceil(200).max(37))).unwrap(),
            played,
            "{name}, in steps"
        );
    }
}

/// N1, with stars between the word steps, which the star cache answers.
#[test]
fn stars_between_the_steps_keep_their_place() {
    let kernel = kernel();
    let mut drawn = Drawn(35);
    let seed = drawn.word(20);
    let mut steps = Vec::new();
    for node in 0..4 {
        let moves = drawn.conjugates(&seed, 30, 6).into_iter().map(Value::Int).collect();
        steps.push(json::object([("kind", Value::String("word".into())), ("moves", Value::Array(moves))]));
        let [node, orbit] = [node, 21].map(Value::Int);
        steps.push(json::object([("kind", Value::String("star".into())), ("orbit", orbit), ("node", node)]));
    }
    let recipe = kernel.recipe(&Value::Array(steps)).unwrap();
    let played = kernel.effect_by_replay(&recipe).unwrap();
    for threads in threads() {
        let Derivation::Derived(made) =
            composed(threads, ProtectionMode::Net, &kernel.solved(), &recipe, &ProtectedSet::none())
        else {
            panic!("refused without a protection")
        };
        assert_eq!(made.effect, played, "{threads} threads");
    }
}

/// N3: under either policy a composed word is let through or refused as the replay turn by turn does it, with the same
/// prefix and the same certificates. The word there and back moves nothing at its end, so only Strict refuses it.
#[test]
fn a_composed_word_is_judged_by_its_literal_letters() {
    let kernel = kernel();
    let start = kernel.solved();
    let all = kernel.protected_set(&(0..35).collect::<Vec<_>>()).unwrap();
    let one = kernel.protected_set(&[28]).unwrap();
    let mut refused = [0, 0];
    for (name, word) in words() {
        let whole = recipe(&word, 100_000);
        for set in [&all, &one] {
            let mut replay = kernel.replay(&start, set).unwrap();
            replay.push(&word).unwrap();
            let strict = replay.finish();
            let net = kernel.checked_protection(&kernel.effect_by_replay(&whole).unwrap(), set).unwrap();
            for threads in threads() {
                match (&strict, composed(threads, ProtectionMode::Strict, &start, &whole, set)) {
                    (Derivation::Refused(played), Derivation::Refused(made)) => {
                        assert_eq!(made.first_refused_prefix, played.first_refused_prefix, "{name}");
                        assert_eq!((&made.certificates, &made.protection), (&played.certificates, &played.protection));
                        assert_eq!(made.effect, played.effect, "{name}");
                        refused[0] += 1;
                    }
                    (Derivation::Derived(played), Derivation::Derived(made)) => {
                        assert_eq!(made.state.digest(), played.state.digest(), "{name}")
                    }
                    _ => panic!("{name}: Strict differs on {threads} threads"),
                }
                match composed(threads, ProtectionMode::Net, &start, &whole, set) {
                    Derivation::Refused(made) => {
                        assert_eq!(made.protection, net, "{name}");
                        refused[1] += 1;
                    }
                    Derivation::Derived(made) => assert_eq!(made.protection, net, "{name}"),
                }
            }
        }
    }
    assert!(refused[0] > refused[1] && refused[1] > 0, "{refused:?} refusals under Strict and under Net");
}

/// N7: every thread ends within a few letters of the no, not at the end of its share.
#[test]
fn a_no_ends_the_work_on_every_thread() {
    let (kernel, none) = (kernel(), ProtectedSet::none());
    let (word, base) = (recipe(&Drawn(8).word(100_000), 100_000), kernel.solved());
    let time = |goes_on: bool| {
        let once = || {
            let start = Instant::now();
            let made =
                kernel.derive_on(NonZeroUsize::new(8).unwrap(), ProtectionMode::Net, &base, &word, &none, &mut || {
                    goes_on
                });
            assert_eq!(made.unwrap().is_some(), goes_on);
            start.elapsed()
        };
        (0..3).map(|_| once()).min().unwrap()
    };
    let (whole, stopped) = (time(true), time(false));
    assert!(stopped * 4 < whole, "{stopped:?} to stop, {whole:?} for the whole word");
}

/// N7: the caller is asked once for every letter and star, on its own thread, and a no ends the work: at the first
/// question before anything is done, and in the middle of a long word long before its end.
#[test]
fn a_word_is_asked_for_every_letter_and_stops_at_a_no() {
    let (kernel, none) = (kernel(), ProtectedSet::none());
    let mut drawn = Drawn(7);
    for word in
        [drawn.word(30_000), drawn.conjugates(&[3, -9, 400, 8, 1, 2, 5, 90, 33, 47, 11, 4, 6, 77, 8, 3, 1], 900, 9)]
    {
        let recipe = recipe(&word, 100_000);
        for threads in threads() {
            let mut asked = 0;
            let mut count = || {
                asked += 1;
                true
            };
            let base = kernel.solved();
            assert!(kernel
                .derive_on(threads, ProtectionMode::Net, &base, &recipe, &none, &mut count)
                .unwrap()
                .is_some());
            assert_eq!(asked, word.len(), "{threads} threads");
            for last in [1, 5_000] {
                let mut asked = 0;
                let mut until = || {
                    asked += 1;
                    asked < last
                };
                let made = kernel.derive_on(threads, ProtectionMode::Net, &base, &recipe, &none, &mut until).unwrap();
                assert!(made.is_none(), "it went on after a no");
                assert_eq!(asked, last, "it asked again after a no");
            }
        }
    }
}

/// N1: the piece in a position, read from the labels at once, is the one that the inverse state gives, in every position,
/// after a scramble, after one turn and where a sticker of a position is another piece's.
#[test]
fn the_piece_in_a_position_is_that_of_the_inverse_state() {
    let kernel = kernel();
    let every: Vec<i64> = (0..PIECES as i64).collect();
    let after = |word: &[i64]| {
        let word = kernel.word(word).unwrap();
        let Derivation::Derived(made) = kernel.derive(&kernel.solved(), &word, &ProtectedSet::none()).unwrap() else {
            panic!("refused without a protection")
        };
        made.state
    };
    // Two stickers of different pieces change places, which no turn does.
    let mut apart = after(&Drawn(2).word(50)).labels().to_vec();
    let far = apart.len() - 1;
    apart.swap(0, far);
    let apart = kernel.state_from_labels(apart).unwrap();
    let mut empty = 0;
    for state in [kernel.solved(), after(&[-600]), after(&Drawn(1).word(300)), apart] {
        let mut inverse = vec![0; state.labels().len()];
        for (slot, &label) in state.labels().iter().enumerate() {
            inverse[label as usize] = slot as i32;
        }
        let inverse = kernel.state_from_labels(inverse).unwrap();
        let expected: Vec<_> =
            kernel.positions(&inverse, &every).unwrap().into_iter().map(|row| row.position).collect();
        assert_eq!(kernel.occupants(&state, &every).unwrap(), expected);
        empty += expected.iter().filter(|piece| piece.is_none()).count();
    }
    assert!(empty > 0, "no state held a position without one piece");
    for wrong in [-1, PIECES as i64] {
        let [read, turned] = [
            kernel.occupants(&kernel.solved(), &[3, wrong]).unwrap_err(),
            kernel.positions(&kernel.solved(), &[3, wrong]).unwrap_err(),
        ];
        assert_eq!((read.code, read.message), (turned.code, turned.message));
    }
}
