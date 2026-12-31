//! The seat of the layers of locks (the round of the ADR changes; owner, 31 December 2026).

/// H-08's row that keeps a named layer of locks.
pub const SAVE: &str = "protection.layer.save";
/// H-08's row that turns a layer on or off.
pub const SWITCH: &str = "protection.layer.switch";
/// H-08's row that takes a layer away.
pub const REMOVE: &str = "protection.layer.remove";
/// The prefix of the records that a `LayerRef` names.
pub const PREFIX: &str = "lock/";

pub(super) fn row(id: &str) -> bool {
    matches!(id, SAVE | SWITCH | REMOVE)
}
