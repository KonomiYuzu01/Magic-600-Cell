//! The page of a piece, `solve.piece` (ADR-D01.24, revision 7; K2 P5-H): each step that moved it, the filters, the sets
//! and the blocks of the solver that hold it, and the solver's macros that move it from where it stands.
//!
//! `{"read": "solve.piece", "piece", "before", "limit"}` → `{"piece", "steps": [{"step", "from", "to"}, ...], "next",
//! "filters", "groups", "macros": [{"record", "version"}, ...], "pending"}`.
//!
//! - `steps` are the steps of the line on which the solver is that moved the piece or turned it in its place (`from` =
//!   `to`), the newest first: up to `limit` of them, 1 to [`PAGE_LIMIT`], older than the step `before` where one is named.
//!   A step is the number of its action, and the line is the engine's: what was taken back is not on it, a return to a mark
//!   is no step but goes on at the mark, and what made a practice copy is none. `next` is the last step of the page when
//!   more follow, for `before`. `from` and `to` are places, null for a piece that stands on none (off the lattice).
//! - `filters` are the names of the saved filters that select the piece's place now, as work or for reference, and `groups`
//!   the records of the blocks and the saved sets that hold the piece or its place: a block holds both the pieces and the
//!   places of its members. A filter, a set or a block that cannot be used now is not among them.
//! - `macros` are those whose word changes how the piece stands when it is started now, in the order of `macro.library`. No
//!   count, no mark and no other order goes with them, for nothing here says which one fits. That a macro may not start for
//!   another reason, as a lock, is its `refusal` in the library.
//! - A turn and a macro may take far longer than a frame, so a thread of its own works beside it, and the answer waits for
//!   nothing. `pending` names the lists that are not ready: those are empty here and say nothing yet, and the window asks
//!   again. No list is one of an earlier state. A list that is null and not pending is not given: `macros` and `filters`
//!   with Jumble on, and a list that could not be worked out in [`TRIES`] questions, which is never an empty one.
//! - The piece that was asked for last goes first. The window may ask for several pieces in turn; one that it passed over
//!   while it asked [`OFTEN`] times for another is given up, and starts again when it is asked for again.
//!
//! The thread reads the session's journal in short parts, since the frame may wait for the journal when it writes a step.
//! It carries the piece from the solved state along the line and keeps where it stood after each step, so that another turn
//! costs that turn alone. Where the carried piece does not stand as the session has it, the lists are null.

use std::collections::HashMap;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::mpsc::TryRecvError;
use std::sync::{Arc, Mutex, OnceLock, PoisonError, Weak};

use c600_command::code::{ARGUMENT_FORM, ENGINE_LOST};
use c600_command::filter::SyncFilterEvaluator;
use c600_command::journal::event_order;
use c600_command::layer::history::PAGE_LIMIT;
use c600_command::macros::{Alphabet, Macro};
use c600_command::{
    CommandLayer, Error, Holders, Holding, LibraryRecords, LineEnd, MacroRevisionRef, RecordValue, Store, Transaction,
};
use c600_jumble::levels::{self, Tables};
use c600_jumble::state::Pose;
use c600_jumble::twist::Twist;
use c600_jumble::{q5, rotation, Context as Exact};
use c600_kernel::json::{self, Value};
use c600_kernel::{Kernel, Snapshot, PIECES};
use c600_session::command_store::HistoryReader;

use super::text;
use crate::computing::Worker;

/// How many pieces have a page at a time. The window pins at most 8 beside the one that is chosen.
const PAGES: usize = 16;
/// The most actions, and the most letters, that the thread copies of the journal while it holds it.
const ACTIONS: usize = 256;
const LETTERS: usize = 50_000;
/// The most letters of steps that the thread keeps, at 4 bytes each. A twist of the menu counts as [`TWIST`] letters.
const KEPT_LETTERS: usize = 8_000_000;
const TWIST: usize = 500;
/// How often the thread tries a list that it could not work out, once for each question.
const TRIES: u32 = 3;
/// After how many questions for another piece, whose lists were not ready, nobody asks for a piece any more.
const OFTEN: usize = 3;
/// After how many letters the thread looks whether the page is still wanted.
pub(super) const LOOK: usize = 4_096;

/// Where the thread reads.
#[derive(Clone)]
pub(crate) struct Source {
    pub journal: Arc<HistoryReader>,
    pub kernel: Arc<Kernel>,
    pub exact: Arc<Exact>,
    /// The tables of the filters, which are made once for the session.
    pub filters: Arc<OnceLock<Result<SyncFilterEvaluator, Error>>>,
}

/// The pages of one open solve. A clone is the same ones.
#[derive(Clone, Default)]
pub(crate) struct Pieces(Arc<Mutex<Held>>);

/// The parts go before the worker: with them goes what it works on, so that its end waits for little.
#[derive(Default)]
struct Held {
    /// The last one asked for is the last one here.
    pages: Vec<Page>,
    holders: Option<Part<Holding, Holders>>,
    library: Option<Arc<LibraryRecords>>,
    worker: Option<Worker<(), Option<Done>>>,
    waiting: Waiting,
    /// The pieces of the last questions whose lists were not ready, the newest last.
    asked: Vec<u32>,
    tickets: u64,
}

/// What the thread has not begun. It takes the last one next.
type Waiting = Arc<Mutex<Vec<Job>>>;

/// A head by its action, and the library there.
type Shelf = (u64, Arc<LibraryRecords>);

struct Page {
    piece: u32,
    /// Of the head by its action.
    walked: Option<Part<u64, Walked>>,
    macros: Option<Part<Shelf, Vec<Value>>>,
}

/// One thing that the thread works out: what it is of, and what came of it, `None` inside for a failure.
struct Part<K, V> {
    of: K,
    ticket: u64,
    /// With this part goes the thread's work on it ([`Job::wanted`]).
    _wanted: Arc<()>,
    made: Option<Option<V>>,
    tries: u32,
}

impl<K, V> Part<K, V> {
    /// Whether the answer names this part as pending.
    fn pending(part: &Option<Part<K, V>>) -> bool {
        part.as_ref().is_some_and(|part| part.made.is_none())
    }

    /// Whether the part failed and is to be tried again.
    fn again(&self) -> bool {
        matches!(self.made, Some(None)) && self.tries < TRIES
    }

    /// The part, which tries again what `before` failed to work out.
    fn after(mut self, before: Option<&Part<K, V>>) -> Part<K, V> {
        self.tries += before.filter(|before| before.again()).map_or(0, |before| before.tries);
        self
    }

    fn made(part: &Option<Part<K, V>>) -> Option<&V> {
        part.as_ref()?.made.as_ref()?.as_ref()
    }

    fn land(part: &mut Option<Part<K, V>>, ticket: u64, made: Option<V>) {
        if let Some(part) = part.as_mut().filter(|part| part.ticket == ticket) {
            part.made = Some(made);
        }
    }
}

/// What a piece did on the line.
struct Walked {
    /// The newest first.
    steps: Vec<Step>,
    place: Option<u32>,
}

struct Step {
    step: u64,
    from: Option<u32>,
    to: Option<u32>,
}

/// The state that stands: the end of its line, and the state itself to compare a carried piece with.
struct Now {
    end: LineEnd,
    stands: Stands,
}

enum Stands {
    Labels(Snapshot),
    Pose(Pose),
}

struct Job {
    ticket: u64,
    /// Gone when nothing needs the result any more.
    wanted: Weak<()>,
    work: Work,
}

enum Work {
    Walk(u32, Arc<Now>),
    Macros(u32, Arc<Now>, Arc<LibraryRecords>),
    Holders(Holding),
}

struct Done {
    ticket: u64,
    made: Made,
}

enum Made {
    Walk(Option<Walked>),
    Macros(Option<Vec<Value>>),
    Holders(Option<Holders>),
}

fn form(asked: &Value) -> Result<(u32, Option<u64>, usize), Error> {
    let fields = asked.as_object().filter(|fields| fields.len() == 3);
    let number = |name| fields?.get(name)?.as_i64().and_then(|number| u64::try_from(number).ok());
    let piece = number("piece").filter(|&piece| piece < PIECES as u64);
    let limit = number("limit").filter(|limit| (1..=PAGE_LIMIT).contains(limit));
    let before = number("before");
    let known = before.is_some() || asked.get("before") == Some(&Value::Null);
    match (piece, limit) {
        (Some(piece), Some(limit)) if known => Ok((piece as u32, before, limit as usize)),
        _ => Err(Error::new(ARGUMENT_FORM, "the page of a piece takes a piece, a limit and the step to go on before")),
    }
}

/// The answer of `solve.piece`.
pub(super) fn page<S: Store>(
    pieces: &Pieces,
    source: Option<&Source>,
    layer: &CommandLayer<S>,
    asked: &Value,
) -> Result<Value, Error> {
    let (piece, before, limit) = form(asked)?;
    let mut held = pieces.0.lock().unwrap_or_else(PoisonError::into_inner);
    held.land();
    held.follow(source, layer, piece)?;
    let page = held.pages.last().expect("just asked for");
    let (walked, jumble) = (Part::made(&page.walked), layer.jumbled().is_some());

    let mut pending = Vec::new();
    // A list that is there, that is still worked out, or that is not given.
    let mut list = |name: &str, waits: bool, made: Option<Vec<Value>>| {
        if waits {
            pending.push(text(name));
        }
        made.or(waits.then(Vec::new)).map_or(Value::Null, Value::Array)
    };
    let mut next = Value::Null;
    let steps = walked.map(|walked| {
        let from = before.map_or(0, |before| walked.steps.partition_point(|step| step.step >= before));
        let page = &walked.steps[from..walked.steps.len().min(from + limit)];
        if from + page.len() < walked.steps.len() {
            next = page.last().map_or(Value::Null, |step| Value::Int(step.step as i64));
        }
        page.iter().map(Step::to_json).collect()
    });
    let steps = list("steps", Part::pending(&page.walked), steps);
    let held_by = walked.zip(Part::made(&held.holders));
    let held_by = held_by.map(|(walked, holders)| holders.of(piece as usize, walked.place.map(|place| place as usize)));
    let waits = held_by.is_none() && (Part::pending(&page.walked) || Part::pending(&held.holders));
    let names = |names: Vec<String>| names.into_iter().map(Value::String).collect();
    let (filters, groups) = held_by.map_or((None, None), |by| (by.filters.map(names), Some(names(by.groups))));
    let fields = [
        ("piece", Value::Int(piece.into())),
        ("steps", steps),
        ("filters", list("filters", waits && !jumble, filters)),
        ("groups", list("groups", waits, groups)),
        ("macros", list("macros", Part::pending(&page.macros), Part::made(&page.macros).cloned())),
        ("next", next),
    ];
    let mut value: std::collections::BTreeMap<String, Value> =
        fields.into_iter().map(|(name, value)| (name.to_owned(), value)).collect();
    value.insert("pending".to_owned(), Value::Array(pending));
    Ok(Value::Object(value))
}

#[cfg(test)]
impl Pieces {
    /// What the thread has not begun, in the order in which it takes it.
    pub(super) fn waiting(&self) -> Vec<(u32, &'static str)> {
        let held = self.0.lock().unwrap();
        let of = |job: &Job| match &job.work {
            Work::Walk(piece, _) => (*piece, "steps"),
            Work::Macros(piece, ..) => (*piece, "macros"),
            Work::Holders(_) => (0, "holders"),
        };
        let waiting = held.waiting.lock().unwrap();
        waiting.iter().rev().filter(|job| job.wanted.strong_count() > 0).map(of).collect()
    }

    /// Whether the thread has finished everything that it was given.
    pub(super) fn rests(&self) -> bool {
        let mut held = self.0.lock().unwrap();
        held.land();
        let pending = |page: &Page| Part::pending(&page.walked) || Part::pending(&page.macros);
        !Part::pending(&held.holders) && !held.pages.iter().any(pending)
    }
}

impl Step {
    fn to_json(&self) -> Value {
        let place = |place: Option<u32>| place.map_or(Value::Null, |place| Value::Int(place.into()));
        json::object([("step", Value::Int(self.step as i64)), ("from", place(self.from)), ("to", place(self.to))])
    }
}

impl Held {
    /// Takes what the thread has finished. What nothing waits for any more finds no part.
    fn land(&mut self) {
        while let Some(worker) = &self.worker {
            match worker.done.try_recv() {
                Ok(Some(Done { ticket, made: Made::Holders(made) })) => Part::land(&mut self.holders, ticket, made),
                Ok(Some(Done { ticket, made: Made::Walk(made) })) => {
                    let mut made = Some(made);
                    let page = self.pages.iter_mut().find(|p| p.walked.as_ref().is_some_and(|p| p.ticket == ticket));
                    page.into_iter().for_each(|page| Part::land(&mut page.walked, ticket, made.take().flatten()));
                }
                Ok(Some(Done { ticket, made: Made::Macros(made) })) => {
                    let mut made = Some(made);
                    let page = self.pages.iter_mut().find(|p| p.macros.as_ref().is_some_and(|p| p.ticket == ticket));
                    page.into_iter().for_each(|page| Part::land(&mut page.macros, ticket, made.take().flatten()));
                }
                // It was given up before the thread came to it.
                Ok(None) => {}
                Err(TryRecvError::Empty) => return,
                // The next reading starts another one.
                Err(TryRecvError::Disconnected) => *self = Held { tickets: self.tickets, ..Held::default() },
            }
        }
    }

    /// Hands the thread what the page of `piece` needs and does not have for the present state.
    fn follow<S: Store>(&mut self, source: Option<&Source>, layer: &CommandLayer<S>, piece: u32) -> Result<(), Error> {
        let lost = || Error::new(ENGINE_LOST, "the thread that works out the page of a piece did not start");
        if self.worker.is_none() {
            let (mut thread, waiting) = (Reader::new(source.ok_or_else(lost)?.clone()), self.waiting.clone());
            let next = move || waiting.lock().unwrap_or_else(PoisonError::into_inner).pop();
            let work = move |()| next().map(|job| thread.run(job));
            self.worker = Some(Worker::start("c600-shell-piece", work).ok_or_else(lost)?);
        }
        let page = match self.pages.iter().position(|page| page.piece == piece) {
            Some(at) => self.pages.remove(at),
            None => Page { piece, walked: None, macros: None },
        };
        if self.pages.len() >= PAGES {
            self.pages.remove(0);
        }
        self.pages.push(page);

        let head = event_order(&layer.revision().head).unwrap_or(0);
        let pose = layer.jumbled().map(|jumbled| jumbled.state().pose_of(piece as usize).clone());
        let jumble = pose.is_some();
        if !jumble && !self.library.as_ref().is_some_and(|library| layer.library_stands(library)) {
            self.library = Some(Arc::new(layer.library_records()));
        }
        let stands = |part: &&Part<Holding, Holders>| {
            layer.holding_stands(&part.of, part.made.as_ref().and_then(Option::as_ref))
        };
        let before = self.holders.take_if(|part| !stands(&&*part) || part.again());
        if self.holders.is_none() {
            let captured = layer.holding()?;
            let part = self.hand(captured.clone(), Work::Holders(captured));
            self.holders = Some(part.after(before.as_ref().filter(stands)));
        }

        let page = self.pages.last().expect("just pushed");
        let walks = page.walked.as_ref().is_none_or(|part| part.of != head || part.again());
        let library = self.library.clone().filter(|_| !jumble);
        let is = |part: &Part<Shelf, _>| {
            part.of.0 == head && library.as_ref().is_some_and(|library| Arc::ptr_eq(library, &part.of.1))
        };
        let macros = library.is_some() && !page.macros.as_ref().is_some_and(|part| is(part) && !part.again());
        if walks || macros {
            let stands = pose.map_or_else(|| Stands::Labels(layer.snapshot().clone()), Stands::Pose);
            let now = Arc::new(Now { end: layer.line_end(), stands });
            if walks {
                let walked = self.hand(head, Work::Walk(piece, now.clone()));
                let page = self.pages.last_mut().expect("just pushed");
                page.walked = Some(walked.after(page.walked.as_ref().filter(|part| part.of == head)));
            }
            if let Some(library) = library.clone().filter(|_| macros) {
                let made = self.hand((head, library.clone()), Work::Macros(piece, now, library));
                let page = self.pages.last_mut().expect("just pushed");
                page.macros = Some(made.after(page.macros.as_ref().filter(|part| is(part))));
            }
        }
        if jumble {
            self.pages.last_mut().expect("just pushed").macros = None;
        }
        self.order();
        Ok(())
    }

    /// Puts what the piece that was just asked for needs before everything else, its steps first, and gives up what nobody
    /// asks for any more. Pieces that are asked for in turn are none of those, and nor is one that waits while the window
    /// reads a page again that is ready.
    fn order(&mut self) {
        let page = self.pages.last().expect("just asked for");
        let first = [
            page.macros.as_ref().map(|part| part.ticket),
            self.holders.as_ref().map(|part| part.ticket),
            page.walked.as_ref().map(|part| part.ticket),
        ];
        if Part::pending(&page.walked) || Part::pending(&page.macros) || Part::pending(&self.holders) {
            self.asked.push(page.piece);
            let often = |piece: &u32, since: &[u32]| since.iter().filter(|other| *other == piece).count() >= OFTEN;
            let last = (0..self.asked.len()).rev().find(|&at| often(&self.asked[at], &self.asked[at..]));
            let last = last.unwrap_or(self.asked.len().saturating_sub(OFTEN * PAGES));
            self.asked.drain(..last);
            for page in self.pages.iter_mut().filter(|page| !self.asked.contains(&page.piece)) {
                page.walked.take_if(|part| part.made.is_none());
                page.macros.take_if(|part| part.made.is_none());
            }
        }
        let mut waiting = self.waiting.lock().unwrap_or_else(PoisonError::into_inner);
        waiting.retain(|job| job.wanted.strong_count() > 0);
        waiting.sort_by_key(|job| first.iter().position(|ticket| *ticket == Some(job.ticket)));
    }

    /// Hands `work` to the thread. A thread that has ended says so in [`Held::land`].
    fn hand<K, V>(&mut self, of: K, work: Work) -> Part<K, V> {
        self.tickets += 1;
        let (ticket, wanted) = (self.tickets, Arc::new(()));
        let job = Job { ticket, wanted: Arc::downgrade(&wanted), work };
        self.waiting.lock().unwrap_or_else(PoisonError::into_inner).push(job);
        let _ = self.worker.as_ref().map(|worker| worker.submit(()));
        Part { of, ticket, _wanted: wanted, made: None, tries: 1 }
    }
}

// ----- the thread

/// Nothing came of a job: what it is of is gone, or it does not agree with the session.
pub(super) struct Failed;

/// Where an action that made a state is in the journal, and the action whose state was there before.
struct Node {
    place: usize,
    before: u64,
}

/// What one step does.
#[derive(Clone)]
pub(super) enum Turned {
    Letters(Arc<[i32]>),
    Twists(Arc<[Twist]>),
}

/// The letters of a macro, `None` for one that this puzzle does not turn by.
type Word = Option<Arc<[i32]>>;

/// How one piece stood after each action of a line.
type Carried = Vec<(u64, Pose)>;

/// The thread's own: what it has read of the journal and of the library. The thread of `moved.rs` has one too.
pub(super) struct Reader {
    pub(super) source: Source,
    /// How many actions were read, the state after them, and each that made one.
    read: usize,
    head: u64,
    nodes: HashMap<u64, Node>,
    turned: HashMap<u64, Turned>,
    kept: usize,
    /// The last one asked for is the last one here.
    carried: Vec<(u32, Carried)>,
    /// The letters of each macro.
    words: HashMap<String, (Arc<RecordValue>, Word)>,
    /// The macros that moved a piece from the way it stood, for the library that it was.
    moved_by: HashMap<u32, (Pose, Arc<LibraryRecords>, Vec<Value>)>,
}

impl Reader {
    pub(super) fn new(source: Source) -> Reader {
        Reader {
            source,
            read: 0,
            head: 0,
            nodes: HashMap::new(),
            turned: HashMap::new(),
            kept: 0,
            carried: Vec::new(),
            words: HashMap::new(),
            moved_by: HashMap::new(),
        }
    }

    fn run(&mut self, job: Job) -> Done {
        let Job { ticket, wanted, work } = job;
        let goes_on = || wanted.strong_count() > 0;
        let made = catch_unwind(AssertUnwindSafe(|| match &work {
            Work::Walk(piece, now) => Made::Walk(self.walk(*piece, now, &goes_on).ok()),
            Work::Macros(piece, now, library) => Made::Macros(self.macros(*piece, now, library, &goes_on).ok()),
            Work::Holders(captured) => Made::Holders(self.holders(captured, &goes_on)),
        }));
        let made = made.unwrap_or_else(|_| {
            *self = Reader::new(self.source.clone());
            match work {
                Work::Walk(..) => Made::Walk(None),
                Work::Macros(..) => Made::Macros(None),
                Work::Holders(_) => Made::Holders(None),
            }
        });
        Done { ticket, made }
    }

    fn holders(&self, captured: &Holding, goes_on: &dyn Fn() -> bool) -> Option<Holders> {
        if !goes_on() {
            return None;
        }
        let Source { kernel, exact, filters, .. } = &self.source;
        let tables = filters.get_or_init(|| SyncFilterEvaluator::new(kernel.clone(), exact.clone()));
        tables.as_ref().ok()?.holders(captured, goes_on).ok()?
    }

    fn walk(&mut self, piece: u32, now: &Now, goes_on: &dyn Fn() -> bool) -> Result<Walked, Failed> {
        let line = self.line(&now.end, goes_on)?;
        self.carry(piece, now, &line, goes_on)?;
        let (stands, tables) = (self.stood(), self.tables()?);
        let place = |pose: &Pose| pose.kidx().map(|k| tables.image(&self.source.exact, piece as usize, k));
        let mut before = &Pose::K(0);
        let mut steps = Vec::new();
        for (step, after) in stands {
            if !now.end.start.contains(step) && !self.alike(&tables, piece, before, after)? {
                steps.push(Step { step: *step, from: place(before), to: place(after) });
            }
            before = after;
        }
        steps.reverse();
        Ok(Walked { steps, place: place(before) })
    }

    fn tables(&self) -> Result<Arc<Tables>, Failed> {
        levels::tables(&self.source.exact).map_err(|_| Failed)
    }

    /// Whether the piece stands in both poses in the same place and with each sticker in the same slot.
    fn alike(&self, tables: &Tables, piece: u32, one: &Pose, other: &Pose) -> Result<bool, Failed> {
        let (exact, piece) = (&self.source.exact, piece as usize);
        let (Some(a), Some(b)) = (one.kidx(), other.kidx()) else { return Ok(one == other) };
        if a == b || tables.image(exact, piece, a) != tables.image(exact, piece, b) {
            return Ok(a == b);
        }
        let slots = |k| tables.piece_slots(exact, piece, k).map_err(|_| Failed);
        Ok(slots(a)? == slots(b)?)
    }

    /// The actions that lead to the end of a line, from the first one on. A return is not among them: its mark's follow.
    fn line(&mut self, end: &LineEnd, goes_on: &dyn Fn() -> bool) -> Result<Vec<u64>, Failed> {
        self.read_on(goes_on)?;
        let (mut line, mut node) = (Vec::new(), end.head);
        while node != 0 {
            let before = match end.returns.get(&node) {
                Some(&mark) => mark,
                None => {
                    line.push(node);
                    self.nodes.get(&node).ok_or(Failed)?.before
                }
            };
            // A journal goes back only.
            node = Some(before).filter(|before| *before < node).ok_or(Failed)?;
        }
        line.reverse();
        Ok(line)
    }

    /// The action whose state was there before the action `node`, which made one.
    pub(super) fn before(&self, node: u64) -> Option<u64> {
        self.nodes.get(&node).map(|node| node.before)
    }

    /// Reads what the journal has beyond what was read.
    pub(super) fn read_on(&mut self, goes_on: &dyn Fn() -> bool) -> Result<(), Failed> {
        let Reader { source, read, head, nodes, .. } = self;
        loop {
            if !goes_on() {
                return Err(Failed);
            }
            let more = source.journal.read_transactions(|actions| {
                let left = actions.len().checked_sub(*read)?;
                for tx in actions.from(*read).take(ACTIONS) {
                    let after = event_order(&tx.revision.head)?;
                    if after == tx.order {
                        nodes.insert(after, Node { place: *read, before: *head });
                    }
                    (*head, *read) = (after, *read + 1);
                }
                Some(left > ACTIONS)
            });
            match more.ok().flatten() {
                Some(true) => {}
                Some(false) => return Ok(()),
                None => return Err(Failed),
            }
        }
    }

    /// How the piece stood that was carried last ([`Reader::carry`]).
    fn stood(&self) -> &[(u64, Pose)] {
        self.carried.last().map_or(&[], |(_, carried)| carried)
    }

    /// Carries `piece` along `line`, and fails where the session does not have it so at the end.
    fn carry(&mut self, piece: u32, now: &Now, line: &[u64], goes_on: &dyn Fn() -> bool) -> Result<(), Failed> {
        let at = self.carried.iter().position(|(of, _)| *of == piece);
        let mut carried = at.map_or_else(Vec::new, |at| self.carried.remove(at).1);
        let same = carried.iter().zip(line).take_while(|((then, _), now)| then == *now).count();
        carried.truncate(same);
        let mut pose = carried.last().map_or(Pose::K(0), |(_, pose)| pose.clone());
        let mut whole = Ok(());
        for &node in &line[same..] {
            let turned = self.turned(node, goes_on);
            match turned.and_then(|turned| self.turn(piece, pose, &turned, goes_on)) {
                Ok(after) => pose = after,
                Err(failed) => {
                    whole = Err(failed);
                    break;
                }
            }
            carried.push((node, pose.clone()));
        }
        if whole.is_ok() && !self.stands(piece, carried.last().map_or(&Pose::K(0), |(_, pose)| pose), &now.stands)? {
            return Err(Failed);
        }
        if self.carried.len() >= PAGES {
            let (gone, _) = self.carried.remove(0);
            self.moved_by.remove(&gone);
        }
        // What was carried is right also when nobody needs the rest any more.
        self.carried.push((piece, carried));
        whole
    }

    /// Whether the session has the piece in `pose`.
    fn stands(&self, piece: u32, pose: &Pose, stands: &Stands) -> Result<bool, Failed> {
        let tables = self.tables()?;
        match (stands, pose) {
            (Stands::Pose(is), _) => self.alike(&tables, piece, pose, is),
            (Stands::Labels(state), Pose::K(k)) => {
                let slots = tables.piece_slots(&self.source.exact, piece as usize, *k).map_err(|_| Failed)?;
                let mut both = slots.iter().zip(tables.slots(piece as usize));
                Ok(both.all(|(&slot, &home)| state.labels()[slot as usize] == home as i32))
            }
            (Stands::Labels(_), Pose::M(_)) => Ok(false),
        }
    }

    /// What the action `node` turns, from the journal unless it is kept.
    pub(super) fn turned(&mut self, node: u64, goes_on: &dyn Fn() -> bool) -> Result<Turned, Failed> {
        if let Some(turned) = self.turned.get(&node) {
            return Ok(turned.clone());
        }
        let place = self.nodes.get(&node).ok_or(Failed)?.place;
        let mut letters = Vec::new();
        for step in 0..self.look(place, |tx| Some(tx.recipe.as_array().map_or(0, <[Value]>::len)))? {
            // One word of the recipe, in parts, or another step whole.
            let mut from = 0;
            loop {
                if !goes_on() {
                    return Err(Failed);
                }
                let part = self.look(place, |tx| {
                    let step = tx.recipe.as_array()?.get(step)?;
                    let Some(moves) = step.get("moves").and_then(Value::as_array) else {
                        return Some(Err(step.clone()));
                    };
                    let part = moves.get(from..)?.iter().take(LETTERS);
                    Some(Ok(part.map(|letter| i32::try_from(letter.as_i64()?).ok()).collect::<Option<Vec<_>>>()?))
                })?;
                match part {
                    Ok(part) => {
                        letters.extend_from_slice(&part);
                        from += part.len();
                        if part.len() < LETTERS {
                            break;
                        }
                    }
                    Err(step) => {
                        let kernel = &self.source.kernel;
                        let step = kernel.recipe(&Value::Array(vec![step])).map_err(|_| Failed)?;
                        letters.extend(kernel.letters(&step).map_err(|_| Failed)?);
                        break;
                    }
                }
            }
        }
        let count = self.look(place, |tx| Some(tx.rotation.iter().len() + tx.rotations.len()))?;
        let turned = if letters.is_empty() && count > 0 {
            let mut twists = Vec::with_capacity(count);
            for n in 0..count {
                if !goes_on() {
                    return Err(Failed);
                }
                let record = self.look(place, |tx| tx.rotation.iter().chain(&tx.rotations).nth(n).cloned())?;
                twists.push(rotation::replay(&self.source.exact, &record).map_err(|_| Failed)?);
            }
            Turned::Twists(twists.into())
        } else {
            Turned::Letters(letters.into())
        };
        let weighs = match &turned {
            Turned::Letters(letters) => letters.len(),
            Turned::Twists(twists) => twists.len() * TWIST,
        };
        if self.kept + weighs <= KEPT_LETTERS {
            self.kept += weighs;
            self.turned.insert(node, turned.clone());
        }
        Ok(turned)
    }

    /// Reads something of the action at `place` while the journal is held.
    pub(super) fn look<T>(&self, place: usize, read: impl FnOnce(&Transaction) -> Option<T>) -> Result<T, Failed> {
        let found = self.source.journal.read_transactions(|actions| read(actions.get(place)?));
        found.ok().flatten().ok_or(Failed)
    }

    /// The pose of `piece` after `turned` turned it from `pose`.
    fn turn(&self, piece: u32, pose: Pose, turned: &Turned, goes_on: &dyn Fn() -> bool) -> Result<Pose, Failed> {
        let exact = &*self.source.exact;
        let twists = match turned {
            Turned::Letters(letters) => {
                let k = pose.kidx().ok_or(Failed)?;
                return self.play(piece, k, letters, goes_on).map(Pose::K);
            }
            Turned::Twists(twists) => twists,
        };
        let (tables, mut pose) = (self.tables()?, pose);
        for twist in twists.iter() {
            if !goes_on() {
                return Err(Failed);
            }
            let inside = match &pose {
                Pose::K(k) => exact.model.in_sig(tables.image(exact, piece as usize, *k) as usize, twist.grip),
                // No turn cuts a piece: every corner of it that is not on the cut is on the same side.
                Pose::M(matrix) => {
                    let corners = exact.regions.vertices(piece as usize, &exact.kplus, &exact.model);
                    let side = |corner| exact.model.h(twist.grip, &q5::matvec(matrix, corner)).sign();
                    corners.iter().map(side).find(|side| *side != 0).ok_or(Failed)? > 0
                }
            };
            if !inside {
                continue;
            }
            pose = match (&pose, twist.kidx) {
                (Pose::K(k), Some(turn)) => Pose::K(exact.kplus.compose(turn, *k)),
                (before, _) => {
                    let before = match before {
                        Pose::K(k) => exact.kplus.matrix(*k, &exact.model),
                        Pose::M(matrix) => matrix,
                    };
                    let after = q5::matmul(&twist.matrix, before);
                    match exact.kplus.index_of_matrix(&after, &exact.model) {
                        Some(k) => Pose::K(k),
                        None => Pose::M(Arc::new(after)),
                    }
                }
            };
        }
        Ok(pose)
    }

    /// The pose of `piece` after `letters`, from the pose `k`.
    fn play(&self, piece: u32, mut k: u16, letters: &[i32], goes_on: &dyn Fn() -> bool) -> Result<u16, Failed> {
        let (exact, tables) = (&*self.source.exact, self.tables()?);
        let (kplus, mut place) = (&exact.kplus, tables.image(exact, piece as usize, k) as usize);
        for part in letters.chunks(LOOK) {
            if !goes_on() {
                return Err(Failed);
            }
            for &letter in part {
                let turn = (letter.unsigned_abs() as usize).checked_sub(1).ok_or(Failed)?;
                if turn / 2 >= c600_jumble::model::POLES {
                    return Err(Failed);
                }
                if exact.model.in_sig(place, turn / 2) {
                    let turns = kplus.gen_idx[turn];
                    let turns = if letter < 0 { kplus.inv[turns as usize] } else { turns };
                    k = kplus.compose(turns, k);
                    place = tables.image(exact, piece as usize, k) as usize;
                }
            }
        }
        Ok(k)
    }

    /// The macros of `library` after whose word, started now, `piece` stands in another way.
    fn macros(
        &mut self,
        piece: u32,
        now: &Now,
        library: &Arc<LibraryRecords>,
        goes_on: &dyn Fn() -> bool,
    ) -> Result<Vec<Value>, Failed> {
        let line = self.line(&now.end, goes_on)?;
        self.carry(piece, now, &line, goes_on)?;
        let pose = self.stood().last().map_or(Pose::K(0), |(_, pose)| pose.clone());
        if let Some((then, of, moved)) = self.moved_by.get(&piece) {
            if *then == pose && Arc::ptr_eq(of, library) {
                return Ok(moved.clone());
            }
        }
        let (tables, k) = (self.tables()?, pose.kidx().ok_or(Failed)?);
        let mut moved = Vec::new();
        for (reference, value) in library.iter() {
            if !goes_on() {
                return Err(Failed);
            }
            let Some(word) = self.word(reference, value) else { continue };
            let after = Pose::K(self.play(piece, k, &word, goes_on)?);
            if !self.alike(&tables, piece, &pose, &after)? {
                moved.push(reference.to_json());
            }
        }
        if self.words.len() > library.len() {
            let of = |name: &String| library.binary_search_by(|(held, _)| held.record.cmp(name)).is_ok();
            self.words.retain(|name, _| of(name));
        }
        self.moved_by.insert(piece, (pose, library.clone(), moved.clone()));
        Ok(moved)
    }

    fn word(&mut self, reference: &MacroRevisionRef, value: &Arc<RecordValue>) -> Word {
        if let Some((held, word)) = self.words.get(&reference.record) {
            if Arc::ptr_eq(held, value) {
                return word.clone();
            }
        }
        let read = Macro::read(&value.payload).ok();
        let read =
            read.filter(|read| read.alphabet == Alphabet::Full && read.identity == self.source.kernel.identity());
        let word = read.and_then(|read| read.letters.iter().map(|&letter| i32::try_from(letter).ok()).collect());
        self.words.insert(reference.record.clone(), (value.clone(), word.clone()));
        word
    }
}
