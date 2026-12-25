//! The closed record of a script-drawn view (V1-03): decoding from canonical 600 Cell Script values, validation against
//! exact schema, token, status, link and resource limits, and column resolution.
//!
//! No floating point participates in any decision here, no unsafe code is used, no input panics, and every refusal is
//! typed with what failed, which field or row failed, and any exceeded limit (following [`crate::overlay`]'s host-local
//! `m6h:` refusal form without adding to chapter 13's language error catalogue).

#![forbid(unsafe_code)]

use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::sync::Arc;

use c600_digest::sha256_hex;
use c600_kernel::json::{self, Value as JsonValue};
use c600_run::encode::encode;
use c600_run::interp::Sink;
use c600_run::transfer::{canonical_quad, canonical_ratio, check_sink, MAX_FRAME};
use c600_run::value::{compare, parse_integer, parse_ratio, q5_of, Ratio, Value};

use crate::results::Refusal;

/// Host-local refusal code for view records, layouts, publications and picks (not in chapter 13's catalogue).
pub const REFUSED: &str = "m6h:view.refused";

/// Only view record schema version 1 is admitted.
pub const RECORD_VERSION: u64 = 1;

/// Maximum rows per published view record (V1-03 candidate ceiling; covers 600 caps and dense scatter plots while
/// keeping validation, layout and source-map expansion bounded).
pub const MAX_ROWS: usize = 4_096;

/// Maximum directed/undirected edges per published view record (V1-03 candidate ceiling; averages two edges per row at
/// `MAX_ROWS` while keeping layout index buffers small).
pub const MAX_EDGES: usize = 8_192;

/// Maximum fields per flat row record (V1-03; bounds row width and inspection table density).
pub const MAX_ROW_FIELDS: usize = 12;

/// Maximum non-empty labels emitted per publication (V1-03; one label per row at `MAX_ROWS`).
pub const MAX_LABELS: usize = 4_096;

/// Maximum UTF-8 byte length of a single label (V1-03; keeps labels concise and prevents layout overflow).
pub const MAX_LABEL_BYTES: usize = 64;

/// Maximum cumulative UTF-8 bytes across all labels in one publication (V1-03; 128 KiB bounds glyph/text memory).
pub const MAX_TOTAL_LABEL_BYTES: usize = 128 * 1024;

/// Maximum UTF-8 byte length of any bounded `Text` cell in a row (covers 64-hex digests and short identifiers without
/// allowing unbounded text blobs inside row records).
pub const MAX_TEXT_BYTES: usize = 256;

/// Maximum colour buckets in `ink` (V1-03; up to 7 thresholds in `cuts` mapping into 8 discrete design tokens).
pub const MAX_COLOUR_BUCKETS: usize = 8;

/// Maximum size thresholds in `radii` (V1-03; 0..=3 thresholds mapping into 1..=4 existing chart-dot radius units).
pub const MAX_RADII_THRESHOLDS: usize = 3;

/// Maximum decimal digits per exact numeric component (`Int`, `Rat` num/den, `Q5` a/b/d) (V1-03; bounds exact
/// comparison and normalization work per value).
pub const MAX_EXACT_DIGITS: usize = 256;

/// Maximum canonical script output size in bytes (V1-03; 2 MiB ceiling on `c600-json-1` published record bytes).
pub const MAX_CANONICAL_OUTPUT_BYTES: usize = 2 * 1024 * 1024;

/// Maximum canonical expanded display publication size in bytes including source maps (V1-03; 4 MiB ceiling checked via
/// `c600_display::canonical::measure`).
pub const MAX_PUBLICATION_BYTES: u64 = 4 * 1024 * 1024;

/// Maximum runtime transfer-frame size in bytes (`c600_run::transfer::MAX_FRAME`, 16 MiB).
pub const MAX_TRANSFER_FRAME_BYTES: usize = MAX_FRAME;

/// Number of caps in the 600-cell model: valid cap IDs are `0..600` (cap 600 is refused).
pub const MAX_CAPS: u32 = 600;

/// Number of pieces in the shipped 600-cell model: valid piece IDs are `0..177_120`.
pub const MAX_PIECES: u32 = c600_kernel::PIECES as u32;

/// The exact closed set of 15 fields required on every V1-03 view record.
pub const RECORD_FIELDS: [&str; 15] = [
    "cuts", "edges", "ink", "kind", "label", "layout", "link", "radii", "rows", "size", "status", "v", "value", "x",
    "y",
];

/// Closed allowlist of permitted chart ink tokens from `tools/looklab/data/design/system.json`.
///
/// Host-reserved state, severity, commit and evidence tokens (`state.*`, `severity.*`, `commit.*`, `rail.status.*`,
/// `numeral.undefined`) are intentionally excluded so a script cannot spoof host status or evidence cues.
pub const PERMITTED_CHART_TOKENS: [&str; 22] = [
    "text",
    "text.dim",
    "text.primary",
    "text.secondary",
    "text.disabled",
    "border.subtle",
    "border.strong",
    "grid.line",
    "script.frame",
    "accent.base",
    "accent.strong",
    "tint.jumble.height.2",
    "tint.jumble.height.4",
    "tint.jumble.height.6",
    "tint.jumble.height.above",
    "tint.jumble.contact_class.1",
    "tint.jumble.contact_class.2",
    "tint.jumble.contact_class.3",
    "tint.jumble.contact_class.4",
    "tint.jumble.contact_class.5",
    "tint.jumble.contact_class.6",
    "tint.jumble.contact_class.overflow",
];

/// Closed set of row status tokens admitted by V1-03.
pub const PERMITTED_STATUSES: [&str; 4] = ["admissible", "blocked", "uncertain", "incomplete"];

/// Command-namespace prefixes rejected in script text so script data never masquerades as executable commands.
const FORBIDDEN_COMMAND_PREFIXES: [&str; 8] =
    ["operation.", "session.", "jumble.", "twist.", "protection.", "workspace.", "file.", "tool."];

/// Host evidence words (EVD.32) and evidence prefixes rejected in script labels/text.
const FORBIDDEN_EVIDENCE_LABELS: [&str; 8] =
    ["proved", "finite instance", "certified", "verified", "evd:", "evidence:", "claim:", "theorem:"];

/// BBCode / markup tags rejected in script text alongside `<` and `>`.
const FORBIDDEN_MARKUP_TAGS: [&str; 12] =
    ["[b]", "[/b]", "[i]", "[/i]", "[u]", "[/u]", "[url", "[color", "[img", "[code", "[font", "[size"];

/// A named resource limit breach reported in a [`ViewRefusal`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LimitBreach {
    pub name: &'static str,
    pub actual: u64,
    pub max: u64,
}

/// The typed reason a view record, layout, publication or pick was refused.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RefusalKind {
    NoncanonicalInput,
    WrongVersion,
    UnknownField,
    MissingField,
    DuplicateField,
    InvalidType,
    UnknownLayout,
    UnknownKind,
    InvalidSelector,
    UnknownColumn,
    UnknownToken,
    InvalidStatus,
    StatusValueConflict,
    SchemaMismatch,
    ForbiddenValue,
    InvalidControlChar,
    InvalidMarkup,
    InvalidCommand,
    InvalidEvidenceLabel,
    InvalidEdge,
    InvalidLink,
    ThresholdsNotIncreasing,
    ScaleLengthMismatch,
    LimitExceeded,
    NonFiniteCoordinate,
    InvalidViewport,
    InvalidSource,
    DisplayRejected,
}

/// Typed refusal carrying what failed, where it failed (field and/or 0-based row), and any limit breached.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ViewRefusal {
    pub code: &'static str,
    pub kind: RefusalKind,
    pub field: Option<String>,
    pub row: Option<usize>,
    pub limit: Option<LimitBreach>,
    pub message: String,
}

impl ViewRefusal {
    pub fn new(kind: RefusalKind, message: impl Into<String>) -> ViewRefusal {
        ViewRefusal { code: REFUSED, kind, field: None, row: None, limit: None, message: message.into() }
    }

    pub fn in_field(mut self, field: impl Into<String>) -> ViewRefusal {
        self.field = Some(field.into());
        self
    }

    pub fn at_row(mut self, row: usize) -> ViewRefusal {
        self.row = Some(row);
        self
    }

    pub fn over_limit(mut self, name: &'static str, actual: u64, max: u64) -> ViewRefusal {
        self.limit = Some(LimitBreach { name, actual, max });
        self
    }

    /// Converts this typed refusal into [`crate::results::Refusal`], matching [`crate::overlay`]'s refusal form.
    pub fn into_refusal(self) -> Refusal {
        Refusal::new(self.code, self.to_string())
    }
}

impl fmt::Display for ViewRefusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:?}", self.kind)?;
        if let Some(field) = &self.field {
            write!(f, " in `{field}`")?;
        }
        if let Some(row) = self.row {
            write!(f, " at row {row}")?;
        }
        if let Some(limit) = &self.limit {
            write!(f, " ({}: {} > {})", limit.name, limit.actual, limit.max)?;
        }
        write!(f, ": {}", self.message)
    }
}

impl std::error::Error for ViewRefusal {}

/// Bound subject cardinality used to validate `piece` and `cap` link IDs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SubjectBounds {
    pub caps: u32,
    pub pieces: u32,
}

impl Default for SubjectBounds {
    fn default() -> SubjectBounds {
        SubjectBounds { caps: MAX_CAPS, pieces: MAX_PIECES }
    }
}

/// The three admitted view layouts (V1-03).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ViewLayout {
    Xy,
    Caps,
    Table,
}

impl ViewLayout {
    pub fn as_str(self) -> &'static str {
        match self {
            ViewLayout::Xy => "xy",
            ViewLayout::Caps => "caps",
            ViewLayout::Table => "table",
        }
    }
}

/// The four admitted object link kinds (V1-03).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ObjectKind {
    Piece,
    Cap,
    Step,
    None,
}

impl ObjectKind {
    pub fn as_str(self) -> &'static str {
        match self {
            ObjectKind::Piece => "piece",
            ObjectKind::Cap => "cap",
            ObjectKind::Step => "step",
            ObjectKind::None => "none",
        }
    }
}

/// The four admitted row statuses (V1-03).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RowStatus {
    Admissible,
    Blocked,
    Uncertain,
    Incomplete,
}

impl RowStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            RowStatus::Admissible => "admissible",
            RowStatus::Blocked => "blocked",
            RowStatus::Uncertain => "uncertain",
            RowStatus::Incomplete => "incomplete",
        }
    }

    /// Blocked, uncertain and incomplete rows require missing measurements (V1-03).
    pub fn requires_missing_measurements(self) -> bool {
        !matches!(self, RowStatus::Admissible)
    }
}

/// A validated exact numeric value (`Int`, `Rat` or `Q5` from `c600-run`) with every decimal component bounded by
/// [`MAX_EXACT_DIGITS`].
#[derive(Clone, Debug)]
pub struct ExactNumber {
    value: Value,
}

impl ExactNumber {
    /// Wraps a `c600_run::value::Value` if it is a canonical exact number within [`MAX_EXACT_DIGITS`].
    pub fn from_value(value: &Value, field: &str, row: Option<usize>) -> Result<ExactNumber, ViewRefusal> {
        let with_loc = |mut refusal: ViewRefusal| {
            refusal = refusal.in_field(field);
            if let Some(r) = row {
                refusal = refusal.at_row(r);
            }
            refusal
        };
        match value {
            Value::Int(n) => {
                check_digits(n, field, row)?;
                Ok(ExactNumber { value: value.clone() })
            }
            Value::Rat(r) => {
                if !canonical_ratio(r) {
                    return Err(with_loc(ViewRefusal::new(
                        RefusalKind::NoncanonicalInput,
                        "rational is not in canonical lowest terms with positive denominator",
                    )));
                }
                check_digits(&r.num, field, row)?;
                check_digits(&r.den, field, row)?;
                Ok(ExactNumber { value: value.clone() })
            }
            Value::Q5(q) => {
                if !canonical_quad(q) {
                    return Err(with_loc(ViewRefusal::new(
                        RefusalKind::NoncanonicalInput,
                        "Q5 value is not in canonical lowest terms with positive denominator",
                    )));
                }
                check_digits(&q.a, field, row)?;
                check_digits(&q.b, field, row)?;
                check_digits(&q.d, field, row)?;
                Ok(ExactNumber { value: value.clone() })
            }
            Value::Approx(_) | Value::ApproxBool(_) => {
                Err(with_loc(ViewRefusal::new(RefusalKind::ForbiddenValue, "approximate values are refused")))
            }
            _ => Err(with_loc(ViewRefusal::new(
                RefusalKind::InvalidType,
                "expected an exact number (Nat, Int, Rat or Q5)",
            ))),
        }
    }

    pub fn from_i64(n: i64) -> ExactNumber {
        ExactNumber { value: Value::int(n) }
    }

    pub fn as_value(&self) -> &Value {
        &self.value
    }

    /// Exact mathematical comparison using [`c600_run::value::compare`].
    pub fn exact_cmp(&self, other: &ExactNumber) -> Ordering {
        compare(&self.value, &other.value).expect("ExactNumber always holds Int, Rat or Q5")
    }

    /// Returns the non-negative integer value if this exact number is a non-negative `Int` fitting `u64`.
    pub fn as_nat_u64(&self) -> Option<u64> {
        match &self.value {
            Value::Int(n) => n.to_string().parse::<u64>().ok(),
            _ => None,
        }
    }

    /// Canonical `c600-json-1` text (without trailing newline) for inspection and digesting.
    pub fn canonical_text(&self) -> String {
        let mut buf = Vec::new();
        encode(&self.value, &mut buf).expect("validated ExactNumber encodes canonically");
        if buf.last() == Some(&b'\n') {
            buf.pop();
        }
        String::from_utf8(buf).expect("canonical JSON is UTF-8")
    }

    /// Concise exact numeral string for display/labels (never rounded to float).
    pub fn display_text(&self) -> String {
        match &self.value {
            Value::Int(n) => n.to_string(),
            Value::Rat(r) => {
                let den = r.den.to_string();
                if den == "1" {
                    r.num.to_string()
                } else {
                    format!("{}/{den}", r.num)
                }
            }
            Value::Q5(q) => {
                let (a, b, d) = (q.a.to_string(), q.b.to_string(), q.d.to_string());
                if b == "0" {
                    if d == "1" {
                        a
                    } else {
                        format!("{a}/{d}")
                    }
                } else if d == "1" {
                    format!("{a}+{b}*sqrt5")
                } else {
                    format!("({a}+{b}*sqrt5)/{d}")
                }
            }
            _ => unreachable!("ExactNumber always holds Int, Rat or Q5"),
        }
    }
}

impl PartialEq for ExactNumber {
    fn eq(&self, other: &Self) -> bool {
        self.exact_cmp(other) == Ordering::Equal
    }
}

impl Eq for ExactNumber {}

impl PartialOrd for ExactNumber {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for ExactNumber {
    fn cmp(&self, other: &Self) -> Ordering {
        self.exact_cmp(other)
    }
}

/// One cell of a flat row record (V1-03).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CellValue {
    Exact(ExactNumber),
    OptionalExact(Option<ExactNumber>),
    Text(String),
}

/// Column kind checked for homogeneity across rows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ColumnKind {
    Exact,
    OptionalExact,
    Text,
}

impl CellValue {
    pub fn kind(&self) -> ColumnKind {
        match self {
            CellValue::Exact(_) => ColumnKind::Exact,
            CellValue::OptionalExact(_) => ColumnKind::OptionalExact,
            CellValue::Text(_) => ColumnKind::Text,
        }
    }

    pub fn exact_number(&self) -> Option<&ExactNumber> {
        match self {
            CellValue::Exact(n) => Some(n),
            CellValue::OptionalExact(opt) => opt.as_ref(),
            CellValue::Text(_) => None,
        }
    }

    /// Exact text for host inspection (never rounded).
    pub fn inspection_text(&self) -> Option<String> {
        match self {
            CellValue::Exact(n) => Some(n.display_text()),
            CellValue::OptionalExact(opt) => opt.as_ref().map(ExactNumber::display_text),
            CellValue::Text(s) => Some(s.clone()),
        }
    }

    /// Canonical `c600-json-1` representation of this cell for exact inspection.
    pub fn canonical_text(&self) -> String {
        match self {
            CellValue::Exact(n) => n.canonical_text(),
            CellValue::OptionalExact(Some(n)) => format!("[{}]", n.canonical_text()),
            CellValue::OptionalExact(None) => "[]".to_owned(),
            CellValue::Text(s) => JsonValue::String(s.clone()).canonical(),
        }
    }
}

/// Direct field selectors of a view record (never expressions or paths).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Selectors {
    pub x: String,
    pub y: String,
    pub value: String,
    pub size: String,
    pub label: String,
    pub link: String,
    pub status: String,
}

/// Decoded but not yet cross-validated record produced by [`decode`] or [`decode_canonical`].
#[derive(Clone, Debug)]
pub struct RawViewRecord {
    pub version: u64,
    pub layout: ViewLayout,
    pub kind: ObjectKind,
    pub selectors: Selectors,
    pub cuts: Vec<ExactNumber>,
    pub ink: Vec<String>,
    pub radii: Vec<ExactNumber>,
    pub column_order: Vec<String>,
    pub rows: Vec<BTreeMap<String, CellValue>>,
    pub edges: Vec<[usize; 2]>,
    pub canonical_bytes: Vec<u8>,
    pub record_digest: String,
}

/// Validated view record produced by [`validate`].
#[derive(Clone, Debug)]
pub struct ValidatedRecord {
    pub raw: RawViewRecord,
    pub schema: BTreeMap<String, ColumnKind>,
    pub label_count: usize,
    pub label_bytes: usize,
    pub bounds: SubjectBounds,
}

/// A resolved object link from a row's `link` column.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ResolvedLink {
    Piece(u32),
    Cap(u32),
    Step(u64),
}

/// One row after column resolution.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ResolvedRow {
    pub index: usize,
    pub x: Option<ExactNumber>,
    pub y: Option<ExactNumber>,
    pub value: Option<ExactNumber>,
    pub size: Option<ExactNumber>,
    pub label: Option<String>,
    pub link: Option<ResolvedLink>,
    pub status: Option<RowStatus>,
    /// All row fields in supplied column order for exact inspection and table display.
    pub fields: Vec<(String, CellValue)>,
}

/// Resolved columns ready for layout ([`crate::panels::layout`]) and publication ([`crate::panels::publication`]).
#[derive(Clone, Debug)]
pub struct ResolvedColumns {
    pub layout: ViewLayout,
    pub kind: ObjectKind,
    pub selectors: Selectors,
    pub column_order: Vec<String>,
    pub rows: Vec<ResolvedRow>,
    pub edges: Vec<[usize; 2]>,
    pub cuts: Vec<ExactNumber>,
    pub ink: Vec<String>,
    pub radii: Vec<ExactNumber>,
    pub canonical_bytes: Vec<u8>,
    pub record_digest: String,
    pub bounds: SubjectBounds,
}

fn check_digits(n: &impl fmt::Display, field: &str, row: Option<usize>) -> Result<(), ViewRefusal> {
    let text = n.to_string();
    let digits = text.strip_prefix('-').unwrap_or(&text).len();
    if digits > MAX_EXACT_DIGITS {
        let mut refusal = ViewRefusal::new(
            RefusalKind::LimitExceeded,
            format!("exact numeric component has {digits} decimal digits, above {MAX_EXACT_DIGITS}"),
        )
        .in_field(field)
        .over_limit("exact_digits", digits as u64, MAX_EXACT_DIGITS as u64);
        if let Some(r) = row {
            refusal = refusal.at_row(r);
        }
        return Err(refusal);
    }
    Ok(())
}

fn check_plain_text(text: &str, field: &str, row: Option<usize>, max_bytes: usize) -> Result<(), ViewRefusal> {
    let loc = |mut r: ViewRefusal| {
        r = r.in_field(field);
        if let Some(i) = row {
            r = r.at_row(i);
        }
        r
    };
    if text.len() > max_bytes {
        return Err(loc(ViewRefusal::new(
            RefusalKind::LimitExceeded,
            format!("text is {} UTF-8 bytes, above {max_bytes}", text.len()),
        )
        .over_limit("text_bytes", text.len() as u64, max_bytes as u64)));
    }
    if text.chars().any(char::is_control) {
        return Err(loc(ViewRefusal::new(
            RefusalKind::InvalidControlChar,
            "control characters are refused in view text",
        )));
    }
    if text.contains('<') || text.contains('>') {
        return Err(loc(ViewRefusal::new(RefusalKind::InvalidMarkup, "markup characters `<` and `>` are refused")));
    }
    let lower = text.to_ascii_lowercase();
    if FORBIDDEN_MARKUP_TAGS.iter().any(|tag| lower.contains(tag)) {
        return Err(loc(ViewRefusal::new(RefusalKind::InvalidMarkup, "markup tags are refused")));
    }
    let trimmed = lower.trim();
    if FORBIDDEN_COMMAND_PREFIXES.iter().any(|prefix| trimmed.starts_with(prefix)) {
        return Err(loc(ViewRefusal::new(RefusalKind::InvalidCommand, "command names are refused in view content")));
    }
    if FORBIDDEN_EVIDENCE_LABELS.iter().any(|word| {
        if word.ends_with(':') {
            trimmed.starts_with(word)
        } else {
            trimmed == *word
        }
    }) {
        return Err(loc(ViewRefusal::new(
            RefusalKind::InvalidEvidenceLabel,
            "host evidence labels are refused in script view content",
        )));
    }
    Ok(())
}

fn check_field_identifier(name: &str, field: &str, row: Option<usize>) -> Result<(), ViewRefusal> {
    let loc = |mut r: ViewRefusal| {
        r = r.in_field(field);
        if let Some(i) = row {
            r = r.at_row(i);
        }
        r
    };
    if name.is_empty() {
        return Err(loc(ViewRefusal::new(RefusalKind::InvalidSelector, "field name must not be empty")));
    }
    if name.len() > MAX_LABEL_BYTES {
        return Err(loc(ViewRefusal::new(
            RefusalKind::LimitExceeded,
            format!("field name exceeds {MAX_LABEL_BYTES} bytes"),
        )
        .over_limit("field_name_bytes", name.len() as u64, MAX_LABEL_BYTES as u64)));
    }
    if name.chars().any(char::is_control) {
        return Err(loc(ViewRefusal::new(
            RefusalKind::InvalidControlChar,
            "control characters are refused in field names",
        )));
    }
    let bytes = name.as_bytes();
    let valid_start = bytes[0].is_ascii_alphabetic() || bytes[0] == b'_';
    let valid_rest = bytes[1..].iter().all(|b| b.is_ascii_alphanumeric() || *b == b'_');
    if !valid_start || !valid_rest {
        return Err(loc(ViewRefusal::new(
            RefusalKind::InvalidSelector,
            format!("`{name}` is not a direct field name; expressions and paths are refused"),
        )));
    }
    Ok(())
}

fn decode_selector(value: &Value, field: &str) -> Result<String, ViewRefusal> {
    let Value::Text(text) = value else {
        return Err(ViewRefusal::new(RefusalKind::InvalidType, "selector must be Text").in_field(field));
    };
    let s = text.as_str();
    if s.is_empty() {
        return Ok(String::new());
    }
    check_field_identifier(s, field, None)?;
    Ok(s.to_owned())
}

fn decode_cell(value: &Value, field: &str, row: usize) -> Result<CellValue, ViewRefusal> {
    match value {
        Value::Int(_) | Value::Rat(_) | Value::Q5(_) => {
            Ok(CellValue::Exact(ExactNumber::from_value(value, field, Some(row))?))
        }
        Value::Text(text) => {
            check_plain_text(text.as_str(), field, Some(row), MAX_TEXT_BYTES)?;
            Ok(CellValue::Text(text.as_str().to_owned()))
        }
        Value::List(list) => match list.items() {
            [] => Ok(CellValue::OptionalExact(None)),
            [only] => match only {
                Value::Int(_) | Value::Rat(_) | Value::Q5(_) => {
                    Ok(CellValue::OptionalExact(Some(ExactNumber::from_value(only, field, Some(row))?)))
                }
                Value::Approx(_) | Value::ApproxBool(_) => Err(ViewRefusal::new(
                    RefusalKind::ForbiddenValue,
                    "approximate values are refused inside optional exact lists",
                )
                .in_field(field)
                .at_row(row)),
                Value::Record(_) | Value::List(_) | Value::Set(_) | Value::Map(_) => Err(ViewRefusal::new(
                    RefusalKind::ForbiddenValue,
                    "nested records or collections are refused in flat rows",
                )
                .in_field(field)
                .at_row(row)),
                _ => Err(ViewRefusal::new(
                    RefusalKind::InvalidType,
                    "an optional list cell may hold at most one exact number",
                )
                .in_field(field)
                .at_row(row)),
            },
            many => Err(ViewRefusal::new(
                RefusalKind::InvalidType,
                format!("an optional exact list cell must have 0 or 1 elements, not {}", many.len()),
            )
            .in_field(field)
            .at_row(row)),
        },
        Value::Approx(_) | Value::ApproxBool(_) => {
            Err(ViewRefusal::new(RefusalKind::ForbiddenValue, "approximate values are refused in view rows")
                .in_field(field)
                .at_row(row))
        }
        Value::Closure(_) | Value::Fn(_) => {
            Err(ViewRefusal::new(RefusalKind::ForbiddenValue, "executable values are refused in view rows")
                .in_field(field)
                .at_row(row))
        }
        Value::Record(_) | Value::Set(_) | Value::Map(_) => {
            Err(ViewRefusal::new(RefusalKind::ForbiddenValue, "nested records or marks are refused in flat rows")
                .in_field(field)
                .at_row(row))
        }
        Value::Target(_) | Value::RotationRequest(_) | Value::Receipt(_) => Err(ViewRefusal::new(
            RefusalKind::InvalidCommand,
            "command targets, requests and receipts are refused in view rows",
        )
        .in_field(field)
        .at_row(row)),
        Value::EndTest(..) | Value::Holds(_) => Err(ViewRefusal::new(
            RefusalKind::InvalidEvidenceLabel,
            "evidence verdicts and certificates are refused in view rows",
        )
        .in_field(field)
        .at_row(row)),
        _ => Err(ViewRefusal::new(
            RefusalKind::ForbiddenValue,
            "unsupported value kind in flat row (allowed: Nat, Int, Rat, Q5, bounded Text, or 0/1-element exact list)",
        )
        .in_field(field)
        .at_row(row)),
    }
}

/// Decodes a runtime `c600_run::value::Value` into a [`RawViewRecord`], enforcing canonical encoding, transfer-frame
/// bounds, canonical output byte ceiling, closed top-level schema, version `v = 1`, flat row structure and exact value
/// kinds.
pub fn decode(value: &Value) -> Result<RawViewRecord, ViewRefusal> {
    let mut canonical_bytes = Vec::new();
    encode(value, &mut canonical_bytes).map_err(|_| {
        ViewRefusal::new(
            RefusalKind::NoncanonicalInput,
            "view record has no canonical c600-json-1 form (e.g. executable, handle, receipt or duplicate key)",
        )
    })?;
    if canonical_bytes.len() > MAX_CANONICAL_OUTPUT_BYTES {
        return Err(ViewRefusal::new(
            RefusalKind::LimitExceeded,
            format!("canonical script output is {} bytes, above {MAX_CANONICAL_OUTPUT_BYTES}", canonical_bytes.len()),
        )
        .in_field("record")
        .over_limit("canonical_output_bytes", canonical_bytes.len() as u64, MAX_CANONICAL_OUTPUT_BYTES as u64));
    }
    let frame_size = check_sink(&Sink::View, value, &canonical_bytes).map_err(|code| {
        if code == c600_run::interp::code::HOST_EXHAUSTED {
            ViewRefusal::new(
                RefusalKind::LimitExceeded,
                format!("view sink frame exceeds transfer limit {MAX_TRANSFER_FRAME_BYTES}"),
            )
            .in_field("record")
            .over_limit(
                "transfer_frame_bytes",
                canonical_bytes.len() as u64,
                MAX_TRANSFER_FRAME_BYTES as u64,
            )
        } else {
            ViewRefusal::new(
                RefusalKind::NoncanonicalInput,
                format!("view value rejected by runtime transfer check ({code})"),
            )
        }
    })?;
    if frame_size > MAX_TRANSFER_FRAME_BYTES {
        return Err(ViewRefusal::new(
            RefusalKind::LimitExceeded,
            format!("view sink frame is {frame_size} bytes, above {MAX_TRANSFER_FRAME_BYTES}"),
        )
        .in_field("record")
        .over_limit("transfer_frame_bytes", frame_size as u64, MAX_TRANSFER_FRAME_BYTES as u64));
    }
    decode_with_bytes(value, canonical_bytes)
}

/// Decodes canonical `c600-json-1` bytes (as emitted by `c600_run::encode::encode`) into a [`RawViewRecord`].
pub fn decode_canonical(bytes: &[u8]) -> Result<RawViewRecord, ViewRefusal> {
    if bytes.len() > MAX_CANONICAL_OUTPUT_BYTES {
        return Err(ViewRefusal::new(
            RefusalKind::LimitExceeded,
            format!("canonical script output is {} bytes, above {MAX_CANONICAL_OUTPUT_BYTES}", bytes.len()),
        )
        .in_field("record")
        .over_limit("canonical_output_bytes", bytes.len() as u64, MAX_CANONICAL_OUTPUT_BYTES as u64));
    }
    let parsed = json::parse(bytes)
        .map_err(|_| ViewRefusal::new(RefusalKind::NoncanonicalInput, "canonical view output is not valid JSON"))?;
    let value = json_to_run_value(&parsed, "record")?;
    let raw = decode(&value)?;
    if raw.canonical_bytes != bytes {
        return Err(ViewRefusal::new(
            RefusalKind::NoncanonicalInput,
            "input bytes are not in canonical c600-json-1 form",
        ));
    }
    Ok(raw)
}

fn json_to_run_value(json: &JsonValue, field: &str) -> Result<Value, ViewRefusal> {
    match json {
        JsonValue::String(s) => Ok(Value::text(s)),
        JsonValue::Array(items) => {
            let mut out = Vec::with_capacity(items.len());
            for item in items {
                out.push(json_to_run_value(item, field)?);
            }
            Ok(Value::list(out))
        }
        JsonValue::Object(map) => {
            if map.len() == 1 {
                if let Some(JsonValue::String(n)) = map.get("int") {
                    let parsed = parse_integer(n).ok_or_else(|| {
                        ViewRefusal::new(RefusalKind::NoncanonicalInput, format!("invalid exact int `{n}`"))
                            .in_field(field)
                    })?;
                    return Ok(Value::int(parsed));
                }
                if let Some(JsonValue::Array(parts)) = map.get("rat") {
                    let [JsonValue::String(num), JsonValue::String(den)] = parts.as_slice() else {
                        return Err(
                            ViewRefusal::new(RefusalKind::NoncanonicalInput, "malformed rat wrapper").in_field(field)
                        );
                    };
                    let (n, d) = parse_ratio(num, den).ok_or_else(|| {
                        ViewRefusal::new(RefusalKind::NoncanonicalInput, "invalid rational components").in_field(field)
                    })?;
                    return Ok(Value::Rat(Arc::new(Ratio::new(n, d))));
                }
                if let Some(JsonValue::Array(parts)) = map.get("q5") {
                    let [JsonValue::String(a), JsonValue::String(b), JsonValue::String(d)] = parts.as_slice() else {
                        return Err(
                            ViewRefusal::new(RefusalKind::NoncanonicalInput, "malformed q5 wrapper").in_field(field)
                        );
                    };
                    let a = parse_integer(a).ok_or_else(|| {
                        ViewRefusal::new(RefusalKind::NoncanonicalInput, "invalid q5 a component").in_field(field)
                    })?;
                    let b = parse_integer(b).ok_or_else(|| {
                        ViewRefusal::new(RefusalKind::NoncanonicalInput, "invalid q5 b component").in_field(field)
                    })?;
                    let d = parse_integer(d).ok_or_else(|| {
                        ViewRefusal::new(RefusalKind::NoncanonicalInput, "invalid q5 d component").in_field(field)
                    })?;
                    return q5_of(&Value::int(a), &Value::int(b), &Value::int(d)).ok_or_else(|| {
                        ViewRefusal::new(RefusalKind::NoncanonicalInput, "zero q5 denominator").in_field(field)
                    });
                }
                if map.contains_key("f64") {
                    return Err(ViewRefusal::new(
                        RefusalKind::ForbiddenValue,
                        "approximate f64 values are refused in view records",
                    )
                    .in_field(field));
                }
            }
            let mut fields = Vec::with_capacity(map.len());
            for (k, v) in map {
                fields.push((k.as_str(), json_to_run_value(v, k)?));
            }
            Ok(Value::record(fields))
        }
        JsonValue::Bool(_) | JsonValue::Null | JsonValue::Int(_) | JsonValue::Number(_) => Err(ViewRefusal::new(
            RefusalKind::ForbiddenValue,
            "bare JSON booleans, nulls or unboxed numbers are not permitted in V1-03 canonical records",
        )
        .in_field(field)),
    }
}

fn decode_with_bytes(value: &Value, canonical_bytes: Vec<u8>) -> Result<RawViewRecord, ViewRefusal> {
    let Value::Record(record) = value else {
        return Err(ViewRefusal::new(RefusalKind::InvalidType, "top-level view publication must be a record"));
    };
    let mut fields: BTreeMap<&str, &Value> = BTreeMap::new();
    for (name, val) in record.fields() {
        let key = name.as_str();
        if fields.insert(key, val).is_some() {
            return Err(ViewRefusal::new(RefusalKind::DuplicateField, format!("duplicate field `{key}`")).in_field(key));
        }
        if !RECORD_FIELDS.contains(&key) {
            return Err(
                ViewRefusal::new(RefusalKind::UnknownField, format!("unknown record field `{key}`")).in_field(key)
            );
        }
    }
    for required in RECORD_FIELDS {
        if !fields.contains_key(required) {
            return Err(ViewRefusal::new(RefusalKind::MissingField, format!("missing required field `{required}`"))
                .in_field(required));
        }
    }

    let v_exact = ExactNumber::from_value(fields["v"], "v", None)?;
    let Some(version) = v_exact.as_nat_u64() else {
        return Err(ViewRefusal::new(RefusalKind::WrongVersion, "record version `v` must be integer 1").in_field("v"));
    };
    if version != RECORD_VERSION {
        return Err(ViewRefusal::new(
            RefusalKind::WrongVersion,
            format!("unsupported record version {version}; expected {RECORD_VERSION}"),
        )
        .in_field("v"));
    }

    let layout = match fields["layout"] {
        Value::Text(s) => match s.as_str() {
            "xy" => ViewLayout::Xy,
            "caps" => ViewLayout::Caps,
            "table" => ViewLayout::Table,
            other => {
                return Err(ViewRefusal::new(
                    RefusalKind::UnknownLayout,
                    format!("unknown layout `{other}`; expected xy, caps or table"),
                )
                .in_field("layout"));
            }
        },
        _ => return Err(ViewRefusal::new(RefusalKind::InvalidType, "`layout` must be Text").in_field("layout")),
    };

    let kind = match fields["kind"] {
        Value::Text(s) => match s.as_str() {
            "piece" => ObjectKind::Piece,
            "cap" => ObjectKind::Cap,
            "step" => ObjectKind::Step,
            "none" => ObjectKind::None,
            other => {
                return Err(ViewRefusal::new(
                    RefusalKind::UnknownKind,
                    format!("unknown object kind `{other}`; expected piece, cap, step or none"),
                )
                .in_field("kind"));
            }
        },
        _ => return Err(ViewRefusal::new(RefusalKind::InvalidType, "`kind` must be Text").in_field("kind")),
    };

    let selectors = Selectors {
        x: decode_selector(fields["x"], "x")?,
        y: decode_selector(fields["y"], "y")?,
        value: decode_selector(fields["value"], "value")?,
        size: decode_selector(fields["size"], "size")?,
        label: decode_selector(fields["label"], "label")?,
        link: decode_selector(fields["link"], "link")?,
        status: decode_selector(fields["status"], "status")?,
    };

    let cuts = decode_exact_list(fields["cuts"], "cuts")?;
    let radii = decode_exact_list(fields["radii"], "radii")?;
    let ink = decode_text_list(fields["ink"], "ink")?;
    let edges = decode_edges(fields["edges"])?;
    let (column_order, rows) = decode_rows(fields["rows"])?;

    let record_digest = sha256_hex(&canonical_bytes);
    Ok(RawViewRecord {
        version,
        layout,
        kind,
        selectors,
        cuts,
        ink,
        radii,
        column_order,
        rows,
        edges,
        canonical_bytes,
        record_digest,
    })
}

fn decode_exact_list(value: &Value, field: &str) -> Result<Vec<ExactNumber>, ViewRefusal> {
    let Value::List(list) = value else {
        return Err(ViewRefusal::new(RefusalKind::InvalidType, format!("`{field}` must be a List")).in_field(field));
    };
    let mut out = Vec::with_capacity(list.items().len());
    for (idx, item) in list.items().iter().enumerate() {
        out.push(ExactNumber::from_value(item, field, Some(idx))?);
    }
    Ok(out)
}

fn decode_text_list(value: &Value, field: &str) -> Result<Vec<String>, ViewRefusal> {
    let Value::List(list) = value else {
        return Err(ViewRefusal::new(RefusalKind::InvalidType, format!("`{field}` must be a List")).in_field(field));
    };
    let mut out = Vec::with_capacity(list.items().len());
    for (idx, item) in list.items().iter().enumerate() {
        let Value::Text(text) = item else {
            return Err(ViewRefusal::new(RefusalKind::InvalidType, format!("`{field}` items must be Text"))
                .in_field(field)
                .at_row(idx));
        };
        if text.as_str().chars().any(char::is_control) {
            return Err(ViewRefusal::new(
                RefusalKind::InvalidControlChar,
                "control characters are refused in token names",
            )
            .in_field(field)
            .at_row(idx));
        }
        out.push(text.as_str().to_owned());
    }
    Ok(out)
}

fn decode_edges(value: &Value) -> Result<Vec<[usize; 2]>, ViewRefusal> {
    let Value::List(list) = value else {
        return Err(ViewRefusal::new(RefusalKind::InvalidType, "`edges` must be a List").in_field("edges"));
    };
    if list.items().len() > MAX_EDGES {
        return Err(ViewRefusal::new(
            RefusalKind::LimitExceeded,
            format!("{} edges exceeds limit {MAX_EDGES}", list.items().len()),
        )
        .in_field("edges")
        .over_limit("edges", list.items().len() as u64, MAX_EDGES as u64));
    }
    let mut edges = Vec::with_capacity(list.items().len());
    for (idx, item) in list.items().iter().enumerate() {
        let Value::List(pair) = item else {
            return Err(ViewRefusal::new(RefusalKind::InvalidEdge, "each edge must be a two-element list")
                .in_field("edges")
                .at_row(idx));
        };
        let [a, b] = pair.items() else {
            return Err(ViewRefusal::new(
                RefusalKind::InvalidEdge,
                format!("each edge must have exactly 2 indices, not {}", pair.items().len()),
            )
            .in_field("edges")
            .at_row(idx));
        };
        let parse_index = |v: &Value| -> Result<usize, ViewRefusal> {
            let exact = ExactNumber::from_value(v, "edges", Some(idx))?;
            let n = exact.as_nat_u64().ok_or_else(|| {
                ViewRefusal::new(RefusalKind::InvalidEdge, "edge index must be a non-negative integer")
                    .in_field("edges")
                    .at_row(idx)
            })?;
            usize::try_from(n).map_err(|_| {
                ViewRefusal::new(RefusalKind::InvalidEdge, "edge index overflows host usize")
                    .in_field("edges")
                    .at_row(idx)
            })
        };
        edges.push([parse_index(a)?, parse_index(b)?]);
    }
    Ok(edges)
}

fn decode_rows(value: &Value) -> Result<(Vec<String>, Vec<BTreeMap<String, CellValue>>), ViewRefusal> {
    let Value::List(list) = value else {
        return Err(ViewRefusal::new(RefusalKind::InvalidType, "`rows` must be a List").in_field("rows"));
    };
    if list.items().len() > MAX_ROWS {
        return Err(ViewRefusal::new(
            RefusalKind::LimitExceeded,
            format!("{} rows exceeds limit {MAX_ROWS}", list.items().len()),
        )
        .in_field("rows")
        .over_limit("rows", list.items().len() as u64, MAX_ROWS as u64));
    }
    let mut column_order = Vec::new();
    let mut rows = Vec::with_capacity(list.items().len());
    for (row_idx, item) in list.items().iter().enumerate() {
        let Value::Record(rec) = item else {
            return Err(ViewRefusal::new(RefusalKind::InvalidType, "each row must be a flat record")
                .in_field("rows")
                .at_row(row_idx));
        };
        if rec.fields().len() > MAX_ROW_FIELDS {
            return Err(ViewRefusal::new(
                RefusalKind::LimitExceeded,
                format!("row has {} fields, above {MAX_ROW_FIELDS}", rec.fields().len()),
            )
            .in_field("rows")
            .at_row(row_idx)
            .over_limit("row_fields", rec.fields().len() as u64, MAX_ROW_FIELDS as u64));
        }
        let mut row_map = BTreeMap::new();
        for (name, val) in rec.fields() {
            let key = name.as_str();
            check_field_identifier(key, key, Some(row_idx))?;
            if row_map.contains_key(key) {
                return Err(ViewRefusal::new(RefusalKind::DuplicateField, format!("duplicate field `{key}` in row"))
                    .in_field(key)
                    .at_row(row_idx));
            }
            let cell = decode_cell(val, key, row_idx)?;
            if row_idx == 0 {
                column_order.push(key.to_owned());
            }
            row_map.insert(key.to_owned(), cell);
        }
        rows.push(row_map);
    }
    Ok((column_order, rows))
}

fn check_strictly_increasing(thresholds: &[ExactNumber], field: &str) -> Result<(), ViewRefusal> {
    for (idx, pair) in thresholds.windows(2).enumerate() {
        if pair[0].exact_cmp(&pair[1]) != Ordering::Less {
            return Err(ViewRefusal::new(
                RefusalKind::ThresholdsNotIncreasing,
                format!("`{field}` thresholds must be strictly increasing under exact comparison"),
            )
            .in_field(field)
            .at_row(idx + 1));
        }
    }
    Ok(())
}

/// Validates a decoded [`RawViewRecord`] against all V1-03 semantic rules, scale constraints, tokens, status rules,
/// row homogeneity, label bounds, edge bounds and subject link bounds.
pub fn validate(raw: RawViewRecord, bounds: &SubjectBounds) -> Result<ValidatedRecord, ViewRefusal> {
    // 1. Validate thresholds and token scales.
    check_strictly_increasing(&raw.cuts, "cuts")?;
    check_strictly_increasing(&raw.radii, "radii")?;

    for (idx, token) in raw.ink.iter().enumerate() {
        if !PERMITTED_CHART_TOKENS.contains(&token.as_str()) {
            return Err(ViewRefusal::new(
                RefusalKind::UnknownToken,
                format!("token `{token}` is not a permitted chart token"),
            )
            .in_field("ink")
            .at_row(idx));
        }
    }

    if raw.ink.len() > MAX_COLOUR_BUCKETS {
        return Err(ViewRefusal::new(
            RefusalKind::LimitExceeded,
            format!("{} colour buckets exceeds limit {MAX_COLOUR_BUCKETS}", raw.ink.len()),
        )
        .in_field("ink")
        .over_limit("colour_buckets", raw.ink.len() as u64, MAX_COLOUR_BUCKETS as u64));
    }
    if !raw.selectors.value.is_empty() {
        let required_inks = raw.cuts.len() + 1;
        if required_inks > MAX_COLOUR_BUCKETS {
            return Err(ViewRefusal::new(
                RefusalKind::LimitExceeded,
                format!("cuts define {required_inks} colour buckets, above {MAX_COLOUR_BUCKETS}"),
            )
            .in_field("cuts")
            .over_limit("colour_buckets", required_inks as u64, MAX_COLOUR_BUCKETS as u64));
        }
        if raw.ink.len() != required_inks {
            return Err(ViewRefusal::new(
                RefusalKind::ScaleLengthMismatch,
                format!(
                    "nonempty `value` requires exactly cuts.len() + 1 ({required_inks}) inks, got {}",
                    raw.ink.len()
                ),
            )
            .in_field("ink"));
        }
    } else if !raw.cuts.is_empty() {
        return Err(ViewRefusal::new(
            RefusalKind::ScaleLengthMismatch,
            "`cuts` must be empty when `value` selector is empty",
        )
        .in_field("cuts"));
    } else if raw.ink.len() > 1 {
        return Err(ViewRefusal::new(
            RefusalKind::ScaleLengthMismatch,
            "`ink` may have at most 1 token when `value` selector is empty",
        )
        .in_field("ink"));
    }

    if raw.radii.len() > MAX_RADII_THRESHOLDS {
        return Err(ViewRefusal::new(
            RefusalKind::LimitExceeded,
            format!("{} size thresholds exceeds limit {MAX_RADII_THRESHOLDS}", raw.radii.len()),
        )
        .in_field("radii")
        .over_limit("radii_thresholds", raw.radii.len() as u64, MAX_RADII_THRESHOLDS as u64));
    }
    if raw.selectors.size.is_empty() && !raw.radii.is_empty() {
        return Err(ViewRefusal::new(
            RefusalKind::ScaleLengthMismatch,
            "`radii` must be empty when `size` selector is empty",
        )
        .in_field("radii"));
    }

    // 2. Layout and kind selector rules.
    match raw.layout {
        ViewLayout::Xy => {
            if raw.selectors.x.is_empty() {
                return Err(
                    ViewRefusal::new(RefusalKind::InvalidSelector, "`xy` layout requires nonempty `x`").in_field("x")
                );
            }
            if raw.selectors.y.is_empty() {
                return Err(
                    ViewRefusal::new(RefusalKind::InvalidSelector, "`xy` layout requires nonempty `y`").in_field("y")
                );
            }
        }
        ViewLayout::Caps => {
            if raw.kind != ObjectKind::Cap {
                return Err(ViewRefusal::new(RefusalKind::InvalidSelector, "`caps` layout requires `kind = \"cap\"`")
                    .in_field("kind"));
            }
            if raw.selectors.link.is_empty() {
                return Err(ViewRefusal::new(RefusalKind::InvalidSelector, "`caps` layout requires nonempty `link`")
                    .in_field("link"));
            }
            if !raw.selectors.x.is_empty() {
                return Err(ViewRefusal::new(
                    RefusalKind::InvalidSelector,
                    "`caps` layout positions cells from CapLayout; `x` must be empty",
                )
                .in_field("x"));
            }
            if !raw.selectors.y.is_empty() {
                return Err(ViewRefusal::new(
                    RefusalKind::InvalidSelector,
                    "`caps` layout positions cells from CapLayout; `y` must be empty",
                )
                .in_field("y"));
            }
        }
        ViewLayout::Table => {}
    }

    match raw.kind {
        ObjectKind::Piece | ObjectKind::Cap => {
            if raw.selectors.link.is_empty() {
                return Err(ViewRefusal::new(
                    RefusalKind::InvalidSelector,
                    format!("kind `{}` requires a nonempty `link` selector", raw.kind.as_str()),
                )
                .in_field("link"));
            }
        }
        ObjectKind::None => {
            if !raw.selectors.link.is_empty() {
                return Err(ViewRefusal::new(
                    RefusalKind::InvalidSelector,
                    "`kind = \"none\"` requires an empty `link` selector",
                )
                .in_field("link"));
            }
        }
        ObjectKind::Step => {}
    }

    // 3. Edge bounds against row count.
    let n_rows = raw.rows.len();
    for (idx, &[a, b]) in raw.edges.iter().enumerate() {
        if a >= n_rows || b >= n_rows {
            return Err(ViewRefusal::new(
                RefusalKind::InvalidEdge,
                format!("edge [{a}, {b}] references row outside 0..{n_rows}"),
            )
            .in_field("edges")
            .at_row(idx));
        }
    }

    // 4. Row schema homogeneity.
    let mut schema = BTreeMap::new();
    if let Some(first) = raw.rows.first() {
        for (name, cell) in first {
            schema.insert(name.clone(), cell.kind());
        }
        for (row_idx, row) in raw.rows.iter().enumerate().skip(1) {
            if row.len() != schema.len() {
                return Err(ViewRefusal::new(
                    RefusalKind::SchemaMismatch,
                    format!("row has {} fields, expected {}", row.len(), schema.len()),
                )
                .in_field("rows")
                .at_row(row_idx));
            }
            for (name, expected_kind) in &schema {
                let Some(cell) = row.get(name) else {
                    return Err(ViewRefusal::new(
                        RefusalKind::SchemaMismatch,
                        format!("row is missing column `{name}`"),
                    )
                    .in_field(name)
                    .at_row(row_idx));
                };
                if cell.kind() != *expected_kind {
                    return Err(ViewRefusal::new(
                        RefusalKind::SchemaMismatch,
                        format!("column `{name}` changed value kind from {:?} to {:?}", expected_kind, cell.kind()),
                    )
                    .in_field(name)
                    .at_row(row_idx));
                }
            }
        }
    }

    // 5. Selector existence and column types when rows are present.
    if !raw.rows.is_empty() {
        let check_exists = |sel: &str, selector_field: &str| -> Result<Option<ColumnKind>, ViewRefusal> {
            if sel.is_empty() {
                return Ok(None);
            }
            let Some(&col_kind) = schema.get(sel) else {
                return Err(ViewRefusal::new(
                    RefusalKind::UnknownColumn,
                    format!("selector `{selector_field}` names unknown column `{sel}`"),
                )
                .in_field(selector_field));
            };
            Ok(Some(col_kind))
        };

        for (sel, name) in [
            (&raw.selectors.x, "x"),
            (&raw.selectors.y, "y"),
            (&raw.selectors.value, "value"),
            (&raw.selectors.size, "size"),
        ] {
            if let Some(ColumnKind::Text) = check_exists(sel, name)? {
                return Err(ViewRefusal::new(
                    RefusalKind::InvalidType,
                    format!("numeric selector `{name}` cannot reference Text column `{sel}`"),
                )
                .in_field(name));
            }
        }
        let _ = check_exists(&raw.selectors.label, "label")?;
        if let Some(ColumnKind::Text) = check_exists(&raw.selectors.link, "link")? {
            return Err(ViewRefusal::new(
                RefusalKind::InvalidLink,
                format!("`link` column `{}` must hold Nat or optional Nat, not Text", raw.selectors.link),
            )
            .in_field("link"));
        }
        if let Some(col_kind) = check_exists(&raw.selectors.status, "status")? {
            if col_kind != ColumnKind::Text {
                return Err(ViewRefusal::new(
                    RefusalKind::InvalidStatus,
                    format!("`status` column `{}` must be Text", raw.selectors.status),
                )
                .in_field("status"));
            }
        }
    }

    // 6. Per-row status, missing-measurement rule, label limits, and link resolution against subject bounds.
    let mut label_count = 0usize;
    let mut label_bytes = 0usize;
    let mut seen_caps: BTreeSet<u32> = BTreeSet::new();

    for (row_idx, row) in raw.rows.iter().enumerate() {
        // Status & missing-measurement requirement.
        if !raw.selectors.status.is_empty() {
            let CellValue::Text(status_text) = &row[&raw.selectors.status] else {
                unreachable!("validated Text status column")
            };
            let status = parse_status(status_text).ok_or_else(|| {
                ViewRefusal::new(
                    RefusalKind::InvalidStatus,
                    format!("unknown status `{status_text}`; expected admissible, blocked, uncertain or incomplete"),
                )
                .in_field(&raw.selectors.status)
                .at_row(row_idx)
            })?;
            if status.requires_missing_measurements() {
                for (sel, role) in [(&raw.selectors.value, "value"), (&raw.selectors.size, "size")] {
                    if !sel.is_empty() && row[sel].exact_number().is_some() {
                        return Err(ViewRefusal::new(
                            RefusalKind::StatusValueConflict,
                            format!(
                                "status `{}` requires missing `{role}` measurement (empty list `[]`)",
                                status.as_str()
                            ),
                        )
                        .in_field(sel)
                        .at_row(row_idx));
                    }
                }
            }
        }

        // Labels.
        if !raw.selectors.label.is_empty() {
            if let Some(text) = row[&raw.selectors.label].inspection_text() {
                if !text.is_empty() {
                    if text.len() > MAX_LABEL_BYTES {
                        return Err(ViewRefusal::new(
                            RefusalKind::LimitExceeded,
                            format!("label is {} UTF-8 bytes, above {MAX_LABEL_BYTES}", text.len()),
                        )
                        .in_field(&raw.selectors.label)
                        .at_row(row_idx)
                        .over_limit("label_bytes", text.len() as u64, MAX_LABEL_BYTES as u64));
                    }
                    check_plain_text(&text, &raw.selectors.label, Some(row_idx), MAX_LABEL_BYTES)?;
                    label_count += 1;
                    if label_count > MAX_LABELS {
                        return Err(ViewRefusal::new(
                            RefusalKind::LimitExceeded,
                            format!("{label_count} labels exceeds limit {MAX_LABELS}"),
                        )
                        .in_field(&raw.selectors.label)
                        .at_row(row_idx)
                        .over_limit("labels", label_count as u64, MAX_LABELS as u64));
                    }
                    label_bytes += text.len();
                    if label_bytes > MAX_TOTAL_LABEL_BYTES {
                        return Err(ViewRefusal::new(
                            RefusalKind::LimitExceeded,
                            format!("total label bytes {label_bytes} exceeds limit {MAX_TOTAL_LABEL_BYTES}"),
                        )
                        .in_field(&raw.selectors.label)
                        .at_row(row_idx)
                        .over_limit(
                            "total_label_bytes",
                            label_bytes as u64,
                            MAX_TOTAL_LABEL_BYTES as u64,
                        ));
                    }
                }
            }
        }

        // Links against bound subject.
        if !raw.selectors.link.is_empty() {
            let link_cell = &row[&raw.selectors.link];
            match link_cell.exact_number() {
                None => {
                    if raw.layout == ViewLayout::Caps {
                        return Err(ViewRefusal::new(
                            RefusalKind::InvalidLink,
                            "`caps` layout requires a cap ID on every row",
                        )
                        .in_field(&raw.selectors.link)
                        .at_row(row_idx));
                    }
                }
                Some(num) => {
                    let id = num.as_nat_u64().ok_or_else(|| {
                        ViewRefusal::new(RefusalKind::InvalidLink, "link value must be a non-negative integer (Nat)")
                            .in_field(&raw.selectors.link)
                            .at_row(row_idx)
                    })?;
                    match raw.kind {
                        ObjectKind::Cap => {
                            if id >= u64::from(bounds.caps) {
                                return Err(ViewRefusal::new(
                                    RefusalKind::InvalidLink,
                                    format!("cap ID {id} is out of range 0..{}", bounds.caps),
                                )
                                .in_field(&raw.selectors.link)
                                .at_row(row_idx));
                            }
                            if raw.layout == ViewLayout::Caps && !seen_caps.insert(id as u32) {
                                return Err(ViewRefusal::new(
                                    RefusalKind::InvalidLink,
                                    format!("duplicate cap ID {id} on the 20x30 cap sheet"),
                                )
                                .in_field(&raw.selectors.link)
                                .at_row(row_idx));
                            }
                        }
                        ObjectKind::Piece => {
                            if id >= u64::from(bounds.pieces) {
                                return Err(ViewRefusal::new(
                                    RefusalKind::InvalidLink,
                                    format!("piece ID {id} is out of range 0..{}", bounds.pieces),
                                )
                                .in_field(&raw.selectors.link)
                                .at_row(row_idx));
                            }
                        }
                        ObjectKind::Step | ObjectKind::None => {}
                    }
                }
            }
        }
    }

    Ok(ValidatedRecord { raw, schema, label_count, label_bytes, bounds: *bounds })
}

fn parse_status(text: &str) -> Option<RowStatus> {
    match text {
        "admissible" => Some(RowStatus::Admissible),
        "blocked" => Some(RowStatus::Blocked),
        "uncertain" => Some(RowStatus::Uncertain),
        "incomplete" => Some(RowStatus::Incomplete),
        _ => None,
    }
}

/// Resolves validated record columns into typed per-row inputs for layout and publication.
pub fn resolve_columns(validated: &ValidatedRecord) -> Result<ResolvedColumns, ViewRefusal> {
    let raw = &validated.raw;
    let sel = &raw.selectors;
    let mut rows = Vec::with_capacity(raw.rows.len());

    for (index, row) in raw.rows.iter().enumerate() {
        let exact_opt = |name: &str| -> Option<ExactNumber> {
            if name.is_empty() {
                None
            } else {
                row.get(name).and_then(CellValue::exact_number).cloned()
            }
        };
        let label = if sel.label.is_empty() {
            None
        } else {
            row.get(&sel.label).and_then(CellValue::inspection_text).filter(|s| !s.is_empty())
        };
        let status = if sel.status.is_empty() {
            None
        } else {
            match row.get(&sel.status) {
                Some(CellValue::Text(s)) => parse_status(s),
                _ => None,
            }
        };
        let link = if sel.link.is_empty() {
            None
        } else {
            match row.get(&sel.link).and_then(CellValue::exact_number) {
                None => None,
                Some(n) => {
                    let id = n.as_nat_u64().ok_or_else(|| {
                        ViewRefusal::new(RefusalKind::InvalidLink, "link must be Nat").in_field(&sel.link).at_row(index)
                    })?;
                    match raw.kind {
                        ObjectKind::Cap => Some(ResolvedLink::Cap(id as u32)),
                        ObjectKind::Piece => Some(ResolvedLink::Piece(id as u32)),
                        ObjectKind::Step => Some(ResolvedLink::Step(id)),
                        ObjectKind::None => None,
                    }
                }
            }
        };
        let fields = raw.column_order.iter().filter_map(|col| row.get(col).map(|v| (col.clone(), v.clone()))).collect();
        rows.push(ResolvedRow {
            index,
            x: exact_opt(&sel.x),
            y: exact_opt(&sel.y),
            value: exact_opt(&sel.value),
            size: exact_opt(&sel.size),
            label,
            link,
            status,
            fields,
        });
    }

    Ok(ResolvedColumns {
        layout: raw.layout,
        kind: raw.kind,
        selectors: raw.selectors.clone(),
        column_order: raw.column_order.clone(),
        rows,
        edges: raw.edges.clone(),
        cuts: raw.cuts.clone(),
        ink: raw.ink.clone(),
        radii: raw.radii.clone(),
        canonical_bytes: raw.canonical_bytes.clone(),
        record_digest: raw.record_digest.clone(),
        bounds: validated.bounds,
    })
}
