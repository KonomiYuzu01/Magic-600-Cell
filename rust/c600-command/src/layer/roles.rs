//! The solver's working orbit, the two buffers and the opening of one lock (K2; draft).
//!
//! | Row | What it writes |
//! | --- | --- |
//! | `orbit.switch {orbit}` | `solving/orbit`, `{"orbit": n}`, and `null` as the Target and as both buffers |
//! | `buffer.assign {role, position}` | `solving/buffer/a` or `solving/buffer/b`, `{"position": p}`; with the role `swap` and buffer B's position both, exchanged |
//! | `protection.orbit.unlock {orbit}` | the protected orbits without this one, on a confirmed press |
//!
//! Each is one action, so one undo brings back all that it let go. A switch to the orbit that is worked on lets the roles
//! go and keeps the orbit; where none is named it changes nothing and is refused. A position's number is that of the piece whose home it
//! is. The solver names every role and the program none: the certified buffers are told beside them as a fact of the
//! model, and the unfinished positions come in the order of their numbers, which says nothing else.
//!
//! A role belongs to the solve in which it was named ([`CommandLayer::completion`]): a scramble, a reset and an import begin
//! without one, and an undo past such a beginning gives the roles of the solve before again. A practice copy begins with
//! those of its solve, which the host names there again by these rows.
//! `solving/orbit` is the one source of the working orbit, for the filters and the short names too
//! ([`CommandLayer::working_orbit`]).

use c600_jumble::completion::PieceIssue;
use c600_kernel::{ORBITS, PIECES};

use super::*;

const SWITCH_ROW: &str = "orbit.switch";
const ASSIGN_ROW: &str = "buffer.assign";
const UNLOCK_ROW: &str = "protection.orbit.unlock";

pub(super) const ORBIT: &str = "solving/orbit";
const TARGET: &str = "solving/target";
pub(super) const BUFFERS: [&str; 2] = ["solving/buffer/a", "solving/buffer/b"];
/// The records of a switch. The journal takes the writes of an action in the order of their names, each with a value
/// ([`Transaction::from_json`]), so a role that was let go is a record whose payload is null.
const SWITCHED: [&str; 4] = [BUFFERS[0], BUFFERS[1], ORBIT, TARGET];
const ROLES: [&str; 2] = ["A", "B"];
/// The role of `buffer.assign` that exchanges the two buffers.
const SWAP: &str = "swap";

/// A position, and the piece whose stickers fill it: `None` while that is not known, as with Jumble on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Place {
    pub position: i64,
    pub occupant: Option<i64>,
}

/// The Target that the solver named: its position and the piece that is wanted there.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NamedTarget {
    pub place: Place,
    pub wanted: i64,
    /// Where the wanted piece stands, or `None` while that is not known.
    pub wanted_at: Option<i64>,
    /// Whether it was named at the present head ([`solving::CurrentTarget`]).
    pub current: bool,
}

/// What the solver named in the present solve ([`CommandLayer::roles`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Roles {
    pub orbit: Option<i64>,
    pub target: Option<NamedTarget>,
    /// Buffer A and buffer B.
    pub buffers: [Option<Place>; 2],
    /// The two buffers of the working orbit's certified star and the position of its third piece.
    pub certified: Option<[i64; 3]>,
}

/// A position that does not hold its own piece as at home. The issue is a fact of the position and no reason to choose
/// it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UnfinishedPosition {
    pub position: i64,
    pub occupant: Option<i64>,
    pub issue: PieceIssue,
}

/// A page of [`CommandLayer::unfinished`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Unfinished {
    pub positions: Vec<UnfinishedPosition>,
    /// How many positions of the orbit are unfinished in all; `None` while the facts of the head are not known.
    pub left: Option<usize>,
    /// Whether more follow behind the last of this page.
    pub more: bool,
}

pub(super) fn row(id: &str) -> bool {
    [SWITCH_ROW, ASSIGN_ROW, UNLOCK_ROW].contains(&id)
}

/// Whether only a row of this file writes the record `name`.
pub fn reserved(name: &str) -> bool {
    name == ORBIT || BUFFERS.contains(&name)
}

/// Whether `row` may go to another orbit, with all that a switch writes: the switch itself, a take-over of the plan
/// ([`super::plan`]) and the activation of Next ([`super::next`]).
pub(super) fn goes(row: &str) -> bool {
    [SWITCH_ROW, plan::TAKE, next::ACTIVATE].contains(&row)
}

/// Whether `row`, one of this file or one that goes to another orbit, writes the record `name`: such a row the four records
/// of a switch, an assignment a buffer, and an unlock none.
pub(super) fn writes(row: &str, name: &str) -> bool {
    (goes(row) && SWITCHED.contains(&name)) || (row == ASSIGN_ROW && BUFFERS.contains(&name))
}

/// Whether `transaction`, under such a row, may write the record `name`: an assignment alone only the one buffer that it
/// assigns.
pub(super) fn owns(transaction: &Transaction, name: &str) -> bool {
    let one = || transaction.record.as_ref().is_some_and(|write| write.name == name);
    writes(&transaction.row, name)
        && (goes(&transaction.row) || transaction.kind == TransactionKind::Workspace || one())
}

/// Whether a replayed write of `name` alone under `row` is this file's to judge ([`CommandLayer::replay_role`]).
pub(super) fn judges(id: &str, name: &str) -> bool {
    reserved(name) || row(id)
}

/// Whether `row` completes with the records of a switch or an exchange, which [`CommandLayer::replay_role_action`] has
/// judged, or the module of the row that goes to another orbit.
pub(super) fn switches(row: &str) -> bool {
    goes(row) || row == ASSIGN_ROW
}

/// The writes that put the buffers `pair` where [`ASSIGN_ROW`] puts one, and let go the one that is `None`.
fn buffers_to(pair: [Option<i64>; 2]) -> impl Iterator<Item = RecordWrite> {
    BUFFERS.into_iter().zip(pair).map(|(name, position)| {
        let value = match position {
            Some(position) => value(ASSIGN_ROW, json::object([("position", Value::Int(position))])),
            None => value(SWITCH_ROW, Value::Null),
        };
        RecordWrite { name: name.to_owned(), value: Some(value) }
    })
}

/// The four writes of a switch to `orbit`, in the order of their names, with the buffers and the Target that stand there
/// afterwards.
fn switch_to(orbit: usize, buffers: [Option<i64>; 2], target: Option<RecordValue>) -> Vec<RecordWrite> {
    let to = value(SWITCH_ROW, json::object([("orbit", Value::Int(orbit as i64))]));
    let target = target.unwrap_or_else(|| value(SWITCH_ROW, Value::Null));
    let write = |name: &str, value| RecordWrite { name: name.to_owned(), value: Some(value) };
    buffers_to(buffers).chain([write(ORBIT, to), write(TARGET, target)]).collect()
}

fn three_places(taken: &str, place: &str) -> Error {
    invalid(format!("{taken} is at {place}: the Target and the buffers are three different positions"))
}

/// The orbit that the solver works on in the present solve, or none.
pub fn working_orbit<S: Store>(layer: &CommandLayer<S>) -> Option<i64> {
    layer.named_role(ORBIT, "orbit")
}

/// The positions of the buffers A and B, each as far as the solver assigned it in the present solve.
pub fn buffers<S: Store>(layer: &CommandLayer<S>) -> [Option<i64>; 2] {
    BUFFERS.map(|record| layer.named_role(record, "position"))
}

/// Only the names the solver supplied. A run already copies the locked orbits in its protected set.
#[derive(Clone, Debug)]
pub struct Choices {
    pub orbit: Option<i64>,
    pub buffers: [Option<i64>; 2],
    /// Destination and wanted piece, both by home position.
    pub target: Option<(i64, i64)>,
    pub picked: std::collections::BTreeSet<usize>,
}

/// Role writes (including undo) and transient picks have separate counters. Locks use the protection revision.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ChoiceRevision {
    roles: [u64; 4],
    picked: u64,
}

impl<S: Store> CommandLayer<S> {
    pub fn choice_revision(&self) -> ChoiceRevision {
        let roles = SWITCHED.map(|name| self.records.get(name).map_or(0, |record| record.version));
        ChoiceRevision { roles, picked: self.filter_state.selected_piece_gen }
    }

    pub fn choices(&self) -> Choices {
        Choices {
            orbit: working_orbit(self),
            buffers: buffers(self),
            target: self.named_target().map(|t| (t.destination, t.piece)),
            picked: self.selected_piece().into_iter().collect(),
        }
    }
}

fn form(detail: &str) -> Error {
    Error::new(code::ARGUMENT_FORM, detail)
}

fn invalid(detail: impl Into<String>) -> Error {
    Error::new(code::NAMED_OBJECT_INVALID, detail)
}

fn number(args: &Value, key: &str) -> Option<i64> {
    args.get(key).and_then(Value::as_i64)
}

/// The number of a moving orbit in `args`.
pub(super) fn orbit_in(args: &Value) -> Result<usize, Error> {
    moving(number(args, "orbit").ok_or_else(|| form("`orbit` is an orbit's number"))?)
}

pub(super) fn moving(orbit: i64) -> Result<usize, Error> {
    let found = usize::try_from(orbit).ok().filter(|&orbit| orbit < ORBITS);
    found.ok_or_else(|| invalid(format!("orbit {orbit} is out of range (0 to {})", ORBITS - 1)))
}

fn value(row: &str, payload: Value) -> RecordValue {
    RecordValue { payload, provenance: row.to_owned() }
}

impl<S: Store> CommandLayer<S> {
    /// What the solver named in the present solve, with what stands there now. With Jumble on the names stay and what
    /// stands there is not known. A read changes nothing.
    pub fn roles(&self) -> Result<Roles, Error> {
        let place = |position| Ok::<_, Error>(Place { position, occupant: self.occupant(position)? });
        let orbit = working_orbit(self);
        let named = |target: solving::CurrentTarget| {
            let (wanted, wanted_at) = (target.piece, self.stands_at(target.piece)?);
            Ok::<_, Error>(NamedTarget {
                place: place(target.destination)?,
                wanted,
                wanted_at,
                current: target.current,
            })
        };
        let [a, b] = buffers(self).map(|position| position.map(place).transpose());
        let certified = orbit.and_then(|orbit| {
            let [a, b] = self.kernel.orbit_buffers(orbit as usize)?;
            Some([a, b, self.kernel.orbit_third(orbit as usize)?].map(|position| position as i64))
        });
        Ok(Roles { orbit, target: self.named_target().map(named).transpose()?, buffers: [a?, b?], certified })
    }

    /// Up to `limit` positions of `orbit` that are not finished, by their numbers from the first behind `after`. Only
    /// the orbit's own positions are read. Jumble on refuses it, as it refuses [`CommandLayer::positions`].
    pub fn unfinished(&self, orbit: i64, after: Option<i64>, limit: usize) -> Result<Unfinished, Error> {
        let members = &self.orbit_members()?[moving(orbit)?];
        self.retained_mode()?;
        let (homes, labels) = (self.home_slots()?, self.current.labels());
        let away =
            |position: &i64| homes.of(*position as usize).iter().any(|&slot| labels[slot as usize] != slot as i32);
        let from = members.partition_point(|&position| after.is_some_and(|after| position <= after));
        let mut wrong = members[from..].iter().copied().filter(away);
        let mut positions = Vec::new();
        for position in wrong.by_ref().take(limit) {
            let occupant = self.occupant(position)?;
            let own = occupant == Some(position);
            let issue = if own { PieceIssue::TurnedInPlace } else { PieceIssue::Moved };
            positions.push(UnfinishedPosition { position, occupant, issue });
        }
        let facts = self.completion().facts;
        let row = facts.as_ref().and_then(|facts| facts.orbits.iter().find(|row| i64::from(row.orbit) == orbit));
        Ok(Unfinished { positions, left: row.map(|row| row.pieces - row.home), more: wrong.next().is_some() })
    }

    /// The number that the solver wrote under `record` in the present solve.
    fn named_role(&self, record: &str, key: &str) -> Option<i64> {
        self.record(record).filter(|_| self.of_this_solve(record)).and_then(|value| number(&value.payload, key))
    }

    fn named_target(&self) -> Option<solving::CurrentTarget> {
        self.current_target().filter(|_| self.of_this_solve(TARGET))
    }

    /// The piece whose stickers fill `position`; `None` with Jumble on, and while no one piece fills it.
    fn occupant(&self, position: i64) -> Result<Option<i64>, Error> {
        let (homes, labels) = (self.home_slots()?, self.current.labels());
        let mut held =
            homes.of(position as usize).iter().map(|&slot| homes.position_of(labels[slot as usize] as usize));
        let piece = held.next().filter(|first| held.all(|piece| piece == *first));
        Ok(piece.filter(|_| self.jumbled.is_none()).map(|piece| piece as i64))
    }

    /// Where `piece` stands, looked for at the positions of its orbit, which it never leaves; a centre never moves.
    /// `None` with Jumble on.
    pub(super) fn stands_at(&self, piece: i64) -> Result<Option<i64>, Error> {
        if self.jumbled.is_some() {
            return Ok(None);
        }
        let orbit = self.orbit_members()?.iter().find(|members| members.binary_search(&piece).is_ok());
        for &position in orbit.map_or(&[piece][..], Vec::as_slice) {
            if self.occupant(position)? == Some(piece) {
                return Ok(Some(position));
            }
        }
        Ok(None)
    }

    /// The gate of a role row. The layer asks it for the row's availability only, so every write asks it again.
    pub(super) fn roles_gate(&self, id: &str) -> Result<(), Error> {
        // A lock is a fact of the session and opens with Jumble on too, as `protection.orbit.set` writes it.
        if id == UNLOCK_ROW {
            return Ok(());
        }
        self.retained_mode()
    }

    /// The check of a role row's arguments, for its availability and before its write.
    pub(super) fn check_role(&self, id: &str, args: &Value) -> Result<(), Error> {
        match id {
            SWITCH_ROW => self.switched(args).map(|_| ()),
            ASSIGN_ROW if swaps(args) => self.swapped(args).map(|_| ()),
            ASSIGN_ROW => self.assigned(args).map(|_| ()),
            UNLOCK_ROW => self.unlocked(args).map(|_| ()),
            _ => Ok(()),
        }
    }

    /// The writes of a switch to the orbit in `args`, for a press, its availability and its replay alike. The orbit that
    /// is worked on already is refused where no role is named: a press that changes nothing must not cost what a redo can
    /// bring back.
    fn switched(&self, args: &Value) -> Result<Vec<RecordWrite>, Error> {
        self.roles_gate(SWITCH_ROW)?;
        let orbit = orbit_in(args)?;
        let named = self.named_target().is_some() || buffers(self).iter().any(Option::is_some);
        if self.working_orbit() == Some(orbit) && !named {
            return Err(invalid(format!("O{orbit:02} is the working orbit already")));
        }
        Ok(switch_to(orbit, [None; 2], None))
    }

    /// The writes that make the pair of `target` with its `destination` the Target, on the orbit `orbit` of its piece: on
    /// another one than the working orbit after a switch, and on it beside the buffers, which stay.
    pub(super) fn to_target(
        &self,
        orbit: Option<usize>,
        target: RecordValue,
        destination: i64,
    ) -> Result<Vec<RecordWrite>, Error> {
        match orbit.filter(|orbit| self.working_orbit() != Some(*orbit)) {
            Some(orbit) => Ok(switch_to(orbit, [None; 2], Some(target))),
            None => match buffers(self).iter().position(|buffer| *buffer == Some(destination)) {
                Some(role) => Err(three_places(&format!("buffer {}", ROLES[role]), &self.place_words(destination))),
                None => Ok(vec![RecordWrite { name: TARGET.to_owned(), value: Some(target) }]),
            },
        }
    }

    /// The writes that go to `orbit` with `planned` as the buffers, and what the solver has set that they let go, by name.
    /// Where the solver works on it already, the Target stays, so no buffer goes to its position, and what would change
    /// nothing is refused.
    pub(super) fn to_orbit(
        &self,
        orbit: usize,
        planned: Option<[i64; 2]>,
    ) -> Result<(Vec<RecordWrite>, Vec<String>), Error> {
        let (held, target) = (buffers(self), self.named_target().map(|target| target.destination));
        let pair = planned.map_or([None; 2], |pair| pair.map(Some));
        let here = self.working_orbit() == Some(orbit);
        if here {
            if planned.is_none() || pair == held {
                return Err(invalid(format!("O{orbit:02} is the working orbit already, and no buffer would change")));
            }
            if let Some(place) = target.filter(|target| pair.contains(&Some(*target))) {
                return Err(three_places("the Target", &self.place_words(place)));
            }
        }
        let gone = |role: usize| held[role].filter(|_| !here || held[role] != pair[role]);
        let mut let_go: Vec<String> = target.filter(|_| !here).map(|_| "the Target".to_owned()).into_iter().collect();
        let_go.extend((0..2).filter(|&role| gone(role).is_some()).map(|role| format!("buffer {}", ROLES[role])));
        Ok((if here { buffers_to(pair).collect() } else { switch_to(orbit, pair, None) }, let_go))
    }

    /// The write that puts a buffer at a position of the working orbit, whether certified or not. Two roles at one
    /// position are refused, and none is moved (ADR-D01.62).
    fn assigned(&self, args: &Value) -> Result<(&'static str, RecordValue), Error> {
        self.roles_gate(ASSIGN_ROW)?;
        let role = args.get("role").and_then(Value::as_str);
        let role = ROLES.iter().position(|name| role == Some(name)).ok_or_else(|| form("`role` is A or B"))?;
        let position = number(args, "position").ok_or_else(|| form("`position` is a position's number"))?;
        if !(0..PIECES as i64).contains(&position) {
            return Err(invalid(format!("Position must be an integer in 0..{}", PIECES - 1)));
        }
        let orbit = self.working_orbit().ok_or_else(|| invalid("choose a working orbit first"))?;
        if self.orbit_members()?[orbit].binary_search(&position).is_err() {
            return Err(invalid(format!("{} is outside the working orbit O{orbit:02}", self.place_words(position))));
        }
        let (held, other) = (buffers(self), 1 - role);
        if held[role] == Some(position) {
            return Err(invalid(format!("buffer {} is at {} already", ROLES[role], self.place_words(position))));
        }
        let taken = match self.named_target() {
            _ if held[other] == Some(position) => Some(format!("buffer {}", ROLES[other])),
            Some(target) if target.destination == position => Some("the Target".to_owned()),
            _ => None,
        };
        match taken {
            Some(taken) => Err(three_places(&taken, &self.place_words(position))),
            None => {
                let payload = json::object([("position", Value::Int(position))]);
                Ok((BUFFERS[role], value(ASSIGN_ROW, payload)))
            }
        }
    }

    /// The writes that exchange the two buffers. The position is the one that buffer A goes to, so a press on what was
    /// shown earlier changes nothing else.
    fn swapped(&self, args: &Value) -> Result<Vec<RecordWrite>, Error> {
        self.roles_gate(ASSIGN_ROW)?;
        let [Some(a), Some(b)] = buffers(self) else { return Err(invalid("name both buffers first")) };
        if number(args, "position") != Some(b) {
            return Err(invalid("buffer B is not there any more"));
        }
        let write = |(name, to): (&str, i64)| {
            let payload = json::object([("position", Value::Int(to))]);
            RecordWrite { name: name.to_owned(), value: Some(value(ASSIGN_ROW, payload)) }
        };
        Ok(BUFFERS.into_iter().zip([b, a]).map(write).collect())
    }

    /// The protected orbits without the one in `args`, which must be among them.
    fn unlocked(&self, args: &Value) -> Result<ProtectedSet, Error> {
        let orbit = orbit_in(args)?;
        let locked = self.locked_orbits();
        if !locked.contains(&orbit) {
            return Err(invalid(format!("O{orbit:02} is not locked")));
        }
        let left: Vec<i64> = locked.iter().filter(|&&held| held != orbit).map(|&held| held as i64).collect();
        Ok(self.kernel.protected_set(&left)?)
    }

    pub(super) fn write_role(
        &mut self,
        caller: &Caller,
        invocation: &Invocation,
        request: &str,
    ) -> Result<(Option<u64>, Status), Error> {
        let (args, meta) = (&invocation.args, Meta::of(caller, invocation, request));
        let adoption = match invocation.row.as_str() {
            SWITCH_ROW => {
                let writes = self.switched(args)?;
                let writes = self.checked_writes(SWITCH_ROW, &switch_result(&writes), Cow::Owned(writes))?;
                let job = self.next_job();
                self.workspace_adoption(meta, job, writes, None)
            }
            ASSIGN_ROW if swaps(args) => {
                let writes = self.swapped(args)?;
                let writes = self.checked_writes(ASSIGN_ROW, &swap_result(&writes), Cow::Owned(writes))?;
                let job = self.next_job();
                self.workspace_adoption(meta, job, writes, None)
            }
            ASSIGN_ROW => {
                let (name, value) = self.assigned(args)?;
                self.plan_record(meta, name.to_owned(), value)
            }
            _ => self.plan_orbits(meta, self.unlocked(args)?)?,
        };
        self.transact(adoption)
    }

    /// Whether a stored action under a role row is one that a press of the solver makes, before anything of it is
    /// adopted: its kind, its caller, and for a switch and an exchange all its records. The one record of an assignment is judged in
    /// [`CommandLayer::replay_role`].
    pub(super) fn replay_role_action(&self, tx: &Transaction) -> Result<(), String> {
        let made = match (tx.row.as_str(), tx.kind) {
            (SWITCH_ROW, TransactionKind::Workspace) => {
                let orbit = switched_to(&tx.records);
                let writes = orbit.and_then(|orbit| self.switched(orbit).ok());
                let whole = |writes: &Vec<RecordWrite>| {
                    *writes == tx.records && tx.result.as_deref() == Some(&*switch_result(writes))
                };
                !tx.confirm && writes.as_ref().is_some_and(whole)
            }
            (ASSIGN_ROW, TransactionKind::Workspace) => {
                let to = tx.records.first().and_then(|write| Some(&write.value.as_ref()?.payload));
                let writes = to.and_then(|to| self.swapped(to).ok());
                let whole = |writes: &Vec<RecordWrite>| {
                    *writes == tx.records && tx.result.as_deref() == Some(&*swap_result(writes))
                };
                !tx.confirm && writes.as_ref().is_some_and(whole)
            }
            (ASSIGN_ROW, TransactionKind::Record) => !tx.confirm,
            (UNLOCK_ROW, TransactionKind::Protection) => {
                let locked = self.locked_orbits();
                let gone = locked.iter().filter(|orbit| !tx.orbits.contains(orbit)).count();
                tx.confirm && gone == 1 && tx.orbits.len() + 1 == locked.len()
            }
            _ => false,
        };
        let made = made && matches!(tx.caller, Caller::Shell);
        made.then_some(()).ok_or_else(|| format!("an action under `{}` that no press of the solver makes", tx.row))
    }

    /// Whether a stored write of `name` alone is an assignment that the solver could make there.
    pub(super) fn replay_role(&self, tx: &Transaction, name: &str, stored: &RecordValue) -> Result<(), String> {
        let role = BUFFERS.iter().position(|buffer| *buffer == name).filter(|_| tx.row == ASSIGN_ROW);
        let made = role.zip(number(&stored.payload, "position")).and_then(|(role, position)| {
            let args = [("role", Value::String(ROLES[role].to_owned())), ("position", Value::Int(position))];
            self.assigned(&json::object(args)).ok()
        });
        let same = made.is_some_and(|(_, value)| value == *stored);
        same.then_some(()).ok_or_else(|| format!("invalid write of `{name}` by `{}`", tx.row))
    }
}

fn swaps(args: &Value) -> bool {
    args.get("role").and_then(Value::as_str) == Some(SWAP)
}

/// What the completion of an exchange names as its result: the digest of both payloads.
fn swap_result(writes: &[RecordWrite]) -> String {
    let payloads = writes.iter().filter_map(|write| Some(write.value.as_ref()?.payload.clone()));
    digest(&Value::Array(payloads.collect()))
}

/// What a switch wrote as its orbit.
fn switched_to(writes: &[RecordWrite]) -> Option<&Value> {
    writes.iter().find(|write| write.name == ORBIT).and_then(|write| Some(&write.value.as_ref()?.payload))
}

/// What the completion of a switch names as its result: the digest of the orbit's payload.
fn switch_result(writes: &[RecordWrite]) -> String {
    switched_to(writes).map_or_else(String::new, digest)
}
