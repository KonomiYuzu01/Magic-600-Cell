//! The applied filter's display (LP3 plan, C6; K2 P5 A1, P5-08, P5-09): the applied filter in `filter.apply`, resolved
//! on the command layer to its members on the present state, and a representation's layout filtered to them (LB4.4).
//!
//! 1. With no record `filter.apply`, no filter applies ([`Applied::None`]).
//! 2. A versioned `filter-1` [`c600_command::StoredFilter`] (live query, parenthesized or general expression, `none`,
//!    or frozen `identity`/`position`) resolves on the present state after checking its format, model, canonical
//!    semantics, and transitive named dependencies, surviving predicate overwrites, newer previews, undo/redo and reopen.
//! 3. An exact legacy two-field record `{"epoch": {"int": "..."}, "job": {"int": "..."}}` resolves only while its
//!    original preview and predicate reads still stand in the current epoch, and never reconstructs from the latest
//!    `structure.layer`. Otherwise the record is preserved and [`Unavailable`] reports the specific reason.
//! 4. Unknown versions, malformed payloads, incompatible models, and changed named dependencies report [`Unavailable`]
//!    as a state of its own: [`Applied::keeps`] and [`Applied::eligible_work`] return `false` (no piece counts as
//!    eligible work because of it), [`Applied::show`] returns an [`AppliedView`] showing the pieces as without a filter
//!    with `unavailable: Some(reason)`, and the mechanical analysed set remains unrestricted.

use std::collections::BTreeSet;

use c600_command::{
    decode_legacy_apply_ref, decode_legacy_layer_predicate, CommandLayer, FilterUnavailable, RecordRead, Store,
};
#[cfg(test)]
use c600_command::RecordValue;
use c600_display::plan::ObjectId;

use crate::layout::{LayoutError, Representation};

/// The record the tool's `apply_filter` writes: the durable `filter-1` definition (or legacy `FilterPreviewRef`).
pub const APPLIED_RECORD: &str = "filter.apply";

/// The record the tool's `layer_predicate` writes: a layer predicate, its cell and layer.
pub const PREDICATE_RECORD: &str = "structure.layer";

/// The resolved members of an applied filter on the present state (visible and work-eligible positions and slots).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Members {
    /// Zero-based cell when the filter is a single canonical work-layer predicate; `None` for general/frozen filters.
    pub cell: Option<u32>,
    /// Layer depth when the filter is a single canonical work-layer predicate; `None` for general/frozen filters.
    pub layer: Option<u32>,
    /// Visible positions (work + reference-only), each named by its home position.
    pub pieces: BTreeSet<u32>,
    /// Visible positions' home slots.
    pub slots: BTreeSet<u32>,
    /// Work-eligible positions (excludes reference-only positions).
    pub work_pieces: BTreeSet<u32>,
    /// Work-eligible positions' home slots.
    pub work_slots: BTreeSet<u32>,
}

/// Why the display does not apply a filter. The view shows pieces as without a filter alongside this reason, no piece
/// counts as eligible work because of it, and the record is preserved.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Unavailable {
    /// The record `filter.apply`, or the legacy predicate's record, holds a malformed or semantically invalid value.
    Form,
    /// The stored filter names an unknown format version.
    UnknownVersion(String),
    /// The stored filter belongs to another model.
    OtherModel,
    /// A referenced named set or saved query changed provider, kind, definition, version, or went missing/ambiguous.
    DependencyChanged(String),
    /// The stored filter is valid but cannot be evaluated in the current display context.
    UnsupportedDefinition,
    /// A legacy applied filter preview was made in another engine epoch: the session has been reopened since, and a
    /// reopen keeps no filter preview.
    OtherEpoch,
    /// A legacy applied filter preview is no longer kept by the layer: it went stale and was dropped when a newer
    /// preview was kept.
    NotKept,
    /// A record a legacy applied filter read has been written since the filter preview read it.
    PredicateWritten,
    /// The command layer refused evaluation with this code (e.g. `KN5:input.retained_tool_needs_jumble_off`).
    Refused(&'static str),
}

/// The result of projecting a [`Representation`] through [`Applied::show`]: the displayed representation (whose
/// mechanical analysed set is always unrestricted) together with any [`Unavailable`] filter status (P5-09).
#[derive(Clone, Debug, PartialEq)]
pub struct AppliedView {
    pub representation: Representation,
    pub unavailable: Option<Unavailable>,
}

/// The applied filter as the display reads it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Applied {
    /// No filter is applied: the session holds no record `filter.apply`.
    None,
    /// The resolved members of the applied filter on the present state.
    Members(Members),
    /// A filter is applied, and the display cannot resolve it (distinct from [`Applied::None`]).
    Unavailable(Unavailable),
}

impl Applied {
    /// The applied filter on `layer` now. Reads the records, preview, and current state without mutating anything.
    pub fn read<S: Store>(layer: &CommandLayer<S>) -> Applied {
        match resolve(layer) {
            Ok(Some(members)) => Applied::Members(members),
            Ok(None) => Applied::None,
            Err(why) => Applied::Unavailable(why),
        }
    }

    /// Whether the display keeps an occurrence of `object` as a filter member.
    /// - [`Applied::None`]: every occurrence is kept (no filter).
    /// - [`Applied::Members`]: visible slots, stickers, pieces and certificate points are kept; cells, grips, caps and
    ///   orbits are not.
    /// - [`Applied::Unavailable`]: returns `false` — an unavailable filter never falls back to unrestricted membership
    ///   (P5-09).
    pub fn keeps(&self, object: &ObjectId) -> bool {
        match self {
            Applied::None => true,
            Applied::Unavailable(_) => false,
            Applied::Members(members) => match object {
                ObjectId::Slot(slot) | ObjectId::Sticker(slot) => members.slots.contains(slot),
                ObjectId::Piece(piece) | ObjectId::Point { witness: piece, .. } => members.pieces.contains(piece),
                ObjectId::Cell(_) | ObjectId::Grip(_) | ObjectId::Cap(_) | ObjectId::Orbit(_) => false,
            },
        }
    }

    /// Whether `object` counts as interactive eligible work under this applied filter (P5-09).
    /// - [`Applied::None`]: unrestricted (`true`).
    /// - [`Applied::Members`]: only work-scoped members (`work_pieces`/`work_slots`); reference-only members are `false`.
    /// - [`Applied::Unavailable`]: always `false` — no piece counts as eligible work because of an unavailable filter.
    pub fn eligible_work(&self, object: &ObjectId) -> bool {
        match self {
            Applied::None => true,
            Applied::Unavailable(_) => false,
            Applied::Members(members) => match object {
                ObjectId::Slot(slot) | ObjectId::Sticker(slot) => members.work_slots.contains(slot),
                ObjectId::Piece(piece) | ObjectId::Point { witness: piece, .. } => members.work_pieces.contains(piece),
                ObjectId::Cell(_) | ObjectId::Grip(_) | ObjectId::Cap(_) | ObjectId::Orbit(_) => false,
            },
        }
    }

    /// `representation` as the display shows it:
    /// - [`Applied::Members`]: filtered to the occurrences [`Applied::keeps`] accepts (`unavailable: None`).
    /// - [`Applied::None`]: shown unfiltered (`unavailable: None`).
    /// - [`Applied::Unavailable`]: shows the pieces as without a filter and reports `unavailable: Some(reason)`.
    /// In every case the mechanical analysed set remains unrestricted (LB4.4, P5-09).
    pub fn show(&self, representation: &Representation) -> Result<AppliedView, LayoutError> {
        match self {
            Applied::Members(_) => Ok(AppliedView {
                representation: representation.filtered(|occurrence| self.keeps(&occurrence.object))?,
                unavailable: None,
            }),
            Applied::None => Ok(AppliedView { representation: representation.clone(), unavailable: None }),
            Applied::Unavailable(why) => {
                Ok(AppliedView { representation: representation.clone(), unavailable: Some(why.clone()) })
            }
        }
    }
}

/// Resolves `filter.apply`: durable `filter-1` definitions (live or frozen) on the present state, or exact legacy
/// `{epoch, job}` references only while their original preview and reads stand.
fn resolve<S: Store>(layer: &CommandLayer<S>) -> Result<Option<Members>, Unavailable> {
    let Some(applied) = layer.record(APPLIED_RECORD) else { return Ok(None) };
    if let Some((epoch, job)) = decode_legacy_apply_ref(&applied.payload) {
        if epoch != layer.revision().epoch {
            return Err(Unavailable::OtherEpoch);
        }
        let preview =
            layer.filter_preview(job).filter(|preview| preview.deps.epoch == epoch).ok_or(Unavailable::NotKept)?;
        let reads = &preview.resolved.reads;
        if reads.iter().any(|read| RecordRead::of(&read.record, layer.records().get(&read.record)) != *read) {
            return Err(Unavailable::PredicateWritten);
        }
        if !reads.iter().any(|read| read.record == PREDICATE_RECORD) {
            return Err(Unavailable::Form);
        }
        let predicate = layer.record(PREDICATE_RECORD).ok_or(Unavailable::Form)?;
        let (cell, named) = decode_legacy_layer_predicate(&predicate.payload).ok_or(Unavailable::Form)?;
        return layer_members(layer, cell, named).map(Some);
    }
    match layer.resolve_applied_membership() {
        Ok(None) => Ok(None),
        Ok(Some(resolved)) => Ok(Some(Members {
            cell: resolved.layer.map(|(c, _)| c),
            layer: resolved.layer.map(|(_, l)| l),
            pieces: resolved.visible_pieces,
            slots: resolved.visible_slots,
            work_pieces: resolved.work_pieces,
            work_slots: resolved.work_slots,
        })),
        Err(why) => Err(match why {
            FilterUnavailable::Form(_) => Unavailable::Form,
            FilterUnavailable::UnknownVersion(version) => Unavailable::UnknownVersion(version),
            FilterUnavailable::OtherModel => Unavailable::OtherModel,
            FilterUnavailable::DependencyChanged(detail) => Unavailable::DependencyChanged(detail),
            FilterUnavailable::Legacy => Unavailable::Form,
            FilterUnavailable::Refused(err_code) => Unavailable::Refused(err_code),
        }),
    }
}

fn layer_members<S: Store>(layer: &CommandLayer<S>, cell: u32, named: u32) -> Result<Members, Unavailable> {
    let members = layer
        .layer_members(i64::from(cell), i64::from(named))
        .map_err(|error| Unavailable::Refused(error.code))?;
    let narrow = |items: &[usize]| items.iter().map(|&n| n as u32).collect::<BTreeSet<u32>>();
    let pieces = narrow(&members.pieces);
    let slots = narrow(&members.slots);
    Ok(Members {
        cell: Some(members.cell as u32),
        layer: Some(members.layer as u32),
        work_pieces: pieces.clone(),
        work_slots: slots.clone(),
        pieces,
        slots,
    })
}

/// The two natural fields of a record whose payload is a record of exactly those fields, each in the canonical form
/// the tool's entries write, `{"int": "n"}` with `n` in decimal digits without a sign or a leading zero.
#[cfg(test)]
fn naturals(record: &RecordValue, keys: [&str; 2]) -> Option<[u64; 2]> {
    (record.payload.as_object()?.len() == keys.len()).then_some(())?;
    let natural = |key: &str| -> Option<u64> {
        let int = record.payload.get(key)?;
        (int.as_object()?.len() == 1).then_some(())?;
        let digits = int.get("int")?.as_str()?;
        let n: u64 = digits.parse().ok()?;
        (n.to_string() == digits).then_some(n)
    };
    Some([natural(keys[0])?, natural(keys[1])?])
}

#[cfg(test)]
mod tests {
    use c600_kernel::json::{self, Value};

    use super::*;

    fn int(digits: &str) -> Value {
        json::object([("int", Value::String(digits.to_owned()))])
    }

    fn pair(epoch: Value, job: Value) -> Value {
        json::object([("epoch", epoch), ("job", job)])
    }

    /// A record's two naturals are read only in the form the tool's entries write: a record of exactly the two fields,
    /// each `{"int": "n"}` with canonical decimal digits that fit.
    #[test]
    fn a_record_is_read_only_in_the_form_the_entries_write() {
        let read = |payload: &Value| {
            naturals(&RecordValue { payload: payload.clone(), provenance: "block".to_owned() }, ["epoch", "job"])
        };
        assert_eq!(read(&pair(int("3"), int("12"))), Some([3, 12]));
        assert_eq!(read(&pair(int("0"), int("18446744073709551615"))), Some([0, u64::MAX]));
        let loose = json::object([("int", Value::String("3".to_owned())), ("more", Value::Null)]);
        for payload in [
            pair(Value::Int(3), Value::Int(12)),
            json::object([("epoch", int("3"))]),
            json::object([("epoch", int("3")), ("job", int("12")), ("more", int("1"))]),
            pair(int("-3"), int("12")),
            pair(int("+3"), int("12")),
            pair(int("007"), int("12")),
            pair(int("3"), int("00")),
            pair(int(" 3"), int("12")),
            pair(int(""), int("12")),
            pair(int("18446744073709551616"), int("12")),
            pair(loose, int("12")),
            Value::Null,
        ] {
            assert_eq!(read(&payload), None, "{payload:?}");
        }
    }
}
