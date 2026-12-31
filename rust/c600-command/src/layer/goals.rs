//! The seat of the solver's own goals (the round of the ADR changes; owner, 31 December 2026).

use super::*;

/// H-08's row that begins a goal.
pub const BEGIN: &str = "solve.goal.begin";
/// H-08's row that gives a goal another name.
pub const NAME: &str = "solve.goal.name";
/// H-08's row that ends a goal.
pub const END: &str = "solve.goal.end";
/// The prefix of the records that a `GoalRef` names ([`super::kept::Goal`]).
pub const PREFIX: &str = "goal/";
/// The rows that write under it, and no other does ([`super::OWNERS`]).
pub(super) const ROWS: [&str; 3] = [BEGIN, NAME, END];

pub(super) fn row(id: &str) -> bool {
    ROWS.contains(&id)
}

impl<S: Store> CommandLayer<S> {
    /// Whether a row of this file can be pressed now.
    pub(super) fn goal_gate(&self, row: &str) -> Result<(), Error> {
        Err(not_built(row))
    }

    /// Begins, names or ends a goal. Not built.
    pub(super) fn write_goal(
        &mut self,
        _caller: &Caller,
        invocation: &Invocation,
        _request: &str,
    ) -> Result<(Option<u64>, Status), Error> {
        Err(not_built(&invocation.row))
    }

    /// What the reading `solve.goals` answers. Not built.
    pub fn solve_goals(&self, _asked: &Value) -> Result<Value, Error> {
        Err(not_built("solve.goals"))
    }
}
