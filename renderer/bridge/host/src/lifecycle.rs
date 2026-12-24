//! The session's lifecycle (K2's package P2 fills this module): the session folder that lasts, resume, new, reset and the
//! practice copy, and the token secret of each launch. Until then the shell opens a session with
//! [`crate::m6h_open_session`] as before, once in a handle's life, under the draft's fixed secret.
//!
//! The host calls [`secret`] for every session it opens, [`opened`] once the session is the handle's and [`closing`] just
//! before it stops being it. A refusal with [`NOT_INSTALLED`](crate::results::NOT_INSTALLED) means that the host goes on
//! without the package; any other refusal stops the opening ([`secret`], [`opened`]) or the close ([`closing`]).
//!
//! The package's own exports live here, and their C# declarations in `HostLibrary.Lifecycle.cs`. They open a session with
//! [`Turns::create`](crate::turns::Turns::create) or [`Turns::resume`](crate::turns::Turns::resume), and switch to it
//! with [`ShellHost::retire_session`](crate::ShellHost::retire_session), which ends the old session's jobs, tokens and
//! previews and frees its folder's lock, and [`ShellHost::start_session`](crate::ShellHost::start_session), which adopts
//! the new head at the next engine revision.

use std::path::Path;

use c600_command::Secret;

use crate::results::Refusal;
use crate::turns::Puzzle;

/// What the lifecycle keeps in a handle.
#[derive(Default)]
pub struct Lifecycle {}

/// The token secret of the session in `folder`, from the operating system. The layer and the shell get the same one.
pub fn secret(_folder: &Path) -> Result<Secret, Refusal> {
    Err(Refusal::not_installed("the session lifecycle package"))
}

/// The session in `folder` is the handle's now.
pub fn opened(_state: &mut Lifecycle, _folder: &Path, _puzzle: Puzzle) -> Result<(), Refusal> {
    Err(Refusal::not_installed("the session lifecycle package"))
}

/// The handle's session is about to close or to be replaced; it still holds its lock.
pub fn closing(_state: &mut Lifecycle) -> Result<(), Refusal> {
    Err(Refusal::not_installed("the session lifecycle package"))
}
