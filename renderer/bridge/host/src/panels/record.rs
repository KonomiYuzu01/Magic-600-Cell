//! The closed record of a script-drawn view (V1-03): bounded pre-allocation decoding from runtime `c600_run::value::Value`
//! or canonical `c600-json-1` bytes (decoded by schema position), validation against exact schema, host `TokenTable`,
//! status, link and resource limits, and column resolution.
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
use c600_display::validate::TokenTable;
use c600_kernel::json::Value as JsonValue;
use c600_run::interp::Sink;
use c600_run::transfer::{canonical_quad, canonical_ratio, check_sink, MAX_FRAME};
use c600_run::value::{compare, parse_integer, parse_ratio, q5_of, Ratio, Value};

use crate::results::Refusal;

/// Host-local refusal code for view records, layouts, publications and picks (not in chapter 13's catalogue).
pub const REFUSED: &str = "m6h:view.refused";

/// Only view record schema version 1 is admitted.
pub const RECORD_VERSION: u64 = 1;

/// Maximum rows per published view record (V1-03 candidate ceiling; covers 600 caps and dense scatter plots while
/// keeping validation, layout and source-map expansion bounded). Also bounds labels (at most one label per row).
pub const MAX_ROWS: usize = 4_096;

/// Maximum edges per published view record (V1-03 candidate ceiling).
pub const MAX_EDGES: usize = 8_192;

/// Maximum fields per flat row record (V1-03; bounds row width and inspection table density).
pub const MAX_ROW_FIELDS: usize = 12;

/// Maximum UTF-8 byte length of a single label or field name (V1-03).
pub const MAX_LABEL_BYTES: usize = 64;

/// Maximum cumulative UTF-8 bytes across all labels in one publication (V1-03; 128 KiB).
pub const MAX_TOTAL_LABEL_BYTES: usize = 128 * 1024;

/// Maximum UTF-8 byte length of any bounded `Text` cell in a row.
pub const MAX_TEXT_BYTES: usize = 256;

/// Maximum colour buckets in `ink` (V1-03; up to 7 thresholds in `cuts` mapping into 8 discrete design tokens).
pub const MAX_COLOUR_BUCKETS: usize = 8;

/// Maximum size thresholds in `radii` (V1-03; 0..=3 thresholds mapping into 1..=4 chart-dot radius units).
pub const MAX_RADII_THRESHOLDS: usize = 3;

/// Maximum decimal digits per exact numeric component (`Int`, `Rat` num/den, `Q5` a/b/d) (V1-03).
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

/// The exact closed set of 15 fields required on every V1-03 view record, in canonical Unicode scalar order.
pub const RECORD_FIELDS: [&str; 15] = [
    "cuts", "edges", "ink", "kind", "label", "layout", "link", "radii", "rows", "size", "status", "v", "value", "x",
    "y",
];

/// Approved Look Lab chart ink tokens from `tools/looklab/data/design/system.json` for building a host [`TokenTable`].
///
/// Host-reserved state, severity, commit and evidence tokens (`state.*`, `severity.*`, `commit.*`, `rail.status.*`,
/// `numeral.undefined`) are intentionally excluded and rejected even if added to a token table.
pub const LOOKLAB_CHART_TOKENS: [&str; 22] = [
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

/// Host-reserved token prefixes that a script chart may never use even if present in a host token table.
const FORBIDDEN_HOST_TOKEN_PREFIXES: [&str; 4] = ["state.", "severity.", "commit.", "rail.status."];
const FORBIDDEN_HOST_TOKENS: [&str; 1] = ["numeral.undefined"];

/// Command-namespace prefixes rejected in script text so script data never masquerades as executable commands.
const FORBIDDEN_COMMAND_PREFIXES: [&str; 8] =
    ["operation.", "session.", "jumble.", "twist.", "protection.", "workspace.", "file.", "tool."];

/// Host evidence words (EVD.32) and evidence prefixes rejected in script labels/text.
const FORBIDDEN_EVIDENCE_LABELS: [&str; 8] =
    ["proved", "finite instance", "certified", "verified", "evd:", "evidence:", "claim:", "theorem:"];

/// BBCode / markup tags rejected in script text alongside `<` and `>`.
const FORBIDDEN_MARKUP_TAGS: [&str; 12] =
    ["[b]", "[/b]", "[i]", "[/i]", "[u]", "[/u]", "[url", "[color", "[img", "[code", "[font", "[size"];

/// Computes the canonical digest of a host [`TokenTable`] matching `c600_display::produce::token_table`.
pub fn token_table_digest(names: &BTreeSet<String>) -> String {
    let mut text = String::new();
    for name in names {
        text.push_str(name);
        text.push('\n');
    }
    sha256_hex(text.as_bytes())
}

/// Builds a host [`TokenTable`] from `names` with its canonical digest.
pub fn make_token_table<I, S>(names: I) -> TokenTable
where
    I: IntoIterator<Item = S>,
    S: Into<String>,
{
    let set: BTreeSet<String> = names.into_iter().map(Into::into).collect();
    let digest = token_table_digest(&set);
    TokenTable { digest, names: set }
}

/// Returns the approved host chart [`TokenTable`] combining the Look Lab chart tokens (and standard display fixture
/// tokens so `Context::tokens` can serve both chart views and retained/overlay fixtures).
pub fn chart_token_table() -> TokenTable {
    make_token_table(
        LOOKLAB_CHART_TOKENS
            .into_iter()
            .chain(["sticker", "highlight", "dim", "missing", "relation"]),
    )
}

fn is_forbidden_host_token(token: &str) -> bool {
    FORBIDDEN_HOST_TOKEN_PREFIXES.iter().any(|p| token.starts_with(p))
        || FORBIDDEN_HOST_TOKENS.contains(&token)
}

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
    InvalidClipRect,
    InvalidSource,
    InvalidDependency,
    LayoutRecordMismatch,
    UnsupportedClippedGeometry,
    InvalidPublication,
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

    pub fn from_ratio(num: &str, den: &str, field: &str) -> Result<ExactNumber, ViewRefusal> {
        let (n, d) = parse_ratio(num, den).ok_or_else(|| {
            ViewRefusal::new(RefusalKind::NoncanonicalInput, "invalid rational components").in_field(field)
        })?;
        ExactNumber::from_value(&Value::Rat(Arc::new(Ratio::new(n, d))), field, None)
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
        let _ = write_exact_bounded(&self.value, &mut buf, usize::MAX);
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

/// Helper to construct a closed 15-field V1-03 view record `c600_run::value::Value` (single builder shared across
/// producers and tests).
#[allow(clippy::too_many_arguments)]
pub fn record_value(
    v: Value,
    layout: &str,
    kind: &str,
    x: &str,
    y: &str,
    value: &str,
    size: &str,
    label: &str,
    link: &str,
    status: &str,
    cuts: Vec<Value>,
    ink: Vec<&str>,
    radii: Vec<Value>,
    rows: Vec<Value>,
    edges: Vec<Value>,
) -> Value {
    Value::record(vec![
        ("cuts", Value::list(cuts)),
        ("edges", Value::list(edges)),
        ("ink", Value::list(ink.into_iter().map(Value::text).collect())),
        ("kind", Value::text(kind)),
        ("label", Value::text(label)),
        ("layout", Value::text(layout)),
        ("link", Value::text(link)),
        ("radii", Value::list(radii)),
        ("rows", Value::list(rows)),
        ("size", Value::text(size)),
        ("status", Value::text(status)),
        ("v", v),
        ("value", Value::text(value)),
        ("x", Value::text(x)),
        ("y", Value::text(y)),
    ])
}

/// Decoded but not yet cross-validated record produced by [`decode`], [`decode_sink`] or [`decode_canonical`].
/// Fields are sealed so invariants established during decoding cannot be mutated before validation.
#[derive(Clone, Debug)]
pub struct RawViewRecord {
    pub(crate) version: u64,
    pub(crate) layout: ViewLayout,
    pub(crate) kind: ObjectKind,
    pub(crate) selectors: Selectors,
    pub(crate) cuts: Vec<ExactNumber>,
    pub(crate) ink: Vec<String>,
    pub(crate) radii: Vec<ExactNumber>,
    pub(crate) column_order: Vec<String>,
    pub(crate) rows: Vec<BTreeMap<String, CellValue>>,
    pub(crate) edges: Vec<[usize; 2]>,
    pub(crate) canonical_bytes: Vec<u8>,
    pub(crate) record_digest: String,
}

impl RawViewRecord {
    pub fn version(&self) -> u64 {
        self.version
    }
    pub fn layout(&self) -> ViewLayout {
        self.layout
    }
    pub fn kind(&self) -> ObjectKind {
        self.kind
    }
    pub fn selectors(&self) -> &Selectors {
        &self.selectors
    }
    pub fn cuts(&self) -> &[ExactNumber] {
        &self.cuts
    }
    pub fn ink(&self) -> &[String] {
        &self.ink
    }
    pub fn radii(&self) -> &[ExactNumber] {
        &self.radii
    }
    pub fn column_order(&self) -> &[String] {
        &self.column_order
    }
    pub fn rows(&self) -> &[BTreeMap<String, CellValue>] {
        &self.rows
    }
    pub fn edges(&self) -> &[[usize; 2]] {
        &self.edges
    }
    pub fn canonical_bytes(&self) -> &[u8] {
        &self.canonical_bytes
    }
    pub fn record_digest(&self) -> &str {
        &self.record_digest
    }
}

/// Validated view record produced by [`validate`]. Sealed against post-validation mutation.
#[derive(Clone, Debug)]
pub struct ValidatedRecord {
    pub(crate) raw: RawViewRecord,
    pub(crate) schema: BTreeMap<String, ColumnKind>,
    pub(crate) label_count: usize,
    pub(crate) label_bytes: usize,
    pub(crate) bounds: SubjectBounds,
    pub(crate) token_table_digest: String,
}

impl ValidatedRecord {
    pub fn raw(&self) -> &RawViewRecord {
        &self.raw
    }
    pub fn schema(&self) -> &BTreeMap<String, ColumnKind> {
        &self.schema
    }
    pub fn label_count(&self) -> usize {
        self.label_count
    }
    pub fn label_bytes(&self) -> usize {
        self.label_bytes
    }
    pub fn bounds(&self) -> SubjectBounds {
        self.bounds
    }
    pub fn token_table_digest(&self) -> &str {
        &self.token_table_digest
    }
    pub fn record_digest(&self) -> &str {
        &self.raw.record_digest
    }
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
    pub(crate) index: usize,
    pub(crate) x: Option<ExactNumber>,
    pub(crate) y: Option<ExactNumber>,
    pub(crate) value: Option<ExactNumber>,
    pub(crate) size: Option<ExactNumber>,
    pub(crate) label: Option<String>,
    pub(crate) link: Option<ResolvedLink>,
    pub(crate) status: Option<RowStatus>,
    /// All permitted row fields in supplied column order for exact inspection and table display.
    pub(crate) fields: Vec<(String, CellValue)>,
}

impl ResolvedRow {
    pub fn index(&self) -> usize {
        self.index
    }
    pub fn x(&self) -> Option<&ExactNumber> {
        self.x.as_ref()
    }
    pub fn y(&self) -> Option<&ExactNumber> {
        self.y.as_ref()
    }
    pub fn value(&self) -> Option<&ExactNumber> {
        self.value.as_ref()
    }
    pub fn size(&self) -> Option<&ExactNumber> {
        self.size.as_ref()
    }
    pub fn label(&self) -> Option<&str> {
        self.label.as_deref()
    }
    pub fn link(&self) -> Option<ResolvedLink> {
        self.link
    }
    pub fn status(&self) -> Option<RowStatus> {
        self.status
    }
    pub fn fields(&self) -> &[(String, CellValue)] {
        &self.fields
    }
}

/// Resolved columns ready for layout ([`crate::panels::layout`]) and publication ([`crate::panels::publication`]).
/// Sealed so indices, scales, links and canonical bytes cannot be desynchronized after validation.
#[derive(Clone, Debug)]
pub struct ResolvedColumns {
    pub(crate) layout: ViewLayout,
    pub(crate) kind: ObjectKind,
    pub(crate) selectors: Selectors,
    pub(crate) column_order: Vec<String>,
    pub(crate) rows: Vec<ResolvedRow>,
    pub(crate) edges: Vec<[usize; 2]>,
    pub(crate) cuts: Vec<ExactNumber>,
    pub(crate) ink: Vec<String>,
    pub(crate) radii: Vec<ExactNumber>,
    pub(crate) canonical_bytes: Vec<u8>,
    pub(crate) record_digest: String,
    pub(crate) bounds: SubjectBounds,
    pub(crate) token_table_digest: String,
}

impl ResolvedColumns {
    pub fn layout(&self) -> ViewLayout {
        self.layout
    }
    pub fn kind(&self) -> ObjectKind {
        self.kind
    }
    pub fn selectors(&self) -> &Selectors {
        &self.selectors
    }
    pub fn column_order(&self) -> &[String] {
        &self.column_order
    }
    pub fn rows(&self) -> &[ResolvedRow] {
        &self.rows
    }
    pub fn edges(&self) -> &[[usize; 2]] {
        &self.edges
    }
    pub fn cuts(&self) -> &[ExactNumber] {
        &self.cuts
    }
    pub fn ink(&self) -> &[String] {
        &self.ink
    }
    pub fn radii(&self) -> &[ExactNumber] {
        &self.radii
    }
    pub fn canonical_bytes(&self) -> &[u8] {
        &self.canonical_bytes
    }
    pub fn record_digest(&self) -> &str {
        &self.record_digest
    }
    pub fn bounds(&self) -> SubjectBounds {
        self.bounds
    }
    pub fn token_table_digest(&self) -> &str {
        &self.token_table_digest
    }
}

// ----- validation primitives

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

fn check_digit_str(text: &str, field: &str, row: Option<usize>) -> Result<(), ViewRefusal> {
    let digits = text.strip_prefix('-').unwrap_or(text).len();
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

fn decode_selector_str(s: &str, field: &str) -> Result<String, ViewRefusal> {
    if s.is_empty() {
        return Ok(String::new());
    }
    check_field_identifier(s, field, None)?;
    Ok(s.to_owned())
}

fn decode_selector(value: &Value, field: &str) -> Result<String, ViewRefusal> {
    let Value::Text(text) = value else {
        return Err(ViewRefusal::new(RefusalKind::InvalidType, "selector must be Text").in_field(field));
    };
    decode_selector_str(text.as_str(), field)
}

fn decode_layout_str(s: &str) -> Result<ViewLayout, ViewRefusal> {
    match s {
        "xy" => Ok(ViewLayout::Xy),
        "caps" => Ok(ViewLayout::Caps),
        "table" => Ok(ViewLayout::Table),
        other => Err(ViewRefusal::new(
            RefusalKind::UnknownLayout,
            format!("unknown layout `{other}`; expected xy, caps or table"),
        )
        .in_field("layout")),
    }
}

fn decode_kind_str(s: &str) -> Result<ObjectKind, ViewRefusal> {
    match s {
        "piece" => Ok(ObjectKind::Piece),
        "cap" => Ok(ObjectKind::Cap),
        "step" => Ok(ObjectKind::Step),
        "none" => Ok(ObjectKind::None),
        other => Err(ViewRefusal::new(
            RefusalKind::UnknownKind,
            format!("unknown object kind `{other}`; expected piece, cap, step or none"),
        )
        .in_field("kind")),
    }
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
                Value::Closure(_) | Value::Fn(_) => Err(ViewRefusal::new(
                    RefusalKind::NoncanonicalInput,
                    "executable values have no canonical view form",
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
        Value::Closure(_) | Value::Fn(_) => Err(ViewRefusal::new(
            RefusalKind::NoncanonicalInput,
            "executable values have no canonical c600-json-1 form",
        )
        .in_field(field)
        .at_row(row)),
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

// ----- bounded canonical c600-json-1 encoder (never allocates past MAX_CANONICAL_OUTPUT_BYTES)

fn push_bytes_bounded(out: &mut Vec<u8>, bytes: &[u8], limit: usize) -> Result<(), ViewRefusal> {
    let next = out.len().checked_add(bytes.len()).ok_or_else(|| {
        ViewRefusal::new(RefusalKind::LimitExceeded, "canonical output byte length overflow")
            .in_field("record")
            .over_limit("canonical_output_bytes", u64::MAX, limit as u64)
    })?;
    if next > limit {
        return Err(ViewRefusal::new(
            RefusalKind::LimitExceeded,
            format!("canonical script output exceeds {limit} bytes"),
        )
        .in_field("record")
        .over_limit("canonical_output_bytes", next as u64, limit as u64));
    }
    out.extend_from_slice(bytes);
    Ok(())
}

fn push_byte_bounded(out: &mut Vec<u8>, b: u8, limit: usize) -> Result<(), ViewRefusal> {
    push_bytes_bounded(out, &[b], limit)
}

fn write_string_bounded(s: &str, out: &mut Vec<u8>, limit: usize) -> Result<(), ViewRefusal> {
    push_byte_bounded(out, b'"', limit)?;
    for c in s.chars() {
        match c {
            '"' => push_bytes_bounded(out, b"\\\"", limit)?,
            '\\' => push_bytes_bounded(out, b"\\\\", limit)?,
            '\u{8}' => push_bytes_bounded(out, b"\\b", limit)?,
            '\t' => push_bytes_bounded(out, b"\\t", limit)?,
            '\n' => push_bytes_bounded(out, b"\\n", limit)?,
            '\u{c}' => push_bytes_bounded(out, b"\\f", limit)?,
            '\r' => push_bytes_bounded(out, b"\\r", limit)?,
            c if (c as u32) < 0x20 => {
                let esc = format!("\\u{:04x}", c as u32);
                push_bytes_bounded(out, esc.as_bytes(), limit)?;
            }
            c => {
                let mut buf = [0u8; 4];
                push_bytes_bounded(out, c.encode_utf8(&mut buf).as_bytes(), limit)?;
            }
        }
    }
    push_byte_bounded(out, b'"', limit)
}

fn write_exact_bounded(value: &Value, out: &mut Vec<u8>, limit: usize) -> Result<(), ViewRefusal> {
    match value {
        Value::Int(n) => {
            push_bytes_bounded(out, b"{\"int\":", limit)?;
            write_string_bounded(&n.to_str_radix(10), out, limit)?;
            push_byte_bounded(out, b'}', limit)
        }
        Value::Rat(r) => {
            push_bytes_bounded(out, b"{\"rat\":[", limit)?;
            write_string_bounded(&r.num.to_str_radix(10), out, limit)?;
            push_byte_bounded(out, b',', limit)?;
            write_string_bounded(&r.den.to_str_radix(10), out, limit)?;
            push_bytes_bounded(out, b"]}", limit)
        }
        Value::Q5(q) => {
            push_bytes_bounded(out, b"{\"q5\":[", limit)?;
            write_string_bounded(&q.a.to_str_radix(10), out, limit)?;
            push_byte_bounded(out, b',', limit)?;
            write_string_bounded(&q.b.to_str_radix(10), out, limit)?;
            push_byte_bounded(out, b',', limit)?;
            write_string_bounded(&q.d.to_str_radix(10), out, limit)?;
            push_bytes_bounded(out, b"]}", limit)
        }
        _ => Err(ViewRefusal::new(RefusalKind::NoncanonicalInput, "non-exact numeric value")),
    }
}

fn write_cell_bounded(cell: &CellValue, out: &mut Vec<u8>, limit: usize) -> Result<(), ViewRefusal> {
    match cell {
        CellValue::Exact(n) => write_exact_bounded(n.as_value(), out, limit),
        CellValue::OptionalExact(None) => push_bytes_bounded(out, b"[]", limit),
        CellValue::OptionalExact(Some(n)) => {
            push_byte_bounded(out, b'[', limit)?;
            write_exact_bounded(n.as_value(), out, limit)?;
            push_byte_bounded(out, b']', limit)
        }
        CellValue::Text(s) => write_string_bounded(s, out, limit),
    }
}

#[allow(clippy::too_many_arguments)]
fn encode_raw_bounded(
    version: u64,
    layout: ViewLayout,
    kind: ObjectKind,
    selectors: &Selectors,
    cuts: &[ExactNumber],
    ink: &[String],
    radii: &[ExactNumber],
    rows: &[BTreeMap<String, CellValue>],
    edges: &[[usize; 2]],
    limit: usize,
) -> Result<Vec<u8>, ViewRefusal> {
    let mut out = Vec::new();
    push_bytes_bounded(&mut out, b"{\"cuts\":[", limit)?;
    for (i, c) in cuts.iter().enumerate() {
        if i > 0 {
            push_byte_bounded(&mut out, b',', limit)?;
        }
        write_exact_bounded(c.as_value(), &mut out, limit)?;
    }
    push_bytes_bounded(&mut out, b"],\"edges\":[", limit)?;
    for (i, &[a, b]) in edges.iter().enumerate() {
        if i > 0 {
            push_byte_bounded(&mut out, b',', limit)?;
        }
        let seg = format!("[{{\"int\":\"{a}\"}},{{\"int\":\"{b}\"}}]");
        push_bytes_bounded(&mut out, seg.as_bytes(), limit)?;
    }
    push_bytes_bounded(&mut out, b"],\"ink\":[", limit)?;
    for (i, tok) in ink.iter().enumerate() {
        if i > 0 {
            push_byte_bounded(&mut out, b',', limit)?;
        }
        write_string_bounded(tok, &mut out, limit)?;
    }
    push_bytes_bounded(&mut out, b"],\"kind\":", limit)?;
    write_string_bounded(kind.as_str(), &mut out, limit)?;
    push_bytes_bounded(&mut out, b",\"label\":", limit)?;
    write_string_bounded(&selectors.label, &mut out, limit)?;
    push_bytes_bounded(&mut out, b",\"layout\":", limit)?;
    write_string_bounded(layout.as_str(), &mut out, limit)?;
    push_bytes_bounded(&mut out, b",\"link\":", limit)?;
    write_string_bounded(&selectors.link, &mut out, limit)?;
    push_bytes_bounded(&mut out, b",\"radii\":[", limit)?;
    for (i, r) in radii.iter().enumerate() {
        if i > 0 {
            push_byte_bounded(&mut out, b',', limit)?;
        }
        write_exact_bounded(r.as_value(), &mut out, limit)?;
    }
    push_bytes_bounded(&mut out, b"],\"rows\":[", limit)?;
    for (i, row) in rows.iter().enumerate() {
        if i > 0 {
            push_byte_bounded(&mut out, b',', limit)?;
        }
        push_byte_bounded(&mut out, b'{', limit)?;
        for (j, (k, cell)) in row.iter().enumerate() {
            if j > 0 {
                push_byte_bounded(&mut out, b',', limit)?;
            }
            write_string_bounded(k, &mut out, limit)?;
            push_byte_bounded(&mut out, b':', limit)?;
            write_cell_bounded(cell, &mut out, limit)?;
        }
        push_byte_bounded(&mut out, b'}', limit)?;
    }
    push_bytes_bounded(&mut out, b"],\"size\":", limit)?;
    write_string_bounded(&selectors.size, &mut out, limit)?;
    push_bytes_bounded(&mut out, b",\"status\":", limit)?;
    write_string_bounded(&selectors.status, &mut out, limit)?;
    push_bytes_bounded(&mut out, format!(",\"v\":{{\"int\":\"{version}\"}},\"value\":").as_bytes(), limit)?;
    write_string_bounded(&selectors.value, &mut out, limit)?;
    push_bytes_bounded(&mut out, b",\"x\":", limit)?;
    write_string_bounded(&selectors.x, &mut out, limit)?;
    push_bytes_bounded(&mut out, b",\"y\":", limit)?;
    write_string_bounded(&selectors.y, &mut out, limit)?;
    push_bytes_bounded(&mut out, b"}\n", limit)?;
    Ok(out)
}

// ----- runtime Value decoder (bounds and shape checked BEFORE allocation and BEFORE canonical serialization)

/// Decodes a runtime `c600_run::value::Value` into a [`RawViewRecord`], checking shape, collection limits, exact
/// component bounds, transfer-frame bounds and the 2 MiB canonical output ceiling BEFORE allocating oversized buffers.
pub fn decode(value: &Value) -> Result<RawViewRecord, ViewRefusal> {
    decode_runtime_value(value, None)
}

/// Decodes a runtime `c600_run::value::Value` paired with the runtime's already-bounded `Sink::View` canonical bytes,
/// verifying byte-for-byte agreement without allocating past `MAX_CANONICAL_OUTPUT_BYTES`.
pub fn decode_sink(value: &Value, sink_bytes: &[u8]) -> Result<RawViewRecord, ViewRefusal> {
    if sink_bytes.len() > MAX_CANONICAL_OUTPUT_BYTES {
        return Err(ViewRefusal::new(
            RefusalKind::LimitExceeded,
            format!("canonical script output is {} bytes, above {MAX_CANONICAL_OUTPUT_BYTES}", sink_bytes.len()),
        )
        .in_field("record")
        .over_limit("canonical_output_bytes", sink_bytes.len() as u64, MAX_CANONICAL_OUTPUT_BYTES as u64));
    }
    decode_runtime_value(value, Some(sink_bytes))
}

fn decode_runtime_value(value: &Value, expected_bytes: Option<&[u8]>) -> Result<RawViewRecord, ViewRefusal> {
    // 1. Check top-level record shape BEFORE any encoding or collection allocation.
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

    // 2. Decode scalar fields.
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
        Value::Text(s) => decode_layout_str(s.as_str())?,
        _ => return Err(ViewRefusal::new(RefusalKind::InvalidType, "`layout` must be Text").in_field("layout")),
    };
    let kind = match fields["kind"] {
        Value::Text(s) => decode_kind_str(s.as_str())?,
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

    // 3. Decode bounded collections (lengths checked BEFORE reserving any Vec).
    let cuts = decode_bounded_exact_list(fields["cuts"], "cuts", MAX_COLOUR_BUCKETS - 1, "colour_buckets", true)?;
    let radii = decode_bounded_exact_list(fields["radii"], "radii", MAX_RADII_THRESHOLDS, "radii_thresholds", false)?;
    let ink = decode_bounded_ink_list(fields["ink"])?;
    let edges = decode_edges(fields["edges"])?;
    let (column_order, rows) = decode_rows(fields["rows"])?;

    // 4. Bounded canonical encoding (stops immediately past MAX_CANONICAL_OUTPUT_BYTES).
    let canonical_bytes = encode_raw_bounded(
        version,
        layout,
        kind,
        &selectors,
        &cuts,
        &ink,
        &radii,
        &rows,
        &edges,
        MAX_CANONICAL_OUTPUT_BYTES,
    )?;

    if let Some(sink_bytes) = expected_bytes {
        if canonical_bytes.as_slice() != sink_bytes {
            return Err(ViewRefusal::new(
                RefusalKind::NoncanonicalInput,
                "sink bytes do not match canonical c600-json-1 form of the runtime value",
            ));
        }
    }

    // 5. Enforce runtime transfer-frame bound on the validated value + canonical bytes.
    let frame_size = check_sink(&Sink::View, value, &canonical_bytes).map_err(|code| {
        if code == c600_run::interp::code::HOST_EXHAUSTED {
            ViewRefusal::new(
                RefusalKind::LimitExceeded,
                format!("view sink frame exceeds transfer limit {MAX_TRANSFER_FRAME_BYTES}"),
            )
            .in_field("record")
            .over_limit("transfer_frame_bytes", canonical_bytes.len() as u64, MAX_TRANSFER_FRAME_BYTES as u64)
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

fn decode_bounded_exact_list(
    value: &Value,
    field: &str,
    max_len: usize,
    limit_name: &'static str,
    count_buckets: bool,
) -> Result<Vec<ExactNumber>, ViewRefusal> {
    let Value::List(list) = value else {
        return Err(ViewRefusal::new(RefusalKind::InvalidType, format!("`{field}` must be a List")).in_field(field));
    };
    let len = list.items().len();
    if len > max_len {
        let (actual, max) = if count_buckets {
            (len.saturating_add(1) as u64, (max_len + 1) as u64)
        } else {
            (len as u64, max_len as u64)
        };
        return Err(ViewRefusal::new(
            RefusalKind::LimitExceeded,
            format!("`{field}` has {len} items, above maximum {max_len}"),
        )
        .in_field(field)
        .over_limit(limit_name, actual, max));
    }
    let mut out = Vec::with_capacity(len);
    for (idx, item) in list.items().iter().enumerate() {
        out.push(ExactNumber::from_value(item, field, Some(idx))?);
    }
    Ok(out)
}

fn decode_bounded_ink_list(value: &Value) -> Result<Vec<String>, ViewRefusal> {
    let Value::List(list) = value else {
        return Err(ViewRefusal::new(RefusalKind::InvalidType, "`ink` must be a List").in_field("ink"));
    };
    let len = list.items().len();
    if len > MAX_COLOUR_BUCKETS {
        return Err(ViewRefusal::new(
            RefusalKind::LimitExceeded,
            format!("{len} colour buckets exceeds limit {MAX_COLOUR_BUCKETS}"),
        )
        .in_field("ink")
        .over_limit("colour_buckets", len as u64, MAX_COLOUR_BUCKETS as u64));
    }
    let mut out = Vec::with_capacity(len);
    for (idx, item) in list.items().iter().enumerate() {
        let Value::Text(text) = item else {
            return Err(ViewRefusal::new(RefusalKind::InvalidType, "`ink` items must be Text")
                .in_field("ink")
                .at_row(idx));
        };
        let s = text.as_str();
        if s.len() > MAX_TEXT_BYTES {
            return Err(ViewRefusal::new(
                RefusalKind::LimitExceeded,
                format!("token name is {} bytes, above {MAX_TEXT_BYTES}", s.len()),
            )
            .in_field("ink")
            .at_row(idx)
            .over_limit("text_bytes", s.len() as u64, MAX_TEXT_BYTES as u64));
        }
        if s.chars().any(char::is_control) {
            return Err(ViewRefusal::new(
                RefusalKind::InvalidControlChar,
                "control characters are refused in token names",
            )
            .in_field("ink")
            .at_row(idx));
        }
        out.push(s.to_owned());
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

// ----- schema-positional canonical c600-json-1 byte decoder (V1A-04 & V1A-11: zero generic JSON/Value trees!)

struct CanonReader<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> CanonReader<'a> {
    fn new(bytes: &'a [u8]) -> CanonReader<'a> {
        CanonReader { bytes, pos: 0 }
    }

    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }

    fn bump(&mut self) -> Result<u8, ViewRefusal> {
        let b = self.peek().ok_or_else(|| {
            ViewRefusal::new(RefusalKind::NoncanonicalInput, "unexpected end of canonical view bytes")
        })?;
        self.pos += 1;
        Ok(b)
    }

    fn expect_byte(&mut self, expected: u8) -> Result<(), ViewRefusal> {
        let got = self.bump()?;
        if got != expected {
            return Err(ViewRefusal::new(
                RefusalKind::NoncanonicalInput,
                format!("expected `{}` in canonical view bytes", expected as char),
            ));
        }
        Ok(())
    }

    fn read_string(&mut self, max_bytes: usize, field: &str, row: Option<usize>) -> Result<String, ViewRefusal> {
        let loc = |mut r: ViewRefusal| {
            r = r.in_field(field);
            if let Some(i) = row {
                r = r.at_row(i);
            }
            r
        };
        if self.peek() != Some(b'"') {
            return Err(loc(ViewRefusal::new(RefusalKind::InvalidType, "expected JSON string")));
        }
        self.pos += 1;
        let mut out = String::new();
        loop {
            let b = self.bump().map_err(loc)?;
            match b {
                b'"' => return Ok(out),
                b'\\' => {
                    let esc = self.bump().map_err(loc)?;
                    let ch = match esc {
                        b'"' => '"',
                        b'\\' => '\\',
                        b'/' => '/',
                        b'b' => '\u{8}',
                        b'f' => '\u{c}',
                        b'n' => '\n',
                        b'r' => '\r',
                        b't' => '\t',
                        b'u' => {
                            let code = self.read_hex4().map_err(loc)?;
                            if (0xD800..=0xDBFF).contains(&code) {
                                self.expect_byte(b'\\').map_err(loc)?;
                                self.expect_byte(b'u').map_err(loc)?;
                                let low = self.read_hex4().map_err(loc)?;
                                if !(0xDC00..=0xDFFF).contains(&low) {
                                    return Err(loc(ViewRefusal::new(
                                        RefusalKind::NoncanonicalInput,
                                        "invalid UTF-16 surrogate pair",
                                    )));
                                }
                                let cp = 0x10000 + (((u32::from(code) - 0xD800) << 10) | (u32::from(low) - 0xDC00));
                                char::from_u32(cp).ok_or_else(|| {
                                    loc(ViewRefusal::new(RefusalKind::NoncanonicalInput, "invalid Unicode scalar"))
                                })?
                            } else {
                                char::from_u32(u32::from(code)).ok_or_else(|| {
                                    loc(ViewRefusal::new(RefusalKind::NoncanonicalInput, "invalid Unicode escape"))
                                })?
                            }
                        }
                        _ => {
                            return Err(loc(ViewRefusal::new(
                                RefusalKind::NoncanonicalInput,
                                "invalid escape sequence in JSON string",
                            )))
                        }
                    };
                    if out.len() + ch.len_utf8() > max_bytes {
                        return Err(loc(ViewRefusal::new(
                            RefusalKind::LimitExceeded,
                            format!("string exceeds {max_bytes} UTF-8 bytes"),
                        )
                        .over_limit("text_bytes", (out.len() + ch.len_utf8()) as u64, max_bytes as u64)));
                    }
                    out.push(ch);
                }
                c if c < 0x20 => {
                    return Err(loc(ViewRefusal::new(
                        RefusalKind::InvalidControlChar,
                        "unescaped control character in JSON string",
                    )));
                }
                c if c < 0x80 => {
                    if out.len() + 1 > max_bytes {
                        return Err(loc(ViewRefusal::new(
                            RefusalKind::LimitExceeded,
                            format!("string exceeds {max_bytes} UTF-8 bytes"),
                        )
                        .over_limit("text_bytes", (out.len() + 1) as u64, max_bytes as u64)));
                    }
                    out.push(c as char);
                }
                _ => {
                    // Multi-byte UTF-8 sequence starting at self.pos - 1.
                    let start = self.pos - 1;
                    let width = if b & 0xE0 == 0xC0 {
                        2
                    } else if b & 0xF0 == 0xE0 {
                        3
                    } else if b & 0xF8 == 0xF0 {
                        4
                    } else {
                        return Err(loc(ViewRefusal::new(RefusalKind::NoncanonicalInput, "invalid UTF-8 lead byte")));
                    };
                    let end = start + width;
                    if end > self.bytes.len() {
                        return Err(loc(ViewRefusal::new(
                            RefusalKind::NoncanonicalInput,
                            "truncated UTF-8 sequence",
                        )));
                    }
                    let slice = std::str::from_utf8(&self.bytes[start..end]).map_err(|_| {
                        loc(ViewRefusal::new(RefusalKind::NoncanonicalInput, "invalid UTF-8 sequence"))
                    })?;
                    self.pos = end;
                    if out.len() + slice.len() > max_bytes {
                        return Err(loc(ViewRefusal::new(
                            RefusalKind::LimitExceeded,
                            format!("string exceeds {max_bytes} UTF-8 bytes"),
                        )
                        .over_limit("text_bytes", (out.len() + slice.len()) as u64, max_bytes as u64)));
                    }
                    out.push_str(slice);
                }
            }
        }
    }

    fn read_hex4(&mut self) -> Result<u16, ViewRefusal> {
        let mut v = 0u16;
        for _ in 0..4 {
            let b = self.bump()?;
            let d = match b {
                b'0'..=b'9' => u16::from(b - b'0'),
                b'a'..=b'f' => u16::from(b - b'a' + 10),
                b'A'..=b'F' => u16::from(b - b'A' + 10),
                _ => return Err(ViewRefusal::new(RefusalKind::NoncanonicalInput, "invalid hex digit in \\u escape")),
            };
            v = (v << 4) | d;
        }
        Ok(v)
    }

    /// Reads an exact-number wrapper object (`{"int":"..."}`, `{"rat":[...]}`, `{"q5":[...]}`) ONLY in a schema
    /// position where an exact number is expected.
    fn read_exact_number(&mut self, field: &str, row: Option<usize>) -> Result<ExactNumber, ViewRefusal> {
        let loc = |mut r: ViewRefusal| {
            r = r.in_field(field);
            if let Some(i) = row {
                r = r.at_row(i);
            }
            r
        };
        match self.peek() {
            Some(b'{') => self.pos += 1,
            Some(b't' | b'f' | b'n' | b'-' | b'0'..=b'9') => {
                return Err(loc(ViewRefusal::new(
                    RefusalKind::ForbiddenValue,
                    "bare JSON booleans, nulls or unboxed numbers are refused in V1-03 canonical records",
                )));
            }
            _ => {
                return Err(loc(ViewRefusal::new(
                    RefusalKind::InvalidType,
                    "expected canonical exact-number wrapper object",
                )));
            }
        }
        let tag = self.read_string(8, field, row)?;
        self.expect_byte(b':').map_err(loc)?;
        let value = match tag.as_str() {
            "int" => {
                let text = self.read_string(MAX_EXACT_DIGITS + 2, field, row)?;
                check_digit_str(&text, field, row)?;
                let n = parse_integer(&text).ok_or_else(|| {
                    loc(ViewRefusal::new(RefusalKind::NoncanonicalInput, format!("invalid exact int `{text}`")))
                })?;
                Value::int(n)
            }
            "rat" => {
                self.expect_byte(b'[').map_err(loc)?;
                let num = self.read_string(MAX_EXACT_DIGITS + 2, field, row)?;
                check_digit_str(&num, field, row)?;
                self.expect_byte(b',').map_err(loc)?;
                let den = self.read_string(MAX_EXACT_DIGITS + 2, field, row)?;
                check_digit_str(&den, field, row)?;
                self.expect_byte(b']').map_err(loc)?;
                let (n, d) = parse_ratio(&num, &den)
                    .ok_or_else(|| loc(ViewRefusal::new(RefusalKind::NoncanonicalInput, "invalid rational components")))?;
                Value::Rat(Arc::new(Ratio::new(n, d)))
            }
            "q5" => {
                self.expect_byte(b'[').map_err(loc)?;
                let sa = self.read_string(MAX_EXACT_DIGITS + 2, field, row)?;
                check_digit_str(&sa, field, row)?;
                self.expect_byte(b',').map_err(loc)?;
                let sb = self.read_string(MAX_EXACT_DIGITS + 2, field, row)?;
                check_digit_str(&sb, field, row)?;
                self.expect_byte(b',').map_err(loc)?;
                let sd = self.read_string(MAX_EXACT_DIGITS + 2, field, row)?;
                check_digit_str(&sd, field, row)?;
                self.expect_byte(b']').map_err(loc)?;
                let a = parse_integer(&sa)
                    .ok_or_else(|| loc(ViewRefusal::new(RefusalKind::NoncanonicalInput, "invalid q5 a component")))?;
                let b = parse_integer(&sb)
                    .ok_or_else(|| loc(ViewRefusal::new(RefusalKind::NoncanonicalInput, "invalid q5 b component")))?;
                let d = parse_integer(&sd)
                    .ok_or_else(|| loc(ViewRefusal::new(RefusalKind::NoncanonicalInput, "invalid q5 d component")))?;
                q5_of(&Value::int(a), &Value::int(b), &Value::int(d))
                    .ok_or_else(|| loc(ViewRefusal::new(RefusalKind::NoncanonicalInput, "zero q5 denominator")))?
            }
            "f64" => {
                return Err(loc(ViewRefusal::new(
                    RefusalKind::ForbiddenValue,
                    "approximate f64 values are refused in view records",
                )));
            }
            _ => {
                return Err(loc(ViewRefusal::new(
                    RefusalKind::ForbiddenValue,
                    "nested records or unknown wrapper objects are refused in exact-number position",
                )));
            }
        };
        if self.peek() != Some(b'}') {
            return Err(loc(ViewRefusal::new(
                RefusalKind::ForbiddenValue,
                "extra fields are refused in exact-number wrapper",
            )));
        }
        self.pos += 1;
        ExactNumber::from_value(&value, field, row)
    }

    fn read_bounded_exact_array(
        &mut self,
        field: &str,
        max_len: usize,
        limit_name: &'static str,
        count_buckets: bool,
    ) -> Result<Vec<ExactNumber>, ViewRefusal> {
        if self.peek() != Some(b'[') {
            return Err(ViewRefusal::new(RefusalKind::InvalidType, format!("`{field}` must be a List")).in_field(field));
        }
        self.pos += 1;
        let mut out = Vec::new();
        if self.peek() == Some(b']') {
            self.pos += 1;
            return Ok(out);
        }
        loop {
            let next_len = out.len() + 1;
            if next_len > max_len {
                let (actual, max) = if count_buckets {
                    ((next_len + 1) as u64, (max_len + 1) as u64)
                } else {
                    (next_len as u64, max_len as u64)
                };
                return Err(ViewRefusal::new(
                    RefusalKind::LimitExceeded,
                    format!("`{field}` exceeds limit {max_len}"),
                )
                .in_field(field)
                .over_limit(limit_name, actual, max));
            }
            out.push(self.read_exact_number(field, Some(out.len()))?);
            match self.bump()? {
                b',' => continue,
                b']' => return Ok(out),
                _ => {
                    return Err(ViewRefusal::new(
                        RefusalKind::NoncanonicalInput,
                        format!("malformed array in `{field}`"),
                    )
                    .in_field(field))
                }
            }
        }
    }

    fn read_edges(&mut self) -> Result<Vec<[usize; 2]>, ViewRefusal> {
        if self.peek() != Some(b'[') {
            return Err(ViewRefusal::new(RefusalKind::InvalidType, "`edges` must be a List").in_field("edges"));
        }
        self.pos += 1;
        let mut edges = Vec::new();
        if self.peek() == Some(b']') {
            self.pos += 1;
            return Ok(edges);
        }
        loop {
            let idx = edges.len();
            if idx + 1 > MAX_EDGES {
                return Err(ViewRefusal::new(
                    RefusalKind::LimitExceeded,
                    format!("edge count exceeds limit {MAX_EDGES}"),
                )
                .in_field("edges")
                .over_limit("edges", (idx + 1) as u64, MAX_EDGES as u64));
            }
            if self.peek() != Some(b'[') {
                return Err(ViewRefusal::new(RefusalKind::InvalidEdge, "each edge must be a two-element list")
                    .in_field("edges")
                    .at_row(idx));
            }
            self.pos += 1;
            let a = self.read_exact_number("edges", Some(idx))?;
            self.expect_byte(b',').map_err(|_| {
                ViewRefusal::new(RefusalKind::InvalidEdge, "each edge must have 2 indices")
                    .in_field("edges")
                    .at_row(idx)
            })?;
            let b = self.read_exact_number("edges", Some(idx))?;
            self.expect_byte(b']').map_err(|_| {
                ViewRefusal::new(RefusalKind::InvalidEdge, "each edge must have exactly 2 indices")
                    .in_field("edges")
                    .at_row(idx)
            })?;
            let to_idx = |n: ExactNumber| -> Result<usize, ViewRefusal> {
                let u = n.as_nat_u64().ok_or_else(|| {
                    ViewRefusal::new(RefusalKind::InvalidEdge, "edge index must be a non-negative integer")
                        .in_field("edges")
                        .at_row(idx)
                })?;
                usize::try_from(u).map_err(|_| {
                    ViewRefusal::new(RefusalKind::InvalidEdge, "edge index overflows host usize")
                        .in_field("edges")
                        .at_row(idx)
                })
            };
            edges.push([to_idx(a)?, to_idx(b)?]);
            match self.bump()? {
                b',' => continue,
                b']' => return Ok(edges),
                _ => {
                    return Err(ViewRefusal::new(RefusalKind::NoncanonicalInput, "malformed `edges` array")
                        .in_field("edges"))
                }
            }
        }
    }

    fn read_ink(&mut self) -> Result<Vec<String>, ViewRefusal> {
        if self.peek() != Some(b'[') {
            return Err(ViewRefusal::new(RefusalKind::InvalidType, "`ink` must be a List").in_field("ink"));
        }
        self.pos += 1;
        let mut ink = Vec::new();
        if self.peek() == Some(b']') {
            self.pos += 1;
            return Ok(ink);
        }
        loop {
            let idx = ink.len();
            if idx + 1 > MAX_COLOUR_BUCKETS {
                return Err(ViewRefusal::new(
                    RefusalKind::LimitExceeded,
                    format!("colour buckets exceed limit {MAX_COLOUR_BUCKETS}"),
                )
                .in_field("ink")
                .over_limit("colour_buckets", (idx + 1) as u64, MAX_COLOUR_BUCKETS as u64));
            }
            let tok = self.read_string(MAX_TEXT_BYTES, "ink", Some(idx))?;
            if tok.chars().any(char::is_control) {
                return Err(ViewRefusal::new(
                    RefusalKind::InvalidControlChar,
                    "control characters are refused in token names",
                )
                .in_field("ink")
                .at_row(idx));
            }
            ink.push(tok);
            match self.bump()? {
                b',' => continue,
                b']' => return Ok(ink),
                _ => {
                    return Err(ViewRefusal::new(RefusalKind::NoncanonicalInput, "malformed `ink` array")
                        .in_field("ink"))
                }
            }
        }
    }

    fn read_cell(&mut self, field: &str, row: usize) -> Result<CellValue, ViewRefusal> {
        match self.peek() {
            Some(b'"') => {
                let text = self.read_string(MAX_TEXT_BYTES, field, Some(row))?;
                check_plain_text(&text, field, Some(row), MAX_TEXT_BYTES)?;
                Ok(CellValue::Text(text))
            }
            Some(b'{') => Ok(CellValue::Exact(self.read_exact_number(field, Some(row))?)),
            Some(b'[') => {
                self.pos += 1;
                if self.peek() == Some(b']') {
                    self.pos += 1;
                    return Ok(CellValue::OptionalExact(None));
                }
                let n = self.read_exact_number(field, Some(row))?;
                if self.peek() != Some(b']') {
                    return Err(ViewRefusal::new(
                        RefusalKind::InvalidType,
                        "an optional exact list cell must have 0 or 1 elements",
                    )
                    .in_field(field)
                    .at_row(row));
                }
                self.pos += 1;
                Ok(CellValue::OptionalExact(Some(n)))
            }
            Some(b't' | b'f' | b'n' | b'-' | b'0'..=b'9') => Err(ViewRefusal::new(
                RefusalKind::ForbiddenValue,
                "bare JSON booleans, nulls or unboxed numbers are not permitted in V1-03 canonical records",
            )
            .in_field(field)
            .at_row(row)),
            _ => Err(ViewRefusal::new(RefusalKind::NoncanonicalInput, "malformed row cell")
                .in_field(field)
                .at_row(row)),
        }
    }

    /// Reads `rows` by schema position: EVERY element of `rows` is parsed as a flat row object, NEVER as a numeric
    /// wrapper, so singleton rows with field names `int`, `rat`, `q5` or `f64` round-trip identically to `decode`.
    fn read_rows(&mut self) -> Result<(Vec<String>, Vec<BTreeMap<String, CellValue>>), ViewRefusal> {
        if self.peek() != Some(b'[') {
            return Err(ViewRefusal::new(RefusalKind::InvalidType, "`rows` must be a List").in_field("rows"));
        }
        self.pos += 1;
        let mut column_order = Vec::new();
        let mut rows = Vec::new();
        if self.peek() == Some(b']') {
            self.pos += 1;
            return Ok((column_order, rows));
        }
        loop {
            let row_idx = rows.len();
            if row_idx + 1 > MAX_ROWS {
                return Err(ViewRefusal::new(
                    RefusalKind::LimitExceeded,
                    format!("row count exceeds limit {MAX_ROWS}"),
                )
                .in_field("rows")
                .over_limit("rows", (row_idx + 1) as u64, MAX_ROWS as u64));
            }
            if self.peek() != Some(b'{') {
                return Err(ViewRefusal::new(RefusalKind::InvalidType, "each row must be a flat record")
                    .in_field("rows")
                    .at_row(row_idx));
            }
            self.pos += 1;
            let mut row_map = BTreeMap::new();
            if self.peek() != Some(b'}') {
                loop {
                    if row_map.len() + 1 > MAX_ROW_FIELDS {
                        return Err(ViewRefusal::new(
                            RefusalKind::LimitExceeded,
                            format!("row exceeds {MAX_ROW_FIELDS} fields"),
                        )
                        .in_field("rows")
                        .at_row(row_idx)
                        .over_limit("row_fields", (row_map.len() + 1) as u64, MAX_ROW_FIELDS as u64));
                    }
                    let key = self.read_string(MAX_LABEL_BYTES + 1, "rows", Some(row_idx))?;
                    check_field_identifier(&key, &key, Some(row_idx))?;
                    if row_map.contains_key(&key) {
                        return Err(ViewRefusal::new(
                            RefusalKind::DuplicateField,
                            format!("duplicate field `{key}` in row"),
                        )
                        .in_field(&key)
                        .at_row(row_idx));
                    }
                    self.expect_byte(b':')?;
                    let cell = self.read_cell(&key, row_idx)?;
                    if row_idx == 0 {
                        column_order.push(key.clone());
                    }
                    row_map.insert(key, cell);
                    match self.bump()? {
                        b',' => continue,
                        b'}' => break,
                        _ => {
                            return Err(ViewRefusal::new(RefusalKind::NoncanonicalInput, "malformed row object")
                                .in_field("rows")
                                .at_row(row_idx))
                        }
                    }
                }
            } else {
                self.pos += 1;
            }
            rows.push(row_map);
            match self.bump()? {
                b',' => continue,
                b']' => return Ok((column_order, rows)),
                _ => {
                    return Err(ViewRefusal::new(RefusalKind::NoncanonicalInput, "malformed `rows` array")
                        .in_field("rows"))
                }
            }
        }
    }
}

/// Decodes canonical `c600-json-1` bytes directly by schema position into a [`RawViewRecord`] without constructing an
/// intermediate generic JSON tree or runtime `Value` tree. Numeric wrappers (`int`, `rat`, `q5`) are recognized only in
/// exact-number positions, never as row records.
pub fn decode_canonical(bytes: &[u8]) -> Result<RawViewRecord, ViewRefusal> {
    if bytes.len() > MAX_CANONICAL_OUTPUT_BYTES {
        return Err(ViewRefusal::new(
            RefusalKind::LimitExceeded,
            format!("canonical script output is {} bytes, above {MAX_CANONICAL_OUTPUT_BYTES}", bytes.len()),
        )
        .in_field("record")
        .over_limit("canonical_output_bytes", bytes.len() as u64, MAX_CANONICAL_OUTPUT_BYTES as u64));
    }
    let mut r = CanonReader::new(bytes);
    if r.peek() != Some(b'{') {
        return Err(ViewRefusal::new(
            RefusalKind::NoncanonicalInput,
            "canonical view output must start with `{`",
        ));
    }
    r.pos += 1;

    let mut cuts = None;
    let mut edges = None;
    let mut ink = None;
    let mut kind = None;
    let mut label = None;
    let mut layout = None;
    let mut link = None;
    let mut radii = None;
    let mut rows_and_cols = None;
    let mut size = None;
    let mut status = None;
    let mut version = None;
    let mut value_sel = None;
    let mut x = None;
    let mut y = None;
    let mut seen: BTreeSet<String> = BTreeSet::new();

    if r.peek() != Some(b'}') {
        loop {
            let key = r.read_string(MAX_LABEL_BYTES + 1, "record", None)?;
            if !seen.insert(key.clone()) {
                return Err(ViewRefusal::new(RefusalKind::DuplicateField, format!("duplicate field `{key}`"))
                    .in_field(key));
            }
            if !RECORD_FIELDS.contains(&key.as_str()) {
                return Err(ViewRefusal::new(RefusalKind::UnknownField, format!("unknown record field `{key}`"))
                    .in_field(key));
            }
            r.expect_byte(b':')?;
            match key.as_str() {
                "cuts" => {
                    cuts = Some(r.read_bounded_exact_array(
                        "cuts",
                        MAX_COLOUR_BUCKETS - 1,
                        "colour_buckets",
                        true,
                    )?);
                }
                "edges" => edges = Some(r.read_edges()?),
                "ink" => ink = Some(r.read_ink()?),
                "kind" => {
                    let s = r.read_string(MAX_LABEL_BYTES, "kind", None)?;
                    kind = Some(decode_kind_str(&s)?);
                }
                "label" => {
                    let s = r.read_string(MAX_LABEL_BYTES + 1, "label", None)?;
                    label = Some(decode_selector_str(&s, "label")?);
                }
                "layout" => {
                    let s = r.read_string(MAX_LABEL_BYTES, "layout", None)?;
                    layout = Some(decode_layout_str(&s)?);
                }
                "link" => {
                    let s = r.read_string(MAX_LABEL_BYTES + 1, "link", None)?;
                    link = Some(decode_selector_str(&s, "link")?);
                }
                "radii" => {
                    radii = Some(r.read_bounded_exact_array(
                        "radii",
                        MAX_RADII_THRESHOLDS,
                        "radii_thresholds",
                        false,
                    )?);
                }
                "rows" => rows_and_cols = Some(r.read_rows()?),
                "size" => {
                    let s = r.read_string(MAX_LABEL_BYTES + 1, "size", None)?;
                    size = Some(decode_selector_str(&s, "size")?);
                }
                "status" => {
                    let s = r.read_string(MAX_LABEL_BYTES + 1, "status", None)?;
                    status = Some(decode_selector_str(&s, "status")?);
                }
                "v" => {
                    let v_exact = r.read_exact_number("v", None)?;
                    let Some(ver) = v_exact.as_nat_u64() else {
                        return Err(ViewRefusal::new(
                            RefusalKind::WrongVersion,
                            "record version `v` must be integer 1",
                        )
                        .in_field("v"));
                    };
                    if ver != RECORD_VERSION {
                        return Err(ViewRefusal::new(
                            RefusalKind::WrongVersion,
                            format!("unsupported record version {ver}; expected {RECORD_VERSION}"),
                        )
                        .in_field("v"));
                    }
                    version = Some(ver);
                }
                "value" => {
                    let s = r.read_string(MAX_LABEL_BYTES + 1, "value", None)?;
                    value_sel = Some(decode_selector_str(&s, "value")?);
                }
                "x" => {
                    let s = r.read_string(MAX_LABEL_BYTES + 1, "x", None)?;
                    x = Some(decode_selector_str(&s, "x")?);
                }
                "y" => {
                    let s = r.read_string(MAX_LABEL_BYTES + 1, "y", None)?;
                    y = Some(decode_selector_str(&s, "y")?);
                }
                _ => unreachable!("checked against RECORD_FIELDS"),
            }
            match r.bump()? {
                b',' => continue,
                b'}' => break,
                _ => {
                    return Err(ViewRefusal::new(
                        RefusalKind::NoncanonicalInput,
                        "malformed top-level record in canonical bytes",
                    ))
                }
            }
        }
    } else {
        r.pos += 1;
    }

    for required in RECORD_FIELDS {
        if !seen.contains(required) {
            return Err(ViewRefusal::new(RefusalKind::MissingField, format!("missing required field `{required}`"))
                .in_field(required));
        }
    }

    if r.bytes.get(r.pos..) != Some(b"\n") {
        return Err(ViewRefusal::new(
            RefusalKind::NoncanonicalInput,
            "canonical c600-json-1 output must end with exactly one line feed",
        ));
    }

    let version = version.expect("checked required");
    let layout = layout.expect("checked required");
    let kind = kind.expect("checked required");
    let selectors = Selectors {
        x: x.expect("checked required"),
        y: y.expect("checked required"),
        value: value_sel.expect("checked required"),
        size: size.expect("checked required"),
        label: label.expect("checked required"),
        link: link.expect("checked required"),
        status: status.expect("checked required"),
    };
    let cuts = cuts.expect("checked required");
    let ink = ink.expect("checked required");
    let radii = radii.expect("checked required");
    let edges = edges.expect("checked required");
    let (column_order, rows) = rows_and_cols.expect("checked required");

    let canonical_bytes = encode_raw_bounded(
        version,
        layout,
        kind,
        &selectors,
        &cuts,
        &ink,
        &radii,
        &rows,
        &edges,
        MAX_CANONICAL_OUTPUT_BYTES,
    )?;
    if canonical_bytes.as_slice() != bytes {
        return Err(ViewRefusal::new(
            RefusalKind::NoncanonicalInput,
            "input bytes are not in canonical c600-json-1 form",
        ));
    }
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

/// Validates a decoded [`RawViewRecord`] against all V1-03 semantic rules, scale constraints, the host [`TokenTable`],
/// status missing-measurement suppression (across values, sizes, numeric labels and table columns), row homogeneity,
/// label byte bounds, edge bounds and subject link bounds.
pub fn validate(
    raw: RawViewRecord,
    bounds: &SubjectBounds,
    tokens: &TokenTable,
) -> Result<ValidatedRecord, ViewRefusal> {
    // 0. Verify host token table digest integrity.
    if token_table_digest(&tokens.names) != tokens.digest {
        return Err(ViewRefusal::new(
            RefusalKind::UnknownToken,
            "host token table digest does not match its token names",
        )
        .in_field("ink"));
    }

    // 1. Validate thresholds and token scales against the host TokenTable.
    check_strictly_increasing(&raw.cuts, "cuts")?;
    check_strictly_increasing(&raw.radii, "radii")?;

    for (idx, token) in raw.ink.iter().enumerate() {
        if is_forbidden_host_token(token) || !tokens.names.contains(token) {
            return Err(ViewRefusal::new(
                RefusalKind::UnknownToken,
                format!("token `{token}` is not permitted by the host token table"),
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

    // 6. Per-row status, missing-measurement policy across ALL non-link numeric columns (V1A-07), label byte limits,
    //    and link resolution against subject bounds.
    let mut label_count = 0usize;
    let mut label_bytes = 0usize;
    let mut seen_caps: BTreeSet<u32> = BTreeSet::new();

    for (row_idx, row) in raw.rows.iter().enumerate() {
        // Status & missing-measurement requirement: for blocked, uncertain and incomplete rows, EVERY numeric column
        // except the object-identity `link` column must be missing (`[]`), so a blocked measurement reaches no scale,
        // no label, no table cell and no pick inspection.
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
                for (col_name, cell) in row {
                    if !raw.selectors.link.is_empty() && col_name == &raw.selectors.link {
                        continue;
                    }
                    if cell.exact_number().is_some() {
                        return Err(ViewRefusal::new(
                            RefusalKind::StatusValueConflict,
                            format!(
                                "status `{}` requires missing measurement in numeric column `{col_name}` (empty list `[]`)",
                                status.as_str()
                            ),
                        )
                        .in_field(col_name)
                        .at_row(row_idx));
                    }
                }
            }
        }

        // Labels (row count already enforces <= MAX_ROWS = 4,096 labels).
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
                    label_bytes = label_bytes.checked_add(text.len()).ok_or_else(|| {
                        ViewRefusal::new(RefusalKind::LimitExceeded, "total label bytes overflow")
                            .in_field(&raw.selectors.label)
                            .at_row(row_idx)
                            .over_limit("total_label_bytes", u64::MAX, MAX_TOTAL_LABEL_BYTES as u64)
                    })?;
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

    Ok(ValidatedRecord {
        raw,
        schema,
        label_count,
        label_bytes,
        bounds: *bounds,
        token_table_digest: tokens.digest.clone(),
    })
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
        let status = if sel.status.is_empty() {
            None
        } else {
            match row.get(&sel.status) {
                Some(CellValue::Text(s)) => parse_status(s),
                _ => None,
            }
        };
        let suppress = status.is_some_and(RowStatus::requires_missing_measurements);
        let is_identity_col = |name: &str| !sel.link.is_empty() && name == sel.link;

        let exact_opt = |name: &str| -> Option<ExactNumber> {
            if name.is_empty() || (suppress && !is_identity_col(name)) {
                None
            } else {
                row.get(name).and_then(CellValue::exact_number).cloned()
            }
        };
        let label = if sel.label.is_empty() {
            None
        } else {
            row.get(&sel.label).and_then(|cell| {
                if suppress && !is_identity_col(&sel.label) && cell.exact_number().is_some() {
                    None
                } else {
                    cell.inspection_text().filter(|s| !s.is_empty())
                }
            })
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
        let fields = raw
            .column_order
            .iter()
            .filter_map(|col| {
                let cell = row.get(col)?;
                if suppress && !is_identity_col(col) && cell.exact_number().is_some() {
                    Some((col.clone(), CellValue::OptionalExact(None)))
                } else {
                    Some((col.clone(), cell.clone()))
                }
            })
            .collect();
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
        token_table_digest: validated.token_table_digest.clone(),
    })
}
