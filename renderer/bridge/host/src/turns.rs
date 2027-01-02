//! The shell's turns (C9, charter E2; a draft): KN5's command layer over M6's journal in a fresh session folder, with
//! LP3's input router in front of it, so that a twist key the window receives becomes a live twist commit.
//!
//! - The session is a `JournalStore` on the product's disk, with the session lock, in a folder that must be missing or
//!   empty, at the solved state, protecting nothing. It is built beside that folder and published in one step
//!   ([`c600_session::fresh`]), and then opened as an existing one is. The layer pins the twist menu the shell names (draft: the I_a
//!   menu of `research/jumbling/fixtures/wj-I_a.json`, the menu KN3's and c600-input's tests pin; G6 owns the menu).
//! - The session turns one puzzle ([`Puzzle`], the shell's M600_PUZZLE). With Jumble off it is 600-cell-Full, and a
//!   twist key commits `twist.apply`. With Jumble on (LX-4's jumble-on half; a draft) it is the jumbled puzzle: a new
//!   session commits `jumble.on` from the solved state at once, under the pinned menu, and a twist key commits
//!   `jumble.twist.menu`, a pose move of the jumbling engine.
//! - Or the session is an existing one (charter E3, a draft): [`Turns::reopen`] reopens a fresh copy of a session
//!   fixture's folder ([`crate::fixture`]) with `CommandLayer::open_with_menu` and the same menu. It must be in the
//!   fixture's puzzle, its head must be the fixture's, and the fixture's committed presses become the session's first
//!   presses, so the control below covers them as well as the run's.
//! - Keys go through `c600_input::Router` on its draft default map (US QWERTY): `KeyJ`, `KeyK` and `KeyL`, with Shift
//!   for the inverse, are its twist keys. With Jumble on the same keys bind `jumble.twist.menu` instead of
//!   `twist.apply` ([`keymap`]): the same item of the pinned menu as the row's `letter`, with the grip's cap and the
//!   layer's revision. c600-input binds no key to that row yet, so this map is the host's draft. The default grip is
//!   slot 0, cap 0. D02 can select a cap and a proper frame in the host's live twist bindings. Every other key
//!   reaches the router too; the rows it names that the layer does not build are refused there and change nothing. A
//!   key whose row the layer builds and that changes the head (`session.undo` and `session.redo` on Ctrl+KeyZ and
//!   Ctrl+KeyY) is [`Press::Other`].
//! - A measured press is a key-down (not a repeat) whose binding is the puzzle's twist row: committed, or refused by
//!   the router or the layer. A repeat of a twist key is dropped by the router (EV4.6), so it is never a press.
//! - One reconciliation (K2 P1; `Turns::reconcile`) runs after every command, whatever sent it: a key, [`Turns::invoke`],
//!   a finished job, a playback's step. It compares the session's position with the one before
//!   (`CommandLayer::position`) and makes one [`Step`] per command for the host ([`crate::results`]), with the head on
//!   the last one that moved the mechanical state. No row's name decides what is drawn.
//! - The correctness control ([`Turns::close`]) runs once, when the shell closes the session: the live head and the head
//!   a reopen of the journal replays (`CommandLayer::open_with_menu`) must agree, and the head the shell last saw
//!   presented must be one the session had at that frame. In its strict form ([`Control::Strict`], a fixture's session,
//!   and any session from the solved state that only twists changed) an independent replay of every committed press from
//!   the solved state must agree with both, and the shown head must be the replay's head after as many presses as that
//!   frame's engine revision counts. In its journal form (a session with an undo, or any other change) the shown head
//!   must be one the journal passes through, and the newest one when the frame's revision is the newest handed out.
//!   With Jumble off the replay is the kernel's: each press's
//!   binding resolved against the menu outside the layer, its retained word derived by the kernel. With Jumble on it
//!   is the jumbling engine's: the solved poses under the pinned menu, then each press's binding resolved the same
//!   way and its twist applied exactly. Engine revision [`ENGINE_REVISION`] is the solved labels the host adopts at
//!   its start in both puzzles; with Jumble on the next one is the solved poses `jumble.on` entered at.
//!
//! - LP4-3's write-check-run flow (a draft; [`Turns::register_row`] and the calls after it): a checked and activated
//!   user module's entry is registered as a language overlay row, a `query` row with its label and no grant
//!   (`CommandLayer::register_overlay_with`), with its key bound in the one checked key map the router and the shell
//!   share (LP4-8), which the palette reads (`Shell::read_palette`). The solver invokes it from the palette
//!   ([`Turns::invoke`], the shell's `Shell::invoke`) or by its key (the router), and the host takes its program job
//!   ([`Turns::take_job`]) and reports it ([`Turns::finish_job`]). [`crate::programs`] runs the job of a program that the
//!   editor activated, on the version that is active here, and its word becomes the pending preview inside the command
//!   that started the run (`Turns::finish_run`, ADR-D01.58), which commits nothing. The view shows it as it shows the
//!   preview of a draft ([`Turns::set_draft`], `operation.preview`: Ctrl+Enter in the editor); the confirmed frames that
//!   show it are reported to the layer ([`Turns::present`]), and the solver commits it with `operation.execute`
//!   (Ctrl+Enter, in the editor Ctrl+Shift+Enter), whose token the shell mints from the press, and undoes it with
//!   `session.undo` (Ctrl+KeyZ). A text field's focus ([`Turns::set_focus`]) keeps the keys it takes, a commit chord
//!   among them (DT-M1 C4).
//!
//! - ADR-D02 B5 (a draft): [`Turns::twist_letter`] commits any item of the pinned menu at any cap as
//!   `jumble.twist.menu` through the shell's route, with the arguments a twist key gives, so that a session fixture's
//!   word can reach a D02 sample state; [`Turns::state_digests`] gives the head's digest and the two pose-array
//!   digests by which the shell binds that sample to the session.
//!
//! Nothing here is Windows/DirectX, input or performance evidence.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, SystemTime};

use c600_command::documents::BACKUP_ROW;
use c600_command::keys::{Place, Pressed, Resolution, Route};
use c600_command::layer::compare;
use c600_command::receipt::{code, Revision};
use c600_command::solving::APPEND_ROW;
use c600_command::{
    CommandLayer, EffortWatch, Error as LayerError, JobOutput, Kind, Overlay, Position, PresentedFrame, PreviewState,
    ProgramJob, Receipt, Registration, Reopen, ResolvedDraft, RunEnd, RunWord, Secret, Shell, Status, Table,
    JUMBLE_ON_ROW, JUMBLE_TWIST_ROW, TWIST_ROW,
};
use c600_digest::sha256_hex;
use c600_display::jumble::transform as certified_transform;
use c600_display::plan::TransformInput;
use c600_input::{
    default_specs, Arg, BindingSpec, Chord, ChordIntent, Context as Keys, Focus, KeyEvent, KeyMap, Layout, Routed,
    Router, RoutingClass, Slot,
};
use c600_jumble::rotation;
use c600_jumble::state::{State, Status as Admissibility};
use c600_jumble::twist::Menu;
use c600_jumble::Context as Exact;
use c600_kernel::json::{self, Value};
use c600_kernel::request::{menu_request, Binding, MenuPin};
use c600_kernel::{Derivation, IdentityBlock, Kernel, ProtectedSet, Snapshot};
use c600_session::disk::Disk;
use c600_session::documents::keeper::Pace;
use c600_session::{Fresh, JournalStore, NotOpen};

use crate::computing::{Computing, Scrambling};
use crate::evidence::{goes_on, Fate, Held, Solve, Work};
use crate::fixture::Fixture;
use crate::grip::Grip;
use crate::preload::load_exact;
use crate::preview::effect::{Session, Whole};
use crate::programs::{self, Programs};
use crate::jumble::one_seat;
use crate::reads::{Reads, Slice, Unchecked};
use crate::results::{moved, JobRow, KeyInput, Refusal, Source, Step, Typed, M6H_JOB_SESSION, TAKEN};
use crate::services::{self, Services, SessionPlace};
use crate::{lifecycle, overlay, ENGINE_REVISION};

mod counts;

use counts::Counts;

/// The layer's and the shell's token secret until the lifecycle package gives one ([`lifecycle::secret`]): a fixed draft
/// value, as LX-2's sessions use.
const SECRET: [u8; 32] = [7; 32];
/// The active keyboard layout of the router's draft default map.
const LAYOUT: &str = "us-qwerty";
/// The default cap of the router's grip slot.
const CAP: i64 = 0;
/// The correctness control's name in the run row.
pub const CONTROL: &str = "journal-reopen-and-kernel-replay";

/// The puzzle a session turns: charter E2's `puzzle`, the shell's M600_PUZZLE.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Puzzle {
    /// 600-cell-Full with Jumble off: a twist key commits `twist.apply`.
    JumbleOff,
    /// The jumbled puzzle: a new session commits `jumble.on` at its start, and a twist key commits
    /// `jumble.twist.menu`.
    JumbleOn,
}

impl Puzzle {
    /// The shell's names, in the order of its `EventLog.Puzzles`; a puzzle's index is its code at the C boundary.
    pub const NAMES: [&'static str; 2] = ["jumble-off", "jumble-on"];

    /// The puzzle's name in the shell's run row and in a session fixture's record.
    pub fn name(self) -> &'static str {
        Puzzle::NAMES[self as usize]
    }

    /// The puzzle of a name in [`Puzzle::NAMES`].
    pub fn from_name(name: &str) -> Option<Puzzle> {
        [Puzzle::JumbleOff, Puzzle::JumbleOn].into_iter().find(|puzzle| puzzle.name() == name)
    }

    /// The row a twist key commits.
    pub fn twist_row(self) -> &'static str {
        match self {
            Puzzle::JumbleOff => TWIST_ROW,
            Puzzle::JumbleOn => JUMBLE_TWIST_ROW,
        }
    }

    /// The argument of the twist row that carries KN3.7's binding without its cap.
    fn binding_field(self) -> &'static str {
        match self {
            Puzzle::JumbleOff => "rotation",
            Puzzle::JumbleOn => "letter",
        }
    }

    /// The engine revision that shows a new session's head: [`ENGINE_REVISION`], the solved labels, with Jumble off;
    /// the next one, the solved poses `jumble.on` entered at, with Jumble on. Each committed press adds one.
    pub fn opened_at(self) -> u64 {
        match self {
            Puzzle::JumbleOff => ENGINE_REVISION,
            Puzzle::JumbleOn => ENGINE_REVISION + 1,
        }
    }
}

/// The session's head, as the host adopts it.
#[derive(Clone)]
pub enum Head {
    /// Jumble off: 600-cell-Full's labels.
    Retained(Snapshot),
    /// Jumble on: the jumbling engine's poses under the pinned menu, with the exact model that reads them.
    Jumbled(Arc<Exact>, State),
}

impl Head {
    /// KN0.2's digest of the head: the labels' with Jumble off, the poses' with Jumble on.
    pub fn digest(&self) -> String {
        match self {
            Head::Retained(state) => state.digest().to_owned(),
            Head::Jumbled(exact, state) => state.digest(exact),
        }
    }
}

/// What one key-down did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Press {
    /// Not a measured press: no twist key, or a repeat.
    None,
    /// A twist key committed the puzzle's twist row.
    Committed,
    /// A twist key that the router or the layer refused; the head did not change.
    Refused,
    /// Not a measured press, but another row changed the head (the draft map's `session.undo` and `session.redo`).
    /// The strict control's replay knows only twists, so a fixture's run with one fails its control.
    Other,
}

/// How a session's close is checked ([`Turns::close`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Control {
    /// Every change must be a measured twist, which the control replays outside the layer: the fixture runs.
    Strict,
    /// The head is compared with the journal's. A session from the solved state that only twists changed is still
    /// checked in the strict form.
    Journal,
}

/// What is asked along a replay, with the transactions replayed and all of them: whether it goes on.
pub(super) type GoesOn<'a> = &'a mut dyn FnMut(usize, usize) -> bool;

/// What opens a session: [`Turns::create`] or [`Turns::resume`].
pub struct Opening<'a> {
    pub kernel: Arc<Kernel>,
    /// Gives the exact model, [`load_exact`] or a load the host started earlier (the `preload` module).
    pub exact: Box<dyn FnOnce() -> Result<Arc<Exact>, String> + 'a>,
    pub folder: &'a Path,
    /// The twist menu's record file, an object whose `menu` field is the record.
    pub menu_file: &'a Path,
    /// The customisation overlay whose keys the session binds.
    pub overlay: Option<&'a overlay::Overlay>,
    /// The proof that the program's files were checked. The menu is read through it, so the bytes that are used are the
    /// bytes that were checked.
    pub gate: &'a overlay::Gate,
    /// The disk that holds the journal, `None` for the folder's own; a test gives one of the folder that fails.
    pub disk: Option<Box<dyn Disk>>,
}

/// The newest frame the shell saw presented, for the closing control.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Shown {
    pub revision: u64,
    /// The digest of the head the host adopted at it, empty when it adopted none.
    pub digest: String,
    /// The engine revisions up to it that count no change of this session: a picture adopted again at a recovery, and an
    /// earlier session's.
    pub uncounted: u64,
    /// Whether it is the newest engine revision handed out.
    pub newest: bool,
}

/// A command the shell sent, for [`Turns::reconcile`].
struct Sent {
    source: Source,
    input: Option<KeyInput>,
    row: String,
    args: Value,
    answer: Result<Receipt, LayerError>,
    work: Work,
}

/// A command whose job has not ended.
struct Open {
    source: Source,
    input: Option<KeyInput>,
    command: String,
    request: String,
    row: String,
    args: Value,
    job: Option<u64>,
    /// The revision it was sent at.
    made: Revision,
    /// The job, for the record of the run.
    work: Work,
}

pub struct Turns {
    kernel: Arc<Kernel>,
    exact: Arc<Exact>,
    puzzle: Puzzle,
    /// The kernel check proof this session was constructed with.
    gate: overlay::Gate,
    /// The menu record, read again for the reopen and the replay (a `Menu` is not `Clone`).
    record: Value,
    folder: PathBuf,
    /// The solve in the record of the run.
    pub(crate) solve: Solve,
    /// Boxed: a session is moved by value where it is opened, handed over and sent to the key worker, and the layer is most
    /// of it. Unboxed, an opening alone took more than the megabyte that a Windows main thread has.
    layer: Option<Box<CommandLayer<JournalStore>>>,
    shell: Shell,
    router: Router,
    /// The pinned menu's two digests, which a menu letter names ([`Turns::twist_letter`]).
    pin: MenuPin,
    /// The router's specs: the puzzle's draft defaults and the keys of the rows registered since ([`specs`]).
    specs: Vec<BindingSpec>,
    /// D02's view-only grip frame, built on first use.
    grip: Option<Grip>,
    /// The pinned menu, shared ([`Turns::pinned_menu`]): built once per open session, never per call.
    menu: Option<Arc<Menu>>,
    /// [`Turns::twist_transform`]'s rows at the head, kept and read ahead ([`Rows`]).
    rows: Arc<Mutex<Rows>>,
    /// How often the shell asked for each `(cap, item)` row: the rows read ahead after a commit are the most asked.
    asked: HashMap<(u32, u64), u64>,
    /// The arguments of every committed press, in order.
    committed: Vec<Value>,
    refused: u64,
    /// Changes of the head by anything but a measured twist.
    others: u64,
    /// How the close is checked, and how many of `committed` the session opened with; `None` when it opened on a state
    /// whose twists are not known, which no replay from the solved state reaches.
    control: Control,
    opened: Option<usize>,
    /// The position the last reconciliation ended at.
    at: Position,
    /// The commands whose jobs have not ended, in the order they were sent.
    open: Vec<Open>,
    /// The number of the newest playback step reconciled.
    played: u64,
    /// The program job just reported to the layer and the value it returned, for the reconciliation that follows.
    reported: Option<(u64, Value)>,
    /// The input that began the row at work, where that was not just now ([`Turns::invoke_pressed`]).
    pressed: Option<u64>,
    /// What the next key is answered with where it would undo a step: then nothing of it is done, and this is taken.
    pub(crate) no_undo: Option<String>,
    /// The steps the host has not taken yet; `None` until a host follows the session ([`Turns::follow`]).
    steps: Option<Vec<Step>>,
    services: Services,
    pub(crate) programs: Programs,
    counts: Counts,
    /// The previews of long words that a worker computes, and the checks beside them. It stands after `layer`: the layer's end
    /// stops the worker. Boxed so `Turns` stays under its stack bound.
    computing: Box<Computing>,
    /// Jumbled scrambles computed off the frame thread. Boxed so `Turns` stays under its stack bound; stands after `layer`.
    scrambling: Box<Scrambling>,
    /// The repair lists and the shared tables of the jumbled puzzle, on a worker of their own. Boxed for the same bound, and
    /// it stands after `layer` too.
    reads: Box<Reads>,
}

// It is still moved by value in a few places, and a build without optimisation keeps each copy on the stack. What makes it
// larger goes into a box.
const _: () = assert!(std::mem::size_of::<Turns>() <= 10 << 10);

fn menu(exact: &Exact, record: &Value) -> Result<Menu, String> {
    Menu::from_record(exact, record).map_err(|error| format!("the twist menu does not read: {error}"))
}

/// The router's draft default specs for `puzzle`. With Jumble on, every binding of `twist.apply` binds
/// `jumble.twist.menu` instead, on the same chord and destination: its `rotation` becomes the row's `letter`, and the
/// row's `revision` is the layer's revision at the press.
pub fn specs(puzzle: Puzzle) -> Vec<BindingSpec> {
    let mut specs = default_specs();
    if puzzle == Puzzle::JumbleOn {
        for spec in specs.iter_mut().filter(|spec| spec.command == TWIST_ROW) {
            spec.command = JUMBLE_TWIST_ROW.to_owned();
            for arg in spec.args.iter_mut().filter(|arg| arg.0 == "rotation") {
                arg.0 = "letter".to_owned();
            }
            spec.args.push(("revision".to_owned(), Arg::Revision));
        }
    }
    specs
}

/// The layouts the router's map declares.
const DECLARED: [Layout; 2] = [Layout::US, Layout::FRENCH];

/// The router's draft default map under the active layout for `puzzle` ([`specs`]).
pub fn keymap(puzzle: Puzzle) -> Result<KeyMap, String> {
    checked(&specs(puzzle))
}

/// The key map of `specs` under the active layout, or why it is refused.
pub(super) fn checked(specs: &[BindingSpec]) -> Result<KeyMap, String> {
    KeyMap::apply(specs, &DECLARED, LAYOUT).map_err(|findings| format!("the key map: {findings:?}"))
}

/// The engine's pending preview as the host shows it: its ID, its literal word's digest, its certified effect's digest,
/// the layer's state revision it was built on, and how long it is shown before it can be committed, if it has to wait
/// (ADR-D01.9).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pending {
    pub id: u64,
    pub literal: String,
    pub effect: String,
    pub state: u64,
    pub settle: Option<Duration>,
}

/// The row ID of a user module's entry in the palette: `tool.<module>.<entry>` (a draft).
pub fn row_id(module: &str, entry: &str) -> String {
    format!("tool.{module}.{entry}")
}

/// What a new and a reopened session both read: the menu record, the exact model and the pinned menu.
struct Pinned {
    exact: Arc<Exact>,
    record: Value,
    menu: Menu,
    /// The menu's two digests, which a menu letter names ([`Turns::twist_letter`]).
    pin: MenuPin,
}

impl Pinned {
    fn read(
        exact: impl FnOnce() -> Result<Arc<Exact>, String>,
        menu_file: &Path,
        gate: &overlay::Gate,
    ) -> Result<Pinned, String> {
        let text = match gate.verify_menu(menu_file).map_err(|refusal| refusal.to_string())? {
            Some(checked) => checked,
            None => std::fs::read(menu_file).map_err(|error| format!("the twist menu file: {error}"))?,
        };
        let file = json::parse(&text).map_err(|error| format!("the twist menu file is not JSON: {error:?}"))?;
        let record = file.get("menu").cloned().ok_or("the twist menu file has no `menu` record")?;
        let exact = exact()?;
        let menu = menu(&exact, &record)?;
        let pin = MenuPin { set: menu.identity.clone(), order: menu.order.clone() };
        Ok(Pinned { exact, record, menu, pin })
    }
}

/// The twist menu of `menu_file`, read through the host's proof as a session's opening reads it.
pub(super) fn checked_menu(exact: Arc<Exact>, menu_file: &Path, gate: &overlay::Gate) -> Result<Menu, String> {
    Pinned::read(move || Ok(exact), menu_file, gate).map(|pinned| pinned.menu)
}

/// Refuses a proof that another overlay's check gave.
fn own_gate(gate: &overlay::Gate, overlay: Option<&overlay::Overlay>) -> Result<(), String> {
    match overlay {
        Some(overlay) if !gate.belongs_to(overlay) => Err("the kernel check proof belongs to another host".to_owned()),
        _ => Ok(()),
    }
}

/// `puzzle`'s key bindings ([`specs`]) with the overlay's changes.
fn session_specs(overlay: Option<&overlay::Overlay>, puzzle: Puzzle) -> Result<Vec<BindingSpec>, String> {
    specs_with(overlay, None, puzzle)
}

/// The same with `theirs`, the customisations that a practice copy has of its own.
fn specs_with(
    overlay: Option<&overlay::Overlay>,
    theirs: Option<&overlay::practice::Theirs>,
    puzzle: Puzzle,
) -> Result<Vec<BindingSpec>, String> {
    let built_in = specs(puzzle);
    let Some(overlay) = overlay else { return Ok(built_in) };
    let changed = overlay::practice::specs_for(overlay, theirs, puzzle, &built_in);
    let changed = Refusal::optional(changed).map_err(|refusal| refusal.to_string())?;
    Ok(changed.unwrap_or(built_in))
}

/// The router on `specs`' map with the menu pinned by its two digests.
fn router(specs: &[BindingSpec], pin: &MenuPin) -> Result<Router, String> {
    let mut keys = Keys::new(vec![Slot { cap: Value::Int(CAP), frame: Value::Null }]);
    keys.menu = Some(pin.clone());
    keys.grip = Some(0);
    Ok(Router::new(checked(specs)?, keys))
}

/// The focus the router routes by: a text field's, or the puzzle's.
fn router_focus(text: bool) -> Focus {
    if text {
        Focus::Text
    } else {
        Focus::Puzzle
    }
}

/// `disk`, or the disk of the session that `folder` holds, if a solve may be there. A refusal adds nothing to the folder.
fn disk_of(disk: Option<Box<dyn Disk>>, folder: &Path) -> Result<Box<dyn Disk>, String> {
    match disk {
        Some(disk) => admitted(folder).map(|()| disk),
        None => {
            let folder = std::path::absolute(folder).map_err(|error| format!("the session folder: {error}"))?;
            Ok(Box::new(crate::research::existing(&folder).map_err(|error| format!("the journal: {error:?}"))?))
        }
    }
}

fn admitted(folder: &Path) -> Result<(), String> {
    c600_session::admission::solve(folder).map_err(|error| format!("{}: {}", error.code, error.detail))
}

/// The token secret of the session in `folder`.
fn secret(folder: &Path) -> Result<Secret, String> {
    let given = Refusal::optional(lifecycle::secret(folder)).map_err(|refusal| refusal.to_string())?;
    Ok(given.unwrap_or_else(|| Secret::fixed(SECRET)))
}

/// KN3.7's binding from a committed press's arguments: the fields of `field` (`twist.apply`'s `rotation`,
/// `jumble.twist.menu`'s `letter`) and the row's `cap`, as the layer reads them.
pub(crate) fn binding(args: &Value, field: &str) -> Result<Binding, String> {
    let mut fields = args.get(field).and_then(Value::as_object).cloned().ok_or("a press without its binding")?;
    fields.insert("cap".to_owned(), args.get("cap").cloned().unwrap_or(Value::Null));
    Binding::from_json(&Value::Object(fields)).map_err(|refusal| format!("the press's binding: {refusal:?}"))
}

// The last committed press already carries the absolute cap and the canonical menu request; a word commit's entry
// (D02-01) names its last letter.
fn last_twist(args: &Value) -> Option<Value> {
    let (cap, item) = letters(args)?.last().copied()?;
    Some(json::object([("cap", Value::Int(cap)), ("item", Value::Int(item))]))
}

/// Whether `args` are a twist row's or a word's: the control replays such a commit letter by letter.
pub(crate) fn twists(args: &Value) -> bool {
    args.get("letters").is_some_and(|v| v.as_array().is_some())
        || args.get("letter").is_some()
        || args.get("rotation").is_some()
}

/// The menu letters of a twist row's or a word's arguments as `(cap, item)`, in order; `None` for other arguments and
/// for a rotation that is not a menu item.
pub(crate) fn letters(args: &Value) -> Option<Vec<(i64, i64)>> {
    let letter = |args: &Value| {
        let binding = args.get("letter").or_else(|| args.get("rotation"))?;
        let request = binding.get("request")?.as_str()?.strip_suffix('\n')?;
        Some((args.get("cap")?.as_i64()?, request.rsplit_once('|')?.1.parse().ok()?))
    };
    letters_of(args).into_iter().map(letter).collect()
}

/// The letters of one committed entry in order: a word commit's `letters`, each `{cap, letter}` (D02-01), or the entry
/// itself for one twist.
fn letters_of(entry: &Value) -> Vec<&Value> {
    match entry.get("letters").and_then(Value::as_array) {
        Some(letters) => letters.iter().collect(),
        None => vec![entry],
    }
}

impl Open {
    /// The step of the command's end with `receipt`.
    fn step(self, receipt: Receipt, result: Option<Typed>, before: Position, after: Position) -> Step {
        let mut step = Step::of(self.source, self.row, self.args, &Ok(receipt), before, after);
        if step.source != Source::Playback {
            step.source = Source::Job;
        }
        step.input = self.input;
        step.job = self.job;
        if result.as_ref().is_some_and(|result| result.kind == "preview") {
            step.preview = self.job;
        }
        step.result = result;
        step
    }
}

/// Says that the command of `step` was cancelled because its session closed.
fn closed(step: &mut Step) {
    step.code = Some("m6h:cancelled.session_closed".to_owned());
    step.message = Some("its session closed".to_owned());
}

/// The typed result of `open`'s completed job, which its completion names by digest: a preview's summary, a comparison,
/// a repair list, a check, a document service's answer or the value a program returned (`reported`). A menu word without a
/// preview has its typed reason instead (`preview_refused`), by the reason's own digest.
fn typed(
    layer: &CommandLayer<JournalStore>,
    open: &Open,
    status: &Status,
    reported: Option<&(u64, Value)>,
) -> Option<Typed> {
    let job = open.job?;
    // A preview was built just now, at the revision and with the records it read.
    let mut row = Typed::of("preview", String::new(), Value::Null, layer.revision().clone());
    let completion = match status {
        Status::Completed(completion) => completion,
        Status::Failed(_) => {
            let reason = layer.refused_preview(job)?.clone();
            (row.kind, row.digest, row.value) = ("preview_refused", c600_command::digest(&reason), reason);
            return Some(row);
        }
        _ => return None,
    };
    let digest = completion.result.as_ref()?.digest.clone();
    row.digest = digest.clone();
    if let Some(preview) = layer.preview().filter(|preview| preview.id == job) {
        (row.value, row.effect) = (preview.summary(), Some(preview.effect_json()));
        row.reads = preview.resolved.clone();
        return Some(row);
    }
    if let Some(preview) = layer.word_preview().filter(|preview| preview.id == job) {
        (row.value, row.effect) = (preview.summary(), Some(preview.effect_json()));
        return Some(row);
    }
    let (kind, value) = if let Some(value) = layer.comparison(job) {
        ("comparison", value.clone())
    } else if let Some(value) = layer.repair_list(job) {
        ("repair_list", value.clone())
    } else if let Some(value) = layer.jumble_scramble_result(job) {
        ("scramble", value.clone())
    } else if let Some(value) = layer.checked(job) {
        ("check", value.clone())
    } else if let Some(value) = layer.endgame_checked(job) {
        ("endgame_check", value.clone())
    } else if let Some((of, value)) = layer.macro_checked(job) {
        let kind = match of {
            compare::COMPARE => "macro_comparison",
            compare::LIBRARY => "macro_check",
            _ => "reference_check",
        };
        (kind, value.clone())
    } else if let Some(value) = layer.document_result(&digest) {
        ("document", value.clone())
    } else {
        ("program_value", reported.filter(|(of, _)| *of == job)?.1.clone())
    };
    Some(Typed::of(kind, digest, value, open.made.clone()))
}

/// What `receipt` says of a take-over of the plan: the tool that was taken over.
fn taken(layer: &CommandLayer<JournalStore>, receipt: &Receipt) -> Option<Typed> {
    let Status::Completed(done) = &receipt.status else { return None };
    let digest = &done.result.as_ref()?.digest;
    let tool = layer.plan_taken(digest)?.get("tool")?.clone();
    Some(Typed::of(TAKEN, digest.clone(), tool, done.revision.clone()))
}

/// The steps of the rollback that `command` started, if it did: how many it planned, how many landed, and the status of
/// the one that stopped it.
fn rollback(layer: &CommandLayer<JournalStore>, command: &str) -> Option<Value> {
    let rollback = layer.rollback().filter(|rollback| rollback.gesture == command)?;
    let text = |text: Option<&str>| text.map_or(Value::Null, |text| Value::String(text.to_owned()));
    let stop = rollback.stop.as_ref().map_or(Value::Null, |status| {
        let detail = match status {
            Status::Refused(error) | Status::Failed(error) => Some(error.detail.as_str()),
            _ => None,
        };
        json::object([("status", text(Some(status.name()))), ("code", text(status.code())), ("message", text(detail))])
    });
    Some(json::object([
        ("of", Value::Int(rollback.of as i64)),
        ("landed", Value::Int(rollback.landed as i64)),
        ("stop", stop),
    ]))
}

/// The layer's head digest (KN0.2): the pose digest its revision names with Jumble on, the labels' with Jumble off.
pub(super) fn head_digest(layer: &CommandLayer<JournalStore>) -> String {
    match layer.jumbled() {
        Some(_) => layer.revision().digest.clone(),
        None => layer.snapshot().digest().to_owned(),
    }
}

/// A new session's layer at the solved state, with the twist menu pinned, and what it was made with.
struct Begun {
    layer: Box<CommandLayer<JournalStore>>,
    exact: Arc<Exact>,
    record: Value,
    pin: MenuPin,
    secret: Secret,
}

impl Begun {
    fn new(
        kernel: &Arc<Kernel>,
        exact: impl FnOnce() -> Result<Arc<Exact>, String>,
        folder: &Path,
        menu_file: &Path,
        gate: &overlay::Gate,
        session: &str,
        store: impl FnOnce() -> Result<JournalStore, c600_command::Error>,
    ) -> Result<Begun, String> {
        let Pinned { exact, record, menu, pin } = Pinned::read(exact, menu_file, gate)?;
        let secret = secret(folder)?;
        let store = store().map_err(|error| format!("the journal: {error:?}"))?;
        let (solved, none) = (kernel.solved(), ProtectedSet::none());
        let table = Table::h08();
        let mut layer =
            Box::new(CommandLayer::new(kernel.clone(), table, secret.clone(), store, session, solved, none));
        recovered(&layer)?;
        layer.pin_menu(exact.clone(), menu).map_err(|error| format!("the menu pin: {error:?}"))?;
        Ok(Begun { layer, exact, record, pin, secret })
    }
}

/// Refuses the layer of a new session that did not start or did not read whole. [`Turns::resume`] opens
/// an older session with such a journal: its reads go on in read-only recovery, and it commits nothing (ONE.70).
fn recovered(layer: &CommandLayer<JournalStore>) -> Result<(), String> {
    layer.recovery().map_or(Ok(()), |error| Err(format!("the journal: {}: {}", error.code, error.detail)))
}

/// `jumble.on` at the head, naming the layer's revision: the entry from the solved witness.
fn enter(shell: &mut Shell, layer: &mut CommandLayer<JournalStore>, held: &Held) -> Result<(), String> {
    let args = json::object([("revision", layer.revision().to_json())]);
    let receipt = held
        .invoke(shell, layer, JUMBLE_ON_ROW, args)
        .map_err(|error| format!("`{JUMBLE_ON_ROW}` was not sent: {}: {}", error.code, error.detail))?;
    match &receipt.status {
        Status::Committed(_) if layer.jumbled().is_some() => Ok(()),
        Status::Refused(error) | Status::Failed(error) => {
            Err(format!("`{JUMBLE_ON_ROW}` did not commit: {}: {}", error.code, error.detail))
        }
        status => Err(format!("`{JUMBLE_ON_ROW}` did not commit: the layer answered {}", status.name())),
    }
}

/// How many of the most asked rows a commit reads ahead ([`Turns::read_ahead`]): the twist keys' and the cut slice's.
const READ_AHEAD: usize = 8;

/// The head a twist row is read at: its revision and the protected orbits, on which a row depends besides
/// `(cap, item)`.
type RowHead = (Revision, Vec<usize>);

/// SF (27 Nov 2026): [`Turns::twist_transform`]'s rows at one head, by `(cap, item)`. A row is a function of the head's
/// poses, its protected orbits and `(cap, item)`, so a kept row is the row a fresh read gives. The admissibility check
/// in a row's `State::apply` costs 7-12 ms, and the shell asks twice per twist on its frame thread.
#[derive(Default)]
struct Rows {
    head: Option<RowHead>,
    rows: HashMap<(u32, u64), Option<TransformInput>>,
}

impl Rows {
    fn get(&self, head: &RowHead, key: (u32, u64)) -> Option<Option<TransformInput>> {
        if self.head.as_ref() == Some(head) {
            self.rows.get(&key).cloned()
        } else {
            None
        }
    }

    /// Starts `head` as the kept head, unless it is already.
    fn start(&mut self, head: &RowHead) {
        if self.head.as_ref() != Some(head) {
            self.head = Some(head.clone());
            self.rows.clear();
        }
    }
}

fn kept(rows: &Mutex<Rows>) -> MutexGuard<'_, Rows> {
    rows.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// `args` with each revision that they name brought up to the count of workspace records, where nothing else of it changed.
/// A pane that the solver moves is such a record (K2), and a word that the window read or showed before it is still the
/// word of this state: the layer compares every other field, and a commit's poses, orbits and shown preview besides.
fn standing(layer: &CommandLayer<JournalStore>, row: &str, mut args: Value) -> Value {
    let now = layer.revision().to_json();
    let named = layer.table().row(row).map(|row| &row.arguments);
    if let (Some(named), Value::Object(fields)) = (named, &mut args) {
        for (_, value) in
            fields.iter_mut().filter(|(name, _)| named.get(*name).is_some_and(|ty| ty == "RevisionRef"))
        {
            let mut then = value.clone();
            if let (Value::Object(then), Some(count)) = (&mut then, now.get("workspace")) {
                then.insert("workspace".to_owned(), count.clone());
            }
            if then == now {
                *value = then;
            }
        }
    }
    args
}

/// The absolute menu arguments of item `item` at cap `cap` at `revision`: the one builder the fixture's letters, a
/// read-only preview, its explicit commit and the twist rows (read on the frame thread or ahead) all use.
pub(crate) fn menu_letter(pin: &MenuPin, item: u64) -> Value {
    let text = |s: &str| Value::String(s.to_owned());
    let request = String::from_utf8_lossy(&menu_request(&pin.set, &pin.order, item)).into_owned();
    json::object([
        ("request", Value::String(request)),
        ("operation", json::object([("kind", text("menu_direct"))])),
        ("menu", json::object([("set", text(&pin.set)), ("order", text(&pin.order))])),
    ])
}

/// `args` with a menu item's number written out as the binding that the row takes: `letter` of Jumble's turn, `rotation` of
/// a turn without it, made at once or written to the draft (K2, the ring of turns). The answer says whether it was Jumble's.
fn expand_menu_turn(pin: &MenuPin, row: &str, mut args: Value) -> (Value, bool) {
    let field = match row {
        JUMBLE_TWIST_ROW => "letter",
        TWIST_ROW | APPEND_ROW => "rotation",
        // The turns of a row of steps with Jumble on. The preview's answer has the word's own call with the letters written out.
        crate::programs::PREVIEW_ROW => {
            if let Value::Object(ref mut fields) = args {
                if let Some(draft) = fields.remove("draft") {
                    fields.insert("draft".to_owned(), expand_letters(pin, draft));
                }
            }
            return (args, false);
        }
        _ => return (args, false),
    };
    if let Value::Object(ref mut fields) = args {
        if let Some(item) = fields.get(field).and_then(Value::as_i64).and_then(|n| u64::try_from(n).ok()) {
            fields.insert(field.to_owned(), menu_letter(pin, item));
            return (args, row == JUMBLE_TWIST_ROW);
        }
    }
    (args, false)
}

/// A word's `letters` with each menu item's number written out. What is no number, and a word without letters, stays.
fn expand_letters(pin: &MenuPin, mut word: Value) -> Value {
    let Value::Object(ref mut fields) = word else { return word };
    let Some(Value::Array(letters)) = fields.get_mut("letters") else { return word };
    for turn in letters {
        if let Value::Object(turn) = turn {
            if let Some(item) = turn.get("letter").and_then(Value::as_i64).and_then(|n| u64::try_from(n).ok()) {
                turn.insert("letter".to_owned(), menu_letter(pin, item));
            }
        }
    }
    word
}

fn menu_args(pin: &MenuPin, cap: u32, item: u64, revision: Value) -> Value {
    json::object([("cap", Value::Int(i64::from(cap))), ("letter", menu_letter(pin, item)), ("revision", revision)])
}

/// The certified transform row of item `item` of `menu` at cap `cap` on `state`, a copy of the head's poses at
/// `revision` ([`Turns::twist_transform`]).
#[allow(clippy::too_many_arguments)]
fn twist_row(
    exact: &Exact,
    menu: &Menu,
    pin: &MenuPin,
    field: &str,
    revision: Value,
    mut state: State,
    protect: &[u32],
    (cap, item): (u32, u64),
) -> Result<Option<TransformInput>, String> {
    let args = menu_args(pin, cap, item, revision);
    let resolution = rotation::resolve(exact, Some(menu), &binding(&args, field)?)
        .map_err(|refusal| format!("the letter [{cap}, {item}] does not resolve: {refusal:?}"))?;
    // Review finding B18-02: the pieces that the closed locks hold are pose-protected, as the command layer judges a pose
    // move (`Locks::held`, read only: a centre piece is in no orbit and is never held). For one twist Net and Strict agree (KN2.7): the word's only letter changes a protected piece's
    // pose exactly when its end pose differs from the base's, which is `State::apply`'s test.
    let outcome = state
        .apply(exact, &resolution.twist, None, protect)
        .map_err(|error| format!("the jumbling engine failed: {error:?}"))?;
    certified_transform(&outcome, &resolution.twist, (0, 0)).map_err(|missing| format!("{missing:?}"))
}

impl Turns {
    /// A new session of `puzzle` in `folder` (created if missing; it must hold nothing yet) at the solved state, with
    /// the twist menu of the record file `menu_file` (an object whose `menu` field is the record) pinned in the layer
    /// and, by its two digests, in the router. With Jumble on the session commits `jumble.on` at once, which must
    /// commit.
    pub fn open(
        kernel: Arc<Kernel>,
        assets: &Path,
        folder: &Path,
        menu_file: &Path,
        puzzle: Puzzle,
    ) -> Result<Turns, String> {
        Turns::open_with(kernel, || load_exact(assets), folder, menu_file, puzzle)
    }

    /// [`Turns::open`] with the exact model that `exact` gives, called where [`Turns::open`] loads it.
    pub fn open_with(
        kernel: Arc<Kernel>,
        exact: impl FnOnce() -> Result<Arc<Exact>, String>,
        folder: &Path,
        menu_file: &Path,
        puzzle: Puzzle,
    ) -> Result<Turns, String> {
        let gate = overlay::checkout_gate().map_err(|refusal| refusal.to_string())?;
        let opening =
            Opening { kernel, exact: Box::new(exact), folder, menu_file, overlay: None, gate: &gate, disk: None };
        Turns::create(opening, puzzle)
    }

    /// A new session of `puzzle` ([`Turns::open`]) from `opening`, whose folder must hold nothing yet. It is built beside
    /// its folder, published in one step and then opened as every other one. A failure before that step takes back what
    /// was made; after it the error says that the session is there.
    pub fn create(mut opening: Opening<'_>, puzzle: Puzzle) -> Result<Turns, String> {
        let session = lifecycle::id().map_err(|(_, reason)| reason)?;
        if let Some(disk) = opening.disk.take() {
            return Turns::create_on(opening, puzzle, disk, &session, None);
        }
        own_gate(opening.gate, opening.overlay)?;
        let place = |error: String| format!("the session folder: {error}");
        let fresh = Fresh::start(opening.folder, crate::research::SOLVE)
            .map_err(|error| place(c600_session::fresh::said(&error)))?;
        let Opening { kernel, exact, folder, menu_file, overlay, gate, .. } = opening;
        let begun = Begun::new(&kernel, exact, folder, menu_file, gate, &session, || JournalStore::fresh(&fresh));
        let held = Held::default();
        let begun = begun.and_then(|mut begun| {
            if puzzle == Puzzle::JumbleOn {
                enter(&mut Shell::new(begun.secret, "shell"), &mut begun.layer, &held)?;
            }
            // The layer and its disk go here.
            Ok((begun.exact, begun.pin))
        });
        let (exact, pin) = match begun {
            Ok(begun) => begun,
            Err(why) => return Err(fresh.fail(why)),
        };
        let built = fresh.publish(|| Ok(())).map_err(|error| match error {
            NotOpen::Refused(why) => place(why),
            stands => stands.to_string(),
        })?;
        held.stand(folder);
        let mut disk = built.open().map_err(|error| error.to_string())?;
        let open = || {
            crate::research::check_solving(&mut disk)?;
            let pinned = Pinned::read(move || Ok(exact), menu_file, gate)?;
            if (&pinned.pin.set, &pinned.pin.order) != (&pin.set, &pin.order) {
                return Err("the twist menu file changed".to_owned());
            }
            let store = || JournalStore::open(Box::new(disk));
            let turns = Turns::resume_pinned(&kernel, folder, overlay, gate, pinned, store, None)?;
            recovered(turns.layer.as_deref().ok_or("the session is closed")?)?;
            Ok(turns)
        };
        let mut turns = open().map_err(|why| built.not_open(why).to_string())?;
        turns.opened = Some(0);
        Ok(turns)
    }

    /// [`Turns::create`] on the caller's own disk, which holds nothing yet, as the session `session`. A session's name is
    /// drawn at random, so that no two share one. Only the start state of a solver run is named by its maker, who also gives
    /// the `clock` that its notes read: it has to come out the same twice.
    pub fn create_on(
        opening: Opening<'_>,
        puzzle: Puzzle,
        disk: Box<dyn Disk>,
        session: &str,
        clock: Option<fn() -> SystemTime>,
    ) -> Result<Turns, String> {
        own_gate(opening.gate, opening.overlay)?;
        admitted(opening.folder)?;
        let Opening { kernel, exact, folder, menu_file, overlay, gate, .. } = opening;
        let Begun { mut layer, exact, record, pin, secret } =
            Begun::new(&kernel, exact, folder, menu_file, gate, session, || JournalStore::create(disk))?;
        if let Some(clock) = clock {
            layer.set_wall_clock(clock);
        }
        let specs = session_specs(overlay, puzzle)?;
        let place = SessionPlace { kernel: &kernel, exact: &exact, folder, puzzle, reopened: false, pending: false };
        let mut turns = Turns::with(&place, gate.clone(), layer, record, pin, specs, secret)?;
        turns.opened = Some(0);
        if puzzle == Puzzle::JumbleOn {
            let layer = turns.layer.as_deref_mut().ok_or("the session is closed")?;
            enter(&mut turns.shell, layer, &Held::default())?;
            turns.at = layer.position();
        }
        Ok(turns)
    }

    /// The existing session that `fixture` describes, reopened in `folder` (a fresh copy of the fixture's session
    /// folder) with the twist menu of `menu_file` pinned as [`Turns::open`] pins it. The reopened session must be in
    /// the fixture's puzzle and its head's digest must be the fixture's; the fixture's committed presses become this
    /// session's first presses.
    pub fn reopen(
        kernel: Arc<Kernel>,
        assets: &Path,
        folder: &Path,
        menu_file: &Path,
        fixture: &Fixture,
    ) -> Result<Turns, String> {
        Turns::reopen_with(kernel, || load_exact(assets), folder, menu_file, fixture)
    }

    /// [`Turns::reopen`] with the exact model that `exact` gives, called where [`Turns::reopen`] loads it.
    pub fn reopen_with(
        kernel: Arc<Kernel>,
        exact: impl FnOnce() -> Result<Arc<Exact>, String>,
        folder: &Path,
        menu_file: &Path,
        fixture: &Fixture,
    ) -> Result<Turns, String> {
        let gate = overlay::checkout_gate().map_err(|refusal| refusal.to_string())?;
        let opening =
            Opening { kernel, exact: Box::new(exact), folder, menu_file, overlay: None, gate: &gate, disk: None };
        Turns::fixed(Turns::resume(opening)?, fixture)
    }

    /// `turns` as the session of `fixture`: in its puzzle, at its head, and under the strict control, which its committed
    /// presses begin.
    pub(crate) fn fixed(mut turns: Turns, fixture: &Fixture) -> Result<Turns, String> {
        if turns.puzzle != fixture.puzzle {
            return Err(format!("the reopened session is not in the fixture's puzzle, {}", fixture.puzzle.name()));
        }
        let digest = &turns.at.revision.digest;
        if *digest != fixture.digest {
            return Err(format!("the reopened session's state {digest} is not the fixture's {}", fixture.digest));
        }
        turns.control = Control::Strict;
        turns.opened = Some(fixture.committed.len());
        turns.committed = fixture.committed.clone();
        Ok(turns)
    }

    /// The session whose journal `opening`'s folder holds, at its newest head and in the puzzle that head is in. Its
    /// twists before now are not known here, so its close is checked in the journal form.
    pub fn resume(opening: Opening<'_>) -> Result<Turns, String> {
        Self::resume_from(opening, None)
    }

    /// [`Turns::resume`] of an opening that may still be refused, until [`Turns::settle_in`]: `pending` is its disk, and
    /// what is asked along the replay ([`CommandLayer::open_with_menu_while`]).
    pub(super) fn resume_from(
        opening: Opening<'_>,
        pending: Option<(c600_session::command_store::PendingOpen, GoesOn<'_>)>,
    ) -> Result<Turns, String> {
        let Opening { kernel, exact, folder, menu_file, overlay, gate, disk } = opening;
        own_gate(gate, overlay)?;
        if !folder.is_dir() {
            return Err("the session folder does not exist; a reopen needs the session's folder".to_owned());
        }
        let pinned = Pinned::read(exact, menu_file, gate)?;
        let disk = match pending {
            Some(_) => None,
            None => {
                let mut disk = disk_of(disk, folder)?;
                crate::research::check_solving(disk.as_mut())?;
                Some(disk)
            }
        };
        let (pending, goes_on) = pending.unzip();
        let store = || match (pending, disk) {
            (Some(pending), _) => JournalStore::open_pending(pending),
            (None, Some(disk)) => JournalStore::open(disk),
            (None, None) => Err(c600_command::Error::new(c600_session::code::UNKNOWN_SESSION, "no disk")),
        };
        Turns::resume_pinned(&kernel, folder, overlay, gate, pinned, store, goes_on)
    }

    fn resume_pinned(
        kernel: &Arc<Kernel>,
        folder: &Path,
        overlay: Option<&overlay::Overlay>,
        gate: &overlay::Gate,
        Pinned { exact, record, menu, pin }: Pinned,
        store: impl FnOnce() -> Result<JournalStore, c600_command::Error>,
        goes_on: Option<GoesOn<'_>>,
    ) -> Result<Turns, String> {
        let pending = goes_on.is_some();
        let mut always = |_, _| true;
        let goes_on = goes_on.unwrap_or(&mut always);
        let secret = secret(folder)?;
        let store = store().map_err(|error| format!("the journal: {error:?}"))?;
        let (table, context) = (Table::h08(), exact.clone());
        let layer =
            CommandLayer::open_with_menu_while(kernel.clone(), table, secret.clone(), store, context, menu, goes_on)
                .map(Box::new)
                .map_err(|error| format!("the reopen: {error:?}"))?;
        let puzzle = if layer.jumbled().is_some() { Puzzle::JumbleOn } else { Puzzle::JumbleOff };
        let specs = session_specs(overlay, puzzle)?;
        let place = SessionPlace { kernel, exact: &exact, folder, puzzle, reopened: true, pending };
        Turns::with(&place, gate.clone(), layer, record, pin, specs, secret)
    }

    /// The kernel check proof that this session was constructed with.
    pub fn gate(&self) -> &overlay::Gate {
        &self.gate
    }

    /// The session over an opened layer, with the services installed ([`services::install`]). The layer is boxed where it
    /// is made: it is large, and a session opens on the window's first thread, whose stack is 1 MiB.
    fn with(
        place: &SessionPlace<'_>,
        gate: overlay::Gate,
        mut layer: Box<CommandLayer<JournalStore>>,
        record: Value,
        pin: MenuPin,
        specs: Vec<BindingSpec>,
        secret: Secret,
    ) -> Result<Turns, String> {
        let router = router(&specs, &pin)?;
        // One key map: the shell's palette names the keys the router binds (LP4-8).
        let mut shell = Shell::new(secret, "shell");
        shell.apply_keymap(router.keymap().clone());
        let services =
            Refusal::optional(services::install(&mut layer, place)).map_err(|refusal| refusal.to_string())?;
        // The runs' blocks go to the reader that the session's layer admits words with.
        let programs = Programs::over(services.as_ref().and_then(Services::reader));
        let at = layer.position();
        let mut solve = Solve::of(place.folder, at.order);
        if !place.pending {
            solve.opened(&layer);
        }
        Ok(Turns {
            kernel: place.kernel.clone(),
            exact: place.exact.clone(),
            puzzle: place.puzzle,
            gate,
            record,
            folder: place.folder.to_path_buf(),
            solve,
            at,
            layer: Some(layer),
            shell,
            router,
            pin,
            specs,
            grip: None,
            menu: None,
            rows: Arc::default(),
            asked: HashMap::new(),
            committed: Vec::new(),
            refused: 0,
            others: 0,
            control: Control::Journal,
            opened: None,
            open: Vec::new(),
            played: 0,
            no_undo: None,
            reported: None,
            pressed: None,
            steps: None,
            services: services.unwrap_or_default(),
            programs,
            counts: Counts::default(),
            computing: Box::default(),
            scrambling: Box::default(),
            reads: Box::default(),
        })
    }

    pub(super) fn folder(&self) -> &Path {
        &self.folder
    }

    /// Gives a session that was opened as pending what belongs to its place and to the moment that it is taken over: its
    /// documents, in `folder`, and the keys as `overlay` has them now, or as `theirs` of a practice copy gives them. Such a
    /// `copy` has files of its own too.
    pub(super) fn settle_in(
        &mut self,
        folder: &Path,
        overlay: &overlay::Overlay,
        theirs: Option<&overlay::practice::Theirs>,
        copy: bool,
    ) -> Result<(), String> {
        own_gate(&self.gate, Some(overlay))?;
        self.rebind(specs_with(Some(overlay), theirs, self.puzzle)?)?;
        let layer = self.layer.as_deref_mut().ok_or("the session is closed")?;
        services::keep_documents(&mut self.services, layer, &self.kernel, folder, copy);
        self.folder = folder.to_path_buf();
        Ok(())
    }

    /// Whether the solver stood after the action `order` before the start of this practice copy.
    pub(super) fn is_before_the_practice(&self, order: u64) -> bool {
        self.layer.as_deref().is_some_and(|layer| layer.is_before_the_practice(order))
    }

    pub(super) fn layer(&mut self) -> Result<&mut CommandLayer<JournalStore>, String> {
        self.layer.as_deref_mut().ok_or_else(|| "the session is closed".to_owned())
    }

    /// The session's puzzle.
    pub fn puzzle(&self) -> Puzzle {
        self.puzzle
    }

    /// The identity of the session's pinned twist menu.
    pub fn menu_set(&self) -> &str {
        &self.pin.set
    }

    /// Routes one key-down, `chord` in c600-input's form (`Shift+KeyJ`); `repeat` is the platform's auto-repeat flag.
    pub fn key_down(&mut self, chord: &str, repeat: bool) -> Result<Press, String> {
        let place = (*self.router.focus() == Focus::Text).then_some(Place::Field);
        self.key_down_as(chord, repeat, None, Pressed { place, ..Pressed::default() })
    }

    /// Where the next turn goes ([`Shell::route`]), whichever command or job changed the solve since the last key.
    pub(crate) fn route(&mut self) -> Route {
        if let Some(layer) = self.layer.as_deref() {
            self.shell.follow(layer);
        }
        self.shell.route()
    }

    /// [`Turns::key_down`] of a key that the window handed over with `pressed`, posted as `ticket` or not. The classes
    /// that act in the key's place are the key map's (`KeyMap::resolve_at`): the router routes the global map, a key
    /// that the editor's own class binds goes to the shell, and a key that a panel's list binds stays with the window,
    /// which holds the list. The press finds the presented preview only when it is the one that it saw, and a turning key
    /// turns only where the window showed that it would ([`Route::takes`]). A key that the
    /// window held back is routed by the focus of its press, although the focus has moved since ([`Router::key_at`]).
    pub(crate) fn key_down_as(
        &mut self,
        text: &str,
        repeat: bool,
        ticket: Option<u64>,
        pressed: Pressed,
    ) -> Result<Press, String> {
        self.sync_mode()?;
        let route = self.route();
        let chord = Chord::parse(text).ok_or_else(|| format!("`{text}` is not a chord"))?;
        let layer = self.layer.as_deref_mut().ok_or("the session is closed")?;
        let previous = layer.revision().clone();
        let place = pressed.place;
        let bound = match self.shell.keymap().resolve_at(place, &[chord], route.destination, layer.table()) {
            (RoutingClass::List, Resolution::Bound(_)) => return Ok(Press::None),
            (RoutingClass::Text, Resolution::Bound(binding)) => Some(binding.clone()),
            _ => None,
        };
        // The router says what the key does, the services whether a document's row may be sent (`Services::key`), and the
        // host whether a step may be undone by it.
        let (services, no_undo, mut stale) = (&self.services, &mut self.no_undo, None);
        let mut admits = |binding: &c600_input::Binding| {
            route.takes(binding, pressed.route)?;
            let asked = if binding.command == "session.undo" { no_undo.take() } else { None };
            asked.map_or_else(|| services.key(&binding.command, &binding.args), Err).map_err(|why| {
                stale = Some(why.clone());
                LayerError::new(code::REVISION_CHANGED, why)
            })
        };
        let then = router_focus(place.is_some_and(Place::takes_text));
        // The router holds a key of the editor's own class as the field's, so that no repeat reaches the global map.
        let held = repeat || self.router.held().contains(&chord.key);
        let event = KeyEvent::Down { chord, repeat, text: bound.as_ref().map(|_| ' ') };
        let router = &mut self.router;
        let sent =
            self.shell.seeing(pressed.preview, |shell| match router.key_at(then, shell, layer, event, &mut admits) {
                Routed::Dispatched(dispatch) => {
                    Some((dispatch.invocation.row, dispatch.invocation.args, Ok(dispatch.receipt)))
                }
                Routed::Refused { row, error } => Some((row, Value::Null, Err(error))),
                Routed::Text => {
                    let binding = bound.as_ref()?;
                    let press = match shell.resolve_press(layer, text, held, pressed) {
                        Ok(press) => admits(binding).map(|()| press),
                        Err(error) => Err(error),
                    };
                    match press {
                        Ok(press) => {
                            let (row, args) = press?;
                            let answer = shell.invoke(layer, &row, args.clone());
                            Some((row, args, answer))
                        }
                        Err(error) => Some((binding.command.clone(), Value::Null, Err(error))),
                    }
                }
                _ => None,
            });
        if let Some(why) = stale {
            return Err(why);
        }
        let Some((row, args, answer)) = sent else {
            let moved = self.reconcile(None);
            self.sync_mode()?;
            return Ok(if moved { Press::Other } else { Press::None });
        };
        let twist = row == self.puzzle.twist_row();
        let committed = matches!(&answer, Ok(receipt) if matches!(receipt.status, Status::Committed(_)));
        let input = Some(KeyInput { chord: text.to_owned(), repeat, ticket });
        let work = self.solve.dispatch(answer.as_ref().ok().map(|receipt| &*receipt.command));
        let moved = self.reconcile(Some(Sent { source: Source::Key, input, row, args, answer, work }));
        self.sync_mode()?;
        Ok(match (twist, committed) {
            (true, true) => {
                self.read_ahead(&previous);
                Press::Committed
            }
            (true, false) => {
                self.refused += 1;
                Press::Refused
            }
            _ if moved => Press::Other,
            _ => Press::None,
        })
    }

    /// The one reconciliation (K2 P1): compares the session's position with the one before, and gives every command that
    /// ended since its [`Step`]. In order: the command just sent, unless its job goes on, the steps that playbacks
    /// dispatched, the commands whose jobs ended, and a change that none of them explains. The last step that moved the
    /// mechanical state carries the head the display adopts. Whether that state moved is the answer.
    fn reconcile(&mut self, sent: Option<Sent>) -> bool {
        let Some(layer) = self.layer.as_deref() else { return false };
        let now = layer.position();
        let start = std::mem::replace(&mut self.at, now.clone());
        let played: Vec<_> = layer.played().iter().filter(|child| child.number > self.played).cloned().collect();
        let mut at = start.clone();
        let mut steps = Vec::new();
        if let Some(Sent { source, input, row, args, answer, work }) = sent {
            let after = played.first().map_or(&now, |child| &child.before).clone();
            let command = answer.as_ref().ok().map(|receipt| &*receipt.command);
            work.route(input.as_ref(), self.pressed.take(), &row, &args, command);
            let paused = work.paused(layer, &at, &after);
            work.refusal(answer.as_ref(), paused.as_ref().unwrap_or(&at), &after);
            let told = work.id();
            let work = self.solve.answer(layer, work, answer.as_ref().ok(), paused.as_ref(), after.order);
            match answer {
                Ok(receipt) if goes_on(&receipt) => {
                    let Receipt { command, request, job, .. } = receipt;
                    let made = at.revision.clone();
                    self.services.admit(&row, &args);
                    self.open.push(Open { source, input, command, request, row, args, job, made, work });
                }
                answer => {
                    let document = self.services.concerned(layer, &row, &args, &answer);
                    self.solve.saved(told, &row, &answer, document.as_ref());
                    self.keep_texts(&row, &answer, document.as_ref());
                    let mut step = Step::of(source, row, args, &answer, at, after.clone());
                    step.document = document;
                    step.input = input;
                    step.rollback = step.command.as_deref().and_then(|command| rollback(layer, command));
                    step.result = answer.as_ref().ok().and_then(|receipt| taken(layer, receipt));
                    steps.push(step);
                    at = after;
                }
            }
        }
        for child in played {
            self.played = child.number;
            let work = self.solve.dispatch(Some(&child.command));
            let Some(receipt) = layer.outcome(&child.command, &child.request) else { continue };
            let paused = work.paused(layer, &child.before, &child.after);
            let work = self.solve.answer(layer, work, Some(&receipt), paused.as_ref(), child.after.order);
            if goes_on(&receipt) {
                let Receipt { command, request, job, .. } = receipt;
                let (source, made) = (Source::Playback, child.before.revision.clone());
                let (row, args) = (child.row, child.args);
                self.services.admit(&row, &args);
                self.open.push(Open { source, input: None, command, request, row, args, job, made, work });
            } else {
                at = child.after.clone();
                let answer = Ok(receipt);
                let document = self.services.concerned(layer, &child.row, &child.args, &answer);
                self.keep_texts(&child.row, &answer, document.as_ref());
                let step = Step::of(Source::Playback, child.row, child.args, &answer, child.before, child.after);
                steps.push(Step { document, ..step });
            }
        }
        let mut jobs = std::mem::take(&mut self.open).into_iter();
        while let Some(mut open) = jobs.next() {
            let receipt = layer.outcome(&open.command, &open.request).unwrap_or_else(|| Receipt {
                command: open.command.clone(),
                request: open.request.clone(),
                job: open.job,
                status: Status::UnknownOutcome,
            });
            if goes_on(&receipt) {
                self.open.push(open);
                continue;
            }
            // The one change that no other command explains is this job's own, such as a workspace row's completion.
            let ended = matches!(receipt.status, Status::Committed(_) | Status::Completed(_));
            let after = if ended { now.clone() } else { at.clone() };
            // Keep unexplained changes visible, but a sibling's durable receipt owns its change.
            if open.work.is_told() && matches!(receipt.status, Status::Refused(_) | Status::Failed(_)) {
                let sibling = at != now && jobs.as_slice().iter().any(|j| {
                    layer.outcome(&j.command, &j.request).is_some_and(|r| match r.status {
                        Status::Committed(_) => true,
                        Status::Completed(c) => c.kind == c600_command::receipt::CompletionKind::Workspace,
                        _ => false,
                    })
                });
                open.work.refusal(Ok(&receipt), &at, if sibling { &after } else { &now });
            }
            self.solve.preview(layer, open.job);
            self.solve.found(layer, &open.work, open.job, &open.row, &receipt);
            let _ = self.solve.answer(layer, std::mem::take(&mut open.work), Some(&receipt), None, now.order);
            let result = typed(layer, &open, &receipt.status, self.reported.as_ref());
            steps.push(open.step(receipt, result, std::mem::replace(&mut at, after.clone()), after));
        }
        self.reported = None;
        self.solve.stands(now.order);
        if at != now {
            steps.push(Step::session(Some(at), now.clone()));
        }
        for step in &steps {
            if step.twisted() {
                self.committed.push(step.args.clone());
            } else if step.moved() {
                self.others += 1;
            }
        }
        if self.steps.is_some() {
            if let Some(step) = steps.iter_mut().rev().find(|step| step.moved()) {
                step.head = self.head().ok();
            }
            self.steps.as_mut().expect("a host follows").append(&mut steps);
        }
        moved(&start.revision, &now.revision)
    }

    /// Tells the host of a script that a completed row opened, saved, kept with the session or closed.
    fn keep_texts(&self, row: &str, answer: &Result<Receipt, LayerError>, document: Option<&Value>) {
        if let (Ok(Receipt { status: Status::Completed(_), .. }), Some(document)) = (answer, document) {
            self.programs.bench().kept(row, document, &self.services);
        }
    }

    /// The session begins in the host that holds `bench`, with its texts as `whose` says.
    pub(crate) fn begin(&mut self, bench: &programs::Bench, whose: programs::Whose) {
        self.follow();
        self.programs.begin(bench, &self.folder, whose);
        self.services.use_modules(bench.modules());
        bench.came_back(&self.services.scripts());
        self.services.keep_texts(Pace::default());
    }

    /// Tells the host of the unsaved scripts that were written since while the session goes on.
    fn note_written(&self) {
        let written = self.services.written();
        if !written.is_empty() {
            self.programs.bench().written(&written);
        }
    }

    /// The host has this session from now on: its services are whole ([`services::accept`]), and its steps are kept for the
    /// host, which takes them with [`Turns::take_steps`].
    pub(crate) fn follow(&mut self) {
        if let Some(layer) = self.layer.as_deref_mut() {
            services::accept(&mut self.services, layer);
        }
        self.solve.open(self.at.revision.epoch);
        self.solve.drafts(&self.services, false);
        self.steps.get_or_insert_default();
    }

    /// The steps reconciled since the last call, in order; none until the host follows the session.
    pub(crate) fn take_steps(&mut self) -> Vec<Step> {
        self.steps.as_mut().map(std::mem::take).unwrap_or_default()
    }

    /// The position the last reconciliation ended at.
    pub(crate) fn position(&self) -> &Position {
        &self.at
    }

    /// The layer's live jobs (`CommandLayer::live_jobs`).
    pub(crate) fn live_jobs(&self) -> Vec<JobRow> {
        let jobs = self.layer.as_deref().map(CommandLayer::live_jobs).unwrap_or_default();
        let copied = |row: &str| self.services.backup.progress().filter(|_| row == BACKUP_ROW);
        jobs.into_iter()
            .map(|job| JobRow {
                owner: M6H_JOB_SESSION,
                job: job.id,
                command: job.command,
                request: job.request,
                progress: job.progress.or_else(|| copied(&job.row)),
                row: Some(job.row),
                running: job.running,
            })
            .collect()
    }

    /// The session is about to close: the last steps, with every command whose job is still live cancelled. A document
    /// job ends as its worker says (`CommandLayer::end_document_jobs`): one that wrote its file has its own answer.
    pub(crate) fn end(&mut self) -> Vec<Step> {
        self.reconcile(None);
        let mut steps = self.take_steps();
        if let Some(layer) = self.layer.as_deref_mut() {
            layer.end_document_jobs();
        }
        self.solve.drafts(&self.services, true);
        self.services.end();
        self.note_written();
        self.reconcile(None);
        for mut step in self.take_steps() {
            if step.status == Some("cancelled") {
                closed(&mut step);
            }
            steps.push(step);
        }
        for mut open in std::mem::take(&mut self.open) {
            std::mem::take(&mut open.work).end(Fate::Cancelled);
            let receipt = Receipt {
                command: open.command.clone(),
                request: open.request.clone(),
                job: open.job,
                status: Status::Cancelled(c600_command::CancelReason::ByUser),
            };
            let mut step = open.step(receipt, None, self.at.clone(), self.at.clone());
            closed(&mut step);
            steps.push(step);
        }
        steps
    }

    /// Publish the mode and bindings together before the next input, including
    /// the next key in the same worker batch. Preserve custom chords and grips.
    fn sync_mode(&mut self) -> Result<(), String> {
        let puzzle = if self.at.revision.mode == c600_command::layer::JUMBLE_ON_MODE {
            Puzzle::JumbleOn
        } else {
            Puzzle::JumbleOff
        };
        if puzzle == self.puzzle {
            return Ok(());
        }
        let mut specs = self.specs.clone();
        for spec in specs.iter_mut().filter(|s| s.command == self.puzzle.twist_row()) {
            spec.command = puzzle.twist_row().to_owned();
            for (name, _) in &mut spec.args {
                if name == self.puzzle.binding_field() {
                    *name = puzzle.binding_field().to_owned();
                }
            }
            spec.args.retain(|(name, _)| name != "revision");
            if puzzle == Puzzle::JumbleOn {
                spec.args.push(("revision".to_owned(), Arg::Revision));
            }
        }
        self.rebind(specs)?;
        self.puzzle = puzzle;
        Ok(())
    }

    /// Binds the keys of `specs` in the one key map that the router and the shell share. A map that is refused changes
    /// nothing.
    pub fn rebind(&mut self, specs: Vec<BindingSpec>) -> Result<(), String> {
        self.router.apply(&specs, &DECLARED, LAYOUT).map_err(|findings| format!("the key map: {findings:?}"))?;
        self.shell.apply_keymap(self.router.keymap().clone());
        self.specs = specs;
        Ok(())
    }

    /// The bindings the session's keys have now.
    pub fn bindings(&self) -> &[BindingSpec] {
        &self.specs
    }

    /// Routes a key-up.
    pub fn key_up(&mut self, chord: &str) -> Result<(), String> {
        let chord = Chord::parse(chord).ok_or_else(|| format!("`{chord}` is not a chord"))?;
        let layer = self.layer.as_deref_mut().ok_or("the session is closed")?;
        self.router.key(&mut self.shell, layer, KeyEvent::Up(chord.key));
        Ok(())
    }

    /// The window lost the keyboard focus: the router releases its held keys.
    pub fn focus_lost(&mut self) -> Result<(), String> {
        let layer = self.layer.as_deref_mut().ok_or("the session is closed")?;
        self.router.key(&mut self.shell, layer, KeyEvent::FocusLost);
        Ok(())
    }

    /// The layer's retained state: with Jumble on, the one `jumble.on` entered from.
    pub fn state(&mut self) -> Result<Snapshot, String> {
        Ok(self.layer()?.snapshot().clone())
    }

    /// The layer's head: the labels with Jumble off, the jumbling engine's poses with Jumble on.
    pub fn head(&mut self) -> Result<Head, String> {
        let exact = self.exact.clone();
        let layer = self.layer()?;
        Ok(match layer.jumbled() {
            Some(jumbled) => Head::Jumbled(exact, jumbled.state().clone()),
            None => Head::Retained(layer.snapshot().clone()),
        })
    }

    /// The committed presses, a reopened fixture's first, and the refused ones.
    pub fn presses(&self) -> (u64, u64) {
        (self.committed.len() as u64, self.refused)
    }

    /// The arguments of every committed press, in order, a reopened fixture's first. Each entry is one engine
    /// revision: a menu twist's arguments, or a whole word's (`jumble.word.commit`, D02-01), whose `letters` the
    /// control replays in order.
    pub fn committed(&self) -> &[Value] {
        &self.committed
    }

    /// The command layer's revision (KN0.2's `RevisionRef`), as a row's `revision` argument names it.
    pub fn revision_ref(&self) -> Result<Value, String> {
        Ok(self.layer.as_deref().ok_or("the session is closed")?.revision().to_json())
    }

    fn build_grip(&self, cap: usize) -> Result<Grip, String> {
        let menu = self
            .layer
            .as_deref()
            .and_then(CommandLayer::jumbled)
            .and_then(|jumbled| jumbled.state().menu())
            .ok_or("Grip frames need Jumble")?;
        Grip::build(&self.exact, menu, cap)
    }

    /// Sets D02's grip and frame together. The default slot map and the journal are independent of this choice.
    pub fn set_grip(&mut self, cap: usize, frame: usize) -> Result<(), String> {
        let candidate =
            if self.grip.as_ref().is_some_and(|grip| grip.cap == cap) { None } else { Some(self.build_grip(cap)?) };
        let grip = candidate.as_ref().or(self.grip.as_ref()).expect("a grip candidate");
        let keys = &grip.at(frame)?.keys;
        if candidate.is_none() && grip.selected == frame {
            return Ok(());
        }
        let mut specs = self.specs.clone();
        for spec in specs.iter_mut().filter(|spec| spec.command == JUMBLE_TWIST_ROW) {
            let [ChordIntent::Physical(chord)] = spec.sequence.as_slice() else { continue };
            let chord = chord.to_string();
            if let Some(key) = keys.iter().find(|key| key.chord == chord) {
                for (name, arg) in &mut spec.args {
                    match name.as_str() {
                        "cap" if cap == CAP as usize && frame == 0 => *arg = Arg::GripCap,
                        "cap" => *arg = Arg::Fixed(Value::Int(cap as i64)),
                        "letter" => *arg = Arg::MenuItem(key.item),
                        _ => {}
                    }
                }
            }
        }
        self.rebind(specs).map_err(|_| "The grip key map was refused")?;
        if let Some(grip) = candidate {
            self.grip = Some(grip);
        }
        self.grip.as_mut().expect("a grip").selected = frame;
        Ok(())
    }

    /// The exact mapping and the press summary shared with the product shell.
    pub fn grip_report(&mut self) -> Result<Value, String> {
        let layer = self.layer.as_deref().ok_or("The session is closed")?;
        if self.grip.is_none() {
            let grip = self.build_grip(CAP as usize)?;
            grip.at(0)?;
            self.grip = Some(grip);
        }
        let grip = self.grip.as_ref().expect("a grip");
        let (committed, refused) = self.presses();
        Ok(json::object([
            ("cap", Value::Int(grip.cap as i64)),
            ("frame", Value::Int(grip.selected as i64)),
            ("frames", grip.frames_json()),
            ("committed", Value::Int(committed as i64)),
            ("refused", Value::Int(refused as i64)),
            ("last", self.committed.last().and_then(last_twist).unwrap_or(Value::Null)),
            ("state_digest", Value::String(head_digest(layer))),
        ]))
    }

    /// Commits item `item` of the pinned menu at cap `cap` as `jumble.twist.menu` through the shell's route
    /// ([`Turns::invoke`]), the arguments a twist key gives (the router's `menu_item` letter, the cap and the layer's
    /// revision) at any cap and item: a letter of a session fixture's word (ADR-D02 B5). It must commit; its
    /// arguments join the committed presses, so the control replays it. Jumble on only.
    pub fn twist_letter(&mut self, cap: u32, item: u64) -> Result<(), String> {
        let args = self.twist_args(cap, item)?;
        let receipt = self.invoke(JUMBLE_TWIST_ROW, args)?;
        match &receipt.status {
            Status::Committed(_) => Ok(()),
            Status::Refused(error) | Status::Failed(error) => {
                Err(format!("the letter [{cap}, {item}] did not commit: {}: {}", error.code, error.detail))
            }
            status => Err(format!("the letter [{cap}, {item}] did not commit: the layer answered {}", status.name())),
        }
    }

    /// The session's exact model and a read-only clone of the jumbled `Derived` value at the head, without
    /// mutating the layer, the state, or its caches.
    pub(crate) fn jumbled_snapshot(&self) -> Option<(Arc<Exact>, c600_jumble::levels::Derived)> {
        let derived = self.layer.as_deref()?.jumbled()?.clone();
        Some((Arc::clone(&self.exact), derived))
    }

    /// The live state's cache status `(groups_built, anchor_entries)`, for read-only verification in tests.
    #[doc(hidden)]
    pub fn jumbled_cache_state(&self) -> Option<(bool, usize)> {
        Some(self.layer.as_deref()?.jumbled()?.state().cache_state())
    }

    /// An exact release check of the selected menu letter at the current head, which a worker computes on a copy
    /// ([`crate::reads`]): its canonical text, or `None` while it is computed.
    pub(crate) fn release_check(&mut self, cap: u32, item: u64) -> Result<Option<String>, String> {
        self.slice(cap, item, Reads::check)?
    }

    /// The selected menu letter is let go at the current head ([`crate::reads::m6h_slice_release`]).
    pub(crate) fn let_go(&mut self, cap: u32, item: u64) -> Result<(), String> {
        self.slice(cap, item, Reads::let_go)
    }

    fn slice<T>(&mut self, cap: u32, item: u64, read: impl FnOnce(&mut Reads, Slice) -> T) -> Result<T, String> {
        let letter = binding(&self.twist_args(cap, item)?, "letter")?;
        let layer = self.layer.as_deref().ok_or("the session is closed")?;
        let jumbled = layer.jumbled().ok_or("a twist check needs Jumble on")?;
        let slice = Slice { exact: &self.exact, head: layer.revision(), state: jumbled.state(), letter, item };
        Ok(read(&mut self.reads, slice))
    }

    /// The newest letter that was let go is taken back before its check was handed out.
    pub(crate) fn take_back(&mut self) {
        self.reads.take_back();
    }

    /// What the lessons ask of the reads of this session: the newest turns that were let go and not checked with whether the
    /// last of them and the next one are of one seat, and the pairs that the newest repair list without a row had tried.
    pub(crate) fn lesson_reads(&self) -> (Option<(Unchecked, bool)>, Option<u64>) {
        let unchecked = self.reads.unchecked().map(|unchecked| {
            let (cap, then) = unchecked.then;
            let last = unchecked.items.last().copied();
            let menu = self.layer.as_deref().and_then(|layer| layer.jumbled()?.state().menu());
            let seated = menu.zip(last).is_some_and(|(menu, last)| one_seat(&self.exact, menu, [last, then]));
            let seated = seated && cap == unchecked.cap;
            (unchecked, seated)
        });
        (unchecked, self.reads.tried_in_vain())
    }

    /// ADR-D02 B18 (row J03): the certified transform row of item `item` of the pinned menu at cap `cap` at the head,
    /// without committing it: `c600_display::jumble::transform` of the outcome the jumbling engine gives that twist on
    /// a copy of the head's poses, the letter resolved as [`Turns::twist_letter`] sends it and as the control's replay
    /// resolves a press. `None` when the outcome is not admissible (blocked, uncertain, refused, or moving a piece that
    /// a closed lock holds, which the command layer refuses with `KN2:protection.piece_would_move`): no moving
    /// set is guessed. The row's endpoints are left 0. Jumble on only.
    /// SF (27 Nov 2026): rows are kept per head and `(cap, item)` ([`Rows`]) and read ahead after a commit
    /// ([`Turns::read_ahead`]); a kept row is the row this call reads.
    pub fn twist_transform(&mut self, cap: u32, item: u64) -> Result<Option<TransformInput>, String> {
        if self.puzzle != Puzzle::JumbleOn {
            return Err("a twist's transform needs the jumbled puzzle".to_owned());
        }
        *self.asked.entry((cap, item)).or_default() += 1;
        let menu = self.pinned_menu()?;
        let (head, state) = self.row_head()?;
        if let Some(row) = kept(&self.rows).get(&head, (cap, item)) {
            return Ok(row);
        }
        let protect = self.layer.as_deref().ok_or("the session is closed")?.locks().held(&self.exact, state);
        let field = self.puzzle.binding_field();
        let row =
            twist_row(&self.exact, &menu, &self.pin, field, head.0.to_json(), state.clone(), &protect, (cap, item))?;
        let mut rows = kept(&self.rows);
        rows.start(&head);
        rows.rows.insert((cap, item), row.clone());
        Ok(row)
    }

    /// K2: [`Turns::twist_transform`] in either puzzle, for a turn that the solver only points at. Without Jumble a turn moves
    /// what stands in its cap whatever stands there, so its row is the solved poses', whose piece at a place has the place's
    /// number, under the locks of now.
    pub(crate) fn turn_transform(&mut self, cap: u32, item: u64) -> Result<Option<TransformInput>, String> {
        if self.puzzle == Puzzle::JumbleOn {
            return self.twist_transform(cap, item);
        }
        let menu = self.pinned_menu()?;
        let layer = self.layer.as_deref().ok_or("the session is closed")?;
        let revision = layer.revision().to_json();
        let args = menu_args(&self.pin, cap, item, revision.clone());
        let word = rotation::resolve(&self.exact, Some(&menu), &binding(&args, "letter")?)
            .and_then(|resolution| rotation::retained_word(&self.exact, &resolution));
        // An item that has no word without Jumble cannot be pressed there, and only its row says what it would move.
        let protect = match word.ok().filter(|word| !word.is_empty()) {
            Some(word) if layer.lets_turn(&word).map_err(|error| format!("{}: {}", error.code, error.detail))? => {
                vec![]
            }
            Some(_) => return Ok(None),
            None => layer.held_places(),
        };
        let solved = State::new(Some(menu.clone()));
        twist_row(&self.exact, &menu, &self.pin, "letter", revision, solved, &protect, (cap, item))
    }

    /// [`Turns::twist_transform`]'s row read afresh at the head, past the kept rows and with a menu built again from
    /// the record: the check that a kept row, one read ahead included, is the row a fresh read gives.
    pub fn fresh_twist_transform(&mut self, cap: u32, item: u64) -> Result<Option<TransformInput>, String> {
        if self.puzzle != Puzzle::JumbleOn {
            return Err("a twist's transform needs the jumbled puzzle".to_owned());
        }
        let menu = menu(&self.exact, &self.record)?;
        let (head, state) = self.row_head()?;
        let protect = self.layer.as_deref().ok_or("the session is closed")?.locks().held(&self.exact, state);
        let field = self.puzzle.binding_field();
        twist_row(&self.exact, &menu, &self.pin, field, head.0.to_json(), state.clone(), &protect, (cap, item))
    }

    /// Whether the row `(cap, item)` is kept at the head (read by a call or ahead by the worker).
    pub fn twist_row_kept(&mut self, cap: u32, item: u64) -> bool {
        match self.row_head() {
            Ok((head, _)) => kept(&self.rows).get(&head, (cap, item)).is_some(),
            Err(_) => false,
        }
    }

    /// The head a twist row is read at. Copy its poses only when a row actually needs to be built.
    fn row_head(&self) -> Result<(RowHead, &State), String> {
        let layer = self.layer.as_deref().ok_or("the session is closed")?;
        let orbits = layer.locked_orbits().to_vec();
        let jumbled = layer.jumbled().ok_or_else(|| "the head has no poses".to_owned())?;
        Ok(((layer.revision().clone(), orbits), jumbled.state()))
    }

    /// After a commit, keep certified rows at the twisted cap and read the most asked missing rows ahead on a copy of
    /// the new head. The worker stops when the head moves on and never touches the session.
    fn read_ahead(&mut self, previous: &Revision) {
        if self.puzzle != Puzzle::JumbleOn || self.asked.is_empty() {
            return;
        }
        let (Ok(menu), Ok((head, state))) = (self.pinned_menu(), self.row_head()) else { return };
        let mut wanted: Vec<_> = self.asked.iter().map(|(&key, &count)| (count, key)).collect();
        wanted.sort_unstable_by(|a, b| b.cmp(a));
        let wanted = {
            let mut rows = kept(&self.rows);
            if rows.head.as_ref().is_some_and(|(revision, orbits)| revision == previous && *orbits == head.1) {
                // A legal twist fixes its cap's pole and rotates only the pieces inside its cut. No piece crosses
                // that cut, so the same menu row has the same plane, moving set and protection verdict at this head.
                let cap = self.committed.last().and_then(|args| args.get("cap")).and_then(Value::as_i64);
                rows.rows.retain(|&(at, _), row| Some(i64::from(at)) == cap && row.is_some());
                rows.head = Some(head.clone());
            } else {
                rows.start(&head);
            }
            wanted
                .into_iter()
                .take(READ_AHEAD)
                .map(|(_, key)| key)
                .filter(|key| !rows.rows.contains_key(key))
                .collect::<Vec<_>>()
        };
        if wanted.is_empty() {
            return;
        }
        let state = state.clone();
        let (rows, exact, pin) = (self.rows.clone(), self.exact.clone(), self.pin.clone());
        let (field, locks) = (self.puzzle.binding_field(), self.layer.as_deref().map(CommandLayer::locks));
        let worker = move || {
            let Some(locks) = locks else { return };
            let protect = locks.held(&exact, &state);
            for key in wanted {
                {
                    let current = kept(&rows);
                    if current.head.as_ref() != Some(&head) {
                        return;
                    }
                    if current.rows.contains_key(&key) {
                        continue;
                    }
                }
                let read = twist_row(&exact, &menu, &pin, field, head.0.to_json(), state.clone(), &protect, key);
                let Ok(row) = read else { continue };
                let mut current = kept(&rows);
                if current.head.as_ref() != Some(&head) {
                    return;
                }
                current.rows.entry(key).or_insert(row);
            }
        };
        let _ = std::thread::Builder::new().name("twist-rows".to_owned()).spawn(worker);
    }

    /// The session's pinned menu, shared: the command layer's pin, which the open built once from the record and every
    /// jumbled head carries (`State::menu_arc`), when its two digests are the router's pin; otherwise built once from the
    /// record. Kept for the session: building a menu (`Menu::from_record`) took 58-64 ms of a 66-72 ms
    /// [`Turns::twist_transform`], which the shell calls twice per twist (SF, 27 Nov 2026), and a shared menu also keeps
    /// its caps' twists (`Menu::for_cap`). The correctness control's replays still read the record again.
    pub fn pinned_menu(&mut self) -> Result<Arc<Menu>, String> {
        if let Some(menu) = &self.menu {
            return Ok(menu.clone());
        }
        let held = self.layer.as_deref().and_then(CommandLayer::jumbled).and_then(|jumbled| jumbled.state().menu_arc());
        let menu = match held {
            Some(menu) if menu.identity == self.pin.set && menu.order == self.pin.order => menu,
            _ => Arc::new(menu(&self.exact, &self.record)?),
        };
        self.menu = Some(menu.clone());
        Ok(menu)
    }

    /// The model and the pinned menu, as a backup of the solve names them.
    pub(crate) fn pinned_identity(&mut self) -> Result<IdentityBlock, String> {
        let menu = self.pinned_menu()?;
        Ok(self.exact.identity(Some(&menu)))
    }

    /// The head's digests as ADR-D02's sample states name them (B5), by which a sample binds to the session: KN0.2's
    /// digest, and with Jumble on the SHA-256 of the pose ids (u32 little-endian per piece, the jumbling engine's
    /// record) and of the lattice flags (one byte per piece, 1 when its pose is in K⁺), and the count of pieces whose
    /// pose is not in K⁺, from which the shell reads the exact lattice flag (B6). With Jumble off the three are `null`.
    /// The answer is `{"digest", "pose_ids_sha256", "pose_lattice_sha256", "off_lattice"}`.
    /// ADR-D02 B14: the head's KN0.2 digest and, with Jumble on, its pose id per piece (the session's own pose index)
    /// and its pose count, by which the host expands a per-pose style to pieces. `None` with Jumble off.
    pub fn pose_index(&mut self) -> Result<(String, Option<(Vec<u32>, usize)>), String> {
        let layer = self.layer()?;
        let digest = head_digest(layer);
        let index = layer.jumbled().map(|jumbled| {
            let state = jumbled.state();
            (state.pose_ids().to_vec(), state.poses().len())
        });
        Ok((digest, index))
    }

    pub fn state_digests(&mut self) -> Result<Value, String> {
        let layer = self.layer()?;
        let digest = head_digest(layer);
        let (ids, lattice, off) = match layer.jumbled() {
            Some(jumbled) => {
                let state = jumbled.state();
                let raw: Vec<u8> = state.pose_ids().iter().flat_map(|id| id.to_le_bytes()).collect();
                let poses = state.poses();
                let flags: Vec<u8> =
                    state.pose_ids().iter().map(|&id| u8::from(poses[id as usize].kidx().is_some())).collect();
                let off = flags.iter().filter(|&&flag| flag == 0).count() as i64;
                (Value::String(sha256_hex(&raw)), Value::String(sha256_hex(&flags)), Value::Int(off))
            }
            None => (Value::Null, Value::Null, Value::Null),
        };
        Ok(json::object([
            ("digest", Value::String(digest)),
            ("pose_ids_sha256", ids),
            ("pose_lattice_sha256", lattice),
            ("off_lattice", off),
        ]))
    }

    // ----- LP4-3's write-check-run flow (a draft)

    /// Registers the entry `entry` of user module `module` as a language overlay row (KN5.3, EV4.1): row [`row_id`], a
    /// `query` row with no argument, since a run commits nothing (ADR-D01.58), with `label` and no grant
    /// (`Registration::labelled`). With `chord` (the checked key map's form, such as `Ctrl+Shift+KeyR`), the one key map
    /// the router and the shell share binds the row in the global routing class, so the palette shows the key. A chord
    /// that is not one, that is nobody's to take ([`c600_overlay::ways_out`]), that the map binds already or that the map
    /// refuses under a declared layout (EV4.7), and a row
    /// the layer refuses (`KN5:input.overlay_row_conflict` for a second registration), change nothing. The registration
    /// is not journaled: a reopen registers again. The answer is the row's ID.
    pub fn register_row(
        &mut self,
        module: &str,
        entry: &str,
        label: &str,
        chord: Option<&str>,
    ) -> Result<String, String> {
        let row = row_id(module, entry);
        let mut bound = None;
        if let Some(chord) = chord {
            let intent = ChordIntent::parse(chord);
            // The key by its one name, whatever its spelling. Shift alone is no chord, and has its own reason.
            let name = match &intent {
                Some(ChordIntent::Physical(chord)) => chord.to_string(),
                _ => chord.to_owned(),
            };
            if let Some(why) = c600_overlay::ways_out(&name) {
                return Err(why.to_owned());
            }
            if intent.is_none() {
                return Err(format!("`{chord}` is not a chord"));
            }
            let mut specs = self.specs.clone();
            specs.push(BindingSpec::new(&[chord], RoutingClass::Global, &row, vec![]));
            checked(&specs)?;
            bound = Some(specs);
        }
        let overlay = Overlay { module: module.to_owned(), entry: entry.to_owned() };
        let layer = self.layer.as_deref_mut().ok_or("the session is closed")?;
        layer
            .register_overlay_with(&row, Kind::Query, &[], overlay, Registration::labelled(label))
            .map_err(|error| format!("{}: {}", error.code, error.detail))?;
        if let Some(specs) = bound {
            self.rebind(specs)?;
        }
        Ok(row)
    }

    /// Sets the focus the router routes keys by: a text field (`true`) keeps the keys it takes, its typing, editing
    /// and office chords and a key bound to a commit row (DT-M1 C4), and the global map gets the rest; the puzzle
    /// (`false`) keeps none. Held keys are released, as on a focus loss.
    pub fn set_focus(&mut self, text: bool) {
        self.router.set_focus(router_focus(text));
    }

    /// The palette (EV4.2, KN5.6) as JSON: one entry per row of the table, in its order, with its label, kind, whether
    /// a language module registered it, the key sequences the shell's keymap binds to it and its availability, `null`
    /// or the typed reason it is unavailable. The shell reads it once per revision and generation; reading it starts
    /// no program and changes nothing.
    pub fn palette(&mut self) -> Result<Value, String> {
        let layer = self.layer.as_deref().ok_or("the session is closed")?;
        let palette = self.shell.read_palette(layer);
        let entries = palette.entries().iter().map(|entry| {
            let keys = entry.keys.iter().map(|key| Value::String(key.clone())).collect();
            json::object([
                ("row", Value::String(entry.row.clone())),
                ("label", Value::String(entry.label.clone())),
                ("kind", Value::String(format!("{:?}", entry.kind).to_lowercase())),
                ("language_defined", Value::Bool(entry.language_defined)),
                ("keys", Value::Array(keys)),
                ("unavailable", entry.availability.err().map_or(Value::Null, |code| Value::String(code.to_owned()))),
            ])
        });
        Ok(json::object([
            ("revision", Value::Int(palette.revision.state as i64)),
            ("generation", Value::Int(palette.generation as i64)),
            ("entries", Value::Array(entries.collect())),
        ]))
    }

    /// The palette's route (EV4.2): the shell invokes `row` with absolute arguments `args` (`Shell::invoke`, the key
    /// route's own path, so the same gates apply), and the host builds what the layer queued for it
    /// ([`Turns::run_jobs`]). A language row answers `running` with its program job, which the host takes
    /// ([`Turns::take_job`]).
    pub fn invoke(&mut self, row: &str, args: Value) -> Result<Receipt, String> {
        self.send(row, args)?.map_err(|error| format!("{}: {}", error.code, error.detail))
    }

    /// [`Turns::invoke`] of a row that the solver's input `press` began, whatever they pressed since.
    pub(crate) fn invoke_pressed(&mut self, row: &str, args: Value, press: u64) -> Result<Receipt, String> {
        self.pressed = Some(press);
        let answer = self.invoke(row, args);
        self.pressed = None;
        answer
    }

    /// Whether the row is going to take long ([`c600_command::CommandLayer::effort_of`]).
    pub(crate) fn takes_long(&self, row: &str, args: &Value) -> bool {
        self.layer.as_deref().is_some_and(|layer| layer.effort_of(row, args).is_long())
    }

    /// Hears of every input that takes long ([`c600_command::Far`]).
    pub(crate) fn watch_effort(&mut self, watch: Option<EffortWatch>) {
        self.layer.iter_mut().for_each(|layer| layer.watch_effort(watch.clone()));
    }

    /// [`Turns::invoke`] whose refusal keeps its code, for a caller that decides by it (K2 P3).
    pub(crate) fn send(&mut self, row: &str, args: Value) -> Result<Result<Receipt, LayerError>, String> {
        let layer = self.layer.as_deref_mut().ok_or("the session is closed")?;
        let previous = layer.revision().clone();
        let (args, shorthand) = expand_menu_turn(&self.pin, row, args);
        let args = standing(layer, row, args);
        let (work, answer) = if shorthand && self.puzzle != Puzzle::JumbleOn {
            (self.solve.dispatch(None), Err(LayerError::new("KN5:input.menu_word_needs_jumble_on", "Jumble is off")))
        } else {
            let prepared = self.shell.prepare(layer, row, args.clone());
            let work = self.solve.dispatch(prepared.as_ref().ok().map(|invocation| &*invocation.command));
            (work, prepared.map(|invocation| self.shell.send(layer, invocation)))
        };
        let is_menu = row == JUMBLE_TWIST_ROW;
        let row = row.to_owned();
        let moved = self.reconcile(Some(Sent { source: Source::Invoke, input: None, row, args, answer: answer.clone(), work }));
        self.sync_mode()?;
        if is_menu && moved {
            self.read_ahead(&previous);
        }
        Ok(answer)
    }

    /// The fixture, a read-only preview and its explicit commit all use the same absolute menu arguments.
    pub(crate) fn twist_args(&mut self, cap: u32, item: u64) -> Result<Value, String> {
        if self.puzzle != Puzzle::JumbleOn {
            return Err("a menu letter needs the jumbled puzzle".to_owned());
        }
        let revision = self.layer()?.revision().to_json();
        Ok(menu_args(&self.pin, cap, item, revision))
    }

    /// What a repair's preview was made on: the head, and the count of the changes of what is locked.
    pub(crate) fn preview_basis(&mut self) -> Result<(String, u64), String> {
        let layer = self.layer()?;
        Ok((head_digest(layer), layer.revision().protection))
    }

    /// Takes the next program job the layer admitted (a language row's), as the host takes it before it runs the job's
    /// entry. While the host holds it, the run is inside the command that invoked it (ONE.34). A job of a program that is
    /// installed here is not handed out, nor is the count of a filter that the solver typed: the host runs them
    /// ([`programs`], [`counts`]).
    pub fn take_job(&mut self) -> Option<ProgramJob> {
        programs::take(self, false)
    }

    /// Reports the program job `job`: the entry's returned value, or the error that ended its run. The answer is the
    /// receipt of the solver's command that invoked it, or `None` when the layer no longer holds the job (a commit
    /// ended it).
    pub fn finish_job(&mut self, job: u64, result: Result<Value, LayerError>) -> Option<Receipt> {
        self.report(job, result.map(JobOutput::of))
    }

    /// Reports one ended program job and reconciles, so that no other command's change becomes this one's.
    pub(crate) fn report(&mut self, job: u64, result: Result<JobOutput, LayerError>) -> Option<Receipt> {
        let layer = self.layer.as_deref_mut()?;
        self.reported = result.as_ref().ok().map(|output| (job, output.value.clone()));
        let receipt = layer.finish_program_job_with(job, result);
        self.reconcile(None);
        receipt
    }

    /// Reports one ended run with its word, which the layer previews or refuses (`CommandLayer::finish_run`).
    pub(crate) fn finish_run(&mut self, job: u64, value: Value, word: RunWord) -> Option<RunEnd> {
        let layer = self.layer.as_deref_mut()?;
        self.reported = Some((job, value.clone()));
        let end = layer.finish_run(job, value, word);
        self.reconcile(None);
        end
    }

    /// Hands the word of one ended run to the worker when it is as long as a word of the solver's that goes there, once a
    /// host follows the session ([`crate::computing`]). Whether the run waits for its preview: then
    /// [`Turns::run_preview`] and [`Turns::end_run`] report it, and otherwise [`Turns::finish_run`].
    pub(crate) fn hand_run(&mut self, job: u64, word: &RunWord) -> bool {
        let Some(layer) = self.layer.as_deref_mut().filter(|_| self.steps.is_some()) else { return false };
        self.computing.take_run(layer, &self.exact, job, word)
    }

    /// What came of the preview that [`Turns::hand_run`] handed to the worker; `None` while it is computed.
    pub(crate) fn run_preview(&self, job: u64) -> Option<Result<u64, LayerError>> {
        self.layer.as_deref()?.run_preview(job)
    }

    /// Reports the run whose word [`Turns::hand_run`] handed to the worker, once what came of its preview is known.
    pub(crate) fn end_run(&mut self, job: u64, value: Value, word: &RunWord) -> Option<RunEnd> {
        let layer = self.layer.as_deref_mut()?;
        self.reported = Some((job, value.clone()));
        let end = layer.end_run(job, value, word);
        self.reconcile(None);
        end
    }

    /// Sets the editor's draft, the word reference `operation.preview`'s key in the editor (Ctrl+Enter) reads
    /// (`{"recipe": [...]}`), or clears it.
    pub fn set_draft(&mut self, draft: Option<Value>) {
        self.shell.draft = draft;
    }

    /// Reports the program jobs that the services finished ([`services::run_jobs`]), one by one, then runs the jobs that
    /// the layer runs itself, such as a word preview's build or a playback's next steps, the counts of typed filters and
    /// the runs of installed programs; another program job stays for [`Turns::take_job`]. Once a host follows the session,
    /// the preview of a long word, the solver's or a run's, and a repair list go to their workers and land in a later call
    /// ([`crate::computing`], [`crate::reads`]); before that, as for a headless caller, they are built here.
    pub fn run_jobs(&mut self) -> Result<(), String> {
        self.note_written();
        let Some(layer) = self.layer.as_deref_mut() else { return Ok(()) };
        let finished = Refusal::optional(services::run_jobs(&mut self.services, layer)).map_err(|e| e.to_string())?;
        for (job, result) in finished.unwrap_or_default() {
            self.report(job, result);
        }
        // Before the worker's results come in: the word of a run that is void by now becomes no preview.
        programs::judge_waiting(self)?;
        if let Some(layer) = self.layer.as_deref_mut() {
            if self.steps.is_some() {
                self.computing.turn(layer, &self.exact);
                self.scrambling.turn(layer);
                self.computing.turn_checks(layer);
                self.reads.turn(layer, &self.exact);
            }
            layer.run_jobs();
        }
        self.run_counts();
        programs::run_jobs(self)?;
        self.reconcile(None);
        self.sync_mode()
    }

    /// The session's services, for the exports of [`services`].
    pub(crate) fn services(&mut self) -> &mut Services {
        &mut self.services
    }

    /// The pending preview while it is fresh, built and not yet ended (`ready` or `presented`) at the layer's state
    /// revision: what the host's view shows.
    pub fn pending(&self) -> Option<Pending> {
        let layer = self.layer.as_deref()?;
        let state = layer.revision().state;
        layer
            .pending_preview()
            .filter(|p| matches!(p.state, PreviewState::Ready | PreviewState::Presented) && p.deps.state == state)
            .map(|p| Pending {
                id: p.id,
                literal: p.literal.clone(),
                effect: layer.preview().map_or_else(
                    || layer.word_preview().map(|word| word.post.clone()).unwrap_or_default(),
                    |preview| preview.effect.net_sha256.clone(),
                ),
                state: p.deps.state,
                settle: layer.settle_remaining().map(|_| layer.settle_interval()),
            })
    }

    /// What the pending preview's drawing is read from; `None` once the session is closed.
    pub(crate) fn session(&self) -> Option<Session<'_>> {
        Some(Session { kernel: &self.kernel, exact: &self.exact, layer: self.layer.as_deref()? })
    }

    /// The picture of the pending preview `id` that its worker made, once.
    pub(crate) fn take_picture(&mut self, id: u64) -> Option<Result<Whole, String>> {
        self.computing.take_picture(id)
    }

    /// Keeps the picture of the pending preview `id` for another try.
    pub(crate) fn keep_picture(&mut self, id: u64, whole: Whole) {
        self.computing.keep_picture(id, whole);
    }

    /// The previews' thread takes nothing more, and nobody has noticed it.
    #[cfg(test)]
    pub(crate) fn lose_preview_thread(&mut self) {
        self.computing.lose_thread();
    }

    pub(crate) fn watch_previews(&mut self, watch: crate::computing::Watch) {
        self.computing.watch(watch);
    }

    pub(crate) fn watch_reads(&mut self, watch: crate::reads::Watch) {
        self.reads.watch(watch);
    }

    /// `CommandLayer::preview_status`.
    pub(crate) fn preview_status(&self) -> Result<Value, String> {
        Ok(self.layer.as_deref().ok_or("the session is closed")?.preview_status())
    }

    /// The pending preview `id` with everything that its word does: `{"type", "preview", "stale", "value", "effect"}`,
    /// or null when another one is pending or none. It is read from the layer's one slot, so it is the same for a preview
    /// that the solver asked for and for one that a run of a program made, which no receipt names.
    pub(crate) fn preview_result(&self, id: u64) -> Result<Value, String> {
        let layer = self.layer.as_deref().ok_or("the session is closed")?;
        let retained = layer.preview().filter(|p| p.id == id).map(|p| (p.summary(), p.effect_json()));
        let word = layer.word_preview().filter(|p| p.id == id).map(|p| (p.summary(), p.effect_json()));
        Ok(retained.or(word).map_or(Value::Null, |(value, effect)| {
            json::object([
                ("type", Value::String("preview".to_owned())),
                ("preview", Value::Int(id as i64)),
                ("stale", Value::Bool(!layer.preview_fresh())),
                ("value", value),
                ("effect", effect),
            ])
        }))
    }

    /// The last look at the pending preview `id` before its commit: `{"preview", "homes", "goes", "named", "locked", "against"}`, or
    /// null when another one is pending, or none. `locked` are the locked orbits and `against` those that refuse the word. `homes` has `{"orbit", "pieces", "before", "after"}` for each orbit that the word moves, with
    /// how many of its pieces are home, or is null while that is not known. `goes` has `{"role", "piece", "from", "to"}`
    /// for the wanted piece of the Target, the pieces that stand in the buffers and the piece `chosen`: the positions where
    /// it stands, null off the lattice. What a buffer holds is not known with Jumble on, and it has no entry then; `named` is
    /// how many of the four are chosen, with those of no entry.
    pub(crate) fn preview_look(&self, id: u64, chosen: Option<i64>) -> Result<Value, String> {
        let layer = self.layer.as_deref().ok_or("the session is closed")?;
        let effect = layer.preview().filter(|preview| preview.id == id).map(|preview| preview.effect_json());
        let word = layer.word_preview().filter(|preview| preview.id == id).map(|preview| preview.effect_json());
        let Some(effect) = effect.or(word) else { return Ok(Value::Null) };
        let orbits = |name: &str| effect.get(name).cloned().unwrap_or(Value::Null);
        let told = |error: c600_command::Error| error.detail;
        let roles = layer.roles().map_err(told)?;
        let chosen_roles = [roles.target.is_some(), roles.buffers[0].is_some(), roles.buffers[1].is_some(), chosen.is_some()];
        let count = chosen_roles.into_iter().filter(|&is| is).count();
        let [a, b] = roles.buffers.map(|buffer| buffer.and_then(|buffer| buffer.occupant));
        let named = [("target", roles.target.map(|t| t.wanted)), ("buffer_a", a), ("buffer_b", b), ("piece", chosen)];
        let known = |number: Option<i64>| number.map_or(Value::Null, Value::Int);
        let mut goes = Vec::new();
        for (role, piece) in named {
            let Some(piece) = piece else { continue };
            if let Some(at) = layer.preview_goes(piece).map_err(told)? {
                let role = ("role", Value::String(role.to_owned()));
                goes.push(json::object([role, ("piece", Value::Int(piece)), ("from", known(at.from)), ("to", known(at.to))]));
            }
        }
        let homes = layer.preview_homes().map_err(told)?.map(|homes| {
            let row = |home: &c600_command::layer::look::HomeCount| {
                let count = |number: usize| Value::Int(number as i64);
                let numbers = [("orbit", home.orbit), ("pieces", home.pieces), ("before", home.before), ("after", home.after)];
                json::object(numbers.map(|(name, number)| (name, count(number))))
            };
            Value::Array(homes.iter().map(row).collect())
        });
        Ok(json::object([
            ("preview", Value::Int(id as i64)),
            ("homes", homes.unwrap_or(Value::Null)),
            ("goes", Value::Array(goes)),
            ("named", Value::Int(count as i64)),
            ("locked", orbits("protected")),
            ("against", orbits("conflicts")),
        ]))
    }

    /// Whether the records that a result read still hold what it read.
    pub(crate) fn reads_current(&self, resolved: &ResolvedDraft) -> bool {
        self.layer.as_deref().is_some_and(|layer| layer.reads_current(resolved))
    }

    /// Previews the repair `letters`, which is built here ([`crate::computing::SHORT_WORD`]); the preview's number, or why
    /// there is none.
    pub(crate) fn preview_repair(&mut self, letters: Value) -> Result<u64, String> {
        let draft = json::object([("repair", letters)]);
        let receipt = self.invoke("operation.preview", json::object([("draft", draft)]))?;
        self.run_jobs()?;
        let layer = self.layer()?;
        let ended = layer.outcome(&receipt.command, &receipt.request).unwrap_or(receipt);
        match (ended.job, ended.status) {
            (Some(job), Status::Completed(_)) if layer.pending_preview().is_some_and(|p| p.id == job) => Ok(job),
            (_, Status::Refused(error) | Status::Failed(error)) => Err(format!("{}: {}", error.code, error.detail)),
            (_, status) => Err(format!("the preview ended as `{}`", status.name())),
        }
    }

    /// The solver drops the preview that is still computed and the pending one, if there are any.
    pub(crate) fn drop_preview(&mut self) -> Result<(), String> {
        let layer = self.layer()?;
        let (computing, pending) = (layer.computing(), layer.pending_preview().map(|preview| preview.id));
        for id in computing.map(|(id, _)| id).into_iter().chain(pending) {
            let args = json::object([("preview", Value::Int(id as i64))]);
            let receipt = self.invoke("operation.preview.cancel", args)?;
            if let Status::Refused(error) | Status::Failed(error) = receipt.status {
                return Err(format!("{}: {}", error.code, error.detail));
            }
        }
        Ok(())
    }

    /// RM.26's report that no presentation can be confirmed now, such as after a lost device.
    pub(crate) fn presentation_unavailable(&mut self) {
        if let Some(layer) = self.layer.as_deref_mut() {
            self.shell.presentation_unavailable(layer);
        }
    }

    /// Reports one confirmed frame to the layer through the shell (RM.26, ONE.41), as `c600_tools::views` reports a
    /// composed one: for the preview the frame shows, else the pending one, else the one the shell bound, and nothing
    /// when there is none. A frame that does not present that preview ends its presentation; the layer's refusal of it
    /// is the answer.
    pub fn present(&mut self, frame: &PresentedFrame) -> Result<Option<u64>, LayerError> {
        let Some(layer) = self.layer.as_deref_mut() else { return Ok(None) };
        let shown = frame.preview.as_ref().map(|shown| shown.id);
        let pending = layer.pending_preview().map(|preview| preview.id);
        let bound = self.shell.presented().map(|binding| binding.id);
        match shown.or(pending).or(bound) {
            Some(id) => self.shell.present(layer, id, frame).map(|()| Some(id)),
            None => Ok(None),
        }
    }

    /// [`Turns::close`] for a frame of engine revision `shown.0` that showed the digest `shown.1`, on a host that never
    /// adopted a picture twice.
    pub fn check(&mut self, shown: Option<(u64, String)>) -> Value {
        self.close(shown.map(|(revision, digest)| Shown { revision, digest, uncounted: 0, newest: false }))
    }

    /// The correctness control, once: closes the layer (its lock is released), reopens the journal, replays every
    /// committed press outside the layer in the strict form or reads the states the journal passes through in the
    /// journal form (`form`; see the module's documentation), and compares. `shown` is the newest frame the shell saw
    /// presented. In the strict form, revision 1 is the solved labels, with Jumble on revision 2 is the solved poses,
    /// and each press that changed the head adds one. The answer is the run row's `correctness_detail` object.
    pub fn close(&mut self, shown: Option<Shown>) -> Value {
        let live = self.layer.take().map(|layer| head_digest(&layer));
        self.solve = Solve::default();
        // The layer's end has stopped their workers.
        (self.computing, self.scrambling, self.reads) = (Box::default(), Box::default(), Box::default());
        self.services = Services::default(); // its documents hold the journal open
        let reopened = self.reopened_digest();
        let strict = self.control == Control::Strict || (self.opened.is_some() && self.others == 0);
        let replayed = match (strict, self.puzzle) {
            (true, Puzzle::JumbleOff) => self.replay(),
            (true, Puzzle::JumbleOn) => self.replay_poses(),
            (false, _) => self.journal_digests(),
        };
        let expected = match (&replayed, &shown) {
            (Ok(prefixes), Some(shown)) if strict => shown
                .revision
                .checked_sub(1 + shown.uncounted)
                .and_then(|index| prefixes.get(usize::try_from(index).ok()?).cloned()),
            (Ok(_), Some(shown)) if shown.newest => live.clone(),
            (Ok(states), Some(shown)) => states.iter().find(|state| **state == shown.digest).cloned(),
            _ => None,
        };
        let (shown_revision, shown_digest) = shown.map_or((Value::Null, Value::Null), |shown| {
            (Value::Int(shown.revision as i64), Value::String(shown.digest))
        });
        let last = replayed.as_ref().ok().and_then(|prefixes| prefixes.last().cloned());
        let pass = live.is_some()
            && (!strict || self.others == 0)
            && reopened.as_ref().ok() == live.as_ref()
            && last == live
            && expected.is_some()
            && shown_digest.as_str() == expected.as_deref();
        let text = |value: Option<String>| value.map_or(Value::Null, Value::String);
        fn error<T>(result: &Result<T, String>) -> Value {
            result.as_ref().err().map_or(Value::Null, |e| Value::String(e.clone()))
        }
        json::object([
            ("control", Value::String(CONTROL.to_owned())),
            ("form", Value::String(if strict { "strict" } else { "journal" }.to_owned())),
            ("pass", Value::Bool(pass)),
            ("committed", Value::Int(self.committed.len() as i64)),
            ("refused", Value::Int(self.refused as i64)),
            ("other_changes", Value::Int(self.others as i64)),
            ("live", text(live)),
            ("reopened", text(reopened.as_ref().ok().cloned())),
            ("reopen_error", error(&reopened)),
            ("replayed", text(last)),
            ("replay_error", error(&replayed)),
            ("shown_revision", shown_revision),
            ("shown", shown_digest),
            ("expected_shown", text(expected)),
        ])
    }

    /// The digest of the head that a reopen of the closed session's journal replays.
    fn reopened_digest(&self) -> Result<String, String> {
        let store =
            JournalStore::open(disk_of(None, &self.folder)?).map_err(|error| format!("the journal: {error:?}"))?;
        let table = Table::h08();
        let pinned = menu(&self.exact, &self.record)?;
        let layer = CommandLayer::open_with_menu(
            self.kernel.clone(),
            table,
            Secret::fixed(SECRET),
            store,
            self.exact.clone(),
            pinned,
        )
        .map(Box::new)
        .map_err(|error| format!("the reopen: {error:?}"))?;
        let at = layer.position();
        Solve::of(&self.folder, at.order).opened(&layer);
        recovered(&layer)?;
        Ok(head_digest(&layer))
    }

    /// The digest of every state the closed session's journal passes through, in order: its first and the one after each
    /// record.
    fn journal_digests(&self) -> Result<Vec<String>, String> {
        let disk = disk_of(None, &self.folder)?;
        let mut store = JournalStore::open(disk).map_err(|error| format!("the journal: {error:?}"))?;
        let history = store.history().map_err(|error| format!("the journal's history: {error:?}"))?;
        if let Some(damage) = history.damaged {
            return Err(format!("the journal is damaged: {damage:?}"));
        }
        let mut digests = vec![history.genesis.digest];
        digests.extend(history.transactions.into_iter().map(|transaction| transaction.post));
        Ok(digests)
    }

    /// Whether the head after the committed press `index` is one more engine revision: a press of this run that gave the
    /// digest it started from was never adopted. A reopened fixture's presses each count.
    fn counts(&self, index: usize, digests: &[String], digest: &str) -> bool {
        self.opened.is_some_and(|opened| index < opened) || digests.last().is_none_or(|last| last != digest)
    }

    /// Jumble off: the digest of the solved state, then of the state after each committed press, by the kernel alone.
    fn replay(&self) -> Result<Vec<String>, String> {
        let pinned = menu(&self.exact, &self.record)?;
        let mut state = self.kernel.solved();
        let mut digests = vec![state.digest().to_owned()];
        for (index, args) in self.committed.iter().enumerate() {
            let resolution = rotation::resolve(&self.exact, Some(&pinned), &binding(args, "rotation")?)
                .map_err(|refusal| format!("a press does not resolve: {refusal:?}"))?;
            let word = rotation::retained_word(&self.exact, &resolution)
                .map_err(|refusal| format!("a press has no retained word: {refusal:?}"))?;
            let recipe = self.kernel.word(&word).map_err(|refusal| format!("a retained word: {refusal:?}"))?;
            state = match self.kernel.derive(&state, &recipe, &ProtectedSet::none()) {
                Ok(Derivation::Derived(derived)) => derived.state,
                Ok(Derivation::Refused(refused)) => return Err(format!("the kernel refused a press: {refused:?}")),
                Err(error) => return Err(format!("the kernel failed: {error:?}")),
            };
            if self.counts(index, &digests, state.digest()) {
                digests.push(state.digest().to_owned());
            }
        }
        Ok(digests)
    }

    /// Jumble on: the digest of the solved labels the host adopts first, then of the solved poses under the pinned
    /// menu, then of the poses after each committed press, by the jumbling engine alone: each press's binding
    /// resolved against the menu outside the layer and its twist applied exactly, which must be admissible.
    fn replay_poses(&self) -> Result<Vec<String>, String> {
        let pinned = Arc::new(menu(&self.exact, &self.record)?);
        let mut state = State::new(Some(pinned.clone()));
        let mut digests = vec![self.kernel.solved().digest().to_owned(), state.digest(&self.exact)];
        let field = self.puzzle.binding_field();
        for (index, entry) in self.committed.iter().enumerate() {
            for args in letters_of(entry) {
                let resolution = rotation::resolve(&self.exact, Some(&*pinned), &binding(args, field)?)
                    .map_err(|refusal| format!("a press does not resolve: {refusal:?}"))?;
                let outcome = state
                    .apply(&self.exact, &resolution.twist, None, &[])
                    .map_err(|error| format!("the jumbling engine failed: {error:?}"))?;
                if outcome.status != Admissibility::Admissible {
                    return Err(format!("a press is {} in the replay", outcome.status.as_str()));
                }
            }
            let digest = state.digest(&self.exact);
            if self.counts(index, &digests, &digest) {
                digests.push(digest);
            }
        }
        Ok(digests)
    }
}

#[cfg(test)]
mod tests;

#[test]
fn refused_job_compares_the_observed_positions() {
    struct Reader;
    impl c600_command::Provenance for Reader {
        fn check(&self, _: &[u8]) -> Result<(), LayerError> { Ok(()) }
        fn admit(&self, _: &[u8]) -> Result<(), LayerError> { Ok(()) }
    }
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let assets = root.join("assets");
    let folder = std::env::current_exe().unwrap().with_file_name(format!("j4-job-{}", std::process::id()));
    std::fs::create_dir(&folder).unwrap();
    let bits = crate::evidence::refusal_bits(|solve| {
        let mut turns = Turns::open(Arc::new(Kernel::load(&assets).unwrap()), &assets, &folder,
            &root.join("research/jumbling/fixtures/wj-I_a.json"), Puzzle::JumbleOff).unwrap();
        turns.solve = solve;
        let row = "camera.rotate";
        let overlay = Overlay { module: "tools/view".into(), entry: "rotate".into() };
        turns.layer.as_deref_mut().unwrap().serve_row(row, overlay).unwrap();
        let layer = turns.layer.as_deref_mut().unwrap();
        layer.set_provenance(Box::new(Reader));
        layer.serve_row("theme.select", Overlay { module: "tools/design".into(), entry: "theme".into() }).unwrap();
        for case in ["same", "changed", "together"] {
            turns.invoke(row, json::object([("rotation", Value::String("quarter".into())),
                ("view", Value::String("main".into()))])).unwrap();
            let job = turns.take_job().unwrap().job;
            // Fault injection: a different before digest at this boundary only, without writing a broken journal.
            if case == "changed" { turns.at.revision.digest = "0".repeat(64); }
            if case == "together" {
                let dawn = Value::String("dawn".into());
                turns.invoke("theme.select", json::object([("family", dawn.clone())])).unwrap();
                let other = turns.take_job().unwrap().job;
                let record = c600_command::RecordValue { payload: dawn, provenance: "block".into() };
                let records = [("design/theme".to_owned(), record)].into_iter().collect();
                let output = JobOutput { value: Value::Null, views: vec![], records };
                let refusal = LayerError::new(code::REVISION_CHANGED, "refused");
                turns.layer.as_deref_mut().unwrap().finish_program_job_with(job, Err(refusal)).unwrap();
                turns.layer.as_deref_mut().unwrap().finish_program_job_with(other, Ok(output)).unwrap();
                assert_eq!(turns.layer.as_deref().unwrap().position().layout.undo, 1);
                turns.reconcile(None);
                continue;
            }
            turns.finish_job(job, Err(LayerError::new(code::REVISION_CHANGED, "refused"))).unwrap();
        }
    });
    std::fs::remove_dir_all(folder).unwrap();
    assert_eq!(bits, [0, 1, 0]);
}

#[test]
fn refused_mode_rebind_keeps_the_puzzle_and_router_together() {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let assets = repo.join("assets");
    let folder = std::env::current_exe().unwrap().with_file_name(format!("mode-bind-{}", std::process::id()));
    std::fs::create_dir(&folder).unwrap();
    let mut turns = Turns::open(
        Arc::new(Kernel::load(&assets).unwrap()),
        &assets,
        &folder,
        &repo.join("research/jumbling/fixtures/wj-I_a.json"),
        Puzzle::JumbleOff,
    )
    .unwrap();
    // Force the candidate map to fail validation with a duplicated chord.
    let original = turns.router.keymap().specs().to_vec();
    turns.specs.push(original[0].clone());
    let source = turns.specs.clone();
    let revision = turns.revision_ref().unwrap();
    let error = turns.invoke("jumble.on", json::object([("revision", revision)])).unwrap_err();
    assert!(error.contains("key map"), "{error}");
    assert_eq!(turns.puzzle(), Puzzle::JumbleOff);
    assert_eq!(turns.bindings(), source);
    assert_eq!(turns.router.keymap().specs(), original);
    drop(turns);
    std::fs::remove_dir_all(folder).unwrap();
}
