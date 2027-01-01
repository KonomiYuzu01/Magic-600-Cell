//! The steps with Jumble on in a session's log (W13; ADR-D01.80): each crossing, each turn or word with Jumble on and each exit
//! of the journal, as the extension [`c600_log::jumble`] says them, and the engine that turns them again when a log is checked.
//!
//! - The log says what the journal says: the exact rotations, each step's state before and after it, a crossing's witness and
//!   an exit's certificate. Nothing is worked out anew here, and no menu is needed to write a log.
//! - What the journal names by an action, the log names by that action's entry.
//! - One session has one pinned menu: a journal whose crossings name two has no log.

use std::collections::{BTreeMap, HashMap};

use c600_command::jumble_engine::{MenuTurn, Poses};
use c600_command::store::identity_from_json;
use c600_command::workspace::RecordWrite;
use c600_command::{
    Error, JumbleEngine, Scramble, Transaction, TransactionKind, JUMBLE_SCRAMBLE_RECORD, JUMBLE_WORD_ROW,
};
use c600_kernel::json::Value;
use c600_kernel::{IdentityBlock, Kernel, Refusal};
use c600_log::code;
use c600_log::jumble::{Jumble, JumbleAct, JumbleStep, Jumbling, Left, Off, On, Scrambled, Turn};

use super::{Conversion, Maker};

/// The steps so far.
#[derive(Default)]
pub(super) struct Steps {
    jumble: Option<Jumble>,
    /// The place of each rotation record, by its canonical text.
    places: HashMap<String, u64>,
    /// The digest of the poses after each step's node, or nothing after an exit.
    poses: BTreeMap<String, Option<String>>,
}

/// A record of the journal that does not read. The layer that wrote it reads it again at every opening, so there is none
/// unless the journal is damaged.
fn broken(what: &str) -> Error {
    Error::new(code::PERSISTENCE_FORMAT, format!("{what} of the journal has no form in a log"))
}

/// The scramble that the word `t` committed, when it is the one which stands among the records `stands`. The layer knows it in
/// the same way.
pub(super) fn scrambled(stands: &BTreeMap<&str, &RecordWrite>, t: &Transaction) -> Option<Scramble> {
    let staged = stands.get(JUMBLE_SCRAMBLE_RECORD).filter(|_| t.row == JUMBLE_WORD_ROW)?;
    let payload = &staged.value.as_ref()?.payload;
    let literal = payload.get("literal").and_then(Value::as_str);
    Scramble::read(payload.get("scramble")?).filter(|_| literal == Some(&*t.literal))
}

impl Steps {
    /// The rotations of a turn or a word.
    pub(super) fn rotations(t: &Transaction) -> &[Value] {
        t.rotation.as_ref().map_or(&t.rotations[..], std::slice::from_ref)
    }

    /// Adds what `t`, whose node in the log is `entry`, did. `maker` says who made its turns.
    pub(super) fn take(
        &mut self,
        t: &Transaction,
        entry: String,
        c: &Conversion,
        (maker, scramble): (Maker, Option<Scramble>),
    ) -> Result<(), Error> {
        let (pre, post) = (t.pre.clone(), t.post.clone());
        let act = match t.kind {
            TransactionKind::Crossing | TransactionKind::Exit => {
                let record = t.crossing.as_ref().ok_or_else(|| broken("a crossing"))?;
                let identity = record.get("identity").and_then(identity_from_json);
                self.of(identity.ok_or_else(|| broken("a crossing's identity"))?)?;
                match t.kind {
                    TransactionKind::Crossing => JumbleAct::On(on(record, pre, post, c)?),
                    _ => JumbleAct::Off(off(record, pre, post, c)?),
                }
            }
            _ => {
                let rotations = Self::rotations(t).iter().map(|record| self.place(record)).collect::<Result<_, _>>()?;
                let (origin, assistance, note) = maker;
                let made = |made: Scramble| {
                    let lattice_length = made.lattice_length().ok_or_else(|| broken("the rule of a scramble"))?;
                    Ok::<_, Error>(Scrambled {
                        lattice_length,
                        length: made.length,
                        seed: made.seed,
                        generator: made.generator,
                    })
                };
                let scramble = scramble.map(made).transpose()?;
                let (literal, origin) = (t.literal.clone(), origin.to_owned());
                JumbleAct::Turn(Turn { rotations, literal, origin, note, assistance, scramble, pre, post })
            }
        };
        let on = !matches!(act, JumbleAct::Off(_));
        self.poses.insert(entry.clone(), on.then(|| t.post.clone()));
        self.jumble.as_mut().ok_or_else(|| broken("a turn before any crossing"))?.steps.push(JumbleStep { entry, act });
        Ok(())
    }

    /// The jumbled puzzle of the session: the one that its first crossing names, and every other must.
    fn of(&mut self, identity: IdentityBlock) -> Result<(), Error> {
        let empty = || Jumble { identity: identity.clone(), rotations: Vec::new(), steps: Vec::new(), saved: None };
        if self.jumble.get_or_insert_with(empty).identity != identity {
            let detail = "the session crossed to Jumble on under two twist menus, and a log has one";
            return Err(Error::new(c600_command::code::ROW_NOT_BUILT, detail));
        }
        Ok(())
    }

    /// Where a rotation record stands in the log.
    fn place(&mut self, record: &Value) -> Result<u64, Error> {
        let rotations = &mut self.jumble.as_mut().ok_or_else(|| broken("a turn before any crossing"))?.rotations;
        Ok(*self.places.entry(record.canonical()).or_insert_with(|| {
            rotations.push(record.clone());
            rotations.len() as u64 - 1
        }))
    }

    /// The digest of the poses where the cursor of `c` stands, or `None` with Jumble off there.
    fn standing(&self, c: &Conversion) -> Option<String> {
        let mut node = c.head.as_ref();
        while let Some(id) = node {
            if let Some(poses) = self.poses.get(id) {
                return poses.clone();
            }
            node = c.parents.get(id)?.as_ref();
        }
        None
    }

    /// All of it, where the cursor stands at the end.
    pub(super) fn done(self, c: &Conversion) -> Option<Jumble> {
        let saved = self.standing(c);
        self.jumble.map(|jumble| Jumble { saved, ..jumble })
    }
}

/// The entry of the action that the event `e<order>` names.
fn entry(record: &Value, key: &str, c: &Conversion) -> Result<String, Error> {
    let event = record.get(key).and_then(Value::as_str).and_then(|event| event.strip_prefix('e')?.parse::<u64>().ok());
    event.and_then(|order| c.nodes.get(&order).cloned()).ok_or_else(|| broken("the action that a crossing names"))
}

fn count(record: &Value) -> Option<u64> {
    record.get("letters").and_then(Value::as_i64).and_then(|n| u64::try_from(n).ok())
}

fn on(record: &Value, pre: String, post: String, c: &Conversion) -> Result<On, Error> {
    let from = record.get("crossing").map(|_| entry(record, "crossing", c)).transpose()?;
    let word = record.get("word").and_then(Value::as_str);
    let (letters, word) = count(record).zip(word).ok_or_else(|| broken("a crossing's witness"))?;
    Ok(On { from, letters, word: word.to_owned(), pre, post })
}

fn off(record: &Value, pre: String, post: String, c: &Conversion) -> Result<Off, Error> {
    let journal = record.get("journal").ok_or_else(|| broken("an exit's journal"))?;
    let word = journal.get("word").and_then(Value::as_str);
    let (letters, word) = count(journal).zip(word).ok_or_else(|| broken("an exit's journal"))?;
    let certificate = record.get("certificate").cloned().ok_or_else(|| broken("an exit's certificate"))?;
    Ok(Off { on: entry(record, "episode", c)?, letters, word: word.to_owned(), certificate, pre, post })
}

// ----- the check -----

/// The command layer's engine for the check of a log.
pub(super) struct Engine<'a>(pub(super) &'a JumbleEngine);

fn refusal(error: Error) -> Refusal {
    Refusal { code: error.code, message: error.detail, fact: error.fact }
}

impl Jumbling for Engine<'_> {
    type Twist = MenuTurn;
    type Poses = Poses;

    fn identity(&self) -> IdentityBlock {
        self.0.identity()
    }

    fn twist(&self, rotation: &Value) -> Result<MenuTurn, Refusal> {
        self.0.turn_of(rotation).map_err(refusal)
    }

    fn enter(&self, from: Option<&Poses>, letters: &[i32], labels: &str) -> Result<Poses, Refusal> {
        self.0.enter(from, letters, labels).map_err(refusal)
    }

    fn turn(&self, poses: &Poses, word: &[MenuTurn]) -> Result<(Poses, String), Refusal> {
        self.0.turn(poses, word).map_err(refusal)
    }

    fn digest<'p>(&self, poses: &'p Poses) -> &'p str {
        poses.digest()
    }

    fn leave(&self, kernel: &Kernel, poses: &Poses) -> Result<Left, Refusal> {
        let exit = self.0.leave(kernel, poses).map_err(refusal)?;
        Ok(Left { state: exit.state, letters: exit.letters, word: exit.word, certificate: exit.certificate })
    }
}
