//! The seat of the solver's own goals (the round of the ADR changes; owner, 31 December 2026).

/// H-08's row that begins a goal.
pub const BEGIN: &str = "solve.goal.begin";
/// H-08's row that gives a goal another name.
pub const NAME: &str = "solve.goal.name";
/// H-08's row that ends a goal.
pub const END: &str = "solve.goal.end";
/// The prefix of the records that a `GoalRef` names.
pub const PREFIX: &str = "goal/";

pub(super) fn row(id: &str) -> bool {
    matches!(id, BEGIN | NAME | END)
}
