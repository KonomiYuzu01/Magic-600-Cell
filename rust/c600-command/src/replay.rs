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

use std::collections::{BTreeMap, VecDeque};
use std::fs::{self, File};
use std::io::{BufRead, BufReader, Read, Seek, SeekFrom};
use std::num::NonZeroUsize;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use c600_digest::{hex, sha256, sha256_hex, Sha256};
use c600_jumble::levels::{self, Base, Derivation as JDerivation, Derived, WordDigest};
use c600_jumble::{q5::transpose, rotation, twist::{Menu, Twist}, Context};
use c600_kernel::json::{self, Value};
use c600_kernel::{Derivation, Kernel, ProtectedSet, ProtectionMode, Recipe, Snapshot, Step, SLOTS};

use crate::jumble;
use crate::layer::{notes::{Note, NOTE_BYTES}, CommandLayer, JUMBLE_ON_MODE, MODE};
use crate::receipt::{code, Error, Revision};
use crate::recording::{PlaybackState, Recording, PLAYBACK_FORMAT, RECORDING_FORMAT};
use crate::store::{identity_from_json, Fate, Genesis, Profile, Store, Transaction, TransactionKind};
use crate::table::Table;
use crate::token::Secret;
use crate::twist::Twists;

pub const MAX_FILM_SECONDS: u64 = 60;
pub const MAX_POSITIONS_PER_SECOND: u64 = 30;
pub const MAX_POSITIONS: usize = (MAX_FILM_SECONDS * MAX_POSITIONS_PER_SECOND) as usize;
pub const STOP_TURN_LIMIT: usize = 2_000;
const MAX_STEPS: usize = MAX_POSITIONS - 1;
const FORMAT: &str = "c600-command-journal-draft-1";
const HEAD: usize = 8;
const TAIL: usize = 32;
const FRAMING: u64 = (HEAD + TAIL) as u64;
const MAX_PAYLOAD: usize = 1 << 24;
const MAX_OBJECT: usize = 67_108_864;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum JumblePolicy { Show, PassOver }
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct FilmTime { pub millis: u64 }
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SolveTime { Recorded(String), Unknown }
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Prefix { pub session: String, pub bytes: u64, pub frames: u64, pub actions: u64, pub digest: String, pub notes_bytes: u64 }
#[derive(Clone)]
pub struct JumbleMenu { pub context: Arc<Context>, pub menu: Arc<Menu> }
#[derive(Clone, Debug)]
pub enum PositionState { Labels(Snapshot), Poses(Box<Derived>) }
#[derive(Clone, Debug)]
pub struct Position {
    pub entry: u64, pub turn_in_entry: u64, pub turns: u64, pub digest: String,
    pub state: PositionState, pub in_jumble: bool, pub still: bool,
    pub film_time: FilmTime, pub solve_time: SolveTime,
}
#[derive(Clone, Debug)]
struct ScheduledEntry { order: u64, slots: u64, still: bool }
#[derive(Clone, Debug)]
pub struct Plan {
    pub prefix: Prefix, pub target: u64, pub entries: u64, pub turns: u64, pub last: u64,
    pub positions: usize, pub duration: FilmTime, pub jumble_policy: JumblePolicy,
    schedule: Vec<ScheduledEntry>, notes: BTreeMap<u64, String>,
    needed_offsets: BTreeMap<u64, u64>, witness_links: BTreeMap<u64, (u64, u64)>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MemoryUsage {
    pub snapshots: usize, pub pose_states: usize, pub scheduled_entries: usize,
    pub note_entries: usize, pub turn_chunk_cap: usize, pub buffered_positions: usize, pub offset_entries: usize,
}

struct NullStore;
impl Store for NullStore {
    fn transact(&mut self, _: &Transaction) -> Fate { Fate::Durable }
    fn durable(&self, _: &str) -> Option<bool> { Some(true) }
}
fn stopped() -> Error { Error::new(code::BY_USER, "replay stopped") }
fn recovery(d: impl Into<String>) -> Error { Error::new(code::READ_ONLY_RECOVERY, d) }
fn format_err(d: impl Into<String>) -> Error { Error::new(code::PERSISTENCE_FORMAT, d) }
fn is_hex64(s: &str) -> bool { s.len() == 64 && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')) }
fn nat(v: &Value) -> Option<u64> { v.as_i64().and_then(|n| u64::try_from(n).ok()) }
fn film_time_of(i: usize) -> FilmTime { FilmTime { millis: (i as u64 * 1_000) / MAX_POSITIONS_PER_SECOND } }
fn head_order(tx: &Transaction) -> u64 { tx.revision.head.strip_prefix('e').and_then(|s| s.parse().ok()).unwrap_or(0) }
fn is_moving_kind(k: TransactionKind) -> bool {
    matches!(k, TransactionKind::Commit | TransactionKind::JumbleMove | TransactionKind::JumbleWord | TransactionKind::Crossing | TransactionKind::Exit)
}
fn visible_step(policy: JumblePolicy, post_j: bool, in_stretch: &mut bool, turns: u64) -> Option<(u64, bool)> {
    match (policy, post_j) {
        (JumblePolicy::Show, _) => Some((turns, false)),
        (JumblePolicy::PassOver, true) => (!*in_stretch).then(|| { *in_stretch = true; (0, true) }),
        (JumblePolicy::PassOver, false) => { *in_stretch = false; Some((turns, false)) }
    }
}
struct RawFrame { offset: u64, value: Value, hash: String }

fn read_frame_exact(r: &mut impl Read, offset: u64, limit: u64, first: bool) -> Result<(Value, [u8; 32], u64), Error> {
    let err = |m: &str| if first { format_err(m) } else { recovery(m) };
    let rem = limit.saturating_sub(offset);
    if rem < FRAMING { return Err(err("torn journal frame")); }
    let mut head = [0u8; HEAD];
    r.read_exact(&mut head).map_err(|_| err("truncated header"))?;
    let (len, inv) = (u32::from_le_bytes(head[..4].try_into().unwrap()), u32::from_le_bytes(head[4..8].try_into().unwrap()));
    if inv != !len || (len as usize) > MAX_PAYLOAD || (len as u64) + FRAMING > rem { return Err(err("damaged frame header")); }
    let (mut payload, mut tail) = (vec![0u8; len as usize], [0u8; TAIL]);
    r.read_exact(&mut payload).and_then(|()| r.read_exact(&mut tail)).map_err(|_| err("truncated frame"))?;
    let sum = sha256(&payload);
    if sum != tail { return Err(err("damaged checksum")); }
    let value = json::parse(&payload).map_err(|_| err("invalid JSON"))?;
    if value.canonical().as_bytes() != payload.as_slice() { return Err(err("noncanonical record")); }
    Ok((value, sum, (len as u64) + FRAMING))
}

fn read_frame(r: &mut BufReader<File>, pos: &mut u64, limit: u64, idx: u64, h: &mut Sha256) -> Result<Option<RawFrame>, Error> {
    if *pos >= limit { return Ok(None); }
    let offset = *pos;
    let (value, sum, size) = read_frame_exact(r, offset, limit, idx == 0)?;
    h.update(&sum); *pos += size;
    Ok(Some(RawFrame { offset, value, hash: hex(&sum) }))
}
fn read_frame_at(file: &mut File, offset: u64, limit: u64) -> Result<Value, Error> {
    if offset >= limit { return Err(recovery("offset outside prefix")); }
    file.seek(SeekFrom::Start(offset)).map_err(|_| recovery("cannot seek journal"))?;
    Ok(read_frame_exact(file, offset, limit, false)?.0)
}
fn open_journal(folder: &Path) -> Result<(File, u64), Error> {
    let file = File::open(folder.join("journal")).map_err(|e| match e.kind() {
        std::io::ErrorKind::NotFound => Error::new(code::UNKNOWN_SESSION, "journal not found"),
        _ => format_err(format!("cannot open journal: {e}")),
    })?;
    let len = file.metadata().map_err(|e| format_err(format!("cannot stat journal: {e}")))?.len();
    Ok((file, len))
}

fn parse_genesis_frame(folder: &Path, value: &Value) -> Result<Genesis, Error> {
    let obj = value.as_object().ok_or_else(|| Error::new(code::UNKNOWN_SESSION, "no session start"))?;
    if value.get("record").and_then(Value::as_str) != Some("command_session") { return Err(Error::new(code::UNKNOWN_SESSION, "not a command session")); }
    if value.get("format").and_then(Value::as_str) != Some(FORMAT) { return Err(format_err("unsupported format")); }
    let profile = match (obj.len(), value.get("profile")) {
        (7, None) => Profile::Solving,
        (8, Some(v)) => v.as_str().and_then(Profile::from_name).ok_or_else(|| format_err("invalid profile"))?,
        _ => return Err(format_err("invalid session record shape")),
    };
    let session = value.get("session").and_then(Value::as_str).ok_or_else(|| format_err("missing session"))?.to_owned();
    let identity = value.get("identity").and_then(identity_from_json).ok_or_else(|| format_err("invalid identity"))?;
    let epoch = value.get("epoch").and_then(nat).ok_or_else(|| format_err("invalid epoch"))?;
    let start = value.get("start").and_then(Value::as_str).filter(|s| is_hex64(s)).ok_or_else(|| format_err("invalid start"))?;
    let orbits = value.get("orbits").and_then(Value::as_array)
        .and_then(|a| a.iter().map(|v| nat(v).and_then(|n| usize::try_from(n).ok())).collect::<Option<Vec<_>>>())
        .ok_or_else(|| format_err("invalid orbits"))?;
    let mut bytes = Vec::new();
    File::open(folder.join("objects").join(start)).map_err(|_| format_err("start object missing"))?
        .take((4 * SLOTS + 1) as u64).read_to_end(&mut bytes).map_err(|_| format_err("cannot read start object"))?;
    if bytes.len() != 4 * SLOTS || sha256_hex(&bytes) != start { return Err(format_err("start object damaged")); }
    let labels = bytes.chunks_exact(4).map(|c| i32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect();
    Ok(Genesis { session, identity, epoch, labels, digest: start.to_owned(), orbits, profile })
}

struct OpenedGenesis {
    reader: BufReader<File>, pos: u64, hasher: Sha256,
    genesis: Genesis, initial: Snapshot, protected: ProtectedSet, twists: Option<Twists>,
}

fn open_genesis(folder: &Path, prefix: &Prefix, kernel: &Kernel, menu: Option<JumbleMenu>) -> Result<OpenedGenesis, Error> {
    let (file, file_len) = open_journal(folder)?;
    if file_len < prefix.bytes { return Err(recovery("journal shrank below prefix")); }
    let (mut reader, mut pos, mut hasher) = (BufReader::new(file), 0u64, Sha256::new());
    let first = read_frame(&mut reader, &mut pos, prefix.bytes, 0, &mut hasher)?.ok_or_else(|| Error::new(code::UNKNOWN_SESSION, "empty journal"))?;
    let genesis = parse_genesis_frame(folder, &first.value)?;
    if genesis.session != prefix.session { return Err(recovery("session differs from prefix")); }
    kernel.check_identity(&genesis.identity)?;
    let initial = kernel.state_from_labels(genesis.labels.clone()).filter(|s| s.digest() == genesis.digest)
        .ok_or_else(|| format_err("start state digest mismatch"))?;
    let protected = kernel.protected_set(&genesis.orbits.iter().map(|&o| o as i64).collect::<Vec<_>>())?;
    if protected.orbits() != genesis.orbits.as_slice() { return Err(format_err("start orbits not in order")); }
    let twists = menu.map(|jm| {
        if jm.context.model.model_id != kernel.identity().model_id { return Err(Error::new(c600_kernel::codes::IDENTITY_MISMATCH, "menu model mismatch")); }
        Ok(Twists { context: jm.context, menu: jm.menu })
    }).transpose()?;
    Ok(OpenedGenesis { reader, pos, hasher, genesis, initial, protected, twists })
}

fn resolve_object_ref(folder: &Path, value: &mut Value) -> Result<(), Error> {
    let Some(name) = value.as_object().filter(|m| m.len() == 1).and_then(|m| m.get("object")).and_then(Value::as_str).map(str::to_owned) else { return Ok(()); };
    if !is_hex64(&name) { return Err(recovery("invalid object name")); }
    let mut bytes = Vec::new();
    File::open(folder.join("objects").join(&name)).map_err(|_| recovery("referenced object missing"))?
        .take((MAX_OBJECT + 1) as u64).read_to_end(&mut bytes).map_err(|_| recovery("cannot read object"))?;
    if bytes.len() > MAX_OBJECT || sha256_hex(&bytes) != name { return Err(recovery("referenced object damaged")); }
    let parsed = json::parse(&bytes).map_err(|_| recovery("object invalid JSON"))?;
    if parsed.canonical().as_bytes() != bytes.as_slice() { return Err(recovery("object noncanonical")); }
    *value = parsed;
    Ok(())
}

fn parse_action_tx(folder: &Path, frame: &Value) -> Result<Transaction, Error> {
    let obj = frame.as_object().filter(|m| m.len() == 2).ok_or_else(|| recovery("invalid action shape"))?;
    let mut tx_val = obj.get("transaction").ok_or_else(|| recovery("missing transaction"))?.clone();
    if let Value::Object(fields) = &mut tx_val {
        for key in ["record", "records"] {
            if let Some(val) = fields.get_mut(key) {
                let items: Vec<&mut Value> = match val { Value::Array(a) => a.iter_mut().collect(), s => vec![s] };
                for item in items { if let Value::Object(wf) = item { if let Some(v) = wf.get_mut("value") { resolve_object_ref(folder, v)?; } } }
            }
        }
    }
    Transaction::from_json(&tx_val).ok_or_else(|| recovery("unreadable transaction"))
}
fn validate_workspace_frame(folder: &Path, frame: &Value) -> Result<(), Error> {
    let obj = frame.as_object().filter(|m| m.len() == 4).ok_or_else(|| recovery("invalid workspace shape"))?;
    let (id, kind) = (obj.get("id").and_then(Value::as_str).ok_or_else(|| recovery("no id"))?, obj.get("kind").and_then(Value::as_str).ok_or_else(|| recovery("no kind"))?);
    let mut val = obj.get("value").ok_or_else(|| recovery("no value"))?.clone();
    resolve_object_ref(folder, &mut val)?;
    let ok = match kind {
        RECORDING_FORMAT => Recording::from_json(&val).is_some_and(|r| r.name == id && r.to_json() == val),
        PLAYBACK_FORMAT => PlaybackState::from_json(&val).is_some_and(|s| s.to_json() == val),
        _ => false,
    };
    if !ok { return Err(recovery("unreadable workspace record")); }
    Ok(())
}

impl Prefix {
    /// Captures the immutable prefix currently standing in `folder` without writing or locking.
    pub fn capture(folder: &Path, stop: &mut dyn FnMut() -> bool) -> Result<Prefix, Error> {
        let (file, len) = open_journal(folder)?;
        if len == 0 { return Err(Error::new(code::UNKNOWN_SESSION, "empty journal")); }
        let notes_bytes = fs::metadata(folder.join("notes")).map(|m| m.len()).unwrap_or(0);
        let (mut r, mut pos, mut frames, mut actions, mut hasher, mut session) = (BufReader::new(file), 0u64, 0u64, 0u64, Sha256::new(), String::new());
        while let Some(frame) = { if stop() { return Err(stopped()); } read_frame(&mut r, &mut pos, len, frames, &mut hasher)? } {
            if frames == 0 { session = parse_genesis_frame(folder, &frame.value)?.session; }
            else {
                match frame.value.get("record").and_then(Value::as_str) {
                    Some("command_epoch") if frame.value.as_object().is_some_and(|m| m.len() == 2) && frame.value.get("epoch").and_then(nat).is_some() => {}
                    Some("command_action") => actions += 1,
                    Some("command_workspace") if frame.value.as_object().is_some_and(|m| m.len() == 4) => {}
                    _ => return Err(recovery("unexpected or invalid journal record")),
                }
            }
            frames += 1;
        }
        Ok(Prefix { session, bytes: pos, frames, actions, digest: hex(&hasher.finish()), notes_bytes })
    }
}

fn build_schedule(small: Vec<(u64, u64, bool)>) -> Vec<ScheduledEntry> {
    if small.is_empty() { return Vec::new(); }
    let spans: Vec<u64> = small.iter().map(|&(_, t, _)| t.max(1)).collect();
    if spans.iter().copied().sum::<u64>() <= MAX_STEPS as u64 {
        return small.into_iter().map(|(order, t, still)| ScheduledEntry { order, slots: t.max(1), still }).collect();
    }
    let (mut lo, mut hi) = (1u64, *spans.iter().max().unwrap_or(&1));
    while lo < hi {
        let mid = lo + (hi - lo + 1) / 2;
        if spans.iter().map(|&x| x.min(mid)).sum::<u64>() <= MAX_STEPS as u64 { lo = mid; } else { hi = mid - 1; }
    }
    let mut extra = (MAX_STEPS as u64).saturating_sub(spans.iter().map(|&x| x.min(lo)).sum::<u64>());
    small.into_iter().map(|(order, t, still)| {
        let (span, mut slots) = (t.max(1), t.max(1).min(lo));
        if span > lo && extra > 0 { slots += 1; extra -= 1; }
        ScheduledEntry { order, slots, still }
    }).collect()
}

fn turn_targets(turns: u64, slots: u64) -> VecDeque<u64> {
    if turns == 0 { VecDeque::from([0]) } else { (1..=slots).map(|j| (j * turns) / slots).collect() }
}
fn check_stop_over_recipe(kernel: &Kernel, recipe: &Recipe, stop: &mut dyn FnMut() -> bool) -> Result<(), Error> {
    if recipe.primitive_count() <= STOP_TURN_LIMIT { return Ok(()); }
    for _ in kernel.chunks(recipe, NonZeroUsize::new(STOP_TURN_LIMIT).expect("nonzero"))? { if stop() { return Err(stopped()); } }
    Ok(())
}
fn read_notes_for(folder: &Path, prefix: &Prefix, wanted: &BTreeMap<u64, String>, stop: &mut dyn FnMut() -> bool) -> Result<BTreeMap<u64, String>, Error> {
    if wanted.is_empty() || prefix.notes_bytes == 0 { return Ok(BTreeMap::new()); }
    let Ok(file) = File::open(folder.join("notes")) else { return Ok(BTreeMap::new()); };
    let limit = prefix.notes_bytes.min((NOTE_BYTES as u64).saturating_mul(prefix.actions.saturating_add(1)));
    let (mut reader, mut found, mut line, mut lines) = (BufReader::new(file.take(limit)), BTreeMap::<u64, Option<String>>::new(), Vec::new(), 0u64);
    loop {
        if lines % 64 == 0 && stop() { return Err(stopped()); }
        line.clear();
        if (&mut reader).take((NOTE_BYTES + 2) as u64).read_until(b'\n', &mut line).unwrap_or(0) == 0 { break; }
        if line.last() != Some(&b'\n') { let _ = reader.read_until(b'\n', &mut Vec::new()); continue; }
        line.pop();
        if let Some((digest, note)) = Note::read(&line) {
            if wanted.get(&note.order).is_some_and(|e| *e == digest) {
                found.entry(note.order).and_modify(|s| *s = None).or_insert(Some(note.utc));
            }
        }
        lines += 1;
    }
    Ok(found.into_iter().filter_map(|(k, v)| Some((k, v?))).collect())
}

fn sample_large_schedule(folder: &Path, prefix: &Prefix, target: u64, visible: u64, policy: JumblePolicy, stop: &mut dyn FnMut() -> bool) -> Result<(Vec<ScheduledEntry>, BTreeMap<u64, String>), Error> {
    let targets: Vec<u64> = (1..=MAX_STEPS as u64).map(|j| (j * visible) / (MAX_STEPS as u64)).collect();
    let (mut sched, mut hashes, mut kinds, mut r) = (Vec::with_capacity(MAX_STEPS), BTreeMap::new(), BTreeMap::new(), BufReader::new(open_journal(folder)?.0));
    let (mut pos, mut fidx, mut hasher, mut cur_vis, mut next_idx, mut in_stretch) = (0u64, 0u64, Sha256::new(), 0u64, 0usize, false);
    while next_idx < targets.len() {
        if stop() { return Err(stopped()); }
        let Some(frame) = read_frame(&mut r, &mut pos, prefix.bytes, fidx, &mut hasher)? else { break };
        fidx += 1;
        if frame.value.get("record").and_then(Value::as_str) != Some("command_action") { continue; }
        let tx = parse_action_tx(folder, &frame.value)?;
        if tx.order > target { break; }
        kinds.insert(tx.order, tx.kind);
        let moved = is_moving_kind(tx.kind) || (matches!(tx.kind, TransactionKind::Undo | TransactionKind::Redo) && tx.target.and_then(|t| kinds.get(&t)).is_some_and(|&k| is_moving_kind(k)));
        if moved {
            if let Some((_, still)) = visible_step(policy, tx.revision.mode == JUMBLE_ON_MODE, &mut in_stretch, 0) {
                cur_vis += 1;
                if cur_vis == targets[next_idx] { sched.push(ScheduledEntry { order: tx.order, slots: 1, still }); hashes.insert(tx.order, frame.hash); next_idx += 1; }
            }
        }
    }
    Ok((sched, hashes))
}

/// Plans a film for `folder` up to `target` (or the prefix's last action when `None`),
/// verifying every record in the bound prefix using the command layer's own replay checks.
pub fn plan(
    folder: &Path, prefix: Option<&Prefix>, target: Option<u64>, kernel: Arc<Kernel>,
    menu: Option<JumbleMenu>, jumble_policy: JumblePolicy, stop: &mut dyn FnMut() -> bool,
) -> Result<Plan, Error> {
    let prefix = match prefix { Some(p) => p.clone(), None => Prefix::capture(folder, stop)? };
    let target = target.unwrap_or(prefix.actions);
    if target > prefix.actions { return Err(Error::new(code::REVISION_GONE, "target entry is outside the prefix")); }
    if stop() { return Err(stopped()); }
    let OpenedGenesis { mut reader, mut pos, mut hasher, genesis, initial, protected, twists } = open_genesis(folder, &prefix, &kernel, menu)?;
    let revision = Revision {
        session: genesis.session.clone(), epoch: genesis.epoch, identity: kernel.identity().model_id,
        mode: MODE, head: "e0".to_owned(), state: 0, workspace: 0, protection: 0, digest: initial.digest().to_owned(),
    };
    let mut layer = CommandLayer::empty(Arc::clone(&kernel), Table::h08().with_drafts(), Secret::fixed([0; 32]), NullStore, revision, initial, protected);
    layer.profile = genesis.profile; layer.twists = twists;

    let (mut frames, mut actions, mut entries, mut total_turns, mut last, mut visible_count) = (1u64, 0u64, 0u64, 0u64, 0u64, 0u64);
    let (mut small_visible, mut small_hashes, mut in_stretch) = (Vec::new(), BTreeMap::new(), false);
    let (mut all_offsets, mut needed_offsets, mut witness_links) = (BTreeMap::new(), BTreeMap::new(), BTreeMap::new());
    while let Some(frame) = { if stop() { return Err(stopped()); } read_frame(&mut reader, &mut pos, prefix.bytes, frames, &mut hasher)? } {
        frames += 1;
        match frame.value.get("record").and_then(Value::as_str) {
            Some("command_epoch") => {
                let ep = frame.value.as_object().filter(|m| m.len() == 2).and_then(|m| m.get("epoch")).and_then(nat).ok_or_else(|| recovery("invalid epoch"))?;
                layer.epochs.insert(ep);
            }
            Some("command_workspace") => validate_workspace_frame(folder, &frame.value)?,
            Some("command_action") => {
                actions += 1;
                let tx = parse_action_tx(folder, &frame.value)?;
                if tx.kind == TransactionKind::Commit { if let Ok(r) = kernel.recipe(&tx.recipe) { check_stop_over_recipe(&kernel, &r, stop)?; } }
                else if matches!(tx.kind, TransactionKind::Undo | TransactionKind::Redo) {
                    if let Some(r) = tx.target.and_then(|t| layer.nodes.get(&t)).and_then(|n| n.recipe.as_ref()) { check_stop_over_recipe(&kernel, r, stop)?; }
                }
                let (pre_head, pre_j) = (layer.head, layer.jumbled().is_some());
                layer.replay(&tx)?;
                let post_j = layer.jumbled().is_some();
                if tx.order > target { continue; }
                all_offsets.insert(tx.order, frame.offset);
                let (moved, turns) = match tx.kind {
                    TransactionKind::Commit => (true, layer.nodes[&tx.order].recipe.as_ref().map_or(0, Recipe::primitive_count) as u64),
                    TransactionKind::JumbleMove => (true, 1),
                    TransactionKind::JumbleWord => (true, tx.rotations.len() as u64),
                    TransactionKind::Crossing | TransactionKind::Exit => (true, 0),
                    TransactionKind::Undo | TransactionKind::Redo => match tx.target.and_then(|t| layer.nodes.get(&t).map(|n| (t, n))) {
                        Some((tgt, node)) => { if let Some(&off) = all_offsets.get(&tgt) { needed_offsets.insert(tgt, off); } (true, node.recipe.as_ref().map_or(node.twists.len(), Recipe::primitive_count) as u64) }
                        None => (false, 0),
                    },
                    _ => (false, 0),
                };
                if post_j && !pre_j {
                    let mut cur = pre_head;
                    while cur != 0 && !witness_links.contains_key(&cur) {
                        let node = &layer.nodes[&cur];
                        if let Some(&off) = all_offsets.get(&cur) { witness_links.insert(cur, (node.parent, off)); }
                        if node.exit.is_some() { break; }
                        cur = node.parent;
                    }
                }
                if !moved { continue; }
                entries += 1; total_turns += turns; last = tx.order;
                if let Some((t, still)) = visible_step(jumble_policy, post_j, &mut in_stretch, turns) {
                    visible_count += 1;
                    if visible_count <= MAX_STEPS as u64 { small_visible.push((tx.order, t, still)); small_hashes.insert(tx.order, frame.hash); }
                    else if !small_visible.is_empty() { small_visible.clear(); small_hashes.clear(); }
                }
            }
            _ => return Err(recovery("unexpected record in journal")),
        }
    }
    if pos != prefix.bytes || frames != prefix.frames || actions != prefix.actions || hex(&hasher.finish()) != prefix.digest {
        return Err(recovery("journal prefix does not match captured digest"));
    }
    drop((layer, all_offsets));
    let (schedule, chosen_hashes) = if visible_count as usize <= MAX_STEPS {
        let sched = build_schedule(small_visible);
        let hashes = sched.iter().filter_map(|s| Some((s.order, small_hashes.remove(&s.order)?))).collect();
        (sched, hashes)
    } else { sample_large_schedule(folder, &prefix, target, visible_count, jumble_policy, stop)? };
    let notes = read_notes_for(folder, &prefix, &chosen_hashes, stop)?;
    let positions = 1 + schedule.iter().map(|s| s.slots as usize).sum::<usize>();
    Ok(Plan {
        prefix, target, entries, turns: total_turns, last, positions, duration: film_time_of(positions.saturating_sub(1)),
        jumble_policy, schedule, notes, needed_offsets, witness_links,
    })
}

struct RecipeCursor { recipe: Recipe, invert: bool, step_idx: usize, pos_in_step: usize, star_buf: Vec<i32> }
impl RecipeCursor {
    fn new(recipe: Recipe, invert: bool) -> Self { Self { recipe, invert, step_idx: 0, pos_in_step: 0, star_buf: Vec::new() } }
    fn take_chunk(&mut self, kernel: &Kernel, max_len: usize, out: &mut Vec<i64>) -> Result<(), Error> {
        out.clear();
        let nsteps = self.recipe.steps().len();
        while out.len() < max_len && self.step_idx < nsteps {
            let idx = if self.invert { nsteps - 1 - self.step_idx } else { self.step_idx };
            let (slice, rev_neg) = match &self.recipe.steps()[idx] {
                Step::Word(ls) => (ls.as_slice(), self.invert),
                Step::Star(st) => {
                    if self.pos_in_step == 0 && self.star_buf.is_empty() {
                        let v = Value::Array(vec![json::object([
                            ("kind", Value::String("star".into())), ("orbit", Value::Int(st.orbit() as i64)),
                            ("node", Value::Int(st.node() as i64)), ("sign", Value::Int(if self.invert { -st.sign() } else { st.sign() } as i64)),
                        ])]);
                        self.star_buf = kernel.letters(&kernel.recipe(&v)?)?;
                    }
                    (self.star_buf.as_slice(), false)
                }
            };
            let take = (max_len - out.len()).min(slice.len() - self.pos_in_step);
            if !rev_neg { out.extend(slice[self.pos_in_step..self.pos_in_step + take].iter().map(|&m| i64::from(m))); }
            else { for k in 0..take { out.push(-i64::from(slice[slice.len() - 1 - (self.pos_in_step + k)])); } }
            self.pos_in_step += take;
            if self.pos_in_step == slice.len() { self.star_buf.clear(); self.step_idx += 1; self.pos_in_step = 0; }
        }
        Ok(())
    }
}
enum ActiveStep {
    Full { order: u64, post: String, cursor: RecipeCursor, done: u64, total: u64, targets: VecDeque<u64> },
    Poses { order: u64, post: String, twists: Vec<Twist>, done: usize, targets: VecDeque<u64> },
}
/// Streaming reader that yields the film's positions in order without touching the live solve.
pub struct FilmReader {
    folder: PathBuf, plan: Plan, kernel: Arc<Kernel>, twists: Option<Twists>,
    reader: Option<BufReader<File>>, seek_file: Option<File>, file_pos: u64, frames: u64, hasher: Sha256,
    current: Option<Snapshot>, jumbled: Option<Derived>, exit_point: Option<(u64, Derived, Value, WordDigest)>,
    jumble_journal: WordDigest, head: u64, emitted_start: bool, emitted_count: usize, sched_idx: usize,
    accum_turns: u64, active: Option<ActiveStep>, stopped: bool,
}
/// Opens a streaming [`FilmReader`] bound to `plan`'s immutable prefix.
pub fn open(folder: &Path, plan: Plan, kernel: Arc<Kernel>, menu: Option<JumbleMenu>) -> Result<FilmReader, Error> {
    let OpenedGenesis { reader, pos, hasher, initial, twists, .. } = open_genesis(folder, &plan.prefix, &kernel, menu)?;
    let seek_file = (!plan.needed_offsets.is_empty() || !plan.witness_links.is_empty())
        .then(|| File::open(folder.join("journal")).map_err(|_| recovery("cannot open journal for seek"))).transpose()?;
    Ok(FilmReader {
        folder: folder.to_path_buf(), plan, kernel, twists, reader: Some(reader), seek_file, file_pos: pos,
        frames: 1, hasher, current: Some(initial), jumbled: None, exit_point: None,
        jumble_journal: WordDigest::of(&[]), head: 0, emitted_start: false, emitted_count: 0,
        sched_idx: 0, accum_turns: 0, active: None, stopped: false,
    })
}
fn replay_twists(ctx: &Context, tx: &Transaction, invert: bool) -> Result<Vec<Twist>, Error> {
    let mut word: Vec<Twist> = if tx.kind == TransactionKind::JumbleMove {
        vec![rotation::replay(ctx, tx.rotation.as_ref().ok_or_else(|| recovery("no rotation"))?).map_err(|_| recovery("rotation replay failed"))?]
    } else { tx.rotations.iter().map(|r| rotation::replay(ctx, r).map_err(|_| recovery("rotation replay failed"))).collect::<Result<_, _>>()? };
    if invert { word = word.into_iter().rev().map(|tw| Twist::new(ctx, tw.grip, transpose(&tw.matrix)).map_err(|_| recovery("inverse twist failed"))).collect::<Result<_, _>>()?; }
    Ok(word)
}

impl FilmReader {
    /// Current retained memory counters for this reader.
    pub fn memory_usage(&self) -> MemoryUsage {
        MemoryUsage {
            snapshots: usize::from(self.current.is_some()), pose_states: usize::from(self.jumbled.is_some()) + usize::from(self.exit_point.is_some()),
            scheduled_entries: self.plan.schedule.len(), note_entries: self.plan.notes.len(),
            turn_chunk_cap: STOP_TURN_LIMIT, buffered_positions: 0, offset_entries: self.plan.needed_offsets.len() + self.plan.witness_links.len(),
        }
    }
    fn close(&mut self) {
        self.stopped = true; self.reader = None; self.seek_file = None;
        self.current = None; self.jumbled = None; self.exit_point = None; self.active = None;
    }
    fn make_pos(&mut self, entry: u64, turn_in_entry: u64, turns: u64, digest: String, state: PositionState, in_jumble: bool, still: bool) -> Position {
        let film_time = film_time_of(self.emitted_count); self.emitted_count += 1;
        let solve_time = if entry == 0 { SolveTime::Unknown } else { self.plan.notes.get(&entry).map_or(SolveTime::Unknown, |u| SolveTime::Recorded(u.clone())) };
        Position { entry, turn_in_entry, turns, digest, state, in_jumble, still, film_time, solve_time }
    }
    fn emit_labels(&mut self, order: u64, state: Snapshot) -> Position {
        let (turns, dig) = (std::mem::take(&mut self.accum_turns), state.digest().to_owned());
        self.make_pos(order, 0, turns, dig, PositionState::Labels(state), false, false)
    }
    fn emit_jumble_entry(&mut self, order: u64, pre: Snapshot, d: Derived, scheduled: Option<ScheduledEntry>) -> Option<Position> {
        let (s, turns) = (scheduled?, std::mem::take(&mut self.accum_turns));
        if s.still { let dig = pre.digest().to_owned(); return Some(self.make_pos(order, 0, turns, dig, PositionState::Labels(pre), true, true)); }
        let dig = d.digest(&self.twists.as_ref().expect("twists").context);
        Some(self.make_pos(order, 0, turns, dig, PositionState::Poses(Box::new(d)), true, false))
    }

    fn enter_jumble(&mut self) -> Result<Derived, Error> {
        let twists = self.twists.as_ref().ok_or_else(|| recovery("crossing needs pinned menu"))?;
        let cur_digest = self.current.as_ref().expect("snapshot").digest().to_owned();
        let (mut chain, mut node, mut root_exit) = (Vec::new(), self.head, None);
        while node != 0 {
            if self.exit_point.as_ref().is_some_and(|(e, ..)| *e == node) { root_exit = Some(node); break; }
            let &(parent, off) = self.plan.witness_links.get(&node).ok_or_else(|| recovery("missing witness link"))?;
            chain.push(off); node = parent;
        }
        let sf = self.seek_file.as_mut().ok_or_else(|| recovery("seek file closed"))?;
        let mut letters = Vec::new();
        for off in chain.into_iter().rev() {
            let tx = parse_action_tx(&self.folder, &read_frame_at(sf, off, self.plan.prefix.bytes)?)?;
            letters.extend(self.kernel.letters(&self.kernel.recipe(&tx.recipe)?)?);
        }
        let prims: Vec<Twist> = letters.iter().map(|&l| levels::primitive(&twists.context, i64::from(l))).collect::<Result<_, _>>().map_err(|_| recovery("primitive failed"))?;
        let entry = match root_exit {
            Some(exit_ord) => {
                let (_, root_d, exit_rec, exit_j) = self.exit_point.as_ref().expect("exit point");
                let mut jd = exit_j.clone(); jd.extend(&prims); self.jumble_journal = jd;
                jumble::replay_from_exit(twists, root_d, exit_rec, &format!("e{exit_ord}"), &letters, &cur_digest)?
            }
            None => { self.jumble_journal = WordDigest::of(&prims); jumble::replay_from_solved(twists, &letters, &cur_digest)? }
        };
        Ok(entry.derived)
    }
    fn finish_exit(&mut self, post: &str, save_as: Option<(u64, Value)>) -> Result<Snapshot, Error> {
        let twists = self.twists.as_ref().ok_or_else(|| recovery("exit needs pinned menu"))?;
        let cur = self.jumbled.take().ok_or_else(|| recovery("exit without Jumble on"))?;
        let levels::Partial::Total(labels) = levels::labels(&twists.context, cur.state()).map_err(|_| recovery("exit label read failed"))? else { return Err(recovery("exit labels not total")); };
        let state = self.kernel.state_from_labels(labels.labels).filter(|s| s.digest() == post).ok_or_else(|| recovery("exit digest diverged"))?;
        if let Some((ord, rec)) = save_as { self.exit_point = Some((ord, cur, rec, self.jumble_journal.clone())); }
        self.current = Some(state.clone());
        Ok(state)
    }
    fn apply_pose_range(&mut self, twists: &[Twist], mut cur: usize, end_all: usize, stop: &mut dyn FnMut() -> bool) -> Result<Derived, Error> {
        let mut d = self.jumbled.as_ref().ok_or_else(|| recovery("expected Jumble on"))?.clone();
        while cur < end_all {
            if stop() { return Err(stopped()); }
            let end = (cur + STOP_TURN_LIMIT).min(end_all);
            let ctx = &self.twists.as_ref().ok_or_else(|| recovery("no pinned menu"))?.context;
            let id = d.identity().clone();
            match levels::derive_flat(ctx, Base::Derived(&d), &id, &twists[cur..end], ProtectionMode::Net, &[]).map_err(|_| recovery("jumble error"))? {
                Ok(JDerivation::Derived(next)) => { self.jumble_journal.extend(&twists[cur..end]); d = next; }
                _ => return Err(recovery("jumble derivation refused during film")),
            }
            cur = end;
        }
        self.jumbled = Some(d.clone());
        Ok(d)
    }
    fn step_full_turns(&mut self, cursor: &mut RecipeCursor, mut count: u64, stop: &mut dyn FnMut() -> bool) -> Result<Snapshot, Error> {
        let mut replay = self.kernel.replay(self.current.as_ref().expect("snapshot"), &ProtectedSet::none())?;
        let mut chunk = Vec::with_capacity(STOP_TURN_LIMIT.min(count as usize));
        while count > 0 {
            if stop() { return Err(stopped()); }
            let take = (count as usize).min(STOP_TURN_LIMIT);
            cursor.take_chunk(&self.kernel, take, &mut chunk)?;
            replay.push(&chunk)?;
            count -= take as u64;
        }
        match replay.finish() {
            Derivation::Derived(d) => { self.current = Some(d.state.clone()); Ok(d.state) }
            Derivation::Refused(r) => Err(r.refusal.into()),
        }
    }
    fn advance_active(&mut self, stop: &mut dyn FnMut() -> bool) -> Result<Option<Position>, Error> {
        let Some(mut active) = self.active.take() else { return Ok(None) };
        match &mut active {
            ActiveStep::Full { order, post, cursor, done, total, targets } => {
                if let Some(t) = targets.pop_front() {
                    let (delta, st) = (t - *done, self.step_full_turns(cursor, t - *done, stop)?); *done = t;
                    if *done == *total && st.digest() != post.as_str() { return Err(recovery("state digest diverged")); }
                    let (turns, dig) = (std::mem::take(&mut self.accum_turns) + delta, st.digest().to_owned());
                    let pos = self.make_pos(*order, *done, turns, dig, PositionState::Labels(st), false, false);
                    if *done < *total || !targets.is_empty() { self.active = Some(active); }
                    return Ok(Some(pos));
                }
                if *done < *total {
                    let rem = *total - *done;
                    if self.step_full_turns(cursor, rem, stop)?.digest() != post.as_str() { return Err(recovery("state digest diverged")); }
                    self.accum_turns += rem;
                }
            }
            ActiveStep::Poses { order, post, twists, done, targets } => {
                let ctx = Arc::clone(&self.twists.as_ref().expect("twists").context);
                if let Some(t) = targets.pop_front() {
                    let (tu, d) = (t as usize, self.apply_pose_range(twists, *done, t as usize, stop)?);
                    let delta = (tu - *done) as u64; *done = tu;
                    let (turns, dig) = (std::mem::take(&mut self.accum_turns) + delta, d.digest(&ctx));
                    if *done == twists.len() && dig != post.as_str() { return Err(recovery("pose digest diverged")); }
                    let pos = self.make_pos(*order, *done as u64, turns, dig, PositionState::Poses(Box::new(d)), true, false);
                    if *done < twists.len() || !targets.is_empty() { self.active = Some(active); }
                    return Ok(Some(pos));
                }
                if *done < twists.len() { let _ = self.apply_pose_range(twists, *done, twists.len(), stop)?; self.accum_turns += (twists.len() - *done) as u64; }
            }
        }
        Ok(None)
    }

    fn next_inner(&mut self, stop: &mut dyn FnMut() -> bool) -> Result<Option<Position>, Error> {
        if self.stopped { return Ok(None); }
        if !self.emitted_start {
            if stop() { return Err(stopped()); }
            self.emitted_start = true;
            let start = self.current.as_ref().expect("start").clone();
            return Ok(Some(self.emit_labels(0, start)));
        }
        loop {
            if let Some(pos) = self.advance_active(stop)? { return Ok(Some(pos)); }
            if self.sched_idx >= self.plan.schedule.len() && (self.plan.target == 0 || self.file_pos >= self.plan.prefix.bytes) { self.close(); return Ok(None); }
            if stop() { return Err(stopped()); }
            let Some(frame) = (match self.reader.as_mut() {
                Some(r) => read_frame(r, &mut self.file_pos, self.plan.prefix.bytes, self.frames, &mut self.hasher)?,
                None => return Ok(None),
            }) else {
                if self.file_pos != self.plan.prefix.bytes || hex(&self.hasher.clone().finish()) != self.plan.prefix.digest { return Err(recovery("prefix digest changed")); }
                self.close(); return Ok(None);
            };
            self.frames += 1;
            if frame.value.get("record").and_then(Value::as_str) != Some("command_action") { continue; }
            let tx = parse_action_tx(&self.folder, &frame.value)?;
            if tx.order > self.plan.target { if self.sched_idx >= self.plan.schedule.len() { self.close(); return Ok(None); } continue; }
            let scheduled = self.plan.schedule.get(self.sched_idx).filter(|s| s.order == tx.order).cloned();
            if scheduled.is_some() { self.sched_idx += 1; }
            let (kind, invert, src_tx, new_head) = match tx.kind {
                TransactionKind::Undo | TransactionKind::Redo => {
                    let tgt = tx.target.unwrap_or(0);
                    let Some(&off) = self.plan.needed_offsets.get(&tgt) else { continue };
                    let sf = self.seek_file.as_mut().ok_or_else(|| recovery("seek file closed"))?;
                    let orig = parse_action_tx(&self.folder, &read_frame_at(sf, off, self.plan.prefix.bytes)?)?;
                    let is_undo = tx.kind == TransactionKind::Undo;
                    (orig.kind, is_undo, orig, if is_undo { head_order(&tx) } else { tgt })
                }
                k => (k, false, tx.clone(), tx.order),
            };
            let prev_head = self.head;
            self.head = new_head;
            match (kind, invert) {
                (TransactionKind::Commit, inv) => {
                    let recipe = self.kernel.recipe(&src_tx.recipe)?;
                    let total = recipe.primitive_count() as u64;
                    let targets = scheduled.map(|s| turn_targets(total, s.slots)).unwrap_or_default();
                    self.active = Some(ActiveStep::Full { order: tx.order, post: tx.post.clone(), cursor: RecipeCursor::new(recipe, inv), done: 0, total, targets });
                }
                (TransactionKind::JumbleMove | TransactionKind::JumbleWord, inv) => {
                    let ctx = Arc::clone(&self.twists.as_ref().expect("twists").context);
                    let word = replay_twists(&ctx, &src_tx, inv)?;
                    let targets = scheduled.map(|s| turn_targets(word.len() as u64, s.slots)).unwrap_or_default();
                    self.active = Some(ActiveStep::Poses { order: tx.order, post: tx.post.clone(), twists: word, done: 0, targets });
                }
                (TransactionKind::Crossing, false) => {
                    let pre = self.current.as_ref().expect("snap").clone();
                    self.head = prev_head;
                    let d = self.enter_jumble()?;
                    self.head = new_head;
                    if d.digest(&self.twists.as_ref().expect("twists").context) != tx.post { return Err(recovery("crossing digest diverged")); }
                    self.jumbled = Some(d.clone());
                    if let Some(pos) = self.emit_jumble_entry(tx.order, pre, d, scheduled) { return Ok(Some(pos)); }
                }
                (TransactionKind::Crossing, true) => {
                    self.jumbled = None;
                    if scheduled.is_some() { let st = self.current.as_ref().expect("snap").clone(); return Ok(Some(self.emit_labels(tx.order, st))); }
                }
                (TransactionKind::Exit, false) => {
                    let save = (tx.kind == TransactionKind::Exit).then(|| Ok::<_, Error>((tx.order, tx.crossing.clone().ok_or_else(|| recovery("missing exit"))?))).transpose()?;
                    let st = self.finish_exit(&tx.post, save)?;
                    if scheduled.is_some() { return Ok(Some(self.emit_labels(tx.order, st))); }
                }
                (TransactionKind::Exit, true) => {
                    let pre = self.current.as_ref().expect("snap").clone();
                    let (_, poses, _, jd) = self.exit_point.clone().ok_or_else(|| recovery("no exit point"))?;
                    self.jumbled = Some(poses.clone()); self.jumble_journal = jd;
                    if let Some(pos) = self.emit_jumble_entry(tx.order, pre, poses, scheduled) { return Ok(Some(pos)); }
                }
                _ => {}
            }
        }
    }

    /// Yields the next position of the film, or `None` after the end or a stop.
    pub fn next_position(&mut self, stop: &mut dyn FnMut() -> bool) -> Option<Result<Position, Error>> {
        if self.stopped { return None; }
        match self.next_inner(stop) { Ok(Some(p)) => Some(Ok(p)), Ok(None) => { self.close(); None } Err(e) => { self.close(); Some(Err(e)) } }
    }
}
