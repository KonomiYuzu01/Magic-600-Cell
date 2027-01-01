//! What the page of a piece reads of the session beside its journal (ADR-D01.24, revision 7; K2 P5-H): the end of the line
//! on which the solver is, the macros of the library, and the solver's saved filters, sets and blocks with all that the
//! filters read.
//!
//! Each is captured on the layer's thread, which copies no word and no list of members for it: the records are shared. A
//! host works them out on a thread of its own, and asks the layer whether what it captured still stands.

use std::collections::{BTreeMap, BTreeSet};
use std::ops::Bound;
use std::sync::Arc;

use c600_kernel::PIECES;

use super::filter_check::{check_filter_record, FilterWorkspace};
use super::filter_eval::{FilterInputs, SyncFilterEvaluator};
use super::library::MacroRevisionRef;
use super::lock_rows::Group;
use super::locks::BLOCK_PREFIX;
use super::origins::RecordOrigin;
use super::{CommandLayer, MODE};
use crate::filter::{decode_saved_filter_name, FilterAtomDeps, OpenPreviewBasis, FILTER_SAVED_PREFIX};
use crate::macros::MACRO_PREFIX;
use crate::receipt::Error;
use crate::sets::SAVED_SET_PREFIX;
use crate::store::Store;
use crate::workspace::{RecordValue, WorkspaceRecord};

/// Where the line on which the solver is ends, and what of the way back from there is no step of theirs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LineEnd {
    /// The action whose state stands; 0 is the state that the session began with.
    pub head: u64,
    /// The returns to a mark, each with the action whose state the mark has: the line goes on there.
    pub returns: BTreeMap<u64, u64>,
    /// What made a practice copy.
    pub start: BTreeSet<u64>,
}

/// The macros of the library as they were captured, in its order, those that cannot be used included.
pub type LibraryRecords = Vec<(MacroRevisionRef, Arc<RecordValue>)>;

/// The saved filters, the sets and the blocks as they were captured, and all that the filters read.
#[derive(Clone, Debug)]
pub struct Holding(Arc<Captured>);

#[derive(Debug)]
struct Captured {
    records: BTreeMap<String, WorkspaceRecord>,
    origins: BTreeMap<String, RecordOrigin>,
    model: String,
    /// `None` with Jumble on, where no filter is evaluated.
    inputs: Option<FilterInputs>,
    preview: OpenPreviewBasis,
    /// The slots from which the open preview moves a sticker.
    moved: Vec<i32>,
}

/// Which places the saved filters select, and which pieces and places the sets and the blocks hold.
pub struct Holders {
    /// What the filters read, besides the records.
    deps: FilterAtomDeps,
    /// `None` with Jumble on.
    filters: Option<Vec<(String, Bits)>>,
    /// The record of each block and set with its pieces and its places.
    groups: Vec<(String, Bits, Bits)>,
}

/// The names of what holds one piece, in the order of the records.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HeldBy {
    /// `None` with Jumble on.
    pub filters: Option<Vec<String>>,
    /// The records of the blocks and of the sets.
    pub groups: Vec<String>,
}

/// A set of pieces or places.
struct Bits(Vec<u64>);

impl Bits {
    fn of(members: impl Iterator<Item = usize>) -> Bits {
        let mut bits = vec![0; PIECES.div_ceil(64)];
        members.for_each(|member| bits[member / 64] |= 1 << (member % 64));
        Bits(bits)
    }

    fn has(&self, member: usize) -> bool {
        self.0.get(member / 64).is_some_and(|bits| bits >> (member % 64) & 1 == 1)
    }
}

/// The records whose names begin with `prefix`, each with a value.
fn valued<'a>(
    records: &'a BTreeMap<String, WorkspaceRecord>,
    prefix: &'a str,
) -> impl Iterator<Item = (&'a String, u64, &'a Arc<RecordValue>)> {
    let from = records.range::<str, _>((Bound::Excluded(prefix), Bound::Unbounded));
    let here = from.take_while(move |(name, _)| name.starts_with(prefix));
    here.filter_map(|(name, record)| Some((name, record.version, record.value.as_ref()?)))
}

/// The saved filters, the blocks and the saved sets among `records`.
fn holding(records: &BTreeMap<String, WorkspaceRecord>) -> impl Iterator<Item = (&String, u64, &Arc<RecordValue>)> {
    valued(records, FILTER_SAVED_PREFIX).chain(groups(records))
}

fn groups(records: &BTreeMap<String, WorkspaceRecord>) -> impl Iterator<Item = (&String, u64, &Arc<RecordValue>)> {
    valued(records, BLOCK_PREFIX).chain(valued(records, SAVED_SET_PREFIX))
}

impl<S: Store> CommandLayer<S> {
    pub fn line_end(&self) -> LineEnd {
        LineEnd { head: self.head, returns: self.marks.returns(), start: self.practice_start() }
    }

    pub fn library_records(&self) -> LibraryRecords {
        let held = valued(&self.records, MACRO_PREFIX);
        held.map(|(name, version, value)| (MacroRevisionRef { record: name.clone(), version }, value.clone())).collect()
    }

    /// Whether the library is as `captured` has it.
    pub fn library_stands(&self, captured: &LibraryRecords) -> bool {
        let held = valued(&self.records, MACRO_PREFIX).map(|(name, version, _)| (name, version));
        held.eq(captured.iter().map(|(reference, _)| (&reference.record, reference.version)))
    }

    pub fn holding(&self) -> Result<Holding, Error> {
        let jumble = self.revision.mode != MODE;
        let records: BTreeMap<_, _> = holding(&self.records)
            .map(|(name, version, value)| (name.clone(), WorkspaceRecord { version, value: Some(value.clone()) }))
            .collect();
        let origin = |name: &String| Some((name.clone(), self.origins.get(name)?.clone()));
        let origins = records.keys().filter_map(origin).collect();
        let filters = !jumble && valued(&records, FILTER_SAVED_PREFIX).next().is_some();
        let moved = self.previewed_slots().filter(|_| filters).map(<[i32]>::to_vec).unwrap_or_default();
        Ok(Holding(Arc::new(Captured {
            records,
            origins,
            model: self.revision.identity.clone(),
            inputs: if jumble { None } else { Some(self.filter_inputs(false, Arc::default())?) },
            preview: self.open_preview_basis(),
            moved,
        })))
    }

    /// Whether the filters, the sets and the blocks hold now what they held when `captured` was. What `holders` says that no filter
    /// reads is not compared, so that a turn or a preview works nothing out again that it does not touch.
    pub fn holding_stands(&self, captured: &Holding, holders: Option<&Holders>) -> bool {
        let then = &*captured.0;
        let named = |(name, version, _)| (name, version);
        if then.model != self.revision.identity
            || !holding(&self.records).map(named).eq(holding(&then.records).map(named))
        {
            return false;
        }
        let Some(inputs) = &then.inputs else { return self.revision.mode != MODE };
        let all = FilterAtomDeps {
            state: true,
            working_orbit: true,
            selected: true,
            protected: true,
            preview: true,
            ..FilterAtomDeps::default()
        };
        let reads = holders.map_or(&all, |holders| &holders.deps);
        // Where a layer holds single places and pieces, what is protected is known for one state.
        let (locks, same_state) = (self.locks(), || inputs.snapshot.digest() == self.current.digest());
        self.revision.mode == MODE
            && (!reads.state || same_state())
            && (!reads.working_orbit || inputs.working_orbit == self.working_orbit())
            && (!reads.selected || inputs.selected_piece == self.selected_piece())
            && (!reads.protected || (inputs.locks.hold_the_same(&locks) && (!locks.has_layers() || same_state())))
            && (!reads.preview || then.preview == self.open_preview_basis())
    }
}

impl SyncFilterEvaluator {
    /// Works out what the captured filters select and what the sets and the blocks hold. A filter that cannot be used now
    /// selects nothing, and a set or a block that cannot be read holds nothing. `None` once `goes_on` says no.
    pub fn holders(&self, captured: &Holding, goes_on: &dyn Fn() -> bool) -> Result<Option<Holders>, Error> {
        let Captured { records, origins, model, inputs, moved, .. } = &*captured.0;
        let mut deps = FilterAtomDeps::default();
        let mut filters = Vec::new();
        if let Some(inputs) = inputs {
            let mut inputs = inputs.clone();
            inputs.preview_positions = self.places_of(moved);
            let mut workspace = FilterWorkspace::new(records, origins, model, Some(self.names()));
            for (record, _, value) in valued(records, FILTER_SAVED_PREFIX) {
                if !goes_on() {
                    return Ok(None);
                }
                let checked =
                    check_filter_record(record, value, &mut workspace).ok().and_then(|check| check.usable().ok());
                let Some(checked) = checked else { continue };
                deps.merge(checked.definition.deps());
                inputs.sets = Arc::new(workspace.inputs(checked.definition.names()));
                let Ok(places) = self.selected(checked.definition.definition(), &inputs) else { continue };
                let Some(name) = decode_saved_filter_name(record) else { continue };
                filters.push((name, Bits::of(places)));
            }
        }
        let mut held = Vec::new();
        for (record, _, value) in groups(records) {
            if !goes_on() {
                return Ok(None);
            }
            let Ok(group) = Group::read(record, Some(&value.payload), model) else { continue };
            let bits = |members: &[u64]| Bits::of(members.iter().map(|&member| member as usize));
            held.push((record.clone(), bits(&group.pieces), bits(&group.places)));
        }
        Ok(Some(Holders { deps, filters: inputs.as_ref().map(|_| filters), groups: held }))
    }
}

impl Holders {
    /// What holds `piece`, which stands on `place` or on no place. A filter holds the piece on each place that it selects.
    pub fn of(&self, piece: usize, place: Option<usize>) -> HeldBy {
        let there = |bits: &Bits| place.is_some_and(|place| bits.has(place));
        let filters = |filters: &Vec<(String, Bits)>| {
            filters.iter().filter(|(_, places)| there(places)).map(|(name, _)| name.clone()).collect()
        };
        let holds = |(_, pieces, places): &&(String, Bits, Bits)| pieces.has(piece) || there(places);
        HeldBy {
            filters: self.filters.as_ref().map(filters),
            groups: self.groups.iter().filter(holds).map(|(record, ..)| record.clone()).collect(),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use c600_jumble::Context;
    use c600_kernel::json::{self, Value};
    use c600_kernel::Kernel;

    use super::*;
    use crate::filter::{saved_filter_record, FilterRule, SavedFilter};
    use crate::sets::SavedSet;
    use crate::{HeadlessFrames, MemoryStore, Secret, Shell, Status, Table};

    const NAMES: [&str; 7] = ["orbit", "state", "active", "selected", "protected", "preview", "by set"];

    struct Solve {
        layer: CommandLayer,
        shell: Shell,
        frames: HeadlessFrames,
    }

    impl Solve {
        fn put(&mut self, record: &str, payload: Value) {
            self.layer.fault_replace_record(record, RecordValue { payload, provenance: "block".to_owned() });
        }

        fn filter(&mut self, name: &str, rule: &str) {
            let definition = {
                let mut workspace = self.layer.filter_workspace().unwrap();
                let rules = vec![FilterRule::work(rule)];
                workspace.build(rules).unwrap().into_definition()
            };
            self.put(&saved_filter_record(name), SavedFilter { name: name.to_owned(), definition }.to_payload());
        }

        fn set(&mut self, name: &str, kind: &'static str, members: &[u64]) {
            let set = SavedSet { name: name.to_owned(), kind, members: members.to_vec() };
            let payload = set.payload(&self.layer.revision().identity, self.layer.revision());
            self.put(&format!("{SAVED_SET_PREFIX}{name}"), payload);
        }

        fn run(&mut self, row: &str, args: Value) -> Status {
            let status = self.shell.invoke(&mut self.layer, row, args).unwrap().status;
            assert_eq!(status.code(), None, "{row}: {status:?}");
            status
        }

        fn preview(&mut self, letter: i64) -> u64 {
            let step = json::object([
                ("kind", Value::String("word".to_owned())),
                ("moves", Value::Array(vec![Value::Int(letter)])),
            ]);
            let args = crate::draft_args(&Value::Array(vec![step]));
            let Status::Running(id) = self.run("operation.preview", args) else { panic!("no preview") };
            assert_eq!(self.layer.run_jobs(), 1);
            id
        }
    }

    /// What `holders` says of each place, for the piece `piece` there.
    fn told(holders: &Holders) -> Vec<HeldBy> {
        (0..PIECES).step_by(7).map(|place| holders.of(place / 2, Some(place))).collect()
    }

    /// After each change what was worked out before stands only while it is still true, and what no filter reads works
    /// nothing out again.
    #[test]
    fn what_holds_a_piece_stands_only_while_it_is_true() {
        let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
        let kernel = Arc::new(Kernel::load(&assets).unwrap());
        let context = Arc::new(Context::load(&assets).unwrap());
        let evaluator = SyncFilterEvaluator::new(kernel.clone(), context.clone()).unwrap();
        let (start, none) = (kernel.solved(), kernel.protected_set(&[]).unwrap());
        let (table, secret) = (Table::h08().with_drafts(), Secret::fixed([7; 32]));
        let mut layer = CommandLayer::new(kernel, table, secret.clone(), MemoryStore::default(), "s1", start, none);
        layer.set_filter_context(context).unwrap();
        let mut solve = Solve { layer, shell: Shell::new(secret, "shell"), frames: HeadlessFrames::new() };
        solve.set("ring", "position", &(0..5_000).collect::<Vec<_>>());

        let goes_on = || true;
        let evaluate = |captured: &Holding| evaluator.holders(captured, &goes_on).unwrap().unwrap();
        let all = [
            ("orbit", "O30"),
            ("state", "unsolved"),
            ("active", "active"),
            ("selected", "selected"),
            ("protected", "protected"),
            ("preview", "preview"),
            ("by set", "set(\"ring\") & O30"),
        ];
        assert!(all.iter().map(|(name, _)| *name).eq(NAMES));
        for (name, rule) in all {
            solve.filter(name, rule);
        }
        // Each filter alone, since another one's dependencies would hide a missing one of its own.
        type Change = (&'static str, fn(&mut Solve));
        let changes: [Change; 12] = [
            ("an orbit", |solve| drop(solve.run("orbit.switch", json::object([("orbit", Value::Int(3))])))),
            ("a piece", |solve| solve.layer.set_selected_piece(Some(70)).unwrap()),
            ("a lock", |solve| {
                let orbits = Value::Array(vec![Value::Int(5)]);
                drop(solve.run("protection.orbit.set", json::object([("orbits", orbits)])))
            }),
            ("no lock", |solve| {
                let args = [("confirm", Value::Bool(true)), ("orbits", Value::Array(Vec::new()))];
                drop(solve.run("protection.orbit.set", json::object(args)))
            }),
            ("a layer", |solve| {
                // A piece and the place of another one, which the solver closes without their orbits.
                let list = |members: &[i64]| Value::Array(members.iter().copied().map(Value::Int).collect());
                let holds = [("groups", &[][..]), ("orbits", &[]), ("pieces", &[14]), ("places", &[70])];
                let holds = json::object(holds.map(|(name, members)| (name, list(members))));
                let args = [("holds", holds), ("name", Value::String("two".to_owned())), ("on", Value::Bool(true))];
                drop(solve.run("protection.layer.save", json::object(args)))
            }),
            ("an open layer", |solve| {
                let layer = [("record", Value::String("lock/1".to_owned())), ("version", Value::Int(1))];
                let args = [("confirm", Value::Bool(true)), ("layer", json::object(layer)), ("on", Value::Bool(false))];
                drop(solve.run("protection.layer.switch", json::object(args)))
            }),
            ("a preview", |solve| assert!(solve.preview(3) > 0)),
            ("another preview", |solve| assert!(solve.preview(9) > 0)),
            ("a turn", |solve| {
                let id = solve.preview(-1);
                solve.frames.present(&mut solve.shell, &mut solve.layer, id).unwrap();
                drop(solve.run("operation.execute", json::object([("preview", Value::Int(id as i64))])))
            }),
            ("a set", |solve| solve.set("ring", "position", &[7, 14, 21])),
            ("a block", |solve| {
                let places = Value::Array(vec![Value::Int(5), Value::Int(70)]);
                let args = [("mode", Value::String("exact".to_owned())), ("positions", places)];
                drop(solve.run("block.add_home", json::object(args)))
            }),
            ("none", |_| {}),
        ];
        let mut again: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
        let mut before: Vec<(Holding, Holders)> = Vec::new();
        for (change, make) in [("the start", (|_| {}) as fn(&mut Solve))].into_iter().chain(changes) {
            make(&mut solve);
            let mut now = Vec::new();
            for (number, name) in NAMES.into_iter().enumerate() {
                let own = saved_filter_record(name);
                let mut records = solve.layer.records.clone();
                records.retain(|record, _| !record.starts_with(FILTER_SAVED_PREFIX) || *record == own);
                let held = std::mem::replace(&mut solve.layer.records, records);
                let captured = solve.layer.holding().unwrap();
                let holders = evaluate(&captured);
                if let Some((then, was)) = before.get(number) {
                    if solve.layer.holding_stands(then, Some(was)) {
                        assert_eq!(told(was), told(&holders), "{change}: `{name}` does not hold what it held");
                    } else {
                        again.entry(change).or_default().push(name);
                        assert!(!solve.layer.holding_stands(then, None), "{change}: {name}");
                    }
                }
                assert!(
                    solve.layer.holding_stands(&captured, None)
                        && solve.layer.holding_stands(&captured, Some(&holders))
                );
                solve.layer.records = held;
                now.push((captured, holders));
            }
            before = now;
        }
        // The set changes each of them, for it is held here beside each.
        let read = |change: &str| again.get(change).map_or(&[][..], Vec::as_slice);
        assert_eq!(read("an orbit"), ["active"]);
        assert_eq!(read("a piece"), ["selected"]);
        assert_eq!((read("a lock"), read("no lock")), (&["protected"][..], &["protected"][..]));
        assert_eq!((read("a layer"), read("an open layer")), (&["protected"][..], &["protected"][..]));
        assert_eq!((read("a preview"), read("another preview")), (&["preview"][..], &["preview"][..]));
        assert!(["state", "preview"].iter().all(|name| read("a turn").contains(name)), "{again:?}");
        assert!(!read("a turn").contains(&"orbit"), "{again:?}");
        assert_eq!((read("a set"), read("a block")), (&NAMES[..], &NAMES[..]));
        assert_eq!(read("none"), [""; 0]);
        // A block holds its pieces and its places, as a layer that holds the block does.
        let groups = |piece, place| before[0].1.of(piece, place).groups;
        assert_eq!(groups(5, Some(70)), ["block/home"]);
        assert_eq!([groups(5, Some(9)), groups(9, Some(5)), groups(5, None)], [["block/home"]; 3]);
        assert_eq!(groups(70, Some(7)), ["block/home", "set/ring"]);
        assert_eq!(groups(9, Some(10)), [""; 0]);
        // The evaluation says no when it is told to stop.
        assert!(evaluator.holders(&before[0].0, &|| false).unwrap().is_none());
    }
}
