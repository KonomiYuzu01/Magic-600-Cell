//! The seat of the branches of a solve (the round of the ADR changes; owner, 31 December 2026).
//!
//! [`OPEN`] and [`SELECT`] move the head, as `session.rollback` does, and no recording keeps them: an action number means
//! nothing in another solve. So what they do to a recording that runs is for the package that builds it to settle.

use super::*;

/// H-08's row that goes to the state after an action and begins a line there.
pub const OPEN: &str = "session.branch.open";
/// H-08's row that goes to a line that is there: `head` is the action to stand after.
pub const SELECT: &str = "session.branch.select";
/// H-08's row that gives a line a name.
pub const NAME: &str = "session.branch.name";
/// H-08's row that marks a line as the one that the solver keeps.
pub const TAKE: &str = "session.branch.take";
/// H-08's row that hides a line, or shows it again.
pub const DROP: &str = "session.branch.drop";
/// The prefix of the records that keep a line's name and whether it is hidden: `branch/<line>`. A line has the number of
/// the action that opened it, which never changes: the first commit that leaves the older line, or for the first line of a
/// solve the action that began the solve, 0 for the first solve of a session ([`super::kept::Branch`]).
pub const PREFIX: &str = "branch/";
/// The rows that write under it, and no other does ([`super::OWNERS`]).
pub(super) const ROWS: [&str; 5] = [OPEN, SELECT, NAME, TAKE, DROP];

pub(super) fn row(id: &str) -> bool {
    ROWS.contains(&id)
}

impl<S: Store> CommandLayer<S> {
    /// Whether a row of this file can be pressed now.
    pub(super) fn branch_gate(&self, row: &str) -> Result<(), Error> {
        Err(not_built(row))
    }

    /// Begins, goes to, names, keeps or drops a line. Not built.
    pub(super) fn write_branch(
        &mut self,
        _caller: &Caller,
        invocation: &Invocation,
        _request: &str,
    ) -> Result<(Option<u64>, Status), Error> {
        Err(not_built(&invocation.row))
    }

    /// What the reading `solve.tree` answers. Not built.
    pub fn solve_tree(&self, _asked: &Value) -> Result<Value, Error> {
        Err(not_built("solve.tree"))
    }
}
