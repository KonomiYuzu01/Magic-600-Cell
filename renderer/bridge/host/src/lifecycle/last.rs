//! The solve that a plain start opens again (K2 gap package 18, part 3; draft).
//!
//! Two small files stand beside the solves. `last.json` is the name of the folder that stood open last, as one JSON string.
//! `last.opening` is the mark of the start that opens it: it is not empty from before the opening until the solve was
//! shown for a while, and its program holds its lock. A program that dies leaves it so, and no later start tries the same
//! again by itself. Only the windows of plain starts, those that asked for the last solve, read and write them.

use std::fs::{self, File, TryLockError};
use std::io::{self, ErrorKind, Read, Write};
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};

use c600_kernel::json::{self, Value};
use c600_platform::open_lock_file;
use c600_session::fresh::{self, barrier, step, Own};
use c600_session::sessions_root;

use super::{answer, begin, fail, path_text, resolved, text};
use crate::{solves::named_as_copy, Failure, ShellHost};

const NOTE: &str = "last.json";
const MARK: &str = "last.opening";
/// More than the longest name of a folder.
const MAX_NOTE: u64 = 4096;
/// The polls after which a solve that stands counts as shown, about half a second.
const SHOWN: u32 = 30;

#[derive(Default)]
pub(super) struct Last {
    /// Whether this is the window of a plain start.
    plain: bool,
    /// Taken away when the opening ends without its solve, and the program did not.
    pub(super) mark: Option<Mark>,
    polls: u32,
}

/// The mark, held. It is taken away when it is dropped, which a program that dies does not do.
pub(super) struct Mark(File);

impl Mark {
    /// The mark's file with its lock; `None` while another window has it.
    fn lock(root: &Path, create: bool) -> io::Result<Option<File>> {
        let file = open_lock_file(&root.join(MARK), create)?;
        match file.try_lock() {
            Ok(()) => Ok(Some(file)),
            Err(TryLockError::WouldBlock) => Ok(None),
            Err(TryLockError::Error(e)) => Err(e),
        }
    }

    fn set(root: &Path) -> Result<Mark, Failure> {
        let failed = |e: io::Error| fail(format!("the mark of its opening cannot be written: {}", e.kind()));
        let file = Mark::lock(root, true).map_err(failed)?;
        let file = file.ok_or_else(|| fail("another window of the program is opening it"))?;
        if file.metadata().map_err(failed)?.len() > 0 {
            return Err(fail("the program ended while it was being opened, so it is not tried again by itself"));
        }
        let mut mark = Mark(file);
        mark.0.write_all(b"opening\n").and_then(|()| mark.0.sync_all()).map_err(failed)?;
        Ok(mark)
    }
}

impl Drop for Mark {
    fn drop(&mut self) {
        // One that stays makes the next start show the list.
        let _ = self.0.set_len(0);
    }
}

impl Last {
    /// One poll of the window, with a solve open or without.
    pub(super) fn polled(&mut self, open: bool) {
        self.polls += u32::from(open && self.mark.is_some());
        if self.polls > SHOWN {
            (self.mark, self.polls) = (None, 0);
        }
    }
}

/// The name in the note; `None` where the user has no solve yet. A reason names no path.
fn noted(root: &Path) -> Result<Option<String>, Failure> {
    let failed = |what: &str, e: io::Error| fail(format!("{what} does not read: {}", e.kind()));
    let mut note = String::new();
    let read = File::open(root.join(NOTE)).and_then(|file| file.take(MAX_NOTE).read_to_string(&mut note));
    if read.as_ref().is_err_and(|e| e.kind() == ErrorKind::NotFound) {
        let any = crate::solves::list()?.iter().any(|found| !found.copy);
        return if any { Err(fail("it is not noted which solve was open last")) } else { Ok(None) };
    }
    read.map_err(|e| failed("the note of the last solve", e))?;
    let name = json::parse(note.as_bytes()).ok().and_then(|name| Some(name.as_str()?.to_owned()));
    // One name beside the note, and no way to another place.
    let name = name.filter(|name| Path::new(name).file_name() == Some(name.as_ref()) && !named_as_copy(name));
    let name = name.ok_or_else(|| fail("the note of the last solve is damaged"))?;
    match root.join(&name).symlink_metadata() {
        Ok(about) if about.is_dir() => Ok(Some(name)),
        Ok(_) => Err(fail("its folder is a link or a file")),
        Err(e) if e.kind() == ErrorKind::NotFound => Err(fail("its folder is not there any more")),
        Err(e) => Err(failed("its folder", e)),
    }
}

/// Makes `name` the last solve. The note is whole at every moment.
fn write(root: &Path, name: &str) -> io::Result<()> {
    static WRITES: AtomicU64 = AtomicU64::new(0);
    let new = root.join(format!(".last-{}-{}", std::process::id(), WRITES.fetch_add(1, Ordering::Relaxed)));
    // A part that fails takes its file back.
    let mut own = Own::default();
    own.file(&new, format!("{}\n", text(name).canonical()).as_bytes())?;
    step(fresh::Step::Replace, &new)?;
    fs::rename(&new, root.join(NOTE))?;
    own.keep();
    barrier(root)
}

impl ShellHost {
    /// A plain start's `session.resume`, which has `last` and no folder: opens the last solve beside the frame, and
    /// answers with its name. 0, and no name, where the user has no solve yet.
    pub(super) fn open_last(&mut self, row: &str, args: &Value, files: Option<Value>) -> Result<u64, Failure> {
        let mut args = args.as_object().cloned().unwrap_or_default();
        let asked = args.remove("last") == Some(Value::Bool(true));
        if !asked || row != "session.resume" || args.contains_key("session") {
            return Err(fail("only a plain start asks for the last solve, and it names no folder"));
        }
        self.no_opening()?;
        if self.turns.is_some() {
            return Err(fail("a solve is open already"));
        }
        self.openings.last.plain = true;
        let root = sessions_root().map_err(fail)?;
        let (name, mut job) = (noted(&root)?, 0);
        if let Some(name) = &name {
            let mark = Mark::set(&root)?;
            args.insert("session".into(), text(path_text(&root.join(name))?));
            job = begin(self, row, &Value::Object(args), files)?;
            (self.openings.last.mark, self.openings.last.polls) = (Some(mark), 0);
        }
        answer(self, json::object([("last", name.map_or(Value::Null, Value::String))]), None);
        Ok(job)
    }

    /// Notes the solve that stands open now, if it is one of the solver's own beside the others. It also ends what the mark
    /// of an earlier start says.
    pub(super) fn note_last(&mut self) {
        let place = self.lifecycle.active.as_ref().filter(|place| place.practice.is_none());
        let (Some(place), true) = (place, self.openings.last.plain) else { return };
        let Ok(root) = sessions_root().map_err(fail).and_then(|root| resolved(&root)) else { return };
        let name = place.folder.file_name().and_then(|name| name.to_str());
        let (Some(name), true) = (name, place.folder.parent() == Some(&root)) else { return };
        if write(&root, name).is_err() {
            // The solve before is not the last one any more.
            let _ = fs::remove_file(root.join(NOTE));
        }
        let last = &mut self.openings.last;
        last.polls = 0;
        last.mark = last.mark.take().or_else(|| Mark::lock(&root, false).ok().flatten().map(Mark));
    }
}
