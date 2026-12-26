//! The notes of time and origin beside the journal (P4, part 2; the ruling of 25 December 2026; draft).
//!
//! [`NOTES`] holds one line for each durable action ([`Note::line`]), appended after the action's frame is durable and
//! bound to it by the order and the SHA-256 of the frame's payload. The file decides nothing. A line counts only when
//! its order and its digest fit the journal, so a cut, foreign, doubled or missing line, or a file that does not read,
//! is an action whose time and origin are not known, and no damage. A line is not synced: a power cut can take the last
//! ones, and the next line then starts after a line end of its own. An opening reads at most [`NOTE_BYTES`] for each
//! action of the journal and one more, and what stands behind is not recorded.
//!
//! [`HANDED`] holds the words that the session's runs handed out, by their digests, each line with the provenance block of
//! the run ([`c600_command::CommandLayer::run_handed_out`]), so that such a word stays the script's when it comes back
//! after a restart. It decides nothing either and is not synced. The layer writes its form and bounds it.

use std::collections::BTreeMap;

use c600_command::{Note, NOTE_BYTES};

use super::{Inner, JournalStore};

/// The file of the notes, beside the journal.
pub const NOTES: &str = "notes";
/// The file of the words that runs handed out, beside the journal.
pub const HANDED: &str = "handed";

/// Where the next line goes.
pub(super) enum End {
    /// After the last line, or into a new file.
    Whole,
    /// After a line end of its own: the file was not read, or its last line may be cut.
    Open,
    /// Into memory ([`JournalStore::hold_notes`], [`JournalStore::fresh`]).
    Held(Vec<u8>),
}

impl JournalStore {
    /// Holds the notes in memory instead of writing them, for a session whose folder is still being made and takes no
    /// append beside the journal. The maker puts [`JournalStore::held_notes`] into the folder as one file.
    pub fn hold_notes(&self) {
        self.inner().notes = End::Held(Vec::new());
    }

    /// The bytes of the whole [`NOTES`] file held since [`JournalStore::hold_notes`]; empty without it.
    pub fn held_notes(&self) -> Vec<u8> {
        match &self.inner().notes {
            End::Held(lines) => lines.clone(),
            _ => Vec::new(),
        }
    }
}

impl Inner {
    /// Appends `lines` to [`HANDED`], or puts them in the place of what stands there.
    pub(super) fn hand_out(&mut self, lines: &[u8], anew: bool) -> bool {
        // A folder that is still being made takes no file from here, and no run of a program works in it.
        if matches!(self.notes, End::Held(_)) {
            return false;
        }
        let written = match anew {
            true => self.journal.replace_beside(HANDED, lines),
            false => self.journal.append_beside(HANDED, lines),
        };
        written.is_ok()
    }

    /// The first `limit` bytes of [`HANDED`]; none of a file that does not read.
    pub(super) fn handed_out(&mut self, limit: usize) -> Vec<u8> {
        self.journal.read_start(HANDED, limit).ok().flatten().unwrap_or_default()
    }

    /// Appends the line of an action that the journal holds, and answers whether it is written.
    pub(super) fn note(&mut self, note: &Note) -> bool {
        self.settle();
        // From the newest: a note follows its action.
        let action = self.held.transactions.iter().rposition(|action| action.order == note.order);
        let Some(line) = action.and_then(|index| note.line(&self.held.digests[index])) else { return false };
        let line = match &mut self.notes {
            End::Held(lines) => {
                lines.extend_from_slice(line.as_bytes());
                return true;
            }
            End::Whole => line,
            End::Open => format!("\n{line}"),
        };
        let written = self.journal.append_beside(NOTES, line.as_bytes()).is_ok();
        self.notes = if written { End::Whole } else { End::Open };
        written
    }

    /// The notes whose lines fit the journal, by the order of their actions. Two that fit one action are none.
    pub(super) fn notes(&mut self) -> BTreeMap<u64, Note> {
        self.settle();
        let bytes = match &self.notes {
            End::Held(lines) => lines.clone(),
            _ => {
                let limit = NOTE_BYTES * (self.held.transactions.len() + 1);
                let Ok(bytes) = self.journal.read_start(NOTES, limit) else { return BTreeMap::new() };
                let bytes = bytes.unwrap_or_default();
                let ended = bytes.len() < limit && bytes.last().is_none_or(|&end| end == b'\n');
                self.notes = if ended { End::Whole } else { End::Open };
                bytes
            }
        };
        let actions = self.held.transactions.iter().map(|action| action.order);
        let digests: BTreeMap<u64, &String> = actions.zip(&self.held.digests).collect();
        let mut notes: BTreeMap<u64, Option<Note>> = BTreeMap::new();
        for (digest, note) in bytes.split(|&byte| byte == b'\n').filter_map(Note::read) {
            if digests.get(&note.order) == Some(&&digest) {
                notes.entry(note.order).and_modify(|first| *first = None).or_insert(Some(note));
            }
        }
        notes.into_iter().filter_map(|(order, note)| Some((order, note?))).collect()
    }
}
