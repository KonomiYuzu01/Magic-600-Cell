//! One unsynced line, bound to the exact start. The worker owns no session lock while it waits.
use super::*;
use c600_command::layer::timer::Pulse;
use std::sync::{mpsc, Weak};

#[derive(Default)]
pub(super) struct Timer {
    pub pulse: Weak<Pulse>,
    pub elapsed: u64,
    _until_pause: Option<mpsc::Sender<()>>,
}

impl Timer {
    /// The same time with its thread after the journal was read again, whose last action says `elapsed`. One that a stop
    /// ended runs no more, and its thread ends with it.
    pub(super) fn read_again(self, elapsed: u64, stopped: bool) -> Timer {
        if stopped {
            return Timer::default();
        }
        Timer { elapsed, ..self }
    }
}

fn line(key: &str, seconds: u64) -> String {
    let check = sha256_hex(format!("{key}/{seconds}").as_bytes());
    format!("{seconds} {check}\n")
}

impl JournalStore {
    pub(super) fn watch(&self, pulse: Weak<Pulse>) {
        let (send, end) = mpsc::channel();
        let mut inner = self.inner();
        inner.held.timer = Timer { pulse, elapsed: 0, _until_pause: Some(send) };
        let store = Arc::downgrade(&self.0);
        let _ = std::thread::Builder::new().spawn(move || {
            while let Err(mpsc::RecvTimeoutError::Timeout) = end.recv_timeout(std::time::Duration::from_secs(30)) {
                let Some(store) = store.upgrade() else { break };
                if !store.lock().unwrap_or_else(PoisonError::into_inner).tick() {
                    break;
                }
            }
        });
    }

    pub fn timer_tick(&self) -> bool {
        self.inner().tick()
    }
}

impl Inner {
    fn tick(&mut self) -> bool {
        let Some(pulse) = self.held.timer.pulse.upgrade() else { return false };
        let (seconds, gap) = pulse.sample(true);
        if !gap {
            let _ = self.journal.replace_beside("timer", line(&pulse.key, seconds).as_bytes());
        }
        !gap
    }

    pub(super) fn seconds(&mut self, key: &str) -> u64 {
        let bytes = self.journal.read_start("timer", 96).ok().flatten().unwrap_or_default();
        let n = std::str::from_utf8(&bytes).ok().and_then(|s| s.split_once(' ')?.0.parse::<i64>().ok());
        n.filter(|&n| n >= 0 && line(key, n as u64).as_bytes() == bytes)
            .map_or(0, |n| n as u64)
            .max(self.held.timer.elapsed)
    }
}

#[cfg(all(test, feature = "mem-disk"))]
mod tests {
    use super::*;
    use std::time::Duration;

    /// The thread that writes the line has nobody to tell when it ends, so it is counted by what it has of the store. It
    /// goes on over a reading of the journal, and ends with its time.
    #[test]
    fn the_thread_goes_over_to_what_was_read_again() {
        let store = JournalStore::create(Box::new(crate::disk::MemDisk::new())).unwrap();
        store.watch(Weak::new());
        let runs = || Arc::weak_count(&store.0) == 1;
        {
            let mut inner = store.inner();
            inner.unsettled = true;
            inner.settle();
            assert!(!inner.unsettled);
        }
        std::thread::sleep(Duration::from_millis(300));
        assert!(runs(), "the reading ended it");
        store.inner().held.timer = Timer::default();
        for _ in 0..1_000 {
            if !runs() {
                return;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        panic!("it did not end");
    }
}
