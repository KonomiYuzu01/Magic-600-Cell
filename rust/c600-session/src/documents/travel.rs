//! The notebooks of the solve on their way in a log (ADR-D01.80): out with the file that the solve is saved as, and with an
//! export where the solver ticks them, and in with an import. The form is [`c600_log::notebooks`]'s. The notes of the plan go
//! the same way, but only with an export and only where they are ticked ([`Along`]; owner, 1 January 2027, answer 11).
//!
//! - **Which ones.** Every open notebook, with the text that the solver sees, saved or not, and every other one of the box
//!   with the text that its file has. The box is what the journal says of it, so an export needs nothing from the window.
//! - **Which logs.** An export that the solver ticks them for, and the file that the live solve is saved as, at each
//!   save and at the exit. The session's own log and its recovery checkpoints have none: they stay on this computer, and
//!   what is unsaved comes back from `documents` there. A log for the solver has no notebook in `documents`, so that none is
//!   in it twice or unasked.
//! - **What stays behind is told.** The answer counts the notebooks and the pictures that went and names each other one with
//!   why, and the log's `workspace` counts the notebooks that it lacks, which the check before an import tells. Nothing of it
//!   stops the log.
//! - **An import** opens them as new documents that are not saved yet, and keeps their pictures among the session's own files,
//!   where those of every unsaved notebook lie ([`pictures`]). It writes nothing into the solver's folders and changes no
//!   document that is open. One whose text the solve has already is not opened again.
use super::pictures::{find, keep, named};
use super::*;
use c600_command::documents::BOX_PREFIX;
use c600_command::layer::kept::{Boxed, Kept};
use c600_log::notebooks::{self, Held as Carries, LeftOut as Left};

/// How many notebooks of the solve a log lacks, in its `workspace`. They are none of its `left_out`, which are words on solves
/// and records.
const LACKS: &str = "notebooks_left_out";
const GONE: &str = "its file is not there";
const UNREAD: &str = "its file does not open";
const LARGE: &str = "its file is too large for a notebook";
const LATER: &str = "The notebooks of this log are of a later version of the program. They stay in the file.";

/// A notebook of the solve at the moment when a log of it was asked for.
#[derive(Clone)]
pub(super) struct Book {
    /// The name that the list of the documents gives it.
    pub(super) name: String,
    /// The text of an open one. That of another is read when the log is made.
    pub(super) text: Option<Arc<Vec<u8>>>,
    /// Its file, which has its pictures beside it.
    pub(super) file: Option<String>,
}

/// The open ones.
pub(super) fn open(store: &DocumentStore) -> Vec<Book> {
    let books = store.documents.iter().filter(|(_, doc)| doc.kind == DocumentKind::Notebook);
    let book = |(id, doc): (&String, &Doc)| Book {
        name: doc.named().unwrap_or(id).to_owned(),
        text: Some(doc.contents.clone()),
        file: doc.file.as_ref().map(|file| file.name.clone()),
    };
    books.map(book).collect()
}

/// The notebooks that are `open`, each of them, and the others of the box, in the order of their names.
pub(super) fn all(mut open: Vec<Book>, mut boxed: BTreeSet<String>) -> Vec<Book> {
    open.iter().for_each(|book| _ = boxed.remove(&book.name));
    open.extend(boxed.into_iter().map(|file| Book { name: file.clone(), text: None, file: Some(file) }));
    open.sort_by(|a, b| a.name.cmp(&b.name));
    open
}

/// The files of the notebooks in the box. No undo moves one ([`c600_command::CommandLayer::in_the_box`]).
pub(super) fn boxed<'t>(transactions: impl IntoIterator<Item = &'t Transaction>) -> BTreeSet<String> {
    let mut files = BTreeSet::new();
    for write in transactions.into_iter().flat_map(|t| t.record.iter().chain(&t.records)) {
        let Some(file) = write.name.strip_prefix(BOX_PREFIX) else { continue };
        let placed = write.value.as_ref().is_some_and(|value| Boxed::read(&write.name, &value.payload).is_ok());
        if placed && kind_of(file) == Some(DocumentKind::Notebook) {
            files.insert(file.to_owned());
        } else {
            files.remove(file);
        }
    }
    files
}

/// What of the notebooks went into a log, and what did not.
struct Went {
    notebooks: usize,
    pictures: usize,
    stay: Vec<Left>,
}

impl Went {
    /// None of `books` went.
    fn none(books: &[Book], why: &str) -> Went {
        let left = |book: &Book| Left { notebook: book.name.clone(), picture: None, why: why.to_owned() };
        Went { notebooks: 0, pictures: 0, stay: books.iter().map(left).collect() }
    }

    /// How many whole notebooks stay behind.
    fn lacks(&self) -> usize {
        self.stay.iter().filter(|left| left.picture.is_none()).count()
    }

    /// The members of an answer: `notebooks` and `pictures`, how many went, `stay` ([`left_json`]), and the sentence for the
    /// solver.
    fn told(&self) -> Vec<(&'static str, Value)> {
        let went = (self.notebooks > 0).then(|| format!("The log carries {}.", counted(self.notebooks, self.pictures)));
        let stay = staying(&self.stay, "behind");
        let said: Vec<String> = went.into_iter().chain(stay).collect();
        vec![
            ("notebooks", number(self.notebooks)),
            ("pictures", number(self.pictures)),
            ("stay", left_json(&self.stay)),
            ("message", text(&said.join(" "))),
        ]
    }
}

fn number(n: usize) -> Value {
    Value::Int(n as i64)
}

/// "2 notebooks and 1 picture", each only where there is any.
pub(super) fn counted(notebooks: usize, pictures: usize) -> String {
    let of = |n: usize, one: &str| (n > 0).then(|| format!("{n} {one}{}", if n == 1 { "" } else { "s" }));
    let said: Vec<String> = of(notebooks, "notebook").into_iter().chain(of(pictures, "picture")).collect();
    said.join(" and ")
}

/// The sentence on what stays `there`.
fn staying(stay: &[Left], there: &str) -> Option<String> {
    let notebooks = stay.iter().filter(|left| left.picture.is_none()).count();
    let verb = if stay.len() == 1 { "stays" } else { "stay" };
    (!stay.is_empty()).then(|| format!("{} {verb} {there}.", counted(notebooks, stay.len() - notebooks)))
}

/// `[{"notebook", "picture", "why"}]`: `picture` is null where the whole notebook stays.
fn left_json(stay: &[Left]) -> Value {
    let one = |left: &Left| {
        json::object([
            ("notebook", text(&left.notebook)),
            ("picture", left.picture.as_deref().map_or(Value::Null, text)),
            ("why", text(&left.why)),
        ])
    };
    Value::Array(stay.iter().map(one).collect())
}

/// The bytes of a log of the live solve that goes to the solver's own file, and what its answer says. `with` is what the
/// solver wants in it. Where the solve has nothing of that, the log is as it was made. What becomes of the notes is told by
/// [`notes_told`].
pub(super) fn pack(
    files: &dyn Files,
    own: &dyn Files,
    written: &Written,
    with: Along,
) -> Result<(Vec<u8>, Vec<(&'static str, Value)>), Error> {
    let noted = with.plan_notes && written.notes.count > 0;
    if written.books.is_empty() && !noted {
        return Ok((written.bytes.clone(), written.says.clone()));
    }
    let mut log = c600_log::read(&written.bytes).map_err(from_problem)?;
    let mut says = written.says.clone();
    if noted {
        // Before the notebooks, which take the room that is left.
        log.solve.plans.clone_from(&written.notes.plans);
        log.workspace = fewer(&log.workspace, written.notes.count);
        says.retain(|(what, _)| *what != LEFT_OUT);
        says.extend(log.workspace.get(LEFT_OUT).map(|left| (LEFT_OUT, left.clone())));
    }
    if written.books.is_empty() {
        return Ok((c600_log::write(&log).map_err(from_problem)?, says));
    }
    log.documents.retain(|one| DocumentKind::named(&one.kind) != Some(DocumentKind::Notebook));
    let went = if with.notebooks {
        // While the room is measured the log counts as many as it can lack, so that the number only gets shorter.
        let workspace = log.workspace.clone();
        log.workspace = lacking(&workspace, written.books.len());
        let went = put(files, own, &mut log, &written.books)?;
        log.workspace = workspace;
        went
    } else {
        Went::none(&written.books, "this log is written without notebooks")
    };
    log.workspace = lacking(&log.workspace, went.lacks());
    says.extend(went.told());
    Ok((c600_log::write(&log).map_err(from_problem)?, says))
}

/// The `workspace` of a log that leaves out `n` of the solver's texts fewer than it says.
fn fewer(workspace: &Value, n: usize) -> Value {
    let mut says = workspace.as_object().cloned().unwrap_or_default();
    let left = says.get(LEFT_OUT).and_then(Value::as_i64).unwrap_or(0) - n as i64;
    if left > 0 {
        says.insert(LEFT_OUT.to_owned(), Value::Int(left));
    } else {
        says.remove(LEFT_OUT);
    }
    if says.is_empty() {
        Value::Null
    } else {
        Value::Object(says)
    }
}

/// What the answer to an export says of the notes of the plan, which went along where `with` says so: `plan_notes` and
/// `plan_notes_left`, how many went and how many stayed, and the sentence for the solver. Those that stayed are among the
/// texts that `left_out` counts. Nothing where the plan has none.
pub(super) fn notes_told(written: &Written, with: bool) -> Vec<(&'static str, Value)> {
    let went = if with { written.notes.count } else { 0 };
    let left = written.notes.all - went;
    let of = |n: usize| format!("{n} {} of the plan", if n == 1 { "note" } else { "notes" });
    let verb = if left == 1 { "stays" } else { "stay" };
    let said: Vec<String> = (went > 0)
        .then(|| format!("The log carries {}.", of(went)))
        .into_iter()
        .chain((left > 0).then(|| format!("{} {verb} behind.", of(left))))
        .collect();
    if said.is_empty() {
        return Vec::new();
    }
    vec![("plan_notes", number(went)), ("plan_notes_left", number(left)), ("message", text(&said.join(" ")))]
}

/// `says` with `more`. The sentence for the solver has both.
pub(super) fn said(says: Vec<(&'static str, Value)>, more: Vec<(&'static str, Value)>) -> Vec<(&'static str, Value)> {
    let mut says = says;
    for (name, value) in more {
        match says.iter_mut().find(|(of, _)| *of == name) {
            Some((_, Value::String(first))) => {
                *first = [first.as_str(), value.as_str().unwrap_or_default()].join(" ").trim().to_owned();
            }
            _ => says.push((name, value)),
        }
    }
    says
}

/// What the answer to an export in another form says of the notebooks, which it has no place for.
pub(super) fn no_place(written: &Written) -> Vec<(&'static str, Value)> {
    match written.books.is_empty() {
        true => Vec::new(),
        false => Went::none(&written.books, "a log of this form has no place for notebooks").told(),
    }
}

/// The `workspace` of a log that lacks `n` notebooks.
fn lacking(workspace: &Value, n: usize) -> Value {
    if n == 0 {
        return workspace.clone();
    }
    let mut says = workspace.as_object().cloned().unwrap_or_default();
    says.insert(LACKS.to_owned(), number(n));
    Value::Object(says)
}

/// The way to the files of the notebooks. A drive or a share that is gone can take long to say so, and is asked once for each
/// folder.
struct Way<'f> {
    files: &'f dyn Files,
    folders: BTreeMap<String, bool>,
}

impl<'f> Way<'f> {
    fn to(files: &'f dyn Files) -> Way<'f> {
        Way { files, folders: BTreeMap::new() }
    }

    /// Whether the folder opens in which `file` lies.
    fn opens(&mut self, file: &str) -> bool {
        let folder = file.rsplit_once('/').map_or("", |(folder, _)| folder).to_owned();
        *self.folders.entry(folder).or_insert_with(|| self.files.exists(file).is_ok())
    }

    /// The text of `book`, or why there is none.
    fn text(&mut self, book: &Book) -> Result<Arc<Vec<u8>>, &'static str> {
        match (&book.text, &book.file) {
            (Some(text), _) => Ok(text.clone()),
            (None, Some(file)) if self.opens(file) => match self.files.read_most(file, notebook::MAX_BYTES) {
                Ok(bytes) => Ok(Arc::new(bytes)),
                Err(error) if error.code == crate::persist::codes::SIZE => Err(LARGE),
                Err(_) if self.files.exists(file) == Ok(false) => Err(GONE),
                Err(_) => Err(UNREAD),
            },
            _ => Err(UNREAD),
        }
    }
}

fn put(files: &dyn Files, own: &dyn Files, log: &mut Log, books: &[Book]) -> Result<Went, Error> {
    let mut way = Way::to(files);
    let (mut stay, mut texts) = (Vec::new(), Vec::new());
    for book in books {
        match way.text(book) {
            // One that does not read names no picture, and is told when it does not get into the log.
            Ok(bytes) => texts.push((book, named(&bytes).unwrap_or_default(), bytes)),
            Err(why) => stay.push(Left { notebook: book.name.clone(), picture: None, why: why.to_owned() }),
        }
    }
    let given: Vec<(&str, &[u8])> = texts.iter().map(|(book, _, bytes)| (&*book.name, bytes.as_slice())).collect();
    let put = notebooks::put(log, &given, &mut |n, picture| {
        let (book, all, _) = &texts[n];
        let picture = all.iter().find(|one| one.name == picture).ok_or(GONE)?;
        let file = book.file.as_deref().filter(|file| way.opens(file));
        match find(files, own, file, picture) {
            // Other bytes than the cell names are told by the log's own form.
            (PictureState::Whole | PictureState::Changed, bytes) => Ok(bytes),
            (PictureState::Missing, _) if file.is_some() || book.file.is_none() => Err(GONE.to_owned()),
            _ => Err(UNREAD.to_owned()),
        }
    });
    let put = put.map_err(from_problem)?;
    stay.extend(put.left);
    Ok(Went { notebooks: put.notebooks, pictures: put.pictures, stay })
}

/// What the check of `log` says of its notebooks, before an import takes them in: how many there are, and a sentence on them
/// and on those that the log lacks.
pub(super) fn carried(log: &Log) -> Vec<(String, Value)> {
    let (notebooks, pictures) = match notebooks::read(log) {
        Ok(Carries::Here(all)) => (all.len(), all.iter().map(|one| one.pictures.len()).sum()),
        Ok(Carries::Later(_)) => return vec![("message".to_owned(), text(LATER))],
        _ => (0, 0),
    };
    let lacks = log.workspace.get(LACKS).and_then(Value::as_i64).and_then(|n| usize::try_from(n).ok()).unwrap_or(0);
    if (notebooks, lacks) == (0, 0) {
        return Vec::new();
    }
    let opens = (notebooks > 0)
        .then(|| format!("An import opens the {} of this log here.", counted(notebooks, pictures)))
        .into_iter();
    let lacks = (lacks > 0).then(|| {
        let are = if lacks == 1 { "is" } else { "are" };
        format!("{} of the solve {are} not in this log.", counted(lacks, 0))
    });
    let says = opens.chain(lacks).collect::<Vec<_>>().join(" ");
    let members = [("notebooks", number(notebooks)), ("pictures", number(pictures)), ("message", text(&says))];
    members.map(|(name, value)| (name.to_owned(), value)).into()
}

/// Opens the notebooks of the log `checked`, whose import is committed ([`Documents::take_notebooks`]).
pub(super) fn take_in(held: &mut impl Held, checked: &CheckedFile) -> Value {
    arrive(held, checked).unwrap_or_else(|error| {
        let why = format!("The notebooks of the log stay in the file: {}.", error.detail);
        json::object([("message", text(&why))])
    })
}

fn arrive(held: &mut impl Held, checked: &CheckedFile) -> Result<Value, Error> {
    if format_of(&checked.file) != Some(LogFormat::Log) {
        return Ok(Value::Null);
    }
    let files = held.with(|store| Ok(store.files.clone()))?;
    let bytes = files.read_most(&checked.file, most(&checked.file))?;
    if sha256_hex(&bytes) != checked.sha256 {
        return Err(Error::new(code::DIGEST_MISMATCH, "its bytes changed since the check"));
    }
    let log = c600_log::read(&bytes).map_err(from_problem)?;
    let all = match notebooks::read(&log).map_err(from_problem)? {
        Carries::None => return Ok(Value::Null),
        Carries::Later(_) => return Ok(json::object([("message", text(LATER))])),
        Carries::Here(all) => all,
    };
    let here = here(held)?;
    let (new, had): (Vec<_>, Vec<_>) =
        all.into_iter().partition(|one| !here.contains(&sha256_hex(one.text.as_bytes())));
    let (mut stay, mut pictures) = (Vec::new(), BTreeSet::new());
    for (one, name, bytes) in
        new.iter().flat_map(|one| one.pictures.iter().map(move |(name, bytes)| (one, name, bytes)))
    {
        let sha256 = sha256_hex(bytes);
        if pictures.contains(&sha256) {
            continue;
        }
        match keep(held, &sha256, bytes) {
            Ok(()) => _ = pictures.insert(sha256),
            Err(error) => {
                stay.push(Left { notebook: one.name.clone(), picture: Some(name.clone()), why: error.detail })
            }
        }
    }
    let opened: Vec<String> = held.with(|store| {
        let add = |one: notebooks::Carried| {
            let name = unused(store, &one.name);
            store.insert(&name, DocumentKind::Notebook, None, one.text.into_bytes(), None)
        };
        Ok(new.into_iter().map(add).collect())
    })?;
    let are = |n: usize| if n == 1 { "is" } else { "are" };
    let count = |n: usize| counted(n, 0);
    let said = [
        (!opened.is_empty())
            .then(|| format!("{} from the log {} open now and not saved yet.", count(opened.len()), are(opened.len()))),
        (!had.is_empty()).then(|| format!("{} of the log {} here already.", count(had.len()), are(had.len()))),
        staying(&stay, "in the file"),
    ];
    Ok(json::object([
        ("opened", Value::Array(opened.iter().map(|id| text(id)).collect())),
        ("stay", left_json(&stay)),
        ("message", text(&said.into_iter().flatten().collect::<Vec<_>>().join(" "))),
    ]))
}

/// The digests of the notebooks that the solve has now, open or in its box.
fn here(held: &mut impl Held) -> Result<BTreeSet<String>, Error> {
    let (files, history, open) = held.with(|store| Ok((store.files.clone(), store.history.clone(), open(store))))?;
    let mut way = Way::to(files.as_ref());
    let books = all(open, history.read_transactions(|all| boxed(all.iter()))?);
    Ok(books.iter().filter_map(|book| Some(sha256_hex(&way.text(book).ok()?))).collect())
}

/// `name`, or one made from it with the same end, while another document has that.
fn unused(store: &DocumentStore, name: &str) -> String {
    let (stem, end) = name.split_at(name.len() - notebook::SUFFIX.len());
    let mut names = std::iter::once(name.to_owned()).chain((2u64..).map(|n| format!("{stem}-{n}{end}")));
    names.find(|name| !store.documents.contains_key(name)).unwrap_or_default()
}
