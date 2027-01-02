//! The record of a solve and the solver's own words on it (K2 SM-03, `session.completion` and `solve.record.note`; draft).
//!
//! - [`CompletionRecordRef`] names what the record or the words are of: the action that began a solve, 0 for the
//!   session's start, and one of its steps, or none for the solve itself. A number of an action is never used again, so
//!   words stand on what they were written for, whatever is undone and made anew.
//! - [`CommandLayer::solve_record`] reads the record from the journal, the notes and the words. Nothing of it is kept in
//!   the journal, and no program gets it.
//! - The words are a text of at most [`WORDS_LENGTH`] characters in a record of their own, `solve-note/<solve>` or
//!   `solve-note/<solve>/<entry>`; an empty text takes them away. The write is no step of a history (undo `none`): an
//!   undoable one would drop the redo of the turns. The text before stays readable, so that it can be written again.
//! - Only the row writes them, from the solver. The provenance text binds the row, the record and the payload, as a macro's
//!   note does ([`super::macro_notes`]); a record of such a name from before the row stays as it is and is no words.
//!
//! ## The record
//!
//! What is not known is null and never a number: the facts of a solve that undo has taken off the line, a date whose note
//! is lost, and of an imported solve what was before the import.
//!
//! - `solve`, `practice`, `start` (`mixed`, `home` or null) and `puzzle` (`jumble-on` for a solve with Jumble on in it).
//! - `line` is the line of the solve that the record is of, as the tree names it ([`crate::tree`]): the one that stands,
//!   up to its end, or up to where the solver is while they are on it. While the solve is finished where the solver is, the
//!   record is of their own line, whatever stands. Everything else in the record is of this line, but for `tried`.
//! - `first` is the date of its beginning and `last` that of its last commit; `days` counts the days, in UTC, that have a
//!   commit. `commits` and `turns` count what the solver committed and what stands of it. `tried` counts the turns that
//!   only other lines of the solve have, the hidden ones among them; a turn that two of them share counts once.
//! - `macros` are the [`MACROS`] macros in the most commits, `{"name", "times"}`: a commit of the macro, of a part of it,
//!   or of the draft whose phases name it. `macros_omitted` counts the others, and is 0 when all are listed.
//! - `complete` says whether every label is at home, and `entry` is the step that did it, or `solve` where none was moved.
//! - `finished_on` is null, or `{"line", "name", "entry", "utc"}` while the line of the record is not finished and another one
//!   stands finished at its end: neither the one that counts nor the one where the solver is, where what is undone stands
//!   nowhere. `name` is null without one of the solver's, and `entry` is the step that did it, with its date. Of several it is
//!   the one that was finished first, and a hidden one only when all of them are. Null says nothing of a line whose facts are
//!   not known.
//! - `finished` has the steps since which orbits stand finished, in their order, `{"entry", "utc", "orbits": [{"orbit",
//!   "pieces"}, ...], "words"}`. The entry `solve` stands for the orbits that were never mixed in it. `unfinished` counts
//!   the other orbits.
//! - `words` are null, or `{"text", "version", "earlier": null | {"text", "version"}}`, with an empty text for words that
//!   were taken away. `elsewhere` has the words on steps that finish nothing now, `{"entry", "utc", "words"}`.
//! - `file` is the name to propose for a file of the record ([`super::record_file`]).

use c600_kernel::completion::moments::SolveStart;

use super::*;
use crate::tree::Place;

/// H-08's row that reads the record of a solve.
pub const COMPLETION_ROW: &str = "session.completion";
/// H-08's row that keeps the solver's words on one.
pub const SOLVE_NOTE_ROW: &str = "solve.record.note";
pub const SOLVE_NOTE_PREFIX: &str = "solve-note/";
/// The most characters of the words, line ends among them.
pub const WORDS_LENGTH: usize = 2_000;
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

    pub(super) fn record(self) -> String {
        let entry = self.entry.map_or_else(String::new, |entry| format!("/{entry}"));
        format!("{SOLVE_NOTE_PREFIX}{}{entry}", self.solve)
    }

    fn of_record(name: &str) -> Option<CompletionRecordRef> {
        let of = name.strip_prefix(SOLVE_NOTE_PREFIX)?;
        let (solve, entry) = of.split_once('/').map_or((of, None), |(solve, entry)| (solve, Some(entry)));
        let entry = entry.map(str::parse).transpose().ok()?;
        Some(CompletionRecordRef { solve: solve.parse().ok()?, entry }).filter(|read| read.record() == name)
    }
}

/// Whether `id` is a row of this file, which no program invokes.
pub(super) fn row(id: &str) -> bool {
    id == COMPLETION_ROW || id == SOLVE_NOTE_ROW
}

/// The value of the record `name` that holds the words `said`.
fn value(name: &str, said: &str) -> RecordValue {
    let payload = json::object([("text", text(said))]);
    let provenance = format!("{SOLVE_NOTE_ROW}/{name}/{}", digest(&payload));
    RecordValue { payload, provenance }
}

/// The words that the row wrote as `held` of the record `name`, and `None` for anything else.
pub(super) fn read(name: &str, held: &RecordValue) -> Option<String> {
    CompletionRecordRef::of_record(name)?;
    let said = held.payload.get("text")?.as_str().filter(|said| said.chars().count() <= WORDS_LENGTH)?;
    (value(name, said) == *held).then(|| said.to_owned())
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

/// Counts how often this thread read the whole line of a session, for the test that the page of a day reads it once. It
/// exists only in builds with debug assertions or the `test-hooks` feature.
#[cfg(any(debug_assertions, feature = "test-hooks"))]
#[doc(hidden)]
pub mod probe {
    use std::cell::Cell;

    thread_local! {
        static LINES: Cell<u64> = const { Cell::new(0) };
    }

    pub(super) fn read() {
        LINES.with(|count| count.set(count.get() + 1));
    }

    /// The lines that this thread has read.
    pub fn lines() -> u64 {
        LINES.with(Cell::get)
    }
}

/// The step of the solve `solve` that finished the last of the centres and the orbits `rows`, where all of them are. One that
/// begins with everything at home is no completion.
fn completed(solve: u64, rows: &[Option<u64>]) -> Option<u64> {
    rows.iter().copied().min()??;
    rows.iter().copied().max()?.filter(|last| *last > solve)
}

/// The place that a record counts to, and the centres and the orbits 0 to 34 as they stand finished there, when known.
pub(super) struct Counted {
    pub at: Place,
    pub finished: Option<Vec<Option<u64>>>,
}

impl<S: Store> CommandLayer<S> {
    /// The words of the record `name`, their version and the text before them.
    pub(super) fn words(&self, name: &str) -> Option<Value> {
        let held = self.records.get(name)?;
        let said = read(name, held.value.as_ref()?)?;
        let earlier = self
            .completion
            .earlier
            .get(name)
            .map(|earlier| json::object([("text", text(earlier)), ("version", number(held.version - 1))]));
        let fields = [("earlier", or_null(earlier)), ("text", text(&said)), ("version", number(held.version))];
        Some(json::object(fields))
    }

    /// Refuses a solve that is not on the line and a step that no orbit of its solve is finished since, unless words
    /// stand on it: those can always be read, changed and taken away.
    pub(super) fn on_record(&self, at: CompletionRecordRef) -> Result<(), Error> {
        let worded = at.entry.is_none() && !self.worded(at.solve).is_empty();
        if worded || self.count_of(at).is_some() || self.words(&at.record()).is_some() {
            return Ok(());
        }
        Err(Error::new(code::REVISION_GONE, "no such solve, or no step of it that an orbit is finished since"))
    }

    /// What the record of the solve `at.solve` is of, or the one of its step `at.entry`. `None` for a solve that is not on the
    /// line, and for a step that no orbit is finished since, neither there nor where the solver is.
    pub(super) fn count_of(&self, at: CompletionRecordRef) -> Option<Counted> {
        let (tree, solve) = (&self.lines.tree, at.solve);
        let here = Counted { finished: self.finished_in(solve)?.cloned(), at: tree.place_in(solve)? };
        let stands = tree.stands_in(solve)?;
        let complete = here.finished.as_ref().is_some_and(|rows| completed(solve, rows).is_some());
        let (first, second) = if complete || here.at.line == stands.line {
            (here, None)
        } else {
            (Counted { finished: self.completion.stood_at(stands.step), at: stands }, Some(here))
        };
        let Some(entry) = at.entry else { return Some(first) };
        let finishes = |of: &Counted| of.finished.as_ref().is_some_and(|rows| rows[1..].contains(&Some(entry)));
        [Some(first), second].into_iter().flatten().find(|of| entry > solve && finishes(of))
    }

    /// The line of the solve `solve` that stands finished beside the one that counts and the one where the solver is, as the
    /// record names it.
    fn finished_on(&self, solve: u64) -> Option<Value> {
        let tree = &self.lines.tree;
        let own = [tree.stands_in(solve)?.line, tree.place_in(solve)?.line];
        let others = tree.heads_in(solve).filter(|at| !own.contains(&at.line));
        let finished = others.filter_map(|at| {
            let entry = completed(solve, &self.completion.stood_at(at.step)?)?;
            Some((tree.dropped(at.line), entry, at.line))
        });
        let (_, entry, line) = finished.min()?;
        Some(json::object([
            ("entry", number(entry)),
            ("line", number(line)),
            ("name", or_null(tree.name(line).map(text))),
            ("utc", or_null(self.utc_of(solve, entry).map(text))),
        ]))
    }

    /// How the solver's solve stands, for who has to say it without the solve (K2 P3.30): `{"finished", "line", "name", "after"}`, or
    /// `None` while that is not known. Finished is a solve that began mixed and has every label at home where its record stands, and
    /// one that stands finished on another line: then `line` is that one, `name` the solver's name of it, and `after` the step at
    /// which it leaves another line. All three are null otherwise.
    pub fn stands_finished(&self) -> Option<Value> {
        let tree = &self.lines.tree;
        let read = self.solve_record(tree.solve()).ok()?;
        let (complete, on) = (read.get("complete")?, read.get("finished_on")?);
        let line = on.get("line").and_then(Value::as_i64).and_then(|line| u64::try_from(line).ok());
        let here = *complete == Value::Bool(true) && read.get("start") == Some(&text("mixed"));
        if *complete == Value::Null && line.is_none() {
            return None;
        }
        Some(json::object([
            ("finished", Value::Bool(here || line.is_some())),
            ("line", or_null(line.map(number))),
            ("name", on.get("name").cloned().unwrap_or(Value::Null)),
            ("after", or_null(line.and_then(|line| tree.leaves(line)).map(number))),
        ]))
    }

    /// When the action `order` of the solve `solve` was made: of an import its note says nothing of the solve.
    pub(super) fn utc_of(&self, solve: u64, order: u64) -> Option<&str> {
        let imported = order == solve && self.completion.imports.contains(&solve);
        self.ledger.notes.get(&order).filter(|_| !imported).map(|note| note.utc.as_str())
    }

    /// The steps of the solve `solve` that have words.
    pub(super) fn worded(&self, solve: u64) -> BTreeSet<u64> {
        let steps = self.records.keys().filter_map(|name| Some((name, CompletionRecordRef::of_record(name)?)));
        let own = steps.filter(|(name, at)| at.solve == solve && self.words(name).is_some());
        own.filter_map(|(_, at)| at.entry).collect()
    }

    /// The steps that lead to the head: neither the state that the session began with, nor what made a practice copy. A return
    /// is no step: its mark's entry follows.
    pub(super) fn line(&self) -> Vec<u64> {
        #[cfg(any(debug_assertions, feature = "test-hooks"))]
        probe::read();
        let next = |node: &u64| match self.marks.of(*node) {
            Some(mark) => Some(mark.entry),
            None => (*node != 0).then(|| self.nodes[node].parent),
        };
        let start = self.practice_start();
        let steps = std::iter::successors(Some(self.head), next);
        let step = |node: &u64| *node != 0 && self.marks.of(*node).is_none() && !start.contains(node);
        let mut line: Vec<u64> = steps.filter(step).collect();
        line.reverse();
        line
    }

    /// The solver's commits that stand in the solve `solve`, each with how many of its turns stand, and whether Jumble was
    /// on in it.
    pub(super) fn commits_in(&self, solve: u64) -> (BTreeMap<u64, usize>, bool) {
        let line = self.line();
        self.commits_of(solve, line.iter().filter(|order| self.lines.tree.solve_of(**order) == Some(solve)))
    }

    /// [`CommandLayer::commits_in`] of the steps of the line that lie in the solve, for who has read the line already.
    pub(super) fn commits_of<'a>(
        &self,
        solve: u64,
        steps: impl Iterator<Item = &'a u64>,
    ) -> (BTreeMap<u64, usize>, bool) {
        let (mut commits, mut jumbled) = (BTreeMap::new(), false);
        for order in steps {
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

    /// The macros in the most of these commits and how many others there are, and `None` when the word of one is not known.
    pub(super) fn macros_in<'a>(&self, commits: impl Iterator<Item = &'a u64>, named: bool) -> Option<(Value, u64)> {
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
        let said = |(name, times): &(String, u64)| match named {
            true => json::object([("name", text(name)), ("times", number(*times))]),
            false => json::object([("times", number(*times))]),
        };
        let omitted = most.len().saturating_sub(MACROS) as u64;
        Some((Value::Array(most.iter().take(MACROS).map(said).collect()), omitted))
    }

    /// What the solver did in the commits `made`, all that the line has after the action `after`, and the turns that were
    /// `tried` on other lines meanwhile, with the names of the macros where they are `named`. Of an imported solve what was
    /// before the import is not known.
    pub(super) fn work(
        &self,
        solve: u64,
        after: u64,
        made: &BTreeMap<u64, u64>,
        tried: u64,
        named: bool,
    ) -> [(&str, Value); 6] {
        let known = self.finished_in(solve).is_some() && !(after == solve && self.completion.imports.contains(&solve));
        let (macros, omitted) = self.macros_in(made.keys(), named).unzip();
        let days: Option<BTreeSet<_>> = made.keys().map(|order| self.utc_of(solve, *order)?.get(..10)).collect();
        [
            ("days", days.map(|days| number(days.len() as u64))),
            ("turns", Some(number(made.values().sum()))),
            ("tried", Some(number(tried))),
            ("commits", Some(number(made.len() as u64))),
            ("macros", macros),
            ("macros_omitted", omitted.map(number)),
        ]
        .map(|(name, value)| (name, or_null(value.filter(|_| known))))
    }

    /// The record of the solve that the action `solve` began, as the module says. A solve that never was, or that undo has
    /// taken off the line and that has no words, is `KN2:stale.revision_gone`.
    pub fn solve_record(&self, solve: u64) -> Result<Value, Error> {
        let of = |entry| CompletionRecordRef { solve, entry }.record();
        self.on_record(CompletionRecordRef { solve, entry: None })?;
        let (kept, stands) = (&self.completion, self.count_of(CompletionRecordRef { solve, entry: None }));
        let finished = stands.as_ref().and_then(|of| of.finished.as_ref());
        let utc = |order: &u64| self.utc_of(solve, *order);
        let step = |entry: &u64, fields: Option<(&str, Value)>| {
            let words = or_null(self.words(&of(Some(*entry))));
            let own = [("entry", number(*entry)), ("utc", or_null(utc(entry).map(text))), ("words", words)];
            Value::Object(own.into_iter().chain(fields).map(|(key, value)| (key.to_owned(), value)).collect())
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
        let own = finished.is_some_and(|rows| completed(solve, rows).is_some());
        let other = stands.as_ref().filter(|_| !own).and_then(|_| self.finished_on(solve));
        let elsewhere = self.worded(solve).into_iter().filter(|entry| !steps.contains_key(entry));
        let elsewhere = elsewhere.map(|entry| step(&entry, None)).collect();

        let counts = stands.as_ref().map(|of| self.lines.tree.counts(of.at)).unwrap_or_default();
        let mut way = stands.as_ref().map(|of| self.lines.tree.way_to(of.at.step)).unwrap_or_default();
        let start = self.practice_start();
        way.retain(|step| *step != 0 && !start.contains(step));
        let jumbled = way.iter().filter_map(|step| self.nodes.get(step));
        let jumbled = jumbled.into_iter().any(|node| node.recipe.is_none() && node.exit.is_none());
        let last = utc(counts.made.keys().next_back().unwrap_or(&solve)).filter(|_| stands.is_some());
        let start = match kept.start_of(solve) {
            SolveStart::Mixed => text("mixed"),
            SolveStart::AtHome => text("home"),
            SolveStart::Unknown => Value::Null,
        };
        let puzzle = text(if jumbled { "jumble-on" } else { "jumble-off" });
        let steps = steps.iter().map(|(entry, orbits)| step(entry, Some(("orbits", Value::Array(orbits.clone())))));
        let read = [
            ("solve", number(solve)),
            ("line", or_null(stands.as_ref().map(|of| number(of.at.line)))),
            ("puzzle", or_null(stands.as_ref().map(|_| puzzle))),
            ("start", start),
            ("practice", Value::Bool(kept.practice)),
            ("first", or_null(utc(&solve).map(text))),
            ("last", or_null(last.map(text))),
            ("complete", or_null(complete.map(Value::Bool))),
            ("entry", or_null(done.map(|entry| number(solve.max(entry))))),
            ("finished_on", or_null(other)),
            ("finished", or_null(finished.map(|_| Value::Array(steps.collect())))),
            ("unfinished", or_null(left.map(number))),
            ("words", or_null(self.words(&of(None)))),
            ("elsewhere", Value::Array(elsewhere)),
            ("file", text(&super::record_file::file_name(last))),
        ];
        let work = self.work(solve, solve, &counts.made, counts.tried.values().sum(), true);
        Ok(Value::Object(read.into_iter().chain(work).map(|(name, value)| (name.to_owned(), value)).collect()))
    }

    /// The check of the arguments of a row of this file, for its availability and before it is carried out.
    pub(super) fn check_solve_record(&self, id: &str, args: &Value) -> Result<(), Error> {
        match id {
            COMPLETION_ROW => {
                let at = args.get("completion").and_then(CompletionRecordRef::from_json);
                self.on_record(at.ok_or_else(|| Error::new(code::ARGUMENT_FORM, "a record is {\"solve\", \"entry\"}"))?)
            }
            SOLVE_NOTE_ROW => self.said(args).map(|_| ()),
            crate::documents::RECORD_FILE_ROW => self.filed(args).map(|_| ()),
            _ => Ok(()),
        }
    }

    /// The write of the words in `args`. One that changes nothing is refused: it would lose the text before.
    fn said(&self, args: &Value) -> Result<RecordWrite, Error> {
        let at = args.get("record").and_then(CompletionRecordRef::from_json);
        let said = args.get("text").and_then(Value::as_str).filter(|said| said.chars().count() <= WORDS_LENGTH);
        let (Some(at), Some(said)) = (at, said) else {
            let detail = format!("words are a text of at most {WORDS_LENGTH} characters on {{\"solve\", \"entry\"}}");
            return Err(Error::new(code::ARGUMENT_FORM, detail));
        };
        self.on_record(at)?;
        let name = at.record();
        let before = self.record(&name).and_then(|held| read(&name, held)).unwrap_or_default();
        if before == said {
            return Err(Error::new(code::NAMED_OBJECT_INVALID, "these words stand there already"));
        }
        Ok(RecordWrite { value: Some(value(&name, said)), name })
    }

    /// The result of a write to the record `name`: the version before it, which says nothing of the words.
    pub(super) fn version_before(&self, name: &str) -> String {
        let version = self.records.get(name).map_or(0, |held| held.version);
        digest(&json::object([("record", text(name)), ("version", number(version))]))
    }

    /// `solve.record.note {record, text}`: one durable write that no undo or redo reaches.
    pub(super) fn write_solve_note(
        &mut self,
        caller: &Caller,
        invocation: &Invocation,
        request: &str,
    ) -> Result<(Option<u64>, Status), Error> {
        let write = self.said(&invocation.args)?;
        let result = self.version_before(&write.name);
        let writes = self.checked_writes(SOLVE_NOTE_ROW, &result, Cow::Owned(vec![write]))?;
        let job = self.next_job();
        let adoption = self.workspace_adoption(Meta::of(caller, invocation, request), job, writes, None);
        self.transact(adoption)
    }

    /// Whether a stored action under the row, or one that writes words, is one that the solver's press made. What the
    /// words are on was judged by the press: a replay asks only that it was there before them.
    pub(super) fn replay_solve_note(&self, stored: &Transaction) -> Result<(), String> {
        let words = |write: &RecordWrite| write.value.as_ref().is_some_and(|value| read(&write.name, value).is_some());
        if stored.row != SOLVE_NOTE_ROW && !stored.record.iter().chain(&stored.records).any(words) {
            return Ok(());
        }
        let before = |at: CompletionRecordRef| at.solve.max(at.entry.unwrap_or(0)) < stored.order;
        let made = stored.row == SOLVE_NOTE_ROW
            && stored.kind == TransactionKind::Workspace
            && matches!(stored.caller, Caller::Shell)
            && !stored.confirm
            && stored.budget.is_none()
            && matches!(&*stored.records, [write] if words(write)
                && CompletionRecordRef::of_record(&write.name).is_some_and(before)
                && stored.result.as_ref() == Some(&self.version_before(&write.name)));
        made.then_some(())
            .ok_or_else(|| format!("words on a record by `{}` that no press of the solver makes", stored.row))
    }
}

pub(super) fn number(n: u64) -> Value {
    Value::Int(n as i64)
}

pub(super) fn text(s: &str) -> Value {
    Value::String(s.to_owned())
}

pub(super) fn or_null(value: Option<Value>) -> Value {
    value.unwrap_or(Value::Null)
}
