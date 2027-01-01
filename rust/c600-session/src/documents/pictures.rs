//! The pictures of the notebooks (ADR-D01.59; package P7-H1): files beside a notebook, never a part of its text.
//!
//! - **A notebook with a file** has its pictures in the folder `<stem>.files` beside it ([`notebook::pictures_folder`]). A
//!   picture that no saved text names yet, and every picture of a notebook without a file, lies in the session's own files,
//!   where the drafts are: `saves/pictures/<SHA-256>`. It is written there, synced, before the window gets the cell for it
//!   ([`add`]), so a text that a crash brings back finds its pictures.
//! - **A save** puts the pictures in the folder first and writes the text last ([`put`]). A file that is there already is never
//!   written over: a picture of the same bytes is left as it is, and another file with the name refuses the save before
//!   anything is written. So a stop at any step leaves the old text with its pictures, all of them untouched, or the new one
//!   with its own. A save that fails takes back what it put there ([`Put::take_back`]); after a stop such a file stays, and
//!   the next save finds it whole. On a drive without hard links it can find a beginning of the picture, and ends that
//!   ([`Files::create`]).
//! - **A Save As** copies the pictures from the folder of the old file, which keeps its own, or from the session's files.
//! - **A picture that is not there** holds no text back. The save goes on, and its answer names the picture with its state.
//! - Only a picture that a cell of the open text names is read, whole or not at all, and only out of these two folders. The
//!   name in the cell is one of a file in one folder ([`notebook::read`]), and the files refuse a link on the way there.
//! - The session's copies go only when a session opens, and only those that no text of the session names, the earlier texts
//!   included ([`sweep`]). When one of these does not read, none goes. In a solver's folder nothing is ever deleted, also not
//!   a picture whose cell is gone.
use super::*;
use c600_editor::notebook::{self, Body, Cell, Edit, MAX_PICTURE_BYTES};

/// The folder of the session's own files for pictures that no file of a notebook has yet.
pub(super) const STORE: &str = "pictures";

/// How a picture stands to its cell.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PictureState {
    /// It has the bytes that its cell names.
    Whole,
    /// Its file is there with other bytes.
    Changed,
    /// It is not there.
    Missing,
    /// It does not read, is larger than a picture may be, or has no picture's name.
    Unread,
}

impl PictureState {
    pub fn name(self) -> &'static str {
        match self {
            PictureState::Whole => "whole",
            PictureState::Changed => "changed",
            PictureState::Missing => "missing",
            PictureState::Unread => "unread",
        }
    }
}

/// A picture as a cell of a notebook names it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Named {
    pub(super) name: String,
    pub(super) sha256: String,
}

/// The pictures that the notebook `contents` names, each once: cells with one name have one picture ([`notebook::read`]).
pub(super) fn named(contents: &[u8]) -> Result<Vec<Named>, notebook::Problem> {
    let notebook = notebook::read(contents)?;
    let mut pictures: Vec<Named> = Vec::new();
    for cell in notebook.cells() {
        if let Body::Picture { name, sha256, .. } = &cell.body {
            if pictures.iter().all(|had| had.name != *name) {
                pictures.push(Named { name: name.clone(), sha256: sha256.clone() });
            }
        }
    }
    Ok(pictures)
}

/// The file of the picture `name` of the notebook `file`, by the names that the documents have, and with the letters' case
/// that it has on the disk: the notebook or the picture may have got another one since.
fn beside(files: &dyn Files, file: &str, name: &str) -> Option<String> {
    Some(files.spelled(&format!("{}/{name}", folder(file)?)))
}

/// The folder of the pictures of the notebook `file`.
pub(super) fn folder(file: &str) -> Option<String> {
    let (folder, leaf) = file.rsplit_once('/').map_or(("", file), |(_, leaf)| file.split_at(file.len() - leaf.len()));
    Some(format!("{folder}{}", notebook::pictures_folder(leaf)?))
}

/// A problem of a notebook's text, as the answers have it: `cell` counts from 1 and is null for one of the whole file.
pub(super) fn problem_json(problem: &notebook::Problem) -> Value {
    json::object([
        ("cell", problem.cell.map_or(Value::Null, |cell| Value::Int(cell as i64))),
        ("code", text(code::PERSISTENCE_FORMAT)),
        ("line", Value::Int(problem.line as i64)),
        ("message", text(&problem.why)),
    ])
}

fn stored(sha256: &str) -> String {
    format!("{STORE}/{sha256}")
}

type Found = (PictureState, Vec<u8>);

/// The file `at` as a picture with the digest `sha256`; its bytes only when it reads.
fn look(files: &dyn Files, at: &str, sha256: &str) -> Found {
    match files.read_most(at, MAX_PICTURE_BYTES as usize) {
        Ok(bytes) if sha256_hex(&bytes) == sha256 => (PictureState::Whole, bytes),
        Ok(bytes) => (PictureState::Changed, bytes),
        Err(_) => match files.exists(at) {
            Ok(false) => (PictureState::Missing, Vec::new()),
            _ => (PictureState::Unread, Vec::new()),
        },
    }
}

/// The picture that a cell names: from the folder of the notebook's file, or from the session's files. Other bytes under its
/// name are its own only when the picture itself is nowhere.
pub(super) fn find(files: &dyn Files, own: &dyn Files, file: Option<&str>, picture: &Named) -> Found {
    if !notebook::picture_name(&picture.name) {
        return (PictureState::Unread, Vec::new());
    }
    let beside = file.and_then(|file| beside(files, file, &picture.name));
    let there = beside.map_or((PictureState::Missing, Vec::new()), |at| look(files, &at, &picture.sha256));
    if there.0 == PictureState::Whole {
        return there;
    }
    match look(own, &stored(&picture.sha256), &picture.sha256) {
        kept @ (PictureState::Whole, _) => kept,
        _ => there,
    }
}

/// What a save put beside its notebook, with the places of these files until its outcome is known.
#[derive(Default)]
pub(super) struct Put {
    made: Vec<(Place, String)>,
    /// The pictures that are not there as their cells name them.
    other: Vec<(String, PictureState)>,
    /// Why the text names no pictures, when it is no notebook that reads. It is saved all the same.
    problem: Option<notebook::Problem>,
}

impl Put {
    /// For a save whose text did not come to its file `to`: nothing names these files then, unless the text does that is
    /// there, another program's perhaps. Where that one does not read, they stay.
    pub(super) fn take_back(self, files: &dyn Files, to: &Place) {
        let there = match files.read_at(&to.name, &to.at) {
            Ok(text) => named(&text).unwrap_or_default(),
            Err(_) if files.exists(&to.name) == Ok(false) => Vec::new(),
            Err(_) => return,
        };
        let its: Vec<_> = there.iter().filter_map(|picture| beside(files, &to.name, &picture.name)).collect();
        for (place, sha256) in self.made.into_iter().filter(|(place, _)| !its.contains(&place.name)) {
            let _ = files.discard(&place, &sha256);
        }
    }

    /// What the save's answer says: the `pictures` that are not whole beside the notebook, each with its state, and the
    /// `problem` of a text that does not read as a notebook, or null.
    pub(super) fn told(&self) -> [(&'static str, Value); 2] {
        let row = |(name, state): &(String, PictureState)| {
            json::object([("name", text(name)), ("state", text(state.name()))])
        };
        let pictures = Value::Array(self.other.iter().map(row).collect());
        [("pictures", pictures), ("problem", self.problem.as_ref().map_or(Value::Null, problem_json))]
    }
}

/// Puts the pictures that the text `contents` names beside its file `to`, before the text is written there. `from` is the
/// file that the document has now, and `own` says that `to` is that one. A text that is no notebook names none.
pub(super) fn put(
    held: &mut impl Held,
    files: &dyn Files,
    contents: &[u8],
    from: Option<&str>,
    to: &Place,
    own: bool,
) -> Result<Put, Error> {
    let mut put = Put::default();
    let pictures = match named(contents) {
        Ok(pictures) => pictures,
        Err(problem) => return Ok(Put { problem: Some(problem), ..put }),
    };
    if pictures.is_empty() {
        return Ok(put);
    }
    let (kept, places) = held.with(|s| Ok((s.own(), s.places.clone())))?;
    // What the text in the file names already is the solver's file from then on, whatever it has by now.
    let before = if own { files.read_at(&to.name, &to.at).ok() } else { None };
    let before = before.and_then(|bytes| named(&bytes).ok()).unwrap_or_default();
    let taken = |at: &str| {
        let detail = format!(
            "`{at}` is there already and is not this notebook's picture; nothing was written. Save the notebook under another \
             name, or put the picture in again, which gives it another name"
        );
        Error::new(layer_code::ARGUMENT_FORM, detail)
    };
    let mut missing = Vec::new();
    for picture in pictures {
        let target = beside(files, &to.name, &picture.name).filter(|_| notebook::picture_name(&picture.name));
        let Some(target) = target else {
            put.other.push((picture.name, PictureState::Unread));
            continue;
        };
        if before.contains(&picture) {
            match files.exists(&target) {
                Ok(true) => {}
                Ok(false) => missing.push((picture, target, false)),
                Err(_) => put.other.push((picture.name, PictureState::Unread)),
            }
            continue;
        }
        match look(files, &target, &picture.sha256) {
            (PictureState::Whole, _) => {}
            (PictureState::Missing, _) => missing.push((picture, target, false)),
            // It is another file, or what a stop left of this one. The save goes on only where it has nothing to put there.
            (state, had) => match find(files, kept.as_ref(), from.filter(|_| !own), &picture) {
                (PictureState::Whole, bytes) if state == PictureState::Changed && begins(&had, &bytes) => {
                    missing.push((picture, target, true));
                }
                (PictureState::Whole | PictureState::Changed, _) => return Err(taken(&target)),
                _ => put.other.push((picture.name, state)),
            },
        }
    }
    for (picture, target, begun) in missing {
        let (state, bytes) = find(files, kept.as_ref(), from.filter(|_| !own), &picture);
        if state != PictureState::Whole {
            put.other.push((picture.name, state));
        }
        if matches!(state, PictureState::Missing | PictureState::Unread) {
            continue;
        }
        let made = places.acquire(files, &target).and_then(|place| {
            let place = place.ok_or_else(|| busy("a picture of this notebook is being written"))?;
            let made = files.create(&place, &bytes)?;
            Ok(made.then_some(place))
        });
        match made {
            // What was begun there before this save is not taken back with it.
            Ok(Some(_)) if begun => {}
            Ok(Some(place)) => put.made.push((place, sha256_hex(&bytes))),
            // It came to be there since the look.
            Ok(None) if look(files, &target, &sha256_hex(&bytes)).0 == PictureState::Whole => {}
            Ok(None) => {
                put.take_back(files, to);
                return Err(taken(&target));
            }
            Err(error) => {
                put.take_back(files, to);
                return Err(error);
            }
        }
        pass(Point::Pictured);
    }
    Ok(put)
}

/// The text of the notebook `document`, of its opening `number` where one is given, and the name of its file.
fn notebook_of(
    held: &mut impl Held,
    (document, number): (&str, Option<u64>),
) -> Result<(Arc<Vec<u8>>, Option<String>), Error> {
    held.with(|s| {
        let doc = s.documents.get(document).filter(|doc| number.is_none_or(|number| doc.number == number));
        let doc = doc.ok_or_else(|| no_document(document))?;
        if doc.kind != DocumentKind::Notebook {
            return Err(Error::new(layer_code::ARGUMENT_FORM, format!("`{document}` is not a notebook")));
        }
        Ok((doc.contents.clone(), doc.file.as_ref().map(|file| file.name.clone())))
    })
}

/// Keeps `bytes` as a picture for the notebook `document` ([`SharedDocuments::add_picture`]).
pub(super) fn add(held: &mut impl Held, document: &str, name: &str, bytes: &[u8]) -> Result<Value, Error> {
    let (contents, file) = notebook_of(held, (document, None))?;
    let (name, sha256) = chosen(held, (&contents, file), name, bytes)?;
    keep(held, &sha256, bytes)?;
    let size = Value::Int(bytes.len() as i64);
    Ok(json::object([("name", text(&name)), ("sha256", text(&sha256)), ("bytes", size)]))
}

/// Whether the folder opens in which the notebook `file` lies, or lay. Beside one whose drive or folder is gone nothing can be
/// looked at, and that holds no picture back: it is kept with the solve, and the next save there looks and puts it beside the
/// notebook.
fn opens(files: &dyn Files, file: &str) -> bool {
    files.exists(file).is_ok()
}

/// The name that `bytes` get as a picture of the notebook with the text `contents` in `file`, with their digest: `name`, or one
/// made from it while that is taken. Refused is what is no picture for it. Nothing is kept here.
fn chosen(
    held: &mut impl Held,
    (contents, file): (&[u8], Option<String>),
    name: &str,
    bytes: &[u8],
) -> Result<(String, String), Error> {
    let refused = |why: String| Err(Error::new(layer_code::ARGUMENT_FORM, why));
    if !notebook::picture_name(name) {
        return refused(format!("`{name}` is not the name of a picture's file (.png, .jpg, .jpeg, .webp or .bmp)"));
    }
    if bytes.is_empty() || bytes.len() as u64 > MAX_PICTURE_BYTES {
        return refused(format!("a picture has 1 byte to {} MiB", MAX_PICTURE_BYTES >> 20));
    }
    let pictures = match named(contents) {
        Ok(pictures) => pictures,
        Err(problem) => return refused(format!("the notebook does not read: {problem}")),
    };
    let sha256 = sha256_hex(bytes);
    let files = held.with(|s| Ok(s.files.clone()))?;
    let file = file.filter(|file| opens(files.as_ref(), file));
    // A folder of pictures that does not open, as a link, says so once, and not for each name.
    if let Some(at) = file.as_deref().and_then(|file| beside(files.as_ref(), file, "c600-0.png")) {
        let closed = |e: Error| Error::new(e.code, format!("the folder of the notebook's pictures: {}", e.detail));
        files.exists(&at).map_err(closed)?;
    }
    // A name is free when nothing has it but this very picture.
    let free = |name: &String| {
        let key = notebook::name_key(name);
        let had = pictures.iter().find(|had| notebook::name_key(&had.name) == key);
        let beside = file.as_deref().and_then(|file| beside(files.as_ref(), file, name));
        had.is_none_or(|had| had.name == *name && had.sha256 == sha256)
            && beside.is_none_or(|at| {
                files.exists(&at) == Ok(false) || look(files.as_ref(), &at, &sha256).0 == PictureState::Whole
            })
    };
    let (stem, end) = name.rsplit_once('.').unwrap_or((name, ""));
    let numbered = (2u32..=10_000).map(|n| format!("{stem}-{n}.{end}"));
    let mut names = std::iter::once(name.to_owned()).chain(numbered).filter(|name| notebook::picture_name(name));
    match names.find(free) {
        Some(name) => Ok((name, sha256)),
        None => refused(format!("no name made from `{name}` is free beside the notebook")),
    }
}

/// Keeps a picture's `bytes` under their digest in the session's own files, synced.
pub(super) fn keep(held: &mut impl Held, sha256: &str, bytes: &[u8]) -> Result<(), Error> {
    let (own, places) = held.with(|s| {
        // From here on no sweep takes it, though no text names it yet.
        s.pictures.insert(sha256.to_owned());
        Ok((s.own(), s.places.clone()))
    })?;
    let at = stored(sha256);
    let place = places.acquire(own.as_ref(), &at)?.ok_or_else(|| busy("this picture is being written"))?;
    if look(own.as_ref(), &at, sha256).0 != PictureState::Whole {
        // What has the name does not have its bytes: a damaged copy, which nobody can read.
        if !own.create(&place, bytes)? {
            own.write_at(place, bytes, &mut || ())?;
        }
    }
    Ok(())
}

/// The picture `name` of the notebook `document` ([`SharedDocuments::picture`]), and only one with the digest `sha256` where
/// that is given ([`DocumentWorker::picture`]).
pub(super) fn picture(
    held: &mut impl Held,
    document: (&str, Option<u64>),
    name: &str,
    sha256: Option<&str>,
) -> Result<Found, Error> {
    let (contents, file) = notebook_of(held, document)?;
    let pictures = named(&contents)
        .map_err(|problem| Error::new(layer_code::ARGUMENT_FORM, format!("the notebook does not read: {problem}")))?;
    let is = |had: &&Named| had.name == name && sha256.is_none_or(|sha256| had.sha256 == sha256);
    let picture = pictures.iter().find(is);
    let picture = picture.ok_or_else(|| Error::new(layer_code::ARGUMENT_FORM, "no cell of the notebook names it"))?;
    let (files, own) = held.with(|s| Ok((s.files.clone(), s.own())))?;
    Ok(find(files.as_ref(), own.as_ref(), file.as_deref(), picture))
}

/// A picture that is to get a cell in a notebook ([`DocumentWorker::picture_cell`]).
#[derive(Clone, Copy, Debug)]
pub struct NewPicture<'a> {
    /// The name for its file. Where that is taken it gets a number ([`SharedDocuments::add_picture`]).
    pub name: &'a str,
    pub caption: &'a str,
    /// The cell that it is to follow; the notebook begins with it where there is none. When that cell is gone by then, it
    /// comes last.
    pub after: Option<&'a str>,
    pub bytes: &'a [u8],
}

/// The text of a notebook with a new cell, and what it was made of ([`Editor::put_picture_cell`]).
#[derive(Clone, Debug)]
pub struct PictureCell {
    document: String,
    number: u64,
    edit: u64,
    file: Option<String>,
    contents: Vec<u8>,
    /// The cell as the text has it: `{"id", "kind", "name", "sha256", "bytes", "caption"}`.
    pub cell: Value,
    /// Its place in the list, counted from 0.
    pub at: usize,
}

/// The number of the document's text and the name of its file, when its file is not known to have another text.
fn stands(doc: &Doc) -> Result<(u64, Option<String>), Error> {
    let file = doc.file.as_ref().map(|file| file.name.clone());
    if doc.note == Some(links::CHANGED) {
        let file = file.unwrap_or_default();
        let detail =
            format!("`{file}` changed on disk since this notebook read or saved it; choose one of the two texts first");
        return Err(Error::new(layer_code::CONFIRMATION_REQUIRED, detail));
    }
    Ok((doc.edit, file))
}

/// Keeps a picture and makes the text with its cell ([`DocumentWorker::picture_cell`]).
pub(super) fn cell(
    held: &mut impl Held,
    (document, number): (&str, u64),
    new: &NewPicture<'_>,
) -> Result<PictureCell, Error> {
    let refused = |problem: notebook::Problem| Error::new(layer_code::ARGUMENT_FORM, problem.to_string());
    let (_, file) = notebook_of(held, (document, Some(number)))?;
    let files = held.with(|s| Ok(s.files.clone()))?;
    after_saves(held, number, |held| match links::present(held, document, number) {
        Err(_) if file.as_deref().is_some_and(|file| !opens(files.as_ref(), file)) => Ok(None),
        looked => looked,
    })?;
    // The name, the cell and its place are all of this one text.
    let (contents, (edit, file)) = held.with(|s| {
        let doc = s.current(document, number)?;
        Ok((doc.contents.clone(), stands(doc)?))
    })?;
    let (name, sha256) = chosen(held, (&contents, file.clone()), new.name, new.bytes)?;
    let bytes = new.bytes.len() as u64;
    let mut book = notebook::read(&contents).map_err(refused)?;
    let at = new.after.map_or(0, |after| book.place(after).map_or(book.cells().len(), |at| at + 1));
    let id = book.fresh_id();
    let told = json::object([
        ("id", text(&id)),
        ("kind", text("picture")),
        ("name", text(&name)),
        ("sha256", text(&sha256)),
        ("bytes", Value::Int(bytes as i64)),
        ("caption", text(new.caption)),
    ]);
    let body = Body::Picture { name, sha256: sha256.clone(), bytes, caption: new.caption.to_owned() };
    notebook::apply(&mut book, Edit::Insert { at, cell: Cell { id, body, extra: Vec::new() } }).map_err(refused)?;
    // Only a picture that gets its cell is kept.
    keep(held, &sha256, new.bytes)?;
    let contents = notebook::write(&book);
    Ok(PictureCell { document: document.to_owned(), number, edit, file, contents, cell: told, at })
}

/// Puts a cell into the text that it was made for ([`Editor::put_picture_cell`]).
pub(super) fn put_cell(store: &mut DocumentStore, cell: &PictureCell) -> Result<Option<Value>, Error> {
    if stands(store.current(&cell.document, cell.number)?)? != (cell.edit, cell.file.clone()) {
        return Ok(None);
    }
    let mut told = None;
    store.edit_if(&cell.document, &cell.contents, |answer| {
        told = Some(answer);
        true
    })?;
    Ok(told)
}

/// Takes away the session's copies that no text of the session names, once at its opening. `texts` gives the texts of a file
/// in `saves`, or `None` when that one does not say: then every copy stays.
pub(super) fn sweep(
    held: &mut impl Held,
    root: &Root,
    texts: impl Fn(&str) -> Option<Vec<(DocumentKind, Arc<Vec<u8>>)>>,
) {
    let Ok(entries) = std::fs::read_dir(root.path.join(STORE)) else { return };
    let digest = |name: &String| name.len() == 64 && name.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'));
    let kept = entries.flatten().filter_map(|entry| entry.file_name().into_string().ok()).filter(digest);
    let kept: Vec<String> = kept.collect();
    if kept.is_empty() {
        return;
    }
    let Ok(saved) = std::fs::read_dir(&root.path) else { return };
    let mut all = Vec::new();
    for entry in saved {
        let Some(name) = entry.ok().and_then(|entry| entry.file_name().into_string().ok()) else { return };
        let Some(texts) = texts(&name) else { return };
        all.extend(texts);
    }
    let Ok((open, places)) = held.with(|s| {
        let open: Vec<_> = s.documents.values().map(|doc| (doc.kind, doc.contents.clone())).collect();
        Ok((open, s.places.clone()))
    }) else {
        return;
    };
    let mut needed = BTreeSet::new();
    for (_, contents) in all.iter().chain(&open).filter(|(kind, _)| *kind == DocumentKind::Notebook) {
        let Ok(pictures) = named(contents) else { return };
        needed.extend(pictures.into_iter().map(|picture| picture.sha256));
    }
    let files = FsFiles::of(root.clone());
    for sha256 in kept.iter().filter(|sha256| !needed.contains(*sha256)) {
        let Ok(Some(place)) = places.acquire(&files, &stored(sha256)) else { continue };
        // One that is put in now is told before it is looked for ([`add`]), and it needs this place for the look.
        if held.with(|s| Ok(s.pictures.contains(sha256))) == Ok(false) {
            let _ = files.discard(&place, sha256);
        }
    }
}
