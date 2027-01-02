//! A new solve of the whole steps of a damaged one (`session.rescue`; KN5.23; K2 W12, draft).
//!
//! A journal with damage in it is refused by every opening, although each frame before the damage holds. On the solver's yes
//! those steps are put into a new solve, which is made as every new one is: beside its place, replayed there whole, and
//! published by one rename ([`Fresh`]). So a program that ends in the middle leaves no new solve or a whole one.
//!
//! - The damaged solve is read under its lock, which refuses one that a program holds open, and nothing in its folder is
//!   written or removed.
//! - The yes names the number of steps that stay. When the journal says another number, or there is no yes, the rescue is
//!   refused with the sentence that has both numbers ([`Whole::says`]), and nothing is made.
//! - The steps come byte for byte, with their objects, their notes, the documents of the solve, the texts that its last exit
//!   kept, the pictures of its notebooks and what says that it came from 0.4. What does not read of the documents is said. A
//!   text that does not read is told by the opening, as in every solve ([`crate::services`]).
//! - The locks are those of the last whole step. The sentence says when a later step changed them, or may have
//!   ([`c600_session::command_store::Locks`]).
//! - Copies of the solve that stand in its folder stay there.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::SystemTime;

use c600_command::code::{CONFIRMATION_REQUIRED, READ_ONLY_RECOVERY};
use c600_command::Profile;
use c600_digest::sha256_hex;
use c600_kernel::json::{self, Value};
use c600_session::code::DISK_FULL;
use c600_session::command_store::Whole;
use c600_session::{fresh, sessions_root, Fresh, HANDED};

use super::openings::Ground;
use super::{
    copied_objects, empty_inventory, fail, field, import, new_place, prepare, resolved, storage, store_error, text,
    workspace_of, writable_solve, At, Made, Recorded, Replayed, INVENTORY,
};
use crate::services::SAVES;
use crate::turns::checked_menu;
use crate::{research, Failure, ShellHost};

/// The row of a rescue. It is the host's alone: no layer is open that could take it.
pub(super) const ROW: &str = "session.rescue";

/// What a rescue was asked for.
pub(super) struct Rescue {
    from: PathBuf,
    place: PathBuf,
    menu: PathBuf,
    /// How many steps the solver agreed to go on with.
    agreed: Option<u64>,
}

/// A journal as it stood when somebody looked: its length, when it was written last, and when a file came into the folder of its
/// objects or went out of it. A step whose object is gone is not whole.
#[derive(Clone, PartialEq, Eq)]
pub(crate) struct Stamp {
    journal: PathBuf,
    length: u64,
    written: SystemTime,
    objects: Option<SystemTime>,
}

impl Stamp {
    pub(crate) fn of(folder: &Path) -> Option<Stamp> {
        let folder = fs::canonicalize(folder).ok()?;
        let journal = folder.join("journal");
        let about = fs::metadata(&journal).ok()?;
        let objects = fs::metadata(folder.join("objects")).and_then(|about| about.modified()).ok();
        Some(Stamp { length: about.len(), written: about.modified().ok()?, objects, journal })
    }
}

/// What stays of each solve whose journal this program read last, as [`super::worth`] tells it. It says what a question may
/// promise and decides nothing: the rescue reads the journal itself and refuses another number.
static SEEN: Mutex<BTreeMap<PathBuf, (Stamp, Value)>> = Mutex::new(BTreeMap::new());

/// Keeps what a reading found of a journal, which stood as `stamp` says before it was read: an opening, a rescue, or the list
/// of the solves. A window asks for it on the frame's thread, where a journal that is as it was is not read again.
pub(crate) fn looked(stamp: Option<Stamp>, whole: Option<&Whole>) {
    keep(stamp, super::worth(whole));
}

/// The same with what a window is told of it.
pub(super) fn keep(stamp: Option<Stamp>, told: Value) {
    if let Some(stamp) = stamp {
        SEEN.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).insert(stamp.journal.clone(), (stamp, told));
    }
}

/// The same for the journal that stands as `stamp` says, if it is that one.
pub(super) fn told_before(stamp: &Stamp) -> Option<Value> {
    let seen = SEEN.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    seen.get(&stamp.journal).filter(|(of, _)| of == stamp).map(|(_, told)| told.clone())
}

/// `whole` for a window.
pub(crate) fn told(whole: &Whole) -> Value {
    json::object([
        ("steps", Value::Int(whole.steps as i64)),
        ("lost", Value::Int(whole.lost as i64)),
        ("least", Value::Bool(whole.least)),
        ("says", text(&whole.says())),
    ])
}

impl Rescue {
    /// The new solve goes to `session`, or beside the user's other solves under the name of the old one.
    pub(super) fn of(shell: &ShellHost, args: &Value, menu: PathBuf) -> Result<Rescue, Failure> {
        let from =
            PathBuf::from(field(args, "from").ok_or_else(|| fail("the folder of the damaged solve is required"))?);
        let place = match (field(args, "session"), args.get("session")) {
            (Some(place), _) => PathBuf::from(place),
            (None, None) => free_place(&from)?,
            _ => return Err(fail("a new session folder is required")),
        };
        let yes = args.get("confirm") == Some(&Value::Bool(true));
        let steps = args.get("steps").and_then(Value::as_i64).and_then(|steps| u64::try_from(steps).ok());
        Ok(Rescue { from, place: new_place(shell, &place)?, menu, agreed: steps.filter(|_| yes) })
    }

    /// Makes the new solve beside its place and replays it there.
    pub(super) fn replay(&self, ground: &mut Ground) -> Result<Replayed, Failure> {
        let from = resolved(&self.from)?;
        writable_solve(&from)?;
        if self.place.starts_with(&from) {
            return Err(fail("choose a separate session folder"));
        }
        // What this finds is what the window asks about next, where the number is another one by now.
        let stamp = Stamp::of(&from);
        // The lock is held until the new solve is whole.
        let disk = research::existing(&from).map_err(store_error)?;
        let read = disk.read_once(true).map_err(store_error)?;
        if read.genesis().profile != Profile::Solving {
            return Err(fail("the session profile is not solving"));
        }
        // Without the code, which would say of this rescue that its outcome is unknown.
        if let Some(why) = read.damaged().filter(|_| read.newer()) {
            return Err(fail(&why.detail));
        }
        let whole = read.whole().map_err(store_error)?;
        looked(stamp, whole.as_ref());
        let whole = whole.ok_or_else(|| fail("the solve is whole: open it as it is"))?;
        if !whole.worth() {
            return Err(fail("no step of the solve is whole but what made it: nothing can be rescued"));
        }
        if self.agreed != Some(whole.steps) {
            return Err(fail(format!("{CONFIRMATION_REQUIRED}: {}", whole.says())));
        }
        let recorded = Recorded::of(&read);
        let fresh = Fresh::start(&self.place, research::SOLVE).map_err(storage)?;
        let mut made = || {
            copied_objects(&from, &fresh, "objects")?;
            read.rescue(&fresh).map_err(store_error)?;
            let documents = self.documents(ground, &from, &recorded, &fresh)?;
            texts(&from, &fresh)?;
            let ready = prepare(ground, &fresh.path(), &self.menu, fresh.view(""), false)?;
            let position = ready.turns.position();
            if position.order != whole.steps || position.revision.digest != recorded.end {
                return Err(fail("the new solve does not end at the last whole step"));
            }
            Ok((ready, documents))
        };
        let (ready, documents) = match made() {
            Ok(made) => made,
            // A copy that does not read back is a write that failed. The code of a damaged solve would say of this one, which
            // was not made, that its outcome is unknown.
            Err((code, why)) => return Err((code, fresh.fail(why.replace(READ_ONLY_RECOVERY, DISK_FULL)))),
        };
        let mut told = told(&whole);
        if let (Value::Object(fields), false) = (&mut told, documents) {
            let says = format!("{} The list of its open documents does not read, and is empty now.", whole.says());
            fields.insert("says".into(), text(&says));
        }
        if let Value::Object(fields) = &mut told {
            fields.insert("from".into(), text(&from.to_string_lossy()));
        }
        let made = Made {
            unfinished: fresh.beside().to_vec(),
            at: At::Beside(fresh),
            folder: self.place.clone(),
            session: recorded.session,
            opens: true,
            digest: recorded.end,
            start: None,
            receipt: None,
            things: None,
            rescued: Some(told),
            held: Some(std::mem::take(&mut ground.held)),
        };
        Ok(Replayed { ready, made: Some(made), back: None })
    }

    /// Copies the inventory of the documents. One that is gone or damaged is made anew without any: whether it was whole.
    /// One of another model or twist menu is copied too, and refused by the replay as every opening refuses it.
    fn documents(&self, ground: &mut Ground, from: &Path, of: &Recorded, fresh: &Fresh) -> Result<bool, Failure> {
        let whole = |bytes: &Vec<u8>| {
            let stored = json::parse(bytes).ok()?;
            let digest = sha256_hex(stored.get("inventory")?.canonical().as_bytes());
            (stored.get("sha256")?.as_str()? == digest).then_some(())
        };
        let stored = fs::read(from.join(INVENTORY)).ok().filter(|bytes| whole(bytes).is_some());
        let there = stored.is_some();
        let bytes = match stored {
            Some(bytes) => bytes,
            None => {
                let exact = ground.exact()?;
                let menu = checked_menu(exact, &self.menu, &ground.gate()?).map_err(fail)?;
                let identity = ground.kernel.identity().model_id;
                let solve = (of.session.as_str(), identity.as_str());
                workspace_of(solve, (&menu.identity, &menu.order), empty_inventory())?.canonical().into_bytes()
            }
        };
        fresh.file(INVENTORY, &bytes).map_err(storage)?;
        Ok(there)
    }
}

/// Copies what decides nothing in the solve and is the solver's all the same: the import that it came from, the words that
/// runs handed out, and the texts that its last exit kept, with the pictures of its notebooks. What does not read here stays
/// in the old solve, and the opening tells of a text that is missing.
fn texts(from: &Path, fresh: &Fresh) -> Result<(), Failure> {
    for file in [HANDED, import::POINTER] {
        if let Ok(bytes) = fs::read(from.join(file)) {
            fresh.file(file, &bytes).map_err(storage)?;
        }
    }
    files(from, fresh, SAVES)
}

/// Copies the files of `folder` and of the folders in it, and follows no link.
fn files(from: &Path, fresh: &Fresh, folder: &str) -> Result<(), Failure> {
    let there = from.join(folder);
    if !there.symlink_metadata().is_ok_and(|about| about.is_dir()) {
        return Ok(());
    }
    fresh.folder(folder).map_err(storage)?;
    for entry in fs::read_dir(there).map_err(storage)?.flatten() {
        let name = entry.file_name();
        // A name with a dot in front is of a write that did not end.
        let Some(name) = name.to_str().filter(|name| !name.starts_with('.')) else { continue };
        let name = format!("{folder}/{name}");
        match entry.file_type() {
            Ok(kind) if kind.is_dir() => files(from, fresh, &name)?,
            Ok(kind) if kind.is_file() => {
                if let Ok(bytes) = fs::read(entry.path()) {
                    fresh.file(&name, &bytes).map_err(storage)?;
                }
            }
            _ => {}
        }
    }
    Ok(())
}

/// The first free name for the solve that is rescued out of `from`: where the list of the solves looks.
fn free_place(from: &Path) -> Result<PathBuf, Failure> {
    let name = from.file_name().ok_or_else(|| fail("no session folder name"))?.to_string_lossy();
    let root = sessions_root().map_err(storage)?;
    fs::create_dir_all(&root).map_err(storage)?;
    for number in 1u64.. {
        let more = if number == 1 { String::new() } else { format!("-{number}") };
        let place = root.join(format!("{name}-rescued{more}"));
        if !fresh::there(&place).map_err(storage)? {
            return Ok(place);
        }
    }
    unreachable!()
}
