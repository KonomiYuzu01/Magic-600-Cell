//! The record of a solve (K2 SM-03, `session.completion`; draft).
//!
//! - [`CompletionRecordRef`] names what a record is of: the action that began a solve, 0 for the session's start, and one
//!   of its steps, or none for the solve itself. A number of an action is never used again.
//! - [`CommandLayer::solve_record`] reads the record from the journal and the notes. Nothing of it is kept in the journal,
//!   and no program gets it.
//!
//! ## The record
//!
//! What is not known is null and never a number: the facts of a solve that undo has taken off the line, a date whose note
//! is lost, and of an imported solve what was before the import.
//!
//! - `solve`, `practice`, `start` (`mixed`, `home` or null) and `puzzle` (`jumble-on` for a solve with Jumble on in it).
//! - `first` is the date of its beginning and `last` that of its last commit; `days` counts the days, in UTC, that have a
//!   commit. `commits` and `turns` count what the solver committed and what stands of it.
//! - `macros` are the [`MACROS`] macros in the most commits, `{"name", "times"}`: a commit of the macro, of a part of it,
//!   or of the draft whose phases name it.
//! - `complete` says whether every label is at home, and `entry` is the step that did it, or `solve` where none was moved.
//! - `finished` has the steps since which orbits stand finished, in their order, `{"entry", "utc", "orbits": [{"orbit",
//!   "pieces"}, ...]}`. The entry `solve` stands for the orbits that were never mixed in it. `unfinished` counts the other
//!   orbits.

use c600_kernel::completion::moments::SolveStart;

use super::*;

/// H-08's row that reads the record of a solve.
pub const COMPLETION_ROW: &str = "session.completion";
/// The most macros that a record names.
const MACROS: usize = 10;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CompletionRecordRef {
    pub solve: u64,
    pub entry: Option<u64>,
}

impl CompletionRecordRef {
    pub fn to_json(self) -> Value {
        json::object([("entry", or_null(self.entry.map(number))), ("solve", number(self.solve))])
    }

    /// Reads [`CompletionRecordRef::to_json`]'s form and no other.
    pub fn from_json(value: &Value) -> Option<CompletionRecordRef> {
        let nat = |value: &Value| u64::try_from(value.as_i64()?).ok();
        let entry = match value.get("entry")? {
            Value::Null => None,
            entry => Some(nat(entry)?),
        };
        let read = CompletionRecordRef { solve: nat(value.get("solve")?)?, entry };
        (read.to_json() == *value).then_some(read)
    }
}

/// Whether `id` is the row of this file, which no program invokes.
pub(super) fn row(id: &str) -> bool {
    id == COMPLETION_ROW
}

/// The macro in a word from `origin`, and the outer `None` where that is not known.
fn macro_in(origin: &Origin) -> Option<Option<&str>> {
    match origin {
        Origin::Macro { record, .. } => Some(record.strip_prefix(MACRO_PREFIX)),
        Origin::Part { from, .. } => macro_in(from),
        Origin::Way { from: Some(from), .. } => from.as_deref().and_then(macro_in),
        _ => Some(None),
    }
}

impl<S: Store> CommandLayer<S> {
    /// Refuses a solve that is not on the line and a step that no orbit of its solve is finished since.
    fn on_record(&self, at: CompletionRecordRef) -> Result<(), Error> {
        let finished = self.finished_in(at.solve);
        let stands = match at.entry {
            None => finished.is_some(),
            Some(entry) => entry > at.solve && finished.flatten().is_some_and(|rows| rows[1..].contains(&Some(entry))),
        };
        if stands {
            return Ok(());
        }
        Err(Error::new(code::REVISION_GONE, "no such solve, or no step of it that an orbit is finished since"))
    }

    /// The solver's commits that stand in the solve `solve`, each with how many of its turns stand, and whether Jumble was
    /// on in it.
    fn commits_in(&self, solve: u64) -> (BTreeMap<u64, usize>, bool) {
        let (mut commits, mut jumbled) = (BTreeMap::new(), false);
        for order in self.undo.iter().filter(|order| self.completion.solve_at(**order) == solve) {
            let Some(node) = self.nodes.get(order) else { continue };
            jumbled |= node.recipe.is_none() && node.exit.is_none();
            let turns = node.recipe.as_ref().map_or(node.twists.len(), Recipe::primitive_count);
            match node.partial {
                Some((entry, 0)) => drop(commits.remove(&entry)),
                Some((entry, keep)) => drop(commits.get_mut(&entry).map(|turns| *turns = keep)),
                None if turns > 0 && *order != solve => drop(commits.insert(*order, turns)),
                None => {}
            }
        }
        (commits, jumbled)
    }

    /// The macros in the most of these commits, and `None` when the word of one is not known.
    fn macros_in<'a>(&self, commits: impl Iterator<Item = &'a u64>) -> Option<Value> {
        let mut times: BTreeMap<String, u64> = BTreeMap::new();
        for order in commits {
            let names = match self.completion.macros.get(order) {
                Some(names) => names.clone(),
                None => macro_in(&self.origin_at(*order)?)?.map(str::to_owned).into_iter().collect(),
            };
            names.into_iter().for_each(|name| *times.entry(name).or_default() += 1);
        }
        let mut most: Vec<_> = times.into_iter().collect();
        most.sort_by_key(|(_, times)| std::cmp::Reverse(*times));
        let said = |(name, times): &(String, u64)| json::object([("name", text(name)), ("times", number(*times))]);
        Some(Value::Array(most.iter().take(MACROS).map(said).collect()))
    }

    /// The record of the solve that the action `solve` began, as the module says. A solve that never was, or that undo has
    /// taken off the line, is `KN2:stale.revision_gone`.
    pub fn solve_record(&self, solve: u64) -> Result<Value, Error> {
        self.on_record(CompletionRecordRef { solve, entry: None })?;
        let (kept, stands) = (&self.completion, self.finished_in(solve));
        let finished = stands.flatten();
        let imported = kept.imports.contains(&solve);
        let utc = |order: &u64| {
            let note = self.ledger.notes.get(order).filter(|_| !(imported && *order == solve))?;
            Some(note.utc.as_str())
        };
        let (mut steps, members) = (BTreeMap::<u64, Vec<Value>>::new(), self.orbit_members()?);
        for (orbit, since) in finished.iter().flat_map(|rows| &rows[1..]).enumerate() {
            if let Some(since) = since {
                let row = [("orbit", number(orbit as u64)), ("pieces", number(members[orbit].len() as u64))];
                steps.entry(solve.max(*since)).or_default().push(json::object(row));
            }
        }
        let left = finished.map(|rows| rows[1..].iter().filter(|since| since.is_none()).count() as u64);
        let complete = finished.map(|rows| rows.iter().all(Option::is_some));
        let done = finished.and_then(|rows| rows.iter().max()).filter(|_| complete == Some(true)).copied().flatten();

        let (commits, jumbled) = self.commits_in(solve);
        let whole = stands.is_some() && !imported;
        let count = |n: usize| or_null(whole.then(|| number(n as u64)));
        let days: Option<BTreeSet<_>> = commits.keys().map(|order| utc(order)?.get(..10)).collect();
        let days = days.filter(|_| whole).map(|days| number(days.len() as u64));
        let last = commits.keys().next_back().unwrap_or(&solve);
        let start = match kept.start_of(solve) {
            SolveStart::Mixed => text("mixed"),
            SolveStart::AtHome => text("home"),
            SolveStart::Unknown => Value::Null,
        };
        let puzzle = text(if jumbled { "jumble-on" } else { "jumble-off" });
        let steps = steps.iter().map(|(entry, orbits)| {
            let utc = or_null(utc(entry).map(text));
            json::object([("entry", number(*entry)), ("orbits", Value::Array(orbits.clone())), ("utc", utc)])
        });
        Ok(json::object([
            ("solve", number(solve)),
            ("puzzle", or_null(stands.map(|_| puzzle))),
            ("start", start),
            ("practice", Value::Bool(kept.practice)),
            ("first", or_null(utc(&solve).map(text))),
            ("last", or_null(utc(last).filter(|_| stands.is_some()).map(text))),
            ("days", or_null(days)),
            ("turns", count(commits.values().sum())),
            ("commits", count(commits.len())),
            ("macros", or_null(self.macros_in(commits.keys()).filter(|_| whole))),
            ("complete", or_null(complete.map(Value::Bool))),
            ("entry", or_null(done.map(|entry| number(solve.max(entry))))),
            ("finished", or_null(finished.map(|_| Value::Array(steps.collect())))),
            ("unfinished", or_null(left.map(number))),
        ]))
    }

    /// The check of the arguments of a row of this file, for its availability and before it is carried out.
    pub(super) fn check_solve_record(&self, id: &str, args: &Value) -> Result<(), Error> {
        match id {
            COMPLETION_ROW => {
                let at = args.get("completion").and_then(CompletionRecordRef::from_json);
                self.on_record(at.ok_or_else(|| Error::new(code::ARGUMENT_FORM, "a record is {\"solve\", \"entry\"}"))?)
            }
            _ => Ok(()),
        }
    }
}

fn number(n: u64) -> Value {
    Value::Int(n as i64)
}

fn text(s: &str) -> Value {
    Value::String(s.to_owned())
}

fn or_null(value: Option<Value>) -> Value {
    value.unwrap_or(Value::Null)
}
