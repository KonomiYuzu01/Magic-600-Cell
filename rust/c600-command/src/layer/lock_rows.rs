//! The layers of locks (ADR-D01.65): their records `lock/<n>` ([`super::kept::Lock`]), the three rows that keep, switch
//! and take away a layer, the two older rows of a single place, and what the window reads of them. What a closed layer
//! holds is judged in [`super::locks`].
//!
//! `protection.position.protect` gives a place to the closed layer named [`PLACES`], which it makes when there is none of
//! that name, and `protection.position.release` takes it out of there. A layer holds a place with the piece on it as it is
//! turned, so the first takes `exact` alone: the weaker `position` is refused and never taken for that. It is refused too
//! while the layer is open, since the place would stay free. Neither row turns a layer's switch.
//!
//! Only the solver's own press changes a layer, and it stands in no history, so no step back or forward opens or closes
//! one. Letting go of something that a closed layer holds asks once. An orbit that is locked by itself is no layer here:
//! it stays in the protected set, and the readings name it behind the layers.

use std::sync::{Mutex, PoisonError};

use c600_kernel::{ORBITS, PIECES};

use super::kept::{Block, BlockMode, Holds, Kept, Lock};
use super::locks::*;
use super::*;
use crate::sets::{SavedSet, SAVED_SET_PREFIX};

/// The most layers of a solve.
const LAYERS: usize = 64;
/// The layer of the places that are locked one by one.
const PLACES: &str = "Places";

/// What the command layer remembers of the layers beside their records.
#[derive(Default)]
pub(super) struct Followed {
    /// The records that a row of the locks wrote. A record of such a name in a journal from before the layers is none.
    own: BTreeSet<String>,
    closed: Arc<Layers>,
    /// Which piece stands on every place with Jumble on, for the state with this digest.
    on: Mutex<Option<(String, Arc<Vec<u32>>)>>,
    /// How often a record was written that a layer is made of.
    writes: u64,
    told: Mutex<Option<Told>>,
}

/// What `solve.locks` answered while nothing that it says changed: the list, and the layer that was asked for last. The
/// window reads them for every picture, and an answer goes through all slots.
struct Told {
    of: Standing,
    list: Option<Value>,
    layer: Option<(Value, Value)>,
}

/// All that an answer of `solve.locks` depends on.
#[derive(PartialEq)]
struct Standing {
    state: String,
    jumble: bool,
    policy: ProtectionMode,
    orbits: Vec<usize>,
    writes: u64,
}

/// The members of a set or a block that a layer holds as a group.
pub(super) struct Group {
    kind: &'static str,
    pub(super) places: Vec<u64>,
    pub(super) pieces: Vec<u64>,
}

impl Group {
    /// The members of the record `name` with this `payload` as a group, or why it is none in the puzzle `model`. A block
    /// holds both its places and the pieces that it names.
    pub(super) fn read(name: &str, payload: Option<&Value>, model: &str) -> Result<Group, String> {
        if let Some(set) = name.strip_prefix(SAVED_SET_PREFIX) {
            let payload = payload.ok_or_else(|| format!("the set {set} is missing"))?;
            let stored = SavedSet::from_record(set, model, payload);
            let SavedSet { kind, members, .. } =
                stored.map_err(|error| format!("the set {set} cannot be read ({})", error.detail))?.set;
            let (places, pieces) = if kind == "position" { (members, Vec::new()) } else { (Vec::new(), members) };
            return Ok(Group { kind, places, pieces });
        }
        if let Some(block) = name.strip_prefix(BLOCK_PREFIX) {
            let payload = payload.ok_or_else(|| format!("the block {block} is missing"))?;
            let stored = Block::read(name, payload).map_err(|error| error.detail)?;
            let member = |n: u64| n < PIECES as u64;
            if !stored.members.iter().all(|one| member(one.place) && member(one.piece)) {
                return Err(format!("the block {block} names a place that the puzzle does not have"));
            }
            let (places, pieces) = stored.members.iter().map(|one| (one.place, one.piece)).unzip();
            return Ok(Group { kind: "block", places, pieces });
        }
        Err(format!("`{name}` has no fixed members: a group is a saved set or a block"))
    }
}

/// A layer as a practice copy takes it over ([`CommandLayer::carried_layers`]). The copy has neither the sets nor the
/// blocks of the solve, so the members of its groups come along.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CarriedLayer {
    pub name: String,
    pub on: bool,
    pub places: Vec<u64>,
    pub pieces: Vec<u64>,
    pub orbits: Vec<u64>,
    pub groups: Vec<CarriedGroup>,
}

/// A group of a [`CarriedLayer`] by the name that the solver knows it by. A set has places or pieces, a block has both.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CarriedGroup {
    pub name: String,
    pub places: Vec<u64>,
    pub pieces: Vec<u64>,
}

impl CarriedLayer {
    /// The same layer with its groups' members among its own: two layers that are equal so hold the same.
    pub fn read_in(&self) -> CarriedLayer {
        let whole = |own: &Vec<u64>, of: fn(&CarriedGroup) -> &Vec<u64>| {
            sorted(own.iter().chain(self.groups.iter().flat_map(of)).copied().collect())
        };
        CarriedLayer {
            places: whole(&self.places, |group| &group.places),
            pieces: whole(&self.pieces, |group| &group.pieces),
            groups: Vec::new(),
            ..self.clone()
        }
    }
}

/// What one press makes of a layer.
struct Change {
    record: String,
    before: Option<Lock>,
    after: Option<Lock>,
}

fn invalid(detail: impl Into<String>) -> Error {
    Error::new(code::NAMED_OBJECT_INVALID, detail)
}

fn number_of(record: &str) -> Option<u64> {
    let number = record.strip_prefix(PREFIX)?;
    number.parse().ok().filter(|n: &u64| *n > 0 && n.to_string() == number)
}

fn sorted<T: Ord>(mut list: Vec<T>) -> Vec<T> {
    list.sort_unstable();
    list.dedup();
    list
}

fn as_members(list: &[u64]) -> impl Iterator<Item = u32> + '_ {
    list.iter().map(|&member| member as u32)
}

impl Holds {
    /// Reads an argument in the form of `LayerMembers`: the four lists of the record, with places and pieces of the model
    /// and its orbits. A layer has at most [`MEMBERS`] places and pieces of its own, and as many groups.
    pub(crate) fn of(value: &Value) -> Option<Holds> {
        let lock = [("name", Value::String(String::new())), ("on", Value::Bool(false)), ("holds", value.clone())];
        let holds = Lock::from_payload(&json::object(lock))?.holds;
        let below = |list: &[u64], end: usize| list.iter().all(|&member| member < end as u64);
        let fits = below(&holds.places, PIECES) && below(&holds.pieces, PIECES) && below(&holds.orbits, ORBITS);
        let few = holds.places.len() + holds.pieces.len() <= MEMBERS && holds.groups.len() <= MEMBERS;
        (fits && few).then(|| Holds {
            places: sorted(holds.places),
            pieces: sorted(holds.pieces),
            groups: sorted(holds.groups),
            orbits: sorted(holds.orbits),
        })
    }

    fn is_empty(&self) -> bool {
        self.places.is_empty() && self.pieces.is_empty() && self.groups.is_empty() && self.orbits.is_empty()
    }

    /// Whether everything that `self` names is among what `other` names.
    fn within(&self, other: &Holds) -> bool {
        fn all<T: Ord>(some: &[T], of: &[T]) -> bool {
            some.iter().all(|one| of.binary_search(one).is_ok())
        }
        all(&self.places, &other.places)
            && all(&self.pieces, &other.pieces)
            && all(&self.groups, &other.groups)
            && all(&self.orbits, &other.orbits)
    }
}

/// Whether `more` holds what `fewer` does and one place more.
fn one_more(fewer: &Holds, more: &Holds) -> bool {
    fewer.within(more)
        && more.places.len() == fewer.places.len() + 1
        && (&more.pieces, &more.groups, &more.orbits) == (&fewer.pieces, &fewer.groups, &fewer.orbits)
}

impl Change {
    /// Whether something that is held before is not held after.
    fn lets_go(&self) -> bool {
        let Some(before) = self.before.as_ref().filter(|before| before.on) else { return false };
        match self.after.as_ref().filter(|after| after.on) {
            Some(after) => !before.holds.within(&after.holds),
            None => !before.holds.is_empty(),
        }
    }

    /// The write of the change. A row's write always has a value in the journal, so a layer that is taken away leaves its
    /// record with nothing in it.
    fn write(&self, row: &str) -> RecordWrite {
        let payload = self.after.as_ref().map_or(Value::Null, Lock::to_payload);
        RecordWrite { name: self.record.clone(), value: Some(RecordValue { payload, provenance: row.to_owned() }) }
    }
}

impl CommandLayer {
    /// A layer of its own on a copy of a session's head, under the locks that were closed there: for a run that reads the
    /// copy and writes nothing to it. No record of the copy holds its layers, so a row of the locks would end them.
    pub fn of_copy(kernel: Arc<Kernel>, table: Table, session: &str, head: Snapshot, locks: Locks) -> CommandLayer {
        let (secret, store, Locks { policy, orbits, layers }) = (Secret::fixed([0; 32]), MemoryStore::default(), locks);
        let mut layer = CommandLayer::new(kernel, table, secret, store, session, head, orbits);
        layer.policy = policy;
        layer.layers.closed = layers;
        layer
    }
}

impl<S: Store> CommandLayer<S> {
    /// The locks that are closed now, with the policy in force.
    pub fn locks(&self) -> Locks {
        Locks::with(self.policy, self.protected.clone(), self.layers.closed.clone())
    }

    /// The orbits that are locked by themselves, ascending, as an action of the journal and an answer name them. They say
    /// nothing of the layers, so nobody judges by them: [`CommandLayer::locks`] does.
    pub fn locked_orbits(&self) -> &[usize] {
        self.protected.orbits()
    }

    /// The layers that the solver kept, by their numbers, each with its record and its version.
    fn kept_layers(&self) -> Vec<(&str, u64, Result<Lock, Error>)> {
        let kept = |name: &String| {
            let (name, record) = self.records.get_key_value(name)?;
            let payload = &record.value.as_ref()?.payload;
            (*payload != Value::Null).then(|| (name.as_str(), record.version, Lock::read(name, payload)))
        };
        let mut layers: Vec<_> = self.layers.own.iter().filter_map(kept).collect();
        layers.sort_by_key(|(name, ..)| number_of(name));
        layers
    }

    /// The layers of the solve for a copy of it, in the order of their numbers. A closed layer that nobody can read is an
    /// error, since the copy could not hold what it holds; an open one comes without a group that is none now.
    pub fn carried_layers(&self) -> Result<Vec<CarriedLayer>, Error> {
        let carried = |(_, _, lock): (&str, u64, Result<Lock, Error>)| {
            let Lock { name, on, holds: Holds { places, pieces, groups, orbits } } = lock?;
            let read = |group: &String| match self.group(group) {
                Ok(Group { kind, places, pieces }) => {
                    let short = group.split_once('/').map_or(group.as_str(), |(_, short)| short);
                    let name = if kind == "block" { format!("block {short}") } else { short.to_owned() };
                    // A program may have given a set a name that no press can give.
                    let name = if marks::nameable(&name) { name } else { "group".to_owned() };
                    Some(Ok(CarriedGroup { name, places: sorted(places), pieces: sorted(pieces) }))
                }
                Err(why) => on.then(|| Err(invalid(format!("The layer {name} cannot go into a copy: {why}.")))),
            };
            let groups = groups.iter().filter_map(read).collect::<Result<_, _>>()?;
            Ok(CarriedLayer { name, on, places, pieces, orbits, groups })
        };
        self.kept_layers().into_iter().map(carried).collect()
    }

    /// The layer that `reference` names, as it stands now.
    fn named_layer(&self, reference: &Value) -> Result<(String, Lock), Error> {
        let named = crate::forms::record_ref(reference, PREFIX);
        let layers = self.kept_layers().into_iter();
        let found = layers
            .filter(|(name, version, _)| named == Some((name, *version)))
            .find_map(|(name, _, lock)| Some((name.to_owned(), lock.ok()?)));
        found.ok_or_else(|| Error::new(code::REVISION_GONE, "This layer is gone, or it was changed since."))
    }

    /// The members of the record `name` as a group of a layer, or why it is none now.
    fn group(&self, name: &str) -> Result<Group, String> {
        Group::read(name, self.record(name).map(|value| &value.payload), &self.revision.identity)
    }

    /// The layer `lock` with the members of its groups among its own, and with the first reason why nobody can say what it
    /// holds.
    fn read_in(&self, record: &str, version: u64, lock: &Lock) -> ClosedLayer {
        let Holds { places, pieces, groups, orbits } = &lock.holds;
        let (mut places, mut pieces): (Vec<u32>, Vec<u32>) =
            (as_members(places).collect(), as_members(pieces).collect());
        let mut fault = None;
        for group in groups {
            match self.group(group) {
                Ok(group) => {
                    places.extend(as_members(&group.places));
                    pieces.extend(as_members(&group.pieces));
                }
                Err(why) => fault = fault.or(Some(why)),
            }
        }
        ClosedLayer {
            record: record.to_owned(),
            version,
            name: lock.name.clone(),
            places: sorted(places),
            pieces: sorted(pieces),
            orbits: orbits.iter().map(|&orbit| orbit as usize).collect(),
            fault,
        }
    }

    /// Step 10 for the layers: a record of a layer, or a set or a block that one may hold, was written.
    pub(super) fn follow_locks(&mut self, t: &Transaction) {
        let writes = || t.record.iter().chain(&t.records).map(|write| &write.name);
        for name in writes().filter(|name| name.starts_with(PREFIX)) {
            match WRITERS.contains(&&*t.row) {
                true => self.layers.own.insert(name.clone()),
                false => self.layers.own.remove(name),
            };
        }
        let bears = |name: &String| [PREFIX, SAVED_SET_PREFIX, BLOCK_PREFIX].iter().any(|of| name.starts_with(of));
        if self.layers.own.is_empty() || !writes().any(bears) {
            return;
        }
        self.layers.writes += 1;
        let closed = |(record, version, lock): (&str, u64, Result<Lock, Error>)| match lock {
            Ok(lock) => (lock.on && !lock.holds.is_empty()).then(|| self.read_in(record, version, &lock)),
            Err(error) => {
                let unread = Lock { name: record.to_owned(), on: true, holds: Holds::default() };
                Some(ClosedLayer { fault: Some(error.detail), ..self.read_in(record, version, &unread) })
            }
        };
        let closed = self.kept_layers().into_iter().filter_map(closed).collect();
        self.layers.closed = Arc::new(Layers::new(closed));
    }

    /// Whether the closed locks let the letters `word` be turned now with Jumble off, for a host that shows a turn before it
    /// is made. The commit asks the judge itself.
    pub fn lets_turn(&self, word: &[i64]) -> Result<bool, Error> {
        Ok(self.judges_turn(word)?.is_free())
    }

    /// What the closed locks say of the letters `word`, turned now with Jumble off: the same answer with every lock that
    /// the turn would touch, for a host that says why it shows none.
    pub fn judges_turn(&self, word: &[i64]) -> Result<Judged, Error> {
        self.retained_mode()?;
        let locks = self.locks();
        if locks.is_empty() {
            return Ok(Judged::Free);
        }
        let recipe = self.kernel.word(word)?;
        let turned = self.kernel.derive(&self.current, &recipe, &ProtectedSet::none());
        let turned = locks.turned(&self.kernel, &self.current, &recipe, turned.map_err(kernel_error)?)?;
        Ok(turned.judged)
    }

    /// The places whose pieces the closed locks hold now with Jumble off, ascending: for a host that shows on the solved
    /// puzzle, where the piece of a place has its number, what a turn would move. While a closed layer cannot be judged it
    /// is every place that a turn can move something from.
    pub fn held_places(&self) -> Vec<u32> {
        self.locks().places_in(&self.kernel, &self.current)
    }

    /// The piece that stands whole on every place with Jumble on, [`NOBODY`] where none does.
    fn standing_now(&self, jumbled: &Jumbled) -> Result<Arc<Vec<u32>>, Error> {
        let twists = self.twists.as_ref().expect("Jumble is on under a menu");
        let mut kept = self.layers.on.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some((_, on)) = kept.as_ref().filter(|(digest, _)| *digest == jumbled.digest) {
            return Ok(on.clone());
        }
        let on = Arc::new(standing(&twists.context, jumbled.derived.state())?);
        *kept = Some((jumbled.digest.clone(), on.clone()));
        Ok(on)
    }

    /// Which of `places` no piece stands whole on now. With Jumble off there is none.
    fn empty_place(&self, places: &[u32]) -> Result<Option<u32>, Error> {
        let Some(jumbled) = self.jumbled.as_ref().filter(|_| !places.is_empty()) else { return Ok(None) };
        let on = self.standing_now(jumbled)?;
        Ok(places.iter().copied().find(|&place| on[place as usize] == NOBODY))
    }

    /// Why nobody can say now what `layer` holds.
    fn fault(&self, layer: &ClosedLayer) -> Result<Option<String>, Error> {
        match &layer.fault {
            Some(why) => Ok(Some(why.clone())),
            None => Ok(self.empty_place(&layer.places)?.map(nobody)),
        }
    }

    /// The first closed layer that nobody can judge now, for a list of ways that names no state.
    pub(super) fn unjudged(&self) -> Option<Judged> {
        self.layers.closed.all().iter().find_map(|layer| {
            let why = self.fault(layer).unwrap_or_else(|error| Some(error.detail))?;
            Some(Judged::Unjudged { lock: Closed::of(layer), why })
        })
    }

    /// Whether a row of this file can be pressed now.
    pub(super) fn lock_gate(&self, row: &str) -> Result<(), Error> {
        match row {
            SAVE => Ok(()),
            SWITCH | REMOVE if self.kept_layers().is_empty() => Err(invalid("There is no layer of locks yet.")),
            RELEASE if self.layers_of_places().all(|(_, layer)| layer.holds.places.is_empty()) => {
                Err(invalid("No place is locked by itself."))
            }
            SWITCH | REMOVE | PROTECT | RELEASE => Ok(()),
            _ => self.block_gate(row),
        }
    }

    /// The check of the arguments of a row of this file, for its availability.
    pub(super) fn check_lock(&self, row: &str, args: &Value) -> Result<(), Error> {
        match row {
            _ if WRITERS.contains(&row) => self.lock_change(row, args).map(|_| ()),
            ADD_CURRENT | ADD_HOME | TAKE_OUT => self.free(&BTreeSet::from([self.block_change(row, args)?.name])),
            _ => Ok(()),
        }
    }

    /// The layers that the solver keeps under the name [`PLACES`].
    fn layers_of_places(&self) -> impl Iterator<Item = (String, Lock)> + '_ {
        let named = |(record, _, lock): (&str, u64, Result<Lock, Error>)| Some((record.to_owned(), lock.ok()?));
        self.kept_layers().into_iter().filter_map(named).filter(|(_, lock)| lock.name == PLACES)
    }

    /// What the rows of a single place make of its layer.
    fn place_change(&self, row: &str, args: &Value) -> Result<Change, Error> {
        let form = || Error::new(code::ARGUMENT_FORM, format!("`{row}` was given another form"));
        let place = args.get("position").and_then(blocks::position).ok_or_else(form)?;
        let has = |lock: &Lock| lock.holds.places.binary_search(&place).is_ok();
        let mut layers = self.layers_of_places();
        if row == RELEASE {
            let Some((record, before)) = layers.find(|(_, lock)| has(lock)) else {
                return Err(invalid(format!("The layer {PLACES} does not hold the place {place}.")));
            };
            let mut after = before.clone();
            after.holds.places.retain(|held| *held != place);
            return Ok(Change { record, before: Some(before), after: Some(after) });
        }
        if args.get("mode").and_then(Value::as_str) != Some(BlockMode::Exact.name()) {
            let why =
                "A layer holds a place with the piece on it and with how that piece is turned, so a place is locked \
                       with the mode `exact` and not with `position`.";
            return Err(invalid(why));
        }
        let (closed, open): (Vec<_>, Vec<_>) = layers.partition(|(_, lock)| lock.on);
        let (record, before) = match closed.into_iter().next() {
            Some((record, before)) => (record, Some(before)),
            None if open.is_empty() => (self.next_layer()?, None),
            // Done would say that the place is locked, and only the solver's switch closes a layer.
            None => {
                let why = "is open, and an open layer holds nothing. Close it first, and it takes the place";
                return Err(invalid(format!("The layer {PLACES} {why} {place}.")));
            }
        };
        if before.as_ref().is_some_and(has) {
            return Err(invalid(format!("The layer {PLACES} holds the place {place} already.")));
        }
        let new = || Lock { name: PLACES.to_owned(), on: true, holds: Holds::default() };
        let mut after = before.clone().unwrap_or_else(new);
        after.holds.places = sorted([after.holds.places, vec![place]].concat());
        if after.holds.places.len() + after.holds.pieces.len() > MEMBERS {
            return Err(invalid(format!("The layer {PLACES} holds {MEMBERS} places and pieces, and no layer more.")));
        }
        self.may_hold(&after, before.as_ref())?;
        Ok(Change { record, before, after: Some(after) })
    }

    /// What the row `row` with `args` makes of a layer.
    fn lock_change(&self, row: &str, args: &Value) -> Result<Change, Error> {
        if [PROTECT, RELEASE].contains(&row) {
            return self.place_change(row, args);
        }
        let named = args.get("layer").map(|layer| self.named_layer(layer)).transpose()?;
        let on = args.get("on") == Some(&Value::Bool(true));
        let (record, before) = match named {
            Some((record, before)) => (record, Some(before)),
            None => (self.next_layer()?, None),
        };
        let after = match (row, &before) {
            (REMOVE, _) => None,
            (SWITCH, Some(before)) => Some(Lock { on, ..before.clone() }),
            _ => {
                let name = args.get("name").and_then(Value::as_str).filter(|name| marks::nameable(name));
                let Some(name) = name else {
                    let why = format!(
                        "A name has 1 to {} characters on one line, with no space around it.",
                        marks::NAME_LENGTH
                    );
                    return Err(Error::new(code::ARGUMENT_FORM, why));
                };
                let holds = args.get("holds").and_then(Holds::of);
                let holds =
                    holds.ok_or_else(|| Error::new(code::ARGUMENT_FORM, "`holds` has the members of a layer"))?;
                Some(Lock { name: name.to_owned(), on, holds })
            }
        };
        if let Some(after) = &after {
            self.may_hold(after, before.as_ref())?;
        }
        Ok(Change { record, before, after })
    }

    /// The record of the next new layer. No number is given twice.
    fn next_layer(&self) -> Result<String, Error> {
        if self.kept_layers().len() >= LAYERS {
            return Err(invalid(format!("There are {LAYERS} layers of locks, and no solve has more.")));
        }
        let taken = self.records.keys().filter_map(|name| number_of(name)).max().unwrap_or(0);
        Ok(format!("{PREFIX}{}", taken + 1))
    }

    /// Whether `lock` can be kept as it is. A closed layer must be one that can be judged. An open one may keep a group
    /// that went missing, and takes no new one that is none.
    fn may_hold(&self, lock: &Lock, before: Option<&Lock>) -> Result<(), Error> {
        let had = |group: &String| before.is_some_and(|before| before.holds.groups.contains(group));
        for group in lock.holds.groups.iter().filter(|group| lock.on || !had(group)) {
            self.group(group).map_err(|why| invalid(format!("The layer {} cannot hold it: {why}.", lock.name)))?;
        }
        if lock.on {
            if let Some(why) = self.fault(&self.read_in("", 0, lock))? {
                return Err(invalid(format!("The layer {} cannot be closed: {why}.", lock.name)));
            }
        }
        Ok(())
    }

    /// The rows of the layers and of the blocks. Keeping, switching or taking away a layer, and what a single place joins or
    /// leaves, is one durable write that no undo or redo reaches.
    pub(super) fn write_lock(
        &mut self,
        caller: &Caller,
        invocation: &Invocation,
        request: &str,
    ) -> Result<(Option<u64>, Status), Error> {
        let row = self.known(&invocation.row)?.clone();
        if !WRITERS.contains(&&*row.id) {
            return self.write_block(caller, invocation, request);
        }
        forms::check(&row, argument_names(&row, &invocation.args)?, &self.revision)?;
        let meta = Meta::of(caller, invocation, request);
        let change = self.lock_change(&row.id, &invocation.args)?;
        if change.lets_go() && !meta.confirm {
            let name = &change.before.as_ref().expect("something was held").name;
            let why = format!("The layer {name} is closed, and this lets go of something that it holds. Confirm it.");
            return Err(Error::new(code::CONFIRMATION_REQUIRED, why));
        }
        let result = self.version_before(&change.record);
        let writes = self.checked_writes(&row.id, &result, Cow::Owned(vec![change.write(&row.id)]))?;
        let (confirm, job) = (meta.confirm, self.next_job());
        let mut adoption = self.workspace_adoption(meta, job, writes, None);
        adoption.transaction.confirm = confirm;
        self.transact(adoption)
    }

    /// Whether a stored action under one of the rows is one that the solver's press made there. A group that is
    /// missing now is no fault of the action: the layer that holds it stops every change until it is open.
    pub(super) fn replay_lock(&self, stored: &Transaction) -> Result<(), String> {
        if !WRITERS.contains(&&*stored.row) {
            return Ok(());
        }
        let by_hand = stored.kind == TransactionKind::Workspace
            && matches!(stored.caller, Caller::Shell)
            && stored.budget.is_none();
        let made = match &*stored.records {
            [write] if by_hand && stored.result.as_ref() == Some(&self.version_before(&write.name)) => {
                self.layer_made(stored, write)
            }
            _ => None,
        };
        made.ok_or_else(|| format!("a layer of locks by `{}` that no press of the solver makes", stored.row))
    }

    fn layer_made(&self, stored: &Transaction, write: &RecordWrite) -> Option<()> {
        let layers = self.kept_layers().into_iter();
        let before = layers.filter(|(name, ..)| *name == write.name).find_map(|(.., lock)| lock.ok());
        let after = match &write.value.as_ref()?.payload {
            Value::Null => None,
            payload => Some(Lock::from_payload(payload)?),
        };
        let formed = after.as_ref().is_none_or(|lock| {
            marks::nameable(&lock.name)
                && lock.to_payload().get("holds").and_then(Holds::of).as_ref() == Some(&lock.holds)
        });
        let fits = match (&*stored.row, &before, &after) {
            (SAVE, Some(_), Some(_)) => true,
            (SAVE, None, Some(_)) => self.next_layer().is_ok_and(|next| next == write.name),
            (SWITCH, Some(before), Some(after)) => before.name == after.name && before.holds == after.holds,
            (REMOVE, Some(_), None) => true,
            (PROTECT, None, Some(after)) => {
                after.on
                    && after.name == PLACES
                    && one_more(&Holds::default(), &after.holds)
                    && self.next_layer().is_ok_and(|next| next == write.name)
            }
            (PROTECT | RELEASE, Some(before), Some(after)) => {
                let (fewer, more) = if stored.row == PROTECT { (before, after) } else { (after, before) };
                before.on == after.on
                    && [before, after].iter().all(|lock| lock.name == PLACES)
                    && one_more(&fewer.holds, &more.holds)
            }
            _ => false,
        };
        let change = Change { record: write.name.clone(), before, after };
        (formed && fits && (stored.confirm || !change.lets_go()) && change.write(&stored.row) == *write).then_some(())
    }

    /// Whether the records `names` may be written: a set or a block that a closed layer holds stays as it is until the
    /// layer is open.
    pub(super) fn free(&self, names: &BTreeSet<String>) -> Result<(), Error> {
        let holds =
            |lock: &Lock| lock.on.then(|| lock.holds.groups.iter().find(|group| names.contains(*group)).cloned());
        let held = |(_, _, lock): (&str, u64, Result<Lock, Error>)| {
            let lock = lock.ok()?;
            Some((holds(&lock)??, lock.name))
        };
        let Some((group, name)) = self.kept_layers().into_iter().find_map(held) else { return Ok(()) };
        let group = match group.strip_prefix(SAVED_SET_PREFIX) {
            Some(set) => format!("the set {set}"),
            None => format!("the block {}", group.trim_start_matches(BLOCK_PREFIX)),
        };
        Err(invalid(format!("The layer {name} is closed and holds {group}, which cannot change until it is open.")))
    }

    /// How much of every orbit the closed locks hold now.
    pub fn shares(&self) -> Result<[Share; ORBITS], Error> {
        let mut shares = [Share::None; ORBITS];
        let closed = self.layers.closed.all();
        // Places and pieces are counted only where a layer holds some: a reading may ask for every picture.
        let single = closed.iter().any(|layer| !layer.places.is_empty() || !layer.pieces.is_empty());
        let mut held = vec![false; if single { PIECES } else { 0 }];
        for layer in closed {
            layer.pieces.iter().for_each(|&piece| held[piece as usize] = true);
            self.on_places(&layer.places)?.iter().flatten().for_each(|&piece| held[piece as usize] = true);
        }
        let mut counts = [[0u32; 2]; ORBITS];
        for (&orbit, held) in self.kernel.position_orbits().iter().zip(held) {
            if let Ok(orbit) = usize::try_from(orbit) {
                counts[orbit][usize::from(held)] += 1;
            }
        }
        for (share, [free, held]) in shares.iter_mut().zip(counts) {
            *share = match (free, held) {
                (_, 0) => Share::None,
                (0, _) => Share::Whole,
                _ => Share::Partial,
            };
        }
        let whole = closed.iter().flat_map(|layer| &layer.orbits).chain(self.protected.orbits());
        whole.for_each(|&orbit| shares[orbit] = Share::Whole);
        Ok(shares)
    }

    /// How much of `orbit` the closed locks hold now, for the map of the orbits. Who asks for all of them asks
    /// [`CommandLayer::shares`].
    pub fn of_orbit(&self, orbit: usize) -> Result<Share, Error> {
        Ok(self.shares()?[orbit])
    }

    /// The pieces that stand on `places` now, `None` for a place that no piece stands whole on.
    pub(super) fn on_places(&self, places: &[u32]) -> Result<Vec<Option<u32>>, Error> {
        if let Some(jumbled) = &self.jumbled {
            let on = self.standing_now(jumbled)?;
            return Ok(places.iter().map(|&place| Some(on[place as usize]).filter(|&piece| piece != NOBODY)).collect());
        }
        let places: Vec<i64> = places.iter().map(|&place| place.into()).collect();
        let on = self.kernel.occupants(&self.current, &places)?;
        Ok(on.into_iter().map(|piece| piece.map(|piece| piece as u32)).collect())
    }

    /// What the reading `solve.locks` answers: every layer, and with a `layer` its members and, when `slots` asks for
    /// them, the slots that it holds now.
    pub fn solve_locks(&self, asked: &Value) -> Result<Value, Error> {
        let of = Standing {
            state: self.state_digest().to_owned(),
            jumble: self.jumbled.is_some(),
            policy: self.policy,
            orbits: self.protected.orbits().to_vec(),
            writes: self.layers.writes,
        };
        let mut kept = self.layers.told.lock().unwrap_or_else(PoisonError::into_inner);
        let told = match &mut *kept {
            Some(told) if told.of == of => told,
            other => other.insert(Told { of, list: None, layer: None }),
        };
        let whole = asked.as_object().is_some_and(|fields| fields.is_empty());
        let known = match whole {
            true => told.list.as_ref(),
            false => told.layer.as_ref().filter(|(layer, _)| layer == asked).map(|(_, answer)| answer),
        };
        if let Some(answer) = known {
            return Ok(answer.clone());
        }
        let answer = self.read_locks(asked)?;
        match whole {
            true => told.list = Some(answer.clone()),
            false => told.layer = Some((asked.clone(), answer.clone())),
        }
        Ok(answer)
    }

    fn read_locks(&self, asked: &Value) -> Result<Value, Error> {
        let form =
            || Error::new(code::ARGUMENT_FORM, "the locks are read with a layer, and its slots, or with nothing");
        let fields = asked.as_object().ok_or_else(form)?;
        let slots = match fields.get("slots") {
            Some(Value::Bool(slots)) if fields.contains_key("layer") => *slots,
            None => false,
            Some(_) => return Err(form()),
        };
        if !fields.keys().all(|name| matches!(name.as_str(), "layer" | "slots")) {
            return Err(form());
        }
        let Some(reference) = fields.get("layer") else { return self.all_locks() };
        crate::forms::record_ref(reference, PREFIX).ok_or_else(form)?;
        let (record, lock) = self.named_layer(reference)?;
        let slots = match slots {
            true => {
                let layer = self.read_in(&record, 0, &lock);
                let mut held = Vec::new();
                self.slots_of(vec![layer], ProtectedSet::none(), |_, slot| held.push(Value::Int(slot as i64)))?;
                Value::Array(held)
            }
            false => Value::Null,
        };
        let holds = lock.to_payload().get("holds").cloned().unwrap_or(Value::Null);
        Ok(json::object([("layer", reference.clone()), ("holds", holds), ("slots", slots)]))
    }

    fn all_locks(&self) -> Result<Value, Error> {
        let count = |n: usize| Value::Int(n as i64);
        let layers: Vec<(ClosedLayer, Lock)> = self
            .kept_layers()
            .into_iter()
            .filter_map(|(record, version, lock)| {
                let lock = lock.ok()?;
                Some((self.read_in(record, version, &lock), lock))
            })
            .collect();
        let mut slots = vec![0; layers.len() + ORBITS];
        let read = layers.iter().map(|(layer, _)| layer.clone()).collect();
        self.slots_of(read, self.protected.clone(), |at, _| slots[at] += 1)?;

        let orbits = |orbits: &[usize]| Value::Array(orbits.iter().map(|&orbit| count(orbit)).collect());
        let group = |name: &String| {
            let short = name.split_once('/').map_or(name.as_str(), |(_, short)| short);
            let group = self.group(name).ok();
            json::object([
                ("name", Value::String(short.to_owned())),
                ("kind", group.as_ref().map_or(Value::Null, |group| Value::String(group.kind.to_owned()))),
                ("members", count(group.as_ref().map_or(0, |group| group.places.len().max(group.pieces.len())))),
                ("missing", Value::Bool(group.is_none())),
            ])
        };
        let mut rows = Vec::with_capacity(layers.len() + self.protected.orbits().len());
        for ((layer, lock), slots) in layers.iter().zip(&slots) {
            let unjudged = self.fault(layer)?.map_or(Value::Null, Value::String);
            rows.push(json::object([
                ("layer", layer_ref(&layer.record, layer.version)),
                ("orbit", Value::Null),
                ("name", Value::String(lock.name.clone())),
                ("on", Value::Bool(lock.on)),
                ("places", count(lock.holds.places.len())),
                ("pieces", count(lock.holds.pieces.len())),
                ("orbits", orbits(&layer.orbits)),
                ("groups", Value::Array(lock.holds.groups.iter().map(group).collect())),
                ("slots", count(*slots)),
                ("unjudged", unjudged),
            ]));
        }
        for (&orbit, slots) in self.protected.orbits().iter().zip(&slots[layers.len()..]) {
            rows.push(json::object([
                ("layer", Value::Null),
                ("orbit", count(orbit)),
                ("name", Value::String(Closed::Orbit(orbit).name())),
                ("on", Value::Bool(true)),
                ("places", count(0)),
                ("pieces", count(0)),
                ("orbits", orbits(&[orbit])),
                ("groups", Value::Array(Vec::new())),
                ("slots", count(*slots)),
                ("unjudged", Value::Null),
            ]));
        }
        Ok(json::object([
            ("policy", Value::String(policy_name(self.policy).to_owned())),
            ("layers", Value::Array(rows)),
            ("omitted", count(0)),
        ]))
    }

    /// Gives `held` every slot that each of `layers` and then each of `orbits` holds now, ascending. A piece that stands
    /// off the grid with Jumble on has no slot.
    fn slots_of(
        &self,
        layers: Vec<ClosedLayer>,
        orbits: ProtectedSet,
        held: impl FnMut(usize, usize),
    ) -> Result<(), Error> {
        let locks = Locks::of(self.policy, orbits, layers);
        let (kernel, positions) = (&self.kernel, self.kernel.slot_positions());
        match &self.jumbled {
            Some(jumbled) => {
                let on = self.standing_now(jumbled)?;
                let piece = |slot: usize| Some(on[positions[slot] as usize]).filter(|&piece| piece != NOBODY);
                locks.slots(kernel, piece, held);
            }
            None => {
                let labels = self.current.labels();
                locks.slots(kernel, |slot| Some(positions[labels[slot] as usize] as u32), held);
            }
        }
        Ok(())
    }
}
