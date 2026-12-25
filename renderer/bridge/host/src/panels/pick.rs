//! Exact hit testing and selection resolution for script-drawn 2D views (V1-05):
//!
//! - [`PickStamp`] binds plan, map, publication digest, device epoch, surface, surface generation, view, view
//!   generation, publication generation, viewport, camera, visibility, interaction and LIVE declared dependencies
//!   from `PickBinding`.
//! - [`hit_test`] rejects stale stamps before inspecting geometry, decides every hit and distance ordering using exact
//!   pixel-space arithmetic over `c600_run::value::Value` (zero floating-point thresholds or ordering), uses
//!   deterministic half-open shared-boundary rules for `Caps` and `Table` (zero boundary holes), enforces panel and
//!   horizontal bounds, shares one immutable `Arc<PickStamp>` across all candidates, and returns ALL coincident marks
//!   in deterministic order (closest first, ties by ascending row index).
//! - [`resolve_selection`] checks every generation, target view, and dependency before resolving through the installed
//!   source map; a stale pick selects nothing and names the changed field. No pick or selection carries a command.

#![forbid(unsafe_code)]

use std::cmp::Ordering;
use std::collections::BTreeMap;
use std::sync::Arc;

use c600_display::pick::PickBinding;
use c600_display::plan::{InstanceId, MapId, NodeId, ObjectId, PlanId, SourceLink, ViewId};
use c600_display::source;
use c600_run::value::{add, compare, mul, Value};

use super::layout::{exact_sub, EncodedRadius, CAP_COLS, CAP_ROWS};
use super::publication::{RowInspection, ViewPublication};
use super::record::{ExactNumber, ResolvedLink, ViewLayout, MAX_CAPS, MAX_PIECES};

/// Exact pointer location in pixel coordinates (`[0, width] × [0, height]`, y upwards).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PixelPoint {
    pub x: ExactNumber,
    pub y: ExactNumber,
}

impl PixelPoint {
    pub fn new(x: ExactNumber, y: ExactNumber) -> PixelPoint {
        PixelPoint { x, y }
    }

    pub fn from_px(x: i64, y: i64) -> PixelPoint {
        PixelPoint { x: ExactNumber::from_i64(x), y: ExactNumber::from_i64(y) }
    }
}

/// Complete pick-binding stamp checked at dispatch and reply (V1-05, RPI.24).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PickStamp {
    pub plan: PlanId,
    pub map: MapId,
    pub publication_digest: String,
    pub device_epoch: u64,
    pub surface: u64,
    pub surface_generation: u64,
    pub view: ViewId,
    pub view_generation: u64,
    pub publication_generation: u64,
    pub viewport: (u32, u32),
    pub camera: u64,
    pub visibility: u64,
    pub interaction: u64,
    pub dependencies: BTreeMap<String, String>,
}

impl PickStamp {
    /// Builds a [`PickStamp`] from an installed [`ViewPublication`] and a live `c600_display::pick::PickBinding`,
    /// capturing the LIVE `binding.dependencies` rather than stale publication dependencies (V1A-01).
    pub fn from_binding(view: &ViewPublication, binding: &PickBinding) -> PickStamp {
        let plan = view.publication.plans.first().map_or(PlanId(0), |p| p.plan);
        let map = view.publication.maps.first().map_or(MapId(0), |m| m.map);
        PickStamp {
            plan,
            map,
            publication_digest: view.validated.digest.clone(),
            device_epoch: binding.device_epoch,
            surface: binding.surface,
            surface_generation: binding.surface_generation,
            view: binding.view,
            view_generation: binding.view_generation,
            publication_generation: binding.publication_generation,
            viewport: binding.viewport,
            camera: binding.camera,
            visibility: binding.visibility,
            interaction: binding.interaction,
            dependencies: binding.dependencies.clone(),
        }
    }

    /// Returns the first field in which `self` differs from `current`, or `None` when every generation, plan, map,
    /// publication digest, viewport and dependency matches.
    pub fn differs(&self, current: &PickStamp) -> Option<String> {
        let checks: [(&str, bool); 13] = [
            ("plan", self.plan != current.plan),
            ("map", self.map != current.map),
            ("publication_digest", self.publication_digest != current.publication_digest),
            ("device_epoch", self.device_epoch != current.device_epoch),
            ("surface", self.surface != current.surface),
            ("surface_generation", self.surface_generation != current.surface_generation),
            ("view", self.view != current.view),
            ("view_generation", self.view_generation != current.view_generation),
            ("publication_generation", self.publication_generation != current.publication_generation),
            ("viewport", self.viewport != current.viewport),
            ("camera", self.camera != current.camera),
            ("visibility", self.visibility != current.visibility),
            ("interaction", self.interaction != current.interaction),
        ];
        if let Some((name, _)) = checks.into_iter().find(|(_, diff)| *diff) {
            return Some(name.to_owned());
        }
        diff_dependencies(&self.dependencies, &current.dependencies)
    }
}

fn diff_dependencies(a: &BTreeMap<String, String>, b: &BTreeMap<String, String>) -> Option<String> {
    if a == b {
        return None;
    }
    for (k, v) in a {
        if b.get(k) != Some(v) {
            return Some(format!("dependency:{k}"));
        }
    }
    for k in b.keys() {
        if !a.contains_key(k) {
            return Some(format!("dependency:{k}"));
        }
    }
    None
}

/// One hit candidate returned by [`hit_test`]. Carries no command and shares one immutable [`PickStamp`] across all
/// overlapping candidates (V1A-05).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HitCandidate {
    pub row: usize,
    pub instance: Option<InstanceId>,
    pub node: Option<NodeId>,
    pub stamp: Arc<PickStamp>,
}

/// Result of [`hit_test`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HitResult {
    /// One or more marks matched the point, ordered closest-first (exact pixel distance) with ascending row index
    /// tie-break.
    Hits(Vec<HitCandidate>),
    /// Nothing was under the point (or the view is empty or point is outside the panel).
    Miss,
    /// The drawn stamp no longer matches the current state or installed publication; no hit is returned.
    Stale { field: String, reason: String },
}

/// What a resolved pick targets. None of these carries an executable command.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SelectionTarget {
    /// A canonical puzzle object resolved through the installed `SourceMap`.
    PuzzleObject(ObjectId),
    /// A read-only cursor position for an abstract step series (never a command or fabricated puzzle ID).
    ReadOnlyStepCursor { step: u64 },
    /// A program-local row without a canonical puzzle ID.
    ProgramRow { row: usize },
}

/// Resolved selection returned by [`resolve_selection`]. Carries no command.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Selection {
    pub row: usize,
    pub instance: Option<InstanceId>,
    pub node: Option<NodeId>,
    pub target: SelectionTarget,
    pub inspection: RowInspection,
    pub source: SourceLink,
    /// True when `current_source` bytes differed from the producing source digest (EV3.5/EV3.6); `source` still points
    /// to the producing version.
    pub source_stale: bool,
    pub plan: PlanId,
    pub map: MapId,
    pub publication_digest: String,
}

/// Outcome of [`resolve_selection`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SelectionOutcome {
    Selected(Selection),
    /// The pick was stale or mismatched the installed plan/map/view/dependencies/publication; nothing is selected.
    Stale {
        field: String,
        reason: String,
    },
    /// The hit candidate did not match any interactive entry in the installed publication.
    None {
        reason: String,
    },
}

fn check_publication_stamp(view: &ViewPublication, stamp: &PickStamp) -> Option<(String, String)> {
    let plan = view.publication.plans.first();
    let map = view.publication.maps.first();
    if plan.map(|p| p.plan) != Some(stamp.plan) {
        return Some(("plan".to_owned(), "installed plan ID differs from pick stamp".to_owned()));
    }
    if map.map(|m| m.map) != Some(stamp.map) {
        return Some(("map".to_owned(), "installed source map ID differs from pick stamp".to_owned()));
    }
    if view.validated.digest != stamp.publication_digest {
        return Some((
            "publication_digest".to_owned(),
            "installed publication digest differs from pick stamp".to_owned(),
        ));
    }
    if view.publication.target != stamp.view {
        return Some(("view".to_owned(), "installed target ViewId differs from pick stamp".to_owned()));
    }
    let vp = (view.layout.viewport.width, view.layout.viewport.height);
    if vp != stamp.viewport {
        return Some(("viewport".to_owned(), "drawn layout viewport differs from pick stamp".to_owned()));
    }
    if let Some(dep_field) = diff_dependencies(&view.validated.dependencies, &stamp.dependencies) {
        return Some((dep_field, "installed publication dependencies differ from pick stamp".to_owned()));
    }
    None
}

fn exact_cmp_val(a: &Value, b: &Value) -> Ordering {
    compare(a, b).expect("exact pixel values are always comparable")
}

fn exact_sq_dist(px: &Value, py: &Value, mx: &Value, my: &Value) -> Option<Value> {
    let dx = exact_sub(px, mx)?;
    let dy = exact_sub(py, my)?;
    add(&mul(&dx, &dx)?, &mul(&dy, &dy)?)
}

/// Hit-tests exact pixel point `point` (in `[0, width] × [0, height]`, y upwards) with exact pixel pick radius
/// `radius_px` (`>= 0`).
///
/// Refuses immediately when `drawn` differs from `current` or from `view`. Rejects points outside the panel. Decides
/// every hit boundary and distance order using exact arithmetic over `c600_run::value::Value` (zero floats). Returns
/// ALL marks overlapping `point` so coincident marks are all reachable, ordered closest-first with ascending row index
/// breaking ties.
pub fn hit_test(
    view: &ViewPublication,
    drawn: &PickStamp,
    current: &PickStamp,
    point: &PixelPoint,
    radius_px: &ExactNumber,
) -> HitResult {
    if let Some(field) = drawn.differs(current) {
        return HitResult::Stale { reason: format!("pick rejected: `{field}` changed since draw"), field };
    }
    if let Some((field, reason)) = check_publication_stamp(view, drawn) {
        return HitResult::Stale { field, reason };
    }
    let zero = Value::int(0);
    let r = radius_px.as_value();
    if exact_cmp_val(r, &zero) == Ordering::Less {
        return HitResult::Miss;
    }
    if view.layout.empty || view.layout.marks.is_empty() {
        return HitResult::Miss;
    }

    let vp = view.layout.viewport;
    let w = Value::int(i64::from(vp.width));
    let h = Value::int(i64::from(vp.height));
    let px = point.x.as_value();
    let py = point.y.as_value();

    // Reject points strictly outside the panel `[0, width] × [0, height]`.
    if exact_cmp_val(px, &zero) == Ordering::Less
        || exact_cmp_val(px, &w) == Ordering::Greater
        || exact_cmp_val(py, &zero) == Ordering::Less
        || exact_cmp_val(py, &h) == Ordering::Greater
    {
        return HitResult::Miss;
    }

    let zero_radius = exact_cmp_val(r, &zero) == Ordering::Equal;
    let mut matches: Vec<(Value, usize)> = Vec::new();

    match view.layout.layout {
        ViewLayout::Caps => {
            let Some(grid) = &view.layout.exact_cap_grid else {
                return HitResult::Miss;
            };
            for (idx, mark) in view.layout.marks.iter().enumerate() {
                let (Some((ring_row, ring_col)), Some([mx, my])) =
                    (mark.cap_cell, view.layout.exact_marks.get(idx).and_then(Option::as_ref))
                else {
                    continue;
                };
                let (Some(x_lo), Some(x_hi), Some(y_lo), Some(y_hi)) = (
                    mul(&Value::int(ring_col as i64), &grid.scale).and_then(|v| add(&grid.x_origin, &v)),
                    mul(&Value::int((ring_col + 1) as i64), &grid.scale).and_then(|v| add(&grid.x_origin, &v)),
                    mul(&Value::int((CAP_ROWS - 1 - ring_row) as i64), &grid.scale).and_then(|v| add(&grid.y_origin, &v)),
                    mul(&Value::int((CAP_ROWS - ring_row) as i64), &grid.scale).and_then(|v| add(&grid.y_origin, &v)),
                ) else {
                    continue;
                };
                let inside = if zero_radius {
                    // Deterministic half-open shared-boundary partition: zero gaps, zero ambiguous boundaries.
                    // Columns 0..29 own [x_lo, x_hi); last column 29 owns [x_lo, x_hi].
                    // Rows 0..19 (top to second-bottom) own (y_lo, y_hi]; bottom row 19 owns [y_lo, y_hi].
                    let x_ok = exact_cmp_val(px, &x_lo) != Ordering::Less
                        && if ring_col + 1 == CAP_COLS {
                            exact_cmp_val(px, &x_hi) != Ordering::Greater
                        } else {
                            exact_cmp_val(px, &x_hi) == Ordering::Less
                        };
                    let y_ok = exact_cmp_val(py, &y_hi) != Ordering::Greater
                        && if ring_row + 1 == CAP_ROWS {
                            exact_cmp_val(py, &y_lo) != Ordering::Less
                        } else {
                            exact_cmp_val(py, &y_lo) == Ordering::Greater
                        };
                    x_ok && y_ok
                } else {
                    let (Some(xl), Some(xh), Some(yl), Some(yh)) =
                        (exact_sub(&x_lo, r), add(&x_hi, r), exact_sub(&y_lo, r), add(&y_hi, r))
                    else {
                        continue;
                    };
                    exact_cmp_val(px, &xl) != Ordering::Less
                        && exact_cmp_val(px, &xh) != Ordering::Greater
                        && exact_cmp_val(py, &yl) != Ordering::Less
                        && exact_cmp_val(py, &yh) != Ordering::Greater
                };
                if inside {
                    if let Some(d2) = exact_sq_dist(px, py, mx, my) {
                        matches.push((d2, mark.row));
                    }
                }
            }
        }
        ViewLayout::Table => {
            let Some(row_step) = &view.layout.exact_table_step else {
                return HitResult::Miss;
            };
            let pad = Value::int(i64::from(vp.padding));
            let Some(right_edge) = exact_sub(&w, &pad) else {
                return HitResult::Miss;
            };
            // Enforce horizontal table bounds `[padding - r, width - padding + r]`.
            let (Some(x_min), Some(x_max)) = (exact_sub(&pad, r), add(&right_edge, r)) else {
                return HitResult::Miss;
            };
            if exact_cmp_val(px, &x_min) == Ordering::Less || exact_cmp_val(px, &x_max) == Ordering::Greater {
                return HitResult::Miss;
            }
            let Some(top) = exact_sub(&h, &pad) else {
                return HitResult::Miss;
            };
            let n = view.layout.marks.len();
            for (i, mark) in view.layout.marks.iter().enumerate() {
                let Some([_, my]) = view.layout.exact_marks.get(i).and_then(Option::as_ref) else {
                    continue;
                };
                let (Some(y_hi), Some(y_lo)) = (
                    mul(&Value::int(i as i64), row_step).and_then(|off| exact_sub(&top, &off)),
                    mul(&Value::int((i + 1) as i64), row_step).and_then(|off| exact_sub(&top, &off)),
                ) else {
                    continue;
                };
                let y_ok = if zero_radius {
                    // Deterministic half-open partition: rows 0..n-1 own (y_lo, y_hi]; last row n-1 owns [y_lo, y_hi].
                    exact_cmp_val(py, &y_hi) != Ordering::Greater
                        && if i + 1 == n {
                            exact_cmp_val(py, &y_lo) != Ordering::Less
                        } else {
                            exact_cmp_val(py, &y_lo) == Ordering::Greater
                        }
                } else {
                    let (Some(yl), Some(yh)) = (exact_sub(&y_lo, r), add(&y_hi, r)) else {
                        continue;
                    };
                    exact_cmp_val(py, &yl) != Ordering::Less && exact_cmp_val(py, &yh) != Ordering::Greater
                };
                if y_ok {
                    if let Some(dy) = exact_sub(py, my).and_then(|d| mul(&d, &d)) {
                        matches.push((dy, mark.row));
                    }
                }
            }
        }
        ViewLayout::Xy => {
            for (idx, mark) in view.layout.marks.iter().enumerate() {
                let Some([mx, my]) = view.layout.exact_marks.get(idx).and_then(Option::as_ref) else {
                    continue;
                };
                let units = match mark.encoding.radius {
                    EncodedRadius::Units(u) => i64::from(u),
                    EncodedRadius::Missing => 1,
                };
                // Exact circular hit area in pixel space: mark radius = 2 * units px, plus caller radius_px.
                let mark_r = Value::int(units * 2);
                let Some(total_r) = add(&mark_r, r) else {
                    continue;
                };
                let Some(r2) = mul(&total_r, &total_r) else {
                    continue;
                };
                let Some(d2) = exact_sq_dist(px, py, mx, my) else {
                    continue;
                };
                if exact_cmp_val(&d2, &r2) != Ordering::Greater {
                    matches.push((d2, mark.row));
                }
            }
        }
    }

    if matches.is_empty() {
        return HitResult::Miss;
    }

    matches.sort_by(|a, b| exact_cmp_val(&a.0, &b.0).then_with(|| a.1.cmp(&b.1)));
    let shared_stamp = Arc::new(drawn.clone());
    let candidates = matches
        .into_iter()
        .filter_map(|(_, row)| {
            let insp = view.inspections.get(row)?;
            Some(HitCandidate { row, instance: insp.instance, node: insp.node, stamp: Arc::clone(&shared_stamp) })
        })
        .collect();
    HitResult::Hits(candidates)
}

/// Resolves a [`HitCandidate`] against `view` and `current` bindings.
///
/// Checks all bindings (`plan`, `map`, `publication_digest`, `device_epoch`, `surface`, `surface_generation`, `view`,
/// `view_generation`, `publication_generation`, `viewport`, `camera`, `visibility`, `interaction`, `dependencies`)
/// BEFORE checking source bytes (EV3.5). Stale picks select nothing and report the changed field.
pub fn resolve_selection(
    view: &ViewPublication,
    hit: &HitCandidate,
    current: &PickStamp,
    current_source: Option<&[u8]>,
) -> SelectionOutcome {
    if let Some(field) = hit.stamp.differs(current) {
        return SelectionOutcome::Stale {
            reason: format!("selection refused: `{field}` changed since pick dispatch"),
            field,
        };
    }
    if let Some((field, reason)) = check_publication_stamp(view, &hit.stamp) {
        return SelectionOutcome::Stale { field, reason };
    }

    let Some(inspection) = view.inspections.get(hit.row) else {
        return SelectionOutcome::None { reason: format!("row {} is not in the installed publication", hit.row) };
    };
    if inspection.instance != hit.instance || inspection.node != hit.node {
        return SelectionOutcome::Stale {
            field: "publication_digest".to_owned(),
            reason: "hit candidate identity does not match installed row".to_owned(),
        };
    }

    let (target, source_link) = if let Some(inst_id) = hit.instance {
        let Some(plan) = view.publication.plans.first() else {
            return SelectionOutcome::Stale { field: "plan".to_owned(), reason: "publication has no plan".to_owned() };
        };
        let Some(map) = view.publication.maps.iter().find(|m| m.map == plan.source_map) else {
            return SelectionOutcome::Stale {
                field: "map".to_owned(),
                reason: "publication has no matching source map".to_owned(),
            };
        };
        let Some(instance) = plan.instances.iter().find(|i| i.instance == inst_id) else {
            return SelectionOutcome::None { reason: format!("instance {} is not in the installed plan", inst_id.0) };
        };
        if !instance.interaction {
            return SelectionOutcome::None { reason: format!("instance {} is not interactive", inst_id.0) };
        }
        let Some(entry) = map.entries.get(&inst_id) else {
            return SelectionOutcome::None {
                reason: format!("instance {} is missing from the installed source map", inst_id.0),
            };
        };
        if entry.object != instance.object {
            return SelectionOutcome::Stale {
                field: "map".to_owned(),
                reason: "source map object disagrees with display instance".to_owned(),
            };
        }
        match &entry.object {
            ObjectId::Cap(cap) if *cap >= MAX_CAPS => {
                return SelectionOutcome::None { reason: format!("cap {cap} is out of range") };
            }
            ObjectId::Piece(piece) if *piece >= MAX_PIECES => {
                return SelectionOutcome::None { reason: format!("piece {piece} is out of range") };
            }
            _ => {}
        }
        (SelectionTarget::PuzzleObject(entry.object.clone()), entry.source.clone())
    } else {
        let target = match inspection.link {
            Some(ResolvedLink::Step(step)) => SelectionTarget::ReadOnlyStepCursor { step },
            _ => SelectionTarget::ProgramRow { row: hit.row },
        };
        (target, inspection.source.clone())
    };

    let source_stale = match current_source {
        Some(bytes) => source::apply(&source_link, bytes).is_err(),
        None => false,
    };

    SelectionOutcome::Selected(Selection {
        row: hit.row,
        instance: hit.instance,
        node: hit.node,
        target,
        inspection: inspection.clone(),
        source: source_link,
        source_stale,
        plan: hit.stamp.plan,
        map: hit.stamp.map,
        publication_digest: hit.stamp.publication_digest.clone(),
    })
}
