//! The solver's own modules (K2's package C3b): the archive that keeps them beside the overlay, and the entry that puts one
//! in the place of a shipped module. What a module means is `c600-module`'s to say (`fork::Kept`); here it is a name, the
//! host's record of where it came from, and a text.
//!
//! - **One file for each module**, `modules/<digest>.txt`: a line that names the archive, the module and the module that it
//!   was copied from, then the record as the host wrote it, then the text byte for byte. The digest is the file's own, and
//!   a parent is named by its file's digest. So the digest in an entry stands for the text, the record and the whole line:
//!   two copies with one text and two origins are two files, and nothing of a line can be exchanged.
//! - **Reading** ([`Archive::line`]) checks every file of the line each time, takes no lock and changes nothing. A file that
//!   is damaged or cut, that was put there from another folder's archive ([`IDENTITY`]) or that is a link is not used.
//! - **Writing** ([`Archive::keep`]) is under the overlay's lock and comes before the entry: the parents first, each file
//!   synced under another name and renamed once, and the folder synced before the answer. A stop leaves whole files that
//!   nothing names. [`Store::commit`] publishes no new entry whose line it cannot read and sync under the same lock.
//! - **What is damaged** is renamed when its place is needed, and every answer after that tells the new name, also one that
//!   refuses. The archive's own name is made again only when all whole modules say the same one ([`Archive::mend`]).
//! - **The entry** is one of the overlay's, with its preview, its confirmed write and its undo. It holds only while the
//!   program finds the module fit ([`Archive::found`], [`crate::Laid::tools`]), which the host asks at every start. An undo
//!   goes through without an entry whose module is gone, and says so ([`crate::Prepared::without`]).
//! - **Nothing goes by itself.** The bound is [`MAX_FILES`] files and [`MAX_ARCHIVE_BYTES`]; at it, a new module is refused
//!   and all others stay. [`Archive::remove`] takes one away that the solver names and that nothing needs, or a file that was
//!   set aside.
//!
//! - **The archive of a practice copy** ([`Archive::of_copy`]) is the account's own archive, written again in the copy's folder
//!   ([`Archive::copied`]): it has the same name, so an entry means the same module in both. What is kept there is not in the
//!   account's. A folder that came from somebody else has another name, and none of its modules is used, whatever it says.
//!
//! Safe mode has no archive ([`Store::archive`]).
//!
//! [`Store::commit`]: crate::Store::commit
//! [`Store::archive`]: crate::Store::archive

use std::collections::hash_map::RandomState;
use std::collections::BTreeSet;
use std::fs;
use std::hash::{BuildHasher, Hasher};
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime};

use c600_digest::sha256_hex;
use c600_kernel::json::{self, Value};
use c600_platform::sync_directory;

use crate::file::{
    create_temp, over, read, set_aside_locked, write_and_sync, FolderLock, FILE, LOCK, MAX_BYTES, VERSIONS,
};
use crate::form::{is_sha256_hex, Overlay, Product, Tool};
use crate::lay::{lay, Dropped};
use crate::read::{Reason, MAX_TEXT};

/// The subfolder of the own modules.
pub const MODULES: &str = "modules";
/// The file in it that names the archive, so that a file of another one is known. It is written once.
pub const IDENTITY: &str = "archive.json";
/// The most files that the archive holds, modules and set-aside ones without [`IDENTITY`], and the most bytes of them.
pub const MAX_FILES: usize = 512;
pub const MAX_ARCHIVE_BYTES: u64 = 64 << 20;
/// The longest line: a module and those that it was copied from, without the shipped one at its end.
pub const MAX_LINE: usize = 32;
/// What a damaged [`IDENTITY`] is called when it is set aside.
const ARCHIVE: &str = "archive";
const FORMAT: &str = "magic600-own-module";
const ARCHIVE_FORMAT: &str = "magic600-own-modules";
const VERSION: i64 = 1;
/// How long a write tries for the lock that another window of the program holds, and how often.
const PATIENCE: Duration = Duration::from_secs(5);
const STEP: Duration = Duration::from_millis(10);
const HELD: &str = "another window of the program is writing in this folder; try again";

/// An own module as the host gives it and gets it back. `record` is one line with its end, which this crate does not read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Own {
    pub module: String,
    pub record: String,
    pub text: String,
}

/// The steps of [`Archive::keep`] and [`Archive::remove`]. A write makes the folder, locks and syncs the overlay's folder,
/// then for each file sets a damaged one aside, writes and publishes, and syncs the archive's folder at the end. A removal
/// locks, removes and syncs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeepStep {
    MakeFolder,
    Lock,
    SyncFolder,
    SetAside,
    WriteTemp,
    Publish,
    Remove,
    SyncModules,
}

/// A module that is kept.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Saved {
    /// What an entry names it by.
    pub digest: String,
    /// What the write did beside it, each a sentence that the solver is told: a damaged file that has a new name, or the
    /// archive's own name that was made again.
    pub told: Vec<String>,
}

/// What the program found of each own module that an overlay names: fit for its place, or why not.
pub type Copies = Vec<(Tool, Result<(), String>)>;

/// What a file of the archive is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Held {
    Whole(Own),
    /// A module's file that cannot be used, and why.
    Damaged(String),
    /// A damaged file that has another name now, so that nothing uses it.
    SetAside,
}

/// The archive of one overlay's folder.
#[derive(Clone, Debug)]
pub struct Archive {
    pub(crate) folder: PathBuf,
    /// The folder of the account's archive, when this one is that of a practice copy.
    account: Option<PathBuf>,
    /// Set when its caller goes ([`Archive::until`]).
    stop: Arc<AtomicBool>,
}

/// What stands at the place of a module.
enum Look {
    Missing,
    /// The archive that the file says to be of, the module, and the digest of the one that it was copied from.
    Whole(String, Own, Option<String>),
    /// Not the bytes that its digest stands for, and what is wrong with it.
    Damaged(String),
    /// Something that this program cannot judge now, and why.
    Bad(String),
}

/// The archive's own name, or what is the matter with [`IDENTITY`].
enum Name {
    Known(String),
    Lost(&'static str),
}

const MISSING: &str = "missing";
const DAMAGED: &str = "damaged";

fn file_name(digest: &str) -> String {
    format!("{digest}.txt")
}

/// The digest that the file `name` of a module stands for.
fn module_of(name: &str) -> Option<&str> {
    name.strip_suffix(".txt").filter(|stem| is_sha256_hex(stem))
}

/// Whether `name` is one that this archive gives a damaged file.
fn is_set_aside(name: &str) -> bool {
    name.split_once(".set-aside-").is_some_and(|(stem, rest)| {
        let number = rest.strip_suffix(".json").unwrap_or_default();
        (is_sha256_hex(stem) || stem == ARCHIVE) && !number.is_empty() && number.bytes().all(|b| b.is_ascii_digit())
    })
}

/// `why` with what was done already, for a write that stopped.
fn stopped(why: &str, told: &[String]) -> String {
    match told {
        [] => format!("{why}; what you had stays as it is"),
        _ => format!("{why}; {}; what else you had stays as it is", told.join("; ")),
    }
}

/// The bytes of the file of `own` in the archive `archive`.
fn bytes(archive: &str, own: &Own, parent: Option<&str>) -> Vec<u8> {
    let text = |text: &str| Value::String(text.to_owned());
    let head = json::object([
        ("archive", text(archive)),
        ("format", text(FORMAT)),
        ("module", text(&own.module)),
        ("parent", parent.map_or(Value::Null, text)),
        ("version", Value::Int(VERSION)),
    ]);
    [head.canonical().as_str(), "\n", &own.record, &own.text].concat().into_bytes()
}

/// The archive, the module and its parent that `file` holds; `None` for another form.
fn parse(file: &[u8]) -> Option<(String, Own, Option<String>)> {
    let (first, rest) = std::str::from_utf8(file).ok()?.split_once('\n')?;
    let (record, text) = rest.split_at(rest.find('\n')? + 1);
    let head = json::parse(first.as_bytes()).ok()?;
    let word = |name: &str| head.get(name).and_then(Value::as_str).map(str::to_owned);
    let own = Own { module: word("module")?, record: record.to_owned(), text: text.to_owned() };
    let (archive, parent) = (word("archive")?, word("parent"));
    // Writing it again finds every other field, order and space.
    (bytes(&archive, &own, parent.as_deref()) == file).then_some((archive, own, parent))
}

impl Archive {
    pub(crate) fn of(folder: &Path) -> Archive {
        Archive { folder: folder.to_owned(), account: None, stop: Arc::default() }
    }

    /// The archive in `folder` of a practice copy, for the account whose archive is in `account`.
    pub(crate) fn of_copy(folder: &Path, account: &Path) -> Archive {
        Archive { account: Some(account.to_owned()), ..Archive::of(folder) }
    }

    /// The same archive for a thread that must end soon once `stop` is set: it reads no further file then and waits for no
    /// lock, so what it does is refused.
    pub fn until(self, stop: &Arc<AtomicBool>) -> Archive {
        Archive { stop: Arc::clone(stop), ..self }
    }

    /// The overlay's lock, tried for as long as [`PATIENCE`] and the caller allow.
    fn lock(&self) -> Result<FolderLock, String> {
        let deadline = Instant::now() + PATIENCE;
        loop {
            match FolderLock::try_acquire(&self.folder, LOCK) {
                Ok(guard) => return Ok(guard),
                Err(error) if error.kind() != ErrorKind::WouldBlock => return Err(error.kind().to_string()),
                Err(_) if self.stop.load(Ordering::Relaxed) || over(&self.folder, deadline) => {
                    return Err(HELD.to_owned())
                }
                Err(_) => std::thread::sleep(STEP),
            }
        }
    }

    /// The overlay's folder, which the archive lies in.
    pub fn folder(&self) -> &Path {
        &self.folder
    }

    fn modules(&self) -> PathBuf {
        self.folder.join(MODULES)
    }

    fn identity(&self) -> Result<Name, String> {
        let file = match read(&self.modules().join(IDENTITY)) {
            Ok(Some(file)) => file,
            Ok(None) => return Ok(Name::Lost(MISSING)),
            Err(fault) if fault.reason == Reason::Unreadable => {
                return Err(format!("{MODULES}/{IDENTITY} cannot be read ({fault})"));
            }
            Err(_) => return Ok(Name::Lost(DAMAGED)),
        };
        let Ok(said) = json::parse(&file) else { return Ok(Name::Lost(DAMAGED)) };
        if said.get("version").and_then(Value::as_i64).is_some_and(|version| version > VERSION) {
            return Err(format!("{MODULES}/{IDENTITY} was written by a later version of the program"));
        }
        let id = said.get("id").and_then(Value::as_str).filter(|id| is_sha256_hex(id) && identity_bytes(id) == file);
        Ok(id.map_or(Name::Lost(DAMAGED), |id| Name::Known(id.to_owned())))
    }

    /// The file of `digest`, whatever archive it says to be of.
    fn file(&self, digest: &str) -> Look {
        let at = |why: &str| format!("{MODULES}/{} {why}", file_name(digest));
        if !is_sha256_hex(digest) {
            return Look::Bad("its digest is not a SHA-256 digest".to_owned());
        }
        if self.stop.load(Ordering::Relaxed) {
            return Look::Bad(at("was not read, since the program is closing"));
        }
        // Neither the folder nor the file is a link to another place.
        let path = self.modules().join(file_name(digest));
        for (path, is) in
            [(self.modules(), fs::Metadata::is_dir as fn(&_) -> bool), (path.clone(), fs::Metadata::is_file)]
        {
            match fs::symlink_metadata(path) {
                Ok(meta) if is(&meta) => {}
                Ok(_) => return Look::Bad(at("is not a file of the archive")),
                Err(error) if error.kind() == ErrorKind::NotFound => return Look::Missing,
                Err(error) => return Look::Bad(at(&format!("cannot be read ({})", error.kind()))),
            }
        }
        let file = match read(&path) {
            Ok(Some(file)) => file,
            Ok(None) => return Look::Missing,
            Err(fault) if fault.reason == Reason::Unreadable => {
                return Look::Bad(at(&format!("cannot be read ({fault})")));
            }
            Err(fault) => return Look::Damaged(at(&format!("is damaged: {fault}"))),
        };
        if sha256_hex(&file) != digest {
            return Look::Damaged(at("is damaged: it does not match its digest"));
        }
        parse(&file).map_or_else(
            || Look::Bad(at("has a form that this version of the program does not know")),
            |(archive, own, parent)| Look::Whole(archive, own, parent),
        )
    }

    /// The same, where a whole module is one of this archive.
    fn look(&self, digest: &str) -> Look {
        let look = self.file(digest);
        let Look::Whole(archive, ..) = &look else { return look };
        match self.identity() {
            Ok(Name::Known(id)) if id == *archive => match self.ours(&id) {
                Ok(true) => look,
                Ok(false) => {
                    Look::Bad(format!("{MODULES}/{} comes with a copy that was not made here", file_name(digest)))
                }
                Err(why) => Look::Bad(format!("{why}, so nothing tells whether {MODULES}/{} is yours", file_name(digest))),
            },
            Ok(Name::Known(_)) => Look::Bad(format!("{MODULES}/{} comes from another folder", file_name(digest))),
            Ok(Name::Lost(what)) => Look::Bad(format!(
                "{MODULES}/{IDENTITY} is {what}, so nothing tells whose the module is; the program makes it again at its \
                 next start when all whole modules say the same"
            )),
            Err(why) => Look::Bad(why),
        }
    }

    /// Whether the archive that `id` names is the solver's. That of a practice copy is when the account's has the same name.
    fn ours(&self, id: &str) -> Result<bool, String> {
        let Some(account) = &self.account else { return Ok(true) };
        let own = Archive::of(account).identity().map_err(|why| format!("in the account, {why}"))?;
        Ok(matches!(own, Name::Known(own) if own == id))
    }

    /// The name of the account's archive for a practice copy. It is made when there is none, so that what the copy has of the
    /// solver's is theirs at the next opening too.
    fn name_for_a_copy(&self) -> Result<String, String> {
        if let Name::Known(id) = self.identity()? {
            return Ok(id);
        }
        let failed = |error: io::Error| format!("the folder of your own modules cannot be written ({})", error.kind());
        fs::create_dir_all(self.modules()).map_err(failed)?;
        let _guard = self.lock()?;
        let id = self.named(&mut Vec::new(), &mut |_| Ok(()))?;
        sync_directory(&self.modules()).map_err(failed)?;
        Ok(id)
    }

    /// The name that every whole module says, for an [`IDENTITY`] that is `what`; none when there is no module.
    fn agreed(&self, what: &str) -> Result<Option<String>, String> {
        let wrong = |why: &str| format!("{MODULES}/{IDENTITY} is {what}, and {why}");
        let there =
            files(&self.modules()).map_err(|error| wrong(&format!("{MODULES} cannot be read ({})", error.kind())))?;
        let (mut names, mut damaged) = (BTreeSet::new(), false);
        for digest in there.iter().filter_map(|(name, _)| module_of(name)) {
            match self.file(digest) {
                Look::Whole(archive, ..) => drop(names.insert(archive)),
                Look::Damaged(_) => damaged = true,
                Look::Bad(why) => {
                    return Err(wrong(&format!("{why}; try again later, or move that file out of {MODULES}")));
                }
                Look::Missing => {}
            }
        }
        match (names.len(), damaged) {
            (0, true) => Err(wrong(&format!(
                "every module in {MODULES} is damaged; put them back from a copy, or move the folder {MODULES} away to \
                 begin a new one"
            ))),
            (0 | 1, _) => Ok(names.pop_first()),
            _ => Err(wrong(&format!(
                "the modules in {MODULES} come from more than one folder, so nothing tells which are yours; put \
                 {IDENTITY} back from a copy, or move the modules that are not yours out of {MODULES}"
            ))),
        }
    }

    /// The archive's own name, which is made when there is none; the caller holds the lock and syncs the folder. What was
    /// done to the files goes to `told`.
    fn named(
        &self,
        told: &mut Vec<String>,
        hook: &mut dyn FnMut(KeepStep) -> io::Result<()>,
    ) -> Result<String, String> {
        let what = match self.identity()? {
            Name::Known(id) => return Ok(id),
            Name::Lost(what) => what,
        };
        let agreed = self.agreed(what)?;
        if what == DAMAGED {
            self.set_aside(IDENTITY, ARCHIVE, told, hook)?;
        }
        let again = agreed.is_some();
        let id = match (agreed, &self.account) {
            (Some(id), _) => id,
            (None, Some(account)) => {
                Archive { stop: Arc::clone(&self.stop), ..Archive::of(account) }.name_for_a_copy()?
            }
            (None, None) => fresh(),
        };
        self.put(IDENTITY, &identity_bytes(&id), hook)
            .map_err(|error| format!("{MODULES}/{IDENTITY} was {what} and was not written ({})", error.kind()))?;
        if again {
            told.push(format!("{MODULES}/{IDENTITY} was {what} and was made again from what all your modules say"));
        }
        Ok(id)
    }

    /// Makes [`IDENTITY`] again when it is lost and every whole module says the same name, and tells what was done, in
    /// sentences for the solver; nothing when there is nothing to do. The host asks at each start, before
    /// [`Archive::found`], and with each list. It waits for no lock: while another window writes, it says so, and the next
    /// call tries again. The refusal says what the solver can do.
    pub fn mend(&self) -> Result<Vec<String>, String> {
        let failed = |error: io::Error| format!("{MODULES}/{IDENTITY} cannot be looked at ({})", error.kind());
        let there = files(&self.modules()).map_err(failed)?;
        if matches!(self.identity()?, Name::Known(_)) || !there.iter().any(|(name, _)| module_of(name).is_some()) {
            return Ok(Vec::new());
        }
        let _guard = FolderLock::try_acquire(&self.folder, LOCK).map_err(|error| match error.kind() {
            ErrorKind::WouldBlock => format!("{MODULES}/{IDENTITY} is not whole, and {HELD}"),
            _ => failed(error),
        })?;
        let mut told = Vec::new();
        let safe = |error: io::Error| {
            format!("{MODULES}/{IDENTITY} was written, but may not survive a power cut ({})", error.kind())
        };
        let named = self.named(&mut told, &mut |_| Ok(()));
        match named.and_then(|_| sync_directory(&self.modules()).map_err(safe)) {
            Ok(()) => Ok(told),
            Err(why) => Err(stopped(&why, &told)),
        }
    }

    fn put(&self, name: &str, bytes: &[u8], hook: &mut dyn FnMut(KeepStep) -> io::Result<()>) -> io::Result<()> {
        let mut temp = create_temp(&self.modules(), "own")?;
        hook(KeepStep::WriteTemp)?;
        write_and_sync(&mut temp, bytes)?;
        hook(KeepStep::Publish)?;
        temp.persist_as(&self.modules().join(name))
    }

    /// Gives the damaged file `name` a new name that begins with `stem`.
    fn set_aside(
        &self,
        name: &str,
        stem: &str,
        told: &mut Vec<String>,
        hook: &mut dyn FnMut(KeepStep) -> io::Result<()>,
    ) -> Result<(), String> {
        let new = hook(KeepStep::SetAside).ok();
        let new = new.and_then(|()| set_aside_locked(&self.modules(), name, stem, &mut |_| Ok(())));
        let new = new.ok_or_else(|| format!("{MODULES}/{name} is damaged and cannot be renamed"))?;
        told.push(format!("{MODULES}/{name} was damaged and is now {MODULES}/{new}"));
        Ok(())
    }

    /// The module `module` that an entry names by `digest`, then each one that it was copied from, every file checked.
    pub fn line(&self, module: &str, digest: &str) -> Result<Vec<Own>, String> {
        let failed = |why: String| format!("your module {module} cannot be used: {why}");
        let mut line: Vec<Own> = Vec::new();
        let mut next = Some(digest.to_owned());
        while let Some(digest) = next {
            let (own, parent) = match self.look(&digest) {
                Look::Whole(_, own, parent) => (own, parent),
                Look::Missing => return Err(failed(format!("{MODULES}/{} is missing", file_name(&digest)))),
                Look::Damaged(why) | Look::Bad(why) => return Err(failed(why)),
            };
            if line.is_empty() && own.module != module {
                return Err(failed(format!("{MODULES}/{} holds {}", file_name(&digest), own.module)));
            }
            if line.len() == MAX_LINE {
                return Err(failed(format!("it was copied from more than {MAX_LINE} modules")));
            }
            line.push(own);
            next = parent;
        }
        Ok(line)
    }

    /// Every module of the archive by its digest, and every damaged file that was set aside by its name: what
    /// [`Archive::remove`] takes.
    pub fn list(&self) -> Result<Vec<(String, Held)>, String> {
        let mut there =
            files(&self.modules()).map_err(|error| format!("your modules cannot be listed: {}", error.kind()))?;
        there.sort();
        let one = |(name, _): (String, u64)| match module_of(&name) {
            None => is_set_aside(&name).then_some((name, Held::SetAside)),
            Some(digest) => match self.look(digest) {
                Look::Whole(_, own, _) => Some((digest.to_owned(), Held::Whole(own))),
                Look::Damaged(why) | Look::Bad(why) => Some((digest.to_owned(), Held::Damaged(why))),
                Look::Missing => None,
            },
        };
        Ok(there.into_iter().filter_map(one).collect())
    }

    /// Gives `put` the archive's own name and every whole module, each by its name under the overlay's folder and byte for
    /// byte: what the archive of a practice copy is made of. Answers how many modules those are and, for each one that is not
    /// whole, its name and why it stays. It takes no lock, since no file of a module changes: one that goes meanwhile stays.
    pub fn copied<E>(
        &self,
        put: &mut dyn FnMut(&str, &[u8]) -> Result<(), E>,
    ) -> Result<(usize, Vec<(String, String)>), E> {
        let (mut came, mut stays) = (0, Vec::new());
        let there = match files(&self.modules()) {
            Ok(there) => there,
            Err(error) => {
                return Ok((0, vec![(MODULES.to_owned(), format!("it cannot be listed ({})", error.kind()))]))
            }
        };
        let mut there: Vec<_> = there.iter().filter_map(|(name, _)| module_of(name)).collect();
        there.sort_unstable();
        for digest in there {
            match self.look(digest) {
                Look::Whole(archive, own, parent) => {
                    if came == 0 {
                        put(&format!("{MODULES}/{IDENTITY}"), &identity_bytes(&archive))?;
                    }
                    put(&format!("{MODULES}/{}", file_name(digest)), &bytes(&archive, &own, parent.as_deref()))?;
                    came += 1;
                }
                Look::Damaged(why) | Look::Bad(why) => stays.push((digest.to_owned(), why)),
                Look::Missing => {}
            }
        }
        Ok((came, stays))
    }

    /// Keeps the first module of `line` with those that it was copied from, nearest first. A module that is there already is
    /// checked and stays. Nothing is in force by this.
    pub fn keep(&self, line: &[Own]) -> Result<Saved, String> {
        self.keep_with_hook(line, &mut |_| Ok(()))
    }

    /// As [`Archive::keep`], invoking `hook` before each [`KeepStep`].
    pub fn keep_with_hook(
        &self,
        line: &[Own],
        hook: &mut dyn FnMut(KeepStep) -> io::Result<()>,
    ) -> Result<Saved, String> {
        let mut told = Vec::new();
        match self.write(line, &mut told, hook) {
            Ok(digest) => Ok(Saved { digest, told }),
            Err(why) => Err(stopped(&why, &told)),
        }
    }

    fn write(
        &self,
        line: &[Own],
        told: &mut Vec<String>,
        hook: &mut dyn FnMut(KeepStep) -> io::Result<()>,
    ) -> Result<String, String> {
        let name = &line.first().ok_or("there is no module to keep")?.module;
        let refused = |why: &str| format!("your module {name} was not kept: {why}");
        let failed = |error: io::Error| refused(&error.kind().to_string());
        if line.len() > MAX_LINE {
            return Err(refused(&format!("it was copied from more than {MAX_LINE} modules")));
        }
        for own in line {
            let words = !own.module.trim().is_empty() && !own.module.chars().any(char::is_control);
            if !words || own.module.chars().count() > MAX_TEXT || own.record.find('\n') != Some(own.record.len() - 1) {
                return Err(refused("its name or its record has not the form of the archive"));
            }
        }
        let modules = self.modules();
        hook(KeepStep::MakeFolder).and_then(|()| fs::create_dir_all(&modules)).map_err(failed)?;
        hook(KeepStep::Lock).map_err(failed)?;
        let _guard = self.lock().map_err(|why| refused(&why))?;
        hook(KeepStep::SyncFolder).and_then(|()| sync_directory(&self.folder)).map_err(failed)?;
        // Only a holder of the lock writes here, so a temporary file is one that a stop left.
        let left = |name: &str| name.starts_with("overlay.own-") && name.ends_with(".tmp");
        for (name, _) in files(&modules).map_err(failed)?.iter().filter(|(name, _)| left(name)) {
            fs::remove_file(modules.join(name)).map_err(failed)?;
        }
        let archive = self.named(told, hook).map_err(|why| refused(&why))?;
        let mut saved = None;
        for own in line.iter().rev() {
            let file = bytes(&archive, own, saved.as_deref());
            let digest = sha256_hex(&file);
            let look = self.look(&digest);
            if let Look::Bad(why) = &look {
                return Err(refused(&format!("{why}; try again later, or move that file out of {MODULES}")));
            }
            if !matches!(look, Look::Whole(..)) {
                let held = files(&modules).map_err(failed)?;
                let sizes = held.iter().filter(|(name, _)| name != IDENTITY).map(|(_, size)| *size);
                let size = sizes.clone().sum::<u64>() + file.len() as u64;
                if file.len() as u64 > MAX_BYTES || sizes.count() >= MAX_FILES || size > MAX_ARCHIVE_BYTES {
                    return Err(refused(&format!(
                        "the archive holds up to {MAX_FILES} files, {} MB in all and 1 MB in one, and has no room for it; \
                         remove a module that nothing needs or a file that was set aside",
                        MAX_ARCHIVE_BYTES >> 20
                    )));
                }
                if matches!(look, Look::Damaged(_)) {
                    self.set_aside(&file_name(&digest), &digest, told, hook).map_err(|why| refused(&why))?;
                }
                self.put(&file_name(&digest), &file, hook).map_err(failed)?;
            }
            saved = Some(digest);
        }
        // Also when all was there: an earlier try may have stopped just before this.
        hook(KeepStep::SyncModules).and_then(|()| sync_directory(&modules)).map_err(|error| {
            let kind = error.kind();
            format!("your module {name} was written, but may not survive a power cut ({kind}); keep it once more")
        })?;
        Ok(saved.expect("a line has a module"))
    }

    /// What the program finds of every own module that `overlays` name: its line is read whole, and then `fits` judges it
    /// for its place. The host gives the answer to [`crate::lay()`] in [`Product::copies`].
    pub fn found(&self, overlays: &[&Overlay], fits: &mut dyn FnMut(&Tool, &[Own]) -> Result<(), String>) -> Copies {
        let mut copies = Copies::new();
        for tool in overlays.iter().flat_map(|overlay| &overlay.tools) {
            if !copies.iter().any(|(had, _)| had == tool) {
                let verdict = self.line(&tool.module, &tool.digest).and_then(|line| fits(tool, &line));
                copies.push((tool.clone(), verdict));
            }
        }
        copies
    }

    /// Takes out of the archive what the solver names as [`Archive::list`] does. A file that was set aside goes at that word.
    /// A module goes when nothing needs it: no overlay in force, earlier or set aside, no whole module of the archive, and
    /// none of `recorded`, the digests of modules or of texts that the saved recordings name. `None` says that the host
    /// cannot tell those. What cannot be read counts as a need, and a module that is damaged needs none.
    pub fn remove(&self, name: &str, recorded: Option<&BTreeSet<String>>) -> Result<(), String> {
        self.remove_with_hook(name, recorded, &mut |_| Ok(()))
    }

    /// As [`Archive::remove`], invoking `hook` before each [`KeepStep`].
    pub fn remove_with_hook(
        &self,
        name: &str,
        recorded: Option<&BTreeSet<String>>,
        hook: &mut dyn FnMut(KeepStep) -> io::Result<()>,
    ) -> Result<(), String> {
        let modules = self.modules();
        let (file, called) = match is_set_aside(name) {
            true => (name.to_owned(), format!("the file {MODULES}/{name}")),
            false => match self.look(name) {
                Look::Whole(_, own, _) => (file_name(name), format!("your module {}", own.module)),
                Look::Damaged(_) => (file_name(name), format!("the damaged file {MODULES}/{}", file_name(name))),
                Look::Missing => return Err(format!("there is no module {name}")),
                Look::Bad(why) => return Err(format!("{why}; it stays")),
            },
        };
        let failed = |error: io::Error| format!("{called} was not removed: {}", error.kind());
        hook(KeepStep::Lock).map_err(failed)?;
        let _guard = self.lock().map_err(|why| format!("{called} was not removed: {why}"))?;
        match is_set_aside(name) {
            true if fs::symlink_metadata(modules.join(name)).is_err() => return Err(format!("there is no {name}")),
            true => {}
            false => self.unneeded(name, recorded).map_err(|why| format!("{called} stays: {why}"))?,
        }
        hook(KeepStep::Remove).and_then(|()| fs::remove_file(modules.join(file))).map_err(failed)?;
        hook(KeepStep::SyncModules)
            .and_then(|()| sync_directory(&modules))
            .map_err(|error| format!("{called} was removed, but a power cut may bring it back ({})", error.kind()))
    }

    /// Whether nothing needs the module `digest`, or what does; the caller holds the lock.
    fn unneeded(&self, digest: &str, recorded: Option<&BTreeSet<String>>) -> Result<(), String> {
        let recorded = recorded.ok_or("it is not known whether a saved recording needs it")?;
        let text = match self.file(digest) {
            Look::Whole(_, own, _) => Some(sha256_hex(own.text.as_bytes())),
            _ => None,
        };
        if recorded.contains(digest) || text.is_some_and(|text| recorded.contains(&text)) {
            return Err("a saved recording needs it".to_owned());
        }
        // A digest that stands anywhere in one of these files is a need, whatever the rest of the file is; of the modules
        // only the whole ones count.
        let any = |_: &str| true;
        for (folder, of, why) in [
            (self.folder.clone(), &(|name: &str| name == FILE) as &dyn Fn(&str) -> bool, "your customisations name it"),
            (self.folder.join(VERSIONS), &any, "an earlier version of your customisations names it"),
            (
                self.folder.clone(),
                &|name: &str| name.starts_with("overlay.set-aside-"),
                "customisations that were set aside name it",
            ),
            (self.modules(), &|name: &str| module_of(name).is_some(), "another of your modules was copied from it"),
        ] {
            let there = files(&folder).map_err(|error| format!("a folder cannot be read ({})", error.kind()))?;
            for (name, _) in there.iter().filter(|(name, _)| of(name)) {
                let file = match (read(&folder.join(name)), module_of(name)) {
                    (Ok(Some(file)), Some(of)) if sha256_hex(&file) != of => continue,
                    (Ok(Some(file)), _) => file,
                    (Ok(None), _) => continue,
                    (Err(fault), Some(_)) if fault.reason != Reason::Unreadable => continue,
                    (Err(fault), _) => {
                        return Err(format!(
                            "{name} may name it and cannot be read ({fault}); try again later, or move it out of the folder"
                        ));
                    }
                };
                if file.windows(digest.len()).any(|part| part == digest.as_bytes()) {
                    return Err(why.to_owned());
                }
            }
        }
        Ok(())
    }
}

/// The name of the account whose overlay is in `folder`: that of the solver's own modules, which is made when there is none. A
/// practice copy says with it whose it is.
pub fn account_name(folder: &Path) -> Result<String, String> {
    Archive::of(folder).name_for_a_copy()
}

/// The entries of `next` that `had` does not have, each with why its line cannot be read, if so.
fn entering<'a>(
    archive: &'a Archive,
    had: &'a Overlay,
    next: &'a Overlay,
) -> impl Iterator<Item = (&'a Tool, Option<String>)> {
    let new = next.tools.iter().filter(|tool| !had.tools.contains(tool));
    new.map(move |tool| (tool, archive.line(&tool.module, &tool.digest).err()))
}

/// Checks that every own module that `next` names and `had` does not is whole on the disk, and syncs their folder after
/// `hook`; the caller holds the lock.
pub(crate) fn there(
    archive: &Archive,
    had: &Overlay,
    next: &Overlay,
    hook: &mut dyn FnMut() -> io::Result<()>,
) -> Result<(), String> {
    let mut any = false;
    for (_, wrong) in entering(archive, had, next) {
        any = true;
        wrong.map_or(Ok(()), |why| Err(format!("{why}; your customisations stay as they are")))?;
    }
    if any {
        hook()
            .and_then(|()| sync_directory(&archive.modules()))
            .map_err(|error| format!("your customisations were not saved: {}", error.kind()))?;
    }
    Ok(())
}

/// `next`, the version that an undo goes back to from `had`, without the entries whose modules cannot be used any more, and
/// those with the reasons.
pub(crate) fn usable(archive: &Archive, had: &Overlay, next: &Overlay) -> (Overlay, Vec<Dropped>) {
    let (mut usable, mut without) = (next.clone(), Vec::new());
    for (tool, wrong) in entering(archive, had, next) {
        let Some(why) = wrong else { continue };
        let Tool { replaces, .. } = tool;
        let message = format!("{why}; {replaces} is the built-in module after this step");
        without.push(Dropped { place: format!("tools.{replaces}"), code: "not-there", message });
        usable.tools.retain(|held| held != tool);
    }
    (usable, without)
}

fn identity_bytes(id: &str) -> Vec<u8> {
    let text = |text: &str| Value::String(text.to_owned());
    let whole = json::object([("format", text(ARCHIVE_FORMAT)), ("id", text(id)), ("version", Value::Int(VERSION))]);
    (whole.canonical() + "\n").into_bytes()
}

/// A name that no other archive has. It is no secret.
fn fresh() -> String {
    let chance = [(); 4].map(|()| RandomState::new().build_hasher().finish());
    sha256_hex(format!("{chance:?} {:?} {}", SystemTime::now(), std::process::id()).as_bytes())
}

/// The names and sizes of what lies in `folder`; nothing when it is not there.
fn files(folder: &Path) -> io::Result<Vec<(String, u64)>> {
    let entries = match fs::read_dir(folder) {
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
        entries => entries?,
    };
    entries
        .map(|entry| {
            entry.and_then(|entry| Ok((entry.file_name().to_string_lossy().into_owned(), entry.metadata()?.len())))
        })
        .collect()
}

/// `current` with `tool` in the place of the shipped module that it names, ready for a preview, or why it would not be in
/// force. `product` tells what the program found of it ([`Archive::found`]).
pub fn replace(product: &Product, current: &Overlay, tool: Tool) -> Result<Overlay, String> {
    let mut next = current.clone();
    next.tools.retain(|held| held.replaces != tool.replaces);
    next.tools.push(tool.clone());
    let at = format!("tools[{}]", next.tools.len() - 1);
    match lay(product, &next).dropped.into_iter().find(|one| one.place == at) {
        Some(one) => Err(one.message),
        None => Ok(next),
    }
}

/// `current` with the shipped module `replaces` in its own place again, ready for a preview. The copy stays in the archive.
pub fn take_back(current: &Overlay, replaces: &str) -> Result<Overlay, String> {
    let mut next = current.clone();
    next.tools.retain(|held| held.replaces != replaces);
    match next == *current {
        true => Err(format!("{replaces} is the built-in module already")),
        false => Ok(next),
    }
}
