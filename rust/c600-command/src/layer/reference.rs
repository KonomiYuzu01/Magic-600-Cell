//! `reference.set {word}` (H-08; K2 P6.24; ADR-D01.8; U3-075, U5-029, U6-027; draft): the one word R that the solver keeps as
//! their reference, which the window offers first where a macro is brought to a reference (`macro.variant.create`) or held
//! against one (`macro.reference.check`).
//!
//! - It is the record [`RECORD`], `{"word": [part]}` or `{"word": []}`, with the part in the form that a phase of the draft
//!   has: a macro by its version and digest, or turns. The empty list is the identity, the reference that changes nothing,
//!   and is something else than no reference.
//! - `word` is a macro at its version; `{"recipe": [...]}` or `{"text": ...}`, as `macro.add` takes them; or `{"history":
//!   {"first", "last"}}`, the turns of a stretch of the history, which then stand in the record. Turns that somebody else than
//!   the solver had a part in come as a macro, which keeps whose they are. More than [`TURNS`] turns come as one too.
//! - Keeping it turns, previews and saves nothing, and nothing looks at a target or a state. It is one step of the desk's
//!   history. A kept word changes no variant that stands and passes no check by itself: each row that takes a reference names it.
//! - A macro that has another version since is not replaced by the newer one: [`CommandLayer::reference_word`] says why the word
//!   cannot be used, and the solver names another.
//! - Before this row the name was free. What another row wrote there is no reference ([`read`]).

use super::solving::{entered, literal};
use super::*;

pub const SET: &str = "reference.set";
/// The prefix of the record, under which no other row writes ([`super::OWNERS`]).
pub const PREFIX: &str = "reference/";
pub const RECORD: &str = "reference/word";
pub(super) const ROWS: [&str; 1] = [SET];
/// The most turns that stand in the record itself, so that a reading of it fits into one answer.
pub const TURNS: usize = 8_000;

pub(super) fn row(id: &str) -> bool {
    ROWS.contains(&id)
}

/// The value of the record that keeps the parts `word`.
fn value(word: &[Value]) -> RecordValue {
    let payload = json::object([("word", Value::Array(word.to_vec()))]);
    let provenance = format!("{SET}/{RECORD}/{}", digest(&payload));
    RecordValue { payload, provenance }
}

/// Whether `part` is one that the row writes: turns, or a macro that stood at a version.
fn is_part(part: &Value) -> bool {
    let turns = || entered(part).is_some_and(|turns| (1..=TURNS).contains(&turns.len()) && *part == literal(turns));
    asked(part).is_some() || turns()
}

/// The `MacroRevisionRef` of a part that pins a macro.
fn asked(part: &Value) -> Option<Value> {
    let fields = part.as_object().filter(|fields| fields.len() == 3)?;
    fields.get("digest")?.as_str()?;
    let named =
        json::object(["record", "version"].map(|name| (name, fields.get(name).cloned().unwrap_or(Value::Null))));
    library::MacroRevisionRef::from_json(&named).map(|_| named)
}

/// The parts that the row wrote as `held` of the record `name`, and `None` for anything else.
pub(super) fn read(name: &str, held: &RecordValue) -> Option<Vec<Value>> {
    let word = held.payload.get("word")?.as_array().filter(|word| name == RECORD && word.len() <= 1)?;
    (word.iter().all(is_part) && value(word) == *held).then(|| word.to_vec())
}

fn theirs() -> Error {
    let detail = "somebody else had a part in these turns: save them as a macro, and take that as the reference";
    Error::new(code::NAMED_OBJECT_INVALID, detail)
}

impl<S: Store> CommandLayer<S> {
    /// The turns are those of 600-cell-Full.
    pub(super) fn reference_gate(&self) -> Result<(), Error> {
        self.retained_mode()
    }

    /// The value that the row writes for `args`, whose word is one that a macro can be brought to now.
    pub(super) fn referred(&self, args: &Value) -> Result<RecordValue, Error> {
        let form = |detail: &str| Error::new(code::ARGUMENT_FORM, detail);
        let named = "a reference is a macro at its version, a recipe, a text or a stretch of the history";
        let word = args.get("word").filter(|word| word.as_object().is_some()).ok_or_else(|| form(named))?;
        let only = |key: &str| word.get(key).filter(|_| word.as_object().is_some_and(|fields| fields.len() == 1));
        let parts = if let Some(bounds) = only("history") {
            let run = self.entries_word(bounds)?;
            if !run.blocks.is_empty() {
                return Err(theirs());
            }
            if run.letters.is_empty() {
                Vec::new()
            } else {
                vec![literal(run.letters)]
            }
        } else if only("record").is_some() {
            return Err(form(named));
        } else {
            self.word_part(word)?.into_iter().collect()
        };
        // Typed turns are another's too when they were handed out. What stands in the record would not say so.
        if parts.iter().any(|part| entered(part).is_some()) && !self.parts_word(&parts, true)?.1.is_empty() {
            return Err(theirs());
        }
        self.refers(&parts, true)?;
        Ok(value(&parts))
    }

    /// The number of turns of the word `parts`, when a macro can be brought to it: no scramble is in it, and the kernel reads
    /// it. With `admit`, the host's reader must admit a macro in it, as for a phase of the draft.
    fn refers(&self, parts: &[Value], admit: bool) -> Result<usize, Error> {
        let (letters, ..) = self.parts_word(parts, admit)?;
        if letters.len() > TURNS && parts.iter().any(|part| entered(part).is_some()) {
            let detail =
                format!("more than {TURNS} turns are kept as a macro: save them, and take that as the reference");
            return Err(Error::new(code::NAMED_OBJECT_INVALID, detail));
        }
        if admit {
            self.no_scramble(&letters)?;
        }
        if !letters.is_empty() {
            self.recipe_of(&letters.iter().map(|&turn| i32::try_from(turn).unwrap_or(0)).collect::<Vec<_>>())?;
        }
        Ok(letters.len())
    }

    /// `reference.set {word}`: one record write, which one step of the desk's history takes back.
    pub(super) fn write_reference(
        &mut self,
        caller: &Caller,
        invocation: &Invocation,
        request: &str,
    ) -> Result<(Option<u64>, Status), Error> {
        self.reference_gate()?;
        let value = self.referred(&invocation.args)?;
        let adoption = self.plan_record(Meta::of(caller, invocation, request), RECORD.to_owned(), value);
        self.transact(adoption)
    }

    /// The `MacroRevisionRef` of a part that pins a macro: at the version that stands, when the macro is the pinned one, else
    /// as it was pinned.
    fn standing(&self, part: &Value) -> Option<Value> {
        let mut named = asked(part)?;
        let record = part.get("record")?.as_str()?;
        let stands = RecordRead::of(record, self.records.get(record));
        if let Value::Object(fields) = &mut named {
            if part.get("digest")?.as_str() == Some(&*stands.digest) {
                fields.insert("version".to_owned(), Value::Int(stands.version as i64));
            }
        }
        Some(named)
    }

    /// The kept reference, `{"reference": null | {"word", "turns", "refusal"}}`. `word` is what a transform takes as
    /// `{"reference": word}`: a macro, at the version that has the pinned record now, since undo and redo give the same one
    /// another version; or a recipe, empty for the identity. `refusal` is null, or `{"code",
    /// "message"}` of a word that no row would take now, as of a macro that has another version since; then `turns` is null.
    pub fn reference_word(&self) -> Value {
        let kept = self.record(RECORD).and_then(|held| read(RECORD, held));
        let told = kept.map(|parts| {
            let word = parts.first().and_then(|part| self.standing(part)).unwrap_or_else(|| {
                let turns = parts.first().and_then(entered).unwrap_or_default();
                let moves = Value::Array(turns.into_iter().map(Value::Int).collect());
                let step = json::object([("kind", Value::String("word".into())), ("moves", moves)]);
                json::object([("recipe", Value::Array(parts.first().map(|_| step).into_iter().collect()))])
            });
            let (turns, refusal) = match self.refers(&parts, true) {
                Ok(turns) => (Value::Int(turns as i64), Value::Null),
                Err(why) => {
                    let text = |s: &str| Value::String(s.to_owned());
                    (Value::Null, json::object([("code", text(why.code)), ("message", text(&why.detail))]))
                }
            };
            json::object([("refusal", refusal), ("turns", turns), ("word", word)])
        });
        json::object([("reference", told.unwrap_or(Value::Null))])
    }

    /// Whether the stored write of `value` to `name`, by the row or in its form, is one that the row makes while the records
    /// stand as they do.
    pub(super) fn replay_reference(&self, stored: &Transaction, name: &str, value: &RecordValue) -> Result<(), String> {
        let ours = matches!(stored.caller, Caller::Shell) && stored.row == SET && !stored.confirm;
        let fits = |parts: Vec<Value>| self.reference_gate().is_ok() && self.refers(&parts, false).is_ok();
        match ours && read(name, value).is_some_and(fits) {
            true => Ok(()),
            false => Err(format!("a write of `{name}` by `{}` that keeps no reference", stored.row)),
        }
    }
}
