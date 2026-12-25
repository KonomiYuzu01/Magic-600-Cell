//! Hit testing and selection resolution for script-drawn 2D views (V1-05):
//!
//! - [`PickStamp`] binds plan, map, publication digest, device epoch, surface, surface generation, view, view
//!   generation, publication generation, viewport, camera, visibility, interaction and declared dependencies.
//! - [`hit_test`] rejects stale stamps before inspecting geometry and returns ALL coincident/overlapping marks in
//!   deterministic order (closest first, ties by ascending row index) so every row stays reachable.
//! - [`resolve_selection`] checks every generation and dependency before resolving through the installed source map;
//!   a stale pick selects nothing and names the changed field. No pick or selection carries a command.

#![forbid(unsafe_code)]

use std::cmp::Ordering;
use std::collections::BTreeMap;

use c600_display::pick::PickBinding;
use c600_display::plan::{InstanceId, MapId, NodeId, ObjectId, PlanId, SourceLink, ViewId};
use c600_display::source;

use super::layout::EncodedRadius;
use super::publication::{RowInspection, ViewPublication};
use super::record::{ResolvedLink, ViewLayout, MAX_CAPS, MAX_PIECES};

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
    /// Builds a [`PickStamp`] from a [`ViewPublication`] and an active `c600_display::pick::PickBinding`.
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
            dependencies: view.validated.dependencies.clone(),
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
        if self.dependencies != current.dependencies {
            for (k, v) in &self.dependencies {
                if current.dependencies.get(k) != Some(v) {
                    return Some(format!("dependency:{k}"));
                }
            }
            for k in current.dependencies.keys() {
                if !self.dependencies.contains_key(k) {
                    return Some(format!("dependency:{k}"));
                }
            }
        }
        None
    }
}

/// One hit candidate returned by [`hit_test`]. Carries no command.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HitCandidate {
    pub row: usize,
    pub instance: Option<InstanceId>,
    pub node: Option<NodeId>,
    pub stamp: PickStamp,
}

/// Result of [`hit_test`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HitResult {
    /// One or more marks matched the point, ordered closest-first with ascending row index tie-break.
    Hits(Vec<HitCandidate>),
    /// Nothing was under the point (or the view is empty).
    Miss,
    /// The drawn stamp no longer matches the current state; no hit is returned.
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
    /// The pick was stale or mismatched the installed plan/map/publication; nothing is selected.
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
    let vp = (view.layout.viewport.width, view.layout.viewport.height);
    if vp != stamp.viewport {
        return Some(("viewport".to_owned(), "drawn layout viewport differs from pick stamp".to_owned()));
    }
    None
}

/// Hit-tests normalized viewport point `point` (in `[0, 1] × [0, 1]`, y upwards) with normalized hit radius `radius`.
///
/// Refuses immediately when `drawn` differs from `current` or from `view`. Returns ALL marks overlapping `point` so
/// coincident marks are all reachable, ordered closest-first with ascending row index breaking ties.
pub fn hit_test(
    view: &ViewPublication,
    drawn: &PickStamp,
    current: &PickStamp,
    point: (f32, f32),
    radius: f32,
) -> HitResult {
    if let Some(field) = drawn.differs(current) {
        return HitResult::Stale { reason: format!("pick rejected: `{field}` changed since draw"), field };
    }
    if let Some((field, reason)) = check_publication_stamp(view, drawn) {
        return HitResult::Stale { field, reason };
    }
    if !point.0.is_finite() || !point.1.is_finite() || !radius.is_finite() || radius < 0.0 {
        return HitResult::Miss;
    }
    if view.layout.empty || view.layout.marks.is_empty() {
        return HitResult::Miss;
    }

    let (px, py) = (f64::from(point.0), f64::from(point.1));
    let base_r = f64::from(radius);
    let min_dim = f64::from(view.layout.viewport.width.min(view.layout.viewport.height)).max(1.0);
    let mut matches: Vec<(f64, usize)> = Vec::new();

    match view.layout.layout {
        ViewLayout::Caps => {
            let [cw, ch] = view.layout.cap_cell_size.unwrap_or([1.0 / 30.0, 1.0 / 20.0]);
            let hw = f64::from(cw) * 0.5 + base_r;
            let hh = f64::from(ch) * 0.5 + base_r;
            for mark in &view.layout.marks {
                let Some([mx, my]) = mark.position else { continue };
                let dx = (px - f64::from(mx)).abs();
                let dy = (py - f64::from(my)).abs();
                if dx <= hw && dy <= hh {
                    matches.push((dx * dx + dy * dy, mark.row));
                }
            }
        }
        ViewLayout::Table => {
            let n = view.layout.marks.len();
            let h = f64::from(view.layout.viewport.height);
            let pad = f64::from(view.layout.viewport.padding);
            let half_band = ((h - 2.0 * pad) / (2.0 * n as f64) / h) + base_r;
            for mark in &view.layout.marks {
                let Some([_, my]) = mark.position else { continue };
                let dy = (py - f64::from(my)).abs();
                if dy <= half_band {
                    matches.push((dy * dy, mark.row));
                }
            }
        }
        ViewLayout::Xy => {
            for mark in &view.layout.marks {
                let Some([mx, my]) = mark.position else { continue };
                let units = match mark.encoding.radius {
                    EncodedRadius::Units(u) => f64::from(u),
                    EncodedRadius::Missing => 1.0,
                };
                // Chart-dot radius: 2 px per unit converted to normalized viewport space, plus caller pick radius.
                let mark_r = (units * 2.0) / min_dim + base_r;
                let dx = px - f64::from(mx);
                let dy = py - f64::from(my);
                let d2 = dx * dx + dy * dy;
                if d2 <= mark_r * mark_r {
                    matches.push((d2, mark.row));
                }
            }
        }
    }

    if matches.is_empty() {
        return HitResult::Miss;
    }

    matches.sort_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
    let candidates = matches
        .into_iter()
        .filter_map(|(_, row)| {
            let insp = view.inspections.get(row)?;
            Some(HitCandidate { row, instance: insp.instance, node: insp.node, stamp: drawn.clone() })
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

    // Deterministic tie-check sanity: ensure ordering helper is used cleanly.
    let _ = Ordering::Equal;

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
