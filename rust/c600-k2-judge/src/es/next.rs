//! Which preview was the first in the next orbit. Of a preview the record has the digest of its word and none of its letters. So what it
//! moves is known where the journal has the same word: in an action, also in one that was taken back, or as a macro that was saved.
use super::*;

/// Where a preview belongs that came after the commit that finished an orbit.
pub(super) enum Place {
    /// It moves pieces of open orbits and of no finished one: those that it moves, first the ones on which it is one factor.
    Next(Vec<usize>),
    /// It moves no open orbit, or it is one factor on a finished orbit and moves the open ones only in passing.
    Elsewhere,
    /// The reason why nobody knows.
    Unknown(String),
}

/// The words of the journal by their digest: the action that played one, and its letters.
pub(super) struct Words<'a> {
    model: &'a Model,
    walk: &'a Walk,
    known: BTreeMap<String, (Option<u64>, &'a Value)>,
}

impl<'a> Words<'a> {
    pub fn new(unit: &Unit<'a>, model: &'a Model, walk: &'a Walk) -> Self {
        let mut known = BTreeMap::new();
        for e in unit.entries() {
            let (Ok(word), Some(steps)) = (s(e, "literal"), e.get("steps")) else { continue };
            known.entry(word.to_owned()).or_insert((n(e, "number").ok(), steps));
        }
        let records = unit.entries().filter_map(|e| e.get("records")?.as_object()).flatten();
        for letters in records.filter(|(name, _)| name.starts_with("macro/")).filter_map(|(_, record)| record.get("value")) {
            if let Ok(word) = mechanics::letters(letters) { known.entry(labels_hash(&word)).or_insert((None, letters)); }
        }
        Self { model, walk, known }
    }

    /// Where a preview belongs while these orbits of the bar are `open`.
    pub fn place(&self, preview: &Preview, open: &[usize]) -> Place {
        if n(preview.row, "actions") == Ok(0) { return Place::Elsewhere }
        let Some(&(number, letters)) = s(preview.row, "last").ok().and_then(|word| self.known.get(word)) else {
            return Place::Unknown("the journal has its word nowhere".to_owned())
        };
        let own;
        let work = match number.and_then(|number| self.walk.work(number)) {
            Some(work) => work,
            None => match self.model.effect(letters, self.walk.orbits.keys()) {
                Ok(work) => { own = work; &own }
                Err(_) => return Place::Unknown("its word cannot be played".to_owned()),
            },
        };
        let moved = self.walk.orbits.keys().filter(|orbit| work.moved.contains_key(orbit));
        let (mut next, done): (Vec<usize>, Vec<usize>) = moved.partition(|orbit| open.contains(orbit));
        let factor = |orbit: &usize| work.factors.iter().any(|step| step.contains(orbit));
        if next.is_empty() || done.iter().any(factor) && !next.iter().any(factor) { return Place::Elsewhere }
        if let Some(orbit) = done.first() { return Place::Unknown(format!("it moves the finished orbit {orbit} as well as the open orbit {}", next[0])) }
        next.sort_by_key(|orbit| (!factor(orbit), std::cmp::Reverse(work.moved[orbit])));
        Place::Next(next)
    }
}
