//! A private, versioned backup of one settled command journal.
//!
//! Only the append boundary and its running commitment are copied under the live mutex.
//! Immutable objects are named by the decoded digest. The inventory is replaced atomically,
//! so a held handle pins its version. Notes are bounded by the length at capture and filtered
//! by the same action/digest and duplicate rules as the live reader.
//!
//! The first pass plans slices, the second emits them in FP.23 digest order. Readback uses
//! the directory only as evidence, never as authority for an offset or an extraction path.
//! Working storage is O(member + largest parsed record + member index + action metadata).
//! No history clone, whole journal, whole ZIP or collection of decoded objects is needed.
//! Unpack ends at staging. Command replay, accepting a fresh epoch and publishing belong
//! to the caller, which must refuse read-only recovery.

mod documents;
mod evidence;
mod pictures;
use super::inventory;
use crate::disk::BackupFiles;
use crate::place::{self, Input};
use crate::{command_store::Basis, HANDED};
pub use documents::ROLE as DOCUMENTS;
pub use documents::{Snapshot, Tab};
pub(crate) use documents::{FILE as DOCUMENT_FILE, NEWEST as NEWEST_TEXTS};
pub(crate) use pictures::pictures_in;
use pictures::ROLE as PICTURES;
use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, File, OpenOptions};
use std::io::{self, BufRead, BufReader, Read, Seek, SeekFrom, Write};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use c600_command::{
    code, identity_json, unread, Caller, Error, Note, Profile, RecordValue, Recorded, StepHistory as Side, Table,
    Transaction, TransactionKind as Action, DESK_REDO_ROW, DESK_UNDO_ROW, LAYOUT_REDO_ROW, LAYOUT_UNDO_ROW, NOTE_BYTES,
};
use c600_digest::{hex, sha256, sha256_hex};
use c600_kernel::{
    archive::crc32,
    json::{self, Value},
    IdentityBlock, Kernel, Puzzle, SLOTS,
};

use super::codec::{self, canonical, nat_text, sha_of, Json};
use super::codes::{DIGEST, FORMAT, IDENTITY, SIZE, VERSION};
use super::zip;
use crate::command_store::{io as storage, object_name, read_record, record_values, HistoryReader, Prefix, Record};
use crate::documents::{Files, FsFiles, Places};
use crate::{journal, Built, Fresh, NotOpen, NOTES};

/// What the table of contents says that the file is.
pub const KIND: &str = "c600-session-backup";
/// The versions of a backup, which this program writes and reads: one of an earlier build, the usual one, and one of a solve
/// that has a notebook. Whoever reads a backup, here or in the host, takes these and no others, and the writer takes its
/// own from here, so that no backup is made that does not come back.
pub const VERSIONS: [i64; 3] = [1, 2, 3];
/// The member that is the table of contents.
pub const MANIFEST: &str = "manifest.json";
/// The roles of the members that the host looks into, beside [`NOTES`].
pub const JOURNAL: &str = "journal";
pub const INVENTORY: &str = "workspace.json";
pub const DRAFTS: &str = "drafts";
const OBJECT: &str = "object";
const LOG: &str = "saves/session.c600log";

#[cfg(any(debug_assertions, feature = "test-hooks"))]
thread_local! {
    static ON_PENDING_NOTE: std::cell::RefCell<Option<Box<dyn Fn(u64)>>> = const { std::cell::RefCell::new(None) };
}

/// Test hook: invoked on the backup thread whenever capture waits for a pending action note.
#[cfg(any(debug_assertions, feature = "test-hooks"))]
#[doc(hidden)]
pub fn on_pending_note(hook: Option<Box<dyn Fn(u64)>>) {
    ON_PENDING_NOTE.set(hook);
}

fn notify_pending_note(order: u64) {
    #[cfg(any(debug_assertions, feature = "test-hooks"))]
    ON_PENDING_NOTE.with_borrow(|hook| {
        if let Some(hook) = hook {
            hook(order);
        }
    });
    #[cfg(not(any(debug_assertions, feature = "test-hooks")))]
    let _ = order;
}

/// Given is the complete replacement log, including all drafts the caller wants restored.
#[derive(Clone, Copy, Default)]
pub enum Drafts<'a> {
    #[default]
    Folder,
    Given(&'a [u8]),
}
const CHUNK: usize = 4 * 1024 * 1024;
type Result<T> = std::result::Result<T, Error>;

fn bad(detail: impl Into<String>) -> Error {
    Error::new(FORMAT, detail)
}
fn check(ok: bool, why: &str) -> Result<()> {
    if ok {
        Ok(())
    } else {
        Err(bad(why))
    }
}
fn digest(ok: bool, why: &str) -> Result<()> {
    if ok {
        Ok(())
    } else {
        Err(Error::new(DIGEST, why))
    }
}
fn identity(ok: bool, why: &str) -> Result<()> {
    if ok {
        Ok(())
    } else {
        Err(Error::new(IDENTITY, why))
    }
}
fn number(n: u64) -> Json {
    nat_text(n.into())
}
fn count(v: &Json, key: &str) -> Result<u64> {
    let n = v.get(key).ok_or_else(|| bad(format!("missing {key}")))?;
    codec::nat(n).map_err(refusal)?.try_into().map_err(|_| bad(format!("invalid {key}")))
}
fn as_json(value: &Value) -> Json {
    codec::parse(value.canonical().as_bytes()).expect("command JSON")
}
fn refusal(e: super::Refusal) -> Error {
    Error::new(e.code, e.to_string())
}

/// External carrier and staging I/O only. The locked session supplies its own read
/// capability. Its append-only Disk cannot publish or remove external files.
pub trait Stream: Read + Write + Seek {
    fn sync(&self) -> io::Result<()>;
}
impl Stream for File {
    fn sync(&self) -> io::Result<()> {
        self.sync_all()
    }
}
/// A held plain folder. Recheck before giving a file its name.
pub trait Folder: Send {
    fn path(&self) -> &Path;
    fn check(&self) -> io::Result<()>;
    fn naming(&self, publish: &mut dyn FnMut() -> Result<()>) -> Result<()>;
}
pub trait BackupDisk {
    fn single(&self) -> fn(&File) -> io::Result<()>;
    fn hold(&self, path: &Path, empty: bool) -> io::Result<Box<dyn Folder>>;
    fn reserve(&self, path: &Path) -> Result<Box<dyn Folder>>;
    fn open(&self, path: &Path) -> io::Result<Box<dyn Stream>>;
    fn create(&self, path: &Path) -> io::Result<Box<dyn Stream>>;
    fn mkdir(&self, path: &Path) -> io::Result<()>;
    fn remove(&self, path: &Path, directory: bool) -> io::Result<()>;
    fn replace(&self, temporary: &Path, destination: &Path) -> io::Result<()>;
    fn barrier(&self, path: &Path) -> io::Result<()>;
}

/// Use the document service's shared Places table for simultaneous saves.
pub struct Fs(Places, place::Single);
impl Fs {
    /// Pass the host's shared Places and solve Rules::single (including the
    /// Windows by-handle link and reparse check).
    pub fn new(places: Places, single: fn(&File) -> io::Result<()>) -> Self {
        Self(places, single)
    }
}
#[cfg(any(test, feature = "test-hooks"))]
impl Default for Fs {
    fn default() -> Self {
        Self::new(Places::default(), crate::fresh::one_name)
    }
}

struct Held {
    path: PathBuf,
    files: FsFiles,
    name: Option<(String, crate::documents::Place)>,
    _stage: Option<crate::documents::Place>,
    single: place::Single,
}
impl Folder for Held {
    fn path(&self) -> &Path {
        &self.path
    }
    fn naming(&self, publish: &mut dyn FnMut() -> Result<()>) -> Result<()> {
        let (_, held) = self.name.as_ref().ok_or_else(|| bad("no destination reservation"))?;
        held.naming(|| Ok(publish())).map_err(storage)?
    }
    fn check(&self) -> io::Result<()> {
        let Some((name, _)) = &self.name else { return Ok(()) };
        place::outside(&self.path, None)?;
        place::external_file(&self.path.join(name), self.single)?;
        self.files.place(name, false).map_err(|e| io::Error::other(e.detail))?;
        Ok(())
    }
}
impl BackupDisk for Fs {
    fn single(&self) -> place::Single {
        self.1
    }
    fn hold(&self, path: &Path, empty: bool) -> io::Result<Box<dyn Folder>> {
        place::no_link(path)?;
        let path = place::folder(path)?;
        let files = FsFiles::new(&path)?;
        let mut stage = None;
        if empty {
            place::outside(&path, None)?;
            let parent = path.parent().ok_or_else(|| io::Error::other("no staging parent"))?;
            let name = path.file_name().and_then(|s| s.to_str()).ok_or_else(|| io::Error::other("no staging name"))?;
            stage = Some(
                self.0
                    .acquire(&FsFiles::new(parent)?, name)
                    .map_err(|e| io::Error::other(e.detail))?
                    .ok_or_else(|| io::Error::other("staging place in use"))?,
            );
            if fs::read_dir(&path)?.next().is_some() {
                return Err(io::Error::other("staging folder is not empty"));
            }
        }
        Ok(Box::new(Held { path, files, name: None, _stage: stage, single: self.1 }))
    }
    fn reserve(&self, path: &Path) -> Result<Box<dyn Folder>> {
        let parent = path.parent().ok_or_else(|| bad("destination folder"))?;
        let name = path.file_name().and_then(|x| x.to_str()).ok_or_else(|| bad("destination name"))?;
        let parent = place::folder(parent).map_err(storage)?;
        place::outside(&parent, None).map_err(storage)?;
        check(!name.contains(':') && !name.ends_with(['.', ' ']), "invalid destination name")?;
        if place::temporary_name(name) {
            return Err(bad("reserved temporary file"));
        }
        place::external_file(&parent.join(name), self.1).map_err(storage)?;
        let files = FsFiles::new(&parent).map_err(storage)?;
        let place = self.0.acquire(&files, name)?.ok_or_else(|| Error::new(code::LANE_FULL, "destination in use"))?;
        let held = Held { path: parent, files, name: Some((name.to_owned(), place)), _stage: None, single: self.1 };
        held.check().map_err(storage)?;
        Ok(Box::new(held))
    }
    fn open(&self, p: &Path) -> io::Result<Box<dyn Stream>> {
        Ok(Box::new(place::open(p, self.1)?))
    }
    fn create(&self, p: &Path) -> io::Result<Box<dyn Stream>> {
        Ok(Box::new(OpenOptions::new().read(true).write(true).create_new(true).open(p)?))
    }
    fn mkdir(&self, p: &Path) -> io::Result<()> {
        fs::create_dir(p)
    }
    fn remove(&self, p: &Path, dir: bool) -> io::Result<()> {
        if dir {
            fs::remove_dir(p)
        } else {
            place::remove_file(p)
        }
    }
    fn replace(&self, temp: &Path, dest: &Path) -> io::Result<()> {
        fs::rename(temp, dest)
    }
    fn barrier(&self, p: &Path) -> io::Result<()> {
        place::sync_dir(p, false).map(drop)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Capture,
    Write,
    Verify,
    Unpack,
}
#[derive(Clone, Copy, Debug)]
pub struct Progress {
    pub phase: Phase,
    /// Completed members within this phase. Zero at admission.
    pub members: usize,
}
struct Job<'a> {
    progress: &'a mut dyn FnMut(Progress),
    stop: &'a AtomicBool,
}
impl Job<'_> {
    fn check(&self) -> Result<()> {
        if self.stop.load(Ordering::Acquire) {
            Err(Error::new(code::BY_USER, "session backup stopped"))
        } else {
            Ok(())
        }
    }
    fn report(&mut self, phase: Phase, members: usize) -> Result<()> {
        (self.progress)(Progress { phase, members });
        self.check()
    }
}

/// The full kernel and, when pinned, the exact jumbling identity from Context::identity(Some(menu)).
pub struct Backup<'a> {
    kernel: &'a Kernel,
    menu: Option<&'a IdentityBlock>,
    disk: &'a dyn BackupDisk,
    chunk: usize,
    drafts: Drafts<'a>,
    documents: Option<(&'a Snapshot, &'a Basis)>,
    workspace: Option<&'a [u8]>,
    complete: bool,
    #[cfg(feature = "test-hooks")]
    limits: BTreeMap<&'static str, u64>,
}
impl<'a> Backup<'a> {
    pub fn new(kernel: &'a Kernel, menu: Option<&'a IdentityBlock>, disk: &'a dyn BackupDisk) -> Self {
        let _ = place::started();
        Self {
            kernel,
            menu,
            disk,
            chunk: CHUNK,
            drafts: Drafts::Folder,
            documents: None,
            workspace: None,
            complete: false,
            #[cfg(feature = "test-hooks")]
            limits: BTreeMap::new(),
        }
    }
    /// Set complete only after checking that no other unsaved documents exist.
    pub fn drafts(mut self, drafts: Drafts<'a>, complete: bool) -> Self {
        self.drafts = drafts;
        self.complete = complete;
        self
    }

    /// Supply all tabs, even when there are none. Never fall back to an exit log.
    /// Pair with the workspace bytes pinned at the same admission.
    pub fn documents(mut self, snapshot: &'a Snapshot, basis: &'a Basis) -> Self {
        self.documents = Some((snapshot, basis));
        self.complete = true;
        self
    }

    fn piece_size(&self) -> usize {
        self.chunk.min((self.limit("record_decoded") as usize).saturating_sub(12)).max(1)
    }

    /// Pin the current workspace envelope in place of the last one saved on disk.
    pub fn workspace(mut self, bytes: &'a [u8]) -> Self {
        self.workspace = Some(bytes);
        self
    }

    /// Only ever lowers an FP.9 maximum.
    #[cfg(feature = "test-hooks")]
    #[doc(hidden)]
    pub fn limited(mut self, row: &'static str, max: u64) -> Self {
        self.limits.insert(row, max.min(codec::bounds(row).1));
        self
    }
    /// Force journal boundaries in short fixtures. A frame larger than this stays whole.
    #[cfg(feature = "test-hooks")]
    #[doc(hidden)]
    pub fn chunks(mut self, bytes: usize) -> Self {
        self.chunk = bytes.clamp(1, CHUNK);
        self
    }
    fn limit(&self, row: &'static str) -> u64 {
        #[cfg(feature = "test-hooks")]
        if let Some(&n) = self.limits.get(row) {
            return n;
        }
        codec::bounds(row).1
    }
    fn charge(&self, row: &'static str, n: u64) -> Result<()> {
        let max = self.limit(row);
        if n > max {
            Err(Error::new(SIZE, format!("{row}: {n} above {max}")))
        } else {
            Ok(())
        }
    }
    fn menu(&self) -> Json {
        self.menu.map_or(Json::Null, |m| as_json(&identity_json(m)))
    }
    // FP.11 uses Nat strings here. A digest or a numeric session name is still text.
    fn digits(&self, value: &Json) -> Result<()> {
        self.charge("integer_digits", Self::digits_used(value))
    }
    fn digits_used(value: &Json) -> u64 {
        let mut used = 0;
        match value {
            Json::Object(fields) => {
                for (key, v) in fields {
                    if matches!(
                        key.as_str(),
                        "actions"
                            | "frames"
                            | "index"
                            | "replay"
                            | "notes"
                            | "missing_notes"
                            | "documents"
                            | "order"
                            | "epoch"
                            | "undo"
                            | "redo"
                            | "undo_target"
                            | "redo_target"
                            | "protected"
                    ) || key.ends_with("_bytes")
                    {
                        let mut charge = |n: &Json| {
                            if let Json::Text(s) = n {
                                used = used.max(s.len() as u64);
                            }
                        };
                        if let Json::List(items) = v {
                            items.iter().for_each(&mut charge)
                        } else {
                            charge(v)
                        }
                    } else {
                        used = used.max(Self::digits_used(v))
                    }
                }
            }
            Json::List(items) => {
                for item in items {
                    used = used.max(Self::digits_used(item))
                }
            }
            _ => {}
        }
        used
    }
    fn manifest_limit(&self) -> u64 {
        Self::manifest_room(self.limit("bundle_members"), self.limit("archive_events"))
    }
    fn manifest_room(members: u64, actions: u64) -> u64 {
        // One descriptor (including its comma) fits in 512 bytes. One missing
        // order fits in ten. Leave 64 KiB for identities, cursor and exclusions.
        65_536 + 512 * members + 10 * actions
    }
    fn manifest_charge(&self, n: u64) -> Result<()> {
        let max = self.manifest_limit();
        if n > max {
            return Err(Error::new(SIZE, format!("manifest_bytes: {n} above {max}")));
        }
        Ok(())
    }
}

// The replay budget counts visits, including inverse steps, paths revisited by a crossing and the ways between two steps.
struct Event {
    digest: [u8; 32],
    letters: u64,
    /// The head before the action.
    before: u64,
    writes: Vec<[u8; 32]>,
    note: Option<(u64, usize)>,
    duplicate: bool,
}
#[derive(Default)]
struct Cursor {
    undo: Vec<u64>,
    redo: Vec<u64>,
}
impl Cursor {
    fn cut(&mut self, events: &[Event], writes: &[[u8; 32]]) {
        if writes.is_empty() {
            return;
        }
        for stack in [&mut self.undo, &mut self.redo] {
            let mut cut: BTreeSet<_> = writes.iter().collect();
            stack.reverse();
            stack.retain(|&order| {
                let names = &events[order as usize - 1].writes;
                if names.iter().any(|name| cut.contains(name)) {
                    cut.extend(names);
                    false
                } else {
                    true
                }
            });
            stack.reverse();
        }
    }
    fn saved(&self) -> Json {
        let target = |v: &Vec<u64>| v.last().copied().map_or(Json::Null, number);
        Json::object([
            ("undo", number(self.undo.len() as u64)),
            ("redo", number(self.redo.len() as u64)),
            ("undo_target", target(&self.undo)),
            ("redo_target", target(&self.redo)),
        ])
    }
}

/// Where a solve stands in its histories.
#[derive(Default)]
struct Stacks {
    moves: Cursor,
    layout: Cursor,
    /// The history of the desk, once an action stands in it. The place names it only then, so an older solve's copy
    /// says what it always said.
    desk: Option<Cursor>,
}
impl Stacks {
    /// Follows an undo or a redo and answers the step that it takes.
    fn turn(&mut self, t: &Transaction) -> Result<u64> {
        let cursor = match t.row.as_str() {
            LAYOUT_UNDO_ROW | LAYOUT_REDO_ROW => &mut self.layout,
            DESK_UNDO_ROW | DESK_REDO_ROW => self.desk.as_mut().ok_or_else(|| bad("empty history target"))?,
            _ => &mut self.moves,
        };
        let (from, to) = if t.kind == Action::Undo {
            (&mut cursor.undo, &mut cursor.redo)
        } else {
            (&mut cursor.redo, &mut cursor.undo)
        };
        let target = from.pop().ok_or_else(|| bad("empty history target"))?;
        check(t.target == Some(target), "wrong history target")?;
        to.push(target);
        Ok(target)
    }
    /// Follows the next action, which writes `writes`, is a step of `own` and ends steps of `ends`.
    fn step(
        &mut self,
        own: Option<Side>,
        ends: &[Side],
        events: &[Event],
        practice: &BTreeSet<u64>,
        writes: &[[u8; 32]],
    ) {
        let mut writes = Cow::Borrowed(writes);
        if own == Some(Side::Desk) {
            self.take_over(events, practice, writes.to_mut());
        }
        for side in ends {
            let cursor = match side {
                Side::Moves => Some(&mut self.moves),
                Side::Layout => Some(&mut self.layout),
                Side::Desk => self.desk.as_mut(),
            };
            cursor.into_iter().for_each(|cursor| cursor.cut(events, &writes));
        }
        if let Some(side) = own {
            let cursor = match side {
                Side::Moves => &mut self.moves,
                Side::Layout => &mut self.layout,
                Side::Desk => self.desk.get_or_insert_default(),
            };
            cursor.redo.clear();
            cursor.undo.push(events.len() as u64 + 1);
        }
    }
    /// What a step of the desk that writes `names` takes over from the moves of an older solve, as the command layer does:
    /// every action there that wrote one of them, and what these wrote beside it joins the names.
    fn take_over(&mut self, events: &[Event], practice: &BTreeSet<u64>, names: &mut Vec<[u8; 32]>) {
        let mut taken = BTreeSet::new();
        loop {
            let before = taken.len();
            for order in self.moves.undo.iter().filter(|order| !practice.contains(order)) {
                let writes = &events[*order as usize - 1].writes;
                if writes.iter().any(|name| names.contains(name)) && taken.insert(*order) {
                    names.extend(writes);
                }
            }
            if taken.len() == before {
                break;
            }
        }
        self.moves.undo.retain(|order| !taken.contains(order));
        let undo = &mut self.desk.get_or_insert_default().undo;
        undo.extend(taken);
        undo.sort_unstable();
    }
}

#[derive(Clone, PartialEq, Eq)]
enum Use {
    Labels,
    Value,
    Recorder(String, String),
}

struct Scan {
    session: String,
    start: String,
    head: String,
    end: String,
    mode: String,
    orbits: Vec<usize>,
    epoch: u64,
    frames: u64,
    replay: u64,
    stacks: Stacks,
    /// The histories as an earlier build counted them ([`Transaction::was_counted_in`]), followed where a backup is read.
    /// None once the journal goes where that count could not follow: no backup says it from there on.
    earlier: Option<Stacks>,
    /// The actions that made a practice copy, which go to no other history.
    practice: BTreeSet<u64>,
    events: Vec<Event>,
    needs_inventory: bool,
    opening: bool,
    drafts: Option<u64>,
    /// Whether a notebook is among the drafts.
    notebooks: bool,
    objects: BTreeMap<String, Use>,
    measuring: bool,
    earliest_note: u64,
    new_objects: Vec<String>,
    depth: u64,
    prefix: Prefix,
    table: Table,
}
impl Scan {
    fn new() -> Self {
        Self {
            session: String::new(),
            start: String::new(),
            head: "e0".into(),
            end: String::new(),
            mode: "jumble_off".into(),
            orbits: vec![],
            epoch: 0,
            frames: 0,
            replay: 0,
            stacks: Stacks::default(),
            earlier: None,
            practice: BTreeSet::new(),
            events: vec![],
            needs_inventory: false,
            opening: false,
            drafts: None,
            notebooks: false,
            objects: BTreeMap::new(),
            measuring: false,
            earliest_note: u64::MAX,
            new_objects: vec![],
            depth: 0,
            prefix: Prefix::default(),
            table: Table::h08(),
        }
    }
    fn reference(&mut self, v: &Value, kind: Use) -> Result<bool> {
        let Some(name) = v.as_object().filter(|m| m.len() == 1).and_then(|m| m.get("object")).and_then(Value::as_str)
        else {
            return Ok(false);
        };
        check(object_name(name), "invalid record object digest")?;
        if self.measuring && !self.objects.contains_key(name) {
            self.new_objects.push(name.to_owned());
        }
        let held = self.objects.entry(name.to_owned()).or_insert_with(|| kind.clone());
        check(*held == kind, "conflicting record object roles")?;
        Ok(true)
    }
    /// Follows the journal's frames in `bytes`. `value` reads a record object by its name, for the one value that says
    /// where its action stands.
    fn frames(
        &mut self,
        b: &Backup<'_>,
        mut bytes: &[u8],
        job: &Job<'_>,
        value: &mut dyn FnMut(&str) -> Result<Vec<u8>>,
    ) -> Result<()> {
        check(!bytes.is_empty(), "empty journal member")?;
        while !bytes.is_empty() {
            job.check()?;
            let payload = journal::whole(bytes).ok_or_else(|| bad("incomplete or damaged journal frame"))?;
            self.depth = self.depth.max(codec::depth(payload) as u64);
            if !self.measuring {
                b.charge("json_depth", self.depth)?;
            }
            let record = read_record(payload).ok_or_else(|| bad("invalid journal record"))?;
            match record {
                Record::Session { session, identity: full, epoch, start, orbits, profile } if self.frames == 0 => {
                    identity(full == b.kernel.identity(), "session model")?;
                    check(profile == Profile::Solving && object_name(&start), "session profile or start digest")?;
                    check(inventory::leaf(&session) == Some(&session), "nonportable session identifier")?;
                    self.session = session;
                    self.start = start.clone();
                    self.end = start.clone();
                    self.epoch = epoch;
                    self.orbits = orbits;
                    if self.measuring {
                        self.new_objects.push(start.clone());
                    }
                    self.objects.insert(start, Use::Labels);
                }
                Record::Session { .. } => return Err(bad("duplicate session frame")),
                _ if self.frames == 0 => return Err(bad("missing session frame")),
                Record::Epoch(epoch) => self.epoch = epoch,
                Record::Workspace { id, kind, value } => {
                    if !self.reference(&value, Use::Recorder(id.clone(), kind.clone()))? {
                        check(crate::recorder::keep(&mut Recorded::default(), &id, &kind, &value), "recorder frame")?;
                    }
                }
                Record::Action(mut form) => {
                    if !self.measuring {
                        b.charge("archive_events", self.events.len() as u64 + 1)?;
                    }
                    let mut cited = None;
                    for v in record_values(&mut form) {
                        if self.reference(v, Use::Value)? {
                            cited = v.get(OBJECT).and_then(Value::as_str).map(str::to_owned);
                            // Parse the transaction's structure without materialising all its values at once.
                            // Each actual value is checked separately below, against its own digest.
                            *v = RecordValue { payload: Value::Null, provenance: String::new() }.to_json();
                        }
                    }
                    let why = || bad(unread(&form).unwrap_or_else(|| "invalid command action".into()));
                    let mut t = Transaction::from_json(&form).ok_or_else(why)?;
                    if let Some(name) = cited.filter(|_| t.keeps_an_arrangement()) {
                        let bytes = value(&name)?;
                        digest(sha256_hex(&bytes) == name, "record object digest")?;
                        let held = json::parse(&bytes).ok().and_then(|v| RecordValue::from_json(&v));
                        t.records[0].value = Some(held.ok_or_else(|| bad("invalid record value"))?);
                    }
                    self.action(b, t, sha256(payload))?;
                }
            }
            self.prefix.include(payload);
            self.frames += 1;
            bytes = &bytes[payload.len() + journal::FRAMING..];
        }
        Ok(())
    }
    fn pin(&self, b: &Backup<'_>, v: &Value) -> Result<()> {
        let m = b.menu.ok_or_else(|| Error::new(IDENTITY, "missing menu pin"))?;
        identity(
            v.get("set").and_then(Value::as_str) == m.menu_id.as_deref()
                && v.get("order").and_then(Value::as_str) == m.menu_order.as_deref(),
            "menu set or order",
        )
    }
    fn action(&mut self, b: &Backup<'_>, t: Transaction, hash: [u8; 32]) -> Result<()> {
        let order = self.events.len() as u64 + 1;
        check(t.order == order && t.event == format!("e{order}"), "journal action order")?;
        check(t.revision.epoch == self.epoch, "action outside its opening epoch")?;
        identity(
            t.revision.session == self.session && t.revision.identity == b.kernel.identity().model_id,
            "action identity",
        )?;
        digest(t.pre == self.end && t.post == t.revision.digest, "action pre/post digest")?;
        if order == 1 {
            self.opening = t.row == "session.new";
            self.needs_inventory = matches!(t.row.as_str(), "session.new" | "session.practice");
        }
        for rotation in t.rotation.iter().chain(&t.rotations) {
            if let Some(pin @ Value::Object(_)) = rotation.get("binding").and_then(|v| v.get("menu")) {
                self.pin(b, pin)?;
            }
        }
        // Only equality is needed for a cross-history cut. Never retain arbitrary record text.
        let writes: Vec<_> = t.writes().iter().map(|name| sha256(name.as_bytes())).collect();
        if (order == 1 && t.row == "session.practice" || self.practice.contains(&1))
            && t.caller == Caller::Shell
            && t.command.starts_with("start/")
        {
            self.practice.insert(order);
        }
        let named = |head: &str| head.strip_prefix('e').and_then(|n| n.parse::<u64>().ok()).filter(|n| *n <= order);
        let (before, after) = named(&self.head).zip(named(&t.revision.head)).ok_or_else(|| bad("journal head"))?;
        let letters = match t.kind {
            Action::Undo | Action::Redo => {
                let target = self.stacks.turn(&t)?;
                self.earlier = self.earlier.take().and_then(|mut earlier| earlier.turn(&t).is_ok().then_some(earlier));
                self.events[target as usize - 1].letters
            }
            _ => {
                let own = t.stands_in(&self.table);
                self.stacks.step(own, t.ends(&self.table), &self.events, &self.practice, &writes);
                if let Some(earlier) = &mut self.earlier {
                    let own = t.was_counted_in(&self.table);
                    let ends = [Side::Moves, Side::Layout, Side::Desk].into_iter().filter(|side| Some(*side) != own);
                    earlier.step(own, &ends.collect::<Vec<_>>(), &self.events, &self.practice, &writes);
                }
                match t.kind {
                    Action::Commit => b.kernel.recipe(&t.recipe)?.primitive_count() as u64,
                    Action::JumbleMove => 1,
                    Action::JumbleWord => t.rotations.len() as u64,
                    Action::Branch => self.way(b, before, after)?,
                    Action::Crossing | Action::Exit => {
                        let v = t.crossing.as_ref().ok_or_else(|| bad("crossing witness"))?;
                        identity(
                            b.menu.is_some() && v.get("identity") == b.menu.map(identity_json).as_ref(),
                            "crossing menu",
                        )?;
                        let word = if t.kind == Action::Exit { v.get("journal") } else { Some(v) };
                        word.and_then(|v| v.get("letters")?.as_i64())
                            .and_then(|n| n.try_into().ok())
                            .ok_or_else(|| bad("crossing length"))?
                    }
                    _ => 0,
                }
            }
        };
        self.replay = self.replay.saturating_add(letters);
        if !self.measuring {
            b.charge("archive_replay", self.replay)?;
        }
        self.events.push(Event { digest: hash, letters, before, writes, note: None, duplicate: false });
        self.head = t.revision.head;
        self.mode = t.revision.mode.into();
        self.end = t.post;
        self.orbits = t.orbits;
        Ok(())
    }
    /// The turns between two steps, by the step in which their lines meet. Each step on the way costs one at least, so the
    /// budget ends a walk over a crafted journal too.
    fn way(&self, b: &Backup<'_>, mut one: u64, mut other: u64) -> Result<u64> {
        let mut letters = 0;
        while one != other {
            // A step stands behind the one before it, so the later of the two is not on the other's line.
            let last = one.max(other);
            let step = self.events.get(last as usize - 1).filter(|step| step.before < last);
            let step = step.ok_or_else(|| bad("a way to a step that is not there"))?;
            letters += step.letters.max(1);
            if !self.measuring {
                b.charge("archive_replay", self.replay.saturating_add(letters))?;
            }
            *(if one > other { &mut one } else { &mut other }) = step.before;
        }
        Ok(letters)
    }
    /// The place in the solve that a manifest names.
    fn place(&self, stacks: &Stacks) -> Json {
        let mut place = Json::object([
            ("order", number(self.events.len() as u64)),
            ("epoch", number(self.epoch)),
            ("head", Json::text(&self.head)),
            ("moves", stacks.moves.saved()),
            ("layout", stacks.layout.saved()),
            ("mode", Json::text(&self.mode)),
            ("protected", Json::List(self.orbits.iter().map(|&n| number(n as u64)).collect())),
        ]);
        if let (Json::Object(fields), Some(desk)) = (&mut place, &stacks.desk) {
            fields.insert("desk".to_owned(), desk.saved());
        }
        place
    }
    fn object(&self, b: &Backup<'_>, name: &str, bytes: &[u8]) -> Result<()> {
        digest(sha256_hex(bytes) == name, "record object digest")?;
        let usage = self.objects.get(name).ok_or_else(|| bad("surplus record object"))?;
        if *usage == Use::Labels {
            check(bytes.len() == 4 * SLOTS, "start label count")?;
            let labels = bytes.chunks_exact(4).map(|c| i32::from_le_bytes(c.try_into().unwrap())).collect();
            return check(b.kernel.state_from_labels(labels).is_some(), "invalid start labels");
        }
        b.charge("json_depth", codec::depth(bytes) as u64)?;
        let v = json::parse(bytes).map_err(|_| bad("record object JSON"))?;
        check(v.canonical().as_bytes() == bytes, "noncanonical record object")?;
        match usage {
            Use::Value => check(RecordValue::from_json(&v).is_some(), "invalid record value"),
            Use::Recorder(id, kind) => {
                check(crate::recorder::keep(&mut Recorded::default(), id, kind, &v), "recorder object")
            }
            Use::Labels => unreachable!(),
        }
    }

    fn inventory(&self, b: &Backup<'_>, bytes: &[u8]) -> Result<(Vec<u8>, bool, bool)> {
        if !self.measuring {
            b.charge("json_depth", codec::depth(bytes) as u64)?;
        }
        let menu = b.menu.ok_or_else(|| Error::new(IDENTITY, "missing menu pin"))?;
        let stored = inventory::read(
            bytes,
            &self.session,
            &b.kernel.identity().model_id,
            menu.menu_id.as_deref().unwrap(),
            menu.menu_order.as_deref().unwrap(),
        )?;
        let (stored, detached, omitted) = inventory::detached(stored)?;
        Ok((stored.canonical().into_bytes(), detached, omitted))
    }
    // Count v1 drafts by the native reader's rule. Only a log without
    // local references can also be retained byte for byte in a new carrier.
    fn drafts(&mut self, log: &c600_log::Log) -> Result<bool> {
        use c600_log::DocumentIdentity;
        let mut portable = log.preferences.is_none()
            && inventory::portable(&log.workspace)
            && inventory::portable(&log.view)
            && inventory::portable(&log.layout)
            && log.extensions.is_empty();
        let mut count = 0;
        for doc in &log.documents {
            let id = match &doc.identity {
                DocumentIdentity::Path(s) => {
                    portable = false;
                    s
                }
                DocumentIdentity::Untitled(s) => s,
            };
            portable &= inventory::leaf(id) == Some(id);
            if c600_command::DocumentKind::named(&doc.kind).is_none() {
                let name = inventory::leaf(id).unwrap_or("untitled");
                return Err(Error::new(
                    VERSION,
                    format!("document {name} has a kind from a newer version of this program"),
                ));
            }
            count += u64::from(crate::documents::needs_draft(doc));
        }
        self.drafts = Some(count);
        Ok(portable)
    }
    fn note(&mut self, line: &[u8], offset: u64, strict: bool) -> Result<()> {
        if let Some((digest, note)) = Note::read(line) {
            if let Some(event) = note.order.checked_sub(1).and_then(|i| self.events.get_mut(i as usize)) {
                if digest == hex(&event.digest) {
                    self.earliest_note = self.earliest_note.min(note.order);
                    if event.note.is_some() {
                        event.duplicate = true;
                    }
                    event.note = Some((offset, line.len()));
                    if !event.duplicate {
                        return Ok(());
                    }
                }
            }
        }
        check(!strict, "duplicate or foreign action note")
    }
}

/// Slices are private capture offsets. Only role, ordinal and BlobRef cross the file boundary.
#[derive(Default)]
struct Part {
    role: String,
    index: u64,
    blob: Option<Json>,
    offset: u64,
    tab: usize,
    crc: u32,
    lines: Vec<(u64, usize)>,
}
impl Part {
    fn new(role: &str, index: u64, offset: u64) -> Self {
        Self { role: role.into(), index, offset, ..Self::default() }
    }
    fn blob(&self) -> &Json {
        self.blob.as_ref().expect("planned member")
    }
    fn decoded(&self) -> &str {
        sha_of(self.blob().get("decoded").unwrap()).unwrap()
    }
    fn row(&self, name: &str) -> Json {
        Json::object([
            ("name", Json::text(name)),
            ("role", Json::text(&self.role)),
            ("index", number(self.index)),
            ("blob", self.blob().clone()),
        ])
    }
}
const OMIT: &[&str] = &[
    "permissions",
    "launch secrets",
    "private paths",
    "unrelated files",
    "earlier backups",
    "previous/ (earlier solve)",
    "start/ (remade from genesis for session.new)",
    "unreferenced objects",
    "unmatched or ambiguous notes",
];
const UNSAVED: &str = "other unsaved documents in memory (not confirmed)";
const SUPERSEDED: &str = "saves/session.c600log (replaced by supplied drafts)";
const DETACHED: &str = "external document links detached";
const LOCAL: &str = "local metadata omitted";
const UNKNOWN_HANDED: &str = "unknown handed evidence";
const CRASH: &str = "possible interrupted temporary file";
const OTHER: &str = "unrelated session entries";
#[derive(Default)]
struct Disclosure {
    legacy: bool,
    documents: bool,
    given: bool,
    complete: bool,
    omitted: BTreeSet<String>,
}
impl Disclosure {
    fn omit(&mut self, name: String) {
        let temporary = place::temporary_name(name.rsplit('/').next().unwrap());
        self.omitted.insert(if temporary { CRASH } else { OTHER }.into());
    }
    fn excluded(&self) -> Json {
        let mut items: Vec<_> = OMIT.iter().map(|s| Json::text(s)).collect();
        if !self.complete {
            items.push(Json::text(UNSAVED))
        }
        if self.given {
            items.push(Json::text(SUPERSEDED))
        }
        items.extend(self.omitted.iter().map(|s| Json::text(s)));
        Json::List(items)
    }
    fn read(payload: &Json, legacy: bool) -> Result<Self> {
        let drafts = payload.get("drafts").ok_or_else(|| bad("missing drafts policy"))?;
        let given = match drafts.get("source").and_then(Json::as_text) {
            Some("folder") => false,
            Some("given") => true,
            Some(DOCUMENTS) if !legacy => true,
            _ => return Err(bad("drafts source")),
        };
        let Some(Json::Bool(complete)) = drafts.get("complete") else { return Err(bad("drafts completeness")) };
        let documents = drafts.get("source").and_then(Json::as_text) == Some(DOCUMENTS);
        let mut data = Self { legacy, documents, given, complete: *complete, ..Default::default() };
        let Some(Json::List(excluded)) = payload.get("excluded") else { return Err(bad("missing exclusions")) };
        for item in excluded.iter().skip(OMIT.len() + usize::from(!complete) + usize::from(given)) {
            let name = item.as_text().ok_or_else(|| bad("excluded file name"))?;
            check(
                !name.contains(['\\', ':']) && !name.split('/').any(|s| matches!(s, "" | "." | "..")),
                "private or invalid exclusion",
            )?;
            check(
                legacy || matches!(name, DETACHED | LOCAL | UNKNOWN_HANDED | CRASH | OTHER | pictures::LEFT_OUT),
                "unknown exclusion category",
            )?;
            data.omitted.insert(name.to_owned());
        }
        Ok(data)
    }
}
#[derive(Default)]
struct Plan {
    disclosure: Disclosure,
    parts: BTreeMap<String, Part>,
    stored: u64,
    decoded: u64,
    framing: u64,
}
impl Plan {
    fn add(&mut self, b: &Backup<'_>, name: String, p: Part) -> Result<()> {
        b.charge("bundle_members", self.parts.len() as u64 + 1)?;
        let stored = count(p.blob(), "stored_bytes")?;
        let decoded = count(p.blob(), "decoded_bytes")?;
        b.charge("record_stored", stored)?;
        b.charge("record_decoded", decoded)?;
        self.stored += stored;
        self.decoded += decoded;
        self.framing += zip::overhead(&name);
        b.charge("bundle_stored", self.stored + self.framing)?;
        b.charge("bundle_decoded", self.decoded)?;
        check(self.parts.insert(name, p).is_none(), "duplicate member")
    }
    fn capture(&mut self, b: &Backup<'_>, mut p: Part, bytes: &[u8], job: &mut Job<'_>) -> Result<()> {
        b.charge("record_decoded", bytes.len() as u64)?;
        let (blob, _) = codec::store_blob(bytes);
        let name = format!("objects/{}", sha_of(blob.get("stored").unwrap()).unwrap());
        p.blob = Some(blob);
        self.add(b, name, p)?;
        job.report(Phase::Capture, self.parts.len())
    }
    fn totals(&self, b: &Backup<'_>, manifest: u64) -> Result<u64> {
        b.manifest_charge(manifest)?;
        b.charge("record_decoded", manifest)?;
        b.charge("record_stored", manifest)?;
        b.charge("bundle_decoded", self.decoded + manifest)?;
        let len = self.stored + self.framing + manifest + zip::overhead(MANIFEST) + zip::FOOTER;
        b.charge("bundle_stored", len)?;
        Ok(len)
    }
    fn manifest(&self, b: &Backup<'_>, s: &Scan) -> Json {
        let missing: Vec<_> = s
            .events
            .iter()
            .enumerate()
            .filter(|(_, e)| e.note.is_none() || e.duplicate)
            .map(|(i, _)| number(i as u64 + 1))
            .collect();
        self.envelope(b, s, (s.events.len() - missing.len()) as u64, Json::List(missing))
    }
    fn envelope(&self, b: &Backup<'_>, s: &Scan, notes: u64, missing: Json) -> Json {
        let payload = Json::object([
            ("session", Json::text(&s.session)),
            ("profile", Json::text("solving")),
            ("menu", b.menu()),
            ("limits", Json::text("c600-limits-1")),
            ("saved", s.place(&s.stacks)),
            ("end", Json::text(&s.end)),
            ("start", Json::text(&s.start)),
            ("frames", number(s.frames)),
            ("actions", number(s.events.len() as u64)),
            ("replay", number(s.replay)),
            ("journal_bytes", number(s.prefix.end)),
            ("member_stored_bytes", number(self.stored)),
            ("member_decoded_bytes", number(self.decoded)),
            ("notes", number(notes)),
            ("members", Json::List(self.parts.iter().map(|(name, p)| p.row(name)).collect())),
            ("missing_notes", missing),
            (
                "drafts",
                Json::object([
                    (
                        "source",
                        Json::text(if self.disclosure.documents {
                            DOCUMENTS
                        } else if self.disclosure.given {
                            "given"
                        } else {
                            "folder"
                        }),
                    ),
                    ("documents", number(s.drafts.unwrap_or_default())),
                    ("complete", Json::Bool(self.disclosure.complete)),
                ]),
            ),
            ("excluded", self.disclosure.excluded()),
        ]);
        let [earlier, usual, with_notebooks] = VERSIONS;
        let version = match self.disclosure.legacy {
            true => earlier,
            false if s.notebooks => with_notebooks,
            false => usual,
        };
        Json::object([
            ("format", Json::text(KIND)),
            ("version", Json::Int(version)),
            ("identity", as_json(&identity_json(&b.kernel.identity()))),
            ("payload", payload),
            ("provenance", Json::Null),
        ])
    }
}
struct Source<'a> {
    journal: Box<dyn Input>,
    inventory: Option<Box<dyn Input + 'a>>,
    drafts: Option<Box<dyn Input + 'a>>,
    documents: Option<Cow<'a, Snapshot>>,
    catalogue: Vec<u8>,
    handed: Vec<u8>,
    notes: Option<Box<dyn Input>>,
    notes_end: u64,
    prefix: Prefix,
    files: BackupFiles,
    root: Option<Box<dyn Folder>>,
    _held: Vec<Box<dyn Folder>>,
    disclosure: Disclosure,
    /// The pictures that the texts of this backup name.
    named: BTreeSet<String>,
    /// A recovery point lies beside the session's pictures and has none of its own.
    with_pictures: bool,
}
pub(crate) fn is_cutoff_texts(b: &[u8]) -> bool {
    if b.len() < 12 {
        return b[..b.len().min(8)].iter().all(|&x| x == 0);
    }
    let n = u32::from_le_bytes(b[8..12].try_into().unwrap()) as usize;
    if b.len() < 12 + n {
        let ok = b[..8] == [0; 8] && (40..=CHUNK).contains(&n) && b[12..].iter().all(|&x| x >= 0x20);
        return ok && b[12..].starts_with(&b"{\"active\":"[..(b.len() - 12).min(10)]) && json::parse(&b[12..]).is_err();
    }
    let (mut dec, Ok(v)) = (documents::Decoder::default(), json::parse(&b[12..12 + n])) else { return false };
    let tabs = v.get("tabs").and_then(Value::as_array);
    let Some(lens) = tabs.filter(|_| dec.push(&b[..12 + n], false).is_ok()) else { return false };
    let (mut pos, mut idx) = (12 + n, 1u64);
    for mut rem in lens.iter().map(|r| r.get("bytes").and_then(Value::as_i64).unwrap_or(0) as usize) {
        while rem > 0 {
            let (len, avail, mut hdr) = (rem.min(CHUNK), b.len() - pos, [0u8; 12]);
            (hdr[..8].copy_from_slice(&idx.to_le_bytes()), hdr[8..].copy_from_slice(&(len as u32).to_le_bytes()));
            if avail < 12 + len {
                return hdr.starts_with(&b[pos..pos + avail.min(12)]);
            }
            if b[pos..pos + 12] != hdr || dec.push(&b[pos..pos + 12 + len], false).is_err() {
                return false;
            }
            (pos, idx, rem) = (pos + 12 + len, idx + 1, rem - len);
        }
    }
    false
}

fn slice(file: &mut (impl Read + Seek + ?Sized), at: u64, size: usize) -> Result<Vec<u8>> {
    file.seek(SeekFrom::Start(at)).map_err(storage)?;
    let mut bytes = vec![0; size];
    exact(file, &mut bytes, "member")?;
    Ok(bytes)
}
fn exact(file: &mut (impl Read + ?Sized), bytes: &mut [u8], what: &str) -> Result<()> {
    file.read_exact(bytes).map_err(|e| {
        if e.kind() == io::ErrorKind::UnexpectedEof {
            bad(format!("truncated {what}"))
        } else {
            storage(e)
        }
    })
}
fn lines(file: &mut dyn Input, spans: &[(u64, usize)]) -> Result<Vec<u8>> {
    let mut bytes = Vec::new();
    for &(offset, len) in spans {
        file.seek(SeekFrom::Start(offset)).map_err(storage)?;
        let start = bytes.len();
        bytes.resize(start + len, 0);
        exact(file, &mut bytes[start..], "notes")?;
        bytes.push(b'\n');
    }
    Ok(bytes)
}
impl<'a> Source<'a> {
    fn open(
        b: &Backup<'a>,
        reader: &HistoryReader,
        folder: &Path,
        job: &Job<'_>,
        mut cache: Option<&mut TreeCache>,
    ) -> Result<Self> {
        let files = reader.source()?;
        let mut held = vec![];
        let root = if let Some(root) = files.root() {
            // The solve's folder may lie behind a link; what is in it may not.
            let root = b.disk.hold(&place::folder(root).map_err(storage)?, false).map_err(storage)?;
            check(root.path() == place::folder(folder).map_err(storage)?, "wrong session folder")?;
            held.push(b.disk.hold(&root.path().join("objects"), false).map_err(storage)?);
            Some(root)
        } else {
            None
        };
        let optional = |name: &str| match files.open(name, b.disk.single()) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
            r => r.map(Some).map_err(|e| storage(io::Error::new(e.kind(), format!("{name}: {e}")))),
        };
        let journal = optional(JOURNAL)?.ok_or_else(|| bad("missing journal"))?;
        let cache_hit = root.as_ref().zip(cache.as_deref()).is_some_and(|(r, c)| c.fresh(r.path()));
        if !cache_hit {
            if let Some(root) = &root {
                crate::admission::backup_solve(root.path())?;
            }
        }
        let mut waiting: Option<(u64, std::time::Instant)> = None;
        loop {
            job.check()?;
            // With the documents, the moment is the one of their admission, whatever came after it.
            let moment = || match b.documents {
                Some((_, basis)) => {
                    reader.since(basis).ok_or_else(|| Error::new(code::LANE_FULL, "backup admission changed"))
                }
                None => reader.prefix().map(|now| (now, 0)),
            };
            let (before, later) = moment()?;
            if let Some(order) = before.pending_note {
                // An invalid clock can prevent a Store::note call altogether.
                // Never silently declare the pending write absent or wait forever.
                let since = match waiting {
                    Some((same, since)) if same == order => since,
                    _ => waiting.insert((order, std::time::Instant::now())).1,
                };
                if since.elapsed() >= std::time::Duration::from_secs(2) {
                    return Err(Error::new(
                        code::LANE_FULL,
                        format!("waiting for note of action {order}, retry backup"),
                    ));
                }
                notify_pending_note(order);
                std::thread::sleep(std::time::Duration::from_millis(2));
                continue;
            }
            waiting = None;
            let inventory: Option<Box<dyn Input + 'a>> = match b.workspace {
                Some(bytes) => Some(Box::new(io::Cursor::new(bytes))),
                None if b.documents.is_some() => {
                    check(optional(INVENTORY)?.is_none(), "pin the workspace with the open documents")?;
                    None
                }
                None => optional(INVENTORY)?,
            };
            let mut notes = optional(NOTES)?;
            let notes_end = match &mut notes {
                Some(f) => f.seek(SeekFrom::End(0)).map_err(storage)?,
                None => 0,
            };
            let mut disclosure =
                Disclosure { given: matches!(b.drafts, Drafts::Given(_)), complete: b.complete, ..Default::default() };
            let mut handed = vec![];
            if let Some(mut file) = optional(HANDED)? {
                let end = file.seek(SeekFrom::End(0)).map_err(storage)?.saturating_sub(later);
                let start = end.saturating_sub(evidence::LIMIT as u64 + 1);
                let bytes = slice(&mut *file, start, (end - start) as usize)?;
                // The extra byte distinguishes a complete first line from a suffix.
                let tail = if end > evidence::LIMIT as u64 {
                    bytes.iter().position(|&b| b == b'\n').map_or(&[][..], |i| &bytes[i + 1..])
                } else {
                    &bytes
                };
                let (lines, unknown) = evidence::filtered(tail, job)?;
                handed = lines;
                if unknown || end > evidence::LIMIT as u64 {
                    disclosure.omitted.insert(UNKNOWN_HANDED.into());
                }
            }
            let (mut saves, mut saves_items) = (None, Vec::new());
            if cache_hit {
                let c = cache.as_deref().unwrap();
                for name in &c.root_omitted {
                    disclosure.omit(name.clone());
                }
                if c.has_saves {
                    if let Some(root) = &root {
                        saves = Some(b.disk.hold(&root.path().join("saves"), false).map_err(storage)?);
                    }
                    saves_items = files.names("saves").map_err(storage)?;
                }
            } else {
                let mut root_omitted = Vec::new();
                let mut watched = Vec::new();
                if let Some(root) = &root {
                    watched.push(root.path().to_path_buf());
                    watched.push(root.path().join("objects"));
                }
                for name in files.names("").map_err(storage)? {
                    job.check()?;
                    match name.as_str() {
                        JOURNAL | NOTES | HANDED | INVENTORY | "lock" | "objects" | "previous" | "secret"
                        | "private" | "permissions" | "timer" => (),
                        "saves" | "start" => {
                            if let Some(root) = &root {
                                let p = root.path().join(&name);
                                watched.push(p.clone());
                                let dir = b.disk.hold(&p, false).map_err(storage)?;
                                if name == "saves" {
                                    saves = Some(dir);
                                }
                            }
                            let items = files.names(&name).map_err(storage)?;
                            if name == "saves" {
                                saves_items = items;
                                continue;
                            }
                            for item in items.into_iter().filter(|i| !matches!(i.as_str(), "journal" | "lock")) {
                                if let (true, Ok(objs)) = (item == "objects", files.names("start/objects")) {
                                    if let Some(root) = &root {
                                        watched.push(root.path().join("start").join("objects"));
                                    }
                                    for o in objs.into_iter().filter(|o| !object_name(o)) {
                                        let omitted = format!("start/objects/{o}");
                                        root_omitted.push(omitted.clone());
                                        disclosure.omit(omitted);
                                    }
                                } else {
                                    let omitted = format!("start/{item}");
                                    root_omitted.push(omitted.clone());
                                    disclosure.omit(omitted);
                                }
                            }
                        }
                        _ => {
                            root_omitted.push(name.clone());
                            disclosure.omit(name);
                        }
                    }
                }
                if let Some(c) = cache.as_deref_mut() {
                    c.record(&watched, root_omitted, saves.is_some());
                }
            }
            let (mut documents, mut carried_sel, at) =
                (b.documents.map(|(s, _)| Cow::Borrowed(s)), None, root.as_ref().map_or(folder, |r| r.path()));
            let drafts: Option<Box<dyn Input + 'a>> = match b.drafts {
                _ if documents.is_some() => {
                    let ft = saves
                        .as_ref()
                        .and_then(|_| crate::documents::generation::folder_tabs(reader, b, at, job.stop).ok());
                    carried_sel = ft.filter(|(t, _, _)| t.as_ref() == documents.as_deref()).and_then(|(_, _, sel)| sel);
                    None
                }
                Drafts::Given(bytes) => Some(Box::new(io::Cursor::new(bytes))),
                Drafts::Folder if saves.is_some() => {
                    let (tabs, raw, sel) = crate::documents::generation::folder_tabs(reader, b, at, job.stop)?;
                    carried_sel = sel;
                    if let Some(tabs) = tabs {
                        documents = Some(Cow::Owned(tabs));
                        let mut matching = None;
                        if let Some(expected) = raw {
                            if let Ok(Some(mut file)) = optional(LOG) {
                                let n = file.seek(SeekFrom::End(0)).map_err(storage)?;
                                if n <= codec::bounds("record_stored").1 {
                                    let data = slice(&mut *file, 0, n as usize)?;
                                    let same = |tabs| crate::documents::generation::same_texts(&data, tabs);
                                    if sha256_hex(&data) == expected && documents.as_deref().is_some_and(same) {
                                        matching = Some(Box::new(io::Cursor::new(data)) as Box<dyn Input>);
                                        documents = None;
                                    }
                                }
                            }
                        }
                        matching
                    } else {
                        optional(LOG)?
                    }
                }
                Drafts::Folder if files.root().is_none() => optional(LOG)?,
                Drafts::Folder => None,
            };
            let log_ok = drafts.is_some() || documents.is_some() || disclosure.given;
            let num_ok = root
                .as_ref()
                .and_then(|r| c600_platform::legacy::entry_metadata(&r.path().join("saves/numbered")).ok())
                .is_some_and(|m| m.regular && !m.link && m.size == 0);
            for item in saves_items {
                let in_sel = carried_sel
                    .as_deref()
                    .is_some_and(|s| item == "recovery.json" || item == s || (item == "numbered" && num_ok));
                // [`Source::pictures`] looks into the folder of the pictures.
                if !((item == "session.c600log" && log_ok) || in_sel || item == "pictures") {
                    disclosure.omit(format!("saves/{item}"));
                }
            }
            let (prefix, since) = moment()?;
            if before.end == prefix.end
                && before.notes_revision == prefix.notes_revision
                && prefix.pending_note.is_none()
                && later == since
            {
                held.extend(saves);
                return Ok(Self {
                    documents,
                    catalogue: Vec::new(),
                    handed,
                    files,
                    root,
                    _held: held,
                    journal,
                    inventory,
                    notes,
                    notes_end,
                    prefix,
                    drafts,
                    disclosure,
                    named: BTreeSet::new(),
                    with_pictures: true,
                });
            }
        }
    }
    fn object(&self, b: &Backup<'_>, name: &str) -> Result<Vec<u8>> {
        let mut file = self.files.open(&format!("objects/{name}"), b.disk.single()).map_err(|e| {
            if e.kind() == io::ErrorKind::NotFound {
                bad(format!("missing record object {name}"))
            } else {
                storage(e)
            }
        })?;
        let n = file.seek(SeekFrom::End(0)).map_err(storage)?;
        codec::charge("record_decoded", n.into()).map_err(refusal)?;
        slice(&mut *file, 0, n as usize)
    }
    // One preparation path for the live meter and the actual writer. The native
    // reader charges *stored* bytes. Large logs contribute their documents only.
    fn prepare(&mut self, b: &Backup<'_>, s: &mut Scan, job: &Job<'_>) -> Result<()> {
        s.drafts = None;
        check(!s.needs_inventory || self.inventory.is_some(), "missing session inventory")?;
        if let Some(file) = &mut self.inventory {
            job.check()?;
            let n = file.seek(SeekFrom::End(0)).map_err(storage)?;
            inventory::size(n as usize)?;
            let (data, detached, omitted) = s.inventory(b, &slice(&mut **file, 0, n as usize)?)?;
            if omitted {
                self.disclosure.omitted.insert(LOCAL.into());
            }
            if detached {
                self.disclosure.omitted.insert(DETACHED.into());
            }
            self.inventory = Some(Box::new(io::Cursor::new(data)));
        }
        if let Some(file) = &mut self.drafts {
            job.check()?;
            let n = file.seek(SeekFrom::End(0)).map_err(storage)?;
            codec::charge("record_stored", n.into()).map_err(refusal)?;
            let data = slice(&mut **file, 0, n as usize)?;
            let log = crate::documents::generation::read_log(&data)?;
            let known = |d: &c600_log::OpenDocument| c600_command::DocumentKind::named(&d.kind).is_some();
            let whole = log.as_ref().is_some_and(|log| log.documents.iter().all(known));
            if !whole && matches!(b.drafts, Drafts::Folder) {
                // The solve is backed up without what does not read, which stays in its folder and is told as left out.
                self.disclosure.omit(LOG.into());
                (self.documents, self.drafts) = (log.map(|log| Cow::Owned(Snapshot::known(log).0)), None);
            } else {
                let log = log.ok_or_else(|| bad("unreadable session drafts"))?;
                self.named = pictures::named(log.documents.iter().map(|d| (d.kind.as_str(), &d.contents[..])));
                s.notebooks = pictures::has_notebook(&log);
                if !s.drafts(&log)? || n > b.limit("record_decoded") {
                    self.documents = Some(Cow::Owned(Snapshot::from_log(log)?));
                    self.drafts = None;
                }
            }
        }
        if let Some(docs) = &mut self.documents {
            if docs.preferences.is_some() && docs.to_mut().filter_settings() {
                self.disclosure.omitted.insert(LOCAL.into());
            }
            self.catalogue = docs.catalogue(job, b.piece_size())?;
            s.drafts = Some(docs.tabs.len() as u64);
            self.disclosure.documents = true;
            self.disclosure.given = true;
            self.named = pictures::named_in(&docs.tabs);
            s.notebooks = docs.has_notebook();
            if docs.tabs.iter().any(|d| d.name.is_some()) {
                self.disclosure.omitted.insert(DETACHED.into());
            }
        }
        Ok(())
    }
    fn plan(&mut self, b: &Backup<'_>, job: &mut Job<'_>) -> Result<(Plan, Json)> {
        let mut plan = Plan::default();
        let mut s = Scan::new();
        let mut at = 0;
        let mut index = 0;
        while at < self.prefix.end {
            job.check()?;
            let bytes = journal::member(
                &mut *self.journal,
                self.prefix.end - at,
                b.chunk.min(b.limit("record_decoded") as usize),
            )
            .map_err(|e| bad(format!("journal frame at {at}: {e}")))?;
            b.charge("record_decoded", bytes.len() as u64)?;
            s.frames(b, &bytes, job, &mut |name| self.object(b, name))?;
            plan.capture(b, Part::new(JOURNAL, index, at), &bytes, job)?;
            index += 1;
            at += bytes.len() as u64;
        }
        digest(
            s.prefix.digests.clone().finish() == self.prefix.digests.clone().finish(),
            "source differs from settled journal",
        )?;
        for name in self.files.names("objects").map_err(storage)? {
            job.check()?;
            if !s.objects.contains_key(&name) && !object_name(&name) {
                self.disclosure.omit(format!("objects/{name}"));
            }
        }
        for name in s.objects.keys() {
            job.check()?;
            let bytes = self.object(b, name)?;
            s.object(b, name, &bytes)?;
            plan.capture(b, Part::new(OBJECT, 0, 0), &bytes, job)?;
        }
        self.prepare(b, &mut s, job)?;
        plan.disclosure = std::mem::take(&mut self.disclosure);
        if !self.handed.is_empty() {
            plan.capture(b, Part::new(HANDED, 0, 0), &self.handed, job)?;
        }
        if let Some(docs) = &self.documents {
            docs.parts(&self.catalogue, b.piece_size(), |i, tab, offset, data| {
                let mut p = Part::new(DOCUMENTS, i, offset as u64);
                p.tab = tab;
                plan.capture(b, p, &documents::part(i, data), job)
            })?;
        }
        if let Some(file) = &mut self.inventory {
            job.check()?;
            let n = file.seek(SeekFrom::End(0)).map_err(storage)?;
            b.charge("record_decoded", n)?;
            inventory::size(n as usize)?;
            let bytes = slice(&mut **file, 0, n as usize)?;
            plan.capture(b, Part::new(INVENTORY, 0, 0), &bytes, job)?;
        }
        if let Some(file) = &mut self.drafts {
            job.check()?;
            let n = file.seek(SeekFrom::End(0)).map_err(storage)?;
            b.charge("record_decoded", n)?;
            let bytes = slice(&mut **file, 0, n as usize)?;
            plan.capture(b, Part::new(DRAFTS, 0, 0), &bytes, job)?;
        }
        if let Some(file) = &mut self.notes {
            Self::notes(file.as_mut(), self.notes_end, &mut s, &mut plan, b, job)?;
        }
        let used = pictures::Used {
            members: plan.parts.len() as u64,
            stored: plan.stored + plan.framing,
            decoded: plan.decoded,
        };
        let mut disclosure = std::mem::take(&mut plan.disclosure);
        self.pictures(b, (used, s.events.len() as u64, true), &mut disclosure, job, &mut |i, _, bytes, job| {
            plan.capture(b, Part::new(PICTURES, i, 0), bytes, job)
        })?;
        plan.disclosure = disclosure;
        let manifest = plan.manifest(b, &s);
        b.digits(&manifest)?;
        let wire = canonical(&manifest);
        b.charge("json_depth", codec::depth(&wire) as u64)?;
        plan.totals(b, wire.len() as u64)?;
        Ok((plan, manifest))
    }
    fn read_notes(file: &mut dyn Input, pos: &mut u64, end: u64, s: &mut Scan, job: &Job<'_>) -> Result<()> {
        // Ignore malformed, oversized, foreign and ambiguous lines just as Inner::notes does.
        let limit = end.min((NOTE_BYTES * (s.events.len() + 1)) as u64);
        if *pos >= limit {
            return Ok(());
        }
        file.seek(SeekFrom::Start(*pos)).map_err(storage)?;
        let mut input = BufReader::new(file.take(limit - *pos));
        let mut at = *pos;
        let mut buf = Vec::new();
        while at < limit {
            job.check()?;
            buf.clear();
            let n = (&mut input).take(NOTE_BYTES as u64 + 1).read_until(b'\n', &mut buf).map_err(storage)?;
            check(n > 0, "truncated source notes")?;
            if let Some(line) = buf.strip_suffix(b"\n") {
                s.note(line, at, false)?;
            } else if n <= NOTE_BYTES {
                s.note(&buf, at, false)?;
            } else {
                while at + (n as u64) < limit {
                    job.check()?;
                    buf.clear();
                    let more = (&mut input).take(CHUNK as u64).read_until(b'\n', &mut buf).map_err(storage)?;
                    check(more > 0, "truncated long note")?;
                    at += more as u64;
                    if buf.ends_with(b"\n") {
                        break;
                    }
                }
            }
            at += n as u64;
            *pos = at;
        }
        Ok(())
    }
    fn notes(
        file: &mut dyn Input,
        end: u64,
        s: &mut Scan,
        plan: &mut Plan,
        b: &Backup<'_>,
        job: &mut Job<'_>,
    ) -> Result<()> {
        let mut pos = 0;
        Self::read_notes(file, &mut pos, end, s, job)?;
        let mut p = Part::new(NOTES, 0, 0);
        let mut size = 0;
        for span in s.events.iter().filter(|e| !e.duplicate).filter_map(|e| e.note) {
            if size + span.1 + 1 > CHUNK && !p.lines.is_empty() {
                let bytes = lines(file, &p.lines)?;
                let next = p.index + 1;
                plan.capture(b, p, &bytes, job)?;
                p = Part::new(NOTES, next, 0);
                size = 0;
            }
            p.lines.push(span);
            size += span.1 + 1;
        }
        if !p.lines.is_empty() {
            let bytes = lines(file, &p.lines)?;
            plan.capture(b, p, &bytes, job)?;
        }
        Ok(())
    }
    fn emit(
        &mut self,
        b: &Backup<'_>,
        plan: &Plan,
        manifest: &Json,
        out: &mut dyn Stream,
        job: &mut Job<'_>,
    ) -> Result<()> {
        let mut directory = zip::Directory::default();
        let mut write = |name: &str, bytes: &[u8]| -> Result<()> {
            let header = directory.push(name, bytes.len() as u32, crc32(bytes));
            out.write_all(&header).and_then(|_| out.write_all(bytes)).map_err(storage)
        };
        job.report(Phase::Write, 0)?;
        write(MANIFEST, &canonical(manifest))?;
        job.report(Phase::Write, 1)?;
        for (i, (name, p)) in plan.parts.iter().enumerate() {
            let size = count(p.blob(), "decoded_bytes")? as usize;
            let bytes = match p.role.as_str() {
                JOURNAL => slice(self.journal.as_mut(), p.offset, size)?,
                OBJECT => self.object(b, p.decoded())?,
                HANDED => self.handed.clone(),
                DOCUMENTS => {
                    let data = if p.index == 0 {
                        &self.catalogue[..]
                    } else {
                        let data = &self.documents.as_ref().unwrap().tabs[p.tab].contents;
                        &data[p.offset as usize..][..size - 12]
                    };
                    documents::part(p.index, data)
                }
                DRAFTS => slice(self.drafts.as_mut().unwrap().as_mut(), 0, size)?,
                INVENTORY => slice(self.inventory.as_mut().unwrap().as_mut(), 0, size)?,
                NOTES => lines(self.notes.as_mut().unwrap().as_mut(), &p.lines)?,
                PICTURES => self.planned_picture(b, p.decoded())?,
                _ => unreachable!(),
            };
            let (reference, stored) = codec::store_blob(&bytes);
            digest(reference == *p.blob(), "source member changed during backup")?;
            write(name, &stored)?;
            job.report(Phase::Write, i + 2)?;
        }
        out.write_all(&directory.finish()).map_err(storage)?;
        out.sync().map_err(storage)
    }
}

fn member_name(name: &str) -> &str {
    if name.strip_prefix("objects/").is_some_and(object_name) || inventory::leaf(name) == Some(name) {
        name
    } else {
        "[nonportable name]"
    }
}
fn header(
    file: &mut dyn Stream,
    dir: &mut zip::Directory,
    expected: &str,
    seen: &mut BTreeSet<String>,
) -> Result<(u32, u32)> {
    let mut header = [0; 30];
    exact(file, &mut header, "local header")?;
    check(&header[..4] != b"PK\x01\x02", "missing ZIP member")?;
    let (length, size, crc) = zip::local_fields(&header);
    check(length <= 72, "over-long ZIP member name")?;
    let mut name = vec![0; length];
    exact(file, &mut name, "member name")?;
    let name = String::from_utf8(name).map_err(|_| bad("invalid member name"))?;
    check(seen.insert(name.clone()), "duplicate ZIP member")?;
    if name != expected {
        if !name.strip_prefix("objects/").is_some_and(object_name) {
            return Err(bad(format!("foreign ZIP member {}", member_name(&name))));
        }
        return Err(bad(format!("missing or reordered ZIP member {expected}")));
    }
    let canonical = dir.push(&name, size, crc);
    check(canonical[..30] == header, "invalid ZIP local header")?;
    Ok((size, crc))
}
impl Plan {
    fn read(b: &Backup<'_>, file: &mut dyn Stream, job: &mut Job<'_>, phase: Phase) -> Result<(Self, Json)> {
        let len = file.seek(SeekFrom::End(0)).map_err(storage)?;
        b.charge("bundle_stored", len)?;
        file.rewind().map_err(storage)?;
        let mut dir = zip::Directory::default();
        let mut seen = BTreeSet::new();
        let (n, crc) = header(file, &mut dir, MANIFEST, &mut seen)?;
        b.manifest_charge(n.into())?;
        b.charge("record_stored", n.into())?;
        b.charge("record_decoded", n.into())?;
        b.charge("bundle_decoded", n.into())?;
        let mut bytes = vec![0; n as usize];
        exact(file, &mut bytes, "manifest")?;
        digest(crc32(&bytes) == crc, "manifest CRC")?;
        b.charge("json_depth", codec::depth(&bytes) as u64)?;
        let manifest = codec::read_canonical(&bytes).map_err(refusal)?;
        b.digits(&manifest)?;
        check(manifest.get("format").and_then(Json::as_text) == Some(KIND), "foreign manifest")?;
        let version = match manifest.get("version") {
            Some(Json::Int(version)) if VERSIONS.contains(version) => *version,
            _ => return Err(Error::new(VERSION, "backup version")),
        };
        let legacy = version == VERSIONS[0];
        identity(manifest.get("identity") == Some(&as_json(&identity_json(&b.kernel.identity()))), "manifest model")?;
        let payload = manifest.get("payload").ok_or_else(|| bad("missing payload"))?;
        identity(payload.get("menu") == Some(&b.menu()), "manifest menu identity or order")?;
        let Some(Json::List(members)) = payload.get("members") else { return Err(bad("missing manifest members")) };
        b.charge("bundle_members", members.len() as u64)?;
        job.report(phase, 1)?;
        let mut plan = Plan { disclosure: Disclosure::read(payload, legacy)?, ..Default::default() };
        for row in members {
            job.check()?;
            let field = |key| row.get(key).and_then(Json::as_text).ok_or_else(|| bad("member descriptor"));
            let name = field("name")?;
            let role = field("role")?;
            if !(matches!(role, JOURNAL | OBJECT | INVENTORY | NOTES | DRAFTS)
                || !legacy && matches!(role, HANDED | DOCUMENTS | PICTURES))
            {
                return Err(bad(format!("foreign member {} ({})", member_name(name), member_name(role))));
            }
            let blob = row.get("blob").ok_or_else(|| bad("missing BlobRef"))?;
            let hash = |key| {
                blob.get(key)
                    .filter(|r| matches!(r,Json::Object(m) if m.len()==2))
                    .and_then(sha_of)
                    .filter(|h| object_name(h))
                    .ok_or_else(|| bad("invalid member digest"))
            };
            let stored = hash("stored")?;
            hash("decoded")?;
            check(name.len() <= 72, "over-long member name")?;
            digest(name.strip_prefix("objects/") == Some(stored), "member digest name")?;
            if let Some((last, _)) = plan.parts.last_key_value() {
                check(!plan.parts.contains_key(name), "duplicate member descriptor")?;
                check(last.as_str() < name, "reordered member descriptors")?;
            }
            let (size, crc) = header(file, &mut dir, name, &mut seen)?;
            digest(count(blob, "stored_bytes")? == size as u64, "member stored byte count")?;
            let raw = count(blob, "decoded_bytes")?;
            let encoding = if raw > codec::RAW_MEMBER_MAX as u64 { codec::GZIP_PROFILE } else { "raw" };
            check(blob.get("encoding").and_then(Json::as_text) == Some(encoding), "member encoding")?;
            let offset = file.stream_position().map_err(storage)?;
            let mut p = Part::new(role, count(row, "index")?, offset);
            p.blob = Some(blob.clone());
            p.crc = crc;
            plan.add(b, name.to_owned(), p)?;
            b.charge("bundle_decoded", plan.decoded + u64::from(n))?;
            check(offset + u64::from(size) <= len, "truncated member data")?;
            file.seek(SeekFrom::Current(size.into())).map_err(storage)?;
        }
        let expected = plan.totals(b, n.into())?;
        if len > expected {
            let mut marker = [0; 4];
            exact(file, &mut marker, "directory")?;
            if marker == *b"PK\x03\x04" {
                let mut header = [0; 30];
                header[..4].copy_from_slice(&marker);
                exact(file, &mut header[4..], "surplus ZIP member")?;
                let (len, _, _) = zip::local_fields(&header);
                check(len <= 72, "over-long surplus member name")?;
                let mut name = vec![0; len];
                exact(file, &mut name, "surplus member name")?;
                return Err(bad(format!(
                    "surplus ZIP member {}",
                    member_name(std::str::from_utf8(&name).unwrap_or(""))
                )));
            }
            return Err(bad("trailing ZIP bytes"));
        }
        check(len == expected, "truncated ZIP directory")?;
        let directory = dir.finish();
        let mut actual = vec![0; directory.len()];
        exact(file, &mut actual, "central directory")?;
        check(actual == directory, "ZIP directory disagreement")?;
        Ok((plan, manifest))
    }
    fn verify(
        &self,
        b: &Backup<'_>,
        file: &mut dyn Stream,
        manifest: &Json,
        mut stage: Option<&mut Stage<'_>>,
        job: &mut Job<'_>,
        phase: Phase,
        mut recovery: Option<&mut dyn Input>,
    ) -> Result<(Snapshot, bool)> {
        let mut s = Scan { earlier: Some(Stacks::default()), ..Scan::new() };
        let mut omitted = false;
        let mut parts: Vec<_> = self.parts.values().collect();
        parts.sort_by_key(|p| {
            (
                match p.role.as_str() {
                    JOURNAL => 0,
                    OBJECT => 1,
                    NOTES => 2,
                    PICTURES => 4,
                    _ => 3,
                },
                p.index,
            )
        });
        let values: BTreeMap<_, _> = parts.iter().filter(|p| p.role == OBJECT).map(|p| (p.decoded(), *p)).collect();
        let mut next: BTreeMap<&str, u64> = BTreeMap::new();
        let mut objects = BTreeSet::new();
        let mut note_bytes = 0;
        let mut docs = documents::Decoder::default();
        let mut named: Option<BTreeSet<String>> = None;
        for (i, p) in parts.into_iter().enumerate() {
            job.check()?;
            let index = next.entry(&p.role).or_default();
            if p.role == OBJECT {
                check(p.index == 0 && objects.insert(p.decoded()), "duplicate record object")?;
            } else {
                check(p.index == *index, "duplicate or missing logical member")?;
            }
            *index += 1;
            let stored = slice(file, p.offset, count(p.blob(), "stored_bytes")? as usize)?;
            digest(crc32(&stored) == p.crc, "member CRC")?;
            let mut bytes = codec::read_blob(p.blob(), &stored).map_err(refusal)?;
            drop(stored);
            let name = match p.role.as_str() {
                JOURNAL => {
                    if let Some(input) = recovery.as_mut() {
                        let mut live = vec![0; bytes.len()];
                        exact(*input, &mut live, "selected journal prefix")?;
                        digest(live == bytes, "foreign recovery journal")?;
                    }
                    s.frames(b, &bytes, job, &mut |name| {
                        let p = values.get(name).ok_or_else(|| bad("missing record object"))?;
                        let stored = slice(file, p.offset, count(p.blob(), "stored_bytes")? as usize)?;
                        codec::read_blob(p.blob(), &stored).map_err(refusal)
                    })?;
                    JOURNAL.to_owned()
                }
                OBJECT => {
                    s.object(b, p.decoded(), &bytes)?;
                    format!("objects/{}", sha256_hex(&bytes))
                }
                NOTES => {
                    check(!bytes.is_empty() && bytes.ends_with(b"\n"), "incomplete notes member")?;
                    for line in bytes[..bytes.len() - 1].split(|&c| c == b'\n') {
                        s.note(line, note_bytes, true)?;
                        note_bytes += line.len() as u64 + 1;
                    }
                    check(
                        note_bytes <= (NOTE_BYTES * (s.events.len() + 1)) as u64,
                        "notes exceed the journal reader's bound",
                    )?;
                    NOTES.to_owned()
                }
                HANDED => {
                    check(
                        p.index == 0 && !bytes.is_empty() && bytes.len() <= evidence::LIMIT,
                        "invalid handed evidence size",
                    )?;
                    let (lines, unknown) = evidence::filtered(&bytes, job)?;
                    check(!unknown && lines == bytes, "unknown or nonportable handed evidence")?;
                    HANDED.to_owned()
                }
                DOCUMENTS => {
                    check(self.disclosure.documents, "unexpected document snapshot")?;
                    docs.push(&bytes, recovery.is_some())?;
                    DOCUMENT_FILE.to_owned()
                }
                DRAFTS => {
                    check(p.index == 0 && !self.disclosure.documents, "duplicate drafts")?;
                    let log = c600_log::read(&bytes).map_err(|_| bad("invalid drafts"))?;
                    named = Some(pictures::named(log.documents.iter().map(|d| (d.kind.as_str(), &d.contents[..]))));
                    s.notebooks = pictures::has_notebook(&log);
                    if !s.drafts(&log)? {
                        check(self.disclosure.legacy, "nonportable draft metadata")?;
                        let mut snapshot = Snapshot::from_log(log)?;
                        omitted |= snapshot.filter_settings();
                        let catalog = snapshot.catalogue(job, b.piece_size())?;
                        snapshot.parts(&catalog, b.piece_size(), |i, _, _, data| {
                            job.check()?;
                            if let Some(dest) = &mut stage {
                                dest.member(DOCUMENT_FILE, &documents::part(i, data), &s)?;
                            }
                            Ok(())
                        })?;
                        job.report(phase, i + 2)?;
                        continue;
                    }
                    LOG.to_owned()
                }
                INVENTORY => {
                    check(p.index == 0, "duplicate inventory")?;
                    let (data, detached, filtered) = s.inventory(b, &bytes)?;
                    omitted |= filtered;
                    if !self.disclosure.legacy {
                        check(
                            data == bytes && (!detached || self.disclosure.omitted.contains(DETACHED)),
                            "nonportable inventory",
                        )?;
                    }
                    bytes = data;
                    INVENTORY.to_owned()
                }
                PICTURES => {
                    let named = named.get_or_insert_with(|| pictures::named_in(&docs.snapshot.tabs));
                    check(named.remove(p.decoded()), "a picture that no document names")?;
                    if let Some(dest) = stage.as_mut().filter(|_| p.index == 0) {
                        dest.directory(pictures::FOLDER)?;
                    }
                    format!("{}/{}", pictures::FOLDER, p.decoded())
                }
                _ => unreachable!(),
            };
            if let Some(dest) = &mut stage {
                dest.member(&name, &bytes, &s)?
            }
            job.report(phase, i + 2)?;
        }
        check(s.frames > 0, "missing journal")?;
        check(objects.len() == s.objects.len(), "missing record object")?;
        check(!s.needs_inventory || next.contains_key(INVENTORY), "missing session inventory")?;
        if self.disclosure.documents {
            docs.finish()?;
            check(
                !docs.snapshot.tabs.iter().any(|d| d.name.is_some()) || self.disclosure.omitted.contains(DETACHED),
                "missing document detachment",
            )?;
            s.drafts = Some(docs.snapshot.tabs.len() as u64);
            s.notebooks = docs.snapshot.has_notebook();
        }
        check(!self.disclosure.given || s.drafts.is_some(), "missing supplied drafts")?;
        let named = named.unwrap_or_else(|| pictures::named_in(&docs.snapshot.tabs));
        check(
            named.is_empty() != self.disclosure.omitted.contains(pictures::LEFT_OUT),
            "a picture is missing without a word, or is said to be",
        )?;
        let payload = manifest.get("payload").unwrap();
        // The copy of an earlier build is whole when it names the place that such a build counted.
        if let Some(earlier) = s.earlier.take().filter(|earlier| payload.get("saved") == Some(&s.place(earlier))) {
            s.stacks = earlier;
        }
        let actual = self.manifest(b, &s);
        if let Some(Json::Object(fields)) = actual.get("payload") {
            for (key, value) in fields {
                if payload.get(key) != Some(value) {
                    return Err(bad(format!("manifest {key} disagrees with journal or member count")));
                }
            }
        }
        check(actual == *manifest, "manifest fields")?;
        if let Some(dest) = stage {
            dest.finish()?
        }
        job.check()?;
        Ok((docs.snapshot, omitted))
    }
}

/// Only caller-created empty directories are admitted. Remove only names we created.
/// In particular a failure to create a file never makes someone else's file ours.
struct Stage<'a> {
    disk: &'a dyn BackupDisk,
    owner: Option<&'a Fresh>,
    root: PathBuf,
    made: Vec<(PathBuf, bool)>,
    journal: Option<Box<dyn Stream>>,
    notes: Option<Box<dyn Stream>>,
    documents: Option<Box<dyn Stream>>,
    document_hash: Option<c600_digest::Sha256>,
    held: Vec<Box<dyn Folder>>,
    first: Option<Vec<u8>>,
}
impl<'a> Stage<'a> {
    fn start(disk: &'a dyn BackupDisk, root: &Path) -> Result<Self> {
        let held = vec![disk.hold(root, true).map_err(|e| bad(format!("staging folder: {e}")))?];
        let root = held[0].path().to_owned();
        Ok(Self {
            disk,
            owner: None,
            made: vec![(root.clone(), true)],
            root,
            journal: None,
            notes: None,
            documents: None,
            document_hash: None,
            held,
            first: None,
        })
    }
    fn owned(disk: &'a dyn BackupDisk, fresh: &'a Fresh) -> Result<Self> {
        fresh.begin_restore().map_err(storage)?;
        fresh.folder("objects").map_err(storage)?;
        Ok(Self {
            disk,
            owner: Some(fresh),
            root: fresh.path(),
            made: vec![],
            journal: None,
            notes: None,
            documents: None,
            document_hash: None,
            held: vec![],
            first: None,
        })
    }
    fn setup(&mut self) -> Result<()> {
        // The raw extraction API has no .new sibling. Use the existing
        // admission mark until all members, checks and barriers are complete.
        self.write("creating", &[])?;
        self.directory("objects")?;
        self.write(crate::disk::LOCK, &[])
    }
    fn directory(&mut self, name: &str) -> Result<()> {
        if let Some(fresh) = self.owner {
            return fresh.folder(name).map_err(storage);
        }
        let path = self.root.join(name);
        self.disk.mkdir(&path).map_err(storage)?;
        self.made.push((path.clone(), true));
        self.held.push(self.disk.hold(&path, false).map_err(storage)?);
        Ok(())
    }
    fn member(&mut self, name: &str, bytes: &[u8], s: &Scan) -> Result<()> {
        if name == JOURNAL && self.first.is_none() {
            let payload = journal::whole(bytes).ok_or_else(|| bad("missing genesis"))?;
            self.first = Some(bytes[..payload.len() + journal::FRAMING].to_vec());
        }
        if name == DOCUMENT_FILE {
            self.document_hash.get_or_insert_with(Default::default).update(bytes);
        }
        if name == LOG || name == DOCUMENT_FILE && bytes.starts_with(&0u64.to_le_bytes()) {
            self.directory("saves")?
        }
        if s.opening && name.strip_prefix("objects/") == Some(s.start.as_str()) {
            // A standalone session.new always has its own genesis checkpoint.
            // Never use a previous solve (or an unverified start) as input.
            self.directory("start")?;
            self.directory("start/objects")?;
            self.write("start/lock", &[])?;
            let first = self.first.take().ok_or_else(|| bad("missing genesis frame"))?;
            self.write("start/journal", &first)?;
            self.write(&format!("start/{name}"), bytes)?;
        }
        self.write(name, bytes)
    }
    fn write(&mut self, name: &str, bytes: &[u8]) -> Result<()> {
        if let Some(fresh) = self.owner {
            return match name {
                JOURNAL | NOTES | DOCUMENT_FILE => fresh.piece(name, bytes),
                _ => fresh.file(name, bytes),
            }
            .map_err(storage);
        }
        let slot = match name {
            JOURNAL => Some(&mut self.journal),
            NOTES => Some(&mut self.notes),
            DOCUMENT_FILE => Some(&mut self.documents),
            _ => None,
        };
        let path = self.root.join(name);
        if let Some(slot) = slot {
            if let Some(file) = slot {
                return file.write_all(bytes).map_err(storage);
            }
            let mut file = self.disk.create(&path).map_err(storage)?;
            self.made.push((path, false));
            file.write_all(bytes).map_err(storage)?;
            *slot = Some(file);
        } else {
            let mut file = self.disk.create(&path).map_err(storage)?;
            self.made.push((path, false));
            file.write_all(bytes).and_then(|_| file.sync()).map_err(storage)?;
        }
        Ok(())
    }
    fn finish(&mut self) -> Result<()> {
        if let Some(hash) = self.document_hash.take() {
            let selection = crate::documents::generation::staged(hex(&hash.finish()));
            self.write("saves/recovery.json", &selection)?;
        }
        if let Some(fresh) = self.owner {
            return fresh.finish_restore().map_err(storage);
        }
        for f in [self.journal.take(), self.notes.take(), self.documents.take()].into_iter().flatten() {
            f.sync().map_err(storage)?
        }
        for folder in self.held.iter().rev() {
            self.disk.barrier(folder.path()).map_err(storage)?;
        }
        Ok(())
    }
    fn cleanup(&mut self, mut error: Error) -> Error {
        self.journal = None;
        self.notes = None;
        self.documents = None;
        self.held.clear();
        for (path, dir) in self.made.drain(..).rev() {
            if let Err(e) = self.disk.remove(&path, dir) {
                error.detail.push_str(&format!("; staging cleanup failed: {e}"));
                break;
            }
        }
        error
    }
}

/// A verified carrier in its one unfinished sibling. The host must replay the
/// read-only view, then reopen Built under lock before accepting a fresh epoch.
pub struct Staged {
    fresh: Fresh,
    manifest: Json,
}
impl Staged {
    pub fn manifest(&self) -> &Json {
        &self.manifest
    }
    pub fn view(&self) -> crate::command_store::SessionDisk {
        self.fresh.view("")
    }
    pub fn fail(self, error: Error) -> Error {
        Error { detail: self.fresh.fail(error.detail), ..error }
    }
    pub fn publish(self, decide: impl FnOnce() -> bool) -> std::result::Result<Built, NotOpen> {
        self.fresh
            .publish(|| {
                if decide() {
                    Ok(())
                } else {
                    Err(io::Error::new(io::ErrorKind::Interrupted, "restore stopped"))
                }
            })?
            .finish_restore()
    }
}

/// Only NotPublished permits an ordinary retry. Unknown requires reconciliation.
#[derive(Debug)]
#[must_use]
pub enum Publication {
    NotPublished(Error),
    Published(Json),
    DurabilityUncertain(Json, Error),
    Unknown(Error),
}

impl Backup<'_> {
    fn validate(&self) -> Result<()> {
        if let Some(m) = self.menu {
            identity(
                m.puzzle == Puzzle::Jumbling
                    && m.model_id == self.kernel.identity().model_id
                    && m.menu_id.as_deref().is_some_and(object_name)
                    && m.menu_order.as_deref().is_some_and(object_name)
                    && m.contract_rev.is_some(),
                "invalid pinned menu",
            )?;
        }
        Ok(())
    }
    fn read(&self, file: &mut dyn Stream, stage: Option<&mut Stage<'_>>, job: &mut Job<'_>) -> Result<Json> {
        self.validate()?;
        let phase = if stage.is_some() { Phase::Unpack } else { Phase::Verify };
        job.report(phase, 0)?;
        let (mut plan, mut manifest) = Plan::read(self, file, job, phase)?;
        let (_, omitted) = plan.verify(self, file, &manifest, stage, job, phase, None)?;
        if plan.disclosure.legacy {
            // Older manifests listed arbitrary local entries. Never pass those
            // strings on to the caller, even when the old archive is valid.
            for name in std::mem::take(&mut plan.disclosure.omitted) {
                plan.disclosure.omit(name);
            }
            if omitted {
                plan.disclosure.omitted.insert(LOCAL.into());
            }
            if plan.parts.values().any(|p| matches!(p.role.as_str(), INVENTORY | DRAFTS)) {
                plan.disclosure.omitted.insert(DETACHED.into());
            }
            if let Json::Object(top) = &mut manifest {
                if let Some(Json::Object(payload)) = top.get_mut("payload") {
                    payload.insert("excluded".into(), plan.disclosure.excluded());
                }
            }
        }
        Ok(manifest)
    }
    /// Read back a complete carrier, without creating a session.
    pub fn verify(&self, path: &Path, progress: &mut dyn FnMut(Progress), stop: &AtomicBool) -> Result<Json> {
        let mut file = self.disk.open(path).map_err(storage)?;
        self.read(file.as_mut(), None, &mut Job { progress, stop })
    }
    /// Capture a live store's settled prefix, write a new sibling, sync, verify, then replace.
    /// The destination must be outside the session. A post-rename durability error says so explicitly.
    pub fn write(
        &self,
        reader: &HistoryReader,
        folder: &Path,
        destination: &Path,
        progress: &mut dyn FnMut(Progress),
        stop: &AtomicBool,
    ) -> Result<Json> {
        match self.write_deciding(reader, folder, destination, progress, stop, || !stop.load(Ordering::Acquire)) {
            Publication::Published(manifest) => Ok(manifest),
            Publication::NotPublished(e) | Publication::DurabilityUncertain(_, e) | Publication::Unknown(e) => Err(e),
        }
    }
    /// Supply the job's one stop-or-publish decision. After it wins a later
    /// stop cannot revoke the rename, even if reporting or the barrier fails.
    pub fn write_deciding(
        &self,
        reader: &HistoryReader,
        folder: &Path,
        destination: &Path,
        progress: &mut dyn FnMut(Progress),
        stop: &AtomicBool,
        decide: impl FnOnce() -> bool,
    ) -> Publication {
        let mut job = Job { progress, stop };
        self.publish(reader, folder, destination, None, &mut job, decide).unwrap_or_else(Publication::NotPublished)
    }

    pub(crate) fn write_reserved(
        &self,
        reader: &HistoryReader,
        folder: &Path,
        reservation: (PathBuf, Box<dyn Folder>),
        progress: &mut dyn FnMut(Progress),
        stop: &AtomicBool,
        decide: impl FnOnce() -> bool,
    ) -> Publication {
        let (path, held) = reservation;
        self.publish(reader, folder, &path, Some(held), &mut Job { progress, stop }, decide)
            .unwrap_or_else(Publication::NotPublished)
    }

    // Only the document service can supply the fresh stream inside its locked
    // saves directory. No path argument can redirect a public backup there.
    pub(crate) fn checkpoint(
        &self,
        reader: &HistoryReader,
        folder: &Path,
        out: &mut dyn Stream,
        progress: &mut dyn FnMut(Progress),
        stop: &AtomicBool,
    ) -> Result<String> {
        self.validate()?;
        let mut job = Job { progress, stop };
        job.report(Phase::Capture, 0)?;
        let mut source = Source::open(self, reader, folder, &job, None)?;
        source.with_pictures = false;
        let (plan, manifest) = source.plan(self, &mut job)?;
        source.emit(self, &plan, &manifest, out, &mut job)?;
        digest(self.read(out, None, &mut job)? == manifest, "checkpoint readback")?;
        Ok(sha256_hex(&canonical(&manifest)))
    }

    /// A later epoch or later actions may follow this exact journal prefix.
    /// Only the selected texts are read back. The journal is never replaced.
    pub(crate) fn recover(
        &self,
        reader: &HistoryReader,
        path: &Path,
        commitment: Option<&str>,
        stop: &AtomicBool,
    ) -> Result<Snapshot> {
        self.validate()?;
        let mut job = Job { progress: &mut |_| {}, stop };
        job.check()?;
        let mut file = self.disk.open(path).map_err(storage)?;
        let (plan, manifest) = Plan::read(self, file.as_mut(), &mut job, Phase::Verify)?;
        if let Some(commitment) = commitment {
            digest(sha256_hex(&canonical(&manifest)) == commitment, "selected recovery digest")?;
        }
        check(plan.disclosure.documents && plan.disclosure.complete, "incomplete recovery generation")?;
        let mut journal = reader.source()?.open(JOURNAL, self.disk.single()).map_err(storage)?;
        plan.verify(self, file.as_mut(), &manifest, None, &mut job, Phase::Verify, Some(journal.as_mut()))
            .map(|(tabs, _)| tabs)
    }
    fn publish(
        &self,
        reader: &HistoryReader,
        folder: &Path,
        destination: &Path,
        reserved: Option<Box<dyn Folder>>,
        job: &mut Job<'_>,
        decide: impl FnOnce() -> bool,
    ) -> Result<Publication> {
        self.validate()?;
        job.report(Phase::Capture, 0)?;
        if !folder.as_os_str().is_empty() {
            let r = crate::fresh::resolved;
            let inside = r(destination)
                .and_then(|d| Ok(d.starts_with(r(folder)?)))
                .unwrap_or_else(|_| destination.starts_with(folder));
            check(!inside, "destination inside session")?;
        }
        let held = match reserved {
            Some(held) => held,
            None => self.disk.reserve(destination)?,
        };
        let parent = held.path();
        let destination = parent.join(destination.file_name().ok_or_else(|| bad("no destination name"))?);
        let mut source = Source::open(self, reader, folder, job, None)?;
        // Compare the two held, resolved names. A Windows disk's input path
        // need not use the verbatim prefix of the reserved parent.
        if let Some(root) = &source.root {
            check(!parent.starts_with(root.path()), "destination inside session")?;
        }
        let (plan, manifest) = source.plan(self, job)?;
        job.check()?;
        held.check().map_err(storage)?;
        let (tmp, mut out) = place::temporary(parent, |p| {
            if job.stop.load(Ordering::Acquire) {
                return Err(io::ErrorKind::Interrupted.into());
            }
            self.disk.create(p)
        })
        .map_err(|e| job.check().err().unwrap_or_else(|| storage(e)))?;
        let mut decision = Some(decide);
        let mut attempted = false;
        let mut replaced = false;
        // A failed rename may have moved the file and another writer may
        // already own its old name. Existence alone proves nothing.
        let stamp = || c600_platform::legacy::entry_metadata(&tmp);
        let created = match stamp() {
            Ok(c) => c,
            Err(e) => return (drop(out), _ = self.disk.remove(&tmp, false), Err(storage(e))).2,
        };
        let (mut verified, mut share_unconfirmed) = (None, false);
        let done = catch_unwind(AssertUnwindSafe(|| {
            source.emit(self, &plan, &manifest, out.as_mut(), job)?;
            let read = self.read(out.as_mut(), None, job)?;
            digest(read == manifest, "backup readback")?;
            verified = Some(stamp().map_err(storage)?);
            job.check()?;
            held.naming(&mut || {
                held.check().map_err(storage)?;
                let current = stamp().map_err(storage)?;
                check(
                    verified.is_some() && place::same_temp(&created, verified.as_ref(), &current),
                    "backup temporary file changed",
                )?;
                let decide = decision.take().ok_or_else(|| bad("repeated naming turn"))?;
                if !decide() {
                    return Err(Error::new(code::BY_USER, "session backup stopped"));
                }
                attempted = true;
                self.disk.replace(&tmp, &destination).map_err(storage)?;
                replaced = true;
                Ok(())
            })?;
            check(replaced, "missing naming turn")?;
            self.disk
                .barrier(parent)
                .inspect_err(|e| share_unconfirmed = c600_platform::no_directory_barrier(e))
                .and_then(|_| held.check())
                .map_err(storage)
        }))
        .unwrap_or_else(|_| Err(bad("backup worker interrupted")));
        // Open until it has its name: no other program's sweep takes it for a leftover ([`place::sweep_solve_temps`]).
        drop(out);
        if let Err(mut e) = done {
            if replaced {
                let ok_read = share_unconfirmed
                    && held.check().is_ok()
                    && self.verify(&destination, &mut |_| {}, &AtomicBool::new(false)).ok().as_ref() == Some(&manifest);
                let msg = if ok_read {
                    place::UNCONFIRMED_BARRIER
                } else {
                    "Backup replaced but folder durability is uncertain."
                };
                return Ok(Publication::DurabilityUncertain(manifest, Error::new(crate::types::code::DISK_FULL, msg)));
            }
            let ours = stamp().is_ok_and(|current| place::same_temp(&created, verified.as_ref(), &current));
            if attempted && !ours {
                return Ok(Publication::Unknown(Error::new(
                    code::COMMIT_FATE,
                    "Backup publication is uncertain. Check the destination before retrying.",
                )));
            }
            if !ours {
                e.detail.push_str(". The temporary file changed and was left alone.");
            } else if let Err(reason) = self.disk.remove(&tmp, false) {
                e.detail.push_str(&format!("; temporary cleanup failed: {reason}"))
            }
            return Err(e);
        }
        Ok(Publication::Published(manifest))
    }
    /// Consume a private builder, never an archive-supplied path or an externally
    /// chosen empty directory. No writable handle escapes into replay.
    pub fn stage(
        &self,
        path: &Path,
        fresh: Fresh,
        progress: &mut dyn FnMut(Progress),
        stop: &AtomicBool,
    ) -> Result<Staged> {
        let result = (|| {
            let mut job = Job { progress, stop };
            job.check()?;
            let mut stage = Stage::owned(self.disk, &fresh)?;
            let mut file = self.disk.open(path).map_err(storage)?;
            self.read(file.as_mut(), Some(&mut stage), &mut job)
        })();
        match result {
            Ok(manifest) => Ok(Staged { fresh, manifest }),
            Err(e) => Err(Error { detail: fresh.fail(e.detail), ..e }),
        }
    }
    /// Raw extraction for inspection. Restore uses stage so exclusion continues through replay.
    pub fn unpack(
        &self,
        path: &Path,
        empty: &Path,
        progress: &mut dyn FnMut(Progress),
        stop: &AtomicBool,
    ) -> Result<Json> {
        let mut stage = Stage::start(self.disk, empty)?;
        let result = (|| {
            let mut job = Job { progress, stop };
            job.check()?;
            stage.setup()?;
            let mut file = self.disk.open(path).map_err(storage)?;
            let manifest = self.read(file.as_mut(), Some(&mut stage), &mut job)?;
            let creating = stage.root.join("creating");
            self.disk.remove(&creating, false).map_err(storage)?;
            stage.made.retain(|(p, _)| p != &creating);
            self.disk.barrier(&stage.root).map_err(storage)?;
            Ok(manifest)
        })();
        result.map_err(|e| stage.cleanup(e))
    }
}

/// A live warning is advisory. Write and readback always charge the actual archive again.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Usage {
    pub used: u64,
    pub allowed: u64,
}

/// Format capacity only. No disk space is measured or reserved.
#[derive(Debug)]
pub enum Capacity {
    Known(BTreeMap<&'static str, Usage>),
    Unknown(Error),
    Stopped,
}

#[derive(Debug)]
pub struct Reading {
    pub generation: u64,
    pub capacity: Capacity,
}

/// Move one meter into the worker for each opening. Only the current refresh
/// borrows a document snapshot. Discard replies for retired openings or generations.
pub struct Meter {
    reader: HistoryReader,
    folder: PathBuf,
    index: Index,
}
impl Meter {
    pub fn new(reader: HistoryReader, folder: &Path) -> Self {
        Self { reader, folder: folder.to_owned(), index: Index::new() }
    }
    /// The callback sees the cumulative frame count after each newly indexed frame.
    pub fn refresh(
        &mut self,
        snapshot: &Backup<'_>,
        generation: u64,
        stop: &AtomicBool,
        frame: &mut dyn FnMut(u64),
    ) -> Reading {
        let mut report = |p: Progress| frame(p.members as u64);
        let mut job = Job { progress: &mut report, stop };
        let result = self.index.room(snapshot, &self.reader, &self.folder, &mut job);
        let capacity = match result {
            Ok(rows) => Capacity::Known(rows),
            Err(e) if e.code == code::BY_USER => Capacity::Stopped,
            Err(e) => Capacity::Unknown(e),
        };
        Reading { generation, capacity }
    }
    #[cfg(any(test, feature = "test-hooks"))]
    pub fn tree_walks(&self) -> u64 {
        self.index.tree_walks
    }
}

/// Convenience for callers measuring a single fixed snapshot.
pub struct SnapshotMeter<'m, 'a> {
    backup: &'m Backup<'a>,
    reader: &'m HistoryReader,
    folder: &'m Path,
    index: Index,
}
impl<'a> Backup<'a> {
    pub fn meter<'m>(&'m self, reader: &'m HistoryReader, folder: &'m Path) -> SnapshotMeter<'m, 'a> {
        SnapshotMeter { backup: self, reader, folder, index: Index::new() }
    }
}
impl SnapshotMeter<'_, '_> {
    pub fn room(&mut self) -> Result<BTreeMap<&'static str, Usage>> {
        let stop = AtomicBool::new(false);
        let mut job = Job { stop: &stop, progress: &mut |_| {} };
        self.index.room(self.backup, self.reader, self.folder, &mut job)
    }
}

#[derive(Clone, Copy, Default)]
struct Sizes {
    count: u64,
    stored: u64,
    decoded: u64,
    max_stored: u64,
    max_decoded: u64,
    rows: u64,
    digits: u64,
}
impl Sizes {
    fn include(&mut self, other: &Self) {
        self.count += other.count;
        self.stored += other.stored;
        self.decoded += other.decoded;
        self.max_stored = self.max_stored.max(other.max_stored);
        self.max_decoded = self.max_decoded.max(other.max_decoded);
        self.rows += other.rows;
        self.digits = self.digits.max(other.digits);
    }
    fn add(&mut self, role: &str, index: u64, bytes: u64) {
        let packed = codec::stored_size(bytes);
        self.count += 1;
        self.stored += packed;
        self.decoded += bytes;
        self.max_stored = self.max_stored.max(packed);
        self.max_decoded = self.max_decoded.max(bytes);
        // Hashes are fixed-width hex. The length of the actual descriptor is
        // independent of their contents. The terminal LF pays for a comma.
        let mut part = Part::new(role, index, 0);
        let hash = codec::digest_ref("bytes", &[]);
        part.blob = Some(Json::object([
            ("stored", hash.clone()),
            ("decoded", hash),
            ("stored_bytes", number(packed)),
            ("decoded_bytes", number(bytes)),
            ("encoding", Json::text(if bytes > codec::RAW_MEMBER_MAX as u64 { codec::GZIP_PROFILE } else { "raw" })),
        ]));
        let row = part.row(&format!("objects/{}", "0".repeat(64)));
        self.rows += canonical(&row).len() as u64;
        self.digits = self.digits.max(Backup::digits_used(&row));
    }
}
#[derive(Default)]
struct Tail {
    index: u64,
    len: u64,
}
impl Tail {
    fn push(&mut self, sizes: &mut Sizes, role: &str, n: u64, target: u64) {
        if self.len != 0 && self.len + n > target {
            self.flush(sizes, role);
            self.len = 0;
            self.index += 1;
        }
        self.len += n;
    }
    fn flush(&self, sizes: &mut Sizes, role: &str) {
        if self.len > 0 {
            sizes.add(role, self.index, self.len)
        }
    }
}
#[derive(Default)]
struct TreeCache {
    dirs: Vec<(PathBuf, std::time::SystemTime)>,
    root_omitted: Vec<String>,
    objects_omitted: Vec<String>,
    has_saves: bool,
    hit: bool,
}
impl TreeCache {
    fn fresh(&self, root: &Path) -> bool {
        !self.dirs.is_empty()
            && self.dirs[0].0 == root
            && self.dirs.iter().all(|(p, t)| fs::metadata(p).and_then(|m| m.modified()).ok() == Some(*t))
    }
    fn record(&mut self, paths: &[PathBuf], root_omitted: Vec<String>, has_saves: bool) {
        self.dirs = paths
            .iter()
            .filter_map(|p| fs::metadata(p).and_then(|m| m.modified()).ok().map(|t| (p.clone(), t)))
            .collect();
        if self.dirs.len() != paths.len() {
            self.dirs.clear();
        }
        self.root_omitted = root_omitted;
        self.has_saves = has_saves;
        self.hit = false;
    }
}
// Only a held, unchanged file can reuse measured native draft metadata.
struct Index {
    scan: Scan,
    sizes: Sizes,
    journal: Tail,
    notes: Tail,
    note_sizes: Sizes,
    accounted: usize,
    reset_notes: bool,
    notes_end: u64,
    noted: u64,
    missing_bytes: u64,
    tree: TreeCache,
    #[cfg(any(test, feature = "test-hooks"))]
    tree_walks: u64,
}
impl Index {
    fn new() -> Self {
        Self {
            scan: Scan { measuring: true, ..Scan::new() },
            sizes: Sizes::default(),
            journal: Tail::default(),
            notes: Tail::default(),
            note_sizes: Sizes::default(),
            accounted: 0,
            reset_notes: false,
            notes_end: 0,
            noted: 0,
            missing_bytes: 0,
            tree: TreeCache::default(),
            #[cfg(any(test, feature = "test-hooks"))]
            tree_walks: 0,
        }
    }
    fn room(
        &mut self,
        b: &Backup<'_>,
        reader: &HistoryReader,
        folder: &Path,
        job: &mut Job<'_>,
    ) -> Result<BTreeMap<&'static str, Usage>> {
        job.check()?;
        b.validate()?;
        let was_fresh = reader
            .source()
            .ok()
            .and_then(|f| f.root().and_then(|r| place::folder(r).ok()))
            .is_some_and(|r| self.tree.fresh(&r));
        self.tree.hit = was_fresh;
        #[cfg(any(test, feature = "test-hooks"))]
        if !was_fresh {
            self.tree_walks += 1;
        }
        let mut source = Source::open(b, reader, folder, job, Some(&mut self.tree))?;
        check(self.scan.prefix.end <= source.prefix.end, "settled journal shrank")?;
        let rows = self.advance(b, &mut source, job)?;
        job.check()?;
        Ok(rows)
    }
    fn advance(
        &mut self,
        b: &Backup<'_>,
        src: &mut Source<'_>,
        job: &mut Job<'_>,
    ) -> Result<BTreeMap<&'static str, Usage>> {
        let s = &mut self.scan;
        if self.tree.hit {
            for name in &self.tree.objects_omitted {
                src.disclosure.omit(name.clone());
            }
        } else {
            let mut objects_omitted = Vec::new();
            for name in src.files.names("objects").map_err(storage)? {
                job.check()?;
                if !object_name(&name) {
                    let omitted = format!("objects/{name}");
                    objects_omitted.push(omitted.clone());
                    src.disclosure.omit(omitted);
                }
            }
            self.tree.objects_omitted = objects_omitted;
        }
        src.journal.seek(SeekFrom::Start(s.prefix.end)).map_err(storage)?;
        while s.prefix.end < src.prefix.end {
            job.check()?;
            let bytes = journal::member(src.journal.as_mut(), src.prefix.end - s.prefix.end, 1).map_err(storage)?;
            if let Err(e) = s.frames(b, &bytes, job, &mut |name| src.object(b, name)) {
                // Only a malformed frame can leave a partly applied action.
                if e.code != code::BY_USER {
                    *self = Self::new();
                }
                return Err(e);
            }
            self.journal.push(
                &mut self.sizes,
                JOURNAL,
                bytes.len() as u64,
                b.chunk.min(b.limit("record_decoded") as usize) as u64,
            );
            job.report(Phase::Capture, s.frames as usize)?;
        }
        digest(
            s.prefix.digests.clone().finish() == src.prefix.digests.clone().finish(),
            "source differs from settled journal",
        )?;
        while let Some(name) = s.new_objects.last() {
            job.check()?;
            let bytes = src.object(b, name)?;
            self.sizes.add(OBJECT, 0, bytes.len() as u64);
            if *name != s.start {
                s.depth = s.depth.max(codec::depth(&bytes) as u64)
            }
            s.new_objects.pop();
        }
        if self.reset_notes || self.notes_end > src.notes_end {
            for event in &mut s.events {
                job.check()?;
                event.note = None;
                event.duplicate = false;
            }
            self.notes_end = 0;
            self.reset_notes = false;
            s.earliest_note = 0;
        }
        if let Some(file) = &mut src.notes {
            if let Err(e) = Source::read_notes(file.as_mut(), &mut self.notes_end, src.notes_end, s, job) {
                if e.code != code::BY_USER {
                    self.reset_notes = true;
                }
                return Err(e);
            }
        }
        // A late or duplicate note changes grouping, never the journal index.
        if s.earliest_note <= self.accounted as u64 {
            self.notes = Tail::default();
            self.note_sizes = Sizes::default();
            self.accounted = 0;
            self.noted = 0;
            self.missing_bytes = 0;
        }
        s.earliest_note = u64::MAX;
        for (i, event) in s.events.iter().enumerate().skip(self.accounted) {
            job.check()?;
            if let Some((_, len)) = event.note.filter(|_| !event.duplicate) {
                self.noted += 1;
                self.notes.push(&mut self.note_sizes, NOTES, (len + 1) as u64, CHUNK as u64);
            } else {
                self.missing_bytes += canonical(&number(i as u64 + 1)).len() as u64;
            }
            self.accounted += 1;
        }
        let mut sizes = self.sizes;
        sizes.include(&self.note_sizes);
        self.journal.flush(&mut sizes, JOURNAL);
        self.notes.flush(&mut sizes, NOTES);
        let mut depth = s.depth;
        let mut inventory_bytes = None;
        job.check()?;
        // Re-run the writer's representation decision, including this call's limits.
        src.prepare(b, s, job)?;
        if let Some(file) = &mut src.inventory {
            let n = file.seek(SeekFrom::End(0)).map_err(storage)?;
            inventory_bytes = Some(n);
            depth = depth.max(codec::depth(&slice(&mut **file, 0, n as usize)?) as u64);
            sizes.add(INVENTORY, 0, n);
        }
        if let Some(file) = &mut src.drafts {
            sizes.add(DRAFTS, 0, file.seek(SeekFrom::End(0)).map_err(storage)?);
        }
        if !src.handed.is_empty() {
            sizes.add(HANDED, 0, src.handed.len() as u64);
        }
        if let Some(docs) = &src.documents {
            docs.parts(&src.catalogue, b.piece_size(), |i, _, _, data| {
                job.check()?;
                sizes.add(DOCUMENTS, i, (data.len() + 12) as u64);
                Ok(())
            })?;
        }
        let mut disclosure = std::mem::take(&mut src.disclosure);
        let used = pictures::Used {
            members: sizes.count,
            stored: sizes.stored + sizes.count * zip::overhead(&"x".repeat(72)),
            decoded: sizes.decoded,
        };
        src.pictures(b, (used, s.events.len() as u64, false), &mut disclosure, job, &mut |i, size, _, _| {
            sizes.add(PICTURES, i, size);
            Ok(())
        })?;
        let plan = Plan { disclosure, stored: sizes.stored, decoded: sizes.decoded, ..Default::default() };
        let envelope = plan.envelope(b, s, self.noted, Json::List(vec![]));
        let header = canonical(&envelope);
        let manifest = header.len() as u64 + sizes.rows.saturating_sub(1) + self.missing_bytes.saturating_sub(1);
        let stored = sizes.stored
            + sizes.count * zip::overhead(&"x".repeat(72))
            + manifest
            + zip::overhead(MANIFEST)
            + zip::FOOTER;
        let usage = [
            ("archive_events", s.events.len() as u64),
            ("archive_replay", s.replay),
            ("bundle_members", sizes.count),
            ("bundle_stored", stored),
            ("bundle_decoded", sizes.decoded + manifest),
            ("record_stored", sizes.max_stored.max(manifest)),
            ("record_decoded", sizes.max_decoded.max(manifest)),
            ("integer_digits", sizes.digits.max(Backup::digits_used(&envelope))),
            ("json_depth", depth.max(codec::depth(&header) as u64).max(6)),
            ("manifest_bytes", manifest),
        ];
        let mut rows: BTreeMap<_, _> = usage
            .into_iter()
            .map(|(row, used)| {
                let allowed = if row == "manifest_bytes" { b.manifest_limit() } else { b.limit(row) };
                (row, Usage { used, allowed })
            })
            .collect();
        if let Some(used) = inventory_bytes {
            rows.insert("inventory_bytes", Usage { used, allowed: inventory::MAX_BYTES as u64 });
        }
        Ok(rows)
    }
}
