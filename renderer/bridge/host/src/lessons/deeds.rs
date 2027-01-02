//! Whether a level's deed is done in the open practice copy. Each check looks at what was done there: at the state, the
//! locks, the records and the actions of the copy's journal. It never looks at keys, and it knows no solution: an answer is
//! compared with the value as it stands in the copy, worked out at the check.
//!
//! A check gives one [`Point`] for each thing that the level asks for. A point that is missing says what is missing and not
//! what would be right.
//!
//! The journal counts as a whole behind the start of the copy, so an undo takes no deed back (R3). What a level asks of the
//! state, such as a block that stands right, counts as it stands at the check.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use c600_command::kept::{Block, BlockMode, Kept, Lock};
use c600_command::layer::CERTIFICATE;
use c600_command::macros::{literal_digest, MACRO_PREFIX};
use c600_command::solving::DRAFT;
use c600_command::{
    code, Actions, Alphabet, CommandLayer, Error, ExpectedKind, Macro, MacroRevisionRef, Object, Origin, RecordValue,
    SavedSet, TransactionKind, Worksheet, SAVED_SET_PREFIX, WORKSHEET_LOAD_ROW, WORKSHEET_SAVE_ROW,
};
use c600_kernel::json::Value;
use c600_kernel::{Derivation, Effect, Kernel, ProtectedSet, Snapshot, ORBITS};
use c600_session::JournalStore;

use super::facts::Found;
use super::table::{Cover, Deed};

type Layer = CommandLayer<JournalStore>;

pub(super) const TARGET: &str = "solving/target";
const HOME_BLOCK: &str = "block/home";
pub(super) const LOCK_PREFIX: &str = "lock/";
/// The names of the draft's phases behind [`DRAFT`].
const PHASES: [&str; 3] = ["/prepare", "/core", "/cleanup"];
/// The rows that commit what the solver drafted.
pub(super) const COMMITS: [&str; 2] = ["operation.execute", "operation.preview.commit"];

/// Why a turn that was let go was not checked, as an option of the ask says it.
const NEXT_CAME: &str = "the next turn was let go before the check ended";

/// One thing that the level asks for. `name` is that of the answer that it is about, or of the deed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Point {
    pub name: &'static str,
    pub done: bool,
    pub says: String,
}

fn point(name: &'static str, done: bool, yes: &str, no: &str) -> Point {
    Point { name, done, says: if done { yes } else { no }.to_owned() }
}

/// A command of this opening of the copy that was refused, with the newest entry that the journal had then.
#[derive(Clone, Debug)]
pub struct Refused {
    pub row: String,
    pub code: String,
    pub after: u64,
}

/// An action of the copy behind its start.
struct Act {
    order: u64,
    kind: TransactionKind,
    target: Option<u64>,
    row: String,
    pre: String,
    post: String,
    literal: String,
    /// The number of the protection that the action left, and the orbits that it locks.
    protection: u64,
    orbits: Vec<usize>,
    writes: Vec<(String, Option<RecordValue>)>,
}

/// A commit of the draft, with what each phase held then.
struct Drafted {
    order: u64,
    phases: [Phase; 3],
}

/// What a phase of the draft held: its word, the turns that made it, and the macros in it, each as it was then.
#[derive(Clone, Default)]
struct Phase {
    letters: Vec<i64>,
    turns: usize,
    macros: Vec<RecordValue>,
}

impl Drafted {
    fn letters(&self) -> Vec<i64> {
        self.phases.iter().flat_map(|phase| &phase.letters).copied().collect()
    }
}

/// What the host remembers of this opening of the copy, and what it computed of the state. None of it is in the journal, so
/// it is gone with the opening.
#[derive(Default)]
pub struct Seen {
    /// The refusals, oldest first. They are kept with the window's receipts.
    pub refused: Vec<Refused>,
    /// The previews that touch a closed lock: the literal digest of each word, and the newest entry that the journal had
    /// then.
    pub stopped: Vec<(String, u64)>,
    /// Whether the solver gave a command a key of their own. Settings have no history of their own that would say so: a
    /// change by hand is in no journal.
    pub gave_key: bool,
    /// The newest turns that were let go at the head and not checked: how many go together, and whether the last of them and
    /// the turn that came before its check are of one seat.
    pub unchecked: Option<(usize, bool)>,
    /// How many pairs the newest repair list without a row had tried.
    pub tried_in_vain: Option<u64>,
    /// How many ν values are not 0 at the head, and how many after the newest set that was checked there.
    pub after_set: Option<(usize, usize)>,
    /// What was computed of the state for the deeds that ask for it ([`super::facts`]); `None` with Jumble off too.
    pub found: Option<Found>,
}

/// The open copy, as a check reads it.
pub struct Copy<'a> {
    pub layer: &'a mut Layer,
    /// How many actions made the copy. What the solver did comes after them.
    pub start: u64,
    pub seen: Seen,
}

fn failed(error: c600_kernel::Error) -> Error {
    match error {
        c600_kernel::Error::Refusal(refusal) => refusal.into(),
        c600_kernel::Error::Certificate(error) => Error::new(CERTIFICATE, error.0),
    }
}

fn undone(letters: &[i64]) -> Vec<i64> {
    letters.iter().rev().map(|letter| -letter).collect()
}

/// Whether nothing blocks the cap that a level has as a blocked one.
fn is_open(found: &Found) -> bool {
    matches!(found, Found::Blocked { pieces: 0, .. })
}

fn number(value: &Value, below: usize) -> Option<usize> {
    value.as_i64().and_then(|n| usize::try_from(n).ok()).filter(|&n| n < below)
}

/// A list of orbits as a set; `None` for anything else, and for one that is named twice.
fn orbits(value: &Value) -> Option<BTreeSet<usize>> {
    let list = value.as_array()?;
    let read: BTreeSet<usize> = list.iter().map(|orbit| number(orbit, ORBITS)).collect::<Option<_>>()?;
    (read.len() == list.len()).then_some(read)
}

impl Copy<'_> {
    fn kernel(&self) -> &Kernel {
        self.layer.kernel()
    }

    /// The state just after the entry `order`, or at the start of the copy for 0.
    pub fn state(&mut self, order: u64) -> Result<Snapshot, Error> {
        let revision = self.layer.revision();
        let asked = [
            ("session", Value::String(revision.session.clone())),
            ("epoch", Value::Int(revision.epoch as i64)),
            ("entry", Value::Int(order as i64)),
        ];
        self.layer.history_state(&c600_kernel::json::object(asked))
    }

    fn effect(&self, letters: &[i64]) -> Result<Effect, Error> {
        self.kernel().effect(&self.kernel().word(letters)?).map_err(failed)
    }

    /// The state from which `letters` led to `after`.
    fn before(&self, after: &Snapshot, letters: &[i64]) -> Result<Snapshot, Error> {
        let word = self.kernel().word(&undone(letters))?;
        match self.kernel().derive(after, &word, &ProtectedSet::none()).map_err(failed)? {
            Derivation::Derived(made) => Ok(made.state),
            Derivation::Refused(_) => Err(Error::new(code::NAMED_OBJECT_INVALID, "a free word was refused")),
        }
    }

    fn acts(&self) -> Result<Vec<Act>, Error> {
        let start = self.start;
        self.layer.store().history_reader().read_transactions(|all| {
            let behind = all.iter().filter(|t| t.order > start);
            behind
                .map(|t| Act {
                    order: t.order,
                    kind: t.kind,
                    target: t.target,
                    row: t.row.clone(),
                    pre: t.pre.clone(),
                    post: t.post.clone(),
                    literal: t.literal.clone(),
                    protection: t.revision.protection,
                    orbits: t.orbits.clone(),
                    writes: t.record.iter().chain(&t.records).map(|w| (w.name.clone(), w.value.clone())).collect(),
                })
                .collect()
        })
    }

    /// The commits of the draft in their order. What the phases held is read from the writes before the commit: the phases
    /// whose letters together are the word that was committed. A phase that an earlier commit emptied is not among them,
    /// though its record still has its steps.
    fn drafted(&self, acts: &[Act]) -> Vec<Drafted> {
        let mut records: HashMap<&str, &RecordValue> = HashMap::new();
        let mut found = Vec::new();
        let mut fresh = 0;
        for act in acts {
            if act.kind == TransactionKind::Commit && COMMITS.contains(&act.row.as_str()) {
                found.extend(drafted(&records, fresh, act.order, &act.literal));
                fresh = 0;
            }
            for (name, value) in &act.writes {
                let phase = PHASES.iter().position(|phase| name.strip_prefix(DRAFT) == Some(*phase));
                fresh |= phase.map_or(0, |at| 1 << at);
                match value {
                    Some(value) => records.insert(name, value),
                    None => records.remove(name.as_str()),
                };
            }
        }
        found
    }

    fn has_own_macro(&self, commit: &Drafted) -> bool {
        let own = |held: &RecordValue| self.layer.macro_origin(held).is_some_and(|origin| own(&origin));
        let core = &commit.phases[1].macros;
        !core.is_empty() && core.iter().all(own)
    }

    /// The commits of the draft with a macro in Core and none there but the solver's own, newest first.
    fn with_own_macro(&self, acts: &[Act]) -> Vec<Drafted> {
        let mut all = self.drafted(acts);
        all.retain(|commit| self.has_own_macro(commit));
        all.reverse();
        all
    }

    /// An answer that names a place or a piece: its number, or its name as it is typed.
    fn object(&self, value: &Value, kind: ExpectedKind) -> Option<usize> {
        if let Some(text) = value.as_str() {
            return match self.layer.read_object(text, kind).ok()?.object {
                Object::Piece(id) | Object::Position(id) => Some(id),
                _ => None,
            };
        }
        number(value, c600_kernel::PIECES)
    }

    /// The value at the head of the last of these records.
    fn kept<T: Kept>(&self, name: &str) -> Option<T> {
        self.layer.record(name).and_then(|value| T::read(name, &value.payload).ok())
    }

    /// Whether `deed` is done, point by point, with what the solver answered.
    pub fn check(&mut self, deed: &'static Deed, answer: &Value) -> Result<Vec<Point>, Error> {
        let said = |name: &str| answer.get(name).unwrap_or(&Value::Null);
        match deed {
            Deed::None => Ok(Vec::new()),
            Deed::Locate { piece } => {
                let stands = self.layer.positions(&[*piece as i64])?[0].position;
                let named = self.object(said("place"), ExpectedKind::Position);
                let done = named.is_some() && named == stands;
                Ok(vec![point("place", done, "The piece stands there.", "The piece does not stand there.")])
            }
            Deed::ThereAndBack { turn } => self.there_and_back(*turn),
            Deed::Residual { orbit } => self.residual(*orbit, said("count"), said("solved")),
            Deed::RefusedByLock { orbit } => self.refused_by_lock(*orbit),
            Deed::Roles { target, buffer } => self.roles(*target, *buffer, said("wanted_at"), said("held")),
            Deed::EmptyCore => self.empty_core(),
            Deed::OwnMacro => self.own_macro(said("macro"), said("orbits"), said("three_cycle")),
            Deed::Placement { target } => self.placement(*target),
            Deed::Reuse => self.reuse(),
            Deed::HomeBlock => self.home_block(),
            Deed::TwoSets => self.two_sets(said("changed")),
            Deed::OwnKey => {
                let yes = "The command has your key.";
                let no = "No command was given a key of your own since the practice was opened.";
                Ok(vec![point("deed", self.seen.gave_key, yes, no)])
            }
            Deed::Orientation { pieces } => self.orientation(pieces, said("groups")),
            Deed::ExactOrbit => {
                let done = !self.finished_here()?.is_empty();
                let yes = "An orbit is finished exactly that was not at the start.";
                Ok(vec![point("deed", done, yes, "No orbit more than at the start is finished exactly.")])
            }
            Deed::Whole => {
                let done = self.layer.snapshot().digest() == self.kernel().solved().digest();
                Ok(vec![point("deed", done, "The puzzle is solved.", "The puzzle is not solved yet.")])
            }
            Deed::Seams { .. } => Ok(self.seams(said("count"), said("floor"))),
            Deed::BlockedCap { covers, .. } => Ok(self.blocked_cap(covers, answer)),
            Deed::LetGo => Ok(self.let_go(said("unchecked"), said("why"))),
            Deed::Repair => self.repair(said("n"), said("pairs")),
            Deed::NuAfterSet => Ok(self.nu_after_set(said("before"), said("after"))),
        }
    }

    fn seams(&self, count: &Value, floor: &Value) -> Vec<Point> {
        let Some(Found::Seams(Some(stands))) = self.seen.found else {
            return vec![Point { name: "count", done: false, says: "The cap cannot turn in this state.".to_owned() }];
        };
        vec![
            point("count", count.as_i64() == Some(stands.0), "That is its N_c.", "Its N_c is another number."),
            point("floor", floor.as_i64() == Some(stands.1), "That is its floor.", "Its floor is another number."),
        ]
    }

    fn blocked_cap(&self, asked: &'static [Cover], answer: &Value) -> Vec<Point> {
        let Some(Found::Blocked { pieces, covers }) = self.seen.found.as_ref().filter(|found| !is_open(found)) else {
            let says = "Nothing blocks the cap any more. Open the practice again.".to_owned();
            return vec![Point { name: "blocking", done: false, says }];
        };
        let blocking = answer.get("blocking").and_then(Value::as_i64) == Some(*pieces as i64);
        let (yes, no) = ("So many pieces block the cap.", "Another number of pieces blocks the cap.");
        let mut points = vec![point("blocking", blocking, yes, no)];
        for (cover, stands) in asked.iter().zip(covers) {
            let right = match stands {
                Some(true) => "yes",
                Some(false) => "no",
                None => "not defined",
            };
            let said = answer.get(&cover.ask).and_then(Value::as_str) == Some(right);
            points.push(point(
                &cover.ask,
                said,
                "So it stands in the covers.",
                "The covers say otherwise, or nothing is said.",
            ));
        }
        points
    }

    fn let_go(&self, unchecked: &Value, why: &Value) -> Vec<Point> {
        let (count, seated) = self.seen.unchecked.unwrap_or((0, false));
        let said = unchecked.as_i64();
        vec![
            point(
                "deed",
                seated,
                "The next turn of the seat was let go before the check of the one before it ended.",
                "No turn of a seat was let go here before the check of its turn before had ended.",
            ),
            point(
                "unchecked",
                count > 0 && said == i64::try_from(count).ok(),
                "So many turns stand in the newest row of turns that were not checked.",
                "Another number of turns stands in the newest row of turns that were not checked.",
            ),
            point("why", why.as_str() == Some(NEXT_CAME), "That is why.", "That is not why."),
        ]
    }

    fn repair(&self, n: &Value, pairs: &Value) -> Result<Vec<Point>, Error> {
        let listed = |order| self.layer.origin_at(order) == Some(Origin::Repair);
        let of_list = |act: &Act| act.kind == TransactionKind::JumbleWord && listed(act.order);
        let committed = self.acts()?.iter().any(of_list);
        let stands = match self.seen.found {
            Some(Found::Count(stands)) => n.as_i64() == Some(stands),
            _ => false,
        };
        let tried = self.seen.tried_in_vain;
        let none = "No repair list without a row was read since the practice was opened.";
        let other = "The newest list without a row tried another number of pairs.";
        Ok(vec![
            point(
                "deed",
                committed,
                "A row of a repair list was committed whole.",
                "No row of a list was committed whole.",
            ),
            point("n", stands, "That is N now.", "N is another number now."),
            point(
                "pairs",
                tried.is_some_and(|tried| pairs.as_i64() == i64::try_from(tried).ok()),
                "So many pairs were tried.",
                if tried.is_some() { other } else { none },
            ),
        ])
    }

    fn nu_after_set(&self, before: &Value, after: &Value) -> Vec<Point> {
        let Some(stands) = self.seen.after_set else {
            let says = "No set of corrections was checked in this state.".to_owned();
            return vec![Point { name: "deed", done: false, says }];
        };
        let says = |said: &Value, stands: usize| said.as_i64() == i64::try_from(stands).ok();
        vec![
            point("deed", true, "A set of corrections was checked.", ""),
            point("before", says(before, stands.0), "So many are not 0.", "Another number of them is not 0."),
            point(
                "after",
                says(after, stands.1),
                "So many are not 0 after the set.",
                "Another number of them is not 0 then.",
            ),
        ]
    }

    fn there_and_back(&self, turn: i64) -> Result<Vec<Point>, Error> {
        let acts = self.acts()?;
        let (there, back) = (literal_digest(Alphabet::Full, &[turn]), literal_digest(Alphabet::Full, &[-turn]));
        let commits = |literal: &str| -> Vec<&Act> {
            acts.iter().filter(|act| act.kind == TransactionKind::Commit && act.literal == literal).collect()
        };
        let (there, back) = (commits(&there), commits(&back));
        let taken = there.iter().any(|turned| {
            let undo = |act: &&Act| act.kind == TransactionKind::Undo && act.target == Some(turned.order);
            acts.iter().find(undo).is_some_and(|undo| undo.post == turned.pre)
        });
        let opposite = there.iter().any(|turned| {
            let returns = |act: &&Act| act.order > turned.order && act.pre == turned.post && act.post == turned.pre;
            back.iter().any(returns)
        });
        Ok(vec![
            point(
                "undo",
                taken,
                "The turn was taken back with Undo, to the same state.",
                "The turn was not made and taken back with Undo yet.",
            ),
            point(
                "opposite",
                opposite,
                "The opposite turn led back to the same state.",
                "The turn was not made and taken back with the opposite turn yet.",
            ),
        ])
    }

    /// The orbits whose pieces are all at home and turned right at the entry `order`, or at the start for 0.
    fn exact_orbits(&mut self, order: u64) -> Result<BTreeSet<usize>, Error> {
        let state = self.state(order)?;
        self.exact_orbits_of(&state)
    }

    /// The orbits that are finished now and were not at the start of the copy.
    pub(super) fn finished_here(&mut self) -> Result<BTreeSet<usize>, Error> {
        let before = self.exact_orbits(0)?;
        Ok(self.exact_orbits_now()?.difference(&before).copied().collect())
    }

    fn exact_orbits_now(&self) -> Result<BTreeSet<usize>, Error> {
        self.exact_orbits_of(self.layer.snapshot())
    }

    fn exact_orbits_of(&self, state: &Snapshot) -> Result<BTreeSet<usize>, Error> {
        let progress = self.kernel().progress(state)?;
        Ok(progress.rows.iter().filter(|row| row.solved == row.pieces).map(|row| row.orbit).collect())
    }

    fn residual(&self, orbit: usize, count: &Value, solved: &Value) -> Result<Vec<Point>, Error> {
        let progress = self.kernel().progress(self.layer.snapshot())?;
        let left = progress.rows.iter().find(|row| row.orbit == orbit).map(|row| row.pieces - row.solved);
        let works = self.layer.roles()?.orbit == Some(orbit as i64);
        Ok(vec![
            point("orbit", works, "You work on the orbit.", "Another orbit is the working orbit, or none."),
            point(
                "count",
                left.is_some() && number(count, usize::MAX) == left,
                "So many places are not home.",
                "Another number of places is not home.",
            ),
            point(
                "solved",
                orbits(solved) == Some(self.exact_orbits_now()?),
                "These are the solved orbits.",
                "These are not exactly the solved orbits.",
            ),
        ])
    }

    /// Every single turn moves pieces of every orbit, so a turn that was refused while the orbit was locked met that lock.
    fn refused_by_lock(&self, orbit: usize) -> Result<Vec<Point>, Error> {
        let acts = self.acts()?;
        let now = self.layer.held_places();
        let places = (0u32..).zip(self.kernel().position_orbits()).filter(|&(_, &of)| of as usize == orbit);
        let locked = places.map(|(place, _)| place).all(|place| now.binary_search(&place).is_ok());
        let held = |refused: &&Refused| {
            refused.row == "twist.apply" && by_lock(refused) && locked_then(&acts, refused.after, orbit)
        };
        let tried = self.seen.refused.iter().any(|refused| held(&refused));
        let solved = self.exact_orbits_now()?.contains(&orbit);
        Ok(vec![
            point("lock", locked && solved, "The solved orbit is locked.", "The solved orbit is not locked."),
            point(
                "deed",
                tried,
                "A turn was refused for the lock.",
                "No turn was refused for this lock since the practice was opened.",
            ),
        ])
    }

    fn roles(&self, target: usize, buffer: usize, at: &Value, held: &Value) -> Result<Vec<Point>, Error> {
        let roles = self.layer.roles()?;
        let named = roles.target.as_ref().filter(|named| named.place.position == target as i64);
        let named = named.filter(|named| named.wanted == target as i64);
        let b = roles.buffers[1].as_ref().filter(|b| b.position == buffer as i64);
        let wanted_at = named.and_then(|named| named.wanted_at);
        let holds = b.and_then(|b| b.occupant);
        let same =
            |answered: Option<usize>, stands: Option<i64>| stands.is_some() && answered.map(|n| n as i64) == stands;
        Ok(vec![
            point("target", named.is_some(), "The Target is named.", "The Target is another place, or none."),
            point("buffer", b.is_some(), "Buffer B is named.", "Buffer B is another place, or none."),
            point(
                "wanted_at",
                same(self.object(at, ExpectedKind::Position), wanted_at),
                "The Wanted piece is there.",
                "The Wanted piece is not there.",
            ),
            point(
                "held",
                same(self.object(held, ExpectedKind::Piece), holds),
                "Buffer B holds this piece.",
                "Buffer B holds another piece.",
            ),
        ])
    }

    fn empty_core(&self) -> Result<Vec<Point>, Error> {
        let acts = self.acts()?;
        // With nothing in Core and the same state behind it, Cleanup is the inverse, however it is spelled: the two turns of
        // a half-turn back are the half-turn again.
        let pure = |commit: &Drafted| {
            let [prepare, core, cleanup] = &commit.phases;
            prepare.turns == 2 && core.letters.is_empty() && !cleanup.letters.is_empty()
        };
        let same = |order: u64| acts.iter().any(|act| act.order == order && act.pre == act.post);
        let done = self.drafted(&acts).iter().any(|commit| pure(commit) && same(commit.order));
        Ok(vec![point(
            "deed",
            done,
            "Prepare and its inverse were committed, and the state is the same.",
            "No commit of two turns in Prepare, an empty Core and their inverse in Cleanup stands in the history.",
        )])
    }

    fn own_macro(&self, named: &Value, moves: &Value, three_cycle: &Value) -> Result<Vec<Point>, Error> {
        let held = MacroRevisionRef::from_json(named).and_then(|reference| {
            let mut library = self.layer.macro_library_after(None);
            library.find(|held| held.reference == reference && own(&held.origin))?;
            self.layer.record(&reference.record)
        });
        let effect = match held.and_then(|value| Macro::read(&value.payload).ok()) {
            Some(held) if held.alphabet == Alphabet::Full && held.identity == self.kernel().identity() => {
                Some(self.effect(&held.letters)?)
            }
            _ => None,
        };
        let effect = effect.filter(|effect| effect.moved_pieces > 0);
        let (reached, cycle) = effect.as_ref().map_or((None, None), |effect| {
            let orbits = effect.support.iter().filter_map(|row| usize::try_from(row.orbit).ok()).collect();
            (Some(orbits), Some(is_three_cycle(self.kernel(), effect)))
        });
        let (said_orbits, said_cycle) = (
            orbits(moves),
            match three_cycle {
                Value::Bool(said) => Some(*said),
                _ => None,
            },
        );
        Ok(vec![
            point(
                "macro",
                effect.is_some(),
                "It is a macro of your own.",
                "This names no macro of your own that turns anything.",
            ),
            point(
                "orbits",
                reached.is_some() && said_orbits == reached,
                "These are the orbits that it moves.",
                "These are not exactly the orbits that it moves.",
            ),
            point(
                "three_cycle",
                cycle.is_some() && said_cycle == cycle,
                "That is what its whole effect says.",
                "Its whole effect says otherwise, or you have not said it yet.",
            ),
        ])
    }

    /// The commits, newest first, that `right` holds for, which gets the states before and after.
    fn a_commit(
        &mut self,
        commits: &[Drafted],
        mut right: impl FnMut(&Kernel, &Drafted, &Snapshot, &Snapshot) -> Result<bool, Error>,
    ) -> Result<bool, Error> {
        for commit in commits {
            let after = self.state(commit.order)?;
            let before = self.before(&after, &commit.letters())?;
            if right(self.layer.kernel(), commit, &before, &after)? {
                return Ok(true);
            }
        }
        Ok(false)
    }

    fn placement(&mut self, target: usize) -> Result<Vec<Point>, Error> {
        let acts = self.acts()?;
        let mut commits = self.with_own_macro(&acts);
        let used = !commits.is_empty();
        commits.retain(|commit| named_target(&acts, commit.order) == Some((target, target)));
        let done = self.a_commit(&commits, |kernel, _, before, after| came_home(kernel, target, before, after))?;
        Ok(vec![
            point(
                "macro",
                used,
                "A macro of your own was committed in Core.",
                "No commit has a macro of your own, and no other macro, in Core yet.",
            ),
            point(
                "deed",
                done,
                "The Wanted piece came home, and the orbit keeps what was home.",
                "No such commit brought the Wanted piece of the named Target home and kept what was home in its orbit.",
            ),
        ])
    }

    /// Whether the commit `order` had macros of the solver's own in Core and no other ones, and brought the piece of the
    /// Target that was named then home and kept what was home in its orbit.
    pub(super) fn brings_home(&mut self, order: u64) -> Result<bool, Error> {
        let reader = self.layer.store().history_reader();
        let Some((target, post)) = reader.read_transactions(|all| {
            let post = all.iter().rev().find(|t| t.order == order)?.post.clone();
            let before = all.iter().rev().filter(|t| t.order < order);
            let mut writes = before.flat_map(|t| t.record.iter().chain(&t.records).rev());
            let named = writes.find(|write| write.name == TARGET)?;
            Some((target_of(named.value.as_ref()?)?, post))
        })?
        else {
            return Ok(false);
        };
        let (piece, place) = target;
        if piece != place {
            return Ok(false);
        }
        let stands = self.layer.snapshot();
        let after = if stands.digest() == post { stands.clone() } else { self.state(order)? };
        let home = |state: &Snapshot| -> Result<bool, Error> {
            Ok(self.layer.kernel().positions(state, &[piece as i64])?[0].position_correct())
        };
        // Most commits end here, and only what follows reads the whole journal.
        if !home(&after)? {
            return Ok(false);
        }
        let commit = reader.read_transactions(|all| {
            let commit = all.iter().rev().find(|t| t.order == order)?;
            let records = standing(all, order, |_| true);
            let mut fresh = 0;
            for t in all.iter().rev().skip_while(|t| t.order >= order) {
                let names = t.record.iter().chain(&t.records).filter_map(|write| write.name.strip_prefix(DRAFT));
                names.filter_map(|name| PHASES.iter().position(|phase| *phase == name)).for_each(|at| fresh |= 1 << at);
                if t.kind == TransactionKind::Commit && COMMITS.contains(&t.row.as_str()) {
                    break;
                }
            }
            drafted(&records, fresh, order, &commit.literal)
        })?;
        let Some(commit) = commit.filter(|commit| self.has_own_macro(commit)) else { return Ok(false) };
        let before = self.before(&after, &commit.letters())?;
        came_home(self.layer.kernel(), piece, &before, &after)
    }

    fn orientation(&mut self, pieces: &[usize], groups: &Value) -> Result<Vec<Point>, Error> {
        let named = |piece: &usize| {
            let orbit = self.kernel().position_orbits()[*piece];
            let progress = self.kernel().progress(self.layer.snapshot()).ok()?;
            let group = &progress.rows.iter().find(|row| row.orbit as i32 == orbit)?.orientation;
            let short = group.split(' ').next()?.to_owned();
            Some(groups.get(&piece.to_string())?.as_str()? == short)
        };
        let right = pieces.iter().all(|piece| named(piece) == Some(true));
        let all = groups.as_object().is_some_and(|groups| groups.len() == pieces.len());
        let acts = self.acts()?;
        let commits = self.with_own_macro(&acts);
        let pieces: Vec<i64> = pieces.iter().map(|&piece| piece as i64).collect();
        let done = self.a_commit(&commits, |kernel, _, before, after| {
            let (before, after) = (kernel.positions(before, &pieces)?, kernel.positions(after, &pieces)?);
            Ok(before.iter().zip(&after).any(|(before, after)| !before.solved() && after.solved()))
        })?;
        Ok(vec![
            point("groups", right && all, "These are their groups.", "A group is missing, or is another one."),
            point(
                "deed",
                done,
                "A commit with a macro of your own set one of them right.",
                "No commit with a macro of your own, and no other macro, in Core set one of them right yet.",
            ),
        ])
    }

    fn reuse(&self) -> Result<Vec<Point>, Error> {
        let acts = self.acts()?;
        let sheet = |act: &Act, row: &str| {
            let written = act.writes.first().filter(|_| act.row == row && act.kind == TransactionKind::Record)?;
            Some((written.0.clone(), Worksheet::from_payload(&written.1.as_ref()?.payload)?))
        };
        // Each load of a sheet that was saved here for another Target.
        let mut loads = Vec::new();
        for saved in &acts {
            let Some((name, _)) = sheet(saved, WORKSHEET_SAVE_ROW) else { continue };
            for loaded in acts.iter().filter(|act| act.order > saved.order) {
                let Some((_, held)) = sheet(loaded, WORKSHEET_LOAD_ROW).filter(|(again, _)| *again == name) else {
                    continue;
                };
                let (then, now) = (named_target(&acts, saved.order), named_target(&acts, loaded.order));
                if then.zip(now).is_some_and(|(then, now)| then.0 != now.0) {
                    loads.push((loaded, held));
                }
            }
        }
        let drafted = self.drafted(&acts);
        // The sheet as it was loaded met a closed lock in its preview, and then the same Core went through with another
        // Prepare under the very locks that it had met.
        let (mut stopped, mut done) = (false, false);
        for (loaded, held) in &loads {
            let word = literal_digest(Alphabet::Full, &held.letters());
            for (_, after) in self.seen.stopped.iter().filter(|(met, after)| *met == word && *after >= loaded.order) {
                let locks = stood(&acts, *after).map(|act| act.protection);
                stopped = true;
                done |= drafted.iter().any(|commit| {
                    let under = stood(&acts, commit.order).map(|act| act.protection);
                    let [prepare, core, _] = &commit.phases;
                    let kept = !core.letters.is_empty() && core.letters == held.phases[1];
                    let changed = kept && prepare.letters != held.phases[0];
                    commit.order > *after && under == locks && changed
                });
            }
        }
        Ok(vec![
            point(
                "sheet",
                !loads.is_empty(),
                "A work sheet of your own was loaded for a second Target.",
                "No work sheet that you saved here was loaded again for another Target yet.",
            ),
            point(
                "lock",
                stopped,
                "Its preview met something that is protected.",
                "No preview of the loaded sheet met something protected since the practice was opened.",
            ),
            point(
                "deed",
                done,
                "The same Core was committed with another Prepare.",
                "The Core of the sheet was not committed with another Prepare under the same protection yet.",
            ),
        ])
    }

    fn home_block(&mut self) -> Result<Vec<Point>, Error> {
        let acts = self.acts()?;
        // How many members the block had after each of its changes. What an undo brings back is no extension.
        let (mut size, mut extended) = (0, false);
        for act in &acts {
            for (name, value) in act.writes.iter().filter(|(name, _)| name == HOME_BLOCK) {
                let block = value.as_ref().and_then(|value| Block::read(name, &value.payload).ok());
                let now = block.map_or(0, |block| block.members.len());
                extended |= act.kind != TransactionKind::Undo && size > 0 && now > size;
                size = now;
            }
        }
        let block: Block = self.kept(HOME_BLOCK).unwrap_or_default();
        let grew = block.members.len() > 1 && extended;
        let pieces: Vec<i64> = block.members.iter().map(|member| member.piece as i64).collect();
        let stands = |state: &Snapshot| -> Result<bool, Error> {
            let found = self.layer.kernel().positions(state, &pieces)?;
            // A block that the solver carried elsewhere by a word has other places than the homes of its pieces.
            let right = |(member, found): (&c600_command::kept::BlockMember, &c600_kernel::PiecePosition)| {
                member.place == member.piece
                    && found.position == Some(member.place as usize)
                    && (member.mode == BlockMode::Position || found.solved())
            };
            Ok(block.members.iter().zip(&found).all(right))
        };
        let now = !pieces.is_empty() && stands(self.layer.snapshot())?;
        let begun = self.state(0)?;
        let begun = pieces.is_empty() || {
            let found = self.layer.kernel().positions(&begun, &pieces)?;
            block.members.iter().zip(&found).all(|(member, found)| {
                found.position == Some(member.place as usize) && (member.mode == BlockMode::Position || found.solved())
            })
        };
        let held = self.layer.held_places();
        let locked = block.members.iter().all(|member| held.binary_search(&(member.place as u32)).is_ok());
        Ok(vec![
            point("block", grew, "The Home block was extended.", "No Home block was declared and then extended yet."),
            point(
                "deed",
                now && !begun,
                "Every place of it is right now.",
                "Not every place of it is right, or all of them were at the start.",
            ),
            point("lock", !pieces.is_empty() && locked, "The block is protected.", "The block is not protected."),
        ])
    }

    fn two_sets(&mut self, changed: &Value) -> Result<Vec<Point>, Error> {
        let model = self.layer.revision().identity.clone();
        let acts = self.acts()?;
        // The sets that stand, each with the action that wrote it last.
        let mut sets = Vec::new();
        for (name, _) in self.layer.records().range(SAVED_SET_PREFIX.to_owned()..) {
            let Some(own) = name.strip_prefix(SAVED_SET_PREFIX) else { break };
            let read =
                self.layer.record(name).and_then(|value| SavedSet::from_record(own, &model, &value.payload).ok());
            let wrote = acts.iter().rev().find(|act| act.writes.iter().any(|(written, _)| written == name));
            if let (Some(read), Some(wrote)) = (read, wrote) {
                sets.push((read.set, wrote.order));
            }
        }
        let members = |set: &SavedSet| set.members.iter().map(|&n| n as i64).collect::<Vec<_>>();
        let (mut paired, mut turned) = (false, false);
        for (pieces, first) in sets.iter().filter(|(set, _)| set.kind == "identity") {
            for (places, second) in sets.iter().filter(|(set, _)| set.kind == "position") {
                let then = self.state(*first.max(second))?;
                let (of, at): (Vec<i64>, BTreeSet<usize>) =
                    (members(pieces), places.members.iter().map(|&place| place as usize).collect());
                let stand = |state: &Snapshot| -> Result<Option<BTreeSet<usize>>, Error> {
                    let found = self.layer.kernel().positions(state, &of)?;
                    Ok(found.iter().map(|piece| piece.position).collect())
                };
                if of.is_empty() || stand(&then)? != Some(at.clone()) {
                    continue;
                }
                paired = true;
                turned |= stand(self.layer.snapshot())?.is_some_and(|now| now != at);
            }
        }
        Ok(vec![
            point(
                "sets",
                paired,
                "Both sets are saved.",
                "There is no set of pieces with a set of exactly the places where they stood.",
            ),
            point(
                "deed",
                turned,
                "A turn moved some of the pieces away from the places.",
                "The pieces still stand on these places. Turn once, so that some of them move.",
            ),
            // A set of pieces keeps its pieces wherever they go. So the places are the set that holds others, as soon as one
            // of the pieces has left them.
            point(
                "changed",
                turned && changed.as_str() == Some("places"),
                "Yes: other pieces stand on these places now.",
                "Look at both sets again after the turn.",
            ),
        ])
    }
}

fn by_lock(refused: &Refused) -> bool {
    [code::ORBIT_WOULD_MOVE, c600_jumble::codes::PIECE_WOULD_MOVE].contains(&refused.code.as_str())
}

/// The newest action up to the entry `order`: its protection is the one that stood then.
fn stood(acts: &[Act], order: u64) -> Option<&Act> {
    acts.iter().rev().find(|act| act.order <= order)
}

/// Whether a lock held the whole orbit at the entry `order`: the orbit's own, or a closed layer of locks. What is held now
/// the program's one judge says ([`CommandLayer::held_places`]); what was held then stands in the actions alone.
fn locked_then(acts: &[Act], order: u64, orbit: usize) -> bool {
    let mut layers = BTreeMap::new();
    for act in acts.iter().take_while(|act| act.order <= order) {
        let written = act.writes.iter().filter(|(name, _)| name.starts_with(LOCK_PREFIX));
        layers.extend(written.map(|(name, value)| (name, value)));
    }
    let closed = |(name, value): (&String, &Option<RecordValue>)| {
        let lock = value.as_ref().and_then(|value| Lock::read(name, &value.payload).ok());
        lock.is_some_and(|lock| lock.on && lock.holds.orbits.contains(&(orbit as u64)))
    };
    stood(acts, order).is_some_and(|act| act.orbits.contains(&orbit)) || layers.into_iter().any(closed)
}

/// The piece and the place of the Target that was named last before the action `order`.
fn named_target(acts: &[Act], order: u64) -> Option<(usize, usize)> {
    let before = acts.iter().rev().filter(|act| act.order < order);
    let (_, value) = before.flat_map(|act| act.writes.iter().rev()).find(|(name, _)| name == TARGET)?;
    target_of(value.as_ref()?)
}

fn target_of(value: &RecordValue) -> Option<(usize, usize)> {
    let id = |key: &str| number(value.payload.get(key)?, c600_kernel::PIECES);
    Some((id("piece")?, id("destination")?))
}

/// The records with a `wanted` name as they stood before the action `order`.
pub(super) fn standing<'a>(
    all: &'a Actions,
    order: u64,
    wanted: impl Fn(&str) -> bool,
) -> HashMap<&'a str, &'a RecordValue> {
    let mut stand = HashMap::new();
    for write in all.iter().take_while(|t| t.order < order).flat_map(|t| t.record.iter().chain(&t.records)) {
        match &write.value {
            _ if !wanted(&write.name) => None,
            Some(value) => stand.insert(write.name.as_str(), value),
            None => stand.remove(write.name.as_str()),
        };
    }
    stand
}

/// Whether the piece `target` came to its own place from `before` to `after`, and every piece of its orbit that stood at
/// its own place still does.
fn came_home(kernel: &Kernel, target: usize, before: &Snapshot, after: &Snapshot) -> Result<bool, Error> {
    let orbit = kernel.position_orbits()[target];
    let orbits = kernel.position_orbits().iter().enumerate();
    let pieces: Vec<i64> = orbits.filter(|&(_, &of)| of == orbit).map(|(piece, _)| piece as i64).collect();
    let (before, after) = (kernel.positions(before, &pieces)?, kernel.positions(after, &pieces)?);
    let mut both = before.iter().zip(&after);
    let came = both
        .clone()
        .any(|(before, after)| before.piece == target && !before.position_correct() && after.position_correct());
    Ok(came && both.all(|(before, after)| !before.position_correct() || after.position_correct()))
}

/// Whether nobody but the solver had a part in a macro of this origin, as the Library tells it.
pub(super) fn own(origin: &Value) -> bool {
    let kind = origin.get("kind").and_then(Value::as_str);
    origin.get("label") == Some(&Value::Null) && !matches!(kind, None | Some("program" | "imported"))
}

/// The phases of the draft, or else of a work sheet, whose word the commit `order` made, from the records as they stood
/// then. Of the phases, `fresh` are those that were written since the commit before.
fn drafted(records: &HashMap<&str, &RecordValue>, fresh: u8, order: u64, literal: &str) -> Option<Drafted> {
    let phases = PHASES.map(|phase| {
        let value = records.get(format!("{DRAFT}{phase}").as_str());
        let parts = value.and_then(|value| value.payload.get("parts")?.as_array()).unwrap_or_default();
        let mut held = Phase::default();
        for part in parts {
            let (letters, named) = part_letters(records, part)?;
            held.turns += turns(&letters)?;
            held.letters.extend(letters);
            held.macros.extend(named);
        }
        Some(held)
    });
    let made = |phases: &[Phase; 3]| {
        let letters: Vec<i64> = phases.iter().flat_map(|phase| &phase.letters).copied().collect();
        literal_digest(Alphabet::Full, &letters) == literal
    };
    // An earlier commit emptied the phases that were not written since, unless an undo took it back. So first the fresh
    // ones, then every phase, and then the rest.
    for kept in [fresh, 7, 6, 5, 3, 4, 2, 1] {
        let held = |at: usize| match &phases[at] {
            _ if kept >> at & 1 == 0 => Some(Phase::default()),
            phase => phase.clone(),
        };
        let (Some(prepare), Some(core), Some(cleanup)) = (held(0), held(1), held(2)) else { continue };
        let phases = [prepare, core, cleanup];
        if made(&phases) {
            return Some(Drafted { order, phases });
        }
    }
    // A work sheet is previewed and committed as it stands, without the draft.
    let sheets = records.values().filter_map(|value| Worksheet::from_payload(&value.payload));
    let sheet = sheets.into_iter().find(|sheet| literal_digest(Alphabet::Full, &sheet.letters()) == literal)?;
    let named = sheet.macro_version.iter().filter(|held| held.record.starts_with(MACRO_PREFIX));
    let named = named.filter_map(|held| records.get(held.record.as_str()).map(|value| RecordValue::clone(value)));
    let mut macros = [Vec::new(), named.collect(), Vec::new()].into_iter();
    let phases = sheet.phases.map(|letters| {
        let turns = turns(&letters).unwrap_or_default();
        Phase { letters, turns, macros: macros.next().unwrap_or_default() }
    });
    Some(Drafted { order, phases })
}

/// The letters of one part of a phase, those that it spells out or those of the record that it names, and the record when
/// it is a macro.
fn part_letters(records: &HashMap<&str, &RecordValue>, part: &Value) -> Option<(Vec<i64>, Option<RecordValue>)> {
    if let Some(letters) = part.get("letters") {
        return Some((letters.as_array()?.iter().map(Value::as_i64).collect::<Option<_>>()?, None));
    }
    let name = part.get("record")?.as_str()?;
    let value: &RecordValue = records.get(name)?;
    let (letters, named) = if name.starts_with(MACRO_PREFIX) {
        (Macro::read(&value.payload).ok()?.letters, Some(value.clone()))
    } else {
        (value.operation()?, None)
    };
    Some((if part.get("inverse").is_some() { undone(&letters) } else { letters }, named))
}

/// How many turns make `letters`, where the letters of one turn stand together: most turns of a cell take two or more.
fn turns(letters: &[i64]) -> Option<usize> {
    let letters: Vec<i32> = letters.iter().map(|&letter| i32::try_from(letter).ok()).collect::<Option<_>>()?;
    c600_names::turns(&letters).ok().map(|turns| turns.len())
}

/// Whether three places change their pieces in the whole effect, and nothing else moves.
fn is_three_cycle(kernel: &Kernel, effect: &Effect) -> bool {
    let places = kernel.slot_positions();
    let pairs = effect.source().iter().zip(effect.destination());
    let places: BTreeSet<(i32, i32)> = pairs.map(|(&from, &to)| (places[from as usize], places[to as usize])).collect();
    effect.moved_pieces == 3 && places.len() == 3 && places.iter().all(|(from, to)| from != to)
}
