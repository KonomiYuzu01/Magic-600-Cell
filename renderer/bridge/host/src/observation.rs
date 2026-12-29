//! K2 P7-03: the live observation of the open jumbled solve (a draft). While the solve has Jumble on, the window may ask
//! for an observation of its present head (`c600_display::jumble::observations`): the totals, the heights, the state of
//! each of the 600 caps, the contact classes, and each piece's pose with the pose's style row.
//!
//! - **Only a question reads.** [`m6h_observation`] starts the read of the present head once the display has adopted it.
//!   Without a question there is no thread and no copy of a state, whatever the number of heads.
//! - **Off the frame thread.** One worker thread reads a copy of the state ([`Run`]); no call waits for it, except the
//!   handle's destruction, which ends it first.
//! - **One answer is of one head**, the open solve's present one ([`Present`]), which the host notes with each step that
//!   reaches it ([`Observation::stands`]) and so also has while a key batch holds the session. Until the display has
//!   adopted that head the answer is `pending`, also when its numbers are kept.
//! - **Its key** ([`Key`]) is the solve's opening, session and epoch, the state's digest and the menu. A new head ends the
//!   read of another key at once through its flag, and nothing of that read is published. The next question starts the
//!   next read once the thread has ended, so that many heads in a row leave one read. The two newest answers are kept, so
//!   an undo to the state before gives that state's again.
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
//! | `revision` | int | The engine revision that shows the key's head: the adopted one, which the frames name, or a later one while the answer is `pending` or `off` because the display has not adopted the present head yet. |
//! | `protection_revision` | int or null | The solve's protection revision as it is now: a change of the locks or of the policy changes what a turn may do and not what is observed. |
//! | `message` | string or null | Why it `failed`. |
//! | `early` | object or null | While pending, the adopted state's digest, off-lattice count, heights and number of domains. |
//! | `observation` | object or null | The observation's canonical metadata when `complete` or `incomplete`, else null. A cap with the status `uncertain` is pending and has no counts; `contacts.use` says that the classes are for display. |

use std::cell::Cell;
use std::collections::VecDeque;
use std::ptr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};
use std::thread::JoinHandle;

use c600_command::layer::JUMBLE_ON_MODE;
use c600_command::Revision;
use c600_display::jumble::observations::{live_observation_parts, LiveObservation};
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

/// What a test runs on the worker's thread, given the state's digest, the number of the read's look at its flag, and the
/// flag: before the read with the number 0, where an error fails the read, and at each look before the flag is read. It
/// may hold the read there, or panic. The marker u64::MAX comes just after the first part is ready.
pub type Probe = Arc<dyn Fn(&str, u64, &AtomicBool) -> Result<(), String> + Send + Sync>;

/// What an observation is of. The named cap is not in it: its reading is taken from the observation.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Key {
    opening: String,
    session: String,
    epoch: u64,
    digest: String,
    menu: String,
}

/// The open solve's present head, as the newest step that reached the host left it.
struct Present {
    key: Key,
    jumble: bool,
    protection: u64,
    /// The engine revision that shows it first.
    at: u64,
}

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
    early: Arc<OnceLock<Arc<str>>>,
    cancel: Arc<AtomicBool>,
    thread: Option<JoinHandle<Option<Ended>>>,
}

impl Run {
    /// Starts the read of `state`, the head that `key` names.
    fn start(
        key: Key,
        exact: Arc<Exact>,
        mut state: State,
        probe: Option<Probe>,
        budget: Option<u64>,
    ) -> std::io::Result<Run> {
        let cancel = Arc::new(AtomicBool::new(false));
        let early = Arc::new(OnceLock::new());
        let first = early.clone();
        let (flag, digest) = (cancel.clone(), key.digest.clone());
        let read = move || {
            // The probe stays with the thread until it ends.
            let probed = |look| probe.as_ref().map_or(Ok(()), |probe| probe(&digest, look, &flag));
            if let Err(error) = probed(0) {
                return Some(Err(error));
            }
            if flag.load(Ordering::Relaxed) {
                return None;
            }
            let looks = Cell::new(0);
            let stopped = || {
                if flag.load(Ordering::Relaxed) {
                    return true;
                }
                looks.set(looks.get() + 1);
                if probe.is_some() {
                    let _ = probed(looks.get());
                } else if looks.get() % 4096 == 0 {
                    std::thread::yield_now();
                }
                flag.load(Ordering::Relaxed)
            };
            let publish = |part: Value| {
                if part.get("state_digest").and_then(Value::as_str) == Some(digest.as_str())
                    && !flag.load(Ordering::Relaxed)
                {
                    let _ = first.set(Arc::from(part.canonical()));
                    let _ = probed(u64::MAX);
                }
            };
            let live = live_observation_parts(
                &exact,
                &mut state,
                None,
                &BATCH,
                budget,
                Cancel(Some(&stopped)),
                usize::MAX,
                publish,
            );
            match live.and_then(Seen::new) {
                Ok(seen) if seen.live.state_digest == digest => Some(Ok(seen)),
                Ok(_) => Some(Err("the observation is of another state than the adopted one".to_owned())),
                Err(Missing::Incomplete { status, .. }) if status == "cancelled" => None,
                Err(Missing::Engine(error)) => Some(Err(error)),
                Err(missing) => Some(Err(format!("{missing:?}"))),
            }
        };
        let thread = std::thread::Builder::new().name("c600-shell-observation".to_owned()).spawn(read)?;
        Ok(Run { key, early, cancel, thread: Some(thread) })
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
    early: Option<Arc<str>>,
    key: Option<Key>,
    cap: Option<u32>,
    revision: u64,
    protection: Option<u64>,
}

/// The handle's observation. See the module's documentation.
#[derive(Default)]
pub struct Observation {
    #[doc(hidden)]
    pub probe: Option<Probe>,
    /// The budget of each cap's classification; `None`, the product's, lets every one be decided.
    #[doc(hidden)]
    pub budget: Option<u64>,
    present: Option<Present>,
    cap: Option<u32>,
    run: Option<Run>,
    /// The newest answers, the last used one last.
    kept: VecDeque<(Key, Ended)>,
    said: Option<Said>,
    counter: u64,
}

impl Observation {
    /// The solve of `opening` stands at `now` under the menu `menu` from here on, first shown at the engine revision `at`.
    /// The read of another head ends.
    pub(crate) fn stands(&mut self, opening: &str, menu: &str, now: &Revision, at: u64) {
        let key = Key {
            opening: opening.to_owned(),
            session: now.session.clone(),
            epoch: now.epoch,
            digest: now.digest.clone(),
            menu: menu.to_owned(),
        };
        self.present = Some(Present { key, jumble: now.mode == JUMBLE_ON_MODE, protection: now.protection, at });
        self.land();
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

    /// Ends a read of another head than the present one, and keeps the outcome of an ended read of that one.
    fn land(&mut self) {
        let Some(run) = &mut self.run else { return };
        let key = self.present.as_ref().filter(|present| present.jumble).map(|present| &present.key);
        if Some(&run.key) != key {
            run.cancel.store(true, Ordering::Relaxed);
        }
        if run.ended() {
            // Undo can bring the very same key back before its cancelled worker has exited.
            let ended = run.take().filter(|_| !run.cancel.load(Ordering::Relaxed));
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

    /// How the read of the head that the answer names ended; none while the answer is pending.
    fn ended(&self) -> Option<&Ended> {
        let key = self.said.as_ref().filter(|said| said.state != "pending")?.key.as_ref()?;
        self.kept.iter().find(|(of, _)| of == key).map(|(_, ended)| ended)
    }

    /// The published observation that the answer gives.
    fn seen(&self) -> Option<&Seen> {
        self.ended()?.as_ref().ok()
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
        let failure = self.ended().and_then(|ended| ended.as_ref().err());
        let message = failure.map_or(Value::Null, |words| Value::String(words.clone()));
        format!(
            "{{\"counter\":{},\"early\":{},\"key\":{},\"message\":{},\"observation\":{},\"protection_revision\":{},\"revision\":{},\"state\":\"{}\",\"version\":{RESULTS_VERSION}}}",
            self.counter,
            said.early.as_deref().unwrap_or("null"),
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
    /// Brings the observation to the open solve's present head and returns at once. Only a question (`asked`) starts a
    /// read: that head's, once the display has adopted it, if it has no answer yet and the read before it has ended.
    pub(crate) fn observe(&mut self, asked: bool) {
        let observation = &mut self.observation;
        observation.present.take_if(|present| present.key.opening != self.opening);
        observation.kept.retain(|(key, _)| key.opening == self.opening);
        observation.land();
        let (cap, mut state) = (observation.cap, "off");
        let Some(present) = &observation.present else {
            return observation.say(Said {
                state,
                early: None,
                key: None,
                cap,
                revision: self.revision,
                protection: None,
            });
        };
        let (revision, protection) = (present.at.max(self.revision), Some(present.protection));
        let shown = revision == self.revision && self.digests.get(&revision) == Some(&present.key.digest);
        let key = present.jumble.then(|| present.key.clone());
        if let Some(key) = &key {
            if asked && shown && observation.run.is_none() && observation.kept(key).is_none() {
                // While a key batch holds the session, the question after it starts the read.
                if let Some(Ok(Head::Jumbled(exact, state))) = self.turns.as_mut().map(Turns::head) {
                    match Run::start(key.clone(), exact, state, observation.probe.clone(), observation.budget) {
                        Ok(run) => observation.run = Some(run),
                        Err(error) => {
                            observation.keep(key.clone(), Err(format!("the observation did not start: {error}")))
                        }
                    }
                }
            }
            state = match observation.kept(key).filter(|_| shown) {
                None => "pending",
                Some(Err(_)) => "failed",
                Some(Ok(seen)) if seen.live.complete => "complete",
                Some(Ok(_)) => "incomplete",
            };
        }
        let early = observation
            .run
            .as_ref()
            .filter(|run| {
                shown && state == "pending" && Some(&run.key) == key.as_ref() && !run.cancel.load(Ordering::Relaxed)
            })
            .and_then(|run| run.early.get().cloned());
        observation.say(Said { state, early, key, cap, revision, protection });
    }
}

/// The observation of the open solve with the cap `cap` named (0 to 599, or [`M6H_NONE`] for none), as the module's
/// documentation gives it. `*out_counter`, when not null, gets the answer's number; only when that is not `known` does
/// [`crate::m6h_answer`] give the answer, so a caller asks each frame with the number it has read (0 before the first)
/// and reads only a changed one. No other call starts a read, and this one waits for nothing. Another cap answers
/// [`M6H_E_INVALID_ARGUMENT`] and changes nothing.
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
            shell.observe(true);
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
            shell.observe(false);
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
