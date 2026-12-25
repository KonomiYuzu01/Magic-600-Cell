//! Publication builder and canonical reconstructor for script-drawn views (V1-05): packages the validated record,
//! viewport, token-table binding, lowered `publish_view` source spans, pinned source bytes and record digest together
//! inside `c600-display`'s [`Publication`] so the complete drawn view can be reconstructed bit-for-bit from the
//! admitted `Publication` alone.
//!
//! Program content uses `NodeKind::Container` / `NodeKind::Object` with `Content::Text`, empty `claims` and empty
//! `commands`: no program content ever claims to be host evidence (`Content::Word` or `Content::State`). Linked
//! canonical objects (`Piece`, `Cap`) receive distinct `InstanceId`s and `SourceMap` entries inside a
//! `Primitive::Layout` (`LayoutKind::Sheet`); abstract steps and unlinked rows stay as program `ViewNode`s with local
//! row indices and never fabricate puzzle `ObjectId`s. Clipped edges are refused with a typed refusal until
//! `c600-display` admits a clipped-segment / local-geometry representation.

#![forbid(unsafe_code)]

use std::collections::BTreeMap;
use std::sync::Arc;

use c600_digest::sha256_hex;
use c600_display::array::Array;
use c600_display::plan::{
    Content, DisplayInstance, DisplayPlan, GeometryBinding, InstanceId, LayoutInput, LayoutKind, Lineage, MapEntry,
    MapId, NodeId, NodeKind, ObjectId, PlanId, Primitive, Publication, RevisionRef, SourceLink, SourceMap, StateRef,
    TokenInput, ViewId, ViewNode,
};
use c600_display::validate::{validate as validate_display, Context, Shown, Validated};
use c600_kernel::json::{self, Value as JsonValue};
use c600_run::value::{parse_integer, parse_ratio, q5_of, Ratio, Value as RunValue};
use c600_syntax::ast::{Block as AstBlock, Expr as AstExpr, ExprKind};
use c600_syntax::{lower, parse, Span};

use super::layout::{fit_clipped, ExactRect, FittedView, ScaleEncoding, Viewport};
use super::record::{
    decode_canonical, resolve_columns, validate as validate_record, CellValue, ExactNumber, RefusalKind,
    ResolvedColumns, ResolvedLink, RowStatus, SubjectBounds, ViewRefusal, MAX_CAPS, MAX_PIECES, MAX_PUBLICATION_BYTES,
};

/// Default plan ID emitted by [`build_publication`].
pub const VIEW_PLAN_ID: PlanId = PlanId(1);
/// Default source map ID emitted by [`build_publication`].
pub const VIEW_MAP_ID: MapId = MapId(1);
/// Root container node ID emitted by [`build_publication`].
pub const ROOT_NODE_ID: NodeId = NodeId(1);

/// Maximum UTF-8 byte length of a [`SourceOrigin::missing`] reason string (prevents metadata amplification).
pub const MAX_SOURCE_MISSING_REASON_BYTES: usize = 256;
/// Maximum number of caller-supplied `input:*` extra dependencies on one publication.
pub const MAX_EXTRA_DEPENDENCIES: usize = 32;
/// Maximum UTF-8 byte length of an extra dependency key.
pub const MAX_DEPENDENCY_KEY_BYTES: usize = 64;
/// Maximum UTF-8 byte length of an extra dependency value.
pub const MAX_DEPENDENCY_VALUE_BYTES: usize = 256;

const RESERVED_DEPENDENCY_KEYS: [&str; 6] = ["state", "program", "record", "tokens", "workspace", "protection"];

fn is_sha256_hex(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// Source linkage and pinned source bytes for a script view publication.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SourceOrigin {
    link: SourceLink,
    sources: BTreeMap<String, Arc<Vec<u8>>>,
}

impl SourceOrigin {
    /// Parses and lowers `source_bytes`, locating the producing `publish_view` call inside `module::entry` and pinning
    /// the exact source bytes under their SHA-256 digest (RM.10).
    ///
    /// When `module::entry` contains more than one static `publish_view` site (e.g. across match arms or closures),
    /// this does NOT guess the first branch; it falls back honestly to the declaration-level span. Use
    /// [`SourceOrigin::from_source_at_path`] when the runtime supplies the executed expression path.
    pub fn from_source(source_bytes: &[u8], module: &str, entry: &str) -> Result<SourceOrigin, ViewRefusal> {
        let digest = sha256_hex(source_bytes);
        let parsed = parse(source_bytes);
        if !parsed.diagnostics.is_empty() || !parsed.holes.is_empty() {
            return Err(ViewRefusal::new(
                RefusalKind::InvalidSource,
                "source has syntax diagnostics or recovery holes",
            ));
        }
        let lowered = lower(std::slice::from_ref(&parsed))
            .map_err(|e| ViewRefusal::new(RefusalKind::InvalidSource, format!("source failed lowering: {e}")))?;
        let source_map = lowered.source(module).filter(|m| m.digest == digest).ok_or_else(|| {
            ViewRefusal::new(RefusalKind::InvalidSource, format!("no lowered source map for module `{module}`"))
        })?;
        let decl = parsed.declarations().find(|d| d.name.text == entry).ok_or_else(|| {
            ViewRefusal::new(RefusalKind::InvalidSource, format!("entry `{module}.{entry}` not found"))
        })?;

        let mut publish_spans = Vec::new();
        collect_publish_views_in_block(&decl.body, &mut publish_spans);

        let span = if publish_spans.len() == 1 {
            let unique = publish_spans[0];
            let mapped_ok = source_map
                .paths
                .get(entry)
                .is_some_and(|paths| paths.values().any(|mapped| mapped.start == unique.start && mapped.end == unique.end));
            if mapped_ok {
                Some(unique)
            } else {
                source_map.declarations.get(entry).copied()
            }
        } else {
            // 0 or >= 2 static publish_view sites: declaration-level span is honest and never guesses a branch.
            source_map.declarations.get(entry).copied()
        }
        .ok_or_else(|| {
            ViewRefusal::new(RefusalKind::InvalidSource, "no lowered span for publish_view or entry declaration")
        })?;

        let link = SourceLink::Range { digest: digest.clone(), start: span.start as u64, end: span.end as u64 };
        let sources = BTreeMap::from([(digest, Arc::new(source_bytes.to_vec()))]);
        Ok(SourceOrigin { link, sources })
    }

    /// Parses and lowers `source_bytes`, selecting the exact lowered expression span at `expr_path` inside
    /// `module::entry` (as supplied by the runtime when a multi-branch script executed a specific `publish_view` site).
    pub fn from_source_at_path(
        source_bytes: &[u8],
        module: &str,
        entry: &str,
        expr_path: &str,
    ) -> Result<SourceOrigin, ViewRefusal> {
        let digest = sha256_hex(source_bytes);
        let parsed = parse(source_bytes);
        if !parsed.diagnostics.is_empty() || !parsed.holes.is_empty() {
            return Err(ViewRefusal::new(
                RefusalKind::InvalidSource,
                "source has syntax diagnostics or recovery holes",
            ));
        }
        let lowered = lower(std::slice::from_ref(&parsed))
            .map_err(|e| ViewRefusal::new(RefusalKind::InvalidSource, format!("source failed lowering: {e}")))?;
        let source_map = lowered.source(module).filter(|m| m.digest == digest).ok_or_else(|| {
            ViewRefusal::new(RefusalKind::InvalidSource, format!("no lowered source map for module `{module}`"))
        })?;
        let decl = parsed.declarations().find(|d| d.name.text == entry).ok_or_else(|| {
            ViewRefusal::new(RefusalKind::InvalidSource, format!("entry `{module}.{entry}` not found"))
        })?;
        let span = source_map.span(entry, expr_path).ok_or_else(|| {
            ViewRefusal::new(
                RefusalKind::InvalidSource,
                format!("no lowered source-map span at path `{expr_path}` in `{module}.{entry}`"),
            )
        })?;
        let mut publish_spans = Vec::new();
        collect_publish_views_in_block(&decl.body, &mut publish_spans);
        if !publish_spans.iter().any(|s| s.start == span.start && s.end == span.end) {
            return Err(ViewRefusal::new(
                RefusalKind::InvalidSource,
                format!("lowered path `{expr_path}` in `{module}.{entry}` is not a publish_view call"),
            ));
        }
        let link = SourceLink::Range { digest: digest.clone(), start: span.start as u64, end: span.end as u64 };
        let sources = BTreeMap::from([(digest, Arc::new(source_bytes.to_vec()))]);
        Ok(SourceOrigin { link, sources })
    }

    /// Explicit missing-source linkage (RM.10) when source bytes are unavailable. Validates digest shape and bounds
    /// `reason` so host metadata cannot multiply into oversized allocations.
    pub fn missing(digest: impl Into<String>, reason: impl Into<String>) -> Result<SourceOrigin, ViewRefusal> {
        let digest = digest.into();
        let reason = reason.into();
        if !is_sha256_hex(&digest) {
            return Err(ViewRefusal::new(
                RefusalKind::InvalidSource,
                "missing-source digest must be 64 lowercase hex characters",
            )
            .in_field("source"));
        }
        if reason.is_empty() {
            return Err(ViewRefusal::new(RefusalKind::InvalidSource, "missing-source reason must be non-empty")
                .in_field("source"));
        }
        if reason.len() > MAX_SOURCE_MISSING_REASON_BYTES {
            return Err(ViewRefusal::new(
                RefusalKind::LimitExceeded,
                format!(
                    "missing-source reason is {} bytes, above {MAX_SOURCE_MISSING_REASON_BYTES}",
                    reason.len()
                ),
            )
            .in_field("source")
            .over_limit("source_missing_reason_bytes", reason.len() as u64, MAX_SOURCE_MISSING_REASON_BYTES as u64));
        }
        if reason.chars().any(char::is_control) {
            return Err(ViewRefusal::new(
                RefusalKind::InvalidControlChar,
                "control characters are refused in missing-source reason",
            )
            .in_field("source"));
        }
        Ok(SourceOrigin { link: SourceLink::Missing { digest, reason }, sources: BTreeMap::new() })
    }

    /// Constructs a [`SourceOrigin`] from explicit pinned bytes and an explicit [`SourceLink`] (validated by
    /// `c600-display` when published).
    pub fn from_pinned_bytes(bytes: Vec<u8>, start: u64, end: u64) -> Result<SourceOrigin, ViewRefusal> {
        if start > end || end > bytes.len() as u64 {
            return Err(ViewRefusal::new(RefusalKind::InvalidSource, "source range exceeds pinned source bytes")
                .in_field("source"));
        }
        let digest = sha256_hex(&bytes);
        let link = SourceLink::Range { digest: digest.clone(), start, end };
        let sources = BTreeMap::from([(digest, Arc::new(bytes))]);
        Ok(SourceOrigin { link, sources })
    }

    pub fn link(&self) -> &SourceLink {
        &self.link
    }

    pub fn sources(&self) -> &BTreeMap<String, Arc<Vec<u8>>> {
        &self.sources
    }
}

fn collect_publish_views_in_block(block: &AstBlock, out: &mut Vec<Span>) {
    for stmt in &block.lets {
        collect_publish_views_in_expr(&stmt.value, out);
    }
    collect_publish_views_in_expr(&block.result, out);
}

fn collect_publish_views_in_expr(expr: &AstExpr, out: &mut Vec<Span>) {
    match &expr.kind {
        ExprKind::Call { callee, args, .. } => {
            if matches!(&callee.kind, ExprKind::Name(name) if name == "publish_view") {
                out.push(expr.loc.0);
            }
            collect_publish_views_in_expr(callee, out);
            for arg in args {
                collect_publish_views_in_expr(arg, out);
            }
        }
        ExprKind::Field { value, .. } => collect_publish_views_in_expr(value, out),
        ExprKind::Record(fields) => {
            for (_, v) in fields {
                collect_publish_views_in_expr(v, out);
            }
        }
        ExprKind::Closure { body, .. } => collect_publish_views_in_block(body, out),
        ExprKind::Match { scrutinee, arms } => {
            collect_publish_views_in_expr(scrutinee, out);
            for arm in arms {
                collect_publish_views_in_expr(&arm.body, out);
            }
        }
        _ => {}
    }
}

/// Optional metadata pinning comparison inputs, series run/word digests, or derived subject lineage.
#[derive(Clone, Debug, Default)]
pub struct PublicationInputs {
    /// Subject reference; defaults to `StateRef::Snapshot(base)`.
    pub subject: Option<StateRef>,
    /// Optional lineage when `subject` is derived.
    pub derivation: Option<Lineage>,
    /// Extra pinned immutable input dependencies. Every key MUST lie in the `input:` namespace (e.g. `input:a`,
    /// `input:b`, `input:direction`, `input:word`); authoritative keys (`state`, `program`, `record`, `tokens`,
    /// `workspace`, `protection`) are reserved and refused.
    pub extra_dependencies: BTreeMap<String, String>,
}

/// Exact inspection record for one row of a published view.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RowInspection {
    pub row: usize,
    pub instance: Option<InstanceId>,
    pub node: Option<NodeId>,
    pub link: Option<ResolvedLink>,
    pub status: Option<RowStatus>,
    pub label: Option<String>,
    pub encoding: ScaleEncoding,
    /// Exact values of every permitted column in supplied order (never rounded to float; blocked measurements absent).
    pub exact_fields: Vec<(String, CellValue)>,
    pub source: SourceLink,
}

/// Complete admitted view publication bundling `c600-display`'s validated [`Publication`] with exact inspection
/// records, fitted 2D geometry, source spans and canonical record digest. Exposed through immutable accessors so
/// nothing can desynchronize the publication, geometry, inspections or digest after admission.
#[derive(Clone, Debug)]
pub struct ViewPublication {
    pub(crate) publication: Publication,
    pub(crate) validated: Validated,
    pub(crate) record_digest: String,
    pub(crate) canonical_record: Vec<u8>,
    pub(crate) layout: FittedView,
    pub(crate) inspections: Vec<RowInspection>,
    pub(crate) source_link: SourceLink,
    pub(crate) extra_dependencies: BTreeMap<String, String>,
}

impl ViewPublication {
    pub fn publication(&self) -> &Publication {
        &self.publication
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
    pub fn extra_dependencies(&self) -> &BTreeMap<String, String> {
        &self.extra_dependencies
    }
}

fn validate_extra_dependencies(extras: &BTreeMap<String, String>) -> Result<(), ViewRefusal> {
    if extras.len() > MAX_EXTRA_DEPENDENCIES {
        return Err(ViewRefusal::new(
            RefusalKind::LimitExceeded,
            format!("{} extra dependencies exceeds limit {MAX_EXTRA_DEPENDENCIES}", extras.len()),
        )
        .in_field("dependencies")
        .over_limit("extra_dependencies", extras.len() as u64, MAX_EXTRA_DEPENDENCIES as u64));
    }
    for (k, v) in extras {
        if RESERVED_DEPENDENCY_KEYS.contains(&k.as_str()) {
            return Err(ViewRefusal::new(
                RefusalKind::InvalidDependency,
                format!("dependency key `{k}` is reserved for authoritative host bindings"),
            )
            .in_field(k));
        }
        let Some(suffix) = k.strip_prefix("input:") else {
            return Err(ViewRefusal::new(
                RefusalKind::InvalidDependency,
                format!("extra dependency key `{k}` must use the `input:` namespace"),
            )
            .in_field(k));
        };
        if suffix.is_empty() || k.len() > MAX_DEPENDENCY_KEY_BYTES {
            return Err(ViewRefusal::new(
                RefusalKind::InvalidDependency,
                format!("invalid extra dependency key `{k}`"),
            )
            .in_field(k));
        }
        if k.chars().any(char::is_control) || v.chars().any(char::is_control) {
            return Err(ViewRefusal::new(
                RefusalKind::InvalidControlChar,
                "control characters are refused in dependency entries",
            )
            .in_field(k));
        }
        if v.len() > MAX_DEPENDENCY_VALUE_BYTES {
            return Err(ViewRefusal::new(
                RefusalKind::LimitExceeded,
                format!("dependency `{k}` value is {} bytes, above {MAX_DEPENDENCY_VALUE_BYTES}", v.len()),
            )
            .in_field(k)
            .over_limit("dependency_value_bytes", v.len() as u64, MAX_DEPENDENCY_VALUE_BYTES as u64));
        }
    }
    Ok(())
}

fn verify_fitted_matches_resolved(resolved: &ResolvedColumns, fitted: &FittedView) -> Result<(), ViewRefusal> {
    if fitted.record_digest != resolved.record_digest {
        return Err(ViewRefusal::new(
            RefusalKind::LayoutRecordMismatch,
            "fitted layout belongs to a different view record digest",
        ));
    }
    if fitted.token_table_digest != resolved.token_table_digest {
        return Err(ViewRefusal::new(
            RefusalKind::LayoutRecordMismatch,
            "fitted layout was built against a different host token table",
        ));
    }
    if fitted.subject_bounds != resolved.bounds || fitted.layout != resolved.layout {
        return Err(ViewRefusal::new(
            RefusalKind::LayoutRecordMismatch,
            "fitted layout bounds or layout kind disagree with resolved record",
        ));
    }
    if resolved.rows.len() != fitted.marks.len() {
        return Err(ViewRefusal::new(
            RefusalKind::LayoutRecordMismatch,
            format!("fitted layout has {} marks for {} resolved rows", fitted.marks.len(), resolved.rows.len()),
        ));
    }
    for (row, mark) in resolved.rows.iter().zip(&fitted.marks) {
        if mark.row != row.index || mark.link != row.link || mark.status != row.status {
            return Err(ViewRefusal::new(
                RefusalKind::LayoutRecordMismatch,
                "fitted mark identity disagrees with resolved row",
            )
            .at_row(row.index));
        }
    }
    Ok(())
}

/// Checked lower bound on expanded canonical publication bytes BEFORE per-row string cloning (V1A-05).
fn preflight_publication_budget(
    resolved: &ResolvedColumns,
    origin: &SourceOrigin,
    ctx: &Context,
) -> Result<(), ViewRefusal> {
    let ceiling = MAX_PUBLICATION_BYTES.min(ctx.limits.canonical_output_bytes);
    let source_bytes = origin
        .sources
        .values()
        .try_fold(0u64, |acc, b| acc.checked_add(b.len() as u64))
        .ok_or_else(|| {
            ViewRefusal::new(RefusalKind::LimitExceeded, "source byte sum overflow")
                .in_field("publication")
                .over_limit("canonical_publication_bytes", u64::MAX, ceiling)
        })?;
    let link_bytes: u64 = match &origin.link {
        SourceLink::Range { digest, .. } => digest.len() as u64 + 32,
        SourceLink::Missing { digest, reason } => (digest.len() as u64).saturating_add(reason.len() as u64) + 32,
    };
    let n_rows = resolved.rows.len() as u64;
    let per_row_links = n_rows.checked_mul(link_bytes).ok_or_else(|| {
        ViewRefusal::new(RefusalKind::LimitExceeded, "expanded source-link size overflow")
            .in_field("publication")
            .over_limit("canonical_publication_bytes", u64::MAX, ceiling)
    })?;
    let estimated = source_bytes
        .checked_add(resolved.canonical_bytes.len() as u64)
        .and_then(|v| v.checked_add(per_row_links))
        .ok_or_else(|| {
            ViewRefusal::new(RefusalKind::LimitExceeded, "expanded publication size overflow")
                .in_field("publication")
                .over_limit("canonical_publication_bytes", u64::MAX, ceiling)
        })?;
    if estimated > ceiling {
        return Err(ViewRefusal::new(
            RefusalKind::LimitExceeded,
            format!("preflight expanded publication size {estimated} bytes exceeds ceiling {ceiling}"),
        )
        .in_field("publication")
        .over_limit("canonical_publication_bytes", estimated, ceiling));
    }
    Ok(())
}

/// Canonical JSON envelope embedded in the root container `ViewNode` so the entire drawn view is covered by
/// `c600-display`'s canonical digest and resource accounting, and can be reconstructed bit-for-bit from the admitted
/// `Publication` alone.
fn encode_view_envelope(resolved: &ResolvedColumns, fitted: &FittedView) -> String {
    let vp = fitted.viewport;
    let clip = &fitted.clip_rect;
    let obj = json::object([
        ("v", JsonValue::Int(1)),
        ("layout", JsonValue::String(resolved.layout.as_str().to_owned())),
        ("kind", JsonValue::String(resolved.kind.as_str().to_owned())),
        ("record_digest", JsonValue::String(resolved.record_digest.clone())),
        ("token_table", JsonValue::String(resolved.token_table_digest.clone())),
        (
            "viewport",
            JsonValue::Array(vec![
                JsonValue::Int(i64::from(vp.width)),
                JsonValue::Int(i64::from(vp.height)),
                JsonValue::Int(i64::from(vp.padding)),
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
                JsonValue::Int(i64::from(resolved.bounds.caps)),
                JsonValue::Int(i64::from(resolved.bounds.pieces)),
            ]),
        ),
    ]);
    obj.canonical()
}

/// Builds and validates a `c600-display` [`Publication`] together with exact inspection metadata from a resolved
/// record and its bound fitted 2D layout.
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
    // 1. Verify fitted layout belongs to this exact resolved record (V1A-03).
    verify_fitted_matches_resolved(resolved, &fitted)?;

    // 2. Refuse unsupported clipped edges until c600-display admits a clipped-segment primitive (V1A-08).
    if fitted.has_clipped_edges() {
        return Err(ViewRefusal::new(
            RefusalKind::UnsupportedClippedGeometry,
            "c600-display LayoutInput cannot represent clipped edge endpoints without fabricating puzzle ObjectIds",
        )
        .in_field("edges"));
    }

    // 3. Verify host token table binding matches Context::tokens (Wish 1 / TASK.md item 3).
    if resolved.token_table_digest != ctx.tokens.digest {
        return Err(ViewRefusal::new(
            RefusalKind::UnknownToken,
            "record was validated against a different host token table than the display Context",
        )
        .in_field("ink"));
    }
    for (idx, tok) in resolved.ink.iter().enumerate() {
        if !ctx.tokens.names.contains(tok) {
            return Err(ViewRefusal::new(
                RefusalKind::UnknownToken,
                format!("token `{tok}` is not in the display Context's host TokenTable"),
            )
            .in_field("ink")
            .at_row(idx));
        }
    }

    // 4. Validate extra dependencies (no authoritative key collisions; input: namespace only) (V1A-10).
    validate_extra_dependencies(&inputs.extra_dependencies)?;

    // 5. Preflight expanded publication size BEFORE cloning metadata across all rows (V1A-05).
    preflight_publication_budget(resolved, origin, ctx)?;

    let mut instances = Vec::new();
    let mut map_entries = BTreeMap::new();
    let mut layout_instance_ids = Vec::new();
    let mut layout_coords: Vec<f32> = Vec::new();
    let mut row_to_layout_index: Vec<Option<u32>> = vec![None; resolved.rows.len()];
    let mut inspections = Vec::with_capacity(resolved.rows.len());
    let mut program_nodes = Vec::new();

    let mut next_instance: u64 = 1;
    let mut next_node: u64 = ROOT_NODE_ID.0 + 1;

    // Single factored linked-instance / program-node emitter for all rows.
    let mut push_row = |row_idx: usize,
                        linked: Option<(ObjectId, Option<u32>)>,
                        pos: Option<[f32; 2]>|
     -> Result<(Option<InstanceId>, Option<NodeId>), ViewRefusal> {
        if let (Some((object, piece_assoc)), Some([x, y])) = (linked, pos) {
            if !x.is_finite() || !y.is_finite() {
                return Err(ViewRefusal::new(RefusalKind::NonFiniteCoordinate, "non-finite mark position")
                    .at_row(row_idx));
            }
            let id = InstanceId(next_instance);
            next_instance += 1;
            let layout_idx = layout_instance_ids.len() as u32;
            row_to_layout_index[row_idx] = Some(layout_idx);
            layout_instance_ids.push(id);
            layout_coords.push(x);
            layout_coords.push(y);
            instances.push(DisplayInstance {
                instance: id,
                plan: VIEW_PLAN_ID,
                object: object.clone(),
                primitive: 0,
                piece: piece_assoc,
                interaction: true,
            });
            map_entries.insert(id, MapEntry { object, source: origin.link.clone() });
            Ok((Some(id), None))
        } else {
            let nid = NodeId(next_node);
            next_node += 1;
            program_nodes.push(program_row_node(nid, base, row_idx, &origin.link));
            Ok((None, Some(nid)))
        }
    };

    for (row, mark) in resolved.rows.iter().zip(&fitted.marks) {
        let linked = match row.link {
            Some(ResolvedLink::Cap(cap)) => {
                if cap >= MAX_CAPS || cap >= resolved.bounds.caps {
                    return Err(ViewRefusal::new(
                        RefusalKind::InvalidLink,
                        format!("cap ID {cap} is out of range 0..{}", resolved.bounds.caps.min(MAX_CAPS)),
                    )
                    .in_field("link")
                    .at_row(row.index));
                }
                Some((ObjectId::Cap(cap), None))
            }
            Some(ResolvedLink::Piece(piece)) => {
                if piece >= MAX_PIECES || piece >= resolved.bounds.pieces {
                    return Err(ViewRefusal::new(
                        RefusalKind::InvalidLink,
                        format!("piece ID {piece} is out of range 0..{}", resolved.bounds.pieces.min(MAX_PIECES)),
                    )
                    .in_field("link")
                    .at_row(row.index));
                }
                Some((ObjectId::Piece(piece), Some(piece)))
            }
            Some(ResolvedLink::Step(_)) | None => None,
        };
        let (instance_id, node_id) = push_row(row.index, linked, mark.position)?;

        inspections.push(RowInspection {
            row: row.index,
            instance: instance_id,
            node: node_id,
            link: row.link,
            status: row.status,
            label: row.label.clone(),
            encoding: mark.encoding.clone(),
            exact_fields: row.fields.clone(),
            source: origin.link.clone(),
        });
    }

    let mut primitives = Vec::new();
    if !layout_instance_ids.is_empty() {
        let mut edge_indices: Vec<u32> = Vec::new();
        for (edge_idx, edge) in fitted.edges.iter().enumerate() {
            let a = row_to_layout_index.get(edge.from_row).copied().flatten();
            let b = row_to_layout_index.get(edge.to_row).copied().flatten();
            if edge.from_row >= row_to_layout_index.len() || edge.to_row >= row_to_layout_index.len() {
                return Err(ViewRefusal::new(RefusalKind::InvalidEdge, "edge index out of bounds")
                    .in_field("edges")
                    .at_row(edge_idx));
            }
            if let (Some(ai), Some(bi)) = (a, b) {
                edge_indices.push(ai);
                edge_indices.push(bi);
            }
        }
        let edges = if edge_indices.is_empty() {
            None
        } else {
            Some(Array::u32s(vec![(edge_indices.len() / 2) as u64, 2], &edge_indices))
        };
        let positions = Array::f32s(vec![layout_instance_ids.len() as u64, 2], &layout_coords);
        primitives.push(Primitive::Layout(LayoutInput {
            instances: layout_instance_ids,
            positions,
            edges,
            triangles: None,
            kind: LayoutKind::Sheet,
        }));
    }

    if !resolved.ink.is_empty() {
        let names: Vec<(String, String)> = resolved
            .ink
            .iter()
            .enumerate()
            .map(|(i, tok)| (format!("bucket:{i}"), tok.clone()))
            .collect();
        primitives.push(Primitive::Tokens(TokenInput { table: ctx.tokens.digest.clone(), names }));
    }

    let mut dependencies = BTreeMap::new();
    dependencies.insert("state".to_owned(), base.state.to_string());
    dependencies.insert("program".to_owned(), origin.link.digest().to_owned());
    dependencies.insert("record".to_owned(), resolved.record_digest.clone());
    dependencies.insert("tokens".to_owned(), ctx.tokens.digest.clone());
    for (k, v) in &inputs.extra_dependencies {
        dependencies.insert(k.clone(), v.clone());
    }

    let subject = inputs.subject.clone().unwrap_or_else(|| StateRef::Snapshot(base.clone()));
    let plan = DisplayPlan {
        plan: VIEW_PLAN_ID,
        base: base.clone(),
        subject,
        derivation: inputs.derivation.clone(),
        reachability: None,
        dimension: ctx.dimension,
        geometry: GeometryBinding { identity: ctx.identity.clone(), digests: ctx.geometry.clone() },
        primitives,
        charts: Vec::new(),
        instances,
        source_map: VIEW_MAP_ID,
        precision: "binary32".to_owned(),
        dependencies,
    };

    let map = SourceMap {
        map: VIEW_MAP_ID,
        plan: VIEW_PLAN_ID,
        base: base.clone(),
        sources: vec![origin.link.digest().to_owned()],
        entries: map_entries,
    };

    let children: Vec<NodeId> = program_nodes.iter().map(|n| n.node).collect();
    let envelope = encode_view_envelope(resolved, &fitted);
    let canonical_record_text = std::str::from_utf8(&resolved.canonical_bytes)
        .map_err(|_| ViewRefusal::new(RefusalKind::NoncanonicalInput, "canonical record is not UTF-8"))?
        .to_owned();
    let root_node = ViewNode {
        node: ROOT_NODE_ID,
        base: base.clone(),
        kind: NodeKind::Container,
        content: vec![Content::Text(envelope), Content::Text(canonical_record_text)],
        plans: vec![VIEW_PLAN_ID],
        children,
        source: Some(origin.link.clone()),
        commands: Vec::new(),
        claims: Vec::new(),
    };

    let mut nodes = Vec::with_capacity(1 + program_nodes.len());
    nodes.push(root_node);
    nodes.extend(program_nodes);

    let publication = Publication {
        target,
        base: base.clone(),
        nodes,
        plans: vec![plan],
        maps: vec![map],
        sources: origin.sources.clone(),
    };

    let validated = validate_display(&publication, ctx).map_err(|err| {
        ViewRefusal::new(RefusalKind::DisplayRejected, format!("c600-display rejected publication: {err}"))
    })?;

    if validated.output_bytes > MAX_PUBLICATION_BYTES {
        return Err(ViewRefusal::new(
            RefusalKind::LimitExceeded,
            format!(
                "canonical expanded publication is {} bytes, above {MAX_PUBLICATION_BYTES}",
                validated.output_bytes
            ),
        )
        .in_field("publication")
        .over_limit("canonical_publication_bytes", validated.output_bytes, MAX_PUBLICATION_BYTES));
    }

    for shown_node in &validated.nodes {
        for item in &shown_node.content {
            if !matches!(item, Shown::Program(_)) {
                return Err(ViewRefusal::new(
                    RefusalKind::InvalidEvidenceLabel,
                    "script view node must carry program content only",
                ));
            }
        }
    }

    Ok(ViewPublication {
        publication,
        validated,
        record_digest: resolved.record_digest.clone(),
        canonical_record: resolved.canonical_bytes.clone(),
        layout: fitted,
        inspections,
        source_link: origin.link.clone(),
        extra_dependencies: inputs.extra_dependencies.clone(),
    })
}

fn parse_exact_canonical_str(text: &str, field: &str) -> Result<ExactNumber, ViewRefusal> {
    let parsed = json::parse(text.as_bytes())
        .map_err(|_| ViewRefusal::new(RefusalKind::InvalidPublication, "malformed exact number in envelope").in_field(field))?;
    let Some(obj) = parsed.as_object() else {
        return Err(ViewRefusal::new(RefusalKind::InvalidPublication, "expected exact wrapper in envelope").in_field(field));
    };
    let val = if let Some(JsonValue::String(n)) = obj.get("int") {
        let parsed = parse_integer(n)
            .ok_or_else(|| ViewRefusal::new(RefusalKind::InvalidPublication, "bad int in envelope").in_field(field))?;
        RunValue::int(parsed)
    } else if let Some(JsonValue::Array(parts)) = obj.get("rat") {
        let [JsonValue::String(num), JsonValue::String(den)] = parts.as_slice() else {
            return Err(ViewRefusal::new(RefusalKind::InvalidPublication, "bad rat in envelope").in_field(field));
        };
        let (n, d) = parse_ratio(num, den)
            .ok_or_else(|| ViewRefusal::new(RefusalKind::InvalidPublication, "bad rat parts").in_field(field))?;
        RunValue::Rat(Arc::new(Ratio::new(n, d)))
    } else if let Some(JsonValue::Array(parts)) = obj.get("q5") {
        let [JsonValue::String(a), JsonValue::String(b), JsonValue::String(d)] = parts.as_slice() else {
            return Err(ViewRefusal::new(RefusalKind::InvalidPublication, "bad q5 in envelope").in_field(field));
        };
        let a = parse_integer(a)
            .ok_or_else(|| ViewRefusal::new(RefusalKind::InvalidPublication, "bad q5 a").in_field(field))?;
        let b = parse_integer(b)
            .ok_or_else(|| ViewRefusal::new(RefusalKind::InvalidPublication, "bad q5 b").in_field(field))?;
        let d = parse_integer(d)
            .ok_or_else(|| ViewRefusal::new(RefusalKind::InvalidPublication, "bad q5 d").in_field(field))?;
        q5_of(&RunValue::int(a), &RunValue::int(b), &RunValue::int(d))
            .ok_or_else(|| ViewRefusal::new(RefusalKind::InvalidPublication, "zero q5 denom").in_field(field))?
    } else {
        return Err(ViewRefusal::new(RefusalKind::InvalidPublication, "unknown exact wrapper in envelope").in_field(field));
    };
    ExactNumber::from_value(&val, field, None)
}

/// Reconstructs the entire drawn [`ViewPublication`] (canonical record, exact inspection values, fitted 2D geometry,
/// styles, labels, table rows and display publication) bit-for-bit from an admitted `c600-display` [`Publication`]
/// alone (V1A-02). Refuses any publication whose embedded record, geometry, tokens or digest disagree.
pub fn reconstruct_from_publication(publication: &Publication, ctx: &Context) -> Result<ViewPublication, ViewRefusal> {
    let admitted = validate_display(publication, ctx).map_err(|err| {
        ViewRefusal::new(RefusalKind::DisplayRejected, format!("c600-display rejected publication: {err}"))
    })?;
    if admitted.output_bytes > MAX_PUBLICATION_BYTES {
        return Err(ViewRefusal::new(
            RefusalKind::LimitExceeded,
            format!("publication is {} bytes, above {MAX_PUBLICATION_BYTES}", admitted.output_bytes),
        )
        .in_field("publication")
        .over_limit("canonical_publication_bytes", admitted.output_bytes, MAX_PUBLICATION_BYTES));
    }

    let root = publication.nodes.iter().find(|n| n.node == ROOT_NODE_ID).ok_or_else(|| {
        ViewRefusal::new(RefusalKind::InvalidPublication, "publication lacks root container node")
    })?;
    let [Content::Text(envelope_str), Content::Text(canonical_str)] = root.content.as_slice() else {
        return Err(ViewRefusal::new(
            RefusalKind::InvalidPublication,
            "root node must carry canonical view envelope and canonical record",
        ));
    };
    let Some(source_link) = root.source.clone() else {
        return Err(ViewRefusal::new(RefusalKind::InvalidPublication, "root node lacks source link"));
    };

    let env = json::parse(envelope_str.as_bytes())
        .map_err(|_| ViewRefusal::new(RefusalKind::InvalidPublication, "malformed view envelope JSON"))?;
    let vp_arr = env
        .get("viewport")
        .and_then(JsonValue::as_array)
        .ok_or_else(|| ViewRefusal::new(RefusalKind::InvalidPublication, "envelope lacks viewport"))?;
    if vp_arr.len() != 3 {
        return Err(ViewRefusal::new(RefusalKind::InvalidPublication, "envelope viewport must have 3 elements"));
    }
    let vp_u32 = |idx: usize| -> Result<u32, ViewRefusal> {
        vp_arr[idx]
            .as_i64()
            .and_then(|n| u32::try_from(n).ok())
            .ok_or_else(|| ViewRefusal::new(RefusalKind::InvalidPublication, "invalid viewport integer"))
    };
    let viewport = Viewport::new(vp_u32(0)?, vp_u32(1)?, vp_u32(2)?)?;

    let clip_arr = env
        .get("clip")
        .and_then(JsonValue::as_array)
        .ok_or_else(|| ViewRefusal::new(RefusalKind::InvalidPublication, "envelope lacks clip"))?;
    if clip_arr.len() != 4 {
        return Err(ViewRefusal::new(RefusalKind::InvalidPublication, "envelope clip must have 4 elements"));
    }
    let clip_str = |idx: usize| -> Result<&str, ViewRefusal> {
        clip_arr[idx]
            .as_str()
            .ok_or_else(|| ViewRefusal::new(RefusalKind::InvalidPublication, "invalid clip component"))
    };
    let clip_rect = ExactRect::new(
        parse_exact_canonical_str(clip_str(0)?, "clip")?,
        parse_exact_canonical_str(clip_str(1)?, "clip")?,
        parse_exact_canonical_str(clip_str(2)?, "clip")?,
        parse_exact_canonical_str(clip_str(3)?, "clip")?,
    )?;

    let bounds_arr = env
        .get("bounds")
        .and_then(JsonValue::as_array)
        .ok_or_else(|| ViewRefusal::new(RefusalKind::InvalidPublication, "envelope lacks bounds"))?;
    if bounds_arr.len() != 2 {
        return Err(ViewRefusal::new(RefusalKind::InvalidPublication, "envelope bounds must have 2 elements"));
    }
    let bounds = SubjectBounds {
        caps: bounds_arr[0]
            .as_i64()
            .and_then(|n| u32::try_from(n).ok())
            .ok_or_else(|| ViewRefusal::new(RefusalKind::InvalidPublication, "invalid caps bound"))?,
        pieces: bounds_arr[1]
            .as_i64()
            .and_then(|n| u32::try_from(n).ok())
            .ok_or_else(|| ViewRefusal::new(RefusalKind::InvalidPublication, "invalid pieces bound"))?,
    };

    let raw = decode_canonical(canonical_str.as_bytes())?;
    let validated = validate_record(raw, &bounds, &ctx.tokens)?;
    let resolved = resolve_columns(&validated)?;
    let fitted = fit_clipped(&resolved, viewport, &clip_rect)?;

    let plan = publication
        .plans
        .first()
        .ok_or_else(|| ViewRefusal::new(RefusalKind::InvalidPublication, "publication lacks a DisplayPlan"))?;
    let mut extra_dependencies = BTreeMap::new();
    for (k, v) in &plan.dependencies {
        if !RESERVED_DEPENDENCY_KEYS.contains(&k.as_str()) {
            extra_dependencies.insert(k.clone(), v.clone());
        }
    }
    let origin = SourceOrigin { link: source_link, sources: publication.sources.clone() };
    let inputs = PublicationInputs {
        subject: Some(plan.subject.clone()),
        derivation: plan.derivation.clone(),
        extra_dependencies,
    };

    let rebuilt = build_publication(publication.target, &publication.base, ctx, &resolved, fitted, &origin, &inputs)?;
    if rebuilt.validated.digest != admitted.digest || rebuilt.publication != *publication {
        return Err(ViewRefusal::new(
            RefusalKind::InvalidPublication,
            "reconstructed view publication differs from the admitted publication",
        ));
    }
    Ok(rebuilt)
}

fn program_row_node(node: NodeId, base: &RevisionRef, row_index: usize, source: &SourceLink) -> ViewNode {
    ViewNode {
        node,
        base: base.clone(),
        kind: NodeKind::Object,
        content: vec![Content::Text(format!("row:{row_index}"))],
        plans: Vec::new(),
        children: Vec::new(),
        source: Some(source.clone()),
        commands: Vec::new(),
        claims: Vec::new(),
    }
}
