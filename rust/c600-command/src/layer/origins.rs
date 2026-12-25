//! Where each workspace record's value comes from (K2 P5).
//!
//! A record's version grows with every write, an undo's too, so it says that something was written and not what. Its
//! origin says which journal action wrote the value that stands there. An undo gives back the value before its action
//! with that value's origin, a redo the value and the origin after it, and every other write makes a new origin, also
//! when it writes an equal value again. A stored filter names its dependencies by origin, and a `FilterRef` names the
//! job that an origin holds. The journal has no field for this: a replay makes the same origins again.

use super::{Change, CommandLayer};
use crate::filter::{FilterRef, STRUCTURE_LAYER_ROW};
use crate::store::{Store, Transaction, TransactionKind};
use crate::workspace::RecordWrite;

/// The journal action a record's value comes from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct RecordOrigin {
    /// The action's order, from 1.
    pub order: u64,
    /// The program job whose completion wrote the record, when the completion wrote this record alone: a `FilterRef`
    /// names it by its job and its result digest. `structure.layer` is a predicate only under its own row.
    pub job: Option<u64>,
    pub result: Option<String>,
}

impl RecordOrigin {
    /// The origin that `transaction`, which is no undo or redo, gives its write `write`.
    fn made_by(transaction: &Transaction, write: &RecordWrite) -> Option<RecordOrigin> {
        write.value.as_ref()?;
        let named = transaction.kind == TransactionKind::Workspace
            && transaction.records.len() == 1
            && (write.name != STRUCTURE_LAYER_ROW || transaction.row == STRUCTURE_LAYER_ROW);
        Some(RecordOrigin {
            order: transaction.order,
            job: transaction.job.filter(|_| named),
            result: transaction.result.clone().filter(|_| named),
        })
    }

    /// The `FilterRef` of a record of this origin; `None` for one that no single completion wrote.
    pub(super) fn reference(&self) -> Option<FilterRef> {
        Some(FilterRef { job: self.job?, digest: self.result.clone()? })
    }
}

/// The origins of an undoable action's records before and after it, in the order of its writes; `None` for a record
/// that holds no value there.
#[derive(Clone, Debug, Default)]
pub(super) struct ChangeOrigins {
    before: Vec<Option<RecordOrigin>>,
    after: Vec<Option<RecordOrigin>>,
}

/// The writes of `transaction`: a record write's one or a completion's.
fn writes(transaction: &Transaction) -> impl Iterator<Item = &RecordWrite> {
    transaction.record.iter().chain(&transaction.records)
}

impl<S: Store> CommandLayer<S> {
    /// The origins around `transaction`, a planned action that is no undo or redo, for its [`Change`].
    pub(super) fn origins_around(&self, transaction: &Transaction) -> ChangeOrigins {
        ChangeOrigins {
            before: writes(transaction).map(|write| self.origins.get(&write.name).cloned()).collect(),
            after: writes(transaction).map(|write| RecordOrigin::made_by(transaction, write)).collect(),
        }
    }

    /// Step 10 for the origins of the records a durable action wrote. An undo or a redo restores its target's, so it
    /// runs while the target's change is still on its stack.
    pub(super) fn adopt_origins(&mut self, transaction: &Transaction) {
        let step = matches!(transaction.kind, TransactionKind::Undo | TransactionKind::Redo);
        let restored = match transaction.target.filter(|_| step).and_then(|target| self.changes.get(&target)) {
            Some(Change::Record { origins, .. } | Change::Records { origins, .. }) => {
                if transaction.kind == TransactionKind::Undo {
                    origins.before.clone()
                } else {
                    origins.after.clone()
                }
            }
            _ => writes(transaction).map(|write| RecordOrigin::made_by(transaction, write)).collect(),
        };
        for (write, origin) in writes(transaction).zip(restored) {
            match origin {
                Some(origin) => self.origins.insert(write.name.clone(), origin),
                None => self.origins.remove(&write.name),
            };
        }
    }
}
