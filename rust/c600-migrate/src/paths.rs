//! The replay of a session along the paths to its saved states. The paths share most of their events, so each event is
//! replayed once, on the first path that holds it: its digests are compared with the event's there, a saved state on the
//! way is compared with the digest at its event, and a later path goes on from the state at which it leaves.

use std::collections::{BTreeMap, BTreeSet};

use c600_digest::sha256_hex;

use crate::package::{Replay, LABEL_COUNT};

const FAILED: &str = "The checkpoint path failed replay.";
const DIFFER: &str = "Event boundary hashes differ from the replay.";
const INCOMPLETE: &str = "The replay did not produce the complete state at the recorded boundary.";

/// The replayed events of one session, named by `K`. `None` is the solved root.
pub(crate) struct Paths<'a, K> {
    replay: &'a dyn Replay,
    /// Where a later path leaves the earlier ones, and the first path's end.
    wanted: BTreeSet<Option<K>>,
    /// The labels there, once a replay reached them.
    kept: BTreeMap<Option<K>, Vec<i32>>,
    /// The digest of the state behind each event that the replay bears out.
    checked: BTreeMap<Option<K>, String>,
    /// The events whose own digests the replay contradicts. No path through one is good.
    broken: BTreeSet<K>,
}

impl<'a, K: Copy + Ord> Paths<'a, K> {
    /// `heads` are the ends of the paths in the order in which they are followed.
    pub fn new(
        replay: &'a dyn Replay,
        heads: impl IntoIterator<Item = Option<K>>,
        parent: impl Fn(K) -> Option<K>,
    ) -> Self {
        let (mut seen, mut wanted) = (BTreeSet::new(), BTreeSet::new());
        for head in heads {
            if wanted.is_empty() {
                wanted.insert(head);
            }
            let mut at = head;
            while let Some(id) = at.filter(|id| seen.insert(*id)) {
                at = parent(id);
            }
            if at.is_some() && at != head {
                wanted.insert(at);
            }
        }
        replay.begins(seen.len());
        Self { replay, wanted, kept: BTreeMap::new(), checked: BTreeMap::new(), broken: BTreeSet::new() }
    }

    /// The digest of the state behind `id`, once a replay bore out the whole path to it.
    pub fn digest(&self, id: Option<K>) -> Option<&str> {
        self.checked.get(&id).map(String::as_str)
    }

    /// The labels behind the first path's end or behind an event where a later path leaves, once they are replayed.
    pub fn labels(&self, id: Option<K>) -> Option<&[i32]> {
        self.kept.get(&id).map(Vec::as_slice)
    }

    /// Whether [`Paths::follow`] can start behind `id`, so that nothing before it is walked again.
    pub fn is_start(&self, id: K) -> bool {
        self.kept.contains_key(&Some(id)) || self.is_broken(id)
    }

    /// Whether the replay contradicts the event `id`, so that nothing behind it is replayed.
    pub fn is_broken(&self, id: K) -> bool {
        self.broken.contains(&id)
    }

    /// Replays `events`, the rest of a path behind `start`, the solved root or an event that [`Paths::is_start`] names.
    /// `agrees` says whether an event has these digests before and behind it. The error says what the replay does not
    /// bear out.
    pub fn follow(
        &mut self,
        mut start: Option<K>,
        mut events: &[(K, &[i32])],
        agrees: impl Fn(K, &str, &str) -> bool,
    ) -> Result<(), &'static str> {
        if start.is_some_and(|id| self.is_broken(id)) {
            return Err(DIFFER);
        }
        loop {
            // One piece goes to the next event whose labels a later path needs.
            let here = events.iter().position(|(id, _)| self.wanted.contains(&Some(*id)));
            let (piece, rest) = events.split_at(here.map_or(events.len(), |at| at + 1));
            let words: Vec<_> = piece.iter().map(|(_, word)| *word).collect();
            let state = self.replay.replay_from(self.labels(start), &words).map_err(|_| FAILED)?;
            let digests = &state.boundary_sha256;
            if digests.len() != piece.len() + 1 || self.digest(start).is_some_and(|known| known != digests[0]) {
                return Err(DIFFER);
            }
            self.checked.insert(start, digests[0].clone());
            for ((id, _), pair) in piece.iter().zip(digests.windows(2)) {
                if !agrees(*id, &pair[0], &pair[1]) {
                    self.broken.insert(*id);
                    return Err(DIFFER);
                }
                self.checked.insert(Some(*id), pair[1].clone());
            }
            let labels: Vec<u8> = state.labels.iter().flat_map(|label| label.to_le_bytes()).collect();
            if labels.len() != 4 * LABEL_COUNT || digests.last() != Some(&sha256_hex(&labels)) {
                return Err(INCOMPLETE);
            }
            let end = piece.last().map_or(start, |(id, _)| Some(*id));
            if self.wanted.contains(&end) {
                self.kept.insert(end, state.labels);
            }
            if rest.is_empty() {
                return Ok(());
            }
            (start, events) = (end, rest);
        }
    }
}
