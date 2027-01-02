//! How far a damaged journal is whole, and a new session of its whole steps (KN5.23; K2 W12, draft).
//!
//! The frames before the damage hold: each is one durable action with a checksum of its own. [`Reading::whole`] counts the
//! steps in them and those that are lost behind them, and [`Reading::rescue`] puts them into a new session's folder, byte for
//! byte. Neither writes to the damaged session.
//!
//! What is lost is counted by the numbers of the steps, which leave none out: a step that still reads behind the damage says
//! how many there were before it, and so does a note ([`super::NOTES`]). Where neither reaches the end, more may be lost,
//! and [`Whole::least`] says so. That is so behind a frame whose length does not read, behind an end that is cut off or
//! empty, which a step can have had as well as an append that did not end, and where a note names a later step than the
//! journal can have held.
//!
//! The locks in the new session are those of the last whole step. Whether a step behind it changed them is known where that
//! step reads, and where what is left of it says another row with the same locked orbits ([`Locks`]). What is left says so
//! only in one piece ([`untouched`]): a wrong byte in the name of a field would hide the field.

use std::collections::BTreeMap;

use c600_command::layer::locks::PREFIX as LAYERS;
use c600_command::recording::{PLAYBACK_FORMAT, RECORDING_FORMAT};
use c600_command::{Error, Table};
use c600_kernel::json::Value;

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
    /// Whether a recording that was made or changed behind the whole steps is lost, which is no step. `None` where the
    /// damage hides whether there was one.
    pub recordings: Option<bool>,
    /// Whether the locks were changed behind the whole steps.
    pub locks: Locks,
}

/// Whether the steps behind the whole ones changed what is locked: an orbit, a layer, or the policy.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Locks {
    Same,
    /// A step behind them does not say what it did, or nothing says that there was none.
    Perhaps,
    Changed,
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
        let recordings = match self.recordings {
            Some(false) => "",
            None => " Recordings made or changed after it may be lost too.",
            Some(true) => " Recordings made or changed after it are lost too.",
        };
        let locks = match self.locks {
            Locks::Same => "",
            Locks::Perhaps => " Changes to the locks after it may be lost too: look at the locks before you turn.",
            Locks::Changed => " Changes to the locks after it are lost too: look at the locks before you turn.",
        };
        format!("The solve is whole up to step {}. {lost}{recordings}{locks}", self.steps)
    }
}

/// How much of the notes is read to count what is lost: more than any solve has.
const ALL_NOTES: usize = 1 << 28;

/// How the names of the rows that change the locks begin.
const LOCK_ROWS: &str = "protection.";

/// What is known of the steps behind the whole ones.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Behind {
    /// The last step that was there for certain.
    last: u64,
    /// The last one that there can have been; `None` where nothing says it.
    most: Option<u64>,
    /// Whether a recording was among the records ([`Whole::recordings`]).
    recordings: Option<bool>,
    locks: Locks,
}

impl Behind {
    /// Something was there that says nothing of itself: `steps` at the most, where that is known.
    fn hidden(&mut self, steps: Option<u64>) {
        self.most = self.most.zip(steps).map(|(most, steps)| most + steps);
        self.locks = self.locks.max(Locks::Perhaps);
        self.recordings = self.recordings.filter(|&lost| lost);
    }
}

/// What the action `action` did to the locks, where those orbits were locked by themselves before it. A return of the
/// session's own rows can change the orbits and the policy, and in a journal from before locks left the undo a layer.
fn changed(action: &Value, orbits: &Value) -> Locks {
    let row = action.get("row").and_then(Value::as_str).unwrap_or_default();
    let writes = action.get("records").and_then(Value::as_array).unwrap_or_default();
    let layer = |write: &Value| write.get("name").and_then(Value::as_str).is_some_and(|name| name.starts_with(LAYERS));
    let same = !row.starts_with(LOCK_ROWS)
        && action.get("orbits") == Some(orbits)
        && action.get("policy").is_none()
        && !writes.iter().any(layer);
    if same {
        Locks::Same
    } else {
        Locks::Changed
    }
}

/// Where `words` stand in `payload` for the last time.
fn last_of(payload: &[u8], words: &str) -> Option<usize> {
    payload.windows(words.len()).rposition(|part| part == words.as_bytes())
}

/// What `text` has behind the number that it begins with.
fn behind_number(text: &[u8]) -> Option<&[u8]> {
    let digits = text.iter().take_while(|byte| byte.is_ascii_digit()).count();
    (digits > 0).then(|| &text[digits..])
}

/// What `text` has behind the value that it begins with: null, or a list with all that is in it.
fn behind_value(text: &[u8]) -> Option<&[u8]> {
    let (mut deep, mut quoted, mut escaped) = (0, false, false);
    for (at, byte) in text.iter().enumerate() {
        match byte {
            _ if escaped => escaped = false,
            b'\\' if quoted => escaped = true,
            b'"' => quoted = !quoted,
            _ if quoted => {}
            b'[' | b'{' => deep += 1,
            b']' | b'}' if deep == 0 => return None,
            b']' | b'}' if deep == 1 => return Some(&text[at + 1..]),
            b']' | b'}' => deep -= 1,
            b'n' if at == 0 => return text.strip_prefix(b"null"),
            _ if deep == 0 => return None,
            _ => {}
        }
    }
    None
}

/// Whether the damaged `payload` of an action proves that it left the locks as they were. The fields of an action stand in
/// the order of their names, so its own row is at its very end, before its target, and behind its orbits stand its order and
/// then its policy, where it has one, or its end state. Each is asked for with what stands beside it, so a wrong byte in it
/// proves nothing, and neither does a field of the same name in something that the action holds.
fn untouched(payload: &[u8], orbits: &Value) -> bool {
    let row = last_of(payload, "\"row\":\"").map(|at| &payload[at + "\"row\":\"".len()..]).and_then(|rest| {
        let name = rest.split(|&byte| byte == b'"').next()?;
        let target = rest[name.len()..].strip_prefix(b"\",\"target\":")?;
        let end = target.strip_prefix(b"null").or_else(|| behind_number(target))?;
        std::str::from_utf8(name).ok().filter(|_| end == b"}}")
    });
    let held = format!("\"orbits\":{},\"order\":", orbits.canonical());
    let no_policy = last_of(payload, &held)
        .and_then(|at| behind_number(&payload[at + held.len()..]))
        .is_some_and(|rest| rest.starts_with(b",\"post\":\""));
    let layer = last_of(payload, &format!("\"name\":\"{LAYERS}")).is_some();
    // What a return puts back can be a layer, and then only its name says so. Where it put back nothing, its request follows
    // its turns at once.
    let none = || {
        let turns = last_of(payload, "\",\"recipe\":").map(|at| &payload[at + "\",\"recipe\":".len()..]);
        turns.and_then(behind_value).is_some_and(|rest| rest.starts_with(b",\"request\":\""))
    };
    let other = |row: &str| {
        let returns = row.ends_with(".undo") || row.ends_with(".redo") || row.ends_with(".undo.partial");
        !row.starts_with(LOCK_ROWS) && (!returns || none()) && Table::h08().row(row).is_some()
    };
    row.is_some_and(other) && no_policy && !layer
}

/// What an action whose record does not read did to the locks, by what is left of its `payload`.
fn may_have_changed(payload: &[u8], orbits: &Value) -> Locks {
    if last_of(payload, &format!("\"row\":\"{LOCK_ROWS}")).is_some() {
        Locks::Changed
    } else if untouched(payload, orbits) {
        Locks::Same
    } else {
        Locks::Perhaps
    }
}

/// What stands in `rest`, behind the whole steps, of which `last` is the last and left `orbits` locked by themselves.
fn behind(rest: &[u8], last: u64, orbits: &Value) -> Behind {
    let mut known = Behind { last, most: Some(last), recordings: Some(false), locks: Locks::Same };
    let mut at = 0;
    while at < rest.len() {
        let here = &rest[at..];
        let Some(length) = journal::framed(here) else {
            if journal::torn(here) {
                // An append that did not end was no step yet. But the journal is damaged, and one whose end was cut off or
                // emptied looks the same: this can have been a step, with others behind it.
                known.hidden(None);
                break;
            }
            // Nothing says where this frame ends.
            known.hidden(None);
            at = (at + 1..rest.len()).find(|&next| journal::whole(&rest[next..]).is_some()).unwrap_or(rest.len());
            continue;
        };
        let payload = &here[journal::HEAD..journal::HEAD + length];
        let names = |name: &str| last_of(payload, &format!("\"{name}\"")).is_some();
        let is = |record: &str| last_of(payload, &format!("\"record\":\"{record}\"")).is_some();
        match journal::whole(here).and_then(read_record) {
            Some(Record::Action(action)) => {
                // Its number counts everything before it. Where one is left out, the frame of that is gone.
                let order = action.get("order").and_then(nat);
                if order.is_none_or(|order| order > known.last + 1) {
                    known.hidden(Some(0));
                }
                known.last = order.map_or(known.last + 1, |order| known.last.max(order));
                known.most = match order {
                    Some(_) => Some(known.last),
                    None => known.most.map(|most| most + 1),
                };
                known.locks = known.locks.max(changed(&action, orbits));
            }
            Some(Record::Workspace { kind, .. }) if kind == RECORDING_FORMAT => known.recordings = Some(true),
            Some(_) => {}
            None => {
                // One record, whatever it is. The damage may lie in what names its kind.
                let recording = names(RECORDING_FORMAT);
                let other = is(EPOCH) || is(WORKSPACE);
                let step = is(ACTION) || !other && (names(ACTION) || names("transaction"));
                let other = other || names(EPOCH) || names(WORKSPACE) || recording || names(PLAYBACK_FORMAT);
                if step {
                    known.last += 1;
                    known.most = known.most.map(|most| most + 1);
                    known.locks = known.locks.max(may_have_changed(payload, orbits));
                } else if !other {
                    known.hidden(Some(1));
                } else if recording {
                    known.recordings = Some(true);
                } else if !names(EPOCH) && !names(PLAYBACK_FORMAT) {
                    // It is no step, and what it kept does not say what it was.
                    known.recordings = known.recordings.filter(|&lost| lost);
                }
            }
        }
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

    /// The lines of the notes, whatever they fit, up to `limit` bytes.
    fn lines(&self, limit: usize) -> Vec<u8> {
        self.disk.disk().read_start(NOTES, limit).ok().flatten().unwrap_or_default()
    }

    /// How far a damaged journal is whole; `None` for one without damage, and for one that a newer version wrote on
    /// ([`Reading::newer`]).
    pub fn whole(&self) -> Result<Option<Whole>, Error> {
        if self.held.damaged.is_none() || self.held.newer || self.torn.is_some() {
            return Ok(None);
        }
        let steps = self.held.transactions.len() as u64;
        let bytes = self.bytes()?;
        let orbits = self.held.transactions.last().map_or(&self.genesis().orbits, |action| &action.orbits);
        let orbits = Value::Array(orbits.iter().map(|&orbit| Value::Int(orbit as i64)).collect());
        let Behind { mut last, mut most, mut recordings, mut locks } =
            behind(&bytes[self.held.whole as usize..], steps, &orbits);
        // A note is written after its step. One of a step that is not known otherwise says that it was there. Where the
        // journal cannot have had it any more, its end is gone, and nothing says how much that was.
        for (_, note) in self.lines(ALL_NOTES).split(|&byte| byte == b'\n').filter_map(Note::read) {
            if note.order > last {
                (last, locks) = (note.order, locks.max(Locks::Perhaps));
                most = most.filter(|&most| most >= last);
                if most.is_none() {
                    recordings = recordings.filter(|&lost| lost);
                }
            }
        }
        let least = most.is_none_or(|most| most > last);
        let start = self.held.transactions.iter().take_while(|action| action.command.starts_with("start/")).count();
        Ok(Some(Whole { steps, start: start as u64, lost: last - steps, least, recordings, locks }))
    }

    /// Puts the whole steps into the new session's folder that `fresh` builds: the journal up to the damage and the notes of
    /// those steps. The objects that they cite, and everything else, are the caller's to bring.
    pub fn rescue(&self, fresh: &Fresh) -> Result<(), Error> {
        let bytes = self.bytes()?;
        fresh.file(JOURNAL, &bytes[..self.held.whole as usize]).map_err(io)?;
        let actions = self.held.transactions.iter().map(|action| action.order);
        let digests: BTreeMap<u64, &String> = actions.zip(&self.held.digests).collect();
        let mut kept = Vec::new();
        let limit = digests.len().saturating_add(1).saturating_mul(NOTE_BYTES);
        for line in self.lines(limit).split(|&byte| byte == b'\n') {
            if Note::read(line).is_some_and(|(digest, note)| digests.get(&note.order) == Some(&&digest)) {
                kept.extend_from_slice(line);
                kept.push(b'\n');
            }
        }
        fresh.file(NOTES, &kept).map_err(io)
    }
}
