//! The seat of the solver's own plan (the round of the ADR changes; owner, 31 December 2026).

use super::*;

/// H-08's row that writes the plan.
pub const SET: &str = "solve.plan.set";
/// H-08's row that takes over what the plan says for an orbit.
pub const TAKE: &str = "solve.plan.take";
/// The prefix of the records that a `PlanRef` names, the plan of a solve: `plan/<the action that began the solve>`
/// ([`super::kept::Plan`]).
pub const PREFIX: &str = "plan/";
/// The rows that write under it, and no other does ([`super::OWNERS`]).
pub(super) const ROWS: [&str; 2] = [SET, TAKE];

pub(super) fn row(id: &str) -> bool {
    ROWS.contains(&id)
}

impl<S: Store> CommandLayer<S> {
    /// Whether a row of this file can be pressed now.
    pub(super) fn plan_gate(&self, row: &str) -> Result<(), Error> {
        Err(not_built(row))
    }

    /// Writes the plan, or takes over what it says for an orbit. Not built.
    pub(super) fn write_plan(
        &mut self,
        _caller: &Caller,
        invocation: &Invocation,
        _request: &str,
    ) -> Result<(Option<u64>, Status), Error> {
        Err(not_built(&invocation.row))
    }

    /// What the reading `solve.plan` answers. Not built.
    pub fn solve_plan(&self, _asked: &Value) -> Result<Value, Error> {
        Err(not_built("solve.plan"))
    }

    /// What the reading `solve.day` answers. Not built.
    pub fn solve_day(&self, _asked: &Value) -> Result<Value, Error> {
        Err(not_built("solve.day"))
    }
}
