//! The locks of the puzzle, and the one question that every change of it is asked before it is made: does it move
//! something that a closed lock holds ([`Locks::judge`]; ADR-D01.65; the round of the ADR changes; owner, 31 December
//! 2026). The kernel and the jumbling engine only turn. With Jumble off the judge reads the word and its map on the
//! labels, with Jumble on the poses, and it names every closed lock that the change would touch and not only the first.
//! A closed lock is a layer that is on ([`super::lock_rows`]) or an orbit that is locked by itself, as every lock of a
//! solve from before the layers is.

use std::sync::OnceLock;

use c600_jumble::state::{Outcome, State, Status as TurnStatus};
use c600_kernel::{MovedSticker, ORBITS, PIECES};

use super::preview::engine;
use super::*;

/// H-08's row that keeps a named layer of locks.
pub const SAVE: &str = "protection.layer.save";
/// H-08's row that turns a layer on or off.
pub const SWITCH: &str = "protection.layer.switch";
/// H-08's row that takes a layer away.
pub const REMOVE: &str = "protection.layer.remove";
/// The older rows of a single place: it joins or leaves the layer [`super::lock_rows`] keeps for them.
pub const PROTECT: &str = "protection.position.protect";
pub const RELEASE: &str = "protection.position.release";
/// The older rows of the solver's blocks ([`super::blocks`]).
pub const ADD_CURRENT: &str = "block.add_current";
pub const ADD_HOME: &str = "block.add_home";
pub const TAKE_OUT: &str = "block.remove";
/// The prefix of the records that a `LayerRef` names ([`super::kept::Lock`]).
pub const PREFIX: &str = "lock/";
const ROWS: [&str; 8] = [SAVE, SWITCH, REMOVE, PROTECT, RELEASE, ADD_CURRENT, ADD_HOME, TAKE_OUT];
/// The rows that write under the prefix, and no other does ([`super::OWNERS`]).
pub(super) const WRITERS: [&str; 5] = [SAVE, SWITCH, REMOVE, PROTECT, RELEASE];
/// The prefix of the records that keep the solver's blocks, `block/current` and `block/home` ([`super::kept::Block`]), and
/// the rows that write under it. The last one is in [`super::block_reference`].
pub const BLOCK_PREFIX: &str = "block/";
pub(super) const BLOCK_WRITERS: [&str; 4] = [ADD_CURRENT, ADD_HOME, TAKE_OUT, super::block_reference::SET];

pub(super) fn row(id: &str) -> bool {
    ROWS.contains(&id)
}

/// Whether `id` writes the layers of locks, and so raises the revision of the protection.
pub(crate) fn writes(id: &str) -> bool {
    WRITERS.contains(&id)
}

/// The most places and pieces that a layer holds one by one, and the most groups.
pub const MEMBERS: usize = 4_096;
/// How many pieces a [`Touch`] names; the rest of them are counted.
pub const TOLD: usize = 8;

/// What is closed, and the policy that says when it is asked: under Net at the end of the whole change, under Strict
/// after every turn (KN2.7). It is a value of its own, so a preview takes it along to a worker.
#[derive(Clone, Debug)]
pub struct Locks {
    pub(super) policy: ProtectionMode,
    /// The orbits that are locked by themselves.
    pub(super) orbits: ProtectedSet,
    pub(super) layers: Arc<Layers>,
}

/// A layer that is closed, with the members of its groups among its own.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ClosedLayer {
    pub record: String,
    pub version: u64,
    pub name: String,
    /// A place holds the piece that stands on it before the change.
    pub places: Vec<u32>,
    pub pieces: Vec<u32>,
    pub orbits: Vec<usize>,
    /// Why nobody can say what it holds. Then nothing may turn while it is closed.
    pub fault: Option<String>,
}

/// Counts how often this thread worked out what the locks hold, by a walk over all places, pieces or slots, for the tests
/// that nothing is worked out without need. It exists only in builds with debug assertions or the `test-hooks` feature.
#[cfg(any(debug_assertions, feature = "test-hooks"))]
#[doc(hidden)]
pub mod probe {
    use std::cell::Cell;

    thread_local! {
        static WALKS: Cell<u64> = const { Cell::new(0) };
    }

    pub(super) fn walked() {
        WALKS.with(|count| count.set(count.get() + 1));
    }

    /// The walks that this thread has made.
    pub fn walks() -> u64 {
        WALKS.with(Cell::get)
    }
}

/// Notes one walk for [`probe`].
fn note_walk() {
    #[cfg(any(debug_assertions, feature = "test-hooks"))]
    probe::walked();
}

/// The closed layers, in the order of their numbers.
#[derive(Debug, Default)]
pub(super) struct Layers {
    all: Vec<ClosedLayer>,
    members: OnceLock<Members>,
    digest: OnceLock<String>,
}

/// The layers of every place and of every piece.
#[derive(Debug)]
struct Members {
    places: Vec<Bits>,
    pieces: Vec<Bits>,
}

impl Layers {
    pub(super) fn new(all: Vec<ClosedLayer>) -> Layers {
        debug_assert!(all.len() + ORBITS <= Bits::BITS as usize, "every closed lock has a bit");
        Layers { all, members: OnceLock::new(), digest: OnceLock::new() }
    }

    /// The SHA-256 of everything that the layers say and hold.
    fn digest(&self) -> &str {
        self.digest.get_or_init(|| {
            let mut bytes = Vec::new();
            let put = |bytes: &mut Vec<u8>, list: &mut dyn ExactSizeIterator<Item = u64>| {
                bytes.extend((list.len() as u64).to_le_bytes());
                list.for_each(|number| bytes.extend(number.to_le_bytes()));
            };
            for layer in &self.all {
                let texts: [&str; 3] = [&layer.record, &layer.name, layer.fault.as_deref().unwrap_or_default()];
                texts.iter().for_each(|text| put(&mut bytes, &mut text.bytes().map(u64::from)));
                put(&mut bytes, &mut [layer.version, u64::from(layer.fault.is_some())].into_iter());
                put(&mut bytes, &mut layer.places.iter().map(|&place| place.into()));
                put(&mut bytes, &mut layer.pieces.iter().map(|&piece| piece.into()));
                put(&mut bytes, &mut layer.orbits.iter().map(|&orbit| orbit as u64));
            }
            sha256_hex(&bytes)
        })
    }

    pub(super) fn all(&self) -> &[ClosedLayer] {
        &self.all
    }

    /// None where no layer holds a single place or piece.
    fn members(&self) -> Option<&Members> {
        let single = |layer: &ClosedLayer| !layer.places.is_empty() || !layer.pieces.is_empty();
        self.all.iter().any(single).then(|| self.members.get_or_init(|| self.bits()))
    }

    fn bits(&self) -> Members {
        note_walk();
        let of = |list: fn(&ClosedLayer) -> &[u32]| {
            let mut bits = vec![0; PIECES];
            for (at, layer) in self.all.iter().enumerate() {
                list(layer).iter().for_each(|&member| bits[member as usize] |= 1 << at);
            }
            bits
        };
        Members { places: of(|layer| &layer.places), pieces: of(|layer| &layer.pieces) }
    }
}

/// The answer of [`Locks::judge`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Judged {
    /// The change moves nothing that a closed lock holds.
    Free,
    /// Every closed lock that the change would touch.
    Held(Vec<Touch>),
    /// A closed layer that cannot be judged now, and why. Nothing may turn before it is open.
    Unjudged { lock: Closed, why: String },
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
    Layer {
        record: String,
        version: u64,
        name: String,
    },
    /// An orbit that is locked by itself.
    Orbit(usize),
}

/// How much of an orbit the closed locks hold now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Share {
    None,
    Partial,
    Whole,
}

impl Share {
    pub fn name(self) -> &'static str {
        match self {
            Share::None => "none",
            Share::Partial => "partial",
            Share::Whole => "whole",
        }
    }
}

impl Closed {
    pub(super) fn of(layer: &ClosedLayer) -> Closed {
        Closed::Layer { record: layer.record.clone(), version: layer.version, name: layer.name.clone() }
    }

    /// The name that the window shows: an orbit that is locked by itself is a closed layer with the orbit's name.
    pub fn name(&self) -> String {
        match self {
            Closed::Layer { name, .. } => name.clone(),
            Closed::Orbit(orbit) => format!("O{orbit:02}"),
        }
    }

    /// The lock and its name in an answer. An orbit that is locked by itself has no record.
    fn fields(&self) -> Vec<(&'static str, Value)> {
        let name = ("name", Value::String(self.name()));
        match self {
            Closed::Layer { record, version, .. } => vec![("layer", layer_ref(record, *version)), name],
            Closed::Orbit(orbit) => vec![("layer", Value::Null), ("orbit", Value::Int(*orbit as i64)), name],
        }
    }
}

/// H-08's `LayerRef`.
pub(super) fn layer_ref(record: &str, version: u64) -> Value {
    json::object([("record", Value::String(record.to_owned())), ("version", Value::Int(version as i64))])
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
        // Of each lock how many of the pieces it holds, and one bit for each of their orbits.
        let mut counts = [(0, 0_u64); Bits::BITS as usize];
        for piece in std::mem::take(&mut self.met) {
            let mut bits = std::mem::take(&mut self.held[piece as usize]);
            let orbit = orbit_of(piece as usize).map_or(0, |orbit| 1 << orbit);
            seen |= bits;
            while bits != 0 {
                let at = bits.trailing_zeros() as usize;
                bits &= bits - 1;
                let (count, orbits) = &mut counts[at];
                (*count, *orbits) = (*count + 1, *orbits | orbit);
                if *count <= TOLD {
                    let new = || Touch { lock: self.names[at].clone(), step, pieces: vec![], more: 0, orbits: vec![] };
                    self.touches[at].get_or_insert_with(new).pieces.push(piece);
                }
            }
        }
        for (touch, (count, orbits)) in self.touches.iter_mut().zip(counts).filter(|(_, (count, _))| *count > 0) {
            let touch = touch.as_mut().expect("it names a piece");
            touch.more = count.saturating_sub(TOLD) as u64;
            touch.orbits = (0..ORBITS).filter(|orbit| orbits >> orbit & 1 == 1).collect();
        }
        self.open &= !seen;
    }

    fn judged(self) -> Judged {
        let touches: Vec<Touch> = self.touches.into_iter().flatten().collect();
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
pub(crate) struct Turned {
    pub(crate) state: Snapshot,
    /// The digest of its literal word.
    pub(crate) word: String,
    pub(super) effect: Effect,
    pub(super) judged: Judged,
}

impl Turned {
    /// The word, when no closed lock refuses it.
    pub(crate) fn free(self) -> Result<Turned, Error> {
        self.judged.free()?;
        Ok(self)
    }

    /// What a preview shows of it: the state it ends in is not shown when a lock refuses it (KN5.9).
    pub(super) fn shown(self) -> (Option<Snapshot>, Effect, Judged) {
        (self.judged.is_free().then_some(self.state), self.effect, self.judged)
    }
}

/// Why the locks give a row of a program no state for a word. Such a row answers a refusal as a value.
pub struct Barred {
    /// The digest of the literal word.
    pub word: String,
    /// Under Strict the first turn that is refused; `None` under Net, which judges the whole word.
    pub step: Option<u64>,
    /// Its `touched` names every lock that the word would touch, where a layer is among them.
    pub error: Error,
    /// The kernel's certificates for the orbits that are locked by themselves.
    pub certificates: Vec<MovedSticker>,
}

/// What KN2.4's `replay` row says of a word, which it judges under Strict whatever the policy is.
pub struct Replayed {
    pub effect: Effect,
    /// The orbits that are locked whole, each by itself or by a closed layer, ascending.
    pub whole: Vec<usize>,
    /// The first turn that is refused, and the orbits of the pieces that it moves of what is locked.
    pub step: Option<u64>,
    pub conflicts: Vec<usize>,
}

/// No piece stands whole on the place.
pub(super) const NOBODY: u32 = u32::MAX;

/// Which piece stands whole on every place with Jumble on, [`NOBODY`] where none does. A fixed centre never leaves its
/// place, also when it is turned off the grid there.
pub(super) fn standing(context: &Context, state: &State) -> Result<Vec<u32>, Error> {
    note_walk();
    let tables = levels::tables(context).map_err(engine)?;
    let mut on = vec![NOBODY; PIECES];
    for piece in 0..PIECES {
        if context.model.orbit_id[piece] < 0 {
            on[piece] = piece as u32;
        } else if let Some(turn) = state.pose_of(piece).kidx() {
            on[tables.image(context, piece, turn) as usize] = piece as u32;
        }
    }
    Ok(on)
}

/// Why a layer that holds the place `place` cannot be judged when no piece stands whole on it.
pub(super) fn nobody(place: u32) -> String {
    format!("no piece stands whole on the place {place}")
}

/// The refusals that name no lock, for the orbits that are locked by themselves, with Jumble off and on.
pub(super) fn orbits_held() -> Error {
    Error::new(code::ORBIT_WOULD_MOVE, c600_kernel::PROTECTED_MESSAGE)
}

pub(crate) fn pieces_held() -> Error {
    Error::new(c600_jumble::codes::PIECE_WOULD_MOVE, c600_kernel::PROTECTED_MESSAGE)
}

impl Touch {
    /// What it holds and which turn would move it, in the words of the refusal.
    fn sentence(&self) -> String {
        let (name, count) = (self.lock.name(), self.pieces.len() as u64 + self.more);
        let turn = self.step.map_or("this".to_owned(), |step| format!("turn {step}"));
        match self.pieces.first() {
            None => format!("The layer {name} is closed and holds orbits that {turn} would change."),
            Some(piece) if count == 1 => {
                format!("The layer {name} is closed and holds piece {piece}, which {turn} would move.")
            }
            Some(piece) => format!(
                "The layer {name} is closed and holds {count} pieces that {turn} would move, the first of them piece \
                 {piece}."
            ),
        }
    }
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
    pub(crate) fn unless_free(&self, orbits: impl FnOnce() -> Error) -> Result<(), Error> {
        let detail = match self {
            Judged::Free => return Ok(()),
            Judged::Held(touches) => {
                let layers = touches.iter().filter(|touch| matches!(touch.lock, Closed::Layer { .. }));
                match layers.min_by_key(|touch| touch.step) {
                    Some(first) => first.sentence(),
                    None => return Err(orbits()),
                }
            }
            Judged::Unjudged { lock, why } => {
                format!("The layer {} is closed and cannot be judged: {why}. Open it first.", lock.name())
            }
        };
        Err(Error::new(c600_jumble::codes::PIECE_WOULD_MOVE, detail).with_touched(self.touched()))
    }

    /// Every closed lock that the change would touch, as the answer of a preview and the refusal of a change carry them.
    /// A layer that cannot be judged stands there with the reason.
    pub fn touched(&self) -> Value {
        let row = |lock: &Closed, step: Option<u64>, pieces: &[u32], more: u64| {
            let pieces = pieces.iter().map(|&piece| Value::Int(piece.into())).collect();
            let told = [
                ("step", step.map_or(Value::Null, |step| Value::Int(step as i64))),
                ("pieces", Value::Array(pieces)),
                ("more", Value::Int(more as i64)),
            ];
            lock.fields()
                .into_iter()
                .chain(told)
                .map(|(name, value)| (name.to_owned(), value))
                .collect::<BTreeMap<_, _>>()
        };
        Value::Array(match self {
            Judged::Free => Vec::new(),
            Judged::Held(touches) => {
                let row = |t: &Touch| Value::Object(row(&t.lock, t.step, &t.pieces, t.more));
                touches.iter().map(row).collect()
            }
            Judged::Unjudged { lock, why } => {
                let mut row = row(lock, None, &[], 0);
                row.insert("unjudged".to_owned(), Value::String(why.clone()));
                vec![Value::Object(row)]
            }
        })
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
        Locks::with(policy, orbits, Arc::default())
    }

    /// The layers `layers` are closed, and beside them the orbits `orbits`, each by itself.
    pub fn of(policy: ProtectionMode, orbits: ProtectedSet, layers: Vec<ClosedLayer>) -> Locks {
        Locks::with(policy, orbits, Arc::new(Layers::new(layers)))
    }

    /// Only the pieces `pieces` are held, wherever they stand.
    pub fn of_pieces(policy: ProtectionMode, pieces: Vec<u32>) -> Locks {
        let (record, name) = (String::new(), "the pieces".to_owned());
        let held = ClosedLayer { record, version: 0, name, places: vec![], pieces, orbits: vec![], fault: None };
        Locks::of(policy, ProtectedSet::none(), vec![held])
    }

    pub(super) fn with(policy: ProtectionMode, orbits: ProtectedSet, layers: Arc<Layers>) -> Locks {
        Locks { policy, orbits, layers }
    }

    pub fn policy(&self) -> ProtectionMode {
        self.policy
    }

    /// Whether a layer is among them.
    pub fn has_layers(&self) -> bool {
        !self.layers.all.is_empty()
    }

    /// The orbits that are locked by themselves.
    pub fn orbits(&self) -> &[usize] {
        self.orbits.orbits()
    }

    /// Whether nothing is closed, so that every change is free.
    pub fn is_empty(&self) -> bool {
        self.orbits().is_empty() && self.layers.all.is_empty()
    }

    /// The closed layers in the order of their numbers, then the orbits that are locked by themselves.
    pub(super) fn names(&self) -> Vec<Closed> {
        let orbits = self.orbits().iter().map(|&orbit| Closed::Orbit(orbit));
        self.layers.all.iter().map(Closed::of).chain(orbits).collect()
    }

    /// The orbits that a closed lock holds whole, by itself or as a part of a layer, ascending.
    pub fn whole_orbits(&self) -> Vec<usize> {
        let held = self.of_whole_orbits();
        (0..ORBITS).filter(|&orbit| held[orbit] != 0).collect()
    }

    /// The closed layers by their numbers, `{"layer", "name"}` each with its `LayerRef`, as an answer and a record name them.
    pub fn named_layers(&self) -> Value {
        let named = |layer: &ClosedLayer| {
            let fields = Closed::of(layer).fields().into_iter();
            Value::Object(fields.map(|(name, value)| (name.to_owned(), value)).collect())
        };
        Value::Array(self.layers.all.iter().map(named).collect())
    }

    /// Whether both hold the same, whatever their policies are.
    pub(super) fn hold_the_same(&self, other: &Locks) -> bool {
        let layers = Arc::ptr_eq(&self.layers, &other.layers) || self.layers.digest() == other.layers.digest();
        layers && self.orbits() == other.orbits()
    }

    /// The locks that hold the whole of each orbit.
    fn of_whole_orbits(&self) -> [Bits; ORBITS] {
        let mut bits = self.singles();
        for (at, layer) in self.layers.all.iter().enumerate() {
            layer.orbits.iter().for_each(|&orbit| bits[orbit] |= 1 << at);
        }
        bits
    }

    /// The locks that are one orbit by itself.
    fn singles(&self) -> [Bits; ORBITS] {
        let (mut bits, layers) = ([0; ORBITS], self.layers.all.len());
        self.orbits().iter().enumerate().for_each(|(at, &orbit)| bits[orbit] = 1 << (layers + at));
        bits
    }

    /// The first closed layer that nobody can judge, whatever the change is.
    fn unjudged(&self) -> Option<Judged> {
        let faulty =
            |layer: &ClosedLayer| Some(Judged::Unjudged { lock: Closed::of(layer), why: layer.fault.clone()? });
        self.layers.all.iter().find_map(faulty)
    }

    /// Gives `held` every slot of the model, ascending, with each lock that holds what stands there, by its number among
    /// the locks. `piece` is the piece on a slot.
    pub(super) fn slots(
        &self,
        kernel: &Kernel,
        piece: impl Fn(usize) -> Option<u32>,
        mut held: impl FnMut(usize, usize),
    ) {
        note_walk();
        let (positions, orbits) = (kernel.slot_positions(), kernel.position_orbits());
        let (whole, members) = (self.of_whole_orbits(), self.layers.members());
        for (slot, &place) in positions.iter().enumerate() {
            let (place, Some(piece)) = (place as usize, piece(slot)) else { continue };
            let Ok(orbit) = usize::try_from(orbits[place]) else { continue };
            let mut bits = whole[orbit] | members.map_or(0, |of| of.places[place] | of.pieces[piece as usize]);
            while bits != 0 {
                held(bits.trailing_zeros() as usize, slot);
                bits &= bits - 1;
            }
        }
    }

    /// The places on which something stands that a closed lock holds, ascending, and every place of an orbit while a closed
    /// layer cannot be judged. `piece` is the piece on a slot.
    pub(super) fn places(&self, kernel: &Kernel, piece: impl Fn(usize) -> Option<u32>) -> Vec<u32> {
        let (positions, orbits) = (kernel.slot_positions(), kernel.position_orbits());
        let mut held = vec![false; PIECES];
        match self.unjudged() {
            Some(_) => held.iter_mut().zip(orbits).for_each(|(held, &orbit)| *held = orbit >= 0),
            None => self.slots(kernel, piece, |_, slot| held[positions[slot] as usize] = true),
        }
        (0..PIECES as u32).filter(|&place| held[place as usize]).collect()
    }

    /// [`Locks::places`] with Jumble off, in the state `state`. A host asks it for every turn that the solver points at, so
    /// the slots are gone through only where a layer is closed: a whole piece stands on every place, whatever the state is.
    pub(super) fn places_in(&self, kernel: &Kernel, state: &Snapshot) -> Vec<u32> {
        if !self.has_layers() {
            let (orbits, locked) = (kernel.position_orbits(), self.singles());
            let held = |&place: &usize| usize::try_from(orbits[place]).is_ok_and(|orbit| locked[orbit] != 0);
            if self.is_empty() {
                return Vec::new();
            }
            note_walk();
            return (0..PIECES).filter(held).map(|place| place as u32).collect();
        }
        let (labels, positions) = (state.labels(), kernel.slot_positions());
        self.places(kernel, |slot| Some(positions[labels[slot] as usize] as u32))
    }

    /// The one question: whether `motion` would move something that a closed lock holds. Every way that changes the
    /// puzzle asks it before the change is made. An error is a fault of an engine and no answer.
    pub fn judge(&self, motion: Motion<'_>) -> Result<Judged, Error> {
        if let Some(judged) = self.known() {
            return Ok(judged);
        }
        match motion {
            Motion::Word { kernel, base, recipe, effect } => {
                Ok(self.judge_word(kernel, base, recipe, effect, &mut || true)?.expect("nothing stops it"))
            }
            Motion::Turns { context, base, word, end } => self.judge_turns(context, base, word, end),
        }
    }

    /// The answer where it is the same for every change: nothing is closed, or a closed layer cannot be judged.
    fn known(&self) -> Option<Judged> {
        self.is_empty().then_some(Judged::Free).or_else(|| self.unjudged())
    }

    /// The same question of a way whose turns nobody has made yet, for a list of many: `stays` says whether all pieces of
    /// an orbit stand at its end as they do at its start. Under Net the orbits that do not are touched, and under Strict
    /// all of them, since every turn moves pieces of each. The turns and the pieces are not told. Whether such a way moves
    /// a single place or piece that a layer holds is not known here: only [`Locks::judge`] says it.
    pub(super) fn between(&self, stays: impl Fn(usize) -> bool) -> Judged {
        if let Some(unjudged) = self.unjudged() {
            return unjudged;
        }
        let passes = |orbit: &&usize| self.policy == ProtectionMode::Net && stays(**orbit);
        let touch = |lock: Closed, orbits: &[usize]| {
            let orbits: Vec<usize> = orbits.iter().filter(|orbit| !passes(orbit)).copied().collect();
            (!orbits.is_empty()).then(|| Touch { lock, step: None, pieces: Vec::new(), more: 0, orbits })
        };
        let layers = self.layers.all.iter().filter_map(|layer| touch(Closed::of(layer), &layer.orbits));
        let singles = self.orbits().iter().filter_map(|&orbit| touch(Closed::Orbit(orbit), &[orbit]));
        let touches: Vec<Touch> = layers.chain(singles).collect();
        if touches.is_empty() {
            Judged::Free
        } else {
            Judged::Held(touches)
        }
    }

    /// On the labels. A lock's stickers stand where they stood at the start until the first turn that touches one of them,
    /// so under Strict each turn is asked for the slots of the start; and a turn that was free once is free again. `None`
    /// when `go_on`, which is asked before every turn that is judged by itself, says no.
    fn judge_word(
        &self,
        kernel: &Kernel,
        base: &Snapshot,
        recipe: &Recipe,
        effect: &Effect,
        go_on: &mut dyn FnMut() -> bool,
    ) -> Result<Option<Judged>, Error> {
        let (labels, positions, orbits) = (base.labels(), kernel.slot_positions(), kernel.position_orbits());
        let (whole, members) = (self.of_whole_orbits(), self.layers.members());
        let orbit_of = |position: usize| usize::try_from(orbits[position]).ok();
        let mut tally = Tally::new(self.names());
        let turn = |tally: &mut Tally, step: Option<u64>, from: &[i32], to: &[i32]| {
            for (&slot, _) in from.iter().zip(to).filter(|(from, to)| from != to) {
                let place = positions[slot as usize] as usize;
                let piece = positions[labels[slot as usize] as usize] as usize;
                // The centre of a cap has no orbit and never leaves its place: no lock holds it.
                if let Some(orbit) = orbit_of(place) {
                    let own = members.map_or(0, |of| of.places[place] | of.pieces[piece]);
                    tally.meet(piece, whole[orbit] | own);
                }
            }
            tally.turned(step, orbit_of);
        };
        match self.policy {
            ProtectionMode::Net => turn(&mut tally, None, effect.source(), effect.destination()),
            ProtectionMode::Strict => {
                let mut asked = vec![false; c600_kernel::GENERATORS + 1];
                for (at, letter) in kernel.letters(recipe)?.into_iter().enumerate() {
                    if !go_on() {
                        return Ok(None);
                    }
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
        Ok(Some(tally.judged()))
    }

    /// On the poses (KN1.11: a verdict keeps its level). A piece that a lock holds may not stand in another pose.
    fn judge_turns(&self, context: &Context, base: &State, word: &[Twist], end: End<'_>) -> Result<Judged, Error> {
        let mut watch = match self.watch(context, base)? {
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
                        // The word ends here, and what it has touched before is touched.
                        if watch.tally.touches.iter().any(Option::is_some) {
                            break;
                        }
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

    /// What the closed locks hold in `base`, or the layer that cannot be judged there: with Jumble on a place holds the
    /// piece that stands on it whole, and without one nobody can say what it holds.
    ///
    /// An orbit holds the pieces that carry it (the owner's reading of 18 November 2026 for finding B5 of the KN5 boundary
    /// attack: protection holds inside Jumble, so a round trip through Jumble cannot move a protected orbit; KN1.11,
    /// JI.5). The jumbling model numbers its pieces as 600-cell-Full does: both read `slot_piece` and `orbit_id` from
    /// `assets/model.npz`, and a centre piece (`orbit_id` -1) is in no orbit. The pinned menu's model is the session's own:
    /// `pin_menu` refuses a menu of another model (`KN1:input.identity_mismatch`). No label verdict crosses into Jumble
    /// (chapter 03: no label-to-pose protection transport; KN1.11: a verdict keeps its level). The engine judges these
    /// pieces at pose level, `m_A(w) = 1` (`KN2:protection.piece_would_move`), which is stricter than the label verdict: a
    /// word that keeps every one of their poses moves no sticker of them. From solved, each item at grips 0 and 1 of the
    /// pinned menu moves pieces of all 35 orbits, so while an orbit is locked such a pose move commits only after the
    /// solver lets the orbit go, with a confirmation (LI.26).
    pub(super) fn watch(&self, context: &Context, base: &State) -> Result<Result<Watch, Judged>, Error> {
        if let Some(unjudged) = self.unjudged() {
            return Ok(Err(unjudged));
        }
        let (whole, members, singles) = (self.of_whole_orbits(), self.layers.members(), self.singles());
        debug_assert_eq!(base.pose_ids().len(), PIECES);
        let mut own = members.map_or_else(|| vec![0; PIECES], |of| of.pieces.clone());
        if self.layers.all.iter().any(|layer| !layer.places.is_empty()) {
            let on = standing(context, base)?;
            for (at, layer) in self.layers.all.iter().enumerate() {
                let empty = |place: &&u32| on[**place as usize] == NOBODY;
                if let Some(place) = layer.places.iter().filter(empty).min() {
                    return Ok(Err(Judged::Unjudged { lock: Closed::of(layer), why: nobody(*place) }));
                }
                layer.places.iter().for_each(|&place| own[on[place as usize] as usize] |= 1 << at);
            }
        }
        let of = |(&orbit, own): (&i16, Bits)| usize::try_from(orbit).map_or(0, |orbit| whole[orbit] | own);
        let held: Vec<Bits> = context.model.orbit_id.iter().zip(own).map(of).collect();
        let guard = (0..PIECES as u32).filter(|&piece| held[piece as usize] != 0).collect();
        let (strict, tally) = (self.policy == ProtectionMode::Strict, Tally::new(self.names()));
        let singles = singles.iter().fold(0, |all, bits| all | bits);
        Ok(Ok(Watch { strict, singles, held, guard, conflicts: Vec::new(), tally }))
    }

    /// The pieces that no turn from `base` may move with Jumble on, ascending: what a host that shows a turn before it is
    /// made gives the engine to guard. While a closed layer cannot be judged it is every piece that a turn can move.
    pub fn held(&self, context: &Context, base: &State) -> Vec<u32> {
        if self.is_empty() {
            return Vec::new();
        }
        let movable = || (0..PIECES as u32).filter(|&piece| context.model.orbit_id[piece as usize] >= 0).collect();
        match self.watch(context, base) {
            Ok(Ok(watch)) => watch.guard,
            Ok(Err(_)) | Err(_) => movable(),
        }
    }

    /// Why the engine refused `word` from `base`: one of its turns cannot be made, or it moves one of the pieces that the
    /// locks gave it to guard, and then the judge says whose they are.
    pub(crate) fn refused(&self, context: &Context, base: &State, word: &[Twist], refused: levels::Refused) -> Error {
        let error = Error::from(refused.refusal);
        let Some(report) = refused.protection else { return error };
        let end = if report.mode == ProtectionMode::Net { End::Moved(&report.pieces) } else { End::Unknown };
        match self.judge(Motion::Turns { context, base, word, end }) {
            Ok(judged) => judged.unless_free(|| error.clone()).err().unwrap_or(error),
            Err(_) => error,
        }
    }

    /// The retained word `recipe` from `base`, whose turns the kernel has made, with what the locks say of it.
    pub(crate) fn turned(
        &self,
        kernel: &Kernel,
        base: &Snapshot,
        recipe: &Recipe,
        turned: Derivation,
    ) -> Result<Turned, Error> {
        Ok(self.turned_while(kernel, base, recipe, turned, &mut || true)?.expect("nothing stops it"))
    }

    /// [`Locks::turned`], or `None` when `go_on`, which is asked before every turn that is judged by itself, says no.
    pub(crate) fn turned_while(
        &self,
        kernel: &Kernel,
        base: &Snapshot,
        recipe: &Recipe,
        turned: Derivation,
        go_on: &mut dyn FnMut() -> bool,
    ) -> Result<Option<Turned>, Error> {
        let c600_kernel::Derived { state, word, effect, .. } = match turned {
            Derivation::Derived(derived) => derived,
            Derivation::Refused(refused) => return Err(refused.refusal.into()),
        };
        let judged = match self.known() {
            Some(judged) => judged,
            None => match self.judge_word(kernel, base, recipe, &effect, go_on)? {
                Some(judged) => judged,
                None => return Ok(None),
            },
        };
        Ok(Some(Turned { state, word, effect, judged }))
    }

    /// The state that `recipe` reaches from `base`, for a row of a program that derives one, or why the locks bar it.
    pub fn derive(&self, kernel: &Kernel, base: &Snapshot, recipe: &Recipe) -> Result<Result<Snapshot, Barred>, Error> {
        let turned = kernel.derive(base, recipe, &ProtectedSet::none()).map_err(kernel_error)?;
        let Turned { state, word, judged, .. } = self.turned(kernel, base, recipe, turned)?;
        let Err(error) = judged.free() else { return Ok(Ok(state)) };
        let refused = kernel.derive_while(self.policy, base, recipe, &self.orbits, &mut || true);
        let certificates = match refused.map_err(kernel_error)? {
            Some(Derivation::Refused(refused)) => refused.certificates,
            _ => Vec::new(),
        };
        let strict = self.policy == ProtectionMode::Strict;
        // A layer that cannot be judged refuses the first turn.
        let step = strict.then(|| judged.first_step().unwrap_or(1));
        Ok(Err(Barred { word, step, error, certificates }))
    }

    /// The `replay` row's answer for `recipe` from `base`.
    pub fn replay(&self, kernel: &Kernel, base: &Snapshot, recipe: &Recipe) -> Result<Replayed, Error> {
        let strict = Locks { policy: ProtectionMode::Strict, ..self.clone() };
        let turned = kernel.derive(base, recipe, &ProtectedSet::none()).map_err(kernel_error)?;
        let Turned { effect, judged, .. } = strict.turned(kernel, base, recipe, turned)?;
        let step = match &judged {
            Judged::Unjudged { .. } => (effect.primitive_count > 0).then_some(1),
            judged => judged.first_step(),
        };
        let conflicts: BTreeSet<usize> = match &judged {
            Judged::Held(touches) => {
                let first = touches.iter().filter(|touch| touch.step == step);
                first.flat_map(|touch| touch.orbits.iter().copied()).collect()
            }
            _ => BTreeSet::new(),
        };
        Ok(Replayed { effect, whole: self.whole_orbits(), step, conflicts: conflicts.into_iter().collect() })
    }

    /// What the key of a derived value says of the locks that it was derived under.
    pub fn key(&self) -> String {
        let orbits = crate::values::protection_key(self.policy, self.orbits());
        if self.layers.all.is_empty() {
            return orbits;
        }
        format!("{orbits}+{}", self.layers.digest())
    }

    /// KN2.4's protection row of a retained word for the orbits that are locked by themselves, as its preview shows it.
    pub(super) fn row(&self, kernel: &Kernel, recipe: &Recipe, turned: &Turned) -> Result<Protection, Error> {
        Ok(match self.policy {
            ProtectionMode::Net => kernel.protection(&turned.effect, &self.orbits),
            ProtectionMode::Strict => kernel.strict_protection(recipe, &self.orbits)?,
        })
    }
}
