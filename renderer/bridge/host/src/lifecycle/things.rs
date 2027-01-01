//! The solver's things in a practice copy (wiring round 2, W4): which of them the request takes, the sets that the locks of
//! the copy need beside them, and what the answer says.
//!
//! `things` of `session.practice` is an object of `macros`, `filters`, `keys` and `layouts`, each `true` or `false`. A kind
//! that it does not name comes along, so a request without it takes everything. The layer writes the records
//! ([`c600_command::things`]).
//!
//! What must never happen:
//! - **A name of the copy means another thing than in the solve.** A lock needs its sets also when the solver leaves the
//!   filters behind, and a block comes as sets under names that are made up here. Such a set takes no name that a set or a
//!   filter of the solve has for something else ([`locking`]).
//! - **Something stays behind without a word.** The answer counts every kind, and gives the reason for what stayed ([`told`]).

use c600_command::things::{Brought, Kind, Kinds, Things};
use c600_command::{saved_set_record, CarriedLayer, CommandLayer, SavedSet, SET_SAVE_ROW};
use c600_kernel::json::{self, Value};
use c600_session::JournalStore;

use super::{fail, store_error, text, Making};
use crate::evidence::Held;
use crate::Failure;

/// Every kind that the layer keeps.
pub(super) const ALL: Kinds = Kinds { macros: true, filters: true, keys: true, layouts: true };
/// What a name can be taken by.
const NAMES: Kinds = Kinds { macros: false, filters: true, keys: false, layouts: false };

/// Which things `args` of `session.practice` take along.
pub(super) fn taken(args: &Value) -> Result<Kinds, Failure> {
    let mut kinds = ALL;
    let Some(things) = args.get("things") else { return Ok(kinds) };
    if args.get("fixture").is_some() {
        return Err(fail("`things` are those of the open solve: a fixture has none"));
    }
    let things = things.as_object().ok_or_else(|| fail("`things` must be an object"))?;
    for (name, comes) in things {
        let kind = match name.as_str() {
            "macros" => &mut kinds.macros,
            "filters" => &mut kinds.filters,
            "keys" => &mut kinds.keys,
            "layouts" => &mut kinds.layouts,
            _ => return Err(fail(format!("`things` has no kind `{name}`"))),
        };
        let Value::Bool(comes) = comes else { return Err(fail(format!("`{name}` must be true or false"))) };
        *kind = *comes;
    }
    Ok(kinds)
}

/// The things of a solve as they stood at the request, shared with it.
pub(super) struct Present {
    things: Things,
    /// Its sets and its saved filters, whatever the solver leaves behind.
    names: Things,
}

impl Present {
    pub(super) fn of(layer: &CommandLayer<JournalStore>, kinds: Kinds) -> Present {
        Present { things: layer.things(kinds), names: layer.things(NAMES) }
    }

    /// Writes them into the copy `layer`, which has only begun, and gives what the answer says of them.
    pub(super) fn bring(
        &self,
        held: &Held,
        shell: &mut c600_command::Shell,
        layer: &mut CommandLayer<JournalStore>,
    ) -> Result<Value, Failure> {
        let brought = shell.bring(layer, &self.things).map_err(store_error)?;
        held.brought(&brought.receipts, layer.position().order);
        Ok(told(&brought))
    }

    /// The rows that keep the layers of locks `layers` again in the copy `layer`, each with its switch. What a layer holds of
    /// a set or a block comes first, as a set of the copy: one that came along, where it has the same members, or a new one
    /// under the name of the set, and for a block one of its places and one of its pieces. A new set takes no name by which
    /// a filter would find another thing, in the copy or in the solve.
    pub(super) fn locking(&self, layers: &[CarriedLayer], layer: &CommandLayer<JournalStore>) -> Vec<Making> {
        let list = |members: &[u64]| Value::Array(members.iter().map(|&n| Value::Int(n as i64)).collect());
        let (mut sets, theirs) = (layer.things(NAMES).sets(), self.names.sets());
        let (came, mut rows) = (sets.len(), Vec::new());
        for layer in layers {
            let mut groups = Vec::new();
            for group in &layer.groups {
                let block = !group.places.is_empty() && !group.pieces.is_empty();
                let parts = [("position", "places", &group.places), ("identity", "pieces", &group.pieces)];
                for (kind, part, members) in parts {
                    if members.is_empty() {
                        continue;
                    }
                    let own = if block { format!("{} {part}", group.name) } else { group.name.clone() };
                    let same = |set: &&SavedSet| set.kind == kind && set.members == *members;
                    let stands =
                        sets.iter().filter(same).find(|set| set.name == own).or_else(|| sets.iter().find(same));
                    let name = match stands {
                        Some(set) => set.name.clone(),
                        None => {
                            let free = |name: &String| {
                                let here = sets.iter().any(|set| set.name == *name);
                                // The very set of the solve keeps its name.
                                let there =
                                    self.names.named(name) && !theirs.iter().filter(same).any(|set| set.name == *name);
                                !here && !there
                            };
                            let others = (2..).map(|n| format!("{own} {n}"));
                            let name = [own.clone()].into_iter().chain(others).find(free).expect("a free name");
                            sets.push(SavedSet { name: name.clone(), kind, members: members.clone() });
                            name
                        }
                    };
                    groups.push(text(&saved_set_record(&name)));
                }
            }
            let holds = [
                ("places", list(&layer.places)),
                ("pieces", list(&layer.pieces)),
                ("groups", Value::Array(groups)),
                ("orbits", list(&layer.orbits)),
            ];
            let args = [("name", text(&layer.name)), ("holds", json::object(holds)), ("on", Value::Bool(layer.on))];
            rows.push(Making::Row("protection.layer.save", json::object(args)));
        }
        let set = |SavedSet { name, kind, members }: SavedSet| {
            let args = [("name", text(&name)), ("kind", text(kind)), ("members", list(&members))];
            Making::Row(SET_SAVE_ROW, json::object(args))
        };
        sets.into_iter().skip(came).map(set).chain(rows).collect()
    }
}

/// The name of a kind in the answer.
fn name_of(kind: Kind) -> &'static str {
    match kind {
        Kind::Macro => "macro",
        Kind::MacroNote => "macro_note",
        Kind::MacroSockets => "macro_sockets",
        Kind::Set => "set",
        Kind::SavedFilter => "saved_filter",
        Kind::AppliedFilter => "applied_filter",
        Kind::GripMap => "grip_map",
        Kind::Arrangement => "arrangement",
        Kind::StagedFilter => "staged_filter",
        Kind::MarkedPlace => "marked_place",
    }
}

/// What the answer says: `came`, `{"kind", "count"}` each, and `stayed`, `{"kind", "count", "names", "reason", "why"}` each.
/// `reason` is `left_out` for what the solver did not take, `of_the_solve` for what no copy has, and `unusable` for a record
/// that does not read as its kind. `names` has the names of those that have one.
fn told(brought: &Brought) -> Value {
    let count = |n: usize| Value::Int(n as i64);
    let came =
        brought.came.iter().map(|(kind, n)| json::object([("count", count(*n)), ("kind", text(name_of(*kind)))]));
    let stayed = |kind: Kind, n: usize, names: Vec<Value>, reason: &str, why: &str| {
        json::object([
            ("count", count(n)),
            ("kind", text(name_of(kind))),
            ("names", Value::Array(names)),
            ("reason", text(reason)),
            ("why", text(why)),
        ])
    };
    let out = brought.out.iter();
    let mut stay: Vec<Value> =
        out.map(|(kind, n)| stayed(*kind, *n, Vec::new(), "left_out", "it was left out")).collect();
    let mut left = &brought.left[..];
    while let Some(first) = left.first() {
        // They come by kinds, so those of one reason that follow each other are told together.
        let (alike, rest) =
            left.split_at(left.iter().take_while(|one| (one.kind, &one.why) == (first.kind, &first.why)).count());
        let names = alike.iter().filter(|one| !one.name.is_empty()).map(|one| text(&one.name)).collect();
        let reason =
            if matches!(first.kind, Kind::StagedFilter | Kind::MarkedPlace) { "of_the_solve" } else { "unusable" };
        stay.push(stayed(first.kind, alike.len(), names, reason, &first.why));
        left = rest;
    }
    json::object([("came", Value::Array(came.collect())), ("stayed", Value::Array(stay))])
}
