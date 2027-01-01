//! How long an action takes, before and while it runs (K2, 29 Dec 2026).
//!
//! One action is one call of the layer, and its turns and its write can take seconds: the undo of a jumbled scramble, a
//! way back over hundreds of entries. A host does not hold its window for that. [`CommandLayer::effort_of`] says what a
//! row is going to cost, before anything of it is done, and a host that runs the layer on a thread of its own hears of a
//! long action through a [`Watch`]: once before any of it is done, and then how far it is, in turns.
//!
//! The watch changes nothing. An action does and writes the same with and without one, and nobody can stop it there.

use std::cell::Cell;
use std::sync::Arc;
use std::time::Duration;

use super::*;

/// How far the action on the row `row` is: `done` of its `total` turns. The first call has 0.
pub struct Far<'a> {
    pub row: &'a str,
    pub done: u64,
    pub total: u64,
}

/// What a host does with it, on the thread that runs the layer.
pub type Watch = Arc<dyn Fn(&Far<'_>) + Send + Sync>;

/// What an action costs, by rough measure on the desktop that the program is made for. The numbers only say which actions
/// take long: a turn that is made or undone, with Jumble on and off, and a turn of a word whose state its preview has
/// computed already.
const ENTRY: Duration = Duration::from_millis(8);
const TURN: [Duration; 2] = [Duration::from_micros(800), Duration::from_micros(7)];
const STORED: [Duration; 2] = [Duration::from_micros(250), Duration::from_micros(1)];

/// An action that costs more than this is long. A shorter one is done before a host could show anything of it.
pub const LONG: Duration = Duration::from_millis(100);

/// How many turns an action makes, and what it costs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Effort {
    pub turns: u64,
    pub cost: Duration,
}

impl Effort {
    pub(super) const NONE: Effort = Effort { turns: 0, cost: Duration::ZERO };

    pub fn is_long(&self) -> bool {
        self.cost > LONG
    }

    fn of(turns: usize, [on, off]: [Duration; 2], jumbled: bool) -> Effort {
        let one = if jumbled { on } else { off };
        Effort { turns: turns as u64, cost: ENTRY + one * u32::try_from(turns).unwrap_or(u32::MAX) }
    }
}

/// What is said of the action that runs now.
#[derive(Default)]
pub(super) struct Told {
    pub(super) watch: Option<Watch>,
    /// Its row and its turns, while a long one runs that somebody watches.
    action: Option<(String, u64)>,
    done: Cell<u64>,
}

impl Told {
    pub(super) fn done(&self) -> u64 {
        self.done.get()
    }

    /// The action has done `done` of its turns.
    pub(super) fn reach(&self, done: u64) {
        if let (Some(watch), Some((row, total))) = (&self.watch, &self.action) {
            self.done.set(done.min(*total));
            watch(&Far { row, done: self.done.get(), total: *total });
        }
    }
}

impl<S: Store> CommandLayer<S> {
    /// Hears of every action that takes long, until it is taken away.
    pub fn watch_effort(&mut self, watch: Option<Watch>) {
        self.told.watch = watch;
    }

    pub(super) fn tell_effort(&mut self, invocation: &Invocation) {
        self.told.done.set(0);
        let effort = self.told.watch.as_ref().map(|_| self.effort_of(&invocation.row, &invocation.args));
        self.told.action = effort.filter(Effort::is_long).map(|e| (invocation.row.clone(), e.turns));
        self.told.reach(0);
    }

    /// What the row `row` with the arguments `args` is going to cost at the head as it is now. Only the rows that commit a
    /// shown word and the ways back and forward in the history depend on how much there is to do; every other row, and one
    /// that is going to be refused, counts as short.
    pub fn effort_of(&self, row: &str, args: &Value) -> Effort {
        let target = || args.get("hint").and_then(ActionHint::from_json).map(|hint| hint.target);
        let none = Effort::NONE;
        match row {
            "session.undo" | "session.redo" => target().map_or(none, |order| self.step_effort(order)),
            ROLLBACK_ROW => {
                let Some((direction, of)) = target().and_then(|target| self.span(target)) else { return none };
                let steps = self.stack(History::Moves, direction).iter().rev().take(of as usize);
                steps
                    .map(|order| self.step_effort(*order))
                    .fold(none, |sum, step| Effort { turns: sum.turns + step.turns, cost: sum.cost + step.cost })
            }
            RESTORE_ROW => {
                let mark = args.get("checkpoint").and_then(|named| self.marks.place(named));
                mark.map_or(none, |to| Effort::of(self.way(self.head, to).letters(), TURN, self.jumbled.is_some()))
            }
            "operation.execute" | JUMBLE_WORD_ROW => match &self.slot {
                Some(Slot::Retained(preview)) => Effort::of(preview.recipe.primitive_count(), STORED, false),
                Some(Slot::Word(preview)) => {
                    let each = if preview.derived.is_some() { STORED } else { TURN };
                    Effort::of(preview.word.len(), each, true)
                }
                None => none,
            },
            branches::OPEN | branches::SELECT => self.branch_effort(row, args).unwrap_or(none),
            _ => none,
        }
    }

    /// What an undo or a redo of action `order` costs. One without a turn costs what every entry does.
    pub(super) fn step_effort(&self, order: u64) -> Effort {
        let node = match self.changes.get(&order) {
            Some(Change::Head { after, .. } | Change::Pose { after, .. }) => self.nodes.get(after),
            Some(Change::Branch { before, after }) => return self.way_effort(*before, *after),
            _ => None,
        };
        let turns = node.map_or(0, |node| node.recipe.as_ref().map_or(node.twists.len(), Recipe::primitive_count));
        Effort::of(turns, TURN, node.is_some_and(|node| node.recipe.is_none()))
    }

    /// What it costs to go from one node of the move tree to another, as one action.
    pub(super) fn way_effort(&self, from: u64, to: u64) -> Effort {
        let way = self.way(from, to);
        let on = way.nodes().map(|node| node.twists.len()).sum();
        let (on, off) = (Effort::of(on, TURN, true), Effort::of(way.letters() - on, TURN, false));
        Effort { turns: on.turns + off.turns, cost: on.cost + off.cost - ENTRY }
    }
}
