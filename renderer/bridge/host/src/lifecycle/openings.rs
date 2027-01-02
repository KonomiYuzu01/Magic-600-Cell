//! A solve that opens beside the frame (KN5.2, KN7.1; K2, draft).
//!
//! To open a solve is to replay its whole journal, which takes from a second to a minute. [`super::m6h_lifecycle_start`]
//! hands that to one worker thread and answers at once; the present solve stays open and usable meanwhile. When the
//! replay stands, the window takes it over at a moment that it chooses ([`super::m6h_lifecycle_take`]).
//!
//! - The worker runs the code of the direct call, [`Asked::replay`], over a [`Ground`] that holds nothing of the open
//!   solve. What it makes has written nothing: the epoch of the new opening, and the cut of a torn journal, are staged
//!   in it, and a practice copy is still in the folder beside its place, which is taken back when it is dropped.
//! - A new solve, which is a practice copy or one that is brought back ([`super::bring_back`]), also gets its place from the
//!   worker, or is taken back by it after a stop: every file of it is read for that, and its folder may lie on a drive that
//!   answers slowly. The first taking over begins it ([`Replayed::stand`]). One that stands beside the open solve ends the
//!   opening then, and every further taking over tells of it. One that the window goes to waits once more, open.
//! - Whatever the present solve must agree to is asked at the taking over: its unsaved documents, its history, its keys
//!   and its preferences are the ones that it has then.
//! - One opening runs at a time, and what would switch the solve is refused meanwhile ([`ShellHost::no_opening`]).
//! - Every opening that got a number ends in one receipt that names it. A stop holds from the call on: what the worker
//!   still brings is dropped, and its receipt follows once the worker has let go of the folder.
//! - The end of the host stops the worker at its next transaction and waits for it.

use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::TryRecvError;
use std::sync::{Arc, Mutex, PoisonError};

use c600_command::code::{BY_USER, LANE_FULL};
use c600_command::{HistoryPosition, Position, Revision};
use c600_jumble::Context as Exact;
use c600_kernel::json::Value;
use c600_kernel::Kernel;

use super::last::Last;
use super::{fail, invalid, nothing_unsaved, respond, Asked, At, Made, Replayed, Stood};
use crate::computing::Worker;
use crate::evidence::{Fate, Held, Solve, Work};
use crate::preload::{self, ExactLoad};
use crate::results::{JobRow, Outcome, Source, Step, M6H_JOB_OPENING};
use crate::{overlay, Failure, ShellHost};

/// The numbers of the openings begin here. A receipt names its job by number alone, and the jobs of the solves count
/// from the start of each opening's own range (`CommandLayer::next_opening_job`), so theirs are below this one. Every
/// number is exact as a floating-point one too.
const FIRST: u64 = 1 << 52;

/// Where the worker is, for a test that holds it there ([`ShellHost::watch_openings`]).
#[doc(hidden)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OpeningStep {
    /// Before the first look at the folder.
    Reading,
    /// After this many of the opening's transactions.
    Replayed(u64),
    /// Before this one of the scripts that go into a practice copy, which count from 0.
    Script(usize),
    /// Before a new solve gets its place.
    Standing,
    /// Before the result goes back; a stopped opening has let go of its folder.
    Done,
    /// On the host's thread: the opening was told to stop, and nobody waits for its worker yet.
    Stopping,
}

/// What a test does at each [`OpeningStep`].
#[doc(hidden)]
pub type Watch = Arc<dyn Fn(OpeningStep) + Send + Sync>;

/// What the window's thread and the worker tell each other about one opening.
#[derive(Default)]
struct Course {
    /// Shared with what a replay waits for ([`Ground::stopping`]).
    stopped: Arc<AtomicBool>,
    /// Whether a new solve has the word for its place. Whoever decides holds it, so a stop comes before that or
    /// too late.
    stands: Mutex<bool>,
    done: AtomicU64,
    /// 0 until the journal is read.
    total: AtomicU64,
}

impl Course {
    fn stopped(&self) -> bool {
        self.stopped.load(Ordering::SeqCst)
    }

    fn stop(&self) {
        let stands = self.stands.lock().unwrap_or_else(PoisonError::into_inner);
        if !*stands {
            self.stopped.store(true, Ordering::SeqCst);
        }
    }

    /// The last word before a new solve gets its place.
    fn may_stand(&self) -> bool {
        let mut stands = self.stands.lock().unwrap_or_else(PoisonError::into_inner);
        *stands = !self.stopped();
        *stands
    }
}

enum Model {
    Known(Arc<Exact>),
    Loading(ExactLoad),
}

/// What a replay reads of the host, and nothing of the open solve.
pub(super) struct Ground {
    pub(super) kernel: Arc<Kernel>,
    /// The solves that an undo can still leave for an earlier one (`Lifecycle::origins`).
    pub(super) origins: Vec<PathBuf>,
    check: Option<overlay::Check>,
    /// Reads the customisations that a practice copy has of its own.
    pub(super) overlay: Option<overlay::practice::Reader>,
    model: Option<Model>,
    assets: PathBuf,
    course: Arc<Course>,
    /// The transactions before the part that is replayed now, and those of all parts when there are several.
    part: (u64, Option<u64>),
    watch: Option<Watch>,
    /// What is sent to a solve that is made, for the record of the run.
    pub(super) held: Held,
}

impl Ground {
    pub(super) fn of(shell: &mut ShellHost) -> Ground {
        let model = shell.lifecycle.exact.clone().map(Model::Known);
        Ground {
            kernel: shell.kernel.clone(),
            origins: shell.lifecycle.origins.keys().cloned().collect(),
            check: shell.overlay.as_ref().map(overlay::check_of),
            overlay: overlay::practice::Reader::of(shell.overlay.as_ref()),
            model: model.or_else(|| shell.exact.take().map(Model::Loading)),
            assets: shell.assets.clone(),
            course: Arc::default(),
            part: (0, None),
            watch: None,
            held: Held::default(),
        }
    }

    /// [`Ground::of`] for work beside the openings: it takes nothing out of the host, and loads the exact model itself
    /// when the host has none yet.
    pub(super) fn apart(shell: &ShellHost) -> Ground {
        Ground {
            kernel: shell.kernel.clone(),
            origins: Vec::new(),
            check: shell.overlay.as_ref().map(overlay::check_of),
            overlay: overlay::practice::Reader::of(shell.overlay.as_ref()),
            model: shell.lifecycle.exact.clone().map(Model::Known),
            assets: shell.assets.clone(),
            course: Arc::default(),
            part: (0, None),
            watch: None,
            held: Held::default(),
        }
    }

    /// Gives the host the exact model, or its load, back.
    pub(super) fn back(self, shell: &mut ShellHost) {
        match self.model {
            Some(Model::Known(exact)) => shell.lifecycle.exact = Some(exact),
            Some(Model::Loading(load)) => shell.exact = Some(load),
            None => {}
        }
    }

    /// [`ShellHost::gate`].
    pub(super) fn gate(&self) -> Result<overlay::Gate, Failure> {
        let check = self.check.as_ref().ok_or_else(|| fail("the customisation overlay is not installed"))?;
        check.gate().map_err(fail)
    }

    pub(super) fn exact(&mut self) -> Result<Arc<Exact>, Failure> {
        let exact = match self.model.take() {
            Some(Model::Known(exact)) => Ok(exact),
            Some(Model::Loading(load)) => preload::exact_result(load.join()),
            None => preload::load_exact(&self.assets),
        }
        .map_err(fail)?;
        self.model = Some(Model::Known(exact.clone()));
        Ok(exact)
    }

    /// The next part of the opening begins after `before` transactions of `whole`.
    pub(super) fn part(&mut self, before: usize, whole: usize) {
        self.part = (before as u64, Some(whole as u64));
    }

    /// Tells that `done` of the part's `total` transactions are replayed. Whether the opening goes on.
    pub(super) fn goes_on(&self, done: usize, total: usize) -> bool {
        let (before, whole) = self.part;
        let done = before + done as u64;
        self.course.total.store(whole.unwrap_or(total as u64), Ordering::Relaxed);
        self.course.done.store(done, Ordering::Relaxed);
        self.at(OpeningStep::Replayed(done));
        !self.stopped()
    }

    /// The script `n` comes next. Whether the opening goes on.
    pub(super) fn script(&self, n: usize) -> bool {
        self.at(OpeningStep::Script(n));
        !self.stopped()
    }

    fn at(&self, step: OpeningStep) {
        self.watch.iter().for_each(|watch| watch(step));
    }

    /// Set once the opening is told to stop, for a step that asks for itself.
    pub(super) fn stopping(&self) -> Arc<AtomicBool> {
        self.course.stopped.clone()
    }

    fn stopped(&self) -> bool {
        self.course.stopped()
    }
}

enum Job {
    Replay(Asked, Ground),
    /// A new solve gets its place, or goes when its opening was stopped.
    Stand(Box<Replayed>, Arc<Course>, Option<Watch>),
}

/// What came of a job.
enum Done {
    Replayed {
        /// What it was asked for, or `None` when the thread is lost.
        job: Option<(Asked, Ground)>,
        made: Result<Box<Replayed>, Failure>,
    },
    Stood(Result<Placed, Failure>),
}

/// A new solve that has its place.
enum Placed {
    /// Beside the open solve, which stays open.
    Beside(Stood),
    /// It is open there, and waits to be taken over.
    Open(Box<Replayed>),
}

impl Placed {
    /// [`Made::told`].
    fn told(&mut self) {
        match self {
            Placed::Beside(stood) => stood.told(),
            Placed::Open(replayed) => replayed.made.iter_mut().for_each(Made::told),
        }
    }
}

impl Replayed {
    /// Whether it is a new solve that has no place yet.
    fn placeless(&self) -> bool {
        self.back.is_some() || self.made.as_ref().is_some_and(|made| matches!(made.at, At::Beside(_)))
    }

    /// Whether its files still hold what was replayed. Of a solve without a place nobody asks that.
    fn still(&self) -> Result<(), Failure> {
        if self.placeless() {
            return Ok(());
        }
        self.ready.still().map_err(|(code, why)| match &self.made {
            Some(made) => (code, made.not_open(why)),
            None => (code, why),
        })
    }

    /// Gives a new solve its place, if `decide` agrees right before. One that the window goes to is opened there, so that
    /// its taking over reads nothing that is as long as the solve or its things.
    fn stand(mut self: Box<Self>, decide: &dyn Fn() -> bool) -> Result<Placed, Failure> {
        if let Some(back) = self.back.take() {
            drop(self);
            return back.stand(decide).map(Placed::Beside);
        }
        let mut made = self.made.take().ok_or_else(|| fail("no new solve was made"))?;
        if !made.opens {
            drop(self);
            made.publish(decide)?;
            return Ok(Placed::Beside(made.stands_beside()));
        }
        made.publish(decide)?;
        made.open(&mut self.ready)?;
        self.ready.look().map_err(|(code, why)| (code, made.not_open(why)))?;
        self.made = Some(made);
        Ok(Placed::Open(self))
    }
}

fn compute(job: Job) -> Done {
    match job {
        Job::Replay(asked, ground) => replay(asked, ground),
        Job::Stand(replayed, course, watch) => {
            let at = |step| watch.iter().for_each(|watch| watch(step));
            at(OpeningStep::Standing);
            let stand = || replayed.stand(&|| course.may_stand());
            let stood = catch_unwind(AssertUnwindSafe(stand));
            let stood = stood.unwrap_or_else(|_| Err(fail("the step that gives the solve its place panicked")));
            let stood = if course.stopped() { Err(stopped()) } else { stood };
            at(OpeningStep::Done);
            Done::Stood(stood)
        }
    }
}

fn replay(asked: Asked, mut ground: Ground) -> Done {
    ground.at(OpeningStep::Reading);
    let replay = || {
        let mut replayed = Box::new(asked.replay(&mut ground)?);
        // Here, and not when the solve is taken over, which the window's thread does. A new one is looked at in its place.
        if !ground.stopped() && !replayed.placeless() {
            replayed.ready.look()?;
        }
        Ok(replayed)
    };
    let made = catch_unwind(AssertUnwindSafe(replay)).unwrap_or_else(|_| Err(fail("the replay of the solve panicked")));
    // A stopped opening lets go of its folder here, before anybody hears of its end.
    let made = if ground.stopped() { Err(stopped()) } else { made };
    ground.at(OpeningStep::Done);
    Done::Replayed { job: Some((asked, ground)), made }
}

fn stopped() -> Failure {
    fail(format!("{BY_USER}: the opening was stopped"))
}

/// The opening that has a number and no receipt yet.
struct Now {
    job: u64,
    row: String,
    /// The files of the request, for the answer.
    files: Option<Value>,
    course: Arc<Course>,
    ready: Option<(Asked, Box<Replayed>)>,
    /// What was asked for, while its new solve gets its place.
    asked: Option<Asked>,
    /// Whether the solver stopped it, also too late to keep its new solve from its place: the window does not go there.
    left: bool,
    /// The opening, for the record of the run: work of no solve, as it outlives the one that is open.
    work: Work,
}

impl Now {
    /// Whether the worker has an answer to give. It has none for an opening that waits to be taken over, also when its new
    /// solve has its place already.
    fn running(&self) -> bool {
        self.ready.is_none()
    }

    /// The new solve that waits and has no place yet.
    fn placeless(&mut self) -> Option<(Asked, Box<Replayed>)> {
        self.ready.take_if(|(_, ready)| ready.placeless())
    }
}

/// The openings of one handle.
#[derive(Default)]
pub(crate) struct Openings {
    worker: Option<Worker<Job, Done>>,
    /// A job that no thread took, computed where it stood.
    here: Option<Done>,
    now: Option<Now>,
    /// The newest opening that ended without its solve, and why, or with one that stands beside the open one: what a late
    /// taking over is answered.
    ended: Option<(u64, Result<Stood, Failure>)>,
    issued: u64,
    watch: Option<Watch>,
    /// Goes after the worker, which the end of the handle waits for.
    pub(super) last: Last,
}

impl Drop for Openings {
    /// Stops the worker, which the end of its handle waits for.
    fn drop(&mut self) {
        self.stop();
        let Some(now) = &mut self.now else { return };
        let (late, work) = (now.running() && !now.course.stopped(), std::mem::take(&mut now.work));
        // A solve that has the word for its place gets it.
        let stood = match self.next(late) {
            Some(Done::Stood(Ok(mut placed))) if late => {
                placed.told();
                matches!(placed, Placed::Beside(_))
            }
            _ => false,
        };
        work.end(if stood { Fate::Completed } else { Fate::Cancelled });
    }
}

impl Openings {
    pub(crate) fn job(&self) -> Option<JobRow> {
        let now = self.now.as_ref().filter(|now| !now.course.stopped())?;
        let total = now.course.total.load(Ordering::Relaxed);
        Some(JobRow {
            owner: M6H_JOB_OPENING,
            job: now.job,
            command: format!("opening/{}", now.job),
            request: String::new(),
            row: Some(now.row.clone()),
            running: now.running(),
            progress: (total > 0).then(|| (now.course.done.load(Ordering::Relaxed), total)),
        })
    }

    fn stop(&self) {
        if let Some(now) = &self.now {
            now.course.stop();
            self.watch.iter().for_each(|watch| watch(OpeningStep::Stopping));
        }
    }

    fn submit(&mut self, asked: Asked, ground: Ground, row: &str, files: Option<Value>) -> u64 {
        self.issued += 1;
        let number = FIRST + self.issued;
        let course = Arc::clone(&ground.course);
        let work = Solve::job(Some(&format!("opening/{number}")));
        self.now =
            Some(Now { job: number, row: row.to_owned(), files, course, ready: None, asked: None, left: false, work });
        self.hand(Job::Replay(asked, ground));
        number
    }

    fn hand(&mut self, job: Job) {
        if self.worker.is_none() {
            self.worker = Worker::start("c600-shell-opening", compute);
        }
        let left = match &self.worker {
            Some(worker) => worker.submit(job).err(),
            None => Some(job),
        };
        self.here = left.map(compute);
    }

    /// Hands a new solve that waits for its place to the worker, which gives it that, or takes it back after a stop. Whether
    /// one waited.
    fn stand(&mut self) -> bool {
        let Some(now) = &mut self.now else { return false };
        let Some((asked, ready)) = now.placeless() else { return false };
        now.asked = Some(asked);
        let job = Job::Stand(ready, now.course.clone(), self.watch.clone());
        self.hand(job);
        true
    }

    /// What the worker finished, or, with `wait`, will have finished. A thread that ended with its job answers for it,
    /// and the next job starts another.
    fn next(&mut self, wait: bool) -> Option<Done> {
        if self.here.is_some() {
            return self.here.take();
        }
        let done = &self.worker.as_ref()?.done;
        let answer = if wait { done.recv().map_err(|_| TryRecvError::Disconnected) } else { done.try_recv() };
        match answer {
            Ok(done) => Some(done),
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => {
                self.worker = None;
                Some(Done::Replayed { job: None, made: Err(fail("the thread that opened the solve ended")) })
            }
        }
    }
}

impl ShellHost {
    /// Calls `watch` at every step of the worker that opens a solve, so that a test can hold it there.
    #[doc(hidden)]
    pub fn watch_openings(&mut self, watch: Watch) {
        self.openings.watch = Some(watch);
    }

    /// Hands `asked`, the row `row`, to the worker; its number.
    pub(super) fn open_beside(&mut self, asked: Asked, row: &str, files: Option<Value>) -> u64 {
        let mut ground = Ground::of(self);
        ground.watch = self.openings.watch.clone();
        self.openings.submit(asked, ground, row, files)
    }

    /// Refuses what would switch or end the open solve while another one is being opened.
    pub(crate) fn no_opening(&mut self) -> Result<(), Failure> {
        self.land_opening();
        match self.openings.now {
            Some(_) => Err(fail(format!("{LANE_FULL}: another solve is being opened: take it over or stop it first"))),
            None => Ok(()),
        }
    }

    /// Takes in what the worker finished, if anything. A refusal and a stop get their receipt here; a solve that stands
    /// waits for [`ShellHost::take_opening`].
    pub(crate) fn land_opening(&mut self) {
        self.openings.last.polled(self.turns.is_some());
        // The receipt names the open solve's position, which a key batch in flight holds.
        if self.openings.now.is_none() || self.keys.flying() {
            return;
        }
        if let Some(done) = self.openings.next(false) {
            self.landed(done);
        }
    }

    fn landed(&mut self, done: Done) {
        let (job, made) = match done {
            Done::Replayed { job, made } => (job, made),
            Done::Stood(stood) => return self.stood(stood),
        };
        let asked = job.map(|(asked, ground)| {
            ground.back(self);
            asked
        });
        let Some(now) = &mut self.openings.now else { return };
        let stop = now.course.stopped();
        match (asked, made) {
            (Some(asked), Ok(ready)) if !stop => now.ready = Some((asked, ready)),
            (_, made) => {
                let failure = if stop { stopped() } else { made.err().unwrap_or_else(stopped) };
                self.end_opening(failure, stop);
            }
        }
    }

    /// A new solve has its place. The opening of one that stays beside the open solve ends, also when nobody asks for it any
    /// more. One that the window goes to waits for that, unless the solver stopped it meanwhile.
    fn stood(&mut self, mut stood: Result<Placed, Failure>) {
        stood.iter_mut().for_each(Placed::told);
        let Some(now) = &mut self.openings.now else { return };
        let stop = now.course.stopped();
        let stood = match stood {
            Ok(Placed::Beside(stood)) => stood,
            Ok(Placed::Open(replayed)) if now.left => return self.leave(&replayed),
            Ok(Placed::Open(replayed)) => return now.ready = now.asked.take().map(|asked| (asked, replayed)),
            Err(failure) => return self.end_opening(failure, stop),
        };
        let Some(Now { job, row, work, .. }) = self.openings.now.take() else { return };
        work.end(Fate::Completed);
        self.opening_receipt(job, row, None);
        self.openings.ended = Some((job, Ok(stood)));
    }

    /// The solver stopped the opening of `replayed`, which may be a new solve that has its place by now: then it stays there.
    fn leave(&mut self, replayed: &Replayed) {
        let (code, why) = stopped();
        let why = match &replayed.made {
            Some(made) => made.not_open(why),
            None => why,
        };
        self.end_opening((code, why), true);
    }

    /// The opening ends without its solve: its one receipt.
    fn end_opening(&mut self, failure: Failure, stop: bool) {
        let Some(Now { job, row, work, .. }) = self.openings.now.take() else { return };
        work.end(if stop { Fate::Cancelled } else { Fate::Refused });
        self.openings.last.mark = None;
        self.opening_receipt(job, row, Some((&failure.1, stop)));
        self.openings.ended = Some((job, Err(failure)));
    }

    fn opening_receipt(&mut self, job: u64, row: String, why: Option<(&str, bool)>) {
        let open = self.known().map(|known| known.position);
        let at = open.or_else(|| self.retired.clone()).unwrap_or_else(|| nowhere(&self.kernel));
        let mut step = Step::session(Some(at.clone()), at);
        (step.source, step.row, step.job) = (Source::Job, Some(row), Some(job));
        if let Some((message, stop)) = why {
            step.outcome = if stop { Outcome::Cancelled } else { Outcome::Refused };
            step.code = stop.then(|| BY_USER.to_owned());
            step.message = Some(message.to_owned());
        }
        self.receive(step, self.assigned);
    }

    /// The solver stops the opening. One that waits to be taken over ends here, and one that runs, or has a new solve without
    /// a place, once its worker let go. A new solve that is getting its place by then keeps it, and is not opened.
    pub(crate) fn stop_opening(&mut self) {
        self.openings.stop();
        if self.openings.stand() {
            return;
        }
        let Some(now) = &mut self.openings.now else { return };
        now.left = true;
        if let Some((_, replayed)) = now.ready.take() {
            self.leave(&replayed);
        }
    }

    /// Stops the opening, if there is one, and waits until it has let go. The worker ends at its next transaction.
    pub(crate) fn finish_opening(&mut self) {
        self.stop_opening();
        if self.openings.now.is_some() {
            if let Some(done) = self.openings.next(true) {
                self.landed(done);
            }
        }
    }

    /// Whether an opening has no receipt yet.
    pub(crate) fn opens(&self) -> bool {
        self.openings.now.is_some()
    }

    /// Takes the solve of the opening `job` over ([`super::m6h_lifecycle_take`]).
    pub(super) fn take_opening(&mut self, job: u64) -> Result<(), Failure> {
        self.drain_keys()?;
        self.land_opening();
        if self.openings.now.as_ref().is_none_or(|now| now.job != job) {
            return match self.openings.ended.as_ref().filter(|(ended, _)| *ended == job) {
                Some((_, Ok(stood))) => {
                    let outcome = stood.outcome(job);
                    respond(self, None, Some(outcome))
                }
                Some((_, Err(why))) => Err(why.clone()),
                None => Err(invalid(format!("{job} is no opening"))),
            };
        }
        if let Some(now) = self.openings.now.as_ref().filter(|now| now.running()) {
            let stop = now.course.stopped();
            return Err(if stop { stopped() } else { fail(format!("{LANE_FULL}: the solve is still being opened")) });
        }
        let ready = self.openings.now.as_ref().and_then(|now| now.ready.as_ref());
        // The open solve has a say as it is now, and may be asked again: the opening waits. A rescue gets its place before that,
        // and what would refuse the taking over all the same is told first, so that no text is given up for either.
        if !ready.is_some_and(|(asked, replayed)| asked.stays() || asked.rescues() && replayed.placeless()) {
            if let Err(unsaved) = nothing_unsaved(self) {
                let ready = self.openings.now.as_ref().and_then(|now| now.ready.as_ref());
                if let Some(why) = ready.and_then(|(_, replayed)| replayed.still().err()) {
                    self.end_opening(why.clone(), false);
                    return Err(why);
                }
                return Err(unsaved);
            }
        }
        if let Some((asked, mut replayed)) = self.openings.now.as_mut().and_then(|now| now.placeless()) {
            let begun = asked.begin(self, &mut replayed);
            if let Some(now) = &mut self.openings.now {
                now.ready = Some((asked, replayed));
            }
            if let Err(why) = begun {
                self.end_opening(why.clone(), false);
                return Err(why);
            }
            self.openings.stand();
            return Err(fail(format!("{LANE_FULL}: the solve is getting its place")));
        }
        let Some(Now { row, files, ready: Some((asked, ready)), work, .. }) = self.openings.now.take() else {
            return Err(fail("the opening has no solve"));
        };
        self.lifecycle.taking = Some(job);
        let entered = asked.enter(self, *ready);
        work.end(if entered.is_ok() { Fate::Completed } else { Fate::Refused });
        // The receipt of the new session has the number, unless no session began.
        if self.lifecycle.taking.take().is_some() {
            self.opening_receipt(job, row, entered.as_ref().err().map(|why| (why.1.as_str(), false)));
        }
        match entered {
            Ok(outcome) => respond(self, files.as_ref(), Some(outcome)),
            Err(failure) => {
                self.openings.last.mark = None;
                self.openings.ended = Some((job, Err(failure.clone())));
                Err(failure)
            }
        }
    }
}

/// The position of a handle that has no solve open and had none, for a receipt that must name one.
pub(super) fn nowhere(kernel: &Kernel) -> Position {
    let (none, at) = (String::new, HistoryPosition::default());
    let revision = Revision {
        session: none(),
        epoch: 0,
        identity: kernel.identity().model_id,
        mode: "",
        head: none(),
        state: 0,
        workspace: 0,
        protection: 0,
        digest: none(),
    };
    Position { revision, order: 0, moves: at, layout: at, desk: at, moments: Vec::new() }
}
