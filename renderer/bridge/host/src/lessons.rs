//! The back end of the lessons (K2, wiring round 2, W9; draft): the start of each level of the main line ([`start`]), the
//! check of what was done in its practice copy ([`deeds`]), and the levels that the solver passed, which lie with their
//! settings ([`c600_overlay::marks`]). Its must-never cases, the readings that its clauses leave open and what the window
//! has to do stand in `docs/progress/1.0/wiring-2/W9.md`.
//!
//! The window asks by one call, [`m6h_lesson`]. Neither question changes the open solve or its journal.

pub mod deeds;
pub mod start;
pub mod table;

use c600_kernel::json::{self, Value};

use crate::{utf8, with_host, Failure, ShellHost, M6H_E_INVALID_ARGUMENT, M6H_E_SESSION};
use deeds::{Copy, Point, Refused};
use table::{lessons, Ask, Deed, Lesson};

const VERSION: i64 = 1;

fn text(value: &str) -> Value {
    Value::String(value.to_owned())
}

/// The level whose start the open practice copy has, and how many actions made the copy.
fn here(shell: &mut ShellHost) -> Option<(&'static Lesson, u64)> {
    let start = shell.lifecycle.practice()?;
    let layer = shell.turns_read().ok()?.layer().ok()?;
    let mut copy = Copy { layer, start, refused: Vec::new(), stopped: Vec::new(), gave_key: false };
    let digest = copy.state(0).ok()?.digest().to_owned();
    lessons().lessons.iter().find(|lesson| lesson.digest == digest).map(|lesson| (lesson, start))
}

fn marks(shell: &mut ShellHost) -> Value {
    let (fault, line) = (shell.marks.fault().map(text), shell.marks.take_line());
    json::object([
        ("lasting", Value::Bool(fault.is_none())),
        ("fault", fault.unwrap_or(Value::Null)),
        ("line", line.as_deref().map_or(Value::Null, text)),
    ])
}

fn asked(ask: &Ask) -> Value {
    json::object([("name", text(&ask.name)), ("form", text(&ask.form)), ("words", text(&ask.words))])
}

/// The ladder's main line with the marks of the solver.
fn list(shell: &mut ShellHost) -> Value {
    let open = here(shell).map_or(Value::Null, |(lesson, _)| text(&lesson.level));
    let passed = shell.marks.passed().clone();
    let level = |name: &String| {
        let lesson = lessons().level(name).expect("a part holds levels of the lessons");
        json::object([
            ("level", text(&lesson.level)),
            ("start", text(&lesson.start)),
            ("task", text(&lesson.task)),
            ("asks", Value::Array(lesson.asks.iter().map(asked).collect())),
            ("checked", Value::Bool(lesson.deed != Deed::None)),
            ("passed", Value::Bool(passed.contains(name))),
        ])
    };
    let parts = lessons().parts.iter().map(|part| {
        let checked = |name: &&String| lessons().level(name).is_some_and(|lesson| lesson.deed != Deed::None);
        json::object([
            ("part", text(&part.part)),
            ("name", text(&part.name)),
            ("levels", Value::Array(part.levels.iter().map(level).collect())),
            ("passed", Value::Bool(part.levels.iter().filter(checked).all(|name| passed.contains(name)))),
        ])
    });
    let parts = parts.collect();
    let names = lessons().names.iter().map(|(token, name)| (token.clone(), text(name))).collect();
    json::object([
        ("version", Value::Int(VERSION)),
        ("parts", Value::Array(parts)),
        ("names", Value::Object(names)),
        ("open", open),
        ("marks", marks(shell)),
    ])
}

/// Whether an answer gives a name to read, for which the table of the names has to stand.
fn names_something(lesson: &Lesson, answer: &Value) -> bool {
    let read = |ask: &&Ask| matches!(ask.form.as_str(), "place" | "piece");
    lesson.asks.iter().filter(read).any(|ask| answer.get(&ask.name).is_some_and(|said| said.as_str().is_some()))
}

/// Checks `level` in the open practice copy, and keeps the mark when it is passed.
fn check(shell: &mut ShellHost, level: &str, answer: &Value) -> Result<Value, Failure> {
    let bad = |why: &str| Err((M6H_E_INVALID_ARGUMENT, why.to_owned()));
    let Some(lesson) = lessons().level(level) else { return bad("there is no such level") };
    let fields =
        answer.as_object().filter(|fields| fields.keys().all(|key| lesson.asks.iter().any(|a| a.name == *key)));
    if fields.is_none() {
        return bad("the answer has a part that the level does not ask for");
    }
    let Some((_, start)) = here(shell).filter(|(open, _)| open.level == lesson.level) else {
        return Err((M6H_E_SESSION, format!("the practice copy of {level} is not open")));
    };
    let refusals = shell.results.refusals(&shell.opening);
    let refused = refusals.map(|(row, code, after)| Refused { row: row.into(), code: code.into(), after });
    let refused = refused.collect();
    let stopped = shell.results.stopped(&shell.opening).map(|(word, after)| (word.to_owned(), after)).collect();
    let gave_key = shell.gave_key.as_ref() == Some(&shell.opening);
    let turns = shell.turns_read()?;
    let names = turns.services().names.clone();
    let layer = turns.layer().map_err(|error| (M6H_E_SESSION, error))?;
    if names_something(lesson, answer) && !names.ready(layer) {
        return Ok(json::object([("version", Value::Int(VERSION)), ("pending", Value::Bool(true))]));
    }
    let mut copy = Copy { layer, start, refused, stopped, gave_key };
    let points = copy.check(&lesson.deed, answer).map_err(|error| (M6H_E_SESSION, error.detail))?;
    let passed = !points.is_empty() && points.iter().all(|point| point.done);
    if passed {
        shell.marks.pass(level);
    }
    let point = |point: &Point| {
        json::object([("name", text(point.name)), ("done", Value::Bool(point.done)), ("says", text(&point.says))])
    };
    Ok(json::object([
        ("version", Value::Int(VERSION)),
        ("level", text(level)),
        ("passed", Value::Bool(passed)),
        ("points", Value::Array(points.iter().map(point).collect())),
        ("marks", marks(shell)),
    ]))
}

/// The lessons ([`crate::m6h_answer`]). `request` is one of two questions:
///
/// - `{"read": "list"}`: `{"version", "parts", "names", "open", "marks"}`. A part is `{"part", "name", "levels",
///   "passed"}` and is passed once each of its levels that has a check is. A level is `{"level", "start", "task", "asks",
///   "checked", "passed"}`: `start` is the name of its folder in `learn/practice`, `task` has things in braces, as
///   `{piece 1372}`, that `names` gives the name of by what stands between the braces, an ask is `{"name", "form", "words"}`, and `checked` is false for a level that asks for nothing. `open` is
///   the level whose practice copy is open, or null. It needs no open solve.
/// - `{"check": "<level>", "answer": {…}}`: `{"version", "level", "passed", "points", "marks"}` for the open practice copy
///   of that level. `answer` has a member for each ask that is answered, in the ask's form: `number` is a whole number,
///   `orbits` a list of them, `place` and `piece` a number or a typed name, `macro` a reference as the Library gives it,
///   `yes_no` a boolean, `pieces_or_places` one of these words, and `groups` an object from each piece's number to its
///   group's short name, as `A5`. A point is `{"name", "done", "says"}`; `says` tells what is missing and never what would
///   be right. While the names are being made the answer is `{"version", "pending": true}`: ask again.
///
/// `marks` is `{"lasting", "fault", "line"}`: whether what was passed stands in the solver's settings, why not, and a line
/// about a damaged list, given once. Another copy than the level's, a solve, and no open session are refused with
/// [`M6H_E_SESSION`].
///
/// # Safety
///
/// `handle` is a live handle that no other thread is using; `request` points to its readable bytes.
#[no_mangle]
pub unsafe extern "C" fn m6h_lesson(handle: *mut ShellHost, request: *const u8, request_len: usize) -> i32 {
    // SAFETY: the contract.
    unsafe {
        with_host(handle, |shell| {
            let bad = || (M6H_E_INVALID_ARGUMENT, "a question about the lessons is a list or a check".to_owned());
            let request = json::parse(utf8(request, request_len, "request")?.as_bytes()).map_err(|_| bad())?;
            let fields = request.as_object().ok_or_else(bad)?;
            let word = |key: &str| fields.get(key).and_then(Value::as_str);
            let answer = match (fields.len(), word("read"), word("check"), fields.get("answer")) {
                (1, Some("list"), None, None) => list(shell),
                (2, None, Some(level), Some(answer)) => check(shell, level, answer)?,
                _ => return Err(bad()),
            };
            shell.answer = answer.canonical();
            Ok(())
        })
    }
}
