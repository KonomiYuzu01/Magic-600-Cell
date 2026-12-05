use std::io;
#[cfg(windows)]
use std::os::windows::io::OwnedHandle;
use std::process::Child;

/// Owns a Windows job that ends its processes when the job is dropped or the parent exits.
/// On other platforms this is a no-op.
pub struct ChildJob {
    #[cfg(windows)]
    _handle: OwnedHandle,
}

impl ChildJob {
    /// Puts `child` in a fresh kill-on-close job on Windows.
    ///
    /// The standard library starts the child running before assignment. If the parent exits in that window,
    /// the runtime child's own input thread ends it when the parent's pipe closes.
    pub fn contain(child: &Child) -> io::Result<ChildJob> {
        #[cfg(windows)]
        let handle = {
            let handle = crate::ffi::kill_on_close_job()?;
            crate::ffi::assign(&handle, child)?;
            handle
        };
        #[cfg(not(windows))]
        let _ = child;
        Ok(Self {
            #[cfg(windows)]
            _handle: handle,
        })
    }
}
