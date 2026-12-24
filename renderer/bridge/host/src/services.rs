//! The session's services (K2's package P3 fills this module): the documents, the provenance reader, the recorder, the
//! views and the module versions that the command layer asks its host for. Until then nothing is installed, so the layer
//! refuses the rows that need one, as before.
//!
//! The host calls [`install`] once for every layer it opens, new or reopened, before any command reaches it, and
//! [`run_jobs`] wherever it runs the layer's jobs. A refusal with [`NOT_INSTALLED`](crate::results::NOT_INSTALLED) means
//! that the host goes on without the package; any other refusal stops the opening. An export of this package lives here,
//! and its C# declaration in `HostLibrary.Services.cs`.

use std::path::Path;
use std::sync::Arc;

use c600_command::CommandLayer;
use c600_jumble::Context as Exact;
use c600_kernel::json::Value;
use c600_kernel::Kernel;
use c600_session::JournalStore;

use crate::results::Refusal;
use crate::turns::Puzzle;

/// What a session's services keep. The session holds it and may move to the key worker with it, so it is `Send`.
#[derive(Default)]
pub struct Services {}

/// Where a session is and what it is on.
pub struct SessionPlace<'a> {
    pub kernel: &'a Arc<Kernel>,
    /// The exact model, whose `model` the twist menu is pinned against.
    pub exact: &'a Arc<Exact>,
    pub folder: &'a Path,
    pub puzzle: Puzzle,
    /// Whether the session existed before; otherwise its journal starts here.
    pub reopened: bool,
}

/// Installs every service in `layer`. The store's recorder and history reader come from `layer.store()`.
pub fn install(_layer: &mut CommandLayer<JournalStore>, _place: &SessionPlace<'_>) -> Result<Services, Refusal> {
    Err(Refusal::not_installed("the services package"))
}

/// Runs what the layer queued and takes what the package's own threads finished; the host calls `layer.run_jobs()` in its
/// place until the package is installed, so an installed one calls that itself. The answer is the value of each program
/// job it reported to the layer (`finish_program_job_with`), by the job's ID, which becomes that job's typed result; the
/// layer keeps every other kind of result. It runs on the frame thread or the key worker, so long work belongs on a thread
/// of the package's own. A job that fails is reported to the layer as failed; a refusal here is the whole package's, and
/// the host's next poll answers it.
pub fn run_jobs(
    _services: &mut Services,
    _layer: &mut CommandLayer<JournalStore>,
) -> Result<Vec<(u64, Value)>, Refusal> {
    Err(Refusal::not_installed("the services package"))
}
