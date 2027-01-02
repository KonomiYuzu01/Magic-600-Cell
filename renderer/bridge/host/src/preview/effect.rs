//! P4-05: the certified effect of a word with Jumble off as a pose set over the adopted labels.
//!
//! The engine gives a word's effect as a map of slots: each slot whose sticker moves, and the slot that sticker goes
//! to. The core draws a preview as one rotation per piece over the labels it holds, so every position the effect moves
//! needs one rotation of the 600-cell that carries its region, and each of its stickers, to where the effect puts them.
//! A legal word is a product of rotations of K⁺, so there always is one (`tests/preview_commit.rs` proves it for all
//! 1,200 turns in both directions); where the region's own symmetry leaves several, the pictures are equal and the one
//! with the smallest number is taken. Nothing here judges a word: the effect is the engine's.
//!
//! [`At`] is the pending preview after any number of its letters, with Jumble off as such rotations and with Jumble
//! on (P4-06) as the engine's poses: what the window sees at the end and while it steps.

use std::sync::OnceLock;

use c600_command::{CommandLayer, Preview, WordPreview};
use c600_display::array::Array;
use c600_display::jumble::{self, approximate, SweptPlane};
use c600_display::plan::PosedInput;
use c600_jumble::levels::{self, Tables};
use c600_jumble::model::{CELL_SLOTS, NP, NS};
use c600_jumble::state::State;
use c600_jumble::twist::Twist;
use c600_jumble::Context as Exact;
use c600_kernel::Kernel;
use c600_session::JournalStore;

/// After how many positions the search for their rotations may stop: about 3 ms of it.
const PACE: usize = 1000;

/// The rotation of every position that an effect moves, in the order of the positions.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Rotations {
    /// (position, element of K⁺).
    moved: Vec<(u32, u16)>,
}

impl Rotations {
    /// The rotations of the effect that carries the sticker of slot `source[i]` to slot `destination[i]` and leaves
    /// every other sticker where it is. An effect that no rotations give is refused with the first position that has
    /// none.
    pub fn of(exact: &Exact, source: &[i32], destination: &[i32]) -> Result<Rotations, String> {
        Ok(Rotations::of_while(exact, source, destination, &mut || true)?.expect("nothing stops it"))
    }

    /// [`Rotations::of`], which asks `go_on` before every [`PACE`] positions; `None` once it says no.
    pub(crate) fn of_while(
        exact: &Exact,
        source: &[i32],
        destination: &[i32],
        go_on: &mut dyn FnMut() -> bool,
    ) -> Result<Option<Rotations>, String> {
        let tables = levels::tables(exact).map_err(|error| error.to_string())?;
        let slot_piece = &exact.model.slot_piece;
        let mut to: Vec<u32> = (0..NS as u32).collect();
        let mut moves = vec![false; NP];
        let slot =
            |slot: i32| usize::try_from(slot).ok().filter(|&s| s < NS).ok_or(format!("the effect names slot {slot}"));
        for (&from, &dest) in source.iter().zip(destination) {
            let (from, dest) = (slot(from)?, slot(dest)?);
            to[from] = dest as u32;
            moves[slot_piece[from] as usize] = true;
        }
        let mut stabilisers: Vec<Option<Vec<u16>>> = vec![None; exact.regions.reps.len()];
        let mut moved = Vec::new();
        for (n, p) in (0..NP).filter(|&p| moves[p]).enumerate() {
            if n % PACE == 0 && !go_on() {
                return Ok(None);
            }
            let slots = tables.slots(p);
            let q = slot_piece[to[slots[0] as usize] as usize] as usize;
            let ((orbit, from), (reached, into)) = (exact.regions.rep_of(p), exact.regions.rep_of(q));
            let missing = || format!("no rotation carries the stickers of position {p} to where the effect puts them");
            if orbit != reached {
                return Err(missing());
            }
            if stabilisers[orbit].is_none() {
                let own = levels::region_stabiliser(exact, exact.regions.reps[orbit] as usize);
                stabilisers[orbit] = Some(own.map_err(|error| error.to_string())?);
            }
            let kp = &exact.kplus;
            let back = kp.inv[from as usize];
            let mut turns: Vec<u16> =
                stabilisers[orbit].iter().flatten().map(|&own| kp.compose(into, kp.compose(own, back))).collect();
            turns.sort_unstable();
            let mut found = None;
            for turn in turns {
                if carries(exact, &tables, p, turn, &to)? {
                    found = Some(turn);
                    break;
                }
            }
            moved.push((p as u32, found.ok_or_else(missing)?));
        }
        Ok(Some(Rotations { moved }))
    }

    /// (position, element of K⁺) of every position the effect moves, ascending.
    pub fn moved(&self) -> &[(u32, u16)] {
        &self.moved
    }

    /// The pose set the core draws: pose 0 is the identity, which every other position keeps.
    pub fn posed(&self, exact: &Exact) -> Result<PosedInput, String> {
        let mut index = vec![0i32; NP];
        let mut poses = vec![0u16];
        let mut pose_of = vec![-1i32; exact.kplus.inv.len()];
        pose_of[0] = 0;
        for &(piece, turn) in &self.moved {
            let pose = &mut pose_of[turn as usize];
            if *pose < 0 {
                *pose = poses.len() as i32;
                poses.push(turn);
            }
            index[piece as usize] = *pose;
        }
        let mut rows = Vec::with_capacity(poses.len() * 16);
        for &turn in &poses {
            rows.extend(matrix(exact, turn)?);
        }
        let lattice: Vec<i32> = poses.iter().map(|&turn| i32::from(turn)).collect();
        Ok(PosedInput {
            pose_index: Array::i32s(vec![NP as u64], &index),
            poses: Array::f32s(vec![poses.len() as u64, 4, 4], &rows),
            pose_lattice: Array::i32s(vec![poses.len() as u64], &lattice),
        })
    }

    /// The pieces, by the position they start at, that stand in the cap `cap` after the effect, one byte per position:
    /// what the next turn of that cap carries.
    pub fn in_cap(&self, exact: &Exact, cap: usize) -> Result<Vec<u8>, String> {
        let tables = levels::tables(exact).map_err(|error| error.to_string())?;
        let mut at: Vec<u32> = (0..NP as u32).collect();
        for &(piece, turn) in &self.moved {
            at[tables.image(exact, piece as usize, turn) as usize] = piece;
        }
        let mut inside = vec![0u8; NP];
        for &place in exact.model.cap_members(cap) {
            inside[at[place as usize] as usize] = 1;
        }
        Ok(inside)
    }

    /// What turns the piece of `position`, the identity (0) where the effect leaves it.
    fn turn_of(&self, position: u32) -> u16 {
        self.moved.iter().find(|&&(moved, _)| moved == position).map_or(0, |&(_, turn)| turn)
    }

    /// One byte per position: whether the effect moves it.
    pub fn mask(&self) -> Vec<u8> {
        let mut mask = vec![0u8; NP];
        for &(piece, _) in &self.moved {
            mask[piece as usize] = 1;
        }
        mask
    }
}

/// The matrix of element `turn` of K⁺ as the core takes it. The exact numbers take most of a preview's time, so each
/// element's matrix is kept once it was asked for, for the first model that asks.
fn matrix(exact: &Exact, turn: u16) -> Result<[f32; 16], String> {
    static KEPT: OnceLock<(String, Vec<OnceLock<[f32; 16]>>)> = OnceLock::new();
    let (model, rows) =
        KEPT.get_or_init(|| (exact.model.model_id.clone(), exact.kplus.inv.iter().map(|_| OnceLock::new()).collect()));
    let kept = rows.get(turn as usize).filter(|_| *model == exact.model.model_id);
    if let Some(row) = kept.and_then(OnceLock::get) {
        return Ok(*row);
    }
    let mut row = [0f32; 16];
    for (at, entry) in row.iter_mut().zip(exact.kplus.matrix(turn, &exact.model).iter().flatten()) {
        *at = approximate(entry).ok_or_else(|| format!("rotation {turn} has no finite matrix"))?;
    }
    Ok(kept.map_or(row, |kept| *kept.get_or_init(|| row)))
}

/// Whether the rotation `turn` puts every sticker of position `p` where `to` does. The cells decide most of the wrong
/// ones, and the engine's slot action, which checks the frames too, has the last word.
fn carries(exact: &Exact, tables: &Tables, p: usize, turn: u16, to: &[u32]) -> Result<bool, String> {
    let cells = &exact.kplus.perms[turn as usize];
    let cell = |slot: u32| slot as usize / CELL_SLOTS;
    if tables.slots(p).iter().any(|&slot| usize::from(cells[cell(slot)]) != cell(to[slot as usize])) {
        return Ok(false);
    }
    let reached = tables.piece_slots(exact, p, turn).map_err(|error| error.to_string())?;
    Ok(tables.slots(p).iter().zip(reached).all(|(&slot, reached)| to[slot as usize] == reached))
}

/// What a session's pending preview is read from.
#[derive(Clone, Copy)]
pub(crate) struct Session<'a> {
    pub(crate) kernel: &'a Kernel,
    pub(crate) exact: &'a Exact,
    pub(crate) layer: &'a CommandLayer<JournalStore>,
}

/// A preview of either kind.
#[derive(Clone, Copy)]
pub(crate) enum Built<'a> {
    Retained(&'a Preview),
    Word(&'a WordPreview),
}

impl<'a> Session<'a> {
    /// The pending preview.
    pub(crate) fn built(&self) -> Result<Built<'a>, String> {
        let retained = self.layer.preview().map(Built::Retained);
        retained.or(self.layer.word_preview().map(Built::Word)).ok_or_else(|| "no preview is pending".to_owned())
    }

    /// How many letters the pending preview has.
    pub(crate) fn letters(&self) -> Result<usize, String> {
        Ok(match self.built()? {
            Built::Retained(preview) => preview.effect.primitive_count,
            Built::Word(preview) => preview.word.len(),
        })
    }

    /// The twist of the pending preview's letter `index`.
    fn twist(&self, index: usize) -> Result<Twist, String> {
        let missing = || "the preview has no such letter".to_owned();
        match (self.layer.preview(), self.layer.word_preview()) {
            (Some(preview), _) => {
                let letters = self.kernel.letters(&preview.recipe).map_err(|error| format!("{error:?}"))?;
                let letter = letters.get(index).ok_or_else(missing)?;
                levels::primitive(self.exact, i64::from(*letter)).map_err(|error| error.to_string())
            }
            (_, Some(preview)) => preview.word.get(index).cloned().ok_or_else(missing),
            _ => Err(missing()),
        }
    }
}

/// The pieces of the pending preview after some of its letters.
pub(crate) enum At {
    /// Jumble off: the rotations over the adopted labels.
    Turned(Rotations),
    /// Jumble on: the poses.
    Posed(State),
}

/// What the next letter turns: the plane it sweeps, when it has one, and the pieces it carries, one byte each.
pub(crate) type Turning = (Option<SweptPlane>, Vec<u8>);

impl At {
    /// The pending preview after its first `first` letters.
    pub(crate) fn of(session: Session<'_>, first: usize) -> Result<At, String> {
        let Session { kernel, exact, layer } = session;
        if let Some(word) = layer.word_preview() {
            return word.prefix(exact, first).map(At::Posed).map_err(|error| error.detail);
        }
        let preview = layer.preview().ok_or("no preview is pending")?;
        if first == 0 {
            return Ok(At::Turned(Rotations::default()));
        }
        let turned = |effect: &c600_kernel::Effect| Rotations::of(exact, effect.source(), effect.destination());
        if first >= preview.effect.primitive_count {
            return turned(&preview.effect).map(At::Turned);
        }
        let letters = kernel.letters(&preview.recipe).map_err(|error| format!("{error:?}"))?;
        let recipe = layer.recipe_of(&letters[..first]).map_err(|error| error.detail)?;
        turned(&kernel.effect(&recipe).map_err(|error| format!("{error:?}"))?).map(At::Turned)
    }

    /// The pose set the core draws.
    pub(crate) fn posed(&self, exact: &Exact) -> Result<PosedInput, String> {
        match self {
            At::Turned(rotations) => rotations.posed(exact),
            At::Posed(state) => jumble::posed(exact, state).map_err(|error| format!("Preview poses: {error:?}")),
        }
    }

    /// The pieces of the 35 orbits that end elsewhere than the preview `built` starts, one byte each.
    pub(crate) fn moved(&self, exact: &Exact, built: Built<'_>) -> Vec<u8> {
        match (self, built) {
            (At::Turned(rotations), _) => rotations.mask(),
            (At::Posed(state), Built::Word(word)) => {
                let orbit = &exact.model.orbit_id;
                let moves = |p: usize| orbit[p] >= 0 && state.pose_of(p) != word.start().pose_of(p);
                (0..NP).map(|p| u8::from(moves(p))).collect()
            }
            (At::Posed(_), Built::Retained(_)) => vec![0; NP],
        }
    }

    /// The slot where these pieces have `sticker`, which the adopted state has in `slot`; `None` off the lattice.
    pub(crate) fn seen(&self, exact: &Exact, sticker: u32, slot: u32) -> Result<Option<u32>, String> {
        let (home, turn) = match self {
            At::Turned(rotations) => (slot, rotations.turn_of(exact.model.slot_piece[slot as usize])),
            At::Posed(state) => match state.pose_of(exact.model.slot_piece[sticker as usize] as usize).kidx() {
                Some(turn) => (sticker, turn),
                None => return Ok(None),
            },
        };
        let tables = levels::tables(exact).map_err(|error| error.to_string())?;
        let piece = exact.model.slot_piece[home as usize] as usize;
        let placed = tables.piece_slots(exact, piece, turn).map_err(|error| error.to_string())?;
        Ok(tables.slots(piece).iter().position(|&of| of == home).map(|at| placed[at]))
    }

    /// What letter `first + 1` turns, from the pieces after the first `first`.
    pub(crate) fn turning(&self, session: Session<'_>, first: usize) -> Result<Turning, String> {
        let twist = session.twist(first)?;
        // The exact pieces are drawn also when the engine names no plane to sweep them in.
        let plane = jumble::swept_plane(&twist).unwrap_or(None);
        let carried = match self {
            At::Turned(rotations) => rotations.in_cap(session.exact, twist.grip)?,
            At::Posed(state) => {
                let outcome =
                    state.clone().apply(session.exact, &twist, None, &[]).map_err(|error| error.to_string())?;
                let mut carried = vec![0u8; NP];
                outcome.inside.iter().for_each(|&piece| carried[piece as usize] = 1);
                carried
            }
        };
        Ok((plane, carried))
    }
}

/// A preview at its end as the core draws it. It reads the preview and the exact model alone, so the worker that computed
/// a long word makes its picture too ([`crate::computing`]).
pub(crate) struct Whole {
    pub(crate) at: At,
    pub(crate) moved: Vec<u8>,
    pub(crate) pose: PosedInput,
}

impl Whole {
    /// The picture of `built`; `None` once `go_on` says no.
    pub(crate) fn of(
        exact: &Exact,
        built: Built<'_>,
        go_on: &mut dyn FnMut() -> bool,
    ) -> Result<Option<Whole>, String> {
        let at = match built {
            Built::Retained(preview) => {
                let (source, destination) = (preview.effect.source(), preview.effect.destination());
                let Some(rotations) = Rotations::of_while(exact, source, destination, go_on)? else { return Ok(None) };
                At::Turned(rotations)
            }
            Built::Word(word) => At::Posed(word.end().clone()),
        };
        if !go_on() {
            return Ok(None);
        }
        let moved = at.moved(exact, built);
        Ok(Some(Whole { pose: at.posed(exact)?, moved, at }))
    }
}
