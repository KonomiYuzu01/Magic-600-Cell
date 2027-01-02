//! The list of the user's solves (K2 gap package 18, draft): what stands in the folder that new solves go to, for the window to
//! show and the solver to open one of.
//!
//! A thread of its own looks at that folder, which is [`sessions_root`] and no other one: a request names none, and no link is
//! followed out of it. It reads the first records of each journal, whatever the journal's length, and the whole journals of
//! the newest solves of a page up to [`WHOLE`] bytes in all, to find damage (K2 W12). It takes no lock, writes nothing and
//! replays nothing, so an entry says nothing of the state of its solve.
//!
//! ## The answer of [`m6h_solve_list`]
//!
//! `{"version", "look", "status": "pending"}` until the page is there: the window asks again in a later frame. Then
//! `{"version", "look", "status": "ready", "from", "total", "solves"}`. `look` is the window's own number for one look at the
//! folder: another number looks anew, and the pages of one number hold together, whatever changes on the disk meanwhile. The
//! last written solve comes first, and what has a practice copy's name comes after all others. An entry is
//! `{"folder", "written", "size", "practice", "puzzle", "open", "why", "checked", "whole", "stands"}`:
//!
//! - `written` is when its journal was last written, in milliseconds since 1970, or the folder where it has none, and `size`
//!   the journal's length in bytes.
//! - `practice` says that it is a practice copy, and `puzzle` which puzzle it was made with ([`Puzzle::NAMES`]), or null where
//!   the journal does not say so.
//! - `open` says that a program has it open now, this one included. It is null where the platform does not tell.
//! - `why` is null, or why it is no solve that opens: its creation is `unfinished`, it is a `link`, its journal is `missing`,
//!   `damaged`, of another `version` of the program, of `other` work than a solve, or it is `unread`, as the system refused it.
//!   Null is no promise: only an opening replays the journal, and where `checked` is false, nobody read it whole.
//! - `checked` says that the whole journal was read, with the objects that it cites. A solve that is open is not read, and
//!   nor is one behind the first [`WHOLE`] bytes of its page; its opening finds the damage.
//! - `whole` is null, or what stays of a damaged solve: `{"steps", "lost", "least", "says"}`. It is whole up to the step
//!   `steps`, `lost` steps after it are known to be lost, `least` says that more may be, and `says` is the sentence for the
//!   solver. The row `session.rescue` with `{"from": folder, "steps": steps, "confirm": true}` makes a new solve of the whole
//!   steps on the solver's yes to that sentence ([`crate::lifecycle`]). A damaged solve without `whole` has nothing to rescue.

//! - `stands` is null, which says that nobody knows it, or how the solve stands: `{"finished", "line", "name", "after"}`
//!   ([`c600_command::CommandLayer::stands_finished`]). The list replays nothing, so this is what the host wrote beside the
//!   journal when the solve was closed or its record read last (K2 P3.30, [`NOTE`]). A note of another version, of another
//!   session or of a journal with another length is none. It is no part of the save: nothing else reads it, and no opening
//!   needs it.

use std::cmp::Reverse;
use std::fs::{self, File};
use std::io::{ErrorKind, Read};
use std::path::{Path, PathBuf};
use std::sync::mpsc::TryRecvError;
use std::time::UNIX_EPOCH;

use c600_kernel::json::{self, Value};
use c600_session::code::DISK_FULL;
use c600_session::command_store::{self, SessionDisk, Whole};
use c600_session::journal::{self, Tail};
use c600_session::{fresh, sessions_root};

use crate::computing::Worker;
use crate::lifecycle::{looked, resolved, told, Stamp};
use crate::turns::Puzzle;
use crate::{utf8, with_host, Failure, ShellHost, WorkerWatch, M6H_E_INVALID_ARGUMENT, M6H_E_SESSION};

/// The version of this module's answers.
const VERSION: i64 = 1;
/// The entries of one page.
const PAGE: usize = 50;
/// How many bytes of journals one page reads whole. A journal that has no room is not read, and a smaller one behind it is.
const WHOLE: u64 = 64 << 20;

/// The note beside a journal, `{"version", "session", "journal", "stands"}`: how the solve stood when its journal had `journal`
/// bytes.
pub(crate) const NOTE: &str = "stands.json";
const NOTE_VERSION: i64 = 1;
/// More than any note of this version has: a name has at most a few hundred bytes.
const NOTE_BYTES: u64 = 16 << 10;

/// The look that a page belongs to, and the number of its first entry.
type Page = (i64, usize);

/// What the host keeps of the looks: the thread, the page it was asked for last, and the last one that it made.
#[derive(Default)]
pub(crate) struct Solves {
    worker: Option<Worker<Page, (Page, Result<Value, Failure>)>>,
    asked: Option<Page>,
    made: Option<(Page, Result<Value, Failure>)>,
    /// The note that was written last, and where.
    noted: Option<(PathBuf, String)>,
    pub(crate) watch: Option<WorkerWatch>,
}

impl Solves {
    /// The page, once it is made. The first call asks for it.
    fn page(&mut self, page: Page) -> Result<Option<Value>, Failure> {
        let ended = || (M6H_E_SESSION, "the look at the solves ended before it was done".to_owned());
        loop {
            match self.worker.as_ref().map(|worker| worker.done.try_recv()) {
                Some(Ok(made)) => self.made = Some(made),
                Some(Err(TryRecvError::Disconnected)) => {
                    (self.worker, self.asked) = (None, None);
                    return Err(ended());
                }
                Some(Err(TryRecvError::Empty)) | None => break,
            }
        }
        if let Some((_, made)) = self.made.as_ref().filter(|(of, _)| *of == page) {
            return made.clone().map(Some);
        }
        if self.asked != Some(page) {
            if self.worker.is_none() {
                let (mut listed, watch) = (None, self.watch.clone());
                let make = move |page| {
                    watch.iter().for_each(|watch| watch());
                    (page, look(page, &mut listed))
                };
                self.worker = Worker::start("c600-shell-solves", make);
            }
            self.worker.as_ref().and_then(|worker| worker.submit(page).ok()).ok_or_else(ended)?;
            self.asked = Some(page);
        }
        Ok(None)
    }
}

/// One name in the folder of the solves, before anything in it is read.
pub(crate) struct Found {
    pub(crate) folder: PathBuf,
    pub(crate) link: bool,
    pub(crate) copy: bool,
    written: Option<i64>,
    size: u64,
}

fn look((look, from): Page, listed: &mut Option<(i64, Vec<Found>)>) -> Result<Value, Failure> {
    if listed.as_ref().is_none_or(|(of, _)| *of != look) {
        *listed = Some((look, list()?));
    }
    let all = listed.as_ref().map_or(&[][..], |(_, all)| all);
    let mut room = WHOLE;
    Ok(json::object([
        ("version", Value::Int(VERSION)),
        ("look", Value::Int(look)),
        ("status", Value::String("ready".into())),
        ("from", Value::Int(from as i64)),
        ("total", Value::Int(all.len() as i64)),
        ("solves", Value::Array(all.iter().skip(from).take(PAGE).map(|found| entry(found, &mut room)).collect())),
    ]))
}

/// Every folder and every link beside the solves, in the order of the list. A reason names no path.
pub(crate) fn list() -> Result<Vec<Found>, Failure> {
    let fail = |e| (M6H_E_SESSION, format!("the folder of the solves does not read: {e}"));
    let root = sessions_root().map_err(fail)?;
    let entries = match fs::read_dir(&root) {
        // Nobody made a solve yet.
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
        entries => entries.map_err(fail)?,
    };
    // In the spelling that the host gives the folder of the open solve.
    let root = resolved(&root)?;
    let mut all = Vec::new();
    for entry in entries {
        let entry = entry.map_err(fail)?;
        let kind = entry.file_type().map_err(fail)?;
        if !kind.is_dir() && !kind.is_symlink() {
            continue;
        }
        let (folder, link) = (root.join(entry.file_name()), kind.is_symlink());
        let journal = if link { None } else { folder.join("journal").symlink_metadata().ok() };
        let written =
            journal.as_ref().map(|about| about.modified()).or_else(|| Some(entry.metadata().ok()?.modified()));
        let since = written.and_then(|at| at.ok()?.duration_since(UNIX_EPOCH).ok());
        all.push(Found {
            copy: named_as_copy(&entry.file_name().to_string_lossy()),
            folder,
            link,
            written: since.map(|since| since.as_millis() as i64),
            size: journal.map_or(0, |about| about.len()),
        });
    }
    all.sort_by(|a, b| (a.copy, Reverse(a.written), &a.folder).cmp(&(b.copy, Reverse(b.written), &b.folder)));
    Ok(all)
}

/// Whether a folder has the name that the window gives a practice copy: `NAME-practice-N`, and `practice-N` before that.
pub(crate) fn named_as_copy(name: &str) -> bool {
    name.rsplit_once("practice-").is_some_and(|(of, number)| {
        (of.is_empty() || of.ends_with('-')) && !number.is_empty() && number.bytes().all(|b| b.is_ascii_digit())
    })
}

fn entry(found: &Found, room: &mut u64) -> Value {
    let (made, mut why) = match begun(found) {
        Ok(made) => (Some(made), None),
        Err(why) => (None, Some(why)),
    };
    let text = |text: &str| Value::String(text.into());
    let open = (why.is_none() && cfg!(windows)).then(|| held(&found.folder.join("lock")));
    let (mut checked, mut whole) = (false, None);
    if why.is_none() && open != Some(true) && found.size <= *room {
        *room -= found.size;
        (checked, why, whole) = damage(&found.folder);
    }
    json::object([
        ("folder", text(&found.folder.to_string_lossy())),
        ("written", found.written.map_or(Value::Null, Value::Int)),
        ("size", Value::Int(found.size as i64)),
        ("practice", made.map_or(Value::Null, |(practice, _)| Value::Bool(practice))),
        ("puzzle", made.and_then(|(_, puzzle)| puzzle).map_or(Value::Null, |puzzle| text(puzzle.name()))),
        ("open", open.map_or(Value::Null, Value::Bool)),
        ("why", why.map_or(Value::Null, text)),
        ("checked", Value::Bool(checked)),
        ("whole", whole.filter(Whole::worth).as_ref().map_or(Value::Null, told)),
        ("stands", why.is_none().then(|| stands(&found.folder, found.size)).flatten().unwrap_or(Value::Null)),
    ])
}

/// What the note beside the journal says of a journal of `size` bytes, or none where it is not of just this one.
fn stands(folder: &Path, size: u64) -> Option<Value> {
    let mut bytes = Vec::new();
    File::open(folder.join(NOTE)).ok()?.take(NOTE_BYTES).read_to_end(&mut bytes).ok()?;
    let note = json::parse(&bytes).ok()?;
    let of = |name: &str| note.get(name).and_then(Value::as_i64);
    if of("version") != Some(NOTE_VERSION) || of("journal") != i64::try_from(size).ok() {
        return None;
    }
    let session = session(folder)?;
    let stands = note.get("stands").filter(|_| note.get("session").and_then(Value::as_str) == Some(session.as_str()))?;
    matches!(stands.get("finished"), Some(Value::Bool(_))).then(|| stands.clone())
}

/// Writes how the open solve stands beside its journal, for the list. It is no step of the solve and no part of its save: what
/// keeps it from being written is told to nobody, and the list then does not know.
pub(crate) fn note(shell: &mut ShellHost) {
    let Some(folder) = crate::lifecycle::folder(&shell.lifecycle).map(Path::to_path_buf) else { return };
    let Some(turns) = shell.turns.as_mut() else { return };
    let session = turns.position().revision.session.clone();
    let Some(stands) = turns.layer().ok().and_then(|layer| layer.stands_finished()) else { return };
    let Ok(about) = folder.join("journal").symlink_metadata() else { return };
    let note = json::object([
        ("version", Value::Int(NOTE_VERSION)),
        ("session", Value::String(session)),
        ("journal", Value::Int(about.len() as i64)),
        ("stands", stands),
    ]);
    let note = (folder, note.canonical());
    if shell.solves.noted.as_ref() == Some(&note) {
        return;
    }
    // A note that is half written would be none; the one before it is of another length of the journal already.
    let fresh = note.0.join("stands.json.new");
    if fs::write(&fresh, &note.1).and_then(|()| fs::rename(&fresh, note.0.join(NOTE))).is_ok() {
        shell.solves.noted = Some(note);
    } else {
        let _ = fs::remove_file(&fresh);
    }
}

/// Reads the whole journal of a solve that begins well, without its lock: whether that could be done, why the solve does not
/// open, and what stays of it. What a program appends at this very moment is a torn end, which is no damage.
fn damage(folder: &Path) -> (bool, Option<&'static str>, Option<Whole>) {
    // Where it stands is the opening's to refuse.
    let Ok(disk) = SessionDisk::read_only(folder) else { return (false, None, None) };
    let stamp = Stamp::of(folder);
    match disk.read_once(true).and_then(|read| Ok((read.newer(), read.whole()?))) {
        Ok((true, _)) => (true, Some("version"), None),
        Ok((_, None)) => (true, None, None),
        Ok((_, whole)) => {
            // The question about it is asked from here.
            looked(stamp, whole.as_ref());
            (true, Some("damaged"), whole)
        }
        Err(e) if e.code == DISK_FULL => (false, Some("unread"), None),
        Err(_) => (true, Some("damaged"), None),
    }
}

/// Whether a program holds the lock file. On Windows its lock refuses every other handle the reading of the file, so this one
/// reads and never locks: an opening at this very moment finds the lock free.
fn held(lock: &Path) -> bool {
    const LOCK_VIOLATION: i32 = 33;
    let read = File::open(lock).and_then(|mut file| file.read(&mut [0]));
    read.is_err_and(|e| e.raw_os_error() == Some(LOCK_VIOLATION))
}

/// Whether the solve is a practice copy and the puzzle that it was made with, by the first records of its journal, or why it
/// is no solve that opens.
fn begun(found: &Found) -> Result<(bool, Option<Puzzle>), &'static str> {
    if found.link {
        return Err("link");
    }
    if fresh::is_unfinished(&found.folder).map_err(|_| "unread")? {
        return Err("unfinished");
    }
    let journal = found.folder.join("journal");
    match journal.symlink_metadata() {
        Ok(about) if about.is_symlink() => return Err("link"),
        Ok(about) if !about.is_file() => return Err("missing"),
        Err(e) if e.kind() == ErrorKind::NotFound => return Err("missing"),
        about => about.map_err(|_| "unread")?,
    };
    let mut file = File::open(journal).map_err(|_| "unread")?;
    kind(|| record(&mut file))
}

/// The session of the solve in `folder`, by the first record of its journal, if that reads.
pub(crate) fn session(folder: &Path) -> Option<String> {
    let start = record(&mut File::open(folder.join("journal")).ok()?).ok()??;
    start.get("session").and_then(Value::as_str).map(str::to_owned)
}

/// [`begun`] by the first records themselves, which `next` gives one after the other.
pub(crate) fn kind(
    mut next: impl FnMut() -> Result<Option<Value>, &'static str>,
) -> Result<(bool, Option<Puzzle>), &'static str> {
    let start = next()?.ok_or("damaged")?;
    let of = |record: &Value, name: &str| record.get(name).and_then(Value::as_str).map(str::to_owned);
    if of(&start, "record").as_deref() != Some("command_session") {
        return Err("other");
    }
    if of(&start, "format").as_deref() != Some(command_store::FORMAT) {
        return Err("version");
    }
    if of(&start, "profile").is_some_and(|profile| profile != "solving") {
        return Err("other");
    }
    // The host's own presses that made the solve come before the solver's.
    let made_by = |record: &Option<Value>, row: &str| {
        let action = record.as_ref().and_then(|record| record.get("transaction"));
        action.is_some_and(|action| {
            of(action, "row").as_deref() == Some(row) && of(action, "command").is_some_and(|c| c.starts_with("start/"))
        })
    };
    let (first, second) = (next()?, next()?);
    let practice = made_by(&first, "session.practice");
    let puzzle = if made_by(&second, "jumble.on") { Puzzle::JumbleOn } else { Puzzle::JumbleOff };
    Ok((practice, (practice || made_by(&first, "session.new")).then_some(puzzle)))
}

/// The next record of a journal, or none at its end and where a torn step is, which an opening cuts off. Nothing behind it is
/// read.
fn record(file: &mut File) -> Result<Option<Value>, &'static str> {
    let mut bytes = Vec::new();
    file.by_ref().take(8).read_to_end(&mut bytes).map_err(|_| "unread")?;
    // A header that is wrong names no length.
    let length = match bytes[..] {
        [a, b, c, d, ref check @ ..] if *check == [!a, !b, !c, !d] => u32::from_le_bytes([a, b, c, d]) as usize,
        _ => 0,
    };
    let rest = length.min(journal::MAX_PAYLOAD) as u64 + 32;
    file.by_ref().take(rest).read_to_end(&mut bytes).map_err(|_| "unread")?;
    let read = journal::scan(&bytes);
    match (read.payloads.first(), read.tail) {
        (Some(payload), _) => json::parse(payload).map(Some).map_err(|_| "damaged"),
        (None, Tail::Damaged(_)) => Err("damaged"),
        (None, _) => Ok(None),
    }
}

/// Asks for a page of the user's solves: `request` is `{"look", "from"}`, the look's number and the number of the page's first
/// entry, both whole numbers from 0. It waits for nothing. [`crate::m6h_answer`] has the answer that the module's text
/// describes. A folder that does not read refuses its look with the system's reason.
///
/// # Safety
/// The handle is live and exclusive. The request points to len readable bytes.
#[no_mangle]
pub unsafe extern "C" fn m6h_solve_list(handle: *mut ShellHost, request: *const u8, len: usize) -> i32 {
    unsafe {
        with_host(handle, |shell| {
            let bad =
                || (M6H_E_INVALID_ARGUMENT, "a look at the solves has `look` and `from`, two whole numbers".to_owned());
            let asked = json::parse(utf8(request, len, "look")?.as_bytes()).map_err(|_| bad())?;
            let number =
                |name: &str| asked.get(name).and_then(Value::as_i64).filter(|number| *number >= 0).ok_or_else(bad);
            let (look, from) = (number("look")?, number("from")?);
            if asked.as_object().is_none_or(|fields| fields.len() != 2) {
                return Err(bad());
            }
            let pending = || {
                let status = Value::String("pending".into());
                json::object([("version", Value::Int(VERSION)), ("look", Value::Int(look)), ("status", status)])
            };
            shell.answer = shell.solves.page((look, from as usize))?.unwrap_or_else(pending).canonical();
            Ok(())
        })
    }
}
