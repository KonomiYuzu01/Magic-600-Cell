//! Where the open documents' files are on this machine, kept over a restart of the program (K2 P4-30).
//!
//! `saves/places.json` has the whole path of each document's file, so that the next opening of the session opens its folder
//! again. The paths stand there alone: the texts, the logs and the backups know a file by its name only, and a backup takes
//! no file of `saves` but the texts. A path is a hint and no evidence. It is followed only for a text that came back under
//! its id and with its file's name, and what the file holds says how it stands to that text ([`attach`]). So a file of
//! places that does not read, or that is older or newer than the texts beside it, costs a document its file and never its
//! text. It is written before the selection of the texts, and a crash between the two is such a case. So a place that is not
//! for the text before is left out until the next one is selected ([`foreign`]). A document can also
//! go to another file and keep its text and its name: then nothing is selected, and this file alone is written
//! ([`keep_alone`]), since the older path would lead the next save to the older file.
//!
//! The other way round does harm: a newer text beside an older path would be saved into the older file. So where this file
//! takes nothing, the text of each document that it has another path for is kept as one that no file has ([`astray`],
//! [`parted`]), and the next opening gives it none. The store knows what stands there ([`DocumentStore::placed`]), as the
//! last one that read or wrote it found it, whoever that was.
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
use crate::persist::backup::Tab;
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

    fn bytes(&self) -> Vec<u8> {
        let texts = |all: &BTreeMap<String, String>| {
            Value::Object(all.iter().map(|(name, path)| (name.clone(), text(path))).collect())
        };
        let (documents, names, folders) = (texts(&self.documents), texts(&self.names), texts(&self.folders));
        let kept = [("documents", documents), ("folders", folders), ("names", names), ("version", Value::Int(1))];
        json::object(kept).canonical().into_bytes()
    }
}

/// Has the file of places in `root` say what `now` makes of what it says, and the store know it. Nobody else writes the file
/// between the look at it, the one at the store and the writing.
fn write(
    held: &mut impl Held,
    root: &Root,
    now: impl Fn(&DocumentStore, Option<Kept>) -> Result<Kept, Error>,
) -> Result<(), Error> {
    let places = held.with(|s| Ok(s.places.clone()))?;
    let place = match places.acquire(&FsFiles::of(root.clone()), PLACES).and_then(|place| place.ok_or_else(stale)) {
        Ok(place) => place,
        // Nothing is to be written where it says all of it already.
        Err(error) => {
            let said = |s: &mut DocumentStore| Ok(s.placed.is_some() && s.placed == now(s, s.placed.clone()).ok());
            return if held.with(said)? { Ok(()) } else { Err(error) };
        }
    };
    let old = Kept::read(root);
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
            let path = match &doc.file {
                Some(file) => self.files.whole_path(&file.name),
                None => doc.link.clone(),
            };
            let Some(path) = path else { continue };
            kept.names.extend(doc.named().map(|name| (id.clone(), name.to_owned())));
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

/// Writes the places beside the texts that are about to be selected in `root`, the session's `saves`, or that were. Those
/// that the texts that are selected now must not meet are left out ([`foreign`]), and are written after the next selection.
pub(super) fn keep(held: &mut impl Held, root: &Root) -> Result<(), Error> {
    write(held, root, |s, old| {
        let mut kept = s.kept();
        for id in foreign(s, old.as_ref(), &kept) {
            (kept.documents.remove(&id), kept.names.remove(&id));
        }
        Ok(kept)
    })
}

/// The ids whose places in `kept` are of another file than the one that the text has that is selected under them: a text that
/// was thrown away, or that was typed before a "Save as". Where the program ended now, that text would get this file, and its
/// next save would write there. What the document has now may stand beside the same text, and what `old` says already too.
fn foreign(s: &DocumentStore, old: Option<&Kept>, kept: &Kept) -> Vec<String> {
    let Some((_, selected)) = &s.drafts.selected_tabs else { return Vec::new() };
    let now: BTreeMap<_, _> = s.keyed().into_iter().map(|(id, _, doc)| (id, &doc.contents)).collect();
    let other = |tab: &&Tab| {
        let followed = tab.saved.is_some() && tab.name.is_some();
        kept.documents.get(&tab.id).is_some_and(|path| {
            let own = [old.and_then(|old| old.documents.get(&tab.id)), s.drafts.selected_paths.get(&tab.id)];
            followed && !own.contains(&Some(path)) && now.get(&tab.id) != Some(&&tab.contents)
        })
    };
    selected.iter().filter(other).map(|tab| tab.id.clone()).collect()
}

/// The whole path of each document's file, by the ids of the saved texts, as [`keep`] writes them. The file system is not
/// asked.
pub(super) fn paths(s: &DocumentStore) -> BTreeMap<String, String> {
    s.kept().documents
}

/// Whether the places of the open documents are written down.
pub(super) fn stand(s: &DocumentStore) -> bool {
    s.private.is_none() || s.placed.as_ref().is_some_and(|placed| placed.documents == paths(s))
}

/// Whether a document has another file than the one that is written down for it.
pub(super) fn moved(s: &DocumentStore) -> bool {
    let (now, placed) = (paths(s), s.placed.iter().flat_map(|placed| &placed.documents));
    placed.into_iter().any(|(id, path)| now.get(id).is_some_and(|now| now != path))
}

/// Those of `tabs`, by their ids, that the next opening would give another file than their documents have, by the places as
/// they stand. Where a document has no file, `come` says whether the text just came back beside these places, which are its
/// own then.
pub(super) fn astray(s: &DocumentStore, tabs: &[Tab], come: bool) -> BTreeSet<String> {
    let now = paths(s);
    let led = |tab: &&Tab| {
        let own = now.get(&tab.id);
        let beside = s.placed.as_ref().map(|placed| placed.documents.get(&tab.id));
        let followed = tab.saved.is_some() && tab.name.is_some();
        followed && !(come && own.is_none()) && beside.is_none_or(|path| path.is_some() && path != own)
    };
    tabs.iter().filter(led).map(|tab| tab.id.clone()).collect()
}

/// Makes the texts `ids` of `tabs` ones that no file has: [`follow`] gives a file only to a text that was saved. They keep
/// the name.
pub(super) fn part(tabs: &mut [Tab], ids: &BTreeSet<String>) {
    for tab in tabs.iter_mut().filter(|tab| ids.contains(&tab.id)) {
        (tab.saved, tab.dirty) = (None, true);
    }
}

/// Whether `tab` is kept without the file that its document has ([`part`]).
pub(super) fn parted(tab: &Tab, doc: &Doc) -> bool {
    tab.name.is_some() && tab.saved.is_none() && doc.saved.is_some()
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
        s.placed = placed;
        Ok(())
    });
}

/// Gives the texts that came back their files again. Nothing here fails the opening: a document whose file is not to be
/// had says why, and keeps its place for the next time. When all is then as it is kept, nothing is left to write down.
pub(super) fn follow(held: &mut impl Held, folder: &Path, stop: &AtomicBool) {
    let Some(root) = saves(folder) else { return };
    let kept = Kept::read(&root).unwrap_or_default();
    let written = held.with(|s| {
        let written = (s.drafts.saved_inventory == s.inventory).then(|| s.active.clone());
        for (id, link) in &kept.documents {
            let Some(doc) = s.documents.get_mut(id) else { continue };
            let name = Path::new(link).file_name().and_then(|name| name.to_str());
            if doc.file.is_none() && doc.saved.is_some() && name.is_some() && doc.detached.as_deref() == name {
                (doc.link, doc.was, doc.note) = (Some(link.to_owned()), kept.names.get(id).cloned(), Some(FOLDER));
            }
        }
        s.inventory += 1;
        Ok(written)
    });
    for id in kept.documents.keys().take_while(|_| !stop.load(Ordering::Acquire)) {
        let _ = again(held, id);
    }
    let Ok(Some(active)) = written else { return };
    let _ = held.with(|s| {
        let texts =
            s.drafts.selected_tabs.as_ref().is_some_and(|(_, tabs)| s.snapshot().is_ok_and(|now| now.tabs == *tabs));
        if texts && s.active == active && s.kept() == kept {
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
