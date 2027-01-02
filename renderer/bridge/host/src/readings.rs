//! What the window reads of the open solve (K2 P4, draft): the pages of its histories, what may be done with one entry,
//! its macro library, the macro that is chosen, the three phases of the draft, and how far the puzzle is from finished.
//! The lists are the command layer's; the window never makes one of its own from receipts.
//!
//! [`m6h_solve_read`] takes one request and writes one answer for [`crate::m6h_answer`]. It runs on the frame thread and
//! waits for nothing but a batch of keys in flight, as every reading of the session does. It mints no token, starts no job,
//! writes nothing to the journal and changes no history.
//!
//! | Request | `value` of the answer |
//! |---|---|
//! | `{"read": "history.page", "history", "limit", "before", "at"}` | [`CommandLayer::history_page`]'s page |
//! | `{"read": "history.moved", "entry"}` | which pieces one action moved: `readings/moved.rs` |
//! | `{"read": "layout.hand"}` | [`CommandLayer::hand_layouts`]: the arrangement made by hand, and a window on the layout history |
//! | `{"read": "history.action", "history", "at", "entry", "action"[, "move"][, "from"]}` | [`CommandLayer::history_action`]'s answer |
//! | `{"read": "macro.library", "limit", "after", "at"}` | `{"macros": [macro, ...], "next"}` |
//! | `{"read": "macro.word", "macro", "limit", "after"}` | [`CommandLayer::macro_word`]'s page |
//! | `{"read": "macro.places", "macro", "at", "limit", "after"}` | where the macro can lie through a position: `places.rs` |
//! | `{"read": "macro.placed", "macro", "rotation"[, "limit", "after"]}` | the macro's turns at one of them: `places.rs` |
//! | `{"read": "macro.selected"}` | `{"macro", "refusal"}`, both null when none is chosen |
//! | `{"read": "draft.phases"}` | `{"phases": [phase, phase, phase], "committed", "recordings"}`; `committed`: the turns that were just committed from it, or null |
//! | `{"read": "solve.completion", "limit", "after", "at"}` | `{"facts", "solve", "moments", "pieces", "next"}` |
//! | `{"read": "solve.time"}` | seconds (null if unknown), running, since, interrupted and a one-time notice |
//! | `{"read": "solve.record", "solve"}` | [`CommandLayer::solve_record`]'s record and the words on it ([`c600_command::layer::solve_record`]) |
//! | `{"read": "checkpoints", "limit", "after"}` | [`CommandLayer::checkpoints`]'s page of the marked places, the newest first |
//! | `{"read": "input.route"}` | `{"destination", "phase"}`: where a turn goes (`route.rs`) |
//! | `solve.roles`, `solve.unfinished` | what `roles.rs` says of each |
//! | `{"read": "solve.piece", "piece", "before", "limit"}` | the page of a piece: `readings/piece.rs` |
//! | `{"read": "object.find", "text"}` | `{"object", "places"}` or `{"pending"}`: `find.rs` |
//! | `{"read": "setup.rows", "for"}` | `{"rows", "position", "count", "table"}` or `{"why"}`: `setups.rs` |
//! | `{"read": "solve.goals"}` | [`CommandLayer::solve_goals`]: the solver's goals in this solve, each with its steps for each line |
//! | `{"read": "solve.tree", "from", "limit", "at"}`, `{"read": "solve.tree", "way"}` | [`CommandLayer::solve_tree`]: a page of the lines, the goals and the stretches of this solve, and how far a step is |
//! | `{"read": "solve.locks"}` | `{"policy", "layers": [layer, ...], "omitted"}`: `readings/locks.rs` |
//! | `{"read": "solve.locks", "layer", "slots"}` | `{"layer", "holds", "slots"}`: what one layer holds |
//! | `{"read": "solve.block", "block", "limit", "after", "at"}` | [`CommandLayer::solve_block`]: a page of one of the solver's two blocks in its own order, each member with where its piece stands, and the word by which the block was carried last |
//! | `{"read": "solve.plan"}` | [`CommandLayer::solve_plan`]: the solver's plan, a tile for each orbit, and the orbit that is next in it |
//! | `{"read": "solve.day", "since"}` | what was done in the solve since that time ([`CommandLayer::solve_day`]), with `documents` and `unsaved`: how many are open, and how many of those no file holds for certain |
//! | `{"read": "endgame.choices", "family", "position"}` | [`CommandLayer::endgame_choices`]: what can be named at a position |
//! | `{"read": "endgame.word", "family", "parameters", "limit", "after"}` | [`CommandLayer::endgame_word`]'s page of turns |
//! | `{"read": "endgame.values"}` | [`CommandLayer::endgame_values`]: the values that the solver keeps |
//! | `{"read": "reference.word"}` | [`CommandLayer::reference_word`]: the word that the solver keeps as their reference |
//! | `{"read": "view.fourth", "eye", "stop" or "depth"[, "named"]}` | the picture of the fourth direction, and how much of the puzzle it pushes: `readings/fourth.rs` |
//!
//! ## An answer
//!
//! `{"version", "read", "request", "opening", "revision", "reading", "refused", "value"}`. `request` is the request as it
//! was read. `opening` names this opening of the solve, which no other one has, `revision` is the layer's revision
//! (session, epoch, head, digest and the rest), and `reading` is what a further page gives back as its `at`. Of `refused`,
//! `{"code", "message", "passes"}`, and `value` one is null: a reading that failed has no value, so it is never an empty
//! list. `passes` says that the same request can have an answer in a moment although nobody did anything: work in the
//! background broke. Any other refusal stands until the solver does something, so a window that asks in each frame stops
//! asking. A request of another form, and a session that is not open, answer an error code and no answer.
//!
//! ## Pages
//!
//! `limit` is 1 to [`PAGE_LIMIT`], and a page of a history or of the library ends before [`PAGE_BYTES`], with at least one
//! row. The first page has null for its cursor (`before`, `after`) and for `at`. The next one gives back `next` and
//! `reading` of the page before. After any action in between, the answer is `KN5:stale.revision_changed`, and the window
//! starts at the first page again: no list goes on over a change.
//!
//! - A macro is `{"reference": {"record", "version"}, "name", "word": null | {"alphabet", "length", "literal"}, "refusal":
//!   null | {"code", "message"}, "origin", "saved", "ways", "tile", "note", "sockets", "effect", "pending"}`. `reference`
//!   is what every row that takes a macro takes, `macro.select` and `macro.add` as `macro.socket.set`. `word` is null for a
//!   record that gives no macro, and `refusal` is what `macro.add` answers for this macro now. `next` is the last record of
//!   the page.
//!   - `origin` is `{"kind", "phase", "entries", "label"}`, or null with `word`. `kind` is `program`, `imported`, `typed`,
//!     `phase`, `history`, `recorded`, `kept` or `variant`; `phase` names the phase and `entries` is `{"first", "last"}`
//!     where it was saved from one; `label` is OV-5's label when a program had a part in the word. One that
//!     `macro.variant.create` made has `variant` too, whatever its kind: `{"record", "version", "transform"}`. `ways` are
//!     the ways of the program's table in it. `saved` is the time of this version, or null when no note has it.
//!   - `tile` is null or `{"lit", "colour"}`, and `note` a text, as `macro.metadata.set` keeps them. `sockets` is the list
//!     that `macro.socket.set` keeps, in the solver's order, empty without one ([`c600_command::layer::sockets`]).
//!   - `effect` is `[[orbit, pieces, stickers], ...]`: how many of each orbit the word carries elsewhere, with -1 for the
//!     centres. `pending` says that it is still worked out (`effects.rs`), and the window asks for the page again. Null
//!     without that is a word whose effect this puzzle does not have, as one of the twist menu.
//! - A page of the library also ends after [`PAGE_TURNS`] turns of its macros, since each is read whole and checked. A page
//!   of `macro.word` has no `at`: the version of the macro binds it.
//! - A phase is `{"phase", "record", "parts", "turns", "letters", "refusal", "notice"}`: its parts in order, the number of
//!   its turns and the turns, or why it gives none. Parts or letters that are too long for an answer are null, and `notice`
//!   says so; no part is left out of a list. A named part with `"inverse": true` is that word played backwards, and one with
//!   `way` is a way of the program's table ([`c600_command::TableWay`]).
//! - Of `solve.completion`, `facts` are the present head's, or null when they are not known: never zero, never finished.
//!   They are `{"complete", "colours_restored", "left", "centres": row, "orbits": [row, ...]}` with the 35 orbits in their
//!   fixed order, and a row is `{"orbit", "solved", "pieces", "home", "moved", "turned", "off_lattice", "colours"}`:
//!   how many of its pieces are home, stand elsewhere, are turned in place or are off the lattice (Jumble only), and how
//!   many show every colour at home. `solve` is `{"entry", "start", "practice"}`: the action that began it (0 for the
//!   session's start) and `mixed`, `home` or `unknown`; only a solve that started mixed earns moments, but for the
//!   blocks that its turns joined, and a practice copy earns none. `moments` are those the solve has earned, `{"moment",
//!   "entry", "left", "orbit", "block"}` as in a receipt, which tells each when it comes ([`crate::results`]); of the turns that placed a piece only the newest is among them. `pieces` are up to `limit` of the pieces that are left, 0 to [`LEFT_LIMIT`], in
//!   the order of their numbers, which says nothing else: `{"piece", "orbit", "stands", "issue"}`, where a piece's home
//!   is the place of its own number, `stands` is null off the lattice, and `issue` is `moved`, `turned` or `off_lattice`.
//!   `next` is the last piece of the page when more follow, for `after`.

use c600_command::keys::Route;
use c600_command::layer::history::{PAGE_BYTES, PAGE_LIMIT};
use c600_command::macros::MACRO_PREFIX;
use c600_command::recording::{historical, Historical, DRAFT_PREFIX};
use c600_command::solving::DraftPhase;
use c600_command::{
    code, CommandLayer, Error, LibraryMacro, Recording, Store, TableWay, Tile, DESK_REDO_ROW, DESK_UNDO_ROW,
    LAYOUT_REDO_ROW, LAYOUT_UNDO_ROW,
};
use c600_jumble::completion::{CompletionFacts, LeftPiece, OrbitCompletion, PieceIssue};
use c600_kernel::completion::moments::SolveStart;
use c600_kernel::json::{self, Value};

use self::effects::Effects;
use crate::results::moment_json;
use crate::services::stamped;
use crate::turns::Turns;
use crate::{utf8, with_host, Failure, ShellHost, M6H_E_INVALID_ARGUMENT, M6H_E_SESSION};

mod day;
pub(crate) mod effects;
pub(crate) mod fourth;
mod goals;
mod locks;
pub(crate) mod moved;
pub(crate) mod piece;
pub(crate) mod places;
mod plan;
#[cfg(test)]
mod tests;
mod tree;

/// The version of this module's answers.
pub const READINGS_VERSION: i64 = 1;
/// The most bytes that the parts, and that the letters, of one phase take in an answer.
const PHASE_BYTES: usize = PAGE_BYTES / 8;
/// The most pieces that a page of `solve.completion` lists.
pub const LEFT_LIMIT: usize = 1000;
/// The turns of macros that one page of the library reads at most, but for its first macro.
const PAGE_TURNS: u64 = 100_000;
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

/// What a reading asks the host for beside the layer.
pub(crate) struct Beside {
    pub setups: crate::setups::Setups,
    pub effects: effects::Effects,
    pub laying: places::Laying,
    pub fourth: fourth::Fourth,
    pub names: crate::find::Names,
    pub pieces: piece::Pieces,
    pub moved: moved::Moved,
    /// How many documents are open, and how many of them no file holds for certain.
    pub documents: [usize; 2],
    /// Where the page of a piece and the reading of what a step moved read; a session without a journal has none.
    pub source: Option<piece::Source>,
    pub route: Route,
}

impl Beside {
    fn of(turns: &mut Turns) -> Self {
        let services = turns.services();
        let (setups, effects, names) = (services.setups.clone(), services.effects.clone(), services.names.clone());
        let (pieces, laying, fourth) = (services.pieces.clone(), services.laying.clone(), services.fourth.clone());
        let moved = services.moved.clone();
        let documents = [services.open(), services.unsaved()];
        let (source, route) = (turns.piece_source(), turns.route());
        Self { setups, effects, laying, fourth, names, pieces, moved, documents, source, route }
    }
}

/// The answer of `request` in `layer`, but for the opening, which the host knows. The layer is only mutable because a word
/// that `history.action` hands out is remembered as the layer's own ([`CommandLayer::history_action`]).
pub(crate) fn answer<S: Store>(layer: &mut CommandLayer<S>, beside: Beside, request: &str) -> Result<Value, Failure> {
    let request = json::parse(request.as_bytes()).map_err(|_| invalid("is not JSON"))?;
    let mut fields = request.as_object().cloned().ok_or_else(|| invalid("is not an object"))?;
    let read = fields.remove("read").and_then(|read| read.as_str().map(str::to_owned));
    let read = read.ok_or_else(|| invalid("names no reading"))?;
    let bare = fields.is_empty();
    let asked = Value::Object(fields);
    let value = match read.as_str() {
        "history.page" => layer.history_page(&asked),
        "history.moved" => moved::read(&beside.moved, beside.source.as_ref(), layer, &asked),
        "layout.hand" if bare => Ok(layer.hand_layouts()),
        "history.action" => layer.history_action(&asked),
        "macro.library" => library(layer, &beside.effects, &asked),
        "macro.word" => layer.macro_word(&asked),
        "macro.places" => places::places(&beside.laying, layer, &asked),
        "macro.placed" => places::placed(&beside.laying, layer, &asked),
        "solve.completion" => completion(layer, &asked),
        "solve.time" if bare => {
            let mut time = layer.solve_time();
            if let (Value::Object(fields), true) = (&mut time, layer.take_interruption()) {
                let notice = "The time stopped at an interruption; up to 30 seconds may be missing.";
                fields.insert("notice".into(), text(notice));
            }
            Ok(time)
        }
        "solve.record" => record(layer, &asked),
        "checkpoints" => checkpoints(layer, &asked),
        "solve.goals" => goals::read(layer, &asked),
        "solve.tree" => tree::read(layer, &asked),
        "solve.locks" => locks::read(layer, &asked),
        "solve.block" => layer.solve_block(&asked),
        "solve.plan" => plan::read(layer, &asked),
        "solve.day" => day::read(layer, beside.documents, &asked),
        "macro.selected" if bare => Ok(selected(layer, &beside.effects)),
        "draft.phases" if bare => Ok(phases(layer)),
        "solve.roles" if bare => crate::roles::roles(layer),
        "solve.unfinished" => crate::roles::unfinished(layer, &asked),
        "solve.piece" => piece::page(&beside.pieces, beside.source.as_ref(), layer, &asked),
        "object.find" => crate::find::find(&beside.names, layer, &asked),
        "setup.rows" => crate::setups::rows(&beside.setups, layer, &asked),
        "view.fourth" => fourth::read(&beside.fourth, layer, &asked),
        "endgame.choices" => layer.endgame_choices(&asked),
        "endgame.word" => layer.endgame_word(&asked),
        "endgame.values" if bare => Ok(layer.endgame_values()),
        "reference.word" if bare => Ok(layer.reference_word()),
        "input.route" if bare => Ok(crate::route::value(beside.route)),
        "macro.selected" | "draft.phases" | "solve.roles" | "endgame.values" | "reference.word" | "input.route" => {
            return Err(invalid("takes no arguments"))
        }
        _ => return Err(invalid("names an unknown reading")),
    };
    let (refused, value) = match value {
        Ok(value) => (Value::Null, value),
        Err(error) => {
            let passes = Value::Bool(error.code == code::ENGINE_LOST);
            let why = [("code", text(error.code)), ("message", text(&error.detail)), ("passes", passes)];
            (json::object(why), Value::Null)
        }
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

fn record<S: Store>(layer: &CommandLayer<S>, asked: &Value) -> Result<Value, Error> {
    let solve = asked.get("solve").and_then(Value::as_i64).and_then(|solve| u64::try_from(solve).ok());
    let solve = solve.filter(|_| asked.as_object().is_some_and(|fields| fields.len() == 1));
    layer.solve_record(solve.ok_or_else(|| Error::new(code::ARGUMENT_FORM, "a record is that of one solve"))?)
}

fn checkpoints<S: Store>(layer: &CommandLayer<S>, asked: &Value) -> Result<Value, Error> {
    let fields = asked.as_object().filter(|fields| fields.len() == 2 && fields.contains_key("after"));
    let number = |name| fields?.get(name)?.as_i64().and_then(|number| u64::try_from(number).ok());
    let (limit, after) = (number("limit").filter(|n| (1..=PAGE_LIMIT as u64).contains(n)), number("after"));
    let limit = limit.filter(|_| after.is_some() || asked.get("after") == Some(&Value::Null));
    let form = || Error::new(code::ARGUMENT_FORM, "a page of the marks takes a limit and the last one before it");
    layer.checkpoints(after, limit.ok_or_else(form)? as usize)
}

fn library<S: Store>(layer: &CommandLayer<S>, effects: &Effects, asked: &Value) -> Result<Value, Error> {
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
    let (mut rows, mut bytes, mut turns, mut last) = (Vec::new(), 0, 0, Value::Null);
    let mut held = layer.macro_library_after(after).peekable();
    while let Some(held) = held.next_if(|_| rows.len() < limit) {
        let (row, record) = (macro_json(layer, effects, &held), Value::String(held.reference.record));
        bytes += row.canonical().len() + 1;
        turns += held.word.as_ref().map_or(0, |word| word.length);
        // The fields' names, the brackets and a cursor after this row.
        let over = turns > PAGE_TURNS || bytes + record.canonical().len() + 32 > PAGE_BYTES;
        if !rows.is_empty() && over {
            return Ok(json::object([("macros", Value::Array(rows)), ("next", last)]));
        }
        rows.push(row);
        last = record;
    }
    let next = if held.peek().is_some() { last } else { Value::Null };
    Ok(json::object([("macros", Value::Array(rows)), ("next", next)]))
}

fn macro_json<S: Store>(layer: &CommandLayer<S>, effects: &Effects, held: &LibraryMacro) -> Value {
    let word = held.word.as_ref().map_or(Value::Null, |word| {
        json::object([
            ("alphabet", text(word.alphabet.name())),
            ("length", number(word.length)),
            ("literal", text(&word.literal)),
        ])
    });
    let applies = held.word.as_ref().filter(|word| word.applies);
    let effect = applies.map(|word| effects.of(layer.kernel(), &word.literal, &word.letters));
    let (effect, pending) = effect.unwrap_or((Value::Null, false));
    json::object([
        ("reference", held.reference.to_json()),
        ("name", text(&held.name)),
        ("word", word),
        ("refusal", held.refusal.as_ref().map_or(Value::Null, why)),
        ("origin", held.origin.clone()),
        ("saved", held.saved.as_deref().map_or(Value::Null, text)),
        ("ways", Value::Array(held.ways.iter().map(TableWay::to_json).collect())),
        ("tile", held.note.tile.map_or(Value::Null, Tile::to_json)),
        ("note", text(&held.note.note)),
        ("sockets", Value::Array(held.sockets.iter().map(|socket| socket.to_json()).collect())),
        ("effect", effect),
        ("pending", Value::Bool(pending)),
    ])
}

fn selected<S: Store>(layer: &CommandLayer<S>, effects: &Effects) -> Value {
    let (held, refusal) = match layer.selected_macro() {
        None => (Value::Null, Value::Null),
        Some(Ok(held)) => (macro_json(layer, effects, &held), Value::Null),
        Some(Err(gone)) => (Value::Null, why(&gone)),
    };
    json::object([("macro", held), ("refusal", refusal)])
}

fn phases<S: Store>(layer: &CommandLayer<S>) -> Value {
    json::object([
        ("committed", layer.just_committed().map_or(Value::Null, |turns| number(turns as u64))),
        ("phases", Value::Array(layer.draft_phases().into_iter().map(phase_json).collect())),
        ("recordings", recordings_json(layer)),
    ])
}

/// The rows that take a step of a recording back or repeat it.
const UNDO_ROWS: [&str; 6] =
    ["session.undo", "session.redo", LAYOUT_UNDO_ROW, LAYOUT_REDO_ROW, DESK_UNDO_ROW, DESK_REDO_ROW];

fn recording_letters(rec: &Recording) -> Option<Vec<i64>> {
    let mut words: Vec<(usize, Vec<i64>, bool)> = Vec::new();
    for (index, step) in rec.steps.iter().enumerate() {
        match historical(step) {
            Historical::PassedOver => continue,
            Historical::Unknown => return None,
            Historical::Completed | Historical::Committed => {}
        }
        if step.is_word_step() {
            words.push((index, step.letters()?, false));
        } else if UNDO_ROWS.contains(&step.row.as_str()) {
            let target = step.hint_target()?;
            if let Some(at) = rec.steps[..index].iter().position(|s| s.action == Some(target)) {
                if rec.steps[at].is_word_step() {
                    let pos = words.iter().position(|(i, ..)| *i == at)?;
                    words[pos].2 = step.row.ends_with(".undo");
                }
            }
        }
    }
    Some(words.into_iter().filter(|(_, _, removed)| !removed).flat_map(|(_, w, _)| w).collect())
}

fn recordings_json<S: Store>(layer: &CommandLayer<S>) -> Value {
    let capturing =
        layer.capturing().map(|name| json::object([("name", text(name)), ("steps", number(layer.captured()))]));
    let steps = layer.recordings();
    let mut names: std::collections::BTreeSet<String> = steps.keys().cloned().collect();
    for (record, held) in layer.records() {
        if held.value.is_some() {
            if let Some(name) = record.strip_prefix(DRAFT_PREFIX) {
                names.insert(name.to_owned());
            }
        }
    }
    let items = names.into_iter().map(|name| {
        let record = format!("{DRAFT_PREFIX}{name}");
        let count = steps.get(&name);
        let draft = layer.record(&record).and_then(|val| {
            let letters = val.operation()?;
            // Only where there is a draft are the steps themselves read: those of a stretch are written out for it.
            let rec = count.and_then(|_| layer.recording(&name));
            if rec.is_some_and(|rec| recording_letters(&rec).as_deref() != Some(letters.as_slice())) {
                return None;
            }
            let list = (letters.len() <= PHASE_BYTES / 2)
                .then(|| Value::Array(letters.iter().copied().map(Value::Int).collect()))
                .filter(|v| v.canonical().len() <= PHASE_BYTES);
            Some(json::object([
                ("record", text(&record)),
                ("digest", text(&val.digest())),
                ("turns", number(letters.len() as u64)),
                ("letters", list.unwrap_or(Value::Null)),
            ]))
        });
        let steps = count.map_or(Value::Null, |count| number(*count));
        json::object([("name", text(&name)), ("steps", steps), ("draft", draft.unwrap_or(Value::Null))])
    });
    json::object([("capturing", capturing.unwrap_or(Value::Null)), ("items", Value::Array(items.collect()))])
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

fn completion<S: Store>(layer: &CommandLayer<S>, asked: &Value) -> Result<Value, Error> {
    let form = || Error::new(code::ARGUMENT_FORM, "the facts take a limit, a piece to go on after and a reading");
    let fields = asked.as_object().filter(|fields| fields.len() == 3).ok_or_else(form)?;
    let whole = |name: &str| fields.get(name).and_then(Value::as_i64).and_then(|n| usize::try_from(n).ok());
    let limit = whole("limit").filter(|&limit| limit <= LEFT_LIMIT).ok_or_else(form)?;
    let after = match (fields.get("after").ok_or_else(form)?, fields.get("at").ok_or_else(form)?) {
        (Value::Null, Value::Null) => None,
        (_, at) => {
            let after = whole("after").ok_or_else(form)?;
            layer.check_reading(at)?;
            Some(after)
        }
    };
    let reading = layer.completion();
    let page = if limit == 0 { None } else { layer.completion_left(after, limit) };
    let (pieces, more) = page.unwrap_or_default();
    let next = pieces.last().filter(|_| more).map_or(Value::Null, |last| number(last.piece as u64));
    let start = match reading.start {
        SolveStart::Mixed => "mixed",
        SolveStart::AtHome => "home",
        SolveStart::Unknown => "unknown",
    };
    let solve = json::object([
        ("entry", number(reading.solve)),
        ("start", text(start)),
        ("practice", Value::Bool(reading.practice)),
    ]);
    Ok(json::object([
        ("facts", reading.facts.as_ref().map_or(Value::Null, facts_json)),
        ("solve", solve),
        ("moments", Value::Array(reading.moments.iter().map(moment_json).collect())),
        ("pieces", Value::Array(pieces.iter().map(left_json).collect())),
        ("next", next),
    ]))
}

fn facts_json(facts: &CompletionFacts) -> Value {
    let row = |row: &OrbitCompletion| {
        json::object([
            ("orbit", Value::Int(row.orbit.into())),
            ("solved", Value::Bool(row.home == row.pieces)),
            ("pieces", number(row.pieces as u64)),
            ("home", number(row.home as u64)),
            ("moved", number(row.position_wrong as u64)),
            ("turned", number(row.turned_in_place as u64)),
            ("off_lattice", number(row.off_lattice as u64)),
            ("colours", number(row.colour_home as u64)),
        ])
    };
    // The centres' row is the first (`c600_command::CompletionReading`).
    let (centres, orbits) = facts.orbits.split_at(1);
    json::object([
        ("complete", Value::Bool(facts.complete)),
        ("colours_restored", Value::Bool(facts.colours_restored)),
        ("left", number(facts.left as u64)),
        ("centres", row(&centres[0])),
        ("orbits", Value::Array(orbits.iter().map(row).collect())),
    ])
}

fn left_json(left: &LeftPiece) -> Value {
    let issue = match left.issue {
        PieceIssue::Moved => "moved",
        PieceIssue::TurnedInPlace => "turned",
        PieceIssue::OffLattice => "off_lattice",
    };
    json::object([
        ("piece", number(left.piece as u64)),
        ("orbit", Value::Int(left.orbit.into())),
        ("stands", left.stands.map_or(Value::Null, |place| number(place as u64))),
        ("issue", text(issue)),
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
            if shell.turns_read()?.layer().is_ok_and(|layer| layer.timer_interrupted())
                && json::parse(request.as_bytes()).ok() == Some(json::object([("read", text("solve.time"))]))
            {
                crate::lifecycle::pause(shell);
            }
            let turns = shell.turns_read()?;
            let beside = Beside::of(turns);
            let layer = turns.layer().map_err(|error| (M6H_E_SESSION, error))?;
            let answer = answer(layer, beside, request)?;
            shell.answer = stamped(answer, &shell.opening).canonical();
            // Who reads the record sees how the solve stands, and the list of the solves says it from then on.
            if json::parse(request.as_bytes()).is_ok_and(|asked| asked.get("read") == Some(&text("solve.record"))) {
                crate::solves::note(shell);
            }
            Ok(())
        })
    }
}
