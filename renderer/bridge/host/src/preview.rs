//! ADR-D01.10: a read-only Jumble replay and its revision-bound product drawing; and P4's preview of any word, which
//! the command layer builds and this module draws.
//!
//! - The layer holds the one pending preview and numbers it. [`ShellHost::sync_drawing`] draws it at its end as soon as
//!   the display shows the state it was built on; [`m6h_preview_scrub`] draws it at another letter; and
//!   [`m6h_preview_build`] prepares a repair, whose witness keeps its own steps.
//! - A frame shows a preview when it drew the whole word in a visible pane with `SA2_PANE_PREVIEW` and without
//!   `SA2_PANE_PREVIEW_BEFORE`. Only such a frame, once confirmed, names the preview to the layer, so only then can it
//!   commit, and only while such a pane still stands ([`ShellHost::check_presented`]). Without [`m6h_preview_bind`]
//!   nothing is drawn, so nothing is shown.
use std::ffi::{c_char, c_void};
use std::ptr::null;

use c600_command::layer::locks::Locks;
use c600_display::jumble::{self, SweptPlane};
use c600_display::plan::PosedInput;
use c600_jumble::rotation;
use c600_jumble::state::Status;
use c600_jumble::Context as Exact;
use c600_render::abi::{PANE_PREVIEW, PANE_PREVIEW_BEFORE, PIECES, RING_SLOTS};

use crate::keys::Wait;
use crate::turns::{binding, Head, Turns};
use crate::view::FRAME_NOTES;
use crate::{
    json, with_host, Failure, Pane, ShellHost, Value, LOCAL, M6H_E_CORE, M6H_E_INVALID_ARGUMENT, M6H_E_SESSION, OWN,
    VIEW,
};

pub mod effect;

use effect::{At, Turning, Whole};

type PosesSet = unsafe extern "C" fn(*mut c_void, u64, *const i32, u32, *const f32, *const i32, u32, *const u8) -> i32;
type TransformSet = unsafe extern "C" fn(*mut c_void, u64, *const f32, *const f32, f32, *const u8, u32, f32) -> i32;
type LastError = unsafe extern "C" fn(*mut c_void, *mut c_char, u32) -> i32;

type Letter = (u32, u64);

struct Step {
    letter: Letter,
    // The menu row's `letter` for this step (KN3.7's binding without its cap), which the word commit names (D02-01).
    binding: Value,
    digest: String,
    moved: usize,
    moving: Vec<u8>,
    sweep: Option<SweptPlane>,
}

struct Preview {
    id: u64,
    revision: u64,
    before: String,
    // What was locked, and the count of the changes of it that the command layer had seen.
    locks: Locks,
    protection: u64,
    // The command layer's revision the preview was built at, as the menu row's arguments carry it (D02-01).
    layer_revision: Value,
    steps: Vec<Step>,
    prefixes: Vec<PosedInput>,
    moved: Vec<u8>,
    orbits: Vec<Value>,
    net: usize,
    shown_step: usize,
    phase: f32,
}

fn invalid(reason: &str) -> Failure {
    (M6H_E_INVALID_ARGUMENT, reason.to_owned())
}

fn session(reason: String) -> Failure {
    (M6H_E_SESSION, reason)
}

impl Preview {
    /// The witness `letters` over the head at engine revision `revision`; the layer's number follows once it has one.
    fn build(turns: &mut Turns, revision: u64, letters: &[Letter]) -> Result<Self, String> {
        let Head::Jumbled(exact, mut state) = turns.head()? else {
            return Err("A repair preview needs Jumble on.".to_owned());
        };
        let (before, protection) = turns.preview_basis()?;
        let locks = turns.layer()?.locks();
        // Nothing that a lock holds leaves its place in the turns before one, so what it holds stays the same pieces.
        let guard = locks.held(&exact, &state);
        let orbit_ids = &exact.model.orbit_id;
        let original = state.clone();
        let posed = |state: &c600_jumble::state::State| {
            jumble::posed(&exact, state).map_err(|error| format!("Preview poses: {error:?}"))
        };
        let mut prefixes = vec![posed(&state)?];
        let mut steps = Vec::with_capacity(letters.len());
        let mut moved = vec![0u8; PIECES];
        let mut layer_revision = Value::Null;
        for &(cap, item) in letters {
            let args = turns.twist_args(cap, item)?;
            if steps.is_empty() {
                layer_revision = args.get("revision").cloned().unwrap_or(Value::Null);
            }
            let letter_binding = args.get("letter").cloned().unwrap_or(Value::Null);
            let resolved = rotation::resolve(&exact, state.menu(), &binding(&args, "letter")?)
                .map_err(|error| format!("Twist {} does not resolve: {error:?}", steps.len() + 1))?;
            // Each prefix is checked as one menu row would check it, which is stricter than the word commit's check
            // of the word at its end (Net): a word that passes here passes there.
            let outcome = state
                .apply(&exact, &resolved.twist, None, &guard)
                .map_err(|error| format!("Twist {} failed: {error:?}", steps.len() + 1))?;
            if outcome.status != Status::Admissible {
                let reason = outcome.refusal.map_or_else(|| outcome.status.as_str().to_owned(), |(_, detail)| detail);
                return Err(format!("Twist {} refused. {reason}", steps.len() + 1));
            }
            let plane = match jumble::swept_plane(&resolved.twist) {
                Ok(None) => return Err("A repair witness cannot include an identity twist.".to_owned()),
                Ok(plane) => plane,
                Err(_) => None, // The exact state is available even if J03 supplies no display plane.
            };
            let mut moving = vec![0u8; PIECES];
            for &piece in &outcome.inside {
                moved[piece as usize] = 1;
                moving[piece as usize] = 1;
            }
            steps.push(Step {
                letter: (cap, item),
                binding: letter_binding,
                digest: state.digest(&exact),
                moved: outcome.inside.len(),
                moving,
                sweep: plane,
            });
            prefixes.push(posed(&state)?);
        }
        let mut counts = std::collections::BTreeMap::<_, (i64, i64, i64)>::new();
        let mut net = 0;
        for (piece, &orbit) in orbit_ids.iter().enumerate() {
            let start = original.pose_ids()[piece] as usize;
            let end = state.pose_ids()[piece] as usize;
            let changed = original.poses()[start] != state.poses()[end];
            let (total, touched, changed_on_orbit) = counts.entry(orbit).or_default();
            *total += 1;
            *touched += i64::from(moved[piece]);
            *changed_on_orbit += i64::from(changed);
            net += usize::from(changed);
        }
        let orbits = counts
            .into_iter()
            .map(|(id, (total, moved, net))| {
                json::object([
                    ("orbit", Value::Int(i64::from(id))),
                    ("total", Value::Int(total)),
                    ("moved", Value::Int(moved)),
                    ("net", Value::Int(net)),
                ])
            })
            .collect();
        Ok(Self {
            id: 0,
            revision,
            before,
            locks,
            protection,
            layer_revision,
            steps,
            prefixes,
            moved,
            orbits,
            net,
            shown_step: letters.len(),
            phase: 0.0,
        })
    }

    /// The letters as `jumble.word.commit` takes them.
    fn letters(&self) -> Value {
        let letter = |step: &Step| {
            json::object([("cap", Value::Int(i64::from(step.letter.0))), ("letter", step.binding.clone())])
        };
        Value::Array(self.steps.iter().map(letter).collect())
    }

    fn digest(&self, step: usize) -> &str {
        if step == 0 {
            &self.before
        } else {
            &self.steps[step - 1].digest
        }
    }

    fn answer(&self) -> Value {
        let steps = self
            .steps
            .iter()
            .map(|step| {
                json::object([
                    ("cap", Value::Int(i64::from(step.letter.0))),
                    ("item", Value::Int(step.letter.1 as i64)),
                    ("letter", step.binding.clone()),
                    ("digest", Value::String(step.digest.clone())),
                    ("moved", Value::Int(step.moved as i64)),
                    ("sweep", Value::Bool(step.sweep.is_some())),
                ])
            })
            .collect();
        json::object([
            ("id", Value::Int(self.id as i64)),
            ("revision", Value::Int(self.revision as i64)),
            ("before", Value::String(self.before.clone())),
            ("after", Value::String(self.digest(self.steps.len()).to_owned())),
            ("steps", Value::Array(steps)),
            ("moved", Value::Int(self.moved.iter().map(|&byte| i64::from(byte)).sum())),
            ("net", Value::Int(self.net as i64)),
            ("orbits", Value::Array(self.orbits.clone())),
            // D02-06: this line speaks for the command layer's locks only; the shell's marked pieces are checked against
            // the moved set beside it, from the one source the views draw.
            (
                "protection",
                Value::String(
                    if self.locks.is_empty() {
                        "No orbit protected in the command layer"
                    } else if self.locks.has_layers() {
                        "Command-layer locks unchanged"
                    } else {
                        "Command-layer protected orbits unchanged"
                    }
                    .to_owned(),
                ),
            ),
            (
                "protected_orbits",
                Value::Array(self.locks.orbits().iter().map(|&orbit| Value::Int(orbit as i64)).collect()),
            ),
            ("layer_revision", self.layer_revision.clone()),
        ])
    }
}

/// The drawing of a pending preview that is no repair.
struct Word {
    id: u64,
    revision: u64,
    steps: usize,
    /// The pieces the whole word moves, which every one of its prefixes outlines.
    moved: Vec<u8>,
    at: At,
    /// What the next letter turns, once a phase asked for it.
    turning: Option<Turning>,
    shown_step: usize,
    phase: f32,
}

enum Picture {
    Repair(Preview),
    Word(Word),
}

impl Picture {
    fn id(&self) -> u64 {
        match self {
            Picture::Repair(repair) => repair.id,
            Picture::Word(word) => word.id,
        }
    }

    fn revision(&self) -> u64 {
        match self {
            Picture::Repair(repair) => repair.revision,
            Picture::Word(word) => word.revision,
        }
    }

    fn steps(&self) -> usize {
        match self {
            Picture::Repair(repair) => repair.steps.len(),
            Picture::Word(word) => word.steps,
        }
    }

    fn moved(&self) -> &[u8] {
        match self {
            Picture::Repair(repair) => &repair.moved,
            Picture::Word(word) => &word.moved,
        }
    }

    /// The letter it is drawn at, and the phase of the next one.
    fn shown(&self) -> (usize, f32) {
        match self {
            Picture::Repair(repair) => (repair.shown_step, repair.phase),
            Picture::Word(word) => (word.shown_step, word.phase),
        }
    }

    fn repair(&self) -> Option<&Preview> {
        match self {
            Picture::Repair(repair) => Some(repair),
            Picture::Word(_) => None,
        }
    }
}

#[derive(Clone, Copy)]
struct Core {
    poses: PosesSet,
    transform: TransformSet,
}

pub(crate) struct PreviewDrawing {
    context: *mut c_void,
    last_error: LastError,
    core: Option<Core>,
    pending: Option<Picture>,
    /// Whether the device that held the pose set was lost, so that it is sent again.
    lost: bool,
    /// The preview that could not be drawn, which is never shown, and why until a poll told it.
    failed: Option<u64>,
    fault: Option<Failure>,
    frames: std::collections::VecDeque<Drawn>,
}

struct Drawn {
    sequence: u64,
    revision: u64,
    preview: Option<(u64, usize)>,
    /// The preview that the frame shows whole, in a visible pane of the state after it.
    whole: Option<u64>,
    flags: Vec<u32>,
    /// The views whose pane has the preview's own poses, at the step of `preview`; `None` without one or partway to the next.
    after: (Vec<crate::ViewId>, Option<(u64, usize)>),
}

/// What a pick's frame drew of a preview: the views that had its poses, and the step, none partway through a letter.
pub(crate) type Seen = (Vec<crate::ViewId>, Option<(u64, usize)>);

impl PreviewDrawing {
    pub(crate) fn new(context: *mut c_void, last_error: LastError) -> Self {
        Self {
            context,
            last_error,
            core: None,
            pending: None,
            lost: false,
            failed: None,
            fault: None,
            frames: Default::default(),
        }
    }

    pub(crate) fn current(&self, adopted: u64, assigned: u64) -> bool {
        adopted == assigned && !self.lost && self.pending.as_ref().is_some_and(|p| p.revision() == adopted)
    }

    /// Notes what the frame `sequence` drew: `panes` are its drawn panes, none for a one-view frame, and `whole` says
    /// that one of them shows the whole preview ([`ShellHost::shows_preview`]).
    pub(crate) fn submitted(&mut self, sequence: u64, revision: u64, panes: &[Pane], whole: bool) {
        if self.core.is_none() {
            return;
        }
        let drawn = panes.iter().any(|pane| pane.flags & PANE_PREVIEW != 0);
        let picture = self.pending.as_ref().filter(|p| p.revision() == revision && drawn);
        let preview = picture.map(|p| (p.id(), p.shown().0));
        let whole = picture.filter(|_| whole).map(Picture::id);
        let flags = panes.iter().map(|pane| pane.flags).collect();
        let ahead = panes.iter().filter(|pane| pane.flags & (PANE_PREVIEW | PANE_PREVIEW_BEFORE) == PANE_PREVIEW);
        let still = picture.filter(|p| p.shown().1 == 0.0).and(preview);
        let after = (ahead.map(|pane| pane.view).collect(), still);
        self.frames.push_back(Drawn { sequence, revision, preview, whole, flags, after });
        if self.frames.len() > FRAME_NOTES {
            self.frames.pop_front();
        }
    }

    /// What the frame `sequence` drew of a preview, for a pick on it.
    pub(crate) fn seen(&self, sequence: u64) -> Seen {
        self.frames
            .iter()
            .rev()
            .find(|frame| frame.sequence == sequence)
            .map(|frame| frame.after.clone())
            .unwrap_or_default()
    }

    /// The slot where the picture at `step` has `sticker`, which the adopted state has in `slot`. `None` where that picture
    /// is gone, for a repair, and for a piece off the lattice.
    pub(crate) fn slot(
        &self,
        exact: &Exact,
        step: (u64, usize),
        sticker: u32,
        slot: u32,
    ) -> Result<Option<u32>, String> {
        match &self.pending {
            Some(Picture::Word(word)) if (word.id, word.shown_step) == step => word.at.seen(exact, sticker, slot),
            _ => Ok(None),
        }
    }

    /// The preview that the frame `sequence` shows whole.
    pub(crate) fn whole(&self, sequence: u64) -> Option<u64> {
        self.frames.iter().rev().find(|frame| frame.sequence == sequence)?.whole
    }

    /// The device is lost, and with it what the core held.
    pub(crate) fn lose(&mut self) {
        self.lost = true;
        self.forget();
    }

    /// No frame from before now shows a preview any more: another session counts its previews from 1 again.
    fn forget(&mut self) {
        self.frames.iter_mut().for_each(|frame| frame.whole = None);
    }

    /// Why the pending preview could not be drawn, once.
    pub(crate) fn told(&mut self) -> Result<(), Failure> {
        self.fault.take().map_or(Ok(()), Err)
    }

    fn functions(&self) -> Result<Core, Failure> {
        self.core.ok_or_else(|| (M6H_E_CORE, "The renderer has no preview pose path.".to_owned()))
    }

    fn check(&self, code: i32) -> Result<(), Failure> {
        if code == 0 {
            return Ok(());
        }
        let mut bytes = [0; 1024];
        // SAFETY: the host owns this live context and the buffer is writable.
        unsafe { (self.last_error)(self.context, bytes.as_mut_ptr().cast(), bytes.len() as u32) };
        let end = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
        Err((M6H_E_CORE, format!("Preview draw: {}", String::from_utf8_lossy(&bytes[..end]))))
    }

    fn upload(&self, revision: u64, pose: &PosedInput, moved: &[u8]) -> Result<(), Failure> {
        let index = pose.pose_index.as_i32();
        let rows = pose.poses.as_f32();
        let lattice = pose.pose_lattice.as_i32();
        // SAFETY: the three arrays use the adoption path's lengths, and the mask is PIECES bytes.
        self.check(unsafe {
            (self.functions()?.poses)(
                self.context,
                revision,
                index.as_ptr(),
                index.len() as u32,
                rows.as_ptr(),
                lattice.as_ptr(),
                lattice.len() as u32,
                moved.as_ptr(),
            )
        })
    }

    fn transform(&self, revision: u64, sweep: Option<(&SweptPlane, &Vec<u8>)>, phase: f32) -> Result<(), Failure> {
        let (u, v, angle, mask, count) = match sweep.filter(|_| phase != 0.0) {
            Some((plane, mask)) => {
                (plane.plane[0].as_ptr(), plane.plane[1].as_ptr(), plane.angle, mask.as_ptr(), mask.len() as u32)
            }
            None => (null(), null(), 0.0, null(), 0),
        };
        // SAFETY: pointers are null or the certified plane and the PIECES-byte mask stay readable through the call.
        self.check(unsafe { (self.functions()?.transform)(self.context, revision, u, v, angle, mask, count, phase) })
    }

    /// Draws the pending picture at `step`, partway through the next letter with a phase. The poses are sent only for
    /// another step than the one the core holds, or `again`.
    fn draw(&mut self, turns: Option<&Turns>, step: usize, phase: f32, again: bool) -> Result<(), Failure> {
        let Some(mut picture) = self.pending.take() else { return Ok(()) };
        let answer = self.draw_picture(&mut picture, turns, step, phase, again);
        self.pending = Some(picture);
        answer
    }

    fn draw_picture(
        &self,
        picture: &mut Picture,
        turns: Option<&Turns>,
        step: usize,
        phase: f32,
        again: bool,
    ) -> Result<(), Failure> {
        let revision = picture.revision();
        let (shown_step, shown_phase) = picture.shown();
        let sends = again || step != shown_step;
        let turned = phase != 0.0 || (!sends && shown_phase != 0.0);
        match picture {
            Picture::Repair(repair) => {
                if sends {
                    // As for a word below, no step is shown until the core holds the new poses.
                    repair.shown_step = usize::MAX;
                    self.upload(revision, &repair.prefixes[step], &repair.moved)?;
                    (repair.shown_step, repair.phase) = (step, 0.0);
                }
                if turned {
                    let letter = repair.steps.get(step);
                    let sweep = letter.and_then(|letter| letter.sweep.as_ref().map(|plane| (plane, &letter.moving)));
                    self.transform(revision, sweep, phase)?;
                }
                repair.phase = phase;
            }
            Picture::Word(word) => {
                let session = turns.and_then(Turns::session).ok_or_else(|| session("no session is open".to_owned()))?;
                if step != shown_step {
                    (word.at, word.turning) = (At::of(session, step).map_err(self::session)?, None);
                    // Until the core holds the new poses the picture has no step to go on from.
                    word.shown_step = usize::MAX;
                }
                if sends {
                    let pose = word.at.posed(session.exact).map_err(self::session)?;
                    self.upload(revision, &pose, &word.moved)?;
                }
                (word.shown_step, word.phase) = (step, 0.0);
                if phase != 0.0 && word.turning.is_none() {
                    word.turning = Some(word.at.turning(session, step).map_err(self::session)?);
                }
                if turned {
                    let sweep = word.turning.as_ref().and_then(|(plane, carried)| Some((plane.as_ref()?, carried)));
                    self.transform(revision, sweep, phase)?;
                }
                word.phase = phase;
            }
        }
        Ok(())
    }

    /// Draws the layer's pending preview `id` at its end over engine revision `revision`, or sends the picture again
    /// that a lost device or a new revision of the same state left behind. The picture of a long word is ready: the
    /// worker made it.
    fn show(&mut self, turns: &mut Turns, id: u64, revision: u64) -> Result<(), Failure> {
        if let Some(picture) = self.pending.as_mut().filter(|picture| picture.id() == id) {
            match picture {
                Picture::Repair(repair) => repair.revision = revision,
                Picture::Word(word) => word.revision = revision,
            }
            let (step, phase) = picture.shown();
            let step = step.min(picture.steps());
            self.draw(Some(turns), step, phase, true)?;
        } else {
            let ready = turns.take_picture(id);
            let session = turns.session().ok_or_else(|| session("no session is open".to_owned()))?;
            let steps = session.letters().map_err(self::session)?;
            let made = || {
                Whole::of(session.exact, session.built()?, &mut || true).map(|whole| whole.expect("nothing stops it"))
            };
            let whole = ready.unwrap_or_else(made).map_err(self::session)?;
            if let Err(error) = self.upload(revision, &whole.pose, &whole.moved) {
                // The core may take it after a lost device came back.
                turns.keep_picture(id, whole);
                return Err(error);
            }
            let Whole { at, moved, .. } = whole;
            let word = Word { id, revision, steps, moved, at, turning: None, shown_step: steps, phase: 0.0 };
            self.pending = Some(Picture::Word(word));
        }
        self.lost = false;
        Ok(())
    }

    fn clear(&mut self, adopted: u64) -> Result<(), Failure> {
        if self.pending.as_ref().is_some_and(|p| p.revision() == adopted) {
            // SAFETY: the null arrays clear the set on this live context.
            self.check(unsafe {
                (self.functions()?.poses)(self.context, adopted, null(), 0, null(), null(), 0, null())
            })?;
        }
        self.pending = None;
        self.forget();
        Ok(())
    }
}

impl ShellHost {
    /// Draws what [`ShellHost::sync_preview`] shows, or ends the drawing with it. A repair whose turns are being
    /// committed one by one keeps its witness ([`m6h_preview_args`]). A preview that cannot be drawn is told by the next
    /// poll; the frames go on without it, and it cannot commit.
    pub(crate) fn sync_drawing(&mut self) -> Result<(), Failure> {
        if self.preview.core.is_none() || self.assigned != self.revision {
            return Ok(());
        }
        let revision = self.revision;
        let held = self.preview.pending.as_ref().map(|picture| (picture.id(), picture.revision()));
        let Some(id) = self.shown.as_ref().map(|shown| shown.id) else {
            self.preview.failed = None;
            let Some((id, drawn)) = held else { return Ok(()) };
            let repair = self.preview.pending.as_ref().is_some_and(|picture| picture.repair().is_some());
            let turns = self.turns.as_ref().and_then(Turns::session);
            let pending = turns.and_then(|session| session.layer.pending_preview()).map(|preview| preview.id);
            // Over the same state an outdated preview keeps its picture, which no longer counts as shown.
            let stays = if drawn == revision { pending == Some(id) } else { repair };
            return if stays || self.device_lost() { Ok(()) } else { self.preview.clear(revision) };
        };
        if held == Some((id, revision)) && !self.preview.lost || self.preview.failed == Some(id) || self.device_lost() {
            return Ok(());
        }
        let Some(turns) = self.turns.as_mut() else { return Ok(()) };
        if let Err(error) = self.preview.show(turns, id, revision) {
            self.preview.pending = None;
            if !self.device_lost() {
                (self.preview.failed, self.preview.fault) = (Some(id), Some(error));
            }
        }
        Ok(())
    }

    /// Whether the screen can show the whole preview now: it is drawn at its end over the adopted revision, and among
    /// the panes that a frame draws, all inside the window, one shows the state after it and neither a slice nor a focus cuts
    /// the puzzle there. Two charts that each leave out what the other shows are not counted together. What a filter hides is
    /// the solver's choice and bars nothing. A lost device shows nothing. What the host cannot see is not judged: another window over this one, a minimised window, the camera.
    pub(crate) fn shows_preview(&self) -> bool {
        let whole = |p: &Picture| {
            p.shown() == (p.steps(), 0.0) && self.shown.as_ref().is_some_and(|pending| pending.id == p.id())
        };
        if !self.preview.current(self.revision, self.assigned)
            || !self.preview.pending.as_ref().is_some_and(whole)
            || self.device_lost()
        {
            return false;
        }
        let ((live, references, _), viewport) =
            (self.classify_panes(), self.host.view(VIEW).map_or((0, 0), |view| view.viewport));
        let shows = |pane: &Pane| {
            pane.flags & (PANE_PREVIEW | PANE_PREVIEW_BEFORE) == PANE_PREVIEW
                && (pane.style == 0 || !self.sliced[pane.style as usize - 1])
                && !self.cropped.contains(&pane.view)
        };
        live.iter().chain(&references).all(|pane| pane.rect().inside(viewport)) && live.iter().any(shows)
    }

    /// Ends the preview's presentation once the screen cannot show it whole any more: no frame drawn until now counts,
    /// also one confirmed later, and a commit needs a newer confirmed frame that draws it again (RM.26). It is asked
    /// before anything reads, writes or takes away the session, at each poll and frame, and before confirmed frames are
    /// reported; not where the panes are set, since a layout is set pane by pane.
    pub(crate) fn check_presented(&mut self) {
        if self.shows_preview() {
            return;
        }
        self.preview.forget();
        if !matches!(self.keys.reports.last(), Some(None)) {
            self.report(None);
        }
        self.deliver_reports();
    }

    /// After a frame that failed, and when none was confirmed: a lost device took the pose set, and the presentation
    /// ends with it.
    pub(crate) fn unpresent(&mut self) {
        if self.device_lost() {
            self.preview.lose();
        }
        self.check_presented();
    }
}

/// Binds the two additive core ABI 10 calls without changing the original core function table. Once after
/// [`crate::m6h_create`], for either puzzle: without it no preview can be drawn, and so none can commit.
///
/// # Safety
/// The handle is live and exclusively owned. Both functions, when present, are from its loaded core.
#[no_mangle]
pub unsafe extern "C" fn m6h_preview_bind(
    handle: *mut ShellHost,
    poses: Option<PosesSet>,
    transform: Option<TransformSet>,
) -> i32 {
    unsafe {
        with_host(handle, |shell| {
            let (Some(poses), Some(transform)) = (poses, transform) else {
                return Err(invalid("a preview needs both core functions"));
            };
            if shell.preview.core.is_some() {
                return Err(invalid("the preview core is already bound"));
            }
            shell.preview.core = Some(Core { poses, transform });
            Ok(())
        })
    }
}

/// Builds and draws a fresh repair preview at its end, which is the command layer's pending preview with the layer's
/// number. Its origin is `repair` when the word is a row of the repair list of this state. The answer contains the adopted revision, the witness, its prefix digests, its
/// complete effect and `commit_args`, the arguments that `jumble.word.commit` takes for it. Refusals are available
/// through m6h_last_error.
///
/// # Safety
/// The handle is live and exclusively owned. `letters` is null or holds `count` readable (cap, item) pairs.
#[no_mangle]
pub unsafe extern "C" fn m6h_preview_build(handle: *mut ShellHost, letters: *const [u32; 2], count: u32) -> i32 {
    unsafe {
        with_host(handle, |shell| {
            if letters.is_null() || count == 0 {
                return Err(invalid("a preview needs at least one letter"));
            }
            // D02-02: the preview is a repair witness, c·x, d·y and c·z unless z is the identity.
            if !(2..=3).contains(&count) {
                return Err(invalid("a repair witness has two or three twists"));
            }
            // A call that is refused leaves the drawing as it is.
            if shell.turns()?.puzzle() != crate::Puzzle::JumbleOn {
                return Err(session("A repair preview needs Jumble on.".to_owned()));
            }
            if shell.assigned != shell.revision {
                return Err(session("Wait for the committed state to draw, then stage again.".to_owned()));
            }
            shell.preview.clear(shell.revision)?;
            shell.preview.functions()?;
            let letters: Vec<_> = std::slice::from_raw_parts(letters, count as usize)
                .iter()
                .map(|&[cap, item]| (cap, u64::from(item)))
                .collect();
            let revision = shell.revision;
            let turns = shell.turns()?;
            let mut preview = Preview::build(turns, revision, &letters).map_err(session)?;
            let id = turns.preview_repair(preview.letters()).map_err(session);
            shell.reconcile();
            preview.id = id?;
            shell.preview.upload(revision, &preview.prefixes[letters.len()], &preview.moved)?;
            let mut answer = preview.answer();
            let session = shell.turns.as_ref().and_then(Turns::session);
            if let (Value::Object(fields), Some(word)) = (&mut answer, session.and_then(|s| s.layer.word_preview())) {
                fields.insert("commit_args".to_owned(), word.commit_args());
            }
            shell.answer = answer.canonical();
            shell.preview.pending = Some(Picture::Repair(preview));
            shell.preview.lost = false;
            shell.sync_preview()
        })
    }
}

/// Draws the prefix at `step`, optionally partway through the next step (phase within 0..1). A frame that shows a part
/// of the word does not show the preview, so before a commit the window goes back to the end (phase 0).
///
/// # Safety
/// The handle is live and exclusively owned.
#[no_mangle]
pub unsafe extern "C" fn m6h_preview_scrub(handle: *mut ShellHost, id: u64, step: u32, phase: f32) -> i32 {
    unsafe {
        with_host(handle, |shell| {
            shell.settle_keys(Wait::Short)?;
            let drawing = &mut shell.preview;
            if !drawing.current(shell.revision, shell.assigned) {
                return Err(invalid("the preview is absent or stale"));
            }
            let picture = drawing
                .pending
                .as_ref()
                .filter(|p| p.id() == id)
                .ok_or_else(|| invalid("the preview ID has changed"))?;
            if shell
                .turns
                .as_ref()
                .and_then(Turns::session)
                .and_then(|s| s.layer.word_preview())
                .is_some_and(|w| w.hidden)
            {
                return Err(invalid("a hidden scramble preview cannot be scrubbed"));
            }
            let (step, steps) = (step as usize, picture.steps());
            if !(0.0..=1.0).contains(&phase) || step > steps || (step == steps && phase != 0.0) {
                return Err(invalid("scrub needs a valid prefix and a phase of its next twist"));
            }
            drawing.draw(shell.turns.as_ref(), step, phase, false)
        })
    }
}

/// Discards the pending preview, and one that is still computed, as the solver's `operation.preview.cancel`, and its
/// drawing. Its adopted revision, journal and commit state are untouched.
///
/// # Safety
/// The handle is live and exclusively owned.
#[no_mangle]
pub unsafe extern "C" fn m6h_preview_clear(handle: *mut ShellHost) -> i32 {
    unsafe {
        with_host(handle, |shell| {
            let open = shell.turns.is_some() || shell.keys.flying();
            if open {
                let dropped = shell.turns()?.drop_preview();
                shell.reconcile();
                dropped.map_err(session)?;
            }
            shell.preview.clear(shell.revision)?;
            if open {
                shell.sync_preview()
            } else {
                Ok(())
            }
        })
    }
}

/// Answers the existing menu row's arguments for a repair's next letter, after rechecking its exact prefix and
/// protection.
///
/// # Safety
/// The handle is live and exclusively owned.
#[no_mangle]
pub unsafe extern "C" fn m6h_preview_args(handle: *mut ShellHost, id: u64, step: u32) -> i32 {
    unsafe {
        with_host(handle, |shell| {
            let index = step as usize;
            let preview = shell
                .preview
                .pending
                .as_ref()
                .and_then(Picture::repair)
                .filter(|p| p.id == id)
                .ok_or_else(|| invalid("the preview ID has changed"))?;
            let (cap, item) = preview.steps.get(index).ok_or_else(|| invalid("the preview has no such twist"))?.letter;
            if shell.assigned != preview.revision + u64::from(step) {
                return Err(invalid("The committed revision changed. Stage again."));
            }
            let expected = (preview.digest(index).to_owned(), preview.protection);
            let turns = shell.turns()?;
            let actual = turns.preview_basis().map_err(session)?;
            if actual != expected {
                return Err(invalid("The committed state or protection changed. Stage again."));
            }
            shell.answer = turns.twist_args(cap, item).map_err(session)?.canonical();
            Ok(())
        })
    }
}

/// Copies the preview's full moved set as one 0 or 1 byte per piece: every piece a repair's turns carry, and for another
/// word every piece that ends elsewhere.
///
/// # Safety
/// The handle is live and exclusively owned. `out` is null or points to `count` writable bytes.
#[no_mangle]
pub unsafe extern "C" fn m6h_preview_moved(handle: *mut ShellHost, id: u64, out: *mut u8, count: u32) -> i32 {
    unsafe {
        with_host(handle, |shell| {
            if out.is_null() || count as usize != PIECES {
                return Err(invalid("a moved set output holds one byte per piece"));
            }
            let preview = shell
                .preview
                .pending
                .as_ref()
                .filter(|p| p.id() == id)
                .ok_or_else(|| invalid("the preview ID has changed"))?;
            std::ptr::copy_nonoverlapping(preview.moved().as_ptr(), out, PIECES);
            Ok(())
        })
    }
}

/// Copies the moved set through the selected prefix of the current preview: the union of a repair's exact moving sets,
/// and for another word the pieces that its first `step` letters leave elsewhere.
///
/// # Safety
/// The handle is live and exclusively owned. `out` is null or points to `count` writable bytes.
#[no_mangle]
pub unsafe extern "C" fn m6h_preview_prefix_moved(
    handle: *mut ShellHost,
    id: u64,
    step: u32,
    out: *mut u8,
    count: u32,
) -> i32 {
    unsafe {
        with_host(handle, |shell| {
            if out.is_null() || count as usize != PIECES {
                return Err(invalid("a moved set output holds one byte per piece"));
            }
            if !shell.preview.current(shell.revision, shell.assigned) {
                return Err(invalid("the preview is absent or stale"));
            }
            let step = step as usize;
            let picture = shell
                .preview
                .pending
                .as_ref()
                .filter(|p| p.id() == id && step <= p.steps())
                .ok_or_else(|| invalid("the preview ID or prefix has changed"))?;
            if shell
                .turns
                .as_ref()
                .and_then(Turns::session)
                .and_then(|s| s.layer.word_preview())
                .is_some_and(|w| w.hidden)
            {
                return Err(invalid("a hidden scramble preview has no prefix view"));
            }
            let mask = std::slice::from_raw_parts_mut(out, PIECES);
            let steps = match picture {
                Picture::Repair(repair) => &repair.steps[..step],
                Picture::Word(word) => {
                    let turns = shell.turns.as_ref().and_then(Turns::session);
                    let of = turns.ok_or_else(|| session("no session is open".to_owned()))?;
                    let built = of.built().map_err(session)?;
                    let moved = match step == word.shown_step {
                        true => word.at.moved(of.exact, built),
                        false => At::of(of, step).map_err(session)?.moved(of.exact, built),
                    };
                    mask.copy_from_slice(&moved);
                    return Ok(());
                }
            };
            mask.fill(0);
            for letter in steps {
                for (out, &moved) in mask.iter_mut().zip(&letter.moving) {
                    *out |= moved;
                }
            }
            Ok(())
        })
    }
}

/// Answers the assigned/adopted revision and the most recent produced composite frame's actual pane rows.
///
/// # Safety
/// The handle is live and exclusively owned.
#[no_mangle]
pub unsafe extern "C" fn m6h_preview_report(handle: *mut ShellHost) -> i32 {
    unsafe {
        with_host(handle, |shell| {
            let mut drawn_frame = Value::Null;
            for frame in shell.preview.frames.iter().rev().take(RING_SLOTS as usize + 1) {
                if frame.flags.is_empty() {
                    break;
                }
                let Ok(rows) = shell.host.backend.read_sequence_pane_rows(frame.sequence) else { continue };
                let panes = rows
                    .iter()
                    .zip(&frame.flags)
                    .map(|(row, &flags)| {
                        let name = if flags & PANE_PREVIEW_BEFORE != 0 {
                            "Preview before"
                        } else if flags & PANE_PREVIEW != 0 {
                            "Preview after"
                        } else if row.view == LOCAL.0 {
                            "Local"
                        } else if row.view == OWN.0 {
                            "Own"
                        } else {
                            "Global"
                        };
                        json::object([
                            ("view", Value::String(name.to_owned())),
                            ("vertex_evals", Value::Int(row.vertex_evals as i64)),
                        ])
                    })
                    .collect();
                let (id, step) = frame.preview.unwrap_or((0, 0));
                drawn_frame = json::object([
                    ("sequence", Value::Int(frame.sequence as i64)),
                    ("revision", Value::Int(frame.revision as i64)),
                    ("preview_id", Value::Int(id as i64)),
                    ("prefix", Value::Int(step as i64)),
                    ("panes", Value::Array(panes)),
                ]);
                break;
            }
            shell.answer = json::object([
                ("head_revision", Value::Int(shell.assigned as i64)),
                ("adopted_revision", Value::Int(shell.revision as i64)),
                ("drawn", drawn_frame),
            ])
            .canonical();
            Ok(())
        })
    }
}

/// The pending preview as the command layer has it (`CommandLayer::preview_status`): `{"preview", "presented",
/// "sequence", "interval_ms", "remaining_ms", "origin", "end", "computing"}`. `preview` is null when none is pending;
/// `sequence` is the first confirmed frame that showed it without a break; the settle interval and what is left of it are
/// in milliseconds; and `end` says how the last preview ended, `{"preview", "state", "code", "event"}` with the state
/// `dropped`, `stale` or `committed`, until the next one. `computing` is the preview of a long word that is still computed,
/// `{"preview", "letters"}`, or null: the older preview stays on the screen until then, and none commits. `"older": true`
/// stands there while the pending preview is of a script's word whose text is another one by now, and `"others"`, the words of
/// [`crate::programs::m6h_program_result`], while the controls of that script show other inputs. The read changes nothing.
///
/// # Safety
/// The handle is live and exclusively owned.
#[no_mangle]
pub unsafe extern "C" fn m6h_preview_state(handle: *mut ShellHost) -> i32 {
    unsafe {
        with_host(handle, |shell| {
            let turns = shell.turns_read()?;
            let mut status = turns.preview_status().map_err(session)?;
            let pending = status.get("preview").and_then(Value::as_i64);
            let (older, others) = pending.map(|id| turns.programs.preview_marks(id as u64)).unwrap_or_default();
            if let Value::Object(fields) = &mut status {
                fields.extend(older.then(|| ("older".to_owned(), Value::Bool(true))));
                fields.extend(others.map(|others| ("others".to_owned(), Value::String(others))));
            }
            shell.answer = status.canonical();
            Ok(())
        })
    }
}

/// Writes the last look at the pending preview `id` before its commit ([`crate::m6h_answer`]): the counts of each orbit
/// that it moves and where the pieces that the solver named go, with the piece `chosen`, or -1 for none. It is `null` when
/// another preview is pending, or none. A read of what the preview holds; it judges nothing.
///
/// # Safety
/// The handle is live and exclusively owned.
#[no_mangle]
pub unsafe extern "C" fn m6h_preview_look(handle: *mut ShellHost, id: u64, chosen: i64) -> i32 {
    unsafe {
        with_host(handle, |shell| {
            let chosen = (chosen >= 0).then_some(chosen);
            shell.answer = shell.turns_read()?.preview_look(id, chosen).map_err(session)?.canonical();
            Ok(())
        })
    }
}

/// What the pending preview `id` is and does, whoever made it: `{"type", "preview", "stale", "value", "effect"}`, with the
/// preview's summary as `value` and `c600_command::Preview::effect_json` as `effect`; null when `id` is not pending. The
/// window reads every preview this way, by the number that [`m6h_preview_state`] gives: a preview that a run made has no
/// receipt of its own. The read changes nothing, and a commit still takes the solver's own act.
///
/// # Safety
/// The handle is live and exclusively owned.
#[no_mangle]
pub unsafe extern "C" fn m6h_preview_result(handle: *mut ShellHost, id: u64) -> i32 {
    unsafe {
        with_host(handle, |shell| {
            shell.answer = shell.turns_read()?.preview_result(id).map_err(session)?.canonical();
            Ok(())
        })
    }
}
