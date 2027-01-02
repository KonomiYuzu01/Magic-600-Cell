//! The command layer's durable store over KN4's journal: M6's durable semantics under c600-command's KN5 (chapter 01
//! section 6).
//!
//! [`JournalStore`] implements [`Store`] and [`Reopen`] on a [`Disk`]. Every record is one journal frame, appended and
//! synced before the layer adopts what it records (R-06). The session's start state and every record value an action
//! writes are objects, each written and synced before the frame that cites it, so the frame is the commit point and an
//! object that no frame cites is ignored. A failed append that the store cuts back is rolled back; any other failure
//! leaves the fate unknown until the journal is read again, which then decides it (KN5.23, ONE.70).
//! [`c600_command::CommandLayer::open`] replays the history through the kernel: a damaged frame, a record that does
//! not read, or a record object that is missing or does not match its name, ends the history, and the layer opens in
//! read-only recovery.
//!
//! The record shapes are drafts (format `c600-command-journal-draft-1`, apart from M6's `c600-session-draft-1`; each is
//! one canonical JSON value):
//!
//! - first and once, `{"record": "command_session", "format", "session", "identity", "epoch", "start", "orbits",
//!   "profile"}`, where `start` names the start state's object, which is the state's digest, and `profile` is the
//!   session's profile by BND.15's name (BND.17). A session record without `profile`, as journals written before it
//!   have, reads as `solving`;
//! - `{"record": "command_epoch", "epoch"}` for every epoch a layer opened after the first, so no open draws it again;
//! - `{"record": "command_action", "transaction"}` for every durable action, in [`Transaction::to_json`]'s form,
//!   except that each record value the action writes (`record`'s `value` and each of `records`', when not `null`) is
//!   a reference `{"object": name}` to its record object. The receipt is a function of the transaction, so the effect
//!   and its receipt are one write (KN5.23);
//! - `{"record": "command_workspace", "id", "kind", "value"}` for every write of a workspace record outside the action
//!   order (PS1.16, PS1.44, FP.37; LP4-9): a recording (`kind` `c600-recording-draft`, its `value` a reference to its
//!   record object) or a playback state (`kind` `c600-playback-draft`, its `value` inline), under the recording's name
//!   as `id`. It takes no action number, has no receipt and creates no undo target, and no transaction cites it; the
//!   last record of an id and kind wins. [`JournalStore::recorder`] writes and reads these ([`crate::recorder`]). A
//!   reader that predates this record stops at it, as at any record it does not read.
//!
//! A record object is a value's canonical [`c600_command::RecordValue::to_json`] bytes, named by their SHA-256, which
//! is the value's content digest ([`c600_command::RecordValue::digest`], KN0.8). It is charged to FP.9's
//! `record_stored` and `record_decoded` rows when it is written and when it is read; it is stored raw, so both amounts
//! are its length. A value over FP.9's bound is refused with `PS1:resource_limit.persistence_size` before anything is
//! written. An object that the disk already holds under its name with the same bytes is not written again, and its
//! value is still charged. The frame holds the references, so a record value up to FP.9's bound is not held to the
//! frame's 16 MiB draft bound; the frame's other fields, a record write's kept part blocks among them, still are. A
//! journal written before record objects holds its values inline, and those still read.

use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use c600_command::{
    identity_from_json, identity_json, unread, ActionLog, Actions, Error, Fate, Genesis, History, Note, Profile,
    Recorded, Reopen, SharedHistory, Store, Transaction, NOTE_BYTES,
};
use c600_digest::sha256_hex;
use c600_kernel::json::{self, Value};
use c600_kernel::SLOTS;

use crate::disk::Disk;
use crate::fresh::Fresh;
use crate::journal::{Scan, Tail, MAX_PAYLOAD};
use crate::persist::codec::charge;
use crate::store::{self as journal, Fate as Written};
use crate::types::code;

mod notes;
mod timer;
mod whole;
pub use notes::{HANDED, NOTES};
pub use whole::{Locks, Whole};

/// The record format (a draft).
pub const FORMAT: &str = "c600-command-journal-draft-1";

const SESSION: &str = "command_session";
const EPOCH: &str = "command_epoch";
const ACTION: &str = "command_action";
const WORKSPACE: &str = "command_workspace";
/// A record value's reference to its record object: this one field, the object's name.
const OBJECT: &str = "object";
/// FP.9's rows that a record object is charged to.
const RECORD_ROWS: [&str; 2] = ["record_stored", "record_decoded"];

/// The objects a record cites, each with its name, in order.
type Objects = Vec<(String, Vec<u8>)>;

/// A store for one session of the command layer, on a journal. Its [`JournalStore::recorder`] shares the journal.
pub struct JournalStore(Arc<Mutex<Inner>>, Option<SessionDisk>);

pub(crate) struct Inner {
    journal: journal::Store,
    source: Option<crate::disk::BackupFiles>,
    opening: Option<PendingOpen>,
    held: Held,
    /// An append whose fate was unknown: the journal is read again before anything relies on what it holds.
    unsettled: bool,
    /// The objects this store has written or synced, which a frame may cite without syncing them again.
    synced: BTreeSet<String>,
    notes: notes::End,
}

/// What the journal holds, in order.
#[derive(Default)]
struct Held {
    timer: timer::Timer,
    prefix: Prefix,
    /// Where the last record that reads ends: behind it is the damage, if there is any.
    whole: u64,
    genesis: Option<Arc<Genesis>>,
    epochs: Arc<Vec<u64>>,
    transactions: ActionLog,
    /// The SHA-256 of each transaction's journal record, which binds its note ([`notes`]).
    digests: Vec<String>,
    /// Where the history stops early: a damaged frame or a record that does not read (KN5.23).
    damaged: Option<Error>,
    /// Whether it stops there only because a newer version of the program wrote what follows ([`newer`]).
    newer: bool,
    /// The recordings and playback states of the workspace records outside the action order, the last of each.
    kept: Recorded,
}

impl Held {
    /// What stands now, once the session has begun.
    fn shared(&self) -> Option<SharedHistory> {
        let (genesis, epochs) = (self.genesis.clone()?, Arc::clone(&self.epochs));
        Some(SharedHistory { genesis, epochs, actions: self.transactions.so_far() })
    }
}

/// A fixed-size commitment to the sequence of whole frames. The backup reader can release
/// the store mutex before doing any I/O, even when given a separately opened file handle.
#[derive(Default, Clone)]
pub(crate) struct Prefix {
    pub end: u64,
    pub digests: c600_digest::Sha256,
    pub notes_revision: u64,
    pub pending_note: Option<u64>,
    /// The handed-out words since the opening: how often their file was replaced, or may be torn, and how many bytes were
    /// appended to it.
    pub handed: (u64, u64),
}

impl Prefix {
    pub(crate) fn include(&mut self, payload: &[u8]) {
        self.frame(payload.len(), &c600_digest::sha256(payload));
    }

    /// [`Prefix::include`] of a payload of `length` bytes whose SHA-256 is `sum`.
    fn frame(&mut self, length: usize, sum: &[u8; 32]) {
        self.end += (length + crate::journal::FRAMING) as u64;
        self.digests.update(sum);
    }
}

pub(crate) enum Record {
    Session {
        session: String,
        identity: c600_kernel::IdentityBlock,
        epoch: u64,
        start: String,
        orbits: Vec<usize>,
        profile: Profile,
    },
    Epoch(u64),
    /// An action's transaction as the frame holds it, before its record objects are read.
    Action(Value),
    /// A workspace record outside the action order, its value as the frame holds it.
    Workspace {
        id: String,
        kind: String,
        value: Value,
    },
}

pub(crate) fn io(e: std::io::Error) -> Error {
    Error::new(code::DISK_FULL, format!("the session storage failed: {e}"))
}

/// An I/O error at open. A session lock that another opener holds is `KN4:busy.session_locked` (draft). Only the
/// lock answers `WouldBlock`, since a regular file's read, cut or sync never does.
fn open_io(e: std::io::Error) -> Error {
    match e.kind() {
        std::io::ErrorKind::WouldBlock => {
            Error::new(code::SESSION_LOCKED, format!("the session is open elsewhere: {e}"))
        }
        _ => io(e),
    }
}

fn text(s: &str) -> Value {
    Value::String(s.to_owned())
}

fn nat(value: &Value) -> Option<u64> {
    value.as_i64().and_then(|n| u64::try_from(n).ok())
}

/// A state object's bytes: the labels as little-endian 32-bit integers, so its name is the state's digest (as M6).
fn object_bytes(labels: &[i32]) -> Vec<u8> {
    labels.iter().flat_map(|label| label.to_le_bytes()).collect()
}

fn object_labels(bytes: &[u8]) -> Option<Vec<i32>> {
    if bytes.len() != 4 * SLOTS {
        return None;
    }
    Some(bytes.chunks_exact(4).map(|c| i32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect())
}

/// The canonical bytes of a record, checked to fit a frame and to read back as the same value.
fn checked(value: &Value) -> Result<Vec<u8>, Error> {
    let bytes = value.canonical().into_bytes();
    if bytes.len() > MAX_PAYLOAD {
        return Err(Error::new(code::RECORD_TOO_LARGE, format!("{} bytes", bytes.len())));
    }
    if json::parse(&bytes).ok().as_ref() != Some(value) {
        return Err(Error::new(code::NONCANONICAL_VALUE, "the record does not read back as itself"));
    }
    Ok(bytes)
}

/// FP.9's charges of a record object (PS1.11). The object is stored raw, so its length is both rows' amount.
fn charged(bytes: &[u8]) -> Result<(), Error> {
    for row in RECORD_ROWS {
        if let Err(refusal) = charge(row, bytes.len() as u128) {
            let detail = refusal.limit.map_or_else(String::new, |limit| {
                format!("{} bytes above {} at FP.9's `{}`", limit.attempted, limit.max, limit.row)
            });
            return Err(Error::new(refusal.code, detail));
        }
    }
    Ok(())
}

/// Whether a cited name can be an object's: 64 lowercase hexadecimal digits, so it never names a file outside
/// `objects/`.
pub(crate) fn object_name(name: &str) -> bool {
    name.len() == 64 && name.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// The record values a transaction's journal form carries: `record`'s `value` and each of `records`'.
pub(crate) fn record_values(transaction: &mut Value) -> Vec<&mut Value> {
    let Value::Object(fields) = transaction else { return Vec::new() };
    let mut values = Vec::new();
    for (field, value) in fields.iter_mut() {
        let writes = match (field.as_str(), value) {
            ("record", write) => std::slice::from_mut(write),
            ("records", Value::Array(writes)) => writes.as_mut_slice(),
            _ => continue,
        };
        for write in writes {
            if let Value::Object(write) = write {
                values.extend(write.get_mut("value"));
            }
        }
    }
    values
}

/// An action's record and the record objects it cites, in order. Each record value the transaction writes is charged
/// to FP.9's record rows, checked to read back as itself and replaced by the reference to its object.
fn action_record(transaction: &Transaction) -> Result<(Value, Objects), Error> {
    let mut form = transaction.to_journal()?;
    let mut objects = Vec::new();
    for value in record_values(&mut form) {
        if *value == Value::Null {
            continue;
        }
        let bytes = value.canonical().into_bytes();
        charged(&bytes)?;
        if json::parse(&bytes).ok().as_ref() != Some(&*value) {
            return Err(Error::new(code::NONCANONICAL_VALUE, "a record value does not read back as itself"));
        }
        let name = sha256_hex(&bytes);
        *value = json::object([(OBJECT, text(&name))]);
        objects.push((name, bytes));
    }
    Ok((json::object([("record", text(ACTION)), ("transaction", form)]), objects))
}

/// Reads the record object that a record value's reference cites in place of the reference. A value written inline,
/// as journals before record objects hold them, or `null` stays as it is. An object that is missing, that FP.9's
/// record rows refuse, or whose bytes do not match its name or are not canonical does not read (`false`); a disk read
/// that fails is an error.
fn read_object(store: &mut journal::Store, value: &mut Value) -> Result<bool, Error> {
    let reference = value.as_object().filter(|fields| fields.len() == 1).and_then(|_| value.get(OBJECT)?.as_str());
    let Some(name) = reference.map(str::to_owned) else { return Ok(true) };
    if !object_name(&name) {
        return Ok(false);
    }
    let Some(bytes) = store.get_object(&name).map_err(io)? else { return Ok(false) };
    if charged(&bytes).is_err() || sha256_hex(&bytes) != name {
        return Ok(false);
    }
    match json::parse(&bytes) {
        Ok(read) if read.canonical().as_bytes() == bytes.as_slice() => {
            *value = read;
            Ok(true)
        }
        _ => Ok(false),
    }
}

/// An action's transaction, with its record objects read in place of their references; `None` when a cited object or
/// the transaction does not read.
fn read_action(store: &mut journal::Store, mut transaction: Value) -> Result<Option<Transaction>, Error> {
    for value in record_values(&mut transaction) {
        if !read_object(store, value)? {
            return Ok(None);
        }
    }
    Ok(Transaction::from_json(&transaction))
}

fn session_record(genesis: &Genesis) -> Value {
    json::object([
        ("record", text(SESSION)),
        ("format", text(FORMAT)),
        ("session", text(&genesis.session)),
        ("identity", identity_json(&genesis.identity)),
        ("epoch", Value::Int(genesis.epoch as i64)),
        ("start", text(&genesis.digest)),
        ("orbits", Value::Array(genesis.orbits.iter().map(|&orbit| Value::Int(orbit as i64)).collect())),
        ("profile", text(genesis.profile.name())),
    ])
}

/// Reads one record strictly: canonical bytes, a known record name, every field and no other.
pub(crate) fn read_record(payload: &[u8]) -> Option<Record> {
    read_timed(payload, &mut 0)
}

fn read_timed(payload: &[u8], elapsed: &mut u64) -> Option<Record> {
    let value = json::parse(payload).ok()?;
    (value.canonical().as_bytes() == payload).then_some(())?;
    let fields = value.as_object()?.len();
    match value.get("record")?.as_str()? {
        SESSION if value.get("format")?.as_str()? == FORMAT => {
            let profile = match (fields, value.get("profile")) {
                (7, None) => Profile::Solving,
                (8, Some(name)) => Profile::from_name(name.as_str()?)?,
                _ => return None,
            };
            let orbits = value.get("orbits")?.as_array()?;
            let orbits = orbits.iter().map(|o| nat(o).and_then(|n| usize::try_from(n).ok())).collect::<Option<_>>()?;
            Some(Record::Session {
                session: value.get("session")?.as_str()?.to_owned(),
                identity: identity_from_json(value.get("identity")?)?,
                epoch: nat(value.get("epoch")?)?,
                start: value.get("start")?.as_str()?.to_owned(),
                orbits,
                profile,
            })
        }
        EPOCH if fields == 2 => Some(Record::Epoch(nat(value.get("epoch")?)?)),
        ACTION if fields == 2 || fields == 3 && value.get("elapsed").is_some() => {
            *elapsed = match value.get("elapsed") {
                None => 0,
                Some(n) => nat(n)?,
            };
            Some(Record::Action(value.get("transaction")?.clone()))
        }
        WORKSPACE if fields == 4 => Some(Record::Workspace {
            id: value.get("id")?.as_str()?.to_owned(),
            kind: value.get("kind")?.as_str()?.to_owned(),
            value: value.get("value")?.clone(),
        }),
        _ => None,
    }
}

/// Why a whole record does not read that only a newer version of the program can have written: its checksum holds, and no
/// version up to this one wrote a record or a change of its kind.
fn newer(payload: &[u8]) -> Option<String> {
    let value = json::parse(payload).ok()?;
    match value.get("record")?.as_str()? {
        ACTION => unread(value.get("transaction")?),
        SESSION | EPOCH | WORKSPACE => None,
        name => Some(format!("this version does not know `{name}`: a newer version of the program wrote it")),
    }
}

/// What names a journal as it was read: its whole frames, by the SHA-256 of their checksums, which are over all that a
/// frame holds, and a torn end.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Frames {
    end: u64,
    digest: [u8; 32],
    torn: Option<[u8; 32]>,
}

impl Frames {
    fn of(scan: &Scan, torn: Option<&[u8]>) -> Frames {
        let torn = torn.map(|bytes| c600_digest::sha256(&bytes[scan.end as usize..]));
        Frames { end: scan.end, digest: c600_digest::sha256(&scan.sums.concat()), torn }
    }
}

fn not_fresh() -> Error {
    Error::new(code::PERSISTENCE_FORMAT, "the session did not open a fresh epoch")
}

fn changed() -> Error {
    Error::new(code::PERSISTENCE_FORMAT, "the journal changed while it was being opened")
}

fn torn_tail() -> Error {
    Error::new(c600_command::code::READ_ONLY_RECOVERY, "torn journal tail")
}

/// Reads the journal once and writes nothing: what it holds, its frames, and its bytes when nothing but its end is
/// torn. A journal without a session's start is refused.
fn read_once(disk: Box<dyn Disk>) -> Result<(Held, Frames, Option<Vec<u8>>), Error> {
    let mut opened = journal::Store::read_journal(disk).map_err(open_io)?;
    if let Some(record) = opened.scan.payloads.first().and_then(|bytes| json::parse(bytes).ok()) {
        if record.get("record").and_then(Value::as_str) == Some(SESSION)
            && record.get("format").and_then(Value::as_str) != Some(FORMAT)
        {
            return Err(Error::new(code::PERSISTENCE_FORMAT, "unsupported command session format"));
        }
    }
    let frames = Frames::of(&opened.scan, opened.torn.as_deref());
    let held = load(&mut opened.store, opened.scan)?;
    if held.genesis.is_none() {
        return Err(Error::new(code::UNKNOWN_SESSION, "no session start"));
    }
    let torn = opened.torn.filter(|_| held.damaged.is_none());
    Ok((held, frames, torn))
}

/// Reads what the journal holds: the session record first, then epochs and actions. The start state's object must be
/// on the disk and match its name. A record that does not read, a record object that does not read, a second session
/// record or a damaged frame ends the history there.
fn load(store: &mut journal::Store, scan: Scan) -> Result<Held, Error> {
    let damaged = scan.damaged();
    let mut records = scan.payloads.into_iter().zip(scan.sums);
    let mut held = Held::default();
    let Some((first, sum)) = records.next() else {
        return match damaged {
            None => Ok(held),
            Some(at) => Err(Error::new(code::PERSISTENCE_FORMAT, format!("the journal is damaged at byte {at}"))),
        };
    };
    let Some(Record::Session { session, identity, epoch, start, orbits, profile }) = read_record(&first) else {
        return Err(Error::new(code::UNKNOWN_SESSION, "the disk holds no command-layer session"));
    };
    held.prefix.frame(first.len(), &sum);
    let bytes = store.get_object(&start).map_err(io)?;
    let labels = bytes.filter(|bytes| sha256_hex(bytes) == start).and_then(|bytes| object_labels(&bytes));
    let Some(labels) = labels else {
        return Err(Error::new(code::PERSISTENCE_FORMAT, "the start state's object is missing or damaged"));
    };
    held.genesis = Some(Arc::new(Genesis { session, identity, epoch, labels, digest: start, orbits, profile }));
    held.whole = held.prefix.end;
    for (index, (payload, sum)) in records.enumerate() {
        held.prefix.frame(payload.len(), &sum);
        let read = match read_timed(&payload, &mut held.timer.elapsed) {
            Some(Record::Epoch(epoch)) => {
                Arc::make_mut(&mut held.epochs).push(epoch);
                true
            }
            Some(Record::Action(transaction)) => match read_action(store, transaction)? {
                Some(transaction) => {
                    held.transactions.push(transaction);
                    held.digests.push(c600_digest::hex(&sum));
                    true
                }
                None => false,
            },
            Some(Record::Workspace { id, kind, mut value }) => {
                read_object(store, &mut value)? && crate::recorder::keep(&mut held.kept, &id, &kind, &value)
            }
            _ => false,
        };
        if !read {
            let why = newer(&payload);
            held.newer = why.is_some();
            let detail = match why {
                Some(why) => format!("journal record {}: {why}", index + 2),
                None => format!("journal record {} does not read", index + 2),
            };
            held.damaged = Some(Error::new(c600_command::code::READ_ONLY_RECOVERY, detail));
            return Ok(held);
        }
        held.whole = held.prefix.end;
    }
    if let Some(at) = damaged {
        let detail = format!("the journal is damaged at byte {at}");
        held.damaged = Some(Error::new(c600_command::code::READ_ONLY_RECOVERY, detail));
    }
    Ok(held)
}

impl JournalStore {
    /// Read the recoverable prefix under the disk lock. In particular, do not settle a torn
    /// append, start an epoch or repair anything while inspecting a refused session.
    pub fn inspect(disk: Box<dyn Disk>) -> Result<History, Error> {
        let (mut held, _, torn) = read_once(disk)?;
        if torn.is_some() {
            held.damaged = Some(torn_tail());
        }
        let shared = held.shared().ok_or_else(|| Error::new(code::UNKNOWN_SESSION, "no session start"))?;
        Ok(copied(&shared, held.damaged))
    }

    /// A store for a new session on an empty disk; [`c600_command::CommandLayer::new`] writes the session's start
    /// through [`Store::begin`]. A disk that holds a whole or a damaged frame is refused before anything is written;
    /// the torn remnant of a first record whose append did not finish is cut off (as M6's `Session::create`). A disk
    /// whose session lock another opener holds is refused first, with `KN4:busy.session_locked` (draft, KN4.1).
    pub fn create(disk: Box<dyn Disk>) -> Result<JournalStore, Error> {
        let source = disk.backup_files();
        let mut opened = journal::Store::read_journal(disk).map_err(open_io)?;
        if !opened.scan.payloads.is_empty() || opened.scan.damaged().is_some() {
            return Err(Error::new(code::PERSISTENCE_FORMAT, "the disk already holds a journal"));
        }
        opened.settle().map_err(io)?;
        let (held, synced, notes) = (Held::default(), BTreeSet::new(), notes::End::Whole);
        let inner = Inner { opening: None, journal: opened.store, source, held, unsettled: false, synced, notes };
        Ok(JournalStore(Arc::new(Mutex::new(inner)), None))
    }

    /// The store for the new session in a folder that is being made: its journal is made here, so there is nothing to
    /// read, settle or cut. A journal that is there already is refused and stays as it is. The notes are held in memory:
    /// the maker puts them into the folder, or leaves them out ([`JournalStore::held_notes`]).
    pub fn fresh(fresh: &Fresh) -> Result<JournalStore, Error> {
        fresh.journal().map_err(io)?;
        let disk = SessionDisk::lock_disk(fresh.disk())?;
        let journal = journal::Store::fresh(Box::new(disk));
        let (held, synced, notes) = (Held::default(), BTreeSet::new(), notes::End::Held(Vec::new()));
        let inner = Inner { opening: None, journal, source: None, held, unsettled: false, synced, notes };
        Ok(JournalStore(Arc::new(Mutex::new(inner)), None))
    }

    /// The store of the session a disk holds, for [`c600_command::CommandLayer::open`]. The journal is settled first: a
    /// torn final frame is cut off and what was written is synced (as M6's `Session::open`). An empty journal opens, and
    /// its history is refused with `KN4:input.unknown_session`. A session whose lock another opener holds is refused
    /// with `KN4:busy.session_locked` (draft) before its journal is read (KN4.1).
    pub fn open(disk: Box<dyn Disk>) -> Result<JournalStore, Error> {
        Self::open_inner(disk, true)
    }

    fn open_inner(disk: Box<dyn Disk>, sweep: bool) -> Result<JournalStore, Error> {
        let source = disk.backup_files();
        let opened = journal::Store::open(disk).map_err(open_io)?;
        let mut store = opened.store;
        let held = load(&mut store, opened.scan)?;
        if sweep && held.damaged.is_none() {
            if let Some(root) = source.as_ref().and_then(|s| s.root()) {
                crate::place::sweep_solve_temps(root);
            }
        }
        Ok(Self::holding(store, source, held))
    }

    fn holding(journal: journal::Store, source: Option<crate::disk::BackupFiles>, held: Held) -> JournalStore {
        let (synced, notes) = (BTreeSet::new(), notes::End::Open);
        let inner = Inner { opening: None, journal, source, held, unsettled: false, synced, notes };
        JournalStore(Arc::new(Mutex::new(inner)), None)
    }

    /// Bind rollback to the very disk this store opened. No caller can
    /// supply another session's disk when requesting the opening undo.
    /// An opening that was prepared from a [`Reading`] goes on from that and reads no journal.
    pub fn open_pending(opening: PendingOpen) -> Result<Self, Error> {
        let disk = opening.disk.clone();
        let read = opening.read.lock().unwrap_or_else(PoisonError::into_inner).take();
        let mut store = match read {
            Some(held) => {
                let end = opening.frames.as_ref().map_or(0, |frames| frames.end);
                let journal = journal::Store::at(Box::new(opening.clone()), end);
                Self::holding(journal, opening.backup_files(), held)
            }
            // What an interrupted write left is swept after the opening is taken over, not before.
            None => Self::open_inner(Box::new(opening.clone()), false)?,
        };
        store.inner().opening = Some(opening);
        store.1 = Some(disk);
        Ok(store)
    }

    /// The session's recorder (PS1.30, PS1.44; LP4-9 draft): recordings and playback states as workspace records in
    /// this journal, outside its action order ([`crate::recorder`]). It shares this store's journal, lock and fates, so
    /// the host takes it before the layer takes the store, or from [`c600_command::CommandLayer::store`], and installs
    /// it with [`c600_command::CommandLayer::set_recorder`].
    pub fn recorder(&self) -> crate::recorder::JournalRecorder {
        crate::recorder::JournalRecorder(Arc::clone(&self.0))
    }

    /// A reader of this store's history that writes nothing (LP4-14 draft): the document service converts the
    /// session's move history into a log with it ([`crate::documents`]). Like [`JournalStore::recorder`], the host takes
    /// it before the layer takes the store.
    pub fn history_reader(&self) -> HistoryReader {
        HistoryReader(Arc::clone(&self.0))
    }

    /// Write a host opening undo under the same lock as the active store.
    /// Keep the existing rollback frames for crash recovery. A live failure
    /// rolls the whole gesture back to its original durable byte boundary.
    pub fn undo_opening(&mut self, steps: &[Transaction]) -> Fate {
        let Some(mut disk) = self.1.clone() else {
            return Fate::RolledBack(Error::new(code::PERSISTENCE_FORMAT, "no locked opening to undo"));
        };
        let mut inner = self.inner();
        inner.settle();
        if inner.unsettled {
            return Fate::Unknown;
        }
        let bytes = match disk.read(journal::JOURNAL) {
            Ok(Some(bytes)) => bytes,
            read => {
                let why = read.err().map_or_else(|| "the journal is gone".to_owned(), |e| e.to_string());
                let why = format!("could not read the opening undo boundary: {why}");
                return Fate::RolledBack(Error::new(code::DISK_FULL, why));
            }
        };
        let len = bytes.len() as u64;
        drop(bytes);
        let start = inner.held.transactions.len();
        for step in steps {
            let result = inner.act(step);
            if result != Fate::Durable {
                if inner.held.transactions.len() == start && matches!(result, Fate::RolledBack(_)) {
                    return result;
                }
                inner.unsettled = true;
                if disk.truncate(journal::JOURNAL, len).and_then(|()| disk.sync(journal::JOURNAL)).is_err() {
                    return Fate::Unknown;
                }
                inner.settle();
                if inner.unsettled || inner.held.transactions.len() != start {
                    return Fate::Unknown;
                }
                let mut why = "the opening undo was rolled back".to_owned();
                if let Fate::RolledBack(error) = result {
                    why = format!("{why}: {}", error.detail);
                }
                return Fate::RolledBack(Error::new(code::DISK_FULL, why));
            }
        }
        Fate::Durable
    }

    fn inner(&self) -> MutexGuard<'_, Inner> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Inner {
    /// The files behind the disk: an accepted opening's are where its disk is now ([`SessionDisk::goes_on_in`]).
    fn source(&self) -> Option<crate::disk::BackupFiles> {
        self.opening.as_ref().map_or_else(|| self.source.clone(), Disk::backup_files)
    }

    /// Reads the journal again after a write whose fate was unknown, so that what it holds decides the fate. A read or
    /// a sync that fails leaves the fate unknown.
    fn settle(&mut self) {
        if !self.unsettled {
            return;
        }
        let Ok(scan) = self.journal.reread() else { return };
        if let Ok(mut held) = load(&mut self.journal, scan) {
            held.prefix.notes_revision = self.held.prefix.notes_revision;
            held.prefix.handed = self.held.prefix.handed;
            held.prefix.pending_note = self.held.prefix.pending_note.filter(|&n| n == held.transactions.len() as u64);
            // The time that runs is not in the journal, so it goes over, unless a stop is what landed.
            let stopped = held.transactions.last().is_some_and(|action| action.row == c600_command::layer::timer::STOP);
            held.timer = std::mem::take(&mut self.held.timer).read_again(held.timer.elapsed, stopped);
            self.held = held;
            self.unsettled = false;
        }
    }

    /// Appends one action, and holds it once it is durable.
    fn act(&mut self, action: &Transaction) -> Fate {
        let (mut record, objects) = match action_record(action) {
            Ok(written) => written,
            Err(error) => return Fate::RolledBack(error),
        };
        if let (Some(pulse), Value::Object(fields)) = (self.held.timer.pulse.upgrade(), &mut record) {
            fields.insert("elapsed".into(), Value::Int(pulse.sample(false).0 as i64));
        }
        let fate = self.append(&record, &objects);
        if matches!(fate, Fate::Durable | Fate::Unknown) {
            self.held.prefix.pending_note = Some(action.order);
        }
        if fate == Fate::Durable {
            self.held.timer.elapsed = record.get("elapsed").and_then(nat).unwrap_or(0);
            if action.row == c600_command::layer::timer::STOP {
                self.held.timer = timer::Timer::default();
            }
            self.held.transactions.push(action.clone());
            self.held.digests.push(sha256_hex(record.canonical().as_bytes()));
        }
        fate
    }

    /// Makes each object the record cites durable, then appends the record as one frame and syncs it. The frame is the
    /// commit point: a failed object write leaves the journal as it was, and an object that no frame cites is harmless.
    /// An object this store has not written or synced yet is written and synced, or, when the disk holds it with the
    /// same bytes, synced, since an earlier write may have reached the disk without its sync. An object the disk cannot
    /// read is not written over, and the action is rolled back.
    fn append(&mut self, record: &Value, objects: &[(String, Vec<u8>)]) -> Fate {
        self.settle();
        if self.unsettled {
            return Fate::Unknown;
        }
        if let Some(error) = &self.held.damaged {
            return Fate::RolledBack(error.clone());
        }
        let bytes = match checked(record) {
            Ok(bytes) => bytes,
            Err(error) => return Fate::RolledBack(error),
        };
        if let Err(error) = self.put(objects) {
            return Fate::RolledBack(error);
        }
        match self.journal.append(&bytes) {
            Ok(()) => {
                self.held.prefix.include(&bytes);
                Fate::Durable
            }
            Err(Written::RolledBack(why)) => {
                Fate::RolledBack(Error::new(code::DISK_FULL, format!("the record was not written: {why}")))
            }
            Err(Written::Unknown) => {
                self.unsettled = true;
                Fate::Unknown
            }
        }
    }

    /// Makes `objects` durable, as [`Inner::append`] says.
    fn put(&mut self, objects: &[(String, Vec<u8>)]) -> Result<(), Error> {
        for (name, object) in objects {
            if self.synced.contains(name) {
                continue;
            }
            let written = match self.journal.get_object(name) {
                Ok(Some(stored)) if stored == *object => self.journal.sync_object(name),
                Ok(_) => self.journal.put_object(name, object),
                Err(why) => Err(why),
            };
            written.map_err(|why| Error::new(code::DISK_FULL, format!("the object {name} was not written: {why}")))?;
            self.synced.insert(name.clone());
        }
        Ok(())
    }

    /// Appends a workspace record outside the action order ([`WORKSPACE`]): `value` under `id` and `kind`, as a record
    /// object that the frame cites when `object` is set, inline otherwise. It takes no action number. An object is
    /// charged to FP.9's record rows and must read back as itself, as an action's record value; a frame over its draft
    /// bound is refused. A value that would not read back as its kind under `id`, and a journal that holds no session,
    /// are refused before anything is written.
    pub(crate) fn keep(&mut self, id: &str, kind: &str, value: &Value, object: bool) -> Fate {
        if self.held.genesis.is_none() {
            return Fate::RolledBack(Error::new(code::UNKNOWN_SESSION, "the journal holds no session"));
        }
        if !crate::recorder::keep(&mut Recorded::default(), id, kind, value) {
            return Fate::RolledBack(Error::new(code::NONCANONICAL_VALUE, "the workspace record does not read back"));
        }
        let (cited, objects) = match object {
            false => (value.clone(), Vec::new()),
            true => {
                let bytes = value.canonical().into_bytes();
                if let Err(error) = charged(&bytes) {
                    return Fate::RolledBack(error);
                }
                if json::parse(&bytes).ok().as_ref() != Some(value) {
                    return Fate::RolledBack(Error::new(code::NONCANONICAL_VALUE, "the value does not read back"));
                }
                let name = sha256_hex(&bytes);
                (json::object([(OBJECT, text(&name))]), vec![(name, bytes)])
            }
        };
        let record =
            json::object([("record", text(WORKSPACE)), ("id", text(id)), ("kind", text(kind)), ("value", cited)]);
        let fate = self.append(&record, &objects);
        if fate == Fate::Durable {
            crate::recorder::keep(&mut self.held.kept, id, kind, value);
        }
        fate
    }

    /// The recordings and playback states the journal holds, read again first after a write whose fate was unknown.
    pub(crate) fn kept(&mut self) -> Result<Recorded, Error> {
        self.settle();
        if self.unsettled {
            return Err(Error::new(code::DISK_FULL, "the session storage could not be read again"));
        }
        if self.held.genesis.is_none() {
            return Err(Error::new(code::UNKNOWN_SESSION, "the journal holds no session"));
        }
        Ok(self.held.kept.clone())
    }
}

impl Store for JournalStore {
    fn opening_pending(&self) -> bool {
        self.inner().opening.as_ref().is_some_and(|o| o.pending().is_some())
    }

    fn watch_timer(&self, pulse: std::sync::Weak<c600_command::layer::timer::Pulse>) {
        self.watch(pulse);
    }

    fn timer_seconds(&self, key: &str) -> u64 {
        self.inner().seconds(key)
    }

    fn transact(&mut self, transaction: &Transaction) -> Fate {
        let mut inner = self.inner();
        if inner.held.genesis.is_none() {
            return Fate::RolledBack(Error::new(code::UNKNOWN_SESSION, "the journal holds no session"));
        }
        inner.act(transaction)
    }

    /// Whether the journal holds the action, read again first when an append's fate was unknown; `None` while that
    /// reread fails.
    fn durable(&self, event: &str) -> Option<bool> {
        let mut inner = self.inner();
        inner.settle();
        (!inner.unsettled).then(|| inner.held.transactions.iter().any(|t| t.event == event))
    }

    fn begin(&mut self, genesis: &Genesis) -> Fate {
        let mut inner = self.inner();
        inner.settle();
        if inner.held.genesis.is_some() {
            return Fate::RolledBack(Error::new(c600_command::code::SESSION_EXISTS, "the journal holds a session"));
        }
        let bytes = object_bytes(&genesis.labels);
        if sha256_hex(&bytes) != genesis.digest {
            return Fate::RolledBack(Error::new(code::PERSISTENCE_FORMAT, "the start state does not match its digest"));
        }
        let fate = inner.append(&session_record(genesis), &[(genesis.digest.clone(), bytes)]);
        if fate == Fate::Durable {
            inner.held.genesis = Some(Arc::new(genesis.clone()));
        }
        fate
    }

    /// The state of a mark, as an object that no frame cites: the journal leads to the state without it.
    fn keep_state(&mut self, digest: &str, labels: &[i32]) -> Result<(), Error> {
        self.inner().put(&[(digest.to_owned(), object_bytes(labels))])
    }

    fn kept_state(&self, digest: &str) -> Option<Vec<i32>> {
        object_labels(&self.inner().journal.get_object(digest).ok()??)
    }

    fn begin_epoch(&mut self, epoch: u64) -> Fate {
        let mut inner = self.inner();
        let fate = inner.append(&json::object([("record", text(EPOCH)), ("epoch", Value::Int(epoch as i64))]), &[]);
        if fate == Fate::Durable {
            Arc::make_mut(&mut inner.held.epochs).push(epoch);
        }
        fate
    }

    fn note(&mut self, note: &Note) -> bool {
        let mut inner = self.inner();
        inner.held.prefix.notes_revision += 1;
        if inner.held.prefix.pending_note == Some(note.order) {
            inner.held.prefix.pending_note = None;
        }
        inner.note(note)
    }

    fn no_note(&mut self, order: u64) {
        self.inner().held.prefix.pending_note.take_if(|pending| *pending == order);
    }

    fn notes(&mut self) -> BTreeMap<u64, Note> {
        self.inner().notes()
    }

    fn hand_out(&mut self, lines: &[u8], anew: bool) -> bool {
        let mut inner = self.inner();
        // Replacement as well as append changes the evidence beside this prefix.
        inner.held.prefix.notes_revision += 1;
        let written = inner.hand_out(lines, anew);
        let (replaced, appended) = &mut inner.held.prefix.handed;
        if written && !anew {
            *appended += lines.len() as u64;
        } else {
            *replaced += 1;
        }
        written
    }

    fn handed_out(&mut self, limit: usize) -> Vec<u8> {
        self.inner().handed_out(limit)
    }
}

/// [`JournalStore::history_reader`]'s reader: the store's [`Reopen::history`] on the same journal, and nothing else.
pub struct HistoryReader(Arc<Mutex<Inner>>);

/// A settled opening and its exact journal, note and handed-out evidence generation.
/// No files are opened while taking this token. It cannot keep a session locked.
#[derive(Clone)]
pub struct Basis {
    opening: std::sync::Weak<Mutex<Inner>>,
    prefix: Prefix,
    digest: [u8; 32],
}
impl Basis {
    /// Names the bytes and the evidence, for this opening alone.
    pub(crate) fn name(&self) -> String {
        format!("{}:{}:{}", self.prefix.end, c600_digest::hex(&self.digest), self.prefix.notes_revision)
    }
    pub(crate) fn matches(&self, reader: &HistoryReader, prefix: &Prefix) -> bool {
        self.opening.ptr_eq(&Arc::downgrade(&reader.0))
            && prefix.pending_note.is_none()
            && (self.prefix.end, self.prefix.notes_revision) == (prefix.end, prefix.notes_revision)
            && self.digest == prefix.digests.clone().finish()
    }
}
impl HistoryReader {
    pub fn basis(&self) -> Result<Basis, Error> {
        let prefix = self.prefix()?;
        if prefix.pending_note.is_some() {
            return Err(Error::new(c600_command::code::LANE_FULL, "action note pending"));
        }
        Ok(Basis { opening: Arc::downgrade(&self.0), digest: prefix.digests.clone().finish(), prefix })
    }

    /// What `basis` was taken of, and how many bytes of handed-out words were appended since. The opening only adds to its
    /// journal and its notes, so the prefix is there still, whatever became of a later append. `None` in another opening,
    /// and when the handed-out words of that moment were replaced since.
    pub(crate) fn since(&self, basis: &Basis) -> Option<(Prefix, u64)> {
        let now = self.0.lock().unwrap_or_else(PoisonError::into_inner).held.prefix.handed;
        let (replaced, appended) = basis.prefix.handed;
        (basis.opening.ptr_eq(&Arc::downgrade(&self.0)) && now.0 == replaced)
            .then(|| (basis.prefix.clone(), now.1 - appended))
    }

    pub(crate) fn recovery_folder(&self) -> Result<std::path::PathBuf, Error> {
        let inner = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if inner.opening.as_ref().is_some_and(|p| p.pending().is_some())
            || inner.held.genesis.as_ref().is_none_or(|g| g.profile != Profile::Solving)
        {
            return Err(Error::new(code::PERSISTENCE_FORMAT, "recovery needs an accepted solve"));
        }
        inner
            .source()
            .and_then(|s| s.root().map(std::path::Path::to_owned))
            .ok_or_else(|| Error::new(code::PERSISTENCE_FORMAT, "no private recovery folder"))
    }

    pub(crate) fn source(&self) -> Result<crate::disk::BackupFiles, Error> {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .source()
            .ok_or_else(|| Error::new(code::PERSISTENCE_FORMAT, "disk has no backup reader"))
    }

    /// Never settle an uncertain append here. That can entail re-reading the entire journal
    /// under the lock. A caller can retry once the normal outcome lookup has settled it.
    pub(crate) fn prefix(&self) -> Result<Prefix, Error> {
        let inner = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if inner.unsettled {
            return Err(Error::new(c600_command::code::COMMIT_FATE, "unsettled journal append"));
        }
        if let Some(error) = &inner.held.damaged {
            return Err(error.clone());
        }
        if inner.held.genesis.is_none() || matches!(inner.notes, notes::End::Held(_)) {
            return Err(Error::new(code::PERSISTENCE_FORMAT, "session creation is not finished"));
        }
        Ok(inner.held.prefix.clone())
    }

    /// The genesis, the epochs and every durable transaction in order, as a reopen reads them.
    pub fn history(&self) -> Result<History, Error> {
        history(self.0.lock().unwrap_or_else(PoisonError::into_inner))
    }

    /// The history as it stands now, for a reader on another thread: handles and a length, however long the session is
    /// ([`c600_command::actions`]). What the session does afterwards is not in it, and nothing waits for the reader. An
    /// action whose fate is not known is not in it either: to settle that would read the whole journal here.
    pub fn shared(&self) -> Result<SharedHistory, Error> {
        let inner = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(error) = &inner.held.damaged {
            return Err(error.clone());
        }
        inner.held.shared().ok_or_else(no_session)
    }

    /// Walks durable transactions in place under the store lock so a caller copies only the fields it needs.
    pub fn read_transactions<T>(&self, f: impl FnOnce(&Actions) -> T) -> Result<T, Error> {
        let mut inner = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        inner.settle();
        if inner.held.genesis.is_none() {
            return Err(Error::new(code::UNKNOWN_SESSION, "the journal holds no session"));
        }
        Ok(f(&inner.held.transactions))
    }

    /// The notes that fit the journal, by the order of their actions.
    pub(crate) fn notes(&self) -> BTreeMap<u64, Note> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner).notes()
    }
}

impl Reopen for JournalStore {
    fn history(&mut self) -> Result<History, Error> {
        history(self.inner())
    }
}

fn no_session() -> Error {
    Error::new(code::UNKNOWN_SESSION, "the journal holds no session")
}

/// The store is let go before anything is copied.
fn history(mut inner: MutexGuard<'_, Inner>) -> Result<History, Error> {
    inner.settle();
    let (shared, damaged) = (inner.held.shared().ok_or_else(no_session)?, inner.held.damaged.clone());
    drop(inner);
    Ok(copied(&shared, damaged))
}

/// A history of its own for a caller who takes it apart.
fn copied(shared: &SharedHistory, damaged: Option<Error>) -> History {
    History {
        genesis: Genesis::clone(&shared.genesis),
        epochs: shared.epochs.to_vec(),
        transactions: shared.actions.iter().cloned().collect(),
        damaged,
    }
}

/// Read-only filesystem view for fixtures and session inspection: opens no lock file and refuses every write.
struct ReadOnlyFsDisk {
    root: PathBuf,
}

impl Disk for ReadOnlyFsDisk {
    fn lock(&mut self) -> io::Result<()> {
        Ok(())
    }
    fn read(&mut self, name: &str) -> io::Result<Option<Vec<u8>>> {
        let path = name.split('/').fold(self.root.clone(), |path, part| path.join(part));
        match std::fs::read(path) {
            Ok(bytes) => Ok(Some(bytes)),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e),
        }
    }
    fn read_start(&mut self, name: &str, limit: usize) -> io::Result<Option<Vec<u8>>> {
        crate::disk::file_start(&name.split('/').fold(self.root.clone(), |path, part| path.join(part)), limit)
    }
    fn append(&mut self, _name: &str, _bytes: &[u8]) -> io::Result<()> {
        Err(io::Error::new(io::ErrorKind::PermissionDenied, "read-only session disk"))
    }
    fn create(&mut self, _name: &str, _bytes: &[u8]) -> io::Result<()> {
        Err(io::Error::new(io::ErrorKind::PermissionDenied, "read-only session disk"))
    }
    fn truncate(&mut self, _name: &str, _len: u64) -> io::Result<()> {
        Err(io::Error::new(io::ErrorKind::PermissionDenied, "read-only session disk"))
    }
    fn sync(&mut self, _name: &str) -> io::Result<()> {
        Err(io::Error::new(io::ErrorKind::PermissionDenied, "read-only session disk"))
    }
}

/// Refuses a folder whose entries are not a session's.
fn entries(folder: &Path) -> Result<(), Error> {
    for (name, dir) in [("objects", true), (journal::JOURNAL, false), (crate::disk::LOCK, false)] {
        let ty = match folder.join(name).symlink_metadata() {
            // `Disk::lock` decides.
            Err(e) if e.kind() == io::ErrorKind::NotFound && name == crate::disk::LOCK => continue,
            found => found.map_err(|e| open_io(io::Error::new(e.kind(), format!("`{name}`: {e}"))))?.file_type(),
        };
        if !(if dir { ty.is_dir() } else { ty.is_file() }) {
            return Err(Error::new(code::PERSISTENCE_FORMAT, format!("invalid session entry: {name}")));
        }
    }
    Ok(())
}

/// A single lock shared by the active store and its lifecycle owner. A suspended solve
/// retains the lock, but no layer, job, permission, preview or secret.
#[derive(Clone)]
pub struct SessionDisk(Arc<Mutex<Box<dyn Disk>>>);

impl SessionDisk {
    pub fn lock_disk(mut disk: Box<dyn Disk>) -> Result<Self, Error> {
        disk.lock().map_err(open_io)?;
        Ok(Self(Arc::new(Mutex::new(disk))))
    }

    /// The solve that is in `folder`, under its lock: a resume never creates anything, nor opens an unfinished
    /// creation. A missing lock file next to a journal is refused as `SESSION_LOCKED` by `FsDisk::lock`.
    pub fn existing(folder: &Path) -> Result<Self, Error> {
        Self::existing_with(folder, crate::admission::SOLVE)
    }

    /// The session that is in `folder`, if `rules` admit it there: they are asked before the lock and under it. The
    /// journal is written in place, so it has one name only.
    pub fn existing_with(folder: &Path, rules: crate::Rules) -> Result<Self, Error> {
        if !folder.is_absolute() {
            return Err(Error::new(code::PERSISTENCE_FORMAT, "use an absolute session folder"));
        }
        let folder = crate::fresh::resolved(folder).map_err(open_io)?;
        let look = || {
            (rules.admit)(&folder)?;
            entries(&folder)?;
            std::fs::File::open(folder.join(journal::JOURNAL))
                .and_then(|file| (rules.single)(&file))
                .map_err(|e| Error::new(code::PERSISTENCE_FORMAT, format!("the journal: {e}")))
        };
        look()?;
        crate::fresh::step(crate::fresh::Step::Open, &folder).map_err(open_io)?;
        let mut disk = crate::disk::FsDisk::existing_with(&folder, rules.single);
        disk.lock().map_err(open_io)?;
        // What came between the first look and the lock was not seen yet.
        if let Err(e) = look() {
            disk.release();
            return Err(e);
        }
        Ok(Self(Arc::new(Mutex::new(Box::new(disk)))))
    }

    /// Read-only view of a solve's folder (fixtures and inspection): opens no lock file and writes nothing.
    pub fn read_only(folder: &Path) -> Result<Self, Error> {
        crate::admission::solve(folder)?;
        entries(folder)?;
        Ok(Self::view(folder.to_path_buf()))
    }

    pub(crate) fn view(root: PathBuf) -> Self {
        Self(Arc::new(Mutex::new(Box::new(ReadOnlyFsDisk { root }))))
    }
    fn disk(&self) -> MutexGuard<'_, Box<dyn Disk>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Lets this disk and every clone of it read and write `place` from now on, with its lock: a session that was read
    /// while it was built goes on in the place where it was published. That both hold the same bytes is the caller's to
    /// know ([`crate::fresh::Built::open`]).
    pub fn goes_on_in(&self, place: SessionDisk) {
        let place = std::mem::replace(&mut *place.disk(), Box::new(ReadOnlyFsDisk { root: PathBuf::new() }));
        *self.disk() = place;
    }

    pub fn inspect(&self) -> Result<History, Error> {
        JournalStore::inspect(Box::new(self.clone()))
    }

    /// Reads the journal once under this disk's lock and writes nothing. A torn end is damage, as [`SessionDisk::inspect`]
    /// says, unless `torn` allows it: then [`Reading::torn`] has the journal's bytes as they are before any cut.
    pub fn read_once(&self, torn: bool) -> Result<Reading, Error> {
        let (mut held, frames, bytes) = read_once(Box::new(self.clone()))?;
        if !torn && bytes.is_some() {
            held.damaged = Some(torn_tail());
        }
        Ok(Reading { disk: self.clone(), held, frames, torn: bytes })
    }

    /// The layer's normal open records a new epoch. Stage exactly that frame until
    /// the host also accepts the replay, menu, document inventory and head.
    pub fn prepare(&self) -> PendingOpen {
        PendingOpen::of(self.clone(), false, None, None)
    }
}

/// A journal that was read once under its lock ([`SessionDisk::read_once`]): what a host looks at before it replays the
/// solve, and what the store then goes on from ([`Reading::prepare`]), so that nothing is read, checked and parsed twice.
pub struct Reading {
    disk: SessionDisk,
    held: Held,
    frames: Frames,
    torn: Option<Vec<u8>>,
}

impl Reading {
    pub fn genesis(&self) -> &Genesis {
        self.held.genesis.as_ref().expect("a journal without a start is refused when it is read")
    }

    pub fn transactions(&self) -> &Actions {
        &self.held.transactions
    }

    /// Where the history stops early.
    pub fn damaged(&self) -> Option<&Error> {
        self.held.damaged.as_ref()
    }

    /// Whether the history stops early only because a newer version of the program wrote on: nothing is lost, and that
    /// version opens the solve.
    pub fn newer(&self) -> bool {
        self.held.newer
    }

    /// The journal's bytes before any cut, when its end is torn and the reading allowed that.
    pub fn torn(&self) -> Option<&[u8]> {
        self.torn.as_deref()
    }

    /// The opening that replays what was read, as [`SessionDisk::prepare`] stages it, with the cut of a torn end until
    /// [`PendingOpen::accept`]. That refuses once the journal is not the one that was read.
    pub fn prepare(self) -> PendingOpen {
        PendingOpen::of(self.disk, self.torn.is_some(), Some(self.held), Some(self.frames))
    }
}

thread_local! {
    static JOURNAL_FAULT: std::cell::Cell<(usize, bool)> = const { std::cell::Cell::new((0, false)) };
}

/// Test hook for the real locked disk. Fail sync after the Nth journal append on
/// this thread, optionally failing the rollback truncate too. Zero disarms it.
#[doc(hidden)]
pub fn fail_journal_sync(append: usize, rollback: bool) {
    JOURNAL_FAULT.set((append, rollback));
}

impl Disk for SessionDisk {
    fn backup_files(&self) -> Option<crate::disk::BackupFiles> {
        self.disk().backup_files()
    }
    fn lock(&mut self) -> io::Result<()> {
        Ok(())
    }
    fn mark(&mut self, name: &str) -> io::Result<Option<crate::disk::Mark>> {
        self.disk().mark(name)
    }
    fn read(&mut self, name: &str) -> io::Result<Option<Vec<u8>>> {
        self.disk().read(name)
    }
    fn read_start(&mut self, name: &str, limit: usize) -> io::Result<Option<Vec<u8>>> {
        self.disk().read_start(name, limit)
    }
    fn append(&mut self, name: &str, bytes: &[u8]) -> io::Result<()> {
        self.disk().append(name, bytes)?;
        let (n, rollback) = JOURNAL_FAULT.get();
        if name == journal::JOURNAL && n > 0 {
            JOURNAL_FAULT.set((if n == 1 { usize::MAX } else { n - 1 }, rollback));
        }
        Ok(())
    }
    fn create(&mut self, name: &str, bytes: &[u8]) -> io::Result<()> {
        self.disk().create(name, bytes)
    }
    fn truncate(&mut self, name: &str, len: u64) -> io::Result<()> {
        if name == journal::JOURNAL && JOURNAL_FAULT.get() == (0, true) {
            JOURNAL_FAULT.set((0, false));
            return Err(io::Error::other("injected rollback truncate failure"));
        }
        self.disk().truncate(name, len)
    }
    fn sync(&mut self, name: &str) -> io::Result<()> {
        let (n, rollback) = JOURNAL_FAULT.get();
        if name == journal::JOURNAL && n == usize::MAX {
            JOURNAL_FAULT.set((0, rollback));
            return Err(io::Error::other("injected journal sync failure"));
        }
        self.disk().sync(name)
    }
}

/// Before acceptance the only permitted write is the opening epoch (and, when `allow_torn` is set,
/// staging the cut of a torn final append). Dropping an unaccepted opening discards it without touching
/// the disk. After acceptance this is the locked disk itself.
#[derive(Clone)]
pub struct PendingOpen {
    disk: SessionDisk,
    pending: Arc<Mutex<Option<Vec<u8>>>>,
    allow_torn: bool,
    /// What a [`Reading`] found, until the store takes it.
    read: Arc<Mutex<Option<Held>>>,
    /// The journal that was read, when this opening goes on from a [`Reading`].
    frames: Option<Frames>,
    /// The last whole look at it ([`PendingOpen::look`]), until the first write.
    looked: Arc<Mutex<Option<Looked>>>,
}

/// What a worker found when it looked last, so that whoever takes the session over reads nothing that is as long as it.
struct Looked {
    journal: crate::disk::Mark,
    leftovers: Option<crate::place::Leftovers>,
}

impl PendingOpen {
    fn of(disk: SessionDisk, allow_torn: bool, read: Option<Held>, frames: Option<Frames>) -> PendingOpen {
        let pending = Arc::new(Mutex::new(Some(Vec::new())));
        PendingOpen { disk, pending, allow_torn, read: Arc::new(Mutex::new(read)), frames, looked: Arc::default() }
    }

    /// The exact staged epoch suffix. A host can recognise its own extra
    /// acceptance on retry without ignoring any third-party journal edit.
    pub fn epoch_frame(&self) -> Option<Vec<u8>> {
        self.pending().clone()
    }

    fn pending(&self) -> MutexGuard<'_, Option<Vec<u8>>> {
        self.pending.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn looked(&self) -> MutexGuard<'_, Option<Looked>> {
        self.looked.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn root(&self) -> Option<PathBuf> {
        self.disk.backup_files()?.root().map(Path::to_owned)
    }

    /// The last look, for the thread that replayed what was read: the journal must still hold that. From then on
    /// [`PendingOpen::still`] and [`PendingOpen::accept`] tell by its length, its times, which file it is and the session's
    /// lock that nobody wrote to it since, which takes as long for every session. On a disk that cannot tell, and where
    /// another program is in the way, this does nothing, and they read the journal again.
    pub fn look(&self) -> Result<(), Error> {
        let mut disk = self.disk.clone();
        let mut mark = || match disk.mark(journal::JOURNAL) {
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => Err(open_io(e)),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Err(changed()),
            told => Ok(told.ok().flatten()),
        };
        if self.frames.is_none() || self.pending().is_none() {
            return Ok(());
        }
        let Some(first) = mark()? else { return Ok(()) };
        // What is written from now on gets a later time than what the mark has.
        std::thread::sleep(first.grain());
        self.whole()?;
        let leftovers = self.root().map(|root| crate::place::Leftovers::of_solve(&root));
        let journal = mark()?.filter(|journal| *journal == first);
        *self.looked() = journal.map(|journal| Looked { journal, leftovers });
        Ok(())
    }

    /// Whether the journal still is the one that was read. After [`PendingOpen::look`] this reads nothing of it, unless
    /// something touched it since: then what it holds decides, as without that look.
    pub fn still(&self) -> Result<(), Error> {
        match self.untouched()? {
            true => Ok(()),
            false => self.whole().map(drop),
        }
    }

    /// Whether nothing touched the journal since the last look. A session whose lock is gone is refused.
    fn untouched(&self) -> Result<bool, Error> {
        let looked = self.looked();
        let Some(looked) = looked.as_ref() else { return Ok(false) };
        match self.disk.clone().mark(journal::JOURNAL) {
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => Err(open_io(e)),
            now => Ok(now.is_ok_and(|now| now.as_ref() == Some(&looked.journal))),
        }
    }

    /// Reads the whole journal, which must be the one that was read before.
    fn whole(&self) -> Result<journal::Opened, Error> {
        let opened = journal::Store::read_journal(Box::new(self.disk.clone())).map_err(open_io)?;
        let damaged = opened.scan.damaged().is_some();
        match &self.frames {
            Some(read) if damaged || *read != Frames::of(&opened.scan, opened.torn.as_deref()) => Err(changed()),
            None if damaged => Err(not_fresh()),
            _ => Ok(opened),
        }
    }

    pub fn accept(self, epoch: u64) -> Result<(), Error> {
        self.accept_with_cut(epoch, &mut false)
    }

    /// A completed truncate must remain observable even if its sync or the
    /// subsequent epoch fails. Staging a replay never sets this flag.
    pub fn accept_with_cut(self, epoch: u64, cut: &mut bool) -> Result<(), Error> {
        *cut = false;
        let mut pending = self.pending();
        let scan = crate::journal::scan(pending.as_ref().ok_or_else(not_fresh)?);
        let [frame] = scan.payloads.as_slice() else { return Err(not_fresh()) };
        if scan.tail != Tail::Clean || !matches!(read_record(frame), Some(Record::Epoch(n)) if n == epoch) {
            return Err(not_fresh());
        }
        // Use the store's own sync and rollback path. The original lock has never been released.
        let mut disk = self.disk.clone();
        let (end, torn) = match &self.frames {
            Some(read) if self.untouched()? => (read.end, read.torn.is_some()),
            _ => self.whole().map(|opened| (opened.scan.end, opened.scan.tail == Tail::Torn))?,
        };
        // What was looked at is written now, so nothing may hold it any more.
        let leftovers = self.looked().take().and_then(|looked| looked.leftovers);
        if torn {
            if !self.allow_torn {
                return Err(torn_tail());
            }
            disk.truncate(journal::JOURNAL, end).map_err(io)?;
            *cut = true;
            disk.sync(journal::JOURNAL).map_err(io)?;
        }
        journal::Store::at(Box::new(disk), end).append(frame).map_err(|fate| match fate {
            Written::RolledBack(why) => {
                Error::new(code::DISK_FULL, format!("the opening epoch was rolled back: {why}"))
            }
            Written::Unknown => Error::new(c600_command::code::COMMIT_FATE, "the opening epoch needs recovery"),
        })?;
        *pending = None;
        let listed = || self.root().map(|root| crate::place::Leftovers::of_solve(&root));
        leftovers.or_else(listed).into_iter().for_each(crate::place::Leftovers::sweep);
        Ok(())
    }
}

impl Disk for PendingOpen {
    fn backup_files(&self) -> Option<crate::disk::BackupFiles> {
        self.disk.backup_files()
    }
    fn lock(&mut self) -> io::Result<()> {
        Ok(())
    }
    fn read(&mut self, name: &str) -> io::Result<Option<Vec<u8>>> {
        self.disk.read(name)
    }
    fn read_start(&mut self, name: &str, limit: usize) -> io::Result<Option<Vec<u8>>> {
        self.disk.read_start(name, limit)
    }
    fn append(&mut self, name: &str, bytes: &[u8]) -> io::Result<()> {
        if let Some(buffer) = self.pending().as_mut() {
            if name != journal::JOURNAL || !buffer.is_empty() {
                return Err(io::Error::other("unexpected write during replay"));
            }
            buffer.extend_from_slice(bytes);
            return Ok(());
        }
        self.disk.append(name, bytes)
    }
    fn create(&mut self, name: &str, bytes: &[u8]) -> io::Result<()> {
        if self.pending().is_some() {
            return Err(io::Error::other("object creation during replay"));
        }
        self.disk.create(name, bytes)
    }
    fn truncate(&mut self, name: &str, len: u64) -> io::Result<()> {
        if self.pending().is_some() {
            if self.allow_torn && name == journal::JOURNAL {
                return Ok(());
            }
            return Err(io::Error::other("incomplete journal during replay"));
        }
        self.disk.truncate(name, len)
    }
    fn sync(&mut self, name: &str) -> io::Result<()> {
        if self.pending().is_some() {
            return Ok(());
        }
        self.disk.sync(name)
    }
}
