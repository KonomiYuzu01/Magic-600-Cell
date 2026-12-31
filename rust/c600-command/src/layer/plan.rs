//! The seat of the solver's own plan (the round of the ADR changes; owner, 31 December 2026).

/// H-08's row that writes the plan.
pub const SET: &str = "solve.plan.set";
/// H-08's row that takes over what the plan says for an orbit.
pub const TAKE: &str = "solve.plan.take";
/// The prefix of the records that a `PlanRef` names, the plan of a solve: `plan/<the action that began the solve>`.
pub const PREFIX: &str = "plan/";

pub(super) fn row(id: &str) -> bool {
    matches!(id, SET | TAKE)
}
