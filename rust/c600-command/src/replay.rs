//! Offline replay of a solve's journal prefix into a short film, apart from the live solve.
//!
//! Position rule:
//! 1. A film lasts at most 60 seconds at most 30 positions per second, so at most 1,800 positions total.
//! 2. Position 0 is always the exact start state at film time 0 ms; position i sits at film time i * 1000 / 30 ms.
//! 3. Let E be the count of visible moving entries up to target (a passed-over jumble stretch counts as 1),
//!    and let span s_e = max(1, turns_e) for each entry. Budget B = 1,799 step positions after start.
//! 4. If sum(s_e) <= B: emit every primitive turn of every entry (and 1 position for each 0-turn entry).
//! 5. If E <= B < sum(s_e): keep every entry (none is swallowed). Pick the largest cap c >= 1 with
//!    sum(min(s_e, c)) <= B; assign k_e = min(s_e, c) plus 1 to the first B - sum entries with s_e > c.
//! 6. Within an entry of t turns given k positions, emit at turns floor(j * t / k) for j = 1..=k (evenly spaced, exact end).
//! 7. If E > B: pick B entries evenly at 1-based indices floor(j * E / B) for j = 1..=B, emitting each entry's exact end.
//! 8. Start and end are exact; the choice is pure integer arithmetic and identical for the same prefix and target.
//!
//! What must never happen, and what prevents it:
//! - A position that the solve did not have. The plan and the reader play the journal with the same [`Walk`]. It
//!   compares the state after every entry, of every kind, with the entry's own `pre` and `post` before anything of the
//!   entry is given; an entry with several positions is played whole first. A mismatch is an error that names the
//!   entry (`e<order>`, and [`FilmReader::entry`]).
//! - The poses of another exit. Each exit has its own episode ([`Episode`]), by the exit's order, whether an undo or a
//!   redo asks for it. What is not kept is played again from the journal, never guessed.
//! - A film of another journal than the planned one. Every scheduled entry carries the running digest of the frames up
//!   to it, and the reader compares it first; a frame that is read again must have the checksum it had.
//! - An action that the program would refuse. The plan judges what moves the puzzle by the rules of the command
//!   layer's replay, and the layer itself judges all the rest ([`Audit`]).
//! - A write. Nothing here opens a file for writing, and a torn last frame is left where it is.
//! - A stop that waits for a long entry. `stop` is asked at least once per [`STOP_TURN_LIMIT`] turns, between two
//!   frames and between the steps of reading one.

use std::collections::{BTreeMap, VecDeque};
use std::fs::{self, File};
use std::io::{BufRead, BufReader, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use c600_digest::{hex, sha256, sha256_hex, Sha256};
use c600_jumble::codes::PIECE_WOULD_MOVE;
use c600_jumble::levels::{self, Base, Derivation as JDerivation, Derived, WordDigest};
use c600_jumble::q5::{identity4, transpose};
use c600_jumble::twist::{Menu, Twist};
use c600_jumble::{rotation, Context};
use c600_kernel::json::{self, Value};
use c600_kernel::request::{menu_request, Binding, MenuPin, Operation};
use c600_kernel::{Derivation, Kernel, ProtectedSet, ProtectionMode, Recipe, Snapshot, Step, SLOTS};

use crate::jumble::{self, JUMBLE_OFF_ROW, JUMBLE_ON_ROW, JUMBLE_TWIST_ROW, JUMBLE_WORD_ROW};
use crate::layer::locks::{self, End, Locks};
use crate::layer::marks::RESTORE_ROW;
use crate::layer::notes::{Note, NOTE_BYTES};
use crate::layer::{
    kernel_error, steps_json, word_steps, Caller, CommandLayer, Jumbled, JUMBLE_ON_MODE, MODE, ONE_KEY_ROW,
    PARTIAL_UNDO_ROW, POLICY_ROW,
};
use crate::receipt::{code, Error, Revision};
use crate::recording::{PlaybackState, Recording, PLAYBACK_FORMAT, RECORDING_FORMAT};
use crate::store::{identity_from_json, kind_of, unread, Fate, Genesis, Profile, Store, Transaction, TransactionKind};
use crate::table::Table;
use crate::token::Secret;
use crate::tree::HELD;
use crate::twist::Twists;

pub const MAX_FILM_SECONDS: u64 = 60;
pub const MAX_POSITIONS_PER_SECOND: u64 = 30;
pub const MAX_POSITIONS: usize = (MAX_FILM_SECONDS * MAX_POSITIONS_PER_SECOND) as usize;
/// The most turns between two questions whether to stop.
pub const STOP_TURN_LIMIT: usize = 2_000;
const MAX_STEPS: usize = MAX_POSITIONS - 1;
/// The same for turns of poses off the lattice, each of which takes the jumbling engine about as long as
/// [`STOP_TURN_LIMIT`] turns on it.
const SLOW_TURNS: usize = 1;
/// How many exits keep their poses at hand; an older one is played again.
const KEPT_EXITS: usize = 8;
/// The letters of one word step, and the turns of one recipe, that the program writes for a word it makes itself.
const WORD_CHUNK: usize = 100_000;
const MAX_RESET: usize = 3_000_000;
const FORMAT: &str = "c600-command-journal-draft-1";
const HEAD: usize = 8;
const TAIL: usize = 32;
const FRAMING: u64 = (HEAD + TAIL) as u64;
const MAX_PAYLOAD: usize = 1 << 24;
const MAX_OBJECT: usize = 67_108_864;
const RESET_ROW: &str = "session.reset";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum JumblePolicy {
    Show,
    PassOver,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct FilmTime {
    pub millis: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SolveTime {
    Recorded(String),
    Unknown,
}

/// The part of a journal that a film is bound to: its whole frames when it was captured.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Prefix {
    pub session: String,
    pub bytes: u64,
    pub frames: u64,
    pub actions: u64,
    pub digest: String,
    pub notes_bytes: u64,
    /// The bytes after the last whole frame, of an append that was cut off or still runs; 0 when there are none. The
    /// film leaves them out, as the program does when it opens the solve, and they stay in the file.
    pub torn_tail: u64,
}

#[derive(Clone)]
pub struct JumbleMenu {
    pub context: Arc<Context>,
    pub menu: Arc<Menu>,
}

#[derive(Clone, Debug)]
pub enum PositionState {
    Labels(Snapshot),
    Poses(Box<Derived>),
}

#[derive(Clone, Debug)]
pub struct Position {
    pub entry: u64,
    pub turn_in_entry: u64,
    pub turns: u64,
    pub digest: String,
    pub state: PositionState,
    pub in_jumble: bool,
    pub still: bool,
    pub film_time: FilmTime,
    pub solve_time: SolveTime,
}

/// A SHA-256.
type Sum = [u8; 32];

#[derive(Clone, Debug)]
struct ScheduledEntry {
    order: u64,
    slots: u64,
    still: bool,
    /// The running digest of the journal's frames up to this entry's own.
    chain: Sum,
}

#[derive(Clone, Debug)]
pub struct Plan {
    pub prefix: Prefix,
    pub target: u64,
    pub entries: u64,
    pub turns: u64,
    pub last: u64,
    pub positions: usize,
    pub duration: FilmTime,
    pub jumble_policy: JumblePolicy,
    /// The running digest after the session's own frame.
    start: Sum,
    schedule: Vec<ScheduledEntry>,
    notes: BTreeMap<u64, String>,
}

/// What a reader holds at one moment. `offset_entries` counts the entries it can find again in the journal, at about
/// 100 bytes each; the states are bounded, however long the solve is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MemoryUsage {
    pub snapshots: usize,
    pub pose_states: usize,
    pub scheduled_entries: usize,
    pub note_entries: usize,
    pub turn_chunk_cap: usize,
    pub buffered_positions: usize,
    pub offset_entries: usize,
}

struct NullStore;

impl Store for NullStore {
    fn transact(&mut self, _: &Transaction) -> Fate {
        Fate::Durable
    }

    fn durable(&self, _: &str) -> Option<bool> {
        Some(true)
    }
}

type Stop<'a> = &'a mut dyn FnMut() -> bool;

fn stopped() -> Error {
    Error::new(code::BY_USER, "replay stopped")
}

fn go_on(stop: Stop) -> Result<(), Error> {
    match stop() {
        true => Err(stopped()),
        false => Ok(()),
    }
}

fn recovery(detail: impl Into<String>) -> Error {
    Error::new(code::READ_ONLY_RECOVERY, detail)
}

fn format_err(detail: impl Into<String>) -> Error {
    Error::new(code::PERSISTENCE_FORMAT, detail)
}

/// The code with which the layer answers a fault of the jumbling engine.
fn engine(error: impl std::fmt::Display) -> Error {
    Error::new(code::STATE_HASH_MISMATCH, format!("the jumbling engine: {error}"))
}

fn is_hex64(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

fn nat(v: &Value) -> Option<u64> {
    v.as_i64().and_then(|n| u64::try_from(n).ok())
}

fn film_time_of(i: usize) -> FilmTime {
    FilmTime { millis: (i as u64 * 1_000) / MAX_POSITIONS_PER_SECOND }
}

// ---------- The journal ----------

struct Frame {
    offset: u64,
    sum: Sum,
    value: Value,
}

/// Reads the frame at `offset`, which must end before `limit`; also returns its size.
fn read_frame(r: &mut impl Read, offset: u64, limit: u64, first: bool, stop: Stop) -> Result<(Frame, u64), Error> {
    let err = |m: &str| if first { format_err(m) } else { recovery(m) };
    let rem = limit.saturating_sub(offset);
    if rem < FRAMING {
        return Err(err("torn journal frame"));
    }
    let mut head = [0u8; HEAD];
    r.read_exact(&mut head).map_err(|_| err("truncated header"))?;
    let len = u32::from_le_bytes(head[..4].try_into().expect("four bytes"));
    let inverse = u32::from_le_bytes(head[4..].try_into().expect("four bytes"));
    let size = u64::from(len) + FRAMING;
    if inverse != !len || len as usize > MAX_PAYLOAD || size > rem {
        return Err(err("damaged frame header"));
    }
    let (mut payload, mut tail) = (vec![0u8; len as usize], [0u8; TAIL]);
    r.read_exact(&mut payload).and_then(|()| r.read_exact(&mut tail)).map_err(|_| err("truncated frame"))?;
    let sum = sha256(&payload);
    if sum != tail {
        return Err(err("damaged checksum"));
    }
    // A frame holds up to 16 MiB, so the steps of reading one have their own questions.
    go_on(stop)?;
    let value = json::parse(&payload).map_err(|_| err("invalid JSON"))?;
    go_on(stop)?;
    if value.canonical().as_bytes() != payload.as_slice() {
        return Err(err("noncanonical record"));
    }
    go_on(stop)?;
    Ok((Frame { offset, sum, value }, size))
}

fn open_journal(folder: &Path) -> Result<(File, u64), Error> {
    let file = File::open(folder.join("journal")).map_err(|e| match e.kind() {
        std::io::ErrorKind::NotFound => Error::new(code::UNKNOWN_SESSION, "journal not found"),
        _ => format_err(format!("cannot open journal: {e}")),
    })?;
    let len = file.metadata().map_err(|e| format_err(format!("cannot stat journal: {e}")))?.len();
    Ok((file, len))
}

/// Whether the bytes from `at` to `end` are what an interrupted append leaves: the session store's own rule
/// (`torn` in `c600-session`'s journal), so that the film ends where the program would open the solve.
fn torn(file: &mut File, at: u64, end: u64, stop: Stop) -> Result<bool, Error> {
    let unread = |_| recovery("cannot read the journal's tail");
    file.seek(SeekFrom::Start(at)).map_err(unread)?;
    let mut rest = Vec::new();
    file.take((end - at).min(FRAMING + MAX_PAYLOAD as u64)).read_to_end(&mut rest).map_err(unread)?;
    // Past the largest frame there may be only zero bytes.
    let (mut left, mut block) = (end - at - rest.len() as u64, vec![0u8; 1 << 16]);
    while left > 0 {
        go_on(stop)?;
        let part = left.min(block.len() as u64) as usize;
        file.read_exact(&mut block[..part]).map_err(unread)?;
        if block[..part].iter().any(|&b| b != 0) {
            return Ok(false);
        }
        left -= part as u64;
    }
    let written = rest.iter().rposition(|&b| b != 0).map_or(0, |last| last + 1);
    if written < 4 {
        return Ok(true);
    }
    let len = u32::from_le_bytes(rest[..4].try_into().expect("four bytes"));
    let shown = written.min(HEAD);
    if len as usize > MAX_PAYLOAD || rest[4..shown] != (!len).to_le_bytes()[..shown - 4] {
        return Ok(false);
    }
    let body = HEAD + len as usize;
    Ok(written <= body || (written - body < TAIL && rest[body..written] == sha256(&rest[HEAD..body])[..written - body]))
}

/// A journal up to a prefix's end: read in order, and again where an earlier entry stands.
struct Journal {
    folder: PathBuf,
    file: BufReader<File>,
    /// A second handle, so that reading again does not move the first.
    back: BufReader<File>,
    at: u64,
    end: u64,
    frames: u64,
    /// The running digest of the frames read in order.
    chain: Sha256,
}

impl Journal {
    fn open(folder: &Path) -> Result<(Journal, u64), Error> {
        let (file, len) = open_journal(folder)?;
        let (file, back) = (BufReader::new(file), BufReader::new(open_journal(folder)?.0));
        let folder = folder.to_path_buf();
        Ok((Journal { folder, file, back, at: 0, end: len, frames: 0, chain: Sha256::new() }, len))
    }

    fn next(&mut self, stop: Stop) -> Result<Option<Frame>, Error> {
        if self.at >= self.end {
            return Ok(None);
        }
        let (frame, size) = read_frame(&mut self.file, self.at, self.end, self.frames == 0, stop)?;
        self.chain.update(&frame.sum);
        self.at += size;
        self.frames += 1;
        Ok(Some(frame))
    }

    /// The frame at `offset`, which was read before, and where the next one begins.
    fn again(&mut self, offset: u64, stop: Stop) -> Result<(Frame, u64), Error> {
        self.back.seek(SeekFrom::Start(offset)).map_err(|_| recovery("cannot seek journal"))?;
        let (frame, size) = read_frame(&mut self.back, offset, self.at, false, stop)?;
        Ok((frame, offset + size))
    }

    fn standing(&self) -> Sum {
        self.chain.clone().finish()
    }
}

fn parse_genesis_frame(folder: &Path, value: &Value) -> Result<Genesis, Error> {
    let unknown = |detail: &str| Error::new(code::UNKNOWN_SESSION, detail);
    let fields = value.as_object().ok_or_else(|| unknown("no session start"))?;
    let text = |key: &str| value.get(key).and_then(Value::as_str);
    if text("record") != Some("command_session") {
        return Err(unknown("not a command session"));
    }
    if text("format") != Some(FORMAT) {
        return Err(format_err("unsupported format"));
    }
    let profile = match (fields.len(), value.get("profile")) {
        (7, None) => Profile::Solving,
        (8, Some(v)) => v.as_str().and_then(Profile::from_name).ok_or_else(|| format_err("invalid profile"))?,
        _ => return Err(format_err("invalid session record shape")),
    };
    let session = text("session").ok_or_else(|| format_err("missing session"))?.to_owned();
    let identity = value.get("identity").and_then(identity_from_json).ok_or_else(|| format_err("invalid identity"))?;
    let epoch = value.get("epoch").and_then(nat).ok_or_else(|| format_err("invalid epoch"))?;
    let start = text("start").filter(|s| is_hex64(s)).ok_or_else(|| format_err("invalid start"))?;
    let orbit = |v: &Value| nat(v).and_then(|n| usize::try_from(n).ok());
    let orbits = value.get("orbits").and_then(Value::as_array).and_then(|a| a.iter().map(orbit).collect());
    let orbits: Vec<usize> = orbits.ok_or_else(|| format_err("invalid orbits"))?;
    let mut bytes = Vec::new();
    File::open(folder.join("objects").join(start))
        .map_err(|_| format_err("start object missing"))?
        .take((4 * SLOTS + 1) as u64)
        .read_to_end(&mut bytes)
        .map_err(|_| format_err("cannot read start object"))?;
    if bytes.len() != 4 * SLOTS || sha256_hex(&bytes) != start {
        return Err(format_err("start object damaged"));
    }
    let labels = bytes.chunks_exact(4).map(|c| i32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect();
    Ok(Genesis { session, identity, epoch, labels, digest: start.to_owned(), orbits, profile })
}

fn resolve_object_ref(folder: &Path, value: &mut Value) -> Result<(), Error> {
    let name = value.as_object().filter(|m| m.len() == 1).and_then(|m| m.get("object")).and_then(Value::as_str);
    let Some(name) = name.map(str::to_owned) else { return Ok(()) };
    if !is_hex64(&name) {
        return Err(recovery("invalid object name"));
    }
    let mut bytes = Vec::new();
    File::open(folder.join("objects").join(&name))
        .map_err(|_| recovery("referenced object missing"))?
        .take((MAX_OBJECT + 1) as u64)
        .read_to_end(&mut bytes)
        .map_err(|_| recovery("cannot read object"))?;
    if bytes.len() > MAX_OBJECT || sha256_hex(&bytes) != name {
        return Err(recovery("referenced object damaged"));
    }
    let parsed = json::parse(&bytes).map_err(|_| recovery("object invalid JSON"))?;
    if parsed.canonical().as_bytes() != bytes.as_slice() {
        return Err(recovery("object noncanonical"));
    }
    *value = parsed;
    Ok(())
}

/// The transaction of an action's frame, with the objects it names.
fn transaction(folder: &Path, frame: Value) -> Result<Transaction, Error> {
    let Value::Object(mut fields) = frame else { return Err(recovery("invalid action shape")) };
    let shape = fields.len() == 2 || fields.len() == 3 && fields.get("elapsed").and_then(nat).is_some();
    let mut value = fields.remove("transaction").filter(|_| shape).ok_or_else(|| recovery("invalid action shape"))?;
    if let Value::Object(fields) = &mut value {
        for key in ["record", "records"] {
            let writes: Vec<&mut Value> = match fields.get_mut(key) {
                Some(Value::Array(writes)) => writes.iter_mut().collect(),
                Some(write) => vec![write],
                None => Vec::new(),
            };
            for write in writes {
                if let Value::Object(write) = write {
                    write.get_mut("value").map_or(Ok(()), |value| resolve_object_ref(folder, value))?;
                }
            }
        }
    }
    Transaction::from_json(&value).ok_or_else(|| recovery("unreadable transaction"))
}

/// What an action's frame says of itself, before its transaction is read.
struct Glance {
    kind: TransactionKind,
    order: u64,
    target: Option<u64>,
}

/// `None` for a frame that holds no action.
fn glance(frame: &Value) -> Result<Option<Glance>, Error> {
    if frame.get("record").and_then(Value::as_str) != Some("command_action") {
        return Ok(None);
    }
    let read = |transaction: &Value| {
        let kind = kind_of(transaction)?;
        let order = transaction.get("order").and_then(nat)?;
        Some(Glance { kind, order, target: transaction.get("target").and_then(nat) })
    };
    let stored = frame.get("transaction");
    let why = || recovery(stored.and_then(unread).unwrap_or_else(|| "unreadable transaction".into()));
    stored.and_then(read).ok_or_else(why).map(Some)
}

fn validate_workspace_frame(folder: &Path, frame: &Value) -> Result<(), Error> {
    let fields = frame.as_object().filter(|m| m.len() == 4).ok_or_else(|| recovery("invalid workspace shape"))?;
    let text = |key: &str| fields.get(key).and_then(Value::as_str);
    let (Some(id), Some(kind), Some(value)) = (text("id"), text("kind"), fields.get("value")) else {
        return Err(recovery("a workspace record without its id, kind or value"));
    };
    let mut value = value.clone();
    resolve_object_ref(folder, &mut value)?;
    let reads = match kind {
        RECORDING_FORMAT => Recording::from_json(&value).is_some_and(|r| r.name == id && r.to_json() == value),
        PLAYBACK_FORMAT => PlaybackState::from_json(&value).is_some_and(|s| s.to_json() == value),
        _ => false,
    };
    reads.then_some(()).ok_or_else(|| recovery("unreadable workspace record"))
}

impl Prefix {
    /// Captures the immutable prefix currently standing in `folder` without writing or locking: its whole frames. A
    /// torn last frame, as a running program or a crash leaves it, is left out and counted in `torn_tail`.
    pub fn capture(folder: &Path, stop: &mut dyn FnMut() -> bool) -> Result<Prefix, Error> {
        let (mut journal, len) = Journal::open(folder)?;
        let notes_bytes = fs::metadata(folder.join("notes")).map(|m| m.len()).unwrap_or(0);
        let (mut session, mut actions, mut torn_tail) = (None, 0, 0);
        loop {
            go_on(stop)?;
            let frame = match journal.next(stop) {
                Ok(Some(frame)) => frame,
                Ok(None) => break,
                Err(error) if error.code == code::BY_USER => return Err(error),
                Err(error) => {
                    if !torn(journal.back.get_mut(), journal.at, len, stop)? {
                        return Err(error);
                    }
                    torn_tail = len - journal.at;
                    break;
                }
            };
            if session.is_none() {
                session = Some(parse_genesis_frame(folder, &frame.value)?.session);
                continue;
            }
            let fields = frame.value.as_object().map_or(0, BTreeMap::len);
            match frame.value.get("record").and_then(Value::as_str) {
                Some("command_epoch") if fields == 2 && frame.value.get("epoch").and_then(nat).is_some() => {}
                Some("command_action") => actions += 1,
                Some("command_workspace") if fields == 4 => {}
                _ => return Err(recovery("unexpected or invalid journal record")),
            }
        }
        let session = session.ok_or_else(|| Error::new(code::UNKNOWN_SESSION, "no session start"))?;
        let (bytes, frames, digest) = (journal.at, journal.frames, hex(&journal.standing()));
        Ok(Prefix { session, bytes, frames, actions, digest, notes_bytes, torn_tail })
    }
}

// ---------- The walk ----------

/// The state that `recipe` reaches from `base`, with the digest of its letters, under `locks`: those that are in force, as
/// the program judges the move, or none when a film only plays what its plan judged already.
fn turned(
    kernel: &Kernel,
    base: &Snapshot,
    recipe: &Recipe,
    locks: &Locks,
    stop: Stop,
) -> Result<(Snapshot, String), Error> {
    // The kernel asks before every letter of a word and before every star, whose letters it does not ask for.
    let stars = recipe.steps().iter().any(|step| matches!(step, Step::Star(_)));
    let mut asked = 0;
    let mut on = || {
        asked += 1;
        !((stars || asked % STOP_TURN_LIMIT == 0) && stop())
    };
    let end = kernel.derive_while(ProtectionMode::Net, base, recipe, &ProtectedSet::none(), &mut on);
    let end = end.map_err(kernel_error)?.ok_or_else(stopped)?;
    // Strict asks the locks about every turn after all of them are made.
    let mut judged = 0;
    let mut on = || {
        judged += 1;
        !(judged % STOP_TURN_LIMIT == 0 && stop())
    };
    let end = locks.turned_while(kernel, base, recipe, end, &mut on)?.ok_or_else(stopped)?.free()?;
    Ok((end.state, end.word))
}

/// The poses that `twists` reach from `start`, whose flat claim stays flat, as the layer derives them under `locks`; in
/// parts, so that a stop is heard, with the verdict of the whole.
fn twisted(ctx: &Context, start: Derived, twists: &[Twist], locks: &Locks, stop: Stop) -> Result<Derived, Error> {
    let identity = start.identity().clone();
    // What a place holds is what stands on it before the first turn.
    let held = locks.held(ctx, start.state());
    // Strict judges every letter, so its parts judge themselves; Net judges the end of the whole word.
    let net = locks.policy() == ProtectionMode::Net;
    let guard = if net { &[][..] } else { &held[..] };
    let before = (net && !held.is_empty()).then(|| start.clone());
    let (mut at, mut rest) = (start, twists);
    while !rest.is_empty() {
        go_on(stop)?;
        let lattice =
            at.state().off_lattice_count() == 0 && rest.iter().take(STOP_TURN_LIMIT).all(|twist| twist.kidx.is_some());
        let size = if lattice { STOP_TURN_LIMIT } else { SLOW_TURNS };
        let (part, left) = rest.split_at(rest.len().min(size));
        let end = levels::derive_flat(ctx, Base::Derived(&at), &identity, part, locks.policy(), guard);
        at = match end.map_err(engine)? {
            Err(refusal) => return Err(refusal.into()),
            Ok(JDerivation::Refused(refused)) => return Err(locks.refused(ctx, at.state(), part, refused)),
            Ok(JDerivation::Derived(end)) => end,
        };
        rest = left;
    }
    if let Some(before) = before {
        let motion =
            locks::Motion::Turns { context: ctx, base: before.state(), word: twists, end: End::At(at.state()) };
        locks.judge(motion)?.unless_free(locks::pieces_held)?;
    }
    Ok(at)
}

/// Where the journal keeps an action that moved the puzzle, and what a later undo or redo needs of it.
#[derive(Clone, Copy)]
struct Place {
    order: u64,
    offset: u64,
    sum: Sum,
    /// The head the action moved from.
    parent: u64,
    /// The commit whose letters the head is inside after it, and how many of them stay applied (a partial undo).
    inside: (u64, u64),
    kind: TransactionKind,
    /// The head after it: its own order, or for a move to another step where that one is.
    at: u64,
    /// Whether it left the puzzle solved, where a reset's way back ends.
    solved: bool,
}

/// The poses before an exit and the labels its episode was entered from: what its undo shows, and where a later
/// `jumble.on` starts.
struct ExitPoint {
    exit: u64,
    poses: Derived,
    retained: Snapshot,
}

/// What a stretch with Jumble on began with.
#[derive(Clone, Copy)]
enum Root {
    /// `jumble.on`, or its redo, at this head.
    Entry(u64),
    /// The undo of this exit.
    Exit(u64),
    /// A move of the head to this action, at which Jumble is on.
    Move(u64),
}

/// The frames that led to an exit's poses, so that they can be played again: from the first after its root to the
/// exit's own.
#[derive(Clone)]
struct Episode {
    root: Root,
    from: u64,
    to: u64,
    /// The journal's running digest before `from` and after `to`.
    chain: Sha256,
    end: Sum,
}

/// What an action does to the puzzle.
enum Motion {
    /// A commit, or its undo or redo: the letters, already turned round for an undo.
    Turns(Recipe),
    /// The same for a turn or a word with Jumble on.
    Twists(Vec<Twist>),
    /// `jumble.on` or its redo.
    Enter,
    /// The undo of `jumble.on`.
    Leave,
    /// `jumble.off` or its redo.
    Exit,
    /// The undo of this exit.
    Reopen(u64),
    /// A move of the head to this action, or its undo or redo, which makes no turn.
    Move(u64),
}

impl Motion {
    fn turns(&self) -> u64 {
        match self {
            Motion::Turns(recipe) => recipe.primitive_count() as u64,
            Motion::Twists(twists) => twists.len() as u64,
            _ => 0,
        }
    }
}

/// The entry of the mark at which a return stands, and `None` for any other action.
type Mark<'a> = &'a dyn Fn(u64) -> Option<u64>;

/// Reads the letters and the twists of a witness as they are played.
type Seen<'a> = &'a mut dyn FnMut(&[i32], &[Twist]);

/// The puzzle as the journal moves it, entry by entry: the only place where a film's states come from. It keeps the
/// state at the head, the poses of the last [`KEPT_EXITS`] exits it used, and a line for each action that moved.
struct Walk {
    kernel: Arc<Kernel>,
    twists: Option<Twists>,
    journal: Journal,
    /// The order of the last action.
    order: u64,
    head: u64,
    /// The retained state. With Jumble on, the one that the stretch was entered from.
    full: Snapshot,
    /// The poses while Jumble is on, and what they began with.
    poses: Option<Derived>,
    open: Option<Episode>,
    /// The actions that moved, in order.
    places: Vec<Place>,
    exits: BTreeMap<u64, Episode>,
    kept: VecDeque<ExitPoint>,
    start_solved: bool,
    solved_poses: Option<String>,
}

fn invalid_place(order: u64) -> Error {
    recovery(format!("e{order}: the journal holds no such move"))
}

impl Walk {
    /// Stands at the solve's start, after the session's own frame; also returns that frame and its protected set.
    fn start(
        folder: &Path,
        prefix: &Prefix,
        kernel: Arc<Kernel>,
        menu: Option<JumbleMenu>,
        stop: Stop,
    ) -> Result<(Walk, Genesis, ProtectedSet), Error> {
        let (mut journal, len) = Journal::open(folder)?;
        if len < prefix.bytes {
            return Err(recovery("journal shrank below prefix"));
        }
        journal.end = prefix.bytes;
        let first = journal.next(stop)?.ok_or_else(|| Error::new(code::UNKNOWN_SESSION, "empty journal"))?;
        let genesis = parse_genesis_frame(folder, &first.value)?;
        if genesis.session != prefix.session {
            return Err(recovery("session differs from prefix"));
        }
        kernel.check_identity(&genesis.identity)?;
        let full = kernel.state_from_labels(genesis.labels.clone()).filter(|s| s.digest() == genesis.digest);
        let full = full.ok_or_else(|| format_err("start state digest mismatch"))?;
        let protected = kernel.protected_set(&genesis.orbits.iter().map(|&o| o as i64).collect::<Vec<_>>())?;
        if protected.orbits() != genesis.orbits.as_slice() {
            return Err(format_err("start orbits not in order"));
        }
        let twists = menu.map(|jm| Twists { context: jm.context, menu: jm.menu });
        if twists.as_ref().is_some_and(|t| t.context.model.model_id != kernel.identity().model_id) {
            return Err(Error::new(c600_kernel::codes::IDENTITY_MISMATCH, "menu model mismatch"));
        }
        let start_solved = full.digest() == kernel.solved().digest();
        let walk = Walk {
            kernel,
            twists,
            journal,
            order: 0,
            head: 0,
            full,
            poses: None,
            open: None,
            places: Vec::new(),
            exits: BTreeMap::new(),
            kept: VecDeque::new(),
            start_solved,
            solved_poses: None,
        };
        Ok((walk, genesis, protected))
    }

    fn menu(&self) -> Result<Twists, Error> {
        self.twists.clone().ok_or_else(|| recovery("Jumble needs the solve's pinned twist menu"))
    }

    /// The digest of the state at the head: the labels', or the poses' with Jumble on.
    fn digest(&self) -> String {
        match (&self.poses, &self.twists) {
            (Some(poses), Some(twists)) => poses.digest(&twists.context),
            _ => self.full.digest().to_owned(),
        }
    }

    /// Whether the head is solved, by labels or by poses.
    fn solved(&mut self) -> Result<bool, Error> {
        if self.poses.is_none() {
            return Ok(self.full.digest() == self.kernel.solved().digest());
        }
        if self.solved_poses.is_none() {
            self.solved_poses = Some(jumble::replay_poses(&self.menu()?, &[])?.1);
        }
        Ok(self.solved_poses.as_ref() == Some(&self.digest()))
    }

    fn place(&self, order: u64) -> Option<&Place> {
        self.places.binary_search_by_key(&order, |place| place.order).ok().map(|at| &self.places[at])
    }

    fn placed(&self, order: u64) -> Result<Place, Error> {
        self.place(order).copied().ok_or_else(|| invalid_place(order))
    }

    /// Takes note of the next action; the orders of a journal's actions run on by one.
    fn count(&mut self, order: u64) -> Result<(), Error> {
        if order != self.order + 1 {
            return Err(recovery(format!("e{order}: the action order is broken")));
        }
        self.order = order;
        Ok(())
    }

    /// Whether the action moves the puzzle: by its kind, or as the undo or redo of one that did.
    fn moves(&self, seen: &Glance) -> bool {
        match seen.kind {
            TransactionKind::Undo | TransactionKind::Redo => seen.target.is_some_and(|t| self.place(t).is_some()),
            TransactionKind::Commit
            | TransactionKind::JumbleMove
            | TransactionKind::JumbleWord
            | TransactionKind::Crossing
            | TransactionKind::Exit
            | TransactionKind::Branch => true,
            TransactionKind::Protection
            | TransactionKind::Workspace
            | TransactionKind::Record
            | TransactionKind::Policy => false,
        }
    }

    /// The transaction of an earlier action that moved, read again: the bytes that were read in order.
    fn again(&mut self, place: &Place, stop: Stop) -> Result<Transaction, Error> {
        let (frame, _) = self.journal.again(place.offset, stop)?;
        if frame.sum != place.sum {
            return Err(recovery(format!("e{}: the journal changed under the film", place.order)));
        }
        transaction(&self.journal.folder, frame.value)
    }

    fn recipe(&mut self, order: u64, stop: Stop) -> Result<Recipe, Error> {
        let place = self.placed(order)?;
        let recipe = self.again(&place, stop)?.recipe;
        go_on(stop)?;
        Ok(self.kernel.recipe(&recipe)?)
    }

    /// The exact twists that a turn or a word with Jumble on recorded.
    fn recorded(&self, tx: &Transaction, stop: Stop) -> Result<Vec<Twist>, Error> {
        let twists = self.menu()?;
        let mut word = Vec::new();
        for record in tx.rotation.iter().chain(&tx.rotations) {
            go_on(stop)?;
            let twist = rotation::replay(&twists.context, record);
            word.push(twist.map_err(|error| recovery(format!("{}: a rotation record: {error}", tx.event)))?);
        }
        Ok(word)
    }

    /// What `tx` does to the puzzle, or `None` when it moves nothing.
    fn motion(&mut self, tx: &Transaction, stop: Stop) -> Result<Option<Motion>, Error> {
        let steps = matches!(tx.kind, TransactionKind::Undo | TransactionKind::Redo);
        if !self.moves(&Glance { kind: tx.kind, order: tx.order, target: tx.target }) {
            return Ok(None);
        }
        let back = tx.kind == TransactionKind::Undo;
        let source = if steps { Some(self.placed(tx.target.unwrap_or(0))?) } else { None };
        let kind = source.map_or(tx.kind, |place| place.kind);
        Ok(Some(match (kind, source) {
            (TransactionKind::Branch, None) => {
                let head = tx.revision.head.strip_prefix('e').and_then(|head| head.parse().ok());
                Motion::Move(head.ok_or_else(|| recovery(format!("{}: no head", tx.event)))?)
            }
            (TransactionKind::Branch, Some(place)) => Motion::Move(if back { place.parent } else { place.at }),
            (TransactionKind::Commit, None) => Motion::Turns(self.kernel.recipe(&tx.recipe)?),
            (TransactionKind::Commit, Some(place)) => {
                let recipe = self.recipe(place.order, stop)?;
                go_on(stop)?;
                Motion::Turns(match back {
                    true => self.kernel.recipe(&Value::Array(steps_json(&recipe, true)))?,
                    false => recipe,
                })
            }
            (TransactionKind::JumbleMove | TransactionKind::JumbleWord, None) => {
                Motion::Twists(self.recorded(tx, stop)?)
            }
            (TransactionKind::JumbleMove | TransactionKind::JumbleWord, Some(place)) => {
                Motion::Twists(self.stepped(&place, back, stop)?)
            }
            (TransactionKind::Crossing, _) if back => Motion::Leave,
            (TransactionKind::Crossing, _) => Motion::Enter,
            (_, Some(place)) if back => Motion::Reopen(place.order),
            _ => Motion::Exit,
        }))
    }

    /// The twists of an earlier turn or word with Jumble on, or their exact inverses, the last first.
    fn stepped(&mut self, place: &Place, back: bool, stop: Stop) -> Result<Vec<Twist>, Error> {
        let source = self.again(place, stop)?;
        let word = self.recorded(&source, stop)?;
        if !back {
            return Ok(word);
        }
        let ctx = self.menu()?.context;
        word.iter().rev().map(|twist| Twist::new(&ctx, twist.grip, transpose(&twist.matrix)).map_err(engine)).collect()
    }

    /// The commits from `head`, with Jumble off, back to the last exit or to the start; the last first.
    fn suffix(&self, head: u64) -> Result<(Option<u64>, Vec<u64>), Error> {
        let (mut node, mut commits) = (head, Vec::new());
        while node != 0 {
            let place = self.placed(node)?;
            match place.kind {
                TransactionKind::Commit => commits.push(node),
                TransactionKind::Exit => return Ok((Some(node), commits)),
                _ => return Err(Error::new(code::JUMBLE_ON_LABELS_ONLY, "the way back crosses no retained word")),
            }
            node = place.parent;
        }
        Ok((None, commits))
    }

    /// Whether Jumble is on at the action `node`.
    fn on_poses(&self, node: u64) -> Result<bool, Error> {
        let kinds = [TransactionKind::JumbleMove, TransactionKind::JumbleWord, TransactionKind::Crossing];
        Ok(node != 0 && kinds.contains(&self.placed(node)?.kind))
    }

    /// The entry into Jumble before the action `node`, at which it is on, and the turns between them, the last first.
    fn entry_before(&self, mut node: u64) -> Result<(u64, Vec<Place>), Error> {
        let mut turns = Vec::new();
        loop {
            let place = self.placed(node)?;
            match place.kind {
                TransactionKind::Crossing => return Ok((node, turns)),
                TransactionKind::JumbleMove | TransactionKind::JumbleWord => turns.push(place),
                _ => return Err(invalid_place(node)),
            }
            node = place.parent;
        }
    }

    /// The actions between two of them, each with whether the way goes back over it, in the order in which it goes. `mark`
    /// says of a return to a mark from where the way leads on; without one the way goes over the return's own turns.
    fn way(&self, mut from: u64, mut to: u64, mark: Mark) -> Result<Vec<(Place, bool)>, Error> {
        let (mut back, mut forward) = (Vec::new(), Vec::new());
        while from != to {
            let (end, passed) = if from > to { (&mut from, &mut back) } else { (&mut to, &mut forward) };
            let place = self.placed(*end)?;
            *end = match mark(*end) {
                Some(marked) => marked,
                None => {
                    passed.push((place, false));
                    place.parent
                }
            };
        }
        back.iter_mut().for_each(|(_, back)| *back = true);
        forward.reverse();
        back.append(&mut forward);
        Ok(back)
    }

    /// The retained state at the action `node`, at which Jumble is off: from the last exit before it, or from solved, where
    /// a session began in which Jumble was ever on.
    fn labels_at(&mut self, node: u64, stop: Stop) -> Result<Snapshot, Error> {
        let (exit, commits) = self.suffix(node)?;
        let mut at = match exit {
            Some(exit) => {
                let poses = self.exit_point(exit, stop)?.poses.clone();
                self.labels(&poses)?
            }
            None if self.start_solved => self.kernel.solved().clone(),
            None => return Err(recovery("the way leads over no start that is solved")),
        };
        for order in commits.into_iter().rev() {
            let recipe = self.recipe(order, stop)?;
            at = turned(&self.kernel, &at, &recipe, &Locks::none(), stop)?.0;
        }
        Ok(at)
    }

    /// The poses at the action `node`, at which Jumble is on, and the retained state that its entry left: made from the
    /// entry on, as the program makes them for a move of the head.
    fn poses_at(&mut self, node: u64, stop: Stop) -> Result<(Derived, Snapshot), Error> {
        let (entry, turns) = self.entry_before(node)?;
        let mut poses = self.witness(self.placed(entry)?.parent, &mut |_, _| {}, stop)?;
        let retained = self.labels(&poses)?;
        for place in turns.iter().rev() {
            let word = self.stepped(place, false, stop)?;
            poses = twisted(&self.menu()?.context, poses, &word, &Locks::none(), stop)?;
        }
        Ok((poses, retained))
    }

    /// Stands at the action `node`.
    fn move_to(&mut self, node: u64, stop: Stop) -> Result<(), Error> {
        if self.on_poses(node)? {
            let (poses, retained) = self.poses_at(node, stop)?;
            (self.poses, self.full) = (Some(poses), retained);
            return Ok(());
        }
        let way = self.way(self.head, node, &|_| None)?;
        self.full = match way.iter().all(|(place, _)| place.kind == TransactionKind::Commit) {
            true => {
                let mut at = self.full.clone();
                for (place, back) in way {
                    let recipe = self.recipe(place.order, stop)?;
                    let recipe =
                        if back { self.kernel.recipe(&Value::Array(steps_json(&recipe, true)))? } else { recipe };
                    at = turned(&self.kernel, &at, &recipe, &Locks::none(), stop)?.0;
                }
                at
            }
            false => self.labels_at(node, stop)?,
        };
        self.poses = None;
        Ok(())
    }

    /// Refuses the way from the head to the action `node` when a part of it would move what a closed lock holds, as the
    /// program does: each part between two crossings is one word in its own puzzle.
    fn judge_way(&mut self, node: u64, mark: Mark, locks: &Locks, stop: Stop) -> Result<(), Error> {
        let crosses = |place: &Place| matches!(place.kind, TransactionKind::Crossing | TransactionKind::Exit);
        let mut at = match &self.poses {
            Some(poses) => PositionState::Poses(Box::new(poses.clone())),
            None => PositionState::Labels(self.full.clone()),
        };
        let way = self.way(self.head, node, mark)?;
        for part in way.chunk_by(|(one, _), (other, _)| !crosses(one) && !crosses(other)) {
            let (first, back) = part[0];
            at = match (first.kind, back) {
                (TransactionKind::Crossing, true) => PositionState::Labels(self.labels_at(first.parent, stop)?),
                (TransactionKind::Crossing, false) => {
                    PositionState::Poses(Box::new(self.witness(first.parent, &mut |_, _| {}, stop)?))
                }
                (TransactionKind::Exit, back) => {
                    let poses = self.exit_point(first.order, stop)?.poses.clone();
                    match back {
                        true => PositionState::Poses(Box::new(poses)),
                        false => PositionState::Labels(self.labels(&poses)?),
                    }
                }
                _ => {
                    self.judge_part(&at, part, locks, stop)?;
                    continue;
                }
            };
        }
        Ok(())
    }

    /// The same for the turns of one part, which begins at `at`.
    fn judge_part(
        &mut self,
        at: &PositionState,
        part: &[(Place, bool)],
        locks: &Locks,
        stop: Stop,
    ) -> Result<(), Error> {
        let judged = match at {
            PositionState::Labels(base) => {
                let mut letters = Vec::new();
                for (place, back) in part {
                    let recipe = self.recipe(place.order, stop)?;
                    let own = self.kernel.letters(&recipe)?.into_iter().map(i64::from);
                    match back {
                        true => letters.extend(own.rev().map(|letter| -letter)),
                        false => letters.extend(own),
                    }
                }
                let recipe = word_steps(&self.kernel, &letters)?;
                turned(&self.kernel, base, &recipe, locks, stop).map(|_| ())
            }
            PositionState::Poses(base) => {
                let mut word = Vec::new();
                for (place, back) in part {
                    word.extend(self.stepped(place, *back, stop)?);
                }
                twisted(&self.menu()?.context, (**base).clone(), &word, locks, stop).map(|_| ())
            }
        };
        judged.map_err(|error| match error.code {
            // A closed layer says its own, as it does to the program.
            _ if error.touched.is_some() => error,
            code::ORBIT_WOULD_MOVE | c600_jumble::codes::PIECE_WOULD_MOVE => Error::new(code::ORBIT_WOULD_MOVE, HELD),
            _ => error,
        })
    }

    /// The poses that `jumble.on` at `head` enters: the retained letters played from the last exit's own poses, or
    /// from solved. `seen` gets the letters in order.
    fn witness(&mut self, head: u64, seen: Seen, stop: Stop) -> Result<Derived, Error> {
        let labels_only = |detail: &str| Error::new(code::JUMBLE_ON_LABELS_ONLY, detail);
        let twists = self.menu()?;
        let (exit, mut commits) = self.suffix(head)?;
        if exit.is_none() && !self.start_solved {
            return Err(labels_only("the session did not start at solved"));
        }
        let mut at = match exit {
            Some(exit) => Some(self.exit_point(exit, stop)?.poses.clone()),
            None => None,
        };
        let ctx = &*twists.context;
        let identity = ctx.identity(Some(&twists.menu));
        let (mut letters, mut used) = (Vec::new(), 0);
        loop {
            // Short words are put together, since the engine plays a long one much faster than its letters.
            while letters.len() - used < STOP_TURN_LIMIT {
                go_on(stop)?;
                let Some(order) = commits.pop() else { break };
                letters.drain(..used);
                used = 0;
                let recipe = self.recipe(order, stop)?;
                letters.extend(self.kernel.letters(&recipe)?);
            }
            let part = &letters[used..letters.len().min(used + STOP_TURN_LIMIT)];
            if part.is_empty() && at.is_some() {
                break;
            }
            go_on(stop)?;
            let word = part.iter().map(|&letter| levels::primitive(ctx, i64::from(letter)));
            let word = word.collect::<Result<Vec<_>, _>>().map_err(engine)?;
            seen(part, &word);
            let made = match &at {
                Some(poses) => {
                    levels::derive_flat(ctx, Base::Derived(poses), &identity, &word, ProtectionMode::Net, &[])
                }
                None => {
                    let solved = levels::Snapshot::solved(ctx, Some(Arc::clone(&twists.menu)));
                    levels::derive(ctx, Base::Snapshot(&solved), &identity, &word, ProtectionMode::Net, &[])
                }
            };
            at = match made.map_err(engine)? {
                Err(refusal) => return Err(refusal.into()),
                Ok(JDerivation::Refused(_)) => return Err(labels_only("the retained word does not replay")),
                Ok(JDerivation::Derived(end)) => Some(end),
            };
            used += word.len();
        }
        at.ok_or_else(|| labels_only("no witness"))
    }

    /// The retained state at `poses`, whose pieces must all be in place.
    fn labels(&self, poses: &Derived) -> Result<Snapshot, Error> {
        let levels::Partial::Total(labels) = levels::labels(&self.menu()?.context, poses.state()).map_err(engine)?
        else {
            return Err(recovery("the poses have no total labels"));
        };
        self.kernel.state_from_labels(labels.labels).ok_or_else(|| recovery("the poses' labels are no state"))
    }

    /// The poses and labels of `exit` itself, by its order: the ones kept, or else played again from the last kept
    /// exit before it, or from solved. A chain of exits is played in a loop, so no solve is too long for the stack.
    fn exit_point(&mut self, exit: u64, stop: Stop) -> Result<&ExitPoint, Error> {
        let mut missing = Vec::new();
        let mut next = Some(exit);
        while let Some(exit) = next.filter(|&exit| !self.kept.iter().any(|point| point.exit == exit)) {
            missing.push(exit);
            next = match self.exits.get(&exit).ok_or_else(|| invalid_place(exit))?.root {
                Root::Entry(head) => self.suffix(head)?.0,
                Root::Exit(earlier) => Some(earlier),
                Root::Move(node) => self.suffix(self.placed(self.entry_before(node)?.0)?.parent)?.0,
            };
        }
        for exit in missing.into_iter().rev() {
            self.play_again(exit, stop)?;
        }
        self.kept.iter().find(|point| point.exit == exit).ok_or_else(|| invalid_place(exit))
    }

    fn keep(&mut self, point: ExitPoint) {
        self.kept.retain(|kept| kept.exit != point.exit);
        self.kept.push_back(point);
        if self.kept.len() > KEPT_EXITS {
            self.kept.pop_front();
        }
    }

    /// Plays the episode that ended at `exit`, whose root is solved or a kept exit, and keeps its end. Every turn, undo
    /// and redo of the episode is played in its order, so the poses are made as the solve made them, with the same
    /// claim to be reachable.
    fn play_again(&mut self, exit: u64, stop: Stop) -> Result<(), Error> {
        let episode = self.exits.get(&exit).ok_or_else(|| invalid_place(exit))?.clone();
        let (mut poses, retained) = match episode.root {
            Root::Entry(head) => {
                let poses = self.witness(head, &mut |_, _| {}, stop)?;
                let retained = self.labels(&poses)?;
                (poses, retained)
            }
            Root::Exit(earlier) => {
                let point = self.kept.iter().find(|point| point.exit == earlier);
                let point = point.ok_or_else(|| invalid_place(earlier))?;
                (point.poses.clone(), point.retained.clone())
            }
            Root::Move(node) => self.poses_at(node, stop)?,
        };
        let ctx = self.menu()?.context;
        let (mut chain, mut at) = (episode.chain, episode.from);
        while at < episode.to {
            go_on(stop)?;
            let (frame, next) = self.journal.again(at, stop)?;
            chain.update(&frame.sum);
            at = next;
            let Some(seen) = glance(&frame.value)?.filter(|seen| seen.order != exit) else { continue };
            if self.moves(&seen) {
                let tx = transaction(&self.journal.folder, frame.value)?;
                let Some(Motion::Twists(word)) = self.motion(&tx, stop)? else {
                    return Err(recovery(format!("e{}: no turn of the episode", seen.order)));
                };
                poses = twisted(&ctx, poses, &word, &Locks::none(), stop)?;
            }
        }
        let place = self.placed(exit)?;
        if chain.finish() != episode.end || self.again(&place, stop)?.pre != poses.digest(&ctx) {
            return Err(recovery(format!("e{exit}: the journal does not lead to the exit's poses again")));
        }
        self.keep(ExitPoint { exit, poses, retained });
        Ok(())
    }

    /// Moves the puzzle by `motion`, which is what `tx`, the frame just read, does, and stands at its end only when
    /// that is the state `tx` recorded, as it began from the one `tx` recorded. Returns the digest of a commit's
    /// letters.
    fn go(
        &mut self,
        frame: (u64, Sum),
        tx: &Transaction,
        motion: &Motion,
        locks: &Locks,
        seen: Seen,
        stop: Stop,
    ) -> Result<String, Error> {
        let fault = |detail: &str| recovery(format!("{}: {detail}", tx.event));
        if self.digest() != tx.pre {
            return Err(fault("the entry does not begin at the state before it"));
        }
        let before = self.head;
        let mut literal = String::new();
        let begun = |walk: &Walk, root| {
            let (from, chain) = (walk.journal.at, walk.journal.chain.clone());
            Some(Episode { root, from, to: from, chain, end: Sum::default() })
        };
        match motion {
            Motion::Turns(recipe) => {
                if self.poses.is_some() {
                    return Err(fault("a retained turn while Jumble is on"));
                }
                (self.full, literal) = turned(&self.kernel, &self.full, recipe, locks, stop)?;
            }
            Motion::Twists(word) => {
                let poses = self.poses.take().ok_or_else(|| fault("a pose turn while Jumble is off"))?;
                self.poses = Some(twisted(&self.menu()?.context, poses, word, locks, stop)?);
            }
            Motion::Enter => {
                if self.poses.is_some() {
                    return Err(fault("Jumble is on already"));
                }
                let poses = self.witness(before, seen, stop)?;
                if self.labels(&poses)?.digest() != self.full.digest() {
                    let detail = "the witness does not reach the current labels";
                    return Err(Error::new(code::JUMBLE_ON_LABELS_ONLY, detail));
                }
                self.poses = Some(poses);
                self.open = begun(self, Root::Entry(before));
            }
            Motion::Leave => {
                self.poses.take().ok_or_else(|| fault("Jumble is off already"))?;
                self.open = None;
            }
            Motion::Exit => {
                let poses = self.poses.take().ok_or_else(|| fault("Jumble is off already"))?;
                let labels = self.labels(&poses)?;
                let retained = std::mem::replace(&mut self.full, labels);
                let open = self.open.take().ok_or_else(|| fault("an exit without its episode"))?;
                // A redo ends at the labels of the exit it repeats, which keeps its own poses.
                if tx.kind == TransactionKind::Exit {
                    let (to, end) = (self.journal.at, self.journal.standing());
                    self.exits.insert(tx.order, Episode { to, end, ..open });
                    self.keep(ExitPoint { exit: tx.order, poses, retained });
                }
            }
            Motion::Reopen(exit) => {
                if self.poses.is_some() {
                    return Err(fault("Jumble is on already"));
                }
                let point = self.exit_point(*exit, stop)?;
                let (poses, retained) = (point.poses.clone(), point.retained.clone());
                (self.poses, self.full) = (Some(poses), retained);
                self.open = begun(self, Root::Exit(*exit));
            }
            Motion::Move(node) => {
                self.move_to(*node, stop)?;
                self.open = self.poses.as_ref().and_then(|_| begun(self, Root::Move(*node)));
            }
        }
        if self.digest() != tx.post {
            return Err(fault("the entry does not end at the state it recorded"));
        }
        self.head = match (tx.kind, tx.target) {
            (TransactionKind::Undo, Some(target)) => self.placed(target)?.parent,
            (TransactionKind::Redo, Some(target)) => self.placed(target)?.at,
            _ => {
                let turns = motion.turns();
                let inside = match self.place(before) {
                    Some(place) if tx.row == PARTIAL_UNDO_ROW => (place.inside.0, place.inside.1.saturating_sub(turns)),
                    _ => (tx.order, turns),
                };
                let (order, (offset, sum), kind, solved) = (tx.order, frame, tx.kind, self.solved()?);
                let at = if let Motion::Move(node) = motion { *node } else { order };
                self.places.push(Place { order, offset, sum, parent: before, inside, kind, at, solved });
                at
            }
        };
        Ok(literal)
    }
}

// ---------- The plan's checks ----------

/// What the records of `jumble.on` and `jumble.off` name, by their action: the journal of turns from solved to its
/// poses and, for an exit, its record.
struct Told {
    journal: WordDigest,
    record: Value,
}

/// Judges each action as the program's own replay does when it opens the solve, and with the same codes. The command
/// layer judges every action itself, but derives none that moves the puzzle: the walk does that, so that a stop is
/// heard and the layer keeps no state or word of the solve. Such an action reaches the layer as a stand-in that moves
/// nothing (a policy change to the policy in force), so its order, row, caller, gesture, stacks, orbits and blocks are
/// judged by the layer, and what it does to the puzzle is judged here by the rules of the layer's replay.
struct Audit {
    layer: CommandLayer<NullStore>,
    told: BTreeMap<u64, Told>,
}

impl Audit {
    fn new(walk: &Walk, genesis: &Genesis, protected: ProtectedSet) -> Result<Audit, Error> {
        let revision = Revision {
            session: genesis.session.clone(),
            epoch: genesis.epoch,
            identity: walk.kernel.identity().model_id,
            mode: MODE,
            head: "e0".to_owned(),
            state: 0,
            workspace: 0,
            protection: 0,
            digest: genesis.digest.clone(),
        };
        let (kernel, table, secret) = (Arc::clone(&walk.kernel), Table::h08().with_drafts(), Secret::fixed([0; 32]));
        let mut layer = CommandLayer::empty(kernel, table, secret, NullStore, revision, walk.full.clone(), protected);
        layer.profile = genesis.profile;
        layer.twists = walk.twists.clone();
        Ok(Audit { layer, told: BTreeMap::new() })
    }

    /// Judges `tx` and moves `walk` by it. Returns the turns it made, or `None` when it moves nothing.
    fn take(&mut self, walk: &mut Walk, frame: (u64, Sum), tx: &Transaction, stop: Stop) -> Result<Option<u64>, Error> {
        // At a solved head the row writes a record; anywhere else it is the way back.
        let reset = tx.row == RESET_ROW && !walk.solved()?;
        if matches!(tx.row.as_str(), "session.new" | "session.practice") || (tx.row == RESET_ROW && !reset) {
            self.layer.replay(tx)?;
            return walk.count(tx.order).map(|()| None);
        }
        if reset {
            let unadmitted = |detail| Error::new(code::UNADMITTED_JOURNAL_ACTION, format!("{}: {detail}", tx.event));
            self.layer.replay_line(tx).map_err(unadmitted)?;
            self.reset(walk, tx, stop)?;
        }
        let Some(motion) = walk.motion(tx, stop)? else {
            self.layer.replay(tx)?;
            return walk.count(tx.order).map(|()| None);
        };
        self.moved(walk, frame, tx, &motion, reset, stop)?;
        Ok(Some(motion.turns()))
    }

    /// The layer's judgement of all but the move.
    fn stand_in(&mut self, tx: &Transaction, reset: bool) -> Result<(), Error> {
        let steps = matches!(tx.kind, TransactionKind::Undo | TransactionKind::Redo);
        let now = self.layer.revision().clone();
        let stand_in = Transaction {
            kind: if steps { tx.kind } else { TransactionKind::Policy },
            event: tx.event.clone(),
            order: tx.order,
            target: tx.target.filter(|_| steps),
            caller: tx.caller.clone(),
            command: tx.command.clone(),
            row: if reset || tx.row == RESTORE_ROW { POLICY_ROW.to_owned() } else { tx.row.clone() },
            request: tx.request.clone(),
            literal: String::new(),
            pre: now.digest.clone(),
            post: now.digest.clone(),
            revision: Revision {
                epoch: tx.revision.epoch,
                workspace: now.workspace + 1,
                protection: now.protection + 1,
                ..now
            },
            recipe: Value::Null,
            orbits: tx.orbits.clone(),
            confirm: tx.confirm,
            job: tx.job,
            result: tx.result.clone(),
            record: tx.record.clone(),
            policy: Some(self.layer.policy()),
            records: if tx.kind == TransactionKind::Branch { Vec::new() } else { tx.records.clone() },
            rotation: None,
            rotations: Vec::new(),
            crossing: None,
            block: tx.block.clone(),
            blocks: tx.blocks.clone(),
            budget: tx.budget,
            history: None,
        };
        self.layer.replay_unseen(&stand_in)
    }

    fn moved(
        &mut self,
        walk: &mut Walk,
        frame: (u64, Sum),
        tx: &Transaction,
        motion: &Motion,
        reset: bool,
        stop: Stop,
    ) -> Result<(), Error> {
        let broken = |detail: &str| recovery(format!("{}: {detail}", tx.event));
        let unadmitted = |detail: &str| Error::new(code::UNADMITTED_JOURNAL_ACTION, format!("{}: {detail}", tx.event));
        let before = self.layer.revision().clone();
        self.stand_in(tx, reset)?;
        walk.count(tx.order)?;
        if !self.layer.may_return(tx) {
            return Err(unadmitted("a return that was not confirmed, or that ends at no mark"));
        }
        let steps = matches!(tx.kind, TransactionKind::Undo | TransactionKind::Redo);
        if steps && tx.policy.is_some() {
            return Err(broken("a step of a move names a policy"));
        }
        let locks = self.locks(tx, motion);
        if let Motion::Move(node) = motion {
            if !steps && self.layer.branch_node(tx)? != *node {
                return Err(broken("the head is not at the step that the action names"));
            }
            if !locks.is_empty() {
                walk.judge_way(*node, &|node| self.layer.mark_of(node), &locks, stop)?;
            }
        }
        let (jumble, by_shell) = (walk.poses.is_some(), matches!(tx.caller, Caller::Shell));
        match (tx.kind, motion) {
            _ if steps || reset => {}
            (TransactionKind::Commit, Motion::Turns(recipe)) => {
                if jumble {
                    return Err(broken("a retained commit while Jumble is on"));
                }
                if !by_shell {
                    return Err(unadmitted("a commit whose caller is not the shell"));
                }
                if tx.row == PARTIAL_UNDO_ROW && !steps_back_inside(walk, recipe, stop)? {
                    return Err(unadmitted("a partial undo that does not step back inside the head's entry"));
                }
                let inside = walk.place(walk.head).filter(|_| tx.row == PARTIAL_UNDO_ROW).map(|place| place.inside.0);
                if inside.is_some_and(|entry| self.layer.may_undo_part(entry).is_err()) {
                    return Err(unadmitted("a partial undo of a scramble or a reset"));
                }
                if tx.row == ONE_KEY_ROW && !self.layer.kept_word(recipe, tx.block.as_deref()) {
                    return Err(unadmitted("a one-key commit of a word that no record the solver kept holds"));
                }
            }
            (TransactionKind::JumbleMove | TransactionKind::JumbleWord, Motion::Twists(word)) => {
                let one = tx.kind == TransactionKind::JumbleMove;
                let row = if one { &[JUMBLE_TWIST_ROW][..] } else { &[JUMBLE_WORD_ROW, RESTORE_ROW] };
                if !row.contains(&&*tx.row) || !jumble {
                    return Err(broken("a turn with Jumble on under another row, or with Jumble off"));
                }
                if !one && !by_shell {
                    return Err(unadmitted("a word commit whose caller is not the shell"));
                }
                let twists = walk.menu()?;
                for twist in word {
                    go_on(stop)?;
                    if !twists.menu.contains(&twists.context, twist) {
                        return Err(broken("a recorded rotation is not an item of the pinned menu"));
                    }
                    if !one && *twist.matrix == identity4() {
                        return Err(unadmitted("a word commit with the menu's identity item"));
                    }
                }
            }
            (TransactionKind::Crossing, _) if tx.row != JUMBLE_ON_ROW || jumble || walk.twists.is_none() => {
                return Err(broken("a crossing is not an entry from Jumble off under the pinned menu"));
            }
            (TransactionKind::Exit, _) if tx.row != JUMBLE_OFF_ROW || !jumble => {
                return Err(broken("an exit is not `jumble.off` with Jumble on"));
            }
            _ => {}
        }
        if matches!(motion, Motion::Exit) {
            self.exit(walk, tx, stop)?;
        }
        // What the record of a new crossing names: the letters of its witness, and the turns from solved to its poses.
        let root = if matches!(motion, Motion::Enter) { walk.suffix(walk.head)?.0 } else { None };
        let mut journal = root.and_then(|exit| self.told.get(&exit)).map(|told| told.journal.clone());
        let (mut letters, mut word) = (0i64, Sha256::new());
        let mut seen = |part: &[i32], twists: &[Twist]| {
            if tx.kind == TransactionKind::Crossing {
                letters += part.len() as i64;
                part.iter().for_each(|letter| word.update(&letter.to_le_bytes()));
                journal.get_or_insert_with(|| WordDigest::of(&[])).extend(twists);
            }
        };
        let commit = tx.kind == TransactionKind::Commit && !reset && matches!(motion, Motion::Turns(_));
        let literal = walk.go(frame, tx, motion, &locks, &mut seen, stop).map_err(|error| match error.code {
            code::ORBIT_WOULD_MOVE | PIECE_WOULD_MOVE if commit => unadmitted("a commit that moves what is locked"),
            _ => error,
        })?;
        if tx.kind == TransactionKind::Crossing {
            let twists = walk.menu()?;
            let identity = twists.context.identity(Some(&twists.menu));
            let mut record = match root.and_then(|exit| self.told.get(&exit).map(|told| (exit, told))) {
                Some((exit, told)) => jumble::exit_root_record(&identity, &told.record, &format!("e{exit}"), &[]),
                None => jumble::entry_record(&identity, &[]),
            };
            if let Value::Object(fields) = &mut record {
                fields.insert("letters".to_owned(), Value::Int(letters));
                fields.insert("word".to_owned(), Value::String(hex(&word.finish())));
            }
            if tx.crossing.as_ref() != Some(&record) {
                return Err(broken("the crossing's record is not the one its witness makes"));
            }
            let journal = journal.unwrap_or_else(|| WordDigest::of(&[]));
            self.told.insert(tx.order, Told { journal, record: Value::Null });
        }
        let literal = match motion {
            Motion::Twists(word) => levels::word_digest(word),
            _ => literal,
        };
        let revision = Revision {
            epoch: tx.revision.epoch,
            mode: if walk.poses.is_some() { JUMBLE_ON_MODE } else { MODE },
            head: format!("e{}", walk.head),
            state: before.state + 1,
            digest: walk.digest(),
            workspace: before.workspace + u64::from(tx.kind == TransactionKind::Branch && !tx.records.is_empty()),
            ..before
        };
        if tx.literal != literal || tx.revision != revision {
            return Err(broken("the replay does not reach the recorded action"));
        }
        // The layer saw a stand-in, so it is told of a scramble's commit, of a reset and of another solve here.
        let inside = walk.place(walk.head).filter(|_| tx.row == PARTIAL_UNDO_ROW).map(|place| place.inside);
        self.layer.follow_solve(tx, inside);
        // The layer goes on at the head the walk has reached.
        self.layer.current = walk.full.clone();
        self.layer.jumbled =
            walk.poses.as_ref().map(|poses| Jumbled { derived: poses.clone(), digest: revision.digest.clone() });
        self.layer.revision = revision;
        if tx.kind == TransactionKind::Branch {
            self.layer.adopt_records(tx);
        }
        self.layer.follow_move(tx, motion.turns(), inside);
        Ok(())
    }

    /// The locks under which the program's own replay derives the move: none for an undo or redo of a retained commit, since
    /// an older program did not ask them there, and none for an entry and an exit, which turn nothing. A move of the head and
    /// its undo and redo are judged under what is closed when they are made.
    fn locks(&self, tx: &Transaction, motion: &Motion) -> Locks {
        match motion {
            Motion::Turns(_) if tx.target.is_none() => self.layer.locks(),
            Motion::Twists(_) | Motion::Move(_) => self.layer.locks(),
            _ => Locks::none(),
        }
    }

    /// A5's label checkpoint at the head's poses, whose record a new exit must hold and a redo must make again.
    fn exit(&mut self, walk: &mut Walk, tx: &Transaction, stop: Stop) -> Result<(), Error> {
        let mismatch = |detail: &str| Error::new(code::STATE_HASH_MISMATCH, format!("{}: {detail}", tx.event));
        let (mut entry, mut path) = (walk.head, Vec::new());
        while walk.placed(entry)?.kind != TransactionKind::Crossing {
            path.push(entry);
            entry = walk.placed(entry)?.parent;
        }
        let told = self.told.get(&entry).ok_or_else(|| mismatch("the poses do not descend from an entry"))?;
        let mut journal = told.journal.clone();
        for order in path.into_iter().rev() {
            let place = walk.placed(order)?;
            journal.extend(&walk.stepped(&place, false, stop)?);
        }
        let (twists, poses) = (walk.menu()?, walk.poses.as_ref().ok_or_else(|| mismatch("Jumble is off"))?);
        let exit = jumble::exit(&twists, &walk.kernel, poses, &format!("e{entry}"), journal)?;
        match tx.target {
            None if tx.crossing.as_ref() != Some(&exit.record) => {
                return Err(recovery(format!("{}: the exit's record is not its checkpoint's", tx.event)));
            }
            Some(target)
                if self.told.get(&target).is_none_or(|told| !jumble::same_exit(&told.record, &exit.record)) =>
            {
                return Err(mismatch("the checkpoint does not reach the exit's recorded labels and record"));
            }
            Some(_) => {}
            None => {
                self.told.insert(tx.order, Told { journal: exit.journal, record: exit.record });
            }
        }
        go_on(stop)
    }

    /// Whether `tx`, a reset at a head that is not solved, is the way back that the program makes: the inverses of
    /// every turn since the puzzle was last solved, the last first, as one commit or, with Jumble on, one word.
    fn reset(&self, walk: &mut Walk, tx: &Transaction, stop: Stop) -> Result<(), Error> {
        let witness = || {
            let detail = "the lifecycle action does not carry its exact witness";
            Error::new(code::UNADMITTED_JOURNAL_ACTION, format!("{}: {detail}", tx.event))
        };
        if !matches!(tx.caller, Caller::Shell) || self.layer.profile != Profile::Solving {
            return Err(Error::new(code::NOT_GRANTED, "invalid session start or caller"));
        }
        let jumble = walk.poses.is_some();
        if !jumble && !tx.confirm {
            return Err(Error::new(code::CONFIRMATION_REQUIRED, "unconfirmed session change"));
        }
        let kind = if jumble { TransactionKind::JumbleWord } else { TransactionKind::Commit };
        if tx.kind != kind {
            return Err(witness());
        }
        let recipe = if jumble { None } else { Some(walk.kernel.recipe(&tx.recipe)?) };
        let (mut made, mut node, mut items) = (0, walk.head, BTreeMap::new());
        while let Some(place) = walk.place(node).copied().filter(|place| !place.solved) {
            go_on(stop)?;
            let (mut letters, mut twists) = (Vec::new(), Vec::new());
            match place.kind {
                TransactionKind::Commit => {
                    let recipe = walk.recipe(place.order, stop)?;
                    letters = walk.kernel.letters(&recipe)?;
                }
                TransactionKind::JumbleMove | TransactionKind::JumbleWord => {
                    twists = walk.stepped(&place, false, stop)?;
                }
                _ => {}
            }
            node = place.parent;
            if let Some(recipe) = &recipe {
                let ctx = walk.twists.as_ref().map(|twists| &twists.context);
                let mut turned = Vec::new();
                for (n, twist) in twists.iter().enumerate() {
                    if n % 256 == 0 {
                        go_on(stop)?;
                    }
                    let word = twist.kidx.and_then(|k| ctx?.kplus.a4_word(twist.grip, k));
                    let no_word = || Error::new(code::STATE_HASH_MISMATCH, "the exit has no retained reset witness");
                    turned.extend(word.ok_or_else(no_word)?.into_iter().map(|m| m as i32));
                }
                turned.append(&mut letters);
                letters = turned;
                if made + letters.len() > MAX_RESET {
                    let detail = "reset exceeds the single-recipe limit";
                    return Err(Error::new(c600_kernel::codes::PRIMITIVE_CEILING, detail));
                }
                for part in letters.rchunks(STOP_TURN_LIMIT) {
                    go_on(stop)?;
                    if part.iter().rev().any(|&letter| {
                        made += 1;
                        letter_at(recipe, made - 1) != Some(-letter)
                    }) {
                        return Err(witness());
                    }
                }
                continue;
            }
            let Twists { context, menu } = walk.menu()?;
            for &letter in &letters {
                twists.push(levels::primitive(&context, i64::from(letter)).map_err(engine)?);
            }
            for twist in twists.iter().rev() {
                go_on(stop)?;
                let inverse = transpose(&twist.matrix);
                if !items.contains_key(&twist.grip) {
                    items.insert(twist.grip, menu.for_cap(&context, twist.grip).map_err(engine)?);
                }
                let item = items[&twist.grip].iter().position(|item| *item.matrix == inverse);
                let item =
                    item.ok_or_else(|| Error::new(code::STATE_HASH_MISMATCH, "the menu has no exact inverse"))?;
                let pin = MenuPin { set: menu.identity.clone(), order: menu.order.clone() };
                let binding = Binding {
                    request: menu_request(&menu.identity, &menu.order, item as u64),
                    cap: twist.grip as u32,
                    operation: Operation::MenuDirect,
                    menu: Some(pin),
                };
                let turn = rotation::resolve(&context, Some(&menu), &binding)?;
                if tx.rotations.get(made) != Some(&turn.to_json()) {
                    return Err(witness());
                }
                made += 1;
            }
        }
        let whole = recipe.map_or(tx.rotations.len(), |recipe| recipe.primitive_count());
        (made == whole).then_some(()).ok_or_else(witness)
    }
}

/// Letter `at` of a word that the program wrote in steps of [`WORD_CHUNK`] letters; `None` when `recipe` is no such
/// word or ends before it.
fn letter_at(recipe: &Recipe, at: usize) -> Option<i32> {
    match recipe.steps().get(at / WORD_CHUNK)? {
        Step::Word(letters) => letters.get(at % WORD_CHUNK).copied(),
        Step::Star(_) => None,
    }
}

/// Whether a partial undo's `recipe` is the one word that takes back the last moves still applied of the commit that
/// the head is inside, and leaves at least one.
fn steps_back_inside(walk: &mut Walk, recipe: &Recipe, stop: Stop) -> Result<bool, Error> {
    let Some(place) = walk.place(walk.head).copied().filter(|place| place.kind == TransactionKind::Commit) else {
        return Ok(false);
    };
    let ((entry, applied), back) = (place.inside, recipe.primitive_count());
    let source = walk.recipe(entry, stop)?;
    let letters = walk.kernel.letters(&source)?;
    let Some(applied) = usize::try_from(applied).ok().and_then(|applied| letters.get(..applied)) else {
        return Ok(false);
    };
    let taken = applied.iter().rev().take(back).enumerate();
    Ok((1..=applied.len()).contains(&back) && taken.into_iter().all(|(at, &m)| letter_at(recipe, at) == Some(-m)))
}

// ---------- The schedule ----------

/// An entry that the film can show, as the plan met it.
struct Visible {
    order: u64,
    turns: u64,
    still: bool,
    chain: Sum,
    /// The checksum of its own frame, which its note names.
    sum: Sum,
}

fn build_schedule(visible: &[Visible]) -> Vec<ScheduledEntry> {
    let slot = |entry: &Visible, slots| {
        let (order, still, chain) = (entry.order, entry.still, entry.chain);
        ScheduledEntry { order, slots, still, chain }
    };
    let (budget, count) = (MAX_STEPS as u64, visible.len() as u64);
    if visible.len() > MAX_STEPS {
        return (1..=budget).map(|j| slot(&visible[(j * count / budget) as usize - 1], 1)).collect();
    }
    let spans = || visible.iter().map(|entry| entry.turns.max(1));
    let (mut lo, mut hi) = (1, spans().max().unwrap_or(1));
    if spans().sum::<u64>() <= budget {
        lo = hi;
    }
    while lo < hi {
        let mid = lo + (hi - lo).div_ceil(2);
        if spans().map(|span| span.min(mid)).sum::<u64>() <= budget {
            lo = mid;
        } else {
            hi = mid - 1;
        }
    }
    let mut extra = budget.saturating_sub(spans().map(|span| span.min(lo)).sum());
    let share = |entry: &Visible| {
        let span = entry.turns.max(1);
        let more = u64::from(span > lo && extra > 0);
        extra -= more;
        slot(entry, span.min(lo) + more)
    };
    visible.iter().map(share).collect()
}

fn turn_targets(turns: u64, slots: u64) -> VecDeque<u64> {
    (1..=slots).map(|j| (j * turns) / slots).collect()
}

/// The times that the notes tell of the actions in `wanted`, by order with the digest of the action's frame.
fn read_notes_for(
    folder: &Path,
    prefix: &Prefix,
    wanted: &BTreeMap<u64, String>,
    stop: Stop,
) -> Result<BTreeMap<u64, String>, Error> {
    if wanted.is_empty() || prefix.notes_bytes == 0 {
        return Ok(BTreeMap::new());
    }
    let Ok(file) = File::open(folder.join("notes")) else { return Ok(BTreeMap::new()) };
    let limit = prefix.notes_bytes.min((NOTE_BYTES as u64).saturating_mul(prefix.actions.saturating_add(1)));
    let mut reader = BufReader::new(file.take(limit));
    let (mut found, mut line) = (BTreeMap::<u64, Option<String>>::new(), Vec::new());
    for lines in 0u64.. {
        if lines % 64 == 0 {
            go_on(stop)?;
        }
        line.clear();
        if (&mut reader).take((NOTE_BYTES + 2) as u64).read_until(b'\n', &mut line).unwrap_or(0) == 0 {
            break;
        }
        if line.last() != Some(&b'\n') {
            let _ = reader.read_until(b'\n', &mut Vec::new());
            continue;
        }
        line.pop();
        if let Some((digest, note)) = Note::read(&line) {
            if wanted.get(&note.order).is_some_and(|e| *e == digest) {
                found.entry(note.order).and_modify(|s| *s = None).or_insert(Some(note.utc));
            }
        }
    }
    Ok(found.into_iter().filter_map(|(k, v)| Some((k, v?))).collect())
}

/// Plans a film for `folder` up to `target` (or the prefix's last action when `None`), after judging every record in
/// the bound prefix as the program does when it opens the solve.
///
/// It takes the time of deriving every entry once. It keeps one state at a time, those of a few exits, and about two
/// and a half kilobytes for each action until it returns, most of them the receipts by which the command layer judges
/// the next one; `stop` is asked at least once per [`STOP_TURN_LIMIT`] turns.
pub fn plan(
    folder: &Path,
    prefix: Option<&Prefix>,
    target: Option<u64>,
    kernel: Arc<Kernel>,
    menu: Option<JumbleMenu>,
    jumble_policy: JumblePolicy,
    stop: &mut dyn FnMut() -> bool,
) -> Result<Plan, Error> {
    let prefix = match prefix {
        Some(p) => p.clone(),
        None => Prefix::capture(folder, stop)?,
    };
    let target = target.unwrap_or(prefix.actions);
    if target > prefix.actions {
        return Err(Error::new(code::REVISION_GONE, "target entry is outside the prefix"));
    }
    go_on(stop)?;
    let (mut walk, genesis, protected) = Walk::start(folder, &prefix, kernel, menu, stop)?;
    let mut audit = Audit::new(&walk, &genesis, protected)?;
    let start = walk.journal.standing();
    let (mut entries, mut turns, mut last) = (0, 0, 0);
    let (mut visible, mut in_stretch) = (Vec::new(), false);
    loop {
        go_on(stop)?;
        let Some(frame) = walk.journal.next(stop)? else { break };
        match frame.value.get("record").and_then(Value::as_str) {
            Some("command_epoch") => {
                let epoch = frame.value.as_object().filter(|m| m.len() == 2).and_then(|m| m.get("epoch"));
                audit.layer.epochs.insert(epoch.and_then(nat).ok_or_else(|| recovery("invalid epoch"))?);
            }
            Some("command_workspace") => validate_workspace_frame(folder, &frame.value)?,
            Some("command_action") => {
                let (at, tx) = ((frame.offset, frame.sum), transaction(folder, frame.value)?);
                go_on(stop)?;
                let made = audit.take(&mut walk, at, &tx, stop)?;
                let Some(made) = made.filter(|_| tx.order <= target) else { continue };
                (entries, turns, last) = (entries + 1, turns + made, tx.order);
                // A stretch that is passed over shows once, at its first entry.
                let passed = jumble_policy == JumblePolicy::PassOver && walk.poses.is_some();
                if !(passed && in_stretch) {
                    let (order, chain, sum) = (tx.order, walk.journal.standing(), at.1);
                    visible.push(Visible { order, turns: if passed { 0 } else { made }, still: passed, chain, sum });
                }
                in_stretch = passed;
            }
            _ => return Err(recovery("unexpected record in journal")),
        }
    }
    let read = (walk.journal.at, walk.journal.frames, walk.order, hex(&walk.journal.standing()));
    if read != (prefix.bytes, prefix.frames, prefix.actions, prefix.digest.clone()) {
        return Err(recovery("journal prefix does not match captured digest"));
    }
    drop(audit);
    let schedule = build_schedule(&visible);
    let sum = |entry: &ScheduledEntry| {
        let at = visible.binary_search_by_key(&entry.order, |seen| seen.order).ok()?;
        Some((entry.order, hex(&visible[at].sum)))
    };
    let wanted = schedule.iter().filter_map(sum).collect();
    let notes = read_notes_for(folder, &prefix, &wanted, stop)?;
    let positions = 1 + schedule.iter().map(|s| s.slots as usize).sum::<usize>();
    let duration = film_time_of(positions - 1);
    Ok(Plan { prefix, target, entries, turns, last, positions, duration, jumble_policy, start, schedule, notes })
}

// ---------- The reader ----------

/// The letters of a recipe in parts of any size.
struct RecipeCursor {
    recipe: Recipe,
    step: usize,
    at: usize,
    star: Vec<i32>,
}

impl RecipeCursor {
    fn take(&mut self, kernel: &Kernel, count: usize, out: &mut Vec<i64>) -> Result<(), Error> {
        out.clear();
        while out.len() < count {
            let Some(step) = self.recipe.steps().get(self.step) else { break };
            let letters = match step {
                Step::Word(letters) => letters,
                Step::Star(star) => {
                    if self.at == 0 {
                        let one = json::object([
                            ("kind", Value::String("star".into())),
                            ("orbit", Value::Int(star.orbit() as i64)),
                            ("node", Value::Int(star.node() as i64)),
                            ("sign", Value::Int(star.sign() as i64)),
                        ]);
                        self.star = kernel.letters(&kernel.recipe(&Value::Array(vec![one]))?)?;
                    }
                    &self.star
                }
            };
            let part = &letters[self.at..letters.len().min(self.at + count - out.len())];
            out.extend(part.iter().map(|&letter| i64::from(letter)));
            self.at += part.len();
            if self.at == letters.len() {
                (self.step, self.at) = (self.step + 1, 0);
            }
        }
        Ok(())
    }
}

/// The state between two positions of one entry, and what is left to play.
enum Stage {
    Turns { at: Snapshot, letters: RecipeCursor },
    Twists { at: Derived, word: Vec<Twist> },
}

/// An entry with several positions, which was played whole and checked before.
struct Inner {
    order: u64,
    done: u64,
    total: u64,
    targets: VecDeque<u64>,
    stage: Stage,
}

/// Streaming reader that yields the film's positions in order without touching the live solve.
pub struct FilmReader {
    plan: Plan,
    /// `None` once the film ended, was stopped or failed.
    walk: Option<Walk>,
    inner: Option<Inner>,
    /// The next scheduled entry.
    next: usize,
    emitted: usize,
    /// The turns since the last position.
    turns: u64,
    entry: u64,
}

/// Opens a streaming [`FilmReader`] bound to `plan`'s immutable prefix.
pub fn open(folder: &Path, plan: Plan, kernel: Arc<Kernel>, menu: Option<JumbleMenu>) -> Result<FilmReader, Error> {
    let (walk, ..) = Walk::start(folder, &plan.prefix, kernel, menu, &mut || false)?;
    if walk.journal.standing() != plan.start {
        return Err(recovery("the journal is not the one that was planned"));
    }
    Ok(FilmReader { plan, walk: Some(walk), inner: None, next: 0, emitted: 0, turns: 0, entry: 0 })
}

/// What a position shows, before its place in the film is known.
struct Shot {
    entry: u64,
    turn: u64,
    state: PositionState,
    in_jumble: bool,
    still: bool,
}

impl FilmReader {
    /// Current retained memory counters for this reader.
    pub fn memory_usage(&self) -> MemoryUsage {
        let kept = self.walk.as_ref().map_or(0, |walk| walk.kept.len());
        let poses = self.walk.as_ref().is_some_and(|walk| walk.poses.is_some());
        let (turns, twists) = match self.inner.as_ref().map(|inner| &inner.stage) {
            Some(Stage::Turns { .. }) => (1, 0),
            Some(Stage::Twists { .. }) => (0, 1),
            None => (0, 0),
        };
        MemoryUsage {
            snapshots: usize::from(self.walk.is_some()) + kept + turns,
            pose_states: usize::from(poses) + kept + twists,
            scheduled_entries: self.plan.schedule.len(),
            note_entries: self.plan.notes.len(),
            turn_chunk_cap: STOP_TURN_LIMIT,
            buffered_positions: 0,
            offset_entries: self.walk.as_ref().map_or(0, |walk| walk.places.len() + walk.exits.len()),
        }
    }

    /// The journal entry the reader is at: after an error, the one it could not give.
    pub fn entry(&self) -> u64 {
        self.entry
    }

    /// Yields the next position of the film, and `None` after the end. A stop or an error is given once and ends it too.
    pub fn next_position(&mut self, stop: &mut dyn FnMut() -> bool) -> Option<Result<Position, Error>> {
        self.walk.as_ref()?;
        let given = self.shoot(stop).map(|shot| shot.map(|shot| self.place(shot)));
        if !matches!(given, Ok(Some(_))) {
            (self.walk, self.inner) = (None, None);
        }
        // The plan judged every entry, so whatever the reader cannot play now is another journal's.
        let changed = |error: Error| match error.code {
            code::BY_USER | code::READ_ONLY_RECOVERY => error,
            _ => recovery(format!("e{}: {}", self.entry, error.detail)),
        };
        given.map_err(changed).transpose()
    }

    fn place(&mut self, shot: Shot) -> Position {
        let Shot { entry, turn, state, in_jumble, still } = shot;
        let digest = match (&state, self.walk.as_ref().and_then(|walk| walk.twists.as_ref())) {
            (PositionState::Poses(poses), Some(twists)) => poses.digest(&twists.context),
            (PositionState::Labels(labels), _) => labels.digest().to_owned(),
            (PositionState::Poses(_), None) => unreachable!("poses are made under a menu"),
        };
        let recorded = self.plan.notes.get(&entry);
        let solve_time = recorded.map_or(SolveTime::Unknown, |utc| SolveTime::Recorded(utc.clone()));
        let (turns, film_time) = (std::mem::take(&mut self.turns), film_time_of(self.emitted));
        self.emitted += 1;
        Position { entry, turn_in_entry: turn, turns, digest, state, in_jumble, still, film_time, solve_time }
    }

    /// The next position inside an entry that has several.
    fn shoot_inner(&mut self, stop: Stop) -> Result<Option<Shot>, Error> {
        let (Some(walk), Some(mut inner)) = (&self.walk, self.inner.take()) else { return Ok(None) };
        let Some(turn) = inner.targets.pop_front() else { return Ok(None) };
        let state = match &mut inner.stage {
            Stage::Turns { at, letters } => {
                let mut replay = walk.kernel.replay(at, &ProtectedSet::none())?;
                let (mut left, mut part) = ((turn - inner.done) as usize, Vec::new());
                while left > 0 {
                    go_on(stop)?;
                    letters.take(&walk.kernel, left.min(STOP_TURN_LIMIT), &mut part)?;
                    if part.is_empty() {
                        return Err(recovery(format!("e{}: the entry has fewer turns", inner.order)));
                    }
                    replay.push(&part)?;
                    left -= part.len();
                }
                *at = match replay.finish() {
                    Derivation::Derived(end) => end.state,
                    Derivation::Refused(refused) => return Err(refused.refusal.into()),
                };
                PositionState::Labels(at.clone())
            }
            Stage::Twists { at, word } => {
                let part = &word[inner.done as usize..turn as usize];
                *at = twisted(&walk.menu()?.context, at.clone(), part, &Locks::none(), stop)?;
                PositionState::Poses(Box::new(at.clone()))
            }
        };
        self.turns += turn - inner.done;
        inner.done = turn;
        if turn == inner.total {
            // The parts must lead where the whole entry led, or the positions between were not the solve's.
            let end = match &state {
                PositionState::Labels(at) => at.digest().to_owned(),
                PositionState::Poses(at) => at.digest(&walk.menu()?.context),
            };
            if end != walk.digest() {
                return Err(recovery(format!("e{}: the entry's turns do not lead to its end", inner.order)));
            }
        }
        let shot = Shot { entry: inner.order, turn, state, in_jumble: walk.poses.is_some(), still: false };
        self.inner = Some(inner);
        Ok(Some(shot))
    }

    fn shoot(&mut self, stop: Stop) -> Result<Option<Shot>, Error> {
        go_on(stop)?;
        if self.emitted == 0 {
            let state = self.walk.as_ref().map(|walk| PositionState::Labels(walk.full.clone()));
            return Ok(state.map(|state| Shot { entry: 0, turn: 0, state, in_jumble: false, still: false }));
        }
        loop {
            if let Some(shot) = self.shoot_inner(stop)? {
                return Ok(Some(shot));
            }
            let (Some(walk), Some(due)) = (&mut self.walk, self.plan.schedule.get(self.next)) else { return Ok(None) };
            // Until a frame says its own order, what cannot be given is the entry that is due.
            self.entry = due.order;
            go_on(stop)?;
            let frame = walk.journal.next(stop)?.ok_or_else(|| recovery("the journal ends before the film"))?;
            let Some(seen) = glance(&frame.value)? else { continue };
            self.entry = seen.order;
            walk.count(seen.order)?;
            let scheduled = seen.order == due.order;
            // Before anything of a scheduled entry is played: is the journal up to it the one that was planned?
            if seen.order > due.order || (scheduled && walk.journal.standing() != due.chain) {
                return Err(recovery(format!("e{}: the journal is not the one that was planned", seen.order)));
            }
            if !walk.moves(&seen) {
                continue;
            }
            let (at, tx) = ((frame.offset, frame.sum), transaction(&walk.journal.folder, frame.value)?);
            let motion = walk.motion(&tx, stop)?.ok_or_else(|| invalid_place(tx.order))?;
            let (full, poses) = (walk.full.clone(), walk.poses.clone().filter(|_| scheduled && due.slots > 1));
            walk.go(at, &tx, &motion, &Locks::none(), &mut |_, _| {}, stop)?;
            let total = motion.turns();
            if !scheduled {
                self.turns += total;
                continue;
            }
            self.next += 1;
            let (entry, in_jumble, still) = (tx.order, walk.poses.is_some(), due.still);
            let stage = match (motion, poses) {
                _ if still || due.slots < 2 => None,
                (Motion::Turns(recipe), _) => {
                    let letters = RecipeCursor { recipe, step: 0, at: 0, star: Vec::new() };
                    Some(Stage::Turns { at: full.clone(), letters })
                }
                (Motion::Twists(word), Some(at)) => Some(Stage::Twists { at, word }),
                _ => None,
            };
            if let Some(stage) = stage {
                let targets = turn_targets(total, due.slots);
                self.inner = Some(Inner { order: entry, done: 0, total, targets, stage });
                continue;
            }
            self.turns += total;
            let state = match &walk.poses {
                // A stretch that is passed over shows the picture it was entered from.
                _ if still => PositionState::Labels(full),
                Some(poses) => PositionState::Poses(Box::new(poses.clone())),
                None => PositionState::Labels(walk.full.clone()),
            };
            return Ok(Some(Shot { entry, turn: total, state, in_jumble, still }));
        }
    }
}
