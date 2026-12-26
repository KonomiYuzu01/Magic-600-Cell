//! The customisation template (C2): a draft.
//!
//! The template is an ordinary `6cs-1` module of private helpers that the solver reads, edits, checks and activates as
//! their own program. Each helper publishes one closed, versioned record to the view. The host runs the program as it runs
//! every program of the solver's, keeps the records that a completed run published as one proposal
//! (`renderer/bridge/host/src/programs/customisation.rs`), and the solver previews and applies it.

/// The visible template: an ordinary `6cs-1` module of private helpers that the solver reads, edits and checks as
/// their own.
pub const TEMPLATE: &str = include_str!("customisation.6cs");
