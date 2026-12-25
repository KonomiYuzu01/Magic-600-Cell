//! What the folder of the overlay file knows of the steps of the sessions' histories (K2's package C2; draft).
//!
//! The file's format has no field for a session, so each version of the file may have a note beside it,
//! `notes/<digest of the file>.json`. It names, for each session, the last changes of the customisations that had their
//! turn before that version was written, by the version that has it or by a later one that took its place. A note is written
//! before its version is published and speaks of that version alone, so the one rename that publishes the file makes the
//! note's facts hold too. It carries on what the note of the version before it says.
//!
//! A note also names the last step whose layout the window has shown, which no file holds.

use std::collections::BTreeMap;

use c600_kernel::json::{self, Value};

/// The subfolder of the notes (`notes/<digest>.json`).
pub const NOTES: &str = "notes";
const FORMAT: &str = "magic600-overlay-note";
const VERSION: i64 = 1;

/// What the notes say of a step that is not in the file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Noted {
    /// The file was written after the step had its turn, so the settings before the step are there on purpose.
    Settled,
    /// The step had its turn in another version of the file, or a note cannot be read: with the sentence for it.
    Unclear(&'static str),
    /// No note names the step, so it never had its turn.
    Never,
}

/// The steps by session, each step by its own digest, the latest one last. Only the last step of a session is asked for;
/// the few before it are kept for sessions that have one name, as those of measured runs do.
type Steps = BTreeMap<String, Vec<String>>;
/// How many steps of a session a note names.
const KEPT: usize = 8;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Note {
    /// The last steps of each session that had their turn.
    pub steps: Steps,
    /// The last steps of each session whose layout the window has shown.
    pub shown: Steps,
}

impl Note {
    /// The note that `bytes` hold; none for anything else.
    pub fn parse(bytes: &[u8]) -> Option<Note> {
        let value = json::parse(bytes).ok()?;
        let fields = value.as_object().filter(|fields| fields.len() == 4)?;
        let headed = fields.get("format").and_then(Value::as_str) == Some(FORMAT)
            && fields.get("version").and_then(Value::as_i64) == Some(VERSION);
        let steps = |name: &str| -> Option<Steps> {
            let each = fields.get(name)?.as_object()?.iter();
            let text = |step: &Value| step.as_str().map(str::to_owned);
            each.map(|(at, steps)| Some((at.clone(), steps.as_array()?.iter().map(text).collect::<Option<_>>()?)))
                .collect()
        };
        headed.then_some(())?;
        Some(Note { steps: steps("steps")?, shown: steps("shown")? })
    }

    pub fn text(&self) -> String {
        let steps = |steps: &Steps| {
            let list = |steps: &Vec<String>| Value::Array(steps.iter().cloned().map(Value::String).collect());
            Value::Object(steps.iter().map(|(at, steps)| (at.clone(), list(steps))).collect())
        };
        let note = json::object([
            ("format", Value::String(FORMAT.into())),
            ("version", Value::Int(VERSION)),
            ("steps", steps(&self.steps)),
            ("shown", steps(&self.shown)),
        ]);
        note.canonical() + "\n"
    }

    /// Takes over what `later` says.
    pub fn extend(&mut self, later: Note) {
        for (mine, later) in [(&mut self.steps, later.steps), (&mut self.shown, later.shown)] {
            for (session, step) in later.iter().flat_map(|(at, steps)| steps.iter().map(move |step| (at, step))) {
                add(mine, session, step);
            }
        }
    }
}

/// Names `step` as the last one of `session` in `steps`.
pub(crate) fn add(steps: &mut Steps, session: &str, step: &str) {
    let held = steps.entry(session.to_owned()).or_default();
    held.retain(|one| one != step);
    held.push(step.to_owned());
    held.drain(..held.len().saturating_sub(KEPT));
}

/// Whether `steps` names `step` of `session`.
pub(crate) fn names(steps: &Steps, session: &str, step: &str) -> bool {
    steps.get(session).is_some_and(|held| held.iter().any(|one| one == step))
}
