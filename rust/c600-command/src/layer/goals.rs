//! The solver's own goals (ADR-D01.15, revision 7; P3-H; draft).
//!
//! - A goal is the record `goal/<n>` ([`super::kept::Goal`]), numbered from 1 in the order in which the goals began. `from`
//!   and `to` are the newest actions of the session when it began and when it ended, so a step belongs to the goal that was
//!   open when it was made, on whatever line. A name and an end each write a new version.
//! - One goal is open at a time: beginning another ends it in the same action. Nothing else ends one, also no new solve.
//! - What the solver writes here is no step of a history. To take a goal back as a whole is `session.rollback` to the action
//!   that its row names ([`crate::tree`]), a step at a time under the locks of now.
//! - The provenance text says that these rows made a record. One of such a name from before them stays as it is and is no
//!   goal.

use super::kept::{Goal, Kept};
use super::marks::{nameable, none};
use super::*;
use crate::tree;

/// H-08's row that begins a goal.
pub const BEGIN: &str = "solve.goal.begin";
/// H-08's row that gives a goal another name.
pub const NAME: &str = "solve.goal.name";
/// H-08's row that ends a goal.
pub const END: &str = "solve.goal.end";
/// The prefix of the records that a `GoalRef` names ([`super::kept::Goal`]).
pub const PREFIX: &str = "goal/";
/// The rows that write under it, and no other does ([`super::OWNERS`]).
pub(super) const ROWS: [&str; 3] = [BEGIN, NAME, END];
const PROVENANCE: &str = "solve.goal";
/// The most characters of the solver's words for when a goal is done.
const DONE_LENGTH: usize = super::solve_record::WORDS_LENGTH;

pub(super) fn row(id: &str) -> bool {
    ROWS.contains(&id)
}

fn write(n: u64, goal: &Goal) -> RecordWrite {
    let value = RecordValue { payload: goal.to_payload(), provenance: PROVENANCE.to_owned() };
    RecordWrite { name: format!("{PREFIX}{n}"), value: Some(value) }
}

/// The number and the goal that the rows wrote as `held` of the record `name`, and `None` for anything else.
fn read(name: &str, held: &RecordValue) -> Option<(u64, Goal)> {
    let n = numbered(name, PREFIX).filter(|_| held.provenance == PROVENANCE)?;
    Some((n, Goal::from_payload(&held.payload)?))
}

/// The number that the name of a record has after `prefix`, in its one form.
pub(super) fn numbered(name: &str, prefix: &str) -> Option<u64> {
    let own = name.strip_prefix(prefix)?;
    own.parse().ok().filter(|n: &u64| n.to_string() == own)
}

fn named(name: &str) -> Result<String, Error> {
    let why = || format!("A name has 1 to {} characters on one line, with no space around it.", marks::NAME_LENGTH);
    nameable(name).then(|| name.to_owned()).ok_or_else(|| Error::new(code::ARGUMENT_FORM, why()))
}

fn worded(done: &str) -> Result<Option<String>, Error> {
    if done.chars().count() > DONE_LENGTH {
        let why = format!("The words for when a goal is done have at most {DONE_LENGTH} characters.");
        return none(code::ARGUMENT_FORM, why);
    }
    Ok((!done.is_empty()).then(|| done.to_owned()))
}

impl<S: Store> CommandLayer<S> {
    /// The goals by their numbers, each with the version of its record.
    fn goals(&self) -> BTreeMap<u64, (u64, Goal)> {
        let records = self.records.range(PREFIX.to_owned()..).take_while(|(name, _)| name.starts_with(PREFIX));
        let goals = records.filter_map(|(name, held)| {
            let (n, goal) = read(name, held.value.as_ref()?)?;
            Some((n, (held.version, goal)))
        });
        goals.collect()
    }

    /// The goals as the tree asks for them, in the order in which they began.
    pub(super) fn tree_goals(&self) -> Vec<tree::Goal> {
        let goal = |(n, (version, Goal { name, done, from, to }))| {
            let record = tree::Ref { record: format!("{PREFIX}{n}"), version };
            tree::Goal { record, name, done, from, to }
        };
        self.goals().into_iter().map(goal).collect()
    }

    /// The writes that begin a goal after the present action, and end the one that is open.
    fn begun(&self, name: &str, done: &str) -> Result<Vec<RecordWrite>, Error> {
        let goal = Goal { name: named(name)?, done: worded(done)?, from: self.order, to: None };
        // A record that an earlier build let another row write keeps its number.
        let last = self.records.keys().filter_map(|name| numbered(name, PREFIX)).max();
        let ended = |(n, (_, goal)): (u64, (u64, Goal))| write(n, &Goal { to: Some(self.order), ..goal });
        let open = self.goals().into_iter().filter(|(_, (_, goal))| goal.to.is_none());
        let mut writes: Vec<RecordWrite> = open.map(ended).chain([write(last.unwrap_or(0) + 1, &goal)]).collect();
        writes.sort_by(|one, other| one.name.cmp(&other.name));
        Ok(writes)
    }

    /// The goal that `reference` names, when it is the newest version of it.
    fn goal_at(&self, reference: Option<&Value>) -> Result<(u64, Goal), Error> {
        let (record, version) = reference
            .and_then(|reference| forms::record_ref(reference, PREFIX))
            .ok_or_else(|| Error::new(code::ARGUMENT_FORM, "`goal` names a version of a goal"))?;
        let held = self.records.get(record).and_then(|held| Some((held.version, held.value.as_ref()?)));
        match held.and_then(|(now, held)| Some((now, read(record, held)?))) {
            Some((now, goal)) if now == version => Ok(goal),
            Some(_) => none(code::REVISION_GONE, "This goal has changed since."),
            None => none(code::REVISION_GONE, "There is no such goal in this session."),
        }
    }

    /// The writes of the row `row` with these arguments, or why it makes none.
    fn goal_writes(&self, row: &str, args: &Value) -> Result<Vec<RecordWrite>, Error> {
        let said = |name: &str| args.get(name).and_then(Value::as_str);
        let name = || said("name").ok_or_else(|| Error::new(code::ARGUMENT_FORM, "`name` is a text"));
        if row == BEGIN {
            return self.begun(name()?, said("done").unwrap_or_default());
        }
        let (n, goal) = self.goal_at(args.get("goal"))?;
        let goal = match row {
            NAME => Goal { name: named(name()?)?, ..goal.clone() },
            _ if goal.to.is_some() => return none(code::NAMED_OBJECT_INVALID, "This goal has ended already."),
            _ => Goal { to: Some(self.order), ..goal.clone() },
        };
        let write = write(n, &goal);
        match self.record(&write.name) == write.value.as_ref() {
            true => none(code::NAMED_OBJECT_INVALID, "This goal has this name already."),
            false => Ok(vec![write]),
        }
    }

    /// Whether a row of this file can be pressed now.
    pub(super) fn goal_gate(&self, row: &str) -> Result<(), Error> {
        let goals = self.goals();
        match row {
            NAME if goals.is_empty() => none(code::REVISION_GONE, "There is no goal yet."),
            END if goals.values().all(|(_, goal)| goal.to.is_some()) => none(code::REVISION_GONE, "No goal is open."),
            _ => Ok(()),
        }
    }

    /// The check of the arguments of a row of this file, for its availability.
    pub(super) fn check_goal(&self, row: &str, args: &Value) -> Result<(), Error> {
        self::row(row).then(|| self.goal_writes(row, args)).transpose().map(|_| ())
    }

    /// `solve.goal.begin {name, done?}`, `.name {goal, name}` and `.end {goal}`: one durable write that no undo reaches.
    pub(super) fn write_goal(
        &mut self,
        caller: &Caller,
        invocation: &Invocation,
        request: &str,
    ) -> Result<(Option<u64>, Status), Error> {
        let row = self.known(&invocation.row)?;
        forms::check(row, argument_names(row, &invocation.args)?, &self.revision)?;
        let writes = self.goal_writes(&invocation.row, &invocation.args)?;
        self.write_kept(Meta::of(caller, invocation, request), writes, None)
    }

    /// Whether a stored action under one of the rows, or one that writes a goal, is one that the solver's press made where
    /// the journal has it.
    pub(super) fn replay_goal(&self, stored: &Transaction) -> Result<(), String> {
        let goal = |write: &RecordWrite| read(&write.name, write.value.as_ref()?);
        if !row(&stored.row) && !stored.record.iter().chain(&stored.records).any(|write| goal(write).is_some()) {
            return Ok(());
        }
        // What the press said, as its writes have it: a goal that is new, or the newest version of the one it was made on.
        let new = |write: &&RecordWrite| stored.row != BEGIN || !self.records.contains_key(&write.name);
        let said = stored.records.iter().find(new).and_then(|write| Some((&write.name, goal(write)?.1)));
        let again = said.and_then(|(record, goal)| {
            let version = self.records.get(record).map_or(0, |held| held.version);
            let reference = json::object([
                ("record", Value::String(record.clone())),
                ("version", Value::Int(i64::try_from(version).ok()?)),
            ]);
            let args = json::object([
                ("done", Value::String(goal.done.unwrap_or_default())),
                ("goal", reference),
                ("name", Value::String(goal.name)),
            ]);
            self.goal_writes(&stored.row, &args).ok()
        });
        match row(&stored.row) && again.is_some_and(|writes| self.is_kept(stored, &writes)) {
            true => Ok(()),
            false => Err(format!("a goal by `{}` that no press of the solver makes", stored.row)),
        }
    }

    /// The reading `solve.goals`: `{"goals": [...]}` with the rows of [`crate::tree`].
    pub fn solve_goals(&self, asked: &Value) -> Result<Value, Error> {
        if asked.as_object().is_none_or(|fields| !fields.is_empty()) {
            return none(code::ARGUMENT_FORM, "the goals of a solve take no argument");
        }
        Ok(self.lines.tree.goals(&self.tree_goals(), &self.undo))
    }
}
