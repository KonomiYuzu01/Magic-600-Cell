//! What may pass from a solve's records into a log (ADR-D01.80; the round of the ADR changes).
//!
//! A log goes to other people, and a solve's records hold what the solver wrote for themselves. So this list is closed: a
//! kind of records that is not in it stays in the solve and its backup, and so does a member that its kind does not name
//! here. A new kind needs a decision, and until it has one nothing of it passes.
//!
//! - **Names by which rows and scripts call something pass**: macros and their sockets, sets, saved filters, recordings, the
//!   records that one of these or a part of the draft names, and the modules of a script. The word by which a block was
//!   carried is named only where its own record passes. So do numbers, digests, words of turns, and the rules of
//!   a filter, which the program reads and writes in one form only.
//! - **Sentences stay**: goals, plans, branches, stretches, locks, claims, marked places, and what the solver wrote about a
//!   solve, a step or a macro. So do the names that are only shown, as a stored layout's, which its id says as well, and
//!   the labels of keys.
//! - **Free records stay**, as `workspace.set`, a work sheet or a script's own record: whoever writes one says what is in
//!   it. A record under the name of a kind counts as free if another row ever wrote it.
//!
//! A log says how many texts and records it left out ([`Passing::left_out`]).

use std::collections::{BTreeMap, BTreeSet};

use c600_command::customisation::SHIPPED_LAYOUTS;
use c600_command::layer::{gives_its_form, is_of, own_words, sockets};
use c600_command::macros::MACRO_PREFIX;
use c600_command::{History, RecordValue, RecordWrite, Transaction, TransactionKind};
use c600_kernel::json::Value;

/// What passes of a kind of records.
#[derive(Clone, Copy, Debug)]
enum Goes {
    /// The name, the provenance and these members of the payload, each with all that is in it: the ways to them with spaces
    /// between. A way names the members on it, with `*` for each entry of a list. One that ends with `=shipped` passes only
    /// the id of a layout that the program ships.
    With(&'static str),
    /// Nothing. The log counts the texts in it, or the record as one where its kind names none.
    Stays,
    /// Nothing, and the log does not count it: it says nothing of the solve.
    Apart,
}

/// A change of the customisations: which keys and which layout, with the arrangement of a stored one, and the theme. What
/// an overlay left out is named by its place alone. An id says what the solver called a layout of their own, so only the
/// shipped ones pass.
const OVERLAY: Goes = Goes::With(
    "format base next left_out.*.field \
     before.keymap.*.key before.keymap.*.context before.keymap.*.command \
     before.layouts.*.id=shipped before.layouts.*.arrangement before.layout=shipped before.theme \
     after.keymap.*.key after.keymap.*.context after.keymap.*.command \
     after.layouts.*.id=shipped after.layouts.*.arrangement after.layout=shipped after.theme \
     run.author run.closure run.entry run.module run.policy run.source keys.sha256",
);

/// The decision for every kind of [`c600_command::layer::record_kinds`].
const DECIDED: [(&str, Goes); 40] = [
    ("session/start", Goes::With("action session")),
    ("set/", Goes::With("kind members model name revision")),
    // A frame is the window's own, and the solver writes nothing into it.
    ("grip/", Goes::With("anchor model map.*.cap map.*.frame")),
    (
        "macro/",
        Goes::With(
            "alphabet identity keys length letters literal name start source.digest source.history source.import \
             source.menu source.recipe source.record source.ways",
        ),
    ),
    ("macro-socket/", Goes::With("sockets.*.name sockets.*.slot sockets.*.type")),
    ("block/", Goes::With("members.*.mode members.*.piece members.*.place members.*.slots")),
    // A typed word has its turns, and a macro its name and its version, where the macro goes as well ([`Passing::leaves`]).
    ("block-reference/", Goes::With("block word.digest word.letters word.record word.version")),
    // The two last ones are the form of the earliest builds.
    ("filter.apply", Goes::With("bindings format kind members model references revision rules epoch job")),
    (
        "filter/draft",
        Goes::With(
            "composition format target definition.bindings definition.format definition.kind definition.members \
             definition.model definition.references definition.revision definition.rules",
        ),
    ),
    (
        "filter/saved/",
        Goes::With(
            "format name definition.bindings definition.format definition.kind definition.members definition.model \
             definition.references definition.revision definition.rules",
        ),
    ),
    ("structure.layer", Goes::With("cell layer")),
    ("overlay/change", OVERLAY),
    ("overlay/layout", OVERLAY),
    ("jumble/scramble", Goes::With("base literal menu post scramble")),
    ("solving/target", Goes::With("destination digest head piece state")),
    ("solving/next", Goes::With("destination piece")),
    ("solving/frame", Goes::With("digest frame head slots state target")),
    ("solving/orbit", Goes::With("orbit")),
    ("solving/buffer/a", Goes::With("position")),
    ("solving/buffer/b", Goes::With("position")),
    (
        "solving/draft/",
        Goes::With(
            "parts.*.digest parts.*.inverse parts.*.letters parts.*.record parts.*.scramble parts.*.version parts.*.way",
        ),
    ),
    (
        "draft/recording/",
        Goes::With("worksheet.macro_version worksheet.phases worksheet.roles.*.piece worksheet.roles.*.position"),
    ),
    // The text of the script and the arguments of its calls hold whatever the solver typed while they recorded.
    ("source/recording/", Goes::With("source.edition source.recording source.calls.*.row source.calls.*.step")),
    // Positions and elements of their groups, all of them numbers.
    ("endgame/", Goes::With("parameters")),
    // Turns, or a macro by its name.
    ("reference/", Goes::With("word")),
    ("macro-note/", Goes::Stays),
    ("solve-note/", Goes::Stays),
    ("checkpoint/", Goes::Stays),
    ("goal/", Goes::Stays),
    ("branch/", Goes::Stays),
    ("lock/", Goes::Stays),
    ("plan/", Goes::Stays),
    ("stretch/", Goes::Stays),
    ("claim/", Goes::Stays),
    ("research.", Goes::Stays),
    // It names the solve that a practice copy is of, and when its macros were saved.
    ("session/things/", Goes::Apart),
    ("session.timer.start", Goes::Apart),
    ("session.timer.stop", Goes::Apart),
    // It says where files of this computer lie.
    ("box/", Goes::Apart),
    // The window packs its arrangement into it, and the name of the stored one with it.
    ("overlay/hand1", Goes::Apart),
];

/// What passes of the records of one solve.
pub(super) struct Passing<'h> {
    /// The records that a row wrote which does not give them their form.
    free: BTreeSet<&'h str>,
}

impl<'h> Passing<'h> {
    pub(super) fn of(history: &'h History) -> Passing<'h> {
        let free = Self::writers(history).filter(|(row, name)| !gives_its_form(row, name));
        Passing { free: free.map(|(_, name)| name).collect() }
    }

    /// Each write of `history`, its row and its record. An undo and a redo write again what stood before, and are left out.
    fn writers(history: &'h History) -> impl Iterator<Item = (&'h str, &'h str)> {
        let own = |t: &&Transaction| !matches!(t.kind, TransactionKind::Undo | TransactionKind::Redo);
        let writes = |t: &'h Transaction| t.record.iter().chain(&t.records).map(|write| (&*t.row, &*write.name));
        history.transactions.iter().filter(own).flat_map(writes)
    }

    /// The decision for the record `name`, `None` where there is none.
    fn decided(&self, name: &str) -> Option<Goes> {
        let of = DECIDED.iter().find(|(kind, _)| is_of(name, kind)).map(|(_, goes)| *goes);
        // The sockets go with their macro.
        let of_macro = name.strip_prefix(sockets::PREFIX).map(|of| format!("{MACRO_PREFIX}{of}"));
        let free = self.free.contains(name) || of_macro.is_some_and(|of| self.free.contains(&*of));
        of.filter(|goes| matches!(goes, Goes::Stays) || !free)
    }

    /// What passes of `payload`, by the ways of its kind. The word by which a block was carried is named
    /// only where its own record goes: what stays at home is not named in what goes out, and a digest names it as well.
    fn leaves(&self, payload: &Value, ways: &str) -> Value {
        let of = payload.get("word").and_then(|word| word.get("record")).and_then(Value::as_str);
        let home = of.is_some_and(|of| !matches!(self.decided(of), Some(Goes::With(_))));
        of_ways(payload, &ways.split(' ').filter(|way| !(home && way.starts_with("word."))).collect::<Vec<_>>())
    }

    /// What a log says of `write`, in the record's own form, or `None` where nothing of it passes.
    pub(super) fn part(&self, write: &RecordWrite) -> Option<Value> {
        let Goes::With(ways) = self.decided(&write.name)? else { return None };
        let Value::Object(mut says) = write.to_json() else { unreachable!("a write is an object") };
        if let Some(value) = &write.value {
            let payload = self.leaves(&value.payload, ways);
            let Some(Value::Object(held)) = says.get_mut("value") else { unreachable!("a value is an object") };
            held.insert("payload".to_owned(), payload);
        }
        Some(Value::Object(says))
    }

    /// The records that stand at the end of `history`, by their names, without those that the solver or an undo took away.
    fn standing(history: &'h History) -> impl Iterator<Item = (&'h str, &'h RecordValue)> {
        let writes = history.transactions.iter().flat_map(|t| t.record.iter().chain(&t.records));
        let stand: BTreeMap<&str, &RecordWrite> = writes.map(|write| (&*write.name, write)).collect();
        stand.into_iter().filter_map(|(name, write)| Some((name, write.value.as_ref()?)))
    }

    /// How many of the solver's own texts the records under `prefix` have that stand at the end of `history`.
    pub(super) fn words_of(history: &'h History, prefix: &str) -> usize {
        let under = Self::standing(history).filter(|(name, _)| name.starts_with(prefix));
        under.filter_map(|(name, held)| own_words(name, Some(&held.payload))).sum()
    }

    /// Those of them that a row of their kind wrote last. An undo and a redo write again what stood before.
    pub(super) fn formed(history: &'h History) -> BTreeMap<&'h str, &'h RecordValue> {
        let last: BTreeMap<&str, &str> = Self::writers(history).map(|(row, name)| (name, row)).collect();
        Self::standing(history)
            .filter(|(name, _)| last.get(name).is_some_and(|row| gives_its_form(row, name)))
            .collect()
    }

    /// How many texts and records of the solver's own stand at the end of `history` and not in its log. A record of which a
    /// part stays counts as one.
    pub(super) fn left_out(&self, history: &'h History) -> usize {
        let stays = |(name, held): (&str, &RecordValue)| match self.decided(name) {
            Some(Goes::With(ways)) => usize::from(!whole(&self.leaves(&held.payload, ways), &held.payload)),
            Some(Goes::Apart) => 0,
            Some(Goes::Stays) | None => own_words(name, Some(&held.payload)).unwrap_or(1),
        };
        Self::standing(history).map(stays).sum()
    }
}

/// The end of a way on which only a shipped layout's id passes.
const SHIPPED: &str = "=shipped";

/// What the ways leave of `value`. An entry of a list keeps its place, and one of which nothing passes is null.
fn of_ways(value: &Value, ways: &[&str]) -> Value {
    let on = |member: &str| -> Option<Vec<&str>> {
        let on = ways.iter().filter_map(|way| {
            let rest = way.strip_prefix(member)?;
            rest.strip_prefix('.').or_else(|| Some(rest).filter(|rest| matches!(*rest, "" | SHIPPED)))
        });
        Some(on.collect::<Vec<_>>()).filter(|on| !on.is_empty())
    };
    let below = |value: &Value, ways: Vec<&str>| match value {
        _ if ways.contains(&"") => value.clone(),
        Value::String(id) if ways.contains(&SHIPPED) && SHIPPED_LAYOUTS.contains(&&**id) => value.clone(),
        _ => of_ways(value, &ways),
    };
    match value {
        Value::Object(members) => {
            let passing = members.iter().filter_map(|(name, value)| Some((name.clone(), below(value, on(name)?))));
            Value::Object(passing.collect())
        }
        Value::Array(list) => match on("*") {
            Some(ways) => Value::Array(list.iter().map(|one| below(one, ways.clone())).collect()),
            None => Value::Null,
        },
        _ => Value::Null,
    }
}

/// Whether nothing of `value` that says something is missing in `part`.
fn whole(part: &Value, value: &Value) -> bool {
    match (part, value) {
        (Value::Object(part), Value::Object(value)) => {
            value.iter().all(|(name, value)| whole(part.get(name).unwrap_or(&Value::Null), value))
        }
        (Value::Array(part), Value::Array(value)) => part.iter().zip(value).all(|(part, value)| whole(part, value)),
        (Value::Null, Value::Array(value)) => value.is_empty(),
        (Value::Null, Value::Object(value)) => value.is_empty(),
        (Value::Null, Value::String(value)) => value.is_empty(),
        (Value::Null, value) => *value == Value::Null,
        _ => true,
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use c600_command::customisation::SHIPPED_LAYOUTS;
    use c600_command::layer::record_kinds;
    use c600_kernel::json::{self, Value};

    /// Never: a kind of records is there and nobody decided what of it may pass into a log, which other people read. What
    /// each member of a kind may hold is in `tests/solve_record.rs`, where a new kind needs its sample as well.
    #[test]
    fn every_kind_of_records_has_a_decision() {
        let decided: Vec<&str> = super::DECIDED.iter().map(|(kind, _)| *kind).collect();
        assert_eq!(decided.iter().copied().collect::<BTreeSet<_>>(), record_kinds().collect());
        assert_eq!(decided.iter().collect::<BTreeSet<_>>().len(), decided.len(), "a kind is decided twice");
    }

    /// The layouts that a log may name are those that the window ships.
    #[test]
    fn the_shipped_layouts_are_those_of_the_window() {
        let file = concat!(env!("CARGO_MANIFEST_DIR"), "/../../tools/looklab/data/design/workspaces.json");
        let shipped = json::parse(&std::fs::read(file).unwrap()).unwrap();
        let layouts = shipped.get("workspaces").and_then(Value::as_array).unwrap();
        let ids: Vec<&str> = layouts.iter().map(|layout| layout.get("id").unwrap().as_str().unwrap()).collect();
        assert_eq!(ids, SHIPPED_LAYOUTS);
    }
}
