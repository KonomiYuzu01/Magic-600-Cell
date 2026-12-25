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

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::sync::Arc;

use c600_jumble::model::{NP, POLES};
use c600_jumble::Context;
use c600_kernel::json::{self, Value};
use c600_kernel::{Kernel, Snapshot, ORBITS, PIECES};
use c600_names::{ChoiceRefusal, Filter, Members, Names, Object, Situation, MAX_FILTER_CHARS};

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

/// Maximum number of rules in a single stored or staged filter definition (P5-14).
pub const MAX_FILTER_RULES: usize = 64;

/// Maximum number of bindings in a single stored or staged filter definition (P5-14).
pub const MAX_FILTER_BINDINGS: usize = 256;

/// Maximum aggregate text length in characters across all rules of a single filter definition (P5-14).
pub const MAX_FILTER_AGGREGATE_CHARS: usize = 16_384;

/// Maximum chain depth of named query references (`Q1 -> Q2 -> ...`) during transitive resolution (P5-14).
pub const MAX_FILTER_CHAIN_DEPTH: usize = 16;

/// Maximum total distinct named sets/queries visited during one transitive resolution (P5-14).
pub const MAX_FILTER_GRAPH_NODES: usize = 64;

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

/// Whether `name` is a reserved filter record: `filter.apply`, `filter/draft`, or under `filter/saved/`.
/// Unrelated records such as `filter/custom` are not reserved (P5-13).
pub fn is_reserved_filter_record(name: &str) -> bool {
    name == FILTER_APPLY_RECORD || name == FILTER_DRAFT_RECORD || name.starts_with(FILTER_SAVED_PREFIX)
}

/// Whether `row` is allowed to write `record` under filter record ownership rules.
pub fn filter_record_owner_allows(row: &str, record: &str) -> bool {
    if record == FILTER_APPLY_RECORD {
        row == FILTER_APPLY_ROW
    } else if record == FILTER_DRAFT_RECORD {
        matches!(row, FILTER_EDIT_ROW | FILTER_PRESET_ROW | FILTER_LOAD_ROW)
    } else if record.starts_with(FILTER_SAVED_PREFIX) {
        row == FILTER_SAVE_ROW && decode_saved_filter_name(record).is_some()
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

/// Decodes the exact legacy `.6cs` `filter_counts` published view
/// `{"cell": {"int": ...}, "layer": {"int": ...}, "pieces": {"int": ...}, "slots": {"int": ...}}`.
pub(crate) fn decode_legacy_layer_counts_view(payload: &Value) -> Option<(u32, u32, usize, usize)> {
    let fields = payload.as_object().filter(|f| f.len() == 4)?;
    let cell = u32::try_from(runtime_nat(fields.get("cell")?)?).ok().filter(|&c| (c as usize) < POLES)?;
    let layer = u32::try_from(runtime_nat(fields.get("layer")?)?).ok().filter(|&l| l <= MAX_LAYER)?;
    let pieces = usize::try_from(runtime_nat(fields.get("pieces")?)?).ok()?;
    let slots = usize::try_from(runtime_nat(fields.get("slots")?)?).ok()?;
    Some((cell, layer, pieces, slots))
}

/// Translates a zero-based cell and layer to canonical 1.0 filter text: e.g. `(2, 1)` -> `layer(C3, L1)`.
pub fn legacy_layer_text(cell: u32, layer: u32) -> String {
    format!("layer(C{}, L{layer})", cell + 1)
}

/// The semantics of a stored filter definition.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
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
        Filter::check_limits(text)
            .map_err(|err| StoredFilterError::Malformed(format!("rule `text` fails syntax/depth limits: {err}")))?;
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

/// Which workspace provider supplied a named set or saved query dependency (P5-08).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum FilterSetProvider {
    /// A persisted saved set in `set/<name>` (`set.save`).
    SavedSet,
    /// A persisted saved filter in `filter/saved/<encoded-name>` (`filter.save`).
    SavedFilter,
}

impl FilterSetProvider {
    pub fn as_str(self) -> &'static str {
        match self {
            FilterSetProvider::SavedSet => "saved_set",
            FilterSetProvider::SavedFilter => "saved_filter",
        }
    }

    pub fn from_str(text: &str) -> Option<FilterSetProvider> {
        match text {
            "saved_set" => Some(FilterSetProvider::SavedSet),
            "saved_filter" => Some(FilterSetProvider::SavedFilter),
            _ => None,
        }
    }
}

/// A resolved canonical object or named dependency binding stored alongside a filter definition (P5-08).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum FilterBinding {
    Cell(u64),
    Orbit(u64),
    Piece(u64),
    Position(u64),
    Named {
        name: String,
        provider: FilterSetProvider,
        kind: FilterKind,
        digest: String,
        version: u64,
    },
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

    pub fn is_object(&self) -> bool {
        matches!(
            self,
            FilterBinding::Cell(_) | FilterBinding::Orbit(_) | FilterBinding::Piece(_) | FilterBinding::Position(_)
        )
    }

    pub fn to_json(&self) -> Value {
        match self {
            FilterBinding::Cell(id) => json::object([("id", Value::Int(*id as i64)), ("kind", Value::String("cell".into()))]),
            FilterBinding::Orbit(id) => json::object([("id", Value::Int(*id as i64)), ("kind", Value::String("orbit".into()))]),
            FilterBinding::Piece(id) => json::object([("id", Value::Int(*id as i64)), ("kind", Value::String("piece".into()))]),
            FilterBinding::Position(id) => {
                json::object([("id", Value::Int(*id as i64)), ("kind", Value::String("position".into()))])
            }
            FilterBinding::Named { name, provider, kind, digest, version } => json::object([
                ("digest", Value::String(digest.clone())),
                ("kind", Value::String("named".into())),
                ("member_kind", Value::String(kind.as_str().to_owned())),
                ("name", Value::String(name.clone())),
                ("provider", Value::String(provider.as_str().to_owned())),
                ("version", Value::Int(*version as i64)),
            ]),
        }
    }

    pub fn from_json(value: &Value) -> Result<FilterBinding, StoredFilterError> {
        let Some(fields) = value.as_object() else {
            return Err(StoredFilterError::Malformed("binding must be an object".into()));
        };
        let Some(kind) = fields.get("kind").and_then(Value::as_str) else {
            return Err(StoredFilterError::Malformed("binding `kind` must be a string".into()));
        };
        if kind == "named" {
            if fields.len() != 6 {
                return Err(StoredFilterError::Malformed(
                    "named binding must have `{digest, kind, member_kind, name, provider, version}`".into(),
                ));
            }
            let name = fields
                .get("name")
                .and_then(Value::as_str)
                .filter(|s| !s.is_empty())
                .ok_or_else(|| StoredFilterError::Malformed("named binding needs nonempty `name`".into()))?;
            let provider = fields
                .get("provider")
                .and_then(Value::as_str)
                .and_then(FilterSetProvider::from_str)
                .ok_or_else(|| StoredFilterError::Malformed("named binding `provider` is invalid".into()))?;
            let member_kind = fields
                .get("member_kind")
                .and_then(Value::as_str)
                .and_then(FilterKind::from_str)
                .ok_or_else(|| StoredFilterError::Malformed("named binding `member_kind` is invalid".into()))?;
            if provider == FilterSetProvider::SavedSet && member_kind == FilterKind::Query {
                return Err(StoredFilterError::Malformed("saved_set provider cannot have kind `query`".into()));
            }
            let digest = fields
                .get("digest")
                .and_then(Value::as_str)
                .filter(|d| is_sha256_hex(d))
                .ok_or_else(|| StoredFilterError::Malformed("named binding `digest` must be 64-hex sha256".into()))?;
            let version = fields
                .get("version")
                .and_then(Value::as_i64)
                .and_then(|v| u64::try_from(v).ok())
                .filter(|&v| v >= 1)
                .ok_or_else(|| StoredFilterError::Malformed("named binding `version` must be >= 1".into()))?;
            return Ok(FilterBinding::Named {
                name: name.to_owned(),
                provider,
                kind: member_kind,
                digest: digest.to_owned(),
                version,
            });
        }
        if fields.len() != 2 {
            return Err(StoredFilterError::Malformed("object binding must be a two-field object".into()));
        }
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
        if raw_rules.len() > MAX_FILTER_RULES {
            return Err(StoredFilterError::Malformed(format!(
                "stored filter has {} rules, exceeding limit {MAX_FILTER_RULES}",
                raw_rules.len()
            )));
        }
        if kind == FilterKind::Query && raw_rules.is_empty() {
            return Err(StoredFilterError::Malformed("query filter must contain at least one rule".into()));
        }
        let Some(raw_bindings) = fields.get("bindings").and_then(Value::as_array) else {
            return Err(StoredFilterError::Malformed("stored filter `bindings` is not a list".into()));
        };
        if raw_bindings.len() > MAX_FILTER_BINDINGS {
            return Err(StoredFilterError::Malformed(format!(
                "stored filter has {} bindings, exceeding limit {MAX_FILTER_BINDINGS}",
                raw_bindings.len()
            )));
        }
        let mut total_chars = 0usize;
        let mut rules = Vec::with_capacity(raw_rules.len());
        for raw in raw_rules {
            let rule = FilterRule::from_json(raw)?;
            total_chars = total_chars.saturating_add(rule.text.chars().count());
            if total_chars > MAX_FILTER_AGGREGATE_CHARS {
                return Err(StoredFilterError::Malformed(format!(
                    "stored filter aggregate text exceeds limit {MAX_FILTER_AGGREGATE_CHARS}"
                )));
            }
            rules.push(rule);
        }
        let mut bindings = Vec::with_capacity(raw_bindings.len());
        let mut seen_named = BTreeSet::new();
        for raw in raw_bindings {
            let binding = FilterBinding::from_json(raw)?;
            if let FilterBinding::Named { name, .. } = &binding {
                if !seen_named.insert(name.clone()) {
                    return Err(StoredFilterError::Malformed(format!(
                        "stored filter has duplicate named binding `{name}`"
                    )));
                }
            }
            bindings.push(binding);
        }
        let mut sorted_bindings = bindings.clone();
        sorted_bindings.sort();
        sorted_bindings.dedup();
        if sorted_bindings.len() != bindings.len() {
            return Err(StoredFilterError::Malformed("stored filter contains duplicate bindings".into()));
        }
        let (members, revision) = match kind {
            FilterKind::Query => (None, None),
            FilterKind::Identity | FilterKind::Position => {
                let Some(raw_members) = fields.get("members").and_then(Value::as_array) else {
                    return Err(StoredFilterError::Malformed("frozen filter `members` is not a list".into()));
                };
                if raw_members.len() > PIECES {
                    return Err(StoredFilterError::Malformed(
                        "frozen filter has more members than pieces in the model".into(),
                    ));
                }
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

    /// Validates canonical rule text, exact object bindings and direct named bindings against `names` (P5-11).
    pub fn validate_semantics(&self, names: &Names) -> Result<(), StoredFilterError> {
        if self.model != names.model_id() {
            return Err(StoredFilterError::WrongModel {
                expected: names.model_id().to_owned(),
                actual: self.model.clone(),
            });
        }
        if self.rules.len() > MAX_FILTER_RULES || self.bindings.len() > MAX_FILTER_BINDINGS {
            return Err(StoredFilterError::Malformed("stored filter exceeds rule or binding limits".into()));
        }
        let total_chars: usize = self.rules.iter().map(|r| r.text.chars().count()).sum();
        if total_chars > MAX_FILTER_AGGREGATE_CHARS {
            return Err(StoredFilterError::Malformed("stored filter exceeds aggregate text limit".into()));
        }
        let mut expected_objects = Vec::new();
        let mut direct_sets = BTreeSet::new();
        for rule in &self.rules {
            let parsed = names
                .read_filter(&rule.text, None)
                .map_err(|err| StoredFilterError::Malformed(format!("invalid rule `{}`: {err}", rule.text)))?;
            if parsed.text() != rule.text {
                return Err(StoredFilterError::Malformed(format!(
                    "rule `{}` is not canonical (expected `{}`)",
                    rule.text,
                    parsed.text()
                )));
            }
            for obj in parsed.bound_objects() {
                if let Some(binding) = FilterBinding::from_object(obj) {
                    expected_objects.push(binding);
                }
            }
            for set_name in parsed.set_names() {
                direct_sets.insert(set_name.to_owned());
            }
        }
        expected_objects.sort();
        expected_objects.dedup();
        let mut actual_objects: Vec<FilterBinding> =
            self.bindings.iter().filter(|b| b.is_object()).cloned().collect();
        actual_objects.sort();
        actual_objects.dedup();
        if actual_objects != expected_objects {
            return Err(StoredFilterError::Malformed(
                "stored filter object bindings do not match its rules".into(),
            ));
        }
        let mut named_bindings = BTreeSet::new();
        for b in &self.bindings {
            if let FilterBinding::Named { name, .. } = b {
                if !named_bindings.insert(name.clone()) {
                    return Err(StoredFilterError::Malformed(format!("duplicate named binding `{name}`")));
                }
            }
        }
        if self.kind == FilterKind::Query {
            for set_name in &direct_sets {
                if !named_bindings.contains(set_name) {
                    return Err(StoredFilterError::Malformed(format!(
                        "query rule references `set(\"{set_name}\")` without a stored named binding"
                    )));
                }
            }
            if direct_sets.is_empty() && !named_bindings.is_empty() {
                return Err(StoredFilterError::Malformed(
                    "stored query carries named bindings not referenced by its rules".into(),
                ));
            }
        }
        Ok(())
    }

    /// If this is a single work-scope canonical layer predicate `layer(C<cell+1>, L<layer>)` (optionally wrapped in
    /// balanced parentheses) with matching `Cell` binding, returns zero-based `(cell, layer)`.
    pub fn as_layer_predicate(&self) -> Option<(u32, u32)> {
        if self.kind != FilterKind::Query || self.rules.len() != 1 {
            return None;
        }
        let rule = &self.rules[0];
        if rule.scope != RuleScope::Work {
            return None;
        }
        let (cell, layer) = parse_canonical_layer_text(&rule.text)?;
        if self.bindings != [FilterBinding::Cell(u64::from(cell))] {
            return None;
        }
        Some((cell, layer))
    }
}

/// Parses exact canonical `layer(C<1..=600>, L<0..=15>)`, stripping balanced outer parentheses, into zero-based
/// `(cell, layer)`.
fn parse_canonical_layer_text(mut text: &str) -> Option<(u32, u32)> {
    while let Some(stripped) = text.strip_prefix('(').and_then(|s| s.strip_suffix(')')) {
        // Ensure the stripped parentheses actually matched each other (not `(a) & (b)`).
        let mut depth = 0i32;
        let mut encloses_whole = true;
        for (idx, ch) in stripped.char_indices() {
            match ch {
                '(' => depth += 1,
                ')' => {
                    depth -= 1;
                    if depth < 0 && idx < stripped.len() {
                        encloses_whole = false;
                        break;
                    }
                }
                _ => {}
            }
        }
        if !encloses_whole || depth != 0 {
            break;
        }
        text = stripped;
    }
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
    /// When `true`, `definition` is an already-frozen `Identity` or `Position` definition (e.g. from `filter.load`)
    /// whose `members` and capture `revision` are preserved verbatim without re-evaluating `rules` (P5-02).
    pub pre_frozen: bool,
}

impl DraftFilter {
    pub fn to_payload(&self) -> Value {
        json::object([
            ("composition", Value::String(self.composition.as_str().to_owned())),
            ("definition", self.definition.to_payload()),
            ("format", Value::String(FILTER_FORMAT_V1.to_owned())),
            ("pre_frozen", Value::Bool(self.pre_frozen)),
        ])
    }

    pub fn from_payload(value: &Value) -> Result<DraftFilter, StoredFilterError> {
        let Some(fields) = value.as_object() else {
            return Err(StoredFilterError::Malformed("draft filter is not an object".into()));
        };
        let Some(format) = fields.get("format").and_then(Value::as_str) else {
            return Err(StoredFilterError::Malformed("draft filter has no `format`".into()));
        };
        if format != FILTER_FORMAT_V1 {
            return Err(StoredFilterError::UnknownVersion(format.to_owned()));
        }
        if fields.len() != 4
            || !["composition", "definition", "format", "pre_frozen"].iter().all(|k| fields.contains_key(*k))
        {
            return Err(StoredFilterError::Malformed(
                "draft filter must be `{composition, definition, format, pre_frozen}`".into(),
            ));
        }
        let Some(composition) = fields.get("composition").and_then(Value::as_str).and_then(FilterComposition::from_str)
        else {
            return Err(StoredFilterError::Malformed("draft filter `composition` is invalid".into()));
        };
        let Some(&Value::Bool(pre_frozen)) = fields.get("pre_frozen") else {
            return Err(StoredFilterError::Malformed("draft filter `pre_frozen` must be a boolean".into()));
        };
        let Some(raw_def) = fields.get("definition") else {
            return Err(StoredFilterError::Malformed("draft filter has no `definition`".into()));
        };
        let definition = StoredFilter::from_payload(raw_def)?;
        if pre_frozen && definition.kind == FilterKind::Query {
            return Err(StoredFilterError::Malformed("query draft cannot be `pre_frozen`".into()));
        }
        Ok(DraftFilter { definition, composition, pre_frozen })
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
        let Some(fields) = value.as_object() else {
            return Err(StoredFilterError::Malformed("saved filter is not an object".into()));
        };
        let Some(format) = fields.get("format").and_then(Value::as_str) else {
            return Err(StoredFilterError::Malformed("saved filter has no `format`".into()));
        };
        if format != FILTER_FORMAT_V1 {
            return Err(StoredFilterError::UnknownVersion(format.to_owned()));
        }
        if fields.len() != 3 || !["definition", "format", "name"].iter().all(|k| fields.contains_key(*k)) {
            return Err(StoredFilterError::Malformed("saved filter must be `{definition, format, name}`".into()));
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

/// Why a stored applied filter cannot be evaluated or displayed (P5-08, P5-09).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FilterUnavailable {
    /// The record holds a malformed payload or inconsistent rule/binding semantics.
    Form(String),
    /// The stored filter names an unknown format version.
    UnknownVersion(String),
    /// The stored filter belongs to another model.
    OtherModel,
    /// The record holds a legacy two-field `{epoch, job}` reference rather than a `filter-1` definition.
    Legacy,
    /// A referenced named set or saved query changed provider, kind, digest, version, or went missing/ambiguous.
    DependencyChanged(String),
    /// Evaluation was refused by the layer/model with a specific error code (e.g. Jumble on, missing working orbit).
    Refused(&'static str),
}

impl fmt::Display for FilterUnavailable {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            FilterUnavailable::Form(detail) => write!(f, "malformed filter definition: {detail}"),
            FilterUnavailable::UnknownVersion(version) => write!(f, "unknown filter format `{version}`"),
            FilterUnavailable::OtherModel => f.write_str("stored filter belongs to another model"),
            FilterUnavailable::Legacy => f.write_str("legacy filter preview reference"),
            FilterUnavailable::DependencyChanged(detail) => write!(f, "filter dependency changed: {detail}"),
            FilterUnavailable::Refused(err_code) => write!(f, "filter evaluation refused ({err_code})"),
        }
    }
}

/// Distinct state of the currently applied filter in `filter.apply` (P5-09).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AppliedFilterState {
    /// No `filter.apply` record exists: every piece is eligible work.
    None,
    /// A validated durable definition is active.
    Active(StoredFilter),
    /// A `filter.apply` record exists, but is unavailable for a specific reason.
    Unavailable(FilterUnavailable),
}

/// Resolved membership of an applied filter on the current state: work-eligible and reference-only sets (P5-09).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AppliedMembership {
    /// Single-layer `(cell, layer)` metadata when the filter is a single canonical work-layer predicate.
    pub layer: Option<(u32, u32)>,
    /// Interactive work-eligible positions (`0..PIECES`).
    pub work_pieces: BTreeSet<u32>,
    /// Reference-only (visible, non-interactive) positions (`0..PIECES`).
    pub reference_pieces: BTreeSet<u32>,
    /// Visible positions (`work_pieces ∪ reference_pieces`).
    pub visible_pieces: BTreeSet<u32>,
    /// Home slots of `work_pieces`.
    pub work_slots: BTreeSet<u32>,
    /// Home slots of `visible_pieces`.
    pub visible_slots: BTreeSet<u32>,
}

/// Opaque, unforgeable identity binding a [`FilterEvaluation`] to the exact opening, job, captured definition, and
/// captured basis of its [`FilterPreviewRequest`] (P5-04).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FilterRequestToken(String);

impl FilterRequestToken {
    pub(crate) fn new(token: String) -> FilterRequestToken {
        FilterRequestToken(token)
    }
}

/// Captured identity of the open fresh Ready/Presented operation preview, a queued replacement, or explicit absence.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum OpenPreviewBasis {
    #[default]
    None,
    /// An `operation.preview` job is queued/building and replaces any prior preview; supplies no support (P5-07).
    Building {
        job: u64,
    },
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
    /// Issuing candidate job ID when previewing a prepared candidate directly (checked for supersession, P5-05).
    pub candidate_job: Option<u64>,
    pub active_filter: Option<RecordRead>,
    pub reads: Vec<RecordRead>,
    pub deps: FilterAtomDeps,
    /// Captured `(generation, value)` when `deps.working_orbit` or `display_policy.show_reference_buffers`.
    pub working_orbit: Option<(u64, Option<usize>)>,
    /// Captured `(generation, value)` when `deps.selected`.
    pub selected_piece: Option<(u64, Option<usize>)>,
    /// Captured `(protection_revision, protected_orbits_digest)` when `deps.protected`.
    pub protection: Option<(u64, String)>,
    /// Captured open fresh Ready/Presented preview identity (or building/none) when `deps.preview`.
    pub open_preview: Option<OpenPreviewBasis>,
    pub display_policy: FilterDisplayPolicy,
}

impl FilterPreviewBasis {
    pub(crate) fn digest(&self) -> String {
        let open = match &self.open_preview {
            None => Value::Null,
            Some(OpenPreviewBasis::None) => Value::String("none".into()),
            Some(OpenPreviewBasis::Building { job }) => json::object([
                ("job", Value::Int(*job as i64)),
                ("state", Value::String("building".into())),
            ]),
            Some(OpenPreviewBasis::Open { id, base_digest, effect_digest }) => json::object([
                ("base_digest", Value::String(base_digest.clone())),
                ("effect_digest", Value::String(effect_digest.clone())),
                ("id", Value::Int(*id as i64)),
                ("state", Value::String("open".into())),
            ]),
        };
        digest(&json::object([
            ("active_filter", self.active_filter.as_ref().map_or(Value::Null, RecordRead::to_json)),
            ("candidate_job", self.candidate_job.map_or(Value::Null, |j| Value::Int(j as i64))),
            ("epoch", Value::Int(self.epoch as i64)),
            ("generation", Value::Int(self.generation as i64)),
            ("mode", Value::String(self.mode.to_owned())),
            ("model", Value::String(self.model.clone())),
            ("open_preview", open),
            (
                "protection",
                self.protection.as_ref().map_or(Value::Null, |(r, d)| {
                    json::object([("digest", Value::String(d.clone())), ("rev", Value::Int(*r as i64))])
                }),
            ),
            ("reads", Value::Array(self.reads.iter().map(RecordRead::to_json).collect())),
            (
                "selected_piece",
                self.selected_piece.map_or(Value::Null, |(g, p)| {
                    json::object([
                        ("gen", Value::Int(g as i64)),
                        ("piece", p.map_or(Value::Null, |v| Value::Int(v as i64))),
                    ])
                }),
            ),
            ("session", Value::String(self.session.clone())),
            ("show_reference_buffers", Value::Bool(self.display_policy.show_reference_buffers)),
            ("state", Value::Int(self.state as i64)),
            ("state_digest", Value::String(self.state_digest.clone())),
            (
                "working_orbit",
                self.working_orbit.map_or(Value::Null, |(g, o)| {
                    json::object([
                        ("gen", Value::Int(g as i64)),
                        ("orbit", o.map_or(Value::Null, |v| Value::Int(v as i64))),
                    ])
                }),
            ),
        ]))
    }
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
    pub(crate) request_token: FilterRequestToken,
    pub basis: FilterPreviewBasis,
    pub revision: Revision,
    pub snapshot: Snapshot,
    pub kind: FilterKind,
    pub composition: FilterComposition,
    pub rules: Vec<FilterRule>,
    pub bindings: Vec<FilterBinding>,
    /// When `Some`, a pre-captured frozen definition (e.g. from `filter.load`) whose members are evaluated directly
    /// without re-evaluating `rules` (P5-02).
    pub staged_frozen: Option<StoredFilter>,
    /// Canonical composed rules produced by [`compose_filter_rules`] when composing live/query rules (P5-10).
    pub composed_rules: Option<Vec<FilterRule>>,
    /// Distinct state of the active filter (`None`, `Active`, or `Unavailable`, P5-09).
    pub active_state: AppliedFilterState,
    pub working_orbit: Option<usize>,
    pub selected_piece: Option<usize>,
    pub protected_orbits: Vec<usize>,
    pub preview_positions: Vec<usize>,
    pub sets: BTreeMap<String, ResolvedSetInput>,
    /// Bottom-up topological evaluation order for named saved query sets.
    pub query_eval_order: Vec<String>,
}

impl FilterPreviewRequest {
    /// The opaque, unforgeable identity of this preview request (P5-04).
    pub fn token(&self) -> &FilterRequestToken {
        &self.request_token
    }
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
    /// `None` when the currently applied filter is unavailable so no difference counts are invented (P5-09).
    pub added: Option<CountPair>,
    /// `None` when the currently applied filter is unavailable so no difference counts are invented (P5-09).
    pub removed: Option<CountPair>,
    pub reference_only: CountPair,
    pub mandatory_overlays: CountPair,
}

impl FilterCounts {
    pub fn to_json(&self) -> Value {
        json::object([
            ("added", self.added.map_or(Value::Null, CountPair::to_json)),
            ("mandatory_overlays", self.mandatory_overlays.to_json()),
            ("matched", self.matched.to_json()),
            ("reference_only", self.reference_only.to_json()),
            ("removed", self.removed.map_or(Value::Null, CountPair::to_json)),
            ("visible", self.visible.to_json()),
            ("work", self.work.to_json()),
        ])
    }

    pub fn from_json(value: &Value) -> Option<FilterCounts> {
        let fields = value.as_object().filter(|f| f.len() == 7)?;
        let opt_pair = |key: &str| match fields.get(key)? {
            Value::Null => Some(None),
            other => CountPair::from_json(other).map(Some),
        };
        Some(FilterCounts {
            matched: CountPair::from_json(fields.get("matched")?)?,
            work: CountPair::from_json(fields.get("work")?)?,
            visible: CountPair::from_json(fields.get("visible")?)?,
            added: opt_pair("added")?,
            removed: opt_pair("removed")?,
            reference_only: CountPair::from_json(fields.get("reference_only")?)?,
            mandatory_overlays: CountPair::from_json(fields.get("mandatory_overlays")?)?,
        })
    }
}

/// The output of [`FilterEvaluator::evaluate`]: counts, optional frozen member IDs, and the opaque request identity
/// proving the result came from the exact [`FilterPreviewRequest`] (P5-04).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FilterEvaluation {
    token: FilterRequestToken,
    pub counts: FilterCounts,
    pub frozen_members: Option<Vec<u64>>,
}

impl FilterEvaluation {
    /// Binds an evaluation result to the exact [`FilterPreviewRequest`] that produced it (P5-04).
    pub fn for_request(
        request: &FilterPreviewRequest,
        counts: FilterCounts,
        frozen_members: Option<Vec<u64>>,
    ) -> FilterEvaluation {
        FilterEvaluation { token: request.request_token.clone(), counts, frozen_members }
    }

    /// The opaque request identity carried by this evaluation.
    pub fn token(&self) -> &FilterRequestToken {
        &self.token
    }
}

/// Single canonical scope-composition rule shared between rule composition and frozen/unavailable evaluation (P5-10).
/// A reference-only rule never promotes a position to interactive `Work`.
pub fn compose_scope(
    composition: FilterComposition,
    active: Option<RuleScope>,
    staged: Option<RuleScope>,
) -> Option<RuleScope> {
    match composition {
        FilterComposition::Replace => staged,
        FilterComposition::Intersect => match (active, staged) {
            (Some(RuleScope::Work), Some(RuleScope::Work)) => Some(RuleScope::Work),
            (Some(_), Some(_)) => Some(RuleScope::Reference),
            _ => None,
        },
        FilterComposition::Union => active.or(staged),
        FilterComposition::Subtract => match (active, staged) {
            (Some(scope), None) => Some(scope),
            _ => None,
        },
    }
}

/// Single canonical rule composition function used for both preview counting and durable publication (P5-10).
/// Preserves first-match order and styles, ensures reference-only rules never make work, and enforces P5-14 limits.
pub fn compose_filter_rules(
    names: Option<&Names>,
    active: Option<&StoredFilter>,
    staged: &[FilterRule],
    composition: FilterComposition,
) -> Result<Vec<FilterRule>, Error> {
    if composition == FilterComposition::Replace {
        check_composed_limits(staged)?;
        return Ok(staged.to_vec());
    }
    let b_union = match staged {
        [] => "none".to_owned(),
        [only] => only.text.clone(),
        many => many.iter().map(|r| format!("({})", r.text)).collect::<Vec<_>>().join(" | "),
    };
    let raw_rules = match (active, composition) {
        // Absent active filter means all positions are Work; Intersect keeps staged scopes so Reference never makes Work.
        (None, FilterComposition::Intersect) => staged.to_vec(),
        (None, FilterComposition::Union) => vec![FilterRule::work("all")],
        (None, FilterComposition::Subtract) => vec![FilterRule::work(format!("!({b_union})"))],
        (Some(active_def), FilterComposition::Union) => {
            if active_def.kind != FilterKind::Query {
                return Err(Error::new(
                    code::NAMED_OBJECT_INVALID,
                    "cannot compose a live query over a frozen active filter without Replace",
                ));
            }
            if active_def.rules.len().saturating_add(staged.len()) > MAX_FILTER_RULES {
                return Err(Error::new(code::NAMED_OBJECT_INVALID, "composed filter exceeds rule count limit"));
            }
            let mut rules = active_def.rules.clone();
            rules.extend(staged.iter().cloned());
            rules
        }
        (Some(active_def), FilterComposition::Intersect) => {
            if active_def.kind != FilterKind::Query {
                return Err(Error::new(
                    code::NAMED_OBJECT_INVALID,
                    "cannot compose a live query over a frozen active filter without Replace",
                ));
            }
            let mut out = Vec::new();
            for r_a in &active_def.rules {
                if r_a.scope == RuleScope::Reference {
                    if out.len() >= MAX_FILTER_RULES {
                        return Err(Error::new(code::NAMED_OBJECT_INVALID, "composed filter exceeds rule count limit"));
                    }
                    out.push(FilterRule {
                        text: format!("({}) & ({b_union})", r_a.text),
                        scope: RuleScope::Reference,
                        style: r_a.style.clone(),
                    });
                } else {
                    for r_b in staged {
                        if out.len() >= MAX_FILTER_RULES {
                            return Err(Error::new(
                                code::NAMED_OBJECT_INVALID,
                                "composed filter exceeds rule count limit",
                            ));
                        }
                        out.push(FilterRule {
                            text: format!("({}) & ({})", r_a.text, r_b.text),
                            scope: r_b.scope,
                            style: r_a.style.clone().or_else(|| r_b.style.clone()),
                        });
                    }
                }
            }
            if out.is_empty() {
                out.push(FilterRule::work("none"));
            }
            out
        }
        (Some(active_def), FilterComposition::Subtract) => {
            if active_def.kind != FilterKind::Query {
                return Err(Error::new(
                    code::NAMED_OBJECT_INVALID,
                    "cannot compose a live query over a frozen active filter without Replace",
                ));
            }
            active_def
                .rules
                .iter()
                .map(|r| FilterRule {
                    text: format!("({}) & !({b_union})", r.text),
                    scope: r.scope,
                    style: r.style.clone(),
                })
                .collect()
        }
        (_, FilterComposition::Replace) => unreachable!(),
    };
    if raw_rules.len() > MAX_FILTER_RULES {
        return Err(Error::new(code::NAMED_OBJECT_INVALID, "composed filter exceeds rule count limit"));
    }
    let mut canonical = Vec::with_capacity(raw_rules.len());
    let mut total_chars = 0usize;
    for rule in raw_rules {
        let text = if let Some(names) = names {
            names
                .read_filter(&rule.text, None)
                .map_err(|err| Error::new(code::NAMED_OBJECT_INVALID, err.to_string()))?
                .text()
                .to_owned()
        } else {
            Filter::check_limits(&rule.text)
                .map_err(|err| Error::new(code::NAMED_OBJECT_INVALID, err.to_string()))?;
            rule.text
        };
        total_chars = total_chars.saturating_add(text.chars().count());
        if total_chars > MAX_FILTER_AGGREGATE_CHARS {
            return Err(Error::new(code::NAMED_OBJECT_INVALID, "composed filter exceeds aggregate character limit"));
        }
        canonical.push(FilterRule { text, scope: rule.scope, style: rule.style });
    }
    Ok(canonical)
}

fn check_composed_limits(rules: &[FilterRule]) -> Result<(), Error> {
    if rules.len() > MAX_FILTER_RULES {
        return Err(Error::new(code::NAMED_OBJECT_INVALID, "filter exceeds rule count limit"));
    }
    let mut total_chars = 0usize;
    for rule in rules {
        total_chars = total_chars.saturating_add(rule.text.chars().count());
        if total_chars > MAX_FILTER_AGGREGATE_CHARS {
            return Err(Error::new(code::NAMED_OBJECT_INVALID, "filter exceeds aggregate character limit"));
        }
    }
    Ok(())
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

/// Evaluates ordered filter rules against `names` and `situation`, returning first-match scope per position.
pub(crate) fn eval_rules_with(
    names: &Names,
    rules: &[FilterRule],
    situation: &Situation<'_>,
) -> Result<Vec<Option<RuleScope>>, Error> {
    let mut claimed: Vec<Option<RuleScope>> = vec![None; NP];
    for rule in rules {
        let parsed = names
            .read_filter(&rule.text, None)
            .map_err(|err| Error::new(code::NAMED_OBJECT_INVALID, err.to_string()))?;
        let mask = names.choose(&parsed, situation).map_err(choice_error)?;
        for (pos, &matched) in mask.iter().enumerate() {
            if matched && claimed[pos].is_none() {
                claimed[pos] = Some(rule.scope);
            }
        }
    }
    Ok(claimed)
}

/// Evaluates a stored filter (live query or frozen identity/position) against `exact`, `names`, and `situation`.
pub(crate) fn eval_stored_with(
    exact: &Context,
    names: &Names,
    def: &StoredFilter,
    situation: &Situation<'_>,
) -> Result<Vec<Option<RuleScope>>, Error> {
    match def.kind {
        FilterKind::Query => eval_rules_with(names, &def.rules, situation),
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
            let model = &exact.model;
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
            let claimed = eval_rules_with(&self.names, rules, &situation)?;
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

        // Active filter A: distinct Unavailable never falls back to all-work (P5-09).
        let active_claimed = match &request.active_state {
            AppliedFilterState::None => Some(vec![Some(RuleScope::Work); NP]),
            AppliedFilterState::Active(def) => Some(eval_stored_with(&self.exact, &self.names, def, &situation)?),
            AppliedFilterState::Unavailable(_) => None,
        };

        // Staged candidate B: a pre-frozen loaded definition evaluates its stored members directly (P5-02).
        let staged_claimed = match &request.staged_frozen {
            Some(frozen) => eval_stored_with(&self.exact, &self.names, frozen, &situation)?,
            None => eval_rules_with(&self.names, &request.rules, &situation)?,
        };

        // Compose A and B using the single canonical composition (P5-10).
        let mut result_claimed = if let Some(composed) = &request.composed_rules {
            eval_rules_with(&self.names, composed, &situation)?
        } else {
            let mut out = vec![None; NP];
            for pos in 0..NP {
                let active_scope = active_claimed.as_ref().and_then(|a| a[pos]);
                out[pos] = compose_scope(request.composition, active_scope, staged_claimed[pos]);
            }
            out
        };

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
        let (added, removed) = match &active_claimed {
            Some(active) => (
                Some(self.count_mask(|pos| {
                    result_claimed[pos] == Some(RuleScope::Work) && active[pos] != Some(RuleScope::Work)
                })),
                Some(self.count_mask(|pos| {
                    active[pos] == Some(RuleScope::Work) && result_claimed[pos] != Some(RuleScope::Work)
                })),
            ),
            None => (None, None),
        };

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
            FilterKind::Position | FilterKind::Identity
                if request.staged_frozen.is_some() && request.composition == FilterComposition::Replace =>
            {
                // Preserve exact stored members of a loaded frozen definition (P5-02).
                request.staged_frozen.as_ref().and_then(|f| f.members.clone())
            }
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

        Ok(FilterEvaluation::for_request(request, counts, frozen_members))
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
