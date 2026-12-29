//! Publication builder and canonical reconstructor for script-drawn views (V1-05):
//!
//! - Rules 4 and 12: [`ViewPublication::drawing`] returns the display plan and the [`FreeGeometry`] that no plan holds
//!   together. Every row and every edge of the record is in exactly one place: in the plan, in the free part with a
//!   position, or in its list of what has none.
//! - Rule 8: one pinned source and one revision stand in the publication; rows refer to them by index, source
//!   invariants are admitted once, and expanded size is preflight-checked before copying.
//! - Rule 9: source origin comes from the run's executed `Operation` site; without it, the origin is the entry
//!   declaration and records [`SourceAttribution::DeclarationFallback`]. The publication carries which it is.
//! - Rule 11: one display-limit refusal with field, asked and allowed, in the reader's wording.
//! - Rule 12: clipped edges are refused until a host-owned panel draws geometry without a piece.

#![forbid(unsafe_code)]

use std::collections::BTreeMap;
use std::sync::Arc;

use c600_digest::sha256_hex;
use c600_display::array::Array;
use c600_display::error::{codes as display_codes, Error as DisplayError};
use c600_display::plan::{
    Content, DisplayInstance, DisplayPlan, GeometryBinding, InstanceId, LayoutInput, LayoutKind, Lineage, MapEntry,
    MapId, NodeId, NodeKind, ObjectId, PlanId, Primitive, Publication, RevisionRef, SourceLink, SourceMap, StateRef,
    TokenInput, ViewId, ViewNode,
};
use c600_display::source;
use c600_display::validate::{validate as validate_display, Context, Shown, Validated};
use c600_kernel::json::{self, Value as JsonValue};
use c600_run::step::Operation;
use c600_syntax::{lower, parse};

use super::layout::{fit_clipped, ClippedEdge, ExactRect, FitBounds, FittedView, PlacedMark, ScaleEncoding, Viewport};
use super::record::{
    decode_canonical, parse_exact_canonical_str, resolve_columns, validate as validate_record, CellValue, RefusalKind,
    ResolvedColumns, ResolvedLink, RowStatus, SubjectBounds, ViewLayout, ViewRefusal, MAX_CAPS, MAX_PIECES,
    MAX_PUBLICATION_BYTES,
};

pub const VIEW_PLAN_ID: PlanId = PlanId(1);
pub const VIEW_MAP_ID: MapId = MapId(1);
pub const ROOT_NODE_ID: NodeId = NodeId(1);
/// The input dependency by which a producer states the coverage of its rows.
pub const COVERAGE_DEPENDENCY: &str = "input:coverage";
pub const MAX_SOURCE_MISSING_REASON_BYTES: usize = 256;
pub const MAX_EXTRA_DEPENDENCIES: usize = 32;
pub const MAX_DEPENDENCY_KEY_BYTES: usize = 64;
pub const MAX_DEPENDENCY_VALUE_BYTES: usize = 256;
pub const DISPLAY_LIMIT_MESSAGE: &str = "This view exceeds the 4 MiB display limit after layout and source information are included. Reduce the rows, text or edges. No part of the view was published.";

const RESERVED_DEPENDENCY_KEYS: [&str; 6] = ["state", "program", "record", "tokens", "workspace", "protection"];

fn is_sha256_hex(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SourceAttribution {
    ExecutedSite,
    DeclarationFallback,
    PinnedRange,
    Missing,
}

impl SourceAttribution {
    const ALL: [SourceAttribution; 4] = [
        SourceAttribution::ExecutedSite,
        SourceAttribution::DeclarationFallback,
        SourceAttribution::PinnedRange,
        SourceAttribution::Missing,
    ];

    /// The word that a publication carries for it.
    pub fn as_str(self) -> &'static str {
        match self {
            SourceAttribution::ExecutedSite => "executed_site",
            SourceAttribution::DeclarationFallback => "declaration",
            SourceAttribution::PinnedRange => "pinned_range",
            SourceAttribution::Missing => "missing",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SourceOrigin {
    link: SourceLink,
    sources: BTreeMap<String, Arc<Vec<u8>>>,
    attribution: SourceAttribution,
}

impl SourceOrigin {
    /// Source linkage from the run's executed [`Operation`] site, or honest declaration fallback when `site` is `None`
    /// (Rule 9). Never searches the AST.
    pub fn from_run_site(
        source_bytes: &[u8],
        module: &str,
        entry: &str,
        site: Option<&Operation>,
    ) -> Result<SourceOrigin, ViewRefusal> {
        SourceOrigin::from_run_with(source_bytes, &[], module, entry, site)
    }

    /// [`SourceOrigin::from_run_site`] of a source that imports: `imports` are the texts of its imports, and of theirs.
    pub fn from_run_with(
        source_bytes: &[u8],
        imports: &[&[u8]],
        module: &str,
        entry: &str,
        site: Option<&Operation>,
    ) -> Result<SourceOrigin, ViewRefusal> {
        check_source_size(source_bytes)?;
        let digest = sha256_hex(source_bytes);
        let parsed: Vec<_> = imports.iter().copied().chain([source_bytes]).map(parse).collect();
        if parsed.iter().any(|one| !one.diagnostics.is_empty() || !one.holes.is_empty()) {
            return Err(ViewRefusal::new(
                RefusalKind::InvalidSource,
                "source has syntax diagnostics or recovery holes",
            ));
        }
        let lowered = lower(&parsed)
            .map_err(|e| ViewRefusal::new(RefusalKind::InvalidSource, format!("source failed lowering: {e}")))?;
        let (span, attribution) = match site {
            Some(op) => {
                let smap = lowered.source(&op.module).filter(|m| m.digest == digest).ok_or_else(|| {
                    ViewRefusal::new(RefusalKind::InvalidSource, format!("no lowered source map for `{}`", op.module))
                })?;
                let span = smap.span(&op.function, &op.path).ok_or_else(|| {
                    ViewRefusal::new(
                        RefusalKind::InvalidSource,
                        format!("no lowered span at `{}.{}:{}`", op.module, op.function, op.path),
                    )
                })?;
                (span, SourceAttribution::ExecutedSite)
            }
            None => {
                let smap = lowered.source(module).filter(|m| m.digest == digest).ok_or_else(|| {
                    ViewRefusal::new(RefusalKind::InvalidSource, format!("no lowered source map for `{module}`"))
                })?;
                let span = smap.declarations.get(entry).copied().ok_or_else(|| {
                    ViewRefusal::new(RefusalKind::InvalidSource, format!("no declaration span for `{module}.{entry}`"))
                })?;
                (span, SourceAttribution::DeclarationFallback)
            }
        };
        SourceOrigin::pinned(digest, source_bytes.to_vec(), span.start as u64, span.end as u64, attribution)
    }

    pub fn from_source(source_bytes: &[u8], module: &str, entry: &str) -> Result<SourceOrigin, ViewRefusal> {
        SourceOrigin::from_run_site(source_bytes, module, entry, None)
    }

    pub fn from_source_at_path(
        source_bytes: &[u8],
        module: &str,
        entry: &str,
        expr_path: &str,
    ) -> Result<SourceOrigin, ViewRefusal> {
        let op = Operation { module: module.to_owned(), function: entry.to_owned(), path: expr_path.to_owned() };
        SourceOrigin::from_run_site(source_bytes, module, entry, Some(&op))
    }

    pub fn missing(digest: impl Into<String>, reason: impl Into<String>) -> Result<SourceOrigin, ViewRefusal> {
        let origin = SourceOrigin {
            link: SourceLink::Missing { digest: digest.into(), reason: reason.into() },
            sources: BTreeMap::new(),
            attribution: SourceAttribution::Missing,
        };
        origin.validate()?;
        Ok(origin)
    }

    pub fn from_pinned_bytes(bytes: Vec<u8>, start: u64, end: u64) -> Result<SourceOrigin, ViewRefusal> {
        check_source_size(&bytes)?;
        SourceOrigin::pinned(sha256_hex(&bytes), bytes, start, end, SourceAttribution::PinnedRange)
    }

    /// The range `start..end` of `bytes`, whose digest is `digest`.
    fn pinned(
        digest: String,
        bytes: Vec<u8>,
        start: u64,
        end: u64,
        attribution: SourceAttribution,
    ) -> Result<SourceOrigin, ViewRefusal> {
        source::convert(&bytes, start, end).map_err(|e| {
            ViewRefusal::new(RefusalKind::InvalidSource, format!("invalid source link: {e}")).in_field("source")
        })?;
        let link = SourceLink::Range { digest: digest.clone(), start, end };
        Ok(SourceOrigin { link, sources: BTreeMap::from([(digest, Arc::new(bytes))]), attribution })
    }

    /// The form of the link. The bytes that a range names are admitted with their publication, once (Rule 8).
    fn validate(&self) -> Result<(), ViewRefusal> {
        match &self.link {
            SourceLink::Missing { digest, reason } => {
                if !is_sha256_hex(digest) {
                    return Err(ViewRefusal::new(
                        RefusalKind::InvalidSource,
                        "missing-source digest must be 64 lowercase hex",
                    )
                    .in_field("source"));
                }
                if reason.is_empty() {
                    return Err(ViewRefusal::new(
                        RefusalKind::InvalidSource,
                        "missing-source reason must be non-empty",
                    )
                    .in_field("source"));
                }
                if reason.len() > MAX_SOURCE_MISSING_REASON_BYTES {
                    return Err(ViewRefusal::new(
                        RefusalKind::LimitExceeded,
                        format!("missing-source reason exceeds {MAX_SOURCE_MISSING_REASON_BYTES} bytes"),
                    )
                    .in_field("source")
                    .over_limit(
                        "source_missing_reason_bytes",
                        reason.len() as u64,
                        MAX_SOURCE_MISSING_REASON_BYTES as u64,
                    ));
                }
                if reason.chars().any(char::is_control) {
                    return Err(ViewRefusal::new(
                        RefusalKind::InvalidControlChar,
                        "control characters refused in missing-source reason",
                    )
                    .in_field("source"));
                }
                Ok(())
            }
            SourceLink::Range { digest, .. } => {
                if !is_sha256_hex(digest) {
                    return Err(ViewRefusal::new(RefusalKind::InvalidSource, "source digest must be 64 lowercase hex")
                        .in_field("source"));
                }
                Ok(())
            }
        }
    }

    pub fn link(&self) -> &SourceLink {
        &self.link
    }
    pub fn sources(&self) -> &BTreeMap<String, Arc<Vec<u8>>> {
        &self.sources
    }
    pub fn attribution(&self) -> SourceAttribution {
        self.attribution
    }
}

#[derive(Clone, Debug, Default)]
pub struct PublicationInputs {
    pub subject: Option<StateRef>,
    pub derivation: Option<Lineage>,
    pub extra_dependencies: BTreeMap<String, String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RowInspection {
    pub row: usize,
    pub instance: Option<InstanceId>,
    pub node: Option<NodeId>,
    pub link: Option<ResolvedLink>,
    pub status: Option<RowStatus>,
    pub label: Option<String>,
    pub encoding: ScaleEncoding,
    pub exact_fields: Vec<(String, CellValue)>,
    pub source_index: usize,
}

/// A mark without a cap or a piece. Its ink, radius and label stand in the inspection of its row.
#[derive(Clone, Debug, PartialEq)]
pub struct FreeMark {
    pub row: usize,
    pub position: [f32; 2],
}

/// The end mark of an incomplete row. `anchor` is the last complete row before it, and the mark has its position: the
/// row from which the fewest edges lead here through incomplete rows, and the lowest of several.
#[derive(Clone, Debug, PartialEq)]
pub struct EndMark {
    pub row: usize,
    pub anchor: usize,
    pub position: [f32; 2],
}

/// A row that the drawing has no position for: a blocked or an uncertain one, one without its coordinates, or an
/// incomplete one that no complete row leads to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UnplacedRow {
    pub row: usize,
    pub status: Option<RowStatus>,
    pub label: Option<String>,
}

/// What the record publishes and the drawing has no place for, by name: the rows without a position, and by their two
/// row numbers the edges at such a row and all edges of a table, which draws none.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Unplaced {
    pub rows: Vec<UnplacedRow>,
    pub edges: Vec<[usize; 2]>,
}

/// How far an incomplete drawing goes: the number of its incomplete rows, placed or not, and the coverage that the
/// producer states as [`COVERAGE_DEPENDENCY`], if it states one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DrawnCoverage {
    pub incomplete_rows: usize,
    pub stated: Option<String>,
}

/// What the display plan cannot hold: the free marks, the edges with an end that is not in the plan, the end marks, and
/// the list of what has no position. Positions are normalized, as in the plan. The coverage is there whenever the
/// record has an incomplete row. The edge from a row to the end mark on it stands among the edges, without length.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FreeGeometry {
    pub marks: Vec<FreeMark>,
    pub edges: Vec<ClippedEdge>,
    pub ends: Vec<EndMark>,
    pub unplaced: Unplaced,
    pub coverage: Option<DrawnCoverage>,
}

impl FreeGeometry {
    pub fn is_empty(&self) -> bool {
        *self == FreeGeometry::default()
    }

    /// The text that the root node carries, so that the publication's digest and byte limit cover this part.
    fn canonical_text(&self) -> String {
        let row = |i: usize| JsonValue::Int(i as i64);
        // The shortest text that reads back as the same binary32.
        let num = |v: f32| JsonValue::Number(format!("{v:?}"));
        let mark = |m: &FreeMark| JsonValue::Array(vec![row(m.row), num(m.position[0]), num(m.position[1])]);
        let end =
            |m: &EndMark| JsonValue::Array(vec![row(m.row), row(m.anchor), num(m.position[0]), num(m.position[1])]);
        let edge = |e: &ClippedEdge| {
            let ([sx, sy], [ex, ey]) = (e.start, e.end);
            JsonValue::Array(vec![row(e.from_row), row(e.to_row), num(sx), num(sy), num(ex), num(ey)])
        };
        let text = |t: Option<&str>| t.map_or(JsonValue::Null, |t| JsonValue::String(t.to_owned()));
        let unplaced = |r: &UnplacedRow| {
            JsonValue::Array(vec![row(r.row), text(r.status.map(RowStatus::as_str)), text(r.label.as_deref())])
        };
        let coverage = self.coverage.as_ref().map_or(JsonValue::Null, |c| {
            json::object([("incomplete_rows", row(c.incomplete_rows)), ("stated", text(c.stated.as_deref()))])
        });
        json::object([
            ("v", JsonValue::Int(1)),
            ("marks", JsonValue::Array(self.marks.iter().map(mark).collect())),
            ("edges", JsonValue::Array(self.edges.iter().map(edge).collect())),
            ("ends", JsonValue::Array(self.ends.iter().map(end).collect())),
            ("unplaced_rows", JsonValue::Array(self.unplaced.rows.iter().map(unplaced).collect())),
            (
                "unplaced_edges",
                JsonValue::Array(self.unplaced.edges.iter().map(|e| JsonValue::Array(e.map(row).to_vec())).collect()),
            ),
            ("coverage", coverage),
        ])
        .canonical()
    }
}

#[derive(Clone, Debug)]
pub struct ViewPublication {
    pub(crate) publication: Publication,
    pub(crate) free: FreeGeometry,
    pub(crate) validated: Validated,
    pub(crate) record_digest: String,
    pub(crate) canonical_record: Vec<u8>,
    pub(crate) layout: FittedView,
    pub(crate) inspections: Vec<RowInspection>,
    pub(crate) source_link: SourceLink,
    pub(crate) source_attribution: SourceAttribution,
    pub(crate) extra_dependencies: BTreeMap<String, String>,
}

impl ViewPublication {
    /// The whole drawing: the publication with its display plan, and the geometry that the plan cannot hold (Rule 4).
    pub fn drawing(&self) -> (&Publication, &FreeGeometry) {
        (&self.publication, &self.free)
    }
    pub fn validated(&self) -> &Validated {
        &self.validated
    }
    pub fn record_digest(&self) -> &str {
        &self.record_digest
    }
    pub fn canonical_record(&self) -> &[u8] {
        &self.canonical_record
    }
    pub fn layout(&self) -> &FittedView {
        &self.layout
    }
    pub fn inspections(&self) -> &[RowInspection] {
        &self.inspections
    }
    pub fn source_link(&self) -> &SourceLink {
        &self.source_link
    }
    /// Whether [`ViewPublication::source_link`] is an executed place of the run or only a declaration (Rule 9).
    pub fn source_attribution(&self) -> SourceAttribution {
        self.source_attribution
    }
    pub fn extra_dependencies(&self) -> &BTreeMap<String, String> {
        &self.extra_dependencies
    }
}

fn display_limit_refusal(field: &'static str, asked: u64, allowed: u64) -> ViewRefusal {
    let msg = if field == "canonical_publication_bytes" {
        DISPLAY_LIMIT_MESSAGE.to_owned()
    } else {
        format!("This view exceeds the display limit on `{field}` ({asked} > {allowed}). Reduce the rows, text or edges. No part of the view was published.")
    };
    ViewRefusal::new(RefusalKind::LimitExceeded, msg).in_field("publication").over_limit(field, asked, allowed)
}

/// Rules 8 and 10: a source that no publication can hold is refused before it is hashed, parsed or copied.
fn check_source_size(bytes: &[u8]) -> Result<(), ViewRefusal> {
    let asked = bytes.len() as u64;
    if asked > MAX_PUBLICATION_BYTES {
        return Err(display_limit_refusal("source_bytes", asked, MAX_PUBLICATION_BYTES));
    }
    Ok(())
}

fn map_display_error(err: DisplayError) -> ViewRefusal {
    if err.code == display_codes::PLAN_CEILING {
        let asked = err.context.get("requested").and_then(|s| s.parse().ok()).unwrap_or(0);
        let allowed = err.context.get("ceiling").and_then(|s| s.parse().ok()).unwrap_or(MAX_PUBLICATION_BYTES);
        let field = match err.context.get("field").map(String::as_str).unwrap_or("canonical_output_bytes") {
            "canonical_output_bytes" => "canonical_publication_bytes",
            "nodes" => "nodes",
            "plans" => "plans",
            "instances" => "instances",
            "maps" => "maps",
            "map_entries" => "map_entries",
            "charts" => "charts",
            "stages" => "stages",
            "layout_vertices" => "layout_vertices",
            "layout_indices" => "layout_indices",
            "overlay_items" => "overlay_items",
            "input_bytes" => "input_bytes",
            "source_bytes" => "source_bytes",
            _ => "canonical_publication_bytes",
        };
        return display_limit_refusal(field, asked, allowed);
    }
    ViewRefusal::new(RefusalKind::DisplayRejected, format!("c600-display rejected publication: {err}"))
}

fn validate_extra_dependencies(extras: &BTreeMap<String, String>) -> Result<(), ViewRefusal> {
    if extras.len() > MAX_EXTRA_DEPENDENCIES {
        return Err(ViewRefusal::new(
            RefusalKind::LimitExceeded,
            format!("{} extra dependencies exceeds {MAX_EXTRA_DEPENDENCIES}", extras.len()),
        )
        .in_field("dependencies")
        .over_limit("extra_dependencies", extras.len() as u64, MAX_EXTRA_DEPENDENCIES as u64));
    }
    for (k, v) in extras {
        let Some(suffix) = k.strip_prefix("input:") else {
            return Err(ViewRefusal::new(
                RefusalKind::InvalidDependency,
                format!("dependency `{k}` must use `input:`"),
            )
            .in_field(k));
        };
        if suffix.is_empty() || k.len() > MAX_DEPENDENCY_KEY_BYTES {
            return Err(
                ViewRefusal::new(RefusalKind::InvalidDependency, format!("invalid dependency key `{k}`")).in_field(k)
            );
        }
        if k.chars().any(char::is_control) || v.chars().any(char::is_control) {
            return Err(ViewRefusal::new(
                RefusalKind::InvalidControlChar,
                "control characters refused in dependencies",
            )
            .in_field(k));
        }
        if v.len() > MAX_DEPENDENCY_VALUE_BYTES {
            return Err(ViewRefusal::new(
                RefusalKind::LimitExceeded,
                format!("dependency `{k}` exceeds {MAX_DEPENDENCY_VALUE_BYTES} bytes"),
            )
            .in_field(k)
            .over_limit("dependency_value_bytes", v.len() as u64, MAX_DEPENDENCY_VALUE_BYTES as u64));
        }
    }
    Ok(())
}

fn verify_fitted_matches_resolved(resolved: &ResolvedColumns, fitted: &FittedView) -> Result<(), ViewRefusal> {
    let mismatch = |msg| Err(ViewRefusal::new(RefusalKind::LayoutRecordMismatch, msg));
    if fitted.record_digest != resolved.record_digest {
        return mismatch("fitted layout record digest mismatch");
    }
    if fitted.token_table_digest != resolved.token_table_digest {
        return mismatch("fitted layout token table mismatch");
    }
    if fitted.subject_bounds != resolved.bounds || fitted.layout != resolved.layout {
        return mismatch("fitted layout kind or bounds mismatch");
    }
    if let FitBounds::Table { columns, .. } = &fitted.bounds {
        if columns != &resolved.column_order {
            return mismatch("fitted table columns disagree with record");
        }
    }
    if resolved.rows.len() != fitted.marks.len() {
        return mismatch("fitted layout mark count mismatch");
    }
    for (row, mark) in resolved.rows.iter().zip(&fitted.marks) {
        if mark.row != row.index || mark.link != row.link || mark.status != row.status {
            return Err(
                ViewRefusal::new(RefusalKind::LayoutRecordMismatch, "fitted mark identity mismatch").at_row(row.index)
            );
        }
    }
    Ok(())
}

fn identity_bytes(id: &c600_kernel::IdentityBlock) -> u64 {
    (id.model_id.len() as u64)
        .saturating_add(id.menu_id.as_ref().map_or(0, |s| s.len() as u64))
        .saturating_add(id.menu_order.as_ref().map_or(0, |s| s.len() as u64))
        .saturating_add(id.contract_rev.as_ref().map_or(0, |s| s.len() as u64))
}

fn revision_bytes(rev: &RevisionRef) -> u64 {
    (rev.session.len() as u64).saturating_add(rev.digest.len() as u64).saturating_add(identity_bytes(&rev.identity))
}

/// Whether the display plan holds this mark: it needs a cap or a piece, and an end mark is no occurrence of one.
fn plan_holds(mark: &PlacedMark) -> bool {
    mark.position.is_some()
        && mark.anchor.is_none()
        && matches!(mark.link, Some(ResolvedLink::Cap(_) | ResolvedLink::Piece(_)))
}

/// Every row and every edge of the record is in exactly one place, and there as the fit has placed it: in the plan, in
/// the free part with a position, or in its list of what has none. The record itself is counted, so nothing that the
/// fit leaves out can go unnoticed, and the edges of the fit itself, which [`ViewPublication::layout`] shows, are held
/// against it as well.
fn check_partition(
    resolved: &ResolvedColumns,
    fitted: &FittedView,
    plan: &DisplayPlan,
    free: &FreeGeometry,
    inspections: &[RowInspection],
) -> Result<(), ViewRefusal> {
    let bits = |p: [f32; 2]| p.map(f32::to_bits);
    let mut rows: Vec<_> = free.marks.iter().map(|m| (m.row, None, Some(bits(m.position)))).collect();
    rows.extend(free.ends.iter().map(|m| (m.row, Some(m.anchor), Some(bits(m.position)))));
    rows.extend(free.unplaced.rows.iter().map(|r| (r.row, None, None)));
    let placed = |e: &ClippedEdge| ([e.from_row, e.to_row], Some((bits(e.start), bits(e.end))));
    let unplaced = |&edge: &[usize; 2]| (edge, None);
    let mut edges: Vec<_> = free.edges.iter().map(placed).chain(free.unplaced.edges.iter().map(unplaced)).collect();
    let mut drawn: Vec<_> = fitted.edges.iter().map(placed).chain(fitted.edges_unplaced.iter().map(unplaced)).collect();

    let row_of: BTreeMap<_, _> = inspections.iter().filter_map(|i| Some((i.instance?, i.row))).collect();
    let lost = || ViewRefusal::new(RefusalKind::InvalidPublication, "a plan mark or edge names no row");
    for primitive in &plan.primitives {
        let Primitive::Layout(sheet) = primitive else { continue };
        let (coords, ends) = (sheet.positions.as_f32(), sheet.edges.as_ref().map_or(Vec::new(), Array::as_u32));
        let held = sheet.instances.iter().zip(coords.chunks_exact(2));
        let held = held.map(|(id, xy)| row_of.get(id).map(|&row| (row, bits([xy[0], xy[1]]))));
        let held: Vec<_> = held.collect::<Option<_>>().ok_or_else(lost)?;
        rows.extend(held.iter().map(|&(row, at)| (row, None, Some(at))));
        for pair in ends.chunks_exact(2) {
            let end = |i: u32| held.get(i as usize).copied().ok_or_else(lost);
            let ((from, start), (to, stop)) = (end(pair[0])?, end(pair[1])?);
            edges.push(([from, to], Some((start, stop))));
        }
    }

    let place = |row: usize| fitted.marks.get(row).and_then(|m| m.position).map(bits);
    let anchor = |row: usize| fitted.marks.get(row).and_then(|m| m.anchor);
    let mut published: Vec<_> = resolved.rows.iter().map(|r| (r.index, anchor(r.index), place(r.index))).collect();
    let draws_edges = resolved.layout != ViewLayout::Table;
    let ends = |[a, b]: [usize; 2]| place(a).zip(place(b)).filter(|_| draws_edges);
    let mut joined: Vec<_> = resolved.edges.iter().map(|&edge| (edge, ends(edge))).collect();
    rows.sort_unstable();
    published.sort_unstable();
    edges.sort_unstable();
    drawn.sort_unstable();
    joined.sort_unstable();
    for (what, whole) in [("row", rows == published), ("edge", edges == joined && drawn == joined)] {
        if !whole {
            return Err(ViewRefusal::new(
                RefusalKind::InvalidPublication,
                format!("the drawing does not hold each {what} of the record exactly once and in its place"),
            ));
        }
    }
    Ok(())
}

fn preflight_publication_budget(
    base: &RevisionRef,
    resolved: &ResolvedColumns,
    fitted: &FittedView,
    origin: &SourceOrigin,
    inputs: &PublicationInputs,
    ctx: &Context,
) -> Result<(), ViewRefusal> {
    let ceiling = MAX_PUBLICATION_BYTES.min(ctx.limits.canonical_output_bytes);
    let over = |asked| display_limit_refusal("canonical_publication_bytes", asked, ceiling);
    let source_bytes: u64 = origin
        .sources
        .values()
        .try_fold(0u64, |acc, b| acc.checked_add(b.len() as u64))
        .ok_or_else(|| over(u64::MAX))?;
    let rev_bytes = revision_bytes(base).saturating_mul(4);
    let subj_bytes = match &inputs.subject {
        Some(StateRef::Snapshot(r)) => revision_bytes(r),
        Some(StateRef::Derived(d)) => (d.digest.len() as u64).saturating_add(identity_bytes(&d.identity)),
        None => revision_bytes(base),
    };
    let link_bytes: u64 = match &origin.link {
        SourceLink::Range { digest, .. } => digest.len() as u64 + 32,
        SourceLink::Missing { digest, reason } => (digest.len() as u64).saturating_add(reason.len() as u64) + 32,
    };
    let linked = fitted.marks.iter().filter(|m| plan_holds(m)).count() as u64;
    // The free part has at least `[0,0.5,0.5],` for a mark, as many bytes for a row without a position,
    // `[0,1,0.5,0.5,0.5,0.5],` for an edge and `[0,1],` for one without a place.
    let in_plan = |row: usize| fitted.marks.get(row).is_some_and(plan_holds);
    let free_rows = fitted.marks.iter().filter(|m| !plan_holds(m)).count() as u64;
    let free_edges = fitted.edges.iter().filter(|e| !in_plan(e.from_row) || !in_plan(e.to_row)).count() as u64;
    let free_bytes = 12 * free_rows + 22 * free_edges + 6 * fitted.edges_unplaced.len() as u64;
    let dep_bytes: u64 = inputs.extra_dependencies.iter().map(|(k, v)| (k.len() + v.len() + 8) as u64).sum();
    let est = source_bytes
        .checked_add(rev_bytes)
        .and_then(|v| v.checked_add(subj_bytes))
        .and_then(|v| v.checked_add(resolved.canonical_bytes.len() as u64))
        .and_then(|v| v.checked_add(linked.checked_mul(link_bytes)?))
        .and_then(|v| v.checked_add(dep_bytes))
        .and_then(|v| v.checked_add(free_bytes))
        .ok_or_else(|| over(u64::MAX))?;
    if est > ceiling {
        return Err(over(est));
    }
    Ok(())
}

fn encode_view_envelope(resolved: &ResolvedColumns, fitted: &FittedView, origin: &SourceOrigin) -> String {
    let (vp, clip) = (fitted.viewport, &fitted.clip_rect);
    json::object([
        ("v", JsonValue::Int(1)),
        ("layout", JsonValue::String(resolved.layout.as_str().into())),
        ("kind", JsonValue::String(resolved.kind.as_str().into())),
        ("record_digest", JsonValue::String(resolved.record_digest.clone())),
        ("token_table", JsonValue::String(resolved.token_table_digest.clone())),
        ("origin", JsonValue::String(origin.attribution.as_str().into())),
        (
            "viewport",
            JsonValue::Array(vec![
                JsonValue::Int(vp.width.into()),
                JsonValue::Int(vp.height.into()),
                JsonValue::Int(vp.padding.into()),
            ]),
        ),
        (
            "clip",
            JsonValue::Array(vec![
                JsonValue::String(clip.min_x().canonical_text()),
                JsonValue::String(clip.max_x().canonical_text()),
                JsonValue::String(clip.min_y().canonical_text()),
                JsonValue::String(clip.max_y().canonical_text()),
            ]),
        ),
        (
            "bounds",
            JsonValue::Array(vec![
                JsonValue::Int(resolved.bounds.caps.into()),
                JsonValue::Int(resolved.bounds.pieces.into()),
            ]),
        ),
    ])
    .canonical()
}

fn assemble_publication(
    target: ViewId,
    base: &RevisionRef,
    ctx: &Context,
    resolved: &ResolvedColumns,
    fitted: &FittedView,
    origin: &SourceOrigin,
    inputs: &PublicationInputs,
) -> Result<(Publication, FreeGeometry, Vec<RowInspection>), ViewRefusal> {
    verify_fitted_matches_resolved(resolved, fitted)?;
    if fitted.has_clipped_edges() {
        return Err(ViewRefusal::new(
            RefusalKind::UnsupportedClippedGeometry,
            "clipped edges are refused until a host panel draws them",
        )
        .in_field("edges"));
    }
    if resolved.token_table_digest != ctx.tokens.digest {
        return Err(ViewRefusal::new(RefusalKind::UnknownToken, "token table digest disagrees with display Context")
            .in_field("ink"));
    }
    for (idx, tok) in resolved.ink.iter().enumerate() {
        if !ctx.tokens.names.contains(tok) {
            return Err(ViewRefusal::new(RefusalKind::UnknownToken, format!("token `{tok}` not in host TokenTable"))
                .in_field("ink")
                .at_row(idx));
        }
    }
    validate_extra_dependencies(&inputs.extra_dependencies)?;
    preflight_publication_budget(base, resolved, fitted, origin, inputs, ctx)?;

    let (mut instances, mut map_entries, mut layout_ids, mut layout_coords) =
        (Vec::new(), BTreeMap::new(), Vec::new(), Vec::new());
    let mut row_to_layout: Vec<Option<u32>> = vec![None; resolved.rows.len()];
    let mut inspections = Vec::with_capacity(resolved.rows.len());
    let mut next_inst = 1u64;
    let mut free = FreeGeometry::default();

    for (row, mark) in resolved.rows.iter().zip(&fitted.marks) {
        let linked = match row.link {
            Some(ResolvedLink::Cap(cap)) => {
                if cap >= MAX_CAPS || cap >= resolved.bounds.caps {
                    return Err(ViewRefusal::new(RefusalKind::InvalidLink, format!("cap {cap} out of range"))
                        .in_field("link")
                        .at_row(row.index));
                }
                Some((ObjectId::Cap(cap), None))
            }
            Some(ResolvedLink::Piece(piece)) => {
                if piece >= MAX_PIECES || piece >= resolved.bounds.pieces {
                    return Err(ViewRefusal::new(RefusalKind::InvalidLink, format!("piece {piece} out of range"))
                        .in_field("link")
                        .at_row(row.index));
                }
                Some((ObjectId::Piece(piece), Some(piece)))
            }
            Some(ResolvedLink::Step(_)) | None => None,
        };
        if mark.position.is_some_and(|p| !p.iter().all(|c| c.is_finite())) {
            return Err(
                ViewRefusal::new(RefusalKind::NonFiniteCoordinate, "non-finite mark position").at_row(row.index)
            );
        }
        let in_plan = linked.zip(mark.position).filter(|_| plan_holds(mark));
        let (instance, node) = if let Some(((object, piece_assoc), [x, y])) = in_plan {
            let id = InstanceId(next_inst);
            next_inst += 1;
            row_to_layout[row.index] = Some(layout_ids.len() as u32);
            layout_ids.push(id);
            layout_coords.extend([x, y]);
            instances.push(DisplayInstance {
                instance: id,
                plan: VIEW_PLAN_ID,
                object: object.clone(),
                primitive: 0,
                piece: piece_assoc,
                interaction: true,
            });
            map_entries.insert(id, MapEntry { object, source: origin.link.clone() });
            (Some(id), None)
        } else {
            match (mark.position, mark.anchor) {
                (Some(position), Some(anchor)) => free.ends.push(EndMark { row: row.index, anchor, position }),
                (Some(position), None) => free.marks.push(FreeMark { row: row.index, position }),
                (None, _) => {
                    let (status, label) = (row.status, row.label.clone());
                    free.unplaced.rows.push(UnplacedRow { row: row.index, status, label });
                }
            }
            (None, Some(ROOT_NODE_ID))
        };
        inspections.push(RowInspection {
            row: row.index,
            instance,
            node,
            link: row.link,
            status: row.status,
            label: row.label.clone(),
            encoding: mark.encoding.clone(),
            exact_fields: row.fields.clone(),
            source_index: 0,
        });
    }

    let mut edge_indices = Vec::new();
    for (idx, edge) in fitted.edges.iter().enumerate() {
        if edge.from_row >= row_to_layout.len() || edge.to_row >= row_to_layout.len() {
            return Err(ViewRefusal::new(RefusalKind::InvalidEdge, "edge index out of bounds")
                .in_field("edges")
                .at_row(idx));
        }
        match (row_to_layout[edge.from_row], row_to_layout[edge.to_row]) {
            (Some(a), Some(b)) => edge_indices.extend([a, b]),
            _ => free.edges.push(edge.clone()),
        }
    }
    free.unplaced.edges = fitted.edges_unplaced.clone();
    let incomplete_rows = resolved.rows.iter().filter(|r| r.status == Some(RowStatus::Incomplete)).count();
    free.coverage = (incomplete_rows > 0).then(|| DrawnCoverage {
        incomplete_rows,
        stated: inputs.extra_dependencies.get(COVERAGE_DEPENDENCY).cloned(),
    });

    let mut primitives = Vec::new();
    if !layout_ids.is_empty() {
        let edges =
            (!edge_indices.is_empty()).then(|| Array::u32s(vec![(edge_indices.len() / 2) as u64, 2], &edge_indices));
        primitives.push(Primitive::Layout(LayoutInput {
            instances: layout_ids,
            positions: Array::f32s(vec![(layout_coords.len() / 2) as u64, 2], &layout_coords),
            edges,
            triangles: None,
            kind: LayoutKind::Sheet,
        }));
    }
    if !resolved.ink.is_empty() {
        let names = resolved.ink.iter().enumerate().map(|(i, tok)| (format!("bucket:{i}"), tok.clone())).collect();
        primitives.push(Primitive::Tokens(TokenInput { table: ctx.tokens.digest.clone(), names }));
    }

    let mut dependencies = BTreeMap::from([
        ("state".into(), base.state.to_string()),
        ("program".into(), origin.link.digest().to_owned()),
        ("record".into(), resolved.record_digest.clone()),
        ("tokens".into(), ctx.tokens.digest.clone()),
    ]);
    dependencies.extend(inputs.extra_dependencies.iter().map(|(k, v)| (k.clone(), v.clone())));

    let plan = DisplayPlan {
        plan: VIEW_PLAN_ID,
        base: base.clone(),
        subject: inputs.subject.clone().unwrap_or_else(|| StateRef::Snapshot(base.clone())),
        derivation: inputs.derivation.clone(),
        reachability: None,
        dimension: ctx.dimension,
        geometry: GeometryBinding { identity: ctx.identity.clone(), digests: ctx.geometry.clone() },
        primitives,
        charts: Vec::new(),
        instances,
        source_map: VIEW_MAP_ID,
        precision: "binary32".into(),
        dependencies,
    };
    check_partition(resolved, fitted, &plan, &free, &inspections)?;
    let map = SourceMap {
        map: VIEW_MAP_ID,
        plan: VIEW_PLAN_ID,
        base: base.clone(),
        sources: vec![origin.link.digest().to_owned()],
        entries: map_entries,
    };
    let record_text = std::str::from_utf8(&resolved.canonical_bytes)
        .map_err(|_| ViewRefusal::new(RefusalKind::NoncanonicalInput, "canonical record is not UTF-8"))?
        .to_owned();
    let mut content = vec![Content::Text(encode_view_envelope(resolved, fitted, origin)), Content::Text(record_text)];
    if !free.is_empty() {
        content.push(Content::Text(free.canonical_text()));
    }
    let root_node = ViewNode {
        node: ROOT_NODE_ID,
        base: base.clone(),
        kind: NodeKind::Container,
        content,
        plans: vec![VIEW_PLAN_ID],
        children: Vec::new(),
        source: Some(origin.link.clone()),
        commands: Vec::new(),
        claims: Vec::new(),
    };
    let publication = Publication {
        target,
        base: base.clone(),
        nodes: vec![root_node],
        plans: vec![plan],
        maps: vec![map],
        sources: origin.sources.clone(),
    };
    Ok((publication, free, inspections))
}

#[allow(clippy::too_many_arguments)]
pub fn build_publication(
    target: ViewId,
    base: &RevisionRef,
    ctx: &Context,
    resolved: &ResolvedColumns,
    fitted: FittedView,
    origin: &SourceOrigin,
    inputs: &PublicationInputs,
) -> Result<ViewPublication, ViewRefusal> {
    let (publication, free, inspections) = assemble_publication(target, base, ctx, resolved, &fitted, origin, inputs)?;
    let validated = validate_display(&publication, ctx).map_err(map_display_error)?;
    if validated.output_bytes > MAX_PUBLICATION_BYTES {
        return Err(display_limit_refusal(
            "canonical_publication_bytes",
            validated.output_bytes,
            MAX_PUBLICATION_BYTES,
        ));
    }
    if validated.nodes.iter().any(|n| n.content.iter().any(|c| !matches!(c, Shown::Program(_)))) {
        return Err(ViewRefusal::new(
            RefusalKind::InvalidEvidenceLabel,
            "script view node must carry program content only",
        ));
    }
    Ok(ViewPublication {
        publication,
        free,
        validated,
        record_digest: resolved.record_digest.clone(),
        canonical_record: resolved.canonical_bytes.clone(),
        layout: fitted,
        inspections,
        source_link: origin.link.clone(),
        source_attribution: origin.attribution,
        extra_dependencies: inputs.extra_dependencies.clone(),
    })
}

pub fn reconstruct_from_publication(publication: &Publication, ctx: &Context) -> Result<ViewPublication, ViewRefusal> {
    let bad = |msg| ViewRefusal::new(RefusalKind::InvalidPublication, msg);
    let admitted = validate_display(publication, ctx).map_err(map_display_error)?;
    if admitted.output_bytes > MAX_PUBLICATION_BYTES {
        return Err(display_limit_refusal("canonical_publication_bytes", admitted.output_bytes, MAX_PUBLICATION_BYTES));
    }
    let root = publication.nodes.iter().find(|n| n.node == ROOT_NODE_ID).ok_or_else(|| bad("missing root node"))?;
    // The free part, where there is one, is made anew from the record and compared with the rest of the publication.
    let [Content::Text(env_str), Content::Text(canon_str), ..] = root.content.as_slice() else {
        return Err(bad("root node must carry canonical envelope and record"));
    };
    let source_link = root.source.clone().ok_or_else(|| bad("root node lacks source link"))?;
    let env = json::parse(env_str.as_bytes()).map_err(|_| bad("malformed view envelope JSON"))?;
    let get_arr = |key: &str, len: usize| -> Result<&[JsonValue], ViewRefusal> {
        env.get(key)
            .and_then(JsonValue::as_array)
            .filter(|a| a.len() == len)
            .ok_or_else(|| bad("malformed envelope field"))
    };
    let get_u32 = |arr: &[JsonValue], i: usize| -> Result<u32, ViewRefusal> {
        arr[i].as_i64().and_then(|n| u32::try_from(n).ok()).ok_or_else(|| bad("invalid envelope integer"))
    };
    let vp_arr = get_arr("viewport", 3)?;
    let viewport = Viewport::new(get_u32(vp_arr, 0)?, get_u32(vp_arr, 1)?, get_u32(vp_arr, 2)?)?;
    let clip_arr = get_arr("clip", 4)?;
    let clip_num =
        |i: usize| parse_exact_canonical_str(clip_arr[i].as_str().ok_or_else(|| bad("invalid clip"))?, "clip");
    let clip_rect = ExactRect::new(clip_num(0)?, clip_num(1)?, clip_num(2)?, clip_num(3)?)?;
    let bounds_arr = get_arr("bounds", 2)?;
    let bounds = SubjectBounds { caps: get_u32(bounds_arr, 0)?, pieces: get_u32(bounds_arr, 1)? };

    let resolved = resolve_columns(&validate_record(decode_canonical(canon_str.as_bytes())?, &bounds, &ctx.tokens)?)?;
    let fitted = fit_clipped(&resolved, viewport, &clip_rect)?;
    let plan = publication.plans.first().ok_or_else(|| bad("publication lacks DisplayPlan"))?;
    let extra_dependencies = plan
        .dependencies
        .iter()
        .filter(|(k, _)| !RESERVED_DEPENDENCY_KEYS.contains(&k.as_str()))
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect();
    let word = env.get("origin").and_then(JsonValue::as_str);
    let attribution = SourceAttribution::ALL
        .into_iter()
        .find(|a| Some(a.as_str()) == word)
        .filter(|a| (*a == SourceAttribution::Missing) == matches!(source_link, SourceLink::Missing { .. }))
        .ok_or_else(|| bad("the origin's kind is unknown or disagrees with the source link"))?;
    let origin = SourceOrigin { link: source_link, sources: publication.sources.clone(), attribution };
    origin.validate()?;
    let inputs = PublicationInputs {
        subject: Some(plan.subject.clone()),
        derivation: plan.derivation.clone(),
        extra_dependencies,
    };

    let (rebuilt_pub, free, inspections) =
        assemble_publication(publication.target, &publication.base, ctx, &resolved, &fitted, &origin, &inputs)?;
    if rebuilt_pub != *publication {
        return Err(bad("reconstructed publication differs from admitted publication"));
    }
    Ok(ViewPublication {
        publication: rebuilt_pub,
        free,
        validated: admitted,
        record_digest: resolved.record_digest.clone(),
        canonical_record: resolved.canonical_bytes.clone(),
        layout: fitted,
        inspections,
        source_link: origin.link,
        source_attribution: origin.attribution,
        extra_dependencies: inputs.extra_dependencies,
    })
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use c600_display::produce::{fixture_context, revision, GeometryInput};
    use c600_display::validate::LimitProfile;
    use c600_kernel::Kernel;
    use c600_run::value::Value;

    use super::super::layout::fit;
    use super::super::record::{chart_token_table, decode, record_value, RefusalKind};
    use super::*;

    fn env() -> (Context, RevisionRef) {
        let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../assets");
        let geometry = GeometryInput::load(&assets).unwrap();
        let base = revision(&geometry.identity, 1, &Kernel::load(&assets).unwrap().solved());
        let mut ctx = fixture_context(&geometry, LimitProfile::uniform("publication-test/1", 1 << 30));
        ctx.tokens = chart_token_table();
        (ctx, base)
    }

    /// Two pieces with an edge between them, a junction with an edge to the first, an end mark on the second, and a
    /// blocked row that the junction leads to.
    fn drawn() -> (ResolvedColumns, FittedView) {
        let list = |n: &[i64]| Value::list(n.iter().map(|&n| Value::int(n)).collect());
        let row = |piece: &[i64], status: &str, x: &[i64]| {
            let cells = [("piece", list(piece)), ("status", Value::text(status)), ("x", list(x))];
            Value::record(cells.to_vec())
        };
        let rows = vec![
            row(&[1], "admissible", &[0]),
            row(&[2], "admissible", &[1]),
            row(&[], "admissible", &[2]),
            row(&[], "incomplete", &[]),
            row(&[], "blocked", &[]),
        ];
        let edges = vec![list(&[0, 1]), list(&[2, 0]), list(&[1, 3]), list(&[2, 4])];
        let none = Vec::new;
        let record = record_value(
            Value::int(1),
            "xy",
            "piece",
            "x",
            "x",
            "",
            "",
            "",
            "piece",
            "status",
            none(),
            vec![],
            none(),
            rows,
            edges,
        );
        let tokens = chart_token_table();
        let raw = decode(&record).unwrap();
        let resolved = resolve_columns(&validate_record(raw, &SubjectBounds::default(), &tokens).unwrap()).unwrap();
        let fitted = fit(&resolved, Viewport::new(800, 600, 40).unwrap()).unwrap();
        (resolved, fitted)
    }

    /// Each row and each edge of the record is in one place, once: a drawing that lacks one, has one twice or has it
    /// elsewhere is refused, also when the fit is what lacks it.
    #[test]
    fn a_row_or_an_edge_that_is_not_in_exactly_one_place_is_refused() {
        let ((ctx, base), (resolved, fitted)) = (env(), drawn());
        let origin = SourceOrigin::missing(sha256_hex(b"partition"), "test").unwrap();
        let inputs = PublicationInputs::default();
        let (publication, free, inspections) =
            assemble_publication(ViewId(1), &base, &ctx, &resolved, &fitted, &origin, &inputs).unwrap();
        let plan = &publication.plans[0];
        assert_eq!((plan.instances.len(), free.marks.len(), free.edges.len(), free.ends.len()), (2, 1, 2, 1));
        assert_eq!((free.unplaced.rows.len(), free.unplaced.edges.as_slice()), (1, [[2, 4]].as_slice()));
        check_partition(&resolved, &fitted, plan, &free, &inspections).unwrap();

        let whole =
            |what: &str| format!("the drawing does not hold each {what} of the record exactly once and in its place");
        let refused = |what: &str, change: &dyn Fn(&mut FreeGeometry)| {
            let mut free = free.clone();
            change(&mut free);
            let refusal = check_partition(&resolved, &fitted, plan, &free, &inspections).unwrap_err();
            assert_eq!((refusal.kind, refusal.message), (RefusalKind::InvalidPublication, whole(what)));
        };
        refused("row", &|free| free.marks.clear());
        refused("row", &|free| free.ends.clear());
        refused("row", &|free| free.marks.push(free.marks[0].clone()));
        refused("row", &|free| free.marks[0].position[0] += 0.25);
        let in_plan = fitted.marks[0].position.unwrap();
        refused("row", &|free| free.marks.push(FreeMark { row: 0, position: in_plan }));
        refused("row", &|free| {
            let end = free.ends.remove(0);
            free.marks.push(FreeMark { row: end.row, position: end.position });
        });
        refused("edge", &|free| free.edges.clear());
        refused("edge", &|free| free.edges.push(free.edges[0].clone()));
        refused("edge", &|free| free.edges.push(fitted.edges[0].clone()));
        refused("row", &|free| free.unplaced.rows.clear());
        refused("row", &|free| free.unplaced.rows.push(free.unplaced.rows[0].clone()));
        refused("row", &|free| free.unplaced.rows[0].row = 0);
        refused("edge", &|free| free.unplaced.edges.clear());
        refused("edge", &|free| free.unplaced.edges.push([0, 1]));

        // The publication is made only when the check has passed: here the fit moves an edge off its mark, loses one that
        // it has placed, and loses one that it has no place for.
        let torn: [&dyn Fn(&mut FittedView); 3] =
            [&|fit| fit.edges[0].start[0] += 0.25, &|fit| drop(fit.edges.pop()), &|fit| fit.edges_unplaced.clear()];
        for tear in torn {
            let mut fitted = fitted.clone();
            tear(&mut fitted);
            let refusal = build_publication(ViewId(1), &base, &ctx, &resolved, fitted, &origin, &inputs).unwrap_err();
            assert_eq!((refusal.kind, refusal.message), (RefusalKind::InvalidPublication, whole("edge")));
        }
    }
}
