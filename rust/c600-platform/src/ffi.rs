//! The six Windows calls for the directory watch and child job.

use std::cell::UnsafeCell;
use std::ffi::c_void;
use std::fs::File;
use std::io;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle, RawHandle};
use std::ptr;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

const BUFFER_SIZE: usize = 64 * 1024;
const ERROR_OPERATION_ABORTED: i32 = 995;
const ERROR_IO_PENDING: i32 = 997;
const ERROR_NOTIFY_ENUM_DIR: i32 = 1022;
const ERROR_INVALID_DATA: i32 = 13;

#[repr(C)]
struct Overlapped {
    internal: usize,
    internal_high: usize,
    // The offset pair occupies the same space as the union with a pointer.
    offset: [u32; 2],
    event: RawHandle,
}

#[repr(C, align(4))]
struct Buffer([u8; BUFFER_SIZE]);

#[repr(C)]
#[derive(Default)]
struct JobBasicLimitInformation {
    per_process_user_time_limit: i64,
    per_job_user_time_limit: i64,
    limit_flags: u32,
    minimum_working_set_size: usize,
    maximum_working_set_size: usize,
    active_process_limit: u32,
    affinity: usize,
    priority_class: u32,
    scheduling_class: u32,
}

#[repr(C)]
#[derive(Default)]
struct IoCounters {
    read_operation_count: u64,
    write_operation_count: u64,
    other_operation_count: u64,
    read_transfer_count: u64,
    write_transfer_count: u64,
    other_transfer_count: u64,
}

#[repr(C)]
#[derive(Default)]
struct JobExtendedLimitInformation {
    basic_limit_information: JobBasicLimitInformation,
    io_counters: IoCounters,
    process_memory_limit: usize,
    job_memory_limit: usize,
    peak_process_memory_used: usize,
    peak_job_memory_used: usize,
}

#[link(name = "kernel32")]
extern "system" {
    fn ReadDirectoryChangesW(
        directory: RawHandle,
        buffer: *mut c_void,
        buffer_len: u32,
        subtree: i32,
        filter: u32,
        transferred: *mut u32,
        overlapped: *mut Overlapped,
        completion_routine: *const c_void,
    ) -> i32;
    fn GetOverlappedResult(directory: RawHandle, overlapped: *mut Overlapped, transferred: *mut u32, wait: i32) -> i32;
    fn CancelIoEx(directory: RawHandle, overlapped: *mut Overlapped) -> i32;
    fn CreateJobObjectW(attributes: *mut c_void, name: *const u16) -> RawHandle;
    fn SetInformationJobObject(job: RawHandle, class: i32, information: *mut c_void, size: u32) -> i32;
    fn AssignProcessToJobObject(job: RawHandle, process: RawHandle) -> i32;
}

struct ReadStorage {
    directory: File,
    overlapped: UnsafeCell<Overlapped>,
    buffer: UnsafeCell<Buffer>,
    // Serializes cancellation with issuing a read and prevents any rearm after cancellation.
    stopping: Mutex<bool>,
}

// SAFETY: The allocation stays in place across threads and OVERLAPPED's event handle is always null.
unsafe impl Send for ReadStorage {}
// SAFETY: Only the PendingRead owner accesses the cells in Rust. Cancellation passes the request's address to
// CancelIoEx, which is designed to run concurrently with GetOverlappedResult. Issuing and cancelling serialize.
unsafe impl Sync for ReadStorage {}

impl ReadStorage {
    fn stop_flag(&self) -> MutexGuard<'_, bool> {
        self.stopping.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// The issuing thread owns this token from the first read until the last completion.
pub(crate) struct PendingRead {
    storage: Arc<ReadStorage>,
    pending: bool,
}

pub(crate) struct ReadCancellation(Arc<ReadStorage>);

pub(crate) enum Completion {
    Data(Vec<u8>),
    Overflow,
    Aborted,
    Error(i32),
}

impl Completion {
    pub(crate) fn from_result(result: Result<Vec<u8>, i32>) -> Self {
        match result {
            Ok(data) if data.is_empty() => Self::Overflow,
            Ok(data) => Self::Data(data),
            Err(ERROR_NOTIFY_ENUM_DIR) => Self::Overflow,
            Err(ERROR_OPERATION_ABORTED) => Self::Aborted,
            Err(code) => Self::Error(code),
        }
    }
}

impl PendingRead {
    const EMPTY: Overlapped = Overlapped { internal: 0, internal_high: 0, offset: [0; 2], event: ptr::null_mut() };

    pub(crate) fn new(directory: File) -> (Self, ReadCancellation) {
        let storage = Arc::new(ReadStorage {
            directory,
            overlapped: UnsafeCell::new(Self::EMPTY),
            buffer: UnsafeCell::new(Buffer([0; BUFFER_SIZE])),
            stopping: Mutex::new(false),
        });
        (Self { storage: Arc::clone(&storage), pending: false }, ReadCancellation(storage))
    }

    /// Returns false if the stop was already requested.
    pub(crate) fn issue(&mut self, subtree: bool, filter: u32) -> io::Result<bool> {
        assert!(!self.pending);
        let stopping = self.storage.stop_flag();
        if *stopping {
            return Ok(false);
        }
        // SAFETY: The preceding read has completed, and the lock excludes cancellation while OVERLAPPED is reset.
        // The handle and both DWORD-aligned outputs stay alive at stable addresses until the new read completes.
        let queued = unsafe {
            let overlapped = self.storage.overlapped.get();
            overlapped.write(Self::EMPTY);
            ReadDirectoryChangesW(
                self.storage.directory.as_raw_handle(),
                self.storage.buffer.get().cast(),
                BUFFER_SIZE as u32,
                i32::from(subtree),
                filter,
                ptr::null_mut(),
                overlapped,
                ptr::null(),
            )
        };
        if queued == 0 {
            let error = io::Error::last_os_error();
            if error.raw_os_error() != Some(ERROR_IO_PENDING) {
                return Err(error);
            }
        }
        self.pending = true;
        Ok(true)
    }

    pub(crate) fn wait(&mut self) -> Completion {
        assert!(self.pending);
        let mut transferred = 0;
        // SAFETY: This is the only outstanding operation on the owned handle, so it can act as the event.
        // Its OVERLAPPED is still live, and transferred is writable for the duration of the call.
        let ok = unsafe {
            GetOverlappedResult(
                self.storage.directory.as_raw_handle(),
                self.storage.overlapped.get(),
                &mut transferred,
                1,
            )
        };
        let result =
            if ok != 0 { Ok(transferred) } else { Err(io::Error::last_os_error().raw_os_error().unwrap_or(0)) };
        // A failed wait with an unexpected error might have left the request pending.
        self.pending = !matches!(result, Ok(_) | Err(ERROR_NOTIFY_ENUM_DIR | ERROR_OPERATION_ABORTED));
        let bytes = match result {
            Ok(count) if count as usize <= BUFFER_SIZE => {
                // SAFETY: The successful wait ended the write, and count is within the initialized buffer.
                let bytes = unsafe { &(*self.storage.buffer.get()).0 };
                Ok(bytes[..count as usize].to_vec())
            }
            Ok(_) => Err(ERROR_INVALID_DATA),
            Err(code) => Err(code),
        };
        Completion::from_result(bytes)
    }

    pub(crate) fn stopping(&self) -> bool {
        *self.storage.stop_flag()
    }
}

impl Drop for PendingRead {
    fn drop(&mut self) {
        if self.pending {
            // Keep the File, OVERLAPPED and buffer alive if completion was never established.
            std::mem::forget(Arc::clone(&self.storage));
        }
    }
}

impl ReadCancellation {
    pub(crate) fn cancel(&self) {
        let mut stopping = self.0.stop_flag();
        *stopping = true;
        // SAFETY: The allocation keeps this request's address and handle live through cancellation.
        // If the read already completed there is nothing to cancel. The reader still collects its result.
        let _ = unsafe { CancelIoEx(self.0.directory.as_raw_handle(), self.0.overlapped.get()) };
    }
}

pub(crate) fn kill_on_close_job() -> io::Result<OwnedHandle> {
    const JOB_OBJECT_EXTENDED_LIMIT_INFORMATION: i32 = 9;
    const JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE: u32 = 0x2000;

    // SAFETY: Null attributes and name request an unnamed, non-inheritable job without input buffers.
    let handle = unsafe { CreateJobObjectW(ptr::null_mut(), ptr::null()) };
    if handle.is_null() {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: The successful call transferred ownership of a new kernel handle.
    let job = unsafe { OwnedHandle::from_raw_handle(handle) };
    let mut limits = JobExtendedLimitInformation::default();
    limits.basic_limit_information.limit_flags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
    // SAFETY: The class, layout and byte count match, and the job and information live through the call.
    let ok = unsafe {
        SetInformationJobObject(
            job.as_raw_handle(),
            JOB_OBJECT_EXTENDED_LIMIT_INFORMATION,
            ptr::from_mut(&mut limits).cast(),
            size_of::<JobExtendedLimitInformation>() as u32,
        )
    };
    if ok == 0 {
        Err(io::Error::last_os_error())
    } else {
        Ok(job)
    }
}

pub(crate) fn assign(job: &OwnedHandle, child: &impl AsRawHandle) -> io::Result<()> {
    // SAFETY: Both handles are borrowed for the duration of the call; the OS validates their types and access.
    let ok = unsafe { AssignProcessToJobObject(job.as_raw_handle(), child.as_raw_handle()) };
    if ok == 0 {
        Err(io::Error::last_os_error())
    } else {
        Ok(())
    }
}

/// Takes over the handle `number` that this process inherited, as one that no child of it inherits: the standard
/// library's copy is not inheritable, and the handle that came is closed.
pub(crate) fn inherited(number: usize) -> io::Result<OwnedHandle> {
    // SAFETY: The caller names a handle that its parent made for it, so nothing else here owns or closes it. A number
    // that names no handle fails at the copy.
    let given = unsafe { OwnedHandle::from_raw_handle(number as RawHandle) };
    given.try_clone()
}

#[cfg(all(test, target_pointer_width = "64"))]
mod tests {
    use super::{JobExtendedLimitInformation, Overlapped};

    #[test]
    fn windows_layouts_match_the_64_bit_abi() {
        assert_eq!(size_of::<Overlapped>(), 32);
        assert_eq!(size_of::<JobExtendedLimitInformation>(), 144);
    }
}
