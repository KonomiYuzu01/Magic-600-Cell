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

/// How many turns are made before a host hears how far a long way is.
const CHUNK: usize = 4096;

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

/// The nodes from one to another: back over the first ones, then forward over the second ones, last first.
#[derive(Default)]
pub(super) struct Way<'a> {
    back: Vec<&'a Node>,
    forward: Vec<&'a Node>,
}

impl Way<'_> {
    pub(super) fn nodes(&self) -> impl Iterator<Item = &Node> {
        self.back.iter().chain(self.forward.iter().rev()).copied()
    }

    /// How many turns it has.
    pub(super) fn letters(&self) -> usize {
        self.nodes().map(|node| node.recipe.as_ref().map_or(node.twists.len(), Recipe::primitive_count)).sum()
    }

    /// Whether only retained words lie on it.
    fn retained(&self) -> bool {
        self.nodes().all(|node| node.recipe.is_some())
    }

    /// Whether Jumble is on all along it, or off.
    pub(super) fn in_one_mode(&self) -> bool {
        self.retained() || self.nodes().all(|node| !node.twists.is_empty())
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
    pub(super) fn on_poses(&self, node: u64) -> bool {
        let found = &self.nodes[&node];
        node != 0 && found.recipe.is_none() && found.exit.is_none()
    }

    /// Whether the entry `entry` of any history has turns, or went to another step, and so may have moved pieces. A number
    /// that is no entry is `KN2:stale.revision_gone`, and an entry whose turns were made with Jumble on, or which went to
    /// such a one, `KN5:input.retained_tool_needs_jumble_off`.
    pub fn entry_turned(&self, entry: u64) -> Result<bool, Error> {
        let head = self.ledger.head_after(entry).ok_or_else(gone)?;
        let (on_poses, turned) = match self.nodes.get(&entry) {
            Some(node) => (!node.twists.is_empty(), node.recipe.is_some()),
            // It makes no node of its own.
            None => {
                let goes = self.ledger.row(entry).is_some_and(|row| [branches::OPEN, branches::SELECT].contains(&row));
                (goes && self.on_poses(head), goes)
            }
        };
        if on_poses {
            let detail = "This step was made with Jumble on. What it moved is known only for steps with Jumble off.";
            return Err(Error::new(code::RETAINED_TOOL_NEEDS_JUMBLE_OFF, detail));
        }
        Ok(turned)
    }

    /// The states with Jumble off from which another thread can work out an earlier one, each with its action (0 is the
    /// session's start): those that are kept, and the newest. A snapshot's clone shares its labels.
    pub fn standing_states(&self) -> Vec<(u64, Snapshot)> {
        let kept = self.ledger.states.kept.iter().map(|(node, state)| (*node, state.clone()));
        kept.chain([(self.retained_head(), self.current.clone())]).collect()
    }

    /// The node of the state `current`: with Jumble on the layer still holds the retained one that the crossing left.
    fn retained_head(&self) -> u64 {
        let mut head = self.head;
        while self.on_poses(head) {
            head = self.nodes[&head].parent;
        }
        head
    }

    fn replay_to(&self, node: u64) -> Result<Snapshot, Error> {
        let head = self.retained_head();
        let mut root = node;
        while self.nodes[&root].recipe.is_some() {
            root = self.nodes[&root].parent;
        }
        if let Some(state) = self.kept_state(node) {
            return Ok(state);
        }
        let states = &self.ledger.states;
        let kept = states.kept.get(&root).map(|state| (root, state));
        let last = states.last.as_ref().map(|(node, state)| (*node, state));
        let stored = [kept, last, Some((head, &self.current))].into_iter().flatten();
        let ways = stored.map(|(from, state)| (state, self.way(from, node))).filter(|(_, way)| way.retained());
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

    /// The state just after `node`, which stands with Jumble off, also behind an exit that is older than the newest
    /// [`EXITS`]: its poses, which an undo needs, give its labels.
    pub(super) fn labels_at(&self, node: u64) -> Result<Snapshot, Error> {
        let refused = match self.replay_to(node) {
            Err(error) if error.code == code::REVISION_GONE => error,
            answer => return answer,
        };
        let mut exit = node;
        while self.nodes[&exit].recipe.is_some() {
            exit = self.nodes[&exit].parent;
        }
        let state = self.exit_labels(self.exit_point(exit).ok_or(refused)?)?;
        let state = self.along(&state, &self.way(exit, node))?;
        match state.digest() == self.nodes[&node].digest {
            true => Ok(state),
            false => Err(Error::new(code::STATE_HASH_MISMATCH, "the exit's poses do not lead to the recorded state")),
        }
    }

    /// The nodes between two of them, by their numbers: back over the first ones, then forward over the second ones, last
    /// first. A return leads on from the entry of its mark, so it is on no way itself.
    pub(super) fn hops(&self, mut from: u64, mut to: u64) -> (Vec<u64>, Vec<u64>) {
        let (mut back, mut forward) = (Vec::new(), Vec::new());
        while from != to {
            let (node, passed) = if from > to { (&mut from, &mut back) } else { (&mut to, &mut forward) };
            *node = match self.marks.of(*node) {
                Some(mark) => mark.entry,
                None => {
                    passed.push(*node);
                    self.nodes[node].parent
                }
            };
        }
        (back, forward)
    }

    /// The way between two nodes.
    pub(super) fn way(&self, from: u64, to: u64) -> Way<'_> {
        let (back, forward) = self.hops(from, to);
        let nodes = |hops: Vec<u64>| hops.iter().map(|node| &self.nodes[node]).collect();
        Way { back: nodes(back), forward: nodes(forward) }
    }

    /// The turns of a way over retained words.
    pub(super) fn letters_of(&self, way: &Way) -> Result<Vec<i64>, Error> {
        let mut letters = Vec::with_capacity(way.letters());
        for recipe in way.back.iter().filter_map(|node| node.recipe.as_ref()) {
            letters.extend(self.kernel.letters(recipe)?.iter().rev().map(|&letter| -i64::from(letter)));
        }
        for recipe in way.forward.iter().rev().filter_map(|node| node.recipe.as_ref()) {
            letters.extend(self.kernel.letters(recipe)?.iter().map(|&letter| i64::from(letter)));
        }
        Ok(letters)
    }

    /// The turns of a way with Jumble on, each an item of the pinned menu with its rotation record.
    pub(super) fn pinned_word(&self, way: &Way) -> Result<(Vec<Twist>, Vec<Value>), Error> {
        let back = way.back.iter().flat_map(|node| node.twists.iter().rev());
        let forward = way.forward.iter().rev().flat_map(|node| &node.twists);
        let back = back.map(|twist| (twist.grip, transpose(&twist.matrix)));
        self.pinned(back.chain(forward.map(|twist| (twist.grip, (*twist.matrix).clone()))))
    }

    fn along(&self, state: &Snapshot, way: &Way) -> Result<Snapshot, Error> {
        // A read commits nothing, so no orbit is protected from it.
        let mut replay = self.kernel.replay(state, &ProtectedSet::none())?;
        let done = self.told.done();
        for (at, letters) in self.letters_of(way)?.chunks(CHUNK).enumerate() {
            self.told.reach(done + (at * CHUNK) as u64);
            replay.push(letters)?;
        }
        match replay.finish() {
            Derivation::Derived(derived) => Ok(derived.state),
            Derivation::Refused(refused) => Err(refused.refusal.into()),
        }
    }
}
