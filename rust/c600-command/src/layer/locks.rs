//! The seat of the layers of locks (the round of the ADR changes; owner, 31 December 2026).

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

impl<S: Store> CommandLayer<S> {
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
