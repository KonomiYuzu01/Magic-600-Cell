//! K2 P7-03: the live observation of the open jumbled solve (a draft). While the solve has Jumble on, the host keeps one
//! observation of the adopted head (`c600_display::jumble::observations`): the totals, the heights, the state of each of
//! the 600 caps, the contact classes, and each piece's pose with the pose's style row.
//!
//! - **Off the frame thread.** One worker thread reads a copy of the state ([`Run`]); no call waits for it, except the
//!   handle's destruction, which ends it first. [`ShellHost::observe`] compares what is open now with what is read,
//!   takes an ended read and starts the next one. It runs with each poll and at a solve's end.
//! - **Its key** ([`Key`]) is the solve's opening, session and epoch, the adopted state's digest and the menu. A read of
//!   another key is ended through its flag and never published; the next one starts once its thread has ended, for the
//!   key of that moment, so that many heads in a row leave one read. The two newest answers are kept, so an undo to the
//!   state before gives that state's again.
//! - **The named cap** is the window's (its `jumble.cap.name`): the question names it ([`m6h_observation`]), and the host
//!   keeps no name of its own. The cap's reading comes from the published observation, so another cap ends no read and
//!   needs none.
//! - **An error is an answer**: `failed` with its words, once for its key; a panic of the worker ends as one too.
//!
//! ## The answer, version 1
//!
//! | Field | Type | Meaning |
//! | --- | --- | --- |
//! | `version` | 1 | |
//! | `counter` | int | The number of this answer; another one says that the answer changed. |
//! | `state` | `off`, `pending`, `complete`, `incomplete`, `failed` | `off` without an open solve that has Jumble on; `incomplete` when the exact arithmetic left a row undecided under its budget. |
//! | `key` | object or null | `{opening, session, epoch, digest, menu, cap}`, `opening` as a receipt has it and `cap` the named one or null; null when `off`. |
//! | `revision` | int | The adopted engine revision, which the frames name. |
//! | `protection_revision` | int or null | The solve's protection revision as it is now: a change of the locks or of the policy changes what a turn may do and not what is observed. |
//! | `message` | string or null | Why it `failed`. |
//! | `observation` | object or null | The observation's canonical metadata when `complete` or `incomplete`, else null. A cap with the status `uncertain` is pending and has no counts; `contacts.use` says that the classes are for display. |

use std::collections::VecDeque;
use std::ptr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::JoinHandle;

use c600_command::layer::JUMBLE_ON_MODE;
use c600_display::jumble::observations::{live_observation_until, LiveObservation};
use c600_display::jumble::Missing;
use c600_jumble::model::{NP, POLES};
use c600_jumble::observe::Batch;
use c600_jumble::state::{Cancel, State};
use c600_jumble::Context as Exact;
use c600_kernel::json::{self, Value};

use crate::results::RESULTS_VERSION;
use crate::turns::{Head, Turns};
use crate::{with_host, ShellHost, M6H_E_INVALID_ARGUMENT, M6H_E_UNAVAILABLE, M6H_NONE};

/// The answers kept: the present state's and the one before it.
const KEPT: usize = 2;
/// The seam cells between two looks of the enumeration at its flag.
const BATCH: Batch = Batch { chunk: 1 << 12, budget: None, cancel_after: None };

/// What a test runs on the worker's thread before a read, given the state's digest: it may hold the read, fail it or panic.
pub type Before = Arc<dyn Fn(&str) -> Result<(), String> + Send + Sync>;

/// What an observation is of. The named cap is not in it: its reading is taken from the observation.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Key {
    opening: String,
    session: String,
    epoch: u64,
    digest: String,
    menu: String,
}

/// The open solve as it was when the host last held it: a key batch in flight has it meanwhile.
struct Solve {
    session: String,
    epoch: u64,
    digest: String,
    menu: String,
    jumble: bool,
    protection: u64,
}

impl Solve {
    fn of(turns: &Turns) -> Solve {
        let revision = &turns.position().revision;
        Solve {
            session: revision.session.clone(),
            epoch: revision.epoch,
            digest: revision.digest.clone(),
            menu: turns.menu_set().to_owned(),
            jumble: revision.mode == JUMBLE_ON_MODE,
            protection: revision.protection,
        }
    }
}

/// An adopted head as a read gets it, shared until the worker copies it.
type Input = Arc<(Arc<Exact>, State)>;

/// A published observation: its metadata's canonical text before and after the two fields of the named cap.
struct Seen {
    live: LiveObservation,
    head: String,
    tail: String,
}

impl Seen {
    fn new(live: LiveObservation) -> Result<Seen, Missing> {
        // Every cap has its reading, so that naming one later cannot fail.
        (0..POLES as u32).try_for_each(|cap| live.named(cap).map(|_| ()))?;
        let Value::Object(mut head) = live.canonical_metadata() else {
            return Err(Missing::Engine("the observation's metadata is no object".to_owned()));
        };
        let mut tail = head.split_off("named_cap");
        tail.retain(|field, _| field != "named_cap" && field != "named_cap_summary");
        let fields = |map| {
            let text = Value::Object(map).canonical();
            text[1..text.len() - 1].to_owned()
        };
        Ok(Seen { head: fields(head), tail: fields(tail), live })
    }

    fn text(&self, cap: Option<u32>) -> String {
        let named = cap.and_then(|cap| self.live.named(cap).ok()).map_or(Value::Null, |named| named.to_json());
        let (cap, named) = (number(cap).canonical(), named.canonical());
        format!("{{{},\"named_cap\":{cap},\"named_cap_summary\":{named},{}}}", self.head, self.tail)
    }
}

/// How a read ended: with an observation, or with the words of its failure.
type Ended = Result<Seen, String>;

/// The read on the worker's thread. Dropping it ends the read and waits for the thread.
struct Run {
    key: Key,
    cancel: Arc<AtomicBool>,
    thread: Option<JoinHandle<Option<Ended>>>,
}

impl Run {
    fn start(key: Key, input: Input, before: Option<Before>, budget: Option<u64>) -> std::io::Result<Run> {
        let cancel = Arc::new(AtomicBool::new(false));
        let (flag, digest) = (cancel.clone(), key.digest.clone());
        let read = move || {
            // The hook stays with the thread until it ends.
            if let Some(Err(error)) = before.as_ref().map(|before| before(&digest)) {
                return Some(Err(error));
            }
            let (exact, state) = &*input;
            let live = live_observation_until(exact, &mut state.clone(), None, &BATCH, budget, Cancel(Some(&flag)));
            match live.and_then(Seen::new) {
                Ok(seen) if seen.live.state_digest == digest => Some(Ok(seen)),
                Ok(_) => Some(Err("the observation is of another state than the adopted one".to_owned())),
                Err(Missing::Incomplete { status, .. }) if status == "cancelled" => None,
                Err(Missing::Engine(error)) => Some(Err(error)),
                Err(missing) => Some(Err(format!("{missing:?}"))),
            }
        };
        let thread = std::thread::Builder::new().name("c600-shell-observation".to_owned()).spawn(read)?;
        Ok(Run { key, cancel, thread: Some(thread) })
    }

    fn ended(&self) -> bool {
        self.thread.as_ref().is_none_or(JoinHandle::is_finished)
    }

    /// The outcome of an ended read; `None` when it was cancelled.
    fn take(&mut self) -> Option<Ended> {
        self.thread.take()?.join().unwrap_or_else(|panic| {
            let words = panic.downcast_ref::<String>().map(String::as_str).or(panic.downcast_ref::<&str>().copied());
            Some(Err(format!("the observation panicked: {}", words.unwrap_or("no words"))))
        })
    }
}

impl Drop for Run {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// What the answer says, by which the counter knows that it changed.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Said {
    state: &'static str,
    key: Option<Key>,
    cap: Option<u32>,
    revision: u64,
    protection: Option<u64>,
}

/// The handle's observation. See the module's documentation.
#[derive(Default)]
pub struct Observation {
    #[doc(hidden)]
    pub before: Option<Before>,
    /// The budget of each cap's classification; `None`, the product's, lets every one be decided.
    #[doc(hidden)]
    pub budget: Option<u64>,
    /// The heads handed to the display with their engine revisions, from the adopted one on; `None` with Jumble off.
    handed: VecDeque<(u64, Option<Input>)>,
    solve: Option<Solve>,
    cap: Option<u32>,
    run: Option<Run>,
    /// The newest answers, the last used one last.
    kept: VecDeque<(Key, Ended)>,
    said: Option<Said>,
    counter: u64,
}

impl Observation {
    /// `head` was handed to the display at engine revision `revision`.
    pub(crate) fn handed(&mut self, revision: u64, head: &Head) {
        let input = match head {
            Head::Retained(_) => None,
            Head::Jumbled(exact, state) => Some(Arc::new((exact.clone(), state.clone()))),
        };
        self.handed.push_back((revision, input));
    }

    /// The kept answer of `key`, which becomes the last used one.
    fn kept(&mut self, key: &Key) -> Option<&Ended> {
        let at = self.kept.iter().position(|(of, _)| of == key)?;
        let found = self.kept.remove(at)?;
        self.kept.push_back(found);
        self.kept.back().map(|(_, ended)| ended)
    }

    fn keep(&mut self, key: Key, ended: Ended) {
        self.kept.push_back((key, ended));
        while self.kept.len() > KEPT {
            self.kept.pop_front();
        }
    }

    /// Ends a read of another key than `key`, and keeps the outcome of an ended one of `key`.
    fn land(&mut self, key: Option<&Key>) {
        let Some(run) = &mut self.run else { return };
        if Some(&run.key) != key {
            run.cancel.store(true, Ordering::Relaxed);
        }
        if run.ended() {
            let ended = run.take().filter(|_| Some(&run.key) == key);
            let of = run.key.clone();
            self.run = None;
            if let Some(ended) = ended {
                self.keep(of, ended);
            }
        }
    }

    /// Says `said` from now on.
    fn say(&mut self, said: Said) {
        if self.said.as_ref() != Some(&said) {
            self.said = Some(said);
            self.counter += 1;
        }
    }

    /// The published observation that the answer gives.
    fn seen(&self) -> Option<&Seen> {
        let key = self.said.as_ref()?.key.as_ref()?;
        self.kept.iter().find(|(of, _)| of == key)?.1.as_ref().ok()
    }

    fn answer(&self) -> String {
        let Some(said) = &self.said else { return "null".to_owned() };
        let key = said.key.as_ref().map_or(Value::Null, |key| {
            json::object([
                ("opening", Value::String(key.opening.clone())),
                ("session", Value::String(key.session.clone())),
                ("epoch", Value::Int(key.epoch as i64)),
                ("digest", Value::String(key.digest.clone())),
                ("menu", Value::String(key.menu.clone())),
                ("cap", number(said.cap)),
            ])
        });
        let failure =
            self.kept.iter().find(|(of, _)| Some(of) == said.key.as_ref()).and_then(|(_, ended)| ended.as_ref().err());
        let message = failure.map_or(Value::Null, |words| Value::String(words.clone()));
        format!(
            "{{\"counter\":{},\"key\":{},\"message\":{},\"observation\":{},\"protection_revision\":{},\"revision\":{},\"state\":\"{}\",\"version\":{RESULTS_VERSION}}}",
            self.counter,
            key.canonical(),
            message.canonical(),
            self.seen().map_or_else(|| "null".to_owned(), |seen| seen.text(said.cap)),
            number(said.protection).canonical(),
            said.revision,
            said.state,
        )
    }
}

fn number(value: Option<impl Into<u64>>) -> Value {
    value.map_or(Value::Null, |value| Value::Int(value.into() as i64))
}

impl ShellHost {
    /// Brings the observation to the solve that is open and the head that is adopted now, and returns at once.
    pub(crate) fn observe(&mut self) {
        let (revision, awaited) = (self.revision, self.awaited.is_some());
        let observation = &mut self.observation;
        if let Some(turns) = &self.turns {
            observation.solve = Some(Solve::of(turns));
        } else if !self.keys.flying() {
            observation.solve = None;
        }
        // A head past the adopted one is adopted later only while a build is awaited.
        observation.handed.retain(|&(at, _)| at == revision || at > revision && awaited);
        observation.kept.retain(|(key, _)| key.opening == self.opening);
        // A new solve's first head is adopted at its start; until then the display still has the solve before it.
        let adopted = observation.handed.front().filter(|&&(at, _)| at == revision && revision >= self.start);
        let input = adopted.and_then(|(_, input)| input.clone());
        let solve = observation.solve.as_ref().filter(|solve| solve.jumble);
        let key = solve.map(|solve| Key {
            opening: self.opening.clone(),
            session: solve.session.clone(),
            epoch: solve.epoch,
            digest: input.as_ref().and_then(|_| self.digests.get(&revision)).unwrap_or(&solve.digest).clone(),
            menu: solve.menu.clone(),
        });
        let protection = observation.solve.as_ref().map(|solve| solve.protection);
        observation.land(key.as_ref());
        let mut state = "off";
        if let (Some(key), Some(input)) = (&key, input) {
            if observation.kept(key).is_none() && observation.run.is_none() {
                match Run::start(key.clone(), input, observation.before.clone(), observation.budget) {
                    Ok(run) => observation.run = Some(run),
                    Err(error) => observation.keep(key.clone(), Err(format!("the observation did not start: {error}"))),
                }
            }
        }
        if let Some(key) = &key {
            state = match observation.kept(key) {
                None => "pending",
                Some(Err(_)) => "failed",
                Some(Ok(seen)) if seen.live.complete => "complete",
                Some(Ok(_)) => "incomplete",
            };
        }
        let cap = observation.cap;
        observation.say(Said { state, key, cap, revision, protection });
    }
}

/// The observation of the open solve with the cap `cap` named (0 to 599, or [`M6H_NONE`] for none), as the module's
/// documentation gives it. `*out_counter`, when not null, gets the answer's number; only when that is not `known` does
/// [`crate::m6h_answer`] give the answer, so a caller asks each frame with the number it has read (0 before the first)
/// and reads only a changed one. The call waits for nothing. Another cap answers [`M6H_E_INVALID_ARGUMENT`] and changes
/// nothing.
///
/// # Safety
///
/// `handle` is a live handle that no other thread is using; `out_counter` is null or writable.
#[no_mangle]
pub unsafe extern "C" fn m6h_observation(handle: *mut ShellHost, cap: u32, known: u64, out_counter: *mut u64) -> i32 {
    // SAFETY: the contract.
    unsafe {
        with_host(handle, |shell| {
            if cap != M6H_NONE && cap as usize >= POLES {
                return Err((M6H_E_INVALID_ARGUMENT, format!("{cap} is not a cap")));
            }
            shell.observation.cap = (cap != M6H_NONE).then_some(cap);
            shell.observe();
            let counter = shell.observation.counter;
            if counter != known {
                shell.answer = shell.observation.answer();
            }
            if !out_counter.is_null() {
                out_counter.write(counter);
            }
            Ok(())
        })
    }
}

/// Copies the pose number of each piece, an index into the `poses` of the answer with the number `counter`
/// ([`m6h_observation`]), as 177,120 u32. `*out_count` gets that count; a null `buffer` or a smaller `capacity` answers
/// [`M6H_E_INVALID_ARGUMENT`] and writes nothing else. An answer that is no longer the present one, or has no
/// observation, answers [`M6H_E_UNAVAILABLE`] with the count 0.
///
/// # Safety
///
/// `handle` is a live handle that no other thread is using; `buffer` is null or points to `capacity` writable u32s;
/// `out_count` is writable.
#[no_mangle]
pub unsafe extern "C" fn m6h_observation_poses(
    handle: *mut ShellHost,
    counter: u64,
    buffer: *mut u32,
    capacity: u32,
    out_count: *mut u32,
) -> i32 {
    if out_count.is_null() {
        return M6H_E_INVALID_ARGUMENT;
    }
    // SAFETY: the contract.
    unsafe {
        out_count.write(0);
        with_host(handle, |shell| {
            let observation = &shell.observation;
            let Some(seen) = observation.seen().filter(|_| observation.counter == counter) else {
                return Err((M6H_E_UNAVAILABLE, format!("answer {counter} is not a present observation")));
            };
            out_count.write(NP as u32);
            if buffer.is_null() || (capacity as usize) < NP {
                return Err((M6H_E_INVALID_ARGUMENT, format!("the pose numbers need room for {NP}")));
            }
            ptr::copy_nonoverlapping(seen.live.pose_ids.as_ptr(), buffer, NP);
            Ok(())
        })
    }
}
