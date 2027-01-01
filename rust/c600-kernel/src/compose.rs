//! The net map of a word, composed: KN2.9's fast path for the words that a solver writes, one seed in many setups. The
//! result is the product of every literal letter in its place, as the letters played one after another give it; only
//! the order in which the product is multiplied out differs. `tests/compose.rs` is KN2.9's agreement test.
//!
//! - A stretch of letters that stands several times in the word is played once, and its net map stands for it in every
//!   place. Which stretches are tried is a guess that decides the speed alone: a place counts only where all its
//!   letters are the stretch's.
//! - Nothing here is kept: the maps of the stretches end with the word (KN2.9, KN7.8). No protection is judged here:
//!   Strict reads the literal letters themselves (KN2.7).

use std::ops::Range;

use crate::engine::{apply, net_from_map};
use crate::model::{Model, SLOTS};

/// Two places are compared from this many equal letters on, so no shorter stretch is found.
const WINDOW: usize = 8;
/// A stretch is worth its map when its other places hold this many letters at least.
const SPARED: usize = 256;
/// The most stretches that one word is searched for, those that spare the most letters first.
const STRETCHES: usize = 32;
/// How often the search checks `go_on` while indexing and scanning windows.
const CHECK_STRIDE: usize = 256;

const NONE: u32 = u32::MAX;

/// Checks `go_on` during the stretch search, counting yeses so `play` still asks once per letter in all.
struct Ask<'a> {
    go_on: &'a mut dyn FnMut() -> bool,
    asked: usize,
    limit: usize,
}

impl Ask<'_> {
    fn check(&mut self) -> bool {
        if self.asked >= self.limit {
            return true;
        }
        if !(self.go_on)() {
            return false;
        }
        self.asked += 1;
        true
    }
}

/// Plays `word` on `map`. `go_on` is asked once for each letter, and before the letter is played; once it says no, the
/// answer is `false` and `map` holds no result.
pub(crate) fn play(model: &Model, word: &[i32], map: &mut [i32], go_on: &mut dyn FnMut() -> bool) -> bool {
    let Some((found_stretches, mut credit)) = stretches(word, go_on) else {
        return false;
    };
    let mut remaining = word.len();
    let mut toggle = false;
    let mut step = || {
        let take_credit = credit > 0 && (toggle || remaining <= credit);
        remaining -= 1;
        toggle = !toggle;
        if take_credit {
            credit -= 1;
            true
        } else {
            go_on()
        }
    };
    let (mut nets, mut places) = (Vec::new(), Vec::new());
    for (stretch, found) in found_stretches.into_iter().enumerate() {
        let mut net: Vec<i32> = (0..SLOTS as i32).collect();
        if !letters(model, &word[found[0].clone()], &mut net, &mut step) {
            return false;
        }
        nets.push(net_from_map(&net));
        places.extend(found.into_iter().enumerate().map(|(n, place)| (place, stretch, n == 0)));
    }
    places.sort_unstable_by_key(|(place, ..)| place.start);
    let (mut at, mut moved) = (0, Vec::new());
    for (place, stretch, first) in places {
        // The first place's letters were asked for where they were played.
        if !letters(model, &word[at..place.start], map, &mut step) || !first && !place.clone().all(|_| step()) {
            return false;
        }
        apply(map, &nets[stretch].0, &nets[stretch].1, &mut moved);
        at = place.end;
    }
    letters(model, &word[at..], map, &mut step)
}

/// [`play`], turn by turn.
fn letters(model: &Model, word: &[i32], map: &mut [i32], go_on: &mut dyn FnMut() -> bool) -> bool {
    let mut scratch = Vec::new();
    for &m in word {
        if !go_on() {
            return false;
        }
        let (source, destination) = model.pairs(m);
        apply(map, source, destination, &mut scratch);
    }
    true
}

/// The stretches of `word` that stand in several places, with all their places in the word's order: no two places
/// overlap, and all places of a stretch hold the same letters. Returns `None` once `go_on` says no.
fn stretches(word: &[i32], go_on: &mut dyn FnMut() -> bool) -> Option<(Vec<Vec<Range<usize>>>, usize)> {
    if word.len() < WINDOW + SPARED {
        return Some((Vec::new(), 0));
    }
    let mut ask = Ask { go_on, asked: 0, limit: word.len() };
    if !ask.check() {
        return None;
    }
    let windows = Windows::of(word, &mut ask)?;
    let mut tried = windows.tried(&mut ask)?;
    // The most spared first; the earlier one of two that spare the same.
    tried.sort_unstable_by_key(|(first, length)| (std::cmp::Reverse((windows.count(*first) - 1) * length), *first));
    let mut taken = vec![false; word.len()];
    let mut found = Vec::new();
    for (first, length) in tried.into_iter().take(STRETCHES) {
        if !ask.check() {
            return None;
        }
        if (windows.count(first) - 1) * length < SPARED {
            break;
        }
        let mut places: Vec<Range<usize>> = Vec::new();
        let mut at = Some(first);
        let mut steps = 0usize;
        while let Some(start) = at {
            steps += 1;
            if steps & (CHECK_STRIDE - 1) == 0 && !ask.check() {
                return None;
            }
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
    Some((found, ask.asked))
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
    fn of(word: &[i32], ask: &mut Ask<'_>) -> Option<Windows> {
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
            if at & (CHECK_STRIDE - 1) == CHECK_STRIDE - 1 && !ask.check() {
                return None;
            }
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
        Some(made)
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
    fn tried(&self, ask: &mut Ask<'_>) -> Option<Vec<(usize, usize)>> {
        let windows = self.first.len();
        let mut until = vec![windows; windows];
        let mut open: Vec<usize> = Vec::new();
        for at in 0..windows {
            if at & (CHECK_STRIDE - 1) == CHECK_STRIDE - 1 && !ask.check() {
                return None;
            }
            while let Some(before) = open.pop_if(|before| self.count(*before) > self.count(at)) {
                until[before] = at;
            }
            open.push(at);
        }
        let mut out = Vec::new();
        for at in 0..windows {
            if at & (CHECK_STRIDE - 1) == CHECK_STRIDE - 1 && !ask.check() {
                return None;
            }
            if self.first[at] as usize == at
                && self.count(at) > 1
                && (at == 0 || self.count(at - 1) < self.count(at))
            {
                out.push((at, until[at] - at + WINDOW - 1));
            }
        }
        Some(out)
    }
}

#[cfg(test)]
mod tests {
    fn stretches(word: &[i32]) -> Vec<Vec<std::ops::Range<usize>>> {
        super::stretches(word, &mut || true).unwrap().0
    }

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

    #[test]
    fn a_search_for_stretches_stops_before_playing_letters() {
        let assets = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
        let model = crate::model::Model::load(&assets).unwrap();
        let plain = drawn(9, 5_000);
        let (repeated, _) = conjugates(&drawn(1, 60), 150);
        let start: Vec<i32> = (0..super::SLOTS as i32).collect();
        for (name, word) in [("plain", &plain), ("repeated", &repeated)] {
            for last in [2usize, 10] {
                let mut map = start.clone();
                let mut asked = 0;
                let ok = super::play(&model, word, &mut map, &mut || {
                    asked += 1;
                    asked < last
                });
                assert!(!ok, "{name} last={last}");
                assert_eq!(asked, last, "{name} last={last}");
                assert_eq!(
                    map, start,
                    "point 8: stretches search must stop before playing letters ({name}, last={last})"
                );
            }
        }
    }
}
