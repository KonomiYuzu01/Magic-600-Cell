//! The readers of typed names and addresses (`notation.md`, 4.1 to 4.3). A text is read to one object or refused with one
//! reason; nothing is guessed. A short name is bound to the working orbit at the moment when it is read.

use std::fmt;

use c600_jumble::model::{CELL_SLOTS, POLES};
use c600_kernel::ORBITS;

use crate::{cell_name, orbit_name, Names, Object};

/// The naming edition of an address. A name in another edition is refused, never guessed.
pub const EDITION: &str = "corner-letters-v1";

/// The longest text that a reader of a name or an address takes, spaces included. The longest address has 118 bytes.
pub const MAX_NAME_BYTES: usize = 256;

/// The kinds of objects that a name in corner letters can have.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Piece,
    Position,
    Slot,
}

impl Kind {
    fn of(object: Object) -> Option<Kind> {
        match object {
            Object::Piece(_) => Some(Kind::Piece),
            Object::Position(_) => Some(Kind::Position),
            Object::Slot(_) => Some(Kind::Slot),
            _ => None,
        }
    }

    fn in_address(self) -> &'static str {
        match self {
            Kind::Piece => "Piece",
            Kind::Position => "Position",
            Kind::Slot => "Slot",
        }
    }
}

impl fmt::Display for Kind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Kind::Piece => "piece",
            Kind::Position => "position",
            Kind::Slot => "slot",
        })
    }
}

/// The word of an address for an object that has one.
pub(crate) fn address_kind(object: Object) -> Option<&'static str> {
    Kind::of(object).map(Kind::in_address)
}

/// Why a text is not read as a name or an address. The texts are those of `notation.md`, 4.5.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Refusal {
    Empty,
    TooLong,
    NotPlain,
    NotACell,
    CellZero,
    CellRange,
    NotAnOrbit,
    NotAName,
    CellAlone,
    CentreWithOrbit,
    NoWorkingOrbit,
    CornerTwice,
    LetterCount { orbit: usize, letters: usize },
    /// The orbit has no place with these letters; `twin` when its mirror twin has one.
    NoSuchOrder { orbit: usize, twin: bool },
    /// The place exists and has no slot on this cell.
    NotOnCell(usize),
    Sticker,
    WrongKind { wanted: Kind, found: Kind },
    AddressParts,
    AddressKind,
    /// Another naming edition, 0.4's included.
    OtherEdition(String),
    OtherModel,
    AddressDisagrees { says: Kind, name: Kind },
    AddressNotExact,
}

impl fmt::Display for Refusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let text = match self {
            Refusal::Empty => "nothing is typed",
            Refusal::TooLong => "the text is longer than any name",
            Refusal::NotPlain => "only plain keyboard characters",
            Refusal::NotACell => "write a cell as C1 to C600",
            Refusal::CellZero => "a cell number has no leading zero",
            Refusal::CellRange => "a cell number is 1 to 600",
            Refusal::NotAnOrbit => "write an orbit as O00 to O34",
            Refusal::NotAName => "no name has this form",
            Refusal::CellAlone => "a cell alone is not a piece or a place",
            Refusal::CentreWithOrbit => "a centre has no orbit",
            Refusal::NoWorkingOrbit => "no orbit is set, so write it, as in O30.C3.bad",
            Refusal::CornerTwice => "a corner is written twice",
            Refusal::LetterCount { orbit, letters } => {
                let plural = if *letters == 1 { "" } else { "s" };
                return write!(f, "a name in {} has {letters} letter{plural}", orbit_name(*orbit));
            }
            Refusal::NoSuchOrder { orbit, twin } => {
                let hint = if *twin { " (its mirror twin has)" } else { "" };
                return write!(f, "{} has no place with this corner order{hint}", orbit_name(*orbit));
            }
            Refusal::NotOnCell(cell) => return write!(f, "this place is not on cell {}", cell_name(*cell)),
            Refusal::Sticker => "a sticker is not typed in 1.0; with @ in front it is a slot",
            Refusal::WrongKind { wanted, found } => {
                return write!(f, "this place takes a {wanted}, and this is a {found}");
            }
            Refusal::AddressParts => "an address has four parts",
            Refusal::AddressKind => "unknown kind of address",
            Refusal::OtherEdition(edition) => return write!(f, "another naming edition: {edition}"),
            Refusal::OtherModel => "another model",
            Refusal::AddressDisagrees { says, name } => {
                return write!(f, "the address says {says}, but the name is a {name}");
            }
            Refusal::AddressNotExact => "an address holds the full name exactly as the program writes it",
        };
        f.write_str(text)
    }
}

impl std::error::Error for Refusal {}

/// The header of an address in any edition, `Magic600.<kind>|<edition>|`: the kind, `None` when it is unknown, and the
/// edition. `None` for a text without one, also when the `|` after the edition is missing: what stands there may be a
/// part of an edition only. The rest is the payload, which each edition writes by its own rules.
pub(crate) fn header(text: &str) -> Option<(Option<Kind>, &str)> {
    let mut parts = text.split('|');
    let kind = parts.next()?.strip_prefix("Magic600.")?;
    let edition = parts.next()?;
    parts.next()?;
    let kinds = [Kind::Piece, Kind::Position, Kind::Slot];
    Some((kinds.into_iter().find(|k| k.in_address() == kind), edition))
}

fn all_plain(text: &str) -> bool {
    text.chars().all(|c| c.is_ascii_graphic() || c == ' ' || c == '\t')
}

/// The text without the spaces and tabs around it. The header of an address is read first, so that an address of another
/// edition is refused as one and not for what its payload holds.
fn plain(text: &str) -> Result<&str, Refusal> {
    if text.len() > MAX_NAME_BYTES {
        return Err(Refusal::TooLong);
    }
    let text = text.trim_matches([' ', '\t']);
    if text.is_empty() {
        return Err(Refusal::Empty);
    }
    if let Some((kind, edition)) = header(text) {
        if kind.is_none() {
            return Err(Refusal::AddressKind);
        }
        if edition != EDITION && all_plain(edition) {
            return Err(Refusal::OtherEdition(edition.to_owned()));
        }
    }
    if !all_plain(text) {
        return Err(Refusal::NotPlain);
    }
    Ok(text)
}

/// The rest of `text` after one letter, read as a capital or a small one.
fn after_letter(text: &str, letter: char) -> Option<&str> {
    text.strip_prefix([letter, letter.to_ascii_uppercase()])
}

/// The digits at the start of `text`, at least one, and the rest.
fn digits(text: &str) -> Option<(&str, &str)> {
    let end = text.find(|c: char| !c.is_ascii_digit()).unwrap_or(text.len());
    (end > 0).then(|| text.split_at(end))
}

/// The digits of a text that is one letter and a number, such as `C13`.
pub(crate) fn numbered(text: &str, letter: char) -> Option<&str> {
    digits(after_letter(text, letter)?).filter(|(_, rest)| rest.is_empty()).map(|(number, _)| number)
}

fn cell_index(number: &str) -> Result<usize, Refusal> {
    if number.len() > 1 && number.starts_with('0') {
        return Err(Refusal::CellZero);
    }
    let number = number.parse().ok().filter(|number| (1..=POLES).contains(number));
    number.map(|number: usize| number - 1).ok_or(Refusal::CellRange)
}

fn orbit_index(number: &str) -> Result<usize, Refusal> {
    let orbit = number.parse().ok().filter(|&orbit| number.len() <= 2 && orbit < ORBITS);
    orbit.ok_or(Refusal::NotAnOrbit)
}

/// `cell`, already without spaces around it.
pub(crate) fn cell(text: &str) -> Result<usize, Refusal> {
    cell_index(numbered(text, 'c').ok_or(Refusal::NotACell)?)
}

/// `orbit`, already without spaces around it.
pub(crate) fn orbit(text: &str) -> Result<usize, Refusal> {
    orbit_index(numbered(text, 'o').ok_or(Refusal::NotAnOrbit)?)
}

/// Reads a cell, a grip or a cap: its index, 0 to 599, for `C1` to `C600`.
pub fn read_cell(text: &str) -> Result<usize, Refusal> {
    cell(plain(text)?)
}

/// Reads an orbit, 0 to 34.
pub fn read_orbit(text: &str) -> Result<usize, Refusal> {
    orbit(plain(text)?)
}

/// The parts of a text with the form of a piece, a position, a slot or a sticker. The numbers are not checked yet.
struct Parts<'t> {
    place: bool,
    orbit: Option<&'t str>,
    cell: &'t str,
    letters: &'t str,
    on: Option<&'t str>,
}

fn parts(text: &str) -> Option<Parts<'_>> {
    let (place, rest) = text.strip_prefix('@').map_or((false, text), |rest| (true, rest));
    let (orbit, rest) = match after_letter(rest, 'o') {
        Some(rest) => {
            let (orbit, rest) = digits(rest)?;
            (Some(orbit), rest.strip_prefix('.')?)
        }
        None => (None, rest),
    };
    let (cell, rest) = digits(after_letter(rest, 'c')?)?;
    let rest = rest.strip_prefix('.')?;
    let (letters, on) = match rest.split_once(':') {
        Some((letters, on)) => (letters, Some(numbered(on, 'c')?)),
        None => (rest, None),
    };
    let corners = !letters.is_empty() && letters.bytes().all(|b| matches!(b.to_ascii_lowercase(), b'a'..=b'd'));
    (corners || letters == "0").then_some(Parts { place, orbit, cell, letters, on })
}

impl Names {
    /// Reads a piece: its name, or an address of the kind Piece. A name without its orbit is read in `working`, the
    /// working orbit now.
    pub fn read_piece(&self, text: &str, working: Option<usize>) -> Result<usize, Refusal> {
        match self.named(text, working)? {
            Object::Piece(piece) => Ok(piece),
            other => Err(wrong_kind(Kind::Piece, other)),
        }
    }

    /// Reads a position: its name, or an address of the kind Position. It says nothing about the position's occupant.
    pub fn read_position(&self, text: &str, working: Option<usize>) -> Result<usize, Refusal> {
        match self.named(text, working)? {
            Object::Position(position) => Ok(position),
            other => Err(wrong_kind(Kind::Position, other)),
        }
    }

    /// Reads a sticker slot: its name, or an address of the kind Slot.
    pub fn read_slot(&self, text: &str, working: Option<usize>) -> Result<usize, Refusal> {
        match self.named(text, working)? {
            Object::Slot(slot) => Ok(slot),
            other => Err(wrong_kind(Kind::Slot, other)),
        }
    }

    /// Reads what Find takes: a cell, an orbit, a piece, a position, a slot, or an address of any kind.
    pub fn find(&self, text: &str, working: Option<usize>) -> Result<Object, Refusal> {
        let text = plain(text)?;
        if numbered(text, 'c').is_some() {
            return cell(text).map(Object::Cell);
        }
        if numbered(text, 'o').is_some() {
            return orbit(text).map(Object::Orbit);
        }
        self.named(text, working)
    }

    /// Reads an address alone, of any kind. It is checked whole before anything of it is used.
    pub fn read_address(&self, text: &str) -> Result<Object, Refusal> {
        self.address(plain(text)?)
    }

    fn named(&self, text: &str, working: Option<usize>) -> Result<Object, Refusal> {
        let text = plain(text)?;
        if text.contains('|') {
            self.address(text)
        } else {
            self.read_name(text, working)
        }
    }

    /// An address, already without spaces around it. [`plain`] has refused every other edition.
    fn address(&self, text: &str) -> Result<Object, Refusal> {
        let fields: Vec<&str> = text.split('|').collect();
        let &[_, _, model, name] = fields.as_slice() else { return Err(Refusal::AddressParts) };
        let Some((Some(says), _)) = header(text) else { return Err(Refusal::AddressKind) };
        if model != self.model_id() {
            return Err(Refusal::OtherModel);
        }
        let object = self.read_name(name, None)?;
        match Kind::of(object) {
            Some(found) if found != says => return Err(Refusal::AddressDisagrees { says, name: found }),
            _ => {}
        }
        if self.typed(object).as_deref() != Some(name) {
            return Err(Refusal::AddressNotExact);
        }
        Ok(object)
    }

    /// Reads a name in corner letters, already without spaces around it.
    pub(crate) fn read_name(&self, text: &str, working: Option<usize>) -> Result<Object, Refusal> {
        let Some(parts) = parts(text) else {
            let alone = numbered(text.strip_prefix('@').unwrap_or(text), 'c').is_some();
            return Err(if alone { Refusal::CellAlone } else { Refusal::NotAName });
        };
        let cell = cell_index(parts.cell)?;
        let region = if parts.letters == "0" {
            if parts.orbit.is_some() {
                return Err(Refusal::CentreWithOrbit);
            }
            self.regions.iter().position(|region| region.orbit.is_none()).ok_or(Refusal::NotAName)?
        } else {
            let orbit = match parts.orbit {
                Some(orbit) => orbit_index(orbit)?,
                None => working.filter(|&orbit| orbit < ORBITS).ok_or(Refusal::NoWorkingOrbit)?,
            };
            self.region(orbit, &parts.letters.to_ascii_lowercase())?
        };
        let slots = &self.exact.model.slot_piece;
        let place = slots[cell * CELL_SLOTS + region] as usize;
        let Some(on) = parts.on else {
            return Ok(if parts.place { Object::Position(place) } else { Object::Piece(place) });
        };
        let on = cell_index(on)?;
        let slot = (on * CELL_SLOTS..(on + 1) * CELL_SLOTS).find(|&slot| slots[slot] as usize == place);
        let slot = slot.ok_or(Refusal::NotOnCell(on))?;
        if parts.place {
            Ok(Object::Slot(slot))
        } else {
            Err(Refusal::Sticker)
        }
    }

    /// The region of a cell with these small letters in this orbit. Equally near letters may stand in either order.
    fn region(&self, orbit: usize, letters: &str) -> Result<usize, Refusal> {
        if letters.char_indices().any(|(at, letter)| letters[..at].contains(letter)) {
            return Err(Refusal::CornerTwice);
        }
        let row = &self.orbits[orbit];
        let count = row.groups.iter().sum();
        if letters.len() != count {
            return Err(Refusal::LetterCount { orbit, letters: count });
        }
        let (mut rest, mut written) = (letters, String::with_capacity(count));
        for &group in &row.groups {
            let (these, after) = rest.split_at(group);
            let mut these: Vec<char> = these.chars().collect();
            these.sort_unstable();
            written.extend(these);
            rest = after;
        }
        let key = |orbit: usize| (orbit, written.clone());
        self.region_of.get(&key(orbit)).copied().ok_or_else(|| {
            let twin = row.twin.is_some_and(|(twin, _)| self.region_of.contains_key(&key(twin)));
            Refusal::NoSuchOrder { orbit, twin }
        })
    }
}

fn wrong_kind(wanted: Kind, found: Object) -> Refusal {
    Kind::of(found).map_or(Refusal::NotAName, |found| Refusal::WrongKind { wanted, found })
}
