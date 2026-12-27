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
