//! How far a damaged journal is whole, and a new session of its whole steps (KN5.23; K2 W12, draft).
//!
//! The frames before the damage hold: each is one durable action with a checksum of its own. [`Reading::whole`] counts the
//! steps in them and those that are lost behind them, and [`Reading::rescue`] puts them into a new session's folder, byte for
//! byte. Neither writes to the damaged session.
//!
//! What is lost is counted by the numbers of the steps, which leave none out: a step that still reads behind the damage says
//! how many there were before it, and so does a note ([`super::NOTES`]). Where neither reaches the end, more may be lost,
//! and [`Whole::least`] says so.

use std::collections::BTreeMap;

use c600_command::recording::RECORDING_FORMAT;
use c600_command::Error;

use super::{io, nat, read_record, Frames, Note, Reading, Record, ACTION, EPOCH, NOTES, NOTE_BYTES, WORKSPACE};
use crate::store::JOURNAL;
use crate::types::code;
use crate::{journal, Fresh};

/// What stays of a damaged journal, and what does not.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Whole {
    /// The steps before the damage. The last of them has this number.
    pub steps: u64,
    /// How many of them only made the session, before anything that its user did.
    pub start: u64,
    /// The steps that are known to have been there behind them, and that do not come back.
    pub lost: u64,
    /// Whether more than [`Whole::lost`] may be.
    pub least: bool,
    /// Whether a recording that was made or changed behind the whole steps is lost, which is no step.
    pub recordings: bool,
}

impl Whole {
    /// Whether a step of the user's own is whole.
    pub fn worth(&self) -> bool {
        self.steps > self.start
    }

    /// The sentence for the user. Whatever tells of a rescue uses this one.
    pub fn says(&self) -> String {
        let lost = match (self.lost, self.least) {
            (0, false) => "No step after it is lost.".to_owned(),
            (0, true) => "Steps after it may be lost, and nothing says how many.".to_owned(),
            (1, false) => "The step after it does not read and is lost.".to_owned(),
            (n, false) => format!("The {n} steps after it do not read and are lost."),
            (1, true) => "At least 1 step after it is lost.".to_owned(),
            (n, true) => format!("At least {n} steps after it are lost."),
        };
        let recordings = if self.recordings { " Recordings made or changed after it are lost too." } else { "" };
        format!("The solve is whole up to step {}. {lost}{recordings}", self.steps)
    }
}

/// What is known of the steps behind the whole ones.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Behind {
    /// The last step that was there for certain.
    last: u64,
    /// The last one that there can have been; `None` where nothing says it.
    most: Option<u64>,
    /// Whether a recording was among the records.
    recordings: bool,
}

/// What stands in `rest`, behind the whole steps, of which `last` is the last.
fn behind(rest: &[u8], last: u64) -> Behind {
    let mut known = Behind { last, most: Some(last), recordings: false };
    let mut at = 0;
    while at < rest.len() {
        let here = &rest[at..];
        let Some(length) = journal::framed(here) else {
            if journal::torn(here) {
                // An append that did not end was no step yet.
                break;
            }
            // Nothing says where this frame ends.
            known.most = None;
            at = (at + 1..rest.len()).find(|&next| journal::whole(&rest[next..]).is_some()).unwrap_or(rest.len());
            continue;
        };
        let payload = &here[journal::HEAD..journal::HEAD + length];
        let names = |record: &str| {
            let name = format!("\"{record}\"");
            payload.windows(name.len()).any(|part| part == name.as_bytes())
        };
        match journal::whole(here).and_then(read_record) {
            Some(Record::Action(action)) => {
                // Its number counts everything before it.
                known.last = action.get("order").and_then(nat).map_or(known.last + 1, |order| known.last.max(order));
                known.most = Some(known.last);
            }
            Some(_) => {}
            None => {
                // One record, whatever it is.
                let step = names(ACTION);
                known.last += u64::from(step);
                let other = names(EPOCH) || names(WORKSPACE);
                known.most = known.most.map(|most| most + u64::from(step || !other));
            }
        }
        known.recordings |= names(WORKSPACE) && names(RECORDING_FORMAT);
        at += journal::FRAMING + length;
    }
    known
}

impl Reading {
    /// The bytes of the journal, as long as it is the one that was read.
    fn bytes(&self) -> Result<Vec<u8>, Error> {
        let bytes = self.disk.disk().read(JOURNAL).map_err(io)?.unwrap_or_default();
        let scan = journal::scan(&bytes);
        let same = Frames { torn: self.frames.torn, ..Frames::of(&scan, None) } == self.frames;
        same.then_some(bytes)
            .ok_or_else(|| Error::new(code::PERSISTENCE_FORMAT, "the journal changed while it was read"))
    }

    /// The lines of the notes, whatever they fit.
    fn lines(&self, actions: u64) -> Vec<u8> {
        let limit = usize::try_from(actions).unwrap_or(usize::MAX).saturating_add(1).saturating_mul(NOTE_BYTES);
        self.disk.disk().read_start(NOTES, limit).ok().flatten().unwrap_or_default()
    }

    /// How far a damaged journal is whole; `None` for one without damage.
    pub fn whole(&self) -> Result<Option<Whole>, Error> {
        if self.held.damaged.is_none() || self.torn.is_some() {
            return Ok(None);
        }
        let steps = self.held.transactions.len() as u64;
        let bytes = self.bytes()?;
        let Behind { mut last, most, recordings } = behind(&bytes[self.held.whole as usize..], steps);
        // A note is written after its step. One of a step that is not known otherwise says that it was there.
        for (_, note) in self.lines(last).split(|&byte| byte == b'\n').filter_map(Note::read) {
            last = last.max(note.order);
        }
        let least = most.is_none_or(|most| most > last);
        let start = self.held.transactions.iter().take_while(|action| action.command.starts_with("start/")).count();
        Ok(Some(Whole { steps, start: start as u64, lost: last - steps, least, recordings }))
    }

    /// Puts the whole steps into the new session's folder that `fresh` builds: the journal up to the damage and the notes of
    /// those steps. The objects that they cite, and everything else, are the caller's to bring.
    pub fn rescue(&self, fresh: &Fresh) -> Result<(), Error> {
        let bytes = self.bytes()?;
        fresh.file(JOURNAL, &bytes[..self.held.whole as usize]).map_err(io)?;
        let actions = self.held.transactions.iter().map(|action| action.order);
        let digests: BTreeMap<u64, &String> = actions.zip(&self.held.digests).collect();
        let mut kept = Vec::new();
        for line in self.lines(digests.len() as u64).split(|&byte| byte == b'\n') {
            if Note::read(line).is_some_and(|(digest, note)| digests.get(&note.order) == Some(&&digest)) {
                kept.extend_from_slice(line);
                kept.push(b'\n');
            }
        }
        fresh.file(NOTES, &kept).map_err(io)
    }
}
