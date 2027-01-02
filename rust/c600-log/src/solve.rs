//! What a log carries of a solve beside its moves (P3-H; ADR-D01.2, .65 and .78): goals, the names and states of lines and
//! the line that stands, stretches, the solver's plan, the layers of locks and the steps with Jumble on.
//!
//! Each kind is an extension of the record (FP.10), written only where the solve has any, so that a log without them keeps its
//! bytes. A reader that does not know one keeps it unread, but for two, without which it must refuse the log: without the
//! closed layers it would open the solve unlocked, and without the steps with Jumble on ([`jumble`]) at another state. The
//! layers are an addition and give the protected orbits of a log no other meaning. A known extension that is damaged is a
//! problem of the step `format`, required or not, and nothing of the log is taken over. The form of an extension never
//! changes: another form gets another name.
//!
//! An action is named by the id of its entry in the move history, and the start by null. Where a time is meant and not an
//! action, it is the number of the entries that stood before it, since not every action has an entry.
//!
//! A session's log has these parts without the solver's words: what a goal, a line, a stretch or a layer is called, when a goal
//! is done and the notes of a plan are null in it, and it counts them with the other texts that it leaves out (ADR-D01.80).
//! The notes of a plan, and its line for tomorrow, stand in it where the solver ticked them for this export.
//!
//! A log does not say everything that these parts rest on. That a line's action did open a line, that a stretch lies on the
//! line it names, that a buffer is a place of its orbit and that a macro of the plan is there: whoever takes a log over asks
//! the solve for this.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use c600_kernel::json::Value;
use c600_kernel::{ORBITS, PIECES, SLOTS};

use crate::jumble::{self, Jumble, Kind};
use crate::log::{Extension, MoveAction, MoveEntry};
use crate::problem::Problem;
use crate::wire::{nat, object, read_nat, text_or_null, Fields};

/// The most layers of a solve, and the most places and pieces that one of them holds by themselves.
const LAYERS: usize = 64;
const SINGLE: usize = 4_096;

/// The parts of a solve that its moves do not say.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Parts {
    /// In the order of their time.
    pub goals: Vec<Goal>,
    /// The lines of which there is something to say, in the order in which they began.
    pub lines: Vec<Line>,
    /// The lines that stand, where this does not follow from the moves alone, in the order of their solves.
    pub stands: Vec<Stands>,
    /// In the solver's order.
    pub stretches: Vec<Stretch>,
    /// By their numbers.
    pub layers: BTreeMap<u64, Layer>,
    /// The groups that the layers hold, by their names.
    pub groups: BTreeMap<String, Group>,
    /// In the order of their solves.
    pub plans: Vec<Plan>,
    /// The steps with Jumble on, or `None` for a solve that never had it on.
    pub jumble: Option<Jumble>,
}

/// A goal: every step made in its time belongs to it, on whatever line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Goal {
    /// The solver's own name of it, or `None` where the log does not tell it.
    pub name: Option<String>,
    /// The solver's text of a test. Nothing here runs it.
    pub done: Option<String>,
    /// How many entries of the move history stood before it.
    pub from: u64,
    /// How many stood at its end; `None` while it is open.
    pub to: Option<u64>,
}

/// What is said of a line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Line {
    /// The entry that opened it, or `None` for the first line of the first solve. A line that was opened by itself and not
    /// by turning has an id of its own, which is no entry's.
    pub line: Option<String>,
    pub name: Option<String>,
    pub dropped: bool,
    /// For a line that was opened by itself, how many entries of the move history stood then: it begins where the cursor was
    /// after them. Nothing else in a log tells of such a line, so it stands here also without a name.
    pub opened: Option<u64>,
}

/// The line that stands in the solve that `solve` began.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Stands {
    pub solve: Option<String>,
    pub line: Option<String>,
}

/// A marked stretch of a line, both ends included.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Stretch {
    pub name: Option<String>,
    pub line: Option<String>,
    pub first: String,
    pub last: String,
}

/// A layer of locks.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Layer {
    /// As a goal's.
    pub name: Option<String>,
    pub on: bool,
    pub holds: Holds,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Holds {
    pub places: BTreeSet<u64>,
    pub pieces: BTreeSet<u64>,
    /// By their names, as [`Parts::groups`] tells them.
    pub groups: BTreeSet<String>,
    pub orbits: BTreeSet<u64>,
}

/// What a group held when the log was written.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Group {
    /// A stored set of places.
    Places(BTreeSet<u64>),
    /// A stored set of pieces.
    Pieces(BTreeSet<u64>),
    /// A block, in the solver's order.
    Block(Vec<BlockMember>),
    /// A layer names it and it is not there. A closed layer that cannot be judged stays closed.
    Missing,
}

/// A place of a block and the piece that belongs there.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BlockMember {
    pub place: u64,
    pub piece: u64,
    /// Whether the piece stands right only when it is also turned right.
    pub exact: bool,
    /// Where its stickers stand then, in the order of its home slots, or `None` when that is at home.
    pub slots: Option<Vec<u64>>,
}

/// The solver's plan of the solve that `solve` began.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Plan {
    pub solve: Option<String>,
    /// The orbits that the solver has placed, in the solver's order.
    pub order: Vec<u64>,
    pub orbits: BTreeMap<u64, OrbitPlan>,
    pub tomorrow: Option<String>,
    /// Whether the sheet after a finished orbit is to come; `None` while the solver has not said it.
    pub told: Option<bool>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OrbitPlan {
    pub note: Option<String>,
    pub tool: Option<Tool>,
    /// Two places that differ. One side may still be missing, and without both there are none.
    pub buffers: Option<[Option<u64>; 2]>,
    pub aside: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Tool {
    Macro { record: String, version: u64 },
    Module(String),
}

/// An extension that this reader knows.
struct Known {
    name: &'static str,
    /// Whether a reader that does not know it must refuse the log.
    required: bool,
    /// Its value, or `None` where the solve has nothing of it.
    write: fn(&Parts) -> Option<Value>,
    read: fn(&Value, &str, &Moves<'_>, &mut Parts) -> Result<(), Problem>,
}

/// In the order of their names, in which a record has them too. So the lines are read before what names them, and the closed
/// layers before the open ones.
const KNOWN: [Known; 7] = [
    Known { name: "solve.goals", required: false, write: write_goals, read: read_goals },
    Known {
        name: jumble::NAME,
        required: true,
        write: jumble::write,
        read: |value, at, moves, parts| jumble::read(value, at, moves.entries, parts),
    },
    Known { name: "solve.lines", required: false, write: write_lines, read: read_lines },
    Known {
        name: "solve.locks.closed",
        required: true,
        write: |parts| write_layers(parts, true),
        read: |value, at, _, parts| read_layers(value, at, parts, true),
    },
    Known {
        name: "solve.locks.open",
        required: false,
        write: |parts| write_layers(parts, false),
        read: |value, at, _, parts| read_layers(value, at, parts, false),
    },
    // Here comes `solve.notebooks`, not required: its form, writer and reader have a file of their own (`notebooks.rs`).
    Known { name: "solve.plans", required: false, write: write_plans, read: read_plans },
    Known { name: "solve.stretches", required: false, write: write_stretches, read: read_stretches },
];

/// Whether this reader knows the extension `name`.
pub(crate) fn known(name: &str) -> bool {
    KNOWN.iter().any(|known| known.name == name)
}

/// The extensions of the parts that are there.
pub(crate) fn write(parts: &Parts) -> impl Iterator<Item = Extension> + '_ {
    KNOWN.iter().filter_map(|known| {
        let value = (known.write)(parts)?;
        Some(Extension { name: known.name.to_owned(), required: known.required, value })
    })
}

/// Checks that the extensions `written` of `parts` say the same to a reader, so that nobody writes a log that no one reads.
pub(crate) fn check(parts: &Parts, written: Vec<Extension>, moves: &[MoveEntry]) -> Result<(), Problem> {
    if written.is_empty() {
        return said(parts, moves);
    }
    let (again, _) = read(written, moves)?;
    let message = "these parts of the solve have no form in a log";
    (again == *parts).then_some(()).ok_or_else(|| Problem::format("extensions", message))
}

/// A node of a step with Jumble on, whose row is missing, would say nothing of what it did.
fn said(parts: &Parts, moves: &[MoveEntry]) -> Result<(), Problem> {
    if parts.jumble.is_none() && jumble::stands_in(moves) {
        let message = "the move history has steps with Jumble on, and the extension `solve.jumble` is missing";
        return Err(Problem::format("extensions", message));
    }
    Ok(())
}

/// Reads the known ones of a log's extensions, whose move history was checked before, and returns the others.
pub(crate) fn read(extensions: Vec<Extension>, moves: &[MoveEntry]) -> Result<(Parts, Vec<Extension>), Problem> {
    let (entries, moves, mut parts, mut others) = (moves, Moves::new(moves), Parts::default(), Vec::new());
    for (i, extension) in extensions.into_iter().enumerate() {
        let Some(known) = KNOWN.iter().find(|known| known.name == extension.name) else {
            others.push(extension);
            continue;
        };
        if extension.required != known.required {
            let message = "a known extension says whether it is required as its form does";
            return Err(Problem::format(format!("extensions[{i}].required"), message));
        }
        let at = format!("extensions[{i}].value");
        (known.read)(&extension.value, &at, &moves, &mut parts)?;
        // One form for one content: what is empty is left out.
        if (known.write)(&parts).is_none() {
            return Err(Problem::format(at, "an extension that holds nothing is not written"));
        }
    }
    said(&parts, entries)?;
    Ok((parts, others))
}

/// The move history, by the ids of its entries.
pub struct Moves<'a> {
    entries: &'a [MoveEntry],
    at: HashMap<&'a str, usize>,
    /// For each entry the numbers of itself and of all whose way from the start leads over it: the first one and the count.
    /// So a stretch is judged in one look, however long its way is.
    over: Vec<(usize, usize)>,
}

impl<'a> Moves<'a> {
    pub fn new(entries: &'a [MoveEntry]) -> Moves<'a> {
        let at: HashMap<_, _> = entries.iter().enumerate().map(|(i, entry)| (entry.id.as_str(), i)).collect();
        // A parent stands before its child, so the children are counted from the end and numbered from the beginning.
        let parent = |i: usize| at.get(entries[i].action.parent()??).copied().filter(|parent| *parent < i);
        let parents: Vec<Option<usize>> = (0..entries.len()).map(parent).collect();
        let mut over = vec![(0, 1); entries.len()];
        for (i, parent) in parents.iter().enumerate().rev() {
            if let Some(parent) = *parent {
                over[parent].1 += over[i].1;
            }
        }
        // The number that the next child of each entry gets, and the next one without a parent.
        let (mut next, mut start) = (vec![0; entries.len()], 0);
        for (i, parent) in parents.into_iter().enumerate() {
            let number = parent.map_or(&mut start, |parent| &mut next[parent]);
            over[i].0 = *number;
            *number += over[i].1;
            next[i] = over[i].0 + 1;
        }
        Moves { entries, at, over }
    }

    /// Whether a stretch can go from the entry `first` to the entry `last`: both are steps of the solver's, and the way to the
    /// last one leads over the first.
    pub fn joins(&self, first: &str, last: &str) -> bool {
        let step = |id| self.step(id, "").ok();
        step(first).zip(step(last)).is_some_and(|(first, last)| self.leads(first, last))
    }

    /// How many entries stood once the node `id` did, or none for the start.
    fn node(&self, id: Option<&str>, at: &str) -> Result<u64, Problem> {
        let Some(id) = id else { return Ok(0) };
        let node = self.at.get(id).filter(|i| self.entries[**i].action.is_node());
        node.map(|i| *i as u64 + 1).ok_or_else(|| Problem::format(at, "a node of the move history is named here"))
    }

    fn count(&self, count: u64, at: &str) -> Result<u64, Problem> {
        let message = "the move history has fewer entries";
        Some(count).filter(|n| *n <= self.entries.len() as u64).ok_or_else(|| Problem::format(at, message))
    }

    /// The step of the solver's `id`, by its place in the history: a commit, a partial undo, a crossing, a turn with Jumble on
    /// or an exit.
    fn step(&self, id: &str, at: &str) -> Result<usize, Problem> {
        let step = |i: &usize| match &self.entries[*i].action {
            MoveAction::Commit(_) | MoveAction::PartialUndo(_) => true,
            action => Kind::of(action).is_some(),
        };
        let found = self.at.get(id).copied().filter(step);
        found.ok_or_else(|| Problem::format(at, "a commit, a partial undo or a step of Jumble is named here"))
    }

    /// Whether the way from the start to `last` leads over `first`.
    fn leads(&self, first: usize, last: usize) -> bool {
        let (from, count) = self.over[first];
        (from..from + count).contains(&self.over[last].0)
    }
}

// ----- lists of a form -----

fn list<T>(items: impl IntoIterator<Item = T>, write: impl FnMut(T) -> Value) -> Value {
    Value::Array(items.into_iter().map(write).collect())
}

/// The list `value`, each item an object that `read` reads whole.
fn objects<'a, T>(
    value: &'a Value,
    at: &str,
    mut read: impl FnMut(&mut Fields<'a>) -> Result<T, Problem>,
) -> Result<Vec<T>, Problem> {
    let items = value.as_array().ok_or_else(|| Problem::format(at, "a list is required here"))?;
    let read = |(i, item): (usize, &'a Value)| {
        let mut fields = Fields::of(item, &format!("{at}[{i}]"))?;
        let out = read(&mut fields)?;
        fields.finish().map(|()| out)
    };
    items.iter().enumerate().map(read).collect()
}

/// A place, a piece or an orbit: a bounded integer, as the letters of a recipe are.
fn number(n: u64) -> Value {
    Value::Int(n as i64)
}

fn read_number(value: &Value, at: &str, below: usize) -> Result<u64, Problem> {
    let known = value.as_i64().and_then(|n| u64::try_from(n).ok()).filter(|n| *n < below as u64);
    known.ok_or_else(|| Problem::format(at, format!("a number in 0..{below} is required here")))
}

/// A set of them, ascending.
fn read_numbers(value: &Value, at: &str, below: usize) -> Result<BTreeSet<u64>, Problem> {
    let items = value.as_array().ok_or_else(|| Problem::format(at, "a list is required here"))?;
    ascending(items.iter().map(|item| read_number(item, at, below)), at)
}

fn ascending<T: Ord>(items: impl Iterator<Item = Result<T, Problem>>, at: &str) -> Result<BTreeSet<T>, Problem> {
    let mut out = BTreeSet::new();
    for item in items {
        let item = item?;
        if out.last().is_some_and(|last| *last >= item) {
            return Err(Problem::format(at, "each stands once and in ascending order"));
        }
        out.insert(item);
    }
    Ok(out)
}

fn nat_or_null(n: Option<u64>) -> Value {
    n.map_or(Value::Null, nat)
}

fn read_nat_or_null<'a>(f: &mut Fields<'a>, key: &'a str) -> Result<Option<u64>, Problem> {
    let at = f.path(key);
    match f.value(key)? {
        Value::Null => Ok(None),
        value => read_nat(value, &at).map(Some),
    }
}

// ----- goals -----

fn write_goals(parts: &Parts) -> Option<Value> {
    let goal = |goal: &Goal| {
        object(vec![
            ("name", text_or_null(goal.name.as_deref())),
            ("done", text_or_null(goal.done.as_deref())),
            ("from", nat(goal.from)),
            ("to", nat_or_null(goal.to)),
        ])
    };
    (!parts.goals.is_empty()).then(|| list(&parts.goals, goal))
}

fn read_goals(value: &Value, at: &str, moves: &Moves<'_>, parts: &mut Parts) -> Result<(), Problem> {
    // The end of the goal before: nothing begins after one that is open.
    let mut end = Some(0);
    parts.goals = objects(value, at, |f| {
        let (from_at, to_at) = (f.path("from"), f.path("to"));
        let (from, to) = (moves.count(f.nat("from")?, &from_at)?, read_nat_or_null(f, "to")?);
        if end.is_none_or(|end| from < end) {
            return Err(Problem::format(from_at, "a goal begins when the one before it has ended"));
        }
        if let Some(to) = to {
            if moves.count(to, &to_at)? < from {
                return Err(Problem::format(to_at, "a goal does not end before it began"));
            }
        }
        end = to;
        Ok(Goal { name: f.text_or_null("name")?, done: f.text_or_null("done")?, from, to })
    })?;
    Ok(())
}

// ----- lines -----

fn write_lines(parts: &Parts) -> Option<Value> {
    let line = |line: &Line| {
        object(vec![
            ("line", text_or_null(line.line.as_deref())),
            ("name", text_or_null(line.name.as_deref())),
            ("dropped", Value::Bool(line.dropped)),
            ("opened", nat_or_null(line.opened)),
        ])
    };
    let stands = |stands: &Stands| {
        object(vec![("solve", text_or_null(stands.solve.as_deref())), ("line", text_or_null(stands.line.as_deref()))])
    };
    (!parts.lines.is_empty() || !parts.stands.is_empty())
        .then(|| object(vec![("lines", list(&parts.lines, line)), ("stands", list(&parts.stands, stands))]))
}

fn read_lines(value: &Value, at: &str, moves: &Moves<'_>, parts: &mut Parts) -> Result<(), Problem> {
    let mut f = Fields::of(value, at)?;
    let (lines_at, stands_at) = (f.path("lines"), f.path("stands"));
    // Where each line began, those opened by themselves after the entry that stood before them.
    let mut began = None;
    let mut ids = BTreeSet::new();
    parts.lines = objects(f.value("lines")?, &lines_at, |f| {
        let (at, opened_at) = (f.path("line"), f.path("opened"));
        let (line, opened) = (f.text_or_null("line")?, read_nat_or_null(f, "opened")?);
        let begins = match opened {
            None => (moves.node(line.as_deref(), &at)?, false),
            Some(opened) => {
                let own = line.as_deref().is_some_and(|id| !id.is_empty() && !moves.at.contains_key(id));
                if !own {
                    return Err(Problem::format(at, "a line that was opened by itself has an id of its own"));
                }
                (moves.count(opened, &opened_at)?, true)
            }
        };
        if !ids.insert(line.clone()) || began.is_some_and(|before| begins < before) {
            return Err(Problem::format(at, "each line stands once, in the order in which they began"));
        }
        began = Some(begins);
        Ok(Line { line, name: f.text_or_null("name")?, dropped: f.boolean("dropped")?, opened })
    })?;
    let (opened, mut solves) = (opened(parts), BTreeSet::new());
    let dropped: BTreeSet<_> = parts.lines.iter().filter(|line| line.dropped).map(|line| &line.line).collect();
    let stands = objects(f.value("stands")?, &stands_at, |f| {
        let (solve_at, line_at) = (f.path("solve"), f.path("line"));
        let stands = Stands { solve: f.text_or_null("solve")?, line: f.text_or_null("line")? };
        let solve = moves.node(stands.solve.as_deref(), &solve_at)?;
        if solves.last().is_some_and(|last| *last >= solve) {
            return Err(Problem::format(solve_at, "one line stands in each solve, in the order of the solves"));
        }
        solves.insert(solve);
        named_line(&stands.line, &line_at, moves, &opened)?;
        if dropped.contains(&stands.line) {
            return Err(Problem::format(line_at, "the line that stands is not dropped"));
        }
        Ok(stands)
    })?;
    parts.stands = stands;
    f.finish()
}

/// The lines that were opened by themselves.
fn opened(parts: &Parts) -> BTreeSet<&Option<String>> {
    parts.lines.iter().filter(|line| line.opened.is_some()).map(|line| &line.line).collect()
}

/// Refuses a line that neither an entry opened nor stands among the `opened` ones.
fn named_line(
    line: &Option<String>,
    at: &str,
    moves: &Moves<'_>,
    opened: &BTreeSet<&Option<String>>,
) -> Result<(), Problem> {
    if opened.contains(line) {
        Ok(())
    } else {
        moves.node(line.as_deref(), at).map(|_| ())
    }
}

// ----- stretches -----

fn write_stretches(parts: &Parts) -> Option<Value> {
    let stretch = |stretch: &Stretch| {
        object(vec![
            ("name", text_or_null(stretch.name.as_deref())),
            ("line", text_or_null(stretch.line.as_deref())),
            ("first", Value::String(stretch.first.clone())),
            ("last", Value::String(stretch.last.clone())),
        ])
    };
    (!parts.stretches.is_empty()).then(|| list(&parts.stretches, stretch))
}

fn read_stretches(value: &Value, at: &str, moves: &Moves<'_>, parts: &mut Parts) -> Result<(), Problem> {
    let opened = opened(parts);
    let stretches = objects(value, at, |f| {
        let (line_at, first_at, last_at) = (f.path("line"), f.path("first"), f.path("last"));
        let (line, first, last) = (f.text_or_null("line")?, f.text("first")?, f.text("last")?);
        named_line(&line, &line_at, moves, &opened)?;
        if !moves.leads(moves.step(&first, &first_at)?, moves.step(&last, &last_at)?) {
            return Err(Problem::format(last_at, "the way to the last step of a stretch leads over its first"));
        }
        Ok(Stretch { name: f.text_or_null("name")?, line, first, last })
    })?;
    parts.stretches = stretches;
    Ok(())
}

// ----- layers -----

/// The groups that the layers of one kind hold.
fn groups_of(parts: &Parts, on: bool) -> BTreeSet<&String> {
    parts.layers.values().filter(|layer| layer.on == on).flat_map(|layer| &layer.holds.groups).collect()
}

/// The closed or the open layers, with the groups that they hold. A group that both hold goes with the closed ones, and one
/// that no layer holds with the open ones, where the reader refuses it.
fn write_layers(parts: &Parts, on: bool) -> Option<Value> {
    let closed = groups_of(parts, true);
    let numbers = |set: &BTreeSet<u64>| list(set, |n| number(*n));
    let layers: Vec<_> = parts.layers.iter().filter(|(_, layer)| layer.on == on).collect();
    let groups: Vec<_> = parts.groups.iter().filter(|(name, _)| closed.contains(name) == on).collect();
    let layer = |(id, layer): (&u64, &Layer)| {
        let holds = object(vec![
            ("places", numbers(&layer.holds.places)),
            ("pieces", numbers(&layer.holds.pieces)),
            ("groups", list(&layer.holds.groups, |name| Value::String(name.clone()))),
            ("orbits", numbers(&layer.holds.orbits)),
        ]);
        object(vec![("layer", nat(*id)), ("name", text_or_null(layer.name.as_deref())), ("holds", holds)])
    };
    let member = |member: &BlockMember| {
        object(vec![
            ("place", number(member.place)),
            ("piece", number(member.piece)),
            ("exact", Value::Bool(member.exact)),
            ("slots", member.slots.as_ref().map_or(Value::Null, |slots| list(slots, |slot| number(*slot)))),
        ])
    };
    let group = |(name, group): (&String, &Group)| {
        let (kind, members) = match group {
            Group::Places(places) => (Some("position"), numbers(places)),
            Group::Pieces(pieces) => (Some("identity"), numbers(pieces)),
            Group::Block(members) => (Some("block"), list(members, member)),
            Group::Missing => (None, Value::Null),
        };
        object(vec![("group", Value::String(name.clone())), ("kind", text_or_null(kind)), ("members", members)])
    };
    (!layers.is_empty() || !groups.is_empty())
        .then(|| object(vec![("layers", list(layers, layer)), ("groups", list(groups, group))]))
}

fn read_layers(value: &Value, at: &str, parts: &mut Parts, on: bool) -> Result<(), Problem> {
    let mut f = Fields::of(value, at)?;
    let (layers_at, groups_at) = (f.path("layers"), f.path("groups"));
    let mut before = None;
    let layers = objects(f.value("layers")?, &layers_at, |f| {
        let (id_at, holds_at) = (f.path("layer"), f.path("holds"));
        let id = f.nat("layer")?;
        if before.is_some_and(|before| id <= before) || parts.layers.contains_key(&id) {
            return Err(Problem::format(id_at, "each layer has a number of its own, in ascending order"));
        }
        before = Some(id);
        let mut h = Fields::of(f.value("holds")?, &holds_at)?;
        let holds = read_holds(&mut h)?;
        h.finish()?;
        Ok((id, Layer { name: f.text_or_null("name")?, on, holds }))
    })?;
    parts.layers.extend(layers);
    if parts.layers.len() > LAYERS {
        return Err(Problem::format(layers_at, format!("a solve has at most {LAYERS} layers")));
    }
    let groups = objects(f.value("groups")?, &groups_at, |f| Ok((f.text("group")?, read_group(f)?)))?;
    let told = &parts.groups;
    if !groups_of(parts, on)
        .into_iter()
        .filter(|name| !told.contains_key(*name))
        .eq(groups.iter().map(|(name, _)| name))
    {
        let message = "the groups that these layers hold stand here once each, in the order of their names";
        return Err(Problem::format(groups_at, message));
    }
    parts.groups.extend(groups);
    f.finish()
}

fn read_holds(f: &mut Fields<'_>) -> Result<Holds, Problem> {
    let [places_at, pieces_at, groups_at, orbits_at] = ["places", "pieces", "groups", "orbits"].map(|key| f.path(key));
    let name = |item: &Value| {
        item.as_str().map(str::to_owned).ok_or_else(|| Problem::format(&*groups_at, "the name of a group is a text"))
    };
    let holds = Holds {
        places: read_numbers(f.value("places")?, &places_at, PIECES)?,
        pieces: read_numbers(f.value("pieces")?, &pieces_at, PIECES)?,
        groups: ascending(f.array("groups")?.iter().map(name), &groups_at)?,
        orbits: read_numbers(f.value("orbits")?, &orbits_at, ORBITS)?,
    };
    if holds.places.len() + holds.pieces.len() > SINGLE {
        return Err(Problem::format(
            places_at,
            format!("a layer holds at most {SINGLE} places and pieces by themselves"),
        ));
    }
    Ok(holds)
}

fn read_group(f: &mut Fields<'_>) -> Result<Group, Problem> {
    let (name_at, kind_at, at) = (f.path("group"), f.path("kind"), f.path("members"));
    let (name, kind, members) = (f.text("group")?, f.text_or_null("kind")?, f.value("members")?);
    let set = name.strip_prefix("set/").is_some_and(|name| !name.is_empty());
    let block = ["block/current", "block/home"].contains(&&*name);
    if !set && !block {
        return Err(Problem::format(name_at, "a group is a stored set or one of the two blocks"));
    }
    match kind.as_deref() {
        Some("position") if set => read_numbers(members, &at, PIECES).map(Group::Places),
        Some("identity") if set => read_numbers(members, &at, PIECES).map(Group::Pieces),
        Some("block") if block => {
            let member = |f: &mut Fields<'_>| {
                let (place_at, piece_at) = (f.path("place"), f.path("piece"));
                let place = read_number(f.value("place")?, &place_at, PIECES)?;
                let piece = read_number(f.value("piece")?, &piece_at, PIECES)?;
                let (exact, slots_at) = (f.boolean("exact")?, f.path("slots"));
                let slots = match f.value("slots")? {
                    Value::Null => None,
                    slots => {
                        let slots = slots.as_array().filter(|slots| exact && !slots.is_empty());
                        let slots = slots.ok_or_else(|| {
                            let message = "a piece that is to be turned right has the list of its slots here, or null";
                            Problem::format(&*slots_at, message)
                        })?;
                        Some(slots.iter().map(|slot| read_number(slot, &slots_at, SLOTS)).collect::<Result<_, _>>()?)
                    }
                };
                Ok(BlockMember { place, piece, exact, slots })
            };
            objects(members, &at, member).map(Group::Block)
        }
        None if *members == Value::Null => Ok(Group::Missing),
        _ => Err(Problem::format(kind_at, "a set holds places or pieces, a block both, and a missing group nothing")),
    }
}

// ----- plans -----

fn write_plans(parts: &Parts) -> Option<Value> {
    let tool = |tool: &Tool| match tool {
        Tool::Macro { record, version } => {
            object(vec![("record", Value::String(record.clone())), ("version", nat(*version))])
        }
        Tool::Module(module) => object(vec![("module", Value::String(module.clone()))]),
    };
    let orbit = |orbit: &OrbitPlan| {
        let buffers = |sides: [Option<u64>; 2]| list(sides, |side| side.map_or(Value::Null, number));
        object(vec![
            ("note", text_or_null(orbit.note.as_deref())),
            ("tool", orbit.tool.as_ref().map_or(Value::Null, tool)),
            ("buffers", orbit.buffers.map_or(Value::Null, buffers)),
            ("aside", Value::Bool(orbit.aside)),
        ])
    };
    let plan = |plan: &Plan| {
        object(vec![
            ("solve", text_or_null(plan.solve.as_deref())),
            ("order", list(&plan.order, |n| number(*n))),
            ("orbits", Value::Object(plan.orbits.iter().map(|(n, plan)| (n.to_string(), orbit(plan))).collect())),
            ("tomorrow", text_or_null(plan.tomorrow.as_deref())),
            ("told", plan.told.map_or(Value::Null, Value::Bool)),
        ])
    };
    (!parts.plans.is_empty()).then(|| list(&parts.plans, plan))
}

fn read_plans(value: &Value, at: &str, moves: &Moves<'_>, parts: &mut Parts) -> Result<(), Problem> {
    let mut before = None;
    parts.plans = objects(value, at, |f| {
        let (solve_at, order_at, orbits_at) = (f.path("solve"), f.path("order"), f.path("orbits"));
        let solve = f.text_or_null("solve")?;
        let began = moves.node(solve.as_deref(), &solve_at)?;
        if before.is_some_and(|before| began <= before) {
            return Err(Problem::format(solve_at, "each solve has one plan, in the order of the solves"));
        }
        before = Some(began);
        let order =
            f.array("order")?.iter().map(|n| read_number(n, &order_at, ORBITS)).collect::<Result<Vec<_>, _>>()?;
        if order.iter().collect::<BTreeSet<_>>().len() < order.len() {
            return Err(Problem::format(order_at, "an orbit has one place in the order"));
        }
        let Value::Object(planned) = f.value("orbits")? else {
            return Err(Problem::format(orbits_at, "an object is required here"));
        };
        let mut orbits = BTreeMap::new();
        for (name, value) in planned {
            let at = format!("{orbits_at}.{name}");
            let orbit = (0..ORBITS as u64).find(|orbit| orbit.to_string() == *name);
            let orbit = orbit.ok_or_else(|| Problem::format(&*at, "an orbit is named by its number"))?;
            let mut f = Fields::of(value, &at)?;
            orbits.insert(orbit, read_orbit(&mut f)?);
            f.finish()?;
        }
        Ok(Plan { solve, order, orbits, tomorrow: f.text_or_null("tomorrow")?, told: read_told(f)? })
    })?;
    Ok(())
}

fn read_told(f: &mut Fields<'_>) -> Result<Option<bool>, Problem> {
    let at = f.path("told");
    match f.value("told")? {
        Value::Null => Ok(None),
        Value::Bool(told) => Ok(Some(*told)),
        _ => Err(Problem::format(at, "a boolean or null is required here")),
    }
}

fn read_orbit(f: &mut Fields<'_>) -> Result<OrbitPlan, Problem> {
    let (tool_at, buffers_at) = (f.path("tool"), f.path("buffers"));
    let tool = match f.value("tool")? {
        Value::Null => None,
        value => {
            let mut t = Fields::of(value, &tool_at)?;
            let tool = match t.optional("module") {
                Some(module) => {
                    let name = module.as_str().ok_or_else(|| Problem::format(tool_at, "a module has a name"))?;
                    Tool::Module(name.to_owned())
                }
                None => Tool::Macro { record: t.text("record")?, version: t.nat("version")? },
            };
            t.finish()?;
            Some(tool)
        }
    };
    let side = |side: &Value| match side {
        Value::Null => Ok(None),
        side => read_number(side, &buffers_at, PIECES).map(Some),
    };
    let buffers = match f.value("buffers")? {
        Value::Null => None,
        Value::Array(sides) if sides.len() == 2 => Some([side(&sides[0])?, side(&sides[1])?]),
        _ => return Err(Problem::format(buffers_at, "the buffers are two places")),
    };
    if buffers == Some([None, None]) {
        return Err(Problem::format(buffers_at, "where no buffer is planned, null stands here"));
    }
    if buffers.is_some_and(|[one, other]| one.is_some() && one == other) {
        return Err(Problem::format(buffers_at, "the two buffers differ"));
    }
    Ok(OrbitPlan { note: f.text_or_null("note")?, tool, buffers, aside: f.boolean("aside")? })
}
