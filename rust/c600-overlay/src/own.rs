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
//!   synced under another name and renamed once. A stop leaves whole files that nothing names. [`Store::commit`] publishes
//!   no new entry whose line it cannot read under the same lock.
//! - **The entry** is one of the overlay's, with its preview, its confirmed write and its undo. It holds only while the
//!   program finds the module fit ([`Archive::found`], [`crate::Laid::tools`]), which the host asks at every start.
//! - **Nothing goes by itself.** The bound is [`MAX_FILES`] files and [`MAX_ARCHIVE_BYTES`]; at it, a new module is refused
//!   and all others stay. [`Archive::remove`] takes one away that the solver names and that nothing needs.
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
use std::time::SystemTime;

use c600_digest::sha256_hex;
use c600_kernel::json::{self, Value};
use c600_platform::sync_directory;

use crate::file::{create_temp, read, set_aside_locked, write_and_sync, FolderLock, FILE, MAX_BYTES, VERSIONS};
use crate::form::{is_sha256_hex, Overlay, Product, Tool};
use crate::lay::lay;
use crate::read::MAX_TEXT;

/// The subfolder of the own modules.
pub const MODULES: &str = "modules";
/// The file in it that names the archive, so that a file of another one is known. It is written once.
pub const IDENTITY: &str = "archive.json";
/// The most files that the archive holds, and the most bytes.
pub const MAX_FILES: usize = 512;
pub const MAX_ARCHIVE_BYTES: u64 = 64 << 20;
/// The longest line: a module and those that it was copied from, without the shipped one at its end.
pub const MAX_LINE: usize = 32;
const FORMAT: &str = "magic600-own-module";
const ARCHIVE_FORMAT: &str = "magic600-own-modules";
const VERSION: i64 = 1;

/// An own module as the host gives it and gets it back. `record` is one line with its end, which this crate does not read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Own {
    pub module: String,
    pub record: String,
    pub text: String,
}

/// The steps of [`Archive::keep`], in order; the last three once for each file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeepStep {
    MakeFolder,
    Lock,
    SyncFolder,
    SetAside,
    WriteTemp,
    Publish,
    SyncModules,
}

/// A module that is kept.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Saved {
    /// What an entry names it by.
    pub digest: String,
    /// The new names of the damaged files that were in the way, which the solver is told of.
    pub aside: Vec<String>,
}

/// What the program found of each own module that an overlay names: fit for its place, or why not.
pub type Copies = Vec<(Tool, Result<(), String>)>;

/// The archive of one overlay's folder.
#[derive(Clone, Debug)]
pub struct Archive {
    pub(crate) folder: PathBuf,
}

/// What stands at the place of a module.
enum Look {
    Missing,
    /// The module, and the digest of the one that it was copied from.
    Whole(Own, Option<String>),
    /// Something else, and what is wrong with it.
    Bad(String),
}

fn file_name(digest: &str) -> String {
    format!("{digest}.txt")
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
    fn modules(&self) -> PathBuf {
        self.folder.join(MODULES)
    }

    /// The archive's own name; none before the first module is kept.
    fn identity(&self) -> Result<Option<String>, String> {
        let wrong = || format!("{MODULES}/{IDENTITY} is damaged, so nothing tells whose the modules in {MODULES} are");
        let Some(file) = read(&self.modules().join(IDENTITY)).map_err(|_| wrong())? else { return Ok(None) };
        let id = json::parse(&file).ok().and_then(|value| Some(value.get("id")?.as_str()?.to_owned()));
        id.filter(|id| is_sha256_hex(id) && identity_bytes(id) == file).map(Some).ok_or_else(wrong)
    }

    fn look(&self, digest: &str) -> Look {
        let bad = |why: &str| Look::Bad(format!("{MODULES}/{} {why}", file_name(digest)));
        if !is_sha256_hex(digest) {
            return Look::Bad("its digest is not a SHA-256 digest".to_owned());
        }
        // Neither the folder nor the file is a link to another place.
        let path = self.modules().join(file_name(digest));
        for (path, is) in
            [(self.modules(), fs::Metadata::is_dir as fn(&_) -> bool), (path.clone(), fs::Metadata::is_file)]
        {
            match fs::symlink_metadata(path) {
                Ok(meta) if is(&meta) => {}
                Ok(_) => return bad("is not a file of the archive"),
                Err(error) if error.kind() == ErrorKind::NotFound => return Look::Missing,
                Err(error) => return bad(&format!("cannot be read ({})", error.kind())),
            }
        }
        let file = match read(&path) {
            Ok(Some(file)) => file,
            Ok(None) => return Look::Missing,
            Err(fault) => return bad(&format!("cannot be read ({fault})")),
        };
        if sha256_hex(&file) != digest {
            return bad("is damaged: it does not match its digest");
        }
        let Some((archive, own, parent)) = parse(&file) else {
            return bad("has a form that this version of the program does not know");
        };
        match self.identity() {
            Err(why) => Look::Bad(why),
            Ok(Some(id)) if id == archive => Look::Whole(own, parent),
            Ok(Some(_)) => bad("comes from another folder"),
            Ok(None) => Look::Bad(format!("{MODULES}/{IDENTITY} is missing, so nothing tells whose the module is")),
        }
    }

    /// The module `module` that an entry names by `digest`, then each one that it was copied from, every file checked.
    pub fn line(&self, module: &str, digest: &str) -> Result<Vec<Own>, String> {
        let failed = |why: String| format!("your module {module} cannot be used: {why}");
        let mut line: Vec<Own> = Vec::new();
        let mut next = Some(digest.to_owned());
        while let Some(digest) = next {
            let (own, parent) = match self.look(&digest) {
                Look::Whole(own, parent) => (own, parent),
                Look::Missing => return Err(failed(format!("{MODULES}/{} is missing", file_name(&digest)))),
                Look::Bad(why) => return Err(failed(why)),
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

    /// Every module of the archive by its digest, or what is wrong with its file.
    pub fn list(&self) -> Result<Vec<(String, Result<Own, String>)>, String> {
        let mut digests: Vec<String> = files(&self.modules())
            .map_err(|error| format!("your modules cannot be listed: {}", error.kind()))?
            .iter()
            .filter_map(|(name, _)| Some(name.strip_suffix(".txt").filter(|stem| is_sha256_hex(stem))?.to_owned()))
            .collect();
        digests.sort();
        let one = |digest: String| match self.look(&digest) {
            Look::Whole(own, _) => Some((digest, Ok(own))),
            Look::Bad(why) => Some((digest, Err(why))),
            Look::Missing => None,
        };
        Ok(digests.into_iter().filter_map(one).collect())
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
        let name = &line.first().ok_or("there is no module to keep")?.module;
        let refused = |why: &str| format!("your module {name} was not kept: {why}; what you had stays as it is");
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
        let _guard = FolderLock::acquire(&self.folder).map_err(failed)?;
        hook(KeepStep::SyncFolder).and_then(|()| sync_directory(&self.folder)).map_err(failed)?;
        let there = files(&modules).map_err(failed)?;
        // Only a holder of the lock writes here, so a temporary file is one that a stop left.
        for (left, _) in there.iter().filter(|(name, _)| name.starts_with("overlay.own-") && name.ends_with(".tmp")) {
            fs::remove_file(modules.join(left)).map_err(failed)?;
        }
        let mut put = |name: &str, bytes: &[u8]| -> io::Result<()> {
            let mut temp = create_temp(&modules, "own")?;
            hook(KeepStep::WriteTemp)?;
            write_and_sync(&mut temp, bytes)?;
            hook(KeepStep::Publish)?;
            temp.persist_as(&modules.join(name))?;
            hook(KeepStep::SyncModules)?;
            sync_directory(&modules)
        };
        let archive = match self.identity().map_err(|why| refused(&why))? {
            Some(id) => id,
            None if there.iter().any(|(name, _)| name.ends_with(".txt")) => {
                return Err(refused(&format!(
                    "{MODULES}/{IDENTITY} is missing, so nothing tells whose the modules are"
                )));
            }
            None => {
                let id = fresh();
                put(IDENTITY, &identity_bytes(&id)).map_err(failed)?;
                id
            }
        };
        let (mut saved, mut aside) = (None, Vec::new());
        for own in line.iter().rev() {
            let file = bytes(&archive, own, saved.as_deref());
            let digest = sha256_hex(&file);
            let look = self.look(&digest);
            if !matches!(look, Look::Whole(..)) {
                let held = files(&modules).map_err(failed)?;
                let size = held.iter().map(|(_, size)| size).sum::<u64>() + file.len() as u64;
                if file.len() as u64 > MAX_BYTES || held.len() > MAX_FILES || size > MAX_ARCHIVE_BYTES {
                    return Err(refused(&format!(
                        "the archive holds up to {MAX_FILES} files, {} MB in all and 1 MB in one, and has no room for it; \
                         remove a module that nothing needs",
                        MAX_ARCHIVE_BYTES >> 20
                    )));
                }
                if matches!(look, Look::Bad(_)) {
                    let new = set_aside_locked(&modules, &file_name(&digest), &digest, &mut |_| Ok(()));
                    aside.push(new.ok_or_else(|| refused("a damaged file is in its place and cannot be renamed"))?);
                }
                put(&file_name(&digest), &file).map_err(failed)?;
            }
            saved = Some(digest);
        }
        Ok(Saved { digest: saved.expect("a line has a module"), aside })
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

    /// Takes the module `digest` out of the archive, by the solver's own act, when nothing needs it: no overlay in force,
    /// earlier or set aside, no other module, and none of `recorded`, the digests of modules or of texts that the saved
    /// recordings name. `None` says that the host cannot tell those. What cannot be read counts as a need.
    pub fn remove(&self, digest: &str, recorded: Option<&BTreeSet<String>>) -> Result<(), String> {
        let failed = |error: io::Error| format!("the module {digest} was not removed: {}", error.kind());
        let _guard = FolderLock::acquire(&self.folder).map_err(failed)?;
        let own = match self.look(digest) {
            Look::Whole(own, _) => own,
            Look::Missing => return Err(format!("there is no module {digest}")),
            Look::Bad(why) => return Err(format!("{why}; it stays, since nothing tells what needs it")),
        };
        let stays = |why: &str| Err(format!("your module {} stays: {why}", own.module));
        match recorded {
            None => return stays("it is not known whether a saved recording needs it"),
            Some(recorded) if recorded.contains(digest) || recorded.contains(&sha256_hex(own.text.as_bytes())) => {
                return stays("a saved recording needs it");
            }
            Some(_) => {}
        }
        // A digest that stands anywhere in one of these files is a need, whatever the rest of the file is.
        let named = |folder: &Path, of: &dyn Fn(&str) -> bool| -> io::Result<bool> {
            for (name, _) in files(folder)?.iter().filter(|(name, _)| of(name)) {
                if fs::read(folder.join(name))?.windows(digest.len()).any(|part| part == digest.as_bytes()) {
                    return Ok(true);
                }
            }
            Ok(false)
        };
        let any = |_: &str| true;
        let aside = |name: &str| name.starts_with("overlay.set-aside-");
        for (folder, of, why) in [
            (self.folder.clone(), &(|name: &str| name == FILE) as &dyn Fn(&str) -> bool, "your customisations name it"),
            (self.folder.join(VERSIONS), &any, "an earlier version of your customisations names it"),
            (self.folder.clone(), &aside, "customisations that were set aside name it"),
            (self.modules(), &any, "another of your modules was copied from it"),
        ] {
            match named(&folder, of) {
                Ok(false) => {}
                Ok(true) => return stays(why),
                Err(error) => return stays(&format!("a file that may name it cannot be read ({})", error.kind())),
            }
        }
        fs::remove_file(self.modules().join(file_name(digest))).map_err(failed)?;
        sync_directory(&self.modules()).map_err(failed)
    }
}

/// Checks that every own module that `next` names and `had` does not is whole on the disk; the caller holds the lock.
pub(crate) fn there(folder: &Path, had: &Overlay, next: &Overlay) -> Result<(), String> {
    let archive = Archive { folder: folder.to_owned() };
    for tool in next.tools.iter().filter(|tool| !had.tools.contains(tool)) {
        archive
            .line(&tool.module, &tool.digest)
            .map_err(|why| format!("{why}; your customisations stay as they are"))?;
    }
    Ok(())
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
