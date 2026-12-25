//! Filter definitions, previews, evaluation and freshness (KN0.9, H15.4, LI.41; K2 P5).
//!
//! - A [`StoredFilter`] is a versioned (`filter-1`), self-contained, model-bound filter definition stored durably in
//!   `filter.apply` ([`FILTER_APPLY_RECORD`]), staged in `filter/draft` ([`FILTER_DRAFT_RECORD`]) via [`DraftFilter`],
//!   or saved under `filter/saved/<encoded-name>` ([`saved_filter_record`]) via [`SavedFilter`].
//! - Only the owning rows may write those reserved records: `filter.apply` owns `filter.apply`; `filter.edit`,
//!   `filter.preset` and `filter.load` own `filter/draft`; `filter.save` owns `filter/saved/<encoded-name>`.
//! - Legacy two-field apply records `{"epoch": {"int": ...}, "job": {"int": ...}}` ([`decode_legacy_apply_ref`]) and
//!   legacy `structure.layer` predicates `{"cell": {"int": ...}, "layer": {"int": ...}}`
//!   ([`decode_legacy_layer_predicate`]) are decoded strictly; zero-based cell `c` translates to `layer(C<c+1>, L<d>)`.
//! - A [`FilterPreviewRequest`] captures every immutable input and [`FilterPreviewBasis`] before counting work starts.
//!   [`FilterEvaluator`] is the counting interface the host installs, with [`SyncFilterEvaluator`] over the kernel and
//!   [`c600_names::Names`] for synchronous evaluation and tests.

use std::collections::BTreeMap;
use std::fmt;
use std::sync::Arc;

use c600_jumble::model::{NP, POLES};
use c600_jumble::Context;
use c600_kernel::json::{self, Value};
use c600_kernel::{Kernel, Snapshot, ORBITS, PIECES};
use c600_names::{ChoiceRefusal, Members, Names, Object, Situation, MAX_FILTER_CHARS};

use crate::receipt::{code, digest, Error, ResultRef, Revision};
use crate::workspace::RecordRead;

/// The gate `filter.apply` alone takes (LI.41): KN0.9's `filter_fresh(f)` for its submitted `FilterPreviewRef`.
pub const FRESH_FILTER_PREVIEW: &str = "fresh_filter_preview";

/// The row whose completed jobs are the filter previews a `FilterPreviewRef` names.
pub const FILTER_PREVIEW_ROW: &str = "filter.preview";

/// The frozen filter command rows.
pub const FILTER_EDIT_ROW: &str = "filter.edit";
pub const FILTER_PRESET_ROW: &str = "filter.preset";
pub const FILTER_LOAD_ROW: &str = "filter.load";
pub const FILTER_SAVE_ROW: &str = "filter.save";
pub const FILTER_APPLY_ROW: &str = "filter.apply";
pub const STRUCTURE_LAYER_ROW: &str = "structure.layer";

/// Reserved workspace records owned by the filter rows.
pub const FILTER_APPLY_RECORD: &str = "filter.apply";
pub const FILTER_DRAFT_RECORD: &str = "filter/draft";
pub const FILTER_SAVED_PREFIX: &str = "filter/saved/";
pub const FILTER_PREFIX: &str = "filter/";

/// The versioned payload format tag for stored filters.
pub const FILTER_FORMAT_V1: &str = "filter-1";

/// The recognized initial `PresetId`s for `filter.preset`.
pub const FILTER_PRESETS: [&str; 3] = ["orbit", "unsolved-in-orbit", "orientation-wrong-in-orbit"];

/// The rows whose completed workspace jobs prepare a predicate that a `FilterRef` names.
pub const PREDICATE_ROWS: [&str; 4] = [STRUCTURE_LAYER_ROW, FILTER_EDIT_ROW, FILTER_PRESET_ROW, FILTER_LOAD_ROW];

/// The last valid layer around a cell (L0 to L15).
const MAX_LAYER: u32 = 15;

/// Encodes a saved filter name injectively for its record key `filter/saved/<encoded-name>`.
pub fn saved_filter_record(name: &str) -> String {
    let mut encoded = String::with_capacity(FILTER_SAVED_PREFIX.len() + name.len());
    encoded.push_str(FILTER_SAVED_PREFIX);
    for &byte in name.as_bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b'-') {
            encoded.push(byte as char);
        } else {
            encoded.push_str(&format!("%{byte:02X}"));
        }
    }
    encoded
}

/// Decodes a `filter/saved/<encoded-name>` record key back to its exact name, if valid.
pub fn decode_saved_filter_name(record: &str) -> Option<String> {
    let rest = record.strip_prefix(FILTER_SAVED_PREFIX)?;
    if rest.is_empty() {
        return None;
    }
    let bytes = rest.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            if i + 2 >= bytes.len() {
                return None;
            }
            let hi = (bytes[i + 1] as char).to_digit(16)?;
            let lo = (bytes[i + 2] as char).to_digit(16)?;
            out.push(((hi << 4) | lo) as u8);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    let name = String::from_utf8(out).ok()?;
    (saved_filter_record(&name) == record && !name.is_empty()).then_some(name)
}

/// Whether `name` is a reserved filter record (`filter.apply` or under `filter/`).
pub fn is_reserved_filter_record(name: &str) -> bool {
    name == FILTER_APPLY_RECORD || name.starts_with(FILTER_PREFIX)
}

/// Whether `row` is allowed to write `record` under filter record ownership rules.
pub fn filter_record_owner_allows(row: &str, record: &str) -> bool {
    if record == FILTER_APPLY_RECORD {
        row == FILTER_APPLY_ROW
    } else if record == FILTER_DRAFT_RECORD {
        matches!(row, FILTER_EDIT_ROW | FILTER_PRESET_ROW | FILTER_LOAD_ROW)
    } else if record.starts_with(FILTER_SAVED_PREFIX) {
        row == FILTER_SAVE_ROW && decode_saved_filter_name(record).is_some()
    } else if record.starts_with(FILTER_PREFIX) {
        false
    } else {
        true
    }
}

/// Whether `text` is 64 lowercase hexadecimal digits (a SHA-256 hex digest).
pub(crate) fn is_sha256_hex(text: &str) -> bool {
    text.len() == 64 && text.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// Whether `value` is a recognized `PresetId`.
pub(crate) fn preset_id(value: &Value) -> Option<&'static str> {
    let text = value.as_str()?;
    FILTER_PRESETS.into_iter().find(|&preset| preset == text)
}

/// The parts of a `FilterRef`, `{"job": Nat, "digest": Text}`: the job and its result digest. `None` for any other
/// form.
pub(crate) fn filter_ref(value: &Value) -> Option<(u64, &str)> {
    let fields = value.as_object()?;
    let job = fields.get("job")?.as_i64().and_then(|job| u64::try_from(job).ok())?;
    let digest = fields.get("digest")?.as_str()?;
    (fields.len() == 2).then_some((job, digest))
}

/// A typed `FilterRef`: `{"job": Nat, "digest": Text}`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FilterRef {
    pub job: u64,
    pub digest: String,
}

impl FilterRef {
    pub fn to_json(&self) -> Value {
        json::object([("digest", Value::String(self.digest.clone())), ("job", Value::Int(self.job as i64))])
    }

    pub fn from_json(value: &Value) -> Option<FilterRef> {
        let (job, digest) = filter_ref(value)?;
        Some(FilterRef { job, digest: digest.to_owned() })
    }
}

/// The `FilterPreviewRef` `{"epoch": Nat, "job": Nat}` of the filter preview that `filter.preview` job `job` made in
/// engine epoch `epoch` (draft).
pub fn preview_ref(job: u64, epoch: u64) -> Value {
    json::object([("epoch", Value::Int(epoch as i64)), ("job", Value::Int(job as i64))])
}

/// The parts of a `FilterPreviewRef`, `{"epoch": Nat, "job": Nat}`: the job and its epoch. `None` for any other form.
pub(crate) fn filter_preview_ref(value: &Value) -> Option<(u64, u64)> {
    let fields = value.as_object()?;
    let natural = |key: &str| fields.get(key)?.as_i64().and_then(|n| u64::try_from(n).ok());
    let (job, epoch) = (natural("job")?, natural("epoch")?);
    (fields.len() == 2).then_some((job, epoch))
}

/// The parts of a `SavedFilterRef`, `{"name": Text, "version": Nat, "digest": Sha256Hex}`.
pub(crate) fn saved_filter_ref(value: &Value) -> Option<(&str, u64, &str)> {
    let fields = value.as_object()?;
    if fields.len() != 3 {
        return None;
    }
    let name = fields.get("name")?.as_str().filter(|s| !s.is_empty())?;
    let version = fields.get("version")?.as_i64().and_then(|n| u64::try_from(n).ok()).filter(|&v| v >= 1)?;
    let digest = fields.get("digest")?.as_str().filter(|d| is_sha256_hex(d))?;
    Some((name, version, digest))
}

/// A typed `SavedFilterRef`: `{"name": Text, "version": Nat, "digest": Sha256Hex}`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SavedFilterRef {
    pub name: String,
    pub version: u64,
    pub digest: String,
}

impl SavedFilterRef {
    pub fn to_json(&self) -> Value {
        json::object([
            ("digest", Value::String(self.digest.clone())),
            ("name", Value::String(self.name.clone())),
            ("version", Value::Int(self.version as i64)),
        ])
    }

    pub fn from_json(value: &Value) -> Option<SavedFilterRef> {
        let (name, version, digest) = saved_filter_ref(value)?;
        Some(SavedFilterRef { name: name.to_owned(), version, digest: digest.to_owned() })
    }
}

/// Decodes a canonical runtime integer `{"int": "<decimal>"}` with no sign or leading zero.
fn runtime_nat(value: &Value) -> Option<u64> {
    let fields = value.as_object().filter(|f| f.len() == 1)?;
    let digits = fields.get("int")?.as_str()?;
    let canonical =
        !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit()) && (digits == "0" || !digits.starts_with('0'));
    digits.parse().ok().filter(|_| canonical)
}

/// Decodes the exact legacy two-field `filter.apply` payload `{"epoch": {"int": "..."}, "job": {"int": "..."}}`.
pub fn decode_legacy_apply_ref(payload: &Value) -> Option<(u64, u64)> {
    let fields = payload.as_object().filter(|f| f.len() == 2)?;
    let epoch = runtime_nat(fields.get("epoch")?)?;
    let job = runtime_nat(fields.get("job")?)?;
    Some((epoch, job))
}

/// Decodes the exact legacy `structure.layer` payload `{"cell": {"int": "..."}, "layer": {"int": "..."}}`.
/// Zero-based `cell` must be `< 600` and `layer` `<= 15`.
pub fn decode_legacy_layer_predicate(payload: &Value) -> Option<(u32, u32)> {
    let fields = payload.as_object().filter(|f| f.len() == 2)?;
    let cell = u32::try_from(runtime_nat(fields.get("cell")?)?).ok().filter(|&c| (c as usize) < POLES)?;
    let layer = u32::try_from(runtime_nat(fields.get("layer")?)?).ok().filter(|&l| l <= MAX_LAYER)?;
    Some((cell, layer))
}

/// Translates a zero-based cell and layer to canonical 1.0 filter text: e.g. `(2, 1)` -> `layer(C3, L1)`.
pub fn legacy_layer_text(cell: u32, layer: u32) -> String {
    format!("layer(C{}, L{layer})", cell + 1)
}

/// The semantics of a stored filter definition.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FilterKind {
    Query,
    Identity,
    Position,
}

impl FilterKind {
    pub fn as_str(self) -> &'static str {
        match self {
            FilterKind::Query => "query",
            FilterKind::Identity => "identity",
            FilterKind::Position => "position",
        }
    }

    pub fn from_str(text: &str) -> Option<FilterKind> {
        match text {
            "query" => Some(FilterKind::Query),
            "identity" => Some(FilterKind::Identity),
            "position" => Some(FilterKind::Position),
            _ => None,
        }
    }
}

/// Whether a rule admits interactive work pieces or noninteractive reference-only pieces.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RuleScope {
    Work,
    Reference,
}

impl RuleScope {
    pub fn as_str(self) -> &'static str {
        match self {
            RuleScope::Work => "work",
            RuleScope::Reference => "reference",
        }
    }

    pub fn from_str(text: &str) -> Option<RuleScope> {
        match text {
            "work" => Some(RuleScope::Work),
            "reference" => Some(RuleScope::Reference),
            _ => None,
        }
    }
}

/// How a staged filter composes with the active filter on apply.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FilterComposition {
    Replace,
    Intersect,
    Union,
    Subtract,
}

impl FilterComposition {
    pub fn as_str(self) -> &'static str {
        match self {
            FilterComposition::Replace => "replace",
            FilterComposition::Intersect => "intersect",
            FilterComposition::Union => "union",
            FilterComposition::Subtract => "subtract",
        }
    }

    pub fn from_str(text: &str) -> Option<FilterComposition> {
        match text {
            "replace" => Some(FilterComposition::Replace),
            "intersect" => Some(FilterComposition::Intersect),
            "union" => Some(FilterComposition::Union),
            "subtract" => Some(FilterComposition::Subtract),
            _ => None,
        }
    }
}

/// One ordered rule of a filter definition.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FilterRule {
    pub text: String,
    pub scope: RuleScope,
    pub style: Option<String>,
}

impl FilterRule {
    pub fn work(text: impl Into<String>) -> FilterRule {
        FilterRule { text: text.into(), scope: RuleScope::Work, style: None }
    }

    pub fn reference(text: impl Into<String>) -> FilterRule {
        FilterRule { text: text.into(), scope: RuleScope::Reference, style: None }
    }

    pub fn with_style(mut self, style: impl Into<String>) -> FilterRule {
        self.style = Some(style.into());
        self
    }

    pub fn to_json(&self) -> Value {
        let mut fields = BTreeMap::new();
        fields.insert("scope".to_owned(), Value::String(self.scope.as_str().to_owned()));
        if let Some(style) = &self.style {
            fields.insert("style".to_owned(), Value::String(style.clone()));
        }
        fields.insert("text".to_owned(), Value::String(self.text.clone()));
        Value::Object(fields)
    }

    pub fn from_json(value: &Value) -> Result<FilterRule, StoredFilterError> {
        let Some(fields) = value.as_object() else {
            return Err(StoredFilterError::Malformed("rule is not an object".into()));
        };
        let allowed = fields.keys().all(|k| matches!(k.as_str(), "text" | "scope" | "style"));
        if !allowed || !fields.contains_key("text") || !fields.contains_key("scope") {
            return Err(StoredFilterError::Malformed("rule must have `text`, `scope` and optional `style`".into()));
        }
        let Some(text) = fields.get("text").and_then(Value::as_str) else {
            return Err(StoredFilterError::Malformed("rule `text` is not a string".into()));
        };
        if text.is_empty() || text.chars().count() > MAX_FILTER_CHARS {
            return Err(StoredFilterError::Malformed("rule `text` is empty or too long".into()));
        }
        let Some(scope) = fields.get("scope").and_then(Value::as_str).and_then(RuleScope::from_str) else {
            return Err(StoredFilterError::Malformed("rule `scope` must be `work` or `reference`".into()));
        };
        let style = match fields.get("style") {
            None => None,
            Some(Value::String(s)) if valid_style_id(s) => Some(s.clone()),
            Some(_) => return Err(StoredFilterError::Malformed("rule `style` is not a valid style identifier".into())),
        };
        Ok(FilterRule { text: text.to_owned(), scope, style })
    }
}

/// Validates a style identifier: non-empty ASCII identifier (`[A-Za-z0-9._-]`, <= 64 chars).
pub(crate) fn valid_style_id(text: &str) -> bool {
    !text.is_empty()
        && text.len() <= 64
        && text.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.'))
}

/// A resolved canonical object or named set binding stored alongside a filter definition.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum FilterBinding {
    Cell(u64),
    Orbit(u64),
    Piece(u64),
    Position(u64),
    Set(String),
    Query(String),
}

impl FilterBinding {
    pub fn from_object(object: Object) -> Option<FilterBinding> {
        match object {
            Object::Cell(id) => Some(FilterBinding::Cell(id as u64)),
            Object::Orbit(id) => Some(FilterBinding::Orbit(id as u64)),
            Object::Piece(id) => Some(FilterBinding::Piece(id as u64)),
            Object::Position(id) => Some(FilterBinding::Position(id as u64)),
            Object::Slot(_) | Object::Sticker(_) => None,
        }
    }

    pub fn to_json(&self) -> Value {
        match self {
            FilterBinding::Cell(id) => json::object([("id", Value::Int(*id as i64)), ("kind", Value::String("cell".into()))]),
            FilterBinding::Orbit(id) => json::object([("id", Value::Int(*id as i64)), ("kind", Value::String("orbit".into()))]),
            FilterBinding::Piece(id) => json::object([("id", Value::Int(*id as i64)), ("kind", Value::String("piece".into()))]),
            FilterBinding::Position(id) => {
                json::object([("id", Value::Int(*id as i64)), ("kind", Value::String("position".into()))])
            }
            FilterBinding::Set(name) => {
                json::object([("kind", Value::String("set".into())), ("name", Value::String(name.clone()))])
            }
            FilterBinding::Query(name) => {
                json::object([("kind", Value::String("query".into())), ("name", Value::String(name.clone()))])
            }
        }
    }

    pub fn from_json(value: &Value) -> Result<FilterBinding, StoredFilterError> {
        let Some(fields) = value.as_object().filter(|f| f.len() == 2) else {
            return Err(StoredFilterError::Malformed("binding must be a two-field object".into()));
        };
        let Some(kind) = fields.get("kind").and_then(Value::as_str) else {
            return Err(StoredFilterError::Malformed("binding `kind` must be a string".into()));
        };
        let nat_below = |limit: usize| -> Result<u64, StoredFilterError> {
            let n = fields
                .get("id")
                .and_then(Value::as_i64)
                .and_then(|v| u64::try_from(v).ok())
                .filter(|&v| usize::try_from(v).is_ok_and(|u| u < limit))
                .ok_or_else(|| StoredFilterError::Malformed(format!("binding `{kind}` id is out of range")))?;
            Ok(n)
        };
        match kind {
            "cell" => Ok(FilterBinding::Cell(nat_below(POLES)?)),
            "orbit" => Ok(FilterBinding::Orbit(nat_below(ORBITS)?)),
            "piece" => Ok(FilterBinding::Piece(nat_below(PIECES)?)),
            "position" => Ok(FilterBinding::Position(nat_below(PIECES)?)),
            "set" => {
                let name = fields
                    .get("name")
                    .and_then(Value::as_str)
                    .filter(|s| !s.is_empty())
                    .ok_or_else(|| StoredFilterError::Malformed("set binding needs nonempty `name`".into()))?;
                Ok(FilterBinding::Set(name.to_owned()))
            }
            "query" => {
                let name = fields
                    .get("name")
                    .and_then(Value::as_str)
                    .filter(|s| !s.is_empty())
                    .ok_or_else(|| StoredFilterError::Malformed("query binding needs nonempty `name`".into()))?;
                Ok(FilterBinding::Query(name.to_owned()))
            }
            _ => Err(StoredFilterError::Malformed(format!("unknown binding kind `{kind}`"))),
        }
    }
}

/// Why a stored filter payload failed strict decoding or model validation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StoredFilterError {
    UnknownVersion(String),
    WrongModel { expected: String, actual: String },
    Malformed(String),
}

impl fmt::Display for StoredFilterError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            StoredFilterError::UnknownVersion(version) => write!(f, "unknown filter format `{version}`"),
            StoredFilterError::WrongModel { .. } => f.write_str("stored filter belongs to another model"),
            StoredFilterError::Malformed(detail) => write!(f, "malformed stored filter: {detail}"),
        }
    }
}

impl std::error::Error for StoredFilterError {}

impl StoredFilterError {
    pub fn into_command_error(self) -> Error {
        match &self {
            StoredFilterError::WrongModel { .. } => {
                Error::new(c600_kernel::codes::IDENTITY_MISMATCH, self.to_string())
            }
            StoredFilterError::UnknownVersion(_) | StoredFilterError::Malformed(_) => {
                Error::new(code::NAMED_OBJECT_INVALID, self.to_string())
            }
        }
    }
}

/// A versioned, self-contained stored filter definition (`filter-1`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StoredFilter {
    pub format: String,
    pub model: String,
    pub kind: FilterKind,
    pub rules: Vec<FilterRule>,
    pub bindings: Vec<FilterBinding>,
    /// Present iff `kind` is `Identity` or `Position`: strictly ascending distinct IDs `< PIECES`.
    pub members: Option<Vec<u64>>,
    /// Present iff `kind` is `Identity` or `Position`: capture revision.
    pub revision: Option<Revision>,
}

impl StoredFilter {
    /// Constructs a `filter-1` live query definition.
    pub fn query(model: impl Into<String>, rules: Vec<FilterRule>, mut bindings: Vec<FilterBinding>) -> StoredFilter {
        bindings.sort();
        bindings.dedup();
        StoredFilter {
            format: FILTER_FORMAT_V1.to_owned(),
            model: model.into(),
            kind: FilterKind::Query,
            rules,
            bindings,
            members: None,
            revision: None,
        }
    }

    /// Constructs a `filter-1` frozen identity or position definition.
    pub fn frozen(
        model: impl Into<String>,
        kind: FilterKind,
        rules: Vec<FilterRule>,
        mut bindings: Vec<FilterBinding>,
        mut members: Vec<u64>,
        revision: Revision,
    ) -> Result<StoredFilter, StoredFilterError> {
        if kind == FilterKind::Query {
            return Err(StoredFilterError::Malformed("frozen filter kind must be `identity` or `position`".into()));
        }
        if members.iter().any(|&m| !usize::try_from(m).is_ok_and(|u| u < PIECES)) {
            return Err(StoredFilterError::Malformed("frozen member is out of range".into()));
        }
        members.sort_unstable();
        members.dedup();
        bindings.sort();
        bindings.dedup();
        Ok(StoredFilter {
            format: FILTER_FORMAT_V1.to_owned(),
            model: model.into(),
            kind,
            rules,
            bindings,
            members: Some(members),
            revision: Some(revision),
        })
    }

    /// Translates a decoded legacy `structure.layer` `(cell, layer)` predicate (zero-based `cell`) into a `filter-1`
    /// query definition `layer(C<cell+1>, L<layer>)`.
    pub fn from_legacy_layer(model: &str, cell: u32, layer: u32) -> StoredFilter {
        StoredFilter::query(
            model.to_owned(),
            vec![FilterRule::work(legacy_layer_text(cell, layer))],
            vec![FilterBinding::Cell(u64::from(cell))],
        )
    }

    /// Encodes to the canonical `filter-1` JSON payload.
    pub fn to_payload(&self) -> Value {
        let mut fields = BTreeMap::new();
        fields.insert("bindings".to_owned(), Value::Array(self.bindings.iter().map(FilterBinding::to_json).collect()));
        fields.insert("format".to_owned(), Value::String(self.format.clone()));
        fields.insert("kind".to_owned(), Value::String(self.kind.as_str().to_owned()));
        fields.insert("model".to_owned(), Value::String(self.model.clone()));
        fields.insert("rules".to_owned(), Value::Array(self.rules.iter().map(FilterRule::to_json).collect()));
        if let Some(members) = &self.members {
            fields.insert("members".to_owned(), Value::Array(members.iter().map(|&m| Value::Int(m as i64)).collect()));
        }
        if let Some(revision) = &self.revision {
            fields.insert("revision".to_owned(), revision.to_json());
        }
        Value::Object(fields)
    }

    /// Strictly decodes a `filter-1` payload, rejecting unknown versions, missing or extra fields, invalid scopes or
    /// styles, out-of-range bindings, and non-ascending/duplicate/out-of-range frozen members.
    pub fn from_payload(value: &Value) -> Result<StoredFilter, StoredFilterError> {
        let Some(fields) = value.as_object() else {
            return Err(StoredFilterError::Malformed("stored filter is not a JSON object".into()));
        };
        let Some(format) = fields.get("format").and_then(Value::as_str) else {
            return Err(StoredFilterError::Malformed("stored filter has no `format` string".into()));
        };
        if format != FILTER_FORMAT_V1 {
            return Err(StoredFilterError::UnknownVersion(format.to_owned()));
        }
        let Some(model) = fields.get("model").and_then(Value::as_str).filter(|m| is_sha256_hex(m)) else {
            return Err(StoredFilterError::Malformed("stored filter `model` must be a 64-hex model digest".into()));
        };
        let Some(kind) = fields.get("kind").and_then(Value::as_str).and_then(FilterKind::from_str) else {
            return Err(StoredFilterError::Malformed("stored filter `kind` must be `query`, `identity` or `position`".into()));
        };
        let expected_keys: &[&str] = match kind {
            FilterKind::Query => &["bindings", "format", "kind", "model", "rules"],
            FilterKind::Identity | FilterKind::Position => {
                &["bindings", "format", "kind", "members", "model", "revision", "rules"]
            }
        };
        if fields.len() != expected_keys.len() || !expected_keys.iter().all(|k| fields.contains_key(*k)) {
            return Err(StoredFilterError::Malformed(format!(
                "stored filter of kind `{}` has unexpected fields",
                kind.as_str()
            )));
        }
        let Some(raw_rules) = fields.get("rules").and_then(Value::as_array) else {
            return Err(StoredFilterError::Malformed("stored filter `rules` is not a list".into()));
        };
        let mut rules = Vec::with_capacity(raw_rules.len());
        for raw in raw_rules {
            rules.push(FilterRule::from_json(raw)?);
        }
        if kind == FilterKind::Query && rules.is_empty() {
            return Err(StoredFilterError::Malformed("query filter must contain at least one rule".into()));
        }
        let Some(raw_bindings) = fields.get("bindings").and_then(Value::as_array) else {
            return Err(StoredFilterError::Malformed("stored filter `bindings` is not a list".into()));
        };
        let mut bindings = Vec::with_capacity(raw_bindings.len());
        for raw in raw_bindings {
            bindings.push(FilterBinding::from_json(raw)?);
        }
        let (members, revision) = match kind {
            FilterKind::Query => (None, None),
            FilterKind::Identity | FilterKind::Position => {
                let Some(raw_members) = fields.get("members").and_then(Value::as_array) else {
                    return Err(StoredFilterError::Malformed("frozen filter `members` is not a list".into()));
                };
                let mut members = Vec::with_capacity(raw_members.len());
                for item in raw_members {
                    let Some(m) = item
                        .as_i64()
                        .and_then(|v| u64::try_from(v).ok())
                        .filter(|&v| usize::try_from(v).is_ok_and(|u| u < PIECES))
                    else {
                        return Err(StoredFilterError::Malformed("frozen filter member is out of range".into()));
                    };
                    members.push(m);
                }
                if !members.windows(2).all(|w| w[0] < w[1]) {
                    return Err(StoredFilterError::Malformed(
                        "frozen filter members must be strictly ascending and distinct".into(),
                    ));
                }
                let Some(revision) = fields.get("revision").and_then(Revision::from_json) else {
                    return Err(StoredFilterError::Malformed("frozen filter `revision` is malformed".into()));
                };
                if revision.identity != model {
                    return Err(StoredFilterError::Malformed("frozen filter revision model differs from `model`".into()));
                }
                (Some(members), Some(revision))
            }
        };
        Ok(StoredFilter {
            format: format.to_owned(),
            model: model.to_owned(),
            kind,
            rules,
            bindings,
            members,
            revision,
        })
    }

    /// Strictly decodes a `filter-1` payload and requires its `model` to match `expected_model`.
    pub fn from_payload_for_model(value: &Value, expected_model: &str) -> Result<StoredFilter, StoredFilterError> {
        let decoded = Self::from_payload(value)?;
        if decoded.model != expected_model {
            return Err(StoredFilterError::WrongModel {
                expected: expected_model.to_owned(),
                actual: decoded.model,
            });
        }
        Ok(decoded)
    }

    /// Canonical SHA-256 digest of this stored filter's durable payload.
    pub fn digest(&self) -> String {
        digest(&self.to_payload())
    }

    /// Exact frozen form `{"kind": "identity"|"position", "members": [...], "model": "..."}` when frozen.
    pub fn exact_frozen_json(&self) -> Option<Value> {
        let members = self.members.as_ref()?;
        Some(json::object([
            ("kind", Value::String(self.kind.as_str().to_owned())),
            ("members", Value::Array(members.iter().map(|&m| Value::Int(m as i64)).collect())),
            ("model", Value::String(self.model.clone())),
        ]))
    }

    /// If this is a single work-scope canonical layer predicate `layer(C<cell+1>, L<layer>)`, returns zero-based
    /// `(cell, layer)`.
    pub fn as_layer_predicate(&self) -> Option<(u32, u32)> {
        if self.kind != FilterKind::Query || self.rules.len() != 1 {
            return None;
        }
        let rule = &self.rules[0];
        if rule.scope != RuleScope::Work {
            return None;
        }
        parse_canonical_layer_text(&rule.text)
    }
}

/// Parses exact canonical `layer(C<1..=600>, L<0..=15>)` into zero-based `(cell, layer)`.
fn parse_canonical_layer_text(text: &str) -> Option<(u32, u32)> {
    let inner = text.strip_prefix("layer(")?.strip_suffix(')')?;
    let (cell_part, layer_part) = inner.split_once(", ")?;
    let cell_digits = cell_part.strip_prefix('C')?;
    if cell_digits.is_empty() || cell_digits.starts_with('0') || !cell_digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let one_based: u32 = cell_digits.parse().ok()?;
    if one_based == 0 || (one_based as usize) > POLES {
        return None;
    }
    let layer_digits = layer_part.strip_prefix('L')?;
    if layer_digits.is_empty()
        || (layer_digits.len() > 1 && layer_digits.starts_with('0'))
        || !layer_digits.bytes().all(|b| b.is_ascii_digit())
    {
        return None;
    }
    let layer: u32 = layer_digits.parse().ok().filter(|&l| l <= MAX_LAYER)?;
    Some((one_based - 1, layer))
}

/// A staged filter draft written to `filter/draft` by `filter.edit`, `filter.preset`, or `filter.load`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DraftFilter {
    pub definition: StoredFilter,
    pub composition: FilterComposition,
}

impl DraftFilter {
    pub fn to_payload(&self) -> Value {
        json::object([
            ("composition", Value::String(self.composition.as_str().to_owned())),
            ("definition", self.definition.to_payload()),
            ("format", Value::String(FILTER_FORMAT_V1.to_owned())),
        ])
    }

    pub fn from_payload(value: &Value) -> Result<DraftFilter, StoredFilterError> {
        let Some(fields) = value.as_object().filter(|f| f.len() == 3) else {
            return Err(StoredFilterError::Malformed("draft filter must be `{composition, definition, format}`".into()));
        };
        let Some(format) = fields.get("format").and_then(Value::as_str) else {
            return Err(StoredFilterError::Malformed("draft filter has no `format`".into()));
        };
        if format != FILTER_FORMAT_V1 {
            return Err(StoredFilterError::UnknownVersion(format.to_owned()));
        }
        let Some(composition) = fields.get("composition").and_then(Value::as_str).and_then(FilterComposition::from_str)
        else {
            return Err(StoredFilterError::Malformed("draft filter `composition` is invalid".into()));
        };
        let Some(raw_def) = fields.get("definition") else {
            return Err(StoredFilterError::Malformed("draft filter has no `definition`".into()));
        };
        let definition = StoredFilter::from_payload(raw_def)?;
        Ok(DraftFilter { definition, composition })
    }

    pub fn digest(&self) -> String {
        digest(&self.to_payload())
    }
}

/// A saved named filter written to `filter/saved/<encoded-name>` by `filter.save`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SavedFilter {
    pub name: String,
    pub definition: StoredFilter,
}

impl SavedFilter {
    pub fn to_payload(&self) -> Value {
        json::object([
            ("definition", self.definition.to_payload()),
            ("format", Value::String(FILTER_FORMAT_V1.to_owned())),
            ("name", Value::String(self.name.clone())),
        ])
    }

    pub fn from_payload(value: &Value) -> Result<SavedFilter, StoredFilterError> {
        let Some(fields) = value.as_object().filter(|f| f.len() == 3) else {
            return Err(StoredFilterError::Malformed("saved filter must be `{definition, format, name}`".into()));
        };
        let Some(format) = fields.get("format").and_then(Value::as_str) else {
            return Err(StoredFilterError::Malformed("saved filter has no `format`".into()));
        };
        if format != FILTER_FORMAT_V1 {
            return Err(StoredFilterError::UnknownVersion(format.to_owned()));
        }
        let Some(name) = fields.get("name").and_then(Value::as_str).filter(|s| !s.is_empty()) else {
            return Err(StoredFilterError::Malformed("saved filter has no nonempty `name`".into()));
        };
        let Some(raw_def) = fields.get("definition") else {
            return Err(StoredFilterError::Malformed("saved filter has no `definition`".into()));
        };
        let definition = StoredFilter::from_payload(raw_def)?;
        Ok(SavedFilter { name: name.to_owned(), definition })
    }

    pub fn from_record(expected_name: &str, expected_model: &str, value: &Value) -> Result<SavedFilter, StoredFilterError> {
        let saved = Self::from_payload(value)?;
        if saved.name != expected_name {
            return Err(StoredFilterError::Malformed(format!(
                "saved filter name `{}` does not match `{expected_name}`",
                saved.name
            )));
        }
        if saved.definition.model != expected_model {
            return Err(StoredFilterError::WrongModel {
                expected: expected_model.to_owned(),
                actual: saved.definition.model,
            });
        }
        Ok(saved)
    }

    pub fn digest(&self) -> String {
        digest(&self.to_payload())
    }
}

/// Summary of which dynamic atoms and named sets a filter (and any transitively referenced query sets) depends on.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FilterAtomDeps {
    pub working_orbit: bool,
    pub selected: bool,
    pub protected: bool,
    pub preview: bool,
    pub state: bool,
    pub sets: Vec<String>,
}

impl FilterAtomDeps {
    pub fn merge_filter(&mut self, filter: &c600_names::Filter) {
        self.working_orbit |= filter.uses_working_orbit();
        self.selected |= filter.uses_selected();
        self.protected |= filter.uses_protected();
        self.preview |= filter.uses_preview();
        self.state |= filter.uses_state();
        for name in filter.set_names() {
            self.sets.push(name.to_owned());
        }
        self.sets.sort();
        self.sets.dedup();
    }

    pub fn merge(&mut self, other: &FilterAtomDeps) {
        self.working_orbit |= other.working_orbit;
        self.selected |= other.selected;
        self.protected |= other.protected;
        self.preview |= other.preview;
        self.state |= other.state;
        self.sets.extend(other.sets.iter().cloned());
        self.sets.sort();
        self.sets.dedup();
    }
}

/// Captured identity of the open fresh Ready/Presented operation preview, or its explicit absence.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum OpenPreviewBasis {
    #[default]
    None,
    Open {
        id: u64,
        base_digest: String,
        effect_digest: String,
    },
}

/// Display/reference policy that can change reported filter counts (included in [`FilterPreviewBasis`]).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FilterDisplayPolicy {
    /// When true, hidden buffer positions of the working orbit are surfaced in `reference_only` / `visible`.
    pub show_reference_buffers: bool,
}

/// Full immutable dependency basis captured before `filter.preview` work starts and rechecked at completion, apply
/// admission, and immediately before durable publication (A3 rules 9 and 12).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FilterPreviewBasis {
    pub session: String,
    pub epoch: u64,
    pub model: String,
    pub mode: &'static str,
    pub state: u64,
    pub state_digest: String,
    pub generation: u64,
    pub active_filter: Option<RecordRead>,
    pub reads: Vec<RecordRead>,
    pub deps: FilterAtomDeps,
    /// Captured `(generation, value)` when `deps.working_orbit` or `display_policy.show_reference_buffers`.
    pub working_orbit: Option<(u64, Option<usize>)>,
    /// Captured `(generation, value)` when `deps.selected`.
    pub selected_piece: Option<(u64, Option<usize>)>,
    /// Captured `(protection_revision, protected_orbits_digest)` when `deps.protected`.
    pub protection: Option<(u64, String)>,
    /// Captured open fresh Ready/Presented preview identity (or explicit `None`) when `deps.preview`.
    pub open_preview: Option<OpenPreviewBasis>,
    pub display_policy: FilterDisplayPolicy,
}

/// One resolved set or query definition captured into [`FilterPreviewRequest`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ResolvedSetInput {
    FrozenPieces(Vec<usize>),
    FrozenPositions(Vec<usize>),
    Query { rules: Vec<FilterRule> },
}

/// Immutable evaluation request captured at `filter.preview` admission before any worker or evaluator runs.
/// Holds owned inputs only — no borrow of `CommandLayer` is required during evaluation.
#[derive(Clone, Debug)]
pub struct FilterPreviewRequest {
    pub job: u64,
    pub basis: FilterPreviewBasis,
    pub revision: Revision,
    pub snapshot: Snapshot,
    pub kind: FilterKind,
    pub composition: FilterComposition,
    pub rules: Vec<FilterRule>,
    pub bindings: Vec<FilterBinding>,
    pub active_definition: Option<StoredFilter>,
    pub working_orbit: Option<usize>,
    pub selected_piece: Option<usize>,
    pub protected_orbits: Vec<usize>,
    pub preview_positions: Vec<usize>,
    pub sets: BTreeMap<String, ResolvedSetInput>,
    /// Bottom-up topological evaluation order for named saved query sets.
    pub query_eval_order: Vec<String>,
}

/// A `(pieces, slots)` count pair.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CountPair {
    pub pieces: usize,
    pub slots: usize,
}

impl CountPair {
    pub fn to_json(self) -> Value {
        json::object([("pieces", Value::Int(self.pieces as i64)), ("slots", Value::Int(self.slots as i64))])
    }

    pub fn from_json(value: &Value) -> Option<CountPair> {
        let fields = value.as_object().filter(|f| f.len() == 2)?;
        let pieces = usize::try_from(fields.get("pieces")?.as_i64()?).ok()?;
        let slots = usize::try_from(fields.get("slots")?.as_i64()?).ok()?;
        Some(CountPair { pieces, slots })
    }
}

/// Whole-piece and slot counts produced by a filter evaluation.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FilterCounts {
    pub matched: CountPair,
    pub work: CountPair,
    pub visible: CountPair,
    pub added: CountPair,
    pub removed: CountPair,
    pub reference_only: CountPair,
    pub mandatory_overlays: CountPair,
}

impl FilterCounts {
    pub fn to_json(&self) -> Value {
        json::object([
            ("added", self.added.to_json()),
            ("mandatory_overlays", self.mandatory_overlays.to_json()),
            ("matched", self.matched.to_json()),
            ("reference_only", self.reference_only.to_json()),
            ("removed", self.removed.to_json()),
            ("visible", self.visible.to_json()),
            ("work", self.work.to_json()),
        ])
    }

    pub fn from_json(value: &Value) -> Option<FilterCounts> {
        let fields = value.as_object().filter(|f| f.len() == 7)?;
        Some(FilterCounts {
            matched: CountPair::from_json(fields.get("matched")?)?,
            work: CountPair::from_json(fields.get("work")?)?,
            visible: CountPair::from_json(fields.get("visible")?)?,
            added: CountPair::from_json(fields.get("added")?)?,
            removed: CountPair::from_json(fields.get("removed")?)?,
            reference_only: CountPair::from_json(fields.get("reference_only")?)?,
            mandatory_overlays: CountPair::from_json(fields.get("mandatory_overlays")?)?,
        })
    }
}

/// The output of [`FilterEvaluator::evaluate`]: counts and, for frozen kinds (`Identity`/`Position`), exact ascending
/// distinct member IDs captured at `request.revision`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FilterEvaluation {
    pub counts: FilterCounts,
    pub frozen_members: Option<Vec<u64>>,
}

/// The counting interface the host installs on `CommandLayer` (`set_filter_evaluator`).
pub trait FilterEvaluator: Send + Sync {
    fn evaluate(&self, request: &FilterPreviewRequest) -> Result<FilterEvaluation, Error>;

    /// Optional exact model context owned by the evaluator, allowing `CommandLayer` filter preparation to reuse it
    /// when no separate context was pinned.
    fn exact_context(&self) -> Option<Arc<Context>> {
        None
    }
}

/// A simple synchronous [`FilterEvaluator`] over `Kernel`, `Context` and `Names`, for tests and reference cross-checks.
pub struct SyncFilterEvaluator {
    kernel: Arc<Kernel>,
    exact: Arc<Context>,
    names: Names,
}

impl SyncFilterEvaluator {
    pub fn new(kernel: Arc<Kernel>, exact: Arc<Context>) -> Result<SyncFilterEvaluator, Error> {
        let names = Names::new(kernel.clone(), exact.clone())
            .map_err(|err| Error::new(code::NAMED_OBJECT_INVALID, err.0))?;
        Ok(SyncFilterEvaluator { kernel, exact, names })
    }

    fn eval_rules(
        &self,
        rules: &[FilterRule],
        situation: &Situation<'_>,
    ) -> Result<Vec<Option<RuleScope>>, Error> {
        let mut claimed: Vec<Option<RuleScope>> = vec![None; NP];
        for rule in rules {
            let parsed = self
                .names
                .read_filter(&rule.text, None)
                .map_err(|err| Error::new(code::NAMED_OBJECT_INVALID, err.to_string()))?;
            let mask = self.names.choose(&parsed, situation).map_err(choice_error)?;
            for (pos, &matched) in mask.iter().enumerate() {
                if matched && claimed[pos].is_none() {
                    claimed[pos] = Some(rule.scope);
                }
            }
        }
        Ok(claimed)
    }

    fn eval_stored(
        &self,
        def: &StoredFilter,
        situation: &Situation<'_>,
    ) -> Result<Vec<Option<RuleScope>>, Error> {
        match def.kind {
            FilterKind::Query => self.eval_rules(&def.rules, situation),
            FilterKind::Position => {
                let mut claimed = vec![None; NP];
                for &pos in def.members.as_deref().unwrap_or(&[]) {
                    claimed[pos as usize] = Some(RuleScope::Work);
                }
                Ok(claimed)
            }
            FilterKind::Identity => {
                let mut wanted = vec![false; NP];
                for &piece in def.members.as_deref().unwrap_or(&[]) {
                    wanted[piece as usize] = true;
                }
                let mut claimed = vec![None; NP];
                let model = &self.exact.model;
                for (slot, &label) in situation.state.labels().iter().enumerate() {
                    let pos = model.slot_piece[slot] as usize;
                    let piece = model.slot_piece[label as usize] as usize;
                    if wanted[piece] {
                        claimed[pos] = Some(RuleScope::Work);
                    }
                }
                Ok(claimed)
            }
        }
    }

    fn count_mask(&self, mask: impl Fn(usize) -> bool) -> CountPair {
        let model = &self.exact.model;
        let mut pieces = 0usize;
        let mut slots = 0usize;
        for pos in 0..NP {
            if mask(pos) {
                pieces += 1;
                slots += model.hosts(pos).len();
            }
        }
        CountPair { pieces, slots }
    }
}

fn choice_error(refusal: ChoiceRefusal) -> Error {
    match refusal {
        ChoiceRefusal::OtherModel => Error::new(c600_kernel::codes::IDENTITY_MISMATCH, refusal.to_string()),
        ChoiceRefusal::SplitPiece
        | ChoiceRefusal::NoWorkingOrbit
        | ChoiceRefusal::NoSuchSet(_)
        | ChoiceRefusal::OutOfRange => Error::new(code::NAMED_OBJECT_INVALID, refusal.to_string()),
    }
}

impl FilterEvaluator for SyncFilterEvaluator {
    fn exact_context(&self) -> Option<Arc<Context>> {
        Some(self.exact.clone())
    }

    fn evaluate(&self, request: &FilterPreviewRequest) -> Result<FilterEvaluation, Error> {
        if request.basis.mode != crate::layer::MODE {
            return Err(Error::new(
                code::RETAINED_TOOL_NEEDS_JUMBLE_OFF,
                "retained filter evaluation requires Jumble off",
            ));
        }
        if request.basis.model != self.names.model_id() || request.snapshot.model_id() != self.names.model_id() {
            return Err(Error::new(
                c600_kernel::codes::IDENTITY_MISMATCH,
                "filter evaluation request belongs to another model",
            ));
        }
        // Populate frozen sets first, then evaluate named query sets bottom-up once per capture.
        let mut sets_map: BTreeMap<String, Members> = BTreeMap::new();
        for (name, input) in &request.sets {
            match input {
                ResolvedSetInput::FrozenPieces(pieces) => {
                    sets_map.insert(name.clone(), Members::Pieces(pieces.clone()));
                }
                ResolvedSetInput::FrozenPositions(positions) => {
                    sets_map.insert(name.clone(), Members::Positions(positions.clone()));
                }
                ResolvedSetInput::Query { .. } => {}
            }
        }
        for query_name in &request.query_eval_order {
            let Some(ResolvedSetInput::Query { rules }) = request.sets.get(query_name) else {
                return Err(Error::new(
                    code::NAMED_OBJECT_INVALID,
                    format!("missing captured query set `{query_name}`"),
                ));
            };
            let situation = Situation {
                state: &request.snapshot,
                working: request.working_orbit,
                selected: request.selected_piece,
                protected_orbits: &request.protected_orbits,
                preview: &request.preview_positions,
                sets: &sets_map,
            };
            let claimed = self.eval_rules(rules, &situation)?;
            let positions: Vec<usize> = claimed
                .iter()
                .enumerate()
                .filter_map(|(pos, scope)| (*scope == Some(RuleScope::Work)).then_some(pos))
                .collect();
            sets_map.insert(query_name.clone(), Members::Positions(positions));
        }

        let situation = Situation {
            state: &request.snapshot,
            working: request.working_orbit,
            selected: request.selected_piece,
            protected_orbits: &request.protected_orbits,
            preview: &request.preview_positions,
            sets: &sets_map,
        };

        // Active filter A: no active filter means all 177,120 positions are work.
        let active_claimed = match &request.active_definition {
            None => vec![Some(RuleScope::Work); NP],
            Some(def) => self.eval_stored(def, &situation)?,
        };

        // Staged candidate B.
        let staged_claimed = self.eval_rules(&request.rules, &situation)?;

        // Compose A and B, preserving surviving A scope and taking B on newly admitted positions.
        let mut result_claimed = vec![None; NP];
        for pos in 0..NP {
            result_claimed[pos] = match request.composition {
                FilterComposition::Replace => staged_claimed[pos],
                FilterComposition::Intersect => {
                    if active_claimed[pos].is_some() && staged_claimed[pos].is_some() {
                        active_claimed[pos]
                    } else {
                        None
                    }
                }
                FilterComposition::Union => active_claimed[pos].or(staged_claimed[pos]),
                FilterComposition::Subtract => {
                    if active_claimed[pos].is_some() && staged_claimed[pos].is_none() {
                        active_claimed[pos]
                    } else {
                        None
                    }
                }
            };
        }

        // Display/reference policy: hidden working-orbit buffers can be surfaced as reference-only.
        if request.basis.display_policy.show_reference_buffers {
            if let Some(orbit) = request.working_orbit {
                if let Some(buffers) = self.kernel.orbit_buffers(orbit) {
                    for pos in buffers {
                        if pos < NP && result_claimed[pos].is_none() {
                            result_claimed[pos] = Some(RuleScope::Reference);
                        }
                    }
                }
            }
        }

        let matched = self.count_mask(|pos| staged_claimed[pos].is_some());
        let work = self.count_mask(|pos| result_claimed[pos] == Some(RuleScope::Work));
        let reference_only = self.count_mask(|pos| result_claimed[pos] == Some(RuleScope::Reference));
        let visible = self.count_mask(|pos| result_claimed[pos].is_some());
        let added = self
            .count_mask(|pos| result_claimed[pos] == Some(RuleScope::Work) && active_claimed[pos] != Some(RuleScope::Work));
        let removed = self
            .count_mask(|pos| active_claimed[pos] == Some(RuleScope::Work) && result_claimed[pos] != Some(RuleScope::Work));

        let counts = FilterCounts {
            matched,
            work,
            visible,
            added,
            removed,
            reference_only,
            mandatory_overlays: CountPair::default(),
        };

        let frozen_members = match request.kind {
            FilterKind::Query => None,
            FilterKind::Position => {
                let positions: Vec<u64> = result_claimed
                    .iter()
                    .enumerate()
                    .filter_map(|(pos, scope)| (*scope == Some(RuleScope::Work)).then_some(pos as u64))
                    .collect();
                Some(positions)
            }
            FilterKind::Identity => {
                let model = &self.exact.model;
                let labels = request.snapshot.labels();
                let mut pos_piece = vec![NP; NP];
                for (slot, &label) in labels.iter().enumerate() {
                    let pos = model.slot_piece[slot] as usize;
                    let piece = model.slot_piece[label as usize] as usize;
                    pos_piece[pos] = piece;
                }
                let mut pieces: Vec<u64> = result_claimed
                    .iter()
                    .enumerate()
                    .filter_map(|(pos, scope)| {
                        (*scope == Some(RuleScope::Work) && pos_piece[pos] < NP).then_some(pos_piece[pos] as u64)
                    })
                    .collect();
                pieces.sort_unstable();
                pieces.dedup();
                Some(pieces)
            }
        };

        Ok(FilterEvaluation { counts, frozen_members })
    }
}

/// What a `FilterRef` resolved to: the reference as given and the records its predicate's job wrote, each read as the
/// layer held it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ResolvedFilter {
    pub source: Value,
    pub reads: Vec<RecordRead>,
}

impl ResolvedFilter {
    /// KN0.9's `Digest<resolved filter>` (draft): the SHA-256 of the canonical `{"reads", "source"}`, each read in
    /// [`RecordRead::to_json`]'s form, so a record's version and content digest are both bound.
    pub fn digest(&self) -> String {
        digest(&json::object([
            ("reads", Value::Array(self.reads.iter().map(RecordRead::to_json).collect())),
            ("source", self.source.clone()),
        ]))
    }
}

/// KN0.9's `FilterPreviewDeps`. A filter preview is fresh when these equal the same fields read now.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FilterPreviewDeps {
    pub epoch: u64,
    pub identity: String,
    pub mode: &'static str,
    pub state: u64,
    /// [`ResolvedFilter::digest`] of the filter the preview was computed for.
    pub filter: String,
}

impl FilterPreviewDeps {
    pub fn to_json(&self) -> Value {
        json::object([
            ("epoch", Value::Int(self.epoch as i64)),
            ("identity", Value::String(self.identity.clone())),
            ("mode", Value::String(self.mode.into())),
            ("state", Value::Int(self.state as i64)),
            ("filter", Value::String(self.filter.clone())),
        ])
    }
}

/// A completed `filter.preview` job's result as the layer keeps it: its result reference, its dependencies, the
/// filter it resolved, its full captured basis, and its validated durable definition.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FilterPreview {
    /// The `filter.preview` job that made it.
    pub job: u64,
    pub result: ResultRef,
    pub deps: FilterPreviewDeps,
    pub resolved: ResolvedFilter,
    /// Full captured dependency basis (A3 rules 9 and 12).
    pub basis: FilterPreviewBasis,
    /// Checked durable filter definition to publish at `filter.apply` (A1 rule 2), when available.
    pub definition: Option<StoredFilter>,
    /// Reported counts, when evaluated through [`FilterEvaluator`].
    pub counts: Option<FilterCounts>,
}

impl FilterPreview {
    /// The `FilterPreviewRef` that names it: its job and the epoch it was made in ([`preview_ref`]).
    pub fn reference(&self) -> Value {
        preview_ref(self.job, self.deps.epoch)
    }
}

/// A completed job of a [`PREDICATE_ROWS`] row: its result digest and the records it wrote, each with the version its
/// write left.
#[derive(Clone, Debug)]
pub(crate) struct Predicate {
    pub digest: String,
    pub writes: Vec<(String, u64)>,
}
