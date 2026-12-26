//! The solver's working orbit and the two buffers (K2; draft). **Not built yet**: every row of this file answers
//! [`code::ROW_NOT_BUILT`], and no orbit and no buffer is known. What the other packages read is here already, so that
//! they build against it: [`working_orbit`], [`buffers`] and [`reserved`].
//!
//! [`CommandLayer::working_orbit`] is another thing until then: the orbit that the window's filter was last told, which no
//! record holds. The record becomes the one source of both.
//!
//! The records that this file will own: `solving/orbit`, `{"orbit": n}`; `solving/buffer/a` and `solving/buffer/b`,
//! `{"position": p}`. The solver names each of them; the program chooses none.

use super::*;

const ROWS: [&str; 3] = ["orbit.switch", "buffer.assign", "protection.orbit.unlock"];

pub(super) fn row(id: &str) -> bool {
    ROWS.contains(&id)
}

/// Whether only a row of this file writes the record `name`: none before the rows are built.
pub fn reserved(_name: &str) -> bool {
    false
}

/// Whether a replayed write of `name` under `row` is this file's to judge ([`CommandLayer::replay_role`]).
pub(super) fn judges(_row: &str, name: &str) -> bool {
    reserved(name)
}

/// The orbit that the solver works on, or none.
pub fn working_orbit<S: Store>(_layer: &CommandLayer<S>) -> Option<i64> {
    None
}

/// The positions of the buffers A and B, each as far as the solver assigned it.
pub fn buffers<S: Store>(layer: &CommandLayer<S>) -> [Option<i64>; 2] {
    // stand-in until package 2 is joined
    ["solving/buffer/a", "solving/buffer/b"].map(|name| layer.record(name)?.payload.get("position")?.as_i64())
}

impl<S: Store> CommandLayer<S> {
    pub(super) fn roles_gate(&self, id: &str) -> Result<(), Error> {
        Err(not_built(id))
    }

    /// The check of a role row's arguments, for its availability and before its write.
    pub(super) fn check_role(&self, _id: &str, _args: &Value) -> Result<(), Error> {
        Ok(())
    }

    pub(super) fn write_role(
        &mut self,
        _caller: &Caller,
        invocation: &Invocation,
        _request: &str,
    ) -> Result<(Option<u64>, Status), Error> {
        Err(not_built(&invocation.row))
    }

    pub(super) fn replay_role(&self, tx: &Transaction, name: &str, _value: &RecordValue) -> Result<(), String> {
        Err(format!("a write of `{name}` under `{}` that no role row makes", tx.row))
    }
}
