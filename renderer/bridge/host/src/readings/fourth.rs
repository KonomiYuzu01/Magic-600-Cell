//! The picture of the fourth direction (ADR-D01.87; the ADR round, P13, version A, draft): the stage that ships for it, and
//! how much of the puzzle it pushes. The stage is a text like any of the solver's own ([`crate::own_stage`]), and the core
//! knows nothing of it: the depth is a number in the text, so another depth is another text.
//!
//! | Request | `value` of the answer |
//! |---|---|
//! | `{"read": "view.fourth", "eye", "stop"[, "named"]}` | the depth of a stop of the slider, its text and its counts |
//! | `{"read": "view.fourth", "eye", "depth"[, "named"]}` | the counts at the depth of a text, for a view that was turned |
//!
//! - `eye` is the last row of the 4D turn that the view draws with, four numbers of length 1: the product with it is how
//!   near to the eye a point stands. Pushed is what stands nearer than the depth, by the middles of the cells.
//! - `stop` is 0 to [`STOPS`]. At 0 nothing is pushed: `depth`, `source` and `text` are null, and the window takes the stage
//!   out, which leaves the ordinary picture. Each further stop pushes as much or more. Its depth lies in the middle of a gap
//!   between the cells, so that none stands on it, and leaves one cell or more on either side.
//! - `depth` is the number as `text` has it, a string. The request gives back one that an answer gave.
//! - The value is `{"depth", "stop", "cells", "pieces", "partly", "off", "named", "source", "text"}`:
//!   - `cells` is how many of the 600 cells are pushed. `pieces` is how many pieces are, with all their cells, and `partly`
//!     how many have some of them pushed and others not. No piece is in both, and none is counted twice.
//!   - With Jumble on, each piece is counted where it is posed. `off` is how many stand off the lattice; once there is one,
//!     the puzzle has no 600 cells to count, and `cells` is null. With Jumble off `off` is 0.
//!   - `named` is null, or `{"pieces", "pushed", "partly"}` of the pieces that the request names by their numbers, where they
//!     stand now: what the last turn moved, or what a conflict names. They are pushed like all others and keep their marks,
//!     and the window can say how many they are.
//!   - `text` is the stage with the depth in it, for a `stop` alone, and `source` its SHA-256, which the own view tells of
//!     what it draws. So the window knows which picture its numbers are of.
//!
//! The counts hold for the revision in the answer. No filter, lock or layer has a part in them, as none has in the stage.

use std::collections::BTreeSet;
use std::sync::{Arc, Mutex, PoisonError};

use c600_command::{code, CommandLayer, Error, Store};
use c600_display::jumble::approximate64;
use c600_jumble::model::{Model, NP};
use c600_jumble::state::State;
use c600_jumble::Context as Exact;
use c600_kernel::json::{self, Value};

use super::{number, text};
use crate::services::text_digest;

/// The stops of the slider beside the first, which pushes nothing.
pub(crate) const STOPS: i64 = 20;
const SLOTS_OF_A_CELL: i32 = 433;
/// Cells whose middles are nearer to each other than this in the fourth direction stand at one depth.
const ONE_DEPTH: f64 = 1e-6;
/// The most places that a depth has behind the point of a binary number, so that binary32 holds it.
const PLACES: u32 = 23;
const SHIPPED: &str = include_str!("fourth.6cs");
/// The line of [`SHIPPED`] that names the depth.
const DEPTH: &str = "let depth = ~24\"0\";";

type Row = [f64; 4];

/// What the counts of one open solve are made of. A clone is the same ones.
#[derive(Clone, Default)]
pub(crate) struct Fourth(Arc<Mutex<Held>>);

#[derive(Default)]
struct Held {
    /// The middle of each cell at home, of length 1.
    middles: Vec<Row>,
    /// The matrix of each pose of the state with this digest, with Jumble on.
    poses: Option<(String, Vec<[Row; 4]>)>,
}

/// Where a piece stands to the depth, by the middles of its cells.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Side {
    Behind,
    Partly,
    Pushed,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Count {
    pushed: usize,
    partly: usize,
}

impl Count {
    fn of(sides: impl Iterator<Item = Side>) -> Count {
        sides.fold(Count::default(), |mut count, side| {
            count.pushed += usize::from(side == Side::Pushed);
            count.partly += usize::from(side == Side::Partly);
            count
        })
    }
}

enum At {
    Stop(i64),
    Depth(String, f64),
}

struct Asked {
    eye: Row,
    at: At,
    named: Option<Vec<i64>>,
}

impl Asked {
    fn of(asked: &Value) -> Result<Asked, Error> {
        let form = |why: &str| Error::new(code::ARGUMENT_FORM, format!("the picture of the fourth direction {why}"));
        let fields = asked.as_object().ok_or_else(|| form("is asked for with an object"))?;
        if fields.keys().any(|key| !matches!(key.as_str(), "eye" | "stop" | "depth" | "named")) {
            return Err(form("takes an eye, a stop or a depth, and the pieces to name"));
        }
        let eye = fields.get("eye").and_then(Value::as_array).and_then(|eye| {
            let eye: Vec<f64> = eye.iter().map(real).collect::<Option<_>>()?;
            let eye: Row = eye.try_into().ok()?;
            ((dot(&eye, &eye) - 1.0).abs() < 1e-3).then_some(eye)
        });
        let eye = eye.ok_or_else(|| form("needs the direction of the eye, four numbers of length 1"))?;
        let at = match (fields.get("stop"), fields.get("depth")) {
            (Some(stop), None) => stop.as_i64().filter(|stop| (0..=STOPS).contains(stop)).map(At::Stop),
            (None, Some(depth)) => depth.as_str().and_then(|depth| {
                let value = depth.parse().ok().filter(|&value| literal(value).as_deref() == Some(depth))?;
                Some(At::Depth(depth.to_owned(), value))
            }),
            _ => None,
        };
        let at = at.ok_or_else(|| form(&format!("needs a stop, 0 to {STOPS}, or a depth that it gave")))?;
        let named = fields.get("named").map(|named| {
            let piece = |one: &Value| one.as_i64().filter(|piece| (0..NP as i64).contains(piece));
            let named = named.as_array().filter(|named| named.len() <= NP)?;
            let named: Option<BTreeSet<i64>> = named.iter().map(piece).collect();
            Some(named?.into_iter().collect())
        });
        let named = match named {
            Some(None) => {
                return Err(form("names pieces by their numbers, 0 to 177,119, and no more of them than there are"))
            }
            named => named.flatten(),
        };
        Ok(Asked { eye, at, named })
    }
}

/// The value of `view.fourth`.
pub(super) fn read<S: Store>(fourth: &Fourth, layer: &CommandLayer<S>, asked: &Value) -> Result<Value, Error> {
    let Asked { eye, at, named } = Asked::of(asked)?;
    let unknown = || Error::new(code::ENGINE_LOST, "the exact model of the puzzle is not loaded");
    let exact = layer.exact_context().ok_or_else(unknown)?;
    let mut held = fourth.0.lock().unwrap_or_else(PoisonError::into_inner);
    if held.middles.is_empty() {
        held.middles = middles(&exact.model).ok_or_else(unknown)?;
    }
    let jumbled = layer.jumbled().map(|derived| derived.state());
    match jumbled {
        None => held.poses = None,
        Some(_) if held.poses.as_ref().is_some_and(|(of, _)| *of == layer.revision().digest) => {}
        Some(state) => {
            let poses = matrices(&exact, state).ok_or_else(unknown)?;
            held.poses = Some((layer.revision().digest.clone(), poses));
        }
    }
    let middles = &held.middles;
    let heights: Vec<f64> = middles.iter().map(|middle| dot(middle, &eye)).collect();
    let (stop, depth) = match at {
        At::Stop(0) => (Some(0), None),
        At::Stop(stop) => (Some(stop), Some(depth_of(&heights, stop))),
        At::Depth(depth, value) => (None, Some((depth, value))),
    };
    // Nothing stands nearer than this.
    let value = depth.as_ref().map_or(f64::INFINITY, |(_, value)| *value);

    // A cell of a piece stands as near to the eye as the cell's home does to the eye as the piece's pose sees it.
    let eyes = held.poses.as_ref().map(|(_, poses)| poses.iter().map(|pose| seen(pose, &eye)).collect::<Vec<_>>());
    let posed = jumbled.map(State::pose_ids).zip(eyes.as_deref());
    let stands = |piece: usize| {
        let eye = posed.map_or(&eye, |(ids, eyes)| &eyes[ids[piece] as usize]);
        side(exact.model.hosts(piece).iter().map(|&cell| dot(&middles[cell as usize], eye)), value)
    };
    let all = Count::of((0..NP).map(stands));
    let of_named = |pieces: Vec<i64>| -> Result<Value, Error> {
        // With Jumble off every place has its piece, and a named one may stand in the place of another.
        let in_place = |slots: &[i32]| side(slots.iter().map(|slot| heights[(slot / SLOTS_OF_A_CELL) as usize]), value);
        let of = match jumbled {
            Some(_) => Count::of(pieces.iter().map(|&piece| stands(piece as usize))),
            None => Count::of(layer.positions(&pieces)?.iter().map(|piece| in_place(&piece.slots))),
        };
        Ok(json::object([
            ("pieces", number(pieces.len() as u64)),
            ("pushed", number(of.pushed as u64)),
            ("partly", number(of.partly as u64)),
        ]))
    };
    let off = jumbled.map_or(0, State::off_lattice_count);
    let cells = heights.iter().filter(|&&height| height > value).count();
    let source = depth.as_ref().map(|(depth, _)| stage(depth));
    let or_null = |value: Option<Value>| value.unwrap_or(Value::Null);
    Ok(json::object([
        ("depth", or_null(depth.as_ref().map(|(depth, _)| text(depth)))),
        ("stop", or_null(stop.map(Value::Int))),
        ("cells", or_null((off == 0).then(|| number(cells as u64)))),
        ("pieces", number(all.pushed as u64)),
        ("partly", number(all.partly as u64)),
        ("off", number(off as u64)),
        ("named", or_null(named.map(of_named).transpose()?)),
        ("source", or_null(source.as_ref().map(|source| text(&text_digest(source))))),
        ("text", or_null(source.filter(|_| stop.is_some()).map(Value::String))),
    ]))
}

/// The stage that ships, with `depth` in the place of its own.
fn stage(depth: &str) -> String {
    SHIPPED.replace("\r\n", "\n").replacen(DEPTH, &DEPTH.replace("\"0\"", &format!("\"{depth}\"")), 1)
}

fn real(value: &Value) -> Option<f64> {
    let value = match value {
        Value::Int(value) => *value as f64,
        Value::Number(lexeme) => lexeme.parse().ok()?,
        _ => return None,
    };
    value.is_finite().then_some(value)
}

fn dot(a: &Row, b: &Row) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2] + a[3] * b[3]
}

/// The direction `eye` as a piece with the pose `pose` sees it from its home.
fn seen(pose: &[Row; 4], eye: &Row) -> Row {
    std::array::from_fn(|column| (0..4).map(|row| pose[row][column] * eye[row]).sum())
}

fn side(heights: impl Iterator<Item = f64>, depth: f64) -> Side {
    let (mut pushed, mut behind) = (false, false);
    for height in heights {
        *(if height > depth { &mut pushed } else { &mut behind }) = true;
    }
    match (pushed, behind) {
        (true, true) => Side::Partly,
        (true, false) => Side::Pushed,
        _ => Side::Behind,
    }
}

/// The middle of each cell, of length 1: its pole.
fn middles(model: &Model) -> Option<Vec<Row>> {
    let length = approximate64(&model.nn)?.sqrt();
    let middle = |pole: &[c600_jumble::q5::Q5; 4]| {
        let pole: Option<Vec<f64>> = pole.iter().map(|x| Some(approximate64(x)? / length)).collect();
        pole?.try_into().ok()
    };
    model.poles.iter().map(middle).collect()
}

fn matrices(exact: &Exact, state: &State) -> Option<Vec<[Row; 4]>> {
    let matrix = |pose: usize| {
        let mut matrix = [[0.0; 4]; 4];
        for (row, exact) in matrix.iter_mut().zip(state.pose_matrix(exact, pose as u32)) {
            for (entry, exact) in row.iter_mut().zip(exact) {
                *entry = approximate64(exact)?;
            }
        }
        Some(matrix)
    };
    (0..state.poses().len()).map(matrix).collect()
}

/// The depth of the stop `stop`, 1 to [`STOPS`], for cells that stand at `heights`: each stop has a tenth of the whole range
/// from 1 to -1, and takes the middle of the widest gap there, or of the nearest gap where none lies in it.
fn depth_of(heights: &[f64], stop: i64) -> (String, f64) {
    let mut sorted = heights.to_vec();
    sorted.sort_by(|a, b| b.total_cmp(a));
    let gaps = sorted.windows(2).map(|pair| ((pair[0] + pair[1]) / 2.0, pair[0] - pair[1]));
    let gaps: Vec<(f64, f64)> = gaps.filter(|&(_, width)| width > ONE_DEPTH).collect();
    let (high, low) = (1.0 - (stop - 1) as f64 / 10.0, 1.0 - stop as f64 / 10.0);
    let here = gaps.iter().filter(|(middle, _)| (low..high).contains(middle)).max_by(|a, b| a.1.total_cmp(&b.1));
    let far = |gap: &(f64, f64)| (gap.0 - (low + high) / 2.0).abs();
    let near = || gaps.iter().min_by(|a, b| far(a).total_cmp(&far(b)));
    // The cells of a 600-cell do not stand at one depth.
    let &(middle, width) = here.or_else(near).expect("the cells stand at more than one depth");
    // The shortest number that stands well inside the gap.
    let mut rounded = (0..=PLACES).map(|places| {
        let one = f64::from(1u32 << places);
        (middle * one).round() / one
    });
    let depth = rounded.find(|depth| (depth - middle).abs() <= width / 4.0).expect("a gap has room for a number");
    (literal(depth).expect("a depth of few places"), depth)
}

/// `depth` in decimal digits, all of them, as a text of the language needs it; `None` for a number with more than
/// [`PLACES`] binary places or without 1 near it.
fn literal(depth: f64) -> Option<String> {
    let one = f64::from(1u32 << PLACES);
    if depth.abs() > 1.0 || (depth * one).fract() != 0.0 {
        return None;
    }
    let digits = format!("{:.*}", PLACES as usize, depth + 0.0);
    Some(digits.trim_end_matches('0').trim_end_matches('.').to_owned())
}
