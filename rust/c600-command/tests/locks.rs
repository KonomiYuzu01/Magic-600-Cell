//! The locks (ADR-D01.65; the round of the ADR changes): the one question that every change of the puzzle is asked
//! before it is made, against a slow judge that is written plainly here: it turns letter by letter and looks at every
//! sticker, or with Jumble on at every pose, that a lock holds.

use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};

use c600_command::layer::locks::{Closed, ClosedLayer, End, Judged, Locks, Motion, Touch, TOLD};
use c600_jumble::levels;
use c600_jumble::state::{State, Status as TurnStatus};
use c600_jumble::twist::{Menu, Twist};
use c600_jumble::Context;
use c600_kernel::json;
use c600_kernel::{Derivation, Kernel, ProtectedSet, ProtectionMode, Snapshot, GENERATORS, ORBITS, SLOTS};

const POLICIES: [ProtectionMode; 2] = [ProtectionMode::Net, ProtectionMode::Strict];

fn repository() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..")
}

fn kernel() -> Arc<Kernel> {
    static KERNEL: OnceLock<Arc<Kernel>> = OnceLock::new();
    KERNEL.get_or_init(|| Arc::new(Kernel::load(&repository().join("assets")).expect("the model loads"))).clone()
}

fn ctx() -> Arc<Context> {
    static CTX: OnceLock<Arc<Context>> = OnceLock::new();
    CTX.get_or_init(|| Arc::new(Context::load(&repository().join("assets")).expect("the exact model loads"))).clone()
}

/// The I_a menu, the menu KN3's tests pin (`research/jumbling/fixtures/wj-I_a.json`).
fn menu() -> Arc<Menu> {
    static MENU: OnceLock<Arc<Menu>> = OnceLock::new();
    let read = || {
        let path = repository().join("research/jumbling/fixtures/wj-I_a.json");
        let fixture = json::parse(&std::fs::read(path).expect("the I_a fixture")).expect("the I_a fixture is JSON");
        Arc::new(Menu::from_record(&ctx(), fixture.get("menu").expect("a menu")).expect("the pinned I_a menu"))
    };
    MENU.get_or_init(read).clone()
}

/// Numbers that are the same in every run (splitmix64).
struct Dice(u64);

impl Dice {
    fn below(&mut self, n: u64) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        (z ^ (z >> 31)) % n
    }

    /// A letter and its inverse, or one after another of a few caps, come often: such words come back to where they were.
    fn word(&mut self, longest: u64) -> Vec<i32> {
        let few: Vec<i32> = (0..1 + self.below(4)).map(|_| 1 + self.below(GENERATORS as u64) as i32).collect();
        let mut word: Vec<i32> = Vec::new();
        for _ in 0..1 + self.below(longest) {
            let letter = match self.below(4) {
                0 if !word.is_empty() => -word[word.len() - 1],
                1 => 1 + self.below(GENERATORS as u64) as i32,
                _ => few[self.below(few.len() as u64) as usize],
            };
            word.push(if self.below(2) == 0 { letter } else { -letter });
        }
        if self.below(4) == 0 {
            let back: Vec<i32> = word.iter().rev().map(|letter| -letter).collect();
            word.extend(back);
        }
        word
    }

    fn orbits(&mut self) -> Vec<i64> {
        (0..self.below(5)).map(|_| self.below(ORBITS as u64) as i64).collect()
    }
}

/// Where a letter takes the sticker of every slot, out of the kernel's effect of that one letter.
fn map_of(letter: i32) -> Arc<Vec<i32>> {
    type Maps = std::sync::Mutex<std::collections::HashMap<i32, Arc<Vec<i32>>>>;
    static MAPS: OnceLock<Maps> = OnceLock::new();
    let mut maps = MAPS.get_or_init(Default::default).lock().unwrap();
    maps.entry(letter)
        .or_insert_with(|| {
            let effect = kernel().effect(&kernel().word(&[i64::from(letter)]).unwrap()).unwrap();
            let mut map: Vec<i32> = (0..SLOTS as i32).collect();
            effect.source().iter().zip(effect.destination()).for_each(|(&s, &d)| map[s as usize] = d);
            Arc::new(map)
        })
        .clone()
}

/// The home of every piece: its orbit and its slots.
fn pieces() -> &'static Vec<(i32, Vec<i32>)> {
    static PIECES: OnceLock<Vec<(i32, Vec<i32>)>> = OnceLock::new();
    PIECES.get_or_init(|| {
        let all: Vec<i64> = (0..c600_kernel::PIECES as i64).collect();
        let rows = kernel().positions(&kernel().solved(), &all).unwrap();
        rows.into_iter().map(|row| (row.orbit, row.home)).collect()
    })
}

/// The state after `word`, where the slow judge turns from.
fn state_after(word: &[i32]) -> Snapshot {
    if word.is_empty() {
        return kernel().solved();
    }
    let word: Vec<i64> = word.iter().map(|&letter| letter.into()).collect();
    match kernel().derive(&kernel().solved(), &kernel().word(&word).unwrap(), &ProtectedSet::none()).unwrap() {
        Derivation::Derived(derived) => derived.state,
        Derivation::Refused(refused) => panic!("{refused:?}"),
    }
}

/// What a lock holds, as the slow judge sees it: the pieces by their numbers.
type Holds = Vec<(Closed, Vec<u32>)>;

fn whole_orbits(orbits: &[i64]) -> Holds {
    let mut orbits = orbits.to_vec();
    orbits.sort_unstable();
    orbits.dedup();
    let of = |orbit: i64| {
        let mine = pieces().iter().enumerate().filter(|(_, (of, _))| i64::from(*of) == orbit);
        (Closed::Orbit(orbit as usize), mine.map(|(piece, _)| piece as u32).collect())
    };
    orbits.into_iter().map(of).collect()
}

/// The pieces that the layer `layer` holds while the piece `on(place)` stands at each place, ascending. The centre of a
/// cap has no orbit and never leaves its place, so nothing of it is held.
fn held_by(layer: &ClosedLayer, on: impl Fn(u32) -> u32) -> (Closed, Vec<u32>) {
    let mut held: Vec<u32> = layer.pieces.iter().copied().chain(layer.places.iter().map(|&place| on(place))).collect();
    let whole = layer.orbits.iter().flat_map(|&orbit| whole_orbits(&[orbit as i64]));
    held.extend(whole.flat_map(|(_, pieces)| pieces));
    held.retain(|&piece| pieces()[piece as usize].0 >= 0);
    held.sort_unstable();
    held.dedup();
    let ClosedLayer { record, version, name, .. } = layer.clone();
    (Closed::Layer { record, version, name }, held)
}

/// The piece that has its stickers at the place `place` in `base`.
fn standing(base: &Snapshot, place: u32) -> u32 {
    static OF_SLOT: OnceLock<Vec<u32>> = OnceLock::new();
    let of_slot = OF_SLOT.get_or_init(|| {
        let mut of = vec![0; SLOTS];
        pieces()
            .iter()
            .enumerate()
            .for_each(|(piece, (_, home))| home.iter().for_each(|&s| of[s as usize] = piece as u32));
        of
    });
    of_slot[base.labels()[pieces()[place as usize].1[0] as usize] as usize]
}

/// Closed layers, most of them with places and pieces that `near` gives.
fn layers(dice: &mut Dice, most: u64, mut near: impl FnMut(&mut Dice) -> u32) -> Vec<ClosedLayer> {
    let one = |n: u64| {
        let mut some = |dice: &mut Dice| -> Vec<u32> {
            let mut one = |dice: &mut Dice| match dice.below(3) {
                0 => dice.below(c600_kernel::PIECES as u64) as u32,
                _ => near(dice),
            };
            (0..dice.below(6)).map(|_| one(dice)).collect()
        };
        ClosedLayer {
            record: format!("lock/{}", n + 1),
            version: 1 + n % 3,
            name: format!("layer {n}"),
            places: some(dice),
            pieces: some(dice),
            orbits: if dice.below(12) == 0 { vec![dice.below(ORBITS as u64) as usize] } else { Vec::new() },
            fault: None,
        }
    };
    (0..most).map(one).collect()
}

/// The answer for the locks `holds`, when `moved` says which of the pieces it is given stand otherwise after turn `n`.
fn slowly(
    holds: &Holds,
    policy: ProtectionMode,
    turns: usize,
    mut moved: impl FnMut(usize, &[u32]) -> Vec<u32>,
) -> Judged {
    let mut touches = Vec::new();
    for (lock, pieces) in holds {
        let steps = if policy == ProtectionMode::Net { turns..=turns } else { 1..=turns };
        let first = steps.map(|n| (n, moved(n, pieces))).find(|(_, moved)| !moved.is_empty());
        let Some((step, moved)) = first else { continue };
        touches.extend(touched(lock, (policy == ProtectionMode::Strict).then_some(step as u64), moved));
    }
    answer(touches)
}

/// The lock `lock`, of whose pieces the turn `step` moved `moved`.
fn touched(lock: &Closed, step: Option<u64>, moved: Vec<u32>) -> Option<Touch> {
    let mut orbits: Vec<usize> =
        moved.iter().filter_map(|&piece| usize::try_from(pieces()[piece as usize].0).ok()).collect();
    orbits.sort_unstable();
    orbits.dedup();
    let (more, pieces) = (moved.len().saturating_sub(TOLD) as u64, moved.iter().copied().take(TOLD).collect());
    (!moved.is_empty()).then(|| Touch { lock: lock.clone(), step, pieces, more, orbits })
}

fn answer(touches: Vec<Touch>) -> Judged {
    if touches.is_empty() {
        Judged::Free
    } else {
        Judged::Held(touches)
    }
}

/// The slow judge on the labels: every sticker of a held piece, after every turn.
fn slow_word(holds: &Holds, policy: ProtectionMode, base: &Snapshot, word: &[i32]) -> Judged {
    // Where the sticker with each label stands, at the start and after every turn.
    let mut stands = vec![vec![0; SLOTS]];
    base.labels().iter().enumerate().for_each(|(slot, &label)| stands[0][label as usize] = slot as i32);
    for &letter in word {
        let (map, last) = (map_of(letter), stands.last().unwrap());
        let next = last.iter().map(|&slot| map[slot as usize]).collect();
        stands.push(next);
    }
    slowly(holds, policy, word.len(), |n, held| {
        let other = |piece: &&u32| {
            let home = &pieces()[**piece as usize].1;
            home.iter().any(|&label| stands[n][label as usize] != stands[0][label as usize])
        };
        held.iter().filter(other).copied().collect()
    })
}

/// Where a letter takes the stickers that it moves.
fn pairs_of(letter: i32) -> Arc<Vec<(i32, i32)>> {
    type Pairs = std::sync::Mutex<std::collections::HashMap<i32, Arc<Vec<(i32, i32)>>>>;
    static PAIRS: OnceLock<Pairs> = OnceLock::new();
    let mut pairs = PAIRS.get_or_init(Default::default).lock().unwrap();
    let moved = || {
        let effect = kernel().effect(&kernel().word(&[i64::from(letter)]).unwrap()).unwrap();
        Arc::new(effect.source().iter().copied().zip(effect.destination().iter().copied()).collect())
    };
    pairs.entry(letter).or_insert_with(moved).clone()
}

/// The slow judge on the labels under Net and under Strict, for many words: it turns the stickers turn by turn, and after
/// every turn it looks at each sticker of each held piece.
fn plainly(holds: &Holds, base: &Snapshot, word: &[i32]) -> [Judged; 2] {
    let mut at = base.labels().to_vec();
    let mut start = vec![0; SLOTS];
    at.iter().enumerate().for_each(|(slot, &label)| start[label as usize] = slot as i32);
    let mut stands = start.clone();
    let moved = |stands: &[i32], held: &[u32]| -> Vec<u32> {
        let other = |piece: &&u32| {
            pieces()[**piece as usize].1.iter().any(|&label| stands[label as usize] != start[label as usize])
        };
        held.iter().filter(other).copied().collect()
    };
    let mut strict: Vec<Option<Touch>> = vec![None; holds.len()];
    for (n, &letter) in word.iter().enumerate() {
        let turned: Vec<(i32, i32)> = pairs_of(letter).iter().map(|&(from, to)| (to, at[from as usize])).collect();
        for (slot, label) in turned {
            at[slot as usize] = label;
            stands[label as usize] = slot;
        }
        for ((lock, held), touch) in holds.iter().zip(&mut strict) {
            if touch.is_none() {
                *touch = touched(lock, Some(n as u64 + 1), moved(&stands, held));
            }
        }
    }
    let net = holds.iter().filter_map(|(lock, held)| touched(lock, None, moved(&stands, held))).collect();
    [net, strict.into_iter().flatten().collect()].map(answer)
}

/// The one question on the labels.
fn judged(locks: &Locks, base: &Snapshot, word: &[i32]) -> Judged {
    let kernel = kernel();
    let recipe = kernel.word(&word.iter().map(|&letter| letter.into()).collect::<Vec<i64>>()).unwrap();
    let effect = kernel.effect(&recipe).unwrap();
    locks.judge(Motion::Word { kernel: &kernel, base, recipe: &recipe, effect: &effect }).unwrap()
}

fn locked(policy: ProtectionMode, orbits: &[i64]) -> Locks {
    Locks::of_orbits(policy, kernel().protected_set(orbits).unwrap())
}

#[test]
fn the_judge_says_of_a_word_what_turning_it_letter_by_letter_shows() {
    let (mut dice, mut free, mut held) = (Dice(1), 0, 0);
    let mut base = state_after(&[]);
    for n in 0..60 {
        if n % 10 == 5 {
            base = state_after(&dice.word(40));
        }
        let (word, orbits) = (dice.word(20), dice.orbits());
        for policy in POLICIES {
            let right = slow_word(&whole_orbits(&orbits), policy, &base, &word);
            assert_eq!(judged(&locked(policy, &orbits), &base, &word), right, "{policy:?} {orbits:?} {word:?}");
            if right.is_free() {
                free += 1
            } else {
                held += 1
            }
        }
    }
    assert!(free >= 20 && held >= 20, "{free} free, {held} held");
}

/// 2,000 random words of 1 to 40 turns against random layers and orbits, under Net and under Strict: which locks are
/// touched, at which turn first, and which of their pieces.
#[test]
fn the_judge_says_of_layers_what_turning_letter_by_letter_shows() {
    let (mut dice, mut free, mut held) = (Dice(3), 0, 0);
    let mut base = state_after(&[]);
    for n in 0..2_000 {
        if n % 100 == 50 {
            base = state_after(&dice.word(40));
        }
        let mut word = dice.word(20);
        word.truncate(40);
        let most = dice.below(4);
        let closed = layers(&mut dice, most, |dice| {
            let moved = pairs_of(word[dice.below(word.len() as u64) as usize]);
            let slot = moved[dice.below(moved.len() as u64) as usize].0;
            standing(&kernel().solved(), kernel().slot_positions()[slot as usize] as u32)
        });
        let orbits: Vec<i64> = if n % 8 == 0 { dice.orbits() } else { Vec::new() };
        let mut holds: Holds = closed.iter().map(|layer| held_by(layer, |place| standing(&base, place))).collect();
        holds.extend(whole_orbits(&orbits));
        let right = plainly(&holds, &base, &word);
        for (policy, right) in POLICIES.into_iter().zip(right) {
            let locks = Locks::of(policy, kernel().protected_set(&orbits).unwrap(), closed.clone());
            assert_eq!(judged(&locks, &base, &word), right, "{policy:?}, word {n}: {word:?}, {closed:?} {orbits:?}");
            if right.is_free() {
                free += 1
            } else {
                held += 1
            }
        }
    }
    assert!(free >= 500 && held >= 500, "{free} free, {held} held");
}

/// A closed layer that cannot be judged stops every change, also one that touches nothing of it, by its name and with the
/// reason, whatever else is closed.
#[test]
fn a_layer_that_cannot_be_judged_stops_every_change() {
    let base = state_after(&[]);
    let layer = |n: u32, fault: Option<&str>| ClosedLayer {
        record: format!("lock/{n}"),
        version: 1,
        name: format!("layer {n}"),
        places: vec![standing(&base, 0)],
        pieces: Vec::new(),
        orbits: (0..ORBITS).collect(),
        fault: fault.map(str::to_owned),
    };
    for policy in POLICIES {
        let locks =
            Locks::of(policy, ProtectedSet::none(), vec![layer(1, None), layer(2, Some("no set")), layer(3, None)]);
        for word in [vec![5], vec![5, -5]] {
            let Judged::Unjudged { lock, why } = judged(&locks, &base, &word) else { panic!("judged") };
            let named = Closed::Layer { record: "lock/2".into(), version: 1, name: "layer 2".into() };
            assert_eq!((lock, why.as_str()), (named, "no set"));
        }
    }
}

/// Every lock that is touched is named, in one order, with its own first turn.
#[test]
fn the_judge_names_every_closed_lock_and_not_only_the_first() {
    let base = state_after(&[]);
    let whole: Vec<i64> = (0..ORBITS as i64).collect();
    let touches = |judged: Judged| match judged {
        Judged::Held(touches) => touches,
        other => panic!("{other:?}"),
    };
    let there = [7, 400, -7, 1100];
    let strict = touches(judged(&locked(ProtectionMode::Strict, &whole), &base, &there));
    let net = touches(judged(&locked(ProtectionMode::Net, &whole), &base, &there));
    for named in [&strict, &net] {
        assert!(named.len() > 1);
        assert!(named.windows(2).all(|two| match (&two[0].lock, &two[1].lock) {
            (Closed::Orbit(one), Closed::Orbit(next)) => one < next,
            _ => false,
        }));
    }
    assert!(strict.iter().all(|touch| touch.step.is_some()) && net.iter().all(|touch| touch.step.is_none()));
    assert!(strict
        .iter()
        .chain(&net)
        .all(|touch| touch.lock == Closed::Orbit(touch.orbits[0]) && !touch.pieces.is_empty()));
    assert!(strict.iter().any(|touch| touch.pieces.len() == TOLD && touch.more > 0));
    // There and back is nothing at the end, and something on the way.
    assert_eq!(judged(&locked(ProtectionMode::Net, &whole), &base, &[7, 400, -400, -7]), Judged::Free);
    assert!(!judged(&locked(ProtectionMode::Strict, &whole), &base, &[7, 400, -400, -7]).is_free());
    assert_eq!(judged(&Locks::none(), &base, &there), Judged::Free);
}

/// The state after `word` with Jumble on, and those on the way: a word that a letter blocks ends before it.
fn turned(base: &State, word: &mut Vec<Twist>) -> Vec<State> {
    let mut states = vec![base.clone()];
    for at in 0..word.len() {
        let mut next = states[at].clone();
        if next.apply(&ctx(), &word[at], None, &[]).unwrap().status != TurnStatus::Admissible {
            word.truncate(at);
            break;
        }
        states.push(next);
    }
    states
}

/// The same with Jumble on, where a held piece may stand in no other pose. The end of the word may be known already, as
/// a state or by the pieces that moved.
#[test]
fn the_judge_says_with_jumble_on_what_the_poses_show() {
    let (ctx, menu, mut dice) = (ctx(), menu(), Dice(2));
    let caps = [0usize, 1, 2, 57];
    let items: Vec<Vec<Twist>> = caps.iter().map(|&cap| menu.for_cap(&ctx, cap).unwrap().to_vec()).collect();
    let draw = |dice: &mut Dice, longest: u64| -> Vec<Twist> {
        let mut word: Vec<Twist> = Vec::new();
        for _ in 0..1 + dice.below(longest) {
            let cap = &items[dice.below(caps.len() as u64) as usize];
            word.push(cap[1 + dice.below(cap.len() as u64 - 1) as usize].clone());
        }
        word
    };
    let (mut free, mut held, mut unjudged) = (0, 0, 0);
    let mut base = State::new(Some(menu.clone()));
    for n in 0..24 {
        if n == 8 {
            base = turned(&State::new(Some(menu.clone())), &mut draw(&mut dice, 5)).pop().unwrap();
        }
        let mut word = draw(&mut dice, 4);
        let mut states = turned(&base, &mut word);
        if n % 3 == 0 && !word.is_empty() {
            // And back again, where only Strict finds something.
            let inverse = |twist: &Twist| {
                Twist::new(&ctx, twist.grip, c600_jumble::q5::transpose(&twist.matrix)).expect("the exact inverse")
            };
            word = word.iter().cloned().chain(word.iter().rev().map(inverse)).collect();
            states = turned(&base, &mut word);
        }
        let orbits = dice.orbits();
        // The pieces near the word, by the places where they stand, as far as they are whole at one.
        let tables = levels::tables(&ctx).unwrap();
        let place_of = |piece: usize| base.pose_of(piece).kidx().map(|k| tables.image(&ctx, piece, k));
        let mut on = std::collections::HashMap::new();
        on.extend((0..c600_kernel::PIECES).filter_map(|piece| Some((place_of(piece)?, piece as u32))));
        let near: Vec<u32> = (0..c600_kernel::PIECES as u32)
            .filter(|&piece| states.last().unwrap().pose_of(piece as usize) != base.pose_of(piece as usize))
            .collect();
        let mut closed = layers(&mut dice, 3, |dice| match near.len() {
            0 => 0,
            many => near[dice.below(many as u64) as usize],
        });
        let gone: Vec<(String, u32)> = closed
            .iter()
            .filter_map(|layer| {
                let lost = layer.places.iter().filter(|place| !on.contains_key(place));
                Some((layer.name.clone(), *lost.min()?))
            })
            .collect();
        if let Some((name, place)) = gone.first() {
            for policy in POLICIES {
                let locks = Locks::of(policy, kernel().protected_set(&orbits).unwrap(), closed.clone());
                let motion = Motion::Turns { context: &ctx, base: &base, word: &word[..0], end: End::Unknown };
                let Judged::Unjudged { lock: Closed::Layer { name: said, .. }, why } = locks.judge(motion).unwrap()
                else {
                    panic!("a place without a whole piece is judged, word {n}")
                };
                assert_eq!((&said, why.contains(&place.to_string())), (name, true), "{why}");
            }
            unjudged += 1;
        }
        closed.iter_mut().for_each(|layer| layer.places.retain(|place| on.contains_key(place)));
        let mut holds: Holds = closed.iter().map(|layer| held_by(layer, |place| on[&place])).collect();
        holds.extend(whole_orbits(&orbits));
        for policy in POLICIES {
            let right = slowly(&holds, policy, word.len(), |n, held| {
                let other = |piece: &&u32| states[n].pose_of(**piece as usize) != base.pose_of(**piece as usize);
                held.iter().filter(other).copied().collect()
            });
            let end = states.last().unwrap();
            let locks = Locks::of(policy, kernel().protected_set(&orbits).unwrap(), closed.clone());
            let moved: Vec<u32> = holds
                .iter()
                .cloned()
                .flat_map(|(_, pieces)| pieces)
                .filter(|&piece| end.pose_of(piece as usize) != base.pose_of(piece as usize))
                .collect();
            for end in [End::Unknown, End::At(end), End::Moved(&moved)] {
                let motion = Motion::Turns { context: &ctx, base: &base, word: &word, end };
                assert_eq!(locks.judge(motion).unwrap(), right, "{policy:?} {orbits:?}, word {n}");
            }
            if right.is_free() {
                free += 1
            } else {
                held += 1
            }
        }
    }
    assert!(free >= 8 && held >= 8 && unjudged >= 2, "{free} free, {held} held, {unjudged} not judged");
}

/// Every Rust file of the program, in the engine's crates and in the bridge's, as its path from the repository with its
/// text before its tests. A crate's files of tests are none of them.
fn program_files() -> Vec<(String, String)> {
    let repository = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut found = Vec::new();
    for crates in ["rust", "renderer/bridge"] {
        let crates = std::fs::read_dir(repository.join(crates)).unwrap().map(|entry| entry.unwrap().path().join("src"));
        let mut folders: Vec<_> = crates.filter(|sources| sources.is_dir()).collect();
        while let Some(folder) = folders.pop() {
            for path in std::fs::read_dir(folder).unwrap().map(|entry| entry.unwrap().path()) {
                let name = path.strip_prefix(&repository).unwrap().to_str().unwrap().replace('\\', "/");
                if name.ends_with("/tests") || name.ends_with("/tests.rs") {
                    continue;
                } else if path.is_dir() {
                    folders.push(path);
                } else if name.ends_with(".rs") {
                    let text = std::fs::read_to_string(path).unwrap();
                    found.push((name, text.split("#[cfg(test)]\nmod tests {").next().unwrap().to_owned()));
                }
            }
        }
    }
    found
}

/// Only the judge asks what is locked, in the whole program: no other file lets the kernel or the engine decide it, and
/// none reads the locked orbits to decide it by itself. Whoever wants to know calls [`CommandLayer::locks`] and asks
/// there, so that the layers are never forgotten. A new file in one of these lists needs its reason beside it.
#[test]
fn no_other_file_judges_what_is_locked() {
    let judges = (
        vec!["derive_strict(", ".protection(", ".checked_protection(", ".strict_protection(", ".piece_protection("],
        vec![
            "rust/c600-command/src/layer/locks.rs",
            // What the judge asks of the kernel.
            "rust/c600-kernel/src/lib.rs",
        ],
    );
    let sets = (
        vec![".protected_pieces(", ".protected()", "self.protected."],
        vec![
            // The layer's own state: what `locks()` is made of, and what an import puts in its place.
            "rust/c600-command/src/layer/lock_rows.rs",
            "rust/c600-command/src/layer/lifecycle.rs",
        ],
    );
    // The numbers of the orbits that are locked by themselves, written down or shown, never judged by.
    let numbers = (
        vec![".locked_orbits("],
        vec![
            // The `orbits` of an action in the journal, of a preview and of a mark, which a reader checks against them.
            "rust/c600-command/src/layer.rs",
            "rust/c600-command/src/layer/branches.rs",
            "rust/c600-command/src/layer/documents.rs",
            "rust/c600-command/src/layer/lifecycle.rs",
            "rust/c600-command/src/layer/marks.rs",
            "rust/c600-command/src/layer/preview.rs",
            // The readings of the orbits' own switches, and the counts that are kept until one of them changes.
            "rust/c600-command/src/layer/filter_preview.rs",
            "rust/c600-command/src/layer/filters.rs",
            "rust/c600-command/src/layer/piece.rs",
            "rust/c600-command/src/layer/roles.rs",
            "rust/c600-tools/src/kernel_rows.rs",
            "renderer/bridge/host/src/filters.rs",
            "renderer/bridge/host/src/lifecycle.rs",
            "renderer/bridge/host/src/lifecycle/import.rs",
            "renderer/bridge/host/src/roles.rs",
            // The key under which a turn's drawing is kept.
            "renderer/bridge/host/src/turns.rs",
        ],
    );
    let files = program_files();
    for (calls, mine) in [judges, sets, numbers] {
        for name in &mine {
            let (_, text) = files.iter().find(|(file, _)| file == name).unwrap_or_else(|| panic!("{name} is gone"));
            assert!(calls.iter().any(|call| text.contains(call)), "{name} asks no more and leaves the list");
        }
        for (name, text) in files.iter().filter(|(name, _)| !mine.contains(&name.as_str())) {
            for (at, line) in text.lines().enumerate().filter(|(_, line)| !line.trim_start().starts_with("//")) {
                // Without an argument it is what a value says of itself.
                let asked = |call: &&&str| {
                    line.match_indices(**call)
                        .any(|(from, call)| call != ".protection(" || !line[from + call.len()..].starts_with(')'))
                };
                if let Some(call) = calls.iter().find(asked) {
                    panic!("{name}:{} asks what is locked past the judge (`{call}`): {line}", at + 1);
                }
            }
        }
    }
}

/// What the judge takes for a word of 3,000 turns with 64 closed layers, from the first question on, which also lays out
/// what the layers hold: the longest of five, under each policy. The layers of the first case hold one piece that only the
/// last turn moves, so every turn is asked; those of the others hold as much as a layer may, one by one and by orbits, and
/// turns move all of it. In a release build: `cargo test --release -p c600-command --test locks -- --ignored --nocapture`.
#[test]
#[ignore = "a measurement, for a release build"]
fn a_long_word_is_judged_in_time_with_64_layers() {
    let (base, exact, mut dice) = (state_after(&Dice(8).word(40)), ctx(), Dice(9));
    let inside = |piece: usize, letter: i32| exact.model.in_sig(piece, (letter.unsigned_abs() as usize - 1) / 2);
    let far = (0..c600_kernel::PIECES).filter(|&piece| exact.model.orbit_id[piece] >= 0);
    let caps = |piece: usize| (0..GENERATORS / 2).filter(|&cap| exact.model.in_sig(piece, cap)).count();
    let far = far.min_by_key(|&piece| caps(piece)).unwrap();
    // Every turn that leaves the far place, in a random order and again and again, and one that does not.
    let mut letters: Vec<i32> = (1..=GENERATORS as i32).filter(|&letter| !inside(far, letter)).collect();
    for at in (1..letters.len()).rev() {
        letters.swap(at, dice.below(at as u64 + 1) as usize);
    }
    let last = (1..=GENERATORS as i32).find(|&letter| inside(far, letter)).unwrap();
    let word: Vec<i32> = letters.iter().copied().cycle().take(2_999).chain([last]).collect();
    let layer = |n: usize, places: Vec<u32>, pieces: Vec<u32>, orbits: Vec<usize>| {
        let (record, name) = (format!("lock/{}", n + 1), format!("layer {n}"));
        ClosedLayer { record, version: 1, name, places, pieces, orbits, fault: None }
    };
    let many = |dice: &mut Dice, count: usize| -> Vec<u32> {
        let mut some: Vec<u32> = (0..2 * count).map(|_| dice.below(c600_kernel::PIECES as u64) as u32).collect();
        some.sort_unstable();
        some.dedup();
        some.truncate(count);
        some
    };
    let cases: [(&str, Vec<ClosedLayer>); 3] = [
        (
            "one piece each, moved by the last turn",
            (0..64).map(|n| layer(n, vec![far as u32], vec![], vec![])).collect(),
        ),
        (
            "4,096 places and pieces each",
            (0..64).map(|n| layer(n, many(&mut dice, 2_048), many(&mut dice, 2_048), vec![])).collect(),
        ),
        ("every orbit each", (0..64).map(|n| layer(n, vec![], vec![], (0..ORBITS).collect())).collect()),
    ];
    let kernel = kernel();
    let recipe = kernel.word(&word.iter().map(|&letter| letter.into()).collect::<Vec<i64>>()).unwrap();
    let effect = kernel.effect(&recipe).unwrap();
    let mut longest = std::time::Duration::ZERO;
    for (what, layers) in cases {
        for policy in POLICIES {
            let mut took = std::time::Duration::ZERO;
            for _ in 0..5 {
                let locks = Locks::of(policy, ProtectedSet::none(), layers.clone());
                let asked = std::time::Instant::now();
                let judged =
                    locks.judge(Motion::Word { kernel: &kernel, base: &base, recipe: &recipe, effect: &effect });
                took = took.max(asked.elapsed());
                assert_eq!(judged.unwrap().touched().as_array().map(<[_]>::len), Some(64));
            }
            println!("{what}, {policy:?}: {took:?}");
            longest = longest.max(took);
        }
    }
    println!("the longest: {longest:?}");
    assert!(cfg!(debug_assertions) || longest < std::time::Duration::from_millis(50), "{longest:?}");
}
