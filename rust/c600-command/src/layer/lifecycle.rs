//! Solver actions at a session boundary. The host owns folders and their locks. A switch
//! is authorized on the source, then journalled only on the staged destination.
use super::scramble::menu_rotation_json;
use super::*;
use c600_jumble::q5::Mat4;
use std::collections::hash_map::{Entry, HashMap};

/// An opening's range holds 2^32 job IDs.
const RANGE_BITS: u32 = 32;

/// What the rotation records of one way back may take: a journal frame (16 MiB), with room for the rest of the entry.
const WAY_BYTES: usize = (1 << 24) - (1 << 16);

#[cfg(test)]
static WAY_CALLS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

fn no_job_range() -> Error {
    Error::new(code::ARGUMENT_FORM, "no job ID range remains for this opening")
}

pub(super) fn commit_row(row: &str) -> bool {
    matches!(row, "session.new" | "session.practice" | "session.reset")
}

/// The solver's own turns to the present state ([`CommandLayer::way_here`]).
#[derive(Debug)]
pub struct WayHere {
    /// The state from which they turn.
    pub start: Snapshot,
    pub letters: Vec<i64>,
}

type WriteOpening<S> = Box<dyn FnOnce(&mut S, &[Transaction]) -> Fate + Send>;

pub(super) struct OpeningUndo<S> {
    pub target: u64,
    write: WriteOpening<S>,
}

impl<S: Store> CommandLayer<S> {
    /// Arm one input at the host's verified opening boundary. Only a real,
    /// token-checked undo or rollback can reach the writer. The host disarms
    /// after dispatch, including when the key was consumed by an editor.
    pub fn arm_opening_undo(
        &mut self,
        target: u64,
        write: impl FnOnce(&mut S, &[Transaction]) -> Fate + Send + 'static,
    ) {
        self.opening_undo = Some(OpeningUndo { target, write: Box::new(write) });
    }

    pub fn disarm_opening_undo(&mut self) {
        self.opening_undo = None;
    }

    /// One rollback gesture, including the workspace start. Plan against
    /// successive heads without publishing any revision or cancelling jobs.
    /// Keep only the journal transactions, not a full puzzle per step.
    pub(super) fn undo_opening(
        &mut self,
        caller: &Caller,
        invocation: &Invocation,
    ) -> Result<(Option<u64>, Status), Error> {
        let gate = self.opening_undo.take().expect("armed opening");
        let gesture = invocation.command.clone();
        let of = self.undo.len() as u64;
        if !matches!(caller, Caller::Shell)
            || !matches!(gate.target, 1 | 2)
            || self.undo.first() != Some(&1)
            || !matches!(self.changes.get(&1), Some(Change::Record { name, .. }) if name == START_RECORD)
            || (gate.target == 2
                && (self.undo.get(1) != Some(&2) || !matches!(self.changes.get(&2), Some(Change::Crossing { .. }))))
            || (invocation.row == "session.undo" && of != gate.target)
        {
            return refused(code::UNDO_SUPERSEDED, "the session opening changed");
        }
        let scope = caller.scope();
        if self.gestures.contains_key(&(scope.clone(), gesture.clone())) {
            return refused(code::COMMAND_ID_REUSED, "the gesture ID names an earlier gesture's steps");
        }
        let single = of == 1 && invocation.row == "session.undo";
        let steps = if single {
            vec![invocation.clone()]
        } else {
            (1..=of).map(|i| Self::rollback_invocation(invocation, i, of)).collect::<Vec<_>>()
        };
        let metas = steps.iter().map(|step| {
            let key = (scope.clone(), step.command.clone());
            if self.receipts.contains_key(&key) || self.lost.contains_key(&key) {
                return Err(Error::new(code::COMMAND_ID_REUSED, "a step of the gesture would reuse a command ID"));
            }
            Ok(Meta::of(caller, step, &self.request(caller, step, &[])))
        });
        let metas = metas.collect::<Result<Vec<_>, Error>>()?;
        let transactions = self.rehearse(metas, Direction::Undo)?;
        let prior = self.recovery.replace(Error::new(code::COMMIT_FATE, "the opening undo needs recovery"));
        let status = match (gate.write)(&mut self.store, &transactions) {
            Fate::Durable => {
                for t in &transactions {
                    self.replay(t)?;
                    self.ledger.noting = self.note(
                        t.order,
                        t.target.and_then(|target| self.origin_at(target)),
                        t.target.and_then(|target| self.import_at(target)),
                    );
                    self.write_note();
                }
                transactions.last().expect("opening action").receipt().status
            }
            Fate::RolledBack(error) => Status::Failed(error),
            Fate::Unknown => {
                self.generation += 1;
                return Ok((None, Status::UnknownOutcome));
            }
        };
        self.recovery = prior;
        if single {
            return Ok((None, status));
        }
        let landed = if matches!(status, Status::Committed(_)) { of } else { 0 };
        self.rollback = Some(Rollback {
            gesture,
            target: 0,
            direction: Direction::Undo,
            of,
            landed,
            stop: (landed == 0).then(|| status.clone()),
        });
        self.generation += 1;
        Ok((None, status))
    }

    /// Plans steps of the move history one after the other, each from where the one before it ends, or says what refuses
    /// one. All stands afterwards as it did: no revision is published and no job cancelled.
    pub(super) fn rehearse(&mut self, steps: Vec<Meta>, direction: Direction) -> Result<Vec<Transaction>, Error> {
        let before = (
            self.order,
            self.revision.clone(),
            self.head,
            self.current.clone(),
            self.jumbled.clone(),
            self.protected.clone(),
            self.policy,
            (self.undo.clone(), self.redo.clone()),
        );
        let step = |meta| {
            let plan = self.plan_step(meta, History::Moves, direction, &self.locks())?;
            match direction {
                Direction::Undo => self.undo.pop(),
                Direction::Redo => self.redo.pop(),
            };
            self.order = plan.transaction.order;
            self.head = plan.head;
            self.revision = plan.transaction.revision.clone();
            if let Some(state) = plan.state {
                self.current = state;
            }
            if let Some(protected) = plan.protected {
                self.protected = protected;
            }
            if let Some(policy) = plan.transaction.policy {
                self.policy = policy;
            }
            match plan.side {
                Side::Stay => {}
                Side::On(poses) => self.jumbled = Some(poses),
                Side::Off => self.jumbled = None,
            }
            Ok(plan.transaction)
        };
        let planned = steps.into_iter().map(step).collect();
        let stacks;
        (self.order, self.revision, self.head, self.current, self.jumbled, self.protected, self.policy, stacks) =
            before;
        (self.undo, self.redo) = stacks;
        planned
    }

    /// The host persists its editor inventory independently. An installed
    /// document service still owns exit, including any refusal to save.
    pub fn enable_journal_exit(&mut self) {
        self.journal_exit = true;
    }

    pub(super) fn journal_only_exit(&self, row: &Row) -> bool {
        self.journal_exit && self.document_gates(row).is_err_and(|e| e.code == code::ROW_NOT_BUILT)
    }

    pub(super) fn lifecycle_gate(&self, row: &Row) -> Result<(), Error> {
        if let Some(error) = &self.recovery {
            return Err(error.clone());
        }
        if row.id != "app.exit" && self.profile != Profile::Solving {
            return Err(Error::new(code::NOT_GRANTED, "a solve requires the solving profile"));
        }
        if self.state_digest() != self.revision.digest || self.nodes[&self.head].digest != self.revision.digest {
            return Err(Error::new(code::STATE_HASH_MISMATCH, "the session head does not match its revision"));
        }
        match row.lane {
            Lane::Commit => self.commit_lane(),
            Lane::Exclusive => self.exclusive_free(),
            Lane::None | Lane::Program | Lane::View | Lane::LatestWins => Ok(()),
        }
    }

    /// Gives this opening a range of job IDs of its own, once. The host reports a program job, and a `FilterRef` names
    /// one, by number alone, so a late result, a preview's ID or a filter's reference must never bind to a job of a
    /// replacement solve. The range is above every replayed job ID and disjoint from every other opening's in this
    /// process, without a change to the record format or the headless adapter.
    fn reserve_opening_range(&mut self) -> Result<u64, Error> {
        use std::sync::atomic::{AtomicU64, Ordering};
        static NEXT: AtomicU64 = AtomicU64::new(1);
        if let Some(range) = self.opening_range {
            return Ok(range);
        }
        NEXT.fetch_max(1 + (self.jobs_issued >> RANGE_BITS), Ordering::Relaxed);
        let range = NEXT.fetch_add(1, Ordering::Relaxed);
        // A job ID is a signed JSON integer in the journal and in every reference.
        if range > i64::MAX.unsigned_abs() >> RANGE_BITS {
            return Err(no_job_range());
        }
        self.jobs_issued = range << RANGE_BITS;
        self.opening_range = Some(range);
        Ok(range)
    }

    /// The next job ID of this opening's own range, for a job that a reference will name.
    pub(super) fn next_opening_job(&mut self) -> Result<u64, Error> {
        let range = self.reserve_opening_range()?;
        if (self.jobs_issued + 1) >> RANGE_BITS != range {
            return Err(no_job_range());
        }
        Ok(self.next_job())
    }

    pub(super) fn lifecycle_row(
        &mut self,
        caller: &Caller,
        invocation: &Invocation,
        request: &str,
        row: &Row,
    ) -> Result<(Option<u64>, Status), Error> {
        self.lifecycle_gate(row)?;
        // The host reads the puzzle of a new solve, makes the solve with it, and hands the row on without it. A layer
        // holds one puzzle already, so a caller that names one here is told, and gets no other puzzle in silence.
        if row.id == "session.new" && invocation.args.get("puzzle").is_some() {
            return refused(code::ARGUMENT_FORM, "the host makes a new solve with its puzzle");
        }
        let text = |key| invocation.args.get(key).and_then(Value::as_str).filter(|s| !s.is_empty());
        let Some(session) = text("session") else {
            return refused(code::ARGUMENT_FORM, "a session reference is required");
        };
        let here = session == self.revision.session;
        if !here && matches!(row.id.as_str(), "session.reset" | "session.resume") {
            return refused(code::REVISION_CHANGED, "another session is open");
        }
        if row.id == "session.resume" {
            self.reserve_opening_range()?;
            self.settle_practice_start();
            return Ok((None, Status::Accepted));
        }
        if row.id == "session.practice" && text("fixture").is_none() {
            return refused(code::ARGUMENT_FORM, "a practice fixture is required");
        }
        let binding = self.authenticate(invocation)?;
        self.bound(&binding, invocation)?;
        if binding.revision != Some((self.revision.state, self.revision.protection)) {
            return refused(code::REVISION_CHANGED, "the session or protection has changed");
        }
        let meta = Meta::of(caller, invocation, request);
        if !meta.confirm {
            return refused(code::CONFIRMATION_REQUIRED, "confirm the session action");
        }
        if !here {
            // Including the return from practice. Never put a step on the source's stacks.
            return Ok((None, Status::Accepted));
        }
        if row.id == "session.reset" && self.timer_open() {
            if let Some(prepared) = self.prepare_jumble_reset(&meta)? {
                self.pause_timer()?;
                let plan = self.finish_jumble_reset(meta, prepared)?;
                return self.transact(plan);
            }
            self.may_reset(meta.confirm)?;
            self.pause_timer()?;
        }
        let plan = self.plan_lifecycle(meta)?;
        self.transact(plan)
    }

    /// The opening action is an undoable workspace record. Reset uses the
    /// inverse of the active branch, under the live policy, with the usual undo/redo.
    pub(super) fn plan_lifecycle(&self, meta: Meta) -> Result<Adoption, Error> {
        let reset = meta.row == "session.reset";
        if !matches!(meta.caller, Caller::Shell)
            || self.profile != Profile::Solving
            || (!reset && (self.order != 0 || !self.locked_orbits().is_empty()))
        {
            return Err(Error::new(code::NOT_GRANTED, "invalid session start or caller"));
        }
        if reset && self.jumbled.is_some() {
            let twists = self.twists.as_ref().ok_or_else(|| Error::new(code::ROW_NOT_BUILT, "no pinned menu"))?;
            let solved_poses = jumble::replay_poses(twists, &[])?.1;
            if self.state_digest() != solved_poses {
                // The frozen record format (`Transaction::from_json` in `store.rs`) requires
                // `confirm == false` on `TransactionKind::JumbleWord` (`jumble_word` transactions
                // reject `confirm: true`), so replay cannot read a confirmation bit from a non-solved
                // Jumble reset record. Live admission verified the bound token and `confirm: true`;
                // replay re-derives every inverse step under the pinned menu and active protection.
                return self.reset_poses(meta, &solved_poses);
            }
            // At solved poses, mirror the standard puzzle by checking `confirm` and writing the
            // `"session/start"` record (which preserves `confirm` on replay).
        }
        if !meta.confirm {
            return Err(Error::new(code::CONFIRMATION_REQUIRED, "unconfirmed session change"));
        }
        if !reset || self.jumbled.is_some() || self.current.digest() == self.kernel.solved().digest() {
            // A practice copy starts where its solve did ([`WayHere`]), and an imported solve did not start solved.
            let copy = meta.row == "session.practice";
            if !copy && self.jumbled.is_none() && self.current.digest() != self.kernel.solved().digest() {
                return Err(Error::new(code::STATE_HASH_MISMATCH, "a solve must start at solved"));
            }
            let value = RecordValue {
                payload: json::object([
                    ("session", Value::String(self.revision.session.clone())),
                    ("action", Value::String(meta.row.clone())),
                ]),
                provenance: "session".into(),
            };
            return Ok(self.plan_record(meta, START_RECORD.into(), value));
        }
        let recipe = self.reset_recipe()?;
        let end = self.turned(&self.current, &recipe, &self.locks())?.free()?;
        if end.state.digest() != self.kernel.solved().digest() {
            return Err(Error::new(code::STATE_HASH_MISMATCH, "no retained witness back to solved"));
        }
        Ok(self.commit_adoption(meta, recipe, end.state, end.word, None))
    }

    /// The way to this head, letter for letter as the solver turned it, from the most recent solved one, or from the
    /// session's start when that was not solved and nothing since was: what a practice copy of the present state is made
    /// with (K2 gap 13; draft). It is refused where `session.practice` is, with Jumble on, and when it is longer than one
    /// recipe.
    pub fn way_here(&self) -> Result<WayHere, Error> {
        self.availability("session.practice")?;
        if self.jumbled.is_some() {
            let detail = "a practice copy of the present state needs Jumble off";
            return Err(Error::new(code::RETAINED_TOOL_NEEDS_JUMBLE_OFF, detail));
        }
        let (from, mut letters) = self.way_back("a practice copy of more than 3,000,000 turns")?;
        letters.reverse();
        letters.iter_mut().for_each(|letter| *letter = -*letter);
        let start = if from == 0 { self.start.clone() } else { self.kernel.solved() };
        Ok(WayHere { start, letters })
    }

    /// Practice ends where it began: in a practice copy the actions that made it, which the host sent as `start/1` and on,
    /// leave the undo and redo stacks for good, and the history lists them as not undoable. That is done at the opening,
    /// behind the replay, so a journal in which an earlier build undid some of them still opens.
    fn settle_practice_start(&mut self) {
        let start = self.practice_start();
        for (history, stacks) in [
            (History::Moves, [&mut self.undo, &mut self.redo]),
            (History::Desk, [&mut self.desk_undo, &mut self.desk_redo]),
        ] {
            for stack in stacks {
                for order in stack.iter().filter(|order| start.contains(order)) {
                    self.ledger.end(history, *order, "not_undoable", 1);
                    self.writers.remove(order);
                }
                stack.retain(|order| !start.contains(order));
            }
        }
    }

    /// The actions that made a practice copy; none in another session.
    pub(super) fn practice_start(&self) -> BTreeSet<u64> {
        if !self.is_practice() {
            return BTreeSet::new();
        }
        let shell = Caller::Shell.scope();
        let took = self.rec.took.iter();
        took.filter(|((scope, id), _)| *scope == shell && id.starts_with("start/")).map(|(_, order)| *order).collect()
    }

    /// Whether the session's first action made it a practice copy.
    pub(super) fn is_practice(&self) -> bool {
        matches!(self.changes.get(&1), Some(Change::Record { name, after: Some(value), .. }) if name == START_RECORD
            && value.payload.get("action").and_then(Value::as_str) == Some("session.practice"))
    }

    /// What an undo that has nothing to take back is answered: in a practice copy, that it is where practice began.
    pub fn nothing_to_undo(&self) -> Error {
        let detail = if self.is_practice() { "the practice starts here" } else { "no eligible target" };
        Error::new(code::UNDO_SUPERSEDED, detail)
    }

    // A solve often has more than the kernel's 256 recipe steps, so its way back is packed into word steps.
    fn reset_recipe(&self) -> Result<Recipe, Error> {
        self.word_steps(&self.way_back("reset")?.1)
    }

    /// `letters` as one recipe of word steps.
    pub(super) fn word_steps(&self, letters: &[i64]) -> Result<Recipe, Error> {
        word_steps(&self.kernel, letters)
    }

    /// The literal inverse of the way to the head, from the head back to the most recent witnessed solved head or the
    /// session's start, and the node where it ends. `what` is refused when that is longer than one recipe.
    fn way_back(&self, what: &str) -> Result<(u64, Vec<i64>), Error> {
        let solved = self.kernel.solved();
        let poses = self.twists.as_ref().map(|t| jumble::replay_poses(t, &[]).map(|(_, digest)| digest)).transpose()?;
        let mut moves = Vec::new();
        let mut key = self.head;
        while key != 0 {
            let node = &self.nodes[&key];
            if node.digest == solved.digest() || poses.as_ref() == Some(&node.digest) {
                break;
            }
            if let Some(recipe) = &node.recipe {
                moves.extend(self.kernel.letters(recipe)?.into_iter().rev().map(|m| -i64::from(m)));
            }
            for twist in node.twists.iter().rev() {
                let word = twist
                    .kidx
                    .and_then(|k| self.twists.as_ref()?.context.kplus.a4_word(twist.grip, k))
                    .ok_or_else(|| Error::new(code::STATE_HASH_MISMATCH, "the exit has no retained reset witness"))?;
                moves.extend(word.into_iter().rev().map(|m| -m));
            }
            if moves.len() > 3_000_000 {
                let detail = format!("{what} exceeds the single-recipe limit");
                return Err(Error::new(c600_kernel::codes::PRIMITIVE_CEILING, detail));
            }
            key = node.parent;
        }
        Ok((key, moves))
    }

    /// Whether a reset may take place now, and why not: a locked orbit stands in its way, it is not confirmed, or no entry
    /// holds its way. Asked before anything is done for it, so that a refused one leaves the solve its time. With Jumble
    /// on only a lock can refuse the turns themselves, so without one they are not derived twice.
    pub fn may_reset(&self, confirm: bool) -> Result<(), Error> {
        let solving = confirm && self.profile == Profile::Solving;
        if solving && self.jumbled.is_some() && self.locks().is_empty() {
            return self.way_to_solved_poses().map(drop);
        }
        let (caller, command, row, request) = (Caller::Shell, String::new(), "session.reset".to_owned(), String::new());
        self.plan_lifecycle(Meta { caller, command, row, request, confirm, stored: None }).map(drop)
    }

    fn prepare_jumble_reset(
        &self,
        meta: &Meta,
    ) -> Result<Option<(String, Vec<Twist>, Vec<Value>, Option<Jumbled>)>, Error> {
        if !matches!(meta.caller, Caller::Shell) || self.profile != Profile::Solving || self.jumbled.is_none() {
            return Ok(None);
        }
        let twists = self.twists.as_ref().ok_or_else(|| Error::new(code::ROW_NOT_BUILT, "no pinned menu"))?;
        let solved_poses = jumble::replay_poses(twists, &[])?.1;
        if self.state_digest() == solved_poses {
            return Ok(None);
        }
        let (word, rotations, derived) = self.derive_reset_poses()?;
        Ok(Some((solved_poses, word, rotations, derived)))
    }

    fn finish_jumble_reset(
        &self,
        meta: Meta,
        (solved_poses, word, rotations, derived): (String, Vec<Twist>, Vec<Value>, Option<Jumbled>),
    ) -> Result<Adoption, Error> {
        let plan = self.plan_poses(meta, word, None, rotations, derived)?;
        if plan.transaction.post != solved_poses {
            return Err(Error::new(code::STATE_HASH_MISMATCH, "the inverse did not reach solved poses"));
        }
        Ok(plan)
    }

    fn derive_reset_poses(&self) -> Result<(Vec<Twist>, Vec<Value>, Option<Jumbled>), Error> {
        let (word, rotations) = self.way_to_solved_poses()?;
        if word.is_empty() {
            return Err(Error::new(code::STATE_HASH_MISMATCH, "no retained witness back to solved poses"));
        }
        // The engine is fast on the lattice only at the head of a word, and the way back from a scramble has its lattice
        // turns behind the others: they are a word of their own. Under a lock the way is judged whole.
        let off = word.iter().rposition(|turn| turn.kidx.is_none()).map_or(0, |last| last + 1);
        let parts = if self.locks().is_empty() { word.split_at(off) } else { (&word[..], &word[..0]) };
        let mut derived = None;
        for part in [parts.0, parts.1].into_iter().filter(|part| !part.is_empty()) {
            derived = Some(self.pose_word_after(derived.as_ref().or(self.jumbled.as_ref()), part)?);
        }
        Ok((word, rotations, derived))
    }

    fn reset_poses(&self, meta: Meta, solved_poses: &str) -> Result<Adoption, Error> {
        let (word, rotations, derived) = self.derive_reset_poses()?;
        self.finish_jumble_reset(meta, (solved_poses.to_owned(), word, rotations, derived))
    }

    /// Walk back only to the most recent solved head (pose or label), inverting each step in reverse
    /// order so repeated resets stay linear rather than growing exponentially.
    fn way_to_solved_poses(&self) -> Result<(Vec<Twist>, Vec<Value>), Error> {
        #[cfg(test)]
        WAY_CALLS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let twists = self.twists.as_ref().ok_or_else(|| Error::new(code::ROW_NOT_BUILT, "no pinned menu"))?;
        let (solved_poses, solved) = (jumble::replay_poses(twists, &[])?.1, self.kernel.solved());
        let solved_labels = solved.digest();
        let mut letters = Vec::new();
        let mut key = self.head;
        while key != 0 {
            let node = &self.nodes[&key];
            if node.digest == solved_poses || node.digest == solved_labels {
                break;
            }
            letters.extend(node.twists.iter().rev().cloned());
            if let Some(recipe) = &node.recipe {
                for letter in self.kernel.letters(recipe)?.into_iter().rev() {
                    let primitive = levels::primitive(&twists.context, i64::from(letter))
                        .map_err(|e| Error::new(code::STATE_HASH_MISMATCH, format!("the jumbling engine: {e}")))?;
                    letters.push(primitive);
                }
            }
            key = node.parent;
        }
        let way = self.pinned(letters.iter().map(|letter| (letter.grip, transpose(&letter.matrix))))?;
        if way.1.iter().map(|turn| turn.canonical().len() + 1).sum::<usize>() > WAY_BYTES {
            let detail = "reset exceeds the single-recipe limit; start a new solve instead";
            return Err(Error::new(c600_kernel::codes::PRIMITIVE_CEILING, detail));
        }
        Ok(way)
    }

    /// The items of the pinned menu that turn each cap by its matrix, as exact twists with their rotation records.
    pub(super) fn pinned(&self, turns: impl Iterator<Item = (usize, Mat4)>) -> Result<(Vec<Twist>, Vec<Value>), Error> {
        let twists = self.twists.as_ref().ok_or_else(|| Error::new(code::ROW_NOT_BUILT, "no pinned menu"))?;
        let (ctx, menu) = (&*twists.context, &*twists.menu);
        let (mut word, mut rotations) = (Vec::new(), Vec::new());
        // A long way takes the same items of the same caps again and again.
        let mut known: HashMap<(usize, usize), (Twist, Value)> = HashMap::new();
        for (grip, matrix) in turns {
            let item = menu
                .index_of_matrix(ctx, grip, &matrix)
                .ok_or_else(|| Error::new(code::STATE_HASH_MISMATCH, "the menu has no exact inverse"))?;
            let (twist, rotation) = match known.entry((grip, item)) {
                Entry::Occupied(at) => at.into_mut(),
                Entry::Vacant(at) => {
                    let twist = menu.item_at(ctx, grip, item);
                    let twist = twist.map_err(|e| Error::new(code::STATE_HASH_MISMATCH, e.to_string()))?;
                    let rotation = menu_rotation_json(menu, grip, item, &twist);
                    at.insert((twist, rotation))
                }
            };
            word.push(twist.clone());
            rotations.push(rotation.clone());
        }
        Ok((word, rotations))
    }
}

#[cfg(test)]
mod reset_tests {
    use std::path::Path;
    use std::sync::atomic::Ordering;
    use std::sync::Arc;

    use c600_jumble::twist::{Menu, Twist};
    use c600_jumble::Context;
    use c600_kernel::json::{self, Value};
    use c600_kernel::request::{self as wire, Binding as Press, MenuPin, Operation};
    use c600_kernel::{Kernel, ProtectedSet};

    use super::WAY_CALLS;
    use crate::jumble::{JUMBLE_ON_ROW, JUMBLE_TWIST_ROW};
    use crate::receipt::Status;
    use crate::store::MemoryStore;
    use crate::table::Table;
    use crate::token::Secret;
    use crate::{CommandLayer, HeadlessFrames, Shell};

    const SET: &str = "fddc8532b9184bd1b413c1032b5a7a305dd9fd1f10385d87ba6ec4fd06eb958c";
    const ORDER: &str = "5a0429d2946fbf58b495d8f300e24a3fa164b1d9518ce4a5c3f4ef0a40625c3c";

    fn jumbled_layer() -> (CommandLayer<MemoryStore>, Shell, Arc<Context>, Menu, Vec<Value>) {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let kernel = Arc::new(Kernel::load(&root.join("assets")).expect("kernel loads"));
        let ctx = Arc::new(Context::load(&root.join("assets")).expect("exact loads"));
        let fixture =
            json::parse(&std::fs::read(root.join("research/jumbling/fixtures/wj-I_a.json")).unwrap()).unwrap();
        let menu = Menu::from_record(&ctx, fixture.get("menu").unwrap()).unwrap();
        let menu2 = Menu::from_record(&ctx, fixture.get("menu").unwrap()).unwrap();
        let records = fixture.get("journal").unwrap().get("records").unwrap().as_array().unwrap().to_vec();
        let mut layer = CommandLayer::new(
            kernel.clone(),
            Table::h08().with_drafts(),
            Secret::fixed([7u8; 32]),
            MemoryStore::default(),
            "reset-test",
            kernel.solved(),
            ProtectedSet::none(),
        );
        layer.pin_menu(ctx.clone(), menu).unwrap();
        let shell = Shell::new(Secret::fixed([7u8; 32]), "shell");
        (layer, shell, ctx, menu2, records)
    }

    /// Must never happen: a Jumbling reset with a locked orbit (and an open timer) computes the way back more than once.
    #[test]
    fn jumbling_reset_with_locked_orbit_and_open_timer_computes_way_once() {
        let (mut layer, mut shell, ctx, menu, records) = jumbled_layer();
        let rev = layer.revision().to_json();
        let entered = shell.invoke(&mut layer, JUMBLE_ON_ROW, json::object([("revision", rev)])).unwrap();
        assert!(matches!(entered.status, Status::Committed(_)), "{:?}", entered.status);

        // Apply a 4-twist commutator [t0, t1, t0^-1, t1^-1] on two distinct caps so most orbits return home
        // while the puzzle stays unsolved, allowing a locked orbit whose pieces are already home.
        let t0 = Twist::from_record(&ctx, &records[0]).unwrap();
        let t1 = records.iter().map(|r| Twist::from_record(&ctx, r).unwrap()).find(|t| t.grip != t0.grip).unwrap();
        let inv = |t: &Twist| Twist::new(&ctx, t.grip, c600_jumble::q5::transpose(&t.matrix)).unwrap();
        let seq = [t0.clone(), t1.clone(), inv(&t0), inv(&t1)];
        for twist in &seq {
            let items = menu.for_cap(&ctx, twist.grip).unwrap();
            let index = items.iter().position(|item| item.matrix == twist.matrix).unwrap();
            let press = Press {
                request: wire::menu_request(SET, ORDER, index as u64),
                cap: twist.grip as u32,
                operation: Operation::MenuDirect,
                menu: Some(MenuPin { set: SET.to_owned(), order: ORDER.to_owned() }),
            };
            let Value::Object(mut letter) = press.to_json() else { panic!() };
            let cap = letter.remove("cap").unwrap();
            let rev = layer.revision().to_json();
            let moved = shell
                .invoke(
                    &mut layer,
                    JUMBLE_TWIST_ROW,
                    json::object([("cap", cap), ("letter", Value::Object(letter)), ("revision", rev)]),
                )
                .unwrap();
            assert!(matches!(moved.status, Status::Committed(_)), "{:?}", moved.status);
        }

        // Lock an orbit that this commutator left at home so reset is allowed under the lock.
        let mut locked = false;
        for orbit in 0..35i64 {
            let r = shell
                .invoke(
                    &mut layer,
                    "protection.orbit.set",
                    json::object([("orbits", Value::Array(vec![Value::Int(orbit)])), ("confirm", Value::Bool(true))]),
                )
                .unwrap();
            assert!(
                matches!(r.status, Status::Committed(_) | Status::Completed(_)),
                "protection.orbit.set orbit={orbit}: {:?}",
                r.status
            );
            if layer.may_reset(true).is_ok() {
                locked = true;
                break;
            }
        }
        assert!(locked, "expected at least one unaffected orbit to lock");

        let started = shell.invoke(&mut layer, "session.timer.start", json::object([])).unwrap();
        assert!(matches!(started.status, Status::Completed(_)), "{:?}", started.status);
        assert!(layer.timer_open());

        let session = layer.revision().session.clone();
        WAY_CALLS.store(0, Ordering::SeqCst);
        let reset = shell
            .invoke(
                &mut layer,
                "session.reset",
                json::object([("session", Value::String(session)), ("confirm", Value::Bool(true))]),
            )
            .unwrap();
        assert!(matches!(reset.status, Status::Committed(_)), "{:?}", reset.status);
        let calls = WAY_CALLS.load(Ordering::SeqCst);
        assert_eq!(calls, 1, "expected 1 way-back calculation on locked-orbit Jumbling reset, got {calls}");
    }

    /// Must never happen: refusing a Jumbling reset over the single-recipe limit gives no actionable alternative.
    #[test]
    fn jumbling_reset_over_limit_tells_solver_to_start_a_new_solve() {
        let (mut layer, mut shell, _, _, _) = jumbled_layer();
        // Commit 30,000 retained turns so the inverse rotation records exceed WAY_BYTES (~16 MiB).
        let moves: Vec<Value> = (0..30_000i64).map(|i| Value::Int((i * 7) % 1_200 + 1)).collect();
        let draft = json::object([(
            "recipe",
            Value::Array(vec![json::object([("kind", Value::String("word".into())), ("moves", Value::Array(moves))])]),
        )]);
        let preview = shell.invoke(&mut layer, "operation.preview", json::object([("draft", draft)])).unwrap();
        let Status::Running(id) = preview.status else { panic!("preview: {:?}", preview.status) };
        layer.run_jobs();
        let mut frames = HeadlessFrames::default();
        frames.present(&mut shell, &mut layer, id).unwrap();
        let commit =
            shell.invoke(&mut layer, "operation.execute", json::object([("preview", Value::Int(id as i64))])).unwrap();
        assert!(matches!(commit.status, Status::Committed(_)), "{:?}", commit.status);

        let rev = layer.revision().to_json();
        let entered = shell.invoke(&mut layer, JUMBLE_ON_ROW, json::object([("revision", rev)])).unwrap();
        assert!(matches!(entered.status, Status::Committed(_)), "{:?}", entered.status);

        let err = layer.may_reset(true).expect_err("30,000 turns must exceed WAY_BYTES");
        assert_eq!(err.code, c600_kernel::codes::PRIMITIVE_CEILING);
        assert!(
            err.detail.contains("start a new solve"),
            "refusal wording must tell the person what to do instead: {}",
            err.detail
        );
    }
}
