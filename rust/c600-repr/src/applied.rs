//! The applied filter's display (LP3 plan, C6; K2 P5 A1, P5-08, P5-09): the filter that the command layer has applied,
//! and a representation's layout filtered to its members (LB4.4).
//!
//! 1. The layer resolves the record `filter.apply`: [`CommandLayer::resolve_applied_membership`] checks it as every
//!    other consumer does, also a reference from before `filter-1`. This module reads no filter record itself. It
//!    projects the answer onto display objects.
//! 2. With no record `filter.apply`, no filter applies ([`Applied::None`]).
//! 3. A filter that the layer cannot use now is a state of its own with its reason ([`Unavailable`]), and the record is
//!    kept: [`Applied::keeps`] and [`Applied::eligible_work`] return `false`, so no piece counts as eligible work
//!    because of it, [`Applied::show`] shows the pieces as without a filter beside the reason, and the mechanically
//!    analysed set stays unrestricted.

use std::collections::BTreeSet;

use c600_command::{CommandLayer, FilterUnavailable, Store};
use c600_display::plan::ObjectId;

use crate::layout::{LayoutError, Representation};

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
    /// The record `filter.apply` holds a malformed or semantically invalid value.
    Form,
    /// The stored filter waits for the names of the session's objects: no exact model is loaded yet.
    AwaitingNames,
    /// The stored filter names an unknown format version.
    UnknownVersion(String),
    /// The stored filter belongs to another model.
    OtherModel,
    /// A referenced named set or saved query changed provider, kind, definition, origin, or went missing/ambiguous.
    DependencyChanged(String),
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

impl From<FilterUnavailable> for Unavailable {
    fn from(why: FilterUnavailable) -> Unavailable {
        match why {
            FilterUnavailable::Form(_) => Unavailable::Form,
            FilterUnavailable::AwaitingNames => Unavailable::AwaitingNames,
            FilterUnavailable::UnknownVersion(version) => Unavailable::UnknownVersion(version),
            FilterUnavailable::OtherModel => Unavailable::OtherModel,
            FilterUnavailable::DependencyChanged(detail) => Unavailable::DependencyChanged(detail),
            FilterUnavailable::OtherEpoch => Unavailable::OtherEpoch,
            FilterUnavailable::NotKept => Unavailable::NotKept,
            FilterUnavailable::PredicateWritten => Unavailable::PredicateWritten,
            FilterUnavailable::Refused(code) => Unavailable::Refused(code),
        }
    }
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
    /// The applied filter on `layer` now, as the layer resolves it. Changes nothing.
    pub fn read<S: Store>(layer: &CommandLayer<S>) -> Applied {
        match layer.resolve_applied_membership() {
            Ok(None) => Applied::None,
            Ok(Some(resolved)) => Applied::Members(Members {
                cell: resolved.layer.map(|(cell, _)| cell),
                layer: resolved.layer.map(|(_, layer)| layer),
                pieces: resolved.visible_pieces,
                slots: resolved.visible_slots,
                work_pieces: resolved.work_pieces,
                work_slots: resolved.work_slots,
            }),
            Err(why) => Applied::Unavailable(why.into()),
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
