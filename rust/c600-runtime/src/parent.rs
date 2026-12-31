//! The parent side: starts the runtime process, sends it runs and serves its forwarded host calls.
//!
//! [`Runtime::run`] sends one job, then serves the child's calls from the caller's host until the child reports the
//! end of the run. Whatever happens to the child, the parent returns: the run's end, or a [`Fault`] that says what
//! was lost. After a fault the child has been killed and reaped, and the next run starts a fresh one. Three threads
//! per child keep the parent from ever blocking on it: one writes frames to its input, one reads frames from its
//! output and one keeps the end of its standard error. The reader hands over at most [`READ_AHEAD`] frames before it
//! waits, so a child that floods its output holds a bounded number of frames in the parent. The writer's queue holds
//! at most [`INPUT_QUEUE`] frames and the parent never waits for room in it: a child that leaves its input unread
//! while it keeps calling ends the run as a protocol fault when the queue is full, and a run gets at most one
//! `cancel` frame, so cancels never fill it. The run's deadline is checked before every frame the parent takes, so a
//! child that keeps sending cannot hold a run past it.
//!
//! Every forwarded call carries an id and the id of the last call whose answer the child received. The child is
//! synchronous: it sends a new call only after the answer to the last one arrived, so a new call must acknowledge
//! that answer and at most one answer is open. The parent keeps the open answer's bytes until the next call or the end
//! of the run acknowledges it, and answers a repeated delivery of the open call, as first sent, from that record
//! instead of calling the host again (KI.5), at most [`MAX_REPEATS`] times. Anything else is a protocol fault: a new
//! call that does not acknowledge the last answer, a repeated call with another request or acknowledgement, a call
//! repeated more often, a call already acknowledged or a skipped id.
//!
//! The child keeps the host's refusal codes for its life within bounds of its own ([`INTERNED_CODES`] distinct codes
//! of at most [`INTERNED_CODE_BYTES`] bytes). The parent counts the codes it sends, and a code beyond them ends the
//! run as [`FaultKind::RefusalCodes`] before it is sent, where the child would exit.

use std::collections::HashSet;
use std::ffi::OsString;
use std::fmt;
use std::io::{ErrorKind, Read};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, SyncSender, TrySendError};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use c600_run::interp::{self, Host, Limit};
use c600_run::meter::{Interruption, Outcome};

use crate::child::{INTERNED_CODES, INTERNED_CODE_BYTES};
use crate::codec::{Codes, STATIC_CODES};
use crate::message::{self, Answer, Forwarded, ToParent, CONTRACT, IR};
use crate::program::{self, Ended, Job};
use crate::wire::{self, Enc, FrameError, MAX_FRAME, PROTOCOL};
use crate::FAULT_VARIABLE;

/// The stop code of a lost runtime (KN7.13, ERR.19): the job outcome is `error`.
pub const RUNTIME_LOST: &str = "KN7:resource_limit.runtime_lost";
/// The stop code of the wall-clock safety stop (KN7.10, ERR.16): the run is cut off and not reproducible.
pub const SAFETY_STOP: &str = "KN7:resource_limit.safety_stop";

/// The bytes of the child's standard error that a fault keeps, from its end.
pub const STDERR_TAIL: usize = 8 << 10;

/// The frames the output reader hands over before it waits for the parent to take one. The child is synchronous,
/// so one is enough.
pub const READ_AHEAD: usize = 1;

/// The frames the parent queues for the child's input besides the one its writer is writing. The child reads its
/// input on a thread of its own and is synchronous, so a run, the open answer, a `hold` with its end and a `cancel` of
/// this run and of the last are the most it leaves waiting. A child that leaves its input unread while it keeps calling
/// fills the queue, and the run ends as a [`FaultKind::Protocol`] fault instead of the queue growing by one answer per
/// call; the parent never waits for room.
pub const INPUT_QUEUE: usize = 8;

/// The repeated deliveries of one call the parent answers from its KI.5 record. Over a pipe an answer is lost only
/// with the process, so the child never repeats a call by itself; one more delivery is a [`FaultKind::Protocol`]
/// fault, so a child that repeats a call without end cannot hold the run.
pub const MAX_REPEATS: u32 = 4;

/// How to start the runtime process.
#[derive(Clone, Debug)]
pub struct Config {
    /// The `c600-runtime` binary.
    pub program: PathBuf,
    /// Variables set for the child on top of the inherited environment, from which the fault-rehearsal variable is
    /// removed.
    pub env: Vec<(OsString, OsString)>,
    /// How long a new child may take to announce itself.
    pub start_timeout: Duration,
}

impl Config {
    pub fn new(program: impl Into<PathBuf>) -> Config {
        Config { program: program.into(), env: Vec::new(), start_timeout: Duration::from_secs(60) }
    }
}

/// What went wrong with the child.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FaultKind {
    /// The child did not start or did not announce itself in time.
    Spawn,
    /// The child announced another protocol, IR version or execution contract.
    Incompatible,
    /// The child ended: it exited, was killed, panicked or aborted, or its output closed or broke off.
    Lost,
    /// A frame that does not decode as a message.
    Malformed,
    /// A frame whose length is above [`MAX_FRAME`].
    Oversized,
    /// A message out of order, a call repeated more than [`MAX_REPEATS`] times, or a child that leaves
    /// [`INPUT_QUEUE`] frames of its input unread: see the module documentation.
    Protocol,
    /// The run passed its wall-clock deadline.
    Deadline,
    /// The host refused with a code the child cannot keep: one more distinct code than [`INTERNED_CODES`] over the
    /// child's life, or a code longer than [`INTERNED_CODE_BYTES`] bytes. The run ends before the answer is sent,
    /// where the child would exit.
    RefusalCodes,
}

/// A terminal outcome for a run whose child was lost. The child has been killed and reaped.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Fault {
    pub kind: FaultKind,
    pub detail: String,
    /// The child's exit status, when it reported one.
    pub exit: Option<i32>,
    /// The end of the child's standard error, at most [`STDERR_TAIL`] bytes.
    pub stderr: String,
}

impl Fault {
    /// The stop code: [`SAFETY_STOP`] for a passed deadline, [`RUNTIME_LOST`] otherwise.
    pub fn code(&self) -> &'static str {
        match self.kind {
            FaultKind::Deadline => SAFETY_STOP,
            _ => RUNTIME_LOST,
        }
    }

    /// The job outcome: cut off for a passed deadline (ERR.16), an error otherwise (ERR.19).
    pub fn outcome(&self) -> Outcome {
        match self.kind {
            FaultKind::Deadline => Outcome::CutOff,
            _ => Outcome::Error,
        }
    }
}

impl fmt::Display for Fault {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} ({:?}): {}", self.code(), self.kind, self.detail)
    }
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

enum Event {
    Frame(Vec<u8>),
    End(FrameError),
}

/// The child's input as [`Canceller`]s reach it, the run in progress and the last run they sent a `cancel` for. One
/// lock guards all three: the parent begins and ends each run under it and a cancel reads the run under it, so a
/// cancel acts wholly on one side of a run boundary. Runs begin in increasing order, so `sent` never moves back and a
/// run gets at most one `cancel` frame. The input is emptied when the process ends, so that no handle keeps the writer
/// thread and the child's input open.
struct CancelInput {
    input: Option<SyncSender<Vec<u8>>>,
    /// The run in progress, 0 between runs.
    current: u64,
    /// The last run a `cancel` was queued for, 0 before the first.
    sent: u64,
}

impl CancelInput {
    fn new(input: SyncSender<Vec<u8>>) -> CancelInput {
        CancelInput { input: Some(input), current: 0, sent: 0 }
    }

    /// Makes `run` the run in progress. Called once the run's frame is queued, so a cancel never overtakes its run on
    /// the way to the child.
    fn begin(&mut self, run: u64) {
        debug_assert!(self.current == 0 && run > self.sent, "runs begin one at a time and in increasing order");
        self.current = run;
    }

    /// Ends the run in progress: until the next run begins, a cancel sends nothing and reports `false`.
    fn end(&mut self) {
        self.current = 0;
    }

    /// [`Canceller::cancel`], under the lock.
    fn cancel(&mut self, why: Interruption) -> bool {
        let run = self.current;
        let Some(input) = &self.input else {
            return false;
        };
        if run == 0 {
            return false;
        }
        if self.sent == run {
            return true;
        }
        let mut e = Enc::new();
        message::encode_cancel(run, why, &mut e);
        if input.try_send(e.bytes).is_err() {
            return false;
        }
        self.sent = run;
        true
    }
}

/// One running child and its threads.
struct Process {
    child: Arc<Mutex<Child>>,
    /// The child's job; `None` once the drop ended it.
    job: Option<c600_platform::ChildJob>,
    /// The threads of the child's streams; the drop joins them.
    streams: Vec<JoinHandle<()>>,
    id: u32,
    input: SyncSender<Vec<u8>>,
    /// The run in progress as [`Canceller`]s read it, with their way to the child's input.
    cancel_input: Arc<Mutex<CancelInput>>,
    events: Receiver<Event>,
    stderr: Arc<Mutex<Vec<u8>>>,
    stderr_done: Receiver<()>,
    /// The refusal codes this child keeps.
    interned: Interned,
}

type Failure = (FaultKind, String);

fn failure(kind: FaultKind, detail: impl Into<String>) -> Failure {
    (kind, detail.into())
}

/// Queues a frame for the child's input without waiting for room: a full queue means the child leaves its input
/// unread.
fn queue(input: &SyncSender<Vec<u8>>, frame: Vec<u8>) -> Result<(), Failure> {
    input.try_send(frame).map_err(|e| match e {
        TrySendError::Full(_) => failure(
            FaultKind::Protocol,
            format!("the runtime does not read its input: {INPUT_QUEUE} frames wait for it"),
        ),
        TrySendError::Disconnected(_) => failure(FaultKind::Lost, "the runtime's input closed"),
    })
}

/// The host refusal codes the child keeps for its life, as `child::intern` keeps them: every code outside
/// [`STATIC_CODES`], at most [`INTERNED_CODES`] of at most [`INTERNED_CODE_BYTES`] bytes. The parent counts the codes
/// it sends, so a code the child cannot keep ends the run as [`FaultKind::RefusalCodes`] before it is sent.
#[derive(Default)]
struct Interned(HashSet<String>);

impl Interned {
    fn admit(&mut self, code: &str) -> Result<(), Failure> {
        if STATIC_CODES.contains(&code) || self.0.contains(code) {
            return Ok(());
        }
        let detail = if code.len() > INTERNED_CODE_BYTES {
            format!(
                "the host refused with a code of {} bytes; the runtime keeps codes of at most {INTERNED_CODE_BYTES}",
                code.len()
            )
        } else if self.0.len() >= INTERNED_CODES {
            format!("the host refused with one more code than the {INTERNED_CODES} distinct codes the runtime keeps")
        } else {
            self.0.insert(code.to_string());
            return Ok(());
        };
        Err(failure(FaultKind::RefusalCodes, detail))
    }
}

fn spawn_thread(name: &str, f: impl FnOnce() + Send + 'static) -> Option<JoinHandle<()>> {
    let body = move || {
        f();
        #[cfg(test)]
        {
            // A thread that is slow to end, so that only a join finds it over.
            std::thread::sleep(Duration::from_millis(50));
            STREAMS.fetch_sub(1, std::sync::atomic::Ordering::SeqCst);
        }
    };
    #[cfg(test)]
    STREAMS.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    std::thread::Builder::new().name(name.into()).spawn(body).ok()
}

/// The stream threads that run, for a test of their end.
#[cfg(test)]
static STREAMS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

impl Process {
    fn spawn(config: &Config, halter: &Halter) -> Result<Process, Fault> {
        let mut command = Command::new(&config.program);
        // A child starts on first use and after every fault; no console window opens for it (RPI.52).
        c600_platform::no_console_window(&mut command);
        command.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).env_remove(FAULT_VARIABLE);
        for (key, value) in &config.env {
            command.env(key, value);
        }
        let mut child = command.spawn().map_err(|e| Fault {
            kind: FaultKind::Spawn,
            detail: format!("the runtime did not start: {}", e.kind()),
            exit: None,
            stderr: String::new(),
        })?;
        let job = match c600_platform::ChildJob::contain(&child) {
            Ok(job) => job,
            Err(e) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(Fault {
                    kind: FaultKind::Spawn,
                    detail: format!("the runtime's child could not be put in its job: {}", e.kind()),
                    exit: None,
                    stderr: String::new(),
                });
            }
        };
        let (Some(mut stdin), Some(mut stdout), Some(mut stderr)) =
            (child.stdin.take(), child.stdout.take(), child.stderr.take())
        else {
            unreachable!("all three streams are piped");
        };
        let id = child.id();
        let (input, frames) = mpsc::sync_channel::<Vec<u8>>(INPUT_QUEUE);
        let (sender, events) = mpsc::sync_channel(READ_AHEAD);
        let tail = Arc::new(Mutex::new(Vec::new()));
        let (done, stderr_done) = mpsc::channel();
        let mut process = Process {
            child: Arc::new(Mutex::new(child)),
            job: Some(job),
            streams: Vec::new(),
            id,
            cancel_input: Arc::new(Mutex::new(CancelInput::new(input.clone()))),
            input,
            events,
            stderr: Arc::clone(&tail),
            stderr_done,
            interned: Interned::default(),
        };

        let writer = spawn_thread("c600-runtime-writer", move || {
            for frame in frames {
                if wire::write_frame(&mut stdin, &frame).is_err() {
                    break;
                }
            }
        });
        let reader = spawn_thread("c600-runtime-reader", move || loop {
            match wire::read_frame(&mut stdout) {
                Ok(frame) => {
                    if sender.send(Event::Frame(frame)).is_err() {
                        return;
                    }
                }
                Err(e) => {
                    let _ = sender.send(Event::End(e));
                    return;
                }
            }
        });
        let keeper = spawn_thread("c600-runtime-stderr", move || {
            let mut buffer = [0u8; 4096];
            loop {
                match stderr.read(&mut buffer) {
                    Ok(0) => break,
                    Ok(n) => {
                        let mut tail = lock(&tail);
                        tail.extend_from_slice(&buffer[..n]);
                        if tail.len() > STDERR_TAIL {
                            let cut = tail.len() - STDERR_TAIL;
                            tail.drain(..cut);
                        }
                    }
                    Err(e) if e.kind() == ErrorKind::Interrupted => {}
                    Err(_) => break,
                }
            }
            let _ = done.send(());
        });
        let started = [writer, reader, keeper];
        let complete = started.iter().all(Option::is_some);
        process.streams = started.into_iter().flatten().collect();
        if !complete {
            return Err(process.end(failure(FaultKind::Spawn, "no thread for the runtime's streams")));
        }
        if !halter.takes(&process.child) {
            return Err(process.end(halted()));
        }

        let hello = match process.events.recv_timeout(config.start_timeout) {
            Ok(Event::Frame(frame)) => match message::decode_to_parent(&frame, &Codes::default()) {
                Ok(ToParent::Hello { protocol, ir, contract }) => {
                    if protocol == u32::from(PROTOCOL) && ir == IR && contract == CONTRACT {
                        Ok(())
                    } else {
                        Err(failure(
                            FaultKind::Incompatible,
                            format!("the runtime speaks protocol {protocol}, IR {ir} and contract {contract}"),
                        ))
                    }
                }
                Ok(_) => Err(failure(FaultKind::Protocol, "a message before hello")),
                Err(e) => Err(failure(FaultKind::Malformed, format!("hello: {e}"))),
            },
            Ok(Event::End(e)) => Err(stream_failure(e)),
            Err(RecvTimeoutError::Timeout) => Err(failure(FaultKind::Spawn, "no hello within the start timeout")),
            Err(RecvTimeoutError::Disconnected) => Err(failure(FaultKind::Lost, "the output reader stopped")),
        };
        match hello {
            Ok(()) => Ok(process),
            // The child that a halt killed ends its output before it announced itself.
            Err(_) if halter.halted() => Err(process.end(halted())),
            Err(f) => Err(process.end(f)),
        }
    }

    fn alive(&self) -> bool {
        matches!(lock(&self.child).try_wait(), Ok(None))
    }

    /// Kills and reaps the child and collects what it left on standard error.
    fn end(&mut self, (kind, detail): Failure) -> Fault {
        let exit = {
            let mut child = lock(&self.child);
            let _ = child.kill();
            child.wait().ok().and_then(|status| status.code())
        };
        let _ = self.stderr_done.recv_timeout(Duration::from_secs(5));
        let stderr = String::from_utf8_lossy(&lock(&self.stderr)).into_owned();
        Fault { kind, detail, exit, stderr }
    }
}

impl Drop for Process {
    /// Kills and reaps the child, ends its job and joins the threads of its streams: none of the library's code runs
    /// for this child afterwards. The threads end with the child: its pipes close, and no channel of theirs has another
    /// end left.
    fn drop(&mut self) {
        lock(&self.cancel_input).input = None;
        {
            let mut child = lock(&self.child);
            let _ = child.kill();
            let _ = child.wait();
        }
        self.job = None;
        self.input = mpsc::sync_channel(0).0;
        self.events = mpsc::channel().1;
        for thread in self.streams.drain(..) {
            let _ = thread.join();
        }
    }
}

fn stream_failure(e: FrameError) -> Failure {
    match e {
        FrameError::Closed => failure(FaultKind::Lost, "the runtime's output closed"),
        FrameError::Truncated => failure(FaultKind::Lost, "the runtime's output ended inside a frame"),
        FrameError::Oversized(n) => {
            failure(FaultKind::Oversized, format!("a frame of {n} bytes, above the bound of {MAX_FRAME}"))
        }
        FrameError::Io(e) => failure(FaultKind::Lost, format!("the runtime's output failed: {e}")),
    }
}

/// Kills the child from anywhere, for example from inside a host call; the run in progress ends as
/// [`FaultKind::Lost`].
#[derive(Clone)]
pub struct Killer(Arc<Mutex<Child>>);

impl Killer {
    /// Kills the child and waits until it has exited.
    pub fn kill(&self) {
        let mut child = lock(&self.0);
        let _ = child.kill();
        let _ = child.wait();
    }
}

fn halted() -> Failure {
    failure(FaultKind::Spawn, "the runtime was halted")
}

/// Ends a [`Runtime`] for good from anywhere: its child is killed, also one that has not announced itself yet, and no
/// other child starts. The run in progress ends as [`FaultKind::Lost`], and a start as [`FaultKind::Spawn`]. Unlike a
/// [`Killer`] it is there before the first child, so a start can be ended.
#[derive(Clone, Default)]
pub struct Halter(Arc<Mutex<Halted>>);

#[derive(Default)]
struct Halted {
    halted: bool,
    child: Option<Arc<Mutex<Child>>>,
}

impl Halter {
    /// Kills the child, if any, and waits until it has exited; no child starts any more.
    pub fn halt(&self) {
        let child = {
            let mut held = lock(&self.0);
            held.halted = true;
            held.child.take()
        };
        if let Some(child) = child {
            Killer(child).kill();
        }
    }

    pub fn halted(&self) -> bool {
        lock(&self.0).halted
    }

    /// Holds a new child, unless the runtime was halted.
    fn takes(&self, child: &Arc<Mutex<Child>>) -> bool {
        let mut held = lock(&self.0);
        if !held.halted {
            held.child = Some(Arc::clone(child));
        }
        !held.halted
    }
}

/// Interrupts the run in progress (DET.56, KN7.6). The run stops at its next continuation with the interruption's
/// code, as in process. A handle that outlives its child holds nothing of it.
#[derive(Clone)]
pub struct Canceller {
    input: Arc<Mutex<CancelInput>>,
}

impl Canceller {
    /// Sends the interruption and returns at once, never waiting for room in the child's input: `true` when the run
    /// in progress has its interruption on the way, `false` between runs, after the child is gone or while the child
    /// leaves [`INPUT_QUEUE`] frames of its input unread, when it does nothing. A run is in progress from the moment
    /// its frame is queued for the child until the parent has taken its end, so the interruption always follows its
    /// run. The run in progress is read under the lock under which the parent begins and ends runs, so a cancel that
    /// meets a run boundary acts on the run in progress at that moment or reports `false` between runs, and never
    /// sends a `cancel` for a run whose end the parent has taken. A run gets one `cancel` frame: the child keeps a
    /// run's first interruption, so a later cancel of the same run sends nothing and returns `true`, and cancels never
    /// fill the child's input.
    pub fn cancel(&self, why: Interruption) -> bool {
        lock(&self.input).cancel(why)
    }
}

/// The KI.5 record of one run. The child is synchronous, so at most one answer is open: the last one, until the
/// next call or the end of the run acknowledges it.
#[derive(Default)]
struct Record {
    /// The request digest and encoded answer of call `last`, until the child acknowledges it.
    open: Option<([u8; 32], Vec<u8>)>,
    /// The id of the last call answered, 0 before the first.
    last: u64,
    /// The repeated deliveries of call `last` answered from the record, at most [`MAX_REPEATS`].
    repeated: u32,
    /// Repeated deliveries answered from the record.
    repeats: u64,
}

impl Record {
    /// `None` for a new call, which must acknowledge the last answer; the recorded answer for a repeated delivery
    /// of the open call, which carries its request and acknowledgement as first sent, at most [`MAX_REPEATS`] times.
    fn admit(&mut self, call: u64, ack: u64, digest: &[u8; 32]) -> Result<Option<Vec<u8>>, Failure> {
        let protocol = |detail: String| Err(failure(FaultKind::Protocol, detail));
        if call == self.last.saturating_add(1) {
            if ack != self.last {
                return protocol(format!("call {call} acknowledges call {ack}, not the last answer ({})", self.last));
            }
            self.open = None;
            self.repeated = 0;
            return Ok(None);
        }
        if call < self.last || (call == self.last && ack == call) {
            return protocol(format!("call {call} again after its acknowledgement"));
        }
        if call > self.last {
            return protocol(format!("call {call} skips call {}", self.last.saturating_add(1)));
        }
        match &self.open {
            Some((d, _)) if d != digest => protocol(format!("call {call} again with another request")),
            Some(_) if ack != call - 1 => protocol(format!("call {call} again with another acknowledgement ({ack})")),
            Some(_) if self.repeated >= MAX_REPEATS => {
                protocol(format!("call {call} repeated more than {MAX_REPEATS} times"))
            }
            Some((_, answer)) => {
                self.repeated += 1;
                self.repeats += 1;
                Ok(Some(answer.clone()))
            }
            None => protocol(format!("call {call} again after its acknowledgement")),
        }
    }
}

fn serve_call(host: &mut dyn Host, forwarded: &Forwarded, codes: &mut Codes) -> Answer {
    let refused = |codes: &mut Codes, code: &'static str| {
        codes.admit(code);
        Answer::Refused(code.to_string())
    };
    match forwarded {
        Forwarded::Tariff(r) => match host.tariff(&r.as_request()) {
            Ok(t) => Answer::Tariff(t),
            Err(code) => refused(codes, code),
        },
        Forwarded::Perform(r) => match interp::perform_with_fact(host, &r.as_request()) {
            Ok(v) => Answer::Value(v),
            Err(error) => match error.failed_fact {
                Some(fact) => {
                    codes.admit(error.code);
                    Answer::RefusedWithFact { code: error.code.to_string(), fact }
                }
                None => refused(codes, error.code),
            },
        },
        Forwarded::Sink(sink, value, bytes) => match host.sink(&sink.as_sink(), value, bytes, None) {
            Ok(()) => Answer::Delivered,
            Err(code) => refused(codes, code),
        },
        Forwarded::More(given) => Answer::More(host.more(Limit::Steps, *given)),
    }
}

fn encode_answer(run: u64, call: u64, answer: &Answer) -> Vec<u8> {
    let mut e = Enc::new();
    let problem = match message::encode_answer(run, call, answer, &mut e) {
        Ok(()) if e.bytes.len() <= MAX_FRAME => return e.bytes,
        // A host value outside its canonical form cannot cross.
        Err(_) => interp::code::NONCANONICAL_VALUE,
        // The way back from the host is part of the host.
        Ok(()) => interp::code::HOST_EXHAUSTED,
    };
    let mut e = Enc::new();
    message::encode_answer(run, call, &Answer::Refused(problem.to_string()), &mut e).expect("a refusal always encodes");
    e.bytes
}

/// The parent's handle on the runtime process. It starts a child on first use and after every fault.
pub struct Runtime {
    config: Config,
    process: Option<Process>,
    spawns: u64,
    next_run: u64,
    repeats: u64,
    halter: Halter,
    /// Whether a run starts the child that it needs; see [`Runtime::start_only_by_hand`].
    starts: bool,
}

impl Runtime {
    pub fn new(config: Config) -> Runtime {
        Runtime { config, process: None, spawns: 0, next_run: 0, repeats: 0, halter: Halter::default(), starts: true }
    }

    /// From now on [`Runtime::run`] starts no child: only [`Runtime::start`] does, whose caller can check the binary
    /// first. A run without a live child ends as a [`FaultKind::Lost`] fault.
    pub fn start_only_by_hand(&mut self) {
        self.starts = false;
    }

    /// The configuration; a change applies from the next child on.
    pub fn config_mut(&mut self) -> &mut Config {
        &mut self.config
    }

    /// Starts a child unless a live one is waiting.
    pub fn start(&mut self) -> Result<(), Fault> {
        if self.process.as_ref().is_some_and(Process::alive) {
            return Ok(());
        }
        self.process = None;
        if self.halter.halted() {
            let (kind, detail) = halted();
            return Err(Fault { kind, detail, exit: None, stderr: String::new() });
        }
        self.spawns += 1;
        self.process = Some(Process::spawn(&self.config, &self.halter)?);
        Ok(())
    }

    /// Ends the current child, if any; the next run starts a fresh one.
    pub fn stop(&mut self) {
        self.process = None;
    }

    /// A handle that kills the current child.
    pub fn killer(&self) -> Option<Killer> {
        self.process.as_ref().map(|p| Killer(Arc::clone(&p.child)))
    }

    /// A handle that ends this runtime for good, also while a child starts.
    pub fn halter(&self) -> Halter {
        self.halter.clone()
    }

    /// A handle that interrupts the current child's run in progress.
    pub fn canceller(&self) -> Option<Canceller> {
        self.process.as_ref().map(|p| Canceller { input: Arc::clone(&p.cancel_input) })
    }

    /// The operating-system id of the current child.
    pub fn child_id(&self) -> Option<u32> {
        self.process.as_ref().map(|p| p.id)
    }

    /// How many children this handle started.
    pub fn spawns(&self) -> u64 {
        self.spawns
    }

    /// How many repeated call deliveries were answered from the KI.5 record, over all runs.
    pub fn repeats(&self) -> u64 {
        self.repeats
    }

    /// Runs `job` in the child and serves its host calls from `host`. `deadline` is the wall-clock safety stop of
    /// the run, measured from its start with host time included; it is not part of the deterministic key (DET.17).
    /// The parent checks it before it takes each message from the child, so a child that keeps sending cannot hold
    /// the run past it: a host call that blocks is not interrupted, and a deadline it passes is noticed after it
    /// returns, before the next message is handled.
    ///
    /// At the deadline the child stands still while `host` is asked for one more share ([`Limit::Time`]): with a yes the
    /// run goes on where it stood and gets the whole deadline again, and otherwise it ends as
    /// [`FaultKind::Deadline`]. A yes at the run's step limit starts the clock again too, and after a no at either the
    /// host is asked nothing more (KN7.10, OV-11).
    ///
    /// A job that cannot be sent never reaches the child: arguments without a canonical transfer form are refused
    /// at the start stage with `PS1:input.noncanonical_value`, and a job above the frame bound is refused at the
    /// start stage with `KN7:resource_limit.host_exhausted`, as `run_in_process` refuses both (review finding
    /// FREEZE-08). In process `Loaded::run` refuses arguments without a canonical form, including
    /// zero word letters and negative costs (IR-17 draft).
    pub fn run(&mut self, job: &Job, host: &mut dyn Host, deadline: Option<Duration>) -> Result<Ended, Fault> {
        let started = Instant::now();
        let run = self.next_run + 1;
        let frame = match program::job_frame(run, job) {
            Ok(frame) => frame,
            Err(refused) => return Ok(Ended::Refused(refused)),
        };
        self.next_run = run;
        if self.starts {
            self.start()?;
        }
        let Some(mut process) = self.process.take() else {
            let detail = "no runtime child was started for the run".to_owned();
            return Err(Fault { kind: FaultKind::Lost, detail, exit: None, stderr: String::new() });
        };
        let mut record = Record::default();
        let result = serve(&mut process, run, frame, host, &mut record, started, deadline);
        lock(&process.cancel_input).end();
        self.repeats += record.repeats;
        match result {
            Ok(ended) => {
                self.process = Some(process);
                Ok(ended)
            }
            Err(f) => Err(process.end(f)),
        }
    }
}

fn serve(
    process: &mut Process,
    run: u64,
    frame: Vec<u8>,
    host: &mut dyn Host,
    record: &mut Record,
    started: Instant,
    deadline: Option<Duration>,
) -> Result<Ended, Failure> {
    queue(&process.input, frame)?;
    // Published only once the run's frame is queued, so a cancel never overtakes its run on the way to the child.
    lock(&process.cancel_input).begin(run);
    let mut codes = Codes::default();
    let hold = |still: bool| {
        let mut e = Enc::new();
        message::encode_hold(run, still, &mut e);
        e.bytes
    };
    // When the clock last started, how many shares of time the run has had, and whether its host may still be asked.
    let (mut started, mut given, mut asks) = (started, 0, true);
    loop {
        // Checked on every turn, before the next frame is taken: frames that keep arriving cannot hold the run past
        // its deadline.
        let event = match deadline {
            None => process.events.recv().map_err(|_| RecvTimeoutError::Disconnected),
            Some(d) => match d.checked_sub(started.elapsed()) {
                Some(left) if !left.is_zero() => process.events.recv_timeout(left),
                _ => Err(RecvTimeoutError::Timeout),
            },
        };
        let frame = match event {
            Ok(Event::Frame(frame)) => frame,
            Ok(Event::End(e)) => return Err(stream_failure(e)),
            Err(RecvTimeoutError::Timeout) => {
                // A child that cannot be held is ended as before.
                let stands = asks && queue(&process.input, hold(true)).is_ok();
                if !(stands && host.more(Limit::Time, given)) {
                    return Err(failure(FaultKind::Deadline, "the run passed its deadline"));
                }
                (started, given) = (Instant::now(), given + 1);
                queue(&process.input, hold(false))?;
                continue;
            }
            Err(RecvTimeoutError::Disconnected) => return Err(failure(FaultKind::Lost, "the output reader stopped")),
        };
        let message = message::decode_to_parent(&frame, &codes).map_err(|e| failure(FaultKind::Malformed, e.0))?;
        match message {
            ToParent::Hello { .. } => return Err(failure(FaultKind::Protocol, "hello during a run")),
            ToParent::Done { run: r, ack, ended } => {
                if r != run {
                    return Err(failure(FaultKind::Protocol, format!("the end of run {r} during run {run}")));
                }
                if ack != record.last {
                    return Err(failure(
                        FaultKind::Protocol,
                        format!("the end of the run acknowledges call {ack} of {}", record.last),
                    ));
                }
                return Ok(ended);
            }
            ToParent::Call { run: r, call, ack, digest, forwarded } => {
                if r != run {
                    return Err(failure(FaultKind::Protocol, format!("a call of run {r} during run {run}")));
                }
                if let Some(answer) = record.admit(call, ack, &digest)? {
                    queue(&process.input, answer)?;
                    continue;
                }
                let answer = serve_call(host, &forwarded, &mut codes);
                if let Answer::Refused(code) | Answer::RefusedWithFact { code, .. } = &answer {
                    process.interned.admit(code)?;
                }
                if let Answer::More(more) = answer {
                    // The time that the run stood at its step limit is not its own.
                    (started, asks) = (Instant::now(), more);
                }
                let answer = encode_answer(run, call, &answer);
                record.open = Some((digest, answer.clone()));
                record.last = call;
                queue(&process.input, answer)?;
            }
        }
    }
}

/// DET.56, KN7.6: which run a cancel reaches and the `cancel` frames it queues, on an input the test reads in place of
/// a child's. Runs begin and end as `serve` and `Runtime::run` begin and end them.
#[cfg(test)]
mod cancel_tests {
    use super::*;
    use std::sync::atomic::{AtomicBool, Ordering};

    /// A canceller on an input of `room` frames, which the test reads.
    fn canceller(room: usize) -> (Canceller, Receiver<Vec<u8>>) {
        let (input, frames) = mpsc::sync_channel(room);
        (Canceller { input: Arc::new(Mutex::new(CancelInput::new(input))) }, frames)
    }

    fn begin(c: &Canceller, run: u64) {
        lock(&c.input).begin(run);
    }

    fn end(c: &Canceller) {
        lock(&c.input).end();
    }

    fn sent(c: &Canceller) -> u64 {
        lock(&c.input).sent
    }

    /// The threads of a child's streams are over once its handle is dropped: none of the library's code runs for it. The
    /// stand-in child reads its input and says nothing.
    #[test]
    fn a_dropped_child_leaves_no_thread() {
        let halter = Halter::default();
        let mut config = Config::new("sort");
        config.start_timeout = Duration::from_millis(50);
        let fault = Process::spawn(&config, &halter).err().expect("no hello");
        assert_eq!(fault.kind, FaultKind::Spawn, "{fault}");
        let child = lock(&halter.0).child.take().expect("the child was held");
        assert!(matches!(lock(&child).try_wait(), Ok(Some(_))), "the process has exited");
        assert_eq!(STREAMS.load(Ordering::SeqCst), 0, "and so have its three threads");
    }

    /// The run a `cancel` frame names.
    fn cancel_of(frame: &[u8]) -> u64 {
        match message::decode_to_child(frame) {
            Ok(message::ToChild::Cancel { run, .. }) => run,
            other => panic!("not a cancel frame: {other:?}"),
        }
    }

    /// The runs the queued `cancel` frames name, in queue order; reading them empties the queue.
    fn cancelled(frames: &Receiver<Vec<u8>>) -> Vec<u64> {
        frames.try_iter().map(|frame| cancel_of(&frame)).collect()
    }

    /// However often a run is cancelled, and from however many handles, one `cancel` frame is queued for it, and
    /// every cancel reports the run's interruption on the way.
    #[test]
    fn repeated_cancels_of_one_run_queue_one_frame() {
        let (c, frames) = canceller(INPUT_QUEUE);
        begin(&c, 1);
        for n in 0..1000 {
            assert!(c.cancel(Interruption::ByUser), "cancel {n}");
        }
        assert_eq!(cancelled(&frames), [1]);
        end(&c);

        begin(&c, 2);
        let threads: Vec<_> = (0..8)
            .map(|t| {
                let c = c.clone();
                std::thread::spawn(move || {
                    for n in 0..1000 {
                        assert!(c.cancel(Interruption::ByUser), "thread {t}: cancel {n}");
                    }
                })
            })
            .collect();
        for t in threads {
            t.join().expect("a cancelling thread");
        }
        assert_eq!(cancelled(&frames), [2]);
        assert_eq!(sent(&c), 2);
    }

    /// A cancel between runs, before the first or after a run's end, sends nothing and reports `false`: the next run
    /// begins with nothing queued for it and, not cancelled, ends with nothing queued; a later run's own cancel
    /// queues one frame, which names that run.
    #[test]
    fn a_cancel_after_the_end_of_a_run_reaches_no_run() {
        let (c, frames) = canceller(INPUT_QUEUE);
        assert!(!c.cancel(Interruption::ByUser), "before the first run");
        begin(&c, 1);
        assert!(c.cancel(Interruption::ByUser));
        end(&c);
        for n in 0..1000 {
            assert!(!c.cancel(Interruption::ByUser), "cancel {n} after the end of run 1");
        }
        assert_eq!(cancelled(&frames), [1]);
        assert_eq!(sent(&c), 1);

        begin(&c, 2);
        assert!(cancelled(&frames).is_empty(), "nothing reaches run 2");
        end(&c);
        assert!(!c.cancel(Interruption::ByUser), "after the end of run 2");
        assert!(cancelled(&frames).is_empty(), "nothing reaches run 2");
        assert_eq!(sent(&c), 1);

        begin(&c, 3);
        assert!(c.cancel(Interruption::ByUser));
        end(&c);
        assert_eq!(cancelled(&frames), [3]);
        assert_eq!(sent(&c), 3);
    }

    /// `sent` names the last run a `cancel` was queued for and never moves back: neither a cancel between runs, nor a
    /// run without a cancel, nor a repeated cancel of a run moves it, and a cancel of a later run moves it forward.
    #[test]
    fn the_last_cancelled_run_never_moves_back() {
        let (c, frames) = canceller(INPUT_QUEUE);
        let mut last = 0;
        for run in 1..=12 {
            assert!(!c.cancel(Interruption::ByUser), "before run {run}");
            assert_eq!(sent(&c), last, "before run {run}");
            begin(&c, run);
            assert_eq!(sent(&c), last, "run {run} begins");
            let cancelled_here = run % 3 != 0;
            if cancelled_here {
                assert!(c.cancel(Interruption::ByUser), "run {run}");
                assert!(c.cancel(Interruption::ByUser), "run {run}, again");
                last = run;
            }
            assert_eq!(sent(&c), last, "run {run}");
            end(&c);
            assert!(!c.cancel(Interruption::ByUser), "after run {run}");
            assert_eq!(sent(&c), last, "after run {run}");
            let expected = if cancelled_here { vec![run] } else { Vec::new() };
            assert_eq!(cancelled(&frames), expected, "run {run}");
        }
    }

    /// Cancels from several threads while runs begin and end, each run's frame queued before it begins as `serve`
    /// queues it: every `cancel` frame lands between its run's frame and the run's end, no run gets two, and `sent`
    /// is never seen to move back. The checks hold for every interleaving, so the test waits on no clock; every
    /// other run waits until a cancel has reached it, so the test always has frames to check. The threads yield
    /// between their attempts, so the runs keep moving on a machine with few cores.
    #[test]
    fn cancels_racing_run_boundaries_reach_only_the_run_in_progress() {
        const RUNS: u64 = 2000;
        const THREADS: usize = 4;
        // Every message starts with the protocol version, so no message starts with this byte.
        const MARK: u8 = 0xff;
        let marker = |tag: u8, run: u64| {
            let mut frame = vec![MARK, tag];
            frame.extend_from_slice(&run.to_le_bytes());
            frame
        };

        let (input, frames) = mpsc::sync_channel::<Vec<u8>>(INPUT_QUEUE);
        let reader = std::thread::spawn(move || frames.into_iter().collect::<Vec<_>>());
        let c = Canceller { input: Arc::new(Mutex::new(CancelInput::new(input.clone()))) };
        let stop = Arc::new(AtomicBool::new(false));
        let cancellers: Vec<_> = (0..THREADS)
            .map(|_| {
                let (c, stop) = (c.clone(), Arc::clone(&stop));
                std::thread::spawn(move || {
                    while !stop.load(Ordering::SeqCst) {
                        c.cancel(Interruption::ByUser);
                        std::thread::yield_now();
                    }
                })
            })
            .collect();
        let watcher = {
            let (c, stop) = (c.clone(), Arc::clone(&stop));
            std::thread::spawn(move || {
                let mut last = 0;
                while !stop.load(Ordering::SeqCst) {
                    let now = sent(&c);
                    if now < last {
                        return Some((last, now));
                    }
                    last = now;
                    std::thread::yield_now();
                }
                None
            })
        };
        for run in 1..=RUNS {
            input.send(marker(b'R', run)).expect("the reader");
            begin(&c, run);
            if run % 2 == 1 {
                while sent(&c) != run {
                    std::thread::yield_now();
                }
            } else {
                std::thread::yield_now();
            }
            end(&c);
            input.send(marker(b'E', run)).expect("the reader");
        }
        stop.store(true, Ordering::SeqCst);
        for t in cancellers {
            t.join().expect("a cancelling thread");
        }
        assert_eq!(watcher.join().expect("the watcher"), None, "sent moved back");
        // As when the process ends: no handle keeps the input open.
        lock(&c.input).input = None;
        drop(input);
        let frames = reader.join().expect("the reader");

        let mut open = None;
        let mut reached = Vec::new();
        for frame in &frames {
            if let [MARK, tag, run @ ..] = frame.as_slice() {
                let run = u64::from_le_bytes(run.try_into().expect("a marker's run"));
                if *tag == b'R' {
                    assert_eq!(open, None, "run {run} begins inside another");
                    open = Some(run);
                } else {
                    assert_eq!(open, Some(run), "the end of run {run}");
                    open = None;
                }
                continue;
            }
            let run = cancel_of(frame);
            assert_eq!(open, Some(run), "a cancel of run {run} outside it");
            assert_ne!(reached.last(), Some(&run), "a second cancel of run {run}");
            reached.push(run);
        }
        assert_eq!(open, None);
        assert!(reached.len() as u64 >= RUNS / 2, "{} runs cancelled", reached.len());
    }
}
