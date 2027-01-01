//! The look at a backup ([`super::m6h_backup_look`]), on a thread of its own that nobody waits for: a drive that does not
//! answer holds that thread and nothing else.

use std::fs::File;
use std::io::BufReader;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, TryRecvError};
use std::sync::Arc;
use std::time::UNIX_EPOCH;

use c600_kernel::json::{self, Value};
use c600_kernel::{IdentityBlock, Kernel};

use super::book::{relation, Book, Not};
use super::{alike, carrier, text, Course, Found, Unfit, Why};
use crate::{solves, Failure, M6H_E_SESSION};

/// The version of this module's answers.
const VERSION: i64 = 1;

/// What the host keeps of the looks.
#[derive(Default)]
pub(crate) struct Looks {
    now: Option<Look>,
    /// The model and the twists that this program's solves have, once one was open.
    pub(super) identity: Option<IdentityBlock>,
}

struct Look {
    number: i64,
    folder: PathBuf,
    stop: Arc<AtomicBool>,
    course: Arc<Course>,
    came: Receiver<Value>,
    made: Option<Value>,
}

impl Drop for Look {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
    }
}

/// What a look reads of the host.
struct Asked {
    folder: PathBuf,
    kernel: Arc<Kernel>,
    identity: Option<IdentityBlock>,
    /// The folder of the open solve.
    open: Option<PathBuf>,
}

impl Looks {
    /// Ends the look that runs, whatever its thread waits for.
    pub(super) fn end(&mut self) {
        self.now = None;
    }

    /// The answer of the look `number`, which the first call with it begins.
    pub(super) fn at(
        &mut self,
        number: i64,
        folder: PathBuf,
        kernel: &Arc<Kernel>,
        open: Option<PathBuf>,
    ) -> Result<Value, Failure> {
        if self.now.as_ref().is_none_or(|now| (now.number, &now.folder) != (number, &folder)) {
            self.end();
            let asked = Asked { folder: folder.clone(), kernel: kernel.clone(), identity: self.identity.clone(), open };
            let (stop, course) = (Arc::<AtomicBool>::default(), Arc::<Course>::default());
            let ((give, came), theirs) = (channel(), (stop.clone(), course.clone()));
            let look = move || drop(give.send(look(&asked, &theirs.0, &theirs.1)));
            let begun = std::thread::Builder::new().name("c600-shell-backup-look".to_owned()).spawn(look);
            begun.map_err(|e| (M6H_E_SESSION, format!("the look at the backup does not begin: {e}")))?;
            self.now = Some(Look { number, folder, stop, course, came, made: None });
        }
        let now = self.now.as_mut().expect("it was just begun");
        if now.made.is_none() {
            now.made = match now.came.try_recv() {
                Ok(made) => Some(made),
                Err(TryRecvError::Empty) => None,
                Err(TryRecvError::Disconnected) => {
                    self.now = None;
                    return Err((M6H_E_SESSION, "the look at the backup ended before it was done".to_owned()));
                }
            };
        }
        let (status, about) = match &now.made {
            Some(made) => ("ready", made.clone()),
            None => {
                let part =
                    |(done, total)| [("done", done), ("total", total)].map(|(key, n)| (key, Value::Int(n as i64)));
                let progress = now.course.read().map_or(Value::Null, |at| json::object(part(at)));
                ("pending", json::object([("progress", progress)]))
            }
        };
        let mut answer = about.as_object().cloned().unwrap_or_default();
        for (key, value) in [("version", Value::Int(VERSION)), ("look", Value::Int(number)), ("status", text(status))] {
            answer.insert(key.to_owned(), value);
        }
        Ok(Value::Object(answer))
    }
}

/// Everything that the answer says of the backup.
fn look(asked: &Asked, stop: &Arc<AtomicBool>, course: &Course) -> Value {
    let answer = |unfit: Option<&Unfit>, backup: Value, solves: Vec<Value>| {
        json::object([
            ("whole", Value::Bool(backup != Value::Null)),
            ("why", unfit.map_or(Value::Null, |unfit| text(unfit.why.name()))),
            ("message", unfit.map_or(Value::Null, |unfit| text(&unfit.message()))),
            ("backup", backup),
            ("solves", Value::Array(solves)),
        ])
    };
    match read(asked, stop, course) {
        Ok((backup, menu, solves)) => {
            let menu = asked.identity.as_ref().zip(menu.as_ref()).filter(|(ours, theirs)| !alike(ours, theirs));
            answer(menu.map(|_| Why::Menu.into()).as_ref(), backup, solves)
        }
        Err(unfit) => answer(Some(&unfit), Value::Null, Vec::new()),
    }
}

type Read = (Value, Option<IdentityBlock>, Vec<Value>);

fn read(asked: &Asked, stop: &Arc<AtomicBool>, course: &Course) -> Result<Read, Unfit> {
    let (file, shared) = carrier::open(&asked.folder)?;
    let written = file.metadata().and_then(|about| about.modified()).ok();
    let mut found = Found::of((file, shared))?;
    let total = found.book.members() + 1;
    found.verify(&asked.kernel, &|done| course.set(done, total), stop)?;
    // The same open file as was verified, piece by piece again.
    let size = found.size()?;
    let book = &mut found.book;
    let ((practice, puzzle), last) = (book.kind()?, book.last()?);
    let number = |n: u64| Value::Int(n as i64);
    let since = written.and_then(|at| at.duration_since(UNIX_EPOCH).ok());
    let backup = json::object([
        ("session", text(book.session()?)),
        ("puzzle", puzzle.map_or(Value::Null, |puzzle| text(puzzle.name()))),
        ("practice", Value::Bool(practice)),
        ("step", number(book.step()?)),
        ("turns", number(book.turns()?)),
        ("bytes", number(size)),
        ("written", since.map_or(Value::Null, |since| number(since.as_millis() as u64))),
        ("last", last.as_deref().map_or(Value::Null, text)),
    ]);
    let menu = book.menu()?;
    Ok((backup, menu, solves_of(asked, book, stop)?))
}

/// The solves that are the backup's own, and how it stands to each.
fn solves_of(asked: &Asked, book: &mut Book, stop: &AtomicBool) -> Result<Vec<Value>, Unfit> {
    // A list that does not read has none to tell: the look is one at the backup.
    let listed = solves::list().unwrap_or_default();
    let mut folders: Vec<PathBuf> = listed.into_iter().filter(|found| !found.link).map(|found| found.folder).collect();
    folders.extend(asked.open.iter().filter(|open| !folders.contains(open)).cloned().collect::<Vec<_>>());
    let session = book.session()?.to_owned();
    let mut rows = Vec::new();
    for folder in folders.iter().filter(|folder| solves::session(folder).as_deref() == Some(&*session)) {
        let relation = stands(book, folder, stop)?;
        rows.push(json::object([("folder", text(&folder.to_string_lossy())), ("relation", text(relation))]));
    }
    Ok(rows)
}

fn stands(book: &mut Book, folder: &Path, stop: &AtomicBool) -> Result<&'static str, Unfit> {
    let Ok(solve) = File::open(folder.join("journal")) else { return Ok("unread") };
    match relation(&mut book.journal(), &mut BufReader::new(solve), &|| stop.load(Ordering::SeqCst)) {
        Ok(relation) => Ok(relation.name()),
        Err(Not::Backup) => Err(Why::Damaged.into()),
        Err(Not::Solve | Not::Stopped) => Ok("unread"),
    }
}
