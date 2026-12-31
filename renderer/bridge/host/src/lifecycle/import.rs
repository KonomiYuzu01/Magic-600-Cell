//! "Import from 0.4", the host's half (K2, draft): a look at what the solver chose, and a new solve made of one 0.4 solve.
//! The calls with their JSON, the codes and what must never happen: `docs/progress/1.0/k2-import-host.md`.

use std::sync::Arc;

use c600_platform::legacy::DirectoryWatch;

use crate::results::{refused, Refusal};
use crate::{with_host, ShellHost};

/// Where the worker is, for a test that holds it there ([`ShellHost::watch_imports`]).
#[doc(hidden)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ImportStep {
    /// Before anything is looked at.
    Began,
    /// The staged copy stands, and the 0.4 folder is still locked.
    Copied,
    /// Before a turn is replayed, in the conversion and again in the publication.
    Replaying,
    /// The package is built.
    Packed,
    /// The package is published in the folder beside the new solve's place.
    Published,
    /// The new solve is whole, was opened once, and stands beside its place.
    Made,
    /// The last moment at which a stop holds is over.
    Placing,
    /// The new solve stands in its place.
    Placed,
    /// The worker has let go of everything.
    Ended,
    /// On the host's thread: the import was told to stop.
    Stopping,
}

/// What a test does at each [`ImportStep`], and what watches the 0.4 folder.
#[doc(hidden)]
#[derive(Clone)]
pub struct ImportWatch {
    pub at: Arc<dyn Fn(ImportStep) + Send + Sync>,
    pub directory: fn() -> Option<Box<dyn DirectoryWatch>>,
}

impl ShellHost {
    /// Calls `watch` at every step of the worker that imports, so that a test can hold it there.
    #[doc(hidden)]
    pub fn watch_imports(&mut self, _watch: ImportWatch) {}
}

fn missing(handle: *mut ShellHost) -> i32 {
    unsafe { with_host(handle, |_| Err(refused(Refusal::not_installed("the import from 0.4")))) }
}

/// # Safety
/// The handle is live and exclusive. The request points to len readable bytes.
#[no_mangle]
pub unsafe extern "C" fn m6h_import_look(handle: *mut ShellHost, _request: *const u8, _len: usize) -> i32 {
    missing(handle)
}

/// # Safety
/// The handle is live and exclusive. The request points to len readable bytes and `out_job` is writable.
#[no_mangle]
pub unsafe extern "C" fn m6h_import_start(
    handle: *mut ShellHost,
    _request: *const u8,
    _len: usize,
    _out_job: *mut u64,
) -> i32 {
    missing(handle)
}

/// # Safety
/// The handle is live and exclusive.
#[no_mangle]
pub unsafe extern "C" fn m6h_import_state(handle: *mut ShellHost) -> i32 {
    missing(handle)
}
