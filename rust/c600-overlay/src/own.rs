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
//!   refuses. The archive's own name is made again only when [`LIBRARY`] and all whole copies say the same one
//!   ([`Archive::mend`]).
//! - **The library** ([`Archive::library`], P7-H2) is what the solver wrote from nothing: each [`Archive::save`] of a module is
//!   a version of its own, a file like the others with its number and the versions that it uses, each by its digest.
//!   [`LIBRARY`] lists which file is which version, so that a number is given once, also after a removal or when a file is
//!   lost. A version's file comes first and the list after it: a stop between them leaves a whole file that the next
//!   reading takes in. A version that another one uses stays. A program from before the library knows none of the two forms:
//!   it lists the versions as files that it cannot use and changes nothing of them.
//! - **A removed version keeps its text and its number.** A saved run or a script of a closed solve may name it, which nobody
//!   sees here, so [`Archive::remove`] only moves its file to [`REMOVED`], and [`Archive::restore`] moves it back. The place
//!   of the file says what the version is, and the list only tells it where there is no file: so a stop between the move and
//!   the list leaves a version that is there or that is removed, and never one that is missing.
//! - **Whose the files are** says [`IDENTITY`]. When it is lost, a version's file does not say it: only [`LIBRARY`] does, or
//!   a copy ([`Archive::mend`]). Otherwise a file that somebody put into the folder would be the solver's own.
//! - **The entry** is one of the overlay's, with its preview, its confirmed write and its undo. It holds only while the
//!   program finds the module fit ([`Archive::found`], [`crate::Laid::tools`]), which the host asks at every start. An undo
//!   goes through without an entry whose module is gone, and says so ([`crate::Prepared::without`]).
//! - **Nothing goes by itself.** The bound is [`MAX_FILES`] files and [`MAX_ARCHIVE_BYTES`]; at it, a new module is refused
//!   and all others stay. [`Archive::remove`] takes one away that the solver names and that nothing needs, or a file that was
//!   set aside. What is in [`REMOVED`] does not count there and has a bound of its own, [`MAX_REMOVED`] files.
//! - **What the solver agreed to** of the packages of other authors is in [`CONSENTS`] ([`Archive::agree`]). The versions of
//!   such a module do not say it: the host asks for the consent of a text each time ([`Archive::consents`]).
//!
//! - **The archive of a practice copy** ([`Archive::of_copy`]) is the account's own archive, written again in the copy's folder
//!   ([`Archive::copied`]): it has the same name, so an entry, a version and a consent mean the same in both. What is kept,
//!   saved, removed or agreed to there is not in the account's. A folder that came from somebody else has another name, and
//!   nothing in it is used or changed, whatever it says ([`Archive::mine`]).
//!
//! Safe mode has no archive ([`Store::archive`]).
//!
//! [`Store::commit`]: crate::Store::commit
//! [`Store::archive`]: crate::Store::archive

use std::collections::btree_map::Entry;
use std::collections::hash_map::RandomState;
use std::collections::{BTreeMap, BTreeSet};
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

mod consent;
pub use consent::{Consent, Consents, CONSENTS, MAX_CONSENTS};

/// The subfolder of the own modules.
pub const MODULES: &str = "modules";
/// The file in it that names the archive, so that a file of another one is known. It is written once.
pub const IDENTITY: &str = "archive.json";
/// The file in it that says which file is which version of the solver's library.
pub const LIBRARY: &str = "library.json";
/// The folder in it that has the files of the versions that were removed.
pub const REMOVED: &str = "removed";
/// [`REMOVED`] in the overlay's folder.
const REMOVED_PLACE: &str = "modules/removed";
/// The most files in it.
pub const MAX_REMOVED: usize = 4096;
/// The most files that the archive holds, modules and set-aside ones without [`IDENTITY`], [`LIBRARY`], [`REMOVED`] and
/// [`CONSENTS`], and the most bytes of them.
pub const MAX_FILES: usize = 512;
pub const MAX_ARCHIVE_BYTES: u64 = 64 << 20;
/// The longest line: a module and those that it was copied from, without the shipped one at its end.
pub const MAX_LINE: usize = 32;
/// What a damaged [`IDENTITY`] is called when it is set aside.
const ARCHIVE: &str = "archive";
/// What a damaged [`LIBRARY`] is called then.
const LIBRARY_STEM: &str = "library";
const FORMAT: &str = "magic600-own-module";
const ARCHIVE_FORMAT: &str = "magic600-own-modules";
const LIBRARY_FORMAT: &str = "magic600-own-library";
const VERSION: i64 = 1;
/// The form of a file of the library, which a copy's file does not have.
const SAVED_VERSION: i64 = 2;
/// How long a write tries for the lock that another window of the program holds, and how often.
const PATIENCE: Duration = Duration::from_secs(5);
const STEP: Duration = Duration::from_millis(10);
const HELD: &str = "another window of the program is writing in this folder; try again";
const OF_A_COPY: &str = "your copy of a module of the program has this name";

/// An own module as the host gives it and gets it back. `record` is one line with its end, which this crate does not read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Own {
    pub module: String,
    pub record: String,
    pub text: String,
}

/// The steps of [`Archive::keep`], [`Archive::save`], [`Archive::remove`] and [`Archive::restore`]. A write makes the folder,
/// locks and syncs the overlay's folder, then for each file sets a damaged one aside, writes and publishes, and syncs the
/// archive's folder at the end. A version is synced before the list that names it is written, and the folder once more after
/// that. A removal locks, removes and syncs. The one of a version makes [`REMOVED`] when it is not there, moves the file and
/// syncs both folders before the list is written and synced; the way back is the same without the folder.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeepStep {
    MakeFolder,
    Lock,
    SyncFolder,
    SetAside,
    WriteTemp,
    Publish,
    Remove,
    Move,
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

/// A version of the solver's library as it was saved.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Made {
    pub own: Own,
    /// When it was saved, in seconds since 1970 by this machine's clock.
    pub saved: i64,
    /// The versions that its text imports, as [`versioned`] calls them, each with the digest of its file.
    pub uses: BTreeMap<String, String>,
}

/// What stands under a number of the library.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Version {
    /// The digest of its file.
    pub digest: String,
    /// The version, or why it cannot be used. A removed one cannot be.
    pub held: Result<Made, String>,
    /// Set for one that was removed.
    pub removed: Option<Removed>,
}

/// What is known of the file of a removed version. [`Archive::all`] reads each, and [`Archive::library`] only those that
/// [`LIBRARY`] does not tell.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Removed {
    /// [`Made::saved`], where the file was read and is whole.
    pub saved: Option<i64>,
    /// Why it cannot be brought back, where that is known.
    pub why: Option<String>,
}

impl Version {
    fn there(digest: &str, held: Result<Made, String>) -> Version {
        Version { digest: digest.to_owned(), held, removed: None }
    }

    fn gone(digest: &str, removed: Removed) -> Version {
        let held = Err(match &removed.why {
            None => "it was removed; bring it back from the list of your modules, or name another version".to_owned(),
            Some(why) => format!("it was removed, and {why}; name another version"),
        });
        Version { digest: digest.to_owned(), held, removed: Some(removed) }
    }
}

/// The solver's library: the versions of each module by their numbers.
pub type Library = BTreeMap<String, BTreeMap<u32, Version>>;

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
    /// The archive that the file says to be of, and the version of the library with its number.
    Made(String, u32, Made),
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

/// What [`LIBRARY`] says of a module: the number that its next version gets, the file of each version, and the file of each
/// one that was removed.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Row {
    next: u32,
    versions: BTreeMap<u32, String>,
    removed: BTreeMap<u32, String>,
}

type Rows = BTreeMap<String, Row>;

/// What [`LIBRARY`] is.
enum List {
    Known(Rows),
    Lost(&'static str),
    /// Something that this program cannot judge now, and why.
    Bad(String),
}

/// All that the archive holds, read once.
struct Survey {
    list: List,
    library: Library,
    /// What is no version of the library, as [`Archive::list`] tells it.
    others: Vec<(String, Held)>,
    /// Why nobody can say what one of the files is: it cannot be read now, or has a form that is not known. Those that were
    /// removed use nothing, so they do not count here.
    unread: Option<String>,
    /// Why the files alone do not tell which versions there were, which matters when the list is lost.
    unclear: Option<String>,
    /// Whether a file was the one of a version, or may have been: by what is left of a damaged one, or since nobody can read
    /// it now.
    had: bool,
}

impl Survey {
    /// The module and the number of the version whose file has the digest `digest`.
    fn slot(&self, digest: &str) -> Option<(String, u32)> {
        let mut all =
            self.library.iter().flat_map(|(module, of)| of.iter().map(move |(number, one)| (module, number, one)));
        all.find(|(.., one)| one.digest == digest).map(|(module, number, _)| (module.clone(), *number))
    }

    /// Whether a copy in the archive has the name `module`.
    fn copied(&self, module: &str) -> bool {
        self.others.iter().any(|(_, held)| matches!(held, Held::Whole(copy) if copy.module == module))
    }

    /// The versions that import the version `name`.
    fn users(&self, name: &str) -> Vec<String> {
        let mut users = Vec::new();
        for (module, versions) in &self.library {
            for (number, version) in versions {
                if version.held.as_ref().is_ok_and(|made| made.uses.contains_key(name)) {
                    users.push(versioned(module, *number));
                }
            }
        }
        users
    }
}

/// What an import calls the version `number` of `module`.
pub fn versioned(module: &str, number: u32) -> String {
    format!("{module}@{number}")
}

fn module_and_number(name: &str) -> Option<(&str, u32)> {
    let (module, digits) = name.rsplit_once('@')?;
    let of = |number: &u32| (1..u32::MAX).contains(number) && number.to_string() == digits;
    let number = digits.parse().ok().filter(of)?;
    Some((module, number))
}

/// `names` in one sentence: `a@1`, `a@1 and b@2`.
fn all_of(names: &[String]) -> String {
    match names {
        [] => String::new(),
        [one] => one.clone(),
        [first @ .., last] => format!("{} and {last}", first.join(", ")),
    }
}


/// What came into the archive of a practice copy of one kind ([`Archive::copied`]).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Part {
    /// How many, without the removed versions.
    pub count: usize,
    /// The digest or the name of each one that does not read, which stays, and why.
    pub stay: Vec<(String, String)>,
}

/// What the archive of a practice copy is made of.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Copied {
    /// The copies of shipped modules and the versions of the library.
    pub modules: Part,
    pub consents: Part,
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
        (is_sha256_hex(stem) || stem == ARCHIVE || stem == LIBRARY_STEM)
            && !number.is_empty()
            && number.bytes().all(|b| b.is_ascii_digit())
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

/// The bytes of the file of `made`, the version `number` of its module, in the archive `archive`.
fn made_bytes(archive: &str, number: u32, made: &Made) -> Vec<u8> {
    let text = |text: &str| Value::String(text.to_owned());
    let uses = made.uses.iter().map(|(name, digest)| (name.clone(), text(digest))).collect();
    let head = json::object([
        ("archive", text(archive)),
        ("format", text(FORMAT)),
        ("module", text(&made.own.module)),
        ("number", Value::Int(number.into())),
        ("saved", Value::Int(made.saved)),
        ("uses", Value::Object(uses)),
        ("version", Value::Int(SAVED_VERSION)),
    ]);
    [head.canonical().as_str(), "\n", &made.own.record, &made.own.text].concat().into_bytes()
}

/// The archive, the number and the version that `file` holds; `None` for another form.
fn parse_made(file: &[u8]) -> Option<(String, u32, Made)> {
    let (first, rest) = std::str::from_utf8(file).ok()?.split_once('\n')?;
    let (record, text) = rest.split_at(rest.find('\n')? + 1);
    let head = json::parse(first.as_bytes()).ok()?;
    let word = |name: &str| head.get(name).and_then(Value::as_str).map(str::to_owned);
    let own = Own { module: word("module")?, record: record.to_owned(), text: text.to_owned() };
    let number = u32::try_from(head.get("number")?.as_i64()?).ok().filter(|number| (1..u32::MAX).contains(number))?;
    let use_of = |(name, digest): (&String, &Value)| {
        module_and_number(name)?;
        Some((name.clone(), digest.as_str().filter(|digest| is_sha256_hex(digest))?.to_owned()))
    };
    let uses = head.get("uses")?.as_object()?.iter().map(use_of).collect::<Option<_>>()?;
    let made = Made { own, saved: head.get("saved")?.as_i64()?, uses };
    let archive = word("archive")?;
    (made_bytes(&archive, number, &made) == file).then_some((archive, number, made))
}

/// The bytes of [`LIBRARY`] for the archive `archive`.
fn library_bytes(archive: &str, rows: &Rows) -> Vec<u8> {
    let text = |text: &str| Value::String(text.to_owned());
    let numbers = |of: &BTreeMap<u32, String>| {
        Value::Object(of.iter().map(|(number, digest)| (number.to_string(), text(digest))).collect())
    };
    let row = |(module, row): (&String, &Row)| {
        let of = json::object([
            ("next", Value::Int(row.next.into())),
            ("removed", numbers(&row.removed)),
            ("versions", numbers(&row.versions)),
        ]);
        (module.clone(), of)
    };
    let whole = json::object([
        ("archive", text(archive)),
        ("format", text(LIBRARY_FORMAT)),
        ("modules", Value::Object(rows.iter().map(row).collect())),
        ("version", Value::Int(VERSION)),
    ]);
    (whole.canonical() + "\n").into_bytes()
}

/// The archive and the rows that `file` holds; `None` for another form.
fn parse_library(file: &[u8]) -> Option<(String, Rows)> {
    let whole = json::parse(file).ok()?;
    let numbers = |of: &Value| {
        let one = |(number, digest): (&String, &Value)| {
            let digest = digest.as_str().filter(|digest| is_sha256_hex(digest))?;
            Some((number.parse().ok().filter(|number| *number > 0)?, digest.to_owned()))
        };
        of.as_object()?.iter().map(one).collect::<Option<BTreeMap<u32, String>>>()
    };
    let row = |(module, row): (&String, &Value)| {
        let next = u32::try_from(row.get("next")?.as_i64()?).ok()?;
        let (versions, removed) = (numbers(row.get("versions")?)?, numbers(row.get("removed")?)?);
        let last = versions.keys().chain(removed.keys()).max().copied().unwrap_or(0);
        let once = !versions.keys().any(|number| removed.contains_key(number));
        (once && last < next).then(|| (module.clone(), Row { next, versions, removed }))
    };
    let rows = whole.get("modules")?.as_object()?.iter().map(row).collect::<Option<Rows>>()?;
    let archive = whole.get("archive")?.as_str()?.to_owned();
    // Writing it again finds every other field, order and space.
    (library_bytes(&archive, &rows) == file).then_some((archive, rows))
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

    /// The same for whatever uses or changes something: the archive of a practice copy is used only where the account's has
    /// its name too, so that it is the solver's.
    fn mine(&self) -> Result<Name, String> {
        let name = self.identity()?;
        if let Name::Known(id) = &name {
            self.is_mine(id)?;
        }
        Ok(name)
    }

    /// Refuses the name `id` for the archive of a practice copy, unless it is the one of the account's.
    fn is_mine(&self, id: &str) -> Result<(), String> {
        let Some(account) = &self.account else { return Ok(()) };
        match Archive::of(account).identity() {
            Ok(Name::Known(own)) if own == id => Ok(()),
            Ok(_) => Err(format!("{MODULES} comes with a copy that was not made here, and nothing in it is used")),
            Err(why) => Err(format!("in the account, {why}, so nothing tells whether {MODULES} of this copy is yours")),
        }
    }

    /// The file of `digest`, whatever archive it says to be of.
    fn file(&self, digest: &str) -> Look {
        self.file_in(MODULES, digest)
    }

    /// The same in the folder `place`, which is [`MODULES`] or [`REMOVED_PLACE`].
    fn file_in(&self, place: &str, digest: &str) -> Look {
        let at = |why: &str| format!("{place}/{} {why}", file_name(digest));
        if !is_sha256_hex(digest) {
            return Look::Bad("its digest is not a SHA-256 digest".to_owned());
        }
        if self.stop.load(Ordering::Relaxed) {
            return Look::Bad(at("was not read, since the program is closing"));
        }
        // Neither a folder nor the file is a link to another place.
        let path = self.folder.join(place).join(file_name(digest));
        let folders = if place == MODULES { &[MODULES][..] } else { &[MODULES, place] };
        let folders = folders.iter().map(|folder| (self.folder.join(folder), fs::Metadata::is_dir as fn(&_) -> bool));
        for (path, is) in folders.chain([(path.clone(), fs::Metadata::is_file as fn(&_) -> bool)]) {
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
        if let Some((archive, own, parent)) = parse(&file) {
            return Look::Whole(archive, own, parent);
        }
        parse_made(&file).map_or_else(
            || Look::Bad(at("has a form that this version of the program does not know")),
            |(archive, number, made)| Look::Made(archive, number, made),
        )
    }

    /// The same, where a whole module is one of this archive.
    fn look(&self, digest: &str) -> Look {
        self.look_in(MODULES, digest)
    }

    fn look_in(&self, place: &str, digest: &str) -> Look {
        let look = self.file_in(place, digest);
        let (Look::Whole(archive, ..) | Look::Made(archive, ..)) = &look else { return look };
        let foreign = || format!("{place}/{} comes from another folder", file_name(digest));
        match self.mine() {
            Ok(Name::Known(id)) if id == *archive => look,
            Ok(Name::Known(_)) => Look::Bad(foreign()),
            // Without a list that says otherwise it is a file that anybody may have put there.
            Ok(Name::Lost(what)) if matches!(look, Look::Made(..)) && self.listed().as_ref() != Some(archive) => {
                Look::Bad(format!(
                    "{}, or it is yours and what says so is lost: {MODULES}/{IDENTITY} is {what}, and {MODULES}/{LIBRARY} \
                     does not say it either",
                    foreign()
                ))
            }
            Ok(Name::Lost(what)) => Look::Bad(format!(
                "{MODULES}/{IDENTITY} is {what}, so nothing tells whose the module is; the program makes it again at its \
                 next start when all whole modules say the same"
            )),
            Err(why) => Look::Bad(why),
        }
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

    /// The archive that [`LIBRARY`] says to be of, where it is whole.
    fn listed(&self) -> Option<String> {
        Some(parse_library(&read(&self.modules().join(LIBRARY)).ok()??)?.0)
    }

    /// The digests of the files of the versions that were removed. A link in the place of the folder is none.
    fn removed_files(&self) -> io::Result<BTreeSet<String>> {
        let folder = self.folder.join(REMOVED_PLACE);
        match fs::symlink_metadata(&folder) {
            Ok(meta) if meta.is_dir() => {}
            Err(error) if error.kind() != ErrorKind::NotFound => return Err(error),
            _ => return Ok(BTreeSet::new()),
        }
        Ok(files(&folder)?.iter().filter_map(|(name, _)| module_of(name).map(str::to_owned)).collect())
    }

    /// The name that [`LIBRARY`] and every whole copy say, for an [`IDENTITY`] that is `what`; none when there is no module.
    /// A version's file never says it: one that somebody put there would make itself the solver's own.
    fn agreed(&self, what: &str) -> Result<Option<String>, String> {
        let wrong = |why: &str| format!("{MODULES}/{IDENTITY} is {what}, and {why}");
        let unread = |place: &str, error: io::Error| wrong(&format!("{place} cannot be read ({})", error.kind()));
        let there = files(&self.modules()).map_err(|error| unread(MODULES, error))?;
        let there = there.iter().filter_map(|(name, _)| module_of(name)).map(|digest| (MODULES, digest.to_owned()));
        let away = self.removed_files().map_err(|error| unread(REMOVED_PLACE, error))?;
        let mut names: BTreeSet<_> = self.listed().into_iter().collect();
        let (listed, mut said, mut damaged) = (names.clone(), BTreeSet::new(), false);
        for (place, digest) in there.chain(away.into_iter().map(|digest| (REMOVED_PLACE, digest))) {
            match self.file_in(place, &digest) {
                Look::Whole(archive, ..) if place == MODULES => drop(names.insert(archive)),
                Look::Made(archive, ..) if !listed.contains(&archive) => drop(said.insert(archive)),
                Look::Whole(..) | Look::Made(..) | Look::Missing => {}
                Look::Damaged(_) => damaged = true,
                Look::Bad(why) => {
                    return Err(wrong(&format!("{why}; try again later, or move that file out of {MODULES}")));
                }
            }
        }
        // Files of another folder than all the rest is from are no question: they stay what they are.
        if !said.is_empty() && names.iter().all(|name| said.contains(name)) {
            return Err(wrong(&format!(
                "{MODULES}/{LIBRARY} does not say whose the saved modules in {MODULES} are, so they may come from another \
                 folder; put one of the two back from a copy, or move the modules that are not yours out of {MODULES}"
            )));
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
        let what = match self.mine()? {
            Name::Known(id) => return Ok(id),
            Name::Lost(what) => what,
        };
        let agreed = self.agreed(what)?;
        let again = agreed.is_some();
        let id = match (agreed, &self.account) {
            (Some(id), _) => id,
            (None, Some(account)) => {
                Archive { stop: Arc::clone(&self.stop), ..Archive::of(account) }.name_for_a_copy()?
            }
            (None, None) => fresh(),
        };
        self.is_mine(&id)?;
        if what == DAMAGED {
            self.set_aside(IDENTITY, ARCHIVE, told, hook)?;
        }
        self.put(IDENTITY, &identity_bytes(&id), hook)
            .map_err(|error| format!("{MODULES}/{IDENTITY} was {what} and was not written ({})", error.kind()))?;
        if again {
            told.push(format!("{MODULES}/{IDENTITY} was {what} and was made again from what all your modules say"));
        }
        Ok(id)
    }

    /// Makes [`IDENTITY`] again when it is lost and [`LIBRARY`] and every whole copy say the same name, and tells what was
    /// done, in sentences for the solver; nothing when there is nothing to do. The versions of the library say no name: with
    /// both files lost they stay what nobody can say, and the refusal says so. The host asks at each start, before
    /// [`Archive::found`], and with each list. It waits for no lock: while another window writes, it says so, and the next
    /// call tries again. The refusal says what the solver can do.
    pub fn mend(&self) -> Result<Vec<String>, String> {
        let failed = |error: io::Error| format!("{MODULES}/{IDENTITY} cannot be looked at ({})", error.kind());
        if matches!(self.identity()?, Name::Known(_)) {
            return Ok(Vec::new());
        }
        let there = files(&self.modules()).map_err(failed)?;
        if !there.iter().any(|(name, _)| module_of(name).is_some()) && self.removed_files().map_err(failed)?.is_empty()
        {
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
                Look::Made(_, number, made) => {
                    let name = versioned(&made.own.module, number);
                    return Err(failed(format!("{MODULES}/{} holds {name} of your library", file_name(&digest))));
                }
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

    /// Every copy in the archive by its digest, and every damaged file that was set aside by its name: what
    /// [`Archive::remove`] takes. A file that is no version of the library, though it says so, is here too.
    pub fn list(&self) -> Result<Vec<(String, Held)>, String> {
        Ok(self.survey(false)?.others)
    }

    /// Every version of the solver's library, those included that cannot be used or were removed, each with the reason. The
    /// files of the removed ones are not read as long as [`LIBRARY`] tells which they are, since the program asks this at its
    /// start.
    pub fn library(&self) -> Result<Library, String> {
        Ok(self.survey(false)?.library)
    }

    /// What [`Archive::list`] and [`Archive::library`] give, from one reading, which looks at the files of the removed
    /// versions too.
    pub fn all(&self) -> Result<(Vec<(String, Held)>, Library), String> {
        self.survey(true).map(|survey| (survey.others, survey.library))
    }

    /// [`LIBRARY`], where it is one of this archive.
    fn rows(&self) -> List {
        let bad = |why: &str| List::Bad(format!("{MODULES}/{LIBRARY} {why}"));
        let file = match read(&self.modules().join(LIBRARY)) {
            Ok(Some(file)) => file,
            Ok(None) => return List::Lost(MISSING),
            Err(fault) if fault.reason == Reason::Unreadable => return bad(&format!("cannot be read ({fault})")),
            Err(_) => return List::Lost(DAMAGED),
        };
        let later = |said: &Value| said.get("version").and_then(Value::as_i64).is_some_and(|it| it > VERSION);
        if json::parse(&file).is_ok_and(|said| later(&said)) {
            return bad("was written by a later version of the program");
        }
        match (parse_library(&file), self.mine()) {
            (None, _) => List::Lost(DAMAGED),
            (Some((archive, _)), Ok(Name::Known(id))) if archive != id => bad("comes from another folder"),
            (Some((_, rows)), _) => List::Known(rows),
        }
    }

    /// The file in [`REMOVED`] of the version `number` of `module`, whole and of this archive.
    fn removed_version(&self, module: &str, number: u32, digest: &str) -> Result<Made, String> {
        let is = |what: &str| Err(format!("{REMOVED_PLACE}/{} {what}", file_name(digest)));
        match self.look_in(REMOVED_PLACE, digest) {
            Look::Made(_, of, made) if of == number && made.own.module == module => Ok(made),
            Look::Made(_, of, made) => is(&format!("holds {}", versioned(&made.own.module, of))),
            Look::Whole(_, own, _) => is(&format!("holds {}", own.module)),
            Look::Missing => is("is missing"),
            Look::Damaged(why) | Look::Bad(why) => Err(why),
        }
    }

    /// Reads the archive. Where a version's file lies says whether the version is there or was removed. The list says which
    /// file has which number, and of a file that is in neither folder what the version was. The files of removed versions that
    /// the list tells are read only when `deep`.
    fn survey(&self, deep: bool) -> Result<Survey, String> {
        let there =
            files(&self.modules()).map_err(|error| format!("your modules cannot be listed: {}", error.kind()))?;
        let list = self.rows();
        let rows = if let List::Known(rows) = &list { rows.clone() } else { Rows::new() };
        let (library, others) = (Library::new(), Vec::new());
        let mut survey = Survey { list, library, others, unread: None, unclear: None, had: false };
        let (mut made, mut lost) = (BTreeMap::new(), BTreeMap::new());
        for (name, _) in there {
            let Some(digest) = module_of(&name) else {
                survey.others.extend(is_set_aside(&name).then_some((name, Held::SetAside)));
                continue;
            };
            match self.look(digest) {
                Look::Whole(_, own, _) => survey.others.push((digest.to_owned(), Held::Whole(own))),
                Look::Made(_, number, one) => drop(made.insert(digest.to_owned(), (number, one))),
                Look::Damaged(why) => {
                    let form = self.form_of_damaged(digest);
                    if form != Some(VERSION) {
                        survey.unclear.get_or_insert_with(|| why.clone());
                    }
                    survey.had |= form == Some(SAVED_VERSION);
                    lost.insert(digest.to_owned(), why);
                }
                Look::Bad(why) => {
                    survey.unread.get_or_insert_with(|| why.clone());
                    survey.had |= !self.reads(MODULES, digest);
                    lost.insert(digest.to_owned(), why);
                }
                Look::Missing => {}
            }
        }
        let (mut away, unseen) = match self.removed_files() {
            Ok(away) => (away, None),
            Err(error) => (BTreeSet::new(), Some(format!("{REMOVED_PLACE} cannot be read ({})", error.kind()))),
        };
        if let Some(why) = &unseen {
            survey.unclear.get_or_insert_with(|| why.clone());
            survey.had = true;
        }
        let missing = |digest: &str| unseen.clone().unwrap_or(format!("{MODULES}/{} is missing", file_name(digest)));
        for (module, row) in &rows {
            let there = row.versions.iter().map(|one| (one, false));
            for ((number, digest), taken) in there.chain(row.removed.iter().map(|one| (one, true))) {
                let is_away = away.remove(digest);
                let known = |why: Result<Made, String>| match why {
                    Ok(made) => Removed { saved: Some(made.saved), why: None },
                    Err(why) => Removed { saved: None, why: Some(why) },
                };
                let version = match (made.remove(digest), lost.remove(digest)) {
                    (Some((is, one)), _) if is == *number && one.own.module == *module => {
                        Version::there(digest, Ok(one))
                    }
                    (Some((is, one)), _) => {
                        let holds = versioned(&one.own.module, is);
                        Version::there(digest, Err(format!("{MODULES}/{} holds {holds}", file_name(digest))))
                    }
                    (None, Some(why)) => Version::there(digest, Err(why)),
                    (None, None) if is_away && !deep => Version::gone(digest, Removed::default()),
                    (None, None) if is_away => {
                        Version::gone(digest, known(self.removed_version(module, *number, digest)))
                    }
                    (None, None) if taken => {
                        let why = format!("{REMOVED_PLACE}/{} is missing", file_name(digest));
                        Version::gone(digest, known(Err(unseen.clone().unwrap_or(why))))
                    }
                    (None, None) => Version::there(digest, Err(missing(digest))),
                };
                survey.library.entry(module.clone()).or_default().insert(*number, version);
            }
        }
        // A whole file that the list does not have is one whose save stopped before the list, or one that was put back. One
        // that was removed has lost its list.
        let mut unlisted: Vec<_> = made.into_iter().map(|(digest, one)| (MODULES, digest, one)).collect();
        for digest in away {
            match self.look_in(REMOVED_PLACE, &digest) {
                Look::Made(_, number, one) => unlisted.push((REMOVED_PLACE, digest, (number, one))),
                Look::Damaged(why) | Look::Bad(why) => {
                    survey.unclear.get_or_insert(why);
                    survey.had |= !self.reads(REMOVED_PLACE, &digest);
                }
                // A copy is no version, whoever put it there.
                Look::Whole(..) | Look::Missing => {}
            }
        }
        for (at, digest, (number, one)) in unlisted {
            let (module, name) = (one.own.module.clone(), versioned(&one.own.module, number));
            let version = match at {
                MODULES => Version::there(&digest, Ok(one)),
                _ => Version::gone(&digest, Removed { saved: Some(one.saved), why: None }),
            };
            match survey.library.entry(module.clone()).or_default().entry(number) {
                Entry::Vacant(place) => drop(place.insert(version)),
                // The same file in both folders is one version, which is there.
                Entry::Occupied(place) if place.get().digest == digest => {}
                Entry::Occupied(mut place) => {
                    let other = place.get();
                    let of = if other.removed.is_some() { REMOVED_PLACE } else { MODULES };
                    let (this, other) = (file_name(&digest), file_name(&other.digest));
                    let two = format!("{at}/{this} and {of}/{other} both say to be {name}");
                    // The list settles which one it is.
                    let listed = |row: &Row| row.versions.contains_key(&number) || row.removed.contains_key(&number);
                    if !rows.get(&module).is_some_and(listed) {
                        survey.unclear = Some(two.clone());
                        let why = format!("{two}; move the wrong one out of {MODULES}");
                        let had = place.get().digest.clone();
                        place.insert(match of {
                            MODULES => Version::there(&had, Err(why)),
                            _ => Version::gone(&had, Removed { saved: None, why: Some(why) }),
                        });
                    }
                    survey.others.extend((at == MODULES).then_some((digest, Held::Damaged(two))));
                }
            }
        }
        // What a version was saved with is what it uses, or it cannot be used.
        let mut named = Vec::new();
        for version in survey.library.values_mut().flat_map(BTreeMap::values_mut) {
            named.extend(version.held.iter().flat_map(|one| one.uses.clone()));
        }
        for (name, digest) in named {
            let (module, number) = module_and_number(&name).expect("the form was read");
            if let Entry::Vacant(place) = survey.library.entry(module.to_owned()).or_default().entry(number) {
                let held = Err(lost.remove(&digest).unwrap_or_else(|| missing(&digest)));
                place.insert(Version::there(&digest, held));
            }
        }
        let digests: BTreeMap<_, _> = survey
            .library
            .iter()
            .flat_map(|(module, of)| of.iter().map(|(number, one)| (versioned(module, *number), one.digest.clone())))
            .collect();
        for version in survey.library.values_mut().flat_map(BTreeMap::values_mut) {
            let Ok(one) = &version.held else { continue };
            if let Some((name, _)) = one.uses.iter().find(|(name, digest)| digests.get(*name) != Some(digest)) {
                version.held = Err(format!("it was saved with another {name} than the one that is there now"));
            }
        }
        survey.others.extend(lost.into_iter().map(|(digest, why)| (digest, Held::Damaged(why))));
        survey.others.sort_by_key(|(name, _)| if is_set_aside(name) { name.clone() } else { file_name(name) });
        Ok(survey)
    }

    /// Whether the file can be read, so that it is known whose it is.
    fn reads(&self, place: &str, digest: &str) -> bool {
        matches!(self.file_in(place, digest), Look::Whole(..) | Look::Made(..))
    }

    /// The form that the damaged file of `digest` had, where its first line still says it.
    fn form_of_damaged(&self, digest: &str) -> Option<i64> {
        let file = read(&self.modules().join(file_name(digest))).ok()??;
        json::parse(file.split(|byte| *byte == b'\n').next()?).ok()?.get("version")?.as_i64()
    }

    /// What [`LIBRARY`] says after the next write of it: all that the list and the files tell of the versions.
    fn merged(survey: &Survey) -> Result<Rows, String> {
        let mut rows = match &survey.list {
            List::Known(rows) => rows.clone(),
            List::Bad(why) => return Err(why.clone()),
            // There never was one: a save writes the list before the first version.
            List::Lost(MISSING) if survey.library.is_empty() && !survey.had => Rows::new(),
            List::Lost(what) => match survey.unread.as_ref().or(survey.unclear.as_ref()) {
                None => Rows::new(),
                Some(why) => {
                    return Err(format!(
                        "{MODULES}/{LIBRARY} is {what}, and {why}, so nothing tells which versions you had; put one of the \
                         two back from a copy, or move that file out of {MODULES}"
                    ))
                }
            },
        };
        for (module, versions) in &survey.library {
            let row = rows.entry(module.clone()).or_default();
            for (number, version) in versions {
                let (is, was) = match version.removed {
                    Some(_) => (&mut row.removed, &mut row.versions),
                    None => (&mut row.versions, &mut row.removed),
                };
                was.remove(number);
                is.insert(*number, version.digest.clone());
                row.next = row.next.max(number + 1);
            }
        }
        Ok(rows)
    }

    /// Writes [`LIBRARY`] and syncs the folder; the caller holds the lock.
    fn list_versions(
        &self,
        archive: &str,
        rows: &Rows,
        hook: &mut dyn FnMut(KeepStep) -> io::Result<()>,
    ) -> io::Result<()> {
        self.put(LIBRARY, &library_bytes(archive, rows), hook)?;
        hook(KeepStep::SyncModules).and_then(|()| sync_directory(&self.modules()))
    }

    /// Writes [`LIBRARY`] after a version's file was moved, which counts already.
    fn list_moved(
        &self,
        list: &List,
        archive: &str,
        rows: &Rows,
        hook: &mut dyn FnMut(KeepStep) -> io::Result<()>,
    ) -> Result<(), String> {
        if matches!(list, List::Lost(DAMAGED)) {
            self.set_aside(LIBRARY, LIBRARY_STEM, &mut Vec::new(), hook)?;
        }
        self.list_versions(archive, rows, hook).map_err(|error| {
            format!("{MODULES}/{LIBRARY} does not say so yet ({}); the next save does that", error.kind())
        })
    }

    /// Saves `own`, which the solver wrote and copied from nothing, as the next version of its name, and tells its number.
    /// Versions count from 1 for each name; the earlier ones stay, and a number is never given again. `uses` are the versions
    /// that the text imports, by the names that [`versioned`] gives, each with the digest that it was judged with.
    pub fn save(&self, own: &Own, uses: &BTreeMap<String, String>) -> Result<(u32, Saved), String> {
        self.save_with_hook(own, uses, &mut |_| Ok(()))
    }

    /// As [`Archive::save`], invoking `hook` before each [`KeepStep`].
    pub fn save_with_hook(
        &self,
        own: &Own,
        uses: &BTreeMap<String, String>,
        hook: &mut dyn FnMut(KeepStep) -> io::Result<()>,
    ) -> Result<(u32, Saved), String> {
        let mut told = Vec::new();
        match self.write_version(own, uses, &mut told, hook) {
            Ok((number, digest)) => Ok((number, Saved { digest, told })),
            Err(why) => Err(stopped(&format!("{} was not saved: {why}", own.module), &told)),
        }
    }

    fn write_version(
        &self,
        own: &Own,
        uses: &BTreeMap<String, String>,
        told: &mut Vec<String>,
        hook: &mut dyn FnMut(KeepStep) -> io::Result<()>,
    ) -> Result<(u32, String), String> {
        let failed = |error: io::Error| error.kind().to_string();
        if !of_the_form(own) || own.module.contains('@') || uses.keys().any(|name| module_and_number(name).is_none()) {
            return Err("its name, its record or its imports have not the form of the archive".to_owned());
        }
        let _guard = self.begin(hook)?;
        let archive = self.named(told, hook)?;
        let survey = self.survey(false)?;
        if self.stop.load(Ordering::Relaxed) {
            return Err("the program is closing".to_owned());
        }
        let mut rows = Self::merged(&survey)?;
        if survey.copied(&own.module) {
            return Err(format!("{OF_A_COPY}; give yours another"));
        }
        for (name, digest) in uses {
            let (module, number) = module_and_number(name).expect("looked at above");
            match survey.library.get(module).and_then(|versions| versions.get(&number)) {
                Some(Version { held: Ok(_), digest: is, .. }) if is == digest => {}
                Some(Version { held: Err(why), .. }) => return Err(format!("{name} cannot be used: {why}")),
                Some(_) => return Err(format!("{name} is another one now than when it was looked at; save it again")),
                None => return Err(format!("{name} is not there any more")),
            }
        }
        match &survey.list {
            List::Lost(DAMAGED) => self.set_aside(LIBRARY, LIBRARY_STEM, told, hook)?,
            // From here on a list that is missing is one that was lost.
            List::Lost(_) => {
                self.list_versions(&archive, &rows, hook)
                    .map_err(|error| format!("{MODULES}/{LIBRARY} was not written ({})", error.kind()))?;
            }
            _ => {}
        }
        if let (List::Lost(what), false) = (&survey.list, rows.is_empty()) {
            told.push(format!("{MODULES}/{LIBRARY} was {what} and was made again from your saved modules"));
        }
        let row = rows.entry(own.module.clone()).or_default();
        let number = row.next.max(1);
        row.next = number.checked_add(1).ok_or("it has more versions than the program can count")?;
        let made = Made { own: own.clone(), saved: seconds(), uses: uses.clone() };
        let file = made_bytes(&archive, number, &made);
        let digest = sha256_hex(&file);
        self.room_for(&file)?;
        self.put(&file_name(&digest), &file, hook).map_err(failed)?;
        // The version is there from here on: what goes wrong now is told beside it, and it is not saved once more for that.
        let name = versioned(&own.module, number);
        if let Err(error) = hook(KeepStep::SyncModules).and_then(|()| sync_directory(&self.modules())) {
            told.push(format!("{name} was written, but may not survive a power cut ({})", error.kind()));
            return Ok((number, digest));
        }
        row.versions.insert(number, digest.clone());
        if let Err(error) = self.list_versions(&archive, &rows, hook) {
            told.push(format!(
                "{name} was written, and {MODULES}/{LIBRARY} does not list it yet ({}); the next save does that",
                error.kind()
            ));
        }
        Ok((number, digest))
    }

    /// Moves the file of `digest` to [`REMOVED`]; the caller holds the lock. The text is in one of the two folders at each
    /// step, and what is there already stays: a file that is not whole never takes the place of another one. The refusal
    /// comes with whether the file has its new place.
    fn move_away(&self, digest: &str, hook: &mut dyn FnMut(KeepStep) -> io::Result<()>) -> Result<(), (bool, String)> {
        let (file, folder) = (file_name(digest), self.folder.join(REMOVED_PLACE));
        let not_yet = |why: String| (false, why);
        let failed = |error: io::Error| not_yet(error.kind().to_string());
        let there = match fs::symlink_metadata(&folder) {
            Ok(meta) if meta.is_dir() => files(&folder).map_err(failed)?,
            Ok(_) => return Err(not_yet(format!("{REMOVED_PLACE} is no folder; move it out of {MODULES}"))),
            Err(error) if error.kind() != ErrorKind::NotFound => return Err(failed(error)),
            Err(_) => {
                let made = hook(KeepStep::MakeFolder).and_then(|()| fs::create_dir(&folder));
                made.and_then(|()| sync_directory(&self.modules())).map_err(failed)?;
                Vec::new()
            }
        };
        if there.iter().any(|(name, _)| *name == file) {
            if !matches!(self.file(digest), Look::Made(..)) {
                return Err(not_yet(format!(
                    "{MODULES}/{file} is not whole, and {REMOVED_PLACE}/{file} is there already; move one of the two out of \
                     {MODULES}"
                )));
            }
        } else if there.len() >= MAX_REMOVED {
            return Err(not_yet(format!(
                "{REMOVED_PLACE} holds {MAX_REMOVED} files, which is the most; move those that you do not need any more out \
                 of {MODULES}"
            )));
        }
        let moved = hook(KeepStep::Move).and_then(|()| fs::rename(self.modules().join(&file), folder.join(&file)));
        moved.map_err(failed)?;
        self.sync_both([&folder, &self.modules()], hook).map_err(|error| (true, error.kind().to_string()))
    }

    /// Syncs the folder that got a file and then the one that had it, so that a power cut leaves it in one of them.
    fn sync_both(&self, folders: [&Path; 2], hook: &mut dyn FnMut(KeepStep) -> io::Result<()>) -> io::Result<()> {
        hook(KeepStep::SyncModules)?;
        folders.into_iter().try_for_each(sync_directory)
    }

    /// Takes the version with the file `digest` off the library, unless another version uses it. Its file goes to
    /// [`REMOVED`] and its number stays its own.
    fn remove_version(&self, digest: &str, hook: &mut dyn FnMut(KeepStep) -> io::Result<()>) -> Result<(), String> {
        hook(KeepStep::Lock).map_err(|error| format!("your module was not removed: {}", error.kind()))?;
        let _guard = self.lock().map_err(|why| format!("your module was not removed: {why}"))?;
        let survey = self.survey(false)?;
        let (module, number) = survey.slot(digest).ok_or_else(|| format!("there is no module {digest}"))?;
        let name = versioned(&module, number);
        let stays = |why: &str| format!("your module {name} stays: {why}");
        if survey.library[&module][&number].removed.is_some() {
            return Err(format!("your module {name} was removed already"));
        }
        let users = survey.users(&name);
        if !users.is_empty() {
            return Err(stays(&format!("{} {} it", all_of(&users), if users.len() == 1 { "uses" } else { "use" })));
        }
        if let Some(why) = &survey.unread {
            let what =
                format!("{why}, so nothing tells whether that uses it; try again later, or move that file out of");
            return Err(stays(&format!("{what} {MODULES}")));
        }
        let archive = self.known().map_err(|why| stays(&why))?;
        let mut rows = Self::merged(&survey).map_err(|why| stays(&why))?;
        // A version whose file is gone already is only taken off the list.
        if fs::symlink_metadata(self.modules().join(file_name(digest))).is_ok() {
            self.move_away(digest, hook).map_err(|(moved, why)| match moved {
                false => stays(&why),
                true => format!("your module {name} was removed, but a power cut may bring it back ({why})"),
            })?;
        }
        let row = rows.get_mut(&module).expect("the version is in it");
        row.versions.remove(&number);
        row.removed.insert(number, digest.to_owned());
        self.list_moved(&survey.list, &archive, &rows, hook)
            .map_err(|why| format!("your module {name} was removed, but {why}"))
    }

    /// The archive's own name, for a change that does not make it.
    fn known(&self) -> Result<String, String> {
        match self.mine()? {
            Name::Known(archive) => Ok(archive),
            Name::Lost(what) => Err(format!("{MODULES}/{IDENTITY} is {what}")),
        }
    }

    /// Brings the version `number` of `module` back that a removal took away, with the file `digest`. It has its number and
    /// its text as before.
    pub fn restore(&self, module: &str, number: u32, digest: &str) -> Result<(), String> {
        self.restore_with_hook((module, number, digest), &mut |_| Ok(()))
    }

    /// As [`Archive::restore`], invoking `hook` before each [`KeepStep`].
    pub fn restore_with_hook(
        &self,
        (module, number, digest): (&str, u32, &str),
        hook: &mut dyn FnMut(KeepStep) -> io::Result<()>,
    ) -> Result<(), String> {
        let name = versioned(module, number);
        let refused = |why: &str| format!("your module {name} was not brought back: {why}");
        let failed = |error: io::Error| refused(&error.kind().to_string());
        hook(KeepStep::Lock).map_err(failed)?;
        let _guard = self.lock().map_err(|why| refused(&why))?;
        let survey = self.survey(false)?;
        let version = survey.library.get(module).and_then(|versions| versions.get(&number));
        let removed = match version.filter(|version| version.digest == digest) {
            None => return Err(format!("there is no {name} with this digest; look at the list again")),
            Some(Version { removed: None, .. }) => return Err(format!("your module {name} is there already")),
            Some(Version { removed: Some(removed), .. }) => removed,
        };
        removed.why.as_ref().map_or(Ok(()), |why| Err(refused(why)))?;
        if survey.copied(module) {
            return Err(refused(OF_A_COPY));
        }
        let archive = self.known().map_err(|why| refused(&why))?;
        let mut rows = Self::merged(&survey).map_err(|why| refused(&why))?;
        let made = self.removed_version(module, number, digest).map_err(|why| refused(&why))?;
        self.room_for(&made_bytes(&archive, number, &made)).map_err(|why| refused(&why))?;
        let (file, folder, modules) = (file_name(digest), self.folder.join(REMOVED_PLACE), self.modules());
        hook(KeepStep::Move).and_then(|()| fs::rename(folder.join(&file), modules.join(&file))).map_err(failed)?;
        // It is there from here on.
        let back = |why: String| format!("your module {name} is back, but {why}");
        self.sync_both([&modules, &folder], hook)
            .map_err(|error| back(format!("a power cut may take it away again ({})", error.kind())))?;
        let row = rows.get_mut(module).expect("the version is in it");
        row.removed.remove(&number);
        row.versions.insert(number, digest.to_owned());
        self.list_moved(&survey.list, &archive, &rows, hook).map_err(back)
    }

    /// Gives `put` what the archive of a practice copy is made of, each file by its name under the overlay's folder and byte
    /// for byte: the archive's own name, every whole module, the library with its removed versions, and the consents. Those for
    /// the texts of `ended` ended already, though the disk may not say so yet, each with whether its file `changed`: in the
    /// copy they have ended. It takes no lock: of a file that is moved or written meanwhile the copy has the state before, the
    /// one after, or none.
    pub fn copied<E>(
        &self,
        ended: &BTreeMap<String, bool>,
        put: &mut dyn FnMut(&str, &[u8]) -> Result<(), E>,
    ) -> Result<Copied, E> {
        let (mut modules, mut consents) = (Part::default(), Part::default());
        // Where this is not known, no file is one of this archive, and each says why it stays.
        let id = match self.mine() {
            Ok(Name::Known(id)) => id,
            _ => String::new(),
        };
        let mut named = false;
        let mut put = |name: &str, bytes: &[u8]| {
            if !std::mem::replace(&mut named, true) {
                put(&format!("{MODULES}/{IDENTITY}"), &identity_bytes(&id))?;
            }
            put(&format!("{MODULES}/{name}"), bytes)
        };
        // Before the files: a version that is saved meanwhile is then one that the list does not have yet.
        let list = self.rows();
        let listed = |place: &str, there: io::Result<Vec<String>>, stay: &mut Vec<(String, String)>| {
            let mut there = there.unwrap_or_else(|error| {
                stay.push((place.to_owned(), format!("it cannot be listed ({})", error.kind())));
                Vec::new()
            });
            there.sort_unstable();
            there
        };
        let digests = files(&self.modules())
            .map(|there| there.iter().filter_map(|(name, _)| module_of(name).map(str::to_owned)).collect());
        for digest in listed(MODULES, digests, &mut modules.stay) {
            match self.look(&digest) {
                Look::Whole(_, own, parent) => {
                    put(&file_name(&digest), &bytes(&id, &own, parent.as_deref()))?;
                    modules.count += 1;
                }
                Look::Made(_, number, made) => {
                    put(&file_name(&digest), &made_bytes(&id, number, &made))?;
                    modules.count += 1;
                }
                Look::Damaged(why) | Look::Bad(why) => modules.stay.push((digest, why)),
                Look::Missing => {}
            }
        }
        let digests = self.removed_files().map(|there| there.into_iter().collect());
        for digest in listed(REMOVED_PLACE, digests, &mut modules.stay) {
            match self.look_in(REMOVED_PLACE, &digest) {
                Look::Made(_, number, made) => {
                    put(&format!("{REMOVED}/{}", file_name(&digest)), &made_bytes(&id, number, &made))?;
                }
                Look::Damaged(why) | Look::Bad(why) => modules.stay.push((digest, why)),
                // A copy is no version, whoever put it there.
                Look::Whole(..) | Look::Missing => {}
            }
        }
        match list {
            List::Known(rows) if !id.is_empty() => put(LIBRARY, &library_bytes(&id, &rows))?,
            List::Known(_) | List::Lost(MISSING) => {}
            List::Lost(what) => modules.stay.push((LIBRARY.to_owned(), format!("{MODULES}/{LIBRARY} is {what}"))),
            List::Bad(why) => modules.stay.push((LIBRARY.to_owned(), why)),
        }
        let all = self.consents().unwrap_or_else(|why| {
            consents.stay.push((CONSENTS.to_owned(), why));
            Consents::new()
        });
        for (digest, consent) in all {
            match consent {
                Ok(consent) => {
                    let (name, bytes) = consent.file(&id, ended.get(&digest).copied());
                    put(&name, &bytes)?;
                    consents.count += 1;
                }
                Err(why) => consents.stay.push((digest, why)),
            }
        }
        Ok(Copied { modules, consents })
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

    /// Makes the folder ready for a write under the overlay's lock.
    fn begin(&self, hook: &mut dyn FnMut(KeepStep) -> io::Result<()>) -> Result<FolderLock, String> {
        let modules = self.modules();
        let failed = |error: io::Error| error.kind().to_string();
        hook(KeepStep::MakeFolder).and_then(|()| fs::create_dir_all(&modules)).map_err(failed)?;
        hook(KeepStep::Lock).map_err(failed)?;
        let guard = self.lock()?;
        hook(KeepStep::SyncFolder).and_then(|()| sync_directory(&self.folder)).map_err(failed)?;
        // Only a holder of the lock writes here, so a temporary file is one that a stop left.
        for (name, _) in files(&modules).map_err(failed)?.iter().filter(|(name, _)| is_left(name)) {
            fs::remove_file(modules.join(name)).map_err(failed)?;
        }
        Ok(guard)
    }

    /// Whether the archive has room for one more file, `file`.
    fn room_for(&self, file: &[u8]) -> Result<(), String> {
        let held = files(&self.modules()).map_err(|error| error.kind().to_string())?;
        let counted = held.iter().filter(|(name, _)| ![IDENTITY, LIBRARY, REMOVED, CONSENTS].contains(&&**name));
        let (count, size) = counted.fold((0, file.len() as u64), |(count, size), (_, one)| (count + 1, size + one));
        if file.len() as u64 > MAX_BYTES || count >= MAX_FILES || size > MAX_ARCHIVE_BYTES {
            return Err(format!(
                "the archive holds up to {MAX_FILES} files, {} MB in all and 1 MB in one, and has no room for it; \
                 remove a module that nothing needs or a file that was set aside",
                MAX_ARCHIVE_BYTES >> 20
            ));
        }
        Ok(())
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
        if !line.iter().all(of_the_form) {
            return Err(refused("its name or its record has not the form of the archive"));
        }
        let _guard = self.begin(hook).map_err(|why| refused(&why))?;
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
                if self.survey(false)?.library.contains_key(&own.module) {
                    let why =
                        format!("your library has a module {} of its own; give the copy another name", own.module);
                    return Err(refused(&why));
                }
                self.room_for(&file).map_err(|why| refused(&why))?;
                if matches!(look, Look::Damaged(_)) {
                    self.set_aside(&file_name(&digest), &digest, told, hook).map_err(|why| refused(&why))?;
                }
                self.put(&file_name(&digest), &file, hook).map_err(failed)?;
            }
            saved = Some(digest);
        }
        // Also when all was there: an earlier try may have stopped just before this.
        hook(KeepStep::SyncModules).and_then(|()| sync_directory(&self.modules())).map_err(|error| {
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
    ///
    /// A version of the library goes unless another version uses it, which the refusal names. Its file is only moved, to
    /// [`REMOVED`]: a saved run or a script that is not open may name it, which nobody can say here, so `recorded` is not
    /// asked either, and [`Archive::restore`] brings it back. A file that says to be a version and that the library does not have, or what is
    /// left of a damaged one, is moved there too, since it may be the only one with its text.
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
        if !is_set_aside(name) && self.survey(false)?.slot(name).is_some() {
            return self.remove_version(name, hook);
        }
        let (file, called) = match is_set_aside(name) {
            true => (name.to_owned(), format!("the file {MODULES}/{name}")),
            false => match self.look(name) {
                Look::Whole(_, own, _) => (file_name(name), format!("your module {}", own.module)),
                Look::Made(..) => (file_name(name), format!("the file {MODULES}/{}", file_name(name))),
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
            // It says to be a version, or what is left of it does, and may be the only file with its text.
            false if matches!(self.file(name), Look::Made(..)) || self.form_of_damaged(name) == Some(SAVED_VERSION) => {
                return self.move_away(name, hook).map_err(|(moved, why)| match moved {
                    false => format!("{called} stays: {why}"),
                    true => format!("{called} was removed, but a power cut may bring it back ({why})"),
                });
            }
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

/// The seconds since 1970 by the clock of the computer.
fn seconds() -> i64 {
    let now = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).unwrap_or_default().as_secs();
    i64::try_from(now).unwrap_or(i64::MAX)
}

/// Whether `name` is a temporary file that a stop left, when the caller holds the lock.
fn is_left(name: &str) -> bool {
    name.starts_with("overlay.own-") && name.ends_with(".tmp")
}

/// A name that no other archive has. It is no secret.
fn fresh() -> String {
    let chance = [(); 4].map(|()| RandomState::new().build_hasher().finish());
    sha256_hex(format!("{chance:?} {:?} {}", SystemTime::now(), std::process::id()).as_bytes())
}

/// Whether the name and the record of `own` can be read back from a file.
fn of_the_form(own: &Own) -> bool {
    let words = !own.module.trim().is_empty() && !own.module.chars().any(char::is_control);
    words
        && own.module.chars().count() <= MAX_TEXT
        && own.record.find('\n').is_some_and(|at| at + 1 == own.record.len())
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
