//! A marked place in a solve, and the return to one (K2 gap 25: `session.checkpoint.save`, `.restore`; draft).
//!
//! - A mark is a version of the record `checkpoint/<name>`: the entry of the head, the digest of its state, and how things
//!   stood then (finished orbits, locks, roles, the settings' digest), which is shown and never put back. A save moves
//!   nothing, and no undo reaches it. A name that has a mark needs `confirm: true`, and the older version stays.
//! - The state lies beside the journal under its digest before the journal names it ([`Store::keep_state`]). The journal
//!   alone decides: where the state is missing, the turns lead to it.
//! - A return is one new commit: the turns from the head back to where both lines meet and on to the marked entry, or with
//!   Jumble on the exact twists. It is judged as every commit, under the locks and the rule of now, and must end in the
//!   state of the mark. One undo takes it back. It earns and begins nothing and counts no turns.
//! - A later way leads on from the marked entry and not over the return ([`CommandLayer::way`]), so ways are the solver's
//!   own turns, however often they return. None leads out of the solve or through a change of Jumble on or off.

use std::hash::{DefaultHasher, Hash, Hasher};

use c600_jumble::codes::PIECE_WOULD_MOVE;
use c600_jumble::completion::CompletionFacts;

use super::completion::Since;
use super::earlier::Way;
use super::solve_record::{number, or_null, text};
use super::*;

pub const SAVE_ROW: &str = "session.checkpoint.save";
pub const RESTORE_ROW: &str = "session.checkpoint.restore";
pub const MARK_PREFIX: &str = "checkpoint/";
/// The most characters of a mark's name.
pub const NAME_LENGTH: usize = 80;
/// The most turns of a return: the kernel's bound of one recipe.
const LONGEST: usize = 3_000_000;

/// One version of a mark, with what stood there.
pub(crate) struct Mark {
    payload: Value,
    record: String,
    version: u64,
    pub(crate) entry: u64,
    state: String,
    solve: u64,
    pub(super) finished: Option<Vec<Since>>,
    /// How many pieces of the centres and of each orbit are home.
    home: Option<Vec<usize>>,
    prints: Option<Vec<u64>>,
}

#[derive(Default)]
pub(crate) struct Marks {
    /// Every version of every mark, by the action that saved it.
    kept: BTreeMap<u64, Mark>,
    /// The returns, each with the action that saved its mark.
    returns: BTreeMap<u64, u64>,
}

impl Marks {
    /// The mark that the return `node` stands at, and `None` for any other node.
    pub(crate) fn of(&self, node: u64) -> Option<&Mark> {
        self.kept.get(self.returns.get(&node)?)
    }

    /// The returns, each with the action whose state its mark has.
    pub(super) fn returns(&self) -> BTreeMap<u64, u64> {
        self.returns.iter().filter_map(|(node, mark)| Some((*node, self.kept.get(mark)?.entry))).collect()
    }

    /// The action that saved the mark that the return `node` stands at, and `None` for any other node.
    pub(super) fn saved_at(&self, node: u64) -> Option<u64> {
        self.returns.get(&node).copied()
    }

    /// The node of the mark that the `CheckpointRef` `named` names.
    pub(super) fn place(&self, named: &Value) -> Option<u64> {
        let named = reference(named)?;
        self.kept.values().find(|mark| (&*mark.record, mark.version) == named).map(|mark| mark.entry)
    }
}

pub(crate) fn nameable(name: &str) -> bool {
    (1..=NAME_LENGTH).contains(&name.chars().count()) && name.trim() == name && !name.chars().any(char::is_control)
}

/// The record and the version that a `CheckpointRef`, `{"record": "checkpoint/<name>", "version": n}`, names.
pub(crate) fn reference(value: &Value) -> Option<(&str, u64)> {
    let record = value.as_object().filter(|fields| fields.len() == 2)?.get("record")?.as_str()?;
    let version = u64::try_from(value.get("version")?.as_i64()?).ok().filter(|&version| version > 0)?;
    nameable(record.strip_prefix(MARK_PREFIX)?).then_some((record, version))
}

/// Whether `write` is a mark as the row writes it. A record of such a name from before the row is none.
fn is_mark(write: &RecordWrite) -> bool {
    let Some((name, value)) = write.name.strip_prefix(MARK_PREFIX).zip(write.value.as_ref()) else { return false };
    nameable(name) && value.provenance == SAVE_ROW && value.payload.get("name") == Some(&text(name))
}

pub(super) fn none<T>(code: &'static str, why: impl Into<String>) -> Result<T, Error> {
    Err(Error::new(code, why))
}

impl<S: Store> CommandLayer<S> {
    /// The node of the head, as the revision names it.
    pub(super) fn stands_on(&self) -> u64 {
        self.revision.head[1..].parse().expect("the head names an action")
    }

    /// Where a mark made now is.
    fn mark_place(&self) -> [(&'static str, Value); 3] {
        let puzzle = if self.jumbled.is_some() { "jumble-on" } else { "jumble-off" };
        [("entry", number(self.stands_on())), ("puzzle", text(puzzle)), ("state", text(self.state_digest()))]
    }

    /// The write of a mark named `name` at the head.
    fn mark_here(&self, name: &str) -> RecordWrite {
        let whole = |facts: CompletionFacts| facts.orbits[1..].iter().filter(|row| row.home == row.pieces).count();
        let finished = or_null(self.completion().facts.map(|facts| number(whole(facts) as u64)));
        let role = |role: Option<i64>| or_null(role.map(Value::Int));
        let locked = self.locked_orbits().iter().map(|&orbit| number(orbit as u64)).collect();
        let locks = self.locks();
        // Only where one is closed: a mark of before the layers says nothing of them either.
        let layers = locks.has_layers().then(|| ("layers", locks.named_layers()));
        let then = [
            ("buffers", Value::Array(roles::buffers(self).map(role).to_vec())),
            ("locked", Value::Array(locked)),
            ("orbit", role(roles::working_orbit(self))),
            ("policy", text(policy_name(self.policy))),
            ("settings", self.settings()),
            ("target", role(self.current_target().map(|target| target.piece))),
        ];
        let then =
            Value::Object(then.into_iter().chain(layers).map(|(name, value)| (name.to_owned(), value)).collect());
        let [entry, puzzle, state] = self.mark_place();
        let payload = [entry, ("finished", finished), ("name", text(name)), puzzle, state, ("then", then)];
        let value = RecordValue { payload: json::object(payload), provenance: SAVE_ROW.to_owned() };
        RecordWrite { name: format!("{MARK_PREFIX}{name}"), value: Some(value) }
    }

    /// The customisations, the grips and the filter that stand now, by the digests under which the journal keeps them.
    fn settings(&self) -> Value {
        let setting = |name: &str| name.starts_with(OVERLAY_PREFIX) || name.starts_with(GRIP_PREFIX);
        let standing = self.records.iter().filter(|(name, _)| setting(name) || *name == filter::FILTER_APPLY_RECORD);
        let named = standing.filter_map(|(name, held)| Some((name.clone(), text(&held.value.as_ref()?.digest()))));
        Value::Object(named.collect())
    }

    /// A print of how the pieces of each orbit stand, by which this opening compares two states of one mode quickly.
    fn prints(&self) -> Option<Vec<u64>> {
        fn print(of: impl Hash) -> u64 {
            let mut print = DefaultHasher::new();
            of.hash(&mut print);
            print.finish()
        }
        let (members, homes) = (self.orbit_members().ok()?, self.home_slots().ok()?);
        let poses = self.jumbled.as_ref().map(|jumbled| jumbled.derived.state());
        let kinds: Option<Vec<u64>> = poses.map(|state| state.poses().iter().map(print).collect());
        let stands = |piece: usize| match (&kinds, poses) {
            (Some(kinds), Some(state)) => kinds[state.pose_ids()[piece] as usize],
            _ => print(homes.of(piece).iter().map(|&slot| self.current.labels()[slot as usize]).collect::<Vec<_>>()),
        };
        let of = |pieces: &Vec<i64>| print(pieces.iter().map(|&piece| stands(piece as usize)).collect::<Vec<_>>());
        Some(members.iter().map(of).collect())
    }

    /// `session.checkpoint.save {name, revision}`: one durable write that moves nothing.
    pub(super) fn save_mark(
        &mut self,
        caller: &Caller,
        invocation: &Invocation,
        request: &str,
        row: &Row,
    ) -> Result<(Option<u64>, Status), Error> {
        forms::check(row, argument_names(row, &invocation.args)?, &self.revision)?;
        let name = invocation.args.get("name").and_then(Value::as_str).filter(|name| nameable(name));
        let Some(name) = name else {
            let why = format!("A name has 1 to {NAME_LENGTH} characters on one line, with no space around it.");
            return none(code::ARGUMENT_FORM, why);
        };
        let (meta, write) = (Meta::of(caller, invocation, request), self.mark_here(name));
        if self.records.contains_key(&write.name) && !meta.confirm {
            let why = "A mark has this name. Saving under it again needs a confirmation. The older one stays.";
            return none(code::CONFIRMATION_REQUIRED, why);
        }
        self.commits_now(invocation)?;
        if self.jumbled.is_none() {
            if let Err(error) = self.store.keep_state(self.current.digest(), self.current.labels()) {
                return Ok((None, Status::Failed(error)));
            }
        }
        let result = self.version_before(&write.name);
        let writes = self.checked_writes(SAVE_ROW, &result, Cow::Owned(vec![write]))?;
        let (confirm, job) = (meta.confirm, self.next_job());
        let mut adoption = self.workspace_adoption(meta, job, writes, None);
        adoption.transaction.confirm = confirm;
        self.transact(adoption)
    }

    /// The steps before a commit: the token, the commit lane, the binding, the token's revisions and the head's digest.
    pub(super) fn commits_now(&mut self, invocation: &Invocation) -> Result<(), Error> {
        let token = self.authenticate(invocation)?;
        self.commit_lane()?;
        self.bound(&token, invocation)?;
        if token.revision != Some((self.revision.state, self.revision.protection)) {
            return none(code::REVISION_CHANGED, "the token's state or protection revision changed");
        }
        match self.state_digest() == self.nodes[&self.head].digest {
            true => Ok(()),
            false => none(code::STATE_HASH_MISMATCH, "the head hash differs from the head's recorded state"),
        }
    }

    /// `session.checkpoint.restore {checkpoint, confirm}`: the way to the mark as one commit.
    pub(super) fn return_to_mark(
        &mut self,
        caller: &Caller,
        invocation: &Invocation,
        request: &str,
    ) -> Result<(Option<u64>, Status), Error> {
        let Some(named) = invocation.args.get("checkpoint").and_then(reference) else {
            return none(code::ARGUMENT_FORM, "`checkpoint` names a version of a mark");
        };
        let mut marks = self.marks.kept.iter();
        let Some((&order, _)) = marks.find(|(_, mark)| (&*mark.record, mark.version) == named) else {
            return none(code::REVISION_GONE, "There is no such mark in this session.");
        };
        let meta = Meta::of(caller, invocation, request);
        if !meta.confirm {
            return none(code::CONFIRMATION_REQUIRED, "A return needs a confirmation.");
        }
        self.commits_now(invocation)?;
        let mark = &self.marks.kept[&order];
        let way = self.way_to(mark, self.prints().as_ref())?;
        let adoption = if self.jumbled.is_some() {
            let (word, rotations) = self.pinned_word(&way)?;
            self.plan_word(meta, word, rotations)?
        } else {
            let recipe = self.word_steps(&self.letters_of(&way)?)?;
            let derived = self.turned(&self.current, &recipe, &self.locks())?.free()?;
            self.commit_adoption(meta, recipe, derived.state, derived.word, None)
        };
        match adoption.transaction.post == mark.state {
            true => self.transact(adoption),
            false => none(code::STATE_HASH_MISMATCH, "the way does not end in the state of the mark"),
        }
    }

    /// The way from the head, whose prints are `now`, to `mark`, or why there is none now.
    fn way_to(&self, mark: &Mark, now: Option<&Vec<u64>>) -> Result<Way<'_>, Error> {
        if mark.solve != self.completion.solve {
            return none(code::REVISION_GONE, "This mark is from another solve.");
        }
        if mark.state == self.state_digest() {
            return none(code::NAMED_OBJECT_INVALID, "The puzzle stands as it did at this mark.");
        }
        let way = self.way(self.head, mark.entry);
        if !way.in_one_mode() {
            let why = "Jumble was turned on or off between here and this mark, and no return leads over that.";
            return none(code::REVISION_GONE, why);
        }
        if way.letters() > LONGEST {
            let why = format!("This mark is {} turns away. One return has at most 3,000,000.", way.letters());
            return none(c600_kernel::codes::PRIMITIVE_CEILING, why);
        }
        let judged = self.locked_on(mark, now);
        judged.unless_free(|| {
            let refused = if self.jumbled.is_some() { PIECE_WOULD_MOVE } else { code::ORBIT_WOULD_MOVE };
            let locked: Vec<String> = judged.orbits().iter().map(usize::to_string).collect();
            Error::new(refused, format!("The return would change locked orbits: {}.", locked.join(", ")))
        })?;
        Ok(way)
    }

    /// The closed locks that stand in the way to `mark` from a state with the prints `now`, by its two ends alone
    /// ([`Locks::between`]). The commit is judged turn by turn.
    pub(super) fn locked_on(&self, mark: &Mark, now: Option<&Vec<u64>>) -> Judged {
        if let Some(unjudged) = self.unjudged() {
            return unjudged;
        }
        let prints = now.zip(mark.prints.as_ref());
        self.locks().between(|orbit| prints.is_some_and(|(now, then)| now[orbit] == then[orbit]))
    }

    /// Step 10 for a save: remembers the mark and what stood at it.
    pub(super) fn follow_marks(&mut self, t: &Transaction) {
        let Some(write) = t.records.first().filter(|write| t.row == SAVE_ROW && is_mark(write)) else { return };
        let home = |facts: CompletionFacts| facts.orbits.iter().map(|row| row.home).collect();
        let mark = Mark {
            payload: write.value.as_ref().map_or(Value::Null, |value| value.payload.clone()),
            record: write.name.clone(),
            version: self.records[&write.name].version,
            entry: self.stands_on(),
            state: self.state_digest().to_owned(),
            solve: self.completion.solve,
            finished: self.finished_in(self.completion.solve).flatten().cloned(),
            home: self.completion().facts.map(home),
            prints: self.prints(),
        };
        self.marks.kept.insert(t.order, mark);
    }

    /// The actions that saved a mark, each version by itself: the older one of a name stays.
    pub(super) fn marks_saved(&self) -> impl Iterator<Item = &u64> {
        self.marks.kept.keys()
    }

    /// The newest mark of the present solve in the state `state`. Marks in one state are one place.
    fn marked(&self, state: &str) -> Option<u64> {
        let mut marks = self.marks.kept.iter().rev();
        marks.find(|(_, mark)| mark.state == state && mark.solve == self.completion.solve).map(|(order, _)| *order)
    }

    /// Remembers which mark the return `t` stands at.
    pub(super) fn follow_return(&mut self, t: &Transaction) {
        let made = t.row == RESTORE_ROW && matches!(t.kind, TransactionKind::Commit | TransactionKind::JumbleWord);
        let mark = self.marked(&t.post).filter(|_| made);
        self.marks.returns.extend(mark.map(|mark| (t.order, mark)));
    }

    /// Whether a stored commit may stand: one under the row of the return was confirmed and ends at a mark of the solve.
    /// The journal's form of a word with Jumble on has no confirmation.
    pub(crate) fn may_return(&self, t: &Transaction) -> bool {
        let confirmed = t.confirm || t.kind == TransactionKind::JumbleWord;
        t.row != RESTORE_ROW || (confirmed && self.marked(&t.post).is_some())
    }

    /// Whether a stored action under the row of the save, or one that writes a mark, is one that the solver's press made
    /// where the journal has it.
    pub(super) fn replay_mark(&self, stored: &Transaction) -> Result<(), String> {
        if stored.row != SAVE_ROW && !stored.record.iter().chain(&stored.records).any(is_mark) {
            return Ok(());
        }
        let here = |write: &RecordWrite| {
            let payload = write.value.as_ref().map(|value| &value.payload).filter(|_| is_mark(write));
            payload.is_some_and(|payload| self.mark_place().iter().all(|(field, now)| payload.get(field) == Some(now)))
                && (stored.confirm || !self.records.contains_key(&write.name))
                && stored.result.as_ref() == Some(&self.version_before(&write.name))
        };
        let made = stored.row == SAVE_ROW
            && stored.kind == TransactionKind::Workspace
            && matches!(stored.caller, Caller::Shell)
            && matches!(&*stored.records, [write] if here(write));
        made.then_some(()).ok_or_else(|| format!("a mark by `{}` that no press of the solver makes", stored.row))
    }

    /// The state of the node `node` as it lies beside the journal, when a mark is on it.
    pub(super) fn kept_state(&self, node: u64) -> Option<Snapshot> {
        let mark = self.marks.kept.values().find(|mark| mark.entry == node)?;
        let state = self.kernel.state_from_labels(self.store.kept_state(&mark.state)?)?;
        (state.digest() == self.nodes[&node].digest).then_some(state)
    }

    /// Up to `limit` marks, the newest first, from the last one before the action `after`; `next` is the `after` of the
    /// rest. Each has the fields of its record. `return` says how many `turns` lead there and which orbits have more
    /// pieces home there (`better`) or fewer (`worse`), or why there is none now (`unavailable`). It loads no state.
    pub fn checkpoints(&self, after: Option<u64>, limit: usize) -> Result<Value, Error> {
        let (gate, now) = (self.availability(RESTORE_ROW), self.completion().facts);
        let prints = (!self.locks().is_empty()).then(|| self.prints()).flatten();
        let row = |(order, mark): (&u64, &Mark)| {
            let orbits = |better: bool| {
                let rows = now.iter().zip(&mark.home).flat_map(|(now, then)| now.orbits.iter().zip(then).skip(1));
                let changed = rows.filter(|(now, then)| if better { **then > now.home } else { **then < now.home });
                Value::Array(changed.map(|(now, _)| number(now.orbit as u64)).collect())
            };
            let way = gate.clone().and_then(|()| self.way_to(mark, prints.as_ref())).map_or_else(
                |error| json::object([("unavailable", text(&error.detail))]),
                |way| {
                    let turns = number(way.letters() as u64);
                    json::object([("better", orbits(true)), ("turns", turns), ("worse", orbits(false))])
                },
            );
            let own = [
                ("checkpoint", json::object([("record", text(&mark.record)), ("version", number(mark.version))])),
                ("current", Value::Bool(self.records[&mark.record].version == mark.version)),
                ("return", way),
                ("saved", number(*order)),
                ("utc", or_null(self.ledger.notes.get(order).map(|note| text(&note.utc)))),
            ];
            let mut row = mark.payload.as_object().cloned().unwrap_or_default();
            row.extend(own.map(|(name, value)| (name.to_owned(), value)));
            Value::Object(row)
        };
        let marks = || self.marks.kept.range(..after.unwrap_or(u64::MAX)).rev();
        let last = marks().take(limit).last().filter(|_| marks().nth(limit).is_some());
        let next = or_null(last.map(|(order, _)| number(*order)));
        Ok(json::object([("marks", Value::Array(marks().take(limit).map(row).collect())), ("next", next)]))
    }
}
