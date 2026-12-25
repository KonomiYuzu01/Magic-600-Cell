//! Completion facts for the rigid jumbling puzzle (exact poses over Q(sqrt 5) and K+).
//!
//! # How `state.rs` and `observe.rs` represent poses, positions, and off-lattice pieces
//!
//! In [`crate::state::State`], every physical piece `p` in `0..177,120` has an exact pose interned in a canonical
//! pose table: `Pose::K(0)` is the exact identity rotation, `Pose::K(k)` for `k` in `1..7200` is a non-identity
//! lattice rotation in `K+`, and `Pose::M(matrix)` is an exact rotation matrix outside `K+`. A piece is on the
//! lattice iff its pose is `Pose::K(_)`, and off the lattice iff its pose is `Pose::M(_)`. As [`crate::observe`]
//! and [`crate::levels`] define it, a lattice piece `p` with pose `Pose::K(k)` occupies the chamber whose
//! signature is `k(M(p))`, while an off-lattice piece has no lattice chamber and no label projection.
//!
//! # Definitions
//!
//! - **Complete**: every one of the `177,120` pieces (fixed cell centres in orbit `-1` included) stands at home
//!   with the exact identity pose `Pose::K(0)`, never within a numeric tolerance. Turning a piece in place by a
//!   non-identity symmetry element of its chamber (for example, turning a fixed cell centre by `A4_c \ {I}`)
//!   leaves labels unchanged in 600-cell-Full but is NOT complete here.
//! - **Colours restored**: every piece is on the lattice (`off_lattice == 0`), no two pieces occupy the same
//!   chamber (collision-free), and every lattice piece `p` with pose `Pose::K(k)` fixes every host cell carrying
//!   one of its stickers (`kplus.perms[k][f] == f` for all `f` in `model.hosts(p)`).
//!   - **Why an off-lattice piece is never colour-home**: an exact pose `g` outside `K+` does not preserve the
//!     600-cell facet lattice, so its posed region does not occupy any valid sticker slot of a cell and its label
//!     projection `pi(X)` is undefined/partial (state contract A3, KN1.9).
//!   - **Agreement with 600-cell-Full on the lattice**: on any collision-free lattice configuration, A3's slot
//!     action maps a sticker whose home slot `s` lies on cell `f = s / 433` to a slot on cell `k(f)`. Therefore
//!     `labels[d] / 433 == d / 433` for every sticker of piece `p` iff `k(f) == f` for every host cell `f` of `p`,
//!     so `colours_restored` (and every orbit's `colour_home` count) equals `c600-kernel::completion` on the
//!     projected labels `levels::labels(ctx, state)`.
//! - **Left pieces**: every piece whose pose is not `Pose::K(0)`, listed in ascending piece order only when
//!   explicitly requested via [`left_pieces`]. Nothing here ranks pieces or proposes a twist.

use crate::levels;
use crate::model::NP;
use crate::state::{EngineError, Pose, State};
use crate::Context;

const ORBITS: usize = 35;

/// Per-orbit completion counts (`orbit == -1` is the 600 fixed cell centres; `0..=34` are the 35 moving orbits).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OrbitCompletion {
    pub orbit: i32,
    pub pieces: usize,
    pub home: usize,
    pub position_wrong: usize,
    pub turned_in_place: usize,
    pub off_lattice: usize,
    pub colour_home: usize,
}

/// Total completion counts over all `177,120` physical pieces.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CompletionTotals {
    pub pieces: usize,
    pub home: usize,
    pub position_wrong: usize,
    pub turned_in_place: usize,
    pub off_lattice: usize,
    pub colour_home: usize,
}

/// How a piece that is not at the exact identity pose differs from home.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PieceIssue {
    Moved,
    TurnedInPlace,
    OffLattice,
}

/// One piece whose exact pose is not the identity, in ascending piece order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LeftPiece {
    pub piece: usize,
    pub orbit: i32,
    /// The lattice chamber the piece stands in, or `None` when the piece is off the lattice.
    pub stands: Option<usize>,
    pub belongs: usize,
    pub issue: PieceIssue,
}

/// Completion facts of a jumbling configuration. Does not allocate the list of left pieces until requested.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CompletionFacts {
    /// One row for orbit `-1` (centres) followed by orbits `0..=34`, in ascending orbit order.
    pub orbits: Vec<OrbitCompletion>,
    pub totals: CompletionTotals,
    pub complete: bool,
    pub colours_restored: bool,
    pub left: usize,
    pub off_lattice: usize,
}

fn empty_orbits() -> [OrbitCompletion; ORBITS + 1] {
    std::array::from_fn(|i| OrbitCompletion {
        orbit: i as i32 - 1,
        pieces: 0,
        home: 0,
        position_wrong: 0,
        turned_in_place: 0,
        off_lattice: 0,
        colour_home: 0,
    })
}

/// Whether `k` in `K+` carries piece `p` back to its own chamber (`k(M(p)) == M(p)`).
#[inline]
fn fixes_chamber(ctx: &Context, p: usize, k: u16) -> bool {
    let perm = &ctx.kplus.perms[k as usize];
    ctx.model.signature(p).iter().all(|&e| ctx.model.in_sig(p, perm[e as usize] as usize))
}

/// Whether `k` in `K+` fixes every host cell carrying a sticker of piece `p`.
#[inline]
fn fixes_host_cells(ctx: &Context, p: usize, k: u16) -> bool {
    let perm = &ctx.kplus.perms[k as usize];
    ctx.model.hosts(p).iter().all(|&f| perm[f as usize] == f)
}

/// Verifies that no two pieces occupy the same chamber on a lattice state (`off_lattice == 0`).
fn lattice_collision_free(ctx: &Context, pose_ids: &[u32], pose_k: &[Option<u16>]) -> Result<bool, EngineError> {
    let tables = levels::tables(ctx)?;
    let mut occupied = vec![false; NP];
    for (p, &pid) in pose_ids.iter().enumerate() {
        let Some(k) = pose_k[pid as usize] else {
            return Ok(false);
        };
        let chamber = if k == 0 { p } else { tables.image(ctx, p, k) as usize };
        if std::mem::replace(&mut occupied[chamber], true) {
            return Ok(false);
        }
    }
    Ok(true)
}

/// Exact completion facts for a jumbling [`State`].
pub fn facts(ctx: &Context, state: &State) -> Result<CompletionFacts, EngineError> {
    let poses = state.poses();
    let pose_ids = state.pose_ids();
    if pose_ids.len() != NP {
        return Err(EngineError(format!("state holds {} pieces, expected {NP}", pose_ids.len())));
    }
    let pose_k: Vec<Option<u16>> = poses.iter().map(Pose::kidx).collect();

    let mut orbits = empty_orbits();
    let mut totals = CompletionTotals::default();
    let orbit_id = &ctx.model.orbit_id;

    for (p, &pid) in pose_ids.iter().enumerate() {
        let orbit_idx = (orbit_id[p] + 1) as usize;
        let row = &mut orbits[orbit_idx];
        row.pieces += 1;
        totals.pieces += 1;

        match pose_k.get(pid as usize).copied() {
            Some(Some(0)) => {
                row.home += 1;
                row.colour_home += 1;
                totals.home += 1;
                totals.colour_home += 1;
            }
            Some(Some(k)) => {
                if fixes_chamber(ctx, p, k) {
                    row.turned_in_place += 1;
                    totals.turned_in_place += 1;
                } else {
                    row.position_wrong += 1;
                    totals.position_wrong += 1;
                }
                if fixes_host_cells(ctx, p, k) {
                    row.colour_home += 1;
                    totals.colour_home += 1;
                }
            }
            Some(None) => {
                row.off_lattice += 1;
                totals.off_lattice += 1;
            }
            None => return Err(EngineError(format!("piece {p} names pose {pid} out of range"))),
        }
    }

    let left = totals.pieces - totals.home;
    let complete = left == 0;
    let colours_restored = if totals.off_lattice == 0 && totals.colour_home == totals.pieces {
        if complete {
            true
        } else {
            lattice_collision_free(ctx, pose_ids, &pose_k)?
        }
    } else {
        false
    };

    Ok(CompletionFacts {
        orbits: orbits.to_vec(),
        totals,
        complete,
        colours_restored,
        left,
        off_lattice: totals.off_lattice,
    })
}

/// Lists every piece whose exact pose is not `Pose::K(0)`, in ascending piece order. Built only when asked.
pub fn left_pieces(ctx: &Context, state: &State) -> Result<Vec<LeftPiece>, EngineError> {
    let poses = state.poses();
    let pose_ids = state.pose_ids();
    if pose_ids.len() != NP {
        return Err(EngineError(format!("state holds {} pieces, expected {NP}", pose_ids.len())));
    }
    let pose_k: Vec<Option<u16>> = poses.iter().map(Pose::kidx).collect();

    let mut need_tables = false;
    for &pid in pose_ids {
        match pose_k.get(pid as usize).copied() {
            Some(Some(0)) | Some(None) => {}
            Some(Some(_)) => {
                need_tables = true;
                break;
            }
            None => return Err(EngineError(format!("pose {pid} out of range"))),
        }
    }
    let tables = if need_tables { Some(levels::tables(ctx)?) } else { None };
    let orbit_id = &ctx.model.orbit_id;
    let mut out = Vec::new();

    for (p, &pid) in pose_ids.iter().enumerate() {
        let orbit = orbit_id[p] as i32;
        match pose_k.get(pid as usize).copied() {
            Some(Some(0)) => {}
            Some(Some(k)) => {
                let stands = tables.as_ref().expect("tables built for non-identity lattice pose").image(ctx, p, k) as usize;
                let issue = if stands == p { PieceIssue::TurnedInPlace } else { PieceIssue::Moved };
                out.push(LeftPiece { piece: p, orbit, stands: Some(stands), belongs: p, issue });
            }
            Some(None) => {
                out.push(LeftPiece { piece: p, orbit, stands: None, belongs: p, issue: PieceIssue::OffLattice });
            }
            None => return Err(EngineError(format!("piece {p} names pose {pid} out of range"))),
        }
    }

    Ok(out)
}
