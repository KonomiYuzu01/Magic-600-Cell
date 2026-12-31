//! The seat of the places where the solver joins a macro to others (ADR-D01.68, revision 7; owner, 31 December 2026).

/// H-08's row that keeps a macro's sockets.
pub const SET: &str = "macro.socket.set";

pub(super) fn row(id: &str) -> bool {
    id == SET
}
