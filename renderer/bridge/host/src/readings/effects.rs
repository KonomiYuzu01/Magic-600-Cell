//! What the turns of a macro do together, as the library tells it: for each orbit, how many of its pieces and stickers
//! they carry elsewhere. A word of 10,000 turns takes far longer than a frame, so a thread of its own works it out, once
//! for each word, by the digest that names the word's letters. A reading waits for none: it says that the effect is not
//! known yet, and the window asks again. They are kept while the solve is open, and nothing writes them down.

use std::collections::BTreeMap;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::TryRecvError;
use std::sync::{Arc, Mutex, PoisonError};

use c600_kernel::json::{self, Value};
use c600_kernel::{Derivation, Kernel, ProtectedSet, ProtectionMode};

use crate::computing::Worker;

/// The most effects that are kept, and the most words that wait for theirs.
const KEPT: usize = 4_096;
const WAITING: usize = 200;
/// The most letters of one step of a word (the kernel's).
const STEP: usize = 100_000;

struct Job {
    kernel: Arc<Kernel>,
    literal: String,
    letters: Vec<i64>,
    stop: Arc<AtomicBool>,
}

/// The effects of one open solve. A clone is the same ones.
#[derive(Clone, Default)]
pub(crate) struct Effects(Arc<Mutex<Held>>);

#[derive(Default)]
struct Held {
    stop: Arc<AtomicBool>,
    worker: Option<Worker<Job, (String, Value)>>,
    /// By the literal digest: the rows, null for a word that gives none, and `None` while the thread has it.
    known: BTreeMap<String, Option<Value>>,
    /// How many words the thread has.
    waiting: usize,
}

impl Drop for Held {
    /// The thread ends at its next letter, and the worker waits for that.
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

impl Held {
    /// Takes what the thread has finished.
    fn land(&mut self) {
        while let Some(worker) = &self.worker {
            match worker.done.try_recv() {
                Ok((literal, effect)) => {
                    self.known.insert(literal, Some(effect));
                    self.waiting -= 1;
                }
                Err(TryRecvError::Empty) => return,
                Err(TryRecvError::Disconnected) => {
                    (self.worker, self.waiting) = (None, 0);
                    self.known.retain(|_, effect| effect.is_some());
                }
            }
        }
    }
}

impl Effects {
    /// The effect of the word `letters`, which `literal` names, as rows `[orbit, pieces, stickers]`, and whether it is
    /// still to come. Null without that is a word whose effect the kernel does not give.
    pub(crate) fn of(&self, kernel: &Arc<Kernel>, literal: &str, letters: &[i64]) -> (Value, bool) {
        let mut held = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        held.land();
        if let Some(known) = held.known.get(literal) {
            return known.clone().map_or((Value::Null, true), |effect| (effect, false));
        }
        if held.waiting >= WAITING {
            return (Value::Null, true);
        }
        if held.known.len() >= KEPT {
            held.known.retain(|_, effect| effect.is_none());
        }
        if held.worker.is_none() {
            held.worker = Worker::start("c600-shell-effects", compute);
        }
        let (kernel, stop) = (Arc::clone(kernel), Arc::clone(&held.stop));
        let job = Job { kernel, literal: literal.to_owned(), letters: letters.to_vec(), stop };
        let sent = held.worker.as_ref().is_some_and(|worker| worker.submit(job).is_ok());
        if sent {
            held.known.insert(literal.to_owned(), None);
            held.waiting += 1;
        }
        (Value::Null, sent)
    }
}

fn compute(job: Job) -> (String, Value) {
    let rows = catch_unwind(AssertUnwindSafe(|| rows(&job))).ok().flatten();
    (job.literal, rows.unwrap_or(Value::Null))
}

fn rows(job: &Job) -> Option<Value> {
    let mut goes_on = || !job.stop.load(Ordering::Relaxed);
    if !goes_on() {
        return None;
    }
    let step = |turns: &[i64]| {
        let moves = turns.iter().copied().map(Value::Int).collect();
        json::object([("kind", Value::String("word".to_owned())), ("moves", Value::Array(moves))])
    };
    let kernel = &job.kernel;
    let recipe = kernel.recipe(&Value::Array(job.letters.chunks(STEP).map(step).collect())).ok()?;
    let none = ProtectedSet::none();
    let made = kernel.derive_while(ProtectionMode::Net, &kernel.solved(), &recipe, &none, &mut goes_on).ok()??;
    let (Derivation::Derived(c600_kernel::Derived { effect, .. })
    | Derivation::Refused(c600_kernel::Refused { effect, .. })) = made;
    let row = |orbit: i32, counts: [usize; 2]| {
        let counts = counts.map(|count| Value::Int(count as i64));
        Value::Array([Value::Int(orbit.into())].into_iter().chain(counts).collect())
    };
    Some(Value::Array(effect.support.iter().map(|at| row(at.orbit, [at.pieces, at.stickers])).collect()))
}
