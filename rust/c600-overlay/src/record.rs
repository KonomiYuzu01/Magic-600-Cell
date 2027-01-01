//! The workspace record (BND.18, BND.19): how the text of each script came to this workspace, so that a script keeps its
//! author class over a rename, a copy and a restart. It lies beside the overlay and belongs to the account as that does;
//! a session with a record of its own has it in its own folder.
//!
//! - **What it holds** ([`RECORD`]): the SHA-256 of a text, and how the text came ([`Came`]): `own`, `forked_built_in` with
//!   the digest that the fork gave and the names of its modules, `imported` with the digest that came, or `unknown`. No
//!   text and no path is in it, nor in a line that [`Record::take_line`] gives. The host hashes a text with plain line ends,
//!   since a conversion of the format never changes a class.
//! - **One digest, one class.** Of two that are told of the same bytes the more trusted one stands, whichever came first.
//!   Bytes that were once written here are the solver's own; that somebody sends them back takes nothing away. An import
//!   does not get there by itself: what a host tells of a text is the class that the text has, and no save, rename, close
//!   or opening makes that a better one. Only a copy by hand into a new script does, which BND.20 reads as `own`.
//! - **Reading** is on the caller's thread: a look at the file's time and size, and the file when another program window
//!   wrote it since. It takes no lock, since a write replaces the file by one rename. [`Record::preload`] has the file read
//!   before anybody asks.
//! - **Writing** is on a thread of its own, which starts with the first [`Record::note`]: a write waits for a lock and for
//!   the disk. Under [`RECORD_LOCK`] it reads the file again, adds what this program has to say and puts a synced temporary
//!   file in its place, so two windows lose nothing of each other. What could not be written waits for the next try, the
//!   last of which is at the end ([`Record::end`]).
//! - **A crash** before a write leaves the texts without an entry, so they read as imported: less trusted than they are,
//!   never more. That is why a text's file is written first and its entry after it.
//! - **A damaged record**, one that is too large included, says nothing. It is set aside beside a new one, which has only
//!   what this program knew before, and the solver is told once. One that cannot be read at the moment is tried again, and
//!   [`Finding::Unreadable`] says so meanwhile (BND.21); it is set aside as well when it still does not read for a write.
//! - **The bound** is [`MAX_ENTRIES`] and the overlay's largest file. The texts that a later save of the same script
//!   replaced go first, then those that were not used for the longest time, and never one of a script that is open here
//!   ([`Record::hold`]). So a script that is only kept is not pushed out by the many saves of another one. What is used stays
//!   in the newer half, so a run of a script that is known writes nothing as a rule.

use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant, SystemTime};

use c600_kernel::json::{self, Value};
use c600_platform::sync_directory;

use crate::file::{create_temp, over, read, set_aside_locked, write_and_sync, FolderLock, MAX_BYTES};
use crate::form::is_sha256_hex;
use crate::read::Reason;

/// The record's file.
pub const RECORD: &str = "workspace-record.json";
/// The lock of a write.
pub const RECORD_LOCK: &str = "workspace-record.lock";
/// The most texts that the record knows: many more than the scripts that one solver keeps, and few enough that the whole file
/// is read within a frame.
pub const MAX_ENTRIES: usize = 2_048;
const STEM: &str = "workspace-record";
const FORMAT: &str = "magic600-workspace-record";
const VERSION: i64 = 1;
/// The most modules that a fork descends from, and the longest name of one.
const MAX_LINEAGE: usize = 16;
const MAX_NAME: usize = 128;
/// How long a write waits for the lock, and for a file that does not read.
const PATIENCE: Duration = Duration::from_secs(2);
const STEP: Duration = Duration::from_millis(10);
/// When a write that failed is tried again without a new one.
const RETRY: Duration = Duration::from_secs(5);

/// How the bytes of a text came to this workspace (BND.18), the most trusted first.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Came {
    Own,
    /// From a built-in tool: the digest of the text that the fork gave, and the modules that it descends from, its parent
    /// first and the shipped one last.
    Forked {
        origin: String,
        lineage: Vec<String>,
    },
    /// From a file or an import: the digest of the text that came.
    Imported {
        origin: String,
    },
    Unknown,
}

impl Came {
    /// How little it is trusted.
    pub fn rank(&self) -> u8 {
        match self {
            Came::Own => 0,
            Came::Forked { .. } => 1,
            Came::Imported { .. } => 2,
            Came::Unknown => 3,
        }
    }

    /// Itself, or `unknown` when the record has no form for it.
    fn fitting(&self) -> Came {
        let fits = match self {
            Came::Own | Came::Unknown => true,
            Came::Imported { origin } => is_sha256_hex(origin),
            Came::Forked { origin, lineage } => is_sha256_hex(origin) && descends(lineage),
        };
        if fits {
            self.clone()
        } else {
            Came::Unknown
        }
    }

    fn entry(&self, digest: &str) -> Value {
        let text = |text: &str| Value::String(text.to_owned());
        let mut entry = vec![text(digest)];
        match self {
            Came::Own => entry.push(text("own")),
            Came::Forked { origin, lineage } => {
                entry.extend([text("forked_built_in"), text(origin)]);
                entry.push(Value::Array(lineage.iter().map(|name| text(name)).collect()));
            }
            Came::Imported { origin } => entry.extend([text("imported"), text(origin)]),
            Came::Unknown => entry.push(text("unknown")),
        }
        Value::Array(entry)
    }

    /// The entry's digest and class; `None` for another form.
    fn read(entry: &Value) -> Option<(&str, Came)> {
        let fields = entry.as_array()?;
        let text = |at: usize| fields.get(at).and_then(Value::as_str);
        let digest = text(0).filter(|digest| is_sha256_hex(digest))?;
        let origin = || text(2).map(str::to_owned);
        let came = match (text(1)?, fields.len()) {
            ("own", 2) => Came::Own,
            ("unknown", 2) => Came::Unknown,
            ("imported", 3) => Came::Imported { origin: origin()? },
            ("forked_built_in", 4) => {
                let names = fields[3].as_array()?.iter().map(|name| name.as_str().map(str::to_owned));
                Came::Forked { origin: origin()?, lineage: names.collect::<Option<_>>()? }
            }
            _ => return None,
        };
        (came.fitting() == came).then_some((digest, came))
    }
}

/// Whether `lineage` names modules, and so holds no path and no text.
fn descends(lineage: &[String]) -> bool {
    let module = |name: &String| {
        (1..=MAX_NAME).contains(&name.len())
            && name.bytes().all(|byte| byte.is_ascii_alphanumeric() || b"_-.".contains(&byte))
    };
    (1..=MAX_LINEAGE).contains(&lineage.len()) && lineage.iter().all(module)
}

/// What the record says of a text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Finding {
    Came(Came),
    /// The record does not know the text.
    Nothing,
    /// The record is there and does not read at the moment, so nothing is known.
    Unreadable,
}

/// The place of an entry in the order in which entries go: whether its text is one that no later save replaced, and when it
/// was used last or replaced.
type Place = (bool, u64);

/// The entries, each with its place.
#[derive(Clone, Debug, Default)]
struct Entries {
    came: HashMap<String, (Place, Came)>,
    next: u64,
}

impl Entries {
    fn get(&self, digest: &str) -> Option<&Came> {
        self.came.get(digest).map(|(_, came)| came)
    }

    /// Whether the entry is not in the newer half of a full record.
    fn old(&self, (current, at): Place) -> bool {
        !current || self.next - at > MAX_ENTRIES as u64 / 2
    }

    /// Whether the entry of `digest` would move to the newest place when it is used.
    fn moves(&self, digest: &str) -> bool {
        self.came.get(digest).is_some_and(|&(at, _)| self.old(at))
    }

    /// Takes what is told of a text in; whether that changes the record.
    fn put(&mut self, digest: &str, came: &Came) -> bool {
        let next = self.next;
        let moved = match self.came.get(digest) {
            Some((at, had)) if came.rank() >= had.rank() => self.old(*at).then(|| had.clone()),
            _ => Some(came.clone()),
        };
        let Some(came) = moved else { return false };
        self.came.insert(digest.to_owned(), ((true, next), came));
        self.next += 1;
        true
    }

    /// A later save of the same script replaced the text with `digest`.
    fn replaced(&mut self, digest: &str) {
        if let Some((place, _)) = self.came.get_mut(digest) {
            *place = (false, self.next);
            self.next += 1;
        }
    }

    /// The digests in the order in which they go: the replaced texts, then the others, the longest unused first.
    fn order(&self) -> Vec<&String> {
        let mut order: Vec<_> = self.came.iter().map(|(digest, (at, _))| (at, digest)).collect();
        order.sort_unstable();
        order.into_iter().map(|(_, digest)| digest).collect()
    }

    /// Drops the entries over the bound in their order, those of `held` last; whether any went.
    fn cap(&mut self, held: &[(String, Came)]) -> bool {
        let mut size = if self.came.len() > 64 { self.text().len() } else { 0 };
        let over = |entries: &Entries, size: usize| entries.came.len() > MAX_ENTRIES || size as u64 > MAX_BYTES;
        if !over(self, size) {
            return false;
        }
        let kept = |digest: &str| held.iter().any(|(held, _)| held == digest);
        let mut order: Vec<String> = self.order().into_iter().cloned().collect();
        order.sort_by_key(|digest| kept(digest));
        for digest in order {
            if !over(self, size) {
                break;
            }
            if let Some((_, came)) = self.came.remove(&digest) {
                size -= came.entry(&digest).canonical().len() + 1;
            }
        }
        true
    }

    /// The file: the entries in their order, and how many of them, from the first one on, are of replaced texts.
    fn text(&self) -> String {
        let entries = self.order().into_iter().map(|digest| self.came[digest].1.entry(digest)).collect();
        let replaced = self.came.values().filter(|((current, _), _)| !current).count();
        let fields = [
            ("entries", Value::Array(entries)),
            ("format", Value::String(FORMAT.to_owned())),
            ("replaced", Value::Int(replaced as i64)),
            ("version", Value::Int(VERSION)),
        ];
        json::object(fields).canonical() + "\n"
    }

    /// The entries of the file's `bytes`, whole or not at all.
    fn parse(bytes: &[u8]) -> Option<Entries> {
        let file = json::parse(bytes).ok()?;
        let replaced = u64::try_from(file.get("replaced").and_then(Value::as_i64)?).ok()?;
        let named = file.as_object()?.len() == 4
            && file.get("format").and_then(Value::as_str) == Some(FORMAT)
            && file.get("version").and_then(Value::as_i64) == Some(VERSION);
        let mut entries = Entries::default();
        for entry in file.get("entries").and_then(Value::as_array).filter(|_| named)? {
            let (digest, came) = Came::read(entry)?;
            let place = (entries.next >= replaced, entries.next);
            if entries.came.insert(digest.to_owned(), (place, came)).is_some() {
                return None;
            }
            entries.next += 1;
        }
        (replaced <= entries.next).then_some(entries)
    }
}

/// The time and the size of the file: another one was written by another program window.
type Stamp = (SystemTime, u64);

fn stamp(path: &Path) -> Option<Stamp> {
    let file = fs::metadata(path).ok()?;
    Some((file.modified().ok()?, file.len()))
}

/// What stands at the record's place.
enum Look {
    None,
    Whole(Entries),
    Damaged,
    Unreadable(String),
}

fn look(path: &Path) -> Look {
    match read(path) {
        Ok(None) => Look::None,
        Ok(Some(bytes)) => Entries::parse(&bytes).map_or(Look::Damaged, Look::Whole),
        Err(fault) if fault.reason == Reason::Unreadable => Look::Unreadable(fault.message),
        Err(_) => Look::Damaged,
    }
}

/// The steps of a write, in order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum WriteStep {
    MakeFolder,
    Lock,
    SetAside,
    WriteTemp,
    /// The one moment at which the new record is there.
    Publish,
    SyncFolder,
}

/// What one write brings into the file.
struct Load {
    /// What was told since the last write, in order.
    told: Vec<(String, Came)>,
    /// The entries of the scripts that are open here.
    held: Vec<(String, Came)>,
    /// The texts that a later save of the same script replaced.
    replaced: Vec<String>,
}

impl Load {
    /// Brings itself into `entries`; whether that changes them.
    fn apply(&self, entries: &mut Entries) -> bool {
        let told = self.told.iter().chain(&self.held);
        let changed = told.fold(false, |changed, (digest, came)| entries.put(digest, came) || changed);
        // The text that replaced one is new here, so this makes no write of its own.
        self.replaced.iter().for_each(|digest| entries.replaced(digest));
        entries.cap(&self.held) || changed
    }
}

/// What stands in the file after a write.
struct Written {
    entries: Entries,
    stamp: Option<Stamp>,
    /// Whether a damaged file was set aside.
    aside: bool,
}

/// Brings `load` into the record in `folder`, under its lock when that changes it. `known` is what the program knew, for a
/// new record in the place of a damaged one.
fn write(
    folder: &Path,
    load: &Load,
    known: &dyn Fn() -> Entries,
    patience: Duration,
    hook: &mut dyn FnMut(WriteStep) -> io::Result<()>,
) -> Result<Written, String> {
    let path = folder.join(RECORD);
    let failed = |error: io::Error| error.kind().to_string();
    let seen = stamp(&path);
    match look(&path) {
        Look::None if load.told.is_empty() && load.held.is_empty() => {
            return Ok(Written { entries: Entries::default(), stamp: seen, aside: false });
        }
        Look::Whole(mut entries) => {
            if !load.apply(&mut entries) {
                return Ok(Written { entries, stamp: seen, aside: false });
            }
        }
        _ => {}
    }

    hook(WriteStep::MakeFolder).and_then(|()| fs::create_dir_all(folder)).map_err(failed)?;
    let deadline = Instant::now() + patience;
    // The hook comes before each try, so that a caller that ends can end the wait.
    let _guard = loop {
        hook(WriteStep::Lock).map_err(failed)?;
        match FolderLock::try_acquire(folder, RECORD_LOCK) {
            Ok(guard) => break guard,
            Err(error) if over(folder, deadline) => {
                let busy = error.kind() == ErrorKind::WouldBlock;
                return Err(if busy { "another program window holds its lock".to_owned() } else { failed(error) });
            }
            Err(_) => thread::sleep(STEP),
        }
    };
    let found = loop {
        match look(&path) {
            Look::Unreadable(_) if Instant::now() < deadline => {
                hook(WriteStep::Lock).map_err(failed)?;
                thread::sleep(STEP);
            }
            found => break found,
        }
    };
    let (mut entries, aside) = match found {
        Look::None => (Entries::default(), false),
        Look::Whole(entries) => (entries, false),
        Look::Damaged | Look::Unreadable(_) => {
            hook(WriteStep::SetAside).map_err(failed)?;
            set_aside_locked(folder, RECORD, STEM, &mut |_| Ok(())).ok_or("the damaged one could not be renamed")?;
            (known(), true)
        }
    };
    if load.apply(&mut entries) || aside {
        let mut temp = create_temp(folder, "record").map_err(failed)?;
        hook(WriteStep::WriteTemp).map_err(failed)?;
        write_and_sync(&mut temp, entries.text().as_bytes()).map_err(failed)?;
        hook(WriteStep::Publish).and_then(|()| temp.persist_as(&path)).map_err(failed)?;
        // The record is there. That the folder did not sync only means that a power cut may take it back.
        let _ = hook(WriteStep::SyncFolder).and_then(|()| sync_directory(folder));
    }
    Ok(Written { entries, stamp: stamp(&path), aside })
}

#[derive(Default)]
struct State {
    /// The file as it was last read or written, and what this program told since.
    known: Entries,
    /// Of the file that `known` was read from.
    stamp: Option<Stamp>,
    unreadable: bool,
    /// What was told and is not written.
    waiting: Vec<(String, Came)>,
    /// The digest of the text that each open script has in its file, by the script's id.
    held: BTreeMap<String, String>,
    /// The texts that a later save of the same script replaced since the last write.
    replaced: Vec<String>,
    /// Whether there is something to write now.
    due: bool,
    failed: bool,
    closing: bool,
    line: Option<String>,
    /// Which of the two lines were given already: of a record that is not in use, and of one that is not written.
    said: [bool; 2],
}

impl State {
    /// What is known of the text with `digest` by now.
    fn finding(&self, digest: &str) -> Finding {
        match self.known.get(digest).cloned() {
            Some(came) => Finding::Came(came),
            None if self.unreadable => Finding::Unreadable,
            None => Finding::Nothing,
        }
    }

    fn held(&self) -> Vec<(String, Came)> {
        let held = self.held.values().filter_map(|digest| Some((digest.clone(), self.known.get(digest)?.clone())));
        held.collect()
    }

    /// Takes `entries` as what the file has, and keeps what this program still has to say.
    fn take(&mut self, mut entries: Entries) {
        for (digest, came) in self.held().iter().chain(&self.waiting) {
            entries.put(digest, came);
        }
        self.known = entries;
    }

    fn say(&mut self, which: usize, line: String) {
        if !std::mem::replace(&mut self.said[which], true) {
            self.line = Some(line);
        }
    }

    fn say_unreadable(&mut self, why: &str) {
        self.unreadable = true;
        self.say(
            0,
            format!(
                "The program's list of the scripts that are yours ({RECORD}) does not read ({why}). It is tried again with \
                 the next script that you open."
            ),
        );
    }

    fn say_damaged(&mut self) {
        self.say(
            0,
            format!(
                "The program's list of the scripts that are yours ({RECORD}) is damaged and not in use. It is kept beside \
                 a new one. A script of yours that you open may read as imported now; copy its text into a new script to \
                 make it yours again."
            ),
        );
    }
}

struct Shared {
    folder: PathBuf,
    state: Mutex<State>,
    wake: Condvar,
}

impl Shared {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Reads the file again if it is another one.
    fn refresh(&self, state: &mut State) {
        let path = self.folder.join(RECORD);
        let now = stamp(&path);
        if now == state.stamp && !state.unreadable {
            return;
        }
        state.unreadable = false;
        match look(&path) {
            Look::None => {}
            Look::Whole(entries) => state.take(entries),
            Look::Damaged => {
                state.say_damaged();
                state.due = true;
            }
            Look::Unreadable(why) => state.say_unreadable(&why),
        }
        state.stamp = now;
    }

    /// Writes what is due, until the record ends.
    fn work(&self) {
        let mut state = self.lock();
        loop {
            while !state.due && !state.closing {
                if state.failed {
                    let waited = self.wake.wait_timeout(state, RETRY).unwrap_or_else(PoisonError::into_inner);
                    state = waited.0;
                    state.due |= waited.1.timed_out();
                } else {
                    state = self.wake.wait(state).unwrap_or_else(PoisonError::into_inner);
                }
            }
            state.due = false;
            let closing = state.closing;
            let replaced = std::mem::take(&mut state.replaced);
            let load = Load { told: state.waiting.clone(), held: state.held(), replaced };
            drop(state);
            // With nothing to say, a record that does not read is left where it is.
            let idle = load.told.is_empty() && load.held.is_empty();
            if let Some(Look::Unreadable(why)) = idle.then(|| look(&self.folder.join(RECORD))) {
                state = self.lock();
                state.say_unreadable(&why);
                state.failed = true;
                if closing {
                    return;
                }
                continue;
            }
            let known = || self.lock().known.clone();
            let written = write(&self.folder, &load, &known, PATIENCE, &mut |_| Ok(()));
            state = self.lock();
            state.failed = written.is_err();
            match written {
                Ok(Written { entries, stamp, aside }) => {
                    state.waiting.drain(..load.told.len());
                    state.take(entries);
                    state.stamp = stamp;
                    if aside {
                        state.say_damaged();
                    }
                }
                Err(why) => state.say(
                    1,
                    format!(
                        "The program's list of the scripts that are yours ({RECORD}) is not written yet ({why}). It is \
                         tried again. Until then a script that you save now may read as imported after a restart."
                    ),
                ),
            }
            if closing {
                return;
            }
        }
    }
}

/// Writes down on the caller's thread, which may wait, that the text with `digest` came as `came` says. Once `stopped` says
/// so, it waits no longer and writes nothing.
pub fn note_now(folder: &Path, digest: &str, came: &Came, stopped: &dyn Fn() -> bool) -> Result<(), String> {
    let load = Load { told: vec![(digest.to_owned(), came.fitting())], held: Vec::new(), replaced: Vec::new() };
    let mut hook = |step| match step {
        WriteStep::Lock if stopped() => Err(io::Error::from(ErrorKind::Interrupted)),
        _ => Ok(()),
    };
    write(folder, &load, &Entries::default, PATIENCE, &mut hook).map(drop)
}

/// The record in one folder, as one host uses it.
pub struct Record {
    shared: Arc<Shared>,
    thread: Option<JoinHandle<()>>,
    ended: bool,
}

impl Record {
    /// The record in `folder`, which need not exist. Nothing is read or written yet.
    pub fn new(folder: &Path) -> Record {
        let shared = Shared { folder: folder.to_owned(), state: Mutex::default(), wake: Condvar::new() };
        Record { shared: Arc::new(shared), thread: None, ended: false }
    }

    /// Has the file read on the record's own thread, and a damaged one set aside there.
    pub fn preload(&mut self) {
        self.shared.lock().due = true;
        self.wake();
    }

    /// What is known of the text with `digest`, by this program window or by another one that wrote it down.
    pub fn find(&mut self, digest: &str) -> Finding {
        let mut state = self.shared.lock();
        // Nothing that another window knows is better than this.
        if state.known.get(digest) != Some(&Came::Own) {
            self.shared.refresh(&mut state);
        }
        let finding = state.finding(digest);
        // It is used, so it goes to the newer half with the next write.
        if let Finding::Came(came) = &finding {
            if state.known.moves(digest) {
                state.known.put(digest, came);
                state.waiting.push((digest.to_owned(), came.clone()));
            }
        }
        let due = state.due;
        drop(state);
        if due {
            self.wake();
        }
        finding
    }

    /// The same for a question that is no use of the text: the text keeps its place, and nothing is written down.
    pub fn look(&self, digest: &str) -> Finding {
        let mut state = self.shared.lock();
        self.shared.refresh(&mut state);
        state.finding(digest)
    }

    /// The text with `digest` was saved, kept with a session or run, and came as `came` says. It is written down soon, and
    /// the call does not wait for that.
    pub fn note(&mut self, digest: &str, came: &Came) {
        if !is_sha256_hex(digest) {
            return;
        }
        let came = came.fitting();
        let mut state = self.shared.lock();
        state.known.put(digest, &came);
        state.replaced.retain(|replaced| replaced != digest);
        let told = (digest.to_owned(), came);
        if !state.waiting.contains(&told) {
            state.waiting.push(told);
        }
        state.due = true;
        drop(state);
        self.wake();
    }

    /// The open script `id` has the text with `digest` in its file: the entry stays while the script is open. The text that
    /// the script had before is one of the first to go, unless another open script has it.
    pub fn hold(&mut self, id: &str, digest: &str) {
        let mut state = self.shared.lock();
        state.replaced.retain(|replaced| replaced != digest);
        let before = state.held.insert(id.to_owned(), digest.to_owned());
        if let Some(before) = before.filter(|before| !state.held.values().any(|held| held == before)) {
            state.replaced.push(before);
        }
    }

    /// The script `id` was closed, or every script.
    pub fn release(&mut self, id: Option<&str>) {
        let held = &mut self.shared.lock().held;
        match id {
            Some(id) => drop(held.remove(id)),
            None => held.clear(),
        }
    }

    /// What the solver must be told of the record, once.
    pub fn take_line(&mut self) -> Option<String> {
        self.shared.lock().line.take()
    }

    /// Starts the thread, or wakes it. Without a thread the end of the record writes.
    fn wake(&mut self) {
        if self.thread.is_none() {
            self.thread = self.start();
        }
        self.shared.wake.notify_all();
    }

    fn start(&self) -> Option<JoinHandle<()>> {
        let shared = self.shared.clone();
        thread::Builder::new().name("c600 workspace record".to_owned()).spawn(move || shared.work()).ok()
    }

    /// Ends the record: its thread writes what waits, puts the entries of the open scripts back that another window
    /// dropped, and returns. The caller joins it, where it may wait.
    pub fn end(mut self) -> Option<JoinHandle<()>> {
        self.finish()
    }

    fn finish(&mut self) -> Option<JoinHandle<()>> {
        if std::mem::replace(&mut self.ended, true) {
            return None;
        }
        let mut state = self.shared.lock();
        state.closing = true;
        let idle = state.waiting.is_empty() && state.held.is_empty();
        drop(state);
        if self.thread.is_none() && !idle {
            self.thread = self.start();
        }
        self.shared.wake.notify_all();
        self.thread.take()
    }
}

impl Drop for Record {
    fn drop(&mut self) {
        if let Some(thread) = self.finish() {
            let _ = thread.join();
        }
    }
}

#[cfg(test)]
mod tests;
