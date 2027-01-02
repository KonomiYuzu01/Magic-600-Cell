//! What a log says of a solve beside its moves (ADR-D01.80; the round of the ADR changes): its goals, the lines that the
//! solver hid, its marked stretches, its layers of locks and its plan, each as an extension of the log
//! ([`c600_log::solve`]).
//!
//! - They stand there without the solver's words. What a goal, a line, a stretch, a layer or an orbit's note is called stays in
//!   the solve and its backup with every other sentence ([`super::passing`]), and the log counts it. The notes of the plan
//!   alone go into a file where the solver ticks them for it ([`Notes`]).
//! - They say what stands at the end of the history: what the solver or an undo took away is not in the log.
//! - A closed layer is in the log whatever else is wrong: a reader that does not see it would open the solve unlocked. One
//!   whose record does not read, as one of a later version, holds every turn (the rule of the locks), so the log has it as
//!   closed, without what it holds, and says how many there are. Of a goal, a line or a stretch that names an action without
//!   an entry in the log, nothing is said.
//! - Which lines there are, which of them are hidden and which one stands follows from the actions alone ([`super::lines`]). The
//!   log names the hidden ones, each that the solver opened by itself, since no entry tells of it, and the one that stands
//!   where the solver chose it.

use std::collections::BTreeMap;

use c600_command::kept::{Block, BlockMode, Goal, Kept, Lock, OrbitPlan, Plan, PlanTool, Stretch};
use c600_command::sets::{SavedSet, SAVED_SET_PREFIX};
use c600_command::tree::SolveTree;
use c600_command::RecordValue;
use c600_kernel::json::Value;
use c600_kernel::PIECES;
use c600_log::solve::{self, Moves, Parts};
use c600_log::MoveEntry;

use super::Conversion;

/// The records that stand at the end of the history, by their names.
pub(super) type Stand<'h> = BTreeMap<&'h str, &'h RecordValue>;

/// Where the actions of the history stand in the log.
pub(super) struct Entries<'c> {
    pub(super) c: &'c Conversion,
    pub(super) moves: &'c [MoveEntry],
    /// Each action's order, ascending, with the number of the log's entries before it, and the end of the history.
    pub(super) told: &'c [(u64, usize)],
    /// The lines of all solves, at the end of the history.
    pub(super) tree: &'c SolveTree,
    /// The puzzle, whose places and pieces the groups of a layer name.
    pub(super) model: &'c str,
}

/// The parts of a solve whose records `stand`, and how many of its layers do not read.
pub(super) fn parts(stand: &Stand, entries: &Entries) -> (Parts, usize) {
    let stretches: Vec<Stretch> = of_kind(stand).filter_map(|(_, stretch)| stretch).collect();
    // The history is looked through once for all stretches, and for none not at all.
    let moves = Moves::new(if stretches.is_empty() { &[] } else { entries.moves });
    let mut parts = Parts {
        goals: goals(stand, entries),
        lines: entries.tree.lines().filter_map(|number| entries.line(number)).collect(),
        stands: entries.tree.taken().filter_map(|(solve, line)| entries.stands(solve, line)).collect(),
        stretches: stretches.iter().filter_map(|stretch| entries.stretch(stretch, &moves)).collect(),
        plans: of_kind::<Plan>(stand).filter_map(|(number, plan)| entries.plan(number, plan?, false)).collect(),
        ..Parts::default()
    };
    let mut unread = 0;
    for (number, lock) in of_kind::<Lock>(stand) {
        let Some(lock) = lock else {
            unread += 1;
            parts.layers.insert(number, solve::Layer { name: None, on: true, holds: solve::Holds::default() });
            continue;
        };
        let holds = solve::Holds {
            places: lock.holds.places.into_iter().collect(),
            pieces: lock.holds.pieces.into_iter().collect(),
            groups: lock.holds.groups.into_iter().collect(),
            orbits: lock.holds.orbits.into_iter().collect(),
        };
        parts.groups.extend(holds.groups.iter().map(|name| (name.clone(), group(stand, name, entries.model))));
        parts.layers.insert(number, solve::Layer { name: None, on: lock.on, holds });
    }
    (parts, unread)
}

/// What a log leaves out of the plans of a solve: the notes at their orbits and the lines for tomorrow. A log that goes to a
/// file of the solver's has them on their tick alone ([`c600_command::documents::Along`]).
#[derive(Clone, Default)]
pub(super) struct Notes {
    /// The plans with them, for the place of those without.
    pub(super) plans: Vec<solve::Plan>,
    /// How many they are, and how many there are in all: one of a plan that no log can name stays at home.
    pub(super) count: usize,
    pub(super) all: usize,
}

impl Notes {
    pub(super) fn of(stand: &Stand, entries: &Entries, all: usize) -> Notes {
        let plans = of_kind::<Plan>(stand).filter_map(|(number, plan)| entries.plan(number, plan?, true));
        let plans: Vec<solve::Plan> = plans.collect();
        let notes = plans.iter().flat_map(|plan| plan.orbits.values().map(|orbit| &orbit.note).chain([&plan.tomorrow]));
        Notes { count: notes.flatten().count(), all, plans }
    }
}

/// The records of a kind by their numbers, each with what it says, or `None` where it does not read. One that holds null was
/// taken away.
fn of_kind<K: Kept>(stand: &Stand) -> impl Iterator<Item = (u64, Option<K>)> {
    let number = |name: &str| {
        let number = name.strip_prefix(K::PREFIX)?;
        number.parse().ok().filter(|n: &u64| n.to_string() == number)
    };
    let there = stand.iter().filter(|(_, held)| held.payload != Value::Null);
    let read = there.filter_map(|(name, held)| Some((number(name)?, K::from_payload(&held.payload))));
    read.collect::<BTreeMap<_, _>>().into_iter()
}

/// The goals in the order of their time. One is open at a time, so each has ended when the next one begins.
fn goals(stand: &Stand, entries: &Entries) -> Vec<solve::Goal> {
    let mut goals: Vec<Goal> = of_kind::<Goal>(stand).filter_map(|(_, goal)| goal).collect();
    goals.sort_by_key(|goal| goal.from);
    let begins: Vec<u64> = goals.iter().map(|goal| entries.after(goal.from)).collect();
    let goal = |(at, goal): (usize, &Goal)| {
        let end = goal.to.map(|to| entries.after(to)).into_iter().chain(begins.get(at + 1).copied()).min();
        solve::Goal { name: None, done: None, from: begins[at], to: end.map(|end| end.max(begins[at])) }
    };
    goals.iter().enumerate().map(goal).collect()
}

/// What the group of a layer holds now, by the rule with which the locks are judged: a set or a block that cannot be read in
/// this puzzle is missing, and its layer stays closed.
fn group(stand: &Stand, name: &str, model: &str) -> solve::Group {
    let Some(payload) = stand.get(name).map(|held| &held.payload) else { return solve::Group::Missing };
    if let Some(set) = name.strip_prefix(SAVED_SET_PREFIX) {
        return match SavedSet::from_record(set, model, payload) {
            Ok(stored) if stored.set.kind == "position" => {
                solve::Group::Places(stored.set.members.into_iter().collect())
            }
            Ok(stored) => solve::Group::Pieces(stored.set.members.into_iter().collect()),
            Err(_) => solve::Group::Missing,
        };
    }
    let member = |n: u64| n < PIECES as u64;
    let block = Block::read(name, payload).ok();
    let Some(block) = block.filter(|block| block.members.iter().all(|of| member(of.place) && member(of.piece))) else {
        return solve::Group::Missing;
    };
    let members = block.members.into_iter().map(|of| {
        let exact = of.mode == BlockMode::Exact;
        solve::BlockMember { place: of.place, piece: of.piece, exact, slots: of.slots }
    });
    solve::Group::Block(members.collect())
}

impl Entries<'_> {
    /// How many entries of the log stood after the action `order`.
    fn after(&self, order: u64) -> u64 {
        let next = self.told.partition_point(|(told, _)| *told <= order);
        self.told.get(next).or(self.told.last()).map_or(0, |(_, entries)| *entries as u64)
    }

    /// The entry that opened the line, or began the solve, with this number, or the id of its own that a line has which the
    /// solver opened by itself: nothing for the first one.
    fn began(&self, number: u64) -> Option<Option<String>> {
        let opened = || self.c.opened.get(&number).map(|(id, _)| id);
        match number {
            0 => Some(None),
            order => self.c.nodes.get(&order).or_else(opened).cloned().map(Some),
        }
    }

    /// What there is to say of the line with this number.
    fn line(&self, number: u64) -> Option<solve::Line> {
        let opened = self.c.opened.get(&number).map(|(_, entries)| *entries);
        let dropped = self.tree.dropped(number);
        (dropped || opened.is_some()).then(|| self.began(number))?.map(|line| solve::Line {
            line,
            name: None,
            dropped,
            opened,
        })
    }

    fn stands(&self, solve: u64, line: u64) -> Option<solve::Stands> {
        Some(solve::Stands { solve: self.began(solve)?, line: self.began(line)? })
    }

    fn stretch(&self, stretch: &Stretch, moves: &Moves) -> Option<solve::Stretch> {
        // A partial undo takes the place of the step that it went back in, so the stretch begins there.
        let first = self.tree.first_of(stretch.first?, stretch.last?)?;
        let (first, last) = (self.c.nodes.get(&first)?, self.c.nodes.get(&stretch.last?)?);
        let line = self.began(stretch.line)?;
        let (first, last) = moves.joins(first, last).then(|| (first.clone(), last.clone()))?;
        Some(solve::Stretch { name: None, line, first, last })
    }

    /// The plan of the solve with this number, with its notes or without, or `None` where it then says nothing.
    fn plan(&self, number: u64, plan: Plan, notes: bool) -> Option<solve::Plan> {
        let orbits = plan.orbits.into_iter().map(|(orbit, plan)| (orbit, of_orbit(plan, notes)));
        let empty = solve::OrbitPlan { note: None, tool: None, buffers: None, aside: false };
        let plan = solve::Plan {
            solve: self.began(number)?,
            order: plan.order,
            orbits: orbits.filter(|(_, plan)| *plan != empty).collect(),
            tomorrow: plan.tomorrow.filter(|line| notes && !line.is_empty()),
            told: plan.told,
        };
        let says = !plan.order.is_empty() || !plan.orbits.is_empty() || plan.told.is_some() || plan.tomorrow.is_some();
        says.then_some(plan)
    }
}

fn of_orbit(plan: OrbitPlan, notes: bool) -> solve::OrbitPlan {
    let tool = plan.tool.map(|tool| match tool {
        PlanTool::Macro { record, version } => solve::Tool::Macro { record, version },
        PlanTool::Module { module } => solve::Tool::Module(module),
    });
    solve::OrbitPlan {
        note: plan.note.filter(|note| notes && !note.is_empty()),
        tool,
        buffers: plan.buffers,
        aside: plan.aside,
    }
}
