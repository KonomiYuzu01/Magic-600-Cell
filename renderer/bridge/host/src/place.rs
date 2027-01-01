//! Where pieces are now (K2, draft): the slots and the cells of a piece's stickers and whether it is home, for the piece
//! that the window shows as selected and those that its cards follow.
//!
//! [`m6h_piece_places`] is a table lookup by piece ID. It runs on the frame thread and waits for nothing: neither for a
//! batch of keys in flight nor for the tables of a jumbled solve. It mints no token, starts no job of the session, writes
//! nothing to the journal and chooses no piece.
//!
//! ## An answer
//!
//! `{"version", "status": "pending"}` while the session or a table is away: the window asks again in a later frame. Else
//! `{"version", "status": "ready", "opening", "revision", "pieces"}`. `opening` names this opening of the solve, which no
//! other one has, and `revision` is the adopted engine revision, which is the session's head: the places are those of the
//! picture that is shown. `pieces` has one entry for each piece asked for, in the order of the question:
//! `{"piece", "lattice", "home", "stickers", "slots", "cells"}`.
//!
//! - `stickers` are the piece's stickers by their home slots, ascending. `slots[i]` is the slot that holds `stickers[i]`
//!   now, and `cells[i]` is that slot's cell.
//! - `home` says that every sticker is in its home slot.
//! - A piece off the lattice has no slot and no cell: `lattice` is false, `slots` and `cells` are null, and it is not home.

use std::sync::Arc;
use std::thread;

use c600_jumble::levels::{self, Tables};
use c600_jumble::model::CELL_SLOTS;
use c600_jumble::Context as Exact;
use c600_kernel::json::{self, Value};
use c600_kernel::PiecePosition;
use c600_render::abi::PIECES;

use crate::keys::Wait;
use crate::services::stamped;
use crate::turns::Head;
use crate::{with_host, Failure, ShellHost, M6H_E_HOST, M6H_E_INVALID_ARGUMENT, M6H_E_SESSION, M6H_E_UNAVAILABLE};

/// The version of this module's answers.
pub const PLACES_VERSION: i64 = 1;
/// The most pieces of one question: the selected one and the followed ones of the window.
pub const PLACES_LIMIT: u32 = 64;

fn slots(slots: impl IntoIterator<Item = u32>) -> Value {
    Value::Array(slots.into_iter().map(|slot| Value::Int(i64::from(slot))).collect())
}

/// One piece's entry. `now` has the slot of each of its `stickers`, or is none for a piece off the lattice.
pub(crate) fn entry(piece: u32, stickers: &[u32], now: Option<&[u32]>) -> Value {
    let of = |each: fn(u32) -> u32| now.map_or(Value::Null, |now| slots(now.iter().map(|&slot| each(slot))));
    json::object([
        ("piece", Value::Int(i64::from(piece))),
        ("lattice", Value::Bool(now.is_some())),
        ("home", Value::Bool(now == Some(stickers))),
        ("stickers", slots(stickers.iter().copied())),
        ("slots", of(|slot| slot)),
        ("cells", of(|slot| slot / CELL_SLOTS as u32)),
    ])
}

/// The level tables, which give a jumbled piece its slots. They are built once, on a thread of their own, because a cold
/// build is too long for a frame.
#[derive(Default)]
pub(crate) struct Places {
    ready: Option<Arc<Tables>>,
    building: Option<thread::JoinHandle<Result<Arc<Tables>, String>>>,
}

impl Places {
    /// The tables, or none while they are built. A build that failed is told once, and the next question starts another.
    pub(crate) fn tables(&mut self, exact: &Arc<Exact>) -> Result<Option<Arc<Tables>>, Failure> {
        if let Some(building) = self.building.take_if(|building| building.is_finished()) {
            let built = building.join().unwrap_or_else(|_| Err("the build of the tables was lost".to_owned()));
            self.ready = Some(built.map_err(|error| (M6H_E_HOST, error))?);
        }
        if self.ready.is_none() && self.building.is_none() {
            let exact = exact.clone();
            let build = move || levels::tables(&exact).map_err(|error| error.0);
            let started = thread::Builder::new().name("m6h-places".to_owned()).spawn(build);
            self.building = Some(started.map_err(|e| (M6H_E_HOST, format!("no thread for the tables: {e}")))?);
        }
        Ok(self.ready.clone())
    }
}

impl Drop for Places {
    /// The library must not go away under the thread.
    fn drop(&mut self) {
        if let Some(building) = self.building.take() {
            let _ = building.join();
        }
    }
}

impl ShellHost {
    /// The entries of `pieces` on the session's head, which the caller found to be the adopted revision; none while the
    /// tables are built.
    fn places(&mut self, pieces: &[u32]) -> Result<Option<Vec<Value>>, Failure> {
        let turns = self.turns.as_mut().ok_or_else(|| (M6H_E_SESSION, "no session is open".to_owned()))?;
        match turns.head().map_err(|e| (M6H_E_SESSION, e))? {
            Head::Retained(state) => {
                let named: Vec<i64> = pieces.iter().map(|&piece| i64::from(piece)).collect();
                let found = self.kernel.positions(&state, &named).map_err(|e| (M6H_E_SESSION, e.to_string()))?;
                let unsigned = |slots: &[i32]| slots.iter().map(|&slot| slot as u32).collect::<Vec<u32>>();
                let one = |(at, &piece): (&PiecePosition, &u32)| {
                    entry(piece, &unsigned(&at.home), Some(&unsigned(&at.slots)))
                };
                Ok(Some(found.iter().zip(pieces).map(one).collect()))
            }
            Head::Jumbled(exact, state) => {
                let Some(tables) = self.places.tables(&exact)? else { return Ok(None) };
                let one = |&piece: &u32| {
                    let at = piece as usize;
                    let turned = state.pose_of(at).kidx().map(|k| tables.piece_slots(&exact, at, k)).transpose();
                    let now = turned.map_err(|error| (M6H_E_HOST, error.0))?;
                    Ok(entry(piece, tables.slots(at), now.as_deref()))
                };
                pieces.iter().map(one).collect::<Result<_, _>>().map(Some)
            }
        }
    }
}

/// Writes where the `count` pieces of `pieces` are at the adopted engine revision `revision` ([`crate::m6h_answer`]; the
/// module's documentation has the form). It answers [`M6H_E_UNAVAILABLE`] when `revision` is not the adopted one, or when
/// the session's head is past it: an answer is never of another picture than the one that is shown.
///
/// # Safety
///
/// The handle is live and exclusively owned. `pieces` points to `count` readable u32s.
#[no_mangle]
pub unsafe extern "C" fn m6h_piece_places(
    handle: *mut ShellHost,
    revision: u64,
    pieces: *const u32,
    count: u32,
) -> i32 {
    // SAFETY: the contract.
    unsafe {
        with_host(handle, |shell| {
            if pieces.is_null() || !(1..=PLACES_LIMIT).contains(&count) {
                return Err((M6H_E_INVALID_ARGUMENT, format!("a question names 1 to {PLACES_LIMIT} pieces")));
            }
            let pieces = std::slice::from_raw_parts(pieces, count as usize);
            if pieces.iter().any(|&piece| piece as usize >= PIECES) {
                return Err((M6H_E_INVALID_ARGUMENT, format!("a piece is 0 to {}", PIECES - 1)));
            }
            let mut found = None;
            if shell.settle_keys(Wait::No)? {
                if revision != shell.revision || revision != shell.assigned {
                    return Err((M6H_E_UNAVAILABLE, "the picture of these places is no longer current".to_owned()));
                }
                found = shell.places(pieces)?;
            }
            let version = ("version", Value::Int(PLACES_VERSION));
            let status = |status: &str| ("status", Value::String(status.to_owned()));
            let answer = match found {
                None => json::object([version, status("pending")]),
                Some(found) => {
                    let revision = ("revision", Value::Int(revision as i64));
                    let ready = json::object([version, status("ready"), revision, ("pieces", Value::Array(found))]);
                    stamped(ready, &shell.opening)
                }
            };
            shell.answer = answer.canonical();
            Ok(())
        })
    }
}
