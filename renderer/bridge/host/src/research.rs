//! The research session (K2's package P8 fills this module): a separate session with the research profile in the same
//! process. Nothing of it crosses to the solver's session: it has its own store, its own jobs and its own results, and no
//! call here gets the solver's `Turns`. Until then every call answers that it is not installed.
//!
//! The host calls [`pump`] wherever it polls ([`crate::m6h_pump`], [`crate::m6h_frame`]), and folds [`jobs`], [`results`]
//! and [`cancel`] into the shell's one list of jobs ([`crate::results`]) under the owner
//! [`M6H_JOB_RESEARCH`](crate::results::M6H_JOB_RESEARCH). A refusal with
//! [`NOT_INSTALLED`](crate::results::NOT_INSTALLED) means that the host goes on without the package; any other refusal is
//! the call's failure. The package's own exports live here, and their C# declarations in `HostLibrary.Research.cs`.

use crate::results::{JobRow, Refusal, ResultRow};

/// The research session a handle holds.
#[derive(Default)]
pub struct Research {}

/// Takes what the package's own threads finished. It runs on the frame thread and never waits.
pub fn pump(_state: &mut Research) -> Result<(), Refusal> {
    Err(Refusal::not_installed("the research session"))
}

/// The live research jobs, each with the owner `M6H_JOB_RESEARCH`.
pub fn jobs(_state: &Research) -> Result<Vec<JobRow>, Refusal> {
    Err(Refusal::not_installed("the research session"))
}

/// The finished research jobs' results, oldest first. A result's `state` is the digest of the solver's state it was made
/// for when it has one, else the research session's own.
pub fn results(_state: &Research) -> Result<Vec<ResultRow>, Refusal> {
    Err(Refusal::not_installed("the research session"))
}

/// Cancels the live job `job`; an earlier result stays.
pub fn cancel(_state: &mut Research, _job: u64) -> Result<(), Refusal> {
    Err(Refusal::not_installed("the research session"))
}
