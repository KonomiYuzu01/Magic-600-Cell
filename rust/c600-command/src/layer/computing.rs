//! The computation of a preview, apart from the layer (K2 P4; draft).
//!
//! The preview of a long word takes many times longer than a frame. So the layer hands it out as a [`PreviewJob`], which
//! owns everything that the computation reads, for a host's worker to run ([`CommandLayer::take_preview_job`]), and takes
//! the result in ([`CommandLayer::finish_preview_job`]). [`CommandLayer::run_jobs`] makes the same job and runs it where
//! it stands, so there is one computation.
//!
//! - A job that was handed out keeps its place on the exclusive lane: its receipt runs, its preview is building, and
//!   whatever ends a waiting job ends it, a cancel, a stop, a moved head or a restart. The layer's half of it owns the
//!   stop flag, so the worker stops at its next letter as soon as the layer lets go of the job, the layer's own end
//!   included.
//! - A result is taken in only for the job it was made for, and only while the head, the mode, the protection, the policy,
//!   the menu and the records that the draft read are the ones it was made from. What changes one of them ends the
//!   computation at once (`cancelled(replaced_revision)`).
//! - A computation holds the exclusive lane against runs alone. The solver's next preview takes its place
//!   (`cancelled(superseded)`), and the solver's other jobs go on beside it.
//! - No preview commits while another one is computed ([`CommandLayer::computing`]).
//! - The word that a run ended with is handed out by [`CommandLayer::take_run_preview`] alone. Its run goes on meanwhile,
//!   its computation ends with its run, and the preview takes the slot by the rules of a run's word
//!   ([`super::run_preview`]), which are asked again when the result comes.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use c600_jumble::state::{State, Status as TurnStatus};

use super::notes::{Entered, Maker};
use super::preview::{blocked, by_orbit, engine, resolved, Named, MARKS};
use super::scramble::{draw_jumble, JumbleRecord, StagedJumble, MAX_STEP_RETRIES};
use super::*;

/// The layer's half of a preview that is computed elsewhere.
pub(super) struct Held {
    stop: Stop,
    pub(super) letters: usize,
    /// How many of them the worker has turned.
    turned: Arc<AtomicU64>,
    basis: Basis,
    /// The job of the run that ended with the word, when a run did.
    pub(super) run: Option<u64>,
}

impl Held {
    pub(super) fn turned(&self) -> u64 {
        self.turned.load(Ordering::Relaxed).min(self.letters as u64)
    }
}

/// Stops the computation when the layer lets go of its job.
pub(super) struct Stop(pub(super) Arc<AtomicBool>);

impl Drop for Stop {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Relaxed);
    }
}

/// What a computation was made from, as the layer checks it again when the result comes.
pub(super) struct Basis {
    deps: PreviewDeps,
    policy: ProtectionMode,
    /// The digest of the head's state.
    base: String,
    /// The records that the draft read.
    reads: Vec<RecordRead>,
    /// The set and the order of the menu that a menu word is resolved against.
    menu: Option<(String, String)>,
}

/// The computation of one preview: it reads nothing but itself.
pub struct PreviewJob {
    stopped: Arc<AtomicBool>,
    turned: Arc<AtomicU64>,
    work: Work,
}

/// What a computation gave, for [`CommandLayer::finish_preview_job`].
pub struct BuiltPreview {
    stopped: Arc<AtomicBool>,
    id: u64,
    made: Made,
}

pub(super) enum Made {
    /// The preview, the digest of its summary, and the maker of its word when that was handed out
    /// ([`CommandLayer::name_maker`]).
    Preview(Slot, String, Option<Arc<Maker>>),
    /// No preview, for the reason that [`CommandLayer::refused_preview`] gives.
    Refused(Error, Value),
    Failed(Error),
}

/// Everything that one preview is computed from.
pub(super) struct Work {
    head: PreviewHead,
    entered: Entered,
    revision: Value,
    protected: ProtectedSet,
    policy: ProtectionMode,
    of: Of,
}

enum Of {
    Retained {
        kernel: Arc<Kernel>,
        base: Snapshot,
        recipe: Recipe,
        resolved: Option<ResolvedDraft>,
        block: Option<String>,
    },
    Word {
        twists: Twists,
        base: String,
        start: State,
        letters: Vec<Value>,
        named: Option<Named>,
        whole: bool,
        hidden: bool,
        scramble: Option<(JumbleRecord, Option<Arc<StagedJumble>>)>,
        /// The head's value, for a hidden word, whose commit adopts what is derived from it here.
        head_value: Option<Box<Jumbled>>,
    },
}

impl PreviewJob {
    /// The preview's number.
    pub fn id(&self) -> u64 {
        self.work.head.id
    }

    /// How many letters its word has.
    pub fn letters(&self) -> usize {
        self.work.letters()
    }

    /// The answer for a computation that never came back, because its thread ended or could not start: the preview
    /// fails with `KN5:resource_limit.engine_lost`, and nothing else does.
    pub fn lost(&self, detail: &str) -> BuiltPreview {
        let made = Made::Failed(Error::new(code::ENGINE_LOST, detail));
        BuiltPreview { stopped: Arc::clone(&self.stopped), id: self.id(), made }
    }

    /// Computes the preview. One that the layer let go of stops at its next letter.
    pub fn run(self) -> BuiltPreview {
        self.run_with(&mut |_| {})
    }

    /// [`PreviewJob::run`], which calls `step` with the number of every letter before it turns.
    #[doc(hidden)]
    pub fn run_with(self, step: &mut dyn FnMut(usize)) -> BuiltPreview {
        let lost = self.lost("the preview was given up");
        let PreviewJob { stopped, turned, work } = self;
        let stop = Arc::clone(&stopped);
        let mut go_on = |letter: Option<usize>| {
            if let Some(letter) = letter {
                turned.store(letter as u64, Ordering::Relaxed);
                step(letter);
            }
            !stop.load(Ordering::Relaxed)
        };
        match work.compute(&mut go_on) {
            Some(made) => BuiltPreview { made, ..lost },
            None => lost,
        }
    }
}

impl BuiltPreview {
    /// The preview's number.
    pub fn id(&self) -> u64 {
        self.id
    }

    /// Whether the layer has let go of the job, so that nothing needs the result any more.
    pub fn abandoned(&self) -> bool {
        self.stopped.load(Ordering::Relaxed)
    }

    /// The preview of a retained word that it made.
    pub fn preview(&self) -> Option<&Preview> {
        match &self.made {
            Made::Preview(Slot::Retained(preview), ..) => Some(preview),
            _ => None,
        }
    }

    /// The preview of a menu word that it made.
    pub fn word_preview(&self) -> Option<&WordPreview> {
        match &self.made {
            Made::Preview(Slot::Word(preview), ..) => Some(preview),
            _ => None,
        }
    }
}

impl JobKind {
    /// How many letters the word has that a host may take from this job; `None` for a job that builds no preview, one
    /// that builds a repair's and one that was handed out.
    fn letters(&self) -> Option<usize> {
        match self {
            JobKind::Preview { recipe, .. } => Some(recipe.primitive_count()),
            JobKind::Word(draft) if draft.hidden => {
                let (rec, _) = draft.scramble.as_ref()?;
                Some((rec.meta.lattice_length().unwrap_or(0) + rec.meta.length) as usize)
            }
            JobKind::Word(draft) if !draft.whole => Some(draft.letters.len()),
            _ => None,
        }
    }
}

impl Work {
    pub(super) fn letters(&self) -> usize {
        match &self.of {
            Of::Retained { recipe, .. } => recipe.primitive_count(),
            Of::Word { scramble: Some((rec, _)), .. } => {
                (rec.meta.lattice_length().unwrap_or(0) + rec.meta.length) as usize
            }
            Of::Word { letters, .. } => letters.len(),
        }
    }

    pub(super) fn basis(&self) -> Basis {
        let (base, reads, menu) = match &self.of {
            Of::Retained { base, resolved, .. } => {
                (base.digest().to_owned(), resolved.as_ref().map_or_else(Vec::new, |draft| draft.reads.clone()), None)
            }
            Of::Word { twists, base, .. } => (base.clone(), Vec::new(), Some(pin(twists))),
        };
        Basis { deps: self.head.deps.clone(), policy: self.policy, base, reads, menu }
    }

    /// The preview. `go_on` is asked before every step, with the letter's number before a letter turns; `None` once it
    /// says no.
    pub(super) fn compute(self, go_on: &mut dyn FnMut(Option<usize>) -> bool) -> Option<Made> {
        let Work { mut head, entered, revision, protected, policy, of } = self;
        match of {
            Of::Retained { kernel, base, recipe, resolved, block } => {
                let mut letter = 0;
                let mut next = || {
                    letter += 1;
                    go_on(Some(letter - 1))
                };
                let derivation = match kernel.derive_while(policy, &base, &recipe, &protected, &mut next) {
                    Err(error) => return Some(Made::Failed(kernel_error(error))),
                    Ok(derivation) => derivation?,
                };
                let (end, effect, protection) = match derivation {
                    Derivation::Derived(d) => (Some(d.state), d.effect, d.protection),
                    Derivation::Refused(r) => (None, r.effect, r.protection),
                };
                head.literal = effect.expansion_sha256.clone();
                let maker;
                (head.origin, maker) = entered.origin(&head.literal, effect.primitive_count);
                let protected = protected.orbits().to_vec();
                let preview = Preview { head, resolved, base, end, recipe, effect, protection, protected, block };
                let result = digest(&preview.summary());
                Some(Made::Preview(Slot::Retained(Box::new(preview)), result, maker))
            }
            Of::Word { twists, base, start, letters, named, whole, hidden, scramble, head_value } => {
                let (word, rotations, precomputed) = match scramble {
                    Some((_rec, Some(staged))) => {
                        (staged.word.clone(), staged.rotations.clone(), Some(staged.end.clone()))
                    }
                    Some((rec, None)) => {
                        let progress = Default::default();
                        let drawn = draw_jumble(
                            &twists,
                            start.clone(),
                            base.clone(),
                            rec.meta.seed,
                            rec.meta.length,
                            MAX_STEP_RETRIES,
                            &progress,
                            &mut |_, _| go_on(None),
                        );
                        let staged = match drawn {
                            Err(error) => return Some(Made::Failed(error)),
                            Ok(None) => return None,
                            Ok(Some(staged)) => staged,
                        };
                        if staged.record.literal != rec.literal || staged.record.post != rec.post {
                            let err = Error::new(
                                code::STATE_HASH_MISMATCH,
                                "the recomputed scramble does not match its staged record",
                            );
                            return Some(Made::Failed(err));
                        }
                        (staged.word, staged.rotations, Some(staged.end))
                    }
                    None => match named {
                        Some((w, r)) => (w, r, None),
                        None => match resolved(&twists, &letters, &mut || go_on(None)) {
                            Err(error) => return Some(Made::Failed(error)),
                            Ok(Some((w, r))) => (w, r, None),
                            Ok(None) => return None,
                        },
                    },
                };
                head.literal = levels::word_digest(&word);
                let maker;
                (head.origin, maker) = entered.origin(&head.literal, word.len());
                let every = word.len().div_ceil(MARKS);
                let protected = protected.orbits().to_vec();
                let mut preview = WordPreview {
                    head,
                    letters,
                    word,
                    rotations,
                    whole,
                    hidden,
                    base,
                    post: String::new(),
                    revision,
                    protected,
                    policy,
                    support: Vec::new(),
                    conflicts: Vec::new(),
                    first_refused_prefix: None,
                    end: start.clone(),
                    start,
                    marks: Vec::new(),
                    every,
                    derived: None,
                };
                let fast =
                    precomputed.filter(|_| preview.policy == ProtectionMode::Net || preview.protected.is_empty());
                let judged = match fast {
                    Some(end) => {
                        preview.end = end;
                        Some(finish_word_endpoint(&twists, &mut preview, Vec::new()))
                    }
                    None => judge(&twists, &mut preview, go_on),
                };
                match judged? {
                    Err(error) => Some(Made::Failed(error)),
                    Ok(Some((error, reason))) => Some(Made::Refused(error, reason)),
                    Ok(None) => {
                        if let Some(head) = head_value.filter(|_| preview.conflicts.is_empty()) {
                            let locked = preview.protected.as_slice();
                            let mut turns = |at| go_on(Some(at));
                            let derived = derived_after(&twists, &head, policy, locked, &preview.word, &mut turns);
                            preview.derived = match derived {
                                Ok(None) => return None,
                                Ok(Some(value)) if value.digest == preview.post => Some(Box::new(value)),
                                Ok(Some(_)) => return Some(Made::Failed(engine("the word's two ends differ"))),
                                Err(error) => return Some(Made::Failed(error)),
                            };
                        }
                        let result = digest(&preview.summary());
                        Some(Made::Preview(Slot::Word(Box::new(preview)), result, maker))
                    }
                }
            }
        }
    }
}

/// Why a word has no preview: the error, and the reason as the window reads it.
type Blocked = (Error, Value);

/// Runs the word of `preview` from its start, letter by letter, as the engine's own derivation does, and judges it under
/// its policy. A word that protection refuses still has an end to show, as a retained one has (KN5.9); a word with a
/// blocked letter has none, only its reason. The commit derives and judges the word again by itself
/// ([`CommandLayer::pose_word`]). `None` once `go_on` says no.
fn judge(
    twists: &Twists,
    preview: &mut WordPreview,
    go_on: &mut dyn FnMut(Option<usize>) -> bool,
) -> Option<Result<Option<Blocked>, Error>> {
    let ctx = &*twists.context;
    let protect = jumble::protected_pieces(twists, &preview.protected);
    let strict = preview.policy == ProtectionMode::Strict;
    let mut refused = Vec::new();
    let mut turn = |preview: &mut WordPreview, at: usize| -> Result<Option<Blocked>, Error> {
        if !preview.hidden && at > 0 && at % preview.every == 0 {
            preview.marks.push(preview.end.clone());
        }
        let twist = &preview.word[at];
        let guard: &[u32] = if strict && preview.first_refused_prefix.is_none() { &protect } else { &[] };
        let mut outcome = preview.end.apply(ctx, twist, None, guard).map_err(engine)?;
        if let (TurnStatus::Protected, Some(report)) = (outcome.status, outcome.protection.take()) {
            (preview.first_refused_prefix, refused) = (Some(at as u64 + 1), report.pieces);
            outcome = preview.end.apply(ctx, twist, None, &[]).map_err(engine)?;
        }
        match outcome.status {
            TurnStatus::Admissible => Ok(None),
            TurnStatus::Blocked | TurnStatus::Invalid => {
                let crossing = preview.end.straddler_set(ctx, twist.grip, None).map_err(engine)?.pieces;
                Ok(Some(blocked(preview, at, outcome.status, &crossing)))
            }
            status => Err(engine(format!("letter {} answered {}", at + 1, status.as_str()))),
        }
    };
    for at in 0..preview.word.len() {
        if !go_on(Some(at)) {
            return None;
        }
        match turn(preview, at) {
            Ok(None) => {}
            answer => return Some(answer),
        }
    }
    Some(finish_word_endpoint(twists, preview, refused))
}

fn finish_word_endpoint(
    twists: &Twists,
    preview: &mut WordPreview,
    mut refused: Vec<u32>,
) -> Result<Option<Blocked>, Error> {
    let ctx = &*twists.context;
    let strict = preview.policy == ProtectionMode::Strict;
    let (start, end) = (&preview.start, &preview.end);
    let moves = |piece: &u32| start.pose_of(*piece as usize) != end.pose_of(*piece as usize);
    if !strict {
        let protect = jumble::protected_pieces(twists, &preview.protected);
        refused = protect.iter().copied().filter(moves).collect();
    }
    let support = by_orbit(ctx, (0..start.pose_ids().len() as u32).filter(moves))?;
    let conflicts = by_orbit(ctx, refused.into_iter())?;
    let post = end.digest(ctx);
    (preview.support, preview.conflicts, preview.post) = (support, conflicts, post);
    Ok(None)
}

/// The set and the order of the pinned menu.
pub(super) fn pin(twists: &Twists) -> (String, String) {
    (twists.menu.identity.clone(), twists.menu.order.clone())
}

impl<S: Store> CommandLayer<S> {
    /// The preview that a worker computes now: its number and how many letters its word has.
    pub fn computing(&self) -> Option<(u64, usize)> {
        self.jobs.iter().find_map(|job| match &job.kind {
            JobKind::Computing(held) => Some((job.id, held.letters)),
            _ => None,
        })
    }

    /// How many of its letters that worker has turned.
    pub(super) fn computed(&self) -> u64 {
        let held = self.jobs.iter().find_map(|job| match &job.kind {
            JobKind::Computing(held) => Some(held.turned()),
            _ => None,
        });
        held.unwrap_or(0)
    }

    /// Hands out the queued preview when its word has more than `longer_than` letters, for the host to run it on a
    /// worker and to report it with [`CommandLayer::finish_preview_job`]. A shorter one stays for
    /// [`CommandLayer::run_jobs`], and so does a repair, which has three letters at most: the host answers with it in the
    /// call that asks for it.
    pub fn take_preview_job(&mut self, longer_than: usize) -> Option<PreviewJob> {
        let long = |job: &Job| job.kind.letters().is_some_and(|letters| letters > longer_than);
        let at = self.jobs.iter().position(long)?;
        let job = self.jobs.remove(at)?;
        let key = (job.scope.clone(), job.command.clone());
        match self.hand_out(at, job, None) {
            Ok(work) => Some(work),
            Err(error) => {
                self.settle(&key, Status::Failed(error));
                self.reconcile_children();
                None
            }
        }
    }

    /// Gives out the computation of preview job `job`, which is on its lane at `at` from now on as one that is computed
    /// elsewhere. `run` is the job of the run that ended with its word.
    pub(super) fn hand_out(&mut self, at: usize, job: Job, run: Option<u64>) -> Result<PreviewJob, Error> {
        self.generation += 1;
        let Job { id, command, scope, lane, kind } = job;
        let work = self.preview_work(id, &command, kind)?;
        let (stopped, turned) = (Arc::new(AtomicBool::new(false)), Arc::new(AtomicU64::new(0)));
        let stop = Stop(Arc::clone(&stopped));
        let held = Held { stop, letters: work.letters(), turned: Arc::clone(&turned), basis: work.basis(), run };
        self.jobs.insert(at, Job { id, command, scope, lane, kind: JobKind::Computing(Box::new(held)) });
        Ok(PreviewJob { stopped, turned, work })
    }

    /// Takes in what a worker computed and settles the preview's receipt, which is the answer. The result of a job that
    /// ended meanwhile, or of another session's, changes nothing (`None`); one whose inputs are no longer the current
    /// ones is dropped, and its receipt says so (`cancelled(replaced_revision)`).
    pub fn finish_preview_job(&mut self, built: BuiltPreview) -> Option<Receipt> {
        let of = |job: &Job| matches!(&job.kind, JobKind::Computing(held) if Arc::ptr_eq(&held.stop.0, &built.stopped));
        let at = self.jobs.iter().position(of)?;
        let JobKind::Computing(held) = &self.jobs[at].kind else { unreachable!("the position names a computation") };
        let (current, run) = (self.basis_current(&held.basis), held.run);
        let key = (self.jobs[at].scope.clone(), self.jobs[at].command.clone());
        if current {
            let job = self.jobs.remove(at)?;
            // The solver may see a preview by now that no frame had shown when the run ended.
            let refused = run.and_then(|run| self.run_word_shows(run).err());
            let made = match (built.made, refused) {
                (Made::Preview(..), Some(error)) => Made::Failed(error),
                (made, _) => made,
            };
            self.land(job.id, &key, made);
        } else {
            self.end_computing(CancelReason::ReplacedRevision);
        }
        // A playback's user step may be the preview that just settled (EV4.20).
        self.reconcile_children();
        self.receipts.get(&key).map(|record| record.receipt.clone())
    }

    /// Builds queued preview `job` where it stands.
    pub(super) fn build_preview(&mut self, job: Job) -> Status {
        let Job { id, command, scope, kind, .. } = job;
        let made = match self.preview_work(id, &command, kind) {
            Ok(work) => work.compute(&mut |_| true).expect("nothing stops it"),
            Err(error) => Made::Failed(error),
        };
        self.land(id, &(scope, command), made)
    }

    /// Everything that the preview of queued job `kind` is computed from, as it stands now.
    pub(super) fn preview_work(&self, id: u64, command: &str, kind: JobKind) -> Result<Work, Error> {
        let head = |caller: Caller, draft: &str, source, prepared| PreviewHead {
            id,
            command: command.to_owned(),
            caller,
            prepared,
            deps: self.deps(draft),
            literal: String::new(),
            state: PreviewState::Ready,
            replaced: self.replacing(),
            source,
            origin: None,
            import: None,
        };
        let (head, entered, of) = match kind {
            JobKind::Preview { recipe, drafted, caller } => {
                // A run's preview is checked again when it builds: the run may have ended, or a recording's run may find
                // a preview pending that was not when its job was admitted.
                if let Caller::Runtime { run } = &caller {
                    self.run_may_preview(run)?;
                }
                let Drafted { digest, resolved, origin, import, whole, prepared, block } = drafted;
                let source = match &block {
                    Some(block) => self.block_source(block).map(|(label, _)| label),
                    None => self.source_of(resolved.as_ref()).or(whole),
                };
                let mut head = head(caller, &digest, source, prepared);
                head.import = import;
                let (kernel, base) = (Arc::clone(&self.kernel), self.current.clone());
                (head, origin, Of::Retained { kernel, base, recipe, resolved, block })
            }
            JobKind::Word(draft) => {
                self.jumble_mode("operation.preview")?;
                let (Some(twists), Some(jumbled)) = (&self.twists, &self.jumbled) else { unreachable!("Jumble is on") };
                let WordDraft { digest, letters, named, origin, source, prepared, whole, hidden, scramble } = *draft;
                let (base, start) = (jumbled.digest.clone(), jumbled.derived.state().clone());
                let head_value = hidden.then(|| Box::new(jumbled.clone()));
                let twists = twists.clone();
                let of = Of::Word { twists, base, start, letters, named, whole, hidden, scramble, head_value };
                (head(Caller::Shell, &digest, source, prepared), origin, of)
            }
            _ => unreachable!("only a queued preview is computed"),
        };
        let (revision, protected) = (self.revision.to_json(), self.protected.clone());
        Ok(Work { head, entered, revision, protected, policy: self.policy, of })
    }

    /// Whether everything that a computation was made from is still so.
    pub(super) fn basis_current(&self, basis: &Basis) -> bool {
        basis.deps == self.deps(&basis.deps.draft)
            && basis.policy == self.policy
            && basis.base == self.state_digest()
            && self.unwritten(&basis.reads)
            && basis.menu.as_ref().is_none_or(|menu| self.twists.as_ref().is_some_and(|twists| pin(twists) == *menu))
    }

    /// Puts what the computation of preview `id` gave into the slot, and settles its receipt. The mark of the preview
    /// that it replaces and the revision are the ones of now.
    fn land(&mut self, id: u64, key: &Key, made: Made) -> Status {
        let status = match made {
            Made::Failed(error) => Status::Failed(error),
            Made::Refused(error, mut reason) => {
                if let Value::Object(fields) = &mut reason {
                    fields.insert("revision".to_owned(), self.revision.to_json());
                }
                self.ends.refused = Some((id, reason));
                Status::Failed(error)
            }
            Made::Preview(mut slot, mut result, maker) => {
                let named = maker.is_some();
                if let Some(maker) = maker {
                    self.name_maker(&mut slot, &maker);
                }
                let summary = match (&mut slot, self.replacing()) {
                    (Slot::Retained(preview), replaced) if named || preview.replaced != replaced => {
                        preview.replaced = replaced;
                        Some(preview.summary())
                    }
                    (Slot::Word(preview), replaced) => {
                        let revision = self.revision.to_json();
                        let same = preview.replaced == replaced && preview.revision == revision;
                        (preview.head.replaced, preview.revision) = (replaced, revision);
                        (named || !same).then(|| preview.summary())
                    }
                    _ => None,
                };
                if let Some(summary) = summary {
                    result = digest(&summary);
                }
                self.hold(slot);
                let (revision, result) = (self.revision.clone(), ResultRef { job: Some(id), digest: result });
                Status::Completed(Completion { kind: CompletionKind::PreviewReady, revision, result: Some(result) })
            }
        };
        self.settle(key, status.clone());
        self.generation += 1;
        status
    }

    /// Ends the preview that a worker computes, if there is one: a newer one took its place, or its inputs changed.
    pub(super) fn end_computing(&mut self, reason: CancelReason) {
        let Some(at) = self.jobs.iter().position(|job| matches!(job.kind, JobKind::Computing(_))) else { return };
        let job = self.jobs.remove(at).expect("the position is in range");
        let state = match reason {
            CancelReason::Superseded(_) => PreviewState::Replaced,
            CancelReason::ByUser => PreviewState::Cancelled,
            _ => PreviewState::Discarded,
        };
        self.note_end(&job, state);
        self.settle(&(job.scope, job.command), Status::Cancelled(reason));
        self.generation += 1;
    }

    /// Notes that preview job `job` ended as `state` before it gave a preview. The window read of it only once a worker
    /// computed it, so only then does it read of its end.
    pub(super) fn note_end(&mut self, job: &Job, state: PreviewState) {
        self.history.insert(job.id, state);
        if matches!(job.kind, JobKind::Computing(_)) && state != PreviewState::Replaced {
            self.ends.last = Some(preview::ended_as(job.id, state));
        }
    }

    /// Ends the computations whose inputs a change replaced, so that no worker goes on for a result that nobody takes.
    pub(super) fn end_outdated(&mut self) {
        if self.jobs.iter().any(|job| matches!(&job.kind, JobKind::Listing(list) if !self.list_current(list))) {
            self.end_list(CancelReason::ReplacedRevision);
        }
        if self.jobs.iter().any(|job| matches!(&job.kind, JobKind::Check(check) if !self.basis_current(&check.basis))) {
            self.end_check(CancelReason::ReplacedRevision);
        }
        let outdated = |job: &Job| matches!(&job.kind, JobKind::Computing(held) if !self.basis_current(&held.basis));
        if self.jobs.iter().any(outdated) {
            self.end_computing(CancelReason::ReplacedRevision);
        }
        if self.jobs.iter().any(|job| matches!(&job.kind, JobKind::Scrambling(s) if !self.scramble_current(s))) {
            self.end_scrambling(CancelReason::ReplacedRevision);
        }
    }

    /// Refuses a commit while a worker computes a preview: the solver has asked for another word than the one on the
    /// screen, and has not seen it yet.
    pub fn none_computing(&self) -> Result<(), Error> {
        match self.computing() {
            Some((_, letters)) => {
                let detail = format!("the preview of {letters} letters is still being computed");
                Err(Error::new(code::NO_FRESH_PREVIEW, detail))
            }
            None => Ok(()),
        }
    }
}
