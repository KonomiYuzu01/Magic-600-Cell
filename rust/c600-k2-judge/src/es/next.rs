//! Which preview was the first in the next orbit. Of a preview the record has the digest of its word and none of its letters. So what it
//! moves is known where the journal has the same word: in an action, also in one that was taken back, or as a macro that was saved.
use super::*;
use std::cell::OnceCell;

/// Where a preview belongs that came after the commit that finished an orbit.
pub(super) enum Place {
    /// It moves pieces of open orbits and of no finished one: those that it moves, first the ones on which it is one factor.
    Next(Vec<usize>),
    /// It moves no open orbit, or it is one factor on a finished orbit and moves the open ones only in passing.
    Elsewhere,
    /// The reason why nobody knows.
    Unknown(String),
}

/// A word of the journal: the action that played it, its letters, and what it does, which is found once and only for a word that was
/// previewed.
struct Known<'a> {
    number: Option<u64>,
    letters: &'a Value,
    effect: OnceCell<Check<Work>>,
}

/// The words of the journal by their digest, and the order in which its commits stood.
pub(super) struct Words<'a> {
    model: &'a Model,
    walk: &'a Walk,
    history: &'a History<'a>,
    known: BTreeMap<String, Known<'a>>,
}

impl<'a> Words<'a> {
    pub fn new(unit: &Unit<'a>, model: &'a Model, walk: &'a Walk, history: &'a History<'a>) -> Self {
        let mut known = BTreeMap::new();
        let mut add = |word: String, number, letters| { known.entry(word).or_insert(Known { number, letters, effect: OnceCell::new() }); };
        for e in unit.entries() {
            let (Ok(word), Some(steps)) = (s(e, "literal"), e.get("steps")) else { continue };
            add(word.to_owned(), n(e, "number").ok(), steps);
        }
        let records = unit.entries().filter_map(|e| e.get("records")?.as_object()).flatten();
        for letters in records.filter(|(name, _)| name.starts_with("macro/")).filter_map(|(_, record)| record.get("value")) {
            if let Ok(word) = mechanics::letters(letters) { add(labels_hash(&word), None, letters); }
        }
        Self { model, walk, history, known }
    }

    /// Whether a preview was made where the commit stood that finished an orbit, and no later one that moved a finished orbit.
    fn stood(&self, preview: &Preview, commit: u64, open: &[usize]) -> Check<bool> {
        let (_, &top) = self.history.tops.range(..=n(preview.row, "order")?).next_back().ok_or(Unprovable)?;
        let (_, last) = self.history.below.get(&top).ok_or(Unprovable)?;
        if last.get("after") != preview.row.get("state") { return Ok(false) }
        let mut at = top;
        while at > commit {
            let moved = &self.walk.work(at).ok_or(Unprovable)?.moved;
            if self.walk.orbits.keys().any(|orbit| moved.contains_key(orbit) && !open.contains(orbit)) { return Ok(false) }
            (at, _) = self.history.below[&at];
        }
        Ok(at == commit)
    }

    /// Where a preview belongs after the commit that finished an orbit, while these orbits of the bar are `open`.
    pub fn place(&self, preview: &Preview, commit: u64, open: &[usize]) -> Place {
        if n(preview.row, "actions") == Ok(0) { return Place::Elsewhere }
        let Some(word) = s(preview.row, "last").ok().and_then(|word| self.known.get(word)) else {
            return Place::Unknown("the journal has its word nowhere".to_owned())
        };
        let played = word.number.and_then(|number| self.walk.work(number));
        let effect = || word.effect.get_or_init(|| self.model.effect(word.letters, self.walk.orbits.keys())).as_ref().ok();
        let Some(work) = played.or_else(effect) else { return Place::Unknown("its word cannot be played".to_owned()) };
        let moved = self.walk.orbits.keys().filter(|orbit| work.moved.contains_key(orbit));
        let (mut next, done): (Vec<usize>, Vec<usize>) = moved.partition(|orbit| open.contains(orbit));
        let factor = |orbit: &usize| work.factors.iter().any(|step| step.contains(orbit));
        if next.is_empty() || done.iter().any(factor) && !next.iter().any(factor) { return Place::Elsewhere }
        if let Some(orbit) = done.first() { return Place::Unknown(format!("it moves the finished orbit {orbit} as well as the open orbit {}", next[0])) }
        if self.stood(preview, commit, open) != Ok(true) {
            return Place::Unknown("on the state that it was made on, that commit did not stand or a later one had moved a finished orbit".to_owned())
        }
        next.sort_by_key(|orbit| (!factor(orbit), std::cmp::Reverse(work.moved[orbit])));
        Place::Next(next)
    }
}
