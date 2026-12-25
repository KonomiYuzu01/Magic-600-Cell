//! Publication builder for script-drawn views (V1-05): packages the validated record, exact inspection values,
//! lowered `publish_view` source spans, pinned source bytes and record digest together inside `c600-display`'s
//! publication types.
//!
//! Program content uses `NodeKind::Container` / `NodeKind::Object` with `Content::Text`, empty `claims` and empty
//! `commands`: no program content ever claims to be host evidence (`Content::Word` or `Content::State`). Linked
//! canonical objects (`Piece`, `Cap`) receive distinct `InstanceId`s and `SourceMap` entries inside a
//! `Primitive::Layout` (`LayoutKind::Sheet`); abstract steps and unlinked rows stay as program `ViewNode`s with local
//! row indices and never fabricate puzzle `ObjectId`s.

#![forbid(unsafe_code)]

use std::collections::BTreeMap;
use std::sync::Arc;

use c600_digest::sha256_hex;
use c600_display::array::Array;
use c600_display::plan::{
    Content, DisplayInstance, DisplayPlan, GeometryBinding, InstanceId, LayoutInput, LayoutKind, Lineage, MapEntry,
    MapId, NodeId, NodeKind, ObjectId, PlanId, Primitive, Publication, RevisionRef, SourceLink, SourceMap, StateRef,
    ViewId, ViewNode,
};
use c600_display::validate::{validate as validate_display, Context, Shown, Validated};
use c600_syntax::ast::{Block as AstBlock, Expr as AstExpr, ExprKind};
use c600_syntax::{lower, parse, Span};

use super::layout::{FittedView, ScaleEncoding};
use super::record::{
    CellValue, RefusalKind, ResolvedColumns, ResolvedLink, RowStatus, ViewRefusal, MAX_CAPS, MAX_PIECES,
    MAX_PUBLICATION_BYTES,
};

/// Default plan ID emitted by [`build_publication`].
pub const VIEW_PLAN_ID: PlanId = PlanId(1);
/// Default source map ID emitted by [`build_publication`].
pub const VIEW_MAP_ID: MapId = MapId(1);
/// Root container node ID emitted by [`build_publication`].
pub const ROOT_NODE_ID: NodeId = NodeId(1);

/// Source linkage and pinned source bytes for a script view publication.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SourceOrigin {
    pub link: SourceLink,
    pub sources: BTreeMap<String, Arc<Vec<u8>>>,
}

impl SourceOrigin {
    /// Parses and lowers `source_bytes`, locating the `publish_view` call inside `module::entry` and pinning the exact
    /// source bytes under their SHA-256 digest (RM.10).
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
        let span = find_publish_view_in_block(&decl.body)
            .filter(|s| {
                source_map
                    .paths
                    .get(entry)
                    .is_some_and(|paths| paths.values().any(|mapped| mapped.start == s.start && mapped.end == s.end))
            })
            .or_else(|| source_map.declarations.get(entry).copied())
            .ok_or_else(|| {
                ViewRefusal::new(RefusalKind::InvalidSource, "no lowered span for publish_view or entry declaration")
            })?;
        let link = SourceLink::Range { digest: digest.clone(), start: span.start as u64, end: span.end as u64 };
        let sources = BTreeMap::from([(digest, Arc::new(source_bytes.to_vec()))]);
        Ok(SourceOrigin { link, sources })
    }

    /// Explicit missing-source linkage (RM.10) when source bytes are unavailable.
    pub fn missing(digest: impl Into<String>, reason: impl Into<String>) -> SourceOrigin {
        SourceOrigin {
            link: SourceLink::Missing { digest: digest.into(), reason: reason.into() },
            sources: BTreeMap::new(),
        }
    }
}

fn find_publish_view_in_block(block: &AstBlock) -> Option<Span> {
    for stmt in &block.lets {
        if let Some(span) = find_publish_view_in_expr(&stmt.value) {
            return Some(span);
        }
    }
    find_publish_view_in_expr(&block.result)
}

fn find_publish_view_in_expr(expr: &AstExpr) -> Option<Span> {
    match &expr.kind {
        ExprKind::Call { callee, args, .. } => {
            if matches!(&callee.kind, ExprKind::Name(name) if name == "publish_view") {
                return Some(expr.loc.0);
            }
            if let Some(span) = find_publish_view_in_expr(callee) {
                return Some(span);
            }
            args.iter().find_map(find_publish_view_in_expr)
        }
        ExprKind::Field { value, .. } => find_publish_view_in_expr(value),
        ExprKind::Record(fields) => fields.iter().find_map(|(_, v)| find_publish_view_in_expr(v)),
        ExprKind::Closure { body, .. } => find_publish_view_in_block(body),
        ExprKind::Match { scrutinee, arms } => find_publish_view_in_expr(scrutinee)
            .or_else(|| arms.iter().find_map(|arm| find_publish_view_in_expr(&arm.body))),
        _ => None,
    }
}

/// Optional metadata pinning comparison inputs, series run/word digests, or derived subject lineage.
#[derive(Clone, Debug, Default)]
pub struct PublicationInputs {
    /// Subject reference; defaults to `StateRef::Snapshot(base)`.
    pub subject: Option<StateRef>,
    /// Optional lineage when `subject` is derived.
    pub derivation: Option<Lineage>,
    /// Extra pinned immutable input dependencies (e.g. `input:a`, `input:b`, `input:direction`, `input:word`).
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
    /// Exact values of every column in supplied order (never rounded to float).
    pub exact_fields: Vec<(String, CellValue)>,
    pub source: SourceLink,
}

/// Complete view publication bundling `c600-display`'s validated [`Publication`] with exact inspection records,
/// fitted 2D geometry, source spans and canonical record digest.
#[derive(Clone, Debug)]
pub struct ViewPublication {
    pub publication: Publication,
    pub validated: Validated,
    pub record_digest: String,
    pub canonical_record: Vec<u8>,
    pub layout: FittedView,
    pub inspections: Vec<RowInspection>,
    pub source_link: SourceLink,
    pub extra_dependencies: BTreeMap<String, String>,
}

/// Builds and validates a `c600-display` [`Publication`] together with exact inspection metadata from a resolved
/// record and its fitted 2D layout.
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
    if resolved.rows.len() != fitted.marks.len() {
        return Err(ViewRefusal::new(
            RefusalKind::SchemaMismatch,
            format!("fitted layout has {} marks for {} resolved rows", fitted.marks.len(), resolved.rows.len()),
        ));
    }

    let mut instances = Vec::new();
    let mut map_entries = BTreeMap::new();
    let mut layout_instance_ids = Vec::new();
    let mut layout_coords: Vec<f32> = Vec::new();
    let mut row_to_layout_index: Vec<Option<u32>> = vec![None; resolved.rows.len()];
    let mut inspections = Vec::with_capacity(resolved.rows.len());
    let mut program_nodes = Vec::new();

    let mut next_instance: u64 = 1;
    let mut next_node: u64 = ROOT_NODE_ID.0 + 1;

    for (row, mark) in resolved.rows.iter().zip(&fitted.marks) {
        let mut instance_id = None;
        let mut node_id = None;

        match row.link {
            Some(ResolvedLink::Cap(cap)) => {
                if cap >= MAX_CAPS || cap >= resolved.bounds.caps {
                    return Err(ViewRefusal::new(
                        RefusalKind::InvalidLink,
                        format!("cap ID {cap} is out of range 0..{}", resolved.bounds.caps.min(MAX_CAPS)),
                    )
                    .in_field("link")
                    .at_row(row.index));
                }
                if let Some([x, y]) = mark.position {
                    if !x.is_finite() || !y.is_finite() {
                        return Err(ViewRefusal::new(RefusalKind::NonFiniteCoordinate, "non-finite mark position")
                            .at_row(row.index));
                    }
                    let id = InstanceId(next_instance);
                    next_instance += 1;
                    let object = ObjectId::Cap(cap);
                    let layout_idx = layout_instance_ids.len() as u32;
                    row_to_layout_index[row.index] = Some(layout_idx);
                    layout_instance_ids.push(id);
                    layout_coords.push(x);
                    layout_coords.push(y);
                    instances.push(DisplayInstance {
                        instance: id,
                        plan: VIEW_PLAN_ID,
                        object: object.clone(),
                        primitive: 0,
                        piece: None,
                        interaction: true,
                    });
                    map_entries.insert(id, MapEntry { object, source: origin.link.clone() });
                    instance_id = Some(id);
                } else {
                    let nid = NodeId(next_node);
                    next_node += 1;
                    program_nodes.push(program_row_node(nid, base, row.index, &origin.link));
                    node_id = Some(nid);
                }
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
                if let Some([x, y]) = mark.position {
                    if !x.is_finite() || !y.is_finite() {
                        return Err(ViewRefusal::new(RefusalKind::NonFiniteCoordinate, "non-finite mark position")
                            .at_row(row.index));
                    }
                    let id = InstanceId(next_instance);
                    next_instance += 1;
                    let object = ObjectId::Piece(piece);
                    let layout_idx = layout_instance_ids.len() as u32;
                    row_to_layout_index[row.index] = Some(layout_idx);
                    layout_instance_ids.push(id);
                    layout_coords.push(x);
                    layout_coords.push(y);
                    instances.push(DisplayInstance {
                        instance: id,
                        plan: VIEW_PLAN_ID,
                        object: object.clone(),
                        primitive: 0,
                        piece: Some(piece),
                        interaction: true,
                    });
                    map_entries.insert(id, MapEntry { object, source: origin.link.clone() });
                    instance_id = Some(id);
                } else {
                    let nid = NodeId(next_node);
                    next_node += 1;
                    program_nodes.push(program_row_node(nid, base, row.index, &origin.link));
                    node_id = Some(nid);
                }
            }
            Some(ResolvedLink::Step(_)) | None => {
                // Abstract steps and unlinked rows stay as program ViewNodes with local row indices; never fabricate
                // puzzle ObjectIds.
                let nid = NodeId(next_node);
                next_node += 1;
                program_nodes.push(program_row_node(nid, base, row.index, &origin.link));
                node_id = Some(nid);
            }
        }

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

    let primitives = if layout_instance_ids.is_empty() {
        Vec::new()
    } else {
        let mut edge_indices: Vec<u32> = Vec::new();
        for edge in &fitted.edges {
            if let (Some(a), Some(b)) = (row_to_layout_index[edge.from_row], row_to_layout_index[edge.to_row]) {
                edge_indices.push(a);
                edge_indices.push(b);
            }
        }
        let edges = if edge_indices.is_empty() {
            None
        } else {
            Some(Array::u32s(vec![(edge_indices.len() / 2) as u64, 2], &edge_indices))
        };
        let positions = Array::f32s(vec![layout_instance_ids.len() as u64, 2], &layout_coords);
        vec![Primitive::Layout(LayoutInput {
            instances: layout_instance_ids,
            positions,
            edges,
            triangles: None,
            kind: LayoutKind::Sheet,
        })]
    };

    let mut dependencies = BTreeMap::new();
    dependencies.insert("state".to_owned(), base.state.to_string());
    dependencies.insert("program".to_owned(), origin.link.digest().to_owned());
    dependencies.insert("record".to_owned(), resolved.record_digest.clone());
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
    let root_summary = format!(
        "view:v1 layout={} kind={} rows={} record={}",
        resolved.layout.as_str(),
        resolved.kind.as_str(),
        resolved.rows.len(),
        resolved.record_digest,
    );
    let root_node = ViewNode {
        node: ROOT_NODE_ID,
        base: base.clone(),
        kind: NodeKind::Container,
        content: vec![Content::Text(root_summary)],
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

    // Enforce V1-03 expanded canonical publication byte limit (4 MiB including source maps).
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

    // Defense in depth: confirm no program node was classified as host evidence or state content.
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
