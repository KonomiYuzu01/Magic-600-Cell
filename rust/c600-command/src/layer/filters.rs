//! Stored filters, candidate preparation, frozen filter rows, and capture-before-dispatch freshness (K2 P5: A1–A3).

use std::collections::hash_map::RandomState;
use std::collections::{BTreeMap, BTreeSet};
use std::hash::{BuildHasher, Hasher};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};

use c600_digest::sha256_hex;
use c600_jumble::model::NP;
use c600_jumble::Context;
use c600_kernel::json::{self, Value};
use c600_kernel::{ORBITS, PIECES};
use c600_names::{FilterRefusal, Members, Names, NamesError, Object, Situation};

use super::names::CanonicalObjectRef;
use super::{CommandLayer, PreviewState, ProgramJob};
use crate::filter::{
    self, compose_filter_rules, decode_legacy_apply_ref, decode_legacy_layer_counts_view,
    decode_legacy_layer_predicate, eval_rules_with, eval_stored_with, filter_record_owner_allows,
    is_reserved_filter_record, preset_id, saved_filter_record, saved_filter_ref, valid_style_id, AppliedFilterState,
    AppliedMembership, CountPair, DraftFilter, FilterAtomDeps, FilterBinding, FilterComposition, FilterCounts,
    FilterDisplayPolicy, FilterEvaluation, FilterEvaluator, FilterKind, FilterPreview, FilterPreviewBasis,
    FilterPreviewDeps, FilterPreviewRequest, FilterRef, FilterRequestToken, FilterRule, FilterSetProvider,
    FilterUnavailable, OpenPreviewBasis, Predicate, ResolvedFilter, ResolvedSetInput, RuleScope, SavedFilter,
    SavedFilterRef, StoredFilter, StoredFilterError, FILTER_APPLY_RECORD, FILTER_APPLY_ROW, FILTER_DRAFT_RECORD,
    FILTER_EDIT_ROW, FILTER_FORMAT_V1, FILTER_LOAD_ROW, FILTER_PRESET_ROW, FILTER_PREVIEW_ROW, FILTER_SAVE_ROW,
    MAX_FILTER_AGGREGATE_CHARS, MAX_FILTER_BINDINGS, MAX_FILTER_CHAIN_DEPTH, MAX_FILTER_GRAPH_NODES, MAX_FILTER_RULES,
    STRUCTURE_LAYER_ROW,
};
use crate::receipt::{code, digest, Completion, CompletionKind, Error, Receipt, ResultRef, Status};
use crate::sets::{saved_set_record, SavedSet};
use crate::store::{Store, Transaction, TransactionKind};
use crate::table::{Row, Table};
use crate::workspace::{RecordRead, RecordValue, RecordWrite};

/// Process-wide monotonic counter ensuring distinct per-opening filter tokens even under fixed test secrets (P5-04).
static OPENING_SEQ: AtomicU64 = AtomicU64::new(1);

fn fresh_opening_token() -> String {
    let seq = OPENING_SEQ.fetch_add(1, Ordering::Relaxed);
    let mut hasher = RandomState::new().build_hasher();
    hasher.write_u64(seq);
    let rand_bits = hasher.finish();
    sha256_hex(format!("c600-filter-opening:{seq}:{rand_bits:016x}").as_bytes())
}

/// An immutable candidate filter produced by [`CommandLayer::prepare_filter`] in the current session and epoch.
#[derive(Clone, Debug)]
struct FilterCandidate {
    session: String,
    epoch: u64,
    model: String,
    kind: FilterKind,
    composition: FilterComposition,
    generation: u64,
    rules: Vec<FilterRule>,
    bindings: Vec<FilterBinding>,
    deps: FilterAtomDeps,
    digest: String,
}

/// One-use solver consent to replace an existing saved filter via `filter.save` (P5-01).
#[derive(Clone, Debug, PartialEq, Eq)]
struct SaveReplaceApproval {
    predicate: FilterRef,
    name: String,
    existing: SavedFilterRef,
}

/// Captured immutable preview state stored at `filter.preview` admission before the job runs.
#[derive(Clone, Debug)]
struct PendingFilterPreview {
    request_token: FilterRequestToken,
    resolved: ResolvedFilter,
    basis: FilterPreviewBasis,
    request: FilterPreviewRequest,
    /// Pre-built durable definition for static queries (e.g. legacy `structure.layer` or `Query` candidates).
    query_definition: Option<StoredFilter>,
    /// Exact `(cell, layer)` when previewing a canonical legacy `structure.layer` predicate.
    legacy_layer: Option<(u32, u32)>,
}

/// Captured validated payload to publish when a workspace filter row (`edit`, `preset`, `load`, `save`) completes.
#[derive(Clone, Debug)]
enum PendingFilterWrite {
    Edit {
        source: Value,
        draft: DraftFilter,
    },
    Preset {
        draft: DraftFilter,
    },
    Load {
        saved_ref: SavedFilterRef,
        draft: DraftFilter,
    },
    Save {
        predicate: FilterRef,
        name: String,
        authorized_existing: Option<SavedFilterRef>,
        saved: SavedFilter,
    },
}

/// What a `FilterRef` resolved to inside the layer.
struct ResolvedSource {
    resolved: ResolvedFilter,
    candidate: Option<(u64, FilterCandidate)>,
    draft: Option<DraftFilter>,
    legacy_layer: Option<(u32, u32)>,
}

/// Resolved transitive set/query bundle produced by iterative bounded graph resolution.
struct ResolvedNamedGraph {
    sets: BTreeMap<String, ResolvedSetInput>,
    query_eval_order: Vec<String>,
    reads: BTreeMap<String, RecordRead>,
    bindings: BTreeMap<String, FilterBinding>,
}

/// Per-layer transient and replayed filter state.
pub(super) struct FilterState {
    opening_token: String,
    exact: Option<Arc<Context>>,
    names: OnceLock<Result<Names, NamesError>>,
    evaluator: Option<Box<dyn FilterEvaluator>>,
    candidates: BTreeMap<u64, FilterCandidate>,
    current_generation: u64,
    current_candidate: Option<u64>,
    pub(super) working_orbit_gen: u64,
    selected_piece: Option<usize>,
    selected_piece_gen: u64,
    display_policy: FilterDisplayPolicy,
    pending_previews: BTreeMap<u64, PendingFilterPreview>,
    pending_writes: BTreeMap<u64, PendingFilterWrite>,
    save_replace_approval: Option<SaveReplaceApproval>,
    /// Maps a durable `StoredFilter::digest()` to the `(job, result_digest)` of the `filter.apply` completion that
    /// published it, rebuilt during replay so `filter.save` works across undo, redo, twist and reopen.
    applied_jobs: BTreeMap<String, (u64, String)>,
    /// Evaluation attached by `finish_filter_preview` just before calling `finish_program_job_with`.
    incoming_evaluation: Option<(u64, FilterEvaluation)>,
}

impl Default for FilterState {
    fn default() -> FilterState {
        FilterState {
            opening_token: fresh_opening_token(),
            exact: None,
            names: OnceLock::new(),
            evaluator: None,
            candidates: BTreeMap::new(),
            current_generation: 0,
            current_candidate: None,
            working_orbit_gen: 0,
            selected_piece: None,
            selected_piece_gen: 0,
            display_policy: FilterDisplayPolicy::default(),
            pending_previews: BTreeMap::new(),
            pending_writes: BTreeMap::new(),
            save_replace_approval: None,
            applied_jobs: BTreeMap::new(),
            incoming_evaluation: None,
        }
    }
}

fn filter_refusal_error(refusal: FilterRefusal) -> Error {
    let err_code = match &refusal {
        FilterRefusal::Empty
        | FilterRefusal::TooLong
        | FilterRefusal::TooDeep
        | FilterRefusal::NotPlain
        | FilterRefusal::CannotRead(_)
        | FilterRefusal::StopsEarly
        | FilterRefusal::Unexpected(_)
        | FilterRefusal::Expected { .. }
        | FilterRefusal::UnknownWord(_)
        | FilterRefusal::CountsFromZero { .. }
        | FilterRefusal::OldWord(_)
        | FilterRefusal::CellAlone
        | FilterRefusal::NotALayer
        | FilterRefusal::LayerRange
        | FilterRefusal::LayerZero
        | FilterRefusal::SetName
        | FilterRefusal::NotAComparison
        | FilterRefusal::CountZero
        | FilterRefusal::Slot => code::ARGUMENT_FORM,
        FilterRefusal::Name(inner) => match inner {
            c600_names::Refusal::OtherModel | c600_names::Refusal::OtherEdition(_) => {
                c600_kernel::codes::IDENTITY_MISMATCH
            }
            _ => code::NAMED_OBJECT_INVALID,
        },
    };
    Error::new(err_code, refusal.to_string())
}

impl<S: Store> CommandLayer<S> {
    /// Installs an exact model context for filter preparation and query parsing (alternative to `pin_menu` or
    /// installing [`SyncFilterEvaluator`]).
    pub fn set_filter_context(&mut self, context: Arc<Context>) -> Result<(), Error> {
        if context.model.model_id != self.revision.identity {
            return Err(Error::new(
                c600_kernel::codes::IDENTITY_MISMATCH,
                "the exact context's model is not the session's model",
            ));
        }
        self.filter_state.exact = Some(context);
        Ok(())
    }

    /// Installs the host's [`FilterEvaluator`] for counting filter previews.
    pub fn set_filter_evaluator(&mut self, evaluator: Box<dyn FilterEvaluator>) {
        self.filter_state.evaluator = Some(evaluator);
    }

    /// Sets the working orbit and advances the filter dynamic-context working-orbit generation.
    pub fn set_filter_working_orbit(&mut self, orbit: Option<usize>) -> Result<(), Error> {
        self.set_working_orbit(orbit)
    }

    /// The currently selected piece held for the `selected` dynamic filter atom.
    pub fn selected_piece(&self) -> Option<usize> {
        self.filter_state.selected_piece
    }

    /// Sets or clears the selected piece for the `selected` dynamic filter atom. Changes no puzzle state, history or
    /// workspace.
    pub fn set_selected_piece(&mut self, piece: Option<usize>) -> Result<(), Error> {
        if let Some(p) = piece {
            if p >= PIECES {
                return Err(Error::new(
                    code::NAMED_OBJECT_INVALID,
                    format!("selected piece {p} is out of range"),
                ));
            }
        }
        self.filter_state.selected_piece = piece;
        self.filter_state.selected_piece_gen += 1;
        Ok(())
    }

    /// The current display/reference policy included in filter preview bases.
    pub fn filter_display_policy(&self) -> FilterDisplayPolicy {
        self.filter_state.display_policy
    }

    /// Updates the display/reference policy included in filter preview bases. Changes no puzzle state, history or
    /// workspace.
    pub fn set_filter_display_policy(&mut self, policy: FilterDisplayPolicy) {
        self.filter_state.display_policy = policy;
    }

    /// Grants one-use solver approval for the next `filter.save` invocation to replace the existing saved filter
    /// `existing`, bound to the applied filter reference `predicate`, the exact name `existing.name`, and the exact
    /// version/digest of `existing` (P5-01). The next invocation of `filter.save` consumes this approval regardless
    /// of its outcome.
    pub fn approve_filter_save_replace(
        &mut self,
        predicate: &FilterRef,
        existing: &SavedFilterRef,
    ) -> Result<(), Error> {
        let _ = self.resolve_applied_filter_ref(&predicate.to_json())?;
        let record_name = saved_filter_record(&existing.name);
        if self.record(&record_name).is_none() {
            return Err(Error::new(
                code::NAMED_OBJECT_INVALID,
                format!("no saved filter named `{}` exists to replace", existing.name),
            ));
        }
        let Some(current) = self.saved_filter_ref(&existing.name) else {
            return Err(Error::new(
                code::NAMED_OBJECT_INVALID,
                format!("saved filter `{}` cannot be decoded for this model", existing.name),
            ));
        };
        if current != *existing {
            return Err(Error::new(
                code::REVISION_CHANGED,
                format!("saved filter `{}` version or digest no longer matches", existing.name),
            ));
        }
        self.filter_state.save_replace_approval = Some(SaveReplaceApproval {
            predicate: predicate.clone(),
            name: existing.name.clone(),
            existing: existing.clone(),
        });
        Ok(())
    }

    /// Number of currently live pending filter preview requests and workspace writes (diagnostic for P5-15).
    pub fn pending_filter_jobs(&self) -> usize {
        self.filter_state.pending_previews.len() + self.filter_state.pending_writes.len()
    }

    /// Retires all transient filter candidates, pending requests, approvals, and previews (called on restart and
    /// session switch). Rotates the per-opening token so results from before the switch can never match (P5-04).
    pub fn retire_filter_transients(&mut self) {
        self.filter_state.opening_token = fresh_opening_token();
        self.filter_state.candidates.clear();
        self.filter_state.current_generation = 0;
        self.filter_state.current_candidate = None;
        self.filter_state.pending_previews.clear();
        self.filter_state.pending_writes.clear();
        self.filter_state.save_replace_approval = None;
        self.filter_state.incoming_evaluation = None;
        self.filters.clear();
    }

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
        if rules.is_empty() {
            return Err(Error::new(code::ARGUMENT_FORM, "filter must contain at least one rule"));
        }
        if rules.len() > MAX_FILTER_RULES {
            return Err(Error::new(
                code::ARGUMENT_FORM,
                format!("filter has {} rules, exceeding limit {MAX_FILTER_RULES}", rules.len()),
            ));
        }
        if generation < self.filter_state.current_generation {
            return Err(Error::new(
                code::STALE_FILTER_PREVIEW,
                format!(
                    "filter candidate generation {generation} is older than current generation {}",
                    self.filter_state.current_generation
                ),
            ));
        }
        if let Some(orbit) = working {
            if orbit >= ORBITS {
                return Err(Error::new(
                    code::NAMED_OBJECT_INVALID,
                    format!("working orbit {orbit} is out of range"),
                ));
            }
        }
        let mut canonical_rules = Vec::with_capacity(rules.len());
        let mut bindings = Vec::new();
        let mut deps = FilterAtomDeps::default();
        let mut total_chars = 0usize;
        {
            let names = self.names_table_for_filter()?;
            for rule in rules {
                if let Some(style) = &rule.style {
                    if !valid_style_id(style) {
                        return Err(Error::new(code::ARGUMENT_FORM, "invalid filter rule style identifier"));
                    }
                }
                let parsed = names.read_filter(&rule.text, working).map_err(filter_refusal_error)?;
                total_chars = total_chars.saturating_add(parsed.text().chars().count());
                if total_chars > MAX_FILTER_AGGREGATE_CHARS {
                    return Err(Error::new(
                        code::ARGUMENT_FORM,
                        format!("filter aggregate text exceeds limit {MAX_FILTER_AGGREGATE_CHARS}"),
                    ));
                }
                deps.merge_filter(&parsed);
                for obj in parsed.bound_objects() {
                    if let Some(binding) = FilterBinding::from_object(obj) {
                        bindings.push(binding);
                    }
                }
                canonical_rules.push(FilterRule {
                    text: parsed.text().to_owned(),
                    scope: rule.scope,
                    style: rule.style.clone(),
                });
            }
        }
        bindings.sort();
        bindings.dedup();
        if bindings.len() > MAX_FILTER_BINDINGS {
            return Err(Error::new(
                code::ARGUMENT_FORM,
                format!("filter has {} bindings, exceeding limit {MAX_FILTER_BINDINGS}", bindings.len()),
            ));
        }
        let job = self.next_job();
        let session = self.revision.session.clone();
        let epoch = self.revision.epoch;
        let model = self.revision.identity.clone();
        let candidate_digest = digest(&json::object([
            ("bindings", Value::Array(bindings.iter().map(FilterBinding::to_json).collect())),
            ("composition", Value::String(composition.as_str().to_owned())),
            ("epoch", Value::Int(epoch as i64)),
            ("generation", Value::Int(generation as i64)),
            ("kind", Value::String(kind.as_str().to_owned())),
            ("model", Value::String(model.clone())),
            ("rules", Value::Array(canonical_rules.iter().map(FilterRule::to_json).collect())),
            ("session", Value::String(session.clone())),
        ]));
        let candidate = FilterCandidate {
            session,
            epoch,
            model,
            kind,
            composition,
            generation,
            rules: canonical_rules,
            bindings,
            deps,
            digest: candidate_digest.clone(),
        };

        // P5-05: a newer candidate supersedes all older candidates, their retained previews, and their queued/running
        // preview jobs immediately.
        self.retire_superseded_candidates(job, generation);
        self.filter_state.candidates.insert(job, candidate);
        Ok(FilterRef { job, digest: candidate_digest })
    }

    fn retire_superseded_candidates(&mut self, new_candidate: u64, new_generation: u64) {
        self.filter_state.current_generation = new_generation;
        self.filter_state.current_candidate = Some(new_candidate);
        self.filter_state.candidates.clear();

        // Remove retained previews issued for any older candidate.
        self.filters.retain(|_, preview| preview.basis.candidate_job.is_none());

        // End queued and running `filter.preview` jobs issued for any older candidate.
        let superseded_jobs: BTreeSet<u64> = self
            .filter_state
            .pending_previews
            .iter()
            .filter(|(_, pending)| pending.basis.candidate_job.is_some())
            .map(|(&job, _)| job)
            .collect();
        if superseded_jobs.is_empty() {
            return;
        }
        let mut keep = std::collections::VecDeque::with_capacity(self.jobs.len());
        for job in std::mem::take(&mut self.jobs) {
            if superseded_jobs.contains(&job.id) {
                self.filter_state.pending_previews.remove(&job.id);
                self.settle(
                    &(job.scope, job.command),
                    Status::Failed(Error::new(
                        code::STALE_FILTER_PREVIEW,
                        "superseded by a newer filter candidate",
                    )),
                );
            } else {
                keep.push_back(job);
            }
        }
        self.jobs = keep;
        for job_id in superseded_jobs {
            self.filter_state.pending_previews.remove(&job_id);
            if let Some(program) = self.running.remove(&job_id) {
                let key = (program.caller.scope(), program.command);
                self.settle(
                    &key,
                    Status::Failed(Error::new(
                        code::STALE_FILTER_PREVIEW,
                        "superseded by a newer filter candidate",
                    )),
                );
            }
        }
    }

    /// The immutable [`FilterPreviewRequest`] captured at admission for `filter.preview` job `job`, for the host's
    /// evaluator/worker to read without borrowing the layer.
    pub fn filter_preview_request(&self, job: u64) -> Option<&FilterPreviewRequest> {
        self.filter_state.pending_previews.get(&job).map(|pending| &pending.request)
    }

    /// Reports a [`FilterEvaluator`] result for `filter.preview` job `job`, verifying the opaque request identity
    /// before consuming the running job (P5-04) and revalidating the captured basis before retaining the preview.
    pub fn finish_filter_preview(&mut self, job: u64, evaluation: Result<FilterEvaluation, Error>) -> Option<Receipt> {
        match evaluation {
            Err(error) => {
                if !self.filter_state.pending_previews.contains_key(&job) {
                    return None;
                }
                self.finish_program_job_with(job, Err(error))
            }
            Ok(eval) => {
                // Verify the opaque request token BEFORE touching `self.running` so a foreign or stale report leaves
                // the receiving layer's job completely intact (P5-04).
                let matches = self
                    .filter_state
                    .pending_previews
                    .get(&job)
                    .is_some_and(|pending| pending.request_token == *eval.token());
                if !matches {
                    return None;
                }
                let output = crate::JobOutput::of(eval.counts.to_json());
                self.filter_state.incoming_evaluation = Some((job, eval));
                let receipt = self.finish_program_job_with(job, Ok(output));
                self.filter_state.incoming_evaluation = None;
                receipt
            }
        }
    }

    /// Evaluates a taken `filter.preview` job using the installed [`FilterEvaluator`] and reports its result.
    pub fn run_filter_preview(&mut self, job: u64) -> Option<Receipt> {
        let request = self.filter_preview_request(job)?.clone();
        let evaluation = match &self.filter_state.evaluator {
            Some(evaluator) => evaluator.evaluate(&request),
            None => Err(Error::new(
                code::ROW_NOT_BUILT,
                "no filter evaluator is installed on the command layer",
            )),
        };
        self.finish_filter_preview(job, evaluation)
    }

    /// Distinct state of the currently applied filter in `filter.apply` (`None`, `Active`, or `Unavailable`, P5-09).
    pub fn applied_filter_state(&self) -> AppliedFilterState {
        let Some(record) = self.record(FILTER_APPLY_RECORD) else {
            return AppliedFilterState::None;
        };
        if decode_legacy_apply_ref(&record.payload).is_some() {
            return AppliedFilterState::Unavailable(FilterUnavailable::Legacy);
        }
        let stored = match StoredFilter::from_payload_for_model(&record.payload, &self.revision.identity) {
            Ok(stored) => stored,
            Err(StoredFilterError::UnknownVersion(v)) => {
                return AppliedFilterState::Unavailable(FilterUnavailable::UnknownVersion(v));
            }
            Err(StoredFilterError::WrongModel { .. }) => {
                return AppliedFilterState::Unavailable(FilterUnavailable::OtherModel);
            }
            Err(StoredFilterError::Malformed(detail)) => {
                return AppliedFilterState::Unavailable(FilterUnavailable::Form(detail));
            }
        };
        if let Ok(names) = self.names_table_for_filter() {
            if let Err(err) = stored.validate_semantics(names) {
                return match err {
                    StoredFilterError::WrongModel { .. } => AppliedFilterState::Unavailable(FilterUnavailable::OtherModel),
                    StoredFilterError::UnknownVersion(v) => {
                        AppliedFilterState::Unavailable(FilterUnavailable::UnknownVersion(v))
                    }
                    StoredFilterError::Malformed(detail) => {
                        AppliedFilterState::Unavailable(FilterUnavailable::Form(detail))
                    }
                };
            }
        }
        if stored.kind == FilterKind::Query {
            if let Err(detail) = self.verify_stored_query_dependencies(&stored) {
                return AppliedFilterState::Unavailable(FilterUnavailable::DependencyChanged(detail));
            }
        }
        AppliedFilterState::Active(stored)
    }

    /// Reads the currently applied durable `filter-1` definition, if any. Returns an error if the stored record is
    /// malformed, wrong-model, unknown-version, legacy, or has changed dependencies.
    pub fn applied_filter(&self) -> Result<Option<StoredFilter>, StoredFilterError> {
        match self.applied_filter_state() {
            AppliedFilterState::None => Ok(None),
            AppliedFilterState::Active(def) => Ok(Some(def)),
            AppliedFilterState::Unavailable(why) => match why {
                FilterUnavailable::UnknownVersion(v) => Err(StoredFilterError::UnknownVersion(v)),
                FilterUnavailable::OtherModel => Err(StoredFilterError::WrongModel {
                    expected: self.revision.identity.clone(),
                    actual: String::new(),
                }),
                FilterUnavailable::Form(detail)
                | FilterUnavailable::DependencyChanged(detail) => Err(StoredFilterError::Malformed(detail)),
                FilterUnavailable::Legacy => Err(StoredFilterError::Malformed("legacy filter reference".into())),
                FilterUnavailable::Refused(c) => Err(StoredFilterError::Malformed(c.to_owned())),
            },
        }
    }

    /// Resolves the currently applied filter's membership on the present state (work-eligible and reference-only
    /// positions and slots), keeping `Unavailable` distinct everywhere (P5-09).
    pub fn resolve_applied_membership(&self) -> Result<Option<AppliedMembership>, FilterUnavailable> {
        let stored = match self.applied_filter_state() {
            AppliedFilterState::None => return Ok(None),
            AppliedFilterState::Unavailable(why) => return Err(why),
            AppliedFilterState::Active(def) => def,
        };
        if self.revision.mode != super::MODE {
            return Err(FilterUnavailable::Refused(code::RETAINED_TOOL_NEEDS_JUMBLE_OFF));
        }
        // Fast path for a canonical single work-layer predicate (works even without an exact Context installed).
        if let Some((cell, layer_idx)) = stored.as_layer_predicate() {
            if !self.filter_state.display_policy.show_reference_buffers {
                let members = self
                    .layer_members(i64::from(cell), i64::from(layer_idx))
                    .map_err(|err| FilterUnavailable::Refused(err.code))?;
                let work_pieces: BTreeSet<u32> = members.pieces.iter().map(|&p| p as u32).collect();
                let work_slots: BTreeSet<u32> = members.slots.iter().map(|&s| s as u32).collect();
                return Ok(Some(AppliedMembership {
                    layer: Some((cell, layer_idx)),
                    visible_pieces: work_pieces.clone(),
                    work_pieces,
                    reference_pieces: BTreeSet::new(),
                    visible_slots: work_slots.clone(),
                    work_slots,
                }));
            }
        }
        // General live or frozen resolution requires the exact model context.
        let Some(exact) = self.filter_exact_context() else {
            return Err(FilterUnavailable::Refused(code::ROW_NOT_BUILT));
        };
        let names = self
            .names_table_for_filter()
            .map_err(|err| FilterUnavailable::Refused(err.code))?;
        stored.validate_semantics(names).map_err(|err| match err {
            StoredFilterError::UnknownVersion(v) => FilterUnavailable::UnknownVersion(v),
            StoredFilterError::WrongModel { .. } => FilterUnavailable::OtherModel,
            StoredFilterError::Malformed(detail) => FilterUnavailable::Form(detail),
        })?;

        let mut sets_map: BTreeMap<String, Members> = BTreeMap::new();
        let mut deps = FilterAtomDeps::default();
        if stored.kind == FilterKind::Query {
            for rule in &stored.rules {
                let parsed = names
                    .read_filter(&rule.text, None)
                    .map_err(|err| FilterUnavailable::Form(err.to_string()))?;
                deps.merge_filter(&parsed);
            }
            let initial_sets = deps.sets.clone();
            let graph = self
                .resolve_named_sets_iterative(&initial_sets, &mut deps)
                .map_err(|err| FilterUnavailable::DependencyChanged(err.detail))?;
            validate_stored_named_bindings(&stored, &graph.bindings)
                .map_err(FilterUnavailable::DependencyChanged)?;
            if deps.working_orbit && self.working_orbit().is_none() {
                return Err(FilterUnavailable::Refused(code::NAMED_OBJECT_INVALID));
            }
            let (_, preview_positions) = if deps.preview {
                self.current_open_preview()
            } else {
                (OpenPreviewBasis::None, Vec::new())
            };
            for (name, input) in &graph.sets {
                match input {
                    ResolvedSetInput::FrozenPieces(pieces) => {
                        sets_map.insert(name.clone(), Members::Pieces(pieces.clone()));
                    }
                    ResolvedSetInput::FrozenPositions(positions) => {
                        sets_map.insert(name.clone(), Members::Positions(positions.clone()));
                    }
                    ResolvedSetInput::Query { .. } => {}
                }
            }
            for query_name in &graph.query_eval_order {
                let Some(ResolvedSetInput::Query { rules }) = graph.sets.get(query_name) else {
                    return Err(FilterUnavailable::DependencyChanged(format!(
                        "missing resolved query `{query_name}`"
                    )));
                };
                let situation = Situation {
                    state: &self.current,
                    working: self.working_orbit(),
                    selected: self.filter_state.selected_piece,
                    protected_orbits: self.protected.orbits(),
                    preview: &preview_positions,
                    sets: &sets_map,
                };
                let claimed = eval_rules_with(names, rules, &situation)
                    .map_err(|err| FilterUnavailable::Refused(err.code))?;
                let positions: Vec<usize> = claimed
                    .iter()
                    .enumerate()
                    .filter_map(|(pos, scope)| (*scope == Some(RuleScope::Work)).then_some(pos))
                    .collect();
                sets_map.insert(query_name.clone(), Members::Positions(positions));
            }
            let situation = Situation {
                state: &self.current,
                working: self.working_orbit(),
                selected: self.filter_state.selected_piece,
                protected_orbits: self.protected.orbits(),
                preview: &preview_positions,
                sets: &sets_map,
            };
            let mut claimed = eval_stored_with(&exact, names, &stored, &situation)
                .map_err(|err| FilterUnavailable::Refused(err.code))?;
            self.apply_display_policy_buffers(&mut claimed);
            return Ok(Some(build_membership(&exact, stored.as_layer_predicate(), &claimed)));
        }

        // Frozen Identity or Position: evaluate stored members directly on the current snapshot (P5-02, P5-09).
        let situation = Situation {
            state: &self.current,
            working: self.working_orbit(),
            selected: self.filter_state.selected_piece,
            protected_orbits: self.protected.orbits(),
            preview: &[],
            sets: &sets_map,
        };
        let mut claimed = eval_stored_with(&exact, names, &stored, &situation)
            .map_err(|err| FilterUnavailable::Refused(err.code))?;
        self.apply_display_policy_buffers(&mut claimed);
        Ok(Some(build_membership(&exact, None, &claimed)))
    }

    fn apply_display_policy_buffers(&self, claimed: &mut [Option<RuleScope>]) {
        if self.filter_state.display_policy.show_reference_buffers {
            if let Some(orbit) = self.working_orbit() {
                if let Some(buffers) = self.kernel.orbit_buffers(orbit) {
                    for pos in buffers {
                        if pos < claimed.len() && claimed[pos].is_none() {
                            claimed[pos] = Some(RuleScope::Reference);
                        }
                    }
                }
            }
        }
    }

    /// The `FilterRef` of the currently applied durable definition (for `filter.save`), or `None` when none is
    /// applied or it cannot be decoded/validated for this model.
    pub fn applied_filter_ref(&self) -> Option<FilterRef> {
        let def = self.applied_filter().ok()??;
        let expected = def.digest();
        let (job, digest) = self.filter_state.applied_jobs.get(&expected)?;
        if *digest != expected {
            return None;
        }
        Some(FilterRef { job: *job, digest: digest.clone() })
    }

    /// Reads the staged [`DraftFilter`] in `filter/draft`, if present and valid for this model.
    pub fn draft_filter(&self) -> Option<DraftFilter> {
        let record = self.record(FILTER_DRAFT_RECORD)?;
        let draft = DraftFilter::from_payload(&record.payload).ok()?;
        if draft.definition.model != self.revision.identity {
            return None;
        }
        if let Ok(names) = self.names_table_for_filter() {
            if draft.definition.validate_semantics(names).is_err() {
                return None;
            }
        }
        Some(draft)
    }

    /// Builds the current versioned [`SavedFilterRef`] for saved filter `name` (`filter/saved/<encoded-name>`).
    pub fn saved_filter_ref(&self, name: &str) -> Option<SavedFilterRef> {
        if name.is_empty() {
            return None;
        }
        let record_name = saved_filter_record(name);
        let entry = self.records.get(&record_name)?;
        let value = entry.value.as_ref()?;
        let saved = SavedFilter::from_record(name, &self.revision.identity, &value.payload).ok()?;
        let digest = saved.digest();
        Some(SavedFilterRef { name: saved.name, version: entry.version, digest })
    }

    /// Takes the first queued program job satisfying `predicate` (selective dequeueing for A4).
    pub fn take_program_job_where(&mut self, mut predicate: impl FnMut(&ProgramJob) -> bool) -> Option<ProgramJob> {
        let position = self.jobs.iter().position(|job| match &job.kind {
            super::JobKind::Program(program) => {
                !self.fenced.values().any(|runner| runner.row == program.row) && predicate(program)
            }
            _ => false,
        })?;
        let job = self.jobs.remove(position)?;
        let super::JobKind::Program(program) = job.kind else {
            unreachable!("the position names a program job");
        };
        self.running.insert(program.job, program.clone());
        Some(program)
    }

    // ----- internal helpers invoked by layer.rs -----

    pub(super) fn clear_filter_save_approval(&mut self) {
        self.filter_state.save_replace_approval = None;
    }

    fn filter_exact_context(&self) -> Option<Arc<Context>> {
        self.filter_state
            .exact
            .clone()
            .or_else(|| self.twists.as_ref().map(|t| t.context.clone()))
            .or_else(|| self.filter_state.evaluator.as_ref().and_then(|e| e.exact_context()))
    }

    fn names_table_for_filter(&self) -> Result<&Names, Error> {
        let context = self.filter_exact_context().ok_or_else(|| {
            Error::new(
                code::ROW_NOT_BUILT,
                "filter parsing needs an exact model context (`set_filter_context`, `pin_menu`, or `set_filter_evaluator`)",
            )
        })?;
        let res = self.filter_state.names.get_or_init(|| Names::new(self.kernel.clone(), context));
        res.as_ref().map_err(|err| Error::new(code::NAMED_OBJECT_INVALID, err.0.clone()))
    }

    fn protected_orbits_digest(&self) -> String {
        let orbits: Vec<Value> = self.protected.orbits().iter().map(|&o| Value::Int(o as i64)).collect();
        digest(&Value::Array(orbits))
    }

    /// Current open fresh Ready/Presented operation preview identity and its net moved positions (A3 rule 10, P5-07).
    /// When a replacement `operation.preview` job is queued (building), there is no open preview and no support.
    fn current_open_preview(&self) -> (OpenPreviewBasis, Vec<usize>) {
        if let Some(building) = self.jobs.iter().find(|job| job.previews()) {
            return (OpenPreviewBasis::Building { job: building.id }, Vec::new());
        }
        let Some(p) = self.slot.as_ref() else {
            return (OpenPreviewBasis::None, Vec::new());
        };
        if !matches!(p.state, PreviewState::Ready | PreviewState::Presented) {
            return (OpenPreviewBasis::None, Vec::new());
        }
        if p.deps != self.deps(&self.draft_now(p)) {
            return (OpenPreviewBasis::None, Vec::new());
        }
        let basis = OpenPreviewBasis::Open {
            id: p.id,
            base_digest: p.base.digest().to_owned(),
            effect_digest: p.effect.net_sha256.clone(),
        };
        let mut positions = Vec::new();
        if let Some(exact) = self.filter_exact_context() {
            let slot_piece = &exact.model.slot_piece;
            for &slot in p.effect.source() {
                if let Ok(slot_idx) = usize::try_from(slot) {
                    if let Some(&pos) = slot_piece.get(slot_idx) {
                        positions.push(pos as usize);
                    }
                }
            }
            positions.sort_unstable();
            positions.dedup();
        }
        (basis, positions)
    }

    /// Resolves a `FilterRef` to either an issued current candidate in this layer or a standing predicate completion.
    fn resolve_filter_source(&self, source: &Value) -> Result<ResolvedSource, Error> {
        let Some((job, expected_digest)) = filter::filter_ref(source) else {
            return Err(Error::new(code::NAMED_OBJECT_INVALID, "malformed filter reference"));
        };
        if let Some(candidate) = self.filter_state.candidates.get(&job) {
            let matches = candidate.digest == expected_digest
                && candidate.session == self.revision.session
                && candidate.epoch == self.revision.epoch
                && candidate.model == self.revision.identity
                && self.filter_state.current_candidate == Some(job)
                && self.filter_state.current_generation == candidate.generation;
            if matches {
                return Ok(ResolvedSource {
                    resolved: ResolvedFilter { source: source.clone(), reads: Vec::new() },
                    candidate: Some((job, candidate.clone())),
                    draft: None,
                    legacy_layer: None,
                });
            }
            return Err(Error::new(
                code::NAMED_OBJECT_INVALID,
                "the predicate candidate belongs to another epoch, session, model, digest or superseded generation",
            ));
        }
        let Some(predicate) = self.predicates.get(&job).filter(|p| p.digest == expected_digest) else {
            let detail = "the predicate names no completed job or issued candidate with that result";
            return Err(Error::new(code::NAMED_OBJECT_INVALID, detail));
        };
        let reads: Vec<RecordRead> =
            predicate.writes.iter().map(|(name, _)| RecordRead::of(name, self.records.get(name))).collect();
        if predicate.writes.iter().zip(&reads).any(|((_, version), read)| read.version != *version) {
            let detail = "a record the predicate's job wrote has been written again since";
            return Err(Error::new(code::NAMED_OBJECT_INVALID, detail));
        }
        let mut draft = None;
        let mut legacy_layer = None;
        for (name, _) in &predicate.writes {
            if name == FILTER_DRAFT_RECORD {
                let value = self.record(name).ok_or_else(|| {
                    Error::new(code::NAMED_OBJECT_INVALID, "the staged filter draft record is missing")
                })?;
                let decoded = DraftFilter::from_payload(&value.payload)
                    .map_err(StoredFilterError::into_command_error)?;
                if decoded.definition.model != self.revision.identity {
                    return Err(Error::new(
                        c600_kernel::codes::IDENTITY_MISMATCH,
                        "the staged filter draft belongs to another model",
                    ));
                }
                if let Ok(names) = self.names_table_for_filter() {
                    decoded
                        .definition
                        .validate_semantics(names)
                        .map_err(StoredFilterError::into_command_error)?;
                }
                draft = Some(decoded);
            } else if name == STRUCTURE_LAYER_ROW {
                if let Some(value) = self.record(name) {
                    legacy_layer = decode_legacy_layer_predicate(&value.payload);
                }
            }
        }
        Ok(ResolvedSource {
            resolved: ResolvedFilter { source: source.clone(), reads },
            candidate: None,
            draft,
            legacy_layer,
        })
    }

    /// Resolves a `FilterRef` for `layer.rs` (`check_filter_refs`).
    pub(super) fn resolve_filter_ref(&self, row: &Row, source: &Value) -> Result<ResolvedFilter, Error> {
        if row.id == FILTER_SAVE_ROW {
            return self.resolve_applied_filter_ref(source);
        }
        self.resolve_filter_source(source).map(|resolved| resolved.resolved)
    }

    /// Resolves a `FilterRef` specifically for `filter.save`: must name the currently applied durable definition.
    fn resolve_applied_filter_ref(&self, source: &Value) -> Result<ResolvedFilter, Error> {
        let Some((job, expected_digest)) = filter::filter_ref(source) else {
            return Err(Error::new(code::NAMED_OBJECT_INVALID, "malformed filter reference"));
        };
        let Some(current_ref) = self.applied_filter_ref() else {
            return Err(Error::new(
                code::NAMED_OBJECT_INVALID,
                "`filter.save` requires a currently applied durable filter",
            ));
        };
        if current_ref.job != job || current_ref.digest != expected_digest {
            return Err(Error::new(
                code::NAMED_OBJECT_INVALID,
                "`filter.save` requires a reference to the currently applied definition",
            ));
        }
        let read = RecordRead::of(FILTER_APPLY_RECORD, self.records.get(FILTER_APPLY_RECORD));
        Ok(ResolvedFilter { source: source.clone(), reads: vec![read] })
    }

    /// Checks whether a captured [`FilterPreviewBasis`] still matches all live layer state and records (A3 rule 12).
    pub(super) fn filter_basis_matches(&self, basis: &FilterPreviewBasis) -> bool {
        if basis.session != self.revision.session
            || basis.epoch != self.revision.epoch
            || basis.model != self.revision.identity
            || basis.mode != self.revision.mode
            || basis.state != self.revision.state
            || basis.state_digest != self.state_digest()
            || basis.display_policy != self.filter_state.display_policy
        {
            return false;
        }
        // P5-05: verify issuing candidate and generation are still current.
        if let Some(cand_job) = basis.candidate_job {
            if self.filter_state.current_candidate != Some(cand_job)
                || self.filter_state.current_generation != basis.generation
            {
                return false;
            }
        }
        if let Some(active) = &basis.active_filter {
            if RecordRead::of(&active.record, self.records.get(&active.record)) != *active {
                return false;
            }
        }
        for read in &basis.reads {
            if RecordRead::of(&read.record, self.records.get(&read.record)) != *read {
                return false;
            }
        }
        if let Some((gen, orbit)) = basis.working_orbit {
            if self.filter_state.working_orbit_gen != gen || self.working_orbit() != orbit {
                return false;
            }
        }
        if let Some((gen, piece)) = basis.selected_piece {
            if self.filter_state.selected_piece_gen != gen || self.filter_state.selected_piece != piece {
                return false;
            }
        }
        if let Some((prot_rev, prot_digest)) = &basis.protection {
            if self.revision.protection != *prot_rev || self.protected_orbits_digest() != *prot_digest {
                return false;
            }
        }
        if let Some(expected_preview) = &basis.open_preview {
            let (now_preview, _) = self.current_open_preview();
            if now_preview != *expected_preview {
                return false;
            }
        }
        true
    }

    /// KN0.9 + A3 rule 12 freshness check.
    pub(super) fn filter_preview_is_fresh(&self, f: &FilterPreview) -> bool {
        let reads = f.resolved.reads.iter().map(|read| RecordRead::of(&read.record, self.records.get(&read.record)));
        let now = ResolvedFilter { source: f.resolved.source.clone(), reads: reads.collect() };
        self.filter_deps(&now.digest()) == f.deps && self.filter_basis_matches(&f.basis)
    }

    /// Row-specific admission checks for `filter.edit`, `filter.preset`, `filter.load`, `filter.save`, and
    /// `filter.preview` (A2 rule 7, A3 rules 9–11). Called before `admit_program` allocates a job.
    pub(super) fn admit_filter_row(&self, row: &Row, args: &BTreeMap<String, Value>) -> Result<(), Error> {
        match row.id.as_str() {
            FILTER_EDIT_ROW => {
                let _ = self.prepare_edit_write(args)?;
                Ok(())
            }
            FILTER_PRESET_ROW => {
                let _ = self.prepare_preset_write(args)?;
                Ok(())
            }
            FILTER_LOAD_ROW => {
                let _ = self.prepare_load_write(args)?;
                Ok(())
            }
            FILTER_SAVE_ROW => {
                let _ = self.prepare_save_write(args)?;
                Ok(())
            }
            FILTER_PREVIEW_ROW => {
                let _ = self.capture_preview(0, args)?;
                Ok(())
            }
            _ => Ok(()),
        }
    }

    /// Captures the immutable request or write payload alongside the newly allocated job ID before the job is queued.
    pub(super) fn capture_filter_job(&mut self, job: u64, row: &Row, args: &BTreeMap<String, Value>) -> Result<(), Error> {
        match row.id.as_str() {
            FILTER_EDIT_ROW => {
                let write = self.prepare_edit_write(args)?;
                self.filter_state.pending_writes.insert(job, write);
            }
            FILTER_PRESET_ROW => {
                let write = self.prepare_preset_write(args)?;
                self.filter_state.pending_writes.insert(job, write);
            }
            FILTER_LOAD_ROW => {
                let write = self.prepare_load_write(args)?;
                self.filter_state.pending_writes.insert(job, write);
            }
            FILTER_SAVE_ROW => {
                let write = self.prepare_save_write(args)?;
                self.filter_state.save_replace_approval = None;
                self.filter_state.pending_writes.insert(job, write);
            }
            FILTER_PREVIEW_ROW => {
                let captured = self.capture_preview(job, args)?;
                self.filter_state.pending_previews.insert(job, captured);
            }
            _ => {}
        }
        Ok(())
    }

    fn prepare_edit_write(&self, args: &BTreeMap<String, Value>) -> Result<PendingFilterWrite, Error> {
        let source = args
            .get("predicate")
            .ok_or_else(|| Error::new(code::ARGUMENT_FORM, "`filter.edit` requires `predicate`"))?;
        let resolved = self.resolve_filter_source(source)?;
        let draft = if let Some((_, candidate)) = resolved.candidate {
            let def = match candidate.kind {
                FilterKind::Query => StoredFilter::query(candidate.model, candidate.rules, candidate.bindings),
                FilterKind::Identity | FilterKind::Position => {
                    // Unfrozen candidate staged for preview (`pre_frozen: false`, distinct from loaded empty frozen set).
                    StoredFilter::frozen(
                        candidate.model,
                        candidate.kind,
                        candidate.rules,
                        candidate.bindings,
                        Vec::new(),
                        self.revision.clone(),
                    )
                    .map_err(StoredFilterError::into_command_error)?
                }
            };
            DraftFilter { definition: def, composition: candidate.composition, pre_frozen: false }
        } else if let Some(draft) = resolved.draft {
            draft
        } else if let Some((cell, layer_idx)) = resolved.legacy_layer {
            DraftFilter {
                definition: StoredFilter::from_legacy_layer(&self.revision.identity, cell, layer_idx),
                composition: FilterComposition::Replace,
                pre_frozen: false,
            }
        } else {
            return Err(Error::new(
                code::NAMED_OBJECT_INVALID,
                "`filter.edit` requires a prepared or validated filter definition",
            ));
        };
        Ok(PendingFilterWrite::Edit { source: source.clone(), draft })
    }

    fn prepare_preset_write(&self, args: &BTreeMap<String, Value>) -> Result<PendingFilterWrite, Error> {
        let preset = args
            .get("preset")
            .and_then(preset_id)
            .ok_or_else(|| Error::new(code::ARGUMENT_FORM, "unknown filter preset"))?;
        let raw_object = args
            .get("object")
            .ok_or_else(|| Error::new(code::ARGUMENT_FORM, "`filter.preset` requires `object`"))?;
        let reference = CanonicalObjectRef::from_json(raw_object)?;
        if let Some(model) = &reference.model {
            if model != &self.revision.identity {
                return Err(Error::new(
                    c600_kernel::codes::IDENTITY_MISMATCH,
                    "the preset object belongs to another model",
                ));
            }
        }
        let Object::Orbit(orbit) = reference.object else {
            return Err(Error::new(
                code::NAMED_OBJECT_INVALID,
                format!("preset `{preset}` requires an explicit orbit object"),
            ));
        };
        if orbit >= ORBITS {
            return Err(Error::new(
                code::NAMED_OBJECT_INVALID,
                format!("orbit {orbit} is out of range"),
            ));
        }
        let orbit_text = format!("O{orbit:02}");
        let expression = match preset {
            "orbit" => orbit_text,
            "unsolved-in-orbit" => format!("{orbit_text} & unsolved"),
            "orientation-wrong-in-orbit" => format!("{orbit_text} & orientation_wrong"),
            _ => unreachable!("preset_id restricts to known presets"),
        };
        let canonical = if let Ok(names) = self.names_table_for_filter() {
            names.read_filter(&expression, None).map_err(filter_refusal_error)?.text().to_owned()
        } else {
            expression
        };
        let definition = StoredFilter::query(
            self.revision.identity.clone(),
            vec![FilterRule::work(canonical)],
            vec![FilterBinding::Orbit(orbit as u64)],
        );
        Ok(PendingFilterWrite::Preset {
            draft: DraftFilter { definition, composition: FilterComposition::Replace, pre_frozen: false },
        })
    }

    fn prepare_load_write(&self, args: &BTreeMap<String, Value>) -> Result<PendingFilterWrite, Error> {
        let raw = args
            .get("filter")
            .ok_or_else(|| Error::new(code::ARGUMENT_FORM, "`filter.load` requires `filter`"))?;
        let Some((name, version, expected_digest)) = saved_filter_ref(raw) else {
            return Err(Error::new(code::ARGUMENT_FORM, "`filter` is not a valid SavedFilterRef"));
        };
        let record_name = saved_filter_record(name);
        let Some(entry) = self.records.get(&record_name) else {
            return Err(Error::new(
                code::NAMED_OBJECT_INVALID,
                format!("no saved filter named `{name}`"),
            ));
        };
        let Some(value) = &entry.value else {
            return Err(Error::new(
                code::NAMED_OBJECT_INVALID,
                format!("saved filter `{name}` has no value"),
            ));
        };
        let saved = SavedFilter::from_record(name, &self.revision.identity, &value.payload)
            .map_err(StoredFilterError::into_command_error)?;
        if entry.version != version || saved.digest() != expected_digest {
            return Err(Error::new(
                code::REVISION_CHANGED,
                format!("saved filter `{name}` version or digest no longer matches"),
            ));
        }
        if let Ok(names) = self.names_table_for_filter() {
            saved
                .definition
                .validate_semantics(names)
                .map_err(StoredFilterError::into_command_error)?;
        }
        let pre_frozen = saved.definition.kind != FilterKind::Query;
        Ok(PendingFilterWrite::Load {
            saved_ref: SavedFilterRef {
                name: name.to_owned(),
                version,
                digest: expected_digest.to_owned(),
            },
            draft: DraftFilter {
                definition: saved.definition,
                composition: FilterComposition::Replace,
                pre_frozen,
            },
        })
    }

    fn prepare_save_write(&self, args: &BTreeMap<String, Value>) -> Result<PendingFilterWrite, Error> {
        let name = args
            .get("name")
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| Error::new(code::ARGUMENT_FORM, "`filter.save` requires a nonempty exact `name`"))?;
        let raw_predicate = args
            .get("predicate")
            .ok_or_else(|| Error::new(code::ARGUMENT_FORM, "`filter.save` requires `predicate`"))?;
        let _ = self.resolve_applied_filter_ref(raw_predicate)?;
        let predicate = FilterRef::from_json(raw_predicate)
            .ok_or_else(|| Error::new(code::ARGUMENT_FORM, "`predicate` is not a FilterRef"))?;
        let record_name = saved_filter_record(name);
        let authorized_existing = if self.record(&record_name).is_some() {
            let Some(approval) = self
                .filter_state
                .save_replace_approval
                .as_ref()
                .filter(|a| a.predicate == predicate && a.name == name)
            else {
                return Err(Error::new(
                    code::SAVED_SET_EXISTS,
                    format!("a saved filter is already named `{name}`; replacement requires explicit approval"),
                ));
            };
            let current = self.saved_filter_ref(name);
            if current.as_ref() != Some(&approval.existing) {
                return Err(Error::new(
                    code::REVISION_CHANGED,
                    format!("saved filter `{name}` changed after replacement approval was granted"),
                ));
            }
            Some(approval.existing.clone())
        } else {
            None
        };
        let definition = self
            .applied_filter()
            .map_err(StoredFilterError::into_command_error)?
            .ok_or_else(|| {
                Error::new(code::NAMED_OBJECT_INVALID, "`filter.save` requires a currently applied filter")
            })?;
        Ok(PendingFilterWrite::Save {
            predicate,
            name: name.to_owned(),
            authorized_existing,
            saved: SavedFilter { name: name.to_owned(), definition },
        })
    }

    /// Captures the full immutable [`FilterPreviewRequest`] and [`FilterPreviewBasis`] at `filter.preview` admission
    /// (A3 rules 9–11, P5-02, P5-06, P5-07, P5-08, P5-09, P5-10, P5-12, P5-14), before any worker or evaluator runs.
    fn capture_preview(&self, job: u64, args: &BTreeMap<String, Value>) -> Result<PendingFilterPreview, Error> {
        let source = args
            .get("predicate")
            .ok_or_else(|| Error::new(code::ARGUMENT_FORM, "`filter.preview` requires `predicate`"))?;
        let resolved_source = self.resolve_filter_source(source)?;

        // P5-12: no production mock-predicate bypass — an unrecognized predicate has no preview.
        if resolved_source.candidate.is_none()
            && resolved_source.draft.is_none()
            && resolved_source.legacy_layer.is_none()
        {
            return Err(Error::new(
                code::NAMED_OBJECT_INVALID,
                "the predicate carries no validated filter definition",
            ));
        }

        // P5-06 & P5-09: always capture `filter.apply` RecordRead (including its absent version) and preserve
        // `Unavailable` as a distinct state (never converting failed decode to `None`).
        let active_read = RecordRead::of(FILTER_APPLY_RECORD, self.records.get(FILTER_APPLY_RECORD));
        let active_state = self.applied_filter_state();

        let (
            kind,
            composition,
            rules,
            bindings,
            generation,
            candidate_job,
            staged_frozen,
            mut deps,
            staged_stored_named,
            legacy_layer,
        ) = if let Some((cand_job, candidate)) = resolved_source.candidate {
            (
                candidate.kind,
                candidate.composition,
                candidate.rules,
                candidate.bindings,
                candidate.generation,
                Some(cand_job),
                None,
                candidate.deps,
                None,
                None,
            )
        } else if let Some(draft) = resolved_source.draft {
            if draft.pre_frozen {
                // P5-02: loaded frozen definition evaluates its stored members directly and NEVER re-evaluates rules.
                let mut deps = FilterAtomDeps::default();
                if draft.definition.kind == FilterKind::Identity {
                    deps.state = true;
                }
                (
                    draft.definition.kind,
                    draft.composition,
                    draft.definition.rules.clone(),
                    draft.definition.bindings.clone(),
                    0,
                    None,
                    Some(draft.definition),
                    deps,
                    None,
                    None,
                )
            } else {
                let mut deps = FilterAtomDeps::default();
                if let Ok(names) = self.names_table_for_filter() {
                    for rule in &draft.definition.rules {
                        let parsed = names.read_filter(&rule.text, None).map_err(filter_refusal_error)?;
                        deps.merge_filter(&parsed);
                    }
                } else if draft.definition.as_layer_predicate().is_none() {
                    return Err(Error::new(
                        code::ROW_NOT_BUILT,
                        "filter preview needs an exact model context (`set_filter_context`, `pin_menu`, or `set_filter_evaluator`)",
                    ));
                }
                let stored_named = if draft.definition.kind == FilterKind::Query
                    && draft.definition.bindings.iter().any(|b| matches!(b, FilterBinding::Named { .. }))
                {
                    Some(draft.definition.clone())
                } else {
                    None
                };
                (
                    draft.definition.kind,
                    draft.composition,
                    draft.definition.rules,
                    draft.definition.bindings,
                    0,
                    None,
                    None,
                    deps,
                    stored_named,
                    None,
                )
            }
        } else if let Some((cell, layer_idx)) = resolved_source.legacy_layer {
            let def = StoredFilter::from_legacy_layer(&self.revision.identity, cell, layer_idx);
            (
                FilterKind::Query,
                FilterComposition::Replace,
                def.rules,
                def.bindings,
                0,
                None,
                None,
                FilterAtomDeps::default(),
                None,
                Some((cell, layer_idx)),
            )
        } else {
            unreachable!("handled above")
        };

        if composition != FilterComposition::Replace && matches!(active_state, AppliedFilterState::Unavailable(_)) {
            return Err(Error::new(
                code::NAMED_OBJECT_INVALID,
                "cannot compose with an unavailable or legacy applied filter",
            ));
        }

        let active_def = match &active_state {
            AppliedFilterState::Active(def) => Some(def),
            AppliedFilterState::None | AppliedFilterState::Unavailable(_) => None,
        };

        // If an active query filter exists, collect its atom deps and set references too (needed for diff counts and
        // non-Replace composition).
        if let Some(active) = active_def {
            if active.kind == FilterKind::Query {
                if let Ok(names) = self.names_table_for_filter() {
                    for rule in &active.rules {
                        let parsed = names.read_filter(&rule.text, None).map_err(filter_refusal_error)?;
                        deps.merge_filter(&parsed);
                    }
                }
            } else if active.kind == FilterKind::Identity {
                deps.state = true;
            }
        }

        // Resolve named sets and saved query sets transitively via iterative bounded traversal (P5-08, P5-14).
        let initial_sets = deps.sets.clone();
        let graph = self.resolve_named_sets_iterative(&initial_sets, &mut deps)?;

        // P5-08: if previewing a loaded query draft with stored Named bindings, verify none changed silently.
        if let Some(loaded_query) = &staged_stored_named {
            // Check only bindings reachable from `loaded_query`'s own direct sets.
            let mut loaded_deps = FilterAtomDeps::default();
            if let Ok(names) = self.names_table_for_filter() {
                for rule in &loaded_query.rules {
                    let parsed = names.read_filter(&rule.text, None).map_err(filter_refusal_error)?;
                    loaded_deps.merge_filter(&parsed);
                }
            }
            let loaded_initial = loaded_deps.sets.clone();
            let loaded_graph = self.resolve_named_sets_iterative(&loaded_initial, &mut loaded_deps)?;
            validate_stored_named_bindings(loaded_query, &loaded_graph.bindings)
                .map_err(|detail| Error::new(code::NAMED_OBJECT_INVALID, detail))?;
        }

        if deps.working_orbit && self.working_orbit().is_none() {
            return Err(Error::new(
                code::NAMED_OBJECT_INVALID,
                "the filter uses `active` or `buffer` and no working orbit is set",
            ));
        }

        // Combine predicate reads with transitive set/query reads (sorted, deduplicated).
        let mut all_reads_map: BTreeMap<String, RecordRead> = BTreeMap::new();
        for read in &resolved_source.resolved.reads {
            all_reads_map.insert(read.record.clone(), read.clone());
        }
        for (name, read) in graph.reads {
            all_reads_map.insert(name, read);
        }
        let all_reads: Vec<RecordRead> = all_reads_map.into_values().collect();

        // Capture dynamic atom values & generations.
        let need_working = deps.working_orbit || self.filter_state.display_policy.show_reference_buffers;
        let working_basis = need_working.then_some((self.filter_state.working_orbit_gen, self.working_orbit()));
        let selected_basis =
            deps.selected.then_some((self.filter_state.selected_piece_gen, self.filter_state.selected_piece));
        let protection_basis =
            deps.protected.then_some((self.revision.protection, self.protected_orbits_digest()));
        let (preview_basis, preview_positions) = if deps.preview {
            let (open, positions) = self.current_open_preview();
            (Some(open), positions)
        } else {
            (None, Vec::new())
        };

        // P5-06: always capture `active_filter: Some(active_read)` (including absent version) on EVERY route.
        let basis = FilterPreviewBasis {
            session: self.revision.session.clone(),
            epoch: self.revision.epoch,
            model: self.revision.identity.clone(),
            mode: self.revision.mode,
            state: self.revision.state,
            state_digest: self.state_digest().to_owned(),
            generation,
            candidate_job,
            active_filter: Some(active_read),
            reads: all_reads,
            deps,
            working_orbit: working_basis,
            selected_piece: selected_basis,
            protection: protection_basis,
            open_preview: preview_basis,
            display_policy: self.filter_state.display_policy,
        };

        // P5-10: one canonical composition function for both preview evaluation and durable publication.
        let names_opt = self.names_table_for_filter().ok();
        let can_compose_rules = staged_frozen.is_none()
            && (composition == FilterComposition::Replace
                || active_def.is_none()
                || active_def.is_some_and(|a| a.kind == FilterKind::Query));

        let composed_rules = if can_compose_rules {
            Some(compose_filter_rules(names_opt, active_def, &rules, composition)?)
        } else if kind == FilterKind::Query {
            // Query over frozen active without Replace is refused by compose_filter_rules.
            Some(compose_filter_rules(names_opt, active_def, &rules, composition)?)
        } else {
            None
        };

        // Build durable Query definition with full canonical object & transitive Named bindings (P5-08, P5-11).
        let query_definition = if kind == FilterKind::Query {
            let final_rules = composed_rules.clone().expect("query always has composed_rules");
            let mut merged_bindings: Vec<FilterBinding> = Vec::new();
            let mut query_direct_sets = Vec::new();
            if let Some(names) = names_opt {
                for rule in &final_rules {
                    let parsed = names.read_filter(&rule.text, None).map_err(filter_refusal_error)?;
                    for obj in parsed.bound_objects() {
                        if let Some(b) = FilterBinding::from_object(obj) {
                            merged_bindings.push(b);
                        }
                    }
                    for s in parsed.set_names() {
                        query_direct_sets.push(s.to_owned());
                    }
                }
            } else {
                // Without Names (e.g. legacy `structure.layer` or preset), keep exact object bindings.
                for b in &bindings {
                    if b.is_object() {
                        merged_bindings.push(b.clone());
                    }
                }
                if composition != FilterComposition::Replace {
                    if let Some(active) = active_def {
                        for b in &active.bindings {
                            if b.is_object() {
                                merged_bindings.push(b.clone());
                            }
                        }
                    }
                }
            }
            query_direct_sets.sort();
            query_direct_sets.dedup();
            if !query_direct_sets.is_empty() {
                let mut tmp_deps = FilterAtomDeps::default();
                let final_graph = self.resolve_named_sets_iterative(&query_direct_sets, &mut tmp_deps)?;
                for binding in final_graph.bindings.into_values() {
                    merged_bindings.push(binding);
                }
            }
            merged_bindings.sort();
            merged_bindings.dedup();
            if merged_bindings.len() > MAX_FILTER_BINDINGS {
                return Err(Error::new(
                    code::NAMED_OBJECT_INVALID,
                    format!("composed filter exceeds binding limit {MAX_FILTER_BINDINGS}"),
                ));
            }
            Some(StoredFilter::query(self.revision.identity.clone(), final_rules, merged_bindings))
        } else {
            None
        };

        // P5-04: derive unforgeable per-opening request token covering opening, job, basis, and definition.
        let def_digest = digest(&json::object([
            ("bindings", Value::Array(bindings.iter().map(FilterBinding::to_json).collect())),
            ("composition", Value::String(composition.as_str().to_owned())),
            ("kind", Value::String(kind.as_str().to_owned())),
            ("rules", Value::Array(rules.iter().map(FilterRule::to_json).collect())),
            ("staged_frozen", staged_frozen.as_ref().map_or(Value::Null, StoredFilter::to_payload)),
        ]));
        let request_token = FilterRequestToken::new(sha256_hex(
            format!(
                "{}:{}:{}:{}",
                self.filter_state.opening_token,
                job,
                basis.digest(),
                def_digest
            )
            .as_bytes(),
        ));

        let request = FilterPreviewRequest {
            job,
            request_token: request_token.clone(),
            basis: basis.clone(),
            revision: self.revision.clone(),
            snapshot: self.current.clone(),
            kind,
            composition,
            rules,
            bindings,
            staged_frozen,
            composed_rules,
            active_state,
            working_orbit: self.working_orbit(),
            selected_piece: self.filter_state.selected_piece,
            protected_orbits: self.protected.orbits().to_vec(),
            preview_positions,
            sets: graph.sets,
            query_eval_order: graph.query_eval_order,
        };

        Ok(PendingFilterPreview {
            request_token,
            resolved: resolved_source.resolved,
            basis,
            request,
            query_definition,
            legacy_layer,
        })
    }

    /// Checks all stored `FilterBinding::Named` dependencies of a durable `Query` against live records (P5-08).
    fn verify_stored_query_dependencies(&self, stored: &StoredFilter) -> Result<(), String> {
        let mut stored_named: BTreeMap<&str, (&FilterSetProvider, &FilterKind, &str, u64)> = BTreeMap::new();
        for binding in &stored.bindings {
            if let FilterBinding::Named { name, provider, kind, digest, version } = binding {
                if stored_named.insert(name.as_str(), (provider, kind, digest.as_str(), *version)).is_some() {
                    return Err(format!("duplicate named binding `{name}`"));
                }
            }
        }
        // If `Names` is available, perform full transitive graph resolution and exact binding comparison.
        if let Ok(names) = self.names_table_for_filter() {
            let mut deps = FilterAtomDeps::default();
            for rule in &stored.rules {
                let parsed = names.read_filter(&rule.text, None).map_err(|e| e.to_string())?;
                deps.merge_filter(&parsed);
            }
            let initial = deps.sets.clone();
            let graph = self
                .resolve_named_sets_iterative(&initial, &mut deps)
                .map_err(|e| e.detail)?;
            validate_stored_named_bindings(stored, &graph.bindings)?;
            return Ok(());
        }
        // Without `Names`, still verify every stored `Named` binding directly against current workspace records!
        for (name, (provider, kind, expected_digest, expected_version)) in stored_named {
            let set_key = saved_set_record(name);
            let query_key = saved_filter_record(name);
            let set_entry = self.records.get(&set_key).filter(|e| e.value.is_some());
            let query_entry = self.records.get(&query_key).filter(|e| e.value.is_some());
            match (set_entry, query_entry) {
                (Some(_), Some(_)) => {
                    return Err(format!("named dependency `{name}` is now ambiguous between saved set and saved filter"));
                }
                (None, None) => {
                    return Err(format!("named dependency `{name}` no longer exists"));
                }
                (Some(entry), None) => {
                    if *provider != FilterSetProvider::SavedSet {
                        return Err(format!("named dependency `{name}` changed provider to saved_set"));
                    }
                    let val = entry.value.as_ref().expect("present");
                    let decoded = SavedSet::from_record(name, &self.revision.identity, &val.payload)
                        .map_err(|e| e.detail)?;
                    let actual_kind = if decoded.set.kind == "identity" {
                        FilterKind::Identity
                    } else {
                        FilterKind::Position
                    };
                    let actual_digest = decoded.set.digest(&self.revision.identity);
                    if actual_kind != *kind || actual_digest != expected_digest || entry.version != expected_version {
                        return Err(format!("named set `{name}` changed kind, definition or version"));
                    }
                }
                (None, Some(entry)) => {
                    if *provider != FilterSetProvider::SavedFilter {
                        return Err(format!("named dependency `{name}` changed provider to saved_filter"));
                    }
                    let val = entry.value.as_ref().expect("present");
                    let saved = SavedFilter::from_record(name, &self.revision.identity, &val.payload)
                        .map_err(|e| e.to_string())?;
                    if saved.definition.kind != *kind
                        || saved.digest() != expected_digest
                        || entry.version != expected_version
                    {
                        return Err(format!("saved filter `{name}` changed kind, definition or version"));
                    }
                }
            }
        }
        Ok(())
    }

    /// Iterative, depth- and node-bounded transitive resolution of named sets and saved queries (P5-08, P5-14).
    fn resolve_named_sets_iterative(
        &self,
        initial: &[String],
        deps: &mut FilterAtomDeps,
    ) -> Result<ResolvedNamedGraph, Error> {
        struct Frame {
            name: String,
            depth: usize,
            children: Vec<String>,
            next_child: usize,
            rules: Vec<FilterRule>,
            stored_def: StoredFilter,
        }

        let mut resolved_sets: BTreeMap<String, ResolvedSetInput> = BTreeMap::new();
        let mut query_eval_order: Vec<String> = Vec::new();
        let mut set_reads: BTreeMap<String, RecordRead> = BTreeMap::new();
        let mut named_bindings: BTreeMap<String, FilterBinding> = BTreeMap::new();
        let mut visited: BTreeSet<String> = BTreeSet::new();
        let mut in_stack: BTreeSet<String> = BTreeSet::new();
        let mut stack: Vec<Frame> = Vec::new();
        let mut discovered_nodes: BTreeSet<String> = BTreeSet::new();

        let push_node = |name: &str,
                             depth: usize,
                             deps: &mut FilterAtomDeps,
                             resolved_sets: &mut BTreeMap<String, ResolvedSetInput>,
                             set_reads: &mut BTreeMap<String, RecordRead>,
                             named_bindings: &mut BTreeMap<String, FilterBinding>,
                             visited: &mut BTreeSet<String>,
                             in_stack: &mut BTreeSet<String>,
                             stack: &mut Vec<Frame>,
                             discovered_nodes: &mut BTreeSet<String>|
         -> Result<(), Error> {
            if in_stack.contains(name) {
                return Err(Error::new(
                    code::NAMED_OBJECT_INVALID,
                    format!("dependency cycle while resolving saved query `{name}`"),
                ));
            }
            if depth > MAX_FILTER_CHAIN_DEPTH {
                return Err(Error::new(
                    code::NAMED_OBJECT_INVALID,
                    format!("named query dependency chain exceeds maximum depth {MAX_FILTER_CHAIN_DEPTH}"),
                ));
            }
            if visited.contains(name) {
                return Ok(());
            }
            if discovered_nodes.insert(name.to_owned()) && discovered_nodes.len() > MAX_FILTER_GRAPH_NODES {
                return Err(Error::new(
                    code::NAMED_OBJECT_INVALID,
                    format!("named filter dependency graph exceeds limit {MAX_FILTER_GRAPH_NODES}"),
                ));
            }

            let set_key = saved_set_record(name);
            let query_key = saved_filter_record(name);
            set_reads
                .entry(set_key.clone())
                .or_insert_with(|| RecordRead::of(&set_key, self.records.get(&set_key)));
            set_reads
                .entry(query_key.clone())
                .or_insert_with(|| RecordRead::of(&query_key, self.records.get(&query_key)));

            let set_entry = self.records.get(&set_key).filter(|e| e.value.is_some());
            let query_entry = self.records.get(&query_key).filter(|e| e.value.is_some());

            match (set_entry, query_entry) {
                (Some(_), Some(_)) => Err(Error::new(
                    code::NAMED_OBJECT_INVALID,
                    format!("set name `{name}` is ambiguous between a saved set and a saved filter"),
                )),
                (None, None) => Err(Error::new(
                    code::NAMED_OBJECT_INVALID,
                    format!("no saved set or saved query is named `{name}`"),
                )),
                (Some(entry), None) => {
                    let value = entry.value.as_ref().expect("present");
                    let stored = SavedSet::from_record(name, &self.revision.identity, &value.payload)?;
                    let set_digest = stored.set.digest(&self.revision.identity);
                    let kind = if stored.set.kind == "identity" {
                        deps.state = true;
                        let members: Vec<usize> = stored.set.members.into_iter().map(|m| m as usize).collect();
                        resolved_sets.insert(name.to_owned(), ResolvedSetInput::FrozenPieces(members));
                        FilterKind::Identity
                    } else {
                        let members: Vec<usize> = stored.set.members.into_iter().map(|m| m as usize).collect();
                        resolved_sets.insert(name.to_owned(), ResolvedSetInput::FrozenPositions(members));
                        FilterKind::Position
                    };
                    named_bindings.insert(
                        name.to_owned(),
                        FilterBinding::Named {
                            name: name.to_owned(),
                            provider: FilterSetProvider::SavedSet,
                            kind,
                            digest: set_digest,
                            version: entry.version,
                        },
                    );
                    visited.insert(name.to_owned());
                    Ok(())
                }
                (None, Some(entry)) => {
                    let value = entry.value.as_ref().expect("present");
                    let saved = SavedFilter::from_record(name, &self.revision.identity, &value.payload)
                        .map_err(StoredFilterError::into_command_error)?;
                    let saved_digest = saved.digest();
                    named_bindings.insert(
                        name.to_owned(),
                        FilterBinding::Named {
                            name: name.to_owned(),
                            provider: FilterSetProvider::SavedFilter,
                            kind: saved.definition.kind,
                            digest: saved_digest,
                            version: entry.version,
                        },
                    );
                    match saved.definition.kind {
                        FilterKind::Identity => {
                            let members: Vec<usize> =
                                saved.definition.members.unwrap_or_default().into_iter().map(|m| m as usize).collect();
                            deps.state = true;
                            resolved_sets.insert(name.to_owned(), ResolvedSetInput::FrozenPieces(members));
                            visited.insert(name.to_owned());
                            Ok(())
                        }
                        FilterKind::Position => {
                            let members: Vec<usize> =
                                saved.definition.members.unwrap_or_default().into_iter().map(|m| m as usize).collect();
                            resolved_sets.insert(name.to_owned(), ResolvedSetInput::FrozenPositions(members));
                            visited.insert(name.to_owned());
                            Ok(())
                        }
                        FilterKind::Query => {
                            let mut children = Vec::new();
                            {
                                let names = self.names_table_for_filter()?;
                                saved
                                    .definition
                                    .validate_semantics(names)
                                    .map_err(StoredFilterError::into_command_error)?;
                                for rule in &saved.definition.rules {
                                    let parsed = names.read_filter(&rule.text, None).map_err(filter_refusal_error)?;
                                    deps.merge_filter(&parsed);
                                    for child in parsed.set_names() {
                                        children.push(child.to_owned());
                                    }
                                }
                            }
                            children.sort();
                            children.dedup();
                            in_stack.insert(name.to_owned());
                            let rules = saved.definition.rules.clone();
                            stack.push(Frame {
                                name: name.to_owned(),
                                depth,
                                children,
                                next_child: 0,
                                rules,
                                stored_def: saved.definition,
                            });
                            Ok(())
                        }
                    }
                }
            }
        };

        for root in initial {
            push_node(
                root,
                1,
                deps,
                &mut resolved_sets,
                &mut set_reads,
                &mut named_bindings,
                &mut visited,
                &mut in_stack,
                &mut stack,
                &mut discovered_nodes,
            )?;
            while let Some(top) = stack.last_mut() {
                if top.next_child < top.children.len() {
                    let child = top.children[top.next_child].clone();
                    let next_depth = top.depth + 1;
                    top.next_child += 1;
                    push_node(
                        &child,
                        next_depth,
                        deps,
                        &mut resolved_sets,
                        &mut set_reads,
                        &mut named_bindings,
                        &mut visited,
                        &mut in_stack,
                        &mut stack,
                        &mut discovered_nodes,
                    )?;
                } else {
                    let finished = stack.pop().expect("nonempty");
                    in_stack.remove(&finished.name);
                    // P5-08: validate that every named dependency recorded in this saved query still matches
                    // its current provider, kind, digest and version before accepting it.
                    for binding in &finished.stored_def.bindings {
                        if let FilterBinding::Named { name: dep_name, .. } = binding {
                            if named_bindings.get(dep_name) != Some(binding) {
                                return Err(Error::new(
                                    code::NAMED_OBJECT_INVALID,
                                    format!(
                                        "saved query `{}` depends on `{dep_name}`, whose provider, kind, definition or version has changed",
                                        finished.name
                                    ),
                                ));
                            }
                        }
                    }
                    visited.insert(finished.name.clone());
                    query_eval_order.push(finished.name.clone());
                    resolved_sets.insert(finished.name, ResolvedSetInput::Query { rules: finished.rules });
                }
            }
        }

        Ok(ResolvedNamedGraph {
            sets: resolved_sets,
            query_eval_order,
            reads: set_reads,
            bindings: named_bindings,
        })
    }

    /// Completes a `filter.preview` job, verifying the captured basis and checked evaluation result before retaining
    /// the preview (A3 rule 12, P5-02, P5-03, P5-04).
    pub(super) fn complete_filter_preview(
        &mut self,
        program: &ProgramJob,
        output: &crate::JobOutput,
        result: ResultRef,
    ) -> Status {
        let Some(pending) = self.filter_state.pending_previews.remove(&program.job) else {
            return Status::Failed(Error::new(
                code::STALE_FILTER_PREVIEW,
                "the filter preview's captured request was retired",
            ));
        };
        let eval = self
            .filter_state
            .incoming_evaluation
            .take()
            .filter(|(job, eval)| *job == program.job && *eval.token() == pending.request_token)
            .map(|(_, eval)| eval);

        // Recheck captured basis at completion (A3 rule 12, P5-05, P5-06, P5-07).
        let predicate_still_valid = self
            .resolve_filter_source(&pending.resolved.source)
            .is_ok_and(|now| now.resolved == pending.resolved);
        let basis_still_fresh = self.filter_basis_matches(&pending.basis) && predicate_still_valid;
        if !basis_still_fresh {
            return Status::Failed(Error::new(
                code::STALE_FILTER_PREVIEW,
                "a filter preview dependency changed while the count was running",
            ));
        }

        // P5-03: require a real checked count result tied to this request, OR for the pinned `.6cs` legacy
        // `structure.layer` entry, validate its published view against `CommandLayer::layer_counts`.
        let (counts, frozen_members) = if let Some(eval) = eval {
            (eval.counts, eval.frozen_members)
        } else if let Some((cell, layer_idx)) = pending.legacy_layer {
            if !output.records.is_empty() || output.views.len() != 1 {
                return Status::Failed(Error::new(
                    code::NAMED_OBJECT_INVALID,
                    "legacy layer filter preview must publish its exact layer counts view",
                ));
            }
            let Some((v_cell, v_layer, v_pieces, v_slots)) = decode_legacy_layer_counts_view(&output.views[0]) else {
                return Status::Failed(Error::new(
                    code::NAMED_OBJECT_INVALID,
                    "malformed legacy layer counts view",
                ));
            };
            let Ok(expected) = self.layer_counts(i64::from(cell), i64::from(layer_idx)) else {
                return Status::Failed(Error::new(
                    code::RETAINED_TOOL_NEEDS_JUMBLE_OFF,
                    "cannot validate legacy layer counts in current mode",
                ));
            };
            if v_cell != cell || v_layer != layer_idx || v_pieces != expected.pieces || v_slots != expected.slots {
                return Status::Failed(Error::new(
                    code::NAMED_OBJECT_INVALID,
                    "legacy layer counts view does not match the captured cell and layer",
                ));
            }
            let matched = CountPair { pieces: v_pieces, slots: v_slots };
            let (added, removed) = match pending.request.active_state {
                AppliedFilterState::None => (
                    Some(CountPair::default()),
                    Some(CountPair {
                        pieces: PIECES.saturating_sub(v_pieces),
                        slots: c600_jumble::model::NS.saturating_sub(v_slots),
                    }),
                ),
                AppliedFilterState::Active(_) | AppliedFilterState::Unavailable(_) => (None, None),
            };
            let counts = FilterCounts {
                matched,
                work: matched,
                visible: matched,
                added,
                removed,
                reference_only: CountPair::default(),
                mandatory_overlays: CountPair::default(),
            };
            (counts, None)
        } else {
            return Status::Failed(Error::new(
                code::NAMED_OBJECT_INVALID,
                "filter preview completed without a checked evaluation result",
            ));
        };

        // Finalize the checked durable definition (preserving loaded frozen definitions verbatim for P5-02).
        let req = &pending.request;
        let definition = if let (Some(frozen), FilterComposition::Replace) = (&req.staged_frozen, req.composition) {
            Some(frozen.clone())
        } else if let Some(def) = &pending.query_definition {
            Some(def.clone())
        } else if req.kind != FilterKind::Query {
            let Some(members) = frozen_members else {
                return Status::Failed(Error::new(
                    code::NAMED_OBJECT_INVALID,
                    "frozen filter preview completed without exact captured member IDs",
                ));
            };
            let mut frozen_bindings: Vec<FilterBinding> =
                req.bindings.iter().filter(|b| b.is_object()).cloned().collect();
            frozen_bindings.sort();
            frozen_bindings.dedup();
            match StoredFilter::frozen(
                req.basis.model.clone(),
                req.kind,
                req.rules.clone(),
                frozen_bindings,
                members,
                req.revision.clone(),
            ) {
                Ok(def) => Some(def),
                Err(err) => return Status::Failed(err.into_command_error()),
            }
        } else {
            return Status::Failed(Error::new(
                code::NAMED_OBJECT_INVALID,
                "filter preview produced no validated durable definition",
            ));
        };

        let deps = FilterPreviewDeps {
            epoch: program.revision.epoch,
            identity: program.revision.identity.clone(),
            mode: program.revision.mode,
            state: program.revision.state,
            filter: pending.resolved.digest(),
        };
        let stale: Vec<u64> =
            self.filters.iter().filter(|(_, f)| !self.filter_preview_is_fresh(f)).map(|(&job, _)| job).collect();
        for job in stale {
            self.filters.remove(&job);
        }
        self.filters.insert(
            program.job,
            FilterPreview {
                job: program.job,
                result: result.clone(),
                deps,
                resolved: pending.resolved,
                basis: pending.basis,
                definition,
                counts: Some(counts),
            },
        );
        Status::Completed(Completion {
            kind: CompletionKind::Query,
            revision: program.revision.clone(),
            result: Some(result),
        })
    }

    /// Authoritative workspace record publication and ownership enforcement for filter rows (A1 rules 1–2, A2 rule 7,
    /// P5-01, P5-12).
    pub(super) fn filter_workspace_writes(
        &mut self,
        program: &ProgramJob,
        output: crate::JobOutput,
    ) -> Result<Option<(String, Vec<RecordWrite>)>, Error> {
        // Reject any write to a reserved filter record by a non-owning row.
        for name in output.records.keys() {
            if is_reserved_filter_record(name) && !filter_record_owner_allows(&program.row, name) {
                let detail = format!("`{}` may not write reserved filter record `{name}`", program.row);
                return Err(Error::new(code::NAMED_OBJECT_INVALID, detail));
            }
        }
        match program.row.as_str() {
            FILTER_APPLY_ROW => {
                // P5-12: no generic-workspace bypass — `filter.apply` must write exclusively `filter.apply`.
                let mut records = output.records;
                let entry = records.remove(FILTER_APPLY_RECORD).filter(|_| records.is_empty()).ok_or_else(|| {
                    Error::new(
                        code::NAMED_OBJECT_INVALID,
                        format!("`{FILTER_APPLY_ROW}` must write only `{FILTER_APPLY_RECORD}`"),
                    )
                })?;
                let (preview_job, preview_epoch) = program
                    .args
                    .get("preview")
                    .and_then(filter::filter_preview_ref)
                    .ok_or_else(|| Error::new(code::STALE_FILTER_PREVIEW, "missing FilterPreviewRef"))?;
                let preview = self
                    .filters
                    .get(&preview_job)
                    .filter(|f| f.deps.epoch == preview_epoch && self.filter_preview_is_fresh(f))
                    .ok_or_else(|| {
                        Error::new(code::STALE_FILTER_PREVIEW, "the filter preview is no longer fresh")
                    })?;
                if preview.counts.is_none() {
                    return Err(Error::new(
                        code::NAMED_OBJECT_INVALID,
                        "the filter preview carries no checked count result",
                    ));
                }
                let definition = preview.definition.clone().ok_or_else(|| {
                    Error::new(
                        code::NAMED_OBJECT_INVALID,
                        "the filter preview carries no validated durable filter definition",
                    )
                })?;
                // Validate model, limits, and canonical round-trip before durable publication.
                let payload = definition.to_payload();
                let checked = StoredFilter::from_payload_for_model(&payload, &self.revision.identity)
                    .map_err(StoredFilterError::into_command_error)?;
                if let Ok(names) = self.names_table_for_filter() {
                    checked.validate_semantics(names).map_err(StoredFilterError::into_command_error)?;
                }
                let value = RecordValue { payload, provenance: entry.provenance };
                let result_digest = definition.digest();
                Ok(Some((
                    result_digest,
                    vec![RecordWrite { name: FILTER_APPLY_RECORD.to_owned(), value: Some(value) }],
                )))
            }
            FILTER_EDIT_ROW => {
                let pending = self.filter_state.pending_writes.remove(&program.job).ok_or_else(|| {
                    Error::new(code::NAMED_OBJECT_INVALID, "`filter.edit` has no captured staged draft")
                })?;
                let PendingFilterWrite::Edit { source, draft } = pending else {
                    return Err(Error::new(code::NAMED_OBJECT_INVALID, "mismatched pending filter write"));
                };
                // Verify the source FilterRef still resolves at publication.
                let _ = self.resolve_filter_source(&source)?;
                let provenance = single_provenance(output.records, &[FILTER_DRAFT_RECORD, FILTER_EDIT_ROW])?;
                let value = RecordValue { payload: draft.to_payload(), provenance };
                Ok(Some((
                    draft.digest(),
                    vec![RecordWrite { name: FILTER_DRAFT_RECORD.to_owned(), value: Some(value) }],
                )))
            }
            FILTER_PRESET_ROW => {
                let pending = self.filter_state.pending_writes.remove(&program.job).ok_or_else(|| {
                    Error::new(code::NAMED_OBJECT_INVALID, "`filter.preset` has no captured staged draft")
                })?;
                let PendingFilterWrite::Preset { draft } = pending else {
                    return Err(Error::new(code::NAMED_OBJECT_INVALID, "mismatched pending filter write"));
                };
                let provenance = single_provenance(output.records, &[FILTER_DRAFT_RECORD, FILTER_PRESET_ROW])?;
                let value = RecordValue { payload: draft.to_payload(), provenance };
                Ok(Some((
                    draft.digest(),
                    vec![RecordWrite { name: FILTER_DRAFT_RECORD.to_owned(), value: Some(value) }],
                )))
            }
            FILTER_LOAD_ROW => {
                let pending = self.filter_state.pending_writes.remove(&program.job).ok_or_else(|| {
                    Error::new(code::NAMED_OBJECT_INVALID, "`filter.load` has no captured staged draft")
                })?;
                let PendingFilterWrite::Load { saved_ref, draft } = pending else {
                    return Err(Error::new(code::NAMED_OBJECT_INVALID, "mismatched pending filter write"));
                };
                // Recheck that the saved filter is still at the exact version and digest.
                let current = self.saved_filter_ref(&saved_ref.name).ok_or_else(|| {
                    Error::new(code::NAMED_OBJECT_INVALID, "the saved filter no longer exists")
                })?;
                if current != saved_ref {
                    return Err(Error::new(
                        code::REVISION_CHANGED,
                        "the saved filter changed while `filter.load` was running",
                    ));
                }
                let provenance = single_provenance(output.records, &[FILTER_DRAFT_RECORD, FILTER_LOAD_ROW])?;
                let value = RecordValue { payload: draft.to_payload(), provenance };
                Ok(Some((
                    draft.digest(),
                    vec![RecordWrite { name: FILTER_DRAFT_RECORD.to_owned(), value: Some(value) }],
                )))
            }
            FILTER_SAVE_ROW => {
                let pending = self.filter_state.pending_writes.remove(&program.job).ok_or_else(|| {
                    Error::new(code::NAMED_OBJECT_INVALID, "`filter.save` has no captured save")
                })?;
                let PendingFilterWrite::Save { predicate, name, authorized_existing, saved } = pending else {
                    return Err(Error::new(code::NAMED_OBJECT_INVALID, "mismatched pending filter write"));
                };
                // Recheck that `predicate` still names the currently applied definition.
                let _ = self.resolve_applied_filter_ref(&predicate.to_json())?;
                let record_name = saved_filter_record(&name);
                if self.record(&record_name).is_some() {
                    let Some(expected) = authorized_existing else {
                        return Err(Error::new(
                            code::SAVED_SET_EXISTS,
                            format!("a saved filter is already named `{name}`; replacement requires explicit approval"),
                        ));
                    };
                    if self.saved_filter_ref(&name).as_ref() != Some(&expected) {
                        return Err(Error::new(
                            code::REVISION_CHANGED,
                            format!("saved filter `{name}` changed before replacement completed"),
                        ));
                    }
                }
                let provenance = single_provenance(output.records, &[record_name.as_str(), FILTER_SAVE_ROW])?;
                let value = RecordValue { payload: saved.to_payload(), provenance };
                Ok(Some((
                    saved.digest(),
                    vec![RecordWrite { name: record_name, value: Some(value) }],
                )))
            }
            _ => Ok(None),
        }
    }

    /// Replays ownership checks and known-format result-digest verification for filter records (A1 rule 2, P5-11, P5-13).
    pub(super) fn check_filter_replay(&self, stored: &Transaction) -> Result<(), String> {
        match stored.kind {
            TransactionKind::Record => {
                if let Some(write) = &stored.record {
                    if is_reserved_filter_record(&write.name) {
                        return Err(format!("a record write to reserved filter record `{}`", write.name));
                    }
                }
            }
            TransactionKind::Workspace => {
                for write in &stored.records {
                    if is_reserved_filter_record(&write.name) && !filter_record_owner_allows(&stored.row, &write.name) {
                        return Err(format!(
                            "a workspace completion of `{}` writing reserved filter record `{}`",
                            stored.row, write.name
                        ));
                    }
                }
                // P5-11: for known-format (`filter-1`) owning-row writes matching this model, verify that the stored
                // payload decodes strictly and matches `stored.result`. Legacy `{epoch, job}`, unknown versions,
                // wrong-model, and non-`filter-1` payloads stay preserved for distinct `Unavailable` reporting.
                if matches!(
                    stored.row.as_str(),
                    FILTER_APPLY_ROW | FILTER_EDIT_ROW | FILTER_PRESET_ROW | FILTER_LOAD_ROW | FILTER_SAVE_ROW
                ) {
                    for write in &stored.records {
                        if !is_reserved_filter_record(&write.name) {
                            continue;
                        }
                        let Some(val) = &write.value else { continue };
                        if !is_known_v1_for_model(&write.name, &val.payload, &self.revision.identity) {
                            continue;
                        }
                        let payload_digest = digest(&val.payload);
                        if stored.result.as_deref() != Some(payload_digest.as_str()) {
                            return Err(format!(
                                "filter transaction `{}` result digest does not match its `{}` payload",
                                stored.row, write.name
                            ));
                        }
                        if write.name == FILTER_APPLY_RECORD {
                            let def = StoredFilter::from_payload_for_model(&val.payload, &self.revision.identity)
                                .map_err(|e| format!("invalid filter.apply payload in journal: {e}"))?;
                            if let Ok(names) = self.names_table_for_filter() {
                                def.validate_semantics(names)
                                    .map_err(|e| format!("inconsistent filter.apply semantics in journal: {e}"))?;
                            }
                        } else if write.name == FILTER_DRAFT_RECORD {
                            let draft = DraftFilter::from_payload(&val.payload)
                                .map_err(|e| format!("invalid filter/draft payload in journal: {e}"))?;
                            if let Ok(names) = self.names_table_for_filter() {
                                draft
                                    .definition
                                    .validate_semantics(names)
                                    .map_err(|e| format!("inconsistent filter/draft semantics in journal: {e}"))?;
                            }
                        } else if let Some(saved_name) = filter::decode_saved_filter_name(&write.name) {
                            let saved = SavedFilter::from_record(&saved_name, &self.revision.identity, &val.payload)
                                .map_err(|e| format!("invalid saved filter payload in journal: {e}"))?;
                            if let Ok(names) = self.names_table_for_filter() {
                                saved
                                    .definition
                                    .validate_semantics(names)
                                    .map_err(|e| format!("inconsistent saved filter semantics in journal: {e}"))?;
                            }
                        }
                    }
                }
            }
            _ => {}
        }
        Ok(())
    }

    /// Updates filter tracking on adoption (and replay). Never redirects an existing reference to an inconsistent
    /// payload (P5-11).
    pub(super) fn adopt_filter_transaction(&mut self, transaction: &Transaction) {
        if transaction.kind == TransactionKind::Workspace && transaction.row == FILTER_APPLY_ROW {
            if let (Some(job), Some(result)) = (transaction.job, &transaction.result) {
                for write in &transaction.records {
                    if write.name == FILTER_APPLY_RECORD {
                        if let Some(val) = &write.value {
                            if let Ok(def) = StoredFilter::from_payload_for_model(&val.payload, &self.revision.identity)
                            {
                                let expected = def.digest();
                                let semantic_ok = self
                                    .names_table_for_filter()
                                    .map_or(true, |names| def.validate_semantics(names).is_ok());
                                if *result == expected && semantic_ok {
                                    self.filter_state.applied_jobs.insert(expected, (job, result.clone()));
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    /// Drops pending filter captures when a job is cancelled (e.g. on state move, view supersession, or `job.stop`).
    pub(super) fn drop_pending_filter_job(&mut self, job: u64) {
        self.filter_state.pending_previews.remove(&job);
        self.filter_state.pending_writes.remove(&job);
    }

    /// Updates predicate tracking for `structure.layer`, `filter.edit`, `filter.preset`, and `filter.load`.
    pub(super) fn record_filter_predicate(&mut self, transaction: &Transaction) {
        let predicate = transaction.kind == TransactionKind::Workspace
            && filter::PREDICATE_ROWS.contains(&transaction.row.as_str());
        if let (true, Some(job), Some(result)) = (predicate, transaction.job, &transaction.result) {
            let records = &self.records;
            let version = |name: &str| records.get(name).map_or(0, |record| record.version);
            self.predicates.retain(|_, p| p.writes.iter().all(|(name, at)| version(name) == *at));
            let writes = transaction.records.iter().map(|write| (write.name.clone(), version(&write.name))).collect();
            self.predicates.insert(job, Predicate { digest: result.clone(), writes });
        }
    }

    /// Helper for checking `filter.apply` / `filter.edit` / `filter.preset` / `filter.load` / `filter.save` availability.
    pub(super) fn check_filter_binding(&self, row: &Row, args: &BTreeMap<String, Value>) -> Result<(), Error> {
        self.admit_filter_row(row, args)
    }
}

/// Checks whether a record payload claims known format `filter-1` for this session's model (distinguishing known-format
/// same-model payloads from legacy `{epoch, job}`, unknown versions, wrong-model, and non-filter payloads).
fn is_known_v1_for_model(record_name: &str, payload: &Value, expected_model: &str) -> bool {
    let Some(fields) = payload.as_object() else { return false };
    if fields.get("format").and_then(Value::as_str) != Some(FILTER_FORMAT_V1) {
        return false;
    }
    if record_name == FILTER_APPLY_RECORD {
        fields.get("model").and_then(Value::as_str) == Some(expected_model)
    } else {
        fields
            .get("definition")
            .and_then(Value::as_object)
            .and_then(|d| d.get("model"))
            .and_then(Value::as_str)
            == Some(expected_model)
    }
}

/// Verifies that every `FilterBinding::Named` in `stored` matches the currently resolved transitive bindings and that
/// no resolved dependency is missing from `stored.bindings` (P5-08).
fn validate_stored_named_bindings(
    stored: &StoredFilter,
    resolved: &BTreeMap<String, FilterBinding>,
) -> Result<(), String> {
    let mut stored_named: BTreeMap<String, &FilterBinding> = BTreeMap::new();
    for binding in &stored.bindings {
        if let FilterBinding::Named { name, .. } = binding {
            if stored_named.insert(name.clone(), binding).is_some() {
                return Err(format!("duplicate named binding `{name}`"));
            }
        }
    }
    for (name, actual) in resolved {
        match stored_named.get(name) {
            None => {
                return Err(format!("stored filter is missing named dependency binding `{name}`"));
            }
            Some(expected) if *expected != actual => {
                return Err(format!(
                    "named dependency `{name}` changed provider, kind, definition or version"
                ));
            }
            Some(_) => {}
        }
    }
    for name in stored_named.keys() {
        if !resolved.contains_key(name) {
            return Err(format!("stored filter carries stale named dependency binding `{name}`"));
        }
    }
    Ok(())
}

/// Converts per-position scopes to an [`AppliedMembership`] with work/reference position and slot sets.
fn build_membership(
    exact: &Context,
    layer: Option<(u32, u32)>,
    claimed: &[Option<RuleScope>],
) -> AppliedMembership {
    let model = &exact.model;
    let mut work_pieces = BTreeSet::new();
    let mut reference_pieces = BTreeSet::new();
    let mut visible_pieces = BTreeSet::new();
    let mut work_slots = BTreeSet::new();
    let mut visible_slots = BTreeSet::new();
    for (pos, scope) in claimed.iter().enumerate() {
        match scope {
            Some(RuleScope::Work) => {
                work_pieces.insert(pos as u32);
                visible_pieces.insert(pos as u32);
                for &slot in model.hosts(pos) {
                    work_slots.insert(slot as u32);
                    visible_slots.insert(slot as u32);
                }
            }
            Some(RuleScope::Reference) => {
                reference_pieces.insert(pos as u32);
                visible_pieces.insert(pos as u32);
                for &slot in model.hosts(pos) {
                    visible_slots.insert(slot as u32);
                }
            }
            None => {}
        }
    }
    AppliedMembership {
        layer,
        work_pieces,
        reference_pieces,
        visible_pieces,
        work_slots,
        visible_slots,
    }
}

/// Extracts the single checked provenance block from a workspace filter job's output records.
fn single_provenance(mut records: BTreeMap<String, RecordValue>, allowed: &[&str]) -> Result<String, Error> {
    if records.len() != 1 {
        return Err(Error::new(
            code::NAMED_OBJECT_INVALID,
            "filter workspace job must write exactly one owning record with checked provenance",
        ));
    }
    let (name, value) = records.pop_first().expect("len == 1");
    if !allowed.contains(&name.as_str()) {
        return Err(Error::new(
            code::NAMED_OBJECT_INVALID,
            format!("unexpected record `{name}` in filter workspace job output"),
        ));
    }
    Ok(value.provenance)
}

/// Ensures `Table` still references nothing modified — placeholder helper to keep imports clean.
#[allow(dead_code)]
fn _table_check(_: &Table) {}

/// Unused helper guard for NP.
#[allow(dead_code)]
const _NP_CHECK: usize = NP;
