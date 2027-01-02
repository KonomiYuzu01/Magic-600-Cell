//! The solve as a tree of lines, with its goals and marked stretches (ADR-D01.15 and .16, revision 7; P3-H; draft).
//!
//! This file knows numbers only: no state, no word, no record and no journal. The layer tells it each act of the move
//! history once, live and at a replay alike, and it answers the pages and the ways that the window asks for.
//!
//! - **A line** is named by the action that opened it: 0 for the session's first, the action that began a solve for the
//!   first of that solve, otherwise the first act that left an older line. A step is held by one line for good, and no
//!   act takes a line, a step or a name away.
//! - **The way of a line** leads from the start of its solve over the older lines to its last step, its head.
//! - **The solver's place** is a step and the line on which the solver is. Steps back stay on that line, also where they
//!   pass the step at which it left an older one. So a turn after steps back always leaves the line that the solver was on.
//! - **The line that stands** is the one whose turns count: the last that was taken over, and from then on each line that a
//!   turn after steps back opens from it. A line that the solver opens by an act of its own is a trial.
//! - **A partial undo** takes the place of the step in which it goes back. The line holds both, and its way has the
//!   later one with the turns that stay, which belong to the goal of the first.
//! - **To go** to a step, by a return to a mark or a change of branch, adds no step to a way: the next one leads on from
//!   the step that the solver went to.
//! - **A dropped line** is hidden and stays. The one on which the solver is and those that stand are never dropped, so a
//!   dropped line to which an undo or a redo leads is shown again.

use std::collections::{BTreeMap, BTreeSet};

use c600_kernel::json::{self, Value};

use crate::layer::history::PAGE_BYTES;

/// The most lines, goals and stretches that a page may be asked for.
pub const PAGE_LIMIT: usize = 500;
/// The most turns of a way: the kernel's bound of one recipe.
pub const LONGEST: u64 = 3_000_000;

/// What an action of the move history is to the tree.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Act {
    /// So many turns that the solver committed: one step.
    Turns(u64),
    /// So many turns that are no step of the solver's: a scramble, a reset, an import, the start of a practice copy.
    Given(u64),
    /// A partial undo: so many turns of the action `of` stay.
    Kept { of: u64, turns: u64 },
    /// Jumble turned on or off.
    Crossing,
    /// A return to a mark or a change of branch, which leads to the step `to`.
    Go { to: u64 },
    /// The solver opens a line after the step `at`.
    Open { at: u64 },
}

/// A line and a step on its way.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Place {
    pub line: u64,
    pub step: u64,
}

/// A version of a record, as an answer names it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ref {
    pub record: String,
    pub version: u64,
}

/// What the solver said of a line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Said {
    pub record: Ref,
    pub name: Option<String>,
    pub dropped: bool,
}

/// A goal: the steps made after the action `from`, up to the action `to` or, while it is open, to the last. No two goals
/// share an action.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Goal {
    pub record: Ref,
    pub name: String,
    pub done: Option<String>,
    pub from: u64,
    pub to: Option<u64>,
}

/// A marked stretch of a line, both ends included.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Stretch {
    pub record: Ref,
    pub name: Option<String>,
    pub line: u64,
    pub first: u64,
    pub last: u64,
}

/// How far a step is from where the solver is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Way {
    pub back: u64,
    pub forward: u64,
    pub turns: u64,
    pub crossings: u64,
}

/// The solver's own steps and turns on a way, from the start of its solve, and the commits: the steps with turns and those
/// that turned Jumble on or off.
#[derive(Clone, Copy, Default)]
struct Sums {
    steps: u64,
    turns: u64,
    commits: u64,
}

struct Step {
    act: Act,
    /// The step before it on its way; of an [`Act::Go`] the one that it leads to.
    after: u64,
    line: u64,
    /// Where its way left the line before its own. A partial undo can go back over the beginning of its line, so the steps
    /// of one line can differ in this.
    out: Option<Place>,
    solve: u64,
    /// Where the solver was before and after it.
    from: Place,
    to: Place,
    /// Whether it took the solver to another line by itself. An undo of it leads back to the older one, while an undo of a
    /// turn stays on the line of the turn.
    moved: bool,
    /// Whether its line holds it beside its way: an act that is no step, and a step whose place a partial undo took.
    aside: bool,
    sums: Sums,
}

struct Line {
    solve: u64,
    head: u64,
}

/// What a solve has up to a place, and what its other lines have beside that ([`SolveTree::counts`]).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Counts {
    /// The solver's turns up to the place, by the action that made them, without what was taken back of it.
    pub made: BTreeMap<u64, u64>,
    /// The turns that only other lines have, by the action of the place's line after which they were tried.
    pub tried: BTreeMap<u64, u64>,
}

/// The lines of a session. The start is the step 0.
pub struct SolveTree {
    steps: BTreeMap<u64, Step>,
    lines: BTreeMap<u64, Line>,
    /// The line that stands in each solve, by the action that began the solve, and the one that would without a line that the
    /// solver took.
    stands: BTreeMap<u64, u64>,
    untaken: BTreeMap<u64, u64>,
    said: BTreeMap<u64, Said>,
    /// The dropped lines.
    hidden: BTreeSet<u64>,
    at: Place,
    /// The solve that the solver was in from each of these actions on.
    solves: BTreeMap<u64, u64>,
    /// Where the solver stood from each action on that moved them.
    stood: BTreeMap<u64, Place>,
    /// The partial undos of each step, in the order in which they were made.
    parts: BTreeMap<u64, Vec<u64>>,
}

impl Default for SolveTree {
    fn default() -> SolveTree {
        SolveTree::new()
    }
}

pub(crate) const HIDDEN: &str = "This line is hidden. Show it again first.";
pub(crate) const NO_STEP: &str = "There is no such step.";
pub(crate) const THERE: &str = "You are there already.";
pub(crate) const HELD: &str = "A closed lock holds what the way there would move.";
const ELSEWHERE: &str = "This is in another solve.";
const NO_LINE: &str = "There is no such line.";
const NOT_HERE: &str = "No step of this goal is on the way to here.";
const NOT_MADE_LAST: &str = "You went to these steps, so an undo does not reach them. Go to the goal's start.";

/// Why a way of `turns` turns is too long.
pub(crate) fn too_long(turns: u64) -> String {
    format!("This step is {turns} turns away. One way has at most {LONGEST}.")
}

impl SolveTree {
    /// A session at its start.
    pub fn new() -> SolveTree {
        let at = Place { line: 0, step: 0 };
        let (act, sums) = (Act::Given(0), Sums::default());
        let start =
            Step { act, after: 0, line: 0, out: None, solve: 0, from: at, to: at, moved: true, aside: false, sums };
        SolveTree {
            steps: BTreeMap::from([(0, start)]),
            lines: BTreeMap::from([(0, Line { solve: 0, head: 0 })]),
            stands: BTreeMap::from([(0, 0)]),
            untaken: BTreeMap::from([(0, 0)]),
            said: BTreeMap::new(),
            hidden: BTreeSet::new(),
            at,
            solves: BTreeMap::from([(0, 0)]),
            stood: BTreeMap::from([(0, at)]),
            parts: BTreeMap::new(),
        }
    }

    /// Follows the new action `order`, after which the solver is in the solve that the action `solve` began. The action that
    /// begins a solve is in that solve itself.
    pub fn make(&mut self, order: u64, solve: u64, act: Act) {
        let from = self.at;
        let (goes, opens) = (matches!(act, Act::Go { .. }), matches!(act, Act::Open { .. }));
        let begins = solve == order;
        // The place that the act is made at, and the step that it follows.
        let (base, after) = match act {
            Act::Go { to } | Act::Open { at: to } => (from, self.resolved(to)),
            // A partial undo that goes back out of a solve leads to where that solve began.
            Act::Kept { of, .. } => {
                (if solve == self.solve() { from } else { self.steps[&of].from }, self.steps[&of].after)
            }
            _ => (from, from.step),
        };
        let goes_on = !begins && !opens && self.lines[&base.line].head == base.step;
        let line = if goes || goes_on { base.line } else { order };
        if line == order {
            self.lines.insert(order, Line { solve, head: order });
            for stands in [&mut self.stands, &mut self.untaken] {
                if begins || !opens && stands[&solve] == base.line {
                    stands.insert(solve, order);
                }
            }
        } else if !goes {
            self.lines.get_mut(&line).expect("a line").head = order;
            if matches!(act, Act::Kept { .. }) && base == from {
                self.steps.get_mut(&from.step).expect("a step").aside = true;
            }
        }
        let before = &self.steps[&after];
        let owner = Place { line: before.line, step: after };
        // A scramble that is taken back in part begins with its solve, as the first line does.
        let out = if before.solve != solve || begins {
            None
        } else if before.line == line {
            before.out
        } else {
            Some(owner)
        };
        let to = match act {
            Act::Go { .. } => self.going(after).unwrap_or(owner),
            _ => Place { line, step: order },
        };
        let mut sums = if before.solve == solve { before.sums } else { Sums::default() };
        let turns = match act {
            Act::Turns(turns) => turns,
            Act::Kept { of, turns } if matches!(self.steps[&of].act, Act::Turns(_)) => turns,
            _ => 0,
        };
        sums.steps += u64::from(turns > 0);
        sums.turns += turns;
        sums.commits += u64::from(self.is_commit(act));
        let moved = goes || opens || begins || base != from;
        let step = Step { act, after, line, out, solve, from, to, moved, aside: goes, sums };
        self.steps.insert(order, step);
        if let Act::Kept { of, .. } = act {
            self.parts.entry(of).or_default().push(order);
        }
        self.at = to;
        self.note(order);
    }

    /// Follows the action `by`, which undid the action `order`. One that is no act of the tree changes nothing. Where the
    /// solver was is where a redo leads: a step before the act may be on a line that was opened after it.
    pub fn undone(&mut self, by: u64, order: u64) {
        let Some(step) = self.steps.get_mut(&order) else { return };
        step.to = self.at;
        self.at = if step.moved { step.from } else { Place { step: step.from.step, ..self.at } };
        self.note(by);
    }

    /// Follows the action `by`, which redid the action `order`.
    pub fn redone(&mut self, by: u64, order: u64) {
        let Some(step) = self.steps.get(&order) else { return };
        self.at = step.to;
        self.note(by);
    }

    /// Remembers where the solver stands and in which solve from the action `order` on, and shows the line to which the
    /// act led.
    fn note(&mut self, order: u64) {
        let solve = self.solve();
        self.stood.insert(order, self.at);
        self.hidden.remove(&self.at.line);
        if self.solve_at(order) != solve {
            self.solves.insert(order, solve);
        }
    }

    /// The step at which the solver stood after the action `order`, whatever that action was: the one before it where it
    /// moved nothing.
    pub fn after(&self, order: u64) -> u64 {
        self.stood_at(order).step
    }

    fn stood_at(&self, order: u64) -> Place {
        *self.stood.range(..=order).next_back().expect("the start is there").1
    }

    fn solve_at(&self, order: u64) -> u64 {
        self.solves.range(..=order).next_back().map_or(0, |(_, solve)| *solve)
    }

    /// Follows what the solver said of a line.
    pub fn say(&mut self, line: u64, said: Said) {
        if said.dropped && line != self.at.line && self.stands.values().all(|stands| *stands != line) {
            self.hidden.insert(line);
        } else {
            self.hidden.remove(&line);
        }
        self.said.insert(line, said);
    }

    /// Whether `line` is dropped. What the solver said last does not tell this alone: a line to which an undo leads is shown
    /// again.
    pub fn dropped(&self, line: u64) -> bool {
        self.hidden.contains(&line)
    }

    /// Makes `line` the one that stands, or says why it cannot.
    pub fn take(&mut self, line: u64) -> Result<(), &'static str> {
        self.shown(line)?;
        self.stands.insert(self.solve(), line);
        Ok(())
    }

    /// Whether `line` is one of the present solve, or why it is none.
    pub fn here(&self, line: u64) -> Result<(), &'static str> {
        let found = self.lines.get(&line).ok_or(NO_LINE)?;
        (found.solve == self.solve()).then_some(()).ok_or(ELSEWHERE)
    }

    /// Whether `line` is one of them that is not dropped.
    fn shown(&self, line: u64) -> Result<(), &'static str> {
        self.here(line)?;
        (!self.dropped(line)).then_some(()).ok_or(HIDDEN)
    }

    /// Why `line` cannot be dropped, if it cannot.
    pub fn keeps(&self, line: u64) -> Option<&'static str> {
        if line == self.at.line {
            return Some("You are on this line.");
        }
        let stands = (line == self.stands()).then_some("This is the line that counts.");
        self.here(line).err().or(stands)
    }

    /// Where the solver is.
    pub fn current(&self) -> Place {
        self.at
    }

    /// The action that began the present solve.
    pub fn solve(&self) -> u64 {
        self.steps[&self.at.step].solve
    }

    /// The line of the present solve that stands.
    pub fn stands(&self) -> u64 {
        self.stands[&self.solve()]
    }

    /// Every line of every solve, in the order in which they began.
    pub fn lines(&self) -> impl Iterator<Item = u64> + '_ {
        self.lines.keys().copied()
    }

    /// The solves in which another line stands than the turns alone say, each by the action that began it, with that line.
    pub fn taken(&self) -> impl Iterator<Item = (u64, u64)> + '_ {
        let taken = |(solve, line): &(&u64, &u64)| self.untaken.get(solve) != Some(line);
        self.stands.iter().filter(taken).map(|(solve, line)| (*solve, *line))
    }

    /// The line of the solve `solve` that stands, with its last step.
    pub fn stands_in(&self, solve: u64) -> Option<Place> {
        let line = *self.stands.get(&solve)?;
        Some(Place { line, step: self.lines[&line].head })
    }

    /// Every line of the solve `solve`, the dropped ones among them, each with its last step.
    pub fn heads_in(&self, solve: u64) -> impl Iterator<Item = Place> + '_ {
        let of = self.lines.iter().filter(move |(_, line)| line.solve == solve);
        of.map(|(line, held)| Place { line: *line, step: held.head })
    }

    /// Where the solver is in the solve `solve`, or was when the next one on the way to them began. None for a solve that is
    /// not on that way.
    pub fn place_in(&self, solve: u64) -> Option<Place> {
        let mut at = self.at;
        while self.steps[&at.step].solve > solve {
            at = self.steps.get(&self.steps[&at.step].solve)?.from;
        }
        Some(at).filter(|at| self.steps[&at.step].solve == solve)
    }

    /// The steps that lead to `step` within its solve, in their order, with what began the solve.
    pub fn way_to(&self, step: u64) -> Vec<u64> {
        let solve = self.steps[&step].solve;
        let before = |step: &u64| (*step != 0).then(|| self.steps[step].after);
        let mut way: Vec<u64> =
            std::iter::successors(Some(step), before).take_while(|step| self.steps[step].solve == solve).collect();
        way.reverse();
        way
    }

    /// What the solve has up to the place `at`, and beside the whole line of it. What was undone on that line itself is in
    /// neither, and a turn that several lines share counts once.
    pub fn counts(&self, at: Place) -> Counts {
        let turned = |step: &u64| {
            let (made, turns) = (self.made(*step), self.steps[step].act);
            let (Act::Turns(turns) | Act::Kept { turns, .. }) = turns else { return None };
            matches!(self.steps[&made].act, Act::Turns(_)).then_some((made, turns))
        };
        let made = self.way_to(at.step).iter().filter_map(turned).filter(|(_, turns)| *turns > 0).collect();
        // The whole line, and every step of another one with the action of this line after which it was tried.
        let whole = self.way_to(self.lines[&at.line].head);
        let own: BTreeMap<u64, u64> = whole.iter().filter_map(turned).collect();
        let mut after: BTreeMap<u64, u64> = whole.iter().map(|step| (*step, self.made(*step))).collect();
        let (solve, mut most) = (self.steps[&at.step].solve, BTreeMap::<u64, (u64, u64)>::new());
        for line in self.lines.values().filter(|line| line.solve == solve) {
            let (mut step, mut other) = (line.head, Vec::new());
            while !after.contains_key(&step) && self.steps[&step].solve == solve {
                other.push(step);
                step = self.steps[&step].after;
            }
            let left = after.get(&step).copied().unwrap_or(solve);
            for step in other {
                after.insert(step, left);
                if let Some((made, turns)) = turned(&step) {
                    let tried = most.entry(made).or_insert((left, 0));
                    tried.1 = tried.1.max(turns);
                }
            }
        }
        let mut tried = BTreeMap::new();
        for (made, (left, turns)) in most {
            *tried.entry(left).or_insert(0) += turns.saturating_sub(own.get(&made).copied().unwrap_or(0));
        }
        tried.retain(|_, turns| *turns > 0);
        Counts { made, tried }
    }

    /// The name that the solver gave `line`.
    pub fn name(&self, line: u64) -> Option<&str> {
        self.said.get(&line)?.name.as_deref()
    }

    /// The step after which the line `line` leaves another one, or none of a solve's first line and of a line that is not there.
    pub fn leaves(&self, line: u64) -> Option<u64> {
        self.steps.get(&self.lines.get(&line)?.head)?.out.map(|left| left.step)
    }

    /// The solve in which the solver was after the act `order`, by the action that began it.
    pub fn solve_of(&self, order: u64) -> Option<u64> {
        self.steps.get(&order).map(|step| step.solve)
    }

    /// The line that holds the act `order`.
    pub fn holder(&self, order: u64) -> Option<u64> {
        self.steps.get(&order).map(|step| step.line)
    }

    /// The line on which the action `order` of the moves stands: the one that holds the act, or for an action that is none
    /// the one on which the solver was.
    pub fn line_of(&self, order: u64) -> u64 {
        self.holder(order).unwrap_or_else(|| self.stood_at(order).line)
    }

    /// The step that `step` is on a way: for an act that goes somewhere, where it leads.
    fn resolved(&self, step: u64) -> u64 {
        match self.steps.get(&step) {
            Some(found) if matches!(found.act, Act::Go { .. }) => found.after,
            _ => step,
        }
    }

    /// Whether the way of `line` leads over `step`.
    fn passes(&self, line: u64, step: u64) -> bool {
        self.leads(self.lines[&line].head, step)
    }

    /// Whether the way to `end` leads over `step`. It goes from line to line and not from step to step.
    fn leads(&self, end: u64, step: u64) -> bool {
        if step == end {
            return true;
        }
        let (mut end, held) = (self.resolved(end), &self.steps[&step]);
        while self.steps[&end].line != held.line {
            let Some(left) = self.steps[&end].out else { return false };
            end = left.step;
        }
        // Within a line a step follows each one before it, but for those that it holds aside.
        step == end || step < end && !held.aside
    }

    /// Where the solver would be after going to the step `to`, or why it cannot be. They stay on their line where its way
    /// leads there, otherwise they are on the one that stands where that one does, and otherwise on the one that holds the
    /// step. A step that only dropped lines have is nowhere to go to.
    pub fn going(&self, to: u64) -> Result<Place, &'static str> {
        let step = self.resolved(to);
        let held = self.steps.get(&step).ok_or(NO_STEP)?;
        if held.solve != self.solve() {
            return Err(ELSEWHERE);
        }
        let first = [self.at.line, self.stands()].into_iter().find(|line| self.passes(*line, step));
        let own = Some(held.line).filter(|line| !self.dropped(*line));
        let mut others = self.lines.keys().copied().filter(|line| !self.dropped(*line) && self.passes(*line, step));
        let line = first.or(own).or_else(|| others.next()).ok_or(HIDDEN)?;
        Ok(Place { line, step })
    }

    /// The steps between where the solver is and the step `to`: those that the way there goes back over and those that it goes
    /// forward over, both in the order in which it goes. `None` when there is no such step.
    pub fn path(&self, to: u64) -> Option<(Vec<u64>, Vec<u64>)> {
        let (mut from, mut to) = (self.at.step, self.resolved(to));
        self.steps.get(&to)?;
        let (mut back, mut forward) = (Vec::new(), Vec::new());
        while from != to {
            let (end, passed) = if from > to { (&mut from, &mut back) } else { (&mut to, &mut forward) };
            passed.push(*end);
            *end = self.steps[end].after;
        }
        forward.reverse();
        Some((back, forward))
    }

    /// What the act `order` is, or `None` for an action that is none.
    pub fn act(&self, order: u64) -> Option<Act> {
        self.steps.get(&order).map(|step| step.act)
    }

    /// The way to the step `to`, or `None` when there is no such step.
    pub fn way(&self, to: u64) -> Option<Way> {
        let (back, forward) = self.path(to)?;
        let mut way = Way::default();
        for (passed, steps) in [(back, &mut way.back), (forward, &mut way.forward)] {
            for step in passed {
                let turns = match self.steps[&step].act {
                    Act::Turns(turns) | Act::Given(turns) | Act::Kept { turns, .. } => turns,
                    act => {
                        way.crossings += u64::from(act == Act::Crossing);
                        0
                    }
                };
                *steps += u64::from(turns > 0);
                way.turns += turns;
            }
        }
        Some(way)
    }

    /// The steps from `first` to `last`, both included, as the way to `last` has them: where a partial undo took the place of
    /// a step, it stands for it. `None` when that way does not lead over `first`, or when it leaves the solve.
    pub fn steps_of(&self, first: u64, last: u64) -> Option<Vec<u64>> {
        let (solve, first) = (self.steps.get(&last)?.solve, self.steps.get(&first).map(|_| self.made(first))?);
        let mut steps = Vec::new();
        let mut at = last;
        loop {
            steps.push(at);
            if self.made(at) == first {
                steps.reverse();
                return Some(steps);
            }
            // The acts have rising numbers, so what stands before the first one is no way to it.
            let before = self.steps[&at].after;
            if before == at || before < first || self.steps[&before].solve != solve {
                return None;
            }
            at = before;
        }
    }

    /// The answer to `way`: how far the step `to` is, what `held` holds back, and whether the solver can go there. `barred`
    /// is a reason of the layer's own. `None` when there is no such step.
    pub fn way_answer(&self, to: u64, held: Vec<Value>, barred: Option<&str>) -> Option<Value> {
        let way = self.way(to)?;
        let why = match self.going(to) {
            Err(why) => Some(why.to_owned()),
            Ok(place) if place == self.at => Some(THERE.to_owned()),
            Ok(_) if barred.is_some() => barred.map(str::to_owned),
            Ok(_) if way.turns > LONGEST => Some(too_long(way.turns)),
            Ok(_) => (!held.is_empty()).then(|| HELD.to_owned()),
        };
        Some(json::object([
            ("back", number(way.back)),
            ("forward", number(way.forward)),
            ("turns", number(way.turns)),
            ("crossings", number(way.crossings)),
            ("held", Value::Array(held)),
            ("possible", Value::Bool(why.is_none())),
            ("why", why.map_or(Value::Null, Value::String)),
        ]))
    }

    /// The solver's own steps and turns after the step `after` up to `last` on one way.
    fn between(&self, after: Option<u64>, last: u64) -> Sums {
        let upto = self.steps[&last].sums;
        let before = after.map(|after| &self.steps[&after]).filter(|step| step.solve == self.steps[&last].solve);
        let before = before.map(|step| step.sums).unwrap_or_default();
        Sums {
            steps: upto.steps - before.steps,
            turns: upto.turns - before.turns,
            commits: upto.commits - before.commits,
        }
    }

    fn line_row(&self, name: u64, line: &Line) -> Value {
        let (left, said) = (self.steps[&line.head].out, self.said.get(&name));
        let own = self.between(left.map(|left| left.step), line.head);
        let leaves = |left: Place| json::object([("line", number(left.line)), ("after", number(left.step))]);
        json::object([
            ("line", number(name)),
            ("leaves", left.map_or(Value::Null, leaves)),
            ("branch", said.map_or(Value::Null, |said| said.record.to_json())),
            ("name", text_or_null(said.and_then(|said| said.name.as_ref()))),
            ("head", number(line.head)),
            ("steps", number(own.steps)),
            ("turns", number(own.turns)),
            ("dropped", Value::Bool(self.dropped(name))),
        ])
    }

    /// The first step of [`SolveTree::steps_of`], without the steps between: `first` itself, or the partial undo that took
    /// its place on the way to `last`.
    pub fn first_of(&self, first: u64, last: u64) -> Option<u64> {
        let solve = self.steps.get(&last)?.solve;
        self.steps.get(&first)?;
        let made = self.made(first);
        let stood_for = std::iter::once(&made).chain(self.parts.get(&made).into_iter().flatten());
        let mut found = stood_for.filter(|step| self.leads(last, **step)).copied();
        found.next_back().filter(|step| self.steps[step].solve == solve)
    }

    /// The sums of the steps from `first` to `last` on the way to `last`, when it leads over `first`.
    fn sums_of(&self, first: u64, last: u64) -> Option<Sums> {
        let first = self.first_of(first, last)?;
        // What begins a solve is no step of the solver's, and nothing of the solve is before it.
        Some(self.between(Some(self.steps[&first].after).filter(|after| *after != first), last))
    }

    /// The commits of a stretch: its steps, without the places at which the solver opened a line and without the turns that
    /// the solver took back whole.
    pub fn commits_of(&self, first: u64, last: u64) -> Option<Vec<u64>> {
        let mut steps = self.steps_of(first, last)?;
        steps.retain(|step| self.is_commit(self.steps[step].act));
        Some(steps)
    }

    /// How many [`SolveTree::commits_of`] gives.
    pub fn commits(&self, first: u64, last: u64) -> Option<u64> {
        self.sums_of(first, last).map(|sums| sums.commits)
    }

    /// Why the steps from `first` to `last` are no stretch of `line`, if they are none.
    pub fn no_stretch(&self, line: u64, first: u64, last: u64) -> Option<&'static str> {
        let commit = |end| self.steps.get(&end).is_some_and(|step| self.is_commit(step.act));
        if !commit(first) || !commit(last) {
            return Some("A stretch begins and ends with a step that the solver made.");
        }
        // A step whose place a partial undo took stays on the line that holds it.
        if !self.lines.contains_key(&line) || !self.passes(line, last) && self.holder(last) != Some(line) {
            return Some("The line does not have the last step.");
        }
        self.steps_of(first, last).is_none().then_some("The way to the last step does not lead over the first one.")
    }

    /// The first and the last commit on the way to here since the solver stood at the step `from`, after the action `order`.
    /// Where the way does not lead over that step any more, they are of what was made after the action.
    pub fn since(&self, from: u64, order: u64) -> Option<(u64, u64)> {
        let (begins, mut at) = (self.leads(self.at.step, from), self.at.step);
        let mut ends = None;
        while at != from && (begins || self.made(at) > order) {
            if self.is_commit(self.steps[&at].act) {
                ends = Some((at, ends.map_or(at, |(_, last)| last)));
            } else if !matches!(self.steps[&at].act, Act::Open { .. } | Act::Kept { turns: 0, .. }) {
                break;
            }
            at = self.steps[&at].after;
        }
        ends
    }

    /// The step before `step` on its way.
    pub fn before(&self, step: u64) -> Option<u64> {
        self.steps.get(&step).map(|step| step.after)
    }

    fn stretch_row(&self, stretch: &Stretch) -> Option<Value> {
        let turns = self.sums_of(stretch.first, stretch.last)?.turns;
        let shown = self.steps[&stretch.last].solve == self.solve() && self.lines.contains_key(&stretch.line);
        shown.then(|| {
            json::object([
                ("stretch", stretch.record.to_json()),
                ("name", text_or_null(stretch.name.as_ref())),
                ("line", number(stretch.line)),
                ("first", number(stretch.first)),
                ("last", number(stretch.last)),
                ("turns", number(turns)),
            ])
        })
    }

    /// The action by which the step `order` belongs to a goal: the one that made its turns.
    fn made(&self, order: u64) -> u64 {
        match self.steps[&order].act {
            Act::Kept { of, .. } => of,
            _ => order,
        }
    }

    /// Whether an act of a way is one that a goal and a stretch are made of.
    fn of_a_goal(&self, order: u64) -> bool {
        own(self.steps[&self.made(order)].act)
    }

    /// Whether an act is a commit that a stretch holds, which a playback can make again. A turn of which nothing is left is
    /// none.
    fn is_commit(&self, act: Act) -> bool {
        match act {
            Act::Kept { turns: 0, .. } => false,
            Act::Kept { of, .. } => own(self.steps[&of].act),
            act => own(act),
        }
    }

    /// Whether an act is a step of a way that is more than a line's beginning.
    fn is_step(&self, order: u64) -> bool {
        !matches!(self.steps[&order].act, Act::Go { .. } | Act::Open { .. })
    }

    /// The goals that the present solve shows, each with the action at which it begins and its row: those that began in it,
    /// those that have steps in it, and one that is open, since the next step belongs to it.
    fn goal_rows(&self, goals: &[Goal], undo: &[u64]) -> Vec<(u64, Value)> {
        let solve = self.solve();
        let mut order: Vec<usize> = (0..goals.len()).collect();
        order.sort_by_key(|&n| (goals[n].from, goals[n].to.unwrap_or(u64::MAX)));
        let of = |made: u64| {
            let n = *order[..order.partition_point(|&n| goals[n].from < made)].last()?;
            goals[n].has(made).then_some(n)
        };
        // What each goal has on each line, counted once over all steps.
        let mut on: Vec<BTreeMap<u64, (u64, u64, Sums)>> = goals.iter().map(|_| BTreeMap::new()).collect();
        for (&at, step) in self.steps.iter().filter(|(_, step)| step.solve == solve && !step.aside) {
            let (Act::Turns(turns) | Act::Kept { turns, .. }) = step.act else { continue };
            if let Some(n) = of(self.made(at)).filter(|_| turns > 0 && self.of_a_goal(at)) {
                let (_, last, sums) = on[n].entry(step.line).or_insert((at, at, Sums::default()));
                *last = at;
                *sums = Sums { steps: sums.steps + 1, turns: sums.turns + turns, ..*sums };
            }
        }
        let way = self.way_to(self.at.step);
        let mut mine: Vec<Option<(usize, usize)>> = vec![None; goals.len()];
        for (at, step) in way.iter().enumerate().filter(|(_, step)| self.of_a_goal(**step)) {
            if let Some(n) = of(self.made(*step)) {
                mine[n].get_or_insert((at, at)).1 = at;
            }
        }
        let shown = |n: &usize| goals[*n].to.is_none() || self.solve_at(goals[*n].from) == solve || !on[*n].is_empty();
        let row = |n: usize| {
            let goal = &goals[n];
            let end = mine[n].map(|(first, last)| self.end_of(goal, &way, first, last, undo));
            let (undo, later, why) = match end {
                None => (None, None, Some(NOT_HERE)),
                Some(Ok(undo)) => (Some(undo), None, None),
                Some(Err(Some(later))) => (None, Some(later), None),
                Some(Err(None)) => (None, None, Some(NOT_MADE_LAST)),
            };
            let lines = on[n].iter().map(|(line, (first, last, sums))| {
                json::object([
                    ("line", number(*line)),
                    ("first", number(*first)),
                    ("last", number(*last)),
                    ("steps", number(sums.steps)),
                    ("turns", number(sums.turns)),
                ])
            });
            let row = json::object([
                ("goal", goal.record.to_json()),
                ("name", Value::String(goal.name.clone())),
                ("done", text_or_null(goal.done.as_ref())),
                ("from", number(goal.from)),
                ("to", goal.to.map_or(Value::Null, number)),
                ("undo", undo.map_or(Value::Null, number)),
                ("later", later.map_or(Value::Null, number)),
                ("why", why.map_or(Value::Null, |why| Value::String(why.to_owned()))),
                ("on", Value::Array(lines.collect())),
            ]);
            (goal.from, row)
        };
        (0..goals.len()).filter(shown).map(row).collect()
    }

    /// For a goal with the steps `first` to `last` of the solver's `way`: the action to go back to so that all of them are
    /// undone and no other step is, or the first later step that stands in the way of it. There is neither where the
    /// solver did not make these steps last but went to them. `undo` has the actions that an undo reaches, the newest last;
    /// one that the tree does not know moved nothing.
    fn end_of(&self, goal: &Goal, way: &[u64], first: usize, last: usize, undo: &[u64]) -> Result<u64, Option<u64>> {
        let own = |act: u64| self.of_a_goal(act) && goal.has(self.made(act));
        let other = |act: &&u64| self.steps.contains_key(act) && self.is_step(**act) && !own(**act);
        let begins = undo.binary_search(&self.made(way[first])).ok();
        match way[last + 1..].iter().find(other).or_else(|| undo[begins?..].iter().find(other)) {
            Some(later) => Err(Some(*later)),
            None => begins.map(|begins| begins.checked_sub(1).map_or(0, |before| undo[before])).ok_or(None),
        }
    }

    /// The rows of the goals of the present solve. `undo` is the undo stack of the move history, the newest action last.
    pub fn goals(&self, goals: &[Goal], undo: &[u64]) -> Value {
        let mut rows = self.goal_rows(goals, undo);
        rows.sort_by_key(|(begins, _)| *begins);
        json::object([("goals", Value::Array(rows.into_iter().map(|(_, row)| row).collect()))])
    }

    /// The page that begins at the action `from`: up to `limit` lines, goals and stretches of the present solve in the order
    /// of the actions at which they begin, and no more than [`PAGE_BYTES`]. What begins at one action never stands on two
    /// pages, so a page has all of its first action whatever the bounds are. `next` is the action at which the following
    /// page begins. `undo` is the undo stack of the move history, as in [`SolveTree::goals`].
    pub fn page(&self, goals: &[Goal], stretches: &[Stretch], undo: &[u64], from: u64, limit: usize) -> Value {
        let (solve, ahead) = (self.solve(), |begins: &u64| *begins >= from);
        let lines = self.lines.range(from..).filter(|(_, line)| line.solve == solve);
        let mut rows: Vec<(u64, usize, Value)> =
            lines.map(|(name, line)| (*name, 0, self.line_row(*name, line))).collect();
        let goals = self.goal_rows(goals, undo).into_iter().filter(|(begins, _)| ahead(begins));
        rows.extend(goals.map(|(begins, row)| (begins, 1, row)));
        let stretches = stretches.iter().filter(|stretch| ahead(&stretch.first));
        rows.extend(stretches.filter_map(|stretch| Some((stretch.first, 2, self.stretch_row(stretch)?))));
        rows.sort_by_key(|(begins, list, _)| (*begins, *list));

        let (mut end, mut bytes) = (0, 0);
        for group in rows.chunk_by(|(one, ..), (other, ..)| one == other) {
            bytes += group.iter().map(|(_, _, row)| row.canonical().len() + 1).sum::<usize>();
            if end > 0 && (end + group.len() > limit || bytes > PAGE_BYTES) {
                break;
            }
            end += group.len();
        }
        let next = rows.get(end).map_or(Value::Null, |(begins, ..)| number(*begins));
        rows.truncate(end);
        let mut lists = [const { Vec::new() }; 3];
        rows.into_iter().for_each(|(_, list, row)| lists[list].push(row));
        let [lines, goals, stretches] = lists.map(Value::Array);
        json::object([
            ("lines", lines),
            ("goals", goals),
            ("stretches", stretches),
            ("current", json::object([("line", number(self.at.line)), ("step", number(self.at.step))])),
            ("stands", number(self.stands())),
            ("next", next),
        ])
    }
}

impl Goal {
    /// Whether the action `made` lies in the time of the goal.
    fn has(&self, made: u64) -> bool {
        made > self.from && self.to.is_none_or(|to| made <= to)
    }
}

impl Ref {
    fn to_json(&self) -> Value {
        json::object([("record", Value::String(self.record.clone())), ("version", number(self.version))])
    }
}

/// Whether an act is the solver's own: turns, or Jumble on or off.
fn own(act: Act) -> bool {
    matches!(act, Act::Turns(_) | Act::Crossing)
}

fn number(n: u64) -> Value {
    Value::Int(n as i64)
}

fn text_or_null(text: Option<&String>) -> Value {
    text.map_or(Value::Null, |text| Value::String(text.clone()))
}
