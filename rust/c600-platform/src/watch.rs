use std::fs::OpenOptions;
use std::io;
use std::os::windows::fs::OpenOptionsExt;
use std::path::Path;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, SyncSender};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use crate::ffi::{Completion, PendingRead, ReadCancellation};
use crate::legacy::{DirectoryWatch, WatchReport};

// File and directory names, attributes, size, last write, creation and security.
const WATCH_FILTER: u32 = 0x1 | 0x2 | 0x4 | 0x8 | 0x10 | 0x40 | 0x100;
const QUIET: Duration = Duration::from_millis(250);
const LIMIT: Duration = Duration::from_secs(5);

#[derive(Default)]
pub(crate) struct Watch {
    running: Option<Running>,
    armed_once: bool,
}

struct Running {
    cancel: ReadCancellation,
    progress: Arc<Progress>,
    thread: JoinHandle<()>,
    done: Receiver<()>,
}

struct Progress {
    status: Mutex<Status>,
    changed: Condvar,
}

struct Status {
    report: WatchReport,
    last_completion: Instant,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

impl DirectoryWatch for Watch {
    fn arm(&mut self, dir: &Path) -> io::Result<()> {
        if self.armed_once {
            return Err(io::Error::new(io::ErrorKind::AlreadyExists, "this watch has already been armed"));
        }
        let directory = OpenOptions::new()
            .access_mode(0x1) // FILE_LIST_DIRECTORY
            .share_mode(0x7)
            .custom_flags(0x0200_0000 | 0x4000_0000) // BACKUP_SEMANTICS | OVERLAPPED
            .open(dir)?;
        let (read, cancel) = PendingRead::new(directory);
        let progress = Arc::new(Progress {
            status: Mutex::new(Status { report: WatchReport::default(), last_completion: Instant::now() }),
            changed: Condvar::new(),
        });
        let thread_progress = Arc::clone(&progress);
        let (started, queued) = mpsc::sync_channel(1);
        let (finished, done) = mpsc::channel();
        let thread = thread::Builder::new().name("c600-platform-watch".into()).spawn(move || {
            run(read, &thread_progress, started);
            let _ = finished.send(());
        })?;
        let result = queued.recv().unwrap_or_else(|_| Err(io::Error::other("watch thread exited before arming")));
        if result.is_ok() {
            self.running = Some(Running { cancel, progress, thread, done });
            self.armed_once = true;
        } else {
            let _ = thread.join();
        }
        result
    }

    fn stop_and_drain(&mut self) -> WatchReport {
        self.running.take().map_or_else(WatchReport::default, |running| running.stop(true))
    }
}

impl Drop for Watch {
    fn drop(&mut self) {
        if let Some(running) = self.running.take() {
            running.stop(false);
        }
    }
}

impl Running {
    fn stop(self, drain: bool) -> WatchReport {
        let deadline = Instant::now() + LIMIT;
        let mut status = lock(&self.progress.status);
        if drain {
            loop {
                let now = Instant::now();
                if now >= deadline {
                    status.report.errors.push("drain-timeout".into());
                    break;
                }
                let quiet = status.last_completion + QUIET;
                if now >= quiet {
                    break;
                }
                let wait = quiet.min(deadline) - now;
                (status, _) = self.progress.changed.wait_timeout(status, wait).unwrap_or_else(PoisonError::into_inner);
            }
        }
        self.cancel.cancel();
        drop(status);

        let failure = match self.done.recv_timeout(LIMIT) {
            Err(RecvTimeoutError::Timeout) => {
                // The worker may still be in the OS. Retain the File and read allocation for the process's life.
                std::mem::forget(self.cancel);
                Some("watch-thread-stuck")
            }
            _ => self.thread.join().err().map(|_| "watch-thread-panicked"),
        };
        let mut status = lock(&self.progress.status);
        if let Some(error) = failure {
            status.coverage_lost(error.into());
        }
        std::mem::take(&mut status.report)
    }
}

fn run(mut read: PendingRead, progress: &Progress, started: SyncSender<io::Result<()>>) {
    // Windows cancels pending I/O when its issuing thread exits, so this thread also queues the first read.
    let result = read.issue(true, WATCH_FILTER).map(|queued| assert!(queued));
    let armed = result.is_ok();
    if armed {
        let mut status = lock(&progress.status);
        status.report.armed = true;
        status.last_completion = Instant::now();
    }
    if started.send(result).is_err() || !armed {
        return;
    }

    loop {
        let completion = read.wait();
        let mut status = lock(&progress.status);
        let rearm = status.record(completion, read.stopping());
        progress.changed.notify_one();
        drop(status);
        if !rearm {
            return;
        }
        // The directory handle's notification buffer retains changes between reads.
        match read.issue(true, WATCH_FILTER) {
            Ok(true) => {}
            Ok(false) => return,
            Err(error) => {
                lock(&progress.status).coverage_lost(format!("rearm-error-{}", error.raw_os_error().unwrap_or(0)));
                return;
            }
        }
    }
}

impl Status {
    fn coverage_lost(&mut self, error: String) {
        self.report.armed = false;
        self.report.errors.push(error);
    }

    fn record(&mut self, completion: Completion, stopping: bool) -> bool {
        self.last_completion = Instant::now();
        match completion {
            Completion::Data(bytes) => {
                if parse(&bytes, &mut self.report.events).is_none() {
                    self.report.errors.push("parse-error".into());
                }
            }
            Completion::Overflow => self.report.overflows = self.report.overflows.saturating_add(1),
            Completion::Error(code) => {
                self.coverage_lost(format!("error-{code}"));
                return false;
            }
            Completion::Aborted => {
                self.report.armed &= stopping;
                return false;
            }
        }
        !stopping
    }
}

fn parse(mut data: &[u8], events: &mut Vec<String>) -> Option<()> {
    const HEADER: usize = 12;
    const ACTIONS: [&str; 5] = ["added", "removed", "modified", "renamed-old", "renamed-new"];
    loop {
        let header = data.first_chunk::<HEADER>()?;
        let field = |offset| u32::from_le_bytes(header[offset..offset + 4].try_into().unwrap());
        let (next, action, length) = (field(0) as usize, field(4), field(8) as usize);
        let end = if next == 0 { data.len() } else { next };
        // Every nonzero offset must advance beyond the whole record, with space for the next header.
        if length % 2 != 0 || (next != 0 && data.get(next..)?.len() < HEADER) {
            return None;
        }
        let name = data.get(HEADER..end)?.get(..length)?;
        let units: Vec<_> = name.chunks_exact(2).map(|b| u16::from_le_bytes([b[0], b[1]])).collect();
        let name = String::from_utf16_lossy(&units);
        events.push(match action {
            1..=5 => format!("{} {name}", ACTIONS[action as usize - 1]),
            other => format!("other-{other} {name}"),
        });
        if next == 0 {
            return Some(());
        }
        data = &data[next..];
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record(next: u32, action: u32, name: u16) -> Vec<u8> {
        let mut data: Vec<_> = [next, action, 2].into_iter().flat_map(u32::to_le_bytes).collect();
        data.extend(name.to_le_bytes());
        data.extend([0; 2]);
        data
    }

    #[test]
    fn parses_records_and_lossy_utf16() {
        let mut events = Vec::new();
        let mut data = record(16, 4, b'a'.into());
        data.extend(record(16, 5, 0x03b2));
        data.extend(record(0, 7, 0xd800));
        assert_eq!(parse(&data, &mut events), Some(()));
        assert_eq!(events, ["renamed-old a", "renamed-new β", "other-7 �"]);
    }

    #[test]
    fn rejects_short_odd_overrunning_and_cyclic_records() {
        let mut odd_name = record(0, 1, b'a'.into());
        odd_name[8] = 1;
        let mut overlong_name = record(0, 1, b'a'.into());
        overlong_name[8..12].copy_from_slice(&(u32::MAX - 1).to_le_bytes());
        let mut cycle = record(16, 1, b'a'.into());
        cycle.extend(record(u32::MAX - 15, 2, b'b'.into()));
        for data in [vec![0; 11], odd_name, overlong_name, record(32, 1, 0), record(4, 1, 0), cycle] {
            assert_eq!(parse(&data, &mut Vec::new()), None, "{data:?}");
        }
    }

    #[test]
    fn classifies_completions_and_coverage() {
        let mut status =
            Status { report: WatchReport { armed: true, ..WatchReport::default() }, last_completion: Instant::now() };
        assert!(status.record(Completion::from_result(Ok(vec![])), false));
        assert!(status.record(Completion::from_result(Err(1022)), false));
        assert_eq!(status.report.overflows, 2);
        assert!(status.record(Completion::from_result(Ok(vec![0])), false));
        assert_eq!(status.report.errors, ["parse-error"]);
        assert!(!status.record(Completion::from_result(Ok(record(0, 1, b'a'.into()))), true));
        assert_eq!(status.report.events, ["added a"]);
        assert!(!status.record(Completion::from_result(Err(995)), true));
        assert!(status.report.armed);
        assert!(!status.record(Completion::from_result(Err(995)), false));
        assert!(!status.report.armed);
        status.report.armed = true;
        assert!(!status.record(Completion::from_result(Err(87)), false));
        assert!(!status.report.armed);
        assert_eq!(status.report.errors, ["parse-error", "error-87"]);
    }
}
