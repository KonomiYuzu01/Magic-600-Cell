//! The locks (ADR-D01.65; the round of the ADR changes): the one question that every change of the puzzle is asked
//! before it is made, against a slow judge that is written plainly here: it turns letter by letter and looks at every
//! sticker, or with Jumble on at every pose, that a lock holds.

use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};

use c600_command::layer::locks::{Closed, End, Judged, Locks, Motion, Touch, TOLD};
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
        let mut orbits: Vec<usize> =
            moved.iter().filter_map(|&piece| usize::try_from(self::pieces()[piece as usize].0).ok()).collect();
        orbits.sort_unstable();
        orbits.dedup();
        touches.push(Touch {
            lock: lock.clone(),
            step: (policy == ProtectionMode::Strict).then_some(step as u64),
            pieces: moved.iter().copied().take(TOLD).collect(),
            more: moved.len().saturating_sub(TOLD) as u64,
            orbits,
        });
    }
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
    let (mut free, mut held) = (0, 0);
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
        for policy in POLICIES {
            let right = slowly(&whole_orbits(&orbits), policy, word.len(), |n, held| {
                let other = |piece: &&u32| states[n].pose_of(**piece as usize) != base.pose_of(**piece as usize);
                held.iter().filter(other).copied().collect()
            });
            let end = states.last().unwrap();
            let locks = locked(policy, &orbits);
            let moved: Vec<u32> = whole_orbits(&orbits)
                .into_iter()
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
    assert!(free >= 8 && held >= 8, "{free} free, {held} held");
}

/// Only the judge asks what is locked: no other file of the layer lets the kernel or the engine decide it. The readers
/// of a stored file (`replay.rs`, `layer/earlier.rs`) change no puzzle and judge by what the file says.
#[test]
fn no_other_file_of_the_layer_judges() {
    let asks = [
        "derive_strict(",
        ".protection(",
        "checked_protection(",
        "strict_protection(",
        "piece_protection(",
        "jumble::protected_pieces(",
    ];
    // What a kernel row of a program with Jumble on may not move; it changes no puzzle.
    let tool = "self.twists.as_ref().map_or_else(Vec::new, |twists| jumble::protected_pieces(twists";
    for (name, bytes) in c600_command::SOURCES {
        let source = std::str::from_utf8(bytes).unwrap();
        let mine = name.ends_with("layer/locks.rs") || name.ends_with("/store.rs");
        if !name.starts_with("c600-command/src") || name.contains("/bin/") || name.ends_with("/replay.rs") || mine {
            continue;
        }
        for (at, line) in source.lines().enumerate().filter(|(_, line)| !line.trim_start().starts_with("//")) {
            if let Some(ask) = asks.iter().find(|ask| line.contains(**ask) && !line.contains(tool)) {
                panic!("{name}:{} judges by itself (`{ask}`): {line}", at + 1);
            }
        }
    }
}
