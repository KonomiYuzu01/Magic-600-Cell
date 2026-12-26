//! Filter previews: who asks for one, what it is captured from, and who may finish it (KN0.9; K2 P5).
//!
//! - The editor's newest preparation is the one that counts. [`EditorStamp`] names it, and a candidate, the draft
//!   staged from it, their previews and their applies all carry it. A newer stamp retires them; a count of the standing
//!   `structure.layer` predicate has no stamp and goes on. A preset, a load and a staged layer predicate take their
//!   stamp when they are asked for, and it comes into force when the draft is written.
//! - A job's request is captured whole when the job is admitted. Its report must carry that request's identity, so a
//!   late, repeated or foreign report changes nothing.
//! - What a count was captured from is compared again when it finishes, when `filter.apply` is admitted and when it is
//!   published, by one function (`filter_request_stands`).
//! - The layer keeps one completed preview for each definition and basis, and at most [`MAX_KEPT_PREVIEWS`] in all. A
//!   running `filter.apply` holds the one it was admitted with.

use std::sync::Arc;

use c600_kernel::json::{self, Value};
use c600_kernel::ORBITS;
use c600_names::FilterRefusal;

use super::filter_check::{CheckedDefinition, ReadRules, Unchecked, NEEDS_NAMES};
use super::filter_eval::{
    check_entry, composed_rules, evaluate_request, ActiveInput, Answer, EditorStamp, FilterInputs, FilterPreview,
    FilterPreviewRequest, FilterReport, Publish, RequestData, RequestId, RequestOrigin,
};
use super::filters::{fresh_opening, Applied};
use super::{CommandLayer, JobOutput, PreviewState, ProgramJob};
use crate::filter::{
    check_rule_lengths, valid_style_id, DraftFilter, FilterAtomDeps, FilterBinding, FilterComposition, FilterKind,
    FilterPreviewBasis, FilterPreviewDeps, FilterRef, FilterRule, OpenPreviewBasis, ResolvedFilter,
    FILTER_APPLY_RECORD, FILTER_DRAFT_RECORD, MAX_FILTER_BINDINGS, MAX_FILTER_RULES,
};
use crate::receipt::{code, digest, Completion, CompletionKind, Error, Receipt, ResultRef, Revision, Status};
use crate::store::{Store, Transaction};
use crate::workspace::RecordRead;

/// How many completed previews the layer keeps. Each holds a whole definition, a frozen one's IDs included.
pub(super) const MAX_KEPT_PREVIEWS: usize = 8;

/// Why a job that an older preparation asked for ends.
pub(super) const SUPERSEDED: &str = "superseded by a newer filter preparation";

/// The filter that the editor prepared last. Its rules are canonical text; the sets they name are resolved when it is
/// staged or counted.
#[derive(Clone, Debug)]
pub(super) struct FilterCandidate {
    pub job: u64,
    pub digest: String,
    pub target: FilterKind,
    pub composition: FilterComposition,
    pub rules: Vec<FilterRule>,
    pub stamp: EditorStamp,
}

/// What a `FilterRef` names: a checked definition, how it is staged, who staged it, and the records it stands in.
pub(super) struct StagedSource {
    pub resolved: ResolvedFilter,
    pub definition: CheckedDefinition,
    pub composition: FilterComposition,
    pub target: FilterKind,
    pub origin: RequestOrigin,
}

impl StagedSource {
    pub(super) fn draft(&self) -> DraftFilter {
        let definition = self.definition.definition().clone();
        DraftFilter { definition, composition: self.composition, target: self.target }
    }
}

/// A captured request whose report the layer waits for.
#[derive(Clone, Debug)]
pub(super) struct PendingFilterPreview {
    pub request: FilterPreviewRequest,
    resolved: ResolvedFilter,
}

impl PendingFilterPreview {
    /// The `FilterRef` it was asked for.
    pub(super) fn source(&self) -> &Value {
        &self.resolved.source
    }
}

/// Everything a preview's request holds but its job.
pub(super) struct PreparedPreview {
    resolved: ResolvedFilter,
    origin: RequestOrigin,
    basis: FilterPreviewBasis,
    revision: Revision,
    staged: DraftFilter,
    publish: Publish,
    active: ActiveInput,
    inputs: FilterInputs,
}

impl PreparedPreview {
    /// The request of `filter.preview` job `job` in the opening `opening`.
    pub(super) fn captured(self, opening: &str, job: u64) -> PendingFilterPreview {
        let PreparedPreview { resolved, origin, basis, revision, staged, publish, active, inputs } = self;
        let id = RequestId {
            opening: opening.to_owned(),
            epoch: basis.epoch,
            job,
            origin,
            definition: staged.digest(),
            basis: basis.digest(),
        };
        let data = RequestData { id, basis, revision, staged, publish, active, inputs };
        PendingFilterPreview { request: FilterPreviewRequest(Arc::new(data)), resolved }
    }
}

/// The error of an expression that the editor or a preset cannot use.
fn filter_refusal_error(refusal: FilterRefusal) -> Error {
    let code = match &refusal {
        FilterRefusal::Name(c600_names::Refusal::OtherModel | c600_names::Refusal::OtherEdition(_)) => {
            c600_kernel::codes::IDENTITY_MISMATCH
        }
        FilterRefusal::Name(_) => code::NAMED_OBJECT_INVALID,
        _ => code::ARGUMENT_FORM,
    };
    Error::new(code, refusal.to_string())
}

impl<S: Store> CommandLayer<S> {
    /// Host-owned internal preparation method (A2 rule 6): parses and binds `text` into an immutable session-local
    /// candidate and returns a noncolliding `FilterRef`. Retires older candidates, their previews and their jobs
    /// (P5-05). No command, script capability, durable write or mechanical effect.
    pub fn prepare_filter(
        &mut self,
        text: &str,
        working: Option<usize>,
        kind: FilterKind,
        composition: FilterComposition,
        generation: u64,
    ) -> Result<FilterRef, Error> {
        let rules = [FilterRule::work(text)];
        self.prepare_filter_rules(&rules, working, kind, composition, generation)
    }

    /// Multi-rule variant of [`CommandLayer::prepare_filter`] supporting ordered work/reference rules and styles.
    pub fn prepare_filter_rules(
        &mut self,
        rules: &[FilterRule],
        working: Option<usize>,
        kind: FilterKind,
        composition: FilterComposition,
        generation: u64,
    ) -> Result<FilterRef, Error> {
        let form = |detail: String| Error::new(code::ARGUMENT_FORM, detail);
        if rules.is_empty() || rules.len() > MAX_FILTER_RULES {
            return Err(form(format!("a filter has 1 to {MAX_FILTER_RULES} rules")));
        }
        if generation < self.filter_state.generation {
            let detail = format!(
                "filter candidate generation {generation} is older than current generation {}",
                self.filter_state.generation
            );
            return Err(Error::new(code::STALE_FILTER_PREVIEW, detail));
        }
        if let Some(orbit) = working.filter(|&orbit| orbit >= ORBITS) {
            return Err(Error::new(code::NAMED_OBJECT_INVALID, format!("working orbit {orbit} is out of range")));
        }
        if rules.iter().filter_map(|rule| rule.style.as_deref()).any(|style| !valid_style_id(style)) {
            return Err(form("a filter rule's style is not an identifier".to_owned()));
        }
        let names = self.filter_names()?.ok_or_else(|| Error::new(code::ROW_NOT_BUILT, NEEDS_NAMES))?;
        let ReadRules { rules, objects, .. } = ReadRules::of(rules, names, working).map_err(filter_refusal_error)?;
        check_rule_lengths(rules.iter().map(|rule| rule.text.as_str())).map_err(|detail| form(detail.to_owned()))?;
        if objects.len() > MAX_FILTER_BINDINGS {
            return Err(form(format!("a filter names over {MAX_FILTER_BINDINGS} objects")));
        }

        let job = self.next_opening_job()?;
        let digest = digest(&json::object([
            ("bindings", Value::Array(objects.iter().map(FilterBinding::to_json).collect())),
            ("composition", Value::String(composition.as_str().to_owned())),
            ("epoch", Value::Int(self.revision.epoch as i64)),
            ("generation", Value::Int(generation as i64)),
            ("kind", Value::String(kind.as_str().to_owned())),
            ("model", Value::String(self.revision.identity.clone())),
            ("opening", Value::String(self.filter_state.opening.clone())),
            ("rules", Value::Array(rules.iter().map(FilterRule::to_json).collect())),
            ("session", Value::String(self.revision.session.clone())),
        ]));
        self.filter_state.generation = generation;
        let stamp = self.new_stamp(Some(job));
        let reference = FilterRef { job, digest: digest.clone() };
        self.filter_state.candidate = Some(FilterCandidate { job, digest, target: kind, composition, rules, stamp });
        self.generation += 1;
        Ok(reference)
    }

    /// The next editor stamp, for a preparation that is asked for now. It retires nothing until it is in force.
    pub(super) fn next_stamp(&mut self, candidate: Option<u64>) -> EditorStamp {
        self.filter_state.stamps += 1;
        EditorStamp { serial: self.filter_state.stamps, generation: self.filter_state.generation, candidate }
    }

    /// Puts `stamp` in force and retires what others asked for.
    fn put_in_force(&mut self, stamp: EditorStamp) -> EditorStamp {
        self.filter_state.current = Some(stamp.clone());
        self.retire_older_editor_work();
        stamp
    }

    /// Makes the editor's newest stamp and puts it in force at once.
    fn new_stamp(&mut self, candidate: Option<u64>) -> EditorStamp {
        let stamp = self.next_stamp(candidate);
        self.put_in_force(stamp)
    }

    /// Ends what carries another editor stamp than the current one (P5-05): the candidate, the kept previews, and the
    /// queued and running preview jobs. An apply of such a preview finds it stale when it is published.
    fn retire_older_editor_work(&mut self) {
        let state = &mut self.filter_state;
        let current = state.current.as_ref();
        let older = |id: &RequestId| matches!(id.origin(), RequestOrigin::Editor(stamp) if Some(stamp) != current);
        if state.candidate.as_ref().is_some_and(|candidate| Some(&candidate.stamp) != current) {
            state.candidate = None;
        }
        self.filters.retain(|_, kept| !older(kept.request_id()));
        let jobs = state.previews.iter().filter(|(_, pending)| older(pending.request.id())).map(|(&job, _)| job);
        for job in jobs.collect::<Vec<u64>>() {
            self.filter_state.previews.remove(&job);
            let stale = Status::Failed(Error::new(code::STALE_FILTER_PREVIEW, SUPERSEDED));
            if let Some(at) = self.jobs.iter().position(|queued| queued.id == job) {
                let queued = self.jobs.remove(at).expect("the listed job");
                self.settle(&(queued.scope, queued.command), stale);
            } else if let Some(program) = self.running.remove(&job) {
                self.settle(&(program.caller.scope(), program.command), stale);
            }
        }
    }

    /// Step 10 for the staged draft. A draft that a running row staged has the stamp its job carries, which comes into
    /// force now; a draft that an undo, a redo or a replay gives back always gets a new one, and none of its old
    /// previews comes back. Without a draft the candidate's stamp is the newest that stands.
    pub(super) fn adopt_filter_draft(&mut self, transaction: &Transaction) {
        let pending = transaction.job.and_then(|job| self.filter_state.writes.remove(&job));
        let mut writes = transaction.record.iter().chain(&transaction.records);
        let Some(write) = writes.find(|write| write.name == FILTER_DRAFT_RECORD) else { return };
        if write.value.is_none() {
            self.filter_state.draft = None;
            self.filter_state.current = self.filter_state.candidate.as_ref().map(|candidate| candidate.stamp.clone());
            self.retire_older_editor_work();
            return;
        }
        let stamp = match pending.and_then(|pending| pending.stamp) {
            Some(asked) => self.put_in_force(asked),
            None => self.new_stamp(None),
        };
        self.filter_state.draft = Some(stamp);
    }

    /// Retires all transient filter work: the candidate, waiting requests and writes, the approval and the kept
    /// previews (called on restart and session switch). The opening's nonce changes, so no report or reference from
    /// before can match (P5-04), and a draft that stands gets a stamp of the new opening.
    pub fn retire_filter_transients(&mut self) {
        self.filter_state.opening = fresh_opening();
        self.filter_state.candidate = None;
        self.filter_state.generation = 0;
        self.filter_state.previews.clear();
        self.filter_state.writes.clear();
        self.filter_state.applies.clear();
        self.filter_state.approval = None;
        self.filters.clear();
        self.filter_state.current = None;
        self.filter_state.draft = self.record(FILTER_DRAFT_RECORD).is_some().then(|| self.new_stamp(None));
    }

    /// Captures all that a preview of `predicate` reads, before any worker or evaluator runs (A3 rules 9 to 11): the
    /// checked staged definition, the applied filter, the definition that applying would publish, every named set, and
    /// the values of the dynamic atoms. An applied filter that cannot be used now leaves only what replaces it, and
    /// its comparison counts unknown (P5-09).
    pub(super) fn prepare_preview(&self, predicate: &Value) -> Result<PreparedPreview, Error> {
        let invalid = |detail: &str| Error::new(code::NAMED_OBJECT_INVALID, detail);
        let mut workspace = self.filter_workspace()?;
        let source = self.resolve_filter_source(predicate, &mut workspace)?;
        let applied = self.applied(&mut workspace);
        let staged = source.draft();
        let mut deps = source.definition.deps().clone();
        let mut names = source.definition.names().clone();
        if deps.working_orbit && self.working_orbit().is_none() {
            return Err(invalid("the filter uses `active` or `buffer` and no working orbit is set"));
        }
        let active = match applied {
            Applied::None => ActiveInput::None,
            Applied::Unavailable(_) => ActiveInput::Unavailable,
            Applied::Checked(applied) => {
                deps.merge(applied.deps());
                if applied.deps().working_orbit && self.working_orbit().is_none() {
                    ActiveInput::Unavailable
                } else {
                    names.extend(applied.names().iter().cloned());
                    ActiveInput::Filter(applied.into_definition())
                }
            }
        };
        let replaces = staged.composition == FilterComposition::Replace;
        if !replaces && matches!(active, ActiveInput::Unavailable) {
            return Err(invalid("a filter composes only with an applied filter that can be used now"));
        }
        let publish = match (staged.target, staged.definition.kind) {
            (FilterKind::Query, _) if replaces => Publish::Live(staged.definition.clone()),
            (FilterKind::Query, _) => {
                let rules = match &active {
                    ActiveInput::Filter(applied) if applied.kind != FilterKind::Query => {
                        return Err(invalid("a live filter over a frozen applied filter can only replace it"));
                    }
                    ActiveInput::Filter(applied) => Some(&applied.rules[..]),
                    _ => None,
                };
                let rules = composed_rules(rules, &staged.definition.rules, staged.composition);
                Publish::Live(workspace.build(rules).map_err(Unchecked::into_error)?.into_definition())
            }
            (_, FilterKind::Query) => Publish::Capture,
            _ => Publish::Kept,
        };

        // The staged definition's reads, then those that only the applied one needed.
        let mut reads = workspace.reads().clone();
        reads.extend(source.resolved.reads.iter().map(|read| (read.record.clone(), read.clone())));
        let basis = self.filter_basis(deps, self.filter_read(FILTER_APPLY_RECORD)?, reads.into_values().collect());
        let inputs = self.filter_inputs(basis.deps.preview, Arc::new(workspace.inputs(&names)))?;
        Ok(PreparedPreview {
            resolved: source.resolved,
            origin: source.origin,
            basis,
            revision: self.revision.clone(),
            staged,
            publish,
            active,
            inputs,
        })
    }

    /// What a filter that reads `deps` is evaluated from now: the applied filter as `active` read it, the records it was
    /// made from, and the present value of everything else that it reads.
    pub(super) fn filter_basis(
        &self,
        deps: FilterAtomDeps,
        active: RecordRead,
        reads: Vec<RecordRead>,
    ) -> FilterPreviewBasis {
        let state = &self.filter_state;
        let shows_buffers = state.display_policy.show_reference_buffers;
        let orbit = (deps.working_orbit || shows_buffers).then(|| (state.working_orbit_gen, self.working_orbit()));
        FilterPreviewBasis {
            session: self.revision.session.clone(),
            epoch: self.revision.epoch,
            model: self.revision.identity.clone(),
            mode: self.revision.mode,
            state: self.revision.state,
            state_digest: self.state_digest().to_owned(),
            active_filter: Some(active),
            reads,
            working_orbit: orbit,
            selected_piece: deps.selected.then_some((state.selected_piece_gen, state.selected_piece)),
            protection: deps.protected.then(|| (self.revision.protection, self.protected_orbits_digest())),
            open_preview: deps.preview.then(|| self.open_preview_basis()),
            display_policy: state.display_policy,
            deps,
        }
    }

    /// The open operation preview as a filter reads it (A3 rule 10, P5-07): a fresh one that is ready or presented,
    /// or a queued replacement, which has no support yet.
    fn open_preview_basis(&self) -> OpenPreviewBasis {
        if let Some(building) = self.jobs.iter().find(|job| job.previews()) {
            return OpenPreviewBasis::Building { job: building.id };
        }
        self.open_operation().map_or(OpenPreviewBasis::None, |p| OpenPreviewBasis::Open {
            id: p.id,
            base_digest: p.base.digest().to_owned(),
            effect_digest: p.effect.net_sha256.clone(),
        })
    }

    /// The positions that the open operation preview moves; none while its replacement waits.
    pub fn open_preview_positions(&self) -> Result<Vec<usize>, Error> {
        let open = self.open_operation().filter(|_| !self.jobs.iter().any(super::Job::previews));
        let Some(open) = open else { return Ok(Vec::new()) };
        let homes = self.home_slots()?;
        let mut positions: Vec<usize> =
            open.effect.source().iter().map(|&slot| homes.position_of(slot as usize)).collect();
        positions.sort_unstable();
        positions.dedup();
        Ok(positions)
    }

    /// A menu word's preview is none of these: it is open with Jumble on, where no filter is evaluated.
    fn open_operation(&self) -> Option<&super::Preview> {
        let ready = |p: &&super::Preview| matches!(p.state, PreviewState::Ready | PreviewState::Presented);
        self.preview().filter(ready).filter(|p| p.deps == self.deps(&self.draft_now(p)))
    }

    fn protected_orbits_digest(&self) -> String {
        digest(&Value::Array(self.protected.orbits().iter().map(|&orbit| Value::Int(orbit as i64)).collect()))
    }

    /// Whether a record is as it was read. Every write raises a record's version, one that removes the value too, and
    /// none lowers it, so the version alone says it and no payload is read again.
    pub(super) fn read_stands(&self, read: &RecordRead) -> bool {
        self.records.get(&read.record).map_or(0, |entry| entry.version) == read.version
    }

    /// Whether every record that `basis` was made from is as it was read, the applied filter among them, in this opening
    /// of this session.
    pub(super) fn reads_stand(&self, basis: &FilterPreviewBasis) -> bool {
        (basis.session.as_str(), basis.epoch) == (self.revision.session.as_str(), self.revision.epoch)
            && basis.model == self.revision.identity
            && basis.active_filter.iter().chain(&basis.reads).all(|read| self.read_stands(read))
    }

    /// KN0.9's freshness with A3 rule 12, for a request that finishes, a preview that is applied, and the apply that is
    /// published: its editor stamp is the newest, and all it was captured from is unchanged.
    pub(super) fn filter_request_stands(&self, origin: &RequestOrigin, basis: &FilterPreviewBasis) -> bool {
        let state = &self.filter_state;
        let newest = match origin {
            RequestOrigin::Editor(stamp) => state.current.as_ref() == Some(stamp),
            RequestOrigin::IndependentLayer => true,
        };
        newest
            && self.reads_stand(basis)
            && basis.mode == self.revision.mode
            && (basis.state, basis.state_digest.as_str()) == (self.revision.state, self.state_digest())
            && basis.display_policy == state.display_policy
            && basis.working_orbit.is_none_or(|held| held == (state.working_orbit_gen, self.working_orbit()))
            && basis.selected_piece.is_none_or(|held| held == (state.selected_piece_gen, state.selected_piece))
            && basis.protection.as_ref().is_none_or(|(revision, orbits)| {
                *revision == self.revision.protection && *orbits == self.protected_orbits_digest()
            })
            && basis.open_preview.as_ref().is_none_or(|open| *open == self.open_preview_basis())
    }

    /// KN0.9's `filter_fresh(f)`: `f`'s dependencies are the current ones ([`CommandLayer::filter_deps`]), every
    /// record it was made from is as it was read, the values it was counted with are unchanged, and no newer
    /// preparation in the filter editor supersedes it.
    pub fn filter_fresh(&self, f: &FilterPreview) -> bool {
        self.filter_request_stands(f.request_id().origin(), &f.basis)
    }

    /// The immutable [`FilterPreviewRequest`] captured at admission for `filter.preview` job `job`, for the host's
    /// evaluator/worker to read without borrowing the layer. Its [`FilterPreviewRequest::handle`] names it in the
    /// report.
    pub fn filter_preview_request(&self, job: u64) -> Option<&FilterPreviewRequest> {
        self.filter_state.previews.get(&job).map(|pending| &pending.request)
    }

    /// Reports the end of a filter preview's work. A report that does not answer a captured, running request of this
    /// opening changes nothing and gives `None`: one for another opening, epoch, definition or basis, one for a job
    /// that is still queued, and a repeated one, an error like a result. Otherwise the job ends: with the reported
    /// error, with `KN5:stale.filter_preview` when something the count was captured from has changed, with the fault
    /// of a pinned entry's output, or completed with a preview that the layer keeps.
    pub fn finish_filter_preview(&mut self, report: FilterReport) -> Option<Receipt> {
        let FilterReport { id, answer } = report;
        let job = id.job();
        if id.opening == self.filter_state.opening && self.release_fenced(job) {
            return None;
        }
        let captured = self.filter_state.previews.get(&job).is_some_and(|pending| *pending.request.id() == id);
        if !captured || !self.running.contains_key(&job) {
            return None;
        }
        let pending = self.filter_state.previews.remove(&job).expect("the captured request");
        let program = self.running.remove(&job).expect("the running job");
        let status = match self.completed_preview(&program, pending, answer) {
            Err(error) => Status::Failed(error),
            Ok(preview) => {
                let (revision, result) = (program.revision.clone(), Some(preview.result.clone()));
                self.keep_preview(preview);
                Status::Completed(Completion { kind: CompletionKind::Query, revision, result })
            }
        };
        self.close_program(&program, status)
    }

    /// Keeps `preview`, in the place of one of the same definition on the same basis. Stale ones go, and then those that
    /// were asked for first, until [`MAX_KEPT_PREVIEWS`] are left; `preview` itself goes when its count was the first to be
    /// asked for and the last to come. An apply of one that went is refused as one of a stale preview is.
    fn keep_preview(&mut self, preview: FilterPreview) {
        let counts = |id: &RequestId| (id.definition.clone(), id.basis.clone());
        let counted = counts(preview.request_id());
        let mut kept = std::mem::take(&mut self.filters);
        kept.retain(|_, old| counts(old.request_id()) != counted && self.filter_fresh(old));
        kept.insert(preview.job, Arc::new(preview));
        while kept.len() > MAX_KEPT_PREVIEWS {
            kept.pop_first();
        }
        self.filters = kept;
    }

    /// The preview a matching report completes. The layer evaluates a pinned entry's request itself, with the function
    /// that every evaluator uses, once the entry's view is the kernel's.
    fn completed_preview(
        &self,
        program: &ProgramJob,
        pending: PendingFilterPreview,
        answer: Answer,
    ) -> Result<FilterPreview, Error> {
        let PendingFilterPreview { request, resolved } = pending;
        let answer = match answer {
            Answer::Failure(error) => return Err(error),
            Answer::Entry(output) => Answer::Entry(self.admit_output(program, output)?),
            Answer::Evaluation(evaluation) => Answer::Evaluation(evaluation),
        };
        if !self.filter_request_stands(request.id().origin(), request.basis()) {
            let detail = "a filter preview dependency changed while the count was running";
            return Err(Error::new(code::STALE_FILTER_PREVIEW, detail));
        }
        let (evaluation, digest) = match answer {
            Answer::Evaluation(evaluation) => {
                let digest = JobOutput::of(evaluation.counts().to_json()).digest();
                (*evaluation, digest)
            }
            Answer::Entry(output) => {
                check_entry(&request, &output, &self.kernel)?;
                (evaluate_request(&request, self.filter_tables()?)?, output.digest())
            }
            Answer::Failure(_) => unreachable!("returned above"),
        };
        let deps = FilterPreviewDeps {
            epoch: program.revision.epoch,
            identity: program.revision.identity.clone(),
            mode: program.revision.mode,
            state: program.revision.state,
            filter: resolved.digest(),
        };
        let result = ResultRef { job: Some(program.job), digest };
        Ok(FilterPreview { job: program.job, result, deps, resolved, basis: request.basis().clone(), evaluation })
    }

    /// Evaluates a taken `filter.preview` job using the installed [`crate::filter::FilterEvaluator`] and reports its
    /// result.
    pub fn run_filter_preview(&mut self, job: u64) -> Option<Receipt> {
        let request = self.filter_preview_request(job)?.clone();
        let result = match &self.filter_state.evaluator {
            Some(evaluator) => evaluator.evaluate(&request),
            None => Err(Error::new(code::ROW_NOT_BUILT, "no filter evaluator is installed on the command layer")),
        };
        self.finish_filter_preview(request.handle().report(result))
    }

    /// Forgets what job `job` was admitted with, when it ends in any way.
    pub(super) fn drop_pending_filter_job(&mut self, job: u64) {
        self.filter_state.previews.remove(&job);
        self.filter_state.writes.remove(&job);
        self.filter_state.applies.remove(&job);
    }

    /// Number of currently live pending filter preview requests, workspace writes and applies (diagnostic for P5-15).
    pub fn pending_filter_jobs(&self) -> usize {
        self.filter_state.previews.len() + self.filter_state.writes.len() + self.filter_state.applies.len()
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use c600_jumble::Context;
    use c600_kernel::Kernel;

    use super::super::filter_eval::{CheckedEvaluation, FilterEvaluator, HomeSlots, SyncFilterEvaluator};
    use super::*;
    use crate::filter::{FILTER_APPLY_ROW, FILTER_PREVIEW_ROW};
    use crate::table::{Overlay, Table};
    use crate::{MemoryStore, Secret, Shell};

    const SECRET: [u8; 32] = [7; 32];

    /// A layer whose `filter.preview` job for `O30` runs, with the job and its true evaluation.
    fn running() -> (CommandLayer, Shell, u64, CheckedEvaluation) {
        let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..").join("assets");
        let kernel = Arc::new(Kernel::load(&assets).expect("the model in assets/ loads"));
        let context = Arc::new(Context::load(&assets).expect("the exact model loads"));
        let of_model = HomeSlots::of_model(&context.model.slot_piece);
        assert!(of_model == HomeSlots::of_kernel(&kernel).unwrap(), "a session without the exact model shows the same");
        let evaluator = SyncFilterEvaluator::new(kernel.clone(), context.clone()).unwrap();
        let (start, protected) = (kernel.solved(), kernel.protected_set(&[]).unwrap());
        let (table, secret) = (Table::h08().with_drafts(), Secret::fixed(SECRET));
        let mut layer = CommandLayer::new(kernel, table, secret, MemoryStore::default(), "s1", start, protected);
        layer.set_filter_context(context).unwrap();
        let overlay = Overlay { module: "tools/representations".into(), entry: "filter_counts".into() };
        layer.serve_row(FILTER_PREVIEW_ROW, overlay).unwrap();
        let mut shell = Shell::new(Secret::fixed(SECRET), "shell");
        let staged = layer.prepare_filter("O30", None, FilterKind::Query, FilterComposition::Replace, 1).unwrap();
        let args = json::object([("predicate", staged.to_json()), ("revision", layer.revision().to_json())]);
        let Status::Running(job) = shell.invoke(&mut layer, FILTER_PREVIEW_ROW, args).unwrap().status else {
            panic!("the count runs")
        };
        layer.take_program_job().expect("the count's job");
        let evaluation = evaluator.evaluate(layer.filter_preview_request(job).unwrap()).unwrap();
        layer.set_filter_evaluator(Box::new(evaluator));
        (layer, shell, job, evaluation)
    }

    /// The job's number alone never ends a count: a report that differs in any other part of the identity, a result or
    /// an error, leaves the request and its running job. This does not lean on how job numbers are given out.
    #[test]
    fn a_report_must_name_every_part_of_the_request() {
        let (mut layer, _, job, evaluation) = running();
        let id = evaluation.request_id().clone();
        let RequestOrigin::Editor(stamp) = id.origin.clone() else { panic!("a typed count") };
        let newer = RequestOrigin::Editor(EditorStamp { serial: stamp.serial + 1, ..stamp.clone() });
        let regenerated = RequestOrigin::Editor(EditorStamp { generation: stamp.generation + 1, ..stamp.clone() });
        let recast = RequestOrigin::Editor(EditorStamp { candidate: None, ..stamp });
        for other in [
            RequestId { opening: fresh_opening(), ..id.clone() },
            RequestId { epoch: id.epoch + 1, ..id.clone() },
            RequestId { origin: newer, ..id.clone() },
            RequestId { origin: regenerated, ..id.clone() },
            RequestId { origin: recast, ..id.clone() },
            RequestId { origin: RequestOrigin::IndependentLayer, ..id.clone() },
            RequestId { definition: digest(&Value::Null), ..id.clone() },
            RequestId { basis: digest(&Value::Null), ..id.clone() },
        ] {
            assert_ne!(other, id);
            let failure = Error::new(code::ROW_NOT_BUILT, "another worker's failure");
            for answer in [Answer::Evaluation(Box::new(evaluation.clone())), Answer::Failure(failure)] {
                let report = FilterReport { id: other.clone(), answer };
                assert!(layer.finish_filter_preview(report).is_none(), "{other:?}");
                assert!(layer.running.contains_key(&job) && layer.pending_filter_jobs() == 1, "{other:?}");
            }
        }
        let receipt = layer.finish_filter_preview(FilterReport::evaluated(evaluation)).expect("the true report");
        assert!(matches!(receipt.status, Status::Completed(_)), "{receipt:?}");
    }

    /// F3: at most eight previews are kept, the first to be asked for goes first, and applying it answers as applying a
    /// stale one does. The rows alone do not get this far today: at one time a candidate, the draft staged from it and
    /// the standing layer predicate can each have one fresh preview. So others stand beside a counted one here, each
    /// with a basis of its own that holds, and the one that was asked for first is counted last.
    #[test]
    fn the_first_of_nine_kept_previews_goes() {
        let (mut layer, mut shell, job, evaluation) = running();
        let overlay = Overlay { module: "tools/representations".into(), entry: "apply_filter".into() };
        layer.serve_row(FILTER_APPLY_ROW, overlay).unwrap();
        let others: Vec<u64> = (job - 9..job).collect();
        let candidate = layer.filter_state.candidate.as_ref().expect("the counted candidate");
        let predicate = FilterRef { job: candidate.job, digest: candidate.digest.clone() }.to_json();
        for &other in others[1..].iter().chain(&others[..1]) {
            let mut prepared = layer.prepare_preview(&predicate).unwrap();
            prepared.basis.reads.push(RecordRead::of(&format!("note/{other}"), None));
            let pending = prepared.captured(&layer.filter_state.opening, other);
            let evaluated = layer.filter_state.evaluator.as_ref().unwrap().evaluate(&pending.request).unwrap();
            let program = ProgramJob { job: other, ..layer.running[&job].clone() };
            let answer = Answer::Evaluation(Box::new(evaluated));
            let preview = layer.completed_preview(&program, pending, answer).expect("nothing was written there");
            layer.keep_preview(preview);
        }
        assert!(layer.filters.keys().eq(&others[1..]), "the eight that were asked for last are kept");
        let receipt = layer.finish_filter_preview(FilterReport::evaluated(evaluation)).expect("the newest");
        assert!(matches!(receipt.status, Status::Completed(_)), "{receipt:?}");
        let kept: Vec<u64> = layer.filters.keys().copied().collect();
        assert_eq!(kept, [&others[2..], &[job]].concat());
        let mut applied = |job| {
            let reference = crate::filter::preview_ref(job, layer.revision().epoch);
            shell.invoke(&mut layer, FILTER_APPLY_ROW, json::object([("preview", reference)])).unwrap().status
        };
        for job in &others[..2] {
            assert_eq!(applied(*job).code(), Some(code::STALE_FILTER_PREVIEW), "{job}");
        }
        for job in [others[2], job] {
            assert!(matches!(applied(job), Status::Running(_)), "{job}");
        }
    }

    /// The comparison itself finds a newer preparation, also if nothing had ended the older work.
    #[test]
    fn a_count_of_an_older_preparation_does_not_complete() {
        let (mut layer, _, _, evaluation) = running();
        let newest = layer.filter_state.current.as_mut().expect("the candidate's stamp");
        newest.serial += 1;
        let receipt = layer.finish_filter_preview(FilterReport::evaluated(evaluation)).expect("its own report");
        assert_eq!(receipt.status.code(), Some(code::STALE_FILTER_PREVIEW), "{receipt:?}");
    }
}
