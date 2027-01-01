//! The durable actions of a session, shared between the store that goes on appending and whoever reads them on another
//! thread (K2, wiring round 2, W17; draft).
//!
//! An action never changes once it is durable, none goes away, and a later one comes behind it. So a reader needs no copy
//! and no lock: [`ActionLog::so_far`] is a handle and a length, whatever the length is, and what is appended afterwards
//! is not in it. The store never waits for a reader, and a reader never waits for the store.
//!
//! The actions stand on shelves that are never moved, and the shelves in rows of which each is twice as long as the one
//! before. So an append costs the same for the first action and for the millionth.

use std::ops::Index;
use std::sync::{Arc, OnceLock};

use crate::store::{Genesis, History, Transaction};

/// The actions on one shelf.
const SHELF: usize = 64;

type Shelf = Box<[OnceLock<Transaction>]>;
type Row = Box<[OnceLock<Shelf>]>;
type Rows = [OnceLock<Row>; usize::BITS as usize];

fn empty<T>(places: usize) -> Box<[OnceLock<T>]> {
    std::iter::repeat_with(OnceLock::new).take(places).collect()
}

/// The row, the shelf in it and the place on the shelf of the action `index`.
fn place(index: usize) -> (usize, usize, usize) {
    let shelf = index / SHELF + 1;
    let row = shelf.ilog2() as usize;
    (row, shelf - (1 << row), index % SHELF)
}

/// The first actions of a session in order, as many as there were when it was taken ([`ActionLog::so_far`]). A copy of it is
/// the same actions, not new ones.
#[derive(Clone, Debug)]
pub struct Actions {
    rows: Arc<Rows>,
    len: usize,
}

impl Actions {
    pub fn len(&self) -> usize {
        self.len
    }

    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// The first `len` of them, or all where there are no more.
    pub fn first(&self, len: usize) -> Actions {
        Actions { rows: self.rows.clone(), len: self.len.min(len) }
    }

    pub fn get(&self, index: usize) -> Option<&Transaction> {
        let (row, shelf, at) = place(index);
        (index < self.len).then(|| self.rows[row].get()?.get(shelf)?.get()?.get(at)?.get()).flatten()
    }

    pub fn last(&self) -> Option<&Transaction> {
        self.get(self.len.checked_sub(1)?)
    }

    pub fn iter(&self) -> impl DoubleEndedIterator<Item = &Transaction> + ExactSizeIterator + '_ {
        self.from(0)
    }

    /// The actions from the one at `first` on; none behind the last.
    pub fn from(&self, first: usize) -> impl DoubleEndedIterator<Item = &Transaction> + ExactSizeIterator + '_ {
        (first.min(self.len)..self.len).map(|index| &self[index])
    }
}

impl Index<usize> for Actions {
    type Output = Transaction;

    fn index(&self, index: usize) -> &Transaction {
        self.get(index).unwrap_or_else(|| panic!("the action {index} of {}", self.len))
    }
}

/// The list that a store appends to. It has no copy: two of them would write to the same places.
#[derive(Debug)]
pub struct ActionLog(Actions);

impl Default for ActionLog {
    fn default() -> ActionLog {
        ActionLog(Actions { rows: Arc::new(std::array::from_fn(|_| OnceLock::new())), len: 0 })
    }
}

impl ActionLog {
    pub fn push(&mut self, action: Transaction) {
        let (row, shelf, at) = place(self.0.len);
        let shelves = self.0.rows[row].get_or_init(|| empty(1 << row));
        let fresh = shelves[shelf].get_or_init(|| empty(SHELF))[at].set(action).is_ok();
        assert!(fresh, "one log appends, and only behind its last action");
        self.0.len += 1;
    }

    /// The actions that are in the log now.
    pub fn so_far(&self) -> Actions {
        self.0.clone()
    }
}

impl std::ops::Deref for ActionLog {
    type Target = Actions;

    fn deref(&self) -> &Actions {
        &self.0
    }
}

impl FromIterator<Transaction> for ActionLog {
    fn from_iter<T: IntoIterator<Item = Transaction>>(actions: T) -> ActionLog {
        let mut log = ActionLog::default();
        actions.into_iter().for_each(|action| log.push(action));
        log
    }
}

/// A session's history as it stood at one moment, which nothing changes any more: a [`History`] without a copy.
#[derive(Clone, Debug)]
pub struct SharedHistory {
    pub genesis: Arc<Genesis>,
    pub epochs: Arc<Vec<u64>>,
    pub actions: Actions,
}

impl From<History> for SharedHistory {
    fn from(history: History) -> SharedHistory {
        let actions = history.transactions.into_iter().collect::<ActionLog>().so_far();
        SharedHistory { genesis: Arc::new(history.genesis), epochs: Arc::new(history.epochs), actions }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::TransactionKind;
    use crate::{Caller, Revision};
    use c600_kernel::json::Value;

    fn action(order: u64) -> Transaction {
        let none = String::new;
        let revision = Revision {
            session: none(),
            epoch: 0,
            identity: none(),
            mode: "",
            head: none(),
            state: order,
            workspace: 0,
            protection: 0,
            digest: none(),
        };
        Transaction {
            kind: TransactionKind::Commit,
            event: format!("e{order}"),
            order,
            target: None,
            caller: Caller::Shell,
            command: none(),
            row: none(),
            request: none(),
            literal: none(),
            pre: none(),
            post: none(),
            revision,
            recipe: Value::Null,
            orbits: Vec::new(),
            confirm: false,
            job: None,
            result: None,
            record: None,
            policy: None,
            records: Vec::new(),
            rotation: None,
            rotations: Vec::new(),
            crossing: None,
            block: None,
            blocks: Vec::new(),
            budget: None,
            history: None,
        }
    }

    /// Never: an action stands at another place than the one that it was appended at, at the end of a shelf and of a row too.
    #[test]
    fn every_action_stands_where_it_was_appended() {
        let mut log = ActionLog::default();
        assert!(log.is_empty() && log.get(0).is_none() && log.last().is_none() && log.iter().next().is_none());
        let all = SHELF as u64 * 9 + 3;
        for order in 1..=all {
            log.push(action(order));
            assert_eq!((log.len() as u64, log.last().unwrap().order), (order, order));
            assert!(log.get(log.len()).is_none());
        }
        assert!(log.iter().map(|action| action.order).eq(1..=all));
        assert!(log.iter().rev().map(|action| action.order).eq((1..=all).rev()));
        assert!(log.from(SHELF).map(|action| action.order).eq(SHELF as u64 + 1..=all));
        assert_eq!((log.from(all as usize).len(), log.from(usize::MAX).len()), (0, 0));
        assert_eq!(log.iter().rposition(|action| action.order == 70), Some(69));
    }

    /// Never: what was taken shows an action that was appended later, or copies one.
    #[test]
    fn what_was_taken_stays_as_it_was() {
        let mut log: ActionLog = (1..=SHELF as u64 - 1).map(action).collect();
        let taken = log.so_far();
        for order in SHELF as u64..=300 {
            log.push(action(order));
        }
        assert_eq!((taken.len(), log.len()), (SHELF - 1, 300));
        assert!(taken.get(SHELF - 1).is_none() && taken.iter().all(|action| action.order < SHELF as u64));
        assert!(taken.iter().zip(log.iter()).all(|(one, other)| std::ptr::eq(one, other)));
        // It outlives the log.
        drop(log);
        assert!(taken.iter().map(|action| action.order).eq(1..SHELF as u64));
    }

    /// Never: a reader on another thread meets an action that is not whole, or waits for the log.
    #[test]
    fn a_thread_reads_while_the_log_grows() {
        let mut log: ActionLog = (1..=100).map(action).collect();
        let taken = log.so_far();
        let (sent, reads) = std::sync::mpsc::channel::<Actions>();
        let reader = std::thread::spawn(move || {
            assert_eq!(taken.iter().count(), 100);
            for later in reads {
                assert!(later.iter().map(|action| action.order).eq(1..=later.len() as u64));
            }
        });
        for order in 101..=1_000 {
            log.push(action(order));
            sent.send(log.so_far()).unwrap();
        }
        drop(sent);
        reader.join().unwrap();
    }
}
