//! Brief SF2 (27 Nov 2026): the key path off the frame thread ([`crate::m6h_key_post`], [`crate::m6h_key_poll`]).
//!
//! A posted key waits in the host's queue in press order. When no batch is in flight, the host hands the session's
//! [`Turns`] and every waiting input to its one key worker thread, which routes them in order exactly as the
//! synchronous [`crate::m6h_key_down`] does (the armed row first, at the head the key will twist, then the key, then
//! the layer's jobs) and hands `Turns` back with one [`Done`] per input. Only the frame thread applies a `Done` (the
//! adoption it defers, the receipts, the answer it queues for the poll), so nothing the frames show moves before its
//! commit answer exists. While `Turns` is away, every call that needs the session waits for the batch, a call that
//! writes the session also routes the inputs still waiting first, and a presentation report waits in
//! [`Keys::reports`]. Nothing here changes what the session writes or its order.
//!
//! An input can take long: the undo of a scramble, by its key, or a row that the window handed over for that reason
//! ([`crate::acts`]; K2, 29 Dec 2026). The worker says so before it does any of it, and then how far it is ([`Long`]).
//! From then on no call waits for it: one that needs the session is refused at once ([`Long::refusal`]), and so is a key
//! that was pressed behind it. Only the end of the session waits, so that nothing that was begun is lost.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender, TryRecvError};
use std::sync::{Arc, OnceLock};

use c600_command::code::LANE_FULL;
use c600_command::keys::Pressed;
use c600_command::{Far, PresentedFrame as LayerFrame};
use c600_display::plan::TransformInput;
use c600_kernel::json::Value;

use crate::results::{JobRow, Step};
use crate::turns::{Press, Turns};

/// One posted input, in press order.
pub(crate) enum Input {
    /// A key-down; `arm` is the `(cap, item)` whose certified row the shell sweeps, read just before the key, and
    /// `pressed` what the window had when the key went down (P4-02).
    Down {
        chord: String,
        repeat: bool,
        arm: Option<(u32, u64)>,
        pressed: Pressed,
    },
    Up(String),
    FocusLost,
    /// Whether a text field has the keyboard from here on.
    Focus(bool),
    /// A row of the solver's, and the input of theirs that began it ([`crate::evidence::pressed`]).
    Act {
        row: String,
        args: Value,
        press: u64,
    },
}

pub(crate) struct Posted {
    pub ticket: u64,
    pub input: Input,
}

/// What the worker did with one posted input.
pub(crate) struct Done {
    pub ticket: u64,
    /// True for a key-down and a row, which the poll always answers; another input is answered only when it failed.
    pub down: bool,
    pub press: Result<Press, String>,
    /// What the input and the layer's jobs after it did ([`Turns::take_steps`]), which the frame thread applies: a step
    /// that moved the state holds the head to adopt.
    pub steps: Vec<Step>,
    /// The armed row, read at the head before the key.
    pub row: Option<Result<Option<TransformInput>, String>>,
}

/// An input in flight that takes long, as far as the worker is with it.
pub(crate) struct Long {
    pub ticket: u64,
    pub row: String,
    /// How many of its turns are done.
    pub done: AtomicU64,
    pub total: u64,
}

impl Long {
    /// What it is, in the solver's words.
    pub fn what(&self) -> &'static str {
        match self.row.as_str() {
            "session.undo" => "a long undo",
            "session.redo" => "a long redo",
            "session.rollback" | "session.checkpoint.restore" => "a long return",
            _ => "a long commit",
        }
    }

    /// What a call that needs the session answers meanwhile.
    pub fn refusal(&self) -> String {
        format!("{LANE_FULL}: the session is still busy with {}", self.what())
    }
}

/// Where the worker is with a long input, for a test that holds it there ([`crate::ShellHost::watch_acts`]).
#[doc(hidden)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ActStep {
    /// So many of its turns are done; at 0 nothing is.
    Turned(u64),
    /// It is written, and the frame thread has not heard of it.
    Written,
}

#[doc(hidden)]
pub type Watch = Arc<dyn Fn(ActStep) + Send + Sync>;

/// An applied input's answer, waiting for [`crate::m6h_key_poll`].
pub(crate) struct Answer {
    pub ticket: u64,
    pub code: i32,
    pub error: String,
    pub press: u32,
    pub engine_revision: u64,
    /// The armed row and the engine revision handed to the head it was read at.
    pub row: Option<(TransformInput, u64)>,
}

type Batch = (Turns, Vec<Posted>, Option<Watch>);
type Back = (Turns, Vec<Done>);

/// What the worker says: an input takes long and is not begun yet, or the batch is done.
enum Word {
    Long(Arc<Long>),
    Back(Box<Back>),
}

/// How long [`Keys::land`] waits for the batch in flight.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Wait {
    No,
    /// Until it is back, or known to take long.
    Short,
    End,
}

/// What [`Keys::land`] found: no batch, one that still runs, or its outcome.
pub(crate) enum Landing {
    Free,
    Flies,
    Back(Box<Back>),
}

/// The key worker: one thread, started with the first batch, that routes each batch in order.
struct Worker {
    to: Sender<Batch>,
    from: Receiver<Word>,
}

impl Worker {
    fn start() -> Option<Worker> {
        let (to, inbox) = channel::<Batch>();
        let (outbox, from) = channel::<Word>();
        let run = move || {
            while let Ok((mut turns, batch, watch)) = inbox.recv() {
                let done = work(&mut turns, batch, &outbox, watch);
                if outbox.send(Word::Back(Box::new((turns, done)))).is_err() {
                    return;
                }
            }
        };
        std::thread::Builder::new().name("turn-keys".to_owned()).spawn(run).ok()?;
        Some(Worker { to, from })
    }
}

/// Routes a batch in order, and tells `outbox` of an input that takes long. The host has refused the keys behind that one
/// ([`Keys::refused`]).
fn work(turns: &mut Turns, batch: Vec<Posted>, outbox: &Sender<Word>, watch: Option<Watch>) -> Vec<Done> {
    let (at, long) = (Arc::new(AtomicU64::new(0)), Arc::new(OnceLock::<Arc<Long>>::new()));
    let (ticket, said, outbox, step) = (at.clone(), long.clone(), outbox.clone(), watch.clone());
    turns.watch_effort(Some(Arc::new(move |far: &Far<'_>| {
        let long = said.get_or_init(|| {
            let (ticket, done) = (ticket.load(Ordering::Relaxed), AtomicU64::new(0));
            let long = Arc::new(Long { ticket, row: far.row.to_owned(), done, total: far.total });
            // An input whose window is gone is done all the same.
            let _ = outbox.send(Word::Long(long.clone()));
            long
        });
        long.done.store(far.done, Ordering::Relaxed);
        step.iter().for_each(|step| step(ActStep::Turned(far.done)));
    })));
    let mut done = Vec::with_capacity(batch.len());
    for posted in batch {
        if long.get().is_some() && matches!(posted.input, Input::Down { .. }) {
            continue;
        }
        at.store(posted.ticket, Ordering::Relaxed);
        done.push(route(turns, posted));
    }
    turns.watch_effort(None);
    if long.get().is_some() {
        watch.iter().for_each(|step| step(ActStep::Written));
    }
    done
}

/// The host's key queue.
#[derive(Default)]
pub(crate) struct Keys {
    next: u64,
    worker: Option<Worker>,
    /// Whether a batch is with the worker (the session's `Turns` with it).
    flying: bool,
    /// The keys of that batch, the input of it that takes long, and its outcome when it is not landed yet.
    downs: Vec<u64>,
    long: Option<Arc<Long>>,
    back: Option<Box<Back>>,
    /// The session's live jobs, as they were when the batch in flight left.
    pub jobs: Vec<JobRow>,
    pub watch: Option<Watch>,
    /// The keys pressed behind a long input, which nobody routes, each with the reason.
    pub refused: Vec<(u64, String)>,
    /// Posted inputs not handed to the worker yet.
    pub waiting: VecDeque<Posted>,
    /// Applied answers, in press order.
    pub ready: VecDeque<Answer>,
    /// The newest polled answer's row, which [`crate::m6h_key_row`] writes.
    pub row: Option<(u64, TransformInput)>,
    /// Presentation reports, in order: a confirmed frame, or `None` when no frame drawn until then presents the preview
    /// any more. Those made while `Turns` was away are delivered when it is back.
    pub reports: Vec<Option<LayerFrame>>,
}

impl Keys {
    pub fn post(&mut self, input: Input) -> u64 {
        self.next += 1;
        self.waiting.push_back(Posted { ticket: self.next, input });
        self.next
    }

    pub fn flying(&self) -> bool {
        self.flying
    }

    /// Whether a batch is in flight or an input is still waiting.
    pub fn busy(&self) -> bool {
        self.flying || !self.waiting.is_empty()
    }

    /// The input in flight that takes long, as far as the worker has said by now. It waits for nothing and lands nothing.
    pub fn long(&mut self) -> Option<Arc<Long>> {
        while self.back.is_none() {
            let Some(word) = self.worker.as_ref().and_then(|worker| worker.from.try_recv().ok()) else { break };
            self.hear(word);
        }
        self.long.clone()
    }

    fn hear(&mut self, word: Word) {
        let long = match word {
            Word::Long(long) => long,
            Word::Back(back) => return self.back = Some(back),
        };
        let mut behind: Vec<u64> = self.downs.iter().copied().filter(|ticket| *ticket > long.ticket).collect();
        self.waiting.retain(|posted| {
            let down = matches!(posted.input, Input::Down { .. });
            behind.extend(down.then_some(posted.ticket));
            !down
        });
        self.refused.extend(behind.into_iter().map(|ticket| (ticket, long.refusal())));
        self.long = Some(long);
    }

    /// Hands `turns` and the first `count` waiting inputs to the worker; gives `turns` back when the worker cannot take
    /// it.
    pub fn launch(&mut self, turns: Turns, count: usize) -> Result<(), Turns> {
        if self.worker.is_none() {
            self.worker = Worker::start();
        }
        let Some(worker) = &self.worker else { return Err(turns) };
        let batch: Vec<Posted> = self.waiting.drain(..count).collect();
        let downs = batch.iter().filter(|posted| matches!(posted.input, Input::Down { .. }));
        self.downs = downs.map(|posted| posted.ticket).collect();
        let jobs = turns.live_jobs();
        match worker.to.send((turns, batch, self.watch.clone())) {
            Ok(()) => {
                (self.flying, self.jobs) = (true, jobs);
                Ok(())
            }
            Err(error) => {
                let (turns, batch, _) = error.0;
                batch.into_iter().rev().for_each(|posted| self.waiting.push_front(posted));
                self.worker = None;
                Err(turns)
            }
        }
    }

    /// The batch in flight, once it is back; an error when the worker died with it.
    pub fn land(&mut self, wait: Wait) -> Result<Landing, String> {
        loop {
            if !self.flying {
                return Ok(Landing::Free);
            }
            if let Some(back) = self.back.take() {
                (self.flying, self.long, self.jobs) = (false, None, Vec::new());
                return Ok(Landing::Back(back));
            }
            let Some(worker) = &self.worker else { return Err("the key worker is gone".to_owned()) };
            let waits = wait == Wait::End || wait == Wait::Short && self.long.is_none();
            let word = if waits {
                worker.from.recv().ok()
            } else {
                match worker.from.try_recv() {
                    Err(TryRecvError::Empty) => return Ok(Landing::Flies),
                    word => word.ok(),
                }
            };
            self.hear(word.ok_or("the key worker stopped with the session")?);
        }
    }
}

impl Drop for Keys {
    /// What was begun is written before the handle is gone.
    fn drop(&mut self) {
        let _ = self.land(Wait::End);
    }
}

/// Routes one posted input as the synchronous calls do.
pub(crate) fn route(turns: &mut Turns, posted: Posted) -> Done {
    match posted.input {
        Input::Down { chord, repeat, arm, pressed } => {
            let row = arm.map(|(cap, item)| turns.twist_transform(cap, item));
            let press = turns.key_down_as(&chord, repeat, Some(posted.ticket), pressed);
            // A services package that cannot run at all is answered by the landing's own run (`ShellHost::sync_preview`).
            let _ = turns.run_jobs();
            Done { ticket: posted.ticket, down: true, press, steps: turns.take_steps(), row }
        }
        Input::Up(chord) => {
            let press = turns.key_up(&chord).map(|()| Press::None);
            Done { ticket: posted.ticket, down: false, press, steps: Vec::new(), row: None }
        }
        Input::FocusLost => {
            let press = turns.focus_lost().map(|()| Press::None);
            Done { ticket: posted.ticket, down: false, press, steps: Vec::new(), row: None }
        }
        Input::Focus(text) => {
            turns.set_focus(text);
            Done { ticket: posted.ticket, down: false, press: Ok(Press::None), steps: Vec::new(), row: None }
        }
        Input::Act { row, args, press } => {
            let answer = turns.invoke_pressed(&row, args, press);
            let _ = turns.run_jobs();
            // Its receipt says how it ended.
            let press = answer.map(|_| Press::Other);
            Done { ticket: posted.ticket, down: true, press, steps: turns.take_steps(), row: None }
        }
    }
}
