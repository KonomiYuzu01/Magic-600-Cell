//! Exact hit testing and selection resolution for script-drawn 2D views (V1-05):
//!
//! - [`PickStamp`] binds plan, map, publication digest, device epoch, surface, view, generations, viewport, camera,
//!   visibility, interaction and live dependencies from `PickBinding`.
//! - [`hit_test`] rejects stale stamps before inspecting geometry, decides every boundary and tie-break in exact
//!   pixel-space arithmetic over `c600_run::value::Value` (zero floats), shares one `Arc<PickStamp>` across all
//!   coincident candidates, and returns all overlapping marks closest-first with ascending row tie-break.
//! - [`resolve_selection`] checks all bindings before resolving through the installed source map; no pick carries a
//!   command.

#![forbid(unsafe_code)]

use std::cmp::Ordering;
use std::collections::BTreeMap;
use std::sync::Arc;

use c600_display::pick::PickBinding;
use c600_display::plan::{InstanceId, MapId, NodeId, ObjectId, PlanId, SourceLink, ViewId};
use c600_display::source;
use c600_run::value::{add, compare, mul, Value};

use super::layout::{exact_sub, EncodedRadius, CAP_COLS, CAP_ROWS};
use super::publication::{RowInspection, SourceAttribution, ViewPublication};
use super::record::{ExactNumber, ResolvedLink, ViewLayout, MAX_CAPS, MAX_PIECES};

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
    pub fn from_binding(view: &ViewPublication, binding: &PickBinding) -> PickStamp {
        PickStamp {
            plan: view.publication.plans.first().map_or(PlanId(0), |p| p.plan),
            map: view.publication.maps.first().map_or(MapId(0), |m| m.map),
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

    pub fn differs(&self, current: &PickStamp) -> Option<String> {
        let checks = [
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
        checks
            .into_iter()
            .find_map(|(name, diff)| diff.then(|| name.to_owned()))
            .or_else(|| diff_dependencies(&self.dependencies, &current.dependencies))
    }
}

fn diff_dependencies(a: &BTreeMap<String, String>, b: &BTreeMap<String, String>) -> Option<String> {
    if a == b {
        return None;
    }
    a.iter()
        .find_map(|(k, v)| (b.get(k) != Some(v)).then(|| format!("dependency:{k}")))
        .or_else(|| b.keys().find(|k| !a.contains_key(*k)).map(|k| format!("dependency:{k}")))
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HitCandidate {
    pub row: usize,
    pub instance: Option<InstanceId>,
    pub node: Option<NodeId>,
    pub stamp: Arc<PickStamp>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HitResult {
    Hits(Vec<HitCandidate>),
    Miss,
    Stale { field: String, reason: String },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SelectionTarget {
    PuzzleObject(ObjectId),
    ReadOnlyStepCursor { step: u64 },
    ProgramRow { row: usize },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Selection {
    pub row: usize,
    pub instance: Option<InstanceId>,
    pub node: Option<NodeId>,
    pub target: SelectionTarget,
    pub inspection: RowInspection,
    pub source: SourceLink,
    /// Whether `source` is an executed place of the run or only the program's declaration (Rule 9).
    pub attribution: SourceAttribution,
    pub source_stale: bool,
    pub plan: PlanId,
    pub map: MapId,
    pub publication_digest: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SelectionOutcome {
    Selected(Selection),
    Stale { field: String, reason: String },
    None { reason: String },
}

fn check_publication_stamp(view: &ViewPublication, stamp: &PickStamp) -> Option<(String, String)> {
    if view.publication.plans.first().map(|p| p.plan) != Some(stamp.plan) {
        return Some(("plan".into(), "installed plan ID differs from pick stamp".into()));
    }
    if view.publication.maps.first().map(|m| m.map) != Some(stamp.map) {
        return Some(("map".into(), "installed source map ID differs from pick stamp".into()));
    }
    if view.validated.digest != stamp.publication_digest {
        return Some(("publication_digest".into(), "installed publication digest differs from pick stamp".into()));
    }
    if view.publication.target != stamp.view {
        return Some(("view".into(), "installed target ViewId differs from pick stamp".into()));
    }
    if (view.layout.viewport.width, view.layout.viewport.height) != stamp.viewport {
        return Some(("viewport".into(), "drawn layout viewport differs from pick stamp".into()));
    }
    diff_dependencies(&view.validated.dependencies, &stamp.dependencies)
        .map(|f| (f, "installed publication dependencies differ from pick stamp".into()))
}

fn exact_cmp(a: &Value, b: &Value) -> Ordering {
    compare(a, b).expect("exact pixel values are always comparable")
}

fn exact_sq_dist(px: &Value, py: &Value, mx: &Value, my: &Value) -> Option<Value> {
    let (dx, dy) = (exact_sub(px, mx)?, exact_sub(py, my)?);
    add(&mul(&dx, &dx)?, &mul(&dy, &dy)?)
}

/// Exact interval check: with `zero_radius`, half-open `[lo, hi)` / `(lo, hi]` according to `inc_lo`/`inc_hi`;
/// with positive radius `r`, closed `[lo - r, hi + r]`.
fn in_band(p: &Value, lo: &Value, hi: &Value, r: &Value, zero_radius: bool, inc_lo: bool, inc_hi: bool) -> bool {
    if zero_radius {
        let lo_ok = if inc_lo { exact_cmp(p, lo) != Ordering::Less } else { exact_cmp(p, lo) == Ordering::Greater };
        let hi_ok = if inc_hi { exact_cmp(p, hi) != Ordering::Greater } else { exact_cmp(p, hi) == Ordering::Less };
        lo_ok && hi_ok
    } else {
        let (Some(a), Some(b)) = (exact_sub(lo, r), add(hi, r)) else { return false };
        exact_cmp(p, &a) != Ordering::Less && exact_cmp(p, &b) != Ordering::Greater
    }
}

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
    if exact_cmp(r, &zero) == Ordering::Less || view.layout.empty || view.layout.marks.is_empty() {
        return HitResult::Miss;
    }

    let vp = view.layout.viewport;
    let (w, h) = (Value::int(i64::from(vp.width)), Value::int(i64::from(vp.height)));
    let (px, py) = (point.x.as_value(), point.y.as_value());
    if exact_cmp(px, &zero) == Ordering::Less
        || exact_cmp(px, &w) == Ordering::Greater
        || exact_cmp(py, &zero) == Ordering::Less
        || exact_cmp(py, &h) == Ordering::Greater
    {
        return HitResult::Miss;
    }

    let zero_r = exact_cmp(r, &zero) == Ordering::Equal;
    let mut matches: Vec<(Value, usize)> = Vec::new();

    match view.layout.layout {
        ViewLayout::Caps => {
            let Some(grid) = &view.layout.exact_cap_grid else { return HitResult::Miss };
            for (idx, mark) in view.layout.marks.iter().enumerate() {
                let (Some((rr, rc)), Some([mx, my])) =
                    (mark.cap_cell, view.layout.exact_marks.get(idx).and_then(Option::as_ref))
                else {
                    continue;
                };
                let (Some(x_lo), Some(x_hi), Some(y_lo), Some(y_hi)) = (
                    mul(&Value::int(rc as i64), &grid.scale).and_then(|v| add(&grid.x_origin, &v)),
                    mul(&Value::int((rc + 1) as i64), &grid.scale).and_then(|v| add(&grid.x_origin, &v)),
                    mul(&Value::int((CAP_ROWS - 1 - rr) as i64), &grid.scale).and_then(|v| add(&grid.y_origin, &v)),
                    mul(&Value::int((CAP_ROWS - rr) as i64), &grid.scale).and_then(|v| add(&grid.y_origin, &v)),
                ) else {
                    continue;
                };
                if in_band(px, &x_lo, &x_hi, r, zero_r, true, rc + 1 == CAP_COLS)
                    && in_band(py, &y_lo, &y_hi, r, zero_r, rr + 1 == CAP_ROWS, true)
                {
                    if let Some(d2) = exact_sq_dist(px, py, mx, my) {
                        matches.push((d2, mark.row));
                    }
                }
            }
        }
        ViewLayout::Table | ViewLayout::Puzzle => {
            let Some(step) = &view.layout.exact_table_step else { return HitResult::Miss };
            let pad = Value::int(i64::from(vp.padding));
            let (Some(right), Some(top)) = (exact_sub(&w, &pad), exact_sub(&h, &pad)) else { return HitResult::Miss };
            if !in_band(px, &pad, &right, r, false, true, true) {
                return HitResult::Miss;
            }
            let n = view.layout.marks.len();
            for (i, mark) in view.layout.marks.iter().enumerate() {
                let Some([_, my]) = view.layout.exact_marks.get(i).and_then(Option::as_ref) else { continue };
                let (Some(y_hi), Some(y_lo)) = (
                    mul(&Value::int(i as i64), step).and_then(|o| exact_sub(&top, &o)),
                    mul(&Value::int((i + 1) as i64), step).and_then(|o| exact_sub(&top, &o)),
                ) else {
                    continue;
                };
                if in_band(py, &y_lo, &y_hi, r, zero_r, i + 1 == n, true) {
                    if let Some(dy) = exact_sub(py, my).and_then(|d| mul(&d, &d)) {
                        matches.push((dy, mark.row));
                    }
                }
            }
        }
        ViewLayout::Xy => {
            for (idx, mark) in view.layout.marks.iter().enumerate() {
                let Some([mx, my]) = view.layout.exact_marks.get(idx).and_then(Option::as_ref) else { continue };
                let units = match mark.encoding.radius {
                    EncodedRadius::Units(u) => i64::from(u),
                    EncodedRadius::Missing => 1,
                };
                let Some(r2) = add(&Value::int(units * 2), r).and_then(|t| mul(&t, &t)) else { continue };
                if let Some(d2) = exact_sq_dist(px, py, mx, my) {
                    if exact_cmp(&d2, &r2) != Ordering::Greater {
                        matches.push((d2, mark.row));
                    }
                }
            }
        }
    }

    if matches.is_empty() {
        return HitResult::Miss;
    }
    matches.sort_by(|a, b| exact_cmp(&a.0, &b.0).then_with(|| a.1.cmp(&b.1)));
    let shared = Arc::new(drawn.clone());
    HitResult::Hits(
        matches
            .into_iter()
            .filter_map(|(_, row)| {
                let insp = view.inspections.get(row)?;
                Some(HitCandidate { row, instance: insp.instance, node: insp.node, stamp: Arc::clone(&shared) })
            })
            .collect(),
    )
}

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
            field: "publication_digest".into(),
            reason: "hit candidate identity does not match installed row".into(),
        };
    }

    let (target, source_link) = if let Some(inst_id) = hit.instance {
        let Some(plan) = view.publication.plans.first() else {
            return SelectionOutcome::Stale { field: "plan".into(), reason: "publication has no plan".into() };
        };
        let Some(map) = view.publication.maps.iter().find(|m| m.map == plan.source_map) else {
            return SelectionOutcome::Stale {
                field: "map".into(),
                reason: "publication has no matching source map".into(),
            };
        };
        let Some(instance) = plan.instances.iter().find(|i| i.instance == inst_id) else {
            return SelectionOutcome::None { reason: format!("instance {} is not in the installed plan", inst_id.0) };
        };
        if !instance.interaction {
            return SelectionOutcome::None { reason: format!("instance {} is not interactive", inst_id.0) };
        }
        let Some(entry) = map.entries.get(&inst_id) else {
            return SelectionOutcome::None { reason: format!("instance {} missing from source map", inst_id.0) };
        };
        if entry.object != instance.object {
            return SelectionOutcome::Stale {
                field: "map".into(),
                reason: "source map object disagrees with instance".into(),
            };
        }
        match &entry.object {
            ObjectId::Cap(cap) if *cap >= MAX_CAPS => {
                return SelectionOutcome::None { reason: format!("cap {cap} out of range") }
            }
            ObjectId::Piece(p) if *p >= MAX_PIECES => {
                return SelectionOutcome::None { reason: format!("piece {p} out of range") }
            }
            _ => {}
        }
        (SelectionTarget::PuzzleObject(entry.object.clone()), entry.source.clone())
    } else {
        let target = match inspection.link {
            Some(ResolvedLink::Step(step)) => SelectionTarget::ReadOnlyStepCursor { step },
            Some(ResolvedLink::Cap(cap)) => SelectionTarget::PuzzleObject(ObjectId::Cap(cap)),
            Some(ResolvedLink::Piece(piece)) => SelectionTarget::PuzzleObject(ObjectId::Piece(piece)),
            None => SelectionTarget::ProgramRow { row: hit.row },
        };
        (target, view.source_link().clone())
    };

    let source_stale = current_source.is_some_and(|bytes| source::apply(&source_link, bytes).is_err());
    SelectionOutcome::Selected(Selection {
        row: hit.row,
        instance: hit.instance,
        node: hit.node,
        target,
        inspection: inspection.clone(),
        source: source_link,
        attribution: view.source_attribution,
        source_stale,
        plan: hit.stamp.plan,
        map: hit.stamp.map,
        publication_digest: hit.stamp.publication_digest.clone(),
    })
}
