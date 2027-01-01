//! `operation.check` (T-24; ADR-D03.32; K2, gap package 15; draft): what a preview of the draft, or of a record that holds a
//! word, would say at the present state, without a preview.
//!
//! - It is the preview's own calculation ([`Work::compute`]), done apart from the layer, and its answer is read from the
//!   preview that this gives, which nobody keeps. So the two never disagree, and no check touches a preview or is committed.
//! - Only the solver asks for one. It holds the exclusive lane against runs alone.
//! - Its answer stands while everything that it was made from is the same. Revisions only count up, so no undo and no
//!   reopening brings an old one back.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use super::computing::{Basis, Made as Built, Stop, Work};
use super::preview::Slot;
use super::*;

pub const CHECK_ROW: &str = "operation.check";

/// The parts of the answer that are in it only when `fields` names them; `net` is every key that begins with `net_`.
const FIELDS: [&str; 6] = ["first_refused_prefix", "net", "support", "gains", "losses", "end"];

/// The layer's half of a check.
pub(super) struct Check {
    stop: Stop,
    pub(super) basis: Basis,
    /// How many letters the word has, and how many were checked at the end of the last whole piece.
    pub(super) letters: usize,
    pub(super) turned: Arc<AtomicU64>,
    /// The computation, until somebody takes it.
    pub(super) job: Option<CheckJob>,
}

/// The computation of one check: it reads nothing but itself.
pub struct CheckJob {
    stopped: Arc<AtomicBool>,
    turned: Arc<AtomicU64>,
    kernel: Arc<Kernel>,
    work: Work,
    fields: Vec<String>,
    chunk: usize,
}

/// What a computation gave, for [`CommandLayer::finish_check_job`].
pub struct BuiltCheck {
    stopped: Arc<AtomicBool>,
    /// The digest of the answer, and the answer.
    made: Result<(String, Value), Error>,
}

impl CheckJob {
    /// The answer for a computation that never came back: the check fails with `KN5:resource_limit.engine_lost`.
    pub fn lost(&self, detail: &str) -> BuiltCheck {
        BuiltCheck { stopped: Arc::clone(&self.stopped), made: Err(Error::new(code::ENGINE_LOST, detail)) }
    }

    /// Computes the check. `step` gets the number of every letter before it turns, where one that was let go of stops.
    pub fn run(self, step: &mut dyn FnMut(usize)) -> BuiltCheck {
        let given_up = self.lost("the check was given up");
        let CheckJob { stopped, turned, kernel, work, fields, chunk } = self;
        let mut letters = 0;
        let mut go_on = |letter: Option<usize>| {
            if let Some(letter) = letter {
                if letter % chunk == 0 {
                    turned.store(letter as u64, Ordering::Relaxed);
                }
                step(letter);
                letters = letter + 1;
            }
            !stopped.load(Ordering::Relaxed)
        };
        let made = match work.compute(&mut go_on) {
            None => return given_up,
            Some(Built::Preview(Slot::Retained(preview), ..)) => answer(&kernel, &preview, letters, &fields),
            Some(Built::Failed(error) | Built::Refused(error, _)) => Err(error),
            Some(Built::Preview(Slot::Word(_), ..)) => unreachable!("a check reads a retained word"),
        };
        BuiltCheck { made, ..given_up }
    }
}

/// What `preview` says, with the parts that `asked` names, the count of the letters that were checked and OV-5's label (`null`
/// for a word that no program had a part in).
fn answer(kernel: &Kernel, preview: &Preview, letters: usize, asked: &[String]) -> Result<(String, Value), Error> {
    let mut answer =
        analysis(kernel, &preview.base, preview.end.as_ref(), &preview.effect, &preview.protection, &preview.judged)?;
    if let Value::Object(fields) = &mut answer {
        fields.retain(|key, _| {
            let part = if key.starts_with("net_") { "net" } else { key };
            !FIELDS.contains(&part) || asked.iter().any(|name| name == part)
        });
        fields.insert("letters".to_owned(), Value::Int(letters as i64));
        fields.insert("source".to_owned(), preview.source.clone().unwrap_or(Value::Null));
    }
    Ok((digest(&answer), answer))
}

/// The names in `fields`.
fn asked(fields: Option<&Value>) -> Result<Vec<String>, Error> {
    let list = fields.and_then(Value::as_array).map(|list| list.iter().map(|name| name.as_str().map(str::to_owned)));
    let names: Vec<String> = list.and_then(Iterator::collect::<Option<_>>).unwrap_or_else(|| vec!["fields".to_owned()]);
    let wrong = |(at, name): &(usize, &String)| names[..*at].contains(name) || !FIELDS.contains(&name.as_str());
    if let Some((_, name)) = names.iter().enumerate().find(wrong) {
        let detail = format!("`fields` lists names of {FIELDS:?}, each at most once, and not `{name}`");
        return Err(Error::new(code::ARGUMENT_FORM, detail));
    }
    Ok(names)
}

impl<S: Store> CommandLayer<S> {
    /// The answer of check `job` while it is the newest one and speaks of the present: the draft, the records that it
    /// read, the head, the locks and the policy are the ones that it was made from.
    pub fn checked(&self, job: u64) -> Option<&Value> {
        let (_, answer, _) = self.checked.as_ref().filter(|(id, _, basis)| *id == job && self.basis_current(basis))?;
        Some(answer)
    }

    /// Whether a check can be asked for: with Jumble off, and beside no other job of the lane that waits.
    pub(super) fn check_gate(&self) -> Result<(), Error> {
        match self.jumbled {
            Some(_) => Err(Error::new(code::ROW_NOT_BUILT, "a check with Jumble on is not built")),
            None => self.exclusive_free(),
        }
    }

    /// Admits the solver's check of `{"record": name}`, the draft or a record that holds a word, resolved as
    /// `operation.preview` resolves it, and queues it. A refusal queues nothing.
    pub(super) fn admit_check(&mut self, invocation: &Invocation) -> Result<(Option<u64>, Status), Error> {
        self.check_gate()?;
        let args = invocation.args.as_object().expect("the dispatch checked that the arguments are an object");
        if let Some(name) = ["unit", "cap"].into_iter().find(|name| args.contains_key(*name)) {
            return refused(code::ROW_NOT_BUILT, format!("a check with `{name}` is not built, only of a word"));
        }
        let draft = args.get("draft").expect("the dispatch checked that the row's arguments are named");
        let only = draft.as_object().filter(|draft| draft.len() == 1).and_then(|draft| draft.get("record"));
        let Some(name) = only.and_then(Value::as_str) else {
            let detail = "a check reads the draft or one record, `{\"record\": name}`; a preview judges another word";
            return refused(code::ROW_NOT_BUILT, detail);
        };
        let (fields, chunk) = (asked(args.get("fields"))?, repair::chunk(args)?);
        self.snapshot_is_now(CHECK_ROW, args)?;
        let (recipe, drafted) = self.record_draft(&Caller::Shell, draft, name)?;
        let (id, command) = (self.next_job(), invocation.command.clone());
        let work = self.preview_work(id, &command, JobKind::Preview { recipe, drafted, caller: Caller::Shell })?;
        self.end_check(CancelReason::Superseded(command.clone()));
        let (basis, letters, stopped, turned) = (work.basis(), work.letters(), Arc::default(), Arc::default());
        let stop = Stop(Arc::clone(&stopped));
        let kernel = Arc::clone(&self.kernel);
        let job = Some(CheckJob { stopped, turned: Arc::clone(&turned), kernel, work, fields, chunk });
        let kind = JobKind::Check(Box::new(Check { stop, basis, letters, turned, job }));
        self.jobs.push_back(Job { id, command, scope: Caller::Shell.scope(), lane: Lane::Exclusive, kind });
        self.generation += 1;
        Ok((Some(id), Status::Running(id)))
    }

    /// Hands out the check that waits, for the host to run it on a worker and to report it with
    /// [`CommandLayer::finish_check_job`].
    pub fn take_check_job(&mut self) -> Option<CheckJob> {
        let job = self.jobs.iter_mut().find_map(|job| match &mut job.kind {
            JobKind::Check(check) => check.job.take(),
            _ => None,
        })?;
        self.generation += 1;
        Some(job)
    }

    /// Takes in what a worker computed and settles the check's receipt, which is the answer. The result of a check that
    /// ended meanwhile, or whose basis is no longer the present one, changes nothing (`None`).
    pub fn finish_check_job(&mut self, built: BuiltCheck) -> Option<Receipt> {
        self.end_outdated();
        let of = |job: &Job| matches!(&job.kind, JobKind::Check(check) if Arc::ptr_eq(&check.stop.0, &built.stopped));
        let Job { id, command, scope, kind, .. } = self.jobs.iter().position(of).and_then(|at| self.jobs.remove(at))?;
        let JobKind::Check(check) = kind else { unreachable!("the position names a check") };
        let status = match built.made {
            Ok((digest, answer)) => {
                self.checked = Some((id, answer, check.basis));
                let (revision, result) = (self.revision.clone(), ResultRef { job: Some(id), digest });
                Status::Completed(Completion { kind: CompletionKind::Query, revision, result: Some(result) })
            }
            Err(error) => Status::Failed(error),
        };
        let key = (scope, command);
        self.settle(&key, status);
        self.generation += 1;
        self.receipts.get(&key).map(|record| record.receipt.clone())
    }

    /// Ends the check that waits or runs, if there is one.
    pub(super) fn end_check(&mut self, reason: CancelReason) {
        let Some(at) = self.jobs.iter().position(|job| matches!(job.kind, JobKind::Check(_))) else { return };
        let job = self.jobs.remove(at).expect("the position is in range");
        self.settle_job(&job, Status::Cancelled(reason));
        self.generation += 1;
    }
}
