//! Filter definitions, their stored records and their references (KN0.9, H15.4, LI.41; K2 P5).
//!
//! - A [`StoredFilter`] is a versioned (`filter-1`), self-contained, model-bound filter definition. The layer keeps it
//!   in `filter.apply` ([`FILTER_APPLY_RECORD`]), staged in `filter/draft` ([`FILTER_DRAFT_RECORD`]) as a
//!   [`DraftFilter`], or saved under `filter/saved/<encoded-name>` ([`saved_filter_record`]) as a [`SavedFilter`].
//! - Only the owning rows write those reserved records: `filter.apply` owns `filter.apply`; `filter.edit`,
//!   `filter.preset` and `filter.load` own `filter/draft`; `filter.save` owns `filter/saved/<encoded-name>`.
//! - A stored record is read in two steps. `preflight_filter_record` checks its grammar and every limit on the
//!   borrowed payload, before anything copies or hashes it. The command layer's `check_filter_record` then checks what
//!   the definition means: its canonical text, its object bindings and its named dependencies. Only the second step
//!   gives a usable definition.
//! - The legacy two-field apply record `{"epoch": {"int": ...}, "job": {"int": ...}}` ([`decode_legacy_apply_ref`])
//!   and the `structure.layer` predicate `{"cell": {"int": ...}, "layer": {"int": ...}}`
//!   ([`decode_legacy_layer_predicate`]) are decoded strictly; zero-based cell `c` is `layer(C<c+1>, L<d>)`.
//! - Counting is in the layer's evaluation module: [`FilterPreviewRequest`], [`CheckedEvaluation`],
//!   [`FilterEvaluator`].

use std::collections::{btree_map, BTreeMap};
use std::fmt;

use c600_jumble::model::POLES;
use c600_kernel::json::{self, Value};
use c600_kernel::{ORBITS, PIECES};
use c600_names::{Filter, Object, MAX_FILTER_CHARS};

pub use crate::layer::filter_eval::{
    AppliedFilterRequest, AppliedMembership, CheckedEvaluation, CountPair, CountedSet, EditorStamp, FilterCounts,
    FilterEvaluator, FilterPreview, FilterPreviewRequest, FilterReport, Member, MemberSets, ReportHandle, RequestId,
    RequestOrigin, Selection, SyncFilterEvaluator,
};
use crate::layer::{JUMBLE_ON_MODE, MODE};
use crate::receipt::{code, digest, Error, Revision};
use crate::workspace::{RecordRead, WorkspaceRecord};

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

/// FP.9's bound of one record object of the session store, in bytes of its canonical text.
const MAX_RECORD_BYTES: usize = 67_108_864;

/// The longest session name, in characters, that a stored capture revision may carry.
const MAX_SESSION_CHARS: usize = 1_024;

/// The longest format tag, in bytes, that an error repeats.
const MAX_TAG_BYTES: usize = 32;

/// Counts the whole copies and digests of filter and saved-set payloads on this thread, for the test that a refused
/// record is neither copied nor hashed. It exists only in builds with debug assertions or the `test-hooks` feature.
#[cfg(any(debug_assertions, feature = "test-hooks"))]
#[doc(hidden)]
pub mod probe {
    use std::cell::Cell;

    thread_local! {
        static COPIES: Cell<u64> = const { Cell::new(0) };
        static DIGESTS: Cell<u64> = const { Cell::new(0) };
    }

    pub(super) fn copied() {
        COPIES.with(|count| count.set(count.get() + 1));
    }

    pub(super) fn digested() {
        DIGESTS.with(|count| count.set(count.get() + 1));
    }

    /// The payload copies and digests this thread has made.
    pub fn counts() -> (u64, u64) {
        (COPIES.with(Cell::get), DIGESTS.with(Cell::get))
    }
}

/// Notes one whole copy of a checked payload for [`probe`].
pub(crate) fn note_copy() {
    #[cfg(any(debug_assertions, feature = "test-hooks"))]
    probe::copied();
}

/// Notes one digest of a checked payload for [`probe`].
pub(crate) fn note_digest() {
    #[cfg(any(debug_assertions, feature = "test-hooks"))]
    probe::digested();
}

/// Encodes a saved filter name injectively for its record key `filter/saved/<encoded-name>`.
pub fn saved_filter_record(name: &str) -> String {
    let mut encoded = String::with_capacity(FILTER_SAVED_PREFIX.len() + name.len());
    encoded.push_str(FILTER_SAVED_PREFIX);
    for &byte in name.as_bytes() {
        if plain_name_byte(byte) {
            encoded.push(byte as char);
        } else {
            encoded.push_str(&format!("%{byte:02X}"));
        }
    }
    encoded
}

/// Whether a saved filter's name keeps `byte` as it is in its record key.
fn plain_name_byte(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b'-')
}

/// Whether `record` is exactly the key of the saved filter `name`, compared without building the key.
fn is_saved_filter_record_of(record: &str, name: &str) -> bool {
    let Some(mut rest) = record.strip_prefix(FILTER_SAVED_PREFIX).map(str::as_bytes) else { return false };
    for &byte in name.as_bytes() {
        let hex = |digit: u8| b"0123456789ABCDEF"[usize::from(digit)];
        let encoded = [b'%', hex(byte >> 4), hex(byte & 15)];
        let written: &[u8] = if plain_name_byte(byte) { std::slice::from_ref(&byte) } else { &encoded };
        let Some(next) = rest.strip_prefix(written) else { return false };
        rest = next;
    }
    rest.is_empty() && !name.is_empty()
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
    is_saved_filter_record_of(record, &name).then_some(name)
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

/// The one work rule a recognized preset stages for `orbit`.
pub(crate) fn preset_rule(preset: &str, orbit: u64) -> Option<FilterRule> {
    let text = match preset {
        "orbit" => format!("O{orbit:02}"),
        "unsolved-in-orbit" => format!("O{orbit:02} & unsolved"),
        "orientation-wrong-in-orbit" => format!("O{orbit:02} & orientation_wrong"),
        _ => return None,
    };
    Some(FilterRule::work(text))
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
    let (job, epoch) = (native_nat(fields.get("job")?)?, native_nat(fields.get("epoch")?)?);
    (fields.len() == 2).then_some((job, epoch))
}

/// The parts of a `SavedFilterRef`, `{"name": Text, "version": Nat, "digest": Sha256Hex}`.
pub(crate) fn saved_filter_ref(value: &Value) -> Option<(&str, u64, &str)> {
    let fields = value.as_object()?;
    if fields.len() != 3 {
        return None;
    }
    let name = fields.get("name")?.as_str().filter(|s| !s.is_empty())?;
    let version = native_nat(fields.get("version")?).filter(|&v| v >= 1)?;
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

/// A natural in canonical decimal, 1 to 20 digits with no sign and no leading zero; the length is checked first.
pub(crate) fn canonical_nat(digits: &str) -> Option<u64> {
    let canonical = (1..=20).contains(&digits.len())
        && digits.bytes().all(|b| b.is_ascii_digit())
        && (digits.len() == 1 || !digits.starts_with('0'));
    canonical.then_some(digits)?.parse().ok()
}

/// A natural as the runtime writes it (`c600-json-1`): `{"int": "<decimal>"}` in canonical decimal.
pub(crate) fn runtime_nat(value: &Value) -> Option<u64> {
    canonical_nat(value.as_object().filter(|fields| fields.len() == 1)?.get("int")?.as_str()?)
}

/// A natural as a `filter-1` payload holds it: a JSON integer.
pub(crate) fn native_nat(value: &Value) -> Option<u64> {
    value.as_i64().and_then(|n| u64::try_from(n).ok())
}

/// The number of characters of `text`, or `None` past `limit`; it counts no further than the first excess character.
fn bounded_chars(text: &str, limit: usize) -> Option<usize> {
    Some(text.chars().take(limit + 1).count()).filter(|&count| count <= limit)
}

/// Decodes the exact legacy two-field `filter.apply` payload `{"epoch": {"int": "..."}, "job": {"int": "..."}}`.
pub fn decode_legacy_apply_ref(payload: &Value) -> Option<(u64, u64)> {
    let fields = payload.as_object().filter(|f| f.len() == 2)?;
    let epoch = runtime_nat(fields.get("epoch")?)?;
    let job = runtime_nat(fields.get("job")?)?;
    Some((epoch, job))
}

/// The cell and the layer of a tagged predicate or view: zero-based `cell` below 600 and `layer` up to 15.
fn tagged_layer(fields: &BTreeMap<String, Value>) -> Option<(u32, u32)> {
    let cell = u32::try_from(runtime_nat(fields.get("cell")?)?).ok().filter(|&c| (c as usize) < POLES)?;
    let layer = u32::try_from(runtime_nat(fields.get("layer")?)?).ok().filter(|&l| l <= MAX_LAYER)?;
    Some((cell, layer))
}

/// Decodes the exact `structure.layer` payload `{"cell": {"int": "..."}, "layer": {"int": "..."}}`.
/// Zero-based `cell` must be `< 600` and `layer` `<= 15`.
pub fn decode_legacy_layer_predicate(payload: &Value) -> Option<(u32, u32)> {
    tagged_layer(payload.as_object().filter(|f| f.len() == 2)?)
}

/// Decodes the view `filter.preview`'s pinned entry publishes (`filter_counts`):
/// `{"cell": {"int": ...}, "layer": {"int": ...}, "pieces": {"int": ...}, "slots": {"int": ...}}`.
pub(crate) fn decode_layer_counts_view(payload: &Value) -> Option<(u32, u32, usize, usize)> {
    let fields = payload.as_object().filter(|f| f.len() == 4)?;
    let (cell, layer) = tagged_layer(fields)?;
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

/// An object a definition's rules name, or a named dependency it reaches, stored alongside the rules (P5-08).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum FilterBinding {
    Cell(u64),
    Orbit(u64),
    Piece(u64),
    Position(u64),
    /// A named dependency: its provider, member kind and canonical digest, and `origin`, the order of the journal
    /// action that wrote it. An undo restores the origin with the value, and an equal value written again has a new
    /// one; the record's version, which only grows, is no part of it.
    Named {
        name: String,
        provider: FilterSetProvider,
        kind: FilterKind,
        digest: String,
        origin: u64,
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
        !matches!(self, FilterBinding::Named { .. })
    }

    pub fn to_json(&self) -> Value {
        let (kind, id) = match self {
            FilterBinding::Cell(id) => ("cell", id),
            FilterBinding::Orbit(id) => ("orbit", id),
            FilterBinding::Piece(id) => ("piece", id),
            FilterBinding::Position(id) => ("position", id),
            FilterBinding::Named { name, provider, kind, digest, origin } => {
                return json::object([
                    ("digest", Value::String(digest.clone())),
                    ("kind", Value::String("named".into())),
                    ("member_kind", Value::String(kind.as_str().to_owned())),
                    ("name", Value::String(name.clone())),
                    ("origin", Value::Int(*origin as i64)),
                    ("provider", Value::String(provider.as_str().to_owned())),
                ]);
            }
        };
        json::object([("id", Value::Int(*id as i64)), ("kind", Value::String(kind.into()))])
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
            StoredFilterError::WrongModel { .. } => Error::new(c600_kernel::codes::IDENTITY_MISMATCH, self.to_string()),
            StoredFilterError::UnknownVersion(_) | StoredFilterError::Malformed(_) => {
                Error::new(code::NAMED_OBJECT_INVALID, self.to_string())
            }
        }
    }
}

/// A grammar error of a stored record, in words that repeat none of its content.
fn malformed(detail: &str) -> StoredFilterError {
    StoredFilterError::Malformed(detail.to_owned())
}

/// Another format's error: its tag when that is short and plain, else a fixed text.
fn unknown_version(tag: &str) -> StoredFilterError {
    let plain = !tag.is_empty() && tag.len() <= MAX_TAG_BYTES && tag.bytes().all(plain_name_byte);
    StoredFilterError::UnknownVersion(if plain { tag } else { "unreadable" }.to_owned())
}

/// The room left for a record object, in bytes of its canonical text.
struct Room(usize);

impl Room {
    fn take(&mut self, bytes: usize) -> Option<()> {
        self.0 = self.0.checked_sub(bytes)?;
        Some(())
    }

    /// A string with its quotes and its ASCII escapes, which make no character shorter than its UTF-8 bytes.
    fn text(&mut self, text: &str) -> Option<()> {
        self.0.checked_sub(text.len() + 2)?;
        let written = text.chars().map(|c| match c {
            '"' | '\\' | '\n' | '\r' | '\t' | '\u{8}' | '\u{c}' => 2,
            ' '..='~' => 1,
            _ => 6 * c.len_utf16(),
        });
        self.take(written.sum::<usize>() + 2)
    }
}

/// The items of one open array or object of a payload.
enum Items<'a> {
    Array(std::slice::Iter<'a, Value>),
    Object(btree_map::Iter<'a, String, Value>),
}

/// Whether the session store can hold the record object `{"payload", "provenance"}`: its canonical bytes under FP.9's
/// bound, and its depth as the store reads it back.
pub(crate) fn within_record_limits(payload: &Value, provenance: &str) -> bool {
    record_room(payload, provenance).is_some()
}

/// The room the record object leaves under FP.9's bound. It walks the borrowed value and stops at the first excess.
fn record_room(payload: &Value, provenance: &str) -> Option<usize> {
    let mut room = Room(MAX_RECORD_BYTES);
    room.take(r#"{"payload":,"provenance":}"#.len())?;
    room.text(provenance)?;
    let mut open: Vec<Items<'_>> = Vec::new();
    let mut next = Some(payload);
    loop {
        match next.take() {
            None => {}
            Some(Value::Null | Value::Bool(true)) => room.take(4)?,
            Some(Value::Bool(false)) => room.take(5)?,
            Some(Value::Int(n)) => {
                let digits = n.unsigned_abs().checked_ilog10().unwrap_or(0) as usize + 1;
                room.take(digits + usize::from(*n < 0))?;
            }
            Some(Value::Number(lexeme)) => room.take(lexeme.len())?,
            Some(Value::String(text)) => room.text(text)?,
            Some(Value::Array(items)) => {
                room.take(2 + items.len().saturating_sub(1))?;
                open.push(Items::Array(items.iter()));
            }
            Some(Value::Object(fields)) => {
                room.take(2 + fields.len().saturating_sub(1))?;
                open.push(Items::Object(fields.iter()));
            }
        }
        // The record object itself is one level around the payload's.
        if open.len() + 1 > json::MAX_DEPTH {
            return None;
        }
        let Some(items) = open.last_mut() else { return Some(room.0) };
        next = match items {
            Items::Array(items) => items.next(),
            Items::Object(fields) => match fields.next() {
                Some((key, value)) => {
                    room.text(key)?;
                    room.take(1)?;
                    Some(value)
                }
                None => None,
            },
        };
        if next.is_none() {
            open.pop();
        }
    }
}

/// A capture revision (KN0.2's `RevisionRef`) as a stored payload holds it, read by borrow.
#[derive(Clone, Copy, Debug)]
pub(crate) struct RevisionView<'a> {
    session: &'a str,
    epoch: u64,
    identity: &'a str,
    mode: &'static str,
    head: &'a str,
    state: u64,
    workspace: u64,
    protection: u64,
    digest: &'a str,
}

impl<'a> RevisionView<'a> {
    /// Reads the nine fields of a revision of `model`, each counter with `nat`: [`native_nat`] in a `filter-1`
    /// payload, [`runtime_nat`] in a saved set's.
    pub(crate) fn read(value: &'a Value, model: &str, nat: fn(&Value) -> Option<u64>) -> Option<RevisionView<'a>> {
        let fields = value.as_object().filter(|fields| fields.len() == 9)?;
        let text = |key: &str| fields.get(key).and_then(Value::as_str);
        let count = |key: &str| fields.get(key).and_then(nat);
        Some(RevisionView {
            session: text("session").filter(|s| !s.is_empty() && bounded_chars(s, MAX_SESSION_CHARS).is_some())?,
            epoch: count("epoch")?,
            identity: text("identity").filter(|identity| *identity == model)?,
            mode: [MODE, JUMBLE_ON_MODE].into_iter().find(|mode| text("mode") == Some(*mode))?,
            head: text("head").filter(|head| head.strip_prefix('e').and_then(canonical_nat).is_some())?,
            state: count("state")?,
            workspace: count("workspace")?,
            protection: count("protection")?,
            digest: text("digest").filter(|digest| is_sha256_hex(digest))?,
        })
    }

    pub(crate) fn decode(&self) -> Revision {
        Revision {
            session: self.session.to_owned(),
            epoch: self.epoch,
            identity: self.identity.to_owned(),
            mode: self.mode,
            head: self.head.to_owned(),
            state: self.state,
            workspace: self.workspace,
            protection: self.protection,
            digest: self.digest.to_owned(),
        }
    }
}

/// One rule of a stored definition, read by borrow.
#[derive(Clone, Copy, Debug)]
struct RuleView<'a> {
    text: &'a str,
    scope: RuleScope,
    style: Option<&'a str>,
}

impl<'a> RuleView<'a> {
    fn read(value: &'a Value) -> Result<RuleView<'a>, StoredFilterError> {
        let fields = value.as_object().ok_or_else(|| malformed("a rule is not an object"))?;
        let known = 2 + usize::from(fields.contains_key("style"));
        if fields.len() != known {
            return Err(malformed("a rule must have `text`, `scope` and optional `style`"));
        }
        let text = fields.get("text").and_then(Value::as_str).ok_or_else(|| malformed("a rule has no `text`"))?;
        let scope = fields.get("scope").and_then(Value::as_str).and_then(RuleScope::from_str);
        let scope = scope.ok_or_else(|| malformed("a rule's `scope` must be `work` or `reference`"))?;
        let style = match fields.get("style") {
            None => None,
            Some(Value::String(style)) if valid_style_id(style) => Some(style.as_str()),
            Some(_) => return Err(malformed("a rule's `style` is not a style identifier")),
        };
        Ok(RuleView { text, scope, style })
    }
}

/// One binding of a stored definition, read by borrow.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum BindingView<'a> {
    /// A cell, an orbit, a piece or a position, which holds only its number.
    Object(FilterBinding),
    Named {
        name: &'a str,
        provider: FilterSetProvider,
        kind: FilterKind,
        digest: &'a str,
        origin: u64,
    },
}

impl<'a> BindingView<'a> {
    fn read(value: &'a Value) -> Result<BindingView<'a>, StoredFilterError> {
        let fields = value.as_object().ok_or_else(|| malformed("a binding is not an object"))?;
        let text = |key: &str| fields.get(key).and_then(Value::as_str);
        let kind = text("kind").ok_or_else(|| malformed("a binding has no `kind`"))?;
        if kind == "named" {
            if fields.len() != 6 {
                return Err(malformed("a named binding must be `{digest, kind, member_kind, name, origin, provider}`"));
            }
            let name = text("name").filter(|name| nameable(name));
            let name = name.ok_or_else(|| malformed("a named binding has no name that a rule can write"))?;
            let provider = text("provider").and_then(FilterSetProvider::from_str);
            let provider = provider.ok_or_else(|| malformed("a named binding's `provider` is not known"))?;
            let kind = text("member_kind").and_then(FilterKind::from_str);
            let kind = kind.ok_or_else(|| malformed("a named binding's `member_kind` is not known"))?;
            if provider == FilterSetProvider::SavedSet && kind == FilterKind::Query {
                return Err(malformed("a saved set is no query"));
            }
            let digest = text("digest").filter(|digest| is_sha256_hex(digest));
            let digest = digest.ok_or_else(|| malformed("a named binding's `digest` is not a SHA-256"))?;
            let origin = fields.get("origin").and_then(native_nat).filter(|&origin| origin >= 1);
            let origin = origin.ok_or_else(|| malformed("a named binding's `origin` must be 1 or more"))?;
            return Ok(BindingView::Named { name, provider, kind, digest, origin });
        }
        if fields.len() != 2 {
            return Err(malformed("an object binding must be `{id, kind}`"));
        }
        let (object, limit): (fn(u64) -> FilterBinding, usize) = match kind {
            "cell" => (FilterBinding::Cell, POLES),
            "orbit" => (FilterBinding::Orbit, ORBITS),
            "piece" => (FilterBinding::Piece, PIECES),
            "position" => (FilterBinding::Position, PIECES),
            _ => return Err(malformed("a binding's `kind` is not known")),
        };
        let id = fields.get("id").and_then(native_nat).filter(|&id| id < limit as u64);
        Ok(BindingView::Object(object(id.ok_or_else(|| malformed("a binding's `id` is out of range"))?)))
    }

    fn decode(&self) -> FilterBinding {
        match self {
            BindingView::Object(object) => object.clone(),
            BindingView::Named { name, provider, kind, digest, origin } => FilterBinding::Named {
                name: (*name).to_owned(),
                provider: *provider,
                kind: *kind,
                digest: (*digest).to_owned(),
                origin: *origin,
            },
        }
    }
}

/// Whether a rule can write `set("<name>")`: a nonempty name on one line, within one rule's length with `"` and `\`
/// escaped.
pub(crate) fn nameable(name: &str) -> bool {
    let mut room = MAX_FILTER_CHARS - r#"set("")"#.len();
    !name.is_empty()
        && name.chars().all(|c| {
            let width = 1 + usize::from(matches!(c, '"' | '\\'));
            let fits = !matches!(c, '\r' | '\n') && width <= room;
            room = room.saturating_sub(width);
            fits
        })
}

/// A frozen definition's captured IDs and revision, read by borrow.
#[derive(Clone, Copy, Debug)]
struct FrozenView<'a> {
    members: &'a [Value],
    references: &'a [Value],
    revision: RevisionView<'a>,
}

impl<'a> FrozenView<'a> {
    fn read(fields: &'a BTreeMap<String, Value>, model: &str) -> Result<FrozenView<'a>, StoredFilterError> {
        let list = |key: &str| fields.get(key).and_then(Value::as_array);
        let members = list("members").ok_or_else(|| malformed("a frozen filter has no list `members`"))?;
        let references = list("references").ok_or_else(|| malformed("a frozen filter has no list `references`"))?;
        if members.len() > PIECES || references.len() > PIECES - members.len() {
            return Err(malformed("a frozen filter names more pieces than the model has"));
        }
        let id = |value: &Value| native_nat(value).filter(|&id| id < PIECES as u64);
        if !(members.iter().chain(references).all(|value| id(value).is_some())) {
            return Err(malformed("a frozen filter names a piece or a position out of range"));
        }
        check_frozen_ids(members.iter().filter_map(id), references.iter().filter_map(id))?;
        let revision = fields.get("revision").and_then(|value| RevisionView::read(value, model, native_nat));
        let revision = revision.ok_or_else(|| malformed("a frozen filter's `revision` is not one of its model"))?;
        Ok(FrozenView { members, references, revision })
    }
}

/// Checks the two ID lists of a frozen definition: each strictly ascending, and no ID in both.
fn check_frozen_ids(
    members: impl Iterator<Item = u64> + Clone,
    references: impl Iterator<Item = u64> + Clone,
) -> Result<(), StoredFilterError> {
    fn ascending(mut ids: impl Iterator<Item = u64>) -> bool {
        let mut last = None;
        ids.all(|id| last.replace(id).is_none_or(|last| last < id))
    }
    if !ascending(members.clone()) || !ascending(references.clone()) {
        return Err(malformed("a frozen filter's IDs must be strictly ascending"));
    }
    let (mut members, mut references) = (members.peekable(), references.peekable());
    while let (Some(member), Some(reference)) = (members.peek(), references.peek()) {
        match member.cmp(reference) {
            std::cmp::Ordering::Less => members.next(),
            std::cmp::Ordering::Greater => references.next(),
            std::cmp::Ordering::Equal => return Err(malformed("a frozen filter names an ID in both of its lists")),
        };
    }
    Ok(())
}

/// A `filter-1` definition read by borrow: its grammar and every limit hold.
#[derive(Clone, Debug)]
pub(crate) struct DefinitionView<'a> {
    model: &'a str,
    kind: FilterKind,
    rules: Vec<RuleView<'a>>,
    bindings: Vec<BindingView<'a>>,
    frozen: Option<FrozenView<'a>>,
}

impl<'a> DefinitionView<'a> {
    /// Checks a definition on its borrowed payload: the format tag before anything else, then the model, the exact
    /// fields, the list lengths, the text lengths, the bindings, the frozen IDs and revision, and last each rule's
    /// syntax. A definition of another model than `expected` stops at its model.
    fn read(value: &'a Value, expected: Option<&str>) -> Result<DefinitionView<'a>, StoredFilterError> {
        let fields = value.as_object().ok_or_else(|| malformed("a definition is not an object"))?;
        let text = |key: &str| fields.get(key).and_then(Value::as_str);
        let format = text("format").ok_or_else(|| malformed("a definition has no `format`"))?;
        if format != FILTER_FORMAT_V1 {
            return Err(unknown_version(format));
        }
        let model = text("model").filter(|model| is_sha256_hex(model));
        let model = model.ok_or_else(|| malformed("a definition's `model` is not a model identity"))?;
        if let Some(expected) = expected.filter(|expected| *expected != model) {
            return Err(StoredFilterError::WrongModel { expected: expected.to_owned(), actual: model.to_owned() });
        }
        let kind = text("kind").and_then(FilterKind::from_str);
        let kind = kind.ok_or_else(|| malformed("a definition's `kind` must be `query`, `identity` or `position`"))?;
        let keys: &[&str] = match kind {
            FilterKind::Query => &["bindings", "format", "kind", "model", "rules"],
            FilterKind::Identity | FilterKind::Position => {
                &["bindings", "format", "kind", "members", "model", "references", "revision", "rules"]
            }
        };
        if fields.len() != keys.len() || !keys.iter().all(|key| fields.contains_key(*key)) {
            return Err(malformed("a definition has other fields than its kind"));
        }
        let list = |key: &str| fields.get(key).and_then(Value::as_array);
        let rules = list("rules").ok_or_else(|| malformed("a definition's `rules` is not a list"))?;
        let bindings = list("bindings").ok_or_else(|| malformed("a definition's `bindings` is not a list"))?;
        if rules.is_empty() || rules.len() > MAX_FILTER_RULES {
            return Err(StoredFilterError::Malformed(format!("a definition needs 1 to {MAX_FILTER_RULES} rules")));
        }
        if bindings.len() > MAX_FILTER_BINDINGS {
            return Err(StoredFilterError::Malformed(format!("a definition has over {MAX_FILTER_BINDINGS} bindings")));
        }
        let rules = rules.iter().map(RuleView::read).collect::<Result<Vec<_>, _>>()?;
        check_rule_lengths(rules.iter().map(|rule| rule.text)).map_err(malformed)?;
        let bindings = bindings.iter().map(BindingView::read).collect::<Result<Vec<_>, _>>()?;
        let frozen = match kind {
            FilterKind::Query => None,
            FilterKind::Identity | FilterKind::Position => Some(FrozenView::read(fields, model)?),
        };
        if rules.iter().any(|rule| Filter::check_limits(rule.text).is_err()) {
            return Err(malformed("a rule's `text` is no filter within the limits"));
        }
        Ok(DefinitionView { model, kind, rules, bindings, frozen })
    }

    /// The definition as an owned value: the one copy of a checked payload.
    pub(crate) fn decode(&self) -> StoredFilter {
        note_copy();
        let ids = |ids: &[Value]| ids.iter().filter_map(native_nat).collect::<Vec<u64>>();
        let rule = |rule: &RuleView<'_>| FilterRule {
            text: rule.text.to_owned(),
            scope: rule.scope,
            style: rule.style.map(str::to_owned),
        };
        StoredFilter {
            format: FILTER_FORMAT_V1.to_owned(),
            model: self.model.to_owned(),
            kind: self.kind,
            rules: self.rules.iter().map(rule).collect(),
            bindings: self.bindings.iter().map(BindingView::decode).collect(),
            members: self.frozen.map(|frozen| ids(frozen.members)),
            references: self.frozen.map(|frozen| ids(frozen.references)),
            revision: self.frozen.map(|frozen| frozen.revision.decode()),
        }
    }

    /// Whether this is what one of [`FILTER_PRESETS`] stages: one of the three expansions for the one orbit it binds.
    fn is_preset_expansion(&self) -> bool {
        let ([rule], [BindingView::Object(FilterBinding::Orbit(orbit))]) = (&self.rules[..], &self.bindings[..]) else {
            return false;
        };
        let expansion = |preset| preset_rule(preset, *orbit).is_some_and(|expected| expected.text == rule.text);
        let plain = rule.scope == RuleScope::Work && rule.style.is_none();
        self.kind == FilterKind::Query && plain && FILTER_PRESETS.into_iter().any(expansion)
    }
}

/// Checks the lengths of a definition's rules: each nonempty and within one rule's limit, and their sum within the
/// aggregate limit. It stops at the first excess character.
pub(crate) fn check_rule_lengths<'a>(texts: impl Iterator<Item = &'a str>) -> Result<(), &'static str> {
    let mut left = MAX_FILTER_AGGREGATE_CHARS;
    for text in texts {
        let chars = bounded_chars(text, MAX_FILTER_CHARS).filter(|&chars| chars > 0);
        let chars = chars.ok_or("a rule's `text` is empty or too long")?;
        left = left.checked_sub(chars).ok_or("the rules together are too long")?;
    }
    Ok(())
}

/// A `filter/draft` payload read by borrow.
#[derive(Clone, Debug)]
pub(crate) struct DraftView<'a> {
    composition: FilterComposition,
    target: FilterKind,
    definition: DefinitionView<'a>,
}

impl<'a> DraftView<'a> {
    fn read(value: &'a Value, expected: Option<&str>) -> Result<DraftView<'a>, StoredFilterError> {
        let fields = envelope(value, &["composition", "definition", "format", "target"])?;
        let text = |key: &str| fields.get(key).and_then(Value::as_str);
        let composition = text("composition").and_then(FilterComposition::from_str);
        let composition = composition.ok_or_else(|| malformed("a draft's `composition` is not known"))?;
        let target = text("target").and_then(FilterKind::from_str);
        let target = target.ok_or_else(|| malformed("a draft's `target` must be `query`, `identity` or `position`"))?;
        Ok(DraftView { composition, target, definition: DefinitionView::read(&fields["definition"], expected)? })
    }

    pub(crate) fn decode(&self) -> DraftFilter {
        DraftFilter { definition: self.definition.decode(), composition: self.composition, target: self.target }
    }

    /// Whether `filter.preset` can have staged this draft: a preset's expansion as a live query that replaces.
    pub(crate) fn is_preset(&self) -> bool {
        self.target == FilterKind::Query && self.replaces() && self.definition.is_preset_expansion()
    }

    /// Whether the draft replaces the applied filter, as every preset and every loaded filter does.
    pub(crate) fn replaces(&self) -> bool {
        self.composition == FilterComposition::Replace
    }

    /// Whether the draft can hold its definition: a frozen definition is only staged again as what it is.
    pub(crate) fn target_agrees(&self) -> bool {
        self.definition.kind == FilterKind::Query || (self.definition.kind == self.target && self.replaces())
    }
}

/// A `filter/saved/<encoded-name>` payload read by borrow.
#[derive(Clone, Debug)]
pub(crate) struct SavedView<'a> {
    name: &'a str,
    definition: DefinitionView<'a>,
}

impl<'a> SavedView<'a> {
    fn read(value: &'a Value, expected: Option<&str>) -> Result<SavedView<'a>, StoredFilterError> {
        let fields = envelope(value, &["definition", "format", "name"])?;
        let name = fields.get("name").and_then(Value::as_str).filter(|name| !name.is_empty());
        let name = name.ok_or_else(|| malformed("a saved filter has no name"))?;
        Ok(SavedView { name, definition: DefinitionView::read(&fields["definition"], expected)? })
    }

    pub(crate) fn decode(&self) -> SavedFilter {
        SavedFilter { name: self.name.to_owned(), definition: self.definition.decode() }
    }

    pub(crate) fn definition(&self) -> &DefinitionView<'a> {
        &self.definition
    }
}

/// The fields of a `filter-1` record around a definition, with exactly `keys`; another format's tag stops it first.
fn envelope<'a>(value: &'a Value, keys: &[&str]) -> Result<&'a BTreeMap<String, Value>, StoredFilterError> {
    let fields = value.as_object().ok_or_else(|| malformed("a filter record is not an object"))?;
    let format = fields.get("format").and_then(Value::as_str);
    let format = format.ok_or_else(|| malformed("a filter record has no `format`"))?;
    if format != FILTER_FORMAT_V1 {
        return Err(unknown_version(format));
    }
    if fields.len() != keys.len() || !keys.iter().all(|key| fields.contains_key(*key)) {
        return Err(malformed("a filter record has other fields than its key"));
    }
    Ok(fields)
}

/// What a reserved filter record holds, read by borrow. Every limit holds, so the reader may copy it or hash it.
#[derive(Clone, Debug)]
pub(crate) enum FilterRecordView<'a> {
    Definition(DefinitionView<'a>),
    Draft(DraftView<'a>),
    Saved(SavedView<'a>),
    /// `filter.apply` as sessions wrote it before `filter-1`: the epoch and job of the preview it applied.
    Legacy {
        epoch: u64,
        job: u64,
    },
    /// A record in the limits that this program cannot use: another format, another model or no filter at all.
    Unusable(StoredFilterError),
}

/// Checks the reserved record `record` on its borrowed payload: the session store's limits, the format tag, and the
/// grammar of the record's kind with every limit of a definition. An error is damage: no session of this program
/// writes such a `filter-1` record. A record of another format or model is not read further, and is
/// [`FilterRecordView::Unusable`].
pub(crate) fn preflight_filter_record<'a>(
    record: &str,
    payload: &'a Value,
    provenance: &str,
    model: &str,
) -> Result<FilterRecordView<'a>, StoredFilterError> {
    if !within_record_limits(payload, provenance) {
        return Err(malformed("a filter record is over the session's limits"));
    }
    if record == FILTER_APPLY_RECORD {
        if let Some((epoch, job)) = decode_legacy_apply_ref(payload) {
            return Ok(FilterRecordView::Legacy { epoch, job });
        }
    }
    if payload.get("format").and_then(Value::as_str).is_none() {
        return Ok(FilterRecordView::Unusable(malformed("a filter record names no format")));
    }
    let read = if record == FILTER_APPLY_RECORD {
        DefinitionView::read(payload, Some(model)).map(FilterRecordView::Definition)
    } else if record == FILTER_DRAFT_RECORD {
        DraftView::read(payload, Some(model)).map(FilterRecordView::Draft)
    } else {
        SavedView::read(payload, Some(model)).and_then(|saved| match is_saved_filter_record_of(record, saved.name) {
            true => Ok(FilterRecordView::Saved(saved)),
            false => Err(malformed("a saved filter's name is not its record's")),
        })
    };
    match read {
        Err(unusable @ (StoredFilterError::UnknownVersion(_) | StoredFilterError::WrongModel { .. })) => {
            Ok(FilterRecordView::Unusable(unusable))
        }
        read => read,
    }
}

/// The read (KN0.8) of a record a filter depends on, present or absent. Its content digest is made only after the
/// record's borrowed check: a filter record's, a saved set's, or for another record the session's limits.
pub(crate) fn checked_filter_read(
    record: &str,
    entry: Option<&WorkspaceRecord>,
    model: &str,
) -> Result<RecordRead, Error> {
    if let Some(value) = entry.and_then(|entry| entry.value.as_ref()) {
        if is_reserved_filter_record(record) {
            preflight_filter_record(record, &value.payload, &value.provenance, model)
                .map_err(StoredFilterError::into_command_error)?;
        } else if !within_record_limits(&value.payload, &value.provenance) {
            return Err(malformed("a record is over the session's limits").into_command_error());
        } else if let Some(name) = record.strip_prefix(crate::sets::SAVED_SET_PREFIX) {
            crate::sets::preflight_saved_set(&value.payload, name, model)?;
        }
        note_digest();
    }
    Ok(RecordRead::of(record, entry))
}

/// The read of a record that fails its borrowed check. Its content is not digested, so the digest is empty; its version
/// says when the record is written again.
pub(crate) fn unusable_read(record: &str, entry: Option<&WorkspaceRecord>) -> RecordRead {
    RecordRead { record: record.to_owned(), digest: String::new(), version: entry.map_or(0, |entry| entry.version) }
}

/// A versioned, self-contained stored filter definition (`filter-1`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StoredFilter {
    pub format: String,
    pub model: String,
    pub kind: FilterKind,
    pub rules: Vec<FilterRule>,
    pub bindings: Vec<FilterBinding>,
    /// Present iff `kind` is `Identity` or `Position`: the captured work IDs, strictly ascending and below `PIECES`.
    pub members: Option<Vec<u64>>,
    /// Present iff `kind` is `Identity` or `Position`: the captured reference-only IDs, strictly ascending, below
    /// `PIECES` and none of them in `members`.
    pub references: Option<Vec<u64>>,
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
            references: None,
            revision: None,
        }
    }

    /// A `filter-1` definition frozen at `revision`, from the work and reference IDs of one evaluation. IDs that are
    /// out of order, repeated, in both lists or out of range are refused, never repaired.
    pub(crate) fn frozen(
        kind: FilterKind,
        rules: Vec<FilterRule>,
        bindings: Vec<FilterBinding>,
        members: Vec<u64>,
        references: Vec<u64>,
        revision: Revision,
    ) -> Result<StoredFilter, StoredFilterError> {
        if kind == FilterKind::Query {
            return Err(malformed("a query has no members"));
        }
        if members.iter().chain(&references).any(|&id| id >= PIECES as u64) {
            return Err(malformed("a frozen filter names a piece or a position out of range"));
        }
        check_frozen_ids(members.iter().copied(), references.iter().copied())?;
        Ok(StoredFilter {
            format: FILTER_FORMAT_V1.to_owned(),
            model: revision.identity.clone(),
            kind,
            rules,
            bindings,
            members: Some(members),
            references: Some(references),
            revision: Some(revision),
        })
    }

    /// Translates a decoded `structure.layer` `(cell, layer)` predicate (zero-based `cell`) into a `filter-1`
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
        let ids = |ids: &[u64]| Value::Array(ids.iter().map(|&id| Value::Int(id as i64)).collect());
        let mut fields = BTreeMap::new();
        fields.insert("bindings".to_owned(), Value::Array(self.bindings.iter().map(FilterBinding::to_json).collect()));
        fields.insert("format".to_owned(), Value::String(self.format.clone()));
        fields.insert("kind".to_owned(), Value::String(self.kind.as_str().to_owned()));
        fields.insert("model".to_owned(), Value::String(self.model.clone()));
        fields.insert("rules".to_owned(), Value::Array(self.rules.iter().map(FilterRule::to_json).collect()));
        if let Some(members) = &self.members {
            fields.insert("members".to_owned(), ids(members));
        }
        if let Some(references) = &self.references {
            fields.insert("references".to_owned(), ids(references));
        }
        if let Some(revision) = &self.revision {
            fields.insert("revision".to_owned(), revision.to_json());
        }
        Value::Object(fields)
    }

    /// Strictly decodes a `filter-1` payload: its grammar and limits, checked before anything is copied. What the
    /// rules mean and whether the bindings are theirs is not checked here.
    pub fn from_payload(value: &Value) -> Result<StoredFilter, StoredFilterError> {
        DefinitionView::read(value, None).map(|view| view.decode())
    }

    /// Strictly decodes a `filter-1` payload and requires its `model` to match `expected_model`.
    pub fn from_payload_for_model(value: &Value, expected_model: &str) -> Result<StoredFilter, StoredFilterError> {
        DefinitionView::read(value, Some(expected_model)).map(|view| view.decode())
    }

    /// Canonical SHA-256 digest of this stored filter's durable payload.
    pub fn digest(&self) -> String {
        digest(&self.to_payload())
    }

    /// If this is a single work-scope canonical layer predicate `layer(C<cell+1>, L<layer>)` (optionally wrapped in
    /// balanced parentheses) with matching `Cell` binding, returns zero-based `(cell, layer)`.
    pub fn as_layer_predicate(&self) -> Option<(u32, u32)> {
        let [rule] = &self.rules[..] else { return None };
        let (cell, layer) = parse_canonical_layer_text(&rule.text)?;
        let plain = self.kind == FilterKind::Query && rule.scope == RuleScope::Work;
        (plain && self.bindings == [FilterBinding::Cell(u64::from(cell))]).then_some((cell, layer))
    }
}

/// Parses exact canonical `layer(C<1..=600>, L<0..=15>)`, stripping balanced outer parentheses, into zero-based
/// `(cell, layer)`.
pub(crate) fn parse_canonical_layer_text(mut text: &str) -> Option<(u32, u32)> {
    while let Some(stripped) = text.strip_prefix('(').and_then(|s| s.strip_suffix(')')) {
        text = stripped;
    }
    let inner = text.strip_prefix("layer(")?.strip_suffix(')')?;
    let (cell, layer) = inner.split_once(", ")?;
    let cell = canonical_nat(cell.strip_prefix('C')?).filter(|cell| (1..=POLES as u64).contains(cell))?;
    let layer = canonical_nat(layer.strip_prefix('L')?).filter(|&layer| layer <= u64::from(MAX_LAYER))?;
    Some((cell as u32 - 1, layer as u32))
}

/// A staged filter draft written to `filter/draft` by `filter.edit`, `filter.preset`, or `filter.load`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DraftFilter {
    pub definition: StoredFilter,
    pub composition: FilterComposition,
    /// What applying the draft gives: a live `Query`, or a frozen capture. `Identity` or `Position` over a query asks
    /// for a new capture; over a definition frozen as the same kind, from `filter.load`, it keeps that definition
    /// verbatim, its IDs and its revision included (P5-02).
    pub target: FilterKind,
}

impl DraftFilter {
    pub fn to_payload(&self) -> Value {
        json::object([
            ("composition", Value::String(self.composition.as_str().to_owned())),
            ("definition", self.definition.to_payload()),
            ("format", Value::String(FILTER_FORMAT_V1.to_owned())),
            ("target", Value::String(self.target.as_str().to_owned())),
        ])
    }

    pub fn from_payload(value: &Value) -> Result<DraftFilter, StoredFilterError> {
        DraftView::read(value, None).map(|view| view.decode())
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
        SavedView::read(value, None).map(|view| view.decode())
    }

    pub fn from_record(
        expected_name: &str,
        expected_model: &str,
        value: &Value,
    ) -> Result<SavedFilter, StoredFilterError> {
        let saved = SavedView::read(value, Some(expected_model))?;
        if saved.name != expected_name {
            return Err(malformed("a saved filter's name is not its record's"));
        }
        Ok(saved.decode())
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

/// Why a stored filter cannot be evaluated or displayed (P5-08, P5-09).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FilterUnavailable {
    /// The record holds no filter, or a definition whose text, bindings or target do not agree.
    Form(String),
    /// The stored filter names an unknown format version.
    UnknownVersion(String),
    /// The stored filter belongs to another model.
    OtherModel,
    /// The definition's text cannot be read yet: the session has no names of its objects.
    AwaitingNames,
    /// A legacy reference to a preview of another epoch.
    OtherEpoch,
    /// A legacy reference to a preview the layer does not keep.
    NotKept,
    /// A legacy reference to a preview whose predicate was written again.
    PredicateWritten,
    /// A referenced named set or saved query changed provider, kind, digest, origin, or went missing/ambiguous.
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
            FilterUnavailable::AwaitingNames => f.write_str("the filter waits for the names of the session's objects"),
            FilterUnavailable::OtherEpoch => f.write_str("the filter preview it names is from another epoch"),
            FilterUnavailable::NotKept => f.write_str("the filter preview it names is not kept"),
            FilterUnavailable::PredicateWritten => f.write_str("the predicate of its preview was written again"),
            FilterUnavailable::DependencyChanged(detail) => write!(f, "filter dependency changed: {detail}"),
            FilterUnavailable::Refused(err_code) => write!(f, "filter evaluation refused ({err_code})"),
        }
    }
}

impl From<StoredFilterError> for FilterUnavailable {
    fn from(err: StoredFilterError) -> FilterUnavailable {
        match err {
            StoredFilterError::UnknownVersion(tag) => FilterUnavailable::UnknownVersion(tag),
            StoredFilterError::WrongModel { .. } => FilterUnavailable::OtherModel,
            StoredFilterError::Malformed(detail) => FilterUnavailable::Form(detail),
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
/// admission, and immediately before durable publication (A3 rules 9 and 12). Who asked for the preview is not here:
/// the request's [`RequestId`] holds that.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FilterPreviewBasis {
    pub session: String,
    pub epoch: u64,
    pub model: String,
    pub mode: &'static str,
    pub state: u64,
    pub state_digest: String,
    /// The read of `filter.apply`, absence included.
    pub active_filter: Option<RecordRead>,
    pub reads: Vec<RecordRead>,
    pub deps: FilterAtomDeps,
    /// Captured `(version of its record, value)` when `deps.working_orbit` or `display_policy.show_reference_buffers`.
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
            Some(OpenPreviewBasis::Building { job }) => {
                json::object([("job", Value::Int(*job as i64)), ("state", Value::String("building".into()))])
            }
            Some(OpenPreviewBasis::Open { id, base_digest, effect_digest }) => json::object([
                ("base_digest", Value::String(base_digest.clone())),
                ("effect_digest", Value::String(effect_digest.clone())),
                ("id", Value::Int(*id as i64)),
                ("state", Value::String("open".into())),
            ]),
        };
        digest(&json::object([
            ("active_filter", self.active_filter.as_ref().map_or(Value::Null, RecordRead::to_json)),
            ("epoch", Value::Int(self.epoch as i64)),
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::workspace::RecordValue;

    fn stored(payload: &Value, provenance: &str) -> Vec<u8> {
        let value = RecordValue { payload: payload.clone(), provenance: provenance.to_owned() };
        value.to_json().canonical().into_bytes()
    }

    /// The walk over a borrowed record measures the text that the session store writes, and takes the depth and the
    /// integers that the store reads back: every `i64`, so the random epoch of a session that was opened again too.
    #[test]
    fn the_limits_of_a_record_are_the_stores() {
        let text = |s: &str| Value::String(s.to_owned());
        let numbers = [0, 9, 10, -10, 1 << 53, i64::MAX, i64::MIN].map(Value::Int);
        for payload in [
            Value::Null,
            json::object([]),
            text("plain \"quoted\" \\ \u{8}\t\n\u{c}\r \u{1} \u{7f} \u{e9} \u{4e2d} \u{1f600}"),
            json::object([
                ("\u{e9}", Value::Bool(true)),
                ("b", Value::Bool(false)),
                ("n", Value::Number("1.5e3".into())),
            ]),
            Value::Array(Vec::from(numbers)),
            Value::Array(vec![Value::Array(Vec::new()), json::object([("a", Value::Null)])]),
        ] {
            let bytes = stored(&payload, "a \"block\"");
            assert_eq!(record_room(&payload, "a \"block\""), Some(MAX_RECORD_BYTES - bytes.len()), "{payload:?}");
            assert!(json::parse(&bytes).is_ok(), "{payload:?}");
        }
        for (levels, held) in [(json::MAX_DEPTH - 1, true), (json::MAX_DEPTH, false)] {
            let payload = (0..levels).fold(Value::Null, |inner, _| Value::Array(vec![inner]));
            assert_eq!(within_record_limits(&payload, "block"), held, "{levels} levels");
            assert_eq!(json::parse(&stored(&payload, "block")).is_ok(), held, "{levels} levels");
        }
    }
}
