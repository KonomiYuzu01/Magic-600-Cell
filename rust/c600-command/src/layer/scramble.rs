//! The scramble of a new solve (K2, `session.scramble`; draft): a word of legal turns that the program draws and the
//! solver commits. The row writes the word into one phase of the operation draft ([`solving`]) and does nothing else: no
//! piece moves, and nothing is previewed or committed until the solver does it. The word is then previewed whole,
//! committed at once and undone in one step.
//!
//! **The letters** ([`GENERATOR`]). The puzzle has 1,200 generators, two of each cell: the odd number is the cell's
//! half-turn and the even number its third-turn. A letter is one of the 1,200 numbers, each as likely as another, and a
//! third-turn then takes one of its two directions, as likely as the other. This is how 0.4 drew them. A number that is
//! the one before it is drawn again, because the two together would be no turn or one turn: a half-turn undoes itself,
//! and a third-turn twice is the same turn the other way or none. The scramble would then have fewer turns than it says.
//! No other pair is drawn again: a half-turn and a third-turn of one cell, or two turns of cells that do not meet, are
//! two turns.
//!
//! The numbers come from SplitMix64, whose state starts at the seed. A number below n is a draw modulo n, where the
//! lowest 2^64 mod n draws are drawn again, so none is more likely than another. It is all whole numbers, so a seed and
//! a length give the same word on every machine, and a shorter word is the beginning of a longer one.
//!
//! **The record** says the generator, the seed and the length beside the letters. A replay and a preview read the
//! letters and never draw again, so a later generator with another name changes no solve.
//!
//! **A scramble stays apart** from the solver's turns. It goes only into an empty draft, and while it stands nothing is
//! added to the draft or takes its place; the solver clears its phase first. No macro is saved from it, no part of it is
//! committed or undone, and a recording leaves it out, as 0.4 left it out of a macro.

use super::solving::{draft_ref, phases, SCRAMBLED};
use super::*;

pub const SCRAMBLE_ROW: &str = "session.scramble";
/// The name of the rule that the head of this file writes down. Another rule gets another name.
pub const GENERATOR: &str = "c600-scramble-1";
/// The most turns that a scramble has, as in 0.4.
pub const LONGEST: u64 = 10_000;
/// The turns of a scramble whose length the solver does not say, as in 0.4.
pub const USUAL: u64 = 1_000;

/// How many turns of a scramble in a row make a word the scramble's ([`CommandLayer::no_scramble`]).
const RUN: usize = 4;

/// The generators of the puzzle.
const GENERATORS: u64 = 1_200;

/// What a scramble says of itself.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Scramble {
    /// The rule that drew the letters ([`GENERATOR`]).
    pub generator: String,
    pub length: u64,
    /// At most `i64::MAX`, the largest whole number of the journal's JSON.
    pub seed: u64,
}

impl Scramble {
    pub fn to_json(&self) -> Value {
        json::object([
            ("generator", Value::String(self.generator.clone())),
            ("length", Value::Int(self.length as i64)),
            ("seed", Value::Int(self.seed as i64)),
        ])
    }

    /// Reads the three fields of [`Scramble::to_json`], whatever stands beside them.
    pub(super) fn read(value: &Value) -> Option<Scramble> {
        let nat = |key: &str| u64::try_from(value.get(key)?.as_i64()?).ok();
        let generator = value.get("generator")?.as_str().filter(|name| !name.is_empty())?.to_owned();
        let length = nat("length").filter(|length| (1..=LONGEST).contains(length))?;
        Some(Scramble { generator, length, seed: nat("seed")? })
    }

    /// The phase part that holds this scramble: `{"letters": [...], "scramble": {"generator", "length", "seed"}}`.
    fn part(&self) -> Value {
        let letters = letters(self.seed, self.length).into_iter().map(Value::Int).collect();
        json::object([("letters", Value::Array(letters)), (SCRAMBLED, self.to_json())])
    }

    /// Reads [`Scramble::part`]'s form strictly, with as many letters as it says. Whether they are turns is the
    /// kernel's to say.
    pub(super) fn of_part(part: &Value) -> Option<Scramble> {
        let said = part.get(SCRAMBLED)?;
        let made = Scramble::read(said).filter(|made| made.to_json() == *said)?;
        let letters = part.get("letters")?.as_array()?;
        (part.as_object()?.len() == 2 && letters.len() as u64 == made.length).then_some(made)
    }
}

/// The scramble that a phase record holds, with the literal digest of its word, as a commit's journal record has it.
pub(super) fn staged(value: &RecordValue) -> Option<(Scramble, String)> {
    let part = value.payload.get("parts")?.as_array()?.first()?;
    let letters = part.get("letters")?.as_array()?.iter().map(|letter| i32::try_from(letter.as_i64()?).ok());
    Some((Scramble::of_part(part)?, crate::jumble::word_digest(&letters.collect::<Option<Vec<i32>>>()?)))
}

/// SplitMix64 (Steele, Lea and Flood, 2014).
struct Draws(u64);

impl Draws {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// A number below `n`, each as likely as another.
    fn below(&mut self, n: u64) -> u64 {
        let over = n.wrapping_neg() % n;
        loop {
            let draw = self.next();
            if draw >= over {
                return draw % n;
            }
        }
    }
}

/// The `length` letters that [`GENERATOR`] draws from `seed`. It reads nothing but the two numbers, so another row of the
/// layer that mixes the 600-cell first can draw its letters here too; what lengths it allows is that row's to say.
pub(super) fn letters(seed: u64, length: u64) -> Vec<i64> {
    let (mut draws, mut last) = (Draws(seed), 0);
    let mut word = Vec::new();
    while (word.len() as u64) < length {
        let turn = 1 + draws.below(GENERATORS) as i64;
        if turn == last {
            continue;
        }
        last = turn;
        word.push(if turn % 2 == 0 && draws.below(2) == 1 { -turn } else { turn });
    }
    word
}

fn form(detail: &str) -> Error {
    Error::new(code::ARGUMENT_FORM, detail)
}

/// The scramble that the arguments ask for. The table has no optional argument, so `null` is what the solver does not
/// say: 1,000 turns, and a seed of 32 random bits, which the record then says.
fn asked(args: &Value) -> Result<Scramble, Error> {
    let said = |name: &str| args.get(name).filter(|value| **value != Value::Null);
    let nat = |value: &Value| value.as_i64().and_then(|n| u64::try_from(n).ok());
    let length = said("length").map_or(Some(USUAL), nat).filter(|length| (1..=LONGEST).contains(length));
    let length = length.ok_or_else(|| form("a scramble has 1 to 10,000 turns"))?;
    let seed = match said("seed") {
        Some(seed) => nat(seed).ok_or_else(|| form("a seed is a whole number from 0 to 9223372036854775807"))?,
        None => crate::token::random_bits().into(),
    };
    Ok(Scramble { generator: GENERATOR.to_owned(), length, seed })
}

impl<S: Store> CommandLayer<S> {
    /// The scramble that stands in the draft, with the name of its phase: staged, and also after its commit until the
    /// solver clears the phase.
    pub fn staged_scramble(&self) -> Option<(&'static str, Scramble)> {
        phases(self).into_iter().find_map(|(phase, parts)| Some((phase, Scramble::of_part(parts.first()?)?)))
    }

    /// The part that `session.scramble` writes for `args`.
    pub(super) fn scramble_part(&self, args: &Value) -> Result<Value, Error> {
        Ok(asked(args)?.part())
    }

    /// The gate of the row with Jumble on, in the scramble's own words.
    pub(super) fn scramble_mode(&self) -> Result<(), Error> {
        self.retained_mode().map_err(|error| Error::new(error.code, "a scramble of the 600-cell needs Jumble off"))
    }

    /// Refuses a write of `parts` by `row` that would bring a scramble and turns of the solver's together, or put one in
    /// the place of the other, and names the phases that are full. A write that only clears a phase always may.
    pub(super) fn keeps_apart(&self, row: &str, parts: &[Value]) -> Result<(), Error> {
        let held = phases(self);
        let full: Vec<&str> = held.iter().filter(|(_, parts)| !parts.is_empty()).map(|(phase, _)| *phase).collect();
        let standing = held.iter().any(|(_, parts)| parts.iter().any(|part| part.get(SCRAMBLED).is_some()));
        if parts.is_empty() || full.is_empty() || !(standing || row == SCRAMBLE_ROW) {
            return Ok(());
        }
        let (last, first) = full.split_last().expect("a full phase");
        let named = if first.is_empty() { (*last).to_owned() } else { format!("{} and {last}", first.join(", ")) };
        let detail = match (standing, first.is_empty()) {
            (true, _) => format!("{named} holds a scramble, which stays apart from other turns; clear {named} first"),
            (_, true) => format!("a scramble needs an empty draft, and {named} holds turns; clear it first"),
            (_, false) => format!("a scramble needs an empty draft, and {named} hold turns; clear them first"),
        };
        Err(Error::new(code::NAMED_OBJECT_INVALID, detail))
    }

    /// Whether a part of the entry `entry` may be undone: not of one whose turns the program made. What was left of a
    /// scramble would be another scramble, and its solve an easier one; what was left of a reset would be a solve that the
    /// reset had all but finished.
    pub(crate) fn may_undo_part(&self, entry: u64) -> Result<(), Error> {
        if self.reset_at(entry) {
            return Err(form("a reset is undone only as a whole"));
        }
        if self.marks.of(entry).is_some() {
            return Err(form("a return is undone only as a whole"));
        }
        // What the head is inside stands on the undo stack, but for what made a practice copy.
        if !self.undo.contains(&entry) {
            return Err(self.nothing_to_undo());
        }
        match self.scramble_at(entry) {
            Some(_) => Err(form("a scramble is undone only as a whole: a part of it is another scramble")),
            None => Ok(()),
        }
    }

    /// Refuses `word` for a macro when it has turns of a scramble that this session staged, forwards or undone: [`RUN`] in a
    /// row, or the whole word when that is one turn shorter. Two turns are nobody's. Chance gives a word of 1,000 turns
    /// four in a row of a scramble of 1,000 about once in three million. It asks what is saved now; a replay does not, since a
    /// macro of before stays what it was.
    pub(super) fn no_scramble(&self, word: &[i64]) -> Result<(), Error> {
        let run = word.len().min(RUN);
        if run + 1 < RUN {
            return Ok(());
        }
        // A half-turn is the same turn both ways, and a scramble writes it without a sign.
        let plain = |word: &[i64]| -> Vec<i64> {
            word.iter().map(|&turn| if turn % 2 == 0 { turn } else { turn.abs() }).collect()
        };
        let ways = [plain(word), plain(&solving::undone(word))];
        let held: BTreeSet<&[i64]> = ways.iter().flat_map(|way| way.windows(run)).collect();
        let shares = |made: &Scramble| letters(made.seed, made.length).windows(run).any(|turns| held.contains(turns));
        match self.staged_scrambles().any(shares) {
            true => {
                let detail = "the word has turns of a scramble, which are not saved as a macro";
                Err(Error::new(code::NAMED_OBJECT_INVALID, detail))
            }
            false => Ok(()),
        }
    }

    /// Whether a recording leaves `invocation` out: the staging of a scramble, its preview and its commit are not the
    /// solver's work, and a playback would find no scramble in the draft.
    pub(super) fn scrambles(&self, invocation: &Invocation) -> bool {
        match invocation.row.as_str() {
            SCRAMBLE_ROW => true,
            "operation.preview" => {
                invocation.args.get("draft") == Some(&draft_ref()) && self.staged_scramble().is_some()
            }
            "operation.execute" => {
                let id = nat(invocation.args.get("preview"));
                let shown = self.preview().filter(|preview| Some(preview.id) == id);
                shown.is_some_and(|preview| matches!(preview.origin, Some(Origin::Scramble(_))))
            }
            _ => false,
        }
    }
}
