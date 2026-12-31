//! The branches of a solve (ADR-D01.15 and .16, revision 7; P3-H; draft). [`crate::tree`] says what the lines, the steps
//! and the ways are; here are the rows, the state in which a way ends, and what the closed locks say of it.
//!
//! - [`SELECT`] and [`OPEN`] move the head to the node of a step, as one action of the kind [`TransactionKind::Branch`]
//!   that names the step. It makes no node and no turn, and an undo leads back to the node before it. An older journal has
//!   no such action, so a replay judges each of them as the press did, under the locks that were closed then.
//! - A way goes over any number of crossings. Each part between two of them is judged in its own puzzle.
//! - The state of a step is made anew from what the tree of the moves keeps, and never from the poses that the solver
//!   comes from: so the same step always gives the same value, also of the claim on which an exit's record rests.
//! - No recording keeps a move to a line: an action number means nothing in another solve.

use super::effort::Effort;
use super::history::natural;
use super::kept::{Branch, Kept};
use super::locks::{Closed, Touch};
use super::marks::{nameable, none};
use super::*;
use crate::tree::{self, Act, SolveTree};

/// H-08's row that goes to the state after an action and begins a line there.
pub const OPEN: &str = "session.branch.open";
/// H-08's row that goes to a line that is there: `head` is the action to stand after.
pub const SELECT: &str = "session.branch.select";
/// H-08's row that gives a line a name.
pub const NAME: &str = "session.branch.name";
/// H-08's row that marks a line as the one that the solver keeps.
pub const TAKE: &str = "session.branch.take";
/// H-08's row that hides a line, or shows it again.
pub const DROP: &str = "session.branch.drop";
/// The prefix of the records that keep a line's name and whether it is hidden: `branch/<line>`. A line has the number of
/// the action that opened it, which never changes: the first commit that leaves the older line, or for the first line of a
/// solve the action that began the solve, 0 for the first solve of a session ([`super::kept::Branch`]).
pub const PREFIX: &str = "branch/";
/// The rows that write under it, and no other does ([`super::OWNERS`]).
pub(super) const ROWS: [&str; 5] = [OPEN, SELECT, NAME, TAKE, DROP];

pub(super) fn row(id: &str) -> bool {
    ROWS.contains(&id)
}

/// The provenance of what the rows write. A record of such a name with another one is no line's.
const PROVENANCE: &str = "session.branch";
/// How many entries into Jumble keep their poses. Making them again replays the turns before the entry in the jumbling
/// engine; one value is about 1 MiB.
const ENTRIES: usize = 16;
/// The longest that a reading asks the closed locks about a way. It answers while the window waits for its next picture.
const ASKED: Duration = Duration::from_millis(250);

/// What the reading says of a way that it does not judge.
const UNASKED: &str = "This way is long. Whether a closed lock holds something on it is found out when you go.";

/// What the layer keeps of the lines of a solve. A replay rebuilds it.
#[derive(Default)]
pub(super) struct Lines {
    pub(super) tree: SolveTree,
    /// The head at the steps that made no node of the move tree: an opened line, and a solve that began without a turn.
    heads: BTreeMap<u64, u64>,
    /// The exits that no redo reaches any more. A way still leads over them.
    exits: BTreeMap<u64, Box<ExitPoint>>,
    /// The poses at the newest [`ENTRIES`] entries into Jumble.
    entries: BTreeMap<u64, Jumbled>,
}

impl Lines {
    /// Keeps what a way needs of a change that no undo and no redo reaches any more.
    pub(super) fn keep(&mut self, order: u64, change: Option<Change>) {
        if let Some(Change::Exit { point, .. }) = change {
            self.exits.insert(order, point);
        }
    }
}

/// Where the puzzle stands at a node of the move tree: with Jumble on at `poses`, and then `state` is the retained one that
/// the entry left.
struct Stand {
    state: Snapshot,
    poses: Option<Jumbled>,
}

/// Where a part of a way begins. The retained state that an entry left is known where the way needs it.
enum Start {
    Off(Snapshot),
    On(Box<Jumbled>, Option<Snapshot>),
}

/// A node on a way, and whether the way goes back over it.
type Hop = (u64, bool);

fn write(line: u64, said: &Branch) -> RecordWrite {
    let value = RecordValue { payload: said.to_payload(), provenance: PROVENANCE.to_owned() };
    RecordWrite { name: format!("{PREFIX}{line}"), value: Some(value) }
}

/// The line and what the rows wrote of it as `held` of the record `name`, and `None` for anything else.
fn read(name: &str, held: &RecordValue) -> Option<(u64, Branch)> {
    let line = goals::numbered(name, PREFIX).filter(|_| held.provenance == PROVENANCE)?;
    Some((line, Branch::from_payload(&held.payload)?))
}

fn number(n: u64) -> Value {
    Value::Int(n as i64)
}

/// What a closed lock holds back, in the form in which the locks of a preview say it (P5-H).
fn told(touch: &Touch) -> Value {
    let Closed::Orbit(orbit) = touch.lock;
    json::object([
        ("layer", Value::Null),
        ("more", number(touch.more)),
        ("orbit", number(orbit as u64)),
        ("pieces", Value::Array(touch.pieces.iter().map(|&piece| number(piece.into())).collect())),
        ("step", touch.step.map_or(Value::Null, number)),
    ])
}

impl<S: Store> CommandLayer<S> {
    /// Step 10 for the tree: the facts have followed the action, and the stacks are still those that it found. A stand-in
    /// is told by [`CommandLayer::follow_move`], which knows what it stands for.
    pub(super) fn follow_lines(&mut self, t: &Transaction, tree: &Tree) {
        let node = match tree {
            _ if self.unseen => return,
            Tree::Push { node, change } => {
                if let (Change::Crossing { after, .. }, Some(poses)) = (change, &self.jumbled) {
                    self.lines.entries.insert(*after, poses.clone());
                    if self.lines.entries.len() > ENTRIES {
                        self.lines.entries.pop_first();
                    }
                }
                node.as_ref().map(|(_, node)| node)
            }
            Tree::Undo | Tree::Redo => None,
            _ => return self.follow_words(t),
        };
        let turns = |node: &Node| node.recipe.as_ref().map_or(node.twists.len(), Recipe::primitive_count);
        let inside = node.and_then(|node| node.partial).map(|(entry, keep)| (entry, keep as u64));
        self.follow_move(t, node.map_or(0, turns) as u64, inside);
    }

    /// Tells the tree of `t`, an action of the move history that made `turns` turns or, as a partial undo, left the head
    /// `inside` an entry, and so many of its turns. The facts and the marks have followed it. The tree does not hear of an
    /// action that moves nothing and begins no solve, which only an older journal has in this history.
    pub(crate) fn follow_move(&mut self, t: &Transaction, turns: u64, inside: Option<(u64, u64)>) {
        let made = self.completion.practice && t.caller == Caller::Shell && t.command.starts_with("start/");
        let act = match t.kind {
            TransactionKind::Undo => return self.lines.tree.undone(t.order, t.target.unwrap_or(0)),
            TransactionKind::Redo => return self.lines.tree.redone(t.order, t.target.unwrap_or(0)),
            TransactionKind::Branch if t.row == OPEN => Act::Open { at: t.target.unwrap_or(0) },
            TransactionKind::Branch => Act::Go { to: t.target.unwrap_or(0) },
            _ if made || self.completion.solve == t.order => Act::Given(turns),
            TransactionKind::Crossing | TransactionKind::Exit => Act::Crossing,
            TransactionKind::Commit | TransactionKind::JumbleMove | TransactionKind::JumbleWord => {
                match (self.marks.saved_at(t.order), inside) {
                    (Some(saved), _) => Act::Go { to: self.lines.tree.after(saved) },
                    (None, Some((of, turns))) => Act::Kept { of, turns },
                    (None, None) => Act::Turns(turns),
                }
            }
            _ => return,
        };
        self.lines.tree.make(t.order, self.completion.solve, act);
        // A judge's layer has the head of each action in its revision alone.
        if t.revision.head != t.event {
            self.lines.heads.insert(t.order, self.stands_on());
        }
        self.follow_words(t);
    }

    /// Tells the tree what the solver said of a line, and which one they took.
    fn follow_words(&mut self, t: &Transaction) {
        if t.row == TAKE {
            // The row, and at a replay its check, found that it can be taken.
            let _ = self.lines.tree.take(t.target.unwrap_or(0));
        }
        for write in &t.records {
            let Some((line, Branch { name, dropped })) =
                write.value.as_ref().and_then(|value| read(&write.name, value))
            else {
                continue;
            };
            let record = tree::Ref { record: write.name.clone(), version: self.records[&write.name].version };
            self.lines.tree.say(line, tree::Said { record, name, dropped });
        }
    }

    /// The writes of a row that keeps what the solver says beside the puzzle: one durable action that no undo reaches. It
    /// names the line `taken`, if the solver took one.
    pub(super) fn write_kept(
        &mut self,
        meta: Meta,
        writes: Vec<RecordWrite>,
        taken: Option<u64>,
    ) -> Result<(Option<u64>, Status), Error> {
        let result = self.kept_result(&writes);
        let writes = self.checked_writes(&meta.row, &result, Cow::Owned(writes))?;
        let job = self.next_job();
        let mut adoption = self.workspace_adoption(meta, job, writes, None);
        adoption.transaction.target = taken;
        self.transact(adoption)
    }

    /// The result of such writes: the version before the last of them, which says nothing of the words.
    fn kept_result(&self, writes: &[RecordWrite]) -> String {
        self.version_before(writes.last().map_or("", |write| &write.name))
    }

    /// Whether `stored` is [`CommandLayer::write_kept`]'s action for these writes.
    pub(super) fn is_kept(&self, stored: &Transaction, writes: &[RecordWrite]) -> bool {
        stored.kind == TransactionKind::Workspace
            && stored.caller == Caller::Shell
            && !stored.confirm
            && stored.budget.is_none()
            && stored.records == writes
            && stored.result.as_ref() == Some(&self.kept_result(writes))
    }

    // ----- the state of a step -----

    /// The node of the move tree at which the solver stands after the step `step`.
    fn node_of(&self, step: u64) -> u64 {
        self.lines.heads.get(&step).copied().unwrap_or(step)
    }

    /// What an undo of the exit `node` restores, also when no undo and no redo reaches it any more.
    pub(super) fn exit_point(&self, node: u64) -> Option<&ExitPoint> {
        match self.changes.get(&node) {
            Some(Change::Exit { point, .. }) => Some(point),
            _ => self.lines.exits.get(&node).map(|point| &**point),
        }
    }

    /// The poses that the entry `entry` made, or makes again.
    fn entry_poses(&self, entry: u64) -> Result<Jumbled, Error> {
        if let Some(poses) = self.lines.entries.get(&entry) {
            return Ok(poses.clone());
        }
        let Some(twists) = &self.twists else {
            return none(code::ROW_NOT_BUILT, "a way over an entry into Jumble needs the host's pinned twist menu");
        };
        let before = self.nodes[&entry].parent;
        let made = self.entry_at(twists, before, &self.nodes[&before].digest)?;
        match made.digest == self.nodes[&entry].digest {
            true => Ok(Jumbled { derived: made.derived, digest: made.digest }),
            false => none(code::STATE_HASH_MISMATCH, "the witness does not reach the crossing's recorded poses"),
        }
    }

    /// The labels that the exit `point` left.
    pub(super) fn exit_labels(&self, point: &ExitPoint) -> Result<Snapshot, Error> {
        let gone = || Error::new(code::STATE_HASH_MISMATCH, "the exit's poses do not give its labels");
        let twists = self.twists.as_ref().ok_or_else(gone)?;
        let labels = levels::labels(&twists.context, point.poses.derived.state()).map_err(preview::engine)?;
        let levels::Partial::Total(labels) = labels else { return Err(gone()) };
        self.kernel.state_from_labels(labels.labels).ok_or_else(gone)
    }

    /// The puzzle at `node`, which must have the digest that its action recorded.
    fn stand_at(&self, node: u64) -> Result<Stand, Error> {
        if !self.on_poses(node) {
            return Ok(Stand { state: self.labels_at(node)?, poses: None });
        }
        let (mut entry, mut words) = (node, Vec::new());
        while !self.nodes[&entry].twists.is_empty() {
            words.push(&self.nodes[&entry].twists);
            entry = self.nodes[&entry].parent;
        }
        let word: Vec<Twist> = words.into_iter().rev().flatten().cloned().collect();
        let mut poses = self.entry_poses(entry)?;
        if let Some(twists) = self.twists.as_ref().filter(|_| !word.is_empty()) {
            let from = self.told.done();
            let mut next = |at: usize| {
                self.told.reach(from + at as u64);
                true
            };
            let derived = derived_after(twists, &poses, &Locks::none(), &word, &mut next)?;
            poses = derived.expect("nothing stops it");
        }
        match poses.digest == self.nodes[&node].digest {
            true => Ok(Stand { state: self.labels_at(self.nodes[&entry].parent)?, poses: Some(poses) }),
            false => none(code::STATE_HASH_MISMATCH, "the way does not reach the recorded poses of its step"),
        }
    }

    // ----- the way and the locks -----

    /// The nodes on the way from the head to `to`, in the order in which it goes.
    fn way_over(&self, to: u64) -> Vec<Hop> {
        let (back, forward) = self.hops(self.head, to);
        back.into_iter().map(|node| (node, true)).chain(forward.into_iter().rev().map(|node| (node, false))).collect()
    }

    /// Whether `node` turned Jumble on or off.
    fn crosses(&self, node: u64) -> bool {
        self.nodes[&node].recipe.is_none() && self.nodes[&node].twists.is_empty()
    }

    /// Where the way stands after the crossing `node`, from where it stood at the start of the part before it.
    fn over(&self, (node, back): Hop, from: Start) -> Result<Start, Error> {
        if let Some(point) = self.exit_point(node) {
            return Ok(match back {
                true => Start::On(Box::new(point.poses.clone()), Some(point.retained.clone())),
                false => Start::Off(self.exit_labels(point)?),
            });
        }
        match (from, back) {
            (Start::On(_, Some(state)), true) => Ok(Start::Off(state)),
            (_, true) => Ok(Start::Off(self.labels_at(self.nodes[&node].parent)?)),
            (_, false) => Ok(Start::On(Box::new(self.entry_poses(node)?), None)),
        }
    }

    /// What the closed locks say of one part of a way, whose nodes are all of one mode, how many turns it has, and with
    /// Jumble off the state in which it ends.
    fn judge_part(&self, base: &Start, part: &[Hop], locks: &Locks) -> Result<(Judged, u64, Option<Snapshot>), Error> {
        match base {
            Start::Off(state) => {
                let mut letters = Vec::new();
                for (node, back) in part {
                    let Some(recipe) = &self.nodes[node].recipe else { continue };
                    let own = self.kernel.letters(recipe)?.into_iter().map(i64::from);
                    match back {
                        true => letters.extend(own.rev().map(|letter| -letter)),
                        false => letters.extend(own),
                    }
                }
                let turned = self.turned(state, &self.word_steps(&letters)?, locks)?;
                Ok((turned.judged, letters.len() as u64, Some(turned.state)))
            }
            Start::On(poses, _) => {
                let Some(twists) = &self.twists else {
                    return none(code::ROW_NOT_BUILT, "a way with Jumble on needs the host's pinned twist menu");
                };
                let context = &*twists.context;
                let mut word = Vec::new();
                for (node, back) in part {
                    let own = &self.nodes[node].twists;
                    if !back {
                        word.extend(own.iter().cloned());
                        continue;
                    }
                    for twist in own.iter().rev() {
                        word.push(Twist::new(context, twist.grip, transpose(&twist.matrix)).map_err(preview::engine)?);
                    }
                }
                let (base, end) = (poses.derived.state(), End::Unknown);
                let judged = locks.judge(Motion::Turns { context, base, word: &word, end })?;
                Ok((judged, word.len() as u64, None))
            }
        }
    }

    /// What the closed locks say of the way from the head to the node `to`: every one that a part of it would touch, with
    /// the turn counted from the start of the way. The state is that of `to` where the last part has shown it.
    fn judge_way(&self, to: u64) -> Result<(Judged, Option<Snapshot>), Error> {
        let locks = self.locks();
        if locks.is_empty() {
            return Ok((Judged::Free, None));
        }
        let mut base = match &self.jumbled {
            Some(poses) => Start::On(Box::new(poses.clone()), Some(self.current.clone())),
            None => Start::Off(self.current.clone()),
        };
        let (mut turns, mut touches, mut end) = (0, Vec::<Touch>::new(), None);
        for part in self.way_over(to).chunk_by(|(one, _), (other, _)| !self.crosses(*one) && !self.crosses(*other)) {
            if self.crosses(part[0].0) {
                (base, end) = (self.over(part[0], base)?, None);
                continue;
            }
            let (judged, made, state) = self.judge_part(&base, part, &locks)?;
            match judged {
                Judged::Free => {}
                Judged::Held(held) => {
                    for mut touch in held {
                        if !touches.iter().any(|known| known.lock == touch.lock) {
                            touch.step = touch.step.map(|step| step + turns);
                            touches.push(touch);
                        }
                    }
                }
                unjudged => return Ok((unjudged, None)),
            }
            (turns, end) = (turns + made, state);
        }
        if touches.is_empty() {
            return Ok((Judged::Free, end));
        }
        let names = locks.names();
        touches.sort_by_key(|touch| names.iter().position(|name| *name == touch.lock));
        Ok((Judged::Held(touches), end))
    }

    /// The puzzle at the node `to`, when no closed lock holds what the way there would move.
    fn arrive(&self, to: u64) -> Result<Stand, Error> {
        if self.state_digest() != self.nodes[&self.head].digest {
            return none(code::STATE_HASH_MISMATCH, "the head hash differs from the head's recorded state");
        }
        let (judged, end) = self.judge_way(to)?;
        judged.unless_free(|| Error::new(code::ORBIT_WOULD_MOVE, tree::HELD))?;
        match end.filter(|state| state.digest() == self.nodes[&to].digest) {
            Some(state) => Ok(Stand { state, poses: None }),
            None => self.stand_at(to),
        }
    }

    /// The effort of the row `row`, [`OPEN`] or [`SELECT`], with these arguments.
    pub(super) fn branch_effort(&self, row: &str, args: &Value) -> Option<Effort> {
        let step = self.lines.tree.after(natural(args, if row == OPEN { "at" } else { "head" })?);
        Some(self.way_effort(self.head, self.node_of(step)))
    }

    // ----- session.branch.open and session.branch.select -----

    /// Whether the solver stood after the action `order` before the state that this practice copy was made with. Names and
    /// locks that the copy was given come behind the last turn that it was given, and the copy begins at that turn.
    pub fn is_before_the_practice(&self, order: u64) -> bool {
        let start = self.practice_start().last().map(|start| self.lines.tree.after(*start));
        start.is_some_and(|start| self.lines.tree.after(order) < start)
    }

    /// The step to which the action `asked` leads, or why the solver cannot go there or, where they open a line, begin one,
    /// whatever the locks say.
    pub(super) fn leads_to(&self, asked: u64, opens: bool) -> Result<u64, Error> {
        if asked > self.order {
            return none(code::REVISION_GONE, tree::NO_STEP);
        }
        let step = self.lines.tree.after(asked);
        if let Err(why) = self.lines.tree.going(step) {
            let gone = if why == tree::HIDDEN { code::NAMED_OBJECT_INVALID } else { code::REVISION_GONE };
            return none(gone, why);
        }
        if self.is_before_the_practice(step) {
            return Err(self.nothing_to_undo());
        }
        if !opens && self.lines.tree.current().step == step {
            return none(code::NAMED_OBJECT_INVALID, tree::THERE);
        }
        let turns = self.lines.tree.way(step).map_or(0, |way| way.turns);
        match turns > tree::LONGEST {
            true => none(c600_kernel::codes::PRIMITIVE_CEILING, tree::too_long(turns)),
            false => Ok(step),
        }
    }

    /// The action that goes to the step `step`, or opens a line there under the name `name`.
    fn plan_branch(&self, meta: Meta, step: u64, name: Option<&str>) -> Result<Adoption, Error> {
        let (to, order) = (self.node_of(step), self.order + 1);
        let stand = self.arrive(to)?;
        let said = name.map(|name| write(order, &Branch { name: Some(name.to_owned()), dropped: false }));
        let mut revision = self.revision.clone();
        revision.workspace += u64::from(said.is_some());
        let digest = self.state_digest().to_owned();
        let transaction = Transaction {
            kind: TransactionKind::Branch,
            event: format!("e{order}"),
            order,
            target: Some(step),
            caller: meta.caller,
            command: meta.command,
            row: meta.row,
            request: meta.request,
            literal: String::new(),
            pre: digest.clone(),
            post: digest,
            revision,
            recipe: Value::Null,
            orbits: self.protected.orbits().to_vec(),
            confirm: meta.confirm,
            job: None,
            result: None,
            record: None,
            policy: None,
            records: said.into_iter().collect(),
            rotation: None,
            rotations: Vec::new(),
            crossing: None,
            block: None,
            blocks: Vec::new(),
            budget: None,
            history: None,
        };
        let tree = Tree::Push { node: None, change: Change::Branch { before: self.head, after: to } };
        Ok(Self::arrived(transaction, to, stand, tree))
    }

    /// An undo or a redo of such an action, which leads to the node `to`.
    pub(super) fn step_branch(&self, transaction: Transaction, to: u64, tree: Tree) -> Result<Adoption, Error> {
        Ok(Self::arrived(transaction, to, self.arrive(to)?, tree))
    }

    /// `transaction` with the head at the node `to`, where the puzzle is at `stand`.
    fn arrived(mut transaction: Transaction, to: u64, stand: Stand, tree: Tree) -> Adoption {
        let (mode, digest, side) = match stand.poses {
            Some(poses) => (JUMBLE_ON_MODE, poses.digest.clone(), Side::On(poses)),
            None => (MODE, stand.state.digest().to_owned(), Side::Off),
        };
        transaction.post = digest.clone();
        let revision = &mut transaction.revision;
        (revision.mode, revision.head, revision.digest) = (mode, format!("e{to}"), digest);
        revision.state += 1;
        Adoption { transaction, state: Some(stand.state), protected: None, head: to, tree, preview: None, side }
    }

    /// `session.branch.select {head, confirm}` and `session.branch.open {at, name?}`.
    fn go_to_line(
        &mut self,
        caller: &Caller,
        invocation: &Invocation,
        request: &str,
    ) -> Result<(Option<u64>, Status), Error> {
        let (opens, meta) = (invocation.row == OPEN, Meta::of(caller, invocation, request));
        let asked = natural(&invocation.args, if opens { "at" } else { "head" });
        let Some(asked) = asked else { return none(code::ARGUMENT_FORM, "a step is the number of an action") };
        let name = invocation.args.get("name").and_then(Value::as_str);
        name.map(named).transpose()?;
        if !opens && !meta.confirm {
            return none(code::CONFIRMATION_REQUIRED, "A way to another line needs a confirmation.");
        }
        self.commits_now(invocation)?;
        let step = self.leads_to(asked, opens)?;
        let adoption = self.plan_branch(meta, step, name)?;
        self.transact(adoption)
    }

    /// The same of a stored action.
    pub(super) fn replay_branch(&self, meta: Meta, stored: &Transaction) -> Result<Adoption, Error> {
        let (step, name) = self.moves_to(stored)?;
        self.plan_branch(meta, step, name.as_deref())
    }

    /// The step to which the stored action leads and the name of the line that it opens. It must be one that a press of the
    /// solver makes, whatever the locks say.
    fn moves_to(&self, stored: &Transaction) -> Result<(u64, Option<String>), Error> {
        let name = match &*stored.records {
            [] => Ok(None),
            [write] => write.value.as_ref().and_then(|value| read(&write.name, value)?.1.name).map(Some).ok_or(()),
            _ => Err(()),
        };
        let opens = stored.row == OPEN;
        let made = stored.caller == Caller::Shell
            && stored.recipe == Value::Null
            && (opens || stored.row == SELECT && stored.records.is_empty())
            && stored.confirm != opens;
        let (Some(step), Ok(name), true) = (stored.target, name, made) else {
            return none(code::UNADMITTED_JOURNAL_ACTION, "a move of the head that no press of the solver makes");
        };
        let said = name.as_deref().map(named).transpose()?;
        let writes = said.map(|name| write(stored.order, &Branch { name: Some(name.to_owned()), dropped: false }));
        match self.leads_to(step, opens)? == step && writes.as_slice() == stored.records {
            true => Ok((step, name)),
            false => none(code::UNADMITTED_JOURNAL_ACTION, "a move of the head to an action that is no step"),
        }
    }

    /// The node to which the stored action `stored` leads, for a judge that makes the way itself.
    pub(crate) fn branch_node(&self, stored: &Transaction) -> Result<u64, Error> {
        Ok(self.node_of(self.moves_to(stored)?.0))
    }

    /// The node of the mark at which the return `node` stands, and `None` for any other node.
    pub(crate) fn mark_of(&self, node: u64) -> Option<u64> {
        self.marks.of(node).map(|mark| mark.entry)
    }

    // ----- session.branch.name, .take and .drop -----

    /// What a row that says something of `line` writes, or why it says nothing: [`TAKE`] writes no record.
    fn line_writes(&self, row: &str, line: u64, args: &Value) -> Result<Vec<RecordWrite>, Error> {
        let tree = &self.lines.tree;
        tree.here(line).or_else(|why| none(code::REVISION_GONE, why))?;
        let invalid = |why: &str| none(code::NAMED_OBJECT_INVALID, why);
        let (dropped, name) = (tree.dropped(line), tree.name(line));
        let said = match row {
            TAKE if dropped => return invalid(tree::HIDDEN),
            TAKE if line == tree.stands() => return invalid("This line stands already."),
            TAKE => return Ok(Vec::new()),
            NAME => {
                let new = args.get("name").and_then(Value::as_str).unwrap_or_default();
                let new = (!new.is_empty()).then(|| named(new)).transpose()?;
                match new {
                    None if name.is_none() => return invalid("This line has no name."),
                    new if new == name => return invalid("This line has this name already."),
                    new => Branch { name: new.map(str::to_owned), dropped },
                }
            }
            _ => {
                let on = args.get("on") == Some(&Value::Bool(true));
                match tree.keeps(line).filter(|_| on) {
                    Some(why) => return invalid(why),
                    None if on == dropped && on => return invalid("This line is hidden already."),
                    None if on == dropped => return invalid("This line is not hidden."),
                    None => Branch { name: name.map(str::to_owned), dropped: on },
                }
            }
        };
        Ok(vec![write(line, &said)])
    }

    /// Whether a stored action under one of these rows, or one that writes what they write, is one that the solver's press
    /// made where the journal has it. The moves of the head are [`CommandLayer::replay_branch`]'s.
    pub(crate) fn replay_line(&self, stored: &Transaction) -> Result<(), String> {
        if self.unseen {
            return Ok(());
        }
        let lines = |write: &RecordWrite| read(&write.name, write.value.as_ref()?);
        let writes = stored.record.iter().chain(&stored.records).any(|write| lines(write).is_some());
        let made = match (&*stored.row, stored.kind) {
            (OPEN | SELECT, kind) => kind == TransactionKind::Branch,
            (_, TransactionKind::Branch) => false,
            (TAKE, _) => stored.target.is_some_and(|line| {
                self.line_writes(TAKE, line, &Value::Null).is_ok_and(|writes| self.is_kept(stored, &writes))
            }),
            (row @ (NAME | DROP), _) => stored.records.first().and_then(lines).is_some_and(|(line, said)| {
                let name = Value::String(said.name.unwrap_or_default());
                let args = json::object([("name", name), ("on", Value::Bool(said.dropped))]);
                self.line_writes(row, line, &args).is_ok_and(|writes| self.is_kept(stored, &writes))
            }),
            _ => !writes,
        };
        made.then_some(()).ok_or_else(|| format!("a line of the solve by `{}` that no press makes", stored.row))
    }

    // ----- the seats -----

    /// Whether a row of this file can be pressed now.
    pub(super) fn branch_gate(&self, row: &str) -> Result<(), Error> {
        match matches!(row, OPEN | SELECT) && self.commit_held {
            true => none(code::COMMIT_IN_FLIGHT, "another commit is in flight"),
            false => Ok(()),
        }
    }

    /// Begins, goes to, names, takes or drops a line, or shows it again.
    pub(super) fn write_branch(
        &mut self,
        caller: &Caller,
        invocation: &Invocation,
        request: &str,
    ) -> Result<(Option<u64>, Status), Error> {
        let row = self.known(&invocation.row)?;
        forms::check(row, argument_names(row, &invocation.args)?, &self.revision)?;
        if matches!(&*invocation.row, OPEN | SELECT) {
            return self.go_to_line(caller, invocation, request);
        }
        let line = natural(&invocation.args, "line");
        let line = line.ok_or_else(|| Error::new(code::ARGUMENT_FORM, "`line` is the number of a line"))?;
        let writes = self.line_writes(&invocation.row, line, &invocation.args)?;
        let taken = (invocation.row == TAKE).then_some(line);
        self.write_kept(Meta::of(caller, invocation, request), writes, taken)
    }

    /// The reading `solve.tree`. `{"from"?, "limit"?, "at"?}` is a page of the lines, the goals and the stretches of the
    /// present solve ([`SolveTree::page`]): the first one without `from` and `at` or with null for them, and the next with
    /// the `next` of the page before and the reading that it was made in. `{"way": step}` says how far a step is and
    /// whether the solver can go there ([`SolveTree::way_answer`]).
    pub fn solve_tree(&self, asked: &Value) -> Result<Value, Error> {
        let form = || Error::new(code::ARGUMENT_FORM, "the tree of a solve is asked for a page or for a way");
        let fields = asked.as_object().ok_or_else(form)?;
        if fields.contains_key("way") {
            let to = natural(asked, "way").filter(|_| fields.len() == 1).ok_or_else(form)?;
            return self.way_there(to);
        }
        let limit = match fields.get("limit") {
            Some(_) => natural(asked, "limit").ok_or_else(form)? as usize,
            None => tree::PAGE_LIMIT,
        };
        let known = fields.keys().all(|name| ["from", "limit", "at"].contains(&&**name));
        if !known || !(1..=tree::PAGE_LIMIT).contains(&limit) {
            return Err(form());
        }
        let said = |name: &str| fields.get(name).filter(|value| **value != Value::Null);
        let from = match (said("from"), said("at")) {
            (None, None) => 0,
            (Some(_), Some(at)) => {
                self.check_reading(at)?;
                natural(asked, "from").ok_or_else(form)?
            }
            _ => return Err(form()),
        };
        Ok(self.lines.tree.page(&self.tree_goals(), &[], &self.undo, from, limit))
    }

    /// The answer to `way`. The closed locks are asked only where the solver could go otherwise. A way that would take them
    /// longer than [`ASKED`] is not judged here: the answer says that the press finds it out.
    fn way_there(&self, asked: u64) -> Result<Value, Error> {
        let step = self.lines.tree.after(asked);
        let gone = || Error::new(code::REVISION_GONE, tree::NO_STEP);
        if asked > self.order {
            return Err(gone());
        }
        let refused = self.leads_to(asked, false).err().map(|error| error.detail);
        let to = self.node_of(step);
        let (mut held, mut unknown) = (Vec::new(), false);
        let refused = match refused {
            None if !self.locks().is_empty() && self.way_effort(self.head, to).cost > ASKED => {
                unknown = true;
                None
            }
            None => match self.judge_way(to)?.0 {
                Judged::Held(touches) => {
                    held = touches.iter().map(told).collect();
                    Some(tree::HELD.to_owned())
                }
                judged => judged.unless_free(locks::pieces_held).err().map(|error| error.detail),
            },
            refused => refused,
        };
        let mut answer = self.lines.tree.way_answer(step, held, refused.as_deref()).ok_or_else(gone)?;
        if let (Value::Object(fields), true) = (&mut answer, unknown) {
            fields.insert("why".to_owned(), Value::String(UNASKED.to_owned()));
        }
        Ok(answer)
    }
}

/// `name` as a line may have it.
fn named(name: &str) -> Result<&str, Error> {
    let why = || format!("A name has 1 to {} characters on one line, with no space around it.", marks::NAME_LENGTH);
    nameable(name).then_some(name).ok_or_else(|| Error::new(code::ARGUMENT_FORM, why()))
}
