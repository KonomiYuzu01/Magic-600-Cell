//! Stored filters, candidate preparation, frozen filter rows, and capture-before-dispatch freshness (K2 P5: A1–A3).

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::sync::{Arc, OnceLock};

use c600_jumble::model::NP;
use c600_jumble::Context;
use c600_kernel::json::{self, Value};
use c600_kernel::{ORBITS, PIECES};
use c600_names::{FilterRefusal, Names, NamesError, Object, MAX_FILTER_CHARS};

use super::names::CanonicalObjectRef;
use super::{CommandLayer, PreviewState, ProgramJob};
use crate::filter::{
    self, decode_legacy_layer_predicate, filter_record_owner_allows, is_reserved_filter_record, preset_id,
    saved_filter_record, saved_filter_ref, valid_style_id, DraftFilter, FilterAtomDeps, FilterBinding,
    FilterComposition, FilterDisplayPolicy, FilterEvaluation, FilterEvaluator, FilterKind, FilterPreview,
    FilterPreviewBasis, FilterPreviewDeps, FilterPreviewRequest, FilterRef, FilterRule, OpenPreviewBasis, Predicate,
    ResolvedFilter, ResolvedSetInput, SavedFilter, SavedFilterRef, StoredFilter, StoredFilterError,
    FILTER_APPLY_RECORD, FILTER_APPLY_ROW, FILTER_DRAFT_RECORD, FILTER_EDIT_ROW, FILTER_LOAD_ROW, FILTER_PREVIEW_ROW,
    FILTER_PRESET_ROW, FILTER_SAVE_ROW, STRUCTURE_LAYER_ROW,
};
use crate::receipt::{code, digest, Completion, CompletionKind, Error, Receipt, ResultRef, Status};
use crate::sets::{saved_set_record, SavedSet, REPLACE};
use crate::store::{Store, Transaction, TransactionKind};
use crate::table::{Row, Table};
use crate::workspace::{RecordRead, RecordValue, RecordWrite};

/// Maximum number of prepared filter candidates retained per session epoch.
const MAX_FILTER_CANDIDATES: usize = 64;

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

/// Captured immutable preview state stored at `filter.preview` admission before the job runs.
#[derive(Clone, Debug)]
struct PendingFilterPreview {
    resolved: ResolvedFilter,
    basis: FilterPreviewBasis,
    request: Option<FilterPreviewRequest>,
    /// Pre-built durable definition for static queries (e.g. legacy `structure.layer` or `Query` candidates).
    query_definition: Option<StoredFilter>,
    /// True when the preview came from a real prepared/staged/layer definition (not a legacy unit-test mock record).
    strict_completion: bool,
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
        replace: bool,
        saved: SavedFilter,
    },
}

/// What a `FilterRef` resolved to inside the layer.
struct ResolvedSource {
    resolved: ResolvedFilter,
    candidate: Option<FilterCandidate>,
    draft: Option<DraftFilter>,
    legacy_layer: Option<(u32, u32)>,
}

/// Per-layer transient and replayed filter state.
#[derive(Default)]
pub(super) struct FilterState {
    exact: Option<Arc<Context>>,
    names: OnceLock<Result<Names, NamesError>>,
    evaluator: Option<Box<dyn FilterEvaluator>>,
    candidates: BTreeMap<u64, FilterCandidate>,
    candidate_order: VecDeque<u64>,
    working_orbit_gen: u64,
    selected_piece: Option<usize>,
    selected_piece_gen: u64,
    display_policy: FilterDisplayPolicy,
    pending_previews: BTreeMap<u64, PendingFilterPreview>,
    pending_writes: BTreeMap<u64, PendingFilterWrite>,
    /// Maps a durable `StoredFilter::digest()` to the `(job, result_digest)` of the `filter.apply` completion that
    /// published it, rebuilt during replay so `filter.save` works across undo, redo, twist and reopen.
    applied_jobs: BTreeMap<String, (u64, String)>,
    /// Evaluation attached by `finish_filter_preview` just before calling `finish_program_job_with`.
    incoming_evaluation: Option<(u64, FilterEvaluation)>,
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

/// Composes `active` and `staged` query rules into canonical self-contained rules for durable storage.
fn compose_query_rules(
    names: Option<&Names>,
    active: Option<&StoredFilter>,
    staged: &[FilterRule],
    composition: FilterComposition,
) -> Result<Vec<FilterRule>, Error> {
    if composition == FilterComposition::Replace {
        return Ok(staged.to_vec());
    }
    let b_union = match staged {
        [] => "none".to_owned(),
        [only] => only.text.clone(),
        many => many.iter().map(|r| format!("({})", r.text)).collect::<Vec<_>>().join(" | "),
    };
    let raw_rules = match (active, composition) {
        (None, FilterComposition::Intersect) => staged.to_vec(),
        (None, FilterComposition::Union) => vec![FilterRule::work("all")],
        (None, FilterComposition::Subtract) => vec![FilterRule::work(format!("!({b_union})"))],
        (Some(active_def), FilterComposition::Union) => {
            if active_def.kind != FilterKind::Query {
                return Err(Error::new(
                    code::NAMED_OBJECT_INVALID,
                    "cannot compose a live query over a frozen active filter without Replace",
                ));
            }
            let mut rules = active_def.rules.clone();
            rules.extend(staged.iter().cloned());
            rules
        }
        (Some(active_def), FilterComposition::Intersect) => {
            if active_def.kind != FilterKind::Query {
                return Err(Error::new(
                    code::NAMED_OBJECT_INVALID,
                    "cannot compose a live query over a frozen active filter without Replace",
                ));
            }
            active_def
                .rules
                .iter()
                .map(|r| FilterRule {
                    text: format!("({}) & ({b_union})", r.text),
                    scope: r.scope,
                    style: r.style.clone(),
                })
                .collect()
        }
        (Some(active_def), FilterComposition::Subtract) => {
            if active_def.kind != FilterKind::Query {
                return Err(Error::new(
                    code::NAMED_OBJECT_INVALID,
                    "cannot compose a live query over a frozen active filter without Replace",
                ));
            }
            active_def
                .rules
                .iter()
                .map(|r| FilterRule {
                    text: format!("({}) & !({b_union})", r.text),
                    scope: r.scope,
                    style: r.style.clone(),
                })
                .collect()
        }
        (_, FilterComposition::Replace) => unreachable!(),
    };
    let mut canonical = Vec::with_capacity(raw_rules.len());
    for rule in raw_rules {
        if rule.text.chars().count() > MAX_FILTER_CHARS {
            return Err(Error::new(code::NAMED_OBJECT_INVALID, "composed filter exceeds character limit"));
        }
        let text = if let Some(names) = names {
            names.read_filter(&rule.text, None).map_err(filter_refusal_error)?.text().to_owned()
        } else {
            rule.text
        };
        canonical.push(FilterRule { text, scope: rule.scope, style: rule.style });
    }
    Ok(canonical)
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
        self.set_working_orbit(orbit)?;
        self.filter_state.working_orbit_gen += 1;
        Ok(())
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

    /// Retires all transient filter candidates, pending requests and previews (called on restart and session switch).
    pub fn retire_filter_transients(&mut self) {
        self.filter_state.candidates.clear();
        self.filter_state.candidate_order.clear();
        self.filter_state.pending_previews.clear();
        self.filter_state.pending_writes.clear();
        self.filter_state.incoming_evaluation = None;
        self.filters.clear();
    }

    /// Host-owned internal preparation method (A2 rule 6): parses and binds `text` into an immutable session-local
    /// candidate and returns a noncolliding `FilterRef`. No command, script capability, durable write or mechanical
    /// effect.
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
        {
            let names = self.names_table_for_filter()?;
            for rule in rules {
                if let Some(style) = &rule.style {
                    if !valid_style_id(style) {
                        return Err(Error::new(code::ARGUMENT_FORM, "invalid filter rule style identifier"));
                    }
                }
                let parsed = names.read_filter(&rule.text, working).map_err(filter_refusal_error)?;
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
        while self.filter_state.candidates.len() >= MAX_FILTER_CANDIDATES {
            if let Some(oldest) = self.filter_state.candidate_order.pop_front() {
                self.filter_state.candidates.remove(&oldest);
            } else {
                break;
            }
        }
        self.filter_state.candidates.insert(job, candidate);
        self.filter_state.candidate_order.push_back(job);
        Ok(FilterRef { job, digest: candidate_digest })
    }

    /// The immutable [`FilterPreviewRequest`] captured at admission for `filter.preview` job `job`, for the host's
    /// evaluator/worker to read without borrowing the layer.
    pub fn filter_preview_request(&self, job: u64) -> Option<&FilterPreviewRequest> {
        self.filter_state.pending_previews.get(&job).and_then(|pending| pending.request.as_ref())
    }

    /// Reports a [`FilterEvaluator`] result for `filter.preview` job `job`, revalidating the captured basis before
    /// retaining the preview.
    pub fn finish_filter_preview(&mut self, job: u64, evaluation: Result<FilterEvaluation, Error>) -> Option<Receipt> {
        match evaluation {
            Err(error) => self.finish_program_job_with(job, Err(error)),
            Ok(eval) => {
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

    /// Reads the currently applied durable `filter-1` definition, if any.
    pub fn applied_filter(&self) -> Result<Option<StoredFilter>, StoredFilterError> {
        let Some(record) = self.record(FILTER_APPLY_RECORD) else {
            return Ok(None);
        };
        StoredFilter::from_payload_for_model(&record.payload, &self.revision.identity).map(Some)
    }

    /// The `FilterRef` of the currently applied durable definition (for `filter.save`), or `None` when none is
    /// applied or it cannot be decoded for this model.
    pub fn applied_filter_ref(&self) -> Option<FilterRef> {
        let def = self.applied_filter().ok()??;
        let (job, digest) = self.filter_state.applied_jobs.get(&def.digest())?;
        Some(FilterRef { job: *job, digest: digest.clone() })
    }

    /// Reads the staged [`DraftFilter`] in `filter/draft`, if present and valid for this model.
    pub fn draft_filter(&self) -> Option<DraftFilter> {
        let record = self.record(FILTER_DRAFT_RECORD)?;
        let draft = DraftFilter::from_payload(&record.payload).ok()?;
        (draft.definition.model == self.revision.identity).then_some(draft)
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

    /// Current open fresh Ready/Presented operation preview identity and its net moved positions (A3 rule 10).
    fn current_open_preview(&self) -> (OpenPreviewBasis, Vec<usize>) {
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

    /// Resolves a `FilterRef` to either an issued candidate in this layer or a standing predicate completion.
    fn resolve_filter_source(&self, source: &Value) -> Result<ResolvedSource, Error> {
        let Some((job, expected_digest)) = filter::filter_ref(source) else {
            return Err(Error::new(code::NAMED_OBJECT_INVALID, "malformed filter reference"));
        };
        if let Some(candidate) = self.filter_state.candidates.get(&job) {
            let matches = candidate.digest == expected_digest
                && candidate.session == self.revision.session
                && candidate.epoch == self.revision.epoch
                && candidate.model == self.revision.identity;
            if matches {
                return Ok(ResolvedSource {
                    resolved: ResolvedFilter { source: source.clone(), reads: Vec::new() },
                    candidate: Some(candidate.clone()),
                    draft: None,
                    legacy_layer: None,
                });
            }
            return Err(Error::new(
                code::NAMED_OBJECT_INVALID,
                "the predicate candidate belongs to another epoch, session, model or digest",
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
        let draft = if let Some(candidate) = resolved.candidate {
            let def = match candidate.kind {
                FilterKind::Query => StoredFilter::query(candidate.model, candidate.rules, candidate.bindings),
                FilterKind::Identity | FilterKind::Position => {
                    // For a staged frozen candidate, store the query rules & kind in draft; members are frozen at
                    // preview time. Keep kind as Query in draft or store empty members at current revision until
                    // preview freezes them.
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
            DraftFilter { definition: def, composition: candidate.composition }
        } else if let Some(draft) = resolved.draft {
            draft
        } else if let Some((cell, layer_idx)) = resolved.legacy_layer {
            DraftFilter {
                definition: StoredFilter::from_legacy_layer(&self.revision.identity, cell, layer_idx),
                composition: FilterComposition::Replace,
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
        // If Names is available, verify canonical round-trip without mutating anything.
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
            draft: DraftFilter { definition, composition: FilterComposition::Replace },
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
        Ok(PendingFilterWrite::Load {
            saved_ref: SavedFilterRef {
                name: name.to_owned(),
                version,
                digest: expected_digest.to_owned(),
            },
            draft: DraftFilter { definition: saved.definition, composition: FilterComposition::Replace },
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
        let replace = args.get(REPLACE) == Some(&Value::Bool(true));
        let record_name = saved_filter_record(name);
        if !replace && self.record(&record_name).is_some() {
            return Err(Error::new(
                code::SAVED_SET_EXISTS,
                format!("a saved filter is already named `{name}`; pass `replace: true` to replace it"),
            ));
        }
        let definition = self
            .applied_filter()
            .map_err(StoredFilterError::into_command_error)?
            .ok_or_else(|| {
                Error::new(code::NAMED_OBJECT_INVALID, "`filter.save` requires a currently applied filter")
            })?;
        Ok(PendingFilterWrite::Save {
            predicate,
            name: name.to_owned(),
            replace,
            saved: SavedFilter { name: name.to_owned(), definition },
        })
    }

    /// Captures the full immutable [`FilterPreviewRequest`] and [`FilterPreviewBasis`] at `filter.preview` admission
    /// (A3 rules 9–11), before any worker or evaluator runs.
    fn capture_preview(&self, job: u64, args: &BTreeMap<String, Value>) -> Result<PendingFilterPreview, Error> {
        let source = args
            .get("predicate")
            .ok_or_else(|| Error::new(code::ARGUMENT_FORM, "`filter.preview` requires `predicate`"))?;
        let resolved_source = self.resolve_filter_source(source)?;

        // Legacy mock predicate (e.g. unit tests writing `("layer", [1])` without canonical `{cell, layer}`):
        if resolved_source.candidate.is_none()
            && resolved_source.draft.is_none()
            && resolved_source.legacy_layer.is_none()
        {
            let basis = FilterPreviewBasis {
                session: self.revision.session.clone(),
                epoch: self.revision.epoch,
                model: self.revision.identity.clone(),
                mode: self.revision.mode,
                state: self.revision.state,
                state_digest: self.state_digest().to_owned(),
                generation: 0,
                active_filter: None,
                reads: resolved_source.resolved.reads.clone(),
                deps: FilterAtomDeps::default(),
                working_orbit: None,
                selected_piece: None,
                protection: None,
                open_preview: None,
                display_policy: self.filter_state.display_policy,
            };
            return Ok(PendingFilterPreview {
                resolved: resolved_source.resolved,
                basis,
                request: None,
                query_definition: None,
                strict_completion: false,
            });
        }

        // Read the currently active filter record (if any).
        let active_read = RecordRead::of(FILTER_APPLY_RECORD, self.records.get(FILTER_APPLY_RECORD));
        let active_definition = match self.record(FILTER_APPLY_RECORD) {
            None => None,
            Some(record) => match StoredFilter::from_payload_for_model(&record.payload, &self.revision.identity) {
                Ok(def) => Some(def),
                Err(_) => None,
            },
        };

        let (kind, composition, rules, bindings, generation, mut deps, is_legacy_layer) =
            if let Some(candidate) = resolved_source.candidate {
                (
                    candidate.kind,
                    candidate.composition,
                    candidate.rules,
                    candidate.bindings,
                    candidate.generation,
                    candidate.deps,
                    false,
                )
            } else if let Some(draft) = resolved_source.draft {
                let mut deps = FilterAtomDeps::default();
                if draft.definition.kind == FilterKind::Query || !draft.definition.rules.is_empty() {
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
                }
                (
                    draft.definition.kind,
                    draft.composition,
                    draft.definition.rules,
                    draft.definition.bindings,
                    0,
                    deps,
                    false,
                )
            } else if let Some((cell, layer_idx)) = resolved_source.legacy_layer {
                let def = StoredFilter::from_legacy_layer(&self.revision.identity, cell, layer_idx);
                (
                    FilterKind::Query,
                    FilterComposition::Replace,
                    def.rules,
                    def.bindings,
                    0,
                    FilterAtomDeps::default(),
                    true,
                )
            } else {
                unreachable!("handled above")
            };

        if composition != FilterComposition::Replace && self.record(FILTER_APPLY_RECORD).is_some() && active_definition.is_none() {
            return Err(Error::new(
                code::NAMED_OBJECT_INVALID,
                "cannot compose with an unavailable or legacy applied filter",
            ));
        }

        // If an active query filter exists, collect its atom deps and set references too (needed for diff counts and
        // non-Replace composition).
        if let Some(active_def) = &active_definition {
            if active_def.kind == FilterKind::Query {
                if let Ok(names) = self.names_table_for_filter() {
                    for rule in &active_def.rules {
                        let parsed = names.read_filter(&rule.text, None).map_err(filter_refusal_error)?;
                        deps.merge_filter(&parsed);
                    }
                }
            }
        }

        // Resolve named sets and saved query sets transitively (A3 rule 11).
        let mut resolved_sets = BTreeMap::new();
        let mut query_eval_order = Vec::new();
        let mut set_reads: BTreeMap<String, RecordRead> = BTreeMap::new();
        let mut visiting = Vec::new();
        let mut visited = BTreeSet::new();
        let initial_sets = deps.sets.clone();
        for name in initial_sets {
            self.resolve_named_set_transitive(
                &name,
                &mut deps,
                &mut resolved_sets,
                &mut query_eval_order,
                &mut set_reads,
                &mut visiting,
                &mut visited,
            )?;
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
        for (name, read) in set_reads {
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

        // For legacy `structure.layer` with Replace, keep active_filter = None when no composition/diff requires it
        // only if no active filter is set; otherwise bind active_filter so changes to active filter invalidate diff.
        let bind_active = !is_legacy_layer || composition != FilterComposition::Replace;
        let basis = FilterPreviewBasis {
            session: self.revision.session.clone(),
            epoch: self.revision.epoch,
            model: self.revision.identity.clone(),
            mode: self.revision.mode,
            state: self.revision.state,
            state_digest: self.state_digest().to_owned(),
            generation,
            active_filter: bind_active.then_some(active_read),
            reads: all_reads,
            deps,
            working_orbit: working_basis,
            selected_piece: selected_basis,
            protection: protection_basis,
            open_preview: preview_basis,
            display_policy: self.filter_state.display_policy,
        };

        // Pre-compute durable Query definition (frozen kinds finalize their member list on preview completion).
        let query_definition = if kind == FilterKind::Query {
            let names_opt = self.names_table_for_filter().ok();
            let composed_rules = compose_query_rules(names_opt, active_definition.as_ref(), &rules, composition)?;
            let mut merged_bindings = bindings.clone();
            if composition != FilterComposition::Replace {
                if let Some(active_def) = &active_definition {
                    merged_bindings.extend(active_def.bindings.iter().cloned());
                }
            }
            for (name, input) in &resolved_sets {
                match input {
                    ResolvedSetInput::FrozenPieces(_) | ResolvedSetInput::FrozenPositions(_) => {
                        merged_bindings.push(FilterBinding::Set(name.clone()));
                    }
                    ResolvedSetInput::Query { .. } => {
                        merged_bindings.push(FilterBinding::Query(name.clone()));
                    }
                }
            }
            Some(StoredFilter::query(self.revision.identity.clone(), composed_rules, merged_bindings))
        } else {
            None
        };

        let request = FilterPreviewRequest {
            job,
            basis: basis.clone(),
            revision: self.revision.clone(),
            snapshot: self.current.clone(),
            kind,
            composition,
            rules,
            bindings,
            active_definition,
            working_orbit: self.working_orbit(),
            selected_piece: self.filter_state.selected_piece,
            protected_orbits: self.protected.orbits().to_vec(),
            preview_positions,
            sets: resolved_sets,
            query_eval_order,
        };

        Ok(PendingFilterPreview {
            resolved: resolved_source.resolved,
            basis,
            request: Some(request),
            query_definition,
            strict_completion: true,
        })
    }

    #[allow(clippy::too_many_arguments)]
    fn resolve_named_set_transitive(
        &self,
        name: &str,
        deps: &mut FilterAtomDeps,
        resolved_sets: &mut BTreeMap<String, ResolvedSetInput>,
        query_eval_order: &mut Vec<String>,
        set_reads: &mut BTreeMap<String, RecordRead>,
        visiting: &mut Vec<String>,
        visited: &mut BTreeSet<String>,
    ) -> Result<(), Error> {
        if visiting.iter().any(|item| item == name) {
            return Err(Error::new(
                code::NAMED_OBJECT_INVALID,
                format!("dependency cycle while resolving saved query `{name}`"),
            ));
        }
        if visited.contains(name) {
            return Ok(());
        }
        let set_key = saved_set_record(name);
        let query_key = saved_filter_record(name);
        set_reads
            .entry(set_key.clone())
            .or_insert_with(|| RecordRead::of(&set_key, self.records.get(&set_key)));
        set_reads
            .entry(query_key.clone())
            .or_insert_with(|| RecordRead::of(&query_key, self.records.get(&query_key)));

        let set_val = self.record(&set_key);
        let query_val = self.record(&query_key);
        match (set_val, query_val) {
            (Some(_), Some(_)) => {
                return Err(Error::new(
                    code::NAMED_OBJECT_INVALID,
                    format!("set name `{name}` is ambiguous between a saved set and a saved filter"),
                ));
            }
            (None, None) => {
                return Err(Error::new(
                    code::NAMED_OBJECT_INVALID,
                    format!("no saved set or saved query is named `{name}`"),
                ));
            }
            (Some(value), None) => {
                let stored = SavedSet::from_record(name, &self.revision.identity, &value.payload)?;
                let members: Vec<usize> = stored.set.members.into_iter().map(|m| m as usize).collect();
                if stored.set.kind == "identity" {
                    deps.state = true;
                    resolved_sets.insert(name.to_owned(), ResolvedSetInput::FrozenPieces(members));
                } else {
                    resolved_sets.insert(name.to_owned(), ResolvedSetInput::FrozenPositions(members));
                }
                visited.insert(name.to_owned());
                Ok(())
            }
            (None, Some(value)) => {
                let saved = SavedFilter::from_record(name, &self.revision.identity, &value.payload)
                    .map_err(StoredFilterError::into_command_error)?;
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
                        visiting.push(name.to_owned());
                        let mut child_sets = Vec::new();
                        {
                            let names = self.names_table_for_filter()?;
                            for rule in &saved.definition.rules {
                                let parsed = names.read_filter(&rule.text, None).map_err(filter_refusal_error)?;
                                deps.merge_filter(&parsed);
                                for child in parsed.set_names() {
                                    child_sets.push(child.to_owned());
                                }
                            }
                        }
                        child_sets.sort();
                        child_sets.dedup();
                        for child in child_sets {
                            self.resolve_named_set_transitive(
                                &child,
                                deps,
                                resolved_sets,
                                query_eval_order,
                                set_reads,
                                visiting,
                                visited,
                            )?;
                        }
                        visiting.pop();
                        visited.insert(name.to_owned());
                        query_eval_order.push(name.to_owned());
                        resolved_sets
                            .insert(name.to_owned(), ResolvedSetInput::Query { rules: saved.definition.rules });
                        Ok(())
                    }
                }
            }
        }
    }

    /// Completes a `filter.preview` job, checking the captured basis again before keeping the preview (A3 rule 12).
    pub(super) fn complete_filter_preview(&mut self, program: &ProgramJob, result: ResultRef) -> Status {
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
            .filter(|(job, _)| *job == program.job)
            .map(|(_, eval)| eval);

        // Recheck captured basis at completion (A3 rule 12).
        let predicate_still_valid = self
            .resolve_filter_source(&pending.resolved.source)
            .is_ok_and(|now| now.resolved == pending.resolved);
        let basis_still_fresh = self.filter_basis_matches(&pending.basis) && predicate_still_valid;
        if !basis_still_fresh {
            if pending.strict_completion {
                return Status::Failed(Error::new(
                    code::STALE_FILTER_PREVIEW,
                    "a filter preview dependency changed while the count was running",
                ));
            }
            // Legacy mock predicate path (`filter_apply.rs`): query completes but keeps no preview.
            return Status::Completed(Completion {
                kind: CompletionKind::Query,
                revision: program.revision.clone(),
                result: Some(result),
            });
        }

        // Finalize the checked durable definition (including frozen members for Identity/Position).
        let definition = match (&pending.request, &pending.query_definition) {
            (_, Some(def)) => Some(def.clone()),
            (Some(req), None) if req.kind != FilterKind::Query => {
                let Some(members) = eval.as_ref().and_then(|e| e.frozen_members.clone()) else {
                    return Status::Failed(Error::new(
                        code::NAMED_OBJECT_INVALID,
                        "frozen filter preview completed without exact captured member IDs",
                    ));
                };
                match StoredFilter::frozen(
                    req.basis.model.clone(),
                    req.kind,
                    req.rules.clone(),
                    req.bindings.clone(),
                    members,
                    req.revision.clone(),
                ) {
                    Ok(def) => Some(def),
                    Err(err) => return Status::Failed(err.into_command_error()),
                }
            }
            _ => None,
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
                counts: eval.map(|e| e.counts),
            },
        );
        Status::Completed(Completion {
            kind: CompletionKind::Query,
            revision: program.revision.clone(),
            result: Some(result),
        })
    }

    /// Authoritative workspace record publication and ownership enforcement for filter rows (A1 rules 1–2, A2 rule 7).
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
                // Only intercept when writing the reserved `filter.apply` record; legacy unit tests writing arbitrary
                // non-reserved mock records (e.g. `filtered`) fall through to the generic workspace path.
                if !output.records.contains_key(FILTER_APPLY_RECORD) {
                    return Ok(None);
                }
                let mut records = output.records;
                let entry = records.remove(FILTER_APPLY_RECORD).filter(|_| records.is_empty()).ok_or_else(|| {
                    Error::new(
                        code::NAMED_OBJECT_INVALID,
                        format!("`{FILTER_APPLY_ROW}` writes only `{FILTER_APPLY_RECORD}`"),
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
                let definition = preview.definition.clone().ok_or_else(|| {
                    Error::new(
                        code::NAMED_OBJECT_INVALID,
                        "the filter preview carries no validated durable filter definition",
                    )
                })?;
                // Validate model and canonical round-trip before durable publication.
                let payload = definition.to_payload();
                StoredFilter::from_payload_for_model(&payload, &self.revision.identity)
                    .map_err(StoredFilterError::into_command_error)?;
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
                let PendingFilterWrite::Save { predicate, name, replace, saved } = pending else {
                    return Err(Error::new(code::NAMED_OBJECT_INVALID, "mismatched pending filter write"));
                };
                // Recheck that `predicate` still names the currently applied definition.
                let _ = self.resolve_applied_filter_ref(&predicate.to_json())?;
                let record_name = saved_filter_record(&name);
                if !replace && self.record(&record_name).is_some() {
                    return Err(Error::new(
                        code::SAVED_SET_EXISTS,
                        format!("a saved filter is already named `{name}`; pass `replace: true` to replace it"),
                    ));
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

    /// Replays ownership checks for filter records (A1 rule 2).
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
            }
            _ => {}
        }
        Ok(())
    }

    /// Updates filter tracking on adoption (and replay).
    pub(super) fn adopt_filter_transaction(&mut self, transaction: &Transaction) {
        if transaction.kind == TransactionKind::Workspace && transaction.row == FILTER_APPLY_ROW {
            if let (Some(job), Some(result)) = (transaction.job, &transaction.result) {
                for write in &transaction.records {
                    if write.name == FILTER_APPLY_RECORD {
                        if let Some(val) = &write.value {
                            if let Ok(def) = StoredFilter::from_payload(&val.payload) {
                                self.filter_state.applied_jobs.insert(def.digest(), (job, result.clone()));
                            }
                        }
                    }
                }
            }
        }
    }

    /// Drops pending filter captures when a job is cancelled (e.g. on state move or `job.stop`).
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
