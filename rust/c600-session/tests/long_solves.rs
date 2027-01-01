#![forbid(unsafe_code)]
//! What the frame's thread asks of the store takes as long for a solve of a hundred thousand steps as for one of ten: the
//! rest is a worker's (K2, wiring round 2). The host's `long_solves.rs` counts the bytes of both.
//!
//! What must never happen:
//! - a reader on another thread meets a step that was made after it took the history, or the session waits for it
//!   ([`a_shared_history_stays_as_it_was_while_the_session_goes_on`]);
//! - it meets a step whose fate nobody knows ([`a_shared_history_leaves_out_what_may_not_have_landed`]).

mod common;

use c600_command::{code, CommandLayer, Fate, History, Secret, Shell, Status, Store, Table};
use c600_kernel::json::{self, Value};
use c600_kernel::ProtectedSet;
use c600_session::disk::{Fault, MemDisk};
use c600_session::JournalStore;

/// A session of three steps. The shortest durable step: one orbit is protected.
fn three_steps() -> History {
    let (kernel, secret) = (common::kernel(), Secret::fixed([7; 32]));
    let store = JournalStore::create(Box::new(MemDisk::new())).unwrap();
    let start = kernel.solved();
    let mut layer = CommandLayer::new(kernel, Table::h08(), secret.clone(), store, "s", start, ProtectedSet::none());
    let mut shell = Shell::new(secret, "solver");
    for orbit in 1..=3 {
        let args = json::object([("orbits", Value::Array(vec![Value::Int(orbit)])), ("confirm", Value::Bool(true))]);
        let receipt = shell.invoke(&mut layer, "protection.orbit.set", args).unwrap();
        assert!(matches!(receipt.status, Status::Completed(_)), "{:?}", receipt.status);
    }
    let history = layer.store().history_reader().history().unwrap();
    assert_eq!(history.transactions.len(), 3);
    history
}

/// Never: a reader on another thread meets a step that was made after it took the history, or one whose fate nobody knows;
/// and never: the session waits for that reader.
#[test]
fn a_shared_history_stays_as_it_was_while_the_session_goes_on() {
    let whole = three_steps();
    let mut store = JournalStore::create(Box::new(MemDisk::new())).unwrap();
    let reader = store.history_reader();
    assert_eq!(reader.shared().unwrap_err().code, code::UNKNOWN_SESSION);
    assert_eq!(store.begin(&whole.genesis), Fate::Durable);
    assert_eq!(store.begin_epoch(1), Fate::Durable);
    assert_eq!(store.transact(&whole.transactions[0]), Fate::Durable);
    let first = reader.shared().unwrap();
    // The session goes on in the middle of the reader's walk, on this one thread: a walk that held it would never end.
    for (at, action) in first.actions.iter().enumerate() {
        assert_eq!((at, action), (0, &whole.transactions[0]));
        assert_eq!(store.transact(&whole.transactions[1]), Fate::Durable);
        assert_eq!(store.begin_epoch(2), Fate::Durable);
    }
    assert_eq!((first.actions.len(), first.epochs.as_slice()), (1, &[1][..]));
    let second = reader.shared().unwrap();
    assert!(second.actions.iter().eq(&whole.transactions[..2]) && *second.genesis == whole.genesis);
    assert_eq!(second.epochs.as_slice(), [1, 2]);
    // Nothing was copied for the second reader either.
    assert!(std::ptr::eq(&first.actions[0], &second.actions[0]));
}

/// Never: a history with an action whose fate nobody knows, or a journal that is read again on the thread that asks.
#[test]
fn a_shared_history_leaves_out_what_may_not_have_landed() {
    let whole = three_steps();
    for fault in [Fault::Partial(9), Fault::Persisted] {
        let disk = MemDisk::new();
        let mut store = JournalStore::create(Box::new(disk.clone())).unwrap();
        assert_eq!(store.begin(&whole.genesis), Fate::Durable);
        assert_eq!(store.transact(&whole.transactions[0]), Fate::Durable);
        // The write and, where that is tried, its being taken back.
        (0..4).for_each(|later| disk.fail_write(disk.writes() + later, fault));
        assert_eq!(store.transact(&whole.transactions[1]), Fate::Unknown, "{fault:?}");
        let shared = store.history_reader().shared().unwrap();
        assert!(shared.actions.iter().eq(&whole.transactions[..1]), "{fault:?}");
    }
}
