//! The customisation overlay (K2's package C1 fills this module): the overlay file, what happens when it is damaged, safe
//! mode, and the kernel's digest check at startup. Until then nothing is overlaid.
//!
//! The host calls [`start`] once, at the end of [`crate::m6h_create`], and [`specs`] for every session it opens, on the
//! puzzle's own key bindings; a session fixture keeps the built-in ones. A refusal with [`NOT_INSTALLED`](crate::results::NOT_INSTALLED) means that the host goes on
//! without the package; any other refusal of [`start`] fails the creation and any other of [`specs`] the opening, so a
//! damaged overlay that should not stop the program answers its defaults instead of a refusal. The package's own exports
//! live here, and their C# declarations in `HostLibrary.Overlay.cs`; one that changes the keys of the open session calls
//! [`Turns::rebind`](crate::turns::Turns::rebind).

use std::path::Path;

use c600_input::BindingSpec;
use c600_kernel::Kernel;

use crate::results::Refusal;
use crate::turns::Puzzle;

/// The overlay a handle holds.
#[derive(Default)]
pub struct Overlay {}

/// Checks `kernel`, which was loaded from `assets`, and reads the overlay.
pub fn start(_assets: &Path, _kernel: &Kernel) -> Result<Overlay, Refusal> {
    Err(Refusal::not_installed("the customisation overlay"))
}

/// `specs`, the built-in key bindings of `puzzle`, with the overlay's changes.
pub fn specs(_overlay: &Overlay, _puzzle: Puzzle, _specs: &[BindingSpec]) -> Result<Vec<BindingSpec>, Refusal> {
    Err(Refusal::not_installed("the customisation overlay"))
}
