//! Turns as they are shown (`notation.md`, 3.3 and 3.4). A *move* is one recorded letter: a signed generator, or an item
//! of the twist menu. A *turn* is what one sees: the one rotation that neighbouring moves of one grip make. A shown turn
//! keeps its moves, and their number stands beside it when there are several, so it never replaces or shortens the
//! record.

use std::fmt;

use c600_jumble::model::POLES;
use c600_jumble::nu::{I_A_MENU_IDENTITY, I_A_ORDER_DIGEST};
use c600_kernel::GENERATORS;

use crate::cell_name;

/// The tetrahedra that a cap's turns rearrange: `0` is the cell itself, and a letter is the one that stays in place under
/// the two third-turns that keep that corner. On the corners themselves a turn that keeps `0` acts by the same letters.
const MARKS: [char; 5] = ['0', 'a', 'b', 'c', 'd'];

/// The pinned menu I_a in its pinned order: each item's cycles and its angle in degrees. Item 0 is no turn.
const ITEMS: [(&str, u16); 60] = [
    ("", 0),
    ("(ad)(bc)", 180),
    ("(acb)", 120),
    ("(adc)", 120),
    ("(abd)", 120),
    ("(abc)", 120),
    ("(bdc)", 120),
    ("(bcd)", 120),
    ("(adb)", 120),
    ("(acd)", 120),
    ("(ab)(cd)", 180),
    ("(ac)(bd)", 180),
    ("(0abdc)", 72),
    ("(0acdb)", 144),
    ("(0a)(cd)", 180),
    ("(0acbd)", 72),
    ("(0adbc)", 144),
    ("(0adcb)", 72),
    ("(0abcd)", 144),
    ("(0ab)", 120),
    ("(0ac)", 120),
    ("(0a)(bd)", 180),
    ("(0ad)", 120),
    ("(0a)(bc)", 180),
    ("(0dbac)", 144),
    ("(0c)(bd)", 180),
    ("(0dabc)", 72),
    ("(0badc)", 144),
    ("(0bdac)", 72),
    ("(0dc)", 120),
    ("(0c)(ab)", 180),
    ("(0bc)", 120),
    ("(0c)(ad)", 180),
    ("(0bcad)", 144),
    ("(0dcab)", 72),
    ("(0cdab)", 144),
    ("(0db)", 120),
    ("(0b)(ac)", 180),
    ("(0b)(cd)", 180),
    ("(0dacb)", 144),
    ("(0cadb)", 72),
    ("(0b)(ad)", 180),
    ("(0cb)", 120),
    ("(0ba)", 120),
    ("(0dbca)", 72),
    ("(0cdba)", 72),
    ("(0da)", 120),
    ("(0bdca)", 144),
    ("(0bcda)", 72),
    ("(0dcba)", 144),
    ("(0ca)", 120),
    ("(0cbda)", 144),
    ("(0bd)", 120),
    ("(0d)(ab)", 180),
    ("(0cabd)", 144),
    ("(0d)(bc)", 180),
    ("(0bacd)", 72),
    ("(0d)(ac)", 180),
    ("(0cbad)", 72),
    ("(0cd)", 120),
];

/// Where each of [`MARKS`] goes, by index.
type Images = [usize; 5];

const NO_TURN: Images = [0, 1, 2, 3, 4];

fn images(cycles: &str) -> Images {
    let mut images = NO_TURN;
    for cycle in cycles.split_terminator(')') {
        let marks: Vec<usize> = cycle.chars().filter_map(|c| MARKS.iter().position(|&mark| mark == c)).collect();
        for (at, &mark) in marks.iter().enumerate() {
            images[mark] = marks[(at + 1) % marks.len()];
        }
    }
    images
}

/// One recorded letter.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Move {
    /// 1 to 1,200, or its negative.
    Generator(i32),
    /// An item of the menu I_a, 0 to 59. The letter's cap is the turn's cell.
    Item(usize),
}

/// Why recorded letters are not shown.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TurnRefusal {
    /// The letter at this index is not one of the 1,200 generators, their inverses, or the menu's items at 600 caps.
    NotAMove(usize),
    /// The items belong to another menu, or to the same menu in another order.
    OtherMenu,
}

impl fmt::Display for TurnRefusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            TurnRefusal::NotAMove(at) => write!(f, "letter {} is not a move", at + 1),
            TurnRefusal::OtherMenu => f.write_str("another twist menu, or its items in another order"),
        }
    }
}

impl std::error::Error for TurnRefusal {}

/// Neighbouring recorded moves of one grip and the one rotation that they make.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Turn {
    cell: usize,
    moves: Vec<Move>,
    images: Images,
}

/// Shows a word of signed generators.
pub fn turns(word: &[i32]) -> Result<Vec<Turn>, TurnRefusal> {
    let letter = |(at, &generator): (usize, &i32)| {
        let index = generator.unsigned_abs() as usize;
        if index == 0 || index > GENERATORS {
            return Err(TurnRefusal::NotAMove(at));
        }
        // Each cell has two generators: its half-turn, then its third-turn.
        let cycles = match (index % 2, generator > 0) {
            (1, _) => "(ad)(bc)",
            (_, true) => "(acb)",
            (_, false) => "(abc)",
        };
        Ok(((index - 1) / 2, Move::Generator(generator), images(cycles)))
    };
    word.iter().enumerate().map(letter).collect::<Result<Vec<_>, _>>().map(together)
}

/// Shows a word of the twist menu whose set and order digests are `identity` and `order`, each letter a cap (0 to 599)
/// and an item. The item numbers hold for the pinned menu I_a in its pinned order alone, so any other is refused.
pub fn menu_turns(identity: &str, order: &str, word: &[(usize, usize)]) -> Result<Vec<Turn>, TurnRefusal> {
    if (identity, order) != (I_A_MENU_IDENTITY, I_A_ORDER_DIGEST) {
        return Err(TurnRefusal::OtherMenu);
    }
    let letter = |(at, &(cap, item)): (usize, &(usize, usize))| {
        let row = ITEMS.get(item).filter(|_| cap < POLES).ok_or(TurnRefusal::NotAMove(at))?;
        Ok((cap, Move::Item(item), images(row.0)))
    };
    word.iter().enumerate().map(letter).collect::<Result<Vec<_>, _>>().map(together)
}

fn together(letters: Vec<(usize, Move, Images)>) -> Vec<Turn> {
    let mut turns: Vec<Turn> = Vec::new();
    for (cell, letter, images) in letters {
        match turns.last_mut() {
            Some(turn) if turn.cell == cell => {
                turn.moves.push(letter);
                turn.images = turn.images.map(|mark| images[mark]);
            }
            _ => turns.push(Turn { cell, moves: vec![letter], images }),
        }
    }
    turns
}

impl Turn {
    /// The grip, by its cell index, 0 to 599.
    pub fn cell(&self) -> usize {
        self.cell
    }

    /// The recorded moves, in order.
    pub fn moves(&self) -> &[Move] {
        &self.moves
    }

    /// The rotation as cycles, `(acb)` or `(0c)(bd)`; empty when the moves turn nothing.
    pub fn cycles(&self) -> String {
        let (mut text, mut seen) = (String::new(), [false; 5]);
        for start in 0..5 {
            if seen[start] || self.images[start] == start {
                continue;
            }
            text.push('(');
            let mut mark = start;
            while !seen[mark] {
                seen[mark] = true;
                text.push(MARKS[mark]);
                mark = self.images[mark];
            }
            text.push(')');
        }
        text
    }

    /// The angle in degrees; 0 when the moves turn nothing.
    pub fn angle(&self) -> u16 {
        // The items are all the rotations that moves can make, so there is always one.
        ITEMS.iter().find(|(cycles, _)| images(cycles) == self.images).map_or(0, |&(_, angle)| angle)
    }

    /// Whether the turn carries the cell's own tetrahedron onto another one.
    pub fn is_jumble(&self) -> bool {
        self.images[0] != 0
    }

    /// The form beside a grip that is shown already: `(acb)`, `no turn`. A jumble turn keeps its grip and loses its
    /// angle, `C92(0ca)`. Several moves are written as in the display form.
    pub fn short(&self) -> String {
        match (self.moves.len(), self.cycles()) {
            (2.., _) => self.to_string(),
            (_, cycles) if cycles.is_empty() => "no turn".to_owned(),
            (_, cycles) if self.is_jumble() => format!("{}{cycles}", cell_name(self.cell)),
            (_, cycles) => cycles,
        }
    }
}

/// The display form: `C3(acb)`, `C92(0ca) 120°`, `C3(bcd) · 3 moves`, `C3 no turn · 2 moves`, `no turn at C92`.
impl fmt::Display for Turn {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (cell, cycles) = (cell_name(self.cell), self.cycles());
        match (cycles.is_empty(), self.moves.len()) {
            (true, 1) => return write!(f, "no turn at {cell}"),
            (true, _) => write!(f, "{cell} no turn")?,
            (false, _) => write!(f, "{cell}{cycles}")?,
        }
        if self.is_jumble() {
            write!(f, " {}°", self.angle())?;
        }
        if self.moves.len() > 1 {
            write!(f, " · {}", moves_text(std::slice::from_ref(self)))?;
        }
        Ok(())
    }
}

/// A word on one line, from left to right: `C1(ad)(bc) C6(acb)`; `no moves` for the empty word.
pub fn word_text(turns: &[Turn]) -> String {
    if turns.is_empty() {
        return "no moves".to_owned();
    }
    turns.iter().map(Turn::to_string).collect::<Vec<_>>().join(" ")
}

/// The exact number of recorded letters: `94 moves`.
pub fn moves_text(turns: &[Turn]) -> String {
    counted(turns.iter().map(|turn| turn.moves.len()).sum(), "move")
}

/// `106 turns · 110 moves`.
pub fn turns_and_moves_text(turns: &[Turn]) -> String {
    format!("{} · {}", counted(turns.len(), "turn"), moves_text(turns))
}

/// The exact number of recorded twists with its menu name: `3 twists, menu I_a` (`notation.md`, 3.4).
pub fn twists_text(turns: &[Turn]) -> String {
    format!("{}, menu I_a", short_twists_text(turns))
}

/// The short length of a Jumble word: `3 twists` (`notation.md`, 3.4).
pub fn short_twists_text(turns: &[Turn]) -> String {
    counted(turns.iter().map(|turn| turn.moves.len()).sum(), "twist")
}

/// A count with a comma after every three digits, and its unit.
fn counted(count: usize, unit: &str) -> String {
    let digits = count.to_string();
    let mut text = String::new();
    for (at, digit) in digits.chars().enumerate() {
        if at > 0 && (digits.len() - at) % 3 == 0 {
            text.push(',');
        }
        text.push(digit);
    }
    format!("{text} {unit}{}", if count == 1 { "" } else { "s" })
}
