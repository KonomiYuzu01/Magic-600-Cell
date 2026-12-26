//! What the solver keeps beside a saved macro (K2, `macro.metadata.set`; draft): the tile that stands for it and a note.
//!
//! - They are in a record of their own, `macro-note/<name>` for the macro `macro/<name>`. A macro's record keeps its nine
//!   fields, its version and its digest, so nothing that holds the macro is stale after a new tile (ADR-D01.24), and a
//!   macro without such a record reads as before. The note stays with the name when the macro gets a new version.
//! - The payload is `{"note": text, "tile": null | {"colour": 0 to 3, "lit": 0 to 15}}`: four cells, each lit or not, and
//!   one of four colours. The note has at most [`NOTE_LENGTH`] characters.
//! - Only the row writes the record, from the solver, for a macro that stands at the version it names. The provenance text
//!   binds the row, the record and the payload, as a phase's does.
//! - Before this row the name was free: `workspace.set` or a program's completion may have written it. A replay keeps such
//!   a record as it is, and without the row's own text it is no note ([`read`]).

use super::*;

/// H-08's row that sets the tile and the note of a macro.
pub const MACRO_METADATA_ROW: &str = "macro.metadata.set";
pub(super) const NOTE_PREFIX: &str = "macro-note/";
/// The most characters of a note.
pub const NOTE_LENGTH: usize = 1_000;

/// The tile of a macro: which of its four cells are lit, as the bits of a number below 16, and its colour, below 4.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tile {
    pub lit: u8,
    pub colour: u8,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MacroNote {
    pub tile: Option<Tile>,
    pub note: String,
}

impl Tile {
    pub fn to_json(self) -> Value {
        json::object([("colour", Value::Int(self.colour.into())), ("lit", Value::Int(self.lit.into()))])
    }

    fn from_json(value: &Value) -> Option<Tile> {
        let below = |key: &str, end: u8| u8::try_from(value.get(key)?.as_i64()?).ok().filter(|&n| n < end);
        let tile = Tile { lit: below("lit", 16)?, colour: below("colour", 4)? };
        (tile.to_json() == *value).then_some(tile)
    }
}

impl MacroNote {
    fn to_json(&self) -> Value {
        let tile = self.tile.map_or(Value::Null, Tile::to_json);
        json::object([("note", Value::String(self.note.clone())), ("tile", tile)])
    }

    /// Reads [`MacroNote::to_json`]'s form and no other.
    fn from_json(value: &Value) -> Option<MacroNote> {
        let tile = match value.get("tile")? {
            Value::Null => None,
            tile => Some(Tile::from_json(tile)?),
        };
        let note = value.get("note")?.as_str().filter(|note| note.chars().count() <= NOTE_LENGTH)?.to_owned();
        let read = MacroNote { tile, note };
        (read.to_json() == *value).then_some(read)
    }

    /// The value of the record `name` that holds it.
    fn value(&self, name: &str) -> RecordValue {
        let payload = self.to_json();
        let provenance = format!("{MACRO_METADATA_ROW}/{name}/{}", digest(&payload));
        RecordValue { payload, provenance }
    }
}

/// The note that the row wrote as `value` of the record `name`, and `None` for anything else.
pub(super) fn read(name: &str, value: &RecordValue) -> Option<MacroNote> {
    let note = MacroNote::from_json(&value.payload).filter(|_| name.starts_with(NOTE_PREFIX))?;
    (note.value(name) == *value).then_some(note)
}

impl<S: Store> CommandLayer<S> {
    /// The tile and the note of the macro in the record `macro_name`; none and an empty text without one.
    pub fn macro_note(&self, macro_name: &str) -> MacroNote {
        let name = macro_name.strip_prefix(MACRO_PREFIX).map(|name| format!("{NOTE_PREFIX}{name}"));
        name.and_then(|name| read(&name, self.record(&name)?)).unwrap_or_default()
    }

    /// The record that `macro.metadata.set` writes for `args`.
    pub(super) fn noted(&self, args: &Value) -> Result<(String, RecordValue), Error> {
        let missing = Value::Null;
        let pin = self.macro_pin(args.get("macro").unwrap_or(&missing))?;
        let note = args.get("metadata").and_then(MacroNote::from_json).ok_or_else(|| {
            let detail = format!(
                "a macro keeps a tile of four cells in one of four colours, or none, and a note of at most {NOTE_LENGTH} \
                 characters"
            );
            Error::new(code::ARGUMENT_FORM, detail)
        })?;
        let name = format!("{NOTE_PREFIX}{}", &pin.record[MACRO_PREFIX.len()..]);
        let value = note.value(&name);
        Ok((name, value))
    }

    /// `macro.metadata.set {macro, metadata}`: one record write, which one step of the history takes back.
    pub(super) fn write_macro_note(
        &mut self,
        caller: &Caller,
        invocation: &Invocation,
        request: &str,
    ) -> Result<(Option<u64>, Status), Error> {
        let (name, value) = self.noted(&invocation.args)?;
        let adoption = self.plan_record(Meta::of(caller, invocation, request), name, value);
        self.transact(adoption)
    }

    /// Whether the stored write of `value` to `name`, by the row or in its form, is one that the row makes.
    pub(super) fn replay_macro_note(
        &self,
        stored: &Transaction,
        name: &str,
        value: &RecordValue,
    ) -> Result<(), String> {
        let of = name.strip_prefix(NOTE_PREFIX).and_then(|name| self.record(&crate::macros::macro_record(name)));
        let ours = matches!(stored.caller, Caller::Shell) && stored.row == MACRO_METADATA_ROW && !stored.confirm;
        match ours && of.is_some() && read(name, value).is_some() {
            true => Ok(()),
            false => Err(format!("a write of `{name}` by `{}` that no note of a macro makes", stored.row)),
        }
    }
}
