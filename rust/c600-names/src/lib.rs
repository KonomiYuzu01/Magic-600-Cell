//! The written names of the 600-cell's objects (K2, package N1): `docs/progress/1.0/notation-names.md` and
//! `docs/progress/1.0/notation.md`, decided by the owner on 24 December 2026.
//!
//! - [`Names`] writes the display, short and typed form of a cell, an orbit, a piece, a position and a sticker slot,
//!   and the two forms of `object.copy`.
//! - Its readers take a typed name or an address back to its one object, and refuse every other text with the reason
//!   ([`Refusal`]).
//! - [`turns`] and [`menu_turns`] show recorded moves as turns. They never replace the record.
//! - [`Names::read_filter`], [`Names::translate_filter`] and [`Names::choose`] are the filter: its reader, the
//!   translation of a 0.4 text, and what it chooses in a state.
//!
//! Nothing here reads a file, a clock or the environment, and no canonical id changes. The model stays where it is: the
//! names are computed from the loaded [`Kernel`] and [`Context`].
//!
//! # How the corner letters are found
//!
//! The corners of cell C1 are fixed by its own turns: d is the corner that the third-turn keeps, the half-turn carries d
//! to a, and the third-turn carries a to c and c to b. A region of the cell is nearer to corner i than to corner j when
//! it lies on i's side of the mirror that swaps them. The mirror maps the cuts to themselves, so the region is mapped to
//! itself (equally near) or lies wholly on one side, and then a cap that holds it while the mirrored cap does not has
//! its pole on that side. This is decided with exact numbers. Every other cell carries the same regions in the same
//! order, by its retained frame.

#![forbid(unsafe_code)]

mod filter;
mod old;
mod old_address;
mod read;
mod turns;

use std::collections::HashMap;
use std::fmt;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, OnceLock};

use c600_jumble::model::{CELL_SLOTS, NP, NS, POLES};
use c600_jumble::q5::{dot, Vec4, Q5};
use c600_jumble::Context;
use c600_kernel::{Kernel, ORBITS};

pub use filter::{ChoiceRefusal, Filter, FilterRefusal, Members, Situation, MAX_FILTER_CHARS, MAX_FILTER_LEVELS};
pub use old::OldFilterRefusal;
pub use old_address::{OldAddressRefusal, OLD_EDITION};
pub use read::{read_cell, read_orbit, Kind, Refusal, EDITION, MAX_NAME_BYTES};
pub use turns::{
    menu_turns, moves_text, short_twists_text, turns, turns_and_moves_text, twists_text, word_text, Move, Turn,
    TurnRefusal,
};

const LETTERS: [char; 4] = ['a', 'b', 'c', 'd'];
/// The orbit of the pieces at the vertices.
const VERTEX_ORBIT: usize = 34;

/// The loaded model does not have the structure that the names rest on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NamesError(pub String);

impl fmt::Display for NamesError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for NamesError {}

fn fail<T>(text: impl Into<String>) -> Result<T, NamesError> {
    Err(NamesError(text.into()))
}

/// An object by its canonical id.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Object {
    /// A cell, grip or cap by its kernel index, 0 to 599 (`CellId`). It is written with the next number, `C1` to `C600`.
    Cell(usize),
    /// 0 to 34.
    Orbit(usize),
    /// A piece by its home position, 0 to 177,119, the 600 centres included.
    Piece(usize),
    /// 0 to 177,119.
    Position(usize),
    /// A sticker slot, 0 to 259,799.
    Slot(usize),
    /// A sticker by its label, which is its home slot. It is written and copied for people, and no reader takes it.
    Sticker(usize),
}

/// `object.copy`'s argument `form`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CopyForm {
    /// What the program reads back: the address of a piece, a position or a slot, and the name of a cell or an orbit.
    Typed,
    /// The canonical id with its kind, such as `piece 1000`; a cell or an orbit as it is typed.
    Canonical,
}

/// One of the 433 regions of a cell.
struct Region {
    /// `None` for the centre.
    orbit: Option<usize>,
    /// The letters as they are written; `0` for the centre.
    letters: String,
}

struct Orbit {
    stickers: usize,
    caps: usize,
    /// How many letters a name has, in groups of equally near corners. The farthest group is not written.
    groups: Vec<usize>,
    /// The other orbit of a pair of mirror twins, and whether this one's corner orders are even.
    twin: Option<(usize, bool)>,
}

/// The names of the loaded model.
pub struct Names {
    kernel: Arc<Kernel>,
    exact: Arc<Context>,
    regions: Vec<Region>,
    region_of: HashMap<(usize, String), usize>,
    orbits: Vec<Orbit>,
    old_addresses: OnceLock<Result<old_address::OldAddresses, NamesError>>,
    /// How often `old_addresses` was computed.
    old_builds: AtomicUsize,
}

impl Names {
    /// Computes the names of the loaded model, and refuses a model whose structure they do not fit. Both halves of the
    /// engine must have loaded the same model.
    pub fn new(kernel: Arc<Kernel>, exact: Arc<Context>) -> Result<Names, NamesError> {
        let model = &exact.model;
        if kernel.identity().model_id != model.model_id {
            return fail("the two halves of the engine hold different models");
        }
        let orbit_of = |slot: usize| usize::try_from(model.orbit_id[model.slot_piece[slot] as usize]).ok();
        if (CELL_SLOTS..NS).any(|slot| orbit_of(slot) != orbit_of(slot % CELL_SLOTS)) {
            return fail("the cells do not hold the same regions");
        }
        let orders = corner_orders(&exact)?;
        let mut orbits: Vec<Option<Orbit>> = (0..ORBITS).map(|_| None).collect();
        let mut even = vec![Vec::new(); ORBITS];
        let (mut regions, mut region_of) = (Vec::with_capacity(CELL_SLOTS), HashMap::new());
        for (region, order) in orders.iter().enumerate() {
            let orbit = orbit_of(region);
            let (farthest, written) = order.split_last().expect("four corners make at least one group");
            let Some(id) = orbit else {
                if !written.is_empty() {
                    return fail("a centre is not equally far from its corners");
                }
                regions.push(Region { orbit, letters: "0".to_owned() });
                continue;
            };
            let letters = written.concat();
            if letters.is_empty() || region_of.insert((id, letters.clone()), region).is_some() {
                return fail("two regions of a cell have the same name");
            }
            let piece = model.slot_piece[region] as usize;
            let groups: Vec<usize> = written.iter().map(String::len).collect();
            let known = orbits.get_mut(id).ok_or_else(|| NamesError("an orbit is out of range".to_owned()))?;
            let row = known.get_or_insert_with(|| Orbit {
                stickers: model.hosts(piece).len(),
                caps: model.signature(piece).len(),
                groups: groups.clone(),
                twin: None,
            });
            if row.groups != groups {
                return fail("the regions of an orbit do not have one pattern");
            }
            even[id].push(is_even(&(letters.clone() + farthest)));
            regions.push(Region { orbit, letters });
        }
        let orbits: Option<Vec<Orbit>> = orbits.into_iter().collect();
        let mut orbits = orbits.ok_or_else(|| NamesError("an orbit has no region".to_owned()))?;
        for one in 0..ORBITS {
            for other in one + 1..ORBITS {
                if (orbits[one].stickers, orbits[one].caps) != (orbits[other].stickers, orbits[other].caps) {
                    continue;
                }
                let (first, second) = (even[one][0], even[other][0]);
                let one_sign = |id: usize| even[id].iter().all(|&sign| sign == even[id][0]);
                let ordered = orbits[one].groups.len() == 3 && orbits[other].groups.len() == 3;
                let taken = orbits[one].twin.is_some() || orbits[other].twin.is_some();
                if first == second || !one_sign(one) || !one_sign(other) || !ordered || taken {
                    return fail("two orbits with the same numbers are not mirror twins");
                }
                orbits[one].twin = Some((other, first));
                orbits[other].twin = Some((one, second));
            }
        }
        Ok(Names {
            kernel,
            exact,
            regions,
            region_of,
            orbits,
            old_addresses: OnceLock::new(),
            old_builds: AtomicUsize::new(0),
        })
    }

    /// The model that the names and addresses belong to.
    pub fn model_id(&self) -> &str {
        &self.exact.model.model_id
    }

    /// How often this value has computed the tables of 0.4 addresses: 0 before the first 0.4 address that reaches them,
    /// 1 after it.
    pub fn old_table_builds(&self) -> usize {
        self.old_builds.load(Ordering::Relaxed)
    }

    /// An estimate, not a measurement: the bytes of the capacity that this value owns, reckoned from the capacities of
    /// its tables and strings. It leaves out the allocator's own overhead and the shared `Kernel` and `Context`, and
    /// holds the tables of 0.4 addresses once they are computed.
    pub fn estimated_capacity_bytes(&self) -> usize {
        let regions_vec = self.regions.capacity() * std::mem::size_of::<Region>();
        let regions_strings: usize = self.regions.iter().map(|r| r.letters.capacity()).sum();
        let map_buckets = self.region_of.capacity() * (std::mem::size_of::<((usize, String), usize)>() + 1);
        let map_strings: usize = self.region_of.keys().map(|(_, s)| s.capacity()).sum();
        let orbits_vec = self.orbits.capacity() * std::mem::size_of::<Orbit>();
        let orbit_groups: usize = self.orbits.iter().map(|o| o.groups.capacity() * std::mem::size_of::<usize>()).sum();
        let old = self
            .old_addresses
            .get()
            .and_then(|res| res.as_ref().ok())
            .map_or(0, old_address::OldAddresses::heap_bytes);
        std::mem::size_of::<Self>()
            + regions_vec
            + regions_strings
            + map_buckets
            + map_strings
            + orbits_vec
            + orbit_groups
            + old
    }

    /// The full form, for the inspector, a card or a first mention: `C14 (φ³, φ, 0, 1/φ)`, `O30 (2, 16)`,
    /// `O30.C3.bad`, `@O30.C3.bad`, `@O30.C3.bad:C20`. `None` for an id out of range.
    pub fn display(&self, object: Object) -> Option<String> {
        let name = self.name(object, true)?;
        Some(match object {
            Object::Cell(cell) => format!("{name} {}", self.pole(cell)?),
            Object::Orbit(orbit) => {
                let row = &self.orbits[orbit];
                let sign = row.twin.map_or("", |(_, even)| if even { ", +" } else { ", −" });
                format!("{name} ({}, {}{sign})", row.stickers, row.caps)
            }
            _ => name,
        })
    }

    /// The form without its orbit, for a place whose working orbit is that orbit and is on the screen: `C3.bad`,
    /// `@C3.bad:C20`. A cell and an orbit lose their brackets. `None` for an id out of range.
    pub fn short(&self, object: Object) -> Option<String> {
        self.name(object, false)
    }

    /// The full form that the readers take back to this object. `None` for an id out of range and for a sticker, which
    /// nobody types.
    pub fn typed(&self, object: Object) -> Option<String> {
        self.name(object, true).filter(|_| !matches!(object, Object::Sticker(_)))
    }

    /// The canonical id with its kind: `piece 1000`, `position 1000`, `slot 8577`, `sticker 8577`. A cell and an orbit
    /// have their number in their name, `C14` and `O30`. `None` for an id out of range.
    pub fn plain_id(&self, object: Object) -> Option<String> {
        let name = self.name(object, true)?;
        Some(match object {
            Object::Cell(_) | Object::Orbit(_) => name,
            Object::Piece(id) => format!("piece {id}"),
            Object::Position(id) => format!("position {id}"),
            Object::Slot(id) => format!("slot {id}"),
            Object::Sticker(id) => format!("sticker {id}"),
        })
    }

    /// The text that `object.copy` puts on the clipboard. An address holds its kind, the naming edition, the model and
    /// the full name, and says nothing about an occupant. A sticker is copied as its name, for people only. `None` for
    /// an id out of range.
    pub fn copy(&self, object: Object, form: CopyForm) -> Option<String> {
        if form == CopyForm::Canonical {
            return self.plain_id(object);
        }
        let name = self.name(object, true)?;
        Some(match read::address_kind(object) {
            Some(kind) => format!("Magic600.{kind}|{EDITION}|{}|{name}", self.model_id()),
            None => name,
        })
    }

    /// The exact direction of a cell's centre in the axes W, X, Y, Z: `(φ³, φ, 0, 1/φ)`.
    fn pole(&self, cell: usize) -> Option<String> {
        let coordinates: Option<Vec<String>> = self.exact.model.poles.get(cell)?.iter().map(coordinate).collect();
        Some(format!("({})", coordinates?.join(", ")))
    }

    /// The name of any object without a description. `None` for an id out of range.
    fn name(&self, object: Object, full: bool) -> Option<String> {
        let model = &self.exact.model;
        match object {
            Object::Cell(cell) => (cell < POLES).then(|| cell_name(cell)),
            Object::Orbit(orbit) => (orbit < ORBITS).then(|| orbit_name(orbit)),
            Object::Piece(id) => self.place(id, full),
            Object::Position(id) => Some(format!("@{}", self.place(id, full)?)),
            Object::Slot(id) | Object::Sticker(id) => {
                let place = self.place(*model.slot_piece.get(id)? as usize, full)?;
                let at = if matches!(object, Object::Slot(_)) { "@" } else { "" };
                Some(format!("{at}{place}:{}", cell_name(id / CELL_SLOTS)))
            }
        }
    }

    /// `O30.C3.bad` or `C3.bad`: the place's region in the lowest of its cells.
    fn place(&self, position: usize, full: bool) -> Option<String> {
        let model = &self.exact.model;
        let cell = usize::from(*(position < NP).then(|| model.hosts(position))?.iter().min()?);
        let slots = &model.slot_piece[cell * CELL_SLOTS..(cell + 1) * CELL_SLOTS];
        let region = &self.regions[slots.iter().position(|&piece| piece as usize == position)?];
        let name = format!("{}.{}", cell_name(cell), region.letters);
        Some(match region.orbit {
            Some(orbit) if full => format!("{}.{name}", orbit_name(orbit)),
            _ => name,
        })
    }
}

/// `C14` for cell index 13.
fn cell_name(cell: usize) -> String {
    format!("C{}", cell + 1)
}

/// `O07` for orbit 7.
fn orbit_name(orbit: usize) -> String {
    format!("O{orbit:02}")
}

/// A pole's coordinate: one of eight numbers or its negative, with φ = (1 + √5)/2. `φ+2` is φ√5.
fn coordinate(x: &Q5) -> Option<String> {
    const VALUES: [(i64, i64, i64, &str); 8] = [
        (0, 0, 1, "0"),
        (-1, 1, 2, "1/φ"),
        (1, 0, 1, "1"),
        (1, 1, 2, "φ"),
        (3, 1, 2, "φ²"),
        (1, 1, 1, "2φ"),
        (5, 1, 2, "φ+2"),
        (2, 1, 1, "φ³"),
    ];
    let negative = x.sign() < 0;
    let size = if negative { x.neg() } else { x.clone() };
    let (.., text) = VALUES.iter().find(|&&(a, b, d, _)| Q5::of(a, b, d) == size)?;
    Some(match (negative, text.contains('+')) {
        (false, _) => (*text).to_owned(),
        (true, false) => format!("−{text}"),
        (true, true) => format!("−({text})"),
    })
}

/// Whether an order of the four corners is an even rearrangement of `abcd`.
fn is_even(order: &str) -> bool {
    let order = order.as_bytes();
    let swapped = (0..order.len()).flat_map(|i| (i + 1..order.len()).map(move |j| (i, j)));
    swapped.filter(|&(i, j)| order[i] > order[j]).count() % 2 == 0
}

/// For each region of C1 the corner letters from the nearest to the farthest, equally near ones in one group, each group
/// in alphabetical order.
fn corner_orders(exact: &Context) -> Result<Vec<Vec<String>>, NamesError> {
    let model = &exact.model;
    let corners = base_corners(exact)?;
    // For each pair of corners: on which side of their mirror each pole lies, 1 for the first corner's, and the pole
    // that the mirror carries it to.
    let mut mirrors = Vec::with_capacity(6);
    for i in 0..4 {
        for j in i + 1..4 {
            let across: Vec4 = std::array::from_fn(|k| corners[i][k].sub(&corners[j][k]));
            let length = dot(&across, &across);
            let mut poles = Vec::with_capacity(POLES);
            for pole in &model.poles {
                let along = dot(pole, &across);
                let Some(twice) = along.add(&along).div(&length) else { return fail("two corners coincide") };
                let image: Vec4 = std::array::from_fn(|k| pole[k].sub(&across[k].mul(&twice)));
                let Some(image) = model.pole_of(&image) else { return fail("a mirror of C1 does not keep the poles") };
                poles.push((along.sign(), image));
            }
            mirrors.push((i, j, poles));
        }
    }
    let order = |region: usize| {
        let piece = model.slot_piece[region] as usize;
        let mut nearer = [[false; 4]; 4];
        for (i, j, poles) in &mirrors {
            let alone = model.signature(piece).iter().map(|&cap| &poles[usize::from(cap)]);
            let sides: Vec<i32> = alone.filter(|(_, image)| !model.in_sig(piece, *image)).map(|(side, _)| *side).collect();
            match sides.first() {
                None => {}
                Some(&side) if side != 0 && sides.iter().all(|&other| other == side) => {
                    nearer[*i][*j] = side > 0;
                    nearer[*j][*i] = side < 0;
                }
                Some(_) => return fail("a region of C1 lies across a mirror"),
            }
        }
        // A corner's rank is the number of corners that are nearer. The ranks must give every comparison back.
        let rank: Vec<usize> = (0..4).map(|i| (0..4).filter(|&j| nearer[j][i]).count()).collect();
        if (0..4).any(|i| (0..4).any(|j| nearer[i][j] != (rank[i] < rank[j]))) {
            return fail("the corners of C1 have no order at a region");
        }
        let group = |of: usize| -> String { (0..4).filter(|&i| rank[i] == of).map(|i| LETTERS[i]).collect() };
        Ok((0..4).map(group).filter(|letters| !letters.is_empty()).collect())
    };
    (0..CELL_SLOTS).map(order).collect()
}

/// The directions of C1's corners a, b, c and d, each the sum of the 20 poles around the vertex.
fn base_corners(exact: &Context) -> Result<[Vec4; 4], NamesError> {
    let model = &exact.model;
    let vertices: Vec<Vec<u16>> = (0..CELL_SLOTS)
        .map(|region| model.slot_piece[region] as usize)
        .filter(|&piece| model.orbit_id[piece] as usize == VERTEX_ORBIT)
        .map(|piece| sorted(model.hosts(piece).to_vec()))
        .collect();
    let image = |turn: &[u16], corner: usize| {
        let cells = sorted(vertices[corner].iter().map(|&cell| turn[usize::from(cell)]).collect());
        vertices.iter().position(|vertex| *vertex == cells)
    };
    // Generators 1 and 2 are C1's half-turn and third-turn.
    let (half, third) = (&model.rotperms[0], &model.rotperms[1]);
    let found = || {
        let kept: Vec<usize> = (0..vertices.len()).filter(|&corner| image(third, corner) == Some(corner)).collect();
        let &[d] = kept.as_slice() else { return None };
        let a = image(half, d)?;
        let c = image(third, a)?;
        let b = image(third, c)?;
        let agrees = image(third, b) == Some(a) && image(half, a) == Some(d) && image(half, b) == Some(c);
        (vertices.len() == 4 && agrees && sorted(vec![a, b, c, d]) == [0, 1, 2, 3]).then_some([a, b, c, d])
    };
    let Some(order) = found() else { return fail("the turns of C1 do not order its four corners") };
    Ok(order.map(|corner| {
        std::array::from_fn(|k| {
            vertices[corner].iter().fold(Q5::zero(), |sum, &cell| sum.add(&model.poles[usize::from(cell)][k]))
        })
    }))
}

fn sorted<T: Ord>(mut values: Vec<T>) -> Vec<T> {
    values.sort_unstable();
    values
}
