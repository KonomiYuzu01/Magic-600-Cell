//! A backup of a solve in a folder that the solver chose, and the way back (K2's package W7): the host's half of
//! `file.session.backup` over the store's archive ([`c600_session::persist::backup`]).
//!
//! A backup is one file, [`FILE`], in the solver's folder, which may hold other files of theirs. It holds the solve at one
//! moment: its whole history, its workspace, and the texts of its open documents, saved or not. Of a document's file it has the
//! name and no folder. A picture that lies in the folder beside its notebook's file is not in it, and the result names that
//! folder.
//!
//! ## Backing up: [`m6h_backup_start`]
//!
//! It asks for `{"folder", "replace"?}` and answers the receipt of the row at once, with `folder` as it was asked for, and
//! `file`, the backup's name in the receipts and results. `*out_job` gets the number of the job, or 0 when it is refused,
//! as when one runs already. Nobody looks at the folder for that answer, as it may lie on a drive that sleeps or on a share
//! that is gone: what is wrong with it is said by the job. The job is one of the session's: [`crate::results::m6h_jobs`]
//! has its progress, [`crate::results::m6h_job_cancel`] stops it, and its one receipt has it as `job`. The solver goes on
//! meanwhile, and the backup holds the moment of the request, whatever they turn before the copy begins. A look that still
//! runs ends with it, and the window looks again once the job has its receipt.
//!
//! - `completed`: the result ([`crate::results::m6h_job_result`]) is a `document` whose value has `publication`, `file`, and
//!   as `manifest` `{"session", "puzzle", "step", "turns", "bytes", "replaced"}`: the last step that the backup holds, how
//!   many turns stand there, the size of the file, and whether an earlier backup of this solve gave way to it. Where the
//!   backup lacks a picture that a text in it names, the `manifest` has `pictures_left` and `message` too, the sentence that the
//!   window shows ([`c600_session::documents::backup::Capture::pictures_left`]). With
//!   `publication` `published` all is well. With `uncertain` the backup got its name, and `problem` has a code and a sentence
//!   for what is not known. [`UNCONFIRMED`]: it reads back whole, and the folder could not confirm that it outlasts a power
//!   cut, as a network folder cannot. [`UNCHECKED`]: the folder did not answer any more after that, as when a drive is pulled
//!   out, and nobody read the backup again. A look says whether it is whole.
//! - `failed`: no backup was written, what was in the folder is there still, and the receipt has the code and a sentence.
//! - `cancelled`: a stop came in time, and no backup was written.
//! - `unknown_outcome`: the folder went away while the file got its name. A look says what is there.
//!
//! Closing the solve or the program stops the copy too, and waits for no drive. A window that wants the backup done waits for
//! its receipt first. A drive that does not answer keeps the stopped copy's thread, and with it the solve's lock: until it
//! answers, or this program ends, the solve does not open again (`KN4:busy.session_locked`).
//!
//! A backup goes over an earlier one only when that is of the same solve and has no step that the solve lacks. Every other
//! file of its name stays: another solve's backup ([`OTHER_SOLVE`]), one with steps that this solve has not
//! ([`HOLDS_MORE`]), one that does not read ([`UNREADABLE`]), what is no backup ([`OTHER_FILE`]), a link ([`LINK`]), and
//! what came there while the copy was written ([`CHANGED`]).
//!
//! An earlier backup of the same solve can also have texts that the solve has not any more, as after a document was closed or
//! changed. A text that was only continued is there still. Such a backup stays too ([`HOLDS_TEXTS`]), and the message names the
//! texts. The window asks the solver then, and sends the request again with `"replace": true`, which lets the texts go and
//! nothing else. A macro, and what the solver wrote beside one, is a step. How the window was arranged is no text: the newer
//! backup has it as it is then.
//!
//! ## Looking: [`m6h_backup_look`]
//!
//! It asks for `{"look", "folder"}`, where `look` is the window's own number for one look. It waits for nothing and changes
//! nothing: the answer is `{"version", "look", "status": "pending", "progress"}` until the look is done, and the window asks
//! again in a later frame. Another number begins another look and ends the one before. No solve needs to be open. Then the
//! answer has `status` `ready` and:
//!
//! - `whole`: whether the whole backup was read and every piece of it is the one that was written.
//! - `why`: null when its solve can come back; else [`Why`] not, in one word, and `message`, the same as a sentence. Only the
//!   word `menu` is said of a whole backup, and only once this program had a solve open, whose twists it knows. The way back
//!   always looks at them.
//! - `backup`, of a whole one: `{"session", "puzzle", "practice", "step", "turns", "bytes", "written", "last"}`. `written` is
//!   when the file was written, in milliseconds since 1970, which a copy of the file can change; `last` is when the newest
//!   step was made, as the solve itself recorded it, or null.
//! - `solves`, for a whole one: each solve of the same identity in this program's list ([`crate::solves`]), and the open one
//!   wherever it is, as `{"folder", "relation"}`. `relation` says how the backup stands to it: the `same` steps, `newer`,
//!   `older`, `apart` when each has steps that the other lacks, or `unread` when the solve does not say. The steps decide,
//!   and no time.
//!
//! ## Bringing back: [`m6h_backup_restore`]
//!
//! It asks for `{"folder", "session"?, "menu"?}` and begins an opening ([`crate::lifecycle::m6h_lifecycle_start`]) that leaves
//! the open solve open. The solve becomes one of its own in a new folder: `session`, or a new one beside the other solves. It
//! never goes over a solve, joins one or closes one. The job's row is [`RESTORE_ROW`]. Once it waits, everything was read,
//! checked and replayed, and [`crate::lifecycle::m6h_lifecycle_take`] gives the solve its place. That is done beside the frame
//! too: the call is answered `KN7:busy.lane_full` until the solve has its place, and the window asks again in a later frame.
//! Then the answer has the solve as `made`, `{"folder", "session", "puzzle", "step"}`, and `session.resume` opens it there as
//! every other one. A stop that comes once the solve is getting its place is too late: the opening ends as `committed`.
//! What is wrong with a folder is said by the receipt of the opening, never by the request.

use std::io::{self, ErrorKind, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use c600_command::documents::BACKUP_ROW;
use c600_command::Status;
use c600_kernel::json::{self, Value};
use c600_kernel::{IdentityBlock, Kernel};
use c600_session::persist::backup::{Backup, Phase, Progress, Staged};
use c600_session::Fresh;

use crate::{lifecycle, services, utf8, with_host, Failure, ShellHost};
use crate::{M6H_E_HOST, M6H_E_INVALID_ARGUMENT, M6H_E_SESSION};

mod book;
mod carrier;
mod look;
mod service;

pub(crate) use carrier::reaches;
#[doc(hidden)]
pub use carrier::{watch, Act, Watch};
pub(crate) use look::Looks;
pub(crate) use service::keep;

/// The name of a backup in the folder that the solver chose.
pub const FILE: &str = "solve.c600backup";
/// The name of the way back among the jobs and the receipts. It is no row of the command layer: no solve is open for it.
pub const RESTORE_ROW: &str = "file.session.restore";

/// The folder is not there, does not open, or belongs to a solve.
pub const FOLDER: &str = "m6h:backup.folder";
/// The system lets no file be written there.
pub const NOT_WRITABLE: &str = "m6h:backup.not_writable";
/// Another save of this program writes the file, or a copy that was stopped still has it.
pub const IN_USE: &str = "m6h:backup.in_use";
/// The folder has another solve's backup.
pub const OTHER_SOLVE: &str = "m6h:backup.other_solve";
/// The backup in the folder has steps that the solve has not.
pub const HOLDS_MORE: &str = "m6h:backup.holds_more";
/// The backup in the folder has texts that the solve has not: the solver may let them go.
pub const HOLDS_TEXTS: &str = "m6h:backup.holds_texts";
/// The backup in the folder does not read, so nobody knows whose it is.
pub const UNREADABLE: &str = "m6h:backup.unreadable";
/// What has the backup's name is none.
pub const OTHER_FILE: &str = "m6h:backup.other_file";
/// What has the backup's name is a link or a file with a second name.
pub const LINK: &str = "m6h:backup.link";
/// Another file got the name, or another folder the place, while the copy was written.
pub const CHANGED: &str = "m6h:backup.changed";
/// The files of the solve itself do not read whole.
pub const SOLVE_DAMAGED: &str = "m6h:backup.solve_damaged";
/// The copy did not read back as it was written.
pub const NOT_READ_BACK: &str = "m6h:backup.not_read_back";
/// The system refused a step for another reason than those above.
pub const NOT_WRITTEN: &str = "m6h:backup.not_written";

/// The backup is there and reads back whole, and the folder cannot confirm that it outlasts a power cut.
pub const UNCONFIRMED: &str = "m6h:backup.unconfirmed";
/// The backup got its name, and after that nobody could look at it.
pub const UNCHECKED: &str = "m6h:backup.unchecked";

/// Why no solve comes back from what is in a folder.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Why {
    Folder,
    Missing,
    Unfinished,
    Link,
    Other,
    Version,
    Damaged,
    Model,
    Menu,
    Unread,
}

impl Why {
    pub fn name(self) -> &'static str {
        match self {
            Why::Folder => "folder",
            Why::Missing => "missing",
            Why::Unfinished => "unfinished",
            Why::Link => "link",
            Why::Other => "other",
            Why::Version => "version",
            Why::Damaged => "damaged",
            Why::Model => "model",
            Why::Menu => "menu",
            Why::Unread => "unread",
        }
    }

    fn sentence(self) -> &'static str {
        match self {
            Why::Folder => "the folder is not there or does not open",
            Why::Missing => "the folder has no backup of a solve",
            Why::Unfinished => "a backup was begun in the folder and not finished, so there is none",
            Why::Link => "the backup is a link or has a second name, so it is not read",
            Why::Other => "the file that has a backup's name is no backup of a solve",
            Why::Version => "the backup was written by another version of the program, which this one does not read",
            Why::Damaged => "the backup is damaged: a part of it is missing or is not what was written",
            Why::Model => "the backup is of another model of the puzzle",
            Why::Menu => "the backup's solve was made with other twists than this program has",
            Why::Unread => "the system does not let the backup be read",
        }
    }
}

/// [`Why`] with what the system said, if it did.
#[derive(Clone, Debug)]
pub(crate) struct Unfit {
    why: Why,
    said: Option<String>,
}

impl From<Why> for Unfit {
    fn from(why: Why) -> Unfit {
        Unfit { why, said: None }
    }
}

impl Unfit {
    fn unread(e: &io::Error) -> Unfit {
        Unfit { why: Why::Unread, said: Some(e.to_string()) }
    }

    fn message(&self) -> String {
        let said = self.said.iter().map(|said| format!(": {said}")).collect::<String>();
        format!("{}{said}", self.why.sentence())
    }

    pub(crate) fn failure(&self) -> Failure {
        (M6H_E_SESSION, format!("m6h:backup.{}: {}", self.why.name(), self.message()))
    }
}

/// The refusal of a file that got the backup's name while its copy was written.
fn changed() -> c600_command::Error {
    c600_command::Error::new(
        CHANGED,
        "another file got the backup's name meanwhile, and it stays: no backup was written",
    )
}

fn held<T>(kept: &Mutex<T>) -> MutexGuard<'_, T> {
    kept.lock().unwrap_or_else(PoisonError::into_inner)
}

fn text(text: &str) -> Value {
    Value::String(text.to_owned())
}

/// How far a job is, for the window. `total` is 0 until it is known.
#[derive(Default)]
struct Course {
    done: AtomicU64,
    total: AtomicU64,
}

impl Course {
    fn set(&self, done: usize, total: usize) {
        self.total.store(total as u64, Ordering::Relaxed);
        self.done.store(done as u64, Ordering::Relaxed);
    }

    fn read(&self) -> Option<(u64, u64)> {
        let total = self.total.load(Ordering::Relaxed);
        (total > 0).then(|| (self.done.load(Ordering::Relaxed).min(total), total))
    }
}

/// The open solve, as its backup needs it.
#[derive(Clone)]
struct Here {
    folder: PathBuf,
    /// The workspace as it was saved last.
    workspace: Arc<Vec<u8>>,
    /// The model and the twist menu.
    identity: IdentityBlock,
}

/// What the solver chose for a backup.
#[derive(Clone)]
struct Goes {
    /// The name of the folder in the row.
    name: String,
    folder: PathBuf,
    /// Whether an earlier backup goes with the texts that only it has.
    replace: bool,
}

#[derive(Default)]
struct Papers {
    solve: Option<Here>,
    /// While the row runs.
    chosen: Option<Goes>,
    course: Arc<Course>,
}

/// What the host and the document service of its layer tell each other of a session's backups. Its clones are one.
#[derive(Clone, Default)]
pub(crate) struct Desk(Arc<Mutex<Papers>>);

impl Desk {
    fn solve(&self) -> Option<Here> {
        held(&self.0).solve.clone()
    }

    /// How far the copy is that runs.
    pub(crate) fn progress(&self) -> Option<(u64, u64)> {
        held(&self.0).course.read()
    }
}

/// Tells the desk of the solve that is open now, or whose workspace was just saved. A measured run is no solve of the
/// solver's, and has no backup.
pub(crate) fn follow(shell: &mut ShellHost) {
    let solve = shell.lifecycle.stands().map(|(folder, saved)| (folder.to_owned(), saved.canonical().into_bytes()));
    let Some(turns) = shell.turns.as_mut() else { return };
    let here = solve.and_then(|(folder, workspace)| {
        let identity = turns.pinned_identity().ok()?;
        Some(Here { folder, workspace: Arc::new(workspace), identity })
    });
    shell.looks.identity = here.as_ref().map(|here| here.identity.clone()).or(shell.looks.identity.take());
    held(&turns.services().backup.0).solve = here;
}

/// The name of the solver's folder in the row and in its receipts, which take no path. It is for reading only: the folder
/// itself is the one that they chose.
fn granted(folder: &Path) -> String {
    let name = folder.file_name().map(|name| name.to_string_lossy()).unwrap_or_default();
    let name: String = name.chars().map(|c| if c.is_control() || r"\/:".contains(c) { '_' } else { c }).collect();
    if matches!(name.as_str(), "" | "." | "..") {
        "backup".to_owned()
    } else {
        name
    }
}

/// The fields of a request, each of them one of `allowed`.
unsafe fn request(request: *const u8, len: usize, allowed: &[&str]) -> Result<Value, Failure> {
    let bad = || (M6H_E_INVALID_ARGUMENT, format!("a request for a backup is an object with {}", allowed.join(", ")));
    // SAFETY: the caller's.
    let asked = json::parse(unsafe { utf8(request, len, "request")? }.as_bytes()).map_err(|_| bad())?;
    if asked.as_object().is_none_or(|fields| fields.keys().any(|key| !allowed.contains(&key.as_str()))) {
        return Err(bad());
    }
    Ok(asked)
}

/// The folder that `asked` names as `key`, if it names one.
fn folder(asked: &Value, key: &str) -> Result<Option<PathBuf>, Failure> {
    let Some(named) = asked.get(key) else { return Ok(None) };
    let folder = named.as_str().map(PathBuf::from).filter(|folder| folder.is_absolute());
    folder.map(Some).ok_or_else(|| (M6H_E_INVALID_ARGUMENT, format!("`{key}` is the absolute path of a folder")))
}

fn chosen(asked: &Value) -> Result<PathBuf, Failure> {
    folder(asked, "folder")?.ok_or_else(|| (M6H_E_INVALID_ARGUMENT, "a backup needs its `folder`".to_owned()))
}

/// Backs the open solve up into a folder: `request` is `{"folder", "replace"?}`. The module's text has the answer
/// ([`crate::m6h_answer`]) and how the job ends. `*out_job` gets the job's number, or 0.
///
/// # Safety
/// The handle is live and exclusive. The request points to len readable bytes and `out_job` is writable.
#[no_mangle]
pub unsafe extern "C" fn m6h_backup_start(
    handle: *mut ShellHost,
    request: *const u8,
    len: usize,
    out_job: *mut u64,
) -> i32 {
    if out_job.is_null() {
        return M6H_E_INVALID_ARGUMENT;
    }
    // SAFETY: the contract.
    unsafe {
        with_host(handle, |shell| {
            out_job.write(0);
            let asked = self::request(request, len, &["folder", "replace"])?;
            let folder = chosen(&asked)?;
            let replace = match asked.get("replace") {
                None => false,
                Some(Value::Bool(replace)) => *replace,
                Some(_) => return Err((M6H_E_INVALID_ARGUMENT, "`replace` is true or false".to_owned())),
            };
            shell.drain_keys()?;
            // A look that still runs has the earlier backup open, and that would keep its name on Windows.
            shell.looks.end();
            let turns = shell.turns()?;
            let desk = turns.services().backup.clone();
            let (name, session) = (granted(&folder), turns.position().revision.session.clone());
            let destination = format!("{name}/{FILE}");
            let asked = folder.to_string_lossy().into_owned();
            held(&desk.0).chosen = Some(Goes { name, folder, replace });
            let args = json::object([("session", text(&session)), ("destination", text(&destination))]);
            let receipt = turns.invoke(BACKUP_ROW, args);
            held(&desk.0).chosen = None;
            shell.reconcile();
            let receipt = receipt.map_err(|e| (M6H_E_HOST, e))?;
            if let Status::Running(job) = receipt.status {
                out_job.write(job);
            }
            let mut answer = services::stamped(receipt.to_json(), &shell.opening);
            if let Value::Object(fields) = &mut answer {
                fields.insert("folder".to_owned(), text(&asked));
                fields.insert("file".to_owned(), text(&destination));
            }
            shell.answer = answer.canonical();
            Ok(())
        })
    }
}

/// Looks at the backup in a folder: `request` is `{"look", "folder"}`. The module's text has the answer
/// ([`crate::m6h_answer`]).
///
/// # Safety
/// The handle is live and exclusive. The request points to len readable bytes.
#[no_mangle]
pub unsafe extern "C" fn m6h_backup_look(handle: *mut ShellHost, request: *const u8, len: usize) -> i32 {
    // SAFETY: the contract.
    unsafe {
        with_host(handle, |shell| {
            let asked = self::request(request, len, &["look", "folder"])?;
            let look = asked.get("look").and_then(Value::as_i64).filter(|look| *look >= 0);
            let look = look.ok_or_else(|| (M6H_E_INVALID_ARGUMENT, "`look` is a whole number from 0".to_owned()))?;
            let folder = chosen(&asked)?;
            let open = shell.lifecycle.stands().map(|(folder, _)| folder.to_owned());
            shell.answer = shell.looks.at(look, folder, &shell.kernel, open)?.canonical();
            Ok(())
        })
    }
}

/// Begins to bring the solve of a backup back as one of its own: `request` is `{"folder", "session"?, "menu"?}`, with the
/// new solve's folder, which is not there yet, and the twist menu's file, which is the open solve's when it is not named.
/// `*out_job` gets the number of the opening. The module's text says how it ends.
///
/// # Safety
/// The handle is live and exclusive. The request points to len readable bytes and `out_job` is writable.
#[no_mangle]
pub unsafe extern "C" fn m6h_backup_restore(
    handle: *mut ShellHost,
    request: *const u8,
    len: usize,
    out_job: *mut u64,
) -> i32 {
    if out_job.is_null() {
        return M6H_E_INVALID_ARGUMENT;
    }
    // SAFETY: the contract.
    unsafe {
        with_host(handle, |shell| {
            out_job.write(0);
            let asked = self::request(request, len, &["folder", "session", "menu"])?;
            let (from, place) = (chosen(&asked)?, folder(&asked, "session")?);
            shell.drain_keys()?;
            out_job.write(lifecycle::bring_back(shell, from, place, &asked)?);
            Ok(())
        })
    }
}

/// A backup, open for one who does not wait for its drive once told to stop.
pub(crate) struct Found {
    file: PathBuf,
    shared: carrier::Shared,
    book: book::Book,
}

impl Found {
    fn of((file, shared): (PathBuf, carrier::Shared)) -> Result<Found, Unfit> {
        let book = book::Book::open(shared.clone()).map_err(|why| said(why, &shared))?;
        Ok(Found { file, shared, book })
    }

    /// The backup in `folder`. The caller waits for the drive only until `stop` is set.
    pub(crate) fn open(folder: &Path, stop: &Arc<AtomicBool>) -> Result<Found, Unfit> {
        Found::of(carrier::open_patiently(folder, stop)?)
    }

    /// How many pieces the store reads, of the solve that has `steps` steps.
    pub(crate) fn sizes(&self) -> Result<(usize, u64), Unfit> {
        Ok((self.book.members(), self.book.step()?))
    }

    /// The length of the file.
    fn size(&self) -> Result<u64, Unfit> {
        self.shared.clone().seek(SeekFrom::End(0)).map_err(|e| Unfit::unread(&e))
    }

    pub(crate) fn session(&self) -> Result<&str, Unfit> {
        Ok(self.book.session()?)
    }

    /// The model and the twist menu that its solve has.
    pub(crate) fn menu(&self) -> Result<Option<IdentityBlock>, Unfit> {
        Ok(self.book.menu()?)
    }

    /// Reads all of it and checks every piece. `goes_on` is told how many pieces are read.
    fn verify(&self, kernel: &Kernel, goes_on: &dyn Fn(usize), stop: &AtomicBool) -> Result<(), Unfit> {
        let menu = self.book.menu()?;
        let disk = carrier::Carrier::read(&self.file, self.shared.clone());
        let progress = &mut |at: Progress| goes_on(at.members);
        let read = Backup::new(kernel, menu.as_ref(), &disk).verify(&self.file, progress, stop);
        read.map(drop).map_err(|e| self.unfit(kernel, &e))
    }

    /// [`Found::verify`], and the solve in the new folder of `fresh`, which only this program knows yet.
    pub(crate) fn stage(
        &self,
        kernel: &Kernel,
        fresh: Fresh,
        goes_on: &dyn Fn(usize),
        stop: &AtomicBool,
    ) -> Result<Staged, Failure> {
        let menu = self.book.menu().map_err(|why| Unfit::from(why).failure())?;
        let disk = carrier::Carrier::read(&self.file, self.shared.clone());
        let progress = &mut |at: Progress| {
            if at.phase == Phase::Unpack {
                goes_on(at.members);
            }
        };
        let staged = Backup::new(kernel, menu.as_ref(), &disk).stage(&self.file, fresh, progress, stop);
        staged.map_err(|e| match self.fault(kernel, &e) {
            Some(unfit) => unfit.failure(),
            // The backup read well: it is the new solve's folder that does not take it.
            None => {
                let code = format!("{}: ", e.code);
                let why = e.detail.strip_prefix(&code).unwrap_or(&e.detail);
                (M6H_E_SESSION, format!("{code}the solve could not be written: {why}"))
            }
        })
    }

    fn unfit(&self, kernel: &Kernel, e: &c600_command::Error) -> Unfit {
        self.fault(kernel, e).unwrap_or(Unfit { why: Why::Unread, said: Some(e.detail.clone()) })
    }

    /// What `e` says against the backup, if it is the backup that it speaks of.
    fn fault(&self, kernel: &Kernel, e: &c600_command::Error) -> Option<Unfit> {
        use c600_session::persist::codes::{DIGEST, FORMAT, IDENTITY, SIZE, VERSION};
        let refused = self.shared.take_refused();
        match e.code {
            _ if refused.is_some() => refused.as_ref().map(Unfit::unread),
            VERSION => Some(Why::Version.into()),
            IDENTITY if !self.book.of(kernel) => Some(Why::Model.into()),
            DIGEST | FORMAT | IDENTITY | SIZE => Some(Why::Damaged.into()),
            _ => None,
        }
    }
}

/// `why`, with what the system said where it was the system.
fn said(why: Why, file: &carrier::Shared) -> Unfit {
    let refused = file.take_refused().filter(|e| why == Why::Unread && e.kind() != ErrorKind::UnexpectedEof);
    Unfit { why, said: refused.map(|e| e.to_string()) }
}

/// Whether two solves have the same model and the same twists.
pub(crate) fn alike(a: &IdentityBlock, b: &IdentityBlock) -> bool {
    c600_command::identity_json(a) == c600_command::identity_json(b)
}
