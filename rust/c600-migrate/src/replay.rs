//! The kernel-backed `package::Replay` on the retained Full model (PS3.8; piece I4 of the LP6 plan).

use std::path::Path;
use std::sync::Arc;

use c600_kernel::codes::{PRIMITIVE_CEILING, UNKNOWN_MODEL};
use c600_kernel::{json, Derivation, Kernel, ProtectedSet};
use c600_session::persist::codec::{canonical, charge, Json};
use c600_session::persist::{codes::CANON, Refusal};

use crate::package::{Collateral, Replay, ReplayedPath, CHECKPOINT_REPLAY};

/// Replays package checkpoints against the loaded 600-cell-Full model.
pub struct KernelReplay {
    kernel: Arc<Kernel>,
    model_id: String,
}

impl KernelReplay {
    /// Loads and checks the retained model assets.
    pub fn load(assets: &Path) -> Result<Self, Refusal> {
        Kernel::load(assets).map(Self::new).map_err(|_| Refusal::new(UNKNOWN_MODEL))
    }

    /// Uses an already loaded Full kernel, which a host may share.
    pub fn new(kernel: impl Into<Arc<Kernel>>) -> Self {
        let kernel = kernel.into();
        let model_id = kernel.identity().model_id;
        Self { kernel, model_id }
    }
}

impl KernelReplay {
    /// [`Replay::replay_from`], which asks `goes_on` before each event with the number of events that are done, so that a
    /// caller can count them and end the replay.
    pub fn replay_while(
        &self,
        labels: Option<&[i32]>,
        recipe_events: &[&[i32]],
        goes_on: &mut dyn FnMut(usize) -> Result<(), Refusal>,
    ) -> Result<ReplayedPath, Refusal> {
        let mut state = match labels {
            Some(labels) => self.kernel.state_from_labels(labels.to_vec()),
            None => Some(self.kernel.solved()),
        }
        .ok_or_else(|| Refusal::new(CHECKPOINT_REPLAY))?;
        let mut boundary_sha256 = vec![state.digest().to_owned()];
        let protected = ProtectedSet::none();
        for (done, &word) in recipe_events.iter().enumerate() {
            goes_on(done)?;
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

    /// The kernel refuses a recipe whose expansion passes its primitive ceiling without stating the length. A star's
    /// expansion is far below the ceiling, so each step is measured on its own and the exact total is charged to FP.9's
    /// `recipe_primitives` row: the same resource refusal a word-only recipe gets, never a canonical-value refusal.
    fn ceiling(&self, steps: &json::Value) -> Refusal {
        let mut total = 0u128;
        for step in steps.as_array().into_iter().flatten() {
            match self.kernel.recipe(&json::Value::Array(vec![step.clone()])) {
                Ok(single) => total += single.primitive_count() as u128,
                Err(_) => return Refusal::new(CANON),
            }
        }
        charge("recipe_primitives", total).err().unwrap_or_else(|| Refusal::new(CANON))
    }
}

impl Replay for KernelReplay {
    fn model_id(&self) -> &str {
        &self.model_id
    }

    fn expand_recipe(&self, steps: &Json) -> Result<Vec<i32>, Refusal> {
        let steps = json::parse(&canonical(steps)).map_err(|_| Refusal::new(CANON))?;
        let recipe = match self.kernel.recipe(&steps) {
            Ok(recipe) => recipe,
            Err(refusal) if refusal.code == PRIMITIVE_CEILING => return Err(self.ceiling(&steps)),
            Err(_) => return Err(Refusal::new(CANON)),
        };
        self.kernel.letters(&recipe).map_err(|_| Refusal::new(CANON))
    }

    fn collateral(&self, steps: &Json) -> Result<Option<Collateral>, Refusal> {
        let steps = json::parse(&canonical(steps)).map_err(|_| Refusal::new(CANON))?;
        let recipe = match self.kernel.recipe(&steps) {
            Ok(recipe) => recipe,
            Err(refusal) if refusal.code == PRIMITIVE_CEILING => return Err(self.ceiling(&steps)),
            Err(_) => return Err(Refusal::new(CANON)),
        };
        let effect = self.kernel.effect(&recipe).map_err(|_| Refusal::new(CANON))?;
        let support =
            effect.support.iter().map(|row| (i64::from(row.orbit), row.stickers as u64, row.pieces as u64)).collect();
        Ok(Some(Collateral { net_sha256: effect.net_sha256, support }))
    }

    fn replay_from(&self, labels: Option<&[i32]>, recipe_events: &[&[i32]]) -> Result<ReplayedPath, Refusal> {
        self.replay_while(labels, recipe_events, &mut |_| Ok(()))
    }
}
