//! What one step moved, `history.moved` (ADR-D03.16, revision 7; K2 P3.33). The window outlines these pieces where they
//! are now while a step of the history is chosen.
//!
//! `{"read": "history.moved", "entry"}` → `{"entry", "count", "orbits": [[orbit, pieces], ...], "mask", "stands"}`, or
//! `{"entry", "pending": true}` while it is worked out: then the window asks again.
//!
//! - `entry` is the number of an action as `history.page` and `solve.tree` give it, on whatever line, applied or undone. An
//!   undo and a redo have no such entry: a number that is none is refused with `KN2:stale.revision_gone`.
//! - The pieces are those that have a sticker in another slot after the whole action than before it, which is the rule of
//!   [`crate::preview::m6h_preview_moved`]: also one that was only turned in its place, and not one that the action's turns
//!   brought back. Here a piece is named by its number, which is that of its home, whereas a preview with Jumble off has the
//!   place that it starts from. Where the piece is now, only the present state says.
//! - `mask` is the base64 (the standard alphabet, with padding) of one bit for each piece: bit `i % 8` of byte `i / 8` is
//!   piece `i`, and bit 0 is the lowest. `orbits` counts them by orbit in rising order, without an orbit that has none; -1
//!   stands for the centres, which no turn moves.
//! - `stands` is a mask of the same form with the places where these pieces are in the present state, each place named by
//!   the piece whose home it is: that is how the core's styles name what they draw. It is of the answer's revision and no
//!   other, and null with Jumble on, where a piece may stand on no place.
//! - An act of the desk and a switch of Jumble moved nothing. A return to a mark and a move to another step moved what
//!   differs between the two states.
//! - A step with Jumble on is refused with `KN5:input.retained_tool_needs_jumble_off`. So is one that came from there. Of a
//!   step that lies behind more times with Jumble on than the layer keeps states for, the answer is
//!   `KN2:stale.revision_gone`, and where the turns do not lead to the states that the journal wrote,
//!   `KN5:consistency.state_hash_mismatch`.
//!
//! What a step did never changes, so an answer stays good after every later action. The last [`KEPT`] are kept while the
//! solve is open. The others are worked out on a thread, which makes the state before the step from the nearest one that it
//! knows and compares it and the one after the step with the digests in the journal. It works on the step first that was
//! asked for last.

use std::collections::BTreeMap;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::TryRecvError;
use std::sync::{Arc, Mutex, PoisonError};

use c600_command::code::{
    ARGUMENT_FORM, ENGINE_LOST, RETAINED_TOOL_NEEDS_JUMBLE_OFF, REVISION_GONE, STATE_HASH_MISMATCH,
};
use c600_command::journal::event_order;
use c600_command::layer::JUMBLE_ON_MODE;
use c600_command::{CommandLayer, Error, Store};
use c600_kernel::json::{self, Value};
use c600_kernel::{Kernel, Snapshot, PIECES};

use super::piece::{Failed, Reader, Source, Turned, LOOK};
use super::{number, text};
use crate::computing::Worker;

/// How many answers are kept, those that are still worked out included.
const KEPT: usize = 8;

/// The answers of one open solve. A clone is the same ones.
#[derive(Clone, Default)]
pub(crate) struct Moved(Arc<Mutex<Held>>);

#[derive(Default)]
struct Held {
    /// The last one asked for is the last one here.
    known: Vec<(u64, Known)>,
    waiting: Arc<Mutex<Vec<Job>>>,
    worker: Option<Worker<(), Option<Done>>>,
    stop: Arc<AtomicBool>,
}

enum Known {
    Pending,
    /// The answer but for `stands`, and the pieces.
    Made(Value, Arc<[bool]>),
    /// Why there is none, and at which head: another one may be nearer.
    Failed(u64, Error),
}

/// An entry, and the states from which the thread can begin.
struct Job {
    entry: u64,
    states: Vec<(u64, Snapshot)>,
}

struct Done {
    entry: u64,
    made: Result<(Value, Arc<[bool]>), Error>,
}

impl Drop for Held {
    /// The thread ends within a few turns, and the worker waits for that.
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

/// The answer of `history.moved`.
pub(super) fn read<S: Store>(
    moved: &Moved,
    source: Option<&Source>,
    layer: &CommandLayer<S>,
    asked: &Value,
) -> Result<Value, Error> {
    let entry = asked.get("entry").and_then(Value::as_i64).and_then(|entry| u64::try_from(entry).ok());
    let entry = entry.filter(|_| asked.as_object().is_some_and(|fields| fields.len() == 1));
    let entry = entry.ok_or_else(|| Error::new(ARGUMENT_FORM, "what a step moved takes the number of its entry"))?;
    if !layer.entry_turned(entry)? {
        return Ok(standing(layer, answer(entry, layer.kernel(), &[false; PIECES]), &[false; PIECES]));
    }
    let head = event_order(&layer.revision().head).unwrap_or(0);
    let mut held = moved.0.lock().unwrap_or_else(PoisonError::into_inner);
    held.land(head);
    let (made, pieces) = held.of(entry, head, source, || layer.standing_states())?;
    drop(held);
    Ok(pieces.map_or(made.clone(), |pieces| standing(layer, made, &pieces)))
}

/// `made` with the places where `pieces` are now.
fn standing<S: Store>(layer: &CommandLayer<S>, mut made: Value, pieces: &[bool]) -> Value {
    let stands = (layer.revision().mode != JUMBLE_ON_MODE).then(|| {
        let (of, mut places) = (layer.kernel().slot_positions(), vec![false; PIECES]);
        for (slot, &label) in layer.snapshot().labels().iter().enumerate() {
            if pieces[of[label as usize] as usize] {
                places[of[slot] as usize] = true;
            }
        }
        text(&base64(&bits(&places)))
    });
    if let Value::Object(fields) = &mut made {
        fields.insert("stands".into(), stands.unwrap_or(Value::Null));
    }
    made
}

impl Held {
    /// Takes what the thread has finished, at the head `head`. What was given up finds no place.
    fn land(&mut self, head: u64) {
        while let Some(worker) = &self.worker {
            match worker.done.try_recv() {
                Ok(Some(Done { entry, made })) => {
                    if let Some((_, known)) = self.known.iter_mut().find(|(of, _)| *of == entry) {
                        *known = made.map_or_else(
                            |error| Known::Failed(head, error),
                            |(value, pieces)| Known::Made(value, pieces),
                        );
                    }
                }
                // It was given up before the thread came to it.
                Ok(None) => {}
                Err(TryRecvError::Empty) => return,
                // The next reading starts another one.
                Err(TryRecvError::Disconnected) => *self = Held::default(),
            }
        }
    }

    fn of(
        &mut self,
        entry: u64,
        head: u64,
        source: Option<&Source>,
        states: impl FnOnce() -> Vec<(u64, Snapshot)>,
    ) -> Result<(Value, Option<Arc<[bool]>>), Error> {
        let at = self.known.iter().position(|(of, _)| *of == entry);
        let known = at.map(|at| self.known.remove(at).1);
        let known = known.filter(|known| !matches!(known, Known::Failed(then, _) if *then != head));
        let fresh = known.is_none();
        if fresh {
            self.start(source)?;
        }
        let known = known.unwrap_or(Known::Pending);
        let answer = match &known {
            Known::Made(value, pieces) => Ok((value.clone(), Some(pieces.clone()))),
            Known::Failed(_, error) => Err(error.clone()),
            Known::Pending => Ok((json::object([("entry", number(entry)), ("pending", Value::Bool(true))]), None)),
        };
        self.known.push((entry, known));
        let gone = self.known.len().saturating_sub(KEPT);
        self.known.drain(..gone);
        {
            let mut waiting = self.waiting.lock().unwrap_or_else(PoisonError::into_inner);
            if fresh {
                waiting.push(Job { entry, states: states() });
            }
            waiting.retain(|job| self.known.iter().any(|(of, _)| *of == job.entry));
            // The thread takes the last one next.
            waiting.sort_by_key(|job| job.entry == entry);
        }
        if fresh {
            // A thread that has ended says so in `Held::land`.
            let _ = self.worker.as_ref().map(|worker| worker.submit(()));
        }
        answer
    }

    fn start(&mut self, source: Option<&Source>) -> Result<(), Error> {
        if self.worker.is_some() {
            return Ok(());
        }
        let lost = || Error::new(ENGINE_LOST, "the thread that works out what a step moved did not start");
        let (source, waiting) = (source.ok_or_else(lost)?.clone(), self.waiting.clone());
        let (mut walker, stop) = (Walker::new(source), self.stop.clone());
        let next = move || waiting.lock().unwrap_or_else(PoisonError::into_inner).pop();
        let work = move |()| next().map(|job| walker.run(job, &|| !stop.load(Ordering::Relaxed)));
        self.worker = Some(Worker::start("c600-shell-moved", work).ok_or_else(lost)?);
        Ok(())
    }
}

/// The answer for `entry`, which moved the pieces of `mask`.
fn answer(entry: u64, kernel: &Kernel, mask: &[bool]) -> Value {
    let mut orbits = BTreeMap::<i32, u64>::new();
    for (piece, _) in mask.iter().enumerate().filter(|(_, moved)| **moved) {
        *orbits.entry(kernel.position_orbits()[piece]).or_default() += 1;
    }
    let row = |(orbit, pieces): (&i32, &u64)| Value::Array(vec![Value::Int((*orbit).into()), number(*pieces)]);
    json::object([
        ("entry", number(entry)),
        ("count", number(orbits.values().sum())),
        ("orbits", Value::Array(orbits.iter().map(row).collect())),
        ("mask", text(&base64(&bits(mask)))),
    ])
}

/// One bit for each of `mask`, the lowest first.
fn bits(mask: &[bool]) -> Vec<u8> {
    let mut bytes = vec![0u8; mask.len().div_ceil(8)];
    mask.iter().enumerate().filter(|(_, on)| **on).for_each(|(at, _)| bytes[at / 8] |= 1 << (at % 8));
    bytes
}

/// Standard base64 with padding.
fn base64(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut written = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for three in bytes.chunks(3) {
        let all = three.iter().chain(&[0; 2]).take(3).fold(0, |all, &byte| all << 8 | usize::from(byte));
        let digit = |n: usize| if n <= three.len() { char::from(DIGITS[all >> (18 - 6 * n) & 63]) } else { '=' };
        written.extend((0..4).map(digit));
    }
    written
}

// ----- the thread

/// The thread's own: what it has read of the journal, and the state that it made last, by its action.
struct Walker {
    reader: Reader,
    last: Option<(u64, Snapshot)>,
}

fn unread(_: Failed) -> Error {
    Error::new(REVISION_GONE, "The record of this step could not be read.")
}

impl Walker {
    fn new(source: Source) -> Walker {
        Walker { reader: Reader::new(source), last: None }
    }

    fn run(&mut self, Job { entry, states }: Job, goes_on: &dyn Fn() -> bool) -> Done {
        let made = catch_unwind(AssertUnwindSafe(|| self.moved(entry, &states, goes_on)));
        let made = made.unwrap_or_else(|_| {
            *self = Walker::new(self.reader.source.clone());
            Err(unread(Failed))
        });
        Done { entry, made }
    }

    fn moved(
        &mut self,
        entry: u64,
        states: &[(u64, Snapshot)],
        goes_on: &dyn Fn() -> bool,
    ) -> Result<(Value, Arc<[bool]>), Error> {
        self.reader.read_on(goes_on).map_err(unread)?;
        // The head after the action number `order`, and whether Jumble was on there. The first action has the number 1.
        let head = |order: u64| match (order as usize).checked_sub(1) {
            None => Ok((0, false)),
            Some(place) => self.reader.look(place, |action| {
                Some((event_order(&action.revision.head)?, action.revision.mode == JUMBLE_ON_MODE))
            }),
        };
        let ((before, came_on), (after, on)) = (head(entry - 1).map_err(unread)?, head(entry).map_err(unread)?);
        if came_on || on {
            let detail = "Jumble was on before or after this step. What a step moved is known only with Jumble off.";
            return Err(Error::new(RETAINED_TOOL_NEEDS_JUMBLE_OFF, detail));
        }
        let digests = |action: &c600_command::Transaction| Some([action.pre.clone(), action.post.clone()]);
        let [pre, post] = self.reader.look(entry as usize - 1, digests).map_err(unread)?;
        let before = self.state(before, &pre, states, goes_on)?;
        let after = self.state(after, &post, states, goes_on)?;
        let (kernel, mut mask) = (&self.reader.source.kernel, vec![false; PIECES]);
        for (&was, _) in before.labels().iter().zip(after.labels()).filter(|(was, is)| was != is) {
            mask[kernel.slot_positions()[was as usize] as usize] = true;
        }
        Ok((answer(entry, kernel, &mask), mask.into()))
    }

    /// The state after the action `node`, which the journal wrote as `digest`, from the nearest of `states` and of the one
    /// that was made last.
    fn state(
        &mut self,
        node: u64,
        digest: &str,
        states: &[(u64, Snapshot)],
        goes_on: &dyn Fn() -> bool,
    ) -> Result<Snapshot, Error> {
        let mut ways = Vec::new();
        for (from, state) in states.iter().chain(&self.last) {
            ways.push((self.way(*from, node).map_err(unread)?, state.clone()));
        }
        ways.sort_by_key(|((back, forward), _)| back.len() + forward.len());
        for (way, state) in ways {
            let Some(letters) = self.letters(way, goes_on).map_err(unread)? else { continue };
            let kernel = &self.reader.source.kernel;
            let labels = play(kernel, state.labels().to_vec(), &letters, goes_on).map_err(unread)?;
            let state = kernel.state_from_labels(labels).filter(|state| state.digest() == digest);
            let detail = "The turns do not lead to the state that the record has at this step.";
            let state = state.ok_or_else(|| Error::new(STATE_HASH_MISMATCH, detail))?;
            self.last = Some((node, state.clone()));
            return Ok(state);
        }
        let detail =
            "What this step moved cannot be worked out: Jumble was on between it and every state that is kept.";
        Err(Error::new(REVISION_GONE, detail))
    }

    /// The actions between two states: back over the first ones, then forward over the second ones, the last first.
    fn way(&self, mut from: u64, mut to: u64) -> Result<(Vec<u64>, Vec<u64>), Failed> {
        let (mut back, mut forward) = (Vec::new(), Vec::new());
        while from != to {
            let (node, passed) = if from > to { (&mut from, &mut back) } else { (&mut to, &mut forward) };
            passed.push(*node);
            // A journal goes back only.
            *node = self.reader.before(*node).filter(|before| before < node).ok_or(Failed)?;
        }
        Ok((back, forward))
    }

    /// The turns of a way, each action's and whether they are taken back; `None` for a way with turns of Jumble. A switch of
    /// Jumble has none of its own.
    fn letters(
        &mut self,
        (back, forward): (Vec<u64>, Vec<u64>),
        goes_on: &dyn Fn() -> bool,
    ) -> Result<Option<Vec<(Arc<[i32]>, bool)>>, Failed> {
        let back = back.into_iter().map(|node| (node, true));
        let mut letters = Vec::new();
        for (node, undone) in back.chain(forward.into_iter().rev().map(|node| (node, false))) {
            match self.reader.turned(node, goes_on)? {
                Turned::Letters(word) => letters.push((word, undone)),
                Turned::Twists(_) => return Ok(None),
            }
        }
        Ok(Some(letters))
    }
}

/// `labels` after the turns `words`.
fn play(
    kernel: &Kernel,
    mut labels: Vec<i32>,
    words: &[(Arc<[i32]>, bool)],
    goes_on: &dyn Fn() -> bool,
) -> Result<Vec<i32>, Failed> {
    let mut held = Vec::new();
    let mut turn = |letter: i32| {
        let (source, destination) = kernel.letter_pairs(letter).ok_or(Failed)?;
        held.clear();
        held.extend(source.iter().map(|&slot| labels[slot as usize]));
        destination.iter().zip(&held).for_each(|(&slot, &label)| labels[slot as usize] = label);
        Ok(())
    };
    for (word, undone) in words {
        for part in 0..word.len().div_ceil(LOOK) {
            if !goes_on() {
                return Err(Failed);
            }
            let part = part * LOOK..word.len().min((part + 1) * LOOK);
            match undone {
                false => word[part].iter().try_for_each(|&letter| turn(letter))?,
                true => word.iter().rev().take(part.end).skip(part.start).try_for_each(|&letter| turn(-letter))?,
            }
        }
    }
    Ok(labels)
}
