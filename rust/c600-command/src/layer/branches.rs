//! The seat of the branches of a solve (the round of the ADR changes; owner, 31 December 2026).
//!
//! [`OPEN`] and [`SELECT`] move the head, as `session.rollback` does, and no recording keeps them: an action number means
//! nothing in another solve. So what they do to a recording that runs is for the package that builds it to settle.

use super::*;
use crate::tree::{Act, SolveTree};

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

/// What the layer keeps of the lines of a solve. A replay rebuilds it.
#[derive(Default)]
pub(super) struct Lines {
    pub(super) tree: SolveTree,
}

impl<S: Store> CommandLayer<S> {
    /// Step 10 for the tree: the facts have followed the action, and the stacks are still those that it found. A stand-in
    /// is told by [`CommandLayer::follow_move`], which knows what it stands for.
    pub(super) fn follow_lines(&mut self, t: &Transaction, tree: &Tree) {
        let node = match tree {
            _ if self.unseen => return,
            Tree::Push { node, .. } => node.as_ref().map(|(_, node)| node),
            Tree::Undo | Tree::Redo => None,
            _ => return,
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
    }

    /// The writes of a row that keeps what the solver says beside the puzzle: one durable action that no undo reaches.
    pub(super) fn write_kept(&mut self, meta: Meta, writes: Vec<RecordWrite>) -> Result<(Option<u64>, Status), Error> {
        let result = self.kept_result(&writes);
        let writes = self.checked_writes(&meta.row, &result, Cow::Owned(writes))?;
        let job = self.next_job();
        let adoption = self.workspace_adoption(meta, job, writes, None);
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

    /// Whether a row of this file can be pressed now.
    pub(super) fn branch_gate(&self, row: &str) -> Result<(), Error> {
        Err(not_built(row))
    }

    /// Begins, goes to, names, keeps or drops a line. Not built.
    pub(super) fn write_branch(
        &mut self,
        _caller: &Caller,
        invocation: &Invocation,
        _request: &str,
    ) -> Result<(Option<u64>, Status), Error> {
        Err(not_built(&invocation.row))
    }

    /// What the reading `solve.tree` answers. Not built.
    pub fn solve_tree(&self, _asked: &Value) -> Result<Value, Error> {
        Err(not_built("solve.tree"))
    }
}
