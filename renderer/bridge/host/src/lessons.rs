//! The back end of the lessons (K2, wiring round 2, W9; draft): the start of each level ([`start`]), the check of what was
//! done in its practice copy ([`deeds`]), the lessons that are readings of recorded files ([`readings`]), and the levels
//! that the solver passed, which lie with their settings ([`c600_overlay::marks`]), as does what they use of the levels in
//! solves of their own ([`used`]) and what they made in the copies ([`made`]). Its must-never cases, the readings that
//! its clauses leave open and what the window has to do stand in `docs/progress/1.0/wiring-2/W9.md`.
//!
//! The window asks by one call, [`m6h_lesson`]. No question changes the open solve or its journal.

pub mod deeds;
pub mod facts;
pub mod made;
pub mod readings;
pub mod start;
pub mod table;
pub mod used;

use std::collections::BTreeSet;

use c600_kernel::json::{self, Value};
use c600_overlay::uses::Made;

use crate::turns::{head_digest, Puzzle};
use crate::{research, utf8, with_host, Failure, ShellHost, M6H_E_HOST, M6H_E_INVALID_ARGUMENT, M6H_E_SESSION};
use deeds::{Copy, Point, Refused, Seen};
use facts::Of;
use table::{lessons, Ask, Deed, Lesson, Part};

const VERSION: i64 = 1;

fn text(value: &str) -> Value {
    Value::String(value.to_owned())
}

/// The open practice copy of a level's start.
struct Here {
    /// The levels that begin there.
    levels: Vec<&'static Lesson>,
    /// How many actions made the copy.
    start: u64,
}

fn here(shell: &mut ShellHost) -> Option<Here> {
    let start = shell.lifecycle.practice()?;
    let layer = shell.turns_read().ok()?.layer().ok()?;
    // A level of the jumbled puzzle begins behind one word, which is the last action of the start, and no session does.
    let word = layer.store().history_reader().read_transactions(|all| {
        let last = all.iter().find(|action| action.order == start)?;
        (last.row == "jumble.word.commit").then(|| last.post.clone())
    });
    let (puzzle, digest) = match word.ok()? {
        Some(digest) => (Puzzle::JumbleOn, digest),
        None => {
            let mut copy = Copy { layer, start, seen: Seen::default() };
            (Puzzle::JumbleOff, copy.state(0).ok()?.digest().to_owned())
        }
    };
    let begins = |lesson: &&Lesson| lesson.puzzle == puzzle && lesson.digest == digest;
    let levels: Vec<_> = lessons().lessons.iter().filter(begins).collect();
    (!levels.is_empty()).then_some(Here { levels, start })
}

fn marks(shell: &mut ShellHost) -> Value {
    let fault = shell.marks.fault().or(shell.uses.fault()).map(text);
    let line = shell.marks.take_line().or_else(|| shell.uses.take_line());
    json::object([
        ("lasting", Value::Bool(fault.is_none())),
        ("fault", fault.unwrap_or(Value::Null)),
        ("line", line.as_deref().map_or(Value::Null, text)),
    ])
}

fn asked(ask: &Ask) -> Value {
    let options = ask.options.iter().map(|option| text(option)).collect();
    json::object([
        ("name", text(&ask.name)),
        ("form", text(&ask.form)),
        ("words", text(&ask.words)),
        ("options", Value::Array(options)),
    ])
}

/// The ladder, its main line and its side branches, with the marks of the solver.
fn list(shell: &mut ShellHost) -> Value {
    let open = here(shell).map_or(vec![], |open| open.levels.iter().map(|lesson| text(&lesson.level)).collect());
    let (passed, held) = (shell.marks.passed().clone(), shell.uses.held());
    let left = used::turned_in_place(shell);
    let level = |name: &String| {
        let reading = lessons().reading(name);
        let lesson = lessons().level(name);
        let (kind, start, task, asks, checked) = match (reading, lesson) {
            (Some(reading), _) => ("reading", Value::Null, &reading.task, &reading.asks[..], true),
            (None, Some(lesson)) => {
                ("copy", text(&lesson.start), &lesson.task, &lesson.asks[..], lesson.deed != Deed::None)
            }
            (None, None) => {
                let research = lessons().research(name).expect("a part holds levels of the lessons");
                ("research", Value::Null, &research.task, &[][..], true)
            }
        };
        json::object([
            ("level", text(name)),
            ("kind", text(kind)),
            ("start", start),
            ("task", text(task)),
            ("asks", Value::Array(asks.iter().map(asked).collect())),
            ("checked", Value::Bool(checked)),
            ("passed", Value::Bool(passed.contains(name))),
            ("used", used::mark(&held, name)),
            ("share", used::share(&held, left, name)),
        ])
    };
    let part = |part: &Part| {
        json::object([
            ("part", text(&part.part)),
            ("name", text(&part.name)),
            ("levels", Value::Array(part.levels.iter().map(level).collect())),
            ("passed", Value::Bool(part_passed(part, &passed))),
        ])
    };
    let parts = lessons().parts.iter().map(part).collect();
    let branches = lessons().branches.iter().map(part).collect();
    let names = lessons().names.iter().map(|(token, name)| (token.clone(), text(name))).collect();
    json::object([
        ("version", Value::Int(VERSION)),
        ("parts", Value::Array(parts)),
        ("branches", Value::Array(branches)),
        ("names", Value::Object(names)),
        ("open", Value::Array(open)),
        ("marks", marks(shell)),
    ])
}

/// Whether each level of `part` that has a check is passed.
fn part_passed(part: &Part, passed: &BTreeSet<String>) -> bool {
    let checked = |name: &&String| lessons().level(name).is_none_or(|lesson| lesson.deed != Deed::None);
    part.levels.iter().filter(checked).all(|name| passed.contains(name))
}

/// The review page after the part or the branch `name`.
fn review(shell: &mut ShellHost, name: &str) -> Result<Value, Failure> {
    let all = [&lessons().parts[..], &lessons().branches[..]];
    let find = |parts: &&'static [Part]| parts.iter().position(|part| part.part == name).map(|at| (*parts, at));
    let found =
        all.iter().find_map(find).ok_or_else(|| (M6H_E_INVALID_ARGUMENT, "there is no such part".to_owned()))?;
    let part = &found.0[found.1];
    let (passed, held) = (shell.marks.passed().clone(), shell.uses.held());
    let left = used::turned_in_place(shell);
    let thing = |made: &Made| json::object([("kind", text(&made.kind)), ("name", text(&made.name))]);
    let level = |name: &String| {
        let things = held.made.get(name).map_or(&[][..], Vec::as_slice);
        json::object([
            ("level", text(name)),
            ("passed", Value::Bool(passed.contains(name))),
            ("used", used::mark(&held, name)),
            ("share", used::share(&held, left, name)),
            ("made", Value::Array(things.iter().map(thing).collect())),
        ])
    };
    let next = part.next.as_ref().zip(found.0.get(found.1 + 1));
    let next = next.map(|(says, next)| {
        json::object([("part", text(&next.part)), ("name", text(&next.name)), ("says", text(says))])
    });
    Ok(json::object([
        ("version", Value::Int(VERSION)),
        ("part", text(&part.part)),
        ("name", text(&part.name)),
        ("passed", Value::Bool(part_passed(part, &passed))),
        ("levels", Value::Array(part.levels.iter().map(level).collect())),
        ("next", next.unwrap_or(Value::Null)),
        ("marks", marks(shell)),
    ]))
}

/// The pages of the reading `level`.
fn pages(shell: &ShellHost, level: &str) -> Result<Value, Failure> {
    let no_such = || (M6H_E_INVALID_ARGUMENT, "there is no such reading".to_owned());
    let reading = readings::of(level).ok_or_else(no_such)?;
    let row = |(name, value): &(String, String)| json::object([("name", text(name)), ("value", text(value))]);
    let pages = readings::read(reading, &shell.assets).map_err(|error| (M6H_E_HOST, error))?;
    let pages = pages.iter().map(|page| {
        json::object([
            ("file", text(page.file)),
            ("sha256", text(&page.sha256)),
            ("rows", Value::Array(page.rows.iter().map(row).collect())),
        ])
    });
    Ok(json::object([
        ("version", Value::Int(VERSION)),
        ("level", text(level)),
        ("pages", Value::Array(pages.collect())),
    ]))
}

/// Whether an answer gives a name to read, for which the table of the names has to stand.
fn names_something(lesson: &Lesson, answer: &Value) -> bool {
    let read = |ask: &&Ask| matches!(ask.form.as_str(), "place" | "piece");
    lesson.asks.iter().filter(read).any(|ask| answer.get(&ask.name).is_some_and(|said| said.as_str().is_some()))
}

/// Checks `level`, a reading against its files and any other in the open practice copy, and keeps the mark when it is
/// passed.
fn check(shell: &mut ShellHost, level: &str, answer: &Value) -> Result<Value, Failure> {
    let bad = |why: &str| (M6H_E_INVALID_ARGUMENT, why.to_owned());
    let (reading, lesson) = (lessons().reading(level), lessons().level(level));
    let asks = match (reading, lesson) {
        (Some(reading), _) => &reading.asks[..],
        (None, Some(lesson)) => &lesson.asks[..],
        (None, None) if lessons().research(level).is_some() => &[],
        (None, None) => return Err(bad("there is no such level")),
    };
    let fields = answer.as_object().filter(|fields| fields.keys().all(|key| asks.iter().any(|ask| ask.name == *key)));
    if fields.is_none() {
        return Err(bad("the answer has a part that the level does not ask for"));
    }
    let points = match (reading, lesson) {
        (Some(reading), _) => {
            let points = readings::check(reading, &shell.assets, answer);
            Some(points.map_err(|error| (M6H_E_HOST, error))?)
        }
        (None, Some(lesson)) => in_the_copy(shell, lesson, answer)?,
        (None, None) => Some(vec![in_research(shell)?]),
    };
    let Some(points) = points else {
        return Ok(json::object([("version", Value::Int(VERSION)), ("pending", Value::Bool(true))]));
    };
    let passed = !points.is_empty() && points.iter().all(|point| point.done);
    if passed {
        let things = made::things(shell, level);
        shell.uses.made(level, things);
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

/// The point of the level of the research: nothing there is solved or passed, and it is reached when a run of the solver's
/// own came out the same again. A run declares its budget in its record, and is run again under that one.
fn in_research(shell: &mut ShellHost) -> Result<Point, Failure> {
    let none = || (M6H_E_SESSION, "no research session is open".to_owned());
    let done = research::reproduced(&mut shell.research).ok_or_else(none)?;
    let yes = "A run of yours came out the same again, under the budget that it declares.";
    let no = "No run of yours came out the same again since this research was opened.";
    Ok(Point { name: "deed", done, says: if done { yes } else { no }.to_owned() })
}

/// The points of `lesson` in its open practice copy; `None` while the names are being made or the state is being read.
fn in_the_copy(shell: &mut ShellHost, lesson: &'static Lesson, answer: &Value) -> Result<Option<Vec<Point>>, Failure> {
    let own = |open: &Here| open.levels.iter().any(|open| open.level == lesson.level);
    let Some(Here { start, .. }) = here(shell).filter(own) else {
        return Err((M6H_E_SESSION, format!("the practice copy of {} is not open", lesson.level)));
    };
    let found = match shell.turns_read()?.jumbled_snapshot().filter(|_| facts::asks(&lesson.deed)) {
        None => None,
        Some((exact, derived)) => {
            let digest = head_digest(shell.turns_read()?.layer().map_err(|error| (M6H_E_SESSION, error))?);
            let of = Of { opening: shell.opening.clone(), digest, deed: &lesson.deed };
            match shell.facts.ask(of, || (exact, derived.state().clone())).map_err(|error| (M6H_E_HOST, error))? {
                None => return Ok(None),
                found => found,
            }
        }
    };
    let refusals = shell.results.refusals(&shell.opening);
    let refused = refusals.map(|(row, code, after)| Refused { row: row.into(), code: code.into(), after });
    let refused = refused.collect();
    let stopped = shell.results.stopped(&shell.opening).map(|(word, after)| (word.to_owned(), after)).collect();
    let gave_key = shell.gave_key.as_ref().is_some_and(|(opening, _)| *opening == shell.opening);
    let after_set = shell.jumble.nonzero_after_set();
    let turns = shell.turns_read()?;
    let (unchecked, tried_in_vain) = turns.lesson_reads();
    let unchecked = unchecked.map(|(unchecked, one_seat)| (unchecked.items.len(), one_seat));
    let seen = Seen { refused, stopped, gave_key, unchecked, tried_in_vain, after_set, found };
    let names = turns.services().names.clone();
    let layer = turns.layer().map_err(|error| (M6H_E_SESSION, error))?;
    if names_something(lesson, answer) && !names.ready(layer) {
        return Ok(None);
    }
    let mut copy = Copy { layer, start, seen };
    copy.check(&lesson.deed, answer).map(Some).map_err(|error| (M6H_E_SESSION, error.detail))
}

/// The lessons ([`crate::m6h_answer`]). `request` is one of four questions:
///
/// - `{"read": "list"}`: `{"version", "parts", "branches", "names", "open", "marks"}`. `parts` is the main line and
///   `branches` the side branches, each of them in the order of its levels. A part is `{"part", "name", "levels",
///   "passed"}` and is passed once each of its levels that has a check is. A level is `{"level", "kind", "start", "task",
///   "asks", "checked", "passed", "used", "share"}`: `kind` is `copy` for a level with a practice copy, `reading` for one
///   of recorded files and `research` for the one that a run in a research session reaches, `start` is the name of the
///   copy's folder in `learn/practice` or null, `task` and the words of an ask have things in braces, as `{piece 1372}`,
///   that `names` gives the name of by what stands between the braces, an ask is `{"name", "form", "words", "options"}`,
///   and `checked` is false for a level that asks for nothing. `used` is the second mark: whether the solver used the
///   level's skill in a solve of their own since this program knows of it, or null for a level without such a mark.
///   `share` is a number of those solves: `{"times", "of"}`, or `{"count"}` for the solve that is open now, or null.
///   Neither says how good something was. `open` lists the levels whose practice copy is open: none, one, or those that
///   have one start together. It needs no open solve.
/// - `{"review": "<part>"}`, the page after a part or a branch: `{"version", "part", "name", "passed", "levels", "next",
///   "marks"}`. A level is `{"level", "passed", "used", "share", "made"}`; `made` is what the solver named and built in
///   its practice copy until they passed it, each `{"kind", "name"}` ([`made::things`]), and it stays when the copy is
///   gone. `next` is `{"part", "name", "says"}`, what the next part adds, or null. It needs no open solve.
/// - `{"read": "<level>"}` for a reading: `{"version", "level", "pages"}`. A page is `{"file", "sha256", "rows"}` and a row
///   `{"name", "value"}`: where it stands in the file, and the text there. It needs no open solve. A file of the program
///   that is not the recorded one is refused with [`M6H_E_HOST`].
/// - `{"check": "<level>", "answer": {…}}`: `{"version", "level", "passed", "points", "marks"}` for the open practice
///   copy of that level, for a reading without one, and for the level of the research in the open research session.
///   `answer` has a member for each ask that is answered, in the ask's form: `number` is a whole number, `orbits` a
///   list of them, `place` and `piece` a number or a typed name, `macro` a reference as the Library gives it, `yes_no`
///   a boolean, `pieces_or_places` one of these words, `groups` an object from each piece's number to its group's short
///   name, as `A5`, `choice` one of the ask's options, `choices` a list of them that may be empty, and `text` what was
///   typed. A point is `{"name", "done", "says"}`; `says` tells what is missing and never what would be right. While
///   the names are being made, or a jumbled state is being read, which takes seconds, the answer is `{"version",
///   "pending": true}`: ask again.
///
/// `marks` is `{"lasting", "fault", "line"}`: whether what was passed, used and made stands in the solver's settings, why
/// not, and a line about a damaged list, given once. For a level with a copy, another copy than its own, a solve, and no
/// open session are refused with [`M6H_E_SESSION`], and so is the level of the research without a research session.
///
/// # Safety
///
/// `handle` is a live handle that no other thread is using; `request` points to its readable bytes.
#[no_mangle]
pub unsafe extern "C" fn m6h_lesson(handle: *mut ShellHost, request: *const u8, request_len: usize) -> i32 {
    // SAFETY: the contract.
    unsafe {
        with_host(handle, |shell| {
            let bad = || {
                (
                    M6H_E_INVALID_ARGUMENT,
                    "a question about the lessons is a list, a review, a reading or a check".to_owned(),
                )
            };
            let request = json::parse(utf8(request, request_len, "request")?.as_bytes()).map_err(|_| bad())?;
            let fields = request.as_object().ok_or_else(bad)?;
            let word = |key: &str| fields.get(key).and_then(Value::as_str);
            let answer = match (fields.len(), word("read"), word("check"), fields.get("answer")) {
                (1, None, None, None) => review(shell, word("review").ok_or_else(bad)?)?,
                (1, Some("list"), None, None) => list(shell),
                (1, Some(level), None, None) => pages(shell, level)?,
                (2, None, Some(level), Some(answer)) => check(shell, level, answer)?,
                _ => return Err(bad()),
            };
            shell.answer = answer.canonical();
            Ok(())
        })
    }
}
