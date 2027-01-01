//! What a filter selects and how much that is: one captured request, one evaluation, one count (KN0.9; K2 P5).
//!
//! - A [`FilterPreviewRequest`] is everything a count reads, captured at admission. Nobody can change it, and its
//!   [`RequestId`] says which opening, which job, which editor stamp, which definition and which basis it is for.
//! - [`SyncFilterEvaluator`] and the layer evaluate a request with the same function. Only that function makes a
//!   [`CheckedEvaluation`]: the counts, the definition that `filter.apply` publishes, and the IDs a frozen filter
//!   keeps all come from one pass over the 177,120 positions.
//! - A position has the scope of the first rule that selects it. A named set is evaluated once, after the sets it uses.
//! - Buffers shown for reference are added after the capture, so no stored filter holds one.
//! - The numbers and what they count are one thing: [`Selection`] says for every position which sets it is in, and the
//!   counts, the member lists and a mask for the display are all read from it.
//! - The membership of the applied filter ([`AppliedMembership`]) comes from the same functions. A filter selects
//!   positions; the membership also has the pieces that are in them on the same state ([`MemberSets`]). A host has it
//!   evaluated away from its frames: [`AppliedFilterRequest`] holds all that it reads.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, OnceLock};

use c600_jumble::model::NS;
use c600_jumble::Context;
use c600_kernel::json::{self, Value};
use c600_kernel::{Kernel, Snapshot, PIECES};
use c600_names::{ChoiceRefusal, Members, Names, Object, Situation};

use super::filter_check::NEEDS_NAMES;
use super::locks::Locks;
use super::{JobOutput, MODE};
use crate::filter::{
    decode_layer_counts_view, parse_canonical_layer_text, preview_ref, within_record_limits, DraftFilter,
    FilterBinding, FilterComposition, FilterKind, FilterPreviewBasis, FilterPreviewDeps, FilterRule, ResolvedFilter,
    RuleScope, StoredFilter, StoredFilterError,
};
use crate::receipt::{code, Error, ResultRef, Revision};

/// One preparation in the filter editor. A draft that `filter.edit` stages keeps the stamp of what it was staged from. A
/// preset, a loaded filter and a staged layer predicate get theirs when they are asked for, and a draft that an undo, a
/// redo or a reopen gives back when it comes back. A newer stamp in force retires everything older ones asked for. No
/// record holds a stamp.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EditorStamp {
    /// The stamp's number in this opening.
    pub(super) serial: u64,
    /// The generation the host gave the preparation.
    pub(super) generation: u64,
    /// The candidate it made; `None` for a stamp that belongs to a draft alone.
    pub(super) candidate: Option<u64>,
}

/// Who asked for a filter preview.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RequestOrigin {
    /// The filter editor: a candidate, or the draft staged from one.
    Editor(EditorStamp),
    /// The standing `structure.layer` predicate, which no editor stamp retires.
    IndependentLayer,
}

/// Which request a result answers: the opening, its epoch, the job, who asked, and the digests of the staged
/// definition and of the captured basis. Results, kept previews and running applies are matched by all of them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RequestId {
    pub(super) opening: String,
    pub(super) epoch: u64,
    pub(super) job: u64,
    pub(super) origin: RequestOrigin,
    pub(super) definition: String,
    pub(super) basis: String,
}

impl RequestId {
    /// The `filter.preview` job the request was captured for.
    pub fn job(&self) -> u64 {
        self.job
    }

    pub fn origin(&self) -> &RequestOrigin {
        &self.origin
    }
}

/// The members a rule's `set(name)` stands for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum ResolvedSetInput {
    FrozenPieces(Vec<usize>),
    FrozenPositions(Vec<usize>),
    Query { rules: Vec<FilterRule> },
}

/// Everything besides the model that rules read, as it was when it was captured.
#[derive(Clone, Debug)]
pub(super) struct FilterInputs {
    pub snapshot: Snapshot,
    pub working_orbit: Option<usize>,
    pub selected_piece: Option<usize>,
    /// What is closed, and the positions of it once an evaluation asked for them.
    pub locks: Locks,
    pub held_places: OnceLock<Vec<usize>>,
    pub preview_positions: Vec<usize>,
    /// The named sets, each after every set it uses.
    pub sets: Arc<Vec<(String, ResolvedSetInput)>>,
    pub show_reference_buffers: bool,
}

impl FilterInputs {
    fn situation<'a>(&'a self, kernel: &Kernel, sets: &'a BTreeMap<String, Members>) -> Situation<'a> {
        let protected =
            || self.locks.places_in(kernel, &self.snapshot).into_iter().map(|place| place as usize).collect();
        Situation {
            state: &self.snapshot,
            working: self.working_orbit,
            selected: self.selected_piece,
            protected: self.held_places.get_or_init(protected),
            preview: &self.preview_positions,
            sets,
        }
    }
}

/// The filter that was applied when a request was captured.
#[derive(Clone, Debug)]
pub(super) enum ActiveInput {
    /// None: every position is work.
    None,
    Filter(StoredFilter),
    /// One that cannot be evaluated now, so nothing can be compared with it.
    Unavailable,
}

/// What applying the preview makes durable.
#[derive(Clone, Debug)]
pub(super) enum Publish {
    /// The staged rules composed with the applied ones, as a live query.
    Live(StoredFilter),
    /// The staged definition, frozen before, as it is.
    Kept,
    /// The composed scopes frozen as the draft's target, with the staged rules as their source.
    Capture,
}

/// The contents of a [`FilterPreviewRequest`].
#[derive(Debug)]
pub(super) struct RequestData {
    pub id: RequestId,
    pub basis: FilterPreviewBasis,
    pub revision: Revision,
    pub staged: DraftFilter,
    pub publish: Publish,
    pub active: ActiveInput,
    pub inputs: FilterInputs,
}

/// The immutable request that `filter.preview` captures at admission, before any worker runs. A worker needs only this
/// and an evaluator, and no borrow of the layer. Its parts can be read and not changed:
///
/// ```compile_fail
/// fn change(mut request: c600_command::FilterPreviewRequest, rules: Vec<c600_command::FilterRule>) {
///     request.rules = rules;
/// }
/// ```
#[derive(Clone, Debug)]
pub struct FilterPreviewRequest(pub(super) Arc<RequestData>);

impl FilterPreviewRequest {
    pub fn id(&self) -> &RequestId {
        &self.0.id
    }

    /// The handle the worker's report names the request by. Take it before the work starts, so an error can be
    /// reported too.
    pub fn handle(&self) -> ReportHandle {
        ReportHandle(self.0.id.clone())
    }

    pub fn basis(&self) -> &FilterPreviewBasis {
        &self.0.basis
    }

    /// The revision the counts are for.
    pub fn revision(&self) -> &Revision {
        &self.0.revision
    }

    pub fn snapshot(&self) -> &Snapshot {
        &self.0.inputs.snapshot
    }

    /// The staged definition, how it composes with the applied filter, and what applying it gives.
    pub fn staged(&self) -> &DraftFilter {
        &self.0.staged
    }

    pub fn working_orbit(&self) -> Option<usize> {
        self.0.inputs.working_orbit
    }

    /// The cell and layer of a request for the standing `structure.layer` predicate, which the pinned entry answers.
    pub(super) fn independent_layer(&self) -> Option<(u32, u32)> {
        match self.0.id.origin {
            RequestOrigin::IndependentLayer => self.0.staged.definition.as_layer_predicate(),
            RequestOrigin::Editor(_) => None,
        }
    }
}

/// Names a captured request in a report ([`FilterPreviewRequest::handle`]).
#[derive(Clone, Debug)]
pub struct ReportHandle(pub(super) RequestId);

impl ReportHandle {
    /// What the pinned `.6cs` entry of `filter.preview` returned for the request.
    pub fn entry(&self, output: JobOutput) -> FilterReport {
        FilterReport { id: self.0.clone(), answer: Answer::Entry(output) }
    }

    /// The request's work ended in `error`.
    pub fn failed(&self, error: Error) -> FilterReport {
        FilterReport { id: self.0.clone(), answer: Answer::Failure(error) }
    }

    /// The report of an evaluator's `result`. An evaluation names its own request, whatever handle reports it.
    pub fn report(&self, result: Result<CheckedEvaluation, Error>) -> FilterReport {
        match result {
            Ok(evaluation) => FilterReport::evaluated(evaluation),
            Err(error) => self.failed(error),
        }
    }
}

/// One finished filter preview as its worker reports it (`CommandLayer::finish_filter_preview`): the request it
/// answers with an evaluation, the pinned entry's output, or an error.
#[derive(Clone, Debug)]
pub struct FilterReport {
    pub(super) id: RequestId,
    pub(super) answer: Answer,
}

impl FilterReport {
    /// The report of an evaluation, for the request that the evaluation itself names.
    pub fn evaluated(evaluation: CheckedEvaluation) -> FilterReport {
        FilterReport { id: evaluation.id.clone(), answer: Answer::Evaluation(Box::new(evaluation)) }
    }
}

#[derive(Clone, Debug)]
pub(super) enum Answer {
    Evaluation(Box<CheckedEvaluation>),
    Entry(JobOutput),
    Failure(Error),
}

/// A `(pieces, slots)` count pair.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CountPair {
    pub pieces: usize,
    pub slots: usize,
}

impl CountPair {
    /// How many places `members` has, and how many slots they have.
    pub fn of<'a>(members: impl Iterator<Item = Member<'a>>) -> CountPair {
        members.fold(CountPair::default(), |sum, member| CountPair {
            pieces: sum.pieces + 1,
            slots: sum.slots + member.slots.len(),
        })
    }

    pub fn to_json(self) -> Value {
        json::object([("pieces", Value::Int(self.pieces as i64)), ("slots", Value::Int(self.slots as i64))])
    }

    pub fn from_json(value: &Value) -> Option<CountPair> {
        let fields = value.as_object().filter(|f| f.len() == 2)?;
        let pieces = usize::try_from(fields.get("pieces")?.as_i64()?).ok()?;
        let slots = usize::try_from(fields.get("slots")?.as_i64()?).ok()?;
        Some(CountPair { pieces, slots })
    }
}

/// The whole-piece and slot counts of a filter preview. They are transport data: the layer takes counts only inside a
/// [`CheckedEvaluation`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FilterCounts {
    /// What the staged filter selects by itself, before it is composed.
    pub matched: CountPair,
    pub work: CountPair,
    pub visible: CountPair,
    /// `None` when the currently applied filter is unavailable so no difference counts are invented (P5-09).
    pub added: Option<CountPair>,
    /// `None` when the currently applied filter is unavailable so no difference counts are invented (P5-09).
    pub removed: Option<CountPair>,
    /// The pieces that rules show for reference, and the buffers the display policy shows besides.
    pub reference_only: CountPair,
    pub mandatory_overlays: CountPair,
}

impl FilterCounts {
    pub fn to_json(&self) -> Value {
        json::object([
            ("added", self.added.map_or(Value::Null, CountPair::to_json)),
            ("mandatory_overlays", self.mandatory_overlays.to_json()),
            ("matched", self.matched.to_json()),
            ("reference_only", self.reference_only.to_json()),
            ("removed", self.removed.map_or(Value::Null, CountPair::to_json)),
            ("visible", self.visible.to_json()),
            ("work", self.work.to_json()),
        ])
    }

    pub fn from_json(value: &Value) -> Option<FilterCounts> {
        let fields = value.as_object().filter(|f| f.len() == 7)?;
        let opt_pair = |key: &str| match fields.get(key)? {
            Value::Null => Some(None),
            other => CountPair::from_json(other).map(Some),
        };
        Some(FilterCounts {
            matched: CountPair::from_json(fields.get("matched")?)?,
            work: CountPair::from_json(fields.get("work")?)?,
            visible: CountPair::from_json(fields.get("visible")?)?,
            added: opt_pair("added")?,
            removed: opt_pair("removed")?,
            reference_only: CountPair::from_json(fields.get("reference_only")?)?,
            mandatory_overlays: CountPair::from_json(fields.get("mandatory_overlays")?)?,
        })
    }

    /// The counts, if they can be those of one selection: each within the model, and visible exactly work and
    /// reference together.
    fn sound(self) -> Result<FilterCounts, Error> {
        let pairs = [self.matched, self.work, self.visible, self.reference_only, self.mandatory_overlays];
        let mut all = pairs.into_iter().chain(self.added).chain(self.removed);
        let sum = CountPair {
            pieces: self.work.pieces + self.reference_only.pieces,
            slots: self.work.slots + self.reference_only.slots,
        };
        if all.any(|pair| pair.pieces > PIECES || pair.slots > NS) || self.visible != sum {
            return Err(Error::new(code::NAMED_OBJECT_INVALID, "the filter's counts do not agree with each other"));
        }
        Ok(self)
    }
}

/// What the evaluation of one request found: its counts and the definition that applying it publishes. Only the
/// library's evaluation makes one, so neither can be given from outside:
///
/// ```compile_fail
/// use c600_command::{CheckedEvaluation, FilterCounts};
///
/// fn forge(genuine: CheckedEvaluation) -> CheckedEvaluation {
///     CheckedEvaluation { counts: FilterCounts::default(), ..genuine }
/// }
/// ```
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CheckedEvaluation {
    id: RequestId,
    counts: FilterCounts,
    selection: Arc<Selection>,
    definition: StoredFilter,
}

impl CheckedEvaluation {
    /// The request it answers.
    pub fn request_id(&self) -> &RequestId {
        &self.id
    }

    pub fn counts(&self) -> FilterCounts {
        self.counts
    }

    /// What the counts count.
    pub fn selection(&self) -> &Arc<Selection> {
        &self.selection
    }

    /// The durable definition the request asks for: the composed live query, or the frozen capture.
    pub fn definition(&self) -> &StoredFilter {
        &self.definition
    }
}

/// A completed `filter.preview` job's result as the layer keeps it: its result reference, its dependencies, the
/// filter it resolved, its full captured basis, and its checked evaluation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FilterPreview {
    /// The `filter.preview` job that made it.
    pub job: u64,
    pub result: ResultRef,
    pub deps: FilterPreviewDeps,
    pub resolved: ResolvedFilter,
    /// Full captured dependency basis (A3 rules 9 and 12).
    pub basis: FilterPreviewBasis,
    pub(super) evaluation: CheckedEvaluation,
}

impl FilterPreview {
    /// The `FilterPreviewRef` that names it: its job and the epoch it was made in ([`preview_ref`]).
    pub fn reference(&self) -> Value {
        preview_ref(self.job, self.deps.epoch)
    }

    pub fn request_id(&self) -> &RequestId {
        &self.evaluation.id
    }

    pub fn counts(&self) -> FilterCounts {
        self.evaluation.counts
    }

    /// What the counts count, on the state they were counted on. It is the present one only while the preview is fresh
    /// ([`CommandLayer::filter_fresh`](super::CommandLayer::filter_fresh)).
    pub fn selection(&self) -> &Arc<Selection> {
        &self.evaluation.selection
    }

    /// The definition that `filter.apply` publishes for it (A1 rule 2).
    pub fn definition(&self) -> &StoredFilter {
        &self.evaluation.definition
    }
}

/// A set of places that a filter's evaluation tells apart: the names of [`FilterCounts`]. An applied filter has only
/// `Work`, `ReferenceOnly` and both together, `Visible`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CountedSet {
    Matched,
    Work,
    Visible,
    Added,
    Removed,
    ReferenceOnly,
}

impl CountedSet {
    pub const ALL: [CountedSet; 6] = [
        CountedSet::Matched,
        CountedSet::Work,
        CountedSet::Visible,
        CountedSet::Added,
        CountedSet::Removed,
        CountedSet::ReferenceOnly,
    ];

    /// Its name in the counts' JSON.
    pub fn name(self) -> &'static str {
        match self {
            CountedSet::Matched => "matched",
            CountedSet::Work => "work",
            CountedSet::Visible => "visible",
            CountedSet::Added => "added",
            CountedSet::Removed => "removed",
            CountedSet::ReferenceOnly => "reference_only",
        }
    }

    pub fn of_name(name: &str) -> Option<CountedSet> {
        CountedSet::ALL.into_iter().find(|set| set.name() == name)
    }

    fn bit(self) -> u8 {
        1 << self as u8
    }
}

/// One selected place and what is in it on the selection's state.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Member<'a> {
    pub position: usize,
    /// The piece in it, named by its home.
    pub piece: usize,
    /// The slots of the position, in ascending order.
    pub slots: &'a [u32],
    labels: &'a [i32],
}

impl Member<'_> {
    /// The sticker in each of `slots`, in their order, named by its home.
    pub fn stickers(&self) -> impl Iterator<Item = u32> + '_ {
        self.slots.iter().map(|&slot| self.labels[slot as usize] as u32)
    }
}

/// What one evaluation found, place by place: the sets each position is in, and the piece that was in it on the state it
/// was evaluated on. Every number of the evaluation is counted here, so a number and its members cannot differ.
#[derive(Clone)]
pub struct Selection {
    homes: Arc<HomeSlots>,
    state: Snapshot,
    occupants: Vec<u32>,
    /// For each position the bits of its sets ([`CountedSet::bit`]).
    marks: Vec<u8>,
    /// Whether `Added` and `Removed` are known: not beside an applied filter that cannot be evaluated.
    compared: bool,
}

impl Selection {
    fn knows(&self, set: CountedSet) -> bool {
        self.compared || !matches!(set, CountedSet::Added | CountedSet::Removed)
    }

    /// The state it was evaluated on.
    pub fn state(&self) -> &Snapshot {
        &self.state
    }

    /// Whether `position` is in `set`.
    pub fn has(&self, set: CountedSet, position: usize) -> bool {
        self.marks[position] & set.bit() != 0
    }

    /// The piece in every position, by its home.
    pub fn occupants(&self) -> &[u32] {
        &self.occupants
    }

    /// The positions that `wanted` takes, with what is in them, in ascending order.
    pub fn places(&self, wanted: impl Fn(usize) -> bool) -> impl Iterator<Item = Member<'_>> {
        let member = |position| Member {
            position,
            piece: self.occupants[position] as usize,
            slots: self.homes.of(position),
            labels: self.state.labels(),
        };
        (0..PIECES).filter(move |&position| wanted(position)).map(member)
    }

    /// The members of `set` by ascending position; `None` when the evaluation does not know it.
    pub fn members(&self, set: CountedSet) -> Option<impl Iterator<Item = Member<'_>>> {
        self.knows(set).then(|| self.places(move |position| self.has(set, position)))
    }

    /// How many positions, and so pieces, are in `set`, and how many slots they have.
    pub fn count(&self, set: CountedSet) -> Option<CountPair> {
        self.members(set).map(CountPair::of)
    }

    fn counts(&self) -> Result<FilterCounts, Error> {
        let known = |set| self.count(set).unwrap_or_default();
        FilterCounts {
            matched: known(CountedSet::Matched),
            work: known(CountedSet::Work),
            visible: known(CountedSet::Visible),
            added: self.count(CountedSet::Added),
            removed: self.count(CountedSet::Removed),
            reference_only: known(CountedSet::ReferenceOnly),
            // No overlay is among an evaluation's inputs.
            mandatory_overlays: CountPair::default(),
        }
        .sound()
    }

    fn sets(&self, set: CountedSet) -> MemberSets {
        let mut sets = MemberSets::default();
        for member in self.members(set).into_iter().flatten() {
            sets.positions.insert(member.position as u32);
            sets.pieces.insert(member.piece as u32);
            sets.slots.extend(member.slots);
            sets.stickers.extend(member.stickers());
        }
        sets
    }
}

impl PartialEq for Selection {
    fn eq(&self, other: &Selection) -> bool {
        self.compared == other.compared
            && self.state.digest() == other.state.digest()
            && self.marks == other.marks
            && self.occupants == other.occupants
    }
}

impl Eq for Selection {}

impl std::fmt::Debug for Selection {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Selection").field("state", &self.state.digest()).field("counts", &self.counts()).finish()
    }
}

/// All that the applied filter's membership reads, captured on one state, so that a worker can evaluate it without the
/// layer ([`SyncFilterEvaluator::applied`]). `CommandLayer::applied_filter_stands` says whether it is still the present.
#[derive(Clone, Debug)]
pub struct AppliedFilterRequest(pub(super) Arc<AppliedData>);

/// The contents of an [`AppliedFilterRequest`].
#[derive(Debug)]
pub(super) struct AppliedData {
    pub basis: FilterPreviewBasis,
    pub revision: Revision,
    pub definition: Arc<StoredFilter>,
    pub inputs: FilterInputs,
}

impl AppliedFilterRequest {
    /// The revision it is for.
    pub fn revision(&self) -> &Revision {
        &self.0.revision
    }

    pub fn definition(&self) -> &StoredFilter {
        &self.0.definition
    }

    /// Whether both are the same capture, and not only an equal one.
    pub fn is(&self, other: &AppliedFilterRequest) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

/// What a filter selects on one state, by place and by identity. Positions and slots are places. Pieces and stickers are
/// what is in those places on that state, each named by its home, as the display names them. After a move a piece is in
/// another position than its own, so neither kind may be read for the other. There are as many pieces as positions and
/// as many stickers as slots.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MemberSets {
    /// The selected positions (`0..PIECES`).
    pub positions: BTreeSet<u32>,
    /// The slots of `positions` (`0..SLOTS`).
    pub slots: BTreeSet<u32>,
    /// The pieces that are in `positions` (`0..PIECES`).
    pub pieces: BTreeSet<u32>,
    /// The stickers that are in `slots`, those of `pieces` (`0..SLOTS`).
    pub stickers: BTreeSet<u32>,
}

/// Resolved membership of an applied filter on the current state (P5-09). What it shows is both sets together; no
/// position is in both.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AppliedMembership {
    /// Single-layer `(cell, layer)` metadata when the filter is a single canonical work-layer predicate.
    pub layer: Option<(u32, u32)>,
    /// What counts as interactive eligible work.
    pub work: MemberSets,
    /// What is shown for reference only.
    pub reference: MemberSets,
}

/// The counting interface the host installs on `CommandLayer` (`set_filter_evaluator`). It says where and when a
/// request is evaluated; the result comes from [`SyncFilterEvaluator`], since nothing else makes a
/// [`CheckedEvaluation`].
pub trait FilterEvaluator: Send + Sync {
    fn evaluate(&self, request: &FilterPreviewRequest) -> Result<CheckedEvaluation, Error>;

    /// Optional exact model context owned by the evaluator, allowing `CommandLayer` filter preparation to reuse it
    /// when no separate context was pinned.
    fn exact_context(&self) -> Option<Arc<Context>> {
        None
    }
}

/// The library's evaluation as a [`FilterEvaluator`], on the caller's thread: it holds the model's tables and needs no
/// layer, so a host may run it on a worker.
pub struct SyncFilterEvaluator {
    kernel: Arc<Kernel>,
    exact: Arc<Context>,
    names: Names,
    homes: Arc<HomeSlots>,
}

impl SyncFilterEvaluator {
    pub fn new(kernel: Arc<Kernel>, exact: Arc<Context>) -> Result<SyncFilterEvaluator, Error> {
        let names =
            Names::new(kernel.clone(), exact.clone()).map_err(|err| Error::new(code::NAMED_OBJECT_INVALID, err.0))?;
        let homes = Arc::new(HomeSlots::of_model(&exact.model.slot_piece));
        Ok(SyncFilterEvaluator { kernel, exact, names, homes })
    }

    /// The name of `object` in its full typed form, as a filter reads it.
    pub fn typed_name(&self, object: Object) -> Option<String> {
        self.names.typed(object)
    }

    fn tables(&self) -> FilterTables<'_> {
        FilterTables { kernel: &self.kernel, homes: &self.homes, names: Some(&self.names) }
    }

    pub(super) fn names(&self) -> &Names {
        &self.names
    }

    pub(super) fn places_of(&self, slots: &[i32]) -> Vec<usize> {
        self.homes.places_of(slots)
    }

    /// The places that the rules of `definition` select on `inputs`, as its work or for reference.
    pub(super) fn selected(
        &self,
        definition: &StoredFilter,
        inputs: &FilterInputs,
    ) -> Result<impl Iterator<Item = usize>, Error> {
        let tables = self.tables();
        let sets = tables.named_sets(inputs)?;
        let scopes = tables.scopes(definition, &inputs.situation(tables.kernel, &sets))?;
        Ok(scopes.into_iter().enumerate().filter_map(|(place, scope)| scope.map(|_| place)))
    }

    /// What the applied filter shows on the captured state: its `Work`, its `ReferenceOnly` and both, `Visible`.
    pub fn applied(&self, request: &AppliedFilterRequest) -> Result<Selection, Error> {
        self.tables().applied(request)
    }
}

impl FilterEvaluator for SyncFilterEvaluator {
    fn exact_context(&self) -> Option<Arc<Context>> {
        Some(self.exact.clone())
    }

    fn evaluate(&self, request: &FilterPreviewRequest) -> Result<CheckedEvaluation, Error> {
        evaluate_request(request, self.tables())
    }
}

/// The home slots of every position. The exact model and the kernel give the same table; a session without an exact
/// model has only the kernel's.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct HomeSlots {
    /// Where each position's slots begin in `slots`, and the end of the last one's.
    first: Vec<u32>,
    /// The slots of every position in turn, each position's in ascending order.
    slots: Vec<u32>,
    /// The position of every slot.
    position: Vec<u32>,
}

impl HomeSlots {
    /// The table of the exact model's `slot_piece`, the position of every slot.
    pub(super) fn of_model(slot_piece: &[u32]) -> HomeSlots {
        let mut first = vec![0; PIECES + 1];
        for &position in slot_piece {
            first[position as usize + 1] += 1;
        }
        for position in 0..PIECES {
            first[position + 1] += first[position];
        }
        let mut next = first.clone();
        let mut slots = vec![0; slot_piece.len()];
        for (slot, &position) in slot_piece.iter().enumerate() {
            let at = &mut next[position as usize];
            slots[*at as usize] = slot as u32;
            *at += 1;
        }
        HomeSlots { first, slots, position: slot_piece.to_vec() }
    }

    /// The same table from the kernel's piece rows.
    pub(super) fn of_kernel(kernel: &Kernel) -> Result<HomeSlots, Error> {
        let pieces: Vec<i64> = (0..PIECES as i64).collect();
        let rows = kernel.positions(&kernel.solved(), &pieces)?;
        let mut position = vec![0; NS];
        for row in &rows {
            for &slot in &row.home {
                position[slot as usize] = row.piece as u32;
            }
        }
        Ok(HomeSlots::of_model(&position))
    }

    /// The position whose home slots `slot` is among.
    pub(super) fn position_of(&self, slot: usize) -> usize {
        self.position[slot] as usize
    }

    /// The positions of `slots`, ascending and each once.
    pub(super) fn places_of(&self, slots: &[i32]) -> Vec<usize> {
        let mut positions: Vec<usize> = slots.iter().map(|&slot| self.position_of(slot as usize)).collect();
        positions.sort_unstable();
        positions.dedup();
        positions
    }

    /// The home slots of `position`.
    pub(super) fn of(&self, position: usize) -> &[u32] {
        &self.slots[self.first[position] as usize..self.first[position + 1] as usize]
    }

    /// The piece in every position of `state`. A state with a position that holds parts of two pieces, or a piece in
    /// two positions, is refused.
    fn occupants(&self, state: &Snapshot) -> Result<Vec<usize>, Error> {
        let labels = state.labels();
        let mut held = vec![false; PIECES];
        (0..PIECES)
            .map(|position| {
                let mut pieces = self.of(position).iter().map(|&slot| self.position[labels[slot as usize] as usize]);
                let piece = pieces.next().filter(|first| pieces.all(|piece| piece == *first)).map(|p| p as usize);
                piece.filter(|&piece| !std::mem::replace(&mut held[piece], true)).ok_or_else(|| {
                    Error::new(code::NAMED_OBJECT_INVALID, "the state does not hold one whole piece in every position")
                })
            })
            .collect()
    }
}

/// The scope a filter gives each position, `None` where it selects nothing.
type Scopes = Vec<Option<RuleScope>>;

/// The model as an evaluation reads it. Without names only a canonical work-layer predicate can be evaluated.
#[derive(Clone, Copy)]
pub(super) struct FilterTables<'a> {
    pub kernel: &'a Kernel,
    pub homes: &'a Arc<HomeSlots>,
    pub names: Option<&'a Names>,
}

impl FilterTables<'_> {
    /// The members of the captured named sets. A set takes a query's work, never what it shows for reference.
    fn named_sets(&self, inputs: &FilterInputs) -> Result<BTreeMap<String, Members>, Error> {
        let mut sets = BTreeMap::new();
        for (name, input) in inputs.sets.iter() {
            let members = match input {
                ResolvedSetInput::FrozenPieces(pieces) => Members::Pieces(pieces.clone()),
                ResolvedSetInput::FrozenPositions(positions) => Members::Positions(positions.clone()),
                ResolvedSetInput::Query { rules } => {
                    let scopes = self.rule_scopes(rules, &inputs.situation(self.kernel, &sets))?;
                    let work = |(position, scope)| (scope == Some(RuleScope::Work)).then_some(position);
                    Members::Positions(scopes.into_iter().enumerate().filter_map(work).collect())
                }
            };
            sets.insert(name.clone(), members);
        }
        Ok(sets)
    }

    /// The scopes of ordered rules: the first rule that selects a position decides.
    fn rule_scopes(&self, rules: &[FilterRule], situation: &Situation<'_>) -> Result<Scopes, Error> {
        let mut scopes = vec![None; PIECES];
        for rule in rules {
            let mut claim = |position: usize| {
                scopes[position].get_or_insert(rule.scope);
            };
            if let Some((cell, layer)) = parse_canonical_layer_text(&rule.text) {
                let members = self.kernel.layer_members(i64::from(cell), i64::from(layer))?;
                members.pieces.iter().for_each(|&position| claim(position as usize));
                continue;
            }
            let names = self.names.ok_or_else(|| Error::new(code::ROW_NOT_BUILT, NEEDS_NAMES))?;
            let filter = names
                .read_filter(&rule.text, None)
                .map_err(|refusal| Error::new(code::NAMED_OBJECT_INVALID, refusal.to_string()))?;
            let mask = names.choose(&filter, situation).map_err(choice_error)?;
            mask.into_iter().enumerate().filter(|(_, selected)| *selected).for_each(|(position, _)| claim(position));
        }
        Ok(scopes)
    }

    /// The scopes of a definition: a query's rules, frozen positions as they are, frozen pieces where they are now.
    fn scopes(&self, definition: &StoredFilter, situation: &Situation<'_>) -> Result<Scopes, Error> {
        if definition.kind == FilterKind::Query {
            return self.rule_scopes(&definition.rules, situation);
        }
        let mut by_id = vec![None; PIECES];
        for (ids, scope) in [(&definition.members, RuleScope::Work), (&definition.references, RuleScope::Reference)] {
            ids.iter().flatten().for_each(|&id| by_id[id as usize] = Some(scope));
        }
        if definition.kind == FilterKind::Position {
            return Ok(by_id);
        }
        Ok(self.homes.occupants(situation.state)?.into_iter().map(|piece| by_id[piece]).collect())
    }

    /// The IDs a frozen filter keeps of `scopes`, as its work and its reference IDs, each ascending: the positions, or
    /// the pieces that are in them.
    fn frozen_ids(&self, kind: FilterKind, scopes: &Scopes, state: &Snapshot) -> Result<(Vec<u64>, Vec<u64>), Error> {
        let mut by_id = scopes.clone();
        if kind == FilterKind::Identity {
            for (piece, &scope) in self.homes.occupants(state)?.into_iter().zip(scopes) {
                by_id[piece] = scope;
            }
        }
        let ids = |wanted: RuleScope| {
            let of = |(id, scope): (usize, &Option<RuleScope>)| (*scope == Some(wanted)).then_some(id as u64);
            by_id.iter().enumerate().filter_map(of).collect()
        };
        Ok((ids(RuleScope::Work), ids(RuleScope::Reference)))
    }

    /// The working orbit's buffers that no rule selects, when the display policy shows them for reference.
    fn shown_buffers(&self, scopes: &Scopes, inputs: &FilterInputs) -> BTreeSet<usize> {
        let orbit = inputs.working_orbit.filter(|_| inputs.show_reference_buffers);
        let buffers = orbit.and_then(|orbit| self.kernel.orbit_buffers(orbit));
        buffers.into_iter().flatten().filter(|&position| scopes[position].is_none()).collect()
    }

    /// The one pass that every number and every member comes from: `result`, the composed scopes, with the buffers shown
    /// beside them, what `staged` selects by itself, and the applied filter's scopes on the same state, or `None` when
    /// nothing can be compared with them.
    fn select(
        &self,
        staged: &Scopes,
        result: &Scopes,
        active: Option<&Scopes>,
        inputs: &FilterInputs,
    ) -> Result<Selection, Error> {
        let shown = self.shown_buffers(result, inputs);
        let sets = |position: usize| {
            let work = |scopes: &Scopes| scopes[position] == Some(RuleScope::Work);
            let (is, was) = (work(result), active.is_some_and(work));
            let reference = result[position] == Some(RuleScope::Reference) || shown.contains(&position);
            [
                (CountedSet::Matched, staged[position].is_some()),
                (CountedSet::Work, is),
                (CountedSet::Visible, is || reference),
                (CountedSet::Added, active.is_some() && is && !was),
                (CountedSet::Removed, was && !is),
                (CountedSet::ReferenceOnly, reference),
            ]
        };
        let bits = |position| sets(position).iter().filter(|(_, is)| *is).fold(0, |bits, (set, _)| bits | set.bit());
        Ok(Selection {
            homes: self.homes.clone(),
            state: inputs.snapshot.clone(),
            occupants: self.homes.occupants(&inputs.snapshot)?.into_iter().map(|piece| piece as u32).collect(),
            marks: (0..PIECES).map(bits).collect(),
            compared: active.is_some(),
        })
    }

    /// What an applied definition selects on the captured inputs, with the buffers shown beside it for reference.
    pub(super) fn applied(&self, request: &AppliedFilterRequest) -> Result<Selection, Error> {
        let AppliedData { definition, inputs, basis, .. } = &*request.0;
        self.check_model(basis, inputs)?;
        let sets = self.named_sets(inputs)?;
        let scopes = self.scopes(definition, &inputs.situation(self.kernel, &sets))?;
        self.select(&scopes, &scopes, None, inputs)
    }

    /// The membership of the applied filter that `request` captured.
    pub(super) fn membership(&self, request: &AppliedFilterRequest) -> Result<AppliedMembership, Error> {
        let selection = self.applied(request)?;
        Ok(AppliedMembership {
            layer: request.definition().as_layer_predicate(),
            work: selection.sets(CountedSet::Work),
            reference: selection.sets(CountedSet::ReferenceOnly),
        })
    }

    /// A retained filter needs Jumble off, and the tables must be those of the captured model.
    fn check_model(&self, basis: &FilterPreviewBasis, inputs: &FilterInputs) -> Result<(), Error> {
        if basis.mode != MODE {
            let detail = "a retained filter is evaluated with Jumble off";
            return Err(Error::new(code::RETAINED_TOOL_NEEDS_JUMBLE_OFF, detail));
        }
        let model = self.kernel.identity().model_id;
        if basis.model != model || inputs.snapshot.model_id() != model {
            let detail = "the filter evaluation's request belongs to another model";
            return Err(Error::new(c600_kernel::codes::IDENTITY_MISMATCH, detail));
        }
        Ok(())
    }
}

/// How the applied filter's scope of a position and the staged filter's compose (P5-10). What a rule shows for
/// reference never becomes work. The rules that [`composed_rules`] writes give the same scopes.
fn compose_scope(
    composition: FilterComposition,
    active: Option<RuleScope>,
    staged: Option<RuleScope>,
) -> Option<RuleScope> {
    match composition {
        FilterComposition::Replace => staged,
        FilterComposition::Intersect => match (active, staged) {
            (Some(RuleScope::Work), Some(RuleScope::Work)) => Some(RuleScope::Work),
            (Some(_), Some(_)) => Some(RuleScope::Reference),
            _ => None,
        },
        FilterComposition::Union => active.or(staged),
        FilterComposition::Subtract => active.filter(|_| staged.is_none()),
    }
}

/// The rules of a live query that composes the staged rules with the applied ones, in the order that keeps the first
/// match and its style (P5-10); no applied filter means that every position is work.
pub(super) fn composed_rules(
    active: Option<&[FilterRule]>,
    staged: &[FilterRule],
    composition: FilterComposition,
) -> Vec<FilterRule> {
    let any_staged = match staged {
        [only] => only.text.clone(),
        many => many.iter().map(|rule| format!("({})", rule.text)).collect::<Vec<_>>().join(" | "),
    };
    match (composition, active) {
        (FilterComposition::Replace, _) | (FilterComposition::Intersect, None) => staged.to_vec(),
        (FilterComposition::Union, None) => vec![FilterRule::work("all")],
        (FilterComposition::Subtract, None) => vec![FilterRule::work(format!("!({any_staged})"))],
        (FilterComposition::Union, Some(active)) => active.iter().chain(staged).cloned().collect(),
        (FilterComposition::Subtract, Some(active)) => {
            let rest = |rule: &FilterRule| format!("({}) & !({any_staged})", rule.text);
            active.iter().map(|rule| FilterRule { text: rest(rule), ..rule.clone() }).collect()
        }
        (FilterComposition::Intersect, Some(active)) => {
            let both = |rule: &FilterRule, text: &str| format!("({}) & ({text})", rule.text);
            let compose = |rule: &FilterRule| -> Vec<FilterRule> {
                if rule.scope == RuleScope::Reference {
                    return vec![FilterRule { text: both(rule, &any_staged), ..rule.clone() }];
                }
                let with = |other: &FilterRule| FilterRule {
                    text: both(rule, &other.text),
                    scope: other.scope,
                    style: rule.style.clone().or_else(|| other.style.clone()),
                };
                staged.iter().map(with).collect()
            };
            active.iter().flat_map(compose).collect()
        }
    }
}

/// Evaluates a captured request: the one way to a [`CheckedEvaluation`].
pub(super) fn evaluate_request(
    request: &FilterPreviewRequest,
    tables: FilterTables<'_>,
) -> Result<CheckedEvaluation, Error> {
    let RequestData { id, basis, revision, staged, publish, active, inputs } = &*request.0;
    tables.check_model(basis, inputs)?;
    let sets = tables.named_sets(inputs)?;
    let situation = inputs.situation(tables.kernel, &sets);
    let staged_scopes = tables.scopes(&staged.definition, &situation)?;
    let active = match active {
        ActiveInput::None => Some(vec![Some(RuleScope::Work); PIECES]),
        ActiveInput::Filter(definition) => Some(tables.scopes(definition, &situation)?),
        ActiveInput::Unavailable => None,
    };
    let result = match publish {
        Publish::Kept => staged_scopes.clone(),
        Publish::Live(query) if query.rules == staged.definition.rules => staged_scopes.clone(),
        Publish::Live(query) => tables.scopes(query, &situation)?,
        Publish::Capture => {
            let compose = |(position, &scope): (usize, &Option<RuleScope>)| {
                compose_scope(staged.composition, active.as_ref().and_then(|active| active[position]), scope)
            };
            staged_scopes.iter().enumerate().map(compose).collect()
        }
    };
    let definition = match publish {
        Publish::Kept => staged.definition.clone(),
        Publish::Live(query) => query.clone(),
        Publish::Capture => {
            let (members, references) = tables.frozen_ids(staged.target, &result, &inputs.snapshot)?;
            let bindings = staged.definition.bindings.iter().filter(|binding| FilterBinding::is_object(binding));
            let bindings = bindings.cloned().collect();
            let rules = staged.definition.rules.clone();
            StoredFilter::frozen(staged.target, rules, bindings, members, references, revision.clone())
                .map_err(StoredFilterError::into_command_error)?
        }
    };
    let selection = Arc::new(tables.select(&staged_scopes, &result, active.as_ref(), inputs)?);
    Ok(CheckedEvaluation { id: id.clone(), counts: selection.counts()?, selection, definition })
}

/// Checks what the pinned `.6cs` entry of `filter.preview` returned: no record, and one view that names the request's
/// cell and layer with the kernel's counts for them. The digest of the output may be made only after this.
pub(super) fn check_entry(request: &FilterPreviewRequest, output: &JobOutput, kernel: &Kernel) -> Result<(), Error> {
    let invalid = |detail: &str| Error::new(code::NAMED_OBJECT_INVALID, detail);
    let Some((cell, layer)) = request.independent_layer() else {
        return Err(invalid("the filter preview needs an evaluation; an entry counts only a standing layer"));
    };
    let [view] = &output.views[..] else {
        return Err(invalid("the filter preview's entry publishes its one counts view"));
    };
    if !output.records.is_empty() || !within_record_limits(&output.value, "") {
        return Err(invalid("the filter preview's entry publishes its one counts view and nothing else"));
    }
    let view =
        decode_layer_counts_view(view).ok_or_else(|| invalid("the filter preview's counts view is malformed"))?;
    let counts = kernel.layer_counts(i64::from(cell), i64::from(layer))?;
    if view != (cell, layer, counts.pieces, counts.slots) {
        return Err(invalid("the filter preview's counts view is not that of the captured cell and layer"));
    }
    Ok(())
}

fn choice_error(refusal: ChoiceRefusal) -> Error {
    let code = match refusal {
        ChoiceRefusal::OtherModel => c600_kernel::codes::IDENTITY_MISMATCH,
        ChoiceRefusal::SplitPiece
        | ChoiceRefusal::NoWorkingOrbit
        | ChoiceRefusal::NoSuchSet(_)
        | ChoiceRefusal::OutOfRange => code::NAMED_OBJECT_INVALID,
    };
    Error::new(code, refusal.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    const WORK: Option<RuleScope> = Some(RuleScope::Work);
    const SHOWN: Option<RuleScope> = Some(RuleScope::Reference);

    #[test]
    fn what_is_shown_for_reference_never_becomes_work() {
        use FilterComposition::{Intersect, Replace, Subtract, Union};
        let table = [
            (Replace, [[None, WORK, SHOWN], [None, WORK, SHOWN], [None, WORK, SHOWN]]),
            (Intersect, [[None, None, None], [None, WORK, SHOWN], [None, SHOWN, SHOWN]]),
            (Union, [[None, WORK, SHOWN], [WORK, WORK, WORK], [SHOWN, SHOWN, SHOWN]]),
            (Subtract, [[None, None, None], [WORK, None, None], [SHOWN, None, None]]),
        ];
        for (composition, rows) in table {
            for (active, row) in [None, WORK, SHOWN].into_iter().zip(rows) {
                for (staged, expected) in [None, WORK, SHOWN].into_iter().zip(row) {
                    assert_eq!(compose_scope(composition, active, staged), expected, "{composition:?}");
                }
            }
        }
    }

    #[test]
    fn counts_that_disagree_are_refused() {
        let pair = |pieces, slots| CountPair { pieces, slots };
        let sound = FilterCounts {
            work: pair(3, 4),
            reference_only: pair(1, 2),
            visible: pair(4, 6),
            ..FilterCounts::default()
        };
        assert_eq!(sound.sound().unwrap(), sound);
        assert!(FilterCounts { visible: pair(4, 5), ..sound }.sound().is_err());
        assert!(FilterCounts { matched: pair(PIECES + 1, 0), ..sound }.sound().is_err());
        assert!(FilterCounts { added: Some(pair(0, NS + 1)), ..sound }.sound().is_err());
    }
}
