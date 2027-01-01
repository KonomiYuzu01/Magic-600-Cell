//! Where a macro of the solver can lie on the puzzle, for the window that lets them lay it there by hand (ADR-D01.68,
//! revision 7; the ADR round, P6-H, draft). [`c600_jumble::rigid`] knows the copies of its turns.
//!
//! | Request | `value` of the answer |
//! |---|---|
//! | `{"read": "macro.places", "macro", "at": {"position"}, "limit", "after"}` | `{"places": [place, ...], "next", "pending"}` |
//! | `{"read": "macro.placed", "macro", "rotation"[, "limit", "after"]}` | `{"letters", "next", "turns", "effect", "source", "notice", "pending"}` |
//!
//! - `macro` is a reference as `macro.library` gives it, and only the version that stands is taken. A macro that the draft
//!   does not take, because of who made it (KN5.26, BND.84), has no place and no copy either, for the same reason
//!   ([`CommandLayer::admit_macro`]): its letters would come back as a word that nobody asks about.
//! - The places are the copies that move the position, in the order of `rotation`, 0 to 7,199, which says nothing else.
//!   Nothing here ranks a place, marks one, counts what is good about it or says that it solves something: the solver
//!   looks at them and chooses.
//! - A place is `{"rotation", "moves": [[from, to], ...], "holds", "turns"}`, with `"more": true` when it moves more
//!   pieces of the position's orbit than the [`rigid::MOVES`] that `moves` lists. A piece that is only turned in place has
//!   the pair `[p, p]`. `holds` names those of `target`, `buffer_a` and `buffer_b` that the copy moves, as the solver has
//!   named them now, in this order always. `turns` is the length of the copy, which can be up to three times the macro's.
//! - `next` is the last rotation of the page when more places follow, for `after`. A page ends after `limit` places, 1 to
//!   [`PAGE_LIMIT`], or before [`PLACES_BYTES`], with at least one place.
//! - `effect` is `[[orbit, pieces, stickers], ...]` of the copy's own turns, and `source` a program of one entry that
//!   proposes them ([`word_source`]). Its first line says whose parts the macro has ([`CommandLayer::makers`]).
//! - A copy of more than [`LETTERS`] turns is too long for one answer: `letters` and `source` are null, and `notice` says
//!   so. With `limit`, 1 to [`LETTERS`], and `after`, the number of turns before the part, `letters` is that part of them and
//!   `next` the `after` of the next part, or null. A part is never given to a request that did not ask for one.
//! - `pending` says that the answer is still worked out, and the window asks again. Then there is no place and no letter.
//!   What a macro is refused for can come after that, since its turns are read then too.
//! - Of a refusal, `passes` says whether to ask again. One of a macro, a position or a mode does not pass: it stands until
//!   the solver does something, so a window that asks in each frame stops there. Only work that broke passes, and once: the
//!   same question is worked out a second time, and if it breaks again, with no answer in between, the refusal stands as
//!   well.
//!
//! A long macro takes far longer than a frame, so a thread of its own works each question out, once for each version of a
//! macro, and a reading waits for none. The newest question goes first, and of those that wait only the last [`WAITING`]
//! are kept: a macro that is drawn over the puzzle asks for many positions that nobody looks at any more. The answers are
//! kept while the solve is open, and nothing writes them down.
//!
//! The letters of `macro.placed` are new, and nobody typed them. Where somebody else than the solver had a part in the
//! macro, its copy is remembered with the macro's block, as the word of the macro is ([`CommandLayer::macro_word`]), so
//! that it is never taken for the solver's own.

use std::collections::{BTreeMap, BTreeSet};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::TryRecvError;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use c600_command::layer::history::{PAGE_BYTES, PAGE_LIMIT};
use c600_command::layer::library::MacroRevisionRef;
use c600_command::macros::{literal_digest, Alphabet, Macro};
use c600_command::recording::word_source;
use c600_command::{code, CommandLayer, Error, Store};
use c600_jumble::kplus::ORDER;
use c600_jumble::levels::{self, Tables};
use c600_jumble::model::NP;
use c600_jumble::rigid;
use c600_jumble::Context as Exact;
use c600_kernel::json::{self, Value};
use c600_kernel::{Derivation, Effect, Kernel, ProtectedSet, ProtectionMode, Recipe};

use crate::computing::Worker;

/// The most bytes of a page of places. It holds many small lists, and a page of [`PAGE_BYTES`] of them took up to 2.2 ms of
/// the frame (release build, 31 December 2026), which is more than a reading may take.
const PLACES_BYTES: usize = PAGE_BYTES / 4;
/// The most turns of a copy in one answer, which take up to 0.6 ms of the frame (measured as above).
const LETTERS: usize = 8_000;
/// The most turns of a macro that has places. The frame copies them for the thread once for each question, which took up
/// to 0.8 ms for 98,352 turns and up to 1.6 ms for 196,704.
const TURNS: usize = 150_000;
/// The most questions that wait for the thread.
const WAITING: usize = 8;
/// The most questions that are remembered as ones whose work broke.
const BROKEN: usize = 1_000;
/// The most macros that the thread keeps ready.
const READY: usize = 8;
/// How much the kept answers hold, in numbers of eight bytes or so: about 32 MiB.
const KEPT: usize = 4 << 20;
/// The most letters of one step of a word (the kernel's).
const STEP: usize = 100_000;

/// One version of one macro. A version never comes back with other letters.
type Version = (String, u64);

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum About {
    /// The places through this position.
    Through(usize),
    /// The copy under this rotation.
    Under(u16),
}

type Question = (Version, About);

struct Job {
    question: Question,
    written: Written,
    /// Whose parts the macro has, when it is not the solver's alone.
    makers: Option<String>,
    kernel: Arc<Kernel>,
    exact: Arc<Exact>,
}

/// A macro's record as it is written, but for its source. Whether it is a macro takes the digest of all its letters, so the
/// thread judges that.
struct Written {
    letters: Vec<i64>,
    rest: BTreeMap<String, Value>,
}

impl Written {
    fn of(payload: &Value) -> Result<Written, Error> {
        let damaged = || invalid("This macro is damaged: its record gives no turns.");
        let fields = payload.as_object().ok_or_else(damaged)?;
        let letters = fields.get("letters").and_then(Value::as_array).ok_or_else(damaged)?;
        if letters.len() > TURNS {
            let detail =
                format!("This macro has {} turns, and only one of up to {TURNS} can be laid by hand.", letters.len());
            return Err(invalid(&detail));
        }
        // Room for all of them at once: a list that grows takes twice the time.
        let mut copied = Vec::with_capacity(letters.len());
        for letter in letters {
            copied.push(letter.as_i64().ok_or_else(damaged)?);
        }
        let short = |name: &str| !["letters", "source"].contains(&name);
        let rest = fields.iter().filter(|(name, _)| short(name)).map(|(name, value)| (name.clone(), value.clone()));
        Ok(Written { letters: copied, rest: rest.collect() })
    }

    /// The letters, once the record is a macro whose turns the puzzle of `kernel` has.
    fn read(&self, kernel: &Kernel) -> Result<Vec<i64>, Error> {
        let letters = Value::Array(self.letters.iter().copied().map(Value::Int).collect());
        let mut fields = self.rest.clone();
        fields.extend([("letters".to_owned(), letters), ("source".to_owned(), Value::Null)]);
        let read = Macro::read(&Value::Object(fields));
        let read = read.map_err(|why| invalid(&format!("This macro has no turns to use: {why}.")))?;
        if read.alphabet != Alphabet::Full {
            return Err(invalid("This macro has turns of the twist menu, which the puzzle takes only with Jumble on."));
        }
        if read.identity != kernel.identity() {
            return Err(invalid("This macro belongs to another model of the puzzle."));
        }
        if read.letters.is_empty() {
            return Err(invalid("This macro has no turns."));
        }
        Ok(read.letters)
    }
}

/// A macro that the thread has read, and what it does.
struct Ready {
    version: Version,
    letters: Vec<i64>,
    effect: Arc<Effect>,
}

enum Answer {
    Places(Places),
    Copy(Placed),
}

/// The copies through a position, each with its number of turns.
struct Places {
    exact: Arc<Exact>,
    tables: Arc<Tables>,
    effect: Arc<Effect>,
    copies: Vec<(rigid::Copy, u64)>,
}

/// One copy, with the literal digest of its letters. `source` is `None` for one that is too long for an answer.
struct Placed {
    /// Whether the solver alone wrote the macro.
    own: bool,
    literal: String,
    letters: Vec<i64>,
    effect: Value,
    source: Option<String>,
}

impl Answer {
    /// How much it holds, in the unit of [`KEPT`].
    fn size(&self) -> usize {
        match self {
            Answer::Places(found) => {
                let copies = found.copies.iter().map(|(copy, _)| 8 + copy.moves.len());
                found.effect.moved_stickers() + copies.sum::<usize>()
            }
            Answer::Copy(copy) => copy.letters.len() + copy.source.as_ref().map_or(0, String::len) / 8,
        }
    }
}

type Known = Result<Arc<Answer>, Error>;

/// What a reading and the thread share.
#[derive(Default)]
struct Shared {
    stop: AtomicBool,
    /// The newest last.
    waiting: Mutex<Vec<Job>>,
    /// The answers that are not kept any more. They are many small lists, so the thread lets them go.
    old: Mutex<Vec<Option<Known>>>,
    #[cfg(test)]
    watch: Mutex<Option<Watch>>,
}

/// What a test does on the thread before it works a question out: with the question's position or rotation, and with
/// whether the solve goes on.
#[cfg(test)]
type Watch = Box<dyn FnMut(usize, &dyn Fn() -> bool) + Send>;

impl Shared {
    fn waiting(&self) -> MutexGuard<'_, Vec<Job>> {
        self.waiting.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn goes_on(&self) -> bool {
        !self.stop.load(Ordering::Relaxed)
    }

    #[cfg(test)]
    fn begins(&self, about: About) {
        let about = match about {
            About::Through(position) => position,
            About::Under(rotation) => rotation.into(),
        };
        let mut watch = self.watch.lock().unwrap_or_else(PoisonError::into_inner);
        watch.iter_mut().for_each(|watch| watch(about, &|| self.goes_on()));
    }
}

/// The questions of one open solve and their answers. A clone is the same ones.
#[derive(Clone, Default)]
pub(crate) struct Laying(Arc<Mutex<Held>>);

#[derive(Default)]
struct Held {
    shared: Arc<Shared>,
    /// Each `()` says that a question waits. One that was dropped since then gives none.
    worker: Option<Worker<(), Option<(Question, Known)>>>,
    /// `None` while the question waits or the thread has it.
    known: BTreeMap<Question, Option<Known>>,
    size: usize,
    /// Those whose work broke once, and has not gone well since.
    broke: BTreeSet<Question>,
    /// Whether the system gives no thread, for a test.
    #[cfg(test)]
    no_thread: bool,
}

impl Drop for Held {
    /// The thread ends at the next letter of the word that it has or at the next rotation, and the worker waits for that.
    fn drop(&mut self) {
        self.shared.stop.store(true, Ordering::Relaxed);
    }
}

impl Held {
    /// Takes what the thread has finished.
    fn land(&mut self) {
        while let Some(worker) = &self.worker {
            match worker.done.try_recv() {
                Ok(done) => done.into_iter().for_each(|(question, known)| self.keep(question, known)),
                Err(TryRecvError::Empty) => return,
                Err(TryRecvError::Disconnected) => {
                    self.worker = None;
                    self.shared.waiting().clear();
                    self.known.retain(|_, known| known.is_some());
                }
            }
        }
    }

    /// Why there is no answer to `question`, whose work broke or never began. The second time this stands: a window that
    /// asks in each frame would go on for ever.
    fn broken(&mut self, question: &Question) -> Error {
        if self.broke.len() == BROKEN {
            self.broke.clear();
        }
        match self.broke.insert(question.clone()) {
            true => lost(),
            false => unknown(),
        }
    }

    /// Keeps the newest answer always, and the ones before it while there is room.
    fn keep(&mut self, question: Question, mut known: Known) {
        match &known {
            Ok(_) => _ = self.broke.remove(&question),
            Err(error) if error.code == code::ENGINE_LOST => known = Err(self.broken(&question)),
            Err(_) => {}
        }
        let size = known.as_ref().map_or(1, |answer| answer.size());
        if self.size + size > KEPT {
            let known = std::mem::take(&mut self.known).into_iter();
            let (waiting, old): (BTreeMap<_, _>, BTreeMap<_, _>) = known.partition(|(_, known)| known.is_none());
            self.known = waiting;
            self.shared.old.lock().unwrap_or_else(PoisonError::into_inner).extend(old.into_values());
            self.size = 0;
        }
        self.size += size;
        self.known.insert(question, Some(known));
    }
}

fn invalid(detail: &str) -> Error {
    Error::new(code::NAMED_OBJECT_INVALID, detail)
}

/// The refusal of a question whose work always breaks: a fault of the program, and no fault of the macro.
fn unknown() -> Error {
    invalid("The program can not work out the copies of this macro.")
}

/// The one refusal here that passes: asked again, the question is worked out anew.
fn lost() -> Error {
    Error::new(code::ENGINE_LOST, "The copies of this macro could not be worked out. Ask again.")
}

impl Laying {
    /// The answer to `question`, or `None` while it is worked out. `job` is what the thread needs for a question that is
    /// new, or why it has no answer. That the work broke is told once: who asks again asks anew.
    fn ask(&self, question: &Question, job: impl FnOnce() -> Result<Job, Error>) -> Result<Option<Arc<Answer>>, Error> {
        let mut held = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        held.land();
        if let Some(known) = held.known.get(question) {
            let known = known.clone().transpose();
            if known.as_ref().is_err_and(|error| error.code == code::ENGINE_LOST) {
                held.known.remove(question);
                held.size -= 1;
            }
            return known;
        }
        let job = job()?;
        if held.worker.is_none() {
            let shared = Arc::clone(&held.shared);
            held.worker = Worker::start("c600-shell-places", work(shared));
            #[cfg(test)]
            if held.no_thread {
                held.worker = None;
            }
        }
        let dropped = {
            let mut waiting = held.shared.waiting();
            waiting.push(job);
            (waiting.len() > WAITING).then(|| waiting.remove(0))
        };
        if let Some(dropped) = dropped {
            held.known.remove(&dropped.question);
        }
        if !held.worker.as_ref().is_some_and(|worker| worker.submit(()).is_ok()) {
            held.shared.waiting().retain(|job| job.question != *question);
            return Err(held.broken(question));
        }
        held.known.insert(question.clone(), None);
        Ok(None)
    }

    /// Lets go of every answer, as a long solve does.
    #[cfg(test)]
    pub(crate) fn forget(&self) {
        let mut held = self.0.lock().unwrap();
        held.known.clear();
        held.size = 0;
    }

    #[cfg(test)]
    pub(crate) fn threads(&self, given: bool) {
        self.0.lock().unwrap().no_thread = !given;
    }

    #[cfg(test)]
    pub(crate) fn watch(&self, watch: impl FnMut(usize, &dyn Fn() -> bool) + Send + 'static) {
        let held = self.0.lock().unwrap();
        *held.shared.watch.lock().unwrap_or_else(PoisonError::into_inner) = Some(Box::new(watch));
    }

    /// Whether it has a thread.
    #[cfg(test)]
    pub(crate) fn works(&self) -> bool {
        self.0.lock().unwrap().worker.is_some()
    }
}

/// What the thread does each time that a question waits: the newest one.
fn work(shared: Arc<Shared>) -> impl FnMut(()) -> Option<(Question, Known)> {
    let mut ready: Vec<Ready> = Vec::new();
    move |()| {
        let old = std::mem::take(&mut *shared.old.lock().unwrap_or_else(PoisonError::into_inner));
        drop(old);
        let job = shared.waiting().pop().filter(|_| shared.goes_on())?;
        let known = catch_unwind(AssertUnwindSafe(|| {
            #[cfg(test)]
            shared.begins(job.question.1);
            compute(&job, &mut ready, &shared)
        }));
        let known = known.unwrap_or_else(|_| {
            // Nothing that the work left behind is used again.
            ready.clear();
            Err(lost())
        });
        Some((job.question, known.map(Arc::new)))
    }
}

fn compute(job: &Job, ready: &mut Vec<Ready>, shared: &Shared) -> Result<Answer, Error> {
    let ((version, about), exact) = (&job.question, &job.exact);
    // What the engine itself refuses is a fault of the program, since each question was judged before, and it refuses the
    // same question always.
    let engine = |_: c600_jumble::state::EngineError| unknown();
    let at = match ready.iter().position(|ready| ready.version == *version) {
        Some(at) => at,
        None => {
            let letters = job.written.read(&job.kernel)?;
            let effect = Arc::new(effect_of(&job.kernel, &letters, shared)?);
            if ready.len() == READY {
                ready.remove(0);
            }
            ready.push(Ready { version: version.clone(), letters, effect });
            ready.len() - 1
        }
    };
    let Ready { letters, effect, .. } = &ready[at];
    let tables = levels::tables(exact).map_err(engine)?;
    match *about {
        About::Through(position) => {
            // At the end of the solve nobody reads the answer.
            let mut goes_on = || shared.goes_on();
            let copies = rigid::copies_through(exact, &tables, effect, position, &mut goes_on).map_err(engine)?;
            let copies = copies.ok_or_else(lost)?;
            let rotations: Vec<u16> = copies.iter().map(|copy| copy.rotation).collect();
            let turns = rigid::copy_lengths(exact, letters, &rotations, &mut goes_on).map_err(engine)?;
            let turns = turns.ok_or_else(lost)?;
            let (copies, effect) = (copies.into_iter().zip(turns).collect(), Arc::clone(effect));
            Ok(Answer::Places(Places { exact: Arc::clone(exact), tables, effect, copies }))
        }
        About::Under(rotation) => {
            let letters = rigid::copy_word(exact, letters, rotation).map_err(engine)?;
            let copy = effect_of(&job.kernel, &letters, shared)?;
            if !rigid::is_copy(exact, &tables, effect, &copy, rotation).map_err(engine)? {
                return Err(invalid("The copy of this macro does something else than the macro."));
            }
            let ((record, version), literal) = (version, literal_digest(Alphabet::Full, &letters));
            let mut from =
                format!("The copy of `{record}`, version {version}, under the rotation {rotation} of the puzzle.");
            job.makers.iter().for_each(|makers| from.extend([" ", makers]));
            let source = || word_source(&format!("placed_{}", &literal[..12]), &from, &letters, &[]);
            let source = (letters.len() <= LETTERS).then(source);
            let row = |at: &c600_kernel::SupportRow| {
                Value::Array([i64::from(at.orbit), at.pieces as i64, at.stickers as i64].map(Value::Int).to_vec())
            };
            let effect = Value::Array(copy.support.iter().map(row).collect());
            Ok(Answer::Copy(Placed { own: job.makers.is_none(), literal, letters, effect, source }))
        }
    }
}

/// What `letters` do together. An error when the solve ends before that is known, which nobody reads.
fn effect_of(kernel: &Kernel, letters: &[i64], shared: &Shared) -> Result<Effect, Error> {
    let foreign = || invalid("This macro has a turn that the puzzle does not have.");
    let recipe = recipe_of(kernel, letters).ok_or_else(foreign)?;
    let (none, mut goes_on) = (ProtectedSet::none(), || shared.goes_on());
    let made = kernel.derive_while(ProtectionMode::Net, &kernel.solved(), &recipe, &none, &mut goes_on);
    let (Derivation::Derived(c600_kernel::Derived { effect, .. })
    | Derivation::Refused(c600_kernel::Refused { effect, .. })) = made.map_err(|_| foreign())?.ok_or_else(lost)?;
    Ok(effect)
}

fn recipe_of(kernel: &Kernel, letters: &[i64]) -> Option<Recipe> {
    let step = |turns: &[i64]| {
        let moves = turns.iter().copied().map(Value::Int).collect();
        json::object([("kind", Value::String("word".to_owned())), ("moves", Value::Array(moves))])
    };
    kernel.recipe(&Value::Array(letters.chunks(STEP).map(step).collect())).ok()
}

/// The version of the macro that `asked` names, when it is the one that stands and the puzzle takes copies now.
fn version<S: Store>(layer: &CommandLayer<S>, asked: &MacroRevisionRef) -> Result<Version, Error> {
    if layer.jumbled().is_some() {
        let detail = "A macro is laid on the puzzle with Jumble off.";
        return Err(Error::new(code::RETAINED_TOOL_NEEDS_JUMBLE_OFF, detail));
    }
    let MacroRevisionRef { record, version } = asked;
    let held = layer.records().get(record).filter(|held| held.value.is_some());
    let held = held.ok_or_else(|| invalid(&format!("There is no macro `{record}`.")))?;
    if held.version != *version {
        let detail = format!("`{record}` is at version {} now, not {version}.", held.version);
        return Err(Error::new(code::REVISION_CHANGED, detail));
    }
    Ok((record.clone(), *version))
}

/// What the thread needs for `question`, which no answer is known to yet: here a macro is refused whose word the program
/// takes into no preview, before any of its letters is copied.
fn job<S: Store>(layer: &CommandLayer<S>, question: &Question) -> Result<Job, Error> {
    let exact = layer.exact_context();
    let exact = exact.ok_or_else(|| Error::new(code::ROW_NOT_BUILT, "The model of the puzzle is not loaded."))?;
    let held = layer.record(&question.0 .0).expect("its version stands");
    layer.admit_macro(held)?;
    let (written, makers) = (Written::of(&held.payload)?, layer.makers(&held.provenance));
    Ok(Job { question: question.clone(), written, makers, kernel: Arc::clone(layer.kernel()), exact })
}

/// `macro.places`.
pub(crate) fn places<S: Store>(laying: &Laying, layer: &CommandLayer<S>, asked: &Value) -> Result<Value, Error> {
    let detail = "the places of a macro take the macro, a position, a limit and a rotation to go on after";
    let form = || Error::new(code::ARGUMENT_FORM, detail);
    let fields = asked.as_object().filter(|fields| fields.len() == 4).ok_or_else(form)?;
    let whole = |value: &Value| value.as_i64().and_then(|number| usize::try_from(number).ok());
    let reference = fields.get("macro").and_then(MacroRevisionRef::from_json).ok_or_else(form)?;
    let at = fields.get("at").and_then(Value::as_object).filter(|at| at.len() == 1).ok_or_else(form)?;
    let position = at.get("position").and_then(Value::as_i64).ok_or_else(form)?;
    let limit = fields
        .get("limit")
        .and_then(whole)
        .filter(|limit| (1..=PAGE_LIMIT as usize).contains(limit))
        .ok_or_else(form)?;
    let after = match fields.get("after").ok_or_else(form)? {
        Value::Null => None,
        after => Some(whole(after).filter(|&after| after < ORDER).ok_or_else(form)?),
    };
    let version = version(layer, &reference)?;
    let position = usize::try_from(position).ok().filter(|&position| position < NP);
    let position = position.ok_or_else(|| invalid(&format!("The puzzle has the positions 0 to {}.", NP - 1)))?;
    let question = (version, About::Through(position));
    let page = |places, next, pending| {
        json::object([("places", Value::Array(places)), ("next", next), ("pending", Value::Bool(pending))])
    };
    let answer = laying.ask(&question, || job(layer, &question))?;
    let Some(Answer::Places(found)) = answer.as_deref() else { return Ok(page(Vec::new(), Value::Null, true)) };

    let choices = layer.choices();
    let [a, b] = choices.buffers;
    let target = choices.target.map(|(destination, _)| destination);
    let roles = [("target", target), ("buffer_a", a), ("buffer_b", b)];
    let roles = roles.into_iter().filter_map(|(role, at)| Some((role, usize::try_from(at?).ok()?)));
    let roles: Vec<(&str, usize)> = roles.collect();
    let from = found.copies.partition_point(|(copy, _)| after.is_some_and(|after| usize::from(copy.rotation) <= after));
    let (mut rows, mut bytes, mut next) = (Vec::new(), 0, Value::Null);
    for (copy, turns) in &found.copies[from..] {
        // A pair takes 16 bytes at most, the other fields 100, and the page's own 64.
        bytes += 100 + 16 * copy.moves.len();
        if rows.len() == limit || !rows.is_empty() && bytes + 64 > PLACES_BYTES {
            return Ok(page(rows, next, false));
        }
        let mut holds = Vec::new();
        for &(role, at) in &roles {
            let held = rigid::moves(&found.exact, &found.tables, &found.effect, copy.rotation, at);
            if held.map_err(|_| unknown())? {
                holds.push(Value::String(role.to_owned()));
            }
        }
        let moves = copy.moves.iter().map(|pair| Value::Array(pair.map(|at| Value::Int(at.into())).to_vec()));
        next = Value::Int(copy.rotation.into());
        let mut row = vec![("rotation", next.clone()), ("moves", Value::Array(moves.collect()))];
        row.extend(copy.more.then_some(("more", Value::Bool(true))));
        row.extend([("holds", Value::Array(holds)), ("turns", Value::Int(*turns as i64))]);
        rows.push(Value::Object(row.into_iter().map(|(name, value)| (name.to_owned(), value)).collect()));
    }
    Ok(page(rows, Value::Null, false))
}

/// `macro.placed`. The layer is only mutable because it remembers a copy that is not only the solver's own.
pub(crate) fn placed<S: Store>(laying: &Laying, layer: &mut CommandLayer<S>, asked: &Value) -> Result<Value, Error> {
    let detail =
        "a copy of a macro takes the macro and the number of a rotation, and for a part of its turns a limit and \
                  the turns before the part";
    let form = || Error::new(code::ARGUMENT_FORM, detail);
    let fields = asked.as_object().filter(|fields| [2, 4].contains(&fields.len())).ok_or_else(form)?;
    let whole = |name: &str| fields.get(name)?.as_i64().and_then(|number| usize::try_from(number).ok());
    let reference = fields.get("macro").and_then(MacroRevisionRef::from_json).ok_or_else(form)?;
    let rotation = fields.get("rotation").and_then(Value::as_i64).ok_or_else(form)?;
    let part = match fields.len() {
        2 => None,
        _ => {
            let limit = whole("limit").filter(|limit| (1..=LETTERS).contains(limit)).ok_or_else(form)?;
            Some((whole("after").ok_or_else(form)?, limit))
        }
    };
    let version = version(layer, &reference)?;
    let rotation = u16::try_from(rotation).ok().filter(|&rotation| usize::from(rotation) < ORDER);
    let rotation = rotation.ok_or_else(|| invalid(&format!("The puzzle has the rotations 0 to {}.", ORDER - 1)))?;
    let question = (version, About::Under(rotation));
    let answer = laying.ask(&question, || job(layer, &question))?;
    let told = |fields: [Value; 6], pending| {
        let names = ["letters", "next", "turns", "effect", "source", "notice"];
        let fields = names.into_iter().zip(fields).chain([("pending", Value::Bool(pending))]);
        Value::Object(fields.map(|(name, value)| (name.to_owned(), value)).collect())
    };
    let Some(Answer::Copy(copy)) = answer.as_deref() else { return Ok(told([const { Value::Null }; 6], true)) };

    let turns = copy.letters.len();
    let (letters, next, notice) = match part {
        None if turns > LETTERS => {
            let notice =
                format!("This copy has {turns} turns, which are too many for one answer. Ask for them in parts.");
            (None, None, Some(notice))
        }
        None => (Some(&copy.letters[..]), None, None),
        Some((after, limit)) => {
            let rest = copy.letters.get(after..).filter(|rest| !rest.is_empty()).ok_or_else(form)?;
            let end = after + rest.len().min(limit);
            (Some(&rest[..end - after]), (end < turns).then_some(end), None)
        }
    };
    if letters.is_some() && !copy.own {
        let block = layer.record(&question.0 .0).expect("its version stands").provenance.clone();
        layer.run_handed_out(vec![copy.literal.clone()], &block, None);
    }
    let number = |number: usize| Value::Int(number as i64);
    let fields = [
        letters.map_or(Value::Null, |letters| Value::Array(letters.iter().copied().map(Value::Int).collect())),
        next.map_or(Value::Null, number),
        number(turns),
        copy.effect.clone(),
        copy.source.clone().map_or(Value::Null, Value::String),
        notice.map_or(Value::Null, Value::String),
    ];
    Ok(told(fields, false))
}
