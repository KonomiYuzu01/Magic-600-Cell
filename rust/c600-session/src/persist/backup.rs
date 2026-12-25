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

use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, File, OpenOptions};
use std::hash::{BuildHasher, RandomState};
use std::io::{self, BufRead, BufReader, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use c600_command::{
    code, identity_json, Error, Kind, Note, Profile, RecordValue, Recorded, Table, Transaction,
    TransactionKind as Action, UndoClass, LAYOUT_REDO_ROW, LAYOUT_UNDO_ROW, NOTE_BYTES,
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
use crate::{journal, NOTES};

const KIND: &str = "c600-session-backup";
const MANIFEST: &str = "manifest.json";
const JOURNAL: &str = "journal";
const INVENTORY: &str = "workspace.json";
const OBJECT: &str = "object";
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
fn text(v: &Value, key: &str) -> Result<String> {
    v.get(key).and_then(Value::as_str).map(str::to_owned).ok_or_else(|| bad(format!("missing {key}")))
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

/// Backup I/O extends the append-only session disk operations with seekable streams,
/// exclusive creation, staging and sibling replacement. All effects are behind this seam.
pub trait Stream: Read + Write + Seek {
    fn sync(&self) -> io::Result<()>;
}
impl Stream for File {
    fn sync(&self) -> io::Result<()> {
        self.sync_all()
    }
}
/// A held plain folder. Recheck before giving a file its name.
pub trait Folder {
    fn path(&self) -> &Path;
    fn check(&self) -> io::Result<()>;
}
pub trait BackupDisk {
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
#[derive(Default)]
pub struct Fs(pub Places);

struct Held {
    path: PathBuf,
    files: FsFiles,
    name: Option<(String, crate::documents::Place)>,
}
impl Folder for Held {
    fn path(&self) -> &Path {
        &self.path
    }
    fn check(&self) -> io::Result<()> {
        let name = self.name.as_ref().map_or("journal", |(name, _)| name.as_str());
        self.files.place(name, false).map_err(|e| io::Error::other(e.detail))?;
        if let Some((name, _)) = &self.name {
            let target = self.path.join(name);
            match target.symlink_metadata() {
                Ok(m) if !m.is_file() || fs::canonicalize(&target)? != target => {
                    return Err(io::Error::other("redirected destination"))
                }
                Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
                _ => {}
            }
        }
        Ok(())
    }
}
impl BackupDisk for Fs {
    fn hold(&self, path: &Path, empty: bool) -> io::Result<Box<dyn Folder>> {
        if !path.symlink_metadata()?.is_dir() || !c600_platform::legacy::entry_metadata(path)?.directory {
            return Err(io::Error::other("expected a plain folder"));
        }
        let files = FsFiles::new(path)?;
        if empty && fs::read_dir(path)?.next().is_some() {
            return Err(io::Error::other("staging folder is not empty"));
        }
        Ok(Box::new(Held { path: fs::canonicalize(path)?, files, name: None }))
    }
    fn reserve(&self, path: &Path) -> Result<Box<dyn Folder>> {
        let parent = path.parent().ok_or_else(|| bad("destination folder"))?;
        let name = path.file_name().and_then(|x| x.to_str()).ok_or_else(|| bad("destination name"))?;
        let files = FsFiles::new(parent).map_err(storage)?;
        let place = self.0.acquire(&files, name)?.ok_or_else(|| Error::new(code::LANE_FULL, "destination in use"))?;
        let held =
            Held { path: fs::canonicalize(parent).map_err(storage)?, files, name: Some((name.to_owned(), place)) };
        held.check().map_err(storage)?;
        Ok(Box::new(held))
    }
    fn open(&self, p: &Path) -> io::Result<Box<dyn Stream>> {
        if !p.symlink_metadata()?.is_file() {
            return Err(io::Error::other("expected a plain file"));
        }
        Ok(Box::new(File::open(p)?))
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
            fs::remove_file(p)
        }
    }
    fn replace(&self, temp: &Path, dest: &Path) -> io::Result<()> {
        fs::rename(temp, dest)
    }
    fn barrier(&self, p: &Path) -> io::Result<()> {
        match c600_platform::sync_directory(p) {
            Err(e) if c600_platform::no_directory_barrier(&e) => Ok(()),
            result => result,
        }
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
    #[cfg(feature = "test-hooks")]
    limits: BTreeMap<&'static str, u64>,
}
impl<'a> Backup<'a> {
    pub fn new(kernel: &'a Kernel, menu: Option<&'a IdentityBlock>, disk: &'a dyn BackupDisk) -> Self {
        Self {
            kernel,
            menu,
            disk,
            chunk: CHUNK,
            #[cfg(feature = "test-hooks")]
            limits: BTreeMap::new(),
        }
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
                                self.charge("integer_digits", s.len() as u64)?;
                            }
                            Ok::<_, Error>(())
                        };
                        if let Json::List(items) = v {
                            items.iter().try_for_each(&mut charge)?
                        } else {
                            charge(v)?
                        }
                    } else {
                        self.digits(v)?
                    }
                }
            }
            Json::List(items) => {
                for item in items {
                    self.digits(item)?
                }
            }
            _ => {}
        }
        Ok(())
    }
    fn optional(&self, path: &Path) -> Result<Option<Box<dyn Stream>>> {
        match self.disk.open(path) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
            r => r.map(Some).map_err(storage),
        }
    }
}

// The replay budget counts visits, including inverse steps and paths revisited by a crossing.
struct Event {
    digest: [u8; 32],
    letters: u64,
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
    moves: Cursor,
    layout: Cursor,
    events: Vec<Event>,
    needs_inventory: bool,
    objects: BTreeMap<String, Use>,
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
            moves: Cursor::default(),
            layout: Cursor::default(),
            events: vec![],
            needs_inventory: false,
            objects: BTreeMap::new(),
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
        let held = self.objects.entry(name.to_owned()).or_insert_with(|| kind.clone());
        check(*held == kind, "conflicting record object roles")?;
        Ok(true)
    }
    fn frames(&mut self, b: &Backup<'_>, mut bytes: &[u8], job: &Job<'_>) -> Result<()> {
        check(!bytes.is_empty(), "empty journal member")?;
        while !bytes.is_empty() {
            job.check()?;
            let payload = journal::whole(bytes).ok_or_else(|| bad("incomplete or damaged journal frame"))?;
            b.charge("json_depth", codec::depth(payload) as u64)?;
            let record = read_record(payload).ok_or_else(|| bad("invalid journal record"))?;
            match record {
                Record::Session { session, identity: full, epoch, start, orbits, profile } if self.frames == 0 => {
                    identity(full == b.kernel.identity(), "session model")?;
                    check(profile == Profile::Solving && object_name(&start), "session profile or start digest")?;
                    self.session = session;
                    self.start = start.clone();
                    self.end = start.clone();
                    self.epoch = epoch;
                    self.orbits = orbits;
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
                    b.charge("archive_events", self.events.len() as u64 + 1)?;
                    for v in record_values(&mut form) {
                        if self.reference(v, Use::Value)? {
                            // Parse the transaction's structure without materialising all its values at once.
                            // Each actual value is checked separately below, against its own digest.
                            *v = RecordValue { payload: Value::Null, provenance: String::new() }.to_json();
                        }
                    }
                    let t = Transaction::from_json(&form).ok_or_else(|| bad("invalid command action"))?;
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
            self.needs_inventory = matches!(t.row.as_str(), "session.new" | "session.practice");
        }
        for rotation in t.rotation.iter().chain(&t.rotations) {
            if let Some(pin @ Value::Object(_)) = rotation.get("binding").and_then(|v| v.get("menu")) {
                self.pin(b, pin)?;
            }
        }
        // Only equality is needed for a cross-history cut. Never retain arbitrary record text.
        let writes: Vec<_> = t.record.iter().chain(&t.records).map(|w| sha256(w.name.as_bytes())).collect();
        let letters = match t.kind {
            Action::Undo | Action::Redo => {
                let cursor = if matches!(t.row.as_str(), LAYOUT_UNDO_ROW | LAYOUT_REDO_ROW) {
                    &mut self.layout
                } else {
                    &mut self.moves
                };
                let (from, to) = if t.kind == Action::Undo {
                    (&mut cursor.undo, &mut cursor.redo)
                } else {
                    (&mut cursor.redo, &mut cursor.undo)
                };
                let target = from.pop().ok_or_else(|| bad("empty history target"))?;
                check(t.target == Some(target), "wrong history target")?;
                to.push(target);
                self.events[target as usize - 1].letters
            }
            _ => {
                let history = match (t.kind, self.table.row(&t.row)) {
                    (Action::Workspace, Some(row)) => match (row.kind, row.undo) {
                        (Kind::Workspace, UndoClass::Layout) => Some(true),
                        (Kind::Workspace, UndoClass::Workspace) => Some(false),
                        _ => None,
                    },
                    _ => Some(false),
                };
                if history != Some(true) {
                    self.layout.cut(&self.events, &writes)
                }
                if history != Some(false) {
                    self.moves.cut(&self.events, &writes)
                }
                if let Some(layout) = history {
                    let cursor = if layout { &mut self.layout } else { &mut self.moves };
                    cursor.redo.clear();
                    cursor.undo.push(order);
                }
                match t.kind {
                    Action::Commit => b.kernel.recipe(&t.recipe)?.primitive_count() as u64,
                    Action::JumbleMove => 1,
                    Action::JumbleWord => t.rotations.len() as u64,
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
        b.charge("archive_replay", self.replay)?;
        self.events.push(Event { digest: hash, letters, writes, note: None, duplicate: false });
        self.head = t.revision.head;
        self.mode = t.revision.mode.into();
        self.end = t.post;
        self.orbits = t.orbits;
        Ok(())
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

    fn inventory(&self, b: &Backup<'_>, bytes: &[u8]) -> Result<()> {
        b.charge("json_depth", codec::depth(bytes) as u64)?;
        let v = json::parse(bytes).map_err(|_| bad("workspace JSON"))?;
        check(
            bytes.len() <= 16 * 1024 * 1024
                && v.canonical().as_bytes() == bytes
                && v.as_object().is_some_and(|m| m.len() == 7)
                && v.get("version") == Some(&Value::Int(1)),
            "workspace format",
        )?;
        identity(
            text(&v, "session")? == self.session && text(&v, "identity")? == b.kernel.identity().model_id,
            "workspace identity",
        )?;
        self.pin(b, &v)?;
        let inventory = v.get("inventory").ok_or_else(|| bad("missing inventory"))?;
        digest(text(&v, "sha256")? == sha256_hex(inventory.canonical().as_bytes()), "inventory digest")?;
        check(inventory.get("start_actions").and_then(Value::as_array).is_some(), "inventory start actions")?;
        let mut ids = BTreeSet::new();
        for tab in inventory.get("tabs").and_then(Value::as_array).ok_or_else(|| bad("inventory tabs"))? {
            check(
                ids.insert(text(tab, "id")?)
                    && tab.get("text").and_then(Value::as_str).is_some()
                    && matches!(tab.get("dirty"), Some(Value::Bool(_))),
                "invalid inventory tab",
            )?;
            match (tab.get("file"), tab.get("saved")) {
                (Some(Value::Null), Some(Value::Null)) => {}
                (Some(Value::String(id)), Some(Value::String(saved)))
                    if object_name(saved) && !id.contains(['\\', '/', ':']) => {}
                _ => return Err(bad("invalid or private inventory file reference")),
            }
        }
        check(
            match inventory.get("active") {
                Some(Value::Null) => true,
                Some(Value::String(id)) => ids.contains(id),
                _ => false,
            },
            "inventory active tab",
        )
    }
    fn note(&mut self, line: &[u8], offset: u64, strict: bool) -> Result<()> {
        if let Some((digest, note)) = Note::read(line) {
            if let Some(event) = note.order.checked_sub(1).and_then(|i| self.events.get_mut(i as usize)) {
                if digest == hex(&event.digest) {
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
#[derive(Default)]
struct Plan {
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
        b.charge("record_decoded", manifest)?;
        b.charge("record_stored", manifest)?;
        b.charge("bundle_decoded", self.decoded + manifest)?;
        let len = self.stored + self.framing + manifest + zip::overhead(MANIFEST) + zip::FOOTER;
        b.charge("bundle_stored", len)?;
        Ok(len)
    }
    fn manifest(&self, b: &Backup<'_>, s: &Scan) -> Json {
        let place = Json::object([
            ("order", number(s.events.len() as u64)),
            ("epoch", number(s.epoch)),
            ("head", Json::text(&s.head)),
            ("moves", s.moves.saved()),
            ("layout", s.layout.saved()),
            ("mode", Json::text(&s.mode)),
            ("protected", Json::List(s.orbits.iter().map(|&n| number(n as u64)).collect())),
        ]);
        let payload = Json::object([
            ("session", Json::text(&s.session)),
            ("profile", Json::text("solving")),
            ("menu", b.menu()),
            ("limits", Json::text("c600-limits-1")),
            ("saved", place),
            ("end", Json::text(&s.end)),
            ("start", Json::text(&s.start)),
            ("frames", number(s.frames)),
            ("actions", number(s.events.len() as u64)),
            ("replay", number(s.replay)),
            ("journal_bytes", number(s.prefix.end)),
            ("member_stored_bytes", number(self.stored)),
            ("member_decoded_bytes", number(self.decoded)),
            ("notes", number(s.events.iter().filter(|e| e.note.is_some() && !e.duplicate).count() as u64)),
            ("members", Json::List(self.parts.iter().map(|(name, p)| p.row(name)).collect())),
            (
                "excluded",
                Json::List(
                    ["permissions", "launch secrets", "private paths", "unrelated files", "earlier backups"]
                        .map(Json::text)
                        .into(),
                ),
            ),
        ]);
        Json::object([
            ("format", Json::text(KIND)),
            ("version", Json::Int(1)),
            ("identity", as_json(&identity_json(&b.kernel.identity()))),
            ("payload", payload),
            ("provenance", Json::Null),
        ])
    }
}
struct Source {
    journal: Box<dyn Stream>,
    inventory: Option<Box<dyn Stream>>,
    notes: Option<Box<dyn Stream>>,
    notes_end: u64,
    prefix: Prefix,
    root: Box<dyn Folder>,
    objects: Box<dyn Folder>,
}
fn slice(file: &mut dyn Stream, at: u64, size: usize) -> Result<Vec<u8>> {
    file.seek(SeekFrom::Start(at)).map_err(storage)?;
    let mut bytes = vec![0; size];
    exact(file, &mut bytes, "member")?;
    Ok(bytes)
}
fn exact(file: &mut dyn Stream, bytes: &mut [u8], what: &str) -> Result<()> {
    file.read_exact(bytes).map_err(|e| {
        if e.kind() == io::ErrorKind::UnexpectedEof {
            bad(format!("truncated {what}"))
        } else {
            storage(e)
        }
    })
}
fn lines(file: &mut dyn Stream, spans: &[(u64, usize)]) -> Result<Vec<u8>> {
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
impl Source {
    fn open(b: &Backup<'_>, reader: &HistoryReader, folder: &Path, job: &Job<'_>) -> Result<Self> {
        let root = b.disk.hold(folder, false).map_err(storage)?;
        let folder = root.path();
        let objects = b.disk.hold(&folder.join("objects"), false).map_err(storage)?;
        let journal = b.disk.open(&folder.join(JOURNAL)).map_err(storage)?;
        // Bracket the inventory handle and notes offset with cheap revision reads.
        // A concurrent change retries only those opens. No disk operation holds the mutex.
        loop {
            job.check()?;
            let before = reader.prefix()?;
            let inventory = b.optional(&folder.join(INVENTORY))?;
            let mut notes = b.optional(&folder.join(NOTES))?;
            let notes_end = match &mut notes {
                Some(f) => f.seek(SeekFrom::End(0)).map_err(storage)?,
                None => 0,
            };
            let prefix = reader.prefix()?;
            if before.end == prefix.end && before.notes_revision == prefix.notes_revision {
                return Ok(Self { journal, inventory, notes, notes_end, prefix, root, objects });
            }
        }
    }
    fn object(&self, b: &Backup<'_>, name: &str) -> Result<Vec<u8>> {
        let mut file =
            b.optional(&self.objects.path().join(name))?.ok_or_else(|| bad(format!("missing record object {name}")))?;
        let n = file.seek(SeekFrom::End(0)).map_err(storage)?;
        b.charge("record_decoded", n)?;
        slice(&mut *file, 0, n as usize)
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
            s.frames(b, &bytes, job)?;
            plan.capture(b, Part::new(JOURNAL, index, at), &bytes, job)?;
            index += 1;
            at += bytes.len() as u64;
        }
        digest(
            s.prefix.digests.clone().finish() == self.prefix.digests.clone().finish(),
            "source differs from settled journal",
        )?;
        for name in s.objects.keys() {
            job.check()?;
            let bytes = self.object(b, name)?;
            s.object(b, name, &bytes)?;
            plan.capture(b, Part::new(OBJECT, 0, 0), &bytes, job)?;
        }
        check(!s.needs_inventory || self.inventory.is_some(), "missing session inventory")?;
        if let Some(file) = &mut self.inventory {
            job.check()?;
            let n = file.seek(SeekFrom::End(0)).map_err(storage)?;
            b.charge("record_decoded", n)?;
            let bytes = slice(&mut **file, 0, n as usize)?;
            s.inventory(b, &bytes)?;
            plan.capture(b, Part::new(INVENTORY, 0, 0), &bytes, job)?;
        }
        if let Some(file) = &mut self.notes {
            Self::notes(file.as_mut(), self.notes_end, &mut s, &mut plan, b, job)?;
        }
        let manifest = plan.manifest(b, &s);
        b.digits(&manifest)?;
        let wire = canonical(&manifest);
        b.charge("json_depth", codec::depth(&wire) as u64)?;
        plan.totals(b, wire.len() as u64)?;
        Ok((plan, manifest))
    }
    fn notes(
        file: &mut dyn Stream,
        end: u64,
        s: &mut Scan,
        plan: &mut Plan,
        b: &Backup<'_>,
        job: &mut Job<'_>,
    ) -> Result<()> {
        // Ignore malformed, oversized, foreign and ambiguous lines just as Inner::notes does.
        // Store only offsets, even for a multi-member sidecar.
        file.rewind().map_err(storage)?;
        let limit = end.min((NOTE_BYTES * (s.events.len() + 1)) as u64);
        let mut input = BufReader::new(file.take(limit));
        let mut at = 0;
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
        }
        drop(input);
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
                INVENTORY => slice(self.inventory.as_mut().unwrap().as_mut(), 0, size)?,
                NOTES => lines(self.notes.as_mut().unwrap().as_mut(), &p.lines)?,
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
        check(name.strip_prefix("objects/").is_some_and(object_name), "foreign ZIP member")?;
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
        if manifest.get("version") != Some(&Json::Int(1)) {
            return Err(Error::new(VERSION, "backup version"));
        }
        identity(manifest.get("identity") == Some(&as_json(&identity_json(&b.kernel.identity()))), "manifest model")?;
        let payload = manifest.get("payload").ok_or_else(|| bad("missing payload"))?;
        identity(payload.get("menu") == Some(&b.menu()), "manifest menu identity or order")?;
        let Some(Json::List(members)) = payload.get("members") else { return Err(bad("missing manifest members")) };
        b.charge("bundle_members", members.len() as u64)?;
        job.report(phase, 1)?;
        let mut plan = Plan::default();
        for row in members {
            job.check()?;
            let field = |key| row.get(key).and_then(Json::as_text).ok_or_else(|| bad("member descriptor"));
            let name = field("name")?;
            let role = field("role")?;
            check(matches!(role, JOURNAL | OBJECT | INVENTORY | NOTES), "foreign member role")?;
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
            check(marker != *b"PK\x03\x04", "surplus ZIP member")?;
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
    ) -> Result<()> {
        let mut s = Scan::new();
        let mut parts: Vec<_> = self.parts.values().collect();
        parts.sort_by_key(|p| {
            (
                match p.role.as_str() {
                    JOURNAL => 0,
                    OBJECT => 1,
                    NOTES => 2,
                    _ => 3,
                },
                p.index,
            )
        });
        let mut next: BTreeMap<&str, u64> = BTreeMap::new();
        let mut objects = BTreeSet::new();
        let mut note_bytes = 0;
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
            let bytes = codec::read_blob(p.blob(), &stored).map_err(refusal)?;
            drop(stored);
            let name = match p.role.as_str() {
                JOURNAL => {
                    s.frames(b, &bytes, job)?;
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
                INVENTORY => {
                    check(p.index == 0, "duplicate inventory")?;
                    s.inventory(b, &bytes)?;
                    INVENTORY.to_owned()
                }
                _ => unreachable!(),
            };
            if let Some(dest) = &mut stage {
                dest.write(&name, &bytes)?
            }
            job.report(phase, i + 2)?;
        }
        check(s.frames > 0, "missing journal")?;
        check(objects.len() == s.objects.len(), "missing record object")?;
        check(!s.needs_inventory || next.contains_key(INVENTORY), "missing session inventory")?;
        let actual = self.manifest(b, &s);
        let payload = manifest.get("payload").unwrap();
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
        job.check()
    }
}

/// Only caller-created empty directories are admitted. Remove only names we created.
/// In particular a failure to create a file never makes someone else's file ours.
struct Stage<'a> {
    disk: &'a dyn BackupDisk,
    root: PathBuf,
    made: Vec<(PathBuf, bool)>,
    journal: Option<Box<dyn Stream>>,
    notes: Option<Box<dyn Stream>>,
    held: Vec<Box<dyn Folder>>,
}
impl<'a> Stage<'a> {
    fn start(disk: &'a dyn BackupDisk, root: &Path) -> Result<Self> {
        let held = vec![disk.hold(root, true).map_err(|e| bad(format!("staging folder: {e}")))?];
        let root = held[0].path().to_owned();
        Ok(Self { disk, made: vec![(root.clone(), true)], root, journal: None, notes: None, held })
    }
    fn setup(&mut self) -> Result<()> {
        let objects = self.root.join("objects");
        self.disk.mkdir(&objects).map_err(storage)?;
        self.made.push((objects.clone(), true));
        self.held.push(self.disk.hold(&objects, true).map_err(storage)?);
        self.write(crate::disk::LOCK, &[])
    }
    fn write(&mut self, name: &str, bytes: &[u8]) -> Result<()> {
        let slot = match name {
            JOURNAL => Some(&mut self.journal),
            NOTES => Some(&mut self.notes),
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
        for f in [self.journal.take(), self.notes.take()].into_iter().flatten() {
            f.sync().map_err(storage)?
        }
        self.disk.barrier(&self.root.join("objects")).map_err(storage)?;
        self.disk.barrier(&self.root).map_err(storage)
    }
    fn cleanup(&mut self, mut error: Error) -> Error {
        self.journal = None;
        self.notes = None;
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
        let (plan, manifest) = Plan::read(self, file, job, phase)?;
        plan.verify(self, file, &manifest, stage, job, phase)?;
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
        let mut job = Job { progress, stop };
        self.validate()?;
        job.report(Phase::Capture, 0)?;
        check(!destination.starts_with(folder), "destination inside session")?;
        let held = self.disk.reserve(destination)?;
        let parent = held.path();
        let destination = parent.join(destination.file_name().ok_or_else(|| bad("no destination name"))?);
        let mut source = Source::open(self, reader, folder, &job)?;
        check(!parent.starts_with(source.root.path()), "destination inside session")?;
        let (plan, manifest) = source.plan(self, &mut job)?;
        job.check()?;
        let tmp = parent.join(format!("c600-{:016x}.tmp", RandomState::new().hash_one(plan.stored)));
        let mut out = self.disk.create(&tmp).map_err(storage)?;
        let write = (|| {
            source.emit(self, &plan, &manifest, out.as_mut(), &mut job)?;
            self.read(out.as_mut(), None, &mut job).and_then(|read| digest(read == manifest, "backup readback"))?;
            job.check()
        })();
        drop(out);
        let done = write.and_then(|()| {
            held.check().map_err(storage)?;
            job.check()?;
            self.disk.replace(&tmp, &destination).map_err(storage)
        });
        if let Err(mut e) = done {
            if let Err(reason) = self.disk.remove(&tmp, false) {
                e.detail.push_str(&format!("; temporary cleanup failed: {reason}"))
            }
            return Err(e);
        }
        self.disk.barrier(parent).and_then(|_| held.check()).map_err(|e| {
            Error::new(
                crate::types::code::DISK_FULL,
                format!("backup replaced but folder durability is uncertain: {e}"),
            )
        })?;
        Ok(manifest)
    }
    /// The caller owns publication. On any error after admission, even a stop, discard staging.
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
            self.read(file.as_mut(), Some(&mut stage), &mut job)
        })();
        result.map_err(|e| stage.cleanup(e))
    }
}
