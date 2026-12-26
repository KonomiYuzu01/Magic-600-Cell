//! The store: the journal file and the content-addressed state objects on a [`Disk`].
//!
//! One durable action is one frame, appended and synced before the engine replies (R-06). When the append or its sync
//! fails, the store cuts the journal back to its last durable length and syncs that. Only a cut that succeeds proves
//! the action absent; any other failure leaves the action's fate unknown, and the session turns read-only (KN5.23,
//! ONE.70). A state object is written and synced before the frame that cites it, so a failed object write leaves the
//! journal as it was.

use std::io;

use crate::disk::Disk;
use crate::journal::{self, Tail};

pub(crate) const JOURNAL: &str = "journal";

/// Why a write did not become durable.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Fate {
    /// The action is proved absent.
    RolledBack,
    /// Nothing proves whether the action is durable.
    Unknown,
}

pub(crate) struct Store {
    disk: Box<dyn Disk>,
    /// The durable length of the journal.
    len: u64,
    /// The reads made so far (R-13 counts them).
    pub(crate) reads: u64,
}

/// What opening found.
pub(crate) struct Opened {
    pub store: Store,
    pub records: Vec<Vec<u8>>,
    /// The offset of a damaged frame; the records stop before it.
    pub damaged: Option<u64>,
    /// What follows the last whole frame, when there is a journal.
    tail: Option<Tail>,
}

impl Opened {
    /// Makes what was read durable before anything uses it: a frame written but not synced before a restart is synced
    /// now. A torn final frame, which a crash during an append leaves, is cut off first. A damaged journal is left as
    /// it is.
    pub(crate) fn settle(&mut self) -> io::Result<()> {
        match self.tail {
            None | Some(Tail::Damaged(_)) => Ok(()),
            Some(tail) => {
                if tail == Tail::Torn {
                    self.store.disk.truncate(JOURNAL, self.store.len)?;
                }
                self.store.disk.sync(JOURNAL)
            }
        }
    }
}

impl Store {
    /// The store of a journal that was just made and is empty: nothing is read, settled or cut.
    pub(crate) fn fresh(disk: Box<dyn Disk>) -> Store {
        Store { disk, len: 0, reads: 0 }
    }

    /// Reads the journal and settles it (see [`Opened::settle`]).
    pub(crate) fn open(disk: Box<dyn Disk>) -> io::Result<Opened> {
        let mut opened = Store::read_journal(disk)?;
        opened.settle()?;
        Ok(opened)
    }

    /// Takes the session lock, then reads the journal and writes nothing. A lock that another opener holds refuses
    /// the open before any read (`io::ErrorKind::WouldBlock`). So a second opener never cuts a frame that the
    /// holder acknowledged, and never syncs or replays what the holder is writing (KN4.1, Fable lead L9).
    pub(crate) fn read_journal(mut disk: Box<dyn Disk>) -> io::Result<Opened> {
        disk.lock()?;
        let mut store = Store::fresh(disk);
        let Some(bytes) = store.read(JOURNAL)? else {
            return Ok(Opened { store, records: Vec::new(), damaged: None, tail: None });
        };
        let scan = journal::scan(&bytes);
        store.len = scan.end;
        let damaged = match scan.tail {
            Tail::Damaged(at) => Some(at),
            _ => None,
        };
        Ok(Opened { store, records: scan.payloads, damaged, tail: Some(scan.tail) })
    }

    /// Reads the journal again and settles it as an open does, keeping the disk: after a write whose fate was unknown,
    /// what the journal holds decides it, and the durable length is taken from there. Returns the whole frames and the
    /// offset of a damaged one, which is left as it is.
    pub(crate) fn reread(&mut self) -> io::Result<(Vec<Vec<u8>>, Option<u64>)> {
        let Some(bytes) = self.read(JOURNAL)? else {
            self.len = 0;
            return Ok((Vec::new(), None));
        };
        let scan = journal::scan(&bytes);
        self.len = scan.end;
        match scan.tail {
            Tail::Damaged(at) => return Ok((scan.payloads, Some(at))),
            Tail::Torn => self.disk.truncate(JOURNAL, self.len)?,
            Tail::Clean => {}
        }
        self.disk.sync(JOURNAL)?;
        Ok((scan.payloads, None))
    }

    pub(crate) fn read(&mut self, name: &str) -> io::Result<Option<Vec<u8>>> {
        self.reads += 1;
        self.disk.read(name)
    }

    pub(crate) fn read_start(&mut self, name: &str, limit: usize) -> io::Result<Option<Vec<u8>>> {
        self.reads += 1;
        self.disk.read_start(name, limit)
    }

    /// Appends one record as a frame and syncs it.
    pub(crate) fn append(&mut self, payload: &[u8]) -> Result<(), Fate> {
        let bytes = journal::frame(payload);
        let written = self.disk.append(JOURNAL, &bytes).and_then(|()| self.disk.sync(JOURNAL));
        match written {
            Ok(()) => {
                self.len += bytes.len() as u64;
                Ok(())
            }
            Err(_) => match self.disk.truncate(JOURNAL, self.len).and_then(|()| self.disk.sync(JOURNAL)) {
                Ok(()) => Err(Fate::RolledBack),
                Err(_) => Err(Fate::Unknown),
            },
        }
    }

    /// Appends to a file beside the journal, without a sync: what stands there decides nothing.
    pub(crate) fn append_beside(&mut self, name: &str, bytes: &[u8]) -> io::Result<()> {
        self.disk.append(name, bytes)
    }

    /// Writes a file beside the journal whole, in the place of an earlier one, without a sync.
    pub(crate) fn replace_beside(&mut self, name: &str, bytes: &[u8]) -> io::Result<()> {
        self.disk.create(name, bytes)
    }

    /// Writes and syncs an object. A failure leaves the journal untouched, so the action that needed the object
    /// is proved absent; an uncited partial object is harmless and is written again when it is next needed.
    pub(crate) fn put_object(&mut self, name: &str, bytes: &[u8]) -> Result<(), Fate> {
        let path = format!("objects/{name}");
        self.disk.create(&path, bytes).and_then(|()| self.disk.sync(&path)).map_err(|_| Fate::RolledBack)
    }

    /// Syncs an object the disk holds, so that one whose earlier write reached the disk without its sync is durable
    /// before a frame cites it.
    pub(crate) fn sync_object(&mut self, name: &str) -> Result<(), Fate> {
        self.disk.sync(&format!("objects/{name}")).map_err(|_| Fate::RolledBack)
    }

    pub(crate) fn get_object(&mut self, name: &str) -> io::Result<Option<Vec<u8>>> {
        self.read(&format!("objects/{name}"))
    }
}
