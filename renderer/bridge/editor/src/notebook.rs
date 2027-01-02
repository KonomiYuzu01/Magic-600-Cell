//! The notebook behind a C interface of its own (ADR-D01.59; K2's package P7). The window reads and writes no `.6nb`: it opens
//! the bytes here, makes its edits here and takes the file's text from here, and [`c600_editor::notebook`] is the one reader
//! of the format.
//!
//! - **The handle** is a [`ShellNotebook`], apart from the editor's [`ShellEditor`](crate::ShellEditor): [`m6e_notebook_open`],
//!   [`m6e_notebook_edit`], [`m6e_notebook_text`] and [`m6e_notebook_close`], with [`m6e_notebook_answer`] and
//!   [`m6e_notebook_last_error`] for what they say. A file that does not read gives a handle too, which says the cell and the
//!   line, has no text and takes no edit, so nothing can write over that file from here.
//! - **The way back** stays on this side, by steps, and the window asks for one with `{"do":"back"}` or `{"do":"again"}`. An
//!   inverse given out as JSON would have to carry the members of a later build through the window; here a cell that comes
//!   back has every one of them.
//! - **A result is no step.** It comes from a run and not from the solver's hand, so `back` never takes one away and never
//!   brings an older one in the place of a newer. A cell that was removed comes back with the result that it had.
//! - **Positions** in a text are counted in UTF-16, as the window counts them, and places in the list from 0.
//!
//! Nothing here reads a file, runs a script or knows where the solve stands.

use std::collections::VecDeque;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::ptr;

use c600_digest::sha256_hex;
use c600_editor::notebook::{apply, read, write, Body, Cell, CellResult, Edit, Kind, Notebook, Problem};
use c600_kernel::json::{self, Value as Json};

use crate::{
    copy_text, invalid, text, utf8, Failure, M6E_E_INVALID_ARGUMENT, M6E_E_POISONED, M6E_E_REFUSED, M6E_E_RUNTIME,
    M6E_OK,
};

/// The version of the answers and of the edits.
pub const NOTEBOOK_VERSION: i64 = 1;
/// The steps that can be taken back; the oldest one goes first.
pub const MAX_STEPS: usize = 1_000;

/// A handle: one notebook, and the steps back and forth.
pub struct ShellNotebook {
    /// The notebook, or why its file does not read.
    held: Result<Notebook, Problem>,
    /// The edit that takes each step back, or forth again. What was typed in one stay is one edit too, so a step names each
    /// cell that it touched once.
    back: VecDeque<Edit>,
    again: Vec<Edit>,
    /// The cell whose text the newest step changed, while another change of it may join that step.
    joins: Option<String>,
    answer: String,
    /// The file as it was asked for last, until the next edit.
    file: Option<String>,
    error: String,
    poisoned: bool,
}

fn problem(problem: &Problem) -> Failure {
    let cell = problem.cell.map_or(Json::Null, int);
    let why = json::object([("cell", cell), ("line", int(problem.line)), ("why", text(problem.why.clone()))]);
    (M6E_E_REFUSED, why.canonical())
}

fn int(n: usize) -> Json {
    Json::Int(i64::try_from(n).unwrap_or(i64::MAX))
}

fn result_json(result: &CellResult) -> Json {
    json::object([
        ("text", text(result.text.clone())),
        ("value", text(result.value.clone())),
        ("step", Json::Int(i64::try_from(result.step).unwrap_or(i64::MAX))),
        ("state", text(result.state.clone())),
        ("source", text(result.source.clone())),
        ("run", text(result.run.clone())),
    ])
}

/// A cell as the window has it. `digest` is the SHA-256 of a script's text, which a run and a result name, and `known` is
/// false for a kind of a later build, whose members stay here.
fn cell_json(cell: &Cell) -> Json {
    let mut members = vec![("id", text(cell.id.clone())), ("kind", text(cell.kind()))];
    members.push(("known", Json::Bool(!matches!(cell.body, Body::Other { .. }))));
    match &cell.body {
        Body::Text { text: had } => members.push(("text", text(had.clone()))),
        Body::Script { module, text: had, result } => members.extend([
            ("module", text(module.clone())),
            ("text", text(had.clone())),
            ("digest", text(sha256_hex(had.as_bytes()))),
            ("result", result.as_ref().map_or(Json::Null, result_json)),
        ]),
        Body::Picture { name, sha256, bytes, caption } => members.extend([
            ("name", text(name.clone())),
            ("sha256", text(sha256.clone())),
            ("bytes", Json::Int(i64::try_from(*bytes).unwrap_or(i64::MAX))),
            ("caption", text(caption.clone())),
        ]),
        Body::Other { .. } => {}
    }
    Json::Object(members.into_iter().map(|(name, value)| (name.to_owned(), value)).collect())
}

/// The byte of `text` at the UTF-16 position `at`, or `None` past its end and between the two halves of a character.
fn byte_at(text: &str, at: usize) -> Option<usize> {
    let mut units = 0;
    for (byte, c) in text.char_indices() {
        if units >= at {
            return (units == at).then_some(byte);
        }
        units += c.len_utf16();
    }
    (units == at).then_some(text.len())
}

/// The members of an edit, each of which must be one that the edit has.
struct Asked<'a>(&'a Json);

impl<'a> Asked<'a> {
    fn only(&self, names: &[&str]) -> Result<(), Failure> {
        let Json::Object(fields) = self.0 else { return Err(invalid("an edit is one JSON object")) };
        match fields.keys().find(|name| *name != "do" && !names.contains(&name.as_str())) {
            Some(name) => Err(invalid(format!("this edit has no `{name}`"))),
            None => Ok(()),
        }
    }

    fn string(&self, name: &str) -> Result<&'a str, Failure> {
        self.0.get(name).and_then(Json::as_str).ok_or_else(|| invalid(format!("`{name}` is a text")))
    }

    fn string_or_empty(&self, name: &str) -> Result<String, Failure> {
        self.0.get(name).map_or(Ok(String::new()), |_| self.string(name).map(str::to_owned))
    }

    fn number(&self, name: &str) -> Result<u64, Failure> {
        match self.0.get(name) {
            Some(Json::Int(n)) => u64::try_from(*n).ok(),
            _ => None,
        }
        .ok_or_else(|| invalid(format!("`{name}` is a whole number from 0")))
    }

    fn place(&self, name: &str) -> Result<usize, Failure> {
        usize::try_from(self.number(name)?).map_err(|_| invalid(format!("`{name}` is out of range")))
    }

    fn flag(&self, name: &str) -> Result<bool, Failure> {
        match self.0.get(name) {
            None => Ok(false),
            Some(Json::Bool(is)) => Ok(*is),
            Some(_) => Err(invalid(format!("`{name}` is true or false"))),
        }
    }

    fn result(&self) -> Result<Option<CellResult>, Failure> {
        let of = match self.0.get("result") {
            Some(Json::Null) => return Ok(None),
            Some(of) => Asked(of),
            None => return Err(invalid("`result` is a result or null")),
        };
        of.only(&["text", "value", "step", "state", "source", "run"])?;
        Ok(Some(CellResult {
            text: of.string("text")?.to_owned(),
            value: of.string("value")?.to_owned(),
            step: of.number("step")?,
            state: of.string("state")?.to_owned(),
            source: of.string("source")?.to_owned(),
            run: of.string("run")?.to_owned(),
            extra: Vec::new(),
        }))
    }

    /// The body of a new cell.
    fn body(&self) -> Result<Body, Failure> {
        match self.string("kind")? {
            "text" => {
                self.only(&["at", "kind", "text"])?;
                Ok(Body::Text { text: self.string_or_empty("text")? })
            }
            "script" => {
                self.only(&["at", "kind", "text", "module"])?;
                let (module, text) = (self.string_or_empty("module")?, self.string_or_empty("text")?);
                Ok(Body::Script { module, text, result: None })
            }
            "picture" => {
                self.only(&["at", "kind", "name", "sha256", "bytes", "caption"])?;
                Ok(Body::Picture {
                    name: self.string("name")?.to_owned(),
                    sha256: self.string("sha256")?.to_owned(),
                    bytes: self.number("bytes")?,
                    caption: self.string_or_empty("caption")?,
                })
            }
            kind => Err(invalid(format!("`{kind}` is no kind of a new cell"))),
        }
    }
}

impl ShellNotebook {
    fn new(held: Result<Notebook, Problem>) -> ShellNotebook {
        ShellNotebook {
            held,
            back: VecDeque::new(),
            again: Vec::new(),
            joins: None,
            answer: String::new(),
            file: None,
            error: String::new(),
            poisoned: false,
        }
    }

    fn notebook(&self) -> Result<&Notebook, Failure> {
        self.held.as_ref().map_err(problem)
    }

    /// The whole notebook as its answer.
    fn tell(&mut self) -> Result<(), Failure> {
        let notebook = self.notebook()?;
        let answer = json::object([
            ("version", Json::Int(NOTEBOOK_VERSION)),
            ("title", text(notebook.title())),
            ("cells", Json::Array(notebook.cells().iter().map(cell_json).collect())),
            ("size", int(notebook.size())),
        ]);
        self.answer = answer.canonical();
        Ok(())
    }

    /// Makes `edit`, and says what it changed: the same as a list of what the window does to its own.
    fn make(&mut self, edit: Edit, changed: &mut Vec<Json>) -> Result<Edit, Failure> {
        let notebook = self.held.as_mut().map_err(|why| problem(why))?;
        let is = |name: &str| ("do", text(name));
        // A cell that goes is not there afterwards to be told, and one that moves has nothing new.
        let moves = match &edit {
            Edit::Title { title } => Some(json::object([is("title"), ("title", text(title.clone()))])),
            Edit::Remove { cell } => Some(json::object([is("remove"), ("cell", text(cell.clone()))])),
            Edit::Move { cell, to } => Some(json::object([is("move"), ("cell", text(cell.clone())), ("to", int(*to))])),
            _ => None,
        };
        let (name, id) = match &edit {
            Edit::Insert { cell, .. } => ("insert", cell.id.clone()),
            Edit::Text { cell, .. }
            | Edit::Kind { cell, .. }
            | Edit::Module { cell, .. }
            | Edit::Result { cell, .. }
            | Edit::Caption { cell, .. } => ("cell", cell.clone()),
            Edit::Title { .. } | Edit::Remove { .. } | Edit::Move { .. } => ("", String::new()),
        };
        let back = apply(notebook, edit).map_err(|why| problem(&why))?;
        self.file = None;
        changed.push(moves.unwrap_or_else(|| {
            let at = notebook.place(&id).expect("an edit that was made has its cell");
            json::object([is(name), ("at", int(at)), ("cell", cell_json(&notebook.cells()[at]))])
        }));
        Ok(back)
    }

    fn edit(&mut self, asked: &Asked<'_>) -> Result<(), Failure> {
        let what = asked.string("do")?;
        let (mut changed, mut joins) = (Vec::new(), None);
        match what {
            "back" | "again" => {
                asked.only(&[])?;
                self.notebook()?;
                let step = if what == "back" { self.back.pop_back() } else { self.again.pop() };
                let Some(step) = step else {
                    let why = if what == "back" { "there is no step back" } else { "there is no step forward" };
                    return Err(problem(&Problem { cell: None, line: 1, why: why.to_owned() }));
                };
                let made = self.make(step.clone(), &mut changed);
                // A step that was refused stays where it was.
                let to = if made.is_ok() == (what == "back") { Ok(&mut self.again) } else { Err(&mut self.back) };
                let (left, why) = made.map_or_else(|why| (step, Some(why)), |other| (other, None));
                match to {
                    Ok(again) => again.push(left),
                    Err(back) => back.push_back(left),
                }
                if let Some(why) = why {
                    return Err(why);
                }
            }
            "result" => {
                asked.only(&["cell", "result"])?;
                let edit = Edit::Result { cell: asked.string("cell")?.to_owned(), result: asked.result()? };
                self.make(edit, &mut changed)?;
                joins = self.joins.take();
            }
            _ => {
                let edit = self.solvers(what, asked)?;
                let cell = match &edit {
                    Edit::Text { cell, .. } => Some(cell.clone()),
                    _ => None,
                };
                let join = what == "text" && asked.flag("joins")? && cell == self.joins;
                let back = self.make(edit, &mut changed)?;
                self.again.clear();
                match self.back.pop_back_if(|_| join) {
                    Some(step) => {
                        let step = self.joined(step, back);
                        self.back.push_back(step);
                    }
                    None => self.back.push_back(back),
                }
                if self.back.len() > MAX_STEPS {
                    self.back.pop_front();
                }
                joins = cell;
            }
        }
        self.joins = joins;
        let size = self.notebook()?.size();
        let answer = json::object([
            ("version", Json::Int(NOTEBOOK_VERSION)),
            ("changed", Json::Array(changed)),
            ("size", int(size)),
            ("back", int(self.back.len())),
            ("again", int(self.again.len())),
        ]);
        self.answer = answer.canonical();
        Ok(())
    }

    /// The one edit that does `last` and then `step`, both of the text of one cell, which now has the text that `last` is for.
    /// It spans what both of them change and what lies between, so a stay never holds more than the cell's text once.
    fn joined(&self, step: Edit, last: Edit) -> Edit {
        let (Edit::Text { cell, start: from, end: to, text: mut was }, Edit::Text { start, end, text: before, .. }) =
            (step, last)
        else {
            unreachable!("only a change of a text joins a step, and only one of the same text");
        };
        let notebook = self.held.as_ref().expect("an edit was made just now");
        let at = notebook.place(&cell).expect("an edit that was made has its cell");
        let (Body::Text { text: now } | Body::Script { text: now, .. }) = &notebook.cells()[at].body else {
            unreachable!("a cell whose text was changed has one");
        };
        // `from` and `to` are places in the text that `last` gives back. What `step` leaves there beside them goes along.
        let (had, grows) = (start + before.len(), end - start);
        let between = |a: usize, b: usize| {
            let mut text = String::new();
            text.push_str(&now[a.min(start)..b.min(start)]);
            text.push_str(&before[a.clamp(start, had) - start..b.clamp(start, had) - start]);
            text.push_str(&now[a.max(had) - had + end..b.max(had) - had + end]);
            text
        };
        if start < from {
            was.insert_str(0, &between(start, from));
        }
        if had > to {
            was.push_str(&between(to, had));
        }
        Edit::Text { cell, start: from.min(start), end: to.max(had) - before.len() + grows, text: was }
    }

    /// The edit that the solver made, `what`.
    fn solvers(&self, what: &str, asked: &Asked<'_>) -> Result<Edit, Failure> {
        let notebook = self.notebook()?;
        let cell = || asked.string("cell").map(str::to_owned);
        match what {
            "title" => {
                asked.only(&["title"])?;
                Ok(Edit::Title { title: asked.string("title")?.to_owned() })
            }
            "insert" => {
                let body = asked.body()?;
                let cell = Cell { id: notebook.fresh_id(), body, extra: Vec::new() };
                Ok(Edit::Insert { at: asked.place("at")?, cell })
            }
            "remove" => {
                asked.only(&["cell"])?;
                Ok(Edit::Remove { cell: cell()? })
            }
            "move" => {
                asked.only(&["cell", "to"])?;
                Ok(Edit::Move { cell: cell()?, to: asked.place("to")? })
            }
            "text" => {
                asked.only(&["cell", "start", "end", "text", "joins"])?;
                let id = cell()?;
                let had = notebook.place(&id).map_or("", |at| match &notebook.cells()[at].body {
                    Body::Text { text } | Body::Script { text, .. } => text,
                    _ => "",
                });
                // A place that is not in the text stays one that is not, and `apply` says so.
                let byte = |name: &str| Ok::<_, Failure>(byte_at(had, asked.place(name)?).unwrap_or(usize::MAX));
                let (start, end) = (byte("start")?, byte("end")?);
                Ok(Edit::Text { cell: id, start, end, text: asked.string("text")?.to_owned() })
            }
            "kind" => {
                asked.only(&["cell", "to", "module"])?;
                let to = match asked.string("to")? {
                    "text" => Kind::Text,
                    "script" => Kind::Script { module: asked.string_or_empty("module")?, result: None },
                    other => return Err(invalid(format!("a cell does not become `{other}`"))),
                };
                let id = cell()?;
                // A script that is made one again would lose its result for nothing.
                let is = notebook.place(&id).map(|at| notebook.cells()[at].kind().to_owned());
                if is.as_deref() == Some(asked.string("to")?) {
                    return Err(problem(&Problem {
                        cell: None,
                        line: 1,
                        why: "it is of that kind already".to_owned(),
                    }));
                }
                Ok(Edit::Kind { cell: id, to })
            }
            "module" => {
                asked.only(&["cell", "module"])?;
                Ok(Edit::Module { cell: cell()?, module: asked.string("module")?.to_owned() })
            }
            "caption" => {
                asked.only(&["cell", "caption"])?;
                Ok(Edit::Caption { cell: cell()?, caption: asked.string("caption")?.to_owned() })
            }
            _ => Err(invalid(format!("`{what}` is no edit of a notebook"))),
        }
    }
}

/// # Safety
///
/// `handle` is null or a live handle that no other thread is using.
unsafe fn with_notebook(
    handle: *mut ShellNotebook,
    body: impl FnOnce(&mut ShellNotebook) -> Result<(), Failure>,
) -> i32 {
    // SAFETY: the caller's contract.
    let Some(held) = (unsafe { handle.as_mut() }) else {
        return M6E_E_INVALID_ARGUMENT;
    };
    if held.poisoned {
        return M6E_E_POISONED;
    }
    match catch_unwind(AssertUnwindSafe(|| body(&mut *held))) {
        Ok(Ok(())) => M6E_OK,
        Ok(Err((code, why))) => {
            held.error = why;
            code
        }
        Err(_) => {
            held.poisoned = true;
            held.error = "a call panicked; the handle only answers M6E_E_POISONED now".to_owned();
            M6E_E_POISONED
        }
    }
}

/// Opens the notebook whose file has `bytes` (`len` bytes). `*out` gets a handle, also for a file that does not read: then the
/// call answers [`M6E_E_REFUSED`], [`m6e_notebook_last_error`] gives `{"cell", "line", "why"}` (the cell from 1, or null, and
/// the line from 1), and every other call is refused with the same. [`m6e_notebook_answer`] gives `{"version", "title", "cells",
/// "size"}`, each cell as `{"id", "kind", "known"}` with its members: `text` of a text, `module`, `text`, `digest` and `result`
/// (`{"text", "value", "step", "state", "source", "run"}` or null) of a script, `name`, `sha256`, `bytes` and `caption` of a
/// picture, and nothing more of a kind that this build does not know.
///
/// # Safety
///
/// `bytes` is null with length 0 or points to its readable bytes; `out` points to a writable handle.
#[no_mangle]
pub unsafe extern "C" fn m6e_notebook_open(bytes: *const u8, len: usize, out: *mut *mut ShellNotebook) -> i32 {
    if out.is_null() {
        return M6E_E_INVALID_ARGUMENT;
    }
    // SAFETY: the contract.
    unsafe { out.write(ptr::null_mut()) };
    if bytes.is_null() && len != 0 {
        return M6E_E_INVALID_ARGUMENT;
    }
    // SAFETY: the contract.
    let bytes = if bytes.is_null() { &[] } else { unsafe { std::slice::from_raw_parts(bytes, len) } };
    let Ok(opened) = catch_unwind(|| ShellNotebook::new(read(bytes))) else { return M6E_E_RUNTIME };
    let handle = Box::into_raw(Box::new(opened));
    // SAFETY: the contract, and a handle that was made just now.
    unsafe {
        out.write(handle);
        with_notebook(handle, ShellNotebook::tell)
    }
}

/// Makes one edit, `edit` (UTF-8 JSON, `len` bytes), whole or not at all:
///
/// - `{"do":"title","title"}`, `{"do":"insert","at","kind":"text|script|picture",…}` with the members of that kind (an id is
///   made here), `{"do":"remove","cell"}`, `{"do":"move","cell","to"}` (`to` in the list of the others),
///   `{"do":"text","cell","start","end","text","joins"?}` with positions in UTF-16, `{"do":"kind","cell","to":"text|script",
///   "module"?}`, `{"do":"module","cell","module"}` and `{"do":"caption","cell","caption"}`: each is a step. With `joins`, a
///   change of the text that the last step changed belongs to that step.
/// - `{"do":"result","cell","result"}` gives a script the result of a run, or none with null. It is no step.
/// - `{"do":"back"}` and `{"do":"again"}` take one step back and forth.
///
/// [`m6e_notebook_answer`] gives `{"version", "changed", "size", "back", "again"}`: `changed` has what the window does to its own
/// list, in order, `{"do":"title","title"}`, `{"do":"insert","at","cell"}`, `{"do":"cell","at","cell"}`, `{"do":"remove","cell"}`
/// or `{"do":"move","cell","to"}`, with each cell as [`m6e_notebook_open`] gives it, and `back` and `again` are the steps that
/// there are. An edit that the notebook does not take answers [`M6E_E_REFUSED`] with `{"cell", "line", "why"}`, one that is no
/// edit [`M6E_E_INVALID_ARGUMENT`], and both change nothing.
///
/// # Safety
///
/// `handle` is a live handle that no other thread is using; `edit` points to its readable bytes.
#[no_mangle]
pub unsafe extern "C" fn m6e_notebook_edit(handle: *mut ShellNotebook, edit: *const u8, len: usize) -> i32 {
    // SAFETY: the contract.
    unsafe {
        with_notebook(handle, |held| {
            let edit = json::parse(utf8(edit, len, "edit")?.as_bytes());
            held.edit(&Asked(&edit.map_err(|_| invalid("an edit is one JSON object"))?))
        })
    }
}

/// The file of the notebook as it is now, NUL-terminated and sized as [`m6e_answer`](crate::m6e_answer) sizes its text. It has no
/// NUL of its own. A notebook that this program wrote and that no edit changed gives its bytes back.
///
/// # Safety
///
/// `handle` is a live handle that no other thread is using; `buffer` points to `capacity` writable bytes (or is null);
/// `out_size` is writable.
#[no_mangle]
pub unsafe extern "C" fn m6e_notebook_text(
    handle: *mut ShellNotebook,
    buffer: *mut u8,
    capacity: u32,
    out_size: *mut u32,
) -> i32 {
    if out_size.is_null() {
        return M6E_E_INVALID_ARGUMENT;
    }
    // SAFETY: the contract.
    let wrote = unsafe {
        with_notebook(handle, |held| {
            if held.file.is_none() {
                let file = write(held.notebook()?);
                held.file = Some(String::from_utf8(file).map_err(|_| (M6E_E_RUNTIME, "no UTF-8".to_owned()))?);
            }
            Ok(())
        })
    };
    // SAFETY: the contract.
    match unsafe { handle.as_ref() }.and_then(|held| held.file.as_ref()).filter(|_| wrote == M6E_OK) {
        // SAFETY: the contract.
        Some(file) => unsafe { copy_text(file, buffer, capacity, out_size) },
        None => wrote,
    }
}

/// The JSON answer of the last successful [`m6e_notebook_open`] or [`m6e_notebook_edit`], sized as [`m6e_answer`](crate::m6e_answer)
/// sizes its text.
///
/// # Safety
///
/// As [`m6e_notebook_text`].
#[no_mangle]
pub unsafe extern "C" fn m6e_notebook_answer(
    handle: *mut ShellNotebook,
    buffer: *mut u8,
    capacity: u32,
    out_size: *mut u32,
) -> i32 {
    // SAFETY: the contract.
    unsafe { told(handle, |held| &held.answer, buffer, capacity, out_size) }
}

/// Why the last call failed: `{"cell", "line", "why"}` after [`M6E_E_REFUSED`], otherwise plain text.
///
/// # Safety
///
/// As [`m6e_notebook_text`].
#[no_mangle]
pub unsafe extern "C" fn m6e_notebook_last_error(
    handle: *mut ShellNotebook,
    buffer: *mut u8,
    capacity: u32,
    out_size: *mut u32,
) -> i32 {
    // SAFETY: the contract.
    unsafe { told(handle, |held| &held.error, buffer, capacity, out_size) }
}

/// # Safety
///
/// As [`m6e_notebook_text`].
unsafe fn told(
    handle: *mut ShellNotebook,
    of: impl FnOnce(&ShellNotebook) -> &String,
    buffer: *mut u8,
    capacity: u32,
    out_size: *mut u32,
) -> i32 {
    if out_size.is_null() {
        return M6E_E_INVALID_ARGUMENT;
    }
    // SAFETY: the contract.
    match unsafe { handle.as_ref() } {
        // SAFETY: the contract.
        Some(held) => unsafe { copy_text(of(held), buffer, capacity, out_size) },
        None => M6E_E_INVALID_ARGUMENT,
    }
}

/// Frees the handle. What was not taken with [`m6e_notebook_text`] is gone with it.
///
/// # Safety
///
/// `handle` is null or a live handle that no other thread is using; it is not used again.
#[no_mangle]
pub unsafe extern "C" fn m6e_notebook_close(handle: *mut ShellNotebook) {
    if !handle.is_null() {
        // SAFETY: the contract; a panic in a destructor is not carried across the C boundary.
        let _ = catch_unwind(AssertUnwindSafe(|| drop(unsafe { Box::from_raw(handle) })));
    }
}
