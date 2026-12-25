//! The applied filter's display (LP3 plan, C6; K2 P5 A1): the applied filter in `filter.apply`, resolved on the
//! command layer to its members, and a representation's layout filtered to them (LB4.4).
//!
//! 1. With no record `filter.apply`, no filter applies ([`Applied::None`]).
//! 2. A versioned `filter-1` [`StoredFilter`] resolves directly from the durable record after checking its format
//!    version and model identity, surviving predicate overwrites, newer previews, undo/redo and session reopen.
//! 3. An exact legacy two-field record `{"epoch": {"int": "..."}, "job": {"int": "..."}}` resolves only while its
//!    original preview and predicate reads still stand in the current epoch, and never reconstructs from the latest
//!    `structure.layer`. Otherwise the record is preserved and [`Unavailable`] reports the specific reason.
//! 4. Unknown versions, malformed payloads and incompatible models report [`Unavailable`], never an empty or
//!    show-everything filter.
//!
//! [`Applied::show`] then gives the representation with the occurrences [`Applied::keeps`] accepts
//! ([`Representation::filtered`]): its layout, instances and source map are rebuilt, and its analysed set stays as it
//! was (LB4.4, CT-LB4-03).

use std::collections::BTreeSet;

use c600_command::{
    decode_legacy_apply_ref, decode_legacy_layer_predicate, CommandLayer, RecordRead, Store, StoredFilter,
    StoredFilterError,
};
#[cfg(test)]
use c600_command::RecordValue;
use c600_display::plan::ObjectId;

use crate::layout::{LayoutError, Representation};

/// The record the tool's `apply_filter` writes: the `FilterPreviewRef` of the applied filter preview.
pub const APPLIED_RECORD: &str = "filter.apply";

/// The record the tool's `layer_predicate` writes: a layer predicate, its cell and layer.
pub const PREDICATE_RECORD: &str = "structure.layer";

/// The members of an applied layer predicate, as LP2's `CommandLayer::layer_members` gives them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Members {
    pub cell: u32,
    pub layer: u32,
    /// The layer's positions, each named by its home position.
    pub pieces: BTreeSet<u32>,
    /// The positions' home slots.
    pub slots: BTreeSet<u32>,
}

/// Why the display does not show an applied filter. The layout is then shown unfiltered and the record is preserved.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Unavailable {
    /// The record `filter.apply`, or the legacy predicate's record, holds a malformed value.
    Form,
    /// The stored filter names an unknown format version.
    UnknownVersion(String),
    /// The stored filter belongs to another model.
    OtherModel,
    /// The stored filter is valid but is not a single-layer predicate this display projects.
    UnsupportedDefinition,
    /// A legacy applied filter preview was made in another engine epoch: the session has been reopened since, and a
    /// reopen keeps no filter preview.
    OtherEpoch,
    /// A legacy applied filter preview is no longer kept by the layer: it went stale and was dropped when a newer
    /// preview was kept.
    NotKept,
    /// A record a legacy applied filter read has been written since the filter preview read it.
    PredicateWritten,
    /// The command layer refused the members with this code, one of `CommandLayer::layer_members`' refusals: with
    /// Jumble on, `KN5:input.retained_tool_needs_jumble_off`, and for a cell or a layer that names none,
    /// `KN2:input.named_object_invalid`.
    Refused(&'static str),
}

/// The applied filter as the display reads it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Applied {
    /// No filter is applied: the session holds no record `filter.apply`.
    None,
    /// The members of the applied layer predicate.
    Members(Members),
    /// A filter is applied, and the display cannot show it.
    Unavailable(Unavailable),
}

impl Applied {
    /// The applied filter on `layer` now. It reads the records and the filter preview the layer holds and the members
    /// of one layer, and changes nothing.
    pub fn read<S: Store>(layer: &CommandLayer<S>) -> Applied {
        match resolve(layer) {
            Ok(Some(members)) => Applied::Members(members),
            Ok(None) => Applied::None,
            Err(why) => Applied::Unavailable(why),
        }
    }

    /// Whether the display shows an occurrence of `object`. With the members of an applied filter: a slot when it is a
    /// member, a sticker when its home slot is, a piece when its home position is, a certificate point when its
    /// witness piece's home position is, and no cell, grip, cap or orbit, which the members do not name. Without them,
    /// every occurrence.
    pub fn keeps(&self, object: &ObjectId) -> bool {
        let Applied::Members(members) = self else { return true };
        match object {
            ObjectId::Slot(slot) | ObjectId::Sticker(slot) => members.slots.contains(slot),
            ObjectId::Piece(piece) | ObjectId::Point { witness: piece, .. } => members.pieces.contains(piece),
            ObjectId::Cell(_) | ObjectId::Grip(_) | ObjectId::Cap(_) | ObjectId::Orbit(_) => false,
        }
    }

    /// `representation` as the display shows it: filtered to the occurrences [`Applied::keeps`] accepts while a filter
    /// applies, and as given otherwise. A filter leaves the analysed set as it was (LB4.4); it refuses a layout that
    /// [`Representation::filtered`] cannot filter.
    pub fn show(&self, representation: &Representation) -> Result<Representation, LayoutError> {
        match self {
            Applied::Members(_) => representation.filtered(|occurrence| self.keeps(&occurrence.object)),
            Applied::None | Applied::Unavailable(_) => Ok(representation.clone()),
        }
    }
}

/// Resolves `filter.apply`: durable `filter-1` definitions directly, or exact legacy `{epoch, job}` references only
/// while their original preview and reads stand.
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
    let stored = match StoredFilter::from_payload_for_model(&applied.payload, &layer.revision().identity) {
        Ok(stored) => stored,
        Err(StoredFilterError::UnknownVersion(version)) => return Err(Unavailable::UnknownVersion(version)),
        Err(StoredFilterError::WrongModel { .. }) => return Err(Unavailable::OtherModel),
        Err(StoredFilterError::Malformed(_)) => return Err(Unavailable::Form),
    };
    let (cell, named) = stored.as_layer_predicate().ok_or(Unavailable::UnsupportedDefinition)?;
    layer_members(layer, cell, named).map(Some)
}

fn layer_members<S: Store>(layer: &CommandLayer<S>, cell: u32, named: u32) -> Result<Members, Unavailable> {
    let members = layer
        .layer_members(i64::from(cell), i64::from(named))
        .map_err(|error| Unavailable::Refused(error.code))?;
    let narrow = |items: &[usize]| items.iter().map(|&n| n as u32).collect();
    Ok(Members {
        cell: members.cell as u32,
        layer: members.layer as u32,
        pieces: narrow(&members.pieces),
        slots: narrow(&members.slots),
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
