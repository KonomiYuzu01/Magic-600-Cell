//! The kernel-backed `package::Replay` on the retained Full model (PS3.8; piece I4 of the LP6 plan).

use std::path::Path;

use c600_kernel::{codes::UNKNOWN_MODEL, json, Derivation, Kernel, ProtectedSet};
use c600_session::persist::codec::{canonical, Json};
use c600_session::persist::{codes::CANON, Refusal};

use crate::package::{Replay, ReplayedPath, CHECKPOINT_REPLAY};

/// Replays package checkpoints against the loaded 600-cell-Full model.
pub struct KernelReplay {
    kernel: Kernel,
    model_id: String,
}

impl KernelReplay {
    /// Loads and checks the retained model assets.
    pub fn load(assets: &Path) -> Result<Self, Refusal> {
        Kernel::load(assets).map(Self::new).map_err(|_| Refusal::new(UNKNOWN_MODEL))
    }

    /// Uses an already loaded Full kernel.
    pub fn new(kernel: Kernel) -> Self {
        let model_id = kernel.identity().model_id;
        Self { kernel, model_id }
    }
}

impl Replay for KernelReplay {
    fn model_id(&self) -> &str {
        &self.model_id
    }

    fn expand_recipe(&self, steps: &Json) -> Result<Vec<i32>, Refusal> {
        let steps = json::parse(&canonical(steps)).map_err(|_| Refusal::new(CANON))?;
        let recipe = self.kernel.recipe(&steps).map_err(|_| Refusal::new(CANON))?;
        self.kernel.letters(&recipe).map_err(|_| Refusal::new(CANON))
    }

    fn replay(&self, recipe_events: &[&[i32]]) -> Result<ReplayedPath, Refusal> {
        let mut state = self.kernel.solved();
        let mut boundary_sha256 = vec![state.digest().to_owned()];
        let protected = ProtectedSet::none();
        for &word in recipe_events {
            let mut replay = self.kernel.replay(&state, &protected).map_err(|_| Refusal::new(CHECKPOINT_REPLAY))?;
            let word: Vec<_> = word.iter().map(|&letter| i64::from(letter)).collect();
            replay.push(&word).map_err(|_| Refusal::new(CHECKPOINT_REPLAY))?;
            let Derivation::Derived(derived) = replay.finish() else {
                return Err(Refusal::new(CHECKPOINT_REPLAY));
            };
            state = derived.state;
            boundary_sha256.push(state.digest().to_owned());
        }
        Ok(ReplayedPath { labels: state.labels().to_vec(), boundary_sha256 })
    }
}
