//! Which folder may be a solve ([`solve`]) and which a research session ([`research`]): one decision for every creation,
//! opening, return from practice and import. Both look at what stands above the folder, at the marks and names of
//! creations that did not end, at what the folder is already, and at its own subfolders. They write nothing, and what
//! does not read is an error.

use std::fs::{self, File};
use std::io::{self, ErrorKind, Read};
use std::path::Path;

use c600_command::{Error, Profile};
use c600_kernel::json::{self, Value};

use crate::disk::LOCK;
use crate::fresh::{one_name, refuse_unfinished, resolved, there, Rules};
use crate::persist::run::codes::GRANT_MISMATCH;
use crate::store::JOURNAL;

/// The file that names a research session; no other session has one.
pub const MARKER: &str = "research/session";

/// What a solve asks of its place where the host has no check of its own for the names of a file.
pub const SOLVE: Rules = Rules { admit: solve, single: one_name };

fn ancestor_or<T: Default>(r: io::Result<T>) -> io::Result<T> {
    r.or_else(|e| if e.kind() == ErrorKind::PermissionDenied { Ok(T::default()) } else { Err(e) })
}

/// Refuses `folder` for a solve.
pub fn solve(folder: &Path) -> Result<(), Error> {
    check_solve(folder, false)
}
pub(crate) fn backup_solve(folder: &Path) -> Result<(), Error> {
    check_solve(folder, true)
}

fn check_solve(folder: &Path, inner: bool) -> Result<(), Error> {
    decide(folder, |folder| {
        for dir in folder.ancestors().skip(1) {
            let inside = match ancestor_or(kind(dir))? {
                Some(Profile::Research) => "a research session's folder",
                // Without a lock and objects, a file that is only called journal is no session.
                None if ancestor_or(session_storage(dir))?
                    && (ancestor_or(there(&dir.join(LOCK)))? || ancestor_or(there(&dir.join("objects")))?) =>
                {
                    "a session's folder whose journal does not say which kind it is"
                }
                _ => continue,
            };
            return Ok(mismatch(format!("the folder lies inside {inside}")));
        }
        if kind(folder)?.is_some_and(|kind| kind != Profile::Solving) {
            return Ok(mismatch("the session has another profile"));
        }
        let mut open = vec![folder.to_owned()];
        while let Some(dir) = open.pop() {
            let entries = match fs::read_dir(&dir) {
                // Nothing there, or a file: the opener and the creator say what they need.
                Err(e) if matches!(e.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory) => continue,
                entries => entries.map_err(|e| unread(&dir, e))?,
            };
            for entry in entries {
                let entry = entry.map_err(|e| unread(&dir, e))?;
                let (at, ty, name) = (entry.path(), entry.file_type().map_err(|e| unread(&dir, e))?, entry.file_name());
                let own = ["objects", "start", "previous"].iter().any(|o| name == *o)
                    || (inner && name == "saves")
                    || name.as_encoded_bytes().starts_with(b"recovery-");
                if ty.is_symlink()
                    && ((dir == folder && own) || (inner && !resolved(&at).is_ok_and(|to| to.starts_with(folder))))
                {
                    return Ok(redirected(&at));
                }
                if ty.is_dir() {
                    if kind(&at)? == Some(Profile::Research) {
                        return Ok(mismatch(format!("`{}` in the folder is a research session", at.display())));
                    }
                    open.push(at);
                }
            }
        }
        Ok(None)
    })
}

/// Refuses `folder` for a research session.
pub fn research(folder: &Path) -> Result<(), Error> {
    decide(folder, |folder| {
        for dir in folder.ancestors().skip(1) {
            if ancestor_or(session_storage(dir))? {
                return Ok(mismatch("the folder lies inside another session's folder"));
            }
        }
        if kind(folder)?.is_some_and(|kind| kind != Profile::Research) {
            return Ok(mismatch("the session has another profile"));
        }
        for name in ["objects", "research", "research/files", "research/occurrences"] {
            let at = folder.join(name);
            match at.symlink_metadata() {
                Ok(found) if found.is_dir() => {}
                Ok(_) => return Ok(redirected(&at)),
                Err(e) if matches!(e.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory) => {}
                Err(e) => return Err(unread(&at, e)),
            }
        }
        Ok(None)
    })
}

fn decide(folder: &Path, refusal: impl FnOnce(&Path) -> io::Result<Option<Error>>) -> Result<(), Error> {
    let folder = resolved(folder).map_err(crate::command_store::io)?;
    refuse_unfinished(&folder).map_err(|e| Error::new(crate::code::PERSISTENCE_FORMAT, e.to_string()))?;
    refusal(&folder).map_err(crate::command_store::io)?.map_or(Ok(()), Err)
}

fn mismatch(why: impl Into<String>) -> Option<Error> {
    Some(Error::new(GRANT_MISMATCH, why))
}

/// What is written below a link lands elsewhere.
fn redirected(at: &Path) -> Option<Error> {
    Some(Error::new(crate::code::PERSISTENCE_FORMAT, format!("`{}` is not a plain folder", at.display())))
}

fn unread(at: &Path, e: io::Error) -> io::Error {
    io::Error::new(e.kind(), format!("`{}` does not read: {e}", at.display()))
}

/// Whether `dir` is a session's folder, whole or not: it holds a journal, the marker of research, or a lock beside its
/// objects.
pub fn session_storage(dir: &Path) -> io::Result<bool> {
    let holds = |name: &str| there(&dir.join(name));
    Ok(holds(JOURNAL)? || holds(MARKER)? || (holds(LOCK)? && holds("objects")?))
}

/// [`session_storage`] for a folder that a person chose or one above it. A person's own folder may be called "Journal",
/// and Windows does not tell the cases apart, so only a file counts as the journal here.
pub(crate) fn holds_session(dir: &Path) -> io::Result<bool> {
    let holds = |name: &str| there(&dir.join(name));
    let journal = holds(JOURNAL)? && fs::metadata(dir.join(JOURNAL))?.is_file();
    Ok(journal || holds(MARKER)? || (holds(LOCK)? && holds("objects")?))
}

/// What the session in `dir` is, whatever else of it is missing: its marker or its journal's first frame makes it
/// research. None when neither says.
fn kind(dir: &Path) -> io::Result<Option<Profile>> {
    if there(&dir.join(MARKER))? {
        return Ok(Some(Profile::Research));
    }
    let journal = dir.join(JOURNAL);
    match fs::metadata(&journal) {
        Ok(found) if found.is_file() => {}
        Err(e) if !matches!(e.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory) => {
            return Err(unread(&journal, e))
        }
        _ => return Ok(None),
    }
    // The first frame is a short record; what follows it may be long.
    let mut head = Vec::new();
    File::open(&journal).and_then(|file| file.take(1 << 20).read_to_end(&mut head)).map_err(|e| unread(&journal, e))?;
    Ok(first_frame(&head).map(|(_, profile)| profile))
}

/// The session and the profile that a journal's first frame names, if that frame is whole.
pub fn first_frame(journal: &[u8]) -> Option<(String, Profile)> {
    let n = u32::from_le_bytes(journal.get(..4)?.try_into().ok()?) as usize;
    let scan = crate::journal::scan(journal.get(..n.checked_add(8 + 32)?)?);
    let payload = scan.payloads.first()?;
    let first = json::parse(payload).ok()?;
    let text = |key: &str| first.get(key).and_then(Value::as_str);
    if first.canonical().as_bytes() != payload
        || text("record") != Some("command_session")
        || text("format") != Some(crate::command_store::FORMAT)
    {
        return None;
    }
    let profile = match (first.as_object()?.len(), first.get("profile")) {
        (7, None) => Profile::Solving,
        (8, Some(v)) => Profile::from_name(v.as_str()?)?,
        _ => return None,
    };
    Some((text("session")?.to_owned(), profile))
}
