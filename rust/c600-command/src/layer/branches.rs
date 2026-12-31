//! The seat of the branches of a solve (the round of the ADR changes; owner, 31 December 2026).

/// H-08's row that goes to the state after an action and begins a line there.
pub const OPEN: &str = "session.branch.open";
/// H-08's row that gives a line a name.
pub const NAME: &str = "session.branch.name";
/// H-08's row that marks a line as the one that the solver keeps.
pub const TAKE: &str = "session.branch.take";
/// H-08's row that hides a line, or shows it again.
pub const DROP: &str = "session.branch.drop";
/// The prefix of the records that keep a line's name and whether it is hidden: `branch/<line>`. A line has the number of
/// the action that opened it, which never changes: the first commit that leaves the older line, or for the first line of a
/// solve the action that began the solve, 0 for the first solve of a session.
pub const PREFIX: &str = "branch/";

pub(super) fn row(id: &str) -> bool {
    matches!(id, OPEN | NAME | TAKE | DROP)
}
