//! The layer's filter state, what the host sets in it, and what it reads of the stored filters (K2 P5: A1 to A3).
//!
//! The work is in the modules beside this one:
//! - `filter_check` has the one check of a stored filter and the graph of its named sets.
//! - `filter_preview` prepares a filter, captures and finishes a preview, and says whether a preview is fresh.
//! - `filter_eval` evaluates and counts.
//! - `filter_writes` plans what the filter rows write, and has the contract their records obey.
//! - `origins` says which action wrote a record.

use std::collections::hash_map::RandomState;
use std::collections::BTreeMap;
use std::hash::{BuildHasher, Hasher};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};

use c600_digest::sha256_hex;
use c600_jumble::Context;
use c600_kernel::json::Value;
use c600_kernel::PIECES;
use c600_names::{Names, NamesError};

use super::filter_check::{
    check_filter_record, checked_payload_digest, CheckedDefinition, FilterCheck, FilterWorkspace, Unchecked,
};
use super::filter_eval::{
    AppliedData, AppliedFilterRequest, AppliedMembership, EditorStamp, FilterEvaluator, FilterInputs, FilterPreview,
    FilterTables, HomeSlots, RequestOrigin, ResolvedSetInput,
};
use super::filter_preview::{FilterCandidate, PendingFilterPreview, StagedSource};
use super::filter_writes::{PendingFilterWrite, SaveReplaceApproval};
use super::origins::RecordOrigin;
use super::{CommandLayer, JobKind, ProgramJob, MODE};
use crate::filter::{
    checked_filter_read, decode_legacy_layer_predicate, decode_saved_filter_name, filter_ref, saved_filter_record,
    AppliedFilterState, DraftFilter, FilterComposition, FilterDisplayPolicy, FilterKind, FilterRef, FilterRule,
    FilterUnavailable, ResolvedFilter, SavedFilterRef, StoredFilter, StoredFilterError, FILTER_APPLY_RECORD,
    FILTER_DRAFT_RECORD, STRUCTURE_LAYER_ROW,
};
use crate::receipt::{code, Error};
use crate::store::Store;
use crate::workspace::RecordRead;

/// The layer's filter state. None of it is durable: a replay rebuilds nothing here.
pub(super) struct FilterState {
    /// This opening's own token, in every request identity and every candidate's digest (P5-04).
    pub(super) opening: String,
    exact: Option<Arc<Context>>,
    names: OnceLock<Result<Names, NamesError>>,
    homes: OnceLock<Arc<HomeSlots>>,
    pub(super) evaluator: Option<Box<dyn FilterEvaluator>>,
    pub(super) working_orbit_gen: u64,
    pub(super) selected_piece: Option<usize>,
    pub(super) selected_piece_gen: u64,
    pub(super) display_policy: FilterDisplayPolicy,
    /// The newest generation the host prepared a filter with.
    pub(super) generation: u64,
    /// How many editor stamps this opening has made.
    pub(super) stamps: u64,
    /// The newest editor stamp in force: the candidate's or the draft's. Previews and applies of an older one are stale
    /// (P5-05). A row that was asked to stage a filter may wait with a newer one.
    pub(super) current: Option<EditorStamp>,
    pub(super) candidate: Option<FilterCandidate>,
    /// The stamp of the draft that stands in `filter/draft`.
    pub(super) draft: Option<EditorStamp>,
    /// What each admitted job was captured with, until it ends: a preview's request, a row's prepared write, and the
    /// preview that a `filter.apply` publishes, which the layer may have stopped keeping meanwhile.
    pub(super) previews: BTreeMap<u64, PendingFilterPreview>,
    pub(super) writes: BTreeMap<u64, PendingFilterWrite>,
    pub(super) applies: BTreeMap<u64, Arc<FilterPreview>>,
    pub(super) approval: Option<SaveReplaceApproval>,
}

impl Default for FilterState {
    fn default() -> FilterState {
        FilterState {
            opening: fresh_opening(),
            exact: None,
            names: OnceLock::new(),
            homes: OnceLock::new(),
            evaluator: None,
            working_orbit_gen: 0,
            selected_piece: None,
            selected_piece_gen: 0,
            display_policy: FilterDisplayPolicy::default(),
            generation: 0,
            stamps: 0,
            current: None,
            candidate: None,
            draft: None,
            previews: BTreeMap::new(),
            writes: BTreeMap::new(),
            applies: BTreeMap::new(),
            approval: None,
        }
    }
}

/// A token no other opening has, also under a fixed test secret (P5-04).
pub(super) fn fresh_opening() -> String {
    static OPENING_SEQ: AtomicU64 = AtomicU64::new(1);
    let seq = OPENING_SEQ.fetch_add(1, Ordering::Relaxed);
    let mut hasher = RandomState::new().build_hasher();
    hasher.write_u64(seq);
    sha256_hex(format!("c600-filter-opening:{seq}:{:016x}", hasher.finish()).as_bytes())
}

/// The applied filter as the layer reads it.
pub(super) enum Applied {
    None,
    Checked(CheckedDefinition),
    Unavailable(FilterUnavailable),
}

impl<S: Store> CommandLayer<S> {
    /// Installs an exact model context for filter preparation and query parsing (alternative to `pin_menu` or
    /// installing [`crate::filter::SyncFilterEvaluator`]). Stored filters that waited for the model's names are read
    /// with them from now on.
    pub fn set_filter_context(&mut self, context: Arc<Context>) -> Result<(), Error> {
        if context.model.model_id != self.revision.identity {
            return Err(Error::new(
                c600_kernel::codes::IDENTITY_MISMATCH,
                "the exact context's model is not the session's model",
            ));
        }
        self.filter_state.exact = Some(context);
        self.filter_context_changed();
        Ok(())
    }

    /// Installs the host's [`FilterEvaluator`] for counting filter previews.
    pub fn set_filter_evaluator(&mut self, evaluator: Box<dyn FilterEvaluator>) {
        self.filter_state.evaluator = Some(evaluator);
        self.filter_context_changed();
    }

    /// A context the names can be built from has come: names that failed before are tried again, and a row that waited
    /// for them may be available.
    pub(super) fn filter_context_changed(&mut self) {
        if matches!(self.filter_state.names.get(), Some(Err(_))) {
            self.filter_state.names = OnceLock::new();
        }
        self.generation += 1;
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
        if let Some(piece) = piece.filter(|&piece| piece >= PIECES) {
            return Err(Error::new(code::NAMED_OBJECT_INVALID, format!("selected piece {piece} is out of range")));
        }
        self.filter_state.selected_piece = piece;
        self.filter_state.selected_piece_gen += 1;
        self.generation += 1;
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
        self.generation += 1;
    }

    /// Takes the first queued program job satisfying `predicate` (selective dequeueing for A4).
    pub fn take_program_job_where(&mut self, mut predicate: impl FnMut(&ProgramJob) -> bool) -> Option<ProgramJob> {
        let position = self.jobs.iter().position(|job| match &job.kind {
            JobKind::Program(program) => {
                !self.fenced.values().any(|runner| runner.row == program.row) && predicate(program)
            }
            _ => false,
        })?;
        let job = self.jobs.remove(position)?;
        let JobKind::Program(program) = job.kind else {
            unreachable!("the position names a program job");
        };
        self.running.insert(program.job, program.clone());
        Some(program)
    }

    fn filter_exact_context(&self) -> Option<Arc<Context>> {
        let pinned = || self.twists.as_ref().map(|twists| twists.context.clone());
        let evaluator = || self.filter_state.evaluator.as_ref().and_then(|evaluator| evaluator.exact_context());
        let context = self.filter_state.exact.clone().or_else(pinned).or_else(evaluator)?;
        (context.model.model_id == self.revision.identity).then_some(context)
    }

    /// The names of the session's model; `None` while the layer has no exact context to build them from.
    pub(super) fn filter_names(&self) -> Result<Option<&Names>, Error> {
        if self.filter_state.names.get().is_none() && self.filter_exact_context().is_none() {
            return Ok(None);
        }
        let build = || {
            let context = self.filter_exact_context().expect("found above");
            Names::new(self.kernel.clone(), context)
        };
        let names = self.filter_state.names.get_or_init(build);
        names.as_ref().map(Some).map_err(|error| Error::new(code::NAMED_OBJECT_INVALID, error.0.clone()))
    }

    pub(super) fn home_slots(&self) -> Result<&Arc<HomeSlots>, Error> {
        if self.filter_state.homes.get().is_none() {
            let homes = match self.filter_exact_context() {
                Some(context) => HomeSlots::of_model(&context.model.slot_piece),
                None => HomeSlots::of_kernel(&self.kernel)?,
            };
            // The layer is not shared between threads while it is read, and every source gives the same table.
            let _ = self.filter_state.homes.set(Arc::new(homes));
        }
        Ok(self.filter_state.homes.get().expect("set above"))
    }

    pub(super) fn filter_tables(&self) -> Result<FilterTables<'_>, Error> {
        Ok(FilterTables { kernel: &self.kernel, homes: self.home_slots()?, names: self.filter_names()? })
    }

    /// The workspace as one check of a filter reads it.
    pub(super) fn filter_workspace(&self) -> Result<FilterWorkspace<'_>, Error> {
        Ok(FilterWorkspace::new(&self.records, &self.origins, &self.revision.identity, self.filter_names()?))
    }

    pub(super) fn filter_read(&self, record: &str) -> Result<RecordRead, Error> {
        checked_filter_read(record, self.records.get(record), &self.revision.identity)
    }

    /// The applied filter, checked in `workspace`. Everything that reads the applied filter reads it here.
    pub(super) fn applied(&self, workspace: &mut FilterWorkspace<'_>) -> Applied {
        let Some(value) = self.record(FILTER_APPLY_RECORD) else { return Applied::None };
        match check_filter_record(FILTER_APPLY_RECORD, value, workspace) {
            Err(damage) => Applied::Unavailable(damage.into()),
            Ok(FilterCheck::Checked(record)) => Applied::Checked(record.definition),
            Ok(FilterCheck::Legacy { epoch, job }) => match self.legacy_applied(epoch, job, workspace) {
                Ok(definition) => Applied::Checked(definition),
                Err(why) => Applied::Unavailable(why),
            },
            Ok(FilterCheck::AwaitingNames) => Applied::Unavailable(FilterUnavailable::AwaitingNames),
            Ok(FilterCheck::Unavailable(why)) => Applied::Unavailable(why),
        }
    }

    /// What the reference that sessions applied before `filter-1` stands for: the layer predicate of the preview it
    /// names, while the layer keeps that preview of this epoch and its predicate has not been written again. It is
    /// never read as another preview.
    fn legacy_applied(
        &self,
        epoch: u64,
        job: u64,
        workspace: &mut FilterWorkspace<'_>,
    ) -> Result<CheckedDefinition, FilterUnavailable> {
        if epoch != self.revision.epoch {
            return Err(FilterUnavailable::OtherEpoch);
        }
        let kept = self.filters.get(&job).filter(|kept| kept.deps.epoch == epoch).ok_or(FilterUnavailable::NotKept)?;
        if !kept.resolved.reads.iter().all(|read| self.read_stands(read)) {
            return Err(FilterUnavailable::PredicateWritten);
        }
        let layer = kept.definition().as_layer_predicate();
        let layer = layer.filter(|_| *kept.request_id().origin() == RequestOrigin::IndependentLayer);
        let form = || FilterUnavailable::Form("the reference names no layer predicate".to_owned());
        let (cell, depth) = layer.ok_or_else(form)?;
        let definition = StoredFilter::from_legacy_layer(&self.revision.identity, cell, depth);
        workspace.check(definition).map_err(|_| form())
    }

    /// Distinct state of the currently applied filter in `filter.apply` (`None`, `Active`, or `Unavailable`, P5-09).
    pub fn applied_filter_state(&self) -> AppliedFilterState {
        let mut workspace = match self.filter_workspace() {
            Ok(workspace) => workspace,
            Err(error) => return AppliedFilterState::Unavailable(FilterUnavailable::Refused(error.code)),
        };
        match self.applied(&mut workspace) {
            Applied::None => AppliedFilterState::None,
            Applied::Checked(applied) => AppliedFilterState::Active(applied.into_definition()),
            Applied::Unavailable(why) => AppliedFilterState::Unavailable(why),
        }
    }

    /// Reads the currently applied durable `filter-1` definition, if any. Returns an error if the stored record is
    /// malformed, wrong-model, unknown-version, legacy, waits for the model's names, or has changed dependencies.
    pub fn applied_filter(&self) -> Result<Option<StoredFilter>, StoredFilterError> {
        match self.applied_filter_state() {
            AppliedFilterState::None => Ok(None),
            AppliedFilterState::Active(definition) => Ok(Some(definition)),
            AppliedFilterState::Unavailable(FilterUnavailable::UnknownVersion(tag)) => {
                Err(StoredFilterError::UnknownVersion(tag))
            }
            AppliedFilterState::Unavailable(FilterUnavailable::OtherModel) => {
                Err(StoredFilterError::WrongModel { expected: self.revision.identity.clone(), actual: String::new() })
            }
            AppliedFilterState::Unavailable(why) => Err(StoredFilterError::Malformed(why.to_string())),
        }
    }

    /// Resolves the currently applied filter's membership on the present state, what counts as eligible work and what is
    /// shown for reference only, each as places and as the pieces in them, keeping `Unavailable` distinct everywhere
    /// (P5-09). It evaluates the filter here; a host that draws has a worker do it ([`AppliedFilterRequest`]).
    pub fn resolve_applied_membership(&self) -> Result<Option<AppliedMembership>, FilterUnavailable> {
        let refused = |error: Error| FilterUnavailable::Refused(error.code);
        let Some(request) = self.applied_filter_request(None)? else { return Ok(None) };
        self.filter_tables().map_err(refused)?.membership(&request).map(Some).map_err(refused)
    }

    /// Captures all that the membership of the applied filter reads now, for a worker: `None` when no filter is applied.
    /// It evaluates nothing. While the records stand that `earlier` was made from, the definition is taken from it and
    /// not read and checked again, so that a turn costs the same whatever the filter holds.
    pub fn applied_filter_request(
        &self,
        earlier: Option<&AppliedFilterRequest>,
    ) -> Result<Option<AppliedFilterRequest>, FilterUnavailable> {
        let refused = |error: Error| FilterUnavailable::Refused(error.code);
        if self.record(FILTER_APPLY_RECORD).is_none() {
            return Ok(None);
        }
        // Said before the definition is read: with Jumble on, each turn asks here again.
        if self.revision.mode != MODE {
            return Err(FilterUnavailable::Refused(code::RETAINED_TOOL_NEEDS_JUMBLE_OFF));
        }
        // A reference from before `filter-1` also needs the preview it names, so it is always read again.
        let stored = self.record(FILTER_APPLY_RECORD).is_some_and(|value| value.payload.get("format").is_some());
        let earlier = earlier.map(|earlier| &*earlier.0).filter(|earlier| stored && self.reads_stand(&earlier.basis));
        let (definition, deps, reads, sets) = if let Some(earlier) = earlier {
            let AppliedData { definition, basis, inputs, .. } = earlier;
            (definition.clone(), basis.deps.clone(), basis.reads.clone(), inputs.sets.clone())
        } else {
            let mut workspace = self.filter_workspace().map_err(refused)?;
            let applied = match self.applied(&mut workspace) {
                Applied::None => return Ok(None),
                Applied::Unavailable(why) => return Err(why),
                Applied::Checked(applied) => applied,
            };
            let (deps, sets) = (applied.deps().clone(), Arc::new(workspace.inputs(applied.names())));
            let reads = workspace.reads().values().cloned().collect();
            (Arc::new(applied.into_definition()), deps, reads, sets)
        };
        if deps.working_orbit && self.working_orbit().is_none() {
            return Err(FilterUnavailable::Refused(code::NAMED_OBJECT_INVALID));
        }
        let active = match earlier.and_then(|earlier| earlier.basis.active_filter.clone()) {
            Some(read) => read,
            None => self.filter_read(FILTER_APPLY_RECORD).map_err(refused)?,
        };
        let basis = self.filter_basis(deps, active, reads);
        let inputs = self.filter_inputs(basis.deps.preview, sets).map_err(refused)?;
        let revision = self.revision.clone();
        Ok(Some(AppliedFilterRequest(Arc::new(AppliedData { basis, revision, definition, inputs }))))
    }

    /// Whether what `request` captured is still the present: the applied filter, the state and everything else it reads.
    pub fn applied_filter_stands(&self, request: &AppliedFilterRequest) -> bool {
        self.filter_request_stands(&RequestOrigin::IndependentLayer, &request.0.basis)
    }

    /// What the rules of a filter read besides the model, as it is now, with its named `sets`; the open operation
    /// preview's positions only for one that reads them.
    pub(super) fn filter_inputs(
        &self,
        reads_preview: bool,
        sets: Arc<Vec<(String, ResolvedSetInput)>>,
    ) -> Result<FilterInputs, Error> {
        Ok(FilterInputs {
            snapshot: self.current.clone(),
            working_orbit: self.working_orbit(),
            selected_piece: self.filter_state.selected_piece,
            protected_orbits: self.protected.orbits().to_vec(),
            preview_positions: if reads_preview { self.open_preview_positions()? } else { Vec::new() },
            sets,
            show_reference_buffers: self.filter_state.display_policy.show_reference_buffers,
        })
    }

    /// The `FilterRef` of the currently applied durable definition (for `filter.save`): the `filter.apply` completion
    /// it comes from, also after an undo or a redo gave it back. `None` when none is applied, or it cannot be used now.
    pub fn applied_filter_ref(&self) -> Option<FilterRef> {
        self.applied_source().ok().map(|(reference, _)| reference)
    }

    /// The applied definition with the reference that names it.
    fn applied_source(&self) -> Result<(FilterRef, CheckedDefinition), Error> {
        let invalid = |detail: String| Error::new(code::NAMED_OBJECT_INVALID, detail);
        let mut workspace = self.filter_workspace()?;
        let definition = match self.applied(&mut workspace) {
            Applied::Checked(definition) => definition,
            Applied::None => return Err(invalid("no filter is applied".to_owned())),
            Applied::Unavailable(FilterUnavailable::AwaitingNames) => return Err(Unchecked::AwaitingNames.into_error()),
            Applied::Unavailable(why) => return Err(invalid(format!("the applied filter cannot be used: {why}"))),
        };
        let origin = self.origins.get(FILTER_APPLY_RECORD);
        let stored = self.record(FILTER_APPLY_RECORD).is_some_and(|value| value.payload.get("format").is_some());
        let reference = origin.filter(|_| stored).and_then(RecordOrigin::reference);
        let reference = reference.ok_or_else(|| invalid("the applied filter names no completed apply".to_owned()))?;
        Ok((reference, definition))
    }

    /// The applied definition that `source` names. `filter.save` keeps no other filter.
    pub(super) fn check_applied_source(&self, source: &Value) -> Result<CheckedDefinition, Error> {
        let (reference, definition) = self.applied_source()?;
        if FilterRef::from_json(source) != Some(reference) {
            return Err(Error::new(code::NAMED_OBJECT_INVALID, "the predicate is not the applied filter"));
        }
        Ok(definition)
    }

    /// The filter that the editor prepared last, with the `FilterRef` that names it: its rules in canonical text, how it
    /// composes, and what applying it gives. `None` when a draft or a reopen replaced it.
    pub fn filter_candidate(&self) -> Option<(FilterRef, &[FilterRule], FilterComposition, FilterKind)> {
        let one = self.filter_state.candidate.as_ref()?;
        Some((FilterRef { job: one.job, digest: one.digest.clone() }, &one.rules, one.composition, one.target))
    }

    /// The `FilterRef` of the staged draft, while no newer preparation supersedes it.
    pub fn draft_filter_ref(&self) -> Option<FilterRef> {
        let current = self.filter_state.draft.is_some() && self.filter_state.draft == self.filter_state.current;
        self.origins.get(FILTER_DRAFT_RECORD).filter(|_| current).and_then(RecordOrigin::reference)
    }

    /// The standing layer predicate that `structure.layer` wrote, a cell and a layer, with the `FilterRef` that names it.
    pub fn layer_predicate(&self) -> Option<(FilterRef, (u32, u32))> {
        let reference = self.origins.get(STRUCTURE_LAYER_ROW).and_then(RecordOrigin::reference)?;
        Some((reference, decode_legacy_layer_predicate(&self.record(STRUCTURE_LAYER_ROW)?.payload)?))
    }

    /// The filter previews that the layer keeps, by their jobs. One that is not fresh may be among them
    /// ([`CommandLayer::filter_fresh`]).
    pub fn filter_previews(&self) -> impl DoubleEndedIterator<Item = &FilterPreview> {
        self.filters.values().map(Arc::as_ref)
    }

    /// The `filter.preview` jobs that wait or run, each with the `FilterRef` it counts.
    pub fn filter_counts_asked(&self) -> impl Iterator<Item = (u64, &Value)> {
        self.filter_state.previews.iter().map(|(&job, pending)| (job, pending.source()))
    }

    /// The saved filters by name, each with the reference that `filter.load` takes, or why it cannot be used now.
    pub fn saved_filters(&self) -> Vec<(String, Result<SavedFilterRef, Error>)> {
        let names = self.records.iter().filter(|(_, record)| record.value.is_some());
        let names = names.filter_map(|(record, _)| decode_saved_filter_name(record));
        names.map(|name| (name.clone(), self.usable_saved_filter(&name))).collect()
    }

    fn usable_saved_filter(&self, name: &str) -> Result<SavedFilterRef, Error> {
        let missing = || Error::new(code::NAMED_OBJECT_INVALID, format!("no saved filter is named `{name}`"));
        let record = saved_filter_record(name);
        let value = self.record(&record).ok_or_else(missing)?;
        let checked = check_filter_record(&record, value, &mut self.filter_workspace()?);
        checked.map_err(StoredFilterError::into_command_error)?.usable()?;
        self.saved_filter_destination(name)?.ok_or_else(missing)
    }

    /// Reads the staged [`DraftFilter`] in `filter/draft`, if there is one that can be used now.
    pub fn draft_filter(&self) -> Option<DraftFilter> {
        let (definition, composition, target) = self.checked_draft(&mut self.filter_workspace().ok()?).ok()?;
        Some(DraftFilter { definition: definition.into_definition(), composition, target })
    }

    fn checked_draft(
        &self,
        workspace: &mut FilterWorkspace<'_>,
    ) -> Result<(CheckedDefinition, FilterComposition, FilterKind), Error> {
        let missing = || Error::new(code::NAMED_OBJECT_INVALID, "no filter is staged");
        let value = self.record(FILTER_DRAFT_RECORD).ok_or_else(missing)?;
        let checked = check_filter_record(FILTER_DRAFT_RECORD, value, workspace);
        let checked = checked.map_err(StoredFilterError::into_command_error)?.usable()?;
        let (composition, target) = checked.staged.ok_or_else(missing)?;
        Ok((checked.definition, composition, target))
    }

    /// Builds the current versioned [`SavedFilterRef`] for saved filter `name` (`filter/saved/<encoded-name>`), if it
    /// can be used now.
    pub fn saved_filter_ref(&self, name: &str) -> Option<SavedFilterRef> {
        self.usable_saved_filter(name).ok()
    }

    /// The version and digest of what stands under saved filter `name`, whether or not it can be used now: what
    /// [`CommandLayer::approve_filter_save_replace`] names. `None` when the name is free.
    pub fn saved_filter_destination(&self, name: &str) -> Result<Option<SavedFilterRef>, Error> {
        let record = saved_filter_record(name);
        if name.is_empty() || self.record(&record).is_none() {
            return Ok(None);
        }
        let version = self.filter_read(&record)?.version;
        let digest = self.record(&record).map(|value| checked_payload_digest(&value.payload));
        Ok(digest.map(|digest| SavedFilterRef { name: name.to_owned(), version, digest }))
    }

    /// What a `FilterRef` names: the editor's candidate, or the record that a completed job wrote and that still has
    /// that job as its origin, `filter/draft` or `structure.layer`.
    pub(super) fn resolve_filter_source(
        &self,
        source: &Value,
        workspace: &mut FilterWorkspace<'_>,
    ) -> Result<StagedSource, Error> {
        let invalid = |detail: &str| Error::new(code::NAMED_OBJECT_INVALID, detail);
        let (job, digest) = filter_ref(source).ok_or_else(|| invalid("malformed filter reference"))?;
        if let Some(candidate) = self.filter_state.candidate.as_ref().filter(|candidate| candidate.job == job) {
            if candidate.digest != digest {
                return Err(invalid("the predicate names another filter than the one prepared"));
            }
            let definition = workspace.build(candidate.rules.clone()).map_err(Unchecked::into_error)?;
            let reads = workspace.reads().values().cloned().collect();
            return Ok(StagedSource {
                resolved: ResolvedFilter { source: source.clone(), reads },
                definition,
                composition: candidate.composition,
                target: candidate.target,
                origin: RequestOrigin::Editor(candidate.stamp.clone()),
            });
        }
        let wrote = |record: &str| {
            let reference = self.origins.get(record).and_then(RecordOrigin::reference);
            reference.is_some_and(|reference| (reference.job, reference.digest.as_str()) == (job, digest))
        };
        let (record, definition, composition, target, origin) = if wrote(FILTER_DRAFT_RECORD) {
            let stamp =
                self.filter_state.draft.as_ref().filter(|stamp| Some(*stamp) == self.filter_state.current.as_ref());
            let stamp = stamp.ok_or_else(|| invalid("a newer filter preparation supersedes the staged filter"))?;
            let (definition, composition, target) = self.checked_draft(workspace)?;
            (FILTER_DRAFT_RECORD, definition, composition, target, RequestOrigin::Editor(stamp.clone()))
        } else if wrote(STRUCTURE_LAYER_ROW) {
            let layer =
                self.record(STRUCTURE_LAYER_ROW).and_then(|value| decode_legacy_layer_predicate(&value.payload));
            let (cell, depth) = layer.ok_or_else(|| invalid("the job's record is no layer predicate"))?;
            let definition = StoredFilter::from_legacy_layer(&self.revision.identity, cell, depth);
            let definition = workspace.check(definition).map_err(Unchecked::into_error)?;
            let origin = RequestOrigin::IndependentLayer;
            (STRUCTURE_LAYER_ROW, definition, FilterComposition::Replace, FilterKind::Query, origin)
        } else {
            return Err(invalid("the predicate names no prepared filter and no record that stands from that job"));
        };
        let mut reads = workspace.reads().clone();
        reads.insert(record.to_owned(), self.filter_read(record)?);
        let resolved = ResolvedFilter { source: source.clone(), reads: reads.into_values().collect() };
        Ok(StagedSource { resolved, definition, composition, target, origin })
    }

    /// Refuses a `FilterRef` argument that names nothing usable now.
    pub(super) fn check_filter_source(&self, source: &Value) -> Result<(), Error> {
        self.resolve_filter_source(source, &mut self.filter_workspace()?).map(|_| ())
    }
}
