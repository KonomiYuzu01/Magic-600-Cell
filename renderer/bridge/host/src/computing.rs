//! The preview of a long word off the shell's frame thread (K2 P4, draft).
//!
//! The layer hands out the job of a preview whose word is longer than [`SHORT_WORD`] and no repair
//! (`CommandLayer::take_preview_job`), and one worker thread computes it: first the preview, then its picture
//! ([`Whole`]), which for a retained word takes the longer time. The frame thread takes in what is ready on every pump
//! and frame ([`crate::turns::Turns::run_jobs`]) and never waits for it. The layer judges the result again and ends a job
//! that a change outdated; this module only carries jobs and results.
//!
//! - The layer's own half of a job stops the worker at its next letter, or within [`Whole`]'s search. So a newer preview
//!   waits for little, and so does the end of a session, which drops the layer first and then joins the thread.
//! - A computation that panics, or a thread that is lost, is the ordinary failure of that preview. A picture that fails
//!   leaves the preview without one: the next poll tells it, and what was not drawn cannot commit.
//! - The word that a run ended with goes the same way when it is as long (`CommandLayer::take_run_preview`): the run goes on
//!   until its preview is there or is none ([`crate::programs`]).
//! - Without a thread the job is computed where it stands.
//! - A check of the draft (K2, gap package 15) has a thread of its own, so that no preview waits behind one. Without a
//!   thread it fails: the frame thread computes none.
//! - A check of a construction of the last buffer (K2 P6.26) has one too, and the same holds. One of 98,380 turns, among the
//!   longest, took 58 ms in a release build on a cloud computer (`measured` in `c600-command/tests/endgame.rs`).
//! - The comparisons and checks of the solver's macros (K2 P6.22 and P6.23) share a third one, one after the other.

use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::mpsc::{channel, Receiver, Sender, TryRecvError};
use std::sync::Arc;
use std::thread::JoinHandle;

use c600_command::{
    BuiltCheck, BuiltEndgame, BuiltJumbleScramble, BuiltMacroCheck, BuiltPreview, CheckJob, CommandLayer, EndgameJob,
    JumbleScrambleJob, MacroCheckJob, PreviewJob, RunWord, Store,
};
use c600_jumble::Context as Exact;

use crate::preview::effect::{Built, Whole};

/// The longest word whose preview the frame thread builds itself, in the frame of its press: the longest whose whole
/// press takes less than 4 ms with Jumble on. A single key stays under it.
///
/// Measured on 25 December 2026 in a release build over the fake core, while other programs ran on the computer
/// (`the_time_of_a_preview_by_letters` in `tests/preview_commit.rs`). The smallest and the middle of 15 presses, with
/// letters at a cap that was turned before: 3.62 and 3.88 ms for 1 letter, 4.31 and 4.49 ms for 2, 4.97 and 5.09 ms for
/// 3, 398 and 404 ms for 500. The drawing takes 2.6 ms of each. The first letter at another cap takes 5.5 ms more, for
/// its twists, as a turn there does; that is why no longer word is worth the wait.
///
/// A repair has two or three letters and stays here too, since [`crate::preview::m6h_preview_build`] answers with it.
pub const SHORT_WORD: usize = 1;

/// Where the worker is with preview number `.0`, for a test that holds it there ([`crate::ShellHost::watch_previews`]).
#[doc(hidden)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PreviewStep {
    /// Before this letter turns.
    Letter(u64, usize),
    /// Before the picture is made.
    Drawing(u64),
    /// Before the result goes back.
    Done(u64),
    /// Before this letter of a check turns.
    Check(usize),
    /// Before the check of a construction of the last buffer.
    Endgame,
    /// Before a comparison or a check of the solver's macros.
    Macros,
    /// On the thread of the session, which ends: the workers were told to stop, and it waits for them next.
    Ends,
}

/// What a test does at each [`PreviewStep`], on the worker's thread but for [`PreviewStep::Ends`].
#[doc(hidden)]
pub type Watch = Arc<dyn Fn(PreviewStep) + Send + Sync>;

type Picture = Result<Whole, String>;

/// What came of one job. A preview has no picture when nothing needs it any more.
struct Done {
    built: BuiltPreview,
    picture: Option<Picture>,
}

/// Computes `job` and draws what it made.
fn compute(exact: &Exact, job: PreviewJob, watch: Option<&Watch>) -> Done {
    let at = |step: PreviewStep| watch.into_iter().for_each(|watch| watch(step));
    let (id, lost) = (job.id(), job.lost("the preview's computation panicked"));
    let run = || job.run_with(&mut |letter| at(PreviewStep::Letter(id, letter)));
    let built = catch_unwind(AssertUnwindSafe(run)).unwrap_or(lost);
    let draw = || {
        let made = built.preview().map(Built::Retained).or(built.word_preview().map(Built::Word))?;
        at(PreviewStep::Drawing(id));
        Whole::of(exact, made, &mut || !built.abandoned()).transpose()
    };
    let panicked = |_| Some(Err("the preview's drawing panicked".to_owned()));
    let picture = catch_unwind(AssertUnwindSafe(draw)).unwrap_or_else(panicked);
    // A test's own panic here loses the thread, as nothing of the host's can.
    at(PreviewStep::Done(id));
    Done { built, picture }
}

type Job = (PreviewJob, Option<Watch>);

/// Computes the check `job`.
fn check((job, watch): (CheckJob, Option<Watch>)) -> BuiltCheck {
    let lost = job.lost("the check's computation panicked");
    let mut at = |letter| watch.iter().for_each(|watch| watch(PreviewStep::Check(letter)));
    catch_unwind(AssertUnwindSafe(|| job.run(&mut at))).unwrap_or(lost)
}

/// Computes the check `job` of a construction of the last buffer.
fn endgame((job, watch): (EndgameJob, Option<Watch>)) -> BuiltEndgame {
    let lost = job.lost("the check's computation panicked");
    let run = || {
        watch.iter().for_each(|watch| watch(PreviewStep::Endgame));
        job.run()
    };
    catch_unwind(AssertUnwindSafe(run)).unwrap_or(lost)
}

/// Computes the comparison or the check `job` of the solver's macros.
fn check_macros((job, watch): (MacroCheckJob, Option<Watch>)) -> BuiltMacroCheck {
    let lost = job.lost("the check's computation panicked");
    let run = || {
        watch.iter().for_each(|watch| watch(PreviewStep::Macros));
        job.run()
    };
    catch_unwind(AssertUnwindSafe(run)).unwrap_or(lost)
}

/// One thread that does jobs of kind `J` in their order and gives a `D` for each.
pub(crate) struct Worker<J, D> {
    jobs: Option<Sender<J>>,
    pub(crate) done: Receiver<D>,
    thread: Option<JoinHandle<()>>,
}

impl<J: Send + 'static, D: Send + 'static> Worker<J, D> {
    pub(crate) fn start(name: &str, mut work: impl FnMut(J) -> D + Send + 'static) -> Option<Worker<J, D>> {
        let (jobs, inbox) = channel::<J>();
        let (outbox, done) = channel();
        let work = move || {
            while let Ok(job) = inbox.recv() {
                if outbox.send(work(job)).is_err() {
                    return;
                }
            }
        };
        let thread = std::thread::Builder::new().name(name.to_owned()).spawn(work).ok()?;
        Some(Worker { jobs: Some(jobs), done, thread: Some(thread) })
    }

    /// Hands `job` to the thread, or gives it back when the thread has ended.
    pub(crate) fn submit(&self, job: J) -> Result<(), J> {
        match &self.jobs {
            Some(jobs) => jobs.send(job).map_err(|error| error.0),
            None => Err(job),
        }
    }
}

impl<J, D> Drop for Worker<J, D> {
    /// Ends the thread with the job it has, and waits for it.
    fn drop(&mut self) {
        self.jobs = None;
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// The checks of one kind, which have a thread of their own once there is one. The frame thread computes none.
struct Aside<J, D> {
    worker: Option<Worker<(J, Option<Watch>), D>>,
    /// The answer of the newest one, should its thread be lost.
    lost: Option<D>,
}

impl<J, D> Default for Aside<J, D> {
    fn default() -> Self {
        Aside { worker: None, lost: None }
    }
}

impl<J: Send + 'static, D: Send + 'static> Aside<J, D> {
    /// Gives `to` what is done, by `finish`, then hands the job that `next` takes from it, which comes with the answer should
    /// it be lost, to the thread `name`, which does `work`.
    fn turn<L>(
        &mut self,
        name: &str,
        work: fn((J, Option<Watch>)) -> D,
        watch: Option<&Watch>,
        to: &mut L,
        finish: impl Fn(&mut L, D),
        next: impl FnOnce(&mut L) -> Option<(D, J)>,
    ) {
        while let Some(worker) = &self.worker {
            match worker.done.try_recv() {
                Ok(built) => finish(to, built),
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    self.worker = None;
                    self.lost.take().into_iter().for_each(|lost| finish(to, lost));
                }
            }
        }
        let Some((lost, job)) = next(to) else { return };
        self.worker = self.worker.take().or_else(|| Worker::start(name, work));
        self.lost = Some(lost);
        let given = self.worker.as_ref().is_some_and(|worker| worker.submit((job, watch.cloned())).is_ok());
        self.lost.take_if(|_| !given).into_iter().for_each(|lost| finish(to, lost));
    }
}

/// The previews and checks of one session that are computed off the frame thread. It is dropped after its layer, whose
/// end stops the worker.
#[derive(Default)]
pub(crate) struct Computing {
    worker: Option<Worker<Job, Done>>,
    /// The answer of the newest job, should its thread be lost.
    lost: Option<BuiltPreview>,
    checks: Aside<CheckJob, BuiltCheck>,
    endgames: Aside<EndgameJob, BuiltEndgame>,
    macros: Aside<MacroCheckJob, BuiltMacroCheck>,
    /// The picture of the pending preview, by its number, until the view draws it.
    picture: Option<(u64, Picture)>,
    watch: Option<Watch>,
}

impl Drop for Computing {
    fn drop(&mut self) {
        self.watch.iter().for_each(|watch| watch(PreviewStep::Ends));
    }
}

impl Computing {
    /// Gives the layer everything that the worker finished, then takes the queued preview when its word is long.
    pub(crate) fn turn<S: Store>(&mut self, layer: &mut CommandLayer<S>, exact: &Arc<Exact>) {
        while let Some(done) = self.next() {
            self.land(layer, done);
        }
        if let Some(job) = layer.take_preview_job(SHORT_WORD) {
            self.begin(layer, job, exact);
        }
        let pending = layer.pending_preview().map(|preview| preview.id);
        self.picture.take_if(|(id, _)| pending != Some(*id));
    }

    /// Takes the preview of the word that the run of job `job` ended with, when the word is long and would be a preview now.
    /// Whether it did: then the run waits for it (`CommandLayer::run_preview`).
    pub(crate) fn take_run<S: Store>(
        &mut self,
        layer: &mut CommandLayer<S>,
        exact: &Arc<Exact>,
        job: u64,
        word: &RunWord,
    ) -> bool {
        let Some(work) = layer.take_run_preview(job, word, SHORT_WORD) else { return false };
        self.begin(layer, work, exact);
        true
    }

    /// Hands `job` to the worker, or computes it here when there is none.
    fn begin<S: Store>(&mut self, layer: &mut CommandLayer<S>, job: PreviewJob, exact: &Arc<Exact>) {
        if let Some(done) = self.submit(job, exact) {
            self.land(layer, done);
        }
    }

    /// Gives the layer the checks that are done, then hands each that waits to the thread of its kind.
    pub(crate) fn turn_checks<S: Store>(&mut self, layer: &mut CommandLayer<S>) {
        let Computing { checks, endgames, macros, watch, .. } = self;
        let watch = watch.as_ref();
        let lost = "the thread that computed the check ended";
        checks.turn("c600-shell-check", check, watch, layer, |layer, built| drop(layer.finish_check_job(built)), |layer| {
            layer.take_check_job().map(|job| (job.lost(lost), job))
        });
        let finish = |layer: &mut CommandLayer<S>, built| drop(layer.finish_endgame_job(built));
        endgames.turn("c600-shell-endgame", endgame, watch, layer, finish, |layer| {
            layer.take_endgame_job().map(|job| (job.lost(lost), job))
        });
        let finish = |layer: &mut CommandLayer<S>, built| drop(layer.finish_macro_check(built));
        macros.turn("c600-shell-macros", check_macros, watch, layer, finish, |layer| {
            layer.take_macro_check().map(|job| (job.lost(lost), job))
        });
    }

    fn land<S: Store>(&mut self, layer: &mut CommandLayer<S>, Done { built, picture }: Done) {
        let id = built.id();
        if layer.finish_preview_job(built).is_some() {
            (self.picture, self.lost) = (picture.map(|picture| (id, picture)), None);
        }
    }

    /// The next result that is ready. A thread that ended with a job answers for it, and the next job starts another.
    fn next(&mut self) -> Option<Done> {
        match self.worker.as_ref()?.done.try_recv() {
            Ok(done) => Some(done),
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => {
                self.worker = None;
                self.lost.take().map(|built| Done { built, picture: None })
            }
        }
    }

    /// Hands `job` to the worker. Its result when there is no thread, so that it is computed here.
    fn submit(&mut self, job: PreviewJob, exact: &Arc<Exact>) -> Option<Done> {
        if self.worker.is_none() {
            // A job that a newer one replaced ends at its first letter.
            let exact = Arc::clone(exact);
            let work = move |(job, watch): Job| compute(&exact, job, watch.as_ref());
            self.worker = Worker::start("c600-shell-preview", work);
        }
        self.lost = Some(job.lost("the thread that computed the preview ended"));
        let job = match &self.worker {
            Some(worker) => worker.submit((job, self.watch.clone())).err()?.0,
            None => job,
        };
        Some(compute(exact, job, None))
    }

    /// The picture of preview `id`, when the worker made it and nobody took it yet.
    pub(crate) fn take_picture(&mut self, id: u64) -> Option<Picture> {
        self.picture.take_if(|(of, _)| *of == id).map(|(_, picture)| picture)
    }

    pub(crate) fn keep_picture(&mut self, id: u64, whole: Whole) {
        self.picture = Some((id, Ok(whole)));
    }

    pub(crate) fn watch(&mut self, watch: Watch) {
        self.watch = Some(watch);
    }

    #[cfg(test)]
    pub(crate) fn lose_thread(&mut self) {
        let (outbox, done) = channel();
        std::mem::forget(outbox);
        self.worker = Some(Worker { jobs: None, done, thread: None });
    }
}

/// Jumbled scrambles of one session computed off the frame thread. Dropped after the layer, whose end stops the worker.
#[derive(Default)]
pub(crate) struct Scrambling {
    worker: Option<Worker<JumbleScrambleJob, BuiltJumbleScramble>>,
    lost: Option<BuiltJumbleScramble>,
}

impl Scrambling {
    pub(crate) fn turn<S: Store>(&mut self, layer: &mut CommandLayer<S>) {
        while let Some(built) = self.next() {
            if layer.finish_jumble_scramble_job(built).is_some() {
                self.lost = None;
            }
        }
        if let Some(job) = layer.take_jumble_scramble_job() {
            if let Some(built) = self.submit(job) {
                if layer.finish_jumble_scramble_job(built).is_some() {
                    self.lost = None;
                }
            }
        }
    }

    fn next(&mut self) -> Option<BuiltJumbleScramble> {
        match self.worker.as_ref()?.done.try_recv() {
            Ok(built) => Some(built),
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => {
                self.worker = None;
                self.lost.take()
            }
        }
    }

    fn submit(&mut self, job: JumbleScrambleJob) -> Option<BuiltJumbleScramble> {
        if self.worker.is_none() {
            let work = |job: JumbleScrambleJob| {
                let lost = job.lost("the scramble computation panicked");
                catch_unwind(AssertUnwindSafe(move || job.run())).unwrap_or(lost)
            };
            self.worker = Worker::start("c600-shell-scramble", work);
        }
        self.lost = Some(job.lost("the thread that computed the scramble ended"));
        let job = match &self.worker {
            Some(worker) => worker.submit(job).err()?,
            None => job,
        };
        let lost = job.lost("the scramble computation panicked");
        Some(catch_unwind(AssertUnwindSafe(move || job.run())).unwrap_or(lost))
    }
}
