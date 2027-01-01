//! K2 past pane: ABI 12 reference binding, off-thread bundle builds, bounded uploads and record panes.
//! Never blocks the frame thread on bundle builds, replay, or Open mutex; holds at most two GPU slots per
//! film (one shown, one next) and at most two bundles plus one waiting job in memory.
//!
//! ## A click in the picture of an earlier state
//!
//! [`m6h_pick_record_request`] asks about a point of the newest submitted frame, and [`m6h_pick_record_poll`] says what
//! stood there: `{"state", "slot", "entry", "digest", "hit", "sticker", "view", "position", "piece", "place", "at",
//! "stood"}`.
//!
//! - `view` and `position` name the picture that this frame drew, and `entry` its step, wherever the film went since.
//! - `sticker` is the sticker under the point, by its home slot, and `piece` its piece. `at` is the slot where the sticker
//!   was after that step, and `place` the position of that slot; both are null for a piece off the lattice, and `stood` is
//!   the piece's entry as [`crate::place`] gives it, in that step's state. The present state is never read.
//! - In such a picture the core's ID pass numbers the drawn slots themselves. With Jumble off that is the place under the
//!   point, and which sticker was there is read from the step's labels. With Jumble on each slot is drawn where its piece's
//!   pose takes it, so the number is the sticker.
//! - `state` is `"stale"`, and nothing is named, when the picture went away before the answer. A frame whose picture went
//!   away already takes no click.
use std::collections::{BTreeMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex};
use std::{ffi::c_void, mem::size_of, ptr, thread::JoinHandle, time::Instant};
use c600_display::pick::FrameStamp;
use c600_display::plan::{Mode, PosedInput, RevisionRef};
use c600_display::produce::{full_set, GeometryInput};
use c600_display::validate::{validate_engine_bundle, BoundArray, EngineBundle};
use c600_display::{array::Array, host::Backend, jumble as display_jumble};
use c600_jumble::{state::Pose, Context as Exact};
use c600_kernel::json::{self, Value};
use c600_kernel::IdentityBlock;
use c600_render::abi::{Sa2Pane, Sa2PickRow, Sa2ReferenceRow, MAX_POSES, PANE_ANTIPODE, PICK_PENDING, PICK_READY, PIECES, SLOTS};
use c600_render::{backend::PickTicket, RenderBackend};
use c600_render_ffi::{DllCore, ReferenceFunctions};
use crate::evidence;
use crate::films::{Drawn, Film, Recipe};
use crate::further_views::Open;
use crate::services::text;
use crate::{host_error, utf8, with_host, Failure, Pane, ShellHost, M6H_E_HOST, M6H_E_INVALID_ARGUMENT, M6H_E_UNAVAILABLE, M6H_PANES_MAX};

pub(crate) const UNBOUND: &str = "This build cannot draw an earlier state.";
const SUBMITTED_LIMIT: usize = 1024;
const PENDING_DRAWN_LIMIT: usize = 16;
/// The most clicks that wait for their answer. Each keeps its picture's state.
const CLICKS: usize = 4;

pub type PastWatch = Arc<dyn Fn() + Send + Sync>;

#[derive(Clone, Copy, Debug, Default)]
pub struct PastStats {
    pub slots_held: usize, pub bundle_bytes: usize, pub gpu_bytes: usize,
    pub last_build_ns: u64, pub last_upload_ns: u64, pub builds: u64,
    pub peak_jobs: usize, pub peak_bundles: usize, pub peak_queued_bytes: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Key {
    pub film_id: u64, pub position: u64, pub entry: u64,
    /// Whether the picture is the state after the whole action `entry`, and not one inside its turns.
    pub whole: bool,
}
/// The state of a picture, with which a click in it is answered.
pub(crate) enum Stood { Labels(Arc<[i32]>), Poses(Arc<[i32]>, Arc<[Pose]>, Arc<Exact>) }
/// What the newest submitted frame drew in the record panes: its frame, the slot, and the picture with its state.
#[derive(Clone)]
struct Seen { frame: u64, handle: u64, stamp: Stamp, stood: Arc<Stood> }
struct Click { view: String, seen: Seen, hit: Option<(Sa2PickRow, Sa2ReferenceRow)> }
#[derive(Clone, Debug)]
pub(crate) struct Stamp { key: Key, digest: String, raw: [u8; 32] }
impl Stamp {
    fn named(&self) -> Option<evidence::Earlier> {
        let Key { film_id, position, entry, whole } = self.key;
        whole.then_some((film_id, position, entry, self.raw))
    }
}
pub(crate) struct Job { pub key: Key, pub recipe: Recipe, pub exact: Option<Arc<Exact>> }
pub(crate) struct Built { stamp: Stamp, stood: Arc<Stood>, pub bundle: EngineBundle, bundle_bytes: usize, gpu_bytes: usize, build_ns: u64 }
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Phase { Uploaded, Submitted, Shown }
struct Slot { handle: u64, stamp: Stamp, stood: Arc<Stood>, phase: Phase, gpu_bytes: usize }

/// Single owner of both GPU reference slots: at most one `shown` and one `next`.
#[derive(Default)]
struct Slots { shown: Option<Slot>, next: Option<Slot> }
impl Slots {
    fn has(&self, key: &Key) -> bool { self.next.as_ref().is_some_and(|s| &s.stamp.key == key) || self.shown.as_ref().is_some_and(|s| &s.stamp.key == key) }
    fn active(&self, wanted: Option<&Key>) -> Option<&Slot> {
        wanted.and_then(|k| self.next.as_ref().filter(|s| &s.stamp.key == k).or_else(|| self.shown.as_ref().filter(|s| &s.stamp.key == k)))
            .or(self.next.as_ref().or(self.shown.as_ref()))
    }
    fn find(&self, handle: u64) -> Option<&Slot> {
        self.next.as_ref().filter(|s| s.handle == handle).or_else(|| self.shown.as_ref().filter(|s| s.handle == handle))
    }
    fn mark_submitted(&mut self, handle: u64) {
        if let Some(s) = self.next.as_mut().filter(|s| s.handle == handle && s.phase == Phase::Uploaded) { s.phase = Phase::Submitted; }
    }
    fn install_uploaded(&mut self, slot: Slot, backend: &mut RenderBackend<DllCore>) {
        if let Some(old) = self.next.replace(slot) { let _ = backend.retire_reference(old.handle); }
    }
    fn drop_unwanted_next(&mut self, wanted: &Key, backend: &mut RenderBackend<DllCore>) {
        if self.shown.as_ref().is_some_and(|s| &s.stamp.key == wanted) && self.next.as_ref().is_some_and(|s| &s.stamp.key != wanted) {
            if let Some(old) = self.next.take() { let _ = backend.retire_reference(old.handle); }
        }
    }
    /// Only the slot this confirmed frame drew becomes `Shown`, and only then retires the older slot.
    /// A late confirmation of a no-longer-wanted slot never retires the slot that is wanted.
    fn confirm(&mut self, handle: u64, wanted: Option<&Key>, backend: &mut RenderBackend<DllCore>) {
        if self.next.as_ref().is_some_and(|s| s.handle == handle) {
            let mut slot = self.next.take().unwrap();
            let keep_shown = self.shown.as_ref().is_some_and(|s| wanted == Some(&s.stamp.key)) && wanted != Some(&slot.stamp.key);
            if keep_shown {
                let _ = backend.retire_reference(slot.handle);
            } else {
                slot.phase = Phase::Shown;
                if let Some(old) = self.shown.replace(slot).filter(|o| o.handle != handle) { let _ = backend.retire_reference(old.handle); }
            }
        } else if let Some(s) = self.shown.as_mut().filter(|s| s.handle == handle) {
            s.phase = Phase::Shown;
        }
    }
    fn retire_all(&mut self, backend: &mut RenderBackend<DllCore>) {
        for s in [self.next.take(), self.shown.take()].into_iter().flatten() { let _ = backend.retire_reference(s.handle); }
    }
    fn drop_all(&mut self) { (self.next, self.shown) = (None, None); }
    fn any(&self) -> bool { self.next.is_some() || self.shown.is_some() }
    fn count(&self) -> usize { usize::from(self.shown.is_some()) + usize::from(self.next.is_some()) }
    fn gpu_bytes(&self) -> usize { self.shown.as_ref().map_or(0, |s| s.gpu_bytes) + self.next.as_ref().map_or(0, |s| s.gpu_bytes) }
}

struct FramePast { sequence: u64, frame_id: u64, drawn: Option<(u32, u64, Stamp)>, ref_rects: Vec<Sa2Pane> }
struct PendingDrawn { stamp: FrameStamp, verified: Option<Stamp> }

#[derive(Default)]
struct Mailbox {
    pending: Option<Job>, building: Option<Key>, finished: Option<Built>, failed: Option<Key>, closed: bool,
    builds: u64, last_build_ns: u64, last_bundle_bytes: usize,
    peak_jobs: usize, peak_bundles: usize, peak_queued_bytes: usize,
}
impl Mailbox {
    fn note_peak(&mut self) {
        self.peak_jobs = self.peak_jobs.max(usize::from(self.pending.is_some()));
        self.peak_bundles = self.peak_bundles.max(usize::from(self.finished.is_some()) + usize::from(self.building.is_some()));
        let bytes = self.pending.as_ref().map_or(0, |j| j.recipe.owned_bytes()) + self.finished.as_ref().map_or(0, |b| b.bundle_bytes);
        self.peak_queued_bytes = self.peak_queued_bytes.max(bytes);
    }
    fn on_way(&self, key: &Key) -> bool {
        self.pending.as_ref().is_some_and(|j| &j.key == key)
            || self.building.as_ref() == Some(key)
            || self.finished.as_ref().is_some_and(|b| &b.stamp.key == key)
    }
}

struct Worker { shared: Arc<(Mutex<Mailbox>, Condvar)>, thread: Option<JoinHandle<()>> }
impl Worker {
    fn start(geometry: &GeometryInput, assets: PathBuf, watch: Arc<Mutex<Option<PastWatch>>>) -> Option<Self> {
        let shared = Arc::new((Mutex::new(Mailbox::default()), Condvar::new()));
        let worker_shared = shared.clone();
        let (identity, full) = (geometry.identity.clone(), Array::u8s(vec![SLOTS as u64], &full_set()));
        let thread = std::thread::Builder::new().name("c600-past-bundle".into()).spawn(move || {
            let (lock, wake) = &*worker_shared;
            let mut cached: Option<Arc<Exact>> = None;
            // The newest picture of a tape, from which the next one is often near.
            let mut last = None;
            loop {
                let mut job = {
                    let mut m = lock.lock().unwrap();
                    while m.pending.is_none() && !m.closed { m = wake.wait(m).unwrap(); }
                    if m.closed { return; }
                    let job = m.pending.take().unwrap();
                    m.building = Some(job.key.clone()); m.note_peak(); job
                };
                if let Some(hook) = watch.lock().unwrap().clone() { hook(); }
                {
                    let mut m = lock.lock().unwrap();
                    if m.closed { m.building = None; return; }
                    if let Some(newer) = m.pending.take() { job = newer; m.building = Some(job.key.clone()); m.note_peak(); }
                }
                if job.exact.is_none() && job.recipe.has_poses() {
                    if cached.is_none() { cached = crate::preload::load_exact(&assets).ok(); }
                    job.exact = cached.clone();
                }
                if let Some((moment, labels)) = &last { job.recipe.go_from(moment, labels); }
                let (key, moment) = (job.key.clone(), job.recipe.moment());
                let result = build_bundle(&identity, &full, job);
                last = match result.as_ref().map(|built| &*built.stood) {
                    Ok(Stood::Labels(labels)) => moment.map(|moment| (moment, labels.clone())),
                    _ => None,
                };
                let mut m = lock.lock().unwrap();
                m.building = None;
                match result {
                    Ok(built) => {
                        (m.builds, m.last_build_ns, m.last_bundle_bytes) = (m.builds + 1, built.build_ns, built.bundle_bytes);
                        if m.pending.is_none() && !m.closed { m.finished = Some(built); m.note_peak(); }
                    }
                    Err(_) => m.failed = Some(key),
                }
            }
        }).ok()?;
        Some(Self { shared, thread: Some(thread) })
    }
    fn submit(&self, job: Job) {
        let (lock, wake) = &*self.shared;
        let mut m = lock.lock().unwrap();
        if m.finished.as_ref().is_some_and(|b| b.stamp.key != job.key) { m.finished = None; }
        m.pending = Some(job); m.note_peak(); wake.notify_one();
    }
    fn clear_except(&self, keep: Option<&Key>) {
        let mut m = self.shared.0.lock().unwrap();
        if keep.is_none_or(|k| m.pending.as_ref().is_some_and(|j| &j.key != k)) { m.pending = None; }
        if keep.is_none_or(|k| m.finished.as_ref().is_some_and(|b| &b.stamp.key != k)) { m.finished = None; }
    }
    fn on_way(&self, key: &Key) -> bool { self.shared.0.lock().unwrap().on_way(key) }
    fn take_failed(&self) -> Option<Key> { self.shared.0.lock().unwrap().failed.take() }
    fn take_finished(&self) -> Option<Built> { self.shared.0.lock().unwrap().finished.take() }
    fn restore_finished(&self, built: Built) {
        let mut m = self.shared.0.lock().unwrap();
        if m.finished.is_none() && m.pending.is_none() && !m.closed { m.finished = Some(built); m.note_peak(); }
    }
}
impl Drop for Worker {
    fn drop(&mut self) {
        { let (lock, wake) = &*self.shared; let mut m = lock.lock().unwrap(); (m.closed, m.pending, m.finished) = (true, None, None); wake.notify_all(); }
        if let Some(t) = self.thread.take() { let _ = t.join(); }
    }
}

fn in_rect(r: &Sa2Pane, x: u32, y: u32) -> bool {
    (0..i64::from(r.width)).contains(&(i64::from(x) - i64::from(r.x)))
        && (0..i64::from(r.height)).contains(&(i64::from(y) - i64::from(r.y)))
}

#[derive(Default)]
pub(crate) struct Past {
    pub(crate) bound: bool,
    pub(crate) panes: [Option<String>; M6H_PANES_MAX as usize],
    pub(crate) exact: Option<Arc<Exact>>,
    worker: Option<Worker>, watch: Arc<Mutex<Option<PastWatch>>>,
    active_film: Option<(u64, String)>, wanted: Option<Key>,
    slots: Slots, submitted: VecDeque<FramePast>, confirmed_ref_rects: Vec<Sa2Pane>,
    pending_drawn: VecDeque<PendingDrawn>, seen: Option<Seen>, /// The clicks that wait for their answer; `None` for one whose picture went away.
    picks: BTreeMap<u64, Option<Click>>, last_upload_ns: u64,
    /// What the tests have as the time of a replay.
    pub(crate) now: Option<Instant>,
}

impl Past {
    pub(crate) fn time(&self) -> Instant { self.now.unwrap_or_else(Instant::now) }
    /// Whether the picture that `film` stands at was in a frame; none while no pane shows the film.
    pub(crate) fn stands(&self, film: &Film) -> Option<bool> {
        let key = film.key().filter(|_| self.bound && self.has_pane(&film.view))?;
        let held = [&self.slots.next, &self.slots.shown].into_iter().flatten().find(|slot| slot.stamp.key == key);
        Some(held.is_some_and(|slot| slot.phase != Phase::Uploaded))
    }
    fn has_pane(&self, view: &str) -> bool { self.panes.iter().any(|p| p.as_deref() == Some(view)) }
    pub(crate) fn active_slot_for(&self, view: &str) -> Option<u64> {
        self.active_film.as_ref().filter(|(_, v)| v == view)?;
        self.slots.active(self.wanted.as_ref()).map(|s| s.handle)
    }
    pub(crate) fn blocks_live_pick(&self, x: u32, y: u32) -> bool {
        self.confirmed_ref_rects.iter().any(|r| in_rect(r, x, y))
            || self.submitted.iter().any(|f| f.ref_rects.iter().any(|r| in_rect(r, x, y)))
    }
    pub(crate) fn retire_all(&mut self, backend: &mut RenderBackend<DllCore>) {
        self.slots.retire_all(backend);
        if let Some(w) = &self.worker { w.clear_except(None); }
        (self.wanted, self.active_film, self.seen) = (None, None, None);
        self.picks.values_mut().for_each(|click| *click = None);
    }
    pub(crate) fn clear_pane(&mut self, pane: u32, backend: &mut RenderBackend<DllCore>) {
        if let Some(view) = self.panes.get_mut(pane as usize).and_then(Option::take) {
            if !self.has_pane(&view) && self.active_film.as_ref().is_some_and(|(_, v)| v == &view) { self.retire_all(backend); }
        }
    }
    pub(crate) fn on_device_lost(&mut self) {
        self.slots.drop_all();
        if let Some(w) = &self.worker { w.clear_except(None); }
        (self.wanted, self.active_film, self.seen) = (None, None, None);
        self.submitted.clear(); self.confirmed_ref_rects.clear(); self.pending_drawn.clear(); self.picks.clear();
    }
    pub(crate) fn on_session_end(&mut self, backend: &mut RenderBackend<DllCore>) {
        self.retire_all(backend);
        self.submitted.clear(); self.confirmed_ref_rects.clear(); self.pending_drawn.clear(); self.picks.clear(); self.exact = None;
    }
    fn ensure_wanted(&mut self, geometry: &GeometryInput, assets: &Path, key: Key, recipe: Recipe, backend: &mut RenderBackend<DllCore>) {
        self.wanted = Some(key.clone());
        if self.slots.has(&key) {
            self.slots.drop_unwanted_next(&key, backend);
            if let Some(w) = &self.worker { w.clear_except(Some(&key)); }
            return;
        }
        if self.worker.as_ref().is_some_and(|w| w.on_way(&key)) { return; }
        if self.worker.is_none() { self.worker = Worker::start(geometry, assets.to_path_buf(), self.watch.clone()); }
        if let Some(w) = &self.worker { w.submit(Job { key, recipe, exact: self.exact.clone() }); }
    }
    fn upload_one(&mut self, backend: &mut RenderBackend<DllCore>) {
        let Some(built) = self.worker.as_ref().and_then(Worker::take_finished) else { return };
        if self.wanted.as_ref() != Some(&built.stamp.key) || self.slots.has(&built.stamp.key) { return; }
        let started = Instant::now();
        match backend.upload_reference(&built.bundle) {
            Ok(handle) => {
                self.last_upload_ns = started.elapsed().as_nanos() as u64;
                self.slots.install_uploaded(Slot { handle, stamp: built.stamp, stood: built.stood, phase: Phase::Uploaded, gpu_bytes: built.gpu_bytes }, backend);
            }
            Err(_) if backend.describe_backend().is_ok() => if let Some(w) = &self.worker { w.restore_finished(built); },
            Err(_) => self.on_device_lost(),
        }
    }
    pub(crate) fn record_submitted(&mut self, sequence: u64, frame_id: u64, drawn: &[Pane], references: &[Pane]) {
        let mut active = None;
        self.seen = None;
        for (i, p) in drawn.iter().enumerate().filter(|(_, p)| p.reference != 0) {
            self.slots.mark_submitted(p.reference);
            if active.is_none() {
                let Some(s) = self.slots.find(p.reference) else { continue };
                self.seen = Some(Seen { frame: frame_id, handle: s.handle, stamp: s.stamp.clone(), stood: s.stood.clone() });
                active = Some((i as u32, s.handle, s.stamp.clone()));
            }
        }
        self.submitted.push_back(FramePast { sequence, frame_id, drawn: active, ref_rects: references.iter().map(Pane::rect).collect() });
        while self.submitted.len() > SUBMITTED_LIMIT { self.submitted.pop_front(); }
    }
    /// The earlier state in the newest submitted frame, as far as the record can name it: by its action and the digest that
    /// the journal has of that. A picture inside the turns of an action has no such name.
    pub(crate) fn submitted_state(&self) -> Option<evidence::Earlier> {
        self.submitted.back()?.drawn.as_ref().and_then(|(_, _, s)| s.named())
    }
    pub(crate) fn flush_drawn(&mut self, open: &mut Open, recorded: &mut evidence::Host) {
        while let Some(item) = self.pending_drawn.pop_front() {
            let Some(film) = open.film.as_mut() else { continue };
            match item.verified.filter(|s| s.key.film_id == film.id) {
                Some(s) => {
                    let named = s.named();
                    let new = film.set_drawn(Some(Drawn { position: s.key.position, entry: s.key.entry, digest: s.digest }));
                    if let Some(state) = named.filter(|_| new) { recorded.past(&item.stamp, state); }
                }
                None => { film.set_drawn(None); }
            }
        }
    }
}

fn hex32(text: &str) -> Option<[u8; 32]> {
    let b = text.as_bytes();
    if b.len() != 64 { return None; }
    let mut out = [0u8; 32];
    for (o, p) in out.iter_mut().zip(b.chunks_exact(2)) { *o = ((p[0] as char).to_digit(16)? * 16 + (p[1] as char).to_digit(16)?) as u8; }
    Some(out)
}
fn pose_digest(exact: &Exact, pose_ids: &[i32], poses: &[Pose]) -> Result<(String, [u8; 32]), String> {
    let mut groups: Vec<Vec<i32>> = vec![Vec::new(); poses.len()];
    for (piece, &pid) in pose_ids.iter().enumerate() {
        let idx = usize::try_from(pid).ok().filter(|&i| i < poses.len()).ok_or("pose index out of range")?;
        if poses[idx] != Pose::K(0) { groups[idx].push(piece as i32); }
    }
    let mut by_key: BTreeMap<String, Vec<i32>> = BTreeMap::new();
    for (idx, m) in groups.into_iter().enumerate().filter(|(_, m)| !m.is_empty()) {
        let key = match &poses[idx] { Pose::K(k) => exact.kplus.text(*k, &exact.model).to_owned(), Pose::M(mat) => c600_jumble::q5::matrix_spaced(mat) };
        by_key.entry(key).or_default().extend(m);
    }
    let mut bytes = Vec::new();
    for (key, mut members) in by_key {
        members.sort_unstable();
        bytes.extend_from_slice(key.as_bytes());
        for p in members { bytes.extend_from_slice(&p.to_le_bytes()); }
    }
    let raw = c600_digest::sha256(&bytes);
    Ok((c600_digest::hex(&raw), raw))
}

pub(crate) fn build_bundle(identity: &IdentityBlock, full: &Array, job: Job) -> Result<Built, String> {
    let started = Instant::now();
    let written = job.recipe.written();
    let (values, poses) = job.recipe.materialize().ok_or("no such turns in the record")?;
    let rev = |identity, mode, digest| RevisionRef {
        session: "record".into(), epoch: 1, identity, mode, head: job.key.entry,
        state: job.key.entry, workspace: 1, protection: 0, digest,
    };
    let (bundle, digest, raw, gpu_bytes, stood) = match poses {
        None => {
            if values.len() != SLOTS { return Err("record labels length mismatch".into()); }
            let u32s: Vec<u32> = values.iter()
                .map(|&v| u32::try_from(v).ok().filter(|&u| (u as usize) < SLOTS).ok_or("label out of range"))
                .collect::<Result<_, _>>()?;
            let arr = Array::u32s(vec![SLOTS as u64], &u32s);
            let (digest, raw) = (arr.desc.digest.clone(), hex32(&arr.desc.digest).ok_or("invalid label digest")?);
            if written.is_some_and(|written| written != digest) { return Err("the journal has another state there".into()); }
            let revision = rev(identity.clone(), Mode::JumbleOff, digest.clone());
            let arrays = [("labels", arr), ("visibility", full.clone()), ("interaction", full.clone())]
                .into_iter().map(|(n, array)| BoundArray { name: n.into(), revision: revision.state, array }).collect();
            (EngineBundle { revision, arrays }, digest, raw, (SLOTS * 4).next_multiple_of(65536), Stood::Labels(values))
        }
        Some(poses) => {
            let exact = job.exact.ok_or("missing exact model for posed record")?;
            if values.len() != PIECES || poses.is_empty() || poses.len() > MAX_POSES { return Err("record pose table out of range".into()); }
            let (digest, raw) = pose_digest(&exact, &values, &poses)?;
            let (mut matrices, mut lattice) = (Vec::with_capacity(poses.len() * 16), Vec::with_capacity(poses.len()));
            for (id, pose) in poses.iter().enumerate() {
                lattice.push(pose.kidx().map_or(-1, i32::from));
                let mat = match pose { Pose::K(k) => exact.kplus.matrix(*k, &exact.model), Pose::M(m) => m.as_ref() };
                for entry in mat.iter().flatten() {
                    matrices.push(display_jumble::approximate(entry).ok_or_else(|| format!("non-finite pose {id}"))?);
                }
            }
            let posed = PosedInput {
                pose_index: Array::i32s(vec![PIECES as u64], &values),
                poses: Array::f32s(vec![poses.len() as u64, 4, 4], &matrices),
                pose_lattice: Array::i32s(vec![poses.len() as u64], &lattice),
            };
            let revision = rev(exact.identity(None), Mode::JumbleOn, digest.clone());
            let gpu_bytes = (SLOTS * 4 + PIECES * 4 + poses.len() * 68).next_multiple_of(65536);
            (display_jumble::bundle(&revision, &posed), digest, raw, gpu_bytes, Stood::Poses(values, poses, exact))
        }
    };
    validate_engine_bundle(&bundle).map_err(|e| e.to_string())?;
    let bundle_bytes = bundle.arrays.iter().map(|a| a.array.bytes.len()).sum();
    Ok(Built { stamp: Stamp { key: job.key, digest, raw }, stood: Arc::new(stood), bundle, bundle_bytes, gpu_bytes, build_ns: started.elapsed().as_nanos() as u64 })
}

impl ShellHost {
    #[doc(hidden)]
    pub fn watch_past(&mut self, watch: Option<PastWatch>) { *self.past.watch.lock().unwrap() = watch; }
    #[doc(hidden)]
    pub fn past_stats(&self) -> PastStats {
        let (bundle_bytes, last_build_ns, builds, peak_jobs, peak_bundles, peak_queued_bytes) =
            self.past.worker.as_ref().map_or((0, 0, 0, 0, 0, 0), |w| {
                let m = w.shared.0.lock().unwrap();
                let bb = m.finished.as_ref().map_or(m.last_bundle_bytes, |b| b.bundle_bytes);
                (bb, m.last_build_ns, m.builds, m.peak_jobs, m.peak_bundles, m.peak_queued_bytes)
            });
        PastStats {
            slots_held: self.past.slots.count(), bundle_bytes, gpu_bytes: self.past.slots.gpu_bytes(),
            last_build_ns, last_upload_ns: self.past.last_upload_ns, builds, peak_jobs, peak_bundles, peak_queued_bytes,
        }
    }
    pub(crate) fn sync_past_request(&mut self) {
        let Some(open_arc) = self.further.upgrade() else {
            if self.past.active_film.is_some() || self.past.slots.any() { self.past.retire_all(&mut self.host.backend); }
            return;
        };
        let Ok(mut open) = open_arc.try_lock() else { return };
        self.past.flush_drawn(&mut open, &mut self._recorded);
        if let Some(film) = open.film.as_mut() {
            film.poll();
            if let Some(key) = self.past.worker.as_ref().and_then(Worker::take_failed) { film.break_at(&key); }
            film.tick(self.past.stands(film), self.past.time());
        }
        if !self.past.bound { return; }
        let current = open.film.as_ref().map(|f| (f.id, f.view.clone(), f.key().zip(f.recipe())));
        drop(open);
        match current {
            Some((id, view, picture)) if self.past.has_pane(&view) => {
                if self.past.active_film.as_ref().is_some_and(|(old, _)| *old != id) { self.past.retire_all(&mut self.host.backend); }
                self.past.active_film = Some((id, view));
                if let Some((key, recipe)) = picture {
                    self.past.ensure_wanted(&self.geometry, &self.assets, key, recipe, &mut self.host.backend);
                }
            }
            _ if self.past.active_film.is_some() || self.past.slots.any() => self.past.retire_all(&mut self.host.backend),
            _ => {}
        }
    }
    pub(crate) fn sync_past(&mut self) {
        self.sync_past_request();
        if self.past.bound { self.past.upload_one(&mut self.host.backend); }
    }
    pub(crate) fn confirm_past(&mut self, stamp: &FrameStamp) {
        let mut matched = None;
        while let Some(front) = self.past.submitted.front() {
            if front.sequence < stamp.sequence { self.past.submitted.pop_front(); }
            else if front.sequence == stamp.sequence { matched = self.past.submitted.pop_front(); break; }
            else { break; }
        }
        let Some(frame) = matched else { return };
        self.past.confirmed_ref_rects = frame.ref_rects;
        let verified = frame.drawn.filter(|(idx, slot, st)| {
            self.host.backend.frame_reference(frame.frame_id, *idx).map_or(true, |r| r.slot == *slot && r.digest == st.raw)
        });
        if let Some((_, handle, _)) = &verified { self.past.slots.confirm(*handle, self.past.wanted.as_ref(), &mut self.host.backend); }
        self.past.pending_drawn.push_back(PendingDrawn { stamp: stamp.clone(), verified: verified.map(|(_, _, st)| st) });
        while self.past.pending_drawn.len() > PENDING_DRAWN_LIMIT { self.past.pending_drawn.pop_front(); }
        if let Some(open_arc) = self.further.upgrade() {
            if let Ok(mut open) = open_arc.try_lock() { self.past.flush_drawn(&mut open, &mut self._recorded); }
        }
    }
    fn set_pane_record(&mut self, pane: u32, view: &str) -> Result<(), Failure> {
        if !self.past.bound { return Err((M6H_E_UNAVAILABLE, UNBOUND.to_owned())); }
        let set = self.panes.get_mut(pane as usize).and_then(Option::as_mut)
            .ok_or_else(|| (M6H_E_INVALID_ARGUMENT, "a record needs a set pane".to_owned()))?;
        if view.is_empty() { set.reference = 0; self.past.clear_pane(pane, &mut self.host.backend); return Ok(()); }
        if set.view == crate::OWN {
            return Err((M6H_E_INVALID_ARGUMENT, "your own view shows the live state only".to_owned()));
        }
        if set.style != 0 || set.flags & !PANE_ANTIPODE != 0 {
            return Err((M6H_E_INVALID_ARGUMENT, "a record pane takes no live style, filter or preview".to_owned()));
        }
        if !self.further.upgrade().is_some_and(|o| o.lock().unwrap().film.as_ref().is_some_and(|f| f.view == view)) {
            return Err((M6H_E_INVALID_ARGUMENT, "Open this record first.".to_owned()));
        }
        set.reference = 0;
        self.past.panes[pane as usize] = Some(view.to_owned());
        self.sync_past_request();
        Ok(())
    }
    fn pick_record_request(&mut self, x: u32, y: u32) -> Result<u64, Failure> {
        if !self.past.bound { return Err((M6H_E_UNAVAILABLE, UNBOUND.to_owned())); }
        let frame = self.host.backend.newest_frame().ok_or_else(|| (M6H_E_UNAVAILABLE, "no frame was submitted yet".into()))?;
        if !self.last_references.iter().any(|r| in_rect(r, x, y)) {
            return Err((M6H_E_INVALID_ARGUMENT, "that point is not in a record pane".to_owned()));
        }
        let film = self.past.active_film.as_ref();
        let seen = self.past.seen.as_ref().filter(|s| s.frame == frame && film.is_some_and(|(id, _)| *id == s.stamp.key.film_id));
        let (Some(seen), Some((_, view))) = (seen, film) else {
            return Err((M6H_E_UNAVAILABLE, "That picture is no longer shown.".to_owned()));
        };
        let click = Click { view: view.clone(), seen: seen.clone(), hit: None };
        let ticket = self.host.backend.request_pick(frame, x, y).map_err(host_error)?;
        self.past.picks.insert(ticket.0, Some(click));
        while self.past.picks.len() > CLICKS { self.past.picks.pop_first(); }
        Ok(ticket.0)
    }
    fn pick_record_poll(&mut self, ticket: u64) -> Result<(), Failure> {
        if !self.past.bound { return Err((M6H_E_UNAVAILABLE, UNBOUND.to_owned())); }
        let named = |v: Option<u32>| v.map_or(Value::Null, |v| Value::Int(i64::from(v)));
        let click = self.past.picks.remove(&ticket);
        let Some(mut click) = click.ok_or_else(|| (M6H_E_INVALID_ARGUMENT, format!("no record pick {ticket}")))? else {
            // The core forgets the click as well, when it has its answer.
            let _ = self.host.backend.poll_pick_reference(PickTicket(ticket));
            let gone = ["slot", "entry", "digest", "sticker", "view", "position", "piece", "place", "at", "stood"];
            let all = gone.map(|name| (name, Value::Null)).into_iter().chain([("state", text("stale")), ("hit", Value::Bool(false))]);
            self.answer = Value::Object(all.map(|(name, value)| (name.to_owned(), value)).collect()).canonical();
            return Ok(());
        };
        let (row, src) = match click.hit {
            Some(hit) => hit,
            None => self.host.backend.poll_pick_reference(PickTicket(ticket)).map_err(host_error)?,
        };
        let seen = &click.seen;
        let (mut state, mut found) = ("pending", None);
        if row.state != PICK_PENDING {
            let of_it = row.state == PICK_READY && (src.slot, src.digest) == (seen.handle, seen.stamp.raw);
            state = if of_it { "ready" } else { "stale" };
            if of_it && row.instance != 0 {
                match self.stood_then(&seen.stood, row.instance - 1)? {
                    Some(stood) => found = Some(stood),
                    // The tables of a jumbled state are not built yet. The core has given its answer, which is kept.
                    None => (state, click.hit) = ("pending", Some((row, src))),
                }
            }
        }
        let hit = found.is_some();
        let (sticker, piece, at, place, entry) = found
            .map_or((None, None, None, None, Value::Null), |f: Found| (Some(f.sticker), Some(f.piece), f.at, f.place, f.entry));
        self.answer = json::object([
            ("state", text(state)), ("slot", Value::Int(src.slot as i64)), ("entry", Value::Int(src.revision as i64)),
            ("digest", text(&c600_digest::hex(&src.digest))), ("hit", Value::Bool(hit)), ("sticker", named(sticker)),
            ("view", text(&click.view)), ("position", Value::Int(seen.stamp.key.position as i64)),
            ("piece", named(piece)), ("place", named(place)), ("at", named(at)), ("stood", entry),
        ]).canonical();
        if state == "pending" { self.past.picks.insert(ticket, Some(click)); }
        Ok(())
    }
    /// What stood in that state where the ID pass found the drawn slot `drawn`; none while the tables of a jumbled state are
    /// built.
    fn stood_then(&mut self, state: &Stood, drawn: u32) -> Result<Option<Found>, Failure> {
        let wrong = || (M6H_E_HOST, format!("the ID pass named slot {drawn}, which does not exist"));
        let positions = self.kernel.slot_positions();
        let here = *positions.get(drawn as usize).ok_or_else(wrong)?;
        let (sticker, piece, stickers, now) = match state {
            Stood::Labels(labels) => {
                let sticker = labels[drawn as usize];
                let piece = *positions.get(sticker as usize).ok_or_else(wrong)?;
                let slots = |position: i32| self.kernel.home_slots(position as usize).ok_or_else(wrong);
                let (stickers, held) = (slots(piece)?, slots(here)?);
                let slot = |label: &i32| held.iter().copied().find(|&slot| labels[slot as usize] == *label).ok_or_else(wrong);
                let now = stickers.iter().map(|label| slot(label).map(|slot| slot as u32)).collect::<Result<Vec<_>, _>>()?;
                (sticker as u32, piece as u32, stickers.iter().map(|&s| s as u32).collect::<Vec<_>>(), Some(now))
            }
            Stood::Poses(ids, poses, exact) => {
                let Some(tables) = self.places.tables(exact)? else { return Ok(None) };
                let pose = poses[ids[here as usize] as usize].kidx();
                let now = pose.map(|k| tables.piece_slots(exact, here as usize, k)).transpose().map_err(|e| (M6H_E_HOST, e.0))?;
                (drawn, here as u32, tables.slots(here as usize).to_vec(), now)
            }
        };
        let at = now.as_ref().and_then(|now| Some(now[stickers.iter().position(|&s| s == sticker)?]));
        let place = at.map(|slot| positions[slot as usize] as u32);
        Ok(Some(Found { sticker, piece, at, place, entry: crate::place::entry(piece, &stickers, now.as_deref()) }))
    }
}

/// A piece as it stood: the sticker that was clicked, its slot, that slot's position, and the piece's whole entry.
struct Found { sticker: u32, piece: u32, at: Option<u32>, place: Option<u32>, entry: Value }


/// Bind the core's nine ABI 12 reference functions after checking null pointers and table size.
/// # Safety
/// `handle` is live and exclusive; `functions` points to `size` readable bytes of `ReferenceFunctions`.
#[no_mangle]
pub unsafe extern "C" fn m6h_bind_references(handle: *mut ShellHost, functions: *const ReferenceFunctions, size: usize) -> i32 {
    unsafe {
        with_host(handle, |shell| {
            if functions.is_null() || size != size_of::<ReferenceFunctions>() {
                return Err((M6H_E_INVALID_ARGUMENT, "invalid reference function table".to_owned()));
            }
            if ptr::read_unaligned(functions.cast::<[*const c_void; 9]>()).iter().any(|p| p.is_null()) {
                return Err((M6H_E_INVALID_ARGUMENT, "null pointer in reference function table".to_owned()));
            }
            shell.bind_references(ptr::read_unaligned(functions));
            Ok(())
        })
    }
}

/// Bind a set pane to an open film's record view, or pass an empty name to return the pane to the live head.
/// # Safety
/// `handle` is live and exclusive; `view` is null with `len == 0` or points to `len` readable UTF-8 bytes.
#[no_mangle]
pub unsafe extern "C" fn m6h_set_pane_record(handle: *mut ShellHost, pane: u32, view: *const u8, len: usize) -> i32 {
    unsafe { with_host(handle, |s| s.set_pane_record(pane, if view.is_null() && len == 0 { "" } else { utf8(view, len, "record view")? })) }
}

/// Request an ID-pass pick inside a record pane of the newest frame. Never touches live picks or the solve.
/// # Safety
/// `handle` is live and exclusive; `out_ticket` is writable.
#[no_mangle]
pub unsafe extern "C" fn m6h_pick_record_request(handle: *mut ShellHost, x: u32, y: u32, out_ticket: *mut u64) -> i32 {
    unsafe {
        with_host(handle, |s| {
            if out_ticket.is_null() { return Err((M6H_E_INVALID_ARGUMENT, "out_ticket is null".to_owned())); }
            out_ticket.write(s.pick_record_request(x, y)?);
            Ok(())
        })
    }
}

/// Poll a record pick via `sa2_pick_poll_reference`; writes JSON naming the hit image to `m6h_answer`.
/// # Safety
/// `handle` is live and exclusive.
#[no_mangle]
pub unsafe extern "C" fn m6h_pick_record_poll(handle: *mut ShellHost, ticket: u64) -> i32 {
    unsafe { with_host(handle, |s| s.pick_record_poll(ticket)) }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Never: the record of a unit names a picture by an action whose digest in the journal is another one.
    #[test]
    fn only_the_state_after_a_whole_action_has_a_name_in_the_record() {
        let stamp = |whole| Stamp { key: Key { film_id: 3, position: 2, entry: 7, whole }, digest: String::new(), raw: [9; 32] };
        assert_eq!(stamp(true).named(), Some((3, 2, 7, [9; 32])));
        assert_eq!(stamp(false).named(), None);
    }
}
