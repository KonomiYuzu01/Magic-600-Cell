//! The one check of a stored filter, and the graph of named sets it reaches (K2 P5).
//!
//! - [`check_filter_record`] is the only way from a stored record to a usable definition. Writing, reading, replaying,
//!   adopting and displaying a filter all use it. It reads the record by borrow first (`preflight_filter_record`), then
//!   checks what the definition means: every rule in canonical text, the stored object bindings exactly those the
//!   rules name, and the stored named bindings exactly those the rules reach.
//! - The model's names are needed for that. Without them a definition is [`FilterCheck::AwaitingNames`] and gives no
//!   reference and no membership, except a single canonical work-layer predicate, which its text alone settles.
//! - [`FilterWorkspace`] is the workspace as one check reads it. It resolves each name once, however many definitions
//!   reach it, and may hold one proposed saved filter in place of what stands under its name, so a save is checked
//!   against the graph it would make.

use std::collections::{BTreeMap, BTreeSet};

use c600_kernel::json::Value;
use c600_names::{FilterRefusal, Names};

use super::filter_eval::ResolvedSetInput;
use super::origins::RecordOrigin;
use crate::filter::{
    checked_filter_read, note_digest, preflight_filter_record, saved_filter_record, unusable_read, FilterAtomDeps,
    FilterBinding, FilterComposition, FilterKind, FilterRecordView, FilterRule, FilterSetProvider, FilterUnavailable,
    SavedFilter, StoredFilter, StoredFilterError, MAX_FILTER_BINDINGS, MAX_FILTER_CHAIN_DEPTH, MAX_FILTER_GRAPH_NODES,
    MAX_FILTER_RULES,
};
use crate::receipt::{code, digest, Error};
use crate::sets::{preflight_saved_set, saved_set_record};
use crate::workspace::{RecordRead, RecordValue, WorkspaceRecord};

/// What reading or staging a filter without the model's names is refused with.
pub(super) const NEEDS_NAMES: &str =
    "a filter needs an exact model context (`set_filter_context`, `pin_menu`, or `set_filter_evaluator`)";

/// A definition that passed the one check: the only form in which a stored or staged filter is used.
#[derive(Clone, Debug)]
pub(super) struct CheckedDefinition {
    definition: StoredFilter,
    deps: FilterAtomDeps,
    names: BTreeSet<String>,
}

impl CheckedDefinition {
    pub(super) fn definition(&self) -> &StoredFilter {
        &self.definition
    }

    pub(super) fn into_definition(self) -> StoredFilter {
        self.definition
    }

    /// The dynamic atoms it reads, its named sets' included.
    pub(super) fn deps(&self) -> &FilterAtomDeps {
        &self.deps
    }

    /// Every named set and saved filter it reaches.
    pub(super) fn names(&self) -> &BTreeSet<String> {
        &self.names
    }
}

/// A stored record that passed the check; a draft with its composition and target.
#[derive(Clone, Debug)]
pub(super) struct CheckedRecord {
    pub definition: CheckedDefinition,
    pub staged: Option<(FilterComposition, FilterKind)>,
}

/// What [`check_filter_record`] finds in a record whose form is sound.
#[derive(Clone, Debug)]
pub(super) enum FilterCheck {
    Checked(Box<CheckedRecord>),
    /// `filter.apply` as sessions wrote it before `filter-1`: only the layer knows the preview it names.
    Legacy {
        epoch: u64,
        job: u64,
    },
    AwaitingNames,
    Unavailable(FilterUnavailable),
}

impl FilterCheck {
    /// The checked record, or the refusal of a row that needs it.
    pub(super) fn usable(self) -> Result<CheckedRecord, Error> {
        let why = match self {
            FilterCheck::Checked(record) => return Ok(*record),
            FilterCheck::AwaitingNames => return Err(Unchecked::AwaitingNames.into_error()),
            FilterCheck::Legacy { .. } => "it is a reference from before stored filters".to_owned(),
            FilterCheck::Unavailable(FilterUnavailable::OtherModel) => {
                let detail = "the stored filter belongs to another model";
                return Err(Error::new(c600_kernel::codes::IDENTITY_MISMATCH, detail));
            }
            FilterCheck::Unavailable(why) => why.to_string(),
        };
        Err(Error::new(code::NAMED_OBJECT_INVALID, format!("the stored filter cannot be used: {why}")))
    }
}

/// Why a definition is not usable.
#[derive(Clone, Debug)]
pub(super) enum Unchecked {
    AwaitingNames,
    /// Its own text, bindings or target do not agree.
    Form(String),
    /// Something it depends on is missing, ambiguous, changed, or not usable itself.
    Dependency(Error),
}

impl Unchecked {
    pub(super) fn into_error(self) -> Error {
        match self {
            Unchecked::AwaitingNames => Error::new(code::ROW_NOT_BUILT, NEEDS_NAMES),
            Unchecked::Form(detail) => StoredFilterError::Malformed(detail).into_command_error(),
            Unchecked::Dependency(error) => error,
        }
    }
}

fn form(detail: &str) -> Unchecked {
    Unchecked::Form(detail.to_owned())
}

fn dependency(detail: String) -> Unchecked {
    Unchecked::Dependency(Error::new(code::NAMED_OBJECT_INVALID, detail))
}

/// Checks the reserved filter record `record` in `workspace`. An error is damage in the record's form, which journal
/// admission refuses; every other finding is the record's own state.
pub(super) fn check_filter_record(
    record: &str,
    value: &RecordValue,
    workspace: &mut FilterWorkspace<'_>,
) -> Result<FilterCheck, StoredFilterError> {
    let view = preflight_filter_record(record, &value.payload, &value.provenance, workspace.model)?;
    let (definition, staged) = match view {
        FilterRecordView::Legacy { epoch, job } => return Ok(FilterCheck::Legacy { epoch, job }),
        FilterRecordView::Unusable(why) => return Ok(FilterCheck::Unavailable(why.into())),
        FilterRecordView::Definition(definition) => (definition.decode(), None),
        FilterRecordView::Saved(saved) => (saved.definition().decode(), None),
        FilterRecordView::Draft(draft) => {
            if !draft.target_agrees() {
                let detail = "a frozen definition is staged only as what it is, and replaces".to_owned();
                return Ok(FilterCheck::Unavailable(FilterUnavailable::Form(detail)));
            }
            let draft = draft.decode();
            (draft.definition, Some((draft.composition, draft.target)))
        }
    };
    Ok(match workspace.check(definition) {
        Ok(definition) => FilterCheck::Checked(Box::new(CheckedRecord { definition, staged })),
        Err(Unchecked::AwaitingNames) => FilterCheck::AwaitingNames,
        Err(Unchecked::Form(detail)) => FilterCheck::Unavailable(FilterUnavailable::Form(detail)),
        Err(Unchecked::Dependency(error)) => {
            FilterCheck::Unavailable(FilterUnavailable::DependencyChanged(error.detail))
        }
    })
}

/// What the rules of a definition say, read with the model's names.
pub(super) struct ReadRules {
    /// The rules in canonical text.
    pub rules: Vec<FilterRule>,
    /// The objects they name, sorted and distinct.
    pub objects: Vec<FilterBinding>,
    /// The sets they name directly.
    pub sets: BTreeSet<String>,
    pub deps: FilterAtomDeps,
}

impl ReadRules {
    pub(super) fn of(rules: &[FilterRule], names: &Names, working: Option<usize>) -> Result<ReadRules, FilterRefusal> {
        let mut read = ReadRules {
            rules: Vec::with_capacity(rules.len()),
            objects: Vec::new(),
            sets: BTreeSet::new(),
            deps: FilterAtomDeps::default(),
        };
        for rule in rules {
            let filter = names.read_filter(&rule.text, working)?;
            read.deps.merge_filter(&filter);
            read.objects.extend(filter.bound_objects().into_iter().filter_map(FilterBinding::from_object));
            read.sets.extend(filter.set_names().into_iter().map(str::to_owned));
            read.rules.push(FilterRule { text: filter.text().to_owned(), ..rule.clone() });
        }
        read.objects.sort();
        read.objects.dedup();
        Ok(read)
    }

    /// The one predicate that its text alone settles, for a workspace without names.
    fn of_layer(definition: &StoredFilter) -> Option<ReadRules> {
        definition.as_layer_predicate()?;
        Some(ReadRules {
            rules: definition.rules.clone(),
            objects: definition.bindings.clone(),
            sets: BTreeSet::new(),
            deps: FilterAtomDeps::default(),
        })
    }
}

/// How a check finds the sets a stored query names directly.
#[derive(Clone, Copy)]
enum Reading<'a> {
    /// From its rules, with the model's names. Only this reading makes a definition usable.
    Rules(Option<&'a Names>),
    /// From its stored bindings alone: the durable facts that a replay checks before any names exist. Every set a
    /// query reaches is among its bindings, so the graph has the same cycles, the same depth and the same size.
    Bindings,
}

/// One named set or saved filter as the workspace holds it, with everything it reaches.
#[derive(Clone, Debug)]
struct GraphNode {
    binding: FilterBinding,
    /// Every name it reaches, itself excluded.
    names: BTreeSet<String>,
    /// The longest chain that starts at it; 1 for a frozen set.
    height: usize,
    deps: FilterAtomDeps,
    input: ResolvedSetInput,
}

/// A saved query whose dependencies are being resolved.
struct OpenNode {
    name: String,
    depth: usize,
    read: ReadRules,
    pending: Vec<String>,
    definition: StoredFilter,
    provider_digest: String,
    origin: u64,
}

/// What a query reaches.
struct Closure {
    names: BTreeSet<String>,
    height: usize,
    deps: FilterAtomDeps,
}

/// The workspace as one check reads it.
pub(super) struct FilterWorkspace<'a> {
    records: &'a BTreeMap<String, WorkspaceRecord>,
    origins: &'a BTreeMap<String, RecordOrigin>,
    pub(super) model: &'a str,
    reading: Reading<'a>,
    /// A saved filter that a save would write, read in place of the record that stands under its name.
    proposed: Option<&'a SavedFilter>,
    nodes: BTreeMap<String, GraphNode>,
    /// The resolved names, each after every name it reaches.
    order: Vec<String>,
    /// Every record looked at for a name, absent and unusable ones included.
    reads: BTreeMap<String, RecordRead>,
}

impl<'a> FilterWorkspace<'a> {
    pub(super) fn new(
        records: &'a BTreeMap<String, WorkspaceRecord>,
        origins: &'a BTreeMap<String, RecordOrigin>,
        model: &'a str,
        names: Option<&'a Names>,
    ) -> FilterWorkspace<'a> {
        FilterWorkspace {
            records,
            origins,
            model,
            reading: Reading::Rules(names),
            proposed: None,
            nodes: BTreeMap::new(),
            order: Vec::new(),
            reads: BTreeMap::new(),
        }
    }

    /// The same workspace read by its durable facts alone, for a replay. It makes no definition usable.
    pub(super) fn durable(
        records: &'a BTreeMap<String, WorkspaceRecord>,
        origins: &'a BTreeMap<String, RecordOrigin>,
        model: &'a str,
    ) -> FilterWorkspace<'a> {
        FilterWorkspace { reading: Reading::Bindings, ..FilterWorkspace::new(records, origins, model, None) }
    }

    /// The value record `name` holds.
    pub(super) fn value(&self, name: &str) -> Option<&'a RecordValue> {
        self.records.get(name).and_then(|record| record.value.as_deref())
    }

    /// Checks the workspace that saving `saved` would make: from its own name, over everything it reaches. A name that
    /// a saved set holds, a name the definition reaches itself, a cycle and a graph over a bound are refused. Gives
    /// every record it looked at.
    pub(super) fn check_save(&self, saved: &SavedFilter) -> Result<BTreeMap<String, RecordRead>, Unchecked> {
        let mut after = FilterWorkspace {
            reading: self.reading,
            proposed: Some(saved),
            ..FilterWorkspace::new(self.records, self.origins, self.model, None)
        };
        after.reach(&BTreeSet::from([saved.name.clone()]))?;
        Ok(after.reads)
    }

    /// Checks a decoded definition: its text, its object bindings and, for a query, all it reaches.
    pub(super) fn check(&mut self, definition: StoredFilter) -> Result<CheckedDefinition, Unchecked> {
        let read = self.read(&definition)?;
        if definition.kind != FilterKind::Query {
            if definition.bindings.iter().any(|binding| !binding.is_object()) {
                return Err(form("a frozen filter names no dependency"));
            }
            // Its rules only say what it was captured from. A captured piece moves with the state.
            let deps = FilterAtomDeps { state: definition.kind == FilterKind::Identity, ..FilterAtomDeps::default() };
            return Ok(CheckedDefinition { definition, deps, names: BTreeSet::new() });
        }
        self.reach(&read.sets)?;
        let closure = self.close(&definition, &read)?;
        Ok(CheckedDefinition { definition, deps: closure.deps, names: closure.names })
    }

    /// Builds the live query of `rules`: canonical text, the objects it names and every dependency it reaches now, so
    /// what is staged or published passes the check it is read back with.
    pub(super) fn build(&mut self, rules: Vec<FilterRule>) -> Result<CheckedDefinition, Unchecked> {
        if rules.len() > MAX_FILTER_RULES {
            return Err(Unchecked::Form(format!("a filter has over {MAX_FILTER_RULES} rules")));
        }
        let read = match self.reading {
            Reading::Rules(Some(names)) => {
                ReadRules::of(&rules, names, None).map_err(|refusal| Unchecked::Form(refusal.to_string()))?
            }
            _ => {
                let layer = match &rules[..] {
                    [rule] => crate::filter::parse_canonical_layer_text(&rule.text),
                    _ => None,
                };
                let binding = layer.map(|(cell, _)| FilterBinding::Cell(u64::from(cell)));
                let definition = StoredFilter::query(self.model, rules, binding.into_iter().collect());
                ReadRules::of_layer(&definition).ok_or(Unchecked::AwaitingNames)?
            }
        };
        crate::filter::check_rule_lengths(read.rules.iter().map(|rule| rule.text.as_str())).map_err(form)?;
        self.reach(&read.sets)?;
        let Closure { names, deps, .. } = self.closure(&read);
        let named = names.iter().map(|name| self.nodes[name].binding.clone());
        let bindings: Vec<FilterBinding> = read.objects.iter().cloned().chain(named).collect();
        if bindings.len() > MAX_FILTER_BINDINGS {
            return Err(Unchecked::Form(format!("a definition has over {MAX_FILTER_BINDINGS} bindings")));
        }
        Ok(CheckedDefinition { definition: StoredFilter::query(self.model, read.rules, bindings), deps, names })
    }

    /// Every record looked at so far for a name: both records the name can stand for, whether or not it resolved.
    pub(super) fn reads(&self) -> &BTreeMap<String, RecordRead> {
        &self.reads
    }

    /// The inputs of the sets in `names`, each after every set it uses.
    pub(super) fn inputs(&self, names: &BTreeSet<String>) -> Vec<(String, ResolvedSetInput)> {
        let wanted = self.order.iter().filter(|name| names.contains(*name));
        wanted.map(|name| (name.clone(), self.nodes[name].input.clone())).collect()
    }

    /// The part of the check that needs no other record: canonical rules, and bindings that are sorted, distinct, and
    /// for the objects exactly those the rules name.
    fn read(&self, definition: &StoredFilter) -> Result<ReadRules, Unchecked> {
        let named = |binding: &FilterBinding| match binding {
            FilterBinding::Named { name, .. } => Some(name.clone()),
            _ => None,
        };
        let stored: Vec<String> = definition.bindings.iter().filter_map(named).collect();
        let distinct: BTreeSet<String> = stored.iter().cloned().collect();
        if let Reading::Bindings = self.reading {
            // Only the graph is read here. Its records are each checked whole where they are used.
            let deps = FilterAtomDeps::default();
            return Ok(ReadRules { rules: Vec::new(), objects: Vec::new(), sets: distinct, deps });
        }
        if distinct.len() != stored.len() || !definition.bindings.is_sorted_by(|a, b| a < b) {
            return Err(form("the stored bindings are not sorted and distinct"));
        }
        let read = match self.reading {
            Reading::Bindings | Reading::Rules(None) => {
                return ReadRules::of_layer(definition).ok_or(Unchecked::AwaitingNames)
            }
            Reading::Rules(Some(names)) => ReadRules::of(&definition.rules, names, None)
                .map_err(|_| form("a stored rule names something the model does not have"))?,
        };
        if read.rules != definition.rules {
            return Err(form("a stored rule is not in canonical text"));
        }
        if !definition.bindings.iter().filter(|binding| binding.is_object()).eq(&read.objects) {
            return Err(form("the stored object bindings are not those of the rules"));
        }
        if definition.kind == FilterKind::Query && !read.sets.is_subset(&distinct) {
            return Err(form("a rule names a set that has no stored binding"));
        }
        Ok(read)
    }

    /// What the resolved sets of `read` reach together.
    fn closure(&self, read: &ReadRules) -> Closure {
        let mut closure = Closure { names: read.sets.clone(), height: 0, deps: read.deps.clone() };
        for name in &read.sets {
            let node = &self.nodes[name];
            closure.names.extend(node.names.iter().cloned());
            closure.height = closure.height.max(node.height);
            closure.deps.merge(&node.deps);
        }
        closure
    }

    /// Compares a query's stored named bindings with what it reaches now: a dependency that differs has changed, and
    /// one that is missing or that nothing reaches is a fault of the definition.
    fn close(&self, definition: &StoredFilter, read: &ReadRules) -> Result<Closure, Unchecked> {
        let closure = self.closure(read);
        let mut stored = 0;
        let mut surplus = false;
        for binding in &definition.bindings {
            let FilterBinding::Named { name, .. } = binding else { continue };
            stored += 1;
            if !closure.names.contains(name) {
                surplus = true;
            } else if self.nodes[name].binding != *binding {
                return Err(dependency(format!("the named dependency `{name}` is not what the filter was made with")));
            }
        }
        if surplus || stored != closure.names.len() {
            return Err(form("the stored named bindings are not those the rules reach"));
        }
        Ok(closure)
    }

    /// Resolves `roots` and every name they reach, each once, with no recursion. One definition reaches at most
    /// [`MAX_FILTER_GRAPH_NODES`] names over chains of at most [`MAX_FILTER_CHAIN_DEPTH`]; a name resolved before
    /// still counts with all it reaches, at the depth it is reached at now.
    fn reach(&mut self, roots: &BTreeSet<String>) -> Result<(), Unchecked> {
        let mut seen: BTreeSet<String> = BTreeSet::new();
        for root in roots {
            let mut open: Vec<OpenNode> = Vec::new();
            let mut next = Some((root.clone(), 1));
            loop {
                if let Some((name, depth)) = next.take() {
                    if open.iter().any(|node| node.name == name) {
                        return Err(dependency(format!("the saved filter `{name}` depends on itself")));
                    }
                    let resolved = self.nodes.get(&name);
                    let height = resolved.map_or(1, |node| node.height);
                    if depth + height - 1 > MAX_FILTER_CHAIN_DEPTH {
                        return Err(dependency(format!(
                            "a chain of named filters is longer than {MAX_FILTER_CHAIN_DEPTH}"
                        )));
                    }
                    seen.extend(resolved.into_iter().flat_map(|node| node.names.iter().cloned()));
                    seen.insert(name.clone());
                    if seen.len() > MAX_FILTER_GRAPH_NODES {
                        return Err(dependency(format!(
                            "a filter reaches more than {MAX_FILTER_GRAPH_NODES} named sets"
                        )));
                    }
                    if resolved.is_none() {
                        open.extend(self.open(&name, depth)?);
                    }
                }
                let Some(top) = open.last_mut() else { break };
                if let Some(child) = top.pending.pop() {
                    next = Some((child, top.depth + 1));
                } else {
                    let node = open.pop().expect("the open node");
                    self.finish(node)?;
                }
            }
        }
        Ok(())
    }

    /// Reads the provider of `name`. A frozen one is resolved at once; a query comes back open.
    fn open(&mut self, name: &str, depth: usize) -> Result<Option<OpenNode>, Unchecked> {
        let (set, saved) = (saved_set_record(name), saved_filter_record(name));
        let faults = [self.look(&set), self.look(&saved)];
        if let Some(fault) = faults.into_iter().flatten().next() {
            return Err(Unchecked::Dependency(fault));
        }
        let proposed = self.proposed.filter(|proposed| proposed.name == name);
        let definition = match (self.value(&set), self.value(&saved), proposed) {
            (Some(_), Some(_), _) | (Some(_), _, Some(_)) => {
                return Err(dependency(format!("`{name}` names both a saved set and a saved filter")));
            }
            (None, None, None) => {
                return Err(dependency(format!("no saved set or saved filter is named `{name}`")));
            }
            (Some(value), None, None) => {
                let set_view = preflight_saved_set(&value.payload, name, self.model).map_err(Unchecked::Dependency)?;
                let stored = set_view.decode();
                let kind = if stored.set.kind == "identity" { FilterKind::Identity } else { FilterKind::Position };
                let named = (name, FilterSetProvider::SavedSet, stored.set.digest(self.model), self.origin(&set));
                self.freeze(named, kind, stored.set.members);
                return Ok(None);
            }
            (None, _, Some(proposed)) => (proposed.definition.clone(), proposed.digest(), 0),
            (None, Some(value), None) => {
                let view = preflight_filter_record(&saved, &value.payload, &value.provenance, self.model);
                let unusable = |why: StoredFilterError| Unchecked::Dependency(why.into_command_error());
                match view.map_err(unusable)? {
                    FilterRecordView::Saved(view) => {
                        note_digest();
                        (view.definition().decode(), digest(&value.payload), self.origin(&saved))
                    }
                    FilterRecordView::Unusable(why) => return Err(unusable(why)),
                    _ => unreachable!("a record under `filter/saved/` is read as a saved filter"),
                }
            }
        };
        let (definition, provider_digest, origin) = definition;
        let read = self.read(&definition).map_err(|why| inner(name, why))?;
        if definition.kind != FilterKind::Query {
            if definition.bindings.iter().any(|binding| !binding.is_object()) {
                return Err(inner(name, form("a frozen filter names no dependency")));
            }
            let named = (name, FilterSetProvider::SavedFilter, provider_digest, origin);
            // A set takes a frozen filter's work; its reference-only pieces stay with the filter.
            self.freeze(named, definition.kind, definition.members.unwrap_or_default());
            return Ok(None);
        }
        let pending = read.sets.iter().rev().cloned().collect();
        Ok(Some(OpenNode { name: name.to_owned(), depth, read, pending, definition, provider_digest, origin }))
    }

    /// Reads record `record` for a name, and gives the fault of one that no filter can use.
    fn look(&mut self, record: &str) -> Option<Error> {
        let entry = self.records.get(record);
        let (read, fault) = match checked_filter_read(record, entry, self.model) {
            Ok(read) => (read, None),
            Err(error) => (unusable_read(record, entry), Some(error)),
        };
        self.reads.insert(record.to_owned(), read);
        fault
    }

    /// The order of the action by which a filter names record `name`'s value; 0 for a record that has none.
    fn origin(&self, name: &str) -> u64 {
        self.origins.get(name).map_or(0, RecordOrigin::named)
    }

    /// Adds the resolved node of a frozen set.
    fn freeze(
        &mut self,
        (name, provider, digest, origin): (&str, FilterSetProvider, String, u64),
        kind: FilterKind,
        members: Vec<u64>,
    ) {
        let members = members.into_iter().map(|id| id as usize).collect();
        let input = match kind {
            FilterKind::Identity => ResolvedSetInput::FrozenPieces(members),
            _ => ResolvedSetInput::FrozenPositions(members),
        };
        let deps = FilterAtomDeps { state: kind == FilterKind::Identity, ..FilterAtomDeps::default() };
        let binding = FilterBinding::Named { name: name.to_owned(), provider, kind, digest, origin };
        self.insert(name, GraphNode { binding, names: BTreeSet::new(), height: 1, deps, input });
    }

    /// Resolves an open query once every name it uses is resolved.
    fn finish(&mut self, node: OpenNode) -> Result<(), Unchecked> {
        let OpenNode { name, read, definition, provider_digest, origin, .. } = node;
        let closure = self.close(&definition, &read).map_err(|why| inner(&name, why))?;
        let binding = FilterBinding::Named {
            name: name.clone(),
            provider: FilterSetProvider::SavedFilter,
            kind: FilterKind::Query,
            digest: provider_digest,
            origin,
        };
        let input = ResolvedSetInput::Query { rules: definition.rules };
        let Closure { names, height, deps } = closure;
        self.insert(&name, GraphNode { binding, names, height: height + 1, deps, input });
        Ok(())
    }

    fn insert(&mut self, name: &str, node: GraphNode) {
        self.nodes.insert(name.to_owned(), node);
        self.order.push(name.to_owned());
    }
}

/// A fault of a saved filter as a fault of what depends on it.
fn inner(name: &str, why: Unchecked) -> Unchecked {
    match why {
        Unchecked::AwaitingNames => Unchecked::AwaitingNames,
        Unchecked::Form(detail) => dependency(format!("the saved filter `{name}` is not usable: {detail}")),
        Unchecked::Dependency(error) => {
            Unchecked::Dependency(Error::new(error.code, format!("the saved filter `{name}`: {}", error.detail)))
        }
    }
}

/// The digest of a record's payload, for a payload that passed its borrowed check.
pub(super) fn checked_payload_digest(payload: &Value) -> String {
    note_digest();
    digest(payload)
}
