//! The layers of locks (ADR-D01.65), read from the journal and never through the program's own judge. A closed layer holds
//! places with the piece that stands on each, pieces wherever they stand, whole orbits, and the members of the sets and
//! the blocks that it names. Beside the layers stand the orbits that are locked by themselves ([`super::replay::Fold`]).
use super::*;
use input::Input;
use std::collections::{BTreeMap, BTreeSet};

/// The rows that keep, close, open and take away a layer, and nobody else does.
pub(crate) const SAVE: &str = "protection.layer.save";
pub(crate) const SWITCH: &str = "protection.layer.switch";
pub(crate) const REMOVE: &str = "protection.layer.remove";
pub(crate) const PROTECT: &str = "protection.position.protect";
pub(crate) const RELEASE: &str = "protection.position.release";
/// What the name of a layer's record begins with.
const PREFIX: &str = "lock/";

#[derive(Clone, Default, PartialEq)]
struct Holds {
    places: BTreeSet<usize>,
    pieces: BTreeSet<usize>,
    orbits: BTreeSet<usize>,
    groups: BTreeSet<String>,
}

impl Holds {
    fn within(&self, other: &Holds) -> bool {
        self.places.is_subset(&other.places)
            && self.pieces.is_subset(&other.pieces)
            && self.orbits.is_subset(&other.orbits)
            && self.groups.is_subset(&other.groups)
    }
}

#[derive(Clone, PartialEq)]
struct Layer {
    name: String,
    on: bool,
    /// What the solver gave it, as the record says it.
    own: Holds,
}

/// The layers as they stand after the last action that was read.
#[derive(Default)]
pub(crate) struct Layers {
    kept: BTreeMap<String, Layer>,
    /// What each closed layer holds, with the members of its groups among its own. `None` where nobody can say it.
    closed: BTreeMap<String, Option<Holds>>,
}

/// An object with exactly the fields `names`.
fn exactly<'a, const N: usize>(value: &'a Value, names: [&str; N]) -> Option<[&'a Value; N]> {
    let fields = value.as_object().filter(|fields| fields.len() == N)?;
    let found: Vec<_> = names.iter().map_while(|name| fields.get(*name)).collect();
    found.try_into().ok()
}

/// Numbers below `end`, ascending and none of them twice.
fn numbers(value: &Value, end: usize, read: impl Fn(&Value) -> Option<usize>) -> Option<BTreeSet<usize>> {
    let list: Vec<usize> = value.as_array()?.iter().map(read).collect::<Option<_>>()?;
    (list.is_sorted_by(|a, b| a < b) && list.last().is_none_or(|&last| last < end)).then(|| list.into_iter().collect())
}

fn plain(value: &Value) -> Option<usize> {
    value.as_i64().and_then(|n| n.try_into().ok())
}

impl Layer {
    fn read(payload: &Value) -> Option<Layer> {
        let [name, Value::Bool(on), holds] = exactly(payload, ["name", "on", "holds"])? else { return None };
        let [places, pieces, orbits, groups] = exactly(holds, ["places", "pieces", "orbits", "groups"])?;
        let listed: Vec<&str> = groups.as_array()?.iter().map(Value::as_str).collect::<Option<_>>()?;
        let own = Holds {
            places: numbers(places, c600_kernel::PIECES, plain)?,
            pieces: numbers(pieces, c600_kernel::PIECES, plain)?,
            orbits: numbers(orbits, c600_kernel::ORBITS, plain)?,
            groups: listed.is_sorted_by(|a, b| a < b).then(|| listed.into_iter().map(str::to_owned).collect())?,
        };
        Some(Layer { name: name.as_str()?.to_owned(), on: *on, own })
    }
}

/// The payload of a write, from its object where the journal keeps it apart, or `None` for a record that is gone.
fn payload(input: &Input, write: &Value) -> Result<Option<Value>> {
    let value = field(write, "value")?;
    let payload = match value.get("object").and_then(Value::as_str) {
        Some(name) => field(&input.object(name)?, "payload")?.clone(),
        None if *value == Value::Null => Value::Null,
        None => field(value, "payload")?.clone(),
    };
    Ok(Some(payload).filter(|payload| *payload != Value::Null))
}

/// The members of the set or the block `name` as it stands before the action `order`, or `None` where it does not read.
fn group(input: &Input, index: &mut Index, name: &str, order: u64) -> Result<Option<Holds>> {
    let Some(at) = index.before(name, order) else { return Ok(None) };
    let written = index.action(at)?;
    let write = history::writes(&written).find(|write| write.get("name").and_then(Value::as_str) == Some(name));
    let Some(stored) = payload(input, write.ok_or_else(|| bad("the record's writer changed"))?)? else {
        return Ok(None);
    };
    let end = c600_kernel::PIECES;
    if name.starts_with("set/") {
        // A set keeps its numbers as `{"int": "…"}`.
        let member = |value: &Value| {
            let [digits] = exactly(value, ["int"])?;
            let digits = digits.as_str()?;
            digits.parse::<usize>().ok().filter(|n| n.to_string() == digits)
        };
        let members = stored.get("members").and_then(|members| numbers(members, end, member));
        return Ok(match (stored.get("kind").and_then(Value::as_str), members) {
            (Some("position"), Some(places)) => Some(Holds { places, ..Holds::default() }),
            (Some("identity"), Some(pieces)) => Some(Holds { pieces, ..Holds::default() }),
            _ => None,
        });
    }
    if name.starts_with("block/") {
        // A block holds the places that it lists and the pieces that belong there.
        let listed = |key: &str| -> Option<BTreeSet<usize>> {
            let number = |member: &Value| member.get(key).and_then(plain).filter(|&n| n < end);
            stored.get("members")?.as_array()?.iter().map(number).collect()
        };
        let (Some(places), Some(pieces)) = (listed("place"), listed("piece")) else { return Ok(None) };
        return Ok(Some(Holds { places, pieces, ..Holds::default() }));
    }
    Ok(None)
}

/// Whether the action is one of a layer of locks. A journal from before the kind `lock` calls it `workspace`.
pub(crate) fn changes(kind: &str, row: &str) -> bool {
    matches!(kind, "lock" | "workspace") && matches!(row, SAVE | SWITCH | REMOVE | PROTECT | RELEASE)
}

impl Layers {
    /// Takes over what the action writes, when it is one of the layers. Every other one has to leave them alone, and the
    /// sets and the blocks that a closed layer holds as well.
    pub fn follow(&mut self, input: &Input, index: &mut Index, tx: &Value) -> Result<()> {
        let row = string(tx, "row")?;
        if changes(string(tx, "kind")?, row) {
            return self.change(input, index, tx, row);
        }
        for write in history::writes(tx) {
            let name = string(write, "name")?;
            if name.starts_with(PREFIX) {
                return Err(missing(format!("a layer of locks that {row} wrote")));
            }
            let held = self.closed.keys().any(|layer| self.kept[layer].own.groups.contains(name));
            ensure(!held, "a change of a group that a closed layer holds")?;
        }
        Ok(())
    }

    fn change(&mut self, input: &Input, index: &mut Index, tx: &Value, row: &str) -> Result<()> {
        let written: Vec<_> = history::writes(tx).collect();
        let [write] = written[..] else { return Err(bad("a change of other than one layer")) };
        let record = string(write, "name")?;
        let number = record
            .strip_prefix(PREFIX)
            .and_then(|n| n.parse::<u64>().ok().filter(|&own| own > 0 && own.to_string() == n));
        ensure(number.is_some(), "a layer without a number")?;
        let read = |stored: Value| Layer::read(&stored).ok_or_else(|| bad("a layer of locks that does not read"));
        let after = payload(input, write)?.map(read).transpose()?;
        let before = self.kept.get(record);
        let one_more = |fewer: &Holds, more: &Holds| {
            fewer.within(more)
                && more.places.len() == fewer.places.len() + 1
                && (&fewer.pieces, &fewer.orbits, &fewer.groups) == (&more.pieces, &more.orbits, &more.groups)
        };
        let fits = match (row, before, &after) {
            (SAVE, _, Some(_)) | (REMOVE, Some(_), None) => true,
            (SWITCH, Some(before), Some(after)) => before.name == after.name && before.own == after.own,
            (PROTECT, None, Some(after)) => after.on && one_more(&Holds::default(), &after.own),
            (PROTECT, Some(before), Some(after)) => before.on == after.on && one_more(&before.own, &after.own),
            (RELEASE, Some(before), Some(after)) => before.on == after.on && one_more(&after.own, &before.own),
            _ => false,
        };
        ensure(fits, "a change of a layer that its row does not make")?;
        let nothing = Holds::default();
        let held = before.filter(|layer| layer.on).map_or(&nothing, |layer| &layer.own);
        let holds = after.as_ref().filter(|layer| layer.on).map_or(&nothing, |layer| &layer.own);
        ensure(held.within(holds) || field(tx, "confirm")? == &Value::Bool(true), "unconfirmed release")?;
        self.closed.remove(record);
        let Some(after) = after else {
            self.kept.remove(record);
            return Ok(());
        };
        if after.on {
            let (mut all, order) = (Some(after.own.clone()), nat(tx, "order")?);
            for name in &after.own.groups {
                let Some(members) = group(input, index, name, order)? else {
                    all = None;
                    break;
                };
                let all = all.as_mut().expect("every group so far reads");
                all.places.extend(members.places);
                all.pieces.extend(members.pieces);
            }
            self.closed.insert(record.to_owned(), all);
        }
        self.kept.insert(record.to_owned(), after);
        Ok(())
    }

    /// The orbits that are held whole: those of the closed layers and `own`, which are locked by themselves.
    pub fn orbits(&self, own: &[usize]) -> Vec<usize> {
        let layers = self.closed.keys().flat_map(|layer| &self.kept[layer].own.orbits);
        own.iter().chain(layers).copied().collect::<BTreeSet<_>>().into_iter().collect()
    }

    /// Which of `count` things, stickers or pieces, a closed lock holds now, or nothing where no lock is closed. `place`
    /// and `piece` say where a thing stands now and whose it is, and `orbit` the orbit of both; a place is `None` while the
    /// thing stands whole on none. A fixed centre never leaves its place, so no lock holds it. What a closed layer holds
    /// on a place without a whole piece is beyond the judge.
    pub fn held(
        &self,
        own: &[usize],
        count: usize,
        orbit: impl Fn(usize) -> usize,
        place: impl Fn(usize) -> Option<usize>,
        piece: impl Fn(usize) -> usize,
    ) -> Result<Vec<bool>> {
        let whole = self.orbits(own);
        if whole.is_empty() && self.closed.is_empty() {
            return Ok(Vec::new());
        }
        let (mut orbits, mut pieces) = ([false; c600_kernel::ORBITS], vec![false; c600_kernel::PIECES]);
        whole.iter().for_each(|&orbit| orbits[orbit] = true);
        let (mut places, mut seen) = (pieces.clone(), pieces.clone());
        for layer in self.closed.values() {
            let layer =
                layer.as_ref().ok_or_else(|| missing("a turn under a closed layer whose group does not read"))?;
            layer.places.iter().for_each(|&place| places[place] = true);
            layer.pieces.iter().for_each(|&piece| pieces[piece] = true);
        }
        let held = (0..count).map(|thing| {
            let at = place(thing);
            at.iter().for_each(|&at| seen[at] = true);
            let moves = orbits.get(orbit(thing));
            moves.is_some_and(|&whole| whole || pieces[piece(thing)] || at.is_some_and(|at| places[at]))
        });
        let held = held.collect();
        if places.iter().zip(&seen).any(|(held, seen)| *held && !seen) {
            return Err(missing("a turn under a closed layer with a place that no whole piece stands on"));
        }
        Ok(held)
    }
}
