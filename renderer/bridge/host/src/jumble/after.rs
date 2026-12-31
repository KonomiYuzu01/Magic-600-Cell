//! What the window's gauges ask, and the rows of a repair list that the solver puts side by side (K2 package P8-H;
//! ADR-D02.22, .5, .32 and .33).
//!
//! - `after` says what stands now and what would stand after a word: N, the blocked caps, the pieces across one named cap
//!   and the pieces by height. It tries the word on a copy, with the readers that the preview of a menu word uses.
//! - `trend` says N and the pieces by height after each commit since Jumble went on. No journal holds them, so a worker
//!   walks back from the head, one undone turn after another, and keeps them in memory by the digest of the state. What is
//!   not known yet is `null`.
//!
//! Both have one worker beside that of the five other questions, so neither side stops the other. An `after` goes ahead of
//! the trend, which later goes on where it was. No answer compares two words or says which of them is better, and nothing
//! here changes the solve, its journal or its preview.

use std::collections::{HashMap, VecDeque};
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use c600_command::code::ARGUMENT_FORM;
use c600_command::journal::event_order;
use c600_command::store::{Transaction, TransactionKind};
use c600_jumble::codes::{ROTATION_REQUEST_MALFORMED, WORD_BLOCKED_PREFIX};
use c600_jumble::model::POLES;
use c600_jumble::observe::cuts::{counts_until, standing_until, Counts, Standing};
use c600_jumble::q5::{identity4, transpose};
use c600_jumble::rotation;
use c600_jumble::state::{Cancel, Halt, State, Status};
use c600_jumble::twist::Twist;
use c600_jumble::Context as Exact;
use c600_kernel::json::{self, Value};
use c600_session::command_store::HistoryReader;

use super::{Outcome, Page, Payload, Present, QueryKey, QueryKind, Run, WorkKey};

/// The answers to `after` that are kept: those of the three rows that stand side by side, and that of the one preview that
/// stands in the views.
const ANSWERS: usize = 4;
/// A word that none of the last so many questions named is not waited for any more.
const RECENT: usize = 8;
/// How many actions of the journal are read before others may have it.
const READ_AT_ONCE: usize = 256;

/// The refusal that only these questions have.
pub(super) const JUMBLE_OFF: &str = "m6h:jumble.off";

/// What stands now and after a word.
pub(crate) struct Numbers {
    now: Arc<Standing>,
    then: Arc<Standing>,
    /// The named cap and how many pieces lie across its cut, now and then.
    cap: Option<(u32, usize, usize)>,
    /// The digest of the state that the word was tried on.
    head: String,
}

/// What a worker takes along beside the head's state.
#[derive(Default)]
pub(super) struct Given {
    /// What stands at the head and after the word, when an earlier answer says it: the solver may only have named
    /// another cap.
    now: Option<Arc<Standing>>,
    then: Option<Arc<Standing>>,
    trend: Option<Way>,
}

/// The way back from the head, for the trend.
struct Way {
    journal: HistoryReader,
    /// The newest action when the question was asked.
    newest: u64,
    /// The commit whose state is the head.
    head: u64,
    line: Arc<Mutex<Line>>,
}

/// N and the heights after each commit since Jumble went on, as far as they are known.
#[derive(Default)]
struct Line {
    /// The counts by the digest of the state.
    known: HashMap<String, Counts>,
    /// The commits up to a head, ascending: each commit's number and the digest of the state after it.
    steps: Option<(u64, Vec<(u64, String)>)>,
    reached: Option<Reached>,
}

/// Where the walk back stopped: at `state`, which is the state after the commit `step` less its last `undone` turns.
struct Reached {
    step: u64,
    undone: usize,
    state: State,
}

fn open(line: &Mutex<Line>) -> MutexGuard<'_, Line> {
    line.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The two questions' worker, their answers and what they remember, all for one opening of one solve.
#[derive(Default)]
pub(super) struct Gauges {
    run: Option<Run>,
    recent: VecDeque<WorkKey>,
    /// The kept answers to `after`, the one that was asked for last at the end.
    answers: VecDeque<(WorkKey, Outcome)>,
    /// How the walk back from a head ended.
    walked: Option<(WorkKey, Outcome)>,
    line: Arc<Mutex<Line>>,
}

impl Gauges {
    /// Drops what belongs to another head than the present one, and takes in what the worker has.
    pub(super) fn land(&mut self, present: Option<&Present>) {
        let present = present.filter(|present| present.jumble);
        let here = |key: &WorkKey| {
            present
                .is_some_and(|now| now.key == key.head && (key.query.event.is_none() || key.query.event == now.event))
        };
        self.recent.retain(here);
        self.answers.retain(|(key, _)| here(key));
        self.walked.take_if(|(key, _)| !here(key));
        let Some(run) = &mut self.run else { return };
        let trend = run.key.query.kind == QueryKind::Trend;
        let wanted = here(&run.key) && (trend || self.recent.contains(&run.key));
        if !wanted {
            run.cancel.store(true, Ordering::Relaxed);
        }
        if run.ended() {
            let (key, ended) = (run.key.clone(), run.take().filter(|_| wanted));
            self.run = None;
            if let Some(outcome) = ended {
                self.keep(key, outcome);
            }
        }
    }

    fn keep(&mut self, key: WorkKey, outcome: Outcome) {
        if key.query.kind == QueryKind::Trend {
            self.walked = Some((key, outcome));
            return;
        }
        self.answers.push_back((key, outcome));
        while self.answers.len() > ANSWERS {
            self.answers.pop_front();
        }
    }

    /// Notes the question `key`, whose answer is then the newest of those that are kept, and says whether its work starts
    /// now. Only a question starts work.
    pub(super) fn starts(&mut self, key: &WorkKey) -> bool {
        let kept = self.answers.iter().position(|(kept, _)| kept == key);
        let kept = kept.and_then(|at| self.answers.remove(at));
        self.answers.extend(kept);
        self.recent.push_back(key.clone());
        while self.recent.len() > RECENT {
            self.recent.pop_front();
        }
        let waits = |key: &WorkKey| key.query.kind == QueryKind::After && self.answer(key).is_none();
        match (&self.run, key.query.kind) {
            (Some(run), _) => {
                if waits(key) && run.key.query.kind == QueryKind::Trend {
                    run.cancel.store(true, Ordering::Relaxed);
                }
                false
            }
            (None, QueryKind::Trend) => self.walked.is_none() && !self.recent.iter().any(waits),
            (None, _) => waits(key),
        }
    }

    /// What the worker of `key` takes along: `journal` gives the reader and its newest action.
    pub(super) fn given(&self, key: &WorkKey, journal: impl FnOnce() -> Option<(HistoryReader, u64)>) -> Option<Given> {
        if key.query.kind == QueryKind::After {
            let said = |same: &dyn Fn(&WorkKey) -> bool| {
                self.answers.iter().find_map(|(row, outcome)| match outcome {
                    Outcome::Complete(Payload::After(numbers)) if row.head == key.head && same(row) => Some(numbers),
                    _ => None,
                })
            };
            let now = said(&|_| true).map(|numbers| numbers.now.clone());
            let then = said(&|row| row.query.letters == key.query.letters).map(|numbers| numbers.then.clone());
            return Some(Given { now, then, trend: None });
        }
        let head = event_order(key.query.event.as_deref()?)?;
        let (journal, newest) = journal()?;
        Some(Given { now: None, then: None, trend: Some(Way { journal, newest, head, line: self.line.clone() }) })
    }

    pub(super) fn started(&mut self, key: WorkKey, run: std::io::Result<Run>) {
        match run {
            Ok(run) => self.run = Some(run),
            Err(why) => self.keep(key, Outcome::Failed(format!("worker did not start: {why}"))),
        }
    }

    /// The solver does not want the answer to `query` any more.
    pub(super) fn forget(&mut self, query: &QueryKey) {
        self.recent.retain(|key| key.query != *query);
        if let Some(run) = self.run.as_ref().filter(|run| run.key.query == *query) {
            run.cancel.store(true, Ordering::Relaxed);
        }
    }

    /// The kept answer to an `after`.
    pub(super) fn answer(&self, key: &WorkKey) -> Option<&Outcome> {
        self.answers.iter().find(|(kept, _)| kept == key).map(|(_, outcome)| outcome)
    }

    /// A page of the trend: the state of the answer, its result and what went wrong. A page is whole when it has every
    /// step's numbers.
    pub(super) fn trend(&self, key: &WorkKey, page: Page) -> (&'static str, String, Value) {
        if let Some((_, Outcome::Failed(why))) = &self.walked {
            return ("failed", "null".to_owned(), Value::String(why.clone()));
        }
        let (line, head) = (open(&self.line), key.query.event.as_deref().and_then(event_order));
        let Some((_, steps)) = line.steps.as_ref().filter(|(at, _)| Some(*at) == head) else {
            return ("pending", "null".to_owned(), Value::Null);
        };
        let from = steps.partition_point(|(step, _)| page.after.is_some_and(|after| *step <= after));
        let shown = &steps[from..steps.len().min(from + page.limit)];
        let (mut rows, mut whole) = (Vec::with_capacity(shown.len()), true);
        for (step, digest) in shown {
            let known = line.known.get(digest);
            whole &= known.is_some();
            let (n, heights) = known.map_or((Value::Null, Value::Null), |counts| {
                let mut heights = up_to_6(counts).to_vec();
                heights.push(counts.above_6());
                (Value::Int(counts.n), ints(heights))
            });
            rows.push(Value::Array(vec![Value::Int(*step as i64), n, heights]));
        }
        let more = from + shown.len() < steps.len();
        let next = shown.last().filter(|_| more).map_or(Value::Null, |(step, _)| Value::Int(*step as i64));
        let result = json::object([
            ("kind", Value::String("trend".to_owned())),
            ("steps", Value::Array(rows)),
            ("next", next),
            ("head", Value::String(key.head.digest.clone())),
        ]);
        (if whole { "complete" } else { "pending" }, result.canonical(), Value::Null)
    }
}

/// The pieces at the heights 2, 4 and 6.
fn up_to_6(counts: &Counts) -> [i64; 3] {
    [2, 4, 6].map(|height| counts.heights.get(&height).copied().unwrap_or(0))
}

fn ints<T: Into<i64>>(list: impl IntoIterator<Item = T>) -> Value {
    Value::Array(list.into_iter().map(|n| Value::Int(n.into())).collect())
}

impl Numbers {
    pub(super) fn json(&self) -> Value {
        let count = |n: usize| Value::Int(n as i64);
        let both = |of: &dyn Fn(&Counts) -> Value| {
            json::object([("now", of(&self.now.counts)), ("then", of(&self.then.counts))])
        };
        let (blocked, then) = (self.now.blocked(), self.then.blocked());
        let stay = blocked.iter().copied().filter(|cap| then.binary_search(cap).is_ok());
        json::object([
            ("kind", Value::String("after".to_owned())),
            ("n", both(&|counts| Value::Int(counts.n))),
            (
                "blocked",
                json::object([("now", count(blocked.len())), ("then", count(then.len())), ("stay", ints(stay))]),
            ),
            (
                "cap",
                self.cap.map_or(Value::Null, |(id, now, then)| {
                    json::object([("id", Value::Int(i64::from(id))), ("now", count(now)), ("then", count(then))])
                }),
            ),
            ("heights", both(&|counts| ints(up_to_6(counts)))),
            ("above_6", both(&|counts| Value::Int(counts.above_6()))),
            ("largest", both(&|counts| counts.largest_above_6().map_or(Value::Null, Value::Int))),
            ("head", Value::String(self.head.clone())),
        ])
    }
}

fn refused(code: &str, message: String) -> Outcome {
    Outcome::Refused { code: code.to_owned(), message }
}

/// The turns of a word as the preview of a menu word takes it, or why it is none.
fn word(exact: &Exact, state: &State, letters: &[Value], cancel: Cancel) -> Result<Result<Vec<Twist>, Outcome>, Halt> {
    if letters.is_empty() {
        return Ok(Err(refused(ARGUMENT_FORM, "The word is empty. Name at least one turn.".to_owned())));
    }
    let mut word = Vec::with_capacity(letters.len());
    for (at, letter) in (1..).zip(letters) {
        cancel.check()?;
        let fields = |part: Option<&Value>| part.and_then(Value::as_object).map(|fields| fields.len());
        if fields(Some(letter)) != Some(2) || letter.get("cap").is_none() || letter.get("letter").is_none() {
            let why = format!("Turn {at} of the word is not a cap with a letter of the twist menu.");
            return Ok(Err(refused(ARGUMENT_FORM, why)));
        }
        // The reader takes the cap beside the letter, so a letter that has one of its own is none.
        let binding = crate::turns::binding(letter, "letter").ok().filter(|_| fields(letter.get("letter")) == Some(3));
        let Some(binding) = binding else {
            let why = format!("Turn {at} of the word is not written as a letter of the twist menu.");
            return Ok(Err(refused(ROTATION_REQUEST_MALFORMED, why)));
        };
        match rotation::resolve(exact, state.menu(), &binding) {
            Ok(turn) if *turn.twist.matrix == identity4() => {
                let why = format!("Turn {at} of the word moves no piece.");
                return Ok(Err(refused(c600_kernel::codes::RECIPE_SHAPE, why)));
            }
            Ok(turn) => word.push(turn.twist),
            Err(refusal) => {
                let why = match binding.cap {
                    cap if cap as usize >= POLES => {
                        format!("Turn {at} of the word names cap {cap}, but the last cap is 599.")
                    }
                    _ => format!("Turn {at} of the word is not a turn of this puzzle's twist menu."),
                };
                return Ok(Err(refused(refusal.code, why)));
            }
        }
    }
    Ok(Ok(word))
}

/// The numbers at `state` and after the word of `q`, both on copies.
pub(super) fn after(exact: &Exact, state: &State, q: &QueryKey, given: Given, cancel: Cancel) -> Result<Outcome, Halt> {
    let word = match word(exact, state, &q.letters, cancel)? {
        Ok(word) => word,
        Err(refusal) => return Ok(refusal),
    };
    let (mut now, mut then) = (state.clone(), state.clone());
    for (at, twist) in (1..).zip(&word) {
        let turned = then.apply_until(exact, twist, None, &[], cancel)?;
        match turned.status {
            Status::Admissible => {}
            Status::Blocked => {
                let why =
                    format!("Turn {at} of the word cannot be made: a piece lies across the cut of cap {}.", twist.grip);
                return Ok(refused(WORD_BLOCKED_PREFIX, why));
            }
            other => return Err(Halt::Failed(format!("turn {at} of the word ended as {}", other.as_str()))),
        }
    }
    let standing = |said: Option<_>, state: &mut State| match said {
        Some(standing) => Ok(standing),
        None => standing_until(exact, state, cancel).map(Arc::new),
    };
    let (stands, would_stand) = (standing(given.now, &mut now)?, standing(given.then, &mut then)?);
    // An open cap has no piece across its cut, and only the search through all pieces says how many a blocked one has.
    let across = |state: &mut State, stands: &Standing, cap: u32| match stands.caps[cap as usize] {
        Status::Blocked => Ok(state.straddler_set_until(exact, cap as usize, None, cancel)?.pieces.len()),
        _ => Ok::<_, Halt>(0),
    };
    let cap = match q.cap {
        Some(cap) => Some((cap, across(&mut now, &stands, cap)?, across(&mut then, &would_stand, cap)?)),
        None => None,
    };
    let head = state.digest(exact);
    Ok(Outcome::Complete(Payload::After(Numbers { now: stands, then: would_stand, cap, head })))
}

/// A commit with Jumble on: its number, its place in the journal and the digest of the state after it.
struct Step {
    order: u64,
    place: usize,
    post: String,
}

impl Way {
    fn read<T>(&self, part: impl FnOnce(&[Transaction]) -> T) -> Result<T, Halt> {
        self.journal.read_transactions(part).map_err(|why| Halt::Failed(why.detail))
    }

    /// The commits from the last change to Jumble to the head, ascending. What was undone is not on this way.
    fn steps(&self, cancel: Cancel) -> Result<Vec<Step>, Halt> {
        struct Change {
            kind: TransactionKind,
            before: u64,
            step: Step,
        }
        let (mut changes, mut stands, mut place) = (HashMap::new(), 0, 0);
        let mut more = true;
        while more {
            cancel.check()?;
            more = self.read(|actions| {
                for tx in actions.iter().skip(place).take(READ_AT_ONCE) {
                    if tx.order > self.newest {
                        return false;
                    }
                    match tx.kind {
                        TransactionKind::Commit
                        | TransactionKind::Crossing
                        | TransactionKind::JumbleMove
                        | TransactionKind::JumbleWord
                        | TransactionKind::Exit => {
                            let step = Step { order: tx.order, place, post: tx.post.clone() };
                            changes.insert(tx.order, Change { kind: tx.kind, before: stands, step });
                            stands = tx.order;
                        }
                        TransactionKind::Undo | TransactionKind::Redo => {
                            stands = event_order(&tx.revision.head).unwrap_or(stands);
                        }
                        _ => {}
                    }
                    place += 1;
                }
                place < actions.len()
            })?;
        }
        let (mut steps, mut at) = (Vec::new(), self.head);
        if stands != at {
            return Err(Halt::Failed(format!("the journal stands at e{stands} and the solve at e{at}")));
        }
        loop {
            let change = changes.remove(&at);
            match change.ok_or_else(|| Halt::Failed(format!("the journal has no change e{at}")))? {
                Change { kind: TransactionKind::Crossing, .. } => break,
                Change { kind: TransactionKind::JumbleMove | TransactionKind::JumbleWord, before, step } => {
                    steps.push(step);
                    at = before;
                }
                _ => return Err(Halt::Failed(format!("e{at} is no turn with Jumble on"))),
            }
        }
        steps.reverse();
        Ok(steps)
    }

    /// The turn before the last `undone` ones of `step`, or `None` when there is none.
    fn turn(&self, exact: &Exact, step: &Step, undone: usize) -> Result<Option<Twist>, Halt> {
        let record = self.read(|actions| {
            let tx = actions.get(step.place).filter(|tx| tx.order == step.order)?;
            let turns = match tx.kind {
                TransactionKind::JumbleWord => &tx.rotations[..],
                _ => tx.rotation.as_slice(),
            };
            Some(turns.len().checked_sub(undone + 1).map(|at| turns[at].clone()))
        })?;
        let record = record.ok_or_else(|| Halt::Failed("the journal is shorter than it was".to_owned()))?;
        let replayed = record.map(|record| rotation::replay(exact, &record)).transpose();
        replayed.map_err(|why| Halt::Failed(format!("a turn of e{} does not replay: {why}", step.order)))
    }
}

/// Fills in N and the heights for the commits up to the head, the newest first.
pub(super) fn trend(exact: &Exact, state: &State, given: Given, cancel: Cancel) -> Result<Outcome, Halt> {
    let way = given.trend.ok_or_else(|| Halt::Failed("the trend needs the journal".to_owned()))?;
    let steps = way.steps(cancel)?;
    let (first, reached) = {
        let mut line = open(&way.line);
        line.steps = Some((way.head, steps.iter().map(|step| (step.order, step.post.clone())).collect()));
        let unknown = |step: &Step| !line.known.contains_key(&step.post);
        let first = steps.iter().position(unknown);
        // The walk goes on where an earlier one stopped if that is on this way and nothing above it is unknown.
        let last = steps.iter().rposition(unknown);
        let reached = line.reached.take().and_then(|reached| {
            let at = steps.iter().position(|step| step.order == reached.step)?;
            last.is_none_or(|last| last < at || (last == at && reached.undone == 0)).then_some((at, reached))
        });
        (first, reached)
    };
    let Some(first) = first else {
        // Everything is known: the walk's place is still the nearest one to what a later head may ask for.
        open(&way.line).reached = reached.map(|(_, reached)| reached);
        return Ok(Outcome::Complete(Payload::Trend));
    };
    let (at, mut reached) = reached.unwrap_or_else(|| {
        let last = steps.len() - 1;
        (last, Reached { step: steps[last].order, undone: 0, state: state.clone() })
    });
    let ended = back(exact, &way, &steps[first..=at], &mut reached, cancel);
    if !matches!(ended, Err(Halt::Failed(_))) {
        open(&way.line).reached = Some(reached);
    }
    ended.map(|()| Outcome::Complete(Payload::Trend))
}

/// Walks back from `reached`, which is in the last of `steps`, to the state after the first one, and keeps the counts that
/// are not known. A stop leaves `reached` where the walk was.
fn back(exact: &Exact, way: &Way, steps: &[Step], reached: &mut Reached, cancel: Cancel) -> Result<(), Halt> {
    for (at, step) in steps.iter().enumerate().rev() {
        if reached.undone == 0 {
            if reached.state.digest(exact) != step.post {
                return Err(Halt::Failed(format!("the way back does not meet the state after e{}", step.order)));
            }
            if !open(&way.line).known.contains_key(&step.post) {
                let counts = counts_until(exact, &reached.state, cancel)?;
                open(&way.line).known.insert(step.post.clone(), counts);
            }
        }
        let Some(before) = at.checked_sub(1) else { break };
        while let Some(turn) = way.turn(exact, step, reached.undone)? {
            let failed = |why: &str| Halt::Failed(format!("a turn of e{} is not undone: {why}", step.order));
            let inverse =
                Twist::new(exact, turn.grip, transpose(&turn.matrix)).map_err(|why| failed(&why.to_string()))?;
            let undone = reached.state.apply_until(exact, &inverse, None, &[], cancel)?;
            if undone.status != Status::Admissible {
                return Err(failed(undone.status.as_str()));
            }
            reached.undone += 1;
        }
        (reached.step, reached.undone) = (steps[before].order, 0);
    }
    Ok(())
}
