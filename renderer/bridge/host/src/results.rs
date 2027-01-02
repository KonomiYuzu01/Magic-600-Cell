//! One route for what a command did (K2's wiring package P1; a draft): the steps the session's one reconciliation finds
//! ([`crate::turns::Turns`]), their receipts, the jobs and their typed results, and the checker's record.
//!
//! - **A step** ([`Step`]) is one command's outcome with the session's position before and after it
//!   (`CommandLayer::position`), whatever sent it: a key, [`crate::m6h_invoke`], a finished job, a playback or a
//!   session's opening. Every number in a receipt is read from the two positions, never from the pressed chord or the
//!   row's name.
//! - **A receipt** ([`m6h_receipts`]) is a step as one JSON object, numbered from 1 in the handle's life. A command that
//!   started a job gets its receipt when the job ends. The handle keeps the newest [`RECEIPTS`].
//! - **The jobs** ([`m6h_jobs`]): each has one owner and one id. A completed job's typed result stays readable by its
//!   command, request and digest ([`m6h_job_result`]), `stale` once the session's state is not the one it was made for,
//!   and in every other session and epoch; a preview's also once the protection or a record it read changed.
//!   A cancelled or failed job writes no result, so an earlier one stays; only a menu word that a blocked cap refuses
//!   writes its reason (`preview_refused`).
//! - **The checker's record** ([`m6h_record`]) is off by default. While it is on, each receipt also makes one line for
//!   the shell's event log once a confirmed frame shows it: no message, no argument, no path.
//!
//! ## The receipt, version 1
//!
//! | Field | Type | Meaning |
//! | --- | --- | --- |
//! | `version` | 1 | |
//! | `sequence` | int | The receipt's number, from 1, without a gap. |
//! | `source` | `key`, `invoke`, `job`, `playback`, `session` | What sent the command; `session` is a session's opening, or a change that no command explains. |
//! | `ticket` | int or null | The posted key's ticket ([`crate::m6h_key_post`]). |
//! | `command`, `request` | string or null | The layer's command ID and request digest; null when nothing reached the layer. |
//! | `row` | string or null | The command's row. |
//! | `args`, `letters` | object or null, `[{cap, item}]` or null | The absolute arguments, and their menu letters. |
//! | `outcome` | `committed`, `no_effect`, `refused`, `cancelled`, `unknown` | See [`Outcome`]. |
//! | `status` | string or null | The layer's own status name (KN5.21). |
//! | `code`, `message` | string or null | Why it was refused, had no effect or was cancelled. |
//! | `before`, `after` | revision | The session's nine-field revision; its `digest` is the mechanical digest. `before` is null for the handle's first session. |
//! | `history` | object | `{changed, how, steps, mechanical, workspace, desk}`: see below. |
//! | `preview` | int or null | The preview the command made or used. |
//! | `job` | int or null | The job it started. |
//! | `result` | `{type, digest}` or null | The typed result [`m6h_job_result`] reads. That of `solve.plan.take` is `{"type": "plan", digest, tool}`: `tool` is the tool that was taken over as the plan names it, with its version, or null. No job stands behind it. |
//! | `moments` | `[{moment, entry, left, orbit, block}]` | What a turn of the solver brought home by the labels, in this order: `piece_placed`, when a piece is home for the first time in the solve; `block_joined`, when the last member of the solver's own `block`, `current` or `home`, came to stand right, once in the solve for a block with these members; `orbit_finished`, one for each `orbit` that has every piece home for the first time; and at most one of the whole puzzle, `colours_restored` or `complete`. `entry` is the action that earned it, `left` the pieces still away from home, `orbit` is null but for `orbit_finished`, and `block` but for `block_joined`. Each moment stands on one receipt. |
//! | `rollback` | `{of, landed, stop}` or null | A rollback's steps: how many it planned, how many landed, and `{status, code, message}` of the one that stopped it, or null. |
//! | `document` | object or null | The document that a row of the documents was about, answered or refused ([`crate::services`]); null for every other row. |
//! | `display` | `{state, engine_revision}` | `state` is `current`, `pending` or `awaiting_recovery` when it is read; the first frame at `engine_revision` or later shows the state after the command. |
//!
//! `history.changed` is `mechanical` (`session.undo`'s history), `workspace` (`layout.undo`'s), `desk` (`desk.undo`'s) or
//! `none`; `how` is `step`, `undo`, `redo` or null, and `steps` how many. A new step of one history can shorten
//! another: the one that took the step is named. `mechanical`, `workspace` and `desk` are each `{before: {cursor,
//! length}, after: {cursor, length}, undo, redo}`: `cursor` counts the steps an undo can still take back, `length`
//! those and the ones a redo can repeat, and `undo` and `redo` are the hints (`{order, target}`) that the next undo or
//! redo command names, or null.

use std::borrow::Cow;
use std::collections::{BTreeMap, VecDeque};

use c600_command::{
    CancelReason, Error as LayerError, HistoryPosition, Moment, Position, Receipt, ResolvedDraft, Revision, Status,
};
use c600_kernel::json::{self, Value};

use crate::keys::{Input, Wait};
use crate::turns::{letters, twists, Head, Turns};
use crate::{hex_bytes, utf8, with_host, Failure, M6hFrame, M6hPresented, ShellHost, VIEW};
use crate::{M6H_E_HOST, M6H_E_INVALID_ARGUMENT, M6H_VIEW_KIND_RUN, M6H_VIEW_STATUS_PUBLISHED};

/// The version field of every JSON object this module answers.
pub const RESULTS_VERSION: i64 = 1;
/// The receipts a handle keeps; the oldest goes first.
pub const RECEIPTS: usize = 1024;
/// The typed results a handle keeps.
pub const RESULTS: usize = 256;
/// The newest typed results that keep their value; an older one answers `dropped`.
pub const VALUES: usize = 64;
/// The checker's lines a handle keeps until they are read.
pub const LINES: usize = 4096;

/// A job of the session's command layer: its preview, comparison, repair, document and program jobs and its playbacks.
pub const M6H_JOB_SESSION: u32 = 0;
/// A view job ([`crate::m6h_run_view`]), named by its ticket.
pub const M6H_JOB_VIEW: u32 = 1;
/// A job of the research session ([`crate::research`]).
pub const M6H_JOB_RESEARCH: u32 = 2;
/// The solve that is being opened beside the open one ([`crate::lifecycle::m6h_lifecycle_start`]).
pub const M6H_JOB_OPENING: u32 = 3;
/// The 0.4 solve that is being imported ([`crate::lifecycle::import::m6h_import_start`]).
pub const M6H_JOB_IMPORT: u32 = 4;
/// The owners' names, by their code.
pub const OWNERS: [&str; 5] = ["session", "view", "research", "opening", "import"];

// ----- the extension modules' refusal

/// Why an extension module ([`crate::services`], [`crate::lifecycle`], [`crate::research`], [`crate::overlay`]) did not
/// do what the host asked: a code and a plain sentence.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Refusal {
    pub code: &'static str,
    pub message: String,
}

/// The code of a module whose package is not built in yet.
pub const NOT_INSTALLED: &str = "m6h:package.not_installed";

impl Refusal {
    pub fn new(code: &'static str, message: impl Into<String>) -> Refusal {
        Refusal { code, message: message.into() }
    }

    pub fn not_installed(what: &str) -> Refusal {
        Refusal::new(NOT_INSTALLED, format!("{what} is not installed"))
    }

    /// `answer` for a host that goes on without a package: `None` when the module is not installed, and any other
    /// refusal as it is.
    pub fn optional<T>(answer: Result<T, Refusal>) -> Result<Option<T>, Refusal> {
        match answer {
            Ok(value) => Ok(Some(value)),
            Err(refusal) if refusal.code == NOT_INSTALLED => Ok(None),
            Err(refusal) => Err(refusal),
        }
    }
}

impl std::fmt::Display for Refusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: {}", self.code, self.message)
    }
}

// ----- a step

/// What sent a command.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    Key,
    Invoke,
    Job,
    Playback,
    Session,
}

impl Source {
    pub fn name(self) -> &'static str {
        match self {
            Source::Key => "key",
            Source::Invoke => "invoke",
            Source::Job => "job",
            Source::Playback => "playback",
            Source::Session => "session",
        }
    }
}

/// What a command came to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// It changed the session: its state, its protection, its workspace or a history.
    Committed,
    /// It ran and changed none of them: a query, a preview, a view or application row, or a twist by the menu's identity.
    NoEffect,
    Refused,
    Cancelled,
    /// Whether it took effect is not known; `before` and `after` show what the session holds.
    Unknown,
}

impl Outcome {
    pub fn name(self) -> &'static str {
        match self {
            Outcome::Committed => "committed",
            Outcome::NoEffect => "no_effect",
            Outcome::Refused => "refused",
            Outcome::Cancelled => "cancelled",
            Outcome::Unknown => "unknown",
        }
    }
}

/// The key event behind a command.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KeyInput {
    pub chord: String,
    pub repeat: bool,
    /// The posted key's ticket; `None` for a synchronous key-down.
    pub ticket: Option<u64>,
}

/// The kind of the result of `solve.plan.take`. Its value is the tool that was taken over, or null.
pub const TAKEN: &str = "plan";

/// A completed job's typed result.
#[derive(Clone, Debug, PartialEq)]
pub struct Typed {
    /// `program_value`, `preview`, `preview_refused`, `comparison`, `repair_list` or `document`; `view` for a view
    /// job's; `check` for the check of a draft; `endgame_check` for that of a construction of the last
    /// buffer ([`c600_command::layer::endgame`]); `macro_comparison`, `macro_check` and `reference_check` for what is said of
    /// the solver's macros ([`c600_command::layer::compare`]); [`TAKEN`] for a take-over of the plan.
    pub kind: &'static str,
    /// The digest its completion names.
    pub digest: String,
    pub value: Value,
    /// The revision it was made for.
    pub made: Revision,
    /// The records a preview's draft read.
    pub reads: Option<ResolvedDraft>,
    /// What a preview's word moves (`Preview::effect_json`).
    pub effect: Option<Value>,
}

impl Typed {
    /// A result that names no effect and reads no record.
    pub fn of(kind: &'static str, digest: String, value: Value, made: Revision) -> Typed {
        Typed { kind, digest, value, made, reads: None, effect: None }
    }
}

/// One command's outcome, as the session's reconciliation found it. See the module's documentation.
#[derive(Clone)]
pub struct Step {
    pub source: Source,
    pub input: Option<KeyInput>,
    pub command: Option<String>,
    pub request: Option<String>,
    pub row: Option<String>,
    pub args: Value,
    pub outcome: Outcome,
    pub status: Option<&'static str>,
    pub code: Option<String>,
    pub message: Option<String>,
    pub preview: Option<u64>,
    pub job: Option<u64>,
    pub result: Option<Typed>,
    pub rollback: Option<Value>,
    /// The document that the command was about ([`crate::services`]).
    pub document: Option<Value>,
    pub before: Option<Position>,
    pub after: Position,
    /// The session's head, on the last step of a reconciliation that moved it: what the display adopts.
    pub head: Option<Head>,
}

/// Whether the mechanical state differs between two positions: the session, the mode or the state's digest. Only this
/// reaches the adoption worker.
pub fn moved(before: &Revision, after: &Revision) -> bool {
    (&before.session, before.mode, &before.digest) != (&after.session, after.mode, &after.digest)
}

impl Step {
    /// A change that no command of the shell explains, or a session's opening.
    pub fn session(before: Option<Position>, after: Position) -> Step {
        Step {
            source: Source::Session,
            input: None,
            command: None,
            request: None,
            row: None,
            args: Value::Null,
            outcome: Outcome::Committed,
            status: None,
            code: None,
            message: None,
            preview: None,
            job: None,
            result: None,
            rollback: None,
            document: None,
            before,
            after,
            head: None,
        }
    }

    /// The layer's answer to a command, or the shell's refusal to send it, between two positions.
    pub fn of(
        source: Source,
        row: String,
        args: Value,
        answer: &Result<Receipt, LayerError>,
        before: Position,
        after: Position,
    ) -> Step {
        let mut step = Step::session(Some(before), after);
        step.source = source;
        step.row = Some(row);
        step.preview = args.get("preview").and_then(Value::as_i64).and_then(|id| u64::try_from(id).ok());
        step.args = args;
        let changed = step.before.as_ref() != Some(&step.after);
        let took = |changed| if changed { Outcome::Committed } else { Outcome::NoEffect };
        let refuse = |step: &mut Step, error: &LayerError| {
            // The menu's identity turns nothing: the layer refuses it, and the press simply has no effect.
            let identity = error.code == c600_kernel::codes::RECIPE_SHAPE
                && letters(&step.args).is_some_and(|word| word.iter().all(|&(_, item)| item == 0));
            step.outcome = if identity { Outcome::NoEffect } else { Outcome::Refused };
            step.code = Some(error.code.to_owned());
            step.message = Some(error.detail.clone());
        };
        match answer {
            Err(error) => refuse(&mut step, error),
            Ok(receipt) => {
                step.command = Some(receipt.command.clone());
                step.request = Some(receipt.request.clone());
                step.job = receipt.job;
                step.status = Some(receipt.status.name());
                match &receipt.status {
                    Status::Committed(_) | Status::Completed(_) | Status::Accepted => step.outcome = took(changed),
                    Status::Refused(error) | Status::Failed(error) => refuse(&mut step, error),
                    Status::Cancelled(reason) => {
                        step.outcome = Outcome::Cancelled;
                        let (code, message) = match reason {
                            CancelReason::ByUser => (c600_command::code::BY_USER, "it was stopped".to_owned()),
                            CancelReason::Superseded(by) => (crate::view::SUPERSEDED, format!("{by} replaced it")),
                            CancelReason::ReplacedRevision => {
                                (c600_command::code::REVISION_REPLACED, "the state it read was replaced".to_owned())
                            }
                            CancelReason::Budget => ("m6h:cancelled.budget", "it used up its budget".to_owned()),
                        };
                        step.code = Some(code.to_owned());
                        step.message = Some(message);
                    }
                    Status::UnknownOutcome | Status::Running(_) => step.outcome = Outcome::Unknown,
                }
            }
        }
        step
    }

    /// Whether the command changed the mechanical state.
    pub fn moved(&self) -> bool {
        self.before.as_ref().is_none_or(|before| moved(&before.revision, &self.after.revision))
    }

    /// Whether the step is a twist or a word that the layer committed: what the strict control replays.
    pub(crate) fn twisted(&self) -> bool {
        matches!(self.source, Source::Key | Source::Invoke) && self.status == Some("committed") && twists(&self.args)
    }
}

// ----- the receipt's JSON

fn text(value: Option<&str>) -> Value {
    value.map_or(Value::Null, |value| Value::String(value.to_owned()))
}

fn number(value: u64) -> Value {
    Value::Int(value as i64)
}

fn count(value: Option<u64>) -> Value {
    value.map_or(Value::Null, number)
}

/// How a history got from one position to another, and in how many steps: a new step when its newest action was done
/// after `order`, else an undo or a redo by the way its cursor went. A step taken back waits to be repeated. One that is
/// gone, since a later action wrote what it had written, was not taken back.
fn how(before: &HistoryPosition, after: &HistoryPosition, order: u64) -> Option<(&'static str, u64)> {
    if before == after {
        None
    } else if after.undo_target.is_some_and(|newest| newest > order) {
        Some(("step", after.undo.saturating_sub(before.undo).max(1)))
    } else if after.undo < before.undo && after.redo > before.redo {
        Some(("undo", before.undo - after.undo))
    } else if after.undo > before.undo {
        Some(("redo", after.undo - before.undo))
    } else {
        None
    }
}

/// The moments the solve earned between two positions. An opening that finds a turn landed whose fate was unknown gives
/// the turn's moment; another solve's moments, and those from before the handle's first session, are not this step's.
fn moments_json(before: Option<&Position>, after: &Position) -> Value {
    let since = before.filter(|before| before.revision.session == after.revision.session).map(|before| before.order);
    let earned = after.moments.iter().filter(|moment| since.is_some_and(|order| moment.entry > order));
    Value::Array(earned.map(moment_json).collect())
}

pub(crate) fn moment_json(moment: &Moment) -> Value {
    json::object([
        ("moment", text(Some(moment.kind.name()))),
        ("entry", number(moment.entry)),
        ("left", number(moment.left as u64)),
        ("orbit", moment.kind.orbit().map_or(Value::Null, |orbit| Value::Int(orbit.into()))),
        ("block", text(moment.kind.block())),
    ])
}

fn history_json(before: Option<&Position>, after: &Position) -> Value {
    let place =
        |at: &HistoryPosition| json::object([("cursor", number(at.undo)), ("length", number(at.undo + at.redo))]);
    let side = |of: fn(&Position) -> &HistoryPosition| {
        let hint = |target: Option<u64>| {
            target.map_or(Value::Null, |target| c600_command::ActionHint { order: after.order, target }.to_json())
        };
        json::object([
            ("before", before.map_or(Value::Null, |before| place(of(before)))),
            ("after", place(of(after))),
            ("undo", hint(of(after).undo_target)),
            ("redo", hint(of(after).redo_target)),
        ])
    };
    // A new step is of the history whose newest step it is, also where it took steps of another one away. An action that
    // stands in none changes none, whatever it took away.
    let change = before.and_then(|before| {
        let sides = [
            ("mechanical", &before.moves, &after.moves),
            ("workspace", &before.layout, &after.layout),
            ("desk", &before.desk, &after.desk),
        ];
        let went = || sides.iter().filter_map(|(name, was, is)| Some((*name, how(was, is, before.order)?)));
        went().find(|(_, (how, _))| *how == "step").or_else(|| went().next())
    });
    let (changed, how) = change.map_or(("none", None), |(name, how)| (name, Some(how)));
    json::object([
        ("changed", Value::String(changed.to_owned())),
        ("how", text(how.map(|(how, _)| how))),
        ("steps", number(how.map_or(0, |(_, steps)| steps))),
        ("mechanical", side(|at| &at.moves)),
        ("workspace", side(|at| &at.layout)),
        ("desk", side(|at| &at.desk)),
    ])
}

/// A receipt the handle keeps: the step, and what the display did for it.
pub(crate) struct Entry {
    opening: String,
    sequence: u64,
    step: Step,
    /// The first engine revision whose frames show the state after the command.
    engine_revision: u64,
    /// The newest frame submitted before the command was answered: only a later one shows it to the checker.
    after_frame: u64,
    /// The engine revision whose adoption first showed it, for the checker's line.
    adopted: Option<u64>,
}

impl Entry {
    fn json(&self, state: &str) -> Value {
        let step = &self.step;
        let letters = letters(&step.args).map_or(Value::Null, |word| {
            let letter = |(cap, item): (i64, i64)| json::object([("cap", Value::Int(cap)), ("item", Value::Int(item))]);
            Value::Array(word.into_iter().map(letter).collect())
        });
        let result = step.result.as_ref().map_or(Value::Null, |result| {
            let mut told = json::object([("type", text(Some(result.kind))), ("digest", text(Some(&result.digest)))]);
            if let (Value::Object(fields), TAKEN) = (&mut told, result.kind) {
                fields.insert("tool".to_owned(), result.value.clone());
            }
            told
        });
        json::object([
            ("version", Value::Int(RESULTS_VERSION)),
            ("sequence", number(self.sequence)),
            ("opening", text(Some(&self.opening))),
            ("source", text(Some(step.source.name()))),
            ("ticket", count(step.input.as_ref().and_then(|input| input.ticket))),
            ("command", text(step.command.as_deref())),
            ("request", text(step.request.as_deref())),
            ("row", text(step.row.as_deref())),
            ("args", step.args.clone()),
            ("letters", letters),
            ("outcome", text(Some(step.outcome.name()))),
            ("status", text(step.status)),
            ("code", text(step.code.as_deref())),
            ("message", text(step.message.as_deref())),
            ("before", step.before.as_ref().map_or(Value::Null, |before| before.revision.to_json())),
            ("after", step.after.revision.to_json()),
            ("history", history_json(step.before.as_ref(), &step.after)),
            ("preview", count(step.preview)),
            ("job", count(step.job)),
            ("result", result),
            ("moments", moments_json(step.before.as_ref(), &step.after)),
            ("rollback", step.rollback.clone().unwrap_or(Value::Null)),
            ("document", step.document.clone().unwrap_or(Value::Null)),
            (
                "display",
                json::object([("state", text(Some(state))), ("engine_revision", number(self.engine_revision))]),
            ),
        ])
    }

    /// The checker's line: the receipt without its message, arguments, document and the solver's tool, the input event, the
    /// adopted revision and the first confirmed frame that showed it, or null when none did. A user module's row reads
    /// `tool`.
    fn line(&self, state: &str, shown: Option<(&M6hPresented, u64)>) -> Value {
        let mut receipt = self.json(state);
        if let Value::Object(fields) = &mut receipt {
            fields.remove("message");
            fields.remove("args");
            fields.remove("document");
            if let Some(Value::Object(result)) = fields.get_mut("result") {
                result.remove("tool");
            }
            if self.step.row.as_deref().is_some_and(|row| row.starts_with("tool.")) {
                fields.insert("row".to_owned(), Value::String("tool".to_owned()));
            }
            if let Some(Value::Object(stop)) = fields.get_mut("rollback").and_then(|rollback| match rollback {
                Value::Object(rollback) => rollback.get_mut("stop"),
                _ => None,
            }) {
                stop.remove("message");
            }
        }
        let input = self.step.input.as_ref().map_or(Value::Null, |input| {
            json::object([
                ("kind", text(Some("key_down"))),
                ("chord", text(Some(&input.chord))),
                ("repeat", Value::Bool(input.repeat)),
                ("ticket", count(input.ticket)),
            ])
        });
        let presented = shown.map_or(Value::Null, |(row, publication)| {
            json::object([
                ("sequence", number(row.sequence)),
                ("device_epoch", number(row.device_epoch)),
                ("engine_revision", number(row.engine_revision)),
                ("publication_revision", number(publication)),
                ("display_qpc", number(row.display_qpc)),
            ])
        });
        json::object([
            ("version", Value::Int(RESULTS_VERSION)),
            ("receipt", receipt),
            ("input", input),
            ("adopted_revision", count(self.adopted)),
            ("presented", presented),
        ])
    }
}

// ----- the jobs

/// A live job, as [`m6h_jobs`] lists it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct JobRow {
    pub owner: u32,
    pub job: u64,
    pub command: String,
    pub request: String,
    pub row: Option<String>,
    /// Whether it runs; otherwise it waits.
    pub running: bool,
    /// How much of it is done and how much there is, in pairs for a repair list, in transactions for an opening and
    /// in parts for an import;
    /// `None` where nothing counts it.
    pub progress: Option<(u64, u64)>,
}

impl JobRow {
    /// The row with the solve's opening that the job runs in; a research job runs in none.
    fn stamped(&self, opening: &str) -> Value {
        let mut row = self.json();
        if let Value::Object(fields) = &mut row {
            fields.insert("opening".to_owned(), text((self.owner != M6H_JOB_RESEARCH).then_some(opening)));
        }
        row
    }

    fn json(&self) -> Value {
        json::object([
            ("owner", text(Some(OWNERS[self.owner as usize]))),
            ("job", number(self.job)),
            ("command", text(Some(&self.command))),
            ("request", text(Some(&self.request))),
            ("row", text(self.row.as_deref())),
            ("state", text(Some(if self.running { "running" } else { "waiting" }))),
            (
                "progress",
                self.progress.map_or(Value::Null, |(done, total)| {
                    json::object([("done", number(done)), ("total", number(total))])
                }),
            ),
        ])
    }
}

/// A finished job's typed result, as [`m6h_job_result`] answers it.
#[derive(Clone, Debug, PartialEq)]
pub struct ResultRow {
    /// The solve's opening that it was made in; empty for a research job's, which no solve has.
    pub opening: String,
    pub owner: u32,
    pub job: u64,
    pub command: String,
    pub request: String,
    pub row: Option<String>,
    pub kind: &'static str,
    pub digest: String,
    /// A research completion has a revision as well as its data digest.
    pub revision: Option<c600_command::Revision>,
    /// The mechanical state digest or the research data digest.
    pub state: String,
    /// The revision it was made for, of a session's job; of a view job's only the session and the epoch count, and it is
    /// `None` when its session ended.
    pub made: Option<Revision>,
    /// The records a preview's draft read, and what its word moves; see [`Typed`].
    pub reads: Option<ResolvedDraft>,
    pub effect: Option<Value>,
    /// The value; `None` once the handle dropped it ([`VALUES`]), or for a view job's, which has only its digest.
    pub value: Option<Value>,
}

/// What is open now: the solve's opening and the solve, and the research session's data digest and revision.
struct Now<'a> {
    opening: &'a str,
    solve: Option<&'a Turns>,
    data: Option<String>,
    research: Option<&'a Revision>,
}

impl ResultRow {
    /// Whether the result speaks of what is open `now`. A solve's does while its opening, its session and its state are
    /// open, a preview's only under the same protection and records. A research job's belongs to no opening of a solve and
    /// is judged against the research session's data.
    /// A check's does only while nothing that it was made from was changed, not even there and back. What is said of macros
    /// rests on them and on no state.
    fn current(&self, now: &Now<'_>) -> bool {
        if self.owner == M6H_JOB_RESEARCH {
            return now.data.as_deref() == Some(&self.state) && self.revision.as_ref() == now.research;
        }
        let (Some(turns), Some(made)) = (now.solve, &self.made) else { return false };
        let at = &turns.position().revision;
        if matches!(self.kind, "macro_comparison" | "macro_check" | "reference_check") {
            return now.opening == self.opening
                && (&at.session, at.epoch) == (&made.session, made.epoch)
                && turns.session().is_some_and(|now| now.layer.macro_checked(self.job).is_some());
        }
        now.opening == self.opening
            && at.digest == self.state
            && (&at.session, at.epoch) == (&made.session, made.epoch)
            && (!self.kind.starts_with("preview") || at.protection == made.protection)
            && (self.kind != "check" || turns.session().is_some_and(|now| now.layer.checked(self.job).is_some()))
            && self.reads.as_ref().is_none_or(|reads| turns.reads_current(reads))
    }

    /// The row beside what is open `now`.
    fn json(&self, now: &Now<'_>, value: bool) -> Value {
        let research = self.owner == M6H_JOB_RESEARCH;
        let made = self.made.as_ref();
        let mut row = json::object([
            ("opening", text((!research).then_some(self.opening.as_str()))),
            ("owner", text(Some(OWNERS[self.owner as usize]))),
            ("job", number(self.job)),
            ("command", text(Some(&self.command))),
            ("request", text(Some(&self.request))),
            ("row", text(self.row.as_deref())),
            ("type", text(Some(self.kind))),
            ("digest", text(Some(&self.digest))),
            ("state_digest", text(Some(&self.state))),
            ("session", text(made.map(|made| made.session.as_str()))),
            ("epoch", made.map_or(Value::Null, |made| number(made.epoch))),
            ("stale", Value::Bool(!self.current(now))),
            ("dropped", Value::Bool(self.value.is_none())),
        ]);
        if let (Value::Object(fields), true) = (&mut row, value) {
            fields.insert("value".to_owned(), self.value.clone().unwrap_or(Value::Null));
            fields.insert("effect".to_owned(), self.effect.clone().unwrap_or(Value::Null));
        }
        row
    }

    fn named(&self, command: &str, request: &str, digest: &str) -> bool {
        self.command == command
            && (request.is_empty() || self.request == request)
            && (digest.is_empty() || self.digest == digest)
    }
}

// ----- what a handle keeps

/// A handle's receipts, typed results and checker's record.
#[derive(Default)]
pub(crate) struct Results {
    pub(super) view_openings: std::collections::BTreeMap<u64, String>,
    latest: u64,
    entries: VecDeque<Entry>,
    /// The typed results, oldest first.
    kept: VecDeque<ResultRow>,
    /// The checker's switch, its lines not read yet, and while it is on the publication revision each submitted frame
    /// drew.
    record: bool,
    waiting: VecDeque<u64>,
    lines: VecDeque<Value>,
    frames: BTreeMap<u64, u64>,
}

impl Results {
    /// Keeps `row`. The same command's result with the same digest is replaced; an earlier result of another command
    /// stays.
    fn keep(&mut self, row: ResultRow) {
        self.kept.retain(|kept| !(kept.owner == row.owner && kept.named(&row.command, &row.request, &row.digest)));
        self.kept.push_back(row);
        while self.kept.len() > RESULTS {
            self.kept.pop_front();
        }
        if self.kept.len() > VALUES {
            let old = self.kept.len() - VALUES;
            (self.kept[old - 1].value, self.kept[old - 1].effect) = (None, None);
        }
    }

    fn entry(&self, sequence: u64) -> Option<&Entry> {
        let first = self.entries.front()?.sequence;
        self.entries.get(usize::try_from(sequence.checked_sub(first)?).ok()?)
    }

    /// What was refused since the session `opening` was opened, as far as the receipts go back: each row with its code and
    /// the newest entry that the journal had then, oldest first.
    pub(crate) fn refusals<'a>(&'a self, opening: &'a str) -> impl Iterator<Item = (&'a str, &'a str, u64)> {
        let here = self.entries.iter().filter(move |entry| entry.opening == opening);
        let refused = here.map(|entry| &entry.step).filter(|step| step.outcome == Outcome::Refused);
        refused.filter_map(|step| Some((step.row.as_deref()?, step.code.as_deref()?, step.after.order)))
    }

    /// The previews of the session `opening` that touch a closed lock, as far as the receipts go back: each one's word by
    /// its literal digest and the newest entry that the journal had then, oldest first.
    pub(crate) fn stopped<'a>(&'a self, opening: &'a str) -> impl Iterator<Item = (&'a str, u64)> {
        self.entries.iter().filter(move |entry| entry.opening == opening).filter_map(|entry| {
            let effect = entry.step.result.as_ref()?.effect.as_ref()?;
            effect.get("touched")?.as_array().filter(|touched| !touched.is_empty())?;
            Some((effect.get("literal")?.as_str()?, entry.step.after.order))
        })
    }

    /// The document that `command` was about, once it has its receipt.
    pub(crate) fn document(&self, command: &str) -> Option<&Value> {
        let entry = self.entries.iter().rev().find(|entry| entry.step.command.as_deref() == Some(command));
        entry.and_then(|entry| entry.step.document.as_ref())
    }

    /// The tool that `command`, a take-over of the plan, took, or null for none.
    pub(crate) fn taken_tool(&self, command: &str) -> Option<&Value> {
        let entry = self.entries.iter().rev().find(|entry| entry.step.command.as_deref() == Some(command))?;
        entry.step.result.as_ref().filter(|result| result.kind == TAKEN).map(|result| &result.value)
    }

    fn write(&mut self, line: Value) {
        self.lines.push_back(line);
        while self.lines.len() > LINES {
            self.lines.pop_front();
        }
    }

    /// The display adopted engine revision `revision`.
    pub(crate) fn adopted(&mut self, revision: u64) {
        for entry in self.entries.iter_mut().rev() {
            if entry.adopted.is_none() && entry.engine_revision <= revision {
                entry.adopted = Some(revision);
            }
        }
    }

    /// A frame was submitted.
    pub(crate) fn submitted(&mut self, frame: &M6hFrame) {
        if self.record && frame.held == 0 {
            self.frames.insert(frame.sequence, frame.publication_revision);
            while self.frames.len() > crate::view::FRAME_NOTES {
                self.frames.pop_first();
            }
        }
    }

    /// The core confirmed the frame of `row`: every command it is the first to show gets its line.
    pub(crate) fn confirmed(&mut self, row: &M6hPresented) {
        if !self.record {
            return;
        }
        let Some(publication) = self.frames.get(&row.sequence).copied() else { return };
        self.frames.retain(|&sequence, _| sequence > row.sequence);
        let shows = |entry: &Entry| {
            entry.engine_revision <= row.engine_revision.min(publication) && entry.after_frame < row.sequence
        };
        while let Some(entry) = self.waiting.front().and_then(|&sequence| self.entry(sequence)) {
            if !shows(entry) {
                break;
            }
            let line = entry.line("current", Some((row, publication)));
            self.waiting.pop_front();
            self.write(line);
        }
    }
}

impl ShellHost {
    /// Hands the session's steps since the last call to the display and to the receipts: the one place where a command's
    /// outcome reaches either. A step that moved the state is deferred at the next engine revision ([`ShellHost::defer`]);
    /// no other step is.
    pub(crate) fn reconcile(&mut self) {
        let steps = self.turns.as_mut().map(crate::turns::Turns::take_steps).unwrap_or_default();
        self.apply(steps);
    }

    /// [`ShellHost::reconcile`] of `steps`.
    pub(crate) fn apply(&mut self, mut steps: Vec<Step>) {
        // The engine revision that shows the state after each step: a playback's step that a later one replaced in the
        // same reconciliation has no head of its own and is first shown by the later one's.
        let mut shown = vec![Some(self.assigned); steps.len()];
        let mut current = Some(self.assigned);
        for (step, at) in steps.iter_mut().zip(&mut shown) {
            match step.head.take() {
                Some(head) => {
                    if let Some(turns) = &self.turns { turns.solve.handed(&mut self._recorded, Some(step.after.order), self.assigned + 1); }
                    current = Some(self.defer(head));
                }
                None if step.moved() => current = None,
                None => {}
            }
            *at = current;
        }
        let mut next = self.assigned;
        for at in shown.iter_mut().rev() {
            next = *at.get_or_insert(next);
        }
        for (step, at) in steps.into_iter().zip(shown) {
            self.receive(step, at.unwrap_or(self.assigned));
        }
        crate::lessons::used::follow(self);
    }

    /// Numbers and keeps the receipt of `step`, first shown at `engine_revision`.
    pub(crate) fn receive(&mut self, step: Step, engine_revision: u64) {
        // K2 P7-03: the observation is of the head after the newest step. An ending session has given up `turns`.
        if let Some(turns) = &self.turns {
            self.observation.stands(&self.opening, turns.menu_set(), &step.after.revision, engine_revision);
            self.jumble.stands(&self.opening, turns.menu_set(), &step.after.revision, engine_revision);
        }
        if let (Some(typed), Some(job)) = (&step.result, step.job) {
            self.results.keep(ResultRow {
                opening: self.opening.clone(),
                owner: M6H_JOB_SESSION,
                job,
                command: step.command.clone().unwrap_or_default(),
                request: step.request.clone().unwrap_or_default(),
                row: step.row.clone(),
                kind: typed.kind,
                digest: typed.digest.clone(),
                revision: None,
                state: typed.made.digest.clone(),
                made: Some(typed.made.clone()),
                reads: typed.reads.clone(),
                effect: typed.effect.clone(),
                value: Some(typed.value.clone()),
            });
        }
        self.results.latest += 1;
        let sequence = self.results.latest;
        let adopted = (engine_revision <= self.revision).then_some(self.revision);
        let after_frame = self.last_frame.sequence;
        // A session's opening is no command, so the checker gets no line for it, nor for one that ended without its solve.
        let ended = step.source == Source::Job && step.command.is_none();
        if self.results.record && step.row.is_some() && !ended {
            self.results.waiting.push_back(sequence);
        }
        self.results.entries.push_back(Entry {
            opening: self.opening.clone(),
            sequence,
            step,
            engine_revision,
            after_frame,
            adopted,
        });
        if self.results.entries.len() > RECEIPTS {
            if self.results.waiting.front() == self.results.entries.front().map(|entry| &entry.sequence) {
                self.write_unshown();
            }
            self.results.entries.pop_front();
        }
    }

    /// Writes the checker's line of the oldest command that no confirmed frame has shown.
    fn write_unshown(&mut self) {
        let Some(sequence) = self.results.waiting.pop_front() else { return };
        let line = self.results.entry(sequence).map(|e| e.line(self.display_state(e.engine_revision), None));
        if let Some(line) = line {
            self.results.write(line);
        }
    }

    /// What the display shows of engine revision `revision`: `current` once the view's installed publication is of it or
    /// a later one, `awaiting_recovery` while a picture that failed or a lost device stands before it, else `pending`.
    fn display_state(&self, revision: u64) -> &'static str {
        let installed = self.host.installed(VIEW);
        if installed.is_some_and(|i| i.available && i.publication.base.state >= revision) {
            "current"
        } else if self.awaiting.as_ref().is_some_and(|awaiting| awaiting.revision >= revision) || self.device_lost() {
            "awaiting_recovery"
        } else {
            "pending"
        }
    }

    /// The live jobs of every owner. Those of a session that a long act has are the ones that went on when it began.
    fn jobs(&mut self) -> Result<Vec<JobRow>, Failure> {
        let settled = self.settle_keys(Wait::Short);
        if self.keys.long().is_none() {
            settled?;
        }
        let mut jobs = self.turns.as_ref().map_or_else(|| self.keys.jobs.clone(), |turns| turns.live_jobs());
        if let Some(run) = &self.views.run {
            jobs.push(JobRow {
                owner: M6H_JOB_VIEW,
                job: run.ticket,
                command: view_command(run.ticket),
                request: run.digest.clone(),
                row: None,
                running: run.delivered || self.running_view_job() == run.ticket,
                progress: None,
            });
        }
        if let Some(research) = Refusal::optional(crate::research::jobs(&self.research)).map_err(refused)? {
            jobs.extend(research);
        }
        self.poll_pose_trees();
        jobs.extend(self.trees.jobs());
        self.land_opening();
        jobs.extend(self.openings.job());
        self.land_import();
        jobs.extend(self.imports.job());
        Ok(jobs)
    }

    /// The typed results of every owner, oldest first within one. The kept ones are lent: the value of a long preview
    /// takes milliseconds to copy, and the window lists the results while it draws.
    fn finished(&self) -> Result<Vec<Cow<'_, ResultRow>>, Failure> {
        let mut rows: Vec<_> = self.results.kept.iter().map(Cow::Borrowed).collect();
        let views = self
            .views
            .records
            .iter()
            .filter(|(_, record)| record.kind == M6H_VIEW_KIND_RUN && record.status == M6H_VIEW_STATUS_PUBLISHED);
        let views = views.map(|(&ticket, record)| ResultRow {
            opening: self.results.view_openings.get(&ticket).cloned().unwrap_or_else(|| self.opening.clone()),
            owner: M6H_JOB_VIEW,
            job: ticket,
            command: view_command(ticket),
            request: hex_bytes(&record.digest),
            row: None,
            kind: "view",
            revision: None,
            digest: record.value.map(|digest| hex_bytes(&digest)).unwrap_or_default(),
            state: self.digests.get(&record.revision).cloned().unwrap_or_default(),
            made: self.revision_now().filter(|_| record.revision >= self.start).cloned(),
            reads: None,
            effect: None,
            value: None,
        });
        rows.extend(views.map(Cow::Owned));
        if let Some(research) = Refusal::optional(crate::research::results(&self.research)).map_err(refused)? {
            rows.extend(research.into_iter().map(Cow::Owned));
        }
        Ok(rows)
    }

    /// The solve and the research session's data and revision, which results are judged against.
    fn now(&self) -> Now<'_> {
        Now {
            opening: &self.opening,
            solve: self.turns.as_ref(),
            data: crate::research::current(&self.research),
            research: crate::research::revision(&self.research),
        }
    }

    /// The open solve's revision.
    fn revision_now(&self) -> Option<&Revision> {
        self.turns.as_ref().map(|turns| &turns.position().revision)
    }
    fn cancel(&mut self, owner: u32, job: u64) -> Result<(bool, Option<Refusal>), Failure> {
        let live = |jobs: Vec<JobRow>| jobs.iter().any(|row| (row.owner, row.job) == (owner, job));
        if owner == M6H_JOB_RESEARCH {
            return Ok(match crate::research::cancel(&mut self.research, job) {
                Ok(()) => (true, None),
                Err(why) => (false, Some(why)),
            });
        }
        if !live(self.jobs()?) {
            let name = OWNERS
                .get(owner as usize)
                .ok_or_else(|| (M6H_E_INVALID_ARGUMENT, format!("{owner} is not a job owner of this interface")))?;
            return Ok((false, Some(Refusal::new("m6h:job.not_live", format!("the {name} job {job} is not live")))));
        }
        match owner {
            M6H_JOB_SESSION if self.keys.long().is_some() => {
                let (row, args) = (c600_command::JOB_STOP_ROW.to_owned(), json::object([("job", number(job))]));
                self.keys.post(Input::Act { row, args, press: crate::evidence::pressed() });
            }
            M6H_JOB_SESSION => {
                let args = json::object([("job", number(job))]);
                let answer = self.turns()?.invoke(c600_command::JOB_STOP_ROW, args).map_err(|e| (M6H_E_HOST, e))?;
                self.reconcile();
                let _ = self.sync_preview();
                if let Status::Refused(error) | Status::Failed(error) = &answer.status {
                    return Ok((false, Some(Refusal::new(error.code, error.detail.clone()))));
                }
            }
            M6H_JOB_VIEW => {
                if self.trees.holds_live(job) {
                    let cancelled = self.trees.cancel(job);
                    self.poll_pose_trees();
                    let why = (!cancelled)
                        .then(|| Refusal::new("m6h:job.not_live", format!("the view job {job} is not live")));
                    return Ok((cancelled, why));
                }
                self.host.cancel(c600_display::plan::CommandId(job));
                self.settle_views();
            }
            M6H_JOB_OPENING => self.stop_opening(),
            M6H_JOB_IMPORT => {
                if let Some(late) = self.stop_import() {
                    return Ok((false, Some(late)));
                }
            }
            _ => unreachable!("validated job owner"),
        }
        Ok((!live(self.jobs()?), None))
    }
}

/// The command name a view job's result is read by.
fn view_command(ticket: u64) -> String {
    format!("view/{ticket}")
}

/// A module's refusal as the C interface answers it.
pub(crate) fn refused(refusal: Refusal) -> Failure {
    (M6H_E_HOST, refusal.to_string())
}

// ----- the C interface

/// The receipts after number `after`, oldest first ([`crate::m6h_answer`]):
/// `{"version", "oldest", "latest", "receipts"}`, each receipt as the module's documentation gives it, its `display`
/// as it is at the call. `oldest` is the oldest number the handle still keeps: above `after` + 1, receipts were dropped
/// ([`RECEIPTS`]). `*out_latest`, when not null, gets the newest number, so a caller that has it already skips the
/// answer. The read changes nothing. A posted key's receipt is there at the latest when [`crate::m6h_key_poll`] answers
/// the key.
///
/// # Safety
///
/// `handle` is a live handle that no other thread is using; `out_latest` is null or writable.
#[no_mangle]
pub unsafe extern "C" fn m6h_receipts(handle: *mut ShellHost, after: u64, out_latest: *mut u64) -> i32 {
    // SAFETY: the contract.
    unsafe {
        with_host(handle, |shell| {
            let results = &shell.results;
            let receipts = results.entries.iter().filter(|entry| entry.sequence > after);
            let receipts = receipts.map(|entry| entry.json(shell.display_state(entry.engine_revision))).collect();
            let answer = json::object([
                ("version", Value::Int(RESULTS_VERSION)),
                ("oldest", number(results.entries.front().map_or(0, |entry| entry.sequence))),
                ("latest", number(results.latest)),
                ("receipts", Value::Array(receipts)),
            ]);
            if !out_latest.is_null() {
                out_latest.write(results.latest);
            }
            shell.answer = answer.canonical();
            Ok(())
        })
    }
}

/// The live jobs of every owner and the finished jobs' results ([`crate::m6h_answer`]): `{"version", "jobs", "results"}`.
/// A job is `{"owner", "job", "command", "request", "row", "state", "progress"}` (`waiting` or `running`; `row` is null
/// for a job no row started; `progress` is `{"done", "total"}` in pairs for a repair list that runs and in transactions
/// for a solve that is being opened, once they are counted, and null otherwise; a check's is in letters), a result
/// `{"owner", "job", "command", "request", "row", "type", "digest", "state_digest", "session", "epoch", "stale",
/// "dropped"}`, where `session` and `epoch` say where it was made.
///
/// # Safety
///
/// `handle` is a live handle that no other thread is using.
#[no_mangle]
pub unsafe extern "C" fn m6h_jobs(handle: *mut ShellHost) -> i32 {
    // SAFETY: the contract.
    unsafe {
        with_host(handle, |shell| {
            crate::research::pump(&mut shell.research).map_err(refused)?;
            // The results are judged against the session, which a long act has.
            shell.settle_keys(Wait::Short)?;
            let jobs = shell.jobs()?;
            let results = shell.finished()?;
            let results = results.iter().map(|row| row.json(&shell.now(), false)).collect();
            shell.answer = json::object([
                ("version", Value::Int(RESULTS_VERSION)),
                ("jobs", Value::Array(jobs.iter().map(|row| row.stamped(&shell.opening)).collect())),
                ("results", Value::Array(results)),
            ])
            .canonical();
            Ok(())
        })
    }
}

/// The newest typed result of the command `command`, with the request `request` and the digest `digest` when they are
/// not empty (all UTF-8 with their lengths): [`crate::m6h_answer`] gives [`m6h_jobs`]'s result object with `version`,
/// `value` and `effect`, or `null` when the handle has none. `effect` is what a preview's word moves
/// (`c600_command::Preview::effect_json`), and null for every other result. `stale` is true once the session's state is
/// not the one the result was made for, and in every other session and epoch, and for a preview also once the protection
/// or a record it read changed; `dropped` when only its digest is left.
///
/// # Safety
///
/// `handle` is a live handle that no other thread is using; each text is null with length 0 or points to its readable
/// bytes.
#[no_mangle]
pub unsafe extern "C" fn m6h_job_result(
    handle: *mut ShellHost,
    command: *const u8,
    command_len: usize,
    request: *const u8,
    request_len: usize,
    digest: *const u8,
    digest_len: usize,
) -> i32 {
    // SAFETY: the contract.
    unsafe {
        with_host(handle, |shell| {
            let text = |text: *const u8, len: usize, what: &str| match (text.is_null(), len) {
                (true, 0) => Ok(""),
                _ => utf8(text, len, what),
            };
            let command = utf8(command, command_len, "command ID")?;
            let request = text(request, request_len, "request digest")?;
            let digest = text(digest, digest_len, "result digest")?;
            shell.settle_keys(Wait::Short)?;
            crate::research::pump(&mut shell.research).map_err(refused)?;
            let found = shell.finished()?.into_iter().rev().find(|row| row.named(command, request, digest));
            shell.answer = found.map_or_else(
                || "null".to_owned(),
                |row| {
                    let mut answer = row.json(&shell.now(), true);
                    shell._recorded.list(&row, &answer);
                    if let Value::Object(fields) = &mut answer {
                        fields.insert("version".to_owned(), Value::Int(RESULTS_VERSION));
                    }
                    answer.canonical()
                },
            );
            Ok(())
        })
    }
}

/// Cancels the live job `job` of `owner` ([`M6H_JOB_SESSION`], [`M6H_JOB_VIEW`], [`M6H_JOB_RESEARCH`] or
/// [`M6H_JOB_OPENING`], whose receipt follows once its worker has let go of the folder). A job that is
/// cancelled publishes nothing, and an earlier result stays. `*out_cancelled`, when not null, gets 1 when the job
/// ended by this call and 0 otherwise; [`crate::m6h_answer`] gives `{"version", "cancelled", "code", "message"}`, the
/// last two null or why it did not end. A cancelled session job's command gets its receipt, and so does the cancel. A
/// research job that has published its result answers `m6h:job.too_late`, and one that is being published just now
/// `m6h:job.publishing`: its status or receipt then tells the outcome. The opening of a new research session of which
/// nobody can say whether it was made answers `m6h:job.uncertain`. One that was cancelled before, or failed, answers
/// `m6h:job.not_live`, as an unknown one does. A job of the session that a long act has ([`crate::acts`]) is cancelled as
/// soon as that act has ended.
///
/// # Safety
///
/// `handle` is a live handle that no other thread is using; `out_cancelled` is null or writable.
#[no_mangle]
pub unsafe extern "C" fn m6h_job_cancel(handle: *mut ShellHost, owner: u32, job: u64, out_cancelled: *mut u32) -> i32 {
    // SAFETY: the contract.
    unsafe {
        with_host(handle, |shell| {
            if !out_cancelled.is_null() {
                out_cancelled.write(0);
            }
            let (cancelled, why) = shell.cancel(owner, job)?;
            if !out_cancelled.is_null() {
                out_cancelled.write(u32::from(cancelled));
            }
            shell.answer = json::object([
                ("version", Value::Int(RESULTS_VERSION)),
                ("cancelled", Value::Bool(cancelled)),
                ("code", text(why.as_ref().map(|why| why.code))),
                ("message", text(why.as_ref().map(|why| why.message.as_str()))),
            ])
            .canonical();
            Ok(())
        })
    }
}

/// Switches the checker's record on (`on` 1) or off (0); it is off until the first call. While it is on, every command
/// answered from then on makes one line for the shell's event log ([`m6h_record_lines`]). Another value answers
/// [`M6H_E_INVALID_ARGUMENT`]. Switching it off drops the lines not read yet.
///
/// # Safety
///
/// `handle` is a live handle that no other thread is using.
#[no_mangle]
pub unsafe extern "C" fn m6h_record(handle: *mut ShellHost, on: u32) -> i32 {
    // SAFETY: the contract.
    unsafe {
        with_host(handle, |shell| {
            let results = &mut shell.results;
            match on {
                0 => {
                    results.record = false;
                    results.waiting.clear();
                    results.lines.clear();
                    results.frames.clear();
                }
                1 => results.record = true,
                other => {
                    return Err((M6H_E_INVALID_ARGUMENT, format!("{other} is not a switch of this interface")));
                }
            }
            Ok(())
        })
    }
}

/// Takes the checker's lines that are ready, in the order of their receipts ([`crate::m6h_answer`]): an array of
/// `{"version", "receipt", "input", "adopted_revision", "presented"}`. `receipt` is the receipt without its `message` and
/// `args` and without the tool that a take-over of the plan names; `input` is `{"kind", "chord", "repeat", "ticket"}` of
/// the key behind it, or null; `presented` is the first confirmed frame that showed the state after the command,
/// `{"sequence", "device_epoch", "engine_revision", "publication_revision", "display_qpc"}`. A line is ready once that
/// frame was read ([`crate::m6h_read_presented`]); at the session's close the rest become ready with `presented` null.
/// `*out_count`, when not null, gets their number.
///
/// # Safety
///
/// `handle` is a live handle that no other thread is using; `out_count` is null or writable.
#[no_mangle]
pub unsafe extern "C" fn m6h_record_lines(handle: *mut ShellHost, out_count: *mut u32) -> i32 {
    // SAFETY: the contract.
    unsafe {
        with_host(handle, |shell| {
            if shell.turns.is_none() && !shell.keys.flying() {
                while !shell.results.waiting.is_empty() {
                    shell.write_unshown();
                }
            }
            let lines: Vec<Value> = shell.results.lines.drain(..).collect();
            if !out_count.is_null() {
                out_count.write(lines.len() as u32);
            }
            shell.answer = Value::Array(lines).canonical();
            Ok(())
        })
    }
}
