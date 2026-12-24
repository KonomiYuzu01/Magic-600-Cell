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

use c600_command::{CommandLayer, Error, JobOutput};
use c600_jumble::Context as Exact;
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

/// A program job that the package ran, by its ID, and its output or the error that ended it.
pub type Finished = (u64, Result<JobOutput, Error>);

/// Takes the program jobs that the package runs (`take_program_job`) and answers those that its own threads finished. The
/// host reports them to the layer, one by one, because a receipt names the change that its own command made: so the
/// package calls neither `finish_program_job_with` nor `layer.run_jobs()`, which the host calls afterwards. It runs on the
/// frame thread or the key worker, so long work belongs on a thread of the package's own. A refusal here is the whole
/// package's, and the host's next poll answers it.
pub fn run_jobs(_services: &mut Services, _layer: &mut CommandLayer<JournalStore>) -> Result<Vec<Finished>, Refusal> {
    Err(Refusal::not_installed("the services package"))
}
