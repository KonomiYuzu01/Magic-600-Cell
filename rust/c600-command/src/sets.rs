//! Saved sets (`set.save`; U1-057, U4-037, PS1.28; LP2 draft): the exact set an entry's record names, its digest and
//! the record the layer journals for it.
//!
//! `set.save`'s entry (the representations tool's `save_set`) writes the one record `set.save`, `{kind, members,
//! name}`, as the runtime writes a value (`c600-json-1`, FP.5): an integer is `{"int": "<decimal>"}`. When the job
//! completes, the layer reads that record ([`SavedSet::from_entry`]) and writes, in the completion's one durable
//! action, the saved set's own record instead: `set/<name>` ([`saved_set_record`]) holding [`SavedSet::payload`]. The
//! completion's result reference carries the exact set's digest ([`SavedSet::digest`]), not the output's.
//!
//! - The exact set is `{kind, members, model}`: the kind, `identity` or `position`; the members ascending and distinct,
//!   each a piece or a position below the kernel's `PIECES`; and the identity of the model the job read. The name and
//!   the capture revision are outside it, so saves of the same members of one kind under one model share a digest.
//! - Its digest is the SHA-256 of its FP.5 bytes as the runtime encodes the value: sorted keys, compact separators,
//!   literal Unicode with the runtime's escapes, integers as `{"int": "<decimal>"}` and one terminal line feed.
//!   [`SavedSet::digest`] is a pure function of the entry's record and the model identity, so a host computes the same
//!   digest without the layer.
//! - The record the layer writes holds the exact set's fields, the name, and the capture revision: KN0.2's
//!   `RevisionRef` of the revision the job read, its counters as integers in the same value form.
//! - Where no program serves the row, the solver's own press saves the set at once ([`SavedSet::pressed`]): the same record
//!   and the same digest, with the row's name as its provenance. No run reaches the row.
//! - Names under `set/` are saved sets. Only a `set.save` completion writes them; `workspace.set` and `worksheet.save`
//!   refuse them with `KN5:input.argument_form`.
//! - A save under a name that holds a saved set replaces it only when the invocation carries `replace: true`, the
//!   optional boolean H-08 gives the row since the command table's freeze (`replace: Bool?`, CM.17; U1-057: named-set
//!   replacement stays explicit). Otherwise it is refused with `KN5:input.saved_set_exists`: at admission, with no
//!   job, and at completion, writing nothing, when another save took the name meanwhile.

use std::collections::BTreeMap;

use c600_kernel::json::{self, Value};

use crate::filter::{note_copy, runtime_nat, RevisionView};
use crate::layer::marks::{nameable, NAME_LENGTH};
use crate::layer::{CanonicalObjectRef, Object};
use crate::receipt::{code, Error, Revision};

/// The row whose completion writes a saved set.
pub const SET_SAVE_ROW: &str = "set.save";
/// The one record the row's entry writes: `{kind, members, name}`.
pub const SET_SAVE_RECORD: &str = "set.save";
/// The prefix of a saved set's record name.
pub const SAVED_SET_PREFIX: &str = "set/";
/// The optional boolean argument that lets a save replace the saved set of the same name (`replace: Bool?`, CM.17).
pub const REPLACE: &str = "replace";

/// The kinds of a saved set, as `set.save`'s `kind` names them.
const KINDS: [&str; 2] = ["identity", "position"];

/// The record name of the saved set `name`.
pub fn saved_set_record(name: &str) -> String {
    format!("{SAVED_SET_PREFIX}{name}")
}

/// A saved set as its entry's record names it, with its members in canonical order: ascending and distinct.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SavedSet {
    pub name: String,
    pub kind: &'static str,
    pub members: Vec<u64>,
}

/// A persisted saved set record decoded from `set/<name>`: the exact set, its model and its capture revision.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StoredSavedSet {
    pub set: SavedSet,
    pub model: String,
    pub revision: Revision,
}

impl SavedSet {
    /// Reads the entry's record `{kind, members, name}` in the runtime's value form. A record of another form is
    /// refused with `KN2:input.named_object_invalid`: other or missing fields, a kind other than `identity` or
    /// `position`, a name that is not text, or a member that is not `{"int": "<decimal>"}` in canonical decimal for a
    /// piece or a position below the kernel's `PIECES`. An empty list and repeated members pass, as at admission.
    pub fn from_entry(record: &Value) -> Result<SavedSet, Error> {
        let invalid = |detail: &str| {
            Error::new(code::NAMED_OBJECT_INVALID, format!("the entry's record `{SET_SAVE_RECORD}` {detail}"))
        };
        let Some(fields) = record.as_object().filter(|fields| fields.len() == 3) else {
            return Err(invalid("is not `{kind, members, name}`"));
        };
        let kind = fields.get("kind").and_then(Value::as_str).and_then(|kind| KINDS.into_iter().find(|k| *k == kind));
        let Some(kind) = kind else {
            return Err(invalid("names neither the kind `identity` nor `position`"));
        };
        let Some(name) = fields.get("name").and_then(Value::as_str) else {
            return Err(invalid("has no text name"));
        };
        let Some(members) = fields.get("members").and_then(Value::as_array) else {
            return Err(invalid("has no list of members"));
        };
        let Some(mut members) = members.iter().map(member).collect::<Option<Vec<u64>>>() else {
            return Err(invalid("has a member that is not a piece or a position"));
        };
        members.sort_unstable();
        members.dedup();
        Ok(SavedSet { name: name.to_owned(), kind, members })
    }

    /// Reads the arguments of a press of the solver: `kind`, `name` and `members`, a list of numbers as a program is given
    /// or of the objects themselves, `{"kind": "piece" | "position", "id": n, "model"?: model}`, which must be of the
    /// set's kind and of `model`. The name is one line of 1 to 80 characters without a space around it.
    pub(crate) fn pressed(args: &BTreeMap<String, Value>, model: &str) -> Result<SavedSet, Error> {
        let form = |detail: &str| Error::new(code::ARGUMENT_FORM, format!("`{SET_SAVE_ROW}` {detail}"));
        let kind = args.get("kind").and_then(Value::as_str).and_then(|kind| KINDS.into_iter().find(|k| *k == kind));
        let kind = kind.ok_or_else(|| form("saves a set of the kind `identity` or `position`"))?;
        let name = args.get("name").and_then(Value::as_str).filter(|name| nameable(name));
        let name = name.ok_or_else(|| {
            form(&format!("takes a name of 1 to {NAME_LENGTH} characters on one line, with no space around it"))
        })?;
        let number = |value: &Value| {
            let id = match value {
                Value::Int(n) => usize::try_from(*n).ok(),
                named => {
                    let named = CanonicalObjectRef::from_json(named)?;
                    if named.model.is_some_and(|own| own != model) {
                        return Err(Error::new(code::NAMED_OBJECT_INVALID, "a member is of another puzzle"));
                    }
                    match (named.object, kind) {
                        (Object::Piece(id), "identity") | (Object::Position(id), "position") => Some(id),
                        _ => return Err(form("takes pieces for the kind `identity` and places for `position`")),
                    }
                }
            };
            let id = id.filter(|id| *id < c600_kernel::PIECES);
            id.map(|id| id as u64).ok_or_else(|| form("has a member that is no piece or place of the puzzle"))
        };
        let members = args.get("members").and_then(Value::as_array).ok_or_else(|| form("has no list of members"))?;
        let mut members = members.iter().map(number).collect::<Result<Vec<u64>, Error>>()?;
        members.sort_unstable();
        members.dedup();
        Ok(SavedSet { name: name.to_owned(), kind, members })
    }

    /// Strictly decodes the persisted five-field saved set payload `{kind, members, model, name, revision}` written to
    /// `set/<name>`, with every check of its form made before anything is copied.
    pub fn from_payload(payload: &Value) -> Result<StoredSavedSet, Error> {
        SavedSetView::read(payload, None).map(|view| view.decode())
    }

    /// Decodes a persisted saved set record and verifies its exact case-sensitive name and model identity.
    pub fn from_record(expected_name: &str, expected_model: &str, payload: &Value) -> Result<StoredSavedSet, Error> {
        preflight_saved_set(payload, expected_name, expected_model).map(|view| view.decode())
    }

    /// The exact set `{kind, members, model}` in the runtime's value form.
    pub fn exact(&self, model: &str) -> Value {
        json::object([
            ("kind", Value::String(self.kind.to_owned())),
            ("members", Value::Array(self.members.iter().map(|&n| int(n)).collect())),
            ("model", Value::String(model.to_owned())),
        ])
    }

    /// The exact set's FP.5 bytes ([`SavedSet::exact`]): the bytes the runtime writes for the value.
    pub fn bytes(&self, model: &str) -> Vec<u8> {
        let mut out = Vec::new();
        write(&self.exact(model), &mut out);
        out.push(b'\n');
        out
    }

    /// The exact set's digest: the SHA-256 of [`SavedSet::bytes`], in lowercase hex.
    pub fn digest(&self, model: &str) -> String {
        c600_digest::sha256_hex(&self.bytes(model))
    }

    /// The record the layer writes for the saved set: the exact set's fields, the name, and the capture revision
    /// `revision` as KN0.2's `RevisionRef` with its counters in value form.
    pub fn payload(&self, model: &str, revision: &Revision) -> Value {
        let Value::Object(mut fields) = self.exact(model) else { unreachable!("the exact set is an object") };
        fields.insert("name".to_owned(), Value::String(self.name.clone()));
        let captured = match revision.to_json() {
            Value::Object(revision) => {
                let value = |value: Value| match value {
                    Value::Int(n) => int(n.unsigned_abs()),
                    other => other,
                };
                Value::Object(revision.into_iter().map(|(key, field)| (key, value(field))).collect())
            }
            other => other,
        };
        fields.insert("revision".to_owned(), captured);
        Value::Object(fields)
    }
}

/// A persisted saved set read by borrow: its form and every limit hold, and it is of the wanted name and model.
#[derive(Clone, Copy, Debug)]
pub(crate) struct SavedSetView<'a> {
    name: &'a str,
    kind: &'static str,
    model: &'a str,
    members: &'a [Value],
    revision: RevisionView<'a>,
}

/// Checks the payload of `set/<name>` on the borrowed value: its fields, its kind, that it is the saved set `name` of
/// `model`, at most `PIECES` members in canonical decimal, strictly ascending and in range, and its capture revision.
pub(crate) fn preflight_saved_set<'a>(payload: &'a Value, name: &str, model: &str) -> Result<SavedSetView<'a>, Error> {
    SavedSetView::read(payload, Some((name, model)))
}

impl<'a> SavedSetView<'a> {
    fn read(payload: &'a Value, expected: Option<(&str, &str)>) -> Result<SavedSetView<'a>, Error> {
        let invalid = |detail: &str| Error::new(code::NAMED_OBJECT_INVALID, format!("persisted saved set {detail}"));
        let Some(fields) = payload.as_object().filter(|fields| fields.len() == 5) else {
            return Err(invalid("is not `{kind, members, model, name, revision}`"));
        };
        let text = |key: &str| fields.get(key).and_then(Value::as_str);
        let Some(kind) = KINDS.into_iter().find(|kind| text("kind") == Some(*kind)) else {
            return Err(invalid("names neither the kind `identity` nor `position`"));
        };
        let Some(name) = text("name") else {
            return Err(invalid("has no text name"));
        };
        let Some(model) = text("model").filter(|model| !model.is_empty()) else {
            return Err(invalid("has no model identity"));
        };
        if expected.is_some_and(|(expected, _)| expected != name) {
            return Err(invalid("holds another name than its record"));
        }
        if expected.is_some_and(|(_, expected)| expected != model) {
            return Err(Error::new(c600_kernel::codes::IDENTITY_MISMATCH, "saved set belongs to another model"));
        }
        let Some(members) = fields.get("members").and_then(Value::as_array) else {
            return Err(invalid("has no list of members"));
        };
        if members.len() > c600_kernel::PIECES {
            return Err(invalid("has more members than pieces in the model"));
        }
        let mut last = None;
        for value in members {
            let Some(member) = member(value) else {
                return Err(invalid("has a member that is not a canonical piece or position"));
            };
            if last.replace(member).is_some_and(|last| last >= member) {
                return Err(invalid("has members that are not strictly ascending and distinct"));
            }
        }
        let Some(revision) = fields.get("revision").and_then(|value| RevisionView::read(value, model, runtime_nat))
        else {
            return Err(invalid("has no capture revision of its model"));
        };
        Ok(SavedSetView { name, kind, model, members, revision })
    }

    /// The saved set as an owned value: the one copy of a checked payload.
    pub(crate) fn decode(&self) -> StoredSavedSet {
        note_copy();
        let members = self.members.iter().filter_map(member).collect();
        StoredSavedSet {
            set: SavedSet { name: self.name.to_owned(), kind: self.kind, members },
            model: self.model.to_owned(),
            revision: self.revision.decode(),
        }
    }
}

/// An integer as the runtime writes it: `{"int": "<decimal>"}`.
fn int(n: u64) -> Value {
    json::object([("int", Value::String(n.to_string()))])
}

/// A member in the runtime's value form: `{"int": "<decimal>"}` with no sign and no leading zero, for a piece or a
/// position below the kernel's `PIECES`.
fn member(value: &Value) -> Option<u64> {
    runtime_nat(value).filter(|&n| n < c600_kernel::PIECES as u64)
}

/// FP.5's bytes of a JSON value without the terminal line feed: object keys in the map's order, which is Unicode scalar
/// order, compact separators, and strings with the runtime's escapes.
pub(crate) fn write(value: &Value, out: &mut Vec<u8>) {
    match value {
        Value::Null => out.extend_from_slice(b"null"),
        Value::Bool(true) => out.extend_from_slice(b"true"),
        Value::Bool(false) => out.extend_from_slice(b"false"),
        Value::Int(n) => out.extend_from_slice(n.to_string().as_bytes()),
        Value::Number(lexeme) => out.extend_from_slice(lexeme.as_bytes()),
        Value::String(text) => string(text, out),
        Value::Array(items) => {
            out.push(b'[');
            for (i, item) in items.iter().enumerate() {
                if i > 0 {
                    out.push(b',');
                }
                write(item, out);
            }
            out.push(b']');
        }
        Value::Object(fields) => {
            out.push(b'{');
            for (i, (key, item)) in fields.iter().enumerate() {
                if i > 0 {
                    out.push(b',');
                }
                string(key, out);
                out.push(b':');
                write(item, out);
            }
            out.push(b'}');
        }
    }
}

/// A string as FP.5 writes it: literal Unicode, `"` and `\` escaped, `\b \t \n \f \r`, and other controls below U+0020
/// as lowercase `\u00xx`.
fn string(text: &str, out: &mut Vec<u8>) {
    out.push(b'"');
    for c in text.chars() {
        match c {
            '"' => out.extend_from_slice(b"\\\""),
            '\\' => out.extend_from_slice(b"\\\\"),
            '\u{8}' => out.extend_from_slice(b"\\b"),
            '\t' => out.extend_from_slice(b"\\t"),
            '\n' => out.extend_from_slice(b"\\n"),
            '\u{c}' => out.extend_from_slice(b"\\f"),
            '\r' => out.extend_from_slice(b"\\r"),
            c if (c as u32) < 0x20 => out.extend_from_slice(format!("\\u{:04x}", c as u32).as_bytes()),
            c => {
                let mut buf = [0u8; 4];
                out.extend_from_slice(c.encode_utf8(&mut buf).as_bytes());
            }
        }
    }
    out.push(b'"');
}
