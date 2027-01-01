//! H-08's two rows for further views, `view.open` and `view.close` (EV3.2, RPI.81 to RPI.83; LP2 draft).
//!
//! The layer admits the rows and the host's view model ([`Views`]) does the rest: which views are open, Global and
//! Local, the view lane and RPI.82's budget. LP3's host implements it with `c600-view`'s `ViewModel::open_view` and
//! `close_view`, which the layer cannot depend on. Before the host is called, in this order: the host's view model
//! (`KN5:input.row_not_built` without one), the argument forms (`KN5:input.argument_form`), a `ViewSourceRef`'s
//! overlay row, which must be an overlay row of kind `view` (KN5.3) with arguments that fit it
//! (`KN5:input.argument_form`), current where they name a revision and resolved where they name a `FilterRef`, as for
//! an invocation of that row, and the caller: either row runs only inside a command the solver invoked, so a run
//! that is not inside one, as a recomputation started by a revision change is not, is refused with
//! `LG3:capability.not_granted`, and a view cannot open views (RPI.83). The host's refusals
//! (`EV3:input.view_id_in_use`, `EV3:input.view_not_closable`, `EV3:resource_limit.display_plan_ceiling`) reach the
//! receipt unchanged. An admitted open or close answers `accepted` with no job, and that is the layer's final answer
//! for either row: KN5.21 has no completion kind for them, and what follows (the view's first run, a close's cancelled
//! lane work) is the view model's, under its own command IDs.

use std::collections::{BTreeMap, BTreeSet};

use c600_kernel::json::Value;

use crate::receipt::Error;

use crate::replay::{PositionState as State, MAX_POSITIONS};
use crate::{CommandLayer, History, MemoryStore, Secret, Table, Transaction, TransactionKind as Kind};
use c600_jumble::levels::{derive_flat, Base, Derivation as Poses};
use c600_jumble::{q5::transpose, rotation, twist::Twist};
use c600_kernel::{Derivation, Kernel, ProtectedSet, ProtectionMode};
use std::sync::Arc;

/// The worker replays an immutable history in memory. Neither pass can reach the live layer.
#[derive(Clone)]
pub struct FilmInputs(Arc<History>, Arc<Kernel>, Option<crate::twist::Twists>);

pub fn film_inputs<S: crate::Store>(layer: &CommandLayer<S>, history: History) -> FilmInputs {
    film_source(layer).with(history)
}

/// What a film takes from the layer beside the history, so that another thread can read that.
#[derive(Clone)]
pub struct FilmSource(Arc<Kernel>, Option<crate::twist::Twists>);

pub fn film_source<S: crate::Store>(layer: &CommandLayer<S>) -> FilmSource {
    FilmSource(layer.kernel().clone(), layer.twists.clone())
}

impl FilmSource {
    pub fn with(self, history: History) -> FilmInputs {
        FilmInputs(Arc::new(history), self.0, self.1)
    }
}

impl FilmInputs {
    /// The exact model of the states with Jumble on. Without it none is reached.
    pub fn exact(&self) -> Option<Arc<c600_jumble::Context>> {
        self.2.as_ref().map(|twists| twists.context.clone())
    }

    fn start(&self) -> Option<CommandLayer> {
        let (g, k) = (&self.0.genesis, &self.1);
        let start = k.state_from_labels(g.labels.clone()).filter(|s| s.digest() == g.digest)?;
        let guard = k.protected_set(&g.orbits.iter().map(|&o| o as i64).collect::<Vec<_>>()).ok()?;
        let (table, key, store) = (Table::h08().with_drafts(), Secret::fixed([0; 32]), MemoryStore::default());
        let mut l = CommandLayer::new_with_profile(k.clone(), table, key, store, &g.session, start, guard, g.profile);
        l.revision.epoch = g.epoch;
        l.epochs.extend(&self.0.epochs);
        l.twists = self.2.clone();
        Some(l)
    }

    /// The entry whose turns `t` makes or takes back.
    fn source(&self, t: &Transaction) -> &Transaction {
        &self.0.transactions[t.target.unwrap_or(t.order) as usize - 1]
    }

    /// The entries that moved something inside `solve`, in order, and how many turns they hold. A change of solve,
    /// including its inverse, gives no turns.
    pub fn steps<E>(
        &self,
        solve: u64,
        stop: &mut dyn FnMut() -> bool,
        unread: impl Fn(u64) -> E,
    ) -> Result<(Vec<u64>, usize), E> {
        let mut layer = self.start().ok_or_else(|| unread(0))?;
        let (mut here, mut spans, mut entries) = (solve == 0, 0, Vec::new());
        for t in &self.0.transactions {
            if stop() || layer.replay(t).is_err() {
                return Err(unread(t.order));
            }
            let before = std::mem::replace(&mut here, layer.completion().solve == solve);
            let src = self.source(t);
            spans += match src.kind {
                _ if !before || !here => continue,
                Kind::Commit => self.1.recipe(&src.recipe).map_err(|_| unread(t.order))?.primitive_count().max(1),
                Kind::JumbleWord => src.rotations.len(),
                Kind::JumbleMove | Kind::Crossing | Kind::Exit => 1,
                _ => continue,
            };
            entries.push(t.order);
        }
        Ok((entries, spans))
    }

    /// The positions of a film of `solve`.
    pub fn play<E>(
        &self,
        solve: u64,
        finishes: BTreeSet<u64>,
        stop: &mut dyn FnMut() -> bool,
        emit: impl FnMut(u64, State, bool) -> Result<bool, E>,
        unread: impl Fn(u64) -> E,
    ) -> Result<(), E> {
        let (entries, spans) = self.steps(solve, stop, &unread)?;
        let keep = shown(solve, finishes, entries).ok_or_else(|| unread(solve))?;
        self.at(solve, keep, spans < MAX_POSITIONS, stop, emit, unread)
    }

    /// The states after the entries `keep`, in their order, and with `whole` after each turn of them too. `emit` gets the
    /// entry, the state and `whole`, and ends it with true.
    pub fn at<E>(
        &self,
        solve: u64,
        keep: BTreeSet<u64>,
        whole: bool,
        stop: &mut dyn FnMut() -> bool,
        mut emit: impl FnMut(u64, State, bool) -> Result<bool, E>,
        unread: impl Fn(u64) -> E,
    ) -> Result<(), E> {
        let log = &self.0.transactions;
        let mut layer = self.start().ok_or_else(|| unread(0))?;
        let state = |l: &CommandLayer| match l.jumbled() {
            Some(p) => State::Poses(Box::new(p.clone())),
            None => State::Labels(l.snapshot().clone()),
        };
        let mut done = 0;
        for n in keep {
            let err = || unread(n);
            for t in log.get(done..n as usize).ok_or_else(err)? {
                let mut at = (whole && t.order == n && n != solve).then(|| state(&layer));
                if stop() || layer.replay(t).is_err() {
                    return Err(err());
                }
                let Some(ref mut at) = at else { continue };
                let (src, back, k) = (self.source(t), t.kind == Kind::Undo, &self.1);
                let letters = || k.letters(&k.recipe(&src.recipe)?);
                let word = if src.kind == Kind::Commit { letters().map_err(|_| err())? } else { vec![] };
                let count = if src.kind == Kind::JumbleWord { src.rotations.len() } else { word.len() };
                for i in 1..count {
                    let j = if back { count - i } else { i - 1 };
                    match at {
                        State::Labels(s) => {
                            let v = i64::from(word[j]);
                            let one = k.word(&[if back { -v } else { v }]).map_err(|_| err())?;
                            let d = k.derive(s, &one, &ProtectedSet::none()).map_err(|_| err())?;
                            let Derivation::Derived(end) = d else { return Err(err()) };
                            *s = end.state;
                        }
                        State::Poses(p) => {
                            let ctx = &self.2.as_ref().ok_or_else(err)?.context;
                            let t = rotation::replay(ctx, &src.rotations[j]).map_err(|_| err())?;
                            let undo = || Twist::new(ctx, t.grip, transpose(&t.matrix)).map_err(|_| err());
                            let t = if back { undo()? } else { t };
                            let d = derive_flat(ctx, Base::Derived(p), p.identity(), &[t], ProtectionMode::Net, &[]);
                            let Ok(Ok(Poses::Derived(end))) = d else { return Err(err()) };
                            **p = end;
                        }
                    }
                    if stop() || emit(n, at.clone(), whole)? {
                        return Ok(());
                    }
                }
            }
            done = n as usize;
            if emit(n, state(&layer), whole)? {
                break;
            }
        }
        Ok(())
    }
}

/// The entries that a record of at most [`MAX_POSITIONS`] shows, of `entries` in order: the opening, the last one, all of
/// them that finished an orbit, and of the rest as many as there is room for, evenly spaced.
fn shown(solve: u64, finishes: BTreeSet<u64>, mut entries: Vec<u64>) -> Option<BTreeSet<u64>> {
    let mut keep = finishes;
    keep.retain(|order| entries.binary_search(order).is_ok());
    keep.insert(solve);
    keep.extend(entries.last().copied());
    entries.retain(|order| !keep.contains(order));
    let slots = entries.len().min(MAX_POSITIONS.checked_sub(keep.len())?);
    keep.extend((1..=slots).map(|i| entries[i * entries.len() / slots - 1]));
    Some(keep)
}

/// `view.open`.
pub const VIEW_OPEN_ROW: &str = "view.open";
/// `view.close`.
pub const VIEW_CLOSE_ROW: &str = "view.close";

/// What fills a further view (RPI.83): `built_in(name)` or `overlay(row, module, arguments)`.
///
/// Its argument form (draft) is `{"built_in": Text}` or `{"overlay": {"row": Text, "module": Text, "arguments":
/// {..}}}`, `module` the 64 lowercase hex digits of the checked module's source digest and `arguments` the typed
/// arguments of the overlay row.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ViewSourceRef {
    /// A built-in source by name.
    BuiltIn { name: String },
    /// An overlay row of kind `view`, its checked module's source digest and its typed arguments.
    Overlay { row: String, module: String, arguments: BTreeMap<String, Value> },
}

impl ViewSourceRef {
    /// The source `value` names, or `None` when it does not have the form.
    pub fn from_json(value: &Value) -> Option<ViewSourceRef> {
        let fields = value.as_object().filter(|fields| fields.len() == 1)?;
        if let Some(name) = fields.get("built_in") {
            return Some(ViewSourceRef::BuiltIn { name: name.as_str().filter(|name| !name.is_empty())?.to_owned() });
        }
        let overlay = fields.get("overlay")?.as_object().filter(|overlay| overlay.len() == 3)?;
        let row = overlay.get("row")?.as_str().filter(|row| !row.is_empty())?.to_owned();
        let module = overlay.get("module")?.as_str().filter(|module| hex_digest(module))?.to_owned();
        let arguments = overlay.get("arguments")?.as_object()?.clone();
        Some(ViewSourceRef::Overlay { row, module, arguments })
    }
}

/// A `ViewId` (LI.22's view namespace): a nonempty text.
pub(crate) fn view_id(value: &Value) -> bool {
    value.as_str().is_some_and(|view| !view.is_empty())
}

fn hex_digest(text: &str) -> bool {
    text.len() == 64 && text.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// The host's view model, as the command layer reaches it for `view.open` and `view.close` (EV3.2, RPI.83).
///
/// The layer calls it only for an invocation it has admitted, inside a command the solver invoked, and once per
/// command ID: a retry gets the stored receipt. `command` is the invocation's command ID.
pub trait Views: Send + Sync {
    /// Opens the further view `view` from `source`. An open view, Global and Local included, is
    /// `EV3:input.view_id_in_use`; opening past the view budget is `EV3:resource_limit.display_plan_ceiling` (RPI.82).
    fn open(&mut self, command: &str, view: &str, source: &ViewSourceRef) -> Result<(), Error>;

    /// Closes the further view `view`. Global, Local and an unknown view are `EV3:input.view_not_closable`.
    fn close(&mut self, command: &str, view: &str) -> Result<(), Error>;
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The edge of a record's budget: as many entries as it holds beside the opening are all shown, and from the next one on
    /// some are left out, but never the opening, the last one or the finish of an orbit, however close these are together.
    #[test]
    fn a_record_past_its_budget_keeps_every_finish_and_the_last_entry() {
        let (solve, last) = (7, MAX_POSITIONS as u64);
        let finishes: BTreeSet<u64> = (9..40).chain(900..940).chain([last - 1, last]).collect();
        for more in [0, 6, 7, 8, 5_000, 100_000] {
            let entries: Vec<u64> = (solve + 1..=last + more).collect();
            let kept = shown(solve, finishes.clone(), entries.clone()).unwrap();
            assert_eq!(kept.len(), MAX_POSITIONS.min(entries.len() + 1), "{more}");
            assert!(kept.is_superset(&finishes) && kept.first() == Some(&solve), "{more}");
            assert_eq!(kept.last(), entries.last(), "{more}");
        }
        let elsewhere = shown(solve, [3, 5_000_000].into(), vec![8, 9]).unwrap();
        assert_eq!(elsewhere, [7, 8, 9].into(), "a finish that is not in the record is not shown");
    }
}
