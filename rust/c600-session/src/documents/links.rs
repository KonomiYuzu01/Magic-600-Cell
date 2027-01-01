//! Where the open documents' files are on this machine, kept over a restart of the program (K2 P4-30).
//!
//! `saves/places.json` has the whole path of each document's file, so that the next opening of the session opens its folder
//! again. The paths stand there alone: the texts, the logs and the backups know a file by its name only, and a backup takes
//! no file of `saves` but the texts. A path is a hint and no evidence. It is followed only for a text that came back under
//! its id and with its file's name, and what the file holds says how it stands to that text ([`attach`]). So a file of
//! places that does not read, or that is older or newer than the texts beside it, costs a document its file and never its
//! text. It is written before the selection of the texts, and a crash between the two is such a case.
//!
//! A file that has another text than its document read or saved there keeps it, and the document keeps its own: no save
//! writes over the file ([`changed`]) until the solver was shown its text ([`look`]) and chose between the two ([`choose`]).
//! The choice writes no file and nothing that the session keeps. It stands where every text's does, in the digest that the
//! document last read or saved, and so it needs no field of its own: a stop before the next selection of the texts leaves
//! both as they were, and one after it leaves the choice, for the file that was shown and for no later one.
use super::*;
use crate::command_store::io as storage;
use std::sync::atomic::{AtomicBool, Ordering};

const PLACES: &str = "places.json";
/// More than any session has documents for.
const MOST: u64 = 1 << 20;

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

impl DocumentStore {
    /// The whole path of each document's file, by the id that the document has among the saved texts.
    fn links(&self) -> BTreeMap<String, Value> {
        let path = |doc: &Doc| match &doc.file {
            Some(file) => self.files.whole_path(&file.name),
            None => doc.link.clone(),
        };
        self.keyed().into_iter().filter_map(|(id, _, doc)| Some((id, text(&path(doc)?)))).collect()
    }
}

/// Writes the places beside the texts that are about to be selected in `root`, the session's `saves`.
pub(super) fn keep(held: &mut impl Held, root: &Root) -> Result<(), Error> {
    let (places, links) = held.with(|s| Ok((s.places.clone(), s.links())))?;
    let path = root.file(PLACES).map_err(storage)?;
    let none = links.is_empty();
    let kept = json::object([("documents", Value::Object(links)), ("version", Value::Int(1))]).canonical().into_bytes();
    match std::fs::read(&path) {
        Ok(old) if old == kept => return Ok(()),
        Err(e) if none && e.kind() == io::ErrorKind::NotFound => return Ok(()),
        _ => {}
    }
    let place = places.acquire(&FsFiles::of(root.clone()), PLACES)?.ok_or_else(backup::stale)?;
    root.whole(&place, &kept, |new, path| std::fs::rename(new, path).and_then(|()| root.sync())).map_err(storage)
}

fn read(root: &Root) -> Option<BTreeMap<String, Value>> {
    let mut bytes = Vec::new();
    let file = place::open(&root.file(PLACES).ok()?, crate::fresh::one_name).ok()?;
    file.take(MOST).read_to_end(&mut bytes).ok()?;
    match json::parse(&bytes).ok()? {
        Value::Object(mut fields) => match fields.remove("documents")? {
            Value::Object(links) => Some(links),
            _ => None,
        },
        _ => None,
    }
}

/// Gives the texts that came back their files again. Nothing here fails the opening: a document whose file is not to be
/// had says why, and keeps its place for the next time.
pub(super) fn follow(held: &mut impl Held, folder: &Path, stop: &AtomicBool) {
    let root = FsFiles::inside(folder, "saves").and_then(|saves| saves.root(false)).ok().flatten();
    let Some(links) = root.as_ref().and_then(read) else { return };
    let _ = held.with(|s| {
        for (id, link) in &links {
            let (Some(doc), Some(link)) = (s.documents.get_mut(id), link.as_str()) else { continue };
            let name = Path::new(link).file_name().and_then(|name| name.to_str());
            if doc.file.is_none() && doc.saved.is_some() && name.is_some() && doc.detached.as_deref() == name {
                (doc.link, doc.note) = (Some(link.to_owned()), Some(FOLDER));
            }
        }
        s.inventory += 1;
        Ok(())
    });
    for id in links.keys().take_while(|_| !stop.load(Ordering::Acquire)) {
        let _ = again(held, id);
    }
}

fn again(held: &mut impl Held, id: &str) -> Result<(), Error> {
    let (files, linked) = held.with(|s| {
        let linked = s.documents.get(id).and_then(|doc| Some((doc.number, doc.link.clone()?)));
        Ok((s.files.clone(), linked))
    })?;
    let Some((number, link)) = linked else { return Ok(()) };
    let file = files.reopen(&link)?;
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
    let found = files.read_at(&place.name, &place.at).ok().map(|bytes| sha256_hex(&bytes));
    held.with(|store| {
        let doc = store.current(document, number)?;
        judge(doc, found);
        (doc.file, doc.link, doc.detached) = (Some(place), None, None);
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
fn present(held: &mut impl Held, document: &str, number: u64) -> Result<Option<(String, Vec<u8>)>, Error> {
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
    match files.read_at(&place.name, &place.at) {
        Ok(bytes) => Ok(!known.contains(&Some(sha256_hex(&bytes).as_str()))),
        Err(error) if files.exists(&place.name)? => {
            Err(Error::new(code::DISK_FULL, format!("{}, so nothing is written over it", error.detail)))
        }
        Err(_) => Ok(false),
    }
}
