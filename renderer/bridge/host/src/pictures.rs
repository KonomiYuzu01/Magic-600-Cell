//! The pictures of a notebook for the window (package P7-H3): the bytes of one that a cell names, and a new one with its cell.
//!
//! Both are asked for on the frame's thread and answered beside it. A picture has up to 16 MiB, so nothing here reads, writes,
//! hashes or copies one on that thread: its bytes are in an object of their own ([`M6hPicture`]), which the window makes and
//! looks into on any thread.
//!
//! ## What must never happen
//!
//! - **The picture of another notebook or of another version is shown.** A request names the opening of the session, the
//!   document with the number of its opening, and the name and the digest that the cell has. Only bytes with this digest are
//!   handed out, and only while this opening of the notebook is open.
//! - **A picture is lost because the notebook was saved or edited meanwhile.** The cell is made for one text. When the notebook
//!   has another one by then, or another file, it is made again for that one, until it stands in the text or is refused with its
//!   reason.
//! - **A name leads out of the notebook's folder.** The session reads and writes only under a picture's plain name, in the
//!   folder beside the notebook and in its own ([`c600_session::documents::SharedDocuments::add_picture`]).
//! - **A request is dropped without a word.** Each one has a ticket, and [`m6h_picture_take`] answers each ticket once, also
//!   after the session or the notebook was closed.
//!
//! ## The requests
//!
//! [`m6h_picture_read`] takes `{"opening", "document", "number", "name", "sha256"}`. `opening`, `document` and `number` are
//! those of the document's object ([`crate::services`]), `name` and `sha256` those of the cell.
//!
//! [`m6h_picture_add`] takes `{"opening", "document", "number", "name", "caption", "after"}` and the picture. `name` is the one
//! that its file gets beside the notebook, with one of the endings `.png`, `.jpg`, `.jpeg`, `.webp` and `.bmp`; while that is
//! taken it gets a number (`ring-2.png`). `after` is the id of the cell that the new one follows. With null it is the first
//! cell, and it comes last when that cell is gone by then.
//!
//! They are worked off in their order. One that is not of this form is refused at once and has no ticket. Every other refusal
//! comes as the answer to its ticket.
//!
//! ## The answer of [`m6h_picture_take`]
//!
//! `{"version", "ticket", "waits"}`, and nothing more with null as `ticket`: no answer is ready. `waits` says that there are
//! requests whose answer is still to come, or is ready. The window asks in every frame as long as it is true, and may ask
//! several times in one. With a ticket there are `of` (`read` or `add`), the request's `document`, `number` and `name`, and
//! `code` and `message`, which are null or say why it was refused. The further fields are null then.
//!
//! - **A read** has `sha256`, the request's; `state`; `bytes`, how many; and `kind`. The state is `whole`, `changed` (another
//!   picture has its name on the disk), `missing` or `unread`. Only for `whole` there are bytes, in the object that the call
//!   hands out. The window decodes them by `kind` (`png`, `jpeg`, `webp` or `bmp`), which is that of the bytes, whatever the
//!   name ends with, or null when they are none of these.
//! - **An add** has `edited`, the answer of an edit of the document ([`crate::services::m6h_edit_document_on`]) with its new
//!   `edit` and `sha256`; `cell`, the new cell as the text has it, `{"id", "kind", "name", "sha256", "bytes", "caption"}`; and
//!   `at`, its place in the list from 0. This is the act's receipt: as for every edit of a text there is none in
//!   [`crate::results`]. The window reads the new text with [`crate::services::m6h_document`].
//!
//! The cell comes into the text in the call itself and at no other time. A window that has typed text of this notebook which the
//! host does not have sends that before it, or its edit is stale afterwards. To put several pictures in, one after the other,
//! it asks for the next one when it has the cell of the last, and gives that one's id as `after`.
//!
//! What an add is refused with: `KN5:input.argument_form` for bytes that are none of the four kinds, for none or more than
//! 16 MiB, for a name that is no picture's, for a notebook that has no room for the cell, and for one that is closed;
//! `KN5:input.confirmation_required` when the notebook's file has another text by now and the solver has to choose first
//! ([`crate::services::m6h_choose_document_on`]); `KN4:resource_limit.disk_full` when it cannot be written. Of either request:
//! `KN5:stale.revision_changed` when another session or none is open now, or the notebook was closed meanwhile;
//! and `KN7:busy.lane_full` when 64 wait already. The text is as it was then.
//!
//! A picture is not decoded here: that its bytes are whole is for the window to see. One whose add has no answer yet is in no
//! text, and the end of the session drops it. So an exit waits until `waits` is false.

use std::collections::VecDeque;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::mpsc::TryRecvError;
use std::sync::Arc;

use c600_command::{code, Error};
use c600_kernel::json::{self, Value};
use c600_session::documents::{
    DocumentWorker, NewPicture, PictureCell, PictureState, SharedDocuments, MAX_PICTURE_BYTES,
};

use crate::computing::Worker;
use crate::services::{shared_documents, stamped, text, SERVICES_VERSION};
use crate::{utf8, with_host, Failure, ShellHost, WorkerWatch, M6H_E_INVALID_ARGUMENT, M6H_E_SESSION, M6H_OK};

/// The version of this module's answers.
const VERSION: i64 = 1;
/// How many requests may wait for the worker.
const WAITING: usize = 64;
/// How many the worker has, done ones included until they are taken: so many pictures are in memory at most.
const AHEAD: usize = 4;

/// The bytes of one picture, for the window and the host to share. It never changes.
pub struct M6hPicture(Arc<Held>);

struct Held {
    bytes: Vec<u8>,
    /// How many bytes it has, also where they are too many to be kept.
    size: u64,
    kind: Option<&'static str>,
}

impl M6hPicture {
    fn of(bytes: Vec<u8>) -> M6hPicture {
        let (size, kind) = (bytes.len() as u64, kind(&bytes));
        M6hPicture(Arc::new(Held { bytes, size, kind }))
    }
}

/// Which picture `bytes` begin.
fn kind(bytes: &[u8]) -> Option<&'static str> {
    match bytes {
        [0x89, b'P', b'N', b'G', b'\r', b'\n', 0x1a, b'\n', ..] => Some("png"),
        [0xff, 0xd8, 0xff, ..] => Some("jpeg"),
        [b'R', b'I', b'F', b'F', _, _, _, _, b'W', b'E', b'B', b'P', ..] => Some("webp"),
        // Two letters are little, so the four bytes that every writer leaves zero and the size of the header count too.
        [b'B', b'M', _, _, _, _, 0, 0, 0, 0, _, _, _, _, 12 | 40 | 52 | 56 | 64 | 108 | 124, 0, 0, 0, ..] => {
            Some("bmp")
        }
        _ => None,
    }
}

/// One request, as it was asked for.
struct Asked {
    ticket: u64,
    opening: String,
    document: String,
    number: u64,
    name: String,
    of: Of,
}

enum Of {
    Read { sha256: String },
    Add { caption: String, after: Option<String>, picture: Arc<Held> },
}

impl Asked {
    fn adds(&self) -> bool {
        matches!(self.of, Of::Add { .. })
    }
}

/// What the worker made of a request.
enum Made {
    Read(PictureState, Option<M6hPicture>),
    Cell(Box<PictureCell>),
}

type Done = Result<Made, Error>;

/// Does `asked` on the worker's thread.
fn make(asked: &Asked, mut documents: DocumentWorker) -> Done {
    let document = (&*asked.document, asked.number);
    match &asked.of {
        Of::Read { sha256 } => {
            let (state, bytes) = documents.picture(document, &asked.name, sha256)?;
            Ok(Made::Read(state, (state == PictureState::Whole).then(|| M6hPicture::of(bytes))))
        }
        Of::Add { caption, after, picture } => {
            let refused = |why: String| Err(Error::new(code::ARGUMENT_FORM, why));
            if picture.size > MAX_PICTURE_BYTES {
                let most = MAX_PICTURE_BYTES >> 20;
                return refused(format!("the picture has {} bytes, and it may have {most} MiB", picture.size));
            }
            if picture.size > 0 && picture.kind.is_none() {
                return refused("this is not a PNG, JPEG, WebP or BMP picture".to_owned());
            }
            let new = NewPicture { name: &asked.name, caption, after: after.as_deref(), bytes: &picture.bytes };
            documents.picture_cell(document, &new).map(Box::new).map(Made::Cell)
        }
    }
}

/// The requests of one handle: at most [`AHEAD`] are with the worker or done, the others wait in their order.
#[derive(Default)]
pub(crate) struct Pictures {
    last: u64,
    waits: VecDeque<Arc<Asked>>,
    /// Those with the worker, which gives them back in this order.
    runs: VecDeque<Arc<Asked>>,
    done: VecDeque<(Arc<Asked>, Done)>,
    worker: Option<Worker<(Arc<Asked>, DocumentWorker), Done>>,
    pub(crate) watch: Option<WorkerWatch>,
}

impl Pictures {
    /// Takes in what the worker finished.
    fn collect(&mut self) {
        while let Some(worker) = self.worker.as_ref().filter(|_| !self.runs.is_empty()) {
            match worker.done.try_recv() {
                Ok(done) => self.done.extend(self.runs.pop_front().map(|asked| (asked, done))),
                Err(TryRecvError::Empty) => return,
                Err(TryRecvError::Disconnected) => {
                    self.worker = None;
                    self.done.extend(self.runs.drain(..).map(|asked| (asked, Err(lost()))));
                }
            }
        }
    }

    /// Hands the next requests to the worker, for the session that is open now.
    fn begin(&mut self, opening: &str, documents: &Result<SharedDocuments, Error>) {
        while self.runs.len() + self.done.len() < AHEAD {
            // A cell that is made for the text before another one comes in is made twice, and would change their order.
            let adds = self.runs.iter().chain(self.done.iter().map(|(asked, _)| asked)).any(|asked| asked.adds());
            if self.waits.front().is_none_or(|next| next.adds() && adds) {
                return;
            }
            let Some(asked) = self.waits.pop_front() else { return };
            let worker = match documents {
                _ if asked.opening != opening => Err(another()),
                Ok(documents) => Ok(documents.worker(Arc::default())),
                Err(why) => Err(why.clone()),
            };
            let sent = worker.and_then(|documents| self.send(asked.clone(), documents).then_some(()).ok_or_else(lost));
            match sent {
                Ok(()) => self.runs.push_back(asked),
                Err(why) => self.done.push_back((asked, Err(why))),
            }
        }
    }

    fn send(&mut self, asked: Arc<Asked>, documents: DocumentWorker) -> bool {
        let watch = self.watch.clone();
        let work = move |(asked, documents): (Arc<Asked>, DocumentWorker)| {
            let run = || {
                watch.iter().for_each(|watch| watch());
                make(&asked, documents)
            };
            catch_unwind(AssertUnwindSafe(run)).unwrap_or_else(|_| Err(lost()))
        };
        self.worker = self.worker.take().or_else(|| Worker::start("c600-shell-pictures", work));
        self.worker.as_ref().is_some_and(|worker| worker.submit((asked, documents)).is_ok())
    }

    fn waits(&self) -> bool {
        !(self.waits.is_empty() && self.runs.is_empty() && self.done.is_empty())
    }
}

fn lost() -> Error {
    Error::new(code::ENGINE_LOST, "the program could not do this beside the window; try again")
}

fn another() -> Error {
    Error::new(code::REVISION_CHANGED, "another solve is open now")
}

/// The session's documents, or why it has none; `None` while it is with the keys, which the frame does not wait for.
fn now(shell: &mut ShellHost) -> Result<Option<Result<SharedDocuments, Error>>, Failure> {
    if !shell.settle_keys(crate::keys::Wait::No)? {
        return Ok(None);
    }
    Ok(Some(shared_documents(shell.turns.as_mut())))
}

/// Takes a request on and begins with it where the worker has room.
fn ask(shell: &mut ShellHost, request: (String, String, u64, String), of: Of) -> Result<u64, Failure> {
    let now = now(shell)?;
    if now.is_some() && shell.turns.is_none() {
        return Err((M6H_E_SESSION, "no session is open".to_owned()));
    }
    let (opening, document, number, name) = request;
    let pictures = &mut shell.pictures;
    pictures.last += 1;
    let asked = Arc::new(Asked { ticket: pictures.last, opening, document, number, name, of });
    if pictures.waits.len() < WAITING {
        pictures.waits.push_back(asked);
    } else {
        let why = format!("{WAITING} pictures wait already; try again when they are there");
        pictures.done.push_back((asked, Err(Error::new(code::LANE_FULL, why))));
    }
    if let Some(documents) = now {
        pictures.collect();
        pictures.begin(&shell.opening, &documents);
    }
    Ok(shell.pictures.last)
}

/// The next answer, as [`m6h_picture_take`] gives it, with the picture of a read.
fn take(shell: &mut ShellHost) -> Result<(Value, Option<M6hPicture>), Failure> {
    let now = now(shell)?;
    let pictures = &mut shell.pictures;
    pictures.collect();
    let mut told = None;
    if let Some(documents) = now {
        pictures.begin(&shell.opening, &documents);
        while let Some((asked, done)) = pictures.done.pop_front() {
            match land(&shell.opening, &documents, &asked, done) {
                Some(answer) => {
                    told = Some((asked, answer));
                    break;
                }
                // The notebook has another text than the cell was made for.
                None => pictures.waits.push_front(asked),
            }
        }
    }
    let waits = Value::Bool(pictures.waits());
    let Some((asked, answer)) = told else {
        return Ok((object(vec![("ticket", Value::Null), ("waits", waits)]), None));
    };
    let (why, fields, picture) = match answer {
        Ok((fields, picture)) => ((Value::Null, Value::Null), fields, picture),
        Err(error) => ((text(error.code), text(&error.detail)), Vec::new(), None),
    };
    let (of, names): (_, &[&str]) = match asked.of {
        Of::Read { .. } => ("read", &["state", "bytes", "kind"]),
        Of::Add { .. } => ("add", &["edited", "cell", "at"]),
    };
    let mut all: Vec<_> = names.iter().map(|name| (*name, Value::Null)).collect();
    all.extend([
        ("ticket", Value::Int(asked.ticket as i64)),
        ("waits", waits),
        ("of", text(of)),
        ("document", text(&asked.document)),
        ("number", Value::Int(asked.number as i64)),
        ("name", text(&asked.name)),
        ("code", why.0),
        ("message", why.1),
    ]);
    if let Of::Read { sha256 } = &asked.of {
        all.push(("sha256", text(sha256)));
    }
    all.extend(fields);
    Ok((object(all), picture))
}

/// `fields` with this module's version; of two with one name the later one counts.
fn object(fields: Vec<(&'static str, Value)>) -> Value {
    let all = [("version", Value::Int(VERSION))].into_iter().chain(fields);
    Value::Object(all.map(|(name, value)| (name.to_owned(), value)).collect())
}

type Landed = Result<(Vec<(&'static str, Value)>, Option<M6hPicture>), Error>;

/// Looks whether the request is still of what is open, and puts a new cell into its text. `None` says that the cell is to be
/// made again, for the text that the notebook has now.
fn land(opening: &str, documents: &Result<SharedDocuments, Error>, asked: &Asked, done: Done) -> Option<Landed> {
    let open = |documents: &SharedDocuments| {
        let number = documents.with(|store| store.mark(&asked.document)?.get("number")?.as_i64());
        number == Some(asked.number as i64)
    };
    let documents = match documents {
        _ if asked.opening != opening => return Some(Err(another())),
        Err(why) => return Some(Err(why.clone())),
        Ok(documents) => documents,
    };
    let made = match done {
        Ok(_) if !open(documents) => {
            return Some(Err(Error::new(code::REVISION_CHANGED, "the notebook was closed meanwhile")))
        }
        Ok(made) => made,
        Err(why) => return Some(Err(why)),
    };
    match made {
        Made::Read(state, picture) => {
            let held = picture.as_ref().map(|picture| &picture.0);
            let bytes = held.map_or(Value::Null, |held| Value::Int(held.size as i64));
            let kind = held.and_then(|held| held.kind).map_or(Value::Null, text);
            Some(Ok((vec![("state", text(state.name())), ("bytes", bytes), ("kind", kind)], picture)))
        }
        Made::Cell(cell) => match documents.with(|store| store.put_picture_cell(&cell)) {
            Ok(None) => None,
            Ok(Some(edited)) => {
                let mut edited = stamped(edited, opening);
                if let Value::Object(fields) = &mut edited {
                    fields.insert("version".to_owned(), Value::Int(SERVICES_VERSION));
                }
                let at = Value::Int(cell.at as i64);
                Some(Ok((vec![("edited", edited), ("cell", cell.cell.clone()), ("at", at)], None)))
            }
            Err(why) => Some(Err(why)),
        },
    }
}

/// The fields of a request, which has those that are `named` and no other one.
struct Form(Value);

impl Form {
    fn read(request: &str, named: &[&str]) -> Result<Form, Failure> {
        let value = json::parse(request.as_bytes()).map_err(|_| Form::bad())?;
        let is = |all: &std::collections::BTreeMap<String, Value>| {
            all.len() == named.len() && named.iter().all(|name| all.contains_key(*name))
        };
        value.as_object().is_some_and(is).then_some(Form(value)).ok_or_else(Form::bad)
    }

    fn bad() -> Failure {
        (M6H_E_INVALID_ARGUMENT, "this is no request about a picture of a notebook".to_owned())
    }

    fn text(&self, name: &str) -> Result<String, Failure> {
        self.0.get(name).and_then(Value::as_str).map(str::to_owned).ok_or_else(Form::bad)
    }

    /// What both requests begin with: the opening, the document with its number, and the picture's name.
    fn of(&self) -> Result<(String, String, u64, String), Failure> {
        let number = self.0.get("number").and_then(Value::as_i64).filter(|number| *number > 0).ok_or_else(Form::bad)?;
        Ok((self.text("opening")?, self.text("document")?, number as u64, self.text("name")?))
    }
}

/// Makes an object of the `len` bytes of a picture, which it copies. It looks only at how they begin, and refuses nothing:
/// [`m6h_picture_add`] answers for bytes that are no picture, and more than 16 MiB are not copied.
///
/// # Safety
///
/// `bytes` points to `len` readable bytes, or is null with a `len` of 0, and `out` is writable. The call has no handle and may
/// come from any thread. The object is freed with [`m6h_picture_free`].
#[no_mangle]
pub unsafe extern "C" fn m6h_picture_new(bytes: *const u8, len: usize, out: *mut *mut M6hPicture) -> i32 {
    if out.is_null() {
        return M6H_E_INVALID_ARGUMENT;
    }
    // SAFETY: the caller's contract.
    unsafe { out.write(std::ptr::null_mut()) };
    if bytes.is_null() && len != 0 {
        return M6H_E_INVALID_ARGUMENT;
    }
    let made = match len as u64 {
        0 => M6hPicture::of(Vec::new()),
        // SAFETY: the caller's contract.
        size if size <= MAX_PICTURE_BYTES => M6hPicture::of(unsafe { std::slice::from_raw_parts(bytes, len) }.to_vec()),
        size => M6hPicture(Arc::new(Held { bytes: Vec::new(), size, kind: None })),
    };
    // SAFETY: the caller's contract.
    unsafe { out.write(Box::into_raw(Box::new(made))) };
    M6H_OK
}

/// The bytes of a picture, which stand there until it is freed.
///
/// # Safety
///
/// `picture` is a live object and both outputs are writable. Any thread may call, several at once.
#[no_mangle]
pub unsafe extern "C" fn m6h_picture_bytes(
    picture: *const M6hPicture,
    out_bytes: *mut *const u8,
    out_len: *mut usize,
) -> i32 {
    // SAFETY: the caller's contract.
    let (Some(picture), false, false) = (unsafe { picture.as_ref() }, out_bytes.is_null(), out_len.is_null()) else {
        return M6H_E_INVALID_ARGUMENT;
    };
    // SAFETY: the caller's contract.
    unsafe {
        out_bytes.write(picture.0.bytes.as_ptr());
        out_len.write(picture.0.bytes.len());
    }
    M6H_OK
}

/// Frees a picture, from any thread; null does nothing. A request that has it goes on.
///
/// # Safety
///
/// `picture` is null or an object of [`m6h_picture_new`] or [`m6h_picture_take`] that is not used again.
#[no_mangle]
pub unsafe extern "C" fn m6h_picture_free(picture: *mut M6hPicture) {
    if !picture.is_null() {
        // SAFETY: the caller's contract.
        drop(unsafe { Box::from_raw(picture) });
    }
}

/// Asks for a picture that a cell of an open notebook names; the module's text has the request. It waits for nothing.
/// `out_ticket` gets the number under which [`m6h_picture_take`] answers.
///
/// # Safety
///
/// `handle` is a live handle that no other thread is using, `request` points to `len` readable bytes and `out_ticket` is
/// writable.
#[no_mangle]
pub unsafe extern "C" fn m6h_picture_read(
    handle: *mut ShellHost,
    request: *const u8,
    len: usize,
    out_ticket: *mut u64,
) -> i32 {
    if out_ticket.is_null() {
        return M6H_E_INVALID_ARGUMENT;
    }
    // SAFETY: the caller's contract.
    unsafe {
        out_ticket.write(0);
        with_host(handle, |shell| {
            let form =
                Form::read(utf8(request, len, "request")?, &["opening", "document", "number", "name", "sha256"])?;
            let sha256 = form.text("sha256")?;
            if sha256.len() != 64 || !sha256.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')) {
                return Err(Form::bad());
            }
            out_ticket.write(ask(shell, form.of()?, Of::Read { sha256 })?);
            Ok(())
        })
    }
}

/// Asks for a picture to be put into an open notebook with a cell of its own; the module's text has the request. It waits for
/// nothing and keeps what it needs of `picture`, which stays the caller's to free. `out_ticket` gets the number under which
/// [`m6h_picture_take`] answers.
///
/// # Safety
///
/// `handle` is a live handle that no other thread is using, `request` points to `len` readable bytes, `picture` is a live
/// object and `out_ticket` is writable.
#[no_mangle]
pub unsafe extern "C" fn m6h_picture_add(
    handle: *mut ShellHost,
    request: *const u8,
    len: usize,
    picture: *const M6hPicture,
    out_ticket: *mut u64,
) -> i32 {
    if out_ticket.is_null() {
        return M6H_E_INVALID_ARGUMENT;
    }
    // SAFETY: the caller's contract.
    unsafe {
        out_ticket.write(0);
        with_host(handle, |shell| {
            let names = ["opening", "document", "number", "name", "caption", "after"];
            let form = Form::read(utf8(request, len, "request")?, &names)?;
            let after = match form.0.get("after") {
                Some(Value::Null) => None,
                _ => Some(form.text("after")?),
            };
            let picture = picture.as_ref().ok_or_else(Form::bad)?.0.clone();
            let of = Of::Add { caption: form.text("caption")?, after, picture };
            out_ticket.write(ask(shell, form.of()?, of)?);
            Ok(())
        })
    }
}

/// The next answer to a request about a picture, through [`crate::m6h_answer`] as the module's text describes it. `out` gets the
/// bytes of a picture that is whole, for the caller to free, and null otherwise. The cell of a new picture comes into the
/// notebook's text in this call. It waits for nothing and answers without a session too.
///
/// # Safety
///
/// `handle` is a live handle that no other thread is using, and `out` is writable.
#[no_mangle]
pub unsafe extern "C" fn m6h_picture_take(handle: *mut ShellHost, out: *mut *mut M6hPicture) -> i32 {
    if out.is_null() {
        return M6H_E_INVALID_ARGUMENT;
    }
    // SAFETY: the caller's contract.
    unsafe {
        out.write(std::ptr::null_mut());
        with_host(handle, |shell| {
            let (answer, picture) = take(shell)?;
            shell.answer = answer.canonical();
            if let Some(picture) = picture {
                out.write(Box::into_raw(Box::new(picture)));
            }
            Ok(())
        })
    }
}
