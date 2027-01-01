//! A film of a solve: the states that it went through, for a record's pane and for pictures. It is made on another
//! thread from a history that does not change any more, so it reaches neither the live layer nor its store.
//!
//! What a turn with Jumble off does to the labels does not depend on anything else, so those turns are played on bare
//! labels ([`Tape`]): about eight microseconds each, against about twelve milliseconds for an action that the layer
//! replays. Such labels are only what the history says when their digest is the one that it wrote ([`Tape::written`]);
//! who gives them out compares it. Once Jumble was on, the layer replays the history.

use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;
use std::sync::Arc;

use c600_jumble::levels::{derive_flat, Base, Derivation as Poses};
use c600_jumble::{q5::transpose, rotation, twist::Twist};
use c600_kernel::{Derivation, Kernel, ProtectedSet, ProtectionMode};

use crate::replay::{PositionState as State, MAX_POSITIONS, STOP_TURN_LIMIT};
use crate::twist::Twists;
use crate::{CommandLayer, MemoryStore, Secret, SharedHistory, Table, Transaction, TransactionKind as Kind};

/// What a film takes from the layer beside the history, so that another thread can read that.
#[derive(Clone)]
pub struct FilmSource {
    kernel: Arc<Kernel>,
    twists: Option<Twists>,
    /// The present solve after each action that changed it.
    present: Arc<[(u64, u64)]>,
    /// How many actions there were. A later one is not in the film.
    actions: u64,
}

/// The actions of a session up to one moment, and what is needed to play them.
#[derive(Clone)]
pub struct FilmInputs {
    history: SharedHistory,
    source: FilmSource,
}

/// A moment inside a film: after the first `turns` turns of the action `entry`, or after all of them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct FilmPlace {
    pub entry: u64,
    pub turns: usize,
}

impl FilmPlace {
    /// After the whole action.
    pub fn after(entry: u64) -> FilmPlace {
        FilmPlace { entry, turns: usize::MAX }
    }

    pub fn is_after(self) -> bool {
        self.turns == usize::MAX
    }
}

/// All turns of a session with Jumble off up to one action, in the order in which they were made: undone ones backwards.
/// A moment is the number of turns before it.
pub struct Tape {
    kernel: Arc<Kernel>,
    start: Arc<[i32]>,
    letters: Vec<i32>,
    /// The moment after each action, and the digest that the history wrote then; the first is the session's start.
    ends: Vec<usize>,
    digests: Vec<String>,
}

/// An action that moved the head: the step before it, the one at which it left the solve, and its own turns on the tape.
struct Step {
    before: u64,
    at: u64,
    letters: Range<usize>,
}

/// By the action's order. The steps are a tree: each has a later order than the one before it, and the start is 0.
type Steps = BTreeMap<u64, Step>;

impl Tape {
    /// Writes the turns between two steps: back to the last one that is before both, and on from there.
    fn go(&mut self, steps: &Steps, mut from: u64, mut to: u64) -> Option<()> {
        let mut forward = Vec::new();
        while from != to {
            let step = steps.get(&from.max(to)).filter(|step| step.before < from.max(to))?;
            if from > to {
                for at in step.letters.clone().rev() {
                    self.letters.push(-self.letters[at]);
                }
                from = step.before;
            } else {
                forward.push(step.letters.clone());
                to = step.before;
            }
        }
        forward.into_iter().rev().for_each(|letters| self.letters.extend_from_within(letters));
        Some(())
    }

    /// The labels at the session's start.
    pub fn start(&self) -> &Arc<[i32]> {
        &self.start
    }

    /// The moment of a place on it.
    pub fn turn_at(&self, place: FilmPlace) -> usize {
        let after = |entry: u64| self.ends.get(entry as usize).copied().unwrap_or(self.letters.len());
        match place.entry.checked_sub(1).filter(|_| !place.is_after()) {
            Some(before) => after(before).saturating_add(place.turns).min(after(place.entry)),
            None => after(place.entry),
        }
    }

    /// The first moment from `turn` on that is the end of an action.
    pub fn whole_from(&self, turn: usize) -> usize {
        let at = self.ends.partition_point(|end| *end < turn);
        self.ends.get(at).copied().unwrap_or(self.letters.len())
    }

    /// The digest that the history wrote of the state at `turn`, when an action ended there.
    pub fn written(&self, turn: usize) -> Option<&str> {
        self.ends.binary_search(&turn).ok().map(|at| self.digests[at].as_str())
    }

    /// The action in which the turn before `turn` was made, or the first one that ended there.
    pub fn entry_at(&self, turn: usize) -> u64 {
        self.ends.partition_point(|end| *end < turn) as u64
    }

    /// Whether `labels` are the state that the history wrote at `turn`, where an action ended.
    pub fn holds(&self, turn: usize, labels: &[i32]) -> bool {
        let state = self.kernel.state_from_labels(labels.to_vec());
        state.is_some_and(|state| self.written(turn) == Some(state.digest()))
    }

    pub fn bytes(&self) -> usize {
        let strings = self.digests.iter().map(|digest| digest.capacity() + size_of::<String>()).sum::<usize>();
        size_of_val(&*self.start) + 4 * self.letters.capacity() + size_of::<usize>() * self.ends.capacity() + strings
    }

    /// Turns `labels`, which are those at the moment `from`, on or back to the moment `to`. `None` after a stop, and where a
    /// turn is none of the puzzle; the labels then belong to no moment. They are not checked here ([`Tape::written`]).
    pub fn turn(&self, labels: &mut [i32], from: usize, to: usize, stop: &mut dyn FnMut() -> bool) -> Option<()> {
        let mut held = Vec::new();
        let mut make = |letter: i32| {
            let (source, destination) = self.kernel.letter_pairs(letter)?;
            held.clear();
            for &slot in source {
                held.push(*labels.get(slot as usize)?);
            }
            for (&slot, &label) in destination.iter().zip(&held) {
                *labels.get_mut(slot as usize)? = label;
            }
            Some(())
        };
        let way = self.letters.get(from.min(to)..from.max(to))?;
        let parts = way.len().div_ceil(STOP_TURN_LIMIT);
        for part in 0..parts {
            if stop() {
                return None;
            }
            let turns = part * STOP_TURN_LIMIT..way.len().min((part + 1) * STOP_TURN_LIMIT);
            match from <= to {
                true => way[turns].iter().try_for_each(|letter| make(*letter))?,
                false => way.iter().rev().take(turns.end).skip(turns.start).try_for_each(|letter| make(-letter))?,
            }
        }
        (!stop()).then_some(())
    }
}

/// The places that a film of a solve shows, in order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FilmPlan {
    /// The actions that moved something inside the solve.
    pub steps: Vec<u64>,
    /// The state that the solve began from, and then a place after each turn, or after each action or some of them.
    pub places: Vec<FilmPlace>,
    /// Whether each turn has its place.
    pub every_turn: bool,
}

pub fn film_source<S: crate::Store>(layer: &CommandLayer<S>) -> FilmSource {
    FilmSource {
        kernel: layer.kernel().clone(),
        twists: layer.twists.clone(),
        present: layer.present_solves().into(),
        actions: layer.position().order,
    }
}

pub fn film_inputs<S: crate::Store>(layer: &CommandLayer<S>, history: impl Into<SharedHistory>) -> FilmInputs {
    film_source(layer).with(history)
}

impl FilmSource {
    /// The same source for a history with that many actions, which a test wrote by itself.
    #[doc(hidden)]
    pub fn up_to(self, actions: u64) -> FilmSource {
        FilmSource { actions, ..self }
    }

    pub fn with(self, history: impl Into<SharedHistory>) -> FilmInputs {
        let mut history = history.into();
        history.actions = history.actions.first(self.actions as usize);
        FilmInputs { history, source: self }
    }
}

impl FilmInputs {
    /// The exact model of the states with Jumble on. Without it none is reached.
    pub fn exact(&self) -> Option<Arc<c600_jumble::Context>> {
        self.source.twists.as_ref().map(|twists| twists.context.clone())
    }

    /// The action whose turns `t` makes or takes back.
    fn source(&self, t: &Transaction) -> &Transaction {
        &self.history.actions[t.steps_over().unwrap_or(t.order) as usize - 1]
    }

    /// The actions that moved something inside `solve`, in order, each with its number of turns. A change of the solve,
    /// its undo and its redo included, is none of them.
    pub fn steps<E>(
        &self,
        solve: u64,
        stop: &mut dyn FnMut() -> bool,
        unread: impl Fn(u64) -> E,
    ) -> Result<Vec<(u64, usize)>, E> {
        let mut changes = self.source.present.iter().peekable();
        let (mut now, mut here, mut steps) = (0, solve == 0, Vec::new());
        for t in self.history.actions.iter() {
            if stop() {
                return Err(unread(t.order));
            }
            while let Some((_, after)) = changes.next_if(|(order, _)| *order <= t.order) {
                now = *after;
            }
            let before = std::mem::replace(&mut here, now == solve);
            if before && here {
                if let Some(turns) = self.turns(t).ok_or_else(|| unread(t.order))? {
                    steps.push((t.order, turns.max(1)));
                }
            }
        }
        Ok(steps)
    }

    /// How many turns `t` makes or takes back: `Some(None)` for an action that moves nothing, and `None` for one that
    /// cannot be read.
    fn turns(&self, t: &Transaction) -> Option<Option<usize>> {
        let src = self.source(t);
        Some(Some(match src.kind {
            Kind::Commit => self.source.kernel.recipe(&src.recipe).ok()?.primitive_count(),
            Kind::JumbleWord => src.rotations.len(),
            // A move to another step is one step of the film, however many turns lie between the two.
            Kind::JumbleMove | Kind::Crossing | Kind::Exit | Kind::Branch => 1,
            _ => return Some(None),
        }))
    }

    /// The places of a film of `solve` with at most [`MAX_POSITIONS`]. Where there is no room for a place after each
    /// action, the ones in `finishes` have theirs.
    pub fn plan<E>(
        &self,
        solve: u64,
        finishes: BTreeSet<u64>,
        stop: &mut dyn FnMut() -> bool,
        unread: impl Fn(u64) -> E,
    ) -> Result<FilmPlan, E> {
        let all = self.steps(solve, stop, &unread)?;
        let every_turn = all.iter().map(|(_, turns)| turns).sum::<usize>() < MAX_POSITIONS;
        let steps: Vec<u64> = all.iter().map(|(entry, _)| *entry).collect();
        let places = match every_turn {
            true => {
                let inside = |&(entry, turns)| {
                    (1..turns).map(move |turns| FilmPlace { entry, turns }).chain([FilmPlace::after(entry)])
                };
                [FilmPlace::after(solve)].into_iter().chain(all.iter().flat_map(inside)).collect()
            }
            false => {
                let keep = shown(solve, finishes, steps.clone()).ok_or_else(|| unread(solve))?;
                keep.into_iter().map(FilmPlace::after).collect()
            }
        };
        Ok(FilmPlan { steps, places, every_turn })
    }

    /// The turns from the session's start to the end of the action `last`. `None` when Jumble was on, when a turn cannot be
    /// read or when there is no such action: then only [`FilmInputs::states`] leads there. `None` after a stop as well.
    pub fn tape(&self, last: u64, stop: &mut dyn FnMut() -> bool) -> Option<Tape> {
        let (log, kernel) = (self.history.actions.first(last as usize), &self.source.kernel);
        if (log.len() as u64) < last {
            return None;
        }
        let jumbled =
            |t: &Transaction| matches!(t.kind, Kind::Crossing | Kind::JumbleMove | Kind::JumbleWord | Kind::Exit);
        if log.iter().any(jumbled) {
            return None;
        }
        let mut tape = Tape {
            kernel: kernel.clone(),
            start: self.history.genesis.labels.as_slice().into(),
            letters: Vec::new(),
            ends: vec![0],
            digests: vec![self.history.genesis.digest.clone()],
        };
        let (mut steps, mut head) = (Steps::new(), 0);
        for t in log.iter() {
            if stop() {
                return None;
            }
            let src = self.source(t);
            let moves = matches!(src.kind, Kind::Commit | Kind::Branch);
            if moves && t.steps_over().is_none() {
                // An action of its own: a word at the head, or a move of the head to another step.
                let from = tape.letters.len();
                let at = match t.kind {
                    Kind::Branch => t.revision.head.strip_prefix('e')?.parse().ok()?,
                    _ => {
                        tape.letters.extend(kernel.letters(&kernel.recipe(&t.recipe).ok()?).ok()?);
                        t.order
                    }
                };
                steps.insert(t.order, Step { before: head, at, letters: from..tape.letters.len() });
            }
            if moves {
                let step = steps.get(&src.order)?;
                let to = if t.kind == Kind::Undo { step.before } else { step.at };
                if t.order != src.order || t.kind == Kind::Branch {
                    tape.go(&steps, head, to)?;
                }
                head = to;
            }
            tape.ends.push(tape.letters.len());
            tape.digests.push(t.post.clone());
        }
        Some(tape)
    }

    /// The states at `places`, which are in order. `emit` gets each place with its state, and ends it with true.
    pub fn states<E>(
        &self,
        places: &[FilmPlace],
        stop: &mut dyn FnMut() -> bool,
        mut emit: impl FnMut(FilmPlace, State) -> Result<bool, E>,
        unread: impl Fn(u64) -> E,
    ) -> Result<(), E> {
        let Some(tape) = places.last().and_then(|last| self.tape(last.entry, stop)) else {
            return self.replayed(places, stop, emit, unread);
        };
        let (mut labels, mut from) = (tape.start().to_vec(), 0);
        for &place in places {
            let (err, to) = (|| unread(place.entry), tape.turn_at(place));
            tape.turn(&mut labels, from, to, stop).ok_or_else(err)?;
            let state = self.source.kernel.state_from_labels(labels.clone()).ok_or_else(err)?;
            if tape.written(to).is_some_and(|written| written != state.digest()) {
                return Err(err());
            }
            if emit(place, State::Labels(state))? {
                break;
            }
            from = to;
        }
        Ok(())
    }

    fn start(&self) -> Option<CommandLayer> {
        let (g, k) = (&self.history.genesis, &self.source.kernel);
        let start = k.state_from_labels(g.labels.clone()).filter(|s| s.digest() == g.digest)?;
        let guard = k.protected_set(&g.orbits.iter().map(|&o| o as i64).collect::<Vec<_>>()).ok()?;
        let (table, key, store) = (Table::h08().with_drafts(), Secret::fixed([0; 32]), MemoryStore::default());
        let mut l = CommandLayer::new_with_profile(k.clone(), table, key, store, &g.session, start, guard, g.profile);
        l.revision.epoch = g.epoch;
        l.epochs.extend(self.history.epochs.iter());
        l.twists = self.source.twists.clone();
        Some(l)
    }

    /// [`FilmInputs::states`] by the layer's own replay, which reads every kind of action.
    fn replayed<E>(
        &self,
        places: &[FilmPlace],
        stop: &mut dyn FnMut() -> bool,
        mut emit: impl FnMut(FilmPlace, State) -> Result<bool, E>,
        unread: impl Fn(u64) -> E,
    ) -> Result<(), E> {
        let mut layer = self.start().ok_or_else(|| unread(0))?;
        let state = |l: &CommandLayer| match l.jumbled() {
            Some(p) => State::Poses(Box::new(p.clone())),
            None => State::Labels(l.snapshot().clone()),
        };
        let (log, k) = (&self.history.actions, &self.source.kernel);
        let mut done = 0;
        for group in places.chunk_by(|a, b| a.entry == b.entry) {
            let n = group[0].entry;
            let err = || unread(n);
            // The places inside the action's turns, which its replay passes over.
            let inside = group.iter().filter(|place| !place.is_after()).count();
            let steps = (n as usize).checked_sub(done).filter(|_| n as usize <= log.len()).ok_or_else(err)?;
            for t in log.from(done).take(steps) {
                let mut at = (inside > 0 && t.order == n).then(|| state(&layer));
                if stop() || layer.replay(t).is_err() {
                    return Err(err());
                }
                let Some(ref mut at) = at else { continue };
                let (src, back) = (self.source(t), t.kind == Kind::Undo);
                let letters = || k.letters(&k.recipe(&src.recipe)?);
                let word = if src.kind == Kind::Commit { letters().map_err(|_| err())? } else { vec![] };
                let count = if src.kind == Kind::JumbleWord { src.rotations.len() } else { word.len() };
                let mut wanted = group.iter().filter(|place| !place.is_after()).peekable();
                for i in 1..count {
                    let Some(&&place) = wanted.peek() else { break };
                    let j = if back { count - i } else { i - 1 };
                    match at {
                        State::Labels(s) => {
                            let v = i64::from(word[j]);
                            let one = k.word(&[if back { -v } else { v }]).map_err(|_| err())?;
                            let d = k.derive(s, &one, &ProtectedSet::none()).map_err(|_| err())?;
                            let Derivation::Derived(end) = d else { return Err(err()) };
                            *s = end.state;
                        }
                        State::Poses(p) => {
                            let ctx = &self.source.twists.as_ref().ok_or_else(err)?.context;
                            let t = rotation::replay(ctx, &src.rotations[j]).map_err(|_| err())?;
                            let undo = || Twist::new(ctx, t.grip, transpose(&t.matrix)).map_err(|_| err());
                            let t = if back { undo()? } else { t };
                            let d = derive_flat(ctx, Base::Derived(p), p.identity(), &[t], ProtectionMode::Net, &[]);
                            let Ok(Ok(Poses::Derived(end))) = d else { return Err(err()) };
                            **p = end;
                        }
                    }
                    if stop() {
                        return Err(err());
                    }
                    if place.turns == i {
                        wanted.next();
                        if emit(place, at.clone())? {
                            return Ok(());
                        }
                    }
                }
            }
            done = n as usize;
            if let Some(&after) = group.last().filter(|place| place.is_after()) {
                if stop() {
                    return Err(err());
                }
                if emit(after, state(&layer))? {
                    break;
                }
            }
        }
        Ok(())
    }
}

/// The actions that a film of at most [`MAX_POSITIONS`] places shows, of `entries` in order: the opening, the last one, all
/// of them that finished an orbit, and of the rest as many as there is room for, evenly spaced.
fn shown(solve: u64, finishes: BTreeSet<u64>, mut entries: Vec<u64>) -> Option<BTreeSet<u64>> {
    let mut keep = finishes;
    keep.retain(|order| entries.binary_search(order).is_ok());
    keep.insert(solve);
    keep.extend(entries.last().copied());
    entries.retain(|order| !keep.contains(order));
    let slots = entries.len().min(MAX_POSITIONS.checked_sub(keep.len())?);
    keep.extend((1..=slots).map(|i| entries[i * entries.len() / slots - 1]));
    Some(keep)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The edge of a record's budget: as many entries as it holds beside the opening are all shown, and from the next one on
    /// some are left out, but never the opening, the last one or the finish of an orbit, however close these are together.
    #[test]
    fn a_record_past_its_budget_keeps_every_finish_and_the_last_entry() {
        let (solve, last) = (7, MAX_POSITIONS as u64);
        let finishes: BTreeSet<u64> = (9..40).chain(900..940).chain([last - 1, last]).collect();
        for more in [0, 6, 7, 8, 5_000, 100_000] {
            let entries: Vec<u64> = (solve + 1..=last + more).collect();
            let kept = shown(solve, finishes.clone(), entries.clone()).unwrap();
            assert_eq!(kept.len(), MAX_POSITIONS.min(entries.len() + 1), "{more}");
            assert!(kept.is_superset(&finishes) && kept.first() == Some(&solve), "{more}");
            assert_eq!(kept.last(), entries.last(), "{more}");
        }
        let elsewhere = shown(solve, [3, 5_000_000].into(), vec![8, 9]).unwrap();
        assert_eq!(elsewhere, [7, 8, 9].into(), "a finish that is not in the record is not shown");
    }
}
