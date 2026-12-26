//! When the rigid jumbling puzzle is finished: the facts of a [`State`] and the list of the pieces that are left.
//!
//! Finished means what it means in 600-cell-Full: every labelled sticker is home (owner, 25 December 2026). On the
//! lattice the facts and the list here equal those of [`c600_kernel::completion`] on the labels of the same state, in
//! every count, in both answers and in every row (`tests/completion.rs`, `agreed`: solved, turned, scrambled, macro
//! and random states, and the ends of shipped corrections).
//!
//! # When a piece is home
//!
//! - **Home**: the piece is on the lattice and its pose brings each of its labelled stickers to its home slot. That is
//!   every pose in S_A of KN1.7 ([`levels::sticker_stabiliser`]), not the first pose alone: the pose keeps the piece's
//!   chamber and the cell of each of its stickers.
//! - **Several poses bring some pieces home**, because no label shows their turn. Read from the model for every orbit
//!   (`the_pieces_that_several_poses_bring_home`): 12 poses for each of the 600 cell centres, 3 for each piece of
//!   orbits 0, 2, 15, 29 and 33, 2 for each piece of orbit 1, 15,000 pieces in all. Every other piece is home at the
//!   first pose alone.
//! - **Turned in place**: the piece is in its own chamber and at least one of its labels is not home. It is left.
//! - **Moved**: the piece is in another chamber.
//! - **Off the lattice**: the pose lies outside K+, so the piece covers no slot and has no labels to compare (A3,
//!   KN1.9). It is never home and never in its own colours, whichever way it stands.
//!
//! Legal turns alone leave pieces turned with every label home: 190 letters do it for two pieces of orbit 33 (the same
//! tests play them). For the centres it was computed once, on 25 December 2026, from the recorded whole solve
//! `word_3_300` of `research/jumbling/restoration/03-retained-group-and-lattice-restorer`: a centre lies in the cap of
//! its own grip alone, so its turn is the product of that grip's letters, and after the 300 random turns and the solve
//! 211 centres stand turned. A finish that asked for the first pose would refuse such a solve.
//!
//! # Exact poses are another question
//!
//! The exact identity of poses still decides elsewhere, and nothing here changes that: the pose digest of a state
//! ([`State::digest`]), the retained checkpoint, which compares it with its witness's
//! ([`levels::retained_checkpoint`]), the state that a reachability claim speaks of ([`levels::Reachability::at`]),
//! and protection inside Jumble, which refuses a twist that changes a protected piece's pose. They ask whether two
//! configurations are the same one. This module asks whether the solver is done.
//!
//! # Colours restored
//!
//! Every piece is on the lattice, no two pieces are in one chamber, and every sticker lies in its home cell. Two
//! pieces in one chamber come only from a raw table; then the labels are not total and the answer is no.
//!
//! Nothing here ranks pieces, chooses one or proposes a twist.

use c600_kernel::completion::moments::StateFacts;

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

/// How a piece that is left differs from home.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PieceIssue {
    Moved,
    TurnedInPlace,
    OffLattice,
}

/// One piece that is not home, in ascending piece order.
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

impl From<&CompletionFacts> for StateFacts {
    /// What the moment machine reads, so that a Jumble solve and a solve in 600-cell-Full earn their moments alike.
    fn from(facts: &CompletionFacts) -> StateFacts {
        StateFacts { complete: facts.complete, colours_restored: facts.colours_restored, left: facts.left }
    }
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

/// What a lattice pose keeps of a piece's home, read from the model. The facts and the list both ask this.
#[derive(Clone, Copy)]
struct Kept {
    /// The piece is in its own chamber: k(M(p)) = M(p).
    chamber: bool,
    /// Each of its stickers lies in its home cell: k fixes every cell that carries one.
    cells: bool,
}

impl Kept {
    #[inline]
    fn of(ctx: &Context, p: usize, k: u16) -> Kept {
        if k == 0 {
            return Kept { chamber: true, cells: true };
        }
        let perm = &ctx.kplus.perms[k as usize];
        Kept {
            chamber: ctx.model.signature(p).iter().all(|&e| ctx.model.in_sig(p, perm[e as usize] as usize)),
            cells: ctx.model.hosts(p).iter().all(|&f| perm[f as usize] == f),
        }
    }

    /// Every labelled sticker is home: a chamber has at most one slot on a cell, so the same chamber and the same
    /// cells are the same slots.
    #[inline]
    fn home(self) -> bool {
        self.chamber && self.cells
    }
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
            Some(Some(k)) => {
                let kept = Kept::of(ctx, p, k);
                let (home, turned) = (kept.home(), kept.chamber && !kept.cells);
                row.home += usize::from(home);
                totals.home += usize::from(home);
                row.turned_in_place += usize::from(turned);
                totals.turned_in_place += usize::from(turned);
                row.position_wrong += usize::from(!kept.chamber);
                totals.position_wrong += usize::from(!kept.chamber);
                row.colour_home += usize::from(kept.cells);
                totals.colour_home += usize::from(kept.cells);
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

/// Lists every piece that is not home, in ascending piece order. Built only when asked.
pub fn left_pieces(ctx: &Context, state: &State) -> Result<Vec<LeftPiece>, EngineError> {
    let pose_ids = state.pose_ids();
    if pose_ids.len() != NP {
        return Err(EngineError(format!("state holds {} pieces, expected {NP}", pose_ids.len())));
    }
    let pose_k: Vec<Option<u16>> = state.poses().iter().map(Pose::kidx).collect();
    let mut tables = None;
    let mut out = Vec::new();

    for (p, &pid) in pose_ids.iter().enumerate() {
        let Some(&k) = pose_k.get(pid as usize) else {
            return Err(EngineError(format!("piece {p} names pose {pid} out of range")));
        };
        let (stands, issue) = match k {
            None => (None, PieceIssue::OffLattice),
            Some(k) => {
                let kept = Kept::of(ctx, p, k);
                if kept.home() {
                    continue;
                }
                if kept.chamber {
                    (Some(p), PieceIssue::TurnedInPlace)
                } else {
                    if tables.is_none() {
                        tables = Some(levels::tables(ctx)?);
                    }
                    let tables = tables.as_ref().expect("set above");
                    (Some(tables.image(ctx, p, k) as usize), PieceIssue::Moved)
                }
            }
        };
        out.push(LeftPiece { piece: p, orbit: ctx.model.orbit_id[p] as i32, stands, belongs: p, issue });
    }

    Ok(out)
}
