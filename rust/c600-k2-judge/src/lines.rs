//! The lines of a solve (ADR-D01.15 and .16), counted from the journal and never through the program's own tree. This file
//! also says what the `target` of an action names, because the journal has one field for three kinds of number.
//!
//! - A line has the number of the action that opened it: 0, the action that began a solve, or the first one that left an
//!   older line. A step is an action that made turns, turned Jumble on or off, began a solve or opened a line, and it stays
//!   on its line for good.
//! - The way of a line leads from its last step back over the steps that each one follows.
//! - One line of each solve stands: the one that the solver took last, and from then on each that a turn after steps back
//!   opens from it.
//! - The state of a solve is that of the step on which the solver is, on whatever line, and not that of the line that
//!   stands. A reopened solve has the head of its last action, and [`TAKE`] moves nobody.
use super::*;
use history::writes;
use input::Input;
use std::collections::{BTreeMap, BTreeSet};

pub(crate) const OPEN: &str = "session.branch.open";
pub(crate) const SELECT: &str = "session.branch.select";
const NAME: &str = "session.branch.name";
const TAKE: &str = "session.branch.take";
const DROP: &str = "session.branch.drop";
/// What the name of a line's record begins with, and the provenance of such a record.
const PREFIX: &str = "branch/";
const PROVENANCE: &str = "session.branch";

/// Whether the row belongs to the lines, and the one kind that its actions have.
pub(crate) fn kind_of(row: &str) -> Option<&'static str> {
    match row {
        OPEN | SELECT => Some("branch"),
        NAME | TAKE | DROP => Some("workspace"),
        _ => None,
    }
}

/// What the field `target` of an action names. Nothing else reads that field, and the report gives each of the three a name
/// of its own, so that no number of a line or of a step is taken for an action that somebody took back.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Target {
    Nothing,
    /// The action that an undo takes back or a redo puts back.
    Action(u64),
    /// The line that [`TAKE`] takes over.
    Line(u64),
    /// The step to which [`SELECT`] goes, or after which [`OPEN`] begins a line.
    Step(u64),
}

impl Target {
    pub fn of(tx: &Value) -> Result<Self> {
        Ok(match (string(tx, "kind")?, string(tx, "row")?) {
            ("undo" | "redo", _) => Self::Action(nat(tx, "target")?),
            ("workspace", TAKE) => Self::Line(nat(tx, "target")?),
            ("branch", OPEN | SELECT) => Self::Step(nat(tx, "target")?),
            _ => {
                ensure(field(tx, "target")? == &Value::Null, "a target in an action that has none")?;
                Self::Nothing
            }
        })
    }

    /// The action that the undo or the redo `tx` names.
    pub fn action(tx: &Value) -> Result<u64> {
        match Self::of(tx)? {
            Self::Action(order) => Ok(order),
            _ => Err(bad("a step back or forward without its target")),
        }
    }

    /// The fields of the report's row.
    pub fn told(self) -> [(&'static str, Value); 3] {
        let only = |own: Option<u64>| own.map_or(Value::Null, int);
        [
            ("target", only(if let Self::Action(order) = self { Some(order) } else { None })),
            ("takes", only(if let Self::Line(line) = self { Some(line) } else { None })),
            ("goes", only(if let Self::Step(step) = self { Some(step) } else { None })),
        ]
    }
}

/// A line and a step on its way.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Place {
    line: u64,
    step: u64,
}

/// What an action of the history of moves is to the lines.
enum Act {
    /// A commit, a crossing, or an action that begins a solve.
    Step,
    /// A partial undo inside the commit `of`. It takes the place of that step.
    Kept { of: u64 },
    /// It leads to a step and is none itself: [`SELECT`], or the return to a checkpoint.
    Go { to: u64 },
    Open { at: u64 },
}

struct Step {
    /// The step that it follows. Of one that only leads to a step, that one.
    after: u64,
    goes: bool,
    line: u64,
    /// The action that began its solve.
    solve: u64,
    /// The head after it: itself, unless it made no node.
    node: u64,
    /// Where the solver was before and after it.
    from: Place,
    to: Place,
    /// Whether an undo of it leads back to the older line too. An undo of a turn stays on the line of the turn.
    moved: bool,
    /// The step whose turns it is: itself, or the one inside which a partial undo went back.
    of: u64,
}

struct Line {
    solve: u64,
    /// Its last step.
    head: u64,
}

/// A scramble that an action staged: the record that holds it and the digest of its word.
struct Staged {
    record: String,
    literal: String,
}

pub(crate) struct Lines {
    steps: BTreeMap<u64, Step>,
    lines: BTreeMap<u64, Line>,
    /// The line that stands in each solve.
    stands: BTreeMap<u64, u64>,
    hidden: BTreeSet<u64>,
    at: Place,
    /// The step on which the solver was from each action on that moved them.
    stood: BTreeMap<u64, u64>,
    /// The checkpoints: the action that saved each, the state and the solve.
    marks: Vec<(u64, String, u64)>,
    staged: BTreeMap<u64, Staged>,
    practice: bool,
    /// The last of the actions that made this practice copy.
    made: Option<u64>,
    /// The last action that was read.
    last: u64,
}

impl Default for Lines {
    fn default() -> Self {
        let at = Place { line: 0, step: 0 };
        let start = Step { after: 0, goes: false, line: 0, solve: 0, node: 0, from: at, to: at, moved: true, of: 0 };
        Self {
            steps: BTreeMap::from([(0, start)]),
            lines: BTreeMap::from([(0, Line { solve: 0, head: 0 })]),
            stands: BTreeMap::from([(0, 0)]),
            hidden: BTreeSet::new(),
            at,
            stood: BTreeMap::from([(0, 0)]),
            marks: Vec::new(),
            staged: BTreeMap::new(),
            practice: false,
            made: None,
            last: 0,
        }
    }
}

/// The payload of the write `write` and its provenance, or `None` where the record is gone.
fn stored(input: &Input, write: &Value) -> Result<Option<(Value, String)>> {
    let value = match field(write, "value")? {
        Value::Null => return Ok(None),
        value => value,
    };
    let whole = value.get("object").and_then(Value::as_str).map(|name| input.object(name)).transpose()?;
    let value = whole.as_ref().unwrap_or(value);
    Ok(Some((field(value, "payload")?.clone(), string(value, "provenance")?.to_owned())))
}

impl Lines {
    fn solve(&self) -> u64 {
        self.steps[&self.at.step].solve
    }

    fn standing(&self) -> u64 {
        self.stands[&self.solve()]
    }

    pub fn told(&self) -> Value {
        object([("line", int(self.at.line)), ("step", int(self.at.step)), ("stands", int(self.standing()))])
    }

    /// The step on which the solver was after the action `order`.
    fn after(&self, order: u64) -> u64 {
        *self.stood.range(..=order).next_back().expect("the start is there").1
    }

    fn resolved(&self, step: u64) -> u64 {
        self.steps.get(&step).filter(|found| found.goes).map_or(step, |found| found.after)
    }

    /// Whether the way of `line` leads over `step`. Each step follows one with a lower number.
    fn passes(&self, line: u64, step: u64) -> bool {
        let mut at = self.lines[&line].head;
        while at > step {
            at = self.steps[&at].after;
        }
        at == step
    }

    /// The steps on the way from `first` to `last`, both included, as a marked stretch has them. A partial undo stands for
    /// the step inside which it went back.
    pub fn stretch(&self, first: u64, last: u64) -> Result<Vec<u64>> {
        let astray = || bad("a stretch whose last step does not follow its first one");
        let (first, mut at) = (self.steps.get(&first).ok_or_else(astray)?.of, last);
        let solve = self.steps.get(&last).ok_or_else(astray)?.solve;
        let mut steps = vec![at];
        while self.steps[&at].of != first {
            let after = self.steps[&at].after;
            ensure(after < at && after >= first && self.steps[&after].solve == solve, "a stretch whose last step does not follow its first one")?;
            at = after;
            steps.push(at);
        }
        steps.reverse();
        Ok(steps)
    }

    /// Where the solver is after going to `to`: on their line if its way leads there, or on the one that stands, or on the
    /// one that holds the step, or on any other that is shown.
    fn going(&self, to: u64) -> Result<Place> {
        let step = self.resolved(to);
        let (held, solve) = (self.steps.get(&step).ok_or_else(|| bad("a move to an action that is no step"))?, self.solve());
        ensure(held.solve == solve, "a move to a step of another solve")?;
        let first = [self.at.line, self.standing()].into_iter().find(|&line| self.passes(line, step));
        let shown = |line: &u64| !self.hidden.contains(line);
        let own = Some(held.line).filter(shown);
        let mut others = self.lines.iter().filter(|(_, line)| line.solve == solve).map(|(&name, _)| name).filter(shown);
        let line = first.or(own).or_else(|| others.find(|&line| self.passes(line, step)));
        Ok(Place { line: line.ok_or_else(|| bad("a move to a step that only hidden lines have"))?, step })
    }

    /// The node to which [`SELECT`], or [`OPEN`] when it `opens`, leads with the step `asked`. A press can name no other step.
    pub fn leads_to(&self, asked: u64, opens: bool) -> Result<u64> {
        let is_step = asked <= self.last && self.steps.contains_key(&asked) && self.after(asked) == asked;
        ensure(is_step, "a move to an action that is no step")?;
        self.going(asked)?;
        ensure(self.made.is_none_or(|made| asked >= self.after(made)), "a move to before the start of the practice copy")?;
        ensure(opens || self.at.step != asked, "a move to the step on which the solver is already")?;
        Ok(self.steps[&asked].node)
    }

    /// The node of the checkpoint at which the return `node` stands, and `None` for any other node. The program's ways lead
    /// on from there and not over the return.
    pub fn mark_of(&self, node: u64) -> Option<u64> {
        let found = self.steps.get(&node).filter(|found| found.goes && found.node == node)?;
        Some(self.steps[&found.after].node)
    }

    /// Follows an action that stands in `history`, after which the head is the node `head`. A partial undo went back `inside`
    /// a commit, of which so many turns stay.
    pub fn follow(
        &mut self,
        input: &Input,
        index: &mut Index,
        tx: &Value,
        history: &str,
        (head, inside): (u64, Option<(u64, u64)>),
    ) -> Result<()> {
        let (order, kind, row) = (nat(tx, "order")?, string(tx, "kind")?, string(tx, "row")?);
        self.last = order;
        self.practice |= order == 1 && row == "session.practice";
        let made = self.practice && string(tx, "command")?.starts_with("start/") && field(tx, "caller")? == &text("shell");
        if made {
            self.made = Some(order);
        }
        if kind_of(row).is_some() {
            ensure(kind_of(row) == Some(kind), "a row of the lines as an action of another kind")?;
        }
        match Target::of(tx)? {
            Target::Action(gone) if history == "moves" => self.step_over(order, gone, kind == "undo"),
            Target::Action(_) => {}
            Target::Line(line) => self.take(tx, line)?,
            Target::Step(step) => {
                let act = if row == OPEN { Act::Open { at: step } } else { Act::Go { to: step } };
                self.make(order, self.solve(), act, head);
            }
            Target::Nothing if history == "moves" => {
                let word = matches!(kind, "commit" | "jumble_move" | "jumble_word");
                let begins = match row {
                    "session.new" | "session.reset" | "session.practice" | "file.log.import" => true,
                    "jumble.scramble" => word,
                    "session.undo.partial" | "session.checkpoint.restore" => false,
                    _ => word && self.scrambles(index, tx, kind, row, order)?,
                };
                let returns = word && row == "session.checkpoint.restore";
                let mark = if returns { self.mark(string(tx, "post")?) } else { None };
                let solve = match inside {
                    _ if begins => order,
                    // What began a solve and is taken back whole leads to the solve before it.
                    Some((of, 0)) if self.steps.get(&of).is_some_and(|step| step.solve == of) => {
                        self.steps[&self.steps[&of].from.step].solve
                    }
                    Some((of, _)) => self.steps.get(&of).map_or(self.solve(), |step| step.solve),
                    None => self.solve(),
                };
                let act = match (mark, inside) {
                    _ if begins || made => Act::Step,
                    (Some(saved), _) => Act::Go { to: self.after(saved) },
                    (None, Some((of, _))) => {
                        ensure(self.steps.contains_key(&of), "a partial undo of what is no step")?;
                        Act::Kept { of }
                    }
                    (None, None) => Act::Step,
                };
                // An older journal has records and locks among the moves, and those are no steps.
                if begins || made || word || matches!(kind, "crossing" | "exit") {
                    self.make(order, solve, act, head);
                }
            }
            Target::Nothing => {}
        }
        self.say(input, tx, row, order)?;
        if kind == "workspace" && row == "session.checkpoint.save" {
            self.marks.push((order, string(tx, "post")?.to_owned(), self.solve()));
        }
        self.stage(input, tx, kind, row, order)
    }

    fn make(&mut self, order: u64, solve: u64, act: Act, node: u64) {
        let from = self.at;
        let (goes, opens, begins) = (matches!(act, Act::Go { .. }), matches!(act, Act::Open { .. }), solve == order);
        // The place at which the action is made, and the step that it follows.
        let (base, after) = match act {
            Act::Go { to } | Act::Open { at: to } => (from, self.resolved(to)),
            Act::Kept { of } => {
                (if solve == self.solve() { from } else { self.steps[&of].from }, self.steps[&of].after)
            }
            Act::Step => (from, from.step),
        };
        let goes_on = !begins && !opens && self.lines[&base.line].head == base.step;
        let line = if goes || goes_on { base.line } else { order };
        if line == order {
            self.lines.insert(order, Line { solve, head: order });
            if begins || !opens && self.stands[&solve] == base.line {
                self.stands.insert(solve, order);
            }
        } else if !goes {
            self.lines.get_mut(&line).expect("a line").head = order;
        }
        let holder = Place { line: self.steps[&after].line, step: after };
        self.at = if goes { self.going(after).unwrap_or(holder) } else { Place { line, step: order } };
        let moved = goes || opens || begins || base != from;
        let of = if let Act::Kept { of } = act { of } else { order };
        self.steps.insert(order, Step { after, goes, line, solve, node, from, to: self.at, moved, of });
        self.stand(order);
    }

    /// Follows the action `by`, which took the action `order` back or put it back.
    fn step_over(&mut self, by: u64, order: u64, undo: bool) {
        let Some(step) = self.steps.get_mut(&order) else { return };
        if undo {
            step.to = self.at;
            self.at = if step.moved { step.from } else { Place { step: step.from.step, ..self.at } };
        } else {
            self.at = step.to;
        }
        self.stand(by);
    }

    /// The solver stands at their new place from the action `order` on. The line to which an action leads is shown again.
    fn stand(&mut self, order: u64) {
        self.stood.insert(order, self.at.step);
        self.hidden.remove(&self.at.line);
    }

    /// Whether `line` is one of the present solve.
    fn here(&self, line: u64) -> Result<()> {
        let found = self.lines.get(&line).ok_or_else(|| bad("no line of the solve has this number"))?;
        ensure(found.solve == self.solve(), "a line of another solve")
    }

    fn take(&mut self, tx: &Value, line: u64) -> Result<()> {
        self.here(line)?;
        ensure(!self.hidden.contains(&line), "a hidden line that was taken over")?;
        ensure(line != self.standing(), "a line that was taken over stands already")?;
        ensure(field(tx, "confirm")? == &Value::Bool(false), "confirm in the taking over of a line")?;
        ensure(writes(tx).next().is_none(), "a record in the taking over of a line")?;
        self.stands.insert(self.solve(), line);
        Ok(())
    }

    /// What the action writes of a line: its name, and whether it is hidden. Only the rows of the lines write that.
    fn say(&mut self, input: &Input, tx: &Value, row: &str, order: u64) -> Result<()> {
        for write in writes(tx) {
            let name = string(write, "name")?;
            let Some(number) = name.strip_prefix(PREFIX) else { continue };
            let Some((payload, provenance)) = stored(input, write)? else { continue };
            if provenance != PROVENANCE {
                ensure(!matches!(row, OPEN | NAME | DROP), "a line's record without its provenance")?;
                continue;
            }
            let line = number.parse::<u64>().ok().filter(|line| line.to_string() == number);
            let line = line.ok_or_else(|| bad("a line's record without its number"))?;
            let Some(&Value::Bool(dropped)) = payload.get("dropped") else { return Err(bad("a line's record that does not read")) };
            self.here(line)?;
            let keeps = line == self.at.line || self.stands.values().any(|&stands| stands == line);
            let hidden = self.hidden.contains(&line);
            ensure(
                match row {
                    OPEN => line == order && !dropped && payload.get("name").and_then(Value::as_str).is_some(),
                    NAME => dropped == hidden,
                    DROP => dropped != hidden && !(dropped && keeps),
                    _ => false,
                },
                "what was written of a line is not what its row writes",
            )?;
            if dropped {
                self.hidden.insert(line);
            } else {
                self.hidden.remove(&line);
            }
        }
        Ok(())
    }

    /// The newest checkpoint of this solve with the state `state`, by the action that saved it.
    fn mark(&self, state: &str) -> Option<u64> {
        let solve = self.solve();
        self.marks.iter().rev().find(|(_, kept, of)| kept == state && *of == solve).map(|(order, ..)| *order)
    }

    /// Whether the commit `tx` is a scramble that was staged and still stands where the program put it. That begins a solve.
    fn scrambles(&self, index: &mut Index, tx: &Value, kind: &str, row: &str, order: u64) -> Result<bool> {
        let jumbled = match (kind, row) {
            ("commit", "operation.execute") => false,
            ("jumble_word", "jumble.word.commit") => true,
            _ => return Ok(false),
        };
        let literal = string(tx, "literal")?;
        for (&at, staged) in self.staged.iter().filter(|(_, staged)| staged.literal == literal) {
            if (staged.record == JUMBLED || !jumbled) && index.standing(&staged.record, order)? == Some(at) {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// Remembers the scramble that the action staged.
    fn stage(&mut self, input: &Input, tx: &Value, kind: &str, row: &str, order: u64) -> Result<()> {
        let staging = matches!((kind, row), ("record" | "workspace", "session.scramble") | ("workspace", "jumble.scramble"));
        for write in writes(tx).filter(|_| staging) {
            let (record, Some((payload, _))) = (string(write, "name")?, stored(input, write)?) else { continue };
            let literal = if record == JUMBLED {
                payload.get("literal").and_then(Value::as_str).map(str::to_owned)
            } else {
                let part = payload.get("parts").and_then(|parts| parts.as_array()?.first());
                let part = part.filter(|part| part.get("scramble").is_some_and(|made| *made != Value::Null));
                let letter = |letter: &Value| letter.as_i64().and_then(|letter| i32::try_from(letter).ok());
                let letters = part.and_then(|part| part.get("letters")?.as_array()?.iter().map(letter).collect::<Option<Vec<_>>>());
                letters.map(|letters| labels_hash(&letters))
            };
            self.staged.extend(literal.map(|literal| (order, Staged { record: record.to_owned(), literal })));
        }
        Ok(())
    }
}

/// The record in which a jumbled scramble stands.
const JUMBLED: &str = "jumble/scramble";
