//! What stood in the way of a file or a folder, told alike on every system, and the wait for another program that holds
//! one for a moment, as a virus scanner holds a new file on Windows.

use std::io::{self, ErrorKind};
use std::time::{Duration, Instant};

/// How long something is tried again that another program holds up.
pub const PATIENCE: Duration = Duration::from_secs(2);

/// The kind of `error`. Windows' sharing violation (32) and lock violation (33) have none in std: a file that another
/// program holds is a busy one.
pub fn kind(error: &io::Error) -> ErrorKind {
    match error.raw_os_error() {
        Some(32 | 33) if cfg!(windows) => ErrorKind::ResourceBusy,
        _ => error.kind(),
    }
}

/// Whether `error` may be gone in a moment. Windows also denies the access to a file that is held while it goes.
pub fn may_pass(error: &io::Error) -> bool {
    matches!(kind(error), ErrorKind::PermissionDenied | ErrorKind::ResourceBusy)
}

/// Does `work`, again and again for [`PATIENCE`] while it fails with an error that [`may_pass`].
pub fn patiently<T>(mut work: impl FnMut() -> io::Result<T>) -> io::Result<T> {
    let until = Instant::now() + PATIENCE;
    loop {
        match work() {
            Err(error) if may_pass(&error) && Instant::now() < until => std::thread::sleep(Duration::from_millis(50)),
            done => return done,
        }
    }
}
