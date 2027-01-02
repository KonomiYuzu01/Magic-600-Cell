//! Where the open documents' files are on this machine, kept over a restart of the program (K2 P4-30).
//!
//! `saves/places.json` has the whole path of each document's file, so that the next opening of the session opens its folder
//! again. The paths stand there alone: the texts, the logs and the backups know a file by its name only, and a backup takes
//! no file of `saves` but the texts. A path is a hint and no evidence. It is followed only for a text that came back under
//! its id and with its file's name, and what the file holds says how it stands to that text ([`attach`]). So a file of
//! places that does not read, or that is older or newer than the texts beside it, costs a document its file and never its
//! text.
//!
//! What must never happen is that a text comes back with the file of another one, or with the one before or after its own: the
//! next save would write over that file. The two files cannot be written in one step, either of them can fail alone, and an
//! older selection can come back. So nothing here rests on an order: an id among the saved texts belongs to one file
//! ([`Owners`]). A document that goes to another file, and another document of the same name, have another id, and a text
//! finds its own file's place under its id or none. What is written for an id of the texts that are selected still stays
//! until others are ([`keep`]).
//!
//! The names of the folders stand there too, with those of the documents' files among them. The box of the solve names its
//! files so (ADR-D01.79), the closed ones as well, and a name must mean the same file at the next sitting. So a new folder is
//! added as soon as a document has a file in it ([`remember`]), before the record of the box is written. Nothing opens such
//! a folder at the opening of the session; it is opened when a file of it is asked for ([`Folders`]).
//!
//! A file that has another text than its document read or saved there keeps it, and the document keeps its own: no save
//! writes over the file ([`changed`]) until the solver was shown its text ([`look`]) and chose between the two ([`choose`]).
//! The choice writes no file and nothing that the session keeps. It stands where every text's does, in the digest that the
//! document last read or saved, and so it needs no field of its own: a stop before the next selection of the texts leaves
//! both as they were, and one after it leaves the choice, for the file that was shown and for no later one.
use super::backup::stale;
use super::*;
use crate::command_store::io as storage;
use std::hash::{BuildHasher, RandomState};
use std::sync::atomic::{AtomicBool, Ordering};

pub(super) const PLACES: &str = "places.json";
/// More than any session has documents for.
const MOST: u64 = 1 << 20;
/// What the folders may take of it. The open ones are the first in it.
const FOLDERS: usize = 1 << 18;

/// Its folder does not open.
pub(super) const FOLDER: &str = "folder";
/// Its folder is open, and its file does not read there.
const FILE: &str = "file";
/// Its file has bytes that this document neither read nor wrote.
pub(super) const CHANGED: &str = "changed";
/// Another document, a save or an export has its file.
const HELD: &str = "held";
/// It had a file once, and nothing here says where.
pub(super) const UNKNOWN: &str = "unknown";

/// What the file of places says.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Kept {
    /// The whole path of each document's file, by the id that the document has among the saved texts.
    documents: BTreeMap<String, String>,
    /// The name of that file among the session's files.
    names: BTreeMap<String, String>,
    /// The whole paths of the folders, by the names that files' names begin with.
    folders: BTreeMap<String, String>,
}

impl Kept {
    /// What `root` holds; a part of it that says nothing is empty. `None` when the file is there and does not read now.
    fn read(root: &Root) -> Option<Kept> {
        let bytes = || -> io::Result<Vec<u8>> {
            let mut bytes = Vec::new();
            let file = place::open(&root.file(PLACES)?, crate::fresh::one_name)?;
            file.take(MOST).read_to_end(&mut bytes)?;
            Ok(bytes)
        };
        let gone = |error: io::Error| error.kind() == io::ErrorKind::NotFound;
        let read = match bytes() {
            Ok(bytes) => json::parse(&bytes).unwrap_or(Value::Null),
            // Nothing is there, or what is no file and never leads anywhere.
            Err(_) if root.file(PLACES).and_then(std::fs::symlink_metadata).map_or_else(gone, |at| !at.is_file()) => {
                Value::Null
            }
            Err(_) => return None,
        };
        let texts = |name: &str| match read.get(name) {
            Some(Value::Object(all)) => {
                all.iter().filter_map(|(name, path)| Some((name.clone(), path.as_str()?.to_owned()))).collect()
            }
            _ => BTreeMap::new(),
        };
        Some(Kept { documents: texts("documents"), names: texts("names"), folders: texts("folders") })
    }

    /// Whether it says where each file of `now` is.
    fn has(&self, now: &Kept) -> bool {
        let mut all = now.documents.iter();
        all.all(|(id, path)| self.documents.get(id) == Some(path))
    }

    fn bytes(&self) -> Vec<u8> {
        let texts = |all: &BTreeMap<String, String>| {
            Value::Object(all.iter().map(|(name, path)| (name.clone(), text(path))).collect())
        };
        let (documents, names, folders) = (texts(&self.documents), texts(&self.names), texts(&self.folders));
        let kept = [("documents", documents), ("folders", folders), ("names", names), ("version", Value::Int(1))];
        json::object(kept).canonical().into_bytes()
    }
}

/// Has the file of places in `root` say what `now` makes of what it says, and the store know it. This is the one way to change
/// that file: the thread of a command and the keeper's wait for each other here, so nothing comes between the look at the file,
/// the one at the store and the writing.
fn write(
    held: &mut impl Held,
    root: &Root,
    now: impl Fn(&DocumentStore, Option<Kept>) -> Result<Kept, Error>,
) -> Result<(), Error> {
    let (places, turn) = held.with(|s| Ok((s.places.clone(), s.placing.clone())))?;
    let _turn = turn.lock().unwrap_or_else(PoisonError::into_inner);
    // Another program can have it all the same.
    let place = match places.acquire(&FsFiles::of(root.clone()), PLACES).and_then(|place| place.ok_or_else(stale)) {
        Ok(place) => place,
        // Nothing is to be written where it says all of it already.
        Err(error) => {
            let said = |s: &mut DocumentStore| Ok(s.placed.is_some() && s.placed == now(s, s.placed.clone()).ok());
            return if held.with(said)? { Ok(()) } else { Err(error) };
        }
    };
    let old = Kept::read(root);
    place::durable_step("places_read", &root.path);
    let kept = held.with(|s| now(s, old.clone()))?;
    // Where nobody knew what stands there, a writing before this one may not have been synced.
    let known = held.with(|s| Ok(s.placed.is_some()))?;
    let written = match old.as_ref() == Some(&kept) {
        true if known => Ok(()),
        true => root.sync().map_err(storage),
        false => root
            .whole(&place, &kept.bytes(), |new, path| std::fs::rename(new, path).and_then(|()| root.sync()))
            .map_err(storage),
    };
    // After an error the older one stands, or nobody knows which of the two.
    let stands = if written.is_ok() { Some(kept) } else { Kept::read(root).filter(|now| Some(now) == old.as_ref()) };
    held.with(|s| Ok(s.placed = stands))?;
    written
}

impl DocumentStore {
    /// The places as they are now.
    fn kept(&self) -> Kept {
        let mut kept = Kept { folders: self.named_folders(), ..Kept::default() };
        for (id, _, doc) in self.keyed() {
            let Some(path) = self.path(doc) else { continue };
            let name = doc.named().filter(|name| !self.owners.borrow().lost.contains(*name));
            kept.names.extend(name.map(|name| (id.clone(), name.to_owned())));
            kept.documents.insert(id, path);
        }
        kept
    }

    fn named_folders(&self) -> BTreeMap<String, String> {
        let mut room = FOLDERS;
        let mut fits = |(name, path): &(String, String)| {
            // Each character takes at most six bytes in the file.
            let size = 6 * (name.len() + path.len()) + 8;
            room = room.saturating_sub(size);
            room > 0
        };
        self.files.folders().into_iter().take_while(|folder| fits(folder)).collect()
    }
}

/// Whose the ids of the saved texts are: each is of one file, from when it is first used or read and for as long as the store
/// lives, and so are those in the folder when it was opened.
#[derive(Default)]
pub(super) struct Owners {
    /// The whole path of each id's file, or `None` where nobody knows one of a text that had a file.
    files: BTreeMap<String, Option<String>>,
    /// Whether the folder was looked at, and what makes ids new where its places did not read and can have any.
    read: bool,
    salt: Option<String>,
    /// The names of files in the log whose places nobody knows. They are written with no place while that log can come back:
    /// another folder can have got the name of theirs by now.
    lost: BTreeSet<String>,
}

impl Owners {
    /// Takes over the ids of `placed`, what the folder says, or `None` where it does not read.
    fn read(&mut self, placed: Option<&Kept>) {
        if !std::mem::replace(&mut self.read, true) {
            // Nothing was written before the folder was looked at.
            self.files.clear();
            self.salt = placed.is_none().then(|| format!("-{:016x}", RandomState::new().hash_one(())));
        }
        for (id, path) in placed.iter().flat_map(|placed| &placed.documents) {
            self.files.entry(id.clone()).or_insert_with(|| Some(path.clone()));
        }
    }

    /// Whether the folder was looked at.
    pub(super) fn is_read(&self) -> bool {
        self.read
    }

    /// The id of a text, none of `taken`: `base`, or one made from it where that is of another file. `named` says that the text
    /// has or had a file, and `path` where that is, if anybody knows. A text that never had one gets no file by its id.
    pub(super) fn id(&mut self, base: &str, named: bool, path: Option<String>, taken: &BTreeSet<String>) -> String {
        let free = |id: &String| id != SESSION_DOCUMENT && !taken.contains(id);
        if path.is_some() {
            let mut known = self.files.iter().filter(|(id, of)| **of == path && free(id));
            let first = known.clone().find(|(id, _)| *id == base).or_else(|| known.next());
            if let Some((id, _)) = first {
                return id.clone();
            }
        }
        let base = match &self.salt {
            // What does not read can have a place for it, also where a text that came back has the id.
            Some(salt) if named && self.files.get(base) != Some(&path) => format!("{base}{salt}"),
            _ => base.to_owned(),
        };
        let numbered = (taken.len() + 1..).map(|n| format!("{base}-{n}"));
        let own = |id: &String| free(id) && (!named || self.files.get(id).is_none_or(|of| *of == path));
        let id = std::iter::once(base.clone()).chain(numbered).find(own).unwrap_or_default();
        if named {
            self.files.insert(id.clone(), path);
        }
        id
    }
}

impl DocumentStore {
    /// The whole path of the document's file, or of the one that it had.
    pub(super) fn path(&self, doc: &Doc) -> Option<String> {
        match &doc.file {
            Some(file) => self.files.whole_path(&file.name),
            None => doc.link.clone(),
        }
    }
}

/// How the texts that come back find their places in the folder.
pub(super) enum Beside<'a> {
    /// They are the selected ones: by their ids.
    Selected,
    /// They are those of the session's own log, which no selection has: by the names that their files have there among the
    /// session's files, since a name means the same file at each sitting.
    Log(&'a BTreeMap<String, String>),
    /// They are older ones, whose ids can be of others by now.
    Nobody,
}

/// Where the text with the id `id` and a file of this `name` has its file, as the folder says: the whole path, the name among
/// the session's files, and why the document has none yet. Where nothing there is for it, its id is of a file that nobody
/// knows, and never of another one.
#[allow(clippy::type_complexity)]
pub(super) fn beside(
    s: &DocumentStore,
    id: &str,
    name: Option<&str>,
    beside: &Beside<'_>,
) -> (Option<String>, Option<String>, Option<&'static str>) {
    let placed = s.placed.as_ref().filter(|_| name.is_some());
    let at = placed.and_then(|placed| match beside {
        Beside::Selected => Some(id),
        Beside::Log(names) => {
            let of = names.get(id)?;
            placed.names.iter().find(|(_, name)| *name == of).map(|(at, _)| at.as_str())
        }
        Beside::Nobody => None,
    });
    let path = at.and_then(|at| placed?.documents.get(at));
    let path = path.filter(|path| Path::new(path).file_name().and_then(|leaf| leaf.to_str()) == name).cloned();
    if path.is_none() && name.is_some() {
        let owners = &mut *s.owners.borrow_mut();
        if let Beside::Log(names) = beside {
            owners.lost.extend(names.get(id).cloned());
        }
        // A place that does not read can only be for a text that is selected: the ids of the others say nothing of it.
        if s.placed.is_some() || matches!(beside, Beside::Selected) {
            owners.files.entry(id.to_owned()).or_default();
        }
    }
    let was = path.as_ref().and_then(|_| placed?.names.get(at?).cloned());
    let note = path.is_some().then_some(FOLDER);
    (path, was, note)
}

/// Writes the places of the open documents in `root`, the session's `saves`. What stands there for the texts that are
/// selected stays too, until the next ones are.
pub(super) fn keep(held: &mut impl Held, root: &Root) -> Result<(), Error> {
    write(held, root, |s, old| {
        let mut kept = s.kept();
        let Some(old) = old else { return Ok(kept) };
        for id in s.drafts.selected_tabs.iter().flat_map(|(_, tabs)| tabs).map(|tab| &tab.id) {
            if let Some(path) = old.documents.get(id).filter(|_| !kept.documents.contains_key(id)) {
                kept.documents.insert(id.clone(), path.clone());
                kept.names.extend(old.names.get(id).map(|name| (id.clone(), name.clone())));
            }
        }
        Ok(kept)
    })
}

/// Whether the places of the open documents are written down.
pub(super) fn stand(s: &DocumentStore) -> bool {
    s.private.is_none() || s.placed.as_ref().is_some_and(|placed| placed.has(&s.kept()))
}

/// Writes the places where the texts that are selected are the open ones still, and only a file of theirs is another.
pub(super) fn keep_alone(held: &mut impl Held) -> Result<(), Error> {
    let Some(folder) = held.with(|s| Ok(s.private.clone()))? else { return Ok(()) };
    match FsFiles::inside(&folder, "saves").and_then(|saves| saves.root(false)).map_err(storage)? {
        Some(root) => keep(held, &root),
        None => Ok(()),
    }
}

/// Keeps the name of the folder that `file` is in, when it is new. The places of the documents stay as they are, since they
/// are of the texts that are selected now. A name that cannot be kept holds nothing back.
pub(super) fn remember(held: &mut impl Held, file: &str) {
    let folder = file.split_once('/').map_or(file, |(folder, _)| folder);
    let new = |s: &mut DocumentStore| {
        let kept = s.placed.as_ref().and_then(|placed| placed.folders.get(folder));
        Ok(s.private.clone().filter(|_| s.named_folders().get(folder) != kept))
    };
    let Ok(Some(private)) = held.with(new) else { return };
    let Ok(Some(root)) = FsFiles::inside(&private, "saves").and_then(|saves| saves.root(true)) else { return };
    let _ = write(held, &root, |s, old| {
        old.map(|old| Kept { folders: s.named_folders(), ..old }).ok_or_else(|| busy("the places do not read"))
    });
}

fn saves(folder: &Path) -> Option<Root> {
    FsFiles::inside(folder, "saves").and_then(|saves| saves.root(false)).ok().flatten()
}

/// Gives the folders of the earlier sittings their names again.
pub(super) fn know(held: &mut impl Held, folder: &Path) {
    let placed = match FsFiles::inside(folder, "saves").and_then(|saves| saves.root(false)) {
        Ok(Some(root)) => Kept::read(&root),
        Ok(None) => Some(Kept::default()),
        Err(_) => None,
    };
    let _ = held.with(|s| {
        placed.iter().for_each(|placed| s.files.know(&placed.folders));
        s.owners.borrow_mut().read(placed.as_ref());
        s.placed = placed;
        Ok(())
    });
}

/// Gives the texts that came back their files again, as far as their places are known ([`beside`]). Nothing here fails the
/// opening: a document whose file is not to be had says why, and keeps its place for the next time. When all is then as it is
/// kept, nothing is left to write down.
pub(super) fn follow(held: &mut impl Held, folder: &Path, stop: &AtomicBool) {
    if saves(folder).is_none() {
        return;
    }
    let Ok((written, linked)) = held.with(|s| {
        let written = (s.drafts.saved_inventory == s.inventory).then(|| s.active.clone());
        s.inventory += 1;
        let linked: Vec<_> =
            s.documents.iter().filter(|(_, doc)| doc.link.is_some()).map(|(id, _)| id.clone()).collect();
        Ok((written, linked))
    }) else {
        return;
    };
    for id in linked.iter().take_while(|_| !stop.load(Ordering::Acquire)) {
        let _ = again(held, id);
    }
    let Some(active) = written else { return };
    let _ = held.with(|s| {
        let texts =
            s.drafts.selected_tabs.as_ref().is_some_and(|(_, tabs)| s.snapshot().is_ok_and(|now| now.tabs == *tabs));
        let now = s.kept();
        let all = |placed: &Kept| {
            let named = now.names.iter().all(|(id, name)| placed.names.get(id) == Some(name));
            placed.has(&now) && named && placed.folders == now.folders
        };
        if texts && s.active == active && s.placed.as_ref().is_some_and(all) {
            s.drafts.saved_inventory = s.inventory;
        }
        Ok(())
    });
}

fn again(held: &mut impl Held, id: &str) -> Result<(), Error> {
    let (files, linked) = held.with(|s| {
        let linked = s.documents.get(id).and_then(|doc| Some((doc.number, doc.link.clone()?, doc.was.clone())));
        Ok((s.files.clone(), linked))
    })?;
    let Some((number, link, was)) = linked else { return Ok(()) };
    // The name that the file had, when that one leads to it still.
    let was = was.filter(|was| files.whole_path(was).as_ref() == Some(&link));
    let file = was.map_or_else(|| files.reopen(&link), Ok)?;
    let at = files.place(&file, false)?;
    let place = held.with(|s| {
        s.take(None, &file, at).inspect_err(|_| {
            let _ = s.current(id, number).map(|doc| doc.note = Some(HELD));
        })
    })?;
    attach(held, files.as_ref(), id, number, place)
}

/// Gives the opening `number` of `document` its file at `place`. The text stays what the session held, and it is saved
/// only when the file has it, or has what the document last read or saved there.
pub(super) fn attach(
    held: &mut impl Held,
    files: &dyn Files,
    document: &str,
    number: u64,
    place: Place,
) -> Result<(), Error> {
    let found = files.digest_at(&place.name, &place.at).ok();
    held.with(|store| {
        let doc = store.current(document, number)?;
        judge(doc, found);
        (doc.file, doc.link, doc.was, doc.detached) = (Some(place), None, None, None);
        store.inventory += 1;
        Ok(())
    })
}

/// Says of `doc` how its file stands to its text: the file has bytes with the digest `found`, or is not there.
fn judge(doc: &mut Doc, found: Option<String>) {
    doc.note = match &found {
        None => Some(FILE),
        Some(found) if doc.digest == *found || doc.saved.as_ref() == Some(found) => None,
        Some(_) => Some(CHANGED),
    };
    doc.sure = doc.note.is_none();
    if doc.sure {
        doc.saved = found;
    }
}

/// Which of the two texts a document goes on with, when its file has another one than its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Version {
    /// The document's own: the next save may write over the file while it has what was shown.
    Text,
    /// The file's: the document's own is given up.
    File,
}

/// The digest and the bytes of the file of the opening `number`, which is read now, or `None` without one. The document
/// says from here on how that file stands to it. One that is there and does not read is an error, and changes nothing.
pub(super) fn present(held: &mut impl Held, document: &str, number: u64) -> Result<Option<(String, Vec<u8>)>, Error> {
    let (files, place) = held.with(|s| Ok((s.files.clone(), s.current(document, number)?.file.clone())))?;
    let Some(place) = place else { return Ok(None) };
    let found = match files.read_at(&place.name, &place.at) {
        Ok(bytes) => Some((sha256_hex(&bytes), bytes)),
        Err(error) if files.exists(&place.name)? => return Err(error),
        Err(_) => None,
    };
    held.with(|s| {
        let doc = s.current(document, number)?;
        let was = (doc.note, doc.sure);
        let unconfirmed = !doc.sure
            && doc.note.is_none()
            && found.as_ref().is_some_and(|(sha256, _)| doc.saved.as_deref() == Some(sha256.as_str()));
        judge(doc, found.as_ref().map(|(sha256, _)| sha256.clone()));
        if unconfirmed {
            doc.sure = false;
        }
        let other = was != (doc.note, doc.sure);
        s.inventory += u64::from(other);
        Ok(())
    })?;
    Ok(found)
}

/// The document with its text and the one in its file now ([`SharedDocuments::on_disk`]).
pub(super) fn look(held: &mut impl Held, document: &str) -> Result<Value, Error> {
    let number = held.with(|s| s.opening(document))?;
    in_turn(held, number, |held| {
        let disk = present(held, document, number)?.map_or(Value::Null, |(sha256, bytes)| {
            let contents = std::str::from_utf8(&bytes).map_or(Value::Null, text);
            json::object([("contents", contents), ("sha256", text(&sha256))])
        });
        held.with(|s| Ok(filled(s.document(document)?, [("disk", disk)])))
    })
}

/// Whether the document's file has another text now ([`super::DocumentWorker::changed`]).
pub(super) fn other_text(held: &mut impl Held, document: &str) -> Result<bool, Error> {
    let Ok(number) = held.with(|s| s.opening(document)) else { return Ok(false) };
    in_turn(held, number, |held| {
        present(held, document, number)?;
        held.with(|s| Ok(s.current(document, number)?.note == Some(CHANGED)))
    })
}

/// Goes on with one of the two texts that were shown ([`SharedDocuments::choose`]).
pub(super) fn choose(held: &mut impl Held, mark: &Value, sha256: &str, version: Version) -> Result<(), Error> {
    let other =
        || Error::new(layer_code::REVISION_CHANGED, "the document or its file is another than the one that was shown");
    let document = mark.get("document").and_then(Value::as_str).ok_or_else(other)?;
    let number = held.with(|s| s.opening(document)).map_err(|_| other())?;
    in_turn(held, number, |held| {
        let found = present(held, document, number)?;
        held.with(|s| {
            let same = s.mark(document).as_ref() == Some(mark);
            let changed = s.current(document, number)?.note == Some(CHANGED);
            let shown = found.filter(|(found, _)| same && changed && found == sha256);
            let (found, bytes) = shown.ok_or_else(other)?;
            if std::str::from_utf8(&bytes).is_err() {
                return Err(Error::new(layer_code::ARGUMENT_FORM, "the file is no text that could be shown"));
            }
            let edit = s.number();
            let doc = s.current(document, number)?;
            if version == Version::File {
                (doc.contents, doc.digest, doc.edit) = (Arc::new(bytes), found.clone(), edit);
            }
            (doc.saved, doc.sure, doc.note) = (Some(found), true, None);
            Ok(())
        })
    })
}

/// Whether the file at `place` has bytes that are none of `known`: another program or another window put them there. A
/// file that is not there has nothing to lose, and one that does not read is an error, so that nothing is written over it.
pub(super) fn changed(files: &dyn Files, place: &Place, known: [Option<&str>; 2]) -> Result<bool, Error> {
    match files.digest_at(&place.name, &place.at) {
        Ok(found) => Ok(!known.contains(&Some(found.as_str()))),
        Err(error) if files.exists(&place.name)? => {
            Err(Error::new(code::DISK_FULL, format!("{}, so nothing is written over it", error.detail)))
        }
        Err(_) => Ok(false),
    }
}
