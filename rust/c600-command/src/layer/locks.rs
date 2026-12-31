//! The locks of the puzzle, and the one question that every change of it is asked before it is made: does it move
//! something that a closed lock holds ([`Locks::judge`]; ADR-D01.65; the round of the ADR changes; owner, 31 December
//! 2026). The kernel and the jumbling engine only turn. With Jumble off the judge reads the word and its map on the
//! labels, with Jumble on the poses, and it names every closed lock that the change would touch and not only the first.
//! For now the orbits that are locked by themselves are all that is closed.

use c600_jumble::state::{Outcome, State, Status as TurnStatus};
use c600_kernel::{ORBITS, PIECES};

use super::preview::engine;
use super::*;

/// H-08's row that keeps a named layer of locks.
pub const SAVE: &str = "protection.layer.save";
/// H-08's row that turns a layer on or off.
pub const SWITCH: &str = "protection.layer.switch";
/// H-08's row that takes a layer away.
pub const REMOVE: &str = "protection.layer.remove";
/// The older rows of a single place, which nobody has built: the place joins or leaves a layer.
pub const PROTECT: &str = "protection.position.protect";
pub const RELEASE: &str = "protection.position.release";
/// The older rows of the solver's blocks, which nobody has built either.
pub const ADD_CURRENT: &str = "block.add_current";
pub const ADD_HOME: &str = "block.add_home";
pub const TAKE_OUT: &str = "block.remove";
/// The prefix of the records that a `LayerRef` names ([`super::kept::Lock`]).
pub const PREFIX: &str = "lock/";
const ROWS: [&str; 8] = [SAVE, SWITCH, REMOVE, PROTECT, RELEASE, ADD_CURRENT, ADD_HOME, TAKE_OUT];
/// The rows that write under the prefix, and no other does ([`super::OWNERS`]). The two older rows of a single place write
/// a layer as well once they are built.
pub(super) const WRITERS: [&str; 5] = [SAVE, SWITCH, REMOVE, PROTECT, RELEASE];
/// The prefix of the records that keep the solver's blocks, `block/current` and `block/home` ([`super::kept::Block`]), and
/// the rows that write under it once they are built.
pub const BLOCK_PREFIX: &str = "block/";
pub(super) const BLOCK_WRITERS: [&str; 4] = [ADD_CURRENT, ADD_HOME, TAKE_OUT, "block.reference.set"];

pub(super) fn row(id: &str) -> bool {
    ROWS.contains(&id)
}

/// How many pieces a [`Touch`] names; the rest of them are counted.
pub const TOLD: usize = 8;

/// What is closed, and the policy that says when it is asked: under Net at the end of the whole change, under Strict
/// after every turn (KN2.7). It is a value of its own, so a preview takes it along to a worker.
#[derive(Clone, Debug)]
pub struct Locks {
    policy: ProtectionMode,
    /// The orbits that are locked by themselves.
    orbits: ProtectedSet,
}

/// The answer of [`Locks::judge`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Judged {
    /// The change moves nothing that a closed lock holds.
    Free,
    /// Every closed lock that the change would touch.
    Held(Vec<Touch>),
    /// A closed layer that cannot be judged now, by its name, and why. Nothing may turn before it is open.
    Unjudged { layer: String, why: String },
}

/// One closed lock that a change would touch.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Touch {
    pub lock: Closed,
    /// Under Strict the first turn that touches it, 1 for the first of the word; under Net `None`, and where the turns are
    /// not known ([`Locks::between`]).
    pub step: Option<u64>,
    /// The pieces of it that this turn, or under Net the whole change, moves: the first [`TOLD`] of them by their numbers.
    pub pieces: Vec<u32>,
    /// How many more there are.
    pub more: u64,
    /// The orbits of all of them, ascending.
    pub orbits: Vec<usize>,
}

/// Which lock it is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Closed {
    /// An orbit that is locked by itself.
    Orbit(usize),
}

/// A change of the puzzle that has not been made.
#[derive(Clone, Copy)]
pub enum Motion<'a> {
    /// With Jumble off: `recipe` turned from `base`. Its map is `effect`.
    Word { kernel: &'a Kernel, base: &'a Snapshot, recipe: &'a Recipe, effect: &'a Effect },
    /// With Jumble on: `word` turned from `base`.
    Turns { context: &'a Context, base: &'a State, word: &'a [Twist], end: End<'a> },
}

/// What is known already of the end of a word with Jumble on.
#[derive(Clone, Copy)]
pub enum End<'a> {
    /// Nothing: where the judge needs it, it turns the word itself.
    Unknown,
    At(&'a State),
    /// Which of the pieces that the locks hold stand in another pose there.
    Moved(&'a [u32]),
}

/// One bit for each closed lock, in the order in which an answer names them.
type Bits = u128;

/// What was touched so far, lock by lock.
struct Tally {
    names: Vec<Closed>,
    touches: Vec<Option<Touch>>,
    /// The locks that nothing has touched yet. What touches the others later is not told.
    open: Bits,
    /// Of every piece that the present turn moves, the locks that hold it, and the pieces that have one.
    held: Vec<Bits>,
    met: Vec<u32>,
}

impl Tally {
    fn new(names: Vec<Closed>) -> Tally {
        let open = names.iter().enumerate().fold(0, |bits, (at, _)| bits | 1 << at);
        Tally { touches: vec![None; names.len()], names, open, held: vec![0; PIECES], met: Vec::new() }
    }

    /// The present turn moves `piece`, which the locks `bits` hold.
    fn meet(&mut self, piece: usize, bits: Bits) {
        let bits = bits & self.open;
        if bits != 0 {
            if self.held[piece] == 0 {
                self.met.push(piece as u32);
            }
            self.held[piece] |= bits;
        }
    }

    /// The end of the turn `step`: the locks that it touched are told with it. `orbit_of` is the orbit of a piece.
    fn turned(&mut self, step: Option<u64>, orbit_of: impl Fn(usize) -> Option<usize>) {
        self.met.sort_unstable();
        let mut seen = 0;
        for piece in std::mem::take(&mut self.met) {
            let mut bits = std::mem::take(&mut self.held[piece as usize]);
            seen |= bits;
            while bits != 0 {
                let at = bits.trailing_zeros() as usize;
                bits &= bits - 1;
                let touch = self.touches[at].get_or_insert_with(|| {
                    let lock = self.names[at].clone();
                    Touch { lock, step, pieces: Vec::new(), more: 0, orbits: Vec::new() }
                });
                match touch.pieces.len() < TOLD {
                    true => touch.pieces.push(piece),
                    false => touch.more += 1,
                }
                if let Some(orbit) = orbit_of(piece as usize).filter(|orbit| !touch.orbits.contains(orbit)) {
                    touch.orbits.push(orbit);
                }
            }
        }
        self.open &= !seen;
    }

    fn judged(self) -> Judged {
        let mut touches: Vec<Touch> = self.touches.into_iter().flatten().collect();
        touches.iter_mut().for_each(|touch| touch.orbits.sort_unstable());
        if touches.is_empty() {
            Judged::Free
        } else {
            Judged::Held(touches)
        }
    }
}

/// The pieces that the closed locks hold in a state with Jumble on, and what a word from there has touched of them. A
/// preview turns its word through [`Watch::turn`], so that its walk is the judge's.
pub(super) struct Watch {
    strict: bool,
    /// The locks that are a single orbit.
    singles: Bits,
    /// The locks of every piece, and the pieces that a lock which nothing has touched yet holds, ascending.
    held: Vec<Bits>,
    guard: Vec<u32>,
    /// The pieces of the orbits locked by themselves that the first turn to touch one of these orbits moves.
    conflicts: Vec<u32>,
    tally: Tally,
}

impl Watch {
    /// The pieces that the engine must not move.
    pub(super) fn guard(&self) -> &[u32] {
        &self.guard
    }

    /// Turns `state` by the turn `at` of the word, 0 for the first. The turn is made also when a lock would refuse it.
    pub(super) fn turn(
        &mut self,
        context: &Context,
        state: &mut State,
        twist: &Twist,
        at: usize,
    ) -> Result<Outcome, Error> {
        loop {
            let guard: &[u32] = if self.strict { &self.guard } else { &[] };
            let mut outcome = state.apply(context, twist, None, guard).map_err(engine)?;
            let (TurnStatus::Protected, Some(report)) = (outcome.status, outcome.protection.take()) else {
                return Ok(outcome);
            };
            self.touched(context, Some(at as u64 + 1), &report.pieces);
        }
    }

    /// The turn `step` moves `pieces`. The locks that hold them are told, and the guard no longer asks for them.
    fn touched(&mut self, context: &Context, step: Option<u64>, pieces: &[u32]) {
        pieces.iter().for_each(|&piece| self.tally.meet(piece as usize, self.held[piece as usize]));
        self.tally.turned(step, |piece| usize::try_from(context.model.orbit_id[piece]).ok());
        if self.conflicts.is_empty() {
            let single = |piece: &u32| self.held[*piece as usize] & self.singles != 0;
            self.conflicts = pieces.iter().copied().filter(single).collect();
        }
        let (held, open) = (&self.held, self.tally.open);
        self.guard.retain(|&piece| held[piece as usize] & open != 0);
    }

    /// What the locks say of the word that was turned from `base` to `end`, and the pieces that a preview counts as its
    /// conflicts.
    pub(super) fn end(mut self, context: &Context, base: &State, end: &State) -> (Judged, Vec<u32>) {
        if !self.strict {
            let moves = |piece: &u32| base.pose_of(*piece as usize) != end.pose_of(*piece as usize);
            let moved: Vec<u32> = self.guard.iter().copied().filter(moves).collect();
            self.touched(context, None, &moved);
        }
        (self.tally.judged(), self.conflicts)
    }
}

/// A word with Jumble off, turned, and what the closed locks say of it.
pub(super) struct Turned {
    pub(super) state: Snapshot,
    /// The digest of its literal word.
    pub(super) word: String,
    pub(super) effect: Effect,
    pub(super) judged: Judged,
}

impl Turned {
    /// The word, when no closed lock refuses it.
    pub(super) fn free(self) -> Result<Turned, Error> {
        self.judged.free()?;
        Ok(self)
    }

    /// What a preview shows of it: the state it ends in is not shown when a lock refuses it (KN5.9).
    pub(super) fn shown(self) -> (Option<Snapshot>, Effect, Judged) {
        (self.judged.is_free().then_some(self.state), self.effect, self.judged)
    }
}

/// The refusals that name no lock, for the orbits that are locked by themselves, with Jumble off and on.
pub(super) fn orbits_held() -> Error {
    Error::new(code::ORBIT_WOULD_MOVE, c600_kernel::PROTECTED_MESSAGE)
}

pub(super) fn pieces_held() -> Error {
    Error::new(c600_jumble::codes::PIECE_WOULD_MOVE, c600_kernel::PROTECTED_MESSAGE)
}

impl Judged {
    pub fn is_free(&self) -> bool {
        matches!(self, Judged::Free)
    }

    /// The refusal of a word with Jumble off, unless it is free.
    pub(super) fn free(&self) -> Result<(), Error> {
        self.unless_free(orbits_held)
    }

    /// The refusal of a change that nothing could judge.
    pub(super) fn refusal(self) -> Error {
        self.unless_free(pieces_held).err().unwrap_or_else(pieces_held)
    }

    /// The refusal of a change that is not free. `orbits` is the one that is said where only orbits are held that are
    /// locked by themselves.
    pub(super) fn unless_free(&self, orbits: impl FnOnce() -> Error) -> Result<(), Error> {
        match self {
            Judged::Free => Ok(()),
            Judged::Held(_) => Err(orbits()),
            Judged::Unjudged { layer, why } => {
                let detail = format!("The closed layer {layer} cannot be judged: {why}. Open it first.");
                Err(Error::new(c600_jumble::codes::PIECE_WOULD_MOVE, detail))
            }
        }
    }

    /// The orbits of all pieces that are held, ascending.
    pub fn orbits(&self) -> Vec<usize> {
        let Judged::Held(touches) = self else { return Vec::new() };
        let orbits: BTreeSet<usize> = touches.iter().flat_map(|touch| touch.orbits.iter().copied()).collect();
        orbits.into_iter().collect()
    }

    /// The first turn that a closed lock refuses.
    pub(super) fn first_step(&self) -> Option<u64> {
        match self {
            Judged::Held(touches) => touches.iter().filter_map(|touch| touch.step).min(),
            _ => None,
        }
    }
}

impl Locks {
    /// Nothing is closed.
    pub fn none() -> Locks {
        Locks::of_orbits(ProtectionMode::Net, ProtectedSet::none())
    }

    /// Only the orbits `orbits` are closed, each by itself.
    pub fn of_orbits(policy: ProtectionMode, orbits: ProtectedSet) -> Locks {
        Locks { policy, orbits }
    }

    pub fn policy(&self) -> ProtectionMode {
        self.policy
    }

    /// The orbits that are locked by themselves.
    pub fn orbits(&self) -> &[usize] {
        self.orbits.orbits()
    }

    /// Whether nothing is closed, so that every change is free.
    pub fn is_empty(&self) -> bool {
        self.orbits().is_empty()
    }

    /// The closed locks in the order in which an answer names them.
    pub(super) fn names(&self) -> Vec<Closed> {
        self.orbits().iter().map(|&orbit| Closed::Orbit(orbit)).collect()
    }

    /// The locks that hold the whole of each orbit.
    fn of_whole_orbits(&self) -> [Bits; ORBITS] {
        let mut bits = [0; ORBITS];
        self.orbits().iter().enumerate().for_each(|(at, &orbit)| bits[orbit] |= 1 << at);
        bits
    }

    /// The one question: whether `motion` would move something that a closed lock holds. Every way that changes the
    /// puzzle asks it before the change is made. An error is a fault of an engine and no answer.
    pub fn judge(&self, motion: Motion<'_>) -> Result<Judged, Error> {
        if self.is_empty() {
            return Ok(Judged::Free);
        }
        match motion {
            Motion::Word { kernel, base, recipe, effect } => self.judge_word(kernel, base, recipe, effect),
            Motion::Turns { context, base, word, end } => self.judge_turns(context, base, word, end),
        }
    }

    /// The same question of a way whose turns nobody has made yet, for a list of many: `stays` says whether all pieces of
    /// an orbit stand at its end as they do at its start. Under Net the orbits that do not are touched, and under Strict
    /// all of them, since every turn moves pieces of each. The turns and the pieces are not told.
    pub(super) fn between(&self, stays: impl Fn(usize) -> bool) -> Judged {
        let passes = |orbit: &&usize| self.policy == ProtectionMode::Net && stays(**orbit);
        let touch = |&orbit: &usize| Touch {
            lock: Closed::Orbit(orbit),
            step: None,
            pieces: Vec::new(),
            more: 0,
            orbits: vec![orbit],
        };
        let touches: Vec<Touch> = self.orbits().iter().filter(|orbit| !passes(orbit)).map(touch).collect();
        if touches.is_empty() {
            Judged::Free
        } else {
            Judged::Held(touches)
        }
    }

    /// On the labels. A lock's stickers stand where they stood at the start until the first turn that touches one of them,
    /// so under Strict each turn is asked for the slots of the start; and a turn that was free once is free again.
    fn judge_word(&self, kernel: &Kernel, base: &Snapshot, recipe: &Recipe, effect: &Effect) -> Result<Judged, Error> {
        let (labels, positions, orbits) = (base.labels(), kernel.slot_positions(), kernel.position_orbits());
        let whole = self.of_whole_orbits();
        let orbit_of = |position: usize| usize::try_from(orbits[position]).ok();
        let mut tally = Tally::new(self.names());
        let turn = |tally: &mut Tally, step: Option<u64>, from: &[i32], to: &[i32]| {
            for (&slot, _) in from.iter().zip(to).filter(|(from, to)| from != to) {
                let position = positions[slot as usize] as usize;
                let bits = orbit_of(position).map_or(0, |orbit| whole[orbit]);
                tally.meet(positions[labels[slot as usize] as usize] as usize, bits);
            }
            tally.turned(step, orbit_of);
        };
        match self.policy {
            ProtectionMode::Net => turn(&mut tally, None, effect.source(), effect.destination()),
            ProtectionMode::Strict => {
                let mut asked = vec![false; c600_kernel::GENERATORS + 1];
                for (at, letter) in kernel.letters(recipe)?.into_iter().enumerate() {
                    if std::mem::replace(&mut asked[letter.unsigned_abs() as usize], true) {
                        continue;
                    }
                    let (from, to) = kernel.letter_pairs(letter).expect("a recipe holds letters");
                    turn(&mut tally, Some(at as u64 + 1), from, to);
                    if tally.open == 0 {
                        break;
                    }
                }
            }
        }
        Ok(tally.judged())
    }

    /// On the poses (KN1.11: a verdict keeps its level). A piece that a lock holds may not stand in another pose.
    fn judge_turns(&self, context: &Context, base: &State, word: &[Twist], end: End<'_>) -> Result<Judged, Error> {
        let mut watch = match self.watch(context, base) {
            Ok(watch) => watch,
            Err(unjudged) => return Ok(unjudged),
        };
        match (end, watch.strict) {
            (End::At(end), false) => return Ok(watch.end(context, base, end).0),
            (End::Moved(pieces), false) => watch.touched(context, None, pieces),
            _ => {
                let mut state = base.clone();
                for (at, twist) in word.iter().enumerate() {
                    let status = watch.turn(context, &mut state, twist, at)?.status;
                    if status != TurnStatus::Admissible {
                        return Err(engine(format!("turn {} of the word is {}", at + 1, status.as_str())));
                    }
                    if watch.tally.open == 0 {
                        break;
                    }
                }
                return Ok(watch.end(context, base, &state).0);
            }
        }
        Ok(watch.tally.judged())
    }

    /// What the closed locks hold in `base`, or the layer that cannot be judged there.
    pub(super) fn watch(&self, context: &Context, base: &State) -> Result<Watch, Judged> {
        let whole = self.of_whole_orbits();
        debug_assert_eq!(base.pose_ids().len(), PIECES);
        let of = |&orbit: &i16| usize::try_from(orbit).map_or(0, |orbit| whole[orbit]);
        let held: Vec<Bits> = context.model.orbit_id.iter().map(of).collect();
        let guard = (0..PIECES as u32).filter(|&piece| held[piece as usize] != 0).collect();
        let (strict, tally) = (self.policy == ProtectionMode::Strict, Tally::new(self.names()));
        Ok(Watch {
            strict,
            singles: whole.iter().fold(0, |all, bits| all | bits),
            held,
            guard,
            conflicts: Vec::new(),
            tally,
        })
    }

    /// Why the engine refused `word` from `base`: one of its turns cannot be made, or it moves one of the pieces that the
    /// locks gave it to guard, and then the judge says whose they are.
    pub(super) fn refused(&self, context: &Context, base: &State, word: &[Twist], refused: levels::Refused) -> Error {
        let error = Error::from(refused.refusal);
        let Some(report) = refused.protection else { return error };
        let end = if report.mode == ProtectionMode::Net { End::Moved(&report.pieces) } else { End::Unknown };
        match self.judge(Motion::Turns { context, base, word, end }) {
            Ok(judged) => judged.unless_free(|| error.clone()).err().unwrap_or(error),
            Err(_) => error,
        }
    }

    /// The retained word `recipe` from `base`, whose turns the kernel has made, with what the locks say of it.
    pub(super) fn turned(
        &self,
        kernel: &Kernel,
        base: &Snapshot,
        recipe: &Recipe,
        turned: Derivation,
    ) -> Result<Turned, Error> {
        let c600_kernel::Derived { state, word, effect, .. } = match turned {
            Derivation::Derived(derived) => derived,
            Derivation::Refused(refused) => return Err(refused.refusal.into()),
        };
        let judged = self.judge(Motion::Word { kernel, base, recipe, effect: &effect })?;
        Ok(Turned { state, word, effect, judged })
    }

    /// KN2.4's protection row of a retained word for the orbits that are locked by themselves, as its preview shows it.
    pub(super) fn row(&self, kernel: &Kernel, recipe: &Recipe, turned: &Turned) -> Result<Protection, Error> {
        Ok(match self.policy {
            ProtectionMode::Net => kernel.protection(&turned.effect, &self.orbits),
            ProtectionMode::Strict => kernel.strict_protection(recipe, &self.orbits)?,
        })
    }
}

impl<S: Store> CommandLayer<S> {
    /// The locks that are closed now, with the policy in force.
    pub fn locks(&self) -> Locks {
        Locks::of_orbits(self.policy, self.protected.clone())
    }

    /// Whether a row of this file can be pressed now.
    pub(super) fn lock_gate(&self, row: &str) -> Result<(), Error> {
        Err(not_built(row))
    }

    /// Keeps, switches or takes away a layer, or carries out one of the five older rows. Not built.
    pub(super) fn write_lock(
        &mut self,
        _caller: &Caller,
        invocation: &Invocation,
        _request: &str,
    ) -> Result<(Option<u64>, Status), Error> {
        Err(not_built(&invocation.row))
    }

    /// Whether a step of the desk's history may write the records `names`: `desk.undo` and `desk.redo` ask it before they
    /// write anything. A set or a block that a closed layer holds may not change. No layer can be closed yet, so every
    /// step is free.
    pub(super) fn free(&self, _names: &BTreeSet<String>) -> Result<(), Error> {
        Ok(())
    }

    /// What the reading `solve.locks` answers. Not built.
    pub fn solve_locks(&self, _asked: &Value) -> Result<Value, Error> {
        Err(not_built("solve.locks"))
    }
}
