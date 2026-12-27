//! The closed record of a script-drawn view (V1-03): one canonical column order (Rule 1), one encoder (`c600-run`)
//! and one small bounded reader feeding the same typed admission (Rule 2), strict missing-measurement rules on
//! unavailable rows (Rule 3), and cheap bit-length guards before GCD or decimal formatting (Rule 10).

#![forbid(unsafe_code)]

use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::sync::Arc;

use c600_digest::sha256_hex;
use c600_display::validate::TokenTable;
use c600_run::encode::{encode_bounded, encode_value_bounded, EncodeError};
use c600_run::interp::Sink;
use c600_run::transfer::{canonical_quad, canonical_ratio, check_sink, MAX_FRAME};
use c600_run::value::{compare, parse_integer, parse_ratio, q5_of, Ratio, Value};

use crate::results::Refusal;

pub const REFUSED: &str = "m6h:view.refused";
pub const RECORD_VERSION: u64 = 1;
pub const MAX_ROWS: usize = 4_096;
pub const MAX_EDGES: usize = 8_192;
pub const MAX_ROW_FIELDS: usize = 12;
pub const MAX_LABEL_BYTES: usize = 64;
pub const MAX_TOTAL_LABEL_BYTES: usize = 128 * 1024;
pub const MAX_TEXT_BYTES: usize = 256;
pub const MAX_COLOUR_BUCKETS: usize = 8;
pub const MAX_RADII_THRESHOLDS: usize = 3;
pub const MAX_EXACT_DIGITS: usize = 256;
pub const MAX_CANONICAL_OUTPUT_BYTES: usize = 2 * 1024 * 1024;
pub const MAX_PUBLICATION_BYTES: u64 = 4 * 1024 * 1024;
pub const MAX_TRANSFER_FRAME_BYTES: usize = MAX_FRAME;
pub const MAX_CAPS: u32 = 600;
pub const MAX_PIECES: u32 = c600_kernel::PIECES as u32;
pub const MAX_PUZZLE_ROWS: usize = 64;
pub const MAX_PUZZLE_EDGES: usize = 64;
pub const MAX_PUZZLE_LABEL_CHARS: usize = 24;

pub const RECORD_FIELDS: [&str; 15] = [
    "cuts", "edges", "ink", "kind", "label", "layout", "link", "radii", "rows", "size", "status", "v", "value", "x",
    "y",
];

pub const LOOKLAB_CHART_TOKENS: [&str; 22] = [
    "text", "text.dim", "text.primary", "text.secondary", "text.disabled", "border.subtle", "border.strong",
    "grid.line", "script.frame", "accent.base", "accent.strong", "tint.jumble.height.2", "tint.jumble.height.4",
    "tint.jumble.height.6", "tint.jumble.height.above", "tint.jumble.contact_class.1", "tint.jumble.contact_class.2",
    "tint.jumble.contact_class.3", "tint.jumble.contact_class.4", "tint.jumble.contact_class.5",
    "tint.jumble.contact_class.6", "tint.jumble.contact_class.overflow",
];

const FORBIDDEN_HOST_TOKEN_PREFIXES: [&str; 4] = ["state.", "severity.", "commit.", "rail.status."];
const FORBIDDEN_HOST_TOKENS: [&str; 1] = ["numeral.undefined"];
const FORBIDDEN_COMMAND_PREFIXES: [&str; 8] =
    ["operation.", "session.", "jumble.", "twist.", "protection.", "workspace.", "file.", "tool."];
const FORBIDDEN_EVIDENCE_LABELS: [&str; 8] =
    ["proved", "finite instance", "certified", "verified", "evd:", "evidence:", "claim:", "theorem:"];
const FORBIDDEN_MARKUP_TAGS: [&str; 12] =
    ["[b]", "[/b]", "[i]", "[/i]", "[u]", "[/u]", "[url", "[color", "[img", "[code", "[font", "[size"];

pub fn token_table_digest(names: &BTreeSet<String>) -> String {
    let mut text = String::new();
    for name in names {
        text.push_str(name);
        text.push('\n');
    }
    sha256_hex(text.as_bytes())
}

pub fn make_token_table<I, S>(names: I) -> TokenTable
where
    I: IntoIterator<Item = S>,
    S: Into<String>,
{
    let set: BTreeSet<String> = names.into_iter().map(Into::into).collect();
    let digest = token_table_digest(&set);
    TokenTable { digest, names: set }
}

pub fn chart_token_table() -> TokenTable {
    make_token_table(LOOKLAB_CHART_TOKENS.into_iter().chain(["sticker", "highlight", "dim", "missing", "relation"]))
}

fn is_forbidden_host_token(token: &str) -> bool {
    FORBIDDEN_HOST_TOKEN_PREFIXES.iter().any(|p| token.starts_with(p)) || FORBIDDEN_HOST_TOKENS.contains(&token)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LimitBreach {
    pub name: &'static str,
    pub actual: u64,
    pub max: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RefusalKind {
    NoncanonicalInput, WrongVersion, UnknownField, MissingField, DuplicateField, InvalidType, UnknownLayout,
    UnknownKind, InvalidSelector, UnknownColumn, UnknownToken, InvalidStatus, StatusValueConflict, SchemaMismatch,
    ForbiddenValue, InvalidControlChar, InvalidMarkup, InvalidCommand, InvalidEvidenceLabel, InvalidEdge, InvalidLink,
    ThresholdsNotIncreasing, ScaleLengthMismatch, LimitExceeded, NonFiniteCoordinate, InvalidViewport, InvalidClipRect,
    InvalidSource, InvalidDependency, LayoutRecordMismatch, UnsupportedClippedGeometry, InvalidPublication,
    DisplayRejected,
}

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
    pub fn in_field(mut self, field: impl Into<String>) -> ViewRefusal { self.field = Some(field.into()); self }
    pub fn at_row(mut self, row: usize) -> ViewRefusal { self.row = Some(row); self }
    pub fn over_limit(mut self, name: &'static str, actual: u64, max: u64) -> ViewRefusal {
        self.limit = Some(LimitBreach { name, actual, max });
        self
    }
    pub fn into_refusal(self) -> Refusal { Refusal::new(self.code, self.to_string()) }
}

impl fmt::Display for ViewRefusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:?}", self.kind)?;
        if let Some(field) = &self.field { write!(f, " in `{field}`")?; }
        if let Some(row) = self.row { write!(f, " at row {row}")?; }
        if let Some(l) = &self.limit { write!(f, " ({}: {} > {})", l.name, l.actual, l.max)?; }
        write!(f, ": {}", self.message)
    }
}
impl std::error::Error for ViewRefusal {}

fn loc(mut r: ViewRefusal, field: &str, row: Option<usize>) -> ViewRefusal {
    r = r.in_field(field);
    if let Some(i) = row { r = r.at_row(i); }
    r
}

fn fail(kind: RefusalKind, msg: impl Into<String>, field: &str, row: Option<usize>) -> ViewRefusal {
    loc(ViewRefusal::new(kind, msg), field, row)
}

fn limit_fail(name: &'static str, actual: u64, max: u64, field: &str, row: Option<usize>, msg: impl Into<String>) -> ViewRefusal {
    loc(ViewRefusal::new(RefusalKind::LimitExceeded, msg).over_limit(name, actual, max), field, row)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SubjectBounds {
    pub caps: u32,
    pub pieces: u32,
}
impl Default for SubjectBounds {
    fn default() -> SubjectBounds { SubjectBounds { caps: MAX_CAPS, pieces: MAX_PIECES } }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ViewLayout { Xy, Caps, Table, Puzzle }
impl ViewLayout {
    pub fn as_str(self) -> &'static str {
        match self { Self::Xy => "xy", Self::Caps => "caps", Self::Table => "table", Self::Puzzle => "puzzle" }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MarkKind { Piece, Place, Stop, End }
impl MarkKind {
    pub fn as_str(self) -> &'static str {
        match self { Self::Piece => "piece", Self::Place => "place", Self::Stop => "stop", Self::End => "end" }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ObjectKind { Piece, Cap, Step, None }
impl ObjectKind {
    pub fn as_str(self) -> &'static str {
        match self { Self::Piece => "piece", Self::Cap => "cap", Self::Step => "step", Self::None => "none" }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RowStatus { Admissible, Blocked, Uncertain, Incomplete }
impl RowStatus {
    pub fn as_str(self) -> &'static str {
        match self { Self::Admissible => "admissible", Self::Blocked => "blocked", Self::Uncertain => "uncertain", Self::Incomplete => "incomplete" }
    }
    pub fn requires_missing_measurements(self) -> bool { !matches!(self, Self::Admissible) }
}

#[derive(Clone, Debug)]
pub struct ExactNumber {
    value: Value,
}

impl ExactNumber {
    /// Checks bit-length bounds BEFORE any GCD or decimal formatting (Rule 10 / V1C-11).
    pub fn from_value(value: &Value, field: &str, row: Option<usize>) -> Result<ExactNumber, ViewRefusal> {
        match value {
            Value::Int(n) => {
                check_bits_and_digits(n.bits(), || n.to_str_radix(10), field, row)?;
                Ok(ExactNumber { value: value.clone() })
            }
            Value::Rat(r) => {
                check_bits_and_digits(r.num.bits(), || r.num.to_str_radix(10), field, row)?;
                check_bits_and_digits(r.den.bits(), || r.den.to_str_radix(10), field, row)?;
                if !canonical_ratio(r) {
                    return Err(fail(RefusalKind::NoncanonicalInput, "rational not in canonical lowest terms", field, row));
                }
                Ok(ExactNumber { value: value.clone() })
            }
            Value::Q5(q) => {
                check_bits_and_digits(q.a.bits(), || q.a.to_str_radix(10), field, row)?;
                check_bits_and_digits(q.b.bits(), || q.b.to_str_radix(10), field, row)?;
                check_bits_and_digits(q.d.bits(), || q.d.to_str_radix(10), field, row)?;
                if !canonical_quad(q) {
                    return Err(fail(RefusalKind::NoncanonicalInput, "Q5 value not in canonical lowest terms", field, row));
                }
                Ok(ExactNumber { value: value.clone() })
            }
            Value::Approx(_) | Value::ApproxBool(_) => Err(fail(RefusalKind::ForbiddenValue, "approximate values are refused", field, row)),
            _ => Err(fail(RefusalKind::InvalidType, "expected an exact number (Nat, Int, Rat or Q5)", field, row)),
        }
    }

    pub fn from_i64(n: i64) -> ExactNumber { ExactNumber { value: Value::int(n) } }

    pub fn from_ratio(num: &str, den: &str, field: &str) -> Result<ExactNumber, ViewRefusal> {
        check_digit_str(num, field, None)?;
        check_digit_str(den, field, None)?;
        let (n, d) = parse_ratio(num, den).ok_or_else(|| fail(RefusalKind::NoncanonicalInput, "invalid rational", field, None))?;
        ExactNumber::from_value(&Value::Rat(Arc::new(Ratio::new(n, d))), field, None)
    }

    pub fn as_value(&self) -> &Value { &self.value }
    pub fn exact_cmp(&self, other: &ExactNumber) -> Ordering { compare(&self.value, &other.value).expect("exact") }
    pub fn as_nat_u64(&self) -> Option<u64> {
        match &self.value { Value::Int(n) if n.bits() <= 64 => n.to_str_radix(10).parse::<u64>().ok(), _ => None }
    }
    pub fn canonical_text(&self) -> String { encode_canonical_no_newline(&self.value) }
    pub fn display_text(&self) -> String {
        match &self.value {
            Value::Int(n) => n.to_string(),
            Value::Rat(r) => { let d = r.den.to_string(); if d == "1" { r.num.to_string() } else { format!("{}/{d}", r.num) } }
            Value::Q5(q) => {
                let (a, b, d) = (q.a.to_string(), q.b.to_string(), q.d.to_string());
                if b == "0" { if d == "1" { a } else { format!("{a}/{d}") } }
                else if d == "1" { format!("{a}+{b}*sqrt5") } else { format!("({a}+{b}*sqrt5)/{d}") }
            }
            _ => unreachable!("ExactNumber always holds Int, Rat or Q5"),
        }
    }
}
impl PartialEq for ExactNumber { fn eq(&self, other: &Self) -> bool { self.exact_cmp(other) == Ordering::Equal } }
impl Eq for ExactNumber {}
impl PartialOrd for ExactNumber { fn partial_cmp(&self, other: &Self) -> Option<Ordering> { Some(self.cmp(other)) } }
impl Ord for ExactNumber { fn cmp(&self, other: &Self) -> Ordering { self.exact_cmp(other) } }

fn encode_canonical_no_newline(value: &Value) -> String {
    let mut buf = Vec::new();
    encode_value_bounded(value, &mut buf, MAX_CANONICAL_OUTPUT_BYTES).expect("validated cell encodes");
    String::from_utf8(buf).expect("canonical JSON is UTF-8")
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CellValue { Exact(ExactNumber), OptionalExact(Option<ExactNumber>), Text(String) }
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ColumnKind { Exact, OptionalExact, Text }

impl CellValue {
    pub fn kind(&self) -> ColumnKind {
        match self { Self::Exact(_) => ColumnKind::Exact, Self::OptionalExact(_) => ColumnKind::OptionalExact, Self::Text(_) => ColumnKind::Text }
    }
    pub fn exact_number(&self) -> Option<&ExactNumber> {
        match self { Self::Exact(n) => Some(n), Self::OptionalExact(opt) => opt.as_ref(), Self::Text(_) => None }
    }
    pub fn inspection_text(&self) -> Option<String> {
        match self { Self::Exact(n) => Some(n.display_text()), Self::OptionalExact(o) => o.as_ref().map(ExactNumber::display_text), Self::Text(s) => Some(s.clone()) }
    }
    /// Canonical `c600-json-1` representation from `c600-run`'s single encoder (Rule 2 / V1C-13).
    pub fn canonical_text(&self) -> String {
        match self {
            Self::Exact(n) => n.canonical_text(),
            Self::OptionalExact(Some(n)) => format!("[{}]", n.canonical_text()),
            Self::OptionalExact(None) => "[]".into(),
            Self::Text(s) => encode_canonical_no_newline(&Value::text(s)),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Selectors {
    pub x: String, pub y: String, pub value: String, pub size: String, pub label: String, pub link: String, pub status: String,
}

#[allow(clippy::too_many_arguments)]
pub fn record_value(
    v: Value, layout: &str, kind: &str, x: &str, y: &str, value: &str, size: &str, label: &str, link: &str,
    status: &str, cuts: Vec<Value>, ink: Vec<&str>, radii: Vec<Value>, rows: Vec<Value>, edges: Vec<Value>,
) -> Value {
    Value::record(vec![
        ("cuts", Value::list(cuts)), ("edges", Value::list(edges)),
        ("ink", Value::list(ink.into_iter().map(Value::text).collect())), ("kind", Value::text(kind)),
        ("label", Value::text(label)), ("layout", Value::text(layout)), ("link", Value::text(link)),
        ("radii", Value::list(radii)), ("rows", Value::list(rows)), ("size", Value::text(size)),
        ("status", Value::text(status)), ("v", v), ("value", Value::text(value)), ("x", Value::text(x)), ("y", Value::text(y)),
    ])
}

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
    pub fn version(&self) -> u64 { self.version }
    pub fn layout(&self) -> ViewLayout { self.layout }
    pub fn kind(&self) -> ObjectKind { self.kind }
    pub fn selectors(&self) -> &Selectors { &self.selectors }
    pub fn cuts(&self) -> &[ExactNumber] { &self.cuts }
    pub fn ink(&self) -> &[String] { &self.ink }
    pub fn radii(&self) -> &[ExactNumber] { &self.radii }
    pub fn column_order(&self) -> &[String] { &self.column_order }
    pub fn rows(&self) -> &[BTreeMap<String, CellValue>] { &self.rows }
    pub fn edges(&self) -> &[[usize; 2]] { &self.edges }
    pub fn canonical_bytes(&self) -> &[u8] { &self.canonical_bytes }
    pub fn record_digest(&self) -> &str { &self.record_digest }
}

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
    pub fn raw(&self) -> &RawViewRecord { &self.raw }
    pub fn schema(&self) -> &BTreeMap<String, ColumnKind> { &self.schema }
    pub fn label_count(&self) -> usize { self.label_count }
    pub fn label_bytes(&self) -> usize { self.label_bytes }
    pub fn bounds(&self) -> SubjectBounds { self.bounds }
    pub fn token_table_digest(&self) -> &str { &self.token_table_digest }
    pub fn record_digest(&self) -> &str { &self.raw.record_digest }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ResolvedLink { Piece(u32), Cap(u32), Step(u64) }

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
    pub(crate) mark: Option<MarkKind>,
    pub(crate) fields: Vec<(String, CellValue)>,
}

impl ResolvedRow {
    pub fn index(&self) -> usize { self.index }
    pub fn x(&self) -> Option<&ExactNumber> { self.x.as_ref() }
    pub fn y(&self) -> Option<&ExactNumber> { self.y.as_ref() }
    pub fn value(&self) -> Option<&ExactNumber> { self.value.as_ref() }
    pub fn size(&self) -> Option<&ExactNumber> { self.size.as_ref() }
    pub fn label(&self) -> Option<&str> { self.label.as_deref() }
    pub fn link(&self) -> Option<ResolvedLink> { self.link }
    pub fn status(&self) -> Option<RowStatus> { self.status }
    pub fn mark(&self) -> Option<MarkKind> { self.mark }
    pub fn fields(&self) -> &[(String, CellValue)] { &self.fields }
}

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
    pub fn layout(&self) -> ViewLayout { self.layout }
    pub fn kind(&self) -> ObjectKind { self.kind }
    pub fn selectors(&self) -> &Selectors { &self.selectors }
    pub fn column_order(&self) -> &[String] { &self.column_order }
    pub fn rows(&self) -> &[ResolvedRow] { &self.rows }
    pub fn edges(&self) -> &[[usize; 2]] { &self.edges }
    pub fn cuts(&self) -> &[ExactNumber] { &self.cuts }
    pub fn ink(&self) -> &[String] { &self.ink }
    pub fn radii(&self) -> &[ExactNumber] { &self.radii }
    pub fn canonical_bytes(&self) -> &[u8] { &self.canonical_bytes }
    pub fn record_digest(&self) -> &str { &self.record_digest }
    pub fn bounds(&self) -> SubjectBounds { self.bounds }
    pub fn token_table_digest(&self) -> &str { &self.token_table_digest }
}

// ----- cheap-first validation primitives (Rule 10)

fn exact_digit_err(digits: u64, field: &str, row: Option<usize>) -> ViewRefusal {
    limit_fail("exact_digits", digits, MAX_EXACT_DIGITS as u64, field, row, format!("exact component has {digits} digits, above {MAX_EXACT_DIGITS}"))
}

fn check_bits_and_digits(bits: u64, format_dec: impl FnOnce() -> String, field: &str, row: Option<usize>) -> Result<(), ViewRefusal> {
    if bits <= 850 { return Ok(()); }
    if bits >= 852 {
        let est = ((u128::from(bits - 1) * 301_029_995) / 1_000_000_000 + 1) as u64;
        return Err(exact_digit_err(est.max(MAX_EXACT_DIGITS as u64 + 1), field, row));
    }
    check_digit_str(&format_dec(), field, row)
}

fn check_digit_str(text: &str, field: &str, row: Option<usize>) -> Result<(), ViewRefusal> {
    let digits = text.strip_prefix('-').unwrap_or(text).len();
    if digits > MAX_EXACT_DIGITS { return Err(exact_digit_err(digits as u64, field, row)); }
    Ok(())
}

fn check_plain_text(text: &str, field: &str, row: Option<usize>, max_bytes: usize) -> Result<(), ViewRefusal> {
    if text.len() > max_bytes {
        return Err(limit_fail("text_bytes", text.len() as u64, max_bytes as u64, field, row, format!("text exceeds {max_bytes} UTF-8 bytes")));
    }
    if text.chars().any(char::is_control) {
        return Err(fail(RefusalKind::InvalidControlChar, "control characters are refused in view text", field, row));
    }
    if text.contains('<') || text.contains('>') {
        return Err(fail(RefusalKind::InvalidMarkup, "markup characters `<` and `>` are refused", field, row));
    }
    let lower = text.to_ascii_lowercase();
    if FORBIDDEN_MARKUP_TAGS.iter().any(|tag| lower.contains(tag)) {
        return Err(fail(RefusalKind::InvalidMarkup, "markup tags are refused", field, row));
    }
    let trimmed = lower.trim();
    if FORBIDDEN_COMMAND_PREFIXES.iter().any(|p| trimmed.starts_with(p)) {
        return Err(fail(RefusalKind::InvalidCommand, "command names are refused in view content", field, row));
    }
    if FORBIDDEN_EVIDENCE_LABELS.iter().any(|w| if w.ends_with(':') { trimmed.starts_with(w) } else { trimmed == *w }) {
        return Err(fail(RefusalKind::InvalidEvidenceLabel, "host evidence labels are refused in script view content", field, row));
    }
    Ok(())
}

fn check_field_identifier(name: &str, field: &str, row: Option<usize>) -> Result<(), ViewRefusal> {
    if name.is_empty() { return Err(fail(RefusalKind::InvalidSelector, "field name must not be empty", field, row)); }
    if name.len() > MAX_LABEL_BYTES {
        return Err(limit_fail("field_name_bytes", name.len() as u64, MAX_LABEL_BYTES as u64, field, row, format!("field name exceeds {MAX_LABEL_BYTES} bytes")));
    }
    if name.chars().any(char::is_control) {
        return Err(fail(RefusalKind::InvalidControlChar, "control characters are refused in field names", field, row));
    }
    let b = name.as_bytes();
    if !(b[0].is_ascii_alphabetic() || b[0] == b'_') || !b[1..].iter().all(|c| c.is_ascii_alphanumeric() || *c == b'_') {
        return Err(fail(RefusalKind::InvalidSelector, format!("`{name}` is not a direct field name"), field, row));
    }
    Ok(())
}

fn decode_selector(value: &Value, field: &str) -> Result<String, ViewRefusal> {
    let Value::Text(text) = value else { return Err(fail(RefusalKind::InvalidType, "selector must be Text", field, None)); };
    if !text.as_str().is_empty() { check_field_identifier(text.as_str(), field, None)?; }
    Ok(text.as_str().to_owned())
}

fn decode_cell(value: &Value, field: &str, row: usize) -> Result<CellValue, ViewRefusal> {
    let r = Some(row);
    match value {
        Value::Int(_) | Value::Rat(_) | Value::Q5(_) => Ok(CellValue::Exact(ExactNumber::from_value(value, field, r)?)),
        Value::Text(t) => { check_plain_text(t.as_str(), field, r, MAX_TEXT_BYTES)?; Ok(CellValue::Text(t.as_str().into())) }
        Value::List(l) => match l.items() {
            [] => Ok(CellValue::OptionalExact(None)),
            [only] => match only {
                Value::Int(_) | Value::Rat(_) | Value::Q5(_) => Ok(CellValue::OptionalExact(Some(ExactNumber::from_value(only, field, r)?))),
                Value::Approx(_) | Value::ApproxBool(_) | Value::Record(_) | Value::List(_) | Value::Set(_) | Value::Map(_) =>
                    Err(fail(RefusalKind::ForbiddenValue, "forbidden value inside optional exact list", field, r)),
                Value::Closure(_) | Value::Fn(_) => Err(fail(RefusalKind::NoncanonicalInput, "executable value has no canonical form", field, r)),
                _ => Err(fail(RefusalKind::InvalidType, "optional list cell may hold at most one exact number", field, r)),
            },
            many => Err(fail(RefusalKind::InvalidType, format!("optional list must have 0 or 1 items, not {}", many.len()), field, r)),
        },
        Value::Closure(_) | Value::Fn(_) => Err(fail(RefusalKind::NoncanonicalInput, "executable values have no canonical form", field, r)),
        Value::Target(_) | Value::RotationRequest(_) | Value::Receipt(_) => Err(fail(RefusalKind::InvalidCommand, "command values refused in view rows", field, r)),
        Value::EndTest(..) | Value::Holds(_) => Err(fail(RefusalKind::InvalidEvidenceLabel, "evidence values refused in view rows", field, r)),
        _ => Err(fail(RefusalKind::ForbiddenValue, "unsupported value kind in flat row", field, r)),
    }
}

// ----- single typed admission path (Rules 1, 2, 10)

pub fn decode(value: &Value) -> Result<RawViewRecord, ViewRefusal> { decode_runtime_value(value, None) }

pub fn decode_sink(value: &Value, sink_bytes: &[u8]) -> Result<RawViewRecord, ViewRefusal> {
    if sink_bytes.len() > MAX_CANONICAL_OUTPUT_BYTES {
        return Err(limit_fail("canonical_output_bytes", sink_bytes.len() as u64, MAX_CANONICAL_OUTPUT_BYTES as u64, "record", None, "canonical script output exceeds 2 MiB"));
    }
    decode_runtime_value(value, Some(sink_bytes))
}

fn decode_runtime_value(value: &Value, expected_bytes: Option<&[u8]>) -> Result<RawViewRecord, ViewRefusal> {
    let Value::Record(record) = value else {
        return Err(ViewRefusal::new(RefusalKind::InvalidType, "top-level view publication must be a record"));
    };
    let mut fields: BTreeMap<&str, &Value> = BTreeMap::new();
    for (name, val) in record.fields() {
        let key = name.as_str();
        if fields.insert(key, val).is_some() { return Err(fail(RefusalKind::DuplicateField, format!("duplicate field `{key}`"), key, None)); }
        if !RECORD_FIELDS.contains(&key) { return Err(fail(RefusalKind::UnknownField, format!("unknown record field `{key}`"), key, None)); }
    }
    for req in RECORD_FIELDS {
        if !fields.contains_key(req) { return Err(fail(RefusalKind::MissingField, format!("missing required field `{req}`"), req, None)); }
    }

    let version = ExactNumber::from_value(fields["v"], "v", None)?
        .as_nat_u64()
        .filter(|&v| v == RECORD_VERSION)
        .ok_or_else(|| fail(RefusalKind::WrongVersion, format!("record version `v` must be {RECORD_VERSION}"), "v", None))?;
    let layout = match fields["layout"] {
        Value::Text(s) => match s.as_str() {
            "xy" => ViewLayout::Xy, "caps" => ViewLayout::Caps, "table" => ViewLayout::Table, "puzzle" => ViewLayout::Puzzle,
            o => return Err(fail(RefusalKind::UnknownLayout, format!("unknown layout `{o}`"), "layout", None)),
        },
        _ => return Err(fail(RefusalKind::InvalidType, "`layout` must be Text", "layout", None)),
    };
    let kind = match fields["kind"] {
        Value::Text(s) => match s.as_str() {
            "piece" => ObjectKind::Piece, "cap" => ObjectKind::Cap, "step" => ObjectKind::Step, "none" => ObjectKind::None,
            o => return Err(fail(RefusalKind::UnknownKind, format!("unknown kind `{o}`"), "kind", None)),
        },
        _ => return Err(fail(RefusalKind::InvalidType, "`kind` must be Text", "kind", None)),
    };
    let selectors = Selectors {
        x: decode_selector(fields["x"], "x")?, y: decode_selector(fields["y"], "y")?,
        value: decode_selector(fields["value"], "value")?, size: decode_selector(fields["size"], "size")?,
        label: decode_selector(fields["label"], "label")?, link: decode_selector(fields["link"], "link")?,
        status: decode_selector(fields["status"], "status")?,
    };
    let cuts = decode_exact_list(fields["cuts"], "cuts", MAX_COLOUR_BUCKETS - 1, "colour_buckets", true)?;
    let radii = decode_exact_list(fields["radii"], "radii", MAX_RADII_THRESHOLDS, "radii_thresholds", false)?;
    let ink = decode_ink_list(fields["ink"])?;
    let edges = decode_edges(fields["edges"])?;
    let rows = decode_rows(fields["rows"])?;
    // Rule 1: one canonical column order (sorted by name) from admission on.
    let column_order = rows.first().map(|r| r.keys().cloned().collect()).unwrap_or_default();

    // Rule 2: `c600-run`'s bounded encoder is the only encoder.
    let mut canonical_bytes = Vec::new();
    if let Err(err) = encode_bounded(value, &mut canonical_bytes, MAX_CANONICAL_OUTPUT_BYTES) {
        return Err(match err {
            EncodeError::LimitExceeded(actual) => limit_fail("canonical_output_bytes", actual as u64, MAX_CANONICAL_OUTPUT_BYTES as u64, "record", None, "canonical script output exceeds 2 MiB"),
            EncodeError::Noncanonical => ViewRefusal::new(RefusalKind::NoncanonicalInput, "view value has no canonical c600-json-1 form"),
        });
    }
    if expected_bytes.is_some_and(|b| canonical_bytes.as_slice() != b) {
        return Err(ViewRefusal::new(RefusalKind::NoncanonicalInput, "sink bytes disagree with canonical c600-json-1 form"));
    }
    check_sink(&Sink::View, value, &canonical_bytes).map_err(|code| {
        if code == c600_run::interp::code::HOST_EXHAUSTED {
            limit_fail("transfer_frame_bytes", canonical_bytes.len() as u64, MAX_TRANSFER_FRAME_BYTES as u64, "record", None, "view sink frame exceeds transfer limit")
        } else {
            ViewRefusal::new(RefusalKind::NoncanonicalInput, format!("runtime transfer check failed ({code})"))
        }
    })?;
    let record_digest = sha256_hex(&canonical_bytes);
    Ok(RawViewRecord { version, layout, kind, selectors, cuts, ink, radii, column_order, rows, edges, canonical_bytes, record_digest })
}

fn decode_exact_list(value: &Value, field: &str, max_len: usize, limit_name: &'static str, count_buckets: bool) -> Result<Vec<ExactNumber>, ViewRefusal> {
    let Value::List(list) = value else { return Err(fail(RefusalKind::InvalidType, format!("`{field}` must be a List"), field, None)); };
    let len = list.items().len();
    if len > max_len {
        let (a, m) = if count_buckets { (len.saturating_add(1) as u64, (max_len + 1) as u64) } else { (len as u64, max_len as u64) };
        return Err(limit_fail(limit_name, a, m, field, None, format!("`{field}` has {len} items, above {max_len}")));
    }
    list.items().iter().enumerate().map(|(i, item)| ExactNumber::from_value(item, field, Some(i))).collect()
}

fn decode_ink_list(value: &Value) -> Result<Vec<String>, ViewRefusal> {
    let Value::List(list) = value else { return Err(fail(RefusalKind::InvalidType, "`ink` must be a List", "ink", None)); };
    if list.items().len() > MAX_COLOUR_BUCKETS {
        return Err(limit_fail("colour_buckets", list.items().len() as u64, MAX_COLOUR_BUCKETS as u64, "ink", None, "too many colour buckets"));
    }
    list.items().iter().enumerate().map(|(i, item)| {
        let Value::Text(t) = item else { return Err(fail(RefusalKind::InvalidType, "`ink` items must be Text", "ink", Some(i))); };
        let s = t.as_str();
        if s.len() > MAX_TEXT_BYTES { return Err(limit_fail("text_bytes", s.len() as u64, MAX_TEXT_BYTES as u64, "ink", Some(i), "token name too long")); }
        if s.chars().any(char::is_control) { return Err(fail(RefusalKind::InvalidControlChar, "control chars refused in token", "ink", Some(i))); }
        Ok(s.to_owned())
    }).collect()
}

fn decode_edges(value: &Value) -> Result<Vec<[usize; 2]>, ViewRefusal> {
    let Value::List(list) = value else { return Err(fail(RefusalKind::InvalidType, "`edges` must be a List", "edges", None)); };
    if list.items().len() > MAX_EDGES {
        return Err(limit_fail("edges", list.items().len() as u64, MAX_EDGES as u64, "edges", None, "too many edges"));
    }
    list.items().iter().enumerate().map(|(i, item)| {
        let Value::List(pair) = item else { return Err(fail(RefusalKind::InvalidEdge, "edge must be a 2-element list", "edges", Some(i))); };
        let [a, b] = pair.items() else { return Err(fail(RefusalKind::InvalidEdge, "edge must have 2 indices", "edges", Some(i))); };
        let idx = |v: &Value| -> Result<usize, ViewRefusal> {
            ExactNumber::from_value(v, "edges", Some(i))?
                .as_nat_u64()
                .and_then(|n| usize::try_from(n).ok())
                .ok_or_else(|| fail(RefusalKind::InvalidEdge, "edge index must be a non-negative integer", "edges", Some(i)))
        };
        Ok([idx(a)?, idx(b)?])
    }).collect()
}

fn decode_rows(value: &Value) -> Result<Vec<BTreeMap<String, CellValue>>, ViewRefusal> {
    let Value::List(list) = value else { return Err(fail(RefusalKind::InvalidType, "`rows` must be a List", "rows", None)); };
    if list.items().len() > MAX_ROWS {
        return Err(limit_fail("rows", list.items().len() as u64, MAX_ROWS as u64, "rows", None, "too many rows"));
    }
    list.items().iter().enumerate().map(|(row_idx, item)| {
        let Value::Record(rec) = item else { return Err(fail(RefusalKind::InvalidType, "each row must be a flat record", "rows", Some(row_idx))); };
        if rec.fields().len() > MAX_ROW_FIELDS {
            return Err(limit_fail("row_fields", rec.fields().len() as u64, MAX_ROW_FIELDS as u64, "rows", Some(row_idx), "row exceeds field limit"));
        }
        let mut map = BTreeMap::new();
        for (name, val) in rec.fields() {
            let key = name.as_str();
            check_field_identifier(key, key, Some(row_idx))?;
            if map.contains_key(key) { return Err(fail(RefusalKind::DuplicateField, format!("duplicate field `{key}`"), key, Some(row_idx))); }
            map.insert(key.to_owned(), decode_cell(val, key, row_idx)?);
        }
        Ok(map)
    }).collect()
}

// ----- one small bounded canonical reader feeding the same typed admission (Rule 2)

struct CanonReader<'a> { bytes: &'a [u8], pos: usize }

impl<'a> CanonReader<'a> {
    fn new(bytes: &'a [u8]) -> Self { CanonReader { bytes, pos: 0 } }
    fn peek(&self) -> Option<u8> { self.bytes.get(self.pos).copied() }
    fn bump(&mut self) -> Result<u8, ViewRefusal> {
        let b = self.peek().ok_or_else(|| ViewRefusal::new(RefusalKind::NoncanonicalInput, "unexpected end of bytes"))?;
        self.pos += 1;
        Ok(b)
    }
    fn expect(&mut self, expected: u8) -> Result<(), ViewRefusal> {
        if self.bump()? != expected {
            return Err(ViewRefusal::new(RefusalKind::NoncanonicalInput, format!("expected `{}`", expected as char)));
        }
        Ok(())
    }
    fn hex4(&mut self) -> Result<u16, ViewRefusal> {
        let mut v = 0u16;
        for _ in 0..4 {
            let d = match self.bump()? {
                b @ b'0'..=b'9' => u16::from(b - b'0'),
                b @ b'a'..=b'f' => u16::from(b - b'a' + 10),
                b @ b'A'..=b'F' => u16::from(b - b'A' + 10),
                _ => return Err(ViewRefusal::new(RefusalKind::NoncanonicalInput, "invalid hex escape")),
            };
            v = (v << 4) | d;
        }
        Ok(v)
    }

    fn read_str(&mut self, max: usize, field: &str, row: Option<usize>) -> Result<String, ViewRefusal> {
        if self.peek() != Some(b'"') { return Err(fail(RefusalKind::InvalidType, "expected JSON string", field, row)); }
        self.pos += 1;
        let mut out = String::new();
        loop {
            let b = self.bump().map_err(|e| loc(e, field, row))?;
            if b == b'"' { return Ok(out); }
            if b < 0x20 { return Err(fail(RefusalKind::InvalidControlChar, "unescaped control character", field, row)); }
            if b == b'\\' {
                let ch = match self.bump().map_err(|e| loc(e, field, row))? {
                    b'"' => '"', b'\\' => '\\', b'/' => '/', b'b' => '\u{8}', b'f' => '\u{c}', b'n' => '\n', b'r' => '\r', b't' => '\t',
                    b'u' => {
                        let c = self.hex4().map_err(|e| loc(e, field, row))?;
                        let cp = if (0xD800..=0xDBFF).contains(&c) {
                            self.expect(b'\\').and_then(|_| self.expect(b'u')).map_err(|e| loc(e, field, row))?;
                            let lo = self.hex4().map_err(|e| loc(e, field, row))?;
                            if !(0xDC00..=0xDFFF).contains(&lo) { return Err(fail(RefusalKind::NoncanonicalInput, "invalid surrogate", field, row)); }
                            0x10000 + (((u32::from(c) - 0xD800) << 10) | (u32::from(lo) - 0xDC00))
                        } else { u32::from(c) };
                        char::from_u32(cp).ok_or_else(|| fail(RefusalKind::NoncanonicalInput, "invalid scalar", field, row))?
                    }
                    _ => return Err(fail(RefusalKind::NoncanonicalInput, "invalid escape", field, row)),
                };
                if out.len() + ch.len_utf8() > max { return Err(limit_fail("text_bytes", (out.len() + ch.len_utf8()) as u64, max as u64, field, row, "string too long")); }
                out.push(ch);
            } else if b < 0x80 {
                if out.len() >= max { return Err(limit_fail("text_bytes", (out.len() + 1) as u64, max as u64, field, row, "string too long")); }
                out.push(b as char);
            } else {
                let start = self.pos - 1;
                let w = if b & 0xE0 == 0xC0 { 2 } else if b & 0xF0 == 0xE0 { 3 } else if b & 0xF8 == 0xF0 { 4 } else {
                    return Err(fail(RefusalKind::NoncanonicalInput, "invalid UTF-8 lead", field, row));
                };
                let slice = self.bytes.get(start..start + w).and_then(|s| std::str::from_utf8(s).ok())
                    .ok_or_else(|| fail(RefusalKind::NoncanonicalInput, "invalid UTF-8", field, row))?;
                self.pos = start + w;
                if out.len() + slice.len() > max { return Err(limit_fail("text_bytes", (out.len() + slice.len()) as u64, max as u64, field, row, "string too long")); }
                out.push_str(slice);
            }
        }
    }

    fn read_exact(&mut self, field: &str, row: Option<usize>) -> Result<Value, ViewRefusal> {
        match self.peek() {
            Some(b'{') => self.pos += 1,
            Some(b't' | b'f' | b'n' | b'-' | b'0'..=b'9') => return Err(fail(RefusalKind::ForbiddenValue, "bare JSON literals are refused", field, row)),
            _ => return Err(fail(RefusalKind::InvalidType, "expected exact-number wrapper", field, row)),
        }
        let tag = self.read_str(8, field, row)?;
        self.expect(b':').map_err(|e| loc(e, field, row))?;
        let num_str = |this: &mut Self| -> Result<String, ViewRefusal> {
            let s = this.read_str(MAX_EXACT_DIGITS + 2, field, row)?;
            check_digit_str(&s, field, row)?;
            Ok(s)
        };
        let value = match tag.as_str() {
            "int" => Value::int(parse_integer(&num_str(self)?).ok_or_else(|| fail(RefusalKind::NoncanonicalInput, "bad int", field, row))?),
            "rat" => {
                self.expect(b'[').map_err(|e| loc(e, field, row))?;
                let num = num_str(self)?;
                self.expect(b',').map_err(|e| loc(e, field, row))?;
                let den = num_str(self)?;
                self.expect(b']').map_err(|e| loc(e, field, row))?;
                let (n, d) = parse_ratio(&num, &den).ok_or_else(|| fail(RefusalKind::NoncanonicalInput, "bad rat", field, row))?;
                Value::Rat(Arc::new(Ratio::new(n, d)))
            }
            "q5" => {
                self.expect(b'[').map_err(|e| loc(e, field, row))?;
                let sa = num_str(self)?;
                self.expect(b',').map_err(|e| loc(e, field, row))?;
                let sb = num_str(self)?;
                self.expect(b',').map_err(|e| loc(e, field, row))?;
                let sd = num_str(self)?;
                self.expect(b']').map_err(|e| loc(e, field, row))?;
                let p = |s: &str| parse_integer(s).ok_or_else(|| fail(RefusalKind::NoncanonicalInput, "bad q5", field, row));
                q5_of(&Value::int(p(&sa)?), &Value::int(p(&sb)?), &Value::int(p(&sd)?))
                    .ok_or_else(|| fail(RefusalKind::NoncanonicalInput, "zero q5 denom", field, row))?
            }
            _ => return Err(fail(RefusalKind::ForbiddenValue, "forbidden wrapper in exact-number position", field, row)),
        };
        if self.peek() != Some(b'}') { return Err(fail(RefusalKind::ForbiddenValue, "extra fields in exact wrapper", field, row)); }
        self.pos += 1;
        Ok(value)
    }

    fn read_array(&mut self, field: &str, max_len: usize, limit_name: &'static str, buckets: bool, mut f: impl FnMut(&mut Self, usize) -> Result<Value, ViewRefusal>) -> Result<Value, ViewRefusal> {
        if self.peek() != Some(b'[') { return Err(fail(RefusalKind::InvalidType, format!("`{field}` must be a List"), field, None)); }
        self.pos += 1;
        let mut items = Vec::new();
        if self.peek() == Some(b']') { self.pos += 1; return Ok(Value::list(items)); }
        loop {
            let idx = items.len();
            if idx + 1 > max_len {
                let (a, m) = if buckets { ((idx + 2) as u64, (max_len + 1) as u64) } else { ((idx + 1) as u64, max_len as u64) };
                return Err(limit_fail(limit_name, a, m, field, None, format!("`{field}` exceeds limit {max_len}")));
            }
            items.push(f(self, idx)?);
            match self.bump()? { b',' => continue, b']' => return Ok(Value::list(items)), _ => return Err(fail(RefusalKind::NoncanonicalInput, "malformed array", field, None)) }
        }
    }

    fn read_cell(&mut self, field: &str, row: usize) -> Result<Value, ViewRefusal> {
        match self.peek() {
            Some(b'"') => Ok(Value::text(&self.read_str(MAX_TEXT_BYTES, field, Some(row))?)),
            Some(b'{') => self.read_exact(field, Some(row)),
            Some(b'[') => {
                self.pos += 1;
                if self.peek() == Some(b']') { self.pos += 1; return Ok(Value::list(Vec::new())); }
                let n = self.read_exact(field, Some(row))?;
                if self.peek() != Some(b']') { return Err(fail(RefusalKind::InvalidType, "optional list must have 0 or 1 items", field, Some(row))); }
                self.pos += 1;
                Ok(Value::list(vec![n]))
            }
            Some(b't' | b'f' | b'n' | b'-' | b'0'..=b'9') => Err(fail(RefusalKind::ForbiddenValue, "bare JSON literals refused", field, Some(row))),
            _ => Err(fail(RefusalKind::NoncanonicalInput, "malformed row cell", field, Some(row))),
        }
    }

    fn read_row(&mut self, row_idx: usize) -> Result<Value, ViewRefusal> {
        if self.peek() != Some(b'{') { return Err(fail(RefusalKind::InvalidType, "row must be a flat record", "rows", Some(row_idx))); }
        self.pos += 1;
        let mut fields: Vec<(String, Value)> = Vec::new();
        if self.peek() == Some(b'}') { self.pos += 1; return Ok(Value::record(Vec::new())); }
        loop {
            if fields.len() + 1 > MAX_ROW_FIELDS {
                return Err(limit_fail("row_fields", (fields.len() + 1) as u64, MAX_ROW_FIELDS as u64, "rows", Some(row_idx), "row exceeds field limit"));
            }
            let key = self.read_str(MAX_LABEL_BYTES + 1, "rows", Some(row_idx))?;
            self.expect(b':')?;
            let val = self.read_cell(&key, row_idx)?;
            fields.push((key, val));
            match self.bump()? { b',' => continue, b'}' => break, _ => return Err(fail(RefusalKind::NoncanonicalInput, "malformed row", "rows", Some(row_idx))) }
        }
        Ok(Value::record(fields.iter().map(|(k, v)| (k.as_str(), v.clone())).collect()))
    }
}

pub(crate) fn parse_exact_canonical_str(text: &str, field: &str) -> Result<ExactNumber, ViewRefusal> {
    let mut r = CanonReader::new(text.as_bytes());
    let val = r.read_exact(field, None)?;
    if r.pos != r.bytes.len() { return Err(fail(RefusalKind::NoncanonicalInput, "trailing bytes in exact number", field, None)); }
    ExactNumber::from_value(&val, field, None)
}

pub fn decode_canonical(bytes: &[u8]) -> Result<RawViewRecord, ViewRefusal> {
    if bytes.len() > MAX_CANONICAL_OUTPUT_BYTES {
        return Err(limit_fail("canonical_output_bytes", bytes.len() as u64, MAX_CANONICAL_OUTPUT_BYTES as u64, "record", None, "canonical script output exceeds 2 MiB"));
    }
    let mut r = CanonReader::new(bytes);
    if r.peek() != Some(b'{') { return Err(ViewRefusal::new(RefusalKind::NoncanonicalInput, "canonical record must start with `{`")); }
    r.pos += 1;
    let mut top: Vec<(String, Value)> = Vec::with_capacity(RECORD_FIELDS.len());
    let mut seen: BTreeSet<String> = BTreeSet::new();
    if r.peek() != Some(b'}') {
        loop {
            let key = r.read_str(MAX_LABEL_BYTES + 1, "record", None)?;
            if !seen.insert(key.clone()) { return Err(fail(RefusalKind::DuplicateField, format!("duplicate field `{key}`"), &key, None)); }
            if !RECORD_FIELDS.contains(&key.as_str()) { return Err(fail(RefusalKind::UnknownField, format!("unknown field `{key}`"), &key, None)); }
            r.expect(b':')?;
            let val = match key.as_str() {
                "cuts" => r.read_array("cuts", MAX_COLOUR_BUCKETS - 1, "colour_buckets", true, |r, i| r.read_exact("cuts", Some(i)))?,
                "radii" => r.read_array("radii", MAX_RADII_THRESHOLDS, "radii_thresholds", false, |r, i| r.read_exact("radii", Some(i)))?,
                "ink" => r.read_array("ink", MAX_COLOUR_BUCKETS, "colour_buckets", false, |r, i| Ok(Value::text(&r.read_str(MAX_TEXT_BYTES, "ink", Some(i))?)))?,
                "edges" => r.read_array("edges", MAX_EDGES, "edges", false, |r, i| {
                    if r.peek() != Some(b'[') { return Err(fail(RefusalKind::InvalidEdge, "edge must be a 2-element list", "edges", Some(i))); }
                    r.pos += 1;
                    let a = r.read_exact("edges", Some(i))?;
                    r.expect(b',').map_err(|_| fail(RefusalKind::InvalidEdge, "edge must have 2 indices", "edges", Some(i)))?;
                    let b = r.read_exact("edges", Some(i))?;
                    r.expect(b']').map_err(|_| fail(RefusalKind::InvalidEdge, "edge must have 2 indices", "edges", Some(i)))?;
                    Ok(Value::list(vec![a, b]))
                })?,
                "rows" => r.read_array("rows", MAX_ROWS, "rows", false, |r, i| r.read_row(i))?,
                "v" => r.read_exact("v", None)?,
                f => Value::text(&r.read_str(MAX_LABEL_BYTES + 1, f, None)?),
            };
            top.push((key, val));
            match r.bump()? { b',' => continue, b'}' => break, _ => return Err(ViewRefusal::new(RefusalKind::NoncanonicalInput, "malformed top-level record")) }
        }
    } else { r.pos += 1; }
    if r.bytes.get(r.pos..) != Some(b"\n") {
        return Err(ViewRefusal::new(RefusalKind::NoncanonicalInput, "canonical c600-json-1 output must end with one LF"));
    }
    let value = Value::record(top.iter().map(|(k, v)| (k.as_str(), v.clone())).collect());
    decode_sink(&value, bytes)
}

// ----- semantic validation and column resolution (Rules 1, 3)

fn check_increasing(thresholds: &[ExactNumber], field: &str) -> Result<(), ViewRefusal> {
    for (idx, p) in thresholds.windows(2).enumerate() {
        if p[0].exact_cmp(&p[1]) != Ordering::Less {
            return Err(fail(RefusalKind::ThresholdsNotIncreasing, format!("`{field}` thresholds must strictly increase"), field, Some(idx + 1)));
        }
    }
    Ok(())
}

pub fn validate(raw: RawViewRecord, bounds: &SubjectBounds, tokens: &TokenTable) -> Result<ValidatedRecord, ViewRefusal> {
    if token_table_digest(&tokens.names) != tokens.digest {
        return Err(fail(RefusalKind::UnknownToken, "host token table digest mismatch", "ink", None));
    }
    check_increasing(&raw.cuts, "cuts")?;
    check_increasing(&raw.radii, "radii")?;
    for (i, tok) in raw.ink.iter().enumerate() {
        if is_forbidden_host_token(tok) || !tokens.names.contains(tok) {
            return Err(fail(RefusalKind::UnknownToken, format!("token `{tok}` not permitted by host token table"), "ink", Some(i)));
        }
    }
    if !raw.selectors.value.is_empty() {
        if raw.ink.len() != raw.cuts.len() + 1 {
            return Err(fail(RefusalKind::ScaleLengthMismatch, "nonempty `value` requires cuts.len() + 1 inks", "ink", None));
        }
    } else if !raw.cuts.is_empty() {
        return Err(fail(RefusalKind::ScaleLengthMismatch, "`cuts` must be empty when `value` is empty", "cuts", None));
    } else if raw.ink.len() > 1 {
        return Err(fail(RefusalKind::ScaleLengthMismatch, "`ink` may have at most 1 token when `value` is empty", "ink", None));
    }
    if raw.selectors.size.is_empty() && !raw.radii.is_empty() {
        return Err(fail(RefusalKind::ScaleLengthMismatch, "`radii` must be empty when `size` is empty", "radii", None));
    }
    match raw.layout {
        ViewLayout::Xy => {
            if raw.selectors.x.is_empty() { return Err(fail(RefusalKind::InvalidSelector, "`xy` requires nonempty `x`", "x", None)); }
            if raw.selectors.y.is_empty() { return Err(fail(RefusalKind::InvalidSelector, "`xy` requires nonempty `y`", "y", None)); }
        }
        ViewLayout::Caps => {
            if raw.kind != ObjectKind::Cap { return Err(fail(RefusalKind::InvalidSelector, "`caps` requires `kind = \"cap\"`", "kind", None)); }
            if raw.selectors.link.is_empty() { return Err(fail(RefusalKind::InvalidSelector, "`caps` requires nonempty `link`", "link", None)); }
            if !raw.selectors.x.is_empty() { return Err(fail(RefusalKind::InvalidSelector, "`caps` requires empty `x`", "x", None)); }
            if !raw.selectors.y.is_empty() { return Err(fail(RefusalKind::InvalidSelector, "`caps` requires empty `y`", "y", None)); }
        }
        ViewLayout::Table => {}
        ViewLayout::Puzzle => {
            if raw.kind != ObjectKind::Piece { return Err(fail(RefusalKind::InvalidSelector, format!("`puzzle` requires `kind = \"piece\"`, got `{}`", raw.kind.as_str()), "kind", None)); }
            if raw.selectors.link.is_empty() { return Err(fail(RefusalKind::InvalidSelector, "`puzzle` requires nonempty `link`", "link", None)); }
            for (sel, name) in [(&raw.selectors.x, "x"), (&raw.selectors.y, "y"), (&raw.selectors.size, "size")] {
                if !sel.is_empty() { return Err(fail(RefusalKind::InvalidSelector, format!("`puzzle` requires empty `{name}`, got `{sel}`"), name, None)); }
            }
            if let Some(first) = raw.cuts.first() { return Err(fail(RefusalKind::ScaleLengthMismatch, format!("`puzzle` requires empty `cuts`, got `{}`", first.display_text()), "cuts", Some(0))); }
            if let Some(first) = raw.radii.first() { return Err(fail(RefusalKind::ScaleLengthMismatch, format!("`puzzle` requires empty `radii`, got `{}`", first.display_text()), "radii", Some(0))); }
            if raw.rows.len() > MAX_PUZZLE_ROWS { return Err(limit_fail("rows", raw.rows.len() as u64, MAX_PUZZLE_ROWS as u64, "rows", None, format!("`puzzle` allows at most {MAX_PUZZLE_ROWS} rows, got {}", raw.rows.len()))); }
            if raw.edges.len() > MAX_PUZZLE_EDGES { return Err(limit_fail("edges", raw.edges.len() as u64, MAX_PUZZLE_EDGES as u64, "edges", None, format!("`puzzle` allows at most {MAX_PUZZLE_EDGES} edges, got {}", raw.edges.len()))); }
        }
    }
    match raw.kind {
        ObjectKind::Piece | ObjectKind::Cap if raw.selectors.link.is_empty() =>
            return Err(fail(RefusalKind::InvalidSelector, "piece/cap kind requires nonempty `link`", "link", None)),
        ObjectKind::None if !raw.selectors.link.is_empty() =>
            return Err(fail(RefusalKind::InvalidSelector, "`kind = \"none\"` requires empty `link`", "link", None)),
        _ => {}
    }

    let n_rows = raw.rows.len();
    for (idx, &[a, b]) in raw.edges.iter().enumerate() {
        if a >= n_rows || b >= n_rows {
            return Err(fail(RefusalKind::InvalidEdge, format!("edge [{a},{b}] outside 0..{n_rows}"), "edges", Some(idx)));
        }
    }

    let mut schema = BTreeMap::new();
    if let Some(first) = raw.rows.first() {
        for (name, cell) in first { schema.insert(name.clone(), cell.kind()); }
        for (row_idx, row) in raw.rows.iter().enumerate().skip(1) {
            if row.len() != schema.len() { return Err(fail(RefusalKind::SchemaMismatch, "row field count changed", "rows", Some(row_idx))); }
            for (name, &expected) in &schema {
                let Some(cell) = row.get(name) else { return Err(fail(RefusalKind::SchemaMismatch, format!("missing `{name}`"), name, Some(row_idx))); };
                if cell.kind() != expected { return Err(fail(RefusalKind::SchemaMismatch, format!("column `{name}` changed kind"), name, Some(row_idx))); }
            }
        }
        let exists = |sel: &str, f: &str| -> Result<Option<ColumnKind>, ViewRefusal> {
            if sel.is_empty() { return Ok(None); }
            schema.get(sel).copied().map(Some).ok_or_else(|| fail(RefusalKind::UnknownColumn, format!("unknown column `{sel}`"), f, None))
        };
        for (sel, name) in [(&raw.selectors.x, "x"), (&raw.selectors.y, "y"), (&raw.selectors.value, "value"), (&raw.selectors.size, "size")] {
            if exists(sel, name)? == Some(ColumnKind::Text) { return Err(fail(RefusalKind::InvalidType, format!("`{name}` cannot reference Text"), name, None)); }
        }
        let label_kind = exists(&raw.selectors.label, "label")?;
        if raw.layout == ViewLayout::Puzzle && matches!(label_kind, Some(k) if k != ColumnKind::Text) {
            return Err(fail(RefusalKind::InvalidType, format!("`puzzle` requires Text `label`, got `{}`", raw.selectors.label), "label", None));
        }
        if exists(&raw.selectors.link, "link")? == Some(ColumnKind::Text) { return Err(fail(RefusalKind::InvalidLink, "`link` cannot be Text", "link", None)); }
        if matches!(exists(&raw.selectors.status, "status")?, Some(k) if k != ColumnKind::Text) {
            return Err(fail(RefusalKind::InvalidStatus, "`status` must be Text", "status", None));
        }
        if raw.layout == ViewLayout::Puzzle {
            match schema.get("mark") {
                None => return Err(fail(RefusalKind::MissingField, "`puzzle` rows require field `mark`", "mark", Some(0))),
                Some(k) if *k != ColumnKind::Text => return Err(fail(RefusalKind::InvalidType, "`mark` must be Text", "mark", Some(0))),
                _ => {}
            }
        }
    }

    let (mut label_count, mut label_bytes, mut seen_caps) = (0usize, 0usize, BTreeSet::new());
    for (row_idx, row) in raw.rows.iter().enumerate() {
        if raw.layout == ViewLayout::Puzzle {
            let CellValue::Text(mk) = &row["mark"] else { unreachable!("validated Text mark") };
            if parse_mark(mk).is_none() {
                return Err(fail(RefusalKind::UnknownKind, format!("unknown mark `{mk}`"), "mark", Some(row_idx)));
            }
        }
        if !raw.selectors.status.is_empty() {
            let CellValue::Text(st) = &row[&raw.selectors.status] else { unreachable!("validated Text status") };
            let status = parse_status(st).ok_or_else(|| fail(RefusalKind::InvalidStatus, format!("unknown status `{st}`"), &raw.selectors.status, Some(row_idx)))?;
            if status.requires_missing_measurements() {
                // Rule 3 (V1C-01): a measurement selector aliasing `link` on an unavailable row is a conflict.
                if !raw.selectors.link.is_empty() {
                    for (sel, sel_name) in [(&raw.selectors.x, "x"), (&raw.selectors.y, "y"), (&raw.selectors.value, "value"), (&raw.selectors.size, "size")] {
                        if !sel.is_empty() && sel == &raw.selectors.link {
                            return Err(fail(RefusalKind::StatusValueConflict, format!("unavailable row refuses `{sel_name}` aliasing link `{sel}`"), sel_name, Some(row_idx)));
                        }
                    }
                }
                for (col, cell) in row {
                    if (raw.selectors.link.is_empty() || col != &raw.selectors.link) && cell.exact_number().is_some() {
                        return Err(fail(RefusalKind::StatusValueConflict, format!("status `{}` requires missing `{col}`", status.as_str()), col, Some(row_idx)));
                    }
                }
            }
        }
        if !raw.selectors.label.is_empty() {
            if let Some(text) = row[&raw.selectors.label].inspection_text().filter(|t| !t.is_empty()) {
                if raw.layout == ViewLayout::Puzzle && text.chars().count() > MAX_PUZZLE_LABEL_CHARS {
                    let n = text.chars().count();
                    return Err(limit_fail("label_chars", n as u64, MAX_PUZZLE_LABEL_CHARS as u64, &raw.selectors.label, Some(row_idx), format!("label `{text}` has {n} signs, above {MAX_PUZZLE_LABEL_CHARS}")));
                }
                if text.len() > MAX_LABEL_BYTES {
                    return Err(limit_fail("label_bytes", text.len() as u64, MAX_LABEL_BYTES as u64, &raw.selectors.label, Some(row_idx), "label exceeds byte limit"));
                }
                check_plain_text(&text, &raw.selectors.label, Some(row_idx), MAX_LABEL_BYTES)?;
                label_count += 1;
                label_bytes = label_bytes.checked_add(text.len())
                    .ok_or_else(|| limit_fail("total_label_bytes", u64::MAX, MAX_TOTAL_LABEL_BYTES as u64, &raw.selectors.label, Some(row_idx), "total label bytes overflow"))?;
                if label_bytes > MAX_TOTAL_LABEL_BYTES {
                    return Err(limit_fail("total_label_bytes", label_bytes as u64, MAX_TOTAL_LABEL_BYTES as u64, &raw.selectors.label, Some(row_idx), "total label bytes exceeded"));
                }
            }
        }
        if !raw.selectors.link.is_empty() {
            match row[&raw.selectors.link].exact_number() {
                None if matches!(raw.layout, ViewLayout::Caps | ViewLayout::Puzzle) => {
                    let what = if raw.layout == ViewLayout::Caps { "cap" } else { "piece" };
                    return Err(fail(RefusalKind::InvalidLink, format!("`{}` requires a {what} ID on every row", raw.layout.as_str()), &raw.selectors.link, Some(row_idx)));
                }
                None => {}
                Some(num) => {
                    let id = num.as_nat_u64().ok_or_else(|| fail(RefusalKind::InvalidLink, "link must be Nat", &raw.selectors.link, Some(row_idx)))?;
                    match raw.kind {
                        ObjectKind::Cap => {
                            if id >= u64::from(bounds.caps) { return Err(fail(RefusalKind::InvalidLink, format!("cap {id} outside 0..{}", bounds.caps), &raw.selectors.link, Some(row_idx))); }
                            if raw.layout == ViewLayout::Caps && !seen_caps.insert(id as u32) {
                                return Err(fail(RefusalKind::InvalidLink, format!("duplicate cap {id}"), &raw.selectors.link, Some(row_idx)));
                            }
                        }
                        ObjectKind::Piece if id >= u64::from(bounds.pieces) => {
                            return Err(fail(RefusalKind::InvalidLink, format!("piece {id} outside 0..{}", bounds.pieces), &raw.selectors.link, Some(row_idx)));
                        }
                        _ => {}
                    }
                }
            }
        }
    }
    Ok(ValidatedRecord { raw, schema, label_count, label_bytes, bounds: *bounds, token_table_digest: tokens.digest.clone() })
}

fn parse_status(text: &str) -> Option<RowStatus> {
    match text { "admissible" => Some(RowStatus::Admissible), "blocked" => Some(RowStatus::Blocked), "uncertain" => Some(RowStatus::Uncertain), "incomplete" => Some(RowStatus::Incomplete), _ => None }
}

fn parse_mark(text: &str) -> Option<MarkKind> {
    match text { "piece" => Some(MarkKind::Piece), "place" => Some(MarkKind::Place), "stop" => Some(MarkKind::Stop), "end" => Some(MarkKind::End), _ => None }
}

pub fn resolve_columns(validated: &ValidatedRecord) -> Result<ResolvedColumns, ViewRefusal> {
    let (raw, sel) = (&validated.raw, &validated.raw.selectors);
    let mut rows = Vec::with_capacity(raw.rows.len());
    for (index, row) in raw.rows.iter().enumerate() {
        let status = (!sel.status.is_empty()).then(|| match row.get(&sel.status) { Some(CellValue::Text(s)) => parse_status(s), _ => None }).flatten();
        let mark = (raw.layout == ViewLayout::Puzzle).then(|| match row.get("mark") { Some(CellValue::Text(s)) => parse_mark(s), _ => None }).flatten();
        let suppress = status.is_some_and(RowStatus::requires_missing_measurements);
        let exact_opt = |name: &str| (!name.is_empty() && !suppress).then(|| row.get(name).and_then(CellValue::exact_number).cloned()).flatten();
        let label = (!sel.label.is_empty()).then(|| row.get(&sel.label).and_then(CellValue::inspection_text).filter(|s| !s.is_empty())).flatten();
        let link = if sel.link.is_empty() { None } else if let Some(n) = row.get(&sel.link).and_then(CellValue::exact_number) {
            let id = n.as_nat_u64().ok_or_else(|| fail(RefusalKind::InvalidLink, "link must be Nat", &sel.link, Some(index)))?;
            match raw.kind { ObjectKind::Cap => Some(ResolvedLink::Cap(id as u32)), ObjectKind::Piece => Some(ResolvedLink::Piece(id as u32)), ObjectKind::Step => Some(ResolvedLink::Step(id)), ObjectKind::None => None }
        } else { None };
        let fields = row.iter().map(|(c, v)| (c.clone(), v.clone())).collect();
        rows.push(ResolvedRow { index, x: exact_opt(&sel.x), y: exact_opt(&sel.y), value: exact_opt(&sel.value), size: exact_opt(&sel.size), label, link, status, mark, fields });
    }
    Ok(ResolvedColumns {
        layout: raw.layout, kind: raw.kind, selectors: raw.selectors.clone(), column_order: raw.column_order.clone(),
        rows, edges: raw.edges.clone(), cuts: raw.cuts.clone(), ink: raw.ink.clone(), radii: raw.radii.clone(),
        canonical_bytes: raw.canonical_bytes.clone(), record_digest: raw.record_digest.clone(),
        bounds: validated.bounds, token_table_digest: validated.token_table_digest.clone(),
    })
}
