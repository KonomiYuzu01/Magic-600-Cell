//! The native host library of C9's product shell, step S2 of `renderer/shell/README.md` (a draft): c600-display's
//! host over the bridge, behind a C interface that the shell's C# side calls.
//!
//! Route B, accepted for now by the owner on 18 Nov 2026, pending three owner-machine checks: the shell loads
//! `sa2_interop.dll`, creates a context on the core's own device with `sa2_create`, attaches the surface beneath its
//! window, and hands this library the core's function table ([`CoreFunctions`]) and the context. Frames go to the
//! surface (`SA2_TARGET_SURFACE`). This library loads no library and calls no Windows function (CT-RPI-20). It starts
//! one process, the language runtime ([`m6h_load_runtime`]), through c600-runtime's parent side, which uses std's
//! portable process API, and one thread, which runs the view jobs in that process ([`view`]). With a preload
//! ([`m6h_preload`]) it also starts one thread for each model load, which ends with its load ([`preload`]). From the
//! first twist key on it keeps one thread that builds and checks twist adoptions, which starts a second thread for each
//! build's publication check (the `deferred` module); neither calls the core.
//!
//! Drafts that the sources leave open, each to be replaced by LP3's parts:
//! - One view, which shows the adopted state as one retained publication of every slot, visible and interactive.
//!   There is no picking or preview yet.
//! - Two views (ADR-D02 B18b, version 11, a candidate behind the shell's --d02): [`m6h_open_local`] opens Local
//!   ([`LOCAL`]) beside the view ([`VIEW`], Global). Each adoption publishes every open view from the same bundle, a
//!   preparation per view. With panes set ([`m6h_set_pane`]), [`m6h_frame`] draws them as one composite frame (the
//!   core's ABI 8), and only when every drawn live pane shows the adopted revision; until then it submits nothing
//!   and the surface keeps the last frame ([`M6hFrame::held`]), so a frame never mixes two revisions. A hidden Local
//!   ([`m6h_set_view_visible`]) gets no pane and no draw. With no pane set, frames are the one-view frames of before.
//!   Picks per view (B17) are not built: a pick on a composite frame will take surface coordinates and answer the
//!   view whose pane holds the point, beside [`m6h_frame`].
//! - The adopted state starts as the shipped model's solved state at engine revision [`ENGINE_REVISION`]. With a
//!   session open ([`m6h_open_session`], charter E2), each twist key the shell routes ([`m6h_key_down`]) that commits
//!   the puzzle's twist row (the [`turns`] module) adopts the layer's new head at the next engine revision and
//!   publishes the view again for it, so the view's output is never stale (RPI.13) for longer than its build and
//!   preparation take. A frame shows a press once its engine revision and its publication's revision have both
//!   reached the press's revision.
//! - The commit stays on the caller's thread and is durable when the key call returns; the head's engine bundle and
//!   publication are built and checked on a worker thread (the `deferred` module, 26 Nov 2026), and the first
//!   [`m6h_frame`] call that finds the build ended adopts and publishes them, so a twist no longer holds the frame
//!   thread for the build and its checks; after its submission a frame call waits briefly for a pending build.
//!   [`m6h_pump`] waits for a pending build first.
//! - The jumbled puzzle (LX-4's jumble-on half; a draft): a session opened with [`M6H_PUZZLE_JUMBLE_ON`] commits
//!   `jumble.on` at its start, and the host adopts the poses at the next engine revision as c600-display's posed row
//!   (J02: `jumble::posed` and `jumble::bundle`), with one posed primitive in the view's plan ([`adoption`]). The host
//!   context becomes c600-display's declared jumbling context for the menu's identity block, with the core's own
//!   support report. c600-render's bridge hands the core the bundle's pose arrays over the home labels, so each
//!   sticker keeps its colour and moves with its piece's pose, and draws every slot of the posed plan, none pickable.
//! - Charter E3 (a draft): the session may instead be an existing one, a copy of a session fixture ([`fixture`]),
//!   which the host adopts at the engine revision that counts the fixture's presses. [`m6h_load_runtime`] starts the
//!   language runtime's process and keeps it until the handle is destroyed. [`m6h_preload`] starts the model's loads
//!   before the shell has a core context, and [`m6h_create_preloaded`] and [`m6h_open_session`] join them.
//! - View jobs (C9 U8; the [`view`] module): [`m6h_run_view`] schedules a program text as the view's job and runs it
//!   in the runtime on a worker thread. A run that completes delivers the reference publication of the revision it
//!   was scheduled at, with the plan dependency `program` set to the hex SHA-256 of its text; its value is not drawn
//!   yet. The run serves no host row, its limits [`VIEW_LIMITS`], deadline [`VIEW_DEADLINE`] and output allowance
//!   [`VIEW_ALLOWANCE`] are declared values, and three refusal codes are the host's own (`m6h:` codes, not in chapter
//!   13's register). [`m6h_view_draft`] names the editor's digest without a run, so that the view shows stale output
//!   while the text differs from the one its publication came from. [`m6h_view_result`] reads a ticket's record:
//!   status, value digest, and the first confirmed frames that drew the run's publication or the draft's stale and
//!   current output.
//! - The host context is c600-display's declared fixture context, with the core's own support report in place of the
//!   declared one. Its tokens, words and stage signatures are fixtures, not the checked library's definitions, and the
//!   limit profile [`LIMITS`] is a declared value, not a measured one.
//! - Engine adoption goes through the host alone: `Host::adopt` validates the bundle and hands it to c600-render's
//!   bridge through c600-display's `Backend::adopt_engine`, and records the revision only once the core holds it.
//! - After a recovery, c600-display's `Host::recover` prepares the installed publication again for the new device
//!   when it is the library's newest one (RM.23). Otherwise the newest one was never installed (published or adopted
//!   while the device was lost), and the library publishes it again.
//! - LP4-3's write-check-run flow (a draft; version 7): with a session open, [`m6h_register_row`] registers a checked
//!   and activated user module's entry as a language overlay row with its key, [`m6h_palette`] reads the palette,
//!   [`m6h_invoke`] invokes a row from it, [`m6h_take_job`] and [`m6h_finish_job`] take and report a language row's
//!   program job, unless [`programs`] runs it, [`m6h_set_draft_word`] sets the editor's
//!   draft that `operation.preview`'s key reads, and [`m6h_set_focus`] tells the router whether a text field has the
//!   keyboard. The host builds the layer's word previews on its own calls ([`m6h_pump`], [`m6h_frame`], the key and
//!   palette calls), names the pending one in the view as the engine's preview display row (RM.9) and draws its effect
//!   in the preview panes ([`preview`]); [`m6h_read_presented`] reports every confirmed frame to the layer through the
//!   shell (RM.26, ONE.41), with the preview only when that frame drew it whole. The commit is the solver's key press
//!   (`operation.execute`, whose token the shell mints); a program never commits, and the runtime gets no token.
//!   [`m6h_answer`] gives the JSON answer of the last of these calls.
//! - K2 P1 (a draft; version 17): one reconciliation follows every key, invocation, finished job, playback step and
//!   recovery ([`turns`]); only a changed mechanical state reaches the adoption worker. The [`results`] module holds what
//!   it finds: a receipt for each command, the jobs with their typed results, and the checker's record. The
//!   [`lifecycle`] module opens durable solves and [`research`] is the research session's (K2 P8). Services and
//!   overlays install separately.
//!
//! Calls: a handle is used by one thread at a time, as the core's context is (a `sa2_create` context takes no lock,
//! and the caller serialises). Every function checks its pointers, catches a panic and answers a status code. A panic
//! poisons the handle: it then answers only [`M6H_E_POISONED`] until it is destroyed. Nothing here is Windows/DirectX,
//! input or performance evidence.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::ffi::c_void;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::ptr;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use c600_command::keys::{OnScreen, Place, Pressed, Route};
use c600_command::{
    word_draft, Error as LayerError, FrameChain, FrameStamp as LayerStamp, PresentedFrame as LayerFrame, ShownPreview,
};
use c600_display::array::Array;
use c600_display::codes;
use c600_display::host::{Backend, Host};
use c600_display::jumble as display_jumble;
use c600_display::pick::{LabelProjection, Partial, PresentedFrame, Projection};
use c600_display::plan::*;
use c600_display::produce::{self, full_set, GeometryInput};
use c600_display::receipt::Receipt as HostReceipt;
use c600_display::validate::{BoundArray, CheckedPublication, EngineBundle, LimitProfile};
use c600_display::{Error, Status as CommandStatus};
use c600_kernel::json::{self, Value};
use c600_kernel::{Kernel, LoadError, Snapshot};
use c600_render::abi::{
    piece_style_valid, Sa2Pane, Sa2RoleStyle, Sa2SceneLook, Sa2StatusStyle, Sa2ViewFocus, Sa2ViewLayout, Sa2ViewShape, Sa2ViewStyle,
    StickerColours, PANES_MAX, PIECES, SLICE_OFF, SLOTS, STATUS_WORDS, STICKER_CLASSES, STYLE_CHANNEL_STATUS,
    STYLE_SLOTS, TARGET_SURFACE, VIEW_PAN_MAX,
};
use c600_render::backend::PickTicket;
use c600_render::{DisplayTime, PaneSpec, RenderBackend};
pub use c600_render_ffi::CoreFunctions;
use c600_render_ffi::DllCore;

pub mod acts;
pub mod backup;
pub mod charts;
pub mod computing;
mod deferred;
mod evidence;
pub use evidence::{m6h_evidence, m6h_evidence_named};
pub mod films;
pub mod filters;
mod find;
pub mod fixture;
mod further_views;
mod grip;
pub mod held;
pub mod jumble;
mod keys;
pub mod lessons;
pub mod lifecycle;
pub mod observation;
pub mod overlay;
pub mod own_stage;
pub mod own_views;
pub mod panels;
pub mod past;
pub mod pictures;
pub mod place;
pub mod preload;
pub mod preview;
pub mod programs;
pub mod readings;
pub mod reads;
pub mod research;
pub mod results;
mod roles;
mod route;
pub mod services;
mod setups;
pub mod solve_pictures;
pub mod solves;
pub mod turns;
pub mod view;
use c600_run::meter::Amounts;
use c600_runtime::parent::{Config as RuntimeConfig, Runtime};
use c600_tools::modules::{Identity, ModuleRun};
use evidence::Fate;
use keys::{Landing, Wait};
use preload::{ExactLoad, Preload};
use results::{refused, Refusal, Step};
use turns::{Head, Opening, Pending, Press, Puzzle, Turns};

/// The version of this C interface. The shell refuses a library that answers another. Version 2 added the frame's
/// revisions and the session calls; version 3 the session fixture and the runtime; version 4 the view jobs; version 5
/// the session's puzzle; version 6 the preload; version 7 LP4-3's write-check-run flow; version 8 the head's state
/// digests ([`m6h_state_digest`], ADR-D02 B5); version 9 a view's shape ([`m6h_set_view_shape`], ADR-D02, over the
/// core's ABI 6); version 10 the piece style and the style slots ([`m6h_set_piece_style`], [`m6h_set_view_style`],
/// ADR-D02 B14, over the core's ABI 7); version 11 Local and the composite frame ([`m6h_open_local`],
/// [`m6h_set_view_camera`], [`m6h_set_view_visible`], [`m6h_set_pane`], [`m6h_clear_pane`] and [`M6hFrame`]'s pane
/// count and held flag, ADR-D02 B18b, over the core's ABI 8); version 12 a view's focus ([`m6h_set_view_focus`],
/// ADR-D02 B18c, over the core's ABI 9); version 13 a view's layout ([`m6h_set_view_layout`], ADR-D02 B23, over the
/// core's ABI 10); version 14 picks in Jumble ([`m6h_pick_request`] and [`m6h_pick_poll`], ADR-D02 B17); version 15
/// the key queue off the frame thread ([`m6h_key_post`], [`m6h_key_poll`], [`m6h_key_row`] and [`m6h_key_drain`],
/// brief SF2); version 16 a view's pan ([`m6h_set_view_pan`], the owner's item of 1 December 2026, over the core's
/// ABI 11); version 17 the receipts, the jobs and the checker's record ([`results`], K2 P1), and the facts of a press
/// ([`m6h_press_facts`] and [`m6h_key_post_as`], K2 P4); version 18 where a turn goes, in each key's answer
/// ([`M6hKey::route`], [`M6hKeyAnswer::route`]) and in the facts of a press ([`M6hPressFacts::route`]), whose row grew;
/// version 19 the third history (ADR-D01.14): what an action answers has the desk's place beside those of the moves and of
/// the layout, a page of history lists it, and [`readings`] has the kinds of the round of the ADR changes.
pub const M6H_ABI_VERSION: u32 = 19;

pub const M6H_OK: i32 = 0;
/// A null or malformed argument.
pub const M6H_E_INVALID_ARGUMENT: i32 = 1;
/// The shipped model did not load from the assets folder.
pub const M6H_E_MODEL: i32 = 2;
/// The core or the bridge refused to bind the context.
pub const M6H_E_CORE: i32 = 3;
/// The display host refused; [`m6h_last_error`] gives the reason.
pub const M6H_E_HOST: i32 = 4;
/// The renderer is unavailable, for example after the device was lost, or the picture of a commit failed (the text then
/// begins "display awaiting recovery"); [`m6h_recover`] may bring it back.
pub const M6H_E_UNAVAILABLE: i32 = 5;
/// An earlier call panicked; only [`m6h_last_error`] and [`m6h_destroy`] are left.
pub const M6H_E_POISONED: i32 = 6;
/// The session did not open, is already open, or is not open; [`m6h_last_error`] gives the reason.
pub const M6H_E_SESSION: i32 = 7;
/// The language runtime did not start, or the handle has started one already; [`m6h_last_error`] gives the reason.
pub const M6H_E_RUNTIME: i32 = 8;

/// [`M6hKey::press`]: the key-down was no measured press (no twist key, or a repeat).
pub const M6H_PRESS_NONE: u32 = 0;
/// [`M6hKey::press`]: a twist key committed the puzzle's twist row: `twist.apply`, or `jumble.twist.menu` with Jumble
/// on.
pub const M6H_PRESS_COMMITTED: u32 = 1;
/// [`M6hKey::press`]: a twist key that the router or the layer refused; the head did not change.
pub const M6H_PRESS_REFUSED: u32 = 2;
/// [`M6hKey::press`]: no measured press, but another row changed the state (the draft map's `session.undo` and
/// `session.redo`). The host adopts and shows the new state, and the close is checked against the journal
/// ([`m6h_close_session`]).
pub const M6H_PRESS_OTHER: u32 = 3;

/// [`m6h_open_session`]'s `puzzle`: 600-cell-Full with Jumble off, the shell's `jumble-off` (index 0 of its
/// `EventLog.Puzzles`).
pub const M6H_PUZZLE_JUMBLE_OFF: u32 = 0;
/// [`m6h_open_session`]'s `puzzle`: the jumbled puzzle, the shell's `jumble-on` (index 1 of its `EventLog.Puzzles`).
pub const M6H_PUZZLE_JUMBLE_ON: u32 = 1;

/// [`m6h_set_focus`]'s `focus`: the puzzle views and the workspace, where no field takes keys.
pub const M6H_FOCUS_PUZZLE: u32 = 0;
/// [`m6h_set_focus`]'s `focus`: a text field other than the editor's, which keeps the keys it takes.
pub const M6H_FOCUS_TEXT: u32 = 1;
/// [`m6h_set_focus`]'s `focus`: the code editor, a text field with its own preview and commit keys (ADR-D03.32).
pub const M6H_FOCUS_EDITOR: u32 = 2;
/// [`m6h_set_focus`]'s `focus`: a view of the puzzle.
pub const M6H_FOCUS_VIEW: u32 = 3;
/// [`m6h_set_focus`]'s `focus`: a panel, whose list takes the navigation keys.
pub const M6H_FOCUS_PANEL: u32 = 4;

/// [`M6hPressFacts::screen`]: no preview was on the screen.
pub const M6H_SCREEN_NOTHING: u32 = 0;
/// [`M6hPressFacts::screen`]: the preview that [`M6hPressFacts::preview`] names was on the screen.
pub const M6H_SCREEN_PREVIEW: u32 = 1;
/// [`M6hPressFacts::screen`]: the preview that [`M6hPressFacts::preview`] names was on the screen, but not yet for the
/// time after which it can be committed (ADR-D01.9). The key can cancel it and commits nothing.
pub const M6H_SCREEN_SETTLING: u32 = 2;

/// [`M6hKey::route`], [`M6hKeyAnswer::route`] and [`M6hPressFacts::route`]: the active phase of the draft is Prepare. 0 is
/// no route.
pub const M6H_ROUTE_PREPARE: u32 = 1;
/// As [`M6H_ROUTE_PREPARE`]: the active phase is Core.
pub const M6H_ROUTE_CORE: u32 = 2;
/// As [`M6H_ROUTE_PREPARE`]: the active phase is Cleanup.
pub const M6H_ROUTE_CLEANUP: u32 = 3;
/// Added to the phase while a turn goes into it. Without it a turn goes to the puzzle.
pub const M6H_ROUTE_DRAFT: u32 = 4;

/// [`M6hViewResult::status`]: the run has not ended yet.
pub const M6H_VIEW_STATUS_PENDING: u32 = 0;
/// [`M6hViewResult::status`]: the run's publication was installed; a draft is recorded at once.
pub const M6H_VIEW_STATUS_PUBLISHED: u32 = 1;
/// [`M6hViewResult::status`]: the run ended without a publication; [`m6h_last_error`] gives its code and reason.
pub const M6H_VIEW_STATUS_REFUSED: u32 = 2;
/// [`M6hViewResult::kind`]: a run of [`m6h_run_view`].
pub const M6H_VIEW_KIND_RUN: u32 = 0;
/// [`M6hViewResult::kind`]: a draft of [`m6h_view_draft`].
pub const M6H_VIEW_KIND_DRAFT: u32 = 1;

/// The first [`ShellHost::pressed`]: no place told, and no preview on the screen.
const NO_PRESS: Pressed = Pressed { place: None, preview: OnScreen::Nothing, route: None };

/// The place that `focus`, one of [`m6h_set_focus`]'s values, names.
fn place_of(focus: u32) -> Result<Option<Place>, Failure> {
    match focus {
        M6H_FOCUS_PUZZLE => Ok(None),
        M6H_FOCUS_TEXT => Ok(Some(Place::Field)),
        M6H_FOCUS_EDITOR => Ok(Some(Place::Editor)),
        M6H_FOCUS_VIEW => Ok(Some(Place::View)),
        M6H_FOCUS_PANEL => Ok(Some(Place::Panel)),
        other => Err((M6H_E_INVALID_ARGUMENT, format!("{other} is not a focus of this interface"))),
    }
}

/// Whether a press was made in a text field, the editor's included.
fn in_text(pressed: &Pressed) -> bool {
    pressed.place.is_some_and(Place::takes_text)
}

/// The one view of the draft: Global.
pub const VIEW: ViewId = ViewId(1);
/// Local, the second view (ADR-D02 B18b; [`m6h_open_local`]).
pub const LOCAL: ViewId = ViewId(2);
/// The solver's own view of the live state ([`own_stage`]): the only one that a stage of the solver can be put into.
pub const OWN: ViewId = ViewId(3);
/// The panes of a composite frame ([`m6h_set_pane`]; the core's `SA2_PANES_MAX`).
pub const M6H_PANES_MAX: u32 = 4;
/// The engine revision of the adopted state.
pub const ENGINE_REVISION: u64 = 1;
/// The declared limit profile of the draft, not a measured one.
pub const LIMITS: &str = "shell-draft/1";
/// A view job's run limits: declared draft values, not measured ones.
pub const VIEW_LIMITS: Amounts = Amounts { steps: 1 << 32, kernel_cost: 1 << 40, memory: 1 << 32, output: 1 << 26 };
/// A view job's wall-clock safety stop (KN7.10), a draft value.
pub const VIEW_DEADLINE: Duration = Duration::from_secs(60);
/// The output allowance of a view job's publication in canonical bytes, a draft value: 16 MiB, about ten times the
/// 1,561,680 bytes that the reference publication of the shipped model with a `program` dependency measured on
/// 19 Nov 2026.
pub const VIEW_ALLOWANCE: u64 = 1 << 24;

/// How long a frame call waits in all, for the display and then, after its submission, for a twist's head that the
/// adoption worker is still building ([`m6h_frame`]): about one build of a head on the owner's machine (10.7 ms on
/// 26 November 2026, real core). SF6 (27 November 2026): only a call whose submission did not wait for the display
/// ([`deferred::after_submission`]) waits and adopts after it, until this long after the call began.
const POST_SUBMIT_WAIT: Duration = Duration::from_millis(12);

const IDENTITY: [f32; 16] = [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0];

/// A submitted frame, as [`m6h_frame`] writes it: the fields of charter E2's `frame` row that the host knows.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct M6hFrame {
    /// The host's frame sequence: the frame's id in the shell's logs.
    pub sequence: u64,
    pub device_epoch: u64,
    pub surface: u64,
    /// The engine revision whose labels the frame draws (the stamp's).
    pub engine_revision: u64,
    /// The engine revision of the publication the frame draws, or 0 when it draws none.
    pub publication_revision: u64,
    /// The panes of a composite frame (version 11), or 0 for a one-view frame.
    pub panes: u32,
    /// 1 when no live pane was drawn or a drawn live pane did not show the adopted revision yet (version 11):
    /// the surface keeps the last frame, which the other fields name (all 0 before the first frame).
    pub held: u32,
}

const _: () = assert!(std::mem::size_of::<M6hFrame>() == 48);

#[doc(hidden)]
pub use c600_overlay::file::watch_patience;

/// What a test does on a worker's thread before the worker goes on, to hold it there.
#[doc(hidden)]
pub type WorkerWatch = Arc<dyn Fn() + Send + Sync>;

/// [`M6hPick::state`]: the ID pass has not answered yet.
pub const M6H_PICK_PENDING: u32 = 0;
/// [`M6hPick::state`]: the pick is answered; [`M6hPick::hit`] says whether a sticker was under the point.
pub const M6H_PICK_READY: u32 = 1;
/// [`M6hPick::state`]: the pick is dropped: the core found its frame's bindings moved, or the head moved past the
/// revision the frame drew, so the sticker under the point may no longer be the one it showed.
pub const M6H_PICK_STALE: u32 = 2;
/// [`M6hPick::slot`] when there is none: no hit, or a piece off the lattice.
pub const M6H_NONE: u32 = u32::MAX;

/// What [`m6h_pick_poll`] answers (version 14, ADR-D02 B17): the sticker under the point, its piece and the
/// slot it occupies at the revision the frame drew, through the base or posed projection.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct M6hPick {
    /// [`M6H_PICK_PENDING`], [`M6H_PICK_READY`] or [`M6H_PICK_STALE`].
    pub state: u32,
    /// 1 when the ID pass found a sticker of the view at the point (ready picks only).
    pub hit: u32,
    /// The view whose pane holds the point (of a composite frame), or the view of a one-view frame.
    pub view: u64,
    /// The engine revision the picked frame drew.
    pub engine_revision: u64,
    /// The sticker hit, as its home slot; [`M6H_NONE`] without a hit.
    pub sticker: u32,
    /// The sticker's piece; [`M6H_NONE`] without a hit.
    pub piece: u32,
    /// The slot the sticker occupies at that revision; [`M6H_NONE`] without a hit or for a piece off the lattice,
    /// which has no slot (none is invented). In a pane of the state after a preview it is the slot where that picture
    /// has the sticker, and [`M6H_NONE`] partway through a letter, in a repair and once the preview is another one.
    pub slot: u32,
    /// 1 when the piece's pose is on the lattice.
    pub lattice: u32,
}

impl Default for M6hPick {
    fn default() -> M6hPick {
        M6hPick {
            state: M6H_PICK_PENDING,
            hit: 0,
            view: 0,
            engine_revision: 0,
            sticker: M6H_NONE,
            piece: M6H_NONE,
            slot: M6H_NONE,
            lattice: 0,
        }
    }
}

const _: () = assert!(std::mem::size_of::<M6hPick>() == 40);
const _: () = assert!(M6H_PANES_MAX == PANES_MAX);

/// What [`m6h_key_down`] did with one key-down.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct M6hKey {
    /// [`M6H_PRESS_NONE`], [`M6H_PRESS_COMMITTED`], [`M6H_PRESS_REFUSED`] or [`M6H_PRESS_OTHER`].
    pub press: u32,
    /// Where the next turn goes: a phase, [`M6H_ROUTE_PREPARE`] to [`M6H_ROUTE_CLEANUP`], and [`M6H_ROUTE_DRAFT`] more
    /// while turns go into it.
    pub route: u32,
    /// The engine revision of the session's head after the key: for a committed press, the revision that shows it.
    /// Its adoption may still be pending when the call returns ([`m6h_key_down`]); when a later key replaces the head
    /// first, that revision is never adopted, and the frames go on to the later one, which shows this press as well.
    pub engine_revision: u64,
}

/// One confirmed presentation (RM.26), as [`m6h_read_presented`] writes it.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct M6hPresented {
    /// The host's frame sequence, as [`m6h_frame`] answered it.
    pub sequence: u64,
    pub device_epoch: u64,
    pub surface: u64,
    pub engine_revision: u64,
    /// The camera version the frame drew, as [`m6h_set_camera`] counts it.
    pub camera: u64,
    /// The SyncQPCTime of the statistics row that confirmed the frame, in QPC ticks (charter E2's display time).
    pub display_qpc: u64,
}

/// A view job's record, as [`m6h_view_result`] writes it. 104 bytes; `reserved` keeps the layout free of padding.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct M6hViewResult {
    /// [`M6H_VIEW_STATUS_PENDING`], [`M6H_VIEW_STATUS_PUBLISHED`] or [`M6H_VIEW_STATUS_REFUSED`].
    pub status: u32,
    /// [`M6H_VIEW_KIND_RUN`] or [`M6H_VIEW_KIND_DRAFT`].
    pub kind: u32,
    /// The engine revision adopted at the call: the revision a run's publication shows.
    pub revision: u64,
    /// The SHA-256 of the run's source text, or the draft's digest.
    pub source_digest: [u8; 32],
    /// A run's: the first confirmed frame that drew its publication. A draft's: the first confirmed frame after the
    /// draft that drew stale output. 0 until known.
    pub frame: u64,
    /// A draft's: the first confirmed frame after `frame` whose output was no longer stale; 0 until known.
    pub cleared_frame: u64,
    /// 1 when the run completed with a value.
    pub has_value: u32,
    pub reserved: u32,
    /// The SHA-256 of the completed run's value bytes (its canonical output unit).
    pub value_sha256: [u8; 32],
}

const _: () = assert!(std::mem::size_of::<M6hViewResult>() == 104);

impl M6hPresented {
    /// The row of `frame`, which the core confirmed at `time`; both come from one read of the core's rows.
    fn new(frame: &PresentedFrame, time: &DisplayTime) -> Result<M6hPresented, Failure> {
        let s = &frame.stamp;
        if (time.sequence, time.device_epoch, time.surface) != (s.sequence, s.device_epoch, s.surface) {
            return Err((M6H_E_HOST, "a display time names another frame than its presentation".to_owned()));
        }
        Ok(M6hPresented {
            sequence: s.sequence,
            device_epoch: s.device_epoch,
            surface: s.surface,
            engine_revision: s.engine_revision,
            camera: s.camera,
            display_qpc: time.display_qpc,
        })
    }
}

/// What a handle points to.
pub struct ShellHost {
    further: std::sync::Weak<std::sync::Mutex<further_views::Open>>,
    /// What asks for the open session's documents to be written, also while `turns` is with its worker.
    texts: Option<c600_session::documents::keeper::Bell>,
    /// The lifetime of a binding, independent of the session's journal identity.
    opening: String,
    host: Host<RenderBackend<DllCore>>,
    kernel: Arc<Kernel>,
    geometry: GeometryInput,
    assets: PathBuf,
    /// The exact model's load that [`m6h_preload`] started for the session, until [`m6h_open_session`] takes it.
    exact: Option<ExactLoad>,
    /// ADR-D02 B22 item 1: the cell centres and slot pieces of the per-revision chart assignment, or `None` when they
    /// did not load (Global's charts then stay with the core's Hopf-coordinate choice).
    charts: Option<Arc<charts::ChartModel>>,
    publication: Publication,
    next_command: u64,
    /// The adopted engine revision, and each adopted revision's state digest.
    revision: u64,
    digests: BTreeMap<u64, String>,
    /// The newest engine revision handed to a head: the adopted one, or one whose adoption is pending.
    assigned: u64,
    /// The newest revision handed to the adoption worker whose build the host has not taken yet.
    awaited: Option<u64>,
    /// ADR-D02 B18 rest: a transform named for a revision handed out but not adopted yet (a sweep's phase 0), set
    /// with that revision's adoption ([`m6h_set_transform`]).
    pending_transform: Option<PendingTransform>,
    /// Checkpoint C3.2 (finding F1, 27 November 2026): a piece style named for a revision handed out but not adopted
    /// yet, by channel (fill, outline, slice, ADR-D01.65's status), set with that revision's adoption
    /// ([`m6h_set_piece_style`]).
    pending_styles: [Option<(u64, Option<Vec<u8>>)>; 4],
    /// The thread that builds twist adoptions off the frame thread ([`deferred`]), from the first twist on.
    adoptions: Option<deferred::Worker>,
    /// The newest head whose picture failed (K2 P1), until a newer one is installed.
    awaiting: Option<Awaiting>,
    /// The engine revisions that [`m6h_recover`] handed to a head that had one already.
    again: Vec<u64>,
    /// The first engine revision of the open session, and how many more than its own changes that one counts (an
    /// earlier session's).
    start: u64,
    offset: u64,
    /// The position a retired session ended at ([`ShellHost::retire_session`]), for the next one's receipt.
    retired: Option<c600_command::Position>,
    turns: Option<Turns>,
    /// K2 P1: the receipts, the finished jobs' results and the checker's record ([`results`]).
    results: results::Results,
    /// What the packages' own modules keep.
    pub lifecycle: lifecycle::Lifecycle,
    /// The solve that is being opened beside this one ([`lifecycle::m6h_lifecycle_start`]).
    openings: lifecycle::Openings,
    /// The 0.4 solve that is looked at or imported ([`lifecycle::import`]).
    imports: lifecycle::Imports,
    pub research: research::Research,
    pub observation: observation::Observation,
    /// K2: what the read of a piece's place keeps ([`place`]).
    places: place::Places,
    /// K2: the look at the user's solves ([`solves`]).
    solves: solves::Solves,
    /// K2: the look at a backup ([`backup`]).
    looks: backup::Looks,
    /// The pictures of notebooks that the window asked for, and those that it puts in ([`pictures`]).
    pictures: pictures::Pictures,
    /// K2: the levels that the solver passed ([`lessons`]).
    marks: c600_overlay::Marks,
    /// What they used and made of the lessons ([`lessons::used`]).
    uses: c600_overlay::Uses,
    /// The opening in which the solver gave a command a key of their own last ([`overlay`]), for a level that asks for it,
    /// and the command.
    gave_key: Option<(String, String)>,
    /// What is computed of a jumbled state for the check of a level.
    facts: lessons::facts::Facts,
    pub jumble: jumble::Jumble,
    pub(crate) overlay: Option<overlay::Overlay>,
    /// Brief SF2: the posted keys, the batch in flight (which holds `turns` meanwhile) and the answers to poll.
    keys: keys::Keys,
    /// What a key pressed now is handed over with (P4-02): the place that has the focus, which outlasts a session, and
    /// the preview that the newest confirmed frame showed. [`ShellHost::press_now`] adds whether it had its time.
    pressed: Pressed,
    /// Since when the frames have shown what [`ShellHost::pressed`] says.
    seen_since: Instant,
    /// The correctness control's record, once [`m6h_close_session`] made it.
    check: String,
    /// The language runtime's process, its program path, and the kernel check proof, once [`m6h_load_runtime`] started
    /// it and until the first view job moves them to the worker; dropping it ends the process.
    runtime: Option<(Runtime, PathBuf, overlay::Gate)>,
    /// The command of the newest reference publication ([`ShellHost::publish`]).
    reference: Option<CommandId>,
    /// ADR-D02 B18b: the open views beside Global. Local is never closed; the own view is.
    beside: BTreeMap<ViewId, Beside>,
    /// ADR-D02 B18b: the pane table, by pane index ([`m6h_set_pane`]); empty for one-view frames.
    panes: [Option<Pane>; M6H_PANES_MAX as usize],
    /// The style slots that draw a slice of the puzzle ([`m6h_set_view_style`]). A filter that hides pieces cuts nothing:
    /// the window tells how many of them a preview moves, and the solver goes on working with it.
    sliced: [bool; STYLE_SLOTS as usize],
    /// The views whose focus leaves out the stickers far from its pole ([`m6h_set_view_focus`]).
    cropped: BTreeSet<ViewId>,
    /// The last frame submitted, which a held frame names.
    last_frame: M6hFrame,
    /// The window's size and the pane that each view had in the last submission; none for a one-view frame.
    last_seats: ((u32, u32), Vec<Sa2Pane>),
    /// Reference rectangles of the last submission, independent of subsequent pane edits and holds.
    last_references: Vec<Sa2Pane>,
    /// ADR-D02 B17: each live pick's ticket, the engine revision its frame drew and what that frame had of a preview.
    picks: BTreeMap<u64, (u64, preview::Seen)>,
    views: view::Views,
    presented: VecDeque<M6hPresented>,
    /// The engine's pending preview the view shows ([`ShellHost::sync_preview`]).
    shown: Option<Pending>,
    preview: preview::PreviewDrawing,
    /// The JSON answer of the last call of the write-check-run flow ([`m6h_answer`]).
    answer: String,
    error: String,
    poisoned: bool,
    /// The editor's document and the threads of the programs' runs, which outlive a session ([`programs`]).
    bench: programs::Bench,
    /// K2 pose-tree jobs in the own-views panel ([`own_views::PoseTrees`]).
    trees: own_views::PoseTrees,
    /// K2 past pane: reference slots, off-thread bundle worker and record pane bindings ([`past`]).
    past: past::Past,
    solve_pictures: solve_pictures::Pictures,
    own: own_stage::OwnStage,
    /// The view runs that the record of the run has no end of yet, by ticket.
    viewed: Vec<(u64, evidence::Work)>,
    /// Drops last: the last host's end is the end of the record.
    _recorded: evidence::Host,
}

/// A commit whose picture failed (K2 P1): the engine revision handed to its head, and why. The commit stays; the calls
/// that draw answer [`M6H_E_UNAVAILABLE`] until a newer head is installed, such as [`m6h_recover`]'s.
struct Awaiting {
    revision: u64,
    reason: String,
}

/// One pane of the pane table: a view drawn into a rectangle of the surface, in surface pixels, with a style slot.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Pane {
    view: ViewId,
    reference: u64,
    x: i32,
    y: i32,
    width: u32,
    height: u32,
    style: u32,
    /// ADR-D02 B21: the core's pane flags (`m6h_set_pane_flags`); a new pane starts at 0.
    flags: u32,
}

impl Pane {
    /// The rectangle as the core's pane, for its geometry checks.
    fn rect(&self) -> Sa2Pane {
        Sa2Pane { x: self.x, y: self.y, width: self.width, height: self.height, ..Sa2Pane::default() }
    }

    /// Whose picture stands where.
    fn seat(&self) -> Sa2Pane {
        Sa2Pane { view: self.view.0, ..self.rect() }
    }
}

type Failure = (i32, String);

thread_local! {
    /// Why the last [`m6h_create`] on this thread failed.
    static CREATE_ERROR: RefCell<String> = const { RefCell::new(String::new()) };
}

fn host_error(error: Error) -> Failure {
    let code = if error.code == codes::RENDERER_UNAVAILABLE { M6H_E_UNAVAILABLE } else { M6H_E_HOST };
    let context: Vec<String> = error.context.iter().map(|(k, v)| format!("{k}={v}")).collect();
    (code, if context.is_empty() { error.to_string() } else { format!("{error} ({})", context.join(", ")) })
}

fn model_error(error: LoadError) -> Failure {
    (M6H_E_MODEL, format!("the shipped model did not load: {}", error.0))
}

/// RM.16's engine bundle of `state`: its labels, every slot visible and interactive.
pub fn engine_bundle(state: &Snapshot, revision: &RevisionRef) -> EngineBundle {
    let set = full_set();
    retained_bundle(&produce::retained(state, &set, &set, Vec::new()), revision)
}

/// The engine bundle of a retained input of every slot: its labels, visibility and interaction arrays (shared, not
/// copied), bound to `revision`.
fn retained_bundle(input: &RetainedInput, revision: &RevisionRef) -> EngineBundle {
    let arrays = [("labels", &input.labels), ("visibility", &input.visibility), ("interaction", &input.interaction)];
    let bound = |(name, array): (&str, &Array)| BoundArray {
        name: name.to_owned(),
        revision: revision.state,
        array: array.clone(),
    };
    EngineBundle { revision: revision.clone(), arrays: arrays.into_iter().map(bound).collect() }
}

/// The adoption of `head` at engine revision `revision`: its revision reference, its engine bundle and the view's
/// primitive. With Jumble off they are RM.16's labels and one retained primitive of every slot, each visible and
/// interactive. With Jumble on they are J02's posed row, bound to the revision, and one posed primitive of it; a posed
/// row that lacks data answers [`M6H_E_HOST`], and nothing is built from it.
pub fn adoption(
    geometry: &GeometryInput,
    head: &Head,
    revision: u64,
) -> Result<(RevisionRef, EngineBundle, Primitive), (i32, String)> {
    match head {
        Head::Retained(state) => {
            let base = produce::revision(&geometry.identity, revision, state);
            let set = full_set();
            // One retained input serves the bundle and the primitive: the same arrays, built once.
            let input = produce::retained(state, &set, &set, Vec::new());
            let bundle = retained_bundle(&input, &base);
            Ok((base, bundle, Primitive::Retained(input)))
        }
        Head::Jumbled(exact, state) => {
            let base = display_jumble::revision(exact, state, revision);
            let posed = display_jumble::posed(exact, state)
                .map_err(|missing| (M6H_E_HOST, format!("the posed row lacks data: {missing:?}")))?;
            let bundle = display_jumble::bundle(&base, &posed);
            Ok((base, bundle, Primitive::Posed(posed)))
        }
    }
}

/// The draft's publication of [`VIEW`] at `base`: one plan with the one primitive of [`adoption`], and no instances.
/// Its geometry binding names `base`'s identity block with the verified geometry's digests.
pub fn publication(geometry: &GeometryInput, primitive: Primitive, base: &RevisionRef) -> Publication {
    let plan = DisplayPlan {
        plan: PlanId(1),
        base: base.clone(),
        subject: StateRef::Snapshot(base.clone()),
        derivation: None,
        reachability: None,
        dimension: 4,
        geometry: GeometryBinding { identity: base.identity.clone(), digests: geometry.digests() },
        primitives: vec![primitive],
        charts: Vec::new(),
        instances: Vec::new(),
        source_map: MapId(1),
        precision: "binary32".to_owned(),
        dependencies: BTreeMap::from([("state".to_owned(), base.state.to_string())]),
    };
    let map =
        SourceMap { map: MapId(1), plan: PlanId(1), base: base.clone(), sources: Vec::new(), entries: BTreeMap::new() };
    Publication {
        target: VIEW,
        base: base.clone(),
        nodes: Vec::new(),
        plans: vec![plan],
        maps: vec![map],
        sources: BTreeMap::new(),
    }
}

/// `publication` for another view: the same plans and maps, targeted at it (ADR-D02 B18b).
pub fn publication_for(view: ViewId, publication: &Publication) -> Publication {
    Publication { target: view, ..publication.clone() }
}

/// An open view beside Global: whether it is drawn, and the command of its newest reference publication.
#[derive(Clone, Copy, Debug, Default)]
struct Beside {
    visible: bool,
    reference: Option<CommandId>,
}

impl ShellHost {
    fn create(core: DllCore, loads: Preload, preview: preview::PreviewDrawing) -> Result<ShellHost, Failure> {
        let Preload { assets, kernel, geometry, exact } = loads;
        let kernel = Arc::new(kernel.join().map_err(model_error)?);
        let geometry = geometry.join().map_err(model_error)?;
        let overlay = Refusal::optional(overlay::start(&assets, &kernel)).map_err(refused)?;
        let head = Head::Retained(kernel.solved());
        let (base, bundle, primitive) = adoption(&geometry, &head, ENGINE_REVISION)?;
        let limits = LimitProfile::uniform(LIMITS, 1 << 40);
        let mut backend = RenderBackend::new(core, limits.clone()).with_retained_sticker_ids();
        backend.adopt_engine(&bundle).map_err(host_error)?;
        let support = backend.describe_backend().map_err(host_error)?;
        backend.set_frame_target(TARGET_SURFACE);
        backend.set_camera_matrix(VIEW, 0, IDENTITY);
        let mut ctx = produce::fixture_context(&geometry, limits);
        ctx.support = support;
        let mut host = Host::new(backend, ctx, base.clone());
        host.open_view(VIEW).map_err(host_error)?;
        let bench = programs::Bench::of(&assets);
        let mut shell = ShellHost {
            further: Default::default(),
            texts: None,
            opening: services::fresh_opening(),
            host,
            publication: publication(&geometry, primitive, &base),
            charts: charts::ChartModel::load(&geometry, &assets).ok().map(Arc::new),
            kernel,
            geometry,
            assets,
            exact,
            next_command: 1,
            revision: ENGINE_REVISION,
            digests: BTreeMap::from([(ENGINE_REVISION, head.digest())]),
            assigned: ENGINE_REVISION,
            awaited: None,
            pending_transform: None,
            pending_styles: [None, None, None, None],
            adoptions: None,
            awaiting: None,
            again: Vec::new(),
            start: ENGINE_REVISION,
            offset: 0,
            retired: None,
            turns: None,
            results: results::Results::default(),
            lifecycle: lifecycle::Lifecycle::default(),
            openings: lifecycle::Openings::default(),
            imports: lifecycle::Imports::default(),
            research: research::Research::default(),
            observation: observation::Observation::default(),
            places: place::Places::default(),
            solves: solves::Solves::default(),
            marks: c600_overlay::Marks::default(),
            uses: c600_overlay::Uses::default(),
            gave_key: None,
            facts: lessons::facts::Facts::default(),
            looks: backup::Looks::default(),
            pictures: pictures::Pictures::default(),
            jumble: jumble::Jumble::default(),
            overlay,
            keys: keys::Keys::default(),
            pressed: NO_PRESS,
            seen_since: Instant::now(),
            check: String::new(),
            runtime: None,
            reference: None,
            beside: BTreeMap::new(),
            panes: [None; M6H_PANES_MAX as usize],
            sliced: [false; STYLE_SLOTS as usize],
            cropped: BTreeSet::new(),
            last_frame: M6hFrame::default(),
            last_seats: Default::default(),
            last_references: Vec::new(),
            picks: BTreeMap::new(),
            views: view::Views::default(),
            presented: VecDeque::new(),
            shown: None,
            preview,
            answer: String::new(),
            error: String::new(),
            poisoned: false,
            bench,
            trees: own_views::PoseTrees::default(),
            past: past::Past::default(),
            solve_pictures: solve_pictures::Pictures::default(),
            own: own_stage::OwnStage::default(),
            viewed: Vec::new(),
            _recorded: evidence::Host::new()?,
        };
        shell.publish()?;
        Ok(shell)
    }

    /// Adopts `head` at engine revision `revision`, which must follow the adopted one, on the calling thread: builds
    /// and checks it as the adoption worker does ([`deferred::build`]), then installs it ([`ShellHost::install`]).
    fn adopt(&mut self, head: &Head, revision: u64) -> Result<u64, Failure> {
        let job = deferred::Job {
            revision,
            head: head.clone(),
            ctx: self.host.ctx.clone(),
            beside: self.beside.keys().copied().collect(),
            charts: self.charts.clone(),
        };
        let built = deferred::build(&self.geometry, job)?;
        self.install(built)
    }

    /// Installs a built head at its engine revision, which must follow the adopted one: the display host adopts its
    /// checked bundle and hands it to the core, which holds it from here on, and the view is published for it with
    /// its checked publication ([`adoption`]). A head under another identity block than the host context's (the
    /// jumbled puzzle's poses after the solved labels) then gives the host that block's declared context, with the
    /// core's own support report, read before the adoption. A view job that read the old revision ends
    /// `KN7:cancelled.revision_replaced` ([`ShellHost::replace_runs`]). While the device is lost the publication waits
    /// for [`m6h_recover`], which publishes it. A host or core that refuses the bundle changes nothing.
    fn install(&mut self, built: deferred::Built) -> Result<u64, Failure> {
        let deferred::Built { revision, digest, ctx, bundle, publication, checked, checked_beside, charts } = built;
        if revision <= self.revision {
            return Err((M6H_E_HOST, format!("engine revision {revision} does not follow {}", self.revision)));
        }
        let ctx = match ctx {
            Some(mut ctx) => {
                ctx.support = self.host.backend.describe_backend().map_err(host_error)?;
                Some(ctx)
            }
            None => None,
        };
        self.host.adopt_checked(&bundle).map_err(host_error)?;
        if let Some(ctx) = ctx {
            self.host.ctx = ctx;
        }
        self.revision = revision;
        // A direct opening can install before begin_session assigns the revision.
        if revision <= self.assigned { self._recorded.adopted(revision, &digest); }
        self.assigned = self.assigned.max(revision);
        self.digests.insert(revision, digest);
        // ADR-D02 B22 item 1: the revision's chart channel, fixed by the build. A refusal only leaves Global's charts
        // to the core's Hopf-coordinate choice for this revision.
        if let Some(charts) = &charts {
            let _ = self.host.backend.set_charts(revision, Some(charts));
        }
        // ADR-D02 B18 rest: a transform the shell named for this revision before its adoption is set with it, so the
        // revision's first frame draws the sweep's phase 0, never the end pose first. A failure only loses the sweep's
        // start: the shell sets the transform again at its next step. One for a later revision waits for that one.
        if let Some(pending) = self.pending_transform.take() {
            if pending.revision == revision {
                let PendingTransform { plane, angle, moving, phase, .. } = pending;
                let _ = self.host.backend.set_transform(revision, &plane, angle, Some(&moving), phase);
            } else if pending.revision > revision {
                self.pending_transform = Some(pending);
            }
        }
        // Checkpoint C3.2 (F1): a piece style the shell named for this revision before its adoption is set with it, so
        // the revision's first frame draws it (the core dropped the old revision's style at the adoption). A failure
        // only loses that first frame's style: the shell sends it again for the adopted revision at its next step.
        for (channel, slot) in self.pending_styles.iter_mut().enumerate() {
            match slot.take() {
                Some((at, bytes)) if at == revision => {
                    if let Some(bytes) = bytes {
                        let _ = self.host.backend.set_piece_style(revision, Some(&bytes), channel as u32);
                    }
                }
                Some(later) if later.0 > revision => *slot = Some(later),
                _ => {}
            }
        }
        self.publication = publication;
        self.replace_runs();
        let published = match checked {
            Some(checked) => self.publish_checked(checked),
            None => self.publish(),
        };
        // ADR-D02 B18b: the other open views are published from the same adoption, so all reach the revision together.
        let mut results = vec![published];
        let mut checked: BTreeMap<_, _> = checked_beside.into_iter().collect();
        for view in self.beside.keys().copied().collect::<Vec<_>>() {
            results.push(self.publish_beside(view, checked.remove(&view)));
        }
        for result in results {
            match result {
                Ok(()) => {}
                Err((M6H_E_UNAVAILABLE, _)) if self.device_lost() => {}
                Err(failure) => return Err(failure),
            }
        }
        self.results.adopted(revision);
        Ok(revision)
    }

    /// Whether the device is lost: then [`m6h_recover`] brings it back.
    fn device_lost(&self) -> bool {
        self.host.backend.describe_backend().is_err()
    }

    /// The picture of the head at engine revision `revision` was installed, or failed: a failure waits for
    /// [`m6h_recover`] or a newer head, and the commit behind it stays.
    fn picture<T>(&mut self, revision: u64, installed: Result<T, Failure>) {
        match installed {
            Ok(_) => self.awaiting = self.awaiting.take().filter(|awaiting| awaiting.revision > revision),
            Err((_, reason)) => self.awaiting = Some(Awaiting { revision, reason }),
        }
    }

    /// The session's head changed: hands `head` to the adoption worker at the engine revision after the newest one
    /// handed out, which the answer names, and returns at once; [`ShellHost::settle`] installs it later on this thread.
    /// Without a worker (its thread did not start or has ended) the head is built and installed here.
    fn defer(&mut self, head: Head) -> u64 {
        let revision = self.assigned + 1;
        let job = deferred::Job {
            revision,
            head,
            ctx: self.host.ctx.clone(),
            beside: self.beside.keys().copied().collect(),
            charts: self.charts.clone(),
        };
        if self.adoptions.is_none() {
            self.adoptions = deferred::Worker::start(&self.geometry);
        }
        let refused = match &self.adoptions {
            Some(worker) => worker.submit(job).err(),
            None => Some(job),
        };
        self.assigned = revision;
        match refused {
            None => self.awaited = Some(revision),
            Some(job) => {
                self.adoptions = None;
                self.awaited = None;
                let installed = deferred::build(&self.geometry, job).and_then(|built| self.install(built));
                self.picture(revision, installed);
            }
        }
        revision
    }

    /// Installs the newest head the adoption worker has built, if one is ready. With [`deferred::Wait::Done`] it first
    /// waits until the worker has built the newest head handed out, so that afterwards nothing is pending; with
    /// [`deferred::Wait::Until`] it waits for that build at most until then. A head whose picture failed (its build, or
    /// its adoption by the host or the core) awaits the recovery, which every call answers with [`M6H_E_UNAVAILABLE`]
    /// until then, unless a newer head's build is still pending; an older failed build, which a newer head replaced, is
    /// dropped.
    fn settle(&mut self, wait: deferred::Wait) -> Result<(), Failure> {
        let mut newest = None;
        while let Some(awaited) = self.awaited {
            let Some(worker) = &self.adoptions else {
                self.awaited = None;
                break;
            };
            match worker.take(wait) {
                Some(outcome) => {
                    let current = outcome.0 >= awaited;
                    if current {
                        self.awaited = None;
                    }
                    // A failed build that a newer head already replaced is dropped: the newer build decides.
                    if current || outcome.1.is_ok() {
                        newest = Some(outcome);
                    }
                }
                None if matches!(wait, deferred::Wait::Done) => {
                    self.awaited = None;
                    self.adoptions = None;
                    newest = Some((awaited, Err((M6H_E_HOST, "the adoption worker has stopped".to_owned()))));
                }
                None => break,
            }
        }
        if let Some((revision, built)) = newest {
            let installed = built.and_then(|built| self.install(built));
            self.picture(revision, installed);
        }
        match &self.awaiting {
            Some(awaiting) if self.awaited.is_none() => {
                Err((M6H_E_UNAVAILABLE, format!("display awaiting recovery: {}", awaiting.reason)))
            }
            _ => Ok(()),
        }
    }

    /// The display is lost, and with it every picture of an earlier state.
    fn lose_earlier(&mut self) {
        self.past.on_device_lost();
        self.solve_pictures.on_device_lost();
        self.end_film();
    }

    /// [`m6h_recover`]: brings a removed device back with the view's newest publication, then gives a head whose picture
    /// failed a new one at the next engine revision. It reads the session's head and sends no command.
    fn recover(&mut self) -> Result<(), Failure> {
        let was_lost = self.device_lost();
        if was_lost {
            self.lose_earlier();
        }
        self.unpresent();
        let device = self.host.recover().map_err(host_error);
        if device.is_ok() {
            self.own_recovered();
            self.last_seats.1.clear();
            if !was_lost {
                self.lose_earlier();
            }
            if self.host.installed(VIEW).is_some_and(|installed| Some(installed.command) == self.reference) {
                self.host.pump();
            } else {
                self.publish()?;
            }
            // ADR-D02 B18b: the other open views likewise.
            for (view, beside) in self.beside.clone() {
                let installed = self.host.installed(view).map(|installed| installed.command);
                if installed.is_none() || installed != beside.reference {
                    self.publish_beside(view, None)?;
                }
            }
        }
        if self.awaiting.is_none() || device.is_err() && self.device_lost() {
            return device;
        }
        // A long input as well: the session's head is what the new picture is of.
        self.settle_keys(Wait::End)?;
        if self.settle(deferred::Wait::Done).is_err() {
            if let Some(turns) = self.turns.as_mut() {
                let head = turns.head().map_err(|e| (M6H_E_SESSION, e))?;
                self.assigned += 1;
                let revision = self.assigned;
                turns.solve.handed(&mut self._recorded, None, revision);
                self.again.push(revision);
                let adopted = self.adopt(&head, revision);
                self.picture(revision, adopted);
            } else {
                // The session closed, so no head needs a picture: the view keeps the last one.
                self.awaiting = None;
            }
        }
        self.settle(deferred::Wait::No)
    }

    /// Makes `turns` the handle's session and gives its opening a receipt, first shown at engine revision `revision`.
    fn begin_session(&mut self, mut turns: Turns, revision: u64) {
        self.trees.close();
        self.further = turns.services().views.as_ref().map(|v| Arc::downgrade(&v.0)).unwrap_or_default();
        self.past.exact = turns.jumbled_snapshot().map(|(e, _)| e);
        self.opening = services::fresh_opening();
        turns.services().opening = self.opening.clone();
        turns.begin(&self.bench, self.lifecycle.whose());
        self.texts = turns.services().texts();
        let mut opening = Step::session(self.retired.take(), turns.position().clone());
        turns.solve.handed(&mut self._recorded, Some(opening.after.order), revision);
        if revision == self.revision { self._recorded.adopted(revision, &opening.after.revision.digest); }
        self.lifecycle.describe_opening(&mut opening);
        self.start = revision;
        self.offset = revision.saturating_sub(turns.puzzle().opened_at() + turns.presses().0);
        self.again.clear();
        // The window's focus does not move with the session: the place stays, and the new router gets it.
        turns.set_focus(in_text(&self.pressed));
        self.pressed.preview = OnScreen::Nothing;
        self.turns = Some(turns);
        self.receive(opening, revision);
    }

    /// Ends the open session so that another can take its place (K2 P2): routes every posted key, cancels every live job
    /// (each command gets its receipt), ends the view run and drops the session with its previews, its tokens and its
    /// folder's lock. The view keeps the last picture until [`ShellHost::start_session`]. No session open answers
    /// [`M6H_E_SESSION`], and so does one with unsaved documents, which stays open (K2 P3).
    pub fn retire_session(&mut self) -> Result<(), Failure> {
        self.turns()?;
        self.no_opening()?;
        lifecycle::nothing_unsaved(self)?;
        Refusal::optional(lifecycle::closing(&mut self.lifecycle)).map_err(refused)?;
        self.finish_retirement();
        self.sync_preview()
    }

    // After a staged switch's final durable write, no fallible operation can reject
    // the switch. Picture failures use the same recovery path as a committed turn.
    fn finish_retirement(&mut self) {
        self.trees.close();
        self.end_gauges();
        self.past.on_session_end(&mut self.host.backend);
        self.solve_pictures.on_session_end(Some(&mut self.host.backend));
        self.close_own();
        lessons::used::closes(self);
        let mut turns = self.turns.take().expect("an open session");
        let steps = turns.end();
        self.retired = Some(turns.position().clone());
        drop(turns);
        // What a practice copy had of its own goes with it.
        overlay::practice::enter(self, None);
        self.apply(steps);
        self.opening = services::fresh_opening();
        // Clear the pane preview without clobbering `self.error`. If the core clear fails while
        // `pending.revision == self.revision`, `PreviewDrawing::clear` returns before clearing
        // `self.pending`; calling it again under a distinct revision clears `self.pending`
        // unconditionally without calling the core.
        let saved_error = std::mem::take(&mut self.error);
        // SAFETY: the handle remains live and this reborrow is exclusive.
        if unsafe { preview::m6h_preview_clear(self) } != M6H_OK {
            let saved_revision = self.revision;
            self.revision = saved_revision.wrapping_add(1);
            // SAFETY: same as above; revision != pending.revision skips the core call and clears pending.
            let _ = unsafe { preview::m6h_preview_clear(self) };
            self.revision = saved_revision;
        }
        self.error = saved_error;
        self.pressed.preview = OnScreen::Nothing;
        self.keys.row = None;
        if let Some(run) = &self.views.run {
            self.host.cancel(CommandId(run.ticket));
            self.settle_views();
        }
        self.end_viewed();
        self.observe(false);
        self.poll_jumble();
    }

    /// Ends the view runs whose record says how they ended, for the record of the run.
    fn end_viewed(&mut self) {
        let records = &self.views.records;
        self.viewed.retain_mut(|(ticket, work)| {
            let fate = match records.get(ticket) {
                Some(record) if record.status == M6H_VIEW_STATUS_PENDING => return true,
                Some(record) if record.status == M6H_VIEW_STATUS_PUBLISHED => Fate::Completed,
                Some(record) => match json::parse(record.refusal.as_bytes()).ok().as_ref().map(|why| why.get("code")) {
                    Some(Some(Value::String(code))) if code == view::SUPERSEDED => Fate::Superseded,
                    Some(Some(Value::String(code))) if code.contains(":cancelled.") => Fate::Cancelled,
                    _ => Fate::Failed,
                },
                None => Fate::Unknown,
            };
            std::mem::take(work).end(fate);
            false
        });
    }

    /// The handle's customisation overlay and kernel check, read only.
    pub fn overlay(&self) -> Option<&overlay::Overlay> {
        self.overlay.as_ref()
    }

    /// Waits for the startup kernel check and returns its proof, or refuses with [`M6H_E_SESSION`].
    pub fn gate(&self) -> Result<overlay::Gate, Failure> {
        let overlay = self
            .overlay
            .as_ref()
            .ok_or_else(|| (M6H_E_SESSION, "the customisation overlay is not installed".to_owned()))?;
        overlay::gate(overlay).map_err(|refusal| (M6H_E_SESSION, refusal.to_string()))
    }

    /// Makes `turns` the handle's session after [`ShellHost::retire_session`] and adopts its head at the next engine
    /// revision, which the answer names (K2 P2). Checks that `turns` was constructed under this handle's kernel check
    /// proof. The session stays open when its picture fails, which awaits [`m6h_recover`] as a commit's does. A session
    /// still open answers [`M6H_E_SESSION`].
    pub fn start_session(&mut self, mut turns: Turns, folder: &Path) -> Result<u64, Failure> {
        let Some(overlay) = self.overlay.as_ref() else {
            return Err((M6H_E_SESSION, "the customisation overlay is not installed".to_owned()));
        };
        if !turns.gate().belongs_to(overlay) {
            return Err((M6H_E_SESSION, "the kernel check proof does not belong to this host".to_owned()));
        }
        if self.turns.is_some() || self.keys.busy() {
            return Err((M6H_E_SESSION, "a session is open".to_owned()));
        }
        self.no_opening()?;
        let head = turns.head().map_err(|e| (M6H_E_SESSION, e))?;
        Refusal::optional(lifecycle::opened(&mut self.lifecycle, folder, turns.puzzle())).map_err(refused)?;
        Ok(self.install_session(turns, head))
    }

    fn install_session(&mut self, turns: Turns, head: Head) -> u64 {
        self.check.clear();
        let _ = self.settle(deferred::Wait::Done);
        self.assigned += 1;
        let revision = self.assigned;
        self.begin_session(turns, revision);
        let adopted = self.adopt(&head, revision);
        self.picture(revision, adopted);
        revision
    }

    /// The session's `Turns` for a call that writes the session: every posted key is routed first, in press order.
    fn turns(&mut self) -> Result<&mut Turns, Failure> {
        self.drain_keys()?;
        self.turns.as_mut().ok_or_else(|| (M6H_E_SESSION, "no session is open".to_owned()))
    }

    /// Brief SF2: the session's `Turns` for a call that only reads it, once the batch in flight is back; keys still
    /// waiting stay queued (the frame thread reads the head its answers showed).
    fn turns_read(&mut self) -> Result<&mut Turns, Failure> {
        self.settle_keys(Wait::Short)?;
        self.turns.as_mut().ok_or_else(|| (M6H_E_SESSION, "no session is open".to_owned()))
    }

    /// Brief SF2: lands the key batch in flight (waiting for it as `wait` says) and applies its outcomes in press order,
    /// then delivers the presentation reports made meanwhile; false while the batch still runs. K2: a [`Wait::Short`]
    /// that meets a long input is refused at once ([`keys::Long`]).
    fn settle_keys(&mut self, wait: Wait) -> Result<bool, Failure> {
        self.check_presented();
        let landing = self.keys.land(wait);
        for (ticket, error) in std::mem::take(&mut self.keys.refused) {
            let (code, press, engine_revision) = (M6H_E_SESSION, M6H_PRESS_NONE, self.assigned);
            self.keys.ready.push_back(keys::Answer { ticket, code, error, press, engine_revision, row: None });
        }
        let (turns, done) = match landing {
            Ok(Landing::Free) => return Ok(true),
            Ok(Landing::Flies) => {
                return match self.keys.long().filter(|_| wait != Wait::No) {
                    Some(long) => Err((M6H_E_SESSION, long.refusal())),
                    None => Ok(false),
                }
            }
            Ok(Landing::Back(back)) => *back,
            Err(error) => {
                evidence::lose();
                // The next opening tells of what the worker still did, as it does after an end of the program.
                self.retired = self.keys.away.take().map(|away| away.position);
                self.opening = services::fresh_opening();
                // The solve went with the worker. Its folder is let go, or nobody could open it again here.
                self.end_gauges();
                self.uses.lose();
                let _ = lifecycle::closing(&mut self.lifecycle);
                overlay::practice::enter(self, None);
                return Err((M6H_E_SESSION, error));
            }
        };
        self.turns = Some(turns);
        for outcome in done {
            self.apply_key(outcome);
        }
        self.deliver_reports();
        self.sync_preview()?;
        Ok(true)
    }

    /// What is known of the open solve without waiting for it ([`keys::Known`]); `None` without one.
    fn known(&mut self) -> Option<keys::Known> {
        self.turns.as_mut().map(keys::Known::of).or_else(|| self.keys.away.clone())
    }

    /// Keeps a presentation report for the session's layer, and what a key pressed from now on has seen on the screen: the
    /// preview that the newest confirmed frame shows whole, or none.
    fn report(&mut self, report: Option<LayerFrame>) {
        let shown = report.as_ref().and_then(|frame| frame.preview.as_ref()).map(|preview| preview.id);
        let seen = shown.map_or(OnScreen::Nothing, OnScreen::Preview);
        if seen != self.pressed.preview {
            (self.pressed.preview, self.seen_since) = (seen, Instant::now());
        }
        self.keys.reports.push(report);
    }

    /// Where the next turn goes, as the window may show it: none without a session, and while a batch of keys holds the
    /// session, as it was when the batch left.
    fn route(&mut self) -> Option<Route> {
        if !self.keys.flying() {
            self.pressed.route = self.turns.as_mut().map(Turns::route);
        }
        self.pressed.route
    }

    /// What a key that goes down now is handed over with (P4-02). A preview that has not been shown for its time yet is
    /// told as that, since the key can be routed later: the press counts, and the layer's own clock judges again then.
    fn press_now(&mut self) -> Pressed {
        self.check_presented();
        self.route();
        let mut pressed = self.pressed;
        if let OnScreen::Preview(id) = pressed.preview {
            let settle = self.shown.as_ref().filter(|shown| shown.id == id).and_then(|shown| shown.settle);
            if settle.is_some_and(|settle| self.seen_since.elapsed() < settle) {
                pressed.preview = OnScreen::Settling(id);
            }
        }
        pressed
    }

    /// Tells the session's layer the presentation reports that wait, in order, unless a key batch holds the session. A
    /// frame that does not present the pending preview ends its presentation, which is no failure here.
    fn deliver_reports(&mut self) {
        if self.keys.flying() {
            return;
        }
        let reports = std::mem::take(&mut self.keys.reports);
        let Some(turns) = self.turns.as_mut() else { return };
        for report in reports {
            match report {
                Some(frame) => _ = turns.present(&frame),
                None => turns.presentation_unavailable(),
            }
        }
    }

    /// Brief SF2: lands the batch in flight and has every waiting input routed, in order: the session then holds every
    /// posted key, and each one's answer waits for the poll.
    fn drain_keys(&mut self) -> Result<(), Failure> {
        self.end_keys(Wait::Short)
    }

    fn end_keys(&mut self, wait: Wait) -> Result<(), Failure> {
        self.settle_keys(wait)?;
        while !self.keys.waiting.is_empty() {
            self.launch_keys()?;
            self.settle_keys(wait)?;
        }
        Ok(())
    }

    /// Routes the first `count` waiting inputs on this thread.
    fn route_here(&mut self, count: usize) -> Result<(), Failure> {
        for posted in self.keys.waiting.drain(..count).collect::<Vec<_>>() {
            let ready = match &posted.input {
                keys::Input::Down { chord, repeat, pressed, .. } => {
                    match lifecycle::before_key(self, chord, *repeat, in_text(pressed)) {
                        Ok(ready) => ready,
                        Err((code, error)) => {
                            self.keys.ready.push_back(keys::Answer {
                                ticket: posted.ticket,
                                code,
                                error,
                                press: M6H_PRESS_NONE,
                                engine_revision: self.assigned,
                                row: None,
                            });
                            continue;
                        }
                    }
                }
                _ => None,
            };
            let turns = self.turns.as_mut().ok_or_else(|| (M6H_E_SESSION, "no session is open".to_owned()))?;
            let outcome = keys::route(turns, posted);
            self.apply_key(outcome);
            match lifecycle::after_key(self, ready) {
                Ok(true) => {
                    if let Some(answer) = self.keys.ready.back_mut() {
                        answer.engine_revision = self.assigned;
                        answer.press = M6H_PRESS_OTHER;
                        answer.row = None;
                    }
                }
                Ok(false) => {}
                Err((code, error)) => {
                    if let Some(answer) = self.keys.ready.back_mut() {
                        answer.code = code;
                        answer.error = error;
                    }
                }
            }
        }
        self.sync_preview()
    }

    /// Brief SF2: posts one key-down and writes its ticket ([`m6h_key_post`], [`m6h_key_post_as`]).
    ///
    /// # Safety
    ///
    /// `out_ticket` is null, which is refused, or writable.
    unsafe fn post_key(&mut self, key: keys::Input, out_ticket: *mut u64) -> Result<(), Failure> {
        if out_ticket.is_null() {
            return Err((M6H_E_INVALID_ARGUMENT, "the ticket output is null".to_owned()));
        }
        if self.turns.is_none() && !self.keys.flying() {
            return Err((M6H_E_SESSION, "no session is open".to_owned()));
        }
        if let Some(long) = self.keys.long() {
            return Err((M6H_E_SESSION, long.refusal()));
        }
        let ticket = self.keys.post(key);
        if self.keys.ready.is_empty() {
            self.launch_keys()?;
        }
        // SAFETY: the contract.
        unsafe { out_ticket.write(ticket) };
        Ok(())
    }

    /// Brief SF2: hands the waiting inputs and `Turns` to the key worker, unless a batch is in flight. A key that can undo
    /// the start of the solve is the first of its batch, since that is judged at the head that it meets; where it does,
    /// it is routed here.
    fn launch_keys(&mut self) -> Result<(), Failure> {
        if self.keys.flying() || self.keys.waiting.is_empty() {
            return Ok(());
        }
        let restores = |key: &keys::Posted| match &key.input {
            keys::Input::Down { chord, .. } => lifecycle::may_restore(self, chord),
            _ => false,
        };
        let mut restores = (0..).zip(&self.keys.waiting).filter(|(_, key)| restores(key)).map(|(at, _)| at).peekable();
        let first = restores.next_if_eq(&0).is_some();
        let count = restores.next().unwrap_or(self.keys.waiting.len());
        if first && lifecycle::undo_crosses(self) {
            return self.route_here(1);
        }
        self.check_presented();
        self.route();
        let turns = self.turns.take().ok_or_else(|| (M6H_E_SESSION, "no session is open".to_owned()))?;
        if let Err(turns) = self.keys.launch(turns, count) {
            // No worker thread: route here, as the synchronous call does.
            self.turns = Some(turns);
            self.route_here(count)?;
        }
        Ok(())
    }

    /// Brief SF2: one routed input's outcome, as [`m6h_key_down`] applies it: its steps go to the display and to the
    /// receipts ([`ShellHost::apply`]); the answer names the revision handed to the head after it, and an armed row the
    /// revision handed to the head it was read at (the one before the key).
    fn apply_key(&mut self, outcome: keys::Done) {
        let row_revision = self.assigned;
        let row = match outcome.row {
            Some(Ok(Some(row))) if row.plane.is_some() => Some((row, row_revision)),
            _ => None,
        };
        self.apply(outcome.steps);
        let (code, error, press) = match outcome.press {
            Err(error) => (M6H_E_INVALID_ARGUMENT, error, M6H_PRESS_NONE),
            Ok(press) => (M6H_OK, String::new(), press_code(press)),
        };
        if outcome.down || code != M6H_OK {
            let engine_revision = self.assigned;
            self.keys.ready.push_back(keys::Answer {
                ticket: outcome.ticket,
                code,
                error,
                press,
                engine_revision,
                row,
            });
        }
    }

    /// Publishes the view's publication under a new command and starts its preparation.
    fn publish(&mut self) -> Result<(), Failure> {
        let publication = self.publication.clone();
        self.publish_by(VIEW, |host, command| host.publish(command, publication))
    }

    /// ADR-D02 B18b: publishes another open view's publication of the adopted revision under a new command, checked off
    /// the frame thread when `checked` holds its check ([`deferred::build`]).
    fn publish_beside(&mut self, view: ViewId, checked: Option<CheckedPublication>) -> Result<(), Failure> {
        match checked {
            Some(checked) => self.publish_by(view, |host, command| host.publish_checked(command, checked)),
            None => {
                let publication = publication_for(view, &self.publication);
                self.publish_by(view, |host, command| host.publish(command, publication))
            }
        }
    }

    /// Opens a view beside Global at the viewport of Global, shown, and publishes the adopted revision to it. While the
    /// device is lost the publication waits for [`m6h_recover`].
    fn show_beside(&mut self, view: ViewId) -> Result<(), Failure> {
        self.host.open_view(view).map_err(host_error)?;
        let viewport = self.host.view(VIEW).map_or((800, 600), |v| v.viewport);
        self.host.set_viewport(view, viewport);
        let version = self.host.view(view).map_or(0, |v| v.camera);
        self.host.backend.set_camera_matrix(view, version, IDENTITY);
        self.beside.insert(view, Beside { visible: true, reference: None });
        match self.publish_beside(view, None) {
            Err((M6H_E_UNAVAILABLE, _)) | Ok(()) => Ok(()),
            Err(failure) => Err(failure),
        }
    }

    /// [`ShellHost::publish`] of the view's publication checked off the frame thread ([`deferred::build`]).
    fn publish_checked(&mut self, checked: CheckedPublication) -> Result<(), Failure> {
        self.publish_by(VIEW, |host, command| host.publish_checked(command, checked))
    }

    fn publish_by(
        &mut self,
        view: ViewId,
        publish: impl FnOnce(&mut Host<RenderBackend<DllCore>>, CommandId) -> HostReceipt,
    ) -> Result<(), Failure> {
        let command = CommandId(self.next_command);
        self.next_command += 1;
        match self.beside.get_mut(&view) {
            Some(beside) => beside.reference = Some(command),
            None => self.reference = Some(command),
        }
        let receipt = publish(&mut self.host, command);
        match receipt.status {
            CommandStatus::Refused(error) | CommandStatus::Failed(error) => Err(host_error(error)),
            _ => {
                self.host.pump();
                Ok(())
            }
        }
    }

    /// Delivers the view jobs that ended, polls the host, closes the runs it ended, and polls the research session, the
    /// observation of the jumbled solve, the solve that is being opened and the 0.4 solve that is being imported.
    fn poll(&mut self) -> Result<(), Failure> {
        self.land_opening();
        self.land_import();
        self.observe(false);
        self.poll_jumble();
        self.poll_pose_trees();
        self.collect_views();
        self.host.pump();
        self.poll_own();
        overlay::write_ends(self);
        self.settle_views();
        self.end_viewed();
        Refusal::optional(research::pump(&mut self.research)).map(|_| ()).map_err(refused)
    }

    /// Calls `watch` at every step of the worker that computes the open session's long previews ([`computing`]), so that
    /// a test can hold it there.
    #[doc(hidden)]
    pub fn watch_previews(&mut self, watch: computing::Watch) {
        self.turns.as_mut().expect("an open session").watch_previews(watch);
    }

    /// [`ShellHost::watch_previews`] for the worker of the open session's Jumble reads ([`reads`]).
    #[doc(hidden)]
    pub fn watch_reads(&mut self, watch: reads::Watch) {
        self.turns.as_mut().expect("an open session").watch_reads(watch);
    }

    /// Test hook called on the pose-tree worker before computing a job.
    #[doc(hidden)]
    pub fn watch_pose_trees(&mut self, watch: Option<WorkerWatch>) {
        self.trees.watch = watch;
    }

    /// [`ShellHost::watch_pose_trees`] for the worker of the solver's own copies, before each file of a list.
    #[doc(hidden)]
    pub fn watch_copies(&mut self, watch: Option<WorkerWatch>) {
        self.overlay.as_mut().expect("the overlay").watch_copies(watch);
    }

    /// [`ShellHost::watch_pose_trees`] for the worker that lists the solves, before each page. A worker that runs has none.
    #[doc(hidden)]
    pub fn watch_solves(&mut self, watch: Option<WorkerWatch>) {
        self.solves.watch = watch;
    }

    /// [`ShellHost::watch_pose_trees`] for the worker of the notebooks' pictures, before each of them. A worker that runs has none.
    #[doc(hidden)]
    pub fn watch_pictures(&mut self, watch: Option<WorkerWatch>) {
        self.pictures.watch = watch;
    }

    /// [`ShellHost::watch_pose_trees`] for the worker of a research session, before it opens and before each of its
    /// jobs.
    #[doc(hidden)]
    pub fn watch_research(&mut self, watch: Option<WorkerWatch>) {
        self.research.watch(watch);
    }

    /// Test hook: the safety stop of the open session's next runs, and of the start of their runtime, so that a run which
    /// nobody stopped is still there when a test looks.
    #[doc(hidden)]
    pub fn watch_run_deadline(&mut self, deadline: Duration) {
        self.turns.as_mut().expect("an open session").programs.deadline = deadline;
    }

    #[doc(hidden)]
    pub fn turns_for_test(&mut self) -> &mut Turns {
        self.turns.as_mut().expect("an open session")
    }

    /// Builds the word previews the session's layer queued, and shows its fresh pending preview in the view as the
    /// engine's preview display row (RM.9), over the adopted publication's base, or shows none once it ended. The row
    /// names the preview by its ID, literal digest and certified effect, taken from the engine's preview object and
    /// never from a program. The effect itself is drawn as poses in the preview panes ([`ShellHost::sync_drawing`]).
    fn sync_preview(&mut self) -> Result<(), Failure> {
        self.check_presented();
        // Brief SF2: while a key batch holds the session, its landing syncs the preview.
        if self.keys.flying() {
            return Ok(());
        }
        let ran = self.turns.as_mut().map_or(Ok(()), Turns::run_jobs);
        self.reconcile();
        ran.map_err(|e| (M6H_E_HOST, e))?;
        let want = self.turns.as_ref().and_then(Turns::pending);
        // A preview is built on the layer's head; while the view still shows an older head (its adoption is pending,
        // or its build failed), the preview waits for that head's adoption.
        let want = want.filter(|_| self.assigned == self.revision);
        if want == self.shown {
            return self.sync_drawing();
        }
        let base = self.publication.base.clone();
        let display = want.as_ref().map(|pending| PreviewDisplay {
            preview: PreviewId(pending.id),
            base,
            literal: pending.literal.clone(),
            effect: pending.effect.clone(),
            primitives: Vec::new(),
        });
        self.host.show_preview(VIEW, display).map_err(host_error)?;
        self.shown = want;
        self.sync_drawing()
    }

    /// Bind the optional ABI 12 table without changing the creation contract of the live-only shell.
    ///
    /// # Safety
    /// The exports must belong to this host's loaded core and remain callable for the life of the host.
    pub unsafe fn bind_references(&mut self, functions: c600_render_ffi::ReferenceFunctions) {
        unsafe { self.host.backend.core.bind_references(functions) };
        self.past.bound = true;
    }

    pub fn upload_reference(&mut self, bundle: &EngineBundle) -> Result<u64, Failure> {
        self.host.backend.upload_reference(bundle).map_err(host_error)
    }

    pub fn retire_reference(&mut self, slot: u64) -> Result<(), Failure> {
        self.host.backend.retire_reference(slot).map_err(host_error)
    }

    /// Zero returns the pane to the live head. Replacing or clearing a pane also removes its binding.
    pub fn set_pane_reference(&mut self, pane: u32, slot: u64) -> Result<(), Failure> {
        let set = self
            .panes
            .get_mut(pane as usize)
            .and_then(Option::as_mut)
            .ok_or_else(|| (M6H_E_INVALID_ARGUMENT, "a reference needs a set pane".to_owned()))?;
        if slot != 0 && (set.style != 0 || set.flags & c600_render::abi::PANE_PREVIEW != 0) {
            return Err((M6H_E_INVALID_ARGUMENT, "a reference takes no live style or preview".to_owned()));
        }
        set.reference = slot;
        self.past.clear_pane(pane, &mut self.host.backend);
        Ok(())
    }

    /// The latest produced pane's actual source in submission order (live panes first).
    pub fn pane_source(&mut self, pane: u32) -> Result<c600_render::abi::Sa2ReferenceRow, Failure> {
        let frame = self
            .host
            .backend
            .newest_frame()
            .ok_or_else(|| (M6H_E_UNAVAILABLE, "no frame was submitted yet".to_owned()))?;
        self.host.backend.frame_reference(frame, pane).map_err(host_error)
    }

    /// Today's one-view frame of the view (no pane set).
    fn frame_one(&mut self) -> Result<M6hFrame, Failure> {
        let stamp = self.host.frame(VIEW).map_err(host_error)?;
        let _ = self.host.backend.read_frame_reports();
        let drawn = match self.host.installed(VIEW) {
            Some(installed) if stamp.publication_generation != 0 => {
                let command =
                    if installed.generation == stamp.publication_generation { installed.command.0 } else { 0 };
                Some((installed.publication.base.state, command))
            }
            _ => None,
        };
        let (publication_revision, command) = drawn.unwrap_or((0, 0));
        let stale = self.host.stale(VIEW);
        self.views.submitted(stamp.sequence, command, stale);
        let frame = M6hFrame {
            sequence: stamp.sequence,
            device_epoch: stamp.device_epoch,
            surface: stamp.surface,
            engine_revision: stamp.engine_revision,
            publication_revision,
            panes: 0,
            held: 0,
        };
        self.last_frame = frame;
        self.last_seats.1.clear();
        self.last_references.clear();
        self.past.record_submitted(frame.sequence, 0, &[], &[]);
        self.results.submitted(&frame);
        self.preview.submitted(frame.sequence, frame.engine_revision, &[], false);
        self._recorded.drawn(&stamp, &self.preview, &[], None, 0);
        Ok(frame)
    }

    /// The single pane classification for frames, `m6h_views`, evidence `frame` rows and picking:
    /// visibility first (a hidden view has no pane, record or not), then record/reference binding. The live panes, those
    /// of earlier states, and those that no frame draws now because they show a preview and none stands.
    pub(crate) fn classify_panes(&self) -> (Vec<Pane>, Vec<Pane>, Vec<Pane>) {
        let preview = self.preview.current(self.revision, self.assigned);
        let (mut live, mut references, mut bare) = (Vec::with_capacity(M6H_PANES_MAX as usize), Vec::new(), Vec::new());
        for (idx, slot) in self.panes.iter().enumerate() {
            let Some(mut pane) = *slot else { continue };
            if pane.view != VIEW && !self.beside.get(&pane.view).is_some_and(|b| b.visible) {
                continue;
            }
            if let Some(view) = self.past.panes[idx].as_deref() {
                if let Some(ref_slot) = self.past.active_slot_for(view) {
                    pane.reference = ref_slot;
                    references.push(pane);
                }
                continue;
            }
            if pane.reference != 0 {
                references.push(pane);
            } else if pane.flags & c600_render::abi::PANE_PREVIEW == 0 || preview {
                live.push(pane);
            } else {
                bare.push(pane);
            }
        }
        (live, references, bare)
    }

    /// ADR-D02 B18b: the composite frame of the pane table's drawn panes (a hidden Local's are skipped), in pane order,
    /// when every live pane shows its installed publication of the adopted revision; otherwise nothing is
    /// submitted and the last frame is named as held. So it is while a view has no live pane but one of a preview that
    /// ended or is not there yet, since a frame of the other views alone would leave it black; but only while every pane
    /// stands where the last frame of this solve drew its view, so that no view stands under the name of another. A pane
    /// outside the surface (after a resize) answers [`M6H_E_INVALID_ARGUMENT`]; a view whose publication has no resources
    /// on the device yet, [`M6H_E_UNAVAILABLE`].
    fn frame_panes(&mut self) -> Result<M6hFrame, Failure> {
        let viewport = self.host.view(VIEW).map_or((0, 0), |v| v.viewport);
        let (live, references, bare) = self.classify_panes();
        let black = bare.iter().any(|pane| live.iter().all(|other| other.view != pane.view))
            && self.last_frame.engine_revision >= self.start
            && self.last_seats.0 == viewport
            && live.iter().chain(&references).chain(&bare).all(|pane| self.last_seats.1.contains(&pane.seat()));
        let mut drawn = Vec::with_capacity(live.len() + references.len());
        drawn.extend_from_slice(&live);
        drawn.extend_from_slice(&references);
        let (live, references) = drawn.split_at(live.len());
        if drawn.iter().any(|pane| !pane.rect().inside(viewport)) {
            return Err((
                M6H_E_INVALID_ARGUMENT,
                "a pane lies outside the surface; set the panes again after a resize".to_owned(),
            ));
        }
        let adopted = self.host.adopted().state;
        let mut specs = Vec::with_capacity(drawn.len());
        for pane in &drawn {
            let Some(view) = self.host.view(pane.view).filter(|v| v.open) else { break };
            let publication_generation = if pane.reference != 0 {
                0
            } else {
                let installed = self.host.installed(pane.view).filter(|i| i.view_generation == view.generation);
                match installed {
                    Some(i) if !i.available => {
                        return Err((
                            M6H_E_UNAVAILABLE,
                            "a pane's view has no resources on this device yet".to_owned(),
                        ));
                    }
                    Some(i) if i.publication.base.state == adopted => i.generation,
                    _ => break,
                }
            };
            specs.push(PaneSpec {
                view: pane.view,
                view_generation: view.generation,
                publication_generation,
                camera: view.camera,
                x: pane.x,
                y: pane.y,
                width: pane.width,
                height: pane.height,
                style: pane.style,
                flags: pane.flags,
            });
        }
        if live.is_empty() || black || specs.len() < drawn.len() {
            return Ok(M6hFrame { held: 1, ..self.last_frame });
        }
        self.before_own_frame(live);
        let first = specs[0].view;
        if references.is_empty() {
            self.host.backend.set_panes(specs);
        } else {
            let slots = drawn.iter().map(|pane| pane.reference).collect();
            self.host.backend.set_reference_panes(specs, slots).map_err(host_error)?;
        }
        let stamp = self.host.frame(first);
        self.host.backend.set_panes(Vec::new());
        let stamp = stamp.map_err(host_error)?;
        self.after_own_frame(live);
        let _ = self.host.backend.read_frame_reports();
        // The view jobs' notes are about the view: only a frame that drew it is noted.
        if live.iter().any(|pane| pane.view == VIEW) {
            let command = self.host.installed(VIEW).map_or(0, |installed| installed.command.0);
            let stale = self.host.stale(VIEW);
            self.views.submitted(stamp.sequence, command, stale);
        }
        let frame = M6hFrame {
            sequence: stamp.sequence,
            device_epoch: stamp.device_epoch,
            surface: stamp.surface,
            engine_revision: stamp.engine_revision,
            publication_revision: adopted,
            panes: drawn.len() as u32,
            held: 0,
        };
        self.last_frame = frame;
        self.last_seats = (viewport, drawn.iter().map(Pane::seat).collect());
        self.last_references.clear();
        self.last_references.extend(references.iter().map(Pane::rect));
        let frame_id = self.host.backend.newest_frame().unwrap_or(0);
        self.past.record_submitted(frame.sequence, frame_id, &drawn, references);
        self.results.submitted(&frame);
        self.preview.submitted(frame.sequence, frame.engine_revision, live, self.shows_preview());
        // The record of a unit counts what shows the present state: a pane of an earlier one is none of it.
        let stages = self.host.backend.core.stage_changes(OWN.0);
        self._recorded.drawn(&stamp, &self.preview, live, self.past.submitted_state(), stages);
        Ok(frame)
    }

    /// ADR-D02 B17: resolves a hit on home slot `sticker` with the head the frame drew: its piece, the slot it
    /// occupies (none for a piece off the lattice) and whether the piece is on the lattice.
    fn resolve_sticker(&mut self, sticker: u32) -> Result<(u32, u32, bool), Failure> {
        self.settle_keys(Wait::Short)?;
        let head = match self.turns.as_mut() {
            Some(turns) => turns.head().map_err(|e| (M6H_E_SESSION, e))?,
            None => Head::Retained(self.kernel.solved()),
        };
        let missing_sticker = || (M6H_E_HOST, format!("the ID pass named sticker {sticker}, which does not exist"));
        let subject = StateRef::Snapshot(self.publication.base.clone());
        let object = ObjectId::Sticker(sticker);
        match head {
            Head::Retained(state) => {
                let pieces = self.geometry.slot_piece.bytes.as_chunks::<4>().0;
                let piece = u32::from_le_bytes(*pieces.get(sticker as usize).ok_or_else(missing_sticker)?);
                let projection = LabelProjection::new(state.labels(), state.digest());
                let Partial::Total(slot) = projection.slot(&subject, &object) else {
                    return Err(missing_sticker());
                };
                Ok((piece, slot, true))
            }
            Head::Jumbled(exact, state) => {
                let piece = *exact.model.slot_piece.get(sticker as usize).ok_or_else(missing_sticker)?;
                let projection = display_jumble::PoseProjection::new(&exact, &state)
                    .map_err(|missing| (M6H_E_HOST, format!("the pose projection lacks data: {missing:?}")))?;
                // The revision the frame drew, named as part 2 named it.
                let subject = StateRef::Snapshot(display_jumble::revision(&exact, &state, self.assigned));
                let slot = match projection.slot(&subject, &object) {
                    Partial::Total(slot) => slot,
                    _ => M6H_NONE,
                };
                let lattice = state.pose_of(piece as usize).kidx().is_some();
                Ok((piece, slot, lattice))
            }
        }
    }

    /// The slot where the preview's picture at `step` has `sticker`, which the state has in `slot`.
    fn slot_in_preview(&self, step: Option<(u64, usize)>, sticker: u32, slot: u32) -> Result<u32, Failure> {
        let exact = self.turns.as_ref().and_then(Turns::session).map(|session| session.exact);
        let (Some(step), Some(exact), true) = (step, exact, slot != M6H_NONE) else { return Ok(M6H_NONE) };
        Ok(self.preview.slot(exact, step, sticker, slot).map_err(|error| (M6H_E_HOST, error))?.unwrap_or(M6H_NONE))
    }

    /// Whether `view` is a view of this host that a call may name: the view, or another one once it is open.
    fn names_open_view(&self, view: ViewId) -> bool {
        view == VIEW || self.beside.contains_key(&view)
    }

    /// The command layer's report of a confirmed frame (RM.26): its stamp, and the pending preview when the frame drew
    /// its whole effect in a visible pane ([`preview`]). A frame that only names a preview shows none.
    fn layer_frame(&self, frame: &PresentedFrame) -> LayerFrame {
        let drawn = self.preview.whole(frame.stamp.sequence);
        let shown = self.shown.as_ref().filter(|pending| Some(pending.id) == drawn);
        let preview = shown.map(|p| ShownPreview { id: p.id, literal: p.literal.clone(), base: p.state });
        let s = &frame.stamp;
        let stamp = LayerStamp {
            device_epoch: s.device_epoch,
            surface: s.surface,
            surface_generation: s.surface_generation,
            sequence: s.sequence,
        };
        LayerFrame { preview, stamp, chain: FrameChain::BuiltIn }
    }
}

impl Drop for ShellHost {
    fn drop(&mut self) {
        if self.past.bound {
            if self.device_lost() {
                self.past.on_device_lost();
                self.solve_pictures.on_session_end(None);
            } else {
                self.past.retire_all(&mut self.host.backend);
                self.solve_pictures.on_session_end(Some(&mut self.host.backend));
            }
        }
    }
}

/// A code a runner reported, such as its refusal of a job's binding or its run's stop, as the
/// command layer's `&'static str`: each distinct code is kept once for the process's life. A code is `PREFIX:` and a
/// dotted lower-case name (`EV1:input.module_not_checked`); anything else, and more than [`CODES`] distinct codes,
/// answers [`M6H_E_INVALID_ARGUMENT`].
fn intern(code: &str) -> Result<&'static str, Failure> {
    static KEPT: Mutex<BTreeSet<&'static str>> = Mutex::new(BTreeSet::new());
    let invalid = || (M6H_E_INVALID_ARGUMENT, format!("`{code}` is not a code"));
    let (prefix, name) = code.split_once(':').ok_or_else(invalid)?;
    let named = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '.';
    if prefix.is_empty()
        || !prefix.chars().all(|c| c.is_ascii_alphanumeric())
        || !name.contains('.')
        || name.starts_with('.')
        || name.ends_with('.')
        || !name.chars().all(named)
        || code.len() > 128
    {
        return Err(invalid());
    }
    let mut kept = KEPT.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    if let Some(found) = kept.get(code) {
        return Ok(found);
    }
    if kept.len() >= CODES {
        return Err((M6H_E_INVALID_ARGUMENT, format!("more than {CODES} distinct codes were reported")));
    }
    let leaked: &'static str = Box::leak(code.to_owned().into_boxed_str());
    kept.insert(leaked);
    Ok(leaked)
}

/// The most distinct codes [`intern`] keeps.
pub const CODES: usize = 1024;

/// [`M6hKey::press`] of `press`.
fn press_code(press: Press) -> u32 {
    match press {
        Press::None => M6H_PRESS_NONE,
        Press::Committed => M6H_PRESS_COMMITTED,
        Press::Refused => M6H_PRESS_REFUSED,
        Press::Other => M6H_PRESS_OTHER,
    }
}

/// Bytes as lowercase hex.
fn hex_bytes(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// The run a program job names, as JSON for the one that runs it: the job, its row, the overlay's module and entry, the
/// session identity and mode of the revision the layer admitted it at (KN0.2), and the run of
/// `c600_tools::modules::ModuleRun::of_job` (its name `job-<id>`, the revision it reads, its argument blocks in hex
/// and its limits, the job's budget, as decimal text).
fn job_json(job: &c600_command::ProgramJob) -> Value {
    // Only the run's name, base and limits are read here; the session's own identity and mode travel as `identity` and
    // `mode`, so the editor never substitutes another session for the one that admitted the job (LG5.5, FREEZE-02).
    let run = ModuleRun::of_job(job, Vec::new(), Identity::full());
    let amount = |n: u128| Value::String(n.to_string());
    let limits = json::object([
        ("steps", amount(run.limits.steps)),
        ("kernel_cost", amount(run.limits.kernel_cost)),
        ("memory", amount(run.limits.memory)),
        ("output", amount(run.limits.output)),
    ]);
    json::object([
        ("job", Value::Int(job.job as i64)),
        ("row", Value::String(job.row.clone())),
        ("module", Value::String(job.overlay.module.clone())),
        ("entry", Value::String(job.overlay.entry.clone())),
        ("identity", Value::String(job.revision.identity.clone())),
        ("mode", Value::String(job.revision.mode.to_owned())),
        ("run", Value::String(run.run)),
        ("base", Value::String(run.base)),
        ("inputs", Value::Array(run.inputs.iter().map(|block| Value::String(hex_bytes(block))).collect())),
        ("limits", limits),
    ])
}

/// Runs `body` on a live handle and turns its outcome into a status code.
///
/// # Safety
///
/// `handle` is null or a live handle from [`m6h_create`] that no other thread is using.
unsafe fn with_host(handle: *mut ShellHost, body: impl FnOnce(&mut ShellHost) -> Result<(), Failure>) -> i32 {
    // SAFETY: the caller's contract.
    let Some(shell) = (unsafe { handle.as_mut() }) else {
        return M6H_E_INVALID_ARGUMENT;
    };
    if shell.poisoned {
        return M6H_E_POISONED;
    }
    let done = catch_unwind(AssertUnwindSafe(|| {
        let result = body(shell);
        if matches!(result, Err((M6H_E_UNAVAILABLE, _))) && shell.device_lost() {
            shell.lose_earlier();
        }
        result
    }));
    // No row tells what a call that panicked had begun.
    if done.is_err() {
        evidence::lose();
    }
    match done {
        Ok(Ok(())) => M6H_OK,
        Ok(Err((code, text))) => {
            shell.error = text;
            code
        }
        Err(_) => {
            shell.poisoned = true;
            shell.error = "a call panicked; the handle only answers M6H_E_POISONED now".to_owned();
            M6H_E_POISONED
        }
    }
}

/// The version of this C interface, [`M6H_ABI_VERSION`].
#[no_mangle]
pub extern "C" fn m6h_abi_version() -> u32 {
    M6H_ABI_VERSION
}

/// Binds a core context, loads the shipped model from `assets`, adopts its solved state, opens the view and starts
/// the preparation of its publication. On success `*out` is the new handle; on failure it is null and
/// [`m6h_last_error`] with a null handle gives the reason.
///
/// # Safety
///
/// `functions` points to the [`c600_render_ffi::SYMBOLS`] exports of one loaded `sa2_interop.dll`, and `context` is
/// a context that DLL created, with a surface attached; both stay valid, and the context is used by nothing else,
/// until [`m6h_destroy`]. `assets` points to `assets_len` bytes, the UTF-8 path of the assets folder; `out` points to
/// a writable handle.
#[no_mangle]
pub unsafe extern "C" fn m6h_create(
    functions: *const CoreFunctions,
    context: *mut c_void,
    assets: *const u8,
    assets_len: usize,
    out: *mut *mut ShellHost,
) -> i32 {
    if out.is_null() {
        return M6H_E_INVALID_ARGUMENT;
    }
    // SAFETY: `out` is writable (the contract).
    unsafe { *out = ptr::null_mut() };
    let attempt = catch_unwind(AssertUnwindSafe(|| {
        if functions.is_null() || context.is_null() || assets.is_null() {
            return Err((M6H_E_INVALID_ARGUMENT, "a null function table, context or assets path".to_owned()));
        }
        // SAFETY: `assets` holds `assets_len` readable bytes (the contract).
        let bytes = unsafe { std::slice::from_raw_parts(assets, assets_len) };
        let path = std::str::from_utf8(bytes)
            .map_err(|_| (M6H_E_INVALID_ARGUMENT, "the assets path is not UTF-8".to_owned()))?;
        // SAFETY: the table and the context come from one loaded core and stay valid (the contract).
        let core = unsafe { DllCore::new(*functions, context) }
            .map_err(|status| (M6H_E_CORE, format!("the core context was not bound: {}", status.name())))?;
        ShellHost::create(
            core,
            Preload::deferred(Path::new(path)),
            preview::PreviewDrawing::new(context, unsafe { (*functions).last_error }),
        )
    }));
    // SAFETY: as above.
    unsafe { created(attempt, out) }
}

/// Writes a created handle to `*out`, or records why the creation failed.
///
/// # Safety
///
/// `out` points to a writable handle.
unsafe fn created(attempt: std::thread::Result<Result<ShellHost, Failure>>, out: *mut *mut ShellHost) -> i32 {
    let failure = match attempt {
        Ok(Ok(shell)) => {
            // SAFETY: the contract.
            unsafe { *out = Box::into_raw(Box::new(shell)) };
            return M6H_OK;
        }
        Ok(Err(failure)) => failure,
        Err(_) => (M6H_E_POISONED, "creation panicked".to_owned()),
    };
    CREATE_ERROR.with(|e| *e.borrow_mut() = failure.1);
    failure.0
}

/// Charter E3's startup (a draft): starts the loads that [`m6h_create`] makes from the assets folder `assets` (UTF-8,
/// `assets_len` bytes), the shipped model's kernel and its verified geometry, each on a thread of its own, and with
/// `session` 1 also the exact model's, which [`m6h_open_session`] pins the twist menu with; `session` 0 starts no
/// exact load. The call returns at once with the preload in `*out`, which [`m6h_create_preloaded`] takes and
/// [`m6h_preload_free`] frees. A load's failure is answered where the load is joined, as without a preload, and a load
/// whose thread does not start runs there.
///
/// A null or non-UTF-8 path or a `session` other than 0 or 1 answers [`M6H_E_INVALID_ARGUMENT`] and starts nothing;
/// [`m6h_last_error`] with a null handle gives the reason.
///
/// # Safety
///
/// `assets` points to `assets_len` readable bytes; `out` points to a writable preload.
#[no_mangle]
pub unsafe extern "C" fn m6h_preload(
    assets: *const u8,
    assets_len: usize,
    session: u32,
    out: *mut *mut Preload,
) -> i32 {
    if out.is_null() {
        return M6H_E_INVALID_ARGUMENT;
    }
    // SAFETY: `out` is writable (the contract).
    unsafe { *out = ptr::null_mut() };
    let attempt = catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: the contract.
        let path = unsafe { utf8(assets, assets_len, "assets path") }?;
        let session = match session {
            0 => false,
            1 => true,
            other => return Err((M6H_E_INVALID_ARGUMENT, format!("{other} is not a session flag of this interface"))),
        };
        Ok(Preload::start(Path::new(path), session))
    }));
    let failure = match attempt {
        Ok(Ok(preload)) => {
            // SAFETY: as above.
            unsafe { *out = Box::into_raw(Box::new(preload)) };
            return M6H_OK;
        }
        Ok(Err(failure)) => failure,
        Err(_) => (M6H_E_POISONED, "the preload panicked".to_owned()),
    };
    CREATE_ERROR.with(|e| *e.borrow_mut() = failure.1);
    failure.0
}

/// [`m6h_create`] from the assets folder of `preload`, with the loads that [`m6h_preload`] started: the call joins
/// the kernel's and then the geometry's load where [`m6h_create`] makes them, and a load that failed answers as it
/// does there. An exact model's load stays with the handle until [`m6h_open_session`] takes it. The call takes
/// `preload` whatever it answers; a null `preload` answers [`M6H_E_INVALID_ARGUMENT`].
///
/// # Safety
///
/// As [`m6h_create`] for `functions`, `context` and `out`; `preload` is null or a preload from [`m6h_preload`] that
/// no call has taken or freed, and it is not used again.
#[no_mangle]
pub unsafe extern "C" fn m6h_create_preloaded(
    functions: *const CoreFunctions,
    context: *mut c_void,
    preload: *mut Preload,
    out: *mut *mut ShellHost,
) -> i32 {
    // SAFETY: the contract; the preload is this call's from here on.
    let preload = (!preload.is_null()).then(|| unsafe { Box::from_raw(preload) });
    if out.is_null() {
        return M6H_E_INVALID_ARGUMENT;
    }
    // SAFETY: `out` is writable (the contract).
    unsafe { *out = ptr::null_mut() };
    let attempt = catch_unwind(AssertUnwindSafe(|| {
        let Some(preload) = preload else {
            return Err((M6H_E_INVALID_ARGUMENT, "a null preload".to_owned()));
        };
        if functions.is_null() || context.is_null() {
            return Err((M6H_E_INVALID_ARGUMENT, "a null function table or context".to_owned()));
        }
        // SAFETY: the table and the context come from one loaded core and stay valid (the contract).
        let core = unsafe { DllCore::new(*functions, context) }
            .map_err(|status| (M6H_E_CORE, format!("the core context was not bound: {}", status.name())))?;
        ShellHost::create(core, *preload, preview::PreviewDrawing::new(context, unsafe { (*functions).last_error }))
    }));
    // SAFETY: as above.
    unsafe { created(attempt, out) }
}

/// Frees a preload that no call took. The call waits for the loads still running and drops their results.
///
/// # Safety
///
/// `preload` is null or a preload from [`m6h_preload`] that no call has taken or freed; it is not used again.
#[no_mangle]
pub unsafe extern "C" fn m6h_preload_free(preload: *mut Preload) {
    if !preload.is_null() {
        // SAFETY: the contract; a panic in a destructor is not carried across the C boundary.
        let _ = catch_unwind(AssertUnwindSafe(|| drop(unsafe { Box::from_raw(preload) })));
    }
}

/// Sets the view's 4D rotation (16 floats, column-major, as the core's frame input takes it) as a new camera version.
///
/// # Safety
///
/// `handle` is a live handle that no other thread is using; `matrix` points to 16 readable floats.
#[no_mangle]
pub unsafe extern "C" fn m6h_set_camera(handle: *mut ShellHost, matrix: *const f32) -> i32 {
    if matrix.is_null() {
        return M6H_E_INVALID_ARGUMENT;
    }
    // SAFETY: 16 readable floats (the contract); no alignment is assumed.
    let matrix = unsafe { ptr::read_unaligned(matrix.cast::<[f32; 16]>()) };
    // SAFETY: the contract.
    unsafe {
        with_host(handle, |shell| {
            shell.host.set_camera(VIEW);
            let version = shell.host.view(VIEW).map_or(0, |v| v.camera);
            shell.host.backend.set_camera_matrix(VIEW, version, matrix);
            if let Some(view) = &mut shell._recorded.1 { **view = matrix.map(f32::to_bits); }
            Ok(())
        })
    }
}

/// Sets the view's viewport in pixels; it must equal the surface's size, which the shell sets with `sa2_resize`. An
/// open Local takes the same viewport, and panes must lie inside it.
///
/// # Safety
///
/// `handle` is a live handle that no other thread is using.
#[no_mangle]
pub unsafe extern "C" fn m6h_set_viewport(handle: *mut ShellHost, width: u32, height: u32) -> i32 {
    // SAFETY: the contract.
    unsafe {
        with_host(handle, |shell| {
            shell.host.set_viewport(VIEW, (width, height));
            for &view in shell.beside.keys() {
                shell.host.set_viewport(view, (width, height));
            }
            Ok(())
        })
    }
}

/// Sets the shape that `view`'s frames draw with (version 9, ADR-D02; the core's ABI 6 `sa2_view_shape_set`):
/// `shape` points to four floats, the cell shrink, the sticker shrink, d4 and the zoom, or is null for the defaults,
/// the core's ABI 5 constants, which a view keeps until this call. A view that is not open, or a value that is not
/// finite or lies outside the core's range, answers [`M6H_E_INVALID_ARGUMENT`] and changes nothing. The core keeps
/// the shape across a recovery.
///
/// # Safety
///
/// `handle` is a live handle that no other thread is using; `shape` is null or points to 4 readable floats.
#[no_mangle]
pub unsafe extern "C" fn m6h_set_view_shape(handle: *mut ShellHost, view: u64, shape: *const f32) -> i32 {
    let shape = (!shape.is_null()).then(|| {
        // SAFETY: 4 readable floats (the contract); no alignment is assumed.
        let [cell_shrink, sticker_shrink, d4, zoom] = unsafe { ptr::read_unaligned(shape.cast::<[f32; 4]>()) };
        Sa2ViewShape { cell_shrink, sticker_shrink, d4, zoom, ..Sa2ViewShape::new() }
    });
    // SAFETY: the contract.
    unsafe {
        with_host(handle, |shell| {
            let id = ViewId(view);
            if !shell.names_open_view(id) {
                return Err((M6H_E_INVALID_ARGUMENT, format!("view {view} is not an open view of this host")));
            }
            if shape.is_some_and(|s| !s.in_range()) {
                return Err((
                    M6H_E_INVALID_ARGUMENT,
                    "a view shape value is not finite or out of its range".to_owned(),
                ));
            }
            shell.host.backend.set_view_shape(id, shape).map_err(host_error)?;
            Ok(())
        })
    }
}

/// Sets the focus that `view`'s frames draw with (version 12, ADR-D02 B18c; the core's ABI 9 `sa2_view_focus_set`):
/// `projection` 0 (perspective) or 1 (orthographic), `focus_cell` a cell 0..599 whose centre is the pole, turned to
/// +w before the view's camera, or `u32::MAX` for none, `focus_cos` the least dot product with the pole of a drawn
/// sticker's posed centre (-1..1), and `spread` 1..3, which pulls the cells apart. (0, `u32::MAX`, -1, 1) restores
/// the default, which draws as before. A view that is not open, or a value out of range, answers
/// [`M6H_E_INVALID_ARGUMENT`] and changes nothing. The core keeps the focus across a recovery.
///
/// # Safety
///
/// `handle` is a live handle that no other thread is using.
#[no_mangle]
pub unsafe extern "C" fn m6h_set_view_focus(
    handle: *mut ShellHost,
    view: u64,
    projection: u32,
    focus_cell: u32,
    focus_cos: f32,
    spread: f32,
) -> i32 {
    let focus = Sa2ViewFocus { projection, focus_cell, focus_cos, spread, ..Sa2ViewFocus::new() };
    // SAFETY: the contract.
    unsafe {
        with_host(handle, |shell| {
            let id = ViewId(view);
            if !shell.names_open_view(id) {
                return Err((M6H_E_INVALID_ARGUMENT, format!("view {view} is not an open view of this host")));
            }
            if !focus.in_range() {
                return Err((
                    M6H_E_INVALID_ARGUMENT,
                    "a view focus value is not finite or out of its range".to_owned(),
                ));
            }
            // The core reads the clip only with a pole.
            let crops = focus.focus_cell != u32::MAX && focus.focus_cos > -1.0;
            let focus = (focus != Sa2ViewFocus::defaults()).then_some(focus);
            shell.host.backend.set_view_focus(id, focus).map_err(host_error)?;
            if crops {
                shell.cropped.insert(id);
            } else {
                shell.cropped.remove(&id);
            }
            Ok(())
        })
    }
}

/// Asks the core's ID pass at target pixel `(x, y)` of the newest frame (version 14, ADR-D02 B17): in a composite frame
/// the pane that holds the point answers. Writes the ticket that [`m6h_pick_poll`] answers. Until a frame draws its
/// revision's publication, or for a point outside the frame, the call is refused and nothing is asked.
///
/// # Safety
///
/// `handle` is a live handle that no other thread is using, and `out_ticket` is null or writable.
#[no_mangle]
pub unsafe extern "C" fn m6h_pick_request(handle: *mut ShellHost, x: u32, y: u32, out_ticket: *mut u64) -> i32 {
    // SAFETY: the contract.
    unsafe {
        with_host(handle, |shell| {
            if out_ticket.is_null() {
                return Err((M6H_E_INVALID_ARGUMENT, "out_ticket is null".to_owned()));
            }
            let frame = shell
                .host
                .backend
                .newest_frame()
                .ok_or_else(|| (M6H_E_UNAVAILABLE, "no frame was submitted yet".to_owned()))?;
            if shell.last_frame.publication_revision != shell.last_frame.engine_revision {
                return Err((M6H_E_UNAVAILABLE, "the frame's pick resources are not ready".to_owned()));
            }
            // Live picks stay refused in any rect where the last confirmed frame or any frame submitted since showed a record.
            if shell.past.blocks_live_pick(x, y) {
                return Err((M6H_E_UNAVAILABLE, "a reference pane has no live pick".to_owned()));
            }
            let ticket = shell.host.backend.request_pick(frame, x, y).map_err(host_error)?;
            let seen = shell.preview.seen(shell.last_frame.sequence);
            shell.picks.insert(ticket.0, (shell.last_frame.engine_revision, seen));
            out_ticket.write(ticket.0);
            Ok(())
        })
    }
}

/// Answers a pick of [`m6h_pick_request`] without waiting (version 14, ADR-D02 B17): pending until the ID pass
/// completes, then the sticker, piece and slot under the point, or stale when the core found the frame's bindings
/// moved or the head moved past the revision the frame drew (a stale hit is dropped, never resolved against a newer
/// state). An answered or stale pick is forgotten; polling it again is refused.
///
/// # Safety
///
/// `handle` is a live handle that no other thread is using, and `out` is writable.
#[no_mangle]
pub unsafe extern "C" fn m6h_pick_poll(handle: *mut ShellHost, ticket: u64, out: *mut M6hPick) -> i32 {
    // SAFETY: the contract.
    unsafe {
        with_host(handle, |shell| {
            if out.is_null() {
                return Err((M6H_E_INVALID_ARGUMENT, "out is null".to_owned()));
            }
            let (revision, (ahead, step)) = shell
                .picks
                .get(&ticket)
                .cloned()
                .ok_or_else(|| (M6H_E_INVALID_ARGUMENT, format!("no live pick {ticket}")))?;
            let row = match shell.host.backend.poll_pick_row(PickTicket(ticket)) {
                Ok(row) => row,
                Err(error) => {
                    shell.picks.remove(&ticket);
                    return Err(host_error(error));
                }
            };
            let mut pick = M6hPick { view: row.view, engine_revision: revision, ..M6hPick::default() };
            if row.state == c600_render::abi::PICK_PENDING {
                out.write(pick);
                return Ok(());
            }
            shell.picks.remove(&ticket);
            if row.state == c600_render::abi::PICK_STALE || revision != shell.assigned {
                pick.state = M6H_PICK_STALE;
            } else {
                pick.state = M6H_PICK_READY;
                if row.instance != 0 {
                    let sticker = row.instance - 1;
                    let (piece, mut slot, lattice) = shell.resolve_sticker(sticker)?;
                    if ahead.contains(&ViewId(row.view)) {
                        slot = shell.slot_in_preview(step, sticker, slot)?;
                    }
                    pick = M6hPick { hit: 1, sticker, piece, slot, lattice: u32::from(lattice), ..pick };
                }
            }
            out.write(pick);
            Ok(())
        })
    }
}

/// Sets the layout that `view`'s frames draw with (version 13, ADR-D02 B23; the core's ABI 10 `sa2_view_layout_set`):
/// `layout` null for the projection chain, or a `sa2_view_layout` row (1560 bytes: the struct size, the kind, J, K, the
/// 20 rings' origins, each cell's ring and half-step), which the shell fills from Look Lab's hopf-rings.json. The core
/// checks the rings against its own cells. A view that is not open, a row of another size or a value out of range
/// answers [`M6H_E_INVALID_ARGUMENT`] and changes nothing; rings that do not fit the core's cells answer the core's
/// refusal. The core keeps the layout across a recovery.
///
/// # Safety
///
/// `handle` is a live handle that no other thread is using, and `layout` is null or points to a readable row.
#[no_mangle]
pub unsafe extern "C" fn m6h_set_view_layout(handle: *mut ShellHost, view: u64, layout: *const Sa2ViewLayout) -> i32 {
    // SAFETY: the contract.
    let row = unsafe { layout.as_ref() }.copied();
    // SAFETY: the contract.
    unsafe {
        with_host(handle, |shell| {
            let id = ViewId(view);
            if !shell.names_open_view(id) {
                return Err((M6H_E_INVALID_ARGUMENT, format!("view {view} is not an open view of this host")));
            }
            if row.is_some_and(|l| l.struct_size as usize != std::mem::size_of::<Sa2ViewLayout>() || !l.in_range()) {
                return Err((
                    M6H_E_INVALID_ARGUMENT,
                    "a view layout row has another size or a value out of range".to_owned(),
                ));
            }
            shell.host.backend.set_view_layout(id, row.as_ref()).map_err(host_error)
        })
    }
}

/// Moves `view`'s picture by (`dx`, `dy`) pixels of the core's target, x right and y down, inside its pane (version
/// 16, the owner's item of 1 December 2026, "Ctrl+left-drag pans"; the core's ABI 11 `sa2_view_pan_set`): every frame
/// and pane that draws the view, and their ID passes, so a pick follows the picture. (0, 0) restores it and draws as
/// before. A view that is not open, or `dx` or `dy` beyond `SA2_VIEW_PAN_MAX` (8191) either way, answers
/// [`M6H_E_INVALID_ARGUMENT`] and changes nothing. The core keeps the pan across a recovery and with the view's
/// shape, focus and layout. The pan is view-only: the session, the labels and the command log never see it.
///
/// # Safety
///
/// `handle` is a live handle that no other thread is using.
#[no_mangle]
pub unsafe extern "C" fn m6h_set_view_pan(handle: *mut ShellHost, view: u64, dx: i32, dy: i32) -> i32 {
    // SAFETY: the contract.
    unsafe {
        with_host(handle, |shell| {
            let id = ViewId(view);
            if !shell.names_open_view(id) {
                return Err((M6H_E_INVALID_ARGUMENT, format!("view {view} is not an open view of this host")));
            }
            let range = -VIEW_PAN_MAX..=VIEW_PAN_MAX;
            if !range.contains(&dx) || !range.contains(&dy) {
                return Err((
                    M6H_E_INVALID_ARGUMENT,
                    format!("a view pan ({dx}, {dy}) lies outside -{VIEW_PAN_MAX}..{VIEW_PAN_MAX}"),
                ));
            }
            shell.host.backend.set_view_pan(id, dx, dy).map_err(host_error)?;
            Ok(())
        })
    }
}

/// Sets one channel of a revision's piece style (version 10, ADR-D02 B14; the core's ABI 7 `sa2_style_set`):
/// `revision` is the engine revision the shell computed the style for (checkpoint C3.2, finding F1: added to ABI 10
/// before any release, no new number, as [`m6h_set_transform`]'s). The adopted revision's style is set at once; one
/// for a revision handed out but not adopted yet (after a committed twist) is held and set with that revision's
/// adoption, so its first frame draws it, and a newer one for the same channel replaces it. An older revision than
/// the adopted one answers [`M6H_E_UNAVAILABLE`] (send it again for the shown revision) and one never handed out
/// [`M6H_E_INVALID_ARGUMENT`]; neither changes anything. `channel` 0 is the fill (a palette entry in the low four bits, bit 7 the dim set) and 1 the outline (a palette
/// entry). With `by_pose` 0, `styles` holds one byte per piece (`count` = 177,120). With `by_pose` 1 it holds one byte
/// per pose of the session's head, which must be the adopted revision, and the host expands it to pieces with the
/// head's own pose index; a head or a `revision` that is not adopted yet answers [`M6H_E_UNAVAILABLE`] (set it again
/// once the revision is shown), and a session without Jumble [`M6H_E_SESSION`]. A null `styles` with `count` 0 clears the
/// channel. The core drops the style at the next adoption, so the shell sets it again for each revision. A wrong
/// count or a byte with bits outside the channel's answers [`M6H_E_INVALID_ARGUMENT`] and changes nothing.
///
/// # Safety
///
/// `handle` is a live handle that no other thread is using; `styles` is null or points to `count` readable bytes.
#[no_mangle]
pub unsafe extern "C" fn m6h_set_piece_style(
    handle: *mut ShellHost,
    revision: u64,
    channel: u32,
    styles: *const u8,
    count: u32,
    by_pose: u32,
) -> i32 {
    // SAFETY: `count` readable bytes (the contract).
    let bytes = (!styles.is_null()).then(|| unsafe { std::slice::from_raw_parts(styles, count as usize) });
    // SAFETY: the contract.
    unsafe {
        with_host(handle, |shell| {
            let adopted = shell.revision;
            let held = revision > adopted && revision <= shell.assigned;
            if revision != adopted && !held {
                let code = if revision < adopted { M6H_E_UNAVAILABLE } else { M6H_E_INVALID_ARGUMENT };
                return Err((
                    code,
                    format!("the style's revision {revision} is neither the adopted {adopted} nor handed out"),
                ));
            }
            let pieces = match (bytes, by_pose) {
                (None, 0 | 1) if count == 0 => None,
                (Some(bytes), 0) if bytes.len() == PIECES => Some(bytes.to_vec()),
                (Some(_), 1) if held => {
                    return Err((M6H_E_UNAVAILABLE, "a per-pose style is set for the adopted revision only".to_owned()))
                }
                (Some(bytes), 1) => {
                    let adopted = shell.digests.get(&adopted).cloned().unwrap_or_default();
                    let (digest, index) = shell.turns_read()?.pose_index().map_err(|e| (M6H_E_SESSION, e))?;
                    let (ids, poses) = index
                        .ok_or_else(|| (M6H_E_SESSION, "a per-pose style needs a session with Jumble on".to_owned()))?;
                    if digest != adopted {
                        return Err((
                            M6H_E_UNAVAILABLE,
                            "the session's head is not the adopted revision yet".to_owned(),
                        ));
                    }
                    if bytes.len() != poses {
                        return Err((M6H_E_INVALID_ARGUMENT, format!("{} bytes for {poses} poses", bytes.len())));
                    }
                    Some(ids.iter().map(|&id| bytes[id as usize]).collect())
                }
                _ => {
                    return Err((
                        M6H_E_INVALID_ARGUMENT,
                        "a piece style is null with count 0, or one byte per piece or pose".to_owned(),
                    ))
                }
            };
            if pieces.as_deref().is_some_and(|bytes| !piece_style_valid(bytes, channel))
                || channel > STYLE_CHANNEL_STATUS
            {
                return Err((M6H_E_INVALID_ARGUMENT, "a piece style channel or its bytes are invalid".to_owned()));
            }
            if held {
                shell.pending_styles[channel as usize] = Some((revision, pieces));
                return Ok(());
            }
            shell.host.backend.set_piece_style(revision, pieces.as_deref(), channel).map_err(host_error)
        })
    }
}

/// Sets the adopted revision's transform (ADR-D02 B18; the core's `sa2_transform_set`, added to ABI 10 before any
/// release): `plane` holds the engine-named plane's u then v (8 floats), `angle` the twist's angle (R(angle) turns u
/// toward v and is the twist), `moving` one byte per piece (177,120; 1 for a piece that turns) and `phase` 0..1. The
/// moving pieces draw turned by R((phase - 1) * angle): phase 1 draws the revision's own poses and phase 0 the poses
/// before the twist that entered it, so a sweep runs the phase from 0 to 1 after a commit, and a turn preview of a
/// twist not yet committed passes the negated angle at phase 0. A null `moving` with `count` 0 clears it. The core
/// drops it at the next adoption. `revision` is the engine revision the row was read at ([`m6h_twist_transform`]'s
/// `out_revision`): a transform is set only while that revision is the adopted one, so a row is never drawn on another
/// revision (review finding B18-04); a clear ignores it. A revision handed out but not adopted yet (after a committed
/// twist, before its adoption) is held and set with that revision's adoption (ADR-D02 B18 rest: the sweep's phase 0 is
/// drawn on the revision's first frame); a newer one replaces it, and a clear leaves it. A wrong count, a byte other than 0 or 1, a plane that is not
/// finite or not two orthogonal unit vectors (the core's tolerance), an angle outside -pi..pi, a phase outside 0..1,
/// or another revision answers [`M6H_E_INVALID_ARGUMENT`] and changes nothing (B18-07); the plane is read only once
/// `moving` holds one byte per piece (B18-01).
///
/// # Safety
///
/// `handle` is a live handle that no other thread is using; `plane` is null or points to 8 readable floats; `moving`
/// is null or points to `count` readable bytes.
#[no_mangle]
pub unsafe extern "C" fn m6h_set_transform(
    handle: *mut ShellHost,
    revision: u64,
    plane: *const f32,
    angle: f32,
    moving: *const u8,
    count: u32,
    phase: f32,
) -> i32 {
    // SAFETY: `count` readable bytes (the contract).
    let bytes = (!moving.is_null()).then(|| unsafe { std::slice::from_raw_parts(moving, count as usize) });
    // SAFETY: the contract.
    unsafe {
        with_host(handle, |shell| {
            let invalid = |detail: &str| Err((M6H_E_INVALID_ARGUMENT, detail.to_owned()));
            let plane = match bytes {
                None if count == 0 => [[0.0; 4]; 2],
                Some(bytes) if bytes.len() == PIECES && !plane.is_null() => {
                    // SAFETY: 8 readable floats (the contract), read only for a full moving set.
                    let rows = std::slice::from_raw_parts(plane, 8);
                    [[rows[0], rows[1], rows[2], rows[3]], [rows[4], rows[5], rows[6], rows[7]]]
                }
                _ => return invalid("a transform is a plane with one byte per piece, or null with count 0"),
            };
            let held = bytes.is_some() && revision > shell.revision && revision <= shell.assigned;
            if let Some(bytes) = bytes {
                if revision != shell.revision && !held {
                    let detail = format!(
                        "the row's revision {revision} is neither the adopted {} nor handed out",
                        shell.revision
                    );
                    return Err((M6H_E_INVALID_ARGUMENT, detail));
                }
                if bytes.iter().any(|&byte| byte > 1) {
                    return invalid("a moving byte is not 0 or 1");
                }
                if !transform_plane_valid(&plane) {
                    return invalid("a transform's plane is not two finite orthogonal unit vectors");
                }
                let pi = std::f32::consts::PI;
                let angle_ok = angle.is_finite() && (-pi..=pi).contains(&angle);
                if !angle_ok || !(phase.is_finite() && (0.0..=1.0).contains(&phase)) {
                    return invalid("a transform's angle is finite within -pi..pi and its phase within 0..1");
                }
            }
            if held {
                let moving = bytes.unwrap_or_default().to_vec();
                shell.pending_transform = Some(PendingTransform { revision, plane, angle, moving, phase });
                return Ok(());
            }
            let adopted = shell.revision;
            shell.host.backend.set_transform(adopted, &plane, angle, bytes, phase).map_err(host_error)
        })
    }
}

/// A transform [`m6h_set_transform`] holds for a revision handed out but not adopted yet.
struct PendingTransform {
    revision: u64,
    plane: [[f32; 4]; 2],
    angle: f32,
    moving: Vec<u8>,
    phase: f32,
}

/// The core's check of a transform's plane (`SA2_TRANSFORM_PLANE_TOLERANCE`, 1e-3): finite, unit, orthogonal rows.
fn transform_plane_valid(plane: &[[f32; 4]; 2]) -> bool {
    let dot = |a: &[f32; 4], b: &[f32; 4]| a.iter().zip(b).map(|(x, y)| f64::from(*x) * f64::from(*y)).sum::<f64>();
    let [u, v] = plane;
    u.iter().chain(v).all(|x| x.is_finite())
        && (dot(u, u) - 1.0).abs() <= 1e-3
        && (dot(v, v) - 1.0).abs() <= 1e-3
        && dot(u, v).abs() <= 1e-3
}

/// The certified transform row (ADR-D02 B18, row J03) of item `item` of the pinned menu at cap `cap` at the session's
/// head, without committing it ([`turns::Turns::twist_transform`]). On [`M6H_OK`] `out_revision` is the engine
/// revision handed to that head, the row's revision, which [`m6h_set_transform`] names (B18-04); and `out_status` is 1
/// and the row is written: `out_plane` (8 floats, u then v), `out_angle` (in (0, pi]) and `out_moving` (177,120 bytes,
/// 1 for a moving piece); or it is 0 and nothing else is written, when the twist is not admissible there (blocked,
/// uncertain, off the menu, or moving a piece that carries a protected orbit, as the command layer judges a press:
/// B18-02) or turns no plane: no moving set is guessed, so a caller draws no sweep and no preview. A session without
/// Jumble answers [`M6H_E_SESSION`].
///
/// # Safety
///
/// `handle` is a live handle that no other thread is using; `out_plane` points to 8 writable floats, `out_angle`,
/// `out_status` and `out_revision` to one writable value each and `out_moving` to 177,120 writable bytes.
#[allow(clippy::too_many_arguments)]
#[no_mangle]
pub unsafe extern "C" fn m6h_twist_transform(
    handle: *mut ShellHost,
    cap: u32,
    item: u64,
    out_plane: *mut f32,
    out_angle: *mut f32,
    out_moving: *mut u8,
    out_status: *mut u32,
    out_revision: *mut u64,
) -> i32 {
    let out = (out_plane, out_angle, out_moving, out_status, out_revision);
    // SAFETY: the contract.
    unsafe { with_host(handle, |shell| transform_row(shell, out, |turns| turns.twist_transform(cap, item))) }
}

/// K2: [`m6h_twist_transform`] without Jumble too, for a turn that the solver only points at.
///
/// # Safety
///
/// As [`m6h_twist_transform`].
#[allow(clippy::too_many_arguments)]
#[no_mangle]
pub unsafe extern "C" fn m6h_turn_transform(
    handle: *mut ShellHost,
    cap: u32,
    item: u64,
    out_plane: *mut f32,
    out_angle: *mut f32,
    out_moving: *mut u8,
    out_status: *mut u32,
    out_revision: *mut u64,
) -> i32 {
    let out = (out_plane, out_angle, out_moving, out_status, out_revision);
    // SAFETY: the contract.
    unsafe { with_host(handle, |shell| transform_row(shell, out, |turns| turns.turn_transform(cap, item))) }
}

type RowOut = (*mut f32, *mut f32, *mut u8, *mut u32, *mut u64);

/// Writes the row that `read` gives to the outputs of [`m6h_twist_transform`], whose contract they keep.
unsafe fn transform_row(
    shell: &mut ShellHost,
    (out_plane, out_angle, out_moving, out_status, out_revision): RowOut,
    read: impl FnOnce(&mut turns::Turns) -> Result<Option<c600_display::plan::TransformInput>, String>,
) -> Result<(), (i32, String)> {
    let outputs = [out_plane.is_null(), out_angle.is_null(), out_moving.is_null(), out_status.is_null()];
    if outputs.contains(&true) || out_revision.is_null() {
        return Err((M6H_E_INVALID_ARGUMENT, "an output is null".to_owned()));
    }
    let row = read(shell.turns_read()?).map_err(|e| (M6H_E_SESSION, e))?;
    let row = row.and_then(|row| row.plane.as_ref().map(|p| p.as_f32()).map(|p| (row, p)));
    // SAFETY: the caller's contract.
    unsafe {
        out_revision.write(shell.assigned);
        let Some((row, plane)) = row else {
            out_status.write(0);
            return Ok(());
        };
        let mut moving = vec![0u8; PIECES];
        for piece in row.moving.as_u32() {
            moving[piece as usize] = 1;
        }
        std::ptr::copy_nonoverlapping(plane.as_ptr(), out_plane, 8);
        std::ptr::copy_nonoverlapping(moving.as_ptr(), out_moving, PIECES);
        out_angle.write(row.angle);
        out_status.write(1);
    }
    Ok(())
}

/// The exact release check of menu item `item` at cap `cap`, at the adopted head `revision` only. It waits for nothing: a
/// worker computes the check ([`reads`]), and until it is known the answer is `{"status":"pending"}`, so the caller asks
/// again in the next frame. The first question about another turn or another head starts its check and stops the one before.
/// Then the answer is the kernel's (`c600_jumble::observe::cuts::release_check`): the turn is allowed only when `admissible`
/// is true, and a blocked one has every piece that crosses its cut in `blocked_by`. A check that failed answers
/// [`M6H_E_SESSION`] once, and the next question starts it again. While a key batch holds the session, the answer is pending.
///
/// # Safety
/// The handle is live and exclusively owned.
#[no_mangle]
pub unsafe extern "C" fn m6h_slice_check(handle: *mut ShellHost, revision: u64, cap: u32, item: u64) -> i32 {
    unsafe {
        with_host(handle, |shell| {
            let mut check = None;
            if shell.settle_keys(Wait::No)? {
                if revision != shell.revision || revision != shell.assigned {
                    return Err((M6H_E_UNAVAILABLE, "the slice preview's revision is no longer current".to_owned()));
                }
                let turns = shell.turns.as_mut().ok_or_else(|| (M6H_E_SESSION, "no session is open".to_owned()))?;
                check = turns.release_check(cap, item).map_err(|e| (M6H_E_SESSION, e))?;
            }
            shell.answer = check.unwrap_or_else(|| "{\"status\":\"pending\"}".to_owned());
            Ok(())
        })
    }
}

/// Sets style slot `slot` (1 to 4; a one-view frame uses slot 1), or clears it with a null `style` (version 10,
/// ADR-D02 B14; the core's ABI 7 `sa2_view_style_set`): the tint and dim modes, the dim amount, the outline width, a
/// 16-entry RGBA palette and a row-major 3x3 output colour matrix, laid out as `sa2_view_style` (348 bytes; ADR-D02 B20 adds the slice). Unknown
/// bits or values out of range answer [`M6H_E_INVALID_ARGUMENT`] and change nothing.
///
/// # Safety
///
/// `handle` is a live handle that no other thread is using; `style` is null or points to a readable `sa2_view_style`.
#[no_mangle]
pub unsafe extern "C" fn m6h_set_view_style(handle: *mut ShellHost, slot: u32, style: *const Sa2ViewStyle) -> i32 {
    // SAFETY: a readable row (the contract); no alignment is assumed.
    let style = (!style.is_null()).then(|| unsafe { ptr::read_unaligned(style) });
    // SAFETY: the contract.
    unsafe {
        with_host(handle, |shell| {
            if !(1..=STYLE_SLOTS).contains(&slot)
                || style.is_some_and(|s| s.struct_size as usize != std::mem::size_of::<Sa2ViewStyle>() || !s.in_range())
            {
                return Err((
                    M6H_E_INVALID_ARGUMENT,
                    "a style slot is 1..4 with values inside their ranges".to_owned(),
                ));
            }
            shell.host.backend.set_view_style(slot, style).map_err(host_error)?;
            shell.sliced[slot as usize - 1] = style.is_some_and(|style| style.slice_mode != SLICE_OFF);
            Ok(())
        })
    }
}

/// Opens Local, the second view (version 11, ADR-D02 B18b), at the viewport of the view and the identity camera, and
/// publishes it at the adopted revision; from then on each adoption publishes both views. Local is never closed: a
/// second call answers [`M6H_E_INVALID_ARGUMENT`]. While the device is lost the publication waits for
/// [`m6h_recover`].
///
/// # Safety
///
/// `handle` is a live handle that no other thread is using.
#[no_mangle]
pub unsafe extern "C" fn m6h_open_local(handle: *mut ShellHost) -> i32 {
    // SAFETY: the contract.
    unsafe {
        with_host(handle, |shell| {
            if shell.beside.contains_key(&LOCAL) {
                return Err((M6H_E_INVALID_ARGUMENT, "Local is open; it is hidden, never closed".to_owned()));
            }
            shell.show_beside(LOCAL)
        })
    }
}

/// Sets `view`'s 4D rotation (16 floats, column-major) as a new camera version (version 11): [`m6h_set_camera`] for
/// the view or an open Local. Another view answers [`M6H_E_INVALID_ARGUMENT`].
///
/// # Safety
///
/// `handle` is a live handle that no other thread is using; `matrix` points to 16 readable floats.
#[no_mangle]
pub unsafe extern "C" fn m6h_set_view_camera(handle: *mut ShellHost, view: u64, matrix: *const f32) -> i32 {
    if matrix.is_null() {
        return M6H_E_INVALID_ARGUMENT;
    }
    // SAFETY: 16 readable floats (the contract); no alignment is assumed.
    let matrix = unsafe { ptr::read_unaligned(matrix.cast::<[f32; 16]>()) };
    // SAFETY: the contract.
    unsafe {
        with_host(handle, |shell| {
            let id = ViewId(view);
            if !shell.names_open_view(id) {
                return Err((M6H_E_INVALID_ARGUMENT, format!("view {view} is not an open view of this host")));
            }
            shell.host.set_camera(id);
            let version = shell.host.view(id).map_or(0, |v| v.camera);
            shell.host.backend.set_camera_matrix(id, version, matrix);
            if let Some(view) = shell._recorded.1.as_mut().filter(|_| id == VIEW) {
                **view = matrix.map(f32::to_bits);
            }
            Ok(())
        })
    }
}

/// Shows (`visible` 1) or hides (0) an open Local (version 11): a hidden Local gets no pane and no draw, and its
/// panes stay in the table for when it is shown again; its publications go on. The view (Global) is never hidden, and
/// another view or value answers [`M6H_E_INVALID_ARGUMENT`].
///
/// # Safety
///
/// `handle` is a live handle that no other thread is using.
#[no_mangle]
pub unsafe extern "C" fn m6h_set_view_visible(handle: *mut ShellHost, view: u64, visible: u32) -> i32 {
    // SAFETY: the contract.
    unsafe {
        with_host(handle, |shell| {
            match shell.beside.get_mut(&ViewId(view)).filter(|_| ViewId(view) == LOCAL && visible <= 1) {
                Some(local) => local.visible = visible == 1,
                None => return Err((M6H_E_INVALID_ARGUMENT, "only an open Local is hidden or shown, with 0 or 1".to_owned())),
            }
            Ok(())
        })
    }
}

/// Sets pane `pane` (0 to 3) of the pane table (version 11): `view` (the view or an open Local) drawn into the
/// rectangle at (`x`, `y`) of `width` by `height` surface pixels with style slot `style` (0 for none, else 1 to 4).
/// While any pane is set, [`m6h_frame`] draws composite frames. A fifth pane, another view, an empty rectangle or one
/// outside the viewport, one that overlaps another pane, or another style answers [`M6H_E_INVALID_ARGUMENT`] and
/// changes nothing. Two panes may name one view.
///
/// # Safety
///
/// `handle` is a live handle that no other thread is using.
#[no_mangle]
pub unsafe extern "C" fn m6h_set_pane(
    handle: *mut ShellHost,
    pane: u32,
    view: u64,
    x: i32,
    y: i32,
    width: u32,
    height: u32,
    style: u32,
) -> i32 {
    // SAFETY: the contract.
    unsafe {
        with_host(handle, |shell| {
            let invalid = |why: &str| Err((M6H_E_INVALID_ARGUMENT, why.to_owned()));
            if pane >= M6H_PANES_MAX {
                return invalid("There is room for four panes.");
            }
            let id = ViewId(view);
            if !shell.names_open_view(id) {
                return invalid("a pane names the view or another open one");
            }
            if id == OWN && shell.panes.iter().enumerate().any(|(i, p)| i != pane as usize && p.is_some_and(|p| p.view == OWN)) {
                return invalid("your own view has one pane");
            }
            if style > STYLE_SLOTS {
                return invalid("a pane's style is 0 or a style slot 1..4");
            }
            let set = Pane { view: id, x, y, width, height, style, flags: 0, reference: 0 };
            let viewport = shell.host.view(VIEW).map_or((0, 0), |v| v.viewport);
            if !set.rect().inside(viewport) {
                return invalid("a pane's rectangle is empty or lies outside the viewport");
            }
            let others = shell.panes.iter().enumerate().filter(|(i, _)| *i != pane as usize);
            if others.filter_map(|(_, other)| other.as_ref()).any(|other| other.rect().overlaps(&set.rect())) {
                return invalid("a pane overlaps another pane");
            }
            shell.panes[pane as usize] = Some(set);
            shell.past.clear_pane(pane, &mut shell.host.backend);
            Ok(())
        })
    }
}

/// Clears pane `pane` (0 to 3) of the pane table (version 11); with every pane clear, frames are one-view frames
/// again. Another index answers [`M6H_E_INVALID_ARGUMENT`].
///
/// # Safety
///
/// `handle` is a live handle that no other thread is using.
#[no_mangle]
pub unsafe extern "C" fn m6h_clear_pane(handle: *mut ShellHost, pane: u32) -> i32 {
    // SAFETY: the contract.
    unsafe {
        with_host(handle, |shell| {
            if pane >= M6H_PANES_MAX {
                return Err((M6H_E_INVALID_ARGUMENT, "a pane index is 0..3".to_owned()));
            }
            shell.panes[pane as usize] = None;
            shell.past.clear_pane(pane, &mut shell.host.backend);
            Ok(())
        })
    }
}

/// Polls the host: first adopts the newest head a twist key left pending, waiting for its build ([`m6h_key_down`]);
/// then delivers the view jobs that ended ([`m6h_run_view`]), notices a lost device, and installs ready preparations.
/// With a session open it also builds the word previews the layer queued and shows the fresh pending one in the view
/// (LP4-3); a preview waits while the head's adoption is pending. A head whose picture failed answers
/// [`M6H_E_UNAVAILABLE`] with "display awaiting recovery" and why, after the rest of the poll, until [`m6h_recover`] or
/// a newer head completes it; its commit stays.
///
/// # Safety
///
/// `handle` is a live handle that no other thread is using.
#[no_mangle]
pub unsafe extern "C" fn m6h_pump(handle: *mut ShellHost) -> i32 {
    // SAFETY: the contract.
    unsafe {
        with_host(handle, |shell| {
            let picture = shell.settle(deferred::Wait::Done);
            shell.poll()?;
            shell.sync_preview()?;
            shell.sync_past();
            shell.sync_pictures();
            shell.preview.told()?;
            picture
        })
    }
}

/// Polls the host as [`m6h_pump`] does, except that it adopts a pending head only when its build has ended and does
/// not wait for one, then submits a frame of the view to the surface and writes its sequence, device epoch, surface and
/// revisions to `*out`. After the submission it waits at most 12 ms for a pending head's build and adopts the build
/// that ended. A lost device answers [`M6H_E_UNAVAILABLE`], and so does a head whose picture failed, as [`m6h_pump`]
/// answers it: then no frame is submitted, since it would show an older state as the current one. The frame reports are
/// read and dropped here. The frame names the preview the view shows, if any.
///
/// With panes set (version 11, ADR-D02 B18b) the frame is a composite frame of the drawn panes, submitted only when
/// at least one live pane is drawn and every live pane shows the adopted revision, and while no view is left with a pane of a
/// preview alone that ended or is not there yet. Otherwise `*out` names the last frame, with the revision that it drew and
/// `held` 1, and the call answers [`M6H_OK`]. `panes` counts the drawn panes. So once a preview ended the caller sets that
/// view's panes anew, and the frames go on. A view whose pane was moved meanwhile, or that the last frame did not draw, is
/// left out of the frame instead.
///
/// # Safety
///
/// `handle` is a live handle that no other thread is using; `out` is null or writable.
#[no_mangle]
pub unsafe extern "C" fn m6h_frame(handle: *mut ShellHost, out: *mut M6hFrame) -> i32 {
    // SAFETY: the contract.
    unsafe {
        with_host(handle, |shell| {
            let entered = Instant::now();
            let picture = shell.settle(deferred::Wait::No);
            shell.poll()?;
            shell.sync_preview()?;
            shell.sync_past();
            shell.sync_pictures();
            shell.preview.told()?;
            picture?;
            // ADR-D02 B18b: with no pane set, today's one-view frame.
            let submitting = Instant::now();
            let submitted =
                if shell.panes.iter().all(Option::is_none) { shell.frame_one() } else { shell.frame_panes() };
            if submitted.is_err() {
                shell.unpresent();
            }
            let submitted = submitted?;
            let after = deferred::after_submission(entered, submitting, Instant::now(), POST_SUBMIT_WAIT);
            if !out.is_null() {
                out.write(submitted);
            }
            // A build that ended while the frame was submitted (the core's frame call waits for the display) is adopted
            // now, so its publication is prepared before the next frame; a failure is answered by the next call. A build
            // still running is waited for a short time, which the next frame's wait for the display would mostly spend
            // anyway: a frame call right after a twist key returns at once, before the build ends, and without this wait
            // the press would be adopted only after the next frame and shown one frame later. SF6 (27 November 2026): a
            // submission that waited for the display adopts nothing after it: the next call adopts the build before its
            // own submission, where the wait for the display takes up the adoption's time, and the same frame draws it.
            // An adoption after the submission cost the frame thread one refresh at each posted twist (G1: 22-26 ms).
            if let Some(wait) = after {
                // A picture that fails here awaits the recovery, which the next call answers.
                let _ = shell.settle(wait);
            }
            Ok(())
        })
    }
}

/// Writes up to `capacity` confirmed presentations, oldest first, each with its display time, and their number to
/// `*out_count`. Rows that do not fit wait for the next call, so a caller reads again while `*out_count` equals
/// `capacity`. A display time that names another frame than its presentation answers [`M6H_E_HOST`].
///
/// # Safety
///
/// `handle` is a live handle that no other thread is using; `rows` points to `capacity` writable rows (or is null
/// with `capacity` 0); `out_count` is writable.
#[no_mangle]
pub unsafe extern "C" fn m6h_read_presented(
    handle: *mut ShellHost,
    rows: *mut M6hPresented,
    capacity: u32,
    out_count: *mut u32,
) -> i32 {
    if out_count.is_null() || (rows.is_null() && capacity > 0) {
        return M6H_E_INVALID_ARGUMENT;
    }
    // SAFETY: the contract.
    unsafe {
        with_host(handle, |shell| {
            let frames = shell.host.read_presented();
            let times = shell.host.backend.take_display_times();
            if times.len() != frames.len() {
                return Err((M6H_E_HOST, "the presentations and their display times differ in number".to_owned()));
            }
            let rows_read: Result<Vec<_>, Failure> =
                frames.iter().zip(&times).map(|(frame, time)| M6hPresented::new(frame, time)).collect();
            let rows_read = rows_read?;
            for row in &rows_read {
                shell.results.confirmed(row);
            }
            shell.presented.extend(rows_read);
            for frame in &frames {
                shell.views.confirmed(frame.stamp.sequence);
                shell._recorded.confirmed(&frame.stamp);
                shell.confirm_past(&frame.stamp);
            }
            // LP4-3: every confirmed frame goes to the session's layer through the shell, in order (RM.26, ONE.41);
            // while a key batch holds the session, the reports wait for it (brief SF2).
            shell.check_presented();
            for frame in &frames {
                let report = shell.layer_frame(frame);
                shell.report(Some(report));
            }
            shell.deliver_reports();
            if frames.is_empty() && shell.shown.is_some() {
                shell.unpresent();
            }
            let n = shell.presented.len().min(capacity as usize);
            for (i, row) in shell.presented.drain(..n).enumerate() {
                rows.add(i).write(row);
            }
            *out_count = n as u32;
            Ok(())
        })
    }
}

/// Recovers a removed device (a new device epoch) and starts the view's preparation (and an open Local's) for the new
/// device. When the
/// installed publication is the newest one the library published, the host prepares it again under its own command
/// (RM.23). Otherwise the newest one was never installed, because it was published or adopted while the device was
/// lost, and the library publishes it again.
///
/// A head whose picture failed ([`m6h_pump`]) is adopted again, at the next engine revision; no command is sent. When
/// that fails too the call answers [`M6H_E_UNAVAILABLE`] as before. With no such head and no removed device the call
/// changes nothing and answers the core's refusal.
///
/// # Safety
///
/// `handle` is a live handle that no other thread is using.
#[no_mangle]
pub unsafe extern "C" fn m6h_recover(handle: *mut ShellHost) -> i32 {
    // SAFETY: the contract.
    unsafe { with_host(handle, ShellHost::recover) }
}

/// `len` bytes at `text` as UTF-8.
///
/// # Safety
///
/// `text` is null or points to `len` readable bytes that stay valid while the answer is used.
unsafe fn utf8<'a>(text: *const u8, len: usize, what: &str) -> Result<&'a str, Failure> {
    if text.is_null() {
        return Err((M6H_E_INVALID_ARGUMENT, format!("a null {what}")));
    }
    // SAFETY: the contract.
    let bytes = unsafe { std::slice::from_raw_parts(text, len) };
    std::str::from_utf8(bytes).map_err(|_| (M6H_E_INVALID_ARGUMENT, format!("the {what} is not UTF-8")))
}

/// Opens the turns' session (the [`turns`] module) of `puzzle` ([`M6H_PUZZLE_JUMBLE_OFF`] or
/// [`M6H_PUZZLE_JUMBLE_ON`]; another value answers [`M6H_E_INVALID_ARGUMENT`]) in the folder `folder` (UTF-8,
/// `folder_len` bytes), with the twist menu of the record file `menu` (UTF-8, `menu_len` bytes; an object whose `menu`
/// field is the record) pinned.
///
/// - Without a fixture (`fixture` null and `fixture_len` 0) the session is a new journal at the solved state; the
///   folder is created if missing and must hold nothing yet. With Jumble on the session commits `jumble.on` at once,
///   and the host adopts the solved poses at engine revision [`ENGINE_REVISION`] plus one.
/// - With one, `fixture` (UTF-8, `fixture_len` bytes) is the path of a session fixture's record ([`fixture`]) of the
///   same puzzle and the folder a fresh copy of its session folder. The session reopens there; its head must be the
///   fixture's. The host adopts it at the engine revision the fixture's record names and publishes the view for it.
///
/// `*out_revision`, when not null, gets the engine revision the session opened at (charter E3's first correct frame
/// draws it). The adopted state must still be the solved state at [`ENGINE_REVISION`], and a handle opens one session
/// in its life. A session whose adoption the host or the core refuses is closed again (its journal stays in the
/// folder), and the handle keeps the solved state.
///
/// # Safety
///
/// `handle` is a live handle that no other thread is using; `folder`, `menu` and a non-null `fixture` point to their
/// readable bytes; `out_revision` is null or writable.
#[no_mangle]
pub unsafe extern "C" fn m6h_open_session(
    handle: *mut ShellHost,
    puzzle: u32,
    folder: *const u8,
    folder_len: usize,
    menu: *const u8,
    menu_len: usize,
    fixture: *const u8,
    fixture_len: usize,
    out_revision: *mut u64,
) -> i32 {
    // SAFETY: the contract.
    unsafe {
        with_host(handle, |shell| {
            let puzzle = match puzzle {
                M6H_PUZZLE_JUMBLE_OFF => Puzzle::JumbleOff,
                M6H_PUZZLE_JUMBLE_ON => Puzzle::JumbleOn,
                other => return Err((M6H_E_INVALID_ARGUMENT, format!("{other} is not a puzzle of this interface"))),
            };
            let folder = Path::new(utf8(folder, folder_len, "session folder")?);
            let menu = Path::new(utf8(menu, menu_len, "twist menu path")?);
            let fixture = match (fixture.is_null(), fixture_len) {
                (true, 0) => None,
                _ => Some(Path::new(utf8(fixture, fixture_len, "session fixture path")?)),
            };
            if shell.turns.is_some()
                || shell.keys.busy()
                || !shell.check.is_empty()
                || shell.revision != ENGINE_REVISION
            {
                return Err((M6H_E_SESSION, "this handle has opened its session already".to_owned()));
            }
            shell.no_opening()?;
            // The preload's exact model, joined where the open would load it; without one (or on a second attempt
            // after a failed open) the open loads it.
            let (pending, assets) = (shell.exact.take(), shell.assets.clone());
            let exact = move || match pending {
                Some(load) => preload::exact_result(load.join()),
                None => preload::load_exact(&assets),
            };
            // A fixture's run leaves the overlay's keys out, never the check of the program's files or its twist menu.
            let gate = shell.gate()?;
            let opening = Opening {
                kernel: shell.kernel.clone(),
                exact: Box::new(exact),
                folder,
                menu_file: menu,
                // A fixture's run is measured on the built-in keys.
                overlay: shell.overlay.as_ref().filter(|_| fixture.is_none()),
                gate: &gate,
                disk: None,
            };
            let mut turns = match fixture {
                None => Turns::create(opening, puzzle),
                Some(path) => crate::fixture::read(path).and_then(|fixture| {
                    if fixture.puzzle != puzzle {
                        let names = (fixture.puzzle.name(), puzzle.name());
                        return Err(format!("the session fixture's puzzle is {}, not {}", names.0, names.1));
                    }
                    Turns::fixed(Turns::resume(opening)?, &fixture)
                }),
            }
            .map_err(|reason| (M6H_E_SESSION, reason))?;
            // The session of a direct solve stands from here on, so a failure says that; a fixture's was there before.
            let stands = |(code, why): Failure| match fixture {
                None => (code, format!("the session in `{}` was made, but it is not open: {why}", folder.display())),
                Some(_) => (code, why),
            };
            let (presses, _) = turns.presses();
            let at = puzzle.opened_at() + presses;
            Refusal::optional(lifecycle::opened(&mut shell.lifecycle, folder, puzzle))
                .map_err(|refusal| stands(refused(refusal)))?;
            if at > ENGINE_REVISION {
                let head = turns.head().map_err(|e| stands((M6H_E_SESSION, e)))?;
                if let Err(failure) = shell.adopt(&head, at) {
                    let _ = lifecycle::closing(&mut shell.lifecycle);
                    return Err(stands(failure));
                }
            }
            shell.begin_session(turns, at);
            if !out_revision.is_null() {
                out_revision.write(shell.revision);
            }
            Ok(())
        })
    }
}

/// Checks `program`'s bytes through `gate` and ensures `runtime` has a live child running it: the gate's refusal, or what
/// the start answers. This is the one function in the host that calls `Runtime::start`, covering both initial startup and
/// restarting a dead child.
fn checked_start(
    runtime: &mut Runtime,
    program: &Path,
    gate: &overlay::Gate,
) -> Result<Result<(), c600_runtime::Fault>, Refusal> {
    gate.verify_runtime(program)?;
    runtime.config_mut().program = program.to_path_buf();
    Ok(runtime.start())
}

/// [`checked_start`] for a view job, which a refused program ends as a fault.
pub(crate) fn ensure_runtime(
    runtime: &mut Runtime,
    program: &Path,
    gate: &overlay::Gate,
) -> Result<(), c600_runtime::Fault> {
    checked_start(runtime, program, gate).unwrap_or_else(|refusal| {
        Err(c600_runtime::Fault {
            kind: c600_runtime::FaultKind::Spawn,
            detail: refusal.to_string(),
            exit: None,
            stderr: String::new(),
        })
    })
}

/// Starts the language runtime's process (route RT1) from `program` after checking its bytes through `gate`, and waits
/// for its hello, as [`m6h_load_runtime`] does.
pub fn start_runtime(program: &Path, gate: &overlay::Gate) -> Result<Runtime, String> {
    let mut runtime = Runtime::new(RuntimeConfig::new(PathBuf::new()));
    let started = checked_start(&mut runtime, program, gate).map_err(|refusal| refusal.to_string())?;
    started.map_err(|fault| format!("the runtime did not start: {fault}"))?;
    Ok(runtime)
}

/// Starts the language runtime's process (route RT1, c600-runtime's child) from the program `program` (UTF-8,
/// `program_len` bytes; a binary that runs `c600_runtime::child::main`) and waits for its hello, which names the
/// protocol, the IR version and the execution contract. The handle keeps the process until [`m6h_destroy`], which
/// ends it; the view jobs run in it ([`m6h_run_view`]). A program that does not start, and a second load, answer
/// [`M6H_E_RUNTIME`].
///
/// # Safety
///
/// `handle` is a live handle that no other thread is using; `program` points to its readable bytes.
#[no_mangle]
pub unsafe extern "C" fn m6h_load_runtime(handle: *mut ShellHost, program: *const u8, program_len: usize) -> i32 {
    // SAFETY: the contract.
    unsafe {
        with_host(handle, |shell| {
            let program = utf8(program, program_len, "runtime program path")?;
            if shell.runtime.is_some() || shell.views.worker.is_some() {
                return Err((M6H_E_RUNTIME, "this handle has started its runtime already".to_owned()));
            }
            let gate = shell.gate().map_err(|(_, reason)| (M6H_E_RUNTIME, reason))?;
            let runtime = start_runtime(Path::new(program), &gate).map_err(|reason| (M6H_E_RUNTIME, reason))?;
            shell.runtime = Some((runtime, PathBuf::from(program), gate));
            Ok(())
        })
    }
}

/// Schedules a view job (C9 U8, a draft): runs the program text `source` (UTF-8, `source_len` bytes; one `.6cs`
/// module) from its exported function `entry` (UTF-8, `entry_len` bytes; no arguments) in the runtime that
/// [`m6h_load_runtime`] started, and writes the job's ticket, its display-host command id, to `*out_ticket`.
///
/// The call returns at once, after adopting a head a twist key left pending (it waits for that head's build) and
/// letting the reference publication still being prepared install (at most [`view::REFERENCE_WAIT`]). It schedules the
/// job on the view with `Host::schedule`, which supersedes a run still pending, and records the adopted engine
/// revision. The job runs on the handle's worker thread, under the limits
/// [`VIEW_LIMITS`] and the deadline [`VIEW_DEADLINE`], with no capability granted and no host row served. When it
/// ends, [`m6h_pump`] or [`m6h_frame`] on the caller's thread delivers, for a completed run, the reference
/// publication of the recorded revision with the plan dependency `program` set to the hex SHA-256 of `source`, under
/// the output allowance [`VIEW_ALLOWANCE`]. A run that the runtime refuses or that faults, a delivery the host
/// refuses, a run that a newer one supersedes, and a run whose revision a twist replaced before its publication was
/// installed end refused; [`m6h_view_result`] reads the record.
///
/// No loaded runtime answers [`M6H_E_RUNTIME`]; a null or non-UTF-8 text [`M6H_E_INVALID_ARGUMENT`].
///
/// # Safety
///
/// `handle` is a live handle that no other thread is using; `source` and `entry` point to their readable bytes;
/// `out_ticket` is writable.
#[no_mangle]
pub unsafe extern "C" fn m6h_run_view(
    handle: *mut ShellHost,
    source: *const u8,
    source_len: usize,
    entry: *const u8,
    entry_len: usize,
    out_ticket: *mut u64,
) -> i32 {
    if out_ticket.is_null() {
        return M6H_E_INVALID_ARGUMENT;
    }
    // SAFETY: the contract.
    unsafe {
        with_host(handle, |shell| {
            let source = utf8(source, source_len, "program text")?;
            let entry = utf8(entry, entry_len, "entry name")?;
            shell.settle(deferred::Wait::Done)?;
            let work = evidence::Solve::job(None);
            let ticket = match shell.run_view(source, entry) {
                Ok(ticket) => ticket,
                Err(failure) => {
                    work.end(Fate::Refused);
                    return Err(failure);
                }
            };
            shell.viewed.extend(work.is_told().then_some((ticket, work)));
            shell.results.view_openings.retain(|id, _| shell.views.records.contains_key(id));
            shell.results.view_openings.insert(ticket, shell.opening.clone());
            out_ticket.write(ticket);
            Ok(())
        })
    }
}

/// Writes the record of the view job or draft `ticket` to `*out` ([`M6hViewResult`]). A refused run's code and
/// reason are the `{"code", "reason"}` JSON object that [`m6h_last_error`] answers after this call. The frames in the
/// record come from the confirmed presentations that [`m6h_read_presented`] read. A handle keeps the newest 1024
/// records; an unknown or dropped ticket answers [`M6H_E_INVALID_ARGUMENT`].
///
/// # Safety
///
/// `handle` is a live handle that no other thread is using; `out` is writable.
#[no_mangle]
pub unsafe extern "C" fn m6h_view_result(handle: *mut ShellHost, ticket: u64, out: *mut M6hViewResult) -> i32 {
    if out.is_null() {
        return M6H_E_INVALID_ARGUMENT;
    }
    // SAFETY: the contract.
    unsafe {
        with_host(handle, |shell| {
            shell.poll_pose_trees();
            let record = shell
                .views
                .records
                .get(&ticket)
                .or_else(|| shell.trees.record(ticket))
                .ok_or_else(|| (M6H_E_INVALID_ARGUMENT, format!("no view job or draft has ticket {ticket}")))?;
            let row = record.row();
            if row.status == M6H_VIEW_STATUS_REFUSED {
                shell.error = record.refusal.clone();
            }
            out.write(row);
            Ok(())
        })
    }
}

/// Names the editor's program text by its SHA-256 `digest` (32 bytes) without running it (C9 U8, a draft), and writes
/// the draft's ticket to `*out_ticket`. The plan dependency `program` takes the digest, so the view's output reads
/// stale while it came from another text; the draft's record (kind [`M6H_VIEW_KIND_DRAFT`], status
/// [`M6H_VIEW_STATUS_PUBLISHED`] at once) gets the first confirmed frame after the call that drew stale output and
/// the first later one that did not. A draft cancels no run: while a delivered run is being prepared, the dependency
/// keeps that run's digest, and the draft's digest takes its place once the run has ended.
///
/// # Safety
///
/// `handle` is a live handle that no other thread is using; `digest` points to 32 readable bytes; `out_ticket` is
/// writable.
#[no_mangle]
pub unsafe extern "C" fn m6h_view_draft(handle: *mut ShellHost, digest: *const u8, out_ticket: *mut u64) -> i32 {
    if digest.is_null() || out_ticket.is_null() {
        return M6H_E_INVALID_ARGUMENT;
    }
    // SAFETY: the contract.
    unsafe {
        with_host(handle, |shell| {
            let digest = digest.cast::<[u8; 32]>().read_unaligned();
            shell.settle(deferred::Wait::Done)?;
            let ticket = shell.view_draft(digest);
            out_ticket.write(ticket);
            Ok(())
        })
    }
}

/// Routes one key-down through the session's input router: `chord` (UTF-8, `chord_len` bytes) is c600-input's chord
/// form, a W3C `code` with its modifiers (`Shift+KeyJ`), and `repeat` is nonzero for the platform's auto-repeat.
///
/// A twist key commits on this thread through the session's command layer, and its commit is durable when the call
/// returns, as before. The new head gets the next engine revision, and the view's work for it (the engine bundle and
/// the publication, built and checked) runs on the host's adoption worker. The first [`m6h_frame`] after that build
/// ends adopts the bundle into the core and publishes the view for it; [`m6h_pump`], [`m6h_run_view`] and
/// [`m6h_view_draft`] wait for the build. A key that changes the head again before then replaces the pending head: only
/// the newest is built and adopted. `*out` says which press it was and the engine revision of the session's head after
/// it, for a committed press the revision that shows it. A chord the router does not know answers
/// [`M6H_E_INVALID_ARGUMENT`], and no open session [`M6H_E_SESSION`]. A picture that fails is answered by the calls that
/// draw ([`m6h_pump`]), never here: the commit stays, and the key is not sent again. [`m6h_receipts`](results::m6h_receipts)
/// gives the command's receipt.
///
/// An undo key that would leave the open solve for the one before it does nothing by itself. It answers [`M6H_E_SESSION`]
/// with a sentence that is for the solver, a question or why it cannot: [`m6h_lifecycle`](lifecycle::m6h_lifecycle) says
/// what the window sends then.
///
/// # Safety
///
/// `handle` is a live handle that no other thread is using; `chord` points to its readable bytes; `out` is null or
/// writable.
#[no_mangle]
pub unsafe extern "C" fn m6h_key_down(
    handle: *mut ShellHost,
    chord: *const u8,
    chord_len: usize,
    repeat: u32,
    out: *mut M6hKey,
) -> i32 {
    // SAFETY: the contract.
    unsafe {
        with_host(handle, |shell| {
            let chord = utf8(chord, chord_len, "chord")?;
            let pressed = shell.press_now();
            shell.drain_keys()?;
            let ready = lifecycle::before_key(shell, chord, repeat != 0, in_text(&pressed))?;
            let turns = shell.turns.as_mut().ok_or_else(|| (M6H_E_SESSION, "no session is open".into()))?;
            let press = turns.key_down_as(chord, repeat != 0, None, pressed);
            shell.reconcile();
            let press = if lifecycle::after_key(shell, ready)? { press.map(|_| Press::Other) } else { press };
            let press = press_code(press.map_err(|e| (M6H_E_INVALID_ARGUMENT, e))?);
            // The key is answered whatever becomes of the preview: a preview that cannot be shown is the next poll's
            // failure, not the key's.
            let _ = shell.sync_preview();
            if !out.is_null() {
                let route = route::code(shell.route());
                out.write(M6hKey { press, route, engine_revision: shell.assigned });
            }
            Ok(())
        })
    }
}

/// Routes a key-up of `chord` (as for [`m6h_key_down`]; its modifiers are ignored).
///
/// # Safety
///
/// `handle` is a live handle that no other thread is using; `chord` points to its readable bytes.
#[no_mangle]
pub unsafe extern "C" fn m6h_key_up(handle: *mut ShellHost, chord: *const u8, chord_len: usize) -> i32 {
    // SAFETY: the contract.
    unsafe {
        with_host(handle, |shell| {
            let chord = utf8(chord, chord_len, "chord")?;
            // Brief SF2: behind posted keys, a key-up waits its turn.
            if shell.keys.busy() {
                shell.keys.post(keys::Input::Up(chord.to_owned()));
                return Ok(());
            }
            shell.turns()?.key_up(chord).map_err(|e| (M6H_E_INVALID_ARGUMENT, e))
        })
    }
}

/// Tells the session's input router that the window lost the keyboard focus, which releases its held keys.
///
/// # Safety
///
/// `handle` is a live handle that no other thread is using.
#[no_mangle]
pub unsafe extern "C" fn m6h_focus_lost(handle: *mut ShellHost) -> i32 {
    // SAFETY: the contract.
    unsafe {
        with_host(handle, |shell| {
            // Brief SF2: behind posted keys, the focus loss waits its turn.
            if shell.keys.busy() {
                shell.keys.post(keys::Input::FocusLost);
                return Ok(());
            }
            shell.turns()?.focus_lost().map_err(|e| (M6H_E_SESSION, e))
        })
    }
}

/// Tells the session's input router what has the keyboard focus inside the window (LP4-3): [`M6H_FOCUS_TEXT`] while a
/// text field has it, so that the field keeps the keys it takes (its typing, its editing and office chords and a key
/// bound to a commit row, DT-M1 C4) and the global map gets the rest; [`M6H_FOCUS_EDITOR`] while the code editor has
/// it, which has keys of its own besides (ADR-D03.32: Ctrl+Enter previews, Ctrl+Shift+Enter commits);
/// [`M6H_FOCUS_PANEL`] while a panel has it, whose list keeps the keys of the list class; [`M6H_FOCUS_VIEW`] or
/// [`M6H_FOCUS_PUZZLE`] otherwise. The place goes with every key pressed after the call. Held keys are released.
/// Another value answers [`M6H_E_INVALID_ARGUMENT`], and no open session [`M6H_E_SESSION`]. The place stays when a
/// session ends or another opens, and with no session open it is kept for the next one all the same.
///
/// # Safety
///
/// `handle` is a live handle that no other thread is using.
#[no_mangle]
pub unsafe extern "C" fn m6h_set_focus(handle: *mut ShellHost, focus: u32) -> i32 {
    // SAFETY: the contract.
    unsafe {
        with_host(handle, |shell| {
            shell.pressed.place = place_of(focus)?;
            let text = in_text(&shell.pressed);
            if shell.keys.busy() {
                shell.keys.post(keys::Input::Focus(text));
                return Ok(());
            }
            shell.turns()?.set_focus(text);
            Ok(())
        })
    }
}

/// Registers the entry `entry` of the user module `module` as a language overlay row of the session's layer (LP4-3;
/// KN5.3, EV4.1): row `tool.<module>.<entry>`, a `query` row with no argument and no grant, labelled `label`. With a
/// non-empty `chord` (the key map's form, `Ctrl+Shift+KeyR`) the router binds the row's key in the global map and the
/// palette shows it; an empty or null `chord` binds none. Every text is UTF-8 with its length. The caller registers an
/// entry once its module has a checked and active version; the program job of each invocation binds the version active
/// when the host takes it. A key that the customisations gave to another program of the solver's gives way to `chord`.
/// A refused registration (a second one of the row, a key bound already or one the map
/// refuses) changes nothing and answers [`M6H_E_HOST`]; no open session answers [`M6H_E_SESSION`]. [`m6h_answer`]
/// gives `{"row"}`.
///
/// # Safety
///
/// `handle` is a live handle that no other thread is using; `module`, `entry` and `label` point to their readable
/// bytes; `chord` is null with length 0 or points to its readable bytes.
#[no_mangle]
pub unsafe extern "C" fn m6h_register_row(
    handle: *mut ShellHost,
    module: *const u8,
    module_len: usize,
    entry: *const u8,
    entry_len: usize,
    label: *const u8,
    label_len: usize,
    chord: *const u8,
    chord_len: usize,
) -> i32 {
    // SAFETY: the contract.
    unsafe {
        with_host(handle, |shell| {
            let module = utf8(module, module_len, "module name")?;
            let entry = utf8(entry, entry_len, "entry name")?;
            let label = utf8(label, label_len, "label")?;
            let chord = match (chord.is_null(), chord_len) {
                (true, 0) => None,
                _ => Some(utf8(chord, chord_len, "chord")?).filter(|chord| !chord.is_empty()),
            };
            overlay::make_way(shell, chord.unwrap_or_default())?;
            let row = shell.turns()?.register_row(module, entry, label, chord).map_err(|e| (M6H_E_HOST, e))?;
            overlay::came(shell);
            shell.answer = json::object([("row", Value::String(row))]).canonical();
            Ok(())
        })
    }
}

/// Reads the session's palette (LP4-3; EV4.2, KN5.6): [`m6h_answer`] gives `{"revision", "generation", "entries"}`,
/// each entry `{"row", "label", "kind", "language_defined", "keys", "unavailable"}` in the table's order, an
/// unavailable one in its place with its typed reason. The read starts no program and changes nothing.
///
/// # Safety
///
/// `handle` is a live handle that no other thread is using.
#[no_mangle]
pub unsafe extern "C" fn m6h_palette(handle: *mut ShellHost) -> i32 {
    // SAFETY: the contract.
    unsafe {
        with_host(handle, |shell| {
            let palette = shell.turns()?.palette().map_err(|e| (M6H_E_SESSION, e))?;
            shell.answer = palette.canonical();
            Ok(())
        })
    }
}

/// Invokes the row `row` (UTF-8, `row_len` bytes) from the palette with the absolute arguments `args` (a JSON object,
/// UTF-8, `args_len` bytes; empty for none) through the shell, the key route's own path (LP4-3; EV4.2). The host then
/// builds what the layer queued and shows a fresh pending preview. `*out_job` gets the program job of a `running`
/// receipt, which [`m6h_take_job`] takes, or 0. [`m6h_answer`] gives the receipt (KN5.21's JSON), and for a row of the
/// documents the `document` that it was about ([`services`]). A row the shell
/// cannot send answers [`M6H_E_HOST`]; a refusal by the layer is a receipt. A state that the row changed, whichever row
/// it is, gets the next engine revision as a key's does; [`m6h_receipts`](results::m6h_receipts) gives what it did.
///
/// # Safety
///
/// `handle` is a live handle that no other thread is using; `row` and `args` point to their readable bytes (`args`
/// may be null with `args_len` 0); `out_job` is writable.
#[no_mangle]
pub unsafe extern "C" fn m6h_invoke(
    handle: *mut ShellHost,
    row: *const u8,
    row_len: usize,
    args: *const u8,
    args_len: usize,
    out_job: *mut u64,
) -> i32 {
    // SAFETY: the contract above. Legacy callers supply no expectation.
    unsafe { services::invoke(handle, None, row, row_len, args, args_len, out_job) }
}

/// Takes the next program job of the session's layer (LP4-3): a language row's, which the host holds from here until
/// [`m6h_finish_job`] reports it, and while it holds it the run is inside the command that invoked the job (ONE.34).
/// `*out_job` gets its ID, or 0 when there is none. [`m6h_answer`] gives the run it names, for the one that runs it:
/// `{"job", "row", "module", "entry", "identity", "mode", "run", "base", "inputs", "limits"}` (the admitting revision's
/// model ID and mode; `c600_tools::modules::ModuleRun::of_job`:
/// the run `job-<id>` at the job's revision under its budget, the amounts as decimal text, the argument blocks in hex).
///
/// # Safety
///
/// `handle` is a live handle that no other thread is using; `out_job` is writable.
#[no_mangle]
pub unsafe extern "C" fn m6h_take_job(handle: *mut ShellHost, out_job: *mut u64) -> i32 {
    if out_job.is_null() {
        return M6H_E_INVALID_ARGUMENT;
    }
    // SAFETY: the contract.
    unsafe {
        with_host(handle, |shell| {
            out_job.write(0);
            let job = shell.turns()?.take_job();
            shell.answer = match &job {
                Some(job) => {
                    out_job.write(job.job);
                    services::stamped(job_json(job), &shell.opening).canonical()
                }
                None => "null".to_owned(),
            };
            Ok(())
        })
    }
}

/// Reports the program job `job` that [`m6h_take_job`] took (LP4-3): with an empty `code` its entry's returned value,
/// `value` (UTF-8, `value_len` bytes; the run's canonical output), as a JSON string; otherwise the error that ended
/// its run, `code` (a code such as `EV1:input.module_not_checked`) with `detail` (UTF-8). [`m6h_answer`] gives the
/// receipt of the solver's command that invoked the job, or `null` when the layer no longer held the job (a commit or
/// a newer job ended it). A malformed code answers [`M6H_E_INVALID_ARGUMENT`].
///
/// # Safety
///
/// `handle` is a live handle that no other thread is using; `value`, `code` and `detail` are null with length 0 or
/// point to their readable bytes.
#[no_mangle]
pub unsafe extern "C" fn m6h_finish_job(
    handle: *mut ShellHost,
    job: u64,
    value: *const u8,
    value_len: usize,
    code: *const u8,
    code_len: usize,
    detail: *const u8,
    detail_len: usize,
) -> i32 {
    // SAFETY: the contract.
    unsafe {
        with_host(handle, |shell| {
            let text = |text: *const u8, len: usize, what: &str| match (text.is_null(), len) {
                (true, 0) => Ok(""),
                _ => utf8(text, len, what),
            };
            let code = text(code, code_len, "code")?;
            let result = if code.is_empty() {
                Ok(Value::String(text(value, value_len, "value")?.to_owned()))
            } else {
                Err(LayerError::new(intern(code)?, text(detail, detail_len, "detail")?))
            };
            let receipt = shell.turns()?.finish_job(job, result);
            shell.reconcile();
            shell.answer = receipt.map_or_else(
                || "null".to_owned(),
                |receipt| services::stamped(receipt.to_json(), &shell.opening).canonical(),
            );
            // As for a key: a preview that cannot be shown is the next poll's failure.
            let _ = shell.sync_preview();
            Ok(())
        })
    }
}

/// Sets the editor's draft (LP4-3): the word of `count` letters at `letters` as a word reference
/// (`{"recipe": [{"kind": "word", "moves": [...]}]}`), which `operation.preview`'s key in the editor (Ctrl+Enter) previews; `count`
/// 0 clears it. The draft is the solver's to preview: setting it previews nothing.
///
/// # Safety
///
/// `handle` is a live handle that no other thread is using; `letters` points to `count` readable letters (or is null
/// with `count` 0).
#[no_mangle]
pub unsafe extern "C" fn m6h_set_draft_word(handle: *mut ShellHost, letters: *const i32, count: usize) -> i32 {
    if letters.is_null() && count > 0 {
        return M6H_E_INVALID_ARGUMENT;
    }
    // SAFETY: the contract.
    unsafe {
        with_host(handle, |shell| {
            let draft = (count > 0).then(|| {
                // SAFETY: `count` readable letters (the contract); no alignment is assumed.
                let word: Vec<Value> =
                    (0..count).map(|i| Value::Int(i64::from(letters.add(i).read_unaligned()))).collect();
                let step = json::object([("kind", Value::String("word".to_owned())), ("moves", Value::Array(word))]);
                word_draft(&Value::Array(vec![step]))
            });
            shell.turns()?.set_draft(draft);
            Ok(())
        })
    }
}

/// The head's state digests (ADR-D02 B5; [`turns::Turns::state_digests`]): [`m6h_answer`] gives
/// `{"digest", "pose_ids_sha256", "pose_lattice_sha256", "off_lattice"}`, the last three `null` with Jumble off. The shell reads them
/// at each newly shown revision and binds the D02 sample whose digests equal them. The read changes nothing.
///
/// # Safety
///
/// `handle` is a live handle that no other thread is using.
#[no_mangle]
pub unsafe extern "C" fn m6h_state_digest(handle: *mut ShellHost) -> i32 {
    // SAFETY: the contract.
    unsafe {
        with_host(handle, |shell| {
            let digests = shell.turns_read()?.state_digests().map_err(|e| (M6H_E_SESSION, e))?;
            shell.answer = digests.canonical();
            Ok(())
        })
    }
}

/// The JSON answer of the last call of the write-check-run flow ([`m6h_register_row`], [`m6h_palette`],
/// [`m6h_invoke`], [`m6h_take_job`], [`m6h_finish_job`]), [`m6h_state_digest`], a grip call or a call of [`results`],
/// NUL-terminated and sized as [`m6h_last_error`] sizes its text.
///
/// # Safety
///
/// `handle` is a live handle that no other thread is using; `buffer` points to `capacity` writable bytes (or is
/// null); `out_size` is writable.
#[no_mangle]
pub unsafe extern "C" fn m6h_answer(handle: *mut ShellHost, buffer: *mut u8, capacity: u32, out_size: *mut u32) -> i32 {
    if out_size.is_null() {
        return M6H_E_INVALID_ARGUMENT;
    }
    // SAFETY: the contract.
    match unsafe { handle.as_mut() } {
        Some(shell) => {
            // SAFETY: the contract.
            let code = unsafe { copy_text(&shell.answer, buffer, capacity, out_size) };
            if code == M6H_OK {
                shell.lifecycle.delivered(&shell.answer);
            }
            code
        }
        None => M6H_E_INVALID_ARGUMENT,
    }
}

/// Closes the session and runs its correctness control once ([`turns::Turns::close`]): in the strict form while only
/// twists changed the session or for a session fixture, else against the journal. A command whose job is still live gets
/// a cancelled receipt. `shown_revision` is the engine
/// revision of the newest frame the shell saw presented (0 for none). `*out_pass` gets 1 when the control passed and
/// 0 otherwise; [`m6h_check`] gives its record. Later key calls answer [`M6H_E_SESSION`]. So does this call when unsaved
/// documents would go with the session, which then stays open (K2 P3). A solve that is being opened beside it is stopped
/// once the session goes, and waited for to its next transaction ([`lifecycle::m6h_lifecycle_start`]): a close that fails
/// leaves it.
///
/// # Safety
///
/// `handle` is a live handle that no other thread is using; `out_pass` is writable.
#[no_mangle]
pub unsafe extern "C" fn m6h_close_session(handle: *mut ShellHost, shown_revision: u64, out_pass: *mut u32) -> i32 {
    if out_pass.is_null() {
        return M6H_E_INVALID_ARGUMENT;
    }
    // SAFETY: the contract.
    unsafe {
        with_host(handle, |shell| {
            // Always zero `*out_pass` and clear any prior check record so an error never leaves stale state.
            out_pass.write(0);
            shell.check.clear();
            // A head whose adoption is still pending is not waited for: the control reads only revisions that frames
            // showed, and those were adopted.
            // Brief SF2: every posted key is routed and answered before the session closes, a long one too.
            shell.end_keys(Wait::End)?;
            if shell.opens() {
                lifecycle::nothing_unsaved(shell)?;
            }
            if shell.lifecycle.durable() {
                let record = lifecycle::close(shell)?;
                let pass = matches!(record.get("pass"), Some(Value::Bool(true)));
                shell.check = record.canonical();
                out_pass.write(u32::from(pass));
                return Ok(());
            }
            lifecycle::nothing_unsaved(shell)?;
            shell.finish_opening();
            Refusal::optional(lifecycle::closing(&mut shell.lifecycle)).map_err(refused)?;
            shell.trees.close();
            shell.end_gauges();
            shell.past.on_session_end(&mut shell.host.backend);
            shell.solve_pictures.on_session_end(Some(&mut shell.host.backend));
            shell.close_own();
            let mut turns = shell.turns.take().ok_or_else(|| (M6H_E_SESSION, "no session is open".to_owned()))?;
            let steps = turns.end();
            let shown = (shown_revision != 0).then(|| turns::Shown {
                revision: shown_revision,
                digest: Some(shown_revision)
                    .filter(|&revision| revision >= shell.start)
                    .and_then(|revision| shell.digests.get(&revision).cloned())
                    .unwrap_or_default(),
                uncounted: shell.offset + shell.again.iter().filter(|&&again| again <= shown_revision).count() as u64,
                newest: shown_revision == shell.assigned,
            });
            let record = turns.close(shown);
            shell.apply(steps);
            shell.opening = services::fresh_opening();
            shell.observe(false);
            shell.poll_jumble();
            let pass = matches!(record.get("pass"), Some(Value::Bool(true)));
            shell.check = record.canonical();
            out_pass.write(u32::from(pass));
            Ok(())
        })
    }
}

/// Writes `text` with a NUL to `buffer` and its size with the NUL to `*out_size`; a smaller buffer answers
/// [`M6H_E_INVALID_ARGUMENT`] and writes nothing, as the core's JSON calls do.
///
/// # Safety
///
/// `buffer` points to `capacity` writable bytes (or is null); `out_size` is writable.
unsafe fn copy_text(text: &str, buffer: *mut u8, capacity: u32, out_size: *mut u32) -> i32 {
    let needed = text.len() + 1;
    // SAFETY: the contract.
    unsafe {
        *out_size = needed as u32;
        if buffer.is_null() || (capacity as usize) < needed {
            return M6H_E_INVALID_ARGUMENT;
        }
        ptr::copy_nonoverlapping(text.as_ptr(), buffer, text.len());
        *buffer.add(text.len()) = 0;
    }
    M6H_OK
}

/// The correctness control's record that [`m6h_close_session`] made, as NUL-terminated canonical JSON (the run
/// row's `correctness_detail`), sized as [`m6h_last_error`] sizes its text. Before the close the record is empty.
///
/// # Safety
///
/// `handle` is a live handle that no other thread is using; `buffer` points to `capacity` writable bytes (or is
/// null); `out_size` is writable.
#[no_mangle]
pub unsafe extern "C" fn m6h_check(handle: *mut ShellHost, buffer: *mut u8, capacity: u32, out_size: *mut u32) -> i32 {
    if out_size.is_null() {
        return M6H_E_INVALID_ARGUMENT;
    }
    // SAFETY: the contract.
    match unsafe { handle.as_ref() } {
        // SAFETY: the contract.
        Some(shell) => unsafe { copy_text(&shell.check, buffer, capacity, out_size) },
        None => M6H_E_INVALID_ARGUMENT,
    }
}

/// The reason for the handle's last failed call, or with a null handle for this thread's last failed
/// [`m6h_create`], as NUL-terminated UTF-8. `*out_size` gets the size with the NUL; a smaller buffer answers
/// [`M6H_E_INVALID_ARGUMENT`] and writes nothing, as the core's JSON calls do.
///
/// # Safety
///
/// `handle` is null or a live handle that no other thread is using; `buffer` points to `capacity` writable bytes (or
/// is null); `out_size` is writable.
#[no_mangle]
pub unsafe extern "C" fn m6h_last_error(
    handle: *mut ShellHost,
    buffer: *mut u8,
    capacity: u32,
    out_size: *mut u32,
) -> i32 {
    if out_size.is_null() {
        return M6H_E_INVALID_ARGUMENT;
    }
    // SAFETY: the contract.
    let text = match unsafe { handle.as_ref() } {
        Some(shell) => shell.error.clone(),
        None => CREATE_ERROR.with(|e| e.borrow().clone()),
    };
    // SAFETY: the contract.
    unsafe { copy_text(&text, buffer, capacity, out_size) }
}

/// Frees the handle. The core's context stays the shell's to detach. The runtime's process ends, a view job in flight
/// with it, and the call waits for the worker thread. Every run of a program is stopped too, and its threads and its
/// process are waited for, so that the library may be unloaded.
///
/// # Safety
///
/// `handle` is null or a live handle that no other thread is using; it is not used again.
#[no_mangle]
pub unsafe extern "C" fn m6h_destroy(handle: *mut ShellHost) {
    if !handle.is_null() {
        // SAFETY: the contract; a panic in a destructor is not carried across the C boundary.
        let _ = catch_unwind(AssertUnwindSafe(|| {
            let mut shell = unsafe { Box::from_raw(handle) };
            lifecycle::dropped(&mut shell);
            let bench = shell.bench.clone();
            drop(shell);
            bench.close();
        }));
    }
}

/// ADR-D02 B21 (ADR-D02.18): sets the core's flags of pane `pane` (0 to 3), which must be set: 0, or
/// `SA2_PANE_ANTIPODE` (1) for the raw view's antipode chart, the view's stereographic chart after -I. A later
/// [`m6h_set_pane`] of that pane resets them to 0. An unset pane, another index or another flag answers
/// [`M6H_E_INVALID_ARGUMENT`] and changes nothing.
///
/// # Safety
///
/// `handle` is a live handle that no other thread is using.
#[no_mangle]
pub unsafe extern "C" fn m6h_set_pane_flags(handle: *mut ShellHost, pane: u32, flags: u32) -> i32 {
    // SAFETY: the contract.
    unsafe {
        with_host(handle, |shell| {
            let invalid = |why: &str| Err((M6H_E_INVALID_ARGUMENT, why.to_owned()));
            use c600_render::abi::{PANE_ANTIPODE, PANE_PREVIEW, PANE_PREVIEW_BEFORE};
            if flags & !(PANE_ANTIPODE | PANE_PREVIEW | PANE_PREVIEW_BEFORE) != 0
                || (flags & PANE_PREVIEW_BEFORE != 0 && flags & PANE_PREVIEW == 0)
            {
                return invalid("invalid pane flags");
            }
            if flags & PANE_PREVIEW != 0 && !shell.preview.current(shell.revision, shell.assigned) {
                return invalid("a preview pane needs a current preview pose set");
            }
            let is_record = shell.past.panes.get(pane as usize).is_some_and(Option::is_some);
            match shell.panes.get_mut(pane as usize).and_then(Option::as_mut) {
                Some(set) if (set.reference != 0 || is_record) && flags & PANE_PREVIEW != 0 => {
                    invalid("a reference takes no preview")
                }
                // RPI.74: a picture through a stage of the solver never counts as the shown preview.
                Some(set) if set.view == OWN && flags & PANE_PREVIEW != 0 => invalid("your own view takes no preview"),
                Some(set) => {
                    set.flags = flags;
                    Ok(())
                }
                None => invalid("pane flags name a set pane 0..3"),
            }
        })
    }
}

/// Sets the home-cell sticker colours for the next product frame. A null pointer or zero count restores the hues.
///
/// # Safety
///
/// `handle` is a live handle that no other thread is using. When non-null and `count` is `STICKER_CLASSES`, `rgb`
/// points to `count` readable RGB triples.
#[no_mangle]
pub unsafe extern "C" fn m6h_set_sticker_colours(handle: *mut ShellHost, rgb: *const f32, count: u32) -> i32 {
    // SAFETY: the handle and the table, once its count is checked, satisfy the contract.
    unsafe {
        with_host(handle, |shell| {
            let table = if rgb.is_null() || count == 0 {
                None
            } else {
                if count as usize != STICKER_CLASSES {
                    return Err((M6H_E_INVALID_ARGUMENT, "a sticker colour table needs 600 RGB triples".to_owned()));
                }
                let table = &*rgb.cast::<StickerColours>();
                if !table.iter().flatten().all(|value| (0.0..=1.0).contains(value)) {
                    return Err((M6H_E_INVALID_ARGUMENT, "sticker RGB must be finite and within 0..1".to_owned()));
                }
                Some(table)
            };
            shell.host.backend.set_sticker_colours(table).map_err(host_error)
        })
    }
}

/// Sets the scene's background and carried values for the next product frame. A null pointer restores the defaults.
///
/// # Safety
///
/// `handle` is a live handle that no other thread is using. `look` is null or points to a readable struct size and,
/// if the size matches, a readable `Sa2SceneLook`.
#[no_mangle]
pub unsafe extern "C" fn m6h_set_scene_look(handle: *mut ShellHost, look: *const Sa2SceneLook) -> i32 {
    // SAFETY: the handle and the row, once its size is checked, satisfy the contract.
    unsafe {
        with_host(handle, |shell| {
            if !look.is_null() && look.cast::<u32>().read() as usize != std::mem::size_of::<Sa2SceneLook>() {
                return Err((M6H_E_INVALID_ARGUMENT, "invalid scene look size".to_owned()));
            }
            let look = look.as_ref();
            if look.is_some_and(|row| row.reserved != 0 || !row.in_range()) {
                return Err((M6H_E_INVALID_ARGUMENT, "invalid scene look reserved field or value".to_owned()));
            }
            shell.host.backend.set_scene_look(look).map_err(host_error)
        })
    }
}

/// ADR-D01.65: replace the display-only status table; a null pointer clears it.
///
/// # Safety
///
/// The handle is live on this thread. A non-null table points to a readable size and, if that size matches,
/// to a readable `Sa2StatusStyle`.
#[no_mangle]
pub unsafe extern "C" fn m6h_set_status_style(handle: *mut ShellHost, style: *const Sa2StatusStyle) -> i32 {
    unsafe {
        with_host(handle, |shell| {
            if !style.is_null() && style.cast::<u32>().read() as usize != std::mem::size_of::<Sa2StatusStyle>() {
                return Err((M6H_E_INVALID_ARGUMENT, "invalid status style size".to_owned()));
            }
            let style = style.as_ref();
            if style.is_some_and(|row| !row.in_range()) {
                return Err((M6H_E_INVALID_ARGUMENT, "invalid status style value".to_owned()));
            }
            shell.host.backend.set_status_style(style).map_err(host_error)
        })
    }
}

/// K2: bind `sa2_role_style_set` without changing `CoreFunctions`.
/// # Safety
/// `handle` is live on this thread; `role_style_set` is null or this core's `sa2_role_style_set`.
#[no_mangle]
pub unsafe extern "C" fn m6h_bind_role_style(
    handle: *mut ShellHost, role_style_set: Option<c600_render_ffi::RoleStyleSet>,
) -> i32 {
    unsafe { with_host(handle, |s| { s.host.backend.core.bind_role_style(role_style_set); Ok(()) }) }
}

/// K2: replace the display-only role table; null clears it.
/// # Safety
/// `handle` is live on this thread; non-null `style` points to a readable `Sa2RoleStyle` when `struct_size` matches.
#[no_mangle]
pub unsafe extern "C" fn m6h_set_role_style(handle: *mut ShellHost, style: *const Sa2RoleStyle) -> i32 {
    unsafe {
        with_host(handle, |shell| {
            if !style.is_null() && style.cast::<u32>().read() as usize != std::mem::size_of::<Sa2RoleStyle>() {
                return Err((M6H_E_INVALID_ARGUMENT, "invalid role style size".to_owned()));
            }
            let style = style.as_ref();
            if style.is_some_and(|row| !row.in_range()) {
                return Err((M6H_E_INVALID_ARGUMENT, "invalid role style value".to_owned()));
            }
            shell.host.backend.set_role_style(style).map_err(host_error)
        })
    }
}

/// ADR-D01.65: the requested pane's rasterized status-bearing pieces from the last submitted frame.
///
/// # Safety
///
/// The handle is live on this thread. `words` points to `count` writable, aligned u32s.
#[no_mangle]
pub unsafe extern "C" fn m6h_status_drawn(handle: *mut ShellHost, pane: u32, words: *mut u32, count: u32) -> i32 {
    unsafe {
        with_host(handle, |shell| {
            if words.is_null() || count as usize != STATUS_WORDS || pane >= PANES_MAX {
                return Err((M6H_E_INVALID_ARGUMENT, "invalid status coverage output".to_owned()));
            }
            shell
                .host
                .backend
                .status_drawn(pane, std::slice::from_raw_parts_mut(words, STATUS_WORDS))
                .map_err(host_error)
        })
    }
}

/// ADR-D01.65: read the piece mask of the given protection targets on the session's head: the adopted revision, or
/// (LF1) the revision a committed press handed out before its adoption; any other revision answers
/// [`M6H_E_UNAVAILABLE`]. Kind 1 names pieces'
/// orbits (the exact model's `orbit_id`), kind 2 names occupied lattice slots, and kind 4 names cells (the verified
/// home slot-to-piece map for their 433 slots). Identity, kind 3, already has its piece ID from the pick.
///
/// # Safety
///
/// The handle is live on this thread. `targets` points to `count` readable u32s and `out` to `PIECES` writable bytes.
#[no_mangle]
pub unsafe extern "C" fn m6h_status_targets(
    handle: *mut ShellHost,
    revision: u64,
    kind: u32,
    targets: *const u32,
    count: u32,
    out: *mut u8,
) -> i32 {
    unsafe {
        with_host(handle, |shell| {
            let limit = match kind {
                1 => PIECES,
                2 => SLOTS,
                4 => 600,
                _ => 0,
            };
            if targets.is_null() || out.is_null() || count == 0 || count as usize > limit {
                return Err((M6H_E_INVALID_ARGUMENT, "invalid protection target list".to_owned()));
            }
            // LF1: the head a committed press handed out is read before its adoption too, so the shell can name the
            // status channel for that revision and the host hold it ([`m6h_set_piece_style`]). No new ABI number: the
            // signature is unchanged and a call that names the adopted head answers as before.
            if revision != shell.assigned {
                return Err((M6H_E_UNAVAILABLE, "the requested revision is not the head".to_owned()));
            }
            let targets = std::slice::from_raw_parts(targets, count as usize);
            if targets.iter().any(|&t| t as usize >= limit) {
                return Err((M6H_E_INVALID_ARGUMENT, "a protection target is out of range".to_owned()));
            }
            let found = shell.status_targets(kind, targets)?;
            // The key batch the read settled may have handed out a newer head: then the mask is not this revision's.
            if revision != shell.assigned {
                return Err((M6H_E_UNAVAILABLE, "the head moved past the requested revision".to_owned()));
            }
            std::slice::from_raw_parts_mut(out, PIECES).copy_from_slice(&found);
            Ok(())
        })
    }
}

impl ShellHost {
    fn status_targets(&mut self, kind: u32, targets: &[u32]) -> Result<Vec<u8>, Failure> {
        // Brief SF2: the head is read once the key batch in flight is back.
        self.settle_keys(Wait::Short)?;
        let mut mask = vec![0; PIECES];
        let pieces = self.geometry.slot_piece.bytes.as_chunks::<4>().0;
        if kind == 4 {
            for &cell in targets {
                let start = cell as usize * 433;
                for piece in &pieces[start..start + 433] {
                    mask[u32::from_le_bytes(*piece) as usize] = 1;
                }
            }
            return Ok(mask);
        }
        let head = match self.turns.as_mut() {
            Some(turns) => turns.head().map_err(|e| (M6H_E_SESSION, e))?,
            None => Head::Retained(self.kernel.solved()),
        };
        if kind == 1 {
            let loaded;
            let orbits = match &head {
                Head::Jumbled(exact, _) => &exact.model.orbit_id,
                Head::Retained(_) => {
                    loaded = c600_jumble::model::Model::load(&self.assets).map_err(|e| (M6H_E_MODEL, e.0))?;
                    &loaded.orbit_id
                }
            };
            let selected: std::collections::BTreeSet<_> =
                targets.iter().map(|&p| orbits[p as usize]).filter(|&o| o >= 0).collect();
            for (marked, orbit) in mask.iter_mut().zip(orbits) {
                *marked = u8::from(selected.contains(orbit));
            }
            return Ok(mask);
        }
        match head {
            Head::Retained(state) => {
                for &slot in targets {
                    let home = state.labels()[slot as usize] as usize;
                    mask[u32::from_le_bytes(pieces[home]) as usize] = 1;
                }
            }
            Head::Jumbled(exact, state) => {
                let projection = display_jumble::PoseProjection::new(&exact, &state)
                    .map_err(|missing| (M6H_E_HOST, format!("the pose projection lacks data: {missing:?}")))?;
                let subject = StateRef::Snapshot(display_jumble::revision(&exact, &state, self.revision));
                let selected: std::collections::BTreeSet<_> = targets.iter().copied().collect();
                for (home, &piece) in exact.model.slot_piece.iter().enumerate() {
                    if let Partial::Total(slot) = projection.slot(&subject, &ObjectId::Sticker(home as u32)) {
                        if selected.contains(&slot) {
                            mask[piece as usize] = 1;
                        }
                    }
                }
            }
        }
        Ok(mask)
    }
}

fn answer_grip(shell: &mut ShellHost) -> Result<(), Failure> {
    let mut report = shell.turns()?.grip_report().map_err(|e| (M6H_E_SESSION, e))?;
    if let c600_kernel::json::Value::Object(fields) = &mut report {
        fields.insert("revision".into(), c600_kernel::json::Value::Int(shell.assigned as i64));
    }
    shell.answer = report.canonical();
    Ok(())
}

/// Read D02's current grip. [`m6h_answer`] gives the cap, frame, frames with marks and keys or refusal reasons,
/// engine revision, committed and refused press counts, last committed cap/item, and state digest.
///
/// # Safety
///
/// `handle` is a live handle that no other thread is using.
#[no_mangle]
pub unsafe extern "C" fn m6h_grip_report(handle: *mut ShellHost) -> i32 {
    // SAFETY: the contract.
    unsafe { with_host(handle, answer_grip) }
}

/// Set D02's grip and proper frame in one step. On success, [`m6h_answer`] gives the same report as
/// [`m6h_grip_report`]. An invalid cap or frame leaves the current grip in place and answers why via
/// [`m6h_last_error`]. Neither call writes a workspace record or commits a turn.
///
/// # Safety
///
/// `handle` is a live handle that no other thread is using.
#[no_mangle]
pub unsafe extern "C" fn m6h_grip_set(handle: *mut ShellHost, cap: u32, frame: u32) -> i32 {
    // SAFETY: the contract.
    unsafe {
        with_host(handle, |shell| {
            shell.turns()?.set_grip(cap as usize, frame as usize).map_err(|e| (M6H_E_INVALID_ARGUMENT, e))?;
            answer_grip(shell)
        })
    }
}

/// What [`m6h_key_poll`] answers for one posted key (version 15, brief SF2).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct M6hKeyAnswer {
    /// The ticket [`m6h_key_post`] gave the key, or 0 when no answer is ready.
    pub ticket: u64,
    /// What the synchronous [`m6h_key_down`] would have answered: [`M6H_OK`], or an error whose text
    /// [`m6h_last_error`] holds after this poll.
    pub code: i32,
    /// As [`M6hKey::press`].
    pub press: u32,
    /// As [`M6hKey::engine_revision`].
    pub engine_revision: u64,
    /// 1 when the key was armed and its row turns a plane: [`m6h_key_row`] writes it until the next poll; else 0.
    pub row_status: u32,
    /// As [`M6hKey::route`], at this answer: with several keys answered at once each says where the next turn goes now.
    pub route: u32,
    /// The armed row's revision, as [`m6h_twist_transform`]'s `out_revision`: the one handed to the head before the key.
    pub row_revision: u64,
}

const _: () = assert!(std::mem::size_of::<M6hKeyAnswer>() == 40);

/// Posts one key-down (version 15, brief SF2): the key joins the host's queue in press order and the call returns at
/// once with its ticket. When no batch is in flight, the host's key worker takes the session and every waiting key and
/// routes each exactly as [`m6h_key_down`] does; with `arm` nonzero it first reads the twist row `(cap, item)` at the
/// head the key will twist (after the keys before it), as [`m6h_twist_transform`] does. Nothing the frames show moves
/// until [`m6h_key_poll`] answers the key: its adoption is deferred when the answer is applied. While a batch holds
/// the session, a call that reads the session waits for it, and one that writes the session (a sync key-down, a row,
/// a job, a close) first routes every key still waiting, so what the session writes and its order are the
/// synchronous path's. A key-up or a focus loss behind posted keys waits its turn. No open session answers
/// [`M6H_E_SESSION`]; a chord the router does not know is answered by the poll.
///
/// # Safety
///
/// `handle` is a live handle that no other thread is using; `chord` points to its readable bytes; `out_ticket` is
/// writable.
#[allow(clippy::too_many_arguments)]
#[no_mangle]
pub unsafe extern "C" fn m6h_key_post(
    handle: *mut ShellHost,
    chord: *const u8,
    chord_len: usize,
    repeat: u32,
    arm: u32,
    cap: u32,
    item: u64,
    out_ticket: *mut u64,
) -> i32 {
    // SAFETY: the contract.
    unsafe {
        with_host(handle, |shell| {
            let chord = utf8(chord, chord_len, "chord")?.to_owned();
            let arm = (arm != 0).then_some((cap, item));
            let pressed = shell.press_now();
            shell.post_key(keys::Input::Down { chord, repeat: repeat != 0, arm, pressed }, out_ticket)
        })
    }
}

/// The facts of a press (P4-02), as [`m6h_press_facts`] writes them when the key goes down and [`m6h_key_post_as`]
/// takes them when the window posts that key: all zero is a press at the puzzle with no preview on the screen.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct M6hPressFacts {
    /// What had the keyboard focus: one of [`m6h_set_focus`]'s values.
    pub place: u32,
    /// [`M6H_SCREEN_NOTHING`], [`M6H_SCREEN_PREVIEW`] or [`M6H_SCREEN_SETTLING`].
    pub screen: u32,
    /// The ID of the preview on the screen; with [`M6H_SCREEN_NOTHING`] 0, and not read.
    pub preview: u64,
    /// As [`M6hKey::route`]: where turns went. 0 says nothing of it, and a turn then goes where turns go when the key is
    /// routed.
    pub route: u32,
    pub reserved: u32,
}

const _: () = assert!(std::mem::size_of::<M6hPressFacts>() == 24);

impl M6hPressFacts {
    fn of(pressed: Pressed) -> M6hPressFacts {
        let place = match pressed.place {
            None => M6H_FOCUS_PUZZLE,
            Some(Place::Field) => M6H_FOCUS_TEXT,
            Some(Place::Editor) => M6H_FOCUS_EDITOR,
            Some(Place::View) => M6H_FOCUS_VIEW,
            Some(Place::Panel) => M6H_FOCUS_PANEL,
        };
        let (screen, preview) = match pressed.preview {
            OnScreen::Preview(id) => (M6H_SCREEN_PREVIEW, id),
            OnScreen::Settling(id) => (M6H_SCREEN_SETTLING, id),
            OnScreen::Nothing | OnScreen::Untold => (M6H_SCREEN_NOTHING, 0),
        };
        M6hPressFacts { place, screen, preview, route: route::code(pressed.route), reserved: 0 }
    }

    fn pressed(&self) -> Result<Pressed, Failure> {
        let preview = match self.screen {
            M6H_SCREEN_NOTHING => OnScreen::Nothing,
            M6H_SCREEN_PREVIEW => OnScreen::Preview(self.preview),
            M6H_SCREEN_SETTLING => OnScreen::Settling(self.preview),
            other => return Err((M6H_E_INVALID_ARGUMENT, format!("{other} is not a screen state of this interface"))),
        };
        Ok(Pressed { place: place_of(self.place)?, preview, route: route::told(self.route)? })
    }
}

/// Writes the facts of a press made now (P4-02): the place that has the keyboard focus, the preview that the newest
/// confirmed frame showed, and where turns go. The window calls it when a key goes down and posts the key with them
/// ([`m6h_key_post_as`]), at once or once a running sweep has ended. It waits for no key and needs no open session.
///
/// # Safety
///
/// `handle` is a live handle that no other thread is using; `out_facts` is writable.
#[no_mangle]
pub unsafe extern "C" fn m6h_press_facts(handle: *mut ShellHost, out_facts: *mut M6hPressFacts) -> i32 {
    // SAFETY: the contract.
    unsafe {
        with_host(handle, |shell| {
            if out_facts.is_null() {
                return Err((M6H_E_INVALID_ARGUMENT, "the facts output is null".to_owned()));
            }
            out_facts.write(M6hPressFacts::of(shell.press_now()));
            Ok(())
        })
    }
}

/// [`m6h_key_post`] of a key that went down with `facts` ([`m6h_press_facts`]; P4-02), which can be older than the
/// present ones: the key acts in the place where it was pressed, although the focus has moved since, and it commits or
/// cancels the preview that was on the screen then, or nothing; it commits only what had been shown for its time when the
/// key went down. A turning key turns only where turns went then: once they go elsewhere it is refused, and its receipt
/// says why. A place, a screen state or a route that is not one of this
/// interface answers [`M6H_E_INVALID_ARGUMENT`], as null facts do, and no key is posted.
///
/// # Safety
///
/// As [`m6h_key_post`]; `facts` is null or points to a readable row.
#[allow(clippy::too_many_arguments)]
#[no_mangle]
pub unsafe extern "C" fn m6h_key_post_as(
    handle: *mut ShellHost,
    chord: *const u8,
    chord_len: usize,
    repeat: u32,
    arm: u32,
    cap: u32,
    item: u64,
    facts: *const M6hPressFacts,
    out_ticket: *mut u64,
) -> i32 {
    // SAFETY: the contract.
    unsafe {
        with_host(handle, |shell| {
            let chord = utf8(chord, chord_len, "chord")?.to_owned();
            let facts = facts.as_ref().ok_or_else(|| (M6H_E_INVALID_ARGUMENT, "the facts are null".to_owned()))?;
            let pressed = facts.pressed()?;
            let arm = (arm != 0).then_some((cap, item));
            shell.post_key(keys::Input::Down { chord, repeat: repeat != 0, arm, pressed }, out_ticket)
        })
    }
}

/// Answers the oldest posted key whose routing is done (version 15, brief SF2), in press order, and applies it as
/// [`m6h_key_down`] does; `out.ticket` is 0 when none is ready. A key that is refused behind an input that takes long is
/// answered before that input. The call never waits: a batch still running answers 0. With
/// nothing left to answer it hands the keys still waiting to the worker, so a frame that polls until 0 has handled
/// every answer before the next batch takes the session. `out.code` is [`M6H_E_SESSION`] for an undo that would leave the
/// open solve, as at [`m6h_key_down`], and the keys behind it act in the open solve.
///
/// # Safety
///
/// `handle` is a live handle that no other thread is using; `out` is writable.
#[no_mangle]
pub unsafe extern "C" fn m6h_key_poll(handle: *mut ShellHost, out: *mut M6hKeyAnswer) -> i32 {
    // SAFETY: the contract.
    unsafe {
        with_host(handle, |shell| {
            if out.is_null() {
                return Err((M6H_E_INVALID_ARGUMENT, "the answer output is null".to_owned()));
            }
            shell.settle_keys(Wait::No)?;
            let Some(answer) = shell.keys.ready.pop_front() else {
                shell.launch_keys()?;
                out.write(M6hKeyAnswer::default());
                return Ok(());
            };
            let row_revision = answer.row.as_ref().map_or(0, |(_, revision)| *revision);
            let route = route::code(shell.route());
            out.write(M6hKeyAnswer {
                ticket: answer.ticket,
                code: answer.code,
                press: answer.press,
                engine_revision: answer.engine_revision,
                row_status: u32::from(answer.row.is_some()),
                route,
                row_revision,
            });
            shell.keys.row = answer.row.map(|(row, _)| (answer.ticket, row));
            if answer.code != M6H_OK {
                shell.error = answer.error;
            }
            Ok(())
        })
    }
}

/// Writes the armed row of the key that the newest [`m6h_key_poll`] answered with `ticket` and `row_status` 1
/// (version 15, brief SF2), in [`m6h_twist_transform`]'s form: `out_plane` (8 floats), `out_angle` and `out_moving`
/// (177,120 bytes). Another ticket answers [`M6H_E_INVALID_ARGUMENT`].
///
/// # Safety
///
/// `handle` is a live handle that no other thread is using; `out_plane` points to 8 writable floats, `out_angle` to
/// one and `out_moving` to 177,120 writable bytes.
#[no_mangle]
pub unsafe extern "C" fn m6h_key_row(
    handle: *mut ShellHost,
    ticket: u64,
    out_plane: *mut f32,
    out_angle: *mut f32,
    out_moving: *mut u8,
) -> i32 {
    // SAFETY: the contract.
    unsafe {
        with_host(handle, |shell| {
            if out_plane.is_null() || out_angle.is_null() || out_moving.is_null() {
                return Err((M6H_E_INVALID_ARGUMENT, "an output is null".to_owned()));
            }
            let Some((_, row)) = shell.keys.row.as_ref().filter(|(at, _)| *at == ticket) else {
                return Err((M6H_E_INVALID_ARGUMENT, format!("the newest poll kept no row for ticket {ticket}")));
            };
            let plane = row
                .plane
                .as_ref()
                .map(|p| p.as_f32())
                .ok_or_else(|| (M6H_E_HOST, "a kept row without a plane".to_owned()))?;
            let mut moving = vec![0u8; PIECES];
            for piece in row.moving.as_u32() {
                moving[piece as usize] = 1;
            }
            std::ptr::copy_nonoverlapping(plane.as_ptr(), out_plane, 8);
            std::ptr::copy_nonoverlapping(moving.as_ptr(), out_moving, PIECES);
            out_angle.write(row.angle);
            Ok(())
        })
    }
}

/// Routes and answers every posted key before it returns (version 15, brief SF2), in order; their answers wait for
/// [`m6h_key_poll`]. The shell calls it before a close, a reset or an import; [`m6h_close_session`] drains as well. It
/// does not wait for an input that takes long: then it answers [`M6H_E_SESSION`] with `KN7:busy.lane_full`, as every
/// call does that needs the session, and [`acts::m6h_act_state`] says how far that input is.
///
/// # Safety
///
/// `handle` is a live handle that no other thread is using.
#[no_mangle]
pub unsafe extern "C" fn m6h_key_drain(handle: *mut ShellHost) -> i32 {
    // SAFETY: the contract.
    unsafe { with_host(handle, |shell| shell.drain_keys()) }
}
