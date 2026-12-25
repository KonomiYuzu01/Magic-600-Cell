//! The state of an earlier entry (P4-08; ADR-D01.15, .16; draft).
//!
//! The move tree holds words and digests, not states. A read therefore replays the words between the entry and the
//! nearest state that is stored: the session's start, each of the newest [`EXITS`] exits to Jumble off, the head, or the
//! state read last. No word leads over a time with Jumble on, so the entries behind an older exit are gone. The read
//! moves nothing: no order number, no revision, no generation and no preview. Its digest is checked against the entry's.

use super::history::{form, gone, natural};
use super::*;

/// How many exits keep their state. One state is the labels of all 259,800 slots at four bytes each, about 1 MiB, and a
/// long solve can leave Jumble any number of times. Sixteen take 16 MiB at most, and still reach back over the last
/// sixteen times with Jumble on.
const EXITS: usize = 16;

/// States to start a read from.
#[derive(Default)]
pub(super) struct States {
    /// By the node of the move tree: the start and the newest exits. A state that is also the head's is held once, since
    /// a snapshot's clone shares its labels.
    kept: BTreeMap<u64, Snapshot>,
    /// The state read last, and its node.
    last: Option<(u64, Snapshot)>,
}

impl States {
    pub(super) fn at(start: &Snapshot) -> States {
        States { kept: BTreeMap::from([(0, start.clone())]), last: None }
    }

    pub(super) fn keep(&mut self, node: u64, state: &Snapshot) {
        self.kept.insert(node, state.clone());
        if self.kept.len() > EXITS + 1 {
            // The oldest exit follows the start, which is node 0.
            let oldest = *self.kept.keys().nth(1).expect("an exit");
            self.kept.remove(&oldest);
        }
    }
}

/// The words from one node to another: back over the first ones, then forward over the second ones, last first.
#[derive(Default)]
struct Way<'a> {
    back: Vec<&'a Recipe>,
    forward: Vec<&'a Recipe>,
}

impl Way<'_> {
    fn letters(&self) -> usize {
        self.back.iter().chain(&self.forward).map(|recipe| recipe.primitive_count()).sum()
    }
}

impl<S: Store> CommandLayer<S> {
    /// The state just after entry `entry` of either history, or the session's start for 0. The request is exactly
    /// `{session, epoch, entry}`. Another session is `KN4:input.unknown_session`, an earlier epoch
    /// `KN2:stale.epoch_changed`, a number that is no entry `KN2:stale.revision_gone`, as is an entry that only an exit
    /// older than the newest [`EXITS`] leads to, and an entry that left Jumble on
    /// `KN5:input.retained_tool_needs_jumble_off`, since its pieces stand off the lattice.
    pub fn history_state(&mut self, request: &Value) -> Result<Snapshot, Error> {
        let field = |key| natural(request, key).filter(|_| request.as_object().is_some_and(|o| o.len() == 3));
        let session = request.get("session").and_then(Value::as_str);
        let (Some(session), Some(epoch), Some(entry)) = (session, field("epoch"), field("entry")) else {
            return Err(form());
        };
        if session != self.revision.session {
            return Err(Error::new(code::UNKNOWN_SESSION, "another session is open"));
        }
        if epoch != self.revision.epoch {
            return Err(Error::new(code::EPOCH_CHANGED, "the session was opened again"));
        }
        let node = if entry == 0 { 0 } else { self.ledger.head_after(entry).ok_or_else(gone)? };
        if self.on_poses(node) {
            let detail = "This entry was made with Jumble on. Its state cannot be shown with Jumble off.";
            return Err(Error::new(code::RETAINED_TOOL_NEEDS_JUMBLE_OFF, detail));
        }
        let state = self.replay_to(node)?;
        self.ledger.states.last = Some((node, state.clone()));
        Ok(state)
    }

    /// Whether the head at `node` is a value of the jumbling engine: a crossing, or a move of the poses.
    fn on_poses(&self, node: u64) -> bool {
        let found = &self.nodes[&node];
        node != 0 && found.recipe.is_none() && found.exit.is_none()
    }

    fn replay_to(&self, node: u64) -> Result<Snapshot, Error> {
        // With Jumble on the layer still holds the retained state that the crossing left.
        let mut head = self.head;
        while self.on_poses(head) {
            head = self.nodes[&head].parent;
        }
        let mut root = node;
        while self.nodes[&root].recipe.is_some() {
            root = self.nodes[&root].parent;
        }
        let states = &self.ledger.states;
        let kept = states.kept.get(&root).map(|state| (root, state));
        let last = states.last.as_ref().map(|(node, state)| (*node, state));
        let stored = [kept, last, Some((head, &self.current))].into_iter().flatten();
        let ways = stored.filter_map(|(from, state)| Some((state, self.way(from, node)?)));
        let Some((state, way)) = ways.min_by_key(|(_, way)| way.letters()) else {
            let detail = format!(
                "The state of this entry is no longer kept. Only the {EXITS} newest exits from Jumble keep theirs."
            );
            return Err(Error::new(code::REVISION_GONE, detail));
        };
        let state = if way.letters() == 0 { state.clone() } else { self.along(state, &way)? };
        if state.digest() != self.nodes[&node].digest {
            let detail = "the state read differs from the entry's recorded state";
            return Err(Error::new(code::STATE_HASH_MISMATCH, detail));
        }
        Ok(state)
    }

    /// `None` when something else than retained words lies between the nodes.
    fn way(&self, mut from: u64, mut to: u64) -> Option<Way<'_>> {
        let mut way = Way::default();
        while from != to {
            let (a, b) = (&self.nodes[&from], &self.nodes[&to]);
            if a.depth >= b.depth {
                way.back.push(a.recipe.as_ref()?);
                from = a.parent;
            } else {
                way.forward.push(b.recipe.as_ref()?);
                to = b.parent;
            }
        }
        Some(way)
    }

    fn along(&self, state: &Snapshot, way: &Way) -> Result<Snapshot, Error> {
        // A read commits nothing, so no orbit is protected from it.
        let mut replay = self.kernel.replay(state, &ProtectedSet::none())?;
        for recipe in &way.back {
            let letters = self.kernel.letters(recipe)?;
            replay.push(&letters.iter().rev().map(|&letter| -i64::from(letter)).collect::<Vec<_>>())?;
        }
        for recipe in way.forward.iter().rev() {
            let letters = self.kernel.letters(recipe)?;
            replay.push(&letters.iter().map(|&letter| i64::from(letter)).collect::<Vec<_>>())?;
        }
        match replay.finish() {
            Derivation::Derived(derived) => Ok(derived.state),
            Derivation::Refused(refused) => Err(refused.refusal.into()),
        }
    }
}
