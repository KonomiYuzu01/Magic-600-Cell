//! The last look before a commit (K2; the owner, 31 December 2026, Q5.1; ADR-D01.11): how many pieces of each orbit that
//! the pending preview moves are home before it and after it, and where a piece that the solver named goes.
//!
//! All of it is read from the preview that the layer holds and from the facts of the head that it starts from
//! ([`CommandLayer::completion`]). A preview that is out of date and a hidden scramble tell nothing. A read changes
//! nothing, ranks nothing and says nothing of whether the word is a good one.

use c600_jumble::levels;
use c600_jumble::state::Pose;
use c600_kernel::PIECES;

use super::completion::pose_home;
use super::*;

/// An orbit that the pending preview moves: its pieces, and how many of them are home before it and after it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HomeCount {
    pub orbit: usize,
    pub pieces: usize,
    pub before: usize,
    pub after: usize,
}

/// The positions where a piece stands before the pending preview and after it; `None` off the lattice.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Goes {
    pub piece: i64,
    pub from: Option<i64>,
    pub to: Option<i64>,
}

impl<S: Store> CommandLayer<S> {
    fn looked_at(&self) -> bool {
        self.preview_fresh() && self.word_preview().is_none_or(|word| !word.hidden)
    }

    /// The orbits that the pending preview moves, ascending; `None` when no preview tells it or the facts of the head are
    /// not known.
    pub fn preview_homes(&self) -> Result<Option<Vec<HomeCount>>, Error> {
        let Some(facts) = self.completion().facts.filter(|_| self.looked_at()) else { return Ok(None) };
        // Whether the piece whose home is a position is there before and after, for each position that the word touches.
        let mut touched: Vec<Option<(bool, bool)>> = vec![None; PIECES];
        if let Some(preview) = self.preview() {
            let (homes, labels) = (self.home_slots()?, self.current.labels());
            let mut after = labels.to_vec();
            for (&from, &to) in preview.effect.source().iter().zip(preview.effect.destination()) {
                after[to as usize] = labels[from as usize];
            }
            for &slot in preview.effect.source() {
                let position = homes.position_of(slot as usize);
                let own = |labels: &[i32]| homes.of(position).iter().all(|&slot| labels[slot as usize] as u32 == slot);
                touched[position].get_or_insert_with(|| (own(labels), own(&after)));
            }
        } else if let (Some(word), Some(twists)) = (self.word_preview(), &self.twists) {
            for (piece, touched) in touched.iter_mut().enumerate() {
                let (was, is) = (word.start.pose_of(piece), word.end.pose_of(piece));
                *touched = (was != is).then(|| {
                    let home = |pose: &Pose| pose_home(&twists.context, piece, pose);
                    (home(was), home(is))
                });
            }
        }
        let mut rows = Vec::new();
        for (orbit, members) in self.orbit_members()?.iter().enumerate() {
            let moved: Vec<(bool, bool)> = members.iter().filter_map(|&at| touched[at as usize]).collect();
            if let (false, Some(row)) = (moved.is_empty(), facts.orbits.iter().find(|row| row.orbit == orbit as i32)) {
                let (left, came) = (moved.iter().filter(|at| at.0).count(), moved.iter().filter(|at| at.1).count());
                rows.push(HomeCount { orbit, pieces: row.pieces, before: row.home, after: row.home - left + came });
            }
        }
        Ok(Some(rows))
    }

    /// Where `piece` stands before the pending preview and after it; `None` when no preview tells it.
    pub fn preview_goes(&self, piece: i64) -> Result<Option<Goes>, Error> {
        let Some(at) = usize::try_from(piece).ok().filter(|&at| at < PIECES && self.looked_at()) else {
            return Ok(None);
        };
        if let Some(preview) = self.preview() {
            let homes = self.home_slots()?;
            let sticker = homes.of(at)[0] as i32;
            let Some(from) = self.current.labels().iter().position(|&label| label == sticker) else { return Ok(None) };
            let moved = preview.effect.source().iter().position(|&slot| slot as usize == from);
            let to = moved.map_or(from, |index| preview.effect.destination()[index] as usize);
            let stands = |slot: usize| Some(homes.position_of(slot) as i64);
            return Ok(Some(Goes { piece, from: stands(from), to: stands(to) }));
        }
        let (Some(word), Some(twists)) = (self.word_preview(), &self.twists) else { return Ok(None) };
        let tables =
            levels::tables(&twists.context).map_err(|error| Error::new(code::NAMED_OBJECT_INVALID, error.0))?;
        let stands = |pose: &Pose| pose.kidx().map(|turn| i64::from(tables.image(&twists.context, at, turn)));
        Ok(Some(Goes { piece, from: stands(word.start.pose_of(at)), to: stands(word.end.pose_of(at)) }))
    }
}
