//! The rigid copies of a word of turns (ADR-D01.68, revision 7; draft): where a macro of the solver can lie, what each copy
//! of it moves and which turns make one copy.
//!
//! An element s of K⁺ carries the puzzle onto itself, so it carries a word with the net N to a word with the net
//! s·N·s⁻¹, its copy under s. The turn g of cap c becomes the turn s·g·s⁻¹ of cap s(c), and [`KPlus::a4_word`] writes it in
//! one to three of the 1,200 turns: a copy can have up to three times the turns of its original. Only proper rotations
//! are in K⁺; a mirror image is no copy here.
//!
//! A position is named by the piece whose home it is. A copy moves a position when a sticker there goes to another slot,
//! so a piece that is only turned in place counts too, with a pair `[p, p]`. A cell centre is moved by no word.
//!
//! The lists are in the order of the rotations' numbers, which says nothing about a place. Nothing here knows the state of
//! the puzzle, a target or a goal, so nothing here can say that one place is better than another or that it solves
//! anything.
//!
//! [`KPlus::a4_word`]: crate::kplus::KPlus::a4_word

use std::collections::BTreeMap;

use c600_kernel::{Effect, GENERATORS};

use crate::kplus::ORDER;
use crate::levels::Tables;
use crate::model::NP;
use crate::state::EngineError;
use crate::Context;

/// The most pairs that a copy lists.
pub const MOVES: usize = 200;

/// One place where a word can lie.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Copy {
    /// The element of K⁺ that carries the word there: of those that make the same copy, the one with the lowest number.
    pub rotation: u16,
    /// `[from, to]` for the pieces that it moves in the orbit of the position that was asked for, ascending. Of more than
    /// [`MOVES`] the list holds some, the one at that position among them.
    pub moves: Vec<[u32; 2]>,
    /// Whether it moves more pieces of that orbit than `moves` lists.
    pub more: bool,
}

fn within(rotation: u16) -> Result<u16, EngineError> {
    let found = Some(rotation).filter(|&rotation| (rotation as usize) < ORDER);
    found.ok_or_else(|| EngineError(format!("K+ element {rotation} is outside 0..{ORDER}")))
}

/// The word for each turn of a cap. The two turns of cap c are those of cap 0 carried by the frame of c, so the words of
/// the 12 turns of cap 0 serve every cap.
struct Spelling {
    /// By the place of the turn in [`crate::kplus::KPlus::stab0`].
    words: Vec<Vec<i64>>,
}

impl Spelling {
    fn of(ctx: &Context) -> Result<Spelling, EngineError> {
        let word =
            |&turn: &u16| ctx.kplus.a4_word(0, turn).ok_or_else(|| EngineError(format!("no word for turn {turn}")));
        Ok(Spelling { words: ctx.kplus.stab0.iter().map(word).collect::<Result<_, _>>()? })
    }

    /// The copy of the turn `letter` under `rotation`: its cap, and its word as the turns of cap 0.
    fn copy(&self, ctx: &Context, letter: i64, rotation: u16) -> Result<(i64, &[i64]), EngineError> {
        let kp = &ctx.kplus;
        let id = letter.unsigned_abs();
        if !(1..=GENERATORS as u64).contains(&id) {
            return Err(EngineError(format!("{letter} is no turn of the puzzle")));
        }
        let id = id as usize - 1;
        let turn = if letter < 0 { kp.inv[kp.gen_idx[id] as usize] } else { kp.gen_idx[id] };
        let cap = kp.perms[rotation as usize][id / 2];
        // From cap 0 to the letter's cap, there with the rotation to the copy's cap, and what the turn is in its frame.
        let way = kp.compose(kp.inv[kp.frame_idx[cap as usize] as usize], rotation);
        let turned = kp.compose(way, kp.compose(turn, kp.inv[way as usize]));
        let at = kp.stab0.binary_search(&turned);
        let at =
            at.map_err(|_| EngineError(format!("the copy of {letter} under {rotation} is no turn of cap {cap}")))?;
        Ok((cap.into(), &self.words[at]))
    }
}

/// The copy of `letters` under `rotation`, turn by turn: up to three turns for each one, all of them among the 1,200 of the
/// puzzle. Under rotation 0 it is the word itself. A letter that is no turn and a number outside K⁺ are errors.
pub fn copy_word(ctx: &Context, letters: &[i64], rotation: u16) -> Result<Vec<i64>, EngineError> {
    let (spelling, rotation) = (Spelling::of(ctx)?, within(rotation)?);
    let mut copy = Vec::with_capacity(3 * letters.len());
    for &letter in letters {
        let (cap, word) = spelling.copy(ctx, letter, rotation)?;
        match rotation {
            // A half turn is its own inverse, and the solver's own sign stays.
            0 => copy.push(letter),
            _ => copy.extend(word.iter().map(|turn| turn.signum() * (2 * cap + turn.abs()))),
        }
    }
    Ok(copy)
}

/// The number of turns of [`copy_word`] under each of `rotations`. Each turn that the word has is carried once for a
/// rotation, however often it stands in the word. `goes_on` is asked before each rotation, and `None` is the answer once
/// it says no.
pub fn copy_lengths(
    ctx: &Context,
    letters: &[i64],
    rotations: &[u16],
    goes_on: &mut dyn FnMut() -> bool,
) -> Result<Option<Vec<u64>>, EngineError> {
    let spelling = Spelling::of(ctx)?;
    let mut times: BTreeMap<i64, u64> = BTreeMap::new();
    letters.iter().for_each(|&letter| *times.entry(letter).or_default() += 1);
    let mut lengths = Vec::with_capacity(rotations.len());
    for &rotation in rotations {
        if !goes_on() {
            return Ok(None);
        }
        let rotation = within(rotation)?;
        let turns = |(&letter, times): (&i64, &u64)| Ok(times * spelling.copy(ctx, letter, rotation)?.1.len() as u64);
        lengths.push(times.iter().map(turns).sum::<Result<u64, EngineError>>()?);
    }
    Ok(Some(lengths))
}

/// Whether the copy under `rotation` of a word with `effect` moves `position`.
pub fn moves(
    ctx: &Context,
    tables: &Tables,
    effect: &Effect,
    rotation: u16,
    position: usize,
) -> Result<bool, EngineError> {
    let original = tables.image(ctx, inside(position)?, ctx.kplus.inv[within(rotation)? as usize]);
    Ok(tables.slots(original as usize).iter().any(|&slot| effect.source().binary_search(&(slot as i32)).is_ok()))
}

fn inside(position: usize) -> Result<usize, EngineError> {
    let found = Some(position).filter(|&position| position < NP);
    found.ok_or_else(|| EngineError(format!("position {position} is outside 0..{NP}")))
}

/// The copies of a word with `effect` that move `position`, in ascending number of the rotation. Rotations that give the
/// same net are one copy, under the lowest of their numbers. Empty when the word moves no piece of that orbit. `goes_on`
/// is asked before each rotation is looked at, and `None` is the answer once it says no.
pub fn copies_through(
    ctx: &Context,
    tables: &Tables,
    effect: &Effect,
    position: usize,
    goes_on: &mut dyn FnMut() -> bool,
) -> Result<Option<Vec<Copy>>, EngineError> {
    let (kp, model) = (&ctx.kplus, &ctx.model);
    let orbit = model.orbit_id[inside(position)?];
    let piece = |slot: i32| model.slot_piece[slot as usize];
    // Where the word takes each piece of the orbit that it moves, ascending.
    let pairs = effect.source().iter().zip(effect.destination()).map(|(&from, &to)| [piece(from), piece(to)]);
    let mut original: Vec<[u32; 2]> = pairs.filter(|pair| model.orbit_id[pair[0] as usize] == orbit).collect();
    original.sort_unstable();
    original.dedup();
    let Some(&[first, _]) = original.first() else { return Ok(Some(Vec::new())) };
    let found = |piece: u32| original.binary_search_by_key(&piece, |pair| pair[0]);

    // s and s·c give the same net exactly when c keeps the net. Such a c takes a moved piece to a moved piece.
    let mut keeping = Group::trivial();
    for c in 1..ORDER as u16 {
        if !goes_on() {
            return Ok(None);
        }
        let may = !keeping.has[c as usize] && found(tables.image(ctx, first as usize, c)).is_ok();
        if may && is_copy(ctx, tables, effect, effect, c)? {
            keeping.add(ctx, c);
        }
    }

    let (mut given, mut copies) = (vec![false; ORDER], Vec::new());
    for rotation in 0..ORDER as u16 {
        if !goes_on() {
            return Ok(None);
        }
        if given[rotation as usize] {
            continue;
        }
        let Ok(at) = found(tables.image(ctx, position, kp.inv[rotation as usize])) else { continue };
        keeping.elements.iter().for_each(|&c| given[kp.compose(rotation, c) as usize] = true);
        let others = original.iter().enumerate().filter(|&(other, _)| other != at).map(|(_, pair)| pair);
        let listed = [&original[at]].into_iter().chain(others).take(MOVES);
        let mut moves: Vec<[u32; 2]> =
            listed.map(|pair| pair.map(|piece| tables.image(ctx, piece as usize, rotation))).collect();
        moves.sort_unstable();
        copies.push(Copy { rotation, moves, more: original.len() > MOVES });
    }
    Ok(Some(copies))
}

/// Whether `copy` does what `original` does, carried by `rotation`: it takes the image of every slot that the original
/// moves to the image of where that slot goes, and moves no other.
pub fn is_copy(
    ctx: &Context,
    tables: &Tables,
    original: &Effect,
    copy: &Effect,
    rotation: u16,
) -> Result<bool, EngineError> {
    let rotation = within(rotation)?;
    if original.source().len() != copy.source().len() {
        return Ok(false);
    }
    let image = |slot: i32| tables.slot_image(ctx, slot as u32, rotation).map(|slot| slot as i32);
    for (&from, &to) in original.source().iter().zip(original.destination()) {
        let same = match copy.source().binary_search(&image(from)?) {
            Ok(at) => copy.destination()[at] == image(to)?,
            Err(_) => false,
        };
        if !same {
            return Ok(false);
        }
    }
    Ok(true)
}

/// A subgroup of K⁺ by the elements that make it. Each one that is added at least doubles it, so few nets are compared
/// whole however many rotations keep one.
struct Group {
    generators: Vec<u16>,
    elements: Vec<u16>,
    has: Vec<bool>,
}

impl Group {
    fn trivial() -> Group {
        let mut has = vec![false; ORDER];
        has[0] = true;
        Group { generators: Vec::new(), elements: vec![0], has }
    }

    fn add(&mut self, ctx: &Context, generator: u16) {
        self.generators.push(generator);
        // Every element with every generator before it, those that this finds included.
        let mut next = 0;
        while next < self.elements.len() {
            for &factor in &self.generators {
                let product = ctx.kplus.compose(factor, self.elements[next]);
                if !std::mem::replace(&mut self.has[product as usize], true) {
                    self.elements.push(product);
                }
            }
            next += 1;
        }
    }
}
