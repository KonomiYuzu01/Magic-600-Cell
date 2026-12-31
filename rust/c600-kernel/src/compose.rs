//! The net map of a word, composed: KN2.9's fast path for the words that a solver writes, one seed in many setups. The
//! result is the product of every literal letter in its place, as the letters played one after another give it; only
//! the order in which the product is multiplied out differs. `tests/compose.rs` is KN2.9's agreement test.
//!
//! - A stretch of letters that stands several times in the word is played once, and its net map stands for it in every
//!   place. Which stretches are tried is a guess that decides the speed alone: a place counts only where all its
//!   letters are the stretch's.
//! - What is left can be cut into parts for several threads. Each part is played from the identity, and the maps are
//!   multiplied in the word's order.
//! - Nothing here is kept: the maps of the stretches end with the word (KN2.9, KN7.8). No protection is judged here:
//!   Strict reads the literal letters themselves (KN2.7).

use std::num::NonZeroUsize;
use std::ops::Range;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{mpsc, Mutex, PoisonError};
use std::thread;

use crate::engine::{apply, net_from_map, Net};
use crate::model::{Model, SLOTS};

/// Two places are compared from this many equal letters on, so no shorter stretch is found.
const WINDOW: usize = 8;
/// A stretch is worth its map when its other places hold this many letters at least.
const SPARED: usize = 256;
/// The most stretches that one word is searched for, those that spare the most letters first.
const STRETCHES: usize = 32;
/// The most letters between two looks at whether the work goes on.
const LETTERS: usize = 128;
/// The least work, counted in letters, that a thread is started for.
const SHARE: usize = 512;

const NONE: u32 = u32::MAX;

/// A part of a word: letters that are played, or a place of a stretch whose map is at hand.
struct Part {
    letters: Range<usize>,
    stretch: Option<usize>,
    /// For how many letters the caller is asked before this part.
    asks: usize,
}

/// What a word is played with: its letters, and the maps of its stretches.
struct Play<'a> {
    model: &'a Model,
    word: &'a [i32],
    nets: &'a [Net],
}

/// Plays `word` on `map`. `go_on` is asked on this thread, once for each letter, before it is played there; once it says
/// no, the work ends within a few letters on every thread, `map` holds no result and the answer is `false`.
pub(crate) fn play(
    model: &Model,
    word: &[i32],
    map: &mut Vec<i32>,
    threads: NonZeroUsize,
    go_on: &mut dyn FnMut() -> bool,
) -> bool {
    let stretches = stretches(word);
    let mut nets = Vec::with_capacity(stretches.len());
    for places in &stretches {
        // The first place's letters are asked for here, where they are played.
        let mut net = (0..SLOTS as i32).collect();
        let parts = letters(places[0].clone()).collect::<Vec<_>>();
        if !(Play { model, word, nets: &[] }).run(&parts, &mut net, threads, go_on) {
            return false;
        }
        nets.push(net_from_map(&net));
    }
    let mut places: Vec<(Range<usize>, usize, bool)> = Vec::new();
    for (stretch, found) in stretches.into_iter().enumerate() {
        places.extend(found.into_iter().enumerate().map(|(n, place)| (place, stretch, n == 0)));
    }
    places.sort_unstable_by_key(|(place, ..)| place.start);
    let (mut parts, mut at) = (Vec::new(), 0);
    for (place, stretch, first) in places {
        parts.extend(letters(at..place.start));
        at = place.end;
        let asks = if first { 0 } else { place.len() };
        parts.push(Part { letters: place, stretch: Some(stretch), asks });
    }
    parts.extend(letters(at..word.len()));
    Play { model, word, nets: &nets }.run(&parts, map, threads, go_on)
}

/// The parts of letters that are played one by one.
fn letters(range: Range<usize>) -> impl Iterator<Item = Part> {
    let end = range.end;
    range.step_by(LETTERS).map(move |at| {
        let letters = at..end.min(at + LETTERS);
        Part { asks: letters.len(), letters, stretch: None }
    })
}

impl Play<'_> {
    fn part(&self, part: &Part, map: &mut [i32], scratch: &mut Vec<i32>) {
        match part.stretch {
            Some(stretch) => apply(map, &self.nets[stretch].0, &self.nets[stretch].1, scratch),
            None => {
                for &m in &self.word[part.letters.clone()] {
                    let (source, destination) = self.model.pairs(m);
                    apply(map, source, destination, scratch);
                }
            }
        }
    }

    /// The work of a part, counted in letters.
    fn work(&self, part: &Part) -> usize {
        match part.stretch {
            Some(stretch) => 1 + self.nets[stretch].0.len() / self.model.pairs(1).0.len().max(1),
            None => part.letters.len(),
        }
    }

    /// The parts in shares of about the same work, in order, one for each thread that is worth its start.
    fn shares<'a>(&self, parts: &'a [Part], threads: NonZeroUsize) -> Vec<&'a [Part]> {
        let whole: usize = parts.iter().map(|part| self.work(part)).sum();
        let shares = threads.get().min(whole / SHARE).max(1);
        let (mut cut, mut from, mut done) = (Vec::with_capacity(shares), 0, 0);
        for (at, part) in parts.iter().enumerate() {
            done += self.work(part);
            if done * shares >= whole * (cut.len() + 1) || at + 1 == parts.len() {
                cut.push(&parts[from..=at]);
                from = at + 1;
            }
        }
        cut
    }

    /// Plays `parts` on `map`, as [`play`] says.
    fn run(&self, parts: &[Part], map: &mut Vec<i32>, threads: NonZeroUsize, go_on: &mut dyn FnMut() -> bool) -> bool {
        let shares = self.shares(parts, threads);
        let (stopped, next) = (AtomicBool::new(false), AtomicUsize::new(1));
        let made: Vec<Mutex<Option<Vec<i32>>>> = shares.iter().map(|_| Mutex::new(None)).collect();
        // One share from the identity. `ask` is told of each part before it is played.
        let share = |parts: &[Part], ask: &mut dyn FnMut(usize) -> bool| {
            let (mut map, mut scratch) = ((0..SLOTS as i32).collect::<Vec<i32>>(), Vec::new());
            for part in parts {
                if !ask(part.asks) {
                    return None;
                }
                self.part(part, &mut map, &mut scratch);
            }
            Some(map)
        };
        let shares = &shares;
        // The shares after the first are taken by whoever is free, so a thread that does not start is not missed.
        let take = |ask: &mut dyn FnMut(usize) -> bool| loop {
            let index = next.fetch_add(1, Ordering::Relaxed);
            let Some(parts) = shares.get(index) else { return true };
            let Some(map) = share(parts, ask) else { return false };
            *made[index].lock().unwrap_or_else(PoisonError::into_inner) = Some(map);
        };
        let whole = thread::scope(|scope| {
            let (tell, told) = mpsc::channel::<usize>();
            for _ in 1..shares.len() {
                let (tell, take, stopped) = (tell.clone(), &take, &stopped);
                let mut ask = move |asks: usize| !stopped.load(Ordering::Relaxed) && tell.send(asks).is_ok();
                if thread::Builder::new().spawn_scoped(scope, move || take(&mut ask)).is_err() {
                    break;
                }
            }
            drop(tell);
            // Asks for this thread's letters and for those that the others have begun meanwhile.
            let mut ask = |asks: usize| (0..told.try_iter().sum::<usize>() + asks).all(|_| go_on());
            let mut scratch = Vec::new();
            let mine = shares.first().is_none_or(|parts| {
                parts.iter().all(|part| {
                    let on = ask(part.asks);
                    if on {
                        self.part(part, map, &mut scratch);
                    }
                    on
                })
            });
            let on = mine && take(&mut ask) && told.iter().all(|asks| (0..asks).all(|_| go_on()));
            stopped.store(!on, Ordering::Relaxed);
            on
        });
        if !whole {
            return false;
        }
        for made in made.into_iter().skip(1) {
            let made = made.into_inner().unwrap_or_else(PoisonError::into_inner).expect("every share was played");
            // What stands in a slot after the share stood before it in the slot that the share's map names.
            *map = made.into_iter().map(|slot| map[slot as usize]).collect();
        }
        true
    }
}

/// The stretches of `word` that stand in several places, with all their places in the word's order: no two places
/// overlap, and all places of a stretch hold the same letters.
fn stretches(word: &[i32]) -> Vec<Vec<Range<usize>>> {
    if word.len() < WINDOW + SPARED {
        return Vec::new();
    }
    let windows = Windows::of(word);
    let mut tried = windows.tried();
    // The most spared first; the earlier one of two that spare the same.
    tried.sort_unstable_by_key(|(first, length)| (std::cmp::Reverse((windows.count(*first) - 1) * length), *first));
    let mut taken = vec![false; word.len()];
    let mut found = Vec::new();
    for (first, length) in tried.into_iter().take(STRETCHES) {
        if (windows.count(first) - 1) * length < SPARED {
            break;
        }
        let mut places: Vec<Range<usize>> = Vec::new();
        let mut at = Some(first);
        while let Some(start) = at {
            at = windows.next(start);
            let place = start..start + length;
            let free = place.end <= word.len() && !taken[place.start] && !taken[place.end - 1];
            if free && word[place.clone()] == word[first..first + length] && !taken[place.clone()].contains(&true) {
                taken[place.clone()].fill(true);
                places.push(place);
            }
        }
        if places.len().saturating_sub(1) * length < SPARED {
            places.into_iter().for_each(|place| taken[place].fill(false));
        } else {
            found.push(places);
        }
    }
    found
}

/// Where each window of [`WINDOW`] letters stands again.
struct Windows {
    /// By window: the first one with the same letters.
    first: Vec<u32>,
    /// By window: the next one with the same letters.
    next: Vec<u32>,
    /// By first window: how many there are.
    count: Vec<u32>,
}

impl Windows {
    fn of(word: &[i32]) -> Windows {
        /// An odd factor, so that no letter's part of the sum is lost.
        const FACTOR: u64 = 0x9E37_79B9_7F4A_7C15;
        let windows = word.len() + 1 - WINDOW;
        let bits = (2 * windows).next_power_of_two().trailing_zeros();
        let mut table = vec![NONE; 1 << bits];
        let mut last = vec![NONE; windows];
        let mut made = Windows { first: vec![NONE; windows], next: vec![NONE; windows], count: vec![0; windows] };
        let leaving = (1..WINDOW).fold(1u64, |power, _| power.wrapping_mul(FACTOR));
        let enter = |sum: u64, letter: i32| sum.wrapping_mul(FACTOR).wrapping_add(letter as i64 as u64);
        let mut sum = word[..WINDOW - 1].iter().fold(0, |sum, &letter| enter(sum, letter));
        for at in 0..windows {
            sum = enter(sum, word[at + WINDOW - 1]);
            let mut place = (sum.wrapping_mul(FACTOR) >> (64 - bits)) as usize;
            // Half the table stays free, so the search ends.
            let first = loop {
                match table[place] {
                    NONE => {
                        table[place] = at as u32;
                        break at;
                    }
                    held if word[held as usize..][..WINDOW] == word[at..at + WINDOW] => break held as usize,
                    _ => place = (place + 1) & (table.len() - 1),
                }
            };
            made.first[at] = first as u32;
            made.count[first] += 1;
            if first != at {
                made.next[last[first] as usize] = at as u32;
            }
            last[first] = at as u32;
            sum = sum.wrapping_sub(leaving.wrapping_mul(word[at] as i64 as u64));
        }
        made
    }

    fn count(&self, at: usize) -> usize {
        self.count[self.first[at] as usize] as usize
    }

    fn next(&self, at: usize) -> Option<usize> {
        Some(self.next[at]).filter(|&next| next != NONE).map(|next| next as usize)
    }

    /// The stretches that are worth a try, each by its first place and its length: from a window that stands more often
    /// than the one before it, as far as the windows stand at least as often. So a seed ends where its setups begin to
    /// differ, whatever it repeats inside.
    fn tried(&self) -> Vec<(usize, usize)> {
        let windows = self.first.len();
        let mut until = vec![windows; windows];
        let mut open: Vec<usize> = Vec::new();
        for at in 0..windows {
            while let Some(before) = open.pop_if(|before| self.count(*before) > self.count(at)) {
                until[before] = at;
            }
            open.push(at);
        }
        (0..windows)
            .filter(|&at| self.first[at] as usize == at && self.count(at) > 1)
            .filter(|&at| at == 0 || self.count(at - 1) < self.count(at))
            .map(|at| (at, until[at] - at + WINDOW - 1))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::stretches;

    fn drawn(seed: u64, length: usize) -> Vec<i32> {
        let mut state = seed;
        let mut letter = || {
            state = state.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
            match (state >> 33) as i32 % 2_400 {
                m if m < 1_200 => m + 1,
                m => 1_199 - m,
            }
        };
        (0..length).map(|_| letter()).collect()
    }

    /// `seed` in `count` setups, and how many letters the setups have in all.
    fn conjugates(seed: &[i32], count: u64) -> (Vec<i32>, usize) {
        let (mut word, mut setups) = (Vec::new(), 0);
        for n in 0..count {
            let setup = drawn(1_000 + n, n as usize % 11);
            setups += 2 * setup.len();
            word.extend(&setup);
            word.extend(seed);
            word.extend(setup.iter().rev().map(|m| -m));
        }
        (word, setups)
    }

    /// The places of the stretches, checked for what [`super::stretches`] says of them.
    fn places(word: &[i32]) -> usize {
        let mut taken = vec![false; word.len()];
        let mut covered = 0;
        for places in stretches(word) {
            assert!(places.len() > 1);
            for place in places.clone() {
                assert_eq!(word[place.clone()], word[places[0].clone()]);
                covered += place.len();
                for at in place {
                    assert!(!std::mem::replace(&mut taken[at], true), "two places overlap");
                }
            }
        }
        covered
    }

    /// The agreement test says nothing if no stretch is found, so this one looks at what is found: the whole seed in
    /// each of its places, also when the seed repeats letters of its own.
    #[test]
    fn a_seed_is_found_in_all_its_setups() {
        let plain = drawn(1, 60);
        let inner = [drawn(2, 9), drawn(3, 12).repeat(5), drawn(4, 9)].concat();
        for seed in [plain, inner] {
            let (word, setups) = conjugates(&seed, 150);
            assert!(places(&word) + setups >= word.len(), "{} of {}", places(&word), word.len() - setups);
        }
        // Two seeds by turns are two stretches.
        let (first, second) = (drawn(5, 40), drawn(6, 70));
        let word: Vec<i32> = (0..60)
            .flat_map(|n| [drawn(100 + n, 5), if n % 3 == 0 { first.clone() } else { second.clone() }].concat())
            .collect();
        assert_eq!((places(&word), stretches(&word).len()), (20 * 40 + 40 * 70, 2));
    }

    #[test]
    fn a_word_without_a_repeat_has_no_stretch() {
        assert!(stretches(&drawn(9, 5_000)).is_empty());
        assert!(stretches(&[]).is_empty());
        assert!(stretches(&drawn(9, 100).repeat(2)).is_empty(), "it would spare too little");
        // Words that are one letter or a short turn again and again hold themselves in places that overlap.
        for word in [vec![7; 3_000], [5, -9].repeat(2_000), drawn(8, 9).repeat(400)] {
            places(&word);
        }
    }
}
