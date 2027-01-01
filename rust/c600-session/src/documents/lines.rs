//! The lines of a solve as its journal alone tells them (ADR-D01.16; P3-H), for the log: which there are, which of them the
//! solver opened by themselves, which are hidden and which one stands.
//!
//! The rules are those of [`SolveTree`], which the command layer follows live. Here it hears of the same actions in the same
//! order, and what it cannot know from one action alone is worked out as the layer does it: where a solve begins, which mark
//! a return ends at, and which step a partial undo goes back in. How many turns a step has is not asked here.

use std::collections::BTreeMap;

use c600_command::kept::{Branch, Kept};
use c600_command::layer::branches::{OPEN, TAKE};
use c600_command::layer::marks::{RESTORE_ROW, SAVE_ROW};
use c600_command::tree::{Act, Ref, Said, SolveTree};
use c600_command::{StepHistory, Transaction, TransactionKind, PARTIAL_UNDO_ROW};

/// The rows that begin a solve by themselves. A scramble begins one when its word is committed.
const BEGINS: [&str; 4] = ["session.new", "session.reset", "session.practice", "file.log.import"];

/// A saved mark: its action, the state that it names and the solve that it is of.
struct Mark<'h> {
    saved: u64,
    state: &'h str,
    solve: u64,
}

/// Follows the actions of a journal.
#[derive(Default)]
pub(super) struct Lines<'h> {
    pub(super) tree: SolveTree,
    solve: u64,
    /// Of each action that led to another solve, the one before it and the one after it.
    turned: BTreeMap<u64, [u64; 2]>,
    marks: Vec<Mark<'h>>,
    /// Of each step with turns, the entry whose turns they are, itself or the one that a partial undo went back in, and how
    /// many of them stay.
    inside: BTreeMap<u64, (u64, u64)>,
}

impl<'h> Lines<'h> {
    /// Follows `t`, which stands in the history `stands` and made so many `turns`. `scramble` says that it committed a
    /// standing scramble.
    pub(super) fn follow(&mut self, t: &'h Transaction, stands: Option<StepHistory>, turns: u64, scramble: bool) {
        let target = t.target.unwrap_or(0);
        match t.kind {
            TransactionKind::Undo => {
                self.solve = self.turned.get(&target).map_or(self.solve, |turned| turned[0]);
                return self.tree.undone(t.order, target);
            }
            TransactionKind::Redo => {
                self.solve = self.turned.get(&target).map_or(self.solve, |turned| turned[1]);
                return self.tree.redone(t.order, target);
            }
            TransactionKind::Branch if t.row == OPEN => self.tree.make(t.order, self.solve, Act::Open { at: target }),
            TransactionKind::Branch => self.tree.make(t.order, self.solve, Act::Go { to: target }),
            _ if stands == Some(StepHistory::Moves) => self.step(t, turns, scramble),
            _ => {}
        }
        self.words(t);
    }

    fn step(&mut self, t: &Transaction, turns: u64, scramble: bool) {
        let before = self.solve;
        let act = match t.kind {
            _ if scramble || BEGINS.contains(&&*t.row) => {
                self.solve = t.order;
                self.inside.insert(t.order, (t.order, turns));
                Act::Given(turns)
            }
            TransactionKind::Crossing | TransactionKind::Exit => Act::Crossing,
            TransactionKind::Commit | TransactionKind::JumbleMove | TransactionKind::JumbleWord => {
                self.returned(t).map_or_else(|| self.turn(t, turns), |to| Act::Go { to })
            }
            _ => return,
        };
        if self.solve != before {
            self.turned.insert(t.order, [before, self.solve]);
        }
        self.tree.make(t.order, self.solve, act);
    }

    /// A turn of the solver's, or a partial undo of the step at which they are. One that leaves nothing of a word which began
    /// a solve is in the solve before.
    fn turn(&mut self, t: &Transaction, turns: u64) -> Act {
        let here = self.inside.get(&self.tree.current().step).copied();
        let Some((of, left)) = here.filter(|_| t.row == PARTIAL_UNDO_ROW) else {
            self.inside.insert(t.order, (t.order, turns));
            return Act::Turns(turns);
        };
        let left = left.saturating_sub(turns);
        self.inside.insert(t.order, (of, left));
        self.solve = match self.turned.get(&of) {
            Some(turned) if left == 0 => turned[0],
            _ => self.tree.solve_of(of).unwrap_or(self.solve),
        };
        Act::Kept { of, turns: left }
    }

    /// The step at which the return `t` to a mark ends.
    fn returned(&self, t: &Transaction) -> Option<u64> {
        let mut marks = self.marks.iter().rev().filter(|_| t.row == RESTORE_ROW);
        marks.find(|mark| mark.state == t.post && mark.solve == self.solve).map(|mark| self.tree.after(mark.saved))
    }

    /// What the solver said of a line, and which one they took.
    fn words(&mut self, t: &'h Transaction) {
        if t.row == TAKE {
            // The row found that it can be taken.
            let _ = self.tree.take(t.target.unwrap_or(0));
        }
        if t.row == SAVE_ROW {
            self.marks.push(Mark { saved: t.order, state: &t.post, solve: self.solve });
        }
        for write in &t.records {
            let number = write.name.strip_prefix(Branch::PREFIX).and_then(|number| number.parse().ok());
            let said = write.value.as_ref().and_then(|value| Branch::from_payload(&value.payload));
            if let Some((line, Branch { name, dropped })) = number.zip(said) {
                let record = Ref { record: write.name.clone(), version: 0 };
                self.tree.say(line, Said { record, name, dropped });
            }
        }
    }
}
