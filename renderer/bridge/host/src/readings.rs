//! What the window reads of the open solve (K2 P4, draft): the pages of its two histories, what may be done with one entry,
//! its macro library, the macro that is chosen, and the three phases of the draft. The lists are the command layer's; the
//! window never makes one of its own from receipts.
//!
//! [`m6h_solve_read`] takes one request and writes one answer for [`crate::m6h_answer`]. It runs on the frame thread and
//! waits for nothing but a batch of keys in flight, as every reading of the session does. It mints no token, starts no job,
//! writes nothing to the journal and changes no history.
//!
//! | Request | `value` of the answer |
//! |---|---|
//! | `{"read": "history.page", "history", "limit", "before", "at"}` | [`CommandLayer::history_page`]'s page |
//! | `{"read": "history.action", "history", "at", "entry", "action"[, "move"]}` | [`CommandLayer::history_action`]'s answer |
//! | `{"read": "macro.library", "limit", "after", "at"}` | `{"macros": [macro, ...], "next"}` |
//! | `{"read": "macro.selected"}` | `{"macro", "refusal"}`, both null when none is chosen |
//! | `{"read": "draft.phases"}` | `{"phases": [phase, phase, phase]}` |
//!
//! ## An answer
//!
//! `{"version", "read", "request", "opening", "revision", "reading", "refused", "value"}`. `request` is the request as it
//! was read. `opening` names this opening of the solve, which no other one has, `revision` is the layer's revision
//! (session, epoch, head, digest and the rest), and `reading` is what a further page gives back as its `at`. Of `refused`,
//! `{"code", "message"}`, and `value` one is null: a reading that failed has no value, so it is never an empty list. A
//! request of another form, and a session that is not open, answer an error code and no answer.
//!
//! ## Pages
//!
//! `limit` is 1 to [`PAGE_LIMIT`], and a page of a history or of the library ends before [`PAGE_BYTES`], with at least one
//! row. The first page has null for its cursor (`before`, `after`) and for `at`. The next one gives back `next` and
//! `reading` of the page before. After any action in between, the answer is `KN5:stale.revision_changed`, and the window
//! starts at the first page again: no list goes on over a change.
//!
//! - A macro is `{"reference": {"record", "version"}, "name", "word": null | {"alphabet", "length", "literal"}, "refusal":
//!   null | {"code", "message"}}`. `reference` is what `macro.select` and `macro.add` take. `word` is null for a record that
//!   gives no macro, and `refusal` is what `macro.add` answers for this macro now. `next` is the last record of the page.
//! - A phase is `{"phase", "record", "parts", "turns", "letters", "refusal", "notice"}`: its parts in order, the number of
//!   its turns and the turns, or why it gives none. Parts or letters that are too long for an answer are null, and `notice`
//!   says so; no part is left out of a list.

use c600_command::layer::history::{PAGE_BYTES, PAGE_LIMIT};
use c600_command::macros::MACRO_PREFIX;
use c600_command::solving::DraftPhase;
use c600_command::{code, CommandLayer, Error, LibraryMacro, Store};
use c600_kernel::json::{self, Value};

use crate::services::stamped;
use crate::{utf8, with_host, Failure, ShellHost, M6H_E_INVALID_ARGUMENT, M6H_E_SESSION};

#[cfg(test)]
mod tests;

/// The version of this module's answers.
pub const READINGS_VERSION: i64 = 1;
/// The most bytes that the parts, and that the letters, of one phase take in an answer.
const PHASE_BYTES: usize = PAGE_BYTES / 8;
const LONG_PHASE: &str = "This phase is too long to list.";

fn text(value: &str) -> Value {
    Value::String(value.to_owned())
}

fn why(error: &Error) -> Value {
    json::object([("code", text(error.code)), ("message", text(&error.detail))])
}

fn number(value: u64) -> Value {
    Value::Int(value as i64)
}

fn invalid(what: &str) -> Failure {
    (M6H_E_INVALID_ARGUMENT, format!("the request {what}"))
}

/// The answer of `request` in `layer`, but for the opening, which the host knows. The layer is only mutable because a word
/// that `history.action` hands out is remembered as the layer's own ([`CommandLayer::history_action`]).
pub fn answer<S: Store>(layer: &mut CommandLayer<S>, request: &str) -> Result<Value, Failure> {
    let request = json::parse(request.as_bytes()).map_err(|_| invalid("is not JSON"))?;
    let mut fields = request.as_object().cloned().ok_or_else(|| invalid("is not an object"))?;
    let read = fields.remove("read").and_then(|read| read.as_str().map(str::to_owned));
    let read = read.ok_or_else(|| invalid("names no reading"))?;
    let bare = fields.is_empty();
    let asked = Value::Object(fields);
    let value = match read.as_str() {
        "history.page" => layer.history_page(&asked),
        "history.action" => layer.history_action(&asked),
        "macro.library" => library(layer, &asked),
        "macro.selected" if bare => Ok(selected(layer)),
        "draft.phases" if bare => Ok(phases(layer)),
        "macro.selected" | "draft.phases" => return Err(invalid("takes no arguments")),
        _ => return Err(invalid("names an unknown reading")),
    };
    let (refused, value) = match value {
        Ok(value) => (Value::Null, value),
        Err(error) => (why(&error), Value::Null),
    };
    Ok(json::object([
        ("version", Value::Int(READINGS_VERSION)),
        ("read", text(&read)),
        ("request", request),
        ("revision", layer.revision().to_json()),
        ("reading", layer.reading()),
        ("refused", refused),
        ("value", value),
    ]))
}

fn library<S: Store>(layer: &CommandLayer<S>, asked: &Value) -> Result<Value, Error> {
    let form =
        || Error::new(code::ARGUMENT_FORM, "a page of the library takes a limit, a macro to go on after and a reading");
    let fields = asked.as_object().filter(|fields| fields.len() == 3).ok_or_else(form)?;
    let limit = fields.get("limit").and_then(Value::as_i64).filter(|n| (1..=PAGE_LIMIT as i64).contains(n));
    let limit = limit.ok_or_else(form)? as usize;
    let after = match (fields.get("after").ok_or_else(form)?, fields.get("at").ok_or_else(form)?) {
        (Value::Null, Value::Null) => None,
        (Value::String(after), at) => {
            layer.check_reading(at)?;
            if !after.starts_with(MACRO_PREFIX) || layer.record(after).is_none() {
                return Err(Error::new(code::REVISION_GONE, "no such macro in the library"));
            }
            Some(after.as_str())
        }
        _ => return Err(form()),
    };
    let (mut rows, mut bytes, mut last) = (Vec::new(), 0, Value::Null);
    let mut held = layer.macro_library_after(after).peekable();
    while let Some(held) = held.next_if(|_| rows.len() < limit) {
        let (row, record) = (macro_json(&held), Value::String(held.reference.record));
        bytes += row.canonical().len() + 1;
        // The fields' names, the brackets and a cursor after this row.
        if !rows.is_empty() && bytes + record.canonical().len() + 32 > PAGE_BYTES {
            return Ok(json::object([("macros", Value::Array(rows)), ("next", last)]));
        }
        rows.push(row);
        last = record;
    }
    let next = if held.peek().is_some() { last } else { Value::Null };
    Ok(json::object([("macros", Value::Array(rows)), ("next", next)]))
}

fn macro_json(held: &LibraryMacro) -> Value {
    let word = held.word.as_ref().map_or(Value::Null, |word| {
        json::object([
            ("alphabet", text(word.alphabet.name())),
            ("length", number(word.length)),
            ("literal", text(&word.literal)),
        ])
    });
    json::object([
        ("reference", held.reference.to_json()),
        ("name", text(&held.name)),
        ("word", word),
        ("refusal", held.refusal.as_ref().map_or(Value::Null, why)),
    ])
}

fn selected<S: Store>(layer: &CommandLayer<S>) -> Value {
    let (held, refusal) = match layer.selected_macro() {
        None => (Value::Null, Value::Null),
        Some(Ok(held)) => (macro_json(&held), Value::Null),
        Some(Err(gone)) => (Value::Null, why(&gone)),
    };
    json::object([("macro", held), ("refusal", refusal)])
}

fn phases<S: Store>(layer: &CommandLayer<S>) -> Value {
    json::object([("phases", Value::Array(layer.draft_phases().into_iter().map(phase_json).collect()))])
}

fn phase_json(phase: DraftPhase) -> Value {
    // A letter takes two bytes at least, with its comma.
    let letters = |letters: &[i64]| {
        let short = letters.len() <= PHASE_BYTES / 2;
        short.then(|| Value::Array(letters.iter().copied().map(Value::Int).collect()))
    };
    let fits = |value: &Value| value.canonical().len() <= PHASE_BYTES;
    let parts = Some(Value::Array(phase.parts)).filter(fits);
    let (turns, word, refusal) = match &phase.word {
        Ok(word) => (number(word.len() as u64), letters(word).filter(fits), Value::Null),
        Err(error) => (Value::Null, None, why(error)),
    };
    let long = parts.is_none() || (word.is_none() && phase.word.is_ok());
    json::object([
        ("phase", text(phase.phase)),
        ("record", text(phase.record)),
        ("parts", parts.unwrap_or(Value::Null)),
        ("turns", turns),
        ("letters", word.unwrap_or(Value::Null)),
        ("refusal", refusal),
        ("notice", if long { text(LONG_PHASE) } else { Value::Null }),
    ])
}

/// Reads the open solve: `request` (UTF-8, `request_len` bytes) is one of the module's requests, and
/// [`crate::m6h_answer`] gives its answer. A request of another form answers [`M6H_E_INVALID_ARGUMENT`], and no open
/// session [`M6H_E_SESSION`]; [`crate::m6h_last_error`] says why, and the answer of the call before stays.
///
/// # Safety
///
/// `handle` is a live handle that no other thread is using; `request` points to its readable bytes.
#[no_mangle]
pub unsafe extern "C" fn m6h_solve_read(handle: *mut ShellHost, request: *const u8, request_len: usize) -> i32 {
    // SAFETY: the contract.
    unsafe {
        with_host(handle, |shell| {
            let request = utf8(request, request_len, "request")?;
            let layer = shell.turns_read()?.layer().map_err(|error| (M6H_E_SESSION, error))?;
            let answer = answer(layer, request)?;
            shell.answer = stamped(answer, &shell.opening).canonical();
            Ok(())
        })
    }
}
