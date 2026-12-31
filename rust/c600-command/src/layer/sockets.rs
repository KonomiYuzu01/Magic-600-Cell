//! The seat of the places where the solver joins a macro to others (ADR-D01.68, revision 7; owner, 31 December 2026).

use super::*;

/// H-08's row that keeps a macro's sockets.
pub const SET: &str = "macro.socket.set";
/// The prefix of the records that keep the sockets of macros.
pub const PREFIX: &str = "macro-socket/";
/// The rows that write under it, and no other does ([`super::OWNERS`]).
pub(super) const ROWS: [&str; 1] = [SET];

pub(super) fn row(id: &str) -> bool {
    ROWS.contains(&id)
}

impl<S: Store> CommandLayer<S> {
    /// Whether a row of this file can be pressed now.
    pub(super) fn socket_gate(&self, row: &str) -> Result<(), Error> {
        Err(not_built(row))
    }

    /// Keeps a macro's sockets. Not built.
    pub(super) fn write_sockets(
        &mut self,
        _caller: &Caller,
        invocation: &Invocation,
        _request: &str,
    ) -> Result<(Option<u64>, Status), Error> {
        Err(not_built(&invocation.row))
    }
}
